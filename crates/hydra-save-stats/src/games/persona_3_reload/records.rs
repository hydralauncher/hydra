use super::document::{Place, PlaceUse, Records, Story};
use crate::games::atlus::counters::Counters;

const ENEMIES_DEFEATED: usize = 273;
const ALL_OUT_ATTACKS: usize = 89;
const ADVANTAGE_BATTLES: usize = 90;
const SHUFFLE_ARCANA_CARDS: usize = 86;
const SHUFFLE_PERSONAS: usize = 87;
const PERSONAS_FUSED: usize = 352;
const CHESTS_OPENED: usize = 234;
const HIGHEST_FLOOR: usize = 241;
const MESSAGES_ANSWERED: usize = 95;
const CRANE_GAME_ATTEMPTS: usize = 184;
const FORTUNES_TOLD: usize = 188;
const SHIFTS: [usize; 3] = [140, 141, 142];
const PLACES: [(usize, Place); 9] = [
    (169, Place::SchoolStore),
    (170, Place::FlowerShop),
    (171, Place::Octopia),
    (173, Place::AntiqueShop),
    (174, Place::Drugstore),
    (176, Place::WilduckBurger),
    (177, Place::Hagakure),
    (179, Place::Arcade),
    (182, Place::Computer),
];

pub fn read(block: &[u8], story: Story) -> Records {
    let counters = Counters(block);
    let main_only = |id| (story == Story::Main).then(|| counters.get(id));
    Records {
        enemies_defeated: counters.get(ENEMIES_DEFEATED),
        all_out_attacks: main_only(ALL_OUT_ATTACKS),
        advantage_battles: counters.get(ADVANTAGE_BATTLES),
        shuffle_arcana_cards: main_only(SHUFFLE_ARCANA_CARDS),
        shuffle_personas: main_only(SHUFFLE_PERSONAS),
        personas_fused: counters.get(PERSONAS_FUSED),
        chests_opened: counters.get(CHESTS_OPENED),
        highest_floor: counters.get(HIGHEST_FLOOR),
        messages_answered: main_only(MESSAGES_ANSWERED),
        crane_game_attempts: counters.get(CRANE_GAME_ATTEMPTS),
        fortunes_told: counters.get(FORTUNES_TOLD),
        part_time_shifts: SHIFTS.iter().map(|&job| counters.get(job)).sum(),
        places_used: PLACES
            .iter()
            .map(|&(id, place)| PlaceUse {
                place,
                times: counters.get(id),
            })
            .filter(|place| place.times > 0)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::shared::test_bytes::put_u32;

    const COUNTER_BYTES: usize = 4;

    #[test]
    fn reads_tallies_shifts_and_places() {
        let mut block = Vec::new();
        put_u32(&mut block, COUNTER_BYTES * ENEMIES_DEFEATED, 1_499);
        put_u32(&mut block, COUNTER_BYTES * SHIFTS[0], 12);
        put_u32(&mut block, COUNTER_BYTES * SHIFTS[2], 2);
        put_u32(&mut block, COUNTER_BYTES * PLACES[7].0, 88);
        let records = read(&block, Story::Main);
        assert_eq!(records.enemies_defeated, 1_499);
        assert_eq!(records.part_time_shifts, 14);
        assert_eq!(records.places_used.len(), 1);
        assert_eq!(records.places_used[0].place, Place::Arcade);
        assert_eq!(records.places_used[0].times, 88);
        assert_eq!(records.all_out_attacks, Some(0));
        let episode = read(&block, Story::EpisodeAigis);
        assert_eq!(episode.enemies_defeated, 1_499);
        assert_eq!(episode.all_out_attacks, None);
    }
}
