//! One sync of a game's saves, end to end, with the per-game operation gate,
//! remote snapshot deletion, clearing the local state and the pending
//! deletion marker.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use hydra_analytics::{CloudSaveAction, CloudSaveTrigger, ErrorCode, Outcome};

use crate::analyze::{self, Analysis, AnalyzeOptions};
use crate::anchors;
use crate::context::{self, GameContext};
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::eligibility;
use crate::error::{fail, Error, Result};
use crate::merge::{self, Direction, MergeResult};
use crate::model::{
    AnchorEntry, CloudSaveState, ConflictResolution, FileIdentity, GameId, ProgressStage,
    RemoteGameSnapshot, SnapshotFile, SnapshotRef, SyncAction, SyncAnchor, SyncProgress,
    SyncResult, SyncTrigger,
};
use crate::restore::{self, RestoreStage};
use crate::snapshot::{aggregate_hash, LocalSnapshot};
use crate::upload::{self, CreateOptions, ProgressFn};

/// Analytics' `cloud_save`: the outcome, what started the sync and, when it
/// didn't succeed, the error's code (never its text).
fn track<T>(trigger: SyncTrigger, action: CloudSaveAction, outcome: &Result<T>) {
    let (result, error) = match outcome {
        Ok(_) => (Outcome::Ok, None),
        Err(error) if is_cancellation(error) => (Outcome::Cancelled, analytics_code(error)),
        Err(error) => (Outcome::Failed, analytics_code(error)),
    };
    hydra_analytics::track(hydra_analytics::Event::CloudSave {
        action,
        result,
        trigger: match trigger {
            SyncTrigger::Manual => CloudSaveTrigger::Manual,
            SyncTrigger::EnvironmentChanged => CloudSaveTrigger::EnvironmentChanged,
            SyncTrigger::GamePageOpen => CloudSaveTrigger::GamePageOpen,
            SyncTrigger::CustomPathRebind => CloudSaveTrigger::CustomPathRebind,
            SyncTrigger::PreLaunch => CloudSaveTrigger::PreLaunch,
            SyncTrigger::PostExit => CloudSaveTrigger::PostExit,
        },
        error,
    });
}

/// The errors that stop a sync on purpose (automatic syncs count them as
/// cancelled): the game started, its executable changed or went away.
pub fn is_cancellation(error: &Error) -> bool {
    error.is("cloud_save_environment_changed_during_sync")
        || error.is("cloud_save_executable_missing")
        || error.is("cloud_save_game_running")
}

/// The error's code for analytics: Hydra's `cloud_save_*` code, the API's or
/// the storage's HTTP status, no answer at all, or a code in its text.
fn analytics_code(error: &Error) -> Option<ErrorCode> {
    error
        .code()
        .filter(|code| code.starts_with("cloud_save_"))
        .and_then(|code| ErrorCode::of_text(&code))
        .or_else(|| error.status.and_then(ErrorCode::http))
        .or_else(|| error.transport.then(ErrorCode::network))
        .or_else(|| ErrorCode::of_text(&error.message))
        .or_else(|| {
            error
                .message
                .starts_with(restore::FILES_FAILED)
                .then(|| ErrorCode::named("cloud_save_restore_files_failed"))
        })
}

pub type SyncProgressFn = Arc<dyn Fn(SyncProgress) + Send + Sync>;

pub fn direction_for(trigger: SyncTrigger) -> Direction {
    match trigger {
        SyncTrigger::PreLaunch | SyncTrigger::CustomPathRebind => Direction::RestoreOnly,
        SyncTrigger::PostExit => Direction::UploadOnly,
        _ => Direction::Bidirectional,
    }
}

pub fn suggested_action(state: CloudSaveState, restore_entry_count: usize) -> SyncAction {
    match state {
        CloudSaveState::Conflict => SyncAction::Conflict,
        CloudSaveState::LocalAhead if restore_entry_count > 0 => SyncAction::Merge,
        CloudSaveState::LocalAhead => SyncAction::Upload,
        CloudSaveState::RemoteAhead => SyncAction::Restore,
        _ => SyncAction::None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Noop,
    Restore,
    Upload,
    Merge,
    Conflict,
    Blocked,
}

pub struct PlanInput {
    pub trigger: SyncTrigger,
    pub initial_state: CloudSaveState,
    pub first_sync_state: CloudSaveState,
    pub game_running: bool,
    pub has_local_files: bool,
    pub has_remote_snapshot: bool,
    pub has_conflicts: bool,
    pub proposal_changed: bool,
    pub restore_entry_count: usize,
    pub delete_local_entry_count: usize,
}

pub fn plan(input: &PlanInput) -> Plan {
    let direction = direction_for(input.trigger);
    if input.game_running {
        return Plan::Blocked;
    }
    let has_local_changes = input.restore_entry_count > 0 || input.delete_local_entry_count > 0;
    if !input.has_local_files && input.has_remote_snapshot {
        return if has_local_changes {
            Plan::Restore
        } else {
            Plan::Noop
        };
    }
    if input.has_conflicts {
        return Plan::Conflict;
    }
    if input.initial_state == CloudSaveState::Untracked {
        return match input.first_sync_state {
            CloudSaveState::Conflict => Plan::Conflict,
            CloudSaveState::RemoteAhead => Plan::Restore,
            CloudSaveState::LocalAhead if direction != Direction::RestoreOnly => Plan::Upload,
            _ => Plan::Noop,
        };
    }
    if direction == Direction::RestoreOnly {
        return if has_local_changes {
            Plan::Restore
        } else {
            Plan::Noop
        };
    }
    if input.proposal_changed {
        return if direction != Direction::UploadOnly && has_local_changes {
            Plan::Merge
        } else {
            Plan::Upload
        };
    }
    if direction != Direction::UploadOnly && has_local_changes {
        return Plan::Restore;
    }
    Plan::Noop
}

impl Plan {
    fn action(self) -> SyncAction {
        match self {
            Plan::Noop | Plan::Blocked => SyncAction::None,
            Plan::Restore => SyncAction::Restore,
            Plan::Upload => SyncAction::Upload,
            Plan::Merge => SyncAction::Merge,
            Plan::Conflict => SyncAction::Conflict,
        }
    }
}

// ---- operation gate ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum OperationKind {
    Sync,
    Delete,
}

#[derive(Default)]
struct GateState {
    active: HashMap<String, (OperationKind, String)>,
    launches: HashMap<String, u32>,
}

fn gate() -> &'static Mutex<GateState> {
    static GATE: OnceLock<Mutex<GateState>> = OnceLock::new();
    GATE.get_or_init(|| Mutex::new(GateState::default()))
}

struct GateGuard(String);

impl Drop for GateGuard {
    fn drop(&mut self) {
        gate()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .active
            .remove(&self.0);
    }
}

fn gate_begin(scope: &str, kind: OperationKind, key: &str) -> Result<GateGuard> {
    let mut state = gate().lock().unwrap_or_else(|e| e.into_inner());
    if kind == OperationKind::Delete && state.launches.get(scope).copied().unwrap_or(0) > 0 {
        return fail("cloud_save_operation_active");
    }
    if state.active.contains_key(scope) {
        return fail("cloud_save_operation_active");
    }
    state
        .active
        .insert(scope.to_string(), (kind, key.to_string()));
    Ok(GateGuard(scope.to_string()))
}

pub fn is_deletion_active(game: &GameId) -> bool {
    gate()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .active
        .get(&game.scope_key())
        .is_some_and(|(kind, _)| *kind == OperationKind::Delete)
}

/// A launch can't overlap a deletion, and a deletion can't start while a
/// launch is in flight.
pub fn run_with_launch_gate<T>(game: &GameId, operation: impl FnOnce() -> T) -> Result<T> {
    let scope = game.scope_key();
    {
        let mut state = gate().lock().unwrap_or_else(|e| e.into_inner());
        if state
            .active
            .get(&scope)
            .is_some_and(|(kind, _)| *kind == OperationKind::Delete)
        {
            return fail("cloud_save_delete_active");
        }
        *state.launches.entry(scope.clone()).or_insert(0) += 1;
    }
    let result = operation();
    let mut state = gate().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(count) = state.launches.get_mut(&scope) {
        *count -= 1;
        if *count == 0 {
            state.launches.remove(&scope);
        }
    }
    Ok(result)
}

/// Runs a non-sync operation under the per-game gate.
pub fn run_exclusive<T>(
    game: &GameId,
    key: &str,
    operation: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let _guard = gate_begin(&game.scope_key(), OperationKind::Sync, key)?;
    operation()
}

/// Runs a deletion under the gate.
pub fn run_deletion<T>(
    game: &GameId,
    key: &str,
    operation: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let _guard = gate_begin(&game.scope_key(), OperationKind::Delete, key)?;
    operation()
}

// ---- pending deletion ----

fn pending_key(ctx: &Ctx, game: &GameId) -> Result<String> {
    Ok(
        serde_json::to_string(&[ctx.user_id()?, game.shop.clone(), game.object_id.clone()])
            .unwrap_or_default(),
    )
}

pub fn pending_deletion_phase(ctx: &Ctx, game: &GameId) -> Result<Option<String>> {
    let value: Option<serde_json::Value> = ctx.db.get_in(
        hydra_db::keys::CLOUD_SAVE_PENDING_DELETIONS,
        &pending_key(ctx, game)?,
    );
    Ok(value.map(|v| {
        let phase = v.get("phase").and_then(|p| p.as_str());
        if v.get("schemaVersion").and_then(|s| s.as_u64()) == Some(1)
            && matches!(phase, Some("prepared" | "remote-started"))
        {
            phase.unwrap_or_default().to_string()
        } else {
            "remote-started".to_string()
        }
    }))
}

pub fn is_deletion_pending(ctx: &Ctx, game: &GameId) -> Result<bool> {
    Ok(pending_deletion_phase(ctx, game)?.is_some())
}

pub fn set_pending_deletion(ctx: &Ctx, game: &GameId, phase: &str) -> Result<()> {
    ctx.db.put_in(
        hydra_db::keys::CLOUD_SAVE_PENDING_DELETIONS,
        &pending_key(ctx, game)?,
        &serde_json::json!({ "schemaVersion": 1, "phase": phase }),
    )?;
    Ok(())
}

pub fn clear_pending_deletion(ctx: &Ctx, game: &GameId) -> Result<()> {
    ctx.db.delete_in(
        hydra_db::keys::CLOUD_SAVE_PENDING_DELETIONS,
        &pending_key(ctx, game)?,
    )?;
    Ok(())
}

// ---- one sync per game; the same key joins it ----

struct ActiveSync {
    key: String,
    listeners: Vec<SyncProgressFn>,
    latest: Option<SyncProgress>,
    result: Option<Result<SyncResult>>,
}

struct Slot {
    state: Mutex<ActiveSync>,
    done: Condvar,
}

fn active_syncs() -> &'static Mutex<HashMap<String, Arc<Slot>>> {
    static ACTIVE: OnceLock<Mutex<HashMap<String, Arc<Slot>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn is_sync_active(game: &GameId) -> bool {
    active_syncs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&game.scope_key())
}

/// What a running sync does to the save files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    Upload,
    Restore,
}

/// The games whose saves a sync uploads or restores now.
pub fn transfers() -> Vec<(GameId, Transfer)> {
    let active: Vec<(String, Arc<Slot>)> = active_syncs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(scope, slot)| (scope.clone(), slot.clone()))
        .collect();
    active
        .into_iter()
        .filter_map(|(scope, slot)| {
            let [shop, object_id] = serde_json::from_str(&scope).ok()?;
            let state = slot.state.lock().unwrap_or_else(|e| e.into_inner());
            let stage = state.latest.as_ref().map(|progress| progress.stage);
            Some((GameId { shop, object_id }, transfer(&state.key, stage)?))
        })
        .collect()
}

/// Comparing changes no file, but after a game closed the upload is what
/// follows.
fn transfer(operation_key: &str, stage: Option<ProgressStage>) -> Option<Transfer> {
    match stage {
        Some(ProgressStage::Uploading) => Some(Transfer::Upload),
        Some(ProgressStage::Restoring) => Some(Transfer::Restore),
        Some(ProgressStage::Completed | ProgressStage::Conflict) => None,
        Some(ProgressStage::Analyzing) | None => {
            serde_json::from_str::<serde_json::Value>(operation_key)
                .is_ok_and(|key| key[1] == SyncTrigger::PostExit.as_str())
                .then_some(Transfer::Upload)
        }
    }
}

fn wait_for(slot: &Arc<Slot>) -> Result<SyncResult> {
    let mut state = slot.state.lock().unwrap_or_else(|e| e.into_inner());
    while state.result.is_none() {
        state = slot.done.wait(state).unwrap_or_else(|e| e.into_inner());
    }
    state
        .result
        .clone()
        .unwrap_or_else(|| fail("cloud_save_operation_active"))
}

fn run_operation(
    ctx: &Ctx,
    game: &GameId,
    operation_key: &str,
    on_progress: Option<SyncProgressFn>,
    run: impl FnOnce(SyncProgressFn) -> Result<SyncResult>,
) -> Result<SyncResult> {
    let scope = game.scope_key();
    loop {
        let existing = active_syncs()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&scope)
            .cloned();
        let Some(slot) = existing else { break };
        let same = {
            let mut state = slot.state.lock().unwrap_or_else(|e| e.into_inner());
            let same = state.key == operation_key;
            if same {
                if let Some(listener) = &on_progress {
                    if let Some(latest) = &state.latest {
                        listener(latest.clone());
                    }
                    state.listeners.push(listener.clone());
                }
            }
            same
        };
        let result = wait_for(&slot);
        if same {
            return result;
        }
    }

    let slot = Arc::new(Slot {
        state: Mutex::new(ActiveSync {
            key: operation_key.to_string(),
            listeners: on_progress.into_iter().collect(),
            latest: None,
            result: None,
        }),
        done: Condvar::new(),
    });
    active_syncs()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(scope.clone(), slot.clone());
    let emit_slot = slot.clone();
    let emit: SyncProgressFn = Arc::new(move |progress: SyncProgress| {
        let listeners = {
            let mut state = emit_slot.state.lock().unwrap_or_else(|e| e.into_inner());
            state.latest = Some(progress.clone());
            state.listeners.clone()
        };
        for listener in listeners {
            listener(progress.clone());
        }
    });
    // The provider file gate first (Epic's save operations wait), then the
    // per-game gate.
    let result = hydra_core::save_gate::with_save_gate(|| {
        let _guard = gate_begin(&scope, OperationKind::Sync, operation_key)?;
        if is_deletion_pending(ctx, game)? {
            return fail("cloud_save_delete_pending");
        }
        run(emit)
    });
    {
        let mut state = slot.state.lock().unwrap_or_else(|e| e.into_inner());
        state.result = Some(result.clone());
    }
    slot.done.notify_all();
    let mut active = active_syncs().lock().unwrap_or_else(|e| e.into_inner());
    if active.get(&scope).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
        active.remove(&scope);
    }
    result
}

// ---- the sync itself ----

/// A PC game with an executable that still exists. A missing executable is
/// cleared from the game record.
pub fn assert_runtime_available(ctx: &Ctx, game: &GameId) -> Result<serde_json::Value> {
    let record = ctx.cloud_save_game(game);
    let platform = record
        .as_ref()
        .and_then(|g| g.get("platform"))
        .and_then(|p| p.as_str())
        .map(str::to_string);
    let eligible = eligibility::is_v2_eligible(&game.shop, platform.as_deref(), &game.object_id);
    let Some(mut record) = record.filter(|_| eligible) else {
        return fail("cloud_save_v2_not_available");
    };
    if !eligibility::is_v2_supported(&game.shop, platform.as_deref(), &game.object_id) {
        return fail("cloud_save_v2_not_available");
    }
    // A recompilation port: its executable must exist (nothing is cleared).
    if crate::recompilation::parse_cloud_save_object_id(&game.shop, &game.object_id).is_some() {
        let executable = crate::ctx::game_str(Some(&record), "executablePath").unwrap_or_default();
        if !std::path::Path::new(executable).exists() || executable.is_empty() {
            return fail("cloud_save_executable_missing");
        }
        return Ok(record);
    }
    // A disc-based emulator's game needs a disc.
    if let Some(disc_provider) = eligibility::disc_provider(&game.shop, platform.as_deref()) {
        if !eligibility::has_cloud_save_disc(&record) {
            return fail(format!("cloud_save_{disc_provider}_disc_missing"));
        }
    }
    if let Some(provider) = crate::emulator::provider_for(Some(&record)) {
        // RetroArch's ROM, then the emulator's own executable.
        provider.assert_runtime_available(&record)?;
        let executable = context::game_context(ctx, game, None)?
            .path_context
            .executable_path;
        if !executable.is_some_and(|p| std::path::Path::new(&p).exists()) {
            return fail("cloud_save_executable_missing");
        }
        // The discs must boot as the catalogue's titles.
        crate::emulator_disc_identity::assert_disc_identity(Some(&record))?;
        return Ok(record);
    }
    let Some(executable) =
        crate::ctx::game_str(Some(&record), "executablePath").map(str::to_string)
    else {
        return fail("cloud_save_executable_missing");
    };
    if std::path::Path::new(&executable).exists() {
        return Ok(record);
    }
    // The path is gone: clear it unless it changed meanwhile.
    let current = ctx.game(game);
    if crate::ctx::game_str(current.as_ref(), "executablePath") != Some(executable.as_str()) {
        return assert_runtime_available(ctx, game);
    }
    if let Some(object) = record.as_object_mut() {
        object.insert("executablePath".into(), serde_json::Value::Null);
        object.insert("executablePathUpdatedAt".into(), serde_json::Value::Null);
        object.insert("installedSizeInBytes".into(), serde_json::Value::Null);
    }
    ctx.put_game(game, &record)?;
    log::warn!("[Cloud Save] Sync cancelled because executable no longer exists ({executable})");
    (ctx.emit)(crate::ctx::Event::LibraryChanged);
    fail("cloud_save_executable_missing")
}

struct Run<'a> {
    ctx: &'a Ctx,
    game: GameId,
    trigger: SyncTrigger,
    context: GameContext,
    emit: SyncProgressFn,
}

impl Run<'_> {
    fn progress(&self, stage: ProgressStage, processed: u64, total: u64) {
        (self.emit)(SyncProgress {
            game_id: self.game.clone(),
            stage,
            processed_files: processed,
            total_files: total,
        });
    }

    fn assert_environment(&self) -> Result<()> {
        context::assert_environment_current(self.ctx, &self.game, &self.context.environment_id)
            .map(|_| ())
    }

    fn analyze(
        &self,
        direction: Direction,
        bindings: Option<crate::model::CustomPathBindings>,
    ) -> Result<Analysis> {
        analyze::analyze(
            self.ctx,
            &self.game,
            Some(&self.context),
            direction,
            AnalyzeOptions {
                custom_path_bindings: bindings,
                allow_installation_owned_custom_path_deletion:
                    custom_path_store::can_delete_installation_owned(self.trigger),
            },
        )
    }

    fn verify(&self, analysis: &Analysis) -> Result<Analysis> {
        self.assert_environment()?;
        let verified = self.analyze(analysis.sync_direction, None)?;
        self.assert_environment()?;
        self.remember_in_step(&verified)?;
        Ok(verified)
    }

    /// Makes the cloud's save the last sync when this device has all of it.
    fn remember_in_step(&self, analysis: &Analysis) -> Result<()> {
        if analysis.state == CloudSaveState::Synced && !analysis.anchor_has_head() {
            self.save_head_anchor(analysis, Vec::new())?;
        }
        Ok(())
    }

    fn finish(
        &self,
        analysis: &Analysis,
        action: SyncAction,
        final_state: CloudSaveState,
        processed: u64,
        total: u64,
        remote_hash: Option<Option<String>>,
    ) -> SyncResult {
        self.progress(
            if action == SyncAction::Conflict {
                ProgressStage::Conflict
            } else {
                ProgressStage::Completed
            },
            processed,
            total,
        );
        SyncResult {
            trigger: self.trigger,
            action,
            initial_state: analysis.state,
            final_state,
            remote_hash: remote_hash.unwrap_or_else(|| {
                analysis
                    .active_remote_snapshot
                    .as_ref()
                    .map(|s| s.aggregate_hash.clone())
            }),
            environment_id: Some(analysis.environment_id.clone()),
        }
    }

    fn upload(&self, local: &LocalSnapshot, options: CreateOptions) -> Result<RemoteGameSnapshot> {
        let total = options.files.as_ref().map_or(local.files.len(), Vec::len) as u64;
        self.progress(ProgressStage::Uploading, 0, total);
        let emit = self.emit.clone();
        let game = self.game.clone();
        let progress: ProgressFn = Arc::new(move |p: upload::UploadProgress| {
            emit(SyncProgress {
                game_id: game.clone(),
                stage: ProgressStage::Uploading,
                processed_files: p.completed_files,
                total_files: p.total_files,
            })
        });
        let check = || self.assert_environment();
        let uploaded = upload::create_remote_snapshot(
            self.ctx,
            &self.game,
            local,
            Some(&progress),
            &options,
            Some(&check),
        );
        track(self.trigger, CloudSaveAction::Upload, &uploaded);
        uploaded
    }

    fn restore(
        &self,
        snapshot: &SnapshotRef,
        local: &LocalSnapshot,
        entry_ids: &[String],
        update_anchor: bool,
        carried: &[String],
    ) -> Result<restore::RestoreResult> {
        self.progress(ProgressStage::Restoring, 0, snapshot.file_count);
        let emit = self.emit.clone();
        let game = self.game.clone();
        let progress = move |_stage: RestoreStage, processed: u64, total: u64| {
            emit(SyncProgress {
                game_id: game.clone(),
                stage: ProgressStage::Restoring,
                processed_files: processed,
                total_files: total,
            })
        };
        let check = || self.assert_environment();
        let restored = restore::restore_remote_state(
            self.ctx,
            &self.game,
            snapshot,
            local,
            &progress,
            Some(entry_ids),
            update_anchor,
            carried,
            Some(&check),
        );
        track(self.trigger, CloudSaveAction::Restore, &restored);
        restored
    }

    fn save_head_anchor(&self, analysis: &Analysis, unresolved: Vec<String>) -> Result<()> {
        let (Some(active), Some(manifest)) =
            (&analysis.active_remote_snapshot, &analysis.remote_manifest)
        else {
            return Ok(());
        };
        self.assert_environment()?;
        anchors::save(
            self.ctx,
            &self.game,
            &analysis.environment_id,
            SyncAnchor {
                cloud_entries: analysis.shared_cloud_entries.clone(),
                ..anchors::new_anchor(
                    &analysis.environment_id,
                    &active.id,
                    active.version,
                    &active.aggregate_hash,
                    merge::base_entries(&manifest.files, &analysis.renames, &unresolved),
                    unresolved,
                )
            },
        )
    }

    fn save_snapshot_anchor(
        &self,
        analysis: &Analysis,
        snapshot: &RemoteGameSnapshot,
        files: &[SnapshotFile],
        unresolved: &[String],
    ) -> Result<()> {
        self.assert_environment()?;
        let ids: HashSet<String> = files.iter().map(|f| f.file_key()).collect();
        anchors::save(
            self.ctx,
            &self.game,
            &analysis.environment_id,
            anchors::new_anchor(
                &analysis.environment_id,
                &snapshot.id,
                snapshot.version,
                &snapshot.aggregate_hash,
                files.iter().map(AnchorEntry::from).collect(),
                unresolved
                    .iter()
                    .filter(|id| ids.contains(*id))
                    .cloned()
                    .collect(),
            ),
        )
    }

    fn delete_local(&self, local: &LocalSnapshot, ids: &[String]) -> Result<u64> {
        let check = || self.assert_environment();
        restore::delete_local_targets(local, ids, Some(&check), Vec::new())
    }

    /// The remote snapshot was deleted (from another device) while this
    /// environment still has an anchor.
    fn remote_deletion(
        &self,
        resolution: Option<ConflictResolution>,
    ) -> Result<RemoteDeletionOutcome> {
        let custom_context = custom_path::context_from_path_context(&self.context.path_context);
        custom_path_store::with_store_mutation(
            self.ctx,
            &self.game,
            &custom_context,
            |storage_key, bindings, remove| {
                let analysis = self.analyze(direction_for(self.trigger), Some(bindings.clone()))?;
                self.assert_environment()?;
                let Some(anchor) = (analysis.active_remote_snapshot.is_none())
                    .then_some(())
                    .and(analysis.anchor.as_ref())
                else {
                    return Ok(RemoteDeletionOutcome::Retry);
                };
                // The files Hydra found on its own (not under custom locations) are the
                // ones it may delete.
                let custom_raw: Vec<String> = bindings
                    .ready
                    .iter()
                    .map(|b| b.raw_path.clone())
                    .chain(bindings.unresolved.iter().map(|u| u.raw_path.clone()))
                    .collect();
                let mut automatic: Vec<String> = custom_path_store::deletable_source_files(
                    &analysis.local.source_files,
                    bindings,
                    &analysis.local.path_context.platform,
                )
                .into_iter()
                .map(|f| f.file_key())
                .collect();
                automatic.sort();
                automatic.dedup();
                let local_by_id: HashMap<String, &SnapshotFile> = analysis
                    .local
                    .files
                    .iter()
                    .map(|f| (f.file_key(), f))
                    .collect();
                let base_by_id: HashMap<String, &AnchorEntry> =
                    anchor.entries.iter().map(|e| (e.file_key(), e)).collect();
                let mut unchanged = Vec::new();
                let mut conflicting = Vec::new();
                for id in &automatic {
                    let local = local_by_id
                        .get(id)
                        .ok_or_else(|| Error::new("cloud_save_delete_local_target_missing"))?;
                    match base_by_id.get(id) {
                        Some(base)
                            if base.hash == local.hash && base.size_bytes == local.size_bytes =>
                        {
                            unchanged.push(id.clone())
                        }
                        _ => conflicting.push(id.clone()),
                    }
                }
                let has_conflicts = !conflicting.is_empty();
                if has_conflicts && resolution.is_none() {
                    return Ok(RemoteDeletionOutcome::Conflict);
                }
                if !has_conflicts && resolution.is_some() {
                    return fail("cloud_save_conflict_no_longer_exists");
                }
                if resolution == Some(ConflictResolution::KeepLocal) {
                    let ids: HashSet<&String> = automatic.iter().collect();
                    let files: Vec<SnapshotFile> = analysis
                        .local
                        .files
                        .iter()
                        .filter(|f| ids.contains(&f.file_key()))
                        .cloned()
                        .collect();
                    let sources = analysis
                        .local
                        .source_files
                        .iter()
                        .filter(|f| ids.contains(&f.file_key()))
                        .count();
                    if files.len() != ids.len() || sources != ids.len() {
                        return fail("cloud_save_delete_local_target_missing");
                    }
                    let used: HashSet<&String> = files.iter().map(|f| &f.variant_id).collect();
                    let variants: Vec<_> = analysis
                        .local
                        .variants
                        .iter()
                        .filter(|v| used.contains(&v.variant_id))
                        .cloned()
                        .collect();
                    let hash = aggregate_hash(&variants, &files)?;
                    let count = files.len() as u64;
                    self.upload(
                        &analysis.local,
                        CreateOptions {
                            base_version: 0,
                            expected_snapshot_id: None,
                            variants: Some(variants),
                            files: Some(files),
                            custom_path_raw_paths: Some(Vec::new()),
                            aggregate_hash: Some(hash),
                            unresolved_remote_entry_ids: Vec::new(),
                            skip_anchor: false,
                        },
                    )?;
                    for raw in &custom_raw {
                        remove(raw)?;
                    }
                    return Ok(RemoteDeletionOutcome::Uploaded(count));
                }
                let delete_ids = if resolution == Some(ConflictResolution::KeepRemote) {
                    automatic
                } else {
                    unchanged
                };
                if !delete_ids.is_empty() {
                    self.progress(ProgressStage::Restoring, 0, delete_ids.len() as u64);
                    self.delete_local(&analysis.local, &delete_ids)?;
                }
                clear_local_state(self.ctx, &self.game, storage_key)?;
                Ok(RemoteDeletionOutcome::Accepted(delete_ids.len() as u64))
            },
        )
    }

    fn execute(&self, resolution: Option<ConflictResolution>, attempt: u32) -> Result<SyncResult> {
        self.assert_environment()?;
        self.progress(ProgressStage::Analyzing, 0, 0);
        let direction = direction_for(self.trigger);
        let analysis = self.analyze(direction, None)?;
        self.assert_environment()?;
        let initial = analysis.state;

        if analysis.active_remote_snapshot.is_none() && analysis.anchor.is_some() {
            return match self.remote_deletion(resolution)? {
                RemoteDeletionOutcome::Retry => {
                    if attempt == 0 {
                        Err(Error::new(STATE_CHANGED))
                    } else {
                        fail("cloud_save_sync_state_changed_twice")
                    }
                }
                RemoteDeletionOutcome::Conflict => Ok(self.finish(
                    &analysis,
                    SyncAction::Conflict,
                    CloudSaveState::Conflict,
                    0,
                    0,
                    None,
                )),
                RemoteDeletionOutcome::Accepted(count) => Ok(self.finish(
                    &analysis,
                    if count > 0 {
                        SyncAction::Restore
                    } else {
                        SyncAction::None
                    },
                    CloudSaveState::Untracked,
                    count,
                    count,
                    Some(None),
                )),
                RemoteDeletionOutcome::Uploaded(count) => {
                    let verified = self.verify(&analysis)?;
                    Ok(self.finish(
                        &analysis,
                        SyncAction::Upload,
                        verified.state,
                        count,
                        count,
                        Some(verified.active_remote_snapshot.map(|s| s.aggregate_hash)),
                    ))
                }
            };
        }

        let merge = analysis.resolve_merge(resolution)?;
        let merged_hash = aggregate_hash(&merge.variants, &merge.files)?;
        let proposal_changed = analysis
            .active_remote_snapshot
            .as_ref()
            .is_none_or(|s| s.aggregate_hash != merged_hash)
            || analysis.merged_custom_path_raw_paths != analysis.remote_custom_path_raw_paths();
        let first_sync_state = analyze::first_sync_state(&analysis);
        let planned = plan(&PlanInput {
            trigger: self.trigger,
            initial_state: initial,
            first_sync_state,
            game_running: self.ctx.game_running(&self.game),
            has_local_files: !analysis.local.files.is_empty()
                || !analysis.local.custom_path_raw_paths.is_empty(),
            has_remote_snapshot: analysis.active_remote_snapshot.is_some(),
            has_conflicts: !merge.conflicts.is_empty(),
            proposal_changed,
            restore_entry_count: merge.restore_entry_ids.len(),
            delete_local_entry_count: merge.delete_local_entry_ids.len(),
        });
        match planned {
            Plan::Blocked => return fail("cloud_save_game_running"),
            Plan::Conflict => {
                return Ok(self.finish(
                    &analysis,
                    SyncAction::Conflict,
                    CloudSaveState::Conflict,
                    0,
                    0,
                    None,
                ))
            }
            _ => {}
        }

        if initial == CloudSaveState::Untracked {
            if planned == Plan::Noop {
                if first_sync_state == CloudSaveState::Synced {
                    self.save_head_anchor(&analysis, merge.unresolved_remote_entry_ids.clone())?;
                }
                return Ok(self.finish(&analysis, SyncAction::None, first_sync_state, 0, 0, None));
            }
            return self.first_sync(&analysis, planned);
        }

        let upload_only = direction == Direction::UploadOnly;
        if analysis.active_remote_snapshot.is_none()
            && merge.files.is_empty()
            && analysis.merged_custom_path_raw_paths.is_empty()
        {
            return Ok(self.finish(
                &analysis,
                SyncAction::None,
                CloudSaveState::Untracked,
                0,
                0,
                None,
            ));
        }
        match planned {
            Plan::Noop => {
                self.remember_in_step(&analysis)?;
                Ok(self.finish(
                    &analysis,
                    SyncAction::None,
                    post_sync_state(proposal_changed, merge.partial),
                    0,
                    0,
                    None,
                ))
            }
            Plan::Restore => self.restore_only(&analysis, &merge, proposal_changed),
            _ => self.applied(
                &analysis,
                &merge,
                merged_hash,
                proposal_changed,
                upload_only,
                planned.action(),
            ),
        }
    }

    fn first_sync(&self, analysis: &Analysis, planned: Plan) -> Result<SyncResult> {
        let (action, final_state, count) = match planned {
            Plan::Upload => {
                self.upload(
                    &analysis.local,
                    CreateOptions {
                        base_version: analysis
                            .active_remote_snapshot
                            .as_ref()
                            .map_or(0, |s| s.version),
                        expected_snapshot_id: analysis
                            .active_remote_snapshot
                            .as_ref()
                            .map(|s| s.id.clone()),
                        variants: Some(analysis.merge.variants.clone()),
                        files: Some(analysis.merge.files.clone()),
                        custom_path_raw_paths: None,
                        aggregate_hash: Some(analysis.merged_aggregate_hash.clone()),
                        unresolved_remote_entry_ids: analysis
                            .merge
                            .unresolved_remote_entry_ids
                            .clone(),
                        skip_anchor: false,
                    },
                )?;
                let state = if analysis.merge.partial {
                    CloudSaveState::Partial
                } else {
                    CloudSaveState::Synced
                };
                (
                    SyncAction::Upload,
                    state,
                    analysis.local.file_count() as u64,
                )
            }
            Plan::Restore => {
                let Some(remote) = &analysis.active_remote_snapshot else {
                    return Ok(self.finish(
                        analysis,
                        SyncAction::None,
                        CloudSaveState::Untracked,
                        0,
                        0,
                        None,
                    ));
                };
                let restored = self.restore(
                    &SnapshotRef::from(remote),
                    &analysis.local,
                    &analysis.merge.restore_entry_ids,
                    true,
                    &analysis.merge.unresolved_remote_entry_ids,
                )?;
                let state = if restored.partial {
                    CloudSaveState::Partial
                } else {
                    CloudSaveState::Synced
                };
                (
                    SyncAction::Restore,
                    state,
                    analysis.merge.restore_entry_ids.len() as u64,
                )
            }
            _ => {
                return Ok(self.finish(
                    analysis,
                    SyncAction::None,
                    CloudSaveState::Untracked,
                    0,
                    0,
                    None,
                ))
            }
        };
        custom_path_store::confirm(
            self.ctx,
            &self.game,
            &if action == SyncAction::Upload {
                analysis.local.custom_path_raw_paths.clone()
            } else {
                analysis.remote_custom_path_raw_paths()
            },
        )?;
        let verified = self.verify(analysis)?;
        let _ = final_state;
        Ok(self.finish(
            analysis,
            action,
            verified.state,
            count,
            count,
            Some(verified.active_remote_snapshot.map(|s| s.aggregate_hash)),
        ))
    }

    fn restore_only(
        &self,
        analysis: &Analysis,
        merge: &MergeResult,
        proposal_changed: bool,
    ) -> Result<SyncResult> {
        let restore_ids = &merge.restore_entry_ids;
        let delete_ids = &merge.delete_local_entry_ids;
        let active = analysis.active_remote_snapshot.as_ref();
        if (!restore_ids.is_empty() || !delete_ids.is_empty()) && active.is_none() {
            return fail("Active remote cloud save snapshot not found");
        }
        if restore_ids.is_empty() && delete_ids.is_empty() {
            return Ok(self.finish(
                analysis,
                SyncAction::None,
                post_sync_state(proposal_changed, merge.partial),
                0,
                0,
                None,
            ));
        }
        let restored = match (restore_ids.is_empty(), active) {
            (false, Some(active)) => Some(self.restore(
                &SnapshotRef::from(active),
                &analysis.local,
                restore_ids,
                false,
                &merge.unresolved_remote_entry_ids,
            )?),
            _ => None,
        };
        if !delete_ids.is_empty() {
            if restored.is_none() {
                self.progress(ProgressStage::Restoring, 0, delete_ids.len() as u64);
            }
            self.delete_local(&analysis.local, delete_ids)?;
        }
        let unresolved = restored
            .map(|r| r.unresolved_remote_entry_ids)
            .unwrap_or_else(|| merge.unresolved_remote_entry_ids.clone());
        self.save_head_anchor(analysis, unresolved)?;
        custom_path_store::confirm(
            self.ctx,
            &self.game,
            &analysis.remote_custom_path_raw_paths(),
        )?;
        let verified = self.verify(analysis)?;
        let processed = (restore_ids.len() + delete_ids.len()) as u64;
        Ok(self.finish(
            analysis,
            SyncAction::Restore,
            verified.state,
            processed,
            processed,
            Some(verified.active_remote_snapshot.map(|s| s.aggregate_hash)),
        ))
    }

    fn applied(
        &self,
        analysis: &Analysis,
        merge: &MergeResult,
        merged_hash: String,
        proposal_changed: bool,
        upload_only: bool,
        planned_action: SyncAction,
    ) -> Result<SyncResult> {
        let restore_ids = &merge.restore_entry_ids;
        let delete_ids = &merge.delete_local_entry_ids;
        let mut committed = None;
        if proposal_changed {
            if let Some(active) = &analysis.active_remote_snapshot {
                restore::back_up_superseded(
                    self.ctx,
                    &self.game,
                    &SnapshotRef::from(active),
                    &analysis.superseded_remote_files,
                )?;
            }
            let mut unresolved = merge.unresolved_remote_entry_ids.clone();
            if upload_only {
                unresolved.extend(restore_ids.iter().cloned());
                unresolved.sort();
                unresolved.dedup();
            }
            committed = Some(
                self.upload(
                    &analysis.local,
                    CreateOptions {
                        base_version: analysis
                            .active_remote_snapshot
                            .as_ref()
                            .map_or(0, |s| s.version),
                        expected_snapshot_id: analysis
                            .active_remote_snapshot
                            .as_ref()
                            .map(|s| s.id.clone()),
                        variants: Some(merge.variants.clone()),
                        files: Some(merge.files.clone()),
                        custom_path_raw_paths: Some(analysis.merged_custom_path_raw_paths.clone()),
                        aggregate_hash: Some(merged_hash),
                        unresolved_remote_entry_ids: unresolved,
                        skip_anchor: true,
                    },
                )?,
            );
        }
        let mut final_unresolved = merge.unresolved_remote_entry_ids.clone();
        if !upload_only && !restore_ids.is_empty() {
            let snapshot = match (&committed, &analysis.active_remote_snapshot) {
                (Some(c), _) => SnapshotRef::from(c),
                (None, Some(a)) => SnapshotRef::from(a),
                _ => return fail("Active remote cloud save snapshot not found"),
            };
            let restored = self.restore(
                &snapshot,
                &analysis.local,
                restore_ids,
                false,
                &merge.unresolved_remote_entry_ids,
            )?;
            final_unresolved = restored.unresolved_remote_entry_ids;
        }
        if !upload_only && !delete_ids.is_empty() {
            self.delete_local(&analysis.local, delete_ids)?;
        }
        let deferred = upload_only && (!restore_ids.is_empty() || !delete_ids.is_empty());
        if !deferred {
            if let Some(snapshot) = &committed {
                self.save_snapshot_anchor(analysis, snapshot, &merge.files, &final_unresolved)?;
            } else if !proposal_changed {
                self.save_head_anchor(analysis, final_unresolved.clone())?;
            }
        }
        custom_path_store::confirm(
            self.ctx,
            &self.game,
            &if committed.is_some() {
                analysis.merged_custom_path_raw_paths.clone()
            } else {
                analysis.remote_custom_path_raw_paths()
            },
        )?;
        let applied_local = !upload_only && (!restore_ids.is_empty() || !delete_ids.is_empty());
        let action = if proposal_changed {
            planned_action
        } else if applied_local {
            SyncAction::Restore
        } else {
            SyncAction::None
        };
        let processed = (if proposal_changed {
            merge.files.len()
        } else {
            0
        } + if upload_only {
            0
        } else {
            restore_ids.len() + delete_ids.len()
        }) as u64;
        let verified = self.verify(analysis)?;
        Ok(self.finish(
            analysis,
            action,
            verified.state,
            processed,
            processed,
            Some(verified.active_remote_snapshot.map(|s| s.aggregate_hash)),
        ))
    }
}

const STATE_CHANGED: &str = "cloud_save_sync_state_changed";

enum RemoteDeletionOutcome {
    Retry,
    Conflict,
    Accepted(u64),
    Uploaded(u64),
}

fn post_sync_state(proposal_changed: bool, partial: bool) -> CloudSaveState {
    if proposal_changed {
        CloudSaveState::LocalAhead
    } else if partial {
        CloudSaveState::Partial
    } else {
        CloudSaveState::Synced
    }
}

/// Clears custom paths, the hash cache and every anchor.
pub fn clear_local_state(ctx: &Ctx, game: &GameId, custom_path_storage_key: &str) -> Result<()> {
    let anchor_keys = anchors::keys_for_game(ctx, game)?;
    ctx.db.delete_in(
        hydra_db::keys::CLOUD_SAVE_CUSTOM_PATHS,
        custom_path_storage_key,
    )?;
    ctx.db.delete_in(
        hydra_db::keys::CLOUD_SAVE_LOCAL_HASH_CACHE,
        &game.level_key(),
    )?;
    for key in anchor_keys {
        ctx.db
            .delete_in(hydra_db::keys::CLOUD_SAVE_SYNC_ANCHORS, &key)?;
    }
    Ok(())
}

/// Retries once when the state changed underneath
/// (`cloud_save_sync_state_changed`) or the API answered 409.
fn run_sync(run: &Run, resolution: Option<ConflictResolution>, attempt: u32) -> Result<SyncResult> {
    match run.execute(resolution, attempt) {
        Err(error) if error.is(STATE_CHANGED) => run_sync(run, resolution, attempt + 1),
        Err(error) if attempt == 0 && error.status == Some(409) => run_sync(run, resolution, 1),
        other => other,
    }
}

pub fn sync_game(
    ctx: &Ctx,
    game: &GameId,
    trigger: SyncTrigger,
    on_progress: Option<SyncProgressFn>,
    supplied: Option<GameContext>,
    expected_remote_hash: Option<Option<String>>,
) -> Result<SyncResult> {
    ctx.assert_subscription()?;
    assert_runtime_available(ctx, game)?;
    if ctx.game_running(game) {
        return fail("cloud_save_game_running");
    }
    let context = match supplied {
        Some(c) => c,
        None => context::game_context(ctx, game, None)?,
    };
    let operation_key = serde_json::to_string(&serde_json::json!([
        "sync",
        trigger.as_str(),
        context.environment_id,
        expected_remote_hash,
    ]))
    .unwrap_or_default();
    run_operation(ctx, game, &operation_key, on_progress, |emit| {
        let record = assert_runtime_available(ctx, game)?;
        if ctx.game_running(game) {
            return fail("cloud_save_game_running");
        }
        let context = prepare_emulator_layout(ctx, game, &record, &context)?;
        let run = Run {
            ctx,
            game: game.clone(),
            trigger,
            context,
            emit,
        };
        run_sync(&run, None, 0)
    })
}

/// Prepares the provider's sync layout, then returns the context the sync
/// runs with: a disc-based emulator's is read again, its layout may have
/// moved.
fn prepare_emulator_layout(
    ctx: &Ctx,
    game: &GameId,
    record: &serde_json::Value,
    context: &GameContext,
) -> Result<GameContext> {
    let Some(provider) = crate::emulator::provider_for(Some(record)) else {
        return Ok(context.clone());
    };
    provider.prepare_sync_layout(record)?;
    if crate::emulator_disc_identity::requires_fresh_context(Some(record)) {
        return context::game_context(ctx, game, None);
    }
    Ok(context.clone())
}

pub fn resolve_conflict(
    ctx: &Ctx,
    game: &GameId,
    resolution: ConflictResolution,
    on_progress: Option<SyncProgressFn>,
) -> Result<SyncResult> {
    ctx.assert_subscription()?;
    assert_runtime_available(ctx, game)?;
    if ctx.game_running(game) {
        return fail("cloud_save_game_running");
    }
    let context = context::game_context(ctx, game, None)?;
    let key = format!("resolve:{}:{}", resolution.as_str(), context.environment_id);
    run_operation(ctx, game, &key, on_progress, |emit| {
        let record = assert_runtime_available(ctx, game)?;
        if ctx.game_running(game) {
            return fail("cloud_save_game_running");
        }
        let context = prepare_emulator_layout(ctx, game, &record, &context)?;
        let run = Run {
            ctx,
            game: game.clone(),
            trigger: SyncTrigger::Manual,
            context,
            emit,
        };
        run_sync(&run, Some(resolution), 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changes_saves_is_a_transfer() {
        let key = |trigger: SyncTrigger| {
            serde_json::to_string(&serde_json::json!([
                "sync",
                trigger.as_str(),
                "environment",
                null
            ]))
            .unwrap_or_default()
        };
        let (page, exit) = (key(SyncTrigger::GamePageOpen), key(SyncTrigger::PostExit));
        assert_eq!(transfer(&page, None), None);
        assert_eq!(transfer(&page, Some(ProgressStage::Analyzing)), None);
        assert_eq!(transfer("resolve:keep-local:environment", None), None);
        for (stage, expected) in [
            (ProgressStage::Uploading, Some(Transfer::Upload)),
            (ProgressStage::Restoring, Some(Transfer::Restore)),
            (ProgressStage::Completed, None),
            (ProgressStage::Conflict, None),
        ] {
            assert_eq!(transfer(&page, Some(stage)), expected);
            assert_eq!(transfer(&exit, Some(stage)), expected);
        }
        // the upload follows the comparison
        assert_eq!(transfer(&exit, None), Some(Transfer::Upload));
        assert_eq!(
            transfer(&exit, Some(ProgressStage::Analyzing)),
            Some(Transfer::Upload)
        );
    }
}
