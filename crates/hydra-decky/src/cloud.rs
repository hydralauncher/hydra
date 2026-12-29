//! Hydra Cloud saves v2 for a Steam game or a custom game, through
//! `hydra-cloud-save`.
//!
//! What every command answers about a game's save, `cloud`:
//!
//! ```text
//! { "available": true, "state": "synced" | "partial" | "local-ahead" |
//!   "remote-ahead" | "conflict" | "untracked", "automatic": bool,
//!   "remoteUpdatedAt": iso | null, "localUpdatedAt": iso | null,
//!   "action": the last sync's action | null, "checkedAt": iso }
//! { "available": false, "reason": "<code>" }
//! ```

use std::sync::Arc;

use hydra_cloud_save::automatic::{self, LaunchGuard, Mode, OutcomeStatus};
use hydra_cloud_save::context::{self, Overrides};
use hydra_cloud_save::environment::PrefixIdentityMode;
use hydra_cloud_save::launch::{self, PreparedPrefix};
use hydra_cloud_save::model::{
    CloudSaveState, ConflictResolution, SyncAction, SyncResult, SyncTrigger,
};
use hydra_cloud_save::{Ctx, details, sync as engine};
use hydra_core::library_actions::now_iso;
use hydra_db::keys;
use serde_json::{Value, json};

use crate::app::App;
use crate::game_ref::GameRef;
use crate::library::{self, Obj};
use crate::{Res, fail};

fn unavailable(reason: &str) -> Value {
    json!({ "available": false, "reason": reason, "checkedAt": now_iso() })
}

pub(crate) fn reason_of(error: &hydra_cloud_save::Error) -> String {
    error.code().unwrap_or_else(|| {
        if error.transport {
            "offline".to_string()
        } else {
            error.message.clone()
        }
    })
}

/// The cloud save context, once the game can sync here: a subscription, an
/// install on this machine, and its Proton prefix in the record.
fn ready(app: &App, game: &GameRef) -> Result<Arc<Ctx>, Value> {
    let ctx = app.cloud_ctx(app.state.borrow().running());
    if !ctx.can_access() {
        return Err(unavailable("no_subscription"));
    }
    if library::install(app, game).is_none() {
        return Err(unavailable("not_installed"));
    }
    Ok(ctx)
}

/// The game's save state now (an analysis: the local files are hashed and
/// the cloud snapshot read), kept for the list.
fn inspect(app: &App, ctx: &Ctx, game: &GameRef, action: Option<SyncAction>) -> Value {
    inspect_with_hash(app, ctx, game, action).0
}

/// [`inspect`], and the hash of the cloud's save.
fn inspect_with_hash(
    app: &App,
    ctx: &Ctx,
    game: &GameRef,
    action: Option<SyncAction>,
) -> (Value, Option<String>) {
    let (cloud, remote_hash) = match details::overview(ctx, &game.id()) {
        Ok(overview) => (
            json!({
                "available": true,
                "state": overview.state.as_str(),
                "automatic": overview.is_automatic_sync_enabled,
                "remoteUpdatedAt": overview.active_remote_snapshot.as_ref().map(|s| s.updated_at.clone()),
                "localUpdatedAt": overview.local_snapshot_summary.updated_at,
                "action": action.map(SyncAction::as_str),
                "checkedAt": now_iso(),
            }),
            overview
                .active_remote_snapshot
                .as_ref()
                .map(|s| s.aggregate_hash.clone()),
        ),
        Err(error) => (unavailable(&reason_of(&error)), None),
    };
    remember(app, game, &cloud);
    (cloud, remote_hash)
}

fn remember(app: &App, game: &GameRef, cloud: &Value) {
    app.state.borrow_mut().put_cloud(&game.key(), cloud);
    app.state.borrow().save();
}

fn state_of(cloud: &Value) -> Option<&str> {
    cloud.get("state").and_then(Value::as_str)
}

pub fn status(app: &App, game: &GameRef) -> Res<Value> {
    Ok(match ready(app, game) {
        Ok(ctx) => inspect(app, &ctx, game, None),
        Err(cloud) => {
            remember(app, game, &cloud);
            cloud
        }
    })
}

/// The game is starting. Its save can't be restored any more, so nothing is
/// synced now: the session may upload when it ends only if the save is in
/// step with the cloud now. The launch guard that says so is kept for
/// [`after_session`], with the cloud's save of now as its base.
pub fn before_session(app: &App, game: &GameRef) -> Value {
    let ctx = match ready(app, game) {
        Ok(ctx) => ctx,
        Err(cloud) => return cloud,
    };
    let id = game.id();
    let (cloud, remote_hash) = inspect_with_hash(app, &ctx, game, None);
    if !automatic::is_enabled(&ctx, &id) {
        return cloud;
    }
    let in_step = matches!(
        state_of(&cloud),
        Some("synced" | "local-ahead" | "untracked")
    );
    if !in_step {
        return cloud;
    }
    let Some((executable, prefix)) = library::install(app, game) else {
        return cloud;
    };
    let prepared = match &prefix {
        Some(prefix) => launch::prepare_steam_prefix(prefix),
        None => PreparedPrefix::default(),
    };
    let overrides = Overrides {
        executable_path: Some(executable),
        wine_prefix_path: prepared.wine_prefix_path.clone().map(Some),
        prefix_generation_override: prepared.generation_override.clone(),
    };
    let context = match context::game_context(&ctx, &id, Some(&overrides)) {
        Ok(context) => context,
        Err(error) => {
            log::warn!("cloud save environment of {}: {error}", game.db_key());
            return cloud;
        }
    };
    let guard = LaunchGuard {
        upload_allowed: prepared.safe_for_upload
            && context.prefix_identity_mode != PrefixIdentityMode::Session,
        environment_id: context.environment_id,
        base_remote_hash: remote_hash,
        created_at: now_iso(),
    };
    app.state.borrow_mut().put_guard(&game.key(), &guard);
    app.state.borrow().save();
    cloud
}

/// The game closed: the launcher's post-exit upload, under the guard its
/// pre-launch sync left.
pub fn after_session(app: &App, game: &GameRef) -> Value {
    let guard = app.state.borrow_mut().take_guard(&game.key());
    app.state.borrow().save();
    let ctx = match ready(app, game) {
        Ok(ctx) => ctx,
        Err(cloud) => return cloud,
    };
    let id = game.id();
    let mut action = None;
    if let Some(guard) = guard {
        automatic::set_launch_guard(&id, guard);
        action = automatic::run_post_exit(&ctx, &id).map(|result| result.action);
    }
    inspect(app, &ctx, game, action)
}

pub(crate) fn finished(
    app: &App,
    ctx: &Ctx,
    game: &GameRef,
    result: hydra_cloud_save::Result<SyncResult>,
) -> Res<Value> {
    match result {
        Ok(result) => Ok(inspect(app, ctx, game, Some(result.action))),
        Err(error) => fail(&reason_of(&error), error.message),
    }
}

pub(crate) fn require(app: &App, game: &GameRef) -> Res<Arc<Ctx>> {
    ready(app, game).or_else(|cloud| {
        let reason = cloud
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("unavailable");
        fail(reason, "cloud saves are not available for this game here")
    })
}

/// The "Sync now" button: both directions.
pub fn sync(app: &App, game: &GameRef) -> Res<Value> {
    let ctx = require(app, game)?;
    let result = engine::sync_game(&ctx, &game.id(), SyncTrigger::Manual, None, None, None);
    finished(app, &ctx, game, result)
}

/// A conflict's answer: `local` keeps this machine's save, `cloud` the
/// cloud's.
pub fn resolve(app: &App, game: &GameRef, side: &str) -> Res<Value> {
    let resolution = match side {
        "local" => ConflictResolution::KeepLocal,
        "cloud" => ConflictResolution::KeepRemote,
        other => return fail("bad_request", format!("local or cloud, not {other}")),
    };
    let ctx = require(app, game)?;
    let result = engine::resolve_conflict(&ctx, &game.id(), resolution, None);
    finished(app, &ctx, game, result)
}

pub fn set_automatic(app: &App, game: &GameRef, enabled: bool) -> Res<Value> {
    let ctx = require(app, game)?;
    match automatic::set_enabled(&ctx, &game.id(), enabled) {
        Ok(_) => Ok(inspect(app, &ctx, game, None)),
        Err(error) => fail(&reason_of(&error), error.message),
    }
}

/// While no game runs: the launcher's automatic sync for every Steam game
/// and custom game of the library installed here, so a save made on another
/// machine is in place before the game starts. Answers the games whose save
/// changed or needs the player.
pub fn sweep(app: &App) -> Res<Value> {
    let running = app.state.borrow().running();
    let ctx = app.cloud_ctx(running.clone());
    if !ctx.can_access() {
        return Ok(json!([]));
    }
    let records: Vec<(String, Obj)> = match app.db.entries(keys::GAMES) {
        Ok(records) => records,
        Err(error) => return fail("database", error.to_string()),
    };
    let mut changed = Vec::new();
    for (_, record) in records {
        if library::is_deleted(&record) {
            continue;
        }
        let Some(game) = library::game_ref(&record) else {
            continue;
        };
        if running.contains(&game.key()) {
            continue;
        }
        if automatic::read_mode(&app.db, &game.object_id, &game.shop) != Mode::V2
            || !library::is_installed(app, &game)
        {
            continue;
        }
        if library::install(app, &game).is_none() {
            continue;
        }
        let outcome =
            automatic::run_detailed(&ctx, &game.id(), SyncTrigger::GamePageOpen, None, None);
        if outcome.status == OutcomeStatus::Offline {
            break;
        }
        let action = outcome.result.as_ref().map(|result| result.action);
        let cloud = inspect(app, &ctx, &game, action);
        let restored = action == Some(SyncAction::Restore) || action == Some(SyncAction::Merge);
        let conflict = outcome
            .result
            .as_ref()
            .is_some_and(|result| result.final_state == CloudSaveState::Conflict);
        if restored || conflict {
            let record = library::record(app, &game).unwrap_or(record.clone());
            changed.push(json!({ "game": library::view(app, &record), "cloud": cloud }));
        }
    }
    Ok(Value::Array(changed))
}
