use super::document::{
    Current, Date, Difficulty, Equipment, Hangout, HangoutTime, Item, ItemCategory,
    MAX_ACTIVE_PARTY, MAX_DAY, MAX_DIARY_DAYS, MAX_EXPERIENCE, MAX_HP, MAX_LEVEL, MAX_MONEY,
    MAX_MONTH, MAX_MONTH_DAY, MAX_MOON_AGE, MAX_PLAY_TIME_SECONDS, MAX_SOCIAL_LINK_RANK,
    MAX_SOCIAL_LINKS, MAX_TEXT, Member, Named, PERSONA_SIZE, PartyMember, Persona, Request,
    RequestStatus, Requests, Roster, SocialLink, SocialStat, SocialStatKind, Story, TimeOfDay,
    Vitals, Weekday, category_item, compendium, inventory, persona_entry, social_stat,
};
use super::{records, tables};
use crate::bytes::{u16_le, u32_le};
use crate::formats::gvas::{self, Property, Value};
use crate::games::atlus::{lookup, lookup_u8, persona};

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
const DIARY_BLOCK: u32 = 0x10085;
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
const PERSONA_LEVEL: usize = 4;
const AIGIS_UNIT_OFFSET: u32 = 11;
const PERSONA_EXPERIENCE: usize = 8;
const RECENT_ITEMS: usize = 0x1d00;
const SOCIAL_LINK_FIRST_WORD: usize = 2;
const HANGOUT_BASE: u16 = 300;
const DEATH: usize = 13;
const JUDGEMENT: usize = 20;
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
    (
        12,
        UNIT_BLOCK + AIGIS_UNIT_OFFSET,
        PartyMember::AigisEpisode,
    ),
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
        (Some(month @ 1..=MAX_MONTH), Some(day @ 1..=MAX_MONTH_DAY)) => Some(Date {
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

fn word(value: i64) -> Option<u32> {
    u32::try_from(value)
        .ok()
        .or_else(|| i32::try_from(value).ok().map(i32::cast_unsigned))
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
        let Some(value) = property.value.as_i64().and_then(word) else {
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
    item_overrides: &'static [(u16, &'static str)],
}

fn tables_for(story: Story) -> Tables {
    Tables {
        item_overrides: match story {
            Story::Main => &[],
            Story::EpisodeAigis => tables::ITEMS_ASTREA.rows(),
        },
    }
}

fn item(t: &Tables, id: u16) -> Option<Item> {
    let (category, id) = category_item(&CATEGORIES, id)?;
    let name = lookup(t.item_overrides, id).or_else(|| lookup(tables::ITEMS.rows(), id));
    if name == Some(EMPTY_EQUIPMENT) {
        return None;
    }
    Some(Item {
        id: u32::from(id),
        category,
        name: name.map(str::to_owned),
    })
}

fn persona(entry: &[u8]) -> Option<Persona> {
    let core = persona_entry(entry, tables::SKILLS.rows())?;
    let id = core.id;
    let party = PARTY_PERSONAS.iter().find(|(p, _, _)| *p == id);
    Some(Persona {
        id: u32::from(id),
        name: party
            .map(|(_, name, _)| *name)
            .or_else(|| lookup(tables::PERSONAS.rows(), id))
            .map(str::to_owned),
        arcana: party
            .map(|(_, _, arcana)| *arcana)
            .or_else(|| {
                lookup_u8(tables::PERSONA_ARCANA.rows(), id)
                    .and_then(|i| tables::ARCANA_NAMES.rows().get(usize::from(i)).copied())
            })
            .map(str::to_owned),
        level: u32::from(*entry.get(PERSONA_LEVEL)?).min(MAX_LEVEL),
        experience: u32_le(entry, PERSONA_EXPERIENCE)?.min(MAX_EXPERIENCE),
        trait_: None,
        skills: core.skills,
        stats: core.stats,
        stat_boosts: core.stat_boosts,
    })
}

fn member(t: &Tables, blocks: &Blocks, id: u16, block: u32, who: PartyMember) -> Option<Member> {
    let unit = blocks.get(block)?;
    if u16_le(unit, UNIT_ID)? != id {
        return None;
    }
    let first = persona(unit.get(UNIT_PERSONAS..UNIT_PERSONAS + PERSONA_SIZE)?);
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
        vitals: Vitals::capped(
            level,
            experience,
            u32_le(unit, UNIT_HP)?,
            u32_le(unit, UNIT_SP)?,
        ),
        hp_bonus: bonus(UNIT_HP_BONUS),
        sp_bonus: bonus(UNIT_SP_BONUS),
        theurgies: special
            .iter()
            .filter(|&&skill| skill < TRAIT_FIRST_ID)
            .map(|&skill| Named::from_table(tables::SKILLS.rows(), skill))
            .collect(),
        traits: special
            .iter()
            .filter(|&&skill| skill >= TRAIT_FIRST_ID)
            .map(|&skill| Named::from_table(tables::SKILLS.rows(), skill))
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

fn stock(blocks: &Blocks, story: Story) -> Vec<Persona> {
    let block = match story {
        Story::Main => UNIT_BLOCK,
        Story::EpisodeAigis => UNIT_BLOCK + AIGIS_UNIT_OFFSET,
    };
    persona::stock(blocks.get(block), UNIT_PERSONAS, persona)
}

fn social_stats(blocks: &Blocks) -> Vec<SocialStat> {
    let Some(block) = blocks.get(SOCIAL_STAT_BLOCK) else {
        return Vec::new();
    };
    SOCIAL
        .iter()
        .filter_map(|(stat, word, thresholds, titles)| {
            let points = u32_le(block, 4 * word)?;
            Some(social_stat(*stat, points, thresholds, titles))
        })
        .collect()
}

fn hangout_arcana(activity: u16) -> Option<&'static str> {
    let code = usize::from(activity.checked_sub(HANGOUT_BASE)?);
    SOCIAL_LINKS
        .iter()
        .enumerate()
        .filter(|(i, _)| !matches!(*i, DEATH | JUDGEMENT))
        .nth(code)
        .filter(|_| code > 0)
        .map(|(_, (arcana, _))| *arcana)
}

fn hangouts(blocks: &Blocks) -> Vec<Hangout> {
    let Some(block) = blocks.get(DIARY_BLOCK) else {
        return Vec::new();
    };
    let slots = [(0, HangoutTime::Daytime), (2, HangoutTime::Evening)];
    (0..MAX_DIARY_DAYS)
        .flat_map(|day| slots.map(|(offset, time)| (day, offset, time)))
        .filter_map(|(day, offset, time)| {
            let arcana = hangout_arcana(u16_le(block, 4 * day + offset)?)?;
            Some(Hangout {
                day_index: day as u32,
                time,
                arcana: arcana.to_owned(),
            })
        })
        .collect()
}

fn social_links(blocks: &Blocks, hangouts: &[Hangout]) -> Vec<SocialLink> {
    let Some(block) = blocks.get(SOCIAL_LINK_BLOCK) else {
        return Vec::new();
    };
    SOCIAL_LINKS
        .iter()
        .enumerate()
        .filter_map(|(i, (arcana, name))| {
            let rank = u32_le(block, 4 * (SOCIAL_LINK_FIRST_WORD + 2 * i))? & 0xff;
            (1..=MAX_SOCIAL_LINK_RANK)
                .contains(&rank)
                .then(|| SocialLink {
                    arcana: (*arcana).to_owned(),
                    name: (*name).to_owned(),
                    rank,
                    days_spent: hangouts.iter().filter(|h| h.arcana == *arcana).count() as u32,
                })
        })
        .collect()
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
            .rows()
            .iter()
            .find(|(s, _, _)| usize::from(*s) == slot)
    };
    for (slot, &status) in statuses.iter().enumerate() {
        if !matches!(status, 0 | 1 | 3) || (status != 0 && known(slot).is_none()) {
            return None;
        }
    }
    let mut started = Vec::new();
    for &(slot, number, title) in tables::REQUESTS.rows() {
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
        total: tables::REQUESTS.rows().len() as u32,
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
            (0..MAX_ACTIVE_PARTY)
                .map_while(|i| u16_le(block, 2 * i).filter(|&id| id != 0))
                .filter_map(|id| MEMBERS.iter().find(|(m, _, _)| *m == id).map(|m| m.2))
                .filter(|who| party.iter().any(|m| m.member == *who))
                .collect()
        })
        .unwrap_or_default();
    let (inventory, recent_items) =
        inventory(blocks.get(ITEM_BLOCK), &CATEGORIES, RECENT_ITEMS, |id| {
            item(&t, id)
        });
    let hangouts = if main { hangouts(blocks) } else { Vec::new() };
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
            social_links(blocks, &hangouts)
        } else {
            Vec::new()
        },
        hangouts,
        roster: Roster {
            party,
            active_party,
            persona_stock: stock(blocks, story),
            compendium: compendium(
                blocks.get(COMPENDIUM_BLOCK),
                tables::PERSONA_ARCANA.rows(),
                |id| Named::from_table(tables::PERSONAS.rows(), id).name,
            ),
            inventory,
            recent_items,
        },
        requests: main.then(|| requests(blocks)).flatten(),
        job_earnings: main
            .then(|| blocks.get(COUNTER_BLOCK))
            .flatten()
            .and_then(|block| u32_le(block, 4 * JOB_EARNINGS_COUNTER))
            .map(|yen| yen.min(MAX_MONEY)),
        records: blocks
            .get(COUNTER_BLOCK)
            .map(|block| records::read(block, story)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::gvas::{EngineVersion, SaveGame, TypeName};
    use crate::games::shared::test_bytes::{put_u16, put_u32};

    const MAIN_CLASS: &str = "/Script/xrd777.UMyMainSaveGame";
    const EPISODE_CLASS: &str = "/Script/xrd777.AstreaSaveGame";
    const UNIT_BYTES: usize = 0x2c0;
    const ASTREA_BOW: u16 = 49;

    fn int(name: &str, index: u32, value: i64) -> Property {
        Property {
            name: name.to_owned(),
            array_index: index,
            type_name: TypeName {
                name: "IntProperty".to_owned(),
                params: Vec::new(),
            },
            value: Value::Int(value),
        }
    }

    fn save_game(class: &str, properties: Vec<Property>) -> SaveGame {
        SaveGame {
            header: gvas::Header {
                save_game_version: 2,
                ue4_version: 522,
                ue5_version: None,
                engine: EngineVersion {
                    major: 4,
                    minor: 27,
                    patch: 2,
                    changelist: 0,
                    branch: String::new(),
                },
                custom_versions: Vec::new(),
                save_class: class.to_owned(),
            },
            properties,
            unknown_values: 0,
            trailing_bytes: 0,
            complete: true,
        }
    }

    fn header_of(class: &str) -> Header {
        let mut fields = vec![
            int("PlayerLevel", 0, 45),
            int("Month", 0, 4),
            int("Day", 0, 7),
        ];
        fields.extend(
            b"Makoto"
                .iter()
                .zip(0..)
                .map(|(&b, i)| int("FirstName", i, i64::from(b))),
        );
        let header = Property {
            name: HEADER_PROPERTY.to_owned(),
            array_index: 0,
            type_name: TypeName {
                name: "StructProperty".to_owned(),
                params: Vec::new(),
            },
            value: Value::Struct(fields),
        };
        super::header(&save_game(class, vec![header])).expect("header reads")
    }

    #[test]
    fn header_tells_the_two_stories_apart() {
        let main = header_of(MAIN_CLASS);
        assert_eq!(main.story, Story::Main);
        assert_eq!(main.level, 45);
        assert_eq!(main.first_name.as_deref(), Some("Makoto"));
        assert_eq!(main.date.map(|d| (d.month, d.day)), Some((4, 7)));
        assert_eq!(header_of(EPISODE_CLASS).story, Story::EpisodeAigis);
    }

    #[test]
    fn words_keep_negative_ints_as_bits() {
        let area = vec![
            int(AREA_PROPERTY, 0, 5),
            int(AREA_PROPERTY, 1, -1),
            int(AREA_PROPERTY, 2, i64::from(i32::MIN)),
        ];
        let words = words(&save_game(MAIN_CLASS, area)).expect("words read");
        assert_eq!(words, [5, 0xffff_ffff, 0x8000_0000]);
    }

    fn area(list: &[(u32, Vec<u8>)]) -> Vec<u32> {
        let mut words = vec![0];
        for (id, bytes) in list {
            words.extend([*id, 0, bytes.len() as u32]);
            words.extend(
                bytes
                    .chunks(4)
                    .map(|chunk| chunk.iter().rev().fold(0, |w, &b| (w << 8) | u32::from(b))),
            );
        }
        words.push(TERMINATOR);
        words
    }

    #[test]
    fn current_reads_money_and_the_protagonist() {
        let mut unit = vec![0; UNIT_BYTES];
        put_u16(&mut unit, UNIT_ID, 1);
        put_u16(&mut unit, UNIT_LEVEL, 33);
        put_u32(&mut unit, UNIT_HP, 250);
        let words = area(&[
            (MONEY_BLOCK, 98_765u32.to_le_bytes().to_vec()),
            (UNIT_BLOCK, unit),
        ]);
        let blocks = Blocks::read(&words).expect("blocks read");
        let current = current(&blocks, 1, Story::Main).expect("current reads");
        assert_eq!(current.money, 98_765);
        let protagonist = &current.roster.party[0];
        assert_eq!(protagonist.member, PartyMember::Protagonist);
        assert_eq!(protagonist.vitals.level, 33);
        assert_eq!(protagonist.vitals.hp, 250);
    }

    #[test]
    fn hangouts_count_the_days_spent_per_social_link() {
        assert_eq!(hangout_arcana(HANGOUT_BASE), None);
        assert_eq!(hangout_arcana(HANGOUT_BASE + 1), Some("Magician"));
        assert_eq!(hangout_arcana(HANGOUT_BASE + 13), Some("Temperance"));
        assert_eq!(hangout_arcana(HANGOUT_BASE + 18), Some("Sun"));
        assert_eq!(hangout_arcana(HANGOUT_BASE + 19), Some("Aeon"));
        assert_eq!(hangout_arcana(HANGOUT_BASE + 20), None);
        let mut diary = vec![0; 4 * MAX_DIARY_DAYS];
        put_u16(&mut diary, 4 * 22, HANGOUT_BASE + 1);
        put_u16(&mut diary, 4 * 23, HANGOUT_BASE + 1);
        put_u16(&mut diary, 4 * 23 + 2, HANGOUT_BASE + 15);
        let mut links = vec![0; 200];
        put_u32(&mut links, 4 * (SOCIAL_LINK_FIRST_WORD + 2), 4);
        let words = area(&[(DIARY_BLOCK, diary), (SOCIAL_LINK_BLOCK, links)]);
        let blocks = Blocks::read(&words).expect("blocks read");
        let hangouts = hangouts(&blocks);
        let evening = hangouts.last().expect("evening hangout");
        assert_eq!(hangouts.len(), 3);
        assert_eq!(evening.day_index, 23);
        assert_eq!(evening.time, HangoutTime::Evening);
        assert_eq!(evening.arcana, "Tower");
        let links = social_links(&blocks, &hangouts);
        assert_eq!(links.len(), 1);
        assert_eq!((links[0].rank, links[0].days_spent), (4, 2));
    }

    #[test]
    fn truncated_blocks_never_give_a_current_save() {
        let mut unit = vec![0; UNIT_BYTES];
        put_u16(&mut unit, UNIT_ID, 1);
        let words = area(&[(MONEY_BLOCK, vec![1, 0, 0, 0]), (UNIT_BLOCK, unit)]);
        let reads = |words: &[u32]| {
            Blocks::read(words)
                .and_then(|blocks| current(&blocks, 1, Story::Main))
                .is_some()
        };
        assert!(reads(&words));
        for cut in 0..words.len() - 1 {
            assert!(!reads(&words[..cut]), "cut at {cut} parsed");
        }
    }

    #[test]
    fn episode_aigis_renames_its_items() {
        let name = |story| item(&tables_for(story), ASTREA_BOW).and_then(|i| i.name);
        assert_eq!(name(Story::Main).as_deref(), Some("Heavenly Windbow"));
        assert_eq!(
            name(Story::EpisodeAigis).as_deref(),
            Some("Longbow of Sorrow")
        );
    }

    #[test]
    fn decrypt_restores_the_gvas_magic() {
        let plain = b"GVAS\x02\x00\x00\x00".to_vec();
        let swap = |b: u8| ((b >> 4) & 3) | ((b & 3) << 4) | (b & 0xcc);
        let mut sealed: Vec<u8> = plain
            .iter()
            .enumerate()
            .map(|(i, &b)| swap(b) ^ KEY[i % KEY.len()])
            .collect();
        decrypt(&mut sealed);
        assert_eq!(sealed, plain);
    }
}
