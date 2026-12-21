use serde::Serialize;

use super::document::{CategoryTotal, Inventory, MAX_ITEMS, Named, Stats};
#[cfg(feature = "schemas")]
use super::document::{MAX_ID, MAX_TEXT};
use super::{lookup_u8, threshold_rank};
use crate::bytes::u16_le;

pub const MAX_DAY: u32 = 400;
pub const MAX_LEVEL: u32 = 99;
pub const MAX_MONEY: u32 = 9_999_999;
pub const MAX_EXPERIENCE: u32 = 99_999_999;
pub const MAX_HP: u32 = 9_999;
pub const MAX_SOCIAL_POINTS: u32 = 9_999;
#[cfg(feature = "schemas")]
pub const MAX_SOCIAL_RANK: u8 = 6;
#[cfg(feature = "schemas")]
pub const MAX_PARTY_MEMBERS: usize = 12;
pub const MAX_PERSONA_SLOTS: usize = 12;
pub const MAX_SKILLS: usize = 8;
pub const MAX_COMPENDIUM: usize = 464;
#[cfg(feature = "schemas")]
pub const MAX_ITEM_COUNT: u32 = 255;
pub const MAX_RECENT_ITEMS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Sunday,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SocialStat<K> {
    pub stat: K,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub points: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_SOCIAL_RANK)))]
    pub rank: u8,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_SOCIAL_POINTS)))]
    pub next_rank_at: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EXPERIENCE)))]
    pub experience: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub hp: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_HP)))]
    pub sp: u32,
}

impl Vitals {
    pub fn capped(level: u32, experience: u32, hp: u32, sp: u32) -> Self {
        Self {
            level: level.min(MAX_LEVEL),
            experience: experience.min(MAX_EXPERIENCE),
            hp: hp.min(MAX_HP),
            sp: sp.min(MAX_HP),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Persona {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ID)))]
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub arcana: Option<String>,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_LEVEL)))]
    pub level: u32,
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_EXPERIENCE)))]
    pub experience: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "trait")]
    pub trait_: Option<Named>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_SKILLS)))]
    pub skills: Vec<Named>,
    pub stats: Stats,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stat_boosts: Option<Stats>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Compendium {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_COMPENDIUM)))]
    pub registered: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_COMPENDIUM)))]
    pub personas: Vec<Named>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Item<C> {
    #[cfg_attr(feature = "schemas", schemars(range(max = MAX_ID)))]
    pub id: u32,
    pub category: C,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnedItem<C> {
    #[serde(flatten)]
    pub item: Item<C>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_ITEM_COUNT)))]
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Roster<M, P, C> {
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY_MEMBERS)))]
    pub party: Vec<M>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PARTY_MEMBERS)))]
    pub active_party: Vec<P>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_PERSONA_SLOTS)))]
    pub persona_stock: Vec<Persona>,
    pub compendium: Compendium,
    pub inventory: Inventory<C, OwnedItem<C>>,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_RECENT_ITEMS)))]
    pub recent_items: Vec<Item<C>>,
}

pub const PERSONA_SIZE: usize = 0x30;
const PERSONA_VALID: u16 = 1;
const PERSONA_ID: usize = 2;
const PERSONA_SKILLS: usize = 0x0c;
const PERSONA_STATS: usize = 0x1c;
const PERSONA_BONUS_STATS: [usize; 2] = [0x21, 0x26];
const STAT_COUNT: usize = 5;
const STAT_CAP: u32 = 99;
const ITEM_INDEX_BITS: u16 = 12;
const ITEM_INDEX_MASK: u16 = 0xfff;
const RECENT_ITEM_STRIDE: usize = 4;

pub struct PersonaEntry {
    pub id: u16,
    pub skills: Vec<Named>,
    pub stats: Stats,
    pub stat_boosts: Option<Stats>,
}

pub fn persona_entry(entry: &[u8], skills: &[(u16, &str)]) -> Option<PersonaEntry> {
    let flags = u16_le(entry, 0)?;
    let id = u16_le(entry, PERSONA_ID)?;
    if flags & PERSONA_VALID == 0 || id == 0 {
        return None;
    }
    let skills = (0..MAX_SKILLS)
        .filter_map(|i| u16_le(entry, PERSONA_SKILLS + 2 * i))
        .filter(|&skill| skill != 0)
        .map(|skill| Named::from_table(skills, skill))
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
    let total: Vec<u32> = base
        .iter()
        .zip(&bonus)
        .map(|(a, b)| (a + b).min(STAT_CAP))
        .collect();
    Some(PersonaEntry {
        id,
        skills,
        stats: Stats::capped(&total),
        stat_boosts: bonus.iter().any(|&v| v > 0).then(|| Stats::capped(&bonus)),
    })
}

pub fn stock(
    unit: Option<&[u8]>,
    start: usize,
    persona: impl Fn(&[u8]) -> Option<Persona>,
) -> Vec<Persona> {
    let Some(unit) = unit else {
        return Vec::new();
    };
    (0..MAX_PERSONA_SLOTS)
        .filter_map(|slot| {
            let at = start + slot * PERSONA_SIZE;
            unit.get(at..at + PERSONA_SIZE).and_then(&persona)
        })
        .collect()
}

pub fn compendium(
    block: Option<&[u8]>,
    arcana: &[(u16, u8)],
    name: impl Fn(u16) -> Option<String>,
) -> Compendium {
    let entries = block.map_or(0, |block| block.len() / PERSONA_SIZE);
    let personas: Vec<Named> = (1..entries.min(MAX_COMPENDIUM))
        .filter_map(|index| {
            let entry = block?.get(index * PERSONA_SIZE..(index + 1) * PERSONA_SIZE)?;
            let id = u16::try_from(index).ok()?;
            let valid = u16_le(entry, 0)? & PERSONA_VALID != 0
                && u16_le(entry, PERSONA_ID)? == id
                && lookup_u8(arcana, id).is_some();
            valid.then(|| Named {
                id: u32::from(id),
                name: name(id),
            })
        })
        .collect();
    Compendium {
        registered: personas.len() as u32,
        personas,
    }
}

pub fn social_stat<K>(stat: K, points: u32, thresholds: &[u32], titles: &[&str]) -> SocialStat<K> {
    let points = points.min(MAX_SOCIAL_POINTS);
    let rank = threshold_rank(points, thresholds);
    SocialStat {
        stat,
        points,
        rank,
        title: titles
            .get(usize::from(rank) - 1)
            .map_or_else(String::new, |title| (*title).to_owned()),
        next_rank_at: thresholds.get(usize::from(rank)).copied(),
    }
}

pub fn category_item<C: Copy>(categories: &[(C, usize, usize)], id: u16) -> Option<(C, u16)> {
    if id == 0 {
        return None;
    }
    let (category, _, size) = categories.get(usize::from(id >> ITEM_INDEX_BITS))?;
    (usize::from(id & ITEM_INDEX_MASK) < *size).then_some((*category, id))
}

pub fn inventory<C: Copy>(
    block: Option<&[u8]>,
    categories: &[(C, usize, usize)],
    recent_start: usize,
    item: impl Fn(u16) -> Option<Item<C>>,
) -> (Inventory<C, OwnedItem<C>>, Vec<Item<C>>) {
    let mut out = Inventory::default();
    let Some(block) = block else {
        return (out, Vec::new());
    };
    for (index, &(category, offset, size)) in categories.iter().enumerate() {
        let mut total = CategoryTotal {
            category,
            distinct: 0,
            total: 0,
        };
        for local in 0..size {
            let count = block.get(offset + local).copied().unwrap_or(0);
            if count == 0 {
                continue;
            }
            total.distinct += 1;
            total.total += u32::from(count);
            let id = ((index as u16) << ITEM_INDEX_BITS) | local as u16;
            if out.items.len() < MAX_ITEMS
                && let Some(item) = item(id)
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
        .filter_map(|i| u16_le(block, recent_start + RECENT_ITEM_STRIDE * i))
        .filter_map(&item)
        .collect();
    (out, recent)
}
