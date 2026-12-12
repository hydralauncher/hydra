//! `StatsSystem`: the stat modifiers the game added to entities and items at
//! run time (2.0+ saves). The node is the id, a package size `u32` and a
//! package (see `package.rs`) with one `gameStatsStateMapStructure`:
//!
//! - 2.0 to 2.31: `keys[]` (`entityHash`, `idType`) and `values[]`
//!   (`recordID`, `seed`, `modifiersBuffer`, `forcedModifiersBuffer`, ...).
//! - 2.5: `valuesOptimized[]` (`entityHash`, `idType`, `seed`,
//!   `recordIDIndex` into `sharedRecordId[]`, `bufferSliceIndices` into
//!   `sharedBufferSlices[]`). A slice is `offset` and `combined` into
//!   `sharedDataBuffer`: the low 30 bits of `combined` are the size, the top
//!   2 bits the kind (0 modifiers, 1 forced modifiers, 2 modifier groups).
//!   Slices are shared between entries.
//!
//! A modifiers buffer is a run of records: class name (packed string), stat
//! type (FNV-1a 64 of the `gamedataStatType` name) `u64`, modifier type
//! `u32` (0 additive, 1 additive multiplier, 2 multiplier), then by class:
//! constant `f32` value; curve: curve and column names (packed strings),
//! input stat `u64`, unknown `u32`; combined: referenced stat `u64`, object
//! `u32`, operation `u32`, value `f32`.
//!
//! Items are `idType` `ItemID` entries; their `recordID` (or shared record)
//! and `seed` equal the inventory item's TweakDB id and RNG seed, which is
//! how they are joined.
//!
//! Sources (facts only): CyberCAT-SimpleGUI `Utils/OptimizedStatsHelper.cs`
//! (MIT: the 2.5 slice layout and kinds), WolvenKit `StatsSystemParser` and
//! RTTI dump `cp77enums.cs` (GPL-3.0, read for class, field and enum names).
//! Every record of every decoded 2.0+ corpus save parses to its slice end.

use std::collections::BTreeMap;

use crate::bytes::{f32_le, u32_le, u64_le};

use super::hash::fnv1a64;
use super::package::{Obj, Package};
use super::text::packed_string;

const QUALITY: u64 = fnv1a64("Quality");
const IS_ITEM_PLUS: u64 = fnv1a64("IsItemPlus");
const WAS_ITEM_UPGRADED: u64 = fnv1a64("WasItemUpgraded");
const IS_ITEM_CRAFTED: u64 = fnv1a64("IsItemCrafted");
const ADDITIVE: u32 = 0;
const MODIFIERS_KIND: u32 = 0;
/// Each record is at least 37 bytes, so a buffer cannot hold more.
const MAX_RECORDS: usize = 1 << 20;

/// What the saved modifiers of one item say.
#[derive(Debug, Clone, Copy, Default)]
pub struct ItemStats {
    /// Sum of the constant additive `Quality` modifiers.
    pub quality: f32,
    /// Sum of the constant additive `IsItemPlus` modifiers.
    pub plus: f32,
    /// A `Quality` or `IsItemPlus` modifier the sums above cannot express (a
    /// curve, a combined or a multiplier modifier): the tier is rolled.
    pub rolled: bool,
    /// Sum of the constant additive `WasItemUpgraded` modifiers.
    pub upgrades: f32,
    pub crafted: bool,
}

pub struct Stats {
    /// Keyed by (item record, seed).
    pub items: BTreeMap<(u64, u32), ItemStats>,
    /// Every modifiers buffer parsed to its end.
    pub walked: bool,
}

/// `node` is the whole `StatsSystem` node.
pub fn read(node: &[u8]) -> Option<Stats> {
    let size = usize::try_from(u32_le(node, 4)?).ok()?;
    let bytes = node.get(8..8usize.checked_add(size)?)?;
    let package = Package::parse(bytes, false)?;
    let root = package.first_of("gameStatsStateMapStructure")?;
    let mut stats = Stats {
        items: BTreeMap::new(),
        walked: true,
    };
    if let Some(values) = root
        .array("valuesOptimized")
        .filter(|values| values.len() > 0)
    {
        read_optimized(&root, values.objects(), &mut stats);
    } else {
        let keys = root.array("keys")?;
        let values = root.array("values")?;
        for (key, value) in keys.objects().zip(values.objects()) {
            if !is_item(&key) {
                continue;
            }
            let id = (value.tweak("recordID").unwrap_or(0), seed(&value));
            let mut item = ItemStats::default();
            if let Some(buffer) = value.bytes("modifiersBuffer") {
                stats.walked &= add_records(buffer, &mut item);
            }
            stats.items.entry(id).or_insert(item);
        }
    }
    Some(stats)
}

fn read_optimized<'p, 'a>(
    root: &Obj<'p, 'a>,
    values: impl Iterator<Item = Obj<'p, 'a>>,
    stats: &mut Stats,
) {
    let records: Vec<u64> = root
        .array("sharedRecordId")
        .into_iter()
        .flat_map(|records| records.iter())
        .map(|value| value.tweak().unwrap_or(0))
        .collect();
    let slices: Vec<(usize, u32)> = root
        .array("sharedBufferSlices")
        .into_iter()
        .flat_map(|slices| slices.objects())
        .map(|slice| {
            let offset = slice
                .i64("offset")
                .and_then(|offset| usize::try_from(offset).ok())
                .unwrap_or(0);
            let combined = slice
                .i64("combined")
                .and_then(|combined| u32::try_from(combined).ok())
                .unwrap_or(0);
            (offset, combined)
        })
        .collect();
    let buffer = root.bytes("sharedDataBuffer").unwrap_or(&[]);
    for value in values {
        if !is_item(&value) {
            continue;
        }
        let record = value
            .i64("recordIDIndex")
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| records.get(index).copied())
            .unwrap_or(0);
        let mut item = ItemStats::default();
        for index in value
            .array("bufferSliceIndices")
            .into_iter()
            .flat_map(|indices| indices.iter())
            .filter_map(|index| index.int())
        {
            let Some(&(offset, combined)) = usize::try_from(index)
                .ok()
                .and_then(|index| slices.get(index))
            else {
                stats.walked = false;
                continue;
            };
            if combined >> 30 != MODIFIERS_KIND {
                continue;
            }
            let len = (combined & 0x3fff_ffff) as usize;
            match offset
                .checked_add(len)
                .and_then(|end| buffer.get(offset..end))
            {
                Some(slice) => stats.walked &= add_records(slice, &mut item),
                None => stats.walked = false,
            }
        }
        stats.items.entry((record, seed(&value))).or_insert(item);
    }
}

/// `idType` defaults to `EntityID`, its first value.
fn is_item(object: &Obj<'_, '_>) -> bool {
    object.name_of("idType") == Some("ItemID")
}

fn seed(object: &Obj<'_, '_>) -> u32 {
    object
        .i64("seed")
        .and_then(|seed| u32::try_from(seed).ok())
        .unwrap_or(0)
}

/// Adds one buffer's modifiers to `item`; false when a record did not parse.
fn add_records(buffer: &[u8], item: &mut ItemStats) -> bool {
    let mut cursor = 0;
    for _ in 0..MAX_RECORDS {
        if cursor >= buffer.len() {
            return cursor == buffer.len();
        }
        let Some(()) = add_record(buffer, &mut cursor, item) else {
            return false;
        };
    }
    false
}

fn add_record(buffer: &[u8], cursor: &mut usize, item: &mut ItemStats) -> Option<()> {
    let class = packed_string(buffer, cursor, 64)?;
    let stat = u64_le(buffer, *cursor)?;
    let modifier = u32_le(buffer, *cursor + 8)?;
    *cursor += 12;
    let tier_stat = stat == QUALITY || stat == IS_ITEM_PLUS;
    match class.as_str() {
        "gameConstantStatModifier" => {
            let value = f32_le(buffer, *cursor)?;
            *cursor += 4;
            if !value.is_finite() {
                return None;
            }
            if modifier != ADDITIVE {
                item.rolled |= tier_stat;
                return Some(());
            }
            match stat {
                QUALITY => item.quality += value,
                IS_ITEM_PLUS => item.plus += value,
                WAS_ITEM_UPGRADED => item.upgrades += value,
                IS_ITEM_CRAFTED => item.crafted |= value >= 1.0,
                _ => {}
            }
        }
        "gameCurveStatModifier" => {
            packed_string(buffer, cursor, 256)?;
            packed_string(buffer, cursor, 256)?;
            *cursor = cursor.checked_add(12)?;
            item.rolled |= tier_stat;
        }
        "gameCombinedStatModifier" => {
            *cursor = cursor.checked_add(20)?;
            item.rolled |= tier_stat;
        }
        _ => return None,
    }
    (*cursor <= buffer.len()).then_some(())
}
