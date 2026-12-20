use super::document::{
    Archetype, CategoryTotal, Current, Date, Difficulty, Element, EnemyKills, Equipment, Follower,
    Inventory, ItemCategory, MAX_ACTIVE_PARTY, MAX_ARCHETYPE_RANK, MAX_ARCHETYPES, MAX_COUNT,
    MAX_DAY, MAX_ELECTION_RANK, MAX_ENEMY_KINDS, MAX_EXPERIENCE, MAX_FOLLOWER_RANK, MAX_HP,
    MAX_ITEMS, MAX_LEVEL, MAX_MONEY, MAX_MONTH, MAX_MONTH_DAY, MAX_NEW_GAME_PLUS_CYCLE,
    MAX_QUEST_STEP, MAX_QUESTS, MAX_TEXT, Member, Milestones, Named, OwnedItem, PartyMember,
    Progress, Quest, QuestKind, QuestStatus, Records, Stats, Virtue, VirtueKind, Weekday,
};
use super::tables;
use crate::bytes::{u16_le, u32_le};
use crate::games::atlus::{lookup, threshold_rank};

const HEADER_DAY: usize = 0x08;
const HEADER_WEEKDAY: usize = 0x0c;
const HEADER_PLAY_TIME: usize = 0x54;
const HEADER_NAME: usize = 0x5c;
const HEADER_NAME_CHARS: usize = 30;
const BLOCKS_START: usize = 0x228;
const BLOCK_HEADER: usize = 8;
const MAX_BLOCKS: usize = 256;
const MAX_GROUP: u16 = 8;
const MAIN_GROUP: u16 = 1;

const CHARACTER_TAG: u16 = 2;
const PARTY_TAG: u16 = 3;
const INVENTORY_TAG: u16 = 4;
const MONEY_TAG: u16 = 5;
const VIRTUE_TAG: u16 = 9;
const FOLLOWER_TAG: u16 = 10;
const FLAG_TAG: u16 = 0;
const COUNTER_TAG: u16 = 1;
const QUEST_TAG: u16 = 13;
const ENEMY_KILLS_TAG: u16 = 8;

const QUEST_SIZE: usize = 24;
const QUEST_STATUS: usize = 0;
const QUEST_STEP: usize = 4;
const QUEST_ACCEPTED_DAY: usize = 8;
const QUEST_KIND_MAIN: u8 = 2;

const COUNTER_MAG: usize = 2;
const COUNTER_DIFFICULTY: usize = 44;
const COUNTER_ROUND: usize = 10;
const COUNTER_SOLO_READING: [usize; 7] = [64, 65, 66, 67, 68, 69, 117];
const COUNTER_DONATIONS: usize = 88;
const COUNTER_BOUNTIES: usize = 96;
const COUNTER_ELECTION_RANK: usize = 97;
const COUNTER_ELECTION_RANK_PREVIOUS: usize = 98;
const COUNTER_GALLICA: usize = 111;
const COUNTER_GLOSSARY: usize = 121;
const COUNTER_GROWTH: [usize; 5] = [143, 144, 145, 146, 147];
const COUNTER_CHOICE_MAG: usize = 151;
const COUNTER_ENEMIES: usize = 177;
const COUNTER_PINCHES: usize = 183;
const COUNTER_WEAKNESSES: usize = 186;
const COUNTER_AILMENTS: usize = 188;
const COUNTER_KNOCKOUTS: usize = 191;
const COUNTER_ELEMENTA: usize = 212;
const COUNTER_SYNTHESIS: usize = 213;
const COUNTER_MONEY_SKILLS: usize = 214;
const COUNTER_ONE_TURN_KILLS: usize = 215;
const COUNTER_ITEMS: usize = 239;
const COUNTER_QUESTS: usize = 244;
const COUNTER_FACE_STONE_MAG: usize = 246;
const COUNTER_GAUNTLET_MAG: usize = 247;

const FLAGS_STORY: [usize; 13] = [
    4463, 4467, 4484, 4512, 4520, 4535, 4556, 4571, 4577, 4599, 4609, 4614, 4615,
];
const FLAGS_COLISEUM: [usize; 9] = [6652, 6653, 6654, 6655, 6656, 6657, 6658, 6659, 6660];
const FLAG_COLISEUM_CHAMPION: usize = 6661;
const FLAGS_GAUNTLET: [usize; 11] = [
    7012, 7014, 7015, 7017, 7018, 7019, 7020, 7022, 7023, 7024, 7026,
];
const FLAGS_DEBATES: [usize; 8] = [8071, 8072, 8073, 8074, 8075, 8076, 8077, 8078];
const FLAGS_RELICS: [usize; 7] = [7460, 7461, 7462, 7463, 7464, 7465, 7466];

const FLAGS_SCENIC_VIEWS: std::ops::RangeInclusive<usize> = 7029..=7043;
const FLAGS_OPENING_ELEMENT: [(usize, Element); 3] = [
    (2365, Element::Fire),
    (2366, Element::Ice),
    (2367, Element::Electric),
];

const DIFFICULTIES: [Difficulty; 5] = [
    Difficulty::Storyteller,
    Difficulty::Easy,
    Difficulty::Normal,
    Difficulty::Hard,
    Difficulty::Regicide,
];

const CHARACTER_SIZE: usize = 5800;
const CHARACTER_ID: usize = 0x08;
const CHARACTER_MAX_HP: usize = 0x0c;
const CHARACTER_MAX_MP: usize = 0x10;
const CHARACTER_HP: usize = 0x14;
const CHARACTER_MP: usize = 0x18;
const CHARACTER_LEVEL: usize = 0x20;
const CHARACTER_EXPERIENCE: usize = 0x24;
const CHARACTER_STATS: usize = 0x2a;
const CHARACTER_ARCHETYPES: usize = 0x94;
const ARCHETYPE_SIZE: usize = 0x5c;
const ARCHETYPE_ID: usize = 0x08;
const ARCHETYPE_RANK: usize = 0x0c;
const MAX_ARCHETYPE_ID: u32 = 200;
const MASTERED_RANK: u32 = 20;
const CHARACTER_EQUIPMENT: usize = 0x1628;
const ITEMS_OFFSET: usize = 0xe00;
const EQUIPMENT_STRIDE: usize = 0x400;
const WEAPONS_PER_GROUP: u16 = 30;
const EMPTY_EQUIPMENT: &str = "Innocent ";
const WEAPON_GROUPS: [u8; 15] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 15, 16, 17];

const WEEKDAYS: [Weekday; 5] = [
    Weekday::Flamesday,
    Weekday::Watersday,
    Weekday::Arboursday,
    Weekday::Metalsday,
    Weekday::Idlesday,
];

const VIRTUES: [VirtueKind; 5] = [
    VirtueKind::Courage,
    VirtueKind::Wisdom,
    VirtueKind::Tolerance,
    VirtueKind::Eloquence,
    VirtueKind::Imagination,
];

const FOLLOWERS: [(u32, &str, u16); 14] = [
    (1, "Gallica", 4),
    (2, "Strohl", 9),
    (3, "Hulkenberg", 14),
    (4, "Heismay", 30),
    (5, "Junah", 47),
    (7, "Eupha", 51),
    (8, "Basilio", 55),
    (9, "Neuras", 27),
    (10, "Maria", 24),
    (11, "Catherina", 19),
    (12, "Alonzo", 35),
    (13, "Bardon", 38),
    (14, "Brigitta", 44),
    (15, "More", 1),
];

const MEMBERS: [(u32, Option<u32>, PartyMember); 7] = [
    (1, None, PartyMember::Protagonist),
    (2, Some(2), PartyMember::Strohl),
    (3, Some(3), PartyMember::Hulkenberg),
    (4, Some(4), PartyMember::Heismay),
    (5, Some(5), PartyMember::Junah),
    (6, Some(7), PartyMember::Eupha),
    (8, Some(8), PartyMember::Basilio),
];

const EQUIPMENT_TABLES: [(ItemCategory, &[(u16, &str)]); 4] = [
    (ItemCategory::Weapon, tables::WEAPONS),
    (ItemCategory::Armor, tables::ARMOR),
    (ItemCategory::SubArmor, tables::SUBARMOR),
    (ItemCategory::Accessory, tables::ACCESSORIES),
];

const ITEM_CATEGORIES: [ItemCategory; 7] = [
    ItemCategory::Consumable,
    ItemCategory::Treasure,
    ItemCategory::Ingredient,
    ItemCategory::Food,
    ItemCategory::Material,
    ItemCategory::KeyItem,
    ItemCategory::Other,
];

pub struct Header {
    pub play_seconds: u32,
    pub date: Date,
    pub name: Option<String>,
}

fn month_day(day_index: u32) -> (Option<u32>, Option<u32>) {
    usize::try_from(day_index)
        .ok()
        .and_then(|i| tables::DAYS.get(i))
        .filter(|(m, d)| {
            (1..=MAX_MONTH).contains(&u32::from(*m)) && (1..=MAX_MONTH_DAY).contains(&u32::from(*d))
        })
        .map_or((None, None), |&(m, d)| {
            (Some(u32::from(m)), Some(u32::from(d)))
        })
}

pub fn header(bytes: &[u8]) -> Option<Header> {
    let day_index = u32_le(bytes, HEADER_DAY)?;
    if day_index > MAX_DAY {
        return None;
    }
    let (month, day) = month_day(day_index);
    let name: String = (0..HEADER_NAME_CHARS)
        .map_while(|i| u32_le(bytes, HEADER_NAME + 4 * i))
        .take_while(|&c| c != 0)
        .filter_map(char::from_u32)
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    let name = name.trim().to_owned();
    Some(Header {
        play_seconds: u32_le(bytes, HEADER_PLAY_TIME)?,
        date: Date {
            day_index,
            month,
            day,
            weekday: u32_le(bytes, HEADER_WEEKDAY).and_then(|w| WEEKDAYS.get(w as usize).copied()),
        },
        name: (!name.is_empty()).then_some(name),
    })
}

pub struct Blocks<'a> {
    blocks: Vec<(u16, u16, &'a [u8])>,
}

impl<'a> Blocks<'a> {
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        let mut blocks = Vec::new();
        let mut at = BLOCKS_START;
        while blocks.len() < MAX_BLOCKS {
            let (Some(tag), Some(group), Some(size)) = (
                u16_le(bytes, at),
                u16_le(bytes, at + 2),
                u32_le(bytes, at + 4),
            ) else {
                break;
            };
            if group == 0 || group > MAX_GROUP {
                break;
            }
            let start = at + BLOCK_HEADER;
            let Some(data) = bytes.get(start..start + size as usize) else {
                break;
            };
            blocks.push((tag, group, data));
            at = start + size as usize;
        }
        let blocks = Self { blocks };
        blocks.get(CHARACTER_TAG)?;
        Some(blocks)
    }

    pub fn get(&self, tag: u16) -> Option<&'a [u8]> {
        self.blocks
            .iter()
            .find(|(t, g, _)| *t == tag && *g == MAIN_GROUP)
            .map(|(_, _, data)| *data)
    }
}

fn archetype_name(id: u32) -> Option<(&'static str, u8)> {
    let id = u16::try_from(id).ok()?;
    tables::ARCHETYPES
        .binary_search_by_key(&id, |(key, _, _)| *key)
        .ok()
        .map(|i| (tables::ARCHETYPES[i].1, tables::ARCHETYPES[i].2))
}

fn archetypes(record: &[u8]) -> Vec<Archetype> {
    let mut out = Vec::new();
    let mut at = CHARACTER_ARCHETYPES;
    while at + ARCHETYPE_SIZE <= record.len() && out.len() < MAX_ARCHETYPES {
        let Some(id) = u32_le(record, at + ARCHETYPE_ID) else {
            break;
        };
        if id == 0 || id > MAX_ARCHETYPE_ID {
            break;
        }
        out.push(Archetype {
            id,
            name: archetype_name(id).map(|(name, _)| name.to_owned()),
            rank: u32_le(record, at + ARCHETYPE_RANK)
                .unwrap_or(0)
                .min(MAX_ARCHETYPE_RANK),
        });
        at += ARCHETYPE_SIZE;
    }
    out
}

fn equipment_piece(value: u32, slot: usize) -> Option<Named> {
    let (_, table) = EQUIPMENT_TABLES.get(slot)?;
    if (value >> 12) as usize != slot {
        return None;
    }
    let index = (value & 0xfff) as u16;
    if index == 0 {
        return None;
    }
    let name = lookup(table, index);
    if name.is_some_and(|n| n.starts_with(EMPTY_EQUIPMENT)) {
        return None;
    }
    Some(Named {
        id: u32::from(index),
        name: name.map(str::to_owned),
    })
}

fn weapon_archetype(weapon: Option<&Named>, owned: &[Archetype]) -> Option<Archetype> {
    let index = u16::try_from(weapon?.id).ok()?;
    let group = *WEAPON_GROUPS.get(usize::from(index.checked_sub(1)? / WEAPONS_PER_GROUP))?;
    owned
        .iter()
        .filter(|a| archetype_name(a.id).is_some_and(|(_, g)| g == group))
        .max_by_key(|a| (a.rank, a.id))
        .cloned()
}

fn member(characters: &[u8], id: u32, who: PartyMember) -> Option<Member> {
    let at = id as usize * CHARACTER_SIZE;
    let record = characters.get(at..at + CHARACTER_SIZE)?;
    if u32_le(record, CHARACTER_ID)? != id {
        return None;
    }
    let stat = |i: usize| record.get(CHARACTER_STATS + i).copied().map(u32::from);
    let owned = archetypes(record);
    let piece = |slot: usize| {
        u32_le(record, CHARACTER_EQUIPMENT + 4 * slot).and_then(|v| equipment_piece(v, slot))
    };
    let equipment = Equipment {
        weapon: piece(0),
        armor: piece(1),
        sub_armor: piece(2),
        accessory: piece(3),
    };
    Some(Member {
        member: who,
        level: u32_le(record, CHARACTER_LEVEL)?.min(MAX_LEVEL),
        experience: u32_le(record, CHARACTER_EXPERIENCE)?.min(MAX_EXPERIENCE),
        hp: u32_le(record, CHARACTER_HP)?.min(MAX_HP),
        max_hp: u32_le(record, CHARACTER_MAX_HP)?.min(MAX_HP),
        mp: u32_le(record, CHARACTER_MP)?.min(MAX_HP),
        max_mp: u32_le(record, CHARACTER_MAX_MP)?.min(MAX_HP),
        stats: Stats {
            strength: stat(0)?,
            magic: stat(1)?,
            endurance: stat(2)?,
            agility: stat(3)?,
            luck: stat(4)?,
        },
        weapon_archetype: weapon_archetype(equipment.weapon.as_ref(), &owned),
        archetypes: owned,
        equipment,
    })
}

pub fn protagonist_level(blocks: &Blocks) -> Option<u32> {
    let characters = blocks.get(CHARACTER_TAG)?;
    member(characters, 1, PartyMember::Protagonist).map(|m| m.level)
}

fn follower_rank(block: Option<&[u8]>, id: u32) -> u32 {
    block
        .and_then(|b| u32_le(b, 4 * id as usize))
        .map_or(0, |v| v & 0xffff)
}

fn followers(block: Option<&[u8]>) -> Vec<Follower> {
    FOLLOWERS
        .iter()
        .filter_map(|&(id, name, archetype)| {
            let rank = follower_rank(block, id);
            (1..=MAX_FOLLOWER_RANK).contains(&rank).then(|| Follower {
                name: name.to_owned(),
                rank,
                archetype: archetype_name(u32::from(archetype)).map(|(n, _)| n.to_owned()),
            })
        })
        .collect()
}

fn virtues(block: Option<&[u8]>) -> Vec<Virtue> {
    let Some(block) = block else {
        return Vec::new();
    };
    VIRTUES
        .iter()
        .enumerate()
        .filter_map(|(i, kind)| {
            let points = u32::from(u16_le(block, 2 * i)?);
            let thresholds = &tables::VIRTUE_THRESHOLDS[i];
            let rank = threshold_rank(points, thresholds);
            Some(Virtue {
                virtue: *kind,
                points,
                rank,
                title: tables::VIRTUE_TITLES[i][usize::from(rank) - 1].to_owned(),
                next_rank_at: thresholds.get(usize::from(rank)).copied(),
            })
        })
        .collect()
}

fn inventory(block: Option<&[u8]>) -> Inventory {
    let Some(block) = block else {
        return Inventory::default();
    };
    let mut out = Inventory::default();
    let add = |category: ItemCategory, id: u16, name: &str, at: usize, out: &mut Inventory| {
        let count = block.get(at).copied().unwrap_or(0);
        if count == 0 {
            return;
        }
        let index = match out.categories.iter().position(|c| c.category == category) {
            Some(index) => index,
            None => {
                out.categories.push(CategoryTotal {
                    category,
                    distinct: 0,
                    total: 0,
                });
                out.categories.len() - 1
            }
        };
        let total = &mut out.categories[index];
        total.distinct += 1;
        total.total += u32::from(count);
        if out.items.len() < MAX_ITEMS {
            out.items.push(OwnedItem {
                id: u32::from(id),
                category,
                name: name.to_owned(),
                count: u32::from(count),
            });
        }
    };
    for (slot, (category, table)) in EQUIPMENT_TABLES.iter().enumerate() {
        for &(id, name) in table
            .iter()
            .filter(|(_, n)| !n.starts_with(EMPTY_EQUIPMENT))
        {
            add(
                *category,
                id,
                name,
                slot * EQUIPMENT_STRIDE + usize::from(id),
                &mut out,
            );
        }
    }
    for &(id, name, kind) in tables::ITEMS {
        let category = ITEM_CATEGORIES
            .get(usize::from(kind))
            .copied()
            .unwrap_or(ItemCategory::Other);
        add(category, id, name, ITEMS_OFFSET + usize::from(id), &mut out);
    }
    out
}

fn counter(block: Option<&[u8]>, index: usize) -> u32 {
    block
        .and_then(|b| u32_le(b, 4 * index))
        .filter(|&value| value <= MAX_COUNT)
        .unwrap_or(0)
}

fn flag(block: &[u8], index: usize) -> bool {
    block
        .get(index / 8)
        .is_some_and(|byte| byte >> (index % 8) & 1 == 1)
}

fn progress(block: &[u8], flags: &[usize]) -> Progress {
    Progress {
        done: flags.iter().filter(|&&i| flag(block, i)).count() as u32,
        total: flags.len() as u32,
    }
}

fn quests(block: Option<&[u8]>) -> Vec<Quest> {
    let Some(block) = block else {
        return Vec::new();
    };
    tables::QUESTS
        .iter()
        .filter_map(|&(id, kind, name)| {
            let at = QUEST_SIZE * usize::from(id);
            let status = match u16_le(block, at + QUEST_STATUS)? {
                2 => QuestStatus::InProgress,
                3 => QuestStatus::ReadyToReport,
                4 => QuestStatus::Completed,
                6 => QuestStatus::Skipped,
                _ => return None,
            };
            let bounty_target = lookup(tables::BOUNTIES, id).map(str::to_owned);
            let kind = if bounty_target.is_some() {
                QuestKind::Bounty
            } else if kind == QUEST_KIND_MAIN {
                QuestKind::Main
            } else {
                QuestKind::Side
            };
            let accepted = u32_le(block, at + QUEST_ACCEPTED_DAY)
                .filter(|&d| d > 0 && d <= MAX_DAY)
                .map(|day_index| {
                    let (month, day) = month_day(day_index);
                    Date {
                        day_index,
                        month,
                        day,
                        weekday: None,
                    }
                });
            Some(Quest {
                id: u32::from(id),
                name: name.to_owned(),
                kind,
                status,
                step: u32::from(u16_le(block, at + QUEST_STEP)?).min(MAX_QUEST_STEP),
                accepted,
                bounty_target,
            })
        })
        .take(MAX_QUESTS)
        .collect()
}

fn records(counters: &[u8], quests: &[Quest]) -> Records {
    let count = |i| counter(Some(counters), i);
    let rank = |i| Some(count(i)).filter(|r| (1..=MAX_ELECTION_RANK).contains(r));
    Records {
        enemies_defeated: count(COUNTER_ENEMIES),
        weaknesses_exploited: count(COUNTER_WEAKNESSES),
        ailments_inflicted: count(COUNTER_AILMENTS),
        one_turn_kills: count(COUNTER_ONE_TURN_KILLS),
        pinches_overcome: count(COUNTER_PINCHES),
        knockouts_suffered: count(COUNTER_KNOCKOUTS),
        elementa_defeated: count(COUNTER_ELEMENTA),
        synthesis_skills_used: count(COUNTER_SYNTHESIS),
        money_spent_on_skills: count(COUNTER_MONEY_SKILLS),
        bounties_defeated: count(COUNTER_BOUNTIES),
        quests_accepted: count(COUNTER_QUESTS),
        quests_completed: quests
            .iter()
            .filter(|q| q.status == QuestStatus::Completed && q.kind != QuestKind::Main)
            .count() as u32,
        glossary_entries: count(COUNTER_GLOSSARY),
        items_obtained: count(COUNTER_ITEMS),
        gallica_consultations: count(COUNTER_GALLICA),
        solo_reading_sessions: COUNTER_SOLO_READING
            .iter()
            .map(|&i| count(i))
            .fold(0u32, u32::saturating_add)
            .min(MAX_COUNT),
        activist_donations: count(COUNTER_DONATIONS),
        mag_from_choices: count(COUNTER_CHOICE_MAG),
        mag_banked_in_face_stones: count(COUNTER_FACE_STONE_MAG),
        mag_spent_on_gauntlet_runner: count(COUNTER_GAUNTLET_MAG),
        election_rank: rank(COUNTER_ELECTION_RANK),
        previous_election_rank: rank(COUNTER_ELECTION_RANK_PREVIOUS),
        growth_item_boosts: Stats::capped(&COUNTER_GROWTH.map(count)),
    }
}

fn milestones(flags: &[u8]) -> Milestones {
    Milestones {
        story: progress(flags, &FLAGS_STORY),
        coliseum_ranks: progress(flags, &FLAGS_COLISEUM),
        coliseum_champion: flag(flags, FLAG_COLISEUM_CHAMPION),
        gauntlet_duels_won: progress(flags, &FLAGS_GAUNTLET),
        debates_won: progress(flags, &FLAGS_DEBATES),
        relics_found: progress(flags, &FLAGS_RELICS),
        scenic_views_seen: FLAGS_SCENIC_VIEWS.filter(|&i| flag(flags, i)).count() as u32,
    }
}

fn opening_element(flags: &[u8]) -> Option<Element> {
    FLAGS_OPENING_ELEMENT
        .iter()
        .find(|(index, _)| flag(flags, *index))
        .map(|(_, element)| *element)
}

fn enemy_kills(block: Option<&[u8]>) -> Vec<EnemyKills> {
    let mut kills: Vec<EnemyKills> = block
        .unwrap_or_default()
        .iter()
        .take(MAX_ENEMY_KINDS)
        .zip(0u16..)
        .filter(|&(&count, _)| count > 0)
        .filter_map(|(&count, id)| {
            Some(EnemyKills {
                id: u32::from(id),
                name: lookup(tables::ENEMIES.rows(), id)?.to_owned(),
                count: u32::from(count),
            })
        })
        .collect();
    kills.sort_by_key(|enemy| std::cmp::Reverse(enemy.count));
    kills
}

pub fn current(blocks: &Blocks, slot: u32, demo: bool) -> Option<Current> {
    let characters = blocks.get(CHARACTER_TAG)?;
    let follower_block = blocks.get(FOLLOWER_TAG);
    let party: Vec<Member> = MEMBERS
        .iter()
        .filter(|(_, follower, _)| follower.is_none_or(|f| follower_rank(follower_block, f) > 0))
        .filter_map(|&(id, _, who)| member(characters, id, who))
        .collect();
    let protagonist = party
        .iter()
        .find(|m| m.member == PartyMember::Protagonist)?;
    let archetypes_unlocked = protagonist.archetypes.len() as u32;
    let archetypes_mastered = protagonist
        .archetypes
        .iter()
        .filter(|a| a.rank >= MASTERED_RANK)
        .count() as u32;
    let counter_block = blocks.get(COUNTER_TAG);
    let quests = quests(blocks.get(QUEST_TAG));
    let active_party = blocks
        .get(PARTY_TAG)
        .map(|block| {
            (0..MAX_ACTIVE_PARTY)
                .filter_map(|i| u32_le(block, 4 * i))
                .filter_map(|id| MEMBERS.iter().find(|(m, _, _)| *m == id).map(|m| m.2))
                .filter(|who| party.iter().any(|m| m.member == *who))
                .collect()
        })
        .unwrap_or_default();
    Some(Current {
        slot,
        demo,
        money: blocks
            .get(MONEY_TAG)
            .and_then(|b| u32_le(b, 0))
            .unwrap_or(0)
            .min(MAX_MONEY),
        mag: counter_block
            .and_then(|b| u32_le(b, 4 * COUNTER_MAG))
            .unwrap_or(0)
            .min(MAX_MONEY),
        virtues: virtues(blocks.get(VIRTUE_TAG)),
        followers: followers(follower_block),
        archetypes_unlocked,
        archetypes_mastered,
        active_party,
        party,
        inventory: inventory(blocks.get(INVENTORY_TAG)),
        difficulty: counter_block
            .and_then(|b| u32_le(b, 4 * COUNTER_DIFFICULTY))
            .and_then(|d| DIFFICULTIES.get(d as usize).copied()),
        new_game_plus_cycle: counter(counter_block, COUNTER_ROUND).min(MAX_NEW_GAME_PLUS_CYCLE),
        records: counter_block.map(|b| records(b, &quests)),
        milestones: blocks.get(FLAG_TAG).map(milestones),
        opening_element: blocks.get(FLAG_TAG).and_then(opening_element),
        enemy_kills: enemy_kills(blocks.get(ENEMY_KILLS_TAG)),
        quests,
    })
}
