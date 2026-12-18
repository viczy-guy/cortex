//! Spotify's site (#315): you sign in once, in your browser, with an app of
//! your own there, and Ferlo reads the list that plays. The key it gets is in
//! the Mac's Keychain; the page never has it, and asks for nothing by itself.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::music::roll::{roll, Roll};
use cortex_core::music::site::{self, From, How, Keys, List, Next, Page, Problem};
use cortex_core::music::{Ask, Track};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::spotify;
use crate::prefs;

const EVENT: &str = "cortex://music-site";
/// How long you have to let Ferlo in, in the browser.
const ENTER_FOR: Duration = Duration::from_secs(5 * 60);
const WAIT: Duration = Duration::from_secs(20);
/// A list read this long ago is not read again.
const FRESH: Duration = Duration::from_secs(2 * 60);
const NOW: &str = "/me/player/currently-playing?additional_types=track,episode";
/// As `NOW`, and whether it is shuffled; with what comes next, only for who
/// signed in since Ferlo asks for them.
const HOW: &str = "/me/player?additional_types=track,episode";
const NEXT: &str = "/me/player/queue";
const CANNOT_WAIT: &str = "Ferlo could not get ready for the site’s answer. Try again.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Link {
    #[default]
    Off,
    /// The browser has the site's page open.
    Entering,
    On,
}

#[derive(Clone, Default, Serialize)]
pub struct SiteView {
    client: Option<String>,
    link: Link,
    list: Option<List>,
    roll: Roll,
    /// You signed in before Ferlo asked to read what comes next: once more.
    again: bool,
    loading: bool,
    problem: Option<Problem>,
    /// What the site said of a refusal, as it said it.
    said: Option<String>,
}

#[derive(Default)]
pub struct SiteState {
    view: Mutex<SiteView>,
    /// What changed is told in its order.
    told: Mutex<()>,
    /// One thing at a time is asked of the site.
    reader: Mutex<Reader>,
    /// Another sign-in or a sign-out: what was on its way is dropped.
    turn: AtomicU64,
}

#[derive(Default)]
struct Reader {
    /// What lets Ferlo read, and until when; never written anywhere.
    access: Option<(String, Instant)>,
    /// The site said to wait.
    rest: Option<Instant>,
    /// The last list, when it was read and what came of it.
    last: Option<(String, Instant, Option<Problem>)>,
    said: Option<String>,
    /// It may read what comes next too.
    all: bool,
    /// How it plays was told this time: your account may ask.
    looked: bool,
    how: How,
    next: Next,
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// Changes what shows, unless what asked for it is of the past.
fn show(app: &AppHandle, turn: u64, with: impl FnOnce(&mut SiteView)) -> bool {
    let state = app.state::<SiteState>();
    let _told = locked(&state.told);
    let view = {
        let mut view = locked(&state.view);
        if state.turn.load(Ordering::Acquire) != turn {
            return false;
        }
        with(&mut view);
        view.clone()
    };
    let _ = app.emit(EVENT, view);
    true
}

pub fn start(app: &AppHandle) {
    let state = app.state::<SiteState>();
    let mut view = locked(&state.view);
    let on = signed().is_some();
    view.link = if on { Link::On } else { Link::Off };
    view.client = prefs::load().music_client;
}

/// Dev aid: a site of one's own, for checks with no account.
fn stand_in() -> Option<String> {
    cfg!(debug_assertions).then(|| std::env::var("CORTEX_DEV_MUSIC_SITE").ok())?
}

fn at(real: &str) -> String {
    stand_in().unwrap_or_else(|| real.to_owned())
}

/// Asks the site through the system's `curl`: what came, its status, and how
/// many seconds to wait. What it may not tell other programs goes in by its
/// input, not in its command. `None`: the site was not reached.
fn curl(lines: &[(&str, &str)]) -> Option<(String, u16, u64)> {
    let proto = if stand_in().is_some() {
        "=http"
    } else {
        "=https"
    };
    let args = [
        "--disable",
        "--silent",
        "--proto",
        proto,
        "--connect-timeout",
        "5",
        "--max-time",
        "15",
        "--max-filesize",
        "8000000",
        "--write-out",
        "\n%{http_code} %header{retry-after}",
        "--config",
        "-",
    ];
    let all = lines
        .iter()
        .map(|(key, value)| format!("{key} = \"{value}\"\n"));
    let all: String = all.collect();
    let program = Path::new("/usr/bin/curl");
    let (ok, text) = crate::cleanup::output_of(program, &args, Some(all.as_bytes()), WAIT)?;
    let (body, status, wait) = site::answer(&text).filter(|_| ok)?;
    Some((body.to_owned(), status, wait))
}

/// What the site gives for `form`.
fn keys(form: &str) -> Result<Keys, Problem> {
    let url = format!("{}/api/token", at(site::ACCOUNTS));
    let (text, status, _) = curl(&[("url", &url), ("data", form)]).ok_or(Problem::Offline)?;
    match site::keys(&text) {
        Some(keys) if status == 200 => Ok(keys),
        _ if site::is_over(&text) => Err(Problem::Over),
        _ => Err(site::problem(status)),
    }
}

impl Reader {
    fn may(&mut self, keys: &Keys) {
        self.all = keys.all;
        // A minute early: what is asked takes a moment.
        let secs = keys.secs.saturating_sub(60);
        self.access = Some((
            keys.access.clone(),
            Instant::now() + Duration::from_secs(secs),
        ));
    }

    fn access(&mut self) -> Result<String, Problem> {
        if let Some((access, until)) = &self.access {
            if Instant::now() < *until {
                return Ok(access.clone());
            }
        }
        let client = prefs::load().music_client.ok_or(Problem::Over)?;
        let kept = spotify::kept().ok_or_else(|| {
            if spotify::is_kept() {
                Problem::Locked
            } else {
                Problem::Over
            }
        })?;
        let keys = keys(&site::again_form(&client, &kept))?;
        if let Some(next) = keys.kept.as_ref().filter(|next| **next != kept) {
            if !spotify::keep(next) {
                eprintln!("cortex: the Keychain did not keep Spotify's new key");
            }
        }
        self.may(&keys);
        Ok(keys.access)
    }

    fn ask(&mut self, path: &str) -> Result<String, Problem> {
        if self.rest.is_some_and(|until| Instant::now() < until) {
            return Err(Problem::Busy);
        }
        let url = format!("{}{path}", at(site::API));
        let mut again = true;
        loop {
            let access = format!("Authorization: Bearer {}", self.access()?);
            let (text, status, wait) =
                curl(&[("url", &url), ("header", &access)]).ok_or(Problem::Offline)?;
            match status {
                200 | 204 => return Ok(text),
                // It ended before its time: once, another.
                401 if again => {
                    again = false;
                    self.access = None;
                }
                429 => {
                    let wait = Duration::from_secs(wait.clamp(5, 86_400));
                    self.rest = Some(Instant::now() + wait);
                    return Err(Problem::Busy);
                }
                _ => {
                    self.said = site::said(&text);
                    return Err(site::problem(status));
                }
            }
        }
    }

    fn page(&mut self, from: &From, at: usize) -> Result<Page, Problem> {
        match self.ask(&from.songs(at)) {
            Ok(text) => site::page(&text).ok_or(Problem::Offline),
            Err(problem) => {
                // Not your account, then: the list is somebody else's.
                let theirs = self.looked && problem == Problem::Refused;
                let problem = if theirs { Problem::Own } else { problem };
                if problem == Problem::Own {
                    self.last = Some((from.uri(), Instant::now(), Some(problem)));
                }
                Err(problem)
            }
        }
    }

    /// How it plays, and what comes next. `false`: nothing plays.
    fn look(&mut self) -> Result<bool, Problem> {
        // First: it tells what may be read.
        self.access()?;
        let mut now = self.ask(if self.all { HOW } else { NOW });
        // The key did not say it opens less.
        if self.all && now == Err(Problem::Refused) && site::lacks(self.said.as_deref()) {
            self.all = false;
            self.said = None;
            now = self.ask(NOW);
        }
        let now = now.map_err(|problem| match problem {
            Problem::Own => Problem::Offline,
            other => other,
        })?;
        if now.trim().is_empty() {
            return Ok(false);
        }
        self.how = site::how(&now);
        self.next = Next::default();
        self.next.now = site::on(&now);
        self.looked = true;
        match self.all.then(|| self.ask(NEXT)) {
            Some(Ok(text)) => {
                let next = site::next(&text);
                self.next.now = next.now.or(self.next.now.take());
                self.next.songs = next.songs;
            }
            // No good for the list either.
            Some(Err(problem @ (Problem::Busy | Problem::Locked | Problem::Over))) => {
                return Err(problem);
            }
            // It plays nowhere the site knows of, or it did not say: the list still shows.
            Some(Err(_)) | None => self.said = None,
        }
        Ok(true)
    }

    /// The roll, with what is known of `list`.
    fn show(&self, app: &AppHandle, turn: u64, list: Option<&List>) -> bool {
        let played = super::played(app);
        let How {
            shuffled, repeats, ..
        } = self.how;
        let mut roll = roll(list, &self.next, &played, shuffled, repeats);
        show(app, turn, |view| {
            roll.covers_from(&view.roll);
            view.list = list.cloned();
            view.roll = roll;
        })
    }

    /// The list that plays, or `more` of the one that shows.
    fn read(&mut self, app: &AppHandle, turn: u64, more: bool) -> Result<(), Problem> {
        let state = app.state::<SiteState>();
        let shown = locked(&state.view).list.clone();
        self.looked = false;
        let (from, before, until) = if more {
            let Some(list) = shown else {
                return Ok(());
            };
            let from = From::read(&list.uri).ok_or(Problem::Single)?;
            let until = list.read + site::STEP;
            (from, Some(list), until)
        } else {
            // Nothing plays: what showed stays.
            if !self.look()? {
                return Ok(());
            }
            let from = self.how.from.clone().ok_or(Problem::Single)?;
            let shown = shown.filter(|list| list.uri == from.uri());
            if let Some((uri, at, problem)) = &self.last {
                let there = problem.is_some() || shown.is_some();
                if there && *uri == from.uri() && at.elapsed() < FRESH {
                    let problem = *problem;
                    self.show(app, turn, shown.as_ref());
                    return problem.map_or(Ok(()), Err);
                }
            }
            // With its name alone: none of it was told.
            let before = shown.filter(|list| list.read > 0);
            let until = before.as_ref().map_or(0, |list| list.read);
            (from, before, until.max(site::STEP))
        };
        let about = match from.about().map(|path| self.ask(&path)) {
            Some(Ok(text)) => site::about(&text),
            Some(Err(problem @ (Problem::Busy | Problem::Locked | Problem::Over))) => {
                return Err(problem);
            }
            Some(Err(_)) | None => site::About::default(),
        };
        let mut list = List::new(&from, about);
        let mut goes_on = true;
        let mut same = before.as_ref().is_some_and(|old| old.is_still(&list));
        if !same {
            let page = match self.page(&from, 0) {
                // Its name, and what comes next.
                Err(Problem::Own) => {
                    self.show(app, turn, Some(&list));
                    return Err(Problem::Own);
                }
                page => page?,
            };
            same = before.as_ref().is_some_and(|old| old.begins(&page)) && list.version.is_none();
            if !same {
                goes_on = list.add(page);
            }
        }
        // One that changed is shown all at once: never shorter for a moment.
        let mut at_once = false;
        if let Some(old) = before {
            if same {
                list = List {
                    name: list.name.or(old.name),
                    ..old
                };
                goes_on = more && list.read < list.total;
            }
            at_once = !same;
        }
        loop {
            let ends = !goes_on || list.read >= until;
            if (ends || !at_once) && !self.show(app, turn, Some(&list)) {
                return Ok(());
            }
            if ends {
                break;
            }
            // Signed out meanwhile: no more is asked.
            if state.turn.load(Ordering::Acquire) != turn {
                return Ok(());
            }
            goes_on = list.add(self.page(&from, list.read)?);
        }
        self.last = Some((from.uri(), Instant::now(), None));
        Ok(())
    }
}

fn read(app: &AppHandle, more: bool) {
    let state = app.state::<SiteState>();
    // Taken before its turn comes: what waited through a sign-out is dropped.
    let turn = state.turn.load(Ordering::Acquire);
    let mut reader = locked(&state.reader);
    if locked(&state.view).link != Link::On || !show(app, turn, |view| view.loading = true) {
        return;
    }
    let problem = reader.read(app, turn, more).err();
    // Of no list, or of one that did not come: what comes next is still known.
    if reader.looked && problem.is_some_and(|why| why != Problem::Own) {
        let list = locked(&state.view).list.clone();
        let its = |list: &List| reader.how.from.as_ref().map(From::uri).as_ref() == Some(&list.uri);
        reader.show(app, turn, list.filter(its).as_ref());
    }
    let again = reader.access.is_some() && !reader.all;
    let over = problem == Some(Problem::Over);
    let said = reader.said.take();
    let said = said.filter(|_| problem == Some(Problem::Refused));
    let current = show(app, turn, |view| {
        view.loading = false;
        view.problem = problem;
        view.said = said;
        view.again = again;
        if over {
            view.link = Link::Off;
            view.list = None;
            view.roll = Roll::default();
        }
    });
    // No good any more: one the Keychain holds on to opens nothing.
    if over && current {
        let _ = forget(&mut reader);
    }
}

fn forget(reader: &mut Reader) -> Result<(), String> {
    *reader = Reader::default();
    if !spotify::forget() {
        return Err(
            "The Mac’s Keychain did not let go of the key: you are still signed in.".into(),
        );
    }
    // Not kept: without its key, the next reading finds it out.
    let _ = prefs::update(|prefs| prefs.music_signed = None);
    Ok(())
}

/// What the browser brought back, answered with a page that says where to go.
fn heard(mut from: TcpStream, mark: &str) -> Option<Result<String, ()>> {
    from.set_nonblocking(false).ok()?;
    from.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    from.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut text = Vec::new();
    let mut some = [0; 1024];
    // Another program's, sent little by little, does not keep the browser's waiting.
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until
        && text.len() < 8192
        && !text.windows(4).any(|end| end == b"\r\n\r\n")
    {
        match from.read(&mut some) {
            Ok(0) | Err(_) => break,
            Ok(n) => text.extend_from_slice(&some[..n]),
        }
    }
    let back = site::came_back(&String::from_utf8_lossy(&text), mark);
    let (status, page) = match &back {
        Some(_) => {
            let lang = crate::language::current(&prefs::load());
            ("200 OK", crate::language::back_to_ferlo(lang))
        }
        None => ("404 Not Found", String::new()),
    };
    let _ = write!(
        from,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    back
}

/// `Ok(None)`: you gave up on it.
fn wait_for_you(
    app: &AppHandle,
    turn: u64,
    ear: &TcpListener,
    mark: &str,
) -> Result<Option<String>, String> {
    let state = app.state::<SiteState>();
    let until = Instant::now() + ENTER_FOR;
    while Instant::now() < until {
        if state.turn.load(Ordering::Acquire) != turn {
            return Ok(None);
        }
        match ear.accept() {
            Ok((from, _)) => match heard(from, mark) {
                Some(Ok(code)) => return Ok(Some(code)),
                Some(Err(())) => return Err("You did not let Ferlo in on Spotify’s page.".into()),
                None => {}
            },
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(_) => std::thread::sleep(Duration::from_secs(1)),
        }
    }
    Err("Spotify’s page did not answer in five minutes. Try again.".into())
}

fn enter(app: &AppHandle, client: &str) -> Result<(), String> {
    let state = app.state::<SiteState>();
    let turn = state.turn.fetch_add(1, Ordering::AcqRel) + 1;
    show(app, turn, |view| {
        *view = SiteView {
            client: Some(client.to_owned()),
            link: Link::Entering,
            ..SiteView::default()
        };
    });
    let entered = let_in(app, turn, client);
    settle(app, turn);
    entered.map(|_| ())
}

/// Signed in or not, as it ended: without a new key, one from before goes on.
fn settle(app: &AppHandle, turn: u64) {
    let signed = signed();
    let on = signed.is_some();
    let current = show(app, turn, |view| {
        view.link = if on { Link::On } else { Link::Off };
        view.client = signed.or(view.client.take());
    });
    if on && current {
        read(app, false);
    }
}

/// The app you are signed in with.
fn signed() -> Option<String> {
    let prefs = prefs::load();
    prefs
        .music_client
        .filter(|_| prefs.music_signed == Some(true))
}

/// `Ok(false)`: you gave up on it.
fn let_in(app: &AppHandle, turn: u64, client: &str) -> Result<bool, String> {
    let ear = TcpListener::bind(("127.0.0.1", site::PORT))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|_| CANNOT_WAIT)?;
    ear.set_nonblocking(true).map_err(|_| CANNOT_WAIT)?;
    let port = ear.local_addr().map_err(|_| CANNOT_WAIT)?.port();
    let one = || spotify::random().map(|bytes| site::letters(&bytes));
    let (verifier, mark) = (one().ok_or(CANNOT_WAIT)?, one().ok_or(CANNOT_WAIT)?);
    let challenge = spotify::sha256(verifier.as_bytes()).ok_or(CANNOT_WAIT)?;
    let challenge = site::letters(&challenge);
    let url = site::enter_url(&at(site::ACCOUNTS), client, port, &mark, &challenge);
    if stand_in().is_some() {
        eprintln!("cortex: enter at {url}");
    } else {
        crate::github::open_in_browser(&url)?;
    }
    let Some(code) = wait_for_you(app, turn, &ear, &mark)? else {
        return Ok(false);
    };
    drop(ear);
    let keys = keys(&site::code_form(client, &code, port, &verifier))
        .map_err(|_| "Spotify’s site did not finish the sign-in. Try again.")?;
    let kept = keys.kept.as_ref();
    let kept = kept.ok_or("Spotify’s site did not finish the sign-in. Try again.")?;
    let state = app.state::<SiteState>();
    let mut reader = locked(&state.reader);
    if state.turn.load(Ordering::Acquire) != turn {
        return Ok(false);
    }
    *reader = Reader::default();
    let before = signed().zip(spotify::kept());
    if !spotify::keep(kept) {
        return Err("The Mac’s Keychain did not keep the key: you are not signed in.".into());
    }
    let saved = save(Some(client));
    // You may have given up while it was kept: the one from before goes back.
    let on = saved.is_ok() && show(app, turn, |view| view.link = Link::On);
    if on {
        reader.may(&keys);
        return Ok(true);
    }
    let back = before.as_ref().is_some_and(|(_, key)| spotify::keep(key));
    if !back {
        let _ = spotify::forget();
    }
    let client = before.as_ref().filter(|_| back).map(|(client, _)| client);
    if saved.is_ok() {
        save(client.map(String::as_str))?;
    }
    saved.map(|()| false)
}

/// The app you are signed in with, or none; its Client ID stays for the next time.
fn save(client: Option<&str>) -> Result<(), String> {
    prefs::update(|prefs| {
        if let Some(client) = client {
            prefs.music_client = Some(client.to_owned());
        }
        prefs.music_signed = client.map(|_| true);
    })
    .map(|_| ())
}

/// A skip, counted from what the site says comes next by now; as it was asked
/// when the site does not say.
pub fn counted(app: &AppHandle, ask: Ask) -> Option<Ask> {
    let state = app.state::<SiteState>();
    // It is reading the list: that takes a while.
    let Ok(mut reader) = state.reader.try_lock() else {
        return Some(ask);
    };
    if !reader.all || locked(&state.view).link != Link::On {
        return Some(ask);
    }
    let told = reader.ask(NEXT);
    reader.said = None;
    match told {
        Ok(text) => ask.counted(&site::next(&text)),
        Err(_) => Some(ask),
    }
}

fn leave(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<SiteState>();
    let turn = state.turn.fetch_add(1, Ordering::AcqRel) + 1;
    let mut reader = locked(&state.reader);
    // Signing in again by now: the key there is of that one.
    if state.turn.load(Ordering::Acquire) != turn {
        return Ok(());
    }
    // You gave up on signing in: nothing of it was kept yet.
    if locked(&state.view).link == Link::Entering {
        drop(reader);
        settle(app, turn);
        return Ok(());
    }
    let forgot = forget(&mut reader);
    show(app, turn, |view| match forgot {
        Ok(()) => {
            *view = SiteView {
                client: view.client.take(),
                ..SiteView::default()
            };
        }
        Err(_) => view.loading = false,
    });
    forgot
}

/// The address of the list that shows.
/// What a skip to `to` goes over, in the list as you saw it when you clicked (#316).
pub fn passed(app: &AppHandle, to: &str, past: u8) -> Vec<Track> {
    locked(&app.state::<SiteState>().view).roll.passed(to, past)
}

pub fn shown(app: &AppHandle) -> Option<String> {
    let state = app.state::<SiteState>();
    let view = locked(&state.view);
    view.list.as_ref().map(|list| list.uri.clone())
}

async fn beside<T: Send + 'static>(what: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let done = tauri::async_runtime::spawn_blocking(what).await;
    done.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn music_site(app: AppHandle) -> SiteView {
    locked(&app.state::<SiteState>().view).clone()
}

/// Opens Spotify's page in your browser, and waits for your answer there.
#[tauri::command]
pub async fn music_enter(app: AppHandle, client: String) -> Result<(), String> {
    let client = client.trim().to_owned();
    if !site::is_client_id(&client) {
        return Err(
            "A Client ID has 32 letters and numbers. Copy it again from your app’s page.".into(),
        );
    }
    beside(move || enter(&app, &client)).await?
}

/// Signs out: the key is taken out of the Keychain. Or gives up on signing in:
/// one from before goes on.
#[tauri::command]
pub async fn music_leave(app: AppHandle) -> Result<(), String> {
    beside(move || leave(&app)).await?
}

/// Reads the list that plays, or `more` of it.
#[tauri::command]
pub async fn music_list(app: AppHandle, more: bool) -> Result<(), String> {
    beside(move || read(&app, more)).await
}
