//! Cleaning (#310): what takes your disk and your memory, looked at when you
//! open its section, and what you marked and confirmed moved to the Trash.
//! What may be listed, marked or stopped is cortex-core's (`cleanup.rs`).
//! The island asks for a folder or a program by what it was shown: one that
//! is not in what Ferlo itself found is refused. Only the island calls in
//! here (`capabilities/default.json`).

mod disk;
pub(crate) mod folders;
#[cfg(target_os = "macos")]
mod mac;
pub(crate) mod watch;

use cortex_core::cleanup::memory::Memory;
use cortex_core::cleanup::places::Places;
use cortex_core::cleanup::programs::App;
use cortex_core::cleanup::warn::{Seen, Warnings, Watch};
use cortex_core::cleanup::{self as core, Disk, Folder, MAX_CLEANED, OLD_DOWNLOAD_MS};
use cortex_core::transcripts::Agent;
use disk::Outcome;
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const EVENT: &str = "cortex://cleanup";
/// The folders are measured again after this, or when you ask.
const FRESH: Duration = Duration::from_secs(10 * 60);
/// While measuring, what was found so far is shown this often.
const TELL: Duration = Duration::from_millis(250);
/// Docker answers, or its images are not shown; and removing them.
const DOCKER_WAIT: Duration = Duration::from_secs(15);
const DOCKER_PRUNE: Duration = Duration::from_secs(10 * 60);
/// More than this from a program is not read.
const MAX_OUTPUT: u64 = 16 << 20;
/// The start of a program is known to within this.
const SAME_START_MS: u64 = 5_000;

/// Already cleaning: a code, for the island to word.
const BUSY: &str = "busy";
const UNKNOWN: &str = "unknown";

#[derive(Default)]
pub struct CleanupState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    view: View,
    measured_at: Option<Instant>,
    /// The Docker whose images were measured: only that one is cleaned.
    docker: Option<Docker>,
    cleaning: bool,
    /// How many times you changed the folders it may look in.
    places: u64,
    /// What it tells by itself.
    watch: Watch,
}

#[derive(Clone, PartialEq, Eq)]
struct Docker {
    program: PathBuf,
    /// Asked by its address, whatever its context says later.
    host: String,
}

/// Something an agent left running, as the island shows it.
#[derive(Clone, Serialize)]
struct LeftRunning {
    pid: u32,
    name: String,
    /// The folder it works in.
    folder: Option<String>,
    agent: Agent,
    open: bool,
    since_ms: u64,
    bytes: u64,
}

#[derive(Clone, Serialize)]
struct Downloads {
    count: usize,
    bytes: u64,
}

#[derive(Clone, Default, Serialize)]
pub struct View {
    /// Grows with each change: an older one may arrive later.
    turn: u64,
    /// A Mac: it says its programs, its memory and its Trash.
    mac: bool,
    measuring: bool,
    /// Measured to the end at least once.
    measured: bool,
    disk: Option<Disk>,
    memory: Option<Memory>,
    left: Vec<LeftRunning>,
    apps: Vec<App>,
    folders: Vec<Folder>,
    /// Why no folder is listed: the ones you chose could not be read.
    unread: Option<String>,
    /// What Docker's unused images take.
    docker: Option<u64>,
    /// What the Trash takes, when the system lets Ferlo see it.
    trash: Option<u64>,
    /// The old downloads, once you asked.
    downloads: Option<Downloads>,
    /// What it tells by itself, until it is over or you put it away.
    warnings: Warnings,
}

/// What became of what you confirmed.
#[derive(Default, Serialize)]
pub struct Cleaned {
    count: usize,
    bytes: u64,
    /// Where each one that stayed is: in use, or not moved.
    busy: Vec<String>,
    failed: Vec<String>,
    /// Asked for, and whether it was done.
    docker: Option<bool>,
    trash: Option<bool>,
}

impl CleanupState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("cleanup mutex poisoned")
    }
}

/// Something is on its way to the Trash: a restart would leave it half done.
pub(crate) fn at_work(app: &AppHandle) -> bool {
    app.state::<CleanupState>().lock().cleaning
}

fn change(app: &AppHandle, with: impl FnOnce(&mut View)) {
    let view = {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        with(&mut inner.view);
        inner.view.mac = cfg!(target_os = "macos");
        inner.view.warnings = inner.watch.on().clone();
        inner.view.turn += 1;
        inner.view.clone()
    };
    let _ = app.emit(EVENT, view);
}

#[tauri::command]
pub fn cleanup_view(app: AppHandle) -> View {
    View {
        mac: cfg!(target_os = "macos"),
        ..app.state::<CleanupState>().lock().view.clone()
    }
}

/// Look again: the programs each time, the folders when they were not
/// measured lately, or when you ask (`again`).
#[tauri::command]
pub fn cleanup_look(app: AppHandle, again: bool) {
    let folders = {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        if inner.view.measuring {
            return;
        }
        inner.view.measuring = true;
        again || inner.measured_at.is_none_or(|at| at.elapsed() >= FRESH)
    };
    std::thread::spawn(move || {
        // However it ends, it can be looked at again.
        let _done = Measuring(app.clone());
        look_at_programs(&app);
        if folders {
            look_at_folders(&app);
        }
    });
}

struct Measuring(AppHandle);
impl Drop for Measuring {
    fn drop(&mut self) {
        change(&self.0, |view| view.measuring = false);
    }
}

/// One look at a time: one that began before would write over what came after.
fn one_look() -> MutexGuard<'static, ()> {
    static LOOK: Mutex<()> = Mutex::new(());
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(target_os = "macos")]
fn look_at_programs(app: &AppHandle) {
    use cortex_core::cleanup::programs::{apps, left};
    let _one = one_look();
    let (programs, bytes, memory) = (mac::programs(), mac::memory_by_program(), mac::memory_now());
    let me = std::process::id();
    let found = left(&programs, me);
    watch::note(
        app,
        Seen {
            pressure: memory.map(|memory| memory.pressure),
            free: None,
            // None when the Mac did not say: they may all be there.
            left: (!programs.is_empty()).then_some(&found),
        },
    );
    let folders = mac::folders(&found.iter().map(|one| one.pid).collect::<Vec<_>>());
    let now = crate::state::now_ms();
    let left = found
        .into_iter()
        .map(|one| LeftRunning {
            pid: one.pid,
            folder: folders.get(&one.pid).cloned(),
            agent: one.agent,
            open: one.open,
            since_ms: now.saturating_sub(one.age_secs * 1_000),
            bytes: one.all.iter().filter_map(|pid| bytes.get(pid)).sum(),
            name: one.name,
        })
        .collect();
    let apps = mac::opened(apps(&programs, &bytes, me));
    change(app, |view| {
        view.left = left;
        view.apps = apps;
        view.memory = memory;
    });
}
#[cfg(not(target_os = "macos"))]
fn look_at_programs(_: &AppHandle) {}

/// The memory everything that runs from the app at `bundle` takes.
#[cfg(target_os = "macos")]
pub(crate) fn memory_of(bundle: &str) -> u64 {
    let inside = format!("{}/", bundle.trim_end_matches('/'));
    let bytes = mac::memory_by_program();
    let programs = mac::programs();
    let its = programs.iter().filter(|p| p.path.starts_with(&inside));
    its.filter_map(|p| bytes.get(&p.pid)).sum()
}

fn look_at_folders(app: &AppHandle) {
    let Ok(home) = crate::hooks::home() else {
        return;
    };
    look_at_disk(app, &home);
    let (first, asked) = {
        let state = app.state::<CleanupState>();
        let inner = state.lock();
        (!inner.view.measured, inner.places)
    };
    // Not readable: what you said never to enter is not known, so nothing is listed.
    let (places, unread) = match folders::guard(&home) {
        Ok(places) => (places, None),
        Err(why) => (Default::default(), Some(why)),
    };
    let found = match unread {
        None => disk::find(&home, &places),
        Some(_) => Vec::new(),
    };
    let mut folders = Vec::new();
    let mut projects = HashMap::new();
    let mut told = Instant::now();
    for (kind, path) in found {
        let now = crate::state::now_ms();
        // An idle project first: the others' `node_modules` need no measuring.
        if let (core::Kind::Node, Some(project)) = (kind, path.parent()) {
            let used = disk::worked_on(&home, &places, project, now, &mut projects);
            if !core::listed(kind, 1, used, now) {
                continue;
            }
        }
        let measured = disk::measure(&path);
        let used = disk::used(&home, &places, kind, &path, measured, now, &mut projects);
        // A path that is not text could not be asked for.
        let Some(text) = path
            .to_str()
            .filter(|_| core::listed(kind, measured.bytes, used, now))
        else {
            continue;
        };
        folders.push(Folder {
            kind,
            path: text.to_owned(),
            name: disk::name(&home, kind, &path),
            place: disk::place(&home, &path),
            bytes: measured.bytes,
            used_ms: used,
            busy: core::busy(used, now),
            marked: core::marked(kind, used, now),
        });
        if first && told.elapsed() >= TELL {
            told = Instant::now();
            folders::holding(&home, |places| {
                folders.retain(|folder| allowed(&home, &places, folder));
                change(app, |view| view.folders.clone_from(&folders));
            });
        }
    }
    folders.sort_by_key(|folder| std::cmp::Reverse(folder.bytes));
    let docker = docker();
    let images = docker.as_ref().and_then(docker_unused);
    // What was cleaned while measuring, or is not to be looked into any more.
    folders::holding(&home, |places| {
        folders.retain(|one| Path::new(&one.path).exists() && allowed(&home, &places, one));
        change(app, |view| {
            view.folders = folders;
            view.unread = unread;
            view.docker = images;
            view.measured = true;
        });
    });
    let state = app.state::<CleanupState>();
    let mut inner = state.lock();
    inner.docker = docker;
    // Your folders changed meanwhile: measured again the next time it opens.
    inner.measured_at = (inner.places == asked).then(Instant::now);
}

/// Whether you let it take `folder`: not when that could not be read.
fn allowed(home: &Path, places: &Result<Places, String>, folder: &Folder) -> bool {
    let places = places.as_ref();
    places.is_ok_and(|places| disk::takes(home, places, Path::new(&folder.path)))
}

/// What the disk your home is on has free.
fn disk_now(home: &Path) -> Option<Disk> {
    let text = home.to_str().filter(|_| cfg!(unix))?;
    let (ok, text) = output(Path::new("/bin/df"), &["-Pk", text], DOCKER_WAIT)?;
    let disk = core::disk(&text).filter(|_| ok)?;
    #[cfg(target_os = "macos")]
    let disk = Disk {
        free: mac::free(home)
            .filter(|free| (disk.free..=disk.total).contains(free))
            .unwrap_or(disk.free),
        ..disk
    };
    Some(disk)
}

/// What the disk has free, and the Trash holds.
fn look_at_disk(app: &AppHandle, home: &Path) {
    {
        let _one = one_look();
        let disk = disk_now(home);
        watch::note(
            app,
            Seen {
                free: disk.map(|disk| disk.free),
                ..Seen::default()
            },
        );
        change(app, |view| view.disk = disk.or(view.disk));
    }
    #[cfg(target_os = "macos")]
    let trash = mac::trash_bytes(home);
    #[cfg(not(target_os = "macos"))]
    let trash = None;
    change(app, |view| view.trash = trash);
}

/// Move what you marked to the Trash, each looked at again first. `docker`
/// and `trash` are gone for good: the island asked you twice. The Trash is
/// emptied before anything goes to it, so that what goes now can be put back.
#[tauri::command]
pub async fn cleanup_clean(
    app: AppHandle,
    paths: Vec<String>,
    docker: bool,
    trash: bool,
) -> Result<Cleaned, String> {
    if paths.len() > MAX_CLEANED {
        return Err(UNKNOWN.into());
    }
    let chosen: Vec<Folder> = {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        if inner.cleaning {
            return Err(BUSY.into());
        }
        let known = |path: &String| {
            let mut folders = inner.view.folders.iter();
            folders.find(|folder| folder.path == *path).cloned()
        };
        let chosen = paths.iter().map(known).collect::<Option<_>>();
        let chosen = chosen.ok_or_else(|| UNKNOWN.to_owned())?;
        inner.cleaning = true;
        chosen
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _done = Cleaning(app.clone());
        let home = crate::hooks::home()?;
        // As you chose them by now: none of what you said never to enter goes.
        let places = Ok(folders::guard(&home)?);
        if !chosen.iter().all(|one| allowed(&home, &places, one)) {
            return Err(UNKNOWN.to_owned());
        }
        Ok(clean_now(&app, &home, chosen, docker, trash))
    })
    .await
    .map_err(|e| e.to_string())?
}

struct Cleaning(AppHandle);
impl Drop for Cleaning {
    fn drop(&mut self) {
        self.0.state::<CleanupState>().lock().cleaning = false;
    }
}

fn clean_now(
    app: &AppHandle,
    home: &Path,
    chosen: Vec<Folder>,
    docker_too: bool,
    trash_too: bool,
) -> Cleaned {
    let mut cleaned = Cleaned::default();
    if trash_too {
        #[cfg(target_os = "macos")]
        let emptied = mac::empty_trash();
        #[cfg(not(target_os = "macos"))]
        let emptied = false;
        cleaned.trash = Some(emptied);
        // It may still be emptying: nothing goes in to be lost with it.
        if !emptied {
            look_at_disk(app, home);
            return cleaned;
        }
    }
    #[cfg(target_os = "macos")]
    let runs = mac::runs_from;
    #[cfg(not(target_os = "macos"))]
    let runs = |_: &Path| false;
    let mut moved = Vec::new();
    for folder in chosen {
        let path = PathBuf::from(&folder.path);
        let now = crate::state::now_ms();
        let trash = crate::transcripts::tidy::move_to_trash;
        // Read for each: the ones before may have taken minutes, and you may
        // have said "never" to this one meanwhile.
        let outcome = folders::holding(home, |places| match places {
            Ok(places) => disk::clean(home, &places, folder.kind, &path, now, runs, trash),
            Err(_) => Outcome::Failed,
        });
        match outcome {
            Outcome::Moved => {
                cleaned.count += 1;
                cleaned.bytes += folder.bytes;
                moved.push(folder.path);
            }
            Outcome::Gone => moved.push(folder.path),
            Outcome::Busy => cleaned.busy.push(folder.place),
            Outcome::Failed => cleaned.failed.push(folder.place),
        }
    }
    if docker_too {
        let docker = app.state::<CleanupState>().lock().docker.clone();
        let done = docker.as_ref().and_then(|docker| {
            let args = ["--host", &docker.host, "image", "prune", "--all", "--force"];
            output(&docker.program, &args, DOCKER_PRUNE)
        });
        cleaned.docker = Some(done.is_some_and(|(ok, _)| ok));
        let left = docker.as_ref().and_then(docker_unused);
        change(app, |view| view.docker = left);
    }
    change(app, |view| {
        view.folders.retain(|folder| !moved.contains(&folder.path));
    });
    look_at_disk(app, home);
    cleaned
}

/// Your Docker, when it runs on this computer.
fn docker() -> Option<Docker> {
    let name = format!("docker{}", std::env::consts::EXE_SUFFIX);
    let path = crate::requests::agent_path();
    let program = std::env::split_paths(&path)
        .map(|folder| folder.join(&name))
        .find(|at| at.is_file())?;
    let args = [
        "context",
        "inspect",
        "--format",
        "{{.Endpoints.docker.Host}}",
    ];
    let (ok, host) = output(&program, &args, DOCKER_WAIT)?;
    let host = host.trim().to_owned();
    (ok && core::docker_here(&host)).then_some(Docker { program, host })
}

fn docker_unused(docker: &Docker) -> Option<u64> {
    let args = [
        "--host",
        &docker.host,
        "system",
        "df",
        "--format",
        "{{json .}}",
    ];
    let (ok, text) = output(&docker.program, &args, DOCKER_WAIT)?;
    core::docker_unused(&text).filter(|_| ok)
}

/// Stop what an agent left running: still the same one, asked to end and
/// never forced. Whether it did.
#[tauri::command]
pub async fn cleanup_stop(app: AppHandle, pid: u32, name: String) -> Result<bool, String> {
    let seen = {
        let state = app.state::<CleanupState>();
        let inner = state.lock();
        let mut left = inner.view.left.iter();
        left.find(|one| one.pid == pid && one.name == name).cloned()
    };
    let seen = seen.ok_or(UNKNOWN)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        {
            let now = crate::state::now_ms();
            let programs = mac::programs();
            if programs.is_empty() {
                return Ok(false);
            }
            let left = cortex_core::cleanup::programs::left(&programs, std::process::id());
            let same = left.into_iter().find(|one| {
                let since = now.saturating_sub(one.age_secs * 1_000);
                one.pid == pid
                    && one.name == seen.name
                    && since.abs_diff(seen.since_ms) <= SAME_START_MS
            });
            // Not there any more: it ended by itself.
            let ended = same.is_none_or(|one| mac::end(&one.all));
            look_at_programs(&app);
            Ok(ended)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (seen.since_ms, SAME_START_MS);
            Err(UNKNOWN.to_owned())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Quit an app as its own menu does. Whether it did: it may be asking you to
/// save. By its name too: the list may have changed since the row was drawn.
#[tauri::command]
pub async fn cleanup_quit(app: AppHandle, pid: u32, name: String) -> Result<bool, String> {
    let seen = {
        let state = app.state::<CleanupState>();
        let inner = state.lock();
        let mut apps = inner.view.apps.iter();
        apps.find(|one| one.pid == pid && one.name == name && one.stays.is_none())
            .cloned()
    };
    let seen = seen.ok_or(UNKNOWN)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        {
            use cortex_core::cleanup::programs::bundle_of;
            let programs = mac::programs();
            let mut now = programs.iter().filter(|p| p.pid == pid);
            let same = now.any(|p| bundle_of(&p.path) == Some(&seen.bundle));
            let quit = !programs.is_empty() && (!same || mac::quit(pid, &seen.bundle));
            look_at_programs(&app);
            Ok(quit)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = seen.bundle;
            Err(UNKNOWN.to_owned())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Show it in the Finder: the Trash, your downloads, or a folder that is listed.
#[tauri::command]
pub async fn cleanup_show(app: AppHandle, what: String) -> Result<(), String> {
    let home = crate::hooks::home()?;
    let open = |path: &Path| crate::github::open_in_browser(&path.to_string_lossy());
    match what.as_str() {
        "trash" if cfg!(target_os = "macos") => open(&home.join(".Trash")),
        "downloads" => open(&home.join("Downloads")),
        _ => {
            let state = app.state::<CleanupState>();
            if !state.lock().view.folders.iter().any(|f| f.path == what) {
                return Err(UNKNOWN.into());
            }
            if cfg!(target_os = "macos") {
                return crate::transcripts::reveal(&what);
            }
            open(Path::new(&what).parent().ok_or(UNKNOWN)?)
        }
    }
}

/// Measure the downloads kept for long: the Mac asks you, once, whether
/// Ferlo may look there, so it is only on your click.
#[tauri::command]
pub async fn cleanup_downloads(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::hooks::home()?;
        let places = folders::guard(&home)?;
        let folder = home.join("Downloads");
        let before = crate::state::now_ms().saturating_sub(OLD_DOWNLOAD_MS);
        let allowed = |path: &Path| disk::takes(&home, &places, path);
        let (count, bytes) = if places.enters(Path::new("Downloads")) {
            disk::older(&folder, before, allowed).map_err(|e| e.to_string())?
        } else {
            (0, 0)
        };
        change(&app, |view| {
            view.downloads = Some(Downloads { count, bytes });
        });
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What a program printed and whether it ended well; none when it did not
/// start, or took longer than `wait`.
pub(crate) fn output(program: &Path, args: &[&str], wait: Duration) -> Option<(bool, String)> {
    output_of(program, args, None, wait)
}

/// The same, told `input`: a few lines, which any program takes at once.
pub(crate) fn output_of(
    program: &Path,
    args: &[&str],
    input: Option<&[u8]>,
    wait: Duration,
) -> Option<(bool, String)> {
    let mut command = Command::new(program);
    command
        .args(args)
        // The same words and numbers whatever the language; on a Mac, `ps`
        // and `lsof` spell out the accents of a path in plain "C".
        .env(
            "LC_ALL",
            if cfg!(target_os = "macos") {
                "en_US.UTF-8"
            } else {
                "C"
            },
        )
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::github::no_console(&mut command);
    let mut child = command.spawn().ok()?;
    if let (Some(input), Some(mut to)) = (input, child.stdin.take()) {
        // One that ended without reading it says so by how it ended.
        let _ = to.write_all(input);
    }
    let pipe = child.stdout.take()?;
    let (said, heard) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.take(MAX_OUTPUT).read_to_end(&mut bytes);
        let _ = said.send(bytes);
    });
    let start = Instant::now();
    let bytes = heard.recv_timeout(wait);
    while bytes.is_ok() && start.elapsed() < wait {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = String::from_utf8_lossy(&bytes.ok()?).into_owned();
                return Some((status.success(), text));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}
