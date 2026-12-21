use super::container::Blocks;
use super::document::{
    ActivityCount, Award, AwardCategory, ChallengeBattle, Confidant, Current, Date, DiaryDay,
    Difficulty, Equipment, Item, ItemCategory, MAX_ABILITIES, MAX_AWARD_PROGRESS, MAX_AWARDS,
    MAX_BOOKS, MAX_CHALLENGES, MAX_CONFIDANT_RANK, MAX_CONFIDANTS, MAX_DAY, MAX_DAY_ACTIVITIES,
    MAX_ENEMIES, MAX_EXPERIENCE, MAX_LEVEL, MAX_MEDALS, MAX_MONEY, MAX_PARTY, MAX_PLACES,
    MAX_PLAY_TIME_SECONDS, MAX_REQUESTS, MAX_SCORE, MAX_TEXT, MAX_VISITS, Member, Named,
    PERSONA_SIZE, PartyMember, Persona, PlaceVisit, Requests, Roster, SocialStat, SocialStatKind,
    ThievesDen, TimeOfDay, Vitals, Weekday, category_item, compendium, inventory, persona_entry,
    social_stat, stock,
};
use super::records;
use super::tables;
use crate::bytes::{u16_le, u32_le};
use crate::games::atlus::{clean_text, lookup, lookup_u8};

const UNIT_BLOCK: u32 = 0x10001;
const FORMATION_BLOCK: u32 = 0x10011;
const INVENTORY_BLOCK: u32 = 0x10012;
const MONEY_BLOCK: u32 = 0x10013;
const COMPENDIUM_BLOCK: u32 = 0x10016;
const CALENDAR_BLOCK: u32 = 0x10018;
const CONFIDANT_BLOCK: u32 = 0x1001a;
const NAME_BLOCK: u32 = 0x1001c;
const SOCIAL_BLOCK: u32 = 0x1001d;
const PLAY_TIME_BLOCK: u32 = 0x10021;
const ANALYSIS_BLOCK: u32 = 0x10017;
const COUNTER_BLOCK: u32 = 0x10015;
const REQUEST_BLOCK: u32 = 0x1001b;
const MEMENTOS_BLOCK: u32 = 0x10023;
const BOOK_BLOCK: u32 = 0x10024;
const DIARY_BLOCK: u32 = 0x1002e;
const FIELD_LOG_BLOCK: u32 = 0x30002;
const FIELD_LOG_SLOTS: usize = 64;
const FIELD_LOG_SIZE: usize = 8;
const DIARY_DAYS: usize = 365;
const CHALLENGE_BLOCK: u32 = 0x10034;
const POINTS_BLOCK: u32 = 0x60002;
const AWARD_BLOCK: u32 = 0x60006;

const REQUEST_SLOTS: usize = 100;
const REQUEST_SIZE: usize = 8;
const REQUEST_DONE: u8 = 5;
const MEMENTOS_PATH_SLOTS: usize = 10;
const MEMENTOS_UNLOCKED: u16 = 0x100;
const BOOK_FINISHED: usize = 0x200;
const BOOK_SLOTS: usize = 128;
const ANALYSIS_BITS: usize = 11;
const ENEMY_SLOTS: usize = 783;
const CHALLENGE_SIZE: usize = 8;
const CHALLENGE_REWARDS: u16 = 0b111;
const AWARD_COMPLETED: usize = 0x2580;

const UNIT_HP: usize = 0x0c;
const UNIT_SP: usize = 0x10;
const UNIT_LEVEL: usize = 0x18;
const UNIT_EXPERIENCE: usize = 0x1c;
const UNIT_ID: usize = 0x20;
const UNIT_PERSONAS: usize = 0x44;
const UNIT_EQUIPMENT: usize = 0x284;
const PERSONA_LEVEL: usize = 4;
const PERSONA_TRAIT: usize = 6;
const PERSONA_EXPERIENCE: usize = 8;
const TEAM_NAME: usize = 0x13c;
const RECENT_ITEMS: usize = 0x1a00;
const TICKS_PER_SECOND: u32 = 30;

pub const MEMBERS: [PartyMember; 10] = [
    PartyMember::Joker,
    PartyMember::Ryuji,
    PartyMember::Morgana,
    PartyMember::Ann,
    PartyMember::Yusuke,
    PartyMember::Makoto,
    PartyMember::Haru,
    PartyMember::Futaba,
    PartyMember::Akechi,
    PartyMember::Kasumi,
];

const CATEGORIES: [(ItemCategory, usize, usize); 9] = [
    (ItemCategory::Melee, 0x000, 0x400),
    (ItemCategory::Armor, 0x400, 0x400),
    (ItemCategory::Accessory, 0x800, 0x200),
    (ItemCategory::Consumable, 0xa00, 0x400),
    (ItemCategory::KeyItem, 0xe00, 0x100),
    (ItemCategory::Treasure, 0xf00, 0x400),
    (ItemCategory::SkillCard, 0x1300, 0x400),
    (ItemCategory::Outfit, 0x1700, 0x200),
    (ItemCategory::Ranged, 0x1900, 0x100),
];

const SOCIAL: [(SocialStatKind, [u32; 5], [&str; 5]); 5] = [
    (
        SocialStatKind::Knowledge,
        [0, 34, 82, 126, 192],
        [
            "Oblivious",
            "Learned",
            "Scholarly",
            "Encyclopedic",
            "Erudite",
        ],
    ),
    (
        SocialStatKind::Charm,
        [0, 6, 52, 92, 132],
        [
            "Existent",
            "Head-Turning",
            "Suave",
            "Charismatic",
            "Debonair",
        ],
    ),
    (
        SocialStatKind::Proficiency,
        [0, 12, 34, 60, 87],
        [
            "Bumbling",
            "Workmanlike",
            "Skilled",
            "Masterful",
            "Transcendent",
        ],
    ),
    (
        SocialStatKind::Guts,
        [0, 11, 38, 68, 113],
        ["Milquetoast", "Bold", "Staunch", "Dauntless", "Lionhearted"],
    ),
    (
        SocialStatKind::Kindness,
        [0, 14, 47, 94, 136],
        [
            "Inoffensive",
            "Considerate",
            "Empathetic",
            "Selfless",
            "Angelic",
        ],
    ),
];

const CONFIDANTS: [(u16, &str, &str); 23] = [
    (1, "Fool", "Igor"),
    (2, "Magician", "Morgana"),
    (3, "Priestess", "Makoto Niijima"),
    (4, "Empress", "Haru Okumura"),
    (5, "Emperor", "Yusuke Kitagawa"),
    (6, "Hierophant", "Sojiro Sakura"),
    (7, "Lovers", "Ann Takamaki"),
    (8, "Chariot", "Ryuji Sakamoto"),
    (9, "Justice", "Goro Akechi"),
    (10, "Hermit", "Futaba Sakura"),
    (11, "Fortune", "Chihaya Mifune"),
    (12, "Strength", "Caroline & Justine"),
    (13, "Hanged Man", "Munehisa Iwai"),
    (14, "Death", "Tae Takemi"),
    (15, "Temperance", "Sadayo Kawakami"),
    (16, "Devil", "Ichiko Ohya"),
    (17, "Tower", "Shinya Oda"),
    (18, "Star", "Hifumi Togo"),
    (19, "Moon", "Yuuki Mishima"),
    (20, "Sun", "Toranosuke Yoshida"),
    (21, "Judgement", "Sae Niijima"),
    (33, "Faith", "Kasumi Yoshizawa"),
    (35, "Councillor", "Takuto Maruki"),
];

const ROMANCE: [(u16, u16); 11] = [
    (23, 3),
    (24, 4),
    (25, 7),
    (26, 10),
    (27, 11),
    (28, 14),
    (29, 15),
    (30, 16),
    (31, 18),
    (34, 33),
    (37, 33),
];

const PARTY_PERSONAS: [(u16, &str); 49] = [
    (201, "Arsene"),
    (202, "Captain Kidd"),
    (203, "Zorro"),
    (204, "Carmen"),
    (205, "Goemon"),
    (206, "Johanna"),
    (207, "Milady"),
    (208, "Necronomicon"),
    (209, "Robin Hood"),
    (210, "Loki"),
    (211, "Satanael"),
    (212, "Seiten Taisei"),
    (213, "Mercurius"),
    (214, "Hecate"),
    (215, "Kamu Susano-o"),
    (216, "Anat"),
    (217, "Astarte"),
    (218, "Prometheus"),
    (219, "Loki"),
    (220, "Arsene"),
    (221, "Captain Kidd"),
    (222, "Zorro"),
    (223, "Carmen"),
    (224, "Goemon"),
    (225, "Johanna"),
    (226, "Milady"),
    (227, "Necronomicon"),
    (228, "Robin Hood"),
    (230, "Lucifer"),
    (231, "Seiten Taisei"),
    (232, "Mercurius"),
    (233, "Hecate"),
    (234, "Kamu Susano-o"),
    (235, "Anat"),
    (236, "Astarte"),
    (237, "Prometheus"),
    (238, "Loki"),
    (239, "Loki"),
    (240, "Cendrillon"),
    (241, "Vanadis"),
    (242, "William"),
    (243, "Diego"),
    (244, "Celestine"),
    (245, "Gorokichi"),
    (246, "Agnes"),
    (247, "Lucy"),
    (248, "Al Azif"),
    (249, "Hereward"),
    (250, "Ella"),
];

const MONTH_DAYS: [(u32, u32); 12] = [
    (4, 30),
    (5, 31),
    (6, 30),
    (7, 31),
    (8, 31),
    (9, 30),
    (10, 31),
    (11, 30),
    (12, 31),
    (1, 31),
    (2, 28),
    (3, 31),
];

const WEEKDAYS: [Weekday; 7] = [
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
];

const TIMES: [TimeOfDay; 7] = [
    TimeOfDay::EarlyMorning,
    TimeOfDay::Morning,
    TimeOfDay::Lunchtime,
    TimeOfDay::Afternoon,
    TimeOfDay::AfterSchool,
    TimeOfDay::Evening,
    TimeOfDay::LateNight,
];

pub fn date(day_index: u32, time: Option<u8>) -> Option<Date> {
    if day_index > MAX_DAY {
        return None;
    }
    let mut left = day_index;
    let mut month_day = None;
    for (month, days) in MONTH_DAYS {
        if left < days {
            month_day = Some((month, left + 1));
            break;
        }
        left -= days;
    }
    let (month, day) = month_day?;
    Some(Date {
        day_index,
        month,
        day,
        weekday: WEEKDAYS[((day_index + 5) % 7) as usize],
        time_of_day: time.and_then(|t| TIMES.get(usize::from(t)).copied()),
    })
}

pub fn difficulty(value: u8) -> Option<Difficulty> {
    [
        Difficulty::Safe,
        Difficulty::Easy,
        Difficulty::Normal,
        Difficulty::Hard,
        Difficulty::Merciless,
    ]
    .get(usize::from(value))
    .copied()
}

pub fn persona_name(id: u16) -> Option<String> {
    lookup(&PARTY_PERSONAS, id)
        .or_else(|| lookup(tables::PERSONAS.rows(), id))
        .map(str::to_owned)
}

pub fn item(id: u16) -> Option<Item> {
    let (category, id) = category_item(&CATEGORIES, id)?;
    Some(Item {
        id: u32::from(id),
        category,
        name: lookup(tables::ITEMS.rows(), id).map(str::to_owned),
    })
}

fn requests(blocks: &Blocks) -> Option<Requests> {
    let block = blocks.get(REQUEST_BLOCK)?;
    let known = u32_le(block, 0)?;
    let completed = (0..REQUEST_SLOTS)
        .filter_map(|i| block.get(4 + REQUEST_SIZE * i + 1))
        .filter(|&&status| status == REQUEST_DONE)
        .count() as u32;
    Some(Requests {
        known: known.min(MAX_REQUESTS),
        completed: completed.min(MAX_REQUESTS),
    })
}

fn mementos_paths(blocks: &Blocks) -> Option<u32> {
    let block = blocks.get(MEMENTOS_BLOCK)?;
    Some(
        (0..MEMENTOS_PATH_SLOTS)
            .filter_map(|i| u16_le(block, 2 * i))
            .filter(|path| path & MEMENTOS_UNLOCKED != 0)
            .count() as u32,
    )
}

fn books_finished(blocks: &Blocks) -> Vec<Named> {
    let Some(flags) = blocks
        .get(BOOK_BLOCK)
        .and_then(|block| block.get(BOOK_FINISHED..BOOK_FINISHED + BOOK_SLOTS))
    else {
        return Vec::new();
    };
    flags
        .iter()
        .enumerate()
        .filter(|(_, done)| **done != 0)
        .filter_map(|(i, _)| tables::BOOKS.rows().get(i).copied())
        .filter(|&id| id != 0)
        .map(|id| Named::from_table(tables::ITEMS.rows(), id))
        .take(MAX_BOOKS)
        .collect()
}

fn places_visited(blocks: &Blocks) -> Vec<PlaceVisit> {
    let Some(block) = blocks.get(FIELD_LOG_BLOCK) else {
        return Vec::new();
    };
    let mut places: Vec<PlaceVisit> = (0..FIELD_LOG_SLOTS)
        .filter_map(|i| {
            let at = FIELD_LOG_SIZE * i;
            let major = u16_le(block, at)?;
            let minor = u16_le(block, at + 2)?;
            let visits = u32_le(block, at + 4)?;
            if visits == 0 || major > 255 || minor > 255 {
                return None;
            }
            let known = tables::PLACES
                .rows()
                .binary_search_by_key(&(major as u8, minor as u8), |(a, b, _, _)| (*a, *b))
                .ok()
                .map(|index| tables::PLACES.rows()[index]);
            let text = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            Some(PlaceVisit {
                field_major: u32::from(major),
                field_minor: u32::from(minor),
                area: known.and_then(|(_, _, area, _)| text(area)),
                place: known.and_then(|(_, _, _, place)| text(place)),
                visits: visits.min(MAX_VISITS),
            })
        })
        .take(MAX_PLACES)
        .collect();
    places.sort_by_key(|place| std::cmp::Reverse(place.visits));
    places
}

fn diary(blocks: &Blocks) -> Vec<DiaryDay> {
    let Some(block) = blocks.get(DIARY_BLOCK) else {
        return Vec::new();
    };
    (0..DIARY_DAYS)
        .filter_map(|day| {
            let activities: Vec<Named> = block
                .get(2 * day..2 * day + MAX_DAY_ACTIVITIES)?
                .iter()
                .filter(|&&id| id != 0)
                .map(|&id| Named {
                    id: u32::from(id),
                    name: tables::ACTIVITIES
                        .rows()
                        .get(usize::from(id))
                        .map(|name| (*name).to_owned()),
                })
                .collect();
            (!activities.is_empty()).then_some(DiaryDay {
                day_index: day as u32,
                activities,
            })
        })
        .collect()
}

fn activity_counts(diary: &[DiaryDay]) -> Vec<ActivityCount> {
    let mut counts: Vec<ActivityCount> = Vec::new();
    for activity in diary.iter().flat_map(|day| &day.activities) {
        match counts.iter_mut().find(|c| c.activity.id == activity.id) {
            Some(known) => known.count += 1,
            None => counts.push(ActivityCount {
                activity: activity.clone(),
                count: 1,
            }),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.count));
    counts
}

fn shadows_analyzed(blocks: &Blocks) -> Option<u32> {
    let block = blocks.get(ANALYSIS_BLOCK)?;
    let bit = |i: usize| block.get(i / 8).is_some_and(|b| b >> (i % 8) & 1 != 0);
    let known = (0..ENEMY_SLOTS)
        .filter(|e| (0..ANALYSIS_BITS).any(|b| bit(e * ANALYSIS_BITS + b)))
        .count() as u32;
    Some(known.min(MAX_ENEMIES))
}

fn challenge_battles(blocks: &Blocks) -> Vec<ChallengeBattle> {
    let Some(block) = blocks.get(CHALLENGE_BLOCK) else {
        return Vec::new();
    };
    (0..MAX_CHALLENGES)
        .filter_map(|i| {
            let score = u32_le(block, CHALLENGE_SIZE * i)?;
            let rewards = u16_le(block, CHALLENGE_SIZE * i + 6)?;
            (score > 0).then(|| ChallengeBattle {
                slot: i as u32,
                high_score: score.min(MAX_SCORE),
                rewards_claimed: (rewards & CHALLENGE_REWARDS).count_ones(),
            })
        })
        .collect()
}

pub fn thieves_den(blocks: &Blocks) -> Option<ThievesDen> {
    let points = u32_le(blocks.get(POINTS_BLOCK)?, 0)?;
    let block = blocks.get(AWARD_BLOCK)?;
    let completed = |i: usize| {
        block
            .get(AWARD_COMPLETED + i / 8)
            .is_some_and(|b| b >> (i % 8) & 1 != 0)
    };
    let awards: Vec<Award> = tables::AWARDS
        .rows()
        .iter()
        .enumerate()
        .take(MAX_AWARDS)
        .filter_map(|(i, &(name, category, medals, target))| {
            let category = match category {
                0 => AwardCategory::SchoolLife,
                1 => AwardCategory::Confidant,
                2 => AwardCategory::Battle,
                3 => AwardCategory::Phantom,
                _ => AwardCategory::Other,
            };
            Some(Award {
                id: i as u32,
                name: name.to_owned(),
                category,
                progress: u32_le(block, 4 * i)?.min(MAX_AWARD_PROGRESS),
                target: target.min(MAX_AWARD_PROGRESS),
                medals: medals.min(MAX_MEDALS),
                completed: completed(i),
            })
        })
        .collect();
    Some(ThievesDen {
        points: points.min(MAX_MEDALS),
        awards_completed: awards.iter().filter(|a| a.completed).count() as u32,
        awards,
    })
}

fn persona(entry: &[u8]) -> Option<Persona> {
    let core = persona_entry(entry, tables::SKILLS.rows())?;
    let trait_id = u16_le(entry, PERSONA_TRAIT)?;
    Some(Persona {
        id: u32::from(core.id),
        name: persona_name(core.id),
        arcana: lookup_u8(tables::PERSONA_ARCANA.rows(), core.id)
            .and_then(|i| tables::ARCANA_NAMES.rows().get(usize::from(i)))
            .map(|s| (*s).to_owned()),
        level: u32::from(*entry.get(PERSONA_LEVEL)?).min(MAX_LEVEL),
        experience: u32_le(entry, PERSONA_EXPERIENCE)?.min(MAX_EXPERIENCE),
        trait_: (trait_id != 0).then(|| Named::from_table(tables::TRAITS.rows(), trait_id)),
        skills: core.skills,
        stats: core.stats,
        stat_boosts: core.stat_boosts,
    })
}

fn member(blocks: &Blocks, index: usize) -> Option<Member> {
    let unit = blocks.get(UNIT_BLOCK + index as u32)?;
    if u16_le(unit, UNIT_ID)? != index as u16 + 1 {
        return None;
    }
    let first = persona(unit.get(UNIT_PERSONAS..UNIT_PERSONAS + PERSONA_SIZE)?);
    let is_joker = index == 0;
    if !is_joker && first.is_none() {
        return None;
    }
    let (level, experience) = if is_joker {
        (
            u32::from(u16_le(unit, UNIT_LEVEL)?),
            u32_le(unit, UNIT_EXPERIENCE)?,
        )
    } else {
        let p = first.as_ref()?;
        (p.level, p.experience)
    };
    let equip = |slot: usize| u16_le(unit, UNIT_EQUIPMENT + 2 * slot).and_then(item);
    Some(Member {
        member: MEMBERS[index],
        vitals: Vitals::capped(
            level,
            experience,
            u32_le(unit, UNIT_HP)?,
            u32_le(unit, UNIT_SP)?,
        ),
        persona: first,
        equipment: Equipment {
            melee: equip(0),
            armor: equip(1),
            accessory: equip(2),
            outfit: equip(3),
            ranged: equip(4),
        },
    })
}

fn confidants(blocks: &Blocks) -> Vec<Confidant> {
    let Some(block) = blocks.get(CONFIDANT_BLOCK) else {
        return Vec::new();
    };
    block
        .chunks_exact(16)
        .take(MAX_CONFIDANTS)
        .filter_map(|entry| {
            let raw = u16_le(entry, 6)?;
            if raw == 0 {
                return None;
            }
            let romance = ROMANCE.iter().find(|(r, _)| *r == raw);
            let base = romance.map_or(if raw == 36 { 33 } else { raw }, |(_, b)| *b);
            let known = CONFIDANTS.iter().find(|(id, _, _)| *id == base);
            let rank = u32::from(u16_le(entry, 8)?).min(MAX_CONFIDANT_RANK);
            let abilities = tables::CONFIDANT_ABILITIES
                .rows()
                .iter()
                .filter(|(id, needed, _)| u16::from(*id) == raw && u32::from(*needed) <= rank)
                .map(|(_, _, name)| (*name).to_owned())
                .take(MAX_ABILITIES)
                .collect();
            Some(Confidant {
                id: u32::from(base),
                arcana: known.map(|(_, a, _)| (*a).to_owned()),
                name: known.map(|(_, _, n)| (*n).to_owned()),
                rank,
                points: u32::from(u16_le(entry, 10)?),
                romance: romance.is_some(),
                abilities,
            })
        })
        .collect()
}

fn social(blocks: &Blocks) -> Vec<SocialStat> {
    let Some(block) = blocks.get(SOCIAL_BLOCK) else {
        return Vec::new();
    };
    SOCIAL
        .iter()
        .enumerate()
        .filter_map(|(i, (stat, thresholds, titles))| {
            let points = u32::from(u16_le(block, 2 * i)?);
            Some(social_stat(*stat, points, thresholds, titles))
        })
        .collect()
}

pub fn team_name(blocks: &Blocks) -> Option<String> {
    let block = blocks.get(NAME_BLOCK)?;
    clean_text(block.get(TEAM_NAME..)?, MAX_TEXT)
}

pub fn current(blocks: &Blocks, slot: u32) -> Option<Current> {
    let money = u32_le(blocks.get(MONEY_BLOCK)?, 0)?;
    let party: Vec<Member> = (0..MEMBERS.len())
        .filter_map(|i| member(blocks, i))
        .collect();
    if party.is_empty() {
        return None;
    }
    let active_party = blocks
        .get(FORMATION_BLOCK)
        .map(|block| {
            (0..MAX_PARTY)
                .map_while(|i| u16_le(block, 2 * i).filter(|&id| id != 0))
                .filter_map(|id| MEMBERS.get(usize::from(id).checked_sub(1)?).copied())
                .collect()
        })
        .unwrap_or_default();
    let (inventory, recent_items) =
        inventory(blocks.get(INVENTORY_BLOCK), &CATEGORIES, RECENT_ITEMS, item);
    let diary = diary(blocks);
    Some(Current {
        slot,
        team_name: team_name(blocks),
        money: money.min(MAX_MONEY),
        play_time_seconds: blocks
            .get(PLAY_TIME_BLOCK)
            .and_then(|b| u32_le(b, 0))
            .map(|ticks| u64::from(ticks / TICKS_PER_SECOND).min(MAX_PLAY_TIME_SECONDS)),
        day_index: blocks
            .get(CALENDAR_BLOCK)
            .and_then(|b| u16_le(b, 0))
            .map(u32::from)
            .filter(|&day| day <= MAX_DAY),
        social_stats: social(blocks),
        confidants: confidants(blocks),
        roster: Roster {
            party,
            active_party,
            persona_stock: stock(blocks.get(UNIT_BLOCK), UNIT_PERSONAS, persona),
            compendium: compendium(
                blocks.get(COMPENDIUM_BLOCK),
                tables::PERSONA_ARCANA.rows(),
                persona_name,
            ),
            inventory,
            recent_items,
        },
        requests: requests(blocks),
        mementos_paths_unlocked: mementos_paths(blocks),
        books_finished: books_finished(blocks),
        places_visited: places_visited(blocks),
        activity_counts: activity_counts(&diary),
        diary,
        records: blocks.get(COUNTER_BLOCK).map(records::read),
        shadows_analyzed: shadows_analyzed(blocks),
        challenge_battles: challenge_battles(blocks),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::persona_5_royal::container::{PAYLOAD_VERSION, fixtures::blocks};
    use crate::games::shared::test_bytes::put_u16;

    const ENTRY: usize = 16;

    #[test]
    fn faith_romance_ids_name_kasumi() {
        let ids: [u16; 3] = [36, 37, 23];
        let mut entries = vec![0; ENTRY * ids.len()];
        for (i, id) in ids.iter().enumerate() {
            put_u16(&mut entries, ENTRY * i + 6, *id);
            put_u16(&mut entries, ENTRY * i + 8, 10);
        }
        let data = blocks(PAYLOAD_VERSION, &[(CONFIDANT_BLOCK, entries)]);
        let blocks = Blocks::read(&data, PAYLOAD_VERSION).expect("blocks read");
        let found = confidants(&blocks);
        let view: Vec<(u32, Option<&str>, Option<&str>, bool)> = found
            .iter()
            .map(|c| (c.id, c.name.as_deref(), c.arcana.as_deref(), c.romance))
            .collect();
        assert_eq!(
            view,
            [
                (33, Some("Kasumi Yoshizawa"), Some("Faith"), false),
                (33, Some("Kasumi Yoshizawa"), Some("Faith"), true),
                (3, Some("Makoto Niijima"), Some("Priestess"), true),
            ]
        );
    }
}
