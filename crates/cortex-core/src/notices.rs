//! What the island tells the user about GitHub (#131): a review requested, a
//! pull request approved or failing, an Atlantis plan or apply (#161), a
//! failed action. The shell fetches; everything here only reads what came back.

use crate::atlantis::{read_comments, Comment, Detail, Plan, Stage};
use crate::github::{Checks, GithubSummary, PullRequest, Review};
use crate::session::truncate;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod marks;
pub use marks::{
    parse_marks, parse_quote, review_path, Mark, Quote, QuoteCache, MAX_MARKS, MAX_QUOTE_FETCH,
};

/// Pull requests whose comments are read per poll; the others wait for the
/// next. Two keeps the answer (8 comments of up to 64 KiB each, JSON-escaped)
/// under the 2 MiB the shell reads.
pub const MAX_PLAN_FETCH: usize = 2;
/// Plans remembered; the least recently read go first.
const MAX_PLANS: usize = 64;
/// Comments read per pull request: an Atlantis plan, its continuations and
/// the apply after it.
const PLAN_COMMENTS: usize = 8;
/// Failed reads in a row of one pull request before waiting for it to change.
const MAX_READ_FAILURES: u8 = 3;
/// An apply stays news for an hour: Atlantis merges its pull request at once,
/// which leaves the open lists (#161).
const APPLIED_WINDOW_MS: u64 = 60 * 60 * 1000;
/// A pull request you approved is news for an hour after its merge (#260):
/// no flood of old ones at the first check.
const MERGED_WINDOW_MS: u64 = 60 * 60 * 1000;
pub const MAX_RUNS: usize = 10;
/// Failed actions older than this are not news.
const RUNS_WINDOW_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_DETAIL_CHARS: usize = 60;
/// A title inside a phrase, its "…" included: the island is at most 460
/// points wide, and the phrase must keep "was approved!" in sight.
const MAX_TITLE_CHARS: usize = 24;
/// Pull requests in the Atlantis tab (#173).
const MAX_WATCHED: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    /// Someone asked for your review.
    Review,
    /// Your pull request was approved (#135).
    Approved,
    /// Your pull request's checks fail.
    Failed,
    /// An Atlantis plan of yours is ready and only adds or changes (#161).
    PlanReady,
    /// An Atlantis plan destroys or replaces something.
    PlanDestroys,
    /// An Atlantis plan failed.
    PlanFailed,
    /// An Atlantis apply of yours went through.
    Applied,
    /// An Atlantis apply of yours failed.
    ApplyFailed,
    /// An action you started failed.
    Action,
    /// Somebody mentioned you, or your team (#260).
    Mention,
    /// Somebody commented on your pull request.
    Comment,
    /// You were assigned a pull request.
    Assigned,
    /// Somebody asks for changes on your pull request.
    ChangesRequested,
    /// A pull request you approved was merged…
    Merged,
    /// …though its Atlantis plan was never applied.
    MergedUnapplied,
}

impl NoticeKind {
    /// Its switch in Settings → GitHub, "Also notify" (#260); `None`: always on.
    pub fn switch(self) -> Option<&'static str> {
        match self {
            Self::Mention => Some("mention"),
            Self::Comment => Some("comment"),
            Self::ChangesRequested => Some("changes_requested"),
            Self::Assigned => Some("assigned"),
            Self::Merged | Self::MergedUnapplied => Some("merged"),
            _ => None,
        }
    }
}

/// The notices Settings → GitHub can turn off, by name, all on by default.
pub const NOTICE_SWITCHES: [&str; 5] = [
    "mention",
    "comment",
    "changes_requested",
    "assigned",
    "merged",
];

pub fn is_notice_switch(name: &str) -> bool {
    NOTICE_SWITCHES.contains(&name)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// The same while the notice stands; a new failure or plan gets a new one.
    pub key: String,
    pub kind: NoticeKind,
    /// Where it happened: "cortex #128 · checks".
    pub detail: String,
    pub url: String,
    /// The pull request's number and short title, for the phrases that name
    /// it ("Your PR #128 (Short title) was approved!"); 0 and empty otherwise.
    pub number: u64,
    pub title: String,
    /// The Atlantis run it tells about; on a review request, its plan when
    /// that destroys nothing (#161).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Plan>,
    /// Who did it, as GitHub names them: who mentioned or commented, asks
    /// for changes, merged (#260); who asks for a review (or opened the pull
    /// request), the newest approver (#90).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// Their words, on one line, cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    /// When it happened, as GitHub writes it (ISO 8601).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// A comment on a line of code: the file, and the line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// A comment's or a mention's words: where a reply from its box goes (#261).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<crate::reply::Place>,
}

/// A failed workflow run the user started, from GitHub's own notice of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedRun {
    pub id: String,
    pub repo: String,
    pub workflow: String,
    pub reference: String,
    pub updated_at: String,
}

impl FailedRun {
    /// GitHub's notice names no run: its repository's Actions page.
    pub fn url(&self) -> String {
        format!("https://github.com/{}/actions", self.repo)
    }
}

/// Everything worth a notice in one account's summary, most urgent first.
pub fn notices(summary: &GithubSummary) -> Vec<Notice> {
    let pr = |kind, key: &str, pull: &PullRequest, what: String| Notice {
        key: format!("{key}:{}", pull.url),
        kind,
        detail: bounded(&format!("{} #{} · {what}", short(&pull.repo), pull.number)),
        url: pull.url.clone(),
        number: pull.number,
        title: short_title(&pull.title),
        plan: None,
        by: None,
        quote: None,
        at: None,
        file: None,
        line: None,
        reply: None,
    };
    let mut out = Vec::new();
    let recent = iso_utc(summary.fetched_at_ms.saturating_sub(APPLIED_WINDOW_MS));
    let open = summary
        .mine
        .iter()
        .map(|p| (p, true, false))
        .chain(summary.review_requests.iter().map(|p| (p, false, false)));
    for (pull, own, merged) in open.chain(summary.merged.iter().map(|p| (p, true, true))) {
        let Some(plan) = &pull.plan else {
            continue;
        };
        let (kind, tag) = match plan.stage {
            // Once merged, only an apply is news, and for an hour.
            Stage::Applied if own && plan.at >= recent => (NoticeKind::Applied, "applied"),
            _ if merged => continue,
            Stage::PlanFailed => (NoticeKind::PlanFailed, "plan-failed"),
            Stage::Planned if plan.destroy > 0 || plan.replace > 0 => {
                (NoticeKind::PlanDestroys, "plan")
            }
            Stage::Planned if own && (plan.add > 0 || plan.change > 0) => {
                (NoticeKind::PlanReady, "plan")
            }
            Stage::ApplyFailed if own => (NoticeKind::ApplyFailed, "apply-failed"),
            _ => continue,
        };
        let where_ = plan.env.clone().unwrap_or_else(|| match plan.projects {
            0 | 1 => "Atlantis".into(),
            n => format!("{n} projects"),
        });
        let mut notice = pr(kind, tag, pull, where_);
        // Another run, another notice.
        notice.key.push_str(&format!(":{}", plan.at));
        notice.plan = Some(plan.clone());
        out.push(notice);
    }
    for pull in summary.mine.iter().filter(|pull| failure_told(pull)) {
        out.push(pr(NoticeKind::Failed, "failed", pull, "checks".into()));
    }
    for run in &summary.failed_runs {
        // On one of the user's own pull requests: "A PR failed!" says it,
        // unless Atlantis's notice speaks for that one: a workflow that never
        // started has no check run to fail its checks with (#260).
        if summary
            .mine
            .iter()
            .any(|p| p.repo == run.repo && p.head == run.reference && failure_told(p))
        {
            continue;
        }
        out.push(Notice {
            key: format!("action:{}:{}", run.id, run.updated_at),
            kind: NoticeKind::Action,
            detail: bounded(&format!(
                "{} · {} ({})",
                short(&run.repo),
                run.workflow,
                run.reference
            )),
            url: run.url(),
            number: 0,
            title: String::new(),
            plan: None,
            by: None,
            quote: None,
            at: None,
            file: None,
            line: None,
            reply: None,
        });
    }
    // Changes asked on your own pull requests (#260): amber, they wait for
    // you. One per review: another withdrawn never brings one back.
    for pull in &summary.mine {
        for change in &pull.changes {
            let words = review_path(pull, change)
                .and_then(|path| summary.quotes.get(&path).cloned().flatten());
            let mut notice = pr(NoticeKind::ChangesRequested, "changes", pull, String::new());
            notice.key.push_str(&format!(
                ":{}:{}",
                change.by,
                change.at.as_deref().unwrap_or_default()
            ));
            notice.detail = where_(pull);
            notice.by = Some(change.by.clone());
            notice.at = change.at.clone();
            if let Some(words) = words {
                notice.url = words.url;
                notice.quote = Some(words.text).filter(|text| !text.is_empty());
            }
            out.push(notice);
        }
    }
    // A pull request you approved merged in the last hour (#260); amber when
    // its Atlantis plan was never applied: the cloud is not what the code says.
    let recent_merge = iso_utc(summary.fetched_at_ms.saturating_sub(MERGED_WINDOW_MS));
    for pull in &summary.approved_merged {
        let Some(at) = pull.merged_at.as_ref().filter(|at| **at >= recent_merge) else {
            continue;
        };
        let unapplied = pull.plan.as_ref().is_some_and(|plan| match plan.stage {
            Stage::Applied | Stage::Applying => false,
            // "No changes": nothing to apply.
            Stage::Planned => [plan.add, plan.change, plan.replace, plan.destroy]
                .iter()
                .any(|n| *n > 0),
            // Planning, failed or locked: nothing was applied.
            _ => true,
        });
        // Merged by you: no news, unless its plan was never applied.
        let yours = pull
            .merged_by
            .as_deref()
            .is_some_and(|by| by.eq_ignore_ascii_case(&summary.login));
        if yours && !unapplied {
            continue;
        }
        let kind = if unapplied {
            NoticeKind::MergedUnapplied
        } else {
            NoticeKind::Merged
        };
        let mut notice = pr(kind, "merged", pull, String::new());
        // The phrase names the number already.
        notice.detail = bounded(short(&pull.repo));
        notice.plan = pull.plan.clone();
        notice.by = pull.merged_by.clone();
        notice.at = Some(at.clone());
        out.push(notice);
    }
    for pull in &summary.review_requests {
        let who = pull.author.as_deref().unwrap_or("review");
        let mut notice = pr(NoticeKind::Review, "review", pull, who.into());
        // Whose photo leads it (#90): who asks, or who opened it.
        notice.by = pull.requested_by.clone().or_else(|| pull.author.clone());
        // A plan that destroys has its own notice; any other rides along.
        notice.plan = pull
            .plan
            .clone()
            .filter(|p| p.stage == Stage::Planned && p.destroy == 0 && p.replace == 0);
        out.push(notice);
    }
    for pull in &summary.mine {
        // Whatever its checks do, or a red-then-green CI would announce the
        // same approval twice; while they fail, "A PR failed!" stands beside it.
        if !pull.draft && pull.review == Review::Approved {
            out.push(Notice {
                key: format!("approved:{}", pull.url),
                kind: NoticeKind::Approved,
                // The phrase names the number already.
                detail: bounded(short(&pull.repo)),
                url: pull.url.clone(),
                number: pull.number,
                title: short_title(&pull.title),
                plan: None,
                // The newest approver, named and in the photo (#90).
                by: pull.approved_by.first().cloned(),
                quote: None,
                at: None,
                file: None,
                line: None,
                reply: None,
            });
        }
    }
    // What GitHub's notifications mark (#260). A comment shows once its
    // words are read, each comment once: never the user's own, a bot's or
    // Atlantis's, nor one a change request told already. A mention, once per
    // thread, with its words while they name the user (or the team that
    // brought it); an assignment, without words.
    for mark in &summary.marks {
        let read = mark.comment.as_deref().map(|path| summary.quotes.get(path));
        let words = read.flatten().and_then(Option::as_ref);
        let person = |words: &&Quote| !words.by.eq_ignore_ascii_case(&summary.login) && !words.bot;
        let (key, words) = match mark.kind {
            NoticeKind::Comment => {
                let Some(words) = words.filter(person).filter(|w| {
                    !atlantis_account(summary, &w.by) && !told_by_change(summary, &mark.url, w)
                }) else {
                    continue;
                };
                let id = mark
                    .comment
                    .as_deref()
                    .and_then(|path| path.rsplit('/').next())
                    .unwrap_or_default();
                (format!("comment:{}:{id}", mark.thread), Some(words))
            }
            NoticeKind::Mention => (
                format!("mention:{}", mark.thread),
                words
                    .filter(person)
                    .filter(|w| w.mentions || (mark.team && w.teams)),
            ),
            _ => (format!("assigned:{}", mark.thread), None),
        };
        out.push(Notice {
            key,
            kind: mark.kind,
            // "You were assigned #93" names the number already.
            detail: if mark.kind == NoticeKind::Assigned {
                bounded(short(&mark.repo))
            } else {
                bounded(&format!("{} #{}", short(&mark.repo), mark.number))
            },
            url: words.map_or_else(|| mark.url.clone(), |w| w.url.clone()),
            number: mark.number,
            title: short_title(&mark.title),
            plan: None,
            by: words.map(|w| w.by.clone()),
            quote: words
                .map(|w| w.text.clone())
                .filter(|text| !text.is_empty()),
            at: Some(
                words
                    .and_then(|w| w.at.clone())
                    .unwrap_or_else(|| mark.updated_at.clone()),
            ),
            file: words.and_then(|w| w.file.clone()),
            line: words.and_then(|w| w.line),
            reply: words.and_then(|w| crate::reply::place(mark, w)),
        });
    }
    // Turned off in Settings (#260): the island never hears of them.
    keep_switched_on(&mut out, &summary.off);
    out
}

/// Whether an own pull request's failing checks get "A PR failed!": not
/// when Atlantis failed and nothing else did, which its notice tells.
fn failure_told(pull: &PullRequest) -> bool {
    let atlantis_failed = pull.plan.as_ref().is_some_and(|p| {
        !p.checks_failed
            && matches!(
                p.stage,
                Stage::PlanFailed | Stage::Locked | Stage::ApplyFailed
            )
    });
    pull.checks == Checks::Failing && !atlantis_failed
}

/// Whether `by` runs Atlantis: the account that writes its statuses on any
/// pull request in sight, merged ones too. Its comments are told as plans.
fn atlantis_account(summary: &GithubSummary, by: &str) -> bool {
    summary
        .mine
        .iter()
        .chain(&summary.review_requests)
        .chain(&summary.merged)
        .chain(&summary.approved_merged)
        .filter_map(|pull| pull.plan.as_ref())
        .any(|plan| plan.author.eq_ignore_ascii_case(by))
}

/// Whether these words came in a review that asks for changes on that pull
/// request of the user's: its notice tells them already, unless turned off.
fn told_by_change(summary: &GithubSummary, url: &str, words: &Quote) -> bool {
    switched_on(NoticeKind::ChangesRequested, &summary.off)
        && words.review.is_some()
        && summary
            .mine
            .iter()
            .filter(|pull| pull.url.eq_ignore_ascii_case(url))
            .flat_map(|pull| &pull.changes)
            .any(|change| change.review == words.review)
}

/// Leaves out the notices turned off in Settings → GitHub → "Also notify"
/// (#260); the others always show.
pub fn keep_switched_on(notices: &mut Vec<Notice>, off: &[String]) {
    notices.retain(|n| switched_on(n.kind, off));
}

fn switched_on(kind: NoticeKind, off: &[String]) -> bool {
    kind.switch()
        .is_none_or(|name| !off.iter().any(|o| o == name))
}

/// "cortex #128": where a pull request is.
fn where_(pull: &PullRequest) -> String {
    bounded(&format!("{} #{}", short(&pull.repo), pull.number))
}

/// A pull request in the island's Atlantis tab (#173).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Watched {
    pub pull: PullRequest,
    /// The user's own; else it asks for their review.
    pub own: bool,
    pub merged: bool,
    /// 0 while its run goes, 1 locked, 2 moved in the last hour; with
    /// `at`, when it moved, the island orders the accounts' tabs as one.
    pub order: u8,
    pub at: String,
}

/// The Atlantis tab (#173): runs going first, then locked plans (they still
/// wait, however long), then the rest that moved in the last hour, the
/// latest first. What has not moved for an hour stays only on the GitHub
/// card; a merged pull request shows only for its apply.
pub fn watched(summary: &GithubSummary) -> Vec<Watched> {
    let recent = iso_utc(summary.fetched_at_ms.saturating_sub(APPLIED_WINDOW_MS));
    let all = summary
        .mine
        .iter()
        .map(|p| (p, true, false))
        .chain(summary.review_requests.iter().map(|p| (p, false, false)))
        .chain(summary.merged.iter().map(|p| (p, true, true)));
    let mut out: Vec<Watched> = Vec::new();
    for (pull, own, merged) in all {
        let Some(plan) = &pull.plan else {
            continue;
        };
        let order = match plan.stage {
            _ if merged && plan.stage != Stage::Applied => continue,
            Stage::Planning | Stage::Applying => 0,
            Stage::Locked => 1,
            _ if plan.at < recent => continue,
            _ => 2,
        };
        if out.iter().any(|w| w.pull.url == pull.url) {
            continue;
        }
        out.push(Watched {
            pull: pull.clone(),
            own,
            merged,
            order,
            at: plan.at.clone(),
        });
    }
    out.sort_by(|a, b| a.order.cmp(&b.order).then(b.at.cmp(&a.at)));
    out.truncate(MAX_WATCHED);
    out
}

fn short(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

fn bounded(text: &str) -> String {
    truncate(text, MAX_DETAIL_CHARS)
}

/// "Notices on the island…": at most [`MAX_TITLE_CHARS`] with the "…",
/// never a space before it.
// shortcut: cuts on characters, so a long title can split a joined emoji
// (👩‍💻); cut on graphemes if titles like that turn up.
fn short_title(title: &str) -> String {
    if title.chars().count() <= MAX_TITLE_CHARS {
        return title.into();
    }
    let cut: String = title.chars().take(MAX_TITLE_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Notice keys kept between launches, per account, so what came while Cortex
/// was closed is news (#157): at most this many keys in all, each at most this
/// long (a longer one is never news, since it could not be kept).
pub const MAX_KNOWN: usize = 1000;
pub const MAX_KNOWN_KEY: usize = 300;
const MAX_KNOWN_LOGIN: usize = 64;
/// The most the kept keys take as JSON, every character escaped at worst.
pub const MAX_KNOWN_BYTES: u64 = (MAX_KNOWN * (2 * MAX_KNOWN_KEY + 3)
    + crate::github::MAX_ACCOUNTS * (2 * MAX_KNOWN_LOGIN + 6)
    + 2) as u64;

/// Each account's notice keys at its last answer, by lowercase login.
pub type Known = BTreeMap<String, BTreeSet<String>>;

/// Kinds a file saved before #260 could not hold: against one, never news.
const SINCE_260: [&str; 5] = ["changes:", "merged:", "mention:", "comment:", "assigned:"];
/// The entry that marks a file saved with them.
const SAVED_WITH_260: &str = "#260";

/// What the last run saw, compared once per account: only its first good
/// answer after launch tells what came while Cortex was closed (#157).
#[derive(Debug, Default)]
pub struct LastRun {
    known: Option<Known>,
    /// Saved by a version without #260's kinds: they are not news.
    before_260: bool,
    compared: BTreeSet<String>,
}

impl LastRun {
    /// What [`known_from_json`] read.
    pub fn new(saved: Option<(Known, bool)>) -> Self {
        let (known, before_260) = match saved {
            Some((known, with_260)) => (Some(known), !with_260),
            None => (None, false),
        };
        Self {
            known,
            before_260,
            compared: BTreeSet::new(),
        }
    }

    /// Nothing is news any more: the user changed something (turned GitHub
    /// on, showed an account), which is no coming back.
    pub fn forget(&mut self) {
        self.known = None;
    }

    /// The keys in `login`'s answer the last run did not see; nothing for a
    /// failed answer, after the account's first good one, or for an account
    /// the last run had no answer from.
    pub fn news(&mut self, login: &str, good: bool, notices: &[Notice]) -> Vec<String> {
        let login = login.to_ascii_lowercase();
        let Some(keys) = self.known.as_ref().and_then(|known| known.get(&login)) else {
            return Vec::new();
        };
        if !good || !self.compared.insert(login) {
            return Vec::new();
        }
        notices
            .iter()
            .filter(|n| n.key.len() <= MAX_KNOWN_KEY && !keys.contains(&n.key))
            .filter(|n| !(self.before_260 && SINCE_260.iter().any(|tag| n.key.starts_with(tag))))
            .map(|n| n.key.clone())
            .collect()
    }
}

/// Each account that answered keeps its keys of now; the others keep theirs,
/// so an account without an answer never loses what it had.
pub fn remember<'a>(
    known: &mut Known,
    answers: impl IntoIterator<Item = (&'a str, &'a GithubSummary)>,
) {
    for (login, summary) in answers {
        // The quiet ones too (#308): told again after a restart, they are no news.
        let told = summary.notices.iter().map(|n| &n.key);
        let keys = told.chain(&summary.hushed).cloned().collect();
        known.insert(login.to_ascii_lowercase(), keys);
    }
}

/// The keys the last run saved, and whether it could save #260's kinds;
/// `None` when they cannot be read, and then nothing counts as news.
pub fn known_from_json(text: &str) -> Option<(Known, bool)> {
    let mut accounts: BTreeMap<String, Vec<String>> = serde_json::from_str(text).ok()?;
    let with_260 = accounts.remove(SAVED_WITH_260).is_some();
    let known = capped(
        accounts
            .into_iter()
            .map(|(login, keys)| (login, keys.into_iter().collect())),
    );
    Some((known, with_260))
}

pub fn known_to_json(known: &Known) -> String {
    let mut kept = capped(
        known
            .iter()
            .map(|(login, keys)| (login.clone(), keys.clone())),
    );
    // No login has a "#": the mark never names an account.
    kept.insert(SAVED_WITH_260.into(), BTreeSet::new());
    serde_json::to_string(&kept).unwrap_or_else(|_| "{}".into())
}

/// The same limits on reading and on writing.
fn capped(accounts: impl Iterator<Item = (String, BTreeSet<String>)>) -> Known {
    let mut left = MAX_KNOWN;
    accounts
        .filter(|(login, _)| !login.is_empty() && login.len() <= MAX_KNOWN_LOGIN)
        .take(crate::github::MAX_ACCOUNTS)
        .map(|(login, keys)| {
            let keys: BTreeSet<String> = keys
                .into_iter()
                .filter(|key| key.len() <= MAX_KNOWN_KEY)
                .take(left)
                .collect();
            left -= keys.len();
            (login.to_ascii_lowercase(), keys)
        })
        .collect()
}

/// "owner/name", as GitHub allows them: owners are letters, digits and
/// hyphens; names may add "_" and "." but are never "." or "..".
pub fn is_repo_name(name: &str) -> bool {
    let Some((owner, repo)) = name.split_once('/') else {
        return false;
    };
    let owner_ok = (1..=39).contains(&owner.len())
        && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let repo_ok = (1..=100).contains(&repo.len())
        && !matches!(repo, "." | "..")
        && repo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    owner_ok && repo_ok
}

/// Bounds of GitHub's `X-Poll-Interval`: its usual 60 s, and an hour so a
/// strange value never stops the reads for longer.
const POLL_FLOOR_SECS: u64 = 60;
const POLL_CEILING_SECS: u64 = 60 * 60;

/// A `gh api --include` answer: its status, the seconds GitHub asks to wait
/// before the next read (`X-Poll-Interval`), its `ETag`, and the body.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer<'a> {
    pub status: u16,
    pub poll_secs: Option<u64>,
    pub etag: Option<String>,
    pub body: &'a str,
}

impl Answer<'_> {
    /// How long to wait before the next read: what GitHub asks, else 60 s;
    /// a "not modified" that does not say keeps what was asked `last`.
    pub fn wait_secs(&self, last: Option<u64>) -> u64 {
        self.poll_secs
            .or(last.filter(|_| self.status == 304))
            .unwrap_or(POLL_FLOOR_SECS)
    }
}

/// `None` without a status line, or without the blank line that ends the headers.
pub fn read_answer(text: &str) -> Option<Answer<'_>> {
    let (first, mut rest) = text.split_once('\n')?;
    // "HTTP/2.0 304 Not Modified"
    let mut status_line = first.trim_end_matches('\r').split(' ');
    if !status_line.next()?.starts_with("HTTP/") {
        return None;
    }
    let status = status_line.next()?.parse::<u16>().ok()?;
    let (mut poll_secs, mut etag) = (None, None);
    loop {
        let (line, next) = rest.split_once('\n')?;
        rest = next;
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            return Some(Answer {
                status,
                poll_secs,
                etag,
                body: rest,
            });
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("x-poll-interval") {
            if let Ok(asked) = value.parse::<u64>() {
                poll_secs = Some(asked.clamp(POLL_FLOOR_SECS, POLL_CEILING_SECS));
            }
        } else if name.eq_ignore_ascii_case("etag") && is_etag(value) {
            etag = Some(value.to_owned());
        }
    }
}

/// An `ETag` sent back as is in a header: `"…"` or `W/"…"`, visible ASCII.
fn is_etag(value: &str) -> bool {
    let quoted = value.strip_prefix("W/").unwrap_or(value);
    value.len() <= 200
        && quoted.len() >= 2
        && quoted.starts_with('"')
        && quoted.ends_with('"')
        && quoted[1..quoted.len() - 1]
            .bytes()
            .all(|b| (0x21..=0x7e).contains(&b) && b != b'"')
}

/// The REST path for the unread notices of the last day; `participating`,
/// only those the user takes part in (#260): mentions, comments,
/// assignments, without the failed actions.
pub fn notifications_path(now_ms: u64, participating: bool) -> String {
    format!(
        "notifications?{}since={}&per_page=50",
        if participating {
            "participating=true&"
        } else {
            ""
        },
        iso_utc(now_ms.saturating_sub(RUNS_WINDOW_MS))
    )
}

/// UTC "YYYY-MM-DDTHH:MM:SSZ" (days to civil date: H. Hinnant's algorithm).
fn iso_utc(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The failed runs among GitHub's notices: "CI workflow run failed for main
/// branch", which GitHub sends to whoever started the run. One per workflow
/// and branch, the latest (GitHub lists the newest first).
pub fn parse_failed_runs(json: &str) -> Vec<FailedRun> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|n| n["reason"] == "ci_activity" && n["unread"] == true)
        .filter(|n| n["subject"]["type"] == "CheckSuite")
        .filter_map(|n| {
            let id = n["id"].as_str().filter(|id| {
                !id.is_empty() && id.len() <= 24 && id.bytes().all(|b| b.is_ascii_digit())
            })?;
            let repo = n["repository"]["full_name"]
                .as_str()
                .filter(|r| is_repo_name(r))?;
            let updated_at = n["updated_at"].as_str().filter(|t| {
                t.len() <= 25
                    && t.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-:.".contains(&b))
            })?;
            let title = n["subject"]["title"].as_str()?;
            let (workflow, rest) = title.split_once(" workflow run failed for ")?;
            let reference = rest
                .strip_suffix(" branch")
                .or_else(|| rest.strip_suffix(" tag"))
                .unwrap_or(rest);
            let clean = |s: &str| -> String {
                s.chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_DETAIL_CHARS)
                    .collect()
            };
            Some(FailedRun {
                id: id.into(),
                repo: repo.into(),
                workflow: clean(workflow.trim()),
                reference: clean(reference.trim()),
                updated_at: updated_at.into(),
            })
        })
        .fold(Vec::<FailedRun>::new(), |mut runs, run| {
            if !runs.iter().any(|r| {
                r.repo == run.repo && r.workflow == run.workflow && r.reference == run.reference
            }) {
                runs.push(run);
            }
            runs
        })
        .into_iter()
        .take(MAX_RUNS)
        .collect()
}

/// One GraphQL request for the latest comments of `count` pull requests,
/// passed as the variables `u0`, `u1`… (never pasted into the query).
pub fn plan_query(count: usize) -> String {
    let vars: Vec<String> = (0..count).map(|i| format!("$u{i}: URI!")).collect();
    let fields: String = (0..count)
        .map(|i| {
            format!(
                " p{i}: resource(url: $u{i}) {{ ... on PullRequest {{ comments(last: {PLAN_COMMENTS}) {{ nodes {{ body url createdAt author {{ login __typename }} }} }} }} }}"
            )
        })
        .collect();
    format!("query({}) {{{fields} }}", vars.join(", "))
}

/// Each pull request's latest plan and apply comments, in the order asked;
/// `None` for the whole answer when it is not a GraphQL response, and for a
/// pull request the account cannot read or with no plan in sight. Only the
/// comments of the account that wrote its plan's status count (`authors`,
/// one per pull request): anyone else's that looks like Atlantis's would
/// mislead.
pub fn parse_plans(json: &str, authors: &[&str]) -> Option<Vec<Option<Detail>>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let data = v.get("data")?;
    Some(
        authors
            .iter()
            .enumerate()
            .map(|(i, author)| {
                let by_atlantis = |c: &&Value| {
                    !author.is_empty()
                        && c["author"]["login"]
                            .as_str()
                            .is_some_and(|login| login.eq_ignore_ascii_case(author))
                };
                let comments: Vec<Comment> = data[format!("p{i}")]["comments"]["nodes"]
                    .as_array()?
                    .iter()
                    .filter(by_atlantis)
                    .filter_map(|c| {
                        Some(Comment {
                            body: c["body"].as_str()?,
                            url: c["url"].as_str().unwrap_or(""),
                            created_at: c["createdAt"].as_str().unwrap_or(""),
                        })
                    })
                    .collect();
                let detail = read_comments(&comments);
                (detail.plan.is_some() || detail.apply.is_some()).then_some(detail)
            })
            .collect(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlanRead {
    /// The pull request's `updatedAt` when its comments were last read.
    updated_at: String,
    /// The plan run they were read for: a detail is only ever shown with it.
    planned_at: String,
    detail: Option<Detail>,
    tried_ms: u64,
    /// Reads failed in a row: tried again alone, and given up after a few
    /// until the pull request changes (one too long for any answer).
    failures: u8,
}

/// A pull request whose comments are due: where, and what for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub url: String,
    pub updated_at: String,
    pub planned_at: String,
    /// The account that wrote the plan's status.
    pub author: String,
}

/// The detail of each pull request's latest plan, per account, read again
/// only once the pull request changed.
#[derive(Debug, Default)]
pub struct PlanCache {
    reads: BTreeMap<String, PlanRead>,
}

impl PlanCache {
    pub const fn new() -> Self {
        Self {
            reads: BTreeMap::new(),
        }
    }

    fn key(login: &str, url: &str) -> String {
        format!("{}\n{url}", login.to_ascii_lowercase())
    }

    /// Up to [`MAX_PLAN_FETCH`] pull requests with an Atlantis run that is
    /// not planning, changed since their comments were read, the least
    /// recently tried first, so a few busy ones never keep the others
    /// waiting.
    pub fn due<'a>(
        &self,
        login: &str,
        pulls: impl IntoIterator<Item = &'a PullRequest>,
    ) -> Vec<Due> {
        let mut due: Vec<(u64, bool, &PullRequest, &Plan)> = pulls
            .into_iter()
            .filter_map(|p| {
                let plan = p
                    .plan
                    .as_ref()
                    .filter(|plan| plan.stage != Stage::Planning)?;
                match self.reads.get(&Self::key(login, &p.url)) {
                    Some(read) if read.updated_at == p.updated_at => None,
                    read => Some((
                        read.map_or(0, |r| r.tried_ms),
                        read.is_some_and(|r| r.failures > 0),
                        p,
                        plan,
                    )),
                }
            })
            .collect();
        due.sort_by_key(|(tried, _, _, _)| *tried);
        // After a failed read it goes alone: with a long plan, two could
        // overflow the answer every time.
        let take = if due.first().is_some_and(|(_, failed, _, _)| *failed) {
            1
        } else {
            MAX_PLAN_FETCH
        };
        due.into_iter()
            .take(take)
            .map(|(_, _, p, plan)| Due {
                url: p.url.clone(),
                updated_at: p.updated_at.clone(),
                planned_at: plan.planned_at.clone(),
                author: plan.author.clone(),
            })
            .collect()
    }

    /// The outcome of reading one pull request at `updated_at`, for the plan
    /// run `planned_at`: `None` when the request failed (read again later,
    /// after the others), `Some(None)` when no plan was in sight (later
    /// comments pushed it out: what was known for the same run stands).
    pub fn record(
        &mut self,
        login: &str,
        url: &str,
        updated_at: &str,
        planned_at: &str,
        read: Option<Option<Detail>>,
        now_ms: u64,
    ) {
        let entry = self
            .reads
            .entry(Self::key(login, url))
            .or_insert_with(|| PlanRead {
                updated_at: String::new(),
                planned_at: String::new(),
                detail: None,
                tried_ms: 0,
                failures: 0,
            });
        entry.tried_ms = now_ms;
        let read = match read {
            Some(read) => {
                entry.failures = 0;
                Some(read)
            }
            None => {
                entry.failures = entry.failures.saturating_add(1);
                // Given up until the pull request changes: what was known stands.
                (entry.failures >= MAX_READ_FAILURES).then_some(None)
            }
        };
        if let Some(detail) = read {
            entry.updated_at = updated_at.into();
            if detail.is_some() || entry.planned_at != planned_at {
                entry.detail = detail;
            }
            entry.planned_at = planned_at.into();
        }
        while self.reads.len() > MAX_PLANS {
            let oldest = self
                .reads
                .iter()
                .min_by_key(|(_, read)| read.tried_ms)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.reads.remove(&oldest);
            }
        }
    }

    /// The detail read for this plan run, if any.
    pub fn detail(&self, login: &str, url: &str, planned_at: &str) -> Option<&Detail> {
        self.reads
            .get(&Self::key(login, url))
            .filter(|read| read.planned_at == planned_at)
            .and_then(|read| read.detail.as_ref())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::marks::tests::{comment, notification};
    use super::*;
    use crate::github::Change;
    use serde_json::json;

    pub(crate) fn pull(repo: &str, number: u64) -> PullRequest {
        PullRequest {
            repo: repo.into(),
            number,
            title: "t".into(),
            url: format!("https://github.com/{repo}/pull/{number}"),
            draft: false,
            author: Some("pessoa-b".into()),
            checks: Checks::Pending,
            review: Review::Required,
            updated_at: String::new(),
            plan: None,
            head: format!("feat/{number}"),
            head_oid: String::new(),
            requested_at: None,
            requested_by: None,
            node_id: String::new(),
            additions: 0,
            deletions: 0,
            files: 0,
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

    pub(crate) fn plan(stage: Stage, add: u32, destroy: u32) -> Plan {
        Plan {
            stage,
            add,
            change: 0,
            replace: 0,
            destroy,
            projects: 1,
            unchanged: 0,
            env: Some("pre-prod".into()),
            production: false,
            data: vec![],
            alerts: vec![],
            groups: vec![],
            partial: false,
            error: None,
            locked_by: None,
            comment_url: None,
            envs: vec![crate::atlantis::Env {
                name: "pre-prod".into(),
                production: false,
            }],
            live: None,
            runs: vec![],
            runs_hidden: 0,
            runs_done: 0,
            runs_total: 0,
            applied: None,
            targets: vec![],
            refused: None,
            can_plan: false,
            can_apply: false,
            applied_ids: vec![],
            failed: 0,
            checks_failed: false,
            drift: false,
            at: "2026-11-25T10:00:00Z".into(),
            planned_at: "2026-11-25T10:00:00Z".into(),
            author: "atlantis-acme".into(),
            foreign: false,
        }
    }

    pub(crate) fn summary() -> GithubSummary {
        GithubSummary {
            login: "me".into(),
            mine: vec![],
            mine_total: 0,
            review_requests: vec![],
            review_requests_total: 0,
            fetched_at_ms: 0,
            merged: vec![],
            approved_merged: vec![],
            marks: vec![],
            quotes: BTreeMap::new(),
            failed_runs: vec![],
            notices: vec![],
            atlantis: vec![],
            ..GithubSummary::default()
        }
    }

    #[test]
    fn each_kind_of_notice_comes_from_its_own_state() {
        let mut s = summary();
        let mut failing = pull("viczy-guy/cortex", 128);
        failing.checks = Checks::Failing;
        failing.review = Review::Approved;
        let mut approved = pull("viczy-guy/cortex", 130);
        approved.review = Review::Approved;
        approved.checks = Checks::Passing;
        approved.title = "Notices on the island, with a long title".into();
        let mut draft = approved.clone();
        draft.number = 131;
        draft.url.push('1');
        draft.draft = true;
        let mut pending = pull("viczy-guy/cortex", 132);
        pending.review = Review::Approved;
        let mut destroys = pull("mt/infra", 482);
        destroys.plan = Some(plan(Stage::Planned, 0, 3));
        s.mine = vec![failing, approved, draft, pending];
        s.review_requests = vec![destroys];
        let run = |reference: &str| FailedRun {
            id: "27485366758".into(),
            repo: "viczy-guy/cortex".into(),
            workflow: "CI".into(),
            reference: reference.into(),
            updated_at: "2026-11-23T16:38:01Z".into(),
        };
        // The second is #128 failing: its own notice says so.
        s.failed_runs = vec![run("main"), run("feat/128")];
        let notices = notices(&s);
        let found: Vec<_> = notices
            .iter()
            .map(|n| (n.kind, n.detail.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (NoticeKind::PlanDestroys, "infra #482 · pre-prod"),
                (NoticeKind::Failed, "cortex #128 · checks"),
                (NoticeKind::Action, "cortex · CI (main)"),
                (NoticeKind::Review, "infra #482 · pessoa-b"),
                (NoticeKind::Approved, "cortex"),
                (NoticeKind::Approved, "cortex"),
                (NoticeKind::Approved, "cortex"),
            ]
        );
        // Approved and failing: both stand, so passing again announces nothing new.
        assert_eq!(notices[4].number, 128);
        assert_eq!(
            (notices[5].number, notices[5].title.as_str()),
            (130, "Notices on the island,…")
        );
        assert_eq!(
            notices[6].number, 132,
            "checks still running: approved all the same"
        );
        assert_eq!(
            notices[2].url,
            "https://github.com/viczy-guy/cortex/actions"
        );
        assert_eq!(
            notices[0].key,
            "plan:https://github.com/mt/infra/pull/482:2026-11-25T10:00:00Z"
        );
        assert!(
            notices[3].plan.is_none(),
            "the plan that destroys has its own notice"
        );
        // Atlantis failed on #128 and nothing else seemed to: its notice
        // speaks for the pull request, so a workflow that never started
        // (no check run to fail) is told by its own (#260).
        let mut s = s.clone();
        let mut failed_plan = plan(Stage::PlanFailed, 0, 0);
        failed_plan.checks_failed = false;
        s.mine[0].plan = Some(failed_plan);
        s.failed_runs = vec![run("feat/128")];
        let kinds: Vec<NoticeKind> = super::notices(&s).iter().map(|n| n.kind).collect();
        assert!(kinds.contains(&NoticeKind::Action) && !kinds.contains(&NoticeKind::Failed));
    }

    #[test]
    fn the_atlantis_tab_lists_runs_going_then_locks_then_the_last_hour() {
        let now = 1_795_000_000_000;
        let ago = |minutes: u64| iso_utc(now - minutes * 60 * 1000);
        let with = |number: u64, stage: Stage, at: String| {
            let mut p = pull("acme/infra", number);
            let mut run = plan(stage, 1, 0);
            run.at = at;
            p.plan = Some(run);
            p
        };
        let mut s = summary();
        s.fetched_at_ms = now;
        s.mine = vec![
            with(1, Stage::Planned, ago(10)),
            // Running for long is still running.
            with(2, Stage::Planning, ago(300)),
            // A lock still waits, however long.
            with(3, Stage::Locked, ago(300)),
            // Not moved for an hour: only on the GitHub card.
            with(4, Stage::Planned, ago(61)),
            pull("acme/infra", 5),
        ];
        s.review_requests = vec![
            with(6, Stage::Applying, ago(2)),
            with(7, Stage::PlanFailed, ago(5)),
        ];
        s.merged = vec![
            with(8, Stage::Applied, ago(30)),
            with(9, Stage::Planned, ago(1)),
        ];
        let tab = watched(&s);
        let found: Vec<(u64, bool, bool)> = tab
            .iter()
            .map(|w| (w.pull.number, w.own, w.merged))
            .collect();
        assert_eq!(
            found,
            [
                (6, false, false),
                (2, true, false),
                (3, true, false),
                (7, false, false),
                (1, true, false),
                (8, true, true),
            ]
        );
        s.mine = (10..30).map(|n| with(n, Stage::Planning, ago(n))).collect();
        assert_eq!(watched(&s).len(), MAX_WATCHED);
    }

    #[test]
    fn atlantis_runs_make_their_notices() {
        let now = 1_795_000_000_000;
        let mut s = summary();
        s.fetched_at_ms = now;
        let mut ready = pull("acme/infra", 1);
        ready.plan = Some(plan(Stage::Planned, 3, 0));
        let mut failed = pull("acme/infra", 2);
        failed.plan = Some(plan(Stage::PlanFailed, 0, 0));
        failed.checks = Checks::Failing;
        let mut locked = pull("acme/infra", 3);
        locked.plan = Some(plan(Stage::Locked, 0, 0));
        locked.checks = Checks::Failing;
        let mut planning = pull("acme/infra", 4);
        planning.plan = Some(plan(Stage::Planning, 1, 0));
        let mut apply_failed = pull("acme/infra", 5);
        apply_failed.plan = Some(plan(Stage::ApplyFailed, 1, 0));
        s.mine = vec![ready, failed, locked, planning, apply_failed];
        let mut applied = pull("acme/infra", 6);
        applied.plan = Some(plan(Stage::Applied, 1, 0));
        applied.plan.as_mut().unwrap().at = iso_utc(now - 30 * 60 * 1000);
        let mut long_ago = applied.clone();
        long_ago.url.push('0');
        long_ago.plan.as_mut().unwrap().at = iso_utc(now - 2 * 3600 * 1000);
        // Merged with its plan never applied: no longer news.
        let mut merged_unapplied = pull("acme/infra", 8);
        merged_unapplied.plan = Some(plan(Stage::Planned, 0, 2));
        s.merged = vec![applied, long_ago, merged_unapplied];
        let mut review = pull("acme/infra", 7);
        review.plan = Some(plan(Stage::Planned, 2, 0));
        s.review_requests = vec![review];
        let notices = notices(&s);
        let found: Vec<_> = notices.iter().map(|n| (n.kind, n.number)).collect();
        // Planning and a lock wait in the list; Atlantis says why the checks
        // fail; a create-only plan on a review rides on the review's notice.
        assert_eq!(
            found,
            [
                (NoticeKind::PlanReady, 1),
                (NoticeKind::PlanFailed, 2),
                (NoticeKind::ApplyFailed, 5),
                (NoticeKind::Applied, 6),
                (NoticeKind::Review, 7),
            ]
        );
        assert_eq!(notices[4].plan.as_ref().map(|p| p.add), Some(2));
        assert!(notices
            .iter()
            .all(|n| n.kind == NoticeKind::Review || n.plan.is_some()));
        // Another CI failing beside a lock still says so.
        s.mine[2].plan.as_mut().unwrap().checks_failed = true;
        let again: Vec<_> = super::notices(&s)
            .iter()
            .map(|n| (n.kind, n.number))
            .collect();
        assert!(again.contains(&(NoticeKind::Failed, 3)));
    }

    #[test]
    fn a_long_title_is_cut_to_its_limit_without_a_space_before_the_ellipsis() {
        assert_eq!(short_title("Short"), "Short");
        let exact = "a".repeat(MAX_TITLE_CHARS);
        assert_eq!(short_title(&exact), exact);
        let long = short_title(&"é".repeat(40));
        assert_eq!(long.chars().count(), MAX_TITLE_CHARS);
        assert!(long.ends_with('…'));
        assert_eq!(
            short_title("Keep the color until a click, not a hover"),
            "Keep the color until a…"
        );
    }

    #[test]
    fn plans_are_read_again_only_when_the_pull_request_changed_and_never_starve() {
        let mut cache = PlanCache::new();
        let mut pulls: Vec<PullRequest> = (1..=4).map(|n| pull("mt/infra", n)).collect();
        for p in &mut pulls {
            p.updated_at = "t1".into();
            p.plan = Some(plan(Stage::Planned, 1, 0));
        }
        // Still planning: nothing to read yet.
        pulls[3].plan = Some(plan(Stage::Planning, 0, 0));
        let detail = Detail::default();
        let due = cache.due("Me", &pulls);
        assert_eq!(due.len(), MAX_PLAN_FETCH);
        // #1 is read; reading #2 failed.
        assert_eq!(due[0].author, "atlantis-acme");
        cache.record(
            "me",
            &due[0].url,
            "t1",
            &due[0].planned_at,
            Some(Some(detail.clone())),
            10,
        );
        cache.record("me", &due[1].url, "t1", &due[1].planned_at, None, 10);
        let run = "2026-11-25T10:00:00Z";
        assert_eq!(cache.detail("ME", &pulls[0].url, run), Some(&detail));
        assert_eq!(cache.detail("me", &pulls[0].url, "another run"), None);
        // #3 was never tried: it goes before #2, which failed.
        let due: Vec<_> = cache.due("me", &pulls).into_iter().map(|d| d.url).collect();
        assert_eq!(due, [pulls[2].url.clone(), pulls[1].url.clone()]);
        // Once #3 is read, #2 comes first, and alone.
        cache.record("me", &pulls[2].url, "t1", run, Some(None), 15);
        let due: Vec<_> = cache.due("me", &pulls).into_iter().map(|d| d.url).collect();
        assert_eq!(due, [pulls[1].url.clone()]);
        // Too long for any answer: after a few failures in a row it waits
        // for the pull request to change.
        cache.record("me", &pulls[1].url, "t1", run, None, 16);
        cache.record("me", &pulls[1].url, "t1", run, None, 17);
        assert!(!cache
            .due("me", &pulls)
            .iter()
            .any(|d| d.url == pulls[1].url));
        // A change brings #1 back; a window without the plan keeps what was
        // known for the same run, not for another.
        pulls[0].updated_at = "t2".into();
        assert!(cache
            .due("me", &pulls)
            .iter()
            .any(|d| d.url == pulls[0].url));
        cache.record("me", &pulls[0].url, "t2", run, Some(None), 20);
        assert_eq!(cache.detail("me", &pulls[0].url, run), Some(&detail));
        cache.record("me", &pulls[0].url, "t3", "a new run", Some(None), 30);
        assert_eq!(cache.detail("me", &pulls[0].url, "a new run"), None);
        // Another account reads for itself.
        assert_eq!(cache.detail("other", &pulls[0].url, run), None);
        assert_eq!(cache.due("other", &pulls).len(), MAX_PLAN_FETCH);
    }

    #[test]
    fn the_plan_cache_forgets_the_least_recently_read_first() {
        let mut cache = PlanCache::new();
        for i in 0..=MAX_PLANS as u64 {
            cache.record(
                "me",
                &format!("u{i}"),
                "t",
                "r",
                Some(Some(Detail::default())),
                i + 1,
            );
        }
        assert_eq!(cache.reads.len(), MAX_PLANS);
        assert_eq!(cache.detail("me", "u0", "r"), None);
        assert!(cache.detail("me", &format!("u{MAX_PLANS}"), "r").is_some());
    }

    #[test]
    fn plan_comments_are_asked_through_variables_and_read_back_in_order() {
        assert_eq!(
            plan_query(2),
            "query($u0: URI!, $u1: URI!) { p0: resource(url: $u0) { ... on PullRequest { comments(last: 8) { nodes { body url createdAt author { login __typename } } } } } p1: resource(url: $u1) { ... on PullRequest { comments(last: 8) { nodes { body url createdAt author { login __typename } } } } } }"
        );
        let text = "Ran Plan for dir: `a` workspace: `default`\n```\n  # aws_s3_bucket.logs will be destroyed\n```";
        let atlantis = json!({"login": "Atlantis-Acme[bot]", "__typename": "Bot"});
        let other_app = json!({"login": "renovate[bot]", "__typename": "Bot"});
        let lookalike = json!({"login": "not-atlantis", "__typename": "User"});
        let response = json!({"data": {
            "p0": {"comments": {"nodes": [{"body": text, "url": "https://github.com/o/r/pull/1#c1", "createdAt": "2026-11-25T10:00:00Z", "author": atlantis}]}},
            "p1": null,
            "p2": {"comments": {"nodes": [{"body": "lgtm", "url": "https://github.com/o/r/pull/2#c1", "author": atlantis}]}},
            // Only the account that wrote the plan's status is Atlantis.
            "p3": {"comments": {"nodes": [{"body": text, "url": "https://github.com/o/r/pull/3#c1", "author": other_app}]}},
            "p4": {"comments": {"nodes": [{"body": text, "url": "https://github.com/o/r/pull/4#c1", "author": lookalike}]}}
        }});
        let authors = ["atlantis-acme[bot]"; 5];
        let read = parse_plans(&response.to_string(), &authors).unwrap();
        let plan = read[0].as_ref().unwrap().plan.as_ref().unwrap();
        assert_eq!(
            (plan.url.as_str(), plan.created_at.as_str()),
            ("https://github.com/o/r/pull/1#c1", "2026-11-25T10:00:00Z")
        );
        assert_eq!(plan.projects[0].changes.len(), 1);
        assert_eq!(
            (read[1].as_ref(), read[2].as_ref(), read[3].as_ref()),
            (None, None, None)
        );
        assert!(read[4].is_none());
        // Without the status's author, nothing is taken for Atlantis's.
        assert_eq!(parse_plans(&response.to_string(), &[""]), Some(vec![None]));
        assert_eq!(parse_plans("{\"errors\":[]}", &["a"]), None);
    }

    #[test]
    fn only_unread_failed_runs_count_and_odd_entries_are_dropped() {
        let item = |reason: &str, unread: bool, title: &str, repo: &str| {
            json!({"id": "27485366758", "reason": reason, "unread": unread, "updated_at": "2026-11-23T16:38:01Z",
                   "subject": {"type": "CheckSuite", "title": title, "url": null},
                   "repository": {"full_name": repo}})
        };
        let list = json!([
            item(
                "ci_activity",
                true,
                "CI workflow run failed for main branch",
                "viczy-guy/cortex"
            ),
            item(
                "ci_activity",
                true,
                "Release workflow run failed for v0.3.2 tag",
                "viczy-guy/cortex"
            ),
            // An older failure of the same workflow on the same branch: one notice.
            item(
                "ci_activity",
                true,
                "CI workflow run failed for main branch",
                "viczy-guy/cortex"
            ),
            item(
                "ci_activity",
                false,
                "CI workflow run failed for main branch",
                "viczy-guy/cortex"
            ),
            item(
                "review_requested",
                true,
                "CI workflow run failed for main branch",
                "viczy-guy/cortex"
            ),
            item(
                "ci_activity",
                true,
                "CI workflow run succeeded for main branch",
                "viczy-guy/cortex"
            ),
            item(
                "ci_activity",
                true,
                "CI workflow run failed for main branch",
                "../etc"
            ),
        ]);
        let runs = parse_failed_runs(&list.to_string());
        let found: Vec<_> = runs
            .iter()
            .map(|r| (r.workflow.as_str(), r.reference.as_str()))
            .collect();
        assert_eq!(found, [("CI", "main"), ("Release", "v0.3.2")]);
        assert!(parse_failed_runs("{}").is_empty());
    }

    #[test]
    fn the_notices_window_starts_a_day_before_now() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_795_451_881_000), "2026-11-23T16:38:01Z");
        assert_eq!(iso_utc(1_709_251_199_000), "2024-02-29T23:59:59Z");
        assert_eq!(iso_utc(951_868_800_000), "2000-03-01T00:00:00Z");
        assert_eq!(
            notifications_path(1_795_451_881_000, false),
            "notifications?since=2026-11-22T16:38:01Z&per_page=50"
        );
        assert_eq!(
            notifications_path(1_795_451_881_000, true),
            "notifications?participating=true&since=2026-11-22T16:38:01Z&per_page=50"
        );
    }

    #[test]
    fn the_wait_github_asks_for_comes_with_the_status_the_etag_and_the_body() {
        let answer = "HTTP/2.0 200 OK\nContent-Type: application/json\r\nx-poll-interval: 120\r\nEtag: W/\"8f73\"\r\n\r\n[{\"id\":\"1\"}]";
        assert_eq!(
            read_answer(answer),
            Some(Answer {
                status: 200,
                poll_secs: Some(120),
                etag: Some("W/\"8f73\"".into()),
                body: "[{\"id\":\"1\"}]"
            })
        );
        // Nothing changed: GitHub says so, with no body, at no cost (#260);
        // silent about the wait, it keeps the one asked last.
        let same = read_answer("HTTP/2.0 304 Not Modified\r\nEtag: \"8f73\"\r\n\r\n").unwrap();
        assert_eq!(
            (same.status, same.etag.as_deref(), same.body),
            (304, Some("\"8f73\""), "")
        );
        assert_eq!((same.wait_secs(Some(300)), same.wait_secs(None)), (300, 60));
        // Absent, too short, too long or not a number: within the bounds.
        let wait = |headers: &str| {
            read_answer(&format!("HTTP/2.0 200 OK\n{headers}\n[]")).map(|a| a.wait_secs(Some(300)))
        };
        assert_eq!(wait(""), Some(60));
        assert_eq!(wait("X-Poll-Interval: 5\n"), Some(60));
        assert_eq!(wait("X-Poll-Interval: 999999\n"), Some(3600));
        assert_eq!(wait("X-Poll-Interval: soon\n"), Some(60));
        // An ETag that could not go back as it came is left out.
        for bad in ["8f73", "\"8f\n", "\"a b\"", "W/\"\"\"", "\""] {
            let text = format!("HTTP/2.0 200 OK\nETag: {bad}\n\n[]");
            assert_eq!(read_answer(&text).unwrap().etag, None, "{bad}");
        }
        // Headers that never end, or no status: not an answer.
        assert_eq!(read_answer("HTTP/2.0 200 OK\nX-Poll-Interval: 60"), None);
        assert_eq!(read_answer("X-Poll-Interval: 60\n\n[]"), None);
        assert_eq!(read_answer("HTTP/2.0 OK\n\n[]"), None);
        assert_eq!(read_answer("[]"), None);
    }

    #[test]
    fn repository_names_are_owner_and_name_only() {
        assert!(is_repo_name("viczy-guy/cortex"));
        assert!(is_repo_name("mt/infra.tf_v2"));
        for bad in [
            "cortex", "a/b/c", "../etc", "a/..", "a/", "/b", "a b/c", "a/b?x=1",
        ] {
            assert!(!is_repo_name(bad), "{bad}");
        }
    }

    #[test]
    fn a_review_and_an_approval_name_their_person_for_the_photo() {
        let mut s = summary();
        let mut asked = pull("o/r", 1);
        asked.requested_by = Some("ana".into());
        let by_a_team = pull("o/r", 2);
        let mut approved = pull("o/r", 3);
        approved.review = Review::Approved;
        approved.approved_by = vec!["bruno".into(), "carla".into()];
        let mut nameless = pull("o/r", 4);
        nameless.review = Review::Approved;
        s.review_requests = vec![asked, by_a_team];
        s.mine = vec![approved, nameless];
        let by: Vec<(NoticeKind, u64, Option<String>)> = notices(&s)
            .into_iter()
            .map(|n| (n.kind, n.number, n.by))
            .collect();
        assert_eq!(
            by,
            [
                (NoticeKind::Review, 1, Some("ana".into())),
                // Nobody named asking (a team's request): who opened it.
                (NoticeKind::Review, 2, Some("pessoa-b".into())),
                (NoticeKind::Approved, 3, Some("bruno".into())),
                (NoticeKind::Approved, 4, None),
            ]
        );
    }

    fn keyed(key: &str) -> Notice {
        Notice {
            key: key.into(),
            kind: NoticeKind::Review,
            detail: String::new(),
            url: String::new(),
            number: 0,
            title: String::new(),
            plan: None,
            by: None,
            quote: None,
            at: None,
            file: None,
            line: None,
            reply: None,
        }
    }

    fn answered(keys: &[&str]) -> GithubSummary {
        GithubSummary {
            login: "ana".into(),
            mine: Vec::new(),
            mine_total: 0,
            review_requests: Vec::new(),
            review_requests_total: 0,
            fetched_at_ms: 0,
            merged: Vec::new(),
            approved_merged: Vec::new(),
            marks: Vec::new(),
            quotes: BTreeMap::new(),
            failed_runs: Vec::new(),
            notices: keys.iter().map(|k| keyed(k)).collect(),
            atlantis: Vec::new(),
            ..GithubSummary::default()
        }
    }

    #[test]
    fn only_each_accounts_first_good_answer_names_what_came_while_closed() {
        let mut known = Known::new();
        remember(
            &mut known,
            [("Ana", &answered(&["review:a", "action:1:t"]))],
        );
        let mut run = LastRun::new(Some((known.clone(), true)));
        let long = format!("review:{}", "x".repeat(MAX_KNOWN_KEY));
        let now = [keyed("review:a"), keyed("approved:b"), keyed(&long)];
        // A failed answer is no answer: the account is compared later.
        assert!(run.news("ana", false, &now).is_empty());
        assert_eq!(run.news("ANA", true, &now), ["approved:b"]);
        assert!(run.news("ana", true, &[keyed("failed:c")]).is_empty());
        // An account the last run never heard from: its first answer is not news.
        assert!(run.news("Bo", true, &now).is_empty());
        let mut run = LastRun::new(Some((known.clone(), true)));
        run.forget();
        assert!(run.news("ana", true, &now).is_empty());
        assert!(LastRun::new(None).news("ana", true, &now).is_empty());
        assert_eq!(known_from_json(&known_to_json(&known)), Some((known, true)));
    }

    #[test]
    fn a_quiet_one_that_tells_again_after_a_restart_is_no_news() {
        let mut s = answered(&["review:a"]);
        s.hushed = vec!["review:b".into()];
        let mut known = Known::new();
        remember(&mut known, [("ana", &s)]);
        let mut run = LastRun::new(Some((known, true)));
        let now = [keyed("review:a"), keyed("review:b"), keyed("review:c")];
        assert_eq!(run.news("ana", true, &now), ["review:c"]);
    }

    #[test]
    fn a_file_saved_before_the_new_kinds_never_makes_them_news() {
        // Saved by 0.11: no mark, and no key of #260's kinds could be in it.
        let old = serde_json::json!({ "ana": ["review:a"] }).to_string();
        let mut run = LastRun::new(known_from_json(&old));
        let now = [
            keyed("review:a"),
            keyed("approved:b"),
            keyed("changes:https://github.com/o/r/pull/1:davi:2026-12-01T10:00:00Z"),
            keyed("assigned:5"),
        ];
        assert_eq!(run.news("ana", true, &now), ["approved:b"]);
    }

    #[test]
    fn an_account_without_an_answer_keeps_what_it_had() {
        let mut known = Known::new();
        remember(
            &mut known,
            [
                ("ana", &answered(&["review:a"])),
                ("bo", &answered(&["failed:b"])),
            ],
        );
        // Only Ana answered this time.
        remember(&mut known, [("Ana", &answered(&["approved:c"]))]);
        assert_eq!(known["ana"], ["approved:c".to_owned()].into());
        assert_eq!(known["bo"], ["failed:b".to_owned()].into());
    }

    #[test]
    fn saved_keys_are_capped_and_anything_else_reads_as_none() {
        let long = "x".repeat(MAX_KNOWN_KEY + 1);
        let many: Vec<String> = (0..MAX_KNOWN + 5).map(|i| format!("k{i}")).collect();
        let text = serde_json::json!({ "ana": many, "bo": ["b"] }).to_string();
        let (read, with_260) = known_from_json(&text).unwrap();
        assert_eq!(read["ana"].len(), MAX_KNOWN);
        assert!(read["bo"].is_empty() && !with_260);
        // The most that can be written can be read back.
        let widest: Known = (0..crate::github::MAX_ACCOUNTS)
            .map(|a| {
                let login = format!("{a}{}", "\"".repeat(MAX_KNOWN_LOGIN - 2));
                let keys = (0..MAX_KNOWN / crate::github::MAX_ACCOUNTS)
                    .map(|i| format!("{a}{i:04}{}", "\"".repeat(MAX_KNOWN_KEY - 6)))
                    .collect();
                (login, keys)
            })
            .collect();
        assert!(known_to_json(&widest).len() as u64 <= MAX_KNOWN_BYTES);
        let text = serde_json::json!({ "ana": ["ok", long] }).to_string();
        assert_eq!(
            known_from_json(&text).unwrap().0["ana"],
            ["ok".to_owned()].into()
        );
        for bad in ["", "[]", "{\"a\": [1]}", "null", "{\"a\": [\"b\"]"] {
            assert_eq!(known_from_json(bad), None, "{bad}");
        }
    }

    #[test]
    fn marks_become_notices_with_their_words_under_keys_that_hold() {
        let mut s = summary();
        let comment_77 = json!("https://api.github.com/repos/o/loja-web/issues/comments/77");
        let marks = parse_marks(
            &json!([
                notification(
                    "1",
                    "mention",
                    "PullRequest",
                    "pulls/88",
                    comment_77.clone()
                ),
                notification(
                    "3",
                    "author",
                    "PullRequest",
                    "pulls/91",
                    json!("https://api.github.com/repos/o/loja-web/pulls/comments/78")
                ),
                notification("5", "assign", "PullRequest", "pulls/93", comment_77),
            ])
            .to_string(),
        );
        s.marks = marks;
        // Words not read yet: the mention shows, naming nobody; a comment
        // waits to know whose it is; an assignment has none to wait for.
        let kinds = |s: &GithubSummary| notices(s).iter().map(|n| n.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&s), [NoticeKind::Mention, NoticeKind::Assigned]);
        assert_eq!(notices(&s)[0].key, "mention:1");
        let mention = "repos/o/loja-web/issues/comments/77".to_string();
        let on_line = "repos/o/loja-web/pulls/comments/78".to_string();
        let mut words = parse_quote(
            &comment("carla", "Isso quebra no Windows?").to_string(),
            "me",
        )
        .unwrap();
        words.file = Some("src/paths.rs".into());
        words.line = Some(42);
        s.quotes.insert(mention.clone(), None);
        s.quotes.insert(on_line.clone(), Some(words.clone()));
        let all = notices(&s);
        assert_eq!(
            kinds(&s),
            [
                NoticeKind::Mention,
                NoticeKind::Comment,
                NoticeKind::Assigned
            ]
        );
        // Words that could not be read: who and what stay out.
        assert_eq!(
            (all[0].key.as_str(), all[0].by.as_deref()),
            ("mention:1", None)
        );
        assert_eq!(all[0].url, "https://github.com/o/loja-web/pull/88");
        assert_eq!(all[0].detail, "loja-web #88");
        // Nothing to answer without words (#261); an assignment has none.
        assert_eq!((&all[0].reply, &all[2].reply), (&None, &None));
        let c = &all[1];
        assert_eq!(c.key, "comment:3:78");
        assert_eq!(
            (c.by.as_deref(), c.quote.as_deref()),
            (Some("carla"), Some("Isso quebra no Windows?"))
        );
        assert_eq!(
            (c.file.as_deref(), c.line),
            (Some("src/paths.rs"), Some(42))
        );
        assert_eq!(c.url, words.url);
        // A reply from its box goes to that line's conversation (#261).
        assert_eq!(
            c.reply,
            Some(crate::reply::Place::Line {
                repo: "o/loja-web".into(),
                number: 91,
                top: 77
            })
        );
        assert_eq!(
            (all[2].key.as_str(), all[2].detail.as_str()),
            ("assigned:5", "loja-web")
        );
        assert_eq!(all[2].at.as_deref(), Some("2026-12-05T10:00:00Z"));
        // A mention's words once they name the user, under the same key: it
        // never rings twice for them.
        let said = |by: &str, body: &str| parse_quote(&comment(by, body).to_string(), "me");
        s.quotes
            .insert(mention.clone(), said("bruno", "@me, 5 s não é pouco?"));
        let m = &notices(&s)[0];
        assert_eq!(
            (m.key.as_str(), m.by.as_deref()),
            ("mention:1", Some("bruno"))
        );
        assert_eq!(
            m.reply,
            Some(crate::reply::Place::Pull {
                comment: "IC_kwDOA1b2c35Rja3q".into()
            })
        );
        // A reply that names nobody, a bot's, your own: the mention stands, without them.
        let mut app = said("ci", "@me build ok").unwrap();
        app.bot = true;
        for quote in [said("bruno", "depois"), Some(app), said("me", "@me")] {
            s.quotes.insert(mention.clone(), quote);
            let m = &notices(&s)[0];
            assert_eq!((m.key.as_str(), m.by.as_deref()), ("mention:1", None));
        }
        // A team's mention takes words that name a team.
        s.marks[0].team = true;
        s.quotes
            .insert(mention.clone(), said("bruno", "@acme/infra olhem isso"));
        assert_eq!(notices(&s)[0].by.as_deref(), Some("bruno"));
        // Your own words, an app's or Atlantis's on your pull request (even
        // once merged, out of your open ones): no comment to tell.
        let mut own = words.clone();
        own.by = "Me".into();
        let mut app = words.clone();
        app.bot = true;
        let mut atlantis = words.clone();
        atlantis.by = "atlantis-acme".into();
        let mut planned = pull("o/loja-web", 91);
        planned.plan = Some(plan(Stage::Planned, 1, 0));
        for (open, merged) in [(vec![planned.clone()], vec![]), (vec![], vec![planned])] {
            (s.mine, s.merged) = (open, merged);
            for quote in [&own, &app, &atlantis] {
                s.quotes.insert(on_line.clone(), Some(quote.clone()));
                assert!(!kinds(&s).contains(&NoticeKind::Comment));
            }
        }
        // Words that came in a change request: its own notice tells them.
        let mut asked = pull("o/loja-web", 91);
        asked.changes = vec![Change {
            by: "carla".into(),
            at: None,
            review: Some(13),
        }];
        s.mine = vec![asked];
        s.merged = vec![];
        words.review = Some(13);
        s.quotes.insert(on_line.clone(), Some(words.clone()));
        assert!(!kinds(&s).contains(&NoticeKind::Comment));
        // Change requests turned off: the comment tells them instead.
        s.off = vec!["changes_requested".into()];
        assert!(kinds(&s).contains(&NoticeKind::Comment));
        assert!(!kinds(&s).contains(&NoticeKind::ChangesRequested));
        s.off.clear();
        words.review = Some(14);
        s.quotes.insert(on_line, Some(words));
        assert!(kinds(&s).contains(&NoticeKind::Comment));
    }

    #[test]
    fn each_change_asked_on_your_pull_request_is_amber_with_its_words_once_read() {
        let mut s = summary();
        let mut asked = pull("o/loja-web", 94);
        let change = |by: &str, at: &str, review: u64| Change {
            by: by.into(),
            at: Some(at.into()),
            review: Some(review),
        };
        asked.changes = vec![
            change("davi", "2026-12-05T11:00:00Z", 13),
            change("ana", "2026-12-05T10:00:00Z", 12),
        ];
        s.mine = vec![asked.clone(), pull("o/loja-web", 95)];
        let all = notices(&s);
        assert_eq!(all.len(), 2);
        let n = &all[0];
        assert_eq!(n.kind, NoticeKind::ChangesRequested);
        assert_eq!(
            n.key,
            "changes:https://github.com/o/loja-web/pull/94:davi:2026-12-05T11:00:00Z"
        );
        assert_eq!((n.by.as_deref(), n.quote.as_deref()), (Some("davi"), None));
        assert_eq!(
            (n.detail.as_str(), n.url.as_str()),
            ("loja-web #94", asked.url.as_str())
        );
        let path = review_path(&asked, &asked.changes[0]).unwrap();
        assert_eq!(path, "repos/o/loja-web/pulls/94/reviews/13");
        let mut words = parse_quote(
            &comment("davi", "O menu fecha sozinho no celular.").to_string(),
            "me",
        )
        .unwrap();
        words.url = "https://github.com/o/loja-web/pull/94#pullrequestreview-13".into();
        s.quotes.insert(path, Some(words.clone()));
        let n = &notices(&s)[0];
        assert_eq!(n.quote.as_deref(), Some("O menu fecha sozinho no celular."));
        assert_eq!(n.url, words.url);
        // Davi's withdrawn: Ana's stands as it was, never told again.
        s.mine[0].changes.remove(0);
        assert_eq!(notices(&s)[0].key, all[1].key);
        // A repository name that could not be a path: no words asked.
        asked.repo = "o/../x".into();
        assert_eq!(review_path(&asked, &asked.changes[0]), None);
    }

    #[test]
    fn a_pull_request_you_approved_is_news_for_an_hour_after_its_merge() {
        let hour = 60 * 60 * 1000;
        let mut s = summary();
        s.fetched_at_ms = 1_796_472_000_000; // 2026-12-05T12:00:00Z
        let merged = |number: u64, at: &str, plan: Option<Plan>| {
            let mut p = pull("o/infra-aws", number);
            p.merged_at = Some(at.into());
            p.merged_by = Some("ana".into());
            p.you_approved = true;
            p.plan = plan;
            p
        };
        let at = "2026-12-05T11:30:00Z";
        let mut applied = plan(Stage::Applied, 2, 0);
        applied.at = "2026-12-05T11:40:00Z".into();
        let mut no_changes = plan(Stage::Planned, 0, 0);
        no_changes.at = "2026-12-05T11:40:00Z".into();
        let mut yours = merged(420, at, Some(applied.clone()));
        yours.merged_by = Some("Me".into());
        let mut yours_unapplied = merged(421, at, Some(plan(Stage::Planned, 1, 0)));
        yours_unapplied.merged_by = Some("me".into());
        s.approved_merged = vec![
            merged(412, at, Some(applied)),
            merged(413, at, Some(plan(Stage::Planned, 2, 0))),
            merged(414, at, Some(plan(Stage::ApplyFailed, 2, 0))),
            merged(415, at, Some(no_changes)),
            merged(416, at, None),
            merged(417, "2026-12-05T10:59:59Z", None),
            // Failed, locked or still planning: nothing was applied.
            merged(418, at, Some(plan(Stage::PlanFailed, 0, 0))),
            merged(419, at, Some(plan(Stage::Locked, 1, 0))),
            merged(422, at, Some(plan(Stage::Planning, 0, 0))),
            merged(423, at, Some(plan(Stage::Applying, 1, 0))),
            // Merged by you: only when its plan was never applied.
            yours,
            yours_unapplied,
        ];
        let all = notices(&s);
        let told: Vec<(u64, NoticeKind)> = all.iter().map(|n| (n.number, n.kind)).collect();
        assert_eq!(
            told,
            [
                (412, NoticeKind::Merged),
                (413, NoticeKind::MergedUnapplied),
                (414, NoticeKind::MergedUnapplied),
                (415, NoticeKind::Merged),
                (416, NoticeKind::Merged),
                (418, NoticeKind::MergedUnapplied),
                (419, NoticeKind::MergedUnapplied),
                (422, NoticeKind::MergedUnapplied),
                (423, NoticeKind::Merged),
                (421, NoticeKind::MergedUnapplied),
            ]
        );
        let n = &all[0];
        assert_eq!(n.key, "merged:https://github.com/o/infra-aws/pull/412");
        assert_eq!(
            (n.detail.as_str(), n.by.as_deref()),
            ("infra-aws", Some("ana"))
        );
        assert_eq!(n.at.as_deref(), Some("2026-12-05T11:30:00Z"));
        assert_eq!(n.plan.as_ref().map(|p| p.stage), Some(Stage::Applied));
        s.fetched_at_ms += hour;
        assert!(notices(&s).is_empty());
    }

    #[test]
    fn notices_turned_off_are_left_out_and_the_rest_stay() {
        let mut s = summary();
        let mut asked = pull("o/r", 1);
        asked.changes = vec![Change {
            by: "davi".into(),
            at: None,
            review: None,
        }];
        asked.checks = Checks::Failing;
        s.mine = vec![asked];
        let off: Vec<String> = vec!["changes_requested".into(), "nonsense".into()];
        let kinds = |notices: &[Notice]| notices.iter().map(|n| n.kind).collect::<Vec<_>>();
        let mut all = notices(&s);
        keep_switched_on(&mut all, &off);
        assert_eq!(kinds(&all), [NoticeKind::Failed]);
        // The summary's own switches leave out the same.
        s.off = off;
        assert_eq!(kinds(&notices(&s)), [NoticeKind::Failed]);
    }

    #[test]
    fn the_new_notices_each_have_a_switch_and_the_rest_none() {
        let switches: Vec<&str> = [
            NoticeKind::Mention,
            NoticeKind::Comment,
            NoticeKind::ChangesRequested,
            NoticeKind::Assigned,
            NoticeKind::Merged,
            NoticeKind::MergedUnapplied,
        ]
        .iter()
        .filter_map(|kind| kind.switch())
        .collect();
        assert_eq!(
            switches,
            [
                "mention",
                "comment",
                "changes_requested",
                "assigned",
                "merged",
                "merged"
            ]
        );
        assert!(switches.iter().all(|name| is_notice_switch(name)));
        assert_eq!(NoticeKind::Review.switch(), None);
        assert!(!is_notice_switch("review") && !is_notice_switch(""));
    }
}
