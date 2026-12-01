//! What Ferlo hands to an agent's CLI: the request's id, the prompt and the
//! arguments for Claude Code and the Codex.

use super::*;

/// A request's id: the shape of a UUID, lower case, as `--session-id` takes
/// it. The relay and the app honor nothing else.
pub fn is_request_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// A version-4 UUID from 128 random bits.
pub fn new_id(random: u128) -> String {
    let mut bytes = random.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// What you wrote, ready for the CLI's standard input; `None` when empty or
/// longer than [`MAX_PROMPT_CHARS`].
pub fn clean_prompt(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > MAX_PROMPT_CHARS {
        return None;
    }
    Some(text.replace('\0', ""))
}

/// How a request starts: a new conversation (Claude's gets this id), or one
/// to go on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start<'a> {
    New(&'a str),
    Resume(&'a str),
}

/// `claude -p` for a request (ADR 0006): the permission mode you picked in
/// the box (#219; never one that skips the cards), Ferlo's hooks for this
/// run (`settings`), no questions (nobody could answer them in this mode),
/// what you asked on standard input.
pub fn claude_args(
    model: &str,
    mode: Mode,
    effort: &str,
    start: Start<'_>,
    settings: &str,
) -> Vec<String> {
    let permission = match mode {
        // The normal mode's name in Claude Code 2.1's flags.
        Mode::Manual => "manual",
        Mode::Edits => "acceptEdits",
        Mode::Plan => "plan",
        Mode::Auto => "auto",
    };
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--permission-mode",
        permission,
        "--disallowedTools",
        "AskUserQuestion",
        "--settings",
    ]
    .map(String::from)
    .to_vec();
    args.push(settings.to_owned());
    match start {
        Start::New(id) => args.extend(["--session-id".into(), id.to_owned()]),
        Start::Resume(id) => args.extend(["--resume".into(), id.to_owned()]),
    }
    if !model.is_empty() {
        args.extend(["--model".into(), model.to_owned()]);
    }
    if !effort.is_empty() {
        args.extend(["--effort".into(), effort.to_owned()]);
    }
    args
}

/// `codex exec` for a request: its own sandbox (Plan only reads; else it
/// writes in the folder and in the system's temporary folders), no network,
/// JSON events, what you asked on standard input (`-`). Nobody can answer it
/// in this mode: what needs more is refused, or in Auto judged by the Codex's
/// own reviewer, which may allow it outside the sandbox, network included.
/// Its thread id is only known once it starts.
pub fn codex_args(
    model: &str,
    mode: Mode,
    effort: &str,
    folder: &str,
    start: Start<'_>,
    mcp: &[String],
) -> Vec<String> {
    let sandbox = if mode == Mode::Plan {
        "read-only"
    } else {
        "workspace-write"
    };
    let mut args: Vec<String> = vec!["exec".into()];
    match start {
        Start::New(_) => {
            args.extend(["--json", "--skip-git-repo-check", "--sandbox", sandbox].map(String::from))
        }
        Start::Resume(thread) => {
            args.extend(["resume".into(), thread.to_owned()]);
            // `resume` takes no `--sandbox`: the same policy, as a setting.
            args.extend(["--json", "--skip-git-repo-check", "-c"].map(String::from));
            args.push(format!("sandbox_mode=\"{sandbox}\""));
        }
    }
    args.extend(codex_approvals(mode).iter().map(|a| (*a).to_owned()));
    args.extend(CODEX_TERMS.map(String::from));
    // Codex merges its settings' tables: an empty `mcp_servers` would keep
    // yours. Each one is turned off by its name instead.
    for name in mcp.iter().filter(|n| is_server_name(n)) {
        args.extend(["-c".into(), format!("mcp_servers.{name}.enabled=false")]);
    }
    if let Start::New(_) = start {
        args.extend(["-C".into(), folder.to_owned()]);
    }
    if !model.is_empty() {
        args.extend(["-m".into(), model.to_owned()]);
    }
    if !effort.is_empty() {
        args.extend(["-c".into(), format!("model_reasoning_effort=\"{effort}\"")]);
    }
    args.push("-".into());
    args
}

/// Who answers what the sandbox would refuse: nobody, so it is refused; in
/// Automático (#219) the Codex's own reviewer, its "approve for me".
pub(super) fn codex_approvals(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Auto => &[
            "-c",
            "approval_policy=\"on-request\"",
            "-c",
            "approvals_reviewer=\"auto_review\"",
        ],
        Mode::Manual | Mode::Edits | Mode::Plan => &["-c", "approval_policy=\"never\""],
    }
}

/// The sandbox's terms, whatever your Codex settings say (ADR 0006): no
/// network, no folder beyond the request's and the temporary ones, and no
/// apps (Codex's connectors, which would run outside the sandbox with nobody
/// to ask). Your MCP servers are turned off one by one
/// ([`codex_mcp_servers`]).
pub(super) const CODEX_TERMS: [&str; 6] = [
    "-c",
    "sandbox_workspace_write.network_access=false",
    "-c",
    "sandbox_workspace_write.writable_roots=[]",
    "-c",
    "features.apps=false",
];

/// An MCP server's name, safe in a `-c mcp_servers.<name>…` setting.
fn is_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The MCP servers Codex knows (`codex mcp list --json`), to turn each off.
/// `None` when the list cannot be read: then no Codex request starts, since
/// Ferlo could not keep its promise of no MCP servers (ADR 0006).
pub fn codex_mcp_servers(list: &str) -> Option<Vec<String>> {
    let value: Value = serde_json::from_str(list).ok()?;
    let items = value
        .as_array()
        .or_else(|| value.get("servers")?.as_array())?;
    let names: Vec<String> = items
        .iter()
        .filter_map(|s| s.get("name")?.as_str().map(str::to_owned))
        .collect();
    // A name that could not be turned off safely: refuse rather than skip it.
    names.iter().all(|n| is_server_name(n)).then_some(names)
}
