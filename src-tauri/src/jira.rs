//! The Jira bot (#309): Ferlo starts Claude Code for one question, with the
//! Atlassian connector of your Claude account, follows what it reads and
//! answers it when it asks to change something: no, until you allow it on
//! its card. What it may do is cortex-core's (`jira.rs`). The conversation
//! lives in memory only: nothing of your Jira is written to disk. Only the
//! island calls in here (`capabilities/default.json`).

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::Child;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::jira::{self as core, Item, Run, State, MAX_ITEMS};
use cortex_core::requests::{valid_model, CARD_WAIT_MS};
use tauri::{AppHandle, Emitter, Manager};

use crate::requests::{self, join_within, skip_line, tail};

const EVENT: &str = "cortex://jira";
/// The model when none is picked: it reads and answers in a few seconds.
const MODEL: &str = "sonnet";
/// Reading for one question, and making what you allowed, at most.
const READ_WAIT: Duration = Duration::from_secs(5 * 60);
const CHANGE_WAIT: Duration = Duration::from_secs(2 * 60);
/// Done, it ends by itself within this; killed beyond.
const END_WAIT: Duration = Duration::from_secs(5);
/// A longer line is not one this reads (a page too long to be handed on).
const MAX_LINE: u64 = 8 << 20;

/// Why a question did not start, for the island to word: a code.
const BUSY: &str = "busy";
const INVALID: &str = "invalid";
/// Nobody answered its card in time.
const LATE: &str = "late";

#[derive(Default)]
pub struct JiraState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    items: Vec<Item>,
    /// The sites your account opened, for their links.
    sites: BTreeSet<String>,
    last: u64,
    live: Option<Live>,
}

struct Live {
    run: Run,
    /// What goes to its standard input; gone, it ends.
    input: Sender<String>,
    /// Since when it is where it is.
    at: (State, Instant),
}

impl JiraState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("jira mutex poisoned")
    }
}

/// A restart would cut a change, or drop the card that asks for it.
pub(crate) fn at_work(app: &AppHandle) -> bool {
    app.state::<JiraState>().lock().at_work()
}

impl Inner {
    /// Its card waits for you, or what you allowed is being made.
    fn at_work(&self) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| matches!(l.run.item.state, State::Asking | State::Changing))
    }

    fn view(&self) -> Vec<Item> {
        let live = self.live.iter().map(|l| &l.run.item);
        self.items.iter().chain(live).cloned().collect()
    }

    /// The one asked about, while it runs.
    fn live(&mut self, id: u64) -> Option<&mut Live> {
        self.live.as_mut().filter(|l| l.run.item.id == id)
    }

    /// One that ended leaves its place to the next question.
    fn settle(&mut self) {
        if self.live.as_ref().is_none_or(|l| l.run.item.is_open()) {
            return;
        }
        if let Some(live) = self.live.take() {
            self.sites.extend(live.run.sites().iter().cloned());
            self.items.push(live.run.item);
            let over = self.items.len().saturating_sub(MAX_ITEMS);
            self.items.drain(..over);
        }
    }
}

fn emit(app: &AppHandle) {
    let view = app.state::<JiraState>().lock().view();
    let _ = app.emit(EVENT, view);
}

#[tauri::command]
pub fn jira_view(app: AppHandle) -> Vec<Item> {
    app.state::<JiraState>().lock().view()
}

/// Ask it: one question at a time. `today`, where you are, as YYYY-MM-DD;
/// `instead_of`, the question you rewrote.
#[tauri::command]
pub async fn jira_ask(
    app: AppHandle,
    text: String,
    model: String,
    today: String,
    instead_of: Option<u64>,
) -> Result<(), String> {
    // Finding Claude Code may wait for the login shell: never on the
    // runtime that serves the agents' socket.
    tauri::async_runtime::spawn_blocking(move || ask(&app, &text, &model, &today, instead_of))
        .await
        .map_err(|e| e.to_string())?
}

fn ask(
    app: &AppHandle,
    text: &str,
    model: &str,
    today: &str,
    instead_of: Option<u64>,
) -> Result<(), String> {
    let text = core::clean_ask(text).ok_or(INVALID)?;
    let day = today.len() == 10 && today.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if !day || !valid_model(model) {
        return Err(INVALID.into());
    }
    let model = if model.is_empty() { MODEL } else { model };
    let claude = requests::claude_path(app).ok_or(requests::MISSING_AGENT)?;
    let portuguese = crate::language::current(&crate::prefs::load()) == "pt";
    let state = app.state::<JiraState>();
    let (input, lines) = channel::<String>();
    let (id, kept) = {
        let mut inner = state.lock();
        if inner.live.is_some() {
            return Err(BUSY.into());
        }
        inner.last += 1;
        let kept = instead_of.map_or(inner.items.len(), |id| core::kept(&inner.items, id));
        let _ = input.send(core::first_message(&text, &inner.items[..kept], today));
        let id = inner.last;
        inner.live = Some(Live {
            run: Run::new(Item::new(id, text)),
            input,
            at: (State::Reading, Instant::now()),
        });
        (id, kept)
    };
    let key = format!("jira:{id}");
    let started = crate::explain::empty_folder().and_then(|folder| {
        let args = core::jira_args(model, portuguese);
        requests::spawn_once(app, &key, &claude, &folder, &args, &[core::WAIT_FOR_TOOLS])
            .inspect_err(|_| {
                let _ = std::fs::remove_dir_all(&folder);
            })
            .map(|child| (child, folder))
    });
    let (mut child, folder) = match started {
        Ok(started) => started,
        Err(error) => {
            let mut inner = state.lock();
            if inner.live(id).is_some() {
                inner.live = None;
            }
            return Err(error);
        }
    };
    // Only now: one that could not start leaves the conversation as it was.
    state.lock().items.truncate(kept);
    emit(app);
    if let Some(mut stdin) = child.stdin.take() {
        // Its own thread: a CLI busy printing must not stall this write. It
        // ends, and its input with it, once the run leaves its place.
        std::thread::spawn(move || {
            for line in lines {
                if writeln!(stdin, "{line}")
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
    }
    let app = app.clone();
    std::thread::spawn(move || {
        follow(&app, id, &mut child);
        requests::once_ended(&app, &key);
        let _ = std::fs::remove_dir_all(&folder);
    });
    Ok(())
}

/// Until its process is gone: what it prints, and how long it may take.
fn follow(app: &AppHandle, id: u64, child: &mut Child) {
    let reader = child.stdout.take().map(|pipe| {
        let app = app.clone();
        std::thread::spawn(move || read(&app, id, pipe))
    });
    let errors = child
        .stderr
        .take()
        .map(|pipe| std::thread::spawn(move || tail(pipe)));
    let mut left = None;
    while matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(100));
        let ended = late(app, id);
        match ended {
            None => {}
            // It answered: it ends by itself.
            Some(State::Done) if left.get_or_insert_with(Instant::now).elapsed() < END_WAIT => {}
            Some(_) => {
                requests::kill_tree(child.id(), true);
                let _ = child.wait();
                break;
            }
        }
    }
    if let Some(reader) = reader {
        join_within(reader, END_WAIT);
    }
    let said = errors
        .and_then(|t| join_within(t, END_WAIT))
        .unwrap_or_default();
    let last = said.lines().rev().find(|l| !l.trim().is_empty());
    let why: String = last.unwrap_or_default().trim().chars().take(300).collect();
    change(app, id, |live| live.run.fail(&why));
}

/// How it ended, once it did; past its time, it ends here.
fn late(app: &AppHandle, id: u64) -> Option<State> {
    let state = app.state::<JiraState>();
    let mut inner = state.lock();
    let Some(live) = inner.live(id) else {
        let ended = inner.items.iter().find(|i| i.id == id).map(|i| i.state);
        // Cleared: whatever it was, it is over.
        return Some(ended.unwrap_or(State::Stopped));
    };
    let now = live.run.item.state;
    if live.at.0 != now {
        live.at = (now, Instant::now());
    }
    let wait = match now {
        State::Asking => Duration::from_millis(CARD_WAIT_MS),
        State::Changing => CHANGE_WAIT,
        _ => READ_WAIT,
    };
    if live.at.1.elapsed() < wait {
        return None;
    }
    if now == State::Asking {
        live.run.refuse();
        live.run.item.error = Some(LATE.into());
    } else {
        live.run.fail(core::TIMEOUT);
    }
    let ended = live.run.item.state;
    inner.settle();
    drop(inner);
    emit(app);
    Some(ended)
}

fn read(app: &AppHandle, id: u64, pipe: impl Read) {
    let mut reader = BufReader::new(pipe);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut reader).take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) if line.len() as u64 == MAX_LINE && line.last() != Some(&b'\n') => {
                if !skip_line(&mut reader) {
                    return;
                }
            }
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                change(app, id, |live| {
                    if let Some(answer) = live.run.read(text.trim()) {
                        let _ = live.input.send(answer);
                    }
                });
            }
        }
    }
}

/// Something came to the one running, and the island sees it.
fn change(app: &AppHandle, id: u64, to: impl FnOnce(&mut Live)) {
    {
        let state = app.state::<JiraState>();
        let mut inner = state.lock();
        let Some(live) = inner.live(id) else { return };
        to(live);
        inner.settle();
    }
    emit(app);
}

/// Its card answered: `texts`, the comments you edited, one per change.
#[tauri::command]
pub fn jira_answer(
    app: AppHandle,
    id: u64,
    allow: bool,
    texts: Vec<Option<String>>,
) -> Result<(), String> {
    // Never made under a restart that would cut it.
    if allow && app.state::<crate::updates::UpdateState>().installing() {
        return Err(INVALID.into());
    }
    let mut went = false;
    change(&app, id, |live| {
        if !allow {
            live.run.refuse();
            went = true;
        } else if let Some(line) = live.run.allow(&texts) {
            went = live.input.send(line).is_ok();
        }
    });
    went.then_some(()).ok_or_else(|| INVALID.into())
}

/// Stops it while it reads; what you allowed is made whole.
#[tauri::command]
pub fn jira_stop(app: AppHandle, id: u64) {
    change(&app, id, |live| live.run.stop());
}

/// A new conversation; not under one at work.
#[tauri::command]
pub fn jira_clear(app: AppHandle) {
    {
        let state = app.state::<JiraState>();
        let mut inner = state.lock();
        if inner.live.is_some() {
            return;
        }
        inner.items.clear();
    }
    emit(&app);
}

/// A page of a site of yours, in the browser.
#[tauri::command]
pub fn jira_open(app: AppHandle, url: String) -> Result<(), String> {
    let yours = {
        let state = app.state::<JiraState>();
        let inner = state.lock();
        core::is_page(&url, &inner.sites)
            || inner
                .live
                .as_ref()
                .is_some_and(|l| core::is_page(&url, l.run.sites()))
    };
    if !yours {
        return Err(INVALID.into());
    }
    crate::github::open_in_browser(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(id: u64, state: State) -> Live {
        let mut item = Item::new(id, "a".into());
        item.state = state;
        Live {
            run: Run::new(item),
            input: channel().0,
            at: (state, Instant::now()),
        }
    }

    #[test]
    fn one_that_ended_leaves_its_place_and_the_oldest_is_forgotten() {
        let mut inner = Inner::default();
        for id in 1..=MAX_ITEMS as u64 + 2 {
            inner.live = Some(live(id, State::Asking));
            inner.settle();
            assert!(inner.live(id).is_some() && inner.live(id + 1).is_none());
            inner.live = Some(live(id, State::Done));
            inner.settle();
            assert!(inner.live.is_none());
        }
        let ids: Vec<u64> = inner.view().iter().map(|i| i.id).collect();
        assert_eq!((ids.len(), ids[0]), (MAX_ITEMS, 3));
    }
}
