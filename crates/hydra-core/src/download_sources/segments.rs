//! Splits a download's name into the titles it contains and removes the tags
//! around them.

use std::sync::LazyLock;

use regex::Regex;

use super::titles::{is_official_suffix, is_space, normalize, trim};

/// `\s` of JavaScript, for use inside a character class.
const SPACE: &str = r"\t\n\x0b\x0c\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

/// A pattern that ignores case, where `~` is one whitespace character and
/// `\b` is an ASCII word boundary.
fn pattern(text: &str) -> Regex {
    let text = text
        .replace(r"\b", r"(?-u:\b)")
        .replace('~', &format!("[{SPACE}]"));
    Regex::new(&format!("(?i){text}")).expect("a valid pattern")
}

static PACK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^~*\[~*([0-9]+)~+in~+[0-9]+~*\]([^\n\r\x{2028}\x{2029}]*)$"));
static CHEATS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bcheat~+edition\b|\btrainer\b"));
static DEMO: LazyLock<Regex> = LazyLock::new(|| pattern(r"\b(?:demo|trial)\b"));
static DIRECTORS_CUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bdirector'?s?~+cut\b"));
static GREATEST_HITS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bgreatest~+hits\b"));
static JAPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bjap(?:an)?\b"));
static TRAILING_ARTICLE: LazyLock<Regex> = LazyLock::new(|| pattern(r",~*(the|a|an)\b"));

struct Tag<'a> {
    start: usize,
    end: usize,
    round: bool,
    content: &'a str,
}

/// The `[...]` and `(...)` tags of a title, left to right.
fn tags(title: &str) -> Vec<Tag<'_>> {
    let mut tags = Vec::new();
    let mut unclosed = [false; 2];
    let bytes = title.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let (round, closer) = match bytes[index] {
            b'[' => (false, ']'),
            b'(' => (true, ')'),
            _ => {
                index += 1;
                continue;
            }
        };
        let close = (!unclosed[round as usize])
            .then(|| title[index + 1..].find(closer))
            .flatten();
        let Some(length) = close else {
            unclosed[round as usize] = true;
            index += 1;
            continue;
        };
        let end = index + 1 + length + 1;
        tags.push(Tag {
            start: index,
            end,
            round,
            content: &title[index + 1..end - 1],
        });
        index = end;
    }
    tags
}

/// The `(...)` tags alone: brackets around them do not hide them.
fn round_tags(title: &str) -> impl Iterator<Item = &str> {
    let mut rest = title;
    std::iter::from_fn(move || {
        let start = rest.find('(')? + 1;
        let end = start + rest[start..].find(')')?;
        let content = &rest[start..end];
        rest = &rest[end + 1..];
        Some(content)
    })
}

fn square_tags(title: &str) -> impl Iterator<Item = &str> {
    let mut rest = title;
    std::iter::from_fn(move || {
        let start = rest.find('[')? + 1;
        let end = start + rest[start..].find(']')?;
        let content = &rest[start..end];
        rest = &rest[end + 1..];
        Some(content)
    })
}

pub fn is_demo(title: &str) -> bool {
    DEMO.is_match(title)
}

pub fn is_pack(title: &str) -> bool {
    PACK.is_match(title)
}

/// A trainer or a cheat edition is not the game itself.
pub fn is_cheat_release(title: &str) -> bool {
    tags(title).iter().any(|tag| CHEATS.is_match(tag.content))
}

pub fn without_marker(title: &str) -> String {
    title.replacen("[DL]", " ", 1)
}

fn is_official_tag(tag: &str) -> bool {
    is_official_suffix(&normalize(tag, false))
}

pub fn has_official_tag(title: &str) -> bool {
    round_tags(title).any(is_official_tag)
}

/// "Title, The" as "The Title".
pub fn leading_article(title: &str) -> Option<String> {
    let found = TRAILING_ARTICLE.captures(title)?;
    let whole = found.get(0)?;
    let head = title[..whole.start()].trim_start_matches(is_space);
    (!head.is_empty()).then(|| format!("{} {head}{}", &found[1], &title[whole.end()..]))
}

fn strip_tags(title: &str, options: SegmentOptions) -> String {
    let mut out = String::with_capacity(title.len());
    let mut cursor = 0;
    for tag in tags(title) {
        out.push_str(title[cursor..tag.start].trim_end_matches(is_space));
        let demo = options
            .keep_demo_tags
            .then(|| DEMO.find(tag.content))
            .flatten();
        match demo {
            Some(marker) => out.push_str(&format!(" [{}] ", marker.as_str())),
            None if options.keep_official_tags && tag.round && is_official_tag(tag.content) => {
                out.push_str(&format!(" {} ", tag.content));
            }
            None => out.push(' '),
        }
        let rest = &title[tag.end..];
        cursor = title.len() - rest.trim_start_matches(is_space).len();
    }
    out.push_str(&title[cursor..]);
    out
}

fn without_directors_cut(title: String, original: &str) -> String {
    let metadata =
        GREATEST_HITS.is_match(original) || square_tags(original).any(|tag| JAPAN.is_match(tag));
    if metadata {
        DIRECTORS_CUT.replace_all(&title, " ").into_owned()
    } else {
        title
    }
}

#[derive(Clone, Copy)]
struct Separators {
    pack: bool,
    ampersand: bool,
    slashes: bool,
}

fn is_single_slash(bytes: &[u8], index: usize) -> bool {
    let byte = bytes[index];
    matches!(byte, b'/' | b'\\')
        && (index == 0 || bytes[index - 1] != byte)
        && bytes.get(index + 1) != Some(&byte)
}

fn split(title: &str, separators: Separators) -> Vec<String> {
    let bytes = title.as_bytes();
    let spaced = |index: usize| {
        title[..index].chars().next_back().is_some_and(is_space)
            && title[index + 1..].chars().next().is_some_and(is_space)
    };
    let mut segments = Vec::new();
    let mut start = 0;
    for index in 0..=bytes.len() {
        let separator = match bytes.get(index) {
            None | Some(b';') => true,
            Some(b'/' | b'\\') => separators.slashes && is_single_slash(bytes, index),
            Some(b',') => separators.pack,
            Some(b'+') => separators.pack && spaced(index),
            Some(b'&') => separators.pack && separators.ampersand && spaced(index),
            Some(_) => false,
        };
        if separator {
            let segment = trim(&title[start..index]);
            if !segment.is_empty() {
                segments.push(segment.to_string());
            }
            start = index + 1;
        }
    }
    segments
}

#[derive(Clone, Copy, Default)]
pub struct SegmentOptions {
    pub keep_official_tags: bool,
    pub keep_demo_tags: bool,
    pub keep_slashes: bool,
}

/// The titles in a download's name: one, or each game of a "[3 in 1]" pack.
pub fn title_segments(title: &str, options: SegmentOptions) -> Vec<String> {
    let title = without_marker(title);
    let Some(pack) = PACK.captures(&title) else {
        return split(
            &without_directors_cut(strip_tags(&title, options), &title),
            Separators {
                pack: false,
                ampersand: false,
                slashes: !options.keep_slashes,
            },
        );
    };
    let expected: usize = pack[1].parse().unwrap_or(usize::MAX);
    let list = &pack[2];
    let list = round_tags(list)
        .find(|tag| tag.contains(['/', ';', '&', '+']))
        .unwrap_or(list);
    let clean = strip_tags(list, options);
    let has_slash = (0..clean.len()).any(|index| is_single_slash(clean.as_bytes(), index));
    let clean = without_directors_cut(clean, &title);
    let by = |ampersand| Separators {
        pack: true,
        ampersand,
        slashes: true,
    };
    let segments = split(&clean, by(false));
    if has_slash || segments.len() >= expected {
        return segments;
    }
    let mut segments = split(&clean, by(true));
    if segments.len() > expected {
        let leading = (segments.len() - expected + 1).min(segments.len());
        let first = segments.drain(..leading).collect::<Vec<_>>().join(" & ");
        segments.insert(0, first);
    }
    segments
}
