//! Spotify's site (#315): you sign in once, in your browser, with an app of
//! your own there, and Ferlo reads the list that plays. The key it gets is in
//! the Mac's Keychain; the page never has it, and asks for nothing by itself.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::music::site::{self, From, Keys, List, Page, Problem};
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
const NOW: &str = "/me/player/currently-playing";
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
    let prefs = prefs::load();
    let state = app.state::<SiteState>();
    let mut view = locked(&state.view);
    let signed = prefs.music_client.is_some() && prefs.music_signed == Some(true);
    view.link = if signed { Link::On } else { Link::Off };
    view.client = prefs.music_client;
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
                if problem == Problem::Own {
                    self.last = Some((from.uri(), Instant::now(), Some(problem)));
                }
                Err(problem)
            }
        }
    }

    /// The list that plays, or `more` of the one that shows.
    fn read(&mut self, app: &AppHandle, turn: u64, more: bool) -> Result<(), Problem> {
        let state = app.state::<SiteState>();
        let shown = locked(&state.view).list.clone();
        let (from, before, until) = if more {
            let Some(list) = shown else {
                return Ok(());
            };
            let from = From::read(&list.uri).ok_or(Problem::Single)?;
            let until = list.read + site::STEP;
            (from, Some(list), until)
        } else {
            let now = self.ask(NOW).map_err(|problem| match problem {
                Problem::Own => Problem::Offline,
                other => other,
            })?;
            // Nothing plays: what showed stays.
            if now.trim().is_empty() {
                return Ok(());
            }
            let from = site::playing_from(&now).ok_or(Problem::Single)?;
            let before = shown.filter(|list| list.uri == from.uri());
            if let Some((uri, at, problem)) = &self.last {
                let there = problem.is_some() || before.is_some();
                if there && *uri == from.uri() && at.elapsed() < FRESH {
                    return problem.map_or(Ok(()), Err);
                }
            }
            let until = before.as_ref().map_or(0, |list| list.read);
            (from, before, until.max(site::STEP))
        };
        let about = match from.about().map(|path| self.ask(&path)) {
            Some(Ok(text)) => site::about(&text),
            Some(Err(problem @ (Problem::Busy | Problem::Locked | Problem::Over))) => {
                return Err(problem);
            }
            Some(Err(_)) | None => (None, None),
        };
        let mut list = List::new(&from, about);
        let mut goes_on = true;
        let mut same = before.as_ref().is_some_and(|old| old.is_still(&list));
        if !same {
            let page = self.page(&from, 0)?;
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
            if ends || !at_once {
                let list = Some(list.clone());
                if !show(app, turn, |view| view.list = list) {
                    return Ok(());
                }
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
    let over = problem == Some(Problem::Over);
    let said = reader.said.take();
    let said = said.filter(|_| problem == Some(Problem::Refused));
    let current = show(app, turn, |view| {
        view.loading = false;
        view.problem = problem;
        view.said = said;
        if over {
            view.link = Link::Off;
        }
        if over || matches!(problem, Some(Problem::Single | Problem::Own)) {
            view.list = None;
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
    let on = matches!(entered, Ok(true));
    show(app, turn, |view| {
        view.link = if on { Link::On } else { Link::Off };
    });
    if on {
        read(app, false);
    }
    entered.map(|_| ())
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
    if !spotify::keep(kept) {
        return Err("The Mac’s Keychain did not keep the key: you are not signed in.".into());
    }
    let saved = prefs::update(|prefs| {
        prefs.music_client = Some(client.to_owned());
        prefs.music_signed = Some(true);
    });
    if let Err(err) = saved {
        let _ = spotify::forget();
        return Err(err);
    }
    reader.may(&keys);
    Ok(true)
}

fn leave(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<SiteState>();
    let turn = state.turn.fetch_add(1, Ordering::AcqRel) + 1;
    let mut reader = locked(&state.reader);
    // Signing in again by now: the key there is of that one.
    if state.turn.load(Ordering::Acquire) != turn {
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
        Err(_) => {
            view.loading = false;
            if view.link == Link::Entering {
                view.link = Link::Off;
            }
        }
    });
    forgot
}

/// The address of the list that shows.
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

/// Signs out, or gives up on signing in: the key is taken out of the Keychain.
#[tauri::command]
pub async fn music_leave(app: AppHandle) -> Result<(), String> {
    beside(move || leave(&app)).await?
}

/// Reads the list that plays, or `more` of it.
#[tauri::command]
pub async fn music_list(app: AppHandle, more: bool) -> Result<(), String> {
    beside(move || read(&app, more)).await
}
