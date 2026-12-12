//! User rich text (reviews, review replies, review translations, gift
//! messages, screenshot comments) cut down to formatting tags with no
//! attributes before it is rendered. Hydra's renderers read the result instead
//! of the raw HTML, so a link or an image leaves only its text, a `<div>` or
//! `<span>` only its content, script and style text never shows, and
//! combining marks (Zalgo text) are gone, also when written as entities.
//!
//! The HTML is parsed with html5ever (through dom_query) as a whole
//! document with scripting off, as DOMParser parses it, and only the body is
//! walked, as DOMPurify does (what the parser puts in the head, such as a
//! leading `<title>` or `<style>`, is dropped).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use dom_query::{Document, NodeRef};

const SANITIZE_HTML_ALLOWED_TAGS: [&str; 19] = [
    "p",
    "br",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "s",
    "blockquote",
    "ul",
    "ol",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
];

/// DOMPurify's DEFAULT_FORBID_CONTENTS (as of DOMPurify 3.4.13): a
/// disallowed element goes with its content. Every other disallowed element
/// leaves its children in its place (KEEP_CONTENT).
const DOMPURIFY_FORBID_CONTENTS: [&str; 26] = [
    "annotation-xml",
    "audio",
    "colgroup",
    "desc",
    "foreignobject",
    "head",
    "iframe",
    "math",
    "mi",
    "mn",
    "mo",
    "ms",
    "mtext",
    "noembed",
    "noframes",
    "noscript",
    "plaintext",
    "script",
    "selectedcontent",
    "style",
    "svg",
    "template",
    "thead",
    "title",
    "video",
    "xmp",
];

const COMMENT_ALLOWED_TAGS: [&str; 21] = [
    "p",
    "br",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "s",
    "code",
    "pre",
    "blockquote",
    "ul",
    "ol",
    "li",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
];

const COMMENT_DROPPED_TAGS: [&str; 16] = [
    "script", "style", "template", "noscript", "iframe", "frame", "frameset", "object", "embed",
    "textarea", "title", "xmp", "noembed", "noframes", "select", "head",
];

const HTML_NAMESPACE: &str = "http://www.w3.org/1999/xhtml";

/// The allowed elements that innerHTML writes without an end tag.
const VOID_TAGS: [&str; 2] = ["br", "hr"];

/// Removes the combining mark blocks Zalgo text stacks.
pub fn remove_zalgo_text(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            !matches!(c as u32,
                0x0300..=0x036F // Combining Diacritical Marks
                | 0x1AB0..=0x1AFF // Combining Diacritical Marks Extended
                | 0x1DC0..=0x1DFF // Combining Diacritical Marks Supplement
                | 0x20D0..=0x20FF // Combining Diacritical Marks for Symbols
                | 0xFE20..=0xFE2F) // Combining Half Marks
        })
        .collect()
}

/// The allowed tags with no attributes, as DOMPurify keeps them with
/// `ALLOWED_TAGS` and an empty `ALLOWED_ATTR`; combining marks removed,
/// trimmed.
pub fn sanitize_html(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    // DOMPurify returns a string without a `<` as it is
    if !html.contains('<') {
        return remove_zalgo_text(html).trim().to_string();
    }
    cached(Kind::Html, html, |html| {
        let document = Document::from(html);
        let mut out = String::new();
        if let Some(body) = document.body() {
            for child in body.children() {
                purify(&child, &mut out);
            }
        }
        remove_zalgo_text(&out).trim().to_string()
    })
}

fn purify(node: &NodeRef, out: &mut String) {
    if node.is_text() {
        escape_text(&node.text(), out);
        return;
    }
    // comments, processing instructions and doctypes are dropped
    let Some(name) = node.node_name() else {
        return;
    };
    let name = name.to_ascii_lowercase();
    if SANITIZE_HTML_ALLOWED_TAGS.contains(&name.as_str()) {
        write_element(&name, out, |out| {
            for child in node.children() {
                purify(&child, out);
            }
        });
    } else if !DOMPURIFY_FORBID_CONTENTS.contains(&name.as_str()) {
        for child in node.children() {
            purify(&child, out);
        }
    }
}

/// The allowed HTML elements copied without their attributes, the dropped
/// ones removed with their content, any other element replaced by its
/// content; combining marks removed from the text.
pub fn sanitize_comment_html(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    cached(Kind::Comment, html, |html| {
        let document = Document::from(html);
        let mut out = String::new();
        if let Some(body) = document.body() {
            copy_comment_nodes(&body, &mut out);
        }
        out.trim().to_string()
    })
}

fn copy_comment_nodes(source: &NodeRef, out: &mut String) {
    for child in source.children() {
        if child.is_text() {
            escape_text(&remove_zalgo_text(&child.text()), out);
            continue;
        }
        let Some(name) = child.node_name() else {
            continue;
        };
        let name = name.to_string();
        if COMMENT_DROPPED_TAGS.contains(&name.as_str()) {
            continue;
        }
        let html_element = child
            .query(|node| {
                node.as_element()
                    .is_some_and(|e| &*e.name.ns == HTML_NAMESPACE)
            })
            .unwrap_or(false);
        if !html_element || !COMMENT_ALLOWED_TAGS.contains(&name.as_str()) {
            copy_comment_nodes(&child, out);
            continue;
        }
        write_element(&name, out, |out| copy_comment_nodes(&child, out));
    }
}

fn write_element(name: &str, out: &mut String, children: impl FnOnce(&mut String)) {
    out.push('<');
    out.push_str(name);
    out.push('>');
    if VOID_TAGS.contains(&name) {
        return;
    }
    children(out);
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

/// A text node as innerHTML writes it.
fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Html,
    Comment,
}

/// Several renderers sanitize while they paint (Big Picture's reviews, the
/// comments): remember the last few hundred answers.
fn cached(kind: Kind, html: &str, run: impl FnOnce(&str) -> String) -> String {
    const MAX_ENTRIES: usize = 256;
    type Cache = [HashMap<String, String>; 2];
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    let slot = kind as usize;
    if let Some(hit) = cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(slot)
        .and_then(|map| map.get(html))
    {
        return hit.clone();
    }
    let clean = run(html);
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    let map = &mut cache[slot];
    if map.len() >= MAX_ENTRIES {
        map.clear();
    }
    map.insert(html.to_string(), clean.clone());
    clean
}
