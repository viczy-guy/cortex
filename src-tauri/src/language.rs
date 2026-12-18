//! The language of every text (#154): the one picked in Settings, else the
//! system's. The webviews translate their own texts; Rust only draws the
//! menu-bar item, a window title, a suggestion's kind (its issue's title),
//! the line a review from the island ends with (#91) and the questions the
//! system asks (#311).

use crate::question::Question;
use cortex_core::{
    prefs::{language, Prefs},
    suggestion::Kind,
};

/// The language shown now: "en" or "pt".
pub fn current(prefs: &Prefs) -> &'static str {
    language(prefs, &system_locale())
}

/// The Settings window's title.
pub fn settings_title(lang: &str) -> &'static str {
    if lang == "pt" {
        "Ajustes do Ferlo"
    } else {
        "Ferlo Settings"
    }
}

/// The menu-bar item's three entries (macOS).
#[cfg(target_os = "macos")]
pub fn menu_texts(lang: &str) -> (&'static str, &'static str, &'static str) {
    if lang == "pt" {
        ("Ajustes…", "Enviar sugestão…", "Encerrar o Ferlo")
    } else {
        ("Settings…", "Send a suggestion…", "Quit Ferlo")
    }
}

/// A suggestion's kind, first in its issue's title (#250): the page's words.
pub fn suggestion_kind(lang: &str, kind: Kind) -> &'static str {
    match (lang == "pt", kind) {
        (true, Kind::Idea) => "Ideia",
        (true, Kind::Broken) => "Algo não funciona",
        (true, Kind::Other) => "Outro",
        (false, Kind::Idea) => "Idea",
        (false, Kind::Broken) => "Something doesn't work",
        (false, Kind::Other) => "Other",
    }
}

/// The last line of a review sent from the island (#91): Ferlo sent it.
pub fn review_mark(lang: &str) -> &'static str {
    if lang == "pt" {
        "Enviado pelo [Ferlo](https://github.com/viczy-guy/cortex)."
    } else {
        "Sent with [Ferlo](https://github.com/viczy-guy/cortex)."
    }
}

/// What the browser shows once you answered on Spotify's page (#315).
pub fn back_to_ferlo(lang: &str) -> String {
    let (title, text) = if lang == "pt" {
        (
            "Pronto por aqui",
            "Volte para o Ferlo. Pode fechar esta aba.",
        )
    } else {
        ("Done here", "Go back to Ferlo. You may close this tab.")
    };
    format!("<!doctype html><html lang=\"{lang}\"><meta charset=\"utf-8\"><title>Ferlo</title><body style=\"margin:18vh auto;max-width:26em;padding:0 1em;font:17px/1.5 system-ui;text-align:center\"><h1>{title}</h1><p>{text}</p>")
}

pub struct Words {
    pub title: &'static str,
    pub text: String,
    pub yes: &'static str,
    pub no: &'static str,
}

/// What the system asks before you are less protected (#311).
pub fn question(lang: &str, question: Question) -> Words {
    let pt = lang == "pt";
    let (title, text, yes) = match (question, pt) {
        (Question::Unhook, true) => (
            "Desligar o Claude Code do Ferlo?",
            "Os pedidos dele deixam de aparecer na ilha: você volta a responder só no terminal. Uma cópia do arquivo é salva antes.".into(),
            "Desligar",
        ),
        (Question::Unhook, false) => (
            "Disconnect Claude Code from Ferlo?",
            "Its requests stop showing on the island: you answer them only in the terminal again. A copy of the file is saved first.".into(),
            "Disconnect",
        ),
        (Question::Quit, true) => (
            "Encerrar o Ferlo?",
            "As conversas e o terminal abertos por ele param, e os pedidos dos agentes deixam de aparecer na ilha.".into(),
            "Encerrar",
        ),
        (Question::Quit, false) => (
            "Quit Ferlo?",
            "The conversations and the terminal it opened stop, and the agents' requests no longer show on the island.".into(),
            "Quit",
        ),
        (Question::Look(folder), true) => (
            "Deixar a Limpeza olhar esta pasta?",
            format!("{folder}\n\nO que der para refazer nela volta a aparecer na lista. Nada sai sem você marcar e confirmar."),
            "Deixar",
        ),
        (Question::Look(folder), false) => (
            "Let Cleanup look into this folder?",
            format!("{folder}\n\nWhat can be made again in it shows on the list again. Nothing goes unless you mark it and confirm."),
            "Let it",
        ),
    };
    Words {
        title,
        text,
        yes,
        no: if pt { "Cancelar" } else { "Cancel" },
    }
}

/// The first of the user's preferred languages, as macOS lists them
/// ("pt-BR"); empty when it cannot be read.
#[cfg(target_os = "macos")]
fn system_locale() -> String {
    use std::ffi::{c_char, c_void, CStr};
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    let mut buffer = [0 as c_char; 64];
    // SAFETY: the array comes from a Copy function and is released once; its
    // first value is borrowed from it while it lives; the buffer is ours, with
    // its size, and CFStringGetCString writes a terminated string or fails.
    unsafe {
        let languages = CFLocaleCopyPreferredLanguages();
        if languages.is_null() {
            return String::new();
        }
        let mut locale = String::new();
        if CFArrayGetCount(languages) > 0 {
            let first = CFArrayGetValueAtIndex(languages, 0);
            if !first.is_null()
                && CFStringGetCString(first, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0
            {
                locale = CStr::from_ptr(buffer.as_ptr())
                    .to_string_lossy()
                    .into_owned();
            }
        }
        CFRelease(languages);
        locale
    }
}

/// Windows' display language.
#[cfg(windows)]
fn system_locale() -> String {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: no arguments, a plain query.
    let id = unsafe { GetUserDefaultUILanguage() };
    cortex_core::prefs::locale_of_langid(id).into()
}

/// The locale the desktop session runs in.
#[cfg(not(any(target_os = "macos", windows)))]
fn system_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}
