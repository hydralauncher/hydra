use super::types::{
    CloudSaveGameId, CloudSaveRule, CloudSaveRuleCondition, GameSaveRules, ManifestFileRule,
    ManifestGameEntry, RecompilationSaveRule, SaveRuleHints,
};
use crate::cloud_save::identity::build_rule_id;

const FILE_RULE_KIND: &str = "file";
const DIRECTORY_RULE_KIND: &str = "dir";
const LUDUSAVI_RULE_SOURCE: &str = "ludusavi";
const RECOMPILATION_RULE_SOURCE: &str = "recomp";

pub(crate) fn infer_rule_kind(raw_path: &str) -> &'static str {
    if raw_path
        .chars()
        .any(|character| matches!(character, '*' | '?' | '[' | '{' | ']'))
    {
        return FILE_RULE_KIND;
    }
    if raw_path.ends_with('/') {
        return DIRECTORY_RULE_KIND;
    }
    let base_name = raw_path.rsplit('/').next().unwrap_or(raw_path);
    if base_name.contains('.') {
        FILE_RULE_KIND
    } else {
        DIRECTORY_RULE_KIND
    }
}

fn build_rule(file: &ManifestFileRule) -> CloudSaveRule {
    let mut rule = CloudSaveRule {
        rule_id: String::new(),
        kind: infer_rule_kind(&file.raw_path).to_string(),
        raw_path: file.raw_path.clone(),
        source: LUDUSAVI_RULE_SOURCE.to_string(),
        tags: file.tags.clone(),
        preferred_path: None,
        when: file
            .when
            .iter()
            .map(|condition| CloudSaveRuleCondition {
                os: condition.os.clone(),
                store: condition.store.clone(),
            })
            .collect(),
    };
    rule.rule_id = build_rule_id(&rule);
    rule
}

fn build_recompilation_rule(entry: &RecompilationSaveRule) -> CloudSaveRule {
    let kind = if entry.kind == DIRECTORY_RULE_KIND {
        DIRECTORY_RULE_KIND
    } else {
        FILE_RULE_KIND
    };
    let mut rule = CloudSaveRule {
        rule_id: String::new(),
        kind: kind.to_string(),
        raw_path: entry.raw_path.clone(),
        source: RECOMPILATION_RULE_SOURCE.to_string(),
        tags: entry.tags.clone(),
        preferred_path: entry.preferred_path.clone(),
        when: entry.when.clone(),
    };
    rule.rule_id = build_rule_id(&rule);
    rule
}

fn rule_source_revision(rules: &[CloudSaveRule]) -> String {
    let mut revision_ids = rules
        .iter()
        .map(|rule| rule.rule_id.as_str())
        .collect::<Vec<_>>();
    revision_ids.sort();
    blake3::hash(revision_ids.join("\n").as_bytes())
        .to_hex()
        .to_string()
}

pub fn build_game_save_rules(
    shop: String,
    object_id: String,
    entry: Option<&ManifestGameEntry>,
    hints: SaveRuleHints,
) -> GameSaveRules {
    let manifest_key = entry.map(|entry| entry.manifest_key.clone());

    let rules = entry.map_or_else(Vec::new, |entry| {
        entry.files.iter().map(build_rule).collect()
    });

    GameSaveRules {
        game_id: CloudSaveGameId { shop, object_id },
        manifest_key,
        rule_source_revision: rule_source_revision(&rules),
        rules,
        hints,
    }
}

pub fn build_recompilation_save_rules(
    shop: String,
    object_id: String,
    entries: &[RecompilationSaveRule],
) -> GameSaveRules {
    let rules = entries
        .iter()
        .map(build_recompilation_rule)
        .collect::<Vec<_>>();

    GameSaveRules {
        game_id: CloudSaveGameId { shop, object_id },
        manifest_key: None,
        rule_source_revision: rule_source_revision(&rules),
        rules,
        hints: SaveRuleHints::default(),
    }
}
