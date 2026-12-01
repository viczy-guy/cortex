//! What an agent's CLI prints, read line by line into updates, and the
//! events that show a request's run in the island.

use super::*;

/// What one line of an agent's output says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// The agent's conversation: Claude's session, Codex's thread.
    Session(String),
    /// A step, for the island: the tool and what it works on.
    Tool { name: String, detail: String },
    /// A file the agent changed.
    File(String),
    /// Claude asked to change a file: it counts once the change went through.
    /// `change` is what it asked for, as diff lines, for the reviewer.
    Editing {
        id: String,
        path: String,
        change: String,
    },
    /// A tool call's result: whether it went through.
    ToolResult { id: String, ok: bool },
    /// Text the agent wrote; the last one is its answer.
    Text(String),
    /// The end of the run: whether it went through, Claude's own answer, and
    /// how many of its actions were refused.
    Result {
        ok: bool,
        answer: Option<String>,
        refused: u32,
    },
    /// The run failed, with the CLI's reason.
    Error(String),
}

/// One line of `claude -p --output-format stream-json`.
pub fn read_claude(line: &str) -> Vec<Update> {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    match text("type") {
        Some("system") if text("subtype") == Some("init") => text("session_id")
            .filter(|id| !id.is_empty())
            .map(|id| vec![Update::Session(cap(id, 100))])
            .unwrap_or_default(),
        Some("assistant") => value
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(claude_block)
            .collect(),
        Some("user") => value
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result"))
            .filter_map(|b| {
                let id = b.get("tool_use_id")?.as_str()?;
                let failed = b.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                Some(Update::ToolResult {
                    id: cap(id, 100),
                    ok: !failed,
                })
            })
            .collect(),
        Some("result") => {
            let ok = value.get("is_error") == Some(&Value::Bool(false))
                && text("subtype") == Some("success");
            let refused = value
                .get("permission_denials")
                .and_then(Value::as_array)
                .map_or(0, |d| u32::try_from(d.len()).unwrap_or(u32::MAX));
            vec![Update::Result {
                ok,
                answer: text("result").map(|a| cap(a, MAX_ANSWER_CHARS)),
                refused,
            }]
        }
        _ => Vec::new(),
    }
}

fn claude_block(block: &Value) -> Vec<Update> {
    let field = |key: &str| block.get(key).and_then(Value::as_str);
    match field("type") {
        Some("text") => field("text")
            .filter(|t| !t.trim().is_empty())
            .map(|t| vec![Update::Text(cap(t, MAX_ANSWER_CHARS))])
            .unwrap_or_default(),
        Some("tool_use") => {
            let Some(name) = field("name") else {
                return Vec::new();
            };
            let input = block.get("input");
            let arg = |key: &str| input.and_then(|i| i.get(key)).and_then(Value::as_str);
            let detail = [
                "command",
                "file_path",
                "notebook_path",
                "pattern",
                "url",
                "path",
            ]
            .into_iter()
            .find_map(arg)
            .unwrap_or("");
            let mut updates = vec![Update::Tool {
                name: cap(name, 60),
                detail: cap(detail, MAX_LINE_CHARS),
            }];
            if matches!(name, "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
                let path = arg("file_path").or_else(|| arg("notebook_path"));
                if let (Some(id), Some(path)) = (field("id"), path) {
                    updates.push(Update::Editing {
                        id: cap(id, 100),
                        path: cap(path, 1000),
                        change: change_of(name, input),
                    });
                }
            }
            updates
        }
        _ => Vec::new(),
    }
}

/// What an edit asked for, as diff lines ("-" before, "+" after; a file
/// written whole is all "+"). The reviewer is handed the agent's own
/// changes: no git runs in the folder (it would run the repository's
/// filters and hooks), and your own changes there are not mixed in.
pub(super) fn change_of(name: &str, input: Option<&Value>) -> String {
    let Some(input) = input else {
        return String::new();
    };
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    // (what the hunk is, before, after)
    let edit = |e: &Value| {
        let every = e.get("replace_all") == Some(&Value::Bool(true));
        let head = if every { "@@ every occurrence" } else { "@@" };
        (
            head.to_owned(),
            text(e, "old_string"),
            text(e, "new_string"),
        )
    };
    let hunks: Vec<(String, String, String)> = match name {
        "Edit" => vec![edit(input)],
        "MultiEdit" => input
            .get("edits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(edit)
            .collect(),
        "Write" => vec![(
            "@@ written whole".into(),
            String::new(),
            text(input, "content"),
        )],
        "NotebookEdit" => {
            let mode = input
                .get("edit_mode")
                .and_then(Value::as_str)
                .unwrap_or("replace");
            let cell = input.get("cell_id").and_then(Value::as_str).unwrap_or("");
            vec![(
                cap(&format!("@@ cell {cell} {mode}"), 120),
                String::new(),
                text(input, "new_source"),
            )]
        }
        _ => Vec::new(),
    };
    let mut out = String::new();
    for (head, old, new) in hunks {
        out.push_str(&head);
        out.push('\n');
        for line in old.lines() {
            out.push_str(&format!("-{line}\n"));
        }
        for line in new.lines() {
            out.push_str(&format!("+{line}\n"));
        }
        if out.len() > MAX_DIFF_BYTES {
            break;
        }
    }
    cut(out, MAX_DIFF_BYTES)
}

/// One line of `codex exec --json`.
pub fn read_codex(line: &str) -> Vec<Update> {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return Vec::new();
    };
    let item = value.get("item");
    let item_type = item.and_then(|i| i.get("type")).and_then(Value::as_str);
    let item_text = |key: &str| item.and_then(|i| i.get(key)).and_then(Value::as_str);
    match value.get("type").and_then(Value::as_str) {
        Some("thread.started") => value
            .get("thread_id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(|id| vec![Update::Session(cap(id, 100))])
            .unwrap_or_default(),
        Some("item.started") if item_type == Some("command_execution") => item_text("command")
            .map(|c| {
                vec![Update::Tool {
                    name: "Bash".into(),
                    detail: cap(unwrap_shell(c), MAX_LINE_CHARS),
                }]
            })
            .unwrap_or_default(),
        Some("item.completed") => match item_type {
            Some("agent_message") => item_text("text")
                .filter(|t| !t.trim().is_empty())
                .map(|t| vec![Update::Text(cap(t, MAX_ANSWER_CHARS))])
                .unwrap_or_default(),
            Some("file_change") if item_text("status") != Some("failed") => item
                .and_then(|i| i.get("changes"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| c.get("path").and_then(Value::as_str))
                .map(|p| Update::File(cap(p, 1000)))
                .collect(),
            _ => Vec::new(),
        },
        Some("turn.completed") => vec![Update::Result {
            ok: true,
            answer: None,
            refused: 0,
        }],
        Some("turn.failed") => {
            let reason = value
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("Codex stopped");
            vec![Update::Error(cap(reason, MAX_LINE_CHARS))]
        }
        Some("error") => {
            let reason = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Codex failed");
            vec![Update::Error(cap(reason, MAX_LINE_CHARS))]
        }
        _ => Vec::new(),
    }
}

/// Codex runs each command through a login shell (`/bin/zsh -lc '…'`):
/// what is shown is the command inside.
fn unwrap_shell(command: &str) -> &str {
    for flag in [" -lc '", " -c '"] {
        if let Some(at) = command.find(flag) {
            let shell = &command[..at];
            // `get`: the flag can be the command's very end, its quote the last one.
            if let Some(inner) = command
                .get(at + flag.len()..command.len().saturating_sub(1))
                .filter(|_| shell.ends_with("sh") && command.ends_with('\''))
            {
                if !inner.contains('\'') {
                    return inner;
                }
            }
        }
    }
    command
}

/// Codex prints its own events, and sends no hook events in this mode: the
/// island sees them as a session's, marked with the request.
pub fn codex_events(
    request: &str,
    folder: &str,
    prompt: &str,
    thread: Option<&str>,
    update: &Update,
) -> Vec<HookEvent> {
    let Some(thread) = thread else {
        return Vec::new();
    };
    let event = |name: &str, extra: Value| {
        let mut value = serde_json::json!({
            "hook_event_name": name,
            "session_id": thread,
            "cortex_agent": Agent::Codex.id(),
            "cortex_request": request,
            "cwd": folder,
        });
        if let (Some(target), Some(fields)) = (value.as_object_mut(), extra.as_object()) {
            target.extend(fields.clone());
        }
        HookEvent::parse(&value.to_string()).ok()
    };
    let events = match update {
        Update::Session(_) => vec![
            event("SessionStart", serde_json::json!({})),
            event("UserPromptSubmit", serde_json::json!({ "prompt": prompt })),
        ],
        Update::Tool { name, detail } => vec![event(
            "PreToolUse",
            serde_json::json!({ "tool_name": name, "tool_input": { "command": detail } }),
        )],
        Update::Result { .. } => vec![event("Stop", serde_json::json!({}))],
        Update::Error(reason) => vec![event(
            "StopFailure",
            serde_json::json!({ "message": reason }),
        )],
        Update::File(_) | Update::Text(_) | Update::Editing { .. } | Update::ToolResult { .. } => {
            Vec::new()
        }
    };
    events.into_iter().flatten().collect()
}

/// A request's session leaves the island when the request ends: Claude's own
/// `SessionEnd` never comes when its run was killed, and Codex sends none.
pub fn session_end(agent: Agent, session: &str) -> Option<HookEvent> {
    let line = serde_json::json!({
        "hook_event_name": "SessionEnd",
        "session_id": session,
        "cortex_agent": agent.id(),
    });
    HookEvent::parse(&line.to_string()).ok()
}
