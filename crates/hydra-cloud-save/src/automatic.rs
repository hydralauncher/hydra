//! The automatic syncs (game page open, before launch, after exit), the
//! per-game on/off setting and the guard that only lets a post-exit upload
//! happen after a safe pre-launch sync.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::analyze::Analysis;
use crate::context::{self, GameContext};
use crate::ctx::{Ctx, Event};
use crate::eligibility;
use crate::error::{fail, Result};
use crate::model::{
    AutomaticSyncEvent, AutomaticSyncStatus, GameId, ProgressStage, SyncAction, SyncResult,
    SyncTrigger,
};
use crate::sync::{self, SyncProgressFn};
use crate::util::sha256_hex;

/// A game's automatic sync mode. There is no legacy mode: Hydra has no legacy
/// cloud saves, so the legacy `game.automaticCloudSync` flag isn't read or
/// written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Disabled,
    V2,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::V2 => "v2",
        }
    }
}

/// Steam, Epic, custom games, the emulator providers and the recompilations sync through
/// v2 unless it is stored off; the other games don't sync.
fn resolve_stored_mode_for_shop(
    shop: &str,
    stored_v2_enabled: Option<bool>,
    platform: Option<&str>,
    object_id: &str,
) -> Mode {
    let v2_shop = shop == "steam"
        || shop == "epic"
        || shop == "custom"
        || eligibility::emulator_provider(shop, platform).is_some()
        || crate::recompilation::parse_cloud_save_object_id(shop, object_id).is_some();
    if v2_shop && stored_v2_enabled.unwrap_or(true) {
        Mode::V2
    } else {
        Mode::Disabled
    }
}

/// The game's effective mode (managed Epic installs start on Epic's own save
/// sync).
pub fn read_mode(db: &hydra_db::Db, object_id: &str, shop: &str) -> Mode {
    let key = hydra_db::keys::game(shop, object_id);
    let stored_v2: Option<bool> = db
        .get_in::<Value>(hydra_db::keys::CLOUD_SAVE_AUTOMATIC_SYNC_SETTINGS, &key)
        .and_then(|v| v.as_bool());
    let game: Option<Value> = db.get_in(hydra_db::keys::GAMES, &key);
    let epic_installation = game
        .as_ref()
        .and_then(|g| g.get("epicInstallation"))
        .filter(|v| !v.is_null() && v.as_bool() != Some(false));
    let managed_epic = shop == "epic" && epic_installation.is_some();
    let epic_sync = managed_epic
        && epic_installation
            .and_then(|e| e.get("automaticSaveSync"))
            .and_then(Value::as_bool)
            != Some(false);
    let v2 = if epic_sync {
        Some(false)
    } else if managed_epic {
        Some(stored_v2.unwrap_or(false))
    } else {
        stored_v2
    };
    let platform = game
        .as_ref()
        .and_then(|g| g.get("platform"))
        .and_then(Value::as_str);
    resolve_stored_mode_for_shop(shop, v2, platform, object_id)
}

/// The game's effective mode ([`read_mode`]).
pub fn mode(ctx: &Ctx, game: &GameId) -> Mode {
    read_mode(&ctx.db, &game.object_id, &game.shop)
}

pub fn is_enabled(ctx: &Ctx, game: &GameId) -> bool {
    mode(ctx, game) == Mode::V2
}

/// Stores the v2 flag in its sublevel and announces the change (the legacy
/// `automaticCloudSync` on the game record is left as it is).
fn persist_mode(ctx: &Ctx, game: &GameId, mode: Mode) -> Result<()> {
    ctx.db.put_in(
        hydra_db::keys::CLOUD_SAVE_AUTOMATIC_SYNC_SETTINGS,
        &hydra_db::keys::game(&game.shop, &game.object_id),
        &(mode == Mode::V2),
    )?;
    (ctx.emit)(Event::AutomaticSyncModeChanged {
        game_id: game.clone(),
        mode: mode.as_str(),
    });
    Ok(())
}

pub fn set_enabled(ctx: &Ctx, game: &GameId, enabled: bool) -> Result<bool> {
    if enabled {
        // The game must have a record and be eligible for v2.
        let record = ctx.cloud_save_game(game);
        let platform = record.as_ref().and_then(|g| {
            g.get("platform")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        if record.is_none()
            || !eligibility::is_v2_eligible(&game.shop, platform.as_deref(), &game.object_id)
        {
            return fail("cloud_save_v2_not_available");
        }
        ctx.assert_subscription()?;
    }
    // v2 and disabled are the only modes.
    persist_mode(ctx, game, if enabled { Mode::V2 } else { Mode::Disabled })?;
    Ok(enabled)
}

// ---- launch guard ----

#[derive(Clone, Debug)]
pub struct LaunchGuard {
    pub environment_id: String,
    pub base_remote_hash: Option<String>,
    pub upload_allowed: bool,
    pub created_at: String,
}

fn guards() -> &'static Mutex<HashMap<String, LaunchGuard>> {
    static GUARDS: OnceLock<Mutex<HashMap<String, LaunchGuard>>> = OnceLock::new();
    GUARDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn set_launch_guard(game: &GameId, guard: LaunchGuard) {
    guards()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(game.scope_key(), guard);
}

pub fn consume_launch_guard(game: &GameId) -> Option<LaunchGuard> {
    guards()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&game.scope_key())
}

pub fn clear_launch_guard(game: &GameId) {
    guards()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&game.scope_key());
}

pub fn has_launch_guard(game: &GameId) -> bool {
    guards()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&game.scope_key())
}

pub fn can_create_upload_guard(
    preparation_safe: bool,
    environment_id: &str,
    pre_launch: Option<&SyncResult>,
) -> bool {
    preparation_safe
        && pre_launch.is_some_and(|r| {
            r.trigger == SyncTrigger::PreLaunch
                && r.environment_id.as_deref() == Some(environment_id)
                && r.action != SyncAction::Conflict
                && r.final_state != crate::model::CloudSaveState::Partial
        })
}

pub fn should_block_launch(pre_launch: Option<&SyncResult>, restore_failed: bool) -> bool {
    restore_failed
        || pre_launch.is_some_and(|r| {
            r.trigger == SyncTrigger::PreLaunch && r.action == SyncAction::Conflict
        })
}

// ---- observations: game-page-open runs once per distinct local/remote
// state, and retries a failure after 30s ----

const FAILURE_RETRY_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, PartialEq)]
enum AttemptStatus {
    InFlight,
    Settled,
    Failed,
}

#[derive(Default)]
struct Observations {
    latest: HashMap<String, String>,
    attempts: HashMap<String, (String, AttemptStatus, Instant)>,
}

fn observations() -> &'static Mutex<Observations> {
    static OBS: OnceLock<Mutex<Observations>> = OnceLock::new();
    OBS.get_or_init(|| Mutex::new(Observations::default()))
}

fn attempt_key(game: &GameId, trigger: SyncTrigger) -> String {
    serde_json::to_string(&[&game.shop, &game.object_id, trigger.as_str()]).unwrap_or_default()
}

pub fn observation_key(analysis: &Analysis) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Remote<'a> {
        id: &'a str,
        version: u64,
        aggregate_hash: &'a str,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Anchor<'a> {
        base_snapshot_id: &'a str,
        base_version: u64,
        base_aggregate_hash: &'a str,
        unresolved_remote_entry_ids: Vec<&'a String>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Payload<'a> {
        environment_id: &'a str,
        manifest_key: Option<&'a str>,
        rule_source_revision: &'a str,
        discovery_engine_version: u32,
        local_aggregate_hash: &'a str,
        remote: Option<Remote<'a>>,
        anchor: Option<Anchor<'a>>,
        bindings: Value,
        coverage: Value,
    }
    let mut ready: Vec<String> = analysis
        .custom_path_bindings
        .ready
        .iter()
        .map(|b| serde_json::to_string(b).unwrap_or_default())
        .collect();
    ready.sort();
    let mut unresolved: Vec<String> = analysis
        .custom_path_bindings
        .unresolved
        .iter()
        .map(|u| serde_json::to_string(u).unwrap_or_default())
        .collect();
    unresolved.sort();
    let mut coverage: Vec<String> = analysis
        .local
        .coverage
        .iter()
        .map(|c| {
            let mut c = c.clone();
            c.warning_codes.sort();
            serde_json::to_string(&c).unwrap_or_default()
        })
        .collect();
    coverage.sort();
    let payload = Payload {
        environment_id: &analysis.environment_id,
        manifest_key: analysis.local.manifest_key.as_deref(),
        rule_source_revision: &analysis.local.rule_source_revision,
        discovery_engine_version: analysis.local.discovery_engine_version,
        local_aggregate_hash: &analysis.local.aggregate_hash,
        remote: analysis.active_remote_snapshot.as_ref().map(|s| Remote {
            id: &s.id,
            version: s.version,
            aggregate_hash: &s.aggregate_hash,
        }),
        anchor: analysis.anchor.as_ref().map(|a| {
            let mut ids: Vec<&String> = a.unresolved_remote_entry_ids.iter().collect();
            ids.sort();
            Anchor {
                base_snapshot_id: &a.base_snapshot_id,
                base_version: a.base_version,
                base_aggregate_hash: &a.base_aggregate_hash,
                unresolved_remote_entry_ids: ids,
            }
        }),
        bindings: serde_json::json!({
            "ready": ready,
            "unresolved": unresolved,
            "customPathRawPaths": analysis.merged_custom_path_raw_paths,
        }),
        coverage: serde_json::json!(coverage),
    };
    sha256_hex(&serde_json::to_string(&payload).unwrap_or_default())
}

pub fn record_latest_observation(game: &GameId, key: &str) {
    let mut obs = observations().lock().unwrap_or_else(|e| e.into_inner());
    let previous = obs.latest.insert(game.scope_key(), key.to_string());
    if previous.is_some_and(|p| p != key) {
        obs.attempts
            .remove(&attempt_key(game, SyncTrigger::GamePageOpen));
    }
}

/// Returns (accepted, observation key).
fn begin_observation(game: &GameId, trigger: SyncTrigger) -> (bool, Option<String>) {
    let mut obs = observations().lock().unwrap_or_else(|e| e.into_inner());
    let Some(key) = obs.latest.get(&game.scope_key()).cloned() else {
        return (true, None);
    };
    let attempt = attempt_key(game, trigger);
    if let Some((previous_key, status, at)) = obs.attempts.get(&attempt) {
        if *previous_key == key {
            if *status != AttemptStatus::Failed {
                return (false, Some(key));
            }
            if at.elapsed() < FAILURE_RETRY_DELAY {
                return (false, Some(key));
            }
        }
    }
    obs.attempts.insert(
        attempt,
        (key.clone(), AttemptStatus::InFlight, Instant::now()),
    );
    (true, Some(key))
}

fn finish_observation(game: &GameId, trigger: SyncTrigger, key: Option<String>, failed: bool) {
    let Some(key) = key else { return };
    observations()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .attempts
        .insert(
            attempt_key(game, trigger),
            (
                key,
                if failed {
                    AttemptStatus::Failed
                } else {
                    AttemptStatus::Settled
                },
                Instant::now(),
            ),
        );
}

// ---- running an automatic sync ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutcomeStatus {
    Completed,
    Skipped,
    Offline,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug)]
pub struct Outcome {
    pub status: OutcomeStatus,
    pub result: Option<SyncResult>,
    pub error_code: Option<String>,
}

impl Outcome {
    fn skipped() -> Self {
        Outcome {
            status: OutcomeStatus::Skipped,
            result: None,
            error_code: None,
        }
    }
}

fn classify_failure(trigger: SyncTrigger, latest: Option<ProgressStage>) -> OutcomeStatus {
    if trigger == SyncTrigger::PreLaunch && latest != Some(ProgressStage::Restoring) {
        OutcomeStatus::Offline
    } else {
        OutcomeStatus::Failed
    }
}

fn emit(
    ctx: &Ctx,
    game: &GameId,
    trigger: SyncTrigger,
    status: AutomaticSyncStatus,
) -> AutomaticSyncEvent {
    let event = AutomaticSyncEvent {
        game_id: game.clone(),
        trigger,
        status,
        progress: None,
        result: None,
        error_code: None,
    };
    (ctx.emit)(Event::AutomaticSync(event.clone()));
    event
}

/// One automatic sync per game; the same key joins it.
struct Running {
    key: String,
    outcome: Option<Outcome>,
}

struct Slot {
    state: Mutex<Running>,
    done: Condvar,
}

fn coordinator() -> &'static Mutex<HashMap<String, Arc<Slot>>> {
    static C: OnceLock<Mutex<HashMap<String, Arc<Slot>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn coordinate(game: &GameId, key: &str, run: impl FnOnce() -> Outcome) -> Outcome {
    let scope = game.scope_key();
    loop {
        let existing = coordinator()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&scope)
            .cloned();
        let Some(slot) = existing else { break };
        let mut state = slot.state.lock().unwrap_or_else(|e| e.into_inner());
        let same = state.key == key;
        while state.outcome.is_none() {
            state = slot.done.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        if same {
            return state.outcome.clone().unwrap_or_else(Outcome::skipped);
        }
    }
    let slot = Arc::new(Slot {
        state: Mutex::new(Running {
            key: key.to_string(),
            outcome: None,
        }),
        done: Condvar::new(),
    });
    coordinator()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(scope.clone(), slot.clone());
    let outcome = run();
    slot.state.lock().unwrap_or_else(|e| e.into_inner()).outcome = Some(outcome.clone());
    slot.done.notify_all();
    let mut map = coordinator().lock().unwrap_or_else(|e| e.into_inner());
    if map.get(&scope).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
        map.remove(&scope);
    }
    outcome
}

pub fn can_run(ctx: &Ctx, game: &GameId) -> bool {
    if !ctx.can_access()
        || sync::is_deletion_pending(ctx, game).unwrap_or(true)
        || !is_enabled(ctx, game)
    {
        return false;
    }
    let Some(record) = ctx.cloud_save_game(game) else {
        return false;
    };
    let platform = record.get("platform").and_then(Value::as_str);
    if !eligibility::is_v2_supported(&game.shop, platform, &game.object_id) {
        return false;
    }
    if matches!(game.shop.as_str(), "steam" | "epic" | "custom") {
        return crate::ctx::game_str(Some(&record), "executablePath").is_some();
    }
    // the disc (a disc-based emulator) or the ROM (RetroArch) first
    if eligibility::disc_provider(&game.shop, platform).is_some()
        && !eligibility::has_cloud_save_disc(&record)
    {
        return false;
    }
    let provider = crate::emulator::provider_for(Some(&record));
    if provider
        .as_ref()
        .is_some_and(|p| p.assert_runtime_available(&record).is_err())
    {
        return false;
    }
    if !context::game_context(ctx, game, None)
        .is_ok_and(|c| c.path_context.executable_path.is_some())
    {
        return false;
    }
    crate::emulator_disc_identity::is_ready(&record)
}

/// Whether a Windows game on Linux has no usable Wine prefix: none, an
/// invalid one, or one without a user profile. A restore plan refuses all
/// three (`restore_plan::is_unavailable_environment`).
fn prefix_unavailable(record: &Value, context: &GameContext) -> bool {
    let path = &context.path_context;
    if crate::emulator::provider_kind(Some(record)).is_some() || !path.uses_windows_compatibility()
    {
        return false;
    }
    !path.wine_prefix_path.as_deref().is_some_and(|prefix| {
        context::validate_wine_prefix(prefix)
            && crate::custom_path::wine_user_profile_path(prefix).is_some()
    })
}

pub fn run_detailed(
    ctx: &Ctx,
    game: &GameId,
    trigger: SyncTrigger,
    supplied: Option<GameContext>,
    expected_remote_hash: Option<Option<String>>,
) -> Outcome {
    if !ctx.can_access() {
        return Outcome::skipped();
    }
    let pending = sync::is_deletion_pending(ctx, game).unwrap_or_else(|error| {
        log::error!("[Cloud Save] Failed to inspect pending deletion: {error}");
        true
    });
    if pending {
        log::warn!(
            "[Cloud Save] Automatic sync blocked by pending deletion ({})",
            trigger.as_str()
        );
        emit(ctx, game, trigger, AutomaticSyncStatus::Cancelled);
        return Outcome {
            status: OutcomeStatus::Cancelled,
            result: None,
            error_code: Some("cloud_save_delete_pending".into()),
        };
    }
    if !is_enabled(ctx, game) {
        return Outcome::skipped();
    }
    let Some(record) = ctx.cloud_save_game(game) else {
        return Outcome::skipped();
    };
    let platform = record.get("platform").and_then(Value::as_str);
    if !eligibility::is_v2_supported(&game.shop, platform, &game.object_id)
        || ctx.game_running(game)
    {
        return Outcome::skipped();
    }
    if eligibility::disc_provider(&game.shop, platform).is_some()
        && !eligibility::has_cloud_save_disc(&record)
    {
        return Outcome::skipped();
    }
    let context = match supplied {
        Some(c) => c,
        None => match context::game_context(ctx, game, None) {
            Ok(c) => c,
            Err(error) => {
                log::error!("[Cloud Save] Failed to resolve automatic sync context: {error}");
                emit(ctx, game, trigger, AutomaticSyncStatus::Failed);
                return Outcome {
                    status: classify_failure(trigger, None),
                    result: None,
                    error_code: None,
                };
            }
        },
    };
    if context.path_context.executable_path.is_none() {
        return Outcome::skipped();
    }
    // Before a Windows game's first launch on Linux, its Wine prefix doesn't
    // exist yet: there is nothing local to sync, and the restore would fail
    // (`cloud_save_restore_prefix_*`). The pre-launch sync creates the prefix
    // and restores then (`launch::prepare_prefix_for_cloud_save`).
    if matches!(
        trigger,
        SyncTrigger::GamePageOpen | SyncTrigger::EnvironmentChanged
    ) && prefix_unavailable(&record, &context)
    {
        log::info!(
            "[Cloud Save] Automatic sync waits for the game's Wine prefix ({})",
            trigger.as_str()
        );
        return Outcome::skipped();
    }
    let key = serde_json::to_string(&serde_json::json!([
        trigger.as_str(),
        context.environment_id,
        match &expected_remote_hash {
            None => serde_json::json!(["anchor"]),
            Some(hash) => serde_json::json!(["expected", hash]),
        },
    ]))
    .unwrap_or_default();

    coordinate(game, &key, || {
        let (accepted, observation) = if trigger == SyncTrigger::GamePageOpen {
            begin_observation(game, trigger)
        } else {
            (true, None)
        };
        if !accepted {
            return Outcome::skipped();
        }
        let latest = Arc::new(Mutex::new(None::<ProgressStage>));
        let latest_for_progress = latest.clone();
        let emit_ctx = crate::ctx::try_ctx();
        let progress_game = game.clone();
        let progress: SyncProgressFn = Arc::new(move |p| {
            *latest_for_progress
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(p.stage);
            if let Some(ctx) = &emit_ctx {
                (ctx.emit)(Event::AutomaticSync(AutomaticSyncEvent {
                    game_id: progress_game.clone(),
                    trigger,
                    status: AutomaticSyncStatus::Progress,
                    progress: Some(p),
                    result: None,
                    error_code: None,
                }));
            }
        });
        match sync::sync_game(
            ctx,
            game,
            trigger,
            Some(progress),
            Some(context.clone()),
            expected_remote_hash.clone(),
        ) {
            Ok(result) => {
                finish_observation(game, trigger, observation, false);
                log::info!(
                    "[Cloud Save] Automatic sync finished ({} {} {} -> {})",
                    trigger.as_str(),
                    result.action.as_str(),
                    result.initial_state.as_str(),
                    result.final_state.as_str()
                );
                let status = if result.action == SyncAction::Conflict {
                    AutomaticSyncStatus::Conflict
                } else {
                    AutomaticSyncStatus::Completed
                };
                (ctx.emit)(Event::AutomaticSync(AutomaticSyncEvent {
                    game_id: game.clone(),
                    trigger,
                    status,
                    progress: None,
                    result: Some(result.clone()),
                    error_code: None,
                }));
                Outcome {
                    status: OutcomeStatus::Completed,
                    result: Some(result),
                    error_code: None,
                }
            }
            Err(error) => {
                finish_observation(game, trigger, observation, true);
                if sync::is_cancellation(&error) {
                    log::warn!(
                        "[Cloud Save] Automatic sync cancelled ({}: {error})",
                        trigger.as_str()
                    );
                    emit(ctx, game, trigger, AutomaticSyncStatus::Cancelled);
                    return Outcome {
                        status: OutcomeStatus::Cancelled,
                        result: None,
                        error_code: None,
                    };
                }
                let code = error.code();
                log::error!(
                    "[Cloud Save] Automatic sync failed ({}: {error})",
                    trigger.as_str()
                );
                (ctx.emit)(Event::AutomaticSync(AutomaticSyncEvent {
                    game_id: game.clone(),
                    trigger,
                    status: AutomaticSyncStatus::Failed,
                    progress: None,
                    result: None,
                    error_code: code.clone(),
                }));
                let stage = *latest.lock().unwrap_or_else(|e| e.into_inner());
                Outcome {
                    status: classify_failure(trigger, stage),
                    result: None,
                    error_code: code,
                }
            }
        }
    })
}

pub fn run_post_exit(ctx: &Ctx, game: &GameId) -> Option<SyncResult> {
    let guard = consume_launch_guard(game);
    if !ctx.can_access() {
        return None;
    }
    let Some(guard) = guard.filter(|g| g.upload_allowed) else {
        log::warn!("[Cloud Save] Post-exit upload blocked by launch guard");
        return None;
    };
    let context = match context::game_context(ctx, game, None) {
        Ok(c) if c.environment_id == guard.environment_id => c,
        _ => {
            log::warn!("[Cloud Save] Post-exit upload blocked after environment change");
            return None;
        }
    };
    run_detailed(
        ctx,
        game,
        SyncTrigger::PostExit,
        Some(context),
        Some(guard.base_remote_hash),
    )
    .result
}
