//! The check before a link from page content opens in the browser: only web
//! pages may open. Other schemes (`file:`, custom app protocols) can start
//! programs, and some links come from other users (chat messages).
//!
//! A caller opens a link with
//! `if let Some(url) = external_url_to_open(src) { open_external(&url) }`.
//! The main window's own `open_external` (hydra-gpui `services::checkout`)
//! also opens `steam://` and other links the app itself builds.

/// How much of a refused address is logged, in characters.
const LOGGED_ADDRESS_MAX_LENGTH: usize = 200;

/// The normalized address when `value` is an http or https URL, else
/// `None`.
pub fn parse_external_url(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

/// The check before opening `src`: the address to open, or `None` after
/// logging "Refused to open a non-web address externally" with the first
/// 200 characters of `src`.
pub fn external_url_to_open(src: &str) -> Option<String> {
    let url = parse_external_url(src);
    if url.is_none() {
        let logged: String = src.chars().take(LOGGED_ADDRESS_MAX_LENGTH).collect();
        log::warn!("Refused to open a non-web address externally {{ src: {logged:?} }}");
    }
    url
}
