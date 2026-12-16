//! Opt-in GitHub polling through the user's CLI credentials.
use crate::prefs::{self, Prefs};
use cortex_core::{
    atlantis::{with_detail, Stage},
    github::{
        account_is_shown, active_account, device_code, has_account, is_valid_login, is_valid_token,
        overall_state, parse_accounts, parse_summary, poll_due, release_notes_url, GhAccount,
        CLI_URL, DEVICE_URL, MAX_ACCOUNTS, POLL_SECS, POLL_SLOW_SECS, QUERY,
    },
    notices::{
        is_notice_switch, keep_switched_on, known_from_json, known_to_json, notifications_path,
        parse_failed_runs, parse_marks, parse_plans, parse_quote, plan_query, read_answer,
        remember, review_path, FailedRun, Known, LastRun, Mark, PlanCache, QuoteCache,
        MAX_KNOWN_BYTES, MAX_MARKS, MAX_QUOTE_FETCH,
    },
    people::{self, People},
    photos::{faces, Face},
    robots::{belt, parse_said, said_query, SaidCache},
    GithubSummary,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Notify;

pub const GITHUB_EVENT: &str = "cortex://github";
const GH_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_STDOUT: u64 = 2 * 1024 * 1024;
const MAX_DIAGNOSTICS: u64 = 64 * 1024;
// Only the host Ferlo reads: another host's slow answer never holds it up.
const AUTH_STATUS: &[&str] = &[
    "auth",
    "status",
    "--hostname",
    "github.com",
    "--json",
    "hosts",
];
/// How long `gh`'s accounts and each one's token stay in memory (#260): one
/// `gh` per check instead of three. Never written anywhere, never sent to a
/// window; a failed check, "Refresh now" and a sign-in forget them.
const KEEP_AUTH: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Serialize)]
pub struct AccountStatus {
    pub login: String,
    pub active: bool,
    pub shown: bool,
    pub state: &'static str,
    pub message: Option<String>,
    pub summary: Option<GithubSummary>,
    /// On the first answer after launch only: the keys of the notices that
    /// came while Cortex was closed (#157).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub new_since_last_run: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Task {
    Idle,
    Installing,
    SigningIn { code: Option<String> },
    Failed { message: String },
}

#[derive(Clone, Serialize)]
pub struct GithubStatus {
    pub enabled: bool,
    pub state: &'static str,
    pub message: Option<String>,
    pub accounts: Vec<AccountStatus>,
    pub installer: Option<&'static str>,
    pub task: Task,
    /// The notices turned off in Settings (#260).
    pub notices_off: Vec<String>,
    /// Who may tell the user (#308).
    pub people: People,
}

struct Inner {
    status: GithubStatus,
    prefs: Prefs,
    revision: u64,
    /// A notice turned back on (#260): each account's next good answer waits
    /// for all the words, as its first does, so what came while it was off
    /// arrives known and never rings later.
    read_all_words: Vec<String>,
    // Kept until the worker reaps the child and restores the active account.
    running: Option<Arc<AtomicBool>>,
}

impl Inner {
    fn emit(&self, app: &AppHandle) {
        let _ = app.emit(GITHUB_EVENT, &self.status);
    }

    fn cancel(&mut self) {
        if let Some(cancel) = &self.running {
            cancel.store(true, Ordering::Relaxed);
        }
        self.status.task = Task::Idle;
    }
}

pub struct GithubState {
    inner: Mutex<Inner>,
    wake: Notify,
    /// When the last good answer was asked for (wall clock, ms; 0 for none),
    /// so coming back from a sleep can wait for one asked after it (#157).
    answered_ms: AtomicU64,
}

/// What asks for your review ([`GithubState::asked`]).
#[derive(Default)]
pub struct Asked {
    pub pulls: Vec<(String, cortex_core::github::PullRequest)>,
    /// The accounts shown that did not answer.
    pub silent: Vec<String>,
}

impl GithubState {
    pub fn new(prefs: Prefs, people: People) -> Self {
        Self {
            inner: Mutex::new(Inner {
                status: GithubStatus {
                    enabled: prefs.github,
                    state: if prefs.github { "checking" } else { "off" },
                    message: None,
                    accounts: Vec::new(),
                    installer: None,
                    task: Task::Idle,
                    notices_off: prefs.github_notices_off.clone(),
                    people,
                },
                prefs,
                revision: 0,
                read_all_words: Vec::new(),
                running: None,
            }),
            wake: Notify::new(),
            answered_ms: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("github mutex poisoned")
    }

    pub fn enabled(&self) -> bool {
        self.lock().status.enabled
    }

    /// When the last good answer was asked for; `None` while GitHub is off.
    pub fn answered_ms(&self) -> Option<u64> {
        self.enabled()
            .then(|| self.answered_ms.load(Ordering::Relaxed))
    }

    /// Whether Ferlo reads `login` now: the only account a suggestion may go
    /// as (#250).
    pub fn connected(&self, login: &str) -> bool {
        let inner = self.lock();
        inner.status.enabled
            && inner
                .status
                .accounts
                .iter()
                .any(|a| a.state == "ok" && a.login.eq_ignore_ascii_case(login))
    }

    /// Poll now rather than at the next turn, asking `gh` its accounts again.
    pub fn refresh(&self) {
        if self.enabled() {
            forget_auth();
            self.wake.notify_one();
        }
    }

    /// The pull request at `url` asking `login` for its review, as last
    /// read, while Ferlo reads that account, and still the one the box
    /// showed (`id`): the only one it reviews (#91).
    pub fn asking(
        &self,
        login: &str,
        url: &str,
        id: &str,
    ) -> Option<cortex_core::github::PullRequest> {
        self.read_now(login, |summary| {
            cortex_core::review::asking(summary, url, id).cloned()
        })
    }

    /// Every pull request asking for a review of the accounts Ferlo reads,
    /// each once, with the account it asks first; and the ones that did not
    /// answer the last time: what is missing of theirs may still be there
    /// (#305). `None` while no account is known.
    pub fn asked(&self) -> Option<Asked> {
        let inner = self.lock();
        if !inner.status.enabled || inner.status.accounts.is_empty() {
            return None;
        }
        let mut asked = Asked::default();
        for account in inner.status.accounts.iter().filter(|a| a.shown) {
            if account.state != "ok" {
                asked.silent.push(account.login.clone());
                continue;
            }
            // A hidden one too: it keeps the analysis it has, in case it comes back.
            let asking = |s: &'_ GithubSummary| -> Vec<_> {
                s.review_requests.iter().chain(&s.hidden).cloned().collect()
            };
            for pull in account.summary.iter().flat_map(asking) {
                if !asked.pulls.iter().any(|(_, p)| p.url == pull.url) {
                    asked.pulls.push((account.login.clone(), pull));
                }
            }
        }
        Some(asked)
    }

    /// Where a reply from the box with this notice (`key`) goes, as `login`,
    /// while Ferlo reads that account: only beside the comment the box
    /// showed (`url`) (#261).
    pub fn reply_place(
        &self,
        login: &str,
        key: &str,
        url: &str,
    ) -> Option<cortex_core::reply::Place> {
        self.read_now(login, |summary| {
            cortex_core::reply::place_of(summary, key, url)
        })
    }

    /// Where `atlantis plan` or `atlantis apply` goes as `login`, GitHub's
    /// id for the pull request at `url`, and its words, while Ferlo reads
    /// that account: only with the plan the island showed (#163).
    pub fn atlantis_place(
        &self,
        login: &str,
        url: &str,
        planned_at: &str,
        ask: cortex_core::atlantis::ask::Ask,
        project: Option<&str>,
    ) -> Option<(String, String)> {
        self.read_now(login, |summary| {
            cortex_core::atlantis::ask::place(summary, url, planned_at, ask, project)
        })
    }

    /// A choice of who may tell (#308): kept first, then applied at once to
    /// what GitHub last said.
    pub fn choose_people(
        &self,
        app: &AppHandle,
        change: impl FnOnce(&mut People) -> bool,
        save: impl FnOnce(&People) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut inner = self.lock();
        let mut people = inner.status.people.clone();
        if !change(&mut people) {
            return Err("Ferlo could not keep that choice.".into());
        }
        save(&people)?;
        let status = &mut inner.status;
        for summary in status
            .accounts
            .iter_mut()
            .filter_map(|a| a.summary.as_mut())
        {
            people::apply(summary, &people);
        }
        status.people = people;
        inner.emit(app);
        Ok(())
    }

    /// What `read` makes of each account Ferlo reads now.
    pub fn read_each<T>(&self, read: impl Fn(&GithubSummary) -> T) -> Vec<(String, T)> {
        let inner = self.lock();
        let accounts = inner.status.accounts.iter();
        accounts
            .filter(|a| inner.status.enabled && a.state == "ok")
            .filter_map(|a| Some((a.login.clone(), read(a.summary.as_ref()?))))
            .collect()
    }

    /// Whether the pull request at `url` shows `robot` to `login` (#308).
    pub fn has_robot(&self, login: &str, url: &str, robot: &str) -> bool {
        self.read_now(login, |summary| {
            let pulls = summary.mine.iter().chain(&summary.review_requests);
            let pull = pulls.chain(&summary.hidden).find(|pull| pull.url == url)?;
            pull.robots.iter().any(|r| r.id == robot).then_some(())
        })
        .is_some()
    }

    /// What `read` finds in the last answer for `login`, while Ferlo reads
    /// that account (GitHub on, the account shown and answering).
    fn read_now<T>(&self, login: &str, read: impl Fn(&GithubSummary) -> Option<T>) -> Option<T> {
        let inner = self.lock();
        if !inner.status.enabled {
            return None;
        }
        inner
            .status
            .accounts
            .iter()
            .filter(|a| a.state == "ok" && a.login.eq_ignore_ascii_case(login))
            .filter_map(|a| a.summary.as_ref())
            .find_map(read)
    }

    /// The pull request at this address, as last read, with its plan:
    /// "Explain" (#162) reads the plan Ferlo holds, never one it is handed.
    pub fn pull(&self, url: &str) -> Option<cortex_core::github::PullRequest> {
        let inner = self.lock();
        inner
            .status
            .accounts
            .iter()
            .filter_map(|account| account.summary.as_ref())
            .flat_map(|s| s.mine.iter().chain(&s.review_requests).chain(&s.merged))
            .find(|pull| pull.url == url && pull.plan.is_some())
            .cloned()
    }
}

pub(crate) fn find_gh() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("CORTEX_GH") {
        let p = PathBuf::from(path);
        if p.is_file() {
            return Some(p);
        }
    }
    let name = if cfg!(windows) { "gh.exe" } else { "gh" };
    let mut paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|p| p.join(name)).collect())
        .unwrap_or_default();
    paths.extend(
        [
            "/opt/homebrew/bin/gh",
            "/usr/local/bin/gh",
            "/usr/bin/gh",
            "/home/linuxbrew/.linuxbrew/bin/gh",
            "/snap/bin/gh",
        ]
        .map(PathBuf::from),
    );
    #[cfg(windows)]
    for (var, tail) in [
        ("ProgramFiles", "GitHub CLI\\gh.exe"),
        ("LOCALAPPDATA", "Programs\\GitHub CLI\\gh.exe"),
    ] {
        if let Some(p) = std::env::var_os(var) {
            paths.push(PathBuf::from(p).join(tail));
        }
    }
    paths.into_iter().find(|p| p.is_file())
}
fn installer() -> Option<(&'static str, PathBuf)> {
    #[cfg(target_os = "macos")]
    {
        ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .map(|p| ("brew", p))
    }
    #[cfg(windows)]
    {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .map(|p| p.join("winget.exe"))
            .chain(
                std::env::var_os("LOCALAPPDATA")
                    .map(|p| PathBuf::from(p).join(r"Microsoft\WindowsApps\winget.exe")),
            )
            .find(|p| p.is_file())
            .map(|p| ("winget", p))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    None
}

#[derive(Debug)]
pub(crate) struct GhError(pub(crate) String);

fn detail(s: &str) -> String {
    s.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("gh failed")
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect()
}
pub(crate) fn no_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = command;
}
fn read_pipe(pipe: impl Read, cap: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    pipe.take(cap + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn child_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    for name in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
        "GH_HOST",
    ] {
        command.env_remove(name);
    }
    command
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("CLICOLOR", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_console(&mut command);
    command
}

pub(crate) fn run_gh(gh: &Path, args: &[&str], token: Option<&str>) -> Result<String, GhError> {
    let (success, output, errors) = gh_output(gh, args, token)?;
    if !success {
        // Credential-bearing commands must never surface child diagnostics.
        let message = if token.is_some() {
            "GitHub request failed".into()
        } else if args.starts_with(&["auth", "token"]) {
            "gh returned no usable token".into()
        } else {
            detail(&String::from_utf8_lossy(&errors))
        };
        return Err(GhError(message));
    }
    String::from_utf8(output).map_err(|_| GhError("unexpected response from gh".into()))
}

/// A `gh api --include` read asked "changed?" (#260): GitHub's "not
/// modified" (304) makes `gh` fail, and its output is GitHub's answer all
/// the same. Its diagnostics are never surfaced either.
fn run_gh_answer(gh: &Path, args: &[&str], token: &str) -> Result<String, GhError> {
    let (success, output, _) = gh_output(gh, args, Some(token))?;
    let text =
        String::from_utf8(output).map_err(|_| GhError("unexpected response from gh".into()))?;
    if success || read_answer(&text).is_some_and(|answer| answer.status == 304) {
        Ok(text)
    } else {
        Err(GhError("GitHub request failed".into()))
    }
}

/// Whether `gh` exited well, and what it wrote, both bounded. The photos'
/// `curl` runs the same way (#90).
pub(crate) fn gh_output(
    gh: &Path,
    args: &[&str],
    token: Option<&str>,
) -> Result<(bool, Vec<u8>, Vec<u8>), GhError> {
    let fail = |e: std::io::Error| GhError(detail(&e.to_string()));
    let mut command = child_command(gh);
    command.args(args);
    if let Some(token) = token {
        command.env("GH_TOKEN", token);
    }
    let mut child = command.spawn().map_err(fail)?;
    drop(command);
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| GhError("missing gh stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| GhError("missing gh stderr".into()))?;
    let (out_tx, out_rx) = mpsc::sync_channel(1);
    let (err_tx, err_rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let _ = out_tx.send(read_pipe(stdout, MAX_STDOUT));
    });
    std::thread::spawn(move || {
        let _ = err_tx.send(read_pipe(stderr, MAX_DIAGNOSTICS));
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if start.elapsed() < GH_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50))
            }
            other => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(match other {
                    Err(e) => fail(e),
                    _ => GhError("gh timed out".into()),
                });
            }
        }
    };
    let status = status?;
    // Credential helpers may inherit a pipe: never wait beyond the same deadline.
    let receive = |rx: mpsc::Receiver<std::io::Result<Vec<u8>>>| {
        rx.recv_timeout(GH_TIMEOUT.saturating_sub(start.elapsed()))
            .map_err(|_| GhError("gh output timed out".into()))?
            .map_err(fail)
    };
    let output = receive(out_rx)?;
    let errors = receive(err_rx)?;
    if output.len() as u64 > MAX_STDOUT {
        return Err(GhError("gh response too large".into()));
    }
    Ok((status.success(), output, errors))
}
/// `gh`'s accounts and each one's token, kept for [`KEEP_AUTH`]; and the
/// accounts whose check failed, which rest a minute before the next.
struct Auth {
    accounts: Option<(Instant, String)>,
    tokens: BTreeMap<String, (Instant, String)>,
    failed: BTreeMap<String, (Instant, String)>,
    /// Each forgetting counts: what a `gh` started before it brings back is
    /// not kept.
    generation: u64,
}

static AUTH: Mutex<Auth> = Mutex::new(Auth {
    accounts: None,
    tokens: BTreeMap::new(),
    failed: BTreeMap::new(),
    generation: 0,
});

/// The kept auth, nothing past its time.
fn auth() -> MutexGuard<'static, Auth> {
    let mut auth = AUTH.lock().unwrap_or_else(|e| e.into_inner());
    auth.tokens.retain(|_, (at, _)| at.elapsed() < KEEP_AUTH);
    auth.failed
        .retain(|_, (at, _)| at.elapsed() < Duration::from_secs(POLL_SLOW_SECS));
    if auth
        .accounts
        .as_ref()
        .is_some_and(|(at, _)| at.elapsed() >= KEEP_AUTH)
    {
        auth.accounts = None;
    }
    auth
}

/// Forget `gh`'s accounts, tokens and failures: the next check asks `gh`
/// again, for every account.
pub(crate) fn forget_auth() {
    let mut auth = auth();
    auth.accounts = None;
    auth.tokens.clear();
    auth.failed.clear();
    auth.generation += 1;
}

/// One account's check failed (a token gone bad, an account signed out
/// meanwhile): its token goes, `gh` is asked its accounts again, and the
/// account rests a minute. The others keep theirs. Not when everything was
/// forgotten since the check began (`generation`): the next one starts afresh.
fn account_failed(login: &str, message: &str, generation: u64) {
    let key = login.to_ascii_lowercase();
    let mut auth = auth();
    if auth.generation != generation {
        return;
    }
    auth.accounts = None;
    auth.tokens.remove(&key);
    auth.failed
        .insert(key, (Instant::now(), message.to_owned()));
    auth.generation += 1;
}

/// Why `login`'s check failed less than a minute ago, if it did.
fn resting(login: &str) -> Option<String> {
    auth()
        .failed
        .get(&login.to_ascii_lowercase())
        .map(|(_, message)| message.clone())
}

/// `gh auth status`, as it was a few minutes ago at most. Kept only when
/// every account answered: one that could not (offline, say) is asked again.
fn auth_status(gh: &Path) -> Result<String, GhError> {
    let generation = {
        let auth = auth();
        if let Some((_, text)) = &auth.accounts {
            return Ok(text.clone());
        }
        auth.generation
    };
    let text = run_gh(gh, AUTH_STATUS, None)?;
    let good = parse_accounts(&text).is_some_and(|accounts| accounts.iter().all(|a| a.valid));
    let mut auth = auth();
    if good && auth.generation == generation {
        auth.accounts = Some((Instant::now(), text.clone()));
    }
    Ok(text)
}

/// The account's token for the checks, as it was a few minutes ago at most.
fn check_token(gh: &Path, login: &str) -> Result<String, GhError> {
    let key = login.to_ascii_lowercase();
    let generation = {
        let auth = auth();
        if let Some((_, token)) = auth.tokens.get(&key) {
            return Ok(token.clone());
        }
        auth.generation
    };
    let token = account_token(gh, login)?;
    let mut auth = auth();
    if auth.generation == generation {
        auth.tokens.insert(key, (Instant::now(), token.clone()));
    }
    Ok(token)
}

/// The account's token from `gh`, for the environment of the calls that
/// need it: [`check_token`] keeps it a few minutes for the reads; any other
/// caller uses it once.
pub(crate) fn account_token(gh: &Path, login: &str) -> Result<String, GhError> {
    if !is_valid_login(login) {
        return Err(GhError("invalid GitHub login".into()));
    }
    let token = run_gh(
        gh,
        &["auth", "token", "--hostname", "github.com", "--user", login],
        None,
    )
    .map_err(|_| GhError("gh returned no usable token".into()))?;
    let token = token.trim();
    if !is_valid_token(token) {
        return Err(GhError("gh returned no usable token".into()));
    }
    Ok(token.to_owned())
}

/// One GraphQL read as `login`, each of `fields` ("name=value") as plain
/// text: `-f`, never `-F`, which reads files.
pub(crate) fn graphql(
    gh: &Path,
    login: &str,
    query: &str,
    fields: &[String],
) -> Result<String, GhError> {
    let token = check_token(gh, login)?;
    graphql_with(gh, &token, query, fields)
}

fn graphql_with(gh: &Path, token: &str, query: &str, fields: &[String]) -> Result<String, GhError> {
    let query = format!("query={query}");
    let mut args = vec!["api", "graphql", "--hostname", "github.com", "-f", &query];
    for field in fields {
        args.extend(["-f", field]);
    }
    run_gh(gh, &args, Some(token))
}

/// `first`: the island's first answer from this account, which is not
/// news; every word it waits for is read before it (#260).
fn fetch_summary(
    gh: &Path,
    login: &str,
    off: &[String],
    first: bool,
) -> Result<GithubSummary, GhError> {
    let token = check_token(gh, login)?;
    let token = token.as_str();
    let response = graphql_with(gh, token, QUERY, &[])?;
    let mut summary = parse_summary(&response, crate::state::now_ms())
        .filter(|s| s.login.eq_ignore_ascii_case(login))
        .ok_or_else(|| GhError("unexpected response from gh".into()))?;
    // Turned off in Settings (#260): the island never hears of them.
    summary.off = off.to_vec();
    add_notices(gh, token, &mut summary, first);
    Ok(summary)
}

/// What the notices remember between checks (#131).
struct Memory {
    plans: PlanCache,
    /// Each account's failed actions, and what its notifications mark
    /// (#260), kept between reads and when one fails.
    runs: BTreeMap<String, Vec<FailedRun>>,
    marks: BTreeMap<String, Vec<Mark>>,
    /// When each account may read its notifications again: GitHub's
    /// `X-Poll-Interval`, which "Refresh now" does not skip either.
    runs_due: BTreeMap<String, u64>,
    /// Each list's last ETag, and the wait GitHub asked for it: asked
    /// "changed?" with it, GitHub answers "not modified" at no cost of its
    /// limit (#260).
    etags: BTreeMap<String, String>,
    waits: BTreeMap<String, u64>,
    /// The words of the comments and reviews behind the notices (#260).
    quotes: QuoteCache,
    /// Which robots wrote on each pull request (#308).
    said: SaidCache,
}

static MEMORY: Mutex<Memory> = Mutex::new(Memory {
    plans: PlanCache::new(),
    runs: BTreeMap::new(),
    marks: BTreeMap::new(),
    runs_due: BTreeMap::new(),
    etags: BTreeMap::new(),
    waits: BTreeMap::new(),
    quotes: QuoteCache::new(),
    said: SaidCache::new(),
});

/// The failed actions, marks and plans behind the island's notices (#131,
/// #260), which `people::apply` makes of them (#308). A request that fails
/// costs only its own notices, never the summary.
fn add_notices(gh: &Path, token: &str, summary: &mut GithubSummary, first: bool) {
    let now = crate::state::now_ms();
    let login = summary.login.to_ascii_lowercase();
    // Two lists, each with its ETag: every unread notice, for the failed
    // actions; and those the user takes part in, for the marks (#260),
    // which the rest would push off a busy first page.
    let lists = [(login.clone(), false), (format!("{login}\nmarks"), true)];
    let (due, etags) = {
        let memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
        let due = memory.runs_due.get(&login).is_none_or(|&at| now >= at);
        (
            due,
            lists
                .clone()
                .map(|(key, _)| memory.etags.get(&key).cloned()),
        )
    };
    let answers = due.then(|| {
        lists.clone().map(|(_, marks)| {
            let path = notifications_path(now, marks);
            let changed = etags[usize::from(marks)]
                .as_ref()
                .map(|etag| format!("If-None-Match: {etag}"));
            let mut args = vec!["api", "--include", "--hostname", "github.com"];
            if let Some(changed) = &changed {
                args.extend(["-H", changed.as_str()]);
            }
            args.push(&path);
            run_gh_answer(gh, &args, token)
        })
    });
    let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(answers) = &answers {
        // A failed read (a 429, say) waits at least as long as a good one.
        let mut wait = POLL_SLOW_SECS;
        for ((key, marks), answer) in lists.iter().zip(answers) {
            let read = match answer {
                Ok(text) => {
                    let answer = read_answer(text).filter(|a| matches!(a.status, 200 | 304));
                    if answer.is_none() {
                        eprintln!("cortex: notifications not read: unexpected response from gh");
                    }
                    answer
                }
                Err(GhError(err)) => {
                    eprintln!("cortex: notifications not read: {err}");
                    None
                }
            };
            let Some(answer) = read else {
                continue;
            };
            // Not modified: what was read stands.
            if answer.status == 200 {
                if *marks {
                    memory.marks.insert(login.clone(), parse_marks(answer.body));
                } else {
                    memory
                        .runs
                        .insert(login.clone(), parse_failed_runs(answer.body));
                }
                match &answer.etag {
                    Some(etag) => memory.etags.insert(key.clone(), etag.clone()),
                    None => memory.etags.remove(key),
                };
            }
            let secs = answer.wait_secs(memory.waits.get(key).copied());
            memory.waits.insert(key.clone(), secs);
            wait = wait.max(secs);
        }
        memory
            .runs_due
            .insert(login.clone(), now.saturating_add(wait * 1000));
    }
    summary.failed_runs = memory.runs.get(&login).cloned().unwrap_or_default();
    summary.marks = memory.marks.get(&login).cloned().unwrap_or_default();
    // The words behind them (#260): a few a check, each once; the marks'
    // first, and all of them for the island's first answer, whose notices
    // are no news: one that waited for its words would ring after it.
    let paths: Vec<String> = summary
        .marks
        .iter()
        .filter_map(|mark| mark.comment.clone())
        .chain(summary.mine.iter().flat_map(|pull| {
            pull.changes
                .iter()
                .filter_map(|change| review_path(pull, change))
        }))
        .collect();
    let limit = if first {
        MAX_MARKS + MAX_QUOTE_FETCH
    } else {
        MAX_QUOTE_FETCH
    };
    let due = memory.quotes.due(&login, &paths, now, limit);
    if !due.is_empty() {
        drop(memory);
        let read: Vec<_> = due
            .iter()
            .map(|path| {
                let args = ["api", "--hostname", "github.com", path.as_str()];
                run_gh(gh, &args, Some(token))
                    .ok()
                    .and_then(|text| parse_quote(&text, &summary.login))
            })
            .collect();
        memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
        for (path, quote) in due.iter().zip(read) {
            if quote.is_none() {
                eprintln!("cortex: words of a GitHub notice not read");
            }
            memory.quotes.record(&login, path, quote, now);
        }
    }
    summary.quotes = memory.quotes.words(&login, &paths);
    // Only pull requests with an Atlantis run past its plan, changed since
    // their comments were read (#161); merged ones once applied, which an
    // apply merges before Cortex may have read their plan.
    let applied = summary.merged.iter().filter(|p| {
        p.plan
            .as_ref()
            .is_some_and(|plan| plan.stage == Stage::Applied)
    });
    let due = memory.plans.due(
        &login,
        summary
            .mine
            .iter()
            .chain(&summary.review_requests)
            .chain(applied),
    );
    if !due.is_empty() {
        let urls: Vec<String> = due
            .iter()
            .enumerate()
            .map(|(i, entry)| format!("u{i}={}", entry.url))
            .collect();
        let authors: Vec<&str> = due.iter().map(|entry| entry.author.as_str()).collect();
        let read = graphql_with(gh, token, &plan_query(due.len()), &urls)
            .ok()
            .and_then(|text| parse_plans(&text, &authors));
        if read.is_none() {
            eprintln!("cortex: pull request plans not read");
        }
        for (i, entry) in due.iter().enumerate() {
            let outcome = read.as_ref().map(|details| details[i].clone());
            memory.plans.record(
                &login,
                &entry.url,
                &entry.updated_at,
                &entry.planned_at,
                outcome,
                now,
            );
        }
    }
    // Merged ones too: an apply merges its pull request at once, and its
    // summary keeps the plan it applied (no new read for them).
    for pull in summary
        .mine
        .iter_mut()
        .chain(summary.review_requests.iter_mut())
        .chain(summary.merged.iter_mut())
    {
        if let Some(plan) = pull.plan.take() {
            let detail = memory.plans.detail(&login, &pull.url, &plan.planned_at);
            pull.plan = Some(with_detail(plan, detail));
        }
    }
    // The robots that wrote on the open ones (#308): those changed since they
    // were read, a few a check.
    let open = summary.mine.iter().chain(&summary.review_requests);
    let due = memory.said.due(&login, open, now);
    if !due.is_empty() {
        let urls: Vec<String> = due
            .iter()
            .enumerate()
            .map(|(i, (url, _))| format!("u{i}={url}"))
            .collect();
        // The other accounts' checks do not wait for this one.
        drop(memory);
        let read = graphql_with(gh, token, &said_query(due.len()), &urls)
            .ok()
            .and_then(|text| parse_said(&text, due.len()));
        if read.is_none() {
            eprintln!("cortex: robots' comments not read");
        }
        memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
        for (i, (url, updated_at)) in due.iter().enumerate() {
            let said = read.as_ref().and_then(|read| read[i].clone());
            memory.said.record(&login, url, updated_at, said, now);
        }
    }
    for pull in summary
        .mine
        .iter_mut()
        .chain(summary.review_requests.iter_mut())
    {
        let atlantis = pull.plan.as_ref().map(|plan| plan.author.as_str());
        let robots = std::mem::take(&mut pull.robots);
        pull.robots = belt(robots, memory.said.said(&login, &pull.url), atlantis);
    }
}

/// `answered`: the accounts the island has an answer from already.
fn fetch_account(
    gh: &Path,
    account: GhAccount,
    hidden: &[String],
    off: &[String],
    answered: &[String],
) -> AccountStatus {
    let shown = account_is_shown(hidden, &account.login);
    let (state, message, summary) = if !shown {
        ("hidden", None, None)
    } else if !account.valid {
        ("signed_out", Some("sign in again".into()), None)
    } else if let Some(message) = resting(&account.login) {
        // Failed less than a minute ago: it keeps its last answer meanwhile.
        ("error", Some(message), None)
    } else {
        let first = !answered
            .iter()
            .any(|login| login.eq_ignore_ascii_case(&account.login));
        let generation = auth().generation;
        match fetch_summary(gh, &account.login, off, first) {
            Ok(summary) => ("ok", None, Some(summary)),
            Err(GhError(message)) => {
                account_failed(&account.login, &message, generation);
                ("error", Some(message), None)
            }
        }
    };
    AccountStatus {
        login: account.login,
        active: account.active,
        shown,
        state,
        message,
        summary,
        new_since_last_run: Vec::new(),
    }
}

enum PollResult {
    Missing(Option<&'static str>),
    Accounts(Vec<AccountStatus>),
}

fn poll(
    hidden: &[String],
    off: &[String],
    answered: &[String],
    current: impl Fn() -> bool,
) -> Result<PollResult, GhError> {
    let Some(gh) = find_gh() else {
        return Ok(PollResult::Missing(installer().map(|(name, _)| name)));
    };
    let text = auth_status(&gh)?;
    let accounts =
        parse_accounts(&text).ok_or_else(|| GhError("unexpected response from gh".into()))?;
    let mut results = Vec::with_capacity(accounts.len());
    for account in accounts {
        if !current() {
            break;
        }
        results.push(fetch_account(&gh, account, hidden, off, answered));
    }
    Ok(PollResult::Accounts(results))
}

#[tauri::command]
pub fn github_status(state: State<'_, GithubState>) -> GithubStatus {
    state.lock().status.clone()
}

#[tauri::command]
pub fn github_set_enabled(
    app: AppHandle,
    enabled: bool,
    state: State<'_, GithubState>,
) -> Result<(), String> {
    let mut inner = state.lock();
    inner.prefs = prefs::update(|p| p.github = enabled)?;
    inner.revision += 1;
    forget_auth();
    inner.status.enabled = enabled;
    inner.status.state = if enabled { "checking" } else { "off" };
    inner.status.message = None;
    if !enabled {
        inner.cancel();
        inner.status.accounts.clear();
        inner.status.installer = None;
    }
    inner.emit(&app);
    state.wake.notify_one();
    Ok(())
}

#[tauri::command]
pub fn github_set_account_shown(
    app: AppHandle,
    login: String,
    shown: bool,
    state: State<'_, GithubState>,
) -> Result<(), String> {
    if !is_valid_login(&login) {
        return Err("invalid GitHub login".into());
    }
    let mut inner = state.lock();
    let mut prefs = inner.prefs.clone();
    if shown {
        prefs
            .github_hidden
            .retain(|name| !name.eq_ignore_ascii_case(&login));
    } else if account_is_shown(&prefs.github_hidden, &login) {
        if prefs.github_hidden.len() >= MAX_ACCOUNTS {
            return Err("too many hidden GitHub accounts".into());
        }
        prefs.github_hidden.push(login.clone());
    }
    inner.prefs = prefs::update(|p| p.github_hidden = prefs.github_hidden)?;
    inner.revision += 1;
    if let Some(account) = inner
        .status
        .accounts
        .iter_mut()
        .find(|a| a.login.eq_ignore_ascii_case(&login))
    {
        account.shown = shown;
        if !shown {
            account.state = "hidden";
            account.message = None;
            account.summary = None;
        } else if account.state == "hidden" {
            // The next poll supplies the current authentication and fetch state.
            account.state = "error";
        }
    }
    inner.emit(&app);
    state.wake.notify_one();
    Ok(())
}

/// Settings → GitHub, "Also notify" (#260): one of the notices on or off.
#[tauri::command]
pub fn github_set_notice(
    app: AppHandle,
    kind: String,
    enabled: bool,
    state: State<'_, GithubState>,
) -> Result<(), String> {
    if !is_notice_switch(&kind) {
        return Err("Unknown notice.".into());
    }
    let mut inner = state.lock();
    inner.prefs = prefs::update(|p| {
        p.github_notices_off.retain(|name| *name != kind);
        if !enabled {
            p.github_notices_off.push(kind.clone());
        }
    })?;
    // A check under way read with the old switches: its answer is not taken.
    inner.revision += 1;
    let off = inner.prefs.github_notices_off.clone();
    inner.status.notices_off = off.clone();
    // Off: gone from the island at once, even while checks fail. On: from
    // the next check, what stood meanwhile known already (#260).
    if !enabled {
        for summary in inner
            .status
            .accounts
            .iter_mut()
            .filter_map(|a| a.summary.as_mut())
        {
            keep_switched_on(&mut summary.notices, &off);
            summary.off = off.clone();
        }
    } else {
        let logins = inner
            .status
            .accounts
            .iter()
            .map(|a| a.login.clone())
            .collect();
        inner.read_all_words = logins;
    }
    inner.emit(&app);
    // The next check tells the island; no need to ask `gh` its accounts again.
    state.wake.notify_one();
    Ok(())
}

#[tauri::command]
pub fn github_refresh(state: State<'_, GithubState>) {
    state.refresh();
}

#[tauri::command]
pub fn open_url(url: String, app: AppHandle, state: State<'_, GithubState>) -> Result<(), String> {
    if url != DEVICE_URL
        && url != CLI_URL
        && url != release_notes_url(&app.package_info().version.to_string())
        && !state
            .lock()
            .status
            .accounts
            .iter()
            .any(|a| a.summary.as_ref().is_some_and(|s| s.has_url(&url)))
        // A reply's box, kept once GitHub's answer moved its notice on (#261).
        && !crate::reply::replied_to(&url)
    {
        return Err("URL is not in the current GitHub summary".into());
    }
    open_in_browser(&url)
}

pub(crate) fn open_in_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(windows)]
    let mut command = {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_console(&mut command);
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
type TaskOutput = Option<(Instant, String)>;

fn task_output(
    pipe: impl Read,
    mut codes: Option<mpsc::SyncSender<String>>,
) -> std::io::Result<TaskOutput> {
    let mut pipe = BufReader::new(pipe);
    let sign_in = codes.is_some();
    let mut remaining = MAX_DIAGNOSTICS as usize;
    let mut diagnostic = None;
    let mut line = Vec::new();
    let mut record = |line: &[u8]| {
        let text = String::from_utf8_lossy(line);
        if let Some(code) = codes.as_ref().and_then(|_| device_code(&text)) {
            if let Some(tx) = codes.take() {
                let _ = tx.send(code);
            }
        }
        if !text.trim().is_empty() && (!sign_in || diagnostic.is_none()) {
            diagnostic = Some((Instant::now(), detail(&text)));
        }
    };
    loop {
        let bytes = pipe.fill_buf()?;
        if bytes.is_empty() {
            record(&line);
            break;
        }
        let end = bytes.iter().position(|&b| b == b'\n');
        let len = end.map_or(bytes.len(), |i| i + 1);
        let capacity = MAX_DIAGNOSTICS as usize - line.len();
        let count = len.min(capacity).min(remaining);
        line.extend_from_slice(&bytes[..count]);
        pipe.consume(len);
        if sign_in {
            remaining -= count;
        }
        if (end.is_some() || remaining == 0) && !line.is_empty() {
            record(&line);
            line.clear();
        }
    }
    Ok(diagnostic)
}

enum Operation {
    Install,
    SignIn,
}

fn run_task(
    app: &AppHandle,
    mut command: Command,
    operation: Operation,
    cancel: &AtomicBool,
) -> Result<bool, String> {
    let (timeout, timeout_message) = match operation {
        Operation::Install => (Duration::from_secs(15 * 60), "installation timed out"),
        Operation::SignIn => (Duration::from_secs(16 * 60), "sign-in timed out"),
    };
    let sign_in = matches!(operation, Operation::SignIn);
    if cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }
    let mut child = command.spawn().map_err(|e| detail(&e.to_string()))?;
    let (code_tx, code_rx) = mpsc::sync_channel(1);
    let (out_tx, out_rx) = mpsc::sync_channel(1);
    let (err_tx, err_rx) = mpsc::sync_channel(1);
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            let _ = out_tx.send(task_output(stdout, None));
        });
    }
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = err_tx.send(task_output(stderr, sign_in.then_some(code_tx)));
        });
    }
    let state = app.state::<GithubState>();
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !cancel.load(Ordering::Relaxed) && start.elapsed() < timeout => {
                if let Ok(code) = code_rx.try_recv() {
                    let open = {
                        let mut inner = state.lock();
                        if cancel.load(Ordering::Relaxed) {
                            false
                        } else {
                            inner.status.task = Task::SigningIn { code: Some(code) };
                            inner.emit(app);
                            true
                        }
                    };
                    if open {
                        let _ = open_in_browser(DEVICE_URL);
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            result => {
                let _ = child.kill();
                let status = child.wait();
                return match result {
                    Err(e) => Err(detail(&e.to_string())),
                    _ if status.is_ok_and(|status| status.success()) => Ok(true),
                    _ if cancel.load(Ordering::Relaxed) => Ok(false),
                    _ => Err(timeout_message.into()),
                };
            }
        }
    };
    if status.success() {
        return Ok(true);
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(false);
    }
    // An installer descendant can inherit a pipe after the command exits.
    let deadline = (start + timeout).min(Instant::now() + Duration::from_millis(500));
    let last = |rx: mpsc::Receiver<std::io::Result<TaskOutput>>| {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()?
            .ok()?
    };
    let stderr = last(err_rx);
    let output = if sign_in {
        stderr
    } else {
        stderr
            .into_iter()
            .chain(last(out_rx))
            .max_by_key(|(at, _)| *at)
    };
    Err(output.map_or_else(
        || {
            if sign_in {
                "GitHub sign-in failed".into()
            } else {
                "GitHub CLI installation failed".into()
            }
        },
        |(_, line)| line,
    ))
}

fn sign_in(
    app: &AppHandle,
    gh: &Path,
    previous: Option<String>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    // Resolve the actual active account even before the initial poll, or when
    // the active account is outside the capped list shown in Settings.
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let text = run_gh(gh, AUTH_STATUS, None).map_err(|GhError(message)| message)?;
    let active = active_account(&text).ok_or("unexpected response from gh")?;
    let previous = match (active, previous) {
        (Some(active), Some(previous)) if active.eq_ignore_ascii_case(&previous) => Some(previous),
        (active, _) => active,
    };
    let mut command = child_command(gh);
    command.args([
        "auth",
        "login",
        "--web",
        "--hostname",
        "github.com",
        "--git-protocol",
        "https",
        "--skip-ssh-key",
    ]);
    let result = run_task(app, command, Operation::SignIn, cancel);
    let succeeded = matches!(result, Ok(true));
    if let Some(previous) = previous {
        let restore = || -> Result<(), GhError> {
            let auth = run_gh(gh, AUTH_STATUS, None)?;
            let exists = has_account(&auth, &previous)
                .ok_or_else(|| GhError("unexpected response from gh".into()))?;
            // A canceled or timed-out process can have already saved the new account.
            let active_changed = !succeeded
                && active_account(&auth)
                    .flatten()
                    .is_some_and(|active| !active.eq_ignore_ascii_case(&previous));
            if exists && (succeeded || active_changed) {
                run_gh(
                    gh,
                    &[
                        "auth",
                        "switch",
                        "--hostname",
                        "github.com",
                        "--user",
                        &previous,
                    ],
                    None,
                )?;
            }
            Ok(())
        };
        let restored = restore();
        if succeeded {
            restored.map_err(|_| "could not restore the previous active GitHub account")?;
        }
    }
    result.map(|_| ())
}

fn start_task(
    app: &AppHandle,
    state: &GithubState,
    operation: Operation,
    work: impl FnOnce(&AppHandle, Option<String>, &AtomicBool) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let mut inner = state.lock();
    if !inner.status.enabled {
        return Err("GitHub integration is off".into());
    }
    if inner.running.is_some() || !matches!(inner.status.task, Task::Idle | Task::Failed { .. }) {
        return Err("a GitHub task is already running".into());
    }
    if matches!(operation, Operation::Install) && inner.status.installer.is_none() {
        return Err("GitHub CLI installer is unavailable".into());
    }
    let previous = inner
        .status
        .accounts
        .iter()
        .find(|a| a.active && is_valid_login(&a.login))
        .map(|a| a.login.clone());
    let cancel = Arc::new(AtomicBool::new(false));
    let app_handle = app.clone();
    std::thread::Builder::new()
        .spawn({
            let cancel = Arc::clone(&cancel);
            move || {
                let state = app_handle.state::<GithubState>();
                // Wait for the initial task state to be published.
                drop(state.lock());
                let result = work(&app_handle, previous, &cancel);
                forget_auth();
                let mut inner = state.lock();
                inner.running = None;
                if !cancel.load(Ordering::Relaxed) {
                    inner.status.task = match result {
                        Ok(()) => Task::Idle,
                        Err(message) => Task::Failed { message },
                    };
                    inner.emit(&app_handle);
                }
                state.wake.notify_one();
            }
        })
        .map_err(|e| detail(&e.to_string()))?;
    inner.running = Some(cancel);
    inner.status.task = match operation {
        Operation::SignIn => Task::SigningIn { code: None },
        Operation::Install => Task::Installing,
    };
    inner.revision += 1;
    inner.emit(app);
    Ok(())
}

#[tauri::command]
pub fn github_sign_in(app: AppHandle, state: State<'_, GithubState>) -> Result<(), String> {
    let gh = find_gh().ok_or("GitHub CLI not found")?;
    start_task(
        &app,
        &state,
        Operation::SignIn,
        move |app, previous, cancel| sign_in(app, &gh, previous, cancel),
    )
}

#[tauri::command]
pub fn github_install(app: AppHandle, state: State<'_, GithubState>) -> Result<(), String> {
    if find_gh().is_some() {
        return Err("GitHub CLI is already installed".into());
    }
    let (name, path) = installer().ok_or("GitHub CLI installer is unavailable")?;
    start_task(&app, &state, Operation::Install, move |app, _, cancel| {
        let mut command = child_command(&path);
        if name == "brew" {
            command
                .args(["install", "gh"])
                .env("HOMEBREW_NO_ENV_HINTS", "1");
        } else {
            command.args([
                "install",
                "--id",
                "GitHub.cli",
                "--exact",
                "--source",
                "winget",
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ]);
        }
        run_task(app, command, Operation::Install, cancel)?;
        Ok(())
    })
}

#[tauri::command]
pub fn github_cancel_task(app: AppHandle, state: State<'_, GithubState>) -> Result<(), String> {
    let mut inner = state.lock();
    inner.cancel();
    inner.emit(&app);
    Ok(())
}

/// Where the notice keys of the last check are kept between launches (#157).
const KNOWN_FILE: &str = "github-notices.json";

/// The notice keys the last run saw, and whether it knew #260's kinds;
/// `None` without a readable file.
fn load_known() -> Option<(Known, bool)> {
    let path = crate::hooks::data_dir().ok()?.join(KNOWN_FILE);
    match crate::files::read_bounded(&path, MAX_KNOWN_BYTES) {
        Ok(Some(text)) => known_from_json(&text),
        _ => None,
    }
}

fn save_known(keys: &Known) -> Result<(), String> {
    crate::files::write_private(
        &crate::hooks::data_dir()?.join(KNOWN_FILE),
        known_to_json(keys).as_bytes(),
    )
    .map_err(|e| e.to_string())
}

pub async fn poller(app: AppHandle) {
    let state = app.state::<GithubState>();
    // What the last run saw: the first answers after launch name what came
    // while Cortex was closed (#157). Not once the user changed anything
    // (turning GitHub on, showing an account), which is no coming back.
    let launch_revision = state.lock().revision;
    let loaded = if state.enabled() { load_known() } else { None };
    let mut saved = loaded
        .as_ref()
        .map(|(known, _)| known.clone())
        .unwrap_or_default();
    let mut last_run = LastRun::new(loaded);
    loop {
        let request = {
            let inner = state.lock();
            // No "checking" here: turning on and launching already show it, and
            // every 5 s the dot and the account count would blink.
            if inner.status.enabled && inner.running.is_none() {
                Some((
                    inner.revision,
                    inner.prefs.github_hidden.clone(),
                    inner.prefs.github_notices_off.clone(),
                    inner
                        .status
                        .accounts
                        .iter()
                        .filter(|a| {
                            a.summary.is_some()
                                && !inner
                                    .read_all_words
                                    .iter()
                                    .any(|login| login.eq_ignore_ascii_case(&a.login))
                        })
                        .map(|a| a.login.clone())
                        .collect::<Vec<_>>(),
                ))
            } else {
                None
            }
        };
        let Some((revision, hidden, off, answered)) = request else {
            state.wake.notified().await;
            continue;
        };
        let handle = app.clone();
        let asked_ms = crate::state::now_ms();
        let result = tauri::async_runtime::spawn_blocking(move || {
            poll(&hidden, &off, &answered, || {
                handle.state::<GithubState>().lock().revision == revision
            })
        })
        .await
        .unwrap_or_else(|_| Err(GhError("gh worker failed".into())));
        let mut seen_now = None;
        let applied = {
            let mut inner = state.lock();
            if inner.revision == revision {
                if let Ok(PollResult::Accounts(accounts)) = &result {
                    inner.read_all_words.retain(|login| {
                        !accounts
                            .iter()
                            .any(|a| a.state == "ok" && a.login.eq_ignore_ascii_case(login))
                    });
                }
                let status = &mut inner.status;
                status.installer = None;
                match result {
                    Ok(PollResult::Accounts(mut accounts)) => {
                        status.message = None;
                        for account in accounts
                            .iter_mut()
                            .filter(|a| a.shown && a.summary.is_none())
                        {
                            account.summary = status
                                .accounts
                                .iter_mut()
                                .find(|old| old.login.eq_ignore_ascii_case(&account.login))
                                .and_then(|old| old.summary.take());
                        }
                        for account in &mut accounts {
                            if let Some(summary) = &mut account.summary {
                                people::apply(summary, &status.people);
                            }
                        }
                        if revision != launch_revision {
                            last_run.forget();
                        }
                        for account in &mut accounts {
                            if let Some(summary) = &account.summary {
                                account.new_since_last_run = last_run.news(
                                    &account.login,
                                    account.state == "ok",
                                    &summary.notices,
                                );
                            }
                        }
                        if accounts.iter().any(|a| a.state == "ok") {
                            state.answered_ms.store(asked_ms, Ordering::Relaxed);
                        }
                        status.state = overall_state(accounts.iter().map(|a| a.state));
                        status.accounts = accounts;
                        if status.state == "error" {
                            status.message = Some("GitHub requests failed".into());
                        }
                        let mut known = saved.clone();
                        remember(
                            &mut known,
                            status
                                .accounts
                                .iter()
                                .filter(|a| a.shown)
                                .filter_map(|a| Some((a.login.as_str(), a.summary.as_ref()?))),
                        );
                        seen_now = Some(known);
                    }
                    Ok(PollResult::Missing(installer)) => {
                        status.state = "no_gh";
                        status.message = Some("GitHub CLI (gh) not found".into());
                        status.accounts.clear();
                        status.installer = installer;
                    }
                    Err(GhError(message)) => {
                        status.state = "error";
                        status.message = Some(message);
                    }
                }
                inner.emit(&app);
                true
            } else {
                false
            }
        };
        if !applied {
            state.wake.notified().await;
            continue;
        }
        if let Some(known) = seen_now.filter(|known| *known != saved) {
            let write = known.clone();
            match tauri::async_runtime::spawn_blocking(move || save_known(&write)).await {
                Ok(Ok(())) => saved = known,
                Ok(Err(err)) => {
                    eprintln!("cortex: GitHub notices not kept for the next launch: {err}")
                }
                Err(_) => eprintln!("cortex: GitHub notices not kept for the next launch"),
            }
        }
        // The photos of the people and the robots in sight (#90, #308),
        // beside the checks.
        let faces: Vec<Face> = state
            .lock()
            .status
            .accounts
            .iter()
            .filter(|a| a.shown)
            .filter_map(|a| a.summary.as_ref())
            .flat_map(faces)
            .collect();
        crate::photos::fetch_soon(&app, faces);
        crate::analysis::look(&app);
        // Woken every POLL_SECS to look whether anybody is (#157): somebody
        // coming back is seen within 5 s.
        let failing = state.lock().status.state == "error";
        let mut slept = 0;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(POLL_SECS)) => {}
                _ = state.wake.notified() => break,
            }
            slept += POLL_SECS;
            if poll_due(slept, crate::away::away_now(), failing) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn error_details_are_bounded_single_lines() {
        assert_eq!(detail("\n\nfailed\nsecret"), "failed");
        assert_eq!(detail(&"é".repeat(300)).chars().count(), 200);
        assert!(!detail("a\tb").contains('\t'));
    }
    #[test]
    fn a_failed_account_rests_alone_until_everything_is_forgotten() {
        let before = auth().generation;
        account_failed("Ana", "boom", before);
        assert_eq!(resting("ana").as_deref(), Some("boom"));
        assert_eq!(resting("bo"), None);
        // What a `gh` started before the failure brings back is not kept.
        assert!(auth().generation > before);
        forget_auth();
        assert_eq!(resting("ana"), None);
        // A check that began before "Refresh now" fails after it: no rest.
        account_failed("Ana", "old token", before);
        assert_eq!(resting("ana"), None);
    }
    #[test]
    fn pipe_reads_are_bounded_even_if_input_is_larger() {
        assert_eq!(read_pipe(&b"abcdef"[..], 3).unwrap(), b"abcd");
    }
    #[test]
    fn sign_in_reads_the_first_device_code_and_caps_stderr() {
        let (tx, rx) = mpsc::sync_channel(1);
        let stderr = b"\n! First copy your one-time code: ABCD-1234\nEFGH-5678\n";
        let output = task_output(&stderr[..], Some(tx)).unwrap().unwrap();
        assert_eq!(rx.try_recv().unwrap(), "ABCD-1234");
        assert_eq!(output.1, "! First copy your one-time code: ABCD-1234");

        let (tx, rx) = mpsc::sync_channel(1);
        let stderr = format!("{}\nABCD-1234", "x".repeat(MAX_DIAGNOSTICS as usize));
        task_output(stderr.as_bytes(), Some(tx)).unwrap();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn installer_diagnostics_keep_the_last_nonempty_line() {
        let output = task_output(&b"progress\nfailed\n  \n"[..], None)
            .unwrap()
            .unwrap();
        assert_eq!(output.1, "failed");
    }

    #[test]
    fn a_review_goes_only_as_an_account_read_now_that_it_asks() {
        let asked = crate::review::asked();
        let summary = GithubSummary {
            login: "voce".into(),
            mine: vec![],
            mine_total: 0,
            review_requests: vec![asked.clone()],
            review_requests_total: 1,
            fetched_at_ms: 0,
            merged: vec![],
            approved_merged: vec![],
            marks: vec![],
            quotes: std::collections::BTreeMap::new(),
            failed_runs: vec![],
            notices: vec![],
            atlantis: vec![],
            ..GithubSummary::default()
        };
        let account = |login: &str, state: &'static str| AccountStatus {
            login: login.into(),
            active: true,
            shown: state != "hidden",
            state,
            message: None,
            summary: Some(summary.clone()),
            new_since_last_run: vec![],
        };
        let s = GithubState::new(
            Prefs {
                github: true,
                ..Prefs::default()
            },
            People::default(),
        );
        s.lock().status.enabled = true;
        s.lock().status.accounts = vec![account("Voce", "ok"), account("outra", "hidden")];
        let id = asked.node_id.as_str();
        assert_eq!(s.asking("voce", &asked.url, id), Some(asked.clone()));
        // Another pull request, another account, one hidden or resting, or GitHub off.
        assert_eq!(
            s.asking("voce", "https://github.com/mt/infra-live/pull/9", id),
            None
        );
        // Another pull request now at its address than the one the box showed.
        assert_eq!(s.asking("voce", &asked.url, "PR_kwDOOther"), None);
        assert_eq!(s.asking("ninguem", &asked.url, id), None);
        assert_eq!(s.asking("outra", &asked.url, id), None);
        s.lock().status.accounts[0].state = "resting";
        assert_eq!(s.asking("voce", &asked.url, id), None);
        s.lock().status.accounts[0].state = "ok";
        s.lock().status.enabled = false;
        assert_eq!(s.asking("voce", &asked.url, id), None);
    }

    #[test]
    fn a_reply_goes_only_beside_a_comment_an_account_read_now_showed() {
        use cortex_core::notices::{notices, parse_marks, parse_quote};
        use cortex_core::reply::Place;
        let mut summary = GithubSummary {
            login: "voce".into(),
            mine: vec![],
            mine_total: 0,
            review_requests: vec![],
            review_requests_total: 0,
            fetched_at_ms: 0,
            merged: vec![],
            approved_merged: vec![],
            marks: vec![],
            quotes: std::collections::BTreeMap::new(),
            failed_runs: vec![],
            notices: vec![],
            atlantis: vec![],
            ..GithubSummary::default()
        };
        summary.marks = parse_marks(
            &serde_json::json!([{
                "id": "3", "unread": true, "reason": "author", "updated_at": "2026-12-05T10:00:00Z",
                "repository": {"full_name": "o/r"},
                "subject": {"title": "Fila", "type": "PullRequest", "url": "https://api.github.com/repos/o/r/pulls/91", "latest_comment_url": "https://api.github.com/repos/o/r/pulls/comments/78"},
            }])
            .to_string(),
        );
        let url = "https://github.com/o/r/pull/91#discussion_r78";
        summary.quotes.insert(
            "repos/o/r/pulls/comments/78".into(),
            parse_quote(
                &serde_json::json!({"id": 78, "user": {"login": "carla", "type": "User"}, "body": "Quebra?", "html_url": url})
                    .to_string(),
                "voce",
            ),
        );
        summary.notices = notices(&summary);
        let account = |login: &str, state: &'static str| AccountStatus {
            login: login.into(),
            active: true,
            shown: state != "hidden",
            state,
            message: None,
            summary: Some(summary.clone()),
            new_since_last_run: vec![],
        };
        let s = GithubState::new(
            Prefs {
                github: true,
                ..Prefs::default()
            },
            People::default(),
        );
        s.lock().status.enabled = true;
        s.lock().status.accounts = vec![account("Voce", "ok"), account("outra", "hidden")];
        let key = "comment:3:78";
        let line = Place::Line {
            repo: "o/r".into(),
            number: 91,
            top: 78,
        };
        assert_eq!(s.reply_place("voce", key, url), Some(line));
        // Another comment than the box showed, another account, one hidden or resting, or GitHub off.
        assert_eq!(
            s.reply_place("voce", key, "https://github.com/o/r/pull/91#discussion_r79"),
            None
        );
        assert_eq!(s.reply_place("voce", "comment:3:79", url), None);
        assert_eq!(s.reply_place("ninguem", key, url), None);
        assert_eq!(s.reply_place("outra", key, url), None);
        s.lock().status.accounts[0].state = "resting";
        assert_eq!(s.reply_place("voce", key, url), None);
        s.lock().status.accounts[0].state = "ok";
        s.lock().status.enabled = false;
        assert_eq!(s.reply_place("voce", key, url), None);
    }

    #[test]
    fn initial_state_has_no_accounts() {
        let s = GithubState::new(Prefs::default(), People::default());
        let s = s.inner.lock().unwrap();
        assert!(!s.status.enabled);
        assert_eq!(s.status.state, "off");
        assert!(s.status.accounts.is_empty());
    }
}
