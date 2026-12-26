use std::hash::{DefaultHasher, Hash, Hasher};

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

fn normalize_manifest_key(value: &str) -> String {
    value
        .nfkd()
        .filter(|character| !is_combining_mark(*character) && character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn hash_key(key: &str) -> u32 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish() as u32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntrySpan {
    pub offset: u64,
    pub length: u32,
}

struct Entry {
    key_end: u32,
    span: EntrySpan,
}

pub struct ManifestLookupIndex {
    keys: String,
    entries: Vec<Entry>,
    by_key: Vec<u32>,
    by_normalized_key: Vec<(u32, u32)>,
}

impl ManifestLookupIndex {
    pub fn new<'a>(games: impl IntoIterator<Item = (&'a str, EntrySpan)>) -> Self {
        let mut index = Self {
            keys: String::new(),
            entries: Vec::new(),
            by_key: Vec::new(),
            by_normalized_key: Vec::new(),
        };
        for (key, span) in games {
            index.by_normalized_key.push((
                hash_key(&normalize_manifest_key(key)),
                index.entries.len() as u32,
            ));
            index.by_key.push(index.entries.len() as u32);
            index.keys.push_str(key);
            index.entries.push(Entry {
                key_end: index.keys.len() as u32,
                span,
            });
        }

        let mut by_key = std::mem::take(&mut index.by_key);
        by_key.sort_by(|left, right| index.key(*left).cmp(index.key(*right)));
        let mut unique: Vec<u32> = Vec::with_capacity(by_key.len());
        for entry in by_key {
            match unique.last() {
                Some(first) if index.key(*first) == index.key(entry) => {
                    index.entries[*first as usize].span = index.entries[entry as usize].span;
                }
                _ => unique.push(entry),
            }
        }
        index.by_key = unique;
        index.by_normalized_key.sort_unstable();
        index.keys.shrink_to_fit();
        index.entries.shrink_to_fit();
        index.by_normalized_key.shrink_to_fit();
        index
    }

    fn key(&self, entry: u32) -> &str {
        let entry = entry as usize;
        let start = entry
            .checked_sub(1)
            .map_or(0, |previous| self.entries[previous].key_end);
        &self.keys[start as usize..self.entries[entry].key_end as usize]
    }

    fn span(&self, entry: u32) -> EntrySpan {
        self.entries[entry as usize].span
    }

    fn find_key(&self, key: &str) -> Option<EntrySpan> {
        self.by_key
            .binary_search_by(|entry| self.key(*entry).cmp(key))
            .ok()
            .map(|position| self.span(self.by_key[position]))
    }

    fn find_normalized_key(&self, normalized_key: &str) -> Option<EntrySpan> {
        let hash = hash_key(normalized_key);
        let start = self
            .by_normalized_key
            .partition_point(|(entry_hash, _)| *entry_hash < hash);
        self.by_normalized_key[start..]
            .iter()
            .take_while(|(entry_hash, _)| *entry_hash == hash)
            .map(|(_, entry)| *entry)
            .find(|entry| normalize_manifest_key(self.key(*entry)) == normalized_key)
            .map(|entry| self.span(entry))
    }
}

pub fn find_manifest_entry(
    index: &ManifestLookupIndex,
    object_id: &str,
    remote_id: Option<&str>,
    title: Option<&str>,
) -> Option<EntrySpan> {
    let candidates = [Some(object_id), remote_id, title]
        .into_iter()
        .flatten()
        .filter(|candidate| !candidate.is_empty())
        .collect::<Vec<_>>();

    candidates
        .iter()
        .find_map(|candidate| index.find_key(candidate))
        .or_else(|| {
            candidates
                .iter()
                .find_map(|candidate| index.find_normalized_key(&normalize_manifest_key(candidate)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(offset: u64) -> EntrySpan {
        EntrySpan { offset, length: 1 }
    }

    fn index(keys: &[&'static str]) -> ManifestLookupIndex {
        ManifestLookupIndex::new(
            keys.iter()
                .enumerate()
                .map(|(position, key)| (*key, span(position as u64))),
        )
    }

    #[test]
    fn exact_keys_of_every_candidate_come_before_normalized_ones() {
        let index = index(&["Pokémon: Red", "620", "pokemon red", "Portal 2"]);
        let find = |id, remote, title| find_manifest_entry(&index, id, remote, title);
        assert_eq!(find("620", None, Some("Portal 2")), Some(span(1)));
        assert_eq!(find("x", Some("PORTAL-2"), Some("620")), Some(span(1)));
        assert_eq!(find("x", None, Some("pokemon red")), Some(span(2)));
        assert_eq!(find("x", None, Some("POKEMON RED")), Some(span(0)));
        assert_eq!(find("x", Some(""), Some("Portal 3")), None);
        assert_eq!(find("", None, None), None);
    }

    #[test]
    fn a_repeated_key_keeps_its_place_and_takes_the_last_entry() {
        let index = index(&["Halo", "HALO", "Halo"]);
        assert_eq!(index.find_key("Halo"), Some(span(2)));
        assert_eq!(index.find_key("HALO"), Some(span(1)));
        assert_eq!(index.find_normalized_key("halo"), Some(span(2)));
    }
}
