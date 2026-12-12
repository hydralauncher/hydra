use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestRuleCondition {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFileRule {
    pub raw_path: String,
    pub tags: Vec<String>,
    pub when: Vec<ManifestRuleCondition>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestGameEntry {
    pub manifest_key: String,
    pub files: Vec<ManifestFileRule>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestIndex {
    pub version: u8,
    pub fetched_at: i64,
    pub source_url: String,
    pub games: IndexMap<String, ManifestGameEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetSaveRulesForGameInput {
    pub shop: String,
    pub object_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_id: Option<String>,
    pub user_data_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recompilation_rules: Option<Vec<RecompilationSaveRule>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecompilationSaveRule {
    pub raw_path: String,
    pub kind: String,
    pub tags: Vec<String>,
    pub when: Vec<CloudSaveRuleCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSaveGameId {
    pub shop: String,
    pub object_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSaveRuleCondition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSaveRule {
    pub rule_id: String,
    pub kind: String,
    pub raw_path: String,
    pub source: String,
    pub tags: Vec<String>,
    pub when: Vec<CloudSaveRuleCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_path: Option<String>,
}

/// Where the game installs, from the per-game save rules endpoint: Steam's
/// `installdir` and Ludusavi's install folder names, and the launch
/// executables relative to the install folder (lowercase, `/`). Path
/// resolution uses them to find `<base>` from the executable path.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRuleHints {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub install_dirs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub executables: Vec<String>,
}

impl SaveRuleHints {
    pub fn is_empty(&self) -> bool {
        self.install_dirs.is_empty() && self.executables.is_empty()
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSaveRules {
    pub game_id: CloudSaveGameId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_key: Option<String>,
    pub rule_source_revision: String,
    pub rules: Vec<CloudSaveRule>,
    #[serde(default, skip_serializing_if = "SaveRuleHints::is_empty")]
    pub hints: SaveRuleHints,
}
