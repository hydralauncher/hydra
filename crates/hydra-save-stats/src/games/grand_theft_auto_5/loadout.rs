//! What each character carries and wears, from the script data's `PP_INFO_STRUCT` (player ped
//! info) and the wardrobe and tattoo arrays.
//!
//! - `WEAPONS`: one record per character (Michael, Franklin, Trevor), each with a base-game
//!   and a DLC slot table. A slot is `WEAPON_IN_SLOT_n` (the weapon's hash, 0 when empty),
//!   `AMMO_IN_SLOT_n`, `MOD_IN_SLOT_n` (attachment bits) and, in current saves,
//!   `TINT_IN_SLOT_n`; older saves pack the tint into `MOD_IN_SLOT_n` as one bit from bit 20.
//! - `VARIATIONS`: per character, the drawable, texture and palette of the 12 ped components
//!   and the index and texture of the 9 prop anchors worn now.
//! - `COMPONENTS_ARRAY/SP<c>/<group><n>/ACQUIRED`: owned clothes; item i of a slot is bit
//!   i % 32 of group i / 32.
//! - `TATTOOS_ARRAY/SP<c>`: unlocked and current tattoo bitsets (4 x 32 bits).
//!
//! Sources (facts only, no code copied): nikankad/GtaVEditor (Apache-2.0) `WeaponStore.cs`,
//! `Outfits.cs`, `Unlocks.cs` for the layouts, and its `ClothingItems.txt` for item names.
//! The character order and the layouts were checked on the corpus: the worn clothes match
//! the item table for each character in that order.

use serde::Serialize;

use super::clothing_names::clothing;
use super::pso::Node;
use super::stats::Stats;
use super::tables::{
    PED_COMPONENTS, PROP_ANCHORS, WEAPON_ATTACHMENTS, WEAPON_TINTS, WEAPONS_OWNED,
};
use crate::formats::rage::{joaat, joaat_lower};

/// Slot tables hold 44 (base) and 51 (DLC) slots; anything past this is not a real table.
const MAX_WEAPON_SLOTS: usize = 64;
/// Wardrobe groups per slot (the biggest, tops, has 10).
const MAX_GROUPS: usize = 16;
/// Clothing slot number the item table uses for props.
const PROP_SLOT: u8 = 14;
/// The weapon wheel has 8 slots.
const WHEEL_SLOTS: usize = 8;
/// Older saves keep the tint as one bit from here up in the attachment field.
const PACKED_TINT_SHIFT: u32 = 20;

fn h(name: &str) -> u32 {
    joaat(name)
}

fn round(value: f64, scale: f64) -> f64 {
    (value * scale).round() / scale
}

fn ints(node: &Node<'_, '_>) -> Vec<i64> {
    node.scalars()
        .into_iter()
        .filter_map(|value| value.as_int())
        .collect()
}

/// The weapon table row for a weapon hash.
fn weapon_row(hash: u32) -> Option<&'static (&'static str, &'static str, i32, bool)> {
    WEAPONS_OWNED
        .iter()
        .find(|(id, ..)| joaat_lower(id) == hash)
}

/// `WEAPON_PISTOL` to `pistol`.
fn short_id(id: &str) -> String {
    id.trim_start_matches("WEAPON_")
        .trim_start_matches("GADGET_")
        .to_ascii_lowercase()
}

/// Short id of a weapon hash.
pub fn weapon_id(hash: u32) -> Option<String> {
    weapon_row(hash).map(|(id, ..)| short_id(id))
}

/// Weapon wheel name of a short id.
pub fn weapon_display_name(id: &str) -> Option<&'static str> {
    WEAPONS_OWNED
        .iter()
        .find(|(full, ..)| short_id(full) == id)
        .map(|(_, name, ..)| *name)
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnedWeapon {
    /// The game's weapon id without its prefix (`pistol`), named in `catalog.weapons`;
    /// missing for a weapon the table doesn't know.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{2,32}$")))]
    pub id: Option<String>,
    /// Joaat of the lower-case weapon id as saved, only for weapons without an id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<u32>,
    /// The slot is in the DLC weapon table (`DLC_INFO`) rather than the base one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dlc_table: bool,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 63)))]
    pub slot: u32,
    /// Rounds carried (weapons that use none keep 0). Most weapons hold at most 9,999.
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 99999)))]
    pub ammo: i64,
    /// Fitted attachments by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(max = 32)))]
    pub attachments: Vec<String>,
    /// Attachment bits the table doesn't name, as saved (missing when none).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 4294967295u32)))]
    pub other_attachment_bits: Option<i64>,
    /// Tint (`normal`, `green`, `gold`, `pink`, `army`, `lspd`, `orange`, `platinum`), for
    /// weapons that take one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{3,8}$")))]
    pub tint: Option<String>,
}

/// One character's weapon slots (non-empty ones), base table first.
pub fn weapons(globals: &Node<'_, '_>, character: usize) -> Vec<OwnedWeapon> {
    let Some(record) = globals
        .path(&[h("PP_INFO_STRUCT"), h("WEAPONS")])
        .and_then(|weapons| weapons.structs().into_iter().nth(character))
        .map(|(_, record)| record)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (table, name) in [("base", "WEAPON_INFO"), ("dlc", "DLC_INFO")] {
        let Some(slots) = record.child(h(name)) else {
            continue;
        };
        for slot in 0..MAX_WEAPON_SLOTS {
            let Some(hash) = slots.int(h(&format!("WEAPON_IN_SLOT_{slot}"))) else {
                break;
            };
            let hash = hash as u32;
            if hash == 0 {
                continue;
            }
            let row = weapon_row(hash);
            let ammo = slots.int(h(&format!("AMMO_IN_SLOT_{slot}"))).unwrap_or(0);
            let field = slots.int(h(&format!("MOD_IN_SLOT_{slot}"))).unwrap_or(0) as u32;
            let (bits, tint) = match slots.int(h(&format!("TINT_IN_SLOT_{slot}"))) {
                Some(tint) => (field, u32::try_from(tint).ok()),
                None => {
                    let packed = field >> PACKED_TINT_SHIFT;
                    let tint = (packed != 0).then(|| packed.trailing_zeros());
                    (field & ((1 << PACKED_TINT_SHIFT) - 1), tint)
                }
            };
            let tintable = row.is_some_and(|(.., tint)| *tint);
            let tint = tint.filter(|tint| tintable && (*tint as usize) < WEAPON_TINTS.len());
            let known: &[(u8, &str)] = row
                .and_then(|(id, ..)| WEAPON_ATTACHMENTS.iter().find(|(weapon, _)| weapon == id))
                .map_or(&[], |(_, list)| list);
            let attachments = known
                .iter()
                .filter(|(bit, _)| bits >> bit & 1 == 1)
                .map(|(_, name)| (*name).to_owned())
                .collect();
            let named_bits = known.iter().fold(0u32, |all, (bit, _)| all | 1 << bit);
            out.push(OwnedWeapon {
                id: row.map(|(id, ..)| short_id(id)),
                hash: row.is_none().then_some(hash),
                dlc_table: table == "dlc",
                slot: slot as u32,
                ammo: ammo.clamp(-1, 99_999),
                attachments,
                other_attachment_bits: Some(i64::from(bits & !named_bits))
                    .filter(|bits| *bits != 0),
                tint: tint
                    .and_then(|tint| WEAPON_TINTS.get(tint as usize).map(|t| (*t).to_owned())),
            });
        }
    }
    out
}

/// The 8 weapon wheel slots' selected weapons for one character (`WEAPON_TO_SHOW`), by id
/// (or the hash in hex for an unknown weapon); empty slots left out.
pub fn weapon_wheel(globals: &Node<'_, '_>, character: usize) -> Vec<String> {
    let Some(wheel) = globals.path(&[h("PP_INFO_STRUCT"), h("WEAPON_TO_SHOW")]) else {
        return Vec::new();
    };
    wheel
        .structs()
        .iter()
        .take(WHEEL_SLOTS)
        .filter_map(|(_, slot)| ints(slot).get(character).copied())
        .filter(|hash| *hash != 0)
        .map(|hash| weapon_id(hash as u32).unwrap_or_else(|| format!("{:08x}", hash as u32)))
        .collect()
}

/// Weapons Ammu-Nation sells this character (`SPn_WEAP_UNLOCK_0..2` bitsets), by id.
pub fn gun_shop_unlocks(stats: &Stats, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in 0..3 {
        let Some(bits) = stats.int(prefix, &format!("WEAP_UNLOCK_{word}")) else {
            continue;
        };
        for bit in 0..32 {
            if bits >> bit & 1 == 0 {
                continue;
            }
            let number = word * 32 + bit;
            out.push(
                WEAPONS_OWNED
                    .iter()
                    .find(|(.., unlock, _)| *unlock == number)
                    .map(|(id, ..)| short_id(id))
                    .unwrap_or_else(|| format!("unlock_{number}")),
            );
        }
    }
    out
}

/// Stats this module names, so they stay out of the unnamed list.
pub const UNLOCK_STATS: [&str; 3] = ["WEAP_UNLOCK_0", "WEAP_UNLOCK_1", "WEAP_UNLOCK_2"];

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WornItem {
    /// Ped component (`torso`, `legs`...) or `prop_<anchor>` (`prop_head`, `prop_eyes`...).
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,24}$")))]
    pub slot: String,
    /// Model number within the slot (-1 for nothing, props only).
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 65535)))]
    pub drawable: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = -1, max = 65535)))]
    pub texture: i64,
    /// Shop item number, when the item is one the shops sell (named in `catalog.clothing`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2047)))]
    pub item: Option<u32>,
    /// Clothing table slot (0-11, 14 for props), for the catalog.
    #[serde(skip)]
    pub clothing_slot: u8,
}

fn clothing_by_look(
    character: usize,
    slot: u8,
    anchor: i8,
    drawable: i64,
    texture: i64,
) -> Option<u32> {
    clothing()
        .iter()
        .find(|(c, s, _, a, d, t, _)| {
            usize::from(*c) == character
                && *s == slot
                && *a == anchor
                && i64::from(*d) == drawable
                && i64::from(*t) == texture
        })
        .map(|(_, _, item, ..)| u32::from(*item))
}

fn clothing_by_item(character: usize, slot: u8, item: u32) -> Option<&'static str> {
    let key = (character, slot, item);
    let table = clothing();
    table
        .binary_search_by(|(c, s, i, ..)| (usize::from(*c), *s, u32::from(*i)).cmp(&key))
        .ok()
        .and_then(|index| table.get(index))
        .map(|row| row.6)
}

/// What one character is wearing now: all 12 components, and the props worn.
pub fn outfit(globals: &Node<'_, '_>, character: usize) -> Vec<WornItem> {
    let Some(variation) = globals
        .path(&[h("PP_INFO_STRUCT"), h("VARIATIONS")])
        .and_then(|variations| variations.structs().into_iter().nth(character))
        .map(|(_, variation)| variation)
    else {
        return Vec::new();
    };
    let list = |name: &str| {
        variation
            .child(h(name))
            .map(|node| ints(&node))
            .unwrap_or_default()
    };
    let (drawables, textures) = (list("DRAWABLE_VARIATION"), list("TEXTURE_VARIATION"));
    let (props, prop_textures) = (list("PROP_INDEX"), list("PROP_TEXTURE"));
    let mut out = Vec::new();
    for (slot, (name, _)) in PED_COMPONENTS.iter().enumerate() {
        let (Some(&drawable), Some(&texture)) = (drawables.get(slot), textures.get(slot)) else {
            continue;
        };
        out.push(WornItem {
            slot: (*name).to_owned(),
            drawable: drawable.clamp(-1, 65_535),
            texture: texture.clamp(-1, 65_535),
            item: clothing_by_look(character, slot as u8, -1, drawable, texture),
            clothing_slot: slot as u8,
        });
    }
    for (anchor, name) in PROP_ANCHORS.iter().enumerate() {
        let (Some(&drawable), Some(&texture)) = (props.get(anchor), prop_textures.get(anchor))
        else {
            continue;
        };
        if drawable < 0 {
            continue;
        }
        out.push(WornItem {
            slot: format!("prop_{name}"),
            drawable: drawable.min(65_535),
            texture: texture.clamp(-1, 65_535),
            item: clothing_by_look(character, PROP_SLOT, anchor as i8, drawable, texture),
            clothing_slot: PROP_SLOT,
        });
    }
    out
}

#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WardrobeSlot {
    /// Ped component (`torso`...) or `prop`.
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z0-9_]{3,24}$")))]
    pub slot: String,
    /// Item numbers owned (each its bit in the wardrobe), named in `catalog.clothing`
    /// when the shops sell them.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 512), inner(range(min = 0, max = 2047)))
    )]
    pub items: Vec<u32>,
    /// Clothing table slot (0-11, 14 for props), for the catalog.
    #[serde(skip)]
    pub clothing_slot: u8,
}

/// Every clothing item, hairstyle and prop this character owns, by slot.
pub fn wardrobe(globals: &Node<'_, '_>, character: usize) -> Vec<WardrobeSlot> {
    let Some(groups) = globals.path(&[h("COMPONENTS_ARRAY"), h(&format!("SP{character}"))]) else {
        return Vec::new();
    };
    let slots = PED_COMPONENTS
        .iter()
        .enumerate()
        .map(|(slot, (name, prefix))| (slot as u8, *name, *prefix))
        .chain([(PROP_SLOT, "prop", "PROP")]);
    let mut out = Vec::new();
    for (slot, name, prefix) in slots {
        let mut items = Vec::new();
        for group in 0..MAX_GROUPS {
            let Some(acquired) = groups
                .child(h(&format!("{prefix}{group}")))
                .and_then(|node| node.int(h("ACQUIRED")))
            else {
                break;
            };
            for bit in 0..32u32 {
                if (acquired as u32) >> bit & 1 == 0 {
                    continue;
                }
                items.push(group as u32 * 32 + bit);
            }
        }
        if !items.is_empty() {
            out.push(WardrobeSlot {
                slot: name.to_owned(),
                items,
                clothing_slot: slot,
            });
        }
    }
    out
}

#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tattoos {
    /// Tattoo numbers (bit positions, 0-127) the character has bought.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 0, max = 127)))
    )]
    pub unlocked: Vec<u32>,
    /// Tattoo numbers worn now.
    #[cfg_attr(
        feature = "schemas",
        schemars(length(max = 128), inner(range(min = 0, max = 127)))
    )]
    pub worn: Vec<u32>,
}

pub fn tattoos(globals: &Node<'_, '_>, character: usize) -> Option<Tattoos> {
    let record = globals.path(&[h("TATTOOS_ARRAY"), h(&format!("SP{character}"))])?;
    let bits = |group: &str, prefix: &str| -> Vec<u32> {
        let Some(node) = record.child(h(group)) else {
            return Vec::new();
        };
        (0..4u32)
            .filter_map(|word| Some((word, node.int(h(&format!("{prefix}{word}")))? as u32)))
            .flat_map(|(word, bits)| {
                (0..32u32)
                    .filter(move |bit| bits >> bit & 1 == 1)
                    .map(move |bit| word * 32 + bit)
            })
            .collect()
    };
    Some(Tattoos {
        unlocked: bits("UNLOCKED", "unlockedBitset"),
        worn: bits("CURRENT", "currentBitset"),
    })
}

/// Health (percent) and armour each character had when last switched away from.
pub fn health_and_armour(globals: &Node<'_, '_>, character: usize) -> (Option<f64>, Option<i64>) {
    let Some(info) = globals.child(h("PP_INFO_STRUCT")) else {
        return (None, None);
    };
    let health = info
        .child(h("HEALTH_PERCENTAGE"))
        .and_then(|node| {
            node.scalars()
                .get(character)
                .and_then(|value| value.as_float())
        })
        .map(|value| round(value, 10.0));
    let armour = info
        .child(h("ARMOUR"))
        .and_then(|node| ints(&node).get(character).copied());
    (health, armour)
}

/// The shop name of a clothing item number in a clothing table slot.
pub fn clothing_name(character: usize, slot: u8, item: u32) -> Option<&'static str> {
    clothing_by_item(character, slot, item)
}

/// Clothing table slot name: the component, or `prop`.
pub fn clothing_slot_name(slot: u8) -> &'static str {
    PED_COMPONENTS
        .get(usize::from(slot))
        .map_or("prop", |(name, _)| *name)
}

/// Hairstyle and beard item numbers the character keeps (`STORED_HAIR`, `STORED_BEARD`).
pub fn stored_hair_and_beard(
    globals: &Node<'_, '_>,
    character: usize,
) -> (Option<i64>, Option<i64>) {
    let Some(variation) = globals
        .path(&[h("PP_INFO_STRUCT"), h("VARIATIONS")])
        .and_then(|variations| variations.structs().into_iter().nth(character))
        .map(|(_, variation)| variation)
    else {
        return (None, None);
    };
    let item = |name: &str| {
        variation
            .int(h(name))
            .filter(|item| (0..=255).contains(item))
    };
    (item("STORED_HAIR"), item("STORED_BEARD"))
}
