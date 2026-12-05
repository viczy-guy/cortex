//! A suggestion from Settings → About (#250): the one thing Ferlo writes to
//! GitHub, an issue in its own repository, made only of what is checked here
//! (ADR 0007).

use serde::Deserialize;
use std::fmt;

/// Ferlo's repository: suggestions go nowhere else.
pub const REPO: &str = "viczy-guy/cortex";
/// The browser's new-issue page; `new_issue_params` fills its form in.
pub const NEW_ISSUE_URL: &str = "https://github.com/viczy-guy/cortex/issues/new";
/// The longest text, in characters (the page's field stops there too).
pub const MAX_TEXT: usize = 2000;
/// The longest address the browser's form is opened with: GitHub fails a
/// little past 6,500 characters (measured 2026-12-05).
pub const MAX_URL: usize = 6000;
/// How much of the text's first line the issue's title carries.
const TITLE_LINE: usize = 72;
/// Tells the repository's workflow an issue came from Ferlo: it adds the
/// label, which nobody outside the project may set through the API.
pub const MARKER: &str = "<!-- ferlo:suggestion -->";

/// What it is, as the page's three choices say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Idea,
    Broken,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TextError {
    Empty,
    TooLong,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "Write the suggestion first.",
            Self::TooLong => "The suggestion is too long.",
        })
    }
}

/// The text as it goes: line ends as `\n`, no other control character (nor
/// the ones that turn text around, which could disguise a title), no blank
/// lines around it.
pub fn clean_text(text: &str) -> Result<String, TextError> {
    if text.chars().count() > MAX_TEXT {
        return Err(TextError::TooLong);
    }
    let text: String = text
        .replace("\r\n", "\n")
        .chars()
        .map(|c| if c == '\r' { '\n' } else { c })
        .filter(|&c| c == '\n' || c == '\t' || !(c.is_control() || is_bidi_control(c)))
        .collect();
    match text.trim() {
        "" => Err(TextError::Empty),
        text => Ok(text.to_owned()),
    }
}

/// The embeddings, overrides and isolates of Unicode's bidirectional text.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// The issue's title: the kind, then the text's first line, cut at a word.
pub fn title(kind: &str, text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= TITLE_LINE {
        return format!("{kind}: {line}");
    }
    let head: String = line.chars().take(TITLE_LINE - 1).collect();
    let head = match head.rfind(' ') {
        Some(space) if head[..space].chars().count() >= TITLE_LINE / 2 => &head[..space],
        _ => &head,
    };
    format!("{kind}: {}…", head.trim_end())
}

/// The issue's body: the text, then the version and system under a line,
/// and the marker (an HTML comment: GitHub does not show it).
pub fn body(text: &str, about: &str) -> String {
    format!("{text}\n\n---\n\n{about}\n\n{MARKER}\n")
}

/// The browser's form (`.github/ISSUE_TEMPLATE/sugestao.yml`), filled in by
/// its fields' ids; without the text when it does not fit in the address.
pub fn new_issue_params<'a>(
    title: &'a str,
    text: Option<&'a str>,
    about: &'a str,
) -> Vec<(&'static str, &'a str)> {
    let mut params = vec![("template", "sugestao.yml"), ("title", title)];
    params.extend(text.map(|text| ("text", text)));
    params.push(("about", about));
    params
}

/// A sent suggestion's page.
pub fn issue_url(number: u64) -> String {
    format!("https://github.com/{REPO}/issues/{number}")
}

/// The number of the issue GitHub made, when its page is in Ferlo's
/// repository.
pub fn created(response: &str) -> Option<u64> {
    #[derive(Deserialize)]
    struct Created {
        number: u64,
        html_url: String,
    }
    let created: Created = serde_json::from_str(response).ok()?;
    (created.number > 0 && created.html_url == issue_url(created.number)).then_some(created.number)
}

/// The macOS version in `SystemVersion.plist`: "26.2".
pub fn product_version(plist: &str) -> Option<&str> {
    const KEY: &str = "<key>ProductVersion</key>";
    let rest = &plist[plist.find(KEY)? + KEY.len()..];
    let value = rest.trim_start().strip_prefix("<string>")?;
    let value = &value[..value.find("</string>")?];
    (!value.is_empty()
        && value.len() <= 16
        && value.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
    .then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_goes_with_plain_line_ends_and_no_blank_edges() {
        assert_eq!(
            clean_text("  \r\nfirst\r\nsecond\rthird\t!\u{7}\n\n").as_deref(),
            Ok("first\nsecond\nthird\t!")
        );
    }

    #[test]
    fn nothing_turns_the_text_around() {
        assert_eq!(
            clean_text("\u{202E}gnp.exe\u{2066}a\u{2069}\u{200F}").as_deref(),
            Ok("gnp.exea\u{200F}")
        );
    }

    #[test]
    fn an_empty_text_or_one_past_the_limit_is_refused() {
        assert_eq!(clean_text(" \n\t "), Err(TextError::Empty));
        assert_eq!(clean_text("\u{0}\u{1b}"), Err(TextError::Empty));
        let full = "é".repeat(MAX_TEXT);
        assert_eq!(clean_text(&full).as_deref(), Ok(full.as_str()));
        assert_eq!(clean_text(&format!("{full}x")), Err(TextError::TooLong));
    }

    #[test]
    fn the_title_is_the_kind_and_the_first_line() {
        assert_eq!(
            title("Ideia", "\n  Seria bom o Atlantis mostrar o plano  \nmais"),
            "Ideia: Seria bom o Atlantis mostrar o plano"
        );
    }

    #[test]
    fn a_long_first_line_is_cut_at_a_word() {
        let line = "palavra ".repeat(20);
        let made = title("Outro", &line);
        assert!(made.ends_with("palavra…"), "{made}");
        assert!(made.chars().count() <= "Outro: ".len() + TITLE_LINE);
        let word = "x".repeat(100);
        let made = title("Idea", &word);
        assert_eq!(made, format!("Idea: {}…", "x".repeat(TITLE_LINE - 1)));
        // Letters, not bytes: a space early on is no place to cut, accents or not.
        let accented = format!("{} {}", "ç".repeat(26), "é".repeat(80));
        let made = title("Ideia", &accented);
        assert_eq!(made.chars().count(), "Ideia: ".len() + TITLE_LINE);
    }

    #[test]
    fn the_body_carries_the_version_and_the_marker() {
        let made = body("o som não toca", "Ferlo 0.12.0 · macOS 26.2");
        assert!(made.starts_with("o som não toca\n\n---\n\nFerlo 0.12.0 · macOS 26.2"));
        assert!(made.contains(MARKER));
    }

    #[test]
    fn the_form_is_filled_in_by_its_fields_ids() {
        let params = new_issue_params("Ideia: a", Some("a"), "Ferlo 0.12.0");
        assert_eq!(
            params,
            [
                ("template", "sugestao.yml"),
                ("title", "Ideia: a"),
                ("text", "a"),
                ("about", "Ferlo 0.12.0")
            ]
        );
        let without = new_issue_params("Ideia: a", None, "Ferlo 0.12.0");
        assert!(without.iter().all(|(name, _)| *name != "text"));
    }

    #[test]
    fn only_an_issue_in_ferlos_repository_counts_as_sent() {
        let ok = r#"{"number":312,"html_url":"https://github.com/viczy-guy/cortex/issues/312","title":"x"}"#;
        assert_eq!(created(ok), Some(312));
        let elsewhere = r#"{"number":312,"html_url":"https://github.com/other/cortex/issues/312"}"#;
        assert_eq!(created(elsewhere), None);
        let other_number =
            r#"{"number":3,"html_url":"https://github.com/viczy-guy/cortex/issues/312"}"#;
        assert_eq!(created(other_number), None);
        assert_eq!(
            created(r#"{"number":0,"html_url":"https://github.com/viczy-guy/cortex/issues/0"}"#),
            None
        );
        assert_eq!(created("not json"), None);
    }

    #[test]
    fn the_macos_version_is_read_from_its_plist() {
        let plist = "<dict>\n\t<key>ProductName</key>\n\t<string>macOS</string>\n\t<key>ProductVersion</key>\n\t<string>26.2</string>\n</dict>";
        assert_eq!(product_version(plist), Some("26.2"));
        assert_eq!(
            product_version("<key>ProductVersion</key><string>26 beta</string>"),
            None
        );
        assert_eq!(
            product_version("<key>ProductName</key><string>macOS</string>"),
            None
        );
    }

    #[test]
    fn the_kinds_come_from_the_page_by_name() {
        assert_eq!(
            serde_json::from_str::<Kind>(r#""broken""#).ok(),
            Some(Kind::Broken)
        );
        assert!(serde_json::from_str::<Kind>(r#""bug""#).is_err());
    }
}
