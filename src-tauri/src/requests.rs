//! Requests asked from the island (#86, ADR 0006). Ferlo starts the agent's
//! own CLI in the folder you chose, writes what you asked to its standard
//! input, follows what it prints and keeps the last 50 in a private file.
//! Only the island's box calls in here (`capabilities/default.json`).
//!
//! Claude Code reaches the island through Ferlo's hooks for the run (each
//! permission a card); Codex, which runs in its own sandbox and cannot ask,
//! through the events it prints, which this module turns into the same
//! session events.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use cortex_core::requests::{
    self as core, Agent, Last, Record, RunState, Saved, Start, Update, MAX_LOG, MAX_RUNNING,
};
use cortex_core::HookEvent;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{now_ms, AppState};

pub const REQUESTS_EVENT: &str = "cortex://requests";
/// A request ended: the island says so (a green or a red notice).
pub const DONE_EVENT: &str = "cortex://request-done";
/// A request's card waited 9 minutes for nobody: the island says so in amber.
pub const UNANSWERED_EVENT: &str = "cortex://request-unanswered";

/// The requests the island lists (ADR 0006).
const SHOWN: usize = 10;
const FOLDERS: usize = 8;
const CODEX_MODELS: usize = 4;
/// The end of what a CLI says on its error output, for the failure's reason.
const STDERR_KEEP: usize = 4096;
/// A longer output line is not one of the events this reads: skipped.
const MAX_LINE: usize = 4 << 20;
/// A run is told about at most this often while it works; its end, always.
const EMIT_EVERY: Duration = Duration::from_millis(250);
/// Stopped, an agent gets this long to end before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);

/// What `requests_start` answers when it does not start: the island words it.
pub const UNTRUSTED: &str = "untrusted";
pub const MISSING_AGENT: &str = "missing-agent";
pub const INVALID: &str = "invalid";

#[derive(Default)]
pub struct RequestsState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    saved: Saved,
    running: HashMap<String, Running>,
    queue: VecDeque<Job>,
    /// Where each agent's CLI is: looked up when the box opens.
    found: HashMap<Agent, Option<PathBuf>>,
    codex_models: Option<Vec<String>>,
    last_emit: Option<Instant>,
}

struct Running {
    pid: u32,
    stopped: bool,
}

#[derive(Clone)]
struct Job {
    id: String,
    agent: Agent,
    model: String,
    folder: String,
    prompt: String,
    resume: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentView {
    id: &'static str,
    /// Where Ferlo found its CLI; `None`: not installed.
    path: Option<String>,
    models: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestsView {
    /// The last ones, newest first.
    records: Vec<Record>,
    agents: Vec<AgentView>,
    last: Last,
    folders: Vec<String>,
    running: usize,
}

impl RequestsState {
    pub fn load() -> Self {
        let saved = file_path()
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|text| core::saved_from_json(&text, now_ms()))
            .unwrap_or_default();
        Self {
            inner: Mutex::new(Inner {
                saved,
                ..Inner::default()
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("requests poisoned")
    }

    pub fn view(&self) -> RequestsView {
        let inner = self.lock();
        let agents = [Agent::ClaudeCode, Agent::Codex]
            .into_iter()
            .map(|agent| AgentView {
                id: agent.id(),
                path: inner
                    .found
                    .get(&agent)
                    .cloned()
                    .flatten()
                    .map(|p| p.to_string_lossy().into_owned()),
                models: match agent {
                    Agent::ClaudeCode => core::CLAUDE_MODELS.map(String::from).to_vec(),
                    Agent::Codex => inner.codex_models.clone().unwrap_or_default(),
                },
            })
            .collect();
        RequestsView {
            records: inner.saved.log.iter().rev().take(SHOWN).cloned().collect(),
            agents,
            last: inner.saved.last.clone(),
            folders: inner.saved.recent_folders(FOLDERS),
            running: inner.running.len(),
        }
    }
}

fn file_path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join("requests.json"))
}

fn persist(saved: &Saved) {
    let written = file_path().and_then(|path| {
        crate::files::write_private(&path, core::saved_to_json(saved).as_bytes())
            .map_err(|e| e.to_string())
    });
    if let Err(error) = written {
        eprintln!("cortex: requests not saved: {error}");
    }
}

fn emit_view(app: &AppHandle) {
    let state = app.state::<RequestsState>();
    state.lock().last_emit = Some(Instant::now());
    let _ = app.emit(REQUESTS_EVENT, state.view());
}

/// The box opened: find the agents again, read Codex's models once.
#[tauri::command]
pub fn requests_view(app: AppHandle, state: State<'_, RequestsState>) -> RequestsView {
    let found: HashMap<Agent, Option<PathBuf>> = [Agent::ClaudeCode, Agent::Codex]
        .into_iter()
        .map(|agent| (agent, find(agent)))
        .collect();
    let codex = found.get(&Agent::Codex).cloned().flatten();
    let read_models = {
        let mut inner = state.lock();
        inner.found = found;
        let first = inner.codex_models.is_none() && codex.is_some();
        if first {
            inner.codex_models = Some(Vec::new());
        }
        first
    };
    if let (true, Some(codex)) = (read_models, codex) {
        std::thread::spawn(move || {
            let models = codex_catalog(&codex);
            app.state::<RequestsState>().lock().codex_models = Some(models);
            emit_view(&app);
        });
    }
    state.view()
}

/// Start a request (ADR 0006): only from the island's box, only in a folder
/// you trusted, only with an agent Ferlo found. Answers its id, or why not.
#[tauri::command]
pub fn requests_start(
    app: AppHandle,
    agent: String,
    model: String,
    folder: String,
    prompt: String,
    resume: Option<String>,
) -> Result<String, String> {
    let agent = Agent::parse(&agent).ok_or(INVALID)?;
    if !core::valid_model(agent, &model) {
        return Err(INVALID.into());
    }
    let prompt = core::clean_prompt(&prompt).ok_or(INVALID)?;
    let folder = folder_of(&folder)?;
    let state = app.state::<RequestsState>();
    let id = {
        let mut inner = state.lock();
        if !inner.saved.is_trusted(&folder) {
            return Err(UNTRUSTED.into());
        }
        // Only a conversation this log started, with the same agent, there.
        if let Some(session) = &resume {
            let known = inner.saved.log.iter().any(|r| {
                r.agent == agent && r.folder == folder && r.session.as_deref() == Some(session)
            });
            if !known {
                return Err(INVALID.into());
            }
        }
        let path = inner
            .found
            .get(&agent)
            .cloned()
            .flatten()
            .or_else(|| find(agent));
        if path.is_none() {
            return Err(MISSING_AGENT.into());
        }
        inner.found.insert(agent, path);
        let id = core::new_id(random_u128());
        inner.saved.log.push(Record::new(
            id.clone(),
            agent,
            &model,
            &folder,
            &prompt,
            now_ms(),
        ));
        trim_log(&mut inner.saved);
        let last = &mut inner.saved.last;
        last.agent = Some(agent);
        last.folder = Some(folder.clone());
        match agent {
            Agent::ClaudeCode => last.claude_model.clone_from(&model),
            Agent::Codex => last.codex_model.clone_from(&model),
        }
        inner.queue.push_back(Job {
            id: id.clone(),
            agent,
            model,
            folder,
            prompt,
            resume,
        });
        persist(&inner.saved);
        id
    };
    pump(&app);
    emit_view(&app);
    Ok(id)
}

/// Dev aid: `CORTEX_DEV_ASK="agent|folder|what to ask"` trusts the folder
/// and asks, a few seconds after launch.
#[cfg(debug_assertions)]
pub fn dev_ask(app: &AppHandle) {
    let Ok(spec) = std::env::var("CORTEX_DEV_ASK") else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let mut parts = spec.splitn(3, '|');
        let (Some(agent), Some(folder), Some(prompt)) = (parts.next(), parts.next(), parts.next()) else {
            return;
        };
        let trusted = requests_trust(app.state::<RequestsState>(), folder.to_owned());
        let started = trusted.and_then(|folder| {
            requests_start(app.clone(), agent.to_owned(), String::new(), folder, prompt.to_owned(), None)
        });
        eprintln!("cortex: dev ask: {started:?}");
    });
}

/// "Trust this folder?" answered yes: requests may run there from now on.
#[tauri::command]
pub fn requests_trust(state: State<'_, RequestsState>, folder: String) -> Result<String, String> {
    let folder = folder_of(&folder)?;
    let mut inner = state.lock();
    inner.saved.trust(&folder);
    persist(&inner.saved);
    Ok(folder)
}

/// Stop a request: one waiting its turn goes; a running one is asked to end,
/// and killed if it has not after a few seconds.
#[tauri::command]
pub fn requests_stop(app: AppHandle, id: String) -> bool {
    let state = app.state::<RequestsState>();
    let mut inner = state.lock();
    if let Some(at) = inner.queue.iter().position(|job| job.id == id) {
        inner.queue.remove(at);
        if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == id) {
            record.finish(now_ms(), true, "");
        }
        persist(&inner.saved);
        drop(inner);
        emit_view(&app);
        return true;
    }
    let Some(running) = inner.running.get_mut(&id) else {
        return false;
    };
    running.stopped = true;
    let pid = running.pid;
    drop(inner);
    kill_tree(pid, false);
    let later = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(STOP_GRACE);
        let still = later
            .state::<RequestsState>()
            .lock()
            .running
            .contains_key(&id);
        if still {
            kill_tree(pid, true);
        }
    });
    true
}

/// Ferlo is closing: every running request ends with it (ADR 0006).
pub fn stop_all(app: &AppHandle) {
    let state = app.state::<RequestsState>();
    let mut inner = state.lock();
    for running in inner.running.values_mut() {
        running.stopped = true;
        kill_tree(running.pid, true);
    }
    let now = now_ms();
    let open: Vec<String> = inner
        .running
        .keys()
        .chain(inner.queue.iter().map(|j| &j.id))
        .cloned()
        .collect();
    inner.queue.clear();
    for record in inner.saved.log.iter_mut().filter(|r| open.contains(&r.id)) {
        record.finish(now, true, "");
    }
    persist(&inner.saved);
}

/// A request's card waited [`core::CARD_WAIT_MS`] for nobody: it counted as
/// a "no", and the island says so.
pub fn unanswered(app: &AppHandle, id: &str) {
    let state = app.state::<RequestsState>();
    {
        let mut inner = state.lock();
        let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == id) else {
            return;
        };
        record.unanswered = record.unanswered.saturating_add(1);
        record.refused = record.refused.saturating_add(1);
    }
    let _ = app.emit(UNANSWERED_EVENT, id);
    emit_view(app);
}

/// The log keeps [`MAX_LOG`]; a request still running or waiting is never
/// the one dropped.
fn trim_log(saved: &mut Saved) {
    while saved.log.len() > MAX_LOG {
        match saved.log.iter().position(|r| r.state.is_over()) {
            Some(at) => {
                saved.log.remove(at);
            }
            None => break,
        }
    }
}

/// Start what waits, while fewer than [`MAX_RUNNING`] run.
fn pump(app: &AppHandle) {
    loop {
        let job = {
            let state = app.state::<RequestsState>();
            let mut inner = state.lock();
            if inner.running.len() >= MAX_RUNNING {
                return;
            }
            let Some(job) = inner.queue.pop_front() else {
                return;
            };
            job
        };
        spawn(app, job);
    }
}

fn spawn(app: &AppHandle, job: Job) {
    let state = app.state::<RequestsState>();
    let path = state.lock().found.get(&job.agent).cloned().flatten();
    let started = path
        .ok_or_else(|| "not installed".to_owned())
        .and_then(|path| start_process(&path, &job));
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            let mut inner = state.lock();
            if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
                record.error = Some(error);
                record.finish(now_ms(), false, "");
            }
            persist(&inner.saved);
            drop(inner);
            emit_view(app);
            emit_done(app, &job.id);
            return;
        }
    };
    app.state::<AppState>().open_request(&job.id);
    {
        let mut inner = state.lock();
        inner.running.insert(
            job.id.clone(),
            Running {
                pid: child.id(),
                stopped: false,
            },
        );
        if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            record.state = RunState::Running;
            if let Some(session) = &job.resume {
                record.session = Some(session.clone());
            }
        }
    }
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(mut stdin) = stdin {
            let prompt = job.prompt.clone();
            // Its own thread: a CLI busy printing must not stall this write.
            std::thread::spawn(move || {
                let _ = stdin.write_all(prompt.as_bytes());
            });
        }
        let errors = stderr.map(|pipe| std::thread::spawn(move || tail(pipe)));
        if let Some(stdout) = stdout {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            loop {
                line.clear();
                match (&mut reader)
                    .take(MAX_LINE as u64 + 1)
                    .read_until(b'\n', &mut line)
                {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.len() > MAX_LINE => {
                        // Skip the rest of a line too long to be an event.
                        let mut rest = Vec::new();
                        if reader.read_until(b'\n', &mut rest).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&line);
                        let updates = match job.agent {
                            Agent::ClaudeCode => core::read_claude(text.trim()),
                            Agent::Codex => core::read_codex(text.trim()),
                        };
                        if !updates.is_empty() {
                            on_updates(&app, &job, &updates);
                        }
                    }
                }
            }
        }
        let _ = child.wait();
        let said = errors.and_then(|t| t.join().ok()).unwrap_or_default();
        finish(&app, &job, &said);
    });
}

fn start_process(path: &Path, job: &Job) -> Result<std::process::Child, String> {
    let start = match &job.resume {
        Some(session) => Start::Resume(session),
        None => Start::New(&job.id),
    };
    let args = match job.agent {
        Agent::ClaudeCode => {
            let relay = crate::hooks::hook_binary_path()?;
            if !relay.is_file() {
                return Err("Ferlo's relay is missing: restart Ferlo".into());
            }
            let command = format!(
                "{} --request {}",
                cortex_core::hooks::command_for(&relay.to_string_lossy()),
                job.id
            );
            let settings = cortex_core::hooks::request_settings(&command).to_string();
            core::claude_args(&job.model, start, &settings)
        }
        Agent::Codex => core::codex_args(&job.model, &job.folder, start),
    };
    let mut command = Command::new(path);
    command
        .args(args)
        .current_dir(&job.folder)
        .env(core::ENV_VAR, &job.id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    // Dev aid: the agent's own home (its sign-in) while Ferlo runs from a
    // throwaway one.
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    #[cfg(unix)]
    {
        // Its own process group: Stop ends the agent and what it started.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    crate::github::no_console(&mut command);
    command.spawn().map_err(|e| e.to_string())
}

/// What one line of output said: into the record, and for Codex onto the
/// island as session events.
fn on_updates(app: &AppHandle, job: &Job, updates: &[Update]) {
    let state = app.state::<RequestsState>();
    let mut events: Vec<HookEvent> = Vec::new();
    let emit = {
        let mut inner = state.lock();
        let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) else {
            return;
        };
        for update in updates {
            record.apply(update);
            if job.agent == Agent::Codex {
                events.extend(codex_events(job, record.session.as_deref(), update));
            }
        }
        let terminal = updates.iter().any(|u| {
            matches!(
                u,
                Update::Result { .. } | Update::Error(_) | Update::Session(_)
            )
        });
        terminal || inner.last_emit.is_none_or(|at| at.elapsed() >= EMIT_EVERY)
    };
    if !events.is_empty() {
        let board = app.state::<AppState>();
        for event in &events {
            board.apply_event(event);
        }
        crate::server::emit_state(app);
    }
    if emit {
        emit_view(app);
    }
}

/// Codex prints its own events: the island sees them as a session's.
fn codex_events(job: &Job, thread: Option<&str>, update: &Update) -> Vec<HookEvent> {
    let Some(thread) = thread else {
        return Vec::new();
    };
    let event = |name: &str, extra: serde_json::Value| {
        let mut value = serde_json::json!({
            "hook_event_name": name,
            "session_id": thread,
            "cortex_agent": Agent::Codex.id(),
            "cortex_request": job.id,
            "cwd": job.folder,
        });
        if let (Some(target), Some(fields)) = (value.as_object_mut(), extra.as_object()) {
            target.extend(fields.clone());
        }
        HookEvent::parse(&value.to_string()).ok()
    };
    match update {
        Update::Session(_) => [
            event("SessionStart", serde_json::json!({})),
            event(
                "UserPromptSubmit",
                serde_json::json!({ "prompt": job.prompt }),
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        Update::Tool { name, detail } => event(
            "PreToolUse",
            serde_json::json!({ "tool_name": name, "tool_input": { "command": detail } }),
        )
        .into_iter()
        .collect(),
        Update::Result { .. } => event("Stop", serde_json::json!({})).into_iter().collect(),
        Update::Error(reason) => event("StopFailure", serde_json::json!({ "message": reason }))
            .into_iter()
            .collect(),
        Update::File(_) | Update::Text(_) => Vec::new(),
    }
}

fn finish(app: &AppHandle, job: &Job, said: &str) {
    let state = app.state::<RequestsState>();
    let thread = {
        let mut inner = state.lock();
        let stopped = inner.running.remove(&job.id).is_some_and(|r| r.stopped);
        let thread = match inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            Some(record) => {
                record.finish(now_ms(), stopped, said);
                record.session.clone()
            }
            None => None,
        };
        persist(&inner.saved);
        thread
    };
    app.state::<AppState>().close_request(&job.id);
    if job.agent == Agent::Codex {
        if let Some(thread) = thread {
            let line = serde_json::json!({
                "hook_event_name": "SessionEnd",
                "session_id": thread,
                "cortex_agent": Agent::Codex.id(),
            });
            if let Ok(event) = HookEvent::parse(&line.to_string()) {
                app.state::<AppState>().apply_event(&event);
                crate::server::emit_state(app);
            }
        }
    }
    emit_view(app);
    emit_done(app, &job.id);
    pump(app);
}

fn emit_done(app: &AppHandle, id: &str) {
    let record = app
        .state::<RequestsState>()
        .lock()
        .saved
        .log
        .iter()
        .find(|r| r.id == id)
        .cloned();
    if let Some(record) = record {
        let _ = app.emit(DONE_EVENT, record);
    }
}

/// The last [`STDERR_KEEP`] bytes a CLI wrote on its error output.
fn tail(mut pipe: impl Read) -> String {
    let mut kept: VecDeque<u8> = VecDeque::new();
    let mut chunk = [0u8; 4096];
    while let Ok(read) = pipe.read(&mut chunk) {
        if read == 0 {
            break;
        }
        kept.extend(&chunk[..read]);
        let over = kept.len().saturating_sub(STDERR_KEEP);
        kept.drain(..over);
    }
    String::from_utf8_lossy(kept.make_contiguous()).into_owned()
}

/// An absolute path to an existing folder, as the system resolves it.
fn folder_of(raw: &str) -> Result<String, String> {
    let path = Path::new(raw);
    if raw.is_empty() || raw.contains('\0') || !path.is_absolute() {
        return Err(INVALID.into());
    }
    let canonical = std::fs::canonicalize(path).map_err(|_| INVALID.to_owned())?;
    if !canonical.is_dir() {
        return Err(INVALID.into());
    }
    let text = canonical.to_str().ok_or(INVALID)?;
    // Windows answers `\\?\C:\…`: the plain form is the same folder.
    let plain = text
        .strip_prefix(r"\\?\")
        .filter(|rest| rest.as_bytes().get(1) == Some(&b':'))
        .unwrap_or(text);
    Ok(plain.to_owned())
}

/// Stop an agent and what it started: its process group on macOS and Linux
/// (asked to end, or killed), its process tree on Windows.
fn kill_tree(pid: u32, hard: bool) {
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

/// The `PATH` of your login shell: an app opened from the Finder or the
/// Dock gets a bare one, and an agent's CLI may need what your shell finds.
fn login_path() -> Option<&'static str> {
    static PATH: OnceLock<Option<String>> = OnceLock::new();
    PATH.get_or_init(read_login_path).as_deref()
}

#[cfg(unix)]
fn read_login_path() -> Option<String> {
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'))?;
    let mut child = Command::new(shell)
        .args(["-l", "-c", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // A login shell that hangs must not hang a request: 5 s at most.
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    child
        .stdout
        .take()?
        .take(32 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    let usable = !text.is_empty() && !text.contains(['\n', '\0']) && text.contains('/');
    usable.then_some(text)
}

#[cfg(not(unix))]
fn read_login_path() -> Option<String> {
    None
}

/// Where the agent's CLI is: your `PATH` (the login shell's too), the usual
/// install folders and, for Claude Code, the one your editor's extension
/// carries. Only a real executable: on Windows an `.exe`, never a script a
/// shell would have to read.
fn find(agent: Agent) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        let var = match agent {
            Agent::ClaudeCode => "CORTEX_CLAUDE",
            Agent::Codex => "CORTEX_CODEX",
        };
        if let Some(path) = std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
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

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// The models Codex lists, read once (`codex debug models`, 10 s at most).
fn codex_catalog(codex: &Path) -> Vec<String> {
    let mut command = Command::new(codex);
    command
        .args(["debug", "models"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    crate::github::no_console(&mut command);
    let Ok(mut child) = command.spawn() else {
        return Vec::new();
    };
    let reader = child.stdout.take().map(|pipe| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.take(4 << 20).read_to_string(&mut text);
            text
        })
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Vec::new();
            }
        }
    }
    let text = reader.and_then(|r| r.join().ok()).unwrap_or_default();
    core::codex_models(&text, CODEX_MODELS)
}

/// 128 bits that cannot be guessed, without a crate: the standard library's
/// hasher keys come from the system's random source.
fn random_u128() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let half = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    (u128::from(half()) << 64) | u128::from(half())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_an_existing_absolute_folder() {
        let dir = std::env::temp_dir().join(format!("cortex-requests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let canonical = folder_of(dir.to_str().unwrap()).unwrap();
        assert!(Path::new(&canonical).is_absolute());
        assert_eq!(folder_of("relative/path"), Err(INVALID.into()));
        assert_eq!(folder_of(""), Err(INVALID.into()));
        let file = dir.join("file.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(folder_of(file.to_str().unwrap()), Err(INVALID.into()));
        assert_eq!(
            folder_of(dir.join("missing").to_str().unwrap()),
            Err(INVALID.into())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn random_ids_differ_and_are_request_ids() {
        let a = core::new_id(random_u128());
        let b = core::new_id(random_u128());
        assert_ne!(a, b);
        assert!(core::is_request_id(&a));
    }

    #[test]
    fn the_log_never_drops_a_request_still_going() {
        let mut saved = Saved::default();
        let mut running = Record::new(core::new_id(1), Agent::Codex, "", "/w", "x", 0);
        running.state = RunState::Running;
        saved.log.push(running);
        for i in 2..(MAX_LOG as u128 + 5) {
            let mut done = Record::new(core::new_id(i), Agent::Codex, "", "/w", "x", 0);
            done.state = RunState::Done;
            saved.log.push(done);
        }
        trim_log(&mut saved);
        assert_eq!(saved.log.len(), MAX_LOG);
        assert_eq!(saved.log[0].state, RunState::Running);
    }

    #[test]
    fn codex_events_carry_the_request_and_the_thread() {
        let job = Job {
            id: core::new_id(7),
            agent: Agent::Codex,
            model: String::new(),
            folder: "/w".into(),
            prompt: "fix it".into(),
            resume: None,
        };
        assert!(codex_events(&job, None, &Update::Session("t".into())).is_empty());
        let start = codex_events(&job, Some("t"), &Update::Session("t".into()));
        assert_eq!(start.len(), 2);
        assert_eq!(start[1].prompt.as_deref(), Some("fix it"));
        assert!(start
            .iter()
            .all(|e| e.request.as_deref() == Some(job.id.as_str()) && e.agent.as_str() == "codex"));
        let tool = codex_events(
            &job,
            Some("t"),
            &Update::Tool {
                name: "Bash".into(),
                detail: "ls".into(),
            },
        );
        assert_eq!(tool[0].tool_input.as_ref().unwrap()["command"], "ls");
        assert!(codex_events(&job, Some("t"), &Update::Text("x".into())).is_empty());
    }
}
