use serde::{Deserialize, Serialize};

use crate::cloud_save::identity::UserLocationCoverage;
use crate::cloud_save::manifest::types::CloudSaveRuleCondition;
use crate::cloud_save::path_resolution::ResolvedCloudSavePath;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedCloudSaveFile {
    pub absolute_path: String,
    pub relative_path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedCloudSavePath {
    pub candidate_id: String,
    pub resolved_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_user_id: Option<String>,
    pub case_sensitive: bool,
    pub files: Vec<ScannedCloudSaveFile>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedCloudSaveRule {
    pub rule_id: String,
    pub kind: String,
    pub raw_path: String,
    pub source: String,
    pub tags: Vec<String>,
    pub when: Vec<CloudSaveRuleCondition>,
    pub resolved_paths: Vec<ResolvedCloudSavePath>,
    pub unresolved_tokens: Vec<String>,
    pub scanned_paths: Vec<ScannedCloudSavePath>,
    pub coverage: Vec<UserLocationCoverage>,
}
