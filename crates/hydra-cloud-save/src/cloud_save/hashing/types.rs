use crate::cloud_save::identity::SnapshotVariant;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotAggregateHashFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildSnapshotAggregateHashInput {
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<SnapshotAggregateHashFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileHashCacheEntry {
    pub absolute_path: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hashed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_fingerprint: Option<String>,
}

#[derive(Clone, Debug)]
pub struct HashedLocalFile {
    pub absolute_path: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub hash: String,
    pub hashed_at: String,
    pub metadata_fingerprint: Option<String>,
}

#[derive(Debug)]
pub struct HashFilesResult {
    pub files: Vec<HashedLocalFile>,
    pub hash_cache: Vec<LocalFileHashCacheEntry>,
}
