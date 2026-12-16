//! Ferlo stopping by itself (#305): `crash.json` in its data folder, written
//! as it goes, told at the next launch, gone once seen. What it holds is
//! `cortex_core::crash`'s.

use cortex_core::crash::{Crash, MAX_BYTES};
use std::path::{Path, PathBuf};

const CRASH_FILE: &str = "crash.json";

fn path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(CRASH_FILE))
}

/// Before anything else runs. A panic ends the released app (`panic =
/// "abort"`); what stops it from outside (a kill, WebKit, the system) leaves
/// nothing here.
pub fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let (Ok(path), Some(at)) = (path(), info.location()) else {
            return;
        };
        let version = env!("CARGO_PKG_VERSION");
        let crash = Crash::new(crate::state::now_ms(), version, at.file(), at.line());
        let _ = crate::files::write_private(&path, crash.to_json().as_bytes());
    }));
}

fn read(path: &Path) -> Option<Crash> {
    let text = crate::files::read_bounded(path, MAX_BYTES).ok().flatten()?;
    Crash::from_json(&text)
}

/// The last time it stopped by itself, until it is seen.
#[tauri::command]
pub fn crash_last() -> Option<Crash> {
    read(&path().ok()?)
}

/// Seen: marked done on Home, or written in a suggestion for you to send.
#[tauri::command]
pub fn crash_seen() {
    if let Ok(path) = path() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_last_run_left_is_read_and_a_broken_file_is_nothing() {
        let dir = std::env::temp_dir().join(format!("ferlo-crash-{}", std::process::id()));
        let file = dir.join(CRASH_FILE);
        assert_eq!(read(&file), None);
        let crash = Crash::new(7, "0.13.0", "src-tauri/src/state.rs", 3);
        crate::files::write_private(&file, crash.to_json().as_bytes()).unwrap();
        assert_eq!(read(&file), Some(crash));
        std::fs::write(&file, "half a").unwrap();
        assert_eq!(read(&file), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
