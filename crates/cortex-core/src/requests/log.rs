//! What Ferlo keeps of requests: each one's record, the box's last choices,
//! the saved file and the conversations (#225).

use super::*;

/// Where a request is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    /// Waiting its turn: [`MAX_RUNNING`] are running.
    Waiting,
    Running,
    Done,
    Failed,
    /// Stopped by you, or by Ferlo closing.
    Stopped,
}

impl RunState {
    pub fn is_over(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Stopped)
    }
}

/// A request, as the island shows it and the log keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub agent: Agent,
    #[serde(default)]
    pub model: String,
    /// The mode it ran in (#219); `None` before there was a choice.
    #[serde(default, deserialize_with = "saved_mode")]
    pub mode: Option<Mode>,
    pub folder: String,
    pub prompt: String,
    pub started_ms: u64,
    #[serde(default)]
    pub ended_ms: Option<u64>,
    pub state: RunState,
    /// The agent's answer: its last text, or Claude's result.
    #[serde(default)]
    pub answer: String,
    /// The agent's conversation, to go on with it.
    #[serde(default)]
    pub session: Option<String>,
    /// The conversation it belongs to (#225): the first request's id; `None`
    /// for a first request, which is its own.
    #[serde(default)]
    pub chat: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
    /// Actions refused: by you, by the card's wait, or by Codex's sandbox.
    #[serde(default)]
    pub refused: u32,
    /// Cards nobody answered in [`CARD_WAIT_MS`].
    #[serde(default)]
    pub unanswered: u32,
    #[serde(default)]
    pub error: Option<String>,
    /// What it is doing, while it runs.
    #[serde(default)]
    pub current: Option<String>,
    /// The mini reviewer was on when you asked (Claude Code only).
    #[serde(default)]
    pub reviewer: bool,
    /// What the reviewer found, once it ran.
    #[serde(default)]
    pub review: Option<Review>,
    /// The run said it went through (Claude's `result`, Codex's turn).
    #[serde(skip)]
    pub succeeded: bool,
    /// Claude's file changes asked for and not answered yet: (call, path,
    /// change).
    #[serde(skip)]
    pub editing: Vec<(String, String, String)>,
    /// The changes that went through, as diff lines, for the reviewer: in
    /// memory only, within [`MAX_DIFF_BYTES`].
    #[serde(skip)]
    pub changes: String,
}

impl Record {
    pub fn new(
        id: String,
        agent: Agent,
        model: &str,
        folder: &str,
        prompt: &str,
        now_ms: u64,
    ) -> Self {
        Self {
            id,
            agent,
            model: model.to_owned(),
            mode: None,
            folder: folder.to_owned(),
            prompt: prompt.to_owned(),
            started_ms: now_ms,
            ended_ms: None,
            state: RunState::Waiting,
            answer: String::new(),
            session: None,
            chat: None,
            files: Vec::new(),
            refused: 0,
            unanswered: 0,
            error: None,
            current: None,
            reviewer: false,
            review: None,
            succeeded: false,
            editing: Vec::new(),
            changes: String::new(),
        }
    }

    /// The conversation it belongs to (#225).
    pub fn chat_id(&self) -> &str {
        self.chat.as_deref().unwrap_or(&self.id)
    }

    /// The first request of its conversation, which names it.
    pub fn starts_chat(&self) -> bool {
        self.chat_id() == self.id
    }

    /// The same request with its prompt and answer cut at `max` characters:
    /// what the island needs of an older message, every time it is told.
    pub fn shortened(&self, max: usize) -> Record {
        let mut short = self.clone();
        short.prompt = cap(&self.prompt, max);
        short.answer = cap(&self.answer, max);
        short
    }

    /// The reviewer runs after a Claude Code request that went through and
    /// changed files, when it was on (ADR 0006, 12). Never after a plan: its
    /// only file is the plan itself, in Claude Code's own folder (#219).
    pub fn wants_review(&self) -> bool {
        self.reviewer
            && self.agent == Agent::ClaudeCode
            && self.mode != Some(Mode::Plan)
            && self.state == RunState::Done
            && !self.files.is_empty()
            && self.review.is_none()
    }

    /// Take in what one line of output said.
    pub fn apply(&mut self, update: &Update) {
        match update {
            Update::Session(id) => {
                self.session.get_or_insert_with(|| id.clone());
            }
            Update::Tool { name, detail } => {
                self.current = Some(if detail.is_empty() {
                    name.clone()
                } else {
                    cap(&format!("{name} · {detail}"), MAX_LINE_CHARS)
                });
            }
            Update::File(path) => self.changed(path),
            Update::Editing { id, path, change } => {
                if self.editing.len() < MAX_FILES {
                    self.editing
                        .push((id.clone(), path.clone(), change.clone()));
                }
            }
            Update::ToolResult { id, ok } => {
                if let Some(at) = self.editing.iter().position(|(call, ..)| call == id) {
                    let (_, path, change) = self.editing.remove(at);
                    if *ok {
                        self.changed(&path);
                        self.add_change(&path, &change);
                    }
                }
            }
            Update::Text(text) => self.answer = text.clone(),
            Update::Result {
                ok,
                answer,
                refused,
            } => {
                self.succeeded = *ok;
                if let Some(answer) = answer.as_ref().filter(|a| !a.trim().is_empty()) {
                    self.answer = answer.clone();
                }
                self.refused = self.refused.saturating_add(*refused);
                if !ok && self.error.is_none() {
                    self.error = Some(first_line(&self.answer, MAX_LINE_CHARS));
                }
            }
            Update::Error(reason) => {
                self.error.get_or_insert_with(|| reason.clone());
            }
        }
    }

    fn changed(&mut self, path: &str) {
        if self.files.len() < MAX_FILES && !self.files.iter().any(|f| f == path) {
            self.files.push(path.to_owned());
        }
    }

    /// A change that went through, for the reviewer: only one inside the
    /// request's folder (one you allowed elsewhere is not its to read).
    fn add_change(&mut self, path: &str, change: &str) {
        let inside = std::path::Path::new(path)
            .strip_prefix(&self.folder)
            .is_ok_and(|rest| {
                rest.components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            });
        if !inside || change.is_empty() || self.changes.ends_with(CUT) {
            return;
        }
        let room = MAX_DIFF_BYTES.saturating_sub(self.changes.len());
        let entry = cut(format!("--- {path}\n{change}"), room);
        self.changes.push_str(&entry);
    }

    /// The process ended: done when the run said it went through, stopped
    /// when you stopped it, failed otherwise, with the CLI's last words.
    pub fn finish(&mut self, now_ms: u64, stopped: bool, stderr: &str) {
        self.ended_ms = Some(now_ms);
        self.current = None;
        // Edits never answered went nowhere: their text is not kept.
        self.editing.clear();
        self.state = if stopped {
            RunState::Stopped
        } else if self.succeeded {
            RunState::Done
        } else {
            RunState::Failed
        };
        if self.state == RunState::Failed && self.error.as_deref().is_none_or(str::is_empty) {
            let said = stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            self.error = Some(cap(said.trim(), MAX_LINE_CHARS));
        }
    }
}

/// The last choices in the box, to open it as you left it: each agent's
/// model, mode and effort (#219; `None` and "" are the agent's own).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    #[serde(default)]
    pub agent: Option<Agent>,
    #[serde(default)]
    pub claude_model: String,
    #[serde(default)]
    pub codex_model: String,
    #[serde(default, deserialize_with = "saved_mode")]
    pub claude_mode: Option<Mode>,
    #[serde(default, deserialize_with = "saved_mode")]
    pub codex_mode: Option<Mode>,
    #[serde(default)]
    pub claude_effort: String,
    #[serde(default)]
    pub codex_effort: String,
    #[serde(default)]
    pub folder: Option<String>,
}

impl Last {
    /// What a request just sent leaves as the box's choices for its agent.
    pub fn remember(&mut self, agent: Agent, model: &str, mode: Mode, effort: &str) {
        self.agent = Some(agent);
        let (kept_model, kept_mode, kept_effort) = match agent {
            Agent::ClaudeCode => (
                &mut self.claude_model,
                &mut self.claude_mode,
                &mut self.claude_effort,
            ),
            Agent::Codex => (
                &mut self.codex_model,
                &mut self.codex_mode,
                &mut self.codex_effort,
            ),
        };
        model.clone_into(kept_model);
        *kept_mode = Some(mode);
        effort.clone_into(kept_effort);
    }
}

/// What Ferlo keeps about requests, in a private file of its data folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    #[serde(default)]
    pub log: Vec<Record>,
    #[serde(default)]
    pub trusted: Vec<String>,
    #[serde(default)]
    pub last: Last,
    #[serde(default)]
    pub reviewer: Reviewer,
    /// The conversations you renamed (#225): conversation id, name.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// The folders asked in last, newest first: the box's menu, which
    /// outlives the conversations dropped.
    #[serde(default)]
    pub recent: Vec<String>,
}

/// Lenient: a broken entry is dropped, the rest kept. A request still
/// running when Ferlo closed is over: it is told as stopped.
pub fn saved_from_json(text: &str, now_ms: u64) -> Saved {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Saved::default();
    };
    let mut log: Vec<Record> = value
        .get("log")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| serde_json::from_value::<Record>(v.clone()).ok())
        .filter(|r| is_request_id(&r.id) && !r.folder.is_empty())
        .collect();
    let skip = log.len().saturating_sub(MAX_LOG);
    log.drain(..skip);
    for record in &mut log {
        record.prompt = cap(&record.prompt, MAX_PROMPT_CHARS);
        record.answer = cap(&record.answer, MAX_ANSWER_CHARS);
        record.files.truncate(MAX_FILES);
        if !record.state.is_over() {
            record.state = RunState::Stopped;
            record.ended_ms = Some(record.ended_ms.unwrap_or(now_ms));
            record.current = None;
        }
    }
    let mut trusted: Vec<String> = value
        .get("trusted")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect();
    let skip = trusted.len().saturating_sub(MAX_TRUSTED);
    trusted.drain(..skip);
    let last = value
        .get("last")
        .and_then(|l| serde_json::from_value::<Last>(l.clone()).ok())
        .map(|mut last| {
            if !valid_model(&last.claude_model) {
                last.claude_model.clear();
            }
            if !valid_model(&last.codex_model) {
                last.codex_model.clear();
            }
            if !valid_effort(&last.claude_effort) {
                last.claude_effort.clear();
            }
            if !valid_effort(&last.codex_effort) {
                last.codex_effort.clear();
            }
            if last.codex_mode.is_some_and(|m| !m.fits(Agent::Codex)) {
                last.codex_mode = None;
            }
            last
        })
        .unwrap_or_default();
    let reviewer = value
        .get("reviewer")
        .and_then(|r| serde_json::from_value::<Reviewer>(r.clone()).ok())
        .map(Reviewer::clean)
        .unwrap_or_default();
    for record in &mut log {
        if let Some(review) = &mut record.review {
            if review.state == ReviewState::Running {
                review.state = ReviewState::Failed;
                review.error.get_or_insert_with(|| "stopped".into());
            }
        }
        if record.chat.as_deref().is_some_and(|c| !is_request_id(c)) {
            record.chat = None;
        }
    }
    // Before conversations, "Reply" left requests of the same session apart:
    // they are one conversation, so going on with either joins the same one.
    let mut sessions: Vec<(Agent, String, String, String)> = Vec::new();
    for record in &mut log {
        let Some(session) = record.session.clone() else {
            continue;
        };
        let known = sessions
            .iter()
            .find(|(a, f, s, _)| *a == record.agent && *f == record.folder && *s == session)
            .map(|(_, _, _, chat)| chat.clone());
        match known {
            Some(chat) if record.chat.is_none() && chat != record.id => record.chat = Some(chat),
            Some(_) => {}
            None => sessions.push((
                record.agent,
                record.folder.clone(),
                session,
                record.chat_id().to_owned(),
            )),
        }
    }
    let mut recent: Vec<String> = value
        .get("recent")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|f| !f.is_empty())
        .map(str::to_owned)
        .collect();
    recent.dedup();
    recent.truncate(MAX_RECENT_FOLDERS);
    let names = value
        .get("names")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(chat, _)| is_request_id(chat) && log.iter().any(|r| r.chat_id() == *chat))
        .filter_map(|(chat, name)| Some((chat.clone(), clean_chat_name(name.as_str()?)?)))
        .collect();
    Saved {
        log,
        trusted,
        last,
        reviewer,
        names,
        recent,
    }
}

pub fn saved_to_json(saved: &Saved) -> String {
    json_within(saved, MAX_SAVED_BYTES)
}

/// The saved file, its oldest requests going first until it fits in
/// `max` bytes (never the newest one): a file cut short at launch would lose
/// the trusted folders and the reviewer's settings with it.
pub(super) fn json_within(saved: &Saved, max: usize) -> String {
    let skip = saved.log.len().saturating_sub(MAX_LOG);
    let mut trimmed = Saved {
        log: saved.log[skip..].to_vec(),
        ..saved.clone()
    };
    loop {
        let text = serde_json::to_string_pretty(&trimmed).unwrap_or_else(|_| "{}".into());
        if text.len() <= max || trimmed.log.len() <= 1 {
            return text;
        }
        trimmed.log.remove(0);
    }
}

impl Saved {
    /// Keep the [`MAX_CHATS`] newest conversations, each with its last
    /// [`MAX_CHAT_MESSAGES`], and [`MAX_LOG`] requests in all, the oldest
    /// going first (#225). One still running or waiting, or still being
    /// reviewed, is never the one dropped.
    pub fn trim(&mut self) {
        let ended = |r: &Record| {
            r.state.is_over()
                && r.review
                    .as_ref()
                    .is_none_or(|v| v.state != ReviewState::Running)
        };
        let kept: Vec<String> = chat_order(&self.log).into_iter().take(MAX_CHATS).collect();
        self.log
            .retain(|r| !ended(r) || kept.iter().any(|c| c == r.chat_id()));
        for chat in &kept {
            let mut extra = self
                .log
                .iter()
                .filter(|r| r.chat_id() == chat)
                .count()
                .saturating_sub(MAX_CHAT_MESSAGES);
            // Its first request stays: it names the conversation.
            self.log.retain(|r| {
                let drop = extra > 0 && r.chat_id() == chat && !r.starts_chat() && ended(r);
                extra -= usize::from(drop);
                !drop
            });
        }
        while self.log.len() > MAX_LOG {
            let next = self
                .log
                .iter()
                .position(|r| ended(r) && !r.starts_chat())
                .or_else(|| self.log.iter().position(ended));
            match next {
                Some(at) => {
                    self.log.remove(at);
                }
                None => break,
            }
        }
        let log = &self.log;
        self.names
            .retain(|chat, _| log.iter().any(|r| r.chat_id() == chat));
    }

    /// The conversation a request going on with `session` joins: the one of
    /// the newest request that had it, with the same agent, there. `None`:
    /// not a conversation this log started.
    pub fn chat_of_session(&self, agent: Agent, folder: &str, session: &str) -> Option<String> {
        self.log
            .iter()
            .rev()
            .find(|r| {
                r.agent == agent && r.folder == folder && r.session.as_deref() == Some(session)
            })
            .map(|r| r.chat_id().to_owned())
    }

    /// A request of this conversation is still waiting or running: another
    /// one would talk over it.
    pub fn chat_busy(&self, chat: &str) -> bool {
        self.log
            .iter()
            .any(|r| r.chat_id() == chat && !r.state.is_over())
    }

    /// Your name for a conversation; an empty one gives it back its first
    /// message. `false`: no such conversation.
    pub fn rename(&mut self, chat: &str, name: &str) -> bool {
        if !self.log.iter().any(|r| r.chat_id() == chat) {
            return false;
        }
        match clean_chat_name(name) {
            Some(name) => {
                self.names.insert(chat.to_owned(), name);
            }
            None => {
                self.names.remove(chat);
            }
        }
        true
    }

    pub fn is_trusted(&self, folder: &str) -> bool {
        self.trusted.iter().any(|f| f == folder)
    }

    pub fn trust(&mut self, folder: &str) {
        if !self.is_trusted(folder) {
            self.trusted.push(folder.to_owned());
        }
        let skip = self.trusted.len().saturating_sub(MAX_TRUSTED);
        self.trusted.drain(..skip);
    }

    /// A request asked in `folder`: first in the box's menu.
    pub fn note_folder(&mut self, folder: &str) {
        self.recent.retain(|f| f != folder);
        self.recent.insert(0, folder.to_owned());
        self.recent.truncate(MAX_RECENT_FOLDERS);
    }

    /// The folders asked from last, newest first, each once.
    pub fn recent_folders(&self, max: usize) -> Vec<String> {
        let mut folders: Vec<String> = Vec::new();
        let from_log = self.log.iter().rev().map(|r| &r.folder);
        for folder in self.recent.iter().chain(from_log) {
            if folders.len() == max {
                break;
            }
            if !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
        folders
    }
}

/// The conversations, newest first: each one's id, where its last request
/// stands in the log.
pub(super) fn chat_order(log: &[Record]) -> Vec<String> {
    let mut order: Vec<String> = Vec::new();
    for record in log.iter().rev() {
        if !order.iter().any(|c| c == record.chat_id()) {
            order.push(record.chat_id().to_owned());
        }
    }
    order
}

/// A conversation name you typed: one line, no control characters, at most
/// [`MAX_CHAT_NAME`] characters. `None`: nothing left.
pub fn clean_chat_name(text: &str) -> Option<String> {
    let line = text
        .split_whitespace()
        .map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!line.is_empty()).then(|| cap(&line, MAX_CHAT_NAME))
}

/// A conversation (#225), as the island lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chat {
    pub id: String,
    /// Yours, or its first message's first line.
    pub name: String,
    pub named: bool,
    pub agent: Agent,
    pub folder: String,
    /// Its requests' ids, oldest first.
    pub records: Vec<String>,
    /// One of its requests is still waiting or running: one message at a time.
    pub busy: bool,
    /// The session to go on with: the newest request's that has one.
    pub session: Option<String>,
}

/// The `max` newest conversations, newest first, and any older one still
/// going, so its Stop stays in sight.
pub fn chats(saved: &Saved, max: usize) -> Vec<Chat> {
    chat_order(&saved.log)
        .into_iter()
        .enumerate()
        .filter(|(at, id)| *at < max || saved.chat_busy(id))
        .filter_map(|(_, id)| {
            let records: Vec<&Record> = saved.log.iter().filter(|r| r.chat_id() == id).collect();
            let first = records.first()?;
            let named = saved.names.get(&id);
            Some(Chat {
                busy: records.iter().any(|r| !r.state.is_over()),
                session: records.iter().rev().find_map(|r| r.session.clone()),
                name: named
                    .cloned()
                    .unwrap_or_else(|| first_line(&first.prompt, MAX_CHAT_NAME)),
                named: named.is_some(),
                agent: first.agent,
                folder: first.folder.clone(),
                records: records.iter().map(|r| r.id.clone()).collect(),
                id,
            })
        })
        .collect()
}
