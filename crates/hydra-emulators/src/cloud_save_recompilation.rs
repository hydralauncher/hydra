//! Recompilation cloud saves, the ports' side: the provider
//! `hydra_cloud_save::recompilation` reads (the save map, the installed
//! port, the save paths), the `RECOMPILATION_CLOUD_SAVES` flag and the
//! cloud save steps of a play session (the sync before the launch, the
//! post-exit backup).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hydra_cloud_save::automatic::{self, LaunchGuard};
use hydra_cloud_save::context::Overrides;
use hydra_cloud_save::environment::PrefixIdentityMode;
use hydra_cloud_save::launch::PreparedPrefix;
use hydra_cloud_save::model::{GameId, SyncAction, SyncTrigger};
use hydra_core::api::{HydraApi, Options};
use hydra_db::Db;
use serde_json::Value;

use crate::recompilation::{self, Event, Ref};

const FEATURE: &str = "RECOMPILATION_CLOUD_SAVES";
const FEATURE_CACHE_TTL: Duration = Duration::from_secs(10 * 60);
const FEATURE_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const SHOP: &str = "launchbox";

/// The ports' saves for `hydra_cloud_save::recompilation`.
pub struct Saves {
    db: Arc<Db>,
    /// The downloads folder (the default parent of a port's install).
    downloads: Box<dyn Fn() -> PathBuf + Send + Sync>,
}

impl hydra_cloud_save::recompilation::Provider for Saves {
    fn save_map_json(&self) -> &str {
        include_str!("../data/recompilation-saves.json")
    }

    fn installed_executable(&self, object_id: &str, slug: &str) -> Option<String> {
        let r = Ref::parse(object_id, slug)?;
        let state = recompilation::install_state(&self.db, &r, &(self.downloads)());
        if !state.installed {
            return None;
        }
        state.executable_path.filter(|p| !p.is_empty())
    }

    fn resolve_path(&self, template: &str, base_directory: &Path) -> String {
        resolve_save_path(template, base_directory)
    }

    fn runs_through_proton(&self, executable_path: &str) -> bool {
        crate::recompilation_proton::runs_through_proton(Some(executable_path))
    }

    fn resolve_proton_path(&self, slug: &str, template: &str, base_directory: &Path) -> String {
        let prefix = crate::recompilation_proton::wine_prefix(&self.db, slug);
        let mut out =
            recompilation::resolve_path_in(template, base_directory, "", prefix.as_deref())
                .to_string_lossy()
                .into_owned();
        if (template.ends_with('/') || template.ends_with('\\'))
            && !out.ends_with(std::path::MAIN_SEPARATOR)
        {
            out.push(std::path::MAIN_SEPARATOR);
        }
        out
    }

    fn wine_prefix(&self, slug: &str) -> Option<String> {
        crate::recompilation_proton::wine_prefix(&self.db, slug)
            .map(|p| p.to_string_lossy().into_owned())
    }
}

/// A save location's path template, resolved. A trailing separator is
/// kept: it marks a folder.
pub fn resolve_save_path(template: &str, base_directory: &Path) -> String {
    let mut out = recompilation::resolve_path(template, base_directory, "")
        .to_string_lossy()
        .into_owned();
    if (template.ends_with('/') || template.ends_with('\\'))
        && !out.ends_with(std::path::MAIN_SEPARATOR)
    {
        out.push(std::path::MAIN_SEPARATOR);
    }
    out
}

/// Makes the ports' cloud saves available (the app at startup).
pub fn register(db: Arc<Db>, downloads: Box<dyn Fn() -> PathBuf + Send + Sync>) {
    hydra_cloud_save::recompilation::register(Arc::new(Saves { db, downloads }));
}

static FLAG: Mutex<Option<(bool, Instant)>> = Mutex::new(None);

/// Whether the flag is on: `/features` without auth, kept 10 minutes; a
/// failed request reads as off and isn't kept.
pub fn is_enabled(api: &HydraApi) -> bool {
    if let Some((enabled, at)) = *FLAG.lock().unwrap_or_else(|e| e.into_inner())
        && at.elapsed() < FEATURE_CACHE_TTL
    {
        return enabled;
    }
    let options = Options {
        needs_auth: false,
        timeout: Some(FEATURE_REQUEST_TIMEOUT),
    };
    match api.get("/features", &[], options) {
        Ok(features) => {
            let enabled = features
                .as_array()
                .is_some_and(|f| f.iter().any(|v| v.as_str() == Some(FEATURE)));
            *FLAG.lock().unwrap_or_else(|e| e.into_inner()) = Some((enabled, Instant::now()));
            enabled
        }
        Err(error) => {
            log::warn!("Could not load the recompilation cloud save flag: {error}");
            false
        }
    }
}

/// The port's cloud save game.
pub fn game_id(r: &Ref) -> GameId {
    GameId::new(
        SHOP,
        &hydra_cloud_save::recompilation::to_cloud_save_object_id(&r.object_id, &r.slug),
    )
}

/// The pre-launch sync, then the launch guard the post-exit backup needs.
/// False when a conflict holds the launch (the page opens with the
/// conflict).
pub(crate) fn prepare(api: &HydraApi, r: &Ref, executable: &str) -> bool {
    if !is_enabled(api) {
        return true;
    }
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        return true;
    };
    let game = game_id(r);
    if !automatic::can_run(&ctx, &game) {
        return true;
    }
    let prepared = if crate::recompilation_proton::runs_through_proton(Some(executable)) {
        crate::recompilation_proton::prepare_prefix(&ctx, &r.slug)
    } else {
        PreparedPrefix::default()
    };
    if !prepared.ready_for_restore {
        log::warn!(
            "[Cloud Save] {} starts without a sync: its Wine prefix isn't ready",
            r.slug
        );
        return true;
    }
    let overrides = Overrides {
        executable_path: None,
        wine_prefix_path: prepared.wine_prefix_path.clone().map(Some),
        prefix_generation_override: prepared.generation_override.clone(),
    };
    let Ok(context) = hydra_cloud_save::context::game_context(&ctx, &game, Some(&overrides)) else {
        return true;
    };
    let outcome = automatic::run_detailed(
        &ctx,
        &game,
        SyncTrigger::PreLaunch,
        Some(context.clone()),
        None,
    );
    let Some(result) = outcome.result.as_ref() else {
        return true;
    };
    if result.action == SyncAction::Conflict {
        recompilation::emit(Event::CloudSaveConflict {
            object_id: r.object_id.clone(),
            slug: r.slug.clone(),
        });
        return false;
    }
    automatic::set_launch_guard(
        &game,
        LaunchGuard {
            environment_id: context.environment_id.clone(),
            base_remote_hash: result.remote_hash.clone(),
            upload_allowed: automatic::can_create_upload_guard(
                prepared.safe_for_upload
                    && context.prefix_identity_mode != PrefixIdentityMode::Session,
                &context.environment_id,
                Some(result),
            ),
            created_at: hydra_cloud_save::util::now_iso(),
        },
    );
    true
}

/// Clears the launch guard (the port didn't start).
pub(crate) fn clear_guard(r: &Ref) {
    automatic::clear_launch_guard(&game_id(r));
}

/// The backup when a session ends: the automatic post-exit cloud save,
/// when the launch set a guard. Runs on its own thread; join it to wait.
pub(crate) fn post_exit(r: &Ref) -> Option<std::thread::JoinHandle<()>> {
    let game = game_id(r);
    if !automatic::has_launch_guard(&game) {
        return None;
    }
    let ctx = hydra_cloud_save::ctx::try_ctx()?;
    std::thread::Builder::new()
        .name("recompilation-cloud-save".into())
        .spawn(move || {
            automatic::run_post_exit(&ctx, &game);
        })
        .map_err(|e| log::error!("Failed to sync recompilation save after exit: {e}"))
        .ok()
}

/// The cloud save game the recompilation page hands the cloud save widget,
/// or None while it shouldn't show.
pub fn page_record(
    details: Option<&Value>,
    state: &recompilation::InstallState,
    flag_enabled: bool,
    r: &Ref,
) -> Option<Value> {
    let details = details?;
    let executable = state.executable_path.as_deref().filter(|p| !p.is_empty())?;
    if !flag_enabled || !state.installed || !state.has_cloud_saves {
        return None;
    }
    let object_id = game_id(r).object_id;
    let text = |pointer: &str| details.pointer(pointer).cloned().unwrap_or(Value::Null);
    Some(serde_json::json!({
        "id": format!("{SHOP}:{object_id}"),
        "shop": SHOP,
        "objectId": object_id,
        "title": text("/game/title"),
        "iconUrl": text("/iconUrl"),
        "libraryHeroImageUrl": text("/game/libraryHeroImageUrl"),
        "logoImageUrl": null,
        "playTimeInMilliseconds": 0,
        "lastTimePlayed": null,
        "remoteId": null,
        "isDeleted": false,
        "executablePath": executable,
        "download": null,
    }))
}
