//! The test runs (`tools/run-hidden.ps1`, the capture scripts, the Big Picture
//! and main window test hooks) start the whole app against the user's real
//! account and on the user's own machine. Test mode is on when
//! any of `HYDRA_BP_SIZE`, `HYDRA_BP_SCRIPT`, `HYDRA_MAIN_TEST` or
//! `HYDRA_MAIN_SCRIPT` is set, or `HYDRA_TEST_MODE=1` (which every test
//! script sets). While it is on:
//!
//! - [`skip`]: the calls the app makes on its own that write to the account
//!   or start server-side work for it (integration syncs, library pushes,
//!   achievement and playtime uploads, souvenir and screenshot uploads, the
//!   realtime socket) return early; reads still run.
//! - [`block`]: nothing starts an external process or a protocol handler:
//!   game launches (native, Wine / umu, Steam, Epic, emulators, ports),
//!   URL and folder opens, installers, update installs, process kills,
//!   power actions, and download starts and resumes are logged no-ops. The
//!   UI keeps its own state changes (a pressed button stays pressed).
//! - [`social_write_blocked`]: the API client refuses every write that
//!   reaches other people ([`reaches_other_people`]), even one a press
//!   started; the caller gets an error.
//!
//! A normal run (neither variable set) is unchanged.

use std::sync::{Mutex, OnceLock};

/// The test hooks' variables: any of them set (to anything) is a test run.
const TEST_HOOK_VARIABLES: [&str; 4] = [
    "HYDRA_BP_SIZE",
    "HYDRA_BP_SCRIPT",
    "HYDRA_MAIN_TEST",
    "HYDRA_MAIN_SCRIPT",
];

/// The explicit switch every test script sets.
const TEST_MODE_VARIABLE: &str = "HYDRA_TEST_MODE";

/// The gate itself, from a lookup of the environment.
fn gate(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    TEST_HOOK_VARIABLES.iter().any(|name| var(name).is_some())
        || var(TEST_MODE_VARIABLE).is_some_and(|value| {
            let value = value.to_string_lossy();
            let value = value.trim();
            value == "1" || value.eq_ignore_ascii_case("true")
        })
}

/// True in a test run (see the module header). Read once per process.
pub fn account_writes_blocked() -> bool {
    static BLOCKED: OnceLock<bool> = OnceLock::new();
    *BLOCKED.get_or_init(|| gate(|name| std::env::var_os(name)))
}

/// Records `what` in `seen`; true the first time only.
fn first_time(seen: &mut Vec<String>, what: &str) -> bool {
    if seen.iter().any(|s| s == what) {
        return false;
    }
    seen.push(what.to_string());
    true
}

fn note(verb: &str, what: &str) {
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if first_time(&mut seen, what) {
        log::info!("test mode: {verb} {what}");
    }
}

/// An automatic account write: true (and logged once per `what`) in a test
/// run, where the caller returns early.
pub fn skip(what: &str) -> bool {
    if !account_writes_blocked() {
        return false;
    }
    note("skipped", what);
    true
}

/// An external process or protocol handler: true (and logged once per
/// `what`) in a test run, where the caller does nothing instead.
pub fn block(what: &str) -> bool {
    if !account_writes_blocked() {
        return false;
    }
    note("blocked", what);
    true
}

/// An API write that reaches other people: friend requests (send, accept,
/// ignore, cancel, remove a friend), blocks and unblocks, reports, chat
/// messages and receipts, likes and comments on another user's screenshots
/// or souvenirs (everything written under `/users/`), reviews (posts,
/// votes, answers) and the release notes' reactions and comments
/// (`/changelogs/`). Reads never match, nor do POSTs that only read.
pub fn reaches_other_people(method: &str, path: &str) -> bool {
    if method.eq_ignore_ascii_case("get") {
        return false;
    }
    let path = path.split('?').next().unwrap_or(path);
    path.starts_with("/profile/friend-requests")
        || path.starts_with("/profile/friends")
        || path.starts_with("/profile/chats")
        || path.starts_with("/users/")
        || path.contains("/reviews")
        || path.starts_with("/changelogs/")
        || path.ends_with("/report")
}

/// The API client's check before a write: true (and logged once per method
/// and path) in a test run when the write reaches other people, where the
/// client answers with an error instead of sending it. Every button that
/// sends one (another user's hero actions, the friends window, the
/// notifications' friend requests) still runs its own error path.
pub fn social_write_blocked(method: &str, path: &str) -> bool {
    reaches_other_people(method, path) && block(&format!("social write {method} {path}"))
}

/// The account writes only a press sends (none runs on its own): favorite /
/// unfavorite, add to library (`POST /profile/games`, and the ROM import's
/// `POST /profile/games/batch`), every collection write (create, rename,
/// delete, a collection's game order), the collections a game is in, hide and
/// conceal, remove from library, reset achievements, the emulation saves' uploads and
/// deletions, any screenshot write (likes, comments, settings,
/// removal), and reading or deleting the account's notifications. The legacy backups (`/profile/games/artifacts`), which Hydra
/// doesn't send, stay on the list.
pub fn is_pressed_account_write(method: &str, path: &str) -> bool {
    if method.eq_ignore_ascii_case("get") {
        return false;
    }
    let path = path.split('?').next().unwrap_or(path);
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let favorite = matches!(
        parts.as_slice(),
        ["profile", "games", _, _, "favorite" | "unfavorite"]
    );
    // POST /profile/games, and the ROM import's `sync_profile_batch`
    let add = (path == "/profile/games" || path == "/profile/games/batch")
        && method.eq_ignore_ascii_case("post");
    // create, rename, delete and order
    let collection = matches!(parts.as_slice(), ["profile", "games", "collections", ..]);
    let organize = matches!(
        parts.as_slice(),
        ["profile", "games", _, _, "collection" | "conceal" | "hide"]
    );
    let remove = method.eq_ignore_ascii_case("delete")
        && matches!(parts.as_slice(), ["profile", "games", shop, _] if *shop != "achievements");
    let reset =
        method.eq_ignore_ascii_case("delete") && path.starts_with("/profile/games/achievements/");
    favorite
        || add
        || collection
        || organize
        || remove
        || reset
        || path.starts_with("/profile/games/artifacts")
        || path.starts_with("/profile/emulation-saves")
        || path.starts_with("/screenshots")
        || path.starts_with("/profile/notifications")
}

/// The API client's check for [`is_pressed_account_write`]: true (logged
/// once per method and path) in a test run, where the client answers with
/// an error instead. Tests never press these; this is the second line.
pub fn pressed_write_blocked(method: &str, path: &str) -> bool {
    is_pressed_account_write(method, path) && block(&format!("account write {method} {path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_writes_are_pressed_account_writes() {
        for (method, path) in [
            ("PATCH", "/profile/notifications/abc/read"),
            ("PATCH", "/profile/notifications/all/read"),
            ("DELETE", "/profile/notifications/abc"),
            ("DELETE", "/profile/notifications/all"),
        ] {
            assert!(is_pressed_account_write(method, path), "{method} {path}");
        }
        assert!(!is_pressed_account_write(
            "GET",
            "/profile/notifications?filter=all"
        ));
    }

    #[test]
    fn collection_and_visibility_writes_are_pressed_account_writes() {
        for (method, path) in [
            ("POST", "/profile/games/collections"),
            ("PUT", "/profile/games/collections/abc"),
            ("DELETE", "/profile/games/collections/abc"),
            ("PUT", "/profile/games/collections/abc/order"),
            ("PUT", "/profile/games/steam/620/collection"),
            ("PUT", "/profile/games/steam/620/conceal"),
            ("DELETE", "/profile/games/steam/620/conceal"),
            ("PUT", "/profile/games/steam/620/hide"),
            ("DELETE", "/profile/games/steam/620/hide"),
        ] {
            assert!(is_pressed_account_write(method, path), "{method} {path}");
        }
        assert!(!is_pressed_account_write(
            "GET",
            "/profile/games/collections"
        ));
    }

    #[test]
    fn answering_a_friend_request_reaches_other_people() {
        assert!(reaches_other_people(
            "PATCH",
            "/profile/friend-requests/abc"
        ));
    }
}
