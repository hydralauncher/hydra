//! Invariants the game keeps between the fields of one profile slot. Each
//! held on every real profile of the corpus; a hand-edited value usually
//! breaks one. `None` when an input is missing.

use serde::Serialize;

use super::profile::{Collection, Profile};
use super::run::Run;
use super::tables;

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    /// `progress.deck_stakes.tally` equals the sum of every deck's highest
    /// stake won.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_stake_tally: Option<bool>,
    /// `progress.joker_stickers.tally` equals the sum of every joker's
    /// highest stake won.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joker_sticker_tally: Option<bool>,
    /// `stake` is one above the highest stake won with any deck.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stake_unlocked: Option<bool>,
    /// `high_scores.collection.amt` equals `progress.discovered.tally`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection_tally: Option<bool>,
    /// `progress.discovered.tally` equals the items `meta.jkr` marks
    /// discovered (every collection page but enhancements).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta_discovered: Option<bool>,
    /// `progress.challenges.tally` equals the completed challenges.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenge_tally: Option<bool>,
    /// `challenges_unlocked` is 5 plus the completed challenges, at most 20
    /// (20 after Unlock All).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenges_unlocked: Option<bool>,
    /// Career wins are at most the deck wins summed, and at most 7 per deck
    /// fewer (a win back-fills lower stakes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wins_within_deck_wins: Option<bool>,
    /// Career hands played are at most the hand usage summed (usage also
    /// counts seeded and challenge runs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hands_within_usage: Option<bool>,
    /// Career vouchers bought are at most the voucher usage summed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vouchers_within_usage: Option<bool>,
    /// The run's stake is at most one above the highest stake won with its
    /// deck (all stakes after Unlock All; challenge runs aside).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_stake_unlocked: Option<bool>,
    /// Item keys in the profile, collection and run that the vanilla game
    /// does not have: mods add them.
    pub unknown_keys: u64,
    /// Fields only Steamodded writes (`wins_by_key`, `last_choices`).
    pub steamodded_fields: bool,
}

pub fn check(
    profile: Option<&Profile>,
    collection: Option<&Collection>,
    run: Option<&Run>,
) -> Checks {
    let unknown = |keys: &mut dyn Iterator<Item = &str>| {
        keys.filter(|key| !tables::is_vanilla_key(key)).count() as u64
    };
    let mut unknown_keys = 0;
    if let Some(collection) = collection {
        unknown_keys += unknown(
            &mut collection
                .unlocked
                .iter()
                .chain(&collection.discovered)
                .map(|item| item.id.as_str()),
        );
    }
    if let Some(run) = run {
        unknown_keys += unknown(
            &mut run
                .jokers
                .iter()
                .chain(&run.consumables)
                .map(|card| card.id.as_str())
                .chain(run.vouchers.iter().map(|voucher| voucher.id.as_str()))
                .chain(run.deck.as_deref()),
        );
    }
    let Some(profile) = profile else {
        return Checks {
            unknown_keys,
            ..Checks::default()
        };
    };
    unknown_keys += unknown(
        &mut profile
            .jokers
            .iter()
            .map(|joker| joker.id.as_str())
            .chain(profile.decks.iter().map(|deck| deck.id.as_str()))
            .chain(profile.consumables.iter().map(|card| card.id.as_str()))
            .chain(profile.vouchers.iter().map(|voucher| voucher.id.as_str())),
    );
    unknown_keys += profile
        .challenges
        .completed
        .iter()
        .filter(|challenge| !tables::is_challenge(&challenge.id))
        .count() as u64;

    let progress = profile.progress.as_ref();
    let deck_sum: i64 = profile
        .decks
        .iter()
        .filter_map(|deck| deck.highest_stake_won)
        .sum();
    let joker_sum: i64 = profile
        .jokers
        .iter()
        .filter_map(|joker| joker.highest_stake_won)
        .sum();
    let deck_wins: u64 = profile.decks.iter().map(|deck| deck.total_wins).sum();
    let hand_usage: u64 = profile.hands.iter().map(|hand| hand.count).sum();
    let voucher_usage: u64 = profile.vouchers.iter().map(|voucher| voucher.count).sum();
    let completed = profile.challenges.completed.len() as u64;
    let discovered = progress.and_then(|progress| progress.discovered);
    let steamodded_fields = profile
        .decks
        .iter()
        .any(|deck| !deck.wins_by_key.is_empty() || !deck.losses_by_key.is_empty())
        || profile
            .jokers
            .iter()
            .any(|joker| !joker.wins_by_key.is_empty() || !joker.losses_by_key.is_empty())
        || profile
            .last_selected
            .as_ref()
            .is_some_and(|last| last.deck.is_some() || last.stake_key.is_some());

    Checks {
        deck_stake_tally: progress
            .and_then(|progress| progress.deck_stakes)
            .map(|tally| tally == deck_sum),
        joker_sticker_tally: progress
            .and_then(|progress| progress.joker_stickers)
            .map(|tally| tally == joker_sum),
        stake_unlocked: profile
            .stake_unlocked
            .map(|stake| stake == profile.highest_stake_won.unwrap_or(0) + 1),
        collection_tally: profile
            .high_scores
            .collection_discovered
            .zip(discovered)
            .map(|(amount, tally)| amount == tally),
        meta_discovered: collection
            .zip(discovered)
            .map(|(collection, tally)| collection.discovered_counts.total == tally),
        challenge_tally: progress
            .and_then(|progress| progress.challenges)
            .map(|tally| u64::try_from(tally).ok() == Some(completed)),
        challenges_unlocked: profile.challenges_unlocked.map(|unlocked| {
            let expected = if profile.all_unlocked {
                20
            } else {
                (completed + 5).min(20)
            };
            unlocked == expected
        }),
        wins_within_deck_wins: profile
            .career
            .wins
            .map(|wins| wins <= deck_wins && deck_wins <= wins + 7 * profile.decks.len() as u64),
        hands_within_usage: profile.career.hands_played.map(|hands| hands <= hand_usage),
        vouchers_within_usage: profile
            .career
            .vouchers_bought
            .map(|bought| bought <= voucher_usage),
        run_stake_unlocked: run
            .filter(|run| run.challenge.is_none())
            .and_then(|run| Some((run.stake?, run.deck.as_deref()?)))
            .map(|(stake, deck)| {
                let won = profile
                    .decks
                    .iter()
                    .find(|record| record.id == deck)
                    .and_then(|record| record.highest_stake_won)
                    .unwrap_or(0);
                profile.all_unlocked || stake <= (won + 1).min(8)
            }),
        unknown_keys,
        steamodded_fields,
    }
}
