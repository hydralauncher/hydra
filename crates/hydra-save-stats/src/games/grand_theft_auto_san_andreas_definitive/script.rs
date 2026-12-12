//! Progress kept in script globals: story strands, side activities,
//! safehouses and the 100% counters. Global names and the values that mean
//! "done" follow clokyyyy/GTA-Trilogy-Definitive-Edition-SE `SanAndreasCatalogue` (MIT).

use super::container::Globals;
use super::doc::{Activities, Safehouses, ScriptCounted, Story, Strand};
use super::names;

/// Set once the global reaches `on`.
fn reached(globals: &Globals, name: &str, on: i64) -> Option<bool> {
    globals.int(name).map(|value| value >= on)
}

fn flag(globals: &Globals, name: &str) -> Option<bool> {
    reached(globals, name, 1)
}

/// Ids whose flag global is set.
fn set_ids(globals: &Globals, entries: &[(&'static str, &str)]) -> Vec<&'static str> {
    entries
        .iter()
        .filter(|(_, name)| flag(globals, name) == Some(true))
        .map(|(id, _)| *id)
        .collect()
}

pub fn story(globals: &Globals) -> Option<Story> {
    let mut missions_passed = Vec::new();
    let mut strands = Vec::new();
    let mut total = 0u32;
    for strand in &names::STRANDS {
        let Some(counter) = globals.int(strand.counter) else {
            continue;
        };
        let mut passed = 0u32;
        for &(mission, launch) in strand.missions {
            if counter > launch {
                passed += 1;
                missions_passed.push(mission);
            }
        }
        let strand_total = u32::try_from(strand.missions.len()).unwrap_or(0);
        total += strand_total;
        strands.push(Strand {
            id: strand.id,
            counter,
            passed,
            total: strand_total,
        });
    }
    if strands.is_empty() {
        return None;
    }
    let catalina_robberies = set_ids(globals, &names::CATALINA_ROBBERIES);
    for robbery in &catalina_robberies {
        missions_passed.push(robbery);
    }
    let king_in_exile = reached(globals, "FLAG_TRIGGER_TRAILOR_CUT", 2);
    if king_in_exile == Some(true) {
        missions_passed.push("king_in_exile");
    }
    total += u32::try_from(names::CATALINA_ROBBERIES.len()).unwrap_or(0) + 1;
    Some(Story {
        missions_passed_count: u32::try_from(missions_passed.len()).unwrap_or(0),
        missions_passed,
        missions_total: total,
        strands,
        catalina_robberies,
        catalina_counter: globals.int("CAT_COUNTER"),
        king_in_exile,
    })
}

pub fn activities(globals: &Globals) -> Activities {
    let shooting_range_rounds = globals.ints("SH_RANGE.SR_RANGE_LEVEL").map(|levels| {
        u32::try_from(levels.iter().filter(|&&level| level >= 4).count()).unwrap_or(0)
    });
    let races_won = globals
        .ints("GOT_RACE_MADE_PROGRESS")
        .map(|races| u32::try_from(races.iter().filter(|&&race| race != 0).count()).unwrap_or(0));
    Activities {
        taxi_driver: flag(globals, "DONE_TAXIODD_PROGRESS"),
        paramedic: flag(globals, "DONE_AMBULANCE_PROGRESS"),
        vigilante: flag(globals, "DONE_COPCAR_PROGRESS"),
        firefighter: flag(globals, "DONE_FIRETRUCK_PROGRESS"),
        burglary: flag(globals, "DONE_BURGLARY_PROGRESS"),
        pimping: flag(globals, "PIMP_PASSED_ONCE"),
        trucking: flag(globals, "DONE_TRUCK_PROGRESS"),
        quarry: flag(globals, "DONE_QUARRY_PROGRESS"),
        freight_train_levels: globals.int("FREIGHT.FLAG_FREIGHT_PASSED_1STIME"),
        valet_parking: flag(globals, "VALET_MISSION_COMPLETED"),
        courier_los_santos: flag(globals, "COURIERLA_PASSED_ONCE"),
        courier_san_fierro: flag(globals, "COURIERSF_PASSED_ONCE"),
        courier_las_venturas: flag(globals, "COURIERLV_PASSED_ONCE"),
        driving_school: flag(globals, "DRIVING_TEST_PASSED"),
        pilot_school: flag(globals, "PILOT_TEST_PASSED"),
        pilot_licence: flag(globals, "D5_PILOT_LICENCE_OBTAINED"),
        pilot_school_rewards: set_ids(
            globals,
            &[
                ("bronze", "D5_BRONZE_GENERATOR_UNLOCKED"),
                ("silver", "D5_SILVER_GENERATOR_UNLOCKED"),
                ("gold", "D5_GOLD_GENERATOR_UNLOCKED"),
            ],
        ),
        bike_school: flag(globals, "BS_PASSED"),
        bike_school_golds: set_ids(
            globals,
            &[
                ("the_360", "BS_THE360_GOLDACHIEVED"),
                ("the_180", "BS_THE180_GOLDACHIEVED"),
                ("wheelie", "BS_WHEELIE_GOLDACHIEVED"),
                ("jump_and_stop", "BS_JUMPSTOP_GOLDACHIEVED"),
                ("stoppie", "BS_STOPPIE_GOLDACHIEVED"),
                ("jump_and_stoppie", "BS_JUMPSTOPPIE_GOLDACHIEVED"),
            ],
        ),
        boat_school: flag(globals, "BOAT_PASSED_ONCE"),
        boat_school_golds: set_ids(
            globals,
            &[
                ("basic_seamanship", "BOAT_ACCELERATE_GOLDACHIEVED"),
                ("plot_a_course", "BOAT_SIMPLECIRCUIT_GOLDACHIEVED"),
                ("fat_slalom", "BOAT_SLALOM_GOLDACHIEVED"),
                ("jump_and_speed", "BOAT_SKIJUMP_GOLDACHIEVED"),
                ("land_sea_and_air", "BOAT_HOVER_GOLDACHIEVED"),
            ],
        ),
        race_tournament: flag(globals, "GOT_RACE_MISSION_COMPLETE"),
        races_won,
        bmx_challenge: flag(globals, "DONE_BMX_STUNT_PROGRESS"),
        nrg500_challenge: flag(globals, "DONE_NRG500_STUNT_PROGRESS"),
        kickstart: flag(globals, "FLAG_KICKSTART_PASSED_1STIME"),
        blood_bowl: flag(globals, "BLOOD_PASSED_ONCE"),
        chiliad_challenge: flag(globals, "FLAG_MTBIKE_PASSED_1STIME"),
        triathlons: flag(globals, "FLAG_TRIATHALON_PASSED_1STIME"),
        dirt_bike_challenge: flag(globals, "FLAG_SHTR_PASSED_1STIME"),
        lowrider_challenge_unlocked: flag(globals, "LOWRIDER_MINIGAME_UNLOCKED"),
        export_lists_complete: flag(globals, "IMPEXP.IMPEXP_IS_COMPLETE"),
        shooting_range_rounds,
        gyms_beaten: set_ids(
            globals,
            &[
                ("ganton_boxing", "GYMLS.GYM_LS_DEFEATED"),
                ("cobra_kung_fu", "GYMSF.GYM_SF_DEFEATED"),
                ("below_the_belt_kickboxing", "GYMLV.GYM_LV_DEFEATED"),
            ],
        ),
        basketball_unlocked: flag(globals, "BBALL_UNLOCKED"),
        valet_unlocked: flag(globals, "VALET_UNLOCKED"),
        keycard_from_millie: flag(globals, "KEYCARD_AQUIRED_FROM_MILLIE"),
        zero_rc_shop_bought: flag(globals, "ZEROS_PROPERTY_BOUGHT"),
        outfits: set_ids(
            globals,
            &[
                ("valet", "FLAG_PLAYER_GOT_VALET_UNIFORM"),
                ("croupier", "FLAG_PLAYER_GOT_CASINO_UNIFORM"),
                ("gimp_suit", "FLAG_PLAYER_GOT_GIMP_SUIT"),
                ("police", "FLAG_PLAYER_GOT_POLICE_UNIFORM"),
                ("rural", "FLAG_PLAYER_GOT_COUNTRY_CLOTHES"),
                ("mechanic", "FLAG_GOT_MECHANIC_CLOTHES"),
                ("medic", "FLAG_GOT_MEDIC_CLOTHES"),
                ("pimp_suit", "FLAG_GOT_PIMP_CLOTHES"),
            ],
        ),
        clothes_shops_visited: set_ids(
            globals,
            &[
                ("binco", "FLAG_BOUGHT_FROM_BINCO"),
                ("prolaps", "FLAG_BOUGHT_FROM_PROLAPSE"),
                ("suburban", "FLAG_BOUGHT_FROM_SUBURBAN"),
                ("zip", "FLAG_BOUGHT_FROM_ZIP"),
                ("victim", "FLAG_BOUGHT_FROM_VICTIM"),
                ("didier_sachs", "FLAG_BOUGHT_FROM_DIDIESSACHS"),
            ],
        ),
    }
}

pub fn safehouses(globals: &Globals) -> Option<Safehouses> {
    let bought = globals.ints("ALREADY_BOUGHT_HOUSE")?;
    let owned: Vec<&'static str> = names::SAFEHOUSES
        .iter()
        .filter(|(index, _)| bought.get(*index).is_some_and(|&value| value != 0))
        .map(|(_, id)| *id)
        .collect();
    Some(Safehouses {
        owned_count: u32::try_from(owned.len()).unwrap_or(0),
        owned,
    })
}

pub fn script_counted(globals: &Globals) -> Option<ScriptCounted> {
    let counted = ScriptCounted {
        tags: globals.int("RETURNED_TAGS"),
        snapshots: globals.int("RETURNED_SNAPSHOTS"),
        horseshoes: globals.int("RETURNED_SHOEHORSES"),
        oysters: globals.int("RETURNED_OYSTERS"),
        respect: globals.int("RETURNED_RESPECT"),
        cities_passed: globals.int("RETURN_CITIES_PASSED"),
    };
    let any = counted.tags.is_some()
        || counted.snapshots.is_some()
        || counted.horseshoes.is_some()
        || counted.oysters.is_some()
        || counted.respect.is_some()
        || counted.cities_passed.is_some();
    any.then_some(counted)
}
