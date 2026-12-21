use std::cmp::Reverse;

use serde::Serialize;

use crate::SaveFile;
use document::{Document, MAX_SAVE_SETS, MAX_SLOTS};

pub mod document;
pub mod table;

pub const MAX_PATH_CHARS: usize = 256;
const MIN_ID_DIGITS: usize = 10;
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

pub fn mask_ids(path: &str) -> String {
    let path: String = path
        .chars()
        .take(MAX_PATH_CHARS)
        .map(|ch| if ch == '\\' { '/' } else { ch })
        .collect();
    let mut out = String::with_capacity(path.len());
    let mut rest = path.as_str();
    while let Some(start) = rest.find(|ch: char| ch.is_ascii_digit()) {
        let (text, tail) = rest.split_at(start);
        let run = tail
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(tail.len());
        let (number, after) = tail.split_at(run);
        out.push_str(text);
        out.push_str(if number.len() >= MIN_ID_DIGITS {
            "<id>"
        } else {
            number
        });
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

pub fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = text.len().checked_sub(suffix.len())?;
    let (head, tail) = (text.get(..cut)?, text.get(cut..)?);
    tail.eq_ignore_ascii_case(suffix).then_some(head)
}

pub fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, tail) = (text.get(..prefix.len())?, text.get(prefix.len()..)?);
    head.eq_ignore_ascii_case(prefix).then_some(tail)
}

pub fn digits(text: &str, max_len: usize) -> Option<u32> {
    (!text.is_empty() && text.len() <= max_len && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

pub struct Budget(pub u64);

impl Budget {
    pub fn read(&mut self, file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
        if file.size > limit || file.size > self.0 {
            return None;
        }
        let bytes = file.read_prefix(limit).ok()?;
        self.0 = self.0.saturating_sub(bytes.len() as u64);
        Some(bytes)
    }

    pub fn read_head(&mut self, file: &SaveFile, limit: u64) -> Option<Vec<u8>> {
        if file.size.min(limit) > self.0 {
            return None;
        }
        let bytes = file.read_prefix(limit).ok()?;
        self.0 = self.0.saturating_sub(bytes.len() as u64);
        Some(bytes)
    }
}

pub type FolderKey = (String, Option<String>, String);

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

pub fn folder_key(file: &SaveFile, dir: &str) -> FolderKey {
    (
        file.raw_path.clone(),
        file.store_user_id.clone(),
        dir.to_owned(),
    )
}

pub type Groups<K, T> = Vec<(FolderKey, Vec<(K, T)>)>;

pub fn add_slot<K: PartialEq, T>(groups: &mut Groups<K, T>, key: FolderKey, slot: K, value: T) {
    let at = match groups.iter().position(|(k, _)| *k == key) {
        Some(at) => at,
        None if groups.len() < MAX_SAVE_SETS => {
            groups.push((key, Vec::new()));
            groups.len() - 1
        }
        None => return,
    };
    let slots = &mut groups[at].1;
    if slots.len() < MAX_SLOTS && !slots.iter().any(|(k, _)| *k == slot) {
        slots.push((slot, value));
    }
}

pub fn is_new_set(seen: &mut Vec<u64>, prints: &[u64]) -> bool {
    if prints.iter().all(|print| seen.contains(print)) {
        return false;
    }
    seen.extend_from_slice(prints);
    true
}

pub struct Kept<T> {
    pub value: T,
    pub folders: Vec<FolderKey>,
    prints: Vec<u64>,
}

pub fn dedupe<T>(sets: Vec<(FolderKey, Vec<u64>, T)>) -> Vec<Kept<T>> {
    let mut kept: Vec<Kept<T>> = Vec::new();
    for (key, prints, value) in sets {
        let owner = kept
            .iter_mut()
            .find(|set| prints.iter().all(|print| set.prints.contains(print)));
        match owner {
            Some(owner) => owner.folders.push(key),
            None => kept.push(Kept {
                value,
                folders: vec![key],
                prints,
            }),
        }
    }
    kept
}

pub fn newest_in<'a>(
    files: &[(FolderKey, &'a SaveFile)],
    folders: &[FolderKey],
) -> Option<&'a SaveFile> {
    files
        .iter()
        .filter(|(key, _)| folders.contains(key))
        .max_by_key(|(_, file)| file.modified_at_ms)
        .map(|(_, file)| *file)
}

pub fn newest_first<K: Ord>(count: usize, key: impl Fn(usize) -> K) -> Vec<usize> {
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|&i| Reverse(key(i)));
    order
}

pub fn finish<S: Serialize>(mut sets: Vec<(S, usize, i64)>) -> Option<serde_json::Value> {
    if sets.is_empty() {
        return None;
    }
    sets.sort_by_key(|(_, slots, newest)| (Reverse(*slots), Reverse(*newest)));
    serde_json::to_value(Document {
        save_sets: sets.into_iter().map(|(set, _, _)| set).collect(),
    })
    .ok()
}

#[cfg(test)]
pub mod test_bytes {
    pub fn put(bytes: &mut Vec<u8>, at: usize, value: &[u8]) {
        if bytes.len() < at + value.len() {
            bytes.resize(at + value.len(), 0);
        }
        bytes[at..at + value.len()].copy_from_slice(value);
    }

    pub fn put_u16(bytes: &mut Vec<u8>, at: usize, value: u16) {
        put(bytes, at, &value.to_le_bytes());
    }

    pub fn put_u32(bytes: &mut Vec<u8>, at: usize, value: u32) {
        put(bytes, at, &value.to_le_bytes());
    }

    pub fn assert_cuts_never_parse(full: &[u8], first_valid: usize, parse: impl Fn(&[u8]) -> bool) {
        for cut in 0..first_valid.min(full.len()) {
            assert!(!parse(&full[..cut]), "cut at {cut} parsed");
        }
    }
}

#[cfg(test)]
pub mod test_gvas {
    const SAVE_GAME_VERSION: u32 = 2;
    const UE4_VERSION: u32 = 522;
    const ENGINE_AND_CHANGELIST: [u8; 10] = [0; 10];
    const CUSTOM_VERSIONS: [u8; 8] = [0; 8];
    const STRUCT_GUID_AND_FLAG: [u8; 17] = [0; 17];

    pub fn text(out: &mut Vec<u8>, value: &str) {
        out.extend((value.len() as u32 + 1).to_le_bytes());
        out.extend(value.as_bytes());
        out.push(0);
    }

    pub fn header(class: &str) -> Vec<u8> {
        let mut out = b"GVAS".to_vec();
        out.extend(SAVE_GAME_VERSION.to_le_bytes());
        out.extend(UE4_VERSION.to_le_bytes());
        out.extend(ENGINE_AND_CHANGELIST);
        text(&mut out, "++UE4");
        out.extend(CUSTOM_VERSIONS);
        text(&mut out, class);
        out
    }

    fn tag(out: &mut Vec<u8>, name: &str, kind: &str, size: usize, index: u32) {
        text(out, name);
        text(out, kind);
        out.extend((size as u32).to_le_bytes());
        out.extend(index.to_le_bytes());
    }

    fn scalar(out: &mut Vec<u8>, name: &str, kind: &str, index: u32, value: &[u8]) {
        tag(out, name, kind, value.len(), index);
        out.push(0);
        out.extend(value);
    }

    pub fn int(out: &mut Vec<u8>, name: &str, index: u32, value: i32) {
        scalar(out, name, "IntProperty", index, &value.to_le_bytes());
    }

    pub fn float(out: &mut Vec<u8>, name: &str, index: u32, value: f32) {
        scalar(out, name, "FloatProperty", index, &value.to_le_bytes());
    }

    pub fn name(out: &mut Vec<u8>, name: &str, value: &str) {
        let mut bytes = Vec::new();
        text(&mut bytes, value);
        scalar(out, name, "NameProperty", 0, &bytes);
    }

    pub fn structure(out: &mut Vec<u8>, name: &str, fields: &[u8]) {
        let mut body = fields.to_vec();
        text(&mut body, "None");
        struct_body(out, name, &body);
    }

    fn struct_body(out: &mut Vec<u8>, name: &str, body: &[u8]) {
        tag(out, name, "StructProperty", body.len(), 0);
        text(out, "SavedStruct");
        out.extend(STRUCT_GUID_AND_FLAG);
        out.extend(body);
    }

    fn list(out: &mut Vec<u8>, name: &str, kind: &str, count: usize, items: &[u8]) {
        tag(
            out,
            name,
            "ArrayProperty",
            items.len() + size_of::<u32>(),
            0,
        );
        text(out, kind);
        out.push(0);
        out.extend((count as u32).to_le_bytes());
        out.extend(items);
    }

    pub fn map(out: &mut Vec<u8>, name: &str, kind: &str, entries: &[(&str, Vec<u8>)]) {
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend((entries.len() as u32).to_le_bytes());
        for (key, value) in entries {
            text(&mut body, key);
            body.extend(value);
        }
        tag(out, name, "MapProperty", body.len(), 0);
        text(out, "NameProperty");
        text(out, kind);
        out.push(0);
        out.extend(body);
    }

    pub fn name_list(out: &mut Vec<u8>, name: &str, values: &[&str]) {
        let mut items = Vec::new();
        for value in values {
            text(&mut items, value);
        }
        list(out, name, "NameProperty", values.len(), &items);
    }

    pub fn structs<T>(
        out: &mut Vec<u8>,
        name: &str,
        values: &[T],
        mut fields: impl FnMut(&mut Vec<u8>, &T),
    ) {
        let mut body = Vec::new();
        for value in values {
            fields(&mut body, value);
            text(&mut body, "None");
        }
        let mut items = Vec::new();
        struct_body(&mut items, name, &body);
        list(out, name, "StructProperty", values.len(), &items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(dir: &str) -> FolderKey {
        (String::new(), None, dir.to_owned())
    }

    #[test]
    fn copied_folders_join_the_set_they_copy() {
        let kept = dedupe(vec![
            (key("a"), vec![1, 2], "a"),
            (key("b"), vec![2], "b"),
            (key("c"), vec![2, 3], "c"),
            (key("d"), vec![3], "d"),
            (key("e"), vec![1, 3], "e"),
        ]);
        let view: Vec<(&str, Vec<FolderKey>)> =
            kept.iter().map(|k| (k.value, k.folders.clone())).collect();
        assert_eq!(
            view,
            [
                ("a", vec![key("a"), key("b")]),
                ("c", vec![key("c"), key("d")]),
                ("e", vec![key("e")]),
            ]
        );
    }

    #[test]
    fn newest_companion_wins() {
        let mut old = SaveFile::from_bytes("", "a/x", Vec::new());
        old.modified_at_ms = Some(1);
        let mut new = SaveFile::from_bytes("", "b/x", Vec::new());
        new.modified_at_ms = Some(2);
        let files = [(key("a"), &old), (key("b"), &new), (key("c"), &new)];
        let found = newest_in(&files, &[key("a"), key("b")]).expect("a companion");
        assert_eq!(found.relative_path, "b/x");
        assert!(newest_in(&files, &[key("d")]).is_none());
    }
}
