//! Settings → About → "Send a suggestion" (#250): the one write to GitHub,
//! on a click, to Ferlo's own repository, as the account the page names
//! (ADR 0007).

use crate::{
    github::{self, GhError, GithubState},
    language, prefs,
};
use cortex_core::suggestion::{self, Kind};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Manager};

/// One at a time: a second click while one is on its way never sends the
/// text twice.
static SENDING: AtomicBool = AtomicBool::new(false);

struct Sending;

impl Sending {
    fn start() -> Result<Self, String> {
        if SENDING.swap(true, Ordering::AcqRel) {
            Err("A suggestion is already being sent.".into())
        } else {
            Ok(Self)
        }
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        SENDING.store(false, Ordering::Release);
    }
}

/// What goes with every suggestion: "Ferlo 0.12.0 · macOS 26.2".
#[tauri::command]
pub fn suggestion_about(app: AppHandle) -> String {
    about(&app)
}

fn about(app: &AppHandle) -> String {
    format!("Ferlo {} · {}", app.package_info().version, system())
}

#[cfg(target_os = "macos")]
fn system() -> String {
    let path = std::path::Path::new("/System/Library/CoreServices/SystemVersion.plist");
    match crate::files::read_bounded(path, 64 * 1024)
        .ok()
        .flatten()
        .as_deref()
        .and_then(suggestion::product_version)
    {
        Some(version) => format!("macOS {version}"),
        None => "macOS".into(),
    }
}

// shortcut: no version on Windows and Linux; read it (RtlGetVersion,
// /etc/os-release) once a report from there needs it.
#[cfg(windows)]
fn system() -> String {
    "Windows".into()
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system() -> String {
    "Linux".into()
}

/// The kind's word in the app's language, for the issue's title.
fn kind_word(kind: Kind) -> &'static str {
    language::suggestion_kind(language::current(&prefs::load()), kind)
}

/// Sends it as an issue, as `login`: the issue's number.
#[tauri::command]
pub async fn suggestion_send(
    app: AppHandle,
    login: String,
    kind: Kind,
    text: String,
) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || send(&app, &login, kind, &text))
        .await
        .map_err(|e| e.to_string())?
}

fn send(app: &AppHandle, login: &str, kind: Kind, text: &str) -> Result<u64, String> {
    let text = suggestion::clean_text(text).map_err(|e| e.to_string())?;
    // The account the page named, while Ferlo reads it: never another one.
    if !app.state::<GithubState>().connected(login) {
        return Err("That GitHub account is not connected.".into());
    }
    let _sending = Sending::start()?;
    let gh = github::find_gh().ok_or("GitHub CLI not found")?;
    create(
        &gh,
        login,
        &suggestion::title(kind_word(kind), &text),
        &suggestion::body(&text, &about(app)),
    )
}

/// The issue, made as `login` in Ferlo's repository: its number.
fn create(gh: &Path, login: &str, title: &str, body: &str) -> Result<u64, String> {
    let token = github::account_token(gh, login).map_err(|GhError(e)| e)?;
    let endpoint = format!("repos/{}/issues", suggestion::REPO);
    // `-f` sends each value as it is: no `@file`, no placeholders.
    let title = format!("title={title}");
    let body = format!("body={body}");
    let response = github::run_gh(
        gh,
        &[
            "api",
            "--hostname",
            "github.com",
            "--method",
            "POST",
            &endpoint,
            "-f",
            &title,
            "-f",
            &body,
        ],
        Some(&token),
    )
    .map_err(|GhError(e)| e)?;
    suggestion::created(&response).ok_or_else(|| "unexpected response from gh".into())
}

/// The form in the browser, filled in, for whoever has no account connected.
#[tauri::command]
pub fn suggestion_browser(app: AppHandle, kind: Kind, text: String) -> Result<(), String> {
    let text = suggestion::clean_text(&text).map_err(|e| e.to_string())?;
    let title = suggestion::title(kind_word(kind), &text);
    let about = about(&app);
    // shortcut: a text of 2,000 accented letters makes an address GitHub may
    // refuse; "Copy text" still works. Open the empty form and copy the text
    // if anyone hits it.
    let url = tauri::Url::parse_with_params(
        suggestion::NEW_ISSUE_URL,
        suggestion::new_issue_params(&title, &text, &about),
    )
    .map_err(|e| e.to_string())?;
    github::open_in_browser(url.as_str())
}

/// A sent suggestion's page.
#[tauri::command]
pub fn suggestion_open(number: u64) -> Result<(), String> {
    if number == 0 {
        return Err("Unknown suggestion.".into());
    }
    github::open_in_browser(&suggestion::issue_url(number))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{os::unix::fs::PermissionsExt, path::PathBuf, sync::atomic::AtomicUsize};

    /// A `gh` that writes down each call (its arguments, and the token it
    /// was handed) and answers the write with `answer`.
    fn fake_gh(answer: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ferlo-suggestion-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("answer.json"), answer).unwrap();
        let gh = dir.join("gh");
        std::fs::write(
            &gh,
            "#!/bin/sh\n\
             here=$(dirname \"$0\")\n\
             { echo call; for a in \"$@\"; do printf '[%s]\\n' \"$a\"; done; \
               printf 'token=%s\\n' \"${GH_TOKEN:-none}\"; } >> \"$here/calls.txt\"\n\
             case \"$1\" in auth) echo gho_fake123 ;; api) cat \"$here/answer.json\" ;; esac\n",
        )
        .unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o700)).unwrap();
        gh
    }

    fn calls(gh: &Path) -> String {
        std::fs::read_to_string(gh.with_file_name("calls.txt")).unwrap()
    }

    #[test]
    fn a_suggestion_is_one_post_to_ferlos_repository_as_the_named_account() {
        let gh = fake_gh(
            r#"{"number":312,"html_url":"https://github.com/viczy-guy/cortex/issues/312"}"#,
        );
        let body = "@file {owner}\n\n---\n\nFerlo 0.12.0";
        assert_eq!(create(&gh, "ferlo-tester", "Ideia: a=b", body), Ok(312));
        let calls = calls(&gh);
        assert_eq!(calls.matches("call\n").count(), 2, "{calls}");
        // The token is read with none in hand, and only the write carries it.
        assert!(calls.contains(
            "[auth]\n[token]\n[--hostname]\n[github.com]\n[--user]\n[ferlo-tester]\ntoken=none\n"
        ));
        assert!(calls.contains(&format!(
            "[api]\n[--hostname]\n[github.com]\n[--method]\n[POST]\n\
             [repos/viczy-guy/cortex/issues]\n[-f]\n[title=Ideia: a=b]\n[-f]\n[body={body}]\n\
             token=gho_fake123\n"
        )));
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn an_issue_anywhere_else_is_not_a_sent_suggestion() {
        let gh = fake_gh(r#"{"number":5,"html_url":"https://github.com/other/repo/issues/5"}"#);
        assert_eq!(
            create(&gh, "ferlo-tester", "t", "b"),
            Err("unexpected response from gh".into())
        );
        assert_eq!(
            create(&gh, "-x", "t", "b"),
            Err("invalid GitHub login".into())
        );
        let _ = std::fs::remove_dir_all(gh.parent().unwrap());
    }

    #[test]
    fn a_second_send_waits_for_the_first() {
        let first = Sending::start().unwrap();
        assert_eq!(
            Sending::start().err().as_deref(),
            Some("A suggestion is already being sent.")
        );
        drop(first);
        assert!(Sending::start().is_ok());
    }
}
