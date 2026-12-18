//! Approving a pull request, or asking for changes, from its box in the
//! island (#91): a write to GitHub on a click, as the account asked for its
//! review, on a pull request Ferlo read (ADR 0007).

use crate::{
    github::{self, GhError, GithubState},
    language, prefs,
};
use cortex_core::{
    github::PullRequest,
    review::{self, Verdict},
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

/// One write from the island at a time: a second click while one is on its
/// way never sends twice.
static WRITING: AtomicBool = AtomicBool::new(false);

pub(crate) struct Writing;

impl Writing {
    pub(crate) fn start() -> Result<Self, String> {
        if WRITING.swap(true, Ordering::AcqRel) {
            Err(BUSY.into())
        } else {
            Ok(Self)
        }
    }

    /// Its turn, once the write before it is done: for a reply already told
    /// "sent" (#261). At most `max`; each `gh` call has its own timeout.
    pub(crate) fn wait(max: Duration) -> Result<Self, String> {
        let start = Instant::now();
        loop {
            match Self::start() {
                Err(_) if start.elapsed() < max => std::thread::sleep(Duration::from_millis(100)),
                turn => return turn,
            }
        }
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.store(false, Ordering::Release);
    }
}

const BUSY: &str = "Something else is being sent to GitHub.";
const NOT_ASKING: &str = "That pull request no longer asks for your review.";

/// Approves the pull request at `url` the box showed (`id`, GitHub's own),
/// or asks for changes with `text`, as `login`.
#[tauri::command]
pub async fn github_review(
    app: AppHandle,
    login: String,
    url: String,
    id: String,
    verdict: Verdict,
    text: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || send(&app, &login, &url, &id, verdict, &text))
        .await
        .map_err(|e| e.to_string())?
}

fn send(
    app: &AppHandle,
    login: &str,
    url: &str,
    id: &str,
    verdict: Verdict,
    text: &str,
) -> Result<(), String> {
    let mark = language::review_mark(language::current(&prefs::load()));
    let body = review::body(verdict, text, mark).map_err(|e| e.to_string())?;
    // Only one Ferlo read as asking this account for its review, the one
    // the box showed: never an address the page made up, nor another pull
    // request at it since.
    let state = app.state::<GithubState>();
    let pull = state.asking(login, url, id).ok_or(NOT_ASKING)?;
    let _writing = Writing::start()?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    post(&gh, login, verdict, &body, &pull, || {
        state.asking(login, url, id)
    })
}

/// The review, made as `login`, on GitHub's own id for `pull`; `now` is
/// what Ferlo reads at that address by then.
fn post(
    gh: &Path,
    login: &str,
    verdict: Verdict,
    body: &str,
    pull: &PullRequest,
    now: impl Fn() -> Option<PullRequest>,
) -> Result<(), String> {
    let id = review::target(pull).ok_or(NOT_ASKING)?;
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    // Turned off, hidden, answered elsewhere, or another pull request at
    // that address while the token was read: nothing goes.
    if now().is_none_or(|again| again.node_id != id) {
        return Err(NOT_ASKING.into());
    }
    // `-f` sends each value as a string, as it is: no `@file`, no
    // placeholders; all but `query` are its variables.
    let query = format!("query={}", review::MUTATION);
    let id = format!("id={id}");
    let event = format!("event={}", verdict.event());
    let body = format!("body={body}");
    let response = github::run_gh(
        gh,
        &[
            "api",
            "--hostname",
            "github.com",
            "graphql",
            "-f",
            &query,
            "-f",
            &id,
            "-f",
            &event,
            "-f",
            &body,
        ],
        Some(&token),
    )
    .map_err(|GhError(e)| e)?;
    if review::reviewed(&response, verdict, pull) {
        Ok(())
    } else {
        Err("unexpected response from gh".into())
    }
}

/// A review request, for the tests here and in `github.rs`.
#[cfg(test)]
pub(crate) fn asked() -> PullRequest {
    PullRequest {
        repo: "mt/infra-live".into(),
        number: 412,
        title: "Fila de jobs".into(),
        url: "https://github.com/mt/infra-live/pull/412".into(),
        draft: false,
        author: Some("ana".into()),
        checks: cortex_core::github::Checks::Pending,
        review: cortex_core::github::Review::Required,
        updated_at: String::new(),
        plan: None,
        head: String::new(),
        head_oid: String::new(),
        requested_at: None,
        requested_by: Some("ana".into()),
        node_id: "PR_kwDOA1b2c35Rja3q".into(),
        additions: 120,
        deletions: 30,
        files: 4,
        check_runs: Vec::new(),
        approved_by: Vec::new(),
        approved_at: None,
        changes: Vec::new(),
        merged_at: None,
        merged_by: None,
        base: None,
        ..PullRequest::default()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::suggestion::tests::{calls, fake_gh};

    const MADE: &str = r#"{"data":{"addPullRequestReview":{"pullRequestReview":{"state":"APPROVED","pullRequest":{"id":"PR_kwDOA1b2c35Rja3q"}}}}}"#;

    #[test]
    fn a_review_is_one_write_to_the_pull_requests_own_id_as_the_named_account() {
        let gh = fake_gh(MADE);
        let body =
            "@file {owner} $id\n\nEnviado pelo [Ferlo](https://github.com/viczy-guy/cortex).";
        assert_eq!(
            post(&gh, "voce", Verdict::Approve, body, &asked(), || Some(
                asked()
            )),
            Ok(())
        );
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 2, "{calls}");
        // The token is read with none in hand, and only the write carries it.
        assert!(calls.contains(
            "[auth]\n[token]\n[--hostname]\n[github.com]\n[--user]\n[voce]\ntoken=none\n"
        ));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[graphql]\n[-f]\n[query={}]\n\
             [-f]\n[id=PR_kwDOA1b2c35Rja3q]\n[-f]\n[event=APPROVE]\n[-f]\n[body={body}]\n\
             token=gho_fake123\n",
            review::MUTATION
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn an_answer_that_is_not_that_review_fails() {
        let gh = fake_gh(MADE);
        // Asked for changes, GitHub says approved: not what was sent.
        assert_eq!(
            post(&gh, "voce", Verdict::RequestChanges, "b", &asked(), || {
                Some(asked())
            }),
            Err("unexpected response from gh".into())
        );
        assert_eq!(
            post(&gh, "-x", Verdict::Approve, "b", &asked(), || Some(asked())),
            Err("invalid GitHub login".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_request_gone_or_moved_while_the_token_was_read_sends_nothing() {
        let gh = fake_gh(MADE);
        let mut other = asked();
        other.node_id = "PR_kwDOOther".into();
        for now in [None, Some(other)] {
            assert_eq!(
                post(&gh, "voce", Verdict::Approve, "b", &asked(), || now.clone()),
                Err(NOT_ASKING.into())
            );
        }
        // Nor without GitHub's id for it: no token read either.
        let mut unknown = asked();
        unknown.node_id = String::new();
        assert_eq!(
            post(&gh, "voce", Verdict::Approve, "b", &unknown, || Some(
                unknown.clone()
            )),
            Err(NOT_ASKING.into())
        );
        let calls = calls(&gh);
        assert!(!calls.contains("[api]"), "{calls}");
        assert_eq!(calls.matches("[auth]").count(), 2, "{calls}");
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_second_write_waits_for_the_first() {
        let first = Writing::start().unwrap();
        assert_eq!(Writing::start().err().as_deref(), Some(BUSY));
        // A reply waits its turn, for a while.
        assert_eq!(
            Writing::wait(Duration::from_millis(150)).err().as_deref(),
            Some(BUSY)
        );
        let done = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(first);
        });
        assert!(Writing::wait(Duration::from_secs(5)).is_ok());
        done.join().unwrap();
        assert!(Writing::start().is_ok());
    }

    #[test]
    fn the_mark_links_to_ferlo_in_either_language() {
        for lang in ["pt", "en"] {
            assert!(language::review_mark(lang).contains(&format!("]({})", review::FERLO_URL)));
        }
    }
}
