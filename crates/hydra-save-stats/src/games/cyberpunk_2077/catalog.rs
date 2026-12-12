//! Lookups into the generated name tables in `names.rs`.

use super::doc::{ItemKind, Quality};
use super::names::{
    ITEM_INFO, ITEM_KINDS, ITEM_NAMES, ITEM_QUALITIES, attachment_slots, fast_travel_names,
    fast_travel_points, item_ids, item_name_ends, perk_names, quest_titles as raw_quest_titles,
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
    let Ok(index) = item_ids().binary_search(&id) else {
        return ItemRecord::default();
    };
    let ends = item_name_ends();
    let start = index
        .checked_sub(1)
        .and_then(|previous| ends.get(previous))
        .map_or(0, |&end| end as usize);
    let end = ends.get(index).map_or(start, |&end| end as usize);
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
    let table = perk_names();
    table
        .binary_search_by(|(perk, _)| (*perk).cmp(id))
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, name)| *name)
}

/// A fast-travel point's record name (without `FastTravelPoints.`) and its
/// Phantom Liberty flag.
pub fn fast_travel_point(id: u64) -> Option<(&'static str, bool)> {
    let table = fast_travel_points();
    let index = table
        .binary_search_by_key(&id, |(point, _, _)| *point)
        .ok()?;
    let (_, name, expansion) = table.get(index)?;
    Some((
        name.strip_prefix("FastTravelPoints.").unwrap_or(name),
        *expansion,
    ))
}

pub fn fast_travel_name(id: u64) -> Option<&'static str> {
    let table = fast_travel_names();
    let index = table.binary_search_by_key(&id, |(point, _)| *point).ok()?;
    table.get(index).map(|(_, name)| *name)
}

/// The quest titles for a quest id a save lists (several for some ids).
pub fn quest_titles(id: &str) -> impl Iterator<Item = &'static str> {
    let table = raw_quest_titles();
    let start = table.partition_point(|(quest, _)| *quest < id);
    table
        .get(start..)
        .unwrap_or(&[])
        .iter()
        .take_while(move |(quest, _)| *quest == id)
        .map(|(_, title)| *title)
}

/// An attachment slot's record name without `AttachmentSlots.`.
pub fn attachment_slot(id: u64) -> Option<&'static str> {
    let table = attachment_slots();
    let index = table.binary_search_by_key(&id, |(slot, _)| *slot).ok()?;
    let (_, name) = table.get(index)?;
    Some(name.strip_prefix("AttachmentSlots.").unwrap_or(name))
}
