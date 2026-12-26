//! A port's README and release notes.
//!
//! The markdown becomes HTML (pulldown-cmark with raw HTML, tables and
//! strikethrough; bare https URLs are linked), then the HTML is read
//! sanitized: the removed elements dropped, the other unknown tags
//! unwrapped, links and images only over https (relative ones against the
//! repository), `<picture>`'s dark source, and GitHub alerts
//! (`> [!NOTE]`). What's left is drawn: headings, paragraphs with links and
//! inline code, lists, quotes and alerts, code blocks, tables, rules and
//! images (SVG badges too).
//!
//! Limits: inline code keeps the body size (a text run can't change its
//! size) and has no padding; images aren't animated (a GIF shows its first
//! frame); the text can't be selected.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, StrikethroughStyle,
    Styled, StyledText, UnderlineStyle, Window, canvas, div, img, prelude::*, px,
};
use tl::{Node, NodeHandle, Parser};

use crate::theme::{self, hex, white};

// ---- the parsed document --------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    /// inside an `<a>` (styled like a link, clickable with an href)
    pub link: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Text {
        text: String,
        style: Style,
        href: Option<String>,
    },
    Image {
        src: String,
        alt: String,
        href: Option<String>,
    },
    Break,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Item>),
    Para(Vec<Item>),
    /// Text outside a `<p>` (a tight list item, raw HTML): no margins.
    Plain(Vec<Item>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    /// A blockquote; GitHub alerts carry their title ("Note", "Tip", ...).
    Quote {
        alert: Option<&'static str>,
        blocks: Vec<Block>,
    },
    Code(String),
    /// Rows: (inside `<thead>`, cells).
    Table(Vec<(bool, Vec<Vec<Item>>)>),
    Rule,
    /// Where a top-level `<div>` starts or ends the document: the
    /// stylesheet's `> *:first-child { margin-top: 0 }` (and last-child's
    /// margin-bottom) zero the div's own margins, not its children's, which
    /// collapse through it, so its first heading keeps its 24px above.
    Edge,
}

/// What a README's relative links and images resolve against.
pub struct Base {
    pub links: String,
    pub images: String,
}

pub fn base_urls(repository: &str, branch: &str) -> Base {
    Base {
        links: format!("https://github.com/{repository}/blob/{branch}/"),
        images: format!("https://raw.githubusercontent.com/{repository}/{branch}/"),
    }
}

const REMOVED: [&str; 16] = [
    "script", "style", "iframe", "object", "embed", "svg", "math", "form", "input", "button",
    "textarea", "select", "template", "link", "meta", "base",
];

const ALERTS: [(&str, &str); 5] = [
    ("NOTE", "Note"),
    ("TIP", "Tip"),
    ("IMPORTANT", "Important"),
    ("WARNING", "Warning"),
    ("CAUTION", "Caution"),
];

/// The markdown as markdown-it would render it.
fn to_html(markdown: &str) -> String {
    use pulldown_cmark::{Options, Parser as Md, html};
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let mut out = String::new();
    html::push_html(&mut out, Md::new_ext(markdown, options));
    out
}

/// The markdown as HTML, read into blocks.
pub fn parse(markdown: &str, base: &Base) -> Vec<Block> {
    let html = to_html(markdown);
    let Ok(dom) = tl::parse(&html, tl::ParserOptions::default()) else {
        return vec![Block::Para(vec![text_item(
            markdown,
            Style::default(),
            None,
        )])];
    };
    let reader = Reader {
        parser: dom.parser(),
        base,
    };
    let mut out = Builder {
        top: true,
        ..Builder::default()
    };
    for handle in dom.children() {
        reader.block(*handle, &mut out);
    }
    let mut blocks = out.finish();
    // only the document's ends keep an edge
    let last = blocks.len().saturating_sub(1);
    let mut index = 0;
    blocks.retain(|b| {
        let keep = !matches!(b, Block::Edge) || index == 0 || index == last;
        index += 1;
        keep
    });
    blocks
}

fn text_item(text: &str, style: Style, href: Option<String>) -> Item {
    Item::Text {
        text: text.to_string(),
        style,
        href,
    }
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    pending: Vec<Item>,
    /// the document's own blocks (not a list item's)
    top: bool,
}

impl Builder {
    fn flush(&mut self) {
        let items = normalize(std::mem::take(&mut self.pending));
        if !items.is_empty() {
            self.blocks.push(Block::Plain(items));
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        self.blocks
    }
}

#[derive(Clone, Default)]
struct InlineState {
    style: Style,
    href: Option<String>,
    /// in an `<a>` or `<code>`: linkify leaves the text alone
    no_linkify: bool,
    /// `<picture>`'s dark source for its `<img>`
    picture_src: Option<String>,
}

struct Reader<'a> {
    parser: &'a Parser<'a>,
    base: &'a Base,
}

fn tag_name(tag: &tl::HTMLTag) -> String {
    tag.name().as_utf8_str().to_ascii_lowercase()
}

fn attr(tag: &tl::HTMLTag, name: &str) -> Option<String> {
    tag.attributes()
        .get(name)
        .flatten()
        .map(|v| decode_entities(&v.as_utf8_str()))
}

impl Reader<'_> {
    fn children(&self, handle: NodeHandle) -> Vec<NodeHandle> {
        match handle.get(self.parser) {
            Some(Node::Tag(tag)) => tag.children().top().iter().copied().collect(),
            _ => Vec::new(),
        }
    }

    /// One node where blocks may appear.
    fn block(&self, handle: NodeHandle, out: &mut Builder) {
        let Some(node) = handle.get(self.parser) else {
            return;
        };
        let tag = match node {
            Node::Raw(_) => {
                self.inline(handle, &InlineState::default(), &mut out.pending);
                return;
            }
            Node::Comment(_) => return,
            Node::Tag(tag) => tag,
        };
        let name = tag_name(tag);
        match name.as_str() {
            n if REMOVED.contains(&n) => {}
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                out.flush();
                let level = name.as_bytes()[1] - b'0';
                let items = self.inline_children(handle, &InlineState::default());
                out.blocks.push(Block::Heading(level, items));
            }
            "p" => {
                out.flush();
                let items = self.inline_children(handle, &InlineState::default());
                if !items.is_empty() {
                    out.blocks.push(Block::Para(items));
                }
            }
            "ul" | "ol" => {
                out.flush();
                let start = attr(tag, "start")
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(1);
                let mut items = Vec::new();
                for child in self.children(handle) {
                    match child.get(self.parser) {
                        Some(Node::Tag(li)) if tag_name(li) == "li" => {
                            let mut b = Builder::default();
                            for c in self.children(child) {
                                self.block(c, &mut b);
                            }
                            items.push(b.finish());
                        }
                        // anything else in a list (whitespace) is dropped
                        _ => {}
                    }
                }
                out.blocks.push(Block::List {
                    ordered: name == "ol",
                    start,
                    items,
                });
            }
            "blockquote" => {
                out.flush();
                out.blocks.push(self.quote(handle));
            }
            "pre" => {
                out.flush();
                let mut text = self.text_of(handle);
                if text.ends_with('\n') {
                    text.pop();
                }
                out.blocks.push(Block::Code(text));
            }
            "table" => {
                out.flush();
                let mut rows = Vec::new();
                self.table_rows(handle, false, &mut rows);
                if !rows.is_empty() {
                    out.blocks.push(Block::Table(rows));
                }
            }
            "hr" => {
                out.flush();
                out.blocks.push(Block::Rule);
            }
            "div" => {
                out.flush();
                if out.top && out.blocks.is_empty() {
                    out.blocks.push(Block::Edge);
                }
                for c in self.children(handle) {
                    self.block(c, out);
                }
                out.flush();
                if out.top {
                    out.blocks.push(Block::Edge);
                }
            }
            // inline elements (allowed or unwrapped) gather into a paragraph
            "a" | "b" | "strong" | "em" | "i" | "u" | "del" | "s" | "code" | "span" | "img"
            | "br" | "picture" => {
                self.inline(handle, &InlineState::default(), &mut out.pending);
            }
            // anything else is replaced by its children
            _ => {
                for c in self.children(handle) {
                    self.block(c, out);
                }
            }
        }
    }

    fn inline_children(&self, handle: NodeHandle, state: &InlineState) -> Vec<Item> {
        let mut items = Vec::new();
        for c in self.children(handle) {
            self.inline(c, state, &mut items);
        }
        normalize(items)
    }

    fn inline(&self, handle: NodeHandle, state: &InlineState, out: &mut Vec<Item>) {
        let Some(node) = handle.get(self.parser) else {
            return;
        };
        let tag = match node {
            Node::Raw(raw) => {
                let text = decode_entities(&raw.as_utf8_str());
                if state.no_linkify {
                    out.push(text_item(&text, state.style, state.href.clone()));
                } else {
                    for (piece, url) in linkify(&text) {
                        match url {
                            Some(url) => out.push(text_item(
                                &piece,
                                Style {
                                    link: true,
                                    ..state.style
                                },
                                https_url(&url, &self.base.links),
                            )),
                            None => out.push(text_item(&piece, state.style, state.href.clone())),
                        }
                    }
                }
                return;
            }
            Node::Comment(_) => return,
            Node::Tag(tag) => tag,
        };
        let name = tag_name(tag);
        let mut next = state.clone();
        next.picture_src = None;
        match name.as_str() {
            n if REMOVED.contains(&n) => return,
            "br" => {
                out.push(Item::Break);
                return;
            }
            "source" => return,
            "img" => {
                let src = state
                    .picture_src
                    .clone()
                    .or_else(|| attr(tag, "src").and_then(|s| https_url(&s, &self.base.images)));
                if let Some(src) = src {
                    out.push(Item::Image {
                        src,
                        alt: attr(tag, "alt").unwrap_or_default(),
                        href: state.href.clone(),
                    });
                }
                return;
            }
            "picture" => {
                // the dark color scheme's source replaces the image
                next.picture_src = self.children(handle).into_iter().find_map(|c| {
                    let Some(Node::Tag(source)) = c.get(self.parser) else {
                        return None;
                    };
                    (tag_name(source) == "source"
                        && attr(source, "media")
                            .is_some_and(|m| m.contains("prefers-color-scheme: dark")))
                    .then(|| attr(source, "srcset"))
                    .flatten()
                    .and_then(|s| https_url(&s, &self.base.images))
                });
            }
            "a" => {
                next.style.link = true;
                next.no_linkify = true;
                next.href = attr(tag, "href").and_then(|h| https_url(&h, &self.base.links));
            }
            "strong" | "b" => next.style.bold = true,
            "em" | "i" => next.style.italic = true,
            "u" => next.style.underline = true,
            "del" | "s" => next.style.strike = true,
            "code" => {
                next.style.code = true;
                next.no_linkify = true;
            }
            _ => {}
        }
        for c in self.children(handle) {
            self.inline(c, &next, out);
        }
    }

    /// GitHub alerts: `> [!NOTE]` as its first paragraph's first text.
    fn quote(&self, handle: NodeHandle) -> Block {
        let children = self.children(handle);
        let first_element = children
            .iter()
            .copied()
            .find(|c| matches!(c.get(self.parser), Some(Node::Tag(_))));
        let mut alert = None;
        if let Some(p) = first_element
            && let Some(Node::Tag(tag)) = p.get(self.parser)
            && tag_name(tag) == "p"
            && let Some(first) = self.children(p).first().copied()
            && let Some(Node::Raw(raw)) = first.get(self.parser)
            && let Some((kind, len)) = alert_marker(&decode_entities(&raw.as_utf8_str()))
        {
            alert = Some((p, kind, len));
        }
        let mut b = Builder::default();
        for c in children {
            match alert {
                Some((p, _, len)) if p == c => {
                    let mut items = Vec::new();
                    for (i, node) in self.children(p).into_iter().enumerate() {
                        if i == 0 {
                            let Some(Node::Raw(raw)) = node.get(self.parser) else {
                                continue;
                            };
                            let text = decode_entities(&raw.as_utf8_str());
                            let rest = text.get(len..).unwrap_or_default();
                            for (piece, url) in linkify(rest) {
                                let style = Style {
                                    link: url.is_some(),
                                    ..Style::default()
                                };
                                let href = url.and_then(|u| https_url(&u, &self.base.links));
                                items.push(text_item(&piece, style, href));
                            }
                        } else {
                            self.inline(node, &InlineState::default(), &mut items);
                        }
                    }
                    // the line break after the marker goes with it
                    while matches!(items.first(), Some(Item::Break))
                        || matches!(items.first(), Some(Item::Text { text, .. }) if text.trim().is_empty())
                    {
                        items.remove(0);
                    }
                    let items = normalize(items);
                    if !items.is_empty() {
                        b.blocks.push(Block::Para(items));
                    }
                }
                _ => self.block(c, &mut b),
            }
        }
        Block::Quote {
            alert: alert.map(|(_, kind, _)| kind),
            blocks: b.finish(),
        }
    }

    fn table_rows(&self, handle: NodeHandle, head: bool, rows: &mut Vec<(bool, Vec<Vec<Item>>)>) {
        for c in self.children(handle) {
            let Some(Node::Tag(tag)) = c.get(self.parser) else {
                continue;
            };
            match tag_name(tag).as_str() {
                "thead" => self.table_rows(c, true, rows),
                "tbody" | "tfoot" => self.table_rows(c, false, rows),
                "tr" => {
                    let mut cells = Vec::new();
                    for cell in self.children(c) {
                        if let Some(Node::Tag(t)) = cell.get(self.parser)
                            && matches!(tag_name(t).as_str(), "td" | "th")
                        {
                            cells.push(self.inline_children(cell, &InlineState::default()));
                        }
                    }
                    rows.push((head, cells));
                }
                _ => {}
            }
        }
    }

    fn text_of(&self, handle: NodeHandle) -> String {
        match handle.get(self.parser) {
            Some(Node::Raw(raw)) => decode_entities(&raw.as_utf8_str()),
            Some(Node::Tag(_)) => self
                .children(handle)
                .into_iter()
                .map(|c| self.text_of(c))
                .collect(),
            _ => String::new(),
        }
    }
}

/// `^\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*`, case
/// insensitive; the title and the marker's length.
fn alert_marker(text: &str) -> Option<(&'static str, usize)> {
    let lead = text.len() - text.trim_start().len();
    let rest = &text[lead..];
    let inner = rest.strip_prefix("[!")?;
    let close = inner.find(']')?;
    let kind = inner[..close].to_ascii_uppercase();
    let title = ALERTS.iter().find(|(k, _)| *k == kind)?.1;
    let after = &inner[close + 1..];
    let trailing = after.len() - after.trim_start().len();
    Some((title, lead + 2 + close + 1 + trailing))
}

/// HTML's white space: runs collapse to one space, a line's ends are
/// trimmed, empty texts go, neighbours with the same style join.
fn normalize(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut last_space = true;
    for item in items {
        match item {
            Item::Text { text, style, href } => {
                let mut collapsed = String::with_capacity(text.len());
                for ch in text.chars() {
                    if ch.is_whitespace() && ch != '\u{a0}' {
                        if !last_space {
                            collapsed.push(' ');
                            last_space = true;
                        }
                    } else {
                        collapsed.push(ch);
                        last_space = false;
                    }
                }
                if collapsed.is_empty() {
                    continue;
                }
                match out.last_mut() {
                    Some(Item::Text {
                        text: prev,
                        style: s,
                        href: h,
                    }) if *s == style && *h == href => prev.push_str(&collapsed),
                    _ => out.push(Item::Text {
                        text: collapsed,
                        style,
                        href,
                    }),
                }
            }
            Item::Break => {
                trim_end(&mut out);
                out.push(Item::Break);
                last_space = true;
            }
            image @ Item::Image { .. } => {
                out.push(image);
                last_space = false;
            }
        }
    }
    trim_end(&mut out);
    out
}

fn trim_end(items: &mut Vec<Item>) {
    while let Some(Item::Text { text, .. }) = items.last_mut() {
        let trimmed = text.trim_end_matches(' ').len();
        text.truncate(trimmed);
        if text.is_empty() {
            items.pop();
        } else {
            break;
        }
    }
}

/// linkify-it without fuzzy links: http(s) URLs in plain text, their
/// trailing punctuation (and an unbalanced ")") left out.
fn linkify(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|p| rest.find(p))
        .min()
    {
        // a scheme glued to a word (e.g. "xhttps://") isn't a link
        if start > 0
            && rest[..start]
                .chars()
                .last()
                .is_some_and(|c| c.is_alphanumeric())
        {
            let skip = start + 4;
            out.push((rest[..skip].to_string(), None));
            rest = &rest[skip..];
            continue;
        }
        let end = rest[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
            .map(|i| start + i)
            .unwrap_or(rest.len());
        let mut url = &rest[start..end];
        loop {
            let trimmed = url.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
            let trimmed = if trimmed.ends_with(')')
                && trimmed.matches('(').count() < trimmed.matches(')').count()
            {
                &trimmed[..trimmed.len() - 1]
            } else {
                trimmed
            };
            if trimmed.len() == url.len() {
                break;
            }
            url = trimmed;
        }
        let scheme_len = if url.starts_with("https://") { 8 } else { 7 };
        if url.len() <= scheme_len {
            out.push((rest[..start + scheme_len].to_string(), None));
            rest = &rest[start + scheme_len..];
            continue;
        }
        if start > 0 {
            out.push((rest[..start].to_string(), None));
        }
        out.push((url.to_string(), Some(url.to_string())));
        rest = &rest[start + url.len()..];
    }
    if !rest.is_empty() || out.is_empty() {
        out.push((rest.to_string(), None));
    }
    out
}

/// `value` against `base`, https only (a "#" anchor has no link).
pub fn https_url(value: &str, base: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.starts_with('#') {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Some(value.to_string());
    }
    if lower.contains("://") || lower.starts_with("data:") || lower.starts_with("javascript:") {
        return None;
    }
    if lower.starts_with("mailto:") {
        return None;
    }
    if let Some(rest) = value.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let origin_end = base
        .find("://")
        .and_then(|i| base[i + 3..].find('/').map(|j| i + 3 + j))
        .unwrap_or(base.len());
    if let Some(rest) = value.strip_prefix('/') {
        return Some(format!("{}/{rest}", &base[..origin_end]));
    }
    // a relative path: against the base's folder, "./" and "../" resolved
    let mut parts: Vec<&str> = base[origin_end..]
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    if !base.ends_with('/') {
        parts.pop();
    }
    let segments: Vec<&str> = value.split('/').collect();
    for (i, segment) in segments.iter().enumerate() {
        match *segment {
            "." => {}
            "" if i + 1 < segments.len() => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    Some(format!("{}/{}", &base[..origin_end], parts.join("/")))
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest[1..].find(';').map(|e| e + 1).filter(|e| *e <= 12) else {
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
            "nbsp" => Some('\u{a0}'),
            "copy" => Some('©'),
            "reg" => Some('®'),
            "trade" => Some('™'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "middot" => Some('·'),
            "bull" => Some('•'),
            "rarr" => Some('→'),
            "larr" => Some('←'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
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

/// Every image the blocks show (their URLs, once each).
pub fn image_urls(blocks: &[Block]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for src in image_sources(blocks) {
        if !out.contains(&src) {
            out.push(src);
        }
    }
    out
}

/// Every picture's source in document order, once per time it is shown.
pub fn image_sources(blocks: &[Block]) -> Vec<String> {
    fn items(list: &[Item], out: &mut Vec<String>) {
        for item in list {
            if let Item::Image { src, .. } = item {
                out.push(src.clone());
            }
        }
    }
    fn walk(blocks: &[Block], out: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Heading(_, i) | Block::Para(i) | Block::Plain(i) => items(i, out),
                Block::List { items: lis, .. } => lis.iter().for_each(|b| walk(b, out)),
                Block::Quote { blocks, .. } => walk(blocks, out),
                Block::Table(rows) => rows
                    .iter()
                    .for_each(|(_, cells)| cells.iter().for_each(|c| items(c, out))),
                Block::Code(_) | Block::Rule | Block::Edge => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

// ---- images ---------------------------------------------------------------------

/// A loaded README image and its natural size (CSS px = image px).
#[derive(Clone)]
pub enum Loaded {
    Raster(Arc<RenderImage>, f32, f32),
    Svg(Arc<gpui::Image>, f32, f32),
}

impl Loaded {
    fn size(&self) -> (f32, f32) {
        match self {
            Loaded::Raster(_, w, h) | Loaded::Svg(_, w, h) => (*w, *h),
        }
    }
}

/// The image at `url` through the media cache: an SVG (shields.io badges)
/// is drawn by GPUI at its own size, anything else decoded (at most 1600px
/// wide). Nothing is called when it can't be read.
pub fn load_image(url: String, done: impl FnOnce(Loaded, &mut App) + Send + 'static) {
    try_load_image(url, move |loaded, cx| {
        if let Some(loaded) = loaded {
            done(loaded, cx);
        }
    });
}

/// [`load_image`], also called (with `None`) when the image can't be read.
pub fn try_load_image(url: String, done: impl FnOnce(Option<Loaded>, &mut App) + Send + 'static) {
    crate::app::loader().run(move |http| {
        let loaded = read_image(http, &url);
        crate::ui_thread::invoke(move |cx| done(loaded, cx));
    });
}

fn read_image(http: &reqwest::blocking::Client, url: &str) -> Option<Loaded> {
    let source: hydra_media::images::Source = url.to_string().into();
    let Some(bytes) = hydra_media::images::fetch(http, &source) else {
        log::warn!(target: "renderer", "readme image: failed to load {url}");
        return None;
    };
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_ascii_lowercase();
    // A raster picture by its signature first: a PNG can carry an SVG
    // in its first bytes (SpartanPort's monogram has a C2PA manifest
    // with its icon), which isn't the picture.
    let raster = image::guess_format(&bytes).is_ok();
    let loaded = if !raster && head.contains("<svg") {
        let options = resvg::usvg::Options::default();
        let tree = resvg::usvg::Tree::from_data(&bytes, &options).ok()?;
        let size = tree.size();
        Loaded::Svg(
            Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Svg, bytes)),
            size.width(),
            size.height(),
        )
    } else {
        let image = hydra_media::images::open_bytes(&bytes)?;
        let (w, h) = (image.width() as f32, image.height() as f32);
        let image = if image.width() > 1600 {
            hydra_anim::resize::resize(
                &image,
                1600,
                u32::MAX,
                image::imageops::FilterType::CatmullRom,
            )
        } else {
            image
        };
        Loaded::Raster(crate::images::render_image(image.to_rgba8()), w, h)
    };
    Some(loaded)
}

// ---- drawing --------------------------------------------------------------------

/// The platform's monospace font.
fn mono() -> &'static str {
    theme::monospace()
}

/// $markdown-border
fn border() -> gpui::Rgba {
    white(0.12)
}

/// How a document's text looks: a README's (GitHub's markdown styles) or
/// a release's (the site's changelog page).
#[derive(Clone, Copy)]
pub struct Look {
    pub text_size: f32,
    /// Text outside a `<p>` (tight list items, raw HTML).
    pub line_height: f32,
    /// A `<p>`'s lines.
    pub para_line_height: f32,
    /// h1 to h6.
    pub heading_sizes: [f32; 6],
    pub heading_weight: FontWeight,
    /// A heading's margins (top, bottom).
    pub heading_margins: (f32, f32),
    /// h1 and h2 have a rule under them.
    pub heading_rule: bool,
}

impl Look {
    /// GitHub's README styles.
    pub const README: Look = Look {
        text_size: 16.,
        line_height: 24.,
        para_line_height: 20.,
        heading_sizes: [32., 24., 20., 16., 14., 13.6],
        heading_weight: FontWeight::SEMIBOLD,
        heading_margins: (24., 16.),
        heading_rule: true,
    };
}

/// The block's own margins (top, bottom).
fn margins(block: &Block, look: &Look) -> (f32, f32) {
    match block {
        Block::Heading(..) => look.heading_margins,
        Block::Rule => (24., 24.),
        Block::Plain(_) | Block::Edge => (0., 0.),
        _ => (0., 16.),
    }
}

struct Ctx<'a> {
    images: &'a HashMap<String, Loaded>,
    /// The caller's own elements for images, by source: one per time the
    /// source is shown, in document order ([`image_sources`]).
    media: Option<&'a mut HashMap<String, Vec<AnyElement>>>,
    width: f32,
    look: Look,
    prefix: SharedString,
    next_id: usize,
}

impl Ctx<'_> {
    fn id(&mut self, kind: &str) -> gpui::ElementId {
        self.next_id += 1;
        gpui::ElementId::NamedInteger(
            format!("{}-{kind}", self.prefix).into(),
            self.next_id as u64,
        )
    }
}

/// The document `width` px wide; `prefix` keeps its element ids apart.
pub fn render(
    blocks: &[Block],
    width: f32,
    images: &HashMap<String, Loaded>,
    prefix: &str,
    window: &mut Window,
) -> AnyElement {
    render_with(blocks, width, images, None, Look::README, prefix, window)
}

const CULLED_BLOCK_IDS: usize = 100_000;

pub struct Cull {
    pub heights: Rc<RefCell<Vec<f32>>>,
    pub visible: (f32, f32),
}

pub fn render_culled(
    blocks: &[Block],
    width: f32,
    images: &HashMap<String, Loaded>,
    prefix: &str,
    cull: &Cull,
    window: &mut Window,
) -> AnyElement {
    let look = Look::README;
    let mut ctx = Ctx {
        images,
        media: None,
        width,
        look,
        prefix: prefix.to_string().into(),
        next_id: 0,
    };
    let known: Vec<f32> = {
        let mut heights = cull.heights.borrow_mut();
        if heights.len() != blocks.len() {
            *heights = vec![f32::NAN; blocks.len()];
        }
        heights.clone()
    };
    let mut col = div().flex().flex_col().min_w_0();
    let mut prev_bottom: Option<f32> = None;
    let mut y = 0.;
    for (i, block) in blocks.iter().enumerate() {
        ctx.next_id = i * CULLED_BLOCK_IDS;
        let (top, bottom) = margins(block, &ctx.look);
        if let Some(prev) = prev_bottom {
            let gap = prev.max(top);
            col = col.child(div().flex_none().h(px(gap)));
            y += gap;
        }
        let height = known[i];
        let hidden = height.is_finite() && (y + height < cull.visible.0 || y > cull.visible.1);
        if hidden {
            col = col.child(div().flex_none().h(px(height)));
        } else {
            let heights = cull.heights.clone();
            col = col.child(
                div()
                    .relative()
                    .child(render_block(block, width, &mut ctx, window))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(slot) = heights.borrow_mut().get_mut(i) {
                                    *slot = f32::from(bounds.size.height);
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            );
        }
        if height.is_finite() {
            y += height;
        }
        prev_bottom = Some(bottom);
    }
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .text_size(px(look.text_size))
        .line_height(px(look.line_height))
        .text_color(hex(theme::BODY))
        .child(col)
        .into_any_element()
}

/// [`render`] in `look`; an image whose source is in `media` is drawn as
/// the next of its elements instead (a release's videos and zoomable
/// pictures).
pub fn render_with(
    blocks: &[Block],
    width: f32,
    images: &HashMap<String, Loaded>,
    media: Option<&mut HashMap<String, Vec<AnyElement>>>,
    look: Look,
    prefix: &str,
    window: &mut Window,
) -> AnyElement {
    let mut ctx = Ctx {
        images,
        media,
        width,
        look,
        prefix: prefix.to_string().into(),
        next_id: 0,
    };
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .text_size(px(look.text_size))
        .line_height(px(look.line_height))
        .text_color(hex(theme::BODY))
        .child(stack(blocks, width, &mut ctx, window))
        .into_any_element()
}

/// Blocks one under the other, their margins collapsed like CSS (none
/// before the first or after the last).
fn stack(blocks: &[Block], width: f32, ctx: &mut Ctx, window: &mut Window) -> AnyElement {
    let mut col = div().flex().flex_col().min_w_0();
    let mut prev_bottom: Option<f32> = None;
    for block in blocks {
        let (top, bottom) = margins(block, &ctx.look);
        if let Some(prev) = prev_bottom {
            col = col.child(div().flex_none().h(px(prev.max(top))));
        }
        col = col.child(render_block(block, width, ctx, window));
        prev_bottom = Some(bottom);
    }
    col.into_any_element()
}

fn render_block(block: &Block, width: f32, ctx: &mut Ctx, window: &mut Window) -> AnyElement {
    match block {
        Block::Heading(level, items) => {
            let size = ctx.look.heading_sizes[usize::from((*level).clamp(1, 6)) - 1];
            let color = if *level == 6 {
                hex(theme::SUBTLE)
            } else {
                hex(theme::MUTED)
            };
            // the weight is the heading's; only b / strong turn muted
            div()
                .text_size(px(size))
                .line_height(px(size * 1.25))
                .font_weight(ctx.look.heading_weight)
                .text_color(color)
                .when(*level <= 2 && ctx.look.heading_rule, |d| {
                    d.pb(px(size * 0.3)).border_b_1().border_color(border())
                })
                .child(inline(items, Style::default(), width, ctx))
                .into_any_element()
        }
        // a <p> has the look's paragraph lines (a README's 20px, not the
        // markdown's 1.5; in quotes and loose list items too); text outside
        // a <p> (tight list items, raw HTML) keeps the look's 24px
        Block::Para(items) => {
            let line = ctx.look.para_line_height;
            div()
                .line_height(px(line))
                .child(inline_lines(items, Style::default(), width, line, ctx))
                .into_any_element()
        }
        Block::Plain(items) => inline(items, Style::default(), width, ctx),
        Block::List {
            ordered,
            start,
            items,
        } => list(*ordered, *start, items, 0, width, ctx, window),
        Block::Quote { alert, blocks } => {
            let content = stack(blocks, (width - 36.).max(0.), ctx, window);
            div()
                .border_l(px(4.))
                .px(px(16.))
                .when(alert.is_none(), |d| {
                    d.border_color(border()).text_color(hex(theme::SUBTLE))
                })
                .when_some(*alert, |d, title| {
                    d.py(px(8.)).border_color(white(0.3)).child(
                        div()
                            .mb(px(8.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                })
                .child(content)
                .into_any_element()
        }
        Block::Code(code) => div()
            .w_full()
            .p(px(16.))
            .rounded(px(6.))
            .bg(white(0.06))
            .font_family(mono())
            .text_size(px(13.6))
            .line_height(px(13.6 * 1.45))
            // tab-size: 8
            .child(SharedString::from(code.replace('\t', "        ")))
            .into_any_element(),
        Block::Table(rows) => table(rows, width, ctx, window),
        Block::Rule => div().w_full().h(px(4.)).bg(border()).into_any_element(),
        Block::Edge => div().into_any_element(),
    }
}

/// A list `depth` lists deep: 2em of indent, the marker in it.
fn list(
    ordered: bool,
    start: u64,
    items: &[Vec<Block>],
    depth: usize,
    width: f32,
    ctx: &mut Ctx,
    window: &mut Window,
) -> AnyElement {
    let inner = (width - 32.).max(0.);
    let mut col = div().flex().flex_col().gap(px(4.));
    for (i, blocks) in items.iter().enumerate() {
        let marker: AnyElement = if ordered {
            div()
                .w(px(32.))
                .pr(px(6.))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .child(format!("{}.", start + i as u64))
                .into_any_element()
        } else {
            // disc, circle, square as the lists nest
            let dot = div().size(px(6.)).flex_none();
            let dot = match depth {
                0 => dot.rounded_full().bg(hex(theme::BODY)),
                1 => dot.rounded_full().border_1().border_color(hex(theme::BODY)),
                _ => dot.bg(hex(theme::BODY)),
            };
            div()
                .w(px(32.))
                .pr(px(10.))
                .pt(px(9.))
                .flex()
                .justify_end()
                .child(dot)
                .into_any_element()
        };
        let mut body = div().flex().flex_col().flex_1().min_w_0();
        let mut prev_bottom: Option<f32> = None;
        for block in blocks {
            let (top, bottom) = margins(block, &ctx.look);
            // nested lists have no margins
            let (top, bottom) = if matches!(block, Block::List { .. }) {
                (0., 0.)
            } else {
                (top, bottom)
            };
            if let Some(prev) = prev_bottom {
                body = body.child(div().flex_none().h(px(prev.max(top))));
            }
            body = body.child(match block {
                Block::List {
                    ordered,
                    start,
                    items,
                } => list(*ordered, *start, items, depth + 1, inner, ctx, window),
                other => render_block(other, inner, ctx, window),
            });
            prev_bottom = Some(bottom);
        }
        col = col.child(div().flex().child(marker).child(body));
    }
    col.into_any_element()
}

/// The text runs of a stretch of text items.
fn runs(
    items: &[&Item],
    base: Style,
) -> (
    String,
    Vec<(Range<usize>, HighlightStyle)>,
    Vec<(Range<usize>, SharedString)>,
    Vec<(Range<usize>, String)>,
) {
    let mut text = String::new();
    let mut highlights = Vec::new();
    let mut fonts = Vec::new();
    let mut links = Vec::new();
    for item in items {
        match item {
            Item::Text {
                text: t,
                style,
                href,
            } => {
                let start = text.len();
                text.push_str(t);
                let range = start..text.len();
                let bold = style.bold || base.bold;
                let mut h = HighlightStyle::default();
                if bold {
                    h.font_weight = Some(FontWeight::SEMIBOLD);
                    h.color = Some(theme::hsla(hex(theme::MUTED)));
                }
                if style.link {
                    let color = theme::hsla(hex(theme::MUTED));
                    h.color = Some(color);
                    h.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: Some(color),
                        wavy: false,
                    });
                }
                if style.italic {
                    h.font_style = Some(FontStyle::Italic);
                }
                if style.underline && !style.link {
                    h.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    });
                }
                if style.strike {
                    h.strikethrough = Some(StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    });
                }
                if style.code {
                    h.background_color = Some(theme::hsla(white(0.06)));
                    fonts.push((range.clone(), SharedString::from(mono())));
                }
                if h != HighlightStyle::default() {
                    highlights.push((range.clone(), h));
                }
                if let Some(href) = href {
                    links.push((range, href.clone()));
                }
            }
            Item::Break => text.push('\n'),
            Item::Image { .. } => {}
        }
    }
    (text, highlights, fonts, links)
}

fn text_element(items: &[&Item], base: Style, ctx: &mut Ctx) -> AnyElement {
    let (text, highlights, fonts, links) = runs(items, base);
    let styled = StyledText::new(SharedString::from(text))
        .with_highlights(highlights)
        .with_font_family_overrides(fonts);
    if links.is_empty() {
        return styled.into_any_element();
    }
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    gpui::InteractiveText::new(ctx.id("text"), styled)
        .on_click(ranges, move |index, _, _| {
            if let Some(url) = urls.get(index) {
                crate::services::checkout::open_external(url);
            }
        })
        .into_any_element()
}

fn image_element(item: &Item, width: f32, ctx: &mut Ctx) -> AnyElement {
    let Item::Image { src, href, .. } = item else {
        return div().into_any_element();
    };
    if let Some(own) = ctx
        .media
        .as_mut()
        .and_then(|m| m.get_mut(src))
        .filter(|list| !list.is_empty())
        .map(|list| list.remove(0))
    {
        return own;
    }
    let Some(loaded) = ctx.images.get(src) else {
        return div().into_any_element();
    };
    let (natural_w, natural_h) = loaded.size();
    let w = natural_w.min(width).max(1.);
    let h = w * natural_h / natural_w.max(1.);
    let picture = match loaded {
        Loaded::Raster(image, ..) => img(image.clone()).w(px(w)).h(px(h)).into_any_element(),
        Loaded::Svg(image, ..) => img(image.clone()).w(px(w)).h(px(h)).into_any_element(),
    };
    let mut wrap = div().id(ctx.id("img")).flex_none().child(picture);
    if let Some(href) = href.clone() {
        wrap = wrap
            .cursor_pointer()
            .on_click(move |_, _, _| crate::services::checkout::open_external(&href));
    }
    wrap.into_any_element()
}

/// A paragraph (or heading, or cell): one wrapped text, or with images, a
/// wrapping row of text pieces and pictures (`vertical-align: middle`).
fn inline(items: &[Item], base: Style, width: f32, ctx: &mut Ctx) -> AnyElement {
    inline_lines(items, base, width, 24., ctx)
}

/// `inline` in text of `line_height` px lines (an empty line keeps that
/// height).
fn inline_lines(
    items: &[Item],
    base: Style,
    width: f32,
    line_height: f32,
    ctx: &mut Ctx,
) -> AnyElement {
    if !items.iter().any(|i| matches!(i, Item::Image { .. })) {
        let refs: Vec<&Item> = items.iter().collect();
        return div()
            .min_w_0()
            .child(text_element(&refs, base, ctx))
            .into_any_element();
    }
    let mut lines = div().flex().flex_col().min_w_0();
    for line in items.split(|i| matches!(i, Item::Break)) {
        let mut row = div().flex().flex_wrap().items_center().min_w_0();
        let mut texts: Vec<&Item> = Vec::new();
        for item in line {
            if matches!(item, Item::Image { .. }) {
                if !texts.is_empty() {
                    row = row.child(text_element(&std::mem::take(&mut texts), base, ctx));
                }
                row = row.child(image_element(item, width, ctx));
            } else {
                texts.push(item);
            }
        }
        if !texts.is_empty() {
            row = row.child(text_element(&texts, base, ctx));
        }
        // an empty line keeps its height, like a <br><br>
        lines = lines.child(row.min_h(px(line_height)));
    }
    lines.into_any_element()
}

/// The table at its columns' content widths (scaled down to fit), cells
/// 8px 12px with 1px borders, even body rows tinted.
fn table(
    rows: &[(bool, Vec<Vec<Item>>)],
    width: f32,
    ctx: &mut Ctx,
    window: &mut Window,
) -> AnyElement {
    let columns = rows.iter().map(|(_, c)| c.len()).max().unwrap_or(0);
    if columns == 0 {
        return div().into_any_element();
    }
    // CSS's automatic table layout: each column's max-content width (its
    // longest line) and min-content width (its longest word), measured at
    // 16px; a table too wide gives every column its minimum plus a share
    // of what's left
    let measure = |text: &str, head: bool, window: &mut Window| -> f32 {
        if text.is_empty() {
            return 0.;
        }
        let mut run = window.text_style().to_run(text.len());
        if head {
            run.font.weight = FontWeight::SEMIBOLD;
        }
        let shaped =
            window
                .text_system()
                .shape_line(SharedString::from(text.to_string()), px(16.), &[run]);
        f32::from(shaped.width)
    };
    let mut max_w = vec![0f32; columns];
    let mut min_w = vec![0f32; columns];
    for (head, cells) in rows {
        for (i, cell) in cells.iter().enumerate() {
            let refs: Vec<&Item> = cell.iter().collect();
            let (text, ..) = runs(&refs, Style::default());
            let images: Vec<f32> = cell
                .iter()
                .filter_map(|it| match it {
                    Item::Image { src, .. } => ctx.images.get(src).map(|l| l.size().0),
                    _ => None,
                })
                .collect();
            let line = text
                .lines()
                .map(|l| measure(l, *head, window))
                .fold(0f32, f32::max);
            let word = text
                .split_whitespace()
                .map(|w| measure(w, *head, window))
                .fold(0f32, f32::max);
            let fixed = cell
                .iter()
                .filter_map(|it| match it {
                    Item::Image { src, .. }
                        if ctx.media.as_ref().is_some_and(|m| m.contains_key(src)) =>
                    {
                        ctx.images.get(src).map(|l| l.size().0.min(ctx.width))
                    }
                    _ => None,
                })
                .fold(0f32, f32::max);
            let pad = 24. + 1.;
            max_w[i] = max_w[i].max((line + images.iter().sum::<f32>() + pad).ceil());
            min_w[i] = min_w[i].max((word.max(fixed) + pad).ceil());
        }
    }
    let available = width - 1.;
    let (sum_max, sum_min) = (max_w.iter().sum::<f32>(), min_w.iter().sum::<f32>());
    let widths: Vec<f32> = if sum_max <= available {
        max_w
    } else if sum_min >= available {
        min_w
    } else {
        let k = (available - sum_min) / (sum_max - sum_min).max(1.);
        min_w
            .iter()
            .zip(&max_w)
            .map(|(lo, hi)| (lo + (hi - lo) * k).floor())
            .collect()
    };
    let mut body_index = 0usize;
    let mut table = div()
        .flex()
        .flex_col()
        .border_t_1()
        .border_l_1()
        .border_color(border());
    for (head, cells) in rows {
        let even = !head && {
            body_index += 1;
            body_index % 2 == 0
        };
        let mut row = div().flex().when(even, |d| d.bg(white(0.03)));
        for (i, w) in widths.iter().enumerate() {
            let content = cells
                .get(i)
                .map(|cell| inline(cell, Style::default(), (w - 25.).max(0.), ctx));
            row = row.child(
                div()
                    .w(px(*w))
                    .flex_none()
                    .py(px(8.))
                    .px(px(12.))
                    .border_r_1()
                    .border_b_1()
                    .border_color(border())
                    .when(*head, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .children(content),
            );
        }
        table = table.child(row);
    }
    div().flex().child(table).into_any_element()
}
