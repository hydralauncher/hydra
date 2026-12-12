//! `<n>/save.jkr`: the run in progress. The game deletes it when the run
//! ends, so it only exists mid-run.

use std::collections::BTreeMap;

use serde::Serialize;

use super::tables;
use super::{
    BlindRef, BoosterRef, ItemRef, Source, TagRef, VoucherRef, count, finite, int, refs, text,
    true_keys,
};
use crate::formats::lua_table::{Table, Value};

/// A real run holds a few dozen cards per area; mods and edits can hold more.
const MAX_CARDS: usize = 1024;
const MAX_KEYS: usize = 512;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Run {
    #[serde(flatten)]
    pub source: Source,
    /// `VERSION`: the game version that wrote the run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub game_version: Option<String>,
    /// `STATE`: the screen the run was saved on.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["selecting_hand", "hand_played", "draw_to_hand", "game_over", "shop", "play_tarot", "blind_select", "round_eval", "tarot_pack", "planet_pack", "menu", "tutorial", "splash", "sandbox", "spectral_pack", "demo_cta", "standard_pack", "buffoon_pack", "new_round"])))]
    pub state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 19)))]
    pub state_id: Option<i64>,
    /// `BACK.key`: the deck, `b_red` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^b_[a-z0-9_]{1,64}$")))]
    pub deck: Option<String>,
    /// `Red Deck` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub deck_name: Option<&'static str>,
    /// `GAME.stake`, 1 (White) to 8 (Gold).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub stake: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["white", "red", "green", "black", "blue", "purple", "orange", "gold"])))]
    pub stake_id: Option<&'static str>,
    /// `White Stake` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub stake_name: Option<&'static str>,
    /// `GAME.pseudorandom.seed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Z0-9]{1,8}$")))]
    pub seed: Option<String>,
    /// `GAME.seeded`: the player typed the seed; such runs unlock nothing.
    pub seeded: bool,
    /// `GAME.challenge`: the challenge id of a challenge run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^c_[a-z0-9_]{1,64}$")))]
    pub challenge: Option<String>,
    /// `The Omelette` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub challenge_name: Option<&'static str>,
    /// `GAME.round_resets.ante`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 39)))]
    pub ante: Option<i64>,
    /// `GAME.round`: blinds reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 121)))]
    pub round: Option<i64>,
    /// `GAME.win_ante`: the ante that wins the run, 8 outside challenges.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub win_ante: Option<i64>,
    /// `GAME.won`: the win ante was beaten; the run goes on as endless.
    pub won: bool,
    /// `GAME.dollars`; Credit Card allows going below zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dollars: Option<i64>,
    /// `GAME.previous_round.dollars`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_round_dollars: Option<i64>,
    /// `GAME.chips`: score so far against the current blind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub chips: Option<f64>,
    /// `GAME.round_resets.hands` / `.discards`: per blind.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub hands_per_round: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub discards_per_round: Option<i64>,
    /// `GAME.current_round`: the blind being played.
    pub current_round: CurrentRound,
    /// `cardAreas.<area>.config.card_limit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joker_slots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumable_slots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_size: Option<i64>,
    /// `GAME.interest_cap`: savings that still earn interest ($25, $50 or
    /// $100 with vouchers).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub interest_cap: Option<i64>,
    /// `GAME.interest_amount`: dollars per $5 saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub interest_amount: Option<i64>,
    /// `GAME.discount_percent` (Clearance Sale, Liquidation).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 50)))]
    pub discount_percent: Option<f64>,
    /// `GAME.inflation`: price increase from the Inflation challenge rule.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub inflation: Option<f64>,
    /// `GAME.probabilities.normal`: 1, doubled by each Oops! All 6s.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub probability_multiplier: Option<f64>,
    /// `GAME.skips`: blinds skipped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skips: Option<u64>,
    /// `GAME.hands_played` this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hands_played: Option<u64>,
    /// `GAME.unused_discards`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unused_discards: Option<u64>,
    /// `GAME.current_boss_streak`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 40)))]
    pub boss_streak: Option<u64>,
    /// `GAME.tag_tally`: tags created this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_tally: Option<u64>,
    /// `GAME.last_hand_played`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub last_hand_played: Option<String>,
    /// `GAME.last_tarot_planet`: what The Fool would copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^c_[a-z0-9_]{1,64}$")))]
    pub last_tarot_planet: Option<String>,
    /// Its display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub last_tarot_planet_name: Option<&'static str>,
    /// `GAME.blind_on_deck`: `Small`, `Big` or `Boss`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Small", "Big", "Boss"])))]
    pub blind_on_deck: Option<String>,
    /// `BLIND`: the blind being fought, when one is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blind: Option<CurrentBlind>,
    /// `GAME.round_resets`: the three blinds of the current ante.
    #[cfg_attr(feature = "schemas", schemars(length(max = 3)))]
    pub ante_blinds: Vec<AnteBlind>,
    /// `GAME.round_resets.boss_rerolled`.
    pub boss_rerolled: bool,
    /// `GAME.round_scores`: the run's end-screen stats so far.
    pub round_scores: RoundScores,
    /// `GAME.hands`: level and times played of each poker hand.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12)))]
    pub poker_hands: Vec<PokerHand>,
    /// `cardAreas.jokers.cards`, left to right.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub jokers: Vec<RunCard>,
    /// `cardAreas.consumeables.cards`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 1024)))]
    pub consumables: Vec<RunCard>,
    /// Every playing card of the run's deck, across the draw pile, hand,
    /// play area and discard pile.
    #[cfg_attr(feature = "schemas", schemars(length(max = 2048)))]
    pub playing_cards: Vec<PlayingCard>,
    pub deck_summary: DeckSummary,
    /// `cardAreas.pack_cards`: the open booster pack's cards, as center
    /// keys or, for playing cards, card keys (`H_K`).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub pack_cards: Vec<ItemRef>,
    /// `cardAreas.shop_*`: what the shop offers when saved in the shop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shop: Option<Shop>,
    /// `GAME.current_round.voucher`: the voucher offered this ante.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ante_voucher: Option<VoucherRef>,
    /// `GAME.used_vouchers`: vouchers redeemed this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub vouchers: Vec<VoucherRef>,
    /// `tags`: tags held, in order.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub tags: Vec<TagRef>,
    /// `GAME.bosses_used`: boss blinds met this run.
    #[cfg_attr(feature = "schemas", schemars(length(max = 28)))]
    pub bosses_used: Vec<BlindRef>,
    /// `GAME.used_jokers`: every joker and card type seen this run (keeps
    /// them out of the shop unless Showman is held).
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub seen_cards: Vec<ItemRef>,
    /// `GAME.pool_flags`, like `gros_michel_extinct`.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 64), inner(length(min = 1, max = 128)))
    )]
    pub pool_flags: Vec<String>,
    /// `GAME.banned_keys`: items a challenge removed.
    #[cfg_attr(feature = "schemas", schemars(length(max = 512)))]
    pub banned: Vec<ItemRef>,
    /// `GAME.consumeable_usage` and `_total`: consumables used this run.
    pub consumable_usage: ConsumableUsage,
    /// `GAME.cards_played`: playing cards scored this run, per rank.
    #[cfg_attr(feature = "schemas", schemars(length(max = 13)))]
    pub cards_played_by_rank: Vec<RankCount>,
    /// `GAME.starting_params`: the deck's and stake's starting rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starting: Option<StartingParams>,
    /// `GAME.modifiers`: stake and challenge rules. Flags are the keys set
    /// to true (`enable_eternals_in_shop`, `no_blind_reward.Small` ...).
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 512), inner(length(min = 1, max = 200)))
    )]
    pub modifier_flags: Vec<String>,
    /// Numeric rules (`scaling` ...).
    pub modifier_values: BTreeMap<String, f64>,
    /// `GAME.*_rate`: shop weights.
    pub rates: Rates,
    /// `ACTION.type`: an action the game resumes on load.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub pending_action: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CurrentRound {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub hands_left: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub discards_left: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub hands_played: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub discards_used: Option<i64>,
    /// `reroll_cost`: the shop's next reroll price.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub reroll_cost: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub free_rerolls: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub jokers_purchased: Option<i64>,
    /// `most_played_poker_hand`, as a hand id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub most_played_hand: Option<String>,
    /// The cards some jokers target this round: The Idol, Mail-In Rebate,
    /// Ancient Joker and Castle.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "Jack", "Queen", "King", "Ace"])))]
    pub idol_rank: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Hearts", "Spades", "Diamonds", "Clubs"])))]
    pub idol_suit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["2", "3", "4", "5", "6", "7", "8", "9", "10", "Jack", "Queen", "King", "Ace"])))]
    pub mail_rank: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Hearts", "Spades", "Diamonds", "Clubs"])))]
    pub ancient_suit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Hearts", "Spades", "Diamonds", "Clubs"])))]
    pub castle_suit: Option<String>,
    /// `used_packs`: booster packs opened this shop visit.
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub used_packs: Vec<BoosterRef>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CurrentBlind {
    /// `config_blind`: `bl_small`, `bl_big` or a boss, `bl_*`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^bl_[a-z0-9_]{1,64}$"))
    )]
    pub id: Option<String>,
    /// `Small Blind`, `The Hook` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// `chips`: the score to reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub target_chips: Option<f64>,
    /// `mult`: the blind's size relative to the ante base.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub mult: Option<f64>,
    /// `dollars`: the reward.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub reward: Option<i64>,
    pub boss: bool,
    /// Disabled by Chicot or Luchador.
    pub disabled: bool,
    pub triggered: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AnteBlind {
    /// `small`, `big` or `boss`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["small", "big", "boss"])))]
    pub slot: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^bl_[a-z0-9_]{1,64}$"))
    )]
    pub id: Option<String>,
    /// `Small Blind`, `The Hook` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// `select`, `current`, `upcoming`, `defeated` or `skipped`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z_]{1,32}$")))]
    pub state: Option<String>,
    /// The tag skipping this blind gives.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^tag_[a-z0-9_]{1,64}$"))
    )]
    pub skip_tag: Option<String>,
    /// `Uncommon Tag` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub skip_tag_name: Option<&'static str>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RoundScores {
    /// Best single hand this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub best_hand: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_played: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_discarded: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cards_purchased: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times_rerolled: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_discoveries: Option<u64>,
    /// `furthest_ante` / `furthest_round` of this run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 39)))]
    pub ante: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = 121)))]
    pub round: Option<u64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PokerHand {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// `Flush Five` ... `High Card`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub chips: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub mult: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played_this_round: Option<u64>,
    /// Secret hands are hidden until first played.
    pub visible: bool,
}

/// A joker, consumable or shop card.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RunCard {
    /// `save_fields.center`: `j_*`, `c_*`, `v_*` or `p_*`.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[a-z]{1,4}_[a-z0-9_]{1,64}$"))
    )]
    pub id: String,
    /// English display name; absent for a mod's card.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    /// `edition.type`: `foil`, `holo`, `polychrome` or `negative`, or a
    /// mod's edition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    pub eternal: bool,
    pub perishable: bool,
    /// Rounds left before a perishable joker is debuffed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub perish_tally: Option<i64>,
    pub rental: bool,
    pub debuffed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub cost: Option<i64>,
    /// `sell_cost`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub sell_value: Option<i64>,
    /// The numbers of the card's `ability` that differ from a fresh card:
    /// scaling jokers' mult/chips/xmult, `extra.*` values, `extra_value`
    /// from Gift Card and Egg.
    pub ability: BTreeMap<String, f64>,
    /// What each `ability` key means for this joker, where known.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 512)))]
    pub ability_meanings: BTreeMap<String, &'static str>,
    /// Text values of `ability`: a joker's hand type or suit, To Do List's
    /// current hand (`to_do_poker_hand`) ...
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(extend("maxProperties" = 64)))]
    pub ability_text: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayingCard {
    /// `deck`, `hand`, `play` or `discard`.
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["deck", "hand", "play", "discard"])))]
    pub zone: &'static str,
    /// `save_fields.card`: suit letter and rank, `H_K`, `S_10`, `D_A`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(pattern = r"^[HCDS]_([2-9]|T|J|Q|K|A)$"))
    )]
    pub card: Option<String>,
    /// `base.suit`: `Hearts`, `Spades`, `Diamonds`, `Clubs`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["Hearts", "Spades", "Diamonds", "Clubs"])))]
    pub suit: Option<String>,
    /// `base.id`: 2 to 14 (11 Jack ... 14 Ace).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 2, max = 14)))]
    pub rank: Option<i64>,
    /// `save_fields.center` when not `c_base`: `m_bonus`, `m_glass` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^m_[a-z0-9_]{1,64}$")))]
    pub enhancement: Option<String>,
    /// `Bonus Card` ...
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub enhancement_name: Option<&'static str>,
    /// `foil`, `holo`, `polychrome` or `negative`, or a mod's edition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    /// `Red`, `Blue`, `Gold` or `Purple`, or a mod's seal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seal: Option<String>,
    /// `ability.perma_bonus`: chips added by Hiker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bonus_chips: Option<f64>,
    /// `base.times_played`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times_played: Option<u64>,
    pub debuffed: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DeckSummary {
    pub total: u64,
    pub in_draw_pile: u64,
    pub in_hand: u64,
    pub in_discard: u64,
    pub enhanced: u64,
    pub with_edition: u64,
    pub with_seal: u64,
    pub hearts: u64,
    pub spades: u64,
    pub diamonds: u64,
    pub clubs: u64,
    /// Ranks 11 to 13 (Pareidolia aside).
    pub face_cards: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Shop {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub cards: Vec<RunCard>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub vouchers: Vec<VoucherRef>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub boosters: Vec<BoosterRef>,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ConsumableUsage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tarot: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planet: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectral: Option<u64>,
    #[cfg_attr(feature = "schemas", schemars(length(max = 52)))]
    pub by_card: Vec<IdCount>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct IdCount {
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^c_[a-z0-9_]{1,64}$")))]
    pub id: String,
    /// English display name; absent for a mod's card.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RankCount {
    /// 2 to 14 (11 Jack ... 14 Ace).
    #[cfg_attr(feature = "schemas", schemars(range(min = 2, max = 14)))]
    pub rank: i64,
    pub count: u64,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StartingParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hands: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discards: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dollars: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joker_slots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumable_slots: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reroll_cost: Option<i64>,
    /// Blind size multiplier (Plasma Deck 2).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub ante_scaling: Option<f64>,
    pub no_faces: bool,
    pub erratic_suits_and_ranks: bool,
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub joker: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub tarot: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub planet: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub spectral: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub playing_card: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0)))]
    pub edition: Option<f64>,
}

pub fn read(source: Source, table: &Table) -> Run {
    let empty = Table::default();
    let game = table.table("GAME").unwrap_or(&empty);
    let resets = game.table("round_resets").unwrap_or(&empty);
    let areas = table.table("cardAreas").unwrap_or(&empty);
    let area = |name: &str| areas.table(name);
    let area_limit = |name: &str| {
        area(name)
            .and_then(|area| area.table("config"))
            .and_then(|config| int(config, "card_limit"))
    };
    let state_id = int(table, "STATE");
    let stake = int(game, "stake");
    let deck = table.table("BACK").and_then(|back| text(back, "key"));
    let challenge = text(game, "challenge");
    let last_tarot_planet = text(game, "last_tarot_planet");

    let mut playing_cards = Vec::new();
    for (zone, name) in [
        ("deck", "deck"),
        ("hand", "hand"),
        ("play", "play"),
        ("discard", "discard"),
    ] {
        for card in cards(area(name)) {
            if playing_cards.len() < MAX_CARDS * 2 {
                playing_cards.push(read_playing_card(zone, card));
            }
        }
    }
    let deck_summary = summarize(&playing_cards);
    let shop_cards: Vec<RunCard> = cards(area("shop_jokers")).filter_map(read_card).collect();
    let shop_vouchers = refs(card_ids(area("shop_vouchers")), VoucherRef::new);
    let shop_boosters = refs(card_ids(area("shop_booster")), BoosterRef::new);
    let shop = (!shop_cards.is_empty() || !shop_vouchers.is_empty() || !shop_boosters.is_empty())
        .then_some(Shop {
            cards: shop_cards,
            vouchers: shop_vouchers,
            boosters: shop_boosters,
        });

    let pack_cards = cards(area("pack_cards"))
        .filter_map(|card| {
            let fields = card.table("save_fields")?;
            text(fields, "card").or_else(|| text(fields, "center"))
        })
        .map(ItemRef::new)
        .collect();
    let (modifier_flags, modifier_values) = read_modifiers(game.table("modifiers"));
    Run {
        source,
        game_version: text(table, "VERSION"),
        state: state_id.and_then(tables::state_id),
        state_id,
        deck_name: deck.as_deref().and_then(tables::name),
        deck,
        stake,
        stake_id: stake.and_then(tables::stake_id),
        stake_name: stake.and_then(tables::stake_name),
        seed: game
            .table("pseudorandom")
            .and_then(|random| text(random, "seed")),
        seeded: game.get("seeded").is_some_and(Value::truthy),
        challenge_name: challenge.as_deref().and_then(tables::name),
        challenge,
        ante: int(resets, "ante"),
        round: int(game, "round"),
        win_ante: int(game, "win_ante"),
        won: game.bool("won").unwrap_or(false),
        dollars: int(game, "dollars"),
        previous_round_dollars: game
            .table("previous_round")
            .and_then(|previous| int(previous, "dollars")),
        chips: finite(game, "chips"),
        hands_per_round: int(resets, "hands"),
        discards_per_round: int(resets, "discards"),
        current_round: game
            .table("current_round")
            .map(read_current_round)
            .unwrap_or_default(),
        joker_slots: area_limit("jokers"),
        consumable_slots: area_limit("consumeables"),
        hand_size: area_limit("hand"),
        interest_cap: int(game, "interest_cap"),
        interest_amount: int(game, "interest_amount"),
        discount_percent: finite(game, "discount_percent"),
        inflation: finite(game, "inflation"),
        probability_multiplier: game
            .table("probabilities")
            .and_then(|odds| finite(odds, "normal")),
        skips: count(game, "skips"),
        hands_played: count(game, "hands_played"),
        unused_discards: count(game, "unused_discards"),
        boss_streak: count(game, "current_boss_streak"),
        tag_tally: count(game, "tag_tally"),
        last_hand_played: text(game, "last_hand_played").map(|name| tables::hand_id(&name)),
        last_tarot_planet_name: last_tarot_planet.as_deref().and_then(tables::name),
        last_tarot_planet,
        blind_on_deck: text(game, "blind_on_deck"),
        blind: table.table("BLIND").and_then(read_blind),
        ante_blinds: read_ante_blinds(resets),
        boss_rerolled: resets.bool("boss_rerolled").unwrap_or(false),
        round_scores: game
            .table("round_scores")
            .map(read_round_scores)
            .unwrap_or_default(),
        poker_hands: read_hands(game.table("hands")),
        jokers: cards(area("jokers")).filter_map(read_card).collect(),
        consumables: cards(area("consumeables")).filter_map(read_card).collect(),
        playing_cards,
        deck_summary,
        pack_cards,
        shop,
        ante_voucher: game
            .table("current_round")
            .and_then(|current| text(current, "voucher"))
            .map(VoucherRef::new),
        vouchers: refs(
            sorted(true_keys(game.table("used_vouchers"), MAX_KEYS)),
            VoucherRef::new,
        ),
        tags: table
            .table("tags")
            .map(|tags| {
                tags.indexed()
                    .into_iter()
                    .take(MAX_KEYS)
                    .filter_map(|(_, tag)| text(tag.as_table()?, "key"))
                    .map(TagRef::new)
                    .collect()
            })
            .unwrap_or_default(),
        bosses_used: refs(
            sorted(
                game.table("bosses_used")
                    .into_iter()
                    .flat_map(Table::named)
                    .filter(|(_, value)| value.as_f64().is_some_and(|times| times > 0.0))
                    .take(MAX_KEYS)
                    .map(|(key, _)| key.chars().take(128).collect())
                    .collect(),
            ),
            BlindRef::new,
        ),
        seen_cards: refs(
            sorted(true_keys(game.table("used_jokers"), MAX_KEYS)),
            ItemRef::new,
        ),
        pool_flags: sorted(true_keys(game.table("pool_flags"), MAX_KEYS)),
        banned: refs(
            sorted(true_keys(game.table("banned_keys"), MAX_KEYS)),
            ItemRef::new,
        ),
        consumable_usage: read_consumable_usage(game),
        cards_played_by_rank: read_cards_played(game.table("cards_played")),
        starting: game.table("starting_params").map(read_starting),
        modifier_flags,
        modifier_values,
        rates: Rates {
            joker: finite(game, "joker_rate"),
            tarot: finite(game, "tarot_rate"),
            planet: finite(game, "planet_rate"),
            spectral: finite(game, "spectral_rate"),
            playing_card: finite(game, "playing_card_rate"),
            edition: finite(game, "edition_rate"),
        },
        pending_action: table
            .table("ACTION")
            .and_then(|action| text(action, "type")),
    }
}

fn sorted(mut keys: Vec<String>) -> Vec<String> {
    keys.sort();
    keys
}

fn cards(area: Option<&Table>) -> impl Iterator<Item = &Table> {
    area.and_then(|area| area.table("cards"))
        .map(Table::indexed)
        .unwrap_or_default()
        .into_iter()
        .take(MAX_CARDS)
        .filter_map(|(_, card)| card.as_table())
}

fn card_ids(area: Option<&Table>) -> Vec<String> {
    cards(area)
        .filter_map(|card| {
            card.table("save_fields")
                .and_then(|fields| text(fields, "center"))
        })
        .collect()
}

fn read_current_round(table: &Table) -> CurrentRound {
    let field = |outer: &str, inner: &str| table.table(outer).and_then(|part| text(part, inner));
    CurrentRound {
        hands_left: int(table, "hands_left"),
        discards_left: int(table, "discards_left"),
        hands_played: int(table, "hands_played"),
        discards_used: int(table, "discards_used"),
        reroll_cost: int(table, "reroll_cost"),
        free_rerolls: int(table, "free_rerolls"),
        jokers_purchased: int(table, "jokers_purchased"),
        most_played_hand: text(table, "most_played_poker_hand").map(|name| tables::hand_id(&name)),
        idol_rank: field("idol_card", "rank"),
        idol_suit: field("idol_card", "suit"),
        mail_rank: field("mail_card", "rank"),
        ancient_suit: field("ancient_card", "suit"),
        castle_suit: field("castle_card", "suit"),
        used_packs: table
            .table("used_packs")
            .map(|packs| {
                packs
                    .indexed()
                    .into_iter()
                    .take(MAX_KEYS)
                    .filter_map(|(_, pack)| pack.as_str().map(|id| id.chars().take(128).collect()))
                    .map(BoosterRef::new)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn read_blind(table: &Table) -> Option<CurrentBlind> {
    let id = text(table, "config_blind");
    // An empty `BLIND` (no blind being fought) has no key and zero chips.
    if id.is_none() && finite(table, "chips").is_none_or(|chips| chips == 0.0) {
        return None;
    }
    Some(CurrentBlind {
        name: id.as_deref().and_then(tables::name),
        id,
        target_chips: finite(table, "chips"),
        mult: finite(table, "mult"),
        reward: int(table, "dollars"),
        boss: table.get("boss").is_some_and(Value::truthy),
        disabled: table.get("disabled").is_some_and(Value::truthy),
        triggered: table.get("triggered").is_some_and(Value::truthy),
    })
}

fn read_ante_blinds(resets: &Table) -> Vec<AnteBlind> {
    let lookup = |part: &str, slot: &str| resets.table(part).and_then(|part| text(part, slot));
    [("small", "Small"), ("big", "Big"), ("boss", "Boss")]
        .into_iter()
        .filter_map(|(slot, key)| {
            let id = lookup("blind_choices", key);
            let skip_tag = lookup("blind_tags", key);
            let blind = AnteBlind {
                slot,
                name: id.as_deref().and_then(tables::name),
                id,
                state: lookup("blind_states", key).map(|state| tables::snake(&state)),
                skip_tag_name: skip_tag.as_deref().and_then(tables::name),
                skip_tag,
            };
            (blind.id.is_some() || blind.state.is_some()).then_some(blind)
        })
        .collect()
}

fn read_round_scores(table: &Table) -> RoundScores {
    let amount = |key: &str| table.table(key).and_then(|score| score.get("amt"));
    let counter = |key: &str| {
        amount(key)
            .and_then(Value::as_i64)
            .and_then(|number| u64::try_from(number).ok())
    };
    RoundScores {
        best_hand: amount("hand")
            .and_then(Value::as_f64)
            .filter(|score| score.is_finite()),
        cards_played: counter("cards_played"),
        cards_discarded: counter("cards_discarded"),
        cards_purchased: counter("cards_purchased"),
        times_rerolled: counter("times_rerolled"),
        new_discoveries: counter("new_collection"),
        ante: counter("furthest_ante"),
        round: counter("furthest_round"),
    }
}

fn read_hands(table: Option<&Table>) -> Vec<PokerHand> {
    let mut hands: Vec<PokerHand> = table
        .into_iter()
        .flat_map(Table::named)
        .take(MAX_KEYS)
        .filter_map(|(name, hand)| {
            let hand = hand.as_table()?;
            let id = tables::hand_id(name);
            Some(PokerHand {
                name: tables::hand_name(&id),
                id,
                level: int(hand, "level"),
                chips: finite(hand, "chips"),
                mult: finite(hand, "mult"),
                played: count(hand, "played"),
                played_this_round: count(hand, "played_this_round"),
                visible: hand.get("visible").is_some_and(Value::truthy),
            })
        })
        .collect();
    hands.sort_by(|a, b| a.id.cmp(&b.id));
    hands
}

/// `ability` fields that are bookkeeping rather than card state.
const ABILITY_SKIP: [&str; 6] = [
    "order",
    "hands_played_at_create",
    "booster_pos",
    "perish_tally",
    "consumeable",
    "extra_value",
];

fn read_card(card: &Table) -> Option<RunCard> {
    let id = card
        .table("save_fields")
        .and_then(|fields| text(fields, "center"))?;
    let empty = Table::default();
    let ability = card.table("ability").unwrap_or(&empty);
    let flag = |key: &str| ability.get(key).is_some_and(Value::truthy);
    let mut numbers = BTreeMap::new();
    let mut texts = BTreeMap::new();
    for (key, value) in ability.named().take(MAX_KEYS) {
        if ABILITY_SKIP.contains(&key) {
            continue;
        }
        match value {
            Value::Number(number) => keep_number(&mut numbers, key.to_owned(), *number),
            Value::Str(value) => keep_text(&mut texts, key.to_owned(), value),
            Value::Table(extra) if key == "extra" => {
                for (inner, value) in extra.named().take(MAX_KEYS) {
                    match value {
                        Value::Number(number) => {
                            keep_number(&mut numbers, format!("extra.{inner}"), *number);
                        }
                        Value::Str(value) => keep_text(&mut texts, format!("extra.{inner}"), value),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let ability_meanings = numbers
        .keys()
        .filter_map(|key| Some((key.clone(), tables::ability_meaning(&id, key)?)))
        .collect();
    if let Some(extra_value) = finite(ability, "extra_value").filter(|value| *value != 0.0) {
        numbers.insert("extra_value".to_owned(), extra_value);
    }
    Some(RunCard {
        name: tables::name(&id),
        id,
        edition: card
            .table("edition")
            .and_then(|edition| text(edition, "type")),
        eternal: flag("eternal"),
        perishable: flag("perishable"),
        perish_tally: flag("perishable")
            .then(|| int(ability, "perish_tally"))
            .flatten(),
        rental: flag("rental"),
        debuffed: card.get("debuff").is_some_and(Value::truthy),
        cost: int(card, "cost"),
        sell_value: int(card, "sell_cost"),
        ability: numbers,
        ability_meanings,
        ability_text: texts,
    })
}

/// `ability` text fields that repeat the card itself (`name`, `set`,
/// `effect`) or only drive the card's tooltip (`extra.remaining`,
/// `blueprint_compat*`).
const TEXT_SKIP: [&str; 7] = [
    "name",
    "set",
    "effect",
    "extra.remaining",
    "blueprint_compat",
    "blueprint_compat_check",
    "blueprint_compat_ui",
];

fn keep_text(texts: &mut BTreeMap<String, String>, key: String, value: &str) {
    if !TEXT_SKIP.contains(&key.as_str())
        && !value.is_empty()
        && key.len() <= 64
        && texts.len() < 64
    {
        texts.insert(key, value.chars().take(64).collect());
    }
}

/// Keeps a number unless it is a fresh card's default (0, or 1 for the
/// multipliers) or not finite.
fn keep_number(numbers: &mut BTreeMap<String, f64>, key: String, number: f64) {
    let default = matches!(
        key.as_str(),
        "x_mult" | "Xmult" | "extra.Xmult" | "extra.x_mult"
    );
    let is_default = number == 0.0 || (default && number == 1.0);
    if number.is_finite() && !is_default && key.len() <= 64 {
        numbers.insert(key, number);
    }
}

fn read_playing_card(zone: &'static str, card: &Table) -> PlayingCard {
    let fields = card.table("save_fields");
    let base = card.table("base");
    let ability = card.table("ability");
    let enhancement = fields
        .and_then(|fields| text(fields, "center"))
        .filter(|center| center != "c_base");
    PlayingCard {
        zone,
        card: fields.and_then(|fields| text(fields, "card")),
        suit: base.and_then(|base| text(base, "suit")),
        rank: base.and_then(|base| int(base, "id")),
        enhancement_name: enhancement.as_deref().and_then(tables::name),
        enhancement,
        edition: card
            .table("edition")
            .and_then(|edition| text(edition, "type")),
        seal: text(card, "seal"),
        bonus_chips: ability
            .and_then(|ability| finite(ability, "perma_bonus"))
            .filter(|bonus| *bonus != 0.0),
        times_played: base.and_then(|base| count(base, "times_played")),
        debuffed: card.get("debuff").is_some_and(Value::truthy),
    }
}

fn summarize(cards: &[PlayingCard]) -> DeckSummary {
    let mut summary = DeckSummary::default();
    for card in cards {
        summary.total += 1;
        match card.zone {
            "deck" => summary.in_draw_pile += 1,
            "hand" => summary.in_hand += 1,
            "discard" => summary.in_discard += 1,
            _ => {}
        }
        summary.enhanced += u64::from(card.enhancement.is_some());
        summary.with_edition += u64::from(card.edition.is_some());
        summary.with_seal += u64::from(card.seal.is_some());
        match card.suit.as_deref() {
            Some("Hearts") => summary.hearts += 1,
            Some("Spades") => summary.spades += 1,
            Some("Diamonds") => summary.diamonds += 1,
            Some("Clubs") => summary.clubs += 1,
            _ => {}
        }
        summary.face_cards += u64::from(card.rank.is_some_and(|rank| (11..=13).contains(&rank)));
    }
    summary
}

fn read_consumable_usage(game: &Table) -> ConsumableUsage {
    let totals = game.table("consumeable_usage_total");
    let total = |key: &str| totals.and_then(|totals| count(totals, key));
    let mut by_card: Vec<IdCount> = game
        .table("consumeable_usage")
        .into_iter()
        .flat_map(Table::named)
        .take(MAX_KEYS)
        .filter_map(|(key, usage)| {
            Some(IdCount {
                name: tables::name(key),
                id: key.chars().take(128).collect(),
                count: count(usage.as_table()?, "count")?,
            })
        })
        .collect();
    by_card.sort_by(|a, b| a.id.cmp(&b.id));
    ConsumableUsage {
        total: total("all"),
        tarot: total("tarot"),
        planet: total("planet"),
        spectral: total("spectral"),
        by_card,
    }
}

/// `cards_played` is keyed by rank value: `"2"`..`"10"` and `Jack`..`Ace`.
fn read_cards_played(table: Option<&Table>) -> Vec<RankCount> {
    let Some(table) = table else {
        return Vec::new();
    };
    let mut ranks: Vec<RankCount> = table
        .entries
        .iter()
        .take(MAX_KEYS)
        .filter_map(|(key, value)| {
            let rank = match key.as_str() {
                Some(name) => tables::rank_id(name)?,
                None => key.as_index()?,
            };
            let count = count(value.as_table()?, "total")?;
            (count > 0).then_some(RankCount { rank, count })
        })
        .collect();
    ranks.sort_by_key(|item| item.rank);
    ranks
}

fn read_starting(table: &Table) -> StartingParams {
    StartingParams {
        hands: int(table, "hands"),
        discards: int(table, "discards"),
        hand_size: int(table, "hand_size"),
        dollars: int(table, "dollars"),
        joker_slots: int(table, "joker_slots"),
        consumable_slots: int(table, "consumable_slots"),
        reroll_cost: int(table, "reroll_cost"),
        ante_scaling: finite(table, "ante_scaling"),
        no_faces: table.get("no_faces").is_some_and(Value::truthy),
        erratic_suits_and_ranks: table
            .get("erratic_suits_and_ranks")
            .is_some_and(Value::truthy),
    }
}

fn read_modifiers(table: Option<&Table>) -> (Vec<String>, BTreeMap<String, f64>) {
    let mut flags = Vec::new();
    let mut values = BTreeMap::new();
    for (key, value) in table.into_iter().flat_map(Table::named).take(MAX_KEYS) {
        let key: String = key.chars().take(64).collect();
        match value {
            Value::Bool(true) => flags.push(key),
            Value::Number(number) if number.is_finite() => {
                values.insert(key, *number);
            }
            Value::Table(inner) => {
                for sub in true_keys(Some(inner), MAX_KEYS) {
                    flags.push(format!("{key}.{sub}"));
                }
            }
            _ => {}
        }
    }
    flags.sort();
    (flags, values)
}
