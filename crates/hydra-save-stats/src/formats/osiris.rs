//! Osiris story saves (`StorySave.bin` in Baldur's Gate 3, `story.bin` in the
//! Divinity: Original Sin games): the compiled script with every database's
//! facts, which is where the game keeps most of its story state.
//!
//! Layout from LSLib (github.com/Norbyte/lslib, MIT): `LSLib/LS/Story/*.cs`
//! (`Story.cs`, `Node.cs`, `Rule.cs`, `RelOp.cs`, `Join.cs`, `Adapter.cs`,
//! `Database.cs`, `Goal.cs`, `Call.cs`, `Value.cs`, `Common.cs`). After a short
//! plain header every string is XOR-ed with 0xAD and NUL-terminated. The file
//! is a sequence of counted lists: types, enums, div objects, functions,
//! nodes, adapters, databases, goals and global actions. Only the database
//! facts are kept here; the rest is walked to find where they start.
//!
//! Versions 1.13 and later (Baldur's Gate 3 since release) are read; from
//! 1.14 on every value starts with an index and a flags byte instead of the
//! older per-use extra fields.

use std::collections::HashMap;

const KEY: u8 = 0xad;
/// Enums and 16-bit type ids appeared in 1.13.
const VER_ENUMS: u16 = 0x010d;
/// Value flags replaced the typed-value and variable extras in 1.14.
const VER_VALUE_FLAGS: u16 = 0x010e;
/// Alias chains are a few links long; a longer one is a loop.
const MAX_ALIAS_DEPTH: usize = 16;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    None,
    Int(i64),
    Float(f32),
    Str(String),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Int(value) => Some(value),
            _ => None,
        }
    }
}

/// What to keep for a database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Nothing,
    Count,
    Facts,
}

#[derive(Debug, Default)]
pub struct Story {
    /// The plain-text header, e.g. "Osiris save file dd. ... Version 1.8.".
    pub header: String,
    pub major: u8,
    pub minor: u8,
    pub function_count: usize,
    pub node_count: usize,
    pub database_count: usize,
    pub goal_count: usize,
    /// Facts of the databases the caller asked for, by database name.
    pub facts: HashMap<String, Vec<Vec<Value>>>,
    /// Fact counts of the databases the caller asked to count or keep.
    pub counts: HashMap<String, usize>,
    /// The whole file was walked and ended where the format says.
    pub complete: bool,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    key: u8,
    version: u16,
    aliases: HashMap<u16, u16>,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let value = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(value)
    }

    fn u16(&mut self) -> Option<u16> {
        let raw = self.bytes.get(self.at..self.at + 2)?;
        self.at += 2;
        Some(u16::from_le_bytes([raw[0], raw[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        let raw = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
    }

    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|value| value as i32)
    }

    fn i64(&mut self) -> Option<i64> {
        let raw = self.bytes.get(self.at..self.at + 8)?;
        self.at += 8;
        Some(i64::from_le_bytes(raw.try_into().ok()?))
    }

    fn skip(&mut self, len: usize) -> Option<()> {
        let end = self.at.checked_add(len)?;
        if end > self.bytes.len() {
            return None;
        }
        self.at = end;
        Some(())
    }

    /// A list length; every element takes at least one byte, so a count past
    /// the bytes left is corrupt.
    fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.u32()?).ok()?;
        (count <= self.bytes.len() - self.at).then_some(count)
    }

    fn raw_string(&mut self) -> Option<&'a [u8]> {
        let rest = self.bytes.get(self.at..)?;
        let len = rest.iter().position(|&byte| byte == self.key)?;
        self.at += len + 1;
        Some(&rest[..len])
    }

    fn skip_string(&mut self) -> Option<()> {
        self.raw_string().map(|_| ())
    }

    fn string(&mut self) -> Option<String> {
        let key = self.key;
        let raw = self.raw_string()?;
        let plain: Vec<u8> = raw.iter().map(|byte| byte ^ key).collect();
        Some(String::from_utf8_lossy(&plain).into_owned())
    }

    /// A string that only needs to be tested for emptiness.
    fn string_is_empty(&mut self) -> Option<bool> {
        self.raw_string().map(<[u8]>::is_empty)
    }

    /// One value. When `keep` is false strings are skipped, not decoded.
    fn value(&mut self, keep: bool) -> Option<Value> {
        if self.version >= VER_VALUE_FLAGS {
            let _index = self.u8()?;
            let flags = self.u8()?;
            // Without the "valid" bit the value is empty and nothing follows.
            if flags & 0x08 == 0 {
                return Some(Value::None);
            }
        }
        match self.u8()? {
            b'1' => {
                self.u16()?;
                Some(Value::Int(i64::from(self.i32()?)))
            }
            b'0' => {
                let type_id = self.u16()?;
                let base = self.aliases.get(&type_id).copied().unwrap_or(type_id);
                match base {
                    0 => Some(Value::None),
                    1 => Some(Value::Int(i64::from(self.i32()?))),
                    2 => Some(Value::Int(self.i64()?)),
                    3 => Some(Value::Float(f32::from_bits(self.u32()?))),
                    4 | 5 => {
                        if self.u8()? == 0 {
                            return Some(Value::None);
                        }
                        self.text(keep)
                    }
                    _ => self.text(keep),
                }
            }
            b'e' => {
                self.u16()?;
                self.text(keep)
            }
            _ => None,
        }
    }

    fn text(&mut self, keep: bool) -> Option<Value> {
        if keep {
            self.string().map(Value::Str)
        } else {
            self.skip_string().map(|()| Value::None)
        }
    }

    /// A value passed to a call or bound in a rule. Before 1.14 a kind byte
    /// precedes it (1 variable, else typed value) and extra fields follow.
    fn parameter(&mut self, kind_byte: bool) -> Option<()> {
        let variable = if self.version < VER_VALUE_FLAGS && kind_byte {
            self.u8()? == 1
        } else {
            true
        };
        self.value(false)?;
        if self.version < VER_VALUE_FLAGS {
            // Typed value: valid, out-param, is-a-type; a variable adds an
            // index, unused and adapted.
            self.skip(if variable { 6 } else { 3 })?;
        }
        Some(())
    }

    /// A database row: a count, then plain values.
    fn fact(&mut self, keep: bool) -> Option<Vec<Value>> {
        let count = self.u8()?;
        let mut values = Vec::with_capacity(if keep { usize::from(count) } else { 0 });
        for _ in 0..count {
            let value = self.value(keep)?;
            if keep {
                values.push(value);
            }
        }
        Some(values)
    }

    /// Adapter constants: like a fact, but before 1.14 each value is
    /// preceded by its logical index.
    fn tuple(&mut self, keep: bool) -> Option<Vec<Value>> {
        let count = self.u8()?;
        let mut values = Vec::with_capacity(if keep { usize::from(count) } else { 0 });
        for _ in 0..count {
            if self.version < VER_VALUE_FLAGS {
                // The logical index, stored inside the value from 1.14 on.
                self.u8()?;
            }
            let value = self.value(keep)?;
            if keep {
                values.push(value);
            }
        }
        Some(values)
    }

    fn call(&mut self) -> Option<()> {
        if !self.string_is_empty()? {
            if self.u8()? != 0 {
                let count = self.u8()?;
                for _ in 0..count {
                    self.parameter(true)?;
                }
            }
            self.u8()?;
        }
        self.i32()?;
        Some(())
    }

    /// Node entry reference: node id, entry point, goal id.
    fn entry(&mut self) -> Option<()> {
        self.skip(12)
    }
}

/// Reads a story; `keep` says per database name what to collect.
pub fn read(bytes: &[u8], keep: impl Fn(&str) -> Keep) -> Option<Story> {
    let mut r = Reader {
        bytes,
        at: 0,
        key: 0,
        version: 0,
        aliases: HashMap::new(),
    };
    let mut story = Story::default();
    r.u8()?;
    story.header = r.string()?;
    story.major = r.u8()?;
    story.minor = r.u8()?;
    let version = (u16::from(story.major) << 8) | u16::from(story.minor);
    if version < VER_ENUMS {
        return None;
    }
    r.version = version;
    let _big_endian = r.u8()?;
    r.u8()?;
    // A fixed 128-byte version string, then debug flags.
    r.skip(0x80)?;
    r.u32()?;
    r.key = KEY;

    // Types: an alias points at another type; values use the base type.
    let mut alias_of = HashMap::new();
    for _ in 0..r.count()? {
        r.skip_string()?;
        let index = r.u8()?;
        let alias = r.u8()?;
        if alias != 0 {
            alias_of.insert(u16::from(index), u16::from(alias));
        }
    }
    for (&index, &first) in &alias_of {
        let mut base = first;
        for _ in 0..MAX_ALIAS_DEPTH {
            match alias_of.get(&base) {
                Some(&next) if next != base => base = next,
                _ => break,
            }
        }
        r.aliases.insert(index, base);
    }

    // Enums: underlying type and labelled values.
    for _ in 0..r.count()? {
        r.u16()?;
        for _ in 0..r.count()? {
            r.skip_string()?;
            r.skip(8)?;
        }
    }
    // Div objects.
    for _ in 0..r.count()? {
        r.skip_string()?;
        r.skip(1 + 16)?;
    }
    // Functions: line, references, kind and metadata, then the signature.
    story.function_count = r.count()?;
    for _ in 0..story.function_count {
        r.skip(16 + 1 + 16)?;
        r.skip_string()?;
        let out_bytes = r.count()?;
        r.skip(out_bytes)?;
        let params = r.u8()?;
        r.skip(2 * usize::from(params))?;
    }

    // Nodes: database nodes name the databases by their index.
    let mut names: HashMap<u32, String> = HashMap::new();
    story.node_count = r.count()?;
    for _ in 0..story.node_count {
        let kind = r.u8()?;
        r.u32()?;
        let database = r.u32()?;
        let name = r.string()?;
        if !name.is_empty() {
            r.u8()?;
        }
        match kind {
            1 | 2 => {
                if kind == 1 && database != 0 {
                    names.insert(database, name);
                }
                for _ in 0..r.count()? {
                    r.entry()?;
                }
            }
            3 | 8 | 9 => {}
            4 | 5 => {
                r.entry()?;
                r.skip(16)?;
                r.u32()?;
                r.entry()?;
                r.u8()?;
                r.u32()?;
                r.entry()?;
                r.u8()?;
            }
            6 | 7 => {
                r.entry()?;
                r.skip(12)?;
                r.entry()?;
                r.u8()?;
                if kind == 6 {
                    r.skip(2)?;
                    r.value(false)?;
                    r.value(false)?;
                    r.i32()?;
                } else {
                    for _ in 0..r.count()? {
                        r.call()?;
                    }
                    let variables = r.u8()?;
                    for _ in 0..variables {
                        r.parameter(true)?;
                    }
                    r.u32()?;
                    r.u8()?;
                }
            }
            _ => return None,
        }
    }

    // Adapters: constants, logical indices and the variable map.
    for _ in 0..r.count()? {
        r.u32()?;
        r.tuple(false)?;
        let indices = r.u8()?;
        r.skip(usize::from(indices))?;
        let pairs = r.u8()?;
        r.skip(2 * usize::from(pairs))?;
    }

    story.database_count = r.count()?;
    for _ in 0..story.database_count {
        let index = r.u32()?;
        let params = r.u8()?;
        r.skip(2 * usize::from(params))?;
        let name = names.get(&index).map(String::as_str).unwrap_or("");
        let want = if name.is_empty() {
            Keep::Nothing
        } else {
            keep(name)
        };
        let fact_count = r.count()?;
        let mut facts = Vec::new();
        for _ in 0..fact_count {
            let fact = r.fact(want == Keep::Facts)?;
            if want == Keep::Facts {
                facts.push(fact);
            }
        }
        if want != Keep::Nothing {
            story.counts.insert(name.to_owned(), fact_count);
        }
        if want == Keep::Facts {
            story.facts.insert(name.to_owned(), facts);
        }
    }

    story.goal_count = r.count()?;
    for _ in 0..story.goal_count {
        r.u32()?;
        r.skip_string()?;
        r.u8()?;
        let parents = r.count()?;
        r.skip(parents.checked_mul(4)?)?;
        let children = r.count()?;
        r.skip(children.checked_mul(4)?)?;
        r.u8()?;
        for _ in 0..r.count()? {
            r.call()?;
        }
        for _ in 0..r.count()? {
            r.call()?;
        }
    }
    for _ in 0..r.count()? {
        r.call()?;
    }
    story.complete = r.at == bytes.len();
    Some(story)
}
