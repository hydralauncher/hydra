//! Turns game titles and download names into the normalized variants that are
//! compared with each other.

use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

pub const EXACT_SCORE: i32 = 100;
const METADATA_STRIPPED_SCORE: i32 = 95;
const OFFICIAL_SUFFIX_SCORE: i32 = 80;
const SOURCE_METADATA_SCORE: i32 = 70;
pub const PREFIX_OF_GAME_SCORE: i32 = 50;
const MIXED_SCRIPT_ALIAS_MIN_TOKENS: usize = 3;
/// Marks an indexed title that is compared as written, not normalized.
pub const RAW_TITLE_PREFIX: char = '\0';

const RENAMES: [(&str, &str); 12] = [
    ("age of empires iv", "age of empires iv anniversary edition"),
    (
        "ara history untold",
        "ara history untold anniversary edition",
    ),
    ("disco elysium", "disco elysium the final cut"),
    (
        "dying light 2 stay human",
        "dying light 2 stay human reloaded edition",
    ),
    ("echoes of the end", "echoes of the end enhanced edition"),
    ("just cause 4", "just cause 4 reloaded"),
    ("northgard", "northgard definitive edition"),
    (
        "pathfinder wrath of the righteous",
        "pathfinder wrath of the righteous enhanced edition",
    ),
    ("sea of stars", "sea of stars sunset edition"),
    (
        "sekiro shadows die twice",
        "sekiro shadows die twice goty edition",
    ),
    (
        "tunguska the visitation",
        "tunguska the visitation final cut",
    ),
    ("yes your grace snowfall", "yes your grace 2 snowfall"),
];

const NUMERALS: [(&str, &str); 10] = [
    ("i", "1"),
    ("ii", "2"),
    ("iii", "3"),
    ("iv", "4"),
    ("v", "5"),
    ("vi", "6"),
    ("vii", "7"),
    ("viii", "8"),
    ("ix", "9"),
    ("x", "10"),
];

const TRAILING_METADATA: [&str; 48] = [
    "asia",
    "aus",
    "australia",
    "br",
    "brazil",
    "disc",
    "dvd",
    "dvd5",
    "dvd9",
    "eng",
    "es",
    "eu",
    "eur",
    "europe",
    "fr",
    "full",
    "gamecube",
    "gb",
    "gba",
    "gbc",
    "greatest",
    "hits",
    "germany",
    "italy",
    "japan",
    "jp",
    "multi",
    "multi5",
    "multi9",
    "n64",
    "nds",
    "nes",
    "ntsc",
    "ntscj",
    "ntscu",
    "pal",
    "patch",
    "ps1",
    "ps2",
    "ps3",
    "ps4",
    "psp",
    "rus",
    "snes",
    "trial",
    "usa",
    "version",
    "wii",
];

/// Longest first, so that "remake gold edition" is found before "remake".
const OFFICIAL_SUFFIXES: [&str; 22] = [
    "game of the year edition",
    "anniversary edition",
    "remake gold edition",
    "ultimate hd edition",
    "definitive edition",
    "supporter edition",
    "complete edition",
    "ultimate edition",
    "premium edition",
    "special edition",
    "ultimate bundle",
    "deluxe edition",
    "director s cut",
    "directors cut",
    "steam edition",
    "gold edition",
    "goty edition",
    "hd edition",
    "remastered",
    "3d remake",
    "remake",
    "goty",
];
const HD_SUFFIX: &str = "hd";

const SOURCE_METADATA: [&str; 19] = [
    "all dlc",
    "all dlcs",
    "bonus",
    "bonus content",
    "bonuses",
    "build",
    "crackfix",
    "dlc",
    "dlcs",
    "from",
    "hotfix",
    "multi",
    "multiplayer",
    "online multiplayer",
    "patch",
    "pc",
    "repack",
    "version",
    "windows 7 fix",
];

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

static PARENTHESES: LazyLock<Regex> = LazyLock::new(|| regex(r"\([^()]*\)"));
static CJK: LazyLock<Regex> = LazyLock::new(|| regex(r"[\p{Han}\p{Hiragana}\p{Katakana}]"));
static COLLECTION_WORD: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)коллекция"));
static DIGIT_AFTER_LETTER: LazyLock<Regex> = LazyLock::new(|| regex(r"([a-z])([0-9])"));
static GOTY: LazyLock<Regex> = LazyLock::new(|| regex(r" goty\b"));
static BUILD_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"^(?:v ?|build )[0-9]|^[01](?: [0-9][a-z0-9]*)+(?: [a-z][a-z0-9]*)?$|^[0-9]{3,}(?: [a-z][a-z0-9]*)?$",
    )
});
static COUNTED_METADATA: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^[0-9]+ (?:bonus(?:es)?|content|dlcs?|osts?)\b"));

/// JavaScript's whitespace, which the matching rules were written for.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

pub fn has_non_latin_letter(text: &str) -> bool {
    static NON_LATIN: LazyLock<Regex> = LazyLock::new(|| regex(r"[\p{L}--\p{Latin}]"));
    !text.is_ascii() && NON_LATIN.is_match(text)
}

/// Lowercase ASCII letters and digits, one space between words.
pub fn normalize(title: &str, strip_parentheses: bool) -> String {
    let stripped;
    let title = if strip_parentheses && title.contains('(') {
        stripped = PARENTHESES.replace_all(title, " ");
        &*stripped
    } else {
        title
    };
    let mut out = String::with_capacity(title.len());
    let mut word = false;
    let mut push = |text: &str, letter: bool| {
        if letter {
            if !word && !out.is_empty() {
                out.push(' ');
            }
            out.push_str(text);
        }
        word = letter;
    };
    for c in title.to_lowercase().nfkd() {
        match c {
            '\u{300}'..='\u{36f}' | '\'' | '’' | '`' => {}
            '&' => {
                push(" ", false);
                push("and", true);
                push(" ", false);
            }
            'a'..='z' | '0'..='9' => push(c.encode_utf8(&mut [0; 4]), true),
            _ => push(" ", false),
        }
    }
    out
}

pub fn first_token(title: &str) -> &str {
    title.split(' ').next().unwrap_or_default()
}

pub fn token_count(title: &str) -> usize {
    title.matches(' ').count() + 1
}

/// Values in the order they were added, each once.
#[derive(Default)]
struct Variants(Vec<String>);

impl Variants {
    fn add(&mut self, value: String) {
        if !self.0.contains(&value) {
            self.0.push(value);
        }
    }
}

fn numeral(token: &str) -> Option<&'static str> {
    NUMERALS.iter().find_map(|(roman, number)| {
        if *roman == token {
            Some(*number)
        } else if *number == token {
            Some(*roman)
        } else {
            None
        }
    })
}

fn add_numeral_variants(variants: &mut Variants, normalized: &str) {
    let tokens: Vec<&str> = normalized.split(' ').collect();
    for (index, token) in tokens.iter().enumerate() {
        if let Some(other) = numeral(token) {
            let mut next = tokens.clone();
            next[index] = other;
            variants.add(next.join(" "));
        }
    }
}

/// "40,000" as "40000".
fn compact_thousands(text: &str) -> String {
    let bytes = text.as_bytes();
    let digit = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_digit);
    text.char_indices()
        .filter(|(i, c)| {
            let grouped = *c == ','
                && *i > 0
                && digit(i - 1)
                && (1..=3).all(|n| digit(i + n))
                && !bytes
                    .get(i + 4)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
            !grouped
        })
        .map(|(_, c)| c)
        .collect()
}

fn add_punctuation_variants(
    variants: &mut Variants,
    title: &str,
    normalized: &str,
    normalize: &dyn Fn(&str) -> String,
) {
    if title.contains(',') {
        let compact = compact_thousands(title);
        if compact != title {
            variants.add(normalize(&compact));
        }
    }
    let mut add = |variant: String| {
        if variant != normalized {
            variants.add(variant);
        }
    };
    if title.contains('-') {
        add(normalize(&title.replace('-', "")));
    }
    add(DIGIT_AFTER_LETTER
        .replace_all(normalized, "$1 $2")
        .into_owned());
    if title.contains('&') {
        add(normalize(&title.replace('&', " ")));
    }
}

fn add_edition_variants(variants: &mut Variants) {
    for variant in variants.0.clone() {
        let expanded = GOTY.replace_all(&variant, " game of the year").into_owned();
        let edition = expanded
            .ends_with(" game of the year")
            .then(|| format!("{expanded} edition"));
        variants.add(expanded);
        if let Some(edition) = edition {
            variants.add(edition);
        }
    }
    for variant in variants.0.clone() {
        if variant.contains("director") {
            variants.add(replace_words(&variant, "director s cut", "directors cut"));
            variants.add(replace_words(&variant, "directors cut", "director s cut"));
        }
        if let Some(series) = variant.strip_suffix(" collection")
            && !series.ends_with(" hd")
        {
            variants.add(format!("{series} hd collection"));
        }
    }
}

/// `text` with each whole-word `from` replaced.
fn replace_words(text: &str, from: &str, to: &str) -> String {
    let padded = format!(" {text} ").replace(&format!(" {from} "), &format!(" {to} "));
    padded[1..padded.len() - 1].to_string()
}

fn has_directors_cut(title: &str) -> bool {
    let padded = format!(" {title} ");
    padded.contains(" director s cut ") || padded.contains(" directors cut ")
}

#[derive(Clone, Copy, Default)]
pub struct VariantOptions {
    pub keep_parentheses: bool,
    pub mixed_script_alias: bool,
}

/// The normalized spellings of a title.
pub fn title_variants(title: &str, options: VariantOptions) -> Vec<String> {
    let searchable = if title.is_ascii() {
        title.into()
    } else {
        COLLECTION_WORD.replace_all(title, "collection")
    };
    let normalize = |value: &str| normalize(value, !options.keep_parentheses);
    let normalized = normalize(&searchable);
    let mut variants = Variants::default();

    let usable = searchable.is_ascii() || !CJK.is_match(&searchable) || {
        let without_cjk = normalize(&CJK.replace_all(&searchable, " "));
        normalized != without_cjk
            || (options.mixed_script_alias
                && token_count(&without_cjk) >= MIXED_SCRIPT_ALIAS_MIN_TOKENS)
    };
    if usable {
        variants.add(normalized.clone());
    }
    add_punctuation_variants(&mut variants, &searchable, &normalized, &normalize);
    if !variants.0.is_empty() {
        add_numeral_variants(&mut variants, &normalized);
    }
    add_edition_variants(&mut variants);
    variants
        .0
        .retain(|variant| !variant.is_empty() && numeral(variant).is_none());
    variants.0
}

/// `title` without a trailing "download" or "free download".
pub fn without_download_word(title: &str) -> &str {
    match title.strip_suffix(" download") {
        Some(rest) => rest.strip_suffix(" free").unwrap_or(rest),
        None => title,
    }
}

/// [`title_variants`] of a PC download, with the current names of games that
/// were renamed.
pub fn pc_download_variants(title: &str, keep_parentheses: bool) -> Vec<String> {
    let mut variants = Variants(title_variants(
        title,
        VariantOptions {
            keep_parentheses,
            mixed_script_alias: true,
        },
    ));
    for variant in variants.0.clone() {
        for (old, current) in RENAMES {
            if variant == old || without_download_word(&variant) == old {
                variants.add(current.to_string());
            } else if let Some(suffix) = suffix_after(&variant, old)
                && is_source_metadata(suffix)
            {
                variants.add(format!("{current} {suffix}"));
            }
        }
    }
    variants.0
}

/// What follows `prefix` and a space.
pub fn suffix_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.strip_prefix(prefix)?.strip_prefix(' ')
}

pub fn without_trailing_metadata(title: &str) -> &str {
    let mut title = title;
    loop {
        let (rest, last) = title.rsplit_once(' ').unwrap_or(("", title));
        if title.is_empty() || !TRAILING_METADATA.contains(&last) {
            return title;
        }
        title = rest;
    }
}

pub fn is_build_version(suffix: &str) -> bool {
    BUILD_VERSION.is_match(suffix)
}

/// Whether a suffix describes the release instead of naming another game.
pub fn is_source_metadata(suffix: &str) -> bool {
    !suffix.is_empty()
        && (is_build_version(suffix)
            || COUNTED_METADATA.is_match(suffix)
            || SOURCE_METADATA
                .iter()
                .any(|prefix| suffix == *prefix || suffix_after(suffix, prefix).is_some()))
}

fn official_suffixes() -> impl Iterator<Item = &'static str> {
    OFFICIAL_SUFFIXES.into_iter().chain([HD_SUFFIX])
}

pub fn is_official_suffix(text: &str) -> bool {
    official_suffixes().any(|official| official == text)
}

/// What follows the official edition name that `suffix` starts with.
pub fn after_official_suffix(suffix: &str) -> Option<&str> {
    official_suffixes().find_map(|official| {
        if suffix == official {
            Some("")
        } else {
            suffix_after(suffix, official)
        }
    })
}

pub fn ends_with_official_suffix(title: &str) -> bool {
    official_suffixes().any(|official| {
        title
            .strip_suffix(official)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with(' '))
    })
}

/// How well a download's title fits a game's, 0 for no match.
pub fn match_score(download: &str, game: &str) -> i32 {
    if download == game {
        return EXACT_SCORE;
    }
    if has_directors_cut(game) && !has_directors_cut(download) {
        return 0;
    }
    let bare = without_trailing_metadata(download);
    if bare == game {
        return METADATA_STRIPPED_SCORE;
    }
    if let Some(suffix) = suffix_after(download, game) {
        return match after_official_suffix(suffix) {
            Some(rest) if rest.is_empty() || is_source_metadata(rest) => OFFICIAL_SUFFIX_SCORE,
            Some(_) => 0,
            None if is_source_metadata(suffix) => SOURCE_METADATA_SCORE,
            None => 0,
        };
    }
    if bare.contains(' ') && suffix_after(game, bare).is_some() {
        return PREFIX_OF_GAME_SCORE;
    }
    0
}
