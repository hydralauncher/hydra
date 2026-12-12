//! The characters' progress: who the Knight met, what they said, where they
//! went. One block per character, each field one PlayerData key (named in the
//! field's description). Blocks share the shape Silksong's use: `met` first,
//! then `killed`, `state` and the character's own steps.
//!
//! Which key belongs to which character, and the order of each one's stops:
//! betorzdev/hallownest-calculator `js/people.js` (MIT) and the NPC panels of
//! SirCabby/HKCabbyCodes `NpcFlagPatch.cs` (no license; only the grouping, a
//! fact, is used). Key names and types: ShootMe/LiveSplit.HollowKnight
//! `PlayerData/V1512459.txt` (MIT).

use serde::Serialize;

use super::Pd;

/// One block: a struct with one field per PlayerData key and its reader.
/// Each field's description names its key.
macro_rules! npc {
    (
        $(#[$meta:meta])*
        $name:ident {
            $(
                $(#[$fmeta:meta])*
                $field:ident: $ty:ty = $read:ident($key:literal),
            )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Serialize)]
        #[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
        #[serde(rename_all = "camelCase")]
        pub struct $name {
            $(
                $(#[$fmeta])*
                #[doc = concat!("`", $key, "`.")]
                pub $field: $ty,
            )*
        }

        impl $name {
            fn read(pd: &Pd) -> Self {
                Self {
                    $($field: pd.$read($key),)*
                }
            }
        }
    };
}

npc! {
    /// Elderbug, in Dirtmouth.
    Elderbug {
        met: bool = flag("metElderbug"),
        /// Conversations had (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        talks: i64 = int("elderbug"),
        reintroduced: bool = flag("elderbugReintro"),
        /// Which part of his history he has told (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        history_stage: i64 = int("elderbugHistory"),
        history1: bool = flag("elderbugHistory1"),
        history2: bool = flag("elderbugHistory2"),
        history3: bool = flag("elderbugHistory3"),
        /// He called out to the Knight on the first visit.
        first_call: bool = flag("elderbugFirstCall"),
        requested_flower: bool = flag("elderbugRequestedFlower"),
        spoke_of_sly: bool = flag("elderbugSpeechSly"),
        spoke_of_station: bool = flag("elderbugSpeechStation"),
        spoke_of_egg_temple: bool = flag("elderbugSpeechEggTemple"),
        spoke_of_map_shop: bool = flag("elderbugSpeechMapShop"),
        spoke_of_bretta: bool = flag("elderbugSpeechBretta"),
        spoke_of_jiji: bool = flag("elderbugSpeechJiji"),
        spoke_of_mines_lift: bool = flag("elderbugSpeechMinesLift"),
        spoke_of_kings_pass: bool = flag("elderbugSpeechKingsPass"),
        spoke_of_infected_crossroads: bool = flag("elderbugSpeechInfectedCrossroads"),
        spoke_of_final_boss_door: bool = flag("elderbugSpeechFinalBossDoor"),
        bretta_left_convo: bool = flag("elderbugBrettaLeft"),
        grimm_convo: bool = flag("elderbugConvoGrimm"),
        troupe_left_convo: bool = flag("elderbugTroupeLeftConvo"),
        nymm_convo: bool = flag("elderbugNymmConvo"),
    }
}

npc! {
    /// Sly, the shopkeeper.
    Sly {
        /// Met in his Dirtmouth shop.
        met: bool = flag("metSlyShop"),
        /// Freed from the Crossroads hut.
        rescued: bool = flag("slyRescued"),
        nail_art_convo: bool = flag("slyConvoNailArt"),
        mapper_convo: bool = flag("slyConvoMapper"),
        nail_honed_convo: bool = flag("slyConvoNailHoned"),
        grimm_convo: bool = flag("slyConvoGrimm"),
        nymm_convo: bool = flag("slyNymmConvo"),
        /// He gave the Knight Nailmaster's Glory (it goes with
        /// `gotCharm_26` in every corpus slot).
        gave_charm: bool = flag("gotSlyCharm"),
    }
}

npc! {
    /// Iselda, the map shop.
    Iselda {
        met: bool = flag("metIselda"),
        shop_opened: bool = flag("openedMapperShop"),
        first_convo: bool = flag("iseldaConvo1"),
        cornifer_home_convo: bool = flag("iseldaCorniferHomeConvo"),
        grimm_convo: bool = flag("iseldaConvoGrimm"),
        nymm_convo: bool = flag("iseldaNymmConvo"),
    }
}

/// Cornifer, the cartographer: the areas where the Knight found him and the
/// ones he has moved on from.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Cornifer {
    /// `metCornifer`.
    pub met: bool,
    /// `corniferIntroduced`.
    pub introduced: bool,
    /// `corniferAtHome`: every map bought; he is back in Dirtmouth.
    pub at_home: bool,
    /// `cornifer`: conversations had (sanity bound).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
    pub talks: i64,
    /// `corn_<area>Encountered`.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12), extend("items" = {"enum": ["forgotten_crossroads", "greenpath", "fog_canyon", "fungal_wastes", "city_of_tears", "royal_waterways", "crystal_peak", "howling_cliffs", "deepnest", "kingdoms_edge", "queens_gardens", "ancient_basin"]})))]
    pub encountered: Vec<&'static str>,
    /// `corn_<area>Left`: he finished his map there and left.
    #[cfg_attr(feature = "schemas", schemars(length(max = 12), extend("items" = {"enum": ["forgotten_crossroads", "greenpath", "fog_canyon", "fungal_wastes", "city_of_tears", "royal_waterways", "crystal_peak", "howling_cliffs", "deepnest", "kingdoms_edge", "queens_gardens", "ancient_basin"]})))]
    pub left: Vec<&'static str>,
    /// `corn_deepnestMet1`.
    pub deepnest_met1: bool,
    /// `corn_deepnestMet2`.
    pub deepnest_met2: bool,
}

const CORNIFER_AREAS: [(&str, &str); 12] = [
    ("forgotten_crossroads", "crossroads"),
    ("greenpath", "greenpath"),
    ("fog_canyon", "fogCanyon"),
    ("fungal_wastes", "fungalWastes"),
    ("city_of_tears", "city"),
    ("royal_waterways", "waterways"),
    ("crystal_peak", "mines"),
    ("howling_cliffs", "cliffs"),
    ("deepnest", "deepnest"),
    ("kingdoms_edge", "outskirts"),
    ("queens_gardens", "royalGardens"),
    ("ancient_basin", "abyss"),
];

impl Cornifer {
    fn read(pd: &Pd) -> Self {
        let areas = |suffix: &str| {
            CORNIFER_AREAS
                .iter()
                .filter(|(_, key)| pd.flag(&format!("corn_{key}{suffix}")))
                .map(|(id, _)| *id)
                .collect()
        };
        Self {
            met: pd.flag("metCornifer"),
            introduced: pd.flag("corniferIntroduced"),
            at_home: pd.flag("corniferAtHome"),
            talks: pd.int("cornifer"),
            encountered: areas("Encountered"),
            left: areas("Left"),
            deepnest_met1: pd.flag("corn_deepnestMet1"),
            deepnest_met2: pd.flag("corn_deepnestMet2"),
        }
    }
}

npc! {
    /// Quirrel, in the order of his stops.
    Quirrel {
        met: bool = flag("metQuirrel"),
        /// Conversations in the Temple of the Black Egg (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        egg_temple_talks: i64 = int("quirrelEggTemple"),
        left_egg_temple: bool = flag("quirrelLeftEggTemple"),
        /// Conversations at the Lake of Unn shrine (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        slug_shrine_talks: i64 = int("quirrelSlugShrine"),
        left_station: bool = flag("quirrelLeftStation"),
        mantis_encountered: bool = flag("quirrelMantisEncountered"),
        city_encountered: bool = flag("quirrelCityEncountered"),
        /// Conversations in the City of Tears (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        city_talks: i64 = int("quirrelRuins"),
        city_left: bool = flag("quirrelCityLeft"),
        mines_encountered: bool = flag("quirrelMinesEncountered"),
        /// Conversations in Crystal Peak (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        mines_talks: i64 = int("quirrelMines"),
        mines_left: bool = flag("quirrelMinesLeft"),
        spa_ready: bool = flag("quirrelSpaReady"),
        spa_encountered: bool = flag("quirrelSpaEncountered"),
        archive_encountered: bool = flag("quirrelArchiveEncountered"),
        saw_wounded: bool = flag("sawWoundedQuirrel"),
        /// Met at Blue Lake at the end of his story.
        epilogue_completed: bool = flag("quirrelEpilogueCompleted"),
    }
}

npc! {
    /// Hornet's meetings outside her two fights (those are in `bosses`).
    Hornet {
        encountered: bool = flag("encounteredHornet"),
        /// Seen in Greenpath room `Fungus1_19` before her first fight
        /// (meaning taken from the name).
        greenpath_sighting: bool = flag("hornet_f19"),
        /// Greenpath meeting step (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        greenpath_stage: i64 = int("hornetGreenpath"),
        /// Fungal Wastes meeting step (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        fungal_stage: i64 = int("hornetFung"),
        fountain_encounter: bool = flag("hornetFountainEncounter"),
        city_bridge_ready: bool = flag("hornetCityBridge_ready"),
        city_bridge_completed: bool = flag("hornetCityBridge_completed"),
        den_encounter: bool = flag("hornetDenEncounter"),
        abyss_encounter: bool = flag("hornetAbyssEncounter"),
        /// She saved the Knight in the Beast's Den.
        saved_knight: bool = flag("savedByHornet"),
    }
}

npc! {
    /// Bretta.
    Bretta {
        rescued: bool = flag("brettaRescued"),
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        state: i64 = int("brettaState"),
        /// Where she sits in her house (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        position: i64 = int("brettaPosition"),
        seen_bench: bool = flag("brettaSeenBench"),
        seen_bench_diary: bool = flag("brettaSeenBenchDiary"),
        seen_bed: bool = flag("brettaSeenBed"),
        seen_bed_diary: bool = flag("brettaSeenBedDiary"),
        left_town: bool = flag("brettaLeftTown"),
    }
}

npc! {
    /// Zote the Mighty.
    Zote {
        /// Saved from the Vengefly King.
        rescued_vengefly: bool = flag("zoteRescuedBuzzer"),
        /// Conversations had (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        talks: i64 = int("zote"),
        /// Conversations in Dirtmouth (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        town_talks: i64 = int("zoteTownConvo"),
        spoke_city: bool = flag("zoteSpokenCity"),
        left_city: bool = flag("zoteLeftCity"),
        trapped_deepnest: bool = flag("zoteTrappedDeepnest"),
        rescued_deepnest: bool = flag("zoteRescuedDeepnest"),
        spoke_colosseum: bool = flag("zoteSpokenColosseum"),
        /// Beaten in the Trial of the Warrior.
        defeated: bool = flag("zoteDefeated"),
        killed: bool = flag("zoteDead"),
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        death_position: i64 = int("zoteDeathPos"),
        /// The next of his 57 precepts (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        precept: i64 = int("zotePrecept"),
        statue_wall_broken: bool = flag("zoteStatueWallBroken"),
    }
}

npc! {
    /// Cloth.
    Cloth {
        met: bool = flag("metCloth"),
        entered_tram_room: bool = flag("clothEnteredTramRoom"),
        encountered_queens_gardens: bool = flag("clothEncounteredQueensGarden"),
        /// The Traitor Lord fight with her ended with her alive.
        saved: bool = flag("savedCloth"),
        killed: bool = flag("clothKilled"),
        in_town: bool = flag("clothInTown"),
        left_town: bool = flag("clothLeftTown"),
        ghost_spoken: bool = flag("clothGhostSpoken"),
    }
}

npc! {
    /// Tiso.
    Tiso {
        encountered_town: bool = flag("tisoEncounteredTown"),
        encountered_bench: bool = flag("tisoEncounteredBench"),
        encountered_lake: bool = flag("tisoEncounteredLake"),
        encountered_colosseum: bool = flag("tisoEncounteredColosseum"),
        killed: bool = flag("tisoDead"),
        shield_convo: bool = flag("tisoShieldConvo"),
    }
}

npc! {
    /// Bardoon, the great caterpillar in Kingdom's Edge.
    Bardoon {
        met: bool = flag("bigCatMeet"),
        hit_tail: bool = flag("bigCatHitTail"),
        hit_tail_convo: bool = flag("bigCatHitTailConvo"),
        talk1: bool = flag("bigCatTalk1"),
        talk2: bool = flag("bigCatTalk2"),
        talk3: bool = flag("bigCatTalk3"),
        kings_brand_convo: bool = flag("bigCatKingsBrandConvo"),
        shade_convo: bool = flag("bigCatShadeConvo"),
    }
}

npc! {
    /// Millibelle, the banker (the account itself is in `geo.bank`).
    Millibelle {
        met: bool = flag("metBanker"),
        declined: bool = flag("bankerDeclined"),
        theft_check: bool = flag("bankerTheftCheck"),
        /// Found again in the Pleasure House.
        met_at_spa: bool = flag("bankerSpaMet"),
    }
}

npc! {
    /// Relic Seeker Lemm (`marm*` keys are his).
    Lemm {
        met: bool = flag("metRelicDealer"),
        met_in_shop: bool = flag("metRelicDealerShop"),
        outside: bool = flag("marmOutside"),
        outside_convo: bool = flag("marmOutsideConvo"),
        convo1: bool = flag("marmConvo1"),
        convo2: bool = flag("marmConvo2"),
        convo3: bool = flag("marmConvo3"),
        nailsmith_convo: bool = flag("marmConvoNailsmith"),
    }
}

npc! {
    /// Salubra, the charm seller (her blessing is in `charms`).
    Salubra {
        met: bool = flag("metCharmSlug"),
        combo_convo: bool = flag("salubraConvoCombo"),
        overcharm_convo: bool = flag("salubraConvoOvercharm"),
        truth_convo: bool = flag("salubraConvoTruth"),
    }
}

npc! {
    /// Jiji the Confessor.
    Jiji {
        met: bool = flag("jijiMet"),
        door_unlocked: bool = flag("jijiDoorUnlocked"),
        shade_offered: bool = flag("jijiShadeOffered"),
        shade_charm_convo: bool = flag("jijiShadeCharmConvo"),
        grimm_convo: bool = flag("jijiGrimmConvo"),
    }
}

npc! {
    /// Steel Soul Jinn.
    Jinn {
        met: bool = flag("metJinn"),
        /// Rancid eggs sold to her (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
        eggs_sold: i64 = int("jinnEggsSold"),
        convo1: bool = flag("jinnConvo1"),
        convo2: bool = flag("jinnConvo2"),
        convo3: bool = flag("jinnConvo3"),
        kings_brand_convo: bool = flag("jinnConvoKingBrand"),
        shade_charm_convo: bool = flag("jinnConvoShadeCharm"),
    }
}

npc! {
    /// Tuk, who sells rancid eggs.
    Tuk {
        met: bool = flag("tukMet"),
        /// Geo per egg (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 9999)))]
        egg_price: i64 = int("tukEggPrice"),
        dung_egg: bool = flag("tukDungEgg"),
    }
}

npc! {
    /// The Leg Eater, who sells the fragile charms.
    LegEater {
        met: bool = flag("metLegEater"),
        paid: bool = flag("paidLegEater"),
        convo1: bool = flag("legEaterConvo1"),
        convo2: bool = flag("legEaterConvo2"),
        convo3: bool = flag("legEaterConvo3"),
        broken_convo: bool = flag("legEaterBrokenConvo"),
        dung_convo: bool = flag("legEaterDungConvo"),
        infected_crossroads_convo: bool = flag("legEaterInfectedCrossroadConvo"),
        bought_convo: bool = flag("legEaterBoughtConvo"),
        gold_convo: bool = flag("legEaterGoldConvo"),
        left: bool = flag("legEaterLeft"),
    }
}

npc! {
    /// The Snail Shaman.
    SnailShaman {
        /// Conversations had (sanity bound).
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        talks: i64 = int("shaman"),
        scream_convo: bool = flag("shamanScreamConvo"),
        quake_convo: bool = flag("shamanQuakeConvo"),
        fireball2_convo: bool = flag("shamanFireball2Convo"),
        scream2_convo: bool = flag("shamanScream2Convo"),
        quake2_convo: bool = flag("shamanQuake2Convo"),
    }
}

npc! {
    /// Myla, the miner in the Crossroads.
    Myla {
        met: bool = flag("metMiner"),
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        state: i64 = int("miner"),
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        early_state: i64 = int("minerEarly"),
    }
}

npc! {
    /// Willoh, in the Fungal Wastes.
    Willoh {
        met: bool = flag("metGiraffe"),
    }
}

npc! {
    /// The Seer (her rewards are in `essence`).
    Seer {
        met: bool = flag("metMoth"),
        ignored: bool = flag("ignoredMoth"),
    }
}

npc! {
    /// The Nailsmith.
    Nailsmith {
        met: bool = flag("metNailsmith"),
        /// Met again on the City of Tears cliff.
        at_cliff: bool = flag("nailsmithCliff"),
        killed: bool = flag("nailsmithKilled"),
        spared: bool = flag("nailsmithSpared"),
        kill_speech: bool = flag("nailsmithKillSpeech"),
        /// Moved in with Sheo.
        with_sheo: bool = flag("nailsmithSheo"),
        art_convo: bool = flag("nailsmithConvoArt"),
        corpse_appeared: bool = flag("nailsmithCorpseAppeared"),
    }
}

npc! {
    /// Nailmaster Mato.
    Mato {
        met: bool = flag("metNailmasterMato"),
        sheo_convo: bool = flag("matoConvoSheo"),
        oro_convo: bool = flag("matoConvoOro"),
        sly_convo: bool = flag("matoConvoSly"),
    }
}

npc! {
    /// Nailmaster Sheo.
    Sheo {
        met: bool = flag("metNailmasterSheo"),
        mato_convo: bool = flag("sheoConvoMato"),
        oro_convo: bool = flag("sheoConvoOro"),
        sly_convo: bool = flag("sheoConvoSly"),
        nailsmith_convo: bool = flag("sheoConvoNailsmith"),
    }
}

npc! {
    /// Nailmaster Oro.
    Oro {
        met: bool = flag("metNailmasterOro"),
        mato_convo: bool = flag("oroConvoMato"),
        sheo_convo: bool = flag("oroConvoSheo"),
        sly_convo: bool = flag("oroConvoSly"),
    }
}

npc! {
    /// The Hunter, in Greenpath.
    Hunter {
        met: bool = flag("metHunter"),
        roared: bool = flag("hunterRoared"),
        reward_offered: bool = flag("hunterRewardOffered"),
        marks_offered: bool = flag("huntersMarkOffered"),
    }
}

npc! {
    /// Emilitia, in the City of Tears.
    Emilitia {
        met: bool = flag("metEmilitia"),
        kings_brand_convo: bool = flag("emilitiaKingsBrandConvo"),
    }
}

npc! {
    /// The Moss Prophet.
    MossProphet {
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        state: i64 = int("mossCultist"),
    }
}

npc! {
    /// The Mask Maker, in Deepnest.
    MaskMaker {
        met: bool = flag("maskmakerMet"),
        convo1: bool = flag("maskmakerConvo1"),
        convo2: bool = flag("maskmakerConvo2"),
        unmasked1: bool = flag("maskmakerUnmasked1"),
        unmasked2: bool = flag("maskmakerUnmasked2"),
        shadow_dash_convo: bool = flag("maskmakerShadowDash"),
        kings_brand_convo: bool = flag("maskmakerKingsBrand"),
    }
}

npc! {
    /// Ogrim, the Dung Defender (his fight is in `bosses`).
    DungDefender {
        encounter_ready: bool = flag("dungDefenderEncounterReady"),
        convo1: bool = flag("dungDefenderConvo1"),
        convo2: bool = flag("dungDefenderConvo2"),
        convo3: bool = flag("dungDefenderConvo3"),
        charm_convo: bool = flag("dungDefenderCharmConvo"),
        isma_convo: bool = flag("dungDefenderIsmaConvo"),
        sleeping: bool = flag("dungDefenderSleeping"),
        awoken: bool = flag("dungDefenderAwoken"),
        awake_convo: bool = flag("dungDefenderAwakeConvo"),
        left: bool = flag("dungDefenderLeft"),
        wall_broken: bool = flag("dungDefenderWallBroken"),
    }
}

npc! {
    /// The Midwife, in Deepnest.
    Midwife {
        met: bool = flag("midwifeMet"),
        convo1: bool = flag("midwifeConvo1"),
        convo2: bool = flag("midwifeConvo2"),
        weaverling_convo: bool = flag("midwifeWeaverlingConvo"),
    }
}

npc! {
    /// The White Lady, in the Queen's Gardens.
    WhiteLady {
        met: bool = flag("metQueen"),
        talk1: bool = flag("queenTalk1"),
        talk2: bool = flag("queenTalk2"),
        talk_extra: bool = flag("queenTalkExtra"),
        dung1: bool = flag("queenDung1"),
        dung2: bool = flag("queenDung2"),
        hornet_convo: bool = flag("queenHornet"),
        grimm_convo1: bool = flag("queenConvo_grimm1"),
        grimm_convo2: bool = flag("queenConvo_grimm2"),
    }
}

npc! {
    /// The Grey Mourner (the flower quest is in `delicateFlower`).
    GreyMourner {
        met: bool = flag("metXun"),
        failed_convo1: bool = flag("xunFailedConvo1"),
        failed_convo2: bool = flag("xunFailedConvo2"),
    }
}

npc! {
    /// The Mender Bug.
    MenderBug {
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        state: i64 = int("menderState"),
        sign_broken: bool = flag("menderSignBroken"),
        door_opened: bool = flag("menderDoorOpened"),
        has_key: bool = flag("hasMenderKey"),
    }
}

npc! {
    /// The Last Stag.
    Stag {
        met: bool = flag("metStag"),
        tram_convo: bool = flag("stagConvoTram"),
        tiso_convo: bool = flag("stagConvoTiso"),
        remember1: bool = flag("stagRemember1"),
        remember2: bool = flag("stagRemember2"),
        remember3: bool = flag("stagRemember3"),
        egg_inspected: bool = flag("stagEggInspected"),
        hope_convo: bool = flag("stagHopeConvo"),
    }
}

npc! {
    /// The Grubfather (the rewards are in `grubs`).
    Grubfather {
        /// He grew fat: set with the last grub reward (it goes with
        /// `finalGrubRewardCollected` in every corpus slot).
        fat: bool = flag("fatGrubKing"),
    }
}

npc! {
    /// The Little Fool, at the Colosseum.
    LittleFool {
        met: bool = flag("littleFoolMet"),
    }
}

npc! {
    /// Troupe Master Grimm, as a character (the ritual is in `grimmTroupe`).
    Grimm {
        met: bool = flag("metGrimm"),
        fought: bool = flag("foughtGrimm"),
    }
}

npc! {
    /// Brumm.
    Brumm {
        met: bool = flag("metBrum"),
        broke_brazier: bool = flag("brummBrokeBrazier"),
    }
}

npc! {
    /// Divine, who takes the fragile charms.
    Divine {
        met: bool = flag("metDivine"),
        final_convo: bool = flag("divineFinalConvo"),
        /// Sanity bound.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 99)))]
        eaten_convos: i64 = int("divineEatenConvos"),
        gave_fragile_heart: bool = flag("gaveFragileHeart"),
        gave_fragile_greed: bool = flag("gaveFragileGreed"),
        gave_fragile_strength: bool = flag("gaveFragileStrength"),
        /// She gave the charm back, unbreakable.
        returned_fragile_heart: bool = flag("pooedFragileHeart"),
        returned_fragile_greed: bool = flag("pooedFragileGreed"),
        returned_fragile_strength: bool = flag("pooedFragileStrength"),
    }
}

npc! {
    /// Nymm, after the troupe leaves.
    Nymm {
        in_town: bool = flag("nymmInTown"),
        spoken: bool = flag("nymmSpoken"),
        charm_convo: bool = flag("nymmCharmConvo"),
        final_convo: bool = flag("nymmFinalConvo"),
        missed_egg_open: bool = flag("nymmMissedEggOpen"),
    }
}

npc! {
    /// The Godseeker (Godhome's own progress is in `godhome`).
    Godseeker {
        spoken_awake: bool = flag("godseekerSpokenAwake"),
        /// Sanity bound; -1 before she is seen.
        #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99)))]
        waterways_seen_state: i64 = int("godseekerWaterwaysSeenState"),
        waterways_spoken1: bool = flag("godseekerWaterwaysSpoken1"),
        waterways_spoken2: bool = flag("godseekerWaterwaysSpoken2"),
        waterways_spoken3: bool = flag("godseekerWaterwaysSpoken3"),
    }
}

npc! {
    /// The scared Fluke Hermit, in the Royal Waterways.
    FlukeHermit {
        encountered: bool = flag("scaredFlukeHermitEncountered"),
        returned: bool = flag("scaredFlukeHermitReturned"),
    }
}

npc! {
    /// Mister Mushroom.
    MrMushroom {
        /// 1 before the first meeting, 8 after all seven.
        #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 8)))]
        state: i64 = int("mrMushroomState"),
    }
}

/// Every character block.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Npcs {
    pub elderbug: Elderbug,
    pub sly: Sly,
    pub iselda: Iselda,
    pub cornifer: Cornifer,
    pub quirrel: Quirrel,
    pub hornet: Hornet,
    pub bretta: Bretta,
    pub zote: Zote,
    pub cloth: Cloth,
    pub tiso: Tiso,
    pub bardoon: Bardoon,
    pub millibelle: Millibelle,
    pub lemm: Lemm,
    pub salubra: Salubra,
    pub jiji: Jiji,
    pub jinn: Jinn,
    pub tuk: Tuk,
    pub leg_eater: LegEater,
    pub snail_shaman: SnailShaman,
    pub myla: Myla,
    pub willoh: Willoh,
    pub seer: Seer,
    pub nailsmith: Nailsmith,
    pub mato: Mato,
    pub sheo: Sheo,
    pub oro: Oro,
    pub hunter: Hunter,
    pub emilitia: Emilitia,
    pub moss_prophet: MossProphet,
    pub mask_maker: MaskMaker,
    pub dung_defender: DungDefender,
    pub midwife: Midwife,
    pub white_lady: WhiteLady,
    pub grey_mourner: GreyMourner,
    pub mender_bug: MenderBug,
    pub stag: Stag,
    pub grubfather: Grubfather,
    pub little_fool: LittleFool,
    pub grimm: Grimm,
    pub brumm: Brumm,
    pub divine: Divine,
    pub nymm: Nymm,
    pub godseeker: Godseeker,
    pub fluke_hermit: FlukeHermit,
    pub mr_mushroom: MrMushroom,
}

pub(super) fn read(pd: &Pd) -> Npcs {
    Npcs {
        elderbug: Elderbug::read(pd),
        sly: Sly::read(pd),
        iselda: Iselda::read(pd),
        cornifer: Cornifer::read(pd),
        quirrel: Quirrel::read(pd),
        hornet: Hornet::read(pd),
        bretta: Bretta::read(pd),
        zote: Zote::read(pd),
        cloth: Cloth::read(pd),
        tiso: Tiso::read(pd),
        bardoon: Bardoon::read(pd),
        millibelle: Millibelle::read(pd),
        lemm: Lemm::read(pd),
        salubra: Salubra::read(pd),
        jiji: Jiji::read(pd),
        jinn: Jinn::read(pd),
        tuk: Tuk::read(pd),
        leg_eater: LegEater::read(pd),
        snail_shaman: SnailShaman::read(pd),
        myla: Myla::read(pd),
        willoh: Willoh::read(pd),
        seer: Seer::read(pd),
        nailsmith: Nailsmith::read(pd),
        mato: Mato::read(pd),
        sheo: Sheo::read(pd),
        oro: Oro::read(pd),
        hunter: Hunter::read(pd),
        emilitia: Emilitia::read(pd),
        moss_prophet: MossProphet::read(pd),
        mask_maker: MaskMaker::read(pd),
        dung_defender: DungDefender::read(pd),
        midwife: Midwife::read(pd),
        white_lady: WhiteLady::read(pd),
        grey_mourner: GreyMourner::read(pd),
        mender_bug: MenderBug::read(pd),
        stag: Stag::read(pd),
        grubfather: Grubfather::read(pd),
        little_fool: LittleFool::read(pd),
        grimm: Grimm::read(pd),
        brumm: Brumm::read(pd),
        divine: Divine::read(pd),
        nymm: Nymm::read(pd),
        godseeker: Godseeker::read(pd),
        fluke_hermit: FlukeHermit::read(pd),
        mr_mushroom: MrMushroom::read(pd),
    }
}
