//! Spotify on a Mac: what it tells by itself, through the system's own
//! notices between apps, and what is asked of it, through `osascript`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cortex_core::music::{site::is_key, Playing, Track, APP};
use tauri_nspanel::objc2::rc::{autoreleasepool, Retained};
use tauri_nspanel::objc2::runtime::{AnyObject, NSObject};
use tauri_nspanel::objc2::{define_class, msg_send, sel, AnyThread, DefinedClass};
use tauri_nspanel::objc2_app_kit::{
    NSApplicationActivationOptions, NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceDidLaunchApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification, NSWorkspaceDidUnhideApplicationNotification,
};
use tauri_nspanel::objc2_foundation::{
    NSArray, NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior,
    NSNumber, NSString,
};

use super::Msg;

/// For what the system itself does.
const WAIT: Duration = Duration::from_secs(15);

/// Dev aid: a program in `osascript`'s place, and an app of its own in
/// Spotify's: checks with no Spotify and no question from the Mac.
fn stand_in() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("CORTEX_DEV_MUSIC").map(PathBuf::from)
    } else {
        None
    }
}

fn app_id() -> &'static str {
    stand_in().map_or(APP, |_| "com.ferlo.dev")
}

define_class!(
    // SAFETY: NSObject asks nothing of what is made from it, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "FerloMusicEar"]
    #[ivars = Sender<Msg>]
    struct Ear;

    impl Ear {
        #[unsafe(method(told:))]
        fn told(&self, notice: &NSNotification) {
            let _ = self.ivars().send(Msg::Told(playing(notice)));
        }

        #[unsafe(method(moved:))]
        fn moved(&self, notice: &NSNotification) {
            if of_spotify(notice).is_some() {
                let _ = self.ivars().send(Msg::Look);
            }
        }

        #[unsafe(method(front:))]
        fn front(&self, notice: &NSNotification) {
            match of_spotify(notice) {
                Some(app) => send_back(&app),
                None => now_in(notice),
            }
        }
    }
);

fn app_of(notice: &NSNotification) -> Option<Retained<NSRunningApplication>> {
    // SAFETY: a constant of AppKit's.
    let app = value(notice, unsafe { NSWorkspaceApplicationKey })?;
    app.downcast::<NSRunningApplication>().ok()
}

/// The app a notice is about, when it is Spotify.
fn of_spotify(notice: &NSNotification) -> Option<Retained<NSRunningApplication>> {
    let app = app_of(notice)?;
    let id = app.bundleIdentifier()?;
    (id.to_string() == app_id()).then_some(app)
}

/// How things were before a song was asked for: Spotify comes to the front
/// with each one, with no way to ask it not to.
#[derive(Clone, Copy)]
struct Before {
    hidden: bool,
    /// The app you were in.
    front: i32,
    until: Instant,
    /// It came, and was sent back.
    came: bool,
}

static BEFORE: Mutex<Option<Before>> = Mutex::new(None);

fn before() -> MutexGuard<'static, Option<Before>> {
    BEFORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// From now and for `long`, Spotify stays where it is; but in it, you stay in it.
pub fn hold(long: Duration) {
    let now = autoreleasepool(|_| {
        let it = open_one()?;
        // Open with no window in sight (closed, or on another desktop), it comes with one: it goes away again (#316).
        let unseen = shows_a_window(it.processIdentifier()) == Some(false);
        // In front with its window closed, it is not you who is in it; and
        // in front, it tells nothing when it comes: hidden first, it does.
        if it.isActive() && !it.isHidden() && unseen {
            it.hide();
        }
        // Just opened, it may be hidden and the one in front.
        let it = Some(it).filter(|it| it.isHidden() || !it.isActive() || unseen)?;
        let front = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        Some(Before {
            hidden: it.isHidden() || unseen,
            front: front.processIdentifier(),
            until: Instant::now() + long,
            came: false,
        })
    });
    *before() = now;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut NSArray;
}

/// Whether one of its windows is on the screen now (a floating one, as its
/// mini player, too), and not one of its bars; `None` when the system did not say.
fn shows_a_window(pid: i32) -> Option<bool> {
    // kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements.
    const ON_SCREEN: u32 = 1 | 16;
    // SAFETY: a "Copy" function: the array is ours, and a CFArray of
    // CFDictionary is an NSArray of NSDictionary.
    let all = unsafe { Retained::from_raw(CGWindowListCopyWindowInfo(ON_SCREEN, 0)) }?;
    let number = |window: &AnyObject, key: &str| -> f64 {
        let key = NSString::from_str(key);
        // SAFETY: each entry is an NSDictionary; what it holds is checked to be a number.
        let value: *mut AnyObject = unsafe { msg_send![window, objectForKey: &*key] };
        // SAFETY: from the dictionary, alive as long as it is.
        unsafe { value.as_ref() }
            .and_then(|value| value.downcast_ref::<NSNumber>())
            .map_or(0.0, NSNumber::doubleValue)
    };
    let bounds = |window: &AnyObject| -> f64 {
        let key = NSString::from_str("kCGWindowBounds");
        // SAFETY: as above; the bounds are an NSDictionary too.
        let value: *mut AnyObject = unsafe { msg_send![window, objectForKey: &*key] };
        unsafe { value.as_ref() }.map_or(0.0, |value| number(value, "Height"))
    };
    // Below the menu bar's level (24): the windows of an app, floating ones too.
    Some((0..all.count()).any(|at| {
        let window = all.objectAtIndex(at);
        number(&window, "kCGWindowOwnerPID") as i32 == pid
            && number(&window, "kCGWindowLayer") < 24.0
            && bounds(&window) > 100.0
    }))
}

/// What is held goes on for `long` from now; with none, it is let go.
pub fn hold_only(long: Option<Duration>) {
    let mut before = before();
    match (before.as_mut(), long) {
        (Some(held), Some(long)) if !held.came => held.until = Instant::now() + long,
        (Some(_), Some(_)) => {}
        _ => *before = None,
    }
}

/// You went to another app meanwhile: that is the one to go back to.
fn now_in(notice: &NSNotification) {
    let app = app_of(notice).filter(|app| app.isActive());
    if let (Some(app), Some(before)) = (app, before().as_mut()) {
        before.front = app.processIdentifier();
    }
}

/// Shown only to be hidden again: until when, at most, it is waited for.
static SHOWN_TO_HIDE: Mutex<Option<Instant>> = Mutex::new(None);

fn shown_to_hide() -> MutexGuard<'static, Option<Instant>> {
    SHOWN_TO_HIDE.lock().unwrap_or_else(|e| e.into_inner())
}

fn send_back(app: &NSRunningApplication) {
    let now = Instant::now();
    let hidden = app.isHidden();
    // However late it comes, and even when the song was not played.
    if !hidden && shown_to_hide().take().is_some_and(|until| now < until) {
        app.hide();
        return;
    }
    let held = before().as_mut().filter(|b| now < b.until).map(|before| {
        // It comes once; a moment later, it is you who opens it.
        if !before.came {
            before.came = true;
            before.until = before.until.min(now + Duration::from_secs(1));
        }
        *before
    });
    let Some(before) = held else {
        return;
    };
    if before.hidden && hidden {
        hide_again_if_shown(app.processIdentifier());
    } else if before.hidden {
        app.hide();
    }
    if before.front == app.processIdentifier() {
        return;
    }
    let front = NSRunningApplication::runningApplicationWithProcessIdentifier(before.front);
    if let Some(front) = front {
        // At once: the Mac does not even change to the space Spotify is in.
        front.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// Whether one is already looking: Spotify comes twice for one song.
static LOOKING: AtomicBool = AtomicBool::new(false);

/// Hidden already, it may show its window all the same, and the Mac hides
/// no app twice: shown first, it is hidden once it says so (#316). Only
/// when its window does come: showing it would bring it.
fn hide_again_if_shown(pid: i32) {
    if LOOKING.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        // As long as it is held, for a song it had to stay out of sight
        // for: after, it is you who opens it.
        let held = |b: &Option<Before>| b.is_some_and(|b| b.hidden && Instant::now() < b.until);
        while held(&before()) {
            if shows_a_window(pid) == Some(true) {
                autoreleasepool(|_| {
                    // Kept until it is asked: the hold cannot end in between.
                    let before = before();
                    if !held(&before) {
                        return;
                    }
                    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
                    let mut shown = shown_to_hide();
                    let now = Instant::now();
                    let unheard = shown.is_none_or(|until| now >= until);
                    if unheard && app.is_some_and(|app| app.isHidden() && app.unhide()) {
                        *shown = Some(now + WAIT);
                    }
                });
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        LOOKING.store(false, Ordering::Release);
    });
}

fn value(notice: &NSNotification, key: &NSString) -> Option<Retained<AnyObject>> {
    notice.userInfo()?.objectForKey(key)
}

fn playing(notice: &NSNotification) -> Playing {
    let text = |key: &str| {
        value(notice, &NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .map(|text| text.to_string())
            .unwrap_or_default()
    };
    let number = |key: &str| {
        value(notice, &NSString::from_str(key))
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .map_or(0.0, |number| number.doubleValue())
    };
    let track = Track::new(
        &text("Track ID"),
        &text("Name"),
        &text("Artist"),
        &text("Album"),
        number("Duration").clamp(0.0, 86_400_000.0) as u64,
    );
    Playing::told(
        &text("Player State"),
        track,
        number("Playback Position"),
        crate::state::now_ms(),
    )
}

/// Hears Spotify from now on, on the main thread. It tells at once: an app
/// with no window in front would hear only once it has one.
pub fn listen(to: Sender<Msg>) {
    let this = Ear::alloc().set_ivars(to);
    // SAFETY: `NSObject`'s own `init`.
    let ear: Retained<Ear> = unsafe { msg_send![super(this), init] };
    let name = NSString::from_str(&format!("{}.PlaybackStateChanged", app_id()));
    // SAFETY: both methods take the one notice; the ear lives as long as Ferlo.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter()
            .addObserver_selector_name_object_suspensionBehavior(
                &ear,
                sel!(told:),
                Some(&name),
                None,
                NSNotificationSuspensionBehavior::DeliverImmediately,
            );
        for name in [
            NSWorkspaceDidLaunchApplicationNotification,
            NSWorkspaceDidTerminateApplicationNotification,
        ] {
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(&ear, sel!(moved:), Some(name), None);
        }
        for name in [
            NSWorkspaceDidActivateApplicationNotification,
            NSWorkspaceDidUnhideApplicationNotification,
        ] {
            NSWorkspace::sharedWorkspace()
                .notificationCenter()
                .addObserver_selector_name_object(&ear, sel!(front:), Some(name), None);
        }
    }
    std::mem::forget(ear);
}

pub fn installed() -> bool {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(app_id()))
            .is_some()
    })
}

fn open_one() -> Option<Retained<NSRunningApplication>> {
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(app_id()))
        .firstObject()
}

pub fn running() -> bool {
    autoreleasepool(|_| open_one().is_some())
}

/// What it and its helpers use.
pub fn bytes() -> Option<u64> {
    let bundle = autoreleasepool(|_| Some(open_one()?.bundleURL()?.path()?.to_string()))?;
    Some(crate::cleanup::memory_of(&bundle)).filter(|bytes| *bytes > 0)
}

/// What a script answered; `None` when it did not work.
pub fn tell(script: &str, wait: Duration) -> Option<String> {
    let program = stand_in().unwrap_or_else(|| PathBuf::from("/usr/bin/osascript"));
    let (ok, text) = crate::cleanup::output(&program, &["-e", script], wait)?;
    ok.then_some(text)
}

/// `window`: in front, as a click in the Dock; else with nothing shown.
pub fn open(window: bool) -> bool {
    *before() = None;
    *shown_to_hide() = None;
    let args: &[&str] = if window {
        &["-b", app_id()]
    } else {
        &["-g", "-j", "-b", app_id()]
    };
    crate::cleanup::output(Path::new("/usr/bin/open"), args, WAIT).is_some_and(|(ok, _)| ok)
}

/// One of its own addresses, in its window.
pub fn show(uri: &str) {
    *before() = None;
    *shown_to_hide() = None;
    crate::cleanup::output(Path::new("/usr/bin/open"), &["-b", app_id(), uri], WAIT);
}

/// As its own menu does.
pub fn quit() -> bool {
    autoreleasepool(|_| open_one().is_some_and(|app| app.terminate()))
}

pub fn random() -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    let from = std::fs::File::open("/dev/urandom");
    from.ok()?.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

// Part of every Mac's own library.
extern "C" {
    fn CC_SHA256(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let len = u32::try_from(data.len()).ok()?;
    let mut out = [0; 32];
    // SAFETY: it reads `len` bytes of `data` and writes the 32 of `out`.
    unsafe { CC_SHA256(data.as_ptr(), len, out.as_mut_ptr()) };
    Some(out)
}

/// The key's place in the Keychain; a build under development has its own.
const KEPT: &str = if cfg!(debug_assertions) {
    "com.ferlo.spotify.dev"
} else {
    "com.ferlo.spotify"
};
const WHOSE: &str = "ferlo";

/// Dev aid: a Keychain of its own, and not the login's.
fn keychain() -> Option<String> {
    cfg!(debug_assertions).then(|| std::env::var("CORTEX_DEV_MUSIC_KEYS").ok())?
}

/// The system's own program for the Keychain, as `gh` asks it. It may wait
/// for you: a locked Keychain asks for your password.
fn security(args: &[&str], input: Option<&str>) -> Option<(bool, String)> {
    let keychain = keychain().filter(|_| input.is_none());
    let mut args = args.to_vec();
    args.extend(keychain.as_deref());
    let program = Path::new("/usr/bin/security");
    let input = input.map(str::as_bytes);
    crate::cleanup::output_of(program, &args, input, Duration::from_secs(60))
}

pub fn keep(key: &str) -> bool {
    if !is_key(key) {
        return false;
    }
    let keychain = keychain().map_or(String::new(), |path| format!(" \"{path}\""));
    // By its input: other programs can see what is in a command.
    let line = format!("add-generic-password -U -s {KEPT} -a {WHOSE} -l \"Ferlo (Spotify)\" -w \"{key}\"{keychain}\n");
    security(&["-i"], Some(&line));
    // It ends well even when it could not.
    kept().as_deref() == Some(key)
}

pub fn kept() -> Option<String> {
    let (ok, text) = security(
        &["find-generic-password", "-s", KEPT, "-a", WHOSE, "-w"],
        None,
    )?;
    Some(text.trim().to_owned()).filter(|key| ok && is_key(key))
}

/// Whether it is there, even in a locked Keychain, which hands over nothing;
/// and when the Mac does not say.
pub fn is_kept() -> bool {
    let there = security(&["find-generic-password", "-s", KEPT, "-a", WHOSE], None);
    there.is_none_or(|(ok, _)| ok)
}

/// `false`: it is still there.
pub fn forget() -> bool {
    security(&["delete-generic-password", "-s", KEPT, "-a", WHOSE], None);
    !is_kept()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_is_the_one_the_standard_gives_as_example() {
        let hash = sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap();
        assert_eq!(
            cortex_core::music::site::letters(&hash),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
