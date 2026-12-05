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
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.store(false, Ordering::Release);
    }
}

const BUSY: &str = "Something else is being sent to GitHub.";
const NOT_ASKING: &str = "That pull request no longer asks for your review.";

/// Approves the pull request at `url`, or asks for changes with `text`, as
/// `login`.
#[tauri::command]
pub async fn github_review(
    app: AppHandle,
    login: String,
    url: String,
    verdict: Verdict,
    text: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || send(&app, &login, &url, verdict, &text))
        .await
        .map_err(|e| e.to_string())?
}

fn send(
    app: &AppHandle,
    login: &str,
    url: &str,
    verdict: Verdict,
    text: &str,
) -> Result<(), String> {
    let mark = language::review_mark(language::current(&prefs::load()));
    let body = review::body(verdict, text, mark).map_err(|e| e.to_string())?;
    // Only one Ferlo read as asking this account for its review: never an
    // address the page made up.
    let state = app.state::<GithubState>();
    let pull = state.asking(login, url).ok_or(NOT_ASKING)?;
    let endpoint = review::endpoint(&pull).ok_or(NOT_ASKING)?;
    let _writing = Writing::start()?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    post(&gh, login, &endpoint, verdict, &body, &pull, || {
        state.asking(login, url).is_some()
    })
}

/// The review, made as `login`.
fn post(
    gh: &Path,
    login: &str,
    endpoint: &str,
    verdict: Verdict,
    body: &str,
    pull: &PullRequest,
    still_asking: impl Fn() -> bool,
) -> Result<(), String> {
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    // Turned off, hidden or answered elsewhere while the token was read:
    // nothing goes.
    if !still_asking() {
        return Err(NOT_ASKING.into());
    }
    // `-f` sends each value as it is: no `@file`, no placeholders.
    let event = format!("event={}", verdict.event());
    let body = format!("body={body}");
    let response = github::run_gh(
        gh,
        &[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "POST",
            endpoint,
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
        requested_at: None,
        requested_by: Some("ana".into()),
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
        you_approved: false,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::suggestion::tests::{calls, fake_gh};

    const MADE: &str = r#"{"id":80,"state":"APPROVED","html_url":"https://github.com/mt/infra-live/pull/412#pullrequestreview-80"}"#;
    const ENDPOINT: &str = "repos/mt/infra-live/pulls/412/reviews";

    #[test]
    fn a_review_is_one_post_to_the_pull_requests_reviews_as_the_named_account() {
        let gh = fake_gh(MADE);
        let body = "@file {owner}\n\nEnviado pelo [Ferlo](https://github.com/viczy-guy/cortex).";
        assert_eq!(
            post(
                &gh,
                "voce",
                ENDPOINT,
                Verdict::Approve,
                body,
                &asked(),
                || true
            ),
            Ok(())
        );
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 2, "{calls}");
        // The token is read with none in hand, and only the write carries it.
        assert!(calls.contains(
            "[auth]\n[token]\n[--hostname]\n[github.com]\n[--user]\n[voce]\ntoken=none\n"
        ));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[--method]\n[POST]\n\
             [{ENDPOINT}]\n[-f]\n[event=APPROVE]\n[-f]\n[body={body}]\n\
             token=gho_fake123\n"
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn an_answer_that_is_not_that_review_fails() {
        let gh = fake_gh(MADE);
        // Asked for changes, GitHub says approved: not what was sent.
        assert_eq!(
            post(
                &gh,
                "voce",
                ENDPOINT,
                Verdict::RequestChanges,
                "b",
                &asked(),
                || true
            ),
            Err("unexpected response from gh".into())
        );
        assert_eq!(
            post(&gh, "-x", ENDPOINT, Verdict::Approve, "b", &asked(), || {
                true
            }),
            Err("invalid GitHub login".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_request_gone_while_the_token_was_read_sends_nothing() {
        let gh = fake_gh(MADE);
        assert_eq!(
            post(
                &gh,
                "voce",
                ENDPOINT,
                Verdict::Approve,
                "b",
                &asked(),
                || false
            ),
            Err(NOT_ASKING.into())
        );
        assert!(!calls(&gh).contains("[api]"));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_second_write_waits_for_the_first() {
        let first = Writing::start().unwrap();
        assert_eq!(Writing::start().err().as_deref(), Some(BUSY));
        drop(first);
        assert!(Writing::start().is_ok());
    }

    #[test]
    fn the_mark_links_to_ferlo_in_either_language() {
        for lang in ["pt", "en"] {
            assert!(language::review_mark(lang).contains(&format!("]({})", review::FERLO_URL)));
        }
    }
}
