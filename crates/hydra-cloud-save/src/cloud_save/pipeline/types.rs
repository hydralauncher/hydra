use serde::{Deserialize, Serialize};

use crate::cloud_save::hashing::LocalFileHashCacheEntry;
use crate::cloud_save::manifest::types::{CloudSaveRule, RecompilationSaveRule};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildLocalGameSnapshotPipelineInput {
    pub shop: String,
    pub object_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    pub user_data_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    pub platform: String,
    pub home_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documents_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_data_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wine_prefix_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_path: Option<String>,
    pub environment_id: String,
    pub hash_cache: Vec<LocalFileHashCacheEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_rules: Option<Vec<CloudSaveRule>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recompilation_rules: Option<Vec<RecompilationSaveRule>>,
}
