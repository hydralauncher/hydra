//! The file browser's actions and the destructive ones: add a save
//! location, remove one (also from the active snapshot), sync after a
//! location was re-pointed, and delete the remote snapshot and the local
//! files Hydra found by itself.

use hydra_core::api::Options;

use crate::context;
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::error::{fail, Error, Result};
use crate::model::{
    CustomPath, CustomPathBindings, FileIdentity, GameId, SnapshotRef, SyncResult, SyncTrigger,
};
use crate::remote;
use crate::snapshot;
use crate::sync::{self, SyncProgressFn};
use crate::upload::{self, CreateOptions};
use crate::{approval, recompilation};

fn assert_can_change(ctx: &Ctx, game: &GameId) -> Result<()> {
    if ctx.game_running(game) {
        return fail("cloud_save_custom_path_game_running");
    }
    if sync::is_sync_active(game) {
        return fail("cloud_save_custom_path_sync_active");
    }
    if sync::is_deletion_active(game) {
        return fail("cloud_save_delete_active");
    }
    Ok(())
}

/// The checks before the folder picker opens.
pub fn assert_can_select_custom_path(ctx: &Ctx, game: &GameId, kind: &str) -> Result<()> {
    ctx.assert_subscription()?;
    if kind != "dir" && kind != "file" {
        return fail("cloud_save_custom_path_invalid_kind");
    }
    if kind == "file" {
        // Only emulator games and custom games (a save may sit next to the
        // executable, in a folder that holds the whole game) may pick a
        // single file.
        let record = ctx.game(game);
        let platform = crate::ctx::game_str(record.as_ref(), "platform");
        if game.shop != "custom"
            && crate::eligibility::emulator_provider(&game.shop, platform).is_none()
        {
            return fail("cloud_save_custom_path_file_not_supported");
        }
    }
    assert_can_change(ctx, game)
}

/// Why the scan found no file in a selected location, as an error code
/// (`None`: it found some).
fn selection_failure(local: &snapshot::LocalSnapshot, raw_path: &str) -> Option<&'static str> {
    if local.files.iter().any(|f| f.raw_path == raw_path) {
        return None;
    }
    let coverage: Vec<_> = local
        .coverage
        .iter()
        .filter(|c| c.raw_path.as_deref() == Some(raw_path))
        .collect();
    if coverage.iter().any(|c| {
        c.outcome == "failed"
            || c.outcome == "partial"
            || (!c.enumerated_completely
                && c.outcome != "foreign-environment"
                && c.outcome != "unresolved")
    }) {
        return Some("cloud_save_custom_path_unreadable");
    }
    if coverage.iter().any(|c| c.outcome == "foreign-environment") {
        return Some("cloud_save_custom_path_foreign_environment");
    }
    if coverage.iter().any(|c| c.outcome == "unresolved") {
        return Some("cloud_save_custom_path_environment_unavailable");
    }
    Some("cloud_save_custom_path_empty")
}

/// Adds the folder the user picked (`selected_path`).
pub fn add_custom_path(ctx: &Ctx, game: &GameId, selected_path: &str) -> Result<CustomPath> {
    add_custom_path_of_kind(ctx, game, selected_path, "dir")
}

/// Adds the location the user picked; emulator games may pick a single save
/// file. A location without eligible save files is refused.
pub fn add_custom_path_of_kind(
    ctx: &Ctx,
    game: &GameId,
    selected_path: &str,
    kind: &str,
) -> Result<CustomPath> {
    assert_can_select_custom_path(ctx, game, kind)?;
    let context = context::game_context(ctx, game, None)?;
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let custom = custom_path::canonicalize_selected(selected_path, &custom_context, kind)?;
    let provider = crate::emulator::provider_for(context.game.as_ref());
    if let (Some(provider), Some(record), "file") = (&provider, context.game.as_ref(), kind) {
        let path = std::path::Path::new(&custom.path);
        if !(provider.is_game_save_file(record, None)(path)
            || provider.is_extra_manual_file(record, path))
        {
            return fail("cloud_save_custom_path_empty");
        }
    }
    custom_path_store::assert_no_overlap(ctx, game, &custom.path, &context, None, Vec::new())?;
    let local = snapshot::build(
        ctx,
        game,
        &context,
        Some(CustomPathBindings {
            ready: vec![custom.clone()],
            unresolved: Vec::new(),
        }),
        &[],
        None,
    )?;
    // a location that holds the emulator's own save files is accepted
    let holds_provider_file = match (&provider, context.game.as_ref()) {
        (Some(provider), Some(record)) => {
            let (_, discovery) = crate::emulator::discover(
                provider.as_ref(),
                record,
                &context.environment_id,
                &[],
                None,
            );
            discovery.files.iter().any(|f| {
                if kind == "file" {
                    f.absolute_path == custom.path
                } else {
                    f.absolute_path.starts_with(&format!("{}/", custom.path))
                        || f.absolute_path.starts_with(&format!("{}\\", custom.path))
                }
            })
        }
        _ => false,
    };
    if !holds_provider_file {
        if let Some(code) = selection_failure(&local, &custom.raw_path) {
            return fail(code);
        }
    }
    assert_can_change(ctx, game)?;
    custom_path_store::register_without_overlap(
        ctx,
        game,
        &custom,
        &context,
        None,
        Vec::new(),
        "pending",
    )?;
    Ok(custom)
}

pub fn delete_snapshots_url(game: &GameId) -> String {
    let mut query = Vec::new();
    match recompilation::parse_cloud_save_object_id(&game.shop, &game.object_id) {
        Some((object_id, slug)) => {
            query.push(format!("objectId={}", form_encode(&object_id)));
            query.push(format!("shop={}", form_encode(&game.shop)));
            query.push(format!("recompilationSlug={}", form_encode(&slug)));
        }
        None => {
            query.push(format!("objectId={}", form_encode(&game.object_id)));
            query.push(format!("shop={}", form_encode(&game.shop)));
        }
    }
    format!("/profile/cloud-saves/snapshots?{}", query.join("&"))
}

/// `URLSearchParams` encoding.
fn form_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// DELETE /profile/cloud-saves/snapshots for the game.
pub fn delete_remote_snapshots(ctx: &Ctx, game: &GameId) -> Result<()> {
    if hydra_core::dry_run::skip_cloud_save(&format!(
        "snapshot deletion of {}:{}",
        game.shop, game.object_id
    )) {
        return Err(Error::new(hydra_core::dry_run::CLOUD_SAVE_DRY_RUN_ERROR));
    }
    ctx.assert_subscription()?;
    ctx.api
        .delete(&delete_snapshots_url(game), Options::default())?;
    Ok(())
}

/// Drops a custom location from the active snapshot (or deletes the snapshot
/// when nothing would be left). Retries once on 409.
fn publish_custom_path_removal(
    ctx: &Ctx,
    game: &GameId,
    raw_path: &str,
    context: &context::GameContext,
    bindings: &CustomPathBindings,
    attempt: u32,
) -> Result<()> {
    let result = (|| -> Result<()> {
        let Some(active) = remote::list_snapshots(ctx, game)?.into_iter().next() else {
            return Ok(());
        };
        let manifest = remote::restore_manifest(ctx, &SnapshotRef::from(&active))?;
        if !manifest.custom_path_raw_paths.iter().any(|r| r == raw_path) {
            return Ok(());
        }
        let custom: Vec<String> = manifest
            .custom_path_raw_paths
            .iter()
            .filter(|r| *r != raw_path)
            .cloned()
            .collect();
        let files: Vec<_> = manifest
            .files
            .iter()
            .filter(|f| f.raw_path != raw_path)
            .cloned()
            .collect();
        let used: std::collections::HashSet<&String> =
            files.iter().map(|f| &f.variant_id).collect();
        let variants: Vec<_> = manifest
            .variants
            .iter()
            .filter(|v| used.contains(&v.variant_id))
            .cloned()
            .collect();
        if let Some(identity) =
            crate::emulator_disc_identity::assert_disc_identity(context.game.as_ref())?
        {
            identity.assert_snapshot_files(&files, &bindings.ready)?;
        }
        if files.is_empty() && !variants.is_empty() {
            return fail("cloud_save_custom_path_removal_invalid_empty_snapshot");
        }
        if files.is_empty() && custom.is_empty() {
            return delete_remote_snapshots(ctx, game);
        }
        let hash = snapshot::aggregate_hash(&variants, &files)?;
        let local = snapshot::build(ctx, game, context, Some(bindings.clone()), &[], None)?;
        upload::create_remote_snapshot(
            ctx,
            game,
            &local,
            None,
            &CreateOptions {
                base_version: active.version,
                expected_snapshot_id: Some(active.id.clone()),
                variants: Some(variants),
                files: Some(files),
                custom_path_raw_paths: Some(custom),
                aggregate_hash: Some(hash),
                unresolved_remote_entry_ids: Vec::new(),
                skip_anchor: true,
            },
            None,
        )?;
        Ok(())
    })();
    match result {
        Err(error) if attempt == 0 && error.status == Some(409) => {
            publish_custom_path_removal(ctx, game, raw_path, context, bindings, 1)
        }
        other => other,
    }
}

pub fn remove_custom_path(ctx: &Ctx, game: &GameId, raw_path: &str) -> Result<()> {
    if ctx.game_running(game) {
        return fail("Cloud save custom paths cannot be removed while the game is running");
    }
    if sync::is_deletion_active(game) {
        return fail("cloud_save_delete_active");
    }
    if !raw_path.starts_with(custom_path::PREFIX) {
        return fail("cloud_save_custom_path_invalid");
    }
    sync::run_exclusive(
        game,
        &format!("[\"untrack-custom-path\",{raw_path:?}]"),
        || {
            sync::assert_runtime_available(ctx, game).or_else(|error| {
                if error.is("cloud_save_executable_missing") {
                    Ok(serde_json::Value::Null)
                } else {
                    Err(error)
                }
            })?;
            let context = context::game_context(ctx, game, None)?;
            let custom_context = custom_path::context_from_path_context(&context.path_context);
            custom_path_store::with_store_mutation(
                ctx,
                game,
                &custom_context,
                |_key, bindings, remove| {
                    publish_custom_path_removal(ctx, game, raw_path, &context, bindings, 0)?;
                    remove(raw_path)
                        .map_err(|_| Error::new("cloud_save_custom_path_local_cleanup_failed"))?;
                    approval::dismiss_for_raw_path(game, raw_path);
                    Ok(())
                },
            )
        },
    )
}

pub fn assert_custom_path_can_change(ctx: &Ctx, game: &GameId) -> Result<()> {
    if sync::is_deletion_active(game) {
        return fail("cloud_save_delete_active");
    }
    if ctx.game_running(game) {
        return fail("cloud_save_custom_path_game_running");
    }
    if sync::is_sync_active(game) {
        return fail("cloud_save_custom_path_sync_active");
    }
    Ok(())
}

/// Checks the subscription, and that the location can change (before and
/// after the game context is read).
pub fn create_rebind_approval(
    ctx: &Ctx,
    game: &GameId,
    raw_path: &str,
) -> Result<crate::model::CustomPathApproval> {
    ctx.assert_subscription()?;
    assert_custom_path_can_change(ctx, game)?;
    approval::create_rebind(ctx, game, raw_path, &|| {
        assert_custom_path_can_change(ctx, game)
    })
}

/// The same checks, again right before the binding is written; returns the
/// rebound raw path.
pub fn confirm_rebind_approval(ctx: &Ctx, approval_id: &str, game: &GameId) -> Result<String> {
    ctx.assert_subscription()?;
    assert_custom_path_can_change(ctx, game)?;
    approval::confirm_rebind(ctx, approval_id, game, &|| {
        assert_custom_path_can_change(ctx, game)
    })
}

pub fn sync_after_rebind(
    ctx: &Ctx,
    game: &GameId,
    raw_path: &str,
    on_progress: Option<SyncProgressFn>,
) -> Result<SyncResult> {
    if ctx.game_running(game) {
        return fail("Cloud saves cannot be synchronized while game is running");
    }
    if !custom_path_store::is_registered(ctx, game, raw_path)? {
        return fail("cloud_save_custom_path_not_registered");
    }
    sync::sync_game(
        ctx,
        game,
        SyncTrigger::CustomPathRebind,
        on_progress,
        None,
        None,
    )
}

/// Deletes the remote snapshot, then the local files Hydra discovered on its
/// own (never files under custom locations), then the local sync state. A
/// pending-deletion marker makes it resumable.
pub fn delete_game_cloud_save_data(ctx: &Ctx, game: &GameId) -> Result<()> {
    // the remote snapshot and the local files both stay in a dry run
    if hydra_core::dry_run::skip_cloud_save(&format!(
        "cloud save data deletion of {}:{}",
        game.shop, game.object_id
    )) {
        return Err(Error::new(hydra_core::dry_run::CLOUD_SAVE_DRY_RUN_ERROR));
    }
    let assert_not_running = || -> Result<()> {
        if ctx.game_running(game) {
            return fail("cloud_save_delete_game_running");
        }
        Ok(())
    };
    assert_not_running()?;
    ctx.assert_subscription()?;
    sync::run_deletion(game, "delete-game-cloud-save-data", || {
        let mut phase = sync::pending_deletion_phase(ctx, game)?;
        if phase.is_none() {
            sync::set_pending_deletion(ctx, game, "prepared")?;
            phase = Some("prepared".into());
        }
        let result = (|| -> Result<()> {
            let context = context::game_context(ctx, game, None)?;
            let custom_context = custom_path::context_from_path_context(&context.path_context);
            custom_path_store::with_store_mutation(
                ctx,
                game,
                &custom_context,
                |storage_key, bindings, _remove| {
                    let analysis = crate::analyze::analyze(
                        ctx,
                        game,
                        Some(&context),
                        crate::merge::Direction::Bidirectional,
                        crate::analyze::AnalyzeOptions {
                            custom_path_bindings: Some(bindings.clone()),
                            allow_installation_owned_custom_path_deletion: false,
                        },
                    )?;
                    let deletable = custom_path_store::deletable_source_files(
                        &analysis.local.source_files,
                        bindings,
                        &analysis.local.path_context.platform,
                    );
                    let ids: Vec<String> = deletable.iter().map(|f| f.file_key()).collect();
                    let roots: Vec<String> = deletable
                        .iter()
                        .map(|f| f.local_bindings.concrete_path.clone())
                        .collect();
                    assert_not_running()?;
                    sync::set_pending_deletion(ctx, game, "remote-started")?;
                    phase = Some("remote-started".into());
                    delete_remote_snapshots(ctx, game)?;
                    assert_not_running()?;
                    let environment = analysis.environment_id.clone();
                    let check = || -> Result<()> {
                        assert_not_running()?;
                        context::assert_environment_current(ctx, game, &environment).map(|_| ())
                    };
                    crate::restore::delete_local_targets(
                        &analysis.local,
                        &ids,
                        Some(&check),
                        roots,
                    )?;
                    sync::clear_local_state(ctx, game, storage_key)?;
                    sync::clear_pending_deletion(ctx, game)
                },
            )
        })();
        if result.is_err() && phase.as_deref() == Some("prepared") {
            sync::clear_pending_deletion(ctx, game)?;
        }
        result
    })
}
