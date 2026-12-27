//! The cloud save gate around launching a game: restore before the game
//! starts, refuse to start on a conflict or a failed restore, and remember
//! whether the session may upload when the game closes.

use crate::approval;
use crate::automatic::{self, LaunchGuard, OutcomeStatus};
use crate::context::{self, Overrides};
use crate::ctx::Ctx;
use crate::environment::{PrefixGenerationOverride, PrefixIdentityMode};
use crate::model::{GameId, SyncAction, SyncTrigger};

/// What the launcher should do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreLaunch {
    Proceed,
    /// Don't start the game. With a search parameter, open the game page with it
    /// (the path approval or the conflict).
    Blocked(Option<&'static str>),
}

/// The Wine prefix a Linux launch of a Windows executable uses, made ready
/// for a restore first (the app runs umu-run).
#[derive(Clone, Debug)]
pub struct PreparedPrefix {
    /// The prefix the context uses (`None`: not a Wine launch).
    pub wine_prefix_path: Option<String>,
    pub ready_for_restore: bool,
    pub safe_for_upload: bool,
    pub generation_override: Option<PrefixGenerationOverride>,
}

impl Default for PreparedPrefix {
    fn default() -> Self {
        PreparedPrefix {
            wine_prefix_path: None,
            ready_for_restore: true,
            safe_for_upload: true,
            generation_override: None,
        }
    }
}

/// `prepare` runs umu-run createprefix on a prefix that isn't ready for a
/// restore (Err: it failed); `resolve` resolves the prefix path. A prefix
/// made just now gets a new generation, and is safe to upload from only when
/// that generation was stored durably.
pub fn prepare_prefix_for_cloud_save(
    ctx: &Ctx,
    prefix: Option<&str>,
    prepare: impl FnOnce(&str) -> Result<(), String>,
    resolve: impl Fn(&str) -> String,
) -> PreparedPrefix {
    prepare_prefix_with(prefix, prepare, resolve, |canonical| {
        crate::environment::rotate_prefix_generation(ctx, canonical)
    })
}

fn prepare_prefix_with(
    prefix: Option<&str>,
    prepare: impl FnOnce(&str) -> Result<(), String>,
    resolve: impl Fn(&str) -> String,
    rotate: impl FnOnce(&str) -> (PrefixGenerationOverride, bool),
) -> PreparedPrefix {
    let Some(prefix) = prefix else {
        return PreparedPrefix {
            wine_prefix_path: None,
            ready_for_restore: false,
            safe_for_upload: false,
            generation_override: None,
        };
    };
    let was_ready = prefix_ready_for_restore(prefix);
    let preparation_failed = !was_ready
        && prepare(prefix)
            .map_err(|error| {
                log::error!("Failed to prepare Wine prefix before cloud save restore: {error}")
            })
            .is_err();
    let canonical = resolve(prefix);
    let ready = prefix_ready_for_restore(&canonical);
    log::info!(
        "[Cloud Save] Wine prefix preparation result: {prefix} -> {canonical}, ready {ready}, preparation failed {preparation_failed}"
    );
    if !ready {
        return PreparedPrefix {
            wine_prefix_path: Some(canonical),
            ready_for_restore: false,
            safe_for_upload: false,
            generation_override: None,
        };
    }
    if was_ready {
        return PreparedPrefix {
            wine_prefix_path: Some(canonical),
            ready_for_restore: true,
            safe_for_upload: !preparation_failed,
            generation_override: None,
        };
    }
    let (generation, durable) = rotate(&canonical);
    PreparedPrefix {
        wine_prefix_path: Some(canonical),
        ready_for_restore: true,
        safe_for_upload: !preparation_failed && durable,
        generation_override: Some(generation),
    }
}

/// A Steam install launched through Steam runs in the library's compatdata
/// prefix, which Steam (not Hydra) creates; it's used as it is, for the
/// restore and the upload only once it has a user profile.
pub fn prepare_steam_prefix(compatibility_prefix: &str) -> PreparedPrefix {
    let ready = prefix_ready_for_restore(compatibility_prefix);
    log::info!(
        "[Cloud Save] Resolved Steam compatibility prefix {compatibility_prefix}: valid {}, ready {ready}",
        context::validate_wine_prefix(compatibility_prefix)
    );
    PreparedPrefix {
        wine_prefix_path: Some(compatibility_prefix.to_string()),
        ready_for_restore: ready,
        safe_for_upload: ready,
        generation_override: None,
    }
}

/// A valid prefix with a user profile (`drive_c/users/<name>`, not Public).
pub fn prefix_ready_for_restore(prefix: &str) -> bool {
    if !context::validate_wine_prefix(prefix) {
        return false;
    }
    // Hydra's Wine on macOS makes a `Default` too
    if cfg!(target_os = "macos") {
        return !hydra_core::wine::user_folders(std::path::Path::new(prefix)).is_empty();
    }
    std::fs::read_dir(std::path::Path::new(prefix).join("drive_c").join("users"))
        .map(|entries| {
            entries.flatten().any(|e| {
                !e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("public")
                    && e.path().is_dir()
            })
        })
        .unwrap_or(false)
}

/// The pre-launch sync for a native (Windows/macOS/Linux) launch that needs
/// no Wine prefix.
pub fn before_launch(ctx: &Ctx, game: &GameId, executable_path: &str) -> PreLaunch {
    before_launch_prepared(ctx, game, executable_path, &PreparedPrefix::default())
}

/// The pre-launch sync with the launch's prepared Wine prefix: an unready
/// prefix skips the restore and the approval check, an unsafe one keeps the
/// session from uploading.
pub fn before_launch_prepared(
    ctx: &Ctx,
    game: &GameId,
    executable_path: &str,
    prepared: &PreparedPrefix,
) -> PreLaunch {
    let should_run = automatic::can_run(ctx, game);
    let prefix_ready_for_restore = prepared.ready_for_restore;
    let prefix_safe_for_upload = prepared.safe_for_upload;
    let context = if should_run {
        context::game_context(
            ctx,
            game,
            Some(&Overrides {
                executable_path: Some(executable_path.to_string()),
                wine_prefix_path: prepared.wine_prefix_path.clone().map(Some),
                prefix_generation_override: prepared.generation_override.clone(),
            }),
        )
        .map_err(|error| log::error!("Failed to resolve cloud save launch environment: {error}"))
        .ok()
    } else {
        None
    };
    let approval = match (&context, prefix_ready_for_restore) {
        (Some(context), true) => approval::create_pre_launch(ctx, game, context)
            .map_err(|error| {
                log::error!("[Cloud Save] Failed to inspect custom restore destinations: {error}")
            })
            .ok()
            .flatten(),
        _ => None,
    };
    if let Some(approval) = approval {
        log::warn!(
            "[Cloud Save] Game launch blocked by an unapproved custom restore path ({})",
            approval.raw_path
        );
        automatic::clear_launch_guard(game);
        return PreLaunch::Blocked(Some("openCloudSavePathApproval"));
    }

    let outcome = if should_run && prefix_ready_for_restore {
        automatic::run_detailed(ctx, game, SyncTrigger::PreLaunch, context.clone(), None)
    } else {
        automatic::Outcome {
            status: OutcomeStatus::Skipped,
            result: None,
            error_code: None,
        }
    };
    let result = outcome.result.as_ref();
    let conflict = result
        .is_some_and(|r| r.trigger == SyncTrigger::PreLaunch && r.action == SyncAction::Conflict);
    if automatic::should_block_launch(result, outcome.status == OutcomeStatus::Failed) {
        log::warn!(
            "[Cloud Save] Game launch blocked by pre-launch sync ({})",
            if conflict {
                "conflict"
            } else {
                "restore_failed"
            }
        );
        automatic::clear_launch_guard(game);
        return PreLaunch::Blocked(conflict.then_some("openCloudSaveConflict"));
    }
    if let Some(context) = context {
        automatic::set_launch_guard(
            game,
            LaunchGuard {
                environment_id: context.environment_id.clone(),
                base_remote_hash: result.and_then(|r| r.remote_hash.clone()),
                upload_allowed: automatic::can_create_upload_guard(
                    prefix_safe_for_upload
                        && context.prefix_identity_mode != PrefixIdentityMode::Session,
                    &context.environment_id,
                    result,
                ),
                created_at: crate::util::now_iso(),
            },
        );
    }
    PreLaunch::Proceed
}
