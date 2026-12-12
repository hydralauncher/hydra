//! The rich text Hydra writes for reviews, review replies and screenshot
//! comments, the same as the web app's editor writes (TipTap 3's StarterKit
//! with `link: false`, plus Underline). The editor is one field: the text is
//! plain, and each byte carries its marks, so bold / italic / underline are
//! applied in place and no markdown markers are ever shown.
//!
//! [`Doc`] holds paragraphs separated by `\n`; a `\n` flagged [`BREAK`] is a hard
//! break (`<br>`, Shift+Enter) inside a paragraph. The rules follow ProseMirror
//! and TipTap exactly where they decide what is sent:
//! - typed text takes the stored marks, else the marks at the cursor
//!   (`ResolvedPos.marks()`); text typed over a selection takes the marks of the
//!   selection's first character (`marksAcross`); any edit clears the stored
//!   marks;
//! - Enter keeps the marks at the cursor as stored marks (`splitBlock` with
//!   `keepMarks`), and so does Shift+Enter (`setHardBreak`), whose `<br>` itself
//!   carries no mark;
//! - the toolbar's `toggleMark`: a mark is active over a selection when all of
//!   its text has it; at a cursor it toggles the stored marks;
//! - the markdown input rules (`**b**`, `__b__`, `` `c` ``, `*i*`, `_i_`,
//!   `~~s~~`) and their paste rules;
//! - `getHTML()`: `<p>` per paragraph (`<p></p>` when empty), marks nested in
//!   schema order (bold, code, italic, strike, underline) the way
//!   `DOMSerializer.serializeFragment` keeps the open ones, text escaped the way
//!   `innerHTML` does;
//! - `getText().length`, the counter: paragraphs joined by `\n\n`, a hard break
//!   is `\n`, UTF-16 units.
//!
//! Headings, lists, blockquotes, code blocks and rules (StarterKit's block
//! nodes, reachable only through markdown shortcuts) are not modelled: loaded
//! HTML keeps their text as paragraphs.

use std::ops::Range;

/// A set of marks (bit flags, in TipTap's schema order).
pub type Marks = u8;
pub const BOLD: Marks = 1 << 0;
pub const CODE: Marks = 1 << 1;
pub const ITALIC: Marks = 1 << 2;
pub const STRIKE: Marks = 1 << 3;
pub const UNDERLINE: Marks = 1 << 4;
/// Every mark.
pub const MARKS: Marks = BOLD | CODE | ITALIC | STRIKE | UNDERLINE;
/// On a `\n`: a hard break (`<br>`) rather than a paragraph boundary.
pub const BREAK: u8 = 1 << 7;

const ORDER: [(Marks, &str); 5] = [
    (BOLD, "strong"),
    (CODE, "code"),
    (ITALIC, "em"),
    (STRIKE, "s"),
    (UNDERLINE, "u"),
];

/// `Mark.addToSet`: `code` excludes every other mark.
pub fn add_mark(set: Marks, mark: Marks) -> Marks {
    if set & mark != 0 {
        set
    } else if mark == CODE {
        (set & !MARKS) | CODE
    } else if set & CODE != 0 {
        set
    } else {
        set | mark
    }
}

/// The editor's document: text plus one attribute byte per text byte.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    text: String,
    attrs: Vec<u8>,
    /// ProseMirror's `storedMarks`: the marks the next typed text takes.
    pub stored: Option<Marks>,
}

/// An input rule's result: the document after it and where the caret goes.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleEdit {
    pub doc: Doc,
    pub caret: usize,
}

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

impl Doc {
    pub fn new() -> Self {
        Self::default()
    }

    /// A document from text and its attribute bytes (same length).
    pub fn from_parts(text: String, attrs: Vec<u8>) -> Self {
        assert_eq!(text.len(), attrs.len(), "one attribute byte per text byte");
        Doc {
            text,
            attrs,
            stored: None,
        }
    }

    /// Plain text: each line a paragraph (no marks).
    pub fn from_plain(text: &str) -> Self {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let attrs = vec![0; text.len()];
        Doc {
            text,
            attrs,
            stored: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn attrs(&self) -> &[u8] {
        &self.attrs
    }

    pub fn into_parts(self) -> (String, Vec<u8>) {
        (self.text, self.attrs)
    }

    fn is_paragraph_break(&self, at: usize) -> bool {
        self.text.as_bytes().get(at) == Some(&b'\n') && self.attrs[at] & BREAK == 0
    }

    /// The marks of the character that starts at byte `at`.
    fn marks_of(&self, at: usize) -> Marks {
        self.attrs.get(at).map_or(0, |a| a & MARKS)
    }

    /// The start of the character that ends at `at` (`at` > 0).
    fn prev_char(&self, at: usize) -> usize {
        self.text[..at]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// `ResolvedPos.marks()` at `pos`: the marks of the inline node before the
    /// position, or after it at the start of a paragraph; none in an empty one.
    pub fn marks_at(&self, pos: usize) -> Marks {
        let pos = floor_boundary(&self.text, pos);
        let before = (pos > 0)
            .then(|| self.prev_char(pos))
            .filter(|&i| !self.is_paragraph_break(i));
        match before {
            Some(i) => self.marks_of(i),
            None if pos < self.text.len() && !self.is_paragraph_break(pos) => self.marks_of(pos),
            None => 0,
        }
    }

    /// The marks typed text takes when it replaces `range` (ProseMirror's
    /// `insertText`): the stored marks, else `$from.marks()` at a cursor, else
    /// `$from.marksAcross($to)` (the first replaced character's marks; none
    /// when the range starts at a paragraph's end).
    pub fn insertion_marks(&self, range: &Range<usize>) -> Marks {
        if let Some(stored) = self.stored {
            return stored;
        }
        if range.is_empty() {
            self.marks_at(range.start)
        } else if self.is_paragraph_break(range.start) {
            0
        } else {
            self.marks_of(range.start)
        }
    }

    /// Replaces `range` with `text`. `attrs` gives the inserted bytes'
    /// attributes; without it they take [`Self::insertion_marks`] (a `\n` is a
    /// paragraph boundary). Clears the stored marks, as every ProseMirror step
    /// does.
    pub fn replace(&mut self, range: Range<usize>, text: &str, attrs: Option<&[u8]>) {
        let start = floor_boundary(&self.text, range.start);
        let end = floor_boundary(&self.text, range.end.max(start));
        let inserted: Vec<u8> = match attrs {
            Some(a) if a.len() == text.len() => a.to_vec(),
            _ => {
                let marks = self.insertion_marks(&(start..end));
                text.bytes()
                    .map(|b| if b == b'\n' { 0 } else { marks })
                    .collect()
            }
        };
        self.text.replace_range(start..end, text);
        self.attrs.splice(start..end, inserted);
        self.stored = None;
    }

    /// The bytes of the paragraph around `pos`.
    fn paragraph(&self, pos: usize) -> Range<usize> {
        let bytes = self.text.as_bytes();
        let mut start = pos.min(bytes.len());
        while start > 0 && !self.is_paragraph_break(start - 1) {
            start -= 1;
        }
        let mut end = pos.min(bytes.len());
        while end < bytes.len() && !self.is_paragraph_break(end) {
            end += 1;
        }
        start..end
    }

    /// The text bytes in `range` that `isMarkActive` counts (text, and inline
    /// nodes with marks).
    fn counted(&self, range: &Range<usize>) -> impl Iterator<Item = usize> + '_ {
        let range = range.start.min(self.text.len())..range.end.min(self.text.len());
        range.filter(move |&i| {
            let byte = self.text.as_bytes()[i];
            if byte == b'\n' {
                self.attrs[i] & BREAK != 0 && self.attrs[i] & MARKS != 0
            } else {
                true
            }
        })
    }

    /// `isMarkActive`: at a cursor, the mark is in the stored marks (else the
    /// marks at the cursor); over a selection, all of its text has the mark (or
    /// `code`, which excludes it).
    pub fn is_active(&self, mark: Marks, selection: &Range<usize>) -> bool {
        if selection.is_empty() {
            return self
                .stored
                .unwrap_or_else(|| self.marks_at(selection.start))
                & mark
                != 0;
        }
        let mut any = false;
        for i in self.counted(selection) {
            any = true;
            let marks = self.attrs[i] & MARKS;
            let excluded = mark != CODE && marks & CODE != 0;
            if marks & mark == 0 && !excluded {
                return false;
            }
        }
        any
    }

    /// Every active mark (the toolbar's state).
    pub fn active_marks(&self, selection: &Range<usize>) -> Marks {
        ORDER
            .iter()
            .filter(|(m, _)| self.is_active(*m, selection))
            .fold(0, |acc, (m, _)| acc | m)
    }

    /// TipTap's `toggleMark` on `selection`.
    pub fn toggle(&mut self, mark: Marks, selection: &Range<usize>) {
        let active = self.is_active(mark, selection);
        if selection.is_empty() {
            let current = self
                .stored
                .unwrap_or_else(|| self.marks_at(selection.start));
            self.stored = Some(if active {
                current & !mark
            } else {
                add_mark(current, mark)
            });
            return;
        }
        let end = selection.end.min(self.text.len());
        for i in selection.start.min(end)..end {
            if self.is_paragraph_break(i) {
                continue;
            }
            let flags = self.attrs[i] & !MARKS;
            let marks = self.attrs[i] & MARKS;
            let next = if active {
                marks & !mark
            } else {
                add_mark(marks, mark)
            };
            self.attrs[i] = flags | next;
        }
    }

    /// The stored marks after Enter or Shift+Enter at `selection` (TipTap's
    /// `splitBlock` / `setHardBreak` with `keepMarks`): the stored marks, else the
    /// marks at the cursor unless it is at the start of its paragraph.
    pub fn kept_marks(&self, selection: &Range<usize>) -> Option<Marks> {
        if self.stored.is_some() {
            return self.stored;
        }
        let paragraph = self.paragraph(selection.end);
        (selection.end > paragraph.start).then(|| self.marks_at(selection.start))
    }

    /// `getText().length` (the counter and RichTextLimit's default measure).
    pub fn text_len(&self) -> usize {
        let paragraphs = (0..self.text.len())
            .filter(|&i| self.is_paragraph_break(i))
            .count();
        self.text.encode_utf16().count() + paragraphs
    }

    /// `!editor.getText().trim()`.
    pub fn is_blank(&self) -> bool {
        self.text.trim_matches(is_js_space).is_empty()
    }

    /// `editor.getHTML()`.
    pub fn to_html(&self) -> String {
        let mut out = String::with_capacity(self.text.len() + 16);
        let mut start = 0;
        let len = self.text.len();
        loop {
            let mut end = start;
            while end < len && !self.is_paragraph_break(end) {
                end += 1;
            }
            out.push_str("<p>");
            self.inline_html(start..end, &mut out);
            out.push_str("</p>");
            if end >= len {
                break;
            }
            start = end + 1;
        }
        out
    }

    fn inline_html(&self, range: Range<usize>, out: &mut String) {
        // DOMSerializer.serializeFragment: keep the open marks that prefix the
        // next node's (sorted) marks, close the rest, open the missing ones.
        let mut active: Vec<Marks> = Vec::new();
        let mut i = range.start;
        while i < range.end {
            let c = self.text[i..].chars().next().unwrap();
            let marks = self.attrs[i] & MARKS;
            let wanted: Vec<Marks> = ORDER
                .iter()
                .map(|(m, _)| *m)
                .filter(|m| marks & m != 0)
                .collect();
            let keep = active
                .iter()
                .zip(wanted.iter())
                .take_while(|(a, b)| a == b)
                .count();
            while active.len() > keep {
                let m = active.pop().unwrap();
                out.push_str("</");
                out.push_str(tag(m));
                out.push('>');
            }
            for m in &wanted[keep..] {
                out.push('<');
                out.push_str(tag(*m));
                out.push('>');
                active.push(*m);
            }
            match c {
                '\n' => out.push_str("<br>"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '\u{a0}' => out.push_str("&nbsp;"),
                c => out.push(c),
            }
            i += c.len_utf8();
        }
        while let Some(m) = active.pop() {
            out.push_str("</");
            out.push_str(tag(m));
            out.push('>');
        }
    }

    /// The text TipTap's input rules match against (`getTextContentFromNodes`):
    /// the paragraph up to `pos`, a hard break as `%leaf%`. Returns the text and,
    /// per char of it, its byte in the document (None inside `%leaf%`).
    fn text_before(&self, pos: usize) -> (Vec<char>, Vec<Option<usize>>) {
        let paragraph = self.paragraph(pos);
        let mut chars = Vec::new();
        let mut at = Vec::new();
        for (i, c) in self.text[paragraph.start..pos].char_indices() {
            let i = paragraph.start + i;
            if c == '\n' {
                for l in "%leaf%".chars() {
                    chars.push(l);
                    at.push(None);
                }
            } else {
                chars.push(c);
                at.push(Some(i));
            }
        }
        (chars, at)
    }

    /// The input rules (TipTap's `handleTextInput`), after `typed` was inserted
    /// so that it ends at `caret`. Returns the document after the first rule
    /// that matches, or None.
    pub fn input_rule(&self, caret: usize, typed: &str) -> Option<RuleEdit> {
        if typed.is_empty() || typed.contains('\n') || caret < typed.len() {
            return None;
        }
        let from = caret - typed.len();
        // No rules next to code (`$from.nodeBefore || $from.nodeAfter`).
        let paragraph = self.paragraph(from);
        let neighbour = if from > paragraph.start {
            Some(self.prev_char(from))
        } else if caret < paragraph.end {
            Some(caret)
        } else {
            None
        };
        if neighbour.is_some_and(|i| self.marks_of(i) & CODE != 0) {
            return None;
        }
        let (chars, at) = self.text_before(caret);
        for rule in RULES {
            let Some(m) = rule.match_end(&chars) else {
                continue;
            };
            // A match across a hard break maps to the wrong positions in
            // TipTap; leave the text alone instead.
            if at[m.full.clone()].iter().any(Option::is_none) {
                continue;
            }
            let byte = |c: usize| {
                if c >= at.len() { caret } else { at[c].unwrap() }
            };
            let full_start = byte(m.full.start);
            let inner = byte(m.inner.start)..byte(m.inner.end);
            let start_spaces = chars[m.full.clone()]
                .iter()
                .position(|c| !is_js_space(*c))
                .unwrap_or(0);
            let keep_from = byte(m.full.start + start_spaces);
            if rule.mark != CODE && (inner.start..caret).any(|i| self.marks_of(i) & CODE != 0) {
                continue;
            }
            let mut doc = self.clone();
            // the closing delimiter (with what was just typed), then the opening
            doc.text.replace_range(inner.end..caret, "");
            doc.attrs.drain(inner.end..caret);
            doc.text.replace_range(keep_from..inner.start, "");
            doc.attrs.drain(keep_from..inner.start);
            let inner = keep_from..keep_from + (inner.end - inner.start);
            for i in inner.clone() {
                let flags = doc.attrs[i] & !MARKS;
                doc.attrs[i] = flags | add_mark(doc.attrs[i] & MARKS, rule.mark);
            }
            let _ = full_start;
            // tr.removeStoredMark(type)
            doc.stored = Some(doc.marks_at(inner.end) & !rule.mark);
            return Some(RuleEdit {
                doc,
                caret: inner.end,
            });
        }
        None
    }

    /// What a plain-text paste over `selection` inserts (ProseMirror's
    /// `parseFromClipboard` for text: runs of line breaks become one paragraph
    /// boundary, every line takes the marks at the selection's start, then the
    /// paste rules), as text and attribute bytes.
    pub fn paste_content(&self, selection: &Range<usize>, pasted: &str) -> (String, Vec<u8>) {
        let mut text = String::with_capacity(pasted.len());
        let mut in_break = false;
        for c in pasted.chars() {
            if c == '\r' || c == '\n' {
                if !in_break {
                    text.push('\n');
                }
                in_break = true;
            } else {
                in_break = false;
                text.push(c);
            }
        }
        let marks = self.marks_at(selection.start);
        let attrs: Vec<u8> = text
            .bytes()
            .map(|b| if b == b'\n' { 0 } else { marks })
            .collect();
        let mut doc = Doc {
            text,
            attrs,
            stored: None,
        };
        for rule in RULES {
            doc = rule.apply_paste(doc);
        }
        doc.into_parts()
    }
}

fn tag(mark: Marks) -> &'static str {
    ORDER
        .iter()
        .find(|(m, _)| *m == mark)
        .map_or("span", |(_, t)| t)
}

/// One markdown mark rule: `before` then `open`, the inner text (no `stop`
/// character), `close`. `before` is `(?:^|\s)` for the delimiter rules and
/// `(^|[^`])` for code.
struct Rule {
    mark: Marks,
    delim: &'static str,
    stop: char,
    code_style: bool,
}

struct Match {
    /// The whole match (chars), including the character before the opening
    /// delimiter when one was consumed.
    full: Range<usize>,
    inner: Range<usize>,
}

const RULES: &[Rule] = &[
    Rule {
        mark: BOLD,
        delim: "**",
        stop: '*',
        code_style: false,
    },
    Rule {
        mark: BOLD,
        delim: "__",
        stop: '_',
        code_style: false,
    },
    Rule {
        mark: CODE,
        delim: "`",
        stop: '`',
        code_style: true,
    },
    Rule {
        mark: ITALIC,
        delim: "*",
        stop: '*',
        code_style: false,
    },
    Rule {
        mark: ITALIC,
        delim: "_",
        stop: '_',
        code_style: false,
    },
    Rule {
        mark: STRIKE,
        delim: "~~",
        stop: '~',
        code_style: false,
    },
];

impl Rule {
    fn delim_at(&self, chars: &[char], at: usize) -> bool {
        let d: Vec<char> = self.delim.chars().collect();
        at + d.len() <= chars.len() && chars[at..at + d.len()] == d[..]
    }

    /// Tries a match whose closing delimiter ends at `end` (exclusive).
    fn match_closing_at(&self, chars: &[char], end: usize) -> Option<Match> {
        let d = self.delim.chars().count();
        if end < d || !self.delim_at(chars, end - d) {
            return None;
        }
        if self.code_style && chars.get(end) == Some(&'`') {
            return None; // (?!`)
        }
        let inner_end = end - d;
        let mut inner_start = inner_end;
        while inner_start > 0 && chars[inner_start - 1] != self.stop {
            inner_start -= 1;
        }
        if inner_start == inner_end || inner_start < d || !self.delim_at(chars, inner_start - d) {
            return None;
        }
        let open = inner_start - d;
        if !self.code_style {
            // (?!\s+delim) after the opening delimiter: the inner text is not
            // only whitespace
            if chars[inner_start..inner_end]
                .iter()
                .all(|c| is_js_space(*c))
            {
                return None;
            }
            // (?!\s+delim) after the closing one
            let mut k = end;
            while k < chars.len() && is_js_space(chars[k]) {
                k += 1;
            }
            if k > end && self.delim_at(chars, k) {
                return None;
            }
        }
        let full_start = if open == 0 {
            0
        } else if self.code_style {
            if chars[open - 1] == '`' {
                return None;
            }
            open - 1
        } else if is_js_space(chars[open - 1]) {
            open - 1
        } else {
            return None;
        };
        Some(Match {
            full: full_start..end,
            inner: inner_start..inner_end,
        })
    }

    /// The input rule: a match that ends the text (`$`).
    fn match_end(&self, chars: &[char]) -> Option<Match> {
        self.match_closing_at(chars, chars.len())
    }

    /// The paste rule over each paragraph (`String.matchAll`, left to right,
    /// no overlaps), applied like `markPasteRule`.
    fn apply_paste(&self, mut doc: Doc) -> Doc {
        let mut out = Doc::default();
        let text = std::mem::take(&mut doc.text);
        let attrs = std::mem::take(&mut doc.attrs);
        let mut first = true;
        let mut offset = 0;
        for line in text.split('\n') {
            if !first {
                out.text.push('\n');
                out.attrs.push(attrs[offset - 1]);
            }
            first = false;
            let line_attrs = &attrs[offset..offset + line.len()];
            offset += line.len() + 1;
            let chars: Vec<char> = line.chars().collect();
            let bytes: Vec<usize> = line.char_indices().map(|(i, _)| i).collect();
            let byte = |c: usize| bytes.get(c).copied().unwrap_or(line.len());
            // leftmost matches: scan each possible start
            let mut matches = Vec::new();
            let mut from = 0;
            'scan: while from < chars.len() {
                for end in from + 1..=chars.len() {
                    if let Some(m) = self.match_closing_at(&chars, end)
                        && m.full.start >= from
                    {
                        // a leftmost match starts at the smallest start
                        let leftmost = (from..m.full.start).all(|s| {
                            (s + 1..=chars.len()).all(|e| {
                                self.match_closing_at(&chars, e)
                                    .is_none_or(|o| o.full.start != s)
                            })
                        });
                        if leftmost {
                            from = m.full.end;
                            matches.push(m);
                            continue 'scan;
                        }
                    }
                }
                break;
            }
            let mut last = 0;
            for m in matches {
                let start_spaces = chars[m.full.clone()]
                    .iter()
                    .position(|c| !is_js_space(*c))
                    .unwrap_or(0);
                let keep_to = byte(m.full.start + start_spaces);
                out.text.push_str(&line[last..keep_to]);
                out.attrs.extend_from_slice(&line_attrs[last..keep_to]);
                let inner = byte(m.inner.start)..byte(m.inner.end);
                out.text.push_str(&line[inner.clone()]);
                out.attrs.extend(
                    line_attrs[inner]
                        .iter()
                        .map(|a| (a & !MARKS) | add_mark(a & MARKS, self.mark)),
                );
                last = byte(m.full.end);
            }
            out.text.push_str(&line[last..]);
            out.attrs.extend_from_slice(&line_attrs[last..]);
        }
        out
    }
}

/// Text escaped for HTML, for a prefilled reply.
pub fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Rich text as plain text: what the screenshot comment counter measures.
pub fn rich_text_to_plain_text(html: &str) -> String {
    // a newline after each block boundary
    let mut marked = String::with_capacity(html.len() + 8);
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while i < html.len() {
        if html.as_bytes()[i] == b'<'
            && let Some(len) = block_boundary_len(&lower[i..])
        {
            marked.push_str(&html[i..i + len]);
            marked.push('\n');
            i += len;
            continue;
        }
        let c = html[i..].chars().next().unwrap();
        marked.push(c);
        i += c.len_utf8();
    }
    // strip the tags
    let mut stripped = String::with_capacity(marked.len());
    let mut index = 0;
    while index < marked.len() {
        match marked[index..].find('<') {
            None => {
                stripped.push_str(&marked[index..]);
                break;
            }
            Some(rel) => {
                let tag_start = index + rel;
                stripped.push_str(&marked[index..tag_start]);
                match marked[tag_start..].find('>') {
                    None => break,
                    Some(end) => index = tag_start + end + 1,
                }
            }
        }
    }
    let decoded = stripped
        .replace("&nbsp;", "\u{a0}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&");
    let normalized = decoded.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized
        .split('\n')
        .map(|l| l.trim_end_matches([' ', '\t']))
        .collect();
    let mut joined = lines.join("\n");
    while joined.contains("\n\n\n") {
        joined = joined.replace("\n\n\n", "\n\n");
    }
    joined.trim_matches(is_js_space).to_string()
}

/// `</p>`, `</li>`, `</blockquote>`, `</pre>`, `</h1-6>`, `<br>`, `<br/>`,
/// `<hr>`: the length of the boundary tag at the start of `s` (lowercase).
fn block_boundary_len(s: &str) -> Option<usize> {
    for close in ["</p>", "</li>", "</blockquote>", "</pre>"] {
        if s.starts_with(close) {
            return Some(close.len());
        }
    }
    if s.len() >= 5
        && s.starts_with("</h")
        && (b'1'..=b'6').contains(&s.as_bytes()[3])
        && s.as_bytes()[4] == b'>'
    {
        return Some(5);
    }
    for open in ["<br", "<hr"] {
        if let Some(rest) = s.strip_prefix(open) {
            let spaces = rest.len() - rest.trim_start().len();
            let rest = &rest[spaces..];
            if rest.starts_with('>') {
                return Some(open.len() + spaces + 1);
            }
            if rest.starts_with("/>") {
                return Some(open.len() + spaces + 2);
            }
        }
    }
    None
}

/// Text without tags becomes one `<p>` per line; HTML stays as it is.
pub fn to_rich_text_html(value: &str) -> String {
    if has_html_tag(value) {
        return value.to_string();
    }
    value
        .replace("\r\n", "\n")
        .split('\n')
        .map(|line| format!("<p>{}</p>", escape_html_text(line)))
        .collect()
}

/// `/<\/?[a-z][^>]*>/i`
fn has_html_tag(value: &str) -> bool {
    let bytes = value.as_bytes();
    for (i, _) in value.match_indices('<') {
        let mut j = i + 1;
        if bytes.get(j) == Some(&b'/') {
            j += 1;
        }
        if bytes.get(j).is_some_and(u8::is_ascii_alphabetic) && value[j..].contains('>') {
            return true;
        }
    }
    false
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..semi];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                u32::from_str_radix(&name[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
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

const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "li",
    "ul",
    "ol",
    "blockquote",
    "pre",
    "hr",
    "section",
    "article",
    "header",
    "footer",
    "table",
    "tr",
    "td",
    "th",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "main",
    "nav",
    "aside",
    "address",
];

fn mark_for_tag(name: &str) -> Option<Marks> {
    match name {
        "strong" | "b" => Some(BOLD),
        "em" | "i" => Some(ITALIC),
        "u" => Some(UNDERLINE),
        "s" | "del" | "strike" => Some(STRIKE),
        "code" => Some(CODE),
        _ => None,
    }
}

/// ProseMirror's DOMParser state while reading HTML into a [`Doc`].
struct HtmlReader {
    doc: Doc,
    /// Inline mark tags open, innermost last.
    marks: Vec<(String, Marks)>,
    /// A paragraph is open (its separator is written).
    open: bool,
    /// Where the open paragraph's text starts.
    start: usize,
    /// A paragraph was written, so the next one needs a separator.
    any: bool,
    /// A `<p>` opened with nothing in it yet (`</p>` then writes it empty).
    empty_p: bool,
}

impl HtmlReader {
    fn marks(&self) -> Marks {
        self.marks.iter().fold(0, |acc, (_, m)| add_mark(acc, *m))
    }

    fn open_paragraph(&mut self) {
        self.empty_p = false;
        if self.open {
            return;
        }
        if self.any {
            self.doc.text.push('\n');
            self.doc.attrs.push(0);
        }
        self.open = true;
        self.any = true;
        self.start = self.doc.text.len();
    }

    /// Ends the open paragraph; its trailing whitespace is dropped.
    fn close_paragraph(&mut self) {
        if self.open {
            while self.doc.text.len() > self.start && self.doc.text.ends_with(' ') {
                self.doc.text.pop();
                self.doc.attrs.pop();
            }
            self.open = false;
        }
    }

    fn text(&mut self, raw: &str) {
        if raw.is_empty() {
            return;
        }
        let raw = decode_entities(raw);
        let mut collapsed = String::with_capacity(raw.len());
        let mut space = false;
        for c in raw.chars() {
            if matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{c}') {
                space = true;
            } else {
                if space {
                    collapsed.push(' ');
                }
                space = false;
                collapsed.push(c);
            }
        }
        if space {
            collapsed.push(' ');
        }
        // a leading space at a paragraph's start, after a break or after a
        // space is dropped
        let para = &self.doc.text[self.start.min(self.doc.text.len())..];
        let at_start = !self.open || para.is_empty() || para.ends_with('\n') || para.ends_with(' ');
        let text = if at_start {
            collapsed.strip_prefix(' ').unwrap_or(&collapsed)
        } else {
            &collapsed
        };
        if text.is_empty() {
            return;
        }
        let text = text.to_string();
        self.open_paragraph();
        let marks = self.marks();
        self.doc
            .attrs
            .extend(std::iter::repeat_n(marks, text.len()));
        self.doc.text.push_str(&text);
    }

    fn hard_break(&mut self) {
        self.open_paragraph();
        let marks = self.marks();
        self.doc.text.push('\n');
        self.doc.attrs.push(BREAK | marks);
    }

    fn tag(&mut self, inner: &str) {
        let closing = inner.starts_with('/');
        let name = inner
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() {
            return;
        }
        if name == "br" {
            self.hard_break();
        } else if BLOCK_TAGS.contains(&name.as_str()) {
            // an empty <p></p> is still a paragraph
            if closing && name == "p" && self.empty_p {
                self.open_paragraph();
            }
            self.close_paragraph();
            self.empty_p = !closing && name == "p";
        } else if let Some(mark) = mark_for_tag(&name) {
            if closing {
                if let Some(pos) = self.marks.iter().rposition(|(n, _)| *n == name) {
                    self.marks.remove(pos);
                }
            } else if !inner.ends_with('/') {
                self.marks.push((name, mark));
            }
        }
    }
}

impl Doc {
    /// `setContent(html)`: paragraphs (any block element starts one), hard
    /// breaks, marks; whitespace collapsed the way ProseMirror's DOMParser does.
    /// Text without tags is one paragraph.
    pub fn from_html(html: &str) -> Self {
        let mut reader = HtmlReader {
            doc: Doc::default(),
            marks: Vec::new(),
            open: false,
            start: 0,
            any: false,
            empty_p: false,
        };
        let mut rest = html;
        while !rest.is_empty() {
            let Some(lt) = rest.find('<') else {
                reader.text(rest);
                break;
            };
            reader.text(&rest[..lt]);
            rest = &rest[lt..];
            let Some(gt) = rest.find('>') else {
                reader.text(rest);
                break;
            };
            reader.tag(&rest[1..gt]);
            rest = &rest[gt + 1..];
        }
        reader.close_paragraph();
        reader.doc
    }
}
