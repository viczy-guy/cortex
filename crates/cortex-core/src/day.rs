//! What Home keeps between one launch and the next (#305): what happened
//! today and yesterday, each as a title, a time and where it leads, never a
//! conversation's words nor code; and the notices marked done, so they do
//! not come back with the next launch. The island writes it; here it is cut
//! to size and to the last two days, whatever the file says.

use serde::{Deserialize, Serialize};

/// What happened, at most: the newest stay.
pub const MAX_ENTRIES: usize = 200;
/// The notices marked done, at most: the newest stay.
pub const MAX_DONE: usize = 500;
/// How long what happened is kept.
pub const KEPT_MS: u64 = 48 * 3_600_000;
/// Past this the file is not Ferlo's: full, with every letter escaped, it takes less.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

const VERSION: u32 = 1;
const MAX_KEY: usize = 400;
const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Agents,
    Prs,
    Infra,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Green,
    Blue,
    Atlantis,
    Amber,
    Red,
}

/// One thing that happened: "Claude Code finished · api", at 14:52.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Its notice's: the same thing is never there twice.
    pub key: String,
    pub at_ms: u64,
    /// When Ferlo knew of it: GitHub tells minutes later. New is by this.
    #[serde(default)]
    pub came_ms: u64,
    pub area: Area,
    pub tone: Tone,
    pub say: String,
    pub place: String,
    /// The agent and its conversation, when it is one's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The page it is about: its pull request, its comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub entries: Vec<Entry>,
    /// What came (`came_ms`) after it is new.
    pub seen_ms: u64,
    /// The notices marked done, by their keys, the last one last.
    pub done: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    #[serde(flatten)]
    day: Day,
}

/// The day a file holds, cut to size; empty from one that does not read as
/// one. `None` for one another version of Ferlo wrote: it is kept as it is.
pub fn day_from_json(json: &str, now_ms: u64) -> Option<Day> {
    let version = serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|file| file.get("version")?.as_u64());
    match version {
        Some(version) if version != u64::from(VERSION) => None,
        _ => Some(
            serde_json::from_str::<File>(json)
                .map(|file| file.day.cut(now_ms))
                .unwrap_or_default(),
        ),
    }
}

pub fn day_to_json(day: &Day) -> String {
    serde_json::json!({
        "version": VERSION,
        "entries": day.entries,
        "seen_ms": day.seen_ms,
        "done": day.done,
    })
    .to_string()
}

impl Day {
    /// Oldest first, each once (its last telling), within the last
    /// [`KEPT_MS`], each text cut; a time ahead of now is taken as now.
    pub fn cut(mut self, now_ms: u64) -> Day {
        for entry in &mut self.entries {
            entry.at_ms = entry.at_ms.min(now_ms);
            entry.came_ms = entry.came_ms.min(now_ms);
            clip(&mut entry.say);
            clip(&mut entry.place);
        }
        self.entries.retain(|entry| {
            let fits = |text: &Option<String>| text.as_ref().is_none_or(|t| t.len() <= MAX_KEY);
            now_ms - entry.at_ms <= KEPT_MS
                && entry.key.len() <= MAX_KEY
                && fits(&entry.agent)
                && fits(&entry.session)
                && fits(&entry.url)
        });
        self.entries.sort_by_key(|entry| entry.at_ms);
        newest_once(&mut self.entries, MAX_ENTRIES, |entry| &entry.key);
        self.done.retain(|key| key.len() <= MAX_KEY);
        newest_once(&mut self.done, MAX_DONE, |key| key);
        self.seen_ms = self.seen_ms.min(now_ms);
        self
    }
}

fn clip(text: &mut String) {
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
    }
}

/// Each key once, its last place; the last `max`.
fn newest_once<T>(list: &mut Vec<T>, max: usize, key: impl Fn(&T) -> &String) {
    let mut seen = std::collections::HashSet::new();
    list.reverse();
    list.retain(|item| seen.len() < max && seen.insert(key(item).clone()));
    list.reverse();
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn entry(key: &str, at_ms: u64) -> Entry {
        Entry {
            key: key.into(),
            at_ms,
            came_ms: at_ms,
            area: Area::Prs,
            tone: Tone::Blue,
            say: "bruno approved your PR #268".into(),
            place: "app #268".into(),
            agent: None,
            session: None,
            url: Some("https://github.com/acme/app/pull/268".into()),
        }
    }

    fn day(entries: Vec<Entry>) -> Day {
        Day {
            entries,
            ..Day::default()
        }
    }

    #[test]
    fn a_day_written_reads_back_the_same() {
        let kept = Day {
            entries: vec![entry("a", NOW - 5), entry("b", NOW - 1)],
            seen_ms: NOW - 3,
            done: vec!["github:review:x".into()],
        };
        assert_eq!(day_from_json(&day_to_json(&kept), NOW), Some(kept));
    }

    #[test]
    fn only_the_last_two_days_stay_each_thing_once() {
        let cut = day(vec![
            entry("twice", NOW - 10),
            entry("old", NOW - KEPT_MS - 1),
            entry("twice", NOW - 5),
            entry("ahead", NOW + 60_000),
        ])
        .cut(NOW);
        let kept: Vec<_> = cut
            .entries
            .iter()
            .map(|e| (e.key.as_str(), e.at_ms))
            .collect();
        assert_eq!(kept, [("twice", NOW - 5), ("ahead", NOW)]);
    }

    #[test]
    fn past_the_caps_the_newest_stay_and_long_texts_are_cut() {
        let mut long = entry("long", NOW);
        long.say = "é".repeat(MAX_TEXT + 50);
        let mut entries: Vec<_> = (0..MAX_ENTRIES as u64)
            .map(|i| entry(&format!("k{i}"), NOW - 1_000 + i))
            .collect();
        entries.push(long);
        entries.push(entry(&"k".repeat(MAX_KEY + 1), NOW));
        let mut full = day(entries);
        full.done = (0..MAX_DONE + 3).map(|i| format!("d{i}")).collect();
        let cut = full.cut(NOW);
        assert_eq!(cut.entries.len(), MAX_ENTRIES);
        assert_eq!(cut.entries[0].key, "k1");
        let last = cut.entries.last().unwrap();
        assert_eq!(
            (last.key.as_str(), last.say.chars().count()),
            ("long", MAX_TEXT)
        );
        assert_eq!(cut.done.len(), MAX_DONE);
        assert_eq!(cut.done[0], "d3");
        assert!((day_to_json(&cut).len() as u64) < MAX_BYTES);
    }

    #[test]
    fn a_broken_file_is_an_empty_day_and_another_version_is_left_alone() {
        for broken in [
            "",
            "{",
            "[]",
            r#"{"entries":[]}"#,
            r#"{"version":1,"entries":7}"#,
        ] {
            assert_eq!(day_from_json(broken, NOW), Some(Day::default()), "{broken}");
        }
        assert_eq!(day_from_json(r#"{"version":2,"days":[]}"#, NOW), None);
        assert_eq!(
            day_from_json(r#"{"version":1,"seen_ms":4}"#, NOW).map(|d| d.seen_ms),
            Some(4)
        );
    }
}
