use crate::cloud_save::manifest::types::CloudSaveRule;

use super::applicability::{
    path_is_foreign_environment, rule_is_applicable, FOREIGN_ENVIRONMENT_TOKEN,
};
use super::resolve_path::resolve_path;
use super::types::{PathResolutionContext, ResolvedCloudSaveRule};

pub fn resolve_rules(
    rules: Vec<CloudSaveRule>,
    context: &PathResolutionContext,
) -> Vec<ResolvedCloudSaveRule> {
    rules
        .into_iter()
        .map(|rule| {
            if !rule_is_applicable(&rule.when, context)
                || path_is_foreign_environment(&rule.raw_path, context)
            {
                return ResolvedCloudSaveRule {
                    rule_id: rule.rule_id,
                    kind: rule.kind,
                    raw_path: rule.raw_path,
                    source: rule.source,
                    tags: rule.tags,
                    when: rule.when,
                    resolved_paths: vec![],
                    unresolved_tokens: vec![FOREIGN_ENVIRONMENT_TOKEN.to_string()],
                };
            }
            let mut resolved = resolve_path(&rule.raw_path, context);
            // A rule that carries its local folder (custom paths, ports whose save folder
            // differs per OS) is scanned there; its raw path only names it. The scanner
            // matches glob patterns, so a port's literal folder is escaped; custom paths
            // keep their raw form because overlap checks compare them as plain paths.
            if let Some(preferred_path) = &rule.preferred_path {
                resolved.paths = vec![super::types::ResolvedCloudSavePath {
                    path: if rule.raw_path.starts_with("<custom>") {
                        preferred_path.replace('\\', "/")
                    } else {
                        super::tokens::literal(preferred_path)
                    },
                    case_sensitive: context.platform == "linux" && !context.windows_compatibility,
                    dynamic: false,
                    scan_root: None,
                }];
                resolved.unresolved_tokens.clear();
            }
            ResolvedCloudSaveRule {
                rule_id: rule.rule_id,
                kind: rule.kind,
                raw_path: rule.raw_path,
                source: rule.source,
                tags: rule.tags,
                when: rule.when,
                resolved_paths: resolved.paths,
                unresolved_tokens: resolved.unresolved_tokens,
            }
        })
        .collect()
}
