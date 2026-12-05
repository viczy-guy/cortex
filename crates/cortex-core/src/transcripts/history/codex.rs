//! The Codex's conversations: its items (and an older version's events)
//! folded into the history.

use super::*;
use std::collections::BTreeMap;

impl HistoryScan {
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

fn diff_counts(diff: &str) -> (u32, u32) {
    let mut hunks = false;
    diff.lines().fold((0u32, 0u32), |(a, r), line| {
        hunks |= line.starts_with("@@");
        // `---` and `+++` name the files before the first hunk; inside one, they are lines.
        let header = !hunks && (line.starts_with("---") || line.starts_with("+++"));
        match line.as_bytes().first() {
            Some(b'+') if !header => (a.saturating_add(1), r),
            Some(b'-') if !header => (a, r.saturating_add(1)),
            _ => (a, r),
        }
    })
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
