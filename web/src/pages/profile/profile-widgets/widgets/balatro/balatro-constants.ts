export const DECK_IDS = [
  "b_red",
  "b_blue",
  "b_yellow",
  "b_green",
  "b_black",
  "b_magic",
  "b_nebula",
  "b_ghost",
  "b_abandoned",
  "b_checkered",
  "b_zodiac",
  "b_painted",
  "b_anaglyph",
  "b_plasma",
  "b_erratic",
] as const;

export const STAKE_KEYS = [
  "white",
  "red",
  "green",
  "black",
  "blue",
  "purple",
  "orange",
  "gold",
] as const;

export const STAKE_COLORS = [
  "#ffffff",
  "#fe5f55",
  "#4bc292",
  "#374244",
  "#009dff",
  "#8867a5",
  "#fda200",
  "#eac058",
] as const;

export const HAND_IDS = [
  "flush_five",
  "flush_house",
  "five_of_a_kind",
  "straight_flush",
  "four_of_a_kind",
  "full_house",
  "flush",
  "straight",
  "three_of_a_kind",
  "two_pair",
  "pair",
  "high_card",
] as const;

export const SECRET_HANDS = new Set<string>([
  "flush_five",
  "flush_house",
  "five_of_a_kind",
]);

export const HAND_BASE: Readonly<
  Record<string, readonly [chips: number, mult: number, example: string]>
> = {
  flush_five: [160, 16, "S_A+ S_A+ S_A+ S_A+ S_A+"],
  flush_house: [140, 14, "D_7+ D_7+ D_7+ D_4+ D_4+"],
  five_of_a_kind: [120, 12, "S_A+ H_A+ H_A+ C_A+ D_A+"],
  straight_flush: [100, 8, "S_Q+ S_J+ S_T+ S_9+ S_8+"],
  four_of_a_kind: [60, 7, "S_J+ H_J+ C_J+ D_J+ C_3"],
  full_house: [40, 4, "H_K+ C_K+ D_K+ S_2+ D_2+"],
  flush: [35, 4, "H_A+ H_K+ H_T+ H_5+ H_4+"],
  straight: [30, 4, "D_J+ C_T+ C_9+ S_8+ H_7+"],
  three_of_a_kind: [30, 3, "S_T+ C_T+ D_T+ H_6 D_5"],
  two_pair: [20, 2, "H_A+ D_A+ C_Q H_4+ C_4+"],
  pair: [10, 2, "S_K S_9+ D_9+ H_6 D_3"],
  high_card: [5, 1, "S_A+ D_Q D_9 C_4 D_3"],
};

export const RARITIES: Readonly<
  Record<number, readonly [label: string, color: string]>
> = {
  1: ["k_common", "#009dff"],
  2: ["k_uncommon", "#4bc292"],
  3: ["k_rare", "#fe5f55"],
  4: ["k_legendary", "#b26cbb"],
};

export const LEVEL_COLORS = [
  "#efefef",
  "#95acff",
  "#65efaf",
  "#fae37e",
  "#ffc052",
  "#f87d75",
  "#caa0ef",
] as const;

export const SET_COLORS: Readonly<Record<string, string>> = {
  tarot: "#a782d1",
  planet: "#13afce",
  spectral: "#4584fa",
};

export const COLLECTION_ROWS: Readonly<
  Record<string, readonly [label: string, icon: string, color: string]>
> = {
  jokers: ["b_jokers", "j_joker", "#ff9a00"],
  consumables: ["k_cap_consumables", "c_fool", "#a782d1"],
  vouchers: ["b_vouchers", "v_overstock_norm", "#fd682b"],
  decks: ["b_decks", "b_red", "#fe5f55"],
  blinds: ["b_blinds", "bl_small", "#b44430"],
  boosters: ["b_booster_packs", "p_arcana_normal_1", "#13afce"],
  tags: ["b_tags", "tag_uncommon", "#4584fa"],
  enhancements: ["b_enhanced_cards", "m_bonus", "#8389dd"],
  editions: ["b_editions", "", "#4ca893"],
};

export const stickerId = (stake: number) =>
  stake >= 1 && stake <= 8 ? `sticker_${STAKE_KEYS[stake - 1]}` : null;
