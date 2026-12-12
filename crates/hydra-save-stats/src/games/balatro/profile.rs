//! `<n>/profile.jkr`, `<n>/meta.jkr` and `<n>/unlock_notify.jkr`.
//!
//! Bounds are the vanilla 1.0.1 game's: 8 stakes, 15 decks, 150 jokers, 52
//! consumables, 32 vouchers, 12 hands, 20 challenges, a 340-item collection,
//! highest ante 39 (the blind size overflows to NaN there). Mods that add
//! content break them on purpose: such profiles do not count for records.

use serde::Serialize;

use super::tables;
use super::{ChallengeRef, ItemRef, Source, count, finite, int, refs, text, true_keys};
use crate::formats::lua_table::{Table, Value};

/// Lists keyed by item id: a vanilla game has at most 150 of anything; mods
/// add more, so the read cap is generous and the schema bounds are not.
const MAX_ITEMS: usize = 2048;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(flatten)]
    pub source: Source,
    /// The profile name the player typed (`name`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub name: Option<String>,
    /// `all_unlocked`: the player used "Unlock All" on this profile: every
    /// item unlocked and discovered without play, achievements off.
    pub all_unlocked: bool,
    /// `stake`: one above the highest stake won with any deck (1 = none
    /// won, 9 = Gold won). Stakes unlock per deck; see `decks`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 9)))]
    pub stake_unlocked: Option<i64>,
    /// `challenges_unlocked`: challenges open to play; absent until five
    /// decks have a win, then 5 plus the completed ones, at most 20.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 5, max = 20)))]
    pub challenges_unlocked: Option<u64>,
    /// `newgame_plus`: written by some game builds; meaning unconfirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_game_plus: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_selected: Option<LastSelected>,
    pub career: Career,
    pub high_scores: HighScores,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    /// Derived from `decks`: wins summed over every deck, per stake
    /// (back-filled wins included).
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub wins_by_stake: Vec<StakeCount>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub losses_by_stake: Vec<StakeCount>,
    /// Derived: the highest stake won with any deck.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub highest_stake_won: Option<i64>,
    /// Derived: decks per sticker, the highest stake each deck was won on.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub deck_stickers: Vec<StakeCount>,
    /// Derived: jokers per sticker, the highest stake won holding each.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub joker_stickers: Vec<StakeCount>,
    /// Derived: the hand with the most plays in `hands`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub most_played_hand: Option<String>,
    /// `deck_usage`: wins and losses per stake with each deck. Seeded and
    /// challenge runs are not recorded.
    #[cfg_attr(feature = "schemas", schemars(length(max = 15)))]
    pub decks: Vec<DeckRecord>,
    /// `joker_usage`: blinds won holding each joker, and the stakes of the
    /// runs it was held in at the end.
    #[cfg_attr(feature = "schemas", schemars(length(max = 150)))]
    pub jokers: Vec<JokerRecord>,
    /// `consumeable_usage`: tarot, planet and spectral cards used.
    #[cfg_attr(feature = "schemas", schemars(length(max = 52)))]
    pub consumables: Vec<ConsumableCount>,
    /// `voucher_usage`: vouchers redeemed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub vouchers: Vec<UsageCount>,
    /// `hand_usage`: poker hands played.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub hands: Vec<HandCount>,
    pub challenges: Challenges,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LastSelected {
    /// `MEMORY.deck`: the deck's English name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub deck_name: Option<String>,
    /// `MEMORY.stake`, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub stake: Option<i64>,
    /// `last_choices.deck_choice` (Steamodded): the deck key.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub deck: Option<String>,
    /// `last_choices.stake_choice` (Steamodded): the stake key.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 128)))]
    pub stake_key: Option<String>,
}

/// `career_stats`: lifetime counters of the profile. None is counted in
/// seeded or challenge runs. The game sets no cap on any of them.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Career {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wins: Option<u64>,
    /// Runs lost before beating the win ante.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub losses: Option<u64>,
    /// `c_rounds`: blinds selected (the blind a run is lost on counts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hands_played: Option<u64>,
    /// Every card of every played hand, scoring or not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_played: Option<u64>,
    /// Played cards that counted as face cards (Pareidolia included).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_cards_played: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_discarded: Option<u64>,
    /// Sum of every money gain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dollars_earned: Option<u64>,
    /// Money spent on cards, packs, vouchers and paid rerolls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop_dollars_spent: Option<u64>,
    /// Paid rerolls only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop_rerolls: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tarots_bought: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planets_bought: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playing_cards_bought: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vouchers_bought: Option<u64>,
    /// `c_tarot_reading_used`: Arcana packs used to their last pick (one
    /// per pack, not per tarot).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arcana_packs_used: Option<u64>,
    /// `c_planetarium_used`: the same for Celestial packs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub celestial_packs_used: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jokers_sold: Option<u64>,
    /// Every card sold, jokers included.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_sold: Option<u64>,
    /// `c_round_interest_cap_streak`: the current run of rounds that paid
    /// the most interest (not a best).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round_interest_cap_streak: Option<u64>,
    /// `c_single_hand_round_streak`: the current run of blinds beaten with
    /// one hand (not a best).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub single_hand_round_streak: Option<u64>,
}

/// `high_scores`: the profile screen's records. Seeded runs never update
/// them; the streaks also skip challenge runs.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HighScores {
    /// `hand`: the best single-hand score, floor(chips x mult). Absent when
    /// it overflowed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub best_hand: Option<f64>,
    /// The best hand was stored as `inf`/`nan` (the game shows "naneinf"
    /// and loses the value on the next load).
    pub best_hand_overflowed: bool,
    /// `furthest_ante`. Ante 39 can be reached but never beaten.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 39)))]
    pub highest_ante: Option<i64>,
    /// `furthest_round`: 3 blinds per ante up to ante 39, plus two antes
    /// replayed with Hieroglyph and Petroglyph.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 121)))]
    pub highest_round: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub most_money: Option<i64>,
    /// `boss_streak`: most boss blinds beaten in a row, skipping every Small
    /// and Big Blind; at most one per ante.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 40)))]
    pub boss_streak: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub best_win_streak: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub current_win_streak: Option<i64>,
    /// `collection.amt` of `collection.tot` (340; 1 until first counted).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 340)))]
    pub collection_discovered: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 340)))]
    pub collection_total: Option<i64>,
}

/// `progress`: the four bars of the profile screen, each `tally` of `of`.
/// The game refreshes it when the profile screen is built, so it can lag.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Collection items discovered.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 340)))]
    pub discovered: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 340)))]
    pub discovered_of: Option<i64>,
    /// Sum over decks of the highest stake won (15 decks x 8 stakes).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 120)))]
    pub deck_stakes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 120)))]
    pub deck_stakes_of: Option<i64>,
    /// Sum over jokers of the highest stake won with them (150 x 8).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1200)))]
    pub joker_stickers: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1200)))]
    pub joker_stickers_of: Option<i64>,
    /// Challenges completed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub challenges: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20)))]
    pub challenges_of: Option<i64>,
    /// `overall_tally / overall_of` as 0-100: the mean of the four bars.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub overall_percent: Option<f64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StakeCount {
    /// Stake index, 1 (White) to 8 (Gold).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub stake: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["white", "red", "green", "black", "blue", "purple", "orange", "gold"])))]
    pub stake_id: Option<&'static str>,
    /// `White Stake` ... `Gold Stake`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DeckRecord {
    /// Deck key, `b_red` ... `b_erratic`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^b_[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// English display name; absent for an item a mod adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// A win at a stake also writes 1 for every lower stake that had no
    /// entry, so these can exceed the real wins.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub wins: Vec<StakeCount>,
    /// Losses before the win ante, per stake.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub losses: Vec<StakeCount>,
    pub total_wins: u64,
    pub total_losses: u64,
    /// The deck's sticker: the highest stake won with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub highest_stake_won: Option<i64>,
    /// `wins_by_key` / `losses_by_key`: Steamodded's per-stake-key tallies.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub wins_by_key: Vec<KeyCount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub losses_by_key: Vec<KeyCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct JokerRecord {
    /// Joker key, `j_joker` ... `j_perkeo`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^j_[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// English display name; absent for an item a mod adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// 1 common, 2 uncommon, 3 rare, 4 legendary; absent for a mod's joker.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4)))]
    pub rarity: Option<u8>,
    /// `count`: blinds won while holding the joker (seeded runs too).
    pub rounds_won: u64,
    /// Runs won holding the joker, per stake.
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub wins: Vec<StakeCount>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 8)))]
    pub losses: Vec<StakeCount>,
    /// The joker's sticker: the highest stake won holding it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub highest_stake_won: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub wins_by_key: Vec<KeyCount>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub losses_by_key: Vec<KeyCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct KeyCount {
    /// Steamodded stake key, like `stake_white`.
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 128)))]
    pub key: String,
    /// English display name; absent for an item a mod adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1)))]
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UsageCount {
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[a-z]{1,4}_[a-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// English display name; absent for an item a mod adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ConsumableCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^c_[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// English display name; absent for an item a mod adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// `tarot`, `planet` or `spectral`; absent for a mod's card.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tarot", "planet", "spectral"])))]
    pub set: Option<&'static str>,
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HandCount {
    /// `flush_five` ... `high_card`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// `Flush Five` ... `High Card`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    pub count: u64,
}

/// `challenge_progress`.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Challenges {
    /// Challenges won, `c_omelette_1` ...
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub completed: Vec<ChallengeRef>,
    /// Never written by 1.0.1.
    #[cfg_attr(feature = "schemas", schemars(length(max = 20)))]
    pub unlocked: Vec<ChallengeRef>,
}

/// `meta.jkr`: the collection state of the profile. Keys only ever get
/// added.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    #[serde(flatten)]
    pub source: Source,
    /// Items unlocked (keys of `unlocked`): collection items, enhancements,
    /// seals and placeholders, 359 in the vanilla game.
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub unlocked: Vec<ItemRef>,
    /// Items discovered (seen in a run).
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub discovered: Vec<ItemRef>,
    pub unlocked_counts: CollectionCounts,
    pub discovered_counts: CollectionCounts,
    /// Items whose "new" badge the player has seen.
    #[cfg_attr(feature = "schemas", schemars(range(max = 400)))]
    pub alerted_count: u64,
}

/// Items per collection page, by key prefix.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CollectionCounts {
    /// `j_*`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 150)))]
    pub jokers: i64,
    /// `c_*` but `c_base`: tarots, planets and spectrals.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 52)))]
    pub consumables: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub vouchers: i64,
    /// `b_*` but `b_challenge`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 15)))]
    pub decks: i64,
    /// `bl_*`, Small and Big Blind included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 30)))]
    pub blinds: i64,
    /// `p_*`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 32)))]
    pub boosters: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 24)))]
    pub tags: i64,
    /// `e_*`, base included.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub editions: i64,
    /// `m_*`: not part of the game's collection tally.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
    pub enhancements: i64,
    /// Every other key: seals, `c_base`, `b_challenge`, `soul`,
    /// `undiscovered_*` and mod keys.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 400)))]
    pub other: i64,
    /// The game's collection tally: every page above but enhancements.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 340)))]
    pub total: i64,
}

fn collection_counts(keys: &[String]) -> CollectionCounts {
    let mut counts = CollectionCounts::default();
    for key in keys {
        let field = match key.split_once('_').map(|(prefix, _)| prefix) {
            _ if key == "c_base" || key == "b_challenge" => &mut counts.other,
            Some("j") => &mut counts.jokers,
            Some("c") => &mut counts.consumables,
            Some("v") => &mut counts.vouchers,
            Some("b") => &mut counts.decks,
            Some("bl") => &mut counts.blinds,
            Some("p") => &mut counts.boosters,
            Some("tag") => &mut counts.tags,
            Some("e") => &mut counts.editions,
            Some("m") => &mut counts.enhancements,
            _ => &mut counts.other,
        };
        *field += 1;
    }
    counts.total = counts.jokers
        + counts.consumables
        + counts.vouchers
        + counts.decks
        + counts.blinds
        + counts.boosters
        + counts.tags
        + counts.editions;
    counts
}

/// `unlock_notify.jkr`: unlocks earned but not announced yet.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UnlockNotices {
    #[serde(flatten)]
    pub source: Source,
    /// Items, in file order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 400)))]
    pub keys: Vec<ItemRef>,
}

pub fn read(source: Source, table: &Table) -> Profile {
    let career = table
        .table("career_stats")
        .map(read_career)
        .unwrap_or_default();
    let high_scores = table
        .table("high_scores")
        .map(read_high_scores)
        .unwrap_or_default();
    let decks = read_decks(table.table("deck_usage"));
    let mut wins_by_stake: Vec<StakeCount> = Vec::new();
    let mut losses_by_stake: Vec<StakeCount> = Vec::new();
    for deck in &decks {
        add_stakes(&mut wins_by_stake, &deck.wins);
        add_stakes(&mut losses_by_stake, &deck.losses);
    }
    let highest_stake_won = decks.iter().filter_map(|deck| deck.highest_stake_won).max();
    let memory = table.table("MEMORY");
    let choices = table.table("last_choices");
    let last_selected = (memory.is_some() || choices.is_some()).then(|| LastSelected {
        deck_name: memory.and_then(|memory| text(memory, "deck")),
        stake: memory.and_then(|memory| int(memory, "stake")),
        deck: choices.and_then(|choices| text(choices, "deck_choice")),
        stake_key: choices.and_then(|choices| text(choices, "stake_choice")),
    });
    let jokers = read_jokers(table.table("joker_usage"));
    let hands = read_hands(table.table("hand_usage"));
    let most_played_hand = hands
        .iter()
        .filter(|hand| hand.count > 0)
        .max_by_key(|hand| hand.count)
        .map(|hand| hand.id.clone());
    let challenge_progress = table.table("challenge_progress");
    Profile {
        source,
        name: text(table, "name"),
        all_unlocked: table.get("all_unlocked").is_some_and(Value::truthy),
        stake_unlocked: int(table, "stake"),
        challenges_unlocked: count(table, "challenges_unlocked"),
        new_game_plus: int(table, "newgame_plus"),
        last_selected,
        career,
        high_scores,
        progress: table.table("progress").map(read_progress),
        wins_by_stake,
        losses_by_stake,
        highest_stake_won,
        deck_stickers: stickers(decks.iter().filter_map(|deck| deck.highest_stake_won)),
        joker_stickers: stickers(jokers.iter().filter_map(|joker| joker.highest_stake_won)),
        most_played_hand,
        decks,
        jokers,
        consumables: read_usage(table.table("consumeable_usage"))
            .into_iter()
            .map(|usage| ConsumableCount {
                set: tables::consumable_set(&usage.id),
                name: usage.name,
                id: usage.id,
                count: usage.count,
            })
            .collect(),
        vouchers: read_usage(table.table("voucher_usage")),
        hands,
        challenges: Challenges {
            completed: refs(
                true_keys(
                    challenge_progress.and_then(|c| c.table("completed")),
                    MAX_ITEMS,
                ),
                ChallengeRef::new,
            ),
            unlocked: refs(
                true_keys(
                    challenge_progress.and_then(|c| c.table("unlocked")),
                    MAX_ITEMS,
                ),
                ChallengeRef::new,
            ),
        },
    }
}

fn read_career(table: &Table) -> Career {
    Career {
        wins: count(table, "c_wins"),
        losses: count(table, "c_losses"),
        rounds: count(table, "c_rounds"),
        hands_played: count(table, "c_hands_played"),
        cards_played: count(table, "c_cards_played"),
        face_cards_played: count(table, "c_face_cards_played"),
        cards_discarded: count(table, "c_cards_discarded"),
        dollars_earned: count(table, "c_dollars_earned"),
        shop_dollars_spent: count(table, "c_shop_dollars_spent"),
        shop_rerolls: count(table, "c_shop_rerolls"),
        tarots_bought: count(table, "c_tarots_bought"),
        planets_bought: count(table, "c_planets_bought"),
        playing_cards_bought: count(table, "c_playing_cards_bought"),
        vouchers_bought: count(table, "c_vouchers_bought"),
        arcana_packs_used: count(table, "c_tarot_reading_used"),
        celestial_packs_used: count(table, "c_planetarium_used"),
        jokers_sold: count(table, "c_jokers_sold"),
        cards_sold: count(table, "c_cards_sold"),
        round_interest_cap_streak: count(table, "c_round_interest_cap_streak"),
        single_hand_round_streak: count(table, "c_single_hand_round_streak"),
    }
}

fn amount(table: &Table, key: &str) -> Option<i64> {
    int(table.table(key)?, "amt")
}

fn read_high_scores(table: &Table) -> HighScores {
    let hand = table.table("hand").and_then(|hand| hand.f64("amt"));
    HighScores {
        best_hand: hand.filter(|score| score.is_finite()),
        best_hand_overflowed: hand.is_some_and(|score| !score.is_finite()),
        highest_ante: amount(table, "furthest_ante"),
        highest_round: amount(table, "furthest_round"),
        most_money: amount(table, "most_money"),
        boss_streak: amount(table, "boss_streak"),
        best_win_streak: amount(table, "win_streak"),
        current_win_streak: amount(table, "current_streak"),
        collection_discovered: amount(table, "collection"),
        collection_total: table.table("collection").and_then(|c| int(c, "tot")),
    }
}

fn read_progress(table: &Table) -> Progress {
    let part = |key: &str, field: &str| int(table.table(key)?, field);
    let overall_percent = match (finite(table, "overall_tally"), finite(table, "overall_of")) {
        (Some(tally), Some(of)) if of > 0.0 => Some(round2(tally / of * 100.0)),
        _ => None,
    };
    Progress {
        discovered: part("discovered", "tally"),
        discovered_of: part("discovered", "of"),
        deck_stakes: part("deck_stakes", "tally"),
        deck_stakes_of: part("deck_stakes", "of"),
        joker_stickers: part("joker_stickers", "tally"),
        joker_stickers_of: part("joker_stickers", "of"),
        challenges: part("challenges", "tally"),
        challenges_of: part("challenges", "of"),
        overall_percent,
    }
}

fn round2(number: f64) -> f64 {
    (number * 100.0).round() / 100.0
}

/// `{[stake]=count,...}` to a list sorted by stake; zero counts dropped.
fn stake_counts(table: Option<&Table>) -> Vec<StakeCount> {
    let Some(table) = table else {
        return Vec::new();
    };
    table
        .indexed()
        .into_iter()
        .take(64)
        .filter_map(|(stake, value)| {
            let count = u64::try_from(value.as_i64()?).ok()?;
            (count > 0).then(|| StakeCount {
                stake,
                stake_id: tables::stake_id(stake),
                name: tables::stake_name(stake),
                count,
            })
        })
        .collect()
}

fn add_stakes(total: &mut Vec<StakeCount>, part: &[StakeCount]) {
    for item in part {
        match total.iter_mut().find(|other| other.stake == item.stake) {
            Some(other) => other.count = other.count.saturating_add(item.count),
            None => total.push(StakeCount {
                stake: item.stake,
                stake_id: item.stake_id,
                name: item.name,
                count: item.count,
            }),
        }
    }
    total.sort_by_key(|item| item.stake);
}

fn sorted_entries(table: Option<&Table>) -> Vec<(&str, &Table)> {
    let mut entries: Vec<(&str, &Table)> = table
        .into_iter()
        .flat_map(Table::named)
        .filter_map(|(key, value)| Some((key, value.as_table()?)))
        .take(MAX_ITEMS)
        .collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    entries
}

fn id(key: &str) -> String {
    key.chars().take(128).collect()
}

fn read_decks(table: Option<&Table>) -> Vec<DeckRecord> {
    sorted_entries(table)
        .into_iter()
        .map(|(key, deck)| {
            let wins = stake_counts(deck.table("wins"));
            let losses = stake_counts(deck.table("losses"));
            DeckRecord {
                id: id(key),
                name: tables::name(key),
                total_wins: wins.iter().map(|item| item.count).sum(),
                total_losses: losses.iter().map(|item| item.count).sum(),
                highest_stake_won: wins.iter().map(|item| item.stake).max(),
                wins,
                losses,
                wins_by_key: key_counts(deck.table("wins_by_key")),
                losses_by_key: key_counts(deck.table("losses_by_key")),
            }
        })
        .collect()
}

/// How many items have each stake as their highest win.
fn stickers(highest: impl Iterator<Item = i64>) -> Vec<StakeCount> {
    let mut total: Vec<StakeCount> = Vec::new();
    for stake in highest {
        add_stakes(
            &mut total,
            &[StakeCount {
                stake,
                stake_id: tables::stake_id(stake),
                name: tables::stake_name(stake),
                count: 1,
            }],
        );
    }
    total
}

fn key_counts(table: Option<&Table>) -> Vec<KeyCount> {
    let mut items: Vec<KeyCount> = table
        .into_iter()
        .flat_map(Table::named)
        .take(64)
        .filter_map(|(key, value)| {
            let count = u64::try_from(value.as_i64()?).ok()?;
            (count > 0).then(|| KeyCount {
                key: id(key),
                name: tables::name(key.strip_prefix("stake_").unwrap_or(key)),
                count,
            })
        })
        .collect();
    items.sort_by(|a, b| a.key.cmp(&b.key));
    items
}

fn read_jokers(table: Option<&Table>) -> Vec<JokerRecord> {
    sorted_entries(table)
        .into_iter()
        .map(|(key, joker)| {
            let wins = stake_counts(joker.table("wins"));
            let losses = stake_counts(joker.table("losses"));
            JokerRecord {
                id: id(key),
                name: tables::name(key),
                rarity: tables::joker_rarity(key),
                rounds_won: count(joker, "count").unwrap_or(0),
                highest_stake_won: wins.iter().map(|item| item.stake).max(),
                wins,
                losses,
                wins_by_key: key_counts(joker.table("wins_by_key")),
                losses_by_key: key_counts(joker.table("losses_by_key")),
            }
        })
        .collect()
}

fn read_usage(table: Option<&Table>) -> Vec<UsageCount> {
    sorted_entries(table)
        .into_iter()
        .map(|(key, usage)| UsageCount {
            id: id(key),
            name: tables::name(key),
            count: count(usage, "count").unwrap_or(0),
        })
        .collect()
}

fn read_hands(table: Option<&Table>) -> Vec<HandCount> {
    let mut hands: Vec<HandCount> = sorted_entries(table)
        .into_iter()
        .map(|(key, usage)| {
            let id = tables::hand_id(key);
            HandCount {
                name: tables::hand_name(&id),
                id,
                count: count(usage, "count").unwrap_or(0),
            }
        })
        .collect();
    hands.sort_by(|a, b| a.id.cmp(&b.id));
    hands
}

pub fn read_collection(source: Source, table: &Table) -> Collection {
    let mut unlocked = true_keys(table.table("unlocked"), MAX_ITEMS * 4);
    let mut discovered = true_keys(table.table("discovered"), MAX_ITEMS * 4);
    unlocked.sort();
    discovered.sort();
    Collection {
        source,
        unlocked_counts: collection_counts(&unlocked),
        discovered_counts: collection_counts(&discovered),
        unlocked: refs(unlocked, ItemRef::new),
        discovered: refs(discovered, ItemRef::new),
        alerted_count: true_keys(table.table("alerted"), MAX_ITEMS * 4).len() as u64,
    }
}

pub fn read_unlock_notices(source: Source, text: &[u8]) -> Option<UnlockNotices> {
    let text = String::from_utf8_lossy(text);
    let keys: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(MAX_ITEMS)
        .map(id)
        .collect();
    Some(UnlockNotices {
        source,
        keys: refs(keys, ItemRef::new),
    })
}
