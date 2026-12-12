//! Reads the files of one cloud save snapshot into a typed stats document for
//! that game: money, deaths, playtime, completion, map progress and every other
//! field the game's save format exposes.
//!
//! Each game lives in its own module under `games/` behind its own Cargo
//! feature. A game's document is that module's `serde` types serialized to
//! JSON; the same shape is the game's metadata contract on hydra-api, so a
//! change to a game's types is a contract change and bumps its
//! `contract_version`.
//!
//! Parsers never touch the network and only read the bytes they are given.
//! Save files come from the user's machine and are untrusted: every read is
//! bounds-checked and a parser panic is caught and treated as "nothing read".
//! A parser runs on the calling thread only and starts no threads, so it runs
//! at whatever priority the caller set.

#![cfg_attr(not(feature = "schemas"), allow(dead_code, unused_imports))]

pub mod bytes;
mod formats;
mod games;
pub mod source;
pub(crate) mod table_data;

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Serialize;

pub use source::{FileContent, SaveFile};

/// One game's parser.
pub struct Game {
    /// Stable slug, also the name of the game's contract on hydra-api.
    pub slug: &'static str,
    /// Bump when the same files would now give a different document: a new
    /// field, a renamed field, a fixed offset.
    pub contract_version: u32,
    pub steam_app_ids: &'static [&'static str],
    /// Reads every file of one snapshot. `None` when no file was recognized.
    pub parse: fn(&[SaveFile]) -> Option<serde_json::Value>,
    /// JSON Schema of the document `parse` emits; hydra-api validates uploads with it.
    #[cfg(feature = "schemas")]
    pub schema: fn() -> schemars::Schema,
}

#[cfg(feature = "schemas")]
#[cfg_attr(not(feature = "all-games"), allow(dead_code))]
pub(crate) fn schema_of<T: schemars::JsonSchema>() -> schemars::Schema {
    schemars::generate::SchemaSettings::default()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>()
}

/// The largest integer hydra-api reads exactly: it parses documents in
/// JavaScript and refuses a 64-bit field holding anything larger.
#[cfg_attr(not(feature = "all-games"), allow(dead_code))]
pub(crate) const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// `None` past [`MAX_SAFE_INTEGER`]: an unset or wrapped value, not a stat.
#[cfg_attr(not(feature = "all-games"), allow(dead_code))]
pub(crate) fn safe_u64(value: u64) -> Option<u64> {
    (value <= MAX_SAFE_INTEGER).then_some(value)
}

/// `None` past [`MAX_SAFE_INTEGER`] either way.
#[cfg_attr(not(feature = "all-games"), allow(dead_code))]
pub(crate) fn safe_i64(value: i64) -> Option<i64> {
    (value.unsigned_abs() <= MAX_SAFE_INTEGER).then_some(value)
}

/// The document one snapshot produces.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GameStats {
    pub game: &'static str,
    pub contract_version: u32,
    pub data: serde_json::Value,
}

/// Every game this build can read.
pub fn games() -> &'static [Game] {
    games::GAMES
}

pub fn find_game(shop: &str, object_id: &str) -> Option<&'static Game> {
    match shop {
        "steam" => games::GAMES
            .iter()
            .find(|game| game.steam_app_ids.contains(&object_id)),
        _ => None,
    }
}

/// Reads one snapshot. `None` when the game has no parser or nothing could be
/// read; a parser panic counts as nothing read.
pub fn parse(shop: &str, object_id: &str, files: &[SaveFile]) -> Option<GameStats> {
    parse_with_accounts(shop, object_id, files, &[], &[]).stats
}

/// What [`parse_with_accounts`] read.
pub struct Parsed {
    pub stats: Option<GameStats>,
    /// The account ids (SteamID64) that decrypted a file of this snapshot.
    /// A caller keeps them and passes them back as hints, so a later run
    /// skips the account search. Decryption inputs only: they never reach
    /// the document, and must not be logged or sent anywhere.
    pub accounts: Vec<u64>,
    /// Key fingerprints of encrypted files a search of the whole account
    /// space failed to open (an Epic copy, a foreign file). A caller keeps
    /// them and passes them back as keyless hints, so a later run skips that
    /// search; a file with another key still gets one. Kept like `accounts`:
    /// local only, never logged or sent.
    pub keyless: Vec<u64>,
}

/// [`parse`], with account ids (SteamID64) a parser whose saves are keyed to
/// the player's account tries before it searches for the key: ids an earlier
/// run returned in [`Parsed::accounts`]. Wrong or stale hints only cost a
/// failed check each.
pub fn parse_with_accounts(
    shop: &str,
    object_id: &str,
    files: &[SaveFile],
    account_hints: &[u64],
    keyless_hints: &[u64],
) -> Parsed {
    let Some(game) = find_game(shop, object_id) else {
        return Parsed {
            stats: None,
            accounts: Vec::new(),
            keyless: Vec::new(),
        };
    };
    let (data, accounts, keyless) = accounts::scope(account_hints, keyless_hints, || {
        catch_unwind(AssertUnwindSafe(|| (game.parse)(files)))
            .ok()
            .flatten()
    });
    Parsed {
        stats: data.map(|data| GameStats {
            game: game.slug,
            contract_version: game.contract_version,
            data,
        }),
        accounts,
        keyless,
    }
}

/// Account ids in and out of one parse, for parsers whose saves are keyed to
/// the player's account. They live in thread-locals for the length of one
/// [`parse_with_accounts`] call, which runs a parser on the calling thread
/// only, so `Game::parse` keeps one signature for every game.
/// The most account hints [`parse_with_accounts`] uses; a caller keeps no
/// more.
pub const MAX_ACCOUNT_HINTS: usize = accounts::MAX_HINTS;
/// The most keyless hints [`parse_with_accounts`] uses; a caller keeps no
/// more.
pub const MAX_KEYLESS_HINTS: usize = accounts::MAX_KEYLESS_HINTS;

pub(crate) mod accounts {
    use std::cell::RefCell;

    /// Hints kept per parse; more would only add failed checks.
    pub const MAX_HINTS: usize = 8;
    const MAX_OPENED: usize = 8;
    /// Keyless fingerprints kept per parse. A fingerprint belongs to one key
    /// and one file size class (slice count); a keyless set records all its
    /// files' fingerprints in one run, so this covers an install whose saves
    /// span up to 16 size classes before the oldest are forgotten.
    pub const MAX_KEYLESS_HINTS: usize = 16;
    const MAX_KEYLESS: usize = 8;

    thread_local! {
        static HINTS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        static OPENED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        static KEYLESS_HINTS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        static KEYLESS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    }

    /// Runs `parse` with `hints` available to [`hints`] and `keyless_hints`
    /// to [`keyless_known`], and returns what it passed to [`opened`] and
    /// [`keyless`]. All are cleared afterwards, panic or not (the caller
    /// catches the panic inside `parse`).
    pub fn scope<R>(
        hints: &[u64],
        keyless_hints: &[u64],
        parse: impl FnOnce() -> R,
    ) -> (R, Vec<u64>, Vec<u64>) {
        fill(&HINTS, hints, MAX_HINTS);
        fill(&KEYLESS_HINTS, keyless_hints, MAX_KEYLESS_HINTS);
        OPENED.with_borrow_mut(Vec::clear);
        KEYLESS.with_borrow_mut(Vec::clear);
        let result = parse();
        HINTS.with_borrow_mut(Vec::clear);
        KEYLESS_HINTS.with_borrow_mut(Vec::clear);
        (
            result,
            OPENED.with_borrow_mut(std::mem::take),
            KEYLESS.with_borrow_mut(std::mem::take),
        )
    }

    fn fill(list: &'static std::thread::LocalKey<RefCell<Vec<u64>>>, values: &[u64], max: usize) {
        list.with_borrow_mut(|list| {
            list.clear();
            for value in values {
                if !list.contains(value) && list.len() < max {
                    list.push(*value);
                }
            }
        });
    }

    /// The hints of the running parse, most recent first.
    #[cfg_attr(
        not(any(
            feature = "resident-evil-requiem",
            feature = "pragmata",
            feature = "onimusha-way-of-the-sword"
        )),
        allow(dead_code)
    )]
    pub fn hints() -> Vec<u64> {
        HINTS.with_borrow(Clone::clone)
    }

    /// Records an id that decrypted a file in the running parse, and makes
    /// it the first hint for the parse's later save sets, so one search
    /// serves every set of the same account.
    #[cfg_attr(
        not(any(
            feature = "resident-evil-requiem",
            feature = "pragmata",
            feature = "onimusha-way-of-the-sword"
        )),
        allow(dead_code)
    )]
    pub fn opened(id: u64) {
        OPENED.with_borrow_mut(|list| {
            if !list.contains(&id) && list.len() < MAX_OPENED {
                list.push(id);
            }
        });
        HINTS.with_borrow_mut(|list| {
            if !list.contains(&id) {
                list.insert(0, id);
                list.truncate(MAX_HINTS);
            }
        });
    }

    /// Whether an earlier run's whole-space search failed on a file with this
    /// key fingerprint (the caller's keyless hints).
    #[cfg_attr(
        not(any(
            feature = "resident-evil-requiem",
            feature = "pragmata",
            feature = "onimusha-way-of-the-sword"
        )),
        allow(dead_code)
    )]
    pub fn keyless_known(fingerprint: u64) -> bool {
        KEYLESS_HINTS.with_borrow(|list| list.contains(&fingerprint))
    }

    /// Records the key fingerprint of a file a whole-space search failed on.
    #[cfg_attr(
        not(any(
            feature = "resident-evil-requiem",
            feature = "pragmata",
            feature = "onimusha-way-of-the-sword"
        )),
        allow(dead_code)
    )]
    pub fn keyless(fingerprint: u64) {
        KEYLESS.with_borrow_mut(|list| {
            if !list.contains(&fingerprint) && list.len() < MAX_KEYLESS {
                list.push(fingerprint);
            }
        });
    }
}
