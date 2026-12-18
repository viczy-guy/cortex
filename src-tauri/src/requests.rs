//! Requests asked from the island (#86, ADR 0006). Ferlo starts the agent's
//! own CLI in the folder you chose, writes what you asked to its standard
//! input, follows what it prints and keeps the last 50 in a private file.
//! Only the island's box calls in here (`capabilities/default.json`).
//!
//! Claude Code reaches the island through Ferlo's hooks for the run (each
//! permission a card); Codex, which runs in its own sandbox and cannot ask,
//! through the events it prints, which become the same session events.

use std::collections::{HashMap, HashSet, VecDeque};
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

mod catalogs;
mod locate;
mod review;
mod run;

pub use catalogs::*;
pub(crate) use locate::*;
pub(crate) use review::*;
pub(crate) use run::*;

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
#[cfg(unix)]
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
/// What a run that analyses a pull request is kept by (`analysis.rs`).
pub(crate) const ANALYSIS_KEY: &str = "analysis:";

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

    /// A conversation of the island runs or waits its turn: a restart would
    /// stop it (#265).
    pub fn busy(&self) -> bool {
        let inner = self.lock();
        !inner.running.is_empty() || !inner.queue.is_empty()
    }

    /// Everything of the island's a restart would cut, by id: its
    /// conversations, running or waiting their turn, the review of one that
    /// just ended (marked before its process starts) and "Explain". An update
    /// waits for none to be left, and is never started over a new one (#265).
    /// Not an analysis of a pull request: nobody asked for it, and it runs
    /// again by itself.
    pub fn live(&self) -> HashSet<String> {
        let inner = self.lock();
        let reviews = inner.saved.log.iter().filter(|r| {
            r.review
                .as_ref()
                .is_some_and(|v| v.state == ReviewState::Running)
        });
        inner
            .running
            .keys()
            .cloned()
            .chain(inner.queue.iter().map(|job| job.id.clone()))
            .chain(
                inner
                    .once
                    .keys()
                    .filter(|key| !key.starts_with(ANALYSIS_KEY))
                    .cloned(),
            )
            .chain(reviews.map(|r| r.id.clone()))
            .collect()
    }

    pub(crate) fn reviewer(&self) -> Reviewer {
        self.lock().saved.reviewer.clone()
    }

    /// The agents' own ids of the conversations asked from the island (#262).
    pub fn own_sessions(&self) -> HashSet<String> {
        self.lock()
            .saved
            .log
            .iter()
            .filter_map(|r| r.session.clone())
            .collect()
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

/// The box opened: find the agents again, read each one's menu of models
/// (Codex's until it comes; Claude Code's once per CLI found). Off the main
/// thread (`async`): a slow login shell must not freeze the island.
#[tauri::command(async)]
pub fn requests_view(app: AppHandle, state: State<'_, RequestsState>) -> RequestsView {
    read_catalogs(&app, &state);
    state.view()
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
        // Nor while an update installs: the restart would cut it unasked (#265).
        if inner.closing || app.state::<crate::updates::UpdateState>().installing() {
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
    state.reviewer()
}

/// Change the mini reviewer: kept as it may be (`Reviewer::clean`). Its
/// switches are not among what changes here (`requests_reviewer_on`,
/// `analysis_turn`): a copy of the settings older than your last click never
/// turns one back on.
#[tauri::command(async)]
pub fn requests_set_reviewer(app: AppHandle, reviewer: Reviewer) -> Reviewer {
    let kept = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        let Reviewer { on, pulls, .. } = inner.saved.reviewer;
        inner.saved.reviewer = Reviewer {
            on,
            pulls,
            ..reviewer
        }
        .clean();
        persist(&inner.saved);
        inner.saved.reviewer.clone()
    };
    emit_view(&app);
    kept
}

/// The mini reviewer's switch, in the box or in Settings.
#[tauri::command(async)]
pub fn requests_reviewer_on(app: AppHandle, on: bool) -> Reviewer {
    set_reviewer(&app, |reviewer| reviewer.on = on)
}

/// Whether it reads the pull requests that ask for your review (#305):
/// `analysis_turn` does the rest.
pub(crate) fn set_pulls(app: &AppHandle, on: bool) -> Reviewer {
    set_reviewer(app, |reviewer| reviewer.pulls = Some(on))
}

fn set_reviewer(app: &AppHandle, change: impl FnOnce(&mut Reviewer)) -> Reviewer {
    let kept = {
        let state = app.state::<RequestsState>();
        let mut inner = state.lock();
        change(&mut inner.saved.reviewer);
        persist(&inner.saved);
        inner.saved.reviewer.clone()
    };
    emit_view(app);
    kept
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
    // Windows: the first kill was already forced, with the tree, and a PID
    // reaped since may be someone else's by now.
    #[cfg(unix)]
    std::thread::spawn(move || {
        std::thread::sleep(STOP_GRACE);
        kill_tree(pid, true);
    });
    true
}

/// An update installed and Ferlo restarts in a moment (#265): nothing of
/// the island's starts any more, not what waits its turn, not a review.
pub fn closing(app: &AppHandle) {
    app.state::<RequestsState>().lock().closing = true;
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

    #[cfg(unix)]
    #[test]
    fn a_login_shell_that_hangs_or_leaves_something_running_does_not_hold_ferlo() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ferlo-login-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shell = |name: &str, body: &str| {
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            path.to_str().unwrap().to_owned()
        };
        let limit = Duration::from_secs(3);
        // It answered; what it started keeps the output open for longer.
        let started = Instant::now();
        let left = shell("left", "sleep 6 &\nprintf %s /a/bin:/b/bin");
        assert_eq!(
            locate::path_from(&left, limit).as_deref(),
            Some("/a/bin:/b/bin")
        );
        assert!(started.elapsed() < limit, "{:?}", started.elapsed());
        let hung = shell("hung", "exec sleep 6");
        assert_eq!(locate::path_from(&hung, Duration::from_millis(200)), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_update_waits_for_a_review_marked_before_its_process_starts() {
        let state = RequestsState {
            inner: Mutex::new(Inner::default()),
        };
        assert!(!state.busy() && state.live().is_empty());
        let mut record = Record::new("r1".into(), Agent::ClaudeCode, "", "/tmp", "hi", 1);
        record.review = Some(Review {
            state: ReviewState::Running,
            points: Vec::new(),
            error: None,
            dismissed: false,
        });
        state.lock().saved.log.push(record);
        // Its conversation ended: nothing to ask about, but an update still waits.
        assert!(!state.busy());
        assert_eq!(state.live(), HashSet::from(["r1".to_string()]));
        // Its process started: the same id, so an update that accepted the
        // conversation accepts its review too.
        state.lock().saved.log[0].review = None;
        state.lock().once.insert("r1".into(), 7);
        assert_eq!(state.live(), HashSet::from(["r1".to_string()]));
        state.lock().once.insert("explain:n".into(), 8);
        assert_eq!(state.live().len(), 2);
        state.lock().once.clear();
        assert!(state.live().is_empty());
    }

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

    #[cfg(windows)]
    #[test]
    fn a_folder_windows_would_read_as_another_is_refused() {
        let dir = std::env::temp_dir().join(format!("cortex-dots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Only a `\\?\` path names it: plain, Windows drops its dot and finds the file.
        let dotted = std::fs::canonicalize(&dir).unwrap().join("setup.");
        std::fs::create_dir(&dotted).unwrap();
        std::fs::write(dir.join("setup"), "x").unwrap();
        assert_eq!(folder_of(dotted.to_str().unwrap()), Err(INVALID.into()));
        let _ = std::fs::remove_dir(&dotted);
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
