//! Cloud saves v2 in the app: wires `hydra-cloud-save` to the database, the
//! Hydra API and the process watcher, runs the automatic syncs around a
//! game session (the upload on close) and the launch gate.

use hydra_cloud_save::Ctx;
use hydra_cloud_save::automatic::{self, Mode};
use hydra_cloud_save::launch::{PreLaunch, PreparedPrefix};
use hydra_cloud_save::model::GameId;
use hydra_launch::watcher::Lifecycle;
use serde_json::Value;

use crate::{app, nav, shell, ui_thread};

pub fn init() {
    let core = app::core();
    // the automatic sync and emulator cloud save defaults' migrations, once,
    // before anything reads the mode
    hydra_cloud_save::default_migration::run_startup_migrations(&core.db);
    hydra_cloud_save::init(Ctx {
        db: core.db.clone(),
        api: core.api.clone(),
        user_data: core.native_dir.clone(),
        temp_dir: std::env::temp_dir(),
        is_game_running: Box::new(is_game_running),
        emit: Box::new(|event| {
            // the game page's cloud saves follow these events
            ui_thread::invoke(move |_| crate::cloud_save::page::on_event(event));
        }),
    });
    // the emulator saves providers (RetroArch, RPCS3, shadPS4)
    hydra_emulators::cloud_save_retroarch::register(core.db.clone(), core.native_dir.clone());
    hydra_emulators::cloud_save_rpcs3::register(core.db.clone(), core.api.clone());
    hydra_emulators::cloud_save_shadps4::register(core.db.clone(), core.api.clone());
    // the recompilation ports
    let db = core.db.clone();
    hydra_emulators::cloud_save_recompilation::register(
        core.db.clone(),
        Box::new(move || {
            let prefs: Option<Value> = db.get(hydra_db::keys::USER_PREFERENCES);
            prefs
                .as_ref()
                .and_then(|p| p.get("downloadsPath"))
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| crate::game::default_downloads_path().into())
        }),
    );
    // a Windows game's default Wine prefix on Linux. It runs on the
    // overview's worker thread: the database handle is captured (app::db()
    // is the UI thread's and panicked there, leaving the cloud saves modal
    // on its skeleton)
    let db = core.db.clone();
    hydra_cloud_save::context::set_default_prefix_resolver(Box::new(move |_game, object_id| {
        let prefs: Option<Value> = db.get(hydra_db::keys::USER_PREFERENCES);
        let roots = hydra_launch::wine::Roots::current()?;
        let prefix = hydra_launch::wine::effective_prefix(
            &roots,
            prefs.as_ref().and_then(Value::as_object),
            None,
            Some(object_id),
        )?;
        Some(
            hydra_launch::wine::resolve_prefix_path(
                &prefix.to_string_lossy(),
                &hydra_launch::wine::home(),
            )
            .to_string_lossy()
            .into_owned(),
        )
    }));
    // a managed Epic install's owner/artifact prefix
    hydra_cloud_save::context::set_managed_epic_prefix_resolver(Box::new(|game| {
        let invalid = || "compatibility-prefix-invalid".to_string();
        let record = game.as_object().ok_or_else(invalid)?;
        let (owner, artifact, _) =
            hydra_epic::service::installation_of(record).ok_or_else(invalid)?;
        let runtime = super::epic_linux::runtime().ok_or_else(invalid)?;
        runtime
            .resolve_prefix_path(
                &hydra_epic::cloud_saves::game_choices(record),
                &owner,
                &artifact,
            )
            .map(|prefix| prefix.to_string_lossy().into_owned())
            .map_err(|error| error.0)
    }));
    hydra_launch::watcher::add_lifecycle_hook(on_lifecycle);
}

/// The game is running: a watched session, an emulator or recompilation
/// session on the game, or the recompilation port itself.
pub fn is_game_running(game: &GameId) -> bool {
    let key = game.level_key();
    super::games::is_running_now(&key)
        || hydra_launch::watcher::is_external_running(&key)
        || hydra_cloud_save::recompilation::parse_cloud_save_object_id(&game.shop, &game.object_id)
            .and_then(|(id, slug)| hydra_emulators::recompilation::Ref::parse(&id, &slug))
            .is_some_and(|port| hydra_emulators::recompilation::is_running(&port))
}

/// The cloud save half of a launch's Linux compatibility setup: a Windows
/// executable on Linux, with a v2 sync due, gets its Wine prefix made ready
/// for the restore first (umu-run createprefix, the launcher window showing
/// its progress). Managed Epic installs and other launches pass through.
fn prepare_linux_compatibility(ctx: &Ctx, id: &GameId, executable: &str) -> PreparedPrefix {
    #[cfg(target_os = "macos")]
    if hydra_launch::is_windows_executable(executable) {
        return prepare_mac_prefix(ctx, id, executable);
    }
    if !cfg!(target_os = "linux") || !executable.to_lowercase().ends_with(".exe") {
        return PreparedPrefix::default();
    }
    // A Steam install comes first: its executable runs in the library's
    // compatdata prefix (written into the record now), which the cloud save
    // never creates (Proton does through Steam). The launch thread: the
    // context's database, not app::db() (the UI thread's)
    let db = ctx.db.clone();
    if let Some(prefix) =
        hydra_launch::steam_compatibility_prefix(&db, &id.shop, &id.object_id, executable)
    {
        if !automatic::can_run(ctx, id) {
            return PreparedPrefix::default();
        }
        let prefix = prefix.to_string_lossy().into_owned();
        let ready = hydra_cloud_save::launch::prefix_ready_for_restore(&prefix);
        log::info!("[Cloud Save] Resolved Steam compatibility prefix {prefix} (ready {ready})");
        return PreparedPrefix {
            wine_prefix_path: Some(prefix),
            ready_for_restore: ready,
            safe_for_upload: ready,
            generation_override: None,
        };
    }
    let game = ctx.game(id);
    let managed_epic = id.shop == "epic"
        && game
            .as_ref()
            .and_then(|g| g.get("epicInstallation"))
            .is_some_and(|i| !i.is_null());
    if managed_epic {
        return PreparedPrefix::default();
    }
    // stale compatibility processes go before the restore touches the prefix
    hydra_launch::cleanup_stale_compatibility_processes_for(&db, &id.shop, &id.object_id);
    if !automatic::can_run(ctx, id) {
        return PreparedPrefix::default();
    }
    let prefs: Option<Value> = db.get(hydra_db::keys::USER_PREFERENCES);
    let compat = hydra_launch::compatibility_context(
        game.as_ref().and_then(Value::as_object),
        prefs.as_ref().and_then(Value::as_object),
        &id.object_id,
    );
    let prefix = compat
        .wine_prefix
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    log::info!(
        "[Cloud Save] Resolved authoritative launch prefix {}:{} {prefix:?}",
        id.shop,
        id.object_id
    );
    let status_key = format!("{}:{}", id.shop, id.object_id);
    hydra_cloud_save::launch::prepare_prefix_for_cloud_save(
        ctx,
        prefix.as_deref(),
        |prefix| {
            hydra_launch::umu::prepare_prefix(
                std::path::Path::new(prefix),
                compat.proton_path.as_deref(),
                Some(&id.object_id),
                Some(&status_key),
                compat.proton_log,
            )
        },
        |prefix| {
            hydra_launch::wine::resolve_prefix_path(prefix, &hydra_launch::wine::home())
                .to_string_lossy()
                .into_owned()
        },
    )
}

/// The same on macOS: a Windows game with a v2 sync due gets the prefix it
/// launches in made by Hydra's Wine first.
#[cfg(target_os = "macos")]
fn prepare_mac_prefix(ctx: &Ctx, id: &GameId, executable: &str) -> PreparedPrefix {
    use hydra_launch::mac_wine;
    if !automatic::can_run(ctx, id) {
        return PreparedPrefix::default();
    }
    let game = ctx.game(id);
    let game = game.as_ref().and_then(Value::as_object);
    let prefs: Option<serde_json::Map<String, Value>> =
        ctx.db.get(hydra_db::keys::USER_PREFERENCES);
    let prefix = hydra_launch::game_prefix(prefs.as_ref(), game, &id.object_id)
        .map(|prefix| prefix.to_string_lossy().into_owned());
    let key = format!("{}:{}", id.shop, id.object_id);
    hydra_cloud_save::launch::prepare_prefix_for_cloud_save(
        ctx,
        prefix.as_deref(),
        |prefix| {
            mac_wine::prepare(&mac_wine::Program {
                key: &key,
                executable: std::path::Path::new(executable),
                prefix: std::path::Path::new(prefix),
                launch_options: None,
                settings: mac_wine::Settings::of(game, prefs.as_ref()),
            })
            .map_err(|error| error.to_string())
        },
        |prefix| {
            hydra_launch::wine::resolve_prefix_path(prefix, &hydra_launch::wine::home())
                .to_string_lossy()
                .into_owned()
        },
    )
}

/// The v2 post-exit upload on close, then the save stats, which read the
/// files that upload just hashed. Runs on its own thread (the hook is on the
/// watcher's).
fn on_lifecycle(event: Lifecycle, key: &str, _game: &serde_json::Map<String, Value>) {
    let Some((shop, object_id)) = key.split_once(':') else {
        return;
    };
    if event != Lifecycle::Closed || crate::cloud_save::page::automatic_sync_blocked() {
        return;
    }
    let id = GameId::new(shop, object_id);
    std::thread::spawn(move || {
        if let Some(ctx) = hydra_cloud_save::ctx::try_ctx()
            && automatic::mode(&ctx, &id) == Mode::V2
        {
            automatic::run_post_exit(&ctx, &id);
        }
        super::save_stats::after_exit(&id);
    });
}

/// The automatic sync for an environment change: the game's executable
/// changed (picked, linked); runs in the background.
pub fn sync_environment_changed(shop: &str, object_id: &str) {
    if crate::cloud_save::page::automatic_sync_blocked() {
        return;
    }
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        return;
    };
    let id = GameId::new(shop, object_id);
    std::thread::spawn(move || {
        let outcome = automatic::run_detailed(
            &ctx,
            &id,
            hydra_cloud_save::model::SyncTrigger::EnvironmentChanged,
            None,
            None,
        );
        if let Some(error) = outcome.error_code {
            log::warn!(
                "[Cloud Save] Automatic sync after an executable change failed for {}:{}: {error}",
                id.shop,
                id.object_id
            );
        }
    });
}

/// The cloud save launch gate and the pre-launch sync, on a worker thread.
/// Returns false when the launch must not happen; a conflict or a custom
/// location that needs approval opens the game page with the right modal.
pub fn gate_launch(
    shop: &str,
    object_id: &str,
    executable_path: &str,
    launch: impl FnOnce(),
) -> bool {
    let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
        launch();
        return true;
    };
    let id = GameId::new(shop, object_id);
    let mut launch = Some(launch);
    let gated = hydra_cloud_save::sync::run_with_launch_gate(&id, || {
        let prepared = prepare_linux_compatibility(&ctx, &id, executable_path);
        match hydra_cloud_save::launch::before_launch_prepared(
            &ctx,
            &id,
            executable_path,
            &prepared,
        ) {
            PreLaunch::Proceed => {
                if let Some(launch) = launch.take() {
                    launch();
                }
                true
            }
            PreLaunch::Blocked(param) => {
                if let Some(param) = param {
                    let title = ctx
                        .game(&id)
                        .and_then(|g| g.get("title").and_then(Value::as_str).map(str::to_string))
                        .unwrap_or_else(|| id.object_id.clone());
                    let path = format!(
                        "/game/{}/{}?title={}&{param}=1",
                        id.shop,
                        id.object_id,
                        nav::encode(&title)
                    );
                    ui_thread::invoke(move |cx| shell::navigate(path, cx));
                }
                false
            }
        }
    });
    match gated {
        Ok(launched) => launched,
        Err(error) => {
            log::error!("[Cloud Save] Launch blocked: {error}");
            false
        }
    }
}
