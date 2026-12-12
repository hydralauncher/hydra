//! PRAGMATA (Steam 3357650).
//!
//! Saves live in `remote/win64_save/` (Steam Cloud `userdata/<id>/3357650/`
//! or an emulator's save folder; some snapshots hold the files without that
//! folder), one DSSS "Mandarin" file per role:
//! - `data00-1.bin`: the system save (unlocked achievements, acquired DLC,
//!   campaign clears, the New Game+ and Continue+ clear flags, total run
//!   time).
//! - `data000.bin` and `data001Slot.bin` up: game saves, one per slot. Each
//!   holds a header (save time, play time, difficulty, new-game mode, chapter
//!   caption) and the game state: chapters, the `DatabaseManager` counters
//!   (kills, items, missions, and from the items two collectible kinds: REMs
//!   and Training Data), deaths, inventory, weapons, perks. Which slots the
//!   game writes on its own is not known, so slots are not labelled auto or
//!   manual.
//!
//! The encryption is Requiem's with PRAGMATA's stream seed (see
//! `formats/re_engine_mandarin.rs`): the key derives from the owner's
//! SteamID64. Candidate ids, in order: the snapshot's store user id, ids in
//! emulator config files of the same snapshot, ids an earlier run found (the
//! caller's account hints, reported as `recovered`), then ids found by
//! searching the 32-bit account space on a file no known id opens (how
//! Steam-emulator saves, which carry no id, are opened; a found id is reused
//! for the rest of the set and returned to the caller as a hint for the next
//! run). The search runs on the calling thread. A candidate is accepted only
//! when the first slice's CityHash64 matches. Ids are decryption inputs only
//! and never reach the document. Files no candidate opens still report their
//! container checks.
//!
//! Left out because real saves do not bear out a meaning:
//! - `_LapCount` and `_CurrentCampaignPlaythroughCount` (0 on every real save,
//!   Continue+ runs included), `ChapterFlagContext.FailedCount`, the "Trial"
//!   best time (always 0), archive `TotalGet` (collectibles), the
//!   `GuiManager` counters (`_MissionNum`, `_FigureNum`, ... totals or "new"
//!   badges) and `_NowStatusUpgradeMaxLevel`.
//! - The weapon and perk `_Unlock` flags: `false` on equipped and levelled
//!   weapons and perks.
//! - Mission `RecordTime` (0 or one frame on many cleared missions) and
//!   `RecordScore` (0 on every cleared mission).
//! - Assortment `TotalBuy` (0 on every shop entry while players spend), and
//!   `DifficultyLevelSystem.RankPoint` (signed, mostly below 0; meaning
//!   unknown).
//! - A count of cleared main chapters: chapter statuses go back to `Start`
//!   after a clear, and some `chp_m*` chapters are never `Cleared` even on
//!   finished campaigns.
//! - Which menu difficulty (Easiest, Standard, Lunatic) each internal one is:
//!   real saves show only `Easy` and `Normal`.
//! - The other collectible kinds guides count (Safe Boxes, Pure Lunum
//!   pickups, Mods, Storage Expanders, Cartridge Holders, Mini Cabins, Escape
//!   Hatches) and sector progress: nothing ties them to items or props in the
//!   save, and the Pure Lunum item's `TotalGet` runs past the guides' 21
//!   pickups (it counts rewards too).
//!
//! Sources (facts only unless noted):
//! - mi5hmash/MandarinJuice (MIT): the container, the encryption and the
//!   PRAGMATA profile (seed, flavor 0x10, SteamID64 shift).
//! - seifhassine/REasy (MIT): `rszpragmata.json`, the class and field names.
//! - kvasszn/ree-save-editor (GPL-3.0, facts only): the id names hashed into
//!   `names.rs`, from `strings_pragmata.txt`.
//! - kagenocookie/REE-Lib-Resources (MIT): `app.ObjectiveState`,
//!   `app.AppRegion`.
//! - dzxrly/PRAGMATA-MaximumTimeLimit (MIT): the mission menu order, the
//!   extra missions and the training sims' opening items, the Training Data
//!   (`missionuserdata.user.3.json`).
//! - vaultic13/neuro-pragmata (MIT): the REM ("Earth") items are `It10010`
//!   up, not `It10000`.
//! - Steam's achievement page for app 3357650: 35 achievements.
//! - jestelf/PragmataTrainer (MIT): the three currency ids and names.
//! - JKamsker/PS5SaveGame-Toolkit (notes): the section list and the play
//!   time identity (header = game elapsed - demo - pause).
//! - gbe_fork (LGPL-3.0, facts only): `configs.user.ini`
//!   `[user::general] account_steamid`.
//! - Checked on a public PC save (ree-save-editor issue 20): every slice's
//!   CityHash64 and ElGamal c1, the tree ending at the body's end, the play
//!   time identity, kills by weapon adding up to each character's total, and
//!   a currency's obtained minus spent equalling its balance.
//! - Checked on 40 real player snapshots (Steam Cloud and emulator saves, 84
//!   game slots): the containers, keys and play time identity on every file,
//!   the death count, the campaign clear count, the clear captions, the
//!   unlocked achievement and content names, and the two collectible counts
//!   (each played training sim has its Training Data; neither count drops
//!   between a player's saves or passes its total).

mod document;
mod labels;
mod names;
mod read;

use crate::formats::re_engine_mandarin as mandarin;
use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "pragmata",
    contract_version: 1,
    steam_app_ids: &["3357650"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

const MAX_FILES: usize = 256;
const MAX_SETS: usize = 16;
const MAX_FILES_PER_SET: usize = 64;
/// A real save is at most about 3.3 MB (46 slices); a bigger file is not
/// read.
const MAX_FILE_BYTES: u64 = 32 << 20;
/// Bytes one snapshot may read and decrypt in all (about 80 real saves).
const MAX_SNAPSHOT_BYTES: u64 = 256 << 20;
/// Ids read from emulator config files in the snapshot.
const MAX_EMULATOR_IDS: usize = 6;
/// Account-space searches one snapshot may run (one per distinct key its files
/// hold). A search that covers the whole space without a match ends the
/// searching, so a snapshot runs at most one fruitless search: on one thread,
/// the whole space takes minutes.
const MAX_SEARCHES: u32 = 4;
/// Emulator config files are tiny; anything bigger is not one.
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_ACHIEVEMENTS_BYTES: u64 = 1024 * 1024;
const MAX_ACHIEVEMENTS: usize = 64;
const ACHIEVEMENTS_FILE: &str = "achievements.json";
/// Account-id ranges the key search covers, low ids first: a quick pass over
/// the ids a Steam emulator picks, then the whole 32-bit space.
const SEARCH_RANGES: [core::ops::Range<u64>; 2] = [0..(1 << 20), (1 << 20)..(1 << 32)];

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let emulator_ids = emulator_config_ids(files);

    // One set per save location and account.
    let mut sets: Vec<(&str, Option<&str>, Vec<&SaveFile>)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let name = file.file_name();
        if !name.ends_with(".bin") && name != ACHIEVEMENTS_FILE {
            continue;
        }
        let key = (file.raw_path.as_str(), file.store_user_id.as_deref());
        if let Some((_, _, list)) = sets.iter_mut().find(|(raw, id, _)| (*raw, *id) == key) {
            if list.len() < MAX_FILES_PER_SET {
                list.push(file);
            }
        } else if sets.len() < MAX_SETS {
            sets.push((key.0, key.1, vec![file]));
        }
    }

    let mut document = Document::default();
    let mut work = Work {
        bytes: MAX_SNAPSHOT_BYTES,
        searches: MAX_SEARCHES,
    };
    for (raw_path, store_user_id, set_files) in sets {
        // Read per set: an id an earlier set opened is a hint by now.
        let hints = crate::accounts::hints();
        if let Some(set) = read_set(
            raw_path,
            store_user_id,
            &set_files,
            &emulator_ids,
            &hints,
            &mut work,
        ) {
            document.save_sets.push(set);
        }
    }
    if document.save_sets.is_empty() {
        return None;
    }
    serde_json::to_value(document).ok()
}

fn location(raw_path: &str) -> Location {
    let lower = raw_path.to_ascii_lowercase();
    if lower.contains("/userdata/") {
        Location::SteamUserdata
    } else if lower.contains("gse saves") || lower.contains("goldberg") {
        Location::EmulatorSaves
    } else {
        Location::Other
    }
}

/// The role a file name gives: kind and slot number.
fn classify(name: &str) -> (FileKind, Option<i32>) {
    let Some(stem) = name.strip_suffix(".bin") else {
        return (FileKind::Other, None);
    };
    let Some(at) = stem.rfind("data") else {
        return (FileKind::Other, None);
    };
    let tail = stem.get(at + 4..).unwrap_or_default();
    if tail == "00-1" {
        return (FileKind::System, Some(-1));
    }
    let digits = tail.strip_suffix("Slot").unwrap_or(tail);
    match (digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse::<i32>().ok())
        .flatten()
    {
        Some(n) => (FileKind::Slot, Some(n)),
        None => (FileKind::Other, None),
    }
}

/// What one snapshot may still spend: bytes read and decrypted, and account
/// searches.
struct Work {
    bytes: u64,
    searches: u32,
}

fn read_set(
    raw_path: &str,
    store_user_id: Option<&str>,
    files: &[&SaveFile],
    emulator_ids: &[u64],
    hints: &[u64],
    work: &mut Work,
) -> Option<SaveSet> {
    // Candidate ids, in order: the snapshot's own store user id, ids read
    // from emulator config files, then the ids earlier runs found. A failing
    // file then triggers a search of the account space (below), whose result
    // is kept here so files that share a key reuse it. Every id here is a
    // decryption input only.
    let mut candidates: Vec<(KeySource, u64)> = Vec::new();
    if let Some(id) = store_user_id.and_then(mandarin::steam_id64) {
        candidates.push((KeySource::StoreUserId, id));
    }
    for id in emulator_ids {
        candidates.push((KeySource::EmulatorConfig, *id));
    }
    for id in hints {
        if !candidates.iter().any(|(_, known)| known == id) {
            candidates.push((KeySource::Recovered, *id));
        }
    }

    let mut set = SaveSet {
        location: location(raw_path),
        key_source: KeySource::None,
        decrypted_files: 0,
        files: Vec::new(),
        system: None,
        slots: Vec::new(),
        emulator_achievements: None,
    };
    // The candidate that opened a file is tried first on the next one.
    let mut working: Option<usize> = None;

    for file in files {
        let name = file.file_name();
        if name == ACHIEVEMENTS_FILE {
            if set.emulator_achievements.is_none() {
                set.emulator_achievements = emulator_achievements(file);
            }
            continue;
        }
        let (kind, slot) = classify(name);
        let mut info = FileInfo {
            file: file.relative_path.clone(),
            kind,
            slot,
            size: file.size.min(crate::source::MAX_READ_BYTES),
            integrity: Integrity::default(),
        };
        if file.size > MAX_FILE_BYTES || file.size > work.bytes {
            info.integrity.failure = Some(Failure::Skipped);
            set.files.push(info);
            continue;
        }
        let Ok(bytes) = file.read_prefix(MAX_FILE_BYTES.min(work.bytes)) else {
            info.integrity.failure = Some(Failure::Unreadable);
            set.files.push(info);
            continue;
        };
        work.bytes = work.bytes.saturating_sub(bytes.len() as u64);
        let mut objects = open(&bytes, &candidates, &mut working, &mut info.integrity);
        // No known id opened the container: search for this file's key once,
        // and keep it so its siblings reuse it instead of searching again
        // (searches run per distinct key, not per file). A
        // file whose key-free signature fails was changed after the game wrote
        // it; unless only its footer changed, no id passes every slice check,
        // so it is not searched.
        // A fingerprint whose whole-space search failed (now, or in an
        // earlier run) goes back to the caller, and the file is not searched
        // again. A sibling with another fingerprint is never recorded on its
        // behalf: it may be keyed by a Steam account (a Steam backup beside
        // an Epic save), so it gets its own search in a later run.
        if objects.is_none()
            && info.integrity.failure == Some(Failure::NoMatchingKey)
            && info.integrity.signature_valid
        {
            let fingerprint = mandarin::key_fingerprint(&bytes, mandarin::SEED_PRAGMATA);
            if fingerprint.is_some_and(crate::accounts::keyless_known) {
                if let Some(fingerprint) = fingerprint {
                    crate::accounts::keyless(fingerprint);
                }
            } else if work.searches > 0 {
                work.searches -= 1;
                match recover_id(&bytes) {
                    Some(id) if !candidates.iter().any(|(_, known)| *known == id) => {
                        candidates.push((KeySource::Recovered, id));
                        info.integrity = Integrity::default();
                        objects = open(&bytes, &candidates, &mut working, &mut info.integrity);
                    }
                    Some(_) => {}
                    // The whole account space failed: the file is damaged,
                    // foreign or keyed by no Steam account. Its siblings would
                    // most likely fail the same way, so the snapshot runs no
                    // more searches.
                    None => {
                        work.searches = 0;
                        if let Some(fingerprint) = fingerprint {
                            crate::accounts::keyless(fingerprint);
                        }
                    }
                }
            }
        }
        if info.integrity.decrypted {
            set.decrypted_files += 1;
            // Only searched ids (or hints, kept fresh) go back to the caller:
            // store and emulator-config ids come with the snapshot every run.
            if let Some((KeySource::Recovered, id)) = working.and_then(|i| candidates.get(i)) {
                crate::accounts::opened(*id);
            }
            if set.key_source == KeySource::None
                && let Some((source, _)) = working.and_then(|i| candidates.get(i))
            {
                set.key_source = *source;
            }
        }
        if let Some(objects) = objects {
            let save = read::Save::new(&objects);
            let detail_slot = save.detail_slot();
            info.integrity.detail_slot_matches =
                detail_slot.map(|d| Some(d) == slot.map(i64::from));
            let path = file.relative_path.as_str();
            if save.is_game_slot() {
                let number = slot
                    .filter(|n| *n >= 0)
                    .or_else(|| detail_slot.and_then(|d| i32::try_from(d).ok()))
                    .unwrap_or(0)
                    .clamp(0, 999);
                set.slots.push(read::slot(&save, path, number));
            } else if save.is_system() && set.system.is_none() {
                set.system = Some(read::system(&save, path));
            }
        }
        set.files.push(info);
    }

    if set.files.is_empty() && set.emulator_achievements.is_none() {
        return None;
    }
    set.slots.sort_by_key(|slot| slot.slot);
    Some(set)
}

/// Checks the container, decrypts with the first candidate that matches and
/// parses the object tree.
fn open(
    bytes: &[u8],
    candidates: &[(KeySource, u64)],
    working: &mut Option<usize>,
    integrity: &mut Integrity,
) -> Option<Vec<mandarin::Object>> {
    let header = mandarin::header(bytes);
    integrity.flavor = header.map(|h| h.flavor);
    integrity.container_valid = header.is_some_and(|h| h.version == 2 && mandarin::is_mandarin(&h))
        && mandarin::declared_len(bytes).is_some();
    integrity.signature_valid = mandarin::signature_valid(bytes);
    integrity.declared_length = mandarin::declared_len(bytes)
        .filter(|len| header.is_some() && *len <= crate::source::MAX_READ_BYTES);
    if !integrity.container_valid {
        integrity.failure = Some(Failure::NotMandarin);
        return None;
    }

    let order = working
        .iter()
        .copied()
        .chain((0..candidates.len()).filter(|i| Some(*i) != *working));
    let mut failure = Failure::NoMatchingKey;
    let mut plain = None;
    for index in order {
        let Some((_, id)) = candidates.get(index) else {
            continue;
        };
        match mandarin::decrypt(bytes, mandarin::SEED_PRAGMATA, *id) {
            Ok(result) => {
                *working = Some(index);
                plain = Some(result);
                break;
            }
            Err(mandarin::DecryptError::KeyMismatch) => {}
            Err(error) => {
                // The first slice matched, so this is the right id and the
                // file itself is bad.
                *working = Some(index);
                failure = match error {
                    mandarin::DecryptError::SliceChecksum => Failure::SliceChecksum,
                    mandarin::DecryptError::Inflate => Failure::Inflate,
                    _ => Failure::Truncated,
                };
                break;
            }
        }
    }
    let Some(plain) = plain else {
        integrity.failure = Some(failure);
        return None;
    };
    integrity.decrypted = true;
    integrity.slices_verified = Some(plain.slices);
    integrity.slices_elgamal_valid = Some(plain.elgamal_valid);
    let objects = mandarin::parse_objects(&plain.body, mandarin::HEADER_LEN);
    integrity.tree_valid = Some(objects.is_some());
    if objects.is_none() {
        integrity.failure = Some(Failure::Tree);
    }
    objects
}

/// The SteamID64 that decrypts `file`, found by searching the account space,
/// low ids first, on the calling thread. `None` when no id in the whole 32-bit
/// space works. The id is a decryption input only and is never logged or
/// output.
fn recover_id(file: &[u8]) -> Option<u64> {
    SEARCH_RANGES
        .into_iter()
        .find_map(|range| mandarin::recover_account(file, mandarin::SEED_PRAGMATA, range))
}

/// SteamID64s from emulator config files in the snapshot: gbe_fork's
/// `configs.user.ini` (`account_steamid`), Goldberg's `user_steam_id.txt`,
/// and the id keys of `steam_emu.ini`-style files. Only these files are read,
/// and only their id values are kept.
fn emulator_config_ids(files: &[SaveFile]) -> Vec<u64> {
    const ID_KEYS: [&str; 4] = ["account_steamid", "steamid", "accountid", "usersteamid"];
    let mut ids: Vec<u64> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let name = file.file_name().to_ascii_lowercase();
        let is_ini = name == "configs.user.ini" || name == "steam_emu.ini";
        let is_txt = name == "user_steam_id.txt";
        if !(is_ini || is_txt) || file.size > MAX_CONFIG_BYTES {
            continue;
        }
        let Ok(bytes) = file.read_prefix(MAX_CONFIG_BYTES) else {
            continue;
        };
        let text = String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned();
        let found: Vec<u64> = if is_txt {
            mandarin::steam_id64(&text).into_iter().collect()
        } else {
            text.lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    let key = key.trim().to_ascii_lowercase();
                    ID_KEYS
                        .contains(&key.as_str())
                        .then(|| mandarin::steam_id64(value))
                        .flatten()
                })
                .collect()
        };
        for id in found {
            if !ids.contains(&id) && ids.len() < MAX_EMULATOR_IDS {
                ids.push(id);
            }
        }
    }
    ids
}

/// GSE's `achievements.json`: `{ "<api name>": { "earned": bool,
/// "earned_time": unix seconds } }`.
fn emulator_achievements(file: &SaveFile) -> Option<EmulatorAchievements> {
    if file.size > MAX_ACHIEVEMENTS_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_ACHIEVEMENTS_BYTES).ok()?;
    let value: serde_json::Value = serde_json::from_slice(crate::bytes::strip_bom(&bytes)).ok()?;
    let object = value.as_object()?;
    let entries: Vec<AchievementEntry> = object
        .iter()
        .filter(|(id, _)| {
            !id.is_empty()
                && id.len() <= 64
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
        .take(MAX_ACHIEVEMENTS)
        .filter_map(|(id, state)| {
            let earned = state.get("earned")?.as_bool()?;
            let earned_at = state
                .get("earned_time")
                .and_then(serde_json::Value::as_i64)
                .filter(|t| (946_684_800..=4_102_444_800).contains(t))
                .filter(|_| earned);
            Some(AchievementEntry {
                id: id.clone(),
                earned,
                earned_at,
            })
        })
        .collect();
    Some(EmulatorAchievements {
        file: file.relative_path.clone(),
        earned: entries.iter().filter(|e| e.earned).count() as u32,
        entries,
    })
}
