//! Ferlo's binary: the app is in the library (`lib.rs`), as in Tauri 2's
//! template.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cortex_app_lib::run();
}
