//! An entity's native inventory: the bytes after its stream records.
//!
//! ```text
//! 2 bytes (00 00 or 6a 28), 01, 4-byte kind (a2 15 35 b6 for the player,
//! 0c 58 6a 71 for the horse), u16, u16 last unique id, u16 record count
//! per record:
//!   u16 item name, u16, u16 flags, 01 00 00 00 00 00, u8 sockets,
//!   flags & 0x4000 (enchanted): u16 enchantment name, u16 its ability
//!   u16 dye name, u16 dye ability
//!   quantity: u32 if flags & 0x2000, else u16
//!   f32 durability (-1 when the item has none)
//!   u8 n, n x (u16 modifier name, u32 value, u8 2)
//!   u16 unique id, u8 n, n x (u16 upgrade item name, u16, 00 00 01,
//!     u16 upgrade ability): the socketed runes and glyphs
//!   u8 n, n x u16 ability name (crafted and looted gear rolls)
//!   flags & 0x20: u16 mount category (the item is mounted on the body)
//!   flags & 0x8000: u8 n, n x u16 base ability (enchanted items)
//!   save version 66 and later: u16 0
//! then 01 00 00 00 00 00
//! ```
//!
//! The enchantment pair was found on the corpus: enchanted pieces carry the
//! runeword or glyphword name where other items carry the dye pair, and
//! the dye pair moves behind it.

use super::payload::Save;
use crate::bytes::{u16_le, u32_le};

const RECORD_MARK: [u8; 6] = [1, 0, 0, 0, 0, 0];

pub struct Item {
    pub name: String,
    pub quantity: u32,
    pub unique_id: u32,
    /// Negative when the item has no wear.
    pub durability: f32,
    pub sockets: u8,
    pub enchantment: Option<String>,
    pub dye: String,
    pub modifiers: Vec<(String, u32)>,
    /// Socketed upgrade item names.
    pub upgrades: Vec<String>,
    pub abilities: Vec<String>,
    pub mounted: Option<String>,
}

const MAX_LIST: usize = 64;

pub struct Inventory {
    pub items: Vec<Item>,
    pub complete: bool,
}

pub fn parse(save: &Save, tail: &[u8], save_version: u32) -> Option<Inventory> {
    if tail.get(2) != Some(&1) {
        return None;
    }
    let count = usize::from(u16_le(tail, 11)?);
    let padded = save_version >= 66;
    let mut items = Vec::with_capacity(count.min(tail.len() / 20));
    let mut at = 13usize;
    let mut complete = true;
    for _ in 0..count {
        match record(save, tail, at, padded) {
            Some((item, next)) => {
                items.push(item);
                at = next;
            }
            None => {
                complete = false;
                break;
            }
        }
    }
    complete &= tail.get(at..at + 6) == Some(&RECORD_MARK[..]);
    Some(Inventory { items, complete })
}

fn record(save: &Save, tail: &[u8], start: usize, padded: bool) -> Option<(Item, usize)> {
    if tail.get(start + 6..start + 12)? != RECORD_MARK {
        return None;
    }
    let name_of = |at: usize| u16_le(tail, at).map(|n| save.name_at(n).to_owned());
    let name = u16_le(tail, start)?;
    let flags = u16_le(tail, start + 4)?;
    let sockets = *tail.get(start + 12)?;
    let mut at = start + 13;
    let enchantment = if flags & 0x4000 != 0 {
        at += 4;
        Some(name_of(at - 4)?)
    } else {
        None
    };
    let dye = name_of(at)?;
    at += 4;
    let quantity = if flags & 0x2000 != 0 {
        at += 4;
        u32_le(tail, at - 4)?
    } else {
        at += 2;
        u32::from(u16_le(tail, at - 2)?)
    };
    let durability = f32::from_bits(u32_le(tail, at)?);
    at += 4;
    let modifier_count = usize::from(*tail.get(at)?);
    let mut modifiers = Vec::with_capacity(modifier_count.min(MAX_LIST));
    for index in 0..modifier_count {
        let entry = at + 1 + index * 7;
        let value = u32_le(tail, entry + 2)?;
        if modifiers.len() < MAX_LIST {
            modifiers.push((name_of(entry)?, value));
        }
    }
    at += 1 + modifier_count * 7;
    let unique_id = u32::from(u16_le(tail, at)?);
    let upgrade_count = usize::from(*tail.get(at + 2)?);
    let mut upgrades = Vec::with_capacity(upgrade_count.min(MAX_LIST));
    for index in 0..upgrade_count.min(MAX_LIST) {
        upgrades.push(name_of(at + 3 + index * 9)?);
    }
    at += 3 + upgrade_count * 9;
    let ability_count = usize::from(*tail.get(at)?);
    let mut abilities = Vec::with_capacity(ability_count.min(MAX_LIST));
    for index in 0..ability_count.min(MAX_LIST) {
        abilities.push(name_of(at + 1 + index * 2)?);
    }
    at += 1 + ability_count * 2;
    let mut mounted = None;
    if flags & 0x20 != 0 {
        mounted = Some(name_of(at)?);
        at += 2;
    }
    if flags & 0x8000 != 0 {
        at += 1 + usize::from(*tail.get(at)?) * 2;
    }
    if padded {
        at += 2;
    }
    if at > tail.len() {
        return None;
    }
    let item = Item {
        name: save.name_at(name).to_owned(),
        quantity,
        unique_id,
        durability,
        sockets,
        enchantment,
        dye,
        modifiers,
        upgrades,
        abilities,
        mounted,
    };
    Some((item, at))
}
