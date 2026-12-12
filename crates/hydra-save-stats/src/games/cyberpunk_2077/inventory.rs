//! The `inventory` node: every item V and V's stash own.
//!
//! After the node id: sub-inventory count `u32`; per sub-inventory an id
//! `u64` (1 is the player) and an item count `u32`; per item an item header
//! followed by that item's `itemData` child node. The header is the item id:
//! TweakDB id `u64`, RNG seed `u32`, structure byte, unique counter `u16`, and
//! since 1.5 a flags byte (16 bytes; 15 before). The child node repeats the
//! header, then flags `u8` (1: quest item), creation time `u32`, a quantity
//! `u32` when the item stacks, and for gear the extended data: loot pool
//! `u64`, unknown `u32`, required level `f32`, then the root slot part.
//!
//! A slot part is an item header, an appearance name (packed string), its
//! attachment slot TweakDB id `u64`, a packed child count, the children (slot
//! parts again), an unknown `u32` and 16 bytes like the extended data above.
//! The root's children are what is attached to the item: weapon mods,
//! scopes, muzzles, clothing and cyberware mods, and the weapon's fixed parts.
//!
//! An item stacks when its structure byte has bit 2, or when the byte is 0
//! and the seed is 2. It is gear (has extended data) with bit 1, or byte 0 and
//! any other seed.
//!
//! Sources (facts only): CyberCAT `InventoryParser`/`ItemDataParser` (MIT),
//! WolvenKit `InventoryHelper` (GPL-3.0, layout only). Every item of every
//! decoded corpus save frames exactly to its child node's end.

use crate::bytes::{i32_le, u32_le, u64_le};

use super::csav::Container;
use super::text::{packed_int, packed_string};

const MAX_SUB_INVENTORIES: usize = 4096;
/// Slot parts nest a level or two in practice.
const MAX_PART_DEPTH: u32 = 8;
const MAX_PART_CHILDREN: usize = 64;
const MAX_PARTS: usize = 256;

pub struct Item {
    pub tweak: u64,
    pub seed: u32,
    pub quantity: u32,
    pub stacks: bool,
    pub gear: bool,
    pub quest: bool,
    /// Everything attached below the item's root slot part, depth first.
    pub parts: Vec<Part>,
}

pub struct Part {
    pub tweak: u64,
    pub slot: u64,
}

pub struct SubInventory {
    pub id: u64,
    pub items: Vec<Item>,
}

pub struct Inventory {
    pub subs: Vec<SubInventory>,
    /// Every header matched its child node, every item's data ended on its
    /// node's end, and the walk ended on the node end.
    pub consistent: bool,
}

pub fn read(save: &mut Container<'_>) -> Option<Inventory> {
    let index = save.find("inventory")?;
    let data = save.node_data(index)?;
    let base = save.nodes.get(index)?.offset;
    let children = save.children(index);
    let sub_count = usize::try_from(u32_le(&data, 4)?).ok()?;
    if sub_count > MAX_SUB_INVENTORIES {
        return None;
    }
    let mut cursor = 8;
    let mut child_index = 0;
    let mut consistent = true;
    let mut subs = Vec::with_capacity(sub_count);
    'subs: for _ in 0..sub_count {
        let (Some(id), Some(count)) = (
            u64_le(&data, cursor),
            u32_le(&data, cursor + 8).and_then(|count| usize::try_from(count).ok()),
        ) else {
            consistent = false;
            break;
        };
        cursor += 12;
        let mut sub = SubInventory {
            id,
            items: Vec::with_capacity(count.min(children.len())),
        };
        for _ in 0..count {
            let Some(node) = children
                .get(child_index)
                .and_then(|&child| save.nodes.get(child).map(|node| (child, node)))
            else {
                consistent = false;
                subs.push(sub);
                break 'subs;
            };
            let (child, node) = node;
            child_index += 1;
            let Some(start) = node.offset.checked_sub(base) else {
                consistent = false;
                subs.push(sub);
                break 'subs;
            };
            let header_len = start.saturating_sub(cursor);
            let end = start.saturating_add(node.size);
            match read_item(&data, cursor, start, end, child, header_len) {
                Some((item, exact)) => {
                    consistent &= exact;
                    sub.items.push(item);
                }
                None => consistent = false,
            }
            cursor = end;
        }
        subs.push(sub);
    }
    if cursor != data.len() {
        consistent = false;
    }
    Some(Inventory { subs, consistent })
}

/// The item and whether its data ended exactly on the child node's end.
fn read_item(
    data: &[u8],
    header: usize,
    start: usize,
    end: usize,
    child: usize,
    header_len: usize,
) -> Option<(Item, bool)> {
    if !(header_len == 15 || header_len == 16) || end > data.len() {
        return None;
    }
    if usize::try_from(i32_le(data, start)?).ok()? != child {
        return None;
    }
    let body = start + 4;
    // The child repeats the header; a mismatch means the framing is off.
    if data.get(header..header + header_len)? != data.get(body..body + header_len)? {
        return None;
    }
    let tweak = u64_le(data, body)?;
    let seed = u32_le(data, body + 8)?;
    let structure = *data.get(body + 12)?;
    let after = body + header_len;
    let flags = *data.get(after)?;
    let stacks = structure & 2 != 0 || (structure == 0 && seed == 2);
    let gear = structure & 1 != 0 || (structure == 0 && seed != 2);
    let mut cursor = after + 5;
    let quantity = if stacks {
        let quantity = u32_le(data, cursor)?;
        cursor += 4;
        quantity
    } else {
        1
    };
    let mut parts = Vec::new();
    let exact = if gear {
        // Loot pool, unknown, required level; then the root slot part.
        let mut at = cursor + 16;
        let item = data.get(..end)?;
        let mut walker = PartWalker {
            data: item,
            header_len,
            parts: &mut parts,
        };
        let exact = walker.part(&mut at, 0).is_some() && at == end;
        if !exact {
            parts.clear();
        }
        exact
    } else {
        cursor == end
    };
    Some((
        Item {
            tweak,
            seed,
            quantity,
            stacks,
            gear,
            quest: flags & 1 != 0,
            parts,
        },
        exact,
    ))
}

struct PartWalker<'d, 'p> {
    data: &'d [u8],
    header_len: usize,
    parts: &'p mut Vec<Part>,
}

impl PartWalker<'_, '_> {
    /// Reads one slot part at `cursor`; the root (depth 0) is the item itself
    /// and is not listed.
    fn part(&mut self, cursor: &mut usize, depth: u32) -> Option<()> {
        if depth > MAX_PART_DEPTH {
            return None;
        }
        let tweak = u64_le(self.data, *cursor)?;
        *cursor = cursor.checked_add(self.header_len)?;
        packed_string(self.data, cursor, 512)?;
        let slot = u64_le(self.data, *cursor)?;
        *cursor += 8;
        let count = usize::try_from(packed_int(self.data, cursor)?).ok()?;
        if count > MAX_PART_CHILDREN {
            return None;
        }
        if depth > 0 {
            if self.parts.len() >= MAX_PARTS {
                return None;
            }
            self.parts.push(Part { tweak, slot });
        }
        for _ in 0..count {
            self.part(cursor, depth + 1)?;
        }
        // Unknown `u32`, then loot pool, unknown and required level.
        *cursor = cursor.checked_add(20)?;
        (*cursor <= self.data.len()).then_some(())
    }
}
