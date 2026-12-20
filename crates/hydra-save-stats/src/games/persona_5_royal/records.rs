use super::document::{BatonPass, Records};
use super::save::MEMBERS;
use crate::games::atlus::counters::Counters;

const ENEMIES_DEFEATED: usize = 177;
const ENEMIES_AMBUSHED: usize = 176;
const WEAKNESSES_EXPLOITED: usize = 186;
const SURROUNDED_BATTLES_WON: usize = 183;
const SAVAGE_SHADOWS_MET: usize = 189;
const SMALL_TREASURES_STOLEN: usize = 178;
const CHESTS_OPENED: usize = 179;
const UNLOCKED_CHESTS_OPENED: usize = 182;
const TECHNICAL_RANK: usize = 212;
const ROOM_WORKOUTS: usize = 65;
const GYM_WORKOUTS: usize = 75;
const COFFEES_BREWED: usize = 72;
const COFFEE_FACTS_LEARNED: usize = 69;
const CURRIES_COOKED: usize = 73;
const CURRY_SECRETS_LEARNED: usize = 68;
const CROSSWORDS_SOLVED: usize = 76;
const BATTING_HITS: usize = 46;
const HOME_RUNS: usize = 47;
const FISH_CAUGHT: usize = 91;
const FISHING_POINTS: usize = 90;
const CRANE_GAME_ATTEMPTS: usize = 83;
const TEMPLE_VISITS: usize = 344;
const SHADY_COMMODITIES_SPENDING: usize = 67;
const FIRST_BATON_PASS_RANK: usize = 288;
const NAVIGATOR: usize = 7;

pub fn read(block: &[u8]) -> Records {
    let counters = Counters(block);
    Records {
        enemies_defeated: counters.get(ENEMIES_DEFEATED),
        enemies_ambushed: counters.get(ENEMIES_AMBUSHED),
        weaknesses_exploited: counters.get(WEAKNESSES_EXPLOITED),
        surrounded_battles_won: counters.get(SURROUNDED_BATTLES_WON),
        savage_shadows_met: counters.get(SAVAGE_SHADOWS_MET),
        small_treasures_stolen: counters.get(SMALL_TREASURES_STOLEN),
        chests_opened: counters.get(CHESTS_OPENED),
        unlocked_chests_opened: counters.get(UNLOCKED_CHESTS_OPENED),
        technical_rank: counters.get(TECHNICAL_RANK),
        room_workouts: counters.get(ROOM_WORKOUTS),
        gym_workouts: counters.get(GYM_WORKOUTS),
        coffees_brewed: counters.get(COFFEES_BREWED),
        coffee_facts_learned: counters.get(COFFEE_FACTS_LEARNED),
        curries_cooked: counters.get(CURRIES_COOKED),
        curry_secrets_learned: counters.get(CURRY_SECRETS_LEARNED),
        crosswords_solved: counters.get(CROSSWORDS_SOLVED),
        batting_hits: counters.get(BATTING_HITS),
        home_runs: counters.get(HOME_RUNS),
        fish_caught: counters.get(FISH_CAUGHT),
        fishing_points: counters.get(FISHING_POINTS),
        crane_game_attempts: counters.get(CRANE_GAME_ATTEMPTS),
        temple_visits: counters.get(TEMPLE_VISITS),
        shady_commodities_spending: counters.get(SHADY_COMMODITIES_SPENDING),
        baton_passes: MEMBERS
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != NAVIGATOR)
            .map(|(index, &member)| BatonPass {
                member,
                rank: counters.get(FIRST_BATON_PASS_RANK + index),
            })
            .filter(|baton_pass| baton_pass.rank > 0)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::persona_5_royal::document::PartyMember;
    use crate::games::shared::test_bytes::put_u32;

    const COUNTER_BYTES: usize = 4;

    #[test]
    fn reads_tallies_and_baton_pass_ranks() {
        let mut block = Vec::new();
        put_u32(&mut block, COUNTER_BYTES * ENEMIES_DEFEATED, 765);
        put_u32(&mut block, COUNTER_BYTES * (FIRST_BATON_PASS_RANK + 3), 2);
        let records = read(&block);
        assert_eq!(records.enemies_defeated, 765);
        assert_eq!(records.enemies_ambushed, 0);
        assert_eq!(records.baton_passes.len(), 1);
        assert_eq!(records.baton_passes[0].member, PartyMember::Ann);
        assert_eq!(records.baton_passes[0].rank, 2);
    }
}
