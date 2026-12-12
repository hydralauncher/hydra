//! The object streams inside `SS` tokens (entity state, facts, ...).
//!
//! A stream body starts with `SXAP` and the payload's three version ints.
//! Entity streams then hold records with explicit sizes:
//!
//! ```text
//! "BLCK" u16 name, u32 size, records          a block
//! "AVAL" / "PORP" u16 name, u16 type, u32 size, value
//! ```
//!
//! The first unknown tag ends the records; the rest is the entity's native
//! inventory (see `inventory.rs`). Values inside records:
//!
//! - fixed-size scalars by type name; `CName` and enums are u16 name indexes;
//! - `String` is the packed string;
//! - structs are `00`, then fields (u16 name, u16 type, u32 size counting
//!   itself, value), then u16 0; fields equal to their default are left out;
//! - `array:2,0,T` is a u32 count and the elements back to back;
//! - an inline `handle:T` object is `00 01`, u32 id, u16 class, u8 flag, then
//!   fields as in a struct.

use super::payload::{Save, packed_string};
use crate::bytes::{u16_le, u32_le, u64_le};

const MAX_DEPTH: usize = 24;

#[derive(Debug, Clone)]
pub enum Val {
    Bool(bool),
    Int(i64),
    Float(f64),
    /// CName or enum value.
    Name(String),
    Text(String),
    Struct(Vec<(String, Val)>),
    Array(Vec<Val>),
    /// An inline object: its fields (the class name is not kept).
    Object(Vec<(String, Val)>),
    /// A value this decoder does not interpret.
    Raw,
}

impl Val {
    pub fn get(&self, name: &str) -> Option<&Val> {
        match self {
            Val::Struct(fields) | Val::Object(fields) => fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Val::Int(v) => Some(*v),
            Val::Bool(v) => Some(i64::from(*v)),
            _ => None,
        }
    }

    pub fn float(&self) -> Option<f64> {
        match self {
            Val::Float(v) => Some(*v),
            Val::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn bool(&self) -> Option<bool> {
        match self {
            Val::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Val::Name(v) | Val::Text(v) => Some(v),
            _ => None,
        }
    }

    pub fn items(&self) -> &[Val] {
        match self {
            Val::Array(items) => items,
            _ => &[],
        }
    }

    /// `SItemUniqueId`-style struct: its `value` field (0 when left out).
    pub fn unique_id(&self) -> Option<u32> {
        match self {
            Val::Struct(_) => Some(
                self.get("value")
                    .and_then(Val::int)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0),
            ),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Record {
    Block(String, Vec<Record>),
    Prop(String, Val),
}

pub fn block<'a>(records: &'a [Record], name: &str) -> Option<&'a [Record]> {
    records.iter().find_map(|record| match record {
        Record::Block(block, inner) if block == name => Some(inner.as_slice()),
        _ => None,
    })
}

pub fn prop<'a>(records: &'a [Record], name: &str) -> Option<&'a Val> {
    records.iter().find_map(|record| match record {
        Record::Prop(prop, value) if prop == name => Some(value),
        _ => None,
    })
}

/// Splits the `SXAP` header off a stream: the body and the three version
/// ints the stream was written with.
pub fn body(stream: &[u8]) -> Option<(&[u8], [u32; 3])> {
    if stream.get(..4)? != b"SXAP" {
        return None;
    }
    let version = [u32_le(stream, 4)?, u32_le(stream, 8)?, u32_le(stream, 12)?];
    Some((stream.get(16..)?, version))
}

/// Decodes the records at the start of `bytes`; returns them and the number
/// of bytes they took.
pub fn records(save: &Save, bytes: &[u8]) -> (Vec<Record>, usize) {
    read_records(save, bytes, 0)
}

fn read_records(save: &Save, bytes: &[u8], depth: usize) -> (Vec<Record>, usize) {
    let mut out = Vec::new();
    let mut at = 0usize;
    if depth > MAX_DEPTH {
        return (out, 0);
    }
    while let Some(tag) = bytes.get(at..at + 4) {
        match tag {
            b"BLCK" => {
                let (Some(name), Some(size)) = (u16_le(bytes, at + 4), u32_le(bytes, at + 6))
                else {
                    break;
                };
                let start = at + 10;
                let Some(inner) = bytes.get(start..start.saturating_add(size as usize)) else {
                    break;
                };
                let (children, _) = read_records(save, inner, depth + 1);
                out.push(Record::Block(save.name_at(name).to_owned(), children));
                at = start + inner.len();
            }
            b"AVAL" | b"PORP" => {
                let (Some(name), Some(ty), Some(size)) = (
                    u16_le(bytes, at + 4),
                    u16_le(bytes, at + 6),
                    u32_le(bytes, at + 8),
                ) else {
                    break;
                };
                let start = at + 12;
                let Some(raw) = bytes.get(start..start.saturating_add(size as usize)) else {
                    break;
                };
                let value = sized(save, save.name_at(ty), raw, depth + 1);
                out.push(Record::Prop(save.name_at(name).to_owned(), value));
                at = start + raw.len();
            }
            _ => break,
        }
    }
    (out, at)
}

/// A value whose size is known: decoded only when it uses all of `raw`.
fn sized(save: &Save, ty: &str, raw: &[u8], depth: usize) -> Val {
    let mut at = 0;
    match value(save, ty, raw, &mut at, depth) {
        Some(value) if at == raw.len() => value,
        _ => Val::Raw,
    }
}

fn fixed_width(ty: &str) -> Option<usize> {
    Some(match ty {
        "Bool" | "Uint8" | "Int8" => 1,
        "Uint16" | "Int16" | "CName" => 2,
        "Uint32" | "Int32" | "Float" => 4,
        "Uint64" | "Int64" | "Double" => 8,
        "CGUID" => 16,
        _ if is_enum(ty) => 2,
        _ => return None,
    })
}

/// Enum type names start with `E` or `e` followed by a capital
/// (`EDifficultyMode`, `eGwintFaction`); `EntityHandle` does not.
fn is_enum(ty: &str) -> bool {
    let mut chars = ty.chars();
    matches!(chars.next(), Some('E' | 'e')) && chars.next().is_some_and(|c| c.is_ascii_uppercase())
}

fn value(save: &Save, ty: &str, bytes: &[u8], at: &mut usize, depth: usize) -> Option<Val> {
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(width) = fixed_width(ty) {
        let raw = bytes.get(*at..*at + width)?;
        *at += width;
        return Some(scalar(save, ty, raw));
    }
    if ty == "String" {
        return packed_string(bytes, at).map(Val::Text);
    }
    if let Some(inner) = ty.strip_prefix("array:") {
        // `array:2,0,T`: skip the two numbers before the element type.
        let inner = inner.splitn(3, ',').nth(2).unwrap_or(inner);
        let count = usize::try_from(u32_le(bytes, *at)?).ok()?;
        *at += 4;
        if count > bytes.len().saturating_sub(*at) {
            return None;
        }
        let mut items = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            items.push(value(save, inner, bytes, at, depth + 1)?);
        }
        return Some(Val::Array(items));
    }
    if ty.starts_with("handle:") || ty.starts_with("ptr:") {
        if bytes.get(*at..*at + 2)? != [0, 1] {
            return None;
        }
        *at += 9;
        return fields(save, bytes, at, depth).map(Val::Object);
    }
    // Any other type is a struct.
    if *bytes.get(*at)? != 0 {
        return None;
    }
    *at += 1;
    fields(save, bytes, at, depth).map(Val::Struct)
}

/// (u16 name, u16 type, u32 size counting itself, value)* then u16 0.
fn fields(save: &Save, bytes: &[u8], at: &mut usize, depth: usize) -> Option<Vec<(String, Val)>> {
    let mut out = Vec::new();
    loop {
        let name = u16_le(bytes, *at)?;
        if name == 0 {
            *at += 2;
            return Some(out);
        }
        let ty = u16_le(bytes, *at + 2)?;
        let size = usize::try_from(u32_le(bytes, *at + 4)?).ok()?;
        if size < 4 {
            return None;
        }
        let raw = bytes.get(*at + 8..(*at + 4).checked_add(size)?)?;
        out.push((
            save.name_at(name).to_owned(),
            sized(save, save.name_at(ty), raw, depth + 1),
        ));
        *at += 4 + size;
    }
}

fn scalar(save: &Save, ty: &str, raw: &[u8]) -> Val {
    let u16v = || u16_le(raw, 0).unwrap_or(0);
    let u32v = || u32_le(raw, 0).unwrap_or(0);
    let u64v = || u64_le(raw, 0).unwrap_or(0);
    match ty {
        "Bool" => Val::Bool(raw.first().is_some_and(|&b| b != 0)),
        "Uint8" => Val::Int(i64::from(raw.first().copied().unwrap_or(0))),
        "Int8" => Val::Int(i64::from(raw.first().copied().unwrap_or(0) as i8)),
        "Uint16" => Val::Int(i64::from(u16v())),
        "Int16" => Val::Int(i64::from(u16v() as i16)),
        "Uint32" => Val::Int(i64::from(u32v())),
        "Int32" => Val::Int(i64::from(u32v() as i32)),
        "Float" => Val::Float(f64::from(f32::from_bits(u32v()))),
        "Uint64" | "Int64" => Val::Int(u64v() as i64),
        "Double" => Val::Float(f64::from_bits(u64v())),
        "CGUID" => Val::Raw,
        _ => Val::Name(save.name_at(u16v()).to_owned()),
    }
}
