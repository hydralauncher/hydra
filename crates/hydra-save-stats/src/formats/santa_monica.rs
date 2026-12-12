//! Pieces of Santa Monica Studio's save records that God of War (2018) and
//! God of War Ragnarök share on PC, both confirmed on real saves of each game.
//!
//! - The checkpoint title: a NUL-terminated UTF-8 string of at most 0x100
//!   bytes, "Realm - Area - Objective" in the game's language.
//! - The realm index both games store next to the save counter (0 Midgard,
//!   1 Muspelheim, ...). Every index here was seen with titles that name the
//!   same realm, in several languages.
//! - The hero attribute table: `u64 0x00004895C643225F`, `u32 rows`,
//!   `u32 id count`, `u32 word count`, then rows of `{u64 id, u32 quantity,
//!   u32 aux}`. Its rows are the player's wallet and unlocks: XP, Hacksilver,
//!   resources and gear, keyed by name hashes (Kratos's XP and Hacksilver have
//!   the same ids in both games). What follows the rows is not read.
//!
//! The table's layout comes from public save editors (Lucasifium's
//! universal-save-editor, GPL-3.0, and the Forja editors, no license; facts
//! only, no code copied).

use serde::Serialize;

use crate::bytes::{Reader, u64_le};

/// First word of the hero attribute table (`5F 22 43 C6 95 48 00 00`).
pub const ATTRIBUTE_TABLE_MARKER: u64 = 0x0000_4895_c643_225f;
/// Kratos's XP (`EconomyXP`) in both games.
pub const KRATOS_XP: u64 = 0x9c7c_f61c_839b_9a8a;
/// Hacksilver in both games.
pub const HACKSILVER: u64 = 0x5ae8_0674_d240_529e;
/// Bytes before the first row: marker, row count, id count, word count.
const TABLE_HEADER: usize = 20;
const ROW: usize = 16;
pub const TITLE_BYTES: usize = 0x100;

/// A realm by the index the save stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Realm {
    Midgard,
    Muspelheim,
    Niflheim,
    Asgard,
    Svartalfheim,
    Helheim,
    Alfheim,
    Jotunheim,
    Vanaheim,
    /// Sindri's house, Ragnarök's hub between the realms.
    SindrisHouse,
}

impl Realm {
    /// Index 8 was never seen and stays unnamed.
    pub fn from_index(index: u32) -> Option<Self> {
        Some(match index {
            0 => Self::Midgard,
            1 => Self::Muspelheim,
            2 => Self::Niflheim,
            3 => Self::Asgard,
            4 => Self::Svartalfheim,
            5 => Self::Helheim,
            6 => Self::Alfheim,
            7 => Self::Jotunheim,
            9 => Self::Vanaheim,
            10 => Self::SindrisHouse,
            _ => return None,
        })
    }
}

/// The checkpoint title at `at`: text up to the first NUL inside
/// [`TITLE_BYTES`]. `None` when the field is cut off, not UTF-8, unterminated,
/// empty, or holds control characters.
pub fn title(bytes: &[u8], at: usize) -> Option<String> {
    let field = bytes.get(at..at.checked_add(TITLE_BYTES)?)?;
    let end = field.iter().position(|&byte| byte == 0)?;
    let text = std::str::from_utf8(&field[..end]).ok()?;
    if text.trim().is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

/// The hero attribute table: rows of id and quantity.
pub struct AttributeTable {
    rows: Vec<(u64, u32)>,
}

impl AttributeTable {
    /// Reads the table that starts at the marker at `bytes[0]`. Every row must
    /// fit in `bytes`, and there are at most `max_rows`.
    pub fn read(bytes: &[u8], max_rows: usize) -> Option<Self> {
        if u64_le(bytes, 0)? != ATTRIBUTE_TABLE_MARKER {
            return None;
        }
        let mut reader = Reader::at(bytes, 8);
        let count = usize::try_from(reader.u32()?).ok()?;
        if count > max_rows || TABLE_HEADER + count.checked_mul(ROW)? > bytes.len() {
            return None;
        }
        reader.seek(TABLE_HEADER)?;
        let mut rows = Vec::with_capacity(count);
        for _ in 0..count {
            let id = reader.u64()?;
            let quantity = reader.u32()?;
            reader.u32()?;
            rows.push((id, quantity));
        }
        Some(Self { rows })
    }

    /// Bytes from the marker to the end of the last row, for a table whose
    /// first [`TABLE_HEADER`] bytes are `head`.
    pub fn byte_len(head: &[u8], max_rows: usize) -> Option<usize> {
        if u64_le(head, 0)? != ATTRIBUTE_TABLE_MARKER {
            return None;
        }
        let count = usize::try_from(crate::bytes::u32_le(head, 8)?).ok()?;
        (count <= max_rows).then(|| TABLE_HEADER + count * ROW)
    }

    pub const HEADER_BYTES: usize = TABLE_HEADER;

    /// The quantity of the first row with `id`; `None` when the table has no
    /// such row (the game leaves out what the player never got).
    pub fn quantity(&self, id: u64) -> Option<u32> {
        self.rows
            .iter()
            .find(|(row, _)| *row == id)
            .map(|(_, quantity)| *quantity)
    }
}
