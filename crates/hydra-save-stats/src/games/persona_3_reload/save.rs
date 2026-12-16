use super::document::*;
use super::tables;
use crate::bytes::{u16_le, u32_le};
use crate::formats::gvas::{self, Property, Value};
use crate::games::atlus::{lookup, lookup_u8, threshold_rank};

const KEY: &[u8] = b"ae5zeitaix1joowooNgie3fahP5Ohph";
const AREA_PROPERTY: &str = "SaveDataArea";
const HEADER_PROPERTY: &str = "SaveDataHeadder";
const ASTREA_CLASS: &str = "AstreaSaveGame";
const MAX_WORDS: usize = 1 << 16;
const MAX_BLOCKS: usize = 512;
const AREA_START: usize = 1;
const BLOCK_HEADER_WORDS: usize = 3;
const TERMINATOR: u32 = 0xf0f0_f0f0;

const REQUEST_BLOCK: u32 = 0x10020;
const COUNTER_BLOCK: u32 = 0x10010;
const JOB_EARNINGS_COUNTER: usize = 94;
const CALENDAR_BLOCK: u32 = 0x10030;
const SOCIAL_LINK_BLOCK: u32 = 0x10040;
const FORMATION_BLOCK: u32 = 0x10050;
const ITEM_BLOCK: u32 = 0x10051;
const MONEY_BLOCK: u32 = 0x10052;
const COMPENDIUM_BLOCK: u32 = 0x10053;
const SOCIAL_STAT_BLOCK: u32 = 0x10060;
const PLAY_TIME_BLOCK: u32 = 0x10071;
const UNIT_BLOCK: u32 = 0x10100;

const UNIT_ID: usize = 0x08;
const UNIT_HP: usize = 0x0c;
const UNIT_SP: usize = 0x10;
const UNIT_LEVEL: usize = 0x1c;
const UNIT_EXPERIENCE: usize = 0x20;
const UNIT_PERSONAS: usize = 0x4c;
const UNIT_EQUIPMENT: usize = 0x28c;
const UNIT_HP_BONUS: usize = 0x29a;
const UNIT_SP_BONUS: usize = 0x29c;
const UNIT_SPECIAL_SKILLS: usize = 0x29e;
const SPECIAL_SKILL_SLOTS: usize = 10;
const TRAIT_FIRST_ID: u16 = 900;
const PERSONA_STATS: usize = 0x1c;
const PERSONA_BONUS_STATS: [usize; 2] = [0x21, 0x26];
const STAT_COUNT: usize = 5;
const STAT_CAP: u32 = 99;
const PERSONA_SIZE: usize = 0x30;
const PERSONA_VALID: u16 = 1;
const RECENT_ITEMS: usize = 0x1d00;
const SOCIAL_LINK_FIRST_WORD: usize = 2;
const REQUEST_SLOTS: usize = 128;
const TICKS_PER_SECOND: u32 = 30;
const EMPTY_EQUIPMENT: &str = "No equipment";

const MEMBERS: [(u16, u32, PartyMember); 12] = [
    (1, UNIT_BLOCK, PartyMember::Protagonist),
    (2, UNIT_BLOCK + 1, PartyMember::Yukari),
    (3, UNIT_BLOCK + 2, PartyMember::Junpei),
    (4, UNIT_BLOCK + 3, PartyMember::Akihiko),
    (5, UNIT_BLOCK + 4, PartyMember::Mitsuru),
    (6, UNIT_BLOCK + 5, PartyMember::Fuuka),
    (7, UNIT_BLOCK + 6, PartyMember::Aigis),
    (8, UNIT_BLOCK + 7, PartyMember::Ken),
    (9, UNIT_BLOCK + 8, PartyMember::Koromaru),
    (10, UNIT_BLOCK + 9, PartyMember::Shinjiro),
    (11, UNIT_BLOCK + 10, PartyMember::Metis),
    (12, UNIT_BLOCK + 11, PartyMember::AigisEpisode),
];
const LEADERS: [u16; 2] = [1, 12];
const NOT_IN_EPISODE: [u16; 3] = [1, 7, 10];

const PARTY_PERSONAS: [(u16, &str, &str); 17] = [
    (1, "Io", "Lovers"),
    (2, "Isis", "Lovers"),
    (3, "Hermes", "Magician"),
    (4, "Trismegistus", "Magician"),
    (5, "Polydeuces", "Emperor"),
    (6, "Caesar", "Emperor"),
    (7, "Penthesilea", "Empress"),
    (8, "Artemisia", "Empress"),
    (9, "Lucia", "Priestess"),
    (10, "Juno", "Priestess"),
    (11, "Palladion", "Chariot"),
    (12, "Athena", "Chariot"),
    (13, "Nemesis", "Justice"),
    (14, "Kala-Nemi", "Justice"),
    (15, "Castor", "Hierophant"),
    (16, "Cerberus", "Strength"),
    (17, "Psyche", "Aeon"),
];

const CATEGORIES: [(ItemCategory, usize, usize); 9] = [
    (ItemCategory::Weapon, 0x0000, 0x400),
    (ItemCategory::Armor, 0x0400, 0x400),
    (ItemCategory::Footwear, 0x0800, 0x400),
    (ItemCategory::Accessory, 0x0c00, 0x200),
    (ItemCategory::Consumable, 0x0e00, 0x400),
    (ItemCategory::KeyItem, 0x1200, 0x100),
    (ItemCategory::Material, 0x1300, 0x400),
    (ItemCategory::SkillCard, 0x1700, 0x400),
    (ItemCategory::Costume, 0x1b00, 0x200),
];

const SOCIAL: [(SocialStatKind, usize, [u32; 6], [&str; 6]); 3] = [
    (
        SocialStatKind::Academics,
        1,
        [0, 20, 55, 100, 155, 230],
        [
            "Slacker",
            "Average",
            "Above Average",
            "Smart",
            "Intelligent",
            "Genius",
        ],
    ),
    (
        SocialStatKind::Charm,
        3,
        [0, 15, 30, 45, 70, 100],
        [
            "Plain",
            "Unpolished",
            "Confident",
            "Smooth",
            "Popular",
            "Charismatic",
        ],
    ),
    (
        SocialStatKind::Courage,
        5,
        [0, 15, 30, 45, 60, 80],
        [
            "Timid",
            "Ordinary",
            "Determined",
            "Tough",
            "Fearless",
            "Badass",
        ],
    ),
];

const SOCIAL_LINKS: [(&str, &str); MAX_SOCIAL_LINKS] = [
    ("Fool", "SEES"),
    ("Magician", "Kenji Tomochika"),
    ("Priestess", "Fuuka Yamagishi"),
    ("Empress", "Mitsuru Kirijo"),
    ("Emperor", "Hidetoshi Odagiri"),
    ("Hierophant", "Bunkichi & Mitsuko"),
    ("Lovers", "Yukari Takeba"),
    ("Chariot", "Kazushi Miyamoto"),
    ("Justice", "Chihiro Fushimi"),
    ("Hermit", "Maya"),
    ("Fortune", "Keisuke Hiraga"),
    ("Strength", "Yuko Nishiwaki"),
    ("Hanged Man", "Maiko Oohashi"),
    ("Death", "Pharos"),
    ("Temperance", "Bebe"),
    ("Devil", "President Tanaka"),
    ("Tower", "Mutatsu"),
    ("Star", "Mamoru Hayase"),
    ("Moon", "Nozomi Suemitsu"),
    ("Sun", "Akinari Kamiki"),
    ("Judgement", "Nyx Annihilation Team"),
    ("Aeon", "Aigis"),
];

const TIMES: [(&str, TimeOfDay); 9] = [
    ("EarlyMorning", TimeOfDay::EarlyMorning),
    ("Morning", TimeOfDay::Morning),
    ("AM", TimeOfDay::Am),
    ("Noon", TimeOfDay::Noon),
    ("PM", TimeOfDay::Pm),
    ("AfterSchool", TimeOfDay::AfterSchool),
    ("Night", TimeOfDay::Night),
    ("Shadow", TimeOfDay::DarkHour),
    ("Midnight", TimeOfDay::Midnight),
];

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("Sunday", Weekday::Sunday),
    ("Monday", Weekday::Monday),
    ("Tuesday", Weekday::Tuesday),
    ("Wednesday", Weekday::Wednesday),
    ("Thursday", Weekday::Thursday),
    ("Friday", Weekday::Friday),
    ("Saturday", Weekday::Saturday),
];

const DIFFICULTIES: [Difficulty; 5] = [
    Difficulty::Peaceful,
    Difficulty::Easy,
    Difficulty::Normal,
    Difficulty::Hard,
    Difficulty::Merciless,
];

pub fn decrypt(raw: &mut [u8]) {
    if gvas::is_gvas(raw) {
        return;
    }
    for (i, byte) in raw.iter_mut().enumerate() {
        let t = *byte ^ KEY[i % KEY.len()];
        *byte = ((t >> 4) & 3) | ((t & 3) << 4) | (t & 0xcc);
    }
}

pub struct Header {
    pub story: Story,
    pub play_ticks: u32,
    pub date: Option<Date>,
    pub moon_age: Option<u32>,
    pub difficulty: Option<Difficulty>,
    pub level: u32,
    pub cleared: bool,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
}

fn enum_label(value: &Value) -> Option<&str> {
    let text = value.as_str()?;
    Some(text.rsplit_once("::").map_or(text, |(_, label)| label))
}

fn name(fields: &[Property], key: &str) -> Option<String> {
    let mut parts: Vec<(u32, u8)> = fields
        .iter()
        .filter(|p| p.name == key)
        .filter_map(|p| Some((p.array_index, p.value.as_i64()? as u8)))
        .collect();
    parts.sort_by_key(|(index, _)| *index);
    let bytes: Vec<u8> = parts.into_iter().map(|(_, b)| b).collect();
    crate::games::atlus::clean_text(&bytes, MAX_TEXT)
}

pub fn header(save: &gvas::SaveGame) -> Option<Header> {
    let fields = save.get(HEADER_PROPERTY)?.as_struct()?;
    let get = |key: &str| gvas::field(fields, key);
    let int = |key: &str| get(key).and_then(Value::as_i64);
    let month = int("Month").and_then(|m| u32::try_from(m).ok());
    let day = int("Day").and_then(|d| u32::try_from(d).ok());
    let date = match (month, day) {
        (Some(month @ 1..=12), Some(day @ 1..=31)) => Some(Date {
            month,
            day,
            weekday: match get("Week") {
                None => Some(Weekday::Sunday),
                Some(value) => enum_label(value)
                    .and_then(|label| WEEKDAYS.iter().find(|(l, _)| *l == label))
                    .map(|(_, w)| *w),
            },
            time_of_day: get("TimeZone")
                .and_then(enum_label)
                .and_then(|label| TIMES.iter().find(|(l, _)| *l == label))
                .map(|(_, t)| *t),
        }),
        _ => None,
    };
    let moon_age = match get("Age") {
        None => Some(1),
        Some(value) => enum_label(value)
            .and_then(|label| label.strip_prefix("Moon"))
            .and_then(|n| n.parse::<u32>().ok())
            .filter(|n| (1..=MAX_MOON_AGE).contains(n)),
    };
    let story = if save.header.save_class.contains(ASTREA_CLASS) {
        Story::EpisodeAigis
    } else {
        Story::Main
    };
    Some(Header {
        story,
        play_ticks: u32::try_from(int("PlayTime").unwrap_or(0)).ok()?,
        date,
        moon_age,
        difficulty: usize::try_from(int("Difficulty").unwrap_or(0))
            .ok()
            .and_then(|d| DIFFICULTIES.get(d).copied()),
        level: int("PlayerLevel")
            .and_then(|l| u32::try_from(l).ok())
            .unwrap_or(0)
            .min(MAX_LEVEL),
        cleared: int("ClearStatus").is_some_and(|c| c > 0),
        first_name: name(fields, "FirstName"),
        last_name: name(fields, "LastName"),
    })
}

pub fn words(save: &gvas::SaveGame) -> Option<Vec<u32>> {
    let mut words = Vec::new();
    for property in &save.properties {
        if property.name != AREA_PROPERTY {
            continue;
        }
        let index = property.array_index as usize;
        if index >= MAX_WORDS {
            continue;
        }
        let Some(value) = property.value.as_i64().and_then(|v| u32::try_from(v).ok()) else {
            continue;
        };
        if index >= words.len() {
            words.resize(index + 1, 0);
        }
        words[index] = value;
    }
    (!words.is_empty()).then_some(words)
}

pub struct Blocks {
    blocks: Vec<(u32, u32, Vec<u8>)>,
}

impl Blocks {
    pub fn read(words: &[u32]) -> Option<Self> {
        let mut blocks = Vec::new();
        let mut at = AREA_START;
        while blocks.len() < MAX_BLOCKS {
            let Some(&[id, version, size]) = words.get(at..at + BLOCK_HEADER_WORDS) else {
                break;
            };
            if id == 0 || id == TERMINATOR {
                break;
            }
            let count = (size as usize).div_ceil(4);
            let start = at + BLOCK_HEADER_WORDS;
            let Some(data) = words.get(start..start + count) else {
                break;
            };
            let bytes: Vec<u8> = data.iter().flat_map(|w| w.to_le_bytes()).collect();
            blocks.push((id, version, bytes));
            at = start + count;
        }
        (!blocks.is_empty()).then_some(Self { blocks })
    }

    pub fn get(&self, id: u32) -> Option<&[u8]> {
        self.blocks
            .iter()
            .find(|(block, _, _)| *block == id)
            .map(|(_, _, data)| data.as_slice())
    }

    fn version(&self, id: u32) -> Option<u32> {
        self.blocks
            .iter()
            .find(|(block, _, _)| *block == id)
            .map(|(_, version, _)| *version)
    }
}

struct Tables {
    personas: &'static [(u16, &'static str)],
    arcana: &'static [(u16, u8)],
    arcana_names: &'static [&'static str],
    items: &'static [(u16, &'static str)],
}

fn tables_for(story: Story) -> Tables {
    match story {
        Story::Main => Tables {
            personas: tables::PERSONAS,
            arcana: tables::PERSONA_ARCANA,
            arcana_names: tables::ARCANA_NAMES,
            items: tables::ITEMS,
        },
        Story::EpisodeAigis => Tables {
            personas: tables::PERSONAS_ASTREA,
            arcana: tables::PERSONA_ARCANA_ASTREA,
            arcana_names: tables::ARCANA_NAMES_ASTREA,
            items: tables::ITEMS_ASTREA,
        },
    }
}

fn named(table: &[(u16, &str)], id: u16) -> Named {
    Named {
        id: u32::from(id),
        name: lookup(table, id).map(str::to_owned),
    }
}

fn item(t: &Tables, id: u16) -> Option<Item> {
    if id == 0 {
        return None;
    }
    let (category, _, size) = CATEGORIES.get(usize::from(id >> 12))?;
    if usize::from(id & 0xfff) >= *size {
        return None;
    }
    let name = lookup(t.items, id);
    if name == Some(EMPTY_EQUIPMENT) {
        return None;
    }
    Some(Item {
        id: u32::from(id),
        category: *category,
        name: name.map(str::to_owned),
    })
}

fn persona(t: &Tables, entry: &[u8]) -> Option<Persona> {
    let flags = u16_le(entry, 0)?;
    let id = u16_le(entry, 2)?;
    if flags & PERSONA_VALID == 0 || id == 0 {
        return None;
    }
    let skills = (0..MAX_SKILLS)
        .filter_map(|i| u16_le(entry, 0x0c + 2 * i))
        .filter(|&skill| skill != 0)
        .map(|skill| named(tables::SKILLS, skill))
        .collect();
    let base: Vec<u32> = (0..STAT_COUNT)
        .map(|i| entry.get(PERSONA_STATS + i).copied().map(u32::from))
        .collect::<Option<_>>()?;
    let bonus: Vec<u32> = (0..STAT_COUNT)
        .map(|i| {
            PERSONA_BONUS_STATS
                .iter()
                .map(|at| entry.get(at + i).copied().map(u32::from))
                .sum::<Option<u32>>()
        })
        .collect::<Option<_>>()?;
    let stats_of = |values: &[u32]| PersonaStats {
        strength: values[0].min(MAX_STAT),
        magic: values[1].min(MAX_STAT),
        endurance: values[2].min(MAX_STAT),
        agility: values[3].min(MAX_STAT),
        luck: values[4].min(MAX_STAT),
    };
    let total: Vec<u32> = base
        .iter()
        .zip(&bonus)
        .map(|(a, b)| (a + b).min(STAT_CAP))
        .collect();
    let party = PARTY_PERSONAS.iter().find(|(p, _, _)| *p == id);
    Some(Persona {
        id: u32::from(id),
        name: party
            .map(|(_, name, _)| *name)
            .or_else(|| lookup(t.personas, id))
            .map(str::to_owned),
        arcana: party
            .map(|(_, _, arcana)| *arcana)
            .or_else(|| {
                lookup_u8(t.arcana, id).and_then(|i| t.arcana_names.get(usize::from(i)).copied())
            })
            .map(str::to_owned),
        level: u32::from(*entry.get(4)?).min(MAX_LEVEL),
        experience: u32_le(entry, 8)?.min(MAX_EXPERIENCE),
        skills,
        stats: stats_of(&total),
        stat_boosts: bonus.iter().any(|&v| v > 0).then(|| stats_of(&bonus)),
    })
}

fn member(t: &Tables, blocks: &Blocks, id: u16, block: u32, who: PartyMember) -> Option<Member> {
    let unit = blocks.get(block)?;
    if u16_le(unit, UNIT_ID)? != id {
        return None;
    }
    let first = persona(t, unit.get(UNIT_PERSONAS..UNIT_PERSONAS + PERSONA_SIZE)?);
    let leader = LEADERS.contains(&id);
    if !leader && first.is_none() {
        return None;
    }
    let (level, experience) = if leader {
        (
            u32::from(u16_le(unit, UNIT_LEVEL)?),
            u32_le(unit, UNIT_EXPERIENCE)?,
        )
    } else {
        let p = first.as_ref()?;
        (p.level, p.experience)
    };
    let equip = |slot: usize| u16_le(unit, UNIT_EQUIPMENT + 2 * slot).and_then(|i| item(t, i));
    let special: Vec<u16> = (0..SPECIAL_SKILL_SLOTS)
        .filter_map(|i| u16_le(unit, UNIT_SPECIAL_SKILLS + 2 * i))
        .filter(|&skill| skill != 0)
        .collect();
    let bonus = |at: usize| {
        u16_le(unit, at)
            .map(|v| u32::try_from(i32::from(v as i16).max(0)).unwrap_or(0))
            .unwrap_or(0)
            .min(MAX_HP)
    };
    Some(Member {
        member: who,
        level: level.min(MAX_LEVEL),
        experience: experience.min(MAX_EXPERIENCE),
        hp: u32_le(unit, UNIT_HP)?.min(MAX_HP),
        sp: u32_le(unit, UNIT_SP)?.min(MAX_HP),
        hp_bonus: bonus(UNIT_HP_BONUS),
        sp_bonus: bonus(UNIT_SP_BONUS),
        theurgies: special
            .iter()
            .filter(|&&skill| skill < TRAIT_FIRST_ID)
            .map(|&skill| named(tables::SKILLS, skill))
            .collect(),
        traits: special
            .iter()
            .filter(|&&skill| skill >= TRAIT_FIRST_ID)
            .map(|&skill| named(tables::SKILLS, skill))
            .collect(),
        persona: first,
        equipment: Equipment {
            weapon: equip(0),
            armor: equip(1),
            footwear: equip(2),
            accessory: equip(3),
            costume: equip(4),
        },
    })
}

fn stock(t: &Tables, blocks: &Blocks, story: Story) -> Vec<Persona> {
    let block = match story {
        Story::Main => UNIT_BLOCK,
        Story::EpisodeAigis => UNIT_BLOCK + 11,
    };
    let Some(unit) = blocks.get(block) else {
        return Vec::new();
    };
    (0..MAX_PERSONA_SLOTS)
        .filter_map(|slot| {
            let at = UNIT_PERSONAS + slot * PERSONA_SIZE;
            unit.get(at..at + PERSONA_SIZE).and_then(|e| persona(t, e))
        })
        .collect()
}

fn compendium(t: &Tables, blocks: &Blocks) -> Compendium {
    let mut personas = Vec::new();
    if let Some(block) = blocks.get(COMPENDIUM_BLOCK) {
        for id in 1..(block.len() / PERSONA_SIZE).min(MAX_COMPENDIUM) {
            let entry = &block[id * PERSONA_SIZE..(id + 1) * PERSONA_SIZE];
            let flags = u16_le(entry, 0).unwrap_or(0);
            if flags & PERSONA_VALID != 0
                && u16_le(entry, 2) == Some(id as u16)
                && lookup_u8(t.arcana, id as u16).is_some()
            {
                personas.push(named(t.personas, id as u16));
            }
        }
    }
    Compendium {
        registered: personas.len() as u32,
        personas,
    }
}

fn social_stats(blocks: &Blocks) -> Vec<SocialStat> {
    let Some(block) = blocks.get(SOCIAL_STAT_BLOCK) else {
        return Vec::new();
    };
    SOCIAL
        .iter()
        .filter_map(|(stat, word, thresholds, titles)| {
            let points = u32_le(block, 4 * word)?.min(MAX_SOCIAL_POINTS);
            let rank = threshold_rank(points, thresholds);
            Some(SocialStat {
                stat: *stat,
                points,
                rank,
                title: titles[usize::from(rank) - 1].to_owned(),
                next_rank_at: thresholds.get(usize::from(rank)).copied(),
            })
        })
        .collect()
}

fn social_links(blocks: &Blocks) -> Vec<SocialLink> {
    let Some(block) = blocks.get(SOCIAL_LINK_BLOCK) else {
        return Vec::new();
    };
    SOCIAL_LINKS
        .iter()
        .enumerate()
        .filter_map(|(i, (arcana, name))| {
            let rank = u32_le(block, 4 * (SOCIAL_LINK_FIRST_WORD + 2 * i))? & 0xff;
            (1..=10).contains(&rank).then(|| SocialLink {
                arcana: (*arcana).to_owned(),
                name: (*name).to_owned(),
                rank,
            })
        })
        .collect()
}

fn inventory(t: &Tables, blocks: &Blocks) -> (Inventory, Vec<Item>) {
    let Some(block) = blocks.get(ITEM_BLOCK) else {
        return (Inventory::default(), Vec::new());
    };
    let mut out = Inventory::default();
    for (index, (category, offset, size)) in CATEGORIES.iter().enumerate() {
        let mut total = CategoryTotal {
            category: *category,
            distinct: 0,
            total: 0,
        };
        for local in 0..*size {
            let count = block.get(offset + local).copied().unwrap_or(0);
            if count == 0 {
                continue;
            }
            let id = ((index as u16) << 12) | local as u16;
            total.distinct += 1;
            total.total += u32::from(count);
            if out.items.len() < MAX_ITEMS
                && let Some(item) = item(t, id)
            {
                out.items.push(OwnedItem {
                    item,
                    count: u32::from(count),
                });
            }
        }
        out.categories.push(total);
    }
    let recent = (0..MAX_RECENT_ITEMS)
        .filter_map(|i| u16_le(block, RECENT_ITEMS + 4 * i))
        .filter_map(|id| item(t, id))
        .collect();
    (out, recent)
}

fn requests(blocks: &Blocks) -> Option<Requests> {
    let block = blocks.get(REQUEST_BLOCK)?;
    let word = match blocks.version(REQUEST_BLOCK)? {
        7 => 710,
        8 => 713,
        _ => return None,
    };
    let statuses = block.get(4 * word..4 * word + REQUEST_SLOTS)?;
    let known = |slot: usize| {
        tables::REQUESTS
            .iter()
            .find(|(s, _, _)| usize::from(*s) == slot)
    };
    for (slot, &status) in statuses.iter().enumerate() {
        if !matches!(status, 0 | 1 | 3) || (status != 0 && known(slot).is_none()) {
            return None;
        }
    }
    let mut started = Vec::new();
    for &(slot, number, title) in tables::REQUESTS {
        let status = match statuses.get(usize::from(slot)) {
            Some(1) => RequestStatus::InProgress,
            Some(3) => RequestStatus::Completed,
            _ => continue,
        };
        started.push(Request {
            number: u32::from(number),
            title: title.to_owned(),
            status,
        });
    }
    started.sort_by_key(|r| r.number);
    let count = |s: RequestStatus| started.iter().filter(|r| r.status == s).count() as u32;
    Some(Requests {
        total: tables::REQUESTS.len() as u32,
        completed: count(RequestStatus::Completed),
        in_progress: count(RequestStatus::InProgress),
        started,
    })
}

pub fn current(blocks: &Blocks, slot: u32, story: Story) -> Option<Current> {
    let t = tables_for(story);
    let main = story == Story::Main;
    let money = u32_le(blocks.get(MONEY_BLOCK)?, 0)?;
    let party: Vec<Member> = MEMBERS
        .iter()
        .filter(|(id, _, _)| main || !NOT_IN_EPISODE.contains(id))
        .filter_map(|&(id, block, who)| member(&t, blocks, id, block, who))
        .collect();
    if party.is_empty() {
        return None;
    }
    let active_party = blocks
        .get(FORMATION_BLOCK)
        .map(|block| {
            (0..10)
                .map_while(|i| u16_le(block, 2 * i).filter(|&id| id != 0))
                .filter_map(|id| MEMBERS.iter().find(|(m, _, _)| *m == id).map(|m| m.2))
                .filter(|who| party.iter().any(|m| m.member == *who))
                .collect()
        })
        .unwrap_or_default();
    let (inventory, recent_items) = inventory(&t, blocks);
    Some(Current {
        slot,
        story,
        money: money.min(MAX_MONEY),
        play_time_seconds: blocks
            .get(PLAY_TIME_BLOCK)
            .and_then(|b| u32_le(b, 0))
            .map(|ticks| u64::from(ticks / TICKS_PER_SECOND).min(MAX_PLAY_TIME_SECONDS)),
        day_index: blocks
            .get(CALENDAR_BLOCK)
            .and_then(|b| u32_le(b, 0))
            .filter(|&day| day <= MAX_DAY),
        social_stats: if main {
            social_stats(blocks)
        } else {
            Vec::new()
        },
        social_links: if main {
            social_links(blocks)
        } else {
            Vec::new()
        },
        party,
        active_party,
        persona_stock: stock(&t, blocks, story),
        compendium: compendium(&t, blocks),
        inventory,
        recent_items,
        requests: main.then(|| requests(blocks)).flatten(),
        job_earnings: main
            .then(|| blocks.get(COUNTER_BLOCK))
            .flatten()
            .and_then(|block| u32_le(block, 4 * JOB_EARNINGS_COUNTER))
            .map(|yen| yen.min(MAX_MONEY)),
    })
}
