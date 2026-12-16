//! The robots at work on a pull request (#308): each GitHub App whose checks
//! run on it, or that only commented, as one stop of its belt; and, once its
//! stop is opened, the comments it left. Atlantis has its own engine
//! (`atlantis`): its statuses and its comments are left out here.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::github::{check_state, urgency, CheckRun, Checks, PullRequest, MAX_CHECK_NAME_CHARS};
use crate::session::truncate;

/// GitHub Actions, and the plain statuses no app stands behind.
pub const ACTIONS: &str = "github-actions";
/// Robots on one belt, the busiest first; a robot's checks shown by name.
const MAX_ROBOTS: usize = 8;
const MAX_RUNS: usize = 8;
const MAX_NAME_CHARS: usize = 40;

/// The most urgent first: the belt's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RobotState {
    Running,
    Failed,
    /// A comment of its stands open.
    Open,
    Done,
    /// No check of its own: it only commented.
    Said,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Robot {
    /// The app's slug, which is its login too.
    pub id: String,
    pub name: String,
    pub state: RobotState,
    /// Its checks that ended, of how many.
    pub done: u32,
    pub total: u32,
    /// When the first one still running started (ISO 8601).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// By name, the failing first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<CheckRun>,
    /// Its comments on the code: open, and resolved; when it last wrote.
    pub open: u32,
    pub resolved: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said_at: Option<String>,
    /// Where its image is, for `photos`.
    #[serde(skip)]
    pub logo: Option<String>,
}

impl Robot {
    fn new(id: &str, name: &str, logo: Option<&str>) -> Self {
        Self {
            id: id.into(),
            name: truncate(name, MAX_NAME_CHARS),
            state: RobotState::Done,
            done: 0,
            total: 0,
            since: None,
            runs: Vec::new(),
            open: 0,
            resolved: 0,
            said_at: None,
            logo: logo.map(str::to_owned),
        }
    }

    fn settle(&mut self) {
        let any = |state| self.runs.iter().any(|run| run.state == state);
        self.state = if any(Checks::Failing) {
            RobotState::Failed
        } else if self.done < self.total {
            RobotState::Running
        } else if self.open > 0 {
            RobotState::Open
        } else if self.total == 0 {
            RobotState::Said
        } else {
            RobotState::Done
        };
    }
}

/// A slug GitHub gives an app: what a login may be.
fn is_slug(slug: &str) -> bool {
    crate::github::is_valid_login(slug)
}

fn when(v: &Value) -> Option<&str> {
    v.as_str().filter(|t| (20..=25).contains(&t.len()))
}

/// The apps whose checks run on a pull request's last commit, each once.
pub fn robots(n: &Value) -> Vec<Robot> {
    let contexts = n
        .pointer("/commits/nodes/0/commit/statusCheckRollup/contexts/nodes")
        .and_then(Value::as_array);
    // By the check's whole name, in its most urgent state, as `check_runs`.
    type Run<'a> = (String, Checks, Option<&'a str>);
    let mut robots: Vec<(Robot, Vec<Run>)> = Vec::new();
    for node in contexts.into_iter().flatten() {
        let Some((name, state)) = check_state(node) else {
            continue;
        };
        let app = &node["checkSuite"]["app"];
        let (id, title, logo) = match app["slug"].as_str().filter(|slug| is_slug(slug)) {
            Some(slug) => (
                slug,
                app["name"].as_str().unwrap_or(slug),
                app["logoUrl"].as_str(),
            ),
            None if name.starts_with("atlantis/") => continue,
            None => (ACTIONS, "GitHub Actions", None),
        };
        let at = robots.iter().position(|(robot, _)| robot.id == id);
        let at = at.unwrap_or_else(|| {
            robots.push((Robot::new(id, title, logo), Vec::new()));
            robots.len() - 1
        });
        let (robot, runs) = &mut robots[at];
        robot.logo = robot.logo.take().or_else(|| logo.map(str::to_owned));
        let started = when(&node["startedAt"]);
        match runs.iter_mut().find(|(whole, ..)| *whole == name) {
            Some((_, kept, since)) if urgency(&state) < urgency(kept) => {
                (*kept, *since) = (state, started)
            }
            Some(_) => {}
            None => runs.push((name, state, started)),
        }
    }
    robots
        .into_iter()
        .map(|(mut robot, mut runs)| {
            runs.sort_by_key(|(_, state, _)| urgency(state));
            let running = |state: &Checks| *state == Checks::Pending;
            robot.total = runs.len() as u32;
            robot.done = runs.iter().filter(|(_, state, _)| !running(state)).count() as u32;
            let starts = runs.iter().filter(|(_, state, _)| running(state));
            robot.since = starts.filter_map(|(.., at)| *at).min().map(str::to_owned);
            robot.runs = runs
                .into_iter()
                .take(MAX_RUNS)
                .map(|(name, state, _)| CheckRun {
                    name: truncate(&name, MAX_CHECK_NAME_CHARS),
                    state,
                })
                .collect();
            robot.settle();
            robot
        })
        .collect()
}

/// What one robot wrote on a pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub id: String,
    pub logo: Option<String>,
    pub open: u32,
    pub resolved: u32,
    pub at: Option<String>,
}

/// The belt, the busiest first: the apps at work, with what each wrote, and
/// the ones that only wrote. `atlantis`: the account that writes its plans,
/// whatever its name.
pub fn belt(mut robots: Vec<Robot>, said: &[Said], atlantis: Option<&str>) -> Vec<Robot> {
    let plain = |login: &str| login.trim_end_matches("[bot]").to_ascii_lowercase();
    let atlantis = atlantis.map(plain);
    for words in said {
        let its_own = atlantis.as_deref() == Some(plain(&words.id).as_str());
        if its_own || crate::atlantis::named_for_atlantis(&words.id) {
            continue;
        }
        let at = robots
            .iter()
            .position(|robot| robot.id.eq_ignore_ascii_case(&words.id))
            .unwrap_or_else(|| {
                robots.push(Robot::new(&words.id, &title_of(&words.id), None));
                robots.len() - 1
            });
        let robot = &mut robots[at];
        robot.open = words.open;
        robot.resolved = words.resolved;
        robot.said_at.clone_from(&words.at);
        robot.logo = robot.logo.take().or_else(|| words.logo.clone());
    }
    for robot in &mut robots {
        robot.settle();
    }
    robots.sort_by_key(|robot| robot.state);
    robots.truncate(MAX_ROBOTS);
    robots
}

/// "release-bot" → "Release bot": a robot GitHub names only by its login.
pub fn title_of(slug: &str) -> String {
    let words = slug.trim_end_matches("[bot]").replace(['-', '_'], " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Pull requests whose comments are counted per check: more would cost a
/// second point of GitHub's limit.
pub const MAX_SAID_FETCH: usize = 4;
const SAID_COMMENTS: usize = 30;
const SAID_THREADS: usize = 30;
/// Every open one of ten accounts: dropped while in sight, each would be read
/// again at every check.
const MAX_SAID: usize = 400;
/// Resolving a comment does not move the pull request's `updatedAt`: one
/// with comments open is read again this often; a failed read, too.
const SAID_AGAIN_MS: u64 = 2 * 60 * 1000;

/// One GraphQL request for who wrote on `count` pull requests (`u0`…) and
/// whether it stands; not the words, which are read on your click.
pub fn said_query(count: usize) -> String {
    const BY: &str = "author { __typename login avatarUrl }";
    let vars: Vec<String> = (0..count).map(|i| format!("$u{i}: URI!")).collect();
    let fields: String = (0..count)
        .map(|i| {
            format!(
                " p{i}: resource(url: $u{i}) {{ ... on PullRequest {{ comments(last: {SAID_COMMENTS}) {{ nodes {{ createdAt {BY} }} }} reviewThreads(last: {SAID_THREADS}) {{ nodes {{ isResolved comments(first: 1) {{ nodes {{ createdAt {BY} }} }} }} }} }} }}"
            )
        })
        .collect();
    format!("query({}) {{{fields} }}", vars.join(", "))
}

/// Each pull request's robots that wrote, in the order asked; `None` when the
/// whole answer is not one, or for a pull request it could not read.
pub fn parse_said(json: &str, count: usize) -> Option<Vec<Option<Vec<Said>>>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let data = v.get("data")?;
    let one = |pull: &Value| {
        let comments = pull["comments"]["nodes"].as_array()?;
        let threads = pull["reviewThreads"]["nodes"].as_array()?;
        let mut said: Vec<Said> = Vec::new();
        let mut add = |comment: &Value, resolved: Option<bool>| {
            let Some(login) = robot_login(comment) else {
                return;
            };
            let at = said.iter().position(|s| s.id == login);
            let at = at.unwrap_or_else(|| {
                said.push(Said {
                    id: login.into(),
                    logo: comment["author"]["avatarUrl"].as_str().map(str::to_owned),
                    open: 0,
                    resolved: 0,
                    at: None,
                });
                said.len() - 1
            });
            let words = &mut said[at];
            match resolved {
                Some(true) => words.resolved += 1,
                Some(false) => words.open += 1,
                None => {}
            }
            // ISO 8601 compares as text.
            let at = when(&comment["createdAt"]).map(str::to_owned);
            words.at = words.at.take().max(at);
        };
        for comment in comments {
            add(comment, None);
        }
        for thread in threads {
            let resolved = thread["isResolved"].as_bool().unwrap_or(false);
            add(&thread["comments"]["nodes"][0], Some(resolved));
        }
        Some(said)
    };
    Some(
        (0..count)
            .map(|i| one(data.get(format!("p{i}"))?))
            .collect(),
    )
}

/// Who wrote it, when a robot did.
fn robot_login(comment: &Value) -> Option<&str> {
    let author = &comment["author"];
    author["login"]
        .as_str()
        .filter(|login| author["__typename"] == "Bot" && is_slug(login))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SaidRead {
    /// The pull request's `updatedAt` when it was last read; empty: never.
    updated_at: String,
    tried_ms: u64,
    failed: bool,
    said: Vec<Said>,
}

/// What the robots wrote on each pull request, per account.
#[derive(Debug, Default)]
pub struct SaidCache {
    reads: BTreeMap<String, SaidRead>,
}

impl SaidCache {
    pub const fn new() -> Self {
        Self {
            reads: BTreeMap::new(),
        }
    }

    fn key(login: &str, url: &str) -> String {
        format!("{}\n{url}", login.to_ascii_lowercase())
    }

    /// Up to [`MAX_SAID_FETCH`] pull requests (address, `updatedAt`) to read:
    /// changed since, or with comments open a while ago; the least recently
    /// tried first.
    pub fn due<'a>(
        &self,
        login: &str,
        pulls: impl IntoIterator<Item = &'a PullRequest>,
        now_ms: u64,
    ) -> Vec<(String, String)> {
        let mut due: Vec<(u64, &PullRequest)> = pulls
            .into_iter()
            .filter_map(|pull| {
                let Some(read) = self.reads.get(&Self::key(login, &pull.url)) else {
                    return Some((0, pull));
                };
                let rested = now_ms.saturating_sub(read.tried_ms) >= SAID_AGAIN_MS;
                let open = read.said.iter().any(|said| said.open > 0);
                let due = if read.failed || read.updated_at == pull.updated_at {
                    rested && (read.failed || open)
                } else {
                    true
                };
                due.then_some((read.tried_ms, pull))
            })
            .collect();
        due.sort_by_key(|(tried, _)| *tried);
        due.into_iter()
            .take(MAX_SAID_FETCH)
            .map(|(_, pull)| (pull.url.clone(), pull.updated_at.clone()))
            .collect()
    }

    /// One pull request read at `updated_at`; `None`, the read failed: what
    /// was known stands.
    pub fn record(
        &mut self,
        login: &str,
        url: &str,
        updated_at: &str,
        said: Option<Vec<Said>>,
        now_ms: u64,
    ) {
        let read = self
            .reads
            .entry(Self::key(login, url))
            .or_insert_with(|| SaidRead {
                updated_at: String::new(),
                tried_ms: 0,
                failed: false,
                said: Vec::new(),
            });
        read.tried_ms = now_ms;
        read.failed = said.is_none();
        if let Some(said) = said {
            read.updated_at = updated_at.into();
            read.said = said;
        }
        while self.reads.len() > MAX_SAID {
            let oldest = self.reads.iter().min_by_key(|(_, read)| read.tried_ms);
            let Some(oldest) = oldest.map(|(key, _)| key.clone()) else {
                break;
            };
            self.reads.remove(&oldest);
        }
    }

    pub fn said(&self, login: &str, url: &str) -> &[Said] {
        self.reads
            .get(&Self::key(login, url))
            .map_or(&[], |read| &read.said)
    }
}

/// The comments shown of one robot, and the bounds of each.
const MAX_COMMENTS: usize = SAID_COMMENTS + SAID_THREADS;
const MAX_TITLE_CHARS: usize = 160;
const MAX_TEXT_CHARS: usize = 1200;
const MAX_PATH_CHARS: usize = 200;
const CODE_LINES: usize = 4;
const MAX_CODE_CHARS: usize = 160;

/// The words of one pull request's comments (`u`), asked on your click.
/// shortcut: a pull request full of huge comments may pass the 2 MiB read:
/// its stop then says so, with GitHub a click away; page it if that shows.
pub const COMMENTS_QUERY: &str = "query($u: URI!) { resource(url: $u) { ... on PullRequest { comments(last: 30) { nodes { body url createdAt author { __typename login } } } reviewThreads(last: 30) { nodes { isResolved path line comments(first: 1) { nodes { body url createdAt diffHunk author { __typename login } } } } } } } }";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    High,
    Medium,
    Low,
}

/// One comment, as plain text: nothing in it is ever drawn as a page or
/// followed as a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RobotComment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// The code up to the line it is about, which is the last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    pub resolved: bool,
}

/// What `robot` wrote on the pull request at `pull_url`, what stands first,
/// the newest first.
pub fn parse_comments(json: &str, robot: &str, pull_url: &str) -> Option<Vec<RobotComment>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let pull = v.pointer("/data/resource")?;
    let comments = pull["comments"]["nodes"].as_array()?;
    let threads = pull["reviewThreads"]["nodes"].as_array()?;
    let read = |comment: &Value| {
        robot_login(comment).filter(|login| login.eq_ignore_ascii_case(robot))?;
        let (title, severity, text) = read_body(comment["body"].as_str()?);
        let url = comment["url"]
            .as_str()
            .filter(|url| is_comment_of(url, pull_url));
        Some(RobotComment {
            title,
            severity,
            text,
            file: None,
            line: None,
            code: Vec::new(),
            url: url.unwrap_or(pull_url).into(),
            at: when(&comment["createdAt"]).map(str::to_owned),
            resolved: false,
        })
    };
    let mut out: Vec<RobotComment> = threads
        .iter()
        .filter_map(|thread| {
            let first = &thread["comments"]["nodes"][0];
            let path = thread["path"]
                .as_str()
                .map(|path| one_line(path, MAX_PATH_CHARS));
            Some(RobotComment {
                file: path.filter(|path| !path.is_empty()),
                line: thread["line"].as_u64(),
                code: code(first["diffHunk"].as_str().unwrap_or_default()),
                resolved: thread["isResolved"].as_bool().unwrap_or(false),
                ..read(first)?
            })
        })
        .chain(comments.iter().filter_map(read))
        .filter(|comment| comment.title.is_some() || !comment.text.is_empty())
        .collect();
    out.sort_by(|a, b| a.resolved.cmp(&b.resolved).then(b.at.cmp(&a.at)));
    out.truncate(MAX_COMMENTS);
    Some(out)
}

/// Whether `url` is a comment on the pull request at `pull`.
pub fn is_comment_of(url: &str, pull: &str) -> bool {
    url.strip_prefix(pull).is_some_and(|rest| {
        ["#discussion_r", "#issuecomment-", "#pullrequestreview-"]
            .iter()
            .filter_map(|tag| rest.strip_prefix(tag))
            .any(|id| (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn one_line(text: &str, max: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    truncate(clean.trim(), max)
}

/// The last lines of a diff's piece, without their "+", "−" and "@@".
fn code(hunk: &str) -> Vec<String> {
    let lines: Vec<&str> = hunk
        .lines()
        .filter(|line| !line.starts_with("@@"))
        .collect();
    lines[lines.len().saturating_sub(CODE_LINES)..]
        .iter()
        .map(|line| {
            let text: String = line.chars().skip(1).filter(|c| !c.is_control()).collect();
            truncate(text.trim_end(), MAX_CODE_CHARS)
        })
        .collect()
}

/// A comment's title, its severity when it says one, and its words: the
/// Markdown and the HTML robots write, read as text.
fn read_body(body: &str) -> (Option<String>, Option<Severity>, String) {
    let text = without_html(body);
    let (mut title, mut severity, mut lines) = (None, None, Vec::<String>::new());
    let mut fenced = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            lines.push(line.to_owned());
            continue;
        }
        let heading = line.trim_start();
        let plain = without_marks(heading.trim_start_matches('#').trim_start());
        if severity.is_none() && lines.iter().all(String::is_empty) {
            if let Some(said) = severity_of(&plain) {
                severity = Some(said);
                continue;
            }
        }
        if heading.starts_with('#') && title.is_none() && lines.iter().all(String::is_empty) {
            title = Some(one_line(&plain, MAX_TITLE_CHARS)).filter(|t| !t.is_empty());
            continue;
        }
        let line = if heading.starts_with('#') {
            plain
        } else {
            without_marks(line)
        };
        if !(line.trim().is_empty() && lines.last().is_none_or(String::is_empty)) {
            lines.push(if line.trim().is_empty() {
                String::new()
            } else {
                line
            });
        }
    }
    let text: String = lines
        .join("\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    (title, severity, truncate(text.trim(), MAX_TEXT_CHARS))
}

/// "Medium Severity", "Severity: high".
fn severity_of(line: &str) -> Option<Severity> {
    let line = line.to_lowercase();
    let word = line
        .strip_suffix("severity")
        .or_else(|| line.strip_prefix("severity:"))?
        .trim();
    match word {
        "critical" | "high" => Some(Severity::High),
        "medium" | "moderate" => Some(Severity::Medium),
        "low" | "minor" => Some(Severity::Low),
        _ => None,
    }
}

/// How long the code at the start of `text` is, its backticks included; just
/// the backticks when nothing closes it.
fn code_len(text: &str) -> usize {
    let ticks = text.len() - text.trim_start_matches('`').len();
    let mut at = ticks;
    while let Some(next) = text[at..].find('`') {
        let from = at + next;
        let run = text[from..].len() - text[from..].trim_start_matches('`').len();
        at = from + run;
        if run == ticks {
            return at;
        }
    }
    ticks
}

/// Without its comments, its folded details (buttons and prompts for
/// machines) and its tags; code stays as written: `Vec<String>`.
fn without_html(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find(['<', '`']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let skipped = if rest.starts_with('`') {
            let len = code_len(rest);
            out.push_str(&rest[..len]);
            len
        } else if rest.starts_with("<!--") {
            rest.find("-->").map_or(rest.len(), |end| end + 3)
        } else if rest.starts_with("<details") {
            rest.find("</details>").map_or(rest.len(), |end| end + 10)
        } else {
            let tag = rest[1..].trim_start_matches('/');
            let end = rest.find('>').filter(|end| !rest[..*end].contains('\n'));
            match end {
                Some(end) if tag.starts_with(|c: char| c.is_ascii_alphabetic()) => end + 1,
                _ => {
                    out.push('<');
                    1
                }
            }
        };
        rest = &rest[skipped..];
    }
    out.push_str(rest);
    out
}

/// Without bold, images and links' addresses: "[docs](https://…)" → "docs";
/// code stays as written: `**kwargs`.
fn without_marks(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(['[', '`']) {
        if rest[at..].starts_with('`') {
            let end = at + code_len(&rest[at..]);
            out.push_str(&rest[..at].replace("**", ""));
            out.push_str(&rest[at..end]);
            rest = &rest[end..];
            continue;
        }
        let image = rest[..at].ends_with('!');
        out.push_str(&rest[..at - usize::from(image)].replace("**", ""));
        let link = rest[at + 1..].find([']', '[']).and_then(|len| {
            let mid = at + 1 + len;
            let end = crate::jira::link_end(rest[mid..].strip_prefix("](")?)?;
            Some((&rest[at + 1..mid], mid + 2 + end + 1))
        });
        match link {
            Some((label, end)) => {
                if !image {
                    out.push_str(label);
                }
                rest = &rest[end..];
            }
            None => {
                if image {
                    out.push('!');
                }
                out.push('[');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(&rest.replace("**", ""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AT: &str = "2026-12-16T10:00:00Z";

    fn run(app: &str, name: &str, status: &str, conclusion: Value) -> Value {
        json!({"__typename": "CheckRun", "name": name, "status": status, "conclusion": conclusion,
            "startedAt": AT, "checkSuite": {"app": {"slug": app, "name": title_of(app), "logoUrl": "https://avatars.githubusercontent.com/in/1?v=4"}}})
    }

    fn pull(contexts: Vec<Value>) -> Value {
        json!({"commits": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": contexts}}}}]}})
    }

    fn said(id: &str, open: u32, resolved: u32) -> Said {
        Said {
            id: id.into(),
            logo: None,
            open,
            resolved,
            at: Some(AT.into()),
        }
    }

    #[test]
    fn each_app_is_one_stop_the_busiest_first() {
        let n = pull(vec![
            run("github-actions", "build", "COMPLETED", json!("SUCCESS")),
            run("github-actions", "lint", "COMPLETED", json!("SKIPPED")),
            // The same check run twice is one, in its most urgent state.
            run("github-actions", "lint", "COMPLETED", json!("SUCCESS")),
            run("sonar", "analysis", "COMPLETED", json!("FAILURE")),
            run("cursor", "Cursor Bugbot", "IN_PROGRESS", Value::Null),
            json!({"__typename": "StatusContext", "context": "ci/old", "state": "SUCCESS"}),
            json!({"__typename": "StatusContext", "context": "atlantis/plan", "state": "PENDING"}),
        ]);
        let belt = belt(robots(&n), &[], None);
        let seen: Vec<_> = belt
            .iter()
            .map(|r| (r.id.as_str(), r.state, r.done, r.total))
            .collect();
        assert_eq!(
            seen,
            [
                ("cursor", RobotState::Running, 0, 1),
                ("sonar", RobotState::Failed, 1, 1),
                (ACTIONS, RobotState::Done, 3, 3),
            ]
        );
        assert_eq!(belt[0].since.as_deref(), Some(AT));
        assert_eq!(belt[2].since, None);
        assert!(belt[0].logo.is_some());
        assert!(robots(&json!({})).is_empty());
    }

    #[test]
    fn a_comment_standing_turns_its_stop_and_one_that_only_wrote_has_its_own() {
        let n = pull(vec![run("cursor", "Bugbot", "COMPLETED", json!("NEUTRAL"))]);
        let words = [
            said("cursor", 1, 2),
            said("infracost", 0, 0),
            said("atlantis-acme", 0, 0),
        ];
        let belt = belt(robots(&n), &words, Some("atlantis-acme[bot]"));
        assert_eq!(belt.len(), 2);
        assert_eq!((belt[0].state, belt[0].resolved), (RobotState::Open, 2));
        assert_eq!(belt[1].name, "Infracost");
        assert_eq!(belt[1].state, RobotState::Said);
    }

    #[test]
    fn who_wrote_is_counted_without_the_words_and_never_a_person() {
        let by = |kind: &str, login: &str| json!({"__typename": kind, "login": login, "avatarUrl": "https://avatars.githubusercontent.com/in/2"});
        let thread = |resolved: bool, kind: &str, login: &str| json!({"isResolved": resolved, "comments": {"nodes": [{"createdAt": AT, "author": by(kind, login)}]}});
        let answer = json!({"data": {
            "p0": {
                "comments": {"nodes": [{"createdAt": "2026-12-16T11:00:00Z", "author": by("Bot", "cursor")}, {"createdAt": AT, "author": by("User", "ana")}, {"author": null}]},
                "reviewThreads": {"nodes": [thread(false, "Bot", "cursor"), thread(true, "Bot", "cursor"), thread(false, "User", "ana")]}
            },
            "p1": null
        }});
        let read = parse_said(&answer.to_string(), 2).unwrap();
        let [cursor] = read[0].as_deref().unwrap() else {
            panic!("{read:?}")
        };
        assert_eq!((cursor.open, cursor.resolved), (1, 1));
        assert_eq!(cursor.at.as_deref(), Some("2026-12-16T11:00:00Z"));
        assert_eq!(read[1], None);
        assert_eq!(parse_said("{}", 1), None);
        assert!(said_query(2).starts_with("query($u0: URI!, $u1: URI!)"));
    }

    #[test]
    fn a_pull_request_is_read_again_when_it_changes_or_while_comments_stand() {
        let mut cache = SaidCache::new();
        let mut pulls: Vec<PullRequest> = (1..=6)
            .map(|n| crate::notices::tests::pull("acme/api", n))
            .collect();
        for pull in &mut pulls {
            pull.updated_at = AT.into();
        }
        let due = cache.due("me", &pulls, 0);
        assert_eq!(due.len(), MAX_SAID_FETCH);
        for (url, at) in due {
            cache.record("ME", &url, &at, Some(Vec::new()), 1);
        }
        // The two left; then nothing, however long.
        let due = cache.due("me", &pulls, 1);
        assert_eq!(due.len(), 2);
        cache.record("me", &due[0].0, AT, Some(vec![said("cursor", 1, 0)]), 1);
        cache.record("me", &due[1].0, AT, None, 1);
        assert!(cache.due("me", &pulls, SAID_AGAIN_MS).is_empty());
        let again = cache.due("me", &pulls, SAID_AGAIN_MS + 1);
        assert_eq!(again.len(), 2);
        assert_eq!(cache.said("me", &due[0].0).len(), 1);
        pulls[0].updated_at = "2026-12-16T10:05:00Z".into();
        assert_eq!(cache.due("me", &pulls, 2).len(), 1);
    }

    const PULL: &str = "https://github.com/acme/api/pull/7";

    #[test]
    fn cursors_comment_is_read_as_words_the_code_and_its_severity() {
        let body = "### First launch can throw\n\n**Medium Severity**\n\n<!-- DESCRIPTION START -->\nThe step is read **before** the file exists, see [the docs](https://evil.example/x).\n\n\n```ts\nif (a < b) return;\n```\n<!-- DESCRIPTION END -->\n\n<details>\n<summary>Fix in Cursor</summary>\nprompt for machines\n</details>\n\n<a href=\"https://evil.example\"><picture><img src=\"x\"></picture></a>";
        let comment = |body: &str, at: &str, id: u32| {
            json!({"nodes": [{"body": body, "url": format!("{PULL}#discussion_r{id}"), "createdAt": at,
            "diffHunk": "@@ -1,2 +1,5 @@ fn\n one\n-two\n+three\n four\n+  five",
            "author": {"__typename": "Bot", "login": "cursor"}}]})
        };
        let answer = json!({"data": {"resource": {
            "comments": {"nodes": [
                {"body": "by a person", "createdAt": AT, "author": {"__typename": "User", "login": "cursor"}},
                {"body": "Plan looks fine", "url": "https://evil.example/", "createdAt": AT, "author": {"__typename": "Bot", "login": "cursor"}}
            ]},
            "reviewThreads": {"nodes": [
                {"isResolved": true, "path": "a.ts", "line": 3, "comments": comment("### Old", "2026-12-16T12:00:00Z", 1)},
                {"isResolved": false, "path": "src/steps.ts", "line": 42, "comments": comment(body, "2026-12-16T11:00:00Z", 2)}
            ]}
        }}});
        let read = parse_comments(&answer.to_string(), "cursor", PULL).unwrap();
        assert_eq!(read.len(), 3);
        let first = &read[0];
        assert_eq!(first.title.as_deref(), Some("First launch can throw"));
        assert_eq!(first.severity, Some(Severity::Medium));
        assert_eq!(
            first.text,
            "The step is read before the file exists, see the docs.\n\nif (a < b) return;"
        );
        assert_eq!(first.code, ["two", "three", "four", "  five"]);
        assert_eq!(
            (first.file.as_deref(), first.line),
            (Some("src/steps.ts"), Some(42))
        );
        assert_eq!(first.url, format!("{PULL}#discussion_r2"));
        // A comment elsewhere is never the link.
        assert_eq!(
            (read[1].text.as_str(), read[1].url.as_str()),
            ("Plan looks fine", PULL)
        );
        assert!(read[2].resolved);
        assert_eq!(parse_comments("{}", "cursor", PULL), None);
    }

    #[test]
    fn only_a_comment_on_that_pull_request_is_its_link() {
        for good in ["#discussion_r12", "#issuecomment-9", "#pullrequestreview-1"] {
            assert!(is_comment_of(&format!("{PULL}{good}"), PULL), "{good}");
        }
        for bad in [
            "",
            "0#discussion_r1",
            "#discussion_r",
            "#discussion_r1?x",
            "/files",
        ] {
            assert!(!is_comment_of(&format!("{PULL}{bad}"), PULL), "{bad}");
        }
    }

    #[test]
    fn odd_markdown_never_breaks_and_stays_bounded() {
        for body in [
            "",
            "<",
            "[",
            "![",
            "[a](",
            "](",
            "<!--",
            "<details>",
            "a < b > c",
            "é[é](é)é",
            "**",
            "###",
        ] {
            let _ = read_body(body);
        }
        assert_eq!(
            read_body("1 < 2 and a[0] ![x](y) **b**").2,
            "1 < 2 and a[0]  b"
        );
        assert_eq!(
            read_body("See [it](https://a.example/w/B_(c)), then (d).").2,
            "See it, then (d)."
        );
        // Code is no HTML and no Markdown.
        assert_eq!(
            read_body("Use `Vec<String>`, not `**kwargs` or ``a`b<c>``.\n```ts\nMap<string, **x>\n```\n<b>ok</b>").2,
            "Use `Vec<String>`, not `**kwargs` or ``a`b<c>``.\nMap<string, **x>\nok"
        );
        assert_eq!(read_body("a ` <b>b</b>").2, "a ` b");
        assert_eq!(
            read_body(&"é".repeat(5000)).2.chars().count(),
            MAX_TEXT_CHARS + 1
        );
        assert_eq!(read_body("text\n## Later\nmore").0, None);
        assert_eq!(severity_of("severity: high"), Some(Severity::High));
        assert_eq!(severity_of("great severity"), None);
    }
}
