//! Ferlo's Tauri app: the windows, the socket server and the commands the
//! UI calls. `main.rs` only runs it, as in Tauri 2's template.

mod analysis;
mod atlantis;
mod autostart;
mod away;
mod cleanup;
mod crash;
mod day;
mod displays;
mod explain;
mod extensions;
mod files;
mod gaze;
mod github;
mod hooks;
mod island;
mod jira;
mod language;
mod people;
mod photos;
mod prefs;
mod question;
mod reply;
mod requests;
mod review;
mod rules;
mod server;
mod state;
mod suggestion;
mod tasks;
mod terminal;
mod transcripts;
mod updates;

#[cfg(target_os = "macos")]
mod macos;
mod music;
mod windows;

use std::sync::Mutex;

use cortex_core::autostart::OpeningScreen;
use cortex_core::placement::CENTER;
use tauri::{AppHandle, Emitter, Manager, State};

use question::Question;
use state::{AppState, Snapshot};

use island::*;
use windows::*;

/// Current state for a freshly loaded island.
#[tauri::command]
fn snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot()
}

/// The user decided on a pending approval card.
/// `decision`: "allow" | "deny" | "always" | "ask". `true` once it is
/// answered and, for Always, its rule written down (#256).
#[tauri::command]
fn respond(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    decision: String,
) -> bool {
    let Some(holds) = state.resolve(&request_id, &decision) else {
        return false;
    };
    server::emit_state(&app);
    if decision == "always" {
        server::emit_rules(&app);
    }
    holds
}

/// The Always rules currently in force.
#[tauri::command]
fn rules_list(state: State<'_, AppState>) -> Vec<cortex_core::AlwaysRule> {
    state.rules()
}

/// Forget one Always rule.
#[tauri::command]
fn rule_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    rule: cortex_core::AlwaysRule,
) -> Result<(), String> {
    let removed = state.remove_rule(&rule);
    server::emit_rules(&app);
    removed.map(|_| ()).map_err(not_saved)
}

/// The rules in memory changed but the file did not.
fn not_saved(error: String) -> String {
    format!("{error}. The removed rules come back when Ferlo restarts.")
}

/// Forget every Always rule.
#[tauri::command]
fn rules_clear(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let cleared = state.clear_rules();
    server::emit_rules(&app);
    cleared.map(|_| ()).map_err(not_saved)
}

/// The user answered a pending question card.
/// `answers`: question text → chosen option label(s).
#[tauri::command]
fn answer(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    answers: cortex_core::Answers,
) {
    if state.answer(&request_id, answers) {
        server::emit_state(&app);
    }
}

/// Whether the Claude Code hooks are installed.
#[tauri::command]
fn hooks_status() -> Result<hooks::Status, String> {
    hooks::status()
}

/// The exact change installing the hooks would make. Writes nothing.
#[tauri::command]
fn hooks_preview() -> Result<hooks::Preview, String> {
    hooks::preview()
}

/// Install the hooks the user just reviewed (`token` from `hooks_preview`).
#[tauri::command]
fn hooks_install(app: AppHandle, token: String) -> Result<hooks::Installed, String> {
    let result = hooks::install(&token)?;
    emit_hooks(&app);
    Ok(result)
}

/// The exact change removing the hooks would make. Writes nothing.
#[tauri::command]
fn hooks_uninstall_preview() -> Result<hooks::Preview, String> {
    hooks::preview_uninstall()
}

/// Remove the hooks the user just reviewed (`token` from
/// `hooks_uninstall_preview`), once the system asked too (#311): none on a no.
#[tauri::command]
async fn hooks_uninstall(
    app: AppHandle,
    token: String,
) -> Result<Option<hooks::Installed>, String> {
    if !question::ask(&app, Question::Unhook).await {
        return Ok(None);
    }
    let result = hooks::uninstall(&token)?;
    emit_hooks(&app);
    Ok(Some(result))
}

fn emit_hooks(app: &AppHandle) {
    if let Ok(status) = hooks::status() {
        let _ = app.emit(hooks::HOOKS_EVENT, &status);
    }
}

/// Settings' Quit, once the system asked (#311). The menu bar's quits at once.
#[tauri::command]
async fn quit(app: AppHandle) {
    if question::ask(&app, Question::Quit).await {
        app.exit(0);
    }
}

pub fn run() {
    let context = tauri::generate_context!();
    // The app's version, which a local build sets over the crate's.
    crash::watch(context.package_info().version.to_string());
    if server::already_served() {
        eprintln!("cortex: another copy is already running; this one quits");
        return;
    }
    // After that check: a folder is not renamed under a running copy.
    #[cfg(target_os = "macos")]
    macos::take_the_new_name();

    let builder = tauri::Builder::default();

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let mut prefs = prefs::load();
    // A new install starts with the Sticker (#193), saved below with its
    // version; preferences without a pick are older, and keep the Eyes.
    let new_install = prefs.mascot.is_none()
        && cortex_core::autostart::is_first_launch(
            prefs.last_version.as_deref(),
            prefs.launch_at_login,
        );
    if new_install {
        prefs.mascot = Some(cortex_core::prefs::NEW_INSTALL_MASCOT.into());
    }
    let island = prefs::IslandPrefs::from(&prefs);
    gaze::set_lively(&prefs);
    let (last_version, launch_at_login) = (prefs.last_version.clone(), prefs.launch_at_login);
    let opening = prefs.opening.unwrap_or(true);
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::with_rules(rules::load()))
        .manage(requests::RequestsState::load())
        .manage(explain::ExplainState::default())
        .manage(jira::JiraState::default())
        .manage(music::MusicState::default())
        .manage(music::site::SiteState::default())
        .manage(cleanup::CleanupState::default())
        .manage(analysis::AnalysisState::load())
        .manage(terminal::TerminalState::default())
        .manage(transcripts::TranscriptsState::default())
        .manage(updates::UpdateState::new(prefs.updates))
        .manage(github::GithubState::new(prefs, people::load()))
        .manage(Mutex::new(IslandPlacement {
            position: island.position,
            screen: island.screen,
            width: ISLAND_WIDTH,
            height: ISLAND_START_HEIGHT,
            cutout: None,
            offset: island.offset.unwrap_or(CENTER),
            drag_from: None,
        }))
        .invoke_handler(tauri::generate_handler![
            updates::updates_status,
            updates::updates_set_enabled,
            updates::updates_start,
            updates::updates_wait,
            updates::updates_install,
            updates::updates_failure,
            github::github_status,
            github::github_set_enabled,
            github::github_refresh,
            github::github_set_notice,
            github::github_set_account_shown,
            github::github_sign_in,
            github::github_install,
            github::github_cancel_task,
            github::open_url,
            photos::github_photos,
            people::github_tell,
            people::github_tell_new,
            people::github_find_people,
            people::github_robot_comments,
            snapshot,
            island::island_fit,
            island::island_pin,
            island::island_cutout,
            prefs::island_prefs,
            crash::crash_last,
            crash::crash_seen,
            autostart::autostart_status,
            autostart::autostart_set,
            prefs::island_set_mascot,
            prefs::island_set_size,
            prefs::island_set_side,
            island::island_screens,
            island::island_set_position,
            island::island_center,
            island::island_drag,
            island::island_set_screen,
            prefs::island_set_sound,
            prefs::island_set_join_notices,
            prefs::island_set_sound_family,
            prefs::island_set_sound_volume,
            prefs::island_set_sound_for,
            prefs::island_set_quiet_hours,
            prefs::island_set_lively,
            prefs::look_set_color,
            prefs::look_set_opening,
            prefs::look_set_box_layout,
            prefs::look_set_working,
            prefs::island_set_mascot_size,
            extensions::agents_extensions,
            transcripts::conversations_all,
            transcripts::conversation_history,
            transcripts::conversation_folder,
            transcripts::tidy::conversations_hide,
            transcripts::tidy::conversations_trash,
            day::day_load,
            day::day_save,
            tasks::tasks_view,
            tasks::tasks_change,
            tasks::tasks_show_file,
            prefs::tasks_set_lead,
            prefs::tasks_set_again,
            prefs::tasks_set_quiet,
            prefs::language_set,
            gaze::island_gaze_origin,
            windows::splash_done,
            windows::splash_waits,
            windows::splash_news,
            windows::news_open,
            windows::opening_shown,
            away::away_now,
            windows::open_settings,
            windows::island_show,
            suggestion::suggestion_about,
            suggestion::suggestion_send,
            suggestion::suggestion_browser,
            suggestion::suggestion_open,
            review::github_review,
            atlantis::github_atlantis,
            reply::github_reply,
            reply::github_reply_undo,
            quit,
            rules_list,
            rule_remove,
            rules_clear,
            respond,
            answer,
            hooks_status,
            hooks_preview,
            hooks_install,
            hooks_uninstall_preview,
            hooks_uninstall,
            requests::requests_view,
            requests::requests_start,
            requests::requests_trust,
            requests::requests_stop,
            requests::requests_pick_folder,
            requests::requests_reviewer,
            requests::requests_set_reviewer,
            requests::requests_reviewer_on,
            requests::requests_dismiss_review,
            explain::explain_plan,
            cleanup::cleanup_view,
            cleanup::cleanup_look,
            cleanup::cleanup_clean,
            cleanup::cleanup_stop,
            cleanup::cleanup_quit,
            cleanup::cleanup_show,
            cleanup::cleanup_downloads,
            cleanup::watch::cleanup_warned,
            cleanup::watch::cleanup_warn,
            cleanup::watch::cleanup_warn_under,
            cleanup::folders::cleanup_folders,
            cleanup::folders::cleanup_folder_pick,
            cleanup::folders::cleanup_folder_drop,
            jira::jira_view,
            jira::jira_ask,
            jira::jira_answer,
            jira::jira_stop,
            jira::jira_clear,
            jira::jira_open,
            music::music_view,
            music::music_look,
            music::music_do,
            music::music_covers,
            music::music_app,
            music::music_set,
            music::site::music_site,
            music::site::music_enter,
            music::site::music_leave,
            music::site::music_list,
            analysis::analysis_view,
            analysis::analysis_again,
            analysis::analysis_turn,
            terminal::terminal_open,
            terminal::terminal_write,
            terminal::terminal_drawn,
            terminal::terminal_resize,
            terminal::terminal_close,
            terminal::terminal_reset,
            island::island_keys
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            #[cfg(target_os = "macos")]
            if let Err(err) = macos::make_island_panel(&handle) {
                eprintln!("cortex: panel setup failed, plain window fallback: {err}");
            }
            #[cfg(target_os = "macos")]
            macos::island_at_screen_rate(&handle);
            #[cfg(target_os = "macos")]
            if let Err(err) = macos::add_menu_bar_item(&handle, &island.language) {
                eprintln!("cortex: menu-bar item failed: {err}");
            }

            displays::watch(&handle);
            place_island(&handle);
            // A window moved onto a screen of another scale is rescaled by the
            // system after the move: place it again with the new scale.
            if let Some(island) = handle.get_webview_window("island") {
                let replace = handle.clone();
                island.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::ScaleFactorChanged { .. }) {
                        place_island(&replace);
                    }
                });
            }

            autostart::on_launch();
            let version = handle.package_info().version.to_string();
            // Never over a file that could not be read: it would lose every
            // setting, and every launch would look like a new install.
            let prefs_valid = prefs::load_valid().is_some();
            let mut first_launch = prefs_valid
                && cortex_core::autostart::is_first_launch(
                    last_version.as_deref(),
                    launch_at_login,
                );
            if last_version.as_deref() != Some(version.as_str()) && prefs_valid {
                let saved = version.clone();
                if let Err(err) = prefs::update(|p| {
                    p.last_version = Some(saved);
                    if new_install && p.mascot.is_none() {
                        p.mascot = Some(cortex_core::prefs::NEW_INSTALL_MASCOT.into());
                    }
                }) {
                    eprintln!("cortex: {err}");
                    // Unsaved, every launch would be the first one.
                    first_launch = false;
                }
            }
            let screen = cortex_core::autostart::opening_screen(
                std::env::args().any(|a| a == cortex_core::autostart::AUTOSTART_ARG),
                recovered_recently(),
                cortex_core::autostart::was_updated(
                    last_version.as_deref(),
                    launch_at_login,
                    &version,
                ),
                opening,
            );
            use std::sync::atomic::Ordering::Release;
            FIRST_LAUNCH.store(first_launch, Release);
            OPENING.store(screen != OpeningScreen::Nothing, Release);
            let opened = match screen {
                // A new install sees only "Time to work!" (#264): to it, everything is new.
                OpeningScreen::Welcome => open_splash(&handle, first_launch.then_some("new")),
                OpeningScreen::Updated => open_splash(
                    &handle,
                    Some(&cortex_core::autostart::updated_query(
                        last_version.as_deref(),
                    )),
                ),
                OpeningScreen::Nothing => Ok(()),
            };
            if let Err(err) = opened {
                eprintln!("cortex: opening screen failed: {err}");
                reveal_island(&handle);
            }
            // A GPU process that hangs while the system is busy (just after an
            // update or a login) leaves the island empty for good (#115).
            #[cfg(target_os = "macos")]
            check_island(handle.clone(), std::time::Duration::from_secs(30));

            // Keep the relay at a stable path so installed hooks survive updates.
            if let Err(err) = hooks::ensure_hook_binary() {
                eprintln!("cortex: relay not installed to its stable path: {err}");
            }

            // The hook endpoint.
            let server_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                match server::serve(server_handle.clone()).await {
                    Err(err) if server::is_already_served(&err) => {
                        eprintln!("cortex: another copy is already running; this one quits");
                        server_handle.exit(0);
                    }
                    Err(err) => eprintln!("cortex: hook endpoint failed: {err}"),
                    Ok(()) => {}
                }
            });

            // Dev aid: open Settings at launch, for visual checks without a
            // click; a place's name (`suggestion`) opens it there.
            #[cfg(debug_assertions)]
            if let Some(value) = std::env::var_os("CORTEX_DEV_OPEN_SETTINGS") {
                match value
                    .to_str()
                    .filter(|at| windows::SETTINGS_PLACES.contains(at))
                {
                    Some(at) => windows::spawn_open_settings_at(handle.clone(), at),
                    None => spawn_open_settings(handle.clone()),
                }
            }
            // The CLIs found off the main thread, so the box opens at once.
            requests::warm(&handle);
            // Dev aid: a request asked at launch, for checks without a click.
            #[cfg(debug_assertions)]
            requests::dev_ask(&handle);

            tauri::async_runtime::spawn(github::poller(handle.clone()));
            tauri::async_runtime::spawn(updates::checker(handle.clone()));
            gaze::spawn(handle.clone());
            away::spawn(handle.clone());
            cleanup::watch::spawn(handle.clone());
            music::spawn(&handle);

            // The janitor (sleeps whenever the board is empty).
            tauri::async_runtime::spawn(server::janitor(handle));

            Ok(())
        })
        .build(context)
        .expect("error while building Cortex")
        .run(|app, event| {
            // Requests asked from the island, and the terminal, end with
            // Ferlo (ADR 0006).
            if let tauri::RunEvent::Exit = event {
                requests::stop_all(app);
                terminal::stop_all(app);
            }
            // Opening Cortex while it runs: show Settings, and make sure the
            // island is really drawn (#115).
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                spawn_open_settings(app.clone());
                check_island(app.clone(), std::time::Duration::ZERO);
            }
        });
}
