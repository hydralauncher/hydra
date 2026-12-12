//! `-persi-global`: the world facts, then progression sections.
//!
//! After the envelope: `u32 23`, `u32 4` (global and fact versions), the
//! numeric facts (`u32 n`, `n × { u64 key, f64 value }`) and the flag facts
//! (`u32 n`, `n × { u64 key, u8 0|1 }`), both in strictly ascending key
//! order. A fact at its default value (0, false) is not stored.
//!
//! Then, each section with its own version word:
//! - world level: `u32`;
//! - unlock graphs: `u32 1, u32 g`, each `{ u32 1, u32 graph, u32 a,
//!   a × u32, u32 n, n × u32 }` (Melee and Talents);
//! - ability loadout: `u32 1, u32 n, n × { u32 slot, u32 ability }`;
//! - districts: `u32 1, u32 n`, each `{ u32 3, u32 a, a × u32, u32 o,
//!   o × u32, u32 r, r × u64, u32 u, u × u64, u32 level, u32 xp,
//!   u32 district, u32 level }`;
//! - outfit: `u32 1, u32 n, n × { u32 3, u32 slot, u32 item, u32 material,
//!   u32 override }`.
//!
//! What follows (narrative objects, shops, rewards) is not read. The
//! outfit section is walked only as a check that everything before it was
//! read right.

use crate::bytes::Reader;
use crate::formats::northlight;

use super::tables;

/// The `persi-global` version word, after the envelope.
const GLOBAL_VERSION: u32 = 23;
/// The fact tables' version word, after the global one.
const FACTS_VERSION: u32 = 4;
/// Bytes of a fact's key (`u64`), first in every fact entry.
const FACT_KEY_LEN: usize = size_of::<u64>();
/// One numeric fact: `u64 key, f64 value`.
const NUMBER_FACT_LEN: usize = FACT_KEY_LEN + size_of::<f64>();
/// One flag fact: `u64 key, u8 0|1`.
const FLAG_FACT_LEN: usize = FACT_KEY_LEN + size_of::<u8>();
/// Version word of the unlock-graph section.
const GRAPHS_VERSION: u32 = 1;
/// Version word of each unlock graph.
const GRAPH_VERSION: u32 = 1;
/// Version word of the ability-loadout section.
const LOADOUT_VERSION: u32 = 1;
/// One loadout entry: `u32 slot, u32 ability`.
const LOADOUT_ENTRY_LEN: usize = 8;
/// Version word of the district section.
const DISTRICTS_VERSION: u32 = 1;
/// Version word of each district.
const DISTRICT_VERSION: u32 = 3;
/// The two `u32 n, n × u64` lists of a district, after its two id lists.
const DISTRICT_U64_LISTS: usize = 2;
/// Bytes of one entry of those lists (`u64`).
const DISTRICT_U64_LEN: usize = size_of::<u64>();
/// Version word of the outfit section.
const OUTFITS_VERSION: u32 = 1;
/// Version word of each outfit entry.
const OUTFIT_VERSION: u32 = 3;
/// One outfit entry after its version: `u32` slot, item, material and
/// override.
const OUTFIT_ENTRY_LEN: usize = 16;
/// Bytes of one id in a list (`u32`).
const ID_LEN: usize = size_of::<u32>();
/// Facts per table: the corpus has at most a few thousand.
const MAX_FACTS: u32 = 100_000;
/// Graphs, districts, loadout and outfit entries: at most 9 in the corpus.
const MAX_SECTION_ENTRIES: u32 = 64;
/// Ids in one list: at most a few dozen in the corpus.
const MAX_LIST: u32 = 4096;

pub struct Global {
    /// Numeric facts by ascending key.
    numbers: Vec<(u64, f64)>,
    /// Flag facts by ascending key.
    flags: Vec<(u64, bool)>,
    /// `None` when the sections did not read.
    pub sections: Option<Sections>,
}

pub struct Sections {
    pub world_level: u32,
    /// Distinct nodes of the Talents graph.
    pub talents: Option<u32>,
    /// District id, level and XP.
    pub districts: Vec<(u32, u32, u32)>,
}

impl Global {
    pub fn number(&self, key: u64) -> Option<f64> {
        let index = self.numbers.binary_search_by_key(&key, |(k, _)| *k).ok()?;
        self.numbers.get(index).map(|(_, value)| *value)
    }

    /// A flag, false when absent (its default).
    pub fn flag(&self, key: u64) -> bool {
        self.flags
            .binary_search_by_key(&key, |(k, _)| *k)
            .ok()
            .and_then(|index| self.flags.get(index))
            .is_some_and(|(_, value)| *value)
    }
}

/// `None` unless the envelope (version 2, valid CRC), the versions and both
/// fact tables check out.
pub fn read(data: &[u8]) -> Option<Global> {
    let envelope = northlight::rmdb(data)?;
    if envelope.version != super::ENVELOPE_VERSION || !envelope.crc_valid {
        return None;
    }
    let mut reader = Reader::at(data, envelope.body);
    if reader.u32()? != GLOBAL_VERSION || reader.u32()? != FACTS_VERSION {
        return None;
    }
    let numbers = table(&mut reader, NUMBER_FACT_LEN, |entry| {
        Some(f64::from_le_bytes(
            entry.get(FACT_KEY_LEN..NUMBER_FACT_LEN)?.try_into().ok()?,
        ))
    })?;
    let flags = table(&mut reader, FLAG_FACT_LEN, |entry| {
        match entry.get(FACT_KEY_LEN)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    })?;
    let sections = sections(&mut reader);
    Some(Global {
        numbers,
        flags,
        sections,
    })
}

/// A fact table of `size`-byte entries keyed by their first
/// `FACT_KEY_LEN` bytes, in strictly ascending key order.
fn table<T>(
    reader: &mut Reader,
    size: usize,
    value: impl Fn(&[u8]) -> Option<T>,
) -> Option<Vec<(u64, T)>> {
    let count = reader.u32()?;
    if count > MAX_FACTS {
        return None;
    }
    let bytes = reader.take(usize::try_from(count).ok()?.checked_mul(size)?)?;
    let mut entries: Vec<(u64, T)> = Vec::with_capacity(count as usize);
    for entry in bytes.chunks_exact(size) {
        let key = u64::from_le_bytes(entry.get(..FACT_KEY_LEN)?.try_into().ok()?);
        if entries.last().is_some_and(|(last, _)| *last >= key) {
            return None;
        }
        entries.push((key, value(entry)?));
    }
    Some(entries)
}

fn count(reader: &mut Reader, max: u32) -> Option<u32> {
    reader.u32().filter(|count| *count <= max)
}

/// `u32 n` and `n` u32 ids.
fn ids<'a>(reader: &mut Reader<'a>) -> Option<&'a [u8]> {
    let n = count(reader, MAX_LIST)?;
    reader.take(usize::try_from(n).ok()?.checked_mul(ID_LEN)?)
}

fn sections(reader: &mut Reader) -> Option<Sections> {
    let world_level = reader.u32()?;

    if reader.u32()? != GRAPHS_VERSION {
        return None;
    }
    let mut talents = None;
    for _ in 0..count(reader, MAX_SECTION_ENTRIES)? {
        if reader.u32()? != GRAPH_VERSION {
            return None;
        }
        let graph = reader.u32()?;
        ids(reader)?;
        let nodes = ids(reader)?;
        if graph == tables::TALENTS_GRAPH {
            let mut list: Vec<u32> = nodes
                .as_chunks::<ID_LEN>()
                .0
                .iter()
                .map(|id| u32::from_le_bytes(*id))
                .collect();
            list.sort_unstable();
            list.dedup();
            talents = Some(list.len() as u32);
        }
    }

    if reader.u32()? != LOADOUT_VERSION {
        return None;
    }
    let loadout = count(reader, MAX_SECTION_ENTRIES)?;
    reader.skip(
        usize::try_from(loadout)
            .ok()?
            .checked_mul(LOADOUT_ENTRY_LEN)?,
    )?;

    if reader.u32()? != DISTRICTS_VERSION {
        return None;
    }
    let mut districts = Vec::new();
    for _ in 0..count(reader, MAX_SECTION_ENTRIES)? {
        if reader.u32()? != DISTRICT_VERSION {
            return None;
        }
        ids(reader)?;
        ids(reader)?;
        for _ in 0..DISTRICT_U64_LISTS {
            let entries = count(reader, MAX_LIST)?;
            reader.skip(
                usize::try_from(entries)
                    .ok()?
                    .checked_mul(DISTRICT_U64_LEN)?,
            )?;
        }
        let level = reader.u32()?;
        let xp = reader.u32()?;
        let district = reader.u32()?;
        reader.u32()?;
        districts.push((district, level, xp));
    }

    if reader.u32()? != OUTFITS_VERSION {
        return None;
    }
    for _ in 0..count(reader, MAX_SECTION_ENTRIES)? {
        if reader.u32()? != OUTFIT_VERSION {
            return None;
        }
        reader.skip(OUTFIT_ENTRY_LEN)?;
    }

    Some(Sections {
        world_level,
        talents,
        districts,
    })
}
