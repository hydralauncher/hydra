//! Player-state slots right after the schema table: `u32 slot count`, then
//! per slot a script-variable store, the fog-of-war grids, four region flags,
//! the trader stock list, a block this parser skips, and the progression
//! counters (`Xp`, `Talent`, `HealthPiece`, ...). Saves hold two slots; one
//! carries the run and the other is empty, and which one is used varies.

use serde::Serialize;

use super::stream::{count, find_all, snake, string, text};
use crate::bytes::{Reader, u32_le};

/// Fog grid hashes from the save's own grid headers (game constants).
const TSUSHIMA_GRID: u64 = 0x5993_bea9_f9a0_c576;
const IKI_GRID: u64 = 0xe149_d13e_5b29_20c3;
const MAX_SLOTS: usize = 8;
const MAX_GRID_CELLS: usize = 1 << 20;
/// A counters block is `u32 count` then entries; the first is always `Xp`.
const XP_ENTRY: &[u8] = b"\x02\x00\x00\x00Xp";
const MAX_COUNTERS: u32 = 64;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    /// Index of the slot that carries the run (0-based).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 7)))]
    pub slot_index: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8)))]
    pub slot_count: u32,
    /// Script variables in the slot's store (quest blackboard; names are hashed).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100000)))]
    pub script_variables: u32,
    /// `BOK_*` ids held by script variables (challenge-like objectives such as
    /// `BOK_KillWithBrutalStance`); meaning not confirmed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    #[cfg_attr(feature = "schemas", schemars(inner(length(min = 1, max = 256))))]
    pub bok_ids: Vec<String>,
    pub fog: Fog,
    /// The four region flags in save order (izuhara, toyotama, kamiagata, iki).
    /// Set late in a run; likely "region liberated", not confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_flags: Option<RegionFlags>,
    /// Entries in the trader stock list (traders by region and hub).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10000)))]
    pub trader_stock_entries: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counters: Option<Counters>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Fog {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"columns": {"type": "integer", "const": 80}, "rows": {"type": "integer", "const": 320}, "cellSize": {"type": "integer", "const": 5000}, "cells": {"type": "integer", "const": 25600}, "revealedCells": {"type": "integer", "maximum": 25600}, "clearedCells": {"type": "integer", "maximum": 25600}}}])))]
    pub tsushima: Option<FogGrid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"columns": {"type": "integer", "const": 80}, "rows": {"type": "integer", "const": 80}, "cellSize": {"type": "integer", "const": 5000}, "cells": {"type": "integer", "const": 6400}, "revealedCells": {"type": "integer", "maximum": 6400}, "clearedCells": {"type": "integer", "maximum": 6400}}}])))]
    pub iki: Option<FogGrid>,
}

/// One fog-of-war grid: one byte per cell, 255 = hidden, 0 = fully revealed.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FogGrid {
    pub columns: u32,
    pub rows: u32,
    /// Cell edge in world units.
    pub cell_size: u32,
    pub cells: u32,
    /// Cells with any reveal (value below 255).
    pub revealed_cells: u32,
    /// Cells fully revealed (value 0).
    pub cleared_cells: u32,
    /// `revealedCells / cells`, 0-100 with two decimals. The grid includes sea
    /// cells that never reveal, so 100 is out of reach.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub revealed_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RegionFlags {
    pub izuhara: bool,
    pub toyotama: bool,
    pub kamiagata: bool,
    pub iki: bool,
}

/// One progression counter: the game stores three `u32` per name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Tally {
    /// Third value: the balance the game shows (total legend XP, points left to
    /// spend, pieces collected).
    pub balance: u32,
    /// Second value: points spent (technique points, ghost weapon unlocks).
    pub spent: u32,
    /// First value: only set for `xp`, `xpIki`, `stanceUnlock` and
    /// `leaderHeads`; meaning not confirmed.
    pub aux: u32,
}

/// The counters block by the game's own names.
#[derive(Debug, Clone, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Counters {
    /// Legend XP earned on Tsushima (`Xp`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 10000000}, "spent": {"type": "integer", "maximum": 10000000}, "aux": {"type": "integer", "maximum": 10000000}}}])))]
    pub xp: Option<Tally>,
    /// Legend XP earned on Iki Island (`XpIki`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 10000000}, "spent": {"type": "integer", "maximum": 10000000}, "aux": {"type": "integer", "maximum": 10000000}}}])))]
    pub xp_iki: Option<Tally>,
    /// Technique points (`Talent`): `spent` and `balance` left to spend.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 1000}, "spent": {"type": "integer", "maximum": 1000}, "aux": {"type": "integer", "maximum": 1000}}}])))]
    pub talent: Option<Tally>,
    /// Hot springs bathed in, Tsushima and Iki (`HealthPiece`; equals the
    /// `hot_springs` achievement stat).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 20}, "spent": {"type": "integer", "maximum": 20}, "aux": {"type": "integer", "maximum": 20}}}])))]
    pub health_piece: Option<Tally>,
    /// `SamuraiPoint`: equals the `bamboo_strikes` achievement stat; that name
    /// is inferred from the totals (16 + 4), not confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 20}, "spent": {"type": "integer", "maximum": 20}, "aux": {"type": "integer", "maximum": 20}}}])))]
    pub samurai_point: Option<Tally>,
    /// Inari shrines (fox dens) followed (`OmamoriSlotPiece`; 49 exist).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 49}, "spent": {"type": "integer", "maximum": 49}, "aux": {"type": "integer", "maximum": 49}}}])))]
    pub omamori_slot_piece: Option<Tally>,
    /// `ZanshinHealPiece` (zero across the corpus).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 1000}, "spent": {"type": "integer", "maximum": 1000}, "aux": {"type": "integer", "maximum": 1000}}}])))]
    pub zanshin_heal_piece: Option<Tally>,
    /// Ghost weapon unlocks (`NinjaToolUnlock`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 6}, "spent": {"type": "integer", "maximum": 6}, "aux": {"type": "integer", "maximum": 6}}}])))]
    pub ninja_tool_unlock: Option<Tally>,
    /// Stance points from Mongol leaders (`StanceUnlock`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 10000}, "spent": {"type": "integer", "maximum": 10000}, "aux": {"type": "integer", "maximum": 10000}}}])))]
    pub stance_unlock: Option<Tally>,
    /// `LeaderHeads`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 10000}, "spent": {"type": "integer", "maximum": 10000}, "aux": {"type": "integer", "maximum": 10000}}}])))]
    pub leader_heads: Option<Tally>,
    /// `SideMissionGift`: grows with side tales completed (61 + 7 exist).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 68}, "spent": {"type": "integer", "maximum": 68}, "aux": {"type": "integer", "maximum": 68}}}])))]
    pub side_mission_gift: Option<Tally>,
    /// Iki Island animal sanctuaries, 3 of each kind (`CharmedCats`,
    /// `CharmedDeer`, `CharmedMonkeys`).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 3}, "spent": {"type": "integer", "maximum": 3}, "aux": {"type": "integer", "maximum": 3}}}])))]
    pub charmed_cats: Option<Tally>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 3}, "spent": {"type": "integer", "maximum": 3}, "aux": {"type": "integer", "maximum": 3}}}])))]
    pub charmed_deer: Option<Tally>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("allOf" = [{"type": "object", "additionalProperties": true, "properties": {"balance": {"type": "integer", "maximum": 3}, "spent": {"type": "integer", "maximum": 3}, "aux": {"type": "integer", "maximum": 3}}}])))]
    pub charmed_monkeys: Option<Tally>,
    /// Names this parser does not know yet (a later patch could add some).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 32)))]
    pub other: Vec<NamedTally>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NamedTally {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub id: String,
    #[serde(flatten)]
    pub tally: Tally,
}

struct Slot {
    variables: u32,
    bok_ids: Vec<String>,
    fog: Fog,
    regions: Vec<(String, bool)>,
    traders: u32,
    counters: Option<Counters>,
    used: bool,
}

pub struct Slots {
    pub state: Option<PlayerState>,
    /// Where the bytes after the last slot start, when every slot parsed.
    pub end: Option<usize>,
}

pub fn read(bytes: &[u8], at: usize) -> Slots {
    let Some(slot_count) = u32_le(bytes, at) else {
        return Slots {
            state: None,
            end: None,
        };
    };
    let wanted = usize::try_from(slot_count).unwrap_or(0).min(MAX_SLOTS);
    let mut slots = Vec::new();
    let mut pos = at + 4;
    let mut end = None;
    for _ in 0..wanted {
        match read_slot(bytes, pos) {
            Some((slot, next)) => {
                slots.push(slot);
                pos = next;
                end = Some(next);
            }
            // Some saves claim more slots than they hold; the rest is another block.
            None => break,
        }
    }
    let index = slots
        .iter()
        .position(|slot| slot.fog.tsushima.is_some() || slot.fog.iki.is_some())
        .or_else(|| slots.iter().position(|slot| slot.used))
        .or(if slots.is_empty() { None } else { Some(0) });
    let state = index.and_then(|index| {
        let slot = slots.get(index)?;
        Some(PlayerState {
            slot_index: u32::try_from(index).ok()?,
            slot_count,
            script_variables: slot.variables,
            bok_ids: slot.bok_ids.clone(),
            fog: slot.fog.clone(),
            region_flags: region_flags(&slot.regions),
            trader_stock_entries: slot.traders,
            counters: slot.counters.clone(),
        })
    });
    Slots { state, end }
}

fn read_slot(bytes: &[u8], at: usize) -> Option<(Slot, usize)> {
    let mut r = Reader::at(bytes, at);
    r.u32()?;
    let _store_id = r.u32()?;
    let variables = count(&mut r, 8)?;
    let mut bok_ids = Vec::new();
    for _ in 0..variables {
        read_variable(&mut r, &mut bok_ids)?;
    }
    let hashes = count(&mut r, 4)?;
    r.skip(hashes.checked_mul(4)?)?;
    let grids = count(&mut r, 36)?;
    let mut fog = Fog::default();
    for _ in 0..grids {
        let (hash, grid) = read_grid(&mut r)?;
        match hash {
            TSUSHIMA_GRID => fog.tsushima = Some(grid),
            IKI_GRID => fog.iki = Some(grid),
            _ => {}
        }
    }
    let region_count = count(&mut r, 5)?;
    let mut regions = Vec::with_capacity(region_count);
    for _ in 0..region_count {
        let name = text(&mut r)?;
        regions.push((name, r.u8()? != 0));
    }
    let traders = count(&mut r, 24)?;
    for _ in 0..traders {
        r.skip(8)?;
        for _ in 0..4 {
            string(&mut r)?;
        }
    }
    let (counters, next) = find_counters(bytes, r.pos())?;
    let used = variables > 0
        || grids > 0
        || counters
            .as_ref()
            .is_some_and(|c| c.xp.is_some_and(|xp| xp != Tally::default()));
    let slot = Slot {
        variables: u32::try_from(variables).ok()?,
        bok_ids,
        fog,
        regions,
        traders: u32::try_from(traders).ok()?,
        counters,
        used,
    };
    Some((slot, next))
}

/// `u32 key hash, u32 field count`, then per field `u64 field hash`, the type
/// name, the value and one trailing byte.
fn read_variable(r: &mut Reader, bok_ids: &mut Vec<String>) -> Option<()> {
    r.u32()?;
    let fields = count(r, 14)?;
    for _ in 0..fields {
        r.u64()?;
        let kind = string(r)?;
        match kind {
            b"int" | b"float" => r.skip(4)?,
            b"bool" => r.skip(1)?,
            b"OID" | b"TBID" => r.skip(8)?,
            b"BOK" => {
                let id = text(r)?;
                if !id.is_empty() && bok_ids.len() < 64 && !bok_ids.contains(&id) {
                    bok_ids.push(id);
                }
            }
            _ => return None,
        }
        r.u8()?;
    }
    Some(())
}

fn read_grid(r: &mut Reader) -> Option<(u64, FogGrid)> {
    let hash = r.u64()?;
    r.u32()?;
    let (x0, z0, x1, z1) = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
    let cell_size = r.u32()?;
    let cells = usize::try_from(r.u32()?).ok()?;
    if cells > MAX_GRID_CELLS || cell_size == 0 {
        return None;
    }
    let data = r.take(cells)?;
    let span = |lo: i32, hi: i32| {
        u32::try_from((i64::from(hi) - i64::from(lo)) / i64::from(cell_size)).ok()
    };
    let columns = span(x0, x1)?;
    let rows = span(z0, z1)?;
    let revealed = data.iter().filter(|&&v| v != u8::MAX).count();
    let cleared = data.iter().filter(|&&v| v == 0).count();
    let percent = if cells == 0 {
        0.0
    } else {
        (revealed as f64 * 10_000.0 / cells as f64).round() / 100.0
    };
    Some((
        hash,
        FogGrid {
            columns,
            rows,
            cell_size,
            cells: u32::try_from(cells).ok()?,
            revealed_cells: u32::try_from(revealed).ok()?,
            cleared_cells: u32::try_from(cleared).ok()?,
            revealed_percent: percent,
        },
    ))
}

fn region_flags(regions: &[(String, bool)]) -> Option<RegionFlags> {
    let flag = |name: &str| regions.iter().find(|(id, _)| id == name).map(|(_, f)| *f);
    Some(RegionFlags {
        izuhara: flag("Izuhara")?,
        toyotama: flag("Toyotama")?,
        kamiagata: flag("Kamiagata")?,
        iki: flag("Iki")?,
    })
}

/// The counters block is the first `u32 n` + `Xp` entry after the trader list.
fn find_counters(bytes: &[u8], from: usize) -> Option<(Option<Counters>, usize)> {
    for hit in find_all(bytes, XP_ENTRY, from, 16) {
        let Some(start) = hit.checked_sub(4) else {
            continue;
        };
        let n = u32_le(bytes, start)?;
        if n == 0 || n > MAX_COUNTERS {
            continue;
        }
        if let Some((counters, next)) = read_counters(bytes, start) {
            return Some((Some(counters), next));
        }
    }
    None
}

fn read_counters(bytes: &[u8], at: usize) -> Option<(Counters, usize)> {
    let mut r = Reader::at(bytes, at);
    let n = count(&mut r, 16)?;
    let mut counters = Counters::default();
    for _ in 0..n {
        let name = text(&mut r)?;
        let aux = r.u32()?;
        let spent = r.u32()?;
        let balance = r.u32()?;
        let tally = Tally {
            balance,
            spent,
            aux,
        };
        let slot = match name.as_str() {
            "Xp" => &mut counters.xp,
            "XpIki" => &mut counters.xp_iki,
            "Talent" => &mut counters.talent,
            "HealthPiece" => &mut counters.health_piece,
            "SamuraiPoint" => &mut counters.samurai_point,
            "OmamoriSlotPiece" => &mut counters.omamori_slot_piece,
            "ZanshinHealPiece" => &mut counters.zanshin_heal_piece,
            "NinjaToolUnlock" => &mut counters.ninja_tool_unlock,
            "StanceUnlock" => &mut counters.stance_unlock,
            "LeaderHeads" => &mut counters.leader_heads,
            "SideMissionGift" => &mut counters.side_mission_gift,
            "CharmedCats" => &mut counters.charmed_cats,
            "CharmedDeer" => &mut counters.charmed_deer,
            "CharmedMonkeys" => &mut counters.charmed_monkeys,
            _ => {
                if counters.other.len() < 32 {
                    counters.other.push(NamedTally {
                        id: snake(&name),
                        tally,
                    });
                }
                continue;
            }
        };
        *slot = Some(tally);
    }
    Some((counters, r.pos()))
}
