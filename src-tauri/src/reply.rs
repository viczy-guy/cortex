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
use serde::Serialize;
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};

/// The time to undo a reply, from its click (#261): the maintainer's
/// choice over a question, which for a short text is in the way.
const UNDO_MS: u64 = 5_000;

/// Replies Rust holds, by the island's ticket, from their check until they
/// went or failed.
static TICKETS: Mutex<BTreeMap<u64, Turn>> = Mutex::new(BTreeMap::new());

/// Where a reply is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Turn {
    /// In its time to undo, until then: an undo after it is too late, even
    /// before the reply wakes to go.
    Held(Instant),
    /// Undone in it: it never goes.
    Undone,
    /// Past it: waiting its turn, or on its way.
    Going,
}

/// Replies past their time to undo write one at a time.
static QUEUE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Tells the island where a reply is: Undo is open from `held` until
/// `until_ms` (its clock's time), and too late from `sending`. The island's
/// countdown only shows it.
pub const REPLY_EVENT: &str = "cortex://reply";

#[derive(Clone, Serialize)]
struct Told {
    ticket: u64,
    phase: &'static str,
    until_ms: u64,
}

/// How long the reply at the head of the queue waits for a review's write
/// before it: three `gh` calls at most, each with its timeout.
const TURN: Duration = Duration::from_secs(90);

/// Replies at once, at most, from their check until written: each is a
/// click with words.
const MAX_HELD: usize = 16;

/// The comments replied to lately, the latest last: their boxes open them
/// even once GitHub's answer has them no more (`open_url`).
static REPLIED: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const MAX_REPLIED: usize = 32;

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
    let body = clean_text(&text).map_err(|e| e.to_string())?;
    // Only beside a comment Ferlo read for this account, the one the box
    // showed: never a place the page made up. Fixed at the click, so a newer
    // comment meanwhile never moves it.
    let place = app
        .state::<GithubState>()
        .reply_place(&login, &key, &url)
        .ok_or(GONE)?;
    let held = Held::start(ticket, UNDO_MS)?;
    remember(&url);
    tell(&app, ticket, "held", held.until_ms);
    if !held.wait().await {
        return Err(UNDONE.into());
    }
    tell(&app, ticket, "sending", 0);
    let turn = QUEUE.lock().await;
    // The write keeps its turn and its place in `MAX_HELD` until it ends.
    tauri::async_runtime::spawn_blocking(move || {
        let _held = held;
        let _turn = turn;
        write(&app, &login, &body, &place)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn tell(app: &AppHandle, ticket: u64, phase: &'static str, until_ms: u64) {
    let told = Told {
        ticket,
        phase,
        until_ms,
    };
    let _ = app.emit_to("island", REPLY_EVENT, told);
}

/// Undoes the reply with this ticket, in its time: whether it was. The
/// island offers it only once told the reply is held.
#[tauri::command]
pub fn github_reply_undo(ticket: u64) -> bool {
    let mut tickets = tickets();
    let in_time = match tickets.get(&ticket) {
        Some(Turn::Held(until)) => Instant::now() < *until,
        Some(Turn::Undone) => true,
        _ => false,
    };
    if in_time {
        tickets.insert(ticket, Turn::Undone);
    }
    in_time
}

/// Whether a box sent a reply beside the comment at `url` (`open_url`).
pub(crate) fn replied_to(url: &str) -> bool {
    REPLIED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|known| known == url)
}

/// `url` came from Ferlo's read of the account: its box may open it later.
fn remember(url: &str) {
    let mut replied = REPLIED.lock().unwrap_or_else(|e| e.into_inner());
    replied.retain(|known| known != url);
    if replied.len() >= MAX_REPLIED {
        replied.pop_front();
    }
    replied.push_back(url.to_owned());
}

fn write(app: &AppHandle, login: &str, body: &str, place: &Place) -> Result<(), String> {
    // Told "sent": it waits for a write on its way rather than fail.
    let _writing = Writing::wait(TURN)?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    let state = app.state::<GithubState>();
    post(&gh, login, body, place, || state.connected(login))
}

fn tickets() -> std::sync::MutexGuard<'static, BTreeMap<u64, Turn>> {
    TICKETS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A reply, by its ticket, from its check until it went or failed: it
/// counts against `MAX_HELD` all that time. Its time to undo ends at
/// `until`, `until_ms` on the clock the island reads.
struct Held {
    ticket: u64,
    until: Instant,
    until_ms: u64,
}

impl Held {
    fn start(ticket: u64, ms: u64) -> Result<Self, String> {
        let mut tickets = tickets();
        // The island never sends one twice.
        if tickets.contains_key(&ticket) {
            return Err("unexpected reply ticket".into());
        }
        if tickets.len() >= MAX_HELD {
            return Err("Too many replies are waiting.".into());
        }
        let time = Duration::from_millis(ms);
        let until = Instant::now() + time;
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        tickets.insert(ticket, Turn::Held(until));
        Ok(Self {
            ticket,
            until,
            until_ms: u64::try_from(now_ms + time.as_millis()).unwrap_or(u64::MAX),
        })
    }

    /// Waits for its time to end: whether the reply goes, not undone in it.
    async fn wait(&self) -> bool {
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() || tickets().get(&self.ticket) == Some(&Turn::Undone) {
                break;
            }
            tokio::time::sleep(left.min(Duration::from_millis(100))).await;
        }
        // Decided under the lock: an undo from now on is too late, and says so.
        let mut tickets = tickets();
        let goes = matches!(tickets.get(&self.ticket), Some(Turn::Held(_)));
        if goes {
            tickets.insert(self.ticket, Turn::Going);
        }
        goes
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        tickets().remove(&self.ticket);
    }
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
            // Turned off or hidden while it was asked: nothing goes.
            if !connected() {
                return Err(NOT_CONNECTED.into());
            }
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
    const ON_PULL: &str = r#"{"data":{"node":{"pullRequest":{"id":"PR_kwDOA1b2c35Rja3q"},"issue":{"id":"PR_kwDOA1b2c35Rja3q"}},"addComment":{"subject":{"id":"PR_kwDOA1b2c35Rja3q"},"commentEdge":{"node":{"id":"IC_kwDOnew"}}}}}"#;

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
    fn an_account_gone_while_its_conversation_was_asked_sends_nothing() {
        let gh = fake_gh(ON_PULL);
        let asked = std::cell::Cell::new(0);
        // Still read when the token comes; gone by the time the place is known.
        let connected = || {
            asked.set(asked.get() + 1);
            asked.get() == 1
        };
        assert_eq!(
            post(&gh, "voce", "b", &conversation(), connected),
            Err(NOT_CONNECTED.into())
        );
        assert!(!calls(&gh).contains("[body=b]"));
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
        let run = |held: &Held| tauri::async_runtime::block_on(held.wait());
        // Left alone, it goes; an undo then is too late, and says so.
        let held = Held::start(9_001, 200).unwrap();
        assert!(run(&held));
        assert!(!github_reply_undo(9_001));
        drop(held);
        // Past its time, an undo is too late even before the reply wakes.
        let held = Held::start(9_005, 0).unwrap();
        assert!(!github_reply_undo(9_005) && run(&held));
        drop(held);
        // Undone in its time: it never goes, and ends then, not at its time.
        let held = Held::start(9_002, 60_000).unwrap();
        let (goes, undone) = tauri::async_runtime::block_on(async {
            tokio::join!(held.wait(), async {
                tokio::task::yield_now().await;
                github_reply_undo(9_002)
            })
        });
        assert!(!goes && undone);
        drop(held);
        // Undoing one Rust does not hold: nothing, and nothing kept for later.
        assert!(!github_reply_undo(9_003));
        drop(Held::start(9_003, 0).unwrap());
        // A ticket in use is refused, even once past its time to undo.
        let held = Held::start(9_004, 0).unwrap();
        assert!(run(&held));
        assert!(Held::start(9_004, 0).is_err());
        drop(held);
        // So many at once, held, undone or on their way, another is refused until one ends.
        let many: Vec<Held> = (0..MAX_HELD as u64)
            .map(|n| Held::start(9_100 + n, if n == 0 { 0 } else { 60_000 }).unwrap())
            .collect();
        assert!(run(&many[0]) && github_reply_undo(9_101));
        assert!(Held::start(9_200, 0).is_err());
        drop(many);
        assert!(Held::start(9_200, 0).is_ok());
        assert!(tickets().is_empty());
    }

    #[test]
    fn a_box_opens_only_the_comments_it_replied_to_lately() {
        let url = |n: usize| format!("https://github.com/o/r/pull/1#issuecomment-{n}");
        assert!(!replied_to(&url(0)));
        for n in 0..=MAX_REPLIED {
            remember(&url(n));
        }
        assert!(!replied_to(&url(0)) && replied_to(&url(1)));
        // Replied to again, it is the latest: the oldest other goes first.
        remember(&url(1));
        remember(&url(MAX_REPLIED + 1));
        assert!(replied_to(&url(1)) && !replied_to(&url(2)));
    }
}
