//! The folders you chose for Cleanup in Settings (#311), in a file of their
//! own in Ferlo's data folder. One is added only through the system's own
//! picker; taking one out of "never" is asked by the system (`question.rs`).

use super::{disk, CleanupState};
use crate::question::{self, Question};
use cortex_core::cleanup::places::{List, Places, Refused, MAX_BYTES};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const FILE: &str = "cleanup.json";
/// And the way out: nothing in Ferlo writes over it.
const NOT_OURS: &str = "it was changed outside Ferlo. Delete it from Ferlo's data folder and choose your folders again; until then no folder is listed.";

/// One change at a time.
static CHANGING: Mutex<()> = Mutex::new(());

/// Both lists as they are read: from your home.
#[derive(Serialize)]
pub struct View {
    look: Vec<String>,
    never: Vec<String>,
}

fn file() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(FILE))
}

/// None chosen yet is your whole home; a file that cannot be read is an error,
/// never "nothing forbidden".
fn read_at(path: &Path) -> Result<Places, String> {
    match crate::files::read_bounded(path, MAX_BYTES) {
        Ok(Some(text)) => {
            Places::from_json(&text).ok_or_else(|| format!("cannot read {FILE}: {NOT_OURS}"))
        }
        Ok(None) if std::fs::symlink_metadata(path).is_err() => Ok(Places::default()),
        Ok(None) => Err(format!("cannot read {FILE}: {NOT_OURS}")),
        Err(e) => Err(format!("cannot read {FILE}: {e}")),
    }
}

fn read() -> Result<Places, String> {
    read_at(&file()?)
}

/// What Cleanup may look into and take, by the names the folders have now.
pub fn guard(home: &Path) -> Result<Places, String> {
    Ok(read()?.as_now(|one| disk::real(home, &home.join(one))))
}

/// The same, and no folder is added or taken out until `with` is done: what
/// you say never to enter is not moved, or listed again, right after.
pub fn holding<T>(home: &Path, with: impl FnOnce(Result<Places, String>) -> T) -> T {
    let _one = CHANGING.lock().expect("cleanup folders poisoned");
    with(guard(home))
}

fn change_at(
    path: &Path,
    with: impl FnOnce(&mut Places) -> Result<(), String>,
) -> Result<Places, String> {
    let _one = CHANGING.lock().expect("cleanup folders poisoned");
    let mut places = read_at(path)?;
    let before = places.clone();
    with(&mut places)?;
    if places != before {
        crate::files::write_private(path, places.to_json().as_bytes())
            .map_err(|e| format!("cannot write {FILE}: {e}"))?;
    }
    Ok(places)
}

fn view(home: &Path, places: &Places) -> View {
    let shown = |list| {
        let folders = places.list(list).iter();
        folders.map(|f| disk::place(home, &home.join(f))).collect()
    };
    View {
        look: shown(List::Look),
        never: shown(List::Never),
    }
}

/// What is listed now follows at once; the rest is measured the next time Cleanup opens.
fn changed(app: &AppHandle, home: &Path) {
    {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        inner.places += 1;
        inner.measured_at = None;
    }
    let places = guard(home);
    super::change(app, |view| {
        let allowed = |path: &str| {
            let places = places.as_ref();
            places.is_ok_and(|places| disk::takes(home, places, Path::new(path)))
        };
        view.folders.retain(|folder| allowed(&folder.path));
        view.downloads = None;
    });
}

#[tauri::command]
pub async fn cleanup_folders() -> Result<View, String> {
    tauri::async_runtime::spawn_blocking(|| Ok(view(&crate::hooks::home()?, &read()?)))
        .await
        .map_err(|e| e.to_string())?
}

/// The folder you pick in the system's own window; none when you closed it.
#[tauri::command]
pub async fn cleanup_folder_pick(app: AppHandle, list: List) -> Result<Option<View>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let home = crate::hooks::home()?;
        let picker = app.dialog().file().set_directory(&home);
        let Some(picked) = picker.blocking_pick_folder() else {
            return Ok(None);
        };
        let picked = picked.into_path().map_err(|e| e.to_string())?;
        let folder = disk::real(&home, &picked).ok_or_else(|| said(Refused::Outside))?;
        if list == List::Look && disk::in_vault(&home, &home.join(&folder)) {
            return Err("Ferlo never looks into an Obsidian vault.".into());
        }
        let places = change_at(&file()?, |places| places.add(list, &folder).map_err(said))?;
        changed(&app, &home);
        Ok(Some(view(&home, &places)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Out of its list, by how it is read. Out of "never", the system asks first: none when you said no.
#[tauri::command]
pub async fn cleanup_folder_drop(
    app: AppHandle,
    list: List,
    folder: String,
) -> Result<Option<View>, String> {
    let home = crate::hooks::home()?;
    let places = read()?;
    let mut known = places.list(list).iter();
    let Some(inside) = known.find(|one| disk::place(&home, &home.join(one)) == folder) else {
        return Ok(Some(view(&home, &places)));
    };
    if list == List::Never && !question::ask(&app, Question::Look(&folder)).await {
        return Ok(None);
    }
    let inside = inside.clone();
    // It waits for a folder on its way to the Trash.
    tauri::async_runtime::spawn_blocking(move || {
        let places = change_at(&file()?, |places| {
            places.drop(list, &inside);
            Ok(())
        })?;
        changed(&app, &home);
        Ok(Some(view(&home, &places)))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn said(refused: Refused) -> String {
    match refused {
        Refused::Outside => "Pick a folder inside your home.",
        Refused::System => "Pick a folder of your projects: Cleanup never looks into the system's or the apps' own.",
        Refused::TooMany => "Too many folders.",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folders_are_kept_and_a_file_that_is_not_theirs_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("ferlo-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE);
        assert_eq!(read_at(&path), Ok(Places::default()));
        let add = |folder: &str| change_at(&path, |p| p.add(List::Never, folder).map_err(said));
        let kept = add("code/secret").unwrap();
        assert_eq!(read_at(&path), Ok(kept));
        std::fs::write(&path, "[1]").unwrap();
        assert!(read_at(&path).is_err() && add("code").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[1]");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_your_home_is_not_in_it() {
        let dir = std::env::temp_dir().join(format!("ferlo-under-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        std::fs::create_dir_all(home.join("code")).unwrap();
        std::fs::create_dir_all(dir.join("out")).unwrap();
        std::os::unix::fs::symlink(dir.join("out"), home.join("link")).unwrap();
        assert_eq!(
            disk::real(&home, &home.join("code")).as_deref(),
            Some("code")
        );
        assert_eq!(disk::real(&home, &home.join("link")), None);
        assert_eq!(disk::real(&home, &home).as_deref(), Some(""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
