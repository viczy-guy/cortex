//! What Ferlo keeps when it stops by itself (#305): when, which version and
//! where in its code. Never the error's own words: they may hold a path, a
//! name or a piece of what it was reading. Only on this computer; telling
//! GitHub is the user's click.

use serde::{Deserialize, Serialize};

/// A file larger than this is not one of ours.
pub const MAX_BYTES: u64 = 2 * 1024;
const MAX_VERSION: usize = 32;
const MAX_PLACE: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crash {
    pub at_ms: u64,
    pub version: String,
    /// "src-tauri/src/state.rs:140".
    pub place: String,
}

impl Crash {
    /// `file` as the compiler names it: of a library, a path on the computer
    /// that built Ferlo, so only its end is kept.
    pub fn new(at_ms: u64, version: &str, file: &str, line: u32) -> Self {
        let parts: Vec<&str> = file.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        let end = parts[parts.len().saturating_sub(4)..].join("/");
        Self {
            at_ms,
            version: version.chars().take(MAX_VERSION).collect(),
            place: format!("{end}:{line}").chars().take(MAX_PLACE).collect(),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// `None` for a file that is not one of ours.
    pub fn from_json(text: &str) -> Option<Self> {
        let crash: Self = serde_json::from_str(text).ok()?;
        let fits = |s: &str, max: usize| {
            !s.is_empty() && s.chars().count() <= max && !s.contains(char::is_control)
        };
        (fits(&crash.version, MAX_VERSION) && fits(&crash.place, MAX_PLACE)).then_some(crash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_where_without_the_path_of_the_computer_that_built_it() {
        let ours = Crash::new(5, "0.13.0", "src-tauri/src/state.rs", 140);
        assert_eq!(ours.place, "src-tauri/src/state.rs:140");
        let library = "/Users/someone/.cargo/registry/src/index-1/tokio-1.4/src/net/tcp.rs";
        let theirs = Crash::new(5, "0.13.0", library, 7);
        assert_eq!(theirs.place, "tokio-1.4/src/net/tcp.rs:7");
        let windows = Crash::new(5, "0.13.0", r"src-tauri\src\state.rs", 1);
        assert_eq!(windows.place, "src-tauri/src/state.rs:1");
    }

    #[test]
    fn what_was_kept_is_read_back_and_anything_else_is_not() {
        let crash = Crash::new(5, "0.13.0", "src/a.rs", 1);
        assert_eq!(Crash::from_json(&crash.to_json()), Some(crash));
        for other in [
            "",
            "{}",
            r#"{"at_ms":1,"version":"","place":"a"}"#,
            "{\"at_ms\":1,\"version\":\"1\",\"place\":\"a\\nb\"}",
        ] {
            assert_eq!(Crash::from_json(other), None, "{other}");
        }
    }
}
