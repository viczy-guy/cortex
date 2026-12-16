//! Tasks on disk (#307): `Tarefas.md` in Ferlo's data folder, only on this
//! computer. Each change reads it, changes it and writes it back, so one made
//! by hand is kept. What a task is, and what a click does, is
//! `cortex_core::tasks`'s; what time it is here, the island says.

use cortex_core::tasks::{clock::At, Change, Tasks, View, MAX_BYTES};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "Tarefas.md";
/// How long before a meeting to tell, until Settings says another.
pub const MEETING_LEAD: u16 = 10;

/// One change at a time.
static CHANGING: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn tasks_view(now: At) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(read(&path()?)?.view(now, None)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn tasks_change(change: Change, now: At) -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let meeting = crate::prefs::load().task_lead.unwrap_or(MEETING_LEAD);
        apply(&path()?, change, now, meeting, crate::state::now_ms())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "See the file": the folder it is in; on macOS, with it selected.
#[tauri::command]
pub async fn tasks_show_file() -> Result<(), String> {
    let path = path()?;
    if cfg!(target_os = "macos") && path.is_file() {
        return crate::transcripts::reveal(&path.to_string_lossy());
    }
    let folder = path.parent().ok_or("no data folder")?;
    crate::github::open_in_browser(&folder.to_string_lossy())
}

fn path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(FILE))
}

/// None yet is an empty list; one too big or not readable now is an error, so it is not written over.
fn read(path: &Path) -> Result<Tasks, String> {
    match crate::files::read_bounded(path, MAX_BYTES) {
        Ok(Some(text)) => Ok(Tasks::from_text(&text)),
        Ok(None) if std::fs::symlink_metadata(path).is_err() => Ok(Tasks::default()),
        Ok(None) => Err("The tasks file is too big.".into()),
        Err(e) => Err(format!("cannot read {FILE}: {e}")),
    }
}

fn apply(path: &Path, change: Change, now: At, meeting: u16, seed: u64) -> Result<View, String> {
    let _one = CHANGING.lock().expect("tasks poisoned");
    let mut tasks = read(path)?;
    let added = tasks.change(change, now, meeting, seed)?;
    let text = tasks.to_text();
    if text.len() as u64 > MAX_BYTES {
        return Err("The tasks file is too big.".into());
    }
    crate::files::write_private(path, text.as_bytes())
        .map_err(|e| format!("cannot write {FILE}: {e}"))?;
    Ok(tasks.view(now, added))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_kept_in_the_file_and_one_written_by_hand_stays() {
        let dir = std::env::temp_dir().join(format!("ferlo-tasks-{}", std::process::id()));
        let file = dir.join(FILE);
        let now: At = "2026-12-16T15:00".parse().unwrap();
        let add = |text: &str, seed| {
            let text = text.to_owned();
            apply(&file, Change::Add { text }, now, 30, seed).unwrap()
        };
        assert!(read(&file).unwrap().view(now, None).tasks.is_empty());
        let view = add("reunião às 18h", 1);
        assert_eq!(view.tasks[0].task.lead, 30);
        let mut text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("- [ ] Reunião ⏰ 18:00 📅 2026-12-16"),
            "{text}"
        );
        text.push_str("- [ ] Escrita à mão\n");
        std::fs::write(&file, text).unwrap();
        assert_eq!(add("outra", 2).tasks.len(), 3);

        // Not text: left as it is.
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        let change = Change::Add { text: "x".into() };
        assert!(apply(&file, change, now, 10, 3).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0xfe, 0x00]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
