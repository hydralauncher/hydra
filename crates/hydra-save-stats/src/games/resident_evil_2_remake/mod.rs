//! Resident Evil 2 (2019 remake), Steam app 883710.
//!
//! Saves live in `win64_save/`: `data00-1.bin` (system: records, unlocks,
//! best clears), `data000.bin` (auto save), `data001Slot.bin` to
//! `data020Slot.bin` (manual slots) and `data021Slot.bin` (The Ghost
//! Survivors). Every file is an RE Engine DSSS container with "AutoStrong"
//! encryption (see `formats::re_engine_dsss`); the body is an object tree of
//! the game's manager save classes, found by the murmur3 hash of their type
//! and field names.
//!
//! Sources (facts re-implemented, licenses noted):
//! - mi5hmash/AutostrongSharp (MIT): container, cipher and the game's
//!   Blowfish tables (`key.rs`). <https://github.com/mi5hmash/AutostrongSharp>
//! - kvasszn/ree-save-editor (GPL-3.0, facts only): object tree layout, and
//!   its RE2 RSZ and enum dumps (`rszre2.json`, `enumsre2.json`) for type,
//!   field and enum names. <https://github.com/kvasszn/ree-save-editor>
//! - SirCabby/RE2CabbyCodes (GPL-3.0, facts only): what the record, clock and
//!   Ghost Survivors fields mean, the record and item names (`names.rs`).
//!   <https://github.com/SirCabby/RE2CabbyCodes>
//! - Game limits: 999 saves counted, 91 records, 15 Ghost Survivors records,
//!   20 inventory slots, 400 item box positions, 15 Mr. Raccoons, 2 hidden
//!   "Treasure Hunter" items (the in-game record texts and RE2CabbyCodes).

mod document;
mod key;
mod names;
mod read;

use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "resident-evil-2-remake",
    contract_version: 1,
    steam_app_ids: &["883710"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<document::Document>,
};

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    serde_json::to_value(read::document(files)?).ok()
}
