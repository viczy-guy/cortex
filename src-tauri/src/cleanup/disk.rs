//! The folders that could go to the Trash: where they are looked for, what
//! they take, and moving one. No link is ever followed, and what is moved is
//! looked at again first: it may have changed since it was shown.

use cortex_core::cleanup::places::{List, Places};
use cortex_core::cleanup::{busy, keeps_cache, listed, skipped_at_home, Kind};
use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// How deep under your home a project is looked for.
const MAX_DEPTH: usize = 8;
/// A project with more files than this is not walked to its end: taken as in use.
const MAX_PROJECT_FILES: usize = 20_000;

/// What every `CACHEDIR.TAG` begins with (bford.info/cachedir).
const CACHE_TAG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

const XCODE: &str = "Library/Developer/Xcode/DerivedData";
const APP_CACHES: &str = "Library/Caches";
const DOWNLOADED: [(&str, &str); 5] = [
    ("Homebrew", "Library/Caches/Homebrew"),
    ("Homebrew", ".cache/Homebrew"),
    ("npm", ".npm/_cacache"),
    ("npm", "AppData/Local/npm-cache/_cacache"),
    ("bun", ".bun/install/cache"),
];

/// Every folder that could be listed, where you let it look.
pub fn find(home: &Path, places: &Places) -> Vec<(Kind, PathBuf)> {
    let mut found = vec![(Kind::Xcode, home.join(XCODE))];
    found.extend(DOWNLOADED.map(|(_, at)| (Kind::Downloaded, home.join(at))));
    let look = places.list(List::Look);
    if look.is_empty() {
        projects(home, places, home, 0, &mut found);
    }
    for folder in look {
        let folder = home.join(folder);
        // Become a link since it was picked, it is not the one you picked.
        if !unlinked(home, &folder) || in_vault(home, &folder) {
            continue;
        }
        if let Some(now) = real(home, &folder) {
            projects(home, places, &home.join(now), 1, &mut found);
        }
    }
    let caches = places
        .enters(Path::new(APP_CACHES))
        .then(|| std::fs::read_dir(home.join(APP_CACHES)).ok());
    found.extend(
        caches
            .flatten()
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| (Kind::Apps, entry.path())),
    );
    found.retain(|(kind, path)| takes(home, places, path) && still(home, *kind, path));
    found
}

/// Whether you let it take `path`, in your home.
pub fn takes(home: &Path, places: &Places, path: &Path) -> bool {
    path.strip_prefix(home)
        .is_ok_and(|inside| places.takes(inside))
}

/// `path` as it is under your home, by its real name: a link to elsewhere is elsewhere.
pub fn real(home: &Path, path: &Path) -> Option<String> {
    let path = path.canonicalize().ok()?;
    let inside = path.strip_prefix(home.canonicalize().ok()?).ok()?;
    inside.to_str().map(str::to_owned)
}

/// Whether `folder` is an Obsidian vault, or in one: never looked into.
pub fn in_vault(home: &Path, folder: &Path) -> bool {
    folder
        .ancestors()
        .take_while(|at| *at != home)
        .any(|at| at.join(".obsidian").exists())
}

fn projects(
    home: &Path,
    places: &Places,
    folder: &Path,
    depth: usize,
    found: &mut Vec<(Kind, PathBuf)>,
) {
    if folder
        .strip_prefix(home)
        .is_ok_and(|inside| !places.enters(inside))
    {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let entries: Vec<_> = entries.flatten().collect();
    // An Obsidian vault holds your notes: never looked into.
    if entries.iter().any(|entry| entry.file_name() == ".obsidian") {
        return;
    }
    for entry in entries {
        // A link is not a folder here.
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        match name.as_ref() {
            // One of your home itself is of no project.
            "node_modules" if depth == 0 => {}
            "node_modules" => found.push((Kind::Node, entry.path())),
            "target" if depth > 0 && folder.join("Cargo.toml").is_file() => {
                found.push((Kind::Rust, entry.path()));
            }
            _ if depth == 0 && skipped_at_home(&name, cfg!(target_os = "macos")) => {}
            // Hidden, except where Claude Code keeps a project's worktrees.
            _ if name.starts_with('.') && (depth == 0 || name != ".claude") => {}
            _ if depth < MAX_DEPTH => projects(home, places, &entry.path(), depth + 1, found),
            _ => {}
        }
    }
}

/// Whether `path` is a folder in your home, reached without a link.
fn unlinked(home: &Path, path: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(home) else {
        return false;
    };
    let mut at = home.to_path_buf();
    for part in inside.components() {
        let std::path::Component::Normal(part) = part else {
            return false;
        };
        at.push(part);
        if !std::fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_dir()) {
            return false;
        }
    }
    true
}

/// Whether `path` is, now, a folder of `kind` in your home, reached without a link.
pub fn still(home: &Path, kind: Kind, path: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(home) else {
        return false;
    };
    if !unlinked(home, path) {
        return false;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let file = |at: &Path| std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_file());
    let beside = |name: &str| path.parent() != Some(home) && file(&path.with_file_name(name));
    match kind {
        Kind::Xcode => inside == Path::new(XCODE),
        Kind::Downloaded => DOWNLOADED.iter().any(|(_, at)| inside == Path::new(at)),
        // The tag Cargo itself puts in what it can build again.
        Kind::Rust => {
            let tag = path.join("CACHEDIR.TAG");
            name == "target" && beside("Cargo.toml") && file(&tag) && tagged(&tag)
        }
        Kind::Node => name == "node_modules" && beside("package.json"),
        Kind::Apps => inside.parent() == Some(Path::new(APP_CACHES)) && !keeps_cache(&name),
    }
}

fn tagged(tag: &Path) -> bool {
    use std::io::Read;
    let mut start = [0; CACHE_TAG.len()];
    let read = std::fs::File::open(tag).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start == *CACHE_TAG
}

/// What it is called: what downloaded it, the app's folder, or its project.
pub fn name(home: &Path, kind: Kind, path: &Path) -> String {
    let known = DOWNLOADED.iter().find(|(_, at)| path == home.join(at));
    let folder = match kind {
        Kind::Downloaded => {
            return known
                .map(|(name, _)| (*name).to_owned())
                .unwrap_or_default()
        }
        Kind::Xcode => return "DerivedData".into(),
        Kind::Apps => Some(path),
        Kind::Rust | Kind::Node => path.parent(),
    };
    let name = folder.and_then(Path::file_name).unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// `path` as it is read: from your home.
pub fn place(home: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(home).unwrap_or(path);
    format!("~{}{}", std::path::MAIN_SEPARATOR, inside.display())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    /// The last time something in it was written; none when not all of it could be read.
    pub newest_ms: Option<u64>,
}

/// What a folder takes on the disk, and its last change; a file with many
/// names counts once.
pub fn measure(folder: &Path) -> Measured {
    let mut all = Measured::default();
    let mut counted = HashSet::new();
    let mut open = vec![folder.to_path_buf()];
    if let Ok(meta) = std::fs::symlink_metadata(folder) {
        all.newest_ms = modified_ms(&meta);
    }
    let mut whole = true;
    while let Some(folder) = open.pop() {
        for entry in entries(&folder, &mut whole) {
            // Of the entry itself: a link is not followed.
            let Some(meta) = seen(entry.metadata(), &mut whole) else {
                continue;
            };
            all.newest_ms = all.newest_ms.max(modified_ms(&meta));
            if meta.is_dir() {
                open.push(entry.path());
            } else {
                all.bytes += bytes(&meta, &mut counted);
            }
        }
    }
    all.newest_ms = all.newest_ms.filter(|_| whole);
    all
}

/// What was read; `whole` is false once something there could not be.
fn seen<T>(read: std::io::Result<T>, whole: &mut bool) -> Option<T> {
    // Gone meanwhile: nothing was missed.
    *whole &= !read
        .as_ref()
        .is_err_and(|e| e.kind() != ErrorKind::NotFound);
    read.ok()
}

fn entries(folder: &Path, whole: &mut bool) -> Vec<std::fs::DirEntry> {
    let read = seen(std::fs::read_dir(folder), whole);
    let entries = read.into_iter().flatten();
    entries.filter_map(|entry| seen(entry, whole)).collect()
}

#[cfg(unix)]
fn bytes(meta: &Metadata, counted: &mut HashSet<(u64, u64)>) -> u64 {
    use std::os::unix::fs::MetadataExt;
    if meta.nlink() > 1 && !counted.insert((meta.dev(), meta.ino())) {
        return 0;
    }
    meta.blocks() * 512
}
#[cfg(not(unix))]
fn bytes(meta: &Metadata, _: &mut HashSet<(u64, u64)>) -> u64 {
    meta.len()
}

fn modified_ms(meta: &Metadata) -> Option<u64> {
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(since.as_millis() as u64)
}

/// When a project was last worked on: its own files and what git wrote,
/// never what was installed or built in it, nor what you said never to enter.
/// `known` keeps each repository's.
pub fn worked_on(
    home: &Path,
    places: &Places,
    project: &Path,
    now_ms: u64,
    known: &mut HashMap<PathBuf, Option<u64>>,
) -> Option<u64> {
    // One package of a repository: the whole of it counts.
    let root = project
        .ancestors()
        .take_while(|at| *at != home)
        .find(|at| at.join(".git").exists())
        .unwrap_or(project);
    *known
        .entry(root.to_path_buf())
        .or_insert_with(|| last_change(home, places, root, now_ms))
}

/// Its last use: of a `node_modules`, its project's too.
pub fn used(
    home: &Path,
    places: &Places,
    kind: Kind,
    path: &Path,
    measured: Measured,
    now_ms: u64,
    known: &mut HashMap<PathBuf, Option<u64>>,
) -> Option<u64> {
    match (kind, path.parent()) {
        (Kind::Node, Some(project)) => measured
            .newest_ms
            .and_then(|at| Some(at.max(worked_on(home, places, project, now_ms, known)?))),
        _ => measured.newest_ms,
    }
}

fn last_change(home: &Path, places: &Places, root: &Path, now_ms: u64) -> Option<u64> {
    let mut newest = [".git/HEAD", ".git/index", ".git/logs/HEAD"]
        .iter()
        .filter_map(|at| std::fs::symlink_metadata(root.join(at)).ok())
        .filter_map(|meta| modified_ms(&meta))
        .max();
    let mut files = 0;
    let mut whole = true;
    let mut open = vec![root.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in entries(&folder, &mut whole) {
            let name = entry.file_name();
            if [".git", "node_modules", "target", ".DS_Store"].contains(&&*name.to_string_lossy()) {
                continue;
            }
            files += 1;
            if files > MAX_PROJECT_FILES {
                return Some(now_ms);
            }
            let Some(meta) = seen(entry.metadata(), &mut whole) else {
                continue;
            };
            if meta.is_dir() {
                let path = entry.path();
                let inside = path.strip_prefix(home);
                if inside.is_ok_and(|inside| places.enters(inside)) {
                    open.push(path);
                }
            } else {
                newest = newest.max(modified_ms(&meta));
            }
        }
    }
    if whole {
        newest
    } else {
        Some(now_ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Moved,
    /// Not there any more.
    Gone,
    /// In use now: it stays.
    Busy,
    Failed,
}

/// Move one to the Trash, when it is still what was shown and not in use.
/// `runs` says whether a running program is in it.
pub fn clean(
    home: &Path,
    places: &Places,
    kind: Kind,
    path: &Path,
    now_ms: u64,
    runs: impl Fn(&Path) -> bool,
    trash: impl Fn(&Path) -> Result<(), String>,
) -> Outcome {
    let gone = || std::fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound);
    if gone() {
        return Outcome::Gone;
    }
    if !takes(home, places, path) || !still(home, kind, path) {
        return Outcome::Failed;
    }
    let known = &mut HashMap::new();
    let used = used(home, places, kind, path, measure(path), now_ms, known);
    // A project worked on since it was shown is not idle any more.
    let back = kind == Kind::Node && !listed(kind, 1, used, now_ms);
    if back || busy(used, now_ms) || runs(path) {
        return Outcome::Busy;
    }
    // Asked again: the measuring above may have taken long.
    if !still(home, kind, path) {
        return Outcome::Failed;
    }
    if trash(path).is_ok() && gone() {
        Outcome::Moved
    } else {
        Outcome::Failed
    }
}

/// What has been in `folder` (Downloads) since before `before_ms`: how many,
/// and their size; `allowed` says which may be looked at.
pub fn older(
    folder: &Path,
    before_ms: u64,
    allowed: impl Fn(&Path) -> bool,
) -> std::io::Result<(usize, u64)> {
    let mut all = (0, 0);
    for entry in std::fs::read_dir(folder)?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if entry.file_name().to_string_lossy().starts_with('.') || !allowed(&entry.path()) {
            continue;
        }
        // One unpacked keeps its first date: it counts from when it came.
        let came = meta
            .created()
            .ok()
            .and_then(|at| Some(at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64));
        if modified_ms(&meta)
            .max(came)
            .is_some_and(|at| at < before_ms)
        {
            all.0 += 1;
            all.1 += if meta.is_dir() {
                measure(&entry.path()).bytes
            } else {
                bytes(&meta, &mut HashSet::new())
            };
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests;
