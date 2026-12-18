//! Cortex domain logic.
//!
//! Pure Rust: no I/O, no Tauri, no platform code. Everything here is driven by
//! [`event::HookEvent`] values and plain timestamps, which keeps it fully
//! unit-testable.

// The preferences are one object of more than sixty keys, to `json!`.
#![recursion_limit = "256"]

pub mod analysis;
pub mod approval;
pub mod atlantis;
pub mod autostart;
pub mod away;
pub mod cleanup;
pub mod crash;
pub mod day;
pub mod diff;
pub mod event;
pub mod explain;
pub mod extensions;
pub mod gaze;
pub mod github;
pub mod hooks;
pub mod jira;
pub mod look;
pub mod music;
pub mod notices;
pub mod people;
pub mod photos;
pub mod placement;
pub mod prefs;
pub mod protocol;
pub mod recovery;
pub mod reply;
pub mod requests;
pub mod review;
pub mod robots;
pub mod session;
pub mod suggestion;
pub mod tasks;
pub mod transcripts;

pub use approval::{
    rules_from_json, rules_to_json, AlwaysRule, ApprovalQueue, PendingApproval, Registered,
    MAX_RULES,
};
pub use event::{AgentId, AtWork, EventKind, HelperRef, HookEvent};
pub use github::{GithubSummary, PullRequest};
pub use protocol::{Answers, Decision, DecisionResponse};
pub use session::{Session, SessionBoard, SessionKey, SessionState};
