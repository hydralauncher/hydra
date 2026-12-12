//! The screenshot comments' rich text, laid out as a browser lays out the
//! sanitized comment HTML under each window's stylesheet, which the review
//! markdown bridge can't (it has no margins, quotes, code or numbered
//! markers):
//!
//! - the main window's rich text: 14px text at 1.5, `p` 20px lines `margin: 0 0 4px` (none on the last
//!   child, at least 1em when empty); `h1`–`h6` the browser's sizes (2,
//!   1.5, 1.17, 1, .83, .67em) bold without margins; `ul` / `ol` `margin: 0
//!   0 4px; padding-left: 20px` with circle / "1." markers; `blockquote` the
//!   browser's `margin: 1em 40px`; `pre` monospace with its spaces, `margin:
//!   1em 0`; `code` monospace; `hr` `margin: .5em 0` and a 1px inset border.
//! - Big Picture's comment body: 16px Space Grotesk at 1.5 (paragraphs 24px
//!   lines, 4px apart); lists in the same 20px indent, `ul` without
//!   markers, `ol` numbered; `blockquote` `margin: 0 0 4px`, 12px in past a
//!   2px `bp::secondary_border()` line, in `bp::text_secondary()`; `pre` and
//!   `code` 13px monospace, `pre` wrapping (`pre-wrap`) `margin: 0 0 4px`.
//! - Both: `strong` / `b` bold, `em` / `i` italic, `u` underline, `s` struck
//!   through, `br` a line break.
//!
//! Sibling margins collapse to the larger one, a container's margins merge
//! with its first and last child's, and the root keeps them (it is its own
//! formatting context).

use std::ops::Range;

use gpui::prelude::FluentBuilder;

use gpui::{
    AnyElement, FontStyle, FontWeight, Hsla, IntoElement, ParentElement, SharedString,
    StrikethroughStyle, Styled, StyledText, TextRun, UnderlineStyle, Window, div, px,
};
use tl::{Node, NodeHandle, Parser};

use crate::theme::{self, hex};

/// One app's stylesheet for the comment body.
#[derive(Clone, Copy)]
pub(crate) struct Profile {
    /// The body's font size; its line height is 1.5 of it.
    size: f32,
    /// A paragraph's line height.
    p_line: f32,
    /// The body's font family (`None`: the window's).
    family: Option<&'static str>,
    color: Hsla,
    /// `ul` items get a circle marker.
    ul_markers: bool,
    /// The quote: its margins (top, bottom), its indent, and Big Picture's
    /// left line and color.
    quote_margins: (f32, f32),
    quote_indent: f32,
    quote_line: Option<Hsla>,
    quote_color: Hsla,
    /// `pre` / `code`: the size and the pre's line, margins and wrapping.
    mono_size: f32,
    pre_line: f32,
    pre_margins: (f32, f32),
    pre_wrap: bool,
}

impl Profile {
    /// The rich text in the main window.
    pub(crate) fn main_window() -> Profile {
        let color = theme::hsla(hex(theme::MUTED));
        Profile {
            size: 14.0,
            p_line: 20.0,
            family: None,
            color,
            ul_markers: true,
            quote_margins: (14.0, 14.0),
            quote_indent: 40.0,
            quote_line: None,
            quote_color: color,
            mono_size: 14.0,
            pre_line: 21.0,
            pre_margins: (14.0, 14.0),
            pre_wrap: false,
        }
    }

    /// Big Picture's comment body.
    pub(crate) fn big_picture() -> Profile {
        use crate::big_picture::theme as bp;
        Profile {
            size: 16.0,
            p_line: 24.0,
            family: Some(bp::FONT),
            color: theme::hsla(bp::text()),
            ul_markers: false,
            quote_margins: (0.0, 4.0),
            quote_indent: 14.0,
            quote_line: Some(theme::hsla(bp::secondary_border())),
            quote_color: theme::hsla(bp::text_secondary()),
            mono_size: 13.0,
            pre_line: 19.5,
            pre_margins: (0.0, 4.0),
            pre_wrap: true,
        }
    }

    fn line(&self) -> f32 {
        self.size * 1.5
    }
}

const LIST_INDENT: f32 = 20.0;

#[derive(Clone, Copy, Default, PartialEq)]
struct Marks {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    code: bool,
}

#[derive(Default)]
struct Inline {
    text: String,
    spans: Vec<(Range<usize>, Marks)>,
}

impl Inline {
    fn push(&mut self, text: &str, marks: Marks) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        match self.spans.last_mut() {
            Some((range, last)) if *last == marks && range.end == start => {
                range.end = self.text.len();
            }
            _ => self.spans.push((start..self.text.len(), marks)),
        }
    }
}

#[derive(Clone, Copy)]
enum Marker {
    Circle,
    Number(usize),
}

enum Kind {
    Text {
        inline: Inline,
        size: f32,
        line: f32,
        bold: bool,
        /// `min-height: 1em` on an empty paragraph
        min_h: f32,
        /// a `pre`: monospace, its spaces kept
        pre: bool,
    },
    Hr,
}

struct Row {
    indent: f32,
    mt: f32,
    mb: f32,
    marker: Option<Marker>,
    /// The enclosing quotes' left edges (Big Picture draws a line there).
    quotes: Vec<f32>,
    /// Inside a quote: its color.
    quoted: bool,
    kind: Kind,
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest[1..].find(';').map(|e| e + 1).filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(ch) => {
                out.push(ch);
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

fn tag_name(handle: NodeHandle, parser: &Parser) -> Option<String> {
    match handle.get(parser)? {
        Node::Tag(tag) => Some(tag.name().as_utf8_str().to_ascii_lowercase()),
        _ => None,
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "pre"
            | "blockquote"
            | "ul"
            | "ol"
            | "li"
            | "hr"
    )
}

/// The inline content under `handle` (text, marks, `br`).
fn walk_inline(handle: NodeHandle, parser: &Parser, marks: Marks, pre: bool, out: &mut Inline) {
    let Some(node) = handle.get(parser) else {
        return;
    };
    match node {
        Node::Raw(bytes) => {
            let text = decode(&bytes.as_utf8_str());
            if pre {
                out.push(&text, marks);
            } else {
                // white-space: normal collapses every run of spaces and
                // line ends to one space
                let mut collapsed = String::with_capacity(text.len());
                let mut space = false;
                for ch in text.chars() {
                    if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                        space = true;
                    } else {
                        if space {
                            collapsed.push(' ');
                            space = false;
                        }
                        collapsed.push(ch);
                    }
                }
                if space {
                    collapsed.push(' ');
                }
                if out.text.ends_with([' ', '\n']) || out.text.is_empty() {
                    let trimmed = collapsed.trim_start_matches(' ');
                    out.push(trimmed, marks);
                } else {
                    out.push(&collapsed, marks);
                }
            }
        }
        Node::Tag(tag) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            if name == "br" {
                while out.text.ends_with(' ') {
                    out.text.pop();
                    if let Some((range, _)) = out.spans.last_mut() {
                        range.end = out.text.len();
                    }
                }
                out.push("\n", marks);
                return;
            }
            let marks = match name.as_str() {
                "strong" | "b" => Marks {
                    bold: true,
                    ..marks
                },
                "em" | "i" => Marks {
                    italic: true,
                    ..marks
                },
                "u" => Marks {
                    underline: true,
                    ..marks
                },
                "s" => Marks {
                    strike: true,
                    ..marks
                },
                "code" => Marks {
                    code: true,
                    ..marks
                },
                _ => marks,
            };
            for child in tag.children().top().iter() {
                walk_inline(*child, parser, marks, pre, out);
            }
        }
        Node::Comment(_) => {}
    }
}

/// A line's text without the spaces a browser drops at its ends.
fn trimmed(mut inline: Inline) -> Inline {
    let end = inline.text.trim_end_matches(' ').len();
    inline.text.truncate(end);
    inline.spans.retain_mut(|(range, _)| {
        range.end = range.end.min(end);
        range.start < range.end
    });
    inline
}

struct Ctx {
    indent: f32,
    /// The marker the next row takes (a list item's first line).
    marker: Option<Marker>,
    /// A line box's height for text directly in this container.
    line: f32,
    quotes: Vec<f32>,
}

impl Ctx {
    fn row(&mut self, mt: f32, mb: f32, kind: Kind) -> Row {
        Row {
            indent: self.indent,
            mt,
            mb,
            marker: self.marker.take(),
            quoted: !self.quotes.is_empty(),
            quotes: self.quotes.clone(),
            kind,
        }
    }

    fn text_row(&mut self, inline: Inline, size: f32, line: f32, bold: bool, mb: f32) -> Row {
        self.row(
            0.0,
            mb,
            Kind::Text {
                inline: trimmed(inline),
                size,
                line,
                bold,
                min_h: 0.0,
                pre: false,
            },
        )
    }
}

fn inline_of(kids: &[NodeHandle], parser: &Parser, marks: Marks, pre: bool) -> Inline {
    let mut inline = Inline::default();
    for k in kids {
        walk_inline(*k, parser, marks, pre, &mut inline);
    }
    inline
}

/// The rows of a container's children.
fn walk_blocks(
    children: &[NodeHandle],
    parser: &Parser,
    profile: &Profile,
    ctx: &mut Ctx,
    rows: &mut Vec<Row>,
) {
    let last_element = children
        .iter()
        .rposition(|c| tag_name(*c, parser).is_some());
    let mut anonymous = Inline::default();
    let flush = |anonymous: &mut Inline, ctx: &mut Ctx, rows: &mut Vec<Row>| {
        let inline = std::mem::take(anonymous);
        if !inline.text.trim().is_empty() {
            let line = ctx.line;
            rows.push(ctx.text_row(inline, profile.size, line, false, 0.0));
        }
    };
    for (index, child) in children.iter().enumerate() {
        let name = tag_name(*child, parser);
        let Some(name) = name.filter(|n| is_block(n)) else {
            walk_inline(*child, parser, Marks::default(), false, &mut anonymous);
            continue;
        };
        flush(&mut anonymous, ctx, rows);
        let Some(Node::Tag(tag)) = child.get(parser) else {
            continue;
        };
        let last = Some(index) == last_element;
        let kids = tag.children();
        let kids = kids.top().as_slice();
        match name.as_str() {
            "p" => {
                let inline = inline_of(kids, parser, Marks::default(), false);
                let mb = if last { 0.0 } else { 4.0 };
                let mut row = ctx.text_row(inline, profile.size, profile.p_line, false, mb);
                if let Kind::Text { inline, min_h, .. } = &mut row.kind
                    && inline.text.is_empty()
                {
                    *min_h = profile.size;
                }
                rows.push(row);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let size = profile.size
                    * match name.as_str() {
                        "h1" => 2.0,
                        "h2" => 1.5,
                        "h3" => 1.17,
                        "h4" => 1.0,
                        "h5" => 0.83,
                        _ => 0.67,
                    };
                let inline = inline_of(kids, parser, Marks::default(), false);
                rows.push(ctx.text_row(inline, size, size * 1.5, true, 0.0));
            }
            "pre" => {
                let mut inline = inline_of(
                    kids,
                    parser,
                    Marks {
                        code: true,
                        ..Marks::default()
                    },
                    true,
                );
                // the line end right after <pre> is dropped, as the HTML
                // parser does, and a last one makes no line
                if inline.text.starts_with('\n') {
                    inline.text.remove(0);
                    for (range, _) in &mut inline.spans {
                        range.start = range.start.saturating_sub(1);
                        range.end = range.end.saturating_sub(1);
                    }
                    inline.spans.retain(|(r, _)| r.start < r.end);
                }
                if inline.text.ends_with('\n') {
                    inline.text.pop();
                    if let Some((range, _)) = inline.spans.last_mut() {
                        range.end = inline.text.len();
                    }
                    inline.spans.retain(|(r, _)| r.start < r.end);
                }
                let (mt, mb) = profile.pre_margins;
                rows.push(ctx.row(
                    mt,
                    mb,
                    Kind::Text {
                        inline,
                        size: profile.mono_size,
                        line: profile.pre_line,
                        bold: false,
                        min_h: 0.0,
                        pre: true,
                    },
                ));
            }
            "hr" => {
                let half = profile.size / 2.0;
                rows.push(ctx.row(half, half, Kind::Hr));
            }
            "blockquote" => {
                let start = rows.len();
                let mut quotes = ctx.quotes.clone();
                quotes.push(ctx.indent);
                let mut inner = Ctx {
                    indent: ctx.indent + profile.quote_indent,
                    marker: ctx.marker.take(),
                    line: profile.line(),
                    quotes,
                };
                walk_blocks(kids, parser, profile, &mut inner, rows);
                let (mt, mb) = profile.quote_margins;
                merge_margins(&mut rows[start..], mt, mb);
            }
            "ul" | "ol" => {
                let start = rows.len();
                let mut number = 0;
                for item in kids.iter() {
                    let Some(Node::Tag(li)) = item.get(parser) else {
                        continue;
                    };
                    if !li.name().as_utf8_str().eq_ignore_ascii_case("li") {
                        continue;
                    }
                    number += 1;
                    let mut inner = Ctx {
                        indent: ctx.indent + LIST_INDENT,
                        marker: if name == "ol" {
                            Some(Marker::Number(number))
                        } else {
                            profile.ul_markers.then_some(Marker::Circle)
                        },
                        line: profile.line(),
                        quotes: ctx.quotes.clone(),
                    };
                    let item_start = rows.len();
                    let item_kids = li.children();
                    walk_blocks(
                        item_kids.top().as_slice(),
                        parser,
                        profile,
                        &mut inner,
                        rows,
                    );
                    // an item's paragraph sits in the item's 1.5 line box
                    for row in &mut rows[item_start..] {
                        if let Kind::Text { line, size, .. } = &mut row.kind
                            && *size == profile.size
                            && *line == profile.p_line
                        {
                            *line = profile.line();
                        }
                    }
                }
                merge_margins(&mut rows[start..], 0.0, 4.0);
            }
            _ => {
                let mut inner = Ctx {
                    indent: ctx.indent,
                    marker: ctx.marker.take(),
                    line: profile.line(),
                    quotes: ctx.quotes.clone(),
                };
                walk_blocks(kids, parser, profile, &mut inner, rows);
            }
        }
    }
    flush(&mut anonymous, ctx, rows);
}

/// A container's margins collapse with its first and last rows'.
fn merge_margins(rows: &mut [Row], mt: f32, mb: f32) {
    if let Some(first) = rows.first_mut() {
        first.mt = first.mt.max(mt);
    }
    if let Some(last) = rows.last_mut() {
        last.mb = last.mb.max(mb);
    }
}

fn runs(
    inline: &Inline,
    bold: bool,
    color: Hsla,
    family: Option<&str>,
    window: &Window,
) -> Vec<TextRun> {
    let mut base = window.text_style().font();
    if let Some(family) = family {
        base.family = SharedString::from(family.to_string());
    }
    let mut out = Vec::new();
    let mut at = 0;
    let plain = |len: usize, marks: Marks| {
        let mut font = base.clone();
        if bold || marks.bold {
            font.weight = FontWeight::BOLD;
        }
        if marks.italic {
            font.style = FontStyle::Italic;
        }
        if marks.code {
            font.family = theme::monospace().into();
        }
        TextRun {
            len,
            font,
            color,
            background_color: None,
            underline: marks.underline.then_some(UnderlineStyle {
                thickness: px(1.),
                color: Some(color),
                wavy: false,
            }),
            strikethrough: marks.strike.then_some(StrikethroughStyle {
                thickness: px(1.),
                color: Some(color),
            }),
            letter_spacing: None,
        }
    };
    for (range, marks) in &inline.spans {
        if range.start > at {
            out.push(plain(range.start - at, Marks::default()));
        }
        out.push(plain(range.end - range.start, *marks));
        at = range.end;
    }
    if inline.text.len() > at {
        out.push(plain(inline.text.len() - at, Marks::default()));
    }
    out
}

/// The comment body (rich text HTML, already sanitized) laid out under
/// `profile`.
pub(crate) fn render(html: &str, profile: Profile, window: &Window) -> AnyElement {
    let line = profile.line();
    let rows = match tl::parse(html, tl::ParserOptions::default()) {
        Ok(dom) => {
            let parser = dom.parser();
            let mut rows = Vec::new();
            let mut ctx = Ctx {
                indent: 0.0,
                marker: None,
                line,
                quotes: Vec::new(),
            };
            walk_blocks(dom.children(), parser, &profile, &mut ctx, &mut rows);
            rows
        }
        Err(_) => Vec::new(),
    };
    let count = rows.len();
    let mut prev: Option<(f32, Vec<f32>)> = None;
    let mut root = div().w_full().min_w_0().flex().flex_col();
    for (index, row) in rows.into_iter().enumerate() {
        // sibling margins collapse; the first row's top and the last row's
        // bottom stay inside the root
        let gap = match &prev {
            None => row.mt,
            Some((mb, _)) => mb.max(row.mt),
        };
        let color = if row.quoted {
            profile.quote_color
        } else {
            profile.color
        };
        let marker = row.marker.map(|marker| {
            let el = match marker {
                Marker::Circle => div()
                    .size(px(7.))
                    .mr(px(10.))
                    .rounded_full()
                    .border_1()
                    .border_color(color)
                    .into_any_element(),
                Marker::Number(n) => div()
                    .mr(px(4.))
                    .whitespace_nowrap()
                    .child(format!("{n}."))
                    .into_any_element(),
            };
            div()
                .absolute()
                .top(px(gap))
                .left(px(row.indent - LIST_INDENT))
                .w(px(LIST_INDENT))
                .h(px(line))
                .flex()
                .items_center()
                .justify_end()
                .text_size(px(profile.size))
                .line_height(px(line))
                .text_color(color)
                .when_some(profile.family, |d, f| d.font_family(f))
                .child(el)
        });
        // Big Picture's quote line runs down the quote, through the gaps
        // between its own rows
        let quote_lines: Vec<_> = profile
            .quote_line
            .map(|line_color| {
                row.quotes
                    .iter()
                    .map(|left| {
                        let continued = prev
                            .as_ref()
                            .is_some_and(|(_, quotes)| quotes.contains(left));
                        div()
                            .absolute()
                            .left(px(*left))
                            .top(px(if continued { 0.0 } else { gap }))
                            .bottom_0()
                            .w(px(2.))
                            .bg(line_color)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let content = match row.kind {
            // a 1px inset border: the darker top over the lighter bottom
            Kind::Hr => div()
                .w_full()
                .flex()
                .flex_col()
                .child(div().w_full().h(px(1.)).bg(hex(0x9a9a9a)))
                .child(div().w_full().h(px(1.)).bg(hex(0xeeeeee)))
                .into_any_element(),
            Kind::Text {
                inline,
                size,
                line,
                bold,
                min_h,
                pre,
            } => {
                let text_runs = runs(&inline, bold, color, profile.family, window);
                div()
                    .w_full()
                    .min_w_0()
                    // the pre's own font is monospace, so its line box is
                    // the monospace font's alone (no body font strut)
                    .when(pre, |d| d.font_family(theme::monospace()))
                    .when(pre && !profile.pre_wrap, |d| {
                        d.whitespace_nowrap().overflow_hidden()
                    })
                    .when(!pre, |d| {
                        d.when_some(profile.family, |d, f| d.font_family(f))
                    })
                    .min_h(px(min_h))
                    .text_size(px(size))
                    .line_height(px(line))
                    .text_color(color)
                    .when(!inline.text.is_empty(), |d| {
                        d.child(StyledText::new(inline.text.clone()).with_runs(text_runs))
                    })
                    .into_any_element()
            }
        };
        root = root.child(
            div()
                .relative()
                .w_full()
                .min_w_0()
                .pt(px(gap))
                .pl(px(row.indent))
                .when(index + 1 == count, |d| d.pb(px(row.mb)))
                .children(quote_lines)
                .children(marker)
                .child(content),
        );
        prev = Some((row.mb, row.quotes));
    }
    root.into_any_element()
}
