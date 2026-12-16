//! The session board: one entry per (agent, session), driven by hook events.
//!
//! All methods take `now_ms` (Unix millis) instead of reading a clock, so every
//! transition is deterministic under test.

use std::collections::{HashMap, VecDeque};

use serde::Serialize;
use serde_json::Value;

use crate::diff::{self, DiffStat};
use crate::event::{
    AgentId, AtWork, EventKind, HelperRef, HookEvent, Notice, MAX_ASKED, MAX_HELPER_NAME,
};

/// Sessions with no events for this long are garbage-collected.
pub const STALE_AFTER_MS: u64 = 30 * 60 * 1000;
/// One that waits for the user stays this long: lunch, or the night, is not
/// its end (#305). Closing it removes it at once.
pub const WAITING_STALE_MS: u64 = 24 * 60 * 60 * 1000;
/// How long a finished session stays visible.
pub const FINISHED_LINGER_MS: u64 = 5 * 1000;
/// Sessions beyond this are not tracked: nobody runs that many agents, and
/// the board must not grow with whatever a local process sends.
pub const MAX_SESSIONS: usize = 64;
/// Ticker history kept per session.
const TICKER_CAP: usize = 50;
/// Max distinct changed files tracked per session.
const CHANGES_CAP: usize = 200;
/// Helpers kept per conversation (#257): the closed island shows 3, the list all.
const MAX_HELPERS: usize = 24;
/// Helpers called and not started yet, per conversation.
const MAX_CALLED: usize = 16;
/// How long a helper that finished stays, with its ✓ (#257).
pub const HELPER_LINGER_MS: u64 = 60 * 1000;
/// The tool Claude Code calls a helper with (`Task` before 2.1).
const HELPER_TOOLS: [&str; 2] = ["Agent", "Task"];
/// The kind of helper a call without `subagent_type` starts.
const DEFAULT_HELPER: &str = "general-purpose";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct SessionKey {
    pub agent: AgentId,
    pub session_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Idle,
    Thinking,
    Working,
    WaitingApproval,
    WaitingInput,
    Finished,
    Error,
}

/// One line of the ticker (what the session is doing / did).
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub at_ms: u64,
    pub label: String,
}

/// A changed file with cumulative +/− counts.
#[derive(Debug, Clone, Serialize)]
pub struct FileChange {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

/// A helper the conversation called (#257): one of Claude Code's own, or one
/// of the user's agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Helper {
    /// Claude Code's `agent_id`: which events are its.
    pub id: String,
    /// Its kind: "Explore", "aws-security-auditor"; empty when not given.
    pub name: String,
    /// What it was asked: the description given as it was called, when one was.
    pub asked: Option<String>,
    /// What it runs now; `None` while it thinks.
    pub doing: Option<String>,
    pub started_ms: u64,
    /// Once it stopped; it goes [`HELPER_LINGER_MS`] later.
    pub finished_ms: Option<u64>,
}

/// What a request took, written as its agent stops (#255): "4 min · 3 files · +40 −12".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Receipt {
    /// When it stopped, and how long after its prompt.
    pub at_ms: u64,
    pub took_ms: u64,
    pub files: usize,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub key: SessionKey,
    pub state: SessionState,
    pub prompt: Option<String>,
    /// When the prompt came: what the agent did since is its receipt (#255).
    #[serde(skip)]
    pub prompt_at_ms: Option<u64>,
    /// What it runs in this turn; at a failure, the last step before it.
    pub current: Option<String>,
    /// What its last notification said: the question it waits on (#255).
    pub notification: Option<String>,
    /// Its last request's, once it stopped.
    pub receipt: Option<Receipt>,
    pub ticker: VecDeque<Step>,
    /// The files changed since the prompt.
    pub changes: Vec<FileChange>,
    pub cwd: Option<String>,
    pub started_at_ms: u64,
    pub last_event_ms: u64,
    /// Asked from the island (ADR 0006): the request it runs for.
    pub request: Option<String>,
    /// Its helpers (#257), in the order they started.
    pub helpers: Vec<Helper>,
    /// It stopped while helpers still worked: it waits on them, and is done
    /// once they are (#257).
    pub stopped: bool,
    /// Helpers called and not started yet: (kind, what they were asked), each
    /// given to the next of its kind that starts.
    #[serde(skip)]
    called: VecDeque<(String, String)>,
    /// Woken by its helpers alone: what the conversation itself does is not
    /// known, so it is not done when they are, only idle again.
    #[serde(skip)]
    woken: bool,
    /// The helper whose request the conversation waits on: only its own work
    /// ends the wait. `None` for the conversation's own.
    #[serde(skip)]
    waiting_for: Option<String>,
}

impl Session {
    fn new(key: SessionKey, now_ms: u64) -> Self {
        Self {
            key,
            state: SessionState::Idle,
            prompt: None,
            prompt_at_ms: None,
            current: None,
            notification: None,
            receipt: None,
            ticker: VecDeque::new(),
            changes: Vec::new(),
            cwd: None,
            started_at_ms: now_ms,
            last_event_ms: now_ms,
            request: None,
            helpers: Vec::new(),
            stopped: false,
            called: VecDeque::new(),
            woken: false,
            waiting_for: None,
        }
    }

    fn push_step(&mut self, now_ms: u64, label: impl Into<String>) {
        if self.ticker.len() == TICKER_CAP {
            self.ticker.pop_front();
        }
        self.ticker.push_back(Step {
            at_ms: now_ms,
            label: label.into(),
        });
    }

    fn receipt(&self, now_ms: u64) -> Receipt {
        Receipt {
            at_ms: now_ms,
            took_ms: now_ms.saturating_sub(self.prompt_at_ms.unwrap_or(self.started_at_ms)),
            files: self.changes.len(),
            added: self.changes.iter().map(|c| c.added).sum(),
            removed: self.changes.iter().map(|c| c.removed).sum(),
        }
    }

    /// Done: its receipt counts until now, its helpers' work included.
    fn done(&mut self, now_ms: u64) {
        self.state = SessionState::Finished;
        self.stopped = false;
        self.current = None;
        self.receipt = Some(self.receipt(now_ms));
    }

    fn working_helpers(&self) -> usize {
        self.helpers
            .iter()
            .filter(|h| h.finished_ms.is_none())
            .count()
    }

    /// The helper an event is from; one not seen start (Ferlo opened since)
    /// starts now. Only a start takes what its kind was asked: another event
    /// first would take what a helper still to start was asked.
    fn helper(&mut self, of: &HelperRef, start: bool, now_ms: u64) -> Option<&mut Helper> {
        if let Some(i) = self.helpers.iter().position(|h| h.id == of.id) {
            return self.helpers.get_mut(i);
        }
        let asked = if start {
            let i = self.called.iter().position(|(kind, _)| *kind == of.name);
            i.and_then(|i| self.called.remove(i))
                .map(|(_, asked)| asked)
        } else {
            None
        };
        self.add_helper(of, asked, now_ms)
    }

    fn add_helper(
        &mut self,
        of: &HelperRef,
        asked: Option<String>,
        now_ms: u64,
    ) -> Option<&mut Helper> {
        if self.helpers.len() == MAX_HELPERS {
            // The oldest that finished makes room; with all at work, a new one is not kept.
            let done = self.helpers.iter().position(|h| h.finished_ms.is_some())?;
            self.helpers.remove(done);
        }
        self.helpers.push(Helper {
            id: of.id.clone(),
            name: of.name.clone(),
            asked,
            doing: None,
            started_ms: now_ms,
            finished_ms: None,
        });
        self.helpers.last_mut()
    }

    /// A helper's event (#257): its own line, never the conversation's steps.
    /// What waits on the user (a card, a question, a notification) is the
    /// conversation's all the same: `None`, for the caller to apply it.
    fn apply_helper(&mut self, ev: &HookEvent, of: &HelperRef, now_ms: u64) -> Option<bool> {
        // Past its stop, Claude Code named every helper still at work: the late
        // event of one it swept, its start or a notification too, is not news.
        if self.stopped && !self.helpers.iter().any(|h| h.id == of.id) {
            return Some(false);
        }
        let before = self.state;
        match self.state {
            SessionState::Idle => {
                self.state = SessionState::Working;
                self.woken = true;
            }
            // Past its notification, or its question answered in the terminal,
            // its work is the conversation's again. Another's leaves the wait as
            // it is; the caller holds a card still waiting.
            SessionState::WaitingInput | SessionState::WaitingApproval
                if self.waiting_for.as_deref() == Some(of.id.as_str()) =>
            {
                self.state = SessionState::Working;
                self.waiting_for = None;
            }
            _ => {}
        }
        match &ev.kind {
            // One first seen asking (Ferlo opened since) is at work too: the
            // others' end does not take the conversation past its wait.
            EventKind::PreToolUse if ev.is_question() => {
                self.waiting_for = Some(of.id.clone());
                self.helper(of, false, now_ms);
                None
            }
            EventKind::Notification => {
                self.waiting_for = Some(of.id.clone());
                self.helper(of, false, now_ms);
                None
            }
            EventKind::PermissionRequest => {
                self.waiting_for = Some(of.id.clone());
                if let Some(h) = self.helper(of, false, now_ms) {
                    h.doing = Some(tool_label(ev));
                }
                None
            }
            EventKind::SubagentStart => {
                Some(self.helper(of, true, now_ms).is_some() || self.state != before)
            }
            EventKind::PreToolUse => {
                if let Some(h) = self.helper(of, false, now_ms) {
                    h.doing = Some(tool_label(ev));
                }
                Some(true)
            }
            EventKind::PostToolUse | EventKind::PostToolUseFailure => {
                if let Some(h) = self.helper(of, false, now_ms) {
                    h.doing = None;
                }
                // What it changed is the request's: it counts in the receipt.
                if let Some((path, stat)) = edit_stat(ev) {
                    self.record_change(path, stat);
                }
                Some(true)
            }
            EventKind::SubagentStop => {
                if let Some(h) = self.helper(of, false, now_ms) {
                    h.finished_ms.get_or_insert(now_ms);
                    h.doing = None;
                }
                if self.working_helpers() == 0 {
                    // The last one done, a conversation that stopped is done: it alone tells.
                    if self.stopped {
                        self.done(now_ms);
                    } else if self.woken {
                        self.woken = false;
                        self.state = SessionState::Idle;
                    }
                }
                Some(true)
            }
            // Anything else of its own only bumps liveness, or wakes it.
            _ => Some(self.state != before),
        }
    }

    /// What still works as it stops, as Claude Code says (#257): a helper it
    /// does not name stopped without a word, as at an interrupt, and goes; one
    /// not seen yet (Ferlo opened since) is added.
    fn at_stop(&mut self, at_work: &[AtWork], now_ms: u64) {
        self.helpers
            .retain(|h| h.finished_ms.is_some() || at_work.iter().any(|task| task.id == h.id));
        for task in at_work {
            let Some(name) = &task.helper else { continue };
            if self.helpers.iter().any(|h| h.id == task.id) {
                continue;
            }
            let of = HelperRef {
                id: task.id.clone(),
                name: name.clone(),
            };
            self.add_helper(&of, task.asked.clone(), now_ms);
        }
    }

    fn record_change(&mut self, path: String, stat: DiffStat) {
        if let Some(c) = self.changes.iter_mut().find(|c| c.path == path) {
            c.added += stat.added;
            c.removed += stat.removed;
        } else if self.changes.len() < CHANGES_CAP {
            self.changes.push(FileChange {
                path,
                added: stat.added,
                removed: stat.removed,
            });
        }
    }
}

impl Session {
    fn expires_ms(&self) -> u64 {
        self.last_event_ms.saturating_add(match self.state {
            SessionState::Finished => FINISHED_LINGER_MS,
            SessionState::WaitingApproval | SessionState::WaitingInput => WAITING_STALE_MS,
            _ => STALE_AFTER_MS,
        })
    }

    /// When its first finished helper is due to go.
    fn helper_goes_ms(&self) -> Option<u64> {
        self.helpers
            .iter()
            .filter_map(|h| h.finished_ms)
            .map(|at| at.saturating_add(HELPER_LINGER_MS))
            .min()
    }
}

/// All live sessions.
#[derive(Debug, Default)]
pub struct SessionBoard {
    sessions: HashMap<SessionKey, Session>,
}

impl SessionBoard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply one event. Returns `true` when visible state changed.
    pub fn apply(&mut self, ev: &HookEvent, now_ms: u64) -> bool {
        let key = SessionKey {
            agent: ev.agent.clone(),
            session_id: ev.session_id.clone(),
        };

        if ev.kind == EventKind::SessionEnd {
            return self.sessions.remove(&key).is_some();
        }

        let known = self.sessions.get(&key).map(|s| s.state);
        if known.is_none() && self.sessions.len() >= MAX_SESSIONS {
            return false;
        }
        if ev.kind == EventKind::Notification {
            let news = match ev.notice {
                Notice::Waits => true,
                // A minute after "finished" its row is gone already: not seen
                // working here, there is nothing new to tell. One interrupted
                // sent no `Stop`: it does wait.
                Notice::Idle => !matches!(
                    known,
                    None | Some(SessionState::Finished | SessionState::Error)
                ),
                Notice::Told => false,
            };
            if !news {
                return false;
            }
        }
        let session = self
            .sessions
            .entry(key.clone())
            .or_insert_with(|| Session::new(key, now_ms));
        session.last_event_ms = now_ms;
        if let Some(cwd) = &ev.cwd {
            // A helper may work in a worktree of its own: the conversation's
            // folder is its own events' (#257).
            if ev.helper.is_none() || session.cwd.is_none() {
                session.cwd = Some(cwd.clone());
            }
        }
        if let Some(request) = &ev.request {
            session.request = Some(request.clone());
        }
        if let Some(of) = &ev.helper {
            if let Some(changed) = session.apply_helper(ev, of, now_ms) {
                return changed || known.is_none();
            }
        } else if !matches!(
            ev.kind,
            EventKind::SubagentStart | EventKind::SubagentStop | EventKind::Other(_)
        ) {
            // Only a step that sets the conversation's state ends what its
            // helpers woke or wait on; a compaction, say, leaves both.
            session.woken = false;
            session.waiting_for = None;
        }

        match &ev.kind {
            EventKind::SessionStart => {
                session.state = SessionState::Idle;
            }
            EventKind::UserPromptSubmit => {
                session.state = SessionState::Thinking;
                session.stopped = false;
                // A call that never started is not this request's.
                session.called.clear();
                session.prompt = ev.prompt.clone();
                // A new request, a new receipt: "4 min · 3 files · +40 −12" counts from here.
                session.prompt_at_ms = Some(now_ms);
                session.changes.clear();
                session.receipt = None;
                session.current = None;
                if let Some(p) = &ev.prompt {
                    session.push_step(now_ms, truncate(p, 120));
                }
            }
            EventKind::PreToolUse if ev.is_question() => {
                session.state = SessionState::WaitingApproval;
                session.push_step(now_ms, "has a question for you");
            }
            EventKind::PreToolUse => {
                session.state = SessionState::Working;
                session.stopped = false;
                if let Some(call) = helper_call(ev) {
                    if session.called.len() == MAX_CALLED {
                        session.called.pop_front();
                    }
                    session.called.push_back(call);
                }
                let label = tool_label(ev);
                session.current = Some(label.clone());
                session.push_step(now_ms, label);
            }
            EventKind::PostToolUse | EventKind::PostToolUseFailure => {
                session.state = SessionState::Working;
                if let Some((path, stat)) = edit_stat(ev) {
                    session.record_change(path, stat);
                }
                // A call that failed before its helper started asked nobody anything.
                if ev.kind == EventKind::PostToolUseFailure {
                    if let Some(call) = helper_call(ev) {
                        if let Some(i) = session.called.iter().position(|c| *c == call) {
                            session.called.remove(i);
                        }
                    }
                }
            }
            EventKind::PermissionRequest => {
                session.state = SessionState::WaitingApproval;
                session.push_step(now_ms, format!("needs approval: {}", tool_label(ev)));
            }
            EventKind::Notification => {
                session.state = SessionState::WaitingInput;
                session.notification = ev.message.as_deref().map(|m| truncate(m, 120));
                if let Some(m) = session.notification.clone() {
                    session.push_step(now_ms, m);
                }
            }
            EventKind::Stop => {
                if let Some(at_work) = &ev.at_work {
                    session.at_stop(at_work, now_ms);
                }
                if ev.at_work.is_some() && session.working_helpers() > 0 {
                    session.state = SessionState::Working;
                    session.stopped = true;
                    session.current = None;
                } else {
                    session.done(now_ms);
                }
            }
            EventKind::StopFailure => {
                session.state = SessionState::Error;
                session.stopped = false;
            }
            EventKind::SubagentStart => session.push_step(now_ms, "subagent started"),
            EventKind::SubagentStop => session.push_step(now_ms, "subagent finished"),
            EventKind::SessionEnd => unreachable!("handled above"),
            EventKind::Other(name) => {
                // Unknown events only bump liveness; they never change state.
                let _ = name;
                return known.is_none();
            }
        }
        true
    }

    /// An approval for this session was answered, cancelled or expired: the
    /// session is no longer waiting on the user. Returns `true` when state
    /// changed.
    pub fn approval_closed(&mut self, key: &SessionKey) -> bool {
        match self.sessions.get_mut(key) {
            Some(s) if s.state == SessionState::WaitingApproval => {
                s.state = SessionState::Working;
                true
            }
            _ => false,
        }
    }

    /// A card of this session still waits on the user: a tool event from
    /// another of its agents (a subagent) does not take that away (#245).
    /// Returns `true` when state changed.
    pub fn hold_waiting(&mut self, key: &SessionKey) -> bool {
        match self.sessions.get_mut(key) {
            Some(s) if matches!(s.state, SessionState::Working | SessionState::Thinking) => {
                s.state = SessionState::WaitingApproval;
                true
            }
            _ => false,
        }
    }

    /// Drop stale sessions, expired `Finished` ones and helpers done a while
    /// ago. Returns `true` when something was removed.
    pub fn gc(&mut self, now_ms: u64) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|_, s| now_ms < s.expires_ms());
        let mut changed = self.sessions.len() != before;
        for s in self.sessions.values_mut() {
            let helpers = s.helpers.len();
            s.helpers.retain(|h| {
                h.finished_ms
                    .is_none_or(|at| now_ms < at.saturating_add(HELPER_LINGER_MS))
            });
            changed |= s.helpers.len() != helpers;
        }
        changed
    }

    /// When [`gc`](Self::gc) will next have something to remove.
    pub fn next_gc_ms(&self) -> Option<u64> {
        self.sessions
            .values()
            .flat_map(|s| std::iter::once(s.expires_ms()).chain(s.helper_goes_ms()))
            .min()
    }

    /// Stable snapshot for the UI, most recently active first.
    pub fn snapshot(&self) -> Vec<&Session> {
        let mut all: Vec<&Session> = self.sessions.values().collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.last_event_ms));
        all
    }

    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

/// Human label for a tool event, safe to show in the ticker.
fn tool_label(ev: &HookEvent) -> String {
    let name = ev.tool_name.as_deref().unwrap_or("tool");
    match (name, &ev.tool_input) {
        ("Bash", Some(input)) => match input.get("command").and_then(Value::as_str) {
            Some(cmd) => format!("$ {}", truncate(cmd, 80)),
            None => "$ …".into(),
        },
        ("Read" | "Write" | "Edit", Some(input)) => {
            match input.get("file_path").and_then(Value::as_str) {
                Some(p) => format!("{name} {}", file_name(p)),
                None => name.to_owned(),
            }
        }
        _ => name.to_owned(),
    }
}

/// A call of a helper (#257): its kind, and what it was asked.
fn helper_call(ev: &HookEvent) -> Option<(String, String)> {
    if !HELPER_TOOLS.contains(&ev.tool_name.as_deref()?) {
        return None;
    }
    let input = ev.tool_input.as_ref()?;
    let asked = input.get("description").and_then(Value::as_str)?;
    let kind = input
        .get("subagent_type")
        .and_then(Value::as_str)
        .filter(|k| !k.is_empty())
        .unwrap_or(DEFAULT_HELPER);
    // Cut as the helper's own name is, so the two still match.
    Some((truncate(kind, MAX_HELPER_NAME), truncate(asked, MAX_ASKED)))
}

/// Extract (path, diff stat) from an Edit/Write PostToolUse.
fn edit_stat(ev: &HookEvent) -> Option<(String, DiffStat)> {
    let input = ev.tool_input.as_ref()?;
    let path = input.get("file_path")?.as_str()?.to_owned();
    match ev.tool_name.as_deref() {
        Some("Edit") => {
            let old = input
                .get("old_string")
                .and_then(Value::as_str)
                .unwrap_or("");
            let new = input
                .get("new_string")
                .and_then(Value::as_str)
                .unwrap_or("");
            Some((path, diff::stat(old, new)))
        }
        Some("Write") => {
            let new = input.get("content").and_then(Value::as_str).unwrap_or("");
            Some((path, diff::stat("", new)))
        }
        _ => None,
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub(crate) fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(json: &str) -> HookEvent {
        HookEvent::parse(json).unwrap()
    }

    #[test]
    fn lifecycle_start_prompt_tool_stop() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"s1"}"#),
            1,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"fix tests"}"#),
            2,
        );
        assert_eq!(board.snapshot()[0].state, SessionState::Thinking);

        board.apply(
            &ev(r#"{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#),
            3,
        );
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Working);
        assert_eq!(s.current.as_deref(), Some("$ cargo test"));

        board.apply(&ev(r#"{"hook_event_name":"Stop","session_id":"s1"}"#), 4);
        assert_eq!(board.snapshot()[0].state, SessionState::Finished);
    }

    #[test]
    fn session_end_removes_the_session() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"s1"}"#),
            1,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"SessionEnd","session_id":"s1"}"#),
            2,
        );
        assert!(board.is_empty());
    }

    #[test]
    fn edits_accumulate_diff_stats_per_file() {
        let mut board = SessionBoard::new();
        let edit = r#"{"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Edit",
            "tool_input":{"file_path":"/p/a.rs","old_string":"a\nb","new_string":"a\nc\nd"}}"#;
        board.apply(&ev(edit), 1);
        board.apply(&ev(edit), 2);
        let s = board.snapshot()[0];
        assert_eq!(s.changes.len(), 1);
        assert_eq!(s.changes[0].added, 4); // 2 per edit
        assert_eq!(s.changes[0].removed, 2); // 1 per edit
    }

    #[test]
    fn a_new_prompt_starts_its_own_receipt() {
        let mut board = SessionBoard::new();
        let edit = r#"{"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Write",
            "tool_input":{"file_path":"/p/a.rs","content":"a\nb"}}"#;
        board.apply(&ev(edit), 1);
        assert_eq!(board.snapshot()[0].prompt_at_ms, None);
        board.apply(
            &ev(r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"and now"}"#),
            5,
        );
        let s = board.snapshot()[0];
        assert_eq!(s.prompt_at_ms, Some(5));
        assert!(s.changes.is_empty());
        board.apply(&ev(edit), 6);
        assert_eq!(board.snapshot()[0].changes.len(), 1);
        board.apply(&ev(r#"{"hook_event_name":"Stop","session_id":"s1"}"#), 65);
        let done = Receipt {
            at_ms: 65,
            took_ms: 60,
            files: 1,
            added: 2,
            removed: 0,
        };
        assert_eq!(board.snapshot()[0].receipt, Some(done.clone()));
        // What comes after it stopped does not stretch it; a new prompt clears it.
        board.apply(
            &ev(r#"{"hook_event_name":"SubagentStop","session_id":"s1"}"#),
            90,
        );
        assert_eq!(board.snapshot()[0].receipt, Some(done));
        board.apply(
            &ev(r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"more"}"#),
            95,
        );
        assert_eq!(board.snapshot()[0].receipt, None);
    }

    #[test]
    fn a_wait_keeps_its_notification_and_a_failure_its_last_step() {
        let mut board = SessionBoard::new();
        let prompt = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"go"}"#;
        board.apply(
            &ev(r#"{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"npm test"}}"#),
            1,
        );
        // A new turn does not run the last one's step.
        board.apply(&ev(prompt), 2);
        assert_eq!(board.snapshot()[0].current, None);
        board.apply(
            &ev(r#"{"hook_event_name":"Notification","session_id":"s1"}"#),
            3,
        );
        assert_eq!(board.snapshot()[0].notification, None);
        board.apply(
            &ev(r#"{"hook_event_name":"Notification","session_id":"s1","message":"May I delete dist/?"}"#),
            4,
        );
        assert_eq!(
            board.snapshot()[0].notification.as_deref(),
            Some("May I delete dist/?")
        );
        board.apply(
            &ev(r#"{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Bash","tool_input":{"command":"terraform init"}}"#),
            5,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"SubagentStop","session_id":"s1"}"#),
            6,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"StopFailure","session_id":"s1","error":"overloaded"}"#),
            7,
        );
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Error);
        assert_eq!(s.current.as_deref(), Some("$ terraform init"));
    }

    #[test]
    fn agents_do_not_share_sessions() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"s1"}"#),
            1,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"s1","cortex_agent":"other"}"#),
            2,
        );
        assert_eq!(board.len(), 2);
    }

    #[test]
    fn gc_drops_stale_and_finished() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"old"}"#),
            0,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"Stop","session_id":"done"}"#),
            1000,
        );
        assert_eq!(board.len(), 2);

        board.gc(1000 + FINISHED_LINGER_MS); // finished linger expired
        assert_eq!(board.len(), 1);
        board.gc(STALE_AFTER_MS); // stale expired
        assert!(board.is_empty());
    }

    #[test]
    fn one_that_waits_for_you_outlasts_lunch_and_the_night() {
        let mut board = SessionBoard::new();
        let note = r#","message":"Claude needs your permission to use Bash""#;
        on(&mut board, 0, "Notification", None, note);
        assert!(!board.gc(STALE_AFTER_MS));
        assert_eq!(board.next_gc_ms(), Some(WAITING_STALE_MS));
        assert!(board.gc(WAITING_STALE_MS));
    }

    #[test]
    fn the_reminder_a_minute_after_the_end_is_not_news() {
        let idle =
            r#","notification_type":"idle_prompt","message":"Claude is waiting for your input""#;
        let mut board = SessionBoard::new();
        for end in ["Stop", "StopFailure"] {
            on(&mut board, 0, "UserPromptSubmit", None, "");
            on(&mut board, 10, end, None, "");
            on(&mut board, 20, "Notification", None, idle);
            let s = board.snapshot()[0];
            // Nor does it make one you saw new again.
            assert_ne!(s.state, SessionState::WaitingInput, "{end}");
            assert_eq!(s.last_event_ms, 10, "{end}");
        }
        // Its row gone, it does not come back.
        assert!(board.gc(10 + STALE_AFTER_MS));
        on(&mut board, 60_000, "Notification", None, idle);
        assert!(board.is_empty());
        // Interrupted, it sent no end: it does wait for you.
        on(&mut board, 0, "UserPromptSubmit", None, "");
        on(&mut board, 60_000, "Notification", None, idle);
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingInput);
    }

    #[test]
    fn only_a_notification_that_asks_something_waits_for_you() {
        let state_after = |extra: &str| {
            let mut board = SessionBoard::new();
            on(&mut board, 0, "PreToolUse", None, r#","tool_name":"Bash""#);
            on(&mut board, 1, "Notification", None, extra);
            board.snapshot()[0].state
        };
        for told in ["auth_success", "quota_auto_resume_fired", "agent_completed"] {
            let extra = format!(r#","notification_type":"{told}""#);
            assert_eq!(state_after(&extra), SessionState::Working, "{told}");
        }
        for asks in ["permission_prompt", "elicitation_dialog", "one_of_tomorrow"] {
            let extra = format!(r#","notification_type":"{asks}""#);
            assert_eq!(state_after(&extra), SessionState::WaitingInput, "{asks}");
        }
        assert_eq!(state_after(""), SessionState::WaitingInput);
    }

    #[test]
    fn a_helper_that_wakes_its_conversation_is_news_whatever_its_event() {
        let mut board = SessionBoard::new();
        on(&mut board, 0, "SessionStart", None, "");
        let compact = ev(r#"{"hook_event_name":"PostCompact","session_id":"s1","agent_id":"h1"}"#);
        assert!(board.apply(&compact, 1));
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        assert!(!board.apply(&compact, 2));
    }

    #[test]
    fn a_session_first_seen_is_news_whatever_its_event() {
        let mut board = SessionBoard::new();
        let compact = ev(r#"{"hook_event_name":"PostCompact","session_id":"s1"}"#);
        assert!(board.apply(&compact, 0));
        assert!(!board.apply(&compact, 1));
    }

    #[test]
    fn unknown_events_do_not_change_state() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"SessionStart","session_id":"s1"}"#),
            1,
        );
        let changed = board.apply(&ev(r#"{"hook_event_name":"Mystery","session_id":"s1"}"#), 2);
        assert!(!changed);
        assert_eq!(board.snapshot()[0].state, SessionState::Idle);
    }

    #[test]
    fn closing_an_approval_resumes_the_session() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash"}"#),
            1,
        );
        let key = board.snapshot()[0].key.clone();
        assert!(board.approval_closed(&key));
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        // Idempotent: nothing left to close.
        assert!(!board.approval_closed(&key));
    }

    #[test]
    fn a_subagent_at_work_does_not_take_a_waiting_card_away() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash"}"#),
            1,
        );
        board.apply(
            &ev(r#"{"hook_event_name":"PreToolUse","session_id":"s1","tool_name":"Read"}"#),
            2,
        );
        let key = board.snapshot()[0].key.clone();
        assert!(board.hold_waiting(&key));
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingApproval);
        // Already waiting: nothing to change.
        assert!(!board.hold_waiting(&key));
    }

    #[test]
    fn permission_request_marks_waiting() {
        let mut board = SessionBoard::new();
        board.apply(
            &ev(r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"Bash","tool_input":{"command":"rm -rf /tmp/x"}}"#),
            1,
        );
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingApproval);
    }

    #[test]
    fn the_board_stops_growing_at_its_cap_and_says_when_to_collect() {
        let mut board = SessionBoard::new();
        assert_eq!(board.next_gc_ms(), None);
        for n in 0..MAX_SESSIONS + 5 {
            let start = format!(r#"{{"hook_event_name":"SessionStart","session_id":"s{n}"}}"#);
            assert_eq!(board.apply(&ev(&start), 1000), n < MAX_SESSIONS);
        }
        assert_eq!(board.len(), MAX_SESSIONS);
        // A session already on the board still gets its events.
        assert!(board.apply(&ev(r#"{"hook_event_name":"Stop","session_id":"s0"}"#), 2000));
        assert_eq!(board.next_gc_ms(), Some(2000 + FINISHED_LINGER_MS));
        assert!(!board.gc(2000 + FINISHED_LINGER_MS - 1));
        assert!(board.gc(2000 + FINISHED_LINGER_MS));
        assert_eq!(board.next_gc_ms(), Some(1000 + STALE_AFTER_MS));
    }

    /// One event of the conversation `s1`; `helper` marks it a helper's.
    fn on(
        board: &mut SessionBoard,
        at: u64,
        event: &str,
        helper: Option<(&str, &str)>,
        extra: &str,
    ) {
        let of = helper.map_or(String::new(), |(id, kind)| {
            format!(r#","agent_id":"{id}","agent_type":"{kind}""#)
        });
        let line = format!(r#"{{"hook_event_name":"{event}","session_id":"s1"{of}{extra}}}"#);
        board.apply(&ev(&line), at);
    }

    fn call(board: &mut SessionBoard, at: u64, input: &str) {
        let extra = format!(r#","tool_name":"Agent","tool_input":{input}"#);
        on(board, at, "PreToolUse", None, &extra);
    }

    #[test]
    fn a_helpers_work_is_its_own_line_not_the_conversations_steps() {
        let mut board = SessionBoard::new();
        call(
            &mut board,
            1,
            r#"{"description":"Find the tests","subagent_type":"Explore"}"#,
        );
        let steps = board.snapshot()[0].ticker.len();
        let explore = Some(("a1", "Explore"));
        on(&mut board, 2, "SubagentStart", explore, "");
        let bash = r#","tool_name":"Bash","tool_input":{"command":"cargo test"}"#;
        on(&mut board, 3, "PreToolUse", explore, bash);
        let s = board.snapshot()[0];
        let helper = Helper {
            id: "a1".into(),
            name: "Explore".into(),
            asked: Some("Find the tests".into()),
            doing: Some("$ cargo test".into()),
            started_ms: 2,
            finished_ms: None,
        };
        assert_eq!(s.helpers, vec![helper.clone()]);
        assert_eq!(s.ticker.len(), steps);
        assert_ne!(s.current.as_deref(), Some("$ cargo test"));
        // What it changes is the request's all the same.
        let write = r#","tool_name":"Write","tool_input":{"file_path":"/p/a.rs","content":"a"}"#;
        on(&mut board, 4, "PostToolUse", explore, write);
        let s = board.snapshot()[0];
        assert_eq!(s.helpers[0].doing, None);
        assert_eq!(s.changes.len(), 1);
        on(&mut board, 5, "SubagentStop", explore, "");
        assert_eq!(board.snapshot()[0].helpers[0].finished_ms, Some(5));
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
    }

    #[test]
    fn what_a_helper_was_asked_goes_to_the_next_of_its_kind_to_start() {
        let mut board = SessionBoard::new();
        call(
            &mut board,
            1,
            r#"{"description":"Map the API","subagent_type":"Explore"}"#,
        );
        call(&mut board, 2, r#"{"description":"Write the docs"}"#);
        call(
            &mut board,
            3,
            r#"{"description":"Find the bug","subagent_type":"Explore"}"#,
        );
        on(
            &mut board,
            4,
            "SubagentStart",
            Some(("g1", "general-purpose")),
            "",
        );
        on(&mut board, 5, "SubagentStart", Some(("e1", "Explore")), "");
        // One seen first at work (Ferlo opened since) takes nothing: it is not starting.
        on(
            &mut board,
            6,
            "PreToolUse",
            Some(("e0", "Explore")),
            r#","tool_name":"Read""#,
        );
        on(&mut board, 7, "SubagentStart", Some(("e2", "Explore")), "");
        on(&mut board, 8, "SubagentStart", Some(("e3", "Explore")), "");
        let asked: Vec<_> = board.snapshot()[0]
            .helpers
            .iter()
            .map(|h| (h.id.as_str(), h.asked.as_deref()))
            .collect();
        assert_eq!(
            asked,
            [
                ("g1", Some("Write the docs")),
                ("e1", Some("Map the API")),
                ("e0", None),
                ("e2", Some("Find the bug")),
                ("e3", None),
            ]
        );
        // A call that never started is not the next request's.
        call(
            &mut board,
            9,
            r#"{"description":"Old news","subagent_type":"Explore"}"#,
        );
        on(
            &mut board,
            10,
            "UserPromptSubmit",
            None,
            r#","prompt":"next""#,
        );
        on(&mut board, 11, "SubagentStart", Some(("e4", "Explore")), "");
        assert_eq!(board.snapshot()[0].helpers[5].asked, None);
    }

    #[test]
    fn a_conversation_that_stops_waits_on_its_helpers() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "UserPromptSubmit", None, r#","prompt":"go""#);
        on(&mut board, 2, "SubagentStart", Some(("h1", "Explore")), "");
        on(
            &mut board,
            3,
            "Stop",
            None,
            r#","background_tasks":[{"id":"h1","type":"subagent"}]"#,
        );
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Working);
        assert!(s.stopped);
        assert_eq!(s.receipt, None);
        // The last one done, the conversation is, and its receipt counts their time.
        on(&mut board, 9, "SubagentStop", Some(("h1", "Explore")), "");
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Finished);
        assert!(!s.stopped);
        assert_eq!(s.receipt.as_ref().map(|r| r.took_ms), Some(8));
    }

    #[test]
    fn a_helper_that_stopped_without_a_word_does_not_hold_the_conversation() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "SubagentStart", Some(("h1", "Explore")), "");
        on(&mut board, 2, "SubagentStart", Some(("h2", "Plan")), "");
        on(&mut board, 3, "SubagentStart", Some(("h3", "Plan")), "");
        on(&mut board, 4, "SubagentStop", Some(("h3", "Plan")), "");
        // An interrupt stopped h1: Claude Code names only h2 at work.
        on(
            &mut board,
            5,
            "Stop",
            None,
            r#","background_tasks":[{"id":"h2"}]"#,
        );
        let s = board.snapshot()[0];
        let ids: Vec<_> = s.helpers.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["h2", "h3"]);
        assert!(s.stopped);
        // Nothing at work: done, whatever was thought to work.
        on(&mut board, 6, "Stop", None, r#","background_tasks":[]"#);
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Finished);
        assert_eq!(s.helpers.len(), 1);
        // A Claude Code that does not say is done at its stop, as before.
        on(&mut board, 7, "SubagentStart", Some(("h4", "Explore")), "");
        on(&mut board, 8, "Stop", None, "");
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::Finished);
        assert_eq!(s.helpers.len(), 2);
    }

    #[test]
    fn a_helper_ferlo_has_not_seen_still_holds_the_conversation() {
        let mut board = SessionBoard::new();
        let tasks = r#","background_tasks":[{"id":"p1","type":"subagent","agent_type":"Plan","description":"Plan the fix"},{"id":"b1","type":"shell","description":"npm run dev"}]"#;
        on(&mut board, 1, "Stop", None, tasks);
        let s = board.snapshot()[0];
        assert_eq!((s.state, s.stopped), (SessionState::Working, true));
        let added = Helper {
            id: "p1".into(),
            name: "Plan".into(),
            asked: Some("Plan the fix".into()),
            doing: None,
            started_ms: 1,
            finished_ms: None,
        };
        // A shell at work is not a helper: nothing waits on it.
        assert_eq!(s.helpers, vec![added]);
        on(&mut board, 2, "SubagentStop", Some(("p1", "Plan")), "");
        assert_eq!(board.snapshot()[0].state, SessionState::Finished);
    }

    #[test]
    fn a_conversation_woken_by_its_helpers_alone_is_idle_again_after_them() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "SubagentStart", Some(("h1", "Explore")), "");
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        // Not seen to stop: not done, and no receipt.
        on(&mut board, 2, "SubagentStop", Some(("h1", "Explore")), "");
        let s = board.snapshot()[0];
        assert_eq!((s.state, s.receipt.is_none()), (SessionState::Idle, true));
        // Once the conversation itself shows, its own events say how it is.
        on(&mut board, 3, "SubagentStart", Some(("h2", "Explore")), "");
        on(&mut board, 4, "PostToolUse", None, r#","tool_name":"Read""#);
        on(&mut board, 5, "SubagentStop", Some(("h2", "Explore")), "");
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
    }

    #[test]
    fn a_helper_at_work_again_takes_the_conversation_past_its_wait() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "UserPromptSubmit", None, r#","prompt":"go""#);
        let explore = Some(("e1", "Explore"));
        on(&mut board, 2, "SubagentStart", explore, "");
        let note = r#","message":"Claude needs your permission to use Bash""#;
        on(&mut board, 3, "Notification", explore, note);
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingInput);
        // Nor does the conversation's compaction forget whom it waits on.
        on(&mut board, 3, "PostCompact", None, "");
        // Another helper's work leaves the wait where it is.
        let read = r#","tool_name":"Read""#;
        on(&mut board, 4, "PostToolUse", Some(("p1", "Plan")), read);
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingInput);
        // Answered in the terminal: it runs on.
        on(
            &mut board,
            4,
            "PostToolUse",
            explore,
            r#","tool_name":"Bash""#,
        );
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        on(
            &mut board,
            5,
            "PreToolUse",
            explore,
            r#","tool_name":"AskUserQuestion""#,
        );
        on(&mut board, 6, "PreToolUse", explore, read);
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        // The conversation's own wait is its own to end.
        let idle = r#","message":"Claude is waiting for your input""#;
        on(&mut board, 7, "Notification", None, idle);
        on(&mut board, 8, "PostToolUse", explore, read);
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingInput);
    }

    #[test]
    fn a_late_event_of_a_helper_swept_at_a_stop_does_not_bring_it_back() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "SubagentStart", Some(("h1", "Explore")), "");
        on(&mut board, 2, "SubagentStart", Some(("h2", "Plan")), "");
        on(
            &mut board,
            3,
            "Stop",
            None,
            r#","background_tasks":[{"id":"h2","type":"subagent"}]"#,
        );
        on(
            &mut board,
            4,
            "PostToolUse",
            Some(("h1", "Explore")),
            r#","tool_name":"Read""#,
        );
        on(&mut board, 4, "SubagentStart", Some(("h0", "Explore")), "");
        let ids: Vec<_> = board.snapshot()[0]
            .helpers
            .iter()
            .map(|h| h.id.clone())
            .collect();
        assert_eq!(ids, ["h2"]);
        // Nor does its late notification make the conversation wait on it.
        let note = r#","message":"Claude needs your permission to use Bash""#;
        on(&mut board, 4, "Notification", Some(("h1", "Explore")), note);
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        on(&mut board, 5, "SubagentStop", Some(("h2", "Plan")), "");
        assert_eq!(board.snapshot()[0].state, SessionState::Finished);
    }

    #[test]
    fn a_helper_first_seen_asking_is_waited_on() {
        let mut board = SessionBoard::new();
        // Ferlo opened while B worked: A wakes the conversation, B is first seen asking.
        on(&mut board, 1, "SubagentStart", Some(("a1", "Explore")), "");
        let note = r#","message":"Claude needs your permission to use Bash""#;
        on(&mut board, 2, "Notification", Some(("b1", "Plan")), note);
        on(&mut board, 3, "SubagentStop", Some(("a1", "Explore")), "");
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::WaitingInput);
        assert_eq!(s.helpers.len(), 2);
    }

    #[test]
    fn a_call_that_failed_gives_what_it_asked_to_nobody() {
        let mut board = SessionBoard::new();
        let failed = r#","tool_name":"Agent","tool_input":{"description":"Delete the logs","subagent_type":"Explore"}"#;
        call(
            &mut board,
            1,
            r#"{"description":"Delete the logs","subagent_type":"Explore"}"#,
        );
        on(&mut board, 2, "PostToolUseFailure", None, failed);
        call(
            &mut board,
            3,
            r#"{"description":"Find the tests","subagent_type":"Explore"}"#,
        );
        on(&mut board, 4, "SubagentStart", Some(("e1", "Explore")), "");
        let asked = board.snapshot()[0].helpers[0].asked.clone();
        assert_eq!(asked.as_deref(), Some("Find the tests"));
    }

    #[test]
    fn the_conversations_folder_is_its_own_not_its_helpers() {
        let mut board = SessionBoard::new();
        let worktree = r#","cwd":"/worktrees/explore""#;
        // Seen first through a helper, it takes that folder until its own events come.
        on(
            &mut board,
            1,
            "SubagentStart",
            Some(("e1", "Explore")),
            worktree,
        );
        assert_eq!(
            board.snapshot()[0].cwd.as_deref(),
            Some("/worktrees/explore")
        );
        on(&mut board, 2, "PostToolUse", None, r#","cwd":"/repo/api""#);
        on(
            &mut board,
            3,
            "PreToolUse",
            Some(("e1", "Explore")),
            worktree,
        );
        assert_eq!(board.snapshot()[0].cwd.as_deref(), Some("/repo/api"));
    }

    #[test]
    fn what_a_helper_asks_of_the_user_is_the_conversations() {
        let mut board = SessionBoard::new();
        on(&mut board, 1, "SessionStart", None, "");
        let plan = Some(("p1", "Plan"));
        // Its work wakes a conversation that seemed idle.
        on(&mut board, 2, "PostToolUse", plan, r#","tool_name":"Read""#);
        assert_eq!(board.snapshot()[0].state, SessionState::Working);
        let bash = r#","tool_name":"Bash","tool_input":{"command":"rm -rf build"}"#;
        on(&mut board, 3, "PermissionRequest", plan, bash);
        let s = board.snapshot()[0];
        assert_eq!(s.state, SessionState::WaitingApproval);
        assert_eq!(s.helpers[0].doing.as_deref(), Some("$ rm -rf build"));
        on(
            &mut board,
            4,
            "PreToolUse",
            plan,
            r#","tool_name":"AskUserQuestion""#,
        );
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingApproval);
        // Another helper at work leaves the card where it is.
        on(
            &mut board,
            5,
            "PreToolUse",
            Some(("p2", "Plan")),
            r#","tool_name":"Grep""#,
        );
        assert_eq!(board.snapshot()[0].state, SessionState::WaitingApproval);
    }

    #[test]
    fn a_helper_done_goes_a_minute_later() {
        let mut board = SessionBoard::new();
        on(&mut board, 10, "SubagentStart", Some(("h1", "Explore")), "");
        on(&mut board, 20, "SubagentStop", Some(("h1", "Explore")), "");
        let goes = 20 + HELPER_LINGER_MS;
        assert_eq!(board.next_gc_ms(), Some(goes));
        assert!(!board.gc(goes - 1));
        assert!(board.gc(goes));
        assert!(board.snapshot()[0].helpers.is_empty());
        assert_eq!(board.next_gc_ms(), Some(20 + STALE_AFTER_MS));
    }

    #[test]
    fn the_helpers_list_stops_at_its_cap() {
        let mut board = SessionBoard::new();
        for n in 0..MAX_HELPERS {
            on(
                &mut board,
                1,
                "SubagentStart",
                Some((&format!("h{n}"), "Explore")),
                "",
            );
        }
        on(&mut board, 2, "SubagentStop", Some(("h3", "Explore")), "");
        // The oldest done makes room.
        on(&mut board, 3, "SubagentStart", Some(("new", "Explore")), "");
        let s = board.snapshot()[0];
        assert_eq!(s.helpers.len(), MAX_HELPERS);
        assert!(!s.helpers.iter().any(|h| h.id == "h3"));
        // All at work: one more is not kept, nor taken for the conversation.
        let steps = s.ticker.len();
        let bash = r#","tool_name":"Bash","tool_input":{"command":"ls"}"#;
        on(&mut board, 4, "PreToolUse", Some(("more", "Explore")), bash);
        let s = board.snapshot()[0];
        assert_eq!(s.helpers.len(), MAX_HELPERS);
        assert!(!s.helpers.iter().any(|h| h.id == "more"));
        assert_eq!((s.ticker.len(), s.current.as_deref()), (steps, None));
    }
}
