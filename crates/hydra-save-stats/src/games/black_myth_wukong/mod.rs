//! Black Myth: Wukong (Steam 2358720). Saves live in
//! `<game>/b1/Saved/SaveGames/<user>/`: `ArchiveSaveFile.N.sav` per slot,
//! `ShareArchiveSaveFile.sav` (account-wide museum) and
//! `UserSettingSaveGame.sav` (settings, not read). The game also keeps rolling
//! copies in `b1/Saved/SaveGamesBackup/{01RealtimeBackup,02HourlyBackup,
//! 03DailyBackup}/<date>/`.
//!
//! Not GVAS: every `.sav` is a Google.Protobuf message written by the game's
//! C# code (`b1.BGW_GameArchiveMgr`), see `archive.rs` for the container and
//! `payload.rs` for the slot data.
//!
//! Sources (facts only, no code copied):
//! - <https://github.com/idedit/bmkong> `doc/save-format.md` (no license):
//!   container layout, XOR key, MD5 salt, first field paths.
//! - <https://github.com/powerMan4501/wukongSkill> (no license): decompiled
//!   game classes, for message field numbers, names and enum values, the
//!   XOR/MD5 code in `BGW_GameArchiveMgr` and the share file being a
//!   `RoleMuseum`.
//! - <https://github.com/BlameTwo/BlackWukongSaveEditer> (MIT) and
//!   <https://github.com/nitingururajk/black-myth-wukong-achievement-tracker>
//!   (MIT): which fields hold level, Will, NG+ count, deaths and shrines;
//!   the NG+ count being one-based.
//! - <https://github.com/ltkien0105/black-myth-wukong-save-editor> (MIT
//!   code; the game names in it belong to Game Science): the game's own
//!   id/name text, generated into `tables.rs`.
//! - Fandom and Fextralife wikis (facts): which Spark tree each talent group
//!   is on (`TalentTree`).

mod archive;
mod doc;
mod names;
mod payload;
mod tables;

use std::cell::Cell;
use std::collections::BTreeSet;

use crate::{Game, SaveFile};
use archive::{Opened, SlotHeader};
use doc::*;

pub const GAME: Game = Game {
    slug: "black-myth-wukong",
    contract_version: 1,
    steam_app_ids: &["2358720"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real slots are a few MB; anything far larger is not a Wukong save.
const MAX_SAVE_BYTES: u64 = 32 * 1024 * 1024;
/// Bounds the work on snapshots with very long backup histories.
const MAX_ARCHIVE_FILES: usize = 512;
/// Cap for the short id lists read here (animations, soundtracks).
const MAX_LIST: usize = 256;
/// Total bytes read per snapshot; main files are read before backups, so
/// only the oldest backups of a huge history are skipped.
const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// A slot file and its slot number.
type Archive<'a> = (&'a SaveFile, u32);

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    // Main files go first, so a long backup history cannot push them past
    // the file cap.
    let (main_files, backup_files): (Vec<Archive>, Vec<Archive>) = files
        .iter()
        .filter_map(|file| slot_number(file.file_name()).map(|slot| (file, slot)))
        .partition(|(file, _)| !is_backup(file));
    let archives: Vec<Archive> = main_files
        .into_iter()
        .chain(backup_files)
        .take(MAX_ARCHIVE_FILES)
        .collect();
    let shares: Vec<&SaveFile> = files
        .iter()
        .filter(|file| {
            file.file_name()
                .eq_ignore_ascii_case("ShareArchiveSaveFile.sav")
        })
        .collect();

    let budget = Cell::new(MAX_TOTAL_BYTES);
    let profile_and_uids = read_profile(&shares, &budget);
    let share_uids: Option<&BTreeSet<String>> = profile_and_uids.as_ref().map(|(_, uids)| uids);

    let mut mains: Vec<Slot> = Vec::new();
    let mut main_uids: Vec<Option<String>> = Vec::new();
    for &(file, slot) in archives.iter().filter(|(file, _)| !is_backup(file)) {
        if let Some((slot_doc, uid)) = read_slot(file, slot, SlotSource::Main, share_uids, &budget)
        {
            mains.push(slot_doc);
            main_uids.push(uid);
        }
    }
    // Newest backup folders first (their names are dates), so a spent
    // budget drops the oldest.
    let mut backup_order: Vec<usize> = (0..archives.len())
        .filter(|&index| archives.get(index).is_some_and(|(file, _)| is_backup(file)))
        .collect();
    backup_order.sort_by(|&a, &b| {
        let path = |index: usize| {
            archives
                .get(index)
                .map(|(file, _)| file.relative_path.as_str())
        };
        path(b).cmp(&path(a))
    });
    let mut backups: Vec<BackupEntry> = Vec::new();
    for index in backup_order {
        let Some(&(file, slot)) = archives.get(index) else {
            continue;
        };
        if let Some(entry) = read_backup(file, slot, index, &budget) {
            backups.push(entry);
        }
    }

    // Two main files with one `ArchiveUid` are copies of the same
    // playthrough (two user folders); keep the most recent copy only.
    // Ties keep the first file.
    let recency = |slot: &Slot| (slot.saved_at, slot.save_count);
    let keep: Vec<bool> = (0..mains.len())
        .map(|index| {
            let (Some(Some(uid)), Some(own)) = (main_uids.get(index), mains.get(index)) else {
                return true;
            };
            !mains
                .iter()
                .zip(&main_uids)
                .enumerate()
                .any(|(other, (slot, other_uid))| {
                    other != index
                        && other_uid.as_ref() == Some(uid)
                        && (recency(slot) > recency(own)
                            || (recency(slot) == recency(own) && other < index))
                })
        })
        .collect();

    // Attach backups to the main slot of the same playthrough (same
    // `ArchiveUid`); slots with only backups get their newest one.
    let mut slots = Vec::new();
    for ((mut slot, uid), kept) in mains.into_iter().zip(main_uids.iter()).zip(keep) {
        if !kept {
            continue;
        }
        let own: Vec<&BackupEntry> = backups
            .iter()
            .filter(|backup| uid.is_some() && backup.uid == *uid)
            .collect();
        attach_backups(&mut slot, &own);
        slots.push(slot);
    }
    // A slot number with no main file (deleted slot, or the snapshot only
    // has the backup folder) is represented by its newest backup; backups of
    // older runs in a slot that has a main file are left out.
    let main_slots: BTreeSet<u32> = slots.iter().map(|slot| slot.slot).collect();
    let orphan_slots: BTreeSet<u32> = backups
        .iter()
        .filter(|backup| !main_slots.contains(&backup.slot))
        .map(|backup| backup.slot)
        .collect();
    for slot_number in orphan_slots {
        let Some(newest) = backups
            .iter()
            .filter(|backup| backup.slot == slot_number)
            .max_by_key(|backup| (backup.saved_at, backup.save_count))
        else {
            continue;
        };
        let Some(&(file, slot)) = archives.get(newest.index) else {
            continue;
        };
        // Read again (already counted against the budget once).
        if let Some((mut slot_doc, _)) = read_slot(
            file,
            slot,
            SlotSource::Backup,
            share_uids,
            &Cell::new(MAX_SAVE_BYTES),
        ) {
            let older: Vec<&BackupEntry> = backups
                .iter()
                .filter(|backup| backup.uid == newest.uid && backup.index != newest.index)
                .collect();
            attach_backups(&mut slot_doc, &older);
            slots.push(slot_doc);
        }
    }
    slots.sort_by(|a, b| (a.slot, &a.file).cmp(&(b.slot, &b.file)));

    let profile = profile_and_uids.map(|(profile, _)| profile);
    if slots.is_empty() && profile.is_none() {
        return None;
    }
    serde_json::to_value(Document { slots, profile }).ok()
}

/// The relative path without the user's platform id: custom save roots put
/// `SaveGames/<SteamID64>/` inside the relative path.
fn public_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.len() >= 10 && segment.bytes().all(|byte| byte.is_ascii_digit()) {
                "<storeUserId>"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// `ArchiveSaveFile.<N>.sav` -> N.
fn slot_number(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("ArchiveSaveFile.")?;
    let number = rest.strip_suffix(".sav")?;
    number.parse().ok()
}

/// Inside `SaveGamesBackup` (raw path) or one of its `NNxxxBackup` folders.
fn is_backup(file: &SaveFile) -> bool {
    file.raw_path
        .split(['/', '\\'])
        .chain(file.relative_path.split('/'))
        .any(|segment| segment.ends_with("Backup"))
}

fn read_bytes(file: &SaveFile, budget: &Cell<u64>) -> Option<Vec<u8>> {
    if file.size > MAX_SAVE_BYTES || file.size > budget.get() {
        return None;
    }
    let bytes = file.read_prefix(MAX_SAVE_BYTES).ok()?;
    budget.set(budget.get().saturating_sub(bytes.len() as u64));
    Some(bytes)
}

fn read_slot(
    file: &SaveFile,
    slot: u32,
    source: SlotSource,
    share_uids: Option<&BTreeSet<String>>,
    budget: &Cell<u64>,
) -> Option<(Slot, Option<String>)> {
    let bytes = read_bytes(file, budget)?;
    let Opened {
        header,
        checksum_valid,
        payload,
    } = archive::open_slot(&bytes)?;
    drop(bytes);
    let decoded = payload::decode(&payload);
    let share_file_linked = share_uids.map(|uids| {
        header
            .shared_archive_uid
            .as_ref()
            .is_some_and(|uid| uids.contains(uid))
    });
    let slot_doc = build_slot(
        file,
        slot,
        source,
        &header,
        checksum_valid,
        share_file_linked,
        decoded,
    );
    Some((slot_doc, header.archive_uid))
}

fn build_slot(
    file: &SaveFile,
    slot: u32,
    source: SlotSource,
    header: &SlotHeader,
    checksum_valid: bool,
    share_file_linked: Option<bool>,
    decoded: payload::Decoded,
) -> Slot {
    let game_version = (header.protocol_tag.is_some()
        || header.save_build.is_some()
        || header.create_build.is_some())
    .then_some(GameVersion {
        protocol_tag: header.protocol_tag,
        saved_build: header.save_build,
        created_build: header.create_build,
    });
    let mut checks = decoded.checks;
    let saved_at = header.last_save_time.filter(|&time| time > 0);
    checks.boss_rush_records_consistent = decoded.boss_rush.as_ref().map(|rush| {
        let records = rush
            .rematches
            .iter()
            .filter_map(|boss| boss.fastest.as_ref())
            .chain(
                rush.gauntlets
                    .iter()
                    .filter_map(|group| group.fastest.as_ref()),
            );
        records.into_iter().all(|record| {
            let level_ok = match (record.level, decoded.level) {
                (Some(at_record), Some(now)) => at_record <= now,
                _ => true,
            };
            let time_ok = match (record.recorded_at, saved_at) {
                (Some(at), Some(saved)) => at <= saved,
                _ => true,
            };
            level_ok && time_ok
        })
    });
    Slot {
        file: public_path(&file.relative_path),
        slot,
        source,
        saved_at: header.last_save_time.filter(|&time| time > 0),
        created_at: header.create_time.filter(|&time| time > 0),
        save_count: header.save_count,
        game_version,
        integrity: Integrity {
            checksum_valid,
            encrypted: header.encrypted,
            payload_complete: decoded.complete,
            share_file_linked,
            checks,
        },
        journey: decoded.journey,
        ng_plus_cycle: decoded.journey.map(|journey| journey.saturating_sub(1)),
        playtime: decoded.playtime,
        level: decoded.level,
        experience: decoded.experience,
        will: decoded.will,
        sparks: decoded.sparks,
        talents: decoded.talents,
        relics: decoded.relics,
        chapter: decoded.chapter,
        location: decoded.location,
        shrines: decoded.shrines,
        map: decoded.map,
        deaths: decoded.deaths,
        bosses: decoded.bosses,
        spells: decoded.spells,
        spirits: decoded.spirits,
        equipment: decoded.equipment,
        loadout: decoded.loadout,
        drinks: decoded.drinks,
        soaks: decoded.soaks,
        meditation_spots: decoded.meditation_spots,
        journal: decoded.journal,
        achievements: decoded.achievements,
        endings: decoded.endings,
        unlocks: decoded.unlocks,
        boss_rush: decoded.boss_rush,
        inventory: decoded.inventory,
        world: decoded.world,
        backups: None,
    }
}

/// What one game backup contributes: grouping key and the numbers compared
/// with the main slot. The payload is dropped right after.
struct BackupEntry {
    /// Position in `archives`, to reopen the newest orphan backup.
    index: usize,
    slot: u32,
    uid: Option<String>,
    saved_at: Option<i64>,
    save_count: Option<u32>,
    checksum_valid: bool,
    summary: payload::Summary,
}

fn read_backup(
    file: &SaveFile,
    slot: u32,
    index: usize,
    budget: &Cell<u64>,
) -> Option<BackupEntry> {
    let bytes = read_bytes(file, budget)?;
    let opened = archive::open_slot(&bytes)?;
    Some(BackupEntry {
        index,
        slot,
        uid: opened.header.archive_uid.clone(),
        saved_at: opened.header.last_save_time,
        save_count: opened.header.save_count,
        checksum_valid: opened.checksum_valid,
        summary: payload::summarize(&opened.payload),
    })
}

fn attach_backups(slot: &mut Slot, backups: &[&BackupEntry]) {
    if backups.is_empty() {
        return;
    }
    let times = || backups.iter().filter_map(|backup| backup.saved_at);
    slot.backups = Some(Backups {
        count: backups.len() as u32,
        oldest_saved_at: times().min(),
        newest_saved_at: times().max(),
        checksum_failures: backups
            .iter()
            .filter(|backup| !backup.checksum_valid)
            .count() as u32,
    });
    let max_playtime = backups
        .iter()
        .filter_map(|backup| backup.summary.playtime_seconds)
        .max();
    let max_count = backups.iter().filter_map(|backup| backup.save_count).max();
    let max_level = backups
        .iter()
        .filter_map(|backup| backup.summary.level)
        .max();
    let playtime = slot
        .playtime
        .as_ref()
        .map(|playtime| playtime.total_seconds);
    let ahead = |own: Option<u64>, best: Option<u64>| match (own, best) {
        (Some(own), Some(best)) => own + 1 >= best,
        (_, None) => true,
        (None, Some(_)) => false,
    };
    slot.integrity.checks.not_behind_backups = Some(
        ahead(playtime, max_playtime)
            && ahead(slot.save_count.map(u64::from), max_count.map(u64::from))
            && ahead(slot.level.map(u64::from), max_level.map(u64::from)),
    );
    // Play time cannot grow faster than real time between two saves.
    if let (Some(playtime), Some(saved_at)) = (playtime, slot.saved_at) {
        let earlier = backups.iter().filter_map(|backup| {
            let then = backup.saved_at.filter(|&then| then <= saved_at)?;
            Some((saved_at - then, backup.summary.playtime_seconds?))
        });
        let mut checked = false;
        let mut ok = true;
        for (wall_clock, backup_playtime) in earlier {
            checked = true;
            let gained = playtime.saturating_sub(backup_playtime);
            ok &= gained <= u64::try_from(wall_clock).unwrap_or(0) + WALL_CLOCK_SLACK_SECONDS;
        }
        if checked {
            slot.integrity.checks.playtime_within_wall_clock = Some(ok);
        }
    }
}

/// The header clock can lag the play timer by several minutes in real
/// saves, so allow an hour.
const WALL_CLOCK_SLACK_SECONDS: u64 = 3600;

/// Reads the share file(s). Returns the profile from the first main share
/// file (else the first backup) and every share GUID seen, for linking.
fn read_profile(shares: &[&SaveFile], budget: &Cell<u64>) -> Option<(Profile, BTreeSet<String>)> {
    let mut uids = BTreeSet::new();
    let mut chosen: Option<(bool, Profile)> = None;
    for &file in shares.iter().take(MAX_ARCHIVE_FILES) {
        let Some(bytes) = read_bytes(file, budget) else {
            continue;
        };
        let Some(opened) = archive::open_share(&bytes) else {
            continue;
        };
        let backup = is_backup(file);
        if let (false, Some(uid)) = (backup, &opened.header.share_uid) {
            uids.insert(uid.clone());
        }
        if chosen
            .as_ref()
            .is_some_and(|(was_backup, _)| !*was_backup || backup)
        {
            continue;
        }
        let museum = &opened.payload;
        let global = crate::formats::protobuf::get(museum, 6)
            .and_then(crate::formats::protobuf::Value::as_bytes)
            .unwrap_or(&[]);
        let list = |number| -> Vec<u32> {
            crate::formats::protobuf::repeated_varints(museum, number)
                .take(MAX_LIST)
                .filter_map(|value| u32::try_from(value).ok())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        let profile = Profile {
            file: public_path(&file.relative_path),
            checksum_valid: opened.checksum_valid,
            endings: payload::endings(global).unwrap_or(Endings {
                reach_end_a: false,
                reach_end_b: false,
            }),
            unlocks: payload::unlocks(global),
            chapter_animations: list(7),
            soundtracks: list(8),
        };
        chosen = Some((backup, profile));
    }
    chosen.map(|(_, profile)| (profile, uids))
}
