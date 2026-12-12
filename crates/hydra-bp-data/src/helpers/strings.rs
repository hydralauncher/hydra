//! Slugs and the requirements HTML.

use unicode_normalization::UnicodeNormalization;

/// Lower case, accents dropped (NFD, then the combining marks U+0300-U+036F
/// removed), only `a-z`, `0-9`, whitespace and `-` kept, trimmed, whitespace
/// runs as one `-`, `-` runs as one.
pub fn to_slug(name: &str) -> String {
    let kept: String = name
        .to_lowercase()
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .filter(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || is_js_whitespace(*c) || *c == '-'
        })
        .collect();
    let trimmed = kept.trim_matches(is_js_whitespace);
    let mut out = String::with_capacity(trimmed.len());
    let mut in_space = false;
    for c in trimmed.chars() {
        if is_js_whitespace(c) {
            in_space = true;
            continue;
        }
        if in_space {
            push_dash(&mut out);
            in_space = false;
        }
        if c == '-' {
            push_dash(&mut out);
        } else {
            out.push(c);
        }
    }
    out
}

/// Collapses `-` runs as the dashes are written.
fn push_dash(out: &mut String) {
    if !out.ends_with('-') {
        out.push('-');
    }
}

/// The whitespace a regex `\s` matches (and `trim` removes).
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// The game page's requirements list. The first `<ul>` of the HTML (the
/// input as it is when there is none). A single `<li>` that holds several
/// `<br>`-separated lines becomes one `<li>` per line, and a first `<li>`
/// without a `<strong>` (a note such as "Requires a 64-bit processor") is
/// dropped. Returns the list's outer HTML, serialised by html5ever.
pub fn normalize_requirements_html(html: &str) -> String {
    let document = dom_query::Document::from(html);
    let list = document.select("ul").first();
    if !list.exists() {
        return html.to_string();
    }

    let items = list.select("li");
    if items.length() == 1 {
        let inner = items.first().inner_html().to_string();
        let parts: Vec<&str> = split_on_br(&inner)
            .into_iter()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect();
        if parts.len() > 1 {
            let rebuilt: String = parts
                .iter()
                .map(|part| format!("<li>{part}</li>"))
                .collect();
            list.set_html(rebuilt);
        }
    }

    let first = list.select("li").first();
    if first.exists() && !first.select("strong").exists() {
        first.remove();
    }

    list.html().to_string()
}

/// Splits at `<br\s*\/?>` (case-sensitive).
fn split_on_br(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find("<br") {
        let tag = at + found;
        let mut end = tag + 3;
        let bytes = text.as_bytes();
        while end < bytes.len() && (bytes[end] as char).is_whitespace() {
            end += 1;
        }
        if bytes.get(end) == Some(&b'/') {
            end += 1;
        }
        if bytes.get(end) == Some(&b'>') {
            parts.push(&text[start..tag]);
            start = end + 1;
            at = start;
        } else {
            at = tag + 3;
        }
    }
    parts.push(&text[start..]);
    parts
}

/// The game page's system requirements: each `<li>`'s `<strong>` label and
/// the rest of its text, or the text split at its first colon; rows missing
/// either half are dropped.
pub fn requirement_rows(html: &str) -> Vec<(String, String)> {
    let normalized = normalize_requirements_html(html);
    let document = dom_query::Document::from(normalized.as_str());
    let collapse = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut rows = Vec::new();
    for item in document.select("li").iter() {
        let item_text = collapse(&item.text());
        let strong = item.select("strong").first();
        let row = if strong.exists() {
            let strong_text = strong.text().trim().to_string();
            let label = strong_text
                .trim_end()
                .trim_end_matches(':')
                .trim()
                .to_string();
            // only one colon and the space after it go
            let label = if strong_text.trim_end().ends_with(':') {
                label
            } else {
                strong_text.trim().to_string()
            };
            let value = item_text
                .replacen(&strong_text, "", 1)
                .trim_start()
                .trim_start_matches(':')
                .trim()
                .to_string();
            (label, value)
        } else {
            match item_text.find(':') {
                Some(colon) if colon > 0 => (
                    item_text[..colon].trim().to_string(),
                    item_text[colon + 1..].trim().to_string(),
                ),
                _ => continue,
            }
        };
        if !row.0.is_empty() && !row.1.is_empty() {
            rows.push(row);
        }
    }
    rows
}

/// The supported languages: the part of `supported_languages` before its
/// first `<br>`, split at commas; a `*` marks full audio.
pub fn supported_languages(text: &str) -> Vec<(String, bool)> {
    if text.is_empty() {
        return Vec::new();
    }
    let first = text.split("<br>").next().unwrap_or_default();
    first
        .split(',')
        .map(|lang| {
            (
                lang.replacen("<strong>*</strong>", "", 1)
                    .trim()
                    .to_string(),
                lang.contains('*'),
            )
        })
        .collect()
}

/// The text HTML shows under `white-space: normal`: the tags dropped, the
/// entities decoded, runs of white space collapsed to one space, `<br>` as
/// a line break.
pub fn inline_html_text(html: &str) -> String {
    let document = dom_query::Document::fragment(html);
    let mut out = String::new();
    let mut space = false;
    for node in document.root().descendants() {
        if node.is_element() && node.node_name().as_deref() == Some("br") {
            out.push('\n');
            space = false;
            continue;
        }
        if !node.is_text() {
            continue;
        }
        for ch in node.text().chars() {
            if ch.is_ascii_whitespace() {
                space = true;
            } else {
                if space && !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                space = false;
                out.push(ch);
            }
        }
    }
    out
}
