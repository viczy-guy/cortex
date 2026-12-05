//! Every conversation Claude Code and the Codex keep on this computer
//! (#262), for the Agents tab's "All": read from their own files when the
//! list is shown, and then only what was added to each since. Read only:
//! nothing here writes to them, and nothing read leaves the computer.

use cortex_core::transcripts::{codex_titles, ClaudeScan, CodexScan, Listed, Origin};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri::{AppHandle, Manager};

/// A line longer than this is skipped: the longest seen, a pasted picture,
/// had 3 MB.
const MAX_LINE: usize = 8 << 20;
/// The files read, at most, per agent: the newest.
const MAX_FILES: usize = 2_000;
/// The conversations listed, at most: the newest.
const MAX_LISTED: usize = 1_000;
/// The Codex's names, read from the end of their index, at most.
const MAX_INDEX: u64 = 4 << 20;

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

/// The conversations, the newest first.
#[tauri::command(async)]
pub fn conversations_all(app: AppHandle) -> Vec<Listed> {
    let own = app.state::<crate::requests::RequestsState>().own_sessions();
    let state = app.state::<TranscriptsState>();
    let mut files = state.files.lock().expect("transcripts poisoned");
    all(
        &mut files,
        claude_home().as_deref(),
        crate::extensions::codex_home().as_deref(),
        &own,
    )
}

fn all(
    files: &mut Files,
    claude: Option<&Path>,
    codex: Option<&Path>,
    own: &HashSet<String>,
) -> Vec<Listed> {
    let claude_found = claude
        .map(|home| claude_files(&home.join("projects")))
        .unwrap_or_default();
    let helpers: HashMap<PathBuf, u32> = claude_found
        .iter()
        .map(|f| (f.path.clone(), f.helpers))
        .collect();
    files.claude = refreshed(&mut files.claude, claude_found, ClaudeScan::feed);
    let codex_found = codex
        .map(|home| codex_files(&home.join("sessions")))
        .unwrap_or_default();
    files.codex = refreshed(&mut files.codex, codex_found, CodexScan::feed);
    let titles: HashMap<String, String> = codex
        .and_then(|home| tail(&home.join("session_index.jsonl"), MAX_INDEX))
        .map(|index| codex_titles(&index).into_iter().collect())
        .unwrap_or_default();
    let mut out: Vec<Listed> = files
        .claude
        .iter()
        .filter_map(|(path, known)| {
            let id = path.file_stem()?.to_str()?;
            known
                .scan
                .listed(id, helpers.get(path).copied().unwrap_or(0))
        })
        .chain(files.codex.values().filter_map(|known| {
            let title = known.scan.id().and_then(|id| titles.get(id));
            known.scan.listed(title.map(String::as_str))
        }))
        .map(|mut listed| {
            if own.contains(&listed.id) {
                listed.origin = Origin::Island;
            }
            listed
        })
        .collect();
    out.sort_by(|a, b| b.updated.cmp(&a.updated));
    out.truncate(MAX_LISTED);
    out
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
/// `<id>/subagents/`. Only files and folders: a link is not followed.
fn claude_files(projects: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    for project in entries(projects).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
        for entry in entries(&project.path()) {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file())
                || path.extension().is_none_or(|x| x != "jsonl")
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let helpers = path.file_stem().map_or(0, |id| {
                let dir = project.path().join(id).join("subagents");
                let count = entries(&dir)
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
fn codex_files(sessions: &Path) -> Vec<Found> {
    let dirs = |at: &Path| -> Vec<PathBuf> {
        entries(at)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect()
    };
    let mut found = Vec::new();
    for year in dirs(sessions) {
        for month in dirs(&year) {
            for day in dirs(&month) {
                for entry in entries(&day) {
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

fn entries(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten()
}

fn newest(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by_key(|f| std::cmp::Reverse(f.modified));
    found.truncate(MAX_FILES);
    found
}

/// Each file as it stands, read on from where it was left: one that grew,
/// from its last whole line; one that shrank, from its start; one
/// unchanged, not at all. A file gone is let go.
fn refreshed<S: Default>(
    known: &mut HashMap<PathBuf, Known<S>>,
    found: Vec<Found>,
    feed: fn(&mut S, &[u8]),
) -> HashMap<PathBuf, Known<S>> {
    found
        .into_iter()
        .filter_map(|f| {
            let old = known.remove(&f.path);
            let (from, mut scan) = match old {
                Some(old) if old.len == f.len && old.modified == f.modified => {
                    return Some((f.path, old))
                }
                Some(old) if f.len >= old.len => (old.read, old.scan),
                _ => (0, S::default()),
            };
            let file = File::open(&f.path).ok()?;
            let read = read_on(file, from, MAX_LINE, |line| feed(&mut scan, line)).ok()?;
            Some((
                f.path,
                Known {
                    len: f.len,
                    modified: f.modified,
                    read,
                    scan,
                },
            ))
        })
        .collect()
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

/// The end of a file, at most `max` bytes: its first line, cut, is not
/// read as one.
fn tail(path: &Path, max: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(if len > max {
        text.split_once('\n')
            .map_or("", |(_, rest)| rest)
            .to_owned()
    } else {
        text.into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(claude_files(&projects).is_empty());
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn the_codex_names_are_read_from_the_end_of_their_index() {
        let home = scratch("tail");
        let path = home.join("session_index.jsonl");
        append(&path, "{\"id\":\"a\",\"thread_name\":\"Primeiro\"}\n{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n");
        assert_eq!(tail(&path, 1024).as_deref(), Some("{\"id\":\"a\",\"thread_name\":\"Primeiro\"}\n{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n"));
        // Cut: its first line, cut, goes.
        assert_eq!(
            tail(&path, 40).as_deref(),
            Some("{\"id\":\"b\",\"thread_name\":\"Segundo\"}\n")
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
