//! The people's photos (#90): downloaded with the system's `curl`, never by
//! the island's page; kept in a file and handed over as `data:` URLs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, Emitter};

use cortex_core::photos::{data_url, Face, Photos, MAX_PHOTOS, MAX_PHOTO_BYTES, MAX_PHOTO_FETCH};

/// Sent to the island when a photo arrives: every photo, by login.
pub const PHOTOS_EVENT: &str = "cortex://github-photos";
const PHOTOS_FILE: &str = "github-photos.json";
/// Every photo at its largest, with room for its login and time.
const MAX_PHOTOS_FILE_BYTES: u64 = (MAX_PHOTOS * (MAX_PHOTO_BYTES.div_ceil(3) * 4 + 120)) as u64;

/// The kept photos, read from their file on first use.
static PHOTOS: Mutex<Option<Photos>> = Mutex::new(None);

fn photos() -> MutexGuard<'static, Option<Photos>> {
    let mut photos = PHOTOS.lock().unwrap_or_else(|e| e.into_inner());
    if photos.is_none() {
        let path = crate::hooks::data_dir().map(|dir| dir.join(PHOTOS_FILE));
        let text = path
            .ok()
            .and_then(|path| crate::files::read_bounded(&path, MAX_PHOTOS_FILE_BYTES).ok())
            .flatten();
        *photos = Some(
            text.map(|text| Photos::from_json(&text))
                .unwrap_or_default(),
        );
    }
    photos
}

/// The photos for the island as it starts, by login in lower case.
#[tauri::command]
pub fn github_photos() -> BTreeMap<String, String> {
    photos().as_ref().map(Photos::urls).unwrap_or_default()
}

/// The system's `curl`: part of macOS and of Windows 10 and later; on
/// Linux, where distributions put it. Without it, initials.
fn curl() -> Option<PathBuf> {
    #[cfg(windows)]
    let found = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("curl.exe"))
        .filter(|path| path.is_file());
    #[cfg(not(windows))]
    let found = ["/usr/bin/curl", "/bin/curl"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file());
    found
}

/// One picture, no bigger than `max` bytes, or none; from that address only,
/// wherever it may send.
pub fn picture(url: &str, max: usize) -> Option<String> {
    download(&curl()?, url, max, "0")
}

/// One photo, over HTTPS only, small and quick, or none.
fn download(curl: &Path, url: &str, bytes: usize, moves: &str) -> Option<String> {
    let max = bytes.to_string();
    let args = [
        // First, or curl reads the user's own settings (~/.curlrc).
        "--disable",
        "--silent",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-redirs",
        moves,
        "--connect-timeout",
        "5",
        "--max-time",
        "10",
        "--max-filesize",
        max.as_str(),
        "--url",
        url,
    ];
    let (ok, read, _) = crate::github::gh_output(curl, &args, None).ok()?;
    if ok {
        data_url(&read, bytes)
    } else {
        None
    }
}

/// Downloads under way: a check never waits for them, nor starts more.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Downloads the photos among `faces` that are due beside the checks, and
/// tells the island when one arrived.
pub fn fetch_soon(app: &AppHandle, faces: Vec<Face>) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::Release);
        }
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _done = Done;
        if let Some(photos) = fetch(&faces, crate::state::now_ms()) {
            let _ = app.emit(PHOTOS_EVENT, photos);
        }
    });
}

/// Downloads the photos among `faces` that are due, a few at a time; every
/// photo when one arrived, for the island.
fn fetch(faces: &[Face], now_ms: u64) -> Option<BTreeMap<String, String>> {
    let due = photos().as_ref()?.due(faces, now_ms, MAX_PHOTO_FETCH);
    if due.is_empty() {
        return None;
    }
    let curl = curl();
    let read: Vec<(String, Option<String>)> = due
        .into_iter()
        .map(|face| {
            let curl = curl.as_deref();
            let photo = curl.and_then(|curl| download(curl, &face.url, MAX_PHOTO_BYTES, "3"));
            (face.key, photo)
        })
        .collect();
    let mut guard = photos();
    let kept = guard.as_mut()?;
    let before = kept.urls();
    for (login, photo) in read {
        kept.record(&login, photo, now_ms);
    }
    let saved = crate::hooks::data_dir().and_then(|dir| {
        crate::files::write_private(&dir.join(PHOTOS_FILE), kept.to_json().as_bytes())
            .map_err(|e| e.to_string())
    });
    if let Err(err) = saved {
        eprintln!("cortex: GitHub photos not kept: {err}");
    }
    let after = kept.urls();
    (after != before).then_some(after)
}
