//! What takes your disk and your memory (#310): what is listed, what comes
//! marked, what is in use and stays. The app reads the disk and the running
//! programs; nothing here does. Nothing is cleaned but what you marked and
//! confirmed, and it goes to the system's Trash; what is gone for good (the
//! Trash itself, Docker's images) is asked twice.

pub mod memory;
pub mod places;
pub mod programs;
pub mod warn;

use serde::{Deserialize, Serialize};

const DAY_MS: u64 = 86_400_000;
/// Written to this recently, a folder is in use: it stays.
pub const BUSY_MS: u64 = 10 * 60_000;
/// A project without a change for this long is idle: its `node_modules` show.
const IDLE_MS: u64 = 60 * DAY_MS;
/// A `target/` not built in this long comes marked.
const UNBUILT_MS: u64 = 7 * DAY_MS;
/// An app's cache smaller than this is not worth a line.
pub const MIN_APP_CACHE: u64 = 50_000_000;
/// A download kept for longer is old.
pub const OLD_DOWNLOAD_MS: u64 = 90 * DAY_MS;
/// Folders in one go, at most.
pub const MAX_CLEANED: usize = 2_000;

/// What a folder is: each comes back by itself when it is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Xcode's `DerivedData`.
    Xcode,
    /// A Rust project's `target/`.
    Rust,
    /// An idle project's `node_modules`.
    Node,
    /// What Homebrew, npm and bun downloaded.
    Downloaded,
    /// An app's folder in `~/Library/Caches`.
    Apps,
}

/// A folder that could go to the Trash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub kind: Kind,
    /// Whole, the one it is asked by.
    pub path: String,
    pub name: String,
    /// Where it is, from your home.
    pub place: String,
    pub bytes: u64,
    /// Its last use.
    pub used_ms: Option<u64>,
    /// In use now: it cannot be marked.
    pub busy: bool,
    /// Comes marked.
    pub marked: bool,
}

/// Whether it is in use at `now_ms`; a last use not known is taken as now.
pub fn busy(used_ms: Option<u64>, now_ms: u64) -> bool {
    used_ms.is_none_or(|at| now_ms.saturating_sub(at) < BUSY_MS)
}

/// Whether a folder of `kind` is listed: `node_modules` only of an idle
/// project, an app's cache only when it takes space.
pub fn listed(kind: Kind, bytes: u64, used_ms: Option<u64>, now_ms: u64) -> bool {
    match kind {
        Kind::Node => used_ms.is_some_and(|at| now_ms.saturating_sub(at) >= IDLE_MS),
        Kind::Apps => bytes >= MIN_APP_CACHE,
        _ => bytes > 0,
    }
}

/// Whether it comes marked: never what is in use, nor an app's cache (not
/// every app keeps there only what it can do again).
pub fn marked(kind: Kind, used_ms: Option<u64>, now_ms: u64) -> bool {
    let idle = used_ms.map_or(0, |at| now_ms.saturating_sub(at));
    match kind {
        Kind::Xcode | Kind::Downloaded => !busy(used_ms, now_ms),
        Kind::Rust => idle >= UNBUILT_MS,
        Kind::Node => idle >= IDLE_MS,
        Kind::Apps => false,
    }
}

/// A folder of `~/Library/Caches` never listed: the system's own, one shown
/// apart, and those where an app keeps what it cannot do again (JetBrains
/// and Android Studio, the local history of your files).
pub fn keeps_cache(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with('.')
        || name.starts_with("com.apple.")
        || [
            "homebrew",
            "jetbrains",
            "google",
            "cloudkit",
            "familycircle",
            "geoservices",
            "passkit",
        ]
        .contains(&name.as_str())
}

/// A folder of your home where no project is looked for: the system's, and on
/// a Mac those that would ask you for a permission.
pub fn skipped_at_home(name: &str, mac: bool) -> bool {
    const ALWAYS: [&str; 8] = [
        "Library",
        "AppData",
        "Applications",
        "Pictures",
        "Movies",
        "Music",
        "Public",
        "Videos",
    ];
    ALWAYS.contains(&name) || mac && ["Desktop", "Documents", "Downloads"].contains(&name)
}

/// The bytes Docker's unused images take, from its
/// `docker system df --format '{{json .}}'`; none when there are none.
pub fn docker_unused(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let row: serde_json::Value = serde_json::from_str(line).ok()?;
        if row["Type"] != "Images" {
            return None;
        }
        // "6.2GB (50%)"
        let size = row["Reclaimable"].as_str()?.split_whitespace().next()?;
        let at = size.find(|c: char| c.is_ascii_alphabetic())?;
        let unit = match &size[at..] {
            "B" => 1.0,
            "kB" | "KB" => 1e3,
            "MB" => 1e6,
            "GB" => 1e9,
            "TB" => 1e12,
            _ => return None,
        };
        let bytes = size[..at].parse::<f64>().ok()? * unit;
        (bytes >= 1.0).then_some(bytes as u64)
    })
}

/// Whether Docker runs on this computer, from where its context points:
/// another machine's images are not this disk's.
pub fn docker_here(host: &str) -> bool {
    let host = host.trim();
    host.starts_with("unix://") || host.starts_with("npipe://")
}

/// The disk your home is on: whole, and free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Disk {
    pub total: u64,
    pub free: u64,
}

/// From `df -Pk <home>`: counted from its percentage, as a name may have spaces.
pub fn disk(text: &str) -> Option<Disk> {
    let columns: Vec<&str> = text.lines().nth(1)?.split_whitespace().collect();
    let at = columns
        .iter()
        .position(|c| c.ends_with('%'))
        .filter(|at| *at >= 3)?;
    let kb = |i: usize| columns[i].parse::<u64>().ok()?.checked_mul(1024);
    Some(Disk {
        total: kb(at - 3)?,
        free: kb(at - 1)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;
    const ALL: [Kind; 5] = [
        Kind::Xcode,
        Kind::Rust,
        Kind::Node,
        Kind::Downloaded,
        Kind::Apps,
    ];
    fn ago(ms: u64) -> Option<u64> {
        Some(NOW - ms)
    }

    #[test]
    fn what_is_in_use_or_of_unknown_use_never_comes_marked() {
        for kind in ALL {
            for used in [None, Some(NOW), Some(NOW + DAY_MS), ago(BUSY_MS - 1)] {
                assert!(busy(used, NOW));
                assert!(!marked(kind, used, NOW), "{kind:?} {used:?}");
            }
        }
        assert!(!busy(ago(BUSY_MS), NOW));
        assert!(marked(Kind::Xcode, ago(BUSY_MS), NOW));
    }

    #[test]
    fn a_project_you_still_use_keeps_its_builds_unmarked() {
        assert!(!marked(Kind::Rust, ago(6 * DAY_MS), NOW));
        assert!(marked(Kind::Rust, ago(7 * DAY_MS), NOW));
        assert!(listed(Kind::Rust, 1, ago(0), NOW), "shown all the same");
        assert!(!listed(Kind::Node, 1, ago(59 * DAY_MS), NOW));
        assert!(listed(Kind::Node, 1, ago(60 * DAY_MS), NOW));
        assert!(!listed(Kind::Node, 1, None, NOW), "not known: not idle");
    }

    #[test]
    fn an_app_s_cache_is_shown_only_when_it_takes_space_and_never_marked() {
        assert!(!listed(Kind::Apps, MIN_APP_CACHE - 1, ago(DAY_MS), NOW));
        assert!(listed(Kind::Apps, MIN_APP_CACHE, ago(DAY_MS), NOW));
        assert!(!marked(Kind::Apps, ago(400 * DAY_MS), NOW));
        for name in [
            "com.apple.Safari",
            "JetBrains",
            "Google",
            "Homebrew",
            ".x",
            "CloudKit",
        ] {
            assert!(keeps_cache(name), "{name}");
        }
        assert!(!keeps_cache("com.example.notes"));
    }

    #[test]
    fn no_folder_that_asks_for_a_permission_is_looked_into_on_a_mac() {
        for name in ["Library", "Documents", "Desktop", "Downloads", "Pictures"] {
            assert!(skipped_at_home(name, true), "{name}");
        }
        assert!(!skipped_at_home("Documents", false));
        assert!(!skipped_at_home("code", true));
    }

    #[test]
    fn docker_says_what_its_unused_images_take() {
        let text = concat!(
            r#"{"Active":"2","Reclaimable":"6.2GB (50%)","Size":"12.4GB","TotalCount":"9","Type":"Images"}"#,
            "\n",
            r#"{"Active":"0","Reclaimable":"99GB (100%)","Size":"99GB","TotalCount":"1","Type":"Local Volumes"}"#,
        );
        assert_eq!(docker_unused(text), Some(6_200_000_000));
        assert_eq!(
            docker_unused(r#"{"Type":"Images","Reclaimable":"0B (0%)"}"#),
            None
        );
        assert_eq!(docker_unused("Cannot connect to the Docker daemon"), None);
    }

    #[test]
    fn another_machine_s_docker_is_left_alone() {
        assert!(docker_here("unix:///var/run/docker.sock\n"));
        for host in ["ssh://me@server", "tcp://10.0.0.1:2376", "", "unix"] {
            assert!(!docker_here(host), "{host}");
        }
    }

    #[test]
    fn the_disk_is_read_whatever_its_name() {
        let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                    /dev/disk3s5 482797652 232182968 211341276 53% /System/Volumes/My Data\n";
        let disk = disk(text).unwrap();
        assert_eq!(disk.total, 482_797_652 * 1024);
        assert_eq!(disk.free, 211_341_276 * 1024);
        assert_eq!(super::disk("df: no such file"), None);
    }
}
