//! A small, bounded XML reader for machine-written documents such as .NET
//! `XmlSerializer` output.
//!
//! It builds a flat element tree whose nodes only hold byte ranges into the
//! source, so a 40 MiB save costs a few dozen bytes per element and no copies.
//! It supports what serializers write: the XML declaration, comments,
//! processing instructions, CDATA (kept raw), attributes in either quote and
//! the five named entities plus numeric character references. It refuses a
//! DOCTYPE with an internal subset, so entity expansion attacks cannot apply,
//! and it rejects mismatched or unclosed tags. Depth and element count are
//! capped.

use std::borrow::Cow;

/// Deeper nesting than this is not a real save.
const MAX_DEPTH: usize = 512;
/// Hard cap on elements (28 bytes each), about 110 MiB of tree at most.
const MAX_NODES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
struct Node {
    name: (u32, u32),
    attrs: (u32, u32),
    inner: (u32, u32),
    /// Index of the first node after this element's subtree.
    next: u32,
}

/// A parsed document. Elements are stored in document order.
#[derive(Debug)]
pub struct XmlDoc<'a> {
    src: &'a [u8],
    nodes: Vec<Node>,
}

/// Reads `src` into an element tree. `None` when it is not well-formed XML,
/// is nested too deep or holds too many elements.
pub fn parse(src: &[u8]) -> Option<XmlDoc<'_>> {
    if src.len() >= u32::MAX as usize {
        return None;
    }
    let mut nodes: Vec<Node> = Vec::new();
    // Open elements: node index.
    let mut stack: Vec<usize> = Vec::new();
    let mut pos = if src.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    let mut root_closed = false;

    while let Some(offset) = src.get(pos..)?.iter().position(|&b| b == b'<') {
        let lt = pos + offset;
        let rest = src.get(lt..)?;
        if rest.starts_with(b"<?") {
            pos = find(src, b"?>", lt + 2)? + 2;
        } else if rest.starts_with(b"<!--") {
            pos = find(src, b"-->", lt + 4)? + 3;
        } else if rest.starts_with(b"<![CDATA[") {
            if stack.is_empty() {
                return None;
            }
            pos = find(src, b"]]>", lt + 9)? + 3;
        } else if rest.starts_with(b"<!") {
            // A DOCTYPE without an internal subset carries nothing we read.
            let gt = find(src, b">", lt + 2)?;
            if src.get(lt..gt)?.contains(&b'[') || !stack.is_empty() {
                return None;
            }
            pos = gt + 1;
        } else if rest.starts_with(b"</") {
            let gt = find(src, b">", lt + 2)?;
            let name = trim(src.get(lt + 2..gt)?);
            let open = stack.pop()?;
            let after_subtree = u32::try_from(nodes.len()).ok()?;
            let node = nodes.get_mut(open)?;
            if src.get(node.name.0 as usize..node.name.1 as usize)? != name {
                return None;
            }
            node.inner.1 = lt as u32;
            node.next = after_subtree;
            if stack.is_empty() {
                root_closed = true;
            }
            pos = gt + 1;
        } else {
            if root_closed {
                return None;
            }
            let name_start = lt + 1;
            let name_len = src
                .get(name_start..)?
                .iter()
                .position(|&b| b.is_ascii_whitespace() || b == b'/' || b == b'>')?;
            if name_len == 0 {
                return None;
            }
            let name_end = name_start + name_len;
            let gt = tag_end(src, name_end)?;
            let self_closing = gt > name_end && src.get(gt - 1) == Some(&b'/');
            let attrs_end = if self_closing { gt - 1 } else { gt };
            if nodes.len() >= MAX_NODES {
                return None;
            }
            let index = nodes.len();
            nodes.push(Node {
                name: (name_start as u32, name_end as u32),
                attrs: (name_end as u32, attrs_end as u32),
                inner: ((gt + 1) as u32, (gt + 1) as u32),
                next: u32::try_from(index + 1).ok()?,
            });
            if self_closing {
                if stack.is_empty() {
                    root_closed = true;
                }
            } else {
                if stack.len() >= MAX_DEPTH {
                    return None;
                }
                stack.push(index);
            }
            pos = gt + 1;
        }
    }
    (stack.is_empty() && !nodes.is_empty()).then_some(XmlDoc { src, nodes })
}

/// Position of the `>` that ends a start tag, skipping quoted attribute values.
fn tag_end(src: &[u8], from: usize) -> Option<usize> {
    let mut quote = None;
    for (i, &b) in src.get(from..)?.iter().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if b == q => quote = None,
            (None, b'>') => return Some(from + i),
            (None, b'<') => return None,
            _ => {}
        }
    }
    None
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let mut at = from;
    loop {
        let offset = haystack.get(at..)?.iter().position(|&b| b == first)?;
        let start = at + offset;
        if haystack.get(start..start.checked_add(needle.len())?)? == needle {
            return Some(start);
        }
        at = start + 1;
    }
}

fn trim(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    bytes.get(start..end).unwrap_or_default()
}

impl<'a> XmlDoc<'a> {
    /// The document element.
    pub fn root(&self) -> Option<Element<'_, 'a>> {
        (!self.nodes.is_empty()).then_some(Element {
            doc: self,
            index: 0,
        })
    }

    pub fn element_count(&self) -> usize {
        self.nodes.len()
    }
}

/// One element of a parsed document.
#[derive(Debug, Clone, Copy)]
pub struct Element<'d, 'a> {
    doc: &'d XmlDoc<'a>,
    index: usize,
}

impl<'d, 'a> Element<'d, 'a> {
    fn node(&self) -> Node {
        // `index` always comes from the tree itself, so it is in range.
        self.doc.nodes.get(self.index).copied().unwrap_or(Node {
            name: (0, 0),
            attrs: (0, 0),
            inner: (0, 0),
            next: 0,
        })
    }

    fn slice(&self, range: (u32, u32)) -> &'a [u8] {
        self.doc
            .src
            .get(range.0 as usize..range.1 as usize)
            .unwrap_or_default()
    }

    /// The qualified tag name, `prefix:local` when there is a prefix.
    pub fn name(&self) -> &'a str {
        std::str::from_utf8(self.slice(self.node().name)).unwrap_or_default()
    }

    /// The tag name without its namespace prefix.
    pub fn local_name(&self) -> &'a str {
        let name = self.name();
        name.rsplit_once(':').map_or(name, |(_, local)| local)
    }

    pub fn has_children(&self) -> bool {
        self.node().next as usize > self.index + 1
    }

    /// Number of elements in this subtree, itself included.
    pub fn subtree_len(&self) -> usize {
        (self.node().next as usize).saturating_sub(self.index)
    }

    pub fn children(&self) -> Children<'d, 'a> {
        Children {
            doc: self.doc,
            next: self.index + 1,
            end: self.node().next as usize,
        }
    }

    /// First child with this tag name.
    pub fn child(&self, name: &str) -> Option<Element<'d, 'a>> {
        self.children().find(|child| child.name() == name)
    }

    /// Follows a path of child names.
    pub fn path(&self, names: &[&str]) -> Option<Element<'d, 'a>> {
        names
            .iter()
            .try_fold(*self, |element, name| element.child(name))
    }

    /// Every child with this tag name.
    pub fn children_named<'n>(
        &self,
        name: &'n str,
    ) -> impl Iterator<Item = Element<'d, 'a>> + use<'d, 'a, 'n> {
        self.children().filter(move |child| child.name() == name)
    }

    /// Every descendant element in document order, itself excluded.
    pub fn descendants(&self) -> impl Iterator<Item = Element<'d, 'a>> + use<'d, 'a> {
        let doc = self.doc;
        (self.index + 1..self.node().next as usize).map(move |index| Element { doc, index })
    }

    /// The attribute whose local name (prefix ignored) is `local`, unescaped.
    pub fn attr(&self, local: &str) -> Option<Cow<'a, str>> {
        let mut rest = self.slice(self.node().attrs);
        loop {
            rest = trim_start(rest);
            let eq = rest.iter().position(|&b| b == b'=')?;
            let key = trim(rest.get(..eq)?);
            rest = trim_start(rest.get(eq + 1..)?);
            let quote = *rest.first()?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            let close = rest.get(1..)?.iter().position(|&b| b == quote)? + 1;
            let value = rest.get(1..close)?;
            rest = rest.get(close + 1..)?;
            let key_local = key
                .iter()
                .rposition(|&b| b == b':')
                .map_or(key, |i| key.get(i + 1..).unwrap_or_default());
            if key_local == local.as_bytes() {
                return Some(unescape(value));
            }
        }
    }

    /// `xsi:type`, the runtime class of a polymorphic element.
    pub fn xsi_type(&self) -> Option<Cow<'a, str>> {
        self.attr("type")
    }

    /// `xsi:nil="true"`: the serializer wrote a null.
    pub fn is_nil(&self) -> bool {
        self.attr("nil").is_some_and(|value| value == "true")
    }

    /// The unescaped text of an element without child elements; empty for an
    /// element with children.
    pub fn text(&self) -> Cow<'a, str> {
        if self.has_children() {
            return Cow::Borrowed("");
        }
        let raw = self.slice(self.node().inner);
        if let Some(inner) = raw
            .strip_prefix(b"<![CDATA[")
            .and_then(|rest| rest.strip_suffix(b"]]>"))
        {
            return String::from_utf8_lossy(inner);
        }
        unescape(raw)
    }

    /// Raw byte length of the element's content.
    pub fn inner_len(&self) -> usize {
        let (start, end) = self.node().inner;
        (end as usize).saturating_sub(start as usize)
    }
}

/// Iterator over the direct children of an element.
#[derive(Debug, Clone)]
pub struct Children<'d, 'a> {
    doc: &'d XmlDoc<'a>,
    next: usize,
    end: usize,
}

impl<'d, 'a> Iterator for Children<'d, 'a> {
    type Item = Element<'d, 'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next >= self.end {
            return None;
        }
        let element = Element {
            doc: self.doc,
            index: self.next,
        };
        let skip = self.doc.nodes.get(self.next)?.next as usize;
        // Every subtree ends after itself, so this always moves forward.
        self.next = skip.max(self.next + 1);
        Some(element)
    }
}

fn trim_start(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    bytes.get(start..).unwrap_or_default()
}

/// Replaces the five named entities and numeric character references; an
/// unknown or broken reference is kept as written.
pub fn unescape(raw: &[u8]) -> Cow<'_, str> {
    if !raw.contains(&b'&') {
        return String::from_utf8_lossy(raw);
    }
    let text = String::from_utf8_lossy(raw);
    let mut out = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(amp) = rest.find('&') {
        out.push_str(rest.get(..amp).unwrap_or_default());
        let after = rest.get(amp..).unwrap_or_default();
        let semi = after.get(..12).unwrap_or(after).find(';');
        let replaced = semi.and_then(|semi| {
            let entity = after.get(1..semi)?;
            let ch = match entity {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = if let Some(hex) = entity
                        .strip_prefix("#x")
                        .or_else(|| entity.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).ok()?
                    } else {
                        entity.strip_prefix('#')?.parse().ok()?
                    };
                    char::from_u32(code)?
                }
            };
            Some((ch, semi + 1))
        });
        match replaced {
            Some((ch, used)) => {
                out.push(ch);
                rest = after.get(used..).unwrap_or_default();
            }
            None => {
                out.push('&');
                rest = after.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}
