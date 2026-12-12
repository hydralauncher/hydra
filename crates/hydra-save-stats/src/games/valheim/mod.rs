//! Valheim (Steam 892970). Saves live in
//! `%UserProfile%/AppData/LocalLow/IronGate/Valheim`: characters in
//! `characters_local/` (and `characters/` from older versions), worlds in
//! `worlds_local/` (and `worlds/`). Steam Cloud copies sit in Steam's
//! `userdata/<user>/892970/remote/{characters,worlds}`, and cracked copies
//! keep theirs where their Steam emulator puts them (OnlineFix
//! `Saves/characters`, RUNE `remote/characters`).
//!
//! Characters (`<name>.fch`, previous copy `.fch.old`, backups
//! `<name>_backup_*.fch`) are binary `ZPackage`s closed by a SHA-512; see
//! `character.rs`. Worlds are a `.fwl`/`.db` pair before 1.0 and a folder of
//! `_main.N.*` files and region chunks from 1.0 on; see `world.rs`.
//!
//! Sources (facts only, no code copied):
//! - github.com/Kakoen/valheim-save-tools (no license): `.fch` up to profile
//!   37, `.fwl`, the `.db` object format, `GetStableHashCode` and
//!   `ReadNumItems`.
//! - github.com/lanchelms/fch-decoder (MIT): profile 43 and 46, the ten stat
//!   sets, the 205 stat names (`stats.rs`), the compact item record, skill
//!   ids.
//! - github.com/ValterKane/ValhaimCheaterRemover (MIT): profile 46 with
//!   player data 33, the `.fwl2` reader, world modifier presets and the item
//!   prefab names in `items.rs`.
//! - github.com/Valheim-Modding/Jotunn (MIT), `JotunnLib/Documentation/data`
//!   prefab, item and piece lists: the prefab names and English names in
//!   `names.rs`.
//! - fch-decoder `valheim/items/data/items.tsv` (MIT, as above): each
//!   item's highest quality, largest stack and durability in `names.rs`.
//! - Object keys (`items`, `tamed`, `TameTimeLeft`, `TameLastFeeding`,
//!   `creator`) are the game's `ZDOVars` names, checked by hash against the
//!   saves; the skill progress formula is `Skills.Skill.GetLevelPercentage`.
//! - github.com/Domphill/Valheim-Save-Editor (MIT): compact item flags, the
//!   `invrows N` inventory upgrade.
//! - github.com/Melichor/ValheimSaveParser (no license): the meaning of the
//!   stat sets and kill categories, the player data 34 tail (drop counters
//!   and upgrade seeds) of Valheim 1.0.20 and later.
//! - The 1.0 chunked world layout (`.db2`, `.chunks`, `.chunk`) was worked
//!   out from saves; the object record matches the classic one except for
//!   the packed position and rotation.
//!
//! Player and world ids, platform ids (`Steam_...`), crafter names, pin
//! labels, the players a world has seen and every position are read past and
//! never output.

mod character;
mod doc;
mod items;
mod names;
mod stats;
mod steam_ini;
mod tables;
mod world;
mod zpack;

use std::cell::Cell;
use std::collections::BTreeMap;

use serde_json::Value;

pub use doc::Document;
use doc::{Backups, Character, Integrity, Location, SourceKind, World, WorldFormat};

use crate::source::MAX_READ_BYTES;
use crate::{Game, SaveFile};

pub const GAME: Game = Game {
    slug: "valheim",
    contract_version: 1,
    steam_app_ids: &["892970"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Bytes read per snapshot, over every file; files past it are skipped.
const MAX_TOTAL_BYTES: u64 = 768 << 20;
const MAX_CHARACTERS: usize = 64;
const MAX_WORLDS: usize = 64;
/// The header a database too big to read whole is read for.
const DB_HEADER_BYTES: u64 = 64;

fn parse(files: &[SaveFile]) -> Option<Value> {
    let budget = Cell::new(MAX_TOTAL_BYTES);
    let characters = characters(files, &budget);
    let mut worlds = classic_worlds(files, &budget);
    worlds.extend(chunked_worlds(files, &budget));
    worlds.truncate(MAX_WORLDS);
    let steam_emulator = steam_ini::parse(files);
    if characters.is_empty() && worlds.is_empty() && steam_emulator.is_none() {
        return None;
    }
    serde_json::to_value(Document {
        characters,
        worlds,
        steam_emulator,
    })
    .ok()
}

fn read(file: &SaveFile, budget: &Cell<u64>) -> Option<Vec<u8>> {
    if file.size > MAX_READ_BYTES || file.size > budget.get() {
        return None;
    }
    let bytes = file.read().ok()?;
    budget.set(budget.get().saturating_sub(bytes.len() as u64));
    Some(bytes)
}

fn location(file: &SaveFile) -> Location {
    let raw = file.raw_path.to_ascii_lowercase();
    if raw.contains("/userdata/") {
        Location::SteamCloud
    } else if !raw.contains("irongate/valheim") {
        Location::Emulator
    } else if file
        .relative_path
        .to_ascii_lowercase()
        .split('/')
        .any(|part| part.ends_with("_local"))
    {
        Location::Local
    } else {
        Location::Legacy
    }
}

/// Splits `<base>_backup_<stamp>` into its base.
fn backup_base(stem: &str) -> Option<&str> {
    stem.rfind("_backup_").and_then(|at| stem.get(..at))
}

fn source_rank(source: SourceKind) -> u8 {
    match source {
        SourceKind::Main => 0,
        SourceKind::Previous => 1,
        SourceKind::Backup => 2,
    }
}

/// Orders copies best first: live save, `.old`, then the newest backup.
fn sort_copies<T>(copies: &mut [T], key: impl Fn(&T) -> (SourceKind, Option<i64>)) {
    copies.sort_by(|a, b| {
        let (source_a, time_a) = key(a);
        let (source_b, time_b) = key(b);
        source_rank(source_a)
            .cmp(&source_rank(source_b))
            .then(time_b.cmp(&time_a))
    });
}

fn backups(times: impl Iterator<Item = Option<i64>>, checksum_failures: u32) -> Option<Backups> {
    let mut summary = Backups::default();
    for time in times {
        summary.count = summary.count.saturating_add(1);
        if let Some(time) = time {
            summary.oldest_modified_at_ms =
                Some(summary.oldest_modified_at_ms.map_or(time, |t| t.min(time)));
            summary.newest_modified_at_ms =
                Some(summary.newest_modified_at_ms.map_or(time, |t| t.max(time)));
        }
    }
    summary.checksum_failures = checksum_failures;
    (summary.count > 0).then_some(summary)
}

/// Save location template, folder and base name.
type GroupKey = (String, String, String);

/// Groups by save location, folder and base name, in snapshot order.
struct Groups<'a, T> {
    order: Vec<GroupKey>,
    members: BTreeMap<GroupKey, Vec<(&'a SaveFile, T)>>,
}

impl<'a, T> Groups<'a, T> {
    fn new() -> Self {
        Self {
            order: Vec::new(),
            members: BTreeMap::new(),
        }
    }

    fn add(&mut self, file: &'a SaveFile, dir: &str, base: &str, value: T) {
        let key = (file.raw_path.clone(), dir.to_owned(), base.to_owned());
        let entry = self.members.entry(key.clone()).or_default();
        if entry.is_empty() {
            self.order.push(key);
        }
        entry.push((file, value));
    }

    fn into_groups(mut self) -> Vec<Vec<(&'a SaveFile, T)>> {
        self.order
            .iter()
            .filter_map(|key| self.members.remove(key))
            .collect()
    }
}

// ---------------------------------------------------------------- characters

fn characters(files: &[SaveFile], budget: &Cell<u64>) -> Vec<Character> {
    let mut groups = Groups::new();
    for file in files {
        let name = file.file_name();
        let (stem, previous) = if let Some(stem) = name.strip_suffix(".fch") {
            (stem, false)
        } else if let Some(stem) = name.strip_suffix(".fch.old") {
            (stem, true)
        } else {
            continue;
        };
        let (base, source) = match backup_base(stem) {
            Some(base) => (base, SourceKind::Backup),
            None if previous => (stem, SourceKind::Previous),
            None => (stem, SourceKind::Main),
        };
        groups.add(file, file.parent_dir(), base, source);
    }
    let mut characters = Vec::new();
    for mut copies in groups.into_groups() {
        if characters.len() >= MAX_CHARACTERS {
            break;
        }
        sort_copies(&mut copies, |(file, source)| (*source, file.modified_at_ms));
        let mut decoded = None;
        let mut rest = Vec::new();
        for (file, source) in copies {
            if decoded.is_none()
                && let Some(profile) = read(file, budget).and_then(|bytes| character::parse(&bytes))
            {
                decoded = Some((file, source, profile));
                continue;
            }
            rest.push(file);
        }
        let Some((file, source, profile)) = decoded else {
            continue;
        };
        let failures = rest
            .iter()
            .filter(|copy| {
                !read(copy, budget).is_some_and(|bytes| character::checksum_valid(&bytes))
            })
            .count();
        let names = character::display_names(
            profile.tracking.as_ref(),
            &profile.difficulty_sets,
            profile.player.as_ref(),
        );
        characters.push(Character {
            file: file.relative_path.clone(),
            location: location(file),
            source,
            file_modified_at_ms: file.modified_at_ms,
            integrity: Integrity {
                checksum_valid: profile.checksum_valid,
                fully_decoded: profile.fully_decoded,
            },
            profile_version: profile.version,
            name: zpack::clean(&profile.name, 64).unwrap_or_default(),
            used_cheats: profile.used_cheats,
            created_at: profile.created_at,
            first_spawn: profile.first_spawn,
            playtime_seconds: profile.playtime_seconds,
            stats: profile.stats,
            tracking: profile.tracking,
            difficulty_sets: profile.difficulty_sets,
            names,
            worlds: profile.worlds,
            player: profile.player,
            backups: backups(
                rest.iter().map(|copy| copy.modified_at_ms),
                u32::try_from(failures).unwrap_or(u32::MAX),
            ),
        });
    }
    characters
}

// -------------------------------------------------------------------- worlds

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClassicPart {
    Meta,
    Db,
}

/// A copy of a classic world: its `.fwl` and, if present, its `.db`.
struct ClassicCopy<'a> {
    stem: String,
    source: SourceKind,
    meta: Option<&'a SaveFile>,
    db: Option<&'a SaveFile>,
}

fn classic_worlds(files: &[SaveFile], budget: &Cell<u64>) -> Vec<World> {
    let mut groups = Groups::new();
    for file in files {
        let name = file.file_name();
        let parsed = [
            (".fwl", ClassicPart::Meta, false),
            (".fwl.old", ClassicPart::Meta, true),
            (".db", ClassicPart::Db, false),
            (".db.old", ClassicPart::Db, true),
        ]
        .into_iter()
        .find_map(|(suffix, part, previous)| {
            name.strip_suffix(suffix).map(|stem| (stem, part, previous))
        });
        let Some((stem, part, previous)) = parsed else {
            continue;
        };
        let (base, source) = match backup_base(stem) {
            Some(base) => (base, SourceKind::Backup),
            None if previous => (stem, SourceKind::Previous),
            None => (stem, SourceKind::Main),
        };
        groups.add(
            file,
            file.parent_dir(),
            base,
            (stem.to_owned(), source, part),
        );
    }
    let mut worlds = Vec::new();
    for members in groups.into_groups() {
        let mut copies: Vec<ClassicCopy> = Vec::new();
        for (file, (stem, source, part)) in members {
            let index = match copies
                .iter()
                .position(|copy| copy.stem == stem && copy.source == source)
            {
                Some(index) => index,
                None => {
                    copies.push(ClassicCopy {
                        stem,
                        source,
                        meta: None,
                        db: None,
                    });
                    copies.len() - 1
                }
            };
            let Some(copy) = copies.get_mut(index) else {
                continue;
            };
            match part {
                ClassicPart::Meta => copy.meta = Some(file),
                ClassicPart::Db => copy.db = Some(file),
            }
        }
        copies.retain(|copy| copy.meta.is_some());
        sort_copies(&mut copies, |copy| {
            (copy.source, copy.meta.and_then(|meta| meta.modified_at_ms))
        });
        let mut decoded = None;
        let mut rest = Vec::new();
        for copy in copies {
            if decoded.is_none() {
                let meta = copy
                    .meta
                    .and_then(|file| read(file, budget))
                    .and_then(|bytes| world::parse_meta(&bytes));
                if let (Some(meta), Some(file)) = (meta, copy.meta) {
                    decoded = Some((file, copy.source, meta, copy.db));
                    continue;
                }
            }
            rest.push(copy.meta.and_then(|meta| meta.modified_at_ms));
        }
        let Some((file, source, meta, db_file)) = decoded else {
            continue;
        };
        let db = db_file.and_then(|db_file| classic_db(db_file, budget));
        worlds.push(world_doc(
            file,
            WorldFormat::Classic,
            source,
            meta,
            db,
            None,
            None,
            rest,
        ));
    }
    worlds
}

fn classic_db(file: &SaveFile, budget: &Cell<u64>) -> Option<doc::WorldDb> {
    if file.size > MAX_READ_BYTES || file.size > budget.get() {
        let prefix = file.read_prefix(DB_HEADER_BYTES).ok()?;
        return world::db_header(&prefix, &file.relative_path);
    }
    let bytes = read(file, budget)?;
    world::parse_db(&bytes, &file.relative_path)
        .or_else(|| world::db_header(&bytes, &file.relative_path))
}

#[allow(clippy::too_many_arguments)]
fn world_doc(
    file: &SaveFile,
    format: WorldFormat,
    source: SourceKind,
    meta: world::Meta,
    db: Option<doc::WorldDb>,
    save_generation: Option<u32>,
    complete: Option<bool>,
    backup_times: Vec<Option<i64>>,
) -> World {
    World {
        file: file.relative_path.clone(),
        format,
        location: location(file),
        source,
        file_modified_at_ms: file.modified_at_ms,
        save_generation,
        complete,
        version: meta.version,
        name: meta.name,
        seed_name: meta.seed_name,
        seed: meta.seed,
        world_gen_version: meta.world_gen_version,
        needs_db: meta.needs_db,
        starting_keys: meta.starting_keys,
        preset: meta.preset,
        player_count: meta.player_count,
        db,
        backups: backups(backup_times.into_iter(), 0),
    }
}

/// One file of a 1.0 world folder: `_main.<generation>.<extension>`.
struct ChunkedFile<'a> {
    folder: String,
    file: &'a SaveFile,
    generation: Option<u32>,
    extension: String,
}

fn chunked_worlds(files: &[SaveFile], budget: &Cell<u64>) -> Vec<World> {
    let mut groups = Groups::new();
    for file in files {
        let parent = file.parent_dir();
        let Some((outer, folder)) = parent.rsplit_once('/') else {
            continue;
        };
        let outer_name = outer
            .rsplit('/')
            .next()
            .unwrap_or(outer)
            .to_ascii_lowercase();
        if outer_name != "worlds" && outer_name != "worlds_local" {
            continue;
        }
        let name = file.file_name();
        let (generation, extension) = match name.strip_prefix("_main.") {
            Some(rest) => match rest.split_once('.') {
                Some((number, extension)) => {
                    (number.parse::<u32>().ok(), extension.to_ascii_lowercase())
                }
                None => continue,
            },
            None if name.to_ascii_lowercase().ends_with(".chunk") => (None, "chunk".to_owned()),
            None => continue,
        };
        let base = backup_base(folder).unwrap_or(folder);
        groups.add(
            file,
            outer,
            base,
            ChunkedFile {
                folder: folder.to_owned(),
                file,
                generation,
                extension,
            },
        );
    }
    let mut worlds = Vec::new();
    for members in groups.into_groups() {
        // One copy per folder, at the newest generation with metadata.
        let mut folders: Vec<(String, SourceKind, u32, &SaveFile)> = Vec::new();
        for (_, member) in &members {
            if member.extension != "fwl2" {
                continue;
            }
            let Some(generation) = member.generation else {
                continue;
            };
            let source = if backup_base(&member.folder).is_some() {
                SourceKind::Backup
            } else {
                SourceKind::Main
            };
            match folders
                .iter_mut()
                .find(|(folder, ..)| *folder == member.folder)
            {
                Some(entry) if entry.2 < generation => {
                    entry.2 = generation;
                    entry.3 = member.file;
                }
                Some(_) => {}
                None => folders.push((member.folder.clone(), source, generation, member.file)),
            }
        }
        sort_copies(&mut folders, |(_, source, _, file)| {
            (*source, file.modified_at_ms)
        });
        let mut decoded = None;
        let mut rest = Vec::new();
        for (folder, source, generation, file) in folders {
            if decoded.is_none()
                && let Some(meta) = read(file, budget).and_then(|bytes| world::parse_meta(&bytes))
            {
                decoded = Some((folder, source, generation, file, meta));
                continue;
            }
            rest.push(file.modified_at_ms);
        }
        let Some((folder, source, generation, file, meta)) = decoded else {
            continue;
        };
        let in_folder: Vec<&ChunkedFile> = members
            .iter()
            .map(|(_, member)| member)
            .filter(|member| member.folder == folder)
            .collect();
        let part = |extension: &str| {
            in_folder
                .iter()
                .find(|member| {
                    member.generation == Some(generation) && member.extension == extension
                })
                .map(|member| member.file)
        };
        let complete = part("ok").is_some();
        let db = part("db2").and_then(|db_file| {
            let mut db = read(db_file, budget)
                .and_then(|bytes| world::parse_db2(&bytes, &db_file.relative_path))?;
            if let Some(index) = part("chunks")
                .and_then(|index| read(index, budget))
                .and_then(|bytes| world::parse_chunk_index(&bytes))
            {
                add_chunks(&mut db, &index, &in_folder, budget);
            } else {
                db.fully_decoded = false;
            }
            Some(db)
        });
        worlds.push(world_doc(
            file,
            WorldFormat::Chunked,
            source,
            meta,
            db,
            Some(generation),
            Some(complete),
            rest,
        ));
    }
    worlds
}

/// Sums objects over the region files the index lists.
fn add_chunks(
    db: &mut doc::WorldDb,
    index: &world::ChunkIndex,
    in_folder: &[&ChunkedFile],
    budget: &Cell<u64>,
) {
    let mut counts = world::ObjectCounts::default();
    let mut missing = 0u32;
    let mut full = index.fully_decoded;
    for name in &index.files {
        let scanned = in_folder
            .iter()
            .find(|member| {
                member.extension == "chunk" && member.file.file_name().eq_ignore_ascii_case(name)
            })
            .and_then(|member| read(member.file, budget))
            .and_then(|bytes| world::scan_chunk(&bytes));
        match scanned {
            Some((chunk, chunk_full)) => {
                counts.add(chunk);
                full &= chunk_full;
            }
            None => missing = missing.saturating_add(1),
        }
    }
    db.objects = Some(index.total_objects);
    counts.fill(db);
    db.chunks = u32::try_from(index.files.len()).ok();
    db.missing_chunks = Some(missing);
    db.fully_decoded &= full && missing == 0;
}
