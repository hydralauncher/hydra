//! `Players/<name>/<world>.map`: what one character has revealed of one world. A plain header
//! (`MapHelper.InternalSaveMap`) then a raw deflate stream of run-length coded map tiles, row
//! by row; a tile whose light is 18 or less is stored as "unrevealed" (kind 0).
//!
//! Some 1.4.5 builds set bit 15 of the release and store the tiles instead as 64 x 64 chunks,
//! each a zlib stream of raw 4-byte `MapTile` structs (`LoadMapVersionCompressed`).

use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use serde::Serialize;

use crate::bytes::Reader;

use super::MAX_TEXT;
use super::net::{self, FILE_TYPE_MAP};

/// The game's tile arrays stop at 8400 x 2400; anything past a generous margin is not a map.
const MAX_TILES: u64 = 16_800 * 4_800;
const LIGHT_HIDDEN_MAX: u8 = 18;
/// Bit 15 of the release marks the chunked layout.
const CHUNKED_FLAG: i32 = 0x8000;
const CHUNK_SIDE: usize = 64;
/// 64 x 64 `MapTile` structs of 4 bytes: type u16, light u8, color and flags u8.
const CHUNK_BYTES: usize = CHUNK_SIDE * CHUNK_SIDE * 4;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MapStats {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 1000)))]
    pub release: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<u32>,
    pub world_id: i32,
    #[cfg_attr(feature = "schemas", schemars(length(max = MAX_TEXT)))]
    pub world_name: String,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 8400)))]
    pub width: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 2400)))]
    pub height: i32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 20_160_000)))]
    pub tiles_revealed: u64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 20_160_000)))]
    pub tiles_total: u64,
    /// Share of the world's tiles this character has revealed, 0 to 100.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub revealed_percent: f64,
    /// Tiles stored as 64 x 64 zlib chunks instead of one run-length stream.
    pub chunked: bool,
    /// The tile stream decoded to the last row.
    pub complete: bool,
}

pub fn read(bytes: &[u8], file: String, modified: Option<i64>) -> Option<MapStats> {
    let mut r = Reader::new(bytes);
    let raw_release = r.i32()?;
    let chunked = raw_release & CHUNKED_FLAG != 0;
    let release = u32::try_from(raw_release & !CHUNKED_FLAG)
        .ok()
        .filter(|v| (93..=1000).contains(v))?;
    let mut revision = None;
    if release >= 135 {
        let meta = net::metadata(&mut r)?;
        if meta.file_type != FILE_TYPE_MAP {
            return None;
        }
        revision = Some(meta.revision);
    }
    let world_name = net::string(&mut r, MAX_TEXT)?;
    let world_id = r.i32()?;
    let height = r.i32()?;
    let width = r.i32()?;
    let total = u64::try_from(width).ok()? * u64::try_from(height).ok()?;
    if total == 0 || total > MAX_TILES {
        return None;
    }
    let tile_kinds = usize::try_from(net::i16(&mut r)?).ok()?;
    let wall_kinds = usize::try_from(net::i16(&mut r)?).ok()?;
    // Liquid, sky, dirt and rock shade counts: fixed by the format, not needed to walk it.
    r.skip(8)?;
    let tile_bits = r.take(tile_kinds.div_ceil(8))?;
    let wall_bits = r.take(wall_kinds.div_ceil(8))?;
    let options = count_bits(tile_bits, tile_kinds) + count_bits(wall_bits, wall_kinds);
    r.skip(options)?;
    let rest = bytes.get(r.pos()..)?;
    let columns = usize::try_from(width).ok()?;
    let rows = usize::try_from(height).ok()?;
    let (revealed, complete) = if chunked {
        walk_chunks(rest, columns, rows)
    } else {
        walk_tiles(rest, columns, rows)
    };
    Some(MapStats {
        file,
        file_modified_at_ms: modified,
        release,
        revision,
        world_id,
        world_name,
        width,
        height,
        tiles_revealed: revealed,
        tiles_total: total,
        revealed_percent: (revealed as f64 * 100.0 / total as f64).min(100.0),
        chunked,
        complete,
    })
}

fn count_bits(bytes: &[u8], count: usize) -> usize {
    (0..count)
        .filter(|&index| {
            bytes
                .get(index / 8)
                .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
        })
        .count()
}

/// Counts revealed tiles following `MapHelper.LoadMapVersion2`.
fn walk_tiles(compressed: &[u8], width: usize, height: usize) -> (u64, bool) {
    let mut stream = Inflate::new(compressed);
    let mut revealed: u64 = 0;
    for _ in 0..height {
        let mut x = 0;
        while x < width {
            let Some(step) = tile(&mut stream) else {
                return (revealed, false);
            };
            // A run never legally passes the row end; clamp what counts, still read its bytes.
            let run = step.run.min(width - x - 1);
            if step.revealed {
                revealed += 1 + run as u64;
            }
            if step.per_tile_light {
                // Each repeat carries its own light; dim ones are not revealed.
                for index in 0..step.run {
                    let light = match stream.byte() {
                        Some(light) => light,
                        None => return (revealed, false),
                    };
                    if light <= LIGHT_HIDDEN_MAX && index < run {
                        revealed = revealed.saturating_sub(1);
                    }
                }
            }
            x += 1 + run;
        }
    }
    (revealed, true)
}

/// Counts revealed tiles of the chunked layout: each chunk is an i32 length (0 or less for an
/// empty chunk) and that many bytes of zlib data, chunks in row-major order.
fn walk_chunks(data: &[u8], width: usize, height: usize) -> (u64, bool) {
    let columns = width.div_ceil(CHUNK_SIDE);
    let chunks = columns * height.div_ceil(CHUNK_SIDE);
    let mut r = Reader::new(data);
    let mut revealed: u64 = 0;
    for chunk in 0..chunks {
        let Some(length) = r.i32() else {
            return (revealed, false);
        };
        let Some(length) = usize::try_from(length).ok().filter(|&n| n > 0) else {
            continue;
        };
        let Some(compressed) = r.take(length) else {
            return (revealed, false);
        };
        // The game keeps whatever a broken chunk inflated to and zero-fills the rest.
        let tiles = decompress_to_vec_zlib_with_limit(compressed, CHUNK_BYTES)
            .unwrap_or_else(|error| error.output);
        let left = chunk % columns * CHUNK_SIDE;
        let top = chunk / columns * CHUNK_SIDE;
        for (index, &[_, _, light, _]) in tiles.as_chunks::<4>().0.iter().enumerate() {
            let x = left + index % CHUNK_SIDE;
            let y = top + index / CHUNK_SIDE;
            if x < width && y < height && light > LIGHT_HIDDEN_MAX {
                revealed += 1;
            }
        }
    }
    (revealed, true)
}

struct Step {
    revealed: bool,
    run: usize,
    /// One light byte per repeat follows when the run's light varies per tile.
    per_tile_light: bool,
}

fn tile(stream: &mut Inflate) -> Option<Step> {
    let header = stream.byte()?;
    let header2 = if header & 1 != 0 { stream.byte()? } else { 0 };
    if header2 & 1 != 0 {
        stream.byte()?;
    }
    let kind = (header & 0x0e) >> 1;
    if matches!(kind, 1 | 2 | 7) {
        if header & 0x10 != 0 {
            stream.byte()?;
        }
        stream.byte()?;
    }
    let varies = header & 0x20 != 0;
    if varies {
        stream.byte()?;
    }
    let run = match header >> 6 {
        1 => usize::from(stream.byte()?),
        2 => usize::try_from(i16::from_le_bytes([stream.byte()?, stream.byte()?])).unwrap_or(0),
        _ => 0,
    };
    Some(Step {
        revealed: kind != 0,
        run,
        per_tile_light: kind != 0 && varies,
    })
}

/// Pulls bytes out of a raw deflate stream through a fixed buffer.
struct Inflate<'a> {
    state: Box<InflateState>,
    input: &'a [u8],
    buffer: Vec<u8>,
    pos: usize,
    len: usize,
    done: bool,
}

impl<'a> Inflate<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self {
            state: InflateState::new_boxed(DataFormat::Raw),
            input,
            buffer: vec![0; 64 * 1024],
            pos: 0,
            len: 0,
            done: false,
        }
    }

    fn byte(&mut self) -> Option<u8> {
        while self.pos >= self.len {
            if self.done {
                return None;
            }
            let result = inflate(&mut self.state, self.input, &mut self.buffer, MZFlush::None);
            self.input = self.input.get(result.bytes_consumed..).unwrap_or(&[]);
            self.pos = 0;
            self.len = result.bytes_written;
            match result.status {
                Ok(MZStatus::StreamEnd) => self.done = true,
                Ok(_) if result.bytes_consumed == 0 && result.bytes_written == 0 => {
                    self.done = true
                }
                Ok(_) => {}
                Err(_) => self.done = true,
            }
        }
        let byte = *self.buffer.get(self.pos)?;
        self.pos += 1;
        Some(byte)
    }
}
