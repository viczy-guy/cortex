//! Spotify on a Mac: what it tells by itself, through the system's own
//! notices between apps, and what is asked of it, through `osascript`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use cortex_core::music::{Playing, Track, APP};
use tauri_nspanel::objc2::rc::{autoreleasepool, Retained};
use tauri_nspanel::objc2::runtime::{AnyObject, NSObject};
use tauri_nspanel::objc2::{define_class, msg_send, sel, AnyThread, DefinedClass};
use tauri_nspanel::objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidTerminateApplicationNotification,
};
use tauri_nspanel::objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior, NSNumber,
    NSString,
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
            // SAFETY: a constant of AppKit's.
            let app = value(notice, unsafe { NSWorkspaceApplicationKey });
            let app = app.and_then(|app| app.downcast::<NSRunningApplication>().ok());
            let id = app.and_then(|app| app.bundleIdentifier());
            if id.is_some_and(|id| id.to_string() == app_id()) {
                let _ = self.ivars().send(Msg::Look);
            }
        }
    }
);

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
    let args: &[&str] = if window {
        &["-b", app_id()]
    } else {
        &["-g", "-j", "-b", app_id()]
    };
    crate::cleanup::output(Path::new("/usr/bin/open"), args, WAIT).is_some_and(|(ok, _)| ok)
}

/// As its own menu does.
pub fn quit() -> bool {
    autoreleasepool(|_| open_one().is_some_and(|app| app.terminate()))
}
