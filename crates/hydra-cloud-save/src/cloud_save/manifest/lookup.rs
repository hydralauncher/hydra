use std::collections::HashMap;

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use super::types::{ManifestGameEntry, ManifestIndex};

fn normalize_manifest_key(value: &str) -> String {
    value
        .nfkd()
        .filter(|character| !is_combining_mark(*character) && character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub struct ManifestLookupIndex {
    pub manifest: ManifestIndex,
    normalized_games: HashMap<String, String>,
}

impl ManifestLookupIndex {
    pub fn new(manifest: ManifestIndex) -> Self {
        let mut normalized_games = HashMap::new();
        for key in manifest.games.keys() {
            normalized_games
                .entry(normalize_manifest_key(key))
                .or_insert_with(|| key.clone());
        }

        Self {
            manifest,
            normalized_games,
        }
    }
}

pub fn find_manifest_entry<'a>(
    index: &'a ManifestLookupIndex,
    object_id: &str,
    remote_id: Option<&str>,
    title: Option<&str>,
) -> Option<&'a ManifestGameEntry> {
    let candidates = [Some(object_id), remote_id, title]
        .into_iter()
        .flatten()
        .filter(|candidate| !candidate.is_empty())
        .collect::<Vec<_>>();

    for candidate in &candidates {
        if let Some(entry) = index.manifest.games.get(*candidate) {
            return Some(entry);
        }
    }

    for candidate in candidates {
        let normalized_candidate = normalize_manifest_key(candidate);
        if let Some(entry) = index
            .normalized_games
            .get(&normalized_candidate)
            .and_then(|key| index.manifest.games.get(key))
        {
            return Some(entry);
        }
    }

    None
}
