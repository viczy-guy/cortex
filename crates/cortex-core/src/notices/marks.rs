//! What GitHub's notifications mark for the user that its searches cannot
//! tell (#260): a mention, a comment on their pull request, an assignment;
//! and the words behind them, read once. Only read: nothing here marks a
//! notification read.

use super::{is_repo_name, NoticeKind};
use crate::github::{Change, PullRequest};
use crate::session::truncate;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Notifications that become notices, at most (#260).
pub const MAX_MARKS: usize = 20;

/// What GitHub's notifications mark for the user that its searches cannot
/// tell (#260): a mention, a comment on their pull request, an assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// [`NoticeKind::Mention`], [`NoticeKind::Comment`] or [`NoticeKind::Assigned`].
    pub kind: NoticeKind,
    /// A team the user is in was mentioned, not the user.
    pub team: bool,
    /// GitHub's thread: one per pull request or issue.
    pub thread: String,
    pub repo: String,
    pub number: u64,
    /// On a pull request, not an issue.
    pub pull: bool,
    pub title: String,
    /// The pull request or issue on github.com.
    pub url: String,
    /// Its latest comment, as the API path its words are read from; none
    /// for an assignment, which shows no words.
    pub comment: Option<String>,
    pub updated_at: String,
}

/// The unread mentions, comments on the user's pull requests and
/// assignments among GitHub's notifications, each thread once (GitHub lists
/// the newest first). Only read: nothing here marks them read.
pub fn parse_marks(json: &str) -> Vec<Mark> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut marks: Vec<Mark> = Vec::new();
    for n in items.iter().filter(|n| n["unread"] == true) {
        let subject = &n["subject"];
        let pull = subject["type"] == "PullRequest";
        let comment = subject["latest_comment_url"].as_str().and_then(api_comment);
        let reason = n["reason"].as_str().unwrap_or_default();
        let kind = match reason {
            "mention" | "team_mention" if pull || subject["type"] == "Issue" => NoticeKind::Mention,
            // A comment on a pull request of the user's: its author's thread.
            "author" if pull && comment.is_some() => NoticeKind::Comment,
            "assign" if pull => NoticeKind::Assigned,
            _ => continue,
        };
        let Some(thread) = n["id"].as_str().filter(|id| is_number(id, 24)) else {
            continue;
        };
        let Some(repo) = n["repository"]["full_name"]
            .as_str()
            .filter(|r| is_repo_name(r))
        else {
            continue;
        };
        let Some(number) = subject["url"]
            .as_str()
            .and_then(|url| subject_number(url, repo, pull))
        else {
            continue;
        };
        let Some(updated_at) = n["updated_at"].as_str().filter(|t| is_time(t)) else {
            continue;
        };
        if marks.iter().any(|m| m.thread == thread) {
            continue;
        }
        let title = truncate(
            &one_line(subject["title"].as_str().unwrap_or_default()),
            200,
        );
        marks.push(Mark {
            kind,
            team: reason == "team_mention",
            thread: thread.into(),
            repo: repo.into(),
            number,
            pull,
            title,
            url: format!(
                "https://github.com/{repo}/{}/{number}",
                if pull { "pull" } else { "issues" }
            ),
            comment: comment.filter(|_| kind != NoticeKind::Assigned),
            updated_at: updated_at.into(),
        });
        if marks.len() == MAX_MARKS {
            break;
        }
    }
    marks
}

/// Digits only, at most `max` of them: an id GitHub gives.
fn is_number(text: &str, max: usize) -> bool {
    (1..=max).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// "2026-12-05T10:00:00Z", as GitHub writes a time.
fn is_time(text: &str) -> bool {
    text.len() <= 25
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-:.+".contains(&b))
}

/// Control characters and runs of spaces made one space, trimmed.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The number in a notification's subject, an API address of `repo`'s:
/// ".../repos/o/r/pulls/412".
fn subject_number(url: &str, repo: &str, pull: bool) -> Option<u64> {
    let rest = url.strip_prefix("https://api.github.com/repos/")?;
    let named = rest.get(..repo.len())?;
    if !named.eq_ignore_ascii_case(repo) {
        return None;
    }
    let number = rest[repo.len()..].strip_prefix(if pull { "/pulls/" } else { "/issues/" })?;
    is_number(number, 12)
        .then(|| number.parse().ok())
        .flatten()
        .filter(|n| *n > 0)
}

/// A comment's API address as a notification gives it, made the path
/// `gh api` reads: a comment on a pull request or an issue, or on a line
/// of code.
fn api_comment(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://api.github.com/")?;
    let parts: Vec<&str> = path.split('/').collect();
    let [repos, owner, name, kind, comments, id] = parts[..] else {
        return None;
    };
    (repos == "repos"
        && is_repo_name(&format!("{owner}/{name}"))
        && matches!(kind, "issues" | "pulls")
        && comments == "comments"
        && is_number(id, 20))
    .then(|| path.to_owned())
}

/// The API path of a review that asks for changes on a pull request of the
/// user's, for its words (#260).
pub fn review_path(pull: &PullRequest, change: &Change) -> Option<String> {
    let id = change.review?;
    is_repo_name(&pull.repo)
        .then(|| format!("repos/{}/pulls/{}/reviews/{id}", pull.repo, pull.number))
}

/// Whose words a notice shows (#260), read once from GitHub's API: a
/// comment, or a review that asks for changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    pub by: String,
    /// An app's (Atlantis's, a CI's): its comments are no news.
    pub bot: bool,
    /// They name the user: "@login"; a team: "@org/team".
    pub mentions: bool,
    pub teams: bool,
    /// On one line, a reply's quoted lines left out, cut.
    pub text: String,
    pub url: String,
    pub at: Option<String>,
    /// On a line of code: the file, and the line; and the review it came
    /// in, which may be a change request told already.
    pub file: Option<String>,
    pub line: Option<u64>,
    pub review: Option<u64>,
    /// Where a reply to it goes (#261): GitHub's own id for it; on a line of
    /// code, the comment that opened its conversation (itself, or the one it
    /// answers).
    pub node_id: Option<String>,
    pub top: Option<u64>,
}

/// Words, at most: two lines of a box.
const MAX_QUOTE_CHARS: usize = 280;

/// A comment or review as `gh api` returns it; `login` is the user, for
/// whether it names them.
pub fn parse_quote(json: &str, login: &str) -> Option<Quote> {
    let v: Value = serde_json::from_str(json).ok()?;
    let by = v["user"]["login"].as_str().filter(|by| {
        // An app's login ends in "[bot]".
        crate::github::is_valid_login(by.strip_suffix("[bot]").unwrap_or(by))
    })?;
    let url = v["html_url"]
        .as_str()
        .filter(|url| crate::github::is_github_url(url))?;
    let body = v["body"].as_str().unwrap_or_default();
    // A reply's own words, not the lines it quotes.
    let own: Vec<&str> = body
        .lines()
        .filter(|line| !line.trim_start().starts_with('>'))
        .collect();
    let at = ["created_at", "submitted_at"]
        .iter()
        .find_map(|field| v[field].as_str().filter(|t| is_time(t)))
        .map(str::to_owned);
    Some(Quote {
        by: by.into(),
        bot: v["user"]["type"] == "Bot",
        mentions: names(body, login),
        teams: names_team(body),
        text: truncate(&one_line(&own.join(" ")), MAX_QUOTE_CHARS),
        url: url.into(),
        at,
        file: v["path"]
            .as_str()
            .map(one_line)
            .filter(|path| !path.is_empty() && path.chars().count() <= 255),
        line: v["line"]
            .as_u64()
            .or_else(|| v["original_line"].as_u64())
            .filter(|line| *line > 0),
        review: v["pull_request_review_id"].as_u64().filter(|id| *id > 0),
        node_id: v["node_id"]
            .as_str()
            .filter(|id| crate::github::is_node_id(id))
            .map(str::to_owned),
        top: v["in_reply_to_id"]
            .as_u64()
            .or_else(|| v["id"].as_u64())
            .filter(|id| *id > 0),
    })
}

/// Whether `text` names `login` as GitHub does: "@login", not inside a
/// longer name.
fn names(text: &str, login: &str) -> bool {
    let (text, login) = (text.to_ascii_lowercase(), login.to_ascii_lowercase());
    let at = format!("@{login}");
    text.match_indices(&at).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + at.len()..].chars().next();
        let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        !before.is_some_and(part) && !after.is_some_and(|c| part(c) || c == '/')
    })
}

/// Whether `text` names a team as GitHub does: "@org/team", not inside a
/// longer word or an address.
fn names_team(text: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    text.match_indices('@').any(|(i, _)| {
        let rest = &text[i + 1..];
        let org = rest.find(|c: char| !word(c)).unwrap_or(rest.len());
        let team = rest[org..].strip_prefix('/').map_or(0, |team| {
            team.find(|c: char| !word(c)).unwrap_or(team.len())
        });
        !text[..i].chars().next_back().is_some_and(word) && org > 0 && team > 0
    })
}

/// Words read per check; the rest wait for the next (#260).
pub const MAX_QUOTE_FETCH: usize = 3;
/// Words that could not be read are asked for again after this long.
const QUOTE_RETRY_MS: u64 = 5 * 60 * 1000;

/// The words read, per account and API path, kept while their notices stand.
#[derive(Debug, Default)]
pub struct QuoteCache {
    /// "login\npath" → when it was read, and what came.
    read: BTreeMap<String, (u64, Option<Quote>)>,
}

impl QuoteCache {
    pub const fn new() -> Self {
        Self {
            read: BTreeMap::new(),
        }
    }

    fn key(login: &str, path: &str) -> String {
        format!("{}\n{path}", login.to_ascii_lowercase())
    }

    /// Forgets `login`'s words for any path but these, and gives the paths
    /// to read now, in their order: never read, or not read
    /// [`QUOTE_RETRY_MS`] ago; at most `limit`.
    pub fn due(&mut self, login: &str, paths: &[String], now_ms: u64, limit: usize) -> Vec<String> {
        let prefix = Self::key(login, "");
        let keep: BTreeSet<String> = paths.iter().map(|p| Self::key(login, p)).collect();
        self.read
            .retain(|key, _| !key.starts_with(&prefix) || keep.contains(key));
        let mut due: Vec<String> = Vec::new();
        for path in paths {
            let fresh = match self.read.get(&Self::key(login, path)) {
                None => true,
                Some((at, None)) => now_ms.saturating_sub(*at) >= QUOTE_RETRY_MS,
                Some(_) => false,
            };
            if fresh && !due.contains(path) && due.len() < limit {
                due.push(path.clone());
            }
        }
        due
    }

    /// What came for `path`: its words, or `None` when they could not be read.
    pub fn record(&mut self, login: &str, path: &str, quote: Option<Quote>, now_ms: u64) {
        self.read.insert(Self::key(login, path), (now_ms, quote));
    }

    /// The words read for these paths; a path not read yet is left out.
    pub fn words(&self, login: &str, paths: &[String]) -> BTreeMap<String, Option<Quote>> {
        paths
            .iter()
            .filter_map(|path| {
                let (_, quote) = self.read.get(&Self::key(login, path))?;
                Some((path.clone(), quote.clone()))
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    /// A notification as GitHub's REST API lists it.
    pub(crate) fn notification(
        id: &str,
        reason: &str,
        kind: &str,
        subject: &str,
        comment: Value,
    ) -> Value {
        json!({
            "id": id,
            "unread": true,
            "reason": reason,
            "updated_at": "2026-12-05T10:00:00Z",
            "repository": {"full_name": "o/loja-web"},
            "subject": {"title": "Fila\u{7} de  jobs", "type": kind, "url": format!("https://api.github.com/repos/o/loja-web/{subject}"), "latest_comment_url": comment},
        })
    }

    /// A comment as GitHub's REST API returns it.
    pub(crate) fn comment(by: &str, body: &str) -> Value {
        json!({
            "id": 77,
            "node_id": "IC_kwDOA1b2c35Rja3q",
            "user": {"login": by, "type": "User"},
            "body": body,
            "html_url": "https://github.com/o/loja-web/pull/91#issuecomment-77",
            "created_at": "2026-12-05T10:01:00Z",
        })
    }

    #[test]
    fn mentions_comments_on_your_pulls_and_assignments_come_from_the_notifications() {
        let comment = json!("https://api.github.com/repos/o/loja-web/issues/comments/77");
        let review = json!("https://api.github.com/repos/o/loja-web/pulls/comments/78");
        let mut read = notification("9", "mention", "PullRequest", "pulls/94", comment.clone());
        read["unread"] = json!(false);
        let list = json!([
            notification("1", "mention", "PullRequest", "pulls/88", comment.clone()),
            notification("2", "team_mention", "Issue", "issues/12", Value::Null),
            notification("3", "author", "PullRequest", "pulls/91", review.clone()),
            // A review or a state change on your pull request: no comment to tell.
            notification(
                "4",
                "author",
                "PullRequest",
                "pulls/92",
                json!("https://api.github.com/repos/o/loja-web/pulls/92")
            ),
            // An assignment shows no words: its thread's comments are not read.
            notification("5", "assign", "PullRequest", "pulls/93", comment.clone()),
            // Read already, or for what other searches tell.
            read,
            notification(
                "6",
                "review_requested",
                "PullRequest",
                "pulls/95",
                Value::Null
            ),
            notification("7", "ci_activity", "CheckSuite", "", Value::Null),
            // Each thread once.
            notification("1", "mention", "PullRequest", "pulls/88", comment.clone()),
            // Odd ones: dropped.
            notification("x", "mention", "PullRequest", "pulls/96", Value::Null),
            notification("8", "mention", "PullRequest", "issues/97", Value::Null),
        ]);
        let marks = parse_marks(&list.to_string());
        let told: Vec<(&str, NoticeKind, u64, &str)> = marks
            .iter()
            .map(|m| (m.thread.as_str(), m.kind, m.number, m.url.as_str()))
            .collect();
        assert_eq!(
            told,
            [
                (
                    "1",
                    NoticeKind::Mention,
                    88,
                    "https://github.com/o/loja-web/pull/88"
                ),
                (
                    "2",
                    NoticeKind::Mention,
                    12,
                    "https://github.com/o/loja-web/issues/12"
                ),
                (
                    "3",
                    NoticeKind::Comment,
                    91,
                    "https://github.com/o/loja-web/pull/91"
                ),
                (
                    "5",
                    NoticeKind::Assigned,
                    93,
                    "https://github.com/o/loja-web/pull/93"
                ),
            ]
        );
        assert_eq!(
            marks[0].comment.as_deref(),
            Some("repos/o/loja-web/issues/comments/77")
        );
        assert_eq!(
            marks[2].comment.as_deref(),
            Some("repos/o/loja-web/pulls/comments/78")
        );
        assert_eq!(marks[3].comment, None);
        assert!(marks[1].team && !marks[0].team);
        assert!(marks[0].pull && !marks[1].pull);
        assert_eq!(marks[0].title, "Fila de jobs");
        // Another repository's address, or a path out of the API: no mark, or no words.
        let mut other = notification("1", "mention", "PullRequest", "pulls/88", Value::Null);
        other["subject"]["url"] = json!("https://api.github.com/repos/x/y/pulls/88");
        let mut away = notification(
            "2",
            "mention",
            "PullRequest",
            "pulls/88",
            json!("https://api.github.com/repos/o/loja-web/issues/comments/../../x"),
        );
        away["id"] = json!("2");
        let marks = parse_marks(&json!([other, away]).to_string());
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].comment, None);
        assert!(parse_marks("not json").is_empty() && parse_marks("{}").is_empty());
        let many: Vec<Value> = (1..=30)
            .map(|i| {
                notification(
                    &i.to_string(),
                    "assign",
                    "PullRequest",
                    &format!("pulls/{i}"),
                    Value::Null,
                )
            })
            .collect();
        assert_eq!(
            parse_marks(&Value::Array(many).to_string()).len(),
            MAX_MARKS
        );
    }

    #[test]
    fn a_comments_words_are_one_line_without_what_it_quotes() {
        let mut v = comment(
            "carla",
            "> o que você disse\r\nIsso não quebra no Windows?\n\nO caminho usa barra. @Me",
        );
        v["path"] = json!("src/paths.rs");
        v["line"] = json!(42);
        v["pull_request_review_id"] = json!(6_177_299_554_u64);
        v["in_reply_to_id"] = json!(70);
        let q = parse_quote(&v.to_string(), "me").unwrap();
        assert_eq!(q.by, "carla");
        assert_eq!(q.review, Some(6_177_299_554));
        // A reply goes to GitHub's id for it; on a line, to the conversation's first comment.
        assert_eq!(
            (q.node_id.as_deref(), q.top),
            (Some("IC_kwDOA1b2c35Rja3q"), Some(70))
        );
        assert_eq!(
            q.text,
            "Isso não quebra no Windows? O caminho usa barra. @Me"
        );
        assert!(q.mentions && !q.bot && !q.teams);
        assert_eq!(
            (q.file.as_deref(), q.line),
            (Some("src/paths.rs"), Some(42))
        );
        assert_eq!(q.at.as_deref(), Some("2026-12-05T10:01:00Z"));
        // An app's, a review's time, words cut.
        let mut v = comment("atlantis-acme[bot]", &"x".repeat(400));
        v["user"]["type"] = json!("Bot");
        v["submitted_at"] = v["created_at"].take();
        v["node_id"] = json!("IC_x\ny");
        let q = parse_quote(&v.to_string(), "me").unwrap();
        assert!(q.bot && !q.mentions);
        assert_eq!((q.node_id, q.top), (None, Some(77)));
        assert_eq!(q.text.chars().count(), MAX_QUOTE_CHARS + 1);
        assert!(q.text.ends_with('…'));
        assert_eq!(q.at.as_deref(), Some("2026-12-05T10:01:00Z"));
        // Somebody else, or an email: not the user.
        for body in ["@meow", "@me-too", "@me/team", "me@me.com", "@m"] {
            let v = comment("carla", body);
            assert!(
                !parse_quote(&v.to_string(), "me").unwrap().mentions,
                "{body}"
            );
        }
        assert!(
            parse_quote(&comment("carla", "(@me)").to_string(), "me")
                .unwrap()
                .mentions
        );
        // A team, as GitHub names one; not an address, nor a lone "@".
        let teams = |body: &str| {
            parse_quote(&comment("carla", body).to_string(), "me")
                .unwrap()
                .teams
        };
        assert!(teams("@acme/infra, olhem") && teams("cc (@acme/sre-br)"));
        assert!(
            !teams("x@acme/infra") && !teams("@acme/") && !teams("@/infra") && !teams("@ acme/x")
        );
        // No author, a link off GitHub: no words.
        assert_eq!(parse_quote(&comment("-x", "hi").to_string(), "me"), None);
        let mut off = comment("carla", "hi");
        off["html_url"] = json!("https://evil.example/x");
        assert_eq!(parse_quote(&off.to_string(), "me"), None);
    }

    #[test]
    fn words_are_read_a_few_a_check_kept_while_needed_and_tried_again_later() {
        let mut cache = QuoteCache::new();
        let paths: Vec<String> = (1..=5)
            .map(|i| format!("repos/o/r/issues/comments/{i}"))
            .collect();
        let due = cache.due("Me", &paths, 0, MAX_QUOTE_FETCH);
        assert_eq!(due, paths[..MAX_QUOTE_FETCH]);
        // An account's first answer reads them all (#260).
        assert_eq!(cache.due("Me", &paths, 0, MAX_MARKS), paths);
        let quote = parse_quote(&comment("carla", "oi").to_string(), "me");
        cache.record("me", &paths[0], quote.clone(), 0);
        cache.record("me", &paths[1], None, 0);
        cache.record("me", &paths[2], quote.clone(), 0);
        assert_eq!(cache.due("me", &paths, 1000, MAX_QUOTE_FETCH), paths[3..]);
        let words = cache.words("me", &paths);
        assert_eq!(words.len(), 3);
        assert_eq!(words[&paths[0]], quote);
        assert_eq!(words[&paths[1]], None);
        // What could not be read is asked for again after a while.
        assert_eq!(
            cache.due("me", &paths[..2], QUOTE_RETRY_MS, MAX_QUOTE_FETCH),
            [paths[1].clone()]
        );
        // A notice gone takes its words; another account keeps its own.
        cache.record("ana", &paths[0], quote.clone(), 0);
        cache.due("me", &paths[1..2], 0, MAX_QUOTE_FETCH);
        assert_eq!(cache.words("me", &paths).len(), 1);
        assert_eq!(cache.words("ana", &paths).len(), 1);
    }
}
