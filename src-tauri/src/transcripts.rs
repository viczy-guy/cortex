//! Every conversation Claude Code and the Codex keep on this computer
//! (#262), for the Agents tab's "All": read from their own files when the
//! list is shown, and then only what was added to each since; one's history
//! only when you open it. Nothing read leaves the computer, and nothing here
//! writes to them: one you delete is moved to the system's Trash ([`tidy`]),
//! and only so. A conversation is found by its id among the files read here,
//! never by a path the island gives.

pub mod tidy;

use cortex_core::transcripts::history::{resume_args, resume_command, History, HistoryScan};
use cortex_core::transcripts::tidy::conversation_key;
use cortex_core::transcripts::{codex_titles, newest_first, Agent, ClaudeScan, CodexScan, Listed};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

/// A line longer than this is skipped: the longest seen, a pasted picture,
/// had 3 MB.
const MAX_LINE: usize = 8 << 20;
/// The files read, at most, per agent: the newest.
const MAX_FILES: usize = 2_000;
/// The Codex's names, read from the end of their index, at most.
const MAX_INDEX: u64 = 4 << 20;
/// The bytes kept from just before where a file was read up to: a file
/// written anew no longer has them there, and is read from its start.
const MARK: u64 = 64;

#[derive(Default)]
pub struct TranscriptsState {
    files: Mutex<Files>,
}

/// What each file said, up to where it was read.
#[derive(Default)]
struct Files {
    claude: HashMap<PathBuf, Known<ClaudeScan>>,
    codex: HashMap<PathBuf, Known<CodexScan>>,
}

struct Known<S> {
    len: u64,
    modified: Option<SystemTime>,
    /// Where its last whole line ended: the next reading starts there.
    read: u64,
    /// Its [`MARK`] bytes before `read`.
    mark: Vec<u8>,
    /// Claude Code's: its helpers' own conversations.
    helpers: u32,
    scan: S,
}

/// A conversation's file, as found.
struct Found {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    /// Claude Code's: its helpers' own conversations.
    helpers: u32,
}

/// A conversation in the list, and whether you hid it.
#[derive(Serialize)]
pub struct Row {
    #[serde(flatten)]
    listed: Listed,
    hidden: bool,
}

/// The conversations, the newest first.
#[tauri::command]
pub async fn conversations_all(app: AppHandle) -> Result<Vec<Row>, String> {
    // A first reading takes a second or so: on a thread of its own.
    tauri::async_runtime::spawn_blocking(move || {
        let own = app.state::<crate::requests::RequestsState>().own_sessions();
        let hidden = tidy::hidden();
        let listed = all(
            &mut files(&app),
            claude_home().as_deref(),
            crate::extensions::codex_home().as_deref(),
            &own,
        );
        listed
            .into_iter()
            .map(|listed| Row {
                hidden: conversation_key(listed.agent, &listed.id)
                    .is_some_and(|key| hidden.contains(&key)),
                listed,
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

fn all(
    files: &mut Files,
    claude: Option<&Path>,
    codex: Option<&Path>,
    own: &HashSet<String>,
) -> Vec<Listed> {
    let mut locked = Vec::new();
    let found = claude
        .map(|home| claude_files(&home.join("projects"), &mut locked))
        .unwrap_or_default();
    files.claude = refreshed(&mut files.claude, found, &locked, ClaudeScan::feed);
    let mut locked = Vec::new();
    let found = codex
        .map(|home| codex_files(&home.join("sessions"), &mut locked))
        .unwrap_or_default();
    files.codex = refreshed(&mut files.codex, found, &locked, CodexScan::feed);
    let titles = codex
        .and_then(|home| tail(&home.join("session_index.jsonl"), MAX_INDEX))
        .map(|index| codex_titles(&index))
        .unwrap_or_default();
    let listed: Vec<Listed> = files
        .claude
        .iter()
        .filter_map(|(path, known)| {
            let id = path.file_stem()?.to_str()?;
            known.scan.listed(id, known.helpers)
        })
        .chain(files.codex.values().filter_map(|known| {
            let title = known.scan.id().and_then(|id| titles.get(id));
            known.scan.listed(title.map(String::as_str))
        }))
        .collect();
    newest_first(listed, own)
}

/// The conversation is no longer among the files read (or its file went).
pub const GONE: &str = "gone";
/// Its folder is no longer there.
pub const NO_FOLDER: &str = "no-folder";
const FAILED: &str = "failed";

/// One conversation's history, its folder, and what continues it in a
/// terminal (`None` for an id that could pass for an option).
#[derive(Serialize)]
pub struct HistoryView {
    #[serde(flatten)]
    history: History,
    folder: String,
    command: Option<String>,
}

/// Its last `messages` messages, read from its file only now.
#[tauri::command]
pub async fn conversation_history(
    app: AppHandle,
    agent: Agent,
    id: String,
    messages: u32,
) -> Result<HistoryView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (path, folder) = found(&files(&app), agent, &id).ok_or(GONE)?;
        let file = File::open(&path).map_err(|e| match e.kind() {
            ErrorKind::NotFound => GONE.to_owned(),
            _ => FAILED.to_owned(),
        })?;
        let mut scan = HistoryScan::new(messages);
        let feed = match agent {
            Agent::Claude => HistoryScan::feed_claude,
            Agent::Codex => HistoryScan::feed_codex,
        };
        read_on(file, 0, MAX_LINE, |line| feed(&mut scan, line)).map_err(|_| FAILED)?;
        Ok(HistoryView {
            command: resume_command(agent, &folder, &id, cfg!(windows)),
            history: scan.history(),
            folder,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Open the folder": the system's file manager shows where it ran.
#[tauri::command]
pub async fn conversation_folder(app: AppHandle, agent: Agent, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, folder) = found(&files(&app), agent, &id).ok_or(GONE)?;
        // As the system resolves it (Windows' plain `C:\…`), and a folder still.
        let folder = crate::requests::folder_of(&folder).map_err(|_| NO_FOLDER)?;
        if reveals(Path::new(&folder)) {
            return reveal(&folder);
        }
        crate::github::open_in_browser(&folder)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What continues conversation `id` in the island's terminal: the agent's
/// arguments and the folder it ran in, as its file says (an existing one).
pub(crate) struct Resume {
    pub args: [String; 2],
    pub folder: PathBuf,
}

pub(crate) fn resume(app: &AppHandle, agent: Agent, id: &str) -> Result<Resume, String> {
    // Looked at on disk after the list is let go: a folder can be slow to answer.
    let found = found(&files(app), agent, id);
    resumed(found, agent, id)
}

fn resumed(found: Option<(PathBuf, String)>, agent: Agent, id: &str) -> Result<Resume, String> {
    let args = resume_args(agent, id).ok_or(GONE)?.map(str::to_owned);
    let (file, folder) = found.ok_or(GONE)?;
    // Deleted since the list was read: its agent would not find it either.
    if !file.is_file() {
        return Err(GONE.into());
    }
    // As it ran there: the agent finds its conversation by that folder.
    let folder = PathBuf::from(folder);
    if !(folder.is_absolute() && folder.is_dir()) {
        return Err(NO_FOLDER.into());
    }
    Ok(Resume { args, folder })
}

fn files(app: &AppHandle) -> std::sync::MutexGuard<'_, Files> {
    app.state::<TranscriptsState>()
        .inner()
        .files
        .lock()
        .expect("transcripts poisoned")
}

/// A conversation's file among those read, and its folder.
fn found(files: &Files, agent: Agent, id: &str) -> Option<(PathBuf, String)> {
    every(files, agent, id).into_iter().next()
}

/// Each file read that holds conversation `id`, and its folder: more than
/// one when it was copied elsewhere.
fn every(files: &Files, agent: Agent, id: &str) -> Vec<(PathBuf, String)> {
    match agent {
        Agent::Claude => files
            .claude
            .iter()
            .filter(|(path, _)| path.file_stem().is_some_and(|stem| stem == id))
            .filter_map(|(path, known)| {
                Some((path.clone(), known.scan.listed(id, known.helpers)?.folder))
            })
            .collect(),
        Agent::Codex => files
            .codex
            .iter()
            .filter(|(_, known)| known.scan.id() == Some(id))
            .filter_map(|(path, known)| Some((path.clone(), known.scan.listed(None)?.folder)))
            .collect(),
    }
}

/// A folder shown in the folder it is in, not opened: on macOS one with an
/// extension may be a package (an app, an installer, a settings pane), and
/// one holding `Contents/Info.plist` an app named without one, that opening
/// would start.
fn reveals(folder: &Path) -> bool {
    cfg!(target_os = "macos")
        && (folder.extension().is_some() || folder.join("Contents/Info.plist").exists())
}

/// Finder shows it selected in the folder it is in (`open -R`).
pub(crate) fn reveal(folder: &str) -> Result<(), String> {
    let mut child = std::process::Command::new("open")
        .args(["-R", folder])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// `CLAUDE_CONFIG_DIR`, else `~/.claude`.
fn claude_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(home));
    }
    // Dev aid, as for the Codex's: the real agents' home while Ferlo runs from a throwaway one.
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        return Some(PathBuf::from(home).join(".claude"));
    }
    crate::hooks::home().ok().map(|home| home.join(".claude"))
}

/// Claude Code's: `projects/<folder>/<id>.jsonl`, its helpers' in
/// `<id>/subagents/`. Only files and folders: a link is not followed. A
/// folder that cannot be read for now goes in `locked`.
fn claude_files(projects: &Path, locked: &mut Vec<PathBuf>) -> Vec<Found> {
    let mut found = Vec::new();
    let projects = entries(projects, locked);
    for project in projects
        .iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
    {
        for entry in entries(&project.path(), locked) {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file())
                || path.extension().is_none_or(|x| x != "jsonl")
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let helpers = path.file_stem().map_or(0, |id| {
                let dir = project.path().join(id).join("subagents");
                let count = entries(&dir, &mut Vec::new())
                    .iter()
                    .filter(|e| {
                        let name = e.file_name();
                        let name = name.to_string_lossy();
                        name.starts_with("agent-")
                            && name.ends_with(".jsonl")
                            && e.file_type().is_ok_and(|t| t.is_file())
                    })
                    .count();
                u32::try_from(count).unwrap_or(u32::MAX)
            });
            found.push(Found {
                path,
                len: meta.len(),
                modified: meta.modified().ok(),
                helpers,
            });
        }
    }
    newest(found)
}

/// The Codex's: `sessions/<year>/<month>/<day>/rollout-….jsonl`.
fn codex_files(sessions: &Path, locked: &mut Vec<PathBuf>) -> Vec<Found> {
    let dirs = |at: &Path, locked: &mut Vec<PathBuf>| -> Vec<PathBuf> {
        entries(at, locked)
            .into_iter()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect()
    };
    let mut found = Vec::new();
    for year in dirs(sessions, locked) {
        for month in dirs(&year, locked) {
            for day in dirs(&month, locked) {
                for entry in entries(&day, locked) {
                    let path = entry.path();
                    if !entry.file_type().is_ok_and(|t| t.is_file())
                        || path.extension().is_none_or(|x| x != "jsonl")
                    {
                        continue;
                    }
                    let Ok(meta) = entry.metadata() else { continue };
                    found.push(Found {
                        path,
                        len: meta.len(),
                        modified: meta.modified().ok(),
                        helpers: 0,
                    });
                }
            }
        }
    }
    newest(found)
}

/// A folder's entries; one that cannot be read for now (not one gone) goes
/// in `locked`.
fn entries(dir: &Path, locked: &mut Vec<PathBuf>) -> Vec<std::fs::DirEntry> {
    match std::fs::read_dir(dir) {
        Ok(read) => read.flatten().collect(),
        Err(e) => {
            if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
                locked.push(dir.to_owned());
            }
            Vec::new()
        }
    }
}

fn newest(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by_key(|f| std::cmp::Reverse(f.modified));
    found.truncate(MAX_FILES);
    found
}

/// Each file as it stands, read on from where it was left: one that grew,
/// from its last whole line; one written anew, from its start; one
/// unchanged, not at all. A file gone is let go; one that cannot be read
/// now, or that is in a `locked` folder, stays as it was, and is tried
/// again next time.
fn refreshed<S: Default + Clone>(
    known: &mut HashMap<PathBuf, Known<S>>,
    found: Vec<Found>,
    locked: &[PathBuf],
    feed: fn(&mut S, &[u8]),
) -> HashMap<PathBuf, Known<S>> {
    let mut next: HashMap<PathBuf, Known<S>> = found
        .into_iter()
        .filter_map(|f| {
            let old = known.remove(&f.path);
            if old
                .as_ref()
                .is_some_and(|o| o.len == f.len && o.modified == f.modified)
            {
                let helpers = f.helpers;
                return old.map(|o| (f.path, Known { helpers, ..o }));
            }
            let on = old
                .as_ref()
                .filter(|o| f.len >= o.read && mark(&f.path, o.read).as_ref() == Some(&o.mark));
            let (from, mut scan) = on.map_or((0, S::default()), |o| (o.read, o.scan.clone()));
            let read = File::open(&f.path)
                .and_then(|file| read_on(file, from, MAX_LINE, |line| feed(&mut scan, line)));
            match read {
                Ok(read) => {
                    let mark = mark(&f.path, read).unwrap_or_default();
                    Some((
                        f.path,
                        Known {
                            len: f.len,
                            modified: f.modified,
                            read,
                            mark,
                            helpers: f.helpers,
                            scan,
                        },
                    ))
                }
                Err(_) => {
                    let helpers = f.helpers;
                    old.map(|o| (f.path, Known { helpers, ..o }))
                }
            }
        })
        .collect();
    next.extend(
        known
            .drain()
            .filter(|(path, _)| locked.iter().any(|dir| path.starts_with(dir))),
    );
    // Those kept and those found: still the newest [`MAX_FILES`] at most.
    if next.len() > MAX_FILES {
        let mut all: Vec<_> = next.into_iter().collect();
        all.sort_by_key(|(_, known)| std::cmp::Reverse(known.modified));
        all.truncate(MAX_FILES);
        next = all.into_iter().collect();
    }
    next
}

/// The [`MARK`] bytes before `at`.
fn mark(path: &Path, at: u64) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let from = at.saturating_sub(MARK);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = vec![0; usize::try_from(at - from).ok()?];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// Gives `feed` each whole line of `file` from `from` on, and answers where
/// the last whole line ended. A line still being written waits for the next
/// reading; one longer than `max` is skipped.
fn read_on(file: File, from: u64, max: usize, mut feed: impl FnMut(&[u8])) -> std::io::Result<u64> {
    let mut reader = BufReader::with_capacity(1 << 16, file);
    reader.seek(SeekFrom::Start(from))?;
    let (mut ended, mut read) = (from, from);
    let mut line: Vec<u8> = Vec::new();
    let mut long = false;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            // The last line, never ended: whole when it reads as JSON (the Codex can leave one so).
            if !long
                && !line.is_empty()
                && serde_json::from_slice::<serde::de::IgnoredAny>(&line).is_ok()
            {
                feed(&line);
                ended = read;
            }
            return Ok(ended);
        }
        let end = buf.iter().position(|&b| b == b'\n');
        let part = &buf[..end.unwrap_or(buf.len())];
        long |= line.len() + part.len() > max;
        if !long {
            if end.is_some() && line.is_empty() {
                // Whole in the buffer: read in place.
                feed(part);
            } else {
                line.extend_from_slice(part);
                if end.is_some() {
                    feed(&line);
                }
            }
        }
        let used = end.map_or(buf.len(), |at| at + 1);
        reader.consume(used);
        read += used as u64;
        if end.is_some() {
            ended = read;
            line.clear();
            long = false;
        }
    }
}

/// The end of a file, at most `max` bytes, from a line's start: one cut is
/// not read. Only a file (a pipe would never end).
fn tail(path: &Path, max: u64) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= max {
        let mut bytes = Vec::new();
        // It may grow meanwhile: never more than `max`.
        file.take(max).read_to_end(&mut bytes).ok()?;
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    // One byte more: when it is a line's end, the first line read is whole.
    file.seek(SeekFrom::Start(len - max - 1)).ok()?;
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(
        text.split_once('\n')
            .map_or("", |(_, rest)| rest)
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_core::transcripts::Origin;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ferlo-transcripts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn append(path: &Path, text: &str) {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn user(at: &str, text: &str) -> String {
        format!(
            "{}\n",
            serde_json::json!({"type": "user", "timestamp": at, "cwd": "/w/loja", "entrypoint": "cli", "message": {"content": text}})
        )
    }

    const ID: &str = "4ef046cc-ad8a-42ff-9978-3822d04228f4";
    const THREAD: &str = "019a1b2c-3d4e-7f60-8a9b-0c1d2e3f4a5b";

    #[test]
    fn a_conversation_is_found_by_its_id_among_those_read_and_goes_on_only_in_its_folder() {
        let home = scratch("found");
        let claude = home.join(".claude");
        let folder = home.join("loja");
        std::fs::create_dir_all(&folder).unwrap();
        let project = claude.join("projects").join("-loja");
        std::fs::create_dir_all(&project).unwrap();
        let line = |cwd: &Path| {
            format!(
                "{}\n",
                serde_json::json!({"type": "user", "timestamp": "2026-12-05T10:00:00Z", "cwd": cwd, "message": {"content": "Corrige"}})
            )
        };
        let file = project.join(format!("{ID}.jsonl"));
        append(&file, &line(&folder));
        let moved = "5ef046cc-ad8a-42ff-9978-3822d04228f4";
        append(
            &project.join(format!("{moved}.jsonl")),
            &line(&home.join("gone")),
        );
        let mut files = Files::default();
        all(&mut files, Some(&claude), None, &HashSet::new());

        let (path, at) = found(&files, Agent::Claude, ID).unwrap();
        assert_eq!((path, at), (file.clone(), folder.to_string_lossy().into()));
        // Only by an id it read, of that agent: never a path.
        assert!(found(&files, Agent::Codex, ID).is_none());
        assert!(found(&files, Agent::Claude, "../../etc/passwd").is_none());
        let goes_on = |id: &str| resumed(found(&files, Agent::Claude, id), Agent::Claude, id);
        let resume = goes_on(ID).unwrap();
        assert_eq!(resume.args, ["--resume".to_owned(), ID.to_owned()]);
        assert_eq!(resume.folder, folder);
        assert_eq!(goes_on(moved).err().as_deref(), Some(NO_FOLDER));
        assert_eq!(goes_on("4ef0-never-read").err().as_deref(), Some(GONE));
        // Deleted since the list was read.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(goes_on(ID).err().as_deref(), Some(GONE));

        // On macOS a folder that may be a package is shown where it is, never opened.
        assert_eq!(
            reveals(Path::new("/Users/ana/Tools/Screen.saver")),
            cfg!(target_os = "macos")
        );
        assert!(!reveals(&folder));
        let app = home.join("Tool");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        append(&app.join("Contents/Info.plist"), "");
        assert_eq!(reveals(&app), cfg!(target_os = "macos"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_conversation_copied_elsewhere_is_found_twice() {
        let home = scratch("copied");
        let claude = home.join(".claude");
        for project in ["-loja", "-copia"] {
            let dir = claude.join("projects").join(project);
            std::fs::create_dir_all(&dir).unwrap();
            append(
                &dir.join(format!("{ID}.jsonl")),
                &user("2026-12-05T10:00:00Z", "Corrige"),
            );
        }
        let mut files = Files::default();
        all(&mut files, Some(&claude), None, &HashSet::new());
        // Which one a click meant is not known: the Trash refuses it.
        assert_eq!(every(&files, Agent::Claude, ID).len(), 2);
        assert!(every(&files, Agent::Codex, ID).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn each_file_is_read_once_and_then_only_what_was_added() {
        let home = scratch("read");
        let (claude, codex) = (home.join(".claude"), home.join(".codex"));
        let project = claude.join("projects").join("-w-loja");
        std::fs::create_dir_all(project.join(ID).join("subagents")).unwrap();
        let file = project.join(format!("{ID}.jsonl"));
        append(&file, &user("2026-12-05T10:00:00Z", "Corrige o checkout"));
        for helper in ["agent-a1.jsonl", "agent-a2.jsonl", "agent-a2.meta.json"] {
            append(&project.join(ID).join("subagents").join(helper), "");
        }
        let day = codex.join("sessions/2026/12/05");
        std::fs::create_dir_all(&day).unwrap();
        append(
            &day.join(format!("rollout-2026-12-05T09-00-00-{THREAD}.jsonl")),
            &[
                serde_json::json!({"timestamp": "2026-12-05T09:00:00Z", "type": "session_meta", "payload": {"id": THREAD, "timestamp": "2026-12-05T09:00:00Z", "cwd": "/w/api", "originator": "codex_exec", "source": "exec"}}),
                serde_json::json!({"timestamp": "2026-12-05T09:00:01Z", "type": "event_msg", "payload": {"type": "user_message", "message": "Revisa o PR"}}),
            ]
            .map(|line| format!("{line}\n"))
            .concat(),
        );
        append(
            &codex.join("session_index.jsonl"),
            &format!(
                "{}\n",
                serde_json::json!({"id": THREAD, "thread_name": "Revisão"})
            ),
        );
        let own = HashSet::from([THREAD.to_owned()]);
        let mut files = Files::default();

        let listed = all(&mut files, Some(&claude), Some(&codex), &own);
        let ids: Vec<(&str, &str, u32, u32, Origin)> = listed
            .iter()
            .map(|l| {
                (
                    l.id.as_str(),
                    l.title.as_str(),
                    l.messages,
                    l.helpers,
                    l.origin,
                )
            })
            .collect();
        assert_eq!(
            ids,
            [
                (ID, "Corrige o checkout", 1, 2, Origin::Terminal),
                (THREAD, "Revisão", 1, 0, Origin::Island)
            ]
        );

        // A line still being written is left for the next reading; then only what was added is read.
        append(
            &file,
            "{\"type\": \"user\", \"timestamp\": \"2026-12-05T11:00:00Z\", \"message\": {\"con",
        );
        assert_eq!(
            all(&mut files, Some(&claude), Some(&codex), &own)[0].messages,
            1
        );
        append(&file, "tent\": \"E o carrinho\"}}\n");
        let listed = all(&mut files, Some(&claude), Some(&codex), &own);
        assert_eq!(
            (listed[0].messages, listed[0].updated.as_str()),
            (2, "2026-12-05T11:00:00Z")
        );
        let known = &files.claude[&file];
        assert_eq!(known.read, std::fs::metadata(&file).unwrap().len());

        // Written anew, longer: read from its start, not on from where the old one ended.
        let again = [
            user("2026-12-05T11:30:00Z", "Recomeço"),
            user("2026-12-05T11:31:00Z", "e mais"),
            user("2026-12-05T11:32:00Z", "e mais um"),
        ]
        .concat();
        assert!(again.len() as u64 > files.claude[&file].len);
        std::fs::write(&file, &again).unwrap();
        let listed = all(&mut files, Some(&claude), Some(&codex), &own);
        assert_eq!(
            (listed[0].title.as_str(), listed[0].messages),
            ("Recomeço", 3)
        );

        // Written anew, shorter: read from its start. Gone: let go.
        std::fs::write(&file, user("2026-12-05T12:00:00Z", "Outra")).unwrap();
        let listed = all(&mut files, Some(&claude), Some(&codex), &own);
        assert_eq!((listed[0].title.as_str(), listed[0].messages), ("Outra", 1));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(all(&mut files, Some(&claude), Some(&codex), &own).len(), 1);
        assert!(files.claude.is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_line_too_long_is_skipped_and_the_rest_read() {
        let home = scratch("long");
        let path = home.join("c.jsonl");
        append(
            &path,
            &format!("short\n{}\nafter\nno end yet", "x".repeat(100)),
        );
        let mut lines = Vec::new();
        let ended = read_on(File::open(&path).unwrap(), 0, 50, |line| {
            lines.push(String::from_utf8_lossy(line).into_owned())
        })
        .unwrap();
        assert_eq!(lines, ["short", "after"]);
        assert_eq!(
            ended,
            std::fs::metadata(&path).unwrap().len() - "no end yet".len() as u64
        );
        // Read across the buffer's edge, as one line.
        let path = home.join("d.jsonl");
        append(&path, &format!("{}\n", "y".repeat(200_000)));
        let mut sizes = Vec::new();
        read_on(File::open(&path).unwrap(), 0, MAX_LINE, |line| {
            sizes.push(line.len())
        })
        .unwrap();
        assert_eq!(sizes, [200_000]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_last_line_left_without_its_end_is_read_when_whole() {
        let home = scratch("unended");
        let path = home.join("c.jsonl");
        append(&path, "{\"a\":1}\n{\"b\":2}");
        let mut lines = Vec::new();
        let ended = read_on(File::open(&path).unwrap(), 0, MAX_LINE, |line| {
            lines.push(String::from_utf8_lossy(line).into_owned())
        })
        .unwrap();
        assert_eq!(
            (lines.as_slice(), ended),
            (&["{\"a\":1}".to_owned(), "{\"b\":2}".to_owned()][..], 15)
        );
        // Its end comes later, with another line: only that one is new.
        append(&path, "\n{\"c\":3}\n");
        lines.clear();
        read_on(File::open(&path).unwrap(), ended, MAX_LINE, |line| {
            lines.push(String::from_utf8_lossy(line).into_owned())
        })
        .unwrap();
        assert_eq!(lines, ["", "{\"c\":3}"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_or_folder_that_cannot_be_read_for_now_stays_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let home = scratch("locked");
        let claude = home.join(".claude");
        let project = claude.join("projects").join("-w");
        std::fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{ID}.jsonl"));
        append(&file, &user("2026-12-05T10:00:00Z", "Primeira"));
        let mut files = Files::default();
        let none = HashSet::new();
        assert_eq!(all(&mut files, Some(&claude), None, &none).len(), 1);
        let lock = |path: &Path, mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
        };
        append(&file, &user("2026-12-05T10:01:00Z", "Segunda"));
        lock(&file, 0o000);
        if File::open(&file).is_ok() {
            // Run with every right (root): nothing to lock out.
            lock(&file, 0o644);
            let _ = std::fs::remove_dir_all(&home);
            return;
        }
        let listed = all(&mut files, Some(&claude), None, &none);
        assert_eq!((listed.len(), listed[0].messages), (1, 1));
        lock(&file, 0o644);
        assert_eq!(all(&mut files, Some(&claude), None, &none)[0].messages, 2);
        for dir in [claude.join("projects"), project.clone()] {
            lock(&dir, 0o000);
            assert_eq!(
                all(&mut files, Some(&claude), None, &none).len(),
                1,
                "{dir:?}"
            );
            lock(&dir, 0o755);
        }
        // Not a folder any more: gone.
        std::fs::rename(claude.join("projects"), home.join("moved")).unwrap();
        std::fs::write(claude.join("projects"), "").unwrap();
        assert!(all(&mut files, Some(&claude), None, &none).is_empty());
        std::fs::remove_file(claude.join("projects")).unwrap();
        std::fs::rename(home.join("moved"), claude.join("projects")).unwrap();
        assert_eq!(all(&mut files, Some(&claude), None, &none).len(), 1);
        // Gone for good: let go.
        std::fs::remove_dir_all(claude.join("projects")).unwrap();
        assert!(all(&mut files, Some(&claude), None, &none).is_empty());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_or_folder_is_not_followed() {
        let home = scratch("links");
        let outside = scratch("links-out");
        append(
            &outside.join(format!("{ID}.jsonl")),
            &user("2026-12-05T10:00:00Z", "fora"),
        );
        let projects = home.join("projects");
        std::fs::create_dir_all(projects.join("p")).unwrap();
        std::os::unix::fs::symlink(
            outside.join(format!("{ID}.jsonl")),
            projects.join("p").join(format!("{ID}.jsonl")),
        )
        .unwrap();
        std::os::unix::fs::symlink(&outside, projects.join("linked")).unwrap();
        assert!(claude_files(&projects, &mut Vec::new()).is_empty());
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn the_codex_names_are_read_from_the_end_of_their_index() {
        let home = scratch("tail");
        let path = home.join("session_index.jsonl");
        append(&path, "{\"id\":\"a\",\"thread_name\":\"Primeiro\"}\n{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n");
        assert_eq!(tail(&path, 1024).as_deref(), Some("{\"id\":\"a\",\"thread_name\":\"Primeiro\"}\n{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n"));
        // Cut: its first line, cut, goes; one whole from its start stays.
        for max in [40, 35] {
            assert_eq!(
                tail(&path, max).as_deref(),
                Some("{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n"),
                "{max}"
            );
        }
        // Not a file: not read.
        assert_eq!(tail(&home, 1024), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
