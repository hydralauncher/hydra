//! Store data for Hydra.
//!
//! - [`steam`]: the Steam store API (`appdetails`), plus library artwork.
//! - [`epic`]: the Epic Games Store details (storefront GraphQL, Markdown).
//! - [`html`]: Steam's HTML (description, requirements, languages) converted
//!   into native blocks and CommonMark for GPUI's `StyledText`.

pub mod epic;
pub mod html;
pub mod steam;

/// Install the TLS crypto provider (ring).
/// Call once at startup before making HTTP requests.
pub fn init_tls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Shared blocking HTTP client. Use it from worker threads only.
///
/// One client for the whole app: a `reqwest::blocking::Client` owns a runtime
/// thread and a connection pool, so building one per call cost a thread and a
/// fresh TCP + TLS handshake every time. Clones share both.
pub fn http_client() -> reqwest::blocking::Client {
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .expect("HTTP client")
        })
        .clone()
}
