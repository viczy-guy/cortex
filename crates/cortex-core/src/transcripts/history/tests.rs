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
            // An older version: no status, done once answered.
            call("h3", "Task", json!({"description": "Count the tests"})),
            answer("h3", false, "42", json!({"agentId": "a3"})),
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
            Entry::Helper {
                name: "general-purpose".into(),
                ask: "Count the tests".into(),
                steps: None,
                ok: Some(true)
            },
        ]
    );
}

#[test]
fn a_command_gone_on_in_the_background_has_no_answer_yet() {
    let history = claude(
        30,
        &[
            you(json!("Run the server")),
            call("b1", "Bash", json!({"command": "npm run dev"})),
            answer(
                "b1",
                false,
                "Command running in background",
                json!({"stdout": "", "stderr": "", "interrupted": false, "backgroundTaskId": "bg1", "timedOutAfterMs": 120000}),
            ),
            call("b2", "Bash", json!({"command": "npm test"})),
            answer(
                "b2",
                true,
                "failed",
                json!({"stdout": "", "stderr": "", "backgroundTaskId": "bg2"}),
            ),
        ],
    );
    assert_eq!(
        history.entries[1..],
        [
            ran(Did::Ran, "npm run dev", None),
            tool(
                Did::Ran,
                "npm test".into(),
                Some(false),
                Some("failed".into())
            ),
        ]
    );
}

#[test]
fn a_long_run_of_tools_with_no_word_between_keeps_its_last_ones() {
    let mut lines = vec![you(json!("Fix every test"))];
    for n in 0..120 {
        lines.push(call(
            &format!("r{n}"),
            "Bash",
            json!({"command": format!("step {n}")}),
        ));
    }
    let history = claude(2, &lines);
    assert_eq!(history.entries.len(), 2 * PER_MESSAGE);
    assert_eq!(history.entries[0], ran(Did::Ran, "step 20", None));
    // Your message went with the oldest of them: counted among the earlier ones.
    assert_eq!(history.earlier, 1);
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
                format!("{FOLDER}/src/app.ts"): {"type": "update", "unified_diff": "--- a/src/app.ts\n+++ b/src/app.ts\n@@ -1,2 +1,3 @@\n-old\n---dashes\n+new\n+more\n+++plus\n", "move_path": null},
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
            counted(ran(Did::Edited, "src/app.ts", Some(true)), 3, 2),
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
        Some("Set-Location -LiteralPath 'C:\\Users\\ana\\it’’s [x]' -ErrorAction Stop; codex resume 019a")
    );
    // No folder: it would go on wherever it is typed.
    assert_eq!(resume_command(Agent::Codex, "", "019a", false), None);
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
