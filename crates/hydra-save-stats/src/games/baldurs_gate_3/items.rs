//! Items and who holds them, from the NewAge store and the `Items` region of
//! `Globals.lsf`. Model from bg3-newage (`inventory.py`, `save.py`, MIT) and
//! the stack layout from DanFinchUK/bg3-savefile-parser (`FORMAT.md`, no
//! license, facts only):
//!
//! - every container (a character's pack, a bag, the camp chest) is an
//!   inventory entity whose `IsOwnedComponent` names its owner;
//! - an item's `MemberComponent` points at a record holding its inventory
//!   and an i16 slot, which is the equipment slot while the item is wielded;
//! - `WieldingComponent` names the character wielding an item;
//! - a stack is a group record (`NewStackComponent` on its first item) with
//!   its member items and `{u16 member, u16, i32 amount}` entries; the other
//!   members carry `StackMemberComponent` and are folded into the first;
//! - the `Items` region lists `Creator` nodes (entity GUIDs) and `Item`
//!   nodes (stats id, template) in the same order.

use std::collections::{HashMap, HashSet};

use crate::bytes::{i32_le, u16_le, u64_le};
use crate::formats::lsf::{self, Resource};

use super::document::{EquipSlot, Item};
use super::item_names;
use super::newage::NewAge;

/// Real saves hold a few thousand items; these caps stop a hostile file.
const MAX_ITEMS: usize = 1 << 16;
const MAX_HELD: usize = 4096;
const MAX_DEPTH: usize = 8;

pub const EQUIP_SLOTS: [EquipSlot; 19] = [
    EquipSlot::Helmet,
    EquipSlot::Body,
    EquipSlot::Cloak,
    EquipSlot::MeleeMainHand,
    EquipSlot::MeleeOffHand,
    EquipSlot::RangedMainHand,
    EquipSlot::RangedOffHand,
    EquipSlot::Ring1,
    EquipSlot::Underwear,
    EquipSlot::Boots,
    EquipSlot::Gloves,
    EquipSlot::Amulet,
    EquipSlot::Ring2,
    EquipSlot::Wings,
    EquipSlot::Horns,
    EquipSlot::Overhead,
    EquipSlot::Instrument,
    EquipSlot::CampBody,
    EquipSlot::CampShoes,
];

struct ItemInfo {
    stats: String,
    template: Option<String>,
    unique: bool,
}

pub struct Items {
    info: HashMap<u32, ItemInfo>,
    template_names: HashMap<String, String>,
    templates: HashMap<u32, String>,
    wielder: HashMap<u32, u32>,
    slot: HashMap<u32, i64>,
    /// Owner (character, bag, chest) -> items in its inventories.
    held: HashMap<u32, Vec<u32>>,
    quantity: HashMap<u32, i64>,
    folded: HashSet<u32>,
    story: HashSet<u32>,
}

impl Items {
    pub fn read(globals: &Resource, store: &NewAge) -> Self {
        let mut items = Items {
            info: HashMap::new(),
            template_names: HashMap::new(),
            templates: HashMap::new(),
            wielder: HashMap::new(),
            slot: HashMap::new(),
            held: HashMap::new(),
            quantity: HashMap::new(),
            folded: HashSet::new(),
            story: store
                .owners("game.item.v0.IsStoryItemComponent")
                .into_iter()
                .collect(),
        };
        items.read_region(globals, store);
        items.read_store(store);
        items
    }

    fn read_region(&mut self, globals: &Resource, store: &NewAge) {
        let text = |node, name: &str| {
            globals
                .attr(node, name)
                .and_then(|value| value.as_uuid_string())
                .filter(|text| !text.is_empty())
        };
        if let Some(factory) = globals
            .region("Items")
            .and_then(|region| globals.child(region, "ItemFactory"))
        {
            let creators = globals
                .child(factory, "Creators")
                .map(|node| globals.children_named(node, "Creator").collect::<Vec<_>>())
                .unwrap_or_default();
            let nodes = globals
                .child(factory, "Items")
                .map(|node| globals.children_named(node, "Item").collect::<Vec<_>>())
                .unwrap_or_default();
            // Creators and items pair up by position.
            for (creator, node) in creators.into_iter().zip(nodes).take(MAX_ITEMS) {
                let Some(lsf::Value::Uuid(guid)) = globals.attr(creator, "Entity") else {
                    continue;
                };
                let Some(entity) = store.entity_by_guid(&guid) else {
                    continue;
                };
                let Some(stats) = text(node, "Stats").filter(|id| is_id(id)) else {
                    continue;
                };
                self.info.insert(
                    entity,
                    ItemInfo {
                        stats,
                        template: text(node, "CurrentTemplate").filter(|id| is_uuid(id)),
                        unique: text(node, "ItemType").as_deref() == Some("Unique"),
                    },
                );
            }
        }
        if let Some(list) = globals
            .region("CacheTemplates")
            .and_then(|region| globals.child(region, "CacheTemplates"))
        {
            for template in globals.children_named(list, "Template").take(MAX_ITEMS) {
                if let (Some(key), Some(name)) = (text(template, "MapKey"), text(template, "Name"))
                    && name.len() <= 256
                    && name.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'_' | b' ' | b'.' | b'-')
                    })
                {
                    self.template_names.insert(key.to_ascii_lowercase(), name);
                }
            }
        }
    }

    fn read_store(&mut self, store: &NewAge) {
        self.templates = store
            .elements("game.templates.v0.TemplateComponent")
            .into_iter()
            .filter_map(|(owner, raw)| Some((owner?, store.string_at(raw, 0)?.to_owned())))
            .collect();
        let owner_of: HashMap<u32, u32> = store
            .by_owner("game.inventory.v1.IsOwnedComponent")
            .into_iter()
            .filter_map(|(inventory, raw)| Some((inventory, store.entity(u64_le(raw, 0)?)?)))
            .collect();
        self.wielder = store
            .by_owner("game.inventory.v0.WieldingComponent")
            .into_iter()
            .filter_map(|(item, raw)| Some((item, store.entity(u64_le(raw, 0)?)?)))
            .collect();
        for (item, raw) in store
            .by_owner("game.inventory.v0.MemberComponent")
            .into_iter()
            .take(MAX_ITEMS)
        {
            let Some(data) = u64_le(raw, 0).and_then(|pointer| store.read(pointer, 10)) else {
                continue;
            };
            let Some(inventory) = u64_le(data, 0).and_then(|reference| store.entity(reference))
            else {
                continue;
            };
            let slot = u16_le(data, 8).map_or(-1, |raw| i64::from(raw as i16));
            self.slot.insert(item, slot);
            if let Some(&owner) = owner_of.get(&inventory) {
                self.held.entry(owner).or_default().push(item);
            }
        }
        for list in self.held.values_mut() {
            list.sort_by_key(|item| (self.slot.get(item).copied().unwrap_or(-1), *item));
        }
        let heads = store.by_owner("game.inventory.v0.NewStackComponent");
        for (&item, raw) in &heads {
            let Some(group) = u64_le(raw, 0).and_then(|pointer| store.read(pointer, 32)) else {
                continue;
            };
            let total: i64 = store
                .range_at(group, 16, 8)
                .into_iter()
                .filter_map(|entry| i32_le(entry, 4))
                .filter(|&amount| amount > 0)
                .map(i64::from)
                .sum();
            if total > 0 {
                self.quantity.insert(item, total);
            }
        }
        // Other stack members are counted in their group's first item.
        self.folded = store
            .owners("game.inventory.v0.StackMemberComponent")
            .into_iter()
            .filter(|item| !heads.contains_key(item))
            .collect();
    }

    pub fn template(&self, entity: u32) -> Option<&str> {
        self.templates.get(&entity).map(String::as_str)
    }

    /// `(equipped, carried)` for a character.
    pub fn holdings(&self, owner: u32) -> (Vec<Item>, Vec<Item>) {
        let mut equipped = Vec::new();
        let mut carried = Vec::new();
        let mut seen = HashSet::from([owner]);
        let mut budget = MAX_HELD;
        for &item in self.held.get(&owner).map(Vec::as_slice).unwrap_or(&[]) {
            if self.wielder.get(&item) == Some(&owner) {
                if let Some(entry) = self.item(item, true, &mut seen, 1, &mut budget) {
                    equipped.push(entry);
                }
            } else if let Some(entry) = self.item(item, false, &mut seen, 1, &mut budget) {
                carried.push(entry);
            }
        }
        (equipped, carried)
    }

    /// Everything a container (the camp chest) holds.
    pub fn contents(&self, owner: u32) -> Vec<Item> {
        let mut seen = HashSet::from([owner]);
        let mut budget = MAX_HELD * 2;
        self.contents_of(owner, &mut seen, 1, &mut budget)
    }

    fn contents_of(
        &self,
        owner: u32,
        seen: &mut HashSet<u32>,
        depth: usize,
        budget: &mut usize,
    ) -> Vec<Item> {
        let mut out = Vec::new();
        for &item in self.held.get(&owner).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(entry) = self.item(item, false, seen, depth, budget) {
                out.push(entry);
            }
        }
        out
    }

    fn item(
        &self,
        entity: u32,
        equipped: bool,
        seen: &mut HashSet<u32>,
        depth: usize,
        budget: &mut usize,
    ) -> Option<Item> {
        if self.folded.contains(&entity) || *budget == 0 || !seen.insert(entity) {
            return None;
        }
        *budget -= 1;
        let info = self.info.get(&entity)?;
        let slot = self.slot.get(&entity).copied().unwrap_or(-1);
        let template = info.template.clone().or_else(|| {
            self.template(entity)
                .filter(|id| is_uuid(id))
                .map(str::to_owned)
        });
        let named = template
            .as_deref()
            .and_then(item_names::by_template)
            .or_else(|| item_names::by_id(&info.stats));
        let contents = if depth < MAX_DEPTH {
            self.contents_of(entity, seen, depth + 1, budget)
        } else {
            Vec::new()
        };
        Some(Item {
            name: named.map(|(name, _)| name),
            rarity: named.and_then(|(_, rarity)| rarity),
            stats: info.stats.clone(),
            template_name: template
                .as_deref()
                .and_then(|id| self.template_names.get(id))
                .cloned(),
            template,
            quantity: self.quantity.get(&entity).copied().unwrap_or(1),
            equip_slot: if equipped {
                usize::try_from(slot)
                    .ok()
                    .and_then(|index| EQUIP_SLOTS.get(index))
                    .copied()
            } else {
                None
            },
            slot,
            unique: info.unique,
            story_item: self.story.contains(&entity),
            contents,
        })
    }
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit() && !b.is_ascii_uppercase(),
        })
}

/// Gold in a list of items, bags included.
pub fn gold(items: &[Item], template: &str) -> i64 {
    items
        .iter()
        .map(|item| {
            let own = if item.template.as_deref() == Some(template) {
                item.quantity
            } else {
                0
            };
            own + gold(&item.contents, template)
        })
        .sum()
}
