//! Cleanup's warnings (#312): a thread of its own looks once a minute at
//! what you want told, and never while nobody looks. When each is told is
//! cortex-core's (`cleanup/warn.rs`); the island shows it, with no sound.

use super::{change, CleanupState};
use crate::prefs::{self, IslandPrefs};
use cortex_core::cleanup::warn::{About, Choices, Seen, DISK_UNDER};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const EVERY: Duration = Duration::from_secs(60);
/// All the programs take longer to read: once in so many looks.
const PROGRAMS_EVERY: u32 = 5;

pub fn spawn(app: AppHandle) {
    // Nothing to look at there yet.
    if cfg!(windows) {
        return;
    }
    let started = std::thread::Builder::new()
        .name("cortex-cleanup".into())
        .spawn(move || {
            for turn in (0..PROGRAMS_EVERY).cycle() {
                std::thread::sleep(EVERY);
                if !crate::away::away_now() {
                    look(&app, turn == 0);
                }
            }
        });
    if let Err(err) = started {
        eprintln!("cortex: Cleanup will not tell by itself: {err}");
    }
}

fn look(app: &AppHandle, programs: bool) {
    let choices = Choices::from(&prefs::load());
    let one = super::one_look();
    let home = crate::hooks::home().ok().filter(|_| choices.disk);
    let disk = home.and_then(|home| super::disk_now(&home));
    #[cfg(target_os = "macos")]
    let memory = choices.memory.then(super::mac::memory_now).flatten();
    #[cfg(not(target_os = "macos"))]
    let memory: Option<cortex_core::cleanup::memory::Memory> = None;
    let before = {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        // With the warning, never after it: its line says them.
        inner.view.disk = disk.or(inner.view.disk);
        inner.view.memory = memory.or(inner.view.memory);
        inner.watch.on().clone()
    };
    let seen = Seen {
        pressure: memory.map(|memory| memory.pressure),
        free: disk.map(|disk| disk.free),
        left: None,
    };
    note(app, seen);
    drop(one);
    let now = app.state::<CleanupState>().lock().watch.on().clone();
    // The memory's line says which app takes the most; and what is left, whose.
    if now.memory && !before.memory || programs && (choices.left || now.memory) {
        super::look_at_programs(app);
    } else if before.any() || now.any() {
        change(app, |_| ());
    }
}

/// What was seen now, by what you chose; the next `change` shows what came of it.
pub(super) fn note(app: &AppHandle, seen: Seen) {
    let now = crate::state::now_ms();
    let told = {
        let state = app.state::<CleanupState>();
        let mut inner = state.lock();
        // Read with it held: a switch turned off meanwhile is not turned back.
        let choices = Choices::from(&prefs::load());
        let before = inner.watch.on().disk;
        inner.watch.look(&choices, seen, now);
        inner.watch.on().disk && !before
    };
    if told {
        disk_told(now);
    }
}

/// Once a day, Ferlo opened again in it or not.
fn disk_told(now: u64) {
    if let Err(err) = prefs::update(|prefs| prefs.disk_told = Some(now)) {
        eprintln!("cortex: the disk may be told of again today: {err}");
    }
}

/// You put one away.
#[tauri::command]
pub fn cleanup_warned(app: AppHandle, about: About) {
    let now = crate::state::now_ms();
    if about == About::Disk {
        disk_told(now);
    }
    app.state::<CleanupState>().lock().watch.done(about, now);
    change(&app, |_| ());
}

#[tauri::command]
pub fn cleanup_warn(app: AppHandle, about: About, enabled: bool) -> Result<(), String> {
    chosen(&app, |prefs| {
        *match about {
            About::Memory => &mut prefs.warn_memory,
            About::Disk => &mut prefs.warn_disk,
            About::Left => &mut prefs.warn_left,
        } = Some(enabled);
    })
}

#[tauri::command]
pub fn cleanup_warn_under(app: AppHandle, gb: u8) -> Result<(), String> {
    if !DISK_UNDER.contains(&gb) {
        return Err("Unknown choice.".into());
    }
    chosen(&app, |prefs| prefs.warn_disk_under = Some(gb))
}

/// What you turned off goes at once; the rest, at the next look.
fn chosen(
    app: &AppHandle,
    with: impl FnOnce(&mut cortex_core::prefs::Prefs),
) -> Result<(), String> {
    let prefs = prefs::update(with)?;
    prefs::emit(app, IslandPrefs::from(&prefs));
    note(app, Seen::default());
    change(app, |_| ());
    Ok(())
}
