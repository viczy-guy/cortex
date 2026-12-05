//! One conversation's history (#262), read only when you open it: what you
//! wrote and its answers, each command or file it touched folded into one
//! line, the helpers it called, what you allowed, the pull request it opened
//! and its errors. Only the last messages are kept while the file is read,
//! line after line: a conversation can run to hundreds of megabytes. A field
//! new, missing or of another kind is let be; an odd line is skipped.

use super::{is_id, own_words, words, Agent, Pull, MAX_ID, MAX_PATH};
use crate::github::is_github_url;
use serde::de::{
    self, value::MapAccessDeserializer, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fmt;
use std::marker::PhantomData;

/// A message, at most: the island is no reader for a book.
pub const MAX_TEXT: usize = 4_000;
/// What a folded line names (a command's first line, a file), at most.
pub const MAX_WHAT: usize = 200;
/// A failure's first words, at most.
pub const MAX_ERROR: usize = 300;
/// The last messages one reading keeps, at most.
pub const MAX_WANTED: u32 = 10_000;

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

    /// One line of a Codex conversation's file.
    pub fn feed_codex(&mut self, line: &[u8]) {
        let Ok(line) = serde_json::from_slice::<CodexLine>(line) else {
            return;
        };
        let Some(Lenient(Some(payload))) = line.payload else {
            return;
        };
        match (
            line.kind.as_str(),
            payload.kind.0.as_deref().unwrap_or_default(),
        ) {
            ("session_meta", _) if self.folder.is_none() => {
                self.folder = payload
                    .cwd
                    .0
                    .filter(|c| !c.is_empty() && c.len() <= MAX_PATH);
            }
            ("event_msg", "item_completed") => {
                if let Some(Lenient(Some(item))) = payload.item {
                    self.codex_item(item);
                }
            }
            ("event_msg", "user_message") if !self.codex_items => {
                self.said(vec![Part::text(payload.message.0)], None);
            }
            ("event_msg", "agent_message") if !self.codex_items => {
                self.answered(vec![Part::text(payload.message.0)], false);
            }
            ("event_msg", "error") => {
                if let Some(text) = payload.message.0.filter(|t| !t.trim().is_empty()) {
                    self.push(Entry::Error {
                        text: cut(&text, MAX_TEXT),
                    });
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
                tool.ok = Some(!failed);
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
                    // Started in the background, it is not done yet.
                    (outcome.status.0.as_deref() == Some("completed")).then_some(true)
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

    fn codex_item(&mut self, item: CodexItem) {
        let folder = self.folder.clone();
        let shown = |path: Option<String>| shown_path(&path.unwrap_or_default(), folder.as_deref());
        let done = |status: &Text| match status.0.as_deref() {
            Some("completed") => Some(true),
            Some("failed") => Some(false),
            _ => None,
        };
        match item.kind.0.as_deref().unwrap_or_default() {
            "UserMessage" => {
                self.codex_items = true;
                self.said(item.content.unwrap_or_default().0, None);
            }
            "AgentMessage" => {
                self.codex_items = true;
                self.answered(item.content.unwrap_or_default().0, false);
            }
            "CommandExecution" => {
                let (did, what) = codex_command(&item, folder.as_deref());
                let ok = done(&item.status).map(|ok| ok && item.exit_code.unwrap_or(0) == 0);
                let error = (ok == Some(false)).then(|| {
                    let output = item.aggregated_output.map(|h| h.0).unwrap_or_default();
                    let code = item
                        .exit_code
                        .map(|c| format!("Exit code {c}\n"))
                        .unwrap_or_default();
                    error_words(&format!("{code}{output}"))
                });
                self.push(tool(did, what, ok, error));
            }
            "FileChange" => {
                let ok = done(&item.status);
                for (path, change) in item.changes.unwrap_or_default() {
                    let change = change.0.unwrap_or_default();
                    let (did, added, removed) = match change.kind.0.as_deref() {
                        Some("add") => (Did::Created, change.content.0, 0),
                        Some("delete") => (Did::Deleted, 0, 0),
                        _ => {
                            let diff = change.unified_diff.0.unwrap_or_default();
                            let (added, removed) = diff_counts(&diff);
                            (Did::Edited, added, removed)
                        }
                    };
                    let mut entry = tool(did, shown(Some(path)), ok, None);
                    if let Entry::Tool(tool) = &mut entry {
                        (tool.added, tool.removed) = (added, removed);
                    }
                    self.push(entry);
                }
            }
            "McpToolCall" => {
                let failed = item
                    .result
                    .and_then(|r| r.0)
                    .and_then(|r| r.is_error)
                    .unwrap_or(false);
                let ok = done(&item.status).map(|ok| ok && !failed);
                let name = [item.server.0, item.tool.0]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(".");
                self.push(tool(Did::Used, words(&name, MAX_WHAT), ok, None));
            }
            "WebSearch" => {
                let query = item.query.0.unwrap_or_default();
                self.push(tool(Did::Searched, first_line(&query), Some(true), None));
            }
            "Extension" => {
                let action = item.action.and_then(|a| a.0).unwrap_or_default();
                let (did, what) = match (action.kind.0.as_deref(), action.url.0, action.query.0) {
                    (Some("open_page"), Some(url), _) => (Did::Fetched, url),
                    (_, _, Some(query)) => (Did::Searched, query),
                    (_, Some(url), _) => (Did::Fetched, url),
                    _ => return,
                };
                self.push(tool(did, first_line(&what), Some(true), None));
            }
            "ImageView" => {
                self.push(tool(Did::Read, shown(item.path.0), Some(true), None));
            }
            _ => {}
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

/// A Codex command: read or searched when that is all it did, else its
/// script (the shell's `-lc` taken off).
fn codex_command(item: &CodexItem, folder: Option<&str>) -> (Did, String) {
    let parsed: Vec<&Parsed> = item
        .parsed_cmd
        .iter()
        .flatten()
        .filter_map(|p| p.0.as_ref())
        .collect();
    if let [one] = parsed.as_slice() {
        let text = |t: &Text| t.0.clone().filter(|t| !t.is_empty());
        match one.kind.0.as_deref() {
            Some("read") => {
                if let Some(path) = text(&one.path).or_else(|| text(&one.name)) {
                    return (Did::Read, shown_path(&path, folder));
                }
            }
            Some("search") => {
                if let Some(query) = text(&one.query).or_else(|| text(&one.cmd)) {
                    return (Did::Searched, first_line(&query));
                }
            }
            _ => {}
        }
    }
    let argv = item.command.as_deref().unwrap_or_default();
    let script = match argv {
        [_, flag, script] if flag == "-lc" || flag == "-c" => script.clone(),
        _ => argv.join(" "),
    };
    (Did::Ran, first_line(&script))
}

/// What continues the conversation from a terminal, as "Copy the command"
/// gives it: its folder quoted for the shell (PowerShell on Windows).
/// `None` for an id that could pass for an option.
pub fn resume_command(agent: Agent, folder: &str, id: &str, windows: bool) -> Option<String> {
    let args = resume_args(agent, id)?;
    let program = match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
    };
    let run = format!("{program} {}", args.join(" "));
    if folder.is_empty() {
        return Some(run);
    }
    Some(if windows {
        // Inside single quotes PowerShell reads only a quote, straight or curly: doubled.
        let mut quoted = String::with_capacity(folder.len() + 2);
        for c in folder.chars() {
            quoted.push(c);
            if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
                quoted.push(c);
            }
        }
        format!("Set-Location -LiteralPath '{quoted}'; {run}")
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

fn diff_counts(diff: &str) -> (u32, u32) {
    diff.lines().fold((0u32, 0u32), |(a, r), line| {
        if line.starts_with('+') && !line.starts_with("+++") {
            (a.saturating_add(1), r)
        } else if line.starts_with('-') && !line.starts_with("---") {
            (a, r.saturating_add(1))
        } else {
            (a, r)
        }
    })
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

#[derive(Deserialize)]
struct CodexLine {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    payload: Option<Lenient<CodexPayload>>,
}

#[derive(Default, Deserialize)]
struct CodexPayload {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    cwd: Text,
    #[serde(default)]
    message: Text,
    #[serde(default)]
    item: Option<Lenient<CodexItem>>,
}

#[derive(Default, Deserialize)]
struct CodexItem {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    content: Option<Parts>,
    #[serde(default)]
    command: Option<Vec<String>>,
    #[serde(default)]
    parsed_cmd: Option<Vec<Lenient<Parsed>>>,
    #[serde(default)]
    status: Text,
    #[serde(default)]
    exit_code: Option<i64>,
    #[serde(default)]
    aggregated_output: Option<Head>,
    #[serde(default)]
    changes: Option<BTreeMap<String, Lenient<Change>>>,
    #[serde(default)]
    server: Text,
    #[serde(default)]
    tool: Text,
    #[serde(default)]
    result: Option<Lenient<McpResult>>,
    #[serde(default)]
    query: Text,
    #[serde(default)]
    action: Option<Lenient<Action>>,
    #[serde(default)]
    path: Text,
}

#[derive(Default, Deserialize)]
struct Parsed {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    cmd: Text,
    #[serde(default)]
    name: Text,
    #[serde(default)]
    path: Text,
    #[serde(default)]
    query: Text,
}

#[derive(Default, Deserialize)]
struct Change {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    unified_diff: Text,
    #[serde(default)]
    content: Lines,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct McpResult {
    #[serde(default)]
    is_error: Option<bool>,
}

#[derive(Default, Deserialize)]
struct Action {
    #[serde(rename = "type", default)]
    kind: Text,
    #[serde(default)]
    query: Text,
    #[serde(default)]
    url: Text,
}

/// Everything else a visitor below meets: nothing, read through.
macro_rules! nothing_else {
    ($value:expr) => {
        fn visit_bool<E: de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_i64<E: de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_u64<E: de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_f64<E: de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok($value)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok($value)
        }
    };
}

fn drain_seq<'de, A: SeqAccess<'de>>(mut seq: A) -> Result<(), A::Error> {
    while seq.next_element::<IgnoredAny>()?.is_some() {}
    Ok(())
}

fn drain_map<'de, A: MapAccess<'de>>(mut map: A) -> Result<(), A::Error> {
    while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
    Ok(())
}

/// An object read as `T`; anything else (Claude Code writes some answers as
/// plain text) as nothing.
struct Lenient<T>(Option<T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Lenient<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Read<T> {
            type Value = Lenient<T>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("anything")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Lenient<T>, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(|t| Lenient(Some(t)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Lenient<T>, A::Error> {
                drain_seq(seq).map(|()| Lenient(None))
            }
            fn visit_str<E: de::Error>(self, _: &str) -> Result<Lenient<T>, E> {
                Ok(Lenient(None))
            }
            nothing_else!(Lenient(None));
        }
        deserializer.deserialize_any(Read(PhantomData))
    }
}

/// A text; anything else, nothing.
#[derive(Default)]
struct Text(Option<String>);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Text;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Text, E> {
                Ok(Text(Some(text.to_owned())))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Text, A::Error> {
                drain_seq(seq).map(|()| Text(None))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Text, A::Error> {
                drain_map(map).map(|()| Text(None))
            }
            nothing_else!(Text(None));
        }
        deserializer.deserialize_any(Read)
    }
}

/// How many lines a text has; anything else, none. Never held: a file
/// written whole can be megabytes.
#[derive(Default)]
struct Lines(u32);

impl<'de> Deserialize<'de> for Lines {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Lines;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Lines, E> {
                Ok(Lines(
                    u32::try_from(text.lines().count()).unwrap_or(u32::MAX),
                ))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Lines, A::Error> {
                drain_seq(seq).map(|()| Lines(0))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Lines, A::Error> {
                drain_map(map).map(|()| Lines(0))
            }
            nothing_else!(Lines(0));
        }
        deserializer.deserialize_any(Read)
    }
}

/// A tool's answer, its beginning only: an output can be megabytes. Plain
/// text, or the first text among its parts.
#[derive(Default)]
struct Head(String);

/// The most of an answer kept, in characters: its first lines are shown.
const HEAD: usize = 4 * MAX_ERROR;

#[derive(Deserialize)]
struct HeadPart {
    #[serde(default)]
    text: Option<Head>,
}

impl<'de> Deserialize<'de> for Head {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Head;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text or its parts")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Head, E> {
                Ok(Head(text.chars().take(HEAD).collect()))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Head, A::Error> {
                let mut head = Head::default();
                while let Some(part) = seq.next_element::<Lenient<HeadPart>>()? {
                    if head.0.trim().is_empty() {
                        if let Some(text) = part.0.and_then(|p| p.text) {
                            head = text;
                        }
                    }
                }
                Ok(head)
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Head, A::Error> {
                drain_map(map).map(|()| Head::default())
            }
            nothing_else!(Head::default());
        }
        deserializer.deserialize_any(Read)
    }
}

/// A message's content: plain text, or its parts.
#[derive(Default)]
struct Parts(Vec<Part>);

impl<'de> Deserialize<'de> for Parts {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Parts;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text or its parts")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Parts, E> {
                Ok(Parts(vec![Part::text(Some(text.to_owned()))]))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Parts, A::Error> {
                let mut parts = Vec::new();
                while let Some(part) = seq.next_element::<Lenient<Part>>()? {
                    parts.extend(part.0);
                }
                Ok(Parts(parts))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Parts, A::Error> {
                drain_map(map).map(|()| Parts::default())
            }
            nothing_else!(Parts::default());
        }
        deserializer.deserialize_any(Read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const FOLDER: &str = "/home/ana/loja";

    fn claude(wanted: u32, lines: &[Value]) -> History {
        let mut scan = HistoryScan::new(wanted);
        for line in lines {
            scan.feed_claude(line.to_string().as_bytes());
        }
        scan.history()
    }

    fn codex(lines: &[Value]) -> History {
        let mut scan = HistoryScan::new(30);
        for line in lines {
            scan.feed_codex(line.to_string().as_bytes());
        }
        scan.history()
    }

    fn you(content: Value) -> Value {
        json!({"type": "user", "cwd": FOLDER, "message": {"role": "user", "content": content}})
    }

    fn it(content: Value) -> Value {
        json!({"type": "assistant", "cwd": FOLDER, "message": {"role": "assistant", "content": content}})
    }

    fn call(id: &str, name: &str, input: Value) -> Value {
        it(json!([{"type": "tool_use", "id": id, "name": name, "input": input}]))
    }

    fn answer(id: &str, error: bool, text: &str, outcome: Value) -> Value {
        let mut line = you(
            json!([{"type": "tool_result", "tool_use_id": id, "is_error": error, "content": text}]),
        );
        line["toolUseResult"] = outcome;
        line
    }

    fn ran(did: Did, what: &str, ok: Option<bool>) -> Entry {
        tool(did, what.into(), ok, None)
    }

    fn agent(text: &str) -> Entry {
        Entry::Agent { text: text.into() }
    }

    fn said(text: &str) -> Entry {
        Entry::You {
            text: text.into(),
            image: false,
        }
    }

    #[test]
    fn a_claude_history_shows_your_words_its_answers_and_each_tool_on_a_line() {
        let history = claude(
            30,
            &[
                you(json!([
                    {"type": "text", "text": "<ide_opened_file>The user opened cart.ts</ide_opened_file>"},
                    {"type": "text", "text": "Fix the shipping test"}
                ])),
                it(
                    json!([{"type": "thinking", "thinking": "…"}, {"type": "text", "text": "Looking."}]),
                ),
                call(
                    "t1",
                    "Read",
                    json!({"file_path": format!("{FOLDER}/src/cart.ts")}),
                ),
                answer(
                    "t1",
                    false,
                    "1 export…",
                    json!({"type": "text", "file": {}}),
                ),
                call(
                    "t2",
                    "Bash",
                    json!({"command": "npm test\nnpm run lint", "description": "Run"}),
                ),
                answer(
                    "t2",
                    true,
                    "Exit code 1\n\nFAIL cart.spec.ts\n  expected 0\n  more",
                    json!("Error: Exit code 1"),
                ),
                call(
                    "t3",
                    "Edit",
                    json!({"file_path": format!("{FOLDER}/src/cart.ts"), "old_string": "a", "new_string": "b"}),
                ),
                answer(
                    "t3",
                    false,
                    "ok",
                    json!({"filePath": "x", "originalFile": "big", "structuredPatch": [
                        {"oldStart": 1, "lines": [" a", "-b", "+c", "+d", "\\ No newline"]}
                    ]}),
                ),
                call(
                    "t4",
                    "Write",
                    json!({"file_path": "/tmp/notes.md", "content": "a\nb\nc"}),
                ),
                answer(
                    "t4",
                    false,
                    "ok",
                    json!({"type": "create", "content": "a\nb\nc", "structuredPatch": []}),
                ),
                call("t5", "mcp__jira__search", json!({"query": 42})),
                json!({"type": "assistant", "isApiErrorMessage": true, "message": {"content": [{"type": "text", "text": "API Error: 529 overloaded"}]}}),
                it(json!([{"type": "text", "text": "  Fixed:\n\tthe zone\u{7} table.  "}])),
            ],
        );
        let edited = Tool {
            added: 2,
            removed: 1,
            ..match ran(Did::Edited, "src/cart.ts", Some(true)) {
                Entry::Tool(t) => t,
                _ => unreachable!(),
            }
        };
        let created = Tool {
            added: 3,
            ..match ran(Did::Created, "/tmp/notes.md", Some(true)) {
                Entry::Tool(t) => t,
                _ => unreachable!(),
            }
        };
        assert_eq!(
            history.entries,
            vec![
                said("Fix the shipping test"),
                agent("Looking."),
                ran(Did::Read, "src/cart.ts", Some(true)),
                tool(
                    Did::Ran,
                    "npm test …".into(),
                    Some(false),
                    Some("Exit code 1 · FAIL cart.spec.ts · expected 0".into())
                ),
                Entry::Tool(edited),
                Entry::Tool(created),
                ran(Did::Used, "mcp__jira__search", None),
                Entry::Error {
                    text: "API Error: 529 overloaded".into()
                },
                agent("Fixed:\n\tthe zone table."),
            ]
        );
        assert_eq!(history.earlier, 0);
    }

    #[test]
    fn what_you_allowed_on_its_card_and_what_you_wrote_while_it_worked_are_shown() {
        let decision = |id: &str, decision: &str, event: &str| json!({"type": "attachment", "attachment": {"type": "hook_permission_decision", "decision": decision, "toolUseID": id, "hookEvent": event}});
        let queued = |mode: &str, meta: bool, prompt: &str| json!({"type": "attachment", "attachment": {"type": "queued_command", "commandMode": mode, "isMeta": meta, "prompt": prompt}});
        let history = claude(
            30,
            &[
                you(json!("Clean the build")),
                call("a", "Bash", json!({"command": "rm -rf dist"})),
                decision("a", "allow", "PermissionRequest"),
                answer("a", false, "", json!({"stdout": "", "stderr": ""})),
                call("b", "Bash", json!({"command": "rm -rf /"})),
                answer(
                    "b",
                    true,
                    "Permission to use Bash has been denied.",
                    json!("Error"),
                ),
                decision("b", "deny", "PermissionRequest"),
                call("c", "Bash", json!({"command": "ls"})),
                decision("c", "allow", "PreToolUse"),
                queued("prompt", false, "Also the cache"),
                queued("prompt", true, "<system-reminder>x</system-reminder>"),
                queued(
                    "task-notification",
                    false,
                    "<task-notification>done</task-notification>",
                ),
            ],
        );
        let asked = |entry: Entry, asked: Option<bool>| match entry {
            Entry::Tool(tool) => Entry::Tool(Tool { asked, ..tool }),
            other => other,
        };
        assert_eq!(
            history.entries,
            vec![
                said("Clean the build"),
                asked(ran(Did::Ran, "rm -rf dist", Some(true)), Some(true)),
                // Refused: no failure line of its own.
                asked(ran(Did::Ran, "rm -rf /", Some(false)), Some(false)),
                // Another hook's say is not yours.
                ran(Did::Ran, "ls", None),
                said("Also the cache"),
            ]
        );
    }

    #[test]
    fn a_helper_is_one_block_with_what_it_was_asked_and_its_steps() {
        let history = claude(
            30,
            &[
                you(json!("Audit both accounts")),
                call(
                    "h1",
                    "Agent",
                    json!({"subagent_type": "Explore", "description": "Find the network module", "prompt": "long"}),
                ),
                answer(
                    "h1",
                    false,
                    "found",
                    json!({"status": "completed", "agentId": "a1", "totalToolUseCount": 7, "content": [{"type": "text", "text": "x"}]}),
                ),
                call(
                    "h2",
                    "Task",
                    json!({"description": "Watch the build", "run_in_background": true}),
                ),
                answer(
                    "h2",
                    false,
                    "launched",
                    json!({"status": "async_launched", "agentId": "a2"}),
                ),
                // Its own lines, from older versions: its block says them.
                json!({"type": "assistant", "isSidechain": true, "message": {"content": [{"type": "text", "text": "helper words"}]}}),
            ],
        );
        assert_eq!(
            history.entries,
            vec![
                said("Audit both accounts"),
                Entry::Helper {
                    name: "Explore".into(),
                    ask: "Find the network module".into(),
                    steps: Some(7),
                    ok: Some(true)
                },
                Entry::Helper {
                    name: "general-purpose".into(),
                    ask: "Watch the build".into(),
                    steps: None,
                    ok: None
                },
            ]
        );
    }

    #[test]
    fn only_the_last_messages_are_kept_and_the_earlier_ones_counted() {
        let mut lines = Vec::new();
        for n in 1..=4 {
            lines.push(you(json!(format!("ask {n}"))));
            lines.push(call(
                &format!("t{n}"),
                "Bash",
                json!({"command": format!("step {n}")}),
            ));
            lines.push(it(json!([{"type": "text", "text": format!("done {n}")}])));
        }
        // An answer to a tool let go: nothing to mark.
        lines.push(answer("t1", false, "late", json!({})));
        lines.push(answer("t4", false, "ok", json!({})));
        let history = claude(3, &lines);
        assert_eq!(
            history.entries,
            vec![
                agent("done 3"),
                said("ask 4"),
                ran(Did::Ran, "step 4", Some(true)),
                agent("done 4"),
            ]
        );
        assert_eq!(history.earlier, 5);
        // All of it, when it fits.
        let all = claude(100, &lines);
        assert_eq!((all.entries.len(), all.earlier), (12, 0));
    }

    #[test]
    fn the_pull_request_shows_once_and_odd_lines_are_skipped() {
        let link = json!({"type": "pr-link", "prNumber": 252, "prRepository": "ana/loja", "prUrl": "https://github.com/ana/loja/pull/252"});
        let mut scan = HistoryScan::new(30);
        for line in [
            b"{not json".to_vec(),
            b"[1, 2]".to_vec(),
            json!({"type": "user", "message": {"content": {"odd": true}}}).to_string().into_bytes(),
            json!({"type": "assistant", "message": {"content": [7, "x", {"type": "text", "text": "Opened."}]}}).to_string().into_bytes(),
            link.to_string().into_bytes(),
            link.to_string().into_bytes(),
            json!({"type": "pr-link", "prNumber": 1, "prRepository": "x/y", "prUrl": "https://evil.example/pull/1"}).to_string().into_bytes(),
            json!({"type": "attachment", "attachment": "plain"}).to_string().into_bytes(),
        ] {
            scan.feed_claude(&line);
        }
        assert_eq!(
            scan.history().entries,
            vec![
                agent("Opened."),
                Entry::Pull(Pull {
                    repo: "ana/loja".into(),
                    number: 252,
                    url: "https://github.com/ana/loja/pull/252".into()
                }),
            ]
        );
    }

    #[test]
    fn a_codex_history_folds_its_commands_and_file_changes() {
        let item = |item: Value| json!({"type": "event_msg", "payload": {"type": "item_completed", "item": item}});
        let history = codex(&[
            json!({"type": "session_meta", "payload": {"id": "019a", "cwd": FOLDER}}),
            item(
                json!({"type": "UserMessage", "content": [{"type": "text", "text": "Why does the build fail?", "text_elements": []}, {"type": "local_image", "path": "/tmp/a.png"}]}),
            ),
            item(
                json!({"type": "AgentMessage", "phase": "commentary", "content": [{"type": "Text", "text": "Reading."}]}),
            ),
            item(
                json!({"type": "CommandExecution", "command": ["/bin/zsh", "-lc", "sed -n 1,80p src/app.ts"], "parsed_cmd": [{"type": "read", "cmd": "sed", "name": "app.ts", "path": format!("{FOLDER}/src/app.ts")}], "status": "completed", "exit_code": 0, "aggregated_output": "…"}),
            ),
            item(
                json!({"type": "CommandExecution", "command": ["/bin/zsh", "-lc", "npm run build"], "parsed_cmd": [{"type": "unknown", "cmd": "npm run build"}], "status": "failed", "exit_code": 2, "aggregated_output": "\nerror TS2304: Cannot find name 'x'.\n"}),
            ),
            item(
                json!({"type": "FileChange", "status": "completed", "changes": {
                    format!("{FOLDER}/src/app.ts"): {"type": "update", "unified_diff": "--- a\n+++ b\n@@\n-old\n+new\n+more\n", "move_path": null},
                    format!("{FOLDER}/src/new.ts"): {"type": "add", "content": "a\nb"},
                    format!("{FOLDER}/src/old.ts"): {"type": "delete", "content": "gone"}
                }}),
            ),
            item(
                json!({"type": "McpToolCall", "server": "jira", "tool": "search", "status": "completed", "result": {"content": [], "isError": true}}),
            ),
            item(
                json!({"type": "Extension", "kind": "web.search", "action": {"type": "search", "query": "ts2304", "queries": ["ts2304"]}}),
            ),
            item(json!({"type": "Reasoning", "summary_text": ["thinking"]})),
            item(
                json!({"type": "AgentMessage", "phase": "final_answer", "content": [{"type": "Text", "text": "Fixed the import."}]}),
            ),
            // An older version's events, once the items came: not again.
            json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "Fixed the import."}}),
        ]);
        let counted = |entry: Entry, added: u32, removed: u32| match entry {
            Entry::Tool(tool) => Entry::Tool(Tool {
                added,
                removed,
                ..tool
            }),
            other => other,
        };
        assert_eq!(
            history.entries,
            vec![
                Entry::You {
                    text: "Why does the build fail?".into(),
                    image: true
                },
                agent("Reading."),
                ran(Did::Read, "src/app.ts", Some(true)),
                tool(
                    Did::Ran,
                    "npm run build".into(),
                    Some(false),
                    Some("Exit code 2 · error TS2304: Cannot find name 'x'.".into())
                ),
                counted(ran(Did::Edited, "src/app.ts", Some(true)), 2, 1),
                counted(ran(Did::Created, "src/new.ts", Some(true)), 2, 0),
                ran(Did::Deleted, "src/old.ts", Some(true)),
                ran(Did::Used, "jira.search", Some(false)),
                ran(Did::Searched, "ts2304", Some(true)),
                agent("Fixed the import."),
            ]
        );
        // An older version's file: its messages as events.
        let older = codex(&[
            json!({"type": "event_msg", "payload": {"type": "user_message", "message": "Hello"}}),
            json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "Hi."}}),
            json!({"type": "event_msg", "payload": {"type": "error", "message": "stream disconnected"}}),
        ]);
        assert_eq!(
            older.entries,
            vec![
                said("Hello"),
                agent("Hi."),
                Entry::Error {
                    text: "stream disconnected".into()
                }
            ]
        );
    }

    #[test]
    fn the_resume_command_quotes_the_folder_for_the_shell_and_never_passes_an_option() {
        let id = "0b3a6f2e-1c2d-4e5f-8a9b-0c1d2e3f4a5b";
        assert_eq!(
            resume_command(Agent::Claude, "/home/ana/it's $(here)", id, false).as_deref(),
            Some(
                r"cd '/home/ana/it'\''s $(here)' && claude --resume 0b3a6f2e-1c2d-4e5f-8a9b-0c1d2e3f4a5b"
            )
        );
        assert_eq!(
            resume_command(Agent::Codex, "C:\\Users\\ana\\it’s [x]", "019a", true).as_deref(),
            Some("Set-Location -LiteralPath 'C:\\Users\\ana\\it’’s [x]'; codex resume 019a")
        );
        assert_eq!(
            resume_command(Agent::Codex, "", "019a", false).as_deref(),
            Some("codex resume 019a")
        );
        for bad in ["--dangerously-skip-permissions", "-r", "", "a b", "a;b"] {
            assert_eq!(resume_args(Agent::Claude, bad), None, "{bad}");
            assert_eq!(
                resume_command(Agent::Claude, "/x", bad, false),
                None,
                "{bad}"
            );
        }
        assert_eq!(resume_args(Agent::Codex, "019a"), Some(["resume", "019a"]));
    }
}
