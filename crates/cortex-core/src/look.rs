//! The look the user picks in Personalization (#194): the main color, the
//! mascot's body and the bandana. The island stays black and each notice
//! keeps its color: those have a meaning.

/// The app's own colors, shown until the user picks others: the brand's
/// turquoise, the Sticker's dark body and its coral bandana (never red,
/// which means an error). The same values as `src/theme/tokens.css`.
pub const MAIN: &str = "#5eead4";
pub const BODY: &str = "#0b0d11";
pub const BANDANA: &str = "#fb7a59";
const BLACK: &str = "#0b0d11";
const WHITE: &str = "#ffffff";
/// Below this contrast (WCAG's ratio) the eyes vanish into the body.
const MIN_CONTRAST: f64 = 2.2;

/// What the windows draw with: each color as picked, or the app's own.
#[derive(Debug, Clone, PartialEq)]
pub struct Colors {
    pub main: String,
    pub body: String,
    pub bandana: String,
    /// The body as drawn: `body`, or black or white when the eyes would
    /// vanish into it.
    pub body_shown: String,
    /// The user picked the main color: it then paints every mascot at rest,
    /// not only the ones drawn with it.
    pub main_picked: bool,
}

pub fn colors(main: Option<&str>, body: Option<&str>, bandana: Option<&str>) -> Colors {
    let pick =
        |color: Option<&str>, own: &str| color.filter(|c| is_color(c)).unwrap_or(own).to_owned();
    let (shown_main, picked_body) = (pick(main, MAIN), pick(body, BODY));
    Colors {
        body_shown: shown_body(&shown_main, &picked_body).to_owned(),
        main_picked: main.is_some_and(is_color),
        main: shown_main,
        body: picked_body,
        bandana: pick(bandana, BANDANA),
    }
}

/// "#rrggbb", as `<input type="color">` gives it.
pub fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// WCAG's relative luminance, 0 (black) to 1 (white); 0 for what is not a color.
fn luminance(color: &str) -> f64 {
    if !is_color(color) {
        return 0.0;
    }
    let channel = |at: usize| {
        let v = f64::from(u8::from_str_radix(&color[at..at + 2], 16).unwrap_or(0)) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The body as drawn: the pick, or black or white when the eyes, in the
/// main color, would vanish into it.
pub fn shown_body<'a>(main: &str, body: &'a str) -> &'a str {
    if contrast(main, body) >= MIN_CONTRAST {
        body
    } else if luminance(main) > 0.3 {
        BLACK
    } else {
        WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_six_hex_digits_after_a_hash_are_a_color() {
        for good in ["#5eead4", "#FFFFFF", "#000000"] {
            assert!(is_color(good), "{good}");
        }
        for bad in [
            "5eead4",
            "#fff",
            "#5eead4ff",
            "#5eeadg",
            "red",
            "",
            "#5eead4;x",
            "#çç",
        ] {
            assert!(!is_color(bad), "{bad}");
        }
    }

    #[test]
    fn colors_are_the_picks_or_the_apps_own() {
        let own = colors(None, None, None);
        assert_eq!(
            (own.main.as_str(), own.body.as_str(), own.bandana.as_str()),
            (MAIN, BODY, BANDANA)
        );
        assert_eq!(own.body_shown, BODY);
        assert!(!own.main_picked);
        let picked = colors(Some("#fde047"), Some("#ffffff"), Some("not a color"));
        assert!(picked.main_picked);
        assert_eq!(picked.body, "#ffffff");
        assert_eq!(picked.body_shown, BLACK);
        assert_eq!(picked.bandana, BANDANA);
    }

    #[test]
    fn the_apps_own_colors_keep_the_picked_body() {
        assert_eq!(shown_body(MAIN, BODY), BODY);
        assert_eq!(shown_body(MAIN, "#1e293b"), "#1e293b");
        assert_eq!(shown_body("#f9a8d4", "#ffffff"), BLACK);
    }

    #[test]
    fn eyes_that_would_vanish_get_a_black_or_a_white_body() {
        // Light eyes on a light body: black. Dark eyes on a dark body: white.
        assert_eq!(shown_body("#fde047", "#ffffff"), BLACK);
        assert_eq!(shown_body("#5eead4", "#5eead4"), BLACK);
        assert_eq!(shown_body("#1e293b", "#0b0d11"), WHITE);
        assert_eq!(shown_body("#000000", "#000000"), WHITE);
        // What it falls back to is itself readable.
        for main in ["#fde047", "#1e293b", "#808080", "#5eead4"] {
            assert!(
                contrast(main, shown_body(main, main)) >= MIN_CONTRAST,
                "{main}"
            );
        }
    }
}
