//! The decoded payload: a token stream plus three tables at its end.
//!
//! ```text
//! 0      "SAV3" u32 saveVersion, u32 gameVersion, u32 buildVersion
//! 16     top-level tokens, back to back
//! nm     "NM" "MANU" u32 count, u32 0, count x (u8 len, Latin-1 bytes), u32 0, "ENOD"
//! rb     "RB" u32 count, count x (u16 name, u32 offset): one per top-level "BS"
//! vt-10  u32 nm, u32 rb, "SC"
//! vt     u32 count, count x (u32 offset, u32 size): the span of every token
//! end-6  u32 vt, "SE"
//! ```
//!
//! Tokens carry no length of their own; the variable table gives each span,
//! and spans nest, so sorting them by (start, longest first) rebuilds the
//! tree. Token kinds: `BS` u16 name (a block), `VL`/`OP` u16 name, u16 type,
//! value (a variable), `SS` u32 size, body (a serialised object stream).
//! Names and types are 1-based indexes into the save's own name table.
//! All stored offsets are file offsets, so they include the container header.

use super::container::Payload;
use crate::bytes::{u16_le, u32_le, u64_le};

/// Real saves hold 12k-220k spans and 3k-20k names.
const MAX_SPANS: usize = 4_000_000;
const MAX_NAMES: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Block,
    Var,
    Stream,
    Other,
}

#[derive(Debug, Default, Clone)]
pub struct Checks {
    pub footer_ok: bool,
    pub names_terminated: bool,
    pub rb_matches: bool,
    pub spans_in_bounds: bool,
    /// Top-level spans start right after the header and touch end to end.
    pub top_level_tiles: Option<bool>,
}

pub struct Save<'f> {
    pub data: Payload<'f>,
    pub header: [u32; 3],
    names: Vec<String>,
    starts: Vec<u32>,
    ends: Vec<u32>,
    /// Index one past the last descendant of each node.
    sub_end: Vec<u32>,
    pub span_count: usize,
    pub checks: Checks,
}

impl<'f> Save<'f> {
    /// `wanted` limits decoding to the named top-level blocks (a light
    /// read); `None` decodes the whole payload.
    pub fn open(file: &'f [u8], wanted: Option<&[&str]>) -> Option<Self> {
        let mut data = Payload::open(file)?;
        let len = data.len();
        if len < 32 || !data.ensure(0, 16) || !data.ensure(len - 6, len) {
            return None;
        }
        if data.bytes.get(..4)? != b"SAV3" || data.bytes.get(len - 2..)? != b"SE" {
            return None;
        }
        let header = [
            u32_le(&data.bytes, 4)?,
            u32_le(&data.bytes, 8)?,
            u32_le(&data.bytes, 12)?,
        ];
        let vt = data.rel(u32_le(&data.bytes, len - 6)?)?;
        if vt < 10 || vt + 4 > len - 6 || !data.ensure(vt - 10, len) {
            return None;
        }
        let nm = data.rel(u32_le(&data.bytes, vt - 10)?)?;
        let rb = data.rel(u32_le(&data.bytes, vt - 6)?)?;
        let footer_ok = data.bytes.get(vt - 2..vt)? == b"SC" && rb < nm && nm < vt;
        if !footer_ok || !data.ensure(rb, vt) {
            return None;
        }
        let (names, names_terminated) = read_names(&data.bytes, nm, vt)?;
        let top = read_rb(&data.bytes, rb, nm, &data)?;

        if wanted.is_none() && !data.ensure_all() {
            return None;
        }
        // Light reads keep only the spans inside the wanted blocks.
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        if let Some(wanted) = wanted {
            for (index, &(name, start)) in top.iter().enumerate() {
                let end = top.get(index + 1).map_or(nm, |next| next.1);
                let block = lookup(&names, name);
                if wanted.contains(&block) && start < end {
                    data.ensure(start, end);
                    ranges.push((start, end));
                }
            }
        }

        let count = usize::try_from(u32_le(&data.bytes, vt)?).ok()?;
        if count > MAX_SPANS || vt + 4 + count.checked_mul(8)? > len - 6 {
            return None;
        }
        let mut spans: Vec<(u32, u32)> =
            Vec::with_capacity(if wanted.is_some() { 4096 } else { count });
        let mut spans_in_bounds = true;
        for index in 0..count {
            let at = vt + 4 + index * 8;
            let (Some(offset), Some(size)) = (u32_le(&data.bytes, at), u32_le(&data.bytes, at + 4))
            else {
                break;
            };
            let Some(start) = data.rel(offset) else {
                spans_in_bounds = false;
                continue;
            };
            let end = start.saturating_add(usize::try_from(size).unwrap_or(usize::MAX));
            // Raw sub-values inside struct variables can be one byte long.
            if end > len || size == 0 {
                spans_in_bounds = false;
                continue;
            }
            if wanted.is_some() && !ranges.iter().any(|&(a, b)| start >= a && end <= b) {
                continue;
            }
            spans.push((start as u32, end as u32));
        }
        spans.sort_unstable_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));

        let mut sub_end = vec![0u32; spans.len()];
        let mut stack: Vec<usize> = Vec::new();
        for (index, &(start, _)) in spans.iter().enumerate() {
            while let Some(&open) = stack.last() {
                if spans.get(open).is_some_and(|span| start >= span.1) {
                    if let Some(slot) = sub_end.get_mut(open) {
                        *slot = index as u32;
                    }
                    stack.pop();
                } else {
                    break;
                }
            }
            stack.push(index);
        }
        for open in stack {
            if let Some(slot) = sub_end.get_mut(open) {
                *slot = spans.len() as u32;
            }
        }
        let (starts, ends): (Vec<u32>, Vec<u32>) = spans.into_iter().unzip();

        let mut save = Self {
            data,
            header,
            names,
            starts,
            ends,
            sub_end,
            span_count: count,
            checks: Checks {
                footer_ok,
                names_terminated,
                rb_matches: false,
                spans_in_bounds,
                top_level_tiles: None,
            },
        };
        if wanted.is_none() {
            let blocks: Vec<usize> = save
                .children(None)
                .filter(|&k| save.tag(k) == Tag::Block)
                .collect();
            save.checks.rb_matches = blocks.len() == top.len()
                && blocks.iter().zip(&top).all(|(&k, &(name, start))| {
                    save.start(k) == start && save.name(k) == lookup(&save.names, name)
                });
            // Blocks run from the header to the RB table; the name table's
            // own span (from "MANU") runs to the footer.
            let mut at = 16usize;
            let mut tiles = true;
            for k in save.children(None) {
                let start = save.start(k);
                tiles &= start == at || (at == rb && start == nm + 2);
                at = save.end(k);
            }
            save.checks.top_level_tiles = Some(tiles && at == vt - 10);
        } else {
            save.checks.rb_matches = true;
        }
        Some(save)
    }

    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn name_count(&self) -> usize {
        self.names.len()
    }

    pub fn start(&self, k: usize) -> usize {
        self.starts.get(k).map_or(0, |&v| v as usize)
    }

    pub fn end(&self, k: usize) -> usize {
        self.ends.get(k).map_or(0, |&v| v as usize)
    }

    /// Children of `k`, or the top-level nodes for `None`.
    pub fn children(&self, k: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        let (mut next, end) = match k {
            Some(k) => (k + 1, self.sub_end.get(k).map_or(0, |&v| v as usize)),
            None => (0, self.starts.len()),
        };
        std::iter::from_fn(move || {
            if next >= end {
                return None;
            }
            let current = next;
            next = self
                .sub_end
                .get(current)
                .map_or(end, |&v| (v as usize).max(current + 1));
            Some(current)
        })
    }

    /// Every node under `k` in file order (depth first).
    pub fn descendants(&self, k: usize) -> std::ops::Range<usize> {
        let end = self.sub_end.get(k).map_or(k + 1, |&v| v as usize);
        (k + 1)..end.max(k + 1)
    }

    pub fn tag(&self, k: usize) -> Tag {
        let at = self.start(k);
        match self.data.bytes.get(at..at + 2) {
            Some(b"BS") => Tag::Block,
            Some(b"VL") | Some(b"OP") => Tag::Var,
            Some(b"SS") => Tag::Stream,
            _ => Tag::Other,
        }
    }

    pub fn name_at(&self, index: u16) -> &str {
        lookup(&self.names, index)
    }

    /// Block or variable name.
    pub fn name(&self, k: usize) -> &str {
        match self.tag(k) {
            Tag::Block | Tag::Var => u16_le(&self.data.bytes, self.start(k) + 2)
                .map_or("", |index| lookup(&self.names, index)),
            _ => "",
        }
    }

    /// Variable type name.
    pub fn ty(&self, k: usize) -> &str {
        match self.tag(k) {
            Tag::Var => u16_le(&self.data.bytes, self.start(k) + 4)
                .map_or("", |index| lookup(&self.names, index)),
            _ => "",
        }
    }

    /// Variable value, or a stream body after its u32 size.
    pub fn value(&self, k: usize) -> &[u8] {
        let (start, end) = (self.start(k), self.end(k));
        let from = match self.tag(k) {
            Tag::Var => start + 6,
            Tag::Stream => start + 6,
            _ => return &[],
        };
        if !self.data.has(start, end) {
            return &[];
        }
        self.data.bytes.get(from..end).unwrap_or(&[])
    }

    pub fn top(&self, name: &str) -> Option<usize> {
        self.children(None)
            .find(|&k| self.tag(k) == Tag::Block && self.name(k) == name)
    }

    pub fn child(&self, k: usize, name: &str) -> Option<usize> {
        self.children(Some(k)).find(|&c| self.name(c) == name)
    }

    pub fn child_stream(&self, k: usize) -> Option<usize> {
        self.children(Some(k)).find(|&c| self.tag(c) == Tag::Stream)
    }

    /// First variable called `name` among the children of `k`.
    pub fn var(&self, k: usize, name: &str) -> Option<usize> {
        self.children(Some(k))
            .find(|&c| self.tag(c) == Tag::Var && self.name(c) == name)
    }

    pub fn u32_of(&self, k: usize) -> Option<u32> {
        let value = self.value(k);
        match value.len() {
            4 => u32_le(value, 0),
            2 => u16_le(value, 0).map(u32::from),
            1 => value.first().map(|&b| u32::from(b)),
            _ => None,
        }
    }

    pub fn i32_of(&self, k: usize) -> Option<i32> {
        let value = self.value(k);
        (value.len() == 4).then(|| u32_le(value, 0).map(|v| v as i32))?
    }

    pub fn u64_of(&self, k: usize) -> Option<u64> {
        let value = self.value(k);
        (value.len() == 8).then(|| u64_le(value, 0))?
    }

    pub fn f64_of(&self, k: usize) -> Option<f64> {
        let value = self.value(k);
        match (self.ty(k), value.len()) {
            ("Double", 8) => u64_le(value, 0).map(f64::from_bits),
            ("Float", 4) => u32_le(value, 0).map(|bits| f64::from(f32::from_bits(bits))),
            _ => None,
        }
    }

    pub fn bool_of(&self, k: usize) -> Option<bool> {
        match self.value(k) {
            [b] => Some(*b != 0),
            _ => None,
        }
    }

    /// CName or enum value: a name index.
    pub fn cname_of(&self, k: usize) -> Option<&str> {
        let value = self.value(k);
        if value.len() != 2 {
            return None;
        }
        u16_le(value, 0).map(|index| lookup(&self.names, index))
    }

    pub fn string_of(&self, k: usize) -> Option<String> {
        let value = self.value(k);
        match self.ty(k) {
            "String" => {
                let mut at = 0;
                let text = packed_string(value, &mut at)?;
                (at == value.len()).then_some(text)
            }
            // A u8 length that counts the trailing NUL, then the bytes.
            "StringAnsi" => {
                let (&count, rest) = value.split_first()?;
                let body = rest.get(..usize::from(count))?;
                Some(latin1(body).trim_end_matches('\0').to_owned())
            }
            _ => None,
        }
    }

    /// `GameTime` variables: `00`, u16 name, u16 type, i32 seconds, `00 00`.
    pub fn game_time_of(&self, k: usize) -> Option<i64> {
        let value = self.value(k);
        if value.len() != 11 {
            return None;
        }
        u32_le(value, 5).map(|v| i64::from(v as i32))
    }

    /// `Vector` variables: four (u16 name, u16 type, f32) fields in a struct.
    pub fn vector_of(&self, k: usize) -> Option<[f32; 3]> {
        let value = self.value(k);
        if value.len() != 35 {
            return None;
        }
        Some([
            f32::from_bits(u32_le(value, 5)?),
            f32::from_bits(u32_le(value, 13)?),
            f32::from_bits(u32_le(value, 21)?),
        ])
    }
}

fn lookup(names: &[String], index: u16) -> &str {
    usize::from(index)
        .checked_sub(1)
        .and_then(|i| names.get(i))
        .map_or("", String::as_str)
}

fn read_names(bytes: &[u8], nm: usize, limit: usize) -> Option<(Vec<String>, bool)> {
    if bytes.get(nm..nm + 6)? != b"NMMANU" {
        return None;
    }
    let count = usize::try_from(u32_le(bytes, nm + 6)?).ok()?;
    if count > MAX_NAMES || count > limit.saturating_sub(nm) {
        return None;
    }
    let mut names = Vec::with_capacity(count);
    let mut at = nm + 14;
    for _ in 0..count {
        let len = usize::from(*bytes.get(at)?);
        let text = bytes.get(at + 1..at + 1 + len)?;
        names.push(latin1(text));
        at += 1 + len;
    }
    let terminated = bytes.get(at..at + 8) == Some(&[0, 0, 0, 0, b'E', b'N', b'O', b'D'][..]);
    Some((names, terminated))
}

/// The `RB` table: (name, payload offset) of each top-level block.
fn read_rb(bytes: &[u8], rb: usize, nm: usize, data: &Payload) -> Option<Vec<(u16, usize)>> {
    if bytes.get(rb..rb + 2)? != b"RB" {
        return None;
    }
    let count = usize::try_from(u32_le(bytes, rb + 2)?).ok()?;
    if rb + 6 + count.checked_mul(6)? > nm {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let at = rb + 6 + index * 6;
        let name = u16_le(bytes, at)?;
        let offset = data.rel(u32_le(bytes, at + 2)?)?;
        out.push((name, offset));
    }
    out.sort_by_key(|&(_, offset)| offset);
    Some(out)
}

pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// The engine's packed string: byte 0 bit 7 = one byte per char (else
/// UTF-16LE), bit 6 = more length bytes follow (7 bits each), bits 0-5 =
/// the low length bits.
pub fn packed_string(bytes: &[u8], at: &mut usize) -> Option<String> {
    let first = *bytes.get(*at)?;
    *at += 1;
    let ansi = first & 0x80 != 0;
    let mut len = usize::from(first & 0x3f);
    if first & 0x40 != 0 {
        let mut shift = 6;
        loop {
            let next = *bytes.get(*at)?;
            *at += 1;
            len |= usize::from(next & 0x7f) << shift;
            shift += 7;
            if next & 0x80 == 0 {
                break;
            }
            if shift > 27 {
                return None;
            }
        }
    }
    if ansi {
        let body = bytes.get(*at..at.checked_add(len)?)?;
        *at += len;
        Some(latin1(body))
    } else {
        let body = bytes.get(*at..at.checked_add(len.checked_mul(2)?)?)?;
        *at += len * 2;
        let units: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }
}
