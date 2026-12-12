use serde::{Deserialize, Serialize};

use crate::cloud_save::manifest::types::{CloudSaveRule, CloudSaveRuleCondition};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveSaveRulesInput {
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
    pub rules: Vec<CloudSaveRule>,
}

pub struct PathResolutionContext {
    pub shop: String,
    pub object_id: String,
    pub platform: String,
    pub home_dir: String,
    pub os_username: String,
    pub documents_dir: Option<String>,
    pub app_data_dir: Option<String>,
    pub local_app_data_dir: Option<String>,
    pub public_dir: Option<String>,
    pub program_data_dir: Option<String>,
    pub windows_dir: Option<String>,
    pub saved_games_dir: Option<String>,
    pub xdg_data_dir: Option<String>,
    pub xdg_config_dir: Option<String>,
    pub install_dir: Option<String>,
    pub wine_prefix_path: Option<String>,
    pub windows_compatibility: bool,
    pub derived_steam_root: Option<String>,
    pub configured_steam_root: Option<String>,
    pub store_user_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedCloudSavePath {
    pub path: String,
    pub case_sensitive: bool,
    pub dynamic: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_root: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedCloudSaveRule {
    pub rule_id: String,
    pub kind: String,
    pub raw_path: String,
    pub source: String,
    pub tags: Vec<String>,
    pub when: Vec<CloudSaveRuleCondition>,
    pub resolved_paths: Vec<ResolvedCloudSavePath>,
    pub unresolved_tokens: Vec<String>,
}
