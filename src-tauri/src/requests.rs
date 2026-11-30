//! Requests asked from the island (#86, ADR 0006). Ferlo starts the agent's
//! own CLI in the folder you chose, writes what you asked to its standard
//! input, follows what it prints and keeps the last 50 in a private file.
//! Only the island's box calls in here (`capabilities/default.json`).
//!
//! Claude Code reaches the island through Ferlo's hooks for the run (each
//! permission a card); Codex, which runs in its own sandbox and cannot ask,
//! through the events it prints, which become the same session events.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cortex_core::requests::{
    self as core, Agent, Chat, ClaudeCatalog, Last, Mode, ModelInfo, Record, Review, ReviewState,
    Reviewer, RunState, Saved, Start, Update, MAX_CHATS, MAX_RUNNING, MAX_WAITING,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{now_ms, AppState};

pub const REQUESTS_EVENT: &str = "cortex://requests";
/// A request ended: the island says so (a green or a red notice).
pub const DONE_EVENT: &str = "cortex://request-done";
/// A request's card waited 9 minutes for nobody: the island says so in amber.
pub const UNANSWERED_EVENT: &str = "cortex://request-unanswered";
/// The mini reviewer found something: the island says so.
pub const REVIEW_EVENT: &str = "cortex://request-review";
/// The reviewer's run, at most: it is killed beyond.
const REVIEW_WAIT: Duration = Duration::from_secs(5 * 60);

const FOLDERS: usize = 8;
/// The newest requests the island gets whole; older messages come shortened,
/// since the view is sent again every few hundred milliseconds while one runs.
const WHOLE: usize = 10;
const SHORT_TEXT: usize = 1500;
/// Every model Codex lists (#219: all of them, you pick).
const CODEX_MODELS: usize = 30;
/// Claude Code's menu answers in a second or two: never waited on beyond.
const CLAUDE_CATALOG_WAIT: Duration = Duration::from_secs(20);
/// The end of what a CLI says on its error output, for the failure's reason.
const STDERR_KEEP: usize = 4096;
/// A longer output line is not one of the events this reads: skipped.
const MAX_LINE: usize = 4 << 20;
/// The saved file read at launch, at most: well above what the log can hold
/// (#225), since a file cut short would lose the trusted folders too.
const MAX_FILE: u64 = 16 << 20;
/// A run is told about at most this often while it works; its end, always.
const EMIT_EVERY: Duration = Duration::from_millis(250);
/// Stopped, an agent gets this long to end before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// The CLI ended: what it started may still hold its output open. Its last
/// lines get this long, and are never waited on beyond.
const DRAIN: Duration = Duration::from_secs(2);

/// Why a request did not start or failed, for the island to word: a code,
/// never an English sentence.
pub const UNTRUSTED: &str = "untrusted";
pub const MISSING_AGENT: &str = "missing-agent";
pub const MISSING_RELAY: &str = "missing-relay";
pub const FOLDER_CHANGED: &str = "folder-changed";
pub const BUSY: &str = "busy";
pub const INVALID: &str = "invalid";
/// The conversation is still answering (#225): one message at a time.
pub const CHAT_BUSY: &str = "chat-busy";
/// Codex's MCP servers could not be listed, so not turned off: no request.
pub const CODEX_MCP: &str = "codex-mcp";
/// Ferlo is quitting: nothing new starts.
pub const CLOSING: &str = "closing";

#[derive(Default)]
pub struct RequestsState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    saved: Saved,
    /// Each request out of the queue, from the moment it leaves it: a stop or
    /// Ferlo quitting reaches it even before its process exists.
    running: HashMap<String, Running>,
    queue: VecDeque<Job>,
    /// Where each agent's CLI is: looked up when the box opens.
    found: HashMap<Agent, Option<PathBuf>>,
    /// Each CLI's own menu, read once (#219); `None` until asked, and asked
    /// again while it came back empty. Claude's menu belongs to the CLI it
    /// came from.
    codex_models: Option<Vec<ModelInfo>>,
    claude_catalog: Option<(PathBuf, Option<ClaudeCatalog>)>,
    last_emit: Option<Instant>,
    /// Ferlo is quitting: nothing new is taken in or started.
    closing: bool,
    /// The runs that answer once (the reviewers, "Explain"): their process,
    /// by the request they review or the explanation.
    once: HashMap<String, u32>,
}

struct Running {
    /// `None` while its process is being started.
    pid: Option<u32>,
    stopped: bool,
}

#[derive(Clone)]
struct Job {
    id: String,
    agent: Agent,
    model: String,
    mode: Mode,
    effort: String,
    ultracode: bool,
    folder: String,
    prompt: String,
    resume: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentView {
    id: &'static str,
    /// Where Ferlo found its CLI; `None`: not installed.
    path: Option<String>,
    /// Its own menu, its default first; empty while it is read.
    models: Vec<ModelInfo>,
    /// Its modes, its default first (#219).
    modes: &'static [Mode],
    /// Claude Code says Ultracode can be turned on.
    ultracode: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RequestsView {
    /// The requests of the conversations shown, newest first.
    records: Vec<Record>,
    /// The last conversations, newest first (#225).
    chats: Vec<Chat>,
    agents: Vec<AgentView>,
    last: Last,
    folders: Vec<String>,
    running: usize,
    reviewer: Reviewer,
}

impl RequestsState {
    pub fn load() -> Self {
        let saved = file_path()
            .ok()
            .and_then(|path| std::fs::File::open(path).ok())
            .and_then(|file| {
                let mut text = String::new();
                file.take(MAX_FILE).read_to_string(&mut text).ok()?;
                Some(core::saved_from_json(&text, now_ms()))
            })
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
            .map(|agent| {
                let path = inner.found.get(&agent).cloned().flatten();
                let (models, ultracode) = match agent {
                    Agent::ClaudeCode => claude_menu(&inner, path.as_deref()),
                    Agent::Codex => (codex_menu(inner.codex_models.as_deref()), false),
                };
                AgentView {
                    id: agent.id(),
                    path: path.map(|p| p.to_string_lossy().into_owned()),
                    models,
                    modes: Mode::all_for(agent),
                    ultracode,
                }
            })
            .collect();
        let chats = core::chats(&inner.saved, MAX_CHATS);
        RequestsView {
            records: inner
                .saved
                .log
                .iter()
                .rev()
                .filter(|r| chats.iter().any(|c| c.id == r.chat_id()))
                .enumerate()
                .map(|(at, r)| {
                    if at < WHOLE {
                        r.clone()
                    } else {
                        r.shortened(SHORT_TEXT)
                    }
                })
                .collect(),
            chats,
            agents,
            last: inner.saved.last.clone(),
            folders: inner.saved.recent_folders(FOLDERS),
            running: inner.running.len(),
            reviewer: inner.saved.reviewer.clone(),
        }
    }
}

/// Claude Code's own menu, when the CLI found now is the one that gave it;
/// else its aliases, as before #219.
fn claude_menu(inner: &Inner, found: Option<&Path>) -> (Vec<ModelInfo>, bool) {
    match &inner.claude_catalog {
        // Its menu, when it gave one: an answer with only its plugins keeps the aliases.
        Some((path, Some(catalog)))
            if Some(path.as_path()) == found && !catalog.models.is_empty() =>
        {
            (catalog.models.clone(), catalog.ultracode)
        }
        _ => {
            let models = std::iter::once("")
                .chain(core::CLAUDE_MODELS)
                .map(|id| {
                    let mut letters = id.chars();
                    let name = letters
                        .next()
                        .map(|first| first.to_uppercase().collect::<String>() + letters.as_str())
                        .unwrap_or_default();
                    ModelInfo {
                        id: id.to_owned(),
                        name,
                        about: String::new(),
                        efforts: Vec::new(),
                    }
                })
                .collect();
            (models, false)
        }
    }
}

/// Codex's default ("") first, with no efforts: which model your settings or
/// the folder's pick is not known here, so its effort stays its own.
fn codex_menu(models: Option<&[ModelInfo]>) -> Vec<ModelInfo> {
    let models = models.unwrap_or_default();
    let default = ModelInfo {
        id: String::new(),
        name: String::new(),
        about: String::new(),
        efforts: Vec::new(),
    };
    std::iter::once(default)
        .chain(models.iter().cloned())
        .collect()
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

/// At launch, off the main thread: the login shell's `PATH` and the CLIs,
/// so the box opens at once.
pub fn warm(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let found = found_now();
        app.state::<RequestsState>().lock().found = found;
    });
}

fn found_now() -> HashMap<Agent, Option<PathBuf>> {
    [Agent::ClaudeCode, Agent::Codex]
        .into_iter()
        .map(|agent| (agent, find(agent)))
        .collect()
}

/// The box opened: find the agents again, read each one's menu of models
/// (Codex's until it comes; Claude Code's once per CLI found). Off the main
/// thread (`async`): a slow login shell must not freeze the island.
#[tauri::command(async)]
pub fn requests_view(app: AppHandle, state: State<'_, RequestsState>) -> RequestsView {
    read_catalogs(&app, &state);
    state.view()
}

/// The agents' menus, read once per CLI found, each on a thread of its own;
/// the island is told when one comes.
fn read_catalogs(app: &AppHandle, state: &RequestsState) {
    let found = found_now();
    let codex = found.get(&Agent::Codex).cloned().flatten();
    let claude = found.get(&Agent::ClaudeCode).cloned().flatten();
    let (read_codex, read_claude) = {
        let mut inner = state.lock();
        inner.found = found;
        let codex_first = inner.codex_models.is_none() && codex.is_some();
        if codex_first {
            inner.codex_models = Some(Vec::new());
        }
        // Asked once per CLI found (while one is read, not again); its
        // aliases meanwhile.
        let claude_new = claude.as_ref().filter(|path| {
            inner
                .claude_catalog
                .as_ref()
                .is_none_or(|(asked, _)| asked != *path)
        });
        if let Some(path) = claude_new {
            inner.claude_catalog = Some((path.clone(), None));
        }
        (codex.filter(|_| codex_first), claude_new.cloned())
    };
    if let Some(codex) = read_codex {
        let app = app.clone();
        std::thread::spawn(move || {
            let models = codex_catalog(&codex);
            // None read: asked again the next time the box opens.
            app.state::<RequestsState>().lock().codex_models =
                (!models.is_empty()).then_some(models);
            emit_view(&app);
        });
    }
    if let Some(claude) = read_claude {
        let app = app.clone();
        std::thread::spawn(move || {
            let catalog = claude_catalog(&claude);
            if catalog.is_none() {
                eprintln!("cortex: Claude Code's models not read; its aliases are listed");
            }
            {
                let state = app.state::<RequestsState>();
                let mut inner = state.lock();
                // Another CLI found meanwhile asked for its own.
                // None read (a busy start, a slow sign-in): asked again
                // the next time the box opens, as Codex's.
                if inner
                    .claude_catalog
                    .as_ref()
                    .is_some_and(|(asked, _)| *asked == claude)
                {
                    inner.claude_catalog = catalog.map(|catalog| (claude, Some(catalog)));
                }
            }
            emit_view(&app);
        });
    }
}

/// What Settings → Skills and plugins knows of the agents (#227).
pub struct KnownExtensions {
    pub claude: Option<cortex_core::extensions::Extensions>,
    pub claude_found: bool,
    /// Its answer is on the way.
    pub claude_pending: bool,
    pub codex_found: bool,
}

/// Claude Code's plugins, skills and subagents, from the answer its models
/// came in; asked for when `ask` and it has not answered (a failed answer is
/// asked again only so, never in a loop). And whether Ferlo found each CLI.
pub fn extensions_now(app: &AppHandle, ask: bool) -> KnownExtensions {
    let state = app.state::<RequestsState>();
    if ask {
        read_catalogs(app, &state);
    }
    let inner = state.lock();
    let claude = inner.found.get(&Agent::ClaudeCode).cloned().flatten();
    let (extensions, pending) = match (&inner.claude_catalog, &claude) {
        (Some((asked, catalog)), Some(found)) if asked == found => (
            catalog.as_ref().map(|c| c.extensions.clone()),
            catalog.is_none(),
        ),
        _ => (None, false),
    };
    KnownExtensions {
        claude: extensions,
        claude_found: claude.is_some(),
        claude_pending: pending,
        codex_found: inner.found.get(&Agent::Codex).is_some_and(Option::is_some),
    }
}

/// Start a request (ADR 0006): only from the island's box, only in a folder
/// you trusted, only with an agent Ferlo found, in a mode of its own (#219).
/// Answers its id, or why not.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn requests_start(
    app: AppHandle,
    agent: String,
    model: String,
    mode: Mode,
    effort: String,
    ultracode: bool,
    folder: String,
    prompt: String,
    resume: Option<String>,
) -> Result<String, String> {
    let agent = Agent::parse(&agent).ok_or(INVALID)?;
    if !core::valid_model(&model) || !core::valid_effort(&effort) || !mode.fits(agent) {
        return Err(INVALID.into());
    }
    // Ultracode is Claude Code's own.
    let ultracode = ultracode && agent == Agent::ClaudeCode;
    let prompt = core::clean_prompt(&prompt).ok_or(INVALID)?;
    let folder = folder_of(&folder)?;
    let path = find(agent);
    let state = app.state::<RequestsState>();
    let id = {
        let mut inner = state.lock();
        if inner.closing {
            return Err(CLOSING.into());
        }
        if !inner.saved.is_trusted(&folder) {
            // The folder as the system resolves it: the one the question shows and trusts.
            return Err(format!("{UNTRUSTED}:{folder}"));
        }
        if inner.queue.len() >= MAX_WAITING {
            return Err(BUSY.into());
        }
        // Only a conversation this log started, with the same agent, there,
        // and not while it still answers.
        let chat = match &resume {
            Some(session) => {
                let chat = inner
                    .saved
                    .chat_of_session(agent, &folder, session)
                    .ok_or(INVALID)?;
                if inner.saved.chat_busy(&chat) {
                    return Err(CHAT_BUSY.into());
                }
                Some(chat)
            }
            None => None,
        };
        if path.is_none() {
            return Err(MISSING_AGENT.into());
        }
        inner.found.insert(agent, path);
        let id = core::new_id(random_u128());
        let mut record = Record::new(id.clone(), agent, &model, &folder, &prompt, now_ms());
        record.reviewer = agent == Agent::ClaudeCode && inner.saved.reviewer.on;
        record.mode = Some(mode);
        record.chat = chat;
        inner.saved.log.push(record);
        inner.saved.trim();
        let last = &mut inner.saved.last;
        last.remember(agent, &model, mode, &effort);
        last.folder = Some(folder.clone());
        inner.saved.note_folder(&folder);
        inner.queue.push_back(Job {
            id: id.clone(),
            agent,
            model,
            mode,
            effort,
            ultracode,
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

/// The mini reviewer's settings (Settings → Agents, and its switch in the box).
#[tauri::command(async)]
pub fn requests_reviewer(state: State<'_, RequestsState>) -> Reviewer {
    state.lock().saved.reviewer.clone()
}

/// Change the mini reviewer: kept as it may be (`Reviewer::clean`). Its
/// switch is not one of what changes here (`requests_reviewer_on`): a copy
/// of the settings older than your last click never turns it back on.
#[tauri::command(async)]
pub fn requests_set_reviewer(app: AppHandle, reviewer: Reviewer) -> Reviewer {
    let kept = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        let on = inner.saved.reviewer.on;
        inner.saved.reviewer = Reviewer { on, ..reviewer }.clean();
        persist(&inner.saved);
        inner.saved.reviewer.clone()
    };
    emit_view(&app);
    kept
}

/// The mini reviewer's switch, in the box or in Settings.
#[tauri::command(async)]
pub fn requests_reviewer_on(app: AppHandle, on: bool) -> Reviewer {
    let kept = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        inner.saved.reviewer.on = on;
        persist(&inner.saved);
        inner.saved.reviewer.clone()
    };
    emit_view(&app);
    kept
}

/// Your name for a conversation (#225); an empty one gives it back its first
/// message.
#[tauri::command(async)]
pub fn requests_rename(app: AppHandle, chat: String, name: String) -> bool {
    let renamed = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        let renamed = core::is_request_id(&chat) && inner.saved.rename(&chat, &name);
        if renamed {
            persist(&inner.saved);
        }
        renamed
    };
    if renamed {
        emit_view(&app);
    }
    renamed
}

/// "Ignore" on a review: the island no longer shows it.
#[tauri::command(async)]
pub fn requests_dismiss_review(app: AppHandle, id: String) -> bool {
    let dismissed = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        let review = inner
            .saved
            .log
            .iter_mut()
            .find(|r| r.id == id)
            .and_then(|r| r.review.as_mut());
        match review {
            Some(review) => {
                review.dismissed = true;
                persist(&inner.saved);
                true
            }
            None => false,
        }
    };
    if dismissed {
        emit_view(&app);
    }
    dismissed
}

/// "Choose…": the system's folder picker. `None` when you cancel it. It
/// waits on a thread of its own while the picker is open, never on the
/// runtime that serves the agents' socket.
#[tauri::command]
pub async fn requests_pick_folder(app: AppHandle) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        let picked = app.dialog().file().blocking_pick_folder()?;
        let path = picked.into_path().ok()?;
        folder_of(&path.to_string_lossy()).ok()
    })
    .await
    .ok()
    .flatten()
}

/// "Trust this folder?" answered yes: requests may run there from now on.
/// The folder shown is the one trusted: one that now resolves elsewhere (a
/// link swapped meanwhile) is refused, not trusted where it points.
#[tauri::command(async)]
pub fn requests_trust(state: State<'_, RequestsState>, folder: String) -> Result<String, String> {
    if folder_of(&folder)? != folder {
        return Err(FOLDER_CHANGED.into());
    }
    let mut inner = state.lock();
    inner.saved.trust(&folder);
    persist(&inner.saved);
    Ok(folder)
}

/// Stop a request: one waiting its turn goes; a running one is asked to end,
/// and killed if it has not after a few seconds; one being started is
/// killed as soon as it exists.
#[tauri::command(async)]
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
        emit_done(&app, &id);
        return true;
    }
    let Some(running) = inner.running.get_mut(&id) else {
        return false;
    };
    running.stopped = true;
    let Some(pid) = running.pid else {
        return true;
    };
    drop(inner);
    kill_tree(pid, false);
    // The whole group, even once its leader is gone: what it started may not
    // have ended. A process group's id is not reused while the group lives.
    std::thread::spawn(move || {
        std::thread::sleep(STOP_GRACE);
        kill_tree(pid, true);
    });
    true
}

/// Ferlo is closing: every request ends with it (ADR 0006), the ones being
/// started too.
pub fn stop_all(app: &AppHandle) {
    let state = app.state::<RequestsState>();
    let mut inner = state.lock();
    inner.closing = true;
    for pid in inner.once.values() {
        kill_tree(*pid, true);
    }
    for running in inner.running.values_mut() {
        running.stopped = true;
        if let Some(pid) = running.pid {
            kill_tree(pid, true);
        }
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
/// a "no" (Claude's own result counts the refusal), and the island says so.
pub fn unanswered(app: &AppHandle, id: &str) {
    let state = app.state::<RequestsState>();
    {
        let mut inner = state.lock();
        let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == id) else {
            return;
        };
        record.unanswered = record.unanswered.saturating_add(1);
        persist(&inner.saved);
    }
    let _ = app.emit(UNANSWERED_EVENT, id);
    emit_view(app);
}

/// Start what waits, while fewer than [`MAX_RUNNING`] run. A request is
/// counted as running from the moment it leaves the queue.
fn pump(app: &AppHandle) {
    loop {
        let job = {
            let state = app.state::<RequestsState>();
            let mut inner = state.lock();
            if inner.closing || inner.running.len() >= MAX_RUNNING {
                return;
            }
            let Some(job) = inner.queue.pop_front() else {
                return;
            };
            inner.running.insert(
                job.id.clone(),
                Running {
                    pid: None,
                    stopped: false,
                },
            );
            job
        };
        spawn(app, job);
    }
}

fn spawn(app: &AppHandle, job: Job) {
    let state = app.state::<RequestsState>();
    let (path, stopped) = {
        let inner = state.lock();
        let stopped = inner.closing || inner.running.get(&job.id).is_none_or(|r| r.stopped);
        (inner.found.get(&job.agent).cloned().flatten(), stopped)
    };
    let started = match path {
        // Stopped, or Ferlo quitting, before it started: it never does.
        _ if stopped => Err(String::new()),
        None => Err(MISSING_AGENT.to_owned()),
        // The folder you trusted, still: not another one a link now points at.
        Some(_) if folder_of(&job.folder).as_deref() != Ok(job.folder.as_str()) => {
            Err(FOLDER_CHANGED.to_owned())
        }
        Some(path) => start_process(&path, &job),
    };
    let mut child = match started {
        Ok(child) => child,
        Err(error) => {
            let mut inner = state.lock();
            let stopped = inner.running.remove(&job.id).is_some_and(|r| r.stopped);
            if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
                let never_started = error.is_empty();
                if !stopped && !never_started {
                    record.error = Some(error);
                }
                record.finish(now_ms(), stopped || never_started, "");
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
        let closing = inner.closing;
        let stopped = match inner.running.get_mut(&job.id) {
            Some(running) => {
                running.pid = Some(child.id());
                running.stopped || closing
            }
            None => true,
        };
        if stopped {
            // Stopped while it started: it ends now, and is told as stopped.
            kill_tree(child.id(), true);
        } else if let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            record.state = RunState::Running;
            if let Some(session) = &job.resume {
                record.session = Some(session.clone());
            }
        }
    }
    emit_view(app);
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
        let reader = stdout.map(|pipe| {
            let app = app.clone();
            let job = job.clone();
            std::thread::spawn(move || follow(&app, &job, pipe))
        });
        let _ = child.wait();
        let said = errors
            .and_then(|t| join_within(t, DRAIN))
            .unwrap_or_default();
        if let Some(reader) = reader {
            join_within(reader, DRAIN);
        }
        finish(&app, &job, &said);
    });
}

/// Every output line, through the agent's reader, into the record.
fn follow(app: &AppHandle, job: &Job, pipe: impl Read) {
    let mut reader = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return,
            // Too long to be an event: the rest of it is skipped unread.
            Ok(_) if line.len() > MAX_LINE => {
                if line.last() != Some(&b'\n') && !skip_line(&mut reader) {
                    return;
                }
            }
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let updates = match job.agent {
                    Agent::ClaudeCode => core::read_claude(text.trim()),
                    Agent::Codex => core::read_codex(text.trim()),
                };
                if !updates.is_empty() {
                    on_updates(app, job, &updates);
                }
            }
        }
    }
}

/// Consume up to the next line break, keeping nothing. `false` at the end.
fn skip_line(reader: &mut impl BufRead) -> bool {
    loop {
        let (found, used) = match reader.fill_buf() {
            Ok([]) | Err(_) => return false,
            Ok(buf) => match buf.iter().position(|b| *b == b'\n') {
                Some(at) => (true, at + 1),
                None => (false, buf.len()),
            },
        };
        reader.consume(used);
        if found {
            return true;
        }
    }
}

/// The thread's result if it ends within `wait`; else it is left behind.
pub(crate) fn join_within<T>(handle: JoinHandle<T>, wait: Duration) -> Option<T> {
    let started = Instant::now();
    while !handle.is_finished() {
        if started.elapsed() >= wait {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    handle.join().ok()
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
                return Err(MISSING_RELAY.into());
            }
            let settings = cortex_core::hooks::request_settings(
                &relay.to_string_lossy(),
                &job.id,
                job.ultracode,
            )
            .to_string();
            core::claude_args(&job.model, job.mode, &job.effort, start, &settings)
        }
        Agent::Codex => {
            // Listed where it will run: a server the folder's own settings
            // add must be turned off too.
            let mcp = run_quiet(
                path,
                &["mcp", "list", "--json"],
                Path::new(&job.folder),
                None,
                Duration::from_secs(10),
            )
            .and_then(|list| core::codex_mcp_servers(&list))
            .ok_or(CODEX_MCP)?;
            core::codex_args(&job.model, job.mode, &job.effort, &job.folder, start, &mcp)
        }
    };
    let mut command = Command::new(path);
    command
        .args(args)
        .current_dir(&job.folder)
        .env(core::ENV_VAR, &job.id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.env("PATH", agent_path());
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
/// island as session events. A request already over takes nothing more.
fn on_updates(app: &AppHandle, job: &Job, updates: &[Update]) {
    let state = app.state::<RequestsState>();
    let (emit, island) = {
        let mut inner = state.lock();
        let Some(record) = inner.saved.log.iter_mut().find(|r| r.id == job.id) else {
            return;
        };
        if record.state.is_over() {
            return;
        }
        let mut events = Vec::new();
        for update in updates {
            record.apply(update);
            if job.agent == Agent::Codex {
                events.extend(core::codex_events(
                    &job.id,
                    &job.folder,
                    &job.prompt,
                    record.session.as_deref(),
                    update,
                ));
            }
        }
        // Under the same lock as the record: a late line never brings a
        // session back after its request ended. AppState never waits on this
        // lock, so the order is safe.
        let board = app.state::<AppState>();
        for event in &events {
            board.apply_event(event);
        }
        let telling = updates.iter().any(|u| {
            matches!(
                u,
                Update::Result { .. } | Update::Error(_) | Update::Session(_)
            )
        });
        (
            telling || inner.last_emit.is_none_or(|at| at.elapsed() >= EMIT_EVERY),
            !events.is_empty(),
        )
    };
    if island {
        crate::server::emit_state(app);
    }
    if emit {
        emit_view(app);
    }
}

fn finish(app: &AppHandle, job: &Job, said: &str) {
    let state = app.state::<RequestsState>();
    let (session, review) = {
        let mut inner = state.lock();
        let stopped = inner.running.remove(&job.id).is_some_and(|r| r.stopped);
        let closing = inner.closing;
        let (session, review) = match inner.saved.log.iter_mut().find(|r| r.id == job.id) {
            Some(record) => {
                record.finish(now_ms(), stopped, said);
                let review = !closing && record.wants_review();
                if review {
                    record.review = Some(Review {
                        state: ReviewState::Running,
                        points: Vec::new(),
                        error: None,
                        dismissed: false,
                    });
                }
                let review = review.then(|| record.clone());
                // Kept for the reviewer only: memory, not the log.
                record.changes = String::new();
                (record.session.clone(), review)
            }
            None => (None, None),
        };
        persist(&inner.saved);
        (session, review)
    };
    if let Some(record) = review {
        start_review(app, record);
    }
    let board = app.state::<AppState>();
    board.close_request(&job.id);
    if let Some(event) = session.and_then(|s| core::session_end(job.agent, &s)) {
        board.apply_event(&event);
        crate::server::emit_state(app);
    }
    emit_view(app);
    emit_done(app, &job.id);
    pump(app);
}

/// The mini reviewer (ADR 0006, 12): a second, read-only `claude -p` in the
/// request's folder, handed what changed. Its points land in the record.
fn start_review(app: &AppHandle, record: Record) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<RequestsState>();
        let (claude, reviewer) = {
            let inner = state.lock();
            (
                inner.found.get(&Agent::ClaudeCode).cloned().flatten(),
                inner.saved.reviewer.clone(),
            )
        };
        let portuguese = crate::language::current(&crate::prefs::load()) == "pt";
        let outcome = match claude {
            None => Err(MISSING_AGENT.to_owned()),
            Some(claude) => {
                let prompt = core::reviewer_prompt(
                    &reviewer,
                    &record.prompt,
                    &record.files,
                    &record.changes,
                    portuguese,
                    &format!("{:032x}", random_u128()),
                );
                let model = core::reviewer_model(&reviewer, &record.model);
                run_review(
                    &app,
                    &claude,
                    &record,
                    &core::reviewer_args(&model),
                    &prompt,
                )
            }
        };
        {
            let mut inner = state.lock();
            if let Some(review) = inner
                .saved
                .log
                .iter_mut()
                .find(|r| r.id == record.id)
                .and_then(|r| r.review.as_mut())
            {
                match outcome {
                    Ok(points) => {
                        review.state = ReviewState::Done;
                        review.points = points;
                    }
                    Err(error) => {
                        review.state = ReviewState::Failed;
                        review.error = Some(error);
                    }
                }
            }
            persist(&inner.saved);
        }
        emit_view(&app);
        let reviewed = state
            .lock()
            .saved
            .log
            .iter()
            .find(|r| r.id == record.id)
            .cloned();
        if let Some(reviewed) = reviewed {
            let _ = app.emit(REVIEW_EVENT, reviewed);
        }
    });
}

/// The reviewer's process: what it answers, within [`REVIEW_WAIT`].
fn run_review(
    app: &AppHandle,
    claude: &Path,
    record: &Record,
    args: &[String],
    prompt: &str,
) -> Result<Vec<core::Point>, String> {
    if folder_of(&record.folder).as_deref() != Ok(record.folder.as_str()) {
        return Err(FOLDER_CHANGED.into());
    }
    let folder = Path::new(&record.folder);
    let (output, said) = run_once(app, &record.id, claude, folder, args, prompt, REVIEW_WAIT)?;
    core::read_review(&output).map_err(|error| or_said(error, &said))
}

/// A `claude -p` that answers once (the reviewer, "Explain"): started under
/// the lock, so Ferlo quitting either comes first, and it never starts, or
/// finds its process to stop; killed beyond `wait`. Answers what it printed
/// (capped) and the end of what it said on its error output.
pub(crate) fn run_once(
    app: &AppHandle,
    key: &str,
    program: &Path,
    folder: &Path,
    args: &[String],
    prompt: &str,
    wait: Duration,
) -> Result<(String, String), String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .env("PATH", agent_path())
        .env_remove(core::ENV_VAR)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    crate::github::no_console(&mut command);
    let state = app.state::<RequestsState>();
    let mut child = {
        let mut inner = state.lock();
        if inner.closing {
            return Err(CLOSING.into());
        }
        let child = command.spawn().map_err(|e| e.to_string())?;
        inner.once.insert(key.to_owned(), child.id());
        child
    };
    if let Some(mut stdin) = child.stdin.take() {
        let prompt = prompt.to_owned();
        std::thread::spawn(move || {
            let _ = stdin.write_all(prompt.as_bytes());
        });
    }
    let reader = child.stdout.take().map(|pipe| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.take(4 << 20).read_to_string(&mut text);
            text
        })
    });
    let errors = child
        .stderr
        .take()
        .map(|pipe| std::thread::spawn(move || tail(pipe)));
    let started = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(_)) => break Ok(()),
            Ok(None) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(200));
            }
            _ => {
                kill_tree(child.id(), true);
                let _ = child.wait();
                break Err("timeout".to_owned());
            }
        }
    };
    let closing = {
        let mut inner = state.lock();
        inner.once.remove(key);
        inner.closing
    };
    ended?;
    // Killed by Ferlo quitting: that, not what it managed to print.
    if closing {
        return Err(CLOSING.into());
    }
    let output = reader
        .and_then(|r| join_within(r, DRAIN))
        .unwrap_or_default();
    let said = errors
        .and_then(|t| join_within(t, DRAIN))
        .unwrap_or_default();
    Ok((output, said))
}

/// A reader found no answer: the CLI's own last words, when it said any.
pub(crate) fn or_said(error: String, said: &str) -> String {
    if error != "no answer" {
        return error;
    }
    said.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map_or(error, |l| l.trim().chars().take(300).collect())
}

/// Where Claude Code is: as found when the box last opened, else looked up
/// again (installed since, or moved).
pub(crate) fn claude_path(app: &AppHandle) -> Option<PathBuf> {
    let state = app.state::<RequestsState>();
    let found = state
        .lock()
        .found
        .get(&Agent::ClaudeCode)
        .cloned()
        .flatten();
    if let Some(path) = found.filter(|p| is_executable(p)) {
        return Some(path);
    }
    let path = find(Agent::ClaudeCode);
    state.lock().found.insert(Agent::ClaudeCode, path.clone());
    path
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
fn agent_path() -> std::ffi::OsString {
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

/// Where the agent's CLI is: your `PATH` (the login shell's too, absolute
/// entries only: never the folder Ferlo happens to run in), the usual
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

fn is_executable(path: &Path) -> bool {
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

/// The models Codex lists, read once (`codex debug models`, 10 s at most).
fn codex_catalog(codex: &Path) -> Vec<ModelInfo> {
    run_quiet(
        codex,
        &["debug", "models"],
        &std::env::temp_dir(),
        None,
        Duration::from_secs(10),
    )
    .map(|text| core::codex_models(&text, CODEX_MODELS))
    .unwrap_or_default()
}

/// Claude Code's own menu (#219), asked on its control channel, in the
/// system's temporary folder: no folder's settings take part.
fn claude_catalog(claude: &Path) -> Option<ClaudeCatalog> {
    let args = core::claude_catalog_args();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run_quiet(
        claude,
        &args,
        &std::env::temp_dir(),
        Some(core::CLAUDE_CATALOG_ASK),
        CLAUDE_CATALOG_WAIT,
    )
    .and_then(|text| core::claude_catalog(&text))
}

/// What a CLI prints for `args` in `dir`, if it ends well within `wait` (it
/// is killed otherwise), with `input` on its standard input, or nothing.
fn run_quiet(
    program: &Path,
    args: &[&str],
    dir: &Path,
    input: Option<&'static str>,
    wait: Duration,
) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(dir)
        .env("PATH", agent_path())
        .env_remove(core::ENV_VAR)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Dev aid, as for a request: the agent's own home (its sign-in).
    #[cfg(debug_assertions)]
    if let Some(home) = std::env::var_os("CORTEX_DEV_AGENT_HOME") {
        command.env("HOME", home);
    }
    crate::github::no_console(&mut command);
    let mut child = command.spawn().ok()?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        // Its own thread, closed once written: the CLI ends at its end.
        std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
    }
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
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return None,
            Ok(None) if started.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.and_then(|r| join_within(r, DRAIN))
}

/// 128 bits that cannot be guessed, without a crate: the standard library's
/// hasher keys come from the system's random source.
pub(crate) fn random_u128() -> u128 {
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

/// Dev aid: `CORTEX_DEV_ASK="agent|folder|what to ask"` trusts the folder
/// and asks, a few seconds after launch (debug builds only).
#[cfg(debug_assertions)]
pub fn dev_ask(app: &AppHandle) {
    let Ok(spec) = std::env::var("CORTEX_DEV_ASK") else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let mut parts = spec.splitn(3, '|');
        let (Some(agent), Some(folder), Some(prompt)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let trusted = requests_trust(app.state::<RequestsState>(), folder.to_owned());
        let mode = Agent::parse(agent).map_or(Mode::Manual, Mode::default_for);
        let started = trusted.and_then(|folder| {
            requests_start(
                app.clone(),
                agent.to_owned(),
                String::new(),
                mode,
                String::new(),
                false,
                folder,
                prompt.to_owned(),
                None,
            )
        });
        eprintln!("cortex: dev ask: {started:?}");
    });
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
    fn a_line_too_long_is_skipped_and_the_next_one_still_read() {
        let long = "x".repeat(64);
        let input = format!("{long}\nnext\n");
        let mut reader = BufReader::with_capacity(8, input.as_bytes());
        // As `follow` does after reading the first bytes of the long line.
        let mut start = vec![0; 9];
        reader.read_exact(&mut start).unwrap();
        assert!(skip_line(&mut reader));
        let mut next = String::new();
        reader.read_line(&mut next).unwrap();
        assert_eq!(next, "next\n");
        assert!(!skip_line(&mut BufReader::new(&b"no break"[..])));
    }

    #[test]
    fn a_thread_still_running_is_left_behind() {
        let quick = std::thread::spawn(|| 7);
        assert_eq!(join_within(quick, Duration::from_secs(1)), Some(7));
        let slow = std::thread::spawn(|| std::thread::sleep(Duration::from_secs(2)));
        let started = Instant::now();
        assert_eq!(join_within(slow, Duration::from_millis(100)), None);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
