//! Balatro (Steam 2379780).
//!
//! The game keeps everything in `%AppData%/Balatro` (macOS:
//! `~/Library/Application Support/Balatro`):
//! - `settings.jkr`: game-wide settings, the active profile, the game version
//!   and the achievements the game itself recorded.
//! - `<n>/profile.jkr` for profile slots 1 to 3: career stats, high scores,
//!   per-deck and per-joker wins and losses by stake, usage counts, challenge
//!   progress and the profile name the player typed.
//! - `<n>/meta.jkr`: which collection items are unlocked, discovered and
//!   alerted.
//! - `<n>/save.jkr`: the run in progress, if any (deleted when a run ends).
//! - `<n>/unlock_notify.jkr`: unlocks the game has not announced yet, one key
//!   per line.
//!
//! Every file is a raw DEFLATE stream (LÖVE's `love.data.compress("string",
//! "deflate", ...)`, no zlib header) of a Lua table literal, `return {...}`,
//! written by the game's own serializer with `["key"]=value,` fields. There is
//! no checksum, no signature and no timestamp inside the files.
//!
//! Format and key meanings were confirmed on real saves and against public
//! facts. No code was copied; GPL and unlicensed sources were read for facts
//! only:
//! - A Lua dump of the 1.0.1o game (github.com/balatro-src/
//!   balatro-src-reverse-engineering, no license): key names, counter
//!   meanings, item lists, state numbers and limits.
//! - balatrowiki.org (CC BY-NC-SA 3.0): ante sizes, interest, achievements,
//!   poker hands, collection size, the English display names of every item
//!   (pages Jokers, Tarot/Planet/Spectral Cards, Vouchers, Decks, Stakes,
//!   Tags, Blinds and Antes, Booster Packs, Card Modifiers, Challenges,
//!   Achievements) and what each joker's numbers do.
//! - Malverk `utils/keys.lua` and VanillaRemade (both GPL-3.0): the vanilla
//!   key lists, to cross-check the dump.
//! - Steamodded (github.com/Steamodded/smods, GPL-3.0): the keys modded saves
//!   add (`wins_by_key`, `losses_by_key`, `last_choices`) and `naneinf`.
//! - LuaJIT 2.1 `lj_strfmt*.c` (MIT): number (`%.14g`) and `%q` formats.
//! - Profile readers balatrools and balatro-stats (no license),
//!   balatro-save-loader (MPL-2.0), balatrosettings samples (MIT) and the
//!   balatrobot state lists (no license and MIT): field names and states.
//!
//! Every list and bound is the vanilla 1.0.1 game's; mods break them on
//! purpose, and `checks.unknownKeys` / `checks.steamoddedFields` mark such
//! profiles.

mod checks;
mod profile;
mod run;
mod settings;
mod steam;
mod tables;

use serde::Serialize;
use serde_json::Value;

use crate::formats::lua_table::{self, Table};
use crate::{Game, SaveFile};

pub use profile::Profile;
pub use run::Run;
pub use settings::Settings;

pub const GAME: Game = Game {
    slug: "balatro",
    contract_version: 1,
    steam_app_ids: &["2379780"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// The largest real file is a mid-run `save.jkr` of a few tens of KiB.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_INFLATED_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Profile slots found, in slot order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub profiles: Vec<ProfileSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    /// Steam achievement state found next to the game (`achievements.ini`
    /// or `achievements.json`), when the snapshot has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_achievements: Option<steam::SteamAchievements>,
}

/// One of the three profile folders. Each part comes from its own file and is
/// absent when that file is missing or unreadable.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProfileSlot {
    /// 1, 2 or 3: the folder name.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub slot: u8,
    /// Whether `settings.jkr` names this slot as the profile in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<profile::Collection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<Run>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlock_notices: Option<profile::UnlockNotices>,
    /// Cross-field invariants of this slot, for anti-cheat.
    pub checks: checks::Checks,
}

/// Where a file came from, for every part of the document.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Source {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    /// The files hold no timestamp of their own; this is the file's.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
}

/// Declares an item reference: the raw id the save stores, bounded by
/// `$pattern`, and the English display name from `tables` (absent for an
/// item a mod adds).
macro_rules! item_ref {
    ($(#[$doc:meta])* $type:ident, $pattern:literal, $lookup:expr) => {
        $(#[$doc])*
        #[derive(Debug, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $type {
            #[cfg_attr(feature = "schemas", schemars(regex(pattern = $pattern)))]
            pub id: String,
            #[serde(skip_serializing_if = "Option::is_none")]
            #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
            pub name: Option<String>,
        }

        impl $type {
            pub fn new(id: String) -> Self {
                let lookup: fn(&str) -> Option<String> = $lookup;
                let name = lookup(&id);
                Self { id, name }
            }
        }
    };
}

fn item_name(id: &str) -> Option<String> {
    tables::name(id).map(str::to_owned)
}

item_ref!(
    /// Any collection key: jokers, consumables, vouchers, decks, blinds,
    /// tags, boosters, enhancements, editions, seals, placeholders, or a
    /// playing card key like `H_K` inside a booster pack.
    ItemRef,
    r"^[\s\S]{1,128}$",
    |id| item_name(id).or_else(|| tables::card_name(id))
);
item_ref!(VoucherRef, r"^v_[a-z0-9_]{1,64}$", item_name);
item_ref!(TagRef, r"^tag_[a-z0-9_]{1,64}$", item_name);
item_ref!(BlindRef, r"^bl_[a-z0-9_]{1,64}$", item_name);
item_ref!(BoosterRef, r"^p_[a-z0-9_]{1,64}$", item_name);
item_ref!(ChallengeRef, r"^c_[a-z0-9_]{1,64}$", item_name);
item_ref!(AchievementRef, r"^[a-z0-9_]{1,64}$", |id| {
    tables::achievement_name(id).map(str::to_owned)
});

/// Turns raw keys into references.
fn refs<T>(keys: Vec<String>, new: fn(String) -> T) -> Vec<T> {
    keys.into_iter().map(new).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Settings,
    Profile,
    Meta,
    Save,
    UnlockNotify,
    SteamAchievements,
}

fn parse(files: &[SaveFile]) -> Option<Value> {
    // Newest file per (slot, kind) when a snapshot carries copies.
    let mut chosen: Vec<(u8, Kind, &SaveFile)> = Vec::new();
    for file in files {
        let Some((slot, kind)) = classify(file) else {
            continue;
        };
        match chosen
            .iter_mut()
            .find(|(other_slot, other_kind, _)| *other_slot == slot && *other_kind == kind)
        {
            Some(entry) => {
                if file.modified_at_ms > entry.2.modified_at_ms {
                    entry.2 = file;
                }
            }
            None => chosen.push((slot, kind, file)),
        }
    }
    let find = |slot: u8, kind: Kind| {
        chosen
            .iter()
            .find(|(other_slot, other_kind, _)| *other_slot == slot && *other_kind == kind)
            .map(|(_, _, file)| *file)
    };

    let settings_table = find(0, Kind::Settings).and_then(|file| Some((file, read_lua(file)?)));
    let active_slot = settings_table
        .as_ref()
        .and_then(|(_, table)| table.i64("profile"));
    let settings = settings_table
        .as_ref()
        .map(|(file, table)| settings::read(source(file), table));

    let mut profiles = Vec::new();
    for slot in 1..=3u8 {
        let profile = find(slot, Kind::Profile)
            .and_then(|file| Some(profile::read(source(file), &read_lua(file)?)));
        let collection = find(slot, Kind::Meta)
            .and_then(|file| Some(profile::read_collection(source(file), &read_lua(file)?)));
        let run =
            find(slot, Kind::Save).and_then(|file| Some(run::read(source(file), &read_lua(file)?)));
        let unlock_notices = find(slot, Kind::UnlockNotify).and_then(|file| {
            profile::read_unlock_notices(source(file), &inflate(&read_bytes(file)?)?)
        });
        if profile.is_none() && collection.is_none() && run.is_none() && unlock_notices.is_none() {
            continue;
        }
        profiles.push(ProfileSlot {
            slot,
            active: active_slot.map(|active| active == i64::from(slot)),
            checks: checks::check(profile.as_ref(), collection.as_ref(), run.as_ref()),
            profile,
            collection,
            run,
            unlock_notices,
        });
    }
    let steam_achievements = find(0, Kind::SteamAchievements).and_then(|file| {
        let bytes = read_bytes(file)?;
        if file.file_name().to_ascii_lowercase().ends_with(".json") {
            steam::read_json(source(file), &bytes)
        } else {
            steam::read_ini(source(file), &bytes)
        }
    });
    if profiles.is_empty() && settings.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        profiles,
        settings,
        steam_achievements,
    })
    .ok()
}

/// `(0, Settings)` for `Balatro/settings.jkr`, `(n, kind)` for
/// `Balatro/<n>/<file>.jkr`. Copies the player made elsewhere (a `profile.jkr`
/// in the root, `meta .jkr`) are not read by the game and are skipped.
fn classify(file: &SaveFile) -> Option<(u8, Kind)> {
    let raw = file.raw_path.replace('\\', "/");
    let relative = file.relative_path.replace('\\', "/");
    // Some templates already end with the file itself.
    let full = if raw.ends_with(&format!("/{relative}")) {
        raw
    } else {
        format!("{raw}/{relative}")
    };
    let mut parts = full.rsplit('/').filter(|part| !part.is_empty());
    let name = parts.next()?.to_ascii_lowercase();
    if name == "achievements.ini" || name == "achievements.json" {
        return Some((0, Kind::SteamAchievements));
    }
    let parent = parts.next()?;
    if parent.eq_ignore_ascii_case("balatro") {
        return (name == "settings.jkr").then_some((0, Kind::Settings));
    }
    let slot = match parent {
        "1" => 1,
        "2" => 2,
        "3" => 3,
        _ => return None,
    };
    if !parts.next()?.eq_ignore_ascii_case("balatro") {
        return None;
    }
    let kind = match name.as_str() {
        "profile.jkr" => Kind::Profile,
        "meta.jkr" => Kind::Meta,
        "save.jkr" => Kind::Save,
        "unlock_notify.jkr" => Kind::UnlockNotify,
        _ => return None,
    };
    Some((slot, kind))
}

fn source(file: &SaveFile) -> Source {
    Source {
        file: file.relative_path.replace('\\', "/"),
        file_modified_at_ms: file.modified_at_ms,
    }
}

fn read_bytes(file: &SaveFile) -> Option<Vec<u8>> {
    if file.size > MAX_FILE_BYTES {
        return None;
    }
    file.read_prefix(MAX_FILE_BYTES).ok()
}

fn read_lua(file: &SaveFile) -> Option<Table> {
    let text = inflate(&read_bytes(file)?)?;
    match lua_table::parse(&text)? {
        lua_table::Value::Table(table) => Some(table),
        _ => None,
    }
}

/// Raw DEFLATE as the game writes it; a zlib-wrapped or plain-text file (some
/// save editors write those) is accepted too.
fn inflate(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.trim_ascii_start().starts_with(b"return") {
        return Some(bytes.to_vec());
    }
    miniz_oxide::inflate::decompress_to_vec_with_limit(bytes, MAX_INFLATED_BYTES)
        .or_else(|_| {
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, MAX_INFLATED_BYTES)
        })
        .ok()
}

/// A non-negative whole number; anything else (fractions, negatives, text)
/// is not a counter the game writes.
fn count(table: &Table, key: &str) -> Option<u64> {
    table.i64(key).and_then(|number| u64::try_from(number).ok())
}

fn int(table: &Table, key: &str) -> Option<i64> {
    table.i64(key)
}

/// Finite numbers only: JSON has no infinity.
fn finite(table: &Table, key: &str) -> Option<f64> {
    table.f64(key).filter(|number| number.is_finite())
}

fn text(table: &Table, key: &str) -> Option<String> {
    table
        .str(key)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(MAX_TEXT_CHARS).collect())
}

/// No key or name the game writes is longer; longer text is cut.
const MAX_TEXT_CHARS: usize = 128;

/// Keys of a `{["key"]=true,...}` set whose value is truthy, in file order.
fn true_keys(table: Option<&Table>, cap: usize) -> Vec<String> {
    table
        .into_iter()
        .flat_map(Table::named)
        .filter(|(_, value)| value.truthy())
        .take(cap)
        .map(|(key, _)| key.chars().take(MAX_TEXT_CHARS).collect())
        .collect()
}
