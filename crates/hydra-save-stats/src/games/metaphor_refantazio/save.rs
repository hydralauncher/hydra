use super::document::*;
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

const MAG_TAG: u16 = 1;
const CHARACTER_TAG: u16 = 2;
const PARTY_TAG: u16 = 3;
const INVENTORY_TAG: u16 = 4;
const MONEY_TAG: u16 = 5;
const VIRTUE_TAG: u16 = 9;
const FOLLOWER_TAG: u16 = 10;

const MAG_OFFSET: usize = 8;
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

pub fn header(bytes: &[u8]) -> Option<Header> {
    let day_index = u32_le(bytes, HEADER_DAY)?;
    if day_index > MAX_DAY {
        return None;
    }
    let (month, day) = usize::try_from(day_index)
        .ok()
        .and_then(|i| tables::DAYS.get(i))
        .filter(|(m, d)| (1..=12).contains(m) && (1..=31).contains(d))
        .map_or((None, None), |&(m, d)| {
            (Some(u32::from(m)), Some(u32::from(d)))
        });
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
        mag: blocks
            .get(MAG_TAG)
            .and_then(|b| u32_le(b, MAG_OFFSET))
            .unwrap_or(0)
            .min(MAX_MONEY),
        virtues: virtues(blocks.get(VIRTUE_TAG)),
        followers: followers(follower_block),
        archetypes_unlocked,
        archetypes_mastered,
        active_party,
        party,
        inventory: inventory(blocks.get(INVENTORY_TAG)),
    })
}
