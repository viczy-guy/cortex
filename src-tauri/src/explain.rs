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
use tauri::{AppHandle, Manager, State};

use crate::github::GithubState;
use crate::requests;

/// Its run, at most: it is killed beyond.
const WAIT: Duration = Duration::from_secs(3 * 60);
/// The explanations kept, the newest last.
const KEPT: usize = 20;

/// Why there is no explanation, for the island to word: a code.
/// The pull request is no longer one Ferlo follows, or has no plan.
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

/// Explain the plan of the pull request at `url`, as Ferlo holds it. Once
/// per plan: asked again, the same answer.
#[tauri::command(async)]
pub fn explain_plan(
    app: AppHandle,
    state: State<'_, ExplainState>,
    url: String,
) -> Result<Explanation, String> {
    let pull = app.state::<GithubState>().pull(&url).ok_or(GONE)?;
    let plan = pull.plan.as_ref().ok_or(GONE)?;
    let key = format!("{url}\n{}", plan.planned_at);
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
    let explained = explain(&app, &pull, plan);
    let mut inner = state.lock();
    inner.running.retain(|k| *k != key);
    let explanation = explained?;
    inner.kept.push((key, explanation.clone()));
    let over = inner.kept.len().saturating_sub(KEPT);
    inner.kept.drain(..over);
    Ok(explanation)
}

fn explain(app: &AppHandle, pull: &PullRequest, plan: &Plan) -> Result<Explanation, String> {
    let claude = requests::claude_path(app).ok_or(requests::MISSING_AGENT)?;
    let nonce = format!("{:032x}", requests::random_u128());
    let portuguese = crate::language::current(&crate::prefs::load()) == "pt";
    let text = core::plan_text(plan, &pull.repo, pull.number, &pull.title);
    let prompt = core::explain_prompt(&text, portuguese, &nonce);
    // A folder of its own, empty: nothing in it for Claude Code to load.
    let folder = std::env::temp_dir().join(format!("ferlo-explain-{nonce}"));
    std::fs::create_dir(&folder).map_err(|e| e.to_string())?;
    let ran = requests::run_once(
        app,
        &format!("explain:{nonce}"),
        &claude,
        &folder,
        &core::explain_args(),
        &prompt,
        WAIT,
    );
    let _ = std::fs::remove_dir_all(&folder);
    let (output, said) = ran?;
    core::read_explanation(&output).map_err(|error| requests::or_said(error, &said))
}
