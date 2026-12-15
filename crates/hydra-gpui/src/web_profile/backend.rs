//! The web profile in the system webview (wry): WebView2 on Windows,
//! WebKitGTK on Linux, placed like the Hydra Cloud page (hydra_cloud_page*.rs).

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
pub const NAME: &str = "webview2";
#[cfg(windows)]
pub const LABEL: &str = "WebView2";

#[cfg(target_os = "linux")]
pub const NAME: &str = "webkitgtk";
#[cfg(target_os = "linux")]
pub const LABEL: &str = "WebKitGTK";

pub fn available() -> bool {
    true
}

fn same_origin(url: &str, origin: &str) -> bool {
    reqwest::Url::parse(url)
        .map(|u| u.origin().ascii_serialization() == origin)
        .unwrap_or(false)
}

fn origin_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_default()
}

fn open_outside(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        crate::services::checkout::open_external(url);
    }
}
