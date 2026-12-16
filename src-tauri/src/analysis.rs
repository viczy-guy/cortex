//! The analysis of the pull requests that ask for your review (#266, #305):
//! Ferlo reads each from GitHub once per commit and hands it to Claude Code,
//! which says what it does, the risk and what to look at. Off until you turn
//! it on (Settings → Agents, or the island's offer). It runs as "Explain"
//! does: no tools, no hooks, no MCP servers, in an empty folder removed
//! after. It never writes to GitHub: approving stays your click.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::analysis::{self as core, Analysis, Kept, Told, MAX_KEPT, MAX_KEPT_BYTES};
use cortex_core::atlantis::Stage;
use cortex_core::github::PullRequest;
use cortex_core::people::Tell;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::github::{self, Asked, GhError, GithubState};
use crate::requests::{self, RequestsState};

const EVENT: &str = "analysis";
const FILE: &str = "analyses.json";
/// Its run, at most: it is killed beyond.
const WAIT: Duration = Duration::from_secs(3 * 60);
/// A plan on its way says the most about the risk: an analysis waits for it,
/// but not for one stuck.
const PLAN_WAIT: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct AnalysisState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    kept: Vec<Kept>,
    /// Not asked again by itself, only on a click.
    failed: Vec<Failed>,
    /// One at a time.
    running: Option<String>,
    /// Waiting for its plan, by address and commit, since when.
    planning: Vec<(String, String, Instant)>,
}

struct Failed {
    login: String,
    url: String,
    head: String,
    error: String,
}

/// Where each one is, for the island: no line, waiting for its turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum View {
    Reading { url: String },
    Done { url: String, analysis: Analysis },
    Failed { url: String, error: String },
}

impl AnalysisState {
    pub fn load() -> Self {
        let kept = path()
            .ok()
            .and_then(|path| crate::files::read_bounded(&path, MAX_KEPT_BYTES as u64).ok()?)
            .and_then(|text| core::kept_from_json(&text))
            .unwrap_or_default();
        Self {
            inner: Mutex::new(Inner {
                kept,
                ..Inner::default()
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("analysis mutex poisoned")
    }

    fn view(&self) -> Vec<View> {
        let inner = self.lock();
        let reading = inner
            .running
            .iter()
            .map(|url| View::Reading { url: url.clone() });
        let done = inner.kept.iter().map(|k| View::Done {
            url: k.url.clone(),
            analysis: k.analysis.clone(),
        });
        let failed = inner.failed.iter().map(|f| View::Failed {
            url: f.url.clone(),
            error: f.error.clone(),
        });
        reading.chain(done).chain(failed).collect()
    }
}

impl Inner {
    /// Forgets what no longer asks for your review, and every older commit;
    /// an account that did not answer now keeps its own. Whether anything went.
    fn keep_only(&mut self, asked: &Asked) -> bool {
        let before = self.kept.len() + self.failed.len();
        let still = |login: &String, url: &str, head: &str| {
            asked.silent.contains(login)
                || asked
                    .pulls
                    .iter()
                    .any(|(_, p)| p.url == url && p.head_oid == head)
        };
        self.kept.retain(|k| still(&k.login, &k.url, &k.head));
        self.failed.retain(|f| still(&f.login, &f.url, &f.head));
        before != self.kept.len() + self.failed.len()
    }

    /// The next to read: never read at this commit, its plan no longer running.
    fn next(
        &mut self,
        asked: &[(String, PullRequest)],
        now: Instant,
    ) -> Option<(String, PullRequest)> {
        self.planning.retain(|(url, head, _)| {
            asked
                .iter()
                .any(|(_, p)| p.url == *url && p.head_oid == *head)
        });
        if self.running.is_some() || self.kept.len() >= MAX_KEPT {
            return None;
        }
        // Only of whoever tells the user (#308): each costs a request to Claude.
        let telling = asked.iter().filter(|(_, p)| p.tell == Tell::Notify);
        for (login, pull) in telling {
            let known = self
                .kept
                .iter()
                .any(|k| k.url == pull.url && k.head == pull.head_oid)
                || self
                    .failed
                    .iter()
                    .any(|f| f.url == pull.url && f.head == pull.head_oid);
            if known || pull.head_oid.is_empty() {
                continue;
            }
            if pull
                .plan
                .as_ref()
                .is_some_and(|p| p.stage == Stage::Planning)
            {
                // Per commit: a new one's plan gets its own ten minutes.
                let since = match self.planning.iter().find(|(url, ..)| *url == pull.url) {
                    Some((.., since)) => *since,
                    None => {
                        self.planning
                            .push((pull.url.clone(), pull.head_oid.clone(), now));
                        now
                    }
                };
                if now.duration_since(since) < PLAN_WAIT {
                    continue;
                }
            }
            return Some((login.clone(), pull.clone()));
        }
        None
    }
}

fn path() -> Result<PathBuf, String> {
    Ok(crate::hooks::data_dir()?.join(FILE))
}

/// Kept so a restart asks for none again; nothing left, no file.
fn persist(kept: &[Kept]) {
    let written = path().and_then(|path| {
        if kept.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        } else {
            crate::files::write_private(&path, core::kept_to_json(kept).as_bytes())
                .map_err(|e| e.to_string())
        }
    });
    if let Err(error) = written {
        eprintln!("cortex: analyses not saved: {error}");
    }
}

fn emit(app: &AppHandle) {
    let _ = app.emit(EVENT, app.state::<AnalysisState>().view());
}

/// After each answer from GitHub, and once one ends: reads the next, if any.
pub fn look(app: &AppHandle) {
    if app.state::<RequestsState>().reviewer().pulls != Some(true) {
        return;
    }
    let Some(asked) = app.state::<GithubState>().asked() else {
        return;
    };
    let state = app.state::<AnalysisState>();
    let (went, next) = {
        let mut inner = state.lock();
        let went = inner.keep_only(&asked);
        if went {
            persist(&inner.kept);
        }
        let next = inner.next(&asked.pulls, Instant::now());
        if let Some((_, pull)) = &next {
            inner.running = Some(pull.url.clone());
        }
        (went, next)
    };
    // What went goes from the island at once: it was about another commit.
    if went || next.is_some() {
        emit(app);
    }
    let Some((login, pull)) = next else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let read = analyse(&app, &login, &pull);
        let wanted = wanted(&app, &login, &pull);
        let again = {
            let state = app.state::<AnalysisState>();
            let mut inner = state.lock();
            inner.running = None;
            inner.kept.retain(|k| k.url != pull.url);
            match read {
                // Turned off, hidden or at a newer commit meanwhile: nothing of it stays.
                _ if !wanted => true,
                Ok(analysis) => {
                    inner.kept.push(Kept {
                        login,
                        url: pull.url.clone(),
                        head: pull.head_oid.clone(),
                        analysis,
                    });
                    persist(&inner.kept);
                    true
                }
                // Ferlo quitting, an update installing, a newer commit: the
                // next answer from GitHub looks again.
                Err(error) if error == requests::CLOSING || error == MOVED => false,
                Err(error) => {
                    inner.failed.push(Failed {
                        login,
                        url: pull.url.clone(),
                        head: pull.head_oid.clone(),
                        error,
                    });
                    true
                }
            }
        };
        emit(&app);
        if again {
            look(&app);
        }
    });
}

/// It got new commits since Ferlo last looked, or is not to be read anymore.
const MOVED: &str = "moved";

/// Whether this commit is still one to read: the analysis on, its account
/// shown, your review still asked. One whose account does not answer now is.
fn wanted(app: &AppHandle, login: &str, pull: &PullRequest) -> bool {
    app.state::<RequestsState>().reviewer().pulls == Some(true)
        && app.state::<GithubState>().asked().is_none_or(|asked| {
            asked.silent.iter().any(|l| l == login)
                || asked
                    .pulls
                    .iter()
                    .any(|(_, p)| p.url == pull.url && p.head_oid == pull.head_oid)
        })
}

fn analyse(app: &AppHandle, login: &str, pull: &PullRequest) -> Result<Analysis, String> {
    let claude = requests::claude_path(app).ok_or(requests::MISSING_AGENT)?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    let told = read(&gh, login, pull)?;
    // Turned off, or its account hidden, while GitHub answered: Claude gets nothing.
    if !wanted(app, login, pull) {
        return Err(MOVED.into());
    }
    let reviewer = app.state::<RequestsState>().reviewer();
    let portuguese = crate::language::current(&crate::prefs::load()) == "pt";
    let nonce = format!("{:032x}", requests::random_u128());
    let prompt = core::analysis_prompt(&reviewer, &told.text, portuguese, &nonce);
    let (output, said) = crate::explain::run_in_empty_folder(
        app,
        &format!("{}{nonce}", requests::ANALYSIS_KEY),
        &claude,
        &core::analysis_args(reviewer.pulls_model),
        &prompt,
        WAIT,
    )?;
    core::read_analysis(&output, &told).map_err(|error| requests::or_said(error, &said))
}

/// The pull request as `login` sees it: two reads, and only reads.
fn read(gh: &Path, login: &str, pull: &PullRequest) -> Result<Told, String> {
    let path = core::pull_path(pull).ok_or("unexpected repository name")?;
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    let get = |path: &str, keep: &str| {
        github::run_gh(
            gh,
            &[
                "api",
                "--hostname",
                "github.com",
                "--method",
                "GET",
                path,
                "--jq",
                keep,
            ],
            Some(&token),
        )
        .map_err(|GhError(e)| e)
    };
    let odd = "unexpected response from gh";
    // Its files first: GitHub gives the latest commit's, so the one it is at
    // after them is the one they are of.
    let files = get(&format!("{path}/files?per_page=100"), core::FILES_JQ)?;
    let (head, body) = core::read_pull(&get(&path, core::PULL_JQ)?).ok_or(odd)?;
    if head != pull.head_oid {
        return Err(MOVED.into());
    }
    Ok(core::told(
        pull,
        &body,
        &core::read_files(&files).ok_or(odd)?,
    ))
}

/// Where each analysis is, as the island starts.
#[tauri::command]
pub fn analysis_view(app: AppHandle) -> Vec<View> {
    app.state::<AnalysisState>().view()
}

/// "Try again" on one that failed; one done is never asked again.
#[tauri::command(async)]
pub fn analysis_again(app: AppHandle, url: String) {
    app.state::<AnalysisState>()
        .lock()
        .failed
        .retain(|f| f.url != url);
    emit(&app);
    look(&app);
}

/// Turns it on or off, in Settings or on the island's offer ("Not now" is
/// off). Off, what was read is forgotten.
#[tauri::command(async)]
pub fn analysis_turn(app: AppHandle, on: bool) -> cortex_core::requests::Reviewer {
    let reviewer = requests::set_pulls(&app, on);
    if on {
        look(&app);
    } else {
        let state = app.state::<AnalysisState>();
        let mut inner = state.lock();
        inner.kept.clear();
        inner.failed.clear();
        persist(&inner.kept);
        drop(inner);
        emit(&app);
    }
    reviewer
}

#[cfg(test)]
mod tests {
    use super::*;
    use cortex_core::github::parse_summary;
    use serde_json::json;

    fn asked(number: u64, head: char, planning: bool) -> (String, PullRequest) {
        let state = if planning { "PENDING" } else { "SUCCESS" };
        let node = json!({
            "id": "PR_1", "number": number, "title": "Open the port",
            "url": format!("https://github.com/acme/infra/pull/{number}"),
            "isDraft": false, "updatedAt": "2026-12-16T01:00:00Z", "headRefOid": head.to_string().repeat(40),
            "repository": {"nameWithOwner": "acme/infra"}, "author": {"login": "ana"},
            "commits": {"nodes": [{"commit": {"status": {"contexts": [{
                "context": "atlantis/plan", "state": state, "description": "Plan in progress...",
                "createdAt": "2026-12-16T01:00:00Z", "targetUrl": null, "creator": {"login": "acme-atlantis"}
            }]}}}]},
        });
        let summary = json!({"data": {"viewer": {"login": "me"},
            "mine": {"issueCount": 0, "nodes": []}, "reviews": {"issueCount": 1, "nodes": [node]}}});
        let pull = parse_summary(&summary.to_string(), 0)
            .unwrap()
            .review_requests
            .remove(0);
        ("me".into(), pull)
    }

    fn kept(pull: &PullRequest) -> Kept {
        Kept {
            login: "me".into(),
            url: pull.url.clone(),
            head: pull.head_oid.clone(),
            analysis: Analysis {
                risk: core::Risk::Low,
                why: "w".into(),
                summary: "s".into(),
                points: vec![],
                talks_to_ai: false,
                read: 1,
                files: 1,
            },
        }
    }

    #[test]
    fn each_commit_is_read_once_one_at_a_time_and_a_new_one_again() {
        let mut inner = Inner::default();
        let now = Instant::now();
        let first = [asked(1, 'a', false), asked(2, 'b', false)];
        let (_, one) = inner.next(&first, now).unwrap();
        assert_eq!(one.number, 1);
        inner.running = Some(one.url.clone());
        assert!(inner.next(&first, now).is_none());

        inner.running = None;
        inner.kept.push(kept(&one));
        assert_eq!(inner.next(&first, now).unwrap().1.number, 2);
        inner.failed.push(Failed {
            login: "me".into(),
            url: first[1].1.url.clone(),
            head: first[1].1.head_oid.clone(),
            error: "x".into(),
        });
        assert!(inner.next(&first, now).is_none());

        let pushed = [asked(1, 'c', false), asked(2, 'b', false)];
        let of = |pulls: &[(String, PullRequest)], silent: &[&str]| Asked {
            pulls: pulls.to_vec(),
            silent: silent.iter().map(|l| (*l).to_owned()).collect(),
        };
        // Its account not answering now, nothing of it is taken for gone.
        assert!(!inner.keep_only(&of(&[], &["me"])));
        assert!(inner.keep_only(&of(&pushed, &["other"])));
        assert!(inner.kept.is_empty() && inner.failed.len() == 1);
        assert_eq!(inner.next(&pushed, now).unwrap().1.head_oid, "c".repeat(40));
        assert!(inner.keep_only(&of(&[], &[])) && inner.failed.is_empty());
    }

    #[test]
    fn one_whose_plan_still_runs_waits_for_it_but_not_for_ever() {
        let mut inner = Inner::default();
        let now = Instant::now();
        let planning = [asked(1, 'a', true)];
        assert!(inner.next(&planning, now).is_none());
        assert!(inner.next(&planning, now + PLAN_WAIT / 2).is_none());
        assert!(inner.next(&planning, now + PLAN_WAIT).is_some());
        // A new commit's plan is waited for anew.
        let pushed = [asked(1, 'b', true)];
        assert!(inner.next(&pushed, now + PLAN_WAIT).is_none());
        assert!(inner.next(&[asked(1, 'a', false)], now).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn github_is_only_read_and_only_at_the_commit_ferlo_saw() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ferlo-analysis-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gh = dir.join("gh");
        let head = "a".repeat(40);
        std::fs::write(
            &gh,
            format!(
                "#!/bin/sh\necho \"$*\" >> {log}\ncase \"$*\" in\n*'auth token'*) echo gho_{token};;\n*files*) echo '[{{\"filename\":\"sg.tf\",\"status\":\"modified\",\"additions\":1,\"deletions\":0,\"patch\":\"+port = 5432\"}}]';;\n*) echo '{{\"sha\":\"{head}\",\"body\":\"Opens it.\"}}';;\nesac\n",
                log = dir.join("log").display(),
                token = "x".repeat(36),
            ),
        )
        .unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();

        let told = read(&gh, "me", &asked(7, 'a', false).1).unwrap();
        assert!(told.text.contains("+port = 5432") && told.text.contains("Opens it."));
        assert_eq!((told.read, told.files), (1, 1));
        assert_eq!(
            read(&gh, "me", &asked(7, 'b', false).1),
            Err(MOVED.to_owned())
        );
        let log = std::fs::read_to_string(dir.join("log")).unwrap();
        assert!(log
            .lines()
            .filter(|l| l.starts_with("api"))
            .all(|l| l.contains("--method GET repos/acme/infra/pulls/7")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
