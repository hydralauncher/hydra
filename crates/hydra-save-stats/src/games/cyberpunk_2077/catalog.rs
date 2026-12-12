//! Lookups into the generated name tables in `names.rs`.

use super::doc::{ItemKind, Quality};
use super::names::{
    ATTACHMENT_SLOTS, FAST_TRAVEL_NAMES, FAST_TRAVEL_POINTS, ITEM_IDS, ITEM_INFO, ITEM_KINDS,
    ITEM_NAME_ENDS, ITEM_NAMES, ITEM_QUALITIES, PERK_NAMES, QUEST_TITLES,
};

/// What the public tables know about one item record.
#[derive(Clone, Copy, Default)]
pub struct ItemRecord {
    pub name: Option<&'static str>,
    pub kind: Option<ItemKind>,
    /// The record's fixed tier and plus level; `None` when the game rolls it.
    pub quality: Option<(Quality, u8)>,
}

pub fn item(id: u64) -> ItemRecord {
    let Ok(index) = ITEM_IDS.binary_search(&id) else {
        return ItemRecord::default();
    };
    let start = index
        .checked_sub(1)
        .and_then(|previous| ITEM_NAME_ENDS.get(previous))
        .map_or(0, |&end| end as usize);
    let end = ITEM_NAME_ENDS.get(index).map_or(start, |&end| end as usize);
    let info = ITEM_INFO.get(index).copied().unwrap_or(0);
    ItemRecord {
        name: ITEM_NAMES.get(start..end).filter(|name| !name.is_empty()),
        kind: usize::from(info & 0x0f)
            .checked_sub(1)
            .and_then(|kind| ITEM_KINDS.get(kind))
            .and_then(|kind| ItemKind::from_class(kind)),
        quality: usize::from(info >> 4)
            .checked_sub(1)
            .and_then(|quality| ITEM_QUALITIES.get(quality))
            .and_then(|quality| Quality::from_record(quality)),
    }
}

pub fn item_name(id: u64) -> Option<&'static str> {
    item(id).name
}

pub fn perk_name(id: &str) -> Option<&'static str> {
    PERK_NAMES
        .binary_search_by(|(perk, _)| (*perk).cmp(id))
        .ok()
        .and_then(|index| PERK_NAMES.get(index))
        .map(|(_, name)| *name)
}

/// A fast-travel point's record name (without `FastTravelPoints.`) and its
/// Phantom Liberty flag.
pub fn fast_travel_point(id: u64) -> Option<(&'static str, bool)> {
    let index = FAST_TRAVEL_POINTS
        .binary_search_by_key(&id, |(point, _, _)| *point)
        .ok()?;
    let (_, name, expansion) = FAST_TRAVEL_POINTS.get(index)?;
    Some((
        name.strip_prefix("FastTravelPoints.").unwrap_or(name),
        *expansion,
    ))
}

pub fn fast_travel_name(id: u64) -> Option<&'static str> {
    let index = FAST_TRAVEL_NAMES
        .binary_search_by_key(&id, |(point, _)| *point)
        .ok()?;
    FAST_TRAVEL_NAMES.get(index).map(|(_, name)| *name)
}

/// The quest titles for a quest id a save lists (several for some ids).
pub fn quest_titles(id: &str) -> impl Iterator<Item = &'static str> {
    let start = QUEST_TITLES.partition_point(|(quest, _)| *quest < id);
    QUEST_TITLES
        .get(start..)
        .unwrap_or(&[])
        .iter()
        .take_while(move |(quest, _)| *quest == id)
        .map(|(_, title)| *title)
}

/// An attachment slot's record name without `AttachmentSlots.`.
pub fn attachment_slot(id: u64) -> Option<&'static str> {
    let index = ATTACHMENT_SLOTS
        .binary_search_by_key(&id, |(slot, _)| *slot)
        .ok()?;
    let (_, name) = ATTACHMENT_SLOTS.get(index)?;
    Some(name.strip_prefix("AttachmentSlots.").unwrap_or(name))
}
