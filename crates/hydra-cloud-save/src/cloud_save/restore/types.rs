use serde::{Deserialize, Serialize};

use crate::cloud_save::identity::SnapshotVariant;
use crate::cloud_save::manifest::types::CloudSaveRuleCondition;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreManifestFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovedRestoreRule {
    pub kind: String,
    pub raw_path: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_path: Option<String>,
    pub when: Vec<CloudSaveRuleCondition>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveRestoreTargetsInput {
    pub shop: String,
    pub object_id: String,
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
    pub approved_rules: Vec<ApprovedRestoreRule>,
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<RestoreManifestFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedRestoreTarget {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_size_bytes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_last_modified_at: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedRestoreFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: f64,
    pub last_modified_at: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveRestoreTargetsResult {
    pub actions: Vec<ResolvedRestoreTarget>,
    pub blocked: Vec<BlockedRestoreFile>,
    pub deferred: Vec<BlockedRestoreFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyDownloadedRestoreFileResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RestoreTargetAction {
    Restore,
    Skip,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceRestoreTarget {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub last_modified_at: String,
    pub action: RestoreTargetAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_hash: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResultFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub last_modified_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSkippedFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub last_modified_at: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreFailedFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub last_modified_at: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreMetadataFailure {
    pub path: String,
    pub kind: String,
    pub reason: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceRestoreTargetsResult {
    pub restored_files: Vec<RestoreResultFile>,
    pub skipped_files: Vec<RestoreSkippedFile>,
    pub failed_files: Vec<RestoreFailedFile>,
    pub metadata_failures: Vec<RestoreMetadataFailure>,
    pub updated_directory_count: u32,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLocalSaveTarget {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub target_path: String,
    pub restore_root_path: String,
    pub expected_hash: String,
    pub expected_size_bytes: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedLocalSaveFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLocalSaveTargetsResult {
    pub deleted_files: Vec<DeletedLocalSaveFile>,
    pub deleted_directories: Vec<String>,
    pub cleanup_failure_count: u32,
}
