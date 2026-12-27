#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(target_os = "macos"))]
pub const AVAILABLE: bool = true;

use reqwest::Url;

fn origin_of(url: &str) -> String {
    Url::parse(url)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default()
}

fn is_same_origin(url: &str, origin: &str) -> bool {
    !origin.is_empty() && origin_of(url) == origin
}

fn open_outside(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        crate::services::checkout::open_external(url);
    }
}

fn deliver(message: String) {
    crate::ui_thread::invoke(move |cx| super::on_message(&message, cx));
}

fn load_failed() {
    crate::ui_thread::invoke(super::load_failed);
}

fn request_redraw() {
    crate::ui_thread::invoke(super::redraw);
}
