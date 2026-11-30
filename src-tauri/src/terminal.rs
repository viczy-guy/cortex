//! The terminal in the island's box (#86, ADR 0006, 13): your login shell in
//! a pseudo-terminal, in your home folder, started only by your click. What
//! reaches it is what the island writes (your keys, your paste, the
//! terminal's replies to the shell); what it prints goes back on the
//! island's own channel. It ends on your ×, when the shell exits, or with
//! Ferlo. Only the island calls in here (`capabilities/default.json`).

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

/// One write from the island, at most: a paste comes in pieces.
const MAX_WRITE: usize = 64 * 1024;
/// Writes waiting for the shell to read them, at most.
const QUEUED: usize = 256;
/// What the shell prints, read and sent in pieces this size at most.
const CHUNK: usize = 32 * 1024;
/// Hung up, the shell gets this long before it is killed.
const GRACE: Duration = Duration::from_secs(2);

/// Why a call did nothing, for the island to word: a code.
/// The terminal is not the one open now (ended, or another since).
pub const NOT_OPEN: &str = "not-open";
/// The shell has not read what was written: this write is dropped.
pub const FULL: &str = "full";
pub const INVALID: &str = "invalid";

#[derive(Default)]
pub struct TerminalState {
    inner: Mutex<Option<Term>>,
}

struct Term {
    id: u64,
    master: Box<dyn MasterPty + Send>,
    /// To the thread that writes: a shell that does not read never blocks
    /// the island.
    input: SyncSender<Vec<u8>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
    exited: Arc<AtomicBool>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl TerminalState {
    fn lock(&self) -> MutexGuard<'_, Option<Term>> {
        self.inner.lock().expect("terminal mutex poisoned")
    }
}

/// Your click on the terminal: your shell starts, sized to the box. One at a
/// time: a new one ends the one before.
#[tauri::command(async)]
pub fn terminal_open(
    app: AppHandle,
    cols: u16,
    rows: u16,
    output: Channel<InvokeResponseBody>,
) -> Result<u64, String> {
    let state = app.state::<TerminalState>();
    let old = state.lock().take();
    if let Some(old) = old {
        end(old);
    }
    restrict_library_search();
    let pair = native_pty_system()
        .openpty(size(cols, rows))
        .map_err(|e| e.to_string())?;
    let mut child = pair
        .slave
        .spawn_command(shell())
        .map_err(|e| e.to_string())?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    let (input, queue) = mpsc::sync_channel::<Vec<u8>>(QUEUED);
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let exited = Arc::new(AtomicBool::new(false));
    *state.lock() = Some(Term {
        id,
        master: pair.master,
        input,
        killer: child.clone_killer(),
        pid: child.process_id(),
        exited: exited.clone(),
    });
    std::thread::spawn(move || {
        for bytes in queue {
            if writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });
    let printed = output.clone();
    std::thread::spawn(move || {
        let mut chunk = vec![0u8; CHUNK];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if printed
                        .send(InvokeResponseBody::Raw(chunk[..n].to_vec()))
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    std::thread::spawn(move || {
        let code = child.wait().map_or(1, |status| status.exit_code());
        exited.store(true, Ordering::Relaxed);
        // Its pseudo-terminal goes with it: on Windows only that ends the
        // reader. Dropped outside the lock: closing it may wait for output.
        let gone = {
            let state = app.state::<TerminalState>();
            let mut inner = state.lock();
            match inner.as_ref() {
                Some(term) if term.id == id => inner.take(),
                _ => None,
            }
        };
        drop(gone);
        let _ = output.send(InvokeResponseBody::Json(format!("{{\"exit\":{code}}}")));
    });
    Ok(id)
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
    let inner = state.lock();
    let term = inner.as_ref().filter(|t| t.id == id).ok_or(NOT_OPEN)?;
    term.input
        .try_send(data.into_bytes())
        .map_err(|error| match error {
            TrySendError::Full(_) => FULL.to_owned(),
            TrySendError::Disconnected(_) => NOT_OPEN.to_owned(),
        })
}

/// The box changed size: the shell is told its new rows and columns.
#[tauri::command]
pub fn terminal_resize(
    state: State<'_, TerminalState>,
    id: u64,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let inner = state.lock();
    let term = inner.as_ref().filter(|t| t.id == id).ok_or(NOT_OPEN)?;
    term.master
        .resize(size(cols, rows))
        .map_err(|e| e.to_string())
}

/// Your ×: the shell is hung up, then killed if it lingers.
#[tauri::command]
pub fn terminal_close(state: State<'_, TerminalState>, id: u64) -> bool {
    let gone = {
        let mut inner = state.lock();
        match inner.as_ref() {
            Some(term) if term.id == id => inner.take(),
            _ => None,
        }
    };
    let found = gone.is_some();
    if let Some(term) = gone {
        end(term);
    }
    found
}

/// Ferlo is closing: the shell goes with it.
pub fn stop_all(app: &AppHandle) {
    let gone = app.state::<TerminalState>().lock().take();
    if let Some(mut term) = gone {
        let _ = term.killer.kill();
    }
}

/// Hang the shell up (a SIGHUP on macOS and Linux, which it passes to its
/// jobs; the process ended on Windows), close its pseudo-terminal, and kill
/// it after [`GRACE`] if it is still there. The kill's own answer is not
/// trusted (ADR 0006, 13): the waiter's is.
fn end(mut term: Term) {
    let _ = term.killer.kill();
    let (pid, exited) = (term.pid, term.exited.clone());
    std::thread::spawn(move || {
        drop(term);
        std::thread::sleep(GRACE);
        if let Some(pid) = pid.filter(|_| !exited.load(Ordering::Relaxed)) {
            crate::requests::kill_tree(pid, true);
        }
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

/// Your shell: on macOS and Linux the one in `$SHELL` (else your account's),
/// as a login shell, in your home folder; on Windows, PowerShell as Windows
/// ships it, by its full path (else the system's own shell).
fn shell() -> CommandBuilder {
    #[cfg(unix)]
    {
        let mut command = CommandBuilder::new_default_prog();
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        let has_locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()));
        // Started from the Dock there is no locale: text would not be UTF-8.
        if !has_locale {
            command.env("LC_CTYPE", "UTF-8");
        }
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

/// On Windows the pseudo-terminal library loads `conpty.dll` by its name
/// (it prefers a copy shipped beside the program): from the first terminal
/// on, libraries load only from Ferlo's folder and the system's, never from
/// the current folder or the `PATH` (ADR 0006, 13).
fn restrict_library_search() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            #[link(name = "kernel32")]
            extern "system" {
                fn SetDefaultDllDirectories(flags: u32) -> i32;
            }
            const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;
            // SAFETY: a documented Win32 call taking only a constant flag.
            unsafe {
                SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Your login shell, in a real pseudo-terminal: what is written reaches
    /// it, what it prints comes back, and a hang-up ends it.
    #[cfg(unix)]
    #[test]
    fn the_shell_answers_what_is_typed_and_ends_on_a_hang_up() {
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
        child.clone_killer().kill().unwrap();
        let (done, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(child.wait());
        });
        assert!(ended.recv_timeout(Duration::from_secs(10)).is_ok());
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
