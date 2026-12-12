//! 007 First Light (IO Interactive, Glacier engine, Steam 3768760).
//!
//! Saves live in Steam Cloud's `remote` folder (`Steam/userdata/<id>/3768760`,
//! or the same layout under an emulator's folder). Each save is a folder with
//! `index.save` (the `SSaveGameHeader`) and `data.save` (zlib payload), both
//! XORed with the owner's SteamID64; see `glacier.rs` for the container and
//! the serializer. Folders:
//! - `KntSlotSaveFile-N`: a story slot. `Spawnpoint` is the resume state,
//!   `Checkpoint` the last checkpoint state (difficulty, checkpoint, outfit,
//!   weapons, ammo, gadgets, objective tree, level entities), `ProfileInSlot`
//!   a copy of the campaign profile.
//! - `KntProfileSaveFile` and its rolling backups `KntProfileSaveFile-BCK-N`:
//!   the campaign profile (playtime, unlocked checkpoints for chapter select,
//!   collectibles picked up, slots in use, skins).
//! - `LocalProfile`: Steam stats (by stat id), the 38 achievements with
//!   progress, inventories and menu/consent flags.
//! - `SystemData`: settings (`SUIOptionsSavegameData`), summarized only.
//!
//! The header's `nCrc32` behaves like CRC-32/IEEE of the inflated payload
//! combined with an unknown term that depends on the build and the payload
//! size. That term was not found, so the value is passed through unverified.
//!
//! Sources (facts only, no code copied):
//! - The earlier `save-insights` parser for this game (our own, MIT): the XOR
//!   key recovery, the serializer layout and the header field hashes.
//! - github.com/Dxian998/007-First-Light-Save-Tools (no license): confirms the
//!   SteamID64 XOR key and zlib payload, and that resigning never rewrites
//!   `nCrc32`.
//! - Field names `nFourCC`, `nVersion`, `nCrc32`, `nSize`, `nTimeStamp`,
//!   `MetaData`, `m_title`, `eSaveType`, `nSlot` and `aRequirements` were
//!   found by matching CRC-32 hashes of candidate names.
//! - steamcommunity.com/stats/3768760/achievements: achievement names.
//! - powerpyx.com collectible guide and beebom.com mission list: 17 chapters,
//!   92 collectibles by type. Difficulty names from the game's menus as listed
//!   by beebom.com and allthings.how (Novice, Intended, Purist).
//! - Stat ids were matched to Steam stat names by comparing `LocalProfile`
//!   with emulator `stats.ini` files saved alongside it.
//! - github.com/glacier-modding/Bond-Hashes (MIT): template names for the
//!   outfit, gadget, firearm and item ids (see `names.rs`).
//! - vandal.elespanol.com 007 First Light guide ("equipar y mejorar armas y
//!   artilugios"): gadget upgrades are bought with Intel only in Tactical
//!   Simulation. No save key holds that progress; `GadgetUpgrades` and the
//!   `LocalProfile` inventories were empty in every save seen, so it is most
//!   likely kept online.

mod document;
mod emulator;
mod glacier;
mod names;
mod tables;

use std::collections::BTreeMap;

use crate::{Game, SaveFile};

use document::{
    Achievement, AttachedGadget, AttachedItem, CampaignProfile, Checkpoint, Difficulty, Document,
    Firearm, GameState, GameStats, Header, Integrity, IntelEntity, KnownCollectible, LocalProfile,
    Location, Objective, ObjectiveCounts, ObjectiveLevel, ObjectiveStatus, Profile, ProfileFlag,
    RawStat, Resource, SaveType, Skin, Slot, SlotInfo, Summary, SystemData, TrackedObjective,
    World,
};
use glacier::Value;
use tables::Stat;

pub const GAME: Game = Game {
    slug: "007-first-light",
    contract_version: 1,
    steam_app_ids: &["3768760"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// 2100-01-01 in Unix milliseconds.
const MAX_MS: i64 = 4_102_444_800_000;

const INDEX_MAX_BYTES: u64 = 64 * 1024;
const DATA_MAX_BYTES: u64 = 8 * 1024 * 1024;
const DATA_MAX_INFLATED: usize = 32 * 1024 * 1024;
const MAX_FOLDERS: usize = 128;
const MAX_LIST: usize = 4096;
const MAX_OBJECTIVE_DEPTH: usize = 8;
/// `TrackedObjectives.Opportunities.Guid` when nothing is tracked.
const NO_GUID: &str = "18446744073709551615";

// `SaveEntityAspects` value keys (CRC-32 of the field name, as decimal text).
const ASPECT_TYPE: &str = "309423368"; // m_type
const ASPECT_ACTIVE: &str = "26062588"; // m_active

// SUIOptionsSavegameData fields (CRC-32 of the field name).
const OPTION_KEYS: u32 = 0x1b7f_224a;
const OPTION_AUDIO_PROFILES: u32 = 0x92c0_cfcb;
const OPTION_HUD_PROFILES: u32 = 0x39b3_b2c8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FolderKind {
    Slot(u32),
    /// `None` for the main profile, `Some(n)` for `-BCK-n`.
    Profile(Option<u32>),
    LocalProfile,
    SystemData,
}

fn folder_kind(folder: &str) -> Option<FolderKind> {
    let folder = folder.to_ascii_lowercase();
    let number = |text: &str| -> Option<u32> {
        (!text.is_empty() && text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    match folder.as_str() {
        "kntprofilesavefile" => Some(FolderKind::Profile(None)),
        "localprofile" => Some(FolderKind::LocalProfile),
        "systemdata" => Some(FolderKind::SystemData),
        _ => {
            if let Some(rest) = folder.strip_prefix("kntprofilesavefile-bck-") {
                return number(rest).map(|n| FolderKind::Profile(Some(n)));
            }
            folder
                .strip_prefix("kntslotsavefile-")
                .and_then(number)
                .map(FolderKind::Slot)
        }
    }
}

fn location(raw_path: &str) -> Location {
    let lower = raw_path.to_ascii_lowercase();
    if lower.contains("/rune/") || lower.ends_with("/rune") {
        Location::Rune
    } else if lower.contains("gse saves") {
        Location::Goldberg
    } else if lower.contains("userdata") {
        Location::Steam
    } else {
        Location::Other
    }
}

/// One save folder of one location.
struct Folder<'a> {
    raw_path: &'a str,
    kind: FolderKind,
    index: Option<&'a SaveFile>,
    data: Option<&'a SaveFile>,
}

/// A folder after decoding.
struct Decoded {
    kind: FolderKind,
    file: String,
    location: Location,
    saved_at_ms: Option<i64>,
    header: Header,
    payload: Option<Value>,
}

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let folders = group_folders(files);
    let decoded = decode_folders(&folders);
    let emulator_files = emulator::read(files);
    if decoded.is_empty() && emulator_files.is_empty() {
        return None;
    }

    let mut document = Document {
        summary: Summary::default(),
        slots: Vec::new(),
        profiles: Vec::new(),
        local_profiles: Vec::new(),
        system_data: Vec::new(),
        emulator_files,
    };
    for folder in decoded {
        let Decoded {
            kind,
            file,
            location,
            saved_at_ms,
            header,
            payload,
        } = folder;
        match kind {
            FolderKind::Slot(slot) => {
                let state = |key: &str| payload.as_ref()?.get(key).map(game_state);
                document.slots.push(Slot {
                    file,
                    location,
                    slot,
                    saved_at_ms,
                    resume: state("Spawnpoint"),
                    checkpoint: state("Checkpoint"),
                    profile: payload
                        .as_ref()
                        .and_then(|root| root.get("ProfileInSlot"))
                        .map(campaign_profile),
                    header,
                });
            }
            FolderKind::Profile(backup) => document.profiles.push(Profile {
                file,
                location,
                backup,
                saved_at_ms,
                campaign: payload.as_ref().map(campaign_profile),
                header,
            }),
            FolderKind::LocalProfile => document.local_profiles.push(local_profile(
                file,
                location,
                saved_at_ms,
                header,
                payload.as_ref(),
            )),
            FolderKind::SystemData => {
                let count = |hash: u32| {
                    payload
                        .as_ref()
                        .and_then(|root| root.field(hash))
                        .map_or(0, |list| len_u32(list.items().len()))
                };
                document.system_data.push(SystemData {
                    file,
                    location,
                    saved_at_ms,
                    options: count(OPTION_KEYS),
                    audio_profiles: count(OPTION_AUDIO_PROFILES),
                    hud_profiles: count(OPTION_HUD_PROFILES),
                    header,
                });
            }
        }
    }
    document.summary = summary(&document);
    serde_json::to_value(document).ok()
}

/// Groups `index.save` / `data.save` by folder and location, in a stable order.
fn group_folders(files: &[SaveFile]) -> Vec<Folder<'_>> {
    let mut groups: BTreeMap<(Location, FolderKind, &str, &str), Folder<'_>> = BTreeMap::new();
    for file in files {
        let name = file.file_name();
        let is_index = name.eq_ignore_ascii_case("index.save");
        if !is_index && !name.eq_ignore_ascii_case("data.save") {
            continue;
        }
        let dir = file.parent_dir();
        let folder_name = dir.rsplit('/').next().unwrap_or(dir);
        let Some(kind) = folder_kind(folder_name) else {
            continue;
        };
        let key = (location(&file.raw_path), kind, file.raw_path.as_str(), dir);
        if !groups.contains_key(&key) && groups.len() >= MAX_FOLDERS {
            continue;
        }
        let folder = groups.entry(key).or_insert(Folder {
            raw_path: &file.raw_path,
            kind,
            index: None,
            data: None,
        });
        if is_index {
            folder.index = Some(file);
        } else {
            folder.data = Some(file);
        }
    }
    groups.into_values().collect()
}

fn decode_folders(folders: &[Folder<'_>]) -> Vec<Decoded> {
    // Every folder of one location shares the owner's key, so a folder whose
    // index is missing can borrow it.
    let headers: Vec<Option<([u8; 8], glacier::Header)>> = folders
        .iter()
        .map(|folder| {
            let raw = folder.index?.read_prefix(INDEX_MAX_BYTES).ok()?;
            let key = glacier::derive_key(&raw)?;
            let header = glacier::read_header(&glacier::xor(&raw, &key))?;
            Some((key, header))
        })
        .collect();
    let mut location_keys: BTreeMap<&str, [u8; 8]> = BTreeMap::new();
    for (folder, header) in folders.iter().zip(&headers) {
        if let Some((key, _)) = header {
            location_keys.entry(folder.raw_path).or_insert(*key);
        }
    }

    let mut decoded = Vec::new();
    for (folder, header) in folders.iter().zip(headers) {
        let Some(file) = folder.data.or(folder.index) else {
            continue;
        };
        let raw_data = folder
            .data
            .and_then(|data| data.read_prefix(DATA_MAX_BYTES).ok());
        let own_key = header.as_ref().map(|(key, _)| *key);
        let limit = header
            .as_ref()
            .and_then(|(_, header)| header.size)
            .map_or(DATA_MAX_INFLATED, |size| {
                (size as usize).min(DATA_MAX_INFLATED)
            });
        let mut borrowed_key = false;
        let mut inflated = raw_data
            .as_deref()
            .zip(own_key)
            .and_then(|(raw, key)| glacier::inflate(raw, &key, limit));
        if inflated.is_none()
            && let (Some(raw), Some(key)) =
                (raw_data.as_deref(), location_keys.get(folder.raw_path))
            && Some(*key) != own_key
        {
            inflated = glacier::inflate(raw, key, limit);
            borrowed_key = inflated.is_some();
        }
        let payload = inflated.as_deref().and_then(glacier::parse_document);
        let header_fields = header.map(|(_, header)| header);
        if header_fields.is_none() && payload.is_none() {
            continue;
        }
        let saved_at_ms = header_fields
            .as_ref()
            .and_then(|header| header.timestamp)
            .and_then(seconds_to_ms);
        let header = header_doc(
            folder
                .index
                .map_or("", |index| index.relative_path.as_str()),
            header_fields.as_ref(),
            inflated.as_deref(),
            payload.is_some(),
            borrowed_key,
        );
        decoded.push(Decoded {
            kind: folder.kind,
            file: file.relative_path.clone(),
            location: location(folder.raw_path),
            saved_at_ms,
            header,
            payload,
        });
    }
    decoded
}

fn header_doc(
    index_file: &str,
    header: Option<&glacier::Header>,
    inflated: Option<&[u8]>,
    payload_decoded: bool,
    borrowed_key: bool,
) -> Header {
    let version = header.and_then(|header| header.version);
    Header {
        index_file: if index_file.is_empty() {
            "index.save".to_owned()
        } else {
            index_file.to_owned()
        },
        save_type: header
            .and_then(|header| header.save_type.as_deref())
            .map(save_type),
        title_key: header
            .and_then(|header| header.title.clone())
            .filter(|title| {
                title.len() <= 64
                    && title
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            }),
        slot_index: header.and_then(|header| header.slot),
        game_version: version.and_then(version_text),
        game_version_code: version.filter(|code| (1_000_000..=999_999_999).contains(code)),
        requirements: header.and_then(|header| header.requirements).map(len_u32),
        integrity: Integrity {
            fourcc_valid: header.and_then(|header| header.fourcc) == Some(glacier::FOURCC),
            payload_decoded,
            payload_size_matches: inflated
                .zip(header.and_then(|header| header.size))
                .map(|(bytes, size)| bytes.len() == size as usize),
            payload_bytes: inflated.and_then(|bytes| u32::try_from(bytes.len()).ok()),
            stored_crc32: header.and_then(|header| header.crc32),
            borrowed_key,
        },
    }
}

fn save_type(name: &str) -> SaveType {
    match name.strip_prefix("ESaveType_").unwrap_or(name) {
        "AutoSave" => SaveType::AutoSave,
        "QuickSave" => SaveType::QuickSave,
        "ManualSave" | "Manual" => SaveType::ManualSave,
        "LocalProfile" => SaveType::LocalProfile,
        "SystemData" => SaveType::SystemData,
        _ => SaveType::Other,
    }
}

/// `1003002` to `1.3.2`.
fn version_text(code: u32) -> Option<String> {
    (1_000_000..=999_999_999).contains(&code).then(|| {
        format!(
            "{}.{}.{}",
            code / 1_000_000,
            code / 1_000 % 1_000,
            code % 1_000
        )
    })
}

fn seconds_to_ms(seconds: i64) -> Option<i64> {
    seconds
        .checked_mul(1000)
        .filter(|ms| (0..=MAX_MS).contains(ms))
}

fn number_to_ms(seconds: f64) -> Option<i64> {
    (seconds.is_finite() && seconds >= 0.0 && seconds <= (MAX_MS / 1000) as f64)
        .then(|| seconds_to_ms(seconds as i64))
        .flatten()
}

/// A stored count or id as an unsigned integer; fractions are dropped.
fn count(value: f64) -> Option<u32> {
    (value.is_finite() && value >= 0.0 && value <= f64::from(u32::MAX)).then_some(value as u32)
}

fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// A decimal 64-bit entity id.
fn guid(value: &Value) -> Option<String> {
    let text = value.as_text()?;
    (!text.is_empty() && text.len() <= 20 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.to_owned())
}

fn guid_of(value: &Value, key: &str) -> Option<String> {
    guid(value.get(key)?)
}

/// The template name of a decimal runtime resource id, from `names.rs`.
fn template_name(id: &str) -> Option<String> {
    id.parse::<u64>()
        .ok()
        .and_then(names::template_name)
        .map(str::to_owned)
}

fn objective_status(state: u32) -> Option<ObjectiveStatus> {
    match state {
        1 => Some(ObjectiveStatus::Open),
        2 => Some(ObjectiveStatus::Active),
        3 => Some(ObjectiveStatus::Failed),
        4 => Some(ObjectiveStatus::Completed),
        _ => None,
    }
}

fn objective_counts(objectives: &[Objective]) -> ObjectiveCounts {
    let mut counts = ObjectiveCounts::default();
    for objective in objectives {
        let tally = match objective.level {
            ObjectiveLevel::Objective => &mut counts.objectives,
            ObjectiveLevel::SubObjective => &mut counts.sub_objectives,
            ObjectiveLevel::Opportunity => &mut counts.opportunities,
            ObjectiveLevel::OpportunityStep => &mut counts.opportunity_steps,
        };
        tally.total += 1;
        match objective.status {
            Some(ObjectiveStatus::Completed) => tally.completed += 1,
            Some(ObjectiveStatus::Active) => tally.active += 1,
            Some(ObjectiveStatus::Open) => tally.open += 1,
            Some(ObjectiveStatus::Failed) => tally.failed += 1,
            None => tally.other += 1,
        }
    }
    counts
}

/// Aspects that carry an `EKntIntelType` (intel the level can reveal).
fn intel(aspects: &[Value]) -> Vec<IntelEntity> {
    aspects
        .iter()
        .filter_map(|aspect| {
            let value = aspect.get("Value")?;
            let intel_type = value
                .get(ASPECT_TYPE)?
                .as_text()
                .filter(|text| {
                    !text.is_empty()
                        && text.len() <= 64
                        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })?
                .to_owned();
            Some(IntelEntity {
                id: guid_of(aspect, "Guid")?,
                intel_type,
                active: value.get(ASPECT_ACTIVE).and_then(Value::as_bool),
            })
        })
        .take(MAX_LIST)
        .collect()
}

fn difficulty(id: u32) -> Option<Difficulty> {
    match id {
        0 => Some(Difficulty::Novice),
        1 => Some(Difficulty::Intended),
        2 => Some(Difficulty::Purist),
        _ => None,
    }
}

/// Printable ASCII only: ids are engine names, anything else is damage.
fn is_plain(text: &str, max_len: usize) -> bool {
    !text.is_empty() && text.len() <= max_len && text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

fn checkpoint(id: &str) -> Option<Checkpoint> {
    if !is_plain(id, 128) {
        return None;
    }
    let chapter = tables::chapter_of(id);
    Some(Checkpoint {
        id: id.to_owned(),
        mission: tables::codename(id)
            .filter(|name| name.len() <= 64)
            .map(str::to_owned),
        chapter,
        chapter_name: chapter.and_then(tables::chapter_name).map(str::to_owned),
    })
}

fn game_state(state: &Value) -> GameState {
    let difficulty_id = state.number("Difficulty").and_then(count);
    let outfit = |key: &str| {
        state
            .get("Outfit")
            .and_then(|outfit| outfit.get(key))
            .and_then(|part| guid_of(part, "Guid"))
    };
    let tracked = state.get("TrackedObjectives").map(|tracked| {
        let objective = tracked.get("Objectives");
        TrackedObjective {
            objective: objective.and_then(|o| guid_of(o, "Guid")),
            objective_state: objective.and_then(|o| o.number("State")).and_then(count),
            opportunity: tracked
                .get("Opportunities")
                .and_then(|o| guid_of(o, "Guid"))
                .filter(|id| id != NO_GUID),
        }
    });
    let mut objectives = Vec::new();
    collect_objectives(
        state.list("Objectives"),
        ObjectiveLevel::Objective,
        0,
        &mut objectives,
    );
    let outfit_set = outfit("OutfitSet");
    let outfit = outfit("Outfit");
    GameState {
        format_version: state
            .text("Version")
            .filter(|text| text.len() <= 16)
            .map(str::to_owned),
        saved_at_ms: state.number("Timestamp").and_then(number_to_ms),
        difficulty: difficulty_id.and_then(difficulty),
        difficulty_id,
        finished: state.flag("Finished"),
        has_session_data: state.flag("HasSessionData"),
        agency: state.number("Agency"),
        scene: state
            .text("Scene")
            .filter(|text| text.len() <= 256)
            .map(str::to_owned),
        checkpoint: state.text("Checkpoint").and_then(checkpoint),
        spawnpoint_id: state.get("SpawnpointID").and_then(guid),
        outfit_set_name: outfit_set.as_deref().and_then(template_name),
        outfit_set,
        outfit_name: outfit.as_deref().and_then(template_name),
        outfit,
        firearms: state
            .list("Firearms")
            .iter()
            .take(64)
            .filter_map(|item| {
                let id = guid_of(item, "Guid")?;
                Some(Firearm {
                    name: template_name(&id),
                    id,
                    ammo: item.number("Value").and_then(count),
                    state: item.number("State").and_then(count),
                    dynamically_spawned: item.flag("DynamicallySpawned"),
                })
            })
            .collect(),
        player_ammunition: state
            .list("PlayerAmmunition")
            .iter()
            .take(16)
            .filter_map(|value| value.as_number().and_then(count))
            .collect(),
        resources: state
            .list("Resources")
            .iter()
            .take(64)
            .filter_map(|item| {
                Some(Resource {
                    id: guid_of(item, "Guid")?,
                    value: item.number("Value").and_then(count),
                })
            })
            .collect(),
        attached_gadgets: state
            .list("AttachedGadgets")
            .iter()
            .take(64)
            .filter_map(|item| {
                let id = guid_of(item, "Guid")?;
                Some(AttachedGadget {
                    name: template_name(&id),
                    id,
                    slot: item.number("AttachedSlot").and_then(count),
                    dynamically_spawned: item.flag("DynamicallySpawned"),
                })
            })
            .collect(),
        attached_items: state
            .list("AttachedItems")
            .iter()
            .take(256)
            .filter_map(|item| {
                let id = guid_of(item, "Guid")?;
                Some(AttachedItem {
                    name: template_name(&id),
                    id,
                    dynamically_spawned: item.flag("DynamicallySpawned"),
                })
            })
            .collect(),
        gadget_upgrades: len_u32(state.list("GadgetUpgrades").len()),
        // The entry layout is unknown (always empty so far): take any id.
        gadget_upgrade_ids: state
            .list("GadgetUpgrades")
            .iter()
            .filter_map(|entry| guid(entry).or_else(|| guid_of(entry, "Guid")))
            .take(256)
            .collect(),
        objective_counts: objective_counts(&objectives),
        objectives,
        tracked_objective: tracked,
        world: state.get("ItemsAndNPCs").and_then(world),
        entity_aspects: len_u32(state.list("SaveEntityAspects").len()),
        intel: intel(state.list("SaveEntityAspects")),
    }
}

fn collect_objectives(
    items: &[Value],
    level: ObjectiveLevel,
    depth: usize,
    out: &mut Vec<Objective>,
) {
    if depth > MAX_OBJECTIVE_DEPTH {
        return;
    }
    for item in items {
        if out.len() >= MAX_LIST {
            return;
        }
        if let Some(id) = guid_of(item, "Guid") {
            let state = item.number("State").and_then(count);
            out.push(Objective {
                id,
                level,
                state,
                status: state.and_then(objective_status),
            });
        }
        let children = [
            ("Objectives", ObjectiveLevel::SubObjective),
            ("Opportunities", ObjectiveLevel::Opportunity),
            ("OpportunitieSteps", ObjectiveLevel::OpportunityStep),
        ];
        for (key, child_level) in children {
            collect_objectives(item.list(key), child_level, depth + 1, out);
        }
    }
}

fn world(value: &Value) -> Option<World> {
    if value.entries().is_empty() {
        return None;
    }
    let items = value.list("Items");
    let npcs = value.list("NPCs");
    let item_flag = |item: &Value, key: &str| {
        item.get("Value")
            .and_then(|value| value.flag(key))
            .unwrap_or(false)
    };
    let count_where = |list: &[Value], key: &str| {
        len_u32(list.iter().filter(|item| item_flag(item, key)).count())
    };
    let ai = value.get("Ai");
    let ai_len = |key: &str| ai.map_or(0, |ai| len_u32(ai.list(key).len()));
    Some(World {
        items: len_u32(items.len()),
        items_despawned: count_where(items, "Despawned"),
        items_carried: count_where(items, "Attached"),
        items_equipped: count_where(items, "Equipped"),
        npcs: len_u32(npcs.len()),
        npcs_dead: count_where(npcs, "Dead"),
        despawned: len_u32(value.list("Despawned").len()),
        ai_groups: ai_len("AiGroups"),
        reinforcement_requesters: ai_len("ReinforcementsRequesters"),
    })
}

fn texts(list: &[Value], cap: usize, max_len: usize) -> Vec<String> {
    list.iter()
        .filter_map(Value::as_text)
        .filter(|text| is_plain(text, max_len))
        .take(cap)
        .map(str::to_owned)
        .collect()
}

fn skins(list: &[Value]) -> Vec<Skin> {
    list.iter()
        .take(256)
        .map(|entry| {
            let item = entry.get("Item").and_then(|item| guid_of(item, "Guid"));
            Skin {
                item_name: item.as_deref().and_then(template_name),
                item,
                skin: entry.get("SkinDef").and_then(|skin| guid_of(skin, "Guid")),
            }
        })
        .collect()
}

fn campaign_profile(root: &Value) -> CampaignProfile {
    let unlocked_checkpoints = texts(root.list("UnlockedCheckpoints"), 2048, 128);
    let unlocked_collectibles = texts(root.list("UnlockedCollectibles"), 1024, 64);
    let mut chapters: Vec<u8> = unlocked_checkpoints
        .iter()
        .filter_map(|id| tables::chapter_of(id))
        .collect();
    chapters.sort_unstable();
    chapters.dedup();
    let mut missions: Vec<String> = Vec::new();
    for id in &unlocked_checkpoints {
        if missions.len() >= 64 {
            break;
        }
        if let Some(codename) = tables::codename(id).filter(|name| name.len() <= 64)
            && !missions.iter().any(|known| known == codename)
        {
            missions.push(codename.to_owned());
        }
    }
    let slots_with_data = root
        .list("SlotsWithData")
        .iter()
        .take(100)
        .map(|entry| {
            let difficulty_id = entry.number("Difficulty").and_then(count);
            SlotInfo {
                slot: entry.number("Slot").and_then(count),
                saved_at_ms: entry.number("Timestamp").and_then(number_to_ms),
                checkpoint: entry.text("Checkpoint").and_then(checkpoint),
                spawnpoint_id: entry.get("SpawnpointID").and_then(guid),
                difficulty: difficulty_id.and_then(difficulty),
                difficulty_id,
            }
        })
        .collect();
    CampaignProfile {
        playtime_seconds: root
            .number("PlayTime")
            .filter(|seconds| *seconds >= 0.0)
            .map(|seconds| seconds as u64),
        selected_slot: root.number("SelectedSlot").and_then(count),
        graphics_reset: root.flag("GraphicsReset"),
        highest_chapter: chapters.last().copied(),
        chapters_reached: chapters,
        missions,
        unlocked_checkpoints,
        slots_with_data,
        known_collectibles: unlocked_collectibles
            .iter()
            .filter_map(|id| {
                Some(KnownCollectible {
                    kind: tables::collectible_kind(id)?,
                    id: id.clone(),
                })
            })
            .take(92)
            .collect(),
        unlocked_collectibles,
        campaign_skins: skins(root.list("CampaignSkins")),
        tac_sim_skins: skins(root.list("TacSimSkins")),
        tac_sim_outfit: root
            .get("TacSimOutfit")
            .and_then(|outfit| guid_of(outfit, "Guid")),
        customize_outfit: root.flag("CustomizeOutfit"),
        customize_outfit_def: root
            .get("CustomizeOutfitDef")
            .and_then(|outfit| guid_of(outfit, "Guid")),
    }
}

/// Fills one named stat. Counts are whole numbers; split times stay floats.
fn set_stat(stats: &mut GameStats, stat: Stat, value: f64) {
    if let Stat::TacSimSplitTime(index) = stat {
        if value.is_finite() && usize::from(index) < 6 {
            if stats.tac_sim_split_times.len() < 6 {
                stats.tac_sim_split_times.resize(6, 0.0);
            }
            if let Some(slot) = stats.tac_sim_split_times.get_mut(usize::from(index)) {
                *slot = value;
            }
        }
        return;
    }
    let value = count(value);
    let field = match stat {
        Stat::Collectibles => &mut stats.collectibles,
        Stat::CollectiblesCards => &mut stats.playing_cards,
        Stat::CollectiblesIntel => &mut stats.intel,
        Stat::CollectiblesLegacy => &mut stats.legacy_items,
        Stat::CollectiblesMementos => &mut stats.mementos,
        Stat::CollectiblesPost => &mut stats.postcards,
        Stat::GadgetBlast => &mut stats.gadget_blast_uses,
        Stat::GadgetDart => &mut stats.gadget_dart_uses,
        Stat::GadgetExplosive => &mut stats.gadget_explosive_uses,
        Stat::GadgetLaser => &mut stats.gadget_laser_uses,
        Stat::GadgetMissile => &mut stats.gadget_missile_uses,
        Stat::GadgetShockwave => &mut stats.gadget_shockwave_uses,
        Stat::GadgetSmoke => &mut stats.gadget_smoke_uses,
        Stat::GadgetTypes => &mut stats.gadget_types_used,
        Stat::GadgetWatch => &mut stats.gadget_watch_uses,
        Stat::TacSimLevel => &mut stats.tac_sim_level,
        Stat::TacSimMissionsDone => &mut stats.tac_sim_missions_done,
        Stat::TacSimSplitTime(_) => return,
    };
    *field = value;
}

fn local_profile(
    file: String,
    location: Location,
    saved_at_ms: Option<i64>,
    header: Header,
    root: Option<&Value>,
) -> LocalProfile {
    let mut profile = LocalProfile {
        file,
        location,
        saved_at_ms,
        header,
        format_version: None,
        stats: None,
        raw_stats: Vec::new(),
        achievements: Vec::new(),
        achievements_unlocked: 0,
        inventory_items: 0,
        online_inventory_items: 0,
        story_complete_seen: Vec::new(),
        new_items_seen: None,
        checkpoint_history: None,
        flags: Vec::new(),
    };
    let Some(root) = root else {
        return profile;
    };
    profile.format_version = root.number("Version").and_then(count);

    let mut stats = GameStats::default();
    let mut named = false;
    let game_stats = root.get("Stats").map_or(&[][..], |s| s.list("GameStats"));
    for entry in game_stats.iter().take(256) {
        let Some(id) = entry.number("Id").and_then(count) else {
            continue;
        };
        let value = entry.number("Value");
        if let (Some(stat), Some(value)) = (tables::stat_by_id(id), value) {
            set_stat(&mut stats, stat, value);
            named = true;
        }
        profile.raw_stats.push(RawStat {
            id,
            kind: entry.number("Type").and_then(count),
            value,
        });
    }
    profile.stats = named.then_some(stats);

    let achievements = root
        .get("Achievements")
        .map_or(&[][..], |a| a.list("Achievements"));
    for entry in achievements.iter().take(64) {
        let Some(number) = entry.text("editorId").and_then(tables::achievement_number) else {
            continue;
        };
        if number >= 64 {
            continue;
        }
        let unlocked = entry.flag("unlocked").unwrap_or(false);
        profile.achievements.push(Achievement {
            number,
            name: tables::achievement_name(number).map(str::to_owned),
            unlocked,
            confirmed_by_server: entry.flag("unlockConfirmedByServer"),
            progress: entry.number("progress"),
            unlocked_at_ms: None,
        });
    }
    profile.achievements_unlocked =
        len_u32(profile.achievements.iter().filter(|a| a.unlocked).count());
    profile.inventory_items = len_u32(root.list("Inventory").len());
    profile.online_inventory_items = len_u32(root.list("OnlineInventoryCache").len());

    let custom = root
        .get("CustomProfileData")
        .map_or(&[][..], Value::entries);
    for (key, entry) in custom.iter().take(256) {
        let text = entry.text("value").unwrap_or("");
        match key.as_str() {
            "TAG_STORY_COMPLETE_SEEN" => {
                profile.story_complete_seen = json_strings(text)
                    .into_iter()
                    .filter(|tag| {
                        !tag.is_empty()
                            && tag.len() <= 64
                            && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    })
                    .take(16)
                    .collect();
            }
            "TAG_NEW_ITEM_SEEN_LIST" => {
                profile.new_items_seen = Some(len_u32(json_strings(text).len()));
            }
            "CustomProfileCheckpoints" => {
                profile.checkpoint_history = serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|value| value.get("size")?.as_u64())
                    .and_then(|size| u32::try_from(size).ok());
            }
            _ => {
                let valid_key = !key.is_empty()
                    && key.len() <= 128
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
                if !valid_key {
                    continue;
                }
                // Only booleans and numbers: free text could be anything.
                let plain = text.trim().trim_matches('"');
                profile.flags.push(ProfileFlag {
                    key: key.clone(),
                    enabled: match plain {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    },
                    number: plain
                        .parse::<f64>()
                        .ok()
                        .filter(|number| number.is_finite()),
                    synced: entry.flag("synced"),
                });
            }
        }
    }
    profile
}

/// A JSON array of strings stored as text; empty when it is anything else.
fn json_strings(text: &str) -> Vec<String> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Array(items)) => items
            .into_iter()
            .take(100_000)
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn summary(document: &Document) -> Summary {
    let newest = document
        .slots
        .iter()
        .map(|slot| (slot.saved_at_ms, &slot.header))
        .chain(document.profiles.iter().map(|p| (p.saved_at_ms, &p.header)))
        .chain(
            document
                .local_profiles
                .iter()
                .map(|p| (p.saved_at_ms, &p.header)),
        )
        .chain(
            document
                .system_data
                .iter()
                .map(|s| (s.saved_at_ms, &s.header)),
        )
        .filter_map(|(at, header)| Some((at?, header)))
        .max_by_key(|(at, _)| *at);

    // Best progress over every copy of the campaign profile.
    let campaigns: Vec<&CampaignProfile> = document
        .profiles
        .iter()
        .filter_map(|profile| profile.campaign.as_ref())
        .chain(
            document
                .slots
                .iter()
                .filter_map(|slot| slot.profile.as_ref()),
        )
        .collect();
    let best = |value: fn(&CampaignProfile) -> Option<u64>| {
        campaigns
            .iter()
            .filter_map(|campaign| value(campaign))
            .max()
    };
    let chapters_reached = campaigns
        .iter()
        .map(|campaign| campaign.chapters_reached.len())
        .max();

    let newest_slot = document
        .slots
        .iter()
        .filter(|slot| slot.resume.is_some() || slot.checkpoint.is_some())
        .max_by_key(|slot| slot.saved_at_ms);
    let difficulty = newest_slot.and_then(|slot| {
        slot.resume
            .as_ref()
            .and_then(|state| state.difficulty)
            .or_else(|| slot.checkpoint.as_ref()?.difficulty)
    });

    let newest_state =
        newest_slot.and_then(|slot| slot.resume.as_ref().or(slot.checkpoint.as_ref()));
    let mut gadgets: Vec<(u32, &str)> = newest_state
        .map(|state| {
            state
                .attached_gadgets
                .iter()
                .filter_map(|gadget| {
                    Some((gadget.slot.unwrap_or(u32::MAX), gadget.name.as_deref()?))
                })
                .collect()
        })
        .unwrap_or_default();
    gadgets.sort_unstable();
    let equipped_gadgets = gadgets
        .into_iter()
        .take(8)
        .map(|(_, name)| name.to_owned())
        .collect();

    let finale_unlocked = |achievements: &[Achievement]| {
        achievements
            .iter()
            .any(|a| a.unlocked && a.number == tables::STORY_FINALE_ACHIEVEMENT)
    };
    let finished_slot = document.slots.iter().any(|slot| {
        [&slot.resume, &slot.checkpoint]
            .into_iter()
            .flatten()
            .any(|state| state.finished == Some(true))
    });
    let story_seen = document.local_profiles.iter().any(|profile| {
        profile.story_complete_seen.iter().any(|tag| tag == "Main")
            || finale_unlocked(&profile.achievements)
    });
    let emulator_finale = document
        .emulator_files
        .iter()
        .any(|files| finale_unlocked(&files.achievements));
    let has_story_source = !document.slots.is_empty() || !document.local_profiles.is_empty();
    let story_completed = (finished_slot || story_seen || emulator_finale)
        .then_some(true)
        .or(has_story_source.then_some(false));

    let local_best = document
        .local_profiles
        .iter()
        .filter(|profile| !profile.achievements.is_empty())
        .max_by_key(|profile| profile.achievements_unlocked);
    let (achievements_unlocked, achievements_total) = match local_best {
        Some(profile) => (
            Some(profile.achievements_unlocked),
            Some(len_u32(profile.achievements.len())),
        ),
        None => (
            document
                .emulator_files
                .iter()
                .map(|files| files.achievements_unlocked)
                .max(),
            None,
        ),
    };

    Summary {
        last_saved_at_ms: newest.map(|(at, _)| at),
        game_version: newest.and_then(|(_, header)| header.game_version.clone()),
        playtime_seconds: best(|c| c.playtime_seconds),
        highest_chapter: best(|c| c.highest_chapter.map(u64::from))
            .and_then(|chapter| u8::try_from(chapter).ok()),
        chapters_reached: chapters_reached.and_then(|n| u8::try_from(n).ok()),
        checkpoints_unlocked: best(|c| Some(c.unlocked_checkpoints.len() as u64))
            .and_then(|n| u32::try_from(n).ok()),
        collectibles_found: best(|c| Some(c.unlocked_collectibles.len() as u64))
            .and_then(|n| u32::try_from(n).ok()),
        collectibles_total: tables::COLLECTIBLES_TOTAL,
        story_completed,
        difficulty,
        current_outfit: newest_state.and_then(|state| state.outfit_name.clone()),
        equipped_gadgets,
        most_used_gadget: most_used_gadget(document),
        achievements_unlocked,
        achievements_total,
    }
}

/// Reads one gadget-use stat.
type UseCount = fn(&GameStats) -> Option<u32>;

/// The gadget with the highest use count over every stats copy.
fn most_used_gadget(document: &Document) -> Option<String> {
    let all_stats: Vec<&GameStats> = document
        .local_profiles
        .iter()
        .filter_map(|profile| profile.stats.as_ref())
        .chain(
            document
                .emulator_files
                .iter()
                .filter_map(|files| files.stats.as_ref()),
        )
        .collect();
    let uses: [(&str, UseCount); 8] = [
        ("watch", |s| s.gadget_watch_uses),
        ("laser", |s| s.gadget_laser_uses),
        ("dart", |s| s.gadget_dart_uses),
        ("blast", |s| s.gadget_blast_uses),
        ("smoke", |s| s.gadget_smoke_uses),
        ("shockwave", |s| s.gadget_shockwave_uses),
        ("missile", |s| s.gadget_missile_uses),
        ("explosive", |s| s.gadget_explosive_uses),
    ];
    let mut best: Option<(&str, u32)> = None;
    for (name, get) in uses {
        let count = all_stats
            .iter()
            .filter_map(|stats| get(stats))
            .max()
            .unwrap_or(0);
        if count > 0 && best.is_none_or(|(_, top)| count > top) {
            best = Some((name, count));
        }
    }
    best.map(|(name, _)| name.to_owned())
}
