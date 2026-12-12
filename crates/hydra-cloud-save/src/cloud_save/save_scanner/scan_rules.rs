use std::collections::HashSet;
use std::path::Path;

use crate::cloud_save::identity::{local_id, UserLocationCoverage};
use crate::cloud_save::path_resolution::{
    capture_template, ResolvedCloudSaveRule, FOREIGN_ENVIRONMENT_TOKEN,
};

use super::scan_path::scan_resolved_path_with_capture;
use super::types::{ScannedCloudSavePath, ScannedCloudSaveRule};

fn store_user_capture_is_in_leaf(raw_path: &str) -> bool {
    raw_path
        .rsplit(|character| character == '/' || character == '\\')
        .next()
        .is_some_and(|leaf| leaf.contains("<storeUserId>"))
}

pub fn scan_rules(rules: Vec<ResolvedCloudSaveRule>) -> Result<Vec<ScannedCloudSaveRule>, String> {
    rules
        .into_iter()
        .map(|rule| {
            let mut selected_paths = Vec::<ScannedCloudSavePath>::new();
            let mut coverage = Vec::<UserLocationCoverage>::new();
            let user_bound = rule.raw_path.contains("<storeUserId>");
            let store_user_capture_in_leaf =
                rule.kind == "file" && store_user_capture_is_in_leaf(&rule.raw_path);
            if rule
                .unresolved_tokens
                .iter()
                .any(|token| token == FOREIGN_ENVIRONMENT_TOKEN)
            {
                coverage.push(UserLocationCoverage {
                    candidate_id: local_id(&[
                        FOREIGN_ENVIRONMENT_TOKEN,
                        &rule.rule_id,
                        &rule.raw_path,
                    ]),
                    rule_id: rule.rule_id.clone(),
                    variant_id: None,
                    raw_path: Some(rule.raw_path.clone()),
                    relative_path: None,
                    selected_root: false,
                    authority: "inferred".to_string(),
                    outcome: "foreign-environment".to_string(),
                    enumerated_completely: false,
                    warning_codes: vec![],
                });
            }

            if rule.unresolved_tokens.is_empty() {
                for candidate in &rule.resolved_paths {
                    let template = capture_template(&rule.raw_path, &candidate.path);
                    let mut scanned_paths = match scan_resolved_path_with_capture(
                        &candidate.path,
                        candidate.case_sensitive,
                        candidate.scan_root.as_deref(),
                        template.as_deref(),
                        rule.kind == "file",
                        !rule.raw_path.starts_with("<custom>"),
                    ) {
                        Ok(paths) => paths,
                        Err(error) => {
                            log::warn!(
                                "[Cloud Save] Could not check the save location {}: {error}",
                                candidate.path
                            );
                            coverage.push(UserLocationCoverage {
                                candidate_id: local_id(&[&candidate.path]),
                                rule_id: rule.rule_id.clone(),
                                variant_id: None,
                                raw_path: Some(rule.raw_path.clone()),
                                relative_path: None,
                                selected_root: false,
                                authority: "inferred".to_string(),
                                outcome: "failed".to_string(),
                                enumerated_completely: false,
                                warning_codes: vec![error
                                    .split(':')
                                    .next()
                                    .unwrap_or("cloud_save_filesystem_error")
                                    .to_string()],
                            });
                            continue;
                        }
                    };
                    if scanned_paths.is_empty() && rule.kind == "file" {
                        let exact_parent = || {
                            Path::new(&candidate.path)
                                .parent()
                                .filter(|path| path.is_dir())
                        };
                        let existing_root = if store_user_capture_in_leaf {
                            exact_parent()
                        } else {
                            candidate
                                .scan_root
                                .as_deref()
                                .map(Path::new)
                                .filter(|path| path.is_dir())
                                .or_else(exact_parent)
                        };
                        if let Some(root) = existing_root {
                            if let Ok(root) = std::fs::canonicalize(root) {
                                let resolved_path = root.to_string_lossy().replace('\\', "/");
                                scanned_paths.push(ScannedCloudSavePath {
                                    candidate_id: local_id(&[&candidate.path, &resolved_path]),
                                    resolved_path,
                                    store_user_id: None,
                                    case_sensitive: candidate.case_sensitive,
                                    files: vec![],
                                });
                            }
                        }
                    }
                    let shared_scan_root = candidate.scan_root.as_deref().and_then(|root| {
                        std::fs::canonicalize(root)
                            .ok()
                            .map(|root| root.to_string_lossy().replace('\\', "/"))
                    });
                    if scanned_paths.is_empty() {
                        coverage.push(UserLocationCoverage {
                            candidate_id: local_id(&[&candidate.path]),
                            rule_id: rule.rule_id.clone(),
                            variant_id: None,
                            raw_path: Some(rule.raw_path.clone()),
                            relative_path: None,
                            selected_root: false,
                            authority: "inferred".to_string(),
                            outcome: "confirmed-missing".to_string(),
                            enumerated_completely: true,
                            warning_codes: vec![],
                        });
                    }
                    let mut selected_concrete_root = false;
                    let mut candidate_selected_paths = Vec::new();
                    let candidate_has_files = scanned_paths
                        .iter()
                        .any(|scanned| !scanned.files.is_empty());
                    if !user_bound && candidate_has_files {
                        for item in &mut coverage {
                            item.selected_root = false;
                        }
                        selected_paths.clear();
                    }
                    for scanned in &scanned_paths {
                        let is_shared_scan_root = shared_scan_root
                            .as_ref()
                            .is_some_and(|root| root == &scanned.resolved_path);
                        let selected_root = if user_bound {
                            scanned.store_user_id.is_some() || store_user_capture_in_leaf
                        } else if !selected_paths.is_empty() && !candidate_has_files {
                            false
                        } else {
                            is_shared_scan_root || !selected_concrete_root
                        };
                        if selected_root && !is_shared_scan_root {
                            selected_concrete_root = true;
                        }
                        coverage.push(UserLocationCoverage {
                            candidate_id: scanned.candidate_id.clone(),
                            rule_id: rule.rule_id.clone(),
                            variant_id: None,
                            raw_path: Some(rule.raw_path.clone()),
                            relative_path: None,
                            selected_root,
                            authority: "inferred".to_string(),
                            outcome: "scanned".to_string(),
                            enumerated_completely: true,
                            warning_codes: vec![],
                        });

                        let coverage_only =
                            store_user_capture_in_leaf && scanned.store_user_id.is_none();
                        if selected_root && !coverage_only {
                            candidate_selected_paths.push(scanned.clone());
                        }
                    }
                    selected_paths.extend(candidate_selected_paths);

                    if !user_bound && candidate_has_files {
                        let mut seen_absolute_paths = HashSet::new();
                        let mut seen_relative_paths = HashSet::new();
                        for scanned in &mut selected_paths {
                            scanned.files.retain(|file| {
                                seen_absolute_paths.insert(file.absolute_path.clone())
                                    && seen_relative_paths.insert(file.relative_path.clone())
                            });
                        }
                        break;
                    }
                }
            }

            if user_bound {
                let mut seen = HashSet::new();
                for scanned in &mut selected_paths {
                    scanned.files.retain(|file| {
                        seen.insert((scanned.store_user_id.clone(), file.absolute_path.clone()))
                    });
                }
                selected_paths.sort_by(|left, right| {
                    left.store_user_id
                        .cmp(&right.store_user_id)
                        .then_with(|| left.resolved_path.cmp(&right.resolved_path))
                });
                selected_paths.dedup_by(|left, right| {
                    left.store_user_id == right.store_user_id
                        && left.resolved_path == right.resolved_path
                });
            }

            Ok(ScannedCloudSaveRule {
                rule_id: rule.rule_id,
                kind: rule.kind,
                raw_path: rule.raw_path,
                source: rule.source,
                tags: rule.tags,
                when: rule.when,
                resolved_paths: rule.resolved_paths,
                unresolved_tokens: rule.unresolved_tokens,
                scanned_paths: selected_paths,
                coverage,
            })
        })
        .collect()
}
