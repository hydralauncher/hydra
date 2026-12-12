use serde::{Deserialize, Serialize};

use crate::cloud_save::hashing::LocalFileHashCacheEntry;
use crate::cloud_save::identity::{LocalResolutionBindings, SnapshotVariant, UserLocationCoverage};
use crate::cloud_save::manifest::types::CloudSaveGameId;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredLocalSaveFile {
    pub variant_id: String,
    pub rule_id: String,
    pub raw_path: String,
    pub absolute_path: String,
    pub relative_path: String,
    pub local_bindings: LocalResolutionBindings,
    pub confidence: String,
    pub provenance: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildLocalGameSnapshotInput {
    pub game_id: CloudSaveGameId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_key: Option<String>,
    pub rule_source_revision: String,
    pub discovery_engine_version: u32,
    pub coverage: Vec<UserLocationCoverage>,
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<DiscoveredLocalSaveFile>,
    pub hash_cache: Vec<LocalFileHashCacheEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalGameSnapshotFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalGameSnapshotSourceFile {
    pub variant_id: String,
    pub rule_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub absolute_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub local_bindings: LocalResolutionBindings,
    pub confidence: String,
    pub provenance: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalGameSnapshotWithHash {
    pub game_id: CloudSaveGameId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_key: Option<String>,
    pub rule_source_revision: String,
    pub discovery_engine_version: u32,
    pub coverage: Vec<UserLocationCoverage>,
    pub variants: Vec<SnapshotVariant>,
    pub file_count: u32,
    pub total_size_bytes: f64,
    pub files: Vec<LocalGameSnapshotFile>,
    pub aggregate_hash: String,
    pub source_files: Vec<LocalGameSnapshotSourceFile>,
    pub hash_cache: Vec<LocalFileHashCacheEntry>,
}

#[derive(Clone, Debug)]
pub(crate) struct BuiltLocalSaveFile {
    pub variant_id: String,
    pub rule_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub absolute_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub local_bindings: LocalResolutionBindings,
    pub confidence: String,
    pub provenance: Vec<String>,
}
