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

#[cfg(target_os = "linux")]
fn page_handlers<'a>(builder: wry::WebViewBuilder<'a>, url: &str) -> wry::WebViewBuilder<'a> {
    let origin = origin_of(url);
    let nav_origin = origin.clone();
    builder
        .with_url(url)
        .with_background_color((0x12, 0x12, 0x12, 0xff))
        .with_devtools(true)
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            if origin_of(&request.uri().to_string()) != origin {
                return;
            }
            let message = request.into_body();
            crate::ui_thread::invoke(move |cx| super::on_message(&message, cx));
        })
        .with_navigation_handler(move |url: String| {
            let same = same_origin(&url, &nav_origin);
            if !same {
                open_outside(&url);
            }
            same || url == "about:blank"
        })
        .with_new_window_req_handler(|url, _| {
            open_outside(&url);
            wry::NewWindowResponse::Deny
        })
}

fn open_outside(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        crate::services::checkout::open_external(url);
    }
}
