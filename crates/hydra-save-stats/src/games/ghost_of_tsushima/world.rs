//! World state: a fixed-shape table of about 14,000 state nodes (quests,
//! objectives, activities; names are hashed), then the table of node name
//! hashes, a short list of tracked nodes and a list of hash pairs.
//!
//! Layout after `MARKER, 0xE22E505F`: `u8 version, u32 node count`,
//! the root's 6 data bytes, then per other node `u8 depth, depth x u16 path
//! (parent group ids, then the node id), 6 data bytes`. The first data byte is
//! the state (0, 1, 2 or 255); a completed node also stores a completion
//! sequence number in bytes 2-3. Then `u8, u16 leaf count, u32 name count` and
//! one `u64` name hash per node id.
//!
//! Collections and gear ownership are groups of nodes. The Apollo savepatch
//! for the PS4 game (`PS4/CUSA11456.savepatch`, GPL-3.0; offsets and counts
//! only, no code) writes state 2 into runs of these nodes for its "Have All
//! Banners / Mongol Artifacts / Records / Singing Crickets" and "Add Armors"
//! cheats. Its v1.12 and v1.13 offsets land on four node groups of exactly
//! 80, 50, 40 and 20 children, the game's totals (PowerPyx collectibles
//! guide). Its v1.00 armour upgrade list has the same order as the armour
//! groups here, and the gear table's upgrade levels confirm six of them. The
//! groups are found by the name hash of their parent id, which is the same in
//! every save.

use serde::Serialize;

use super::stream::{MARKER, count, find_all};
use crate::bytes::{Reader, u64_le};

/// The id the world-state block opens with (same id as the script stores).
const STORE_ID: [u8; 4] = [0x5f, 0x50, 0x2e, 0xe2];
const MAX_DEPTH: u8 = 16;
/// Node state byte for a completed node.
const DONE: u8 = 2;

/// Collection groups: parent name hash and the game's total.
const BANNERS: (u64, usize) = (0xbd92_7a87_0cd6_4be8, 80);
const MONGOL_ARTIFACTS: (u64, usize) = (0x01b4_7653_2410_99dc, 50);
const RECORDS: (u64, usize) = (0xcacd_70f2_39f2_4311, 40);
const SINGING_CRICKETS: (u64, usize) = (0xcaca_c927_c924_88eb, 20);

/// Gear with an upgrade track: gear table id, parent name hash of its upgrade
/// nodes, and how many nodes the group has. The first node is 0 until the
/// item is owned, 1 when its first upgrade can be bought and 2 once bought.
const UPGRADE_GROUPS: [(&str, u64, usize); 10] = [
    ("ChestTraveler", 0x6dd2_af3e_ac87_594d, 5),
    ("ChestSamurai", 0x4f8c_f4d6_23c0_943e, 5),
    ("ChestArcher", 0x805c_3bdc_73bd_f595, 5),
    ("ChestKensei", 0xc7df_f7c9_6318_3f2b, 5),
    ("ChestGosaku", 0x4e78_2a02_b5db_78f5, 5),
    ("ChestSakai", 0xc954_e598_39c6_ec6d, 5),
    ("ChestRonin", 0xab6b_1ee4_7a07_c8fe, 5),
    ("ChestNinja", 0x2b24_7579_8eec_8c15, 5),
    ("ChestMonkey", 0xdab6_4192_4ba5_3477, 5),
    ("Longbow", 0xab45_7cd1_5f0b_e3c6, 6),
];

/// One collectible type: which of the game's items this run has collected.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub collected: u32,
    pub total: u32,
    /// 1-based position of each collected item in the game's own list order
    /// (the save has no names for them).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<u32>,
}

/// The collectibles the game's Collections menu counts, from the world state.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Collections {
    /// Sashimono banners (80).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"total": {"type": "integer", "const": 80}, "collected": {"type": "integer", "maximum": 80}, "found": {"type": "array", "minItems": 1, "maxItems": 80, "uniqueItems": true, "items": {"type": "integer", "minimum": 1, "maximum": 80}}}}])))]
    pub sashimono_banners: Option<Collection>,
    /// Mongol artifacts (50).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"total": {"type": "integer", "const": 50}, "collected": {"type": "integer", "maximum": 50}, "found": {"type": "array", "minItems": 1, "maxItems": 50, "uniqueItems": true, "items": {"type": "integer", "minimum": 1, "maximum": 50}}}}])))]
    pub mongol_artifacts: Option<Collection>,
    /// Records (40).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"total": {"type": "integer", "const": 40}, "collected": {"type": "integer", "maximum": 40}, "found": {"type": "array", "minItems": 1, "maxItems": 40, "uniqueItems": true, "items": {"type": "integer", "minimum": 1, "maximum": 40}}}}])))]
    pub records: Option<Collection>,
    /// Singing crickets (20).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"total": {"type": "integer", "const": 20}, "collected": {"type": "integer", "maximum": 20}, "found": {"type": "array", "minItems": 1, "maxItems": 20, "uniqueItems": true, "items": {"type": "integer", "minimum": 1, "maximum": 20}}}}])))]
    pub singing_crickets: Option<Collection>,
}

/// Ownership of one item with an upgrade track in the world state.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct GearOwnership {
    /// Gear table id.
    #[cfg_attr(
        feature = "schemas",
        schemars(regex(
            pattern = r"^(ChestTraveler|ChestSamurai|ChestArcher|ChestKensei|ChestGosaku|ChestSakai|ChestRonin|ChestNinja|ChestMonkey|Longbow)$"
        ))
    )]
    pub id: String,
    /// The first upgrade node is unlocked or bought.
    pub owned: bool,
    /// Upgrade nodes completed; they always complete in order. Not the same
    /// number as the gear table's `level` (the longbow's row stays at 0).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 5)))]
    pub upgrades_bought: u32,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorldState {
    pub version: u32,
    /// Nodes in the table, root included (fixed per game version: 14,207).
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 14207)))]
    pub nodes: u32,
    /// State 0: not started or locked (best guess).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub not_started: u32,
    /// State 1: available or in progress (best guess).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub active: u32,
    /// State 2: completed. Grows with progress.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub completed: u32,
    /// State 255: never used by the run (constant 176 in the corpus).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 176)))]
    pub unused: u32,
    /// Any other state byte.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub other_state: u32,
    /// Completed nodes by depth: depth 1 are top-level nodes, depth 2 and 3
    /// their children.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub completed_depth1: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub completed_depth2: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 14207)))]
    pub completed_depth3: u32,
    /// Highest completion sequence number stored on a completed node; the
    /// game bumps it on every completion, including repeats.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65535)))]
    pub completion_sequence: u32,
    /// Entries in the node name table (11,222 = every node and group id).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 11222)))]
    pub name_table_size: u32,
    /// `(u32 node id, u32 value)` pairs after the name table; small node ids
    /// with small values, likely tracked or pinned tales.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub tracked_nodes: u32,
    /// `(u64, u64)` hash pairs after that (15 in every save seen).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub hash_pairs: u32,
}

pub struct World {
    pub state: WorldState,
    pub collections: Option<Collections>,
    pub gear_ownership: Vec<GearOwnership>,
    /// The name table covers every id the node paths use.
    pub names_consistent: bool,
    pub end: usize,
}

pub fn read(bytes: &[u8], from: usize) -> Option<World> {
    let mut opening = [0u8; 8];
    opening[..4].copy_from_slice(&MARKER);
    opening[4..].copy_from_slice(&STORE_ID);
    find_all(bytes, &opening, from, 64)
        .into_iter()
        .find_map(|hit| read_at(bytes, hit + opening.len()))
}

fn read_at(bytes: &[u8], at: usize) -> Option<World> {
    let mut r = Reader::at(bytes, at);
    let version = u32::from(r.u8()?);
    let nodes = count(&mut r, 7)?;
    if nodes == 0 {
        return None;
    }
    let mut state = WorldState {
        version,
        nodes: u32::try_from(nodes).ok()?,
        not_started: 0,
        active: 0,
        completed: 0,
        unused: 0,
        other_state: 0,
        completed_depth1: 0,
        completed_depth2: 0,
        completed_depth3: 0,
        completion_sequence: 0,
        name_table_size: 0,
        tracked_nodes: 0,
        hash_pairs: 0,
    };
    let root = r.take(6)?;
    tally(&mut state, 0, root);
    let mut max_id: u32 = 0;
    // Parent id and state byte of every node below depth 1, in table order.
    // `count` above bounds the node count by the bytes left.
    let mut children: Vec<(u16, u8)> = Vec::with_capacity(nodes);
    for _ in 1..nodes {
        let depth = r.u8()?;
        if depth > MAX_DEPTH {
            return None;
        }
        let mut parent = None;
        let mut last = None;
        for _ in 0..depth {
            let id = r.u16()?;
            max_id = max_id.max(u32::from(id));
            parent = last;
            last = Some(id);
        }
        let data = r.take(6)?;
        tally(&mut state, depth, data);
        if let (Some(parent), Some(&kind)) = (parent, data.first()) {
            children.push((parent, kind));
        }
    }
    r.u8()?;
    r.u16()?;
    let names = count(&mut r, 8)?;
    let name_table = r.take(names.checked_mul(8)?)?;
    state.name_table_size = u32::try_from(names).ok()?;
    let tracked = count(&mut r, 8)?;
    r.skip(tracked.checked_mul(8)?)?;
    state.tracked_nodes = u32::try_from(tracked).ok()?;
    let pairs = count(&mut r, 16)?;
    r.skip(pairs.checked_mul(16)?)?;
    state.hash_pairs = u32::try_from(pairs).ok()?;
    let groups = Groups {
        children: &children,
        names: name_table,
    };
    Some(World {
        names_consistent: u64::from(state.name_table_size) == u64::from(max_id) + 1,
        collections: groups.collections(),
        gear_ownership: groups.gear_ownership(),
        state,
        end: r.pos(),
    })
}

/// Node groups looked up by the name hash of their parent id.
struct Groups<'a> {
    children: &'a [(u16, u8)],
    names: &'a [u8],
}

impl Groups<'_> {
    /// State bytes of the group's children in table order, when the group
    /// exists and has the expected size.
    fn states(&self, (hash, size): (u64, usize)) -> Option<Vec<u8>> {
        let id = (0..self.names.len() / 8).find(|&i| u64_le(self.names, i * 8) == Some(hash))?;
        let id = u16::try_from(id).ok()?;
        let states: Vec<u8> = self
            .children
            .iter()
            .filter(|(parent, _)| *parent == id)
            .map(|(_, kind)| *kind)
            .collect();
        (states.len() == size).then_some(states)
    }

    fn collection(&self, group: (u64, usize)) -> Option<Collection> {
        let states = self.states(group)?;
        let found: Vec<u32> = (1u32..)
            .zip(&states)
            .filter(|(_, kind)| **kind == DONE)
            .map(|(at, _)| at)
            .collect();
        Some(Collection {
            collected: u32::try_from(found.len()).ok()?,
            total: u32::try_from(states.len()).ok()?,
            found,
        })
    }

    fn collections(&self) -> Option<Collections> {
        let out = Collections {
            sashimono_banners: self.collection(BANNERS),
            mongol_artifacts: self.collection(MONGOL_ARTIFACTS),
            records: self.collection(RECORDS),
            singing_crickets: self.collection(SINGING_CRICKETS),
        };
        let any = out.sashimono_banners.is_some()
            || out.mongol_artifacts.is_some()
            || out.records.is_some()
            || out.singing_crickets.is_some();
        any.then_some(out)
    }

    fn gear_ownership(&self) -> Vec<GearOwnership> {
        UPGRADE_GROUPS
            .iter()
            .filter_map(|&(id, hash, size)| {
                let states = self.states((hash, size))?;
                // The last node of each group is not an upgrade step.
                let steps = states.get(..size.saturating_sub(1))?;
                let bought = steps.iter().take_while(|&&kind| kind == DONE).count();
                Some(GearOwnership {
                    id: id.to_owned(),
                    owned: matches!(steps.first().copied(), Some(1 | DONE)),
                    upgrades_bought: u32::try_from(bought).ok()?,
                })
            })
            .collect()
    }
}

fn tally(state: &mut WorldState, depth: u8, data: &[u8]) {
    let Some(&kind) = data.first() else {
        return;
    };
    match kind {
        0 => state.not_started += 1,
        1 => state.active += 1,
        2 => {
            state.completed += 1;
            match depth {
                1 => state.completed_depth1 += 1,
                2 => state.completed_depth2 += 1,
                3 => state.completed_depth3 += 1,
                _ => {}
            }
            if data.get(1) == Some(&0x10) {
                let sequence = data
                    .get(2..4)
                    .and_then(|raw| <[u8; 2]>::try_from(raw).ok())
                    .map_or(0, |raw| u32::from(u16::from_le_bytes(raw)));
                state.completion_sequence = state.completion_sequence.max(sequence);
            }
        }
        u8::MAX => state.unused += 1,
        _ => state.other_state += 1,
    }
}
