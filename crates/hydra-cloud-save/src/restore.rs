//! Brings a remote snapshot's files to disk.
//!
//! Every file is downloaded to a temp folder and verified against its hash
//! before anything on disk changes; the snapshot is checked to still be the
//! active one; then the native engine swaps the targets in with rollback.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::anchors;
use serde_json::{json, Value};

use crate::cloud_save::restore::{
    cleanup_restore_temp_snapshot, delete_local_save_targets, download_restore_blob_to_temp,
    replace_restore_targets, verify_downloaded_restore_file,
};
use crate::context::{self, GameContext, PathContext};
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::error::{fail, Error, Result};
use crate::model::{
    AnchorEntry, CustomPath, FileIdentity, GameId, RestoreManifest, SnapshotFile, SnapshotRef,
    SyncAnchor,
};
use crate::remote;
use crate::restore_plan::{self, PlanAction};
use crate::shared_targets;
use crate::snapshot::LocalSnapshot;

const MAX_CONCURRENT_RESTORE_OPERATIONS: usize = 8;

/// The stage a restore reports in its progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreStage {
    Starting,
    Resolving,
    Downloading,
    Verifying,
    ApplyingRestore,
    Completed,
}

pub type RestoreProgressFn<'a> = &'a (dyn Fn(RestoreStage, u64, u64) + Send + Sync);

#[derive(Clone, Debug, Default)]
pub struct RestoreResult {
    pub ok: bool,
    pub partial: bool,
    pub restored_files: u64,
    pub skipped_files: u64,
    pub failed_files: u64,
    pub metadata_failed_paths: u64,
    pub blocked_files: u64,
    pub unresolved_remote_entry_ids: Vec<String>,
}

pub struct RestoreContext {
    pub environment_id: String,
    pub path_context: PathContext,
}

struct Downloaded {
    file: SnapshotFile,
    temp_path: String,
}

fn download_to_temp(
    ctx: &Ctx,
    snapshot: &SnapshotRef,
    requested: &[SnapshotFile],
    progress: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<Vec<Downloaded>> {
    if requested.is_empty() {
        return Ok(Vec::new());
    }
    let urls = remote::download_urls(ctx, &snapshot.id)?;
    let requested_by_id: HashMap<String, &SnapshotFile> =
        requested.iter().map(|f| (f.file_key(), f)).collect();
    let selected: Vec<(SnapshotFile, String)> = urls
        .into_iter()
        .filter(|(f, _)| requested_by_id.contains_key(&f.file_key()))
        .collect();
    if selected.len() != requested_by_id.len() {
        return fail("Missing restore download URL file");
    }
    for (file, _) in &selected {
        let wanted = requested_by_id[&file.file_key()];
        if wanted.hash != file.hash
            || wanted.size_bytes != file.size_bytes
            || wanted.last_modified_at != file.last_modified_at
        {
            return fail("Restore download URL file does not match manifest");
        }
    }
    let temp_root = ctx.temp_dir.to_string_lossy().into_owned();
    let temp_id = format!("{}-{}", snapshot.id, snapshot.version);
    // One download per (hash, size).
    let mut groups: Vec<(String, u64, String, u64)> = Vec::new();
    let mut seen: HashMap<(String, u64), usize> = HashMap::new();
    for (file, url) in &selected {
        let key = (file.hash.clone(), file.size_bytes);
        match seen.get(&key) {
            Some(index) => groups[*index].3 += 1,
            None => {
                seen.insert(key, groups.len());
                groups.push((file.hash.clone(), file.size_bytes, url.clone(), 1));
            }
        }
    }
    let total = selected.len() as u64;
    let processed = Arc::new(AtomicU64::new(0));
    let temp_paths: HashMap<(String, u64), String> = crate::block_on(async {
        let semaphore = Arc::new(tokio::sync::Semaphore::new(
            MAX_CONCURRENT_RESTORE_OPERATIONS,
        ));
        let mut set = tokio::task::JoinSet::new();
        for (hash, size, url, count) in groups {
            let semaphore = semaphore.clone();
            let temp_id = temp_id.clone();
            let temp_root = temp_root.clone();
            set.spawn(async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|e| Error::new(e.to_string()))?;
                let path = download_restore_blob_to_temp(
                    temp_id,
                    hash.clone(),
                    size as f64,
                    url,
                    temp_root,
                )
                .await
                .map_err(Error::from)?;
                Ok::<_, Error>(((hash, size), path, count))
            });
        }
        let mut out = HashMap::new();
        let mut first_error = None;
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok((key, path, count))) => {
                    let done = processed.fetch_add(count, Ordering::SeqCst) + count;
                    progress(done, total);
                    out.insert(key, path);
                }
                Ok(Err(error)) => {
                    set.abort_all();
                    first_error.get_or_insert(error);
                }
                Err(error) if !error.is_cancelled() => {
                    first_error.get_or_insert(Error::new(error.to_string()));
                }
                Err(_) => {}
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(out),
        }
    })?;
    selected
        .into_iter()
        .map(|(file, _)| {
            let temp_path = temp_paths
                .get(&(file.hash.clone(), file.size_bytes))
                .cloned()
                .ok_or_else(|| Error::new("Missing downloaded restore blob"))?;
            Ok(Downloaded { file, temp_path })
        })
        .collect()
}

fn verify_downloads(downloaded: &[Downloaded], progress: RestoreProgressFn) -> Result<()> {
    let mut by_content: HashMap<(String, u64), (String, u64)> = HashMap::new();
    for file in downloaded {
        let key = (file.file.hash.clone(), file.file.size_bytes);
        match by_content.get_mut(&key) {
            Some((path, count)) => {
                if *path != file.temp_path {
                    return fail("Downloaded restore blob is inconsistent");
                }
                *count += 1;
            }
            None => {
                by_content.insert(key, (file.temp_path.clone(), 1));
            }
        }
    }
    let total = downloaded.len() as u64;
    progress(RestoreStage::Verifying, 0, total);
    let mut verified = 0;
    for ((hash, _), (path, count)) in by_content {
        let result = crate::block_on(verify_downloaded_restore_file(path, hash))?;
        if !result.ok {
            return fail("Restore file integrity check failed");
        }
        verified += count;
        progress(RestoreStage::Verifying, verified, total);
    }
    Ok(())
}

fn select_files(files: &[SnapshotFile], requested: Option<&[String]>) -> Result<Vec<SnapshotFile>> {
    let Some(requested) = requested else {
        return Ok(files.to_vec());
    };
    let ids: HashSet<&String> = requested.iter().collect();
    let selected: Vec<SnapshotFile> = files
        .iter()
        .filter(|f| ids.contains(&f.file_key()))
        .cloned()
        .collect();
    if selected.len() != ids.len() {
        return fail("Requested restore file is missing from manifest");
    }
    Ok(selected)
}

/// The engine's restore replacements (`ReplaceRestoreTarget` JSON);
/// `sources` maps a migrated RetroArch entry to the file it was downloaded
/// as.
fn build_replacements(
    actions: &[PlanAction],
    downloaded: &[Downloaded],
    sources: Option<&HashMap<String, SnapshotFile>>,
) -> Result<Vec<Value>> {
    let by_id: HashMap<String, &Downloaded> =
        downloaded.iter().map(|d| (d.file.file_key(), d)).collect();
    actions
        .iter()
        .map(|target| {
            let base = |action: &str, temp_path: Option<String>| {
                let mut value = json!({
                    "variantId": target.file.variant_id,
                    "rawPath": target.file.raw_path,
                    "relativePath": target.file.relative_path,
                    "targetPath": target.target_path,
                    "restoreRootPath": target.restore_root_path,
                    "lastModifiedAt": target.file.last_modified_at,
                    "action": action,
                    "expectedHash": target.file.hash,
                });
                if let Some(temp_path) = temp_path {
                    value["tempPath"] = json!(temp_path);
                }
                value
            };
            if target.action == "skip-identical" {
                return Ok(base("skip", None));
            }
            let key = target.file.file_key();
            let source_key = sources
                .and_then(|s| s.get(&key))
                .map(|f| f.file_key())
                .unwrap_or(key);
            let downloaded = by_id
                .get(&source_key)
                .ok_or_else(|| Error::new("Missing downloaded restore file"))?;
            if downloaded.file.hash != target.file.hash
                || downloaded.file.size_bytes != target.file.size_bytes
                || downloaded.file.last_modified_at != target.file.last_modified_at
            {
                return fail("Downloaded restore file does not match resolved target");
            }
            Ok(base("restore", Some(downloaded.temp_path.clone())))
        })
        .collect()
}

/// The custom path kind for PC games: always a folder (single-file custom
/// locations are an emulator feature).
fn infer_kind(stored: Option<&str>) -> String {
    stored.unwrap_or("dir").to_string()
}

/// Custom locations restored to this machine for the first time get
/// registered with the folder they landed in.
fn register_restored_custom_paths(
    ctx: &Ctx,
    game: &GameId,
    actions: &[PlanAction],
    path_context: &PathContext,
) -> Result<()> {
    let mut by_raw: Vec<(&str, &PlanAction)> = Vec::new();
    for action in actions {
        if action.file.raw_path.starts_with(custom_path::PREFIX)
            && !by_raw.iter().any(|(raw, _)| *raw == action.file.raw_path)
        {
            by_raw.push((&action.file.raw_path, action));
        }
    }
    if by_raw.is_empty() {
        return Ok(());
    }
    let custom_context = custom_path::context_from_path_context(path_context);
    let existing = custom_path_store::bindings(ctx, game, &custom_context)?;
    let kinds: HashMap<&str, Option<&String>> = existing
        .ready
        .iter()
        .map(|c| (c.raw_path.as_str(), c.kind.as_ref()))
        .chain(
            existing
                .unresolved
                .iter()
                .map(|u| (u.raw_path.as_str(), u.kind.as_ref())),
        )
        .collect();
    let mut bound: Vec<CustomPath> = Vec::new();
    for (raw, target) in by_raw {
        let kind = infer_kind(kinds.get(raw).copied().flatten().map(String::as_str));
        let local = if kind == "file" {
            &target.target_path
        } else {
            &target.restore_root_path
        };
        let mut custom = custom_path::bind_to_local_path(raw, local, &custom_context)?;
        custom.kind = Some(kind);
        bound.push(custom);
    }
    custom_path_store::register(ctx, game, &bound, "confirmed", None, &custom_context)
}

fn current_snapshot(ctx: &Ctx, game: &GameId) -> Result<Option<SnapshotRef>> {
    match remote::list_snapshots(ctx, game) {
        Ok(list) => Ok(list.first().map(SnapshotRef::from)),
        Err(error) if error.status == Some(404) => Ok(None),
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn restore_snapshot(
    ctx: &Ctx,
    game: &GameId,
    snapshot: &SnapshotRef,
    supplied: Option<&RestoreContext>,
    requested_entry_ids: Option<&[String]>,
    update_anchor: bool,
    carried_unresolved: &[String],
    version_change_attempt: u32,
    progress: RestoreProgressFn,
    assert_environment: Option<&dyn Fn() -> Result<()>>,
) -> Result<RestoreResult> {
    if hydra_core::dry_run::skip_cloud_save(&format!(
        "snapshot restore of {}:{} ({})",
        game.shop, game.object_id, snapshot.id
    )) {
        return Err(Error::new(hydra_core::dry_run::CLOUD_SAVE_DRY_RUN_ERROR));
    }
    ctx.assert_subscription()?;
    let temp_id = format!("{}-{}", snapshot.id, snapshot.version);
    progress(RestoreStage::Starting, 0, 0);
    let manifest = remote::restore_manifest(ctx, snapshot)?;
    if manifest.snapshot.shop != game.shop || manifest.snapshot.object_id != game.object_id {
        return fail("Restore snapshot does not belong to the requested game");
    }
    let resolved_context = context::game_context(ctx, game, None)?;
    let emulator_game = crate::emulator::provider_kind(resolved_context.game.as_ref()).is_some();
    let retroarch = crate::emulator::provider_for(resolved_context.game.as_ref())
        .filter(|p| p.kind() == "retroarch")
        .zip(resolved_context.game.clone());
    let migrate = |manifest: &RestoreManifest| {
        retroarch.as_ref().map(|(provider, record)| {
            crate::emulator::migrate_manifest(
                &game.shop,
                &game.object_id,
                manifest,
                provider.selected_legacy_battery_raw_path(record).as_deref(),
            )
        })
    };
    let migration = migrate(&manifest);
    if migration.as_ref().is_some_and(|m| m.conflict_count > 0) {
        return fail("cloud_save_retroarch_legacy_battery_conflict");
    }
    let original_manifest = manifest;
    let manifest = migration
        .as_ref()
        .map(|m| m.manifest.clone())
        .unwrap_or_else(|| original_manifest.clone());
    if emulator_game
        && supplied.is_some_and(|c| c.environment_id != resolved_context.environment_id)
    {
        return fail("cloud_save_restore_destination_changed");
    }
    let (environment_id, path_context) = match supplied {
        Some(c) => (c.environment_id.clone(), c.path_context.clone()),
        None => (
            resolved_context.environment_id.clone(),
            resolved_context.path_context.clone(),
        ),
    };
    let anchor = anchors::for_environment(ctx, game, &environment_id)?;
    let shared = shared_targets::collapse(
        ctx,
        game,
        &GameContext {
            path_context: path_context.clone(),
            ..resolved_context.clone()
        },
        &manifest,
        anchor.as_ref(),
        &requested_entry_ids
            .unwrap_or_default()
            .iter()
            .cloned()
            .collect(),
    )?;
    let manifest = shared
        .as_ref()
        .map(|s| s.manifest.clone())
        .unwrap_or(manifest);
    let sources = migration
        .as_ref()
        .map(|m| &m.source_by_entry_id)
        .or(shared.as_ref().map(|s| &s.source_by_entry_id));
    let requested_entry_ids: Option<Vec<String>> = requested_entry_ids.map(|ids| {
        crate::util::sorted_unique(ids.iter().map(|id| {
            shared
                .as_ref()
                .and_then(|s| s.kept_id_by_entry_id.get(id))
                .unwrap_or(id)
                .clone()
        }))
    });
    let requested_entry_ids = requested_entry_ids.as_deref();
    let restorable: Vec<SnapshotFile> = manifest
        .files
        .iter()
        .filter(|f| {
            shared
                .as_ref()
                .is_none_or(|s| !s.cloud_only_entry_ids.contains(&f.file_key()))
        })
        .cloned()
        .collect();
    let selected = select_files(&restorable, requested_entry_ids)?;
    let selected_ids: HashSet<String> = selected.iter().map(|f| f.file_key()).collect();
    let used: HashSet<&String> = selected.iter().map(|f| &f.variant_id).collect();
    let selected_manifest = RestoreManifest {
        variants: manifest
            .variants
            .iter()
            .filter(|v| used.contains(&v.variant_id))
            .cloned()
            .collect(),
        files: selected.clone(),
        ..manifest.clone()
    };
    progress(RestoreStage::Resolving, 0, selected.len() as u64);
    let plan =
        restore_plan::resolve_targets(ctx, &selected_manifest, Some(&path_context), None, None)?;
    let applicable = (selected.len() - plan.deferred.len()) as u64;
    progress(
        RestoreStage::Resolving,
        plan.actions.len() as u64,
        applicable,
    );

    let targets: Vec<SnapshotFile> = plan
        .actions
        .iter()
        .filter(|a| a.action != "skip-identical")
        .map(|a| {
            sources
                .and_then(|s| s.get(&a.file.file_key()))
                .cloned()
                .unwrap_or_else(|| a.file.clone())
        })
        .collect();
    let result = (|| -> Result<RestoreResult> {
        progress(RestoreStage::Downloading, 0, targets.len() as u64);
        let downloaded = download_to_temp(ctx, snapshot, &targets, &|done, total| {
            progress(RestoreStage::Downloading, done, total)
        })?;
        verify_downloads(&downloaded, progress)?;

        let current = current_snapshot(ctx, game)?;
        let stable = current
            .as_ref()
            .is_some_and(|c| c.id == snapshot.id && c.version == snapshot.version);
        if !stable {
            if let (Some(current), 0) = (&current, version_change_attempt) {
                return Err(Error::new(format!("__retry__{}", current.id)));
            }
            return fail("cloud_save_restore_snapshot_changed_twice");
        }

        if let Some(check) = assert_environment {
            check()?;
        }
        if emulator_game {
            let current = context::game_context(ctx, game, None)?;
            if current.environment_id != environment_id {
                return fail("cloud_save_restore_destination_changed");
            }
            let current_plan = restore_plan::resolve_targets(
                ctx,
                &selected_manifest,
                Some(&current.path_context),
                None,
                None,
            )?;
            crate::emulator::assert_plan_unchanged(&plan, &current_plan)?;
        }
        if let (Some(expected), Some(current)) = (&migration, migrate(&original_manifest)) {
            crate::emulator::assert_restore_selection_unchanged(expected, &current)?;
        }
        let replacements = build_replacements(&plan.actions, &downloaded, sources)?;
        progress(RestoreStage::ApplyingRestore, 0, replacements.len() as u64);
        let count = replacements.len();
        let result = crate::block_on(replace_restore_targets(restore_plan::native(replacements)?))?;
        if !result.restored_files.is_empty() {
            crate::emulator::finalize_restore(resolved_context.game.as_ref(), &plan.actions);
        }
        progress(RestoreStage::ApplyingRestore, count as u64, count as u64);
        log::info!(
            "[Cloud Save] Restore metadata applied (restored {}, timestamped {}, directories {}, metadata failures {})",
            result.restored_files.len(),
            result.skipped_files.len(),
            result.updated_directory_count,
            result.metadata_failures.len()
        );
        let mut unresolved: Vec<String> = carried_unresolved
            .iter()
            .filter(|id| !selected_ids.contains(*id))
            .cloned()
            .chain(plan.blocked.iter().map(|(f, _)| f.file_key()))
            .collect();
        unresolved.sort();
        unresolved.dedup();
        let succeeded = result.failed_files.is_empty()
            && result.restored_files.len() + result.skipped_files.len() == count;
        if succeeded {
            if let Some(check) = assert_environment {
                check()?;
            }
            register_restored_custom_paths(ctx, game, &plan.actions, &path_context)?;
        }
        if succeeded && update_anchor {
            if let Some(check) = assert_environment {
                check()?;
            }
            anchors::save(
                ctx,
                game,
                &environment_id,
                SyncAnchor {
                    cloud_entries: shared
                        .as_ref()
                        .map(|s| s.cloud_entries.clone())
                        .unwrap_or_default(),
                    ..anchors::new_anchor(
                        &environment_id,
                        &manifest.snapshot.id,
                        manifest.snapshot.version,
                        &snapshot.aggregate_hash,
                        manifest.files.iter().map(AnchorEntry::from).collect(),
                        unresolved.clone(),
                    )
                },
            )?;
        }
        let partial = !unresolved.is_empty() || !result.metadata_failures.is_empty();
        progress(
            RestoreStage::Completed,
            plan.actions.len() as u64,
            applicable,
        );
        Ok(RestoreResult {
            ok: succeeded,
            partial,
            restored_files: result.restored_files.len() as u64,
            skipped_files: result.skipped_files.len() as u64,
            failed_files: result.failed_files.len() as u64,
            metadata_failed_paths: result.metadata_failures.len() as u64,
            blocked_files: plan.blocked.len() as u64,
            unresolved_remote_entry_ids: unresolved,
        })
    })();
    let temp_root = ctx.temp_dir.to_string_lossy().into_owned();
    if let Err(error) = crate::block_on(cleanup_restore_temp_snapshot(temp_id, temp_root)) {
        log::warn!("Failed to clean cloud save restore temp files: {error}");
    }
    match result {
        Err(error) if error.message.starts_with("__retry__") => {
            let current = current_snapshot(ctx, game)?
                .ok_or_else(|| Error::new("cloud_save_restore_snapshot_changed_twice"))?;
            restore_snapshot(
                ctx,
                game,
                &current,
                Some(&RestoreContext {
                    environment_id,
                    path_context,
                }),
                requested_entry_ids,
                update_anchor,
                carried_unresolved,
                1,
                progress,
                assert_environment,
            )
        }
        other => other,
    }
}

pub fn back_up_superseded(
    ctx: &Ctx,
    game: &GameId,
    snapshot: &SnapshotRef,
    files: &[SnapshotFile],
) -> Result<()> {
    let root = shared_targets::backup_root(ctx, game, snapshot);
    let destination = |file: &SnapshotFile| {
        root.join(&file.hash[..file.hash.len().min(12)])
            .join(&file.relative_path)
    };
    let mut destinations = HashSet::new();
    let missing: Vec<SnapshotFile> = files
        .iter()
        .filter(|f| {
            let path = destination(f);
            !path.is_file() && destinations.insert(path)
        })
        .cloned()
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let result = (|| -> Result<()> {
        let downloaded = download_to_temp(ctx, snapshot, &missing, &|_, _| {})?;
        verify_downloads(&downloaded, &|_, _, _| {})?;
        for item in &downloaded {
            let target = destination(&item.file);
            let mut partial = target.clone().into_os_string();
            partial.push(".part");
            let write = || -> std::io::Result<()> {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&item.temp_path, &partial)?;
                std::fs::rename(&partial, &target)
            };
            write().map_err(|error| {
                log::warn!("[Cloud Save] Could not back up an older cloud copy: {error}");
                Error::new("cloud_save_backup_failed")
            })?;
        }
        Ok(())
    })();
    let temp_id = format!("{}-{}", snapshot.id, snapshot.version);
    let temp_root = ctx.temp_dir.to_string_lossy().into_owned();
    if let Err(error) = crate::block_on(cleanup_restore_temp_snapshot(temp_id, temp_root)) {
        log::warn!("Failed to clean cloud save restore temp files: {error}");
    }
    result?;
    log::info!(
        "[Cloud Save] Backed up {} older cloud copies to {}",
        missing.len(),
        root.display()
    );
    Ok(())
}

pub fn delete_local_targets(
    local: &LocalSnapshot,
    entry_ids: &[String],
    assert_environment: Option<&dyn Fn() -> Result<()>>,
    cleanup_roots: Vec<String>,
) -> Result<u64> {
    let requested: HashSet<&String> = entry_ids.iter().collect();
    let targets: Vec<Value> = local
        .source_files
        .iter()
        .filter(|f| requested.contains(&f.file_key()))
        .map(|f| {
            json!({
                "variantId": f.variant_id,
                "rawPath": f.raw_path,
                "relativePath": f.relative_path,
                "targetPath": f.absolute_path,
                "restoreRootPath": f.local_bindings.concrete_path,
                "expectedHash": f.hash,
                "expectedSizeBytes": f.size_bytes as f64,
            })
        })
        .collect();
    if targets.len() != requested.len() {
        return fail("cloud_save_delete_local_target_missing");
    }
    if targets.is_empty() {
        return Ok(0);
    }
    if let Some(check) = assert_environment {
        check()?;
    }
    let result = crate::block_on(delete_local_save_targets(
        restore_plan::native(targets)?,
        Some(cleanup_roots),
    ))?;
    if result.cleanup_failure_count > 0 {
        log::warn!(
            "[Cloud Save] Failed to clean committed delete artifacts ({})",
            result.cleanup_failure_count
        );
    }
    Ok(result.deleted_files.len() as u64)
}

/// How [`restore_remote_state`]'s error starts when files weren't restored.
pub(crate) const FILES_FAILED: &str = "Cloud save restore failed for";

/// Restores and requires success.
#[allow(clippy::too_many_arguments)]
pub fn restore_remote_state(
    ctx: &Ctx,
    game: &GameId,
    snapshot: &SnapshotRef,
    local: &LocalSnapshot,
    progress: RestoreProgressFn,
    entry_ids: Option<&[String]>,
    update_anchor: bool,
    carried_unresolved: &[String],
    assert_environment: Option<&dyn Fn() -> Result<()>>,
) -> Result<RestoreResult> {
    let result = restore_snapshot(
        ctx,
        game,
        snapshot,
        Some(&RestoreContext {
            environment_id: local.environment_id.clone(),
            path_context: local.path_context.clone(),
        }),
        entry_ids,
        update_anchor,
        carried_unresolved,
        0,
        progress,
        assert_environment,
    )?;
    if !result.ok || result.failed_files > 0 {
        return fail(format!("{FILES_FAILED} {} file(s)", result.failed_files));
    }
    Ok(result)
}
