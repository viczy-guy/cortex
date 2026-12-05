//! Replying to a comment from its box in the island (#261): a write to
//! GitHub on a click, as the account whose notice it is, beside the comment
//! Ferlo read; it goes once the time to undo it is over (ADR 0007).

use crate::{
    github::{self, GhError, GithubState},
    review::Writing,
};
use cortex_core::{
    reply::{self, Place},
    suggestion::clean_text,
};
use std::{collections::BTreeMap, path::Path, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};

/// The time to undo a reply, from its click (#261): the maintainer's
/// choice over a question, which for a short text is in the way.
const UNDO_MS: u64 = 5_000;

/// Replies in their time to undo, by the island's ticket: whether undone.
static WAITING: Mutex<BTreeMap<u64, bool>> = Mutex::new(BTreeMap::new());

const GONE: &str = "That comment is no longer in sight.";
const UNDONE: &str = "The reply was undone.";
const NOT_CONNECTED: &str = "That GitHub account is not connected.";

/// Replies with `text`, as `login`, beside the comment the box with this
/// notice (`key`) showed (`url`): where is fixed now, and the reply goes
/// once its time to undo is over, unless `github_reply_undo` came first.
#[tauri::command]
pub async fn github_reply(
    app: AppHandle,
    login: String,
    key: String,
    url: String,
    text: String,
    ticket: u64,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || send(&app, &login, &key, &url, &text, ticket))
        .await
        .map_err(|e| e.to_string())?
}

/// Undoes the reply with this ticket: whether it was in time, and never goes.
#[tauri::command]
pub fn github_reply_undo(ticket: u64) -> bool {
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    waiting
        .get_mut(&ticket)
        .map(|undone| *undone = true)
        .is_some()
}

fn send(
    app: &AppHandle,
    login: &str,
    key: &str,
    url: &str,
    text: &str,
    ticket: u64,
) -> Result<(), String> {
    let body = clean_text(text).map_err(|e| e.to_string())?;
    // Only beside a comment Ferlo read for this account, the one the box
    // showed: never a place the page made up. Fixed at the click, so a new
    // comment meanwhile never moves it.
    let state = app.state::<GithubState>();
    let place = state.reply_place(login, key, url).ok_or(GONE)?;
    if !held(ticket, UNDO_MS)? {
        return Err(UNDONE.into());
    }
    let _writing = Writing::start()?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    post(&gh, login, &body, &place, || state.connected(login))
}

/// Holds the reply with `ticket` for `ms`: whether it goes, not undone.
fn held(ticket: u64, ms: u64) -> Result<bool, String> {
    let waiting = || WAITING.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut waiting = waiting();
        // A ticket in use, maybe undone: the island never sends one twice.
        if waiting.contains_key(&ticket) {
            return Err("unexpected reply ticket".into());
        }
        waiting.insert(ticket, false);
    }
    const STEP_MS: u64 = 100;
    for _ in 0..ms.div_ceil(STEP_MS) {
        std::thread::sleep(Duration::from_millis(STEP_MS));
        if waiting().get(&ticket) == Some(&true) {
            break;
        }
    }
    // Taken out under the lock: an undo from now on is too late, and says so.
    Ok(waiting().remove(&ticket) == Some(false))
}

/// The reply, made as `login` at `place`; `connected` says whether Ferlo
/// still reads that account.
fn post(
    gh: &Path,
    login: &str,
    body: &str,
    place: &Place,
    connected: impl Fn() -> bool,
) -> Result<(), String> {
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    // Turned off or hidden while the token was read: nothing goes.
    if !connected() {
        return Err(NOT_CONNECTED.into());
    }
    let run = |args: &[&str]| github::run_gh(gh, args, Some(&token)).map_err(|GhError(e)| e);
    // `-f` sends each value as a string, as it is: no `@file`, no
    // placeholders; in GraphQL, all but `query` are its variables.
    let body = format!("body={body}");
    let made = match place {
        Place::Line { repo, number, top } => {
            let path = reply::replies_path(repo, *number, *top);
            let answer = run(&[
                "api",
                "--hostname",
                "github.com",
                "--method",
                "POST",
                &path,
                "-f",
                &body,
            ])?;
            reply::replied(&answer, *top)
        }
        Place::Pull { comment } | Place::Issue { comment } => {
            let query = format!("query={}", reply::SUBJECT);
            let id = format!("id={comment}");
            let answer = run(&[
                "api",
                "--hostname",
                "github.com",
                "graphql",
                "-f",
                &query,
                "-f",
                &id,
            ])?;
            let subject = reply::subject(&answer).ok_or(GONE)?;
            let query = format!("query={}", reply::COMMENT);
            let id = format!("id={subject}");
            let answer = run(&[
                "api",
                "--hostname",
                "github.com",
                "graphql",
                "-f",
                &query,
                "-f",
                &id,
                "-f",
                &body,
            ])?;
            reply::commented(&answer, &subject)
        }
    };
    if made {
        Ok(())
    } else {
        Err("unexpected response from gh".into())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::suggestion::tests::{calls, fake_gh};

    fn line() -> Place {
        Place::Line {
            repo: "o/loja-web".into(),
            number: 91,
            top: 70,
        }
    }

    fn conversation() -> Place {
        Place::Pull {
            comment: "IC_kwDOA1b2c35Rja3q".into(),
        }
    }

    /// One answer for both questions a reply in a conversation asks.
    const ON_PULL: &str = r#"{"data":{"node":{"issue":{"id":"PR_kwDOA1b2c35Rja3q"}},"addComment":{"subject":{"id":"PR_kwDOA1b2c35Rja3q"}}}}"#;

    #[test]
    fn a_reply_on_a_line_is_one_write_to_its_conversation_as_the_named_account() {
        let gh = fake_gh(r#"{"id":80,"in_reply_to_id":70}"#);
        let body = "@file {owner} $id: boa, vou trocar.";
        assert_eq!(post(&gh, "voce", body, &line(), || true), Ok(()));
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 2, "{calls}");
        // The token is read with none in hand, and only the write carries it.
        assert!(calls.contains(
            "[auth]\n[token]\n[--hostname]\n[github.com]\n[--user]\n[voce]\ntoken=none\n"
        ));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[--method]\n[POST]\n\
             [repos/o/loja-web/pulls/91/comments/70/replies]\n[-f]\n[body={body}]\n\
             token=gho_fake123\n"
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_reply_in_a_conversation_goes_where_githubs_id_for_the_comment_is() {
        let gh = fake_gh(ON_PULL);
        assert_eq!(post(&gh, "voce", "Boa.", &conversation(), || true), Ok(()));
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 3, "{calls}");
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[graphql]\n[-f]\n[query={}]\n\
             [-f]\n[id=IC_kwDOA1b2c35Rja3q]\ntoken=gho_fake123\n",
            reply::SUBJECT
        )));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[graphql]\n[-f]\n[query={}]\n\
             [-f]\n[id=PR_kwDOA1b2c35Rja3q]\n[-f]\n[body=Boa.]\ntoken=gho_fake123\n",
            reply::COMMENT
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn an_answer_for_another_place_fails() {
        let gh = fake_gh(r#"{"id":80,"in_reply_to_id":71}"#);
        assert_eq!(
            post(&gh, "voce", "b", &line(), || true),
            Err("unexpected response from gh".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
        // Made on another pull request than the comment is on.
        let gh = fake_gh(&ON_PULL.replacen(
            r#""subject":{"id":"PR_kwDOA1b2c35Rja3q"}"#,
            r#""subject":{"id":"PR_kwDOOther"}"#,
            1,
        ));
        assert_eq!(
            post(&gh, "voce", "b", &conversation(), || true),
            Err("unexpected response from gh".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_comment_gone_or_an_account_gone_sends_nothing() {
        let gh = fake_gh(r#"{"data":{"node":null}}"#);
        assert_eq!(
            post(&gh, "voce", "b", &conversation(), || true),
            Err(GONE.into())
        );
        assert!(!calls(&gh).contains("[body=b]"));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
        let gh = fake_gh(ON_PULL);
        for place in [line(), conversation()] {
            assert_eq!(
                post(&gh, "voce", "b", &place, || false),
                Err(NOT_CONNECTED.into())
            );
        }
        assert_eq!(
            post(&gh, "-x", "b", &line(), || true),
            Err("invalid GitHub login".into())
        );
        assert!(!calls(&gh).contains("[api]"));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_reply_goes_after_its_time_unless_undone_in_it() {
        assert_eq!(held(9_001, 200), Ok(true));
        // Undone in its time: it never goes.
        let undo = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            github_reply_undo(9_002)
        });
        assert_eq!(held(9_002, 2_000), Ok(false));
        assert!(undo.join().unwrap());
        // Too late, or a ticket never sent: nothing to undo.
        assert!(!github_reply_undo(9_001) && !github_reply_undo(9_003));
        // A ticket in use is refused.
        let first = std::thread::spawn(|| held(9_004, 300));
        std::thread::sleep(Duration::from_millis(50));
        assert!(held(9_004, 100).is_err());
        assert_eq!(first.join().unwrap(), Ok(true));
    }
}
