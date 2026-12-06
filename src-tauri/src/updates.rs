//! Opt-in, signed self-update (ADR 0004). All of it runs here in Rust: the
//! web views get no updater permission, only these commands.
use crate::{prefs, requests::RequestsState, state::AppState};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};
use tokio::sync::Notify;

pub const UPDATES_EVENT: &str = "cortex://updates";
/// Updating now would stop the island's conversations, or close its
/// Terminal: the island asks first, whichever window was clicked (#265).
pub const UPDATE_ASK_EVENT: &str = "cortex://update-ask";
/// While it waits for them, how often it looks whether they ended.
const WAIT_EVERY: Duration = Duration::from_secs(1);
/// The install's refusals, which the update screen words (#265): something
/// of the island's started while it showed, or a card waits for an answer.
pub const STARTED: &str = "started";
pub const CARDS: &str = "cards";
/// Installed, the update screen's car speeds off before Ferlo restarts (#265).
const CAR_LEAVES: Duration = Duration::from_millis(1250);
// shortcut: every minute while the maintainer tests releases (24/11/2026);
// back to 6 hours when the testing phase ends (#158).
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// A package that failed to download or verify waits the old pace: a broken
/// release must not be downloaded every minute (82 MB for the AppImage).
const CHECK_AFTER_BAD_PACKAGE: Duration = Duration::from_secs(6 * 60 * 60);
/// A check that hangs (a connection dropped mid-request) would stop every
/// later check until a restart: the plugin's request has no time limit.
const CHECK_TIMEOUT: Duration = Duration::from_secs(60);
/// A download that stalls must not hold the checker (and its buffer) forever.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// The largest package Cortex takes: the Linux AppImage is ~82 MB (#72).
const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
/// The verified package waits for the click here, in the data folder, not
/// in memory: days of an 82 MB buffer otherwise (#72).
const PACKAGE_FILE: &str = "update-package";

#[derive(Clone, Serialize)]
pub struct UpdateStatus {
    /// `None` until the user answers the first-run question.
    pub enabled: Option<bool>,
    /// "unsupported" | "off" | "idle" | "checking" | "downloading" | "ready" | "error"
    pub state: &'static str,
    /// The new version, while it downloads and once it is ready.
    pub version: Option<String>,
    pub message: Option<String>,
    /// "When they finish" (#265): the update starts by itself once the
    /// island's conversations end; its × gives up.
    pub waiting: bool,
}

struct Inner {
    status: UpdateStatus,
    /// The update found and its verified package, saved to disk (#72).
    ready: Option<(Update, PathBuf)>,
    /// Bumped on every toggle, so a check started before it is discarded.
    revision: u64,
    /// The user clicked **Update and restart**: only then may the update
    /// screen install (the welcome screen shares its window and rights).
    armed: Option<Accepted>,
    /// An install runs: nothing checks, installs or restarts meanwhile.
    installing: bool,
    /// Bumped by every "When they finish" and its ×: one wait looks at a time.
    wait_turn: u64,
    /// The last install that failed, for "Report the problem" (#265).
    failure: Option<UpdateFailure>,
}

/// An install that failed: the versions and Rust's message (#265).
#[derive(Clone, Serialize)]
pub struct UpdateFailure {
    from: String,
    to: Option<String>,
    message: String,
}

/// What a restart would cut when the update started, which its click (or
/// the end of its wait) accepted: anything new since is not cut unasked
/// (#265).
#[derive(Clone)]
struct Accepted {
    /// [`RequestsState::live`] then.
    runs: HashSet<String>,
    /// [`crate::terminal::shells`] then.
    shells: HashSet<u64>,
}

impl Inner {
    fn emit(&self, app: &AppHandle) {
        let _ = app.emit(UPDATES_EVENT, &self.status);
    }
}

pub struct UpdateState {
    inner: Mutex<Inner>,
    wake: Notify,
}

/// Only an installed app updates itself: not `tauri dev`, and not a `.deb` or
/// `.rpm`, which belong to the package manager.
fn supported() -> bool {
    use tauri::utils::{config::BundleType, platform::bundle_type};
    if cfg!(target_os = "macos") {
        // macOS binaries are not tagged with their bundle type: require an app bundle.
        std::env::current_exe().is_ok_and(|exe| {
            exe.parent()
                .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
        })
    } else {
        // The bundler tags the binary; `tauri dev` leaves it untagged.
        matches!(
            bundle_type(),
            Some(BundleType::AppImage | BundleType::Msi | BundleType::Nsis)
        )
    }
}

impl UpdateState {
    pub fn new(enabled: Option<bool>) -> Self {
        let state = match (supported(), enabled) {
            (false, _) => "unsupported",
            (true, Some(true)) => "idle",
            (true, _) => "off",
        };
        Self {
            inner: Mutex::new(Inner {
                status: UpdateStatus {
                    enabled,
                    state,
                    version: None,
                    message: None,
                    waiting: false,
                },
                ready: None,
                revision: 0,
                armed: None,
                installing: false,
                wait_turn: 0,
                failure: None,
            }),
            wake: Notify::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("updates mutex poisoned")
    }

    /// The update screen closed, however (its window destroyed): installing
    /// needs a new click.
    pub fn disarm(&self) {
        self.lock().armed = None;
    }

    /// A restart now could leave the app half replaced: asked by the macOS
    /// island recovery (#115). And nothing new of the island's starts, or
    /// the restart would cut it unasked (#265): asked under the lock that
    /// starts it, so what started first is in what the install looked at.
    pub fn installing(&self) -> bool {
        self.lock().installing
    }
}

#[tauri::command]
pub fn updates_status(state: State<'_, UpdateState>) -> UpdateStatus {
    state.lock().status.clone()
}

/// The answer to the first-run question, or the switch in Settings.
#[tauri::command]
pub fn updates_set_enabled(
    app: AppHandle,
    enabled: bool,
    state: State<'_, UpdateState>,
) -> Result<(), String> {
    let mut inner = state.lock();
    prefs::update(|p| p.updates = Some(enabled))?;
    inner.revision += 1;
    inner.ready = None;
    // A running install owns the file, and removes it once it is done.
    if !inner.installing {
        forget_package();
    }
    inner.armed = None;
    let status = &mut inner.status;
    status.enabled = Some(enabled);
    status.waiting = false;
    if status.state != "unsupported" {
        status.state = if enabled { "idle" } else { "off" };
        status.version = None;
        status.message = None;
    }
    inner.emit(&app);
    state.wake.notify_one();
    Ok(())
}

/// Never over a card: restarting would drop the agent's waiting request.
fn no_cards(board: &AppState) -> Result<(), String> {
    if board.snapshot().approvals.is_empty() {
        Ok(())
    } else {
        Err("Answer the waiting cards first.".into())
    }
}

/// The user clicked **Update and restart** (or the island's "↑ 0.12.1"):
/// show the update screen, which then installs (#127). With the island's
/// conversations running or its Terminal open, the island asks first
/// (#265); `now` is its "Update now". Async: a window made in a sync
/// command deadlocks on Windows.
#[tauri::command]
pub async fn updates_start(
    app: AppHandle,
    now: bool,
    state: State<'_, UpdateState>,
    board: State<'_, AppState>,
    requests: State<'_, RequestsState>,
) -> Result<(), String> {
    no_cards(&board)?;
    let accepted = Accepted {
        runs: requests.live(),
        shells: crate::terminal::shells(&app),
    };
    if !now && (requests.busy() || !accepted.shells.is_empty()) {
        app.emit_to("island", UPDATE_ASK_EVENT, ())
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    start(&app, &state, None, accepted)
}

/// Arms and opens the update screen, with what the restart may cut; from a
/// wait, only if that wait still stands: its × may come between the look
/// and this.
fn start(
    app: &AppHandle,
    state: &UpdateState,
    wait: Option<u64>,
    accepted: Accepted,
) -> Result<(), String> {
    {
        let mut inner = state.lock();
        if wait.is_some_and(|turn| turn != inner.wait_turn || !inner.status.waiting) {
            return Ok(());
        }
        // Its screen is up already.
        if inner.installing {
            return Ok(());
        }
        if inner.ready.is_none() {
            return Err("No update is ready.".into());
        }
        inner.armed = Some(accepted);
        // Started: nothing waits for the conversations anymore.
        if inner.status.waiting {
            inner.status.waiting = false;
            inner.wait_turn += 1;
            inner.emit(app);
        }
    }
    crate::windows::open_splash(app, Some("mode=updating"))
}

/// "When they finish" (`on`), or its × (#265). The wait ends with the
/// update: once nothing of the island's runs (its conversations, their
/// reviews, "Explain") and no card waits, the update screen opens by
/// itself; it never takes the keyboard. The island's Terminal does not
/// count: it closes with the restart, as the question says.
#[tauri::command]
pub fn updates_wait(app: AppHandle, on: bool, state: State<'_, UpdateState>) -> Result<(), String> {
    // The question said these close too: the restart may close them.
    let named = crate::terminal::shells(&app);
    let turn = {
        let mut inner = state.lock();
        if on && inner.ready.is_none() {
            return Err("No update is ready.".into());
        }
        if inner.status.waiting == on {
            return Ok(());
        }
        inner.status.waiting = on;
        inner.wait_turn += 1;
        inner.emit(&app);
        inner.wait_turn
    };
    if on {
        tauri::async_runtime::spawn(wait_for_conversations(app, turn, named));
    }
    Ok(())
}

async fn wait_for_conversations(app: AppHandle, turn: u64, named: HashSet<u64>) {
    loop {
        tokio::time::sleep(WAIT_EVERY).await;
        let state = app.state::<UpdateState>();
        {
            let mut inner = state.lock();
            if inner.wait_turn != turn || !inner.status.waiting {
                return;
            }
            // The update it waited for went (turned off, say): another one
            // waits for its own click.
            if inner.ready.is_none() {
                inner.status.waiting = false;
                inner.emit(&app);
                return;
            }
        }
        if !app.state::<RequestsState>().live().is_empty()
            || no_cards(&app.state::<AppState>()).is_err()
        {
            continue;
        }
        let shells = crate::terminal::shells(&app);
        // A shell opened while it waited, which the question did not name:
        // the island asks again.
        if !shells.is_subset(&named) {
            {
                let mut inner = state.lock();
                if inner.wait_turn != turn || !inner.status.waiting {
                    return;
                }
                inner.status.waiting = false;
                inner.wait_turn += 1;
                inner.emit(&app);
            }
            let _ = app.emit_to("island", UPDATE_ASK_EVENT, ());
            return;
        }
        // Nothing ran when it looked: one that starts now is refused.
        let accepted = Accepted {
            runs: HashSet::new(),
            shells,
        };
        if let Err(err) = start(&app, &state, Some(turn), accepted) {
            eprintln!("cortex: update after the conversations: {err}");
        }
        return;
    }
}

/// Install the downloaded update; called by the update screen. Installed,
/// Ferlo restarts once the screen's car has left (#265). A failed install of
/// a good package keeps it, so the screen can try again and the island keeps
/// offering it; a package unusable on disk is dropped, downloaded again and
/// offered again, for a new click. A failure (not a refusal: something
/// started, a card waits) is kept for "Report the problem".
#[tauri::command]
pub async fn updates_install(
    app: AppHandle,
    state: State<'_, UpdateState>,
    board: State<'_, AppState>,
    requests: State<'_, RequestsState>,
) -> Result<(), String> {
    let to = state.lock().status.version.clone();
    let installed = install(app.clone(), &state, &board, &requests).await;
    if let Err(message) = &installed {
        if message != STARTED && message != CARDS {
            state.lock().failure = Some(UpdateFailure {
                from: app.package_info().version.to_string(),
                to,
                message: message.clone(),
            });
        }
    }
    installed
}

/// The last install that failed (#265): Settings writes it into the
/// suggestion "Report the problem" opens.
#[tauri::command]
pub fn updates_failure(state: State<'_, UpdateState>) -> Option<UpdateFailure> {
    state.lock().failure.clone()
}

async fn install(
    app: AppHandle,
    state: &UpdateState,
    board: &AppState,
    requests: &RequestsState,
) -> Result<(), String> {
    crate::windows::keep_splash();
    no_cards(board).map_err(|_| CARDS.to_owned())?;
    // From `installing` on, nothing new of the island's starts. What started
    // while the update screen showed (a conversation, a review, "Explain", a
    // shell) is not cut unasked (#265). Never looked at under this lock: the
    // ones that start ask `installing` under theirs.
    let accepted = {
        let mut inner = state.lock();
        match inner.armed.clone() {
            Some(accepted) if !inner.installing && inner.ready.is_some() => {
                inner.installing = true;
                accepted
            }
            _ => return Err("No update is ready.".into()),
        }
    };
    let started = !requests.live().is_subset(&accepted.runs)
        || !crate::terminal::shells(&app).is_subset(&accepted.shells);
    let (update, path, revision) = {
        let mut inner = state.lock();
        let ready = if started { None } else { inner.ready.take() };
        let Some((update, path)) = ready else {
            inner.installing = false;
            // Turned off meanwhile, which left the package to this install.
            if inner.ready.is_none() {
                forget_package();
            }
            return Err(if started {
                STARTED
            } else {
                "No update is ready."
            }
            .into());
        };
        (update, path, inner.revision)
    };
    // The signature is checked again on the saved file: a package missing or
    // changed on disk since the download is refused, dropped and downloaded
    // again. Only a failed install of a good package keeps it, to retry. It
    // unpacks for a while: off the main thread, so the screen keeps moving.
    let saved = path.clone();
    let (update, result) = match tauri::async_runtime::spawn_blocking(move || {
        let result = match read_package(&saved, &update) {
            Err(err) => Err((false, err)),
            Ok(bytes) => update.install(&bytes).map_err(|e| (true, e.to_string())),
        };
        (update, result)
    })
    .await
    {
        Ok((update, result)) => (Some(update), result),
        // The install panicked: without this, `installing` stays set and no
        // check ever runs again.
        Err(e) => (None, Err((false, e.to_string()))),
    };
    if let Err((keep, err)) = result {
        let message = format!("Update failed: {err}");
        eprintln!("cortex: {message}");
        // The updater hid every window just before starting the installer,
        // which did not start (a declined admin prompt).
        #[cfg(windows)]
        for window in app.webview_windows().values() {
            let _ = window.show();
        }
        let mut inner = state.lock();
        inner.installing = false;
        let current = inner.revision == revision && inner.ready.is_none();
        if let (Some(update), true) = (update, current && keep) {
            inner.ready = Some((update, path));
        } else {
            let _ = std::fs::remove_file(&path);
            // The package found next is another one: it waits for its own click.
            inner.armed = None;
            if current {
                inner.status.state = "error";
                inner.status.version = None;
                inner.status.message = Some(message.clone());
                inner.emit(&app);
                state.wake.notify_one();
            }
        }
        return Err(message);
    }
    // Windows never gets here (its installer exits the app): the next
    // launch removes the package.
    let _ = std::fs::remove_file(&path);
    // The screen's car leaves first; `installing` stays set until the end.
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CAR_LEAVES).await;
        crate::server::release_endpoint();
        app.restart();
    });
    Ok(())
}

/// Checks at launch and every `CHECK_EVERY` while on; a found update is
/// downloaded and verified right away, then waits for the user's click.
pub async fn checker(app: AppHandle) {
    let state = app.state::<UpdateState>();
    // A package left by an earlier run is never installed: it is found again.
    forget_package();
    loop {
        let mut bad_package = false;
        let due = {
            let mut inner = state.lock();
            let due = inner.status.enabled == Some(true)
                && !inner.installing
                && matches!(inner.status.state, "idle" | "error");
            // From "up to date" the check is quiet: every minute, Settings
            // would blink "Checking…".
            let quiet = inner.status.state == "idle";
            if due {
                inner.status.state = "checking";
                inner.status.version = None;
                inner.status.message = None;
                if !quiet {
                    inner.emit(&app);
                }
            }
            due.then_some((inner.revision, quiet))
        };
        if let Some((revision, quiet)) = due {
            let result = fetch(&app, revision).await;
            let mut inner = state.lock();
            if inner.revision == revision {
                // `fetch` reports "downloading" once a newer version was found.
                bad_package = result.is_err() && inner.status.state == "downloading";
                let unchanged = quiet && matches!(result, Ok(None));
                match result {
                    Ok(Some((update, path))) => {
                        inner.status.state = "ready";
                        inner.status.version = Some(update.version.clone());
                        inner.ready = Some((update, path));
                    }
                    Ok(None) => inner.status.state = "idle",
                    Err(message) => {
                        eprintln!("cortex: {message}");
                        inner.status.state = "error";
                        inner.status.version = None;
                        inner.status.message = Some(message);
                    }
                }
                if !unchanged {
                    inner.emit(&app);
                }
            } else if let Ok(Some((_, path))) = &result {
                // Turned off or on during the download: not offered, not kept.
                let _ = std::fs::remove_file(path);
            }
        }
        let wait = if bad_package {
            CHECK_AFTER_BAD_PACKAGE
        } else {
            CHECK_EVERY
        };
        let _ = tokio::time::timeout(wait, state.wake.notified()).await;
    }
}

/// The manifest request, then the package. `download` rejects a package
/// whose signature does not match the public key compiled into the app; the
/// verified package is saved to disk, and only its path is kept (#72).
async fn fetch(app: &AppHandle, revision: u64) -> Result<Option<(Update, PathBuf)>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = tokio::time::timeout(CHECK_TIMEOUT, updater.check())
        .await
        .map_err(|_| "Update check took too long".to_string())?
        .map_err(|e| format!("Update check failed: {e}"))?
    else {
        return Ok(None);
    };
    {
        let state = app.state::<UpdateState>();
        let mut inner = state.lock();
        if inner.revision != revision {
            return Ok(None);
        }
        inner.status.state = "downloading";
        inner.status.version = Some(update.version.clone());
        inner.emit(app);
    }
    // A package past the limit, announced or received, stops the download:
    // dropping it ends the transfer.
    // shortcut: the plugin's `download` holds the package in memory while it
    // downloads (up to the limit); stream it to the file if the plugin allows.
    let too_large = Notify::new();
    let mut received = 0u64;
    let download = update.download(
        |chunk, announced| {
            received = received.saturating_add(chunk as u64);
            if too_large_package(received, announced) {
                too_large.notify_one();
            }
        },
        || {},
    );
    let bytes = tokio::select! {
        biased;
        () = too_large.notified() => return Err(format!("Update {} is too large", update.version)),
        result = tokio::time::timeout(DOWNLOAD_TIMEOUT, download) => result
            .map_err(|_| format!("Update {} took too long to download", update.version))?
            .map_err(|e| format!("Update {} rejected: {e}", update.version))?,
    };
    // The last chunks can arrive in the same poll that finishes the download.
    if too_large_package(bytes.len() as u64, None) {
        return Err(format!("Update {} is too large", update.version));
    }
    let path = package_path()?;
    let saved = path.clone();
    tauri::async_runtime::spawn_blocking(move || crate::files::write_private(&saved, &bytes))
        .await
        .map_err(|e| e.to_string())
        .and_then(|written| written.map_err(|e| e.to_string()))
        .map_err(|e| format!("Update {} not saved: {e}", update.version))?;
    Ok(Some((update, path)))
}

fn package_path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(PACKAGE_FILE))
}

/// The saved package goes: after an install, at launch, and when the user
/// turns updates on or off. Only a package found by this run is installed.
/// A copy that cannot update (a dev build beside the installed app, sharing
/// its data folder) leaves the installed app's package alone.
fn forget_package() {
    if !supported() {
        return;
    }
    if let Ok(path) = package_path() {
        forget_package_at(&path);
    }
}

fn forget_package_at(path: &Path) {
    let _ = std::fs::remove_file(path);
    // A save cut short (a crash or a quit) leaves `write_private`'s temp
    // file, named after a process that is gone.
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let mut temp = name.to_os_string();
    temp.push(".tmp-");
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(temp.as_encoded_bytes())
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn too_large_package(received: u64, announced: Option<u64>) -> bool {
    received > MAX_PACKAGE_BYTES || announced.is_some_and(|n| n > MAX_PACKAGE_BYTES)
}

/// The saved package, whole and still carrying the signature, or why not.
/// A file grown past the limit since is never read into memory.
fn read_package(path: &Path, update: &Update) -> Result<Vec<u8>, String> {
    // Opening a pipe put in its place would wait forever.
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Err("the saved update is missing or too large".into());
    }
    let bytes = crate::files::read_bounded_bytes(path, MAX_PACKAGE_BYTES)
        .map_err(|e| e.to_string())?
        .ok_or("the saved update is missing or too large")?;
    update.verify(&bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{read_bounded_bytes, write_private};

    fn temp(label: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("cortex-update-{label}-{}", std::process::id()))
            .join(PACKAGE_FILE)
    }

    #[test]
    fn a_saved_package_is_private_and_read_back_whole() {
        let path = temp("save");
        let package = vec![7u8; 300_000];
        write_private(&path, &package).unwrap();
        assert_eq!(
            read_bounded_bytes(&path, MAX_PACKAGE_BYTES).unwrap(),
            Some(package)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn forgetting_removes_the_package_and_its_cut_short_saves_only() {
        let path = temp("forget");
        let dir = path.parent().unwrap();
        write_private(&path, b"package").unwrap();
        let cut_short = dir.join(format!("{PACKAGE_FILE}.tmp-123"));
        let neighbor = dir.join("prefs.json");
        std::fs::write(&cut_short, b"half").unwrap();
        std::fs::write(&neighbor, b"{}").unwrap();
        forget_package_at(&path);
        assert!(!path.exists());
        assert!(!cut_short.exists());
        assert!(neighbor.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_package_past_the_limit_is_never_read() {
        let path = temp("large");
        write_private(&path, &[1u8; 11]).unwrap();
        assert_eq!(read_bounded_bytes(&path, 10).unwrap(), None);
        assert_eq!(
            read_bounded_bytes(&path, 11).unwrap().map(|b| b.len()),
            Some(11)
        );
        assert_eq!(
            read_bounded_bytes(&path.with_file_name("missing"), 10).unwrap(),
            None
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        assert!(!too_large_package(MAX_PACKAGE_BYTES, None));
        assert!(too_large_package(MAX_PACKAGE_BYTES + 1, None));
        assert!(too_large_package(0, Some(MAX_PACKAGE_BYTES + 1)));
        assert!(!too_large_package(10, Some(82 * 1024 * 1024)));
    }
}
