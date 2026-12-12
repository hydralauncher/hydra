//! Where each file of a snapshot would be written on this machine, through
//! the native engine's restore target resolution.

use serde::Serialize;
use serde_json::json;

use crate::cloud_save::restore::resolve_restore_targets;
use crate::context::{self, GameContext, PathContext};
use crate::ctx::Ctx;
use crate::custom_path::{self};
use crate::custom_path_store;
use crate::error::{fail, Result};
use crate::model::{CustomPath, FileIdentity, RestoreManifest, SnapshotFile};

/// One resolved target (`ResolvedRestoreTarget`).
#[derive(Clone, Debug)]
pub struct PlanAction {
    pub file: SnapshotFile,
    pub target_path: String,
    pub restore_root_path: String,
    /// "skip-identical" | "create" | "replace"
    pub action: String,
    /// What is at the target now: (hash, size, lastModifiedAt).
    pub observed: Option<(String, u64, String)>,
}

/// `ResolveRestoreTargetsResult`
#[derive(Clone, Debug, Default)]
pub struct RestorePlan {
    pub actions: Vec<PlanAction>,
    pub blocked: Vec<(SnapshotFile, String)>,
    pub deferred: Vec<(SnapshotFile, String)>,
}

/// The engine's restore types live in a private module; they are built from
/// their camelCase JSON shape instead.
pub fn native<T: serde::de::DeserializeOwned>(value: impl Serialize) -> Result<T> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|e| crate::Error::new(format!("cloud_save_native_input_invalid: {e}")))
}

/// A file as the engine's restore manifest takes it (no `stateMetadata`).
pub fn native_file_json(file: &SnapshotFile) -> serde_json::Value {
    json!({
        "variantId": file.variant_id,
        "rawPath": file.raw_path,
        "relativePath": file.relative_path,
        "hash": file.hash,
        "sizeBytes": file.size_bytes as f64,
        "lastModifiedAt": file.last_modified_at,
    })
}

fn find_file<'a>(
    files: &'a [SnapshotFile],
    variant: &str,
    raw: &str,
    relative: &str,
) -> Option<&'a SnapshotFile> {
    files
        .iter()
        .find(|f| f.variant_id == variant && f.raw_path == raw && f.relative_path == relative)
}

pub fn resolve_targets(
    ctx: &Ctx,
    manifest: &RestoreManifest,
    supplied_path_context: Option<&PathContext>,
    supplied_custom_paths: Option<&[CustomPath]>,
    savedata_title_ids: Option<&[String]>,
) -> Result<RestorePlan> {
    let game = crate::model::GameId::new(&manifest.snapshot.shop, &manifest.snapshot.object_id);
    let game_context = context::game_context(ctx, &game, None)?;
    let path_context = supplied_path_context
        .cloned()
        .unwrap_or_else(|| game_context.path_context.clone());
    let effective = GameContext {
        path_context: path_context.clone(),
        ..game_context.clone()
    };
    let emulator_game = crate::emulator::provider_kind(game_context.game.as_ref()).is_some();
    let approved = if emulator_game {
        Vec::new()
    } else {
        custom_path_store::approved_rules(ctx, &game, &effective)?
    };
    let custom_paths: Vec<CustomPath> = match supplied_custom_paths {
        Some(paths) => paths.to_vec(),
        None => {
            custom_path_store::usable_bindings(
                ctx,
                &game,
                &effective,
                Some(&approved),
                &manifest.files,
                None,
            )?
            .ready
        }
    };
    let custom_context = custom_path::context_from_path_context(&path_context);
    let effective_prefix = custom_context.wine_prefix_path.clone();
    let uses_compat = !emulator_game && path_context.uses_windows_compatibility();
    let prefix_valid = effective_prefix
        .as_deref()
        .is_some_and(context::validate_wine_prefix);
    if uses_compat && effective_prefix.is_none() {
        return fail("cloud_save_restore_prefix_unresolved");
    }
    if uses_compat && !prefix_valid {
        return fail("cloud_save_restore_prefix_invalid");
    }
    if uses_compat && custom_context.wine_user_profile_path.is_none() {
        return fail("cloud_save_restore_profile_unresolved");
    }

    let rule_json = |r: &crate::cloud_save::manifest::types::CloudSaveRule| {
        let mut value = json!({
            "kind": r.kind,
            "rawPath": r.raw_path,
            "source": r.source,
            "when": r.when,
        });
        if let Some(preferred) = &r.preferred_path {
            value["preferredPath"] = json!(preferred);
        }
        value
    };
    let mut rules: Vec<serde_json::Value> = approved.iter().map(rule_json).collect();
    rules.extend(
        custom_paths
            .iter()
            .map(custom_path_store::to_rule)
            .map(|r| rule_json(&r)),
    );

    let resolve = |files: &[&SnapshotFile], rules: &[serde_json::Value]| {
        let variants: Vec<&crate::model::SnapshotVariant> = manifest
            .variants
            .iter()
            .filter(|v| files.iter().any(|f| f.variant_id == v.variant_id))
            .collect();
        let input = native(json!({
            "shop": path_context.shop,
            "objectId": path_context.object_id,
            "platform": path_context.platform,
            "homeDir": path_context.home_dir,
            "documentsDir": path_context.documents_dir,
            "appDataDir": path_context.app_data_dir,
            "executablePath": path_context.executable_path,
            "winePrefixPath": effective_prefix,
            "steamPath": path_context.steam_path,
            "approvedRules": rules,
            "variants": variants,
            "files": files.iter().map(|f| native_file_json(f)).collect::<Vec<_>>(),
        }))?;
        Ok::<_, crate::Error>(crate::block_on(resolve_restore_targets(input))?)
    };

    let (emulator_files, normal_files): (Vec<&SnapshotFile>, Vec<&SnapshotFile>) = manifest
        .files
        .iter()
        .partition(|f| crate::emulator::is_emulator_raw_path(&f.raw_path));
    let mut results = vec![resolve(&normal_files, &rules)?];
    if !emulator_files.is_empty() {
        // Each emulator file resolves with its own rule only.
        let owned: Vec<SnapshotFile> = emulator_files.iter().map(|f| (*f).clone()).collect();
        let emulator_rules =
            crate::emulator::restore_rules(game_context.game.as_ref(), &owned, savedata_title_ids);
        for file in &emulator_files {
            let rule: Vec<serde_json::Value> = emulator_rules
                .get(&file.file_key())
                .map(|r| vec![rule_json(r)])
                .unwrap_or_default();
            results.push(resolve(&[*file], &rule)?);
        }
    }

    let lookup = |v: &str, r: &str, rel: &str| -> Result<SnapshotFile> {
        find_file(&manifest.files, v, r, rel)
            .cloned()
            .ok_or_else(|| "Resolved Cloud Save target is missing remote metadata".into())
    };
    let mut plan = RestorePlan::default();
    for result in results {
        for action in result.actions {
            let file = lookup(&action.variant_id, &action.raw_path, &action.relative_path)?;
            let observed = match (
                action.observed_hash,
                action.observed_size_bytes,
                action.observed_last_modified_at,
            ) {
                (Some(hash), Some(size), Some(modified))
                    if !hash.is_empty() && !modified.is_empty() =>
                {
                    Some((hash, size as u64, modified))
                }
                _ => None,
            };
            plan.actions.push(PlanAction {
                file,
                target_path: action.target_path,
                restore_root_path: action.restore_root_path,
                action: action.action,
                observed,
            });
        }
        for blocked in result.blocked {
            plan.blocked.push((
                lookup(
                    &blocked.variant_id,
                    &blocked.raw_path,
                    &blocked.relative_path,
                )?,
                blocked.reason,
            ));
        }
        for deferred in result.deferred {
            plan.deferred.push((
                lookup(
                    &deferred.variant_id,
                    &deferred.raw_path,
                    &deferred.relative_path,
                )?,
                deferred.reason,
            ));
        }
    }
    if emulator_files.is_empty() {
        return Ok(plan);
    }
    let case_sensitive = path_context.platform == "linux"
        && !path_context
            .executable_path
            .as_deref()
            .is_some_and(|p| p.to_lowercase().ends_with(".exe"));
    let plan = crate::emulator::block_ambiguous_targets(plan, case_sensitive);
    Ok(if emulator_game {
        crate::emulator::filter_unsafe_targets(plan, &path_context.home_dir, &path_context.platform)
    } else {
        plan
    })
}

pub fn is_unavailable_environment(error: &crate::Error) -> bool {
    matches!(
        error.message.as_str(),
        "cloud_save_restore_prefix_unresolved"
            | "cloud_save_restore_prefix_invalid"
            | "cloud_save_restore_profile_unresolved"
    )
}
