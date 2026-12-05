//! Asking Atlantis from the island (#163): `atlantis plan`, or `atlantis
//! apply` once confirmed, as a comment on the pull request, on a click, as
//! the account the island named, for the plan it showed (ADR 0007).
//! Atlantis decides the rest: its rules still stand.

use crate::{
    github::{self, GhError, GithubState},
    review::Writing,
};
use cortex_core::{atlantis::ask::Ask, reply};
use std::path::Path;
use tauri::{AppHandle, Manager};

const MOVED: &str = "That plan moved on GitHub since.";

/// Asks Atlantis for `ask` on the pull request at `url`, as `login`: the
/// plan it showed (`planned_at`), all of it or one project (`project`,
/// Atlantis's id for it).
#[tauri::command]
pub async fn github_atlantis(
    app: AppHandle,
    login: String,
    url: String,
    planned_at: String,
    ask: Ask,
    project: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<GithubState>();
        // Only a pull request Ferlo reads for that account, with that plan
        // still on it: never an address the page made up, nor words it wrote.
        let place = || state.atlantis_place(&login, &url, &planned_at, ask, project.as_deref());
        let (id, body) = place().ok_or(MOVED)?;
        let _writing = Writing::start()?;
        let gh = github::find_gh().ok_or("GitHub CLI not found")?;
        post(&gh, &login, &id, &body, place)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The comment, made as `login` on GitHub's own id for the pull request;
/// `now` is where and what Ferlo reads for it by then.
fn post(
    gh: &Path,
    login: &str,
    id: &str,
    body: &str,
    now: impl Fn() -> Option<(String, String)>,
) -> Result<(), String> {
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    // Turned off, hidden, another plan, or another pull request at that
    // address while the token was read: nothing goes.
    if now().is_none_or(|again| again.0 != id || again.1 != body) {
        return Err(MOVED.into());
    }
    // `-f` sends each value as a string, as it is: no `@file`, no placeholders.
    let query = format!("query={}", reply::COMMENT);
    let id_field = format!("id={id}");
    let body_field = format!("body={body}");
    let args = [
        "api",
        "--hostname",
        "github.com",
        "graphql",
        "-f",
        &query,
        "-f",
        &id_field,
        "-f",
        &body_field,
    ];
    let response = github::run_gh(gh, &args, Some(&token)).map_err(|GhError(e)| e)?;
    if reply::commented(&response, id) {
        Ok(())
    } else {
        Err("unexpected response from gh".into())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::suggestion::tests::{calls, fake_gh};

    const ID: &str = "PR_kwDOA1b2c35Rja3q";
    const MADE: &str = r#"{"data":{"addComment":{"subject":{"id":"PR_kwDOA1b2c35Rja3q"},"commentEdge":{"node":{"id":"IC_kwDOA1b2c36Xa"}}}}}"#;

    fn here(body: &str) -> Option<(String, String)> {
        Some((ID.into(), body.into()))
    }

    #[test]
    fn an_apply_is_one_comment_on_the_pull_requests_own_id_as_the_named_account() {
        let gh = fake_gh(MADE);
        let body = "atlantis apply -p prod_iam";
        assert_eq!(post(&gh, "voce", ID, body, || here(body)), Ok(()));
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 2, "{calls}");
        // The token is read with none in hand, and only the write carries it.
        assert!(calls.contains(
            "[auth]\n[token]\n[--hostname]\n[github.com]\n[--user]\n[voce]\ntoken=none\n"
        ));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[graphql]\n[-f]\n[query={}]\n\
             [-f]\n[id={ID}]\n[-f]\n[body={body}]\ntoken=gho_fake123\n",
            reply::COMMENT
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_plan_moved_or_a_pull_request_gone_while_the_token_was_read_sends_nothing() {
        let gh = fake_gh(MADE);
        let body = "atlantis apply";
        for now in [
            None,
            Some(("PR_kwDOOther".into(), body.into())),
            here("atlantis plan"),
        ] {
            assert_eq!(
                post(&gh, "voce", ID, body, || now.clone()),
                Err(MOVED.into())
            );
        }
        let calls = calls(&gh);
        assert!(!calls.contains("[api]"), "{calls}");
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn an_answer_for_another_pull_request_or_a_bad_login_fails() {
        let gh = fake_gh(&MADE.replace(ID, "PR_kwDOOther"));
        assert_eq!(
            post(&gh, "voce", ID, "atlantis plan", || here("atlantis plan")),
            Err("unexpected response from gh".into())
        );
        assert_eq!(
            post(&gh, "-x", ID, "atlantis plan", || here("atlantis plan")),
            Err("invalid GitHub login".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }
}
