//! Converts the HTML Steam ships in shop details (`about_the_game`,
//! `pc_requirements`, `supported_languages`) into native blocks.
//!
//! The UI never sees HTML. Inline formatting becomes CommonMark (bold,
//! italic, links, lists), plus `~~strikethrough~~` and `<u>` for underline,
//! which the UI draws as GPUI text runs.

use tl::{Node, NodeHandle, Parser};

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(String),
    Paragraph(String),
    Bullet(String),
    Image(String),
    /// `<video autoplay muted loop>` (Steam's animated images): the clip
    /// (the first `<source>`, else `src`) and its poster.
    Video {
        src: String,
        poster: Option<String>,
    },
    Spacer,
}

pub(crate) fn normalize(html: &str) -> String {
    dom_query::Document::from(html)
        .select("body")
        .inner_html()
        .to_string()
}

pub fn about_to_blocks(html: &str) -> Vec<Block> {
    let normalized = normalize(html);
    let dom = match tl::parse(&normalized, tl::ParserOptions::default()) {
        Ok(dom) => dom,
        Err(_) => return vec![Block::Paragraph(escape(&normalized))],
    };
    let parser = dom.parser();
    let mut blocks = Vec::new();
    for handle in dom.children() {
        collect_blocks(*handle, parser, &mut blocks);
    }
    blocks
}

fn collect_blocks(handle: NodeHandle, parser: &Parser, out: &mut Vec<Block>) {
    let Some(node) = handle.get(parser) else {
        return;
    };
    match node {
        Node::Tag(tag) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            match name.as_str() {
                "h1" | "h2" | "h3" | "h4" => {
                    let mut media = Vec::new();
                    let mut text_first = false;
                    find_media(handle, parser, &mut media, &mut text_first);
                    if !text_first {
                        out.append(&mut media);
                    }
                    let text = plain_text(handle, parser);
                    if !text.trim().is_empty() {
                        out.push(Block::Heading(text.trim().to_string()));
                    }
                    out.extend(media);
                }
                "ul" | "ol" => {
                    for child in tag.children().top().iter() {
                        if let Some(Node::Tag(li)) = child.get(parser)
                            && li.name().as_utf8_str().eq_ignore_ascii_case("li")
                        {
                            let md = inline_markdown(*child, parser);
                            if !md.trim().is_empty() {
                                out.push(Block::Bullet(md.trim().to_string()));
                            }
                        }
                    }
                }
                "img" => {
                    if let Some(src) = attr(tag, "src") {
                        out.push(Block::Image(src));
                    }
                }
                "video" => out.extend(video_block(tag, parser)),
                "p" | "div" | "span" => {
                    // Paragraphs that only wrap an image become image blocks;
                    // media before any text (Steam's `<span class=bb_img_ctn>`
                    // then the text) comes first.
                    let mut media = Vec::new();
                    let mut text_first = false;
                    find_media(handle, parser, &mut media, &mut text_first);
                    let md = inline_markdown(handle, parser);
                    if !media.is_empty() && md.trim().is_empty() {
                        out.extend(media);
                    } else if md.trim().is_empty() {
                        out.push(Block::Spacer);
                    } else if !text_first {
                        out.extend(media);
                        out.push(Block::Paragraph(md.trim().to_string()));
                    } else {
                        out.push(Block::Paragraph(md.trim().to_string()));
                        out.extend(media);
                    }
                }
                "br" => {}
                _ => {
                    for child in tag.children().top().iter() {
                        collect_blocks(*child, parser, out);
                    }
                }
            }
        }
        Node::Raw(text) => {
            let text = decode_entities(&text.as_utf8_str());
            if !text.trim().is_empty() {
                out.push(Block::Paragraph(escape(text.trim())));
            }
        }
        Node::Comment(_) => {}
    }
}

/// The images and videos under `handle`, in order; `text_first` is set when
/// some text comes before the first of them.
fn find_media(handle: NodeHandle, parser: &Parser, out: &mut Vec<Block>, text_first: &mut bool) {
    match handle.get(parser) {
        Some(Node::Tag(tag)) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            if name == "img" {
                if let Some(src) = attr(tag, "src") {
                    out.push(Block::Image(src));
                }
                return;
            }
            if name == "video" {
                out.extend(video_block(tag, parser));
                return;
            }
            for child in tag.children().top().iter() {
                find_media(*child, parser, out, text_first);
            }
        }
        Some(Node::Raw(text)) => {
            if out.is_empty() && !decode_entities(&text.as_utf8_str()).trim().is_empty() {
                *text_first = true;
            }
        }
        _ => {}
    }
}

/// A `<video>`: its first `<source>` (the one a browser tries first), else
/// its own `src`, and the poster.
fn video_block(tag: &tl::HTMLTag, parser: &Parser) -> Option<Block> {
    let source = tag
        .children()
        .top()
        .iter()
        .find_map(|child| match child.get(parser) {
            Some(Node::Tag(source))
                if source.name().as_utf8_str().eq_ignore_ascii_case("source") =>
            {
                attr(source, "src")
            }
            _ => None,
        });
    let src = source.or_else(|| attr(tag, "src"))?;
    // tl loses the attributes after a run of bare ones (`autoplay muted
    // loop playsinline poster=...`): read the opening tag itself
    let poster = attr(tag, "poster").or_else(|| {
        let raw = tag.raw().as_utf8_str();
        let open = &raw[..raw.find('>').unwrap_or(raw.len())];
        let start = open.find("poster=\"")? + "poster=\"".len();
        let end = open[start..].find('"')?;
        Some(decode_entities(&open[start..start + end]))
    });
    Some(Block::Video { src, poster })
}

fn attr(tag: &tl::HTMLTag, name: &str) -> Option<String> {
    tag.attributes()
        .get(name)
        .flatten()
        .map(|v| decode_entities(&v.as_utf8_str()))
}

fn plain_text(handle: NodeHandle, parser: &Parser) -> String {
    match handle.get(parser) {
        Some(Node::Raw(text)) => decode_entities(&text.as_utf8_str()),
        Some(Node::Tag(tag)) => tag
            .children()
            .top()
            .iter()
            .map(|child| plain_text(*child, parser))
            .collect(),
        _ => String::new(),
    }
}

/// Inline HTML -> CommonMark (+ the `<u>` tag for underline).
fn inline_markdown(handle: NodeHandle, parser: &Parser) -> String {
    match handle.get(parser) {
        Some(Node::Raw(text)) => escape(&decode_entities(&text.as_utf8_str())),
        Some(Node::Tag(tag)) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            let inner: String = tag
                .children()
                .top()
                .iter()
                .map(|child| inline_markdown(*child, parser))
                .collect();
            match name.as_str() {
                "br" => "\n".to_string(),
                "img" => String::new(),
                "strong" | "b" => wrap_trimmed(&inner, "**", "**"),
                "em" | "i" => wrap_trimmed(&inner, "*", "*"),
                "u" => wrap_trimmed(&inner, "<u>", "</u>"),
                "s" | "strike" | "del" => wrap_trimmed(&inner, "~~", "~~"),
                "a" => match attr(tag, "href") {
                    Some(href) if !inner.trim().is_empty() => {
                        format!("[{}]({})", inner.trim(), href)
                    }
                    _ => inner,
                },
                _ => inner,
            }
        }
        _ => String::new(),
    }
}

/// Markers must hug the text (`**bold**`, not `** bold **`) to parse.
fn wrap_trimmed(inner: &str, open: &str, close: &str) -> String {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return inner.to_string();
    }
    let lead = &inner[..inner.len() - inner.trim_start().len()];
    let trail = &inner[inner.trim_end().len()..];
    format!("{lead}{open}{trimmed}{close}{trail}")
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '*' | '_' | '[' | ']' | '<' | '>' | '`' | '\\' | '#' | '~'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// `pc_requirements.minimum` -> markdown with a bold title and a bullet list.
pub fn requirements_markdown(html: &str) -> String {
    let dom = match tl::parse(html, tl::ParserOptions::default()) {
        Ok(dom) => dom,
        Err(_) => return escape(html),
    };
    let parser = dom.parser();
    let mut title = String::new();
    let mut items = Vec::new();
    for handle in dom.children() {
        match handle.get(parser) {
            Some(Node::Tag(tag)) if tag.name().as_utf8_str().eq_ignore_ascii_case("ul") => {
                for child in tag.children().top().iter() {
                    let md = inline_markdown(*child, parser);
                    if !md.trim().is_empty() {
                        items.push(md.trim().replace('\n', " "));
                    }
                }
            }
            _ => title.push_str(&inline_markdown(*handle, parser)),
        }
    }
    let mut out = String::new();
    if !title.trim().is_empty() {
        out.push_str(title.trim());
        out.push_str("\n\n");
    }
    for item in items {
        out.push_str("- ");
        out.push_str(&item);
        out.push('\n');
    }
    out
}

pub fn rich_text_blocks(html: &str) -> Vec<String> {
    let dom = match tl::parse(html, tl::ParserOptions::default()) {
        Ok(dom) => dom,
        Err(_) => return vec![escape(html)],
    };
    let parser = dom.parser();
    let mut lines = Vec::new();
    for handle in dom.children() {
        rich_blocks(*handle, parser, "", &mut lines);
    }
    lines
}

fn rich_blocks(handle: NodeHandle, parser: &Parser, bullet: &str, out: &mut Vec<String>) {
    let Some(node) = handle.get(parser) else {
        return;
    };
    match node {
        Node::Tag(tag) => {
            let name = tag.name().as_utf8_str().to_ascii_lowercase();
            match name.as_str() {
                "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" => {
                    let raw = inline_markdown(handle, parser);
                    let md = guard_lines(raw.strip_suffix('\n').unwrap_or(&raw));
                    if md.trim().is_empty() {
                        if !raw.is_empty() {
                            out.push(md.chars().filter(|&c| c == '\n').collect());
                        }
                        return;
                    }
                    let md = if name.starts_with('h') {
                        wrap_trimmed(&md, "**", "**")
                    } else {
                        md
                    };
                    out.push(format!("{bullet}{md}"));
                }
                "ul" | "ol" => {
                    let children = tag.children();
                    let items = children.top().iter().filter(|child| {
                        matches!(child.get(parser), Some(Node::Tag(li)) if li.name().as_utf8_str().eq_ignore_ascii_case("li"))
                    });
                    let mut lines = Vec::new();
                    for (index, child) in items.enumerate() {
                        let marker = if name == "ol" {
                            format!("{}. ", index + 1)
                        } else {
                            "- ".to_string()
                        };
                        // Only the item's first paragraph carries the marker.
                        rich_blocks(*child, parser, &marker, &mut lines);
                    }
                    if !lines.is_empty() {
                        out.push(lines.join("\n"));
                    }
                }
                "li" => {
                    let mut item = Vec::new();
                    for child in tag.children().top().iter() {
                        rich_blocks(*child, parser, "", &mut item);
                    }
                    item.retain(|line| !line.trim().is_empty());
                    if item.is_empty() {
                        let md = guard_lines(inline_markdown(handle, parser).trim());
                        if !md.is_empty() {
                            item.push(md);
                        }
                    }
                    if let Some(first) = item.first_mut() {
                        first.insert_str(0, bullet);
                    }
                    out.extend(item);
                }
                "hr" => {}
                "br" => {}
                "strong" | "b" | "em" | "i" | "u" | "s" | "a" | "span" | "code" => {
                    let md = guard_lines(inline_markdown(handle, parser).trim());
                    if !md.is_empty() {
                        out.push(md);
                    }
                }
                _ => {
                    for child in tag.children().top().iter() {
                        rich_blocks(*child, parser, bullet, out);
                    }
                }
            }
        }
        Node::Raw(text) => {
            let text = decode_entities(&text.as_utf8_str());
            if !text.trim().is_empty() {
                out.push(guard_lines(&escape(text.trim())));
            }
        }
        Node::Comment(_) => {}
    }
}

/// Text that would start a list or an indented code block in markdown stays
/// literal: leading spaces become no-break spaces, `-`/`+`/`1.` get escaped.
fn guard_lines(md: &str) -> String {
    md.split('\n')
        .map(|line| {
            let trimmed = line.trim_start_matches(' ');
            let indent = "\u{a0}".repeat(line.len() - trimmed.len());
            let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
            let guarded = if trimmed.starts_with("- ") || trimmed.starts_with("+ ") {
                format!("\\{trimmed}")
            } else if digits > 0 && trimmed[digits..].starts_with(". ") {
                format!("{}\\{}", &trimmed[..digits], &trimmed[digits..])
            } else {
                trimmed.to_string()
            };
            format!("{indent}{guarded}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The languages before the first `<br>`, split at commas; `true` when a
/// `*` marks full audio.
pub fn languages(html: &str) -> Vec<(String, bool)> {
    let first = html.split("<br>").next().unwrap_or_default();
    first
        .split(',')
        .map(|lang| {
            let has_audio = lang.contains('*');
            let name = lang.replace("<strong>*</strong>", "").trim().to_string();
            (name, has_audio)
        })
        .filter(|(name, _)| !name.is_empty())
        .collect()
}
