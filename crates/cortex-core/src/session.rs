//! The session board: one entry per (agent, session), driven by hook events.
//!
//! All methods take `now_ms` (Unix millis) instead of reading a clock, so every
//! transition is deterministic under test.

use std::collections::{HashMap, VecDeque};

use serde::Serialize;
use serde_json::Value;

use crate::diff::{self, DiffStat};
use crate::event::{AgentId, EventKind, HookEvent};

/// Sessions with no events for this long are garbage-collected.
pub const STALE_AFTER_MS: u64 = 30 * 60 * 1000;
/// How long a finished session stays visible.
pub const FINISHED_LINGER_MS: u64 = 5 * 1000;
/// Sessions beyond this are not tracked: nobody runs that many agents, and
/// the board must not grow with whatever a local process sends.
pub const MAX_SESSIONS: usize = 64;
/// Ticker history kept per session.
const TICKER_CAP: usize = 50;
/// Max distinct changed files tracked per session.
const CHANGES_CAP: usize = 200;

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
            _ => STALE_AFTER_MS,
        })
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

        if self.sessions.len() >= MAX_SESSIONS && !self.sessions.contains_key(&key) {
            return false;
        }
        let session = self
            .sessions
            .entry(key.clone())
            .or_insert_with(|| Session::new(key, now_ms));
        session.last_event_ms = now_ms;
        if let Some(cwd) = &ev.cwd {
            session.cwd = Some(cwd.clone());
        }
        if let Some(request) = &ev.request {
            session.request = Some(request.clone());
        }

        match &ev.kind {
            EventKind::SessionStart => {
                session.state = SessionState::Idle;
            }
            EventKind::UserPromptSubmit => {
                session.state = SessionState::Thinking;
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
                let label = tool_label(ev);
                session.current = Some(label.clone());
                session.push_step(now_ms, label);
            }
            EventKind::PostToolUse | EventKind::PostToolUseFailure => {
                session.state = SessionState::Working;
                if let Some((path, stat)) = edit_stat(ev) {
                    session.record_change(path, stat);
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
                session.state = SessionState::Finished;
                session.current = None;
                session.receipt = Some(session.receipt(now_ms));
            }
            EventKind::StopFailure => {
                session.state = SessionState::Error;
            }
            EventKind::SubagentStart => session.push_step(now_ms, "subagent started"),
            EventKind::SubagentStop => session.push_step(now_ms, "subagent finished"),
            EventKind::SessionEnd => unreachable!("handled above"),
            EventKind::Other(name) => {
                // Unknown events only bump liveness; they never change state.
                let _ = name;
                return false;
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

    /// Drop stale sessions and expired `Finished` ones. Returns `true` when
    /// something was removed.
    pub fn gc(&mut self, now_ms: u64) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|_, s| now_ms < s.expires_ms());
        self.sessions.len() != before
    }

    /// When [`gc`](Self::gc) will next have something to remove.
    pub fn next_gc_ms(&self) -> Option<u64> {
        self.sessions.values().map(Session::expires_ms).min()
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
}
