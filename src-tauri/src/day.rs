//! Home's day on disk (#305): `day.json` in Ferlo's data folder, read as the
//! island starts and written by it alone, only on this computer. What it
//! holds, and how much of it, is `cortex_core::day`'s.

use cortex_core::day::{day_from_json, day_to_json, Day, MAX_BYTES};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DAY_FILE: &str = "day.json";

/// One write at a time.
static WRITING: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn day_load() -> Result<Day, String> {
    tauri::async_runtime::spawn_blocking(|| read(&path()?, crate::state::now_ms()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn day_save(day: Day) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || write(&path()?, day, crate::state::now_ms()))
        .await
        .map_err(|e| e.to_string())?
}

fn path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(DAY_FILE))
}

/// Empty when there is none yet, or it holds no day. One another version
/// wrote, too big or not readable now is an error: it is not written over.
fn read(path: &Path, now_ms: u64) -> Result<Day, String> {
    match crate::files::read_bounded_bytes(path, MAX_BYTES) {
        Ok(Some(bytes)) => day_from_json(&String::from_utf8_lossy(&bytes), now_ms)
            .ok_or_else(|| "another version".to_owned()),
        Ok(None) if std::fs::symlink_metadata(path).is_err() => Ok(Day::default()),
        Ok(None) => Err("too big".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

fn write(path: &Path, day: Day, now_ms: u64) -> Result<(), String> {
    let _one = WRITING.lock().expect("day poisoned");
    read(path, now_ms)?;
    crate::files::write_private(path, day_to_json(&day.cut(now_ms)).as_bytes())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_kept_and_another_versions_file_is_left_as_it_is() {
        let dir = std::env::temp_dir().join(format!("ferlo-day-{}", std::process::id()));
        let file = dir.join(DAY_FILE);
        assert_eq!(read(&file, 9), Ok(Day::default()));
        let day = Day {
            seen_ms: 7,
            ..Day::default()
        };
        write(&file, day.clone(), 9).unwrap();
        assert_eq!(read(&file, 9), Ok(day.clone()));

        std::fs::write(&file, r#"{"version":2}"#).unwrap();
        assert!(read(&file, 9).is_err());
        assert!(write(&file, day, 9).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), br#"{"version":2}"#);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
