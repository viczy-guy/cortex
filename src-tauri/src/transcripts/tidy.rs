//! Hiding a conversation from Ferlo's list, and moving one to the Trash
//! (#262, decision 48). Hiding writes Ferlo's own file only. The Trash is
//! the one place Ferlo moves an agent's files, and only so: a conversation
//! found by its id among those read, stopped, after you confirmed it in the
//! island, moved to the system's Trash (where it can be put back from),
//! never deleted.

use super::{every, files};
use cortex_core::transcripts::tidy::{
    conversation_key, hidden_changed, hidden_from_json, hidden_to_json, may_trash, Trashed,
    MAX_HIDDEN, MAX_TRASHED,
};
use cortex_core::transcripts::Agent;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Manager};

/// Ferlo's own list of the hidden ones, in its data folder.
const HIDDEN_FILE: &str = "hidden-conversations.json";
/// Past this the file is not read: [`MAX_HIDDEN`] keys take about 50 KB.
const MAX_HIDDEN_BYTES: u64 = 256 * 1024;

/// One change to the hidden file at a time: each reads it, then writes it.
static WRITING: Mutex<()> = Mutex::new(());

/// A conversation, as the island names it.
#[derive(Deserialize)]
pub struct Named {
    agent: Agent,
    id: String,
}

#[derive(Serialize)]
pub struct TrashedOne {
    agent: Agent,
    id: String,
    result: Trashed,
}

/// The hidden ones' keys ([`conversation_key`]); none when they cannot be read.
pub(super) fn hidden() -> HashSet<String> {
    hidden_path()
        .and_then(|path| read_hidden(&path))
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// Hidden from Ferlo's list, or shown in it again: their files stay as they are.
#[tauri::command]
pub async fn conversations_hide(items: Vec<Named>, hidden: bool) -> Result<(), String> {
    let keys: Vec<String> = items
        .iter()
        .take(MAX_HIDDEN)
        .filter_map(|named| conversation_key(named.agent, &named.id))
        .collect();
    tauri::async_runtime::spawn_blocking(move || hide_in(&hidden_path()?, &keys, hidden))
        .await
        .map_err(|e| e.to_string())?
}

fn hidden_path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(HIDDEN_FILE))
}

/// None when there is no file yet, or it holds no list (not text). One that
/// cannot be read now, too big to be Ferlo's, or another version's is an
/// error: written over, its list would be lost.
fn read_hidden(path: &Path) -> Result<Vec<String>, String> {
    match crate::files::read_bounded_bytes(path, MAX_HIDDEN_BYTES) {
        Ok(Some(bytes)) => std::str::from_utf8(&bytes)
            .map_or(Some(Vec::new()), hidden_from_json)
            .ok_or_else(|| "another version".to_owned()),
        Ok(None) if std::fs::symlink_metadata(path).is_err() => Ok(Vec::new()),
        Ok(None) => Err("too big".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

fn hide_in(path: &Path, keys: &[String], hide: bool) -> Result<(), String> {
    let _one = WRITING.lock().expect("hidden poisoned");
    let hidden = hidden_changed(&read_hidden(path)?, keys, hide);
    crate::files::write_private(path, hidden_to_json(&hidden).as_bytes()).map_err(|e| e.to_string())
}

/// To the system's Trash, each only when stopped: not at work in Ferlo, nor
/// written to in the last minute. Claude Code's `<id>` folder beside it (its
/// helpers' conversations, the outputs it kept aside) goes with it.
#[tauri::command]
pub async fn conversations_trash(
    app: AppHandle,
    items: Vec<Named>,
) -> Result<Vec<TrashedOne>, String> {
    if items.len() > MAX_TRASHED {
        return Err("too-many".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        items
            .into_iter()
            .map(|Named { agent, id }| {
                // The list's lock only while it is looked up: the Trash can be slow.
                let mut held = every(&files(&app), agent, &id);
                let result = if held.len() > 1 {
                    // Copied elsewhere with its id: which one you meant is not known.
                    Trashed::Failed
                } else {
                    // Asked for each: one may have gone on while the one before moved.
                    let live = app
                        .state::<crate::state::AppState>()
                        .snapshot()
                        .sessions
                        .iter()
                        .any(|session| session.key.session_id == id);
                    let file = held.pop().map(|(file, _)| file);
                    trashed(file, agent, live, crate::state::now_ms(), move_to_trash)
                };
                TrashedOne { agent, id, result }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// What became of conversation `file`: moved only when it is still a file
/// there, stopped, and gone from there once `trash` answered.
fn trashed(
    file: Option<PathBuf>,
    agent: Agent,
    live: bool,
    now_ms: u64,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Trashed {
    let Some(file) = file else {
        return Trashed::Gone;
    };
    let modified = match std::fs::symlink_metadata(&file) {
        // Only a file: a link or a folder put in its place stays.
        Ok(meta) if meta.is_file() && file.is_absolute() => meta.modified().ok(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Trashed::Gone,
        _ => return Trashed::Failed,
    };
    // Claude Code's helpers, in `<id>/subagents/`: a long one writes only its own file.
    let helpers = file.with_extension("");
    let mut newest = modified;
    if agent == Agent::Claude {
        match std::fs::read_dir(helpers.join("subagents")) {
            Ok(entries) => {
                for entry in entries {
                    let at = entry.ok().and_then(|e| e.metadata().ok()?.modified().ok());
                    newest = newest.zip(at).map(|(a, b)| a.max(b));
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
            Err(_) => newest = None,
        }
    }
    // Not known (its own, or a helper's that cannot be looked at): taken as just now, so it stays.
    let modified_ms = newest
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(now_ms, |since| since.as_millis() as u64);
    if !may_trash(live, modified_ms, now_ms) {
        return Trashed::Running;
    }
    // Its `<id>` folder first: once the conversation goes, nothing of it is left behind unsaid.
    let gone = |path: &Path| {
        trash(path).is_ok()
            && std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
    };
    if agent == Agent::Claude
        && std::fs::symlink_metadata(&helpers).is_ok_and(|m| m.is_dir())
        && !gone(&helpers)
    {
        return Trashed::Failed;
    }
    if !gone(&file) {
        return Trashed::Failed;
    }
    Trashed::Moved
}

/// Finder's Trash, with "Put Back".
#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use tauri_nspanel::objc2::rc::autoreleasepool;
    use tauri_nspanel::objc2_foundation::{NSFileManager, NSString, NSURL};
    let path = path.to_str().ok_or("not UTF-8")?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|e| e.localizedDescription().to_string())
    })
}

/// The Recycle Bin. One too big for it is deleted for good only if you say
/// so in the system's own question.
#[cfg(windows)]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    // SHFILEOPSTRUCTW, as shellapi.h lays it out (packed on 32-bit Windows).
    #[cfg_attr(target_arch = "x86", repr(C, packed(1)))]
    #[cfg_attr(not(target_arch = "x86"), repr(C))]
    struct FileOp {
        hwnd: *mut c_void,
        func: u32,
        from: *const u16,
        to: *const u16,
        flags: u16,
        aborted: i32,
        mappings: *mut c_void,
        title: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(op: *mut FileOp) -> i32;
    }
    const FO_DELETE: u32 = 3;
    // Silent, no confirmation, to the Recycle Bin (ALLOWUNDO), no error
    // dialog, but asking before deleting for good (WANTNUKEWARNING).
    const FLAGS: u16 = 0x0004 | 0x0010 | 0x0040 | 0x0400 | 0x4000;
    // A list of paths, each ended by a NUL and the list by another.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = FileOp {
        hwnd: std::ptr::null_mut(),
        func: FO_DELETE,
        from: from.as_ptr(),
        to: std::ptr::null(),
        flags: FLAGS,
        aborted: 0,
        mappings: std::ptr::null_mut(),
        title: std::ptr::null(),
    };
    // SAFETY: a documented Win32 call; `op` is laid out as it expects and
    // `from`, a double-NUL-ended list, outlives the call.
    let code = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.aborted;
    if code != 0 || aborted != 0 {
        return Err(format!("SHFileOperationW: {code}"));
    }
    Ok(())
}

/// The desktop's Trash, through GLib's `gio`, which never deletes.
#[cfg(all(unix, not(target_os = "macos")))]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::process::Stdio;
    // An absolute path (checked before): never taken for an option.
    let status = std::process::Command::new("gio")
        .arg("trash")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("gio trash: {status}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_core::transcripts::tidy::QUIET_MS;
    use std::time::SystemTime;

    const ID: &str = "4ef046cc-ad8a-42ff-9978-3822d04228f4";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ferlo-tidy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A Trash of the test's own: a folder things are moved into.
    fn bin(at: &Path) -> impl Fn(&Path) -> Result<(), String> + '_ {
        move |path: &Path| {
            std::fs::rename(path, at.join(path.file_name().unwrap())).map_err(|e| e.to_string())
        }
    }

    #[test]
    fn a_stopped_conversation_goes_to_the_trash_with_its_helpers_folder() {
        let home = scratch("moved");
        let (project, trash) = (home.join("-w-loja"), home.join("Trash"));
        std::fs::create_dir_all(project.join(ID).join("subagents")).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        let file = project.join(format!("{ID}.jsonl"));
        std::fs::write(&file, "{}\n").unwrap();
        std::fs::write(project.join(ID).join("subagents/agent-a1.jsonl"), "").unwrap();
        let later = crate::state::now_ms() + 2 * QUIET_MS;

        let result = trashed(Some(file.clone()), Agent::Claude, false, later, bin(&trash));
        assert_eq!(result, Trashed::Moved);
        assert!(!file.exists() && !project.join(ID).exists());
        assert!(trash.join(format!("{ID}.jsonl")).is_file());
        assert!(trash.join(ID).join("subagents/agent-a1.jsonl").is_file());

        // The Codex's has no such folder: one named so beside it stays.
        let rollout = project.join(format!("rollout-{ID}.jsonl"));
        std::fs::write(&rollout, "{}\n").unwrap();
        std::fs::create_dir_all(project.join(format!("rollout-{ID}"))).unwrap();
        let result = trashed(Some(rollout), Agent::Codex, false, later, bin(&trash));
        assert_eq!(result, Trashed::Moved);
        assert!(project.join(format!("rollout-{ID}")).is_dir());

        // Its folder refused: the conversation stays, said so.
        let file = project.join(format!("{ID}.jsonl"));
        std::fs::write(&file, "{}\n").unwrap();
        std::fs::create_dir_all(project.join(ID).join("subagents")).unwrap();
        let files_only = |path: &Path| -> Result<(), String> {
            if path.is_dir() {
                return Err("refused".into());
            }
            std::fs::remove_file(path).map_err(|e| e.to_string())
        };
        let result = trashed(Some(file.clone()), Agent::Claude, false, later, files_only);
        assert_eq!(result, Trashed::Failed);
        assert!(file.is_file());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn one_whose_helper_writes_now_stays() {
        let home = scratch("helper");
        let file = home.join(format!("{ID}.jsonl"));
        std::fs::write(&file, "{}\n").unwrap();
        let long_ago = SystemTime::now() - std::time::Duration::from_millis(10 * QUIET_MS);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        std::fs::create_dir_all(home.join(ID).join("subagents")).unwrap();
        std::fs::write(home.join(ID).join("subagents/agent-a1.jsonl"), "{}\n").unwrap();
        let never = |_: &Path| -> Result<(), String> { panic!("moved") };
        let now = crate::state::now_ms();
        assert_eq!(
            trashed(Some(file.clone()), Agent::Claude, false, now, never),
            Trashed::Running
        );
        // Its helpers that cannot be looked at may be at work too.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let lock = |mode| {
                let subagents = home.join(ID).join("subagents");
                std::fs::set_permissions(subagents, std::fs::Permissions::from_mode(mode)).unwrap()
            };
            std::fs::File::options()
                .write(true)
                .open(home.join(ID).join("subagents/agent-a1.jsonl"))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
            lock(0o000);
            let locked = std::fs::read_dir(home.join(ID).join("subagents")).is_err();
            let refused = |_: &Path| -> Result<(), String> { Err("no Trash here".into()) };
            let result = trashed(Some(file.clone()), Agent::Claude, false, now, refused);
            lock(0o755);
            // Run with every right (root), nothing is locked out: it gets as far as the Trash.
            let kept = if locked {
                Trashed::Running
            } else {
                Trashed::Failed
            };
            assert_eq!(result, kept);
        }
        // The Codex has no such helpers: its own file alone says.
        let said_yes = |_: &Path| -> Result<(), String> { Ok(()) };
        assert_eq!(
            trashed(Some(file), Agent::Codex, false, now, said_yes),
            Trashed::Failed,
            "past the check (still there)"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn one_at_work_gone_or_not_moved_stays_and_says_why() {
        let home = scratch("kept");
        let trash = home.join("Trash");
        std::fs::create_dir_all(&trash).unwrap();
        let file = home.join(format!("{ID}.jsonl"));
        std::fs::write(&file, "{}\n").unwrap();
        let now = crate::state::now_ms();
        let later = now + 2 * QUIET_MS;
        let never = |_: &Path| -> Result<(), String> { panic!("moved") };

        assert_eq!(
            trashed(Some(file.clone()), Agent::Claude, true, later, never),
            Trashed::Running,
            "at work in Ferlo"
        );
        assert_eq!(
            trashed(Some(file.clone()), Agent::Claude, false, now, never),
            Trashed::Running,
            "written to just now"
        );
        assert_eq!(
            trashed(None, Agent::Claude, false, later, never),
            Trashed::Gone,
            "not among those read"
        );
        assert_eq!(
            trashed(
                Some(home.join("x.jsonl")),
                Agent::Claude,
                false,
                later,
                never
            ),
            Trashed::Gone,
            "deleted since"
        );
        assert_eq!(
            trashed(Some(home.clone()), Agent::Claude, false, later, never),
            Trashed::Failed,
            "a folder in its place"
        );
        let refused = |_: &Path| -> Result<(), String> { Err("no Trash here".into()) };
        assert_eq!(
            trashed(Some(file.clone()), Agent::Claude, false, later, refused),
            Trashed::Failed
        );
        let said_yes = |_: &Path| -> Result<(), String> { Ok(()) };
        assert_eq!(
            trashed(Some(file.clone()), Agent::Claude, false, later, said_yes),
            Trashed::Failed,
            "still there"
        );
        assert!(file.is_file());

        #[cfg(unix)]
        {
            let link = home.join(format!("5{}.jsonl", &ID[1..]));
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert_eq!(
                trashed(Some(link), Agent::Claude, false, later, never),
                Trashed::Failed,
                "a link in its place"
            );
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_hidden_ones_are_written_in_ferlos_own_file() {
        let home = scratch("hidden");
        let path = home.join(HIDDEN_FILE);
        assert!(read_hidden(&path).unwrap().is_empty());
        let keys = ["claude a1", "codex b2"].map(str::to_owned);
        hide_in(&path, &keys, true).unwrap();
        assert_eq!(read_hidden(&path).unwrap(), keys);
        hide_in(&path, &keys[..1], false).unwrap();
        assert_eq!(read_hidden(&path).unwrap(), ["codex b2"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Not text: no list in it to lose.
        std::fs::write(&path, [0xff, 0xfe, b'{']).unwrap();
        hide_in(&path, &keys[..1], true).unwrap();
        assert_eq!(read_hidden(&path).unwrap(), ["claude a1"]);
        // Too big to be Ferlo's, or another version's: never written over.
        for kept in [
            " ".repeat(MAX_HIDDEN_BYTES as usize + 1),
            r#"{"version":2,"hidden":["claude a1"]}"#.to_owned(),
        ] {
            std::fs::write(&path, &kept).unwrap();
            assert!(hide_in(&path, &keys, true).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), kept);
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
