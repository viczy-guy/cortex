//! The music (#314): the Spotify already on the Mac, on the island. Spotify
//! tells by itself when a song changes; one thread does everything asked of
//! it, in order. The Mac asks whether Ferlo may, only after your click:
//! nothing is read before that.

#[cfg_attr(target_os = "macos", path = "music/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "music/none.rs")]
mod spotify;

pub mod site;

use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use cortex_core::music::{
    read, script, small, Answer, Ask, Due, Player, Playing, Repeat, Said, Track,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::prefs::{self, IslandPrefs};
use crate::state::now_ms;

const EVENT: &str = "cortex://music";
/// An album's cover, at the middle size.
const MAX_COVER_BYTES: usize = 200 * 1024;
/// The small ones, of the songs in sight: asked for this many at a time, and
/// downloaded this many at once.
const MAX_SMALL_BYTES: usize = 40 * 1024;
const MAX_SMALL: usize = 24;
const AT_ONCE: usize = 6;
/// How long Spotify has to answer; the first time, you have to answer the Mac.
const ANSWER_SECS: u64 = 10;
const FIRST_ANSWER_SECS: u64 = 120;
/// Asked for a song, Spotify comes to the front a moment after it answers.
const HELD_FOR: Duration = Duration::from_secs(3);
/// How long it has to open and play.
const OPENING_TRIES: u32 = 30;
const OPENING_EVERY: Duration = Duration::from_millis(700);

/// Whether the Mac lets Ferlo ask things of Spotify.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Access {
    Allowed,
    /// It would ask you first.
    #[default]
    Ask,
    /// It is asking you now.
    Asking,
    Denied,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MusicView {
    /// Spotify is on this Mac.
    installed: bool,
    running: bool,
    access: Access,
    /// The last thing asked of it had no answer.
    silent: bool,
    /// You pressed play with it closed: on its way.
    opening: bool,
    now: Playing,
    volume: Option<u8>,
    shuffle: Option<bool>,
    repeat: Repeat,
    cover: Option<String>,
    /// Where the cover shown, or on its way, is from.
    #[serde(skip)]
    cover_url: Option<String>,
    /// The song it was looked for, and the one it is of, once it came or there is none.
    #[serde(skip)]
    cover_for: Option<String>,
    cover_of: Option<String>,
    played: Vec<Track>,
    /// Of those, the ones a skip went over (#316).
    skipped: Vec<String>,
    /// The memory it takes; measured when Music opens.
    bytes: Option<u64>,
}

/// What the thread hears.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Msg {
    Told(Playing),
    Ask(Ask),
    /// Read it all again: Music opened, or Spotify itself opened or closed.
    Look,
    /// "Allow": the Mac asks you.
    Allow,
    Open,
    Quit,
}

#[derive(Default)]
pub struct MusicState {
    view: Mutex<MusicView>,
    to: Mutex<Option<Sender<Msg>>>,
}

impl MusicState {
    fn view(&self) -> MutexGuard<'_, MusicView> {
        self.view.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn say(&self, msg: Msg) {
        let to = self.to.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(to) = to.as_ref() {
            let _ = to.send(msg);
        }
    }
}

fn change(app: &AppHandle, with: impl FnOnce(&mut MusicView)) {
    let view = {
        let state = app.state::<MusicState>();
        let mut view = state.view();
        with(&mut view);
        view.clone()
    };
    let _ = app.emit(EVENT, view);
}

/// On the main thread: the system tells there.
pub fn spawn(app: &AppHandle) {
    if !spotify::installed() {
        return;
    }
    let (to, from) = channel();
    spotify::listen(to.clone());
    app.state::<MusicState>().view().installed = true;
    site::start(app);
    *app.state::<MusicState>()
        .to
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(to);
    let app = app.clone();
    let started = std::thread::Builder::new()
        .name("cortex-music".into())
        .spawn(move || Deck::new(app).run(&from));
    if let Err(err) = started {
        eprintln!("cortex: the music will not show: {err}");
    }
}

struct Deck {
    app: AppHandle,
    player: Player,
    /// The volume as last asked: Spotify answers one less.
    asked_volume: Option<u8>,
    /// The last song whose cover was asked for.
    cover_of: Option<String>,
    /// The song to repeat ended before Ferlo took it back.
    slipped: bool,
}

impl Deck {
    fn new(app: AppHandle) -> Self {
        Self {
            app,
            player: Player::default(),
            asked_volume: None,
            cover_of: None,
            slipped: false,
        }
    }

    fn run(mut self, from: &Receiver<Msg>) {
        let version = self.app.package_info().version.to_string();
        if prefs::load().music_allowed == Some(version) {
            self.app.state::<MusicState>().view().access = Access::Allowed;
        }
        self.look();
        loop {
            let closes = prefs::load().music_closes == Some(true);
            let heard = match self.player.wait(now_ms(), closes) {
                Some(ms) => from.recv_timeout(Duration::from_millis(ms)),
                None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match heard {
                Ok(msg) => self.hear(msg),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(due) = self.player.due(now_ms(), closes) {
                        let worked = match due {
                            Due::Again => {
                                matches!(self.ask(Some(&Ask::Again)), Said::Answer(_))
                            }
                            Due::Close => self.still_paused() && spotify::quit(),
                        };
                        self.player.settled(due, worked);
                        self.show(|_| ());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.bring_back();
        }
    }

    /// Asked of Spotify itself before it is closed, when the Mac already lets
    /// it: what it told may be old, or another app's word.
    fn still_paused(&mut self) -> bool {
        if self.access() != Access::Allowed {
            return true;
        }
        matches!(self.ask(None), Said::Answer(answer) if !answer.playing.playing)
    }

    /// The song to repeat, gone on to the next one: however Ferlo learned it,
    /// told by Spotify or in the answer to something asked meanwhile.
    fn bring_back(&mut self) {
        if std::mem::take(&mut self.slipped) && self.access() == Access::Allowed {
            let back = Ask::Previous;
            // Its own doing: not a song that ended, too.
            self.player.asked(&back, now_ms());
            self.ask(Some(&back));
            self.slipped = false;
            self.show(|_| ());
        }
    }

    fn hear(&mut self, msg: Msg) {
        let shown = prefs::load().music != Some(false);
        match msg {
            // The songs it skipped on its way to the one you asked for.
            Msg::Told(playing) if self.player.is_past(&playing) => {}
            Msg::Told(playing) if shown => {
                self.slipped |= self.player.hear(playing, now_ms());
                self.bring_back();
                // Its last words may come after it closed.
                let running = spotify::running();
                self.show(|view| view.running = running);
                self.cover();
            }
            Msg::Told(_) => {}
            Msg::Look => self.look(),
            Msg::Allow => {
                self.first();
                self.ask(None);
                self.look();
            }
            Msg::Open => {
                spotify::open(true);
                self.look();
            }
            Msg::Quit => {
                spotify::quit();
            }
            Msg::Ask(ask) => self.do_it(&ask),
        }
    }

    fn access(&self) -> Access {
        self.app.state::<MusicState>().view().access
    }

    /// The Mac is about to ask you, when it never did.
    fn first(&self) {
        if self.access() == Access::Ask {
            self.show(|view| view.access = Access::Asking);
        }
    }

    fn do_it(&mut self, ask: &Ask) {
        if !spotify::running() {
            match ask {
                // Closed, it opens, with what it had on.
                Ask::Play => self.open_and_play(),
                _ => self.look(),
            }
            return;
        }
        self.first();
        self.player.asked(ask, now_ms());
        if let Ask::Volume { level } = ask {
            self.asked_volume = Some((*level).min(100));
        }
        let song = matches!(ask, Ask::Track { .. });
        if song {
            // Until it answers: the Mac may have to ask you first.
            spotify::hold(Duration::from_secs(FIRST_ANSWER_SECS));
        }
        // As you saw them when you clicked: the site may tell another order once it is there.
        let over = match ask {
            Ask::Skip { to, past, .. } => site::passed(&self.app, to, *past),
            _ => Vec::new(),
        };
        let said = self.ask(Some(ask));
        if let (Ask::Skip { to, by, .. }, Said::Answer(answer)) = (ask, &said) {
            // Counted on another order than the one shown: which it went over is not known.
            let same = over.len() + 1 == usize::from(*by);
            if same && answer.playing.track.as_ref().is_some_and(|on| on.id == *to) {
                self.player.skipped_over(to, over);
            }
        }
        if song {
            spotify::hold_only(matches!(said, Said::Answer(_)).then_some(HELD_FOR));
        }
        if matches!(ask, Ask::Repeat { .. }) && !matches!(said, Said::Answer(_)) {
            self.player.settled(Due::Again, false);
        }
        self.show(|_| ());
        self.cover();
    }

    fn open_and_play(&mut self) {
        self.show(|view| view.opening = true);
        let window = prefs::load().music_window == Some(true);
        if spotify::open(window) {
            self.first();
            for _ in 0..OPENING_TRIES {
                std::thread::sleep(OPENING_EVERY);
                match self.ask(Some(&Ask::Play)) {
                    Said::Answer(answer) if answer.playing.playing => break,
                    // Not there yet, or it has not found what it had on.
                    Said::Answer(_) | Said::Closed => {}
                    Said::Refused | Said::Nothing => break,
                }
            }
        }
        self.app.state::<MusicState>().view().opening = false;
        self.look();
    }

    /// Asks, and takes what it answered.
    fn ask(&mut self, ask: Option<&Ask>) -> Said {
        let before = self.access();
        let secs = match before {
            Access::Allowed | Access::Denied => ANSWER_SECS,
            Access::Ask | Access::Asking => FIRST_ANSWER_SECS,
        };
        let Some(script) = script(ask, secs) else {
            return Said::Nothing;
        };
        let wait = Duration::from_secs(secs + 5 + ask.map_or(0, Ask::takes));
        let said = spotify::tell(&script, wait).map_or(Said::Nothing, |t| read(&t, now_ms()));
        let access = match said {
            Said::Answer(_) => Access::Allowed,
            Said::Refused => Access::Denied,
            Said::Closed | Said::Nothing if before == Access::Asking => Access::Ask,
            Said::Closed | Said::Nothing => before,
        };
        if access != before {
            self.keep(access);
        }
        {
            let state = self.app.state::<MusicState>();
            let mut view = state.view();
            view.access = access;
            view.silent = said == Said::Nothing && ask.is_some();
        }
        if let Said::Answer(answer) = &said {
            if let Some(ask) = ask {
                self.player.done(ask, now_ms());
            }
            self.take(answer.clone());
        }
        said
    }

    /// What the Mac lets, for the next time Ferlo opens: for this version, for
    /// it may ask again about another.
    fn keep(&self, access: Access) {
        let version = self.app.package_info().version.to_string();
        let allowed = (access == Access::Allowed).then_some(version);
        if prefs::load().music_allowed != allowed {
            // Not kept: your first click is what finds out, again.
            let _ = prefs::update(|prefs| prefs.music_allowed = allowed);
        }
    }

    fn take(&mut self, answer: Answer) {
        self.slipped |= self.player.hear(answer.playing, now_ms());
        let near = |asked: &u8| asked.abs_diff(answer.volume) <= 1;
        let volume = self.asked_volume.filter(near).unwrap_or(answer.volume);
        let repeat = match (self.player.repeats_one(), answer.repeating) {
            (true, _) => Repeat::One,
            (false, true) => Repeat::List,
            (false, false) => Repeat::Off,
        };
        {
            let state = self.app.state::<MusicState>();
            let mut view = state.view();
            view.volume = Some(volume);
            view.shuffle = Some(answer.shuffling);
            view.repeat = repeat;
        }
        self.fetch(answer.cover);
    }

    /// All of it again: nothing is asked of a closed Spotify, nor before you allowed it.
    fn look(&mut self) {
        let shown = prefs::load().music != Some(false);
        let running = shown && spotify::running();
        // Refused, asking again opens no question: you may have changed it.
        if running && matches!(self.access(), Access::Allowed | Access::Denied) {
            self.ask(None);
        } else if !running {
            self.player.hear(Playing::default(), now_ms());
        }
        self.show(|view| {
            view.running = running;
            if !running {
                view.silent = false;
                view.bytes = None;
            }
        });
    }

    fn show(&self, with: impl FnOnce(&mut MusicView)) {
        let now = self.player.now().clone();
        let played = self.player.played().to_vec();
        let skipped = self.player.skipped().to_vec();
        let one = self.player.repeats_one();
        change(&self.app, |view| {
            view.now = now;
            view.played = played;
            view.skipped = skipped;
            if one {
                view.repeat = Repeat::One;
            } else if view.repeat == Repeat::One {
                view.repeat = Repeat::Off;
            }
            with(view);
        });
    }

    /// A new song's cover: read from Spotify only when the Mac already lets it.
    fn cover(&mut self) {
        let on = self
            .player
            .now()
            .track
            .as_ref()
            .map(|track| track.id.clone());
        if on.is_some() && on != self.cover_of && self.access() == Access::Allowed {
            self.ask(None);
            self.show(|_| ());
        }
    }

    /// Downloads it beside, so nothing you ask waits for it.
    fn fetch(&mut self, url: Option<String>) {
        let on = self.player.now().track.as_ref();
        self.cover_of = on.map(|track| track.id.clone());
        {
            let state = self.app.state::<MusicState>();
            let mut view = state.view();
            view.cover_for.clone_from(&self.cover_of);
            // The next song of the same album.
            if view.cover_url == url {
                if url.is_none() || view.cover.is_some() {
                    view.cover_of.clone_from(&self.cover_of);
                }
                return;
            }
            view.cover = None;
            view.cover_of = None;
            view.cover_url.clone_from(&url);
            if url.is_none() {
                view.cover_of.clone_from(&self.cover_of);
            }
        }
        let Some(url) = url else {
            return;
        };
        let app = self.app.clone();
        std::thread::spawn(move || {
            let cover = crate::photos::picture(&url, MAX_COVER_BYTES);
            change(&app, |view| {
                if view.cover_url.as_ref() == Some(&url) {
                    // Not there now: asked for again with the next song.
                    if cover.is_none() {
                        view.cover_url = None;
                    }
                    view.cover = cover;
                    view.cover_of.clone_from(&view.cover_for);
                }
            });
        });
    }
}

/// What played lately, the newest first.
fn played(app: &AppHandle) -> Vec<Track> {
    app.state::<MusicState>().view().played.clone()
}

/// The covers of songs in sight, from Spotify's pictures server only, in the
/// order asked; none for one that did not come.
#[tauri::command]
pub async fn music_covers(urls: Vec<String>) -> Result<Vec<Option<String>>, String> {
    if urls.len() > MAX_SMALL {
        return Err("Too many covers at once.".into());
    }
    let all = move || {
        let mut covers = vec![None; urls.len()];
        for (urls, covers) in urls.chunks(AT_ONCE).zip(covers.chunks_mut(AT_ONCE)) {
            std::thread::scope(|scope| {
                for (url, cover) in urls.iter().zip(covers) {
                    scope.spawn(move || {
                        *cover = small(url)
                            .and_then(|url| crate::photos::picture(&url, MAX_SMALL_BYTES));
                    });
                }
            });
        }
        covers
    };
    let done = tauri::async_runtime::spawn_blocking(all).await;
    done.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn music_view(app: AppHandle) -> MusicView {
    app.state::<MusicState>().view().clone()
}

/// Music opened: all of it is read again, and how much memory Spotify takes.
#[tauri::command]
pub async fn music_look(app: AppHandle) -> Result<(), String> {
    app.state::<MusicState>().say(Msg::Look);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = spotify::bytes();
        change(&app, |view| view.bytes = bytes);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn music_do(app: AppHandle, ask: Ask) {
    if matches!(ask, Ask::Skip { .. }) {
        // Counted again first, which asks the site.
        std::thread::spawn(move || {
            if let Some(ask) = site::counted(&app, ask) {
                app.state::<MusicState>().say(Msg::Ask(ask));
            }
        });
        return;
    }
    app.state::<MusicState>().say(Msg::Ask(ask));
}

/// Spotify itself: "open" its window, "quit" it, or "allow" Ferlo to ask
/// things of it (the Mac asks you; denied before, its settings open); the
/// "list" that shows, opened in it; and the "site" where an app of yours is made.
#[tauri::command]
pub fn music_app(app: AppHandle, what: String) -> Result<(), String> {
    let state = app.state::<MusicState>();
    let denied = state.view().access == Access::Denied;
    state.say(match what.as_str() {
        "open" => Msg::Open,
        "quit" => Msg::Quit,
        "allow" if denied => {
            return crate::github::open_in_browser(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation",
            );
        }
        "allow" => Msg::Allow,
        "list" => {
            if let Some(uri) = site::shown(&app) {
                std::thread::spawn(move || spotify::show(&uri));
            }
            return Ok(());
        }
        "site" => {
            return crate::github::open_in_browser("https://developer.spotify.com/dashboard");
        }
        _ => return Err("Unknown choice.".into()),
    });
    Ok(())
}

/// What you choose: "shown" on the island, its "bars" on the closed one,
/// Spotify opened with its "window", or that it "closes" after ten minutes paused.
#[tauri::command]
pub fn music_set(app: AppHandle, what: String, on: bool) -> Result<(), String> {
    if !["shown", "bars", "window", "closes"].contains(&what.as_str()) {
        return Err("Unknown choice.".into());
    }
    let prefs = prefs::update(|prefs| {
        *match what.as_str() {
            "shown" => &mut prefs.music,
            "bars" => &mut prefs.music_bars,
            "window" => &mut prefs.music_window,
            _ => &mut prefs.music_closes,
        } = Some(on);
    })?;
    prefs::emit(&app, IslandPrefs::from(&prefs));
    app.state::<MusicState>().say(Msg::Look);
    Ok(())
}
