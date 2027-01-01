//! Scans the local saves, reads the active remote snapshot and the anchor,
//! merges them and names the state.

use std::collections::HashSet;

use crate::anchors;
use crate::context::{self, GameContext};
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::error::{fail, Result};
use crate::merge::{self, Direction, MergeInput, MergeResult, ObservedTarget, Rename};
use crate::model::{
    AnchorEntry, CloudSaveState, CustomPathBindings, FileIdentity, GameId, RemoteSnapshotSummary,
    RestoreManifest, SnapshotFile, SnapshotRef, SyncAnchor,
};
use crate::remote;
use crate::restore_plan;
use crate::shared_targets;
use crate::snapshot::{self, LocalSnapshot};

#[derive(Default)]
pub struct AnalyzeOptions {
    pub custom_path_bindings: Option<CustomPathBindings>,
    pub allow_installation_owned_custom_path_deletion: bool,
}

/// The result of [`analyze`].
#[derive(Clone, Debug)]
pub struct Analysis {
    pub context: GameContext,
    pub custom_path_bindings: CustomPathBindings,
    pub pending_custom_path_raw_paths: Vec<String>,
    pub installation_owned_custom_path_raw_paths: Vec<String>,
    pub preserve_cloud_only_entry_ids: Vec<String>,
    pub restorable_emulator_entry_ids: Vec<String>,
    pub restore_missing_entry_ids: HashSet<String>,
    pub superseded_remote_files: Vec<SnapshotFile>,
    pub shared_cloud_entries: Vec<AnchorEntry>,
    pub renames: Vec<Rename>,
    /// The local snapshot, with its context.
    pub local: LocalSnapshot,
    pub environment_id: String,
    pub sync_direction: Direction,
    pub anchor: Option<SyncAnchor>,
    pub active_remote_snapshot: Option<RemoteSnapshotSummary>,
    pub remote_manifest: Option<RestoreManifest>,
    pub merge: MergeResult,
    pub merged_custom_path_raw_paths: Vec<String>,
    pub merged_aggregate_hash: String,
    pub state: CloudSaveState,
}

impl Analysis {
    /// Whether the last sync on this device is the cloud's save, whole.
    pub fn anchor_has_head(&self) -> bool {
        matches!(
            (&self.anchor, &self.active_remote_snapshot),
            (Some(anchor), Some(head))
                if anchor.base_snapshot_id == head.id
                    && anchor.base_version == head.version
                    && anchor.unresolved_remote_entry_ids.is_empty()
                    && self.renames.iter().all(|rename| {
                        let id = rename.scanned.file_key();
                        anchor.entries.iter().any(|e| e.file_key() == id)
                    })
        )
    }

    pub fn remote_custom_path_raw_paths(&self) -> Vec<String> {
        self.remote_manifest
            .as_ref()
            .map(|m| m.custom_path_raw_paths.clone())
            .unwrap_or_default()
    }

    pub fn resolve_merge(
        &self,
        resolution: Option<crate::model::ConflictResolution>,
    ) -> Result<MergeResult> {
        let Some(resolution) = resolution else {
            return Ok(self.merge.clone());
        };
        if self.merge.conflicts.is_empty() {
            return fail("cloud_save_conflict_no_longer_exists");
        }
        let resolutions = self
            .merge
            .conflicts
            .iter()
            .map(|c| (c.entry_id.clone(), resolution))
            .collect();
        let pending: HashSet<String> = self.pending_custom_path_raw_paths.iter().cloned().collect();
        let owned: HashSet<String> = self
            .installation_owned_custom_path_raw_paths
            .iter()
            .cloned()
            .collect();
        let empty = HashSet::new();
        let cloud_only: HashSet<String> =
            self.preserve_cloud_only_entry_ids.iter().cloned().collect();
        let restorable: HashSet<String> =
            self.restorable_emulator_entry_ids.iter().cloned().collect();
        merge::merge(&MergeInput {
            local_files: &self.local.files,
            local_variants: &self.local.variants,
            coverage: &self.local.coverage,
            remote_variants: self
                .remote_manifest
                .as_ref()
                .map(|m| m.variants.as_slice())
                .unwrap_or(&[]),
            remote_files: self
                .remote_manifest
                .as_ref()
                .map(|m| m.files.as_slice())
                .unwrap_or(&[]),
            base: self.anchor.as_ref(),
            direction: self.sync_direction,
            resolutions: Some(&resolutions),
            preserve_local_missing_raw_paths: &owned,
            preserve_local_missing_entry_ids: &empty,
            preserve_cloud_only_entry_ids: &cloud_only,
            restorable_emulator_entry_ids: &restorable,
            restore_missing_entry_ids: &self.restore_missing_entry_ids,
            treat_local_as_new_raw_paths: &pending,
        })
    }
}

pub fn analyze(
    ctx: &Ctx,
    game: &GameId,
    supplied: Option<&GameContext>,
    direction: Direction,
    options: AnalyzeOptions,
) -> Result<Analysis> {
    let context = match supplied {
        // a disc-based emulator's layout may have moved since the supplied
        // context was read
        Some(c) if !crate::emulator_disc_identity::requires_fresh_context(c.game.as_ref()) => {
            c.clone()
        }
        _ => context::game_context(ctx, game, None)?,
    };
    let snapshots = remote::list_snapshots(ctx, game)?;
    let active = snapshots.into_iter().next();
    let original_manifest = match &active {
        Some(snapshot) => Some(remote::restore_manifest(ctx, &SnapshotRef::from(snapshot))?),
        None => None,
    };
    // RetroArch: older snapshots read as retroarch-v2.
    let retroarch = crate::emulator::provider_for(context.game.as_ref())
        .filter(|p| p.kind() == "retroarch")
        .zip(context.game.clone());
    let migration = match (&retroarch, &original_manifest) {
        (Some((provider, record)), Some(manifest)) => Some(crate::emulator::migrate_manifest(
            &game.shop,
            &game.object_id,
            manifest,
            provider.selected_legacy_battery_raw_path(record).as_deref(),
        )),
        _ => None,
    };
    if migration.as_ref().is_some_and(|m| m.conflict_count > 0) {
        return fail("cloud_save_retroarch_legacy_battery_conflict");
    }
    let mut manifest = match &migration {
        Some(m) => Some(m.manifest.clone()),
        None => original_manifest,
    };
    if let Some(m) = &manifest {
        if m.snapshot.shop != game.shop || m.snapshot.object_id != game.object_id {
            return fail("Active Cloud Save snapshot belongs to another game");
        }
    }
    // A disc-based emulator: the discs must be the catalogue's titles, and
    // so must every file.
    let save_identity = crate::emulator_disc_identity::assert_disc_identity(context.game.as_ref())?;
    let savedata_title_ids = save_identity
        .as_ref()
        .map(|identity| identity.savedata_title_ids.clone());
    if let Some(identity) = &save_identity {
        let files: Vec<_> = manifest
            .iter()
            .flat_map(|m| &m.files)
            .filter(|f| !f.raw_path.starts_with("<custom>"))
            .cloned()
            .collect();
        identity.assert_snapshot_files(&files, &[])?;
    }
    let current_anchor = anchors::get(ctx, game, &context.environment_id, active.is_none())?;
    let mut anchor = match (&retroarch, &active) {
        (Some((provider, record)), Some(active)) => {
            let original = match current_anchor {
                Some(anchor) => Some(anchor),
                None => anchors::for_snapshot(ctx, game, &active.id)?,
            };
            let empty = std::collections::HashMap::new();
            let state_ids = migration
                .as_ref()
                .map(|m| &m.state_id_by_legacy_key)
                .unwrap_or(&empty);
            if let (Some(_), Some(original)) = (&migration, &original) {
                provider.seed_from_legacy_anchor(record, original, state_ids);
            }
            crate::emulator::migrate_anchor(
                &game.shop,
                &game.object_id,
                original.as_ref(),
                &context.environment_id,
                migration
                    .as_ref()
                    .and_then(|m| m.selected_battery_raw_path.as_deref()),
                state_ids,
            )
        }
        _ => current_anchor,
    };
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let remote_custom = manifest
        .as_ref()
        .map(|m| m.custom_path_raw_paths.clone())
        .unwrap_or_default();
    let (tracked, pending) = if let Some(bindings) = options.custom_path_bindings {
        (bindings, Vec::new())
    } else if manifest.is_none() && anchor.is_some() {
        custom_path_store::tracking_state(ctx, game, &custom_context)?
    } else {
        custom_path_store::reconcile_with_remote(ctx, game, &remote_custom, &custom_context)?
    };
    let mut remote_files = manifest
        .as_ref()
        .map(|m| m.files.clone())
        .unwrap_or_default();
    let bindings = custom_path_store::usable_bindings(
        ctx,
        game,
        &context,
        None,
        &remote_files,
        Some(tracked),
    )?;
    if let Some(identity) = &save_identity {
        identity.assert_snapshot_files(&remote_files, &bindings.ready)?;
    }
    let installation_owned: HashSet<String> =
        if options.allow_installation_owned_custom_path_deletion {
            HashSet::new()
        } else {
            custom_path_store::installation_owned_raw_paths(&bindings, &context.path_context)
        };

    let preserve_local_missing_ids = crate::emulator::legacy_extra_battery_ids(&remote_files);
    let mut preserve_cloud_only: HashSet<String> = remote_files
        .iter()
        .filter(|f| crate::emulator::is_retroarch_archived_battery(*f))
        .map(|f| f.file_key())
        .collect();
    if let Some((provider, record)) = &retroarch {
        if remote_files
            .iter()
            .any(|f| f.relative_path == "transfer-pak.sav")
            && provider.active_has_transfer_pak(record) != Some(true)
        {
            for file in &remote_files {
                if file.relative_path == "transfer-pak.sav"
                    && crate::emulator::parse_retroarch_game_raw_path(&file.raw_path).is_some()
                {
                    preserve_cloud_only.insert(file.file_key());
                }
            }
        }
    }

    let mut local = snapshot::build(
        ctx,
        game,
        &context,
        Some(bindings.clone()),
        &remote_files,
        savedata_title_ids.as_deref(),
    )?;
    if let Some(identity) = &save_identity {
        identity.assert_snapshot_files(&local.files, &bindings.ready)?;
    }
    let mut restorable_emulator: HashSet<String> = HashSet::new();
    let mut restore_missing: HashSet<String> = HashSet::new();
    let mut superseded: Vec<SnapshotFile> = Vec::new();
    let mut shared_cloud_entries: Vec<AnchorEntry> = Vec::new();
    let mut cloud_only: HashSet<String> = HashSet::new();
    if let Some(original) = &manifest {
        let local_ids: HashSet<String> = local.files.iter().map(|f| f.file_key()).collect();
        if let Some(shared) =
            shared_targets::collapse(ctx, game, &context, original, anchor.as_ref(), &local_ids)?
        {
            restore_missing = shared.kept_entry_ids;
            superseded = shared.superseded;
            shared_cloud_entries = shared.cloud_entries;
            cloud_only = shared.cloud_only_entry_ids;
            remote_files = shared.manifest.files.clone();
            manifest = Some(shared.manifest);
        }
    }
    preserve_cloud_only.extend(cloud_only.iter().cloned());
    let mut renames = Vec::new();

    if let Some(manifest) = &manifest {
        let local_ids: HashSet<String> = local.files.iter().map(|f| f.file_key()).collect();
        let missing: Vec<_> = manifest
            .files
            .iter()
            .filter(|f| {
                let id = f.file_key();
                !local_ids.contains(&id) && !cloud_only.contains(&id)
            })
            .cloned()
            .collect();
        if !missing.is_empty() {
            let used: HashSet<&String> = missing.iter().map(|f| &f.variant_id).collect();
            let subset = RestoreManifest {
                variants: manifest
                    .variants
                    .iter()
                    .filter(|v| used.contains(&v.variant_id))
                    .cloned()
                    .collect(),
                files: missing.clone(),
                ..manifest.clone()
            };
            match restore_plan::resolve_targets(
                ctx,
                &subset,
                Some(&context.path_context),
                Some(&bindings.ready),
                savedata_title_ids.as_deref(),
            ) {
                Ok(plan) => {
                    for action in &plan.actions {
                        if crate::emulator::is_emulator_raw_path(&action.file.raw_path) {
                            restorable_emulator.insert(action.file.file_key());
                        }
                    }
                    let actions: Vec<ObservedTarget> = plan
                        .actions
                        .iter()
                        .map(|a| ObservedTarget {
                            file: &a.file,
                            target_path: &a.target_path,
                            restore_root_path: &a.restore_root_path,
                            observed: a.observed.clone(),
                        })
                        .collect();
                    let blocked: Vec<_> =
                        plan.blocked.iter().map(|(f, r)| (f, r.clone())).collect();
                    let deferred: Vec<_> =
                        plan.deferred.iter().map(|(f, r)| (f, r.clone())).collect();
                    let (reconciled, found) = merge::reconcile_remote_target_observations(
                        &local,
                        &manifest.variants,
                        &manifest.files,
                        &actions,
                        &blocked,
                        &deferred,
                    )?;
                    local = reconciled;
                    if let Some(anchor) = &mut anchor {
                        merge::rename_base_entries(anchor, &found);
                    }
                    renames = found;
                }
                Err(error) if restore_plan::is_unavailable_environment(&error) => {
                    log::warn!("[Cloud Save] Skipping remote target observation without a usable restore environment ({error})");
                }
                Err(error) => return Err(error),
            }
        }
    }

    let pending_set: HashSet<String> = pending.iter().cloned().collect();
    let merge = merge::merge(&MergeInput {
        local_files: &local.files,
        local_variants: &local.variants,
        coverage: &local.coverage,
        remote_variants: manifest
            .as_ref()
            .map(|m| m.variants.as_slice())
            .unwrap_or(&[]),
        remote_files: &remote_files,
        base: anchor.as_ref(),
        direction,
        resolutions: None,
        preserve_local_missing_raw_paths: &installation_owned,
        preserve_local_missing_entry_ids: &preserve_local_missing_ids,
        preserve_cloud_only_entry_ids: &preserve_cloud_only,
        restorable_emulator_entry_ids: &restorable_emulator,
        restore_missing_entry_ids: &restore_missing,
        treat_local_as_new_raw_paths: &pending_set,
    })?;
    let merged_custom = crate::util::sorted_unique(
        remote_custom
            .iter()
            .cloned()
            .chain(local.custom_path_raw_paths.iter().cloned()),
    );
    let merged_hash = snapshot::aggregate_hash(&merge.variants, &merge.files)?;
    let state = match &active {
        None => CloudSaveState::Untracked,
        Some(_) if !merge.conflicts.is_empty() => CloudSaveState::Conflict,
        Some(active) if merged_hash != active.aggregate_hash || merged_custom != remote_custom => {
            CloudSaveState::LocalAhead
        }
        Some(_)
            if !merge.restore_entry_ids.is_empty() || !merge.delete_local_entry_ids.is_empty() =>
        {
            CloudSaveState::RemoteAhead
        }
        Some(_) if merge.partial => CloudSaveState::Partial,
        Some(_) => CloudSaveState::Synced,
    };
    let mut owned: Vec<String> = installation_owned.into_iter().collect();
    owned.sort();
    let mut preserve_cloud_only: Vec<String> = preserve_cloud_only.into_iter().collect();
    preserve_cloud_only.sort();
    let mut restorable_emulator: Vec<String> = restorable_emulator.into_iter().collect();
    restorable_emulator.sort();
    Ok(Analysis {
        environment_id: local.environment_id.clone(),
        context,
        custom_path_bindings: bindings,
        pending_custom_path_raw_paths: pending,
        installation_owned_custom_path_raw_paths: owned,
        preserve_cloud_only_entry_ids: preserve_cloud_only,
        restorable_emulator_entry_ids: restorable_emulator,
        restore_missing_entry_ids: restore_missing,
        superseded_remote_files: superseded,
        shared_cloud_entries,
        renames,
        local,
        sync_direction: direction,
        anchor,
        active_remote_snapshot: active,
        remote_manifest: manifest,
        merge,
        merged_custom_path_raw_paths: merged_custom,
        merged_aggregate_hash: merged_hash,
        state,
    })
}

pub fn first_sync_state(analysis: &Analysis) -> CloudSaveState {
    let has_local = !analysis.local.files.is_empty();
    match (&analysis.active_remote_snapshot, has_local) {
        (Some(remote), true) => {
            if analysis.local.aggregate_hash == remote.aggregate_hash {
                CloudSaveState::Synced
            } else {
                CloudSaveState::Conflict
            }
        }
        (None, true) => CloudSaveState::LocalAhead,
        (Some(_), false) => CloudSaveState::RemoteAhead,
        (None, false) => CloudSaveState::Untracked,
    }
}
