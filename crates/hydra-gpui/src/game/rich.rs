//! The inline markdown hydra-store makes from Steam and review HTML
//! (`**bold**`, `*italic*`, `<u>underline</u>`, `~~strikethrough~~`,
//! `[link](href)`, `\` escapes, `- ` bullets) as GPUI text runs.

use std::ops::Range;

use gpui::{
    FontStyle, FontWeight, HighlightStyle, SharedString, StrikethroughStyle, StyledText,
    UnderlineStyle, px,
};

#[derive(Clone, Debug, Default)]
pub struct Rich {
    pub text: SharedString,
    pub runs: Vec<(Range<usize>, HighlightStyle)>,
    /// `[text](href)`: the text's range and its href.
    pub links: Vec<(Range<usize>, SharedString)>,
}

impl Rich {
    pub fn plain(text: impl Into<SharedString>) -> Self {
        Rich {
            text: text.into(),
            runs: Vec::new(),
            links: Vec::new(),
        }
    }

    pub fn element(&self) -> StyledText {
        StyledText::new(self.text.clone()).with_highlights(self.runs.clone())
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The text with its links clickable: Steam's description links carry
    /// `target="_blank"`, so they open in the browser (the pointer is a
    /// hand over them). Only web links open.
    pub fn interactive(&self, id: impl Into<gpui::ElementId>) -> gpui::AnyElement {
        use gpui::IntoElement;
        if self.links.is_empty() {
            return self.element().into_any_element();
        }
        let ranges = self.links.iter().map(|(r, _)| r.clone()).collect();
        let hrefs: Vec<SharedString> = self.links.iter().map(|(_, h)| h.clone()).collect();
        gpui::InteractiveText::new(id, self.element())
            .on_click(ranges, move |index, _, _| {
                if let Some(href) = hrefs.get(index) {
                    let lower = href.to_ascii_lowercase();
                    if lower.starts_with("https://") || lower.starts_with("http://") {
                        crate::services::checkout::open_external(href);
                    }
                }
            })
            .into_any_element()
    }
}

/// One line of inline markdown.
pub fn inline(md: &str) -> Rich {
    let mut out = String::with_capacity(md.len());
    let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut links: Vec<(Range<usize>, SharedString)> = Vec::new();
    let (mut bold, mut italic, mut underline) = (None::<usize>, None::<usize>, None::<usize>);
    let mut strike = None::<usize>;
    let push = |runs: &mut Vec<(Range<usize>, HighlightStyle)>,
                start: usize,
                end: usize,
                style: HighlightStyle| {
        if end > start {
            runs.push((start..end, style));
        }
    };
    let chars: Vec<char> = md.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            '*' if chars.get(i + 1) == Some(&'*') => {
                match bold.take() {
                    Some(start) => push(
                        &mut runs,
                        start,
                        out.len(),
                        HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            ..Default::default()
                        },
                    ),
                    None => bold = Some(out.len()),
                }
                i += 2;
                continue;
            }
            '~' if chars.get(i + 1) == Some(&'~') => {
                match strike.take() {
                    Some(start) => push(
                        &mut runs,
                        start,
                        out.len(),
                        HighlightStyle {
                            strikethrough: Some(StrikethroughStyle {
                                thickness: px(1.),
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    ),
                    None => strike = Some(out.len()),
                }
                i += 2;
                continue;
            }
            '*' => {
                match italic.take() {
                    Some(start) => push(
                        &mut runs,
                        start,
                        out.len(),
                        HighlightStyle {
                            font_style: Some(FontStyle::Italic),
                            ..Default::default()
                        },
                    ),
                    None => italic = Some(out.len()),
                }
                i += 1;
                continue;
            }
            '<' => {
                let rest: String = chars[i..chars.len().min(i + 4)].iter().collect();
                if rest.starts_with("<u>") {
                    underline = Some(out.len());
                    i += 3;
                    continue;
                }
                if rest.starts_with("</u>") {
                    if let Some(start) = underline.take() {
                        push(&mut runs, start, out.len(), underline_style());
                    }
                    i += 4;
                    continue;
                }
            }
            '[' => {
                // [text](href): the text, underlined like a link.
                if let Some(close) =
                    (i + 1..chars.len()).find(|&k| chars[k] == ']' && chars[k - 1] != '\\')
                    && chars.get(close + 1) == Some(&'(')
                    && let Some(end) = (close + 2..chars.len()).find(|&k| chars[k] == ')')
                {
                    let inner: String = chars[i + 1..close].iter().collect();
                    let href: String = chars[close + 2..end].iter().collect();
                    let nested = inline(&inner);
                    let start = out.len();
                    out.push_str(&nested.text);
                    for (range, style) in nested.runs {
                        runs.push((range.start + start..range.end + start, style));
                    }
                    push(&mut runs, start, out.len(), underline_style());
                    if out.len() > start && !href.trim().is_empty() {
                        links.push((start..out.len(), href.trim().to_string().into()));
                    }
                    i = end + 1;
                    continue;
                }
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    // GPUI wants sorted, non-overlapping ranges: split overlaps into pieces.
    Rich {
        text: out.into(),
        runs: flatten(runs),
        links,
    }
}

fn underline_style() -> HighlightStyle {
    HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Overlapping highlights (bold inside a link) merged into disjoint ranges.
fn flatten(runs: Vec<(Range<usize>, HighlightStyle)>) -> Vec<(Range<usize>, HighlightStyle)> {
    if runs.is_empty() {
        return runs;
    }
    let mut cuts: Vec<usize> = runs.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let mut style = HighlightStyle::default();
        let mut any = false;
        for (r, s) in &runs {
            if r.start <= a && r.end >= b {
                any = true;
                style.font_weight = s.font_weight.or(style.font_weight);
                style.font_style = s.font_style.or(style.font_style);
                style.underline = s.underline.or(style.underline);
                style.strikethrough = s.strikethrough.or(style.strikethrough);
            }
        }
        if any {
            out.push((a..b, style));
        }
    }
    out
}

/// A markdown block: paragraphs and `- ` bullets (requirements, reviews).
#[derive(Clone)]
pub enum Line {
    Paragraph(Rich),
    Bullet(Rich),
}

pub fn blocks(blocks: &[String]) -> Vec<Line> {
    blocks
        .iter()
        .flat_map(|block| {
            if block.lines().any(|line| line.starts_with("- ")) {
                lines(block)
            } else {
                vec![Line::Paragraph(inline(block))]
            }
        })
        .collect()
}

pub fn review(html: &str) -> Vec<Line> {
    let html = hydra_core::html_sanitizer::sanitize_html(html);
    blocks(&hydra_store::html::rich_text_blocks(&html))
}

pub fn joined(lines: &[Line]) -> Rich {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut links = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        let (rich, prefix) = match line {
            Line::Paragraph(r) => (r, ""),
            Line::Bullet(r) => (r, "\u{2022} "),
        };
        text.push_str(prefix);
        let start = text.len();
        text.push_str(&rich.text);
        runs.extend(
            rich.runs
                .iter()
                .map(|(r, style)| (r.start + start..r.end + start, *style)),
        );
        links.extend(
            rich.links
                .iter()
                .map(|(r, href)| (r.start + start..r.end + start, href.clone())),
        );
    }
    Rich {
        text: text.into(),
        runs,
        links,
    }
}

pub fn lines(md: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut paragraph = String::new();
    let flush = |paragraph: &mut String, out: &mut Vec<Line>| {
        if !paragraph.trim().is_empty() {
            out.push(Line::Paragraph(inline(paragraph.trim_end())));
        }
        paragraph.clear();
    };
    for raw in md.split('\n') {
        if let Some(item) = raw.strip_prefix("- ") {
            flush(&mut paragraph, &mut out);
            out.push(Line::Bullet(inline(item)));
        } else if raw.trim().is_empty() {
            flush(&mut paragraph, &mut out);
        } else {
            if !paragraph.is_empty() {
                paragraph.push('\n');
            }
            paragraph.push_str(raw);
        }
    }
    flush(&mut paragraph, &mut out);
    out
}
