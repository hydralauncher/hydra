//! The Blood of Dawnwalker (Rebel Wolves, Unreal Engine 5.5, Steam 3751260).
//!
//! Checked on 96 real snapshots (December 2026): every slot file has the
//! container header of `container.rs`, and every `.meta` file reads.
//!
//! Saves live in `%LOCALAPPDATA%/Dawnwalker/Saved/SaveGames/` (GOG:
//! `GOGSaveGames/`). Each save is three files with one stem:
//! - `<stem>.sav`: a `DSAV` container of Oodle Kraken chunks (`container.rs`).
//!   Stems: `ManualSave<n>` (no limit), `Autosave<n>` and `Quicksave<n>`
//!   (rings of 5), `FinalAutosave` and `ReturnToSafetyAutosave`. Hydra ships
//!   no Kraken decoder, so the world state inside (quests, facts, character,
//!   inventory, the game clock) is not read; only the header is.
//! - `<stem>.meta`: the save's summary as JSON (`meta.rs`): save time,
//!   in-game day, play time and versions.
//! - `<stem>.png`: the thumbnail. Not read.
//!
//! The default backup rule for Steam takes `SaveGames/*.sav` only, so most
//! snapshots and players have no `.meta`: the slots are still listed from
//! the container headers. A `.meta` is used only when it sits in the same
//! folder as its `.sav` and agrees with it: same stem, save type, save and
//! game version, written within 60 seconds of the `.sav`, and its local
//! `Date` within 15 hours of the `.sav` file time and within 60 seconds of
//! a whole quarter-hour time-zone offset from it. Corpus
//! snapshots also carry `.meta` files from an older backup of the same
//! folder; those fail the time check.
//!
//! Checked on the corpus, across each folder's saves ordered by `Date`: the
//! day never goes down; play time never grows faster than the wall clock
//! between two saves (by at most 2 s of rounding over 451 pairs; median
//! 0.86 of it); `SaveName` is the file stem and `Type`/`TypeString` match
//! the stem's kind on all 520 files.
//!
//! Not read:
//! - `RebelSettings.sav`, a GVAS map of options. The difficulty level and
//!   time limit options hold the same value in every corpus file, and the
//!   language indexes do not follow the game's `ERebelLanguage` order. The
//!   combat difficulty (`Game_Difficulty_Combat`, 0 to 4) has no confirmed
//!   names or order: five values against the four `ERebelGameDifficulty`
//!   names (and a custom preset), `Game_Difficulty_CombatAction` differs
//!   from it in 2 of 153 files, and 7 snapshots hold two settings files
//!   with different values. It is also the current setting, not a save's.
//! - Achievements: neither `.meta` nor `RebelSettings.sav` holds them (the
//!   `.sav` world state is not decoded). In the corpus only Steam
//!   emulators' own files (`achievements.ini`) do.
//! - `.meta` `Quest` (a GUID with no name table), `Source` and
//!   `SourceLocation` (developer names), `ActiveQuests` (the same on every
//!   file) and `WasSavingLocked` (meaning unknown).
//! - Whether a `FinalAutosave` exists: side quests write one too, and
//!   players keep saving after it, so it does not mean the finale.
//! - `RebelInput.sav` (key bindings), the `Config/*.ini` files and Steam
//!   emulator files.
//!
//! Sources (facts only, no code copied): the `DSAV` layout from
//! sonervous7/dawnwalker-lacra-quest-fix (GPL-3.0,
//! https://github.com/sonervous7/dawnwalker-lacra-quest-fix,
//! `src/dawnwalker_lacra/core.py`) and heeyblitz/dawnwalker-lacra-repair (no
//! license, https://github.com/heeyblitz/dawnwalker-lacra-repair); the
//! `ESaveType`, `ESaveMetadataKey`, `ESaveVersion` and `EGameVersion` names
//! from the reflection dump Dekita/DawnwalkerSDK (no license,
//! https://github.com/Dekita/DawnwalkerSDK); the `.meta` wrapper and key
//! names from lucashort7/tbdw-autosave (MIT up to v2.4.0,
//! https://github.com/lucashort7/tbdw-autosave, `tools/saves.py`).

mod container;
mod document;
mod meta;

use std::cmp::Reverse;

use crate::source::SaveFile;
use document::*;

pub const GAME: crate::Game = crate::Game {
    slug: "the-blood-of-dawnwalker",
    contract_version: 1,
    steam_app_ids: &["3751260"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slot files are 0.06-0.9 MB; only the header is read.
const MAX_SLOT_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Real `.meta` files are 0.4-0.6 KB.
const MAX_META_BYTES: u64 = 64 * 1024;
const MAX_SLOTS: usize = 256;
/// Slot files looked at, read or not.
const MAX_CANDIDATES: usize = 2048;
/// A `.meta` is written right after its `.sav`: within half a second on
/// every one of the 520 corpus pairs.
const MAX_META_LAG_MS: i64 = 60 * 1000;
/// The `.meta` `Date` is local time; the `.sav` time is UTC. Time zones span
/// UTC-12 to UTC+14.
const MAX_ZONE_OFFSET_MS: i64 = 15 * 60 * 60 * 1000;
/// Time zones are whole quarter hours from UTC.
const ZONE_STEP_MS: i64 = 15 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Manual,
    Auto,
    Quick,
    FinalAuto,
    ReturnToSafety,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Auto => "auto",
            Self::Quick => "quick",
            Self::FinalAuto => "final_auto",
            Self::ReturnToSafety => "return_to_safety",
        }
    }

    /// The `ESaveType` the game writes in the `.meta` for this kind.
    fn save_type(self) -> i64 {
        match self {
            Self::Manual => 0,
            Self::Auto => 1,
            Self::FinalAuto => 2,
            Self::ReturnToSafety => 3,
            Self::Quick => 5,
        }
    }
}

type Fingerprint = (String, u64, Option<i64>, [u8; container::HEADER_BYTES]);

/// A file of one save: its folder, stem (lower case) and file.
struct Entry<'a> {
    folder: String,
    stem: String,
    file: &'a SaveFile,
}

impl Entry<'_> {
    fn modified(&self) -> Option<i64> {
        self.file.modified_at_ms.filter(|at| *at >= 0)
    }
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut savs: Vec<(Entry, Kind, Option<u32>)> = Vec::new();
    let mut metas: Vec<Entry> = Vec::new();
    for file in files {
        if savs.len() >= MAX_CANDIDATES || metas.len() >= MAX_CANDIDATES {
            break;
        }
        let name = file.file_name().to_ascii_lowercase();
        let (stem, is_meta) = if let Some(stem) = name.strip_suffix(".sav") {
            (stem, false)
        } else if let Some(stem) = name.strip_suffix(".meta") {
            (stem, true)
        } else {
            continue;
        };
        let Some((kind, index)) = classify(stem) else {
            continue;
        };
        let entry = Entry {
            folder: folder_key(file),
            stem: stem.to_owned(),
            file,
        };
        if is_meta {
            metas.push(entry);
        } else {
            savs.push((entry, kind, index));
        }
    }

    // One file per folder and stem: the newest.
    savs.sort_by(|(a, ..), (b, ..)| {
        (&a.folder, &a.stem)
            .cmp(&(&b.folder, &b.stem))
            .then_with(|| Reverse(a.modified()).cmp(&Reverse(b.modified())))
    });
    savs.dedup_by(|(next, ..), (kept, ..)| next.folder == kept.folder && next.stem == kept.stem);
    metas.sort_by(|a, b| {
        (&a.folder, &a.stem)
            .cmp(&(&b.folder, &b.stem))
            .then_with(|| Reverse(a.modified()).cmp(&Reverse(b.modified())))
    });
    metas.dedup_by(|next, kept| next.folder == kept.folder && next.stem == kept.stem);

    // Newest first, so the cap keeps the newest slots.
    savs.sort_by(|(a, ka, ia), (b, kb, ib)| {
        Reverse(a.modified())
            .cmp(&Reverse(b.modified()))
            .then_with(|| (ka, ia, &a.folder).cmp(&(kb, ib, &b.folder)))
    });

    let mut slots: Vec<Slot> = Vec::new();
    // Per slot: stem, size, file time and header, to spot the same file in
    // two folders (a copied or backed-up folder), which counts once.
    let mut seen: Vec<Fingerprint> = Vec::new();
    for (entry, kind, index) in &savs {
        if slots.len() >= MAX_SLOTS {
            break;
        }
        if entry.file.size > MAX_SLOT_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = entry.file.read_prefix(container::HEADER_BYTES as u64) else {
            continue;
        };
        let Some(header) = container::read_header(&bytes, entry.file.size) else {
            continue;
        };
        let Ok(head) = <[u8; container::HEADER_BYTES]>::try_from(bytes.as_slice()) else {
            continue;
        };
        let meta_of = || {
            metas
                .iter()
                .find(|meta| meta.folder == entry.folder && meta.stem == entry.stem)
                .and_then(|meta| read_meta(meta, entry, *kind, &header))
        };
        let fingerprint = (entry.stem.clone(), entry.file.size, entry.modified(), head);
        if let Some(at) = seen.iter().position(|known| *known == fingerprint) {
            // Keep the copy whose folder also has its `.meta`.
            if let Some(slot) = slots.get_mut(at)
                && slot.meta.is_none()
            {
                slot.meta = meta_of();
            }
            continue;
        }
        seen.push(fingerprint);

        let meta = meta_of();
        slots.push(Slot {
            kind: kind.name(),
            index: *index,
            file_modified_at_ms: entry.modified(),
            save_version: u32::from(header.save_version),
            game_version: u32::from(header.game_version),
            uncompressed_bytes: header.uncompressed_bytes,
            container_consistent: header.consistent,
            meta,
        });
    }
    if slots.is_empty() {
        return None;
    }
    serde_json::to_value(Document { slots }).ok()
}

/// The `.meta` of a slot, when it is that slot's.
fn read_meta(meta: &Entry, sav: &Entry, kind: Kind, header: &container::Header) -> Option<Meta> {
    if meta.file.size > MAX_META_BYTES {
        return None;
    }
    let bytes = meta.file.read_prefix(MAX_META_BYTES).ok()?;
    let read = meta::read(&bytes)?;
    let matches = read.save_name.eq_ignore_ascii_case(&sav.stem)
        && read.save_type == kind.save_type()
        && read.save_version == i64::from(header.save_version)
        && read.game_version == i64::from(header.game_version);
    if !matches {
        return None;
    }
    // Both files' times are needed to tell a stale `.meta` (kept from an
    // older save of the same name) from this save's own.
    let (Some(saved), Some(written)) = (sav.modified(), meta.modified()) else {
        return None;
    };
    if (written - saved).abs() > MAX_META_LAG_MS {
        return None;
    }
    // `Date` is the `.sav` time moved by the player's zone: a whole number
    // of quarter hours, give or take the write lag.
    let offset = read.saved_at_local_ms - saved;
    let off_step = offset.rem_euclid(ZONE_STEP_MS);
    if offset.abs() > MAX_ZONE_OFFSET_MS || off_step.min(ZONE_STEP_MS - off_step) > MAX_META_LAG_MS
    {
        return None;
    }
    Some(Meta {
        saved_at_local_ms: read.saved_at_local_ms.max(0),
        day: read.day,
        play_time_seconds: read.play_time_seconds,
        build_version: read.build_version,
    })
}

/// `manualsave<n>`, `autosave<n>`, `quicksave<n>`, `finalautosave`,
/// `returntosafetyautosave` (lower case): kind and `<n>`.
fn classify(stem: &str) -> Option<(Kind, Option<u32>)> {
    match stem {
        "finalautosave" => return Some((Kind::FinalAuto, None)),
        "returntosafetyautosave" => return Some((Kind::ReturnToSafety, None)),
        _ => {}
    }
    let numbered = [
        ("manualsave", Kind::Manual),
        ("autosave", Kind::Auto),
        ("quicksave", Kind::Quick),
    ];
    numbered.iter().find_map(|(prefix, kind)| {
        let digits = stem.strip_prefix(prefix)?;
        let valid = !digits.is_empty()
            && digits.len() <= 4
            && digits.bytes().all(|byte| byte.is_ascii_digit());
        if !valid {
            return None;
        }
        Some((*kind, Some(digits.parse().ok()?)))
    })
}

/// The save folder a file is in: its save location without a trailing file
/// pattern (`SaveGames/*.sav` and `SaveGames` are one folder), plus any
/// folder in its relative path. Lower case, `/` separators.
fn folder_key(file: &SaveFile) -> String {
    let raw = file.raw_path.replace('\\', "/");
    let raw = match raw.rsplit_once('/') {
        Some((head, last)) if last.contains('*') => head,
        _ => raw.as_str(),
    };
    let mut key = raw.trim_end_matches('/').to_ascii_lowercase();
    let parent = file.parent_dir().replace('\\', "/");
    if !parent.is_empty() {
        key.push('/');
        key.push_str(&parent.to_ascii_lowercase());
    }
    key
}
