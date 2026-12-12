//! Protocol Buffers wire format (no schema): a forward-only field iterator
//! over one message's bytes. Games built on Google.Protobuf (Black Myth:
//! Wukong's `.sav` files, for one) store their saves this way; each game
//! module maps field numbers to meaning itself.
//!
//! Reference: <https://protobuf.dev/programming-guides/encoding/> (wire types
//! 0 varint, 1 fixed64, 2 length-delimited, 5 fixed32; groups 3/4 are not
//! supported and end the walk).

/// One field's value as stored on the wire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value<'a> {
    Varint(u64),
    Fixed64(u64),
    Bytes(&'a [u8]),
    Fixed32(u32),
}

impl<'a> Value<'a> {
    pub fn as_u64(self) -> Option<u64> {
        match self {
            Value::Varint(value) | Value::Fixed64(value) => Some(value),
            Value::Fixed32(value) => Some(u64::from(value)),
            Value::Bytes(_) => None,
        }
    }

    /// `int32` and enum fields: protobuf sign-extends negatives to 64 bits,
    /// so the low 32 bits carry the value.
    pub fn as_i32(self) -> Option<i32> {
        match self {
            Value::Varint(value) => Some(value as u32 as i32),
            Value::Fixed32(value) => Some(value as i32),
            _ => None,
        }
    }

    pub fn as_u32(self) -> Option<u32> {
        self.as_u64().and_then(|value| u32::try_from(value).ok())
    }

    pub fn as_i64(self) -> Option<i64> {
        match self {
            Value::Varint(value) | Value::Fixed64(value) => Some(value as i64),
            _ => None,
        }
    }

    pub fn as_bool(self) -> Option<bool> {
        match self {
            Value::Varint(value) => Some(value != 0),
            _ => None,
        }
    }

    pub fn as_f32(self) -> Option<f32> {
        match self {
            Value::Fixed32(bits) => Some(f32::from_bits(bits)),
            _ => None,
        }
    }

    pub fn as_f64(self) -> Option<f64> {
        match self {
            Value::Fixed64(bits) => Some(f64::from_bits(bits)),
            Value::Fixed32(bits) => Some(f64::from(f32::from_bits(bits))),
            _ => None,
        }
    }

    pub fn as_bytes(self) -> Option<&'a [u8]> {
        match self {
            Value::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn as_str(self) -> Option<&'a str> {
        std::str::from_utf8(self.as_bytes()?).ok()
    }
}

/// Iterates `(field number, value)` pairs of one message. Stops at the end
/// of the bytes or at the first malformed field; `malformed()` tells which.
#[derive(Debug, Clone)]
pub struct Fields<'a> {
    bytes: &'a [u8],
    pos: usize,
    malformed: bool,
}

pub fn fields(bytes: &[u8]) -> Fields<'_> {
    Fields {
        bytes,
        pos: 0,
        malformed: false,
    }
}

impl Fields<'_> {
    pub fn malformed(&self) -> bool {
        self.malformed
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = (u32, Value<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.malformed || self.pos >= self.bytes.len() {
            return None;
        }
        let item = read_field(self.bytes, &mut self.pos);
        if item.is_none() {
            self.malformed = true;
        }
        item
    }
}

fn read_field<'a>(bytes: &'a [u8], pos: &mut usize) -> Option<(u32, Value<'a>)> {
    let key = read_varint(bytes, pos)?;
    let number = u32::try_from(key >> 3).ok().filter(|&number| number != 0)?;
    let value = match key & 7 {
        0 => Value::Varint(read_varint(bytes, pos)?),
        1 => {
            let raw = bytes.get(*pos..pos.checked_add(8)?)?;
            *pos += 8;
            Value::Fixed64(u64::from_le_bytes(raw.try_into().ok()?))
        }
        2 => {
            let len = usize::try_from(read_varint(bytes, pos)?).ok()?;
            let raw = bytes.get(*pos..pos.checked_add(len)?)?;
            *pos += len;
            Value::Bytes(raw)
        }
        5 => {
            let raw = bytes.get(*pos..pos.checked_add(4)?)?;
            *pos += 4;
            Value::Fixed32(u32::from_le_bytes(raw.try_into().ok()?))
        }
        _ => return None,
    };
    Some((number, value))
}

pub fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*pos)?;
        *pos += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// True when the whole buffer is a sequence of well-formed fields.
pub fn is_message(bytes: &[u8]) -> bool {
    let mut walk = fields(bytes);
    walk.by_ref().for_each(drop);
    !walk.malformed()
}

/// First value of `number` in the message (protobuf "last one wins" only
/// matters for scalars written twice, which Google.Protobuf never does).
pub fn get(bytes: &[u8], number: u32) -> Option<Value<'_>> {
    fields(bytes)
        .find(|(field, _)| *field == number)
        .map(|(_, value)| value)
}

/// Repeated scalar varint field that may be packed (one length-delimited
/// run) or not (one varint per entry). Yields raw varints.
pub fn repeated_varints<'a>(bytes: &'a [u8], number: u32) -> impl Iterator<Item = u64> + 'a {
    fields(bytes)
        .filter(move |(field, _)| *field == number)
        .flat_map(|(_, value)| {
            let (single, packed) = match value {
                Value::Varint(single) => (Some(single), &[][..]),
                Value::Bytes(run) => (None, run),
                _ => (None, &[][..]),
            };
            single.into_iter().chain(PackedVarints {
                bytes: packed,
                pos: 0,
            })
        })
}

/// Repeated embedded messages: the bytes of each entry.
pub fn repeated_messages<'a>(bytes: &'a [u8], number: u32) -> impl Iterator<Item = &'a [u8]> + 'a {
    fields(bytes)
        .filter(move |(field, _)| *field == number)
        .filter_map(|(_, value)| value.as_bytes())
}

struct PackedVarints<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Iterator for PackedVarints<'_> {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        if self.pos >= self.bytes.len() {
            return None;
        }
        let value = read_varint(self.bytes, &mut self.pos);
        if value.is_none() {
            self.pos = self.bytes.len();
        }
        value
    }
}
