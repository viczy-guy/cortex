//! Bounded parsing of the fixed GitHub CLI response.
use serde::Serialize;
use serde_json::Value;

pub const MAX_ACCOUNTS: usize = 10;
/// Pull requests are read again this long after a check while somebody uses
/// the computer (decided by the maintainer, 04/12/2026: what asks for you on
/// GitHub shows in seconds; it costs 1 of GitHub's 5,000 points an hour).
pub const POLL_SECS: u64 = 5;
/// The pace while nobody looks (#157): nobody sees the island, and a GitHub
/// that refuses is not asked every few seconds.
pub const POLL_SLOW_SECS: u64 = 60;

/// Whether the poller checks again `slept_secs` after its last check.
pub fn poll_due(slept_secs: u64, away: bool, failing: bool) -> bool {
    slept_secs >= POLL_SLOW_SECS || (slept_secs >= POLL_SECS && !away && !failing)
}
pub const DEVICE_URL: &str = "https://github.com/login/device";
pub const CLI_URL: &str = "https://cli.github.com/";

/// The release page of a Cortex version (Settings → About → "What's new").
pub fn release_notes_url(version: &str) -> String {
    format!("https://github.com/viczy-guy/cortex/releases/tag/v{version}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GhAccount {
    pub login: String,
    pub active: bool,
    pub valid: bool,
}

/// Enterprise Managed Users add `_` and their enterprise's short code
/// (`mona-cat_octo`). A login must never start like a command-line flag.
pub fn is_valid_login(login: &str) -> bool {
    login.len() <= 39
        && login
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// GitHub's own id for a node, as its GraphQL API writes it: `PR_kwDO…`, or
/// the older base64.
pub fn is_node_id(id: &str) -> bool {
    (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'=' | b'+' | b'/'))
}

pub fn is_valid_token(token: &str) -> bool {
    (1..=255).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn github_hosts(value: &Value) -> Option<&[Value]> {
    match value.get("hosts")?.as_object()?.get("github.com") {
        Some(host) => Some(host.as_array()?.as_slice()),
        None => Some(&[]),
    }
}

fn account(entry: &Value) -> Option<GhAccount> {
    let login = entry["login"].as_str().filter(|s| is_valid_login(s))?;
    Some(GhAccount {
        login: login.into(),
        active: entry["active"].as_bool()?,
        valid: entry["state"].as_str()? == "success",
    })
}

pub fn parse_accounts(json: &str) -> Option<Vec<GhAccount>> {
    let value = serde_json::from_str(json).ok()?;
    let mut accounts: Vec<GhAccount> = Vec::new();
    for entry in github_hosts(&value)?.iter().filter_map(account) {
        if !accounts
            .iter()
            .any(|a| a.login.eq_ignore_ascii_case(&entry.login))
        {
            accounts.push(entry);
            if accounts.len() == MAX_ACCOUNTS {
                break;
            }
        }
    }
    Some(accounts)
}

/// Account restoration must also work when a newly added account displaces
/// the previous one from the capped display list.
pub fn has_account(json: &str, login: &str) -> Option<bool> {
    let value = serde_json::from_str(json).ok()?;
    Some(
        github_hosts(&value)?
            .iter()
            .filter_map(account)
            .any(|a| a.login.eq_ignore_ascii_case(login)),
    )
}

pub fn active_account(json: &str) -> Option<Option<String>> {
    let value = serde_json::from_str(json).ok()?;
    match github_hosts(&value)?
        .iter()
        .find(|entry| entry["active"].as_bool() == Some(true))
    {
        Some(entry) => Some(Some(account(entry)?.login)),
        None => Some(None),
    }
}

pub fn device_code(line: &str) -> Option<String> {
    line.as_bytes().windows(9).find_map(|candidate| {
        (candidate[4] == b'-'
            && candidate[..4]
                .iter()
                .chain(&candidate[5..])
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
        .then(|| String::from_utf8_lossy(candidate).into_owned())
    })
}

pub fn account_is_shown(hidden: &[String], login: &str) -> bool {
    !hidden.iter().any(|name| name.eq_ignore_ascii_case(login))
}

/// "ok" when a shown account fetched or every account is hidden; otherwise
/// "error" when a shown account failed, else "signed_out" (sign-in fixes it).
pub fn overall_state(accounts: impl Iterator<Item = &'static str>) -> &'static str {
    let (mut any, mut shown, mut failed) = (false, false, false);
    for account in accounts {
        any = true;
        match account {
            "ok" => return "ok",
            "hidden" => {}
            "error" => (shown, failed) = (true, true),
            _ => shown = true,
        }
    }
    if failed {
        "error"
    } else if any && !shown {
        "ok"
    } else {
        "signed_out"
    }
}

pub const MAX_PULLS: usize = 20;
/// A pull request's checks shown by name, and its approvers named (#255).
const MAX_CHECK_RUNS: usize = 8;
pub(crate) const MAX_CHECK_NAME_CHARS: usize = 60;
const MAX_APPROVERS: usize = 3;
/// The reviewers' latest opinions read, `latestOpinionatedReviews(last: 10)`:
/// every change asked among them is told (#260).
const MAX_OPINIONS: usize = 10;
const MAX_TITLE_CHARS: usize = 200;
const MAX_REPO_CHARS: usize = 140;
const MAX_LOGIN_CHARS: usize = 64;
/// The one query Cortex sends through `gh api graphql`. GitHub counts one
/// request per connection on each node and charges a point per 100, rounded:
/// it stays under 150 to cost 1 point a check (#260).
pub const QUERY: &str = r#"query {
  viewer { login }
  mine: search(query: "is:open is:pr author:@me archived:false sort:updated-desc", type: ISSUE, first: 20) {
    issueCount
    nodes { ... on PullRequest { id number title url isDraft reviewDecision updatedAt headRefName repository { nameWithOwner } author { login } additions deletions changedFiles
      latestOpinionatedReviews(last: 10) { nodes { state submittedAt fullDatabaseId author { __typename login } } }
      commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 100) { nodes { __typename ... on CheckRun { name status conclusion startedAt checkSuite { app { slug name logoUrl } } } ... on StatusContext { context state } } } } status { contexts { context state description createdAt targetUrl creator { login } } } } } } } }
  }
  reviews: search(query: "is:open is:pr review-requested:@me archived:false sort:updated-desc", type: ISSUE, first: 20) {
    issueCount
    nodes { ... on PullRequest { id number title url isDraft reviewDecision updatedAt headRefOid repository { nameWithOwner } author { __typename login avatarUrl ... on User { name } } additions deletions changedFiles
      timelineItems(itemTypes: [REVIEW_REQUESTED_EVENT], last: 10) { nodes { ... on ReviewRequestedEvent { createdAt actor { login } requestedReviewer { ... on User { login } } } } }
      commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 100) { nodes { __typename ... on CheckRun { name status conclusion startedAt checkSuite { app { slug name logoUrl } } } ... on StatusContext { context state } } } } status { contexts { context state description createdAt targetUrl creator { login } } } } } } } }
  }
  merged: search(query: "is:pr is:merged author:@me archived:false sort:updated-desc", type: ISSUE, first: 5) {
    nodes { ... on PullRequest { number title url isDraft reviewDecision updatedAt mergedAt repository { nameWithOwner } author { login }
      commits(last: 1) { nodes { commit { status { contexts { context state description createdAt targetUrl creator { login } } } } } } } }
  }
  approved: search(query: "is:pr is:merged reviewed-by:@me review:approved archived:false sort:updated-desc", type: ISSUE, first: 10) {
    nodes { ... on PullRequest { number title url isDraft updatedAt mergedAt mergedBy { login } baseRefName repository { nameWithOwner } author { __typename login avatarUrl ... on User { name } } additions deletions changedFiles
      latestOpinionatedReviews(last: 10) { nodes { state author { login } } }
      commits(last: 1) { nodes { commit { status { contexts { context state description createdAt targetUrl creator { login } } } } } } } }
  }
}"#;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Checks {
    Passing,
    Failing,
    Pending,
    #[default]
    None,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Review {
    Approved,
    ChangesRequested,
    Required,
    #[default]
    None,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PullRequest {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub draft: bool,
    pub author: Option<String>,
    /// Another's: their name, whether GitHub says it is a robot, and where a
    /// robot's image is (#308).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub author_bot: bool,
    #[serde(skip)]
    pub author_logo: Option<String>,
    /// Whether it tells the user, by what they chose of its author (#308).
    pub tell: crate::people::Tell,
    pub checks: Checks,
    pub review: Review,
    /// Changes with every push and comment: when unchanged, its plan is too.
    pub updated_at: String,
    /// Its latest Atlantis run, from the statuses; the shell adds the
    /// detail of the plan comment (#161).
    pub plan: Option<crate::atlantis::Plan>,
    /// Its branch: a failed run there is this pull request failing.
    #[serde(skip)]
    pub head: String,
    /// On a review request: the commit it is at, so each is analysed once (#305).
    #[serde(skip)]
    pub head_oid: String,
    /// On a review request: when the user's review was asked for, as GitHub
    /// writes it (ISO 8601), for how long it waits; and who asked (#179).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<String>,
    /// On a review request or one of yours: GitHub's own id for it, where a
    /// review from the island goes (#91), and a comment to Atlantis (#163);
    /// a renamed repository never moves it. The box keeps it, so a review
    /// goes only to the pull request it showed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub node_id: String,
    /// Its size as GitHub counts it: lines added and removed, files (#255).
    pub additions: u64,
    pub deletions: u64,
    pub files: u64,
    /// The user's own: its checks by name, the failing first (#255).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check_runs: Vec<CheckRun>,
    /// The user's own: who approved it, and when the last of them did (#255).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub approved_by: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<String>,
    /// The user's own: each reviewer whose latest opinion asks for changes,
    /// the newest first; never a bot's (#260).
    #[serde(skip)]
    pub changes: Vec<Change>,
    /// One merged: when; and one the user reviewed, by whom, into which
    /// branch, and whether the user's latest review approved it (#260).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<String>,
    #[serde(skip)]
    pub merged_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(skip)]
    pub you_approved: bool,
    /// The robots at work on it, and the ones that wrote (#308).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub robots: Vec<crate::robots::Robot>,
}

/// A change request standing on the user's pull request (#260): who, when,
/// and the review's id, for its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub by: String,
    pub at: Option<String>,
    pub review: Option<u64>,
}

/// One of a pull request's checks, by its name (#255).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckRun {
    pub name: String,
    pub state: Checks,
}

pub(crate) fn urgency(c: &Checks) -> u8 {
    match c {
        Checks::Failing => 0,
        Checks::Pending => 1,
        _ => 2,
    }
}

/// One check of a rollup: its whole name and its state; none for one that
/// says neither.
pub(crate) fn check_state(node: &Value) -> Option<(String, Checks)> {
    let (name, state) = if node["__typename"] == "CheckRun" {
        let state = match (node["status"].as_str(), node["conclusion"].as_str()) {
            (Some("COMPLETED"), Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) => Checks::Passing,
            (
                Some("COMPLETED"),
                Some("FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE"),
            ) => Checks::Failing,
            (Some("COMPLETED"), _) | (None, _) => return None,
            _ => Checks::Pending,
        };
        (node["name"].as_str(), state)
    } else {
        let state = match node["state"].as_str() {
            Some("SUCCESS") => Checks::Passing,
            Some("FAILURE" | "ERROR") => Checks::Failing,
            Some("PENDING" | "EXPECTED") => Checks::Pending,
            _ => return None,
        };
        (node["context"].as_str(), state)
    };
    let name = name.map(clean_line).filter(|n| !n.is_empty())?;
    Some((name, state))
}

/// Its checks by name, each once in its most urgent state, the failing first.
/// None when the rollup failed and its failing check was not among those read:
/// the rest alone would look green.
fn check_runs(n: &Value) -> Vec<CheckRun> {
    let rollup = n.pointer("/commits/nodes/0/commit/statusCheckRollup");
    let Some(nodes) = rollup
        .and_then(|r| r.pointer("/contexts/nodes"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    // By the whole name: two long names alike in their first characters stay two.
    let mut runs: Vec<(String, CheckRun)> = Vec::new();
    for node in nodes {
        let Some((name, state)) = check_state(node) else {
            continue;
        };
        match runs.iter_mut().find(|(whole, _)| *whole == name) {
            Some((_, run)) if urgency(&state) < urgency(&run.state) => run.state = state,
            Some(_) => {}
            None => {
                let shown = crate::session::truncate(&name, MAX_CHECK_NAME_CHARS);
                runs.push((name, CheckRun { name: shown, state }));
            }
        }
    }
    let failed = matches!(
        rollup.and_then(|r| r["state"].as_str()),
        Some("FAILURE" | "ERROR")
    );
    if failed && !runs.iter().any(|(_, r)| r.state == Checks::Failing) {
        return Vec::new();
    }
    let mut runs: Vec<CheckRun> = runs.into_iter().map(|(_, run)| run).collect();
    runs.sort_by_key(|r| urgency(&r.state));
    runs.truncate(MAX_CHECK_RUNS);
    runs
}

/// Each reviewer's latest opinion in `state`, the newest first: who, when,
/// the review's id, and whether a bot gave it. Opinions leave comments out:
/// a reply after a request does not hide it (#260).
fn opinions<'a>(n: &'a Value, state: &str) -> Vec<(&'a str, Option<&'a str>, Option<u64>, bool)> {
    let mut reviews: Vec<_> = n
        .pointer("/latestOpinionatedReviews/nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|review| review["state"] == state)
        .filter_map(|review| {
            let login = review["author"]["login"]
                .as_str()
                .filter(|s| !s.is_empty() && s.chars().count() <= MAX_LOGIN_CHARS)?;
            // A BigInt, which GitHub sends as text.
            let id = &review["fullDatabaseId"];
            Some((
                login,
                review["submittedAt"].as_str().filter(|t| t.len() <= 25),
                id.as_str()
                    .and_then(|id| id.parse().ok())
                    .or_else(|| id.as_u64())
                    .filter(|id| *id > 0),
                review["author"]["__typename"] == "Bot",
            ))
        })
        .collect();
    // ISO 8601 sorts as text; one without a time goes last.
    reviews.sort_by(|a, b| b.1.cmp(&a.1));
    reviews
}

/// A line of text from GitHub: control characters made spaces, trimmed.
fn clean_line(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.trim().to_owned()
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct GithubSummary {
    pub login: String,
    pub mine: Vec<PullRequest>,
    pub mine_total: u32,
    pub review_requests: Vec<PullRequest>,
    pub review_requests_total: u32,
    pub fetched_at_ms: u64,
    /// The user's last merged pull requests: an Atlantis apply merges its
    /// pull request at once, and is news a little longer (#161).
    #[serde(skip)]
    pub merged: Vec<PullRequest>,
    /// Others' pull requests the user approved, lately merged (#260).
    pub approved_merged: Vec<PullRequest>,
    /// The ones of whoever the user hid (#308): the open ones are only
    /// counted, behind a click; the merged ones are kept for a change of mind.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<PullRequest>,
    #[serde(skip)]
    pub hidden_merged: Vec<PullRequest>,
    /// The keys of the notices their choice keeps quiet: told again, they
    /// are no news.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hushed: Vec<String>,
    /// What GitHub's notifications mark for the user, and the words of the
    /// comments and reviews behind them; filled in by the shell (#260).
    #[serde(skip)]
    pub marks: Vec<crate::notices::Mark>,
    /// By the comment's or review's API path: its words, or `None` when
    /// they could not be read; one not read yet is left out.
    #[serde(skip)]
    pub quotes: std::collections::BTreeMap<String, Option<crate::notices::Quote>>,
    /// Failed actions the user started; filled in by the shell (#131).
    #[serde(skip)]
    pub failed_runs: Vec<crate::notices::FailedRun>,
    /// What the island tells about this account, from all of the above.
    pub notices: Vec<crate::notices::Notice>,
    /// The pull requests in the island's Atlantis tab (#173).
    pub atlantis: Vec<crate::notices::Watched>,
    /// The notices turned off when this answer was read (#260): one turned
    /// back on is no news at the next answer, only what came after.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}
impl GithubSummary {
    /// Own pull requests whose checks are failing.
    pub fn failing(&self) -> usize {
        self.mine
            .iter()
            .filter(|p| p.checks == Checks::Failing)
            .count()
    }
    /// Whether the URL is one of the links in this summary, a plan
    /// comment's and an Atlantis live log's included (#173), and a comment
    /// on one of its pull requests (#308).
    pub fn has_url(&self, url: &str) -> bool {
        let in_plan = |plan: Option<&crate::atlantis::Plan>| plan.is_some_and(|p| p.has_link(url));
        self.mine
            .iter()
            .chain(&self.review_requests)
            .chain(&self.merged)
            .chain(&self.approved_merged)
            .chain(&self.hidden)
            .any(|p| {
                p.url == url
                    || in_plan(p.plan.as_ref())
                    || crate::robots::is_comment_of(url, &p.url)
            })
            || self
                .notices
                .iter()
                .any(|n| n.url == url || in_plan(n.plan.as_ref()))
    }
}
/// A link the island may open: on github.com, bounded, in one piece.
pub(crate) fn is_github_url(url: &str) -> bool {
    url.starts_with("https://github.com/")
        && url.chars().count() <= 512
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn count(v: &Value) -> u32 {
    v["issueCount"].as_u64().unwrap_or(0).min(u32::MAX as u64) as u32
}
/// When the viewer's review was last asked for, and by whom: the latest
/// request naming them, else the latest one naming no user (a team's); else
/// unknown.
fn requested(n: &Value, viewer: &str) -> (Option<String>, Option<String>) {
    // "2026-11-26T10:00:00Z", or with a fraction or an offset.
    fn at(e: &Value) -> Option<&str> {
        e["createdAt"].as_str().filter(|t| {
            let b = t.as_bytes();
            (20..=25).contains(&b.len())
                && b[..4].iter().all(u8::is_ascii_digit)
                && b[4] == b'-'
                && b[10] == b'T'
        })
    }
    let Some(events) = n.pointer("/timelineItems/nodes").and_then(Value::as_array) else {
        return (None, None);
    };
    let event = events
        .iter()
        .rev()
        .find(|e| e["requestedReviewer"]["login"].as_str() == Some(viewer) && at(e).is_some())
        .or_else(|| {
            events
                .iter()
                .rev()
                .find(|e| e["requestedReviewer"]["login"].is_null() && at(e).is_some())
        });
    let Some(event) = event else {
        return (None, None);
    };
    let by = event["actor"]["login"]
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= MAX_LOGIN_CHARS);
    (at(event).map(str::to_owned), by.map(str::to_owned))
}
fn pulls(v: &Value, viewer: &str) -> Vec<PullRequest> {
    v["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let number = n["number"].as_u64().filter(|n| *n > 0)?;
            let title = n["title"].as_str()?;
            let repo = n["repository"]["nameWithOwner"].as_str()?;
            if repo.is_empty() || repo.chars().count() > MAX_REPO_CHARS {
                return None;
            }
            let url = n["url"].as_str().filter(|u| is_github_url(u))?;
            let clean: String = title
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let clean = clean.trim();
            let mut title: String = clean.chars().take(MAX_TITLE_CHARS).collect();
            if clean.chars().count() > MAX_TITLE_CHARS {
                title.push('…');
            }
            let checks = match n
                .pointer("/commits/nodes/0/commit/statusCheckRollup/state")
                .and_then(Value::as_str)
            {
                Some("SUCCESS") => Checks::Passing,
                Some("FAILURE" | "ERROR") => Checks::Failing,
                Some("PENDING" | "EXPECTED") => Checks::Pending,
                _ => Checks::None,
            };
            let review = match n["reviewDecision"].as_str() {
                Some("APPROVED") => Review::Approved,
                Some("CHANGES_REQUESTED") => Review::ChangesRequested,
                Some("REVIEW_REQUIRED") => Review::Required,
                _ => Review::None,
            };
            let updated_at = n["updatedAt"]
                .as_str()
                .filter(|t| t.len() <= 25)
                .unwrap_or_default();
            let (requested_at, requested_by) = requested(n, viewer);
            let approvals = opinions(n, "APPROVED");
            let changes = opinions(n, "CHANGES_REQUESTED")
                .into_iter()
                .filter(|(.., bot)| !bot)
                .take(MAX_OPINIONS)
                .map(|(by, at, review, _)| Change {
                    by: by.into(),
                    at: at.map(str::to_owned),
                    review,
                })
                .collect();
            let size = |field: &str| n[field].as_u64().unwrap_or(0);
            let login = |field: &str| {
                n[field]["login"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.chars().count() <= MAX_LOGIN_CHARS)
                    .map(str::to_owned)
            };
            Some(PullRequest {
                repo: repo.into(),
                number,
                title,
                url: url.into(),
                draft: n["isDraft"].as_bool().unwrap_or(false),
                author: login("author"),
                author_name: n["author"]["name"]
                    .as_str()
                    .and_then(crate::people::person_name),
                author_bot: n["author"]["__typename"] == "Bot",
                author_logo: n["author"]["avatarUrl"].as_str().map(str::to_owned),
                tell: Default::default(),
                checks,
                review,
                updated_at: updated_at.into(),
                plan: n
                    .pointer("/commits/nodes/0/commit/status/contexts")
                    .and_then(crate::atlantis::from_statuses)
                    .map(|mut plan| {
                        // GitHub Actions report through check runs, not
                        // statuses: an own pull request's come in its rollup.
                        let runs =
                            n.pointer("/commits/nodes/0/commit/statusCheckRollup/contexts/nodes");
                        plan.checks_failed |= runs.and_then(Value::as_array).is_some_and(|all| {
                            all.iter().any(|run| {
                                matches!(
                                    run["conclusion"].as_str(),
                                    Some("FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE")
                                )
                            })
                        });
                        plan
                    }),
                head: n["headRefName"]
                    .as_str()
                    .filter(|h| h.chars().count() <= 255)
                    .unwrap_or_default()
                    .into(),
                head_oid: n["headRefOid"]
                    .as_str()
                    .filter(|o| {
                        (40..=64).contains(&o.len()) && o.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    .unwrap_or_default()
                    .into(),
                requested_at,
                requested_by,
                node_id: n["id"]
                    .as_str()
                    .filter(|id| is_node_id(id))
                    .unwrap_or_default()
                    .into(),
                additions: size("additions"),
                deletions: size("deletions"),
                files: size("changedFiles"),
                check_runs: check_runs(n),
                approved_by: approvals
                    .iter()
                    .take(MAX_APPROVERS)
                    .map(|(by, ..)| (*by).to_owned())
                    .collect(),
                approved_at: approvals
                    .first()
                    .and_then(|(_, at, ..)| at.map(str::to_owned)),
                changes,
                merged_at: n["mergedAt"]
                    .as_str()
                    .filter(|t| t.len() <= 25)
                    .map(str::to_owned),
                merged_by: login("mergedBy"),
                base: n["baseRefName"]
                    .as_str()
                    .map(clean_line)
                    .filter(|b| !b.is_empty() && b.chars().count() <= 255),
                you_approved: approvals
                    .iter()
                    .any(|(by, ..)| by.eq_ignore_ascii_case(viewer)),
                robots: crate::robots::robots(n),
            })
        })
        .take(MAX_PULLS)
        .collect()
}
/// Parse the stdout of the fixed `gh api graphql` query.
pub fn parse_summary(json: &str, now_ms: u64) -> Option<GithubSummary> {
    let v: Value = serde_json::from_str(json).ok()?;
    let d = v.get("data")?;
    let login = d["viewer"]["login"].as_str()?;
    if login.is_empty() || login.chars().count() > MAX_LOGIN_CHARS {
        return None;
    }
    let mine = d.get("mine").filter(|v| v.is_object())?;
    let reviews = d.get("reviews").filter(|v| v.is_object())?;
    Some(GithubSummary {
        login: login.into(),
        mine: pulls(mine, login),
        mine_total: count(mine),
        review_requests: pulls(reviews, login),
        review_requests_total: count(reviews),
        fetched_at_ms: now_ms,
        // Optional: an answer without them still counts.
        merged: d
            .get("merged")
            .filter(|v| v.is_object())
            .map(|v| pulls(v, login))
            .unwrap_or_default(),
        approved_merged: d
            .get("approved")
            .filter(|v| v.is_object())
            .map(|v| pulls(v, login))
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.you_approved && p.merged_at.is_some())
            .collect(),
        ..GithubSummary::default()
    })
}
#[cfg(test)]
mod tests {
    #[test]
    fn pull_requests_are_read_every_5_s_and_once_a_minute_when_nobody_looks_or_failing() {
        use super::poll_due;
        assert!(!poll_due(0, false, false));
        assert!(poll_due(5, false, false));
        for slept in [5, 30, 55] {
            assert!(!poll_due(slept, true, false));
            assert!(!poll_due(slept, false, true));
        }
        assert!(poll_due(60, true, false));
        assert!(poll_due(60, false, true));
        // Back after 30 s: read at once.
        assert!(poll_due(30, false, false));
    }

    use super::*;
    use serde_json::json;
    #[test]
    fn release_notes_url_points_at_the_version_tag() {
        assert_eq!(
            release_notes_url("0.1.0"),
            "https://github.com/viczy-guy/cortex/releases/tag/v0.1.0"
        );
    }
    #[test]
    fn github_accounts_include_broken_accounts_and_skip_invalid_entries() {
        let input = json!({"hosts":{"github.com":[
            {"state":"success","active":true,"host":"github.com","login":"alice","tokenSource":"keyring","scopes":"repo","gitProtocol":"https"},
            {"state":"error","active":false,"host":"github.com","login":"bob"},
            {"state":"success","active":false,"login":"Alice"},
            {"state":"success","active":false,"login":"-x"},
            {"state":"success","active":"yes","login":"carol"}
        ],"other.example":[{"state":"success","active":true,"login":"other"}]}});
        assert_eq!(
            parse_accounts(&input.to_string()).unwrap(),
            [
                GhAccount {
                    login: "alice".into(),
                    active: true,
                    valid: true
                },
                GhAccount {
                    login: "bob".into(),
                    active: false,
                    valid: false
                },
            ]
        );
        assert_eq!(parse_accounts(r#"{"hosts":{}}"#), Some(vec![]));
        assert_eq!(parse_accounts("{}"), None);
        assert_eq!(parse_accounts("invalid"), None);
    }

    #[test]
    fn account_restoration_can_find_an_account_outside_the_display_limit() {
        let accounts: Vec<_> = (0..=MAX_ACCOUNTS).map(|i| {
            json!({"login":format!("user{i}"),"active":i == MAX_ACCOUNTS,"state":"success"})
        }).collect();
        let input = json!({"hosts":{"github.com":accounts}}).to_string();
        let active = format!("user{MAX_ACCOUNTS}");
        let displayed = parse_accounts(&input).unwrap();
        assert_eq!(displayed.len(), MAX_ACCOUNTS);
        assert!(displayed.iter().all(|account| !account.active));
        assert_eq!(has_account(&input, &active), Some(true));
        assert_eq!(active_account(&input), Some(Some(active)));
        assert_eq!(
            active_account(
                r#"{"hosts":{"github.com":[{"login":"-x","active":true,"state":"success"}]}}"#
            ),
            None
        );
    }

    #[test]
    fn credentials_reject_invalid_characters_and_lengths() {
        for login in ["-x", "_x", "a b", "a/b", "", &"a".repeat(40)] {
            assert!(!is_valid_login(login));
        }
        for token in ["a-b", "a b", "", &"a".repeat(256)] {
            assert!(!is_valid_token(token));
        }
        assert!(is_valid_login("a-123"));
        assert!(is_valid_token("github_pat_123"));
    }

    #[test]
    fn an_enterprise_managed_user_is_listed_and_can_be_the_active_account() {
        let input = json!({"hosts":{"github.com":[
            {"state":"success","active":true,"login":"mona-cat_octo"},
            {"state":"success","active":false,"login":"alice"}
        ]}})
        .to_string();
        let logins: Vec<_> = parse_accounts(&input)
            .unwrap()
            .into_iter()
            .map(|a| a.login)
            .collect();
        assert_eq!(logins, ["mona-cat_octo", "alice"]);
        assert_eq!(active_account(&input), Some(Some("mona-cat_octo".into())));
        assert_eq!(has_account(&input, "mona-cat_octo"), Some(true));
    }

    #[test]
    fn both_sign_in_formats_yield_a_device_code() {
        for line in [
            "! One-time code (ABCD-1234) copied to clipboard",
            "! First copy your one-time code: ABCD-1234",
        ] {
            assert_eq!(device_code(line).as_deref(), Some("ABCD-1234"));
        }
        assert_eq!(device_code("Open this URL to continue"), None);
    }

    #[test]
    fn hidden_accounts_do_not_count_as_failed_fetches() {
        assert_eq!(overall_state([].into_iter()), "signed_out");
        assert_eq!(overall_state(["hidden"].into_iter()), "ok");
        assert_eq!(overall_state(["error", "hidden"].into_iter()), "error");
        assert_eq!(overall_state(["error", "ok"].into_iter()), "ok");
    }

    #[test]
    fn an_account_that_needs_sign_in_is_not_a_failed_request() {
        assert_eq!(overall_state(["signed_out"].into_iter()), "signed_out");
        assert_eq!(
            overall_state(["hidden", "signed_out"].into_iter()),
            "signed_out"
        );
        assert_eq!(overall_state(["signed_out", "error"].into_iter()), "error");
        assert_eq!(overall_state(["signed_out", "ok"].into_iter()), "ok");
        assert!(!account_is_shown(&["Alice".into()], "alice"));
        assert!(account_is_shown(&["Alice".into()], "bob"));
    }

    fn node() -> Value {
        json!({"number":42,"title":"Fix it","url":"https://github.com/o/r/pull/42","isDraft":true,"repository":{"nameWithOwner":"o/r"},"author":{"login":"alice"},"reviewDecision":"APPROVED","commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE"}}}]}})
    }
    fn response(nodes: Vec<Value>) -> Value {
        json!({"data":{"viewer":{"login":"alice"},"mine":{"issueCount":25,"nodes":nodes},"reviews":{"issueCount":0,"nodes":[]}}})
    }
    #[test]
    fn a_realistic_response_preserves_fields_and_links() {
        let s = parse_summary(&response(vec![node()]).to_string(), 12).unwrap();
        assert_eq!(s.login, "alice");
        assert_eq!(s.mine_total, 25);
        assert_eq!(s.fetched_at_ms, 12);
        let p = &s.mine[0];
        assert_eq!(p.repo, "o/r");
        assert_eq!(p.number, 42);
        assert_eq!(p.title, "Fix it");
        assert!(p.draft);
        assert_eq!(p.author.as_deref(), Some("alice"));
        assert_eq!(p.review, Review::Approved);
        assert_eq!(s.failing(), 1);
        assert!(s.has_url(&p.url));
        assert!(!s.has_url("https://github.com/other"));
    }
    #[test]
    fn atlantis_statuses_make_a_plan_and_merged_pull_requests_are_read() {
        let mut n = node();
        n["commits"]["nodes"][0]["commit"]["status"] = json!({"contexts": [
            {"context": "atlantis/plan", "state": "SUCCESS", "description": "1/1 projects planned successfully.", "createdAt": "2026-11-25T10:00:00Z"},
            {"context": "atlantis/plan: a", "state": "SUCCESS", "description": "Plan: 0 to add, 0 to change, 2 to destroy.", "createdAt": "2026-11-25T10:00:00Z"},
        ]});
        let mut v = response(vec![n, node()]);
        v["data"]["merged"] = json!({"nodes": [node()]});
        let s = parse_summary(&v.to_string(), 0).unwrap();
        let plan = s.mine[0].plan.as_ref().unwrap();
        assert_eq!(
            (plan.stage, plan.destroy),
            (crate::atlantis::Stage::Planned, 2)
        );
        assert!(s.mine[1].plan.is_none());
        assert_eq!(s.merged.len(), 1);
        assert!(s.has_url(&s.merged[0].url));
        let mut with_comment = s.clone();
        with_comment.mine[0].plan.as_mut().unwrap().comment_url =
            Some("https://github.com/o/r/pull/42#c1".into());
        assert!(with_comment.has_url("https://github.com/o/r/pull/42#c1"));
        assert!(!s.has_url("https://github.com/o/r/pull/42#c1"));
    }
    #[test]
    fn an_empty_response_has_no_pulls() {
        let mut v = response(vec![]);
        v["data"]["mine"]["issueCount"] = json!(0);
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(s.mine_total, 0);
        assert_eq!(s.review_requests_total, 0);
        assert!(s.review_requests.is_empty());
        assert!(s.mine.is_empty());
        assert_eq!(s.failing(), 0);
    }
    #[test]
    fn malformed_nodes_and_foreign_urls_are_skipped() {
        let mut nodes = vec![json!({}), json!(null)];
        for url in [
            "http://github.com/o/r",
            "https://github.com.evil.com/o/r",
            "https://github.com/o/ r",
        ] {
            let mut n = node();
            n["url"] = json!(url);
            nodes.push(n);
        }
        nodes.push(node());
        assert_eq!(
            parse_summary(&response(nodes).to_string(), 0)
                .unwrap()
                .mine
                .len(),
            1
        );
    }
    #[test]
    fn a_review_request_keeps_githubs_own_id_only_when_it_has_its_shape() {
        let long = "a".repeat(101);
        let ids = [
            "PR_kwDOA1b2c35Rja3q",
            "MDExOlB1bGxSZXF1ZXN0MjE5MzU0NTk=",
            "PR_x y",
            "",
            long.as_str(),
        ];
        let nodes: Vec<Value> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let mut n = node();
                n["number"] = json!(i + 1);
                n["url"] = json!(format!("https://github.com/o/r/pull/{}", i + 1));
                n["id"] = json!(id);
                n
            })
            .collect();
        let mut v = response(vec![]);
        v["data"]["reviews"] = json!({"issueCount": nodes.len(), "nodes": nodes});
        let s = parse_summary(&v.to_string(), 0).unwrap();
        let read: Vec<&str> = s
            .review_requests
            .iter()
            .map(|p| p.node_id.as_str())
            .collect();
        assert_eq!(
            read,
            [
                "PR_kwDOA1b2c35Rja3q",
                "MDExOlB1bGxSZXF1ZXN0MjE5MzU0NTk=",
                "",
                "",
                ""
            ]
        );
    }
    #[test]
    fn a_review_request_waits_since_the_viewer_was_last_asked() {
        let event = |at: &str, who: Value| json!({"createdAt": at, "requestedReviewer": who, "actor": {"login": "carol"}});
        let mut n = node();
        n["timelineItems"] = json!({"nodes": [
            event("2026-11-26T10:00:00Z", json!({"login": "alice"})),
            event("2026-11-26T11:00:00Z", json!({"login": "alice"})),
            event("2026-11-26T12:00:00Z", json!({"login": "bob"})),
        ]});
        let mut v = response(vec![]);
        v["data"]["reviews"] = json!({"issueCount": 1, "nodes": [n.clone()]});
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(
            s.review_requests[0].requested_at.as_deref(),
            Some("2026-11-26T11:00:00Z")
        );
        assert_eq!(s.review_requests[0].requested_by.as_deref(), Some("carol"));
        // Asked through a team: its latest request, never another user's;
        // none, or too long: unknown.
        n["timelineItems"]["nodes"] = json!([
            event("2026-11-26T09:00:00Z", json!({})),
            event("2026-11-26T12:00:00Z", json!({"login": "bob"})),
        ]);
        v["data"]["reviews"]["nodes"] = json!([n.clone()]);
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(
            s.review_requests[0].requested_at.as_deref(),
            Some("2026-11-26T09:00:00Z")
        );
        n["timelineItems"]["nodes"] = json!([
            event(&"9".repeat(26), json!({"login": "alice"})),
            event("abc", json!({"login": "alice"})),
        ]);
        v["data"]["reviews"]["nodes"] = json!([n]);
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(s.review_requests[0].requested_at, None);
        assert_eq!(s.review_requests[0].requested_by, None);
        assert_eq!(s.mine.len(), 0);
        assert_eq!(
            parse_summary(&response(vec![node()]).to_string(), 0)
                .unwrap()
                .mine[0]
                .requested_at,
            None
        );
    }
    #[test]
    fn titles_are_cleaned_and_cut_on_character_boundaries() {
        let mut n = node();
        n["title"] = json!(format!("\n{}\t", "é".repeat(201)));
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        assert_eq!(s.mine[0].title, format!("{}…", "é".repeat(200)));
    }
    #[test]
    fn a_missing_viewer_is_rejected() {
        assert!(parse_summary("{}", 0).is_none());
        let mut v = response(vec![]);
        v["data"]["viewer"] = json!(null);
        assert!(parse_summary(&v.to_string(), 0).is_none());
    }
    #[test]
    fn the_query_and_parser_share_the_list_limit() {
        assert_eq!(MAX_PULLS, 20);
        assert_eq!(QUERY.matches("first: 20").count(), 2);
        assert_eq!(
            parse_summary(&response(vec![node(); 21]).to_string(), 0)
                .unwrap()
                .mine
                .len(),
            20
        );
    }
    #[test]
    fn counts_saturate_and_partial_graphql_errors_preserve_complete_data() {
        let mut v = response(vec![]);
        v["errors"] = json!([{"message":"partial"}]);
        v["data"]["mine"]["issueCount"] = json!(u64::MAX);
        v["data"]["reviews"] = json!({"nodes":[node()]});
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(s.mine_total, u32::MAX);
        assert_eq!(s.review_requests_total, 0);
        assert_eq!(s.review_requests.len(), 1);
        assert!(s.has_url(&s.review_requests[0].url));
        for count in [json!(-1), json!(1.5), json!("1"), json!(null)] {
            v["data"]["mine"]["issueCount"] = count;
            assert_eq!(parse_summary(&v.to_string(), 0).unwrap().mine_total, 0);
        }
    }
    #[test]
    fn required_shapes_and_field_limits_are_enforced() {
        assert!(parse_summary("not json", 0).is_none());
        for field in ["mine", "reviews"] {
            for bad in [json!(null), json!([]), json!("wrong")] {
                let mut v = response(vec![]);
                v["data"][field] = bad;
                assert!(parse_summary(&v.to_string(), 0).is_none());
            }
        }
        for login in ["".to_owned(), "x".repeat(65)] {
            let mut v = response(vec![]);
            v["data"]["viewer"]["login"] = json!(login);
            assert!(parse_summary(&v.to_string(), 0).is_none());
        }
        for (pointer, value) in [
            ("/number", json!(0)),
            ("/number", json!(-1)),
            ("/number", json!(1.5)),
            ("/title", json!(false)),
            ("/repository/nameWithOwner", json!("")),
            ("/repository/nameWithOwner", json!("é".repeat(141))),
            (
                "/url",
                json!(format!("https://github.com/{}", "a".repeat(500))),
            ),
        ] {
            let mut n = node();
            *n.pointer_mut(pointer).unwrap() = value;
            assert!(parse_summary(&response(vec![n]).to_string(), 0)
                .unwrap()
                .mine
                .is_empty());
        }
        let mut n = node();
        n["author"]["login"] = json!("é".repeat(65));
        n["title"] = json!("  a\tb\nc  ");
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        assert_eq!(s.mine[0].author, None);
        assert_eq!(s.mine[0].title, "a b c");
    }
    #[test]
    fn size_checks_by_name_and_approvers_are_read_capped_and_failing_first() {
        let mut n = node();
        n["additions"] = json!(120);
        n["deletions"] = json!(30);
        n["changedFiles"] = json!(4);
        let mut contexts = vec![
            json!({"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"}),
            json!({"__typename": "CheckRun", "name": "build\u{7}", "status": "COMPLETED", "conclusion": "FAILURE"}),
            json!({"__typename": "CheckRun", "name": "tests", "status": "IN_PROGRESS", "conclusion": null}),
            json!({"__typename": "StatusContext", "context": "atlantis/plan", "state": "ERROR"}),
            // The same name twice (two workflows' jobs): once, in its most urgent state.
            json!({"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "TIMED_OUT"}),
            // Nothing to tell: left out.
            json!({"__typename": "CheckRun", "name": "stale", "status": "COMPLETED", "conclusion": "STALE"}),
            json!({"__typename": "CheckRun", "name": "", "status": "COMPLETED", "conclusion": "FAILURE"}),
            json!({"__typename": "StatusContext", "context": "ci/other", "state": "WEIRD"}),
        ];
        contexts.extend((0..10).map(|i| json!({"__typename": "CheckRun", "name": format!("job {i}"), "status": "COMPLETED", "conclusion": "SUCCESS"})));
        n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"] =
            json!({"nodes": contexts});
        n["latestOpinionatedReviews"] = json!({"nodes": [
            {"state": "APPROVED", "submittedAt": "2026-12-05T10:00:00Z", "author": {"login": "ana"}},
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T12:00:00Z", "author": {"login": "davi"}},
            {"state": "APPROVED", "submittedAt": "2026-12-05T11:00:00Z", "author": {"login": "bruno"}},
            {"state": "APPROVED", "submittedAt": "2026-12-05T09:00:00Z", "author": {"login": ""}},
            {"state": "APPROVED", "submittedAt": "2026-12-05T08:00:00Z", "author": {"login": "carla"}},
            {"state": "APPROVED", "submittedAt": "2026-12-05T07:00:00Z", "author": {"login": "edu"}},
        ]});
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        let p = &s.mine[0];
        assert_eq!((p.additions, p.deletions, p.files), (120, 30, 4));
        let runs: Vec<(&str, &Checks)> = p
            .check_runs
            .iter()
            .map(|r| (r.name.as_str(), &r.state))
            .collect();
        assert_eq!(runs.len(), MAX_CHECK_RUNS);
        assert_eq!(
            runs[..4],
            [
                // In GitHub's order, where each name came first.
                ("lint", &Checks::Failing),
                ("build", &Checks::Failing),
                ("atlantis/plan", &Checks::Failing),
                ("tests", &Checks::Pending),
            ]
        );
        assert!(runs[4..]
            .iter()
            .all(|(_, state)| **state == Checks::Passing));
        // The newest first: the time is the first one's.
        assert_eq!(p.approved_by, ["bruno", "ana", "carla"]);
        assert_eq!(p.approved_at.as_deref(), Some("2026-12-05T11:00:00Z"));

        // Without them (a review request, an older answer): zero and empty, left out of the JSON.
        let plain = parse_summary(&response(vec![node()]).to_string(), 0).unwrap();
        let p = &plain.mine[0];
        assert_eq!((p.additions, p.deletions, p.files), (0, 0, 0));
        assert!(p.check_runs.is_empty() && p.approved_by.is_empty() && p.approved_at.is_none());
        let json = serde_json::to_value(p).unwrap();
        assert!(json.get("check_runs").is_none() && json.get("approved_by").is_none());
        assert_eq!(json["additions"], 0);
        // Long names are cut when shown, not when told apart.
        let long = "x".repeat(200);
        let mut n = node();
        n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"] = json!({"nodes": [
            {"__typename": "StatusContext", "context": format!("{long}a"), "state": "FAILURE"},
            {"__typename": "StatusContext", "context": format!("{long}b"), "state": "SUCCESS"},
        ]});
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        let runs = &s.mine[0].check_runs;
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].name.chars().count(), MAX_CHECK_NAME_CHARS + 1);
        // Failed, without its failing check among those read: none, rather than all green.
        let mut n = node();
        n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"] = json!({"nodes": [
            {"__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS"},
        ]});
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        assert!(s.mine[0].check_runs.is_empty());
    }
    #[test]
    fn checks_and_review_decisions_map_all_known_states() {
        for (raw, expected) in [
            ("SUCCESS", Checks::Passing),
            ("FAILURE", Checks::Failing),
            ("ERROR", Checks::Failing),
            ("PENDING", Checks::Pending),
            ("EXPECTED", Checks::Pending),
            ("UNKNOWN", Checks::None),
        ] {
            let mut n = node();
            *n.pointer_mut("/commits/nodes/0/commit/statusCheckRollup/state")
                .unwrap() = json!(raw);
            assert_eq!(
                parse_summary(&response(vec![n]).to_string(), 0)
                    .unwrap()
                    .mine[0]
                    .checks,
                expected
            );
        }
        for (raw, expected) in [
            ("APPROVED", Review::Approved),
            ("CHANGES_REQUESTED", Review::ChangesRequested),
            ("REVIEW_REQUIRED", Review::Required),
            ("UNKNOWN", Review::None),
        ] {
            let mut n = node();
            n["reviewDecision"] = json!(raw);
            n["commits"] = json!(null);
            n["author"] = json!(null);
            let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
            assert_eq!(s.mine[0].review, expected);
            assert_eq!(s.mine[0].checks, Checks::None);
            assert_eq!(s.mine[0].author, None);
        }
    }
    #[test]
    fn each_reviewer_asking_for_changes_is_read_from_their_latest_opinion_never_a_bot() {
        let mut n = node();
        n["latestOpinionatedReviews"] = json!({"nodes": [
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T10:00:00Z", "fullDatabaseId": "6177299554", "author": {"__typename": "User", "login": "davi"}},
            {"state": "APPROVED", "submittedAt": "2026-12-05T12:00:00Z", "fullDatabaseId": "12", "author": {"__typename": "User", "login": "ana"}},
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T11:00:00Z", "fullDatabaseId": 13, "author": {"__typename": "User", "login": "bruno"}},
            // A bot asking on every push is no person waiting.
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T12:30:00Z", "fullDatabaseId": "15", "author": {"__typename": "Bot", "login": "lint-bot"}},
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T09:00:00Z", "fullDatabaseId": "x1", "author": {"__typename": "User", "login": "edu"}},
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T08:00:00Z", "fullDatabaseId": "16", "author": {"__typename": "User", "login": "fabi"}},
        ]});
        let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
        let p = &s.mine[0];
        let change = |by: &str, at: &str, review: Option<u64>| Change {
            by: by.into(),
            at: Some(at.into()),
            review,
        };
        assert_eq!(
            p.changes,
            [
                change("bruno", "2026-12-05T11:00:00Z", Some(13)),
                change("davi", "2026-12-05T10:00:00Z", Some(6_177_299_554)),
                // An id that is no number: the request stands, without its words.
                change("edu", "2026-12-05T09:00:00Z", None),
                // More than the approvers named: every request is told.
                change("fabi", "2026-12-05T08:00:00Z", Some(16)),
            ]
        );
        assert_eq!(p.approved_by, ["ana"]);
        // Nobody asking: nothing, and nothing of it in the JSON.
        let plain = parse_summary(&response(vec![node()]).to_string(), 0).unwrap();
        assert!(plain.mine[0].changes.is_empty());
        assert!(serde_json::to_value(&plain.mine[0])
            .unwrap()
            .get("changes")
            .is_none());
    }

    #[test]
    fn only_merged_pull_requests_the_user_approved_are_kept_with_who_merged_them() {
        let merged = |number: u64, opinions: Value, merged_at: Value| {
            let mut n = node();
            n["number"] = json!(number);
            n["url"] = json!(format!("https://github.com/o/r/pull/{number}"));
            n["mergedAt"] = merged_at;
            n["mergedBy"] = json!({"login": "ana"});
            n["baseRefName"] = json!("main");
            n["latestOpinionatedReviews"] = json!({ "nodes": opinions });
            n
        };
        let by = |login: &str, state: &str| json!({"state": state, "author": {"login": login}});
        let mut v = response(vec![]);
        v["data"]["approved"] = json!({"nodes": [
            // A reply after approving leaves the approval standing.
            merged(1, json!([by("bob", "CHANGES_REQUESTED"), by("Alice", "APPROVED")]), json!("2026-12-05T10:00:00Z")),
            merged(2, json!([by("alice", "CHANGES_REQUESTED")]), json!("2026-12-05T10:00:00Z")),
            merged(3, json!([by("bob", "APPROVED")]), json!("2026-12-05T10:00:00Z")),
            merged(4, json!([by("alice", "APPROVED")]), Value::Null),
        ]});
        let s = parse_summary(&v.to_string(), 0).unwrap();
        assert_eq!(s.approved_merged.len(), 1);
        let p = &s.approved_merged[0];
        assert_eq!(p.number, 1);
        assert_eq!(p.merged_at.as_deref(), Some("2026-12-05T10:00:00Z"));
        // The screen says the hour.
        let sent = serde_json::to_value(p).unwrap();
        assert_eq!(sent["merged_at"], "2026-12-05T10:00:00Z");
        assert_eq!(p.merged_by.as_deref(), Some("ana"));
        assert_eq!(p.base.as_deref(), Some("main"));
        assert!(s.has_url(&p.url));
        // An older answer without the search still counts.
        assert!(parse_summary(&response(vec![]).to_string(), 0)
            .unwrap()
            .approved_merged
            .is_empty());
    }

    #[test]
    fn a_failing_action_beside_an_atlantis_plan_is_read_from_the_rollup() {
        let mut n = node();
        n["commits"]["nodes"][0]["commit"]["status"] = json!({"contexts": [
            {"context": "atlantis/plan", "state": "SUCCESS", "description": "1/1 projects planned successfully.", "createdAt": "2026-11-25T10:00:00Z"},
        ]});
        let failing = |conclusion: &str| {
            let mut n = n.clone();
            n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["contexts"] = json!({"nodes": [
                {"__typename": "CheckRun", "name": "tests", "status": "COMPLETED", "conclusion": conclusion},
                {"__typename": "StatusContext", "context": "atlantis/plan", "state": "SUCCESS"},
            ]});
            let s = parse_summary(&response(vec![n]).to_string(), 0).unwrap();
            s.mine[0].plan.as_ref().unwrap().checks_failed
        };
        assert!(failing("FAILURE") && failing("TIMED_OUT") && failing("STARTUP_FAILURE"));
        assert!(!failing("SUCCESS") && !failing("CANCELLED"));
    }

    #[test]
    fn the_query_asks_no_check_suites_to_stay_at_one_point() {
        // GitHub charges one request per connection on each node, a point
        // per 100: check suites on 40 pull requests made it 2 (measured 05/12).
        assert!(!QUERY.contains("checkSuites"));
        // Opinions, which a later comment does not hide; the approved ones
        // only, ten of them, as the search cannot ask "approved by me".
        assert!(!QUERY.contains("latestReviews(") && !QUERY.contains("viewerLatestReview"));
        assert!(QUERY.contains("reviewed-by:@me review:approved") && QUERY.contains("first: 10"));
    }
}
