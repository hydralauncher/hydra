//! Vanilla 1.0.1 game constants: ids of stakes, hands, game states and every
//! collection item, from the game's own lists, with the English display
//! names the Balatro wiki (balatrowiki.org) gives them. Names are facts
//! only; nothing comes from the game's localization files.

/// Stake index (1 to 8) to id and name.
pub const STAKES: [(&str, &str); 8] = [
    ("white", "White Stake"),
    ("red", "Red Stake"),
    ("green", "Green Stake"),
    ("black", "Black Stake"),
    ("blue", "Blue Stake"),
    ("purple", "Purple Stake"),
    ("orange", "Orange Stake"),
    ("gold", "Gold Stake"),
];

fn stake(index: i64) -> Option<&'static (&'static str, &'static str)> {
    usize::try_from(index.checked_sub(1)?)
        .ok()
        .and_then(|index| STAKES.get(index))
}

pub fn stake_id(index: i64) -> Option<&'static str> {
    stake(index).map(|(id, _)| *id)
}

pub fn stake_name(index: i64) -> Option<&'static str> {
    stake(index).map(|(_, name)| *name)
}

/// The twelve poker hands: id, the name the game keys `G.GAME.hands` by.
/// The profile's `hand_usage` keys the same names with the spaces removed.
pub const HANDS: [(&str, &str); 12] = [
    ("flush_five", "Flush Five"),
    ("flush_house", "Flush House"),
    ("five_of_a_kind", "Five of a Kind"),
    ("straight_flush", "Straight Flush"),
    ("four_of_a_kind", "Four of a Kind"),
    ("full_house", "Full House"),
    ("flush", "Flush"),
    ("straight", "Straight"),
    ("three_of_a_kind", "Three of a Kind"),
    ("two_pair", "Two Pair"),
    ("pair", "Pair"),
    ("high_card", "High Card"),
];

/// Snake-case id of a hand from either spelling; a hand a mod adds gets an
/// id made from its name.
pub fn hand_id(name: &str) -> String {
    let squashed: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some((id, _)) = HANDS
        .iter()
        .find(|(_, known)| *known == name || known.replace(' ', "") == squashed)
    {
        return (*id).to_owned();
    }
    snake(name)
}

pub fn hand_name(id: &str) -> Option<&'static str> {
    lookup(&HANDS, id)
}

/// Lower-case ASCII letters and digits joined by single underscores.
pub fn snake(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().take(64) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("unknown");
    }
    out
}

/// A card's rank value (`"2"`..`"10"`, `Jack`, `Queen`, `King`, `Ace`) to
/// the game's rank id, 2 to 14.
pub fn rank_id(value: &str) -> Option<i64> {
    match value {
        "Jack" => Some(11),
        "Queen" => Some(12),
        "King" => Some(13),
        "Ace" => Some(14),
        _ => value.parse().ok().filter(|rank| (2..=10).contains(rank)),
    }
}

/// `G.STATES`: the screen the run was saved on.
pub fn state_id(state: i64) -> Option<&'static str> {
    Some(match state {
        1 => "selecting_hand",
        2 => "hand_played",
        3 => "draw_to_hand",
        4 => "game_over",
        5 => "shop",
        6 => "play_tarot",
        7 => "blind_select",
        8 => "round_eval",
        9 => "tarot_pack",
        10 => "planet_pack",
        11 => "menu",
        12 => "tutorial",
        13 => "splash",
        14 => "sandbox",
        15 => "spectral_pack",
        16 => "demo_cta",
        17 => "standard_pack",
        18 => "buffoon_pack",
        19 => "new_round",
        _ => return None,
    })
}

/// Vanilla 1.0.1 jokers in collection order, with rarity (1 common, 2
/// uncommon, 3 rare, 4 legendary).
pub const JOKERS: [(&str, u8, &str); 150] = [
    ("j_joker", 1, "Joker"),
    ("j_greedy_joker", 1, "Greedy Joker"),
    ("j_lusty_joker", 1, "Lusty Joker"),
    ("j_wrathful_joker", 1, "Wrathful Joker"),
    ("j_gluttenous_joker", 1, "Gluttonous Joker"),
    ("j_jolly", 1, "Jolly Joker"),
    ("j_zany", 1, "Zany Joker"),
    ("j_mad", 1, "Mad Joker"),
    ("j_crazy", 1, "Crazy Joker"),
    ("j_droll", 1, "Droll Joker"),
    ("j_sly", 1, "Sly Joker"),
    ("j_wily", 1, "Wily Joker"),
    ("j_clever", 1, "Clever Joker"),
    ("j_devious", 1, "Devious Joker"),
    ("j_crafty", 1, "Crafty Joker"),
    ("j_half", 1, "Half Joker"),
    ("j_stencil", 2, "Joker Stencil"),
    ("j_four_fingers", 2, "Four Fingers"),
    ("j_mime", 2, "Mime"),
    ("j_credit_card", 1, "Credit Card"),
    ("j_ceremonial", 2, "Ceremonial Dagger"),
    ("j_banner", 1, "Banner"),
    ("j_mystic_summit", 1, "Mystic Summit"),
    ("j_marble", 2, "Marble Joker"),
    ("j_loyalty_card", 2, "Loyalty Card"),
    ("j_8_ball", 1, "8 Ball"),
    ("j_misprint", 1, "Misprint"),
    ("j_dusk", 2, "Dusk"),
    ("j_raised_fist", 1, "Raised Fist"),
    ("j_chaos", 1, "Chaos the Clown"),
    ("j_fibonacci", 2, "Fibonacci"),
    ("j_steel_joker", 2, "Steel Joker"),
    ("j_scary_face", 1, "Scary Face"),
    ("j_abstract", 1, "Abstract Joker"),
    ("j_delayed_grat", 1, "Delayed Gratification"),
    ("j_hack", 2, "Hack"),
    ("j_pareidolia", 2, "Pareidolia"),
    ("j_gros_michel", 1, "Gros Michel"),
    ("j_even_steven", 1, "Even Steven"),
    ("j_odd_todd", 1, "Odd Todd"),
    ("j_scholar", 1, "Scholar"),
    ("j_business", 1, "Business Card"),
    ("j_supernova", 1, "Supernova"),
    ("j_ride_the_bus", 1, "Ride the Bus"),
    ("j_space", 2, "Space Joker"),
    ("j_egg", 1, "Egg"),
    ("j_burglar", 2, "Burglar"),
    ("j_blackboard", 2, "Blackboard"),
    ("j_runner", 1, "Runner"),
    ("j_ice_cream", 1, "Ice Cream"),
    ("j_dna", 3, "DNA"),
    ("j_splash", 1, "Splash"),
    ("j_blue_joker", 1, "Blue Joker"),
    ("j_sixth_sense", 2, "Sixth Sense"),
    ("j_constellation", 2, "Constellation"),
    ("j_hiker", 2, "Hiker"),
    ("j_faceless", 1, "Faceless Joker"),
    ("j_green_joker", 1, "Green Joker"),
    ("j_superposition", 1, "Superposition"),
    ("j_todo_list", 1, "To Do List"),
    ("j_cavendish", 1, "Cavendish"),
    ("j_card_sharp", 2, "Card Sharp"),
    ("j_red_card", 1, "Red Card"),
    ("j_madness", 2, "Madness"),
    ("j_square", 1, "Square Joker"),
    ("j_seance", 2, "Séance"),
    ("j_riff_raff", 1, "Riff-Raff"),
    ("j_vampire", 2, "Vampire"),
    ("j_shortcut", 2, "Shortcut"),
    ("j_hologram", 2, "Hologram"),
    ("j_vagabond", 3, "Vagabond"),
    ("j_baron", 3, "Baron"),
    ("j_cloud_9", 2, "Cloud 9"),
    ("j_rocket", 2, "Rocket"),
    ("j_obelisk", 3, "Obelisk"),
    ("j_midas_mask", 2, "Midas Mask"),
    ("j_luchador", 2, "Luchador"),
    ("j_photograph", 1, "Photograph"),
    ("j_gift", 2, "Gift Card"),
    ("j_turtle_bean", 2, "Turtle Bean"),
    ("j_erosion", 2, "Erosion"),
    ("j_reserved_parking", 1, "Reserved Parking"),
    ("j_mail", 1, "Mail-In Rebate"),
    ("j_to_the_moon", 2, "To the Moon"),
    ("j_hallucination", 1, "Hallucination"),
    ("j_fortune_teller", 1, "Fortune Teller"),
    ("j_juggler", 1, "Juggler"),
    ("j_drunkard", 1, "Drunkard"),
    ("j_stone", 2, "Stone Joker"),
    ("j_golden", 1, "Golden Joker"),
    ("j_lucky_cat", 2, "Lucky Cat"),
    ("j_baseball", 3, "Baseball Card"),
    ("j_bull", 2, "Bull"),
    ("j_diet_cola", 2, "Diet Cola"),
    ("j_trading", 2, "Trading Card"),
    ("j_flash", 2, "Flash Card"),
    ("j_popcorn", 1, "Popcorn"),
    ("j_trousers", 2, "Spare Trousers"),
    ("j_ancient", 3, "Ancient Joker"),
    ("j_ramen", 2, "Ramen"),
    ("j_walkie_talkie", 1, "Walkie Talkie"),
    ("j_selzer", 2, "Seltzer"),
    ("j_castle", 2, "Castle"),
    ("j_smiley", 1, "Smiley Face"),
    ("j_campfire", 3, "Campfire"),
    ("j_ticket", 1, "Golden Ticket"),
    ("j_mr_bones", 2, "Mr. Bones"),
    ("j_acrobat", 2, "Acrobat"),
    ("j_sock_and_buskin", 2, "Sock and Buskin"),
    ("j_swashbuckler", 1, "Swashbuckler"),
    ("j_troubadour", 2, "Troubadour"),
    ("j_certificate", 2, "Certificate"),
    ("j_smeared", 2, "Smeared Joker"),
    ("j_throwback", 2, "Throwback"),
    ("j_hanging_chad", 1, "Hanging Chad"),
    ("j_rough_gem", 2, "Rough Gem"),
    ("j_bloodstone", 2, "Bloodstone"),
    ("j_arrowhead", 2, "Arrowhead"),
    ("j_onyx_agate", 2, "Onyx Agate"),
    ("j_glass", 2, "Glass Joker"),
    ("j_ring_master", 2, "Showman"),
    ("j_flower_pot", 2, "Flower Pot"),
    ("j_blueprint", 3, "Blueprint"),
    ("j_wee", 3, "Wee Joker"),
    ("j_merry_andy", 2, "Merry Andy"),
    ("j_oops", 2, "Oops! All 6s"),
    ("j_idol", 2, "The Idol"),
    ("j_seeing_double", 2, "Seeing Double"),
    ("j_matador", 2, "Matador"),
    ("j_hit_the_road", 3, "Hit the Road"),
    ("j_duo", 3, "The Duo"),
    ("j_trio", 3, "The Trio"),
    ("j_family", 3, "The Family"),
    ("j_order", 3, "The Order"),
    ("j_tribe", 3, "The Tribe"),
    ("j_stuntman", 3, "Stuntman"),
    ("j_invisible", 3, "Invisible Joker"),
    ("j_brainstorm", 3, "Brainstorm"),
    ("j_satellite", 2, "Satellite"),
    ("j_shoot_the_moon", 1, "Shoot the Moon"),
    ("j_drivers_license", 3, "Driver's License"),
    ("j_cartomancer", 2, "Cartomancer"),
    ("j_astronomer", 2, "Astronomer"),
    ("j_burnt", 3, "Burnt Joker"),
    ("j_bootstraps", 2, "Bootstraps"),
    ("j_caino", 4, "Canio"),
    ("j_triboulet", 4, "Triboulet"),
    ("j_yorick", 4, "Yorick"),
    ("j_chicot", 4, "Chicot"),
    ("j_perkeo", 4, "Perkeo"),
];

/// Tarot, planet and spectral cards, in collection order.
pub const TAROTS: [(&str, &str); 22] = [
    ("c_fool", "The Fool"),
    ("c_magician", "The Magician"),
    ("c_high_priestess", "The High Priestess"),
    ("c_empress", "The Empress"),
    ("c_emperor", "The Emperor"),
    ("c_heirophant", "The Hierophant"),
    ("c_lovers", "The Lovers"),
    ("c_chariot", "The Chariot"),
    ("c_justice", "Justice"),
    ("c_hermit", "The Hermit"),
    ("c_wheel_of_fortune", "The Wheel of Fortune"),
    ("c_strength", "Strength"),
    ("c_hanged_man", "The Hanged Man"),
    ("c_death", "Death"),
    ("c_temperance", "Temperance"),
    ("c_devil", "The Devil"),
    ("c_tower", "The Tower"),
    ("c_star", "The Star"),
    ("c_moon", "The Moon"),
    ("c_sun", "The Sun"),
    ("c_judgement", "Judgement"),
    ("c_world", "The World"),
];
pub const PLANETS: [(&str, &str); 12] = [
    ("c_mercury", "Mercury"),
    ("c_venus", "Venus"),
    ("c_earth", "Earth"),
    ("c_mars", "Mars"),
    ("c_jupiter", "Jupiter"),
    ("c_saturn", "Saturn"),
    ("c_uranus", "Uranus"),
    ("c_neptune", "Neptune"),
    ("c_pluto", "Pluto"),
    ("c_planet_x", "Planet X"),
    ("c_ceres", "Ceres"),
    ("c_eris", "Eris"),
];
pub const SPECTRALS: [(&str, &str); 18] = [
    ("c_familiar", "Familiar"),
    ("c_grim", "Grim"),
    ("c_incantation", "Incantation"),
    ("c_talisman", "Talisman"),
    ("c_aura", "Aura"),
    ("c_wraith", "Wraith"),
    ("c_sigil", "Sigil"),
    ("c_ouija", "Ouija"),
    ("c_ectoplasm", "Ectoplasm"),
    ("c_immolate", "Immolate"),
    ("c_ankh", "Ankh"),
    ("c_deja_vu", "Deja Vu"),
    ("c_hex", "Hex"),
    ("c_trance", "Trance"),
    ("c_medium", "Medium"),
    ("c_cryptid", "Cryptid"),
    ("c_soul", "The Soul"),
    ("c_black_hole", "Black Hole"),
];

pub const VOUCHERS: [(&str, &str); 32] = [
    ("v_overstock_norm", "Overstock"),
    ("v_overstock_plus", "Overstock Plus"),
    ("v_clearance_sale", "Clearance Sale"),
    ("v_liquidation", "Liquidation"),
    ("v_hone", "Hone"),
    ("v_glow_up", "Glow Up"),
    ("v_reroll_surplus", "Reroll Surplus"),
    ("v_reroll_glut", "Reroll Glut"),
    ("v_crystal_ball", "Crystal Ball"),
    ("v_omen_globe", "Omen Globe"),
    ("v_telescope", "Telescope"),
    ("v_observatory", "Observatory"),
    ("v_grabber", "Grabber"),
    ("v_nacho_tong", "Nacho Tong"),
    ("v_wasteful", "Wasteful"),
    ("v_recyclomancy", "Recyclomancy"),
    ("v_tarot_merchant", "Tarot Merchant"),
    ("v_tarot_tycoon", "Tarot Tycoon"),
    ("v_planet_merchant", "Planet Merchant"),
    ("v_planet_tycoon", "Planet Tycoon"),
    ("v_seed_money", "Seed Money"),
    ("v_money_tree", "Money Tree"),
    ("v_blank", "Blank"),
    ("v_antimatter", "Antimatter"),
    ("v_magic_trick", "Magic Trick"),
    ("v_illusion", "Illusion"),
    ("v_hieroglyph", "Hieroglyph"),
    ("v_petroglyph", "Petroglyph"),
    ("v_directors_cut", "Director's Cut"),
    ("v_retcon", "Retcon"),
    ("v_paint_brush", "Paint Brush"),
    ("v_palette", "Palette"),
];

/// The fifteen decks; `b_challenge` is the challenge runs' deck and is not
/// part of the collection.
pub const DECKS: [(&str, &str); 15] = [
    ("b_red", "Red Deck"),
    ("b_blue", "Blue Deck"),
    ("b_yellow", "Yellow Deck"),
    ("b_green", "Green Deck"),
    ("b_black", "Black Deck"),
    ("b_magic", "Magic Deck"),
    ("b_nebula", "Nebula Deck"),
    ("b_ghost", "Ghost Deck"),
    ("b_abandoned", "Abandoned Deck"),
    ("b_checkered", "Checkered Deck"),
    ("b_zodiac", "Zodiac Deck"),
    ("b_painted", "Painted Deck"),
    ("b_anaglyph", "Anaglyph Deck"),
    ("b_plasma", "Plasma Deck"),
    ("b_erratic", "Erratic Deck"),
];

pub const CHALLENGES: [(&str, &str); 20] = [
    ("c_omelette_1", "The Omelette"),
    ("c_city_1", "15 Minute City"),
    ("c_rich_1", "Rich get Richer"),
    ("c_knife_1", "On a Knife's Edge"),
    ("c_xray_1", "X-ray Vision"),
    ("c_mad_world_1", "Mad World"),
    ("c_luxury_1", "Luxury Tax"),
    ("c_non_perishable_1", "Non-Perishable"),
    ("c_medusa_1", "Medusa"),
    ("c_double_nothing_1", "Double or Nothing"),
    ("c_typecast_1", "Typecast"),
    ("c_inflation_1", "Inflation"),
    ("c_bram_poker_1", "Bram Poker"),
    ("c_fragile_1", "Fragile"),
    ("c_monolith_1", "Monolith"),
    ("c_blast_off_1", "Blast Off"),
    ("c_five_card_1", "Five-Card Draw"),
    ("c_golden_needle_1", "Golden Needle"),
    ("c_cruelty_1", "Cruelty"),
    ("c_jokerless_1", "Jokerless"),
];

/// Achievement ids in order; the n-th is Steam's `BAL_<n>`.
pub const ACHIEVEMENTS: [(&str, &str); 31] = [
    ("ante_up", "Ante Up!"),
    ("ante_upper", "Ante Upper!"),
    ("heads_up", "Heads Up"),
    ("low_stakes", "Low Stakes"),
    ("mid_stakes", "Mid Stakes"),
    ("high_stakes", "High Stakes"),
    ("card_player", "Card Player"),
    ("card_discarder", "Card Discarder"),
    ("nest_egg", "Nest Egg"),
    ("flushed", "Flushed"),
    ("speedrunner", "Speedrunner"),
    ("roi", "ROI"),
    ("shattered", "Shattered"),
    ("royale", "Royale"),
    ("retrograde", "Retrograde"),
    ("_10k", "10K"),
    ("_1000k", "1,000K"),
    ("_100000k", "100,000K"),
    ("tiny_hands", "Tiny Hands"),
    ("big_hands", "Big Hands"),
    ("you_get_what_you_get", "You Get What You Get"),
    ("rule_bender", "Rule Bender"),
    ("rule_breaker", "Rule Breaker"),
    ("legendary", "Legendary"),
    ("astronomy", "Astronomy"),
    ("cartomancy", "Cartomancy"),
    ("clairvoyance", "Clairvoyance"),
    ("extreme_couponer", "Extreme Couponer"),
    ("completionist", "Completionist"),
    ("completionist_plus", "Completionist+"),
    ("completionist_plus_plus", "Completionist++"),
];

/// Small, Big and the 28 boss blinds; `bl_final_*` are the showdown bosses.
pub const BLINDS: [(&str, &str); 30] = [
    ("bl_small", "Small Blind"),
    ("bl_big", "Big Blind"),
    ("bl_hook", "The Hook"),
    ("bl_ox", "The Ox"),
    ("bl_house", "The House"),
    ("bl_wall", "The Wall"),
    ("bl_wheel", "The Wheel"),
    ("bl_arm", "The Arm"),
    ("bl_club", "The Club"),
    ("bl_fish", "The Fish"),
    ("bl_psychic", "The Psychic"),
    ("bl_goad", "The Goad"),
    ("bl_water", "The Water"),
    ("bl_window", "The Window"),
    ("bl_manacle", "The Manacle"),
    ("bl_eye", "The Eye"),
    ("bl_mouth", "The Mouth"),
    ("bl_plant", "The Plant"),
    ("bl_serpent", "The Serpent"),
    ("bl_pillar", "The Pillar"),
    ("bl_needle", "The Needle"),
    ("bl_head", "The Head"),
    ("bl_tooth", "The Tooth"),
    ("bl_flint", "The Flint"),
    ("bl_mark", "The Mark"),
    ("bl_final_acorn", "Amber Acorn"),
    ("bl_final_leaf", "Verdant Leaf"),
    ("bl_final_vessel", "Violet Vessel"),
    ("bl_final_heart", "Crimson Heart"),
    ("bl_final_bell", "Cerulean Bell"),
];

pub const TAGS: [(&str, &str); 24] = [
    ("tag_uncommon", "Uncommon Tag"),
    ("tag_rare", "Rare Tag"),
    ("tag_negative", "Negative Tag"),
    ("tag_foil", "Foil Tag"),
    ("tag_holo", "Holographic Tag"),
    ("tag_polychrome", "Polychrome Tag"),
    ("tag_investment", "Investment Tag"),
    ("tag_voucher", "Voucher Tag"),
    ("tag_boss", "Boss Tag"),
    ("tag_standard", "Standard Tag"),
    ("tag_charm", "Charm Tag"),
    ("tag_meteor", "Meteor Tag"),
    ("tag_buffoon", "Buffoon Tag"),
    ("tag_handy", "Handy Tag"),
    ("tag_garbage", "Garbage Tag"),
    ("tag_ethereal", "Ethereal Tag"),
    ("tag_coupon", "Coupon Tag"),
    ("tag_double", "Double Tag"),
    ("tag_juggle", "Juggle Tag"),
    ("tag_d_six", "D6 Tag"),
    ("tag_top_up", "Top-up Tag"),
    ("tag_skip", "Speed Tag"),
    ("tag_orbital", "Orbital Tag"),
    ("tag_economy", "Economy Tag"),
];

pub const BOOSTERS: [(&str, &str); 32] = [
    ("p_arcana_normal_1", "Arcana Pack"),
    ("p_arcana_normal_2", "Arcana Pack"),
    ("p_arcana_normal_3", "Arcana Pack"),
    ("p_arcana_normal_4", "Arcana Pack"),
    ("p_arcana_jumbo_1", "Jumbo Arcana Pack"),
    ("p_arcana_jumbo_2", "Jumbo Arcana Pack"),
    ("p_arcana_mega_1", "Mega Arcana Pack"),
    ("p_arcana_mega_2", "Mega Arcana Pack"),
    ("p_celestial_normal_1", "Celestial Pack"),
    ("p_celestial_normal_2", "Celestial Pack"),
    ("p_celestial_normal_3", "Celestial Pack"),
    ("p_celestial_normal_4", "Celestial Pack"),
    ("p_celestial_jumbo_1", "Jumbo Celestial Pack"),
    ("p_celestial_jumbo_2", "Jumbo Celestial Pack"),
    ("p_celestial_mega_1", "Mega Celestial Pack"),
    ("p_celestial_mega_2", "Mega Celestial Pack"),
    ("p_standard_normal_1", "Standard Pack"),
    ("p_standard_normal_2", "Standard Pack"),
    ("p_standard_normal_3", "Standard Pack"),
    ("p_standard_normal_4", "Standard Pack"),
    ("p_standard_jumbo_1", "Jumbo Standard Pack"),
    ("p_standard_jumbo_2", "Jumbo Standard Pack"),
    ("p_standard_mega_1", "Mega Standard Pack"),
    ("p_standard_mega_2", "Mega Standard Pack"),
    ("p_buffoon_normal_1", "Buffoon Pack"),
    ("p_buffoon_normal_2", "Buffoon Pack"),
    ("p_buffoon_jumbo_1", "Jumbo Buffoon Pack"),
    ("p_buffoon_mega_1", "Mega Buffoon Pack"),
    ("p_spectral_normal_1", "Spectral Pack"),
    ("p_spectral_normal_2", "Spectral Pack"),
    ("p_spectral_jumbo_1", "Jumbo Spectral Pack"),
    ("p_spectral_mega_1", "Mega Spectral Pack"),
];

pub const ENHANCEMENTS: [(&str, &str); 8] = [
    ("m_bonus", "Bonus Card"),
    ("m_mult", "Mult Card"),
    ("m_wild", "Wild Card"),
    ("m_glass", "Glass Card"),
    ("m_steel", "Steel Card"),
    ("m_stone", "Stone Card"),
    ("m_gold", "Gold Card"),
    ("m_lucky", "Lucky Card"),
];

pub const EDITIONS: [(&str, &str); 5] = [
    ("e_base", "Base"),
    ("e_foil", "Foil"),
    ("e_holo", "Holographic"),
    ("e_polychrome", "Polychrome"),
    ("e_negative", "Negative"),
];

/// Seals: the stored value (no prefix) and the display name.
pub const SEALS: [(&str, &str); 4] = [
    ("Gold", "Gold Seal"),
    ("Red", "Red Seal"),
    ("Blue", "Blue Seal"),
    ("Purple", "Purple Seal"),
];

/// Card backs and placeholders that sit in the collection tables but have
/// no page of their own.
const PLACEHOLDERS: [&str; 5] = [
    "c_base",
    "b_challenge",
    "soul",
    "undiscovered_joker",
    "undiscovered_tarot",
];

fn joker(id: &str) -> Option<&'static (&'static str, u8, &'static str)> {
    JOKERS.iter().find(|(key, _, _)| *key == id)
}

fn lookup(list: &'static [(&'static str, &'static str)], id: &str) -> Option<&'static str> {
    list.iter()
        .find(|(key, _)| *key == id)
        .map(|(_, name)| *name)
}

pub fn joker_rarity(id: &str) -> Option<u8> {
    joker(id).map(|(_, rarity, _)| *rarity)
}

/// `tarot`, `planet` or `spectral` for a vanilla consumable.
pub fn consumable_set(id: &str) -> Option<&'static str> {
    if lookup(&TAROTS, id).is_some() {
        Some("tarot")
    } else if lookup(&PLANETS, id).is_some() {
        Some("planet")
    } else if lookup(&SPECTRALS, id).is_some() {
        Some("spectral")
    } else {
        None
    }
}

/// English display name of a vanilla item key: joker, consumable, voucher,
/// deck, blind, tag, booster, enhancement, edition, seal or challenge.
pub fn name(id: &str) -> Option<&'static str> {
    if let Some((_, _, name)) = joker(id) {
        return Some(name);
    }
    let lists: [&'static [(&'static str, &'static str)]; 13] = [
        &TAROTS,
        &PLANETS,
        &SPECTRALS,
        &VOUCHERS,
        &DECKS,
        &BLINDS,
        &TAGS,
        &BOOSTERS,
        &ENHANCEMENTS,
        &EDITIONS,
        &SEALS,
        &CHALLENGES,
        &STAKES,
    ];
    lists.into_iter().find_map(|list| lookup(list, id))
}

/// Whether a collection, usage or run key exists in the vanilla game. Mods
/// add keys of their own, so unknown keys mark a modded profile.
pub fn is_vanilla_key(key: &str) -> bool {
    (name(key).is_some() && lookup(&CHALLENGES, key).is_none() && lookup(&STAKES, key).is_none())
        || PLACEHOLDERS.contains(&key)
}

pub fn is_challenge(id: &str) -> bool {
    lookup(&CHALLENGES, id).is_some()
}

pub fn achievement_name(id: &str) -> Option<&'static str> {
    lookup(&ACHIEVEMENTS, id)
}

/// Steam's `BAL_07` to the game's achievement id.
pub fn achievement_for_steam(name: &str) -> Option<&'static str> {
    let number: usize = name.strip_prefix("BAL_")?.parse().ok()?;
    ACHIEVEMENTS.get(number.checked_sub(1)?).map(|(id, _)| *id)
}

/// A playing card key, `<suit>_<rank>` like `H_K`, to its name.
pub fn card_name(key: &str) -> Option<String> {
    let (suit, rank) = key.split_once('_')?;
    let suit = match suit {
        "H" => "Hearts",
        "C" => "Clubs",
        "D" => "Diamonds",
        "S" => "Spades",
        _ => return None,
    };
    let rank = match rank {
        "T" => "10",
        "J" => "Jack",
        "Q" => "Queen",
        "K" => "King",
        "A" => "Ace",
        digit @ ("2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => digit,
        _ => return None,
    };
    Some(format!("{rank} of {suit}"))
}

/// What a joker's `ability` number means, keyed by the flattened key the
/// document uses (`extra`, `extra.chips`, `x_mult` ...). Meanings follow the
/// wiki's joker descriptions; key names are the game's. "Current" marks a
/// value that changes during the run.
const JOKER_ABILITY: [(&str, &str, &str); 154] = [
    ("j_half", "extra.mult", "+Mult"),
    ("j_half", "extra.size", "Most cards in the played hand"),
    ("j_mime", "extra", "Retriggers of held-in-hand abilities"),
    ("j_credit_card", "extra", "Debt allowed ($)"),
    ("j_ceremonial", "mult", "Current +Mult"),
    ("j_banner", "extra", "+Chips per discard left"),
    (
        "j_mystic_summit",
        "extra.mult",
        "+Mult when no discards are left",
    ),
    (
        "j_mystic_summit",
        "extra.d_remaining",
        "Discards left that trigger it",
    ),
    ("j_marble", "extra", "Stone cards added per blind"),
    ("j_loyalty_card", "extra.Xmult", "xMult on every Nth hand"),
    ("j_loyalty_card", "extra.every", "Hands between triggers"),
    (
        "j_loyalty_card",
        "loyalty_remaining",
        "Current hands left until it triggers",
    ),
    (
        "j_8_ball",
        "extra",
        "Tarot chance per scored 8 is 1 in this",
    ),
    ("j_misprint", "extra.max", "Highest random +Mult"),
    ("j_misprint", "extra.min", "Lowest random +Mult"),
    ("j_dusk", "extra", "Retriggers on the final hand"),
    ("j_chaos", "extra", "Free rerolls per shop"),
    ("j_fibonacci", "extra", "+Mult per scored Ace, 2, 3, 5 or 8"),
    (
        "j_steel_joker",
        "extra",
        "xMult per Steel card in the full deck",
    ),
    (
        "j_steel_joker",
        "steel_tally",
        "Current Steel cards in the full deck",
    ),
    ("j_scary_face", "extra", "+Chips per scored face card"),
    ("j_abstract", "extra", "+Mult per Joker held"),
    (
        "j_delayed_grat",
        "extra",
        "$ per discard left when none were used",
    ),
    ("j_hack", "extra", "Retriggers of each played 2, 3, 4 or 5"),
    ("j_gros_michel", "extra.mult", "+Mult"),
    (
        "j_gros_michel",
        "extra.odds",
        "Chance of being destroyed per round is 1 in this",
    ),
    ("j_even_steven", "extra", "+Mult per scored even card"),
    ("j_odd_todd", "extra", "+Chips per scored odd card"),
    ("j_scholar", "extra.mult", "+Mult per scored Ace"),
    ("j_scholar", "extra.chips", "+Chips per scored Ace"),
    (
        "j_business",
        "extra",
        "Chance of $2 per scored face card is 1 in this",
    ),
    ("j_ride_the_bus", "mult", "Current +Mult"),
    (
        "j_ride_the_bus",
        "extra",
        "+Mult gained per hand without a scoring face card",
    ),
    (
        "j_space",
        "extra",
        "Chance to level up the hand is 1 in this",
    ),
    ("j_egg", "extra", "Sell value gained per round"),
    (
        "j_burglar",
        "extra",
        "Hands gained when a blind is selected",
    ),
    (
        "j_blackboard",
        "extra",
        "xMult when every held card is a Spade or Club",
    ),
    ("j_runner", "extra.chips", "Current +Chips"),
    (
        "j_runner",
        "extra.chip_mod",
        "+Chips gained per Straight played",
    ),
    ("j_ice_cream", "extra.chips", "Current +Chips"),
    (
        "j_ice_cream",
        "extra.chip_mod",
        "Chips lost per hand played",
    ),
    ("j_blue_joker", "extra", "+Chips per card left in the deck"),
    ("j_constellation", "x_mult", "Current xMult"),
    (
        "j_constellation",
        "extra",
        "xMult gained per Planet card used",
    ),
    (
        "j_hiker",
        "extra",
        "Chips added for good to each played card",
    ),
    (
        "j_faceless",
        "extra.dollars",
        "$ for discarding enough face cards at once",
    ),
    (
        "j_faceless",
        "extra.faces",
        "Face cards needed in one discard",
    ),
    ("j_green_joker", "mult", "Current +Mult"),
    (
        "j_green_joker",
        "extra.hand_add",
        "+Mult gained per hand played",
    ),
    (
        "j_green_joker",
        "extra.discard_sub",
        "Mult lost per discard",
    ),
    (
        "j_todo_list",
        "extra.dollars",
        "$ for playing the listed hand",
    ),
    ("j_cavendish", "extra.Xmult", "xMult"),
    (
        "j_cavendish",
        "extra.odds",
        "Chance of being destroyed per round is 1 in this",
    ),
    (
        "j_card_sharp",
        "extra.Xmult",
        "xMult when the hand type was already played this round",
    ),
    ("j_red_card", "mult", "Current +Mult"),
    (
        "j_red_card",
        "extra",
        "+Mult gained per booster pack skipped",
    ),
    ("j_madness", "x_mult", "Current xMult"),
    (
        "j_madness",
        "extra",
        "xMult gained per Small or Big Blind selected",
    ),
    ("j_square", "extra.chips", "Current +Chips"),
    (
        "j_square",
        "extra.chip_mod",
        "+Chips gained per hand of exactly 4 cards",
    ),
    ("j_riff_raff", "extra", "Common Jokers created per blind"),
    ("j_vampire", "x_mult", "Current xMult"),
    (
        "j_vampire",
        "extra",
        "xMult gained per scored enhanced card",
    ),
    ("j_hologram", "x_mult", "Current xMult"),
    (
        "j_hologram",
        "extra",
        "xMult gained per playing card added to the deck",
    ),
    (
        "j_vagabond",
        "extra",
        "Most money ($) at which a Tarot is created",
    ),
    ("j_baron", "extra", "xMult per King held in hand"),
    (
        "j_cloud_9",
        "extra",
        "$ per 9 in the full deck at end of round",
    ),
    ("j_cloud_9", "nine_tally", "Current 9s in the full deck"),
    ("j_rocket", "extra.dollars", "Current $ at end of round"),
    (
        "j_rocket",
        "extra.increase",
        "$ gained per Boss Blind beaten",
    ),
    ("j_obelisk", "x_mult", "Current xMult"),
    (
        "j_obelisk",
        "extra",
        "xMult gained per hand that is not the most played",
    ),
    (
        "j_photograph",
        "extra",
        "xMult for the first scored face card",
    ),
    (
        "j_gift",
        "extra",
        "Sell value added to every Joker and consumable per round",
    ),
    ("j_turtle_bean", "extra.h_size", "Current hand size bonus"),
    ("j_turtle_bean", "extra.h_mod", "Hand size lost per round"),
    (
        "j_erosion",
        "extra",
        "+Mult per card below the starting deck size",
    ),
    (
        "j_reserved_parking",
        "extra.dollars",
        "$ per face card held, by chance",
    ),
    (
        "j_reserved_parking",
        "extra.odds",
        "Chance per held face card is 1 in this",
    ),
    ("j_mail", "extra", "$ per discarded card of the chosen rank"),
    ("j_to_the_moon", "extra", "Extra interest ($) per $5 held"),
    (
        "j_hallucination",
        "extra",
        "Tarot chance per pack opened is 1 in this",
    ),
    ("j_fortune_teller", "extra", "+Mult per Tarot used this run"),
    ("j_stone", "extra", "+Chips per Stone card in the full deck"),
    (
        "j_stone",
        "stone_tally",
        "Current Stone cards in the full deck",
    ),
    ("j_golden", "extra", "$ at end of round"),
    ("j_lucky_cat", "x_mult", "Current xMult"),
    (
        "j_lucky_cat",
        "extra",
        "xMult gained per Lucky card trigger",
    ),
    ("j_baseball", "extra", "xMult per Uncommon Joker"),
    ("j_bull", "extra", "+Chips per $1 held"),
    (
        "j_trading",
        "extra",
        "$ for discarding a single card as the first discard",
    ),
    ("j_flash", "mult", "Current +Mult"),
    ("j_flash", "extra", "+Mult gained per reroll"),
    ("j_popcorn", "mult", "Current +Mult"),
    ("j_popcorn", "extra", "Mult lost per round"),
    ("j_trousers", "mult", "Current +Mult"),
    ("j_trousers", "extra", "+Mult gained per Two Pair played"),
    (
        "j_ancient",
        "extra",
        "xMult per scored card of the round's suit",
    ),
    ("j_ramen", "x_mult", "Current xMult"),
    ("j_ramen", "extra", "xMult lost per card discarded"),
    (
        "j_walkie_talkie",
        "extra.chips",
        "+Chips per scored 10 or 4",
    ),
    ("j_walkie_talkie", "extra.mult", "+Mult per scored 10 or 4"),
    (
        "j_selzer",
        "extra",
        "Current hands left with every card retriggered",
    ),
    ("j_castle", "extra.chips", "Current +Chips"),
    (
        "j_castle",
        "extra.chip_mod",
        "+Chips gained per discarded card of the round's suit",
    ),
    ("j_smiley", "extra", "+Mult per scored face card"),
    ("j_campfire", "x_mult", "Current xMult"),
    ("j_campfire", "extra", "xMult gained per card sold"),
    ("j_ticket", "extra", "$ per scored Gold card"),
    ("j_acrobat", "extra", "xMult on the final hand of the round"),
    (
        "j_sock_and_buskin",
        "extra",
        "Retriggers of each played face card",
    ),
    (
        "j_swashbuckler",
        "mult",
        "Current +Mult (sell value of the other Jokers)",
    ),
    ("j_troubadour", "extra.h_size", "Hand size bonus"),
    ("j_troubadour", "extra.h_plays", "Hands per round change"),
    ("j_throwback", "extra", "xMult per blind skipped this run"),
    (
        "j_hanging_chad",
        "extra",
        "Retriggers of the first scored card",
    ),
    ("j_rough_gem", "extra", "$ per scored Diamond"),
    (
        "j_bloodstone",
        "extra.Xmult",
        "xMult per scored Heart, by chance",
    ),
    (
        "j_bloodstone",
        "extra.odds",
        "Chance per scored Heart is 1 in this",
    ),
    ("j_arrowhead", "extra", "+Chips per scored Spade"),
    ("j_onyx_agate", "extra", "+Mult per scored Club"),
    ("j_glass", "x_mult", "Current xMult"),
    ("j_glass", "extra", "xMult gained per Glass card destroyed"),
    (
        "j_flower_pot",
        "extra",
        "xMult when the hand scores all four suits",
    ),
    ("j_wee", "extra.chips", "Current +Chips"),
    ("j_wee", "extra.chip_mod", "+Chips gained per scored 2"),
    (
        "j_idol",
        "extra",
        "xMult per scored card of the chosen rank and suit",
    ),
    (
        "j_seeing_double",
        "extra",
        "xMult when a Club and another suit score",
    ),
    (
        "j_matador",
        "extra",
        "$ when the Boss Blind's ability triggers",
    ),
    ("j_hit_the_road", "x_mult", "Current xMult"),
    (
        "j_hit_the_road",
        "extra",
        "xMult gained per Jack discarded this round",
    ),
    ("j_duo", "x_mult", "xMult when the hand contains a Pair"),
    (
        "j_trio",
        "x_mult",
        "xMult when the hand contains Three of a Kind",
    ),
    (
        "j_family",
        "x_mult",
        "xMult when the hand contains Four of a Kind",
    ),
    (
        "j_order",
        "x_mult",
        "xMult when the hand contains a Straight",
    ),
    ("j_tribe", "x_mult", "xMult when the hand contains a Flush"),
    ("j_stuntman", "extra.chip_mod", "+Chips"),
    ("j_stuntman", "extra.h_size", "Hand size lost"),
    (
        "j_invisible",
        "extra",
        "Rounds to hold before selling copies a Joker",
    ),
    ("j_invisible", "invis_rounds", "Current rounds held"),
    (
        "j_satellite",
        "extra",
        "$ per unique Planet card used this run",
    ),
    ("j_shoot_the_moon", "extra", "+Mult per Queen held in hand"),
    (
        "j_drivers_license",
        "extra",
        "xMult with 16 or more enhanced cards in the full deck",
    ),
    (
        "j_drivers_license",
        "driver_tally",
        "Current enhanced cards in the full deck",
    ),
    ("j_bootstraps", "extra.mult", "+Mult per step of money held"),
    ("j_bootstraps", "extra.dollars", "$ per step"),
    ("j_caino", "caino_xmult", "Current xMult"),
    ("j_caino", "extra", "xMult gained per face card destroyed"),
    ("j_triboulet", "extra", "xMult per scored King or Queen"),
    ("j_yorick", "extra.xmult", "Current xMult"),
    (
        "j_yorick",
        "extra.discards",
        "Cards to discard per xMult gain",
    ),
    (
        "j_yorick",
        "yorick_discards",
        "Current cards left to discard before the next gain",
    ),
    (
        "j_stencil",
        "x_mult",
        "Current xMult (one per empty Joker slot)",
    ),
];

/// Meanings shared by every joker that carries the key.
const COMMON_ABILITY: [(&str, &str); 9] = [
    ("mult", "+Mult"),
    ("x_mult", "xMult"),
    ("t_mult", "+Mult when the hand contains its hand type"),
    ("t_chips", "+Chips when the hand contains its hand type"),
    ("h_size", "Hand size change"),
    ("d_size", "Discards per round change"),
    ("extra_value", "Sell value added"),
    ("extra.s_mult", "+Mult per scored card of its suit"),
    ("extra.odds", "Chance is 1 in this"),
];

/// The meaning of a joker's `ability` key, when known.
pub fn ability_meaning(joker: &str, key: &str) -> Option<&'static str> {
    if !joker.starts_with("j_") {
        return None;
    }
    JOKER_ABILITY
        .iter()
        .find(|(id, ability, _)| *id == joker && *ability == key)
        .map(|(_, _, meaning)| *meaning)
        .or_else(|| lookup(&COMMON_ABILITY, key))
}
