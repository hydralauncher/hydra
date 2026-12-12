//! REDengine 4 "package" buffers: the RTTI-serialized objects inside the
//! `ScriptableSystemsContainer` and `StatsSystem` nodes.
//!
//! Header: version `u8` (2..=4), unknown `u8`, section count `u16` (6 or 7),
//! component count `u32`, two import pool offsets when there are 7 sections,
//! then name pool (desc, data) and chunk pool (desc, data) offsets as `u32`.
//! Scriptable-system packages follow with a `u32` count of `u64` CRUIDs. All
//! later offsets are relative to the end of that header.
//!
//! Names: one `u32` per name (24-bit offset, 8-bit length) pointing at a
//! NUL-terminated string. Chunks: `(type name index u32, offset u32)` per
//! object. An object is a `u16` field count, `(name index u16, type name index
//! u16, offset u32)` per field (offsets from the object start), then the field
//! values. Fields left at their default are not written at all.
//!
//! Values are self-describing enough to skip without the game's type
//! database, with one gap: an enum (a `u16` name index) and an inline struct
//! (a field table) share a type-name syntax. `looks_like_object` tells them
//! apart by checking that the field table is well formed, which random enum
//! indices never are in practice.
//!
//! Sources (facts only): WolvenKit `RedPackageReader` and `Red4Reader`
//! (GPL-3.0, read for the layout, no code copied), CyberCAT (MIT).

use crate::bytes::{u16_le, u32_le};

const MAX_DEPTH: u32 = 24;

pub struct Package<'a> {
    body: &'a [u8],
    names: Vec<&'a str>,
    chunks: Vec<(u32, usize)>,
    /// Handles are `i16` in version 2 packages and `i32` later.
    handle_len: usize,
}

impl<'a> Package<'a> {
    pub fn parse(bytes: &'a [u8], with_cruids: bool) -> Option<Self> {
        let version = *bytes.first()?;
        if !(2..=4).contains(&version) {
            return None;
        }
        let sections = u16_le(bytes, 2)?;
        let mut cursor = 8;
        match sections {
            6 => {}
            7 => cursor += 8,
            _ => return None,
        }
        let name_desc = usize::try_from(u32_le(bytes, cursor)?).ok()?;
        let name_data = usize::try_from(u32_le(bytes, cursor + 4)?).ok()?;
        let chunk_desc = usize::try_from(u32_le(bytes, cursor + 8)?).ok()?;
        let chunk_data = usize::try_from(u32_le(bytes, cursor + 12)?).ok()?;
        cursor += 16;
        if with_cruids {
            let count = usize::try_from(u32_le(bytes, cursor)?).ok()?;
            cursor = cursor.checked_add(4)?.checked_add(count.checked_mul(8)?)?;
        }
        let body = bytes.get(cursor..)?;
        if name_data < name_desc || chunk_data < chunk_desc || chunk_data > body.len() {
            return None;
        }

        let name_count = (name_data - name_desc) / 4;
        let mut names = Vec::with_capacity(name_count.min(body.len() / 4));
        for index in 0..name_count {
            let entry = u32_le(body, name_desc + index * 4)?;
            let offset = usize::try_from(entry & 0x00ff_ffff).ok()?;
            let tail = body.get(offset..)?;
            let end = tail.iter().take(256).position(|&byte| byte == 0)?;
            names.push(std::str::from_utf8(tail.get(..end)?).unwrap_or(""));
        }

        let chunk_count = (chunk_data - chunk_desc) / 8;
        let mut chunks = Vec::with_capacity(chunk_count.min(body.len() / 8));
        for index in 0..chunk_count {
            let at = chunk_desc + index * 8;
            let type_name = u32_le(body, at)?;
            let offset = usize::try_from(u32_le(body, at + 4)?).ok()?;
            if offset >= body.len() {
                return None;
            }
            chunks.push((type_name, offset));
        }

        Some(Self {
            body,
            names,
            chunks,
            handle_len: if version == 2 { 2 } else { 4 },
        })
    }

    fn name(&self, index: usize) -> Option<&'a str> {
        self.names.get(index).copied()
    }

    pub fn chunk_type(&self, index: usize) -> Option<&'a str> {
        let (type_name, _) = self.chunks.get(index)?;
        self.name(usize::try_from(*type_name).ok()?)
    }

    pub fn chunk(&self, index: usize) -> Option<Obj<'_, 'a>> {
        let (_, offset) = self.chunks.get(index)?;
        Some(Obj {
            package: self,
            base: *offset,
        })
    }

    /// Every object of one class.
    pub fn objects_of<'p>(&'p self, class: &'p str) -> impl Iterator<Item = Obj<'p, 'a>> + 'p {
        (0..self.chunks.len())
            .filter(move |&index| self.chunk_type(index) == Some(class))
            .filter_map(move |index| self.chunk(index))
    }

    pub fn first_of(&self, class: &str) -> Option<Obj<'_, 'a>> {
        let index = (0..self.chunks.len()).find(|&index| self.chunk_type(index) == Some(class))?;
        self.chunk(index)
    }

    /// Whether `pos` starts a well-formed field table.
    fn looks_like_object(&self, pos: usize) -> bool {
        let Some(count) = u16_le(self.body, pos).map(usize::from) else {
            return false;
        };
        if count == 0 {
            return true;
        }
        let table_end = 2 + count * 8;
        if pos + table_end > self.body.len() {
            return false;
        }
        let mut previous = 0;
        for index in 0..count {
            let at = pos + 2 + index * 8;
            let (Some(name), Some(kind), Some(offset)) = (
                u16_le(self.body, at),
                u16_le(self.body, at + 2),
                u32_le(self.body, at + 4).and_then(|offset| usize::try_from(offset).ok()),
            ) else {
                return false;
            };
            if usize::from(name) >= self.names.len()
                || usize::from(kind) >= self.names.len()
                || (index == 0 && offset != table_end)
                || offset < previous
                || pos + offset > self.body.len()
            {
                return false;
            }
            previous = offset;
        }
        true
    }

    /// Where the value of type `ty` that starts at `pos` ends.
    fn skip(&self, ty: &str, pos: usize, depth: u32) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        if let Some(len) = fixed_len(ty) {
            return pos.checked_add(len).filter(|&end| end <= self.body.len());
        }
        let end = match ty {
            "String" => pos + 2 + usize::from(u16_le(self.body, pos)?),
            "LocalizationString" => pos + 10 + usize::from(u16_le(self.body, pos + 8)?),
            "NodeRef" => {
                let len = i16::from_le_bytes(u16_le(self.body, pos)?.to_le_bytes());
                pos + 2 + usize::try_from(len).ok()?
            }
            "DataBuffer" | "SharedDataBuffer" => {
                let len = u32_le(self.body, pos)?;
                // The high bit marks a pointer to a buffer stored elsewhere.
                if len >= 0x8000_0000 {
                    pos + 4
                } else {
                    pos + 4 + usize::try_from(len).ok()?
                }
            }
            "serializationDeferredDataBuffer" => pos + 2,
            "Variant" => {
                let len = usize::try_from(u32_le(self.body, pos + 2)?).ok()?;
                pos + 2 + len.max(4)
            }
            _ => {
                if let Some(inner) = ty.strip_prefix("array:") {
                    return self.skip_elements(inner, pos, depth);
                }
                if let Some(rest) = ty.strip_prefix("static:") {
                    let (_, inner) = rest.split_once(',')?;
                    return self.skip_elements(inner, pos, depth);
                }
                if let Some(rest) = ty.strip_prefix('[') {
                    let (_, inner) = rest.split_once(']')?;
                    return self.skip_elements(inner, pos, depth);
                }
                if ty.starts_with("handle:") || ty.starts_with("whandle:") {
                    pos + self.handle_len
                } else if ty.starts_with("rRef:") || ty.starts_with("raRef:") {
                    pos + 2
                } else if ty.contains(':') {
                    // Curves and other compound types this reader does not know.
                    return None;
                } else if self.looks_like_object(pos) {
                    return Obj {
                        package: self,
                        base: pos,
                    }
                    .end_at(depth + 1);
                } else {
                    // An enum value: one name index.
                    pos + 2
                }
            }
        };
        (end <= self.body.len()).then_some(end)
    }

    fn skip_elements(&self, inner: &str, pos: usize, depth: u32) -> Option<usize> {
        let count = usize::try_from(u32_le(self.body, pos)?).ok()?;
        if count > self.body.len() {
            return None;
        }
        let mut cursor = pos + 4;
        for _ in 0..count {
            cursor = self.skip(inner, cursor, depth + 1)?;
        }
        Some(cursor)
    }
}

/// Byte length of fixed-size primitive types.
fn fixed_len(ty: &str) -> Option<usize> {
    Some(match ty {
        "Bool" | "Int8" | "Uint8" => 1,
        "Int16" | "Uint16" | "CName" => 2,
        "Int32" | "Uint32" | "Float" => 4,
        "Int64"
        | "Uint64"
        | "Double"
        | "TweakDBID"
        | "CRUID"
        | "CDateTime"
        | "gamedataLocKeyWrapper" => 8,
        "CGUID" => 16,
        _ => return None,
    })
}

/// One object (a chunk or an inline struct) inside a package.
#[derive(Clone, Copy)]
pub struct Obj<'p, 'a> {
    package: &'p Package<'a>,
    base: usize,
}

impl<'p, 'a> Obj<'p, 'a> {
    fn field_count(&self) -> usize {
        u16_le(self.package.body, self.base).map_or(0, usize::from)
    }

    fn field_at(&self, index: usize) -> Option<(&'a str, &'a str, usize)> {
        let at = self.base + 2 + index * 8;
        let body = self.package.body;
        let name = self.package.name(usize::from(u16_le(body, at)?))?;
        let ty = self.package.name(usize::from(u16_le(body, at + 2)?))?;
        let offset = usize::try_from(u32_le(body, at + 4)?).ok()?;
        Some((name, ty, self.base.checked_add(offset)?))
    }

    pub fn get(&self, name: &str) -> Option<Value<'p, 'a>> {
        (0..self.field_count())
            .filter_map(|index| self.field_at(index))
            .find(|(field, _, _)| *field == name)
            .map(|(_, ty, pos)| Value {
                package: self.package,
                ty,
                pos,
            })
    }

    pub fn i64(&self, name: &str) -> Option<i64> {
        self.get(name)?.int()
    }

    pub fn name_of(&self, field: &str) -> Option<&'a str> {
        self.get(field)?.name()
    }

    pub fn tweak(&self, name: &str) -> Option<u64> {
        self.get(name)?.tweak()
    }

    pub fn obj(&self, name: &str) -> Option<Obj<'p, 'a>> {
        self.get(name)?.obj()
    }

    pub fn array(&self, name: &str) -> Option<Array<'p, 'a>> {
        self.get(name)?.array()
    }

    pub fn bytes(&self, name: &str) -> Option<&'a [u8]> {
        self.get(name)?.bytes()
    }

    /// End of the object: the end of the field stored last.
    fn end_at(&self, depth: u32) -> Option<usize> {
        let count = self.field_count();
        let mut end = self.base + 2 + count * 8;
        if count > 0 {
            let (_, ty, pos) = self.field_at(count - 1)?;
            end = end.max(self.package.skip(ty, pos, depth)?);
        }
        Some(end)
    }
}

#[derive(Clone, Copy)]
pub struct Value<'p, 'a> {
    package: &'p Package<'a>,
    ty: &'a str,
    pos: usize,
}

impl<'p, 'a> Value<'p, 'a> {
    pub fn int(&self) -> Option<i64> {
        let body = self.package.body;
        let at = self.pos;
        let bytes = |len: usize| body.get(at..at.checked_add(len)?);
        Some(match self.ty {
            "Bool" | "Uint8" => i64::from(*bytes(1)?.first()?),
            "Int8" => i64::from(i8::from_le_bytes(bytes(1)?.try_into().ok()?)),
            "Int16" => i64::from(i16::from_le_bytes(bytes(2)?.try_into().ok()?)),
            "Uint16" => i64::from(u16::from_le_bytes(bytes(2)?.try_into().ok()?)),
            "Int32" => i64::from(i32::from_le_bytes(bytes(4)?.try_into().ok()?)),
            "Uint32" => i64::from(u32::from_le_bytes(bytes(4)?.try_into().ok()?)),
            "Int64" => i64::from_le_bytes(bytes(8)?.try_into().ok()?),
            _ => return None,
        })
    }

    pub fn bool(&self) -> Option<bool> {
        (self.ty == "Bool").then(|| self.int().map(|value| value != 0))?
    }

    pub fn u64(&self) -> Option<u64> {
        match self.ty {
            "Uint64" | "TweakDBID" | "CRUID" | "Int64" => Some(u64::from_le_bytes(
                self.package
                    .body
                    .get(self.pos..self.pos + 8)?
                    .try_into()
                    .ok()?,
            )),
            _ => None,
        }
    }

    pub fn tweak(&self) -> Option<u64> {
        (self.ty == "TweakDBID").then(|| self.u64())?
    }

    /// The bytes of a `DataBuffer` stored inline.
    pub fn bytes(&self) -> Option<&'a [u8]> {
        if self.ty != "DataBuffer" {
            return None;
        }
        let len = u32_le(self.package.body, self.pos)?;
        if len >= 0x8000_0000 {
            return None;
        }
        let start = self.pos + 4;
        self.package
            .body
            .get(start..start.checked_add(usize::try_from(len).ok()?)?)
    }

    /// The text of a `CName` or of an enum value.
    pub fn name(&self) -> Option<&'a str> {
        if fixed_len(self.ty).is_some_and(|_| self.ty != "CName") || self.ty.contains(':') {
            return None;
        }
        let index = usize::from(u16_le(self.package.body, self.pos)?);
        self.package.name(index)
    }

    pub fn obj(&self) -> Option<Obj<'p, 'a>> {
        if self.ty.starts_with("handle:") || self.ty.starts_with("whandle:") {
            let raw = if self.package.handle_len == 2 {
                i64::from(i16::from_le_bytes(
                    u16_le(self.package.body, self.pos)?.to_le_bytes(),
                ))
            } else {
                i64::from(i32::from_le_bytes(
                    u32_le(self.package.body, self.pos)?.to_le_bytes(),
                ))
            };
            return self.package.chunk(usize::try_from(raw).ok()?);
        }
        if fixed_len(self.ty).is_some() || self.ty.contains(':') {
            return None;
        }
        self.package.looks_like_object(self.pos).then_some(Obj {
            package: self.package,
            base: self.pos,
        })
    }

    pub fn array(&self) -> Option<Array<'p, 'a>> {
        let inner = match self.ty.strip_prefix("array:") {
            Some(inner) => inner,
            None => self.ty.strip_prefix("static:")?.split_once(',')?.1,
        };
        let count = usize::try_from(u32_le(self.package.body, self.pos)?).ok()?;
        if count > self.package.body.len() {
            return None;
        }
        Some(Array {
            package: self.package,
            element: inner,
            count,
            first: self.pos + 4,
        })
    }
}

#[derive(Clone, Copy)]
pub struct Array<'p, 'a> {
    package: &'p Package<'a>,
    element: &'a str,
    count: usize,
    first: usize,
}

impl<'p, 'a> Array<'p, 'a> {
    pub fn len(self) -> usize {
        self.count
    }

    /// The elements in order; stops early if one cannot be skipped.
    pub fn iter(self) -> impl Iterator<Item = Value<'p, 'a>> + 'p {
        let package = self.package;
        let element = self.element;
        let mut pos = Some(self.first);
        (0..self.count).map_while(move |_| {
            let at = pos?;
            pos = package.skip(element, at, 0);
            Some(Value {
                package,
                ty: element,
                pos: at,
            })
        })
    }

    pub fn objects(self) -> impl Iterator<Item = Obj<'p, 'a>> + 'p {
        self.iter().filter_map(|value| value.obj())
    }
}
