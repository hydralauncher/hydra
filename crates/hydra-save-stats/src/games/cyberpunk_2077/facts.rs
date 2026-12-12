//! Quest facts: `questSystem/FactsDB` holds one `FactsTable` child per fact
//! namespace. A table is a packed count, then that many fact name hashes
//! (FNV-1a 32, sorted) and then that many `u32` values. Fact names are not
//! stored, so a fact can only be looked up by hashing a known name.
//!
//! Sources (facts only): CyberCAT `FactsTableParser` (MIT), WolvenKit
//! `FactsTableParser` (GPL-3.0, layout only), fact names from
//! CyberCAT-SimpleGUI `Facts.json` (MIT) checked against the corpus.

use crate::bytes::u32_le;

use super::csav::Container;
use super::hash::fnv1a32;
use super::text::packed_int;

pub struct Facts {
    /// `(hash, value)` sorted by hash.
    entries: Vec<(u32, u32)>,
    pub tables: usize,
    /// Every table's hashes were in ascending order, as the game writes them.
    pub sorted: bool,
}

impl Facts {
    pub fn get(&self, name: &str) -> Option<u32> {
        let hash = fnv1a32(name);
        self.entries
            .binary_search_by_key(&hash, |&(key, _)| key)
            .ok()
            .and_then(|index| self.entries.get(index))
            .map(|&(_, value)| value)
    }

    /// A fact that is set to a non-zero value.
    pub fn is_set(&self, name: &str) -> bool {
        self.get(name).is_some_and(|value| value != 0)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

pub fn read(save: &mut Container<'_>) -> Option<Facts> {
    let quest_system = save.find("questSystem")?;
    let db = save.child(quest_system, "FactsDB")?;
    let mut entries = Vec::new();
    let mut tables = 0;
    let mut sorted = true;
    for table in save.children(db) {
        if save
            .nodes
            .get(table)
            .is_none_or(|node| node.name != "FactsTable")
        {
            continue;
        }
        let Some(data) = save.node_data(table) else {
            continue;
        };
        let mut cursor = 4;
        let Some(count) = packed_int(&data, &mut cursor).and_then(|n| usize::try_from(n).ok())
        else {
            continue;
        };
        if count
            .checked_mul(8)
            .is_none_or(|len| cursor + len > data.len())
        {
            continue;
        }
        tables += 1;
        let values = cursor + count * 4;
        let mut previous = None;
        for index in 0..count {
            let (Some(hash), Some(value)) = (
                u32_le(&data, cursor + index * 4),
                u32_le(&data, values + index * 4),
            ) else {
                break;
            };
            if previous.is_some_and(|previous| previous >= hash) {
                sorted = false;
            }
            previous = Some(hash);
            entries.push((hash, value));
        }
    }
    entries.sort_unstable_by_key(|&(hash, _)| hash);
    Some(Facts {
        entries,
        tables,
        sorted,
    })
}
