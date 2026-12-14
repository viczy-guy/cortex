//! The island's window: its size, where it sits on which screen, being
//! dragged, the camera cutout, and when it takes the keyboard.

use std::sync::Mutex;

use cortex_core::placement::{
    dragged, drags, is_position, island_origin, island_width, top_snap, Rect, CENTER,
};
use cortex_core::prefs::is_screen_name;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "macos")]
use crate::macos;
use crate::prefs;

/// Island width in logical points. Must match `.island--open` in
/// `src/island/base.css` and the window width in `tauri.conf.json`.
pub(crate) const ISLAND_WIDTH: f64 = 460.0;
/// Bounds for what the UI may ask in `island_fit`: the island dragged by its
/// grip (#221) as large as `MAX_OPEN`, plus the room a menu or the taller
/// terminal adds; the screen bounds it first.
pub(crate) const ISLAND_MIN_WIDTH: f64 = 40.0;
pub(crate) const ISLAND_MAX_WIDTH: f64 = cortex_core::placement::MAX_OPEN;
/// The window height in `tauri.conf.json`, until the UI asks for its own.
pub(crate) const ISLAND_START_HEIGHT: f64 = 50.0;
pub(crate) const ISLAND_MIN_HEIGHT: f64 = 6.0;
pub(crate) const ISLAND_MAX_HEIGHT: f64 = cortex_core::placement::MAX_OPEN + 200.0;

/// Pointer entered (`true`) or left (`false`) the island. Emitted on macOS,
/// where the web view gets no hover events in a window that is never key;
/// elsewhere the UI uses the DOM's own.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const HOVER_EVENT: &str = "cortex://hover";

/// The user clicked in another app while a card was waiting, or while the
/// island was pinned open (#173). Emitted on macOS, where the island is never
/// key and so never sees a blur; elsewhere the UI uses the window's own blur.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const OUTSIDE_CLICK_EVENT: &str = "cortex://outside-click";

pub(crate) const ISLAND_CUTOUT_EVENT: &str = "cortex://island-cutout";

/// Only macOS knows of a camera cutout.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Copy, PartialEq, serde::Serialize)]
pub(crate) struct IslandCutout {
    width: f64,
    height: f64,
}

pub(crate) struct IslandPlacement {
    pub(crate) position: String,
    pub(crate) screen: Option<String>,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) cutout: Option<IslandCutout>,
    /// Along its edge, 0 to 1 (#184); saved when a drag ends.
    pub(crate) offset: f64,
    /// Where a drag started, while one goes.
    pub(crate) drag_from: Option<f64>,
}

#[tauri::command]
pub(crate) fn island_cutout(app: AppHandle) -> Option<IslandCutout> {
    app.state::<Mutex<IslandPlacement>>()
        .lock()
        .expect("island placement lock")
        .cutout
}

/// Opened by a click, the island stays open until a click outside (#173).
pub(crate) static ISLAND_PINNED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The island was opened by a click, or folded again: macOS reports the
/// next click outside it only while it stays open.
#[tauri::command]
pub(crate) fn island_pin(pinned: bool) {
    ISLAND_PINNED.store(pinned, std::sync::atomic::Ordering::Release);
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn island_pinned() -> bool {
    ISLAND_PINNED.load(std::sync::atomic::Ordering::Acquire)
}

pub(crate) static ISLAND_KEYS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The island's box or terminal opened on your click (ADR 0006): the island
/// may take the keyboard, and takes it at once; closed, it gives it back. It
/// never takes it by itself.
#[tauri::command]
pub(crate) fn island_keys(app: AppHandle, on: bool) {
    ISLAND_KEYS.store(on, std::sync::atomic::Ordering::Release);
    #[cfg(target_os = "macos")]
    macos::island_keys(&app, on);
    #[cfg(not(target_os = "macos"))]
    if on {
        if let Some(island) = app.get_webview_window("island") {
            let _ = island.set_focus();
        }
    }
}

/// Asked by AppKit on every click on the island (see `macos.rs`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn island_takes_keys() -> bool {
    ISLAND_KEYS.load(std::sync::atomic::Ordering::Acquire)
}

/// Size the island to what it draws at the selected edge. The window is
/// never larger than its content, so no invisible area eats clicks.
#[tauri::command]
pub(crate) fn island_fit(app: AppHandle, width: f64, height: f64) {
    if width.is_finite() && height.is_finite() {
        let state = app.state::<Mutex<IslandPlacement>>();
        {
            let mut placement = state.lock().expect("island placement lock");
            placement.width = width.clamp(ISLAND_MIN_WIDTH, ISLAND_MAX_WIDTH);
            placement.height = height.clamp(ISLAND_MIN_HEIGHT, ISLAND_MAX_HEIGHT);
        }
        place_island(&app);
    }
}

#[derive(serde::Serialize)]
pub(crate) struct IslandScreen {
    name: String,
    primary: bool,
    width: u32,
    height: u32,
}

#[tauri::command]
pub(crate) fn island_screens(app: AppHandle) -> Result<Vec<IslandScreen>, String> {
    let primary = app.primary_monitor().map_err(|e| e.to_string())?;
    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    Ok(monitors
        .into_iter()
        .filter_map(|monitor| {
            let name = monitor.name().filter(|name| is_screen_name(name))?.clone();
            let primary = primary.as_ref().is_some_and(|primary| {
                primary.position() == monitor.position() && primary.name() == Some(&name)
            });
            let size = monitor.size().to_logical::<u32>(monitor.scale_factor());
            Some(IslandScreen {
                name,
                primary,
                width: size.width,
                height: size.height,
            })
        })
        .collect())
}

#[tauri::command]
pub(crate) fn island_set_position(app: AppHandle, position: String) -> Result<(), String> {
    if !is_position(&position) {
        return Err("Unknown island position.".into());
    }
    // Another edge starts in its middle (#184); the same one stays where it was dragged.
    set_island_placement(&app, |p| {
        if p.island_position.as_deref().unwrap_or("top") != position {
            p.island_offset = None;
        }
        p.island_position = Some(position);
    })
}

/// "Center" in Settings (#184).
#[tauri::command]
pub(crate) fn island_center(app: AppHandle) -> Result<(), String> {
    set_island_placement(&app, |p| p.island_offset = None)
}

/// A drag of the island along its edge (#184), in points from where it
/// started: "start", "move"s, then "end", which moves it there and saves it.
/// Rust moves the window, inside the screen; the bottom corners stay.
#[tauri::command]
pub(crate) fn island_drag(app: AppHandle, phase: String, dx: f64, dy: f64) -> Result<(), String> {
    let state = app.state::<Mutex<IslandPlacement>>();
    let (position, name, from, width, height) = {
        let mut placement = state.lock().expect("island placement lock");
        let from = match phase.as_str() {
            "start" => {
                placement.drag_from = drags(&placement.position).then_some(placement.offset);
                return Ok(());
            }
            "move" => placement.drag_from,
            "end" => placement.drag_from.take(),
            _ => return Err("Unknown drag phase.".into()),
        };
        // No drag going: none started, or the edge or the screen changed (`set_island_placement`).
        let Some(from) = from else {
            return Ok(());
        };
        (
            placement.position.clone(),
            placement.screen.clone(),
            from,
            placement.width,
            placement.height,
        )
    };
    let offset = match island_monitor(&app, name) {
        Some((screen, _, _)) if position == "top" => {
            #[cfg(target_os = "macos")]
            let notch = macos::camera_cutout(screen.x, screen.y, screen.width, screen.height)
                .map(|(width, _)| width);
            #[cfg(not(target_os = "macos"))]
            let notch = None;
            dragged(from, dx, screen.width, width, top_snap(notch, width))
        }
        Some((_, work, _)) => dragged(from, dy, work.height, height, 0.0),
        // Its screen went: it ends, and stays, where the last move took it.
        None if phase == "end" => state.lock().expect("island placement lock").offset,
        None => return Ok(()),
    };
    if phase == "end" {
        return set_island_placement(&app, |p| {
            p.island_offset = (offset != CENTER).then_some(offset);
        });
    }
    state.lock().expect("island placement lock").offset = offset;
    place_island(&app);
    Ok(())
}

#[tauri::command]
pub(crate) fn island_set_screen(app: AppHandle, screen: Option<String>) -> Result<(), String> {
    if let Some(name) = &screen {
        if !is_screen_name(name)
            || !app
                .available_monitors()
                .map_err(|e| e.to_string())?
                .iter()
                .any(|monitor| monitor.name() == Some(name))
        {
            return Err("Unknown screen.".into());
        }
    }
    set_island_placement(&app, |p| p.island_screen = screen)
}

pub(crate) fn set_island_placement(
    app: &AppHandle,
    change: impl FnOnce(&mut prefs::Prefs),
) -> Result<(), String> {
    let state = app.state::<Mutex<IslandPlacement>>();
    let island = {
        let mut placement = state.lock().expect("island placement lock");
        let island = prefs::IslandPrefs::from(&prefs::update(change)?);
        placement.position.clone_from(&island.position);
        placement.screen.clone_from(&island.screen);
        placement.offset = island.offset.unwrap_or(CENTER);
        placement.drag_from = None;
        island
    };
    prefs::emit(app, island);
    place_island(app);
    Ok(())
}

/// The island's screen, its work area (in points) and its scale: the one
/// picked, else the primary monitor.
pub(crate) fn island_monitor(app: &AppHandle, name: Option<String>) -> Option<(Rect, Rect, f64)> {
    let monitor = name
        .and_then(|name| {
            app.available_monitors()
                .ok()?
                .into_iter()
                .find(|m| m.name() == Some(&name))
        })
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let rect = |origin: tauri::PhysicalPosition<i32>, size: tauri::PhysicalSize<u32>| Rect {
        x: origin.x as f64 / scale,
        y: origin.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
    };
    Some((
        rect(*monitor.position(), *monitor.size()),
        rect(monitor.work_area().position, monitor.work_area().size),
        scale,
    ))
}

/// Fit the island at its chosen edge, falling back to the primary monitor.
pub(crate) fn place_island(app: &AppHandle) {
    let Some(window) = app.get_webview_window("island") else {
        return;
    };
    let state = app.state::<Mutex<IslandPlacement>>();
    let (position, name, width, height, offset) = {
        let placement = state.lock().expect("island placement lock");
        (
            placement.position.clone(),
            placement.screen.clone(),
            placement.width,
            placement.height,
            placement.offset,
        )
    };
    let Some((screen, work, scale)) = island_monitor(app, name) else {
        return;
    };
    #[cfg(not(target_os = "windows"))]
    let _ = scale;
    // Around the camera only in the middle (#184); elsewhere a plain pill.
    #[cfg(target_os = "macos")]
    let cutout = if position == "top" && offset == CENTER {
        macos::camera_cutout(screen.x, screen.y, screen.width, screen.height)
            .map(|(width, height)| IslandCutout { width, height })
    } else {
        None
    };
    #[cfg(not(target_os = "macos"))]
    let cutout = None;
    let cutout_changed = {
        let mut placement = state.lock().expect("island placement lock");
        std::mem::replace(&mut placement.cutout, cutout) != cutout
    };
    let width =
        island_width(width, cutout.map(|cutout| cutout.width), ISLAND_MAX_WIDTH).min(screen.width);
    let height = height.min(screen.height);
    let (x, y) = island_origin(&position, screen, work, width, height, offset);
    let size = tauri::LogicalSize::new(width, height);
    let origin = tauri::LogicalPosition::new(x, y);
    // Windows uses physical desktop coordinates and the old monitor's DPI
    // when converting a logical size immediately before a move.
    #[cfg(target_os = "windows")]
    let (origin, size) = (
        origin.to_physical::<i32>(scale),
        size.to_physical::<u32>(scale),
    );
    #[cfg(target_os = "windows")]
    let placed = set_bounds(&window, origin, size);
    #[cfg(not(target_os = "windows"))]
    let placed = false;
    if !placed {
        let _ = window.set_size(size);
        let _ = window.set_position(origin);
    }
    if cutout_changed {
        let _ = app.emit_to("island", ISLAND_CUTOUT_EVENT, cutout);
    }
}

/// Size and move the window in one step (#301): apart, Windows shows the
/// step between them, the island at its new size in its old place. The
/// island has no frame, so its outer size is the inner one Tauri would set.
#[cfg(target_os = "windows")]
fn set_bounds(
    window: &tauri::WebviewWindow,
    origin: tauri::PhysicalPosition<i32>,
    size: tauri::PhysicalSize<u32>,
) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowPos(
            hwnd: *mut std::ffi::c_void,
            after: *mut std::ffi::c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
    }
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    let (Ok(hwnd), Ok(width), Ok(height)) = (
        window.hwnd(),
        i32::try_from(size.width),
        i32::try_from(size.height),
    ) else {
        return false;
    };
    // SAFETY: the island's own live window handle; no other pointer.
    unsafe {
        SetWindowPos(
            hwnd.0,
            std::ptr::null_mut(),
            origin.x,
            origin.y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        ) != 0
    }
}
