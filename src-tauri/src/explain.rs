//! "Explain" under an Atlantis plan (#162, ADR 0006, 11): on your click,
//! Claude Code reads the plan Ferlo read from the pull request and answers
//! what changes, what is risky and whether it can be undone. No tools, no
//! hooks, no MCP servers, in an empty folder made for it and removed after.
//! Only the island calls in here (`capabilities/default.json`).

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use cortex_core::atlantis::Plan;
use cortex_core::explain::{self as core, Explanation};
use cortex_core::github::PullRequest;
use tauri::{AppHandle, Manager};

use crate::github::GithubState;
use crate::requests;

/// Its run, at most: it is killed beyond.
const WAIT: Duration = Duration::from_secs(3 * 60);
/// The explanations kept, the newest last.
const KEPT: usize = 20;

/// Why there is no explanation, for the island to word: a code.
/// The pull request is no longer one Ferlo follows, or its plan has
/// nothing to explain.
pub const GONE: &str = "gone";
/// The same plan is being explained already.
pub const BUSY: &str = "busy";

#[derive(Default)]
pub struct ExplainState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// By plan: its pull request's address and when it ran.
    kept: Vec<(String, Explanation)>,
    running: Vec<String>,
}

impl ExplainState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("explain mutex poisoned")
    }
}

/// Explain the plan of the pull request at `url`, as Ferlo holds it, if it
/// is still the run the card showed (`planned_at`): a newer one is not
/// explained under the older one's card. Once
/// per plan run (and its comment, and the language): asked again, the same
/// answer. Its minutes go on a thread of their own, never on the runtime
/// that serves the agents' socket.
#[tauri::command]
pub async fn explain_plan(
    app: AppHandle,
    url: String,
    planned_at: String,
) -> Result<Explanation, String> {
    tauri::async_runtime::spawn_blocking(move || explain_kept(&app, &url, &planned_at))
        .await
        .map_err(|e| e.to_string())?
}

fn explain_kept(app: &AppHandle, url: &str, planned_at: &str) -> Result<Explanation, String> {
    let pull = app.state::<GithubState>().pull(url).ok_or(GONE)?;
    let plan = pull
        .plan
        .as_ref()
        .filter(|p| p.planned_at == planned_at && core::can_explain(p))
        .ok_or(GONE)?;
    let portuguese = crate::language::current(&crate::prefs::load()) == "pt";
    let key = core::explain_key(url, plan, portuguese);
    let state = app.state::<ExplainState>();
    {
        let mut inner = state.lock();
        if let Some((_, kept)) = inner.kept.iter().find(|(k, _)| *k == key) {
            return Ok(kept.clone());
        }
        if inner.running.contains(&key) {
            return Err(BUSY.into());
        }
        inner.running.push(key.clone());
    }
    let explained = explain(app, &pull, plan, portuguese);
    let mut inner = state.lock();
    inner.running.retain(|k| *k != key);
    let explanation = explained?;
    inner.kept.push((key, explanation.clone()));
    let over = inner.kept.len().saturating_sub(KEPT);
    inner.kept.drain(..over);
    Ok(explanation)
}

fn explain(
    app: &AppHandle,
    pull: &PullRequest,
    plan: &Plan,
    portuguese: bool,
) -> Result<Explanation, String> {
    let claude = requests::claude_path(app).ok_or(requests::MISSING_AGENT)?;
    let nonce = format!("{:032x}", requests::random_u128());
    let text = core::plan_text(plan, &pull.repo, pull.number, &pull.title);
    let prompt = core::explain_prompt(&text, portuguese, &nonce);
    let (output, said) = run_in_empty_folder(
        app,
        &format!("explain:{nonce}"),
        &claude,
        &core::explain_args(),
        &prompt,
        WAIT,
    )?;
    core::read_explanation(&output).map_err(|error| requests::or_said(error, &said))
}

/// Claude Code on a text from GitHub ("Explain", an analysis), in a folder
/// of its own, empty and yours only, removed after: nothing in it for it to
/// load.
pub(crate) fn run_in_empty_folder(
    app: &AppHandle,
    key: &str,
    claude: &std::path::Path,
    args: &[String],
    prompt: &str,
    wait: Duration,
) -> Result<(String, String), String> {
    let folder = empty_folder()?;
    let ran = requests::run_once(app, key, claude, &folder, args, prompt, wait);
    let _ = std::fs::remove_dir_all(&folder);
    ran
}

/// A new one, yours only; whoever asked for it removes it.
pub(crate) fn empty_folder() -> Result<std::path::PathBuf, String> {
    let folder = std::env::temp_dir().join(format!("ferlo-read-{:032x}", requests::random_u128()));
    // Only Unix sets a mode: elsewhere the builder is never changed.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut make = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}
