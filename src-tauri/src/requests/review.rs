//! The mini reviewer's run after a request (ADR 0006, 12): what it reads,
//! what it is asked, what it found.

use super::*;

/// The mini reviewer (ADR 0006, 12): a second, read-only `claude -p` in the
/// request's folder, handed what changed. Its points land in the record.
pub(super) fn start_review(app: &AppHandle, record: Record) {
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
    let mut child = spawn_once(app, key, program, folder, args, &[])?;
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
    let closing = once_ended(app, key);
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

/// The process of [`run_once`], or of the Jira bot: started under the lock.
/// Its end goes to [`once_ended`].
pub(crate) fn spawn_once(
    app: &AppHandle,
    key: &str,
    program: &Path,
    folder: &Path,
    args: &[String],
    vars: &[(&str, &str)],
) -> Result<std::process::Child, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .env("PATH", agent_path())
        .env_remove(core::ENV_VAR)
        .envs(vars.iter().copied())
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
    let mut inner = state.lock();
    // Nor "Explain" while an update installs (#265); a review does: it
    // is its conversation's, which the update accepted to cut.
    let explain = !core::is_request_id(key);
    if inner.closing || (explain && app.state::<crate::updates::UpdateState>().installing()) {
        return Err(CLOSING.into());
    }
    let child = command.spawn().map_err(|e| e.to_string())?;
    inner.once.insert(key.to_owned(), child.id());
    Ok(child)
}

/// It ended; whether Ferlo is quitting.
pub(crate) fn once_ended(app: &AppHandle, key: &str) -> bool {
    let state = app.state::<RequestsState>();
    let mut inner = state.lock();
    inner.once.remove(key);
    inner.closing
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
