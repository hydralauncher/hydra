//! Days Gone (Bend Studio, Unreal Engine 4.11 fork; Steam 1259420).
//!
//! Saves live in `%LOCALAPPDATA%/BendGame/Saved/<steam id>/SaveGames/`:
//! - `profile.sav`: a plain GVAS file (`PlayerSaveProfileBP_C`) in Bend's
//!   own dialect (see `tagged.rs`): the per-mode stat trackers (Freaker
//!   kills, headshots, accuracy), the trophy table with progress counters,
//!   Challenges and Horde Assault data, the last bike loadout, the loading
//!   tips met so far and a few profile options. Layout: tagged properties,
//!   a u32 (0), a second tagged block (`WeaponLockerTagNames`), a u32 (0),
//!   then a native trophy table: u32 count, then per trophy an FString id,
//!   i32 progress, i32 target and u32 unlocked flag.
//! - `slotNN.sav`, `autosaveNN.sav`, `checkpoint.sav`, `missionstart.sav`,
//!   `mainmenu.sav`, `arcademode.sav`: the world saves. Each is a GVAS file
//!   compressed with Oodle Kraken in a `pmOc` wrapper (`container.rs`). Hydra
//!   ships no Oodle decoder, so their content (story, skills, NERO
//!   injections, bike upgrades, camps, hordes, play time, difficulty) is not
//!   read; only the wrapper is reported and checked.
//! - `Config/WindowsNoEditor/GameUserSettings.ini`: options; the gameplay
//!   assists are reported.
//!
//! No file has a checksum. Trophy names come from the Steam achievement
//! schema (`tables.rs`); every other id is the game's own.

mod container;
mod document;
mod tables;
mod tagged;

use crate::source::SaveFile;
use document::*;
use tagged::{Parser, Property, Value, field};

pub const GAME: crate::Game = crate::Game {
    slug: "days-gone",
    contract_version: 1,
    steam_app_ids: &["1259420"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Profiles are 8-15 KiB; anything far bigger is not one.
const MAX_PROFILE_BYTES: u64 = 4 * 1024 * 1024;
/// World saves are 0.1-3 MiB compressed.
const MAX_SLOT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;
const MAX_PROFILES: usize = 8;
const MAX_SLOTS: usize = 256;
/// Caps for the lists copied into the document (the schema's limits).
const MAX_TIPS: usize = 512;
const MAX_TROPHIES: usize = 128;
const MAX_ITEMS: usize = 512;

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut profiles: Vec<(Vec<u8>, Profile)> = Vec::new();
    let mut slots: Vec<Slot> = Vec::new();
    let mut settings: Option<(i64, Settings)> = None;

    for file in files {
        let name = file.file_name().to_ascii_lowercase();
        let modified = file.modified_at_ms.unwrap_or(0);
        if name == "gameusersettings.ini" {
            if file.raw_path.contains("BendGame")
                && settings.as_ref().is_none_or(|(at, _)| modified >= *at)
                && let Ok(bytes) = file.read_prefix(MAX_SETTINGS_BYTES)
                && let Some(read) = read_settings(&bytes)
            {
                settings = Some((modified, read));
            }
            continue;
        }
        let Some(stem) = name.strip_suffix(".sav") else {
            continue;
        };
        if stem == "profile" {
            let Ok(bytes) = file.read_prefix(MAX_PROFILE_BYTES) else {
                continue;
            };
            if profiles.len() >= MAX_PROFILES || profiles.iter().any(|(seen, _)| *seen == bytes) {
                continue;
            }
            if let Some(profile) = read_profile(&file.relative_path, &bytes) {
                profiles.push((bytes, profile));
            }
        } else if slots.len() < MAX_SLOTS
            && let Ok(bytes) = file.read_prefix(MAX_SLOT_BYTES)
            && let Some(slot) = read_slot(file, stem, &bytes)
        {
            slots.push(slot);
        }
    }
    if profiles.is_empty() && slots.is_empty() {
        return None;
    }

    let mut profiles: Vec<Profile> = profiles.into_iter().map(|(_, profile)| profile).collect();
    profiles.sort_by(|a, b| {
        b.saved_at_local_ms
            .cmp(&a.saved_at_local_ms)
            .then_with(|| a.file.cmp(&b.file))
    });
    slots.sort_by(|a, b| {
        b.file_modified_at_ms
            .cmp(&a.file_modified_at_ms)
            .then_with(|| a.file.cmp(&b.file))
    });
    let document = Document {
        profiles,
        slots,
        settings: settings.map(|(_, settings)| settings),
    };
    serde_json::to_value(document).ok()
}

fn read_slot(file: &SaveFile, stem: &str, bytes: &[u8]) -> Option<Slot> {
    let container = container::read(bytes)?;
    let (kind, index) = slot_kind(stem);
    Some(Slot {
        file: file.relative_path.clone(),
        kind,
        index,
        file_modified_at_ms: file.modified_at_ms.filter(|at| *at >= 0),
        compression: container.compression,
        compressed_bytes: container.compressed_bytes,
        uncompressed_bytes: container.uncompressed_bytes,
        chunks: container.chunks,
        stored_chunks: container.stored_chunks,
        // Unreal's default compression chunk, the only one Bend writes.
        container_consistent: container.consistent && container.chunk_size == 128 * 1024,
    })
}

fn slot_kind(stem: &str) -> (&'static str, Option<u32>) {
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok())
    };
    if let Some(index) = numbered("slot") {
        return ("manual", Some(index));
    }
    if let Some(index) = numbered("autosave") {
        return ("autosave", Some(index));
    }
    let kind = match stem {
        "checkpoint" => "checkpoint",
        "missionstart" => "mission_start",
        "mainmenu" => "main_menu",
        "arcademode" => "horde_assault",
        _ => "other",
    };
    (kind, None)
}

fn read_profile(path: &str, bytes: &[u8]) -> Option<Profile> {
    let (header, mut parser) = Parser::new(bytes)?;
    if !header.save_class.contains("PlayerSaveProfile") {
        return None;
    }
    let mut props = Vec::new();
    let mut extra = Vec::new();
    let mut raw_trophies = Vec::new();
    let complete = parser.properties_into(&mut props).is_some()
        && (|| {
            // UObject's "has guid" flag, Bend's second block, a zero.
            parser.u32()?;
            parser.properties_into(&mut extra)?;
            parser.u32()?;
            read_trophy_table(&mut parser, &mut raw_trophies)?;
            Some(parser.remaining() == 0)
        })()
        .unwrap_or(false);

    let trophies: Vec<Trophy> = raw_trophies
        .into_iter()
        .take(MAX_TROPHIES)
        .map(|(id, progress, target, unlocked)| {
            let info = tables::trophy_info(&id);
            Trophy {
                achievement: info.map(|info| info.achievement),
                steam_achievement: info.map(|info| info.steam_api_name),
                id,
                progress: i64::from(progress),
                target: i64::from(target),
                unlocked,
            }
        })
        .collect();
    let trophies_unlocked = trophies.iter().filter(|trophy| trophy.unlocked).count();
    let skills_unlocked = trophy_counter(
        &trophies,
        &[
            "im_out_of_control",
            "theres_no_stopping_me",
            "mr_fahrenheit",
        ],
        45,
    );
    let collectibles_found = trophy_counter(
        &trophies,
        &["wannabe_fortune_hunter", "the_broken_roadshow"],
        181,
    );
    let trophies_consistent = trophies.iter().all(trophy_consistent);

    let stats = StatTrackers {
        story: stat_tracker(&props, "StatTracker_Story"),
        permadeath: stat_tracker(&props, "StatTracker_Permadeath"),
        permadeath_act: stat_tracker(&props, "StatTracker_PermadeathAct"),
        speed_run: stat_tracker(&props, "StatTracker_SpeedRun"),
    };
    let accuracy_consistent = stats.story.as_ref().and_then(accuracy_consistent);

    let list_len = |name: &str| {
        field(&props, name)
            .and_then(Value::as_list)
            .map_or(0, |items| u32::try_from(items.len()).unwrap_or(u32::MAX))
    };
    let metadata = field(&props, "MetaData").map(|meta| Metadata {
        save_game_size: meta.get("SaveGameSize").and_then(Value::as_i64),
        save_game_type: meta
            .get("SaveGameType")
            .and_then(Value::as_str)
            .map(|value| tables::snake(value.trim_start_matches("ESaveGameType_"))),
    });

    Some(Profile {
        file: path.to_owned(),
        build: Build {
            engine: header.engine,
            save_game_version: header.save_game_version,
            ue4_version: header.ue4_version,
        },
        version: int(&props, "Version"),
        saved_at_local_ms: field(&props, "SaveDateTime")
            .and_then(ticks)
            .and_then(tagged::ticks_to_unix_ms)
            .filter(|ms| *ms >= 0),
        has_beaten_game_on_hard_mode: boolean(&props, "HasBeatenGameOnHardMode"),
        has_played_introduction_cinematic: boolean(&props, "HasPlayedIntroductionCinematic"),
        handled_first_boot_display: boolean(&props, "bHandledFirstBootDisplay"),
        debug_ux_testing_build: boolean(&props, "Debug_UXTestingBuildActive"),
        player_region: field(&props, "PlayerRegion")
            .and_then(Value::as_str)
            .map(tables::region)
            .filter(|region| !region.is_empty()),
        trophies_unlocked: u32::try_from(trophies_unlocked).unwrap_or(u32::MAX),
        skills_unlocked,
        collectibles_found,
        trophies,
        stats,
        last_bike_loadout: field(&props, "LastBikeLoadout").map(bike_loadout),
        vehicle: field(&props, "VehicleDetails").map(|details| Vehicle {
            bike_part_versions: details
                .get("BikePartVersion")
                .and_then(Value::as_list)
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_i64)
                .take(MAX_ITEMS)
                .collect(),
            bike_skins: names(details.get("BikeSkins"), MAX_ITEMS),
        }),
        challenges: field(&props, "DLCSaveData").map(challenges),
        horde_assault: field(&props, "ArcadeSaveData").map(|data| HordeAssault {
            xp: data.get("XP").and_then(Value::as_i64),
            equipped_character: text(data.get("EquippedCharacter")),
            equipped_modifiers: names(data.get("EquippedModifiers"), 8),
            owned_items: named_values(data.get("OwnedItems")),
        }),
        loading_tips: LoadingTips {
            story: names(field(&props, "LoadingTips"), MAX_TIPS),
            dlc: names(field(&props, "DLCLoadingTips"), MAX_TIPS),
            horde_assault: names(field(&props, "HALoadingTips"), MAX_TIPS),
        },
        profile_settings: profile_settings(&props),
        weapon_locker: names(field(&extra, "WeaponLockerTagNames"), 256),
        photo_mode_presets: list_len("PhotoModePresets"),
        database_records: list_len("ProfileDatabaseRecords"),
        actor_records: list_len("ActorRecords"),
        metadata,
        integrity: ProfileIntegrity {
            complete,
            unknown_values: parser.stats.unknown_values,
            accuracy_consistent,
            trophies_consistent,
        },
    })
}

fn read_trophy_table(parser: &mut Parser, out: &mut Vec<(String, i32, i32, bool)>) -> Option<()> {
    let count = usize::try_from(parser.u32()?).ok()?;
    // Each row is at least a 5-byte id and three 4-byte numbers.
    if count > parser.remaining() / 17 {
        return None;
    }
    for _ in 0..count {
        let id = parser.string()?;
        let progress = parser.i32()?;
        let target = parser.i32()?;
        let unlocked = parser.u32()? != 0;
        out.push((id, progress, target, unlocked));
    }
    Some(())
}

/// A counter stops at its target and earning flips the flag; a one-off
/// trophy holds a positive value exactly when earned.
fn trophy_consistent(trophy: &Trophy) -> bool {
    if trophy.progress < 0 {
        return false;
    }
    if trophy.target > 0 {
        trophy.progress <= trophy.target && trophy.unlocked == (trophy.progress >= trophy.target)
    } else {
        trophy.unlocked == (trophy.progress > 0)
    }
}

fn accuracy_consistent(tracker: &StatTracker) -> Option<bool> {
    let fired = tracker.bullets_fired?;
    let hit = tracker.bullets_hit?;
    let accuracy = tracker.accuracy_percent?;
    let expected = if fired > 0 {
        100.0 * hit as f64 / fired as f64
    } else {
        100.0
    };
    Some((accuracy - expected).abs() < 0.01)
}

fn stat_tracker(props: &[Property], name: &str) -> Option<StatTracker> {
    let tracker = field(props, name)?.as_struct()?;
    Some(StatTracker {
        freaker_kills: int(tracker, "FreakerKills"),
        melee_kills: int(tracker, "MeleeKills"),
        headshots: int(tracker, "Headshots"),
        stealth_takedowns: int(tracker, "StealthTakedowns"),
        near_fatal_encounters: int(tracker, "NearFatalEncounters"),
        medkits_used: int(tracker, "MedkitsUsed"),
        bullets_fired: int(tracker, "BulletsFired"),
        bullets_hit: int(tracker, "BulletsPawnImpacted"),
        accuracy_percent: field(tracker, "Accuracy")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(round4),
    })
}

/// The highest progress of a group of trophies that share one counter,
/// capped at the last target.
fn trophy_counter(trophies: &[Trophy], achievements: &[&str], cap: u32) -> Option<u32> {
    trophies
        .iter()
        .filter(|trophy| {
            trophy
                .achievement
                .is_some_and(|name| achievements.contains(&name))
        })
        .map(|trophy| {
            u32::try_from(trophy.progress.max(0))
                .unwrap_or(u32::MAX)
                .min(cap)
        })
        .max()
}

fn bike_loadout(loadout: &Value) -> BikeLoadout {
    let mut parts = Vec::new();
    let mut other = Vec::new();
    for id in names(loadout.get("_bp"), MAX_ITEMS) {
        let part = id
            .strip_prefix("Item.BikePart.")
            .and_then(|rest| rest.rsplit_once('.'))
            .and_then(|(slot, variant)| {
                let variant: u32 = variant.parse().ok()?;
                if slot.contains('.') {
                    return None;
                }
                let slot = tables::snake(slot);
                let info = tables::bike_part(&slot, variant);
                Some(BikePart {
                    slot,
                    category: info.category,
                    name: info.name,
                    tier: info.tier,
                    variant,
                })
            });
        match part {
            Some(part) if parts.len() < 64 => parts.push(part),
            Some(_) => {}
            None if other.len() < 32 => other.push(id),
            None => {}
        }
    }
    let theme = |name: &str| text(loadout.get(name)).filter(|id| id != "None");
    BikeLoadout {
        parts,
        other,
        paint: theme("_pt"),
        base: theme("_bt"),
        decal: theme("_tt"),
    }
}

fn challenges(data: &Value) -> Challenges {
    Challenges {
        equipped_character: text(data.get("EquippedCharacter")),
        equipped_bike_skin: text(data.get("EquippedBikeSkin")),
        equipped_rings: ["EquippedRingA", "EquippedRingB"]
            .iter()
            .filter_map(|name| text(data.get(name)))
            .collect(),
        unlocked: names(data.get("UnlockedChallenges"), 64),
        scores: named_values(data.get("Scores"))
            .into_iter()
            .take(256)
            .collect(),
        owned_items: named_values(data.get("OwnedItems")),
    }
}

fn profile_settings(props: &[Property]) -> Vec<ProfileSetting> {
    field(props, "ModifiedEntries")
        .and_then(Value::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let kind = entry.get("Type")?.as_str()?;
            let kind = kind.rsplit("::").next().unwrap_or(kind);
            let value = entry.get("Value")?.as_f64()?;
            value.is_finite().then(|| ProfileSetting {
                setting: tables::snake(kind),
                value: round4(value),
            })
        })
        .filter(|setting| !setting.setting.is_empty())
        .take(64)
        .collect()
}

/// `Name -> Int` map entries.
fn named_values(map: Option<&Value>) -> Vec<NamedValue> {
    map.and_then(Value::as_map)
        .unwrap_or_default()
        .iter()
        .filter_map(|(key, value)| {
            Some(NamedValue {
                id: key.as_str()?.to_owned(),
                value: value.as_i64()?,
            })
        })
        .take(MAX_ITEMS)
        .collect()
}

fn names(list: Option<&Value>, cap: usize) -> Vec<String> {
    list.and_then(Value::as_list)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .filter(|name| !name.is_empty())
        .take(cap)
        .map(str::to_owned)
        .collect()
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn int(props: &[Property], name: &str) -> Option<i64> {
    field(props, name).and_then(Value::as_i64)
}

fn boolean(props: &[Property], name: &str) -> Option<bool> {
    field(props, name).and_then(Value::as_bool)
}

fn ticks(value: &Value) -> Option<i64> {
    match value {
        Value::Ticks(ticks) => Some(*ticks),
        _ => None,
    }
}

/// f32 values carry noise past the fourth decimal.
fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// `[/Script/Engine.GameUserSettings]` assists.
fn read_settings(bytes: &[u8]) -> Option<Settings> {
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(bytes));
    let mut in_section = false;
    let mut settings = Settings {
        game_speed: None,
        aim_snap: None,
        aim_stickiness: None,
        aim_friction: None,
        auto_complete_reaction_events: None,
        track_assist: None,
        repeated_button_hold: None,
        interface_language: None,
    };
    let mut found = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == "[/Script/Engine.GameUserSettings]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| in_section) else {
            continue;
        };
        let number = || value.trim().parse::<u32>().ok();
        let flag = || match value.trim() {
            "True" | "true" => Some(true),
            "False" | "false" => Some(false),
            _ => None,
        };
        match key.trim() {
            "GameSpeed" => settings.game_speed = number(),
            "bAimSnapEnabled" => settings.aim_snap = flag(),
            "AimStickinessSensitivity" => settings.aim_stickiness = number(),
            "AimFrictionSensitivity" => settings.aim_friction = number(),
            "bAutoCompleteReactionEventsEnabled" => {
                settings.auto_complete_reaction_events = flag();
            }
            "bTrackAssistEnabled" => settings.track_assist = flag(),
            "bRepeatedButtonHoldEnabled" => settings.repeated_button_hold = flag(),
            "InterfaceLanguage" => settings.interface_language = number(),
            _ => continue,
        }
        found = true;
    }
    found.then_some(settings)
}
