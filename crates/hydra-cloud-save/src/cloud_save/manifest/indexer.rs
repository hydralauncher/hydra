use std::collections::HashSet;
use std::fmt;

use anyhow::{Context, Result};
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, Visitor};
use serde_yaml_ng::{Mapping, Value};

use super::lookup::{EntrySpan, ManifestLookupIndex};
use super::types::{ManifestFileRule, ManifestGameEntry, ManifestRuleCondition};
use crate::constants::MANIFEST_INDEX_VERSION;

fn string_value(value: &Value) -> Option<String> {
    value.as_str().map(ToString::to_string)
}

fn mapping_value<'a>(mapping: &'a Mapping, key: &str) -> Option<&'a Value> {
    mapping.get(Value::String(key.to_string()))
}

fn read_tags(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_sequence)
        .map(|items| items.iter().filter_map(string_value).collect())
        .unwrap_or_default()
}

fn read_conditions(value: Option<&Value>) -> Vec<ManifestRuleCondition> {
    value
        .and_then(Value::as_sequence)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let mapping = item.as_mapping()?;
                    let os = mapping_value(mapping, "os").and_then(string_value);
                    let store = mapping_value(mapping, "store").and_then(string_value);
                    (os.is_some() || store.is_some()).then_some(ManifestRuleCondition { os, store })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn map_game_entry(manifest_key: &str, value: &Value) -> Option<ManifestGameEntry> {
    let game = value.as_mapping()?;
    let files = mapping_value(game, "files")?.as_mapping()?;
    let files = files
        .iter()
        .filter_map(|(raw_path, metadata)| {
            let raw_path = string_value(raw_path)?;
            let metadata = metadata.as_mapping();
            Some(ManifestFileRule {
                raw_path,
                tags: metadata
                    .map(|m| read_tags(mapping_value(m, "tags")))
                    .unwrap_or_default(),
                when: metadata
                    .map(|m| read_conditions(mapping_value(m, "when")))
                    .unwrap_or_default(),
            })
        })
        .collect::<Vec<_>>();

    (!files.is_empty()).then_some(ManifestGameEntry {
        manifest_key: manifest_key.to_string(),
        files,
    })
}

pub struct BuiltManifestIndex {
    pub content: Vec<u8>,
    pub lookup: ManifestLookupIndex,
}

#[derive(Default)]
struct ManifestIndexWriter {
    content: Vec<u8>,
    games: Vec<(String, EntrySpan)>,
}

impl ManifestIndexWriter {
    fn open(&mut self, source_url: &str, fetched_at: i64) -> serde_json::Result<()> {
        let version = MANIFEST_INDEX_VERSION;
        self.content.extend_from_slice(
            format!(r#"{{"version":{version},"fetchedAt":{fetched_at},"sourceUrl":"#).as_bytes(),
        );
        serde_json::to_writer(&mut self.content, source_url)?;
        self.content.extend_from_slice(br#","games":{"#);
        Ok(())
    }

    fn push(&mut self, entry: ManifestGameEntry) -> serde_json::Result<()> {
        if !self.games.is_empty() {
            self.content.push(b',');
        }
        serde_json::to_writer(&mut self.content, &entry.manifest_key)?;
        self.content.push(b':');
        let offset = self.content.len();
        serde_json::to_writer(&mut self.content, &entry)?;
        let span = EntrySpan {
            offset: offset as u64,
            length: (self.content.len() - offset) as u32,
        };
        self.games.push((entry.manifest_key, span));
        Ok(())
    }

    fn finish(mut self) -> BuiltManifestIndex {
        self.content.extend_from_slice(b"}}");
        BuiltManifestIndex {
            content: self.content,
            lookup: ManifestLookupIndex::new(
                self.games.iter().map(|(key, span)| (key.as_str(), *span)),
            ),
        }
    }
}

impl<'de> DeserializeSeed<'de> for &mut ManifestIndexWriter {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for &mut ManifestIndexWriter {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a YAML map at the root")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut root: A) -> Result<(), A::Error> {
        let mut seen = HashSet::new();
        while let Some(key) = root.next_key::<Value>()? {
            let value = root.next_value::<Value>()?;
            if let Some(entry) = key.as_str().and_then(|key| map_game_entry(key, &value)) {
                self.push(entry).map_err(A::Error::custom)?;
            }
            if !seen.insert(key) {
                return Err(A::Error::custom("duplicate entry in the manifest"));
            }
        }
        Ok(())
    }
}

pub fn build_manifest_index(
    raw_yaml: &str,
    source_url: &str,
    fetched_at: i64,
) -> Result<BuiltManifestIndex> {
    let mut writer = ManifestIndexWriter::default();
    writer.open(source_url, fetched_at)?;
    writer
        .deserialize(serde_yaml_ng::Deserializer::from_str(raw_yaml))
        .with_context(|| format!("Failed to parse cloud save manifest from {source_url}"))?;
    Ok(writer.finish())
}
