//! Onimusha: Way of the Sword (Steam 2638890).
//!
//! One file holds the whole save: `remote/win64_save/data###Slot.bin` (Steam
//! Cloud `userdata/<id>/2638890/`, or an emulator's or backup tool's folder;
//! some snapshots hold it without that folder, so files are matched by name).
//! Its body is one `app.savedata.cSaveDataRoot`: account-wide data (the
//! achievements, cleared difficulties, cosmetics, bonus content), 21
//! `cUserSaveData` entries (manual slots 1 to 20, then the autosave), and
//! slot thumbnails (about 3 MB, not read); a `SaveFileDetail` object follows
//! it. Other files are skipped: `SS#_data###Slot.bin` (the demo's save, same
//! protection, a smaller tree), and the emulators' `achievements.json` and
//! `playtime.txt`.
//!
//! Checked on 40 real snapshots (December 2026, all Steam emulator copies
//! keyed by low account ids): every save opens and its tree parses to the
//! end of the body. On every slot in use, the `Subtitle` number is the slot
//! number (101 for the autosave), `PlayTime` is the load screen's play time
//! in seconds times 2^24, the slot's `Difficulties` GUID is the difficulty
//! the load screen names, and the load-screen date is `MM/DD/YYYY` in every
//! language.
//!
//! The collections are tied to the account's achievement flags: on every
//! real account, each "all of them" achievement (Mysteries of Kyoto, Chance
//! Encounters, Lion Dogs, Oni Armaments, Genma notes, standard charms at
//! level 3) is earned exactly when one slot has the whole set the document
//! counts, and the "first Mystery", "first Chance Encounter" and "first Lion
//! Dog" ones exactly when a slot has one.
//!
//! The protection is Requiem's Mandarin with Onimusha's seed, flavor 0x10 and
//! a different account shift: `!(account id)`, the low 32 bits of the
//! SteamID64, where Requiem uses `!SteamID64` (see
//! `formats/re_engine_mandarin.rs`). Candidate account ids, in order: the
//! snapshot's store user id, ids in emulator config files of the same
//! snapshot, ids an earlier run found (the caller's account hints, as
//! SteamID64s, reported as `recovered`), then an id found by searching the
//! 32-bit account space on a file no known id opens, on the calling thread (a
//! found id is reused for the rest of the set and returned to the caller as a
//! SteamID64 hint for the next run). Ids are decryption inputs only and never
//! reach the document. Epic copies key on a hash of the Epic account id,
//! which no search can find.
//!
//! Strict: a file gives a save only when every check passes: header (DSSS,
//! version 2, flavor 0x10), a length that matches Onimusha's slice layout for
//! the declared body (no key needed), the trailing murmur3 signature, every
//! slice's CityHash64 and ElGamal `c1`, an object tree that ends exactly at
//! the end of the body, and a `cSaveDataRoot` root. Hidden numbers and
//! bitsets that do not decode exactly are left out. A failing file only
//! reports its checks.
//!
//! Left out, because real saves contradict the obvious reading or do not
//! settle it:
//! - `_System.IsClearData`: 0 on every real save, cleared or not.
//! - `GameOverCount`: 0 on most slots even after 20 hours or more, so not
//!   deaths.
//! - `_Equipments` (no used entry on any real slot), and the per-slot
//!   `_Achievement` lists (never an unlock or a count).
//! - `ReleasedMainMysteryFlags`: its 14 names are stage ids that no source
//!   ties to what the game shows. They are not the Mysteries of Kyoto, which
//!   are missions (see `names.rs`): slots with all 14 set have 3 to 8
//!   Mysteries cleared.
//! - `_ExtraContent[].Received`: the same 18 entries on 39 of 40 real
//!   accounts (all Steam emulator copies, which hand out every DLC), so what
//!   it says about a player is not shown.
//! - `GameTime`, `Money`, `SoulAmountReserve`, the `Unlock`, `Packed` and
//!   `IdLinked` hidden numbers, `SoundTracks`, `RematchStateA/B/C`, the
//!   other per-slot caches in `cSystemParam` (`MissionNames` GUIDs,
//!   `ObjectiveNames`, `MissionTypes`), `SelectedMissionID`, the
//!   `_RestartPoint` stages, which mission each `_MissionClearFlag` bit is,
//!   `_BossRematch`, the per-slot `_ExtraContent` lists, `_MedicineBags`, the
//!   Genma notes (`_EmBookGUI`), story, object, tip and GUI flags, and the
//!   player's current health, Oni energy and gear.
//!
//! Sources (facts only unless noted):
//! - mi5hmash/MandarinJuice (MIT): the container, the encryption, the
//!   Onimusha profile (seed, flavor 0x10, "ParseVariant 1") and the
//!   `encrypted-v1-steam.bin` / `decrypted.bin` test vectors.
//! - seifhassine/REasy (MIT): `rszoniwots.json` (class and field names, type
//!   hashes) and `oniwots_enums.json` (the tables in `names.rs`).
//! - Lucasifium/universal-save-editor (GPL-3.0, facts only, no code taken):
//!   the account-id key, the hidden-number layout (`v = value * m`), the
//!   load-screen text layout, slots in use having `PlayTime` above 0, item
//!   46 as the empty entry, `EquipNum`/`BoxNum` as on hand/in storage, the
//!   charm "none" series and `EquipSlot` -1, `Cosmetics` as item ids.
//! - boyl/onimusha-achievement-tracker (MIT): English achievement names;
//!   that the Mysteries of Kyoto and Chance Encounters are the character and
//!   side missions' clear flags, and the Oni Armament and Genma note items
//!   (`runtime.lua`); 23 Genma notes and 36 Lion Dogs (README).
//! - Steam's achievement list for the game (`GetGlobalAchievementPercentages`
//!   for 2638890): 52 achievements, `ACHIEVEMENT_001` to `052`.
//! - Guides (PowerPyx, allthings.how, Vandal; facts only): the collection
//!   sizes (8 Mysteries, 18 Chance Encounters, 7 Oni Armaments, 23 Genma
//!   notes, 15 standard charms with 3 levels) and the Lion Dog sword skins'
//!   names and thresholds.
//! - gbe_fork (LGPL-3.0, facts only): `configs.user.ini`
//!   `[user::general] account_steamid`.

mod document;
mod labels;
mod names;
mod read;

use crate::formats::re_engine_mandarin as mandarin;
use crate::{Game, SaveFile};
use document::*;

pub const GAME: Game = Game {
    slug: "onimusha-way-of-the-sword",
    contract_version: 1,
    steam_app_ids: &["2638890"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Snapshot files looked at. `MAX_SETS` and `MAX_FILES_PER_SET` are in
/// `document.rs`.
const MAX_FILES: usize = 256;
// Save file names: `data`, the file number, `Slot.bin`.
/// What a save file name starts with.
const FILE_PREFIX: &[u8] = b"data";
/// What a save file name ends with.
const FILE_SUFFIX: &[u8] = b"Slot.bin";
/// Digits of the file number (up to `MAX_FILE_NUMBER`).
const FILE_NUMBER_DIGITS: usize = 3;
/// Where the file number starts in the name.
const FILE_NUMBER_AT: usize = FILE_PREFIX.len();
/// Where the suffix starts in the name.
const FILE_SUFFIX_AT: usize = FILE_NUMBER_AT + FILE_NUMBER_DIGITS;
/// The whole name: 15 bytes.
const FILE_NAME_LEN: usize = FILE_SUFFIX_AT + FILE_SUFFIX.len();
/// The DSSS container version Onimusha writes.
const CONTAINER_VERSION: u32 = 2;
/// A real save is about 3.3 MB (45 slices); a bigger file is not read.
const MAX_FILE_BYTES: u64 = 16 << 20;
/// Bytes one snapshot may read and decrypt in all (about 38 real saves).
const MAX_SNAPSHOT_BYTES: u64 = 128 << 20;
/// Ids read from emulator config files in the snapshot.
const MAX_EMULATOR_IDS: usize = 6;
/// Account-space searches one snapshot may run (one per distinct key its files
/// hold). A search that covers the whole space without a match ends the
/// searching, so a snapshot runs at most one fruitless search: on one thread,
/// the whole space takes minutes.
const MAX_SEARCHES: u32 = 4;
/// Emulator config files are tiny; anything bigger is not one.
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
/// Account ids below this are the ones Steam emulators pick.
const LOW_ACCOUNT_IDS_END: u64 = 1 << 20;
/// One past the last 32-bit account id.
const ACCOUNT_SPACE_END: u64 = 1 << u32::BITS;
/// Account-id ranges the key search covers, low ids first: a quick pass over
/// the ids a Steam emulator picks, then the whole 32-bit space.
const SEARCH_RANGES: [core::ops::Range<u64>; 2] = [
    0..LOW_ACCOUNT_IDS_END,
    LOW_ACCOUNT_IDS_END..ACCOUNT_SPACE_END,
];

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let emulator_ids = emulator_config_ids(files);

    // One set per save location and account.
    let mut sets: Vec<(&str, Option<&str>, Vec<SetFile>)> = Vec::new();
    for file in files.iter().take(MAX_FILES) {
        let Some(number) = file_number(file.file_name()) else {
            continue;
        };
        let key = (file.raw_path.as_str(), file.store_user_id.as_deref());
        if let Some((_, _, list)) = sets.iter_mut().find(|(raw, id, _)| (*raw, *id) == key) {
            if list.len() < MAX_FILES_PER_SET {
                list.push((file, number));
            }
        } else if sets.len() < MAX_SETS {
            sets.push((key.0, key.1, vec![(file, number)]));
        }
    }

    let hints = crate::accounts::hints();
    let mut document = Document::default();
    let mut work = Work {
        bytes: MAX_SNAPSHOT_BYTES,
        searches: MAX_SEARCHES,
    };
    for (raw_path, store_user_id, set_files) in sets {
        document.save_sets.push(read_set(
            raw_path,
            store_user_id,
            &set_files,
            &emulator_ids,
            &hints,
            &mut work,
        ));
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

/// The number of a save file name, `data` + three digits + `Slot.bin`
/// (ASCII case ignored). Anything else, `SS1_data000Slot.bin` included, is
/// not a save file.
fn file_number(name: &str) -> Option<i32> {
    let bytes = name.as_bytes();
    if bytes.len() != FILE_NAME_LEN
        || !bytes
            .get(..FILE_NUMBER_AT)?
            .eq_ignore_ascii_case(FILE_PREFIX)
        || !bytes
            .get(FILE_SUFFIX_AT..)?
            .eq_ignore_ascii_case(FILE_SUFFIX)
    {
        return None;
    }
    let digits = name.get(FILE_NUMBER_AT..FILE_SUFFIX_AT)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The Steam account id (the low 32 bits of a SteamID64) a store user id or
/// emulator config value names. It is the key input; `None` for anything that
/// is not a Steam id.
fn account_id(text: &str) -> Option<u32> {
    mandarin::steam_id64(text).map(|id| id as u32)
}

/// A save file of a set and the number in its name.
type SetFile<'a> = (&'a SaveFile, i32);

/// What one snapshot may still spend: bytes read and decrypted, and account
/// searches.
struct Work {
    bytes: u64,
    searches: u32,
}

fn read_set(
    raw_path: &str,
    store_user_id: Option<&str>,
    files: &[SetFile],
    emulator_ids: &[u32],
    hints: &[u64],
    work: &mut Work,
) -> SaveSet {
    // Candidate ids, in order: the snapshot's own store user id, ids read
    // from emulator config files, then the account ids of the SteamID64s
    // earlier runs found. A failing file then triggers a search of the
    // account space (below), whose result is kept here so files that share a
    // key reuse it. Every id here is a decryption input only.
    let mut candidates: Vec<(KeySource, u32)> = Vec::new();
    if let Some(id) = store_user_id.and_then(account_id) {
        candidates.push((KeySource::StoreUserId, id));
    }
    for id in emulator_ids {
        if !candidates.iter().any(|(_, known)| known == id) {
            candidates.push((KeySource::EmulatorConfig, *id));
        }
    }
    for hint in hints {
        let id = *hint as u32;
        if !candidates.iter().any(|(_, known)| *known == id) {
            candidates.push((KeySource::Recovered, id));
        }
    }

    let mut set = SaveSet {
        location: location(raw_path),
        key_source: KeySource::None,
        decrypted_files: 0,
        files: Vec::new(),
        saves: Vec::new(),
    };
    // The candidate that opened a file is tried first on the next one.
    let mut working: Option<usize> = None;

    for (file, number) in files {
        let mut info = FileInfo {
            file: path_text(&file.relative_path),
            number: *number,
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
        // No known id opened a container that passed every key-free check:
        // search for its key once, and keep it so its siblings reuse it
        // instead of searching again (searches run per distinct key, not per
        // file). `NoMatchingKey` is only reported after the layout and the
        // signature passed, so a changed or foreign file is never searched.
        // A fingerprint whose whole-space search failed (now, or in an
        // earlier run) goes back to the caller, and the file is not searched
        // again. A sibling with another fingerprint is never recorded on its
        // behalf: it may be keyed by a Steam account (a Steam backup beside
        // an Epic save), so it gets its own search in a later run.
        if objects.is_none() && info.integrity.failure == Some(Failure::NoMatchingKey) {
            let fingerprint = mandarin::key_fingerprint(&bytes, mandarin::SEED_ONIMUSHA);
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
                crate::accounts::opened(mandarin::STEAM_ID64_BASE + u64::from(*id));
            }
            if set.key_source == KeySource::None
                && let Some((source, _)) = working.and_then(|i| candidates.get(i))
            {
                set.key_source = *source;
            }
        }
        if let Some(objects) = objects {
            match read::root(&objects) {
                Some(root) => {
                    info.integrity.root_valid = Some(true);
                    set.saves
                        .push(read::save(&root, &path_text(&file.relative_path), *number));
                }
                None => {
                    info.integrity.root_valid = Some(false);
                    info.integrity.failure = Some(Failure::Root);
                }
            }
        }
        set.files.push(info);
    }

    set.saves.sort_by_key(|save| save.number);
    set
}

/// Runs the key-free checks, decrypts with the first candidate whose key
/// matches, checks every slice and parses the object tree. `None` at the first
/// check that fails, which `integrity.failure` names.
fn open(
    bytes: &[u8],
    candidates: &[(KeySource, u32)],
    working: &mut Option<usize>,
    integrity: &mut Integrity,
) -> Option<Vec<mandarin::Object>> {
    let header = mandarin::header(bytes);
    let declared = mandarin::declared_len(bytes).filter(|_| header.is_some());
    integrity.flavor = header.map(|h| h.flavor);
    integrity.declared_length = declared.filter(|len| *len <= crate::source::MAX_READ_BYTES);
    integrity.container_valid = header
        .is_some_and(|h| h.version == CONTAINER_VERSION && h.flavor == mandarin::FLAVOR_PLAIN)
        && declared.is_some();
    integrity.layout_valid = declared
        .and_then(|len| mandarin::container_len(mandarin::SEED_ONIMUSHA, len))
        .is_some_and(|len| len == bytes.len() as u64);
    integrity.signature_valid = mandarin::signature_valid(bytes);
    if !integrity.container_valid {
        integrity.failure = Some(Failure::NotMandarin);
        return None;
    }
    if !integrity.layout_valid {
        integrity.failure = Some(Failure::Layout);
        return None;
    }
    if !integrity.signature_valid {
        integrity.failure = Some(Failure::Signature);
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
        match mandarin::decrypt_account(bytes, mandarin::SEED_ONIMUSHA, *id) {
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
    if plain.elgamal_valid != plain.slices {
        integrity.failure = Some(Failure::ElGamal);
        return None;
    }
    let objects = mandarin::parse_objects_packed(&plain.body, mandarin::HEADER_LEN);
    integrity.tree_valid = Some(objects.is_some());
    if objects.is_none() {
        integrity.failure = Some(Failure::Tree);
    }
    objects
}

/// The account id that decrypts `file`, found by searching the account
/// space, low ids first, on the calling thread. `None` when no id in the
/// whole 32-bit space works. The id is a decryption input only and is never
/// logged or output.
fn recover_id(file: &[u8]) -> Option<u32> {
    SEARCH_RANGES
        .into_iter()
        .find_map(|range| mandarin::recover_account_id(file, mandarin::SEED_ONIMUSHA, range))
}

/// Account ids from emulator config files in the snapshot: gbe_fork's
/// `configs.user.ini` (`account_steamid`), Goldberg's `user_steam_id.txt`,
/// and the id keys of `steam_emu.ini`-style files. Only these files are read,
/// and only their id values are kept.
fn emulator_config_ids(files: &[SaveFile]) -> Vec<u32> {
    const ID_KEYS: [&str; 4] = ["account_steamid", "steamid", "accountid", "usersteamid"];
    let mut ids: Vec<u32> = Vec::new();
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
        let found: Vec<u32> = if is_txt {
            account_id(&text).into_iter().collect()
        } else {
            text.lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once('=')?;
                    let key = key.trim().to_ascii_lowercase();
                    ID_KEYS
                        .contains(&key.as_str())
                        .then(|| account_id(value))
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

/// A file's relative path as the document carries it: at most
/// [`MAX_PATH_CHARS`] characters, so a longer path can't fail the schema.
fn path_text(path: &str) -> String {
    path.chars().take(document::MAX_PATH_CHARS).collect()
}
