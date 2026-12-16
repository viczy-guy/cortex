//! The windows besides the island: Settings, the opening (splash) and What's
//! new, and when the island first shows.

use tauri::{AppHandle, Emitter, Manager};

use crate::{language, prefs, state, updates};
#[cfg(target_os = "macos")]
use crate::{macos, server};

/// The places Settings can be opened at, besides where it was left: the mini
/// reviewer's block (#86), from the box's "Adjust…", the suggestion box in
/// About (#250), from the menu-bar item, and the Overview and Personalization,
/// from the island's first steps (#264).
/// "problem": a suggestion with the failed update written in it (#265);
/// "crash": with when and where Ferlo stopped by itself (#305); any
/// page's name opens that page (What's new's "See where it is", #265).
pub(crate) const SETTINGS_PLACES: [&str; 13] = [
    "reviewer",
    "suggestion",
    "problem",
    "crash",
    "overview",
    "agents",
    "skills",
    "island",
    "look",
    "notices",
    "github",
    "general",
    "about",
];
/// An open Settings window hears where to go.
pub(crate) const SETTINGS_AT_EVENT: &str = "cortex://settings-at";
/// The island hears which tab to open on (#265).
pub(crate) const ISLAND_SHOW_EVENT: &str = "cortex://island-show";

/// What's new's "See where it is" on one of the island's features (#265):
/// the island opens on its tab, as a click on it would.
#[tauri::command]
pub(crate) fn island_show(app: AppHandle, tab: String) -> Result<(), String> {
    if !cortex_core::prefs::ISLAND_TABS.contains(&tab.as_str()) {
        return Err("Unknown tab.".into());
    }
    // An event with nobody to hear it is no error: What's new would close for nothing.
    if app.get_webview_window("island").is_none() {
        return Err("No island.".into());
    }
    app.emit_to("island", ISLAND_SHOW_EVENT, tab)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn open_settings(app: AppHandle, at: Option<String>) -> Result<(), String> {
    if at
        .as_deref()
        .is_some_and(|at| !SETTINGS_PLACES.contains(&at))
    {
        return Err("Unknown place.".into());
    }
    let open = app.get_webview_window("settings").is_some();
    show_settings(app.clone(), at.as_deref()).await?;
    if let Some(at) = at.filter(|_| open) {
        let _ = app.emit_to("settings", SETTINGS_AT_EVENT, at);
    }
    Ok(())
}

/// Another language (#154): what Rust draws follows; the webviews hear it
/// through the island preferences.
pub fn show_language(app: &AppHandle, lang: &str) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.set_title(language::settings_title(lang));
    }
    #[cfg(target_os = "macos")]
    macos::set_menu_bar_language(app, lang);
}

/// Open (or bring forward) the Settings window. Async on purpose: creating a
/// window from a sync command deadlocks on Windows.
pub(crate) async fn show_settings(app: AppHandle, at: Option<&str>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("settings") {
        window.unminimize().map_err(|e| e.to_string())?;
        window.show().map_err(|e| e.to_string())?;
        return window.set_focus().map_err(|e| e.to_string());
    }
    // A background (accessory) app cannot bring a window in front of the app
    // the user is working in. Cortex is a regular app — Dock icon, Cmd-Tab —
    // for as long as Settings is open, and goes back to the background after.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);

    let builder = tauri::WebviewWindowBuilder::new(
        &app,
        "settings",
        tauri::WebviewUrl::App(
            match at {
                Some(at) => format!("settings.html?at={at}"),
                None => "settings.html".to_owned(),
            }
            .into(),
        ),
    )
    .title(language::settings_title(language::current(&prefs::load())))
    // A 220-point sidebar beside a 680-point page (#244).
    .inner_size(880.0, 640.0)
    .min_inner_size(720.0, 500.0)
    .resizable(true)
    .center()
    .focused(true);
    // The three buttons over the sidebar's glass, with no title bar of their
    // own: the page's top strips drag the window (`data-tauri-drag-region`).
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);
    let window = builder.build().map_err(|e| e.to_string())?;

    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
        });
    }

    window.set_focus().map_err(|e| e.to_string())
}

/// Started by a recovery a few minutes ago: no opening screen, and no
/// second recovery, so a WebKit that cannot draw at all never loops.
pub(crate) fn recovered_recently() -> bool {
    cortex_core::recovery::recovered_recently(std::env::args(), state::now_ms() / 1000)
}

/// One check at a time, however often the user opens the app.
#[cfg(target_os = "macos")]
pub(crate) static CHECKING_ISLAND: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// After `delay`, start over if WebKit no longer draws the island (#115).
/// Only refusals count: while the GPU process hangs, a snapshot just waits,
/// and WebKit refuses one only once it gave up on that process. Up to three
/// tries, 15 s apart; two refusals restart. A slow snapshot (a busy system)
/// or one not taken (a hidden island) never does. Waiting cards are dropped
/// by the restart; their agents fall back to asking in the terminal, as when
/// Cortex is not running.
#[cfg(target_os = "macos")]
pub(crate) fn check_island(app: AppHandle, delay: std::time::Duration) {
    check_island_unless(app, delay, |_| false);
}

/// Somebody is back (awake, unlocked, at the mouse): a GPU process lost in the
/// meantime leaves the island empty (#305). Not started over while something
/// of the island's runs (a conversation, the Terminal): it would end with it,
/// and the next return looks again.
#[cfg(target_os = "macos")]
pub(crate) fn check_island_on_return(app: AppHandle) {
    check_island_unless(app, std::time::Duration::from_secs(5), |app| {
        !app.state::<crate::requests::RequestsState>()
            .live()
            .is_empty()
            || !crate::terminal::shells(app).is_empty()
    });
}

#[cfg(target_os = "macos")]
fn check_island_unless(
    app: AppHandle,
    delay: std::time::Duration,
    at_work: fn(&AppHandle) -> bool,
) {
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    if CHECKING_ISLAND.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(delay).await;
        let mut refused = 0;
        for attempt in 0..3 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
            match tokio::time::timeout(Duration::from_secs(5), macos::island_draws(&app)).await {
                // Drawn, or not asked (hidden): nothing to fix.
                Ok(Ok(true)) | Ok(Err(_)) => break,
                Ok(Ok(false)) => refused += 1,
                Err(_) => {}
            }
            if refused == 2 {
                break;
            }
        }
        CHECKING_ISLAND.store(false, Ordering::Release);
        if refused < 2 {
            return;
        }
        if recovered_recently() {
            eprintln!("cortex: the island is still not drawn after a restart");
            return;
        }
        if app.state::<updates::UpdateState>().installing() {
            return;
        }
        if at_work(&app) {
            eprintln!("cortex: the island is not drawn; left as it is, with work of its own going");
            return;
        }
        eprintln!("cortex: WebKit stopped drawing the island; restarting");
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            // An install may have started since the look above.
            if handle.state::<updates::UpdateState>().installing() {
                return;
            }
            let mut env = handle.env();
            let prefix = cortex_core::recovery::RECOVERED_ARG_PREFIX;
            env.args_os
                .retain(|arg| !arg.to_string_lossy().starts_with(prefix));
            env.args_os
                .push(cortex_core::recovery::recovered_arg(state::now_ms() / 1000).into());
            server::release_endpoint();
            handle.cleanup_before_exit();
            tauri::process::restart(&env);
        });
    });
}

/// Open Settings at a place (`SETTINGS_PLACES`), from Rust, outside a command:
/// the menu bar's "Send a suggestion…", and the dev aid.
#[cfg(any(target_os = "macos", debug_assertions))]
pub(crate) fn spawn_open_settings_at(app: AppHandle, at: &str) {
    let at = Some(at.to_owned());
    tauri::async_runtime::spawn(async move {
        if let Err(err) = open_settings(app, at).await {
            eprintln!("cortex: settings window failed: {err}");
        }
    });
}

/// Open Settings from Rust, outside a command.
#[cfg(any(target_os = "macos", debug_assertions))]
pub(crate) fn spawn_open_settings(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        if let Err(err) = show_settings(app, None).await {
            eprintln!("cortex: settings window failed: {err}");
        }
    });
}

/// `landed`: the opening's own way out ran (the assembly shrank toward the
/// island, or the arrival's car drove off: #192, #265), and the island
/// lands; any other screen just goes.
#[tauri::command]
pub(crate) fn splash_done(app: AppHandle, landed: Option<bool>) {
    LANDED.store(landed == Some(true), std::sync::atomic::Ordering::Release);
    close_splash(&app);
}

/// The opening's page drew and waits for a click, a minute at most (#192):
/// the fallback moves past the page's own time (the animation, the minute
/// and the way out: under 70 s).
#[tauri::command]
pub(crate) fn splash_waits(app: AppHandle) {
    let turn = SPLASH_TURN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    close_splash_after(app, turn, OPENING_WAIT_SECS + 30);
}

/// What's new (#180): the update screen, or the one Settings opens, grows
/// to the `height` its page needs and stays until its own buttons, and the
/// island stops waiting for it.
#[tauri::command]
pub(crate) fn splash_news(app: AppHandle, height: f64) -> Result<(), String> {
    keep_splash();
    let window = app
        .get_webview_window("splash")
        .ok_or("opening screen not found")?;
    // Before what can fail: nobody else closes this screen from here on.
    reveal_island(&app);
    let mut height = if height.is_finite() {
        height.clamp(NEWS_MIN_HEIGHT, NEWS_HEIGHT)
    } else {
        NEWS_HEIGHT
    };
    let mut width = NEWS_WIDTH;
    if let Ok(Some(monitor)) = window.current_monitor() {
        // A screen too small (one in portrait) keeps the X and the buttons in sight.
        let room = monitor
            .work_area()
            .size
            .to_logical::<f64>(monitor.scale_factor());
        height = height.min((room.height - 80.0).max(NEWS_MIN_HEIGHT));
        width = width.min((room.width - 40.0).max(SPLASH_WIDTH));
    }
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|e| e.to_string())?;
    window.center().map_err(|e| e.to_string())?;
    Ok(())
}

/// The opening and update screens in logical points, as the scene drawn in
/// splash.html.
pub(crate) const SPLASH_WIDTH: f64 = 460.0;
pub(crate) const SPLASH_HEIGHT: f64 = 300.0;
/// How long the opening waits for a click: `WAIT_MS` in src/splash/opening.ts.
pub(crate) const OPENING_WAIT_SECS: u64 = 60;
/// What's new in logical points: the width as `.news--measuring` in
/// src/splash/splash.css, the height at least and at most.
pub(crate) const NEWS_WIDTH: f64 = 560.0;
pub(crate) const NEWS_MIN_HEIGHT: f64 = 160.0;
pub(crate) const NEWS_HEIGHT: f64 = 560.0;

/// Settings → About → What's new (#180). A screen already up (an update
/// installing, What's new itself) stays as it is. Async: a window made in a
/// sync command deadlocks on Windows.
#[tauri::command]
pub(crate) async fn news_open(app: AppHandle) -> Result<(), String> {
    if app.get_webview_window("splash").is_some() {
        return Ok(());
    }
    // A second click made it meanwhile: that one shows.
    open_splash(&app, Some("mode=news"))
        .or_else(|err| app.get_webview_window("splash").map(|_| ()).ok_or(err))
}

/// An always-on-top window in the middle of the screen must go even when
/// its page is stuck: close, and destroy if closing fails.
pub(crate) fn close_splash(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("splash") {
        if let Err(err) = window.close() {
            eprintln!("cortex: opening screen did not close: {err}");
            let _ = window.destroy();
        }
    }
    reveal_island(app);
}

/// This launch's opening screen is up: the island waits for it (#152).
pub(crate) static OPENING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// A new install: the island opens with its first steps once its opening
/// screen, if it has one, goes (#264).
pub(crate) static FIRST_LAUNCH: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(crate) const OPENING_CLOSED_EVENT: &str = "cortex://opening-closed";

/// What the island asks before its first drawing.
#[derive(serde::Serialize)]
pub(crate) struct OpeningShown {
    /// This launch's opening screen is up: the island waits for it (#152).
    shown: bool,
    /// A new install (#264): asked, not sent, since an event can come before
    /// the island listens (a screen that failed to open). Not used up: an
    /// island page that reloads before its box opened still opens it.
    first: bool,
}

#[tauri::command]
pub(crate) fn opening_shown() -> OpeningShown {
    use std::sync::atomic::Ordering::Acquire;
    OpeningShown {
        shown: OPENING.load(Acquire),
        first: FIRST_LAUNCH.load(Acquire),
    }
}

/// The opening's own way out ran (`splash_done`): the island lands (#192).
pub(crate) static LANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The opening screen went, grew into What's new, or never came: the island
/// appears, told whether the opening landed on it. On macOS its drawing is
/// checked again from here: hidden behind the opening, the check made at
/// launch had nothing to look at (#115).
pub(crate) fn reveal_island(app: &AppHandle) {
    use std::sync::atomic::Ordering::AcqRel;
    let landed = LANDED.swap(false, AcqRel);
    if OPENING.swap(false, AcqRel) {
        let _ = app.emit_to("island", OPENING_CLOSED_EVENT, landed);
        #[cfg(target_os = "macos")]
        check_island(app.clone(), std::time::Duration::from_secs(30));
    }
}

/// Bumped by each screen shown, and by the update screen once its page
/// answers: the 10 s fallback closes only a screen nobody took over.
pub(crate) static SPLASH_TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Splash windows built so far: which one is the latest.
static SPLASH_BUILT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The update screen's page is alive and waits on the user: keep it.
pub(crate) fn keep_splash() {
    SPLASH_TURN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
}

/// The opening screen (with "new", a new install's), or with `query`
/// ("mode=updated", "mode=updating") one of the update screens (#127) in the
/// same window; an open one is reused.
pub(crate) fn open_splash(app: &AppHandle, query: Option<&str>) -> Result<(), String> {
    let turn = SPLASH_TURN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    let shown = show_splash(app, query);
    // Until the page answers (`splash_waits`, `keep_splash`): a page that
    // never draws cannot leave a window that eats clicks. Armed even when
    // showing failed: a reused window may still be there.
    close_splash_after(app.clone(), turn, 10);
    shown
}

pub(crate) fn show_splash(app: &AppHandle, query: Option<&str>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("splash") {
        let mut url = window.url().map_err(|e| e.to_string())?;
        url.set_query(query);
        window.navigate(url).map_err(|e| e.to_string())?;
        // What's new made it bigger (#180).
        let _ = window.set_size(tauri::LogicalSize::new(SPLASH_WIDTH, SPLASH_HEIGHT));
        let _ = window.center();
    } else {
        let page = match query {
            Some(query) => format!("splash.html?{query}"),
            None => "splash.html".into(),
        };
        let window =
            tauri::WebviewWindowBuilder::new(app, "splash", tauri::WebviewUrl::App(page.into()))
                .title("Ferlo")
                .inner_size(SPLASH_WIDTH, SPLASH_HEIGHT)
                .resizable(false)
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .center()
                .focused(false)
                .shadow(false)
                .accept_first_mouse(true)
                .build()
                .map_err(|e| e.to_string())?;
        // However it goes (a native close too), installing needs a new click;
        // not when an older window goes late, after a newer one was armed.
        let built = SPLASH_BUILT.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
        let handle = app.clone();
        window.on_window_event(move |event| {
            let latest = SPLASH_BUILT.load(std::sync::atomic::Ordering::Acquire) == built;
            if latest && matches!(event, tauri::WindowEvent::Destroyed) {
                handle.state::<updates::UpdateState>().disarm();
            }
        });
    }
    Ok(())
}

/// Only a fallback, above the page's own timer: it closes the screen of
/// `turn` if nobody took it over since.
pub(crate) fn close_splash_after(app: AppHandle, turn: u64, secs: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
        if SPLASH_TURN.load(std::sync::atomic::Ordering::Acquire) == turn {
            close_splash(&app);
        }
    });
}
