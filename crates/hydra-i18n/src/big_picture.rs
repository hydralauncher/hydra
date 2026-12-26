//! Big Picture's own locale files (`assets/big-picture/locales`).
//!
//! Each file has two tables. `format` is loaded as the `big_picture`
//! namespace, so it resolves through the usual chain (the language, its
//! base, `en`). `exact` maps English literals to the language
//! ([`translate_exact`]), whatever language the text is in at that moment.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::file::{Node, Strings, Text};

macro_rules! locales {
    ($($code:literal),* $(,)?) => {
        &[$(($code, include_str!(concat!("../../../assets/big-picture/locales/", $code, "/translation.json")))),*]
    };
}

/// The languages, in order (the reverse table's last writer wins).
static SOURCES: &[(&str, &str)] = locales!("en", "ru", "pt-BR", "es", "fr", "el", "vi");

struct Data {
    exact: Vec<(&'static str, Strings)>,
    /// translated text -> source text, over every language
    reverse: Strings,
}

fn section(json: &'static str, name: &str) -> Vec<(Text, Text)> {
    Node::parse(json)
        .fields()
        .into_iter()
        .rfind(|(key, _)| key == name)
        .map(|(_, node)| node.texts().collect())
        .unwrap_or_default()
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut exact = Vec::new();
        let mut reverse = HashMap::new();
        for (code, json) in SOURCES {
            let entries = section(json, "exact");
            // When two sources share a translation the later entry wins, in
            // the file's order (pt-BR isn't sorted: "Downloads" at line 144,
            // "Download": "Downloads" at 586).
            for (source, translated) in &entries {
                reverse.insert(translated.clone(), source.clone());
            }
            exact.push((*code, entries.into_iter().collect()));
        }
        Data { exact, reverse }
    })
}

/// The languages Big Picture ships its own strings for.
pub fn languages() -> impl Iterator<Item = &'static str> {
    SOURCES.iter().map(|(code, _)| *code)
}

/// The `format` table of `code`: the strings of the `big_picture` namespace.
pub(crate) fn format_resources(code: &str) -> Vec<(Text, Text)> {
    SOURCES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, json)| section(json, "format"))
        .unwrap_or_default()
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
        .map(|source| &**source)
        .unwrap_or(trimmed);
    let language = resolve_language(language);
    let translated = data
        .exact
        .iter()
        .find(|(c, _)| *c == language)
        .and_then(|(_, exact)| exact.get(source))
        .map(|translated| &**translated)
        .unwrap_or(source);
    if translated == trimmed {
        return text.to_string();
    }
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    format!("{}{}{}", &text[..start], translated, &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_table(json: &str, name: &str) -> HashMap<String, String> {
        let file: serde_json::Value = serde_json::from_str(json).unwrap();
        file[name]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(key, text)| Some((key.clone(), text.as_str()?.to_string())))
            .collect()
    }

    fn owned(entries: impl IntoIterator<Item = (Text, Text)>) -> HashMap<String, String> {
        entries
            .into_iter()
            .map(|(key, text)| (key.into_owned(), text.into_owned()))
            .collect()
    }

    #[test]
    fn the_tables_are_the_files() {
        let mut reverse = HashMap::new();
        for ((code, json), (_, exact)) in SOURCES.iter().zip(&data().exact) {
            assert_eq!(owned(format_resources(code)), file_table(json, "format"));
            let table = file_table(json, "exact");
            assert_eq!(owned(exact.clone()), table);
            let tail = &json[json.find("\"exact\"").unwrap_or(0)..];
            let mut entries: Vec<(usize, String, String)> = table
                .into_iter()
                .map(|(source, translated)| {
                    let key = format!("{}:", serde_json::to_string(&source).unwrap());
                    (tail.find(&key).unwrap_or(usize::MAX), source, translated)
                })
                .collect();
            entries.sort();
            for (_, source, translated) in entries {
                reverse.insert(translated, source);
            }
        }
        assert_eq!(owned(data().reverse.clone()), reverse);
    }
}
