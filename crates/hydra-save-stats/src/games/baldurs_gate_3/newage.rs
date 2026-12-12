//! The "NewAge" blob in `Globals.lsf`: a dump of the game's entity-component
//! store (magic `LSMF`). Model from github.com/NodeJSmith/bg3-newage (MIT,
//! facts only): a 48-byte header, then a block holding component names, a
//! table of components and their packed element arrays. Every offset stored
//! in the blob counts from the end of the header.
//!
//! The first component, `core.v0.Level`, lists the entity GUIDs and one
//! owner map per component: element k of a component belongs to entity
//! `owners[k]`. Pointers inside elements are blob offsets too; entity
//! references point into the `core.v0.EntityId` GUID array. A range is a
//! (start, end) pair of offsets; all-ones marks an empty one.
//!
//! The header checksum is MurmurHash3 x64-128 over everything after the
//! header, both halves seeded with 0xf0015eed5eedf001; the first 64 bits are
//! stored (bg3-newage).

use std::collections::HashMap;

use crate::bytes::{u16_le, u32_le, u64_le};

const HEADER: usize = 48;
const EMPTY: u64 = u64::MAX;
const SEED: u64 = 0xf001_5eed_5eed_f001;
/// Real saves have a few hundred components and some tens of thousands of
/// entities; these caps only stop a hostile blob.
const MAX_COMPONENTS: usize = 8192;
const MAX_RANGE: usize = 1 << 20;

pub struct NewAge<'a> {
    blob: &'a [u8],
    pub checksum_valid: bool,
    components: HashMap<&'a str, Component<'a>>,
    entity_ids: Option<Component<'a>>,
    by_guid: HashMap<&'a [u8], u32>,
}

#[derive(Debug, Clone)]
struct Component<'a> {
    elem_size: usize,
    count: usize,
    data: usize,
    /// The owner map's u32 entries, borrowed from the blob: maps that share
    /// a range share the bytes instead of each holding a copy.
    owners: Option<&'a [u8]>,
}

impl<'a> NewAge<'a> {
    pub fn parse(blob: &'a [u8]) -> Option<Self> {
        if blob.get(..4)? != b"LSMF" {
            return None;
        }
        let stored = u64_le(blob, 8)?;
        let block_offset = usize::try_from(u64_le(blob, 16)?).ok()?;
        let name_block = usize::try_from(u32_le(blob, 32)?).ok()?;
        let count = usize::from(u16_le(blob, 36)?);
        if count > MAX_COMPONENTS {
            return None;
        }
        let checksum_valid = murmur3_x64_128(blob.get(HEADER..)?, SEED).0 == stored;

        let names = HEADER.checked_add(block_offset)?;
        let table = names.checked_add(name_block)?;
        let mut by_index = Vec::with_capacity(count);
        let mut components = HashMap::new();
        for index in 0..count {
            let entry_at = table.checked_add(index * 48)?;
            let entry = blob.get(entry_at..entry_at.checked_add(48)?)?;
            let name_at = usize::try_from(u64_le(entry, 0)?).ok()?;
            let name_len = usize::try_from(u32_le(entry, 8)?).ok()?;
            let name_start = names.checked_add(name_at)?;
            let name = blob.get(name_start..name_start.checked_add(name_len)?)?;
            let name = std::str::from_utf8(name).ok()?;
            let component = Component {
                elem_size: usize::try_from(u32_le(entry, 24)?).ok()?,
                count: usize::try_from(u64_le(entry, 32)?).ok()?,
                data: HEADER.checked_add(usize::try_from(u64_le(entry, 40)?).ok()?)?,
                owners: None,
            };
            by_index.push(name);
            components.insert(name, component);
        }

        let level = components.get("core.v0.Level")?.clone();
        let record = blob.get(level.data..level.data.checked_add(32)?)?;
        let entities_start = u64_le(record, 0)?;
        let entities_end = u64_le(record, 8)?;
        let maps_start = u64_le(record, 16)?;
        let maps_end = u64_le(record, 24)?;
        let mut by_guid = HashMap::new();
        if let Some(guids) = range_bytes(blob, entities_start, entities_end) {
            for (index, guid) in guids.as_chunks::<16>().0.iter().enumerate() {
                by_guid
                    .entry(guid.as_slice())
                    .or_insert(u32::try_from(index).ok()?);
            }
        }
        if let Some(maps) = range_bytes(blob, maps_start, maps_end) {
            for map in maps.as_chunks::<32>().0 {
                let start = u64_le(map, 0)?;
                let end = u64_le(map, 8)?;
                let index = u64_le(map, 16)?;
                let owners = u64_le(map, 24)?;
                // Unused records are all ones.
                let Some(name) = usize::try_from(index).ok().and_then(|i| by_index.get(i)) else {
                    continue;
                };
                let list = match range_bytes(blob, start, end) {
                    Some(raw) => {
                        let count = usize::try_from(owners)
                            .unwrap_or(usize::MAX)
                            .min(raw.len() / 4);
                        raw.get(..count * 4).unwrap_or_default()
                    }
                    None => &[],
                };
                if let Some(component) = components.get_mut(name) {
                    component.owners = Some(list);
                }
            }
        }
        let entity_ids = components.get("core.v0.EntityId").cloned();
        Some(Self {
            blob,
            checksum_valid,
            components,
            entity_ids,
            by_guid,
        })
    }

    /// `(owner entity, element bytes)` for every element of a component.
    pub fn elements(&self, name: &str) -> Vec<(Option<u32>, &'a [u8])> {
        let Some(component) = self.components.get(name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for index in 0..component.count.min(MAX_RANGE) {
            let Some(raw) = index
                .checked_mul(component.elem_size)
                .and_then(|offset| offset.checked_add(component.data))
                .and_then(|start| {
                    self.blob
                        .get(start..start.checked_add(component.elem_size)?)
                })
            else {
                break;
            };
            let owner = component.owners.and_then(|owners| {
                let at = index.checked_mul(4)?;
                Some(u32::from_le_bytes(
                    owners.get(at..at.checked_add(4)?)?.try_into().ok()?,
                ))
            });
            out.push((owner, raw));
        }
        out
    }

    /// The first element each entity owns.
    pub fn by_owner(&self, name: &str) -> HashMap<u32, &'a [u8]> {
        let mut map = HashMap::new();
        for (owner, raw) in self.elements(name) {
            if let Some(owner) = owner {
                map.entry(owner).or_insert(raw);
            }
        }
        map
    }

    /// The only element of a singleton component.
    pub fn single(&self, name: &str) -> Option<&'a [u8]> {
        self.elements(name).first().map(|(_, raw)| *raw)
    }

    pub fn read(&self, offset: u64, len: usize) -> Option<&'a [u8]> {
        let start = HEADER.checked_add(usize::try_from(offset).ok()?)?;
        self.blob.get(start..start.checked_add(len)?)
    }

    /// The elements of a (start, end) range of `size`-byte records.
    pub fn range(&self, start: u64, end: u64, size: usize) -> Vec<&'a [u8]> {
        if size == 0 {
            return Vec::new();
        }
        range_bytes(self.blob, start, end)
            .map(|raw| raw.chunks_exact(size).take(MAX_RANGE).collect())
            .unwrap_or_default()
    }

    /// A range stored at `at` inside `raw`.
    pub fn range_at(&self, raw: &[u8], at: usize, size: usize) -> Vec<&'a [u8]> {
        match (u64_le(raw, at), u64_le(raw, at + 8)) {
            (Some(start), Some(end)) => self.range(start, end, size),
            _ => Vec::new(),
        }
    }

    /// A string view (pointer, length) stored at `at` inside `raw`.
    pub fn string_at(&self, raw: &[u8], at: usize) -> Option<&'a str> {
        let pointer = u64_le(raw, at)?;
        let len = usize::try_from(u32_le(raw, at + 8)?).ok()?;
        if len == 0 || len > 4096 {
            return None;
        }
        std::str::from_utf8(self.read(pointer, len)?).ok()
    }

    /// The entity with this GUID (raw bytes, as stored).
    pub fn entity_by_guid(&self, guid: &[u8; 16]) -> Option<u32> {
        self.by_guid.get(guid.as_slice()).copied()
    }

    /// Owners of a component.
    pub fn owners(&self, name: &str) -> Vec<u32> {
        self.elements(name)
            .into_iter()
            .filter_map(|(owner, _)| owner)
            .collect()
    }

    /// The entity an entity reference (an offset into the EntityId array)
    /// points at.
    pub fn entity(&self, reference: u64) -> Option<u32> {
        let ids = self.entity_ids.as_ref()?;
        let at = HEADER.checked_add(usize::try_from(reference).ok()?)?;
        let relative = at.checked_sub(ids.data)?;
        if relative % 16 != 0 || relative / 16 >= ids.count {
            return None;
        }
        self.by_guid
            .get(self.blob.get(at..at.checked_add(16)?)?)
            .copied()
    }
}

fn range_bytes(blob: &[u8], start: u64, end: u64) -> Option<&[u8]> {
    if start == EMPTY || end == EMPTY || end < start {
        return None;
    }
    let start = HEADER.checked_add(usize::try_from(start).ok()?)?;
    let end = HEADER.checked_add(usize::try_from(end).ok()?)?;
    blob.get(start..end)
}

/// MurmurHash3 x64 128-bit with a 64-bit seed for both halves.
fn murmur3_x64_128(data: &[u8], seed: u64) -> (u64, u64) {
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;
    let (mut h1, mut h2) = (seed, seed);
    let (blocks, tail) = data.as_chunks::<16>();
    for block in blocks {
        let mut k1 = u64::from_le_bytes([
            block[0], block[1], block[2], block[3], block[4], block[5], block[6], block[7],
        ]);
        let mut k2 = u64::from_le_bytes([
            block[8], block[9], block[10], block[11], block[12], block[13], block[14], block[15],
        ]);
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1
            .rotate_left(27)
            .wrapping_add(h2)
            .wrapping_mul(5)
            .wrapping_add(0x52dc_e729);
        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2
            .rotate_left(31)
            .wrapping_add(h1)
            .wrapping_mul(5)
            .wrapping_add(0x3849_5ab5);
    }
    let mut k1: u64 = 0;
    let mut k2: u64 = 0;
    for (index, &byte) in tail.iter().enumerate() {
        if index < 8 {
            k1 |= u64::from(byte) << (8 * index);
        } else {
            k2 |= u64::from(byte) << (8 * (index - 8));
        }
    }
    if tail.len() > 8 {
        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
    }
    if !tail.is_empty() {
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
    }
    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix(h1);
    h2 = fmix(h2);
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    (h1, h2)
}

fn fmix(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
    k ^= k >> 33;
    k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    k ^ (k >> 33)
}
