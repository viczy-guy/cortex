//! Hook events: the single untrusted input of the whole system.
//!
//! Events arrive as one JSON object per line from the socket. Parsing is
//! deliberately lenient about unknown fields and strict about the few we rely
//! on: a malformed event is dropped by the caller, never panics, and unknown
//! event names are preserved as [`EventKind::Other`] so a newer agent cannot
//! crash an older Cortex.

use crate::session::truncate;
use serde::Serialize;
use serde_json::Value;

/// Default agent for events that don't carry a valid `cortex_agent`.
pub const DEFAULT_AGENT: &str = "claude-code";

/// A validated agent identifier: `^[a-z0-9-]{1,24}$`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct AgentId(String);

impl AgentId {
    pub fn parse(raw: &str) -> Option<Self> {
        let ok = !raw.is_empty()
            && raw.len() <= 24
            && raw
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        ok.then(|| Self(raw.to_owned()))
    }

    pub fn default_agent() -> Self {
        Self(DEFAULT_AGENT.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Canonical event vocabulary (Claude Code hook event names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum EventKind {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    Notification,
    PermissionRequest,
    Stop,
    StopFailure,
    SubagentStart,
    SubagentStop,
    SessionEnd,
    /// Unknown name, kept verbatim. Never an error.
    Other(String),
}

impl EventKind {
    fn from_name(name: &str) -> Self {
        match name {
            "SessionStart" => Self::SessionStart,
            "UserPromptSubmit" => Self::UserPromptSubmit,
            "PreToolUse" => Self::PreToolUse,
            "PostToolUse" => Self::PostToolUse,
            "PostToolUseFailure" => Self::PostToolUseFailure,
            "Notification" => Self::Notification,
            "PermissionRequest" => Self::PermissionRequest,
            "Stop" => Self::Stop,
            "StopFailure" => Self::StopFailure,
            "SubagentStart" => Self::SubagentStart,
            "SubagentStop" => Self::SubagentStop,
            "SessionEnd" => Self::SessionEnd,
            other => Self::Other(other.to_owned()),
        }
    }
}

/// What a `Notification` is about, by Claude Code's `notification_type`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Notice {
    /// It waits for the user; also one that does not say, or not known here:
    /// better told for nothing than missed.
    #[default]
    Waits,
    /// Nobody typed for a minute after it finished: its end, told again.
    Idle,
    /// Told and over: a sign-in done, a usage limit lifted, a form answered.
    Told,
}

impl Notice {
    fn from_type(name: Option<&str>) -> Self {
        match name {
            Some("idle_prompt") => Self::Idle,
            Some(
                "auth_success"
                | "auth_storage_failure"
                | "elicitation_complete"
                | "elicitation_response"
                | "agent_completed"
                | "quota_auto_resume_fired"
                | "plugin_notification",
            ) => Self::Told,
            _ => Self::Waits,
        }
    }
}

/// The tool whose `PreToolUse` carries a question for the user. Answering it
/// from a hook is the documented way to reply to `AskUserQuestion`.
pub const QUESTION_TOOL: &str = "AskUserQuestion";

/// A parsed, validated hook event.
#[derive(Debug, Clone, Serialize)]
pub struct HookEvent {
    pub kind: EventKind,
    pub agent: AgentId,
    pub session_id: String,
    pub tool_name: Option<String>,
    pub tool_input: Option<Value>,
    pub prompt: Option<String>,
    pub message: Option<String>,
    /// What a `Notification` is about; Claude Code's alone say.
    pub notice: Notice,
    /// Current working directory of the session, when the agent sends one.
    pub cwd: Option<String>,
    /// The project it runs in, as Claude Code gives its hooks
    /// (`CLAUDE_PROJECT_DIR`, which the relay adds): unlike `cwd`, a `cd`
    /// does not move it (#256).
    pub project: Option<String>,
    /// Surely Claude Code's: it names no agent, or names `claude-code`. One
    /// naming an agent badly falls back to it as `agent`, but is not it: what
    /// only Claude Code's schema means counts only here (#256).
    pub claude_code: bool,
    /// The request asked from the island this event belongs to (ADR 0006),
    /// as the relay of a run Ferlo started marks it. Only a well-formed id is
    /// kept; the app then honors only the ids it started itself.
    pub request: Option<String>,
    /// The helper that did it (#257): Claude Code marks each event of a
    /// subagent with its `agent_id` and `agent_type`; the conversation's own
    /// events carry no `agent_id`.
    pub helper: Option<HelperRef>,
    /// What a `Stop` leaves at work (#257): Claude Code's `background_tasks`.
    /// `None` from one that does not say.
    pub at_work: Option<Vec<AtWork>>,
}

/// A task a `Stop` leaves at work (#257).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AtWork {
    /// A helper's is its `agent_id`.
    pub id: String,
    /// A helper's kind (a task of `type` "subagent"); `None` for other work,
    /// a shell or a monitor.
    pub helper: Option<String>,
    /// What a helper was asked (its `description`).
    pub asked: Option<String>,
}

/// Which helper an event is from (#257).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HelperRef {
    /// Claude Code's `agent_id`, the same on all of its events.
    pub id: String,
    /// Its kind (`agent_type`): "Explore", "aws-security-auditor"; empty when not given.
    pub name: String,
}

/// Longest helper id kept: Claude Code's are short; a longer one is not its.
const MAX_HELPER_ID: usize = 64;
/// Longest helper name shown, in characters.
pub(crate) const MAX_HELPER_NAME: usize = 64;
/// Longest "what a helper was asked" kept, in characters.
pub(crate) const MAX_ASKED: usize = 120;
/// Most tasks at work read from one `Stop`.
const MAX_AT_WORK: usize = 256;

/// Why an event line was rejected.
#[derive(Debug, PartialEq, Eq)]
pub enum ParseError {
    NotJson,
    NotAnObject,
    MissingEventName,
    MissingSessionId,
    TooLarge,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::NotJson => "line is not valid JSON",
            Self::NotAnObject => "event is not a JSON object",
            Self::MissingEventName => "missing hook_event_name",
            Self::MissingSessionId => "missing session_id",
            Self::TooLarge => "event exceeds size limit",
        };
        f.write_str(s)
    }
}

/// Hard cap on a single event line. Anything larger is hostile or broken.
pub const MAX_EVENT_BYTES: usize = 1_000_000;

impl HookEvent {
    /// Parse one event line. Lenient on extras, strict on essentials.
    pub fn parse(line: &str) -> Result<Self, ParseError> {
        if line.len() > MAX_EVENT_BYTES {
            return Err(ParseError::TooLarge);
        }
        let value: Value = serde_json::from_str(line).map_err(|_| ParseError::NotJson)?;
        let obj = value.as_object().ok_or(ParseError::NotAnObject)?;

        let name = obj
            .get("hook_event_name")
            .and_then(Value::as_str)
            .ok_or(ParseError::MissingEventName)?;
        let session_id = obj
            .get("session_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or(ParseError::MissingSessionId)?
            .to_owned();

        let agent = obj
            .get("cortex_agent")
            .and_then(Value::as_str)
            .and_then(AgentId::parse)
            .unwrap_or_else(AgentId::default_agent);

        let get_str = |key: &str| obj.get(key).and_then(Value::as_str).map(str::to_owned);
        let claude_code = obj
            .get("cortex_agent")
            .is_none_or(|a| a.as_str() == Some(DEFAULT_AGENT));

        Ok(Self {
            kind: EventKind::from_name(name),
            agent,
            session_id,
            tool_name: get_str("tool_name"),
            tool_input: obj.get("tool_input").cloned(),
            prompt: get_str("prompt"),
            message: get_str("message"),
            notice: Notice::from_type(
                get_str("notification_type")
                    .filter(|_| claude_code)
                    .as_deref(),
            ),
            cwd: get_str("cwd"),
            // Claude Code's alone (#256): an agent it started inherits its variable.
            project: get_str("cortex_project").filter(|p| claude_code && !p.is_empty()),
            claude_code,
            request: get_str("cortex_request").filter(|id| crate::requests::is_request_id(id)),
            helper: get_str("agent_id")
                .filter(|id| claude_code && !id.is_empty() && id.len() <= MAX_HELPER_ID)
                .map(|id| HelperRef {
                    id,
                    name: get_str("agent_type")
                        .map(|n| truncate(&n, MAX_HELPER_NAME))
                        .unwrap_or_default(),
                }),
            at_work: obj
                .get("background_tasks")
                .and_then(Value::as_array)
                .filter(|_| claude_code)
                .map(|tasks| {
                    tasks
                        .iter()
                        .filter_map(|task| {
                            let field = |key: &str| task.get(key).and_then(Value::as_str);
                            let id = field("id")
                                .filter(|id| !id.is_empty() && id.len() <= MAX_HELPER_ID)?;
                            let helper = (field("type") == Some("subagent")).then(|| {
                                truncate(field("agent_type").unwrap_or_default(), MAX_HELPER_NAME)
                            });
                            let asked = helper
                                .as_ref()
                                .and(field("description"))
                                .map(|d| truncate(d, MAX_ASKED));
                            Some(AtWork {
                                id: id.to_owned(),
                                helper,
                                asked,
                            })
                        })
                        .take(MAX_AT_WORK)
                        .collect()
                }),
        })
    }

    /// A question for the user (`PreToolUse` of [`QUESTION_TOOL`]).
    pub fn is_question(&self) -> bool {
        self.kind == EventKind::PreToolUse && self.tool_name.as_deref() == Some(QUESTION_TOOL)
    }

    /// Events where the sender waits for a user decision on the same
    /// connection. Must stay in sync with `cortex-hook`.
    pub fn is_blocking(&self) -> bool {
        self.kind == EventKind::PermissionRequest || self.is_question()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_minimal_event() {
        let ev = HookEvent::parse(r#"{"hook_event_name":"Stop","session_id":"s1"}"#).unwrap();
        assert_eq!(ev.kind, EventKind::Stop);
        assert_eq!(ev.session_id, "s1");
        assert_eq!(ev.agent.as_str(), DEFAULT_AGENT);
    }

    #[test]
    fn only_a_well_formed_request_mark_is_kept() {
        let id = "0b5a7c1e-3f2d-4a6b-8c9d-0e1f2a3b4c5d";
        let marked =
            format!(r#"{{"hook_event_name":"Stop","session_id":"s","cortex_request":"{id}"}}"#);
        assert_eq!(
            HookEvent::parse(&marked).unwrap().request.as_deref(),
            Some(id)
        );
        for bad in [r#""x""#, "3", r#""0B5A7C1E-3F2D-4A6B-8C9D-0E1F2A3B4C5D""#] {
            let line =
                format!(r#"{{"hook_event_name":"Stop","session_id":"s","cortex_request":{bad}}}"#);
            assert_eq!(HookEvent::parse(&line).unwrap().request, None, "{bad}");
        }
    }

    #[test]
    fn a_helpers_event_says_which_helper_did_it() {
        let helper = |extra: &str| {
            HookEvent::parse(&format!(
                r#"{{"hook_event_name":"PreToolUse","session_id":"s"{extra}}}"#
            ))
            .unwrap()
            .helper
        };
        assert_eq!(
            helper(r#","agent_id":"a1","agent_type":"Explore""#),
            Some(HelperRef {
                id: "a1".into(),
                name: "Explore".into()
            })
        );
        // The conversation's own: no `agent_id`, whatever its `agent_type`.
        assert_eq!(helper(r#","agent_type":"my-main-agent""#), None);
        assert_eq!(helper(r#","agent_id":"""#), None);
        assert_eq!(
            helper(&format!(r#","agent_id":"{}""#, "a".repeat(65))),
            None
        );
        // Another agent's events are not Claude Code's schema.
        assert_eq!(helper(r#","agent_id":"a1","cortex_agent":"codex""#), None);
        let long = helper(&format!(
            r#","agent_id":"a1","agent_type":"{}""#,
            "x".repeat(80)
        ));
        assert_eq!(long.unwrap().name.chars().count(), 65);
    }

    #[test]
    fn a_stop_says_what_it_leaves_at_work() {
        let at_work = |extra: &str| {
            HookEvent::parse(&format!(
                r#"{{"hook_event_name":"Stop","session_id":"s"{extra}}}"#
            ))
            .unwrap()
            .at_work
        };
        let tasks = format!(
            r#","background_tasks":[{{"id":"a1","type":"subagent","agent_type":"Plan","description":"Plan the fix"}},{{"id":"b2","type":"shell","description":"npm run dev"}},{{"id":"a3","type":"subagent"}},{{"type":"subagent"}},{{"id":""}},{{"id":"{}"}}]"#,
            "a".repeat(65)
        );
        let task = |id: &str, helper: Option<&str>, asked: Option<&str>| AtWork {
            id: id.into(),
            helper: helper.map(Into::into),
            asked: asked.map(Into::into),
        };
        assert_eq!(
            at_work(&tasks),
            Some(vec![
                task("a1", Some("Plan"), Some("Plan the fix")),
                // Work that is not a helper counts by its id alone.
                task("b2", None, None),
                task("a3", Some(""), None),
            ])
        );
        assert_eq!(at_work(r#","background_tasks":[]"#), Some(vec![]));
        // An older Claude Code does not say; another agent's list is not its.
        assert_eq!(at_work(""), None);
        assert_eq!(
            at_work(r#","background_tasks":[{"id":"a1"}],"cortex_agent":"codex""#),
            None
        );
    }

    #[test]
    fn only_claude_codes_events_name_a_project() {
        let line = |agent: &str| {
            format!(
                r#"{{"hook_event_name":"Stop","session_id":"s","cortex_project":"/work/app"{agent}}}"#
            )
        };
        let project = |agent: &str| HookEvent::parse(&line(agent)).unwrap().project;
        assert_eq!(project("").as_deref(), Some("/work/app"));
        assert_eq!(
            project(r#","cortex_agent":"claude-code""#).as_deref(),
            Some("/work/app")
        );
        assert_eq!(project(r#","cortex_agent":"codex""#), None);
        assert_eq!(project(r#","cortex_agent":"Bad Name""#), None);
    }

    #[test]
    fn keeps_unknown_event_names() {
        let ev = HookEvent::parse(r#"{"hook_event_name":"FutureThing","session_id":"s"}"#).unwrap();
        assert_eq!(ev.kind, EventKind::Other("FutureThing".into()));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(
            HookEvent::parse("not json").unwrap_err(),
            ParseError::NotJson
        );
        assert_eq!(
            HookEvent::parse("[1,2]").unwrap_err(),
            ParseError::NotAnObject
        );
        assert_eq!(
            HookEvent::parse(r#"{"session_id":"s"}"#).unwrap_err(),
            ParseError::MissingEventName
        );
        assert_eq!(
            HookEvent::parse(r#"{"hook_event_name":"Stop"}"#).unwrap_err(),
            ParseError::MissingSessionId
        );
    }

    #[test]
    fn invalid_agent_name_falls_back_to_default() {
        for bad in ["UPPER", "has space", "wa\u{30c4}y", "", &"x".repeat(25)] {
            let line = format!(
                r#"{{"hook_event_name":"Stop","session_id":"s","cortex_agent":{}}}"#,
                serde_json::to_string(bad).unwrap()
            );
            let ev = HookEvent::parse(&line).unwrap();
            assert_eq!(
                ev.agent.as_str(),
                DEFAULT_AGENT,
                "agent {bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn valid_agent_name_is_kept() {
        let ev = HookEvent::parse(
            r#"{"hook_event_name":"Stop","session_id":"s","cortex_agent":"my-tool-2"}"#,
        )
        .unwrap();
        assert_eq!(ev.agent.as_str(), "my-tool-2");
    }

    #[test]
    fn oversized_line_is_rejected() {
        let line = format!(
            r#"{{"hook_event_name":"Stop","session_id":"s","pad":"{}"}}"#,
            "a".repeat(MAX_EVENT_BYTES)
        );
        assert_eq!(HookEvent::parse(&line).unwrap_err(), ParseError::TooLarge);
    }

    #[test]
    fn only_approvals_and_questions_block() {
        let ev = |json: &str| HookEvent::parse(json).unwrap();
        assert!(ev(r#"{"hook_event_name":"PermissionRequest","session_id":"s"}"#).is_blocking());
        assert!(ev(
            r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion"}"#
        )
        .is_blocking());
        assert!(
            !ev(r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"Bash"}"#)
                .is_blocking()
        );
        assert!(!ev(r#"{"hook_event_name":"Stop","session_id":"s"}"#).is_blocking());
    }
}
