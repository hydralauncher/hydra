//! Grand Theft Auto: San Andreas – The Definitive Edition (Steam 1547000).
//!
//! Saves live in `<Documents>/Rockstar Games/GTA San Andreas Definitive
//! Edition/Profiles/<profile>/GTASAsf<N>.sav`; settings in `.../Config/
//! WindowsNoEditor/GameUserSettings.ini`. The format is not the original
//! game's `BLOCK` layout: a header with an MD5 seal, then named sections
//! (`container.rs`). Most sections keep the original structures
//! (`blocks.rs`); progress kept by the mission scripts is found by name
//! through the zlib-compressed symbol table each save carries (`script.rs`).
//!
//! Sources (facts only, no code copied):
//! - <https://github.com/clokyyyy/GTA-Trilogy-Definitive-Edition-SE> (MIT): header, seal,
//!   section list, METADATA records and symbol table, SCRIPTS layout, story
//!   strand counters and launch values, activity and safehouse globals.
//! - <https://github.com/gta-reversed/gta-reversed> (no license): stat ids
//!   and names (`eStats.h`), stat caps (`CStats::IsStatCapped`), save order
//!   of CStats, `CPlayerInfoSaveStructure`, `CTheZones::Save`,
//!   `CGangWarsSaveStructure`, `CGarages::Save`/`CStoredCar`,
//!   `CShopping::Save`, tag alpha threshold, enums (`ePedType`, `eRadioID`,
//!   `eWeaponType`, `eLevelName`), the 99999 ammo cap.
//! - <https://github.com/Haddy18/sa-de-save-editor> (no license): the
//!   187-point total and `RETURN_PROGRESS_PERCENTAGE`.
//! - GTAMods wiki "Saves (GTA SA)": the original block contents, the
//!   `CStoredCar` flag bits, the clothes key scheme and slot order, and the
//!   rule that the SHOPPING flags follow `shopping.dat`.
//! - Name tables (`catalog.rs`, generated): vehicle names from SampSharp
//!   (<https://github.com/ikkentim/SampSharp>, Apache-2.0); clothes names from
//!   Slipe-Server (<https://github.com/mta-slipe/Slipe-Server>, MIT); colour
//!   names and RGB from the game's `carcols.dat`, tuning part names from the
//!   open.mp "Car Component IDs" and GTAMods "Carmods" pages, and the shop
//!   item order from the game's `shopping.dat` (facts only).
//!
//! Field offsets marked as measured were checked on six public sample saves
//! (revisions 33 and 41).

mod blocks;
mod catalog;
mod container;
mod doc;
mod names;
mod script;
mod settings;
mod stats;

use crate::{Game, SaveFile};
use blocks::StatsBlock;
use container::{Globals, Section};
use doc::*;
use stats::Stats;

pub const GAME: Game = Game {
    slug: "grand-theft-auto-san-andreas-definitive",
    contract_version: 1,
    steam_app_ids: &["1547000"],
    parse,
    #[cfg(feature = "schemas")]
    schema: crate::schema_of::<Document>,
};

/// Real saves are 0.4-0.6 MB.
const MAX_SAVE_BYTES: u64 = 4 * 1024 * 1024;
/// Total bytes read per snapshot.
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SLOTS: usize = 99;
/// `DateTime(1970-01-01).Ticks`.
const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;

fn parse(files: &[SaveFile]) -> Option<serde_json::Value> {
    let mut saves: Vec<(&SaveFile, u32)> = files
        .iter()
        .filter_map(|file| slot_number(file.file_name()).map(|slot| (file, slot)))
        .collect();
    saves.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.0.relative_path.cmp(&b.0.relative_path))
    });

    let mut budget = MAX_TOTAL_BYTES;
    let mut slots = Vec::new();
    for (file, slot) in saves {
        if slots.len() >= MAX_SLOTS {
            break;
        }
        if file.size > MAX_SAVE_BYTES || file.size > budget {
            continue;
        }
        budget -= file.size;
        let Ok(data) = file.read_prefix(MAX_SAVE_BYTES) else {
            continue;
        };
        if let Some(parsed) = read_slot(file, slot, &data) {
            slots.push(parsed);
        }
    }
    if slots.is_empty() {
        return None;
    }

    let settings = files
        .iter()
        .find(|file| {
            file.file_name()
                .eq_ignore_ascii_case("GameUserSettings.ini")
        })
        .and_then(settings::read);
    serde_json::to_value(Document { slots, settings }).ok()
}

/// `GTASAsf<N>.sav`, N 1-99.
fn slot_number(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let digits = lower.strip_prefix("gtasasf")?.strip_suffix(".sav")?;
    if digits.is_empty() || digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|slot| (1..=99).contains(slot))
}

fn read_slot(file: &SaveFile, slot: u32, data: &[u8]) -> Option<Slot> {
    let (header, sections_start) = container::read_header(data)?;
    let sections = container::sections(data, sections_start);
    let payload = |name: &str| -> Option<&[u8]> {
        let Section { start, end } = *sections.get(name)?;
        data.get(start..end)
    };

    let seal = container::seal_variant(data);
    let simple = payload("SIMPLE_VARIABLES").and_then(blocks::simple_vars);
    let globals = sections
        .get("METADATA")
        .and_then(|&section| container::metadata_text(data, section))
        .and_then(|text| {
            let scripts = payload("SCRIPTS")?;
            Globals::new(&text, scripts)
        })
        .filter(Globals::anchor_valid);
    let stats_block = payload("STATS").and_then(StatsBlock::read);
    let zones = payload("ZONES").and_then(blocks::zones);
    let gang_wars = payload("GANGWARS").and_then(blocks::gang_wars);

    let integrity = Integrity {
        checksum_valid: seal.is_some(),
        seal_variant: seal.map(|variant| match variant {
            "plain" => SealVariant::Plain,
            _ => SealVariant::Inverted,
        }),
        header_consistent: header.revision_repeated
            && simple
                .as_ref()
                .is_some_and(|vars| vars.raw_key == header.raw_mission_key),
        globals_located: globals.is_some(),
        sections_found: u32::try_from(sections.len()).unwrap_or(0),
        non_finite_stats: stats_block.as_ref().map_or(0, |block| block.non_finite),
        cheats_used: simple.as_ref().map(|vars| vars.player_cheated),
    };

    let clock = simple.as_ref().map(|vars| Clock {
        month: vars.month,
        day: vars.day,
        hour: vars.hour,
        minute: vars.minute,
        weekday: vars.weekday,
        ms_per_game_minute: vars.ms_per_game_minute,
        game_time_seconds: vars.time_in_ms / 1000,
    });
    let world = simple.as_ref().map(|vars| World {
        level: zones.as_ref().and_then(|zones| names::level(zones.level)),
        area: vars.area,
        old_weather: vars.old_weather,
        new_weather: vars.new_weather,
        forced_weather: (vars.forced_weather != -1).then_some(vars.forced_weather),
        max_wanted_level: vars.max_wanted_level,
        riot_active: vars.riot,
        map_cells_visited: zones.as_ref().map(|zones| zones.cells_visited),
    });

    let player = payload("PLAYERINFO")
        .and_then(blocks::player_info)
        .map(|info| Player {
            money: i64::from(info.money),
            display_money: i64::from(info.display_money),
            max_health: info.max_health,
            max_armour: info.max_armour,
            hours_without_eating: info.hours_without_eating,
            infinite_sprint: info.infinite_sprint,
            fast_reload: info.fast_reload,
            fireproof: info.fireproof,
            get_out_of_jail_free: info.get_out_of_jail_free,
            free_health_care: info.free_health_care,
            can_do_drive_by: info.can_do_drive_by,
            ped: payload("POOLS").and_then(blocks::player_ped),
        });

    let progress = stats_block.as_ref().map(|block| {
        let (made, total) = (block.float(0), block.float(1));
        Progress {
            percent: if total > 0.0 {
                round2(made / total * 100.0)
            } else {
                0.0
            },
            progress_made: made,
            total_progress: total,
            script_percent: globals
                .as_ref()
                .and_then(|globals| globals.number("RETURN_PROGRESS_PERCENTAGE", 0))
                .map(round2),
            missions_passed: block.int(147),
            total_missions: block.int(148),
            cities_unlocked: block.int(181),
            game_complete: globals
                .as_ref()
                .and_then(|globals| globals.int("GAME_COMPLETE"))
                .map(|value| value != 0),
        }
    });

    let tags = payload("TAGS").and_then(blocks::tags);
    let collectibles = Collectibles {
        tags: tags.as_ref().map(|tags| Counted {
            collected: i64::from(tags.sprayed),
            total: i64::from(tags.total),
        }),
        tags_unsprayed: tags.map(|tags| tags.unsprayed),
        snapshots: stats_block.as_ref().map(|block| counted(block, 231, 232)),
        horseshoes: stats_block.as_ref().map(|block| counted(block, 241, 242)),
        oysters: stats_block.as_ref().map(|block| counted(block, 243, 244)),
        unique_stunt_jumps: payload("STUNTJUMPS").and_then(blocks::stunt_jumps),
        script_counted: globals.as_ref().and_then(script::script_counted),
    };

    let territories = zones.as_ref().map(|zones| Territories {
        grove_street: zones.grove,
        ballas: zones.ballas,
        vagos: zones.vagos,
        control_percent: gang_wars.map(|(_, share)| round2(share * 100.0)),
        gang_wars_active: gang_wars.map(|(active, _)| active),
        script_owned_percent: globals
            .as_ref()
            .and_then(|globals| globals.int("PLAYER_TERRITORY_OWNED")),
    });

    let shopping_flags = payload("SHOPPING").and_then(blocks::shopping);
    let (owned, bought): (Vec<ShopItem>, Vec<ShopItem>) = shopping_flags
        .as_ref()
        .map(|flags| {
            flags
                .bought
                .iter()
                .map(|&index| shop_item(index))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .partition(|item| matches!(item.category, Some("clothes" | "haircut" | "tattoo")));
    let shopping = shopping_flags.as_ref().map(|flags| Shopping {
        items_bought: u32::try_from(flags.bought.len()).unwrap_or(u32::MAX),
        buyable_items: flags.buyable_items,
        price_modifiers: u32::try_from(flags.price_modifiers.len()).unwrap_or(u32::MAX),
        price_changes: flags
            .price_modifiers
            .iter()
            .map(|&(key, price)| PriceChange {
                key,
                item: names::clothes(key).or_else(|| {
                    u16::try_from(key)
                        .ok()
                        .and_then(names::car_mod)
                        .map(|(model, _, _)| model)
                }),
                price,
            })
            .collect(),
        bought,
    });
    let worn = payload("POOLS")
        .zip(stats_block.as_ref())
        .and_then(|(pools, block)| blocks::worn_clothes(pools, header.revision, block));
    let owned = shopping_flags.as_ref().map(|_| owned);
    let wardrobe = (worn.is_some() || owned.is_some()).then_some(Wardrobe { worn, owned });

    let stats = stats_block.as_ref().map(|block| {
        Stats::read(
            block,
            races(block),
            kills(block),
            radio(block),
            flag_stats(block),
        )
    });

    Some(Slot {
        slot,
        file: file.relative_path.clone(),
        save_revision: header.revision,
        build_version_id: simple.as_ref().map(|vars| vars.build_version_id),
        saved_at: unix_seconds(header.saved_ticks),
        last_mission_passed_key: header.mission_key.or_else(|| {
            stats_block
                .as_ref()
                .and_then(|b| b.last_mission_key.clone())
        }),
        integrity,
        clock,
        world,
        player,
        progress,
        story: globals.as_ref().and_then(script::story),
        collectibles: Some(collectibles),
        activities: globals.as_ref().map(script::activities),
        safehouses: globals.as_ref().and_then(script::safehouses),
        territories,
        garage_cars: payload("GARAGES").and_then(blocks::garage_cars),
        shopping,
        wardrobe,
        stats,
    })
}

fn shop_item(index: u16) -> ShopItem {
    let known = names::shop_item(usize::from(index));
    ShopItem {
        index,
        category: known.map(|(category, _)| category),
        item: known.map(|(_, item)| item),
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn counted(block: &StatsBlock, collected: usize, total: usize) -> Counted {
    Counted {
        collected: block.int(collected),
        total: block.int(total),
    }
}

/// Unreal `FDateTime` ticks (100 ns since 0001-01-01, UTC) to Unix seconds.
fn unix_seconds(ticks: i64) -> Option<i64> {
    let seconds = ticks.checked_sub(UNIX_EPOCH_TICKS)? / 10_000_000;
    (946_684_800..=4_102_444_800)
        .contains(&seconds)
        .then_some(seconds)
}

fn races(block: &StatsBlock) -> Vec<Race> {
    names::RACES
        .iter()
        .map(|race| Race {
            id: race.id,
            best_position: race.position.map(|id| block.int(usize::from(id))),
            best_time_seconds: race.time.map(|id| {
                if race.float_time {
                    block.rounded(usize::from(id))
                } else {
                    block.int(usize::from(id))
                }
            }),
            best_lap_seconds: race.lap.map(|id| block.int(usize::from(id))),
        })
        .collect()
}

fn kills(block: &StatsBlock) -> Vec<PedKills> {
    names::PED_TYPES
        .iter()
        .zip(block.kills)
        .map(|(&ped_type, kills)| PedKills {
            ped_type,
            kills: i64::from(kills),
        })
        .collect()
}

fn radio(block: &StatsBlock) -> Vec<RadioListen> {
    names::RADIO_STATIONS
        .iter()
        .zip(block.radio_ms)
        .map(|(&station, ms)| RadioListen {
            station,
            seconds: i64::from(ms) / 1000,
        })
        .collect()
}

fn flag_stats(block: &StatsBlock) -> Vec<FlagStat> {
    (302u16..=343)
        .map(|id| FlagStat {
            id,
            name: names::flag_stat_name(id),
            value: block.int(usize::from(id)),
        })
        .collect()
}
