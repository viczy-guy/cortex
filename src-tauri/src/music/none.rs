//! No Spotify to show outside a Mac, yet: the section is not there.

use std::sync::mpsc::Sender;
use std::time::Duration;

use super::Msg;

pub fn listen(_: Sender<Msg>) {}
pub fn installed() -> bool {
    false
}
pub fn running() -> bool {
    false
}
pub fn bytes() -> Option<u64> {
    None
}
pub fn tell(_: &str, _: Duration) -> Option<String> {
    None
}
pub fn open(_: bool) -> bool {
    false
}
pub fn show(_: &str) {}
pub fn hold(_: Duration) {}
pub fn hold_only(_: Option<Duration>) {}
pub fn quit() -> bool {
    false
}
pub fn random() -> Option<[u8; 32]> {
    None
}
pub fn sha256(_: &[u8]) -> Option<[u8; 32]> {
    None
}
pub fn keep(_: &str) -> bool {
    false
}
pub fn kept() -> Option<String> {
    None
}
pub fn is_kept() -> bool {
    false
}
pub fn forget() -> bool {
    true
}
