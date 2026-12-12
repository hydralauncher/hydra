//! Hydra Support's messages: the team writes them in Chatwoot's editor,
//! which stores markdown (a line break as `\` and a new line, a pasted
//! address as `<https://...>`, `*` and `_` escaped). The chat window draws
//! plain text with styled runs, so the markdown becomes both here.
//!
//! Blocks become lines: paragraphs a blank line apart, list items with a
//! bullet or their number, headings bold, code as code. Raw HTML stays as
//! the text it is. Web addresses outside links become links too.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::links::{ChatTextPart, split_message_links};
use super::types::{ChatStyledRun, ChatTextStyle};

/// A nested list's items are indented by this much per level.
const LIST_INDENT: &str = "  ";

#[derive(Default)]
struct Writer {
    text: String,
    /// Every stretch of `text`, plain ones too, in order.
    pieces: Vec<(Range<usize>, ChatTextStyle)>,
    bold: u32,
    italic: u32,
    strike: u32,
    code: u32,
    links: Vec<String>,
    /// Each open list's next number (None: bullets).
    lists: Vec<Option<u64>>,
    /// New lines owed before the next text: a block ended.
    owed: usize,
}

impl Writer {
    fn style(&self) -> ChatTextStyle {
        ChatTextStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code: self.code > 0,
            link: self.links.last().cloned(),
        }
    }

    /// The new lines a block owes, once there is text before it.
    fn settle(&mut self) {
        if self.text.is_empty() {
            self.owed = 0;
            return;
        }
        let trailing = self.text.len() - self.text.trim_end_matches('\n').len();
        for _ in trailing..self.owed {
            self.push_raw("\n", ChatTextStyle::default());
        }
        self.owed = 0;
    }

    fn push_raw(&mut self, text: &str, style: ChatTextStyle) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        let end = self.text.len();
        match self.pieces.last_mut() {
            Some((range, last)) if *last == style && range.end == start => range.end = end,
            _ => self.pieces.push((start..end, style)),
        }
    }

    fn push(&mut self, text: &str) {
        self.settle();
        let style = self.style();
        self.push_raw(text, style);
    }

    /// A block ended: `lines` new lines before what follows (one inside a
    /// list, where items sit line by line).
    fn end_block(&mut self, lines: usize) {
        let lines = if self.lists.is_empty() { lines } else { 1 };
        self.owed = self.owed.max(lines);
    }
}

/// Chatwoot's markdown as the text drawn and its styled runs (byte ranges
/// of the text; plain stretches have none).
pub fn render_markdown(source: &str) -> (String, Vec<ChatStyledRun>) {
    let mut w = Writer::default();
    let parser = Parser::new_ext(source, Options::ENABLE_STRIKETHROUGH);
    for event in parser {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { .. } => w.bold += 1,
                Tag::Strong => w.bold += 1,
                Tag::Emphasis => w.italic += 1,
                Tag::Strikethrough => w.strike += 1,
                Tag::CodeBlock(_) => w.code += 1,
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                    w.links.push(dest_url.to_string())
                }
                Tag::List(start) => {
                    w.end_block(1);
                    w.lists.push(start);
                }
                Tag::Item => {
                    w.settle();
                    if !w.text.is_empty() && !w.text.ends_with('\n') {
                        w.push_raw("\n", ChatTextStyle::default());
                    }
                    let depth = w.lists.len().saturating_sub(1);
                    let marker = match w.lists.last_mut() {
                        Some(Some(number)) => {
                            let marker = format!("{number}. ");
                            *number += 1;
                            marker
                        }
                        _ => "• ".to_string(),
                    };
                    let prefix = format!("{}{marker}", LIST_INDENT.repeat(depth));
                    w.push_raw(&prefix, ChatTextStyle::default());
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::BlockQuote(_) | TagEnd::HtmlBlock => w.end_block(2),
                TagEnd::Heading(_) => {
                    w.bold = w.bold.saturating_sub(1);
                    w.end_block(2);
                }
                TagEnd::CodeBlock => {
                    w.code = w.code.saturating_sub(1);
                    // the block's own last line break
                    if w.text.ends_with('\n') {
                        w.text.pop();
                        if let Some((range, _)) = w.pieces.last_mut() {
                            range.end = range.end.min(w.text.len());
                        }
                        w.pieces.retain(|(range, _)| !range.is_empty());
                    }
                    w.end_block(2);
                }
                TagEnd::List(_) => {
                    w.lists.pop();
                    w.end_block(2);
                }
                TagEnd::Item => w.end_block(1),
                TagEnd::Strong => w.bold = w.bold.saturating_sub(1),
                TagEnd::Emphasis => w.italic = w.italic.saturating_sub(1),
                TagEnd::Strikethrough => w.strike = w.strike.saturating_sub(1),
                TagEnd::Link | TagEnd::Image => {
                    w.links.pop();
                }
                _ => {}
            },
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => w.push(&text),
            Event::Code(text) => {
                w.code += 1;
                w.push(&text);
                w.code -= 1;
            }
            Event::SoftBreak | Event::HardBreak => w.push("\n"),
            Event::Rule => {
                w.push("———");
                w.end_block(2);
            }
            Event::TaskListMarker(done) => w.push(if done { "☑ " } else { "☐ " }),
            _ => {}
        }
    }
    finish(w)
}

/// Trims the end, links the bare web addresses and keeps the styled runs.
fn finish(mut w: Writer) -> (String, Vec<ChatStyledRun>) {
    let kept = w.text.trim_end().len();
    w.text.truncate(kept);
    let mut runs: Vec<ChatStyledRun> = Vec::new();
    let mut add = |range: Range<usize>, style: ChatTextStyle| {
        if range.is_empty() || style.is_plain() {
            return;
        }
        match runs.last_mut() {
            Some(last) if last.style == style && last.range.end == range.start => {
                last.range.end = range.end
            }
            _ => runs.push(ChatStyledRun { range, style }),
        }
    };
    for (range, style) in w.pieces {
        let range = range.start.min(kept)..range.end.min(kept);
        if range.is_empty() {
            continue;
        }
        if style.link.is_some() || style.code {
            add(range, style);
            continue;
        }
        let mut at = range.start;
        for part in split_message_links(&w.text[range.clone()]) {
            match part {
                ChatTextPart::Text(text) => {
                    add(at..at + text.len(), style.clone());
                    at += text.len();
                }
                ChatTextPart::Link { text, url } => {
                    let linked = ChatTextStyle {
                        link: Some(url),
                        ..style.clone()
                    };
                    add(at..at + text.len(), linked);
                    at += text.len();
                }
            }
        }
    }
    (w.text, runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link_run(range: Range<usize>, url: &str) -> ChatStyledRun {
        ChatStyledRun {
            range,
            style: ChatTextStyle {
                link: Some(url.to_string()),
                ..Default::default()
            },
        }
    }

    #[test]
    fn line_breaks_lose_their_backslash() {
        let (text, runs) = render_markdown("olá\\\nOLÁ\\\nolá");
        assert_eq!(text, "olá\nOLÁ\nolá");
        assert!(runs.is_empty());
    }

    #[test]
    fn pasted_addresses_lose_their_brackets() {
        let (text, runs) = render_markdown("olá<https://hydrarecap.com/recap>");
        assert_eq!(text, "oláhttps://hydrarecap.com/recap");
        assert_eq!(
            runs,
            vec![link_run(4..text.len(), "https://hydrarecap.com/recap")]
        );
    }

    #[test]
    fn escapes_are_dropped() {
        let (text, _) = render_markdown("1\\. not a list, \\*not bold\\*, snake\\_case");
        assert_eq!(text, "1. not a list, *not bold*, snake_case");
    }

    #[test]
    fn styles_and_named_links() {
        let (text, runs) =
            render_markdown("**Hi** _there_, see [the guide](https://hydra.gg/guide)");
        assert_eq!(text, "Hi there, see the guide");
        assert_eq!(runs.len(), 3);
        assert!(runs[0].style.bold && runs[0].range == (0..2));
        assert!(runs[1].style.italic && runs[1].range == (3..8));
        assert_eq!(runs[2], link_run(14..23, "https://hydra.gg/guide"));
    }

    #[test]
    fn bare_addresses_link() {
        let (text, runs) = render_markdown("Open https://hydra.gg. Thanks");
        assert_eq!(text, "Open https://hydra.gg. Thanks");
        assert_eq!(runs, vec![link_run(5..21, "https://hydra.gg/")]);
    }

    #[test]
    fn lists_and_paragraphs() {
        let (text, _) =
            render_markdown("Try this:\n\n- restart\n- update\n\n1. one\n2. two\n\nBye");
        assert_eq!(
            text,
            "Try this:\n\n• restart\n• update\n\n1. one\n2. two\n\nBye"
        );
    }

    #[test]
    fn paragraphs_sit_a_blank_line_apart() {
        let (text, _) = render_markdown("First\n\nSecond");
        assert_eq!(text, "First\n\nSecond");
    }

    #[test]
    fn code_and_html_stay_text() {
        let (text, runs) = render_markdown("Run `hydra --safe` then a<b");
        assert_eq!(text, "Run hydra --safe then a<b");
        assert!(runs[0].style.code && runs[0].range == (4..16));
    }
}
