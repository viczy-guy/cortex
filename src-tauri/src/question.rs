//! What leaves you less protected, asked by the system itself (#311): the
//! island approves commands and now holds Settings too, so a page alone never
//! lowers a guard. The window is the system's; no page can answer it.

use crate::{language, prefs};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

#[derive(Clone, Copy)]
pub enum Question<'a> {
    /// Claude Code stops asking through Ferlo.
    Unhook,
    Quit,
    /// Cleanup may look again into a folder it never entered.
    Look(&'a str),
}

/// One question at a time: asked again over one still open, it is a no.
static ASKING: AtomicBool = AtomicBool::new(false);

/// True only for a yes: closed, or not shown, is a no. Waited for on a
/// thread of its own: on the main one it would never be drawn.
pub async fn ask(app: &AppHandle, question: Question<'_>) -> bool {
    if ASKING.swap(true, Ordering::AcqRel) {
        return false;
    }
    let words = language::question(language::current(&prefs::load()), question);
    let app = app.clone();
    let yes = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(words.text)
            .title(words.title)
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                words.yes.into(),
                words.no.into(),
            ))
            .blocking_show()
    })
    .await
    .unwrap_or(false);
    ASKING.store(false, Ordering::Release);
    yes
}
