//! Where things are: the folder a request runs in, and each agent's CLI on
//! the login shell's PATH, in an editor's bundle or a known place.

use super::*;

/// An absolute path to an existing folder, as the system resolves it.
pub(crate) fn folder_of(raw: &str) -> Result<String, String> {
    let path = Path::new(raw);
    if raw.is_empty() || raw.contains('\0') || !path.is_absolute() {
        return Err(INVALID.into());
    }
    let canonical = std::fs::canonicalize(path).map_err(|_| INVALID.to_owned())?;
    if !canonical.is_dir() {
        return Err(INVALID.into());
    }
    let text = canonical.to_str().ok_or(INVALID)?;
    // Windows answers `\\?\C:\…`: the plain form is the same folder, unless
    // Windows reads it as another (a name ending in a dot or a space).
    let plain = text
        .strip_prefix(r"\\?\")
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(text);
    if plain != text && std::fs::canonicalize(plain).ok().as_ref() != Some(&canonical) {
        return Err(INVALID.into());
    }
    Ok(plain.to_owned())
}

/// Stop an agent and what it started: its process group on macOS and Linux
/// (asked to end, or killed), its process tree on Windows.
pub(crate) fn kill_tree(pid: u32, hard: bool) {
    // 0 would be Ferlo's own group.
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    {
        let signal = if hard { "-KILL" } else { "-TERM" };
        let _ = Command::new("/bin/kill")
            .args([signal, &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        let _ = hard;
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut command = Command::new(PathBuf::from(system).join("System32").join("taskkill.exe"));
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::github::no_console(&mut command);
        let _ = command.status();
    }
}

/// The `PATH` an agent gets: your login shell's, then Ferlo's own, absolute
/// entries only, so that nothing is ever looked up in the request's folder.
pub(crate) fn agent_path() -> std::ffi::OsString {
    let login = login_path()
        .map(std::env::split_paths)
        .into_iter()
        .flatten();
    let own = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for dir in login.chain(own) {
        if dir.is_absolute() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The `PATH` of your login shell: an app opened from the Finder or the
/// Dock gets a bare one, and an agent's CLI may need what your shell finds.
/// Read once; a shell that did not answer (a slow login) is asked again later.
fn login_path() -> Option<&'static str> {
    const AGAIN: Duration = Duration::from_secs(60);
    static PATH: OnceLock<String> = OnceLock::new();
    static TRIED: Mutex<Option<Instant>> = Mutex::new(None);
    if PATH.get().is_none() {
        let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
        if PATH.get().is_none() && tried.is_none_or(|at| at.elapsed() >= AGAIN) {
            if let Some(path) = read_login_path() {
                let _ = PATH.set(path);
            }
            *tried = Some(Instant::now());
        }
    }
    PATH.get().map(String::as_str)
}

#[cfg(unix)]
fn read_login_path() -> Option<String> {
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'))?;
    // A login shell that hangs must not hang a request: 5 s at most.
    path_from(&shell, Duration::from_secs(5))
}

/// What a login shell says its `PATH` is, waiting at most `give_up` in all.
#[cfg(unix)]
pub(super) fn path_from(shell: &str, give_up: Duration) -> Option<String> {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    const MAX: usize = 32 * 1024;
    let mut child = Command::new(shell)
        .args(["-l", "-c", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    // Read apart: what your login files left running may hold the output open
    // long after the shell is gone, and then its end never comes.
    let (said, heard) = channel();
    std::thread::spawn(move || {
        let mut piece = [0u8; 4096];
        while let Ok(n) = out.read(&mut piece) {
            if n == 0 || said.send(piece[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let started = Instant::now();
    let mut bytes = Vec::new();
    let mut ended = false;
    let whole = loop {
        match heard.recv_timeout(Duration::from_millis(50)) {
            Ok(piece) => bytes.extend(piece),
            Err(RecvTimeoutError::Disconnected) => break true,
            // Gone, and nothing more since: that was all of it.
            Err(RecvTimeoutError::Timeout) if ended => break true,
            Err(RecvTimeoutError::Timeout) => ended = !matches!(child.try_wait(), Ok(None)),
        }
        if started.elapsed() >= give_up || bytes.len() > MAX {
            break false;
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    if !whole {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let usable = !text.is_empty() && !text.contains(['\n', '\0']) && text.contains('/');
    usable.then_some(text)
}

#[cfg(not(unix))]
fn read_login_path() -> Option<String> {
    None
}

/// Where the agent's CLI is: your `PATH` (the login shell's too, absolute
/// entries only: never the folder Ferlo happens to run in), the usual
/// install folders and, for Claude Code, the one your editor's extension
/// carries. Only a real executable: on Windows an `.exe`, never a script a
/// shell would have to read.
pub(crate) fn find(agent: Agent) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let var = match agent {
            Agent::ClaudeCode => "CORTEX_CLAUDE",
            Agent::Codex => "CORTEX_CODEX",
        };
        if let Some(path) = std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| is_executable(p))
        {
            return Some(path);
        }
    }
    let name = match agent {
        Agent::ClaudeCode => "claude",
        Agent::Codex => "codex",
    };
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(path) = login_path() {
        dirs.extend(std::env::split_paths(path));
    }
    dirs.retain(|dir| dir.is_absolute());
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    let home = home();
    if let Some(home) = &home {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".npm-global").join("bin"));
        if agent == Agent::ClaudeCode {
            dirs.push(home.join(".claude").join("local"));
        }
    }
    let mut candidates: Vec<PathBuf> = dirs.into_iter().map(|dir| dir.join(&exe)).collect();
    if let (Agent::ClaudeCode, Some(home)) = (agent, &home) {
        candidates.extend(editor_extensions(home, &exe));
    }
    candidates.into_iter().find(|path| is_executable(path))
}

fn home() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
}

/// Claude Code inside an editor's extension, the newest first.
fn editor_extensions(home: &Path, exe: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = [".cursor", ".vscode", ".vscode-insiders", ".windsurf"]
        .into_iter()
        .filter_map(|editor| std::fs::read_dir(home.join(editor).join("extensions")).ok())
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("anthropic.claude-code-")
        })
        .map(|entry| {
            entry
                .path()
                .join("resources")
                .join("native-binary")
                .join(exe)
        })
        .collect();
    found.sort();
    found.reverse();
    found
}

pub(super) fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
}
