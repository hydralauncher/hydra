//! Helpers for the shapes .NET `XmlSerializer` writes: scalar elements,
//! `<int>` arrays, `SerializableDictionary` items and nil values.

use std::str::FromStr;

use crate::formats::xml::Element;

pub type El<'d, 'a> = Element<'d, 'a>;

/// Longest string we copy into the document; longer ones are cut.
const MAX_STRING_CHARS: usize = 256;

/// The text of `name` under `parent`, trimmed; `None` when missing, nil or empty.
pub fn text(parent: El<'_, '_>, name: &str) -> Option<String> {
    parent.child(name).and_then(own_text)
}

/// An element's own text, trimmed and capped; `None` when nil or empty.
pub fn own_text(el: El<'_, '_>) -> Option<String> {
    if el.is_nil() {
        return None;
    }
    let text = el.text();
    let text = text.trim();
    (!text.is_empty()).then(|| cap(text))
}

pub fn cap(text: &str) -> String {
    text.chars().take(MAX_STRING_CHARS).collect()
}

pub fn num<T: FromStr>(parent: El<'_, '_>, name: &str) -> Option<T> {
    parent.child(name).and_then(own_num)
}

pub fn own_num<T: FromStr>(el: El<'_, '_>) -> Option<T> {
    if el.is_nil() {
        return None;
    }
    el.text().trim().parse().ok()
}

pub fn flag(parent: El<'_, '_>, name: &str) -> Option<bool> {
    parent.child(name).and_then(own_flag)
}

pub fn own_flag(el: El<'_, '_>) -> Option<bool> {
    match el.text().trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Every child's number (`<int>`, `<long>`, `<boolean>`-free arrays), up to `limit`.
pub fn numbers<T: FromStr>(el: Option<El<'_, '_>>, limit: usize) -> Vec<T> {
    el.into_iter()
        .flat_map(|el| el.children())
        .filter_map(own_num)
        .take(limit)
        .collect()
}

/// Every child's text, up to `limit` entries.
pub fn strings(el: Option<El<'_, '_>>, limit: usize) -> Vec<String> {
    el.into_iter()
        .flat_map(|el| el.children())
        .filter_map(own_text)
        .take(limit)
        .collect()
}

/// Every child's `true`/`false`, up to `limit` entries.
pub fn flags(el: Option<El<'_, '_>>, limit: usize) -> Vec<bool> {
    el.into_iter()
        .flat_map(|el| el.children())
        .map(|el| own_flag(el).unwrap_or(false))
        .take(limit)
        .collect()
}

/// The `(key, value)` payload elements of a `SerializableDictionary`:
/// `<item><key><T>..</T></key><value><U>..</U></value></item>`.
pub fn dict<'d, 'a>(
    el: Option<El<'d, 'a>>,
) -> impl Iterator<Item = (El<'d, 'a>, El<'d, 'a>)> + use<'d, 'a> {
    el.into_iter()
        .flat_map(|el| el.children_named("item"))
        .filter_map(|item| {
            let key = item.child("key")?.children().next()?;
            let value = item.child("value")?.children().next()?;
            Some((key, value))
        })
}

/// A dictionary of string keys and numeric values, up to `limit` entries.
pub fn string_num_dict<T: FromStr>(el: Option<El<'_, '_>>, limit: usize) -> Vec<(String, T)> {
    dict(el)
        .filter_map(|(key, value)| Some((own_text(key)?, own_num(value)?)))
        .take(limit)
        .collect()
}

/// The English name of an object id (`24`, `(O)24` or a 1.6 string id such
/// as `Carrot`); `None` for other item types and for ids added by mods.
pub fn object_name(id: &str) -> Option<&'static str> {
    let id = id.trim();
    let plain = match id.strip_prefix("(O)") {
        Some(plain) => plain,
        None if id.starts_with('(') => return None,
        None => id,
    };
    let table = &super::items::OBJECT_NAMES;
    table
        .binary_search_by(|(key, _)| (*key).cmp(plain))
        .ok()
        .and_then(|index| table.get(index))
        .map(|(_, name)| *name)
}

/// Item ids are written plain (`388`) or qualified (`(O)388`); the plain
/// form is what every table here uses.
pub fn plain_item_id(id: &str) -> &str {
    match id.strip_prefix('(') {
        Some(rest) => rest.split_once(')').map_or(id, |(_, plain)| plain),
        None => id,
    }
}
