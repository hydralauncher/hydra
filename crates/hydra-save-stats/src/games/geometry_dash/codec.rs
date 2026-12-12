//! RobTop's save container and the plist-like XML inside it.
//!
//! Windows files are the XML gzipped, URL-safe base64 encoded, then every byte
//! XORed with 0x0B (gd-docs `topics/localfiles_encrypt_decrypt`). Some tools
//! write the XML back plain, which the game also accepts, so plain XML is read
//! too. The XML is RobTop's own plist dialect: `<k>` keys followed by one value
//! tag, `<s>` string, `<i>` integer, `<r>` real, `<t />` true, `<d>` dict.

use miniz_oxide::inflate::decompress_to_vec_with_limit;

const XOR_KEY: u8 = 0x0B;
/// Level strings inside the XML are already compressed, so real files inflate
/// only about 1.3 times (30 MiB for the largest local levels file seen). The
/// input is capped at 64 MiB; past this the tail is cut and the reader works
/// with what it got.
const MAX_XML_BYTES: usize = 192 * 1024 * 1024;
/// Real saves nest five levels deep (root, `GLM_03`, level, `kI6`, ...).
const MAX_DEPTH: usize = 24;
/// Real game managers hold well under a million values; this keeps a crafted
/// file of tiny entries from using gigabytes.
const MAX_NODES: usize = 2_000_000;

pub struct Decoded {
    pub xml: Vec<u8>,
    pub encoding: &'static str,
    /// `None` when the file had no gzip layer.
    pub gzip_crc_valid: Option<bool>,
    /// The compressed stream ended early or inflated past the cap.
    pub truncated: bool,
}

pub fn decode(raw: &[u8]) -> Option<Decoded> {
    let start = raw
        .iter()
        .position(|byte| !byte.is_ascii_whitespace() && *byte != 0)?;
    let body = raw.get(start..)?;
    let body = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body);
    if body.starts_with(b"<?xml") || body.starts_with(b"<plist") {
        return Some(Decoded {
            xml: body.to_vec(),
            encoding: "plain_xml",
            gzip_crc_valid: None,
            truncated: false,
        });
    }
    let packed = base64_decode(body.iter().map(|byte| byte ^ XOR_KEY))?;
    let (xml, gzip_crc_valid, truncated) = unpack(&packed)?;
    Some(Decoded {
        xml,
        encoding: "xor_base64_gzip",
        gzip_crc_valid,
        truncated,
    })
}

/// URL-safe base64 (the standard alphabet is accepted too). Stops at the first
/// padding or foreign byte, which is where the game's own decoder stops.
fn base64_decode(input: impl Iterator<Item = u8>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for byte in input {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'\r' | b'\n' => continue,
            _ => break,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Inflates a gzip member (or a zlib stream). Returns the data, whether the
/// gzip CRC-32 and size trailer match, and whether the stream was cut short.
fn unpack(packed: &[u8]) -> Option<(Vec<u8>, Option<bool>, bool)> {
    let (deflate, trailer) = match packed {
        [0x1f, 0x8b, 8, flags, ..] => {
            let flags = *flags;
            let mut at = 10usize;
            if flags & 0x04 != 0 {
                let len = usize::from(crate::bytes::u16_le(packed, at)?);
                at = at.checked_add(2 + len)?;
            }
            for bit in [0x08u8, 0x10] {
                if flags & bit != 0 {
                    let end = packed.get(at..)?.iter().position(|byte| *byte == 0)?;
                    at = at.checked_add(end + 1)?;
                }
            }
            if flags & 0x02 != 0 {
                at = at.checked_add(2)?;
            }
            let trailer = packed
                .len()
                .checked_sub(8)
                .and_then(|from| packed.get(from..));
            (packed.get(at..)?, trailer)
        }
        [cmf, flg, ..] if cmf & 0x0f == 8 && (u16::from(*cmf) << 8 | u16::from(*flg)) % 31 == 0 => {
            (packed.get(2..)?, None)
        }
        _ => return None,
    };
    let (mut xml, truncated) = match decompress_to_vec_with_limit(deflate, MAX_XML_BYTES) {
        Ok(xml) => (xml, false),
        Err(error) => {
            // The partial output keeps its zero-filled spare capacity.
            let mut partial = error.output;
            let end = partial
                .iter()
                .rposition(|byte| *byte != 0)
                .map_or(0, |at| at + 1);
            partial.truncate(end);
            (partial, true)
        }
    };
    if xml.is_empty() {
        return None;
    }
    let crc_valid = match (truncated, trailer) {
        (false, Some(trailer)) => {
            let crc = crate::bytes::u32_le(trailer, 0)?;
            let size = crate::bytes::u32_le(trailer, 4)?;
            Some(crc == crc32(&xml) && size == xml.len() as u32)
        }
        (true, Some(_)) => Some(false),
        _ => None,
    };
    xml.shrink_to_fit();
    Some((xml, crc_valid, truncated))
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc = CRC_TABLE[((crc ^ u32::from(*byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

/// One plist value. Text stays a slice of the XML, still escaped.
pub enum Node<'a> {
    Str(&'a [u8]),
    Int(&'a [u8]),
    Real(&'a [u8]),
    Bool(bool),
    Dict(Dict<'a>),
}

#[derive(Default)]
pub struct Dict<'a> {
    pub entries: Vec<(&'a [u8], Node<'a>)>,
}

impl<'a> Dict<'a> {
    pub fn get(&self, key: &str) -> Option<&Node<'a>> {
        self.entries
            .iter()
            .find(|(name, _)| *name == key.as_bytes())
            .map(|(_, node)| node)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn dict(&self, key: &str) -> Option<&Dict<'a>> {
        match self.get(key)? {
            Node::Dict(dict) => Some(dict),
            _ => None,
        }
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_int()
    }

    pub fn float(&self, key: &str) -> Option<f64> {
        self.get(key)?.as_float()
    }

    /// `<t />` or a non-zero number; absent means false.
    pub fn flag(&self, key: &str) -> bool {
        self.get(key).is_some_and(Node::as_flag)
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.get(key)?.as_text()
    }

    /// Raw length of a string value without unescaping it.
    pub fn raw_len(&self, key: &str) -> Option<usize> {
        match self.get(key)? {
            Node::Str(raw) | Node::Int(raw) | Node::Real(raw) => Some(raw.len()),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'a [u8], &Node<'a>)> {
        self.entries.iter().map(|(key, node)| (*key, node))
    }

    /// Entries without the bookkeeping keys RobTop adds: `kCEK` (the type of
    /// an encoded object) and `_isArr` (marks a dict used as an array).
    pub fn items(&self) -> impl Iterator<Item = (&'a [u8], &Node<'a>)> {
        self.iter()
            .filter(|(key, _)| *key != b"kCEK" && *key != b"_isArr")
    }
}

impl Node<'_> {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Node::Str(raw) | Node::Int(raw) => parse_int(raw),
            Node::Real(raw) => parse_float(raw).map(|value| value as i64),
            Node::Bool(value) => Some(i64::from(*value)),
            Node::Dict(_) => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Node::Str(raw) | Node::Int(raw) | Node::Real(raw) => parse_float(raw),
            Node::Bool(value) => Some(f64::from(u8::from(*value))),
            Node::Dict(_) => None,
        }
    }

    pub fn as_flag(&self) -> bool {
        match self {
            Node::Bool(value) => *value,
            Node::Str(_) | Node::Int(_) | Node::Real(_) => {
                self.as_float().is_some_and(|value| value != 0.0)
            }
            Node::Dict(_) => false,
        }
    }

    pub fn as_text(&self) -> Option<String> {
        match self {
            Node::Str(raw) | Node::Int(raw) | Node::Real(raw) => Some(unescape(raw)),
            _ => None,
        }
    }

    pub fn as_dict(&self) -> Option<&Dict<'_>> {
        match self {
            Node::Dict(dict) => Some(dict),
            _ => None,
        }
    }
}

/// Leading integer of a numeric string, like the game's `atoi`.
pub fn parse_int(raw: &[u8]) -> Option<i64> {
    let text = std::str::from_utf8(raw).ok()?.trim();
    let end = text
        .char_indices()
        .find(|(at, c)| !(c.is_ascii_digit() || (*at == 0 && (*c == '-' || *c == '+'))))
        .map_or(text.len(), |(at, _)| at);
    text.get(..end)?.parse().ok()
}

pub fn parse_float(raw: &[u8]) -> Option<f64> {
    let text = std::str::from_utf8(raw).ok()?.trim();
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .or_else(|| parse_int(raw).map(|value| value as f64))
}

fn unescape(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    if !text.contains('&') {
        return text.into_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_ref();
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub struct Plist<'a> {
    pub root: Dict<'a>,
    /// The `gjver` attribute of `<plist>`.
    pub gjver: Option<String>,
    /// The XML ended before the root dict closed.
    pub truncated: bool,
    /// Value tags the reader does not know.
    pub unknown_tags: u32,
}

pub fn parse_plist(xml: &[u8]) -> Option<Plist<'_>> {
    let plist_at = crate::bytes::find(xml, b"<plist", 0);
    let gjver = plist_at.and_then(|at| {
        let head_end = crate::bytes::find(xml, b">", at)?;
        let head = xml.get(at..head_end)?;
        let key = crate::bytes::find(head, b"gjver=\"", 0)? + 7;
        let end = crate::bytes::find(head, b"\"", key)?;
        Some(String::from_utf8_lossy(head.get(key..end)?).into_owned())
    });
    let dict_at = crate::bytes::find(xml, b"<dict>", plist_at.unwrap_or(0))?;
    let mut reader = Reader {
        xml,
        pos: dict_at + 6,
        truncated: false,
        unknown_tags: 0,
        nodes: 0,
    };
    let root = reader.dict(0);
    Some(Plist {
        root,
        gjver,
        truncated: reader.truncated,
        unknown_tags: reader.unknown_tags,
    })
}

struct Tag<'a> {
    name: &'a [u8],
    closing: bool,
    empty: bool,
}

struct Reader<'a> {
    xml: &'a [u8],
    pos: usize,
    truncated: bool,
    unknown_tags: u32,
    nodes: usize,
}

impl<'a> Reader<'a> {
    fn tag(&mut self) -> Option<Tag<'a>> {
        let xml = self.xml;
        let open = self.pos + xml.get(self.pos..)?.iter().position(|b| *b == b'<')?;
        let close = open + xml.get(open..)?.iter().position(|b| *b == b'>')?;
        self.pos = close + 1;
        let inner = xml.get(open + 1..close)?;
        let (closing, inner) = match inner.strip_prefix(b"/") {
            Some(rest) => (true, rest),
            None => (false, inner),
        };
        let (empty, inner) = match inner.strip_suffix(b"/") {
            Some(rest) => (true, rest),
            None => (false, inner),
        };
        let name_end = inner
            .iter()
            .position(|b| b.is_ascii_whitespace())
            .unwrap_or(inner.len());
        Some(Tag {
            name: inner.get(..name_end)?,
            closing,
            empty,
        })
    }

    /// Text up to the next tag, which must close `name`.
    fn text(&mut self, name: &[u8]) -> Option<&'a [u8]> {
        let xml = self.xml;
        let start = self.pos;
        let end = start + xml.get(start..)?.iter().position(|b| *b == b'<')?;
        self.pos = end;
        let tag = self.tag()?;
        (tag.closing && tag.name == name).then(|| xml.get(start..end))?
    }

    fn dict(&mut self, depth: usize) -> Dict<'a> {
        let mut dict = Dict::default();
        loop {
            if self.nodes >= MAX_NODES {
                self.truncated = true;
                return dict;
            }
            let Some(tag) = self.tag() else {
                self.truncated = true;
                return dict;
            };
            if tag.closing {
                // `</d>`, `</dict>` or a stray close: this dict is done.
                return dict;
            }
            if tag.name != b"k" || tag.empty {
                self.unknown_tags += 1;
                continue;
            }
            let Some(key) = self.text(b"k") else {
                self.truncated = true;
                return dict;
            };
            let Some(value) = self.tag() else {
                self.truncated = true;
                return dict;
            };
            if value.closing {
                return dict;
            }
            let node = match value.name {
                b"s" | b"i" | b"r" => {
                    let raw = if value.empty {
                        Some(&b""[..])
                    } else {
                        self.text(value.name)
                    };
                    let Some(raw) = raw else {
                        self.truncated = true;
                        return dict;
                    };
                    match value.name {
                        b"s" => Node::Str(raw),
                        b"i" => Node::Int(raw),
                        _ => Node::Real(raw),
                    }
                }
                b"t" | b"f" => {
                    if !value.empty && self.text(value.name).is_none() {
                        self.truncated = true;
                        return dict;
                    }
                    Node::Bool(value.name == b"t")
                }
                b"d" | b"dict" => {
                    if value.empty {
                        Node::Dict(Dict::default())
                    } else if depth >= MAX_DEPTH {
                        self.skip_dict();
                        Node::Dict(Dict::default())
                    } else {
                        Node::Dict(self.dict(depth + 1))
                    }
                }
                _ => {
                    self.unknown_tags += 1;
                    continue;
                }
            };
            self.nodes += 1;
            dict.entries.push((key, node));
        }
    }

    /// Skips a dict nested past the depth cap without recursing.
    fn skip_dict(&mut self) {
        let mut open = 1usize;
        while open > 0 {
            let Some(tag) = self.tag() else {
                self.truncated = true;
                return;
            };
            if tag.name == b"d" || tag.name == b"dict" {
                if tag.closing {
                    open -= 1;
                } else if !tag.empty {
                    open += 1;
                }
            }
        }
    }
}
