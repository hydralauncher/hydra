//! Big Picture's own locale files (`assets/big-picture/locales`).
//!
//! Each file has two tables. `format` is loaded as the `big_picture`
//! namespace, so it resolves through the usual chain (the language, its
//! base, `en`). `exact` maps English literals to the language
//! ([`translate_exact`]), whatever language the text is in at that moment.

use std::collections::HashMap;
use std::sync::OnceLock;

macro_rules! locales {
    ($($code:literal),* $(,)?) => {
        &[$(($code, include_str!(concat!("../../../assets/big-picture/locales/", $code, "/translation.json")))),*]
    };
}

/// The languages, in order (the reverse table's last writer wins).
static SOURCES: &[(&str, &str)] = locales!("en", "ru", "pt-BR", "es", "fr", "el", "vi");

struct Locale {
    exact: HashMap<String, String>,
    format: HashMap<String, String>,
}

struct Data {
    locales: Vec<(&'static str, Locale)>,
    /// translated text -> source text, over every language
    reverse: HashMap<String, String>,
}

fn section(value: &serde_json::Value, name: &str) -> HashMap<String, String> {
    value
        .get(name)
        .and_then(|v| v.as_object())
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// The `exact` table's entries in the order the file writes them: each
/// key's `"key":` position after the table's start.
fn file_order<'a>(json: &str, table: &'a HashMap<String, String>) -> Vec<(&'a String, &'a String)> {
    let start = json.find("\"exact\"").unwrap_or(0);
    let tail = &json[start..];
    let mut entries: Vec<(usize, &String, &String)> = table
        .iter()
        .map(|(key, value)| {
            let needle = format!("{}:", serde_json::to_string(key).unwrap_or_default());
            (tail.find(&needle).unwrap_or(usize::MAX), key, value)
        })
        .collect();
    entries.sort();
    entries.into_iter().map(|(_, k, v)| (k, v)).collect()
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut locales = Vec::new();
        let mut reverse = HashMap::new();
        for (code, json) in SOURCES {
            let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
            let locale = Locale {
                exact: section(&value, "exact"),
                format: section(&value, "format"),
            };
            // When two sources share a translation the later entry wins, in
            // the file's order (serde_json's map sorts, and pt-BR isn't
            // sorted: "Downloads" at line 144, "Download": "Downloads" at
            // 586).
            for (source, translated) in file_order(json, &locale.exact) {
                reverse.insert(translated.clone(), source.clone());
            }
            locales.push((*code, locale));
        }
        Data { locales, reverse }
    })
}

/// The languages Big Picture ships its own strings for.
pub fn languages() -> impl Iterator<Item = &'static str> {
    SOURCES.iter().map(|(code, _)| *code)
}

/// The `format` table of `code` as `big_picture.<key>` strings.
pub(crate) fn add_format_resources(code: &str, strings: &mut HashMap<String, String>) {
    let Some((_, locale)) = data().locales.iter().find(|(c, _)| *c == code) else {
        return;
    };
    for (key, text) in &locale.format {
        strings.insert(format!("big_picture.{key}"), text.clone());
    }
}

/// The Big Picture locale for the app's language.
pub fn resolve_language(language: &str) -> &'static str {
    if language.starts_with("ru") {
        "ru"
    } else if language.starts_with("pt") {
        "pt-BR"
    } else if language.starts_with("es") {
        "es"
    } else if language.starts_with("fr") {
        "fr"
    } else if language.starts_with("el") {
        "el"
    } else if language.starts_with("vi") {
        "vi"
    } else {
        "en"
    }
}

/// One literal in `language`: `exact[language][source]`, else `source`,
/// where `source` is the text mapped back through every language's table.
/// Leading and trailing whitespace is kept.
pub fn translate_exact(language: &str, text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return text.to_string();
    }
    let data = data();
    let source = data
        .reverse
        .get(trimmed)
        .map(String::as_str)
        .unwrap_or(trimmed);
    let language = resolve_language(language);
    let translated = data
        .locales
        .iter()
        .find(|(c, _)| *c == language)
        .and_then(|(_, locale)| locale.exact.get(source))
        .map(String::as_str)
        .unwrap_or(source);
    if translated == trimmed {
        return text.to_string();
    }
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    format!("{}{}{}", &text[..start], translated, &text[end..])
}
