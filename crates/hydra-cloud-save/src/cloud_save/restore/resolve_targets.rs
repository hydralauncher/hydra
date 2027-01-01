use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::cloud_save::error::Error;
use crate::cloud_save::hashing::batch::hash_files;
use crate::cloud_save::identity::{is_safe_capture, normalize_rule_path, SnapshotVariant};
use crate::cloud_save::manifest::types::CloudSaveRule;
use crate::cloud_save::path_resolution::{
    build_context, capture_store_user_with_components, capture_template, glob_base_path,
    path_is_foreign_environment, resolve_path, resolve_restore_root, rule_is_applicable,
    target_matches_rule, PathResolutionContext, ResolveSaveRulesInput,
};

use super::metadata::parse_last_modified_at;
use super::types::{
    BlockedRestoreFile, ResolveRestoreTargetsInput, ResolveRestoreTargetsResult,
    ResolvedRestoreTarget, RestoreManifestFile,
};
use super::validation::{
    validate_hash, validate_relative_path, validate_size, validate_windows_relative_path,
};

fn join_path(root: &str, relative_path: &str) -> String {
    format!(
        "{}/{}",
        root.trim_end_matches(['/', '\\']),
        relative_path.trim_start_matches(['/', '\\'])
    )
    .replace('\\', "/")
}

fn validate_file(file: &RestoreManifestFile, windows_semantics: bool) -> Result<(), String> {
    if file.variant_id.len() != 64
        || !file.variant_id.bytes().all(|byte| byte.is_ascii_hexdigit())
        || file.raw_path.is_empty()
        || normalize_rule_path(&file.raw_path) != file.raw_path
    {
        return Err("cloud_save_invalid_restore_identity".to_string());
    }
    validate_relative_path(&file.relative_path)?;
    if windows_semantics {
        validate_windows_relative_path(&file.relative_path)?;
    }
    validate_hash(&file.hash)?;
    validate_size(file.size_bytes)?;
    parse_last_modified_at(&file.last_modified_at).map(|_| ())
}

fn validate_variant(variant: &SnapshotVariant, shop: &str) -> Result<(), String> {
    if variant.variant_id.len() != 64
        || !variant
            .variant_id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("cloud_save_invalid_restore_variant".to_string());
    }
    match variant.kind.as_str() {
        "default" if variant.steam_id64.is_none() && variant.concrete_folder_id.is_none() => Ok(()),
        "steam-account"
            if shop == "steam"
                && variant.concrete_folder_id.is_none()
                && variant.steam_id64.as_deref().is_some_and(|value| {
                    value.len() == 17 && value.bytes().all(|byte| byte.is_ascii_digit())
                }) =>
        {
            Ok(())
        }
        "opaque-folder"
            if variant.steam_id64.is_none()
                && variant
                    .concrete_folder_id
                    .as_deref()
                    .is_some_and(is_safe_capture) =>
        {
            Ok(())
        }
        _ => Err("cloud_save_invalid_restore_variant".to_string()),
    }
}

pub(crate) fn canonical_target_key(path: &str, case_sensitive: bool) -> String {
    let mut existing = PathBuf::from(path);
    let mut missing = Vec::new();
    while !existing.exists() {
        let Some(name) = existing.file_name().map(|name| name.to_os_string()) else {
            break;
        };
        missing.push(name);
        if !existing.pop() {
            break;
        }
    }

    let mut canonical = std::fs::canonicalize(&existing).unwrap_or(existing);
    for segment in missing.into_iter().rev() {
        canonical.push(segment);
    }
    let normalized = canonical.to_string_lossy().replace('\\', "/");
    if case_sensitive {
        normalized
    } else {
        normalized.to_lowercase()
    }
}

fn target_is_within_root(target: &str, root: &str, case_sensitive: bool) -> bool {
    let target = canonical_target_key(target, case_sensitive);
    let root = canonical_target_key(root, case_sensitive);
    target == root || target.starts_with(&format!("{}/", root.trim_end_matches('/')))
}

fn identity_key(file: &RestoreManifestFile) -> String {
    format!(
        "{}\0{}\0{}",
        file.variant_id, file.raw_path, file.relative_path
    )
}

fn blocked(file: RestoreManifestFile, reason: &str) -> BlockedRestoreFile {
    BlockedRestoreFile {
        variant_id: file.variant_id,
        raw_path: file.raw_path,
        relative_path: file.relative_path,
        hash: file.hash,
        size_bytes: file.size_bytes,
        last_modified_at: file.last_modified_at,
        reason: reason.to_string(),
    }
}

fn concrete_user_values(variant: &SnapshotVariant) -> Result<Vec<String>, &'static str> {
    match variant.kind.as_str() {
        "default" => Ok(Vec::new()),
        "opaque-folder" => Ok(vec![variant
            .concrete_folder_id
            .clone()
            .ok_or("blocked-user-ambiguous")?]),
        "steam-account" => Ok(vec![variant
            .steam_id64
            .clone()
            .ok_or("blocked-user-ambiguous")?]),
        _ => Err("blocked-user-ambiguous"),
    }
}

fn bind_store_user(raw_rule: &str, value: &str) -> String {
    raw_rule
        .replace("*<storeUserId>", value)
        .replace("<storeUserId>*", value)
        .replace("<storeUserId>", value)
}

fn has_glob(raw_rule: &str) -> bool {
    raw_rule
        .chars()
        .any(|character| matches!(character, '*' | '?' | '[' | '{'))
}

fn captured_store_user_location_exists(
    raw_path: &str,
    resolved_path: &str,
    concrete_path: &str,
    expected_user_id: &str,
    case_sensitive: bool,
    terminal_is_file: bool,
) -> bool {
    let Some(template) = capture_template(raw_path, resolved_path) else {
        return false;
    };
    let Some(capture) =
        capture_store_user_with_components(&template, concrete_path, case_sensitive)
    else {
        return false;
    };
    let user_matches = if case_sensitive {
        capture.value == expected_user_id
    } else {
        capture.value.to_lowercase() == expected_user_id.to_lowercase()
    };
    user_matches
        && capture.component_offsets_from_end.iter().all(|offset| {
            Path::new(concrete_path)
                .ancestors()
                .nth(*offset)
                .is_some_and(|location| {
                    if *offset == 0 && terminal_is_file {
                        location.is_file()
                    } else {
                        location.is_dir()
                    }
                })
        })
}

fn epic_store_user_location_exists(
    raw_path: &str,
    root_rule: &str,
    root: &str,
    target: &str,
    expected_user_id: &str,
    context: &PathResolutionContext,
    directory: bool,
    target_directory: bool,
) -> bool {
    let root_token_count = root_rule.matches("<storeUserId>").count();
    let full_token_count = raw_path.matches("<storeUserId>").count();
    if full_token_count == 0 {
        return false;
    }
    if root_token_count > 0
        && !captured_store_user_location_exists(
            root_rule,
            root,
            root,
            expected_user_id,
            context.platform == "linux" && !context.windows_compatibility,
            !directory,
        )
    {
        return false;
    }
    if root_token_count == full_token_count {
        return true;
    }

    // A glob before the user token leaves it outside the restore root. A file
    // rule matches the target; a directory rule matches one of its ancestors.
    let concrete_paths = if target_directory {
        Path::new(target)
            .parent()
            .into_iter()
            .flat_map(|parent| parent.ancestors())
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .collect::<Vec<_>>()
    } else {
        vec![target.to_string()]
    };
    resolve_path(raw_path, context)
        .paths
        .iter()
        .any(|candidate| {
            concrete_paths.iter().any(|concrete_path| {
                captured_store_user_location_exists(
                    raw_path,
                    &candidate.path,
                    concrete_path,
                    expected_user_id,
                    candidate.case_sensitive,
                    !target_directory,
                )
            })
        })
}

fn resolve_restore_targets_inner(
    input: ResolveRestoreTargetsInput,
) -> Result<ResolveRestoreTargetsResult, Error> {
    let context = build_context(&ResolveSaveRulesInput {
        shop: input.shop.clone(),
        object_id: input.object_id.clone(),
        platform: input.platform.clone(),
        home_dir: input.home_dir,
        documents_dir: input.documents_dir,
        app_data_dir: input.app_data_dir,
        executable_path: input.executable_path,
        wine_prefix_path: input.wine_prefix_path,
        steam_path: input.steam_path,
        // Only their raw paths are read: `<base>` probing must find the same
        // install folder discovery found.
        rules: input
            .approved_rules
            .iter()
            .map(|rule| CloudSaveRule {
                rule_id: String::new(),
                kind: rule.kind.clone(),
                raw_path: rule.raw_path.clone(),
                source: rule.source.clone(),
                tags: Vec::new(),
                when: rule.when.clone(),
                preferred_path: rule.preferred_path.clone(),
            })
            .collect(),
    })
    .map_err(Error::from_reason)?;
    let case_sensitive = context.platform == "linux" && !context.windows_compatibility;
    let windows_semantics = context.platform == "windows" || context.windows_compatibility;

    let mut variants = HashMap::new();
    for variant in input.variants {
        validate_variant(&variant, &input.shop).map_err(Error::from_reason)?;
        if variants
            .insert(variant.variant_id.clone(), variant)
            .is_some()
        {
            return Err(Error::from_reason("cloud_save_duplicate_restore_variant"));
        }
    }

    let approved = input
        .approved_rules
        .into_iter()
        .filter(|rule| !rule.kind.is_empty() && !rule.raw_path.is_empty())
        .collect::<Vec<_>>();
    let mut candidates = Vec::<(ResolvedRestoreTarget, RestoreManifestFile)>::new();
    let mut blocked_files = Vec::new();
    let mut deferred_files = Vec::new();
    let mut identities = HashSet::new();
    let mut used_variants = HashSet::new();

    for file in input.files {
        validate_file(&file, windows_semantics).map_err(Error::from_reason)?;
        if !identities.insert(identity_key(&file)) {
            return Err(Error::from_reason("cloud_save_duplicate_restore_identity"));
        }
        let Some(variant) = variants.get(&file.variant_id) else {
            return Err(Error::from_reason("cloud_save_restore_variant_not_found"));
        };
        used_variants.insert(file.variant_id.clone());

        let rules = approved
            .iter()
            .filter(|rule| normalize_rule_path(&rule.raw_path) == file.raw_path)
            .collect::<Vec<_>>();
        if rules.is_empty() {
            blocked_files.push(blocked(file, "blocked-rule-unavailable"));
            continue;
        }
        let rules = rules
            .into_iter()
            .filter(|rule| {
                rule_is_applicable(&rule.when, &context)
                    && !path_is_foreign_environment(&rule.raw_path, &context)
            })
            .collect::<Vec<_>>();
        if rules.is_empty() {
            deferred_files.push(blocked(file, "foreign-environment"));
            continue;
        }
        if variant.kind == "default" && file.raw_path.contains("<storeUserId>") {
            blocked_files.push(blocked(file, "blocked-user-ambiguous"));
            continue;
        }
        if variant.kind != "default" && !file.raw_path.contains("<storeUserId>") {
            blocked_files.push(blocked(file, "blocked-user-ambiguous"));
            continue;
        }

        let user_values = match concrete_user_values(variant) {
            Ok(values) => values,
            Err(reason) => {
                blocked_files.push(blocked(file, reason));
                continue;
            }
        };

        let mut resolved_targets = Vec::new();
        let mut rejected_incomplete_relative_path = false;
        for rule in rules {
            let directory = rule.kind == "dir" || has_glob(&rule.raw_path);
            let root_rule = if has_glob(&rule.raw_path) {
                glob_base_path(&rule.raw_path).unwrap_or_else(|| rule.raw_path.clone())
            } else {
                rule.raw_path.clone()
            };
            let concrete_values = if variant.kind == "default" {
                vec![None]
            } else {
                user_values.iter().map(Some).collect()
            };
            let mut resolved_roots = Vec::new();
            let preferred_path = rule.preferred_path.as_ref().filter(|preferred_path| {
                variant.kind == "default"
                    || user_values.iter().any(|value| {
                        preferred_path
                            .replace('\\', "/")
                            .split('/')
                            .any(|segment| segment == value)
                    })
            });
            if let Some(preferred_path) = preferred_path {
                resolved_roots.push((preferred_path.replace('\\', "/"), None));
            }
            for user_value in concrete_values {
                if preferred_path.is_some() {
                    break;
                }
                let concrete_rule = user_value
                    .map(|value| bind_store_user(&root_rule, value))
                    .unwrap_or_else(|| root_rule.clone());
                let concrete_target_rule = user_value
                    .map(|value| bind_store_user(&rule.raw_path, value))
                    .unwrap_or_else(|| rule.raw_path.clone());
                let resolved_root = resolve_restore_root(
                    &concrete_rule,
                    &concrete_target_rule,
                    &context,
                    directory,
                    rule.kind == "dir",
                    std::slice::from_ref(&file.relative_path),
                );
                if resolved_root
                    .as_ref()
                    .is_err_and(|error| error == "cloud_save_restore_relative_path_incomplete")
                {
                    rejected_incomplete_relative_path = true;
                }
                if let Ok(root) = resolved_root {
                    let concrete_rule = has_glob(&rule.raw_path)
                        .then(|| resolve_path(&concrete_target_rule, &context).paths);
                    resolved_roots.push((root, concrete_rule));
                }
            }

            for (root, concrete_rule) in resolved_roots {
                let target_path = if directory {
                    join_path(&root, &file.relative_path)
                } else {
                    root.clone()
                };
                if context.shop.eq_ignore_ascii_case("epic")
                    && variant.kind == "opaque-folder"
                    && !epic_store_user_location_exists(
                        &rule.raw_path,
                        &root_rule,
                        &root,
                        &target_path,
                        variant.concrete_folder_id.as_deref().unwrap_or_default(),
                        &context,
                        directory,
                        rule.kind == "dir",
                    )
                {
                    continue;
                }
                if concrete_rule.as_ref().is_some_and(|candidates| {
                    !target_matches_rule(candidates, &target_path, rule.kind == "dir")
                }) {
                    rejected_incomplete_relative_path = true;
                    continue;
                }
                let restore_root_path = if directory {
                    root
                } else {
                    Path::new(&target_path)
                        .parent()
                        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_default()
                };
                if !restore_root_path.is_empty()
                    && target_is_within_root(&target_path, &restore_root_path, case_sensitive)
                {
                    resolved_targets.push((target_path, restore_root_path));
                }
            }
        }

        resolved_targets.sort_by(|left, right| {
            canonical_target_key(&left.0, case_sensitive)
                .cmp(&canonical_target_key(&right.0, case_sensitive))
                .then_with(|| {
                    Path::new(&right.1)
                        .components()
                        .count()
                        .cmp(&Path::new(&left.1).components().count())
                })
        });
        resolved_targets.dedup_by(|left, right| {
            canonical_target_key(&left.0, case_sensitive)
                == canonical_target_key(&right.0, case_sensitive)
        });
        if resolved_targets.is_empty() {
            blocked_files.push(blocked(
                file,
                if rejected_incomplete_relative_path {
                    "blocked-relative-path-incomplete"
                } else {
                    "blocked-user-not-found"
                },
            ));
            continue;
        }
        if resolved_targets.len() > 1 {
            blocked_files.push(blocked(file, "blocked-target-ambiguous"));
            continue;
        }

        let (target_path, restore_root_path) = resolved_targets.remove(0);
        let observed = hash_files(vec![target_path.clone()], vec![])
            .ok()
            .and_then(|mut result| result.files.pop())
            .map(|file| (file.hash, file.size_bytes, file.last_modified_at));
        let action = if observed
            .as_ref()
            .is_some_and(|(hash, _, _)| hash == &file.hash)
        {
            "skip-identical"
        } else if Path::new(&target_path).exists() {
            "replace"
        } else {
            "create"
        };
        let (observed_hash, observed_size_bytes, observed_last_modified_at) = observed
            .map(|(hash, size_bytes, last_modified_at)| {
                (Some(hash), Some(size_bytes), Some(last_modified_at))
            })
            .unwrap_or((None, None, None));
        candidates.push((
            ResolvedRestoreTarget {
                variant_id: file.variant_id.clone(),
                raw_path: file.raw_path.clone(),
                relative_path: file.relative_path.clone(),
                target_path,
                restore_root_path,
                hash: file.hash.clone(),
                size_bytes: file.size_bytes,
                last_modified_at: file.last_modified_at.clone(),
                action: action.to_string(),
                observed_hash,
                observed_size_bytes,
                observed_last_modified_at,
            },
            file,
        ));
    }

    if used_variants.len() != variants.len() {
        return Err(Error::from_reason("cloud_save_unused_restore_variant"));
    }

    let mut counts = HashMap::new();
    for (target, _) in &candidates {
        *counts
            .entry(canonical_target_key(&target.target_path, case_sensitive))
            .or_insert(0usize) += 1;
    }
    let mut actions = Vec::new();
    for (target, file) in candidates {
        if counts
            .get(&canonical_target_key(&target.target_path, case_sensitive))
            .copied()
            .unwrap_or_default()
            > 1
        {
            blocked_files.push(blocked(file, "blocked-target-ambiguous"));
        } else {
            actions.push(target);
        }
    }
    actions.sort_by_key(|file| {
        format!(
            "{}\0{}\0{}",
            file.variant_id, file.raw_path, file.relative_path
        )
    });
    blocked_files.sort_by_key(|file| {
        format!(
            "{}\0{}\0{}",
            file.variant_id, file.raw_path, file.relative_path
        )
    });
    deferred_files.sort_by_key(|file| {
        format!(
            "{}\0{}\0{}",
            file.variant_id, file.raw_path, file.relative_path
        )
    });

    Ok(ResolveRestoreTargetsResult {
        actions,
        blocked: blocked_files,
        deferred: deferred_files,
    })
}

pub async fn resolve_restore_targets(
    input: ResolveRestoreTargetsInput,
) -> Result<ResolveRestoreTargetsResult, Error> {
    tokio::task::spawn_blocking(move || resolve_restore_targets_inner(input))
        .await
        .map_err(|_| Error::from_reason("cloud_save_restore_plan_task_failed"))?
}
