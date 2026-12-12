//! `PersistencySystem2`: the persistent state of every device, door and
//! component in the world. Only the player's garage is read from it.
//!
//! Node layout after the node id: id count `i32` and that many `u32` ids, an
//! unknown `u32`, entry count `i32`, then per entry an id `u64` and, when the
//! id is not zero, the class name hash (FNV-1a 64) `u64`, a size `u32` and the
//! object. Objects are property streams: name hash `u64`, type name hash `u64`,
//! value, ending with a zero name hash. Structs nest the same way; arrays are
//! an `i32` count then the elements; `CName` is a 64-bit hash.
//!
//! The garage class gained fields that no public type list has, so instead of
//! walking it from the start the reader finds the `unlockedVehicleArray`
//! property by its two hashes and parses only that array.
//!
//! Sources (facts only): WolvenKit `PersistencySystem2Parser` (GPL-3.0, read for
//! the layout, no code copied), CyberCAT-SimpleGUI vehicle list (MIT).

use crate::bytes::{f32_le, find, i32_le, u32_le, u64_le};

use super::hash::fnv1a64;

const GARAGE_CLASS: u64 = fnv1a64("vehicleGarageComponentPS");
const UNLOCKED_PROPERTY: u64 = fnv1a64("unlockedVehicleArray");
const UNLOCKED_TYPE: u64 = fnv1a64("array:vehicleUnlockedVehicle");
const VEHICLE_ID: u64 = fnv1a64("vehicleID");
const VEHICLE_ID_TYPE: u64 = fnv1a64("vehicleGarageVehicleID");
const RECORD_ID: u64 = fnv1a64("recordID");
const TWEAK_TYPE: u64 = fnv1a64("TweakDBID");
const NAME: u64 = fnv1a64("name");
const CNAME_TYPE: u64 = fnv1a64("CName");
const HEALTH: u64 = fnv1a64("health");
const FLOAT_TYPE: u64 = fnv1a64("Float");
/// Every vehicle the game has fits well under this.
const MAX_VEHICLES: usize = 1024;

pub struct Garage {
    pub vehicles: Vec<UnlockedVehicle>,
    /// The entry stream was walked to its end without a framing error.
    pub entries_walked: bool,
}

pub struct UnlockedVehicle {
    pub record: u64,
    pub health: Option<f32>,
}

/// Finds the garage entry and reads its unlocked vehicles.
pub fn read_garage(node: &[u8]) -> Option<Garage> {
    let mut cursor = 4;
    let id_count = usize::try_from(i32_le(node, cursor)?).ok()?;
    cursor = cursor
        .checked_add(4)?
        .checked_add(id_count.checked_mul(4)?)?;
    let entry_count = usize::try_from(i32_le(node, cursor + 4)?).ok()?;
    cursor += 8;
    if entry_count > node.len() / 8 {
        return None;
    }
    let mut garage = None;
    let mut walked = true;
    for _ in 0..entry_count {
        let Some(id) = u64_le(node, cursor) else {
            walked = false;
            break;
        };
        cursor += 8;
        if id == 0 {
            continue;
        }
        let (Some(class), Some(size)) = (
            u64_le(node, cursor),
            u32_le(node, cursor + 8).and_then(|size| usize::try_from(size).ok()),
        ) else {
            walked = false;
            break;
        };
        cursor += 12;
        let Some(body) = cursor
            .checked_add(size)
            .and_then(|end| node.get(cursor..end))
        else {
            walked = false;
            break;
        };
        if class == GARAGE_CLASS && garage.is_none() {
            garage = Some(read_unlocked(body).unwrap_or_default());
        }
        cursor += size;
    }
    Some(Garage {
        vehicles: garage?,
        entries_walked: walked && cursor == node.len(),
    })
}

fn read_unlocked(body: &[u8]) -> Option<Vec<UnlockedVehicle>> {
    let mut marker = Vec::with_capacity(16);
    marker.extend_from_slice(&UNLOCKED_PROPERTY.to_le_bytes());
    marker.extend_from_slice(&UNLOCKED_TYPE.to_le_bytes());
    let at = find(body, &marker, 0)? + 16;
    let count = usize::try_from(i32_le(body, at)?).ok()?;
    if count > MAX_VEHICLES {
        return None;
    }
    let mut cursor = at + 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let mut vehicle = UnlockedVehicle {
            record: 0,
            health: None,
        };
        // Properties of one vehicleUnlockedVehicle, up to the zero hash.
        loop {
            let name = u64_le(body, cursor)?;
            cursor += 8;
            if name == 0 {
                break;
            }
            let ty = u64_le(body, cursor)?;
            cursor += 8;
            match (name, ty) {
                (VEHICLE_ID, VEHICLE_ID_TYPE) => loop {
                    let inner = u64_le(body, cursor)?;
                    cursor += 8;
                    if inner == 0 {
                        break;
                    }
                    let inner_ty = u64_le(body, cursor)?;
                    cursor += 8;
                    match (inner, inner_ty) {
                        (RECORD_ID, TWEAK_TYPE) => vehicle.record = u64_le(body, cursor)?,
                        (NAME, CNAME_TYPE) => {}
                        _ => return None,
                    }
                    cursor += 8;
                },
                (HEALTH, FLOAT_TYPE) => {
                    vehicle.health = f32_le(body, cursor);
                    cursor += 4;
                }
                _ => return None,
            }
        }
        out.push(vehicle);
    }
    Some(out)
}
