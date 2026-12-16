//! Requests asked from the island (#86, ADR 0006): what Ferlo hands to an
//! agent's CLI, and what it reads back from it. Pure: the app starts the
//! processes, writes what you asked to their standard input and passes each
//! line they print through [`read_claude`] or [`read_codex`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::event::HookEvent;

mod catalog;
mod cli;
mod log;
mod review;
mod stream;
#[cfg(test)]
mod tests;

pub use catalog::*;
pub use cli::*;
pub use log::*;
pub use review::*;
pub use stream::*;

/// Requests running at once; the next ones wait their turn (ADR 0006).
pub const MAX_RUNNING: usize = 3;
/// Requests waiting their turn; beyond, the box says "busy". With the ones
/// running they all fit in the island's list of the last ten.
pub const MAX_WAITING: usize = 5;
/// What you write, in characters.
pub const MAX_PROMPT_CHARS: usize = 20_000;
/// Requests kept in the private log.
pub const MAX_LOG: usize = 100;
/// Conversations kept (#225): the newest ones, each with its last messages.
pub const MAX_CHATS: usize = 10;
pub const MAX_CHAT_MESSAGES: usize = 50;
pub const MAX_CHAT_NAME: usize = 60;
/// The saved file at most: below what the app reads back at launch, so a
/// file it writes is never one it cannot read.
pub const MAX_SAVED_BYTES: usize = 12 << 20;
/// Folders kept for the box's menu, newest first.
pub const MAX_RECENT_FOLDERS: usize = 8;
/// An answer kept, in characters.
pub const MAX_ANSWER_CHARS: usize = 20_000;
/// Files kept per request.
pub const MAX_FILES: usize = 50;
/// Folders you trusted, the oldest forgotten first.
pub const MAX_TRUSTED: usize = 200;
const MAX_LINE_CHARS: usize = 300;
/// A request's card waits this long for you, then counts as a "no" (ADR 0006).
pub const CARD_WAIT_MS: u64 = 9 * 60 * 1000;
/// The variable that marks an agent Ferlo started, for the relay its hooks run.
pub const ENV_VAR: &str = "CORTEX_REQUEST";

/// The agents the box starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agent {
    ClaudeCode,
    Codex,
}

impl Agent {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "claude-code" => Some(Self::ClaudeCode),
            "codex" => Some(Self::Codex),
            _ => None,
        }
    }

    /// The name the island and the hooks use for it.
    pub fn id(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
        }
    }
}

/// Claude Code's aliases for its latest models, when its own list cannot be
/// read; "" is the one your Claude Code uses.
pub const CLAUDE_MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// A model the CLI takes as it is: a name from the agent's own list (#219),
/// never one that could pass for a flag. "" is always the agent's default.
pub fn valid_model(model: &str) -> bool {
    model.is_empty() || is_slug(model)
}

/// An effort the CLI takes ("high", "xhigh"…); "" is the agent's default.
pub fn valid_effort(effort: &str) -> bool {
    effort.is_empty() || (effort.len() <= 16 && is_slug(effort))
}

fn is_slug(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && !name.starts_with(['-', '.'])
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}

/// How much an agent does without asking (#219), as its own menu says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Claude Code asks before each action: a card each.
    Manual,
    /// Claude Code edits the folder's files without asking; the Codex writes
    /// in its sandbox.
    Edits,
    /// It only reads and writes a plan.
    Plan,
    /// The agent's own reviewer approves what it judges safe.
    Auto,
}

impl Mode {
    /// An agent's modes, as its own menu has them, its default first. The
    /// Codex has no one to ask in Ferlo: it has no manual mode.
    pub fn all_for(agent: Agent) -> &'static [Mode] {
        match agent {
            Agent::ClaudeCode => &[Self::Manual, Self::Edits, Self::Plan, Self::Auto],
            Agent::Codex => &[Self::Edits, Self::Plan, Self::Auto],
        }
    }

    /// The one a request gets when none was picked: as before #219.
    pub fn default_for(agent: Agent) -> Self {
        Self::all_for(agent)[0]
    }

    pub fn fits(self, agent: Agent) -> bool {
        Self::all_for(agent).contains(&self)
    }
}

/// A mode in the saved file: one this version does not know (a newer one
/// wrote it) is no mode, and the rest of the entry is kept.
fn saved_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Mode>, D::Error> {
    Ok(Value::deserialize(d)
        .ok()
        .and_then(|v| serde_json::from_value(v).ok()))
}

/// The first line of an answer, for a notice: no Markdown marks, at most
/// `max` characters.
pub fn first_line(answer: &str, max: usize) -> String {
    let line = answer
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '>', '-', '*']).trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let plain: String = line.chars().filter(|c| !matches!(c, '`' | '*')).collect();
    cap(plain.trim(), max)
}

pub(crate) fn cap(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The end of a text cut to fit.
const CUT: &str = "[… cut]\n";

/// `text` within `max` bytes, at a character's edge, and the cut mark
/// after it when cut.
fn cut(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(CUT);
    text
}
