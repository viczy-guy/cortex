//! One conversation's history (#262), read only when you open it: what you
//! wrote and its answers, each command or file it touched folded into one
//! line, the helpers it called, what you allowed, the pull request it opened
//! and its errors. Only the last messages are kept while the file is read,
//! line after line: a conversation can run to hundreds of megabytes. A field
//! new or missing is let be; a line, or a Codex item, of another shape is
//! skipped.

use super::{is_id, own_words, words, Agent, Pull, MAX_ID, MAX_PATH};
use crate::github::is_github_url;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

mod codex;
mod read;

use read::{Head, Lenient, Lines, Parts, Text};

/// A message, at most: the island is no reader for a book.
pub const MAX_TEXT: usize = 4_000;
/// What a folded line names (a command's first line, a file), at most.
pub const MAX_WHAT: usize = 200;
/// A failure's first words, at most.
pub const MAX_ERROR: usize = 300;
/// The last messages one reading keeps, at most.
pub const MAX_WANTED: u32 = 10_000;
/// Entries kept for each message wanted, at most: a long run of tools with
/// no word between them keeps only its last ones.
const PER_MESSAGE: usize = 50;

/// One thing in the history, in the order it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// What you wrote; `image` when a picture came with it, or alone.
    You { text: String, image: bool },
    /// Its answer.
    Agent { text: String },
    /// A command it ran or a file it touched, on one line.
    Tool(Tool),
    /// A helper it called: its kind, what it was asked, how many steps it took.
    Helper {
        name: String,
        ask: String,
        steps: Option<u32>,
        ok: Option<bool>,
    },
    /// A pull request it opened.
    Pull(Pull),
    /// The agent's own failure (its API), not a command's.
    Error { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tool {
    pub did: Did,
    pub what: String,
    /// Done, failed, or no answer yet (still running, or cut).
    pub ok: Option<bool>,
    pub added: u32,
    pub removed: u32,
    /// You allowed it, or refused it, when it asked (Claude Code's hooks: Ferlo's card).
    pub asked: Option<bool>,
    /// Why it failed: its first words.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Did {
    Ran,
    Read,
    Edited,
    Created,
    Deleted,
    Searched,
    Fetched,
    Used,
}

/// The last messages and what came between them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct History {
    pub entries: Vec<Entry>,
    /// Messages before the first shown: "Show the earlier ones".
    pub earlier: u32,
}

/// A conversation's file read so far, keeping its last `wanted` messages.
#[derive(Debug)]
pub struct HistoryScan {
    wanted: usize,
    entries: VecDeque<Entry>,
    /// Messages among `entries`.
    kept: usize,
    earlier: u32,
    /// Entries let go before `entries[0]`.
    gone: usize,
    /// Each tool's entry by its id, counted from the first ever.
    tools: HashMap<String, usize>,
    pulls: HashSet<String>,
    /// Where it ran: paths in it are shown from there.
    folder: Option<String>,
    /// The Codex writes its messages as items now; older versions as events.
    codex_items: bool,
}

impl HistoryScan {
    pub fn new(wanted: u32) -> Self {
        Self {
            wanted: wanted.clamp(1, MAX_WANTED) as usize,
            entries: VecDeque::new(),
            kept: 0,
            earlier: 0,
            gone: 0,
            tools: HashMap::new(),
            pulls: HashSet::new(),
            folder: None,
            codex_items: false,
        }
    }

    pub fn history(self) -> History {
        History {
            entries: self.entries.into(),
            earlier: self.earlier,
        }
    }

    /// One line of a Claude Code conversation's file.
    pub fn feed_claude(&mut self, line: &[u8]) {
        let Ok(line) = serde_json::from_slice::<ClaudeLine>(line) else {
            return;
        };
        // A helper's own lines (older versions kept them here): its block says it.
        if line.is_sidechain {
            return;
        }
        match line.kind.as_str() {
            "pr-link" => {
                if let (Some(number), Some(repo), Some(url)) =
                    (line.pr_number, line.pr_repository, line.pr_url)
                {
                    self.pull(Pull { repo, number, url });
                }
            }
            "attachment" => {
                if let Some(Lenient(Some(attachment))) = line.attachment {
                    self.attachment(attachment);
                }
            }
            kind @ ("user" | "assistant") => {
                if self.folder.is_none() {
                    self.folder = line.cwd.filter(|c| !c.is_empty() && c.len() <= MAX_PATH);
                }
                let parts = line.message.and_then(|m| m.content).unwrap_or_default().0;
                if kind == "assistant" {
                    self.answered(parts, line.is_api_error_message);
                } else if !(line.is_meta || line.is_compact_summary) {
                    self.said(parts, line.tool_use_result.and_then(|o| o.0));
                }
            }
            _ => {}
        }
    }

    /// Kept, letting go of the oldest message (and what came after it,
    /// until the next) past `wanted`; its index from the first ever.
    fn push(&mut self, entry: Entry) -> usize {
        if is_message(&entry) {
            self.kept += 1;
        }
        self.entries.push_back(entry);
        while self.kept > self.wanted {
            while let Some(gone) = self.entries.pop_front() {
                self.gone += 1;
                if is_message(&gone) {
                    self.kept -= 1;
                    self.earlier = self.earlier.saturating_add(1);
                    break;
                }
            }
            while self.entries.front().is_some_and(|e| !is_message(e)) {
                self.entries.pop_front();
                self.gone += 1;
            }
        }
        while self.entries.len() > self.wanted.saturating_mul(PER_MESSAGE) {
            if let Some(gone) = self.entries.pop_front() {
                self.gone += 1;
                if is_message(&gone) {
                    self.kept -= 1;
                    self.earlier = self.earlier.saturating_add(1);
                }
            }
        }
        // The ids of tools let go, now and then: the map stays the size of what is kept.
        if self.tools.len() > 2 * self.entries.len() + 64 {
            let gone = self.gone;
            self.tools.retain(|_, at| *at >= gone);
        }
        self.gone + self.entries.len() - 1
    }

    /// A tool's entry, while it is kept.
    fn tool_mut(&mut self, id: &str) -> Option<&mut Entry> {
        let at = self.tools.get(id)?.checked_sub(self.gone)?;
        self.entries.get_mut(at)
    }

    /// Your turn: your words (Claude Code's own blocks left out), or a
    /// tool's answer, never both as a message.
    fn said(&mut self, parts: Vec<Part>, mut outcome: Option<Outcome>) {
        let (mut texts, mut image, mut tool) = (Vec::new(), false, false);
        for part in parts {
            match part.kind.as_str() {
                "tool_result" => {
                    tool = true;
                    self.result(&part, outcome.take());
                }
                "image" | "local_image" => image = true,
                kind if kind.eq_ignore_ascii_case("text") => {
                    if let Some(words) = part.text.as_deref().and_then(own_words) {
                        texts.push(words.to_owned());
                    }
                }
                _ => {}
            }
        }
        if !tool && (!texts.is_empty() || image) {
            self.push(Entry::You {
                text: cut(&texts.join("\n\n"), MAX_TEXT),
                image,
            });
        }
    }

    /// Its turn: its words, and the tools it called, in their order.
    fn answered(&mut self, parts: Vec<Part>, failed: bool) {
        let mut texts = Vec::new();
        for part in parts {
            if part.kind == "tool_use" {
                self.words(&mut texts, failed);
                let input = part.input.and_then(|i| i.0).unwrap_or_default();
                let entry = claude_tool(
                    part.name.as_deref().unwrap_or_default(),
                    input,
                    self.folder.as_deref(),
                );
                let at = self.push(entry);
                if let Some(id) = part.id.filter(|id| id.len() <= MAX_ID) {
                    self.tools.insert(id, at);
                }
            } else if part.kind.eq_ignore_ascii_case("text") {
                texts.extend(part.text.filter(|t| !t.trim().is_empty()));
            }
        }
        self.words(&mut texts, failed);
    }

    fn words(&mut self, texts: &mut Vec<String>, failed: bool) {
        if texts.is_empty() {
            return;
        }
        let text = cut(&texts.join("\n\n"), MAX_TEXT);
        texts.clear();
        self.push(if failed {
            Entry::Error { text }
        } else {
            Entry::Agent { text }
        });
    }

    /// A tool's answer: done or failed, and what it changed.
    fn result(&mut self, part: &Part, outcome: Option<Outcome>) {
        let failed = part.is_error.unwrap_or(false);
        let error = part.content.as_ref().map(|head| error_words(&head.0));
        let Some(entry) = part.tool_use_id.as_deref().and_then(|id| self.tool_mut(id)) else {
            return;
        };
        match entry {
            Entry::Tool(tool) => {
                // Gone on in the background (asked to, or past its time): no answer yet.
                let later = outcome
                    .as_ref()
                    .is_some_and(|o| o.background_task_id.0.is_some());
                tool.ok = (failed || !later).then_some(!failed);
                if failed && tool.asked != Some(false) {
                    tool.error = error.filter(|e| !e.is_empty());
                }
                let Some(outcome) = outcome else { return };
                let (added, removed) = outcome
                    .structured_patch
                    .iter()
                    .flatten()
                    .flat_map(|hunk| &hunk.lines)
                    .fold((0u32, 0u32), |(a, r), line| match line.as_bytes().first() {
                        Some(b'+') => (a.saturating_add(1), r),
                        Some(b'-') => (a, r.saturating_add(1)),
                        _ => (a, r),
                    });
                (tool.added, tool.removed) = (added, removed);
                match outcome.kind.0.as_deref() {
                    Some("create") => {
                        tool.did = Did::Created;
                        if added == 0 {
                            tool.added = outcome.content.0;
                        }
                    }
                    Some("update") if tool.did == Did::Created => tool.did = Did::Edited,
                    _ => {}
                }
            }
            Entry::Helper { ok, steps, .. } => {
                let outcome = outcome.unwrap_or_default();
                *ok = if failed {
                    Some(false)
                } else {
                    // Started in the background (`async_launched`), it is not done
                    // yet; an older version says nothing of it.
                    match outcome.status.0.as_deref() {
                        None | Some("completed") => Some(true),
                        Some(_) => None,
                    }
                };
                *steps = outcome
                    .total_tool_use_count
                    .map(|n| u32::try_from(n).unwrap_or(u32::MAX));
            }
            _ => {}
        }
    }

    fn attachment(&mut self, attachment: Attachment) {
        match attachment.kind.0.as_deref() {
            // Asked through a hook (Ferlo's card) and answered there.
            Some("hook_permission_decision")
                if attachment.hook_event.0.as_deref() == Some("PermissionRequest") =>
            {
                let allowed = match attachment.decision.0.as_deref() {
                    Some("allow") => true,
                    Some("deny") => false,
                    _ => return,
                };
                let id = attachment.tool_use_id.0.unwrap_or_default();
                if let Some(Entry::Tool(tool)) = self.tool_mut(&id) {
                    tool.asked = Some(allowed);
                    // The refusal says it: no failure of its own.
                    if !allowed {
                        tool.error = None;
                    }
                }
            }
            // What you wrote while it worked: it reached it mid-turn.
            Some("queued_command")
                if attachment.command_mode.0.as_deref() == Some("prompt")
                    && !attachment.is_meta.unwrap_or(false) =>
            {
                self.said(attachment.prompt.unwrap_or_default().0, None);
            }
            _ => {}
        }
    }

    /// Shown once, where it was first linked.
    fn pull(&mut self, pull: Pull) {
        if is_github_url(&pull.url)
            && pull.repo.len() <= MAX_PATH
            && self.pulls.insert(pull.url.clone())
        {
            self.push(Entry::Pull(pull));
        }
    }
}

fn is_message(entry: &Entry) -> bool {
    matches!(entry, Entry::You { .. } | Entry::Agent { .. })
}

fn tool(did: Did, what: String, ok: Option<bool>, error: Option<String>) -> Entry {
    Entry::Tool(Tool {
        did,
        what,
        ok,
        added: 0,
        removed: 0,
        asked: None,
        error: error.filter(|e| !e.is_empty()),
    })
}

/// Claude Code's tools, by name; one not known is "Used", named.
fn claude_tool(name: &str, input: Input, folder: Option<&str>) -> Entry {
    let path = |path: Text| shown_path(&path.0.unwrap_or_default(), folder);
    let line = |text: Text| first_line(&text.0.unwrap_or_default());
    let (did, what) = match name {
        "Bash" => (Did::Ran, line(input.command)),
        "Read" => (Did::Read, path(input.file_path)),
        "Edit" | "MultiEdit" => (Did::Edited, path(input.file_path)),
        "NotebookEdit" => (Did::Edited, path(input.notebook_path)),
        // Its answer says when it was an update.
        "Write" => (Did::Created, path(input.file_path)),
        "Glob" | "Grep" => (Did::Searched, line(input.pattern)),
        "WebSearch" => (Did::Searched, line(input.query)),
        "WebFetch" => (Did::Fetched, line(input.url)),
        "Agent" | "Task" => {
            let kind = line(input.subagent_type);
            return Entry::Helper {
                name: if kind.is_empty() {
                    "general-purpose".into()
                } else {
                    kind
                },
                ask: line(input.description),
                steps: None,
                ok: None,
            };
        }
        _ => (Did::Used, words(name, MAX_WHAT)),
    };
    tool(did, what, None, None)
}

/// What continues the conversation from a terminal, as "Copy the command"
/// gives it: its folder quoted for the shell (PowerShell on Windows).
/// `None` for an id that could pass for an option, or with no folder: it
/// would go on wherever it is typed.
pub fn resume_command(agent: Agent, folder: &str, id: &str, windows: bool) -> Option<String> {
    let args = resume_args(agent, id)?;
    if folder.is_empty() {
        return None;
    }
    let program = match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
    };
    let run = format!("{program} {}", args.join(" "));
    Some(if windows {
        // Inside single quotes PowerShell reads only a quote, straight or curly: doubled.
        let mut quoted = String::with_capacity(folder.len() + 2);
        for c in folder.chars() {
            quoted.push(c);
            if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
                quoted.push(c);
            }
        }
        // Stopped there when the folder is gone: never the agent elsewhere.
        format!("Set-Location -LiteralPath '{quoted}' -ErrorAction Stop; {run}")
    } else {
        format!("cd '{}' && {run}", folder.replace('\'', r"'\''"))
    })
}

/// The agent's arguments that continue the conversation `id`: an id, never
/// an option (it starts with a letter or a digit).
pub fn resume_args(agent: Agent, id: &str) -> Option<[&str; 2]> {
    let plain = is_id(id) && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric);
    plain.then_some(match agent {
        Agent::Claude => ["--resume", id],
        Agent::Codex => ["resume", id],
    })
}

/// A path from the conversation's folder when it is in it.
fn shown_path(path: &str, folder: Option<&str>) -> String {
    let inside = folder
        .filter(|f| !f.is_empty())
        .and_then(|f| path.strip_prefix(f.trim_end_matches(['/', '\\'])))
        .and_then(|rest| rest.strip_prefix(['/', '\\']))
        .filter(|rest| !rest.is_empty());
    words(inside.unwrap_or(path), MAX_WHAT)
}

/// The first line said, "…" after it when more followed.
fn first_line(text: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return String::new();
    };
    let mut shown = words(first, MAX_WHAT);
    if lines.next().is_some() && !shown.ends_with('…') {
        shown.push_str(" …");
    }
    shown
}

/// Its text as written, line breaks kept, at most `max` characters.
fn cut(text: &str, max: usize) -> String {
    let clean: String = text
        .trim()
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    if clean.chars().count() <= max {
        return clean;
    }
    let mut cut: String = clean.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// A failure's first lines, on one.
fn error_words(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(3)
        .collect();
    words(&lines.join(" · "), MAX_ERROR)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeLine {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    is_meta: bool,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(default)]
    is_compact_summary: bool,
    #[serde(default)]
    is_api_error_message: bool,
    #[serde(default)]
    message: Option<Message>,
    #[serde(default)]
    tool_use_result: Option<Lenient<Outcome>>,
    #[serde(default)]
    attachment: Option<Lenient<Attachment>>,
    #[serde(default)]
    pr_number: Option<u64>,
    #[serde(default)]
    pr_repository: Option<String>,
    #[serde(default)]
    pr_url: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    content: Option<Parts>,
}

#[derive(Default, Deserialize)]
struct Part {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    input: Option<Lenient<Input>>,
    #[serde(default)]
    tool_use_id: Option<String>,
    #[serde(default)]
    is_error: Option<bool>,
    #[serde(default)]
    content: Option<Head>,
}

impl Part {
    fn text(text: Option<String>) -> Self {
        Self {
            kind: "text".into(),
            text,
            ..Self::default()
        }
    }
}

/// What a tool was asked: only what its line shows.
#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    command: Text,
    #[serde(default)]
    file_path: Text,
    #[serde(default)]
    notebook_path: Text,
    #[serde(default)]
    pattern: Text,
    #[serde(default)]
    url: Text,
    #[serde(default)]
    query: Text,
    #[serde(default)]
    subagent_type: Text,
    #[serde(default)]
    description: Text,
}

/// Claude Code's own account of a tool's answer (`toolUseResult`).
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Outcome {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    structured_patch: Option<Vec<Hunk>>,
    /// A file written whole: its lines.
    #[serde(default)]
    content: Lines,
    #[serde(default)]
    status: Text,
    #[serde(default)]
    total_tool_use_count: Option<u64>,
    /// A command gone on in the background: it has no answer yet.
    #[serde(default)]
    background_task_id: Text,
}

#[derive(Deserialize)]
struct Hunk {
    #[serde(default)]
    lines: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attachment {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    decision: Text,
    #[serde(default)]
    hook_event: Text,
    #[serde(rename = "toolUseID", default)]
    tool_use_id: Text,
    #[serde(default)]
    command_mode: Text,
    #[serde(default)]
    is_meta: Option<bool>,
    #[serde(default)]
    prompt: Option<Parts>,
}

#[cfg(test)]
mod tests;
