//! The terminal in the island's box (#86, ADR 0006, 13): your login shell in
//! a pseudo-terminal, in your home folder, started only by your click; or,
//! on your "Continue" in a conversation's history (#262), its agent's own
//! CLI going on with it, in its folder. What reaches it is what the island
//! writes (your keys, your paste, the terminal's replies to the shell); what
//! it prints goes back on the island's own channel. It ends on your "End",
//! when the shell exits, or with Ferlo. Only the island calls in here
//! (`capabilities/default.json`).

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::requests::Agent as Runner;
use cortex_core::transcripts::Agent;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Deserialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

/// One write from the island, at most: a paste comes in pieces.
const MAX_WRITE: usize = 64 * 1024;
/// Writes waiting for the shell to read them, at most; past that the island
/// waits and tries again.
const QUEUED: usize = 1024;
/// What the shell prints, read and sent in pieces this size at most.
const CHUNK: usize = 32 * 1024;
/// Printed and not drawn yet, at most: past that the shell waits for the
/// island, so one that prints without end does not fill the memory.
const MAX_BEHIND: usize = 1024 * 1024;
/// Hung up, the shell gets this long before it is killed.
const GRACE: Duration = Duration::from_secs(2);
/// How often the waiter looks whether the shell ended.
const POLL: Duration = Duration::from_millis(200);
/// The shell ended: its last output gets this long to arrive before the end
/// is told.
const DRAIN: Duration = Duration::from_secs(1);

/// Why a call did nothing, for the island to word: a code.
/// The terminal is not the one open now (ended, or another since).
pub const NOT_OPEN: &str = "not-open";
/// The shell has not read what was written yet: try again.
pub const FULL: &str = "full";
pub const INVALID: &str = "invalid";
/// The pseudo-terminal or the shell could not start (the reason is logged).
pub const FAILED: &str = "failed";
/// Ferlo is quitting: nothing new starts.
pub const CLOSING: &str = "closing";
/// The agent to continue a conversation with is not on this computer.
pub const NO_AGENT: &str = "no-agent";

/// A conversation to go on with (#262): which agent's, and its id. Its
/// folder is read in Rust, never taken from the island.
#[derive(Deserialize)]
pub struct Continue {
    agent: Agent,
    id: String,
}

#[derive(Default)]
pub struct TerminalState {
    /// The terminal the island shows.
    shown: Mutex<Option<Term>>,
    /// Every shell not reaped yet, by terminal. Only its own waiter reaps it,
    /// under this lock: a PID found here is still that shell's, so killing
    /// by it never reaches another process.
    shells: Mutex<HashMap<u64, Shell>>,
    /// One start at a time; Ferlo quitting waits for the one going.
    opening: Mutex<()>,
    closing: AtomicBool,
}

struct Term {
    id: u64,
    master: Box<dyn MasterPty + Send>,
    /// To the thread that writes: a shell that does not read never blocks
    /// the island.
    input: SyncSender<Vec<u8>>,
    /// "End": what is still queued is not written.
    stop_writing: Arc<AtomicBool>,
    behind: Arc<Behind>,
}

/// The terminal is no longer shown (ended, replaced): nobody says what was
/// drawn any more, so its reader must not wait for it.
impl Drop for Term {
    fn drop(&mut self) {
        self.behind.free();
    }
}

/// What the shell printed and the island has not drawn yet, in bytes; `None`
/// once nothing holds it back.
struct Behind {
    bytes: Mutex<Option<usize>>,
    moved: Condvar,
}

impl Behind {
    fn new() -> Self {
        Self {
            bytes: Mutex::new(Some(0)),
            moved: Condvar::new(),
        }
    }

    /// `n` more went to the island: waits while it is too far behind.
    fn printed(&self, n: usize) {
        let mut bytes = lock(&self.bytes);
        if let Some(b) = bytes.as_mut() {
            *b += n;
        }
        while bytes.is_some_and(|b| b > MAX_BEHIND) {
            bytes = self.moved.wait(bytes).expect("terminal mutex poisoned");
        }
    }

    fn drawn(&self, n: usize) {
        if let Some(b) = lock(&self.bytes).as_mut() {
            *b = b.saturating_sub(n);
        }
        self.moved.notify_all();
    }

    fn free(&self) {
        *lock(&self.bytes) = None;
        self.moved.notify_all();
    }
}

struct Shell {
    child: Box<dyn Child + Send + Sync>,
    /// When "End" hung it up: killed if it is still there after [`GRACE`].
    ending: Option<Instant>,
    /// "End" hung it up: it goes anyway, so an update does not ask about it,
    /// or refuse over it (#265). Kept once its kill is sent.
    ended: bool,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("terminal mutex poisoned")
}

/// Your click on the terminal: your shell starts, sized to the box; or the
/// agent that goes on with conversation `resume`. One at a time: a new one
/// ends the one before. Off the runtime that serves the agents' socket.
#[tauri::command]
pub async fn terminal_open(
    app: AppHandle,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
    resume: Option<Continue>,
) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || open(&app, cols, rows, output, resume))
        .await
        .map_err(|e| e.to_string())?
}

fn open(
    app: &AppHandle,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
    resume: Option<Continue>,
) -> Result<u64, String> {
    let state = app.state::<TerminalState>();
    let _one = lock(&state.opening);
    // Nor while an update installs: the restart would close it unasked (#265).
    if state.closing.load(Ordering::Relaxed)
        || app.state::<crate::updates::UpdateState>().installing()
    {
        return Err(CLOSING.into());
    }
    // What starts, found first: one that cannot start leaves the terminal shown as it was.
    let command = match &resume {
        Some(resume) => continuing(app, resume)?,
        None => shell(),
    };
    let old = lock(&state.shown).take();
    if let Some(old) = old {
        end(app, old);
    }
    restrict_library_search()?;
    let failed = |what: &str, error: &dyn std::fmt::Display| {
        eprintln!("cortex: terminal: {what}: {error}");
        FAILED.to_owned()
    };
    let pair = native_pty_system()
        .openpty(size(cols, rows))
        .map_err(|e| failed("pseudo-terminal", &e))?;
    // Reader and writer before the shell: a failure leaves no shell behind.
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| failed("reader", &e))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|e| failed("writer", &e))?;
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| failed("shell", &e))?;
    drop(pair.slave);
    let pid = child.process_id();
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    lock(&state.shells).insert(
        id,
        Shell {
            child,
            ending: None,
            ended: false,
        },
    );
    let (dead, died) = mpsc::channel::<()>();
    let (input, queue) = mpsc::sync_channel::<Vec<u8>>(QUEUED);
    let stop_writing = Arc::new(AtomicBool::new(false));
    let behind = Arc::new(Behind::new());
    *lock(&state.shown) = Some(Term {
        id,
        master: pair.master,
        input,
        stop_writing: stop_writing.clone(),
        behind: behind.clone(),
    });
    std::thread::spawn(move || {
        for bytes in queue {
            if stop_writing.load(Ordering::Relaxed)
                || writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .is_err()
            {
                break;
            }
        }
        // Dropped while the shell lives, portable-pty's writer sends it a
        // newline and an end of file, which would run a line you are still
        // typing: it goes once the shell is gone.
        let _ = died.recv();
        drop(writer);
    });
    let printed = output.clone();
    let reading = std::thread::spawn(move || {
        let mut chunk = vec![0u8; CHUNK];
        let mut sending = true;
        // To the end even once the island stops listening: a full pipe would
        // stall the shell, and on Windows the pseudo-terminal's close.
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    sending = sending
                        && printed
                            .send(InvokeResponseBody::Raw(chunk[..n].to_vec()))
                            .is_ok();
                    if sending {
                        behind.printed(n);
                    }
                }
            }
        }
    });
    let app = app.clone();
    std::thread::spawn(move || {
        let code = wait(&app, id, pid);
        let _ = dead.send(());
        // Its pseudo-terminal goes with it (on Windows only that ends the
        // reader), outside the lock and on this thread: closing it may wait.
        let gone = {
            let state = app.state::<TerminalState>();
            let mut shown = lock(&state.shown);
            match shown.as_ref() {
                Some(term) if term.id == id => shown.take(),
                _ => None,
            }
        };
        drop(gone);
        // Its last words come before its end.
        crate::requests::join_within(reading, DRAIN);
        let _ = output.send(InvokeResponseBody::Json(format!("{{\"exit\":{code}}}")));
    });
    Ok(id)
}

/// The shell's waiter: it alone reaps it, under the lock. Hung up by "End"
/// and still there after [`GRACE`], it is killed, with what it started.
fn wait(app: &AppHandle, id: u64, pid: Option<u32>) -> u32 {
    let state = app.state::<TerminalState>();
    loop {
        {
            let mut shells = lock(&state.shells);
            let Some(shell) = shells.get_mut(&id) else {
                return 1;
            };
            match shell.child.try_wait() {
                Ok(Some(status)) => {
                    shells.remove(&id);
                    return status.exit_code();
                }
                Err(_) => {
                    shells.remove(&id);
                    return 1;
                }
                Ok(None) => {
                    if shell.ending.is_some_and(|at| at.elapsed() >= GRACE) {
                        shell.ending = None;
                        kill_now(shell, pid);
                    }
                }
            }
        }
        std::thread::sleep(POLL);
    }
}

/// Your keys and your paste, and the terminal's replies to the shell. On
/// the main thread, in the order they came; never waits for the shell.
#[tauri::command]
pub fn terminal_write(
    state: State<'_, TerminalState>,
    id: u64,
    data: String,
) -> Result<(), String> {
    if data.len() > MAX_WRITE {
        return Err(INVALID.into());
    }
    let shown = lock(&state.shown);
    let term = shown.as_ref().filter(|t| t.id == id).ok_or(NOT_OPEN)?;
    term.input
        .try_send(data.into_bytes())
        .map_err(|error| match error {
            TrySendError::Full(_) => FULL.to_owned(),
            TrySendError::Disconnected(_) => NOT_OPEN.to_owned(),
        })
}

/// The island drew `bytes` more of what the shell printed.
#[tauri::command]
pub fn terminal_drawn(state: State<'_, TerminalState>, id: u64, bytes: usize) {
    if let Some(term) = lock(&state.shown).as_ref().filter(|t| t.id == id) {
        term.behind.drawn(bytes);
    }
}

/// The box changed size: the shell is told its new rows and columns.
#[tauri::command]
pub fn terminal_resize(
    state: State<'_, TerminalState>,
    id: u64,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let shown = lock(&state.shown);
    let term = shown.as_ref().filter(|t| t.id == id).ok_or(NOT_OPEN)?;
    term.master
        .resize(size(cols, rows))
        .map_err(|e| e.to_string())
}

/// Your "End": the shell is hung up, then killed if it lingers.
#[tauri::command]
pub fn terminal_close(app: AppHandle, id: u64) -> bool {
    let gone = {
        let state = app.state::<TerminalState>();
        let mut shown = lock(&state.shown);
        match shown.as_ref() {
            Some(term) if term.id == id => shown.take(),
            _ => None,
        }
    };
    let found = gone.is_some();
    if let Some(term) = gone {
        end(&app, term);
    }
    found
}

/// The island (re)started: a terminal it no longer shows is ended, not left
/// running out of reach, the one being started too (its start finishes
/// first: a start takes milliseconds).
#[tauri::command]
pub fn terminal_reset(app: AppHandle) {
    let state = app.state::<TerminalState>();
    let _one = lock(&state.opening);
    let gone = lock(&state.shown).take();
    if let Some(term) = gone {
        end(&app, term);
    }
}

/// The island's Terminal shells a restart would close (#265), by id: not
/// the ones "End" hung up, which go anyway. Read under `opening`: a shell
/// being started is counted once it is there, or finds the update
/// installing and does not start.
pub fn shells(app: &AppHandle) -> HashSet<u64> {
    let state = app.state::<TerminalState>();
    let _one = lock(&state.opening);
    let shells = lock(&state.shells);
    shells
        .iter()
        .filter(|(_, shell)| !shell.ended)
        .map(|(id, _)| *id)
        .collect()
}

/// Ferlo is closing: every shell goes with it, at once, killed while not
/// reaped. The shown one's pseudo-terminal is left to the system (closing a
/// ConPTY may wait).
pub fn stop_all(app: &AppHandle) {
    let state = app.state::<TerminalState>();
    state.closing.store(true, Ordering::Relaxed);
    let _one = lock(&state.opening);
    if let Some(term) = lock(&state.shown).take() {
        term.stop_writing.store(true, Ordering::Relaxed);
        std::mem::forget(term);
    }
    for shell in lock(&state.shells).values_mut() {
        let pid = shell.child.process_id();
        kill_now(shell, pid);
    }
}

/// Kill a shell not reaped yet and what it started: its process group on
/// macOS and Linux, its process tree on Windows (found only while it
/// lives). Only with no PID, portable-pty's own kill, which may reap it.
fn kill_now(shell: &mut Shell, pid: Option<u32>) {
    match pid {
        Some(pid) => crate::requests::kill_tree(pid, true),
        None => {
            let _ = shell.child.kill();
        }
    }
}

/// A hang-up, as a terminal closing sends it: the shell passes it to its
/// jobs. Sent by its PID while it is not reaped (under the `shells` lock):
/// portable-pty's own kill would reap it, then kill it 200 ms later. On
/// Windows the pseudo-terminal's close is the hang-up.
fn hang_up(pid: u32) {
    #[cfg(unix)]
    {
        use std::process::{Command, Stdio};
        let _ = Command::new("/bin/kill")
            .args(["-HUP", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    let _ = pid;
}

/// Hang the shell up and close its pseudo-terminal; its waiter kills it
/// after [`GRACE`] if it is still there (ADR 0006, 13: no kill's own answer
/// is trusted, only the waiter's). On a thread of its own: the hang-up
/// starts `/bin/kill`, and closing a ConPTY may wait.
fn end(app: &AppHandle, term: Term) {
    term.stop_writing.store(true, Ordering::Relaxed);
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(shell) = lock(&app.state::<TerminalState>().shells).get_mut(&term.id) {
            shell.ended = true;
            if let Some(pid) = shell.child.process_id() {
                hang_up(pid);
            }
            shell.ending = Some(Instant::now());
        }
        drop(term);
    });
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(2, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// The agent going on with a conversation: its CLI, found as the box finds
/// it, with the conversation's id, in the folder it ran in (as its file
/// says), with the `PATH` the box's agents get.
fn continuing(app: &AppHandle, resume: &Continue) -> Result<CommandBuilder, String> {
    let found = crate::transcripts::resume(app, resume.agent, &resume.id)?;
    let runner = match resume.agent {
        Agent::Claude => Runner::ClaudeCode,
        Agent::Codex => Runner::Codex,
    };
    let program = crate::requests::find(runner).ok_or(NO_AGENT)?;
    let mut command = CommandBuilder::new(program);
    command.args(&found.args);
    command.cwd(&found.folder);
    command.env("PWD", &found.folder);
    command.env("PATH", crate::requests::agent_path());
    // Dev aid, as the box's: the agent's own home (its sign-in, its
    // conversations) while Ferlo runs from a throwaway one.
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    #[cfg(unix)]
    looks(&mut command);
    Ok(command)
}

/// Your shell: on macOS and Linux the one in `$SHELL` (else your account's),
/// as a login shell, in your home folder; on Windows, PowerShell as Windows
/// ships it, by its full path (else the system's own shell).
fn shell() -> CommandBuilder {
    #[cfg(unix)]
    {
        let mut command = CommandBuilder::new_default_prog();
        looks(&mut command);
        command
    }
    #[cfg(windows)]
    {
        let powershell = std::env::var_os("SystemRoot")
            .map(|root| {
                std::path::PathBuf::from(root)
                    .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
            })
            .filter(|path| path.is_file());
        let mut command = match powershell {
            Some(path) => {
                let mut command = CommandBuilder::new(path);
                command.arg("-NoLogo");
                command
            }
            None => CommandBuilder::new_default_prog(),
        };
        if let Some(home) = std::env::var_os("USERPROFILE") {
            command.cwd(home);
        }
        command
    }
}

/// What a program in the terminal is told it runs in: colors, and text in
/// UTF-8.
#[cfg(unix)]
fn looks(command: &mut CommandBuilder) {
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    let has_locale = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()));
    // Started from the Dock or a menu there is no locale: text would not
    // be UTF-8. macOS knows "UTF-8" alone; glibc wants "C.UTF-8".
    if !has_locale {
        let utf8 = if cfg!(target_os = "macos") {
            "UTF-8"
        } else {
            "C.UTF-8"
        };
        command.env("LC_CTYPE", utf8);
    }
}

/// On Windows the pseudo-terminal library loads `conpty.dll` by its name
/// (it prefers a copy shipped beside the program): from the first terminal
/// on, libraries load only from Ferlo's folder and the system's, never from
/// the current folder or the `PATH` (ADR 0006, 13). If Windows refuses, no
/// terminal starts.
fn restrict_library_search() -> Result<(), String> {
    #[cfg(windows)]
    {
        static RESTRICTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let restricted = *RESTRICTED.get_or_init(|| {
            #[link(name = "kernel32")]
            extern "system" {
                fn SetDefaultDllDirectories(flags: u32) -> i32;
            }
            const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;
            // SAFETY: a documented Win32 call taking only a constant flag.
            unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) != 0 }
        });
        if !restricted {
            eprintln!("cortex: terminal: the library search could not be restricted");
            return Err(FAILED.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_prints_without_end_waits_for_the_island_and_never_past_its_end() {
        let behind = Arc::new(Behind::new());
        behind.printed(MAX_BEHIND);
        let (said, heard) = mpsc::channel();
        let reader = behind.clone();
        std::thread::spawn(move || {
            for _ in 0..2 {
                reader.printed(MAX_BEHIND);
                said.send(()).unwrap();
            }
        });
        let moment = Duration::from_millis(100);
        assert!(heard.recv_timeout(moment).is_err(), "too far behind");
        behind.drawn(MAX_BEHIND);
        heard.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(heard.recv_timeout(moment).is_err(), "and again");
        // Ended: nobody draws it any more, and its last words still come.
        behind.free();
        heard.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    /// Your login shell, in a real pseudo-terminal: what is written reaches
    /// it, what it prints comes back, and "End" ends it (a hang-up, then a
    /// kill after GRACE: the hang-up alone does not always do, #224).
    #[cfg(unix)]
    #[test]
    fn the_shell_answers_what_is_typed_and_ends_when_ended() {
        // A home of its own: never your profile or your history.
        let home = std::env::temp_dir().join(format!("ferlo-term-test-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let mut command = shell();
        command.env("HOME", &home);
        command.env("ZDOTDIR", &home);
        command.env("HISTFILE", home.join("history"));
        let pair = native_pty_system().openpty(size(80, 24)).unwrap();
        let mut child = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();
        let (seen, saw) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut all = String::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = reader.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                all.push_str(&String::from_utf8_lossy(&chunk[..n]));
                if all.contains("ferlo-42") {
                    let _ = seen.send(all.clone());
                }
            }
        });
        // Its echo shows "ferlo-%s": only the shell's own answer says 42.
        writer
            .write_all(b"printf 'ferlo-%s\\n' $((40+2))\r")
            .unwrap();
        writer.flush().unwrap();
        assert!(saw.recv_timeout(Duration::from_secs(20)).is_ok());
        let pid = child.process_id().unwrap();
        // The app's own path ("End"): a hang-up, then a kill once GRACE has
        // passed. A hang-up alone does not always end it (#224).
        hang_up(pid);
        let (done, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait());
        });
        let status = ended.recv_timeout(GRACE).or_else(|_| {
            crate::requests::kill_tree(pid, true);
            ended.recv_timeout(Duration::from_secs(30))
        });
        assert!(
            matches!(status, Ok(Ok(_))),
            "the shell did not end: {status:?}"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_size_is_kept_within_what_a_pseudo_terminal_takes() {
        let tiny = size(0, 0);
        assert_eq!((tiny.cols, tiny.rows), (2, 2));
        let huge = size(u16::MAX, u16::MAX);
        assert_eq!((huge.cols, huge.rows), (1000, 500));
    }
}
