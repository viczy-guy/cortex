//! Every conversation Claude Code and the Codex keep on this computer
//! (#262): what the Agents tab's "All" list shows of each, read from its own
//! file one line at a time. Only what the list needs is kept: the title, the
//! folder, where it began, when, how many messages, the pull request it
//! opened, and its first message for the search, never the rest. Their
//! formats change with their versions: a field new or missing is let be, an
//! odd line is skipped, nothing fails.

pub mod history;
pub mod tidy;

use crate::github::is_github_url;
use serde::de::{self, Deserializer, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// A title, at most, in characters.
pub const MAX_TITLE: usize = 120;
/// The first message kept for the search, at most, in characters.
pub const MAX_FIRST: usize = 300;
/// A folder or an id, at most, in characters.
const MAX_PATH: usize = 1024;
const MAX_ID: usize = 64;
/// A time as the agents write it ("2026-12-05T10:00:00.000Z"), at most.
const MAX_TIME: usize = 40;
/// The tags Claude Code puts in your turn: these, and the ones starting
/// with [`OWN_FAMILIES`]. Not any lowercase name: `<my-widget>` is yours.
const OWN_TAGS: &[&str] = &[
    "bash-input",
    "bash-stderr",
    "bash-stdout",
    "command-args",
    "command-contents",
    "command-message",
    "command-name",
    "system-reminder",
    "task-notification",
    "user-memory-input",
    "user-prompt-submit-hook",
];
const OWN_FAMILIES: &[&str] = &["ide_", "local-command-"];
/// The conversations listed, at most: the newest.
pub const MAX_LISTED: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    Claude,
    Codex,
}

/// Where a conversation began.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Vscode,
    App,
    Terminal,
    /// Ferlo's own: set by the app, which knows the ones it started.
    Island,
    Other,
}

/// The pull request a conversation opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pull {
    pub repo: String,
    pub number: u64,
    pub url: String,
}

/// One conversation, as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub agent: Agent,
    /// Its own id: Claude Code's session, the Codex's thread.
    pub id: String,
    /// Its title, else its first message, cut; empty with neither.
    pub title: String,
    pub folder: String,
    pub origin: Origin,
    /// When it began and when it last moved, as the agent wrote them.
    pub started: String,
    pub updated: String,
    /// Your messages and its answers.
    pub messages: u32,
    /// Its helpers' own conversations.
    pub helpers: u32,
    pub pull: Option<Pull>,
    /// Its first message, for the search only.
    pub first: String,
}

/// What a Claude Code conversation's file said so far, line after line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaudeScan {
    /// Named by you, by Claude Code, or summed up (older versions).
    custom: Option<String>,
    ai: Option<String>,
    summary: Option<String>,
    first: Option<String>,
    folder: Option<String>,
    entrypoint: Option<String>,
    started: Option<String>,
    updated: Option<String>,
    messages: u32,
    pull: Option<Pull>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeLine {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    entrypoint: Option<String>,
    #[serde(default)]
    is_meta: bool,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(default)]
    is_compact_summary: bool,
    #[serde(default)]
    message: Option<ClaudeMessage>,
    #[serde(default)]
    ai_title: Option<String>,
    #[serde(default)]
    custom_title: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    pr_number: Option<u64>,
    #[serde(default)]
    pr_repository: Option<String>,
    #[serde(default)]
    pr_url: Option<String>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    #[serde(default)]
    content: Option<Said>,
}

/// A message's content, as plain text or as parts: the first words written
/// in it (Claude Code's own blocks left out), whether it answers a tool, and
/// whether it holds a picture. Read as it streams, never held whole: a
/// tool's output can be megabytes.
#[derive(Default)]
struct Said {
    text: Option<String>,
    tool: bool,
    image: bool,
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: Option<String>,
}

impl<'de> Deserialize<'de> for Said {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Said;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text or its parts")
            }
            fn visit_str<E: de::Error>(self, text: &str) -> Result<Said, E> {
                Ok(Said {
                    text: own_words(text).map(str::to_owned),
                    ..Said::default()
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut parts: A) -> Result<Said, A::Error> {
                let mut said = Said::default();
                while let Some(part) = parts.next_element::<Part>()? {
                    said.tool |= part.kind == "tool_result";
                    said.image |= part.kind == "image";
                    // In VS Code the file open comes first, as a part of its own.
                    if said.text.is_none() && part.kind.eq_ignore_ascii_case("text") {
                        said.text = part.text.as_deref().and_then(own_words).map(str::to_owned);
                    }
                }
                Ok(said)
            }
            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Said, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Said::default())
            }
        }
        deserializer.deserialize_any(Read)
    }
}

impl ClaudeScan {
    /// One line of the file.
    pub fn feed(&mut self, line: &[u8]) {
        let Ok(line) = serde_json::from_slice::<ClaudeLine>(line) else {
            return;
        };
        match line.kind.as_str() {
            "custom-title" => keep(&mut self.custom, line.custom_title),
            "ai-title" => keep(&mut self.ai, line.ai_title),
            "summary" => keep(&mut self.summary, line.summary),
            "pr-link" => {
                if let (Some(number), Some(repo), Some(url)) =
                    (line.pr_number, line.pr_repository, line.pr_url)
                {
                    if is_github_url(&url) && repo.len() <= MAX_PATH {
                        self.pull = Some(Pull { repo, number, url });
                    }
                }
            }
            kind @ ("user" | "assistant") if !line.is_sidechain => {
                if let Some(at) = line.timestamp.filter(|t| is_time(t)) {
                    self.started.get_or_insert_with(|| at.clone());
                    self.updated = Some(at);
                }
                if self.folder.is_none() {
                    self.folder = line.cwd.filter(|c| !c.is_empty() && c.len() <= MAX_PATH);
                }
                if self.entrypoint.is_none() {
                    self.entrypoint = line.entrypoint.filter(|e| e.len() <= MAX_ID);
                }
                let user = kind == "user";
                if user && (line.is_meta || line.is_compact_summary) {
                    return;
                }
                let Some(said) = line
                    .message
                    .and_then(|m| m.content)
                    .filter(|said| !(user && said.tool))
                else {
                    return;
                };
                // A picture alone is a message; Claude Code's own blocks alone (a command run) are not.
                if said.text.is_none() && !said.image {
                    return;
                }
                self.messages = self.messages.saturating_add(1);
                if user && self.first.is_none() {
                    self.first = said.text.map(|text| words(&text, MAX_FIRST));
                }
            }
            _ => {}
        }
    }

    /// The conversation as the list shows it; `None` with no message in it.
    pub fn listed(&self, id: &str, helpers: u32) -> Option<Listed> {
        let started = self.started.clone()?;
        if !is_id(id) || self.messages == 0 {
            return None;
        }
        let first = self.first.clone().unwrap_or_default();
        let title = [&self.custom, &self.ai, &self.summary]
            .into_iter()
            .flatten()
            .next()
            .cloned()
            .unwrap_or_else(|| first.clone());
        Some(Listed {
            agent: Agent::Claude,
            id: id.into(),
            title: words(&title, MAX_TITLE),
            folder: self.folder.clone().unwrap_or_default(),
            origin: claude_origin(self.entrypoint.as_deref().unwrap_or_default()),
            updated: self.updated.clone().unwrap_or_else(|| started.clone()),
            started,
            messages: self.messages,
            helpers,
            pull: self.pull.clone(),
            first,
        })
    }
}

/// Claude Code's `entrypoint`: where it ran.
fn claude_origin(entrypoint: &str) -> Origin {
    match entrypoint {
        "claude-vscode" => Origin::Vscode,
        "claude-desktop" => Origin::App,
        "cli" => Origin::Terminal,
        // `claude -p`, from a script or a terminal.
        e if e.starts_with("sdk") => Origin::Terminal,
        _ => Origin::Other,
    }
}

/// What a Codex conversation's file said so far, line after line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodexScan {
    id: Option<String>,
    folder: Option<String>,
    originator: Option<String>,
    /// A helper's own conversation: its parent's, never listed alone.
    helper: bool,
    started: Option<String>,
    updated: Option<String>,
    /// Messages as the current versions write them, and as older ones did.
    messages: u32,
    older: u32,
    first: Option<String>,
    older_first: Option<String>,
}

#[derive(Deserialize)]
struct CodexLine {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    payload: Option<CodexPayload>,
}

#[derive(Deserialize)]
struct CodexPayload {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    cwd: Option<Value>,
    #[serde(default)]
    originator: Option<Value>,
    #[serde(default)]
    source: Option<Value>,
    #[serde(default)]
    timestamp: Option<Value>,
    #[serde(default)]
    message: Option<Value>,
    #[serde(default)]
    item: Option<CodexItem>,
}

#[derive(Deserialize)]
struct CodexItem {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    content: Option<Said>,
}

impl CodexScan {
    /// One line of the file.
    pub fn feed(&mut self, line: &[u8]) {
        let Ok(line) = serde_json::from_slice::<CodexLine>(line) else {
            return;
        };
        let Some(payload) = line.payload else {
            return;
        };
        let text = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).map(str::to_owned);
        match (
            line.kind.as_str(),
            payload.kind.as_deref().unwrap_or_default(),
        ) {
            ("session_meta", _) => {
                self.id = text(&payload.id).filter(|id| is_id(id));
                self.folder = text(&payload.cwd).filter(|c| !c.is_empty() && c.len() <= MAX_PATH);
                self.originator = text(&payload.originator).filter(|o| o.len() <= MAX_ID);
                // A helper's says whose: `{"subagent": …}`.
                self.helper = payload
                    .source
                    .as_ref()
                    .is_some_and(|s| s.get("subagent").is_some());
                let at = text(&payload.timestamp).or(line.timestamp.clone());
                self.started = at.filter(|t| is_time(t));
            }
            ("event_msg", "item_completed") => {
                let Some(item) = payload.item else { return };
                let said = item.content.and_then(|said| said.text);
                match item.kind.as_str() {
                    "UserMessage" => {
                        self.messages = self.messages.saturating_add(1);
                        if self.first.is_none() {
                            self.first = said.map(|w| words(&w, MAX_FIRST));
                        }
                    }
                    "AgentMessage" => self.messages = self.messages.saturating_add(1),
                    _ => {}
                }
            }
            ("event_msg", kind @ ("user_message" | "agent_message")) => {
                self.older = self.older.saturating_add(1);
                if kind == "user_message" && self.older_first.is_none() {
                    self.older_first = text(&payload.message).map(|w| words(&w, MAX_FIRST));
                }
            }
            _ => {}
        }
        if let Some(at) = line.timestamp.filter(|t| is_time(t)) {
            self.updated = Some(at);
        }
    }

    /// Its id, once read.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The conversation as the list shows it, `title` the name it was given
    /// (the Codex keeps those apart); `None` with no message in it, or for a
    /// helper's.
    pub fn listed(&self, title: Option<&str>) -> Option<Listed> {
        let id = self.id.clone()?;
        let started = self.started.clone()?;
        if self.helper {
            return None;
        }
        // An older version's file has only the older messages.
        let (messages, first) = if self.messages > 0 {
            (self.messages, self.first.clone())
        } else {
            (self.older, self.older_first.clone())
        };
        if messages == 0 {
            return None;
        }
        let first = first.unwrap_or_default();
        Some(Listed {
            agent: Agent::Codex,
            id,
            title: words(
                title.filter(|t| !t.trim().is_empty()).unwrap_or(&first),
                MAX_TITLE,
            ),
            folder: self.folder.clone().unwrap_or_default(),
            origin: codex_origin(self.originator.as_deref().unwrap_or_default()),
            updated: self.updated.clone().unwrap_or_else(|| started.clone()),
            started,
            messages,
            helpers: 0,
            pull: None,
            first,
        })
    }
}

/// The Codex's `originator`: where it ran.
fn codex_origin(originator: &str) -> Origin {
    match originator {
        "codex_vscode" => Origin::Vscode,
        "codex_exec" | "codex-tui" | "codex_cli_rs" => Origin::Terminal,
        o if o.to_ascii_lowercase().contains("desktop") => Origin::App,
        _ => Origin::Other,
    }
}

/// The names the Codex gave its conversations (`session_index.jsonl`): the
/// last one of each.
pub fn codex_titles(index: &str) -> HashMap<String, String> {
    #[derive(Deserialize)]
    struct Named {
        id: String,
        thread_name: String,
    }
    index
        .lines()
        .filter_map(|line| serde_json::from_str::<Named>(line).ok())
        .filter(|n| is_id(&n.id))
        .map(|n| (n.id, n.thread_name))
        .collect()
}

/// The list: the island's own (`own`, their ids) said to be, the newest
/// first, at most [`MAX_LISTED`].
pub fn newest_first(mut all: Vec<Listed>, own: &HashSet<String>) -> Vec<Listed> {
    for listed in &mut all {
        if own.contains(&listed.id) {
            listed.origin = Origin::Island;
        }
    }
    all.sort_by(|a, b| b.updated.cmp(&a.updated));
    all.truncate(MAX_LISTED);
    all
}

/// What was written, without the blocks Claude Code puts in your turn before
/// it (`<command-name>…</command-name>`, `<ide_opened_file>…`, a
/// `<system-reminder>`); `None` when nothing is left.
fn own_words(text: &str) -> Option<&str> {
    let mut rest = text.trim();
    while let Some(name) = tag_of(rest) {
        // Never closed: one of its own, cut short.
        let at = rest.find(&format!("</{name}>"))?;
        rest = rest[at + name.len() + 3..].trim_start();
    }
    (!rest.is_empty()).then_some(rest)
}

/// The tag `text` opens with, when it is one Claude Code puts in your turn.
fn tag_of(text: &str) -> Option<&str> {
    let name = text.strip_prefix('<')?.split_once('>')?.0;
    let own = OWN_TAGS.contains(&name)
        || OWN_FAMILIES.iter().any(|family| {
            name.strip_prefix(family).is_some_and(|rest| {
                rest.len() <= 40
                    && rest
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b == b'_' || b == b'-')
            })
        });
    own.then_some(name)
}

/// A newer title replaces the last, when it says anything.
fn keep(slot: &mut Option<String>, title: Option<String>) {
    if let Some(title) = title.filter(|t| !t.trim().is_empty()) {
        *slot = Some(words(&title, MAX_TITLE));
    }
}

/// Its words on one line, at most `max` characters, "…" where it was cut.
fn words(text: &str, max: usize) -> String {
    let one: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if one.chars().count() <= max {
        return one;
    }
    let mut cut: String = one.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// A conversation's id: letters, digits and "-", as both agents write them.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn is_time(at: &str) -> bool {
    at.len() <= MAX_TIME && at.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn claude(lines: &[Value]) -> ClaudeScan {
        let mut scan = ClaudeScan::default();
        for line in lines {
            scan.feed(line.to_string().as_bytes());
        }
        scan
    }

    fn user(at: &str, content: Value) -> Value {
        json!({"type": "user", "timestamp": at, "cwd": "/Users/you/src/loja", "entrypoint": "claude-vscode", "isSidechain": false, "message": {"role": "user", "content": content}})
    }

    fn said(at: &str, text: &str) -> Value {
        json!({"type": "assistant", "timestamp": at, "isSidechain": false, "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}})
    }

    const ID: &str = "4ef046cc-ad8a-42ff-9978-3822d04228f4";

    #[test]
    fn a_claude_conversation_lists_its_title_folder_origin_messages_and_pull_request() {
        let scan = claude(&[
            json!({"type": "session-owner", "sessionId": ID}),
            user(
                "2026-12-05T10:00:00.000Z",
                json!("Corrige o teste\n  do checkout"),
            ),
            json!({"type": "assistant", "timestamp": "2026-12-05T10:00:05.000Z", "message": {"content": [{"type": "thinking", "thinking": "…"}]}}),
            json!({"type": "assistant", "timestamp": "2026-12-05T10:00:06.000Z", "message": {"content": [{"type": "tool_use", "name": "Bash", "input": {}}]}}),
            user(
                "2026-12-05T10:00:07.000Z",
                json!([{"type": "tool_result", "content": "ok"}]),
            ),
            said("2026-12-05T10:00:09.000Z", "Pronto."),
            json!({"type": "ai-title", "aiTitle": "Teste do checkout"}),
            json!({"type": "pr-link", "prNumber": 252, "prRepository": "mt/loja", "prUrl": "https://github.com/mt/loja/pull/252"}),
            json!({"type": "ai-title", "aiTitle": "Corrige o teste do checkout"}),
        ]);
        let listed = scan.listed(ID, 2).unwrap();
        assert_eq!(
            listed,
            Listed {
                agent: Agent::Claude,
                id: ID.into(),
                title: "Corrige o teste do checkout".into(),
                folder: "/Users/you/src/loja".into(),
                origin: Origin::Vscode,
                started: "2026-12-05T10:00:00.000Z".into(),
                updated: "2026-12-05T10:00:09.000Z".into(),
                // Yours and its answers: not its thinking, its tools, their results.
                messages: 2,
                helpers: 2,
                pull: Some(Pull {
                    repo: "mt/loja".into(),
                    number: 252,
                    url: "https://github.com/mt/loja/pull/252".into()
                }),
                first: "Corrige o teste do checkout".into(),
            }
        );
        // Your own name for it comes first; with none, its first message.
        let named = claude(&[
            user("2026-12-05T10:00:00.000Z", json!("oi")),
            json!({"type": "ai-title", "aiTitle": "A"}),
            json!({"type": "custom-title", "customTitle": "Minha"}),
        ]);
        assert_eq!(named.listed(ID, 0).unwrap().title, "Minha");
        let bare = claude(&[user(
            "2026-12-05T10:00:00.000Z",
            json!([{"type": "text", "text": "x".repeat(400)}]),
        )]);
        let bare = bare.listed(ID, 0).unwrap();
        assert_eq!(
            (bare.title.chars().count(), bare.title.ends_with('…')),
            (MAX_TITLE, true)
        );
        assert_eq!(bare.first.chars().count(), MAX_FIRST);
    }

    #[test]
    fn claude_codes_own_lines_helpers_and_odd_lines_are_not_messages() {
        let scan = claude(&[
            json!({"type": "user", "timestamp": "2026-12-05T10:00:00Z", "isMeta": true, "message": {"content": "Caveat: …"}}),
            user(
                "2026-12-05T10:00:01Z",
                json!("<command-name>/clear</command-name>"),
            ),
            json!({"type": "user", "timestamp": "2026-12-05T10:00:03Z", "isCompactSummary": true, "message": {"content": "This session is being continued…"}}),
            json!({"type": "api-request-blob", "message": {"role": "user", "content": "not a message"}}),
            json!({"type": "user", "isMeta": "yes", "message": {"content": "a field of another kind: skipped"}}),
            json!(["not", "an", "object"]),
            user("2026-12-05T10:00:04Z", json!("A de verdade")),
            json!({"type": "user", "timestamp": "2026-12-05T10:00:05Z", "isSidechain": true, "message": {"content": "a helper's"}}),
        ]);
        let mut odd = scan.clone();
        odd.feed(b"{ not json");
        odd.feed(&[0xff, 0xfe]);
        assert_eq!(odd, scan);
        let listed = scan.listed(ID, 0).unwrap();
        assert_eq!(
            (
                listed.messages,
                listed.first.as_str(),
                listed.title.as_str()
            ),
            (1, "A de verdade", "A de verdade")
        );
        // When it began and last moved: its own lines', a helper's left out.
        assert_eq!(
            (listed.started.as_str(), listed.updated.as_str()),
            ("2026-12-05T10:00:00Z", "2026-12-05T10:00:04Z")
        );
        // Nothing said in it, or a name that is no id: not listed.
        assert_eq!(
            claude(&[json!({"type": "ai-title", "aiTitle": "A"})]).listed(ID, 0),
            None
        );
        let only_commands = claude(&[user(
            "2026-12-05T10:00:01Z",
            json!("<command-name>/model</command-name>"),
        )]);
        assert_eq!(only_commands.listed(ID, 0), None);
        assert_eq!(scan.listed("../x", 0), None);
    }

    #[test]
    fn where_claude_code_ran_is_said_by_its_entrypoint() {
        for (entrypoint, origin) in [
            ("claude-vscode", Origin::Vscode),
            ("claude-desktop", Origin::App),
            ("cli", Origin::Terminal),
            ("sdk-cli", Origin::Terminal),
            ("something-new", Origin::Other),
        ] {
            let mut line = user("2026-12-05T10:00:00Z", json!("oi"));
            line["entrypoint"] = json!(entrypoint);
            assert_eq!(
                claude(&[line]).listed(ID, 0).unwrap().origin,
                origin,
                "{entrypoint}"
            );
        }
    }

    fn codex(lines: &[Value]) -> CodexScan {
        let mut scan = CodexScan::default();
        for line in lines {
            scan.feed(line.to_string().as_bytes());
        }
        scan
    }

    fn meta(originator: &str, source: Value) -> Value {
        json!({"timestamp": "2026-12-05T09:00:00.100Z", "type": "session_meta", "payload": {"id": "019a1b2c-3d4e-7f60-8a9b-0c1d2e3f4a5b", "timestamp": "2026-12-05T09:00:00.000Z", "cwd": "/Users/you/src/api", "originator": originator, "source": source, "cli_version": "0.169.0"}})
    }

    fn item(at: &str, kind: &str, text_kind: &str, text: &str) -> Value {
        json!({"timestamp": at, "type": "event_msg", "payload": {"type": "item_completed", "item": {"type": kind, "id": "x", "content": [{"type": text_kind, "text": text}]}}})
    }

    #[test]
    fn a_codex_conversation_lists_its_folder_origin_messages_and_given_name() {
        let scan = codex(&[
            meta("codex_vscode", json!("vscode")),
            json!({"timestamp": "2026-12-05T09:00:01Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "# AGENTS.md instructions"}]}}),
            item(
                "2026-12-05T09:00:02Z",
                "UserMessage",
                "text",
                "Revisa o PR 285",
            ),
            item(
                "2026-12-05T09:00:03Z",
                "CommandExecution",
                "text",
                "not a message",
            ),
            item("2026-12-05T09:00:09Z", "AgentMessage", "Text", "Feito."),
        ]);
        let listed = scan.listed(None).unwrap();
        assert_eq!(
            (
                listed.agent,
                listed.id.as_str(),
                listed.folder.as_str(),
                listed.origin,
                listed.messages
            ),
            (
                Agent::Codex,
                "019a1b2c-3d4e-7f60-8a9b-0c1d2e3f4a5b",
                "/Users/you/src/api",
                Origin::Vscode,
                2
            )
        );
        assert_eq!(
            (listed.title.as_str(), listed.first.as_str()),
            ("Revisa o PR 285", "Revisa o PR 285")
        );
        assert_eq!(
            (listed.started.as_str(), listed.updated.as_str()),
            ("2026-12-05T09:00:00.000Z", "2026-12-05T09:00:09Z")
        );
        assert_eq!(
            scan.listed(Some("Revisão do 285")).unwrap().title,
            "Revisão do 285"
        );
        assert_eq!(scan.listed(Some("  ")).unwrap().title, "Revisa o PR 285");
        // An older version's messages.
        let older = codex(&[
            meta("codex_cli_rs", json!("cli")),
            json!({"timestamp": "2026-12-05T09:00:02Z", "type": "event_msg", "payload": {"type": "user_message", "message": "Antigo"}}),
            json!({"timestamp": "2026-12-05T09:00:03Z", "type": "event_msg", "payload": {"type": "agent_message", "message": "Ok"}}),
        ]);
        let older = older.listed(None).unwrap();
        assert_eq!(
            (older.messages, older.first.as_str(), older.origin),
            (2, "Antigo", Origin::Terminal)
        );
        // A helper's own conversation, or none begun: never listed.
        assert_eq!(
            codex(&[
                meta("codex_exec", json!({"subagent": {"other": "guardian"}})),
                item("2026-12-05T09:00:02Z", "UserMessage", "text", "x")
            ])
            .listed(None),
            None
        );
        assert_eq!(
            codex(&[item("2026-12-05T09:00:02Z", "UserMessage", "text", "x")]).listed(None),
            None
        );
        assert_eq!(
            codex(&[meta("codex_vscode", json!("vscode"))]).listed(None),
            None
        );
    }

    #[test]
    fn the_codex_names_are_its_index_last_one_each() {
        let index = [
            json!({"id": "019a-1", "thread_name": "Primeiro", "updated_at": "x"}).to_string(),
            "not json".into(),
            json!({"id": "../etc", "thread_name": "Fora"}).to_string(),
            json!({"id": "019a-1", "thread_name": "Renomeado", "updated_at": "y"}).to_string(),
        ]
        .join("\n");
        assert_eq!(
            codex_titles(&index),
            HashMap::from([("019a-1".to_owned(), "Renomeado".to_owned())])
        );
    }

    #[test]
    fn what_you_wrote_is_found_past_claude_codes_own_blocks_and_html_is_yours() {
        // VS Code: the file open first, as a part of its own; then your words.
        let vscode = claude(&[user(
            "2026-12-05T10:00:00Z",
            json!([
                {"type": "text", "text": "<ide_opened_file>The user opened the file /w/cart.ts in the IDE.</ide_opened_file>"},
                {"type": "text", "text": "  "},
                {"type": "text", "text": "Por que o total some?"}
            ]),
        )]);
        assert_eq!(vscode.listed(ID, 0).unwrap().first, "Por que o total some?");
        // Its blocks before your words, in the same text.
        assert_eq!(
            own_words(
                "<system-reminder>x</system-reminder>\n<ide_selection>a</ide_selection> Pergunta"
            ),
            Some("Pergunta")
        );
        // HTML or a component pasted is yours.
        for pasted in [
            "<div>oi</div> some?",
            "<template>\n</template>",
            "<Cart total={1} />",
            "<my element>",
            "<my-widget>Olá</my-widget>",
            "<user-card>x</user-card>",
        ] {
            assert_eq!(own_words(pasted), Some(pasted), "{pasted}");
        }
        // Only its blocks, or one never closed: nothing written.
        for own in [
            "<command-name>/model</command-name>\n<command-args></command-args>",
            "<task-notification>\n<task-id>b1</task-id>\n</task-notification>",
            "<local-command-caveat>Caveat</local-command-caveat>",
            "<ide_diagnostics>[]</ide_diagnostics>",
            "<local-command-stdout>",
            "   ",
        ] {
            assert_eq!(own_words(own), None, "{own}");
        }
        // A picture alone is a message; the first words come from the next one.
        let picture = claude(&[
            user(
                "2026-12-05T10:00:00Z",
                json!([{"type": "image", "source": {"type": "base64", "data": "iVBOR"}}]),
            ),
            user("2026-12-05T10:00:01Z", json!("E agora?")),
        ]);
        let picture = picture.listed(ID, 0).unwrap();
        assert_eq!((picture.messages, picture.first.as_str()), (2, "E agora?"));
    }

    #[test]
    fn the_list_says_which_the_island_asked_and_puts_the_newest_first() {
        let at = |id: &str, updated: &str| {
            let mut listed = claude(&[user(updated, json!("oi"))]).listed(id, 0).unwrap();
            listed.updated = updated.into();
            listed
        };
        let all = vec![
            at("a", "2026-12-04T10:00:00.000Z"),
            at("b", "2026-12-05T09:00:00.000Z"),
            at("c", "2026-12-05T08:00:00.000Z"),
        ];
        let listed = newest_first(all, &HashSet::from(["c".to_owned()]));
        let got: Vec<(&str, Origin)> = listed.iter().map(|l| (l.id.as_str(), l.origin)).collect();
        assert_eq!(
            got,
            [
                ("b", Origin::Vscode),
                ("c", Origin::Island),
                ("a", Origin::Vscode)
            ]
        );
        let many = (0..MAX_LISTED + 5)
            .map(|i| at(&format!("x{i}"), "2026-12-05T09:00:00Z"))
            .collect();
        assert_eq!(newest_first(many, &HashSet::new()).len(), MAX_LISTED);
    }
}
