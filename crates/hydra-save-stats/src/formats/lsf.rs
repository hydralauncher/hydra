//! Larian LSF ("LSOF") binary resources: a tree of named nodes carrying typed
//! attributes, used for every structured file in Baldur's Gate 3 and
//! Divinity: Original Sin 2 saves and game data.
//!
//! Layout from LSLib (github.com/Norbyte/lslib, MIT):
//! `LSLib/LS/Resources/LSF/LSFCommon.cs`, `LSFReader.cs`, `NodeAttribute.cs`
//! and `BinUtils.cs`. After the magic, version and engine version come the
//! section sizes, then the strings (a hash table of names), nodes, attributes
//! and values sections, each optionally compressed with the package codecs.
//! Versions 6 and later add a keys section after the values.

use crate::bytes::{i32_le, u16_le, u32_le, u64_le};
use crate::formats::lspk;

const MAGIC: &[u8; 4] = b"LSOF";
/// No section of a real save comes close; anything larger is not one.
const MAX_SECTION: usize = 256 * 1024 * 1024;

pub mod types {
    pub const BYTE: u8 = 1;
    pub const SHORT: u8 = 2;
    pub const USHORT: u8 = 3;
    pub const INT: u8 = 4;
    pub const UINT: u8 = 5;
    pub const FLOAT: u8 = 6;
    pub const DOUBLE: u8 = 7;
    pub const IVEC2: u8 = 8;
    pub const IVEC4: u8 = 10;
    pub const VEC2: u8 = 11;
    pub const VEC4: u8 = 13;
    pub const BOOL: u8 = 19;
    pub const STRING: u8 = 20;
    pub const PATH: u8 = 21;
    pub const FIXED_STRING: u8 = 22;
    pub const LS_STRING: u8 = 23;
    pub const ULONGLONG: u8 = 24;
    pub const SCRATCH_BUFFER: u8 = 25;
    pub const LONG: u8 = 26;
    pub const INT8: u8 = 27;
    pub const TRANSLATED_STRING: u8 = 28;
    pub const WSTRING: u8 = 29;
    pub const LSW_STRING: u8 = 30;
    pub const UUID: u8 = 31;
    pub const INT64: u8 = 32;
    pub const TRANSLATED_FS_STRING: u8 = 33;
}

#[derive(Debug, Clone)]
pub struct Resource {
    pub version: u32,
    /// Packed engine version (major, minor, revision, build).
    pub engine_version: u64,
    names: Vec<String>,
    /// Start of each hash chain in `names`.
    chains: Vec<usize>,
    nodes: Vec<Node>,
    attrs: Vec<Attr>,
    /// Length of each node's attribute chain, checked once: an attribute
    /// belongs to one node, so a chain stops at a link another chain (or
    /// itself) already used.
    chain_len: Vec<usize>,
    first_child: Vec<i32>,
    next_sibling: Vec<i32>,
    values: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    name: u32,
    parent: i32,
    first_attr: i32,
}

#[derive(Debug, Clone, Copy)]
struct Attr {
    name: u32,
    type_id: u8,
    len: u32,
    offset: u32,
    next: i32,
}

/// One attribute value. Strings borrow the resource's value buffer.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Int(i64),
    UInt(u64),
    Float(f64),
    Bool(bool),
    Str(&'a str),
    Uuid([u8; 16]),
    Bytes(&'a [u8]),
    Floats(Vec<f32>),
    Ints(Vec<i32>),
    /// A localisation handle and its version.
    Translated(&'a str, u16),
    Other(u8),
}

impl<'a> Value<'a> {
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Int(value) => Some(value),
            Value::UInt(value) => i64::try_from(value).ok(),
            Value::Bool(value) => Some(i64::from(value)),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            Value::Int(value) => u64::try_from(value).ok(),
            Value::UInt(value) => Some(value),
            Value::Bool(value) => Some(u64::from(value)),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Float(value) => Some(value),
            Value::Int(value) => Some(value as f64),
            Value::UInt(value) => Some(value as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(value) => Some(value),
            Value::Int(value) => Some(value != 0),
            Value::UInt(value) => Some(value != 0),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&'a str> {
        match *self {
            Value::Str(text) => Some(text),
            Value::Translated(handle, _) => Some(handle),
            _ => None,
        }
    }

    /// UUIDs as text, whether stored as a UUID or as a string.
    pub fn as_uuid_string(&self) -> Option<String> {
        match self {
            Value::Uuid(bytes) => Some(uuid_string(bytes)),
            Value::Str(text) => Some((*text).to_owned()),
            _ => None,
        }
    }
}

/// Larian's UUID text form: the first three groups little-endian, then the
/// last eight bytes as four little-endian 16-bit words (LSLib "bswap_guids").
pub fn uuid_string(bytes: &[u8; 16]) -> String {
    let a = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let b = u16::from_le_bytes([bytes[4], bytes[5]]);
    let c = u16::from_le_bytes([bytes[6], bytes[7]]);
    let tail = [
        bytes[9], bytes[8], bytes[11], bytes[10], bytes[13], bytes[12], bytes[15], bytes[14],
    ];
    let mut text = format!("{a:08x}-{b:04x}-{c:04x}-{:02x}{:02x}-", tail[0], tail[1]);
    for byte in &tail[2..] {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

pub fn parse(bytes: &[u8]) -> Option<Resource> {
    if bytes.get(..4)? != MAGIC {
        return None;
    }
    let version = u32_le(bytes, 4)?;
    if !(1..=7).contains(&version) {
        return None;
    }
    // Version 5 widened the engine version to 64 bits.
    let (engine_version, mut at) = if version >= 5 {
        (u64_le(bytes, 8)?, 16)
    } else {
        (u64::from(u32_le(bytes, 8)?), 12)
    };
    let mut field = || {
        let value = u32_le(bytes, at);
        at += 4;
        value.and_then(|value| usize::try_from(value).ok())
    };
    let (strings, nodes, attrs, values);
    if version >= 6 {
        strings = (field()?, field()?);
        // The keys section comes last and is not needed here.
        let _keys = (field()?, field()?);
        nodes = (field()?, field()?);
        attrs = (field()?, field()?);
        values = (field()?, field()?);
    } else {
        strings = (field()?, field()?);
        nodes = (field()?, field()?);
        attrs = (field()?, field()?);
        values = (field()?, field()?);
    }
    let flags = *bytes.get(at)?;
    let metadata_format = u32_le(bytes, at + 4)?;
    let mut cursor = at + 8;
    let method = flags & 0x0f;
    let mut section = |(size, on_disk): (usize, usize), framed: bool| -> Option<Vec<u8>> {
        if size > MAX_SECTION {
            return None;
        }
        if size == 0 && on_disk == 0 {
            return Some(Vec::new());
        }
        let stored = if on_disk == 0 || method == 0 {
            size
        } else {
            on_disk
        };
        let raw = bytes.get(cursor..cursor.checked_add(stored)?)?;
        cursor += stored;
        if on_disk == 0 || method == 0 {
            return Some(raw.to_vec());
        }
        lspk::decompress(method, raw, size, framed && version >= 2)
    };
    let strings = section(strings, false)?;
    let node_bytes = section(nodes, true)?;
    let attr_bytes = section(attrs, true)?;
    let values = section(values, true)?;
    let long_layout = version >= 3 && metadata_format == 1;

    let (names, chains) = read_names(&strings)?;
    let mut nodes = Vec::new();
    if long_layout {
        for raw in node_bytes.as_chunks::<16>().0 {
            nodes.push(Node {
                name: u32_le(raw, 0)?,
                parent: i32_le(raw, 4)?,
                first_attr: i32_le(raw, 12)?,
            });
        }
    } else {
        for raw in node_bytes.as_chunks::<12>().0 {
            nodes.push(Node {
                name: u32_le(raw, 0)?,
                first_attr: i32_le(raw, 4)?,
                parent: i32_le(raw, 8)?,
            });
        }
    }
    let mut attrs = Vec::new();
    if long_layout {
        for raw in attr_bytes.as_chunks::<16>().0 {
            let type_and_len = u32_le(raw, 4)?;
            attrs.push(Attr {
                name: u32_le(raw, 0)?,
                type_id: (type_and_len & 0x3f) as u8,
                len: type_and_len >> 6,
                next: i32_le(raw, 8)?,
                offset: u32_le(raw, 12)?,
            });
        }
    } else {
        // V2 attributes name their node and pack values back to back; an
        // attribute's successor is the next one naming the same node.
        let mut offset: u32 = 0;
        let mut last_for_node = std::collections::HashMap::new();
        for raw in attr_bytes.as_chunks::<12>().0 {
            let type_and_len = u32_le(raw, 4)?;
            let len = type_and_len >> 6;
            let index = attrs.len();
            if let Some(previous) = last_for_node.insert(i32_le(raw, 8)?, index) {
                let previous: &mut Attr = attrs.get_mut(previous)?;
                previous.next = i32::try_from(index).ok()?;
            }
            attrs.push(Attr {
                name: u32_le(raw, 0)?,
                type_id: (type_and_len & 0x3f) as u8,
                len,
                offset,
                next: -1,
            });
            offset = offset.checked_add(len)?;
        }
    }

    let mut claimed = vec![false; attrs.len()];
    let mut chain_len = Vec::with_capacity(nodes.len());
    for node in &nodes {
        let mut len = 0;
        let mut index = node.first_attr;
        while let Ok(current) = usize::try_from(index) {
            let (Some(seen), Some(attr)) = (claimed.get_mut(current), attrs.get(current)) else {
                break;
            };
            if *seen {
                break;
            }
            *seen = true;
            len += 1;
            index = attr.next;
        }
        chain_len.push(len);
    }

    let mut first_child = vec![-1i32; nodes.len()];
    let mut next_sibling = vec![-1i32; nodes.len()];
    let mut last_child = vec![-1i32; nodes.len()];
    for (index, node) in nodes.iter().enumerate() {
        if node.parent < 0 {
            continue;
        }
        let parent = usize::try_from(node.parent).ok()?;
        // A node always follows its parent in the table.
        if parent >= index {
            return None;
        }
        let index_i32 = i32::try_from(index).ok()?;
        let last = last_child.get_mut(parent)?;
        match usize::try_from(*last) {
            Ok(previous) => *next_sibling.get_mut(previous)? = index_i32,
            Err(_) => *first_child.get_mut(parent)? = index_i32,
        }
        *last = index_i32;
    }

    Some(Resource {
        version,
        engine_version,
        names,
        chains,
        nodes,
        attrs,
        chain_len,
        first_child,
        next_sibling,
        values,
    })
}

fn read_names(bytes: &[u8]) -> Option<(Vec<String>, Vec<usize>)> {
    let chain_count = usize::try_from(u32_le(bytes, 0)?).ok()?;
    if chain_count > bytes.len() {
        return None;
    }
    let mut at = 4;
    let mut names = Vec::new();
    let mut chains = Vec::with_capacity(chain_count);
    for _ in 0..chain_count {
        chains.push(names.len());
        let count = u16_le(bytes, at)?;
        at += 2;
        for _ in 0..count {
            let len = usize::from(u16_le(bytes, at)?);
            at += 2;
            let text = bytes.get(at..at + len)?;
            at += len;
            names.push(String::from_utf8_lossy(text).into_owned());
        }
    }
    chains.push(names.len());
    Some((names, chains))
}

/// A node reference; cheap to copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeId(pub usize);

impl Resource {
    fn name(&self, handle: u32) -> &str {
        let chain = (handle >> 16) as usize;
        let offset = (handle & 0xffff) as usize;
        match (self.chains.get(chain), self.chains.get(chain + 1)) {
            (Some(&start), Some(&end)) if start + offset < end => &self.names[start + offset],
            _ => "",
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn node_name(&self, node: NodeId) -> &str {
        self.nodes
            .get(node.0)
            .map_or("", |entry| self.name(entry.name))
    }

    /// Root nodes ("regions").
    pub fn regions(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.parent < 0)
            .map(|(index, _)| NodeId(index))
    }

    pub fn region(&self, name: &str) -> Option<NodeId> {
        self.regions().find(|&node| self.node_name(node) == name)
    }

    pub fn children(&self, node: NodeId) -> Children<'_> {
        Children {
            resource: self,
            next: self.first_child.get(node.0).copied().unwrap_or(-1),
        }
    }

    pub fn child(&self, node: NodeId, name: &str) -> Option<NodeId> {
        self.children(node)
            .find(|&child| self.node_name(child) == name)
    }

    /// Children named `name`.
    pub fn children_named<'s>(
        &'s self,
        node: NodeId,
        name: &'s str,
    ) -> impl Iterator<Item = NodeId> + 's {
        self.children(node)
            .filter(move |&child| self.node_name(child) == name)
    }

    /// Follows a path of child names from `node`, taking the first match each step.
    pub fn path(&self, node: NodeId, path: &[&str]) -> Option<NodeId> {
        path.iter()
            .try_fold(node, |current, name| self.child(current, name))
    }

    /// Every node below `node` (not `node` itself) named `name`, depth first.
    pub fn descendants_named(&self, node: NodeId, name: &str) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut stack: Vec<NodeId> = self.children(node).collect();
        stack.reverse();
        while let Some(current) = stack.pop() {
            if self.node_name(current) == name {
                found.push(current);
            }
            let mut kids: Vec<NodeId> = self.children(current).collect();
            kids.reverse();
            stack.extend(kids);
        }
        found
    }

    /// `(name, value)` for every attribute of `node`, in stored order.
    pub fn attributes(&self, node: NodeId) -> Vec<(&str, Value<'_>)> {
        let mut out = Vec::new();
        let mut index = self.nodes.get(node.0).map_or(-1, |entry| entry.first_attr);
        let mut budget = self.chain_len.get(node.0).copied().unwrap_or(0);
        while let Ok(current) = usize::try_from(index) {
            let Some(attr) = self.attrs.get(current) else {
                break;
            };
            if budget == 0 {
                break;
            }
            budget -= 1;
            out.push((self.name(attr.name), self.value(attr)));
            index = attr.next;
        }
        out
    }

    pub fn attr(&self, node: NodeId, name: &str) -> Option<Value<'_>> {
        let mut index = self.nodes.get(node.0)?.first_attr;
        let mut budget = self.chain_len.get(node.0).copied().unwrap_or(0);
        while let Ok(current) = usize::try_from(index) {
            let attr = self.attrs.get(current)?;
            if budget == 0 {
                return None;
            }
            budget -= 1;
            if self.name(attr.name) == name {
                return Some(self.value(attr));
            }
            index = attr.next;
        }
        None
    }

    fn value(&self, attr: &Attr) -> Value<'_> {
        let raw = usize::try_from(attr.offset).ok().and_then(|start| {
            let end = start.checked_add(usize::try_from(attr.len).ok()?)?;
            self.values.get(start..end)
        });
        let Some(raw) = raw else {
            return Value::Other(attr.type_id);
        };
        decode(attr.type_id, raw).unwrap_or(Value::Other(attr.type_id))
    }
}

fn decode(type_id: u8, raw: &[u8]) -> Option<Value<'_>> {
    use types::*;
    Some(match type_id {
        BYTE => Value::UInt(u64::from(*raw.first()?)),
        SHORT => Value::Int(i64::from(i16::from_le_bytes(
            raw.get(..2)?.try_into().ok()?,
        ))),
        USHORT => Value::UInt(u64::from(u16_le(raw, 0)?)),
        INT => Value::Int(i64::from(i32_le(raw, 0)?)),
        UINT => Value::UInt(u64::from(u32_le(raw, 0)?)),
        FLOAT => Value::Float(f64::from(f32::from_le_bytes(
            raw.get(..4)?.try_into().ok()?,
        ))),
        DOUBLE => Value::Float(f64::from_le_bytes(raw.get(..8)?.try_into().ok()?)),
        IVEC2..=IVEC4 => Value::Ints(
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| i32::from_le_bytes(*chunk))
                .collect(),
        ),
        VEC2..=VEC4 => Value::Floats(
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| f32::from_le_bytes(*chunk))
                .collect(),
        ),
        BOOL => Value::Bool(*raw.first()? != 0),
        STRING | PATH | FIXED_STRING | LS_STRING | WSTRING | LSW_STRING => Value::Str(text(raw)),
        ULONGLONG => Value::UInt(u64_le(raw, 0)?),
        SCRATCH_BUFFER => Value::Bytes(raw),
        LONG | INT64 => Value::Int(i64::from_le_bytes(raw.get(..8)?.try_into().ok()?)),
        INT8 => Value::Int(i64::from(*raw.first()? as i8)),
        TRANSLATED_STRING | TRANSLATED_FS_STRING => {
            let version = u16_le(raw, 0)?;
            let len = usize::try_from(i32_le(raw, 2)?).ok()?;
            Value::Translated(text(raw.get(6..6 + len)?), version)
        }
        UUID => Value::Uuid(raw.get(..16)?.try_into().ok()?),
        other => Value::Other(other),
    })
}

/// Stored strings carry a trailing NUL (sometimes several).
fn text(raw: &[u8]) -> &str {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    std::str::from_utf8(&raw[..end]).unwrap_or("")
}

pub struct Children<'a> {
    resource: &'a Resource,
    next: i32,
}

impl Iterator for Children<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let current = usize::try_from(self.next).ok()?;
        self.next = self
            .resource
            .next_sibling
            .get(current)
            .copied()
            .unwrap_or(-1);
        Some(NodeId(current))
    }
}
