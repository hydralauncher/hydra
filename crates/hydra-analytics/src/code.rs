//! An error's code: what kind of failure it was, read from its text. Only
//! codes from the fixed shapes below come out, never the text itself (it can
//! hold paths, game names and links). The web app reads the same codes
//! (`web/src/services/analytics/error-code.ts`).

use std::collections::HashSet;
use std::sync::OnceLock;

/// The longest `cloud_save_*` code.
const MAX_CODE_LEN: usize = 64;

/// Hydra's own `cloud_save_*` codes ([`set_known_codes`]).
static KNOWN: OnceLock<HashSet<&'static str>> = OnceLock::new();

/// The `cloud_save_*` codes written in the app's code (the `ERROR_CODES` of
/// hydra-cloud-save and hydra-emulators). Text of that shape counts as a code
/// only when it is one of them: anything else (a theme or a folder named like
/// one) never leaves the PC. Before this, no `cloud_save_*` text counts.
pub fn set_known_codes(codes: impl IntoIterator<Item = &'static str>) {
    let _ = KNOWN.set(codes.into_iter().collect());
}

/// `http_404`, `os_5`, `timeout`, `cloud_save_game_running`, ...
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ErrorCode(String);

/// Words in the text (lowercased) and the code they mean, first match wins.
const KINDS: &[(&str, &[&str])] = &[
    (
        "timeout",
        &[
            "timed out",
            "timeout",
            "econnaborted",
            "etimedout",
            "deadline has elapsed",
        ],
    ),
    (
        "dns",
        &[
            "dns error",
            "failed to lookup address",
            "no such host",
            "name or service not known",
            "getaddrinfo",
            "enotfound",
        ],
    ),
    (
        "tls",
        &["certificate", "tls handshake", "ssl", "invalidcertificate"],
    ),
    (
        "connection_lost",
        &[
            "connection reset",
            "broken pipe",
            "connection closed",
            "connection aborted",
            "unexpected eof",
            "econnreset",
            "socket closed",
        ],
    ),
    (
        "network",
        &[
            "err_network",
            "error sending request",
            "error trying to connect",
            "connection refused",
            "econnrefused",
            "network is unreachable",
            "network error",
            "networkerror",
            "failed to fetch",
        ],
    ),
    (
        "permission_denied",
        &["permission denied", "access is denied", "eacces", "eperm"],
    ),
    (
        "disk_full",
        &["no space left", "not enough space", "disk full", "enospc"],
    ),
    (
        "file_not_found",
        &[
            "no such file",
            "cannot find the file",
            "cannot find the path",
            "enoent",
            "file not found",
        ],
    ),
    (
        "not_logged_in",
        &["user not logged in", "usernotloggedin", "not signed in"],
    ),
    (
        "subscription_required",
        &[
            "active-subscription-required",
            "subscriptionrequired",
            "subscription required",
        ],
    ),
];

/// The codes of [`ErrorCode::is_connectivity`].
const CONNECTIVITY: &[&str] = &["timeout", "dns", "tls", "connection_lost", "network"];

/// Where an HTTP status follows (`Request failed with status code 404`,
/// reqwest's `HTTP status client error (404 Not Found)`).
const STATUS_BEFORE: &[&str] = &[
    "status code ",
    "status client error (",
    "status server error (",
    "status: ",
    "status ",
    "http ",
];

impl ErrorCode {
    /// The code in an error's text, if it has one of the known shapes: a
    /// `cloud_save_*` code, an HTTP status, an OS error number or a kind of
    /// failure from [`KINDS`].
    pub fn of_text(text: &str) -> Option<ErrorCode> {
        if let Some(code) = cloud_save_code(text) {
            return Some(code);
        }
        let lower = text.to_ascii_lowercase();
        if let Some(status) = STATUS_BEFORE
            .iter()
            .find_map(|before| number_after(&lower, before, 3, 3))
            .filter(|status| (100..=599).contains(status))
        {
            return Some(ErrorCode(format!("http_{status}")));
        }
        if let Some(number) = number_after(&lower, "(os error ", 1, 6) {
            return Some(ErrorCode(format!("os_{number}")));
        }
        KINDS
            .iter()
            .find(|(_, words)| words.iter().any(|w| lower.contains(w)))
            .map(|(code, _)| ErrorCode((*code).into()))
    }

    /// A code written in the app's code (`snake_case`), or `other` when it
    /// isn't shaped like one.
    pub fn named(code: &'static str) -> ErrorCode {
        let valid = !code.is_empty()
            && code.len() <= MAX_CODE_LEN
            && code
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        ErrorCode(if valid { code } else { "other" }.into())
    }

    /// An API or download answer's status.
    pub fn http(status: u16) -> Option<ErrorCode> {
        (100..=599)
            .contains(&status)
            .then(|| ErrorCode(format!("http_{status}")))
    }

    /// No answer at all.
    pub fn network() -> ErrorCode {
        ErrorCode("network".into())
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// No answer from the other side: offline, DNS, TLS, a timeout or a
    /// dropped connection.
    pub(crate) fn is_connectivity(&self) -> bool {
        CONNECTIVITY.contains(&self.as_str())
    }

    /// [`Self::is_connectivity`] of a code that is only text by now.
    pub(crate) fn names_connectivity(code: &str) -> bool {
        CONNECTIVITY.contains(&code)
    }
}

/// One of Hydra's own `cloud_save_*` codes ([`set_known_codes`]), not a part
/// of a path or a file name.
fn cloud_save_code(text: &str) -> Option<ErrorCode> {
    const PREFIX: &str = "cloud_save_";
    let in_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '\\' | '/');
    let mut from = 0;
    while let Some(at) = text[from..].find(PREFIX).map(|i| from + i) {
        from = at + PREFIX.len();
        let starts_word = text[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !in_name(c) && c != '.');
        let code: String = text[at..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();
        let mut after = text[at + code.len()..].chars();
        let ends_word = match after.next() {
            None => true,
            // an extension (`cloud_save_x.txt`), not the end of a sentence
            Some('.') => after.next().is_none_or(|c| !in_name(c)),
            Some(c) => !in_name(c),
        };
        if starts_word
            && ends_word
            && code.len() > PREFIX.len()
            && code.len() <= MAX_CODE_LEN
            && KNOWN
                .get()
                .is_some_and(|known| known.contains(code.as_str()))
        {
            return Some(ErrorCode(code));
        }
    }
    None
}

/// The number of `min..=max` digits right after `before`, not followed by
/// another digit.
fn number_after(text: &str, before: &str, min: usize, max: usize) -> Option<u32> {
    let mut from = 0;
    while let Some(at) = text[from..].find(before).map(|i| from + i + before.len()) {
        from = at;
        let digits: String = text[at..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if (min..=max).contains(&digits.len()) {
            return digits.parse().ok();
        }
    }
    None
}
