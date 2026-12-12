//! The Witcher 3: Wild Hunt (Steam 292030), base game, Hearts of Stone and
//! Blood and Wine, classic 1.x and next-gen 4.x/5.x saves.
//!
//! Saves live in `<Documents>/The Witcher 3/gamesaves/` as
//! `<Kind>_<a>_<b>_<c>.sav` (`ManualSave`, `AutoSave`, `QuickSave`,
//! `CheckPoint`) next to a `.png` screenshot; `b` and `c` are the local
//! save time packed in two words and `a` a key of the tracked quest.
//! `user.settings` / `dx12user.settings` and `mods.settings` sit one folder up.
//!
//! A `.sav` is an `SNFHFZLC` container of raw LZ4 chunks (`container.rs`)
//! around a `SAV3` token stream with a name table and a variable table at its
//! end (`payload.rs`); entity state, facts and the journal live in nested
//! object streams (`stream.rs`, `facts.rs`, `journal.rs`) and an entity's
//! items in a native record list after its stream (`inventory.rs`). The
//! format has no checksum.
//!
//! Players keep up to a few hundred saves of 0.1-3.5 MB that decompress to
//! up to ~14 MB, so every save gets a light read (the chunks under six small
//! header blocks and the tables) and only the newest save of each
//! playthrough (`saveInfo.playthroughId`), for the newest `MAX_DEEP`
//! playthroughs, is decoded in full.
//!
//! Format sources (facts only; no code copied):
//! - another-life-w3 (github.com/awarebayes/another-life-w3, MIT OR
//!   Apache-2.0): container and footer layout, token kinds, packed strings,
//!   item record layout, facts layout, the save-name time stamp, NG+ state.
//! - W3SavegameEditor (github.com/Atvaark/W3SavegameEditor, MIT): block and
//!   variable names (`saveInfo`, `gameProp`, Gwent manager, journal manager).
//! - Witcher3MissablesTracker (github.com/Fizable/Witcher3MissablesTracker,
//!   MIT code): journal entry and Gwent collection blocks. Its
//!   `data/route.json` (MIT per LICENSE-DATA.md) gives the quest titles and
//!   suggested levels in `quest_titles.rs`.
//! - GwentTracker (github.com/vishalgupta-git/GwentTracker, MIT) card catalog
//!   and card stats, checked against rfvgyhn/gwent-tracker (MIT): the card
//!   names in `gwent_cards.rs`.
//!
//! Every layout was checked on the corpus: all saves open, the block table
//! matches the top-level blocks, facts end on `EBDF` and item lists end on
//! their marker on every save version (64, 66, 67, 68).

mod container;
mod doc;
mod facts;
mod gwent_cards;
mod inventory;
mod journal;
mod payload;
mod quest_titles;
mod read;
mod settings;
mod stream;
mod tables;

use std::collections::BTreeSet;

use crate::source::SaveFile;

use doc::{Document, Integrity, Playthrough, SaveEntry, SaveKind, Settings, Slot};
use payload::Save;

pub const GAME: crate::Game = crate::Game {
    slug: "the-witcher-3",
    contract_version: 1,
    steam_app_ids: &["292030"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_DEEP: usize = 6;
const MAX_SAVE_ENTRIES: usize = 1024;
const LATEST_MS: i64 = 4_102_444_800_000;

/// What the file name tells.
struct Named {
    kind: SaveKind,
    key: Option<u32>,
    saved_at_ms: Option<i64>,
}

fn named(file_name: &str) -> Named {
    let stem = file_name
        .len()
        .checked_sub(4)
        .and_then(|cut| file_name.get(..cut))
        .unwrap_or(file_name);
    let parts: Vec<&str> = stem.split('_').collect();
    let kind = match parts.first().map(|p| p.to_ascii_lowercase()).as_deref() {
        Some("manualsave") => SaveKind::Manual,
        Some("autosave") => SaveKind::Auto,
        Some("quicksave") => SaveKind::Quick,
        Some("checkpoint") => SaveKind::Checkpoint,
        _ => SaveKind::Other,
    };
    let hex = |i: usize| parts.get(i).and_then(|p| u32::from_str_radix(p, 16).ok());
    let stamp = match (parts.len(), hex(2), hex(3)) {
        (4, Some(high), Some(low)) => Some((u64::from(high) << 32) | u64::from(low)),
        _ => None,
    };
    Named {
        kind,
        key: if parts.len() == 4 { hex(1) } else { None },
        saved_at_ms: stamp.and_then(read::stamp_ms),
    }
}

fn is_save(file: &SaveFile) -> bool {
    file.file_name().to_ascii_lowercase().ends_with(".sav")
}

fn modified(file: &SaveFile) -> Option<i64> {
    file.modified_at_ms
        .filter(|ms| (0..=LATEST_MS).contains(ms))
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut saves: Vec<(&SaveFile, Named)> = files
        .iter()
        .filter(|f| is_save(f))
        .map(|f| (f, named(f.file_name())))
        .collect();
    if saves.is_empty() {
        return None;
    }
    // Newest first: the name stamp, then the file time.
    saves.sort_by(|a, b| {
        (b.1.saved_at_ms, modified(b.0), b.0.file_name()).cmp(&(
            a.1.saved_at_ms,
            modified(a.0),
            a.0.file_name(),
        ))
    });
    let save_files = saves.len() as u32;
    saves.truncate(MAX_SAVE_ENTRIES);

    let mut entries: Vec<SaveEntry> = saves.iter().map(|(file, name)| light(file, name)).collect();

    // The newest readable save of each playthrough, newest playthroughs first.
    let mut seen = BTreeSet::new();
    let mut slots = Vec::new();
    for (index, (file, name)) in saves.iter().enumerate() {
        if slots.len() >= MAX_DEEP {
            break;
        }
        let Some(entry) = entries.get(index) else {
            break;
        };
        let key = match (&entry.playthrough_id, entry.playthrough_started_at_ms) {
            (Some(id), _) => id.clone(),
            (None, Some(started)) => started.to_string(),
            (None, None) => String::new(),
        };
        if !entry.readable || !seen.insert(key) {
            continue;
        }
        if let Some(slot) = deep(file, name) {
            slots.push(slot);
            if let Some(entry) = entries.get_mut(index) {
                entry.deep = true;
            }
        }
    }

    let document = Document {
        slots,
        saves: entries,
        save_files,
        settings: read_settings(files),
    };
    serde_json::to_value(document).ok()
}

fn light(file: &SaveFile, name: &Named) -> SaveEntry {
    let mut entry = SaveEntry {
        file: file.file_name().chars().take(255).collect(),
        kind: name.kind,
        saved_at_ms: name.saved_at_ms,
        file_modified_at_ms: modified(file),
        size_bytes: file.size.min(u64::from(u32::MAX)),
        tracked_quest_key: name.key,
        readable: false,
        playthrough_id: None,
        playthrough_started_at_ms: None,
        save_version: None,
        game_version: None,
        history_entries: None,
        play_time_seconds: None,
        engine_time_seconds: None,
        game_clock_seconds: None,
        world: None,
        new_game_plus_unlocked: None,
        new_game_plus_active: None,
        modded: None,
        deep: false,
    };
    let Ok(bytes) = file.read() else { return entry };
    let Some(save) = Save::open(&bytes, Some(read::LIGHT_BLOCKS)) else {
        return entry;
    };
    let common = read::common(&save);
    entry.readable = true;
    entry.save_version = Some(save.header[0]);
    entry.game_version = Some(save.header[1]);
    entry.history_entries = common.history.as_ref().map(|h| h.summary.entries);
    entry.playthrough_started_at_ms = common.history.as_ref().and_then(|h| h.first_ms);
    entry.playthrough_id = common.playthrough_id;
    entry.play_time_seconds = common.play_time_seconds;
    entry.engine_time_seconds = common.engine_time_seconds;
    entry.game_clock_seconds = common.game_clock_seconds;
    entry.world = common.world;
    entry.new_game_plus_unlocked = common.ngp_unlocked;
    entry.new_game_plus_active = common.ngp_active;
    entry.modded = common.mods.map(|m| m.modded);
    entry
}

fn deep(file: &SaveFile, name: &Named) -> Option<Slot> {
    let bytes = file.read().ok()?;
    let save = Save::open(&bytes, None)?;
    let common = read::common(&save);
    let mut streams_ok = true;
    let player = read::player(&save, &mut streams_ok);
    let horse = read::horse(&save, &mut streams_ok);
    let facts = read::facts(&save, &mut streams_ok);
    let journal = read::journal(&save);

    let history = common.history.as_ref();
    let integrity = Integrity {
        chunks: save.data.chunk_count as u32,
        chunks_ok: save.data.chunks_ok,
        chunk_offsets_consistent: save.data.end_offsets_consistent,
        footer_ok: save.checks.footer_ok,
        names_terminated: save.checks.names_terminated,
        block_table_matches: save.checks.rb_matches,
        spans_in_bounds: save.checks.spans_in_bounds,
        top_level_tiles: save.checks.top_level_tiles.unwrap_or(false),
        variables: save.span_count as u32,
        names: save.name_count() as u32,
        stream_headers_match: streams_ok,
        history_monotonic: history.map(|h| h.monotonic),
        history_count_matches: history.map(|h| h.count_matches),
        // The name is taken a few milliseconds before the history entry.
        history_matches_file_name: history.and_then(|h| {
            let last = read::stamp_ms(h.last_raw?)?;
            let named = name.saved_at_ms?;
            Some((last - named).abs() <= 2_000)
        }),
        facts_complete: facts.as_ref().map(|f| f.complete),
        inventory_complete: player
            .as_ref()
            .and_then(|p| p.inventory.as_ref())
            .map(|i| i.complete),
        player_found: player.is_some(),
    };
    let journal_read = journal;
    Some(Slot {
        file: file.file_name().chars().take(255).collect(),
        kind: name.kind,
        saved_at_ms: name.saved_at_ms,
        file_modified_at_ms: modified(file),
        size_bytes: file.size.min(u64::from(u32::MAX)),
        integrity,
        version: read::version(&save),
        playthrough: Playthrough {
            id: common.playthrough_id.clone(),
            started_at_ms: history.and_then(|h| h.first_ms),
            history: history.map(|h| h.summary.clone()),
        },
        time: read::times(&common),
        location: read::location(&save, &common, player.as_ref()),
        character: player.as_ref().and_then(read::character),
        inventory: player.as_ref().and_then(read::inventory),
        horse,
        story: journal_read
            .as_ref()
            .map(|j| j.story.clone())
            .unwrap_or_default(),
        journal: journal_read.map(|j| j.journal),
        gwent: read::gwent(&save),
        new_game_plus: read::new_game_plus(&common, facts.as_ref()),
        facts: facts.as_ref().map(read::facts_doc),
        map: read::map(&save),
        dlc: read::dlc(&save),
        mods: common.mods,
    })
}

fn read_settings(files: &[SaveFile]) -> Option<Settings> {
    // The newest of the DX11 and DX12 settings files.
    let user = files
        .iter()
        .filter(|f| {
            let name = f.file_name().to_ascii_lowercase();
            name == "user.settings" || name == "dx12user.settings" || name == "dx11user.settings"
        })
        .max_by_key(|f| (modified(f), f.file_name().len()))?;
    let bytes = user.read().ok()?;
    let mut out = settings::user_settings(user.file_name(), &bytes);
    if let Some(mods) = files
        .iter()
        .find(|f| f.file_name().eq_ignore_ascii_case("mods.settings"))
        .and_then(|f| f.read().ok())
    {
        out.mods = settings::mods(&mods);
    }
    Some(out)
}
