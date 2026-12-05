//! Tidying the list of every conversation (#262): one hidden stays where it
//! is, only Ferlo's list leaves it out; one deleted goes to the Trash, and
//! only when it is stopped (decision 48).

use super::{is_id, Agent};
use serde::Serialize;
use std::collections::HashSet;

/// Hidden conversations kept, at most: past it, the one hidden longest ago
/// is let go (shown again).
pub const MAX_HIDDEN: usize = 1_000;
/// Conversations one confirmation moves to the Trash, at most.
pub const MAX_TRASHED: usize = 100;
/// Written to this recently, it may be at work with no hook telling Ferlo.
pub const QUIET_MS: u64 = 60_000;

/// How a conversation is written down among the hidden: "claude <id>".
pub fn conversation_key(agent: Agent, id: &str) -> Option<String> {
    let agent = match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
    };
    is_id(id).then(|| format!("{agent} {id}"))
}

fn is_key(key: &str) -> bool {
    key.split_once(' ')
        .is_some_and(|(agent, id)| matches!(agent, "claude" | "codex") && is_id(id))
}

/// The hidden ones, as their file says: an odd entry is left out, each once,
/// the last [`MAX_HIDDEN`] kept; none from a file that does not read as one.
/// `None` for one another version of Ferlo wrote: it is kept as it is.
pub fn hidden_from_json(json: &str) -> Option<Vec<String>> {
    let Ok(file) = serde_json::from_str::<serde_json::Value>(json) else {
        return Some(Vec::new());
    };
    match file.get("version") {
        None => return Some(Vec::new()),
        Some(version) if version.as_u64() == Some(1) => {}
        Some(_) => return None,
    }
    let keys = file["hidden"].as_array().into_iter().flatten();
    Some(kept(
        keys.filter_map(serde_json::Value::as_str)
            .map(str::to_owned),
    ))
}

pub fn hidden_to_json(hidden: &[String]) -> String {
    serde_json::json!({ "version": 1, "hidden": hidden }).to_string()
}

/// `keys` hidden (newest last), or shown again.
pub fn hidden_changed(hidden: &[String], keys: &[String], hide: bool) -> Vec<String> {
    let changed: HashSet<&str> = keys.iter().map(String::as_str).collect();
    let others = hidden.iter().filter(|key| !changed.contains(key.as_str()));
    let added = keys.iter().filter(|_| hide);
    kept(others.chain(added).cloned())
}

/// Valid keys, each once (its last place), the newest [`MAX_HIDDEN`].
fn kept(keys: impl DoubleEndedIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut newest: Vec<String> = keys
        .rev()
        .filter(|key| is_key(key) && seen.insert(key.clone()))
        .take(MAX_HIDDEN)
        .collect();
    newest.reverse();
    newest
}

/// What became of a conversation sent to the Trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trashed {
    Moved,
    /// At work now: it stays.
    Running,
    /// Not among those read, or no longer there.
    Gone,
    /// The system did not move it.
    Failed,
}

/// Only a stopped one: not at work in Ferlo, nor written to in the last
/// [`QUIET_MS`] (an agent at work with no hook). A time ahead of now is
/// taken as now.
pub fn may_trash(live: bool, modified_ms: u64, now_ms: u64) -> bool {
    !live && now_ms.saturating_sub(modified_ms) >= QUIET_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "4ef046cc-ad8a-42ff-9978-3822d04228f4";

    #[test]
    fn a_hidden_conversation_is_written_down_by_its_agent_and_id() {
        assert_eq!(
            conversation_key(Agent::Claude, ID).as_deref(),
            Some("claude 4ef046cc-ad8a-42ff-9978-3822d04228f4")
        );
        assert_eq!(
            conversation_key(Agent::Codex, "019a").as_deref(),
            Some("codex 019a")
        );
        for bad in ["", "../x", "a b", "a\nb"] {
            assert_eq!(conversation_key(Agent::Claude, bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_hidden_list_keeps_valid_keys_once_and_the_newest_past_its_cap() {
        let json = r#"{"version":1,"hidden":["claude a1","codex b2","claude a1","gemini c3","claude ../x",7,"codex b2 x"]}"#;
        // Each once, where it was hidden last.
        assert_eq!(hidden_from_json(json).unwrap(), ["codex b2", "claude a1"]);
        for broken in ["", "[]", "{}", r#"{"version":1,"hidden":"claude a1"}"#] {
            assert_eq!(hidden_from_json(broken), Some(Vec::new()), "{broken}");
        }
        // Another version's: kept as it is.
        for other in [
            r#"{"version":2,"hidden":["claude a1"]}"#,
            r#"{"version":-1,"hidden":["claude a1"]}"#,
            r#"{"version":"1","hidden":["claude a1"]}"#,
        ] {
            assert_eq!(hidden_from_json(other), None, "{other}");
        }
        let many: Vec<String> = (0..MAX_HIDDEN + 5)
            .map(|n| format!("claude c{n}"))
            .collect();
        let kept = hidden_from_json(&hidden_to_json(&many)).unwrap();
        assert_eq!(kept.len(), MAX_HIDDEN);
        assert_eq!(kept[0], "claude c5");
        assert_eq!(hidden_from_json(&hidden_to_json(&kept)).unwrap(), kept);
    }

    #[test]
    fn hiding_adds_the_newest_last_and_showing_again_takes_them_out() {
        let hidden = vec!["claude a1".to_owned(), "codex b2".to_owned()];
        let keys = |keys: &[&str]| keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            hidden_changed(&hidden, &keys(&["claude a1", "claude c3"]), true),
            ["codex b2", "claude a1", "claude c3"]
        );
        assert_eq!(
            hidden_changed(&hidden, &keys(&["claude a1", "claude zz"]), false),
            ["codex b2"]
        );
        assert_eq!(
            hidden_changed(&hidden, &keys(&["bad key"]), true),
            ["claude a1", "codex b2"]
        );
        let full: Vec<String> = (0..MAX_HIDDEN).map(|n| format!("claude c{n}")).collect();
        let changed = hidden_changed(&full, &keys(&["claude new"]), true);
        assert_eq!(
            (
                changed.len(),
                changed[0].as_str(),
                changed[MAX_HIDDEN - 1].as_str()
            ),
            (MAX_HIDDEN, "claude c1", "claude new")
        );
    }

    #[test]
    fn only_a_stopped_conversation_may_go_to_the_trash() {
        let now = 10 * QUIET_MS;
        assert!(may_trash(false, now - QUIET_MS, now));
        assert!(
            !may_trash(true, now - 5 * QUIET_MS, now),
            "at work in Ferlo"
        );
        assert!(
            !may_trash(false, now - QUIET_MS + 1, now),
            "written to just now"
        );
        assert!(!may_trash(false, now + 1_000, now), "a time ahead of now");
    }
}
