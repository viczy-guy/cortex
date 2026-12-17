//! Private preferences storage.
pub use cortex_core::prefs::Prefs;
use cortex_core::prefs::{
    checked_prefs_from_json, is_box_layout, is_language, is_mascot, is_mascot_size,
    is_sound_family, is_sound_scope, is_working_look, prefs_to_json, DEFAULT_MASCOT, MAX_VOLUME,
};
use tauri::{AppHandle, Emitter};

/// Island preferences shared by the webviews.
pub const ISLAND_PREFS_EVENT: &str = "cortex://island-prefs";

#[derive(serde::Serialize, Clone)]
pub struct IslandPrefs {
    pub mascot: String,
    pub position: String,
    /// Where it was dragged along its edge (#184); `None` is the middle.
    pub offset: Option<f64>,
    /// Whether it can be dragged there: the bottom corners stay (#184).
    pub drags: bool,
    pub screen: Option<String>,
    pub sound: bool,
    pub lively: bool,
    /// The language shown, "en" or "pt" (#154).
    pub language: String,
    /// The one picked in Settings; `None` follows the system.
    pub language_choice: Option<String>,
    /// Personalization (#194): the picks, or the app's own.
    pub color_main: String,
    pub color_body: String,
    pub color_bandana: String,
    /// The body as drawn: black or white when the eyes would vanish in the pick.
    pub body_shown: String,
    /// "black" or "white" when the body drawn is not the pick.
    pub body_fallback: Option<&'static str>,
    pub main_picked: bool,
    /// The app's own colors: the first of each row in Personalization.
    pub own_colors: OwnColors,
    /// The opening's animation and its sound.
    pub opening: bool,
    pub opening_sound: bool,
    /// How the box appears (#86): "row", "field" or "fan".
    pub box_layout: String,
    /// The open island's size dragged by its grip (#221); `None` is as it comes.
    pub size: Option<[f64; 2]>,
    /// The open island's sidebar, in points.
    pub side: u16,
    /// How the closed island shows an agent at work (#226): "ring", "mascot",
    /// "light" or "quiet".
    pub working: String,
    /// The mascot's size on the island (#254): "small", "medium" or "large".
    pub mascot_size: String,
    /// Notices alike join until you look (#258).
    pub join_notices: bool,
    /// The notices' sounds (#259): the family ("glass", "wood" or "once"),
    /// the volume (0 to 100), which notices ring ("all", "needs": amber and
    /// red, or "none") and the quiet hours.
    pub sound_family: String,
    pub sound_volume: u8,
    pub sound_for: String,
    pub quiet_hours: bool,
    /// Tasks (#307): minutes before a meeting, minutes between an urgent
    /// reminder's sounds, and whether it sounds in the quiet hours.
    pub task_lead: u16,
    pub task_again: u8,
    pub task_quiet: bool,
    /// Cleanup's warnings (#312), and under how many GB free the disk is told.
    pub warn_memory: bool,
    pub warn_disk: bool,
    pub warn_left: bool,
    pub warn_disk_under: u8,
    /// The music (#314): on the island, its bars on the closed one, Spotify
    /// opened with its window, and closed after ten minutes paused.
    pub music: bool,
    pub music_bars: bool,
    pub music_window: bool,
    pub music_closes: bool,
}

#[derive(serde::Serialize, Clone)]
pub struct OwnColors {
    pub main: &'static str,
    pub body: &'static str,
    pub bandana: &'static str,
}

impl From<&Prefs> for IslandPrefs {
    fn from(prefs: &Prefs) -> Self {
        let colors = cortex_core::look::colors(
            prefs.color_main.as_deref(),
            prefs.color_body.as_deref(),
            prefs.color_bandana.as_deref(),
        );
        let warn = cortex_core::cleanup::warn::Choices::from(prefs);
        Self {
            mascot: prefs.mascot.as_deref().unwrap_or(DEFAULT_MASCOT).to_owned(),
            position: prefs.island_position.as_deref().unwrap_or("top").to_owned(),
            offset: prefs.island_offset,
            drags: cortex_core::placement::drags(prefs.island_position.as_deref().unwrap_or("top")),
            screen: prefs.island_screen.clone(),
            sound: prefs.sound.unwrap_or(true),
            lively: prefs.lively.unwrap_or(true),
            language: crate::language::current(prefs).into(),
            language_choice: prefs.language.clone(),
            color_main: colors.main,
            color_body: colors.body,
            color_bandana: colors.bandana,
            body_shown: colors.body_shown,
            body_fallback: colors.body_fallback,
            main_picked: colors.main_picked,
            own_colors: OwnColors {
                main: cortex_core::look::MAIN,
                body: cortex_core::look::BODY,
                bandana: cortex_core::look::BANDANA,
            },
            opening: prefs.opening.unwrap_or(true),
            opening_sound: prefs.opening_sound.unwrap_or(true),
            box_layout: prefs.box_layout.as_deref().unwrap_or("row").to_owned(),
            size: prefs.island_size,
            side: prefs
                .island_side
                .unwrap_or(cortex_core::placement::SIDE_WIDTH),
            working: prefs.working.as_deref().unwrap_or("ring").to_owned(),
            mascot_size: prefs.mascot_size.as_deref().unwrap_or("small").to_owned(),
            join_notices: prefs.join_notices.unwrap_or(true),
            sound_family: prefs.sound_family.as_deref().unwrap_or("once").to_owned(),
            sound_volume: prefs.sound_volume.unwrap_or(MAX_VOLUME),
            sound_for: prefs.sound_for.as_deref().unwrap_or("all").to_owned(),
            quiet_hours: prefs.quiet_hours.unwrap_or(false),
            task_lead: prefs.task_lead.unwrap_or(crate::tasks::MEETING_LEAD),
            task_again: prefs.task_again.unwrap_or(5),
            task_quiet: prefs.task_quiet.unwrap_or(true),
            warn_memory: warn.memory,
            warn_disk: warn.disk,
            warn_left: warn.left,
            warn_disk_under: warn.disk_under,
            music: prefs.music.unwrap_or(true),
            music_bars: prefs.music_bars.unwrap_or(true),
            music_window: prefs.music_window.unwrap_or(false),
            music_closes: prefs.music_closes.unwrap_or(false),
        }
    }
}

#[tauri::command]
pub fn island_prefs() -> IslandPrefs {
    IslandPrefs::from(&load())
}

/// The grip let go (#221): the open island's size, kept within its bounds;
/// `None` (a double click on the grip) is the size as it comes again.
#[tauri::command]
pub fn island_set_size(app: AppHandle, size: Option<[f64; 2]>) -> Result<(), String> {
    let size = size.and_then(|[width, height]| cortex_core::placement::open_size(width, height));
    let prefs = update(|p| p.island_size = size)?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// The sidebar's line let go: its width, kept within its bounds.
#[tauri::command]
pub fn island_set_side(app: AppHandle, width: f64) -> Result<(), String> {
    let prefs = update(|p| p.island_side = cortex_core::placement::side_width(width))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

#[tauri::command]
pub fn island_set_mascot(app: AppHandle, mascot: String) -> Result<(), String> {
    if !is_mascot(&mascot) {
        return Err("Unknown mascot.".into());
    }
    let prefs = update(|p| p.mascot = Some(mascot))?;
    crate::gaze::set_lively(&prefs);
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Every window hears the preferences. What Rust draws follows the language
/// too: on System, it may have changed since the last time (#154).
pub fn emit(app: &AppHandle, shown: IslandPrefs) {
    crate::windows::show_language(app, &shown.language);
    let _ = app.emit(ISLAND_PREFS_EVENT, shown);
}
/// English, Portuguese, or `None` to follow the system (#154): every window
/// hears it at once.
#[tauri::command]
pub fn language_set(app: AppHandle, language: Option<String>) -> Result<(), String> {
    if language.as_deref().is_some_and(|code| !is_language(code)) {
        return Err("Unknown language.".into());
    }
    let prefs = update(|p| p.language = language)?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

#[tauri::command]
pub fn island_set_sound(app: AppHandle, enabled: bool) -> Result<(), String> {
    let prefs = update(|p| p.sound = Some(enabled))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Notices alike join until you look (#258), or each speaks on its own.
#[tauri::command]
pub fn island_set_join_notices(app: AppHandle, enabled: bool) -> Result<(), String> {
    let prefs = update(|p| p.join_notices = Some(enabled))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Settings → Notices & sounds (#259): the family every notice sounds in.
#[tauri::command]
pub fn island_set_sound_family(app: AppHandle, family: String) -> Result<(), String> {
    if !is_sound_family(&family) {
        return Err("Unknown sound family.".into());
    }
    let prefs = update(|p| p.sound_family = Some(family))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// The volume of every sound, in percent (#259).
#[tauri::command]
pub fn island_set_sound_volume(app: AppHandle, volume: u8) -> Result<(), String> {
    if volume > MAX_VOLUME {
        return Err("The volume goes from 0 to 100.".into());
    }
    let prefs = update(|p| p.sound_volume = Some(volume))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Which notices ring (#259): all, only amber and red, or none.
#[tauri::command]
pub fn island_set_sound_for(app: AppHandle, scope: String) -> Result<(), String> {
    if !is_sound_scope(&scope) {
        return Err("Unknown choice.".into());
    }
    let prefs = update(|p| p.sound_for = Some(scope))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// From 19:00 to 9:00 the notices come without a sound (#259).
#[tauri::command]
pub fn island_set_quiet_hours(app: AppHandle, enabled: bool) -> Result<(), String> {
    let prefs = update(|p| p.quiet_hours = Some(enabled))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Settings → Tasks and agenda (#307).
#[tauri::command]
pub fn tasks_set_lead(app: AppHandle, minutes: u16) -> Result<(), String> {
    if !cortex_core::tasks::MEETING_LEADS.contains(&minutes) {
        return Err("Unknown choice.".into());
    }
    let prefs = update(|p| p.task_lead = Some(minutes))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

#[tauri::command]
pub fn tasks_set_again(app: AppHandle, minutes: u8) -> Result<(), String> {
    if !cortex_core::tasks::URGENT_AGAIN.contains(&minutes) {
        return Err("Unknown choice.".into());
    }
    let prefs = update(|p| p.task_again = Some(minutes))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

#[tauri::command]
pub fn tasks_set_quiet(app: AppHandle, enabled: bool) -> Result<(), String> {
    let prefs = update(|p| p.task_quiet = Some(enabled))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}
/// Personalization (#194): one of the three colors, or `None` for the app's own.
#[tauri::command]
pub fn look_set_color(app: AppHandle, which: String, color: Option<String>) -> Result<(), String> {
    if color
        .as_deref()
        .is_some_and(|c| !cortex_core::look::is_color(c))
    {
        return Err("Not a color.".into());
    }
    // The mascot at rest is drawn in it, on the island's black.
    if which == "main"
        && color
            .as_deref()
            .is_some_and(|c| !cortex_core::look::shows_on_island(c))
    {
        return Err("Too dark to show on the island.".into());
    }
    let color = color.map(|c| c.to_ascii_lowercase());
    let prefs = match which.as_str() {
        "main" => update(|p| p.color_main = color),
        "body" => update(|p| p.color_body = color),
        "bandana" => update(|p| p.color_bandana = color),
        _ => return Err("Unknown color.".into()),
    }?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Personalization (#194): the opening's animation and its sound.
#[tauri::command]
pub fn look_set_opening(app: AppHandle, which: String, enabled: bool) -> Result<(), String> {
    let prefs = match which.as_str() {
        "animation" => update(|p| p.opening = Some(enabled)),
        "sound" => update(|p| p.opening_sound = Some(enabled)),
        _ => return Err("Unknown switch.".into()),
    }?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Personalization (#86): how the box appears, one of `BOX_LAYOUTS`.
#[tauri::command]
pub fn look_set_box_layout(app: AppHandle, layout: String) -> Result<(), String> {
    if !is_box_layout(&layout) {
        return Err("Unknown layout.".into());
    }
    let prefs = update(|p| p.box_layout = Some(layout))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Personalization (#226): how the closed island shows an agent at work, one
/// of `WORKING_LOOKS`.
#[tauri::command]
pub fn look_set_working(app: AppHandle, look: String) -> Result<(), String> {
    if !is_working_look(&look) {
        return Err("Unknown look.".into());
    }
    let prefs = update(|p| p.working = Some(look))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

/// Settings → Island (#254): the mascot's size on the island, one of `MASCOT_SIZES`.
#[tauri::command]
pub fn island_set_mascot_size(app: AppHandle, size: String) -> Result<(), String> {
    if !is_mascot_size(&size) {
        return Err("Unknown size.".into());
    }
    let prefs = update(|p| p.mascot_size = Some(size))?;
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

#[tauri::command]
pub fn island_set_lively(app: AppHandle, enabled: bool) -> Result<(), String> {
    let prefs = update(|p| p.lively = Some(enabled))?;
    crate::gaze::set_lively(&prefs);
    emit(&app, IslandPrefs::from(&prefs));
    Ok(())
}

pub fn load() -> Prefs {
    let read = || -> Result<Option<String>, String> {
        let path = crate::hooks::data_dir()?.join("prefs.json");
        crate::files::read_bounded(&path, 4096).map_err(|e| e.to_string())
    };
    match read() {
        Ok(Some(text)) => checked_prefs_from_json(&text).unwrap_or_else(|| {
            eprintln!("cortex: invalid preferences; using defaults");
            Prefs::default()
        }),
        // Absent on first launch; too large means not ours. Both mean defaults.
        Ok(None) => Prefs::default(),
        Err(e) => {
            eprintln!("cortex: cannot load preferences: {e}");
            Prefs::default()
        }
    }
}
/// The saved preferences, the defaults when there is no file yet, and
/// `None` when the file cannot be read or is not valid.
pub fn load_valid() -> Option<Prefs> {
    let path = crate::hooks::data_dir().ok()?.join("prefs.json");
    match crate::files::read_bounded(&path, 4096) {
        Ok(Some(text)) => checked_prefs_from_json(&text),
        Ok(None) => Some(Prefs::default()),
        Err(_) => None,
    }
}

/// Read, change and save under one lock, so the GitHub and update settings
/// never overwrite each other's fields.
pub fn update(change: impl FnOnce(&mut Prefs)) -> Result<Prefs, String> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    update_at(&crate::hooks::data_dir()?.join("prefs.json"), change)
}

/// A file that is not ours to read (damaged, too large, a newer version's)
/// is set aside as `prefs.json.bad`, never written over, and the change goes
/// on from the defaults. One that cannot be read now (a disk error, its
/// permissions) refuses the change: nothing is saved over it.
fn update_at(path: &std::path::Path, change: impl FnOnce(&mut Prefs)) -> Result<Prefs, String> {
    let read = match crate::files::read_bounded(path, 4096) {
        Ok(Some(text)) => checked_prefs_from_json(&text),
        Ok(None) if !path.exists() => Some(Prefs::default()),
        Ok(None) => None,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => None,
        Err(e) => {
            eprintln!("cortex: cannot read preferences: {e}");
            return Err("Preferences could not be read; nothing saved.".into());
        }
    };
    let mut prefs = match read {
        Some(prefs) => prefs,
        None => {
            // Named by the time: an earlier one set aside stays.
            let at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let aside = path.with_extension(format!("json.bad-{at}"));
            std::fs::rename(path, &aside).map_err(|e| {
                eprintln!("cortex: cannot set the preferences aside: {e}");
                "Preferences could not be read; nothing saved.".to_string()
            })?;
            eprintln!("cortex: unreadable preferences kept in {}", aside.display());
            Prefs::default()
        }
    };
    change(&mut prefs);
    crate::files::write_private(path, prefs_to_json(&prefs).as_bytes())
        .map_err(|e| format!("cannot save preferences: {e}"))?;
    Ok(prefs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(label: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ferlo-prefs-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("prefs.json")
    }

    #[test]
    fn a_change_keeps_the_other_settings_and_a_first_one_makes_the_file() {
        let p = path("keep");
        update_at(&p, |prefs| prefs.sound = Some(false)).unwrap();
        let prefs = update_at(&p, |prefs| prefs.lively = Some(false)).unwrap();
        assert_eq!((prefs.sound, prefs.lively), (Some(false), Some(false)));
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_that_is_not_ours_to_read_is_set_aside_never_written_over() {
        let p = path("aside");
        std::fs::write(&p, b"{\"version\": 99}").unwrap();
        let prefs = update_at(&p, |prefs| prefs.sound = Some(false)).unwrap();
        assert_eq!(prefs.sound, Some(false));
        // Too large, or not text: the same, each kept beside the others.
        std::fs::write(&p, vec![b' '; 5000]).unwrap();
        assert!(update_at(&p, |_| {}).is_ok());
        std::fs::write(&p, [255]).unwrap();
        assert!(update_at(&p, |_| {}).is_ok());
        let mut aside: Vec<Vec<u8>> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("prefs.json.bad-")
            })
            .map(|e| std::fs::read(e.path()).unwrap())
            .collect();
        aside.sort_by_key(Vec::len);
        assert_eq!(
            aside,
            [vec![255], b"{\"version\": 99}".to_vec(), vec![b' '; 5000]]
        );
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }
}
