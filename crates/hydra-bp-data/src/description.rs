//! The game page's description: Steam's `detailed_description` HTML
//! cleaned (scripts and the like removed, `code` / `pre` flattened to text,
//! `on*` / `style` attributes dropped, unsafe or `http:` URLs fixed, loose
//! text wrapped in paragraphs), cut into sections, and turned into a small
//! block tree the UI lays out.

use dom_query::{Document, NodeRef};

/// Inline content of a line box.
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
        href: Option<String>,
    },
    /// `<br>`
    Break,
}

/// A block of the description.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// A block element (`p`, `div`, `h1`..`h6`, `ul`, `ol`, `li`,
    /// `blockquote`, `table`...), by tag name, with whether it carries
    /// Steam's `bb_tag` class (`margin: 0`).
    Block {
        tag: String,
        bb_tag: bool,
        children: Vec<Node>,
    },
    /// An anonymous line box (inline content between blocks).
    Inline(Vec<Inline>),
    Image {
        src: String,
    },
    Video {
        src: Option<String>,
        poster: Option<String>,
    },
    /// `<hr>`
    Rule,
}

const DISALLOWED: &str = "script, style, iframe, object, embed, link, meta";
const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
const RENDERABLE: &str =
    "h1, h2, h3, h4, h5, h6, img, video, p, ul, ol, blockquote, table, pre, hr";
const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "blockquote",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "section",
    "article",
    "header",
    "footer",
    "figure",
    "figcaption",
    "center",
    "dl",
    "dt",
    "dd",
];

/// The sections of `detailed_description`, each a list of nodes.
pub fn description_sections(html: &str) -> Vec<Vec<Node>> {
    if html.is_empty() {
        return Vec::new();
    }
    let document = Document::from(html);
    document.select(DISALLOWED).remove();
    // code / pre become their text
    for element in document.select("code, pre").nodes() {
        let text = element.text();
        element.replace_with_html(escape(&text));
    }
    let body = document.select("body");
    let Some(body) = body.nodes().first().cloned() else {
        return Vec::new();
    };
    wrap_loose_text(&body);

    let mut sections: Vec<Vec<Node>> = Vec::new();
    let mut current: Vec<Node> = Vec::new();
    for element in body.children().into_iter().filter(|n| n.is_element()) {
        if !has_renderable_content(&element) {
            continue;
        }
        let name = tag(&element);
        if name == "hr" {
            if !current.is_empty() {
                current.extend(convert(&element, Style::default()));
            }
            continue;
        }
        if is_media(&element) {
            if !current.is_empty() {
                sections.push(std::mem::take(&mut current));
            }
            sections.push(convert(&element, Style::default()));
            continue;
        }
        if HEADINGS.contains(&name.as_str()) {
            if !current.is_empty() {
                sections.push(std::mem::take(&mut current));
            }
        }
        current.extend(convert(&element, Style::default()));
    }
    if !current.is_empty() {
        sections.push(current);
    }
    sections
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn tag(node: &NodeRef) -> String {
    node.node_name()
        .map(|n| n.to_ascii_lowercase())
        .unwrap_or_default()
}

/// The body's own text nodes become paragraphs (blank lines split them,
/// single line breaks become `<br>`).
fn wrap_loose_text(body: &NodeRef) {
    for node in body.children() {
        if !node.is_text() {
            continue;
        }
        let text = node.text().to_string();
        if text.trim().is_empty() {
            continue;
        }
        let mut html = String::new();
        for block in split_paragraphs(&text) {
            let lines: Vec<&str> = block
                .split('\n')
                .map(|l| l.trim_end_matches('\r').trim())
                .filter(|l| !l.is_empty())
                .collect();
            if lines.is_empty() {
                continue;
            }
            html.push_str("<p>");
            html.push_str(
                &lines
                    .iter()
                    .map(|l| escape(l))
                    .collect::<Vec<_>>()
                    .join("<br>"),
            );
            html.push_str("</p>");
        }
        if !html.is_empty() {
            node.replace_with_html(html);
        }
    }
}

/// `/(?:\r?\n){2,}/`
fn split_paragraphs(text: &str) -> Vec<String> {
    let normalized = text.replace("\r\n", "\n");
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut newlines = 0;
    for ch in normalized.chars() {
        if ch == '\n' {
            newlines += 1;
            continue;
        }
        if newlines >= 2 {
            parts.push(std::mem::take(&mut current));
        } else if newlines == 1 {
            current.push('\n');
        }
        newlines = 0;
        current.push(ch);
    }
    parts.push(current);
    parts
}

fn matches_any(node: &NodeRef, selector: &str) -> bool {
    selector
        .split(',')
        .map(str::trim)
        .any(|name| tag(node) == name)
}

fn has_descendant(node: &NodeRef, selector: &str) -> bool {
    node.descendants()
        .iter()
        .any(|n| n.is_element() && matches_any(n, selector))
}

fn has_renderable_content(element: &NodeRef) -> bool {
    !element.text().trim().is_empty()
        || matches_any(element, RENDERABLE)
        || has_descendant(element, RENDERABLE)
}

fn is_media(element: &NodeRef) -> bool {
    if matches_any(element, "img, video") {
        return true;
    }
    if !has_descendant(element, "img, video") {
        return false;
    }
    let has_heading = has_descendant(element, "h1, h2, h3, h4, h5, h6");
    let has_text_blocks = has_descendant(element, "p, ul, ol, blockquote, table, pre");
    // the text without the media elements (they have none of their own)
    let has_text = !element.text().trim().is_empty();
    !has_heading && !has_text_blocks && !has_text
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
    href: Option<String>,
}

/// A URL attribute: unsafe ones dropped, `http://` upgraded.
fn safe_url(value: Option<String>) -> Option<String> {
    let value = value?.trim().to_string();
    if value.is_empty() {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("javascript:") || lower.starts_with("data:") {
        return None;
    }
    Some(match value.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => value,
    })
}

fn attr(node: &NodeRef, name: &str) -> Option<String> {
    node.attr(name).map(|v| v.to_string())
}

/// The nodes one element makes.
fn convert(element: &NodeRef, style: Style) -> Vec<Node> {
    let name = tag(element);
    match name.as_str() {
        "img" => match safe_url(attr(element, "src")) {
            Some(src) => vec![Node::Image { src }],
            None => Vec::new(),
        },
        "video" => {
            let src = safe_url(attr(element, "src")).or_else(|| {
                element
                    .children()
                    .into_iter()
                    .filter(|c| c.is_element() && tag(c) == "source")
                    .find_map(|c| safe_url(attr(&c, "src")))
            });
            vec![Node::Video {
                src,
                poster: safe_url(attr(element, "poster")),
            }]
        }
        "hr" => vec![Node::Rule],
        _ if BLOCK_TAGS.contains(&name.as_str()) => {
            let bb_tag =
                attr(element, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "bb_tag"));
            vec![Node::Block {
                tag: name,
                bb_tag,
                children: children(element, style),
            }]
        }
        // an inline element at the top: its own line box
        _ => children(element, style),
    }
}

/// An element's children: inline runs grouped into line boxes between the
/// blocks.
fn children(element: &NodeRef, style: Style) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut line: Vec<Inline> = Vec::new();
    collect(element, &style, &mut nodes, &mut line);
    flush(&mut nodes, &mut line);
    nodes
}

fn flush(nodes: &mut Vec<Node>, line: &mut Vec<Inline>) {
    // a line box of white space only takes no room
    let has_content = line.iter().any(|i| match i {
        Inline::Text { text, .. } => !text.trim().is_empty(),
        Inline::Break => true,
    });
    if has_content {
        nodes.push(Node::Inline(std::mem::take(line)));
    } else {
        line.clear();
    }
}

fn collect(element: &NodeRef, style: &Style, nodes: &mut Vec<Node>, line: &mut Vec<Inline>) {
    for child in element.children() {
        if child.is_text() {
            let text = child.text().to_string();
            if !text.is_empty() {
                line.push(Inline::Text {
                    text,
                    bold: style.bold,
                    italic: style.italic,
                    underline: style.underline,
                    href: style.href.clone(),
                });
            }
            continue;
        }
        if !child.is_element() {
            continue;
        }
        let name = tag(&child);
        match name.as_str() {
            "br" => line.push(Inline::Break),
            "img" | "video" | "hr" => {
                flush(nodes, line);
                nodes.extend(convert(&child, style.clone()));
            }
            _ if BLOCK_TAGS.contains(&name.as_str()) => {
                flush(nodes, line);
                nodes.extend(convert(&child, style.clone()));
            }
            _ => {
                let mut inner = style.clone();
                match name.as_str() {
                    "b" | "strong" => inner.bold = true,
                    "i" | "em" => inner.italic = true,
                    "u" => inner.underline = true,
                    "a" => inner.href = safe_url(attr(&child, "href")),
                    _ => {}
                }
                collect(&child, &inner, nodes, line);
            }
        }
    }
}

/// The text of a line box under `white-space: normal`: runs of white space
/// collapse to one space, none at the start of a line.
pub fn collapse_line(line: &[Inline]) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let mut at_line_start = true;
    let mut pending_space = false;
    for item in line {
        match item {
            Inline::Break => {
                out.push(Inline::Break);
                at_line_start = true;
                pending_space = false;
            }
            Inline::Text {
                text,
                bold,
                italic,
                underline,
                href,
            } => {
                let mut collapsed = String::new();
                for ch in text.chars() {
                    if ch.is_ascii_whitespace() {
                        pending_space = true;
                    } else {
                        if pending_space && !at_line_start {
                            collapsed.push(' ');
                        }
                        pending_space = false;
                        at_line_start = false;
                        collapsed.push(ch);
                    }
                }
                if !collapsed.is_empty() {
                    out.push(Inline::Text {
                        text: collapsed,
                        bold: *bold,
                        italic: *italic,
                        underline: *underline,
                        href: href.clone(),
                    });
                }
            }
        }
    }
    out
}
