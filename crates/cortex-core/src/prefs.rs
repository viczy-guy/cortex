//! Versioned, opt-in application preferences.
use crate::cleanup::warn::DISK_UNDER;
use crate::github::{is_valid_login, MAX_ACCOUNTS};
use crate::look::is_color;
use crate::notices::is_notice_switch;
use crate::placement::{is_offset, is_position, open_size, side_width, CENTER};
use crate::tasks::{MEETING_LEADS, URGENT_AGAIN};
use serde_json::Value;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    pub github: bool,
    pub github_hidden: Vec<String>,
    /// GitHub's notices turned off in Settings (#260), each of
    /// [`crate::notices::NOTICE_SWITCHES`] once at most; empty: all on.
    pub github_notices_off: Vec<String>,
    /// Signed update checks (ADR 0004); `None` until the user answers the first-run question.
    pub updates: Option<bool>,
    /// The island's mascot, one of [`MASCOTS`]; `None` is the default.
    pub mascot: Option<String>,
    /// Island notice sounds; `None` means on.
    pub sound: Option<bool>,
    /// The lively mascot (#145); `None` means on.
    pub lively: Option<bool>,
    /// Launch at login (#81). `None` until the first launch turns it on.
    pub launch_at_login: Option<bool>,
    pub island_position: Option<String>,
    /// Where the island was dragged along its edge (#184), 0 to 1; `None`
    /// is the middle.
    pub island_offset: Option<f64>,
    pub island_screen: Option<String>,
    /// The version of the last launch: another one now means an update (#127).
    pub last_version: Option<String>,
    /// The language of every text (#154), one of [`LANGUAGES`]; `None`
    /// follows the system.
    pub language: Option<String>,
    /// Personalization (#194): the main color, the mascot's body and the
    /// bandana, each "#rrggbb"; `None` is the app's own (`look`).
    pub color_main: Option<String>,
    pub color_body: Option<String>,
    pub color_bandana: Option<String>,
    /// The opening's animation and its sound (#194); `None` means on. Its
    /// mascot swap went in 0.12.0 (#264): an `opening_swap` saved before is
    /// left unread.
    pub opening: Option<bool>,
    pub opening_sound: Option<bool>,
    /// How the box appears (#86), one of [`BOX_LAYOUTS`]; `None` is the row.
    pub box_layout: Option<String>,
    /// The open island's size dragged by its grip (#221), width and height;
    /// `None` is the size as it comes.
    pub island_size: Option<[f64; 2]>,
    /// The open island's sidebar, as its line dragged it; `None` is as it comes.
    pub island_side: Option<u16>,
    /// How the closed island shows an agent at work (#226), one of
    /// [`WORKING_LOOKS`]; `None` is the ring.
    pub working: Option<String>,
    /// The mascot's size on the island (#254), one of [`MASCOT_SIZES`];
    /// `None` is small.
    pub mascot_size: Option<String>,
    /// The order of the tabs the open island had until its sidebar (#255):
    /// nothing reads it now, only kept for a version before that.
    pub island_tabs: Option<Vec<String>>,
    /// Notices alike join until you look (#258); `None` means on.
    pub join_notices: Option<bool>,
    /// The notices' sounds (#259): the family, one of [`SOUND_FAMILIES`]
    /// (`None` is today's notes once); the volume, up to [`MAX_VOLUME`]
    /// (`None` is all of it); which notices ring, one of [`SOUND_SCOPES`]
    /// (`None` is all); and the quiet hours (`None` means off).
    pub sound_family: Option<String>,
    pub sound_volume: Option<u8>,
    pub sound_for: Option<String>,
    pub quiet_hours: Option<bool>,
    /// Tasks (#307): how long before a meeting to tell, one of
    /// [`MEETING_LEADS`] (`None` is 10 minutes); every how many minutes an
    /// urgent reminder sounds again, one of [`URGENT_AGAIN`] (`None` is 5);
    /// and whether it sounds in the quiet hours (`None` means yes).
    pub task_lead: Option<u16>,
    pub task_again: Option<u8>,
    pub task_quiet: Option<bool>,
    /// Cleanup's warnings (#312): memory short, disk almost full (`None` is
    /// on) and what an agent left running (`None` is off); under how many GB
    /// free, one of [`DISK_UNDER`]; and when the disk was last told of.
    pub warn_memory: Option<bool>,
    pub warn_disk: Option<bool>,
    pub warn_left: Option<bool>,
    pub warn_disk_under: Option<u8>,
    pub disk_told: Option<u64>,
    /// The music (#314): on the island, and its bars on the closed one (`None`
    /// is on for both); Spotify opened with its window, and closed after ten
    /// minutes paused (`None` is off for both).
    pub music: Option<bool>,
    pub music_bars: Option<bool>,
    pub music_window: Option<bool>,
    pub music_closes: Option<bool>,
    /// The version of Ferlo the Mac last let ask things of Spotify: another
    /// one would be asked about again, and only a click of yours may do that.
    pub music_allowed: Option<String>,
    /// Your app at Spotify's site (#315), and whether you are signed in there:
    /// the key itself is in the Mac's Keychain, never here.
    pub music_client: Option<String>,
    pub music_signed: Option<bool>,
}

/// The row of icons over the box, one field alone, or a fan out of the island.
pub const BOX_LAYOUTS: [&str; 3] = ["row", "field", "fan"];

pub fn is_box_layout(layout: &str) -> bool {
    BOX_LAYOUTS.contains(&layout)
}

/// The agent's icon in a turning ring, the mascot at work, a light round
/// the edge, or only the notices (as before #226).
pub const WORKING_LOOKS: [&str; 4] = ["ring", "mascot", "light", "quiet"];

pub fn is_working_look(look: &str) -> bool {
    WORKING_LOOKS.contains(&look)
}

/// The mascot on the island 18, 24 or 30 points tall (#254).
pub const MASCOT_SIZES: [&str; 3] = ["small", "medium", "large"];

pub fn is_mascot_size(size: &str) -> bool {
    MASCOT_SIZES.contains(&size)
}

/// Glass, wood, or today's notes once (#259).
pub const SOUND_FAMILIES: [&str; 3] = ["glass", "wood", "once"];

pub fn is_sound_family(family: &str) -> bool {
    SOUND_FAMILIES.contains(&family)
}

/// A sound for every notice, only for amber and red (what needs you), or none (#259).
pub const SOUND_SCOPES: [&str; 3] = ["all", "needs", "none"];

pub fn is_sound_scope(scope: &str) -> bool {
    SOUND_SCOPES.contains(&scope)
}

/// The sounds' volume, in percent: all of it is the volume they always had.
pub const MAX_VOLUME: u8 = 100;

/// The open island's tabs, in the factory order (#255).
pub const ISLAND_TABS: [&str; 4] = ["notices", "agents", "prs", "atlantis"];

/// Each of [`ISLAND_TABS`] once: a tab cannot be hidden, nor shown twice.
pub fn is_tab_order(order: &[&str]) -> bool {
    order.len() == ISLAND_TABS.len() && ISLAND_TABS.iter().all(|tab| order.contains(tab))
}

/// The order kept: none for the factory one, so a later factory order
/// reaches whoever never dragged a tab.
pub fn kept_tab_order(order: &[&str]) -> Option<Vec<String>> {
    (is_tab_order(order) && order != ISLAND_TABS)
        .then(|| order.iter().map(|&tab| tab.to_owned()).collect())
}

/// English and Portuguese, for now (#154).
pub const LANGUAGES: [&str; 2] = ["en", "pt"];

pub fn is_language(code: &str) -> bool {
    LANGUAGES.contains(&code)
}

/// The language for a system locale ("pt-BR", "pt_PT.UTF-8", "en-US"):
/// Portuguese for any Portuguese, English for anything else.
pub fn language_of_locale(locale: &str) -> &'static str {
    let lang = locale
        .trim()
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or("");
    if lang.eq_ignore_ascii_case("pt") {
        "pt"
    } else {
        "en"
    }
}

/// Windows' display language, a LANGID: Portuguese is primary language 0x16
/// (0x0416 Brazil, 0x0816 Portugal); `language_of_locale` reads the result.
pub fn locale_of_langid(id: u16) -> &'static str {
    if id & 0x3ff == 0x16 {
        "pt"
    } else {
        "en"
    }
}

/// The language shown: the one picked in Settings, else the system's.
pub fn language(prefs: &Prefs, system_locale: &str) -> &'static str {
    match prefs.language.as_deref() {
        Some("pt") => "pt",
        Some("en") => "en",
        _ => language_of_locale(system_locale),
    }
}

/// The mascot gallery; "none" hides the mascot.
pub const MASCOTS: [&str; 22] = [
    "sticker", "bandana", "bolt", "ferret", "pixel", "neon", "cursor", "monogram", "firefly",
    "eyes", "lens", "owl", "cat", "ghost", "robot", "mustache", "penguin", "skull", "ninja",
    "bunny", "samurai", "none",
];
/// What preferences without a pick show: every install from before 0.10.0.
pub const DEFAULT_MASCOT: &str = "eyes";
/// Saved on the first launch of a new install (#193), so nobody's mascot
/// changes by itself.
pub const NEW_INSTALL_MASCOT: &str = "sticker";

pub fn is_mascot(name: &str) -> bool {
    MASCOTS.contains(&name)
}
pub fn is_screen_name(name: &str) -> bool {
    name.len() <= 128 * 4 && name.chars().count() <= 128 && !name.chars().any(char::is_control)
}

/// "0.3.1", "1.0.0-beta.2": what an app version looks like, nothing longer.
pub fn is_version(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

pub fn prefs_from_json(json: &str) -> Prefs {
    checked_prefs_from_json(json).unwrap_or_default()
}
/// Distinguish invalid storage from a valid opt-out for the I/O boundary.
pub fn checked_prefs_from_json(json: &str) -> Option<Prefs> {
    let v: Value = serde_json::from_str(json).ok()?;
    if v["version"].as_u64() != Some(1) {
        return None;
    }
    let github_hidden = match v.get("github_hidden") {
        None => Vec::new(),
        Some(hidden) => {
            let hidden = hidden.as_array()?;
            if hidden.len() > MAX_ACCOUNTS {
                return None;
            }
            hidden
                .iter()
                .map(|login| {
                    login
                        .as_str()
                        .filter(|s| is_valid_login(s))
                        .map(str::to_owned)
                })
                .collect::<Option<Vec<_>>>()?
        }
    };
    let updates = match v.get("updates") {
        None | Some(Value::Null) => None,
        Some(on) => Some(on.as_bool()?),
    };
    // A look, not a permission: an unknown mascot falls back to the default
    // instead of costing the user every other setting.
    let mascot = v
        .get("mascot")
        .and_then(Value::as_str)
        .filter(|m| is_mascot(m))
        .map(str::to_owned);
    // A look too: a broken color is the app's own again.
    let color = |key: &str| {
        v[key]
            .as_str()
            .filter(|c| is_color(c))
            .map(str::to_ascii_lowercase)
    };
    // A notice, not a permission: an unknown name is left out.
    let mut github_notices_off: Vec<String> = Vec::new();
    for name in v["github_notices_off"].as_array().into_iter().flatten() {
        if let Some(name) = name.as_str().filter(|n| is_notice_switch(n)) {
            if !github_notices_off.iter().any(|n| n == name) {
                github_notices_off.push(name.to_owned());
            }
        }
    }
    Some(Prefs {
        github: v["github"].as_bool()?,
        github_hidden,
        github_notices_off,
        updates,
        mascot,
        sound: v.get("sound").and_then(Value::as_bool),
        lively: v.get("lively").and_then(Value::as_bool),
        launch_at_login: v.get("launch_at_login").and_then(Value::as_bool),
        island_position: v["island_position"]
            .as_str()
            .filter(|s| is_position(s))
            .map(str::to_owned),
        // Off the edge, or the middle itself: the middle.
        island_offset: v["island_offset"]
            .as_f64()
            .filter(|o| is_offset(*o) && *o != CENTER),
        island_screen: v["island_screen"]
            .as_str()
            .filter(|s| is_screen_name(s))
            .map(str::to_owned),
        last_version: v["last_version"]
            .as_str()
            .filter(|s| is_version(s))
            .map(str::to_owned),
        language: v["language"]
            .as_str()
            .filter(|s| is_language(s))
            .map(str::to_owned),
        color_main: color("color_main"),
        color_body: color("color_body"),
        color_bandana: color("color_bandana"),
        opening: v.get("opening").and_then(Value::as_bool),
        opening_sound: v.get("opening_sound").and_then(Value::as_bool),
        box_layout: v["box_layout"]
            .as_str()
            .filter(|s| is_box_layout(s))
            .map(str::to_owned),
        working: v["working"]
            .as_str()
            .filter(|s| is_working_look(s))
            .map(str::to_owned),
        mascot_size: v["mascot_size"]
            .as_str()
            .filter(|s| is_mascot_size(s))
            .map(str::to_owned),
        join_notices: v.get("join_notices").and_then(Value::as_bool),
        sound_family: v["sound_family"]
            .as_str()
            .filter(|s| is_sound_family(s))
            .map(str::to_owned),
        sound_volume: v["sound_volume"]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&n| n <= MAX_VOLUME),
        sound_for: v["sound_for"]
            .as_str()
            .filter(|s| is_sound_scope(s))
            .map(str::to_owned),
        quiet_hours: v.get("quiet_hours").and_then(Value::as_bool),
        task_lead: MEETING_LEADS
            .into_iter()
            .find(|&n| v["task_lead"].as_u64() == Some(n.into())),
        task_again: URGENT_AGAIN
            .into_iter()
            .find(|&n| v["task_again"].as_u64() == Some(n.into())),
        task_quiet: v.get("task_quiet").and_then(Value::as_bool),
        warn_memory: v.get("warn_memory").and_then(Value::as_bool),
        warn_disk: v.get("warn_disk").and_then(Value::as_bool),
        warn_left: v.get("warn_left").and_then(Value::as_bool),
        warn_disk_under: DISK_UNDER
            .into_iter()
            .find(|&n| v["warn_disk_under"].as_u64() == Some(n.into())),
        disk_told: v["disk_told"].as_u64(),
        music: v.get("music").and_then(Value::as_bool),
        music_bars: v.get("music_bars").and_then(Value::as_bool),
        music_window: v.get("music_window").and_then(Value::as_bool),
        music_closes: v.get("music_closes").and_then(Value::as_bool),
        music_allowed: v["music_allowed"]
            .as_str()
            .filter(|s| s.len() <= 40)
            .map(str::to_owned),
        music_client: v["music_client"]
            .as_str()
            .filter(|id| crate::music::site::is_client_id(id))
            .map(str::to_owned),
        music_signed: v.get("music_signed").and_then(Value::as_bool),
        island_tabs: v["island_tabs"].as_array().and_then(|tabs| {
            let mut order: Vec<&str> = tabs.iter().map(Value::as_str).collect::<Option<_>>()?;
            // The Conversations tab went in 0.12.0 (#263): an order dragged before keeps the rest.
            if let Some(at) = order.iter().position(|&tab| tab == "chats") {
                order.remove(at);
            }
            kept_tab_order(&order)
        }),
        // A look too: a broken size is the size as it comes.
        island_size: match v["island_size"].as_array().map(Vec::as_slice) {
            Some([w, h]) => w
                .as_f64()
                .zip(h.as_f64())
                .and_then(|(w, h)| open_size(w, h)),
            _ => None,
        },
        island_side: v["island_side"].as_f64().and_then(side_width),
    })
}

pub fn prefs_to_json(prefs: &Prefs) -> String {
    serde_json::json!({"version":1,"github":prefs.github,"github_hidden":prefs.github_hidden,"github_notices_off":prefs.github_notices_off,"updates":prefs.updates,"mascot":prefs.mascot,"sound":prefs.sound,"lively":prefs.lively,"launch_at_login":prefs.launch_at_login,"island_position":prefs.island_position,"island_offset":prefs.island_offset,"island_screen":prefs.island_screen,"last_version":prefs.last_version,"language":prefs.language,"color_main":prefs.color_main,"color_body":prefs.color_body,"color_bandana":prefs.color_bandana,"opening":prefs.opening,"opening_sound":prefs.opening_sound,"box_layout":prefs.box_layout,"island_size":prefs.island_size,"island_side":prefs.island_side,"working":prefs.working,"mascot_size":prefs.mascot_size,"island_tabs":prefs.island_tabs,"join_notices":prefs.join_notices,"sound_family":prefs.sound_family,"sound_volume":prefs.sound_volume,"sound_for":prefs.sound_for,"quiet_hours":prefs.quiet_hours,"task_lead":prefs.task_lead,"task_again":prefs.task_again,"task_quiet":prefs.task_quiet,"warn_memory":prefs.warn_memory,"warn_disk":prefs.warn_disk,"warn_left":prefs.warn_left,"warn_disk_under":prefs.warn_disk_under,"disk_told":prefs.disk_told,"music":prefs.music,"music_bars":prefs.music_bars,"music_window":prefs.music_window,"music_closes":prefs.music_closes,"music_allowed":prefs.music_allowed,"music_client":prefs.music_client,"music_signed":prefs.music_signed})
        .to_string()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tasks_choices_round_trip_and_unknown_ones_are_the_factorys() {
        let p = Prefs {
            task_lead: Some(0),
            task_again: Some(15),
            task_quiet: Some(false),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        let odd = prefs_from_json(r#"{"version":1,"task_lead":7,"task_again":-5,"task_quiet":1}"#);
        assert_eq!(odd, Prefs::default());
    }

    #[test]
    fn the_warnings_choices_round_trip_and_unknown_ones_are_the_factorys() {
        let p = Prefs {
            warn_memory: Some(false),
            warn_disk: Some(true),
            warn_left: Some(true),
            warn_disk_under: Some(50),
            disk_told: Some(1_800_000_000_000),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        let odd = r#"{"version":1,"warn_memory":1,"warn_disk_under":7,"disk_told":"x"}"#;
        assert_eq!(prefs_from_json(odd), Prefs::default());
    }

    #[test]
    fn a_dragged_island_offset_round_trips_and_a_broken_one_is_the_middle() {
        let p = Prefs {
            island_offset: Some(0.25),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        for stored in ["1.5", "-0.1", "0.5", "\"left\"", "null"] {
            let json = format!(r#"{{"version":1,"github":true,"island_offset":{stored}}}"#);
            let p = prefs_from_json(&json);
            assert!(p.github, "{stored} cost the other settings");
            assert_eq!(p.island_offset, None, "{stored}");
        }
    }

    #[test]
    fn a_dragged_island_size_round_trips_and_a_broken_one_is_as_it_comes() {
        let p = Prefs {
            island_size: Some([720.0, 640.0]),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        for stored in ["[720]", "[\"a\", 3]", "[460, 440]", "{}", "null"] {
            let json = format!(r#"{{"version":1,"github":true,"island_size":{stored}}}"#);
            let p = prefs_from_json(&json);
            assert!(p.github, "{stored} cost the other settings");
            assert_eq!(p.island_size, None, "{stored}");
        }
    }

    #[test]
    fn the_language_round_trips_and_follows_the_system_until_picked() {
        for language in [None, Some("en".to_owned()), Some("pt".to_owned())] {
            let p = Prefs {
                language,
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        // An unknown one keeps the other preferences, and follows the system.
        let odd = prefs_from_json(r#"{"version":1,"github":true,"language":"fr"}"#);
        assert!(odd.github && odd.language.is_none());
        for (locale, expected) in [
            ("pt-BR", "pt"),
            ("pt_PT.UTF-8", "pt"),
            ("PT", "pt"),
            ("en-US", "en"),
            ("fr-FR", "en"),
            ("", "en"),
            ("ptx", "en"),
        ] {
            assert_eq!(language_of_locale(locale), expected, "{locale}");
        }
        for (id, expected) in [
            (0x0416, "pt"),
            (0x0816, "pt"),
            (0x0409, "en"),
            (0x0c0a, "en"),
            (0, "en"),
        ] {
            assert_eq!(locale_of_langid(id), expected, "{id:#06x}");
        }
        let picked = Prefs {
            language: Some("en".into()),
            ..Prefs::default()
        };
        assert_eq!(language(&picked, "pt-BR"), "en");
        assert_eq!(language(&Prefs::default(), "pt-BR"), "pt");
    }
    #[test]
    fn preferences_round_trip_and_ignore_unknown_keys() {
        let p = Prefs {
            github: true,
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        assert_eq!(
            prefs_from_json(r#"{"version":1,"github":true,"other":42}"#),
            p
        );
    }
    #[test]
    fn hidden_accounts_round_trip_and_invalid_lists_are_rejected() {
        let p = Prefs {
            github: true,
            github_hidden: vec!["alice".into(), "Bob-2".into()],
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        for hidden in [
            serde_json::json!(null),
            serde_json::json!("alice"),
            serde_json::json!([1]),
            serde_json::json!(["-x"]),
            serde_json::json!(vec!["alice"; MAX_ACCOUNTS + 1]),
        ] {
            let json = serde_json::json!({"version":1,"github":true,"github_hidden":hidden});
            assert_eq!(prefs_from_json(&json.to_string()), Prefs::default());
        }
    }

    #[test]
    fn the_update_answer_round_trips_and_absent_means_not_asked() {
        for updates in [None, Some(false), Some(true)] {
            let p = Prefs {
                updates,
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        assert_eq!(
            prefs_from_json(r#"{"version":1,"github":false}"#).updates,
            None
        );
    }

    #[test]
    fn the_mascot_round_trips_and_an_unknown_one_keeps_the_rest() {
        let p = Prefs {
            github: true,
            mascot: Some("owl".into()),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        let unknown = prefs_from_json(r#"{"version":1,"github":true,"mascot":"dragon"}"#);
        assert!(unknown.github);
        assert_eq!(unknown.mascot, None);
        assert!(MASCOTS.contains(&DEFAULT_MASCOT));
        assert!(MASCOTS.contains(&NEW_INSTALL_MASCOT));
        for name in MASCOTS {
            let json = format!(r#"{{"version":1,"github":false,"mascot":"{name}"}}"#);
            assert_eq!(prefs_from_json(&json).mascot.as_deref(), Some(name));
        }
    }

    #[test]
    fn the_look_round_trips_and_a_broken_color_keeps_the_rest() {
        let p = Prefs {
            github: true,
            color_main: Some("#f9a8d4".into()),
            color_body: Some("#1e293b".into()),
            color_bandana: Some("#fde047".into()),
            opening: Some(false),
            opening_sound: Some(false),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        // The mascot swap of an older version: read past, and gone once saved again.
        let old =
            prefs_from_json(r#"{"version":1,"github":true,"opening":false,"opening_swap":false}"#);
        assert!(old.github);
        assert_eq!(old.opening, Some(false));
        assert!(!prefs_to_json(&old).contains("opening_swap"));
        let json = r##"{"version":1,"github":true,"color_main":"red","color_body":"#FFF000","color_bandana":7,"opening":"no"}"##;
        let broken = prefs_from_json(json);
        assert!(broken.github);
        assert_eq!(broken.color_main, None);
        // Saved as the color input gives it: lowercase.
        assert_eq!(broken.color_body.as_deref(), Some("#fff000"));
        assert_eq!(broken.color_bandana, None);
        assert_eq!(broken.opening, None);
        // The file stays under what `load` reads, with everything set.
        let full = Prefs {
            github_hidden: (0..crate::github::MAX_ACCOUNTS)
                .map(|i| format!("{}{i}", "a".repeat(37)))
                .collect(),
            mascot: Some("monogram".into()),
            island_position: Some("bottom-right".into()),
            island_screen: Some("é".repeat(128)),
            last_version: Some("10.10.10-beta.10".into()),
            language: Some("pt".into()),
            github_notices_off: crate::notices::NOTICE_SWITCHES.map(String::from).to_vec(),
            box_layout: Some("field".into()),
            island_size: Some([1234.5, 678.25]),
            working: Some("mascot".into()),
            mascot_size: Some("large".into()),
            island_tabs: kept_tab_order(&["prs", "notices", "agents", "atlantis"]),
            join_notices: Some(false),
            sound_family: Some("glass".into()),
            sound_volume: Some(100),
            sound_for: Some("needs".into()),
            quiet_hours: Some(true),
            ..p
        };
        assert!(prefs_to_json(&full).len() < 4096);
    }

    #[test]
    fn the_box_layout_round_trips_and_an_unknown_one_is_the_row() {
        for layout in BOX_LAYOUTS {
            let p = Prefs {
                github: true,
                box_layout: Some(layout.into()),
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        let unknown = prefs_from_json(r#"{"version":1,"github":true,"box_layout":"grid"}"#);
        assert!(unknown.github);
        assert_eq!(unknown.box_layout, None);
        assert!(!is_box_layout("Row"));
    }

    #[test]
    fn the_working_look_round_trips_and_an_unknown_one_is_the_ring() {
        for look in WORKING_LOOKS {
            let p = Prefs {
                github: true,
                working: Some(look.into()),
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        let unknown = prefs_from_json(r#"{"version":1,"github":true,"working":"sparkles"}"#);
        assert_eq!(unknown.working, None);
        assert!(!is_working_look("Ring"));
    }

    #[test]
    fn the_mascot_size_round_trips_and_an_unknown_one_is_small() {
        for size in MASCOT_SIZES {
            let p = Prefs {
                github: true,
                mascot_size: Some(size.into()),
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        let unknown = prefs_from_json(r#"{"version":1,"github":true,"mascot_size":"huge"}"#);
        assert_eq!(unknown.mascot_size, None);
        assert!(!is_mascot_size("Small"));
    }

    #[test]
    fn joining_notices_off_round_trips_and_a_broken_value_is_on() {
        let p = Prefs {
            github: true,
            join_notices: Some(false),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        let broken = prefs_from_json(r#"{"version":1,"github":true,"join_notices":"no"}"#);
        assert_eq!(broken.join_notices, None);
    }

    #[test]
    fn the_sound_picks_round_trip_and_broken_ones_are_the_factory_ones() {
        for family in SOUND_FAMILIES {
            for scope in SOUND_SCOPES {
                let p = Prefs {
                    github: true,
                    sound_family: Some(family.into()),
                    sound_volume: Some(35),
                    sound_for: Some(scope.into()),
                    quiet_hours: Some(true),
                    ..Prefs::default()
                };
                assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
            }
        }
        let silent = prefs_from_json(r#"{"version":1,"github":true,"sound_volume":0}"#);
        assert_eq!(silent.sound_volume, Some(0));
        let broken = prefs_from_json(
            r#"{"version":1,"github":true,"sound_family":"brass","sound_for":"some","quiet_hours":"yes"}"#,
        );
        // A broken pick is the factory one; the rest is kept.
        assert!(broken.github);
        assert_eq!(broken.sound_family, None);
        assert_eq!(broken.sound_for, None);
        assert_eq!(broken.quiet_hours, None);
        for volume in ["101", "256", "-1", "50.5", r#""80""#] {
            let json = format!(r#"{{"version":1,"github":true,"sound_volume":{volume}}}"#);
            let p = prefs_from_json(&json);
            assert!(p.github, "{volume}");
            assert_eq!(p.sound_volume, None, "{volume}");
        }
        assert!(!is_sound_family("Glass"));
        assert!(!is_sound_scope("All"));
    }

    #[test]
    fn github_notices_turned_off_round_trip_and_unknown_ones_are_left_out() {
        let p = Prefs {
            github: true,
            github_notices_off: vec!["merged".into(), "mention".into()],
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        let odd = prefs_from_json(
            r#"{"version":1,"github":true,"github_notices_off":["merged","review",7,"merged","Comment","assigned"]}"#,
        );
        assert!(odd.github);
        assert_eq!(odd.github_notices_off, ["merged", "assigned"]);
        let broken = prefs_from_json(r#"{"version":1,"github":true,"github_notices_off":"all"}"#);
        assert!(broken.github && broken.github_notices_off.is_empty());
        assert_eq!(crate::notices::NOTICE_SWITCHES.len(), 5);
    }

    #[test]
    fn a_dragged_tab_order_round_trips_and_a_broken_one_is_the_factory_one() {
        let dragged = ["prs", "notices", "agents", "atlantis"];
        let p = Prefs {
            github: true,
            island_tabs: kept_tab_order(&dragged),
            ..Prefs::default()
        };
        assert_eq!(p.island_tabs.as_deref().map(<[String]>::len), Some(4));
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        for broken in [
            r#"["prs","notices","agents"]"#,
            r#"["prs","prs","agents","atlantis"]"#,
            r#"["prs","notices","agents","atlantis","reviews"]"#,
            r#"["prs","notices","agents",5]"#,
            r#""prs""#,
        ] {
            let json = format!(r#"{{"version":1,"github":true,"island_tabs":{broken}}}"#);
            let read = prefs_from_json(&json);
            // Only the order is dropped, not the file.
            assert!(read.github && read.island_tabs.is_none(), "{broken}");
        }
        // The factory order is no choice: kept as none.
        assert!(is_tab_order(&ISLAND_TABS));
        assert_eq!(kept_tab_order(&ISLAND_TABS), None);
        assert!(!is_tab_order(&["notices", "agents", "prs", "Atlantis"]));
    }

    #[test]
    fn an_order_dragged_with_the_conversations_tab_keeps_the_rest() {
        let read = |order: &str| {
            let p = prefs_from_json(&format!(
                r#"{{"version":1,"github":true,"island_tabs":{order}}}"#
            ));
            assert!(p.github, "{order}");
            p.island_tabs
        };
        assert_eq!(
            read(r#"["prs","chats","notices","agents","atlantis"]"#),
            Some(vec![
                "prs".into(),
                "notices".into(),
                "agents".into(),
                "atlantis".into()
            ])
        );
        // What is left is the factory order: none kept.
        assert_eq!(
            read(r#"["notices","chats","agents","prs","atlantis"]"#),
            None
        );
        // Still each tab once: one missing, or the old tab twice.
        assert_eq!(read(r#"["prs","chats","notices","agents"]"#), None);
        assert_eq!(
            read(r#"["prs","chats","chats","notices","agents","atlantis"]"#),
            None
        );
    }

    #[test]
    fn launch_at_login_round_trips_and_absent_means_never_applied() {
        for launch_at_login in [None, Some(false), Some(true)] {
            let p = Prefs {
                launch_at_login,
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        let old = prefs_from_json(r#"{"version":1,"github":true}"#);
        assert!(old.github);
        assert_eq!(old.launch_at_login, None);
    }

    #[test]
    fn sound_round_trips_and_invalid_values_keep_the_other_preferences() {
        for sound in [None, Some(false), Some(true)] {
            let p = Prefs {
                github: true,
                sound,
                lively: sound.map(|on| !on),
                ..Prefs::default()
            };
            assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        }
        for json in [
            r#"{"version":1,"github":true}"#,
            r#"{"version":1,"github":true,"sound":"false"}"#,
            r#"{"version":1,"github":true,"lively":1}"#,
        ] {
            assert_eq!(
                checked_prefs_from_json(json),
                Some(Prefs {
                    github: true,
                    ..Prefs::default()
                })
            );
        }
    }

    #[test]
    fn island_placement_round_trips_and_invalid_fields_keep_other_preferences() {
        let prefs = Prefs {
            github: true,
            island_position: Some("bottom-right".into()),
            island_screen: Some("é".repeat(128)),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&prefs)), prefs);
        for (position, screen) in [
            (serde_json::json!("center"), serde_json::json!("Display\n")),
            (serde_json::json!(false), serde_json::json!("é".repeat(129))),
            (serde_json::json!([]), serde_json::json!(42)),
        ] {
            let json = serde_json::json!({
                "version": 1, "github": true, "island_position": position, "island_screen": screen,
            });
            assert_eq!(
                prefs_from_json(&json.to_string()),
                Prefs {
                    github: true,
                    ..Prefs::default()
                }
            );
        }
    }

    #[test]
    fn the_last_version_round_trips_and_an_invalid_one_keeps_the_rest() {
        let p = Prefs {
            github: true,
            last_version: Some("0.3.1".into()),
            ..Prefs::default()
        };
        assert_eq!(prefs_from_json(&prefs_to_json(&p)), p);
        for bad in [
            serde_json::json!(""),
            serde_json::json!("0.3.1\n"),
            serde_json::json!("1".repeat(33)),
            serde_json::json!(31),
        ] {
            let json = serde_json::json!({"version": 1, "github": true, "last_version": bad});
            let prefs = prefs_from_json(&json.to_string());
            assert!(prefs.github);
            assert_eq!(prefs.last_version, None);
        }
        assert!(is_version("1.0.0-beta.2+build.7"));
    }

    #[test]
    fn invalid_preferences_default_to_off() {
        for s in [
            "invalid",
            "{}",
            r#"{"version":2,"github":true}"#,
            r#"{"version":1,"github":"true"}"#,
            r#"{"version":1,"github":false,"updates":"yes"}"#,
        ] {
            assert_eq!(prefs_from_json(s), Prefs::default());
        }
    }
}
