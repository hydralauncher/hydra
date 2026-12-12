//! The world's tile grid (section 1 of a `.wld`), column by column from the left, each column
//! top to bottom. Every cell starts with flag bytes that say which fields follow, and a run
//! length repeats the cell down the column. The layout follows `WorldFile.LoadWorldTiles` of the
//! decompiled 1.4.5.8 game (TEdit's `World.FileV2.cs` reads the same bytes). The biome shares
//! follow `WorldGen.AddUpAlignmentCounts` and `CountTiles`, with the tile sets in `TileID.Sets`.

use serde::Serialize;

use crate::bytes::Reader;

use super::names;
use super::net;

/// The game's tile arrays hold at most 8400 x 2400 cells.
const MAX_WIDTH: usize = 8400;
const MAX_HEIGHT: usize = 2400;
#[cfg(feature = "schemas")]
const MAX_CELLS: u32 = 8400 * 2400;

/// `TileID.Sets.HallowCountCollection`, `CorruptCountCollection` and `CrimsonCountCollection`.
const HALLOW: [usize; 10] = [109, 492, 117, 116, 164, 402, 403, 115, 110, 113];
const CORRUPTION: [usize; 10] = [23, 661, 25, 112, 163, 398, 400, 636, 24, 32];
const CRIMSON: [usize; 10] = [199, 662, 203, 234, 200, 399, 401, 205, 201, 352];
/// Grass, ash grass, stone, jungle grass, sand and snow: the neutral ground in the share.
const NEUTRAL: [usize; 6] = [2, 477, 1, 60, 53, 161];
/// In a "Don't dig up" world corrupt and crimson grass on the surface count too.
const REMIX_CORRUPTION: usize = 474;
const REMIX_CRIMSON: usize = 195;

/// What the world header says about the grid.
pub struct Shape {
    pub width: i32,
    pub height: i32,
    /// Surface line in tiles: ground above it counts five times in the biome shares.
    pub surface: f64,
    pub remix: bool,
}

/// Counts over every cell of the world.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TileStats {
    /// Cells holding a block, plant or furniture piece.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub tiles: u32,
    /// Cells with a background wall.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub walls: u32,
    /// Cells per tile type, most common first. A furniture piece covers several cells.
    #[cfg_attr(feature = "schemas", schemars(length(max = 4096)))]
    pub by_tile: Vec<CellCount>,
    /// Cells per wall type, most common first. Ids past 366 come from tModLoader worlds or a
    /// newer release; the vanilla game clears them on load.
    #[cfg_attr(feature = "schemas", schemars(length(max = 65_536)))]
    pub by_wall: Vec<CellCount>,
    pub liquids: Liquids,
    pub wiring: Wiring,
    pub coatings: Coatings,
    /// Hallow share of the world as the Dryad reports it, 0 to 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub hallow_percent: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub corruption_percent: u8,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub crimson_percent: u8,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CellCount {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 65_535)))]
    pub id: u16,
    /// Tiles carry the game's internal `TileID` name (one tile type spans many items); walls
    /// carry the English wall name. Both from the Terraria Wiki ID lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 64)))]
    pub name: Option<&'static str>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = MAX_CELLS)))]
    pub count: u32,
}

/// Cells holding any amount of each liquid.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Liquids {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub water: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub lava: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub honey: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub shimmer: u32,
}

/// Cells carrying each wire color, and actuators.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Wiring {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub red: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub blue: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub green: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub yellow: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub actuators: u32,
}

/// Cells with paint or a coating on the block or the wall.
#[derive(Debug, Default, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Coatings {
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub painted_tiles: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub painted_walls: u32,
    /// Echo Coating: the block or wall is invisible.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub echo_tiles: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub echo_walls: u32,
    /// Illuminant Coating: the block or wall is drawn fully lit.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub illuminant_tiles: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = MAX_CELLS)))]
    pub illuminant_walls: u32,
}

/// Walks every cell. Returns `None` when the grid does not decode to the header's size.
pub fn read(r: &mut Reader, importance: &[bool], shape: &Shape, end: usize) -> Option<TileStats> {
    let width = usize::try_from(shape.width)
        .ok()
        .filter(|w| (1..=MAX_WIDTH).contains(w))?;
    let height = usize::try_from(shape.height)
        .ok()
        .filter(|h| (1..=MAX_HEIGHT).contains(h))?;
    let mut out = TileStats::default();
    let mut tile_cells = vec![0u32; importance.len()];
    let mut wall_cells = vec![0u32; 1 << 16];
    // Cells as `LoadWorldTiles` weighs them for the biome shares.
    let mut weighted = vec![0u64; importance.len()];
    for _ in 0..width {
        let mut y = 0usize;
        while y < height {
            if r.pos() >= end {
                return None;
            }
            let cell = cell(r, importance)?;
            let cells = cell.run.checked_add(1)?;
            if y + cells > height {
                return None;
            }
            let n = cells as u32;
            if let Some(tile) = cell.tile {
                out.tiles += n;
                *tile_cells.get_mut(usize::from(tile))? += n;
                *weighted.get_mut(usize::from(tile))? += surface_weight(y, cells, shape.surface);
            }
            if cell.wall != 0 {
                out.walls += n;
                *wall_cells.get_mut(usize::from(cell.wall))? += n;
            }
            let flags = cell.flags;
            let count = |on: bool| if on { n } else { 0 };
            if cell.liquid != 0 {
                let liquids = &mut out.liquids;
                match (flags.b2 & 0x80 != 0, cell.liquid) {
                    (true, _) => liquids.shimmer += n,
                    (false, 1) => liquids.water += n,
                    (false, 2) => liquids.lava += n,
                    _ => liquids.honey += n,
                }
            }
            let wiring = &mut out.wiring;
            wiring.red += count(flags.b1 & 2 != 0);
            wiring.blue += count(flags.b1 & 4 != 0);
            wiring.green += count(flags.b1 & 8 != 0);
            wiring.yellow += count(flags.b2 & 0x20 != 0);
            wiring.actuators += count(flags.b2 & 2 != 0);
            let coatings = &mut out.coatings;
            coatings.painted_tiles += count(cell.tile.is_some() && flags.b2 & 8 != 0);
            coatings.painted_walls += count(flags.b0 & 4 != 0 && flags.b2 & 0x10 != 0);
            coatings.echo_tiles += count(flags.b3 & 2 != 0);
            coatings.echo_walls += count(flags.b3 & 4 != 0);
            coatings.illuminant_tiles += count(flags.b3 & 8 != 0);
            coatings.illuminant_walls += count(flags.b3 & 0x10 != 0);
            y += cells;
        }
    }
    out.by_tile = ranked(&tile_cells, names::tile);
    out.by_wall = ranked(&wall_cells, names::wall);
    let sum = |ids: &[usize]| -> u64 {
        ids.iter()
            .map(|&id| weighted.get(id).copied().unwrap_or(0))
            .sum()
    };
    let hallow = sum(&HALLOW);
    let mut corruption = sum(&CORRUPTION);
    let mut crimson = sum(&CRIMSON);
    if shape.remix {
        corruption += sum(&[REMIX_CORRUPTION]);
        crimson += sum(&[REMIX_CRIMSON]);
    }
    let solid = sum(&NEUTRAL) + hallow + corruption + crimson;
    out.hallow_percent = share(hallow, solid);
    out.corruption_percent = share(corruption, solid);
    out.crimson_percent = share(crimson, solid);
    Some(out)
}

/// The four flag bytes; later ones are present only when the bit 0 of the one before is set.
#[derive(Clone, Copy)]
struct Flags {
    b0: u8,
    b1: u8,
    b2: u8,
    b3: u8,
}

struct Cell {
    flags: Flags,
    tile: Option<u16>,
    wall: u16,
    /// 1 water, 2 lava, 3 honey (shimmer is a flag in `b2`).
    liquid: u8,
    /// Copies of this cell below it in the column.
    run: usize,
}

fn cell(r: &mut Reader, importance: &[bool]) -> Option<Cell> {
    let b0 = r.u8()?;
    let b1 = if b0 & 1 != 0 { r.u8()? } else { 0 };
    let b2 = if b1 & 1 != 0 { r.u8()? } else { 0 };
    let b3 = if b2 & 1 != 0 { r.u8()? } else { 0 };
    let mut tile = None;
    if b0 & 2 != 0 {
        let id = if b0 & 0x20 != 0 {
            r.u16()?
        } else {
            u16::from(r.u8()?)
        };
        // A type outside the header's table would crash the game: treat the grid as unreadable.
        if *importance.get(usize::from(id))? {
            // Frame X and Y of a multi-cell piece.
            r.skip(4)?;
        }
        if b2 & 8 != 0 {
            // Paint color.
            r.u8()?;
        }
        tile = Some(id);
    }
    let mut wall = 0u16;
    if b0 & 4 != 0 {
        wall = u16::from(r.u8()?);
        if b2 & 0x10 != 0 {
            // Wall paint color.
            r.u8()?;
        }
    }
    let liquid = (b0 & 0x18) >> 3;
    if liquid != 0 {
        // Liquid amount, 1 to 255.
        r.u8()?;
    }
    if b2 & 0x40 != 0 {
        wall |= u16::from(r.u8()?) << 8;
    }
    let run = match b0 >> 6 {
        0 => 0,
        1 => usize::from(r.u8()?),
        _ => usize::try_from(net::i16(r)?).ok()?,
    };
    Some(Cell {
        flags: Flags { b0, b1, b2, b3 },
        tile,
        wall,
        liquid,
        run,
    })
}

/// `LoadWorldTiles` counts cells at or above the surface line five times.
fn surface_weight(y: usize, cells: usize, surface: f64) -> u64 {
    let cells = cells as u64;
    let top = y as f64;
    if top > surface {
        return cells;
    }
    let last = (y + cells as usize - 1) as f64;
    if last <= surface {
        return cells * 5;
    }
    // The game truncates the split point toward zero.
    let above = ((surface - top + 1.0) as u64).min(cells);
    above * 5 + (cells - above)
}

/// `CountTiles`: rounded to even like `Math.Round`, and at least 1 when any is present.
fn share(part: u64, solid: u64) -> u8 {
    if part == 0 || solid == 0 {
        return 0;
    }
    let percent = (part as f64 / solid as f64 * 100.0).round_ties_even();
    (percent as u8).clamp(1, 100)
}

fn ranked(counts: &[u32], name: fn(u16) -> Option<&'static str>) -> Vec<CellCount> {
    let mut list: Vec<CellCount> = counts
        .iter()
        .enumerate()
        .filter(|(_, count)| **count > 0)
        .filter_map(|(id, &count)| {
            let id = u16::try_from(id).ok()?;
            Some(CellCount {
                id,
                name: name(id),
                count,
            })
        })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then(a.id.cmp(&b.id)));
    list
}
