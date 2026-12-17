//! What the agents left running, and the memory each open app takes,
//! from what macOS's `ps` and `lsof` print. Claude Code and Codex mark what
//! their commands start, in its environment: that mark, never a name, says a
//! program is an agent's.

use super::super::transcripts::Agent;
use std::collections::{BTreeMap, HashMap, HashSet};

/// While its conversation is open, what runs for less than this is its work.
const AT_WORK_SECS: u64 = 10 * 60;
/// Just left by a conversation that ended: it may be ending too.
const ENDING_SECS: u64 = 60;
/// Open all the time: the Mac opens it again.
const FINDER: &str = "/System/Library/CoreServices/Finder.app";
/// They hold more than what the agent started in them.
const SHARED: [&str; 4] = ["tmux", "screen", "ssh-agent", "gpg-agent"];
/// A longer name is cut.
const MAX_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    pub parent: u32,
    pub age_secs: u64,
    /// Where it is: the whole path, or its name.
    pub path: String,
    pub args: String,
    pub mark: Option<Mark>,
}

/// The mark of an agent's command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub agent: Agent,
    /// Claude Code's own process, which it gives only to its commands (not
    /// to the servers of its tools, which a conversation still uses).
    pub by: Option<u32>,
}

/// Your programs: `list` is `ps -xww -o pid=,ppid=,etime=,comm=`, `args` the
/// same with `pid=,command=`, and `with_env` that one with `-E`. The
/// environment is what follows the arguments there: only the agents' marks
/// are read in it, nothing else of it is kept.
pub fn read(list: &str, args: &str, with_env: &str) -> Vec<Program> {
    let args = by_pid(args);
    let with_env = by_pid(with_env);
    list.lines()
        .filter_map(|line| {
            let (pid, rest) = number(line)?;
            let (parent, rest) = number(rest)?;
            let (age, path) = rest.trim_start().split_once(' ')?;
            let own = args.get(&pid).copied().unwrap_or_default();
            let env = with_env.get(&pid).and_then(|all| all.strip_prefix(own));
            Some(Program {
                pid,
                parent,
                age_secs: seconds(age)?,
                path: path.trim().to_owned(),
                args: own.to_owned(),
                mark: env.filter(|_| !own.is_empty()).and_then(mark),
            })
        })
        .collect()
}

fn by_pid(text: &str) -> HashMap<u32, &str> {
    text.lines()
        .filter_map(|line| number(line).map(|(pid, rest)| (pid, rest.trim())))
        .collect()
}

fn number(text: &str) -> Option<(u32, &str)> {
    let text = text.trim_start();
    let at = text.find(' ')?;
    Some((text[..at].parse().ok()?, &text[at..]))
}

/// "[[dd-]hh:]mm:ss"
fn seconds(age: &str) -> Option<u64> {
    let (days, clock) = age.split_once('-').unwrap_or(("0", age));
    let clock = clock.split(':').try_fold(0u64, |all, part| {
        all.checked_mul(60)?.checked_add(part.parse().ok()?)
    })?;
    days.parse::<u64>()
        .ok()?
        .checked_mul(86_400)?
        .checked_add(clock)
}

fn mark(env: &str) -> Option<Mark> {
    let mut claude = false;
    let mut codex = false;
    let mut by = None;
    for word in env.split(' ') {
        claude |= word == "CLAUDECODE=1";
        codex |= word.starts_with("CODEX_THREAD_ID=");
        if let Some(pid) = word.strip_prefix("CLAUDE_PID=") {
            by = pid.parse().ok();
        }
    }
    if claude {
        let agent = Agent::Claude;
        Some(Mark { agent, by })
    } else {
        codex.then_some(Mark {
            agent: Agent::Codex,
            by: None,
        })
    }
}

/// Something an agent started and left running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub pid: u32,
    pub age_secs: u64,
    pub name: String,
    pub agent: Agent,
    /// Its conversation is still open.
    pub open: bool,
    /// All it runs, itself first.
    pub all: Vec<u32>,
}

/// What the agents left running, the oldest first; `me` is Ferlo.
pub fn left(programs: &[Program], me: u32) -> Vec<Left> {
    let by_pid: HashMap<u32, &Program> = programs.iter().map(|p| (p.pid, p)).collect();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for program in programs {
        children
            .entry(program.parent)
            .or_default()
            .push(program.pid);
    }
    // A command's own pipe ("npm run dev | tee log") is one line: what its shell runs, together.
    let mut tops: BTreeMap<u32, Vec<&Program>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for program in programs.iter().filter(|p| p.mark.is_some()) {
        let top = top_of(program, &by_pid);
        if seen.insert(top.pid) {
            let shell = by_pid
                .get(&top.parent)
                .filter(|p| p.pid > 1 && is_shell(&p.path));
            tops.entry(shell.map_or(top.pid, |p| p.pid))
                .or_default()
                .push(top);
        }
    }
    let mut left: Vec<Left> = tops
        .into_values()
        .filter_map(|mut group| {
            group.sort_by_key(|p| p.pid);
            let first = *group.first()?;
            let mark = first.mark?;
            let open = is_open(first, mark, &by_pid);
            // A server of an open conversation's tools: it is using it.
            let command = mark.agent == Agent::Codex || mark.by.is_some();
            let enough = if open { AT_WORK_SECS } else { ENDING_SECS };
            // Stopped together: the newest of them counts.
            if open && !command || group.iter().any(|p| p.age_secs < enough) {
                return None;
            }
            let mut all = Vec::new();
            for top in &group {
                // An app an agent opened is closed as an app.
                if app_of(&top.path).is_some() {
                    return None;
                }
                under(top.pid, &children, &mut all);
            }
            let kept = |pid: &u32| {
                let shared = |p: &&Program| SHARED.contains(&file_name(&p.path));
                *pid == me || by_pid.get(pid).is_some_and(shared)
            };
            (!all.iter().any(kept)).then(|| Left {
                pid: first.pid,
                age_secs: first.age_secs,
                name: name(&first.args, &first.path),
                agent: mark.agent,
                open,
                all,
            })
        })
        .collect();
    left.sort_by_key(|one| std::cmp::Reverse(one.age_secs));
    left
}

/// The highest one with a mark over `program`: the agent itself has none.
fn top_of<'a>(program: &'a Program, by_pid: &HashMap<u32, &'a Program>) -> &'a Program {
    let mut top = program;
    let mut at = program;
    let mut seen = HashSet::from([program.pid]);
    while let Some(up) = by_pid.get(&at.parent).filter(|up| seen.insert(up.pid)) {
        if up.mark.is_some() {
            top = up;
        }
        at = up;
    }
    top
}

fn is_open(top: &Program, mark: Mark, by_pid: &HashMap<u32, &Program>) -> bool {
    // Older than what it started: another program may have its number now.
    if let Some(by) = mark.by {
        return by_pid.get(&by).is_some_and(|p| p.age_secs >= top.age_secs);
    }
    let mut at = top;
    let mut seen = HashSet::from([top.pid]);
    while let Some(up) = by_pid.get(&at.parent).filter(|up| seen.insert(up.pid)) {
        let name = file_name(&up.path);
        if name.starts_with("claude") || name.starts_with("codex") {
            return true;
        }
        at = up;
    }
    // Right under the system, or its command's shell is: nobody's. Under
    // anything else, what it is is not known, so it is taken as open.
    let alone = at.parent <= 1 && (at.pid == top.pid || is_shell(&at.path));
    !alone
}

/// `pid` and all it started, itself first.
fn under(pid: u32, children: &HashMap<u32, Vec<u32>>, all: &mut Vec<u32>) {
    if all.contains(&pid) {
        return;
    }
    all.push(pid);
    for child in children.get(&pid).into_iter().flatten() {
        under(*child, children, all);
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_shell(path: &str) -> bool {
    let name = file_name(path).trim_start_matches('-');
    matches!(name, "sh" | "bash" | "zsh" | "fish" | "dash")
}

/// What it is called: the program, or the script its interpreter runs, and,
/// of the ones that run another by its name, the plain words after it ("npm
/// run dev"). Nothing else of its arguments: they may hold a secret.
fn name<'a>(args: &'a str, path: &'a str) -> String {
    const ENDS: [&str; 6] = [".js", ".mjs", ".cjs", ".ts", ".py", ".sh"];
    const MAX_SPACES: usize = 8;
    const INTERPRETERS: [&str; 8] = [
        "node", "bun", "deno", "python", "ruby", "perl", "java", "php",
    ];
    const RUNNERS: [&str; 12] = [
        "npm", "npx", "pnpm", "yarn", "bun", "deno", "cargo", "go", "make", "just", "uv", "docker",
    ];
    // The path may have spaces: it is what `ps` gave, when the arguments start with it.
    let (program, rest) = match args.strip_prefix(path) {
        Some(rest) if !path.is_empty() => (path, rest),
        _ => args.split_once(' ').unwrap_or((args, "")),
    };
    let mut words = rest.split_whitespace().peekable();
    let mut title = file_name(program).trim_start_matches('-').to_owned();
    let bare = title
        .to_ascii_lowercase()
        .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
        .to_owned();
    // What follows "-e" or "-c" is code, never a script's name.
    let mut code = false;
    if INTERPRETERS.contains(&bare.as_str()) || is_shell(program) {
        while let Some(option) = words.next_if(|w| w.starts_with('-') && *w != "-m") {
            code |= option.ends_with(['e', 'c', 'p']) || option.starts_with("--eval");
        }
        let module = words.next_if_eq(&"-m").is_some();
        // "bun run dev": a word for it, not a script.
        let word = |w: &str| plain(w) && !RUNNERS.contains(&bare.as_str());
        let script = |w: &&str| !code && (module || w.contains(['/', '.']) || word(w)) && filed(w);
        if let Some(mut script) = words.next_if(script) {
            let short = |w: &'a str| ENDS.iter().find_map(|end| w.strip_suffix(end));
            let sure = |w: &&'a str| w.contains("/.bin/") || short(w).is_some();
            // A folder with a space in its name: the rest of the path, when it surely is one.
            if script.starts_with('/') && !sure(&script) {
                let mut rest = words
                    .clone()
                    .take(MAX_SPACES)
                    .take_while(|w| filed(w) && !w.starts_with(['-', '/']));
                if let Some(at) = rest.position(|w| w.contains('/') && sure(&w)) {
                    script = words.nth(at).unwrap_or(script);
                }
            }
            let script = file_name(script);
            title = short(script).unwrap_or(script).to_owned();
        }
    }
    if RUNNERS.contains(&title.as_str()) && !code {
        for word in words.take_while(|w| plain(w)).take(2) {
            title.push(' ');
            title.push_str(word);
        }
    }
    if title.trim().is_empty() {
        title = file_name(path).to_owned();
    }
    title.chars().take(MAX_NAME).collect()
}

/// A word of a command, as "run" or "dev:web": not a value.
fn plain(word: &str) -> bool {
    word.len() <= 16
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && word
            .chars()
            .all(|c| c.is_ascii_lowercase() || matches!(c, ':' | '-' | '_'))
}

/// Only what a script's path is made of.
fn filed(word: &str) -> bool {
    word.chars()
        .all(|c| c.is_alphanumeric() || "/._-@+~".contains(c))
}

/// Where each one works, from `lsof -a -d cwd -p <pids> -Fpn`.
pub fn folders(lsof: &str) -> HashMap<u32, String> {
    let mut pid = None;
    let mut folders = HashMap::new();
    for line in lsof.lines() {
        if let Some(number) = line.strip_prefix('p') {
            pid = number.parse().ok();
        } else if let (Some(path), Some(pid)) = (line.strip_prefix('n'), pid) {
            if path.starts_with('/') {
                folders.insert(pid, path.to_owned());
            }
        }
    }
    folders
}

/// An app and the memory all of it takes.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct App {
    /// The process that is asked to quit.
    pub pid: u32,
    pub name: String,
    pub bytes: u64,
    /// Shown, and not offered to quit.
    pub stays: Option<Stays>,
    /// Where it is: the same one is asked to quit.
    #[serde(skip)]
    pub bundle: String,
    /// Its programs, `pid` the first: beside the app itself there may be a helper.
    #[serde(skip)]
    pub mains: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stays {
    Ferlo,
    /// The Finder.
    Mac,
}

/// What may be an open app, wherever it is, the one that takes the most
/// memory first: the Mac says which are. `me` is Ferlo.
pub fn apps(programs: &[Program], memory: &HashMap<u32, u64>, me: u32) -> Vec<App> {
    let mut by_bundle: HashMap<&str, (Vec<u32>, u64, bool)> = HashMap::new();
    for program in programs {
        let Some(bundle) = bundle_of(&program.path) else {
            continue;
        };
        let app = by_bundle.entry(bundle).or_default();
        app.1 += memory.get(&program.pid).copied().unwrap_or(0);
        app.2 |= program.pid == me;
        let main = program.path[bundle.len()..]
            .strip_prefix("/Contents/MacOS/")
            .is_some_and(|rest| !rest.contains('/'));
        if main {
            app.0.push(program.pid);
        }
    }
    let mut apps: Vec<App> = by_bundle
        .into_iter()
        .filter_map(|(bundle, (mut mains, bytes, mine))| {
            let name = file_name(bundle).trim_end_matches(".app").to_owned();
            mains.sort_unstable();
            let pid = *mains.first().filter(|_| bytes > 0)?;
            let mac = (bundle == FINDER).then_some(Stays::Mac);
            Some(App {
                pid,
                name,
                bytes,
                stays: mine.then_some(Stays::Ferlo).or(mac),
                bundle: bundle.to_owned(),
                mains,
            })
        })
        .collect();
    apps.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    apps
}

/// The app a program belongs to: its outermost bundle.
pub fn bundle_of(path: &str) -> Option<&str> {
    let end = path.find(".app/")? + ".app".len();
    Some(&path[..end])
}

/// The same, of one in an "Applications" folder.
pub fn app_of(path: &str) -> Option<&str> {
    let bundle = bundle_of(path)?;
    let (folder, _) = bundle.rsplit_once('/')?;
    folder
        .split('/')
        .any(|part| part == "Applications")
        .then_some(bundle)
}

#[cfg(test)]
mod tests;
