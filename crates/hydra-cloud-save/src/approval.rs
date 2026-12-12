//! Before Hydra restores files into a custom location this machine hasn't
//! used yet, the user approves (or picks) the folder. One pending approval
//! per game, in memory.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use crate::analyze::{self, AnalyzeOptions};
use crate::context::{self, GameContext};
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::details::unconfigured_custom_path_candidates;
use crate::error::{fail, Result};
use crate::merge::Direction;
use crate::model::{ApprovalFile, CustomPathApproval, GameId, SyncResult, SyncTrigger};
use crate::sync;

struct Pending {
    approval: CustomPathApproval,
    context: GameContext,
    approved_selected_path: Option<String>,
}

fn pending() -> &'static Mutex<HashMap<String, Pending>> {
    static PENDING: OnceLock<Mutex<HashMap<String, Pending>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn file_name(relative: &str) -> String {
    relative
        .replace('\\', "/")
        .split('/')
        .filter(|s| !s.is_empty())
        .next_back()
        .unwrap_or(relative)
        .to_string()
}

pub fn pending_for_game(game: &GameId) -> Option<CustomPathApproval> {
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&game.scope_key())
        .map(|p| p.approval.clone())
}

fn find_scope(id: &str) -> Result<String> {
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(_, p)| p.approval.id == id)
        .map(|(k, _)| k.clone())
        .ok_or_else(|| "cloud_save_custom_path_approval_not_found".into())
}

fn create(
    ctx: &Ctx,
    game: &GameId,
    purpose: &str,
    context: &GameContext,
    preserve_id: Option<&str>,
) -> Result<Option<CustomPathApproval>> {
    let scope = game.scope_key();
    let clear = || {
        let mut map = pending().lock().unwrap_or_else(|e| e.into_inner());
        if map.get(&scope).map(|p| p.approval.id.as_str()) != preserve_id {
            map.remove(&scope);
        }
    };
    let analysis = analyze::analyze(
        ctx,
        game,
        Some(context),
        Direction::RestoreOnly,
        AnalyzeOptions::default(),
    )?;
    let Some(manifest) = analysis.remote_manifest.as_ref() else {
        clear();
        return Ok(None);
    };
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let stored = custom_path_store::bindings(ctx, game, &custom_context)?;
    let usable = custom_path_store::usable_bindings(
        ctx,
        game,
        context,
        None,
        &manifest.files,
        Some(stored.clone()),
    )?;
    let bound: HashSet<String> = usable.ready.iter().map(|b| b.raw_path.clone()).collect();
    let candidates = unconfigured_custom_path_candidates(&manifest.files, &bound);
    let Some((raw_path, files)) = candidates.into_iter().next() else {
        clear();
        return Ok(None);
    };
    // An emulator game's single save file is a file.
    let stored_kind = stored
        .ready
        .iter()
        .find(|b| b.raw_path == raw_path)
        .and_then(|b| b.kind.clone())
        .or_else(|| {
            stored
                .unresolved
                .iter()
                .find(|b| b.raw_path == raw_path)
                .and_then(|b| b.kind.clone())
        });
    let relative_paths: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
    let kind = custom_path::infer_kind(
        &raw_path,
        &relative_paths,
        &game.shop,
        crate::ctx::game_str(context.game.as_ref(), "platform"),
        stored_kind.as_deref(),
    );
    let suggested = custom_path::decode(&raw_path, &custom_context)
        .ok()
        .map(|c| c.path);
    let mut can_use_suggested = false;
    if let (Some(path), "dir") = (&suggested, kind.as_str()) {
        can_use_suggested = custom_path::validate_for_restore(&raw_path, &custom_context)
            .ok()
            .flatten()
            .is_some()
            && custom_path_store::assert_no_overlap(
                ctx,
                game,
                path,
                context,
                Some(&raw_path),
                files.iter().map(|f| f.relative_path.clone()).collect(),
            )
            .is_ok();
    }
    let mut approval_files: Vec<ApprovalFile> = files
        .iter()
        .map(|f| ApprovalFile {
            name: file_name(&f.relative_path),
            relative_path: f.relative_path.clone(),
            size_bytes: f.size_bytes,
            last_modified_at: f.last_modified_at.clone(),
        })
        .collect();
    approval_files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    let approval = CustomPathApproval {
        id: uuid::Uuid::new_v4().to_string(),
        game_id: game.clone(),
        purpose: purpose.into(),
        raw_path,
        kind: Some(kind),
        suggested_path: suggested.clone(),
        selected_path: if can_use_suggested { suggested } else { None },
        can_use_suggested_path: can_use_suggested,
        file_count: files.len() as u64,
        total_size_bytes: files.iter().map(|f| f.size_bytes).sum(),
        files: approval_files,
        snapshot_id: Some(manifest.snapshot.id.clone()),
        snapshot_version: Some(manifest.snapshot.version),
    };
    pending().lock().unwrap_or_else(|e| e.into_inner()).insert(
        scope,
        Pending {
            approval: approval.clone(),
            context: context.clone(),
            approved_selected_path: None,
        },
    );
    Ok(Some(approval))
}

/// A pending approval before a launch.
pub fn create_pre_launch(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
) -> Result<Option<CustomPathApproval>> {
    create(ctx, game, "pre-launch", context, None)
}

/// A pending approval for a manual sync.
pub fn create_manual(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
    preserve_id: Option<&str>,
) -> Result<Option<CustomPathApproval>> {
    create(ctx, game, "manual-sync", context, preserve_id)
}

/// Re-points a registered custom location (the file browser's "change
/// location"). `assert_can_change` runs again once the context is read.
pub fn create_rebind(
    ctx: &Ctx,
    game: &GameId,
    raw_path: &str,
    assert_can_change: &dyn Fn() -> Result<()>,
) -> Result<CustomPathApproval> {
    let context = context::game_context(ctx, game, None)?;
    assert_can_change()?;
    if !raw_path.starts_with(custom_path::PREFIX) {
        return fail("cloud_save_custom_path_invalid");
    }
    let analysis = analyze::analyze(
        ctx,
        game,
        Some(&context),
        Direction::RestoreOnly,
        AnalyzeOptions::default(),
    )?;
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let bindings = custom_path_store::bindings(ctx, game, &custom_context)?;
    let ready = bindings
        .ready
        .iter()
        .find(|b| b.raw_path == raw_path)
        .cloned();
    let unresolved = bindings
        .unresolved
        .iter()
        .find(|b| b.raw_path == raw_path)
        .cloned();
    let files: Vec<_> = analysis
        .remote_manifest
        .as_ref()
        .map(|m| {
            m.files
                .iter()
                .filter(|f| f.raw_path == raw_path)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let stored_kind = ready
        .as_ref()
        .and_then(|b| b.kind.clone())
        .or_else(|| unresolved.as_ref().and_then(|b| b.kind.clone()));
    let relative_paths: Vec<&str> = files.iter().map(|f| f.relative_path.as_str()).collect();
    let kind = custom_path::infer_kind(
        raw_path,
        &relative_paths,
        &game.shop,
        crate::ctx::game_str(context.game.as_ref(), "platform"),
        stored_kind.as_deref(),
    );
    if ready.is_none() && unresolved.is_none() && files.is_empty() {
        return fail("cloud_save_custom_path_not_registered");
    }
    let mut suggested = ready
        .as_ref()
        .map(|b| b.path.clone())
        .or_else(|| unresolved.as_ref().and_then(|u| u.path_hint.clone()));
    let mut selected = ready.as_ref().map(|b| b.path.clone());
    let mut can_use_suggested = false;
    if ready.is_none() {
        match custom_path::decode(raw_path, &custom_context) {
            Ok(decoded) => {
                suggested = Some(decoded.path);
                can_use_suggested = kind == "dir"
                    && custom_path::validate_for_restore(raw_path, &custom_context)
                        .ok()
                        .flatten()
                        .is_some();
                selected = if can_use_suggested {
                    suggested.clone()
                } else {
                    None
                };
            }
            Err(_) => {
                can_use_suggested = false;
                selected = None;
            }
        }
    }
    if let Some(path) = &selected {
        if custom_path_store::assert_no_overlap(
            ctx,
            game,
            path,
            &context,
            Some(raw_path),
            files.iter().map(|f| f.relative_path.clone()).collect(),
        )
        .is_err()
        {
            selected = None;
            can_use_suggested = false;
        }
    }
    let mut approval_files: Vec<ApprovalFile> = files
        .iter()
        .map(|f| ApprovalFile {
            name: file_name(&f.relative_path),
            relative_path: f.relative_path.clone(),
            size_bytes: f.size_bytes,
            last_modified_at: f.last_modified_at.clone(),
        })
        .collect();
    approval_files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    let approval = CustomPathApproval {
        id: uuid::Uuid::new_v4().to_string(),
        game_id: game.clone(),
        purpose: "custom-path-rebind".into(),
        raw_path: raw_path.to_string(),
        kind: Some(kind),
        suggested_path: suggested,
        selected_path: selected,
        can_use_suggested_path: can_use_suggested,
        file_count: files.len() as u64,
        total_size_bytes: files.iter().map(|f| f.size_bytes).sum(),
        files: approval_files,
        snapshot_id: analysis
            .remote_manifest
            .as_ref()
            .map(|m| m.snapshot.id.clone()),
        snapshot_version: analysis
            .remote_manifest
            .as_ref()
            .map(|m| m.snapshot.version),
    };
    pending().lock().unwrap_or_else(|e| e.into_inner()).insert(
        game.scope_key(),
        Pending {
            approval: approval.clone(),
            context,
            approved_selected_path: ready.map(|b| b.path),
        },
    );
    Ok(approval)
}

/// The user picked a folder.
pub fn select(ctx: &Ctx, id: &str, selected_path: &str) -> Result<CustomPathApproval> {
    let scope = find_scope(id)?;
    let (approval, context) = {
        let map = pending().lock().unwrap_or_else(|e| e.into_inner());
        let p = map
            .get(&scope)
            .ok_or("cloud_save_custom_path_approval_not_found")?;
        (p.approval.clone(), p.context.clone())
    };
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let is_file = std::fs::metadata(selected_path)
        .map(|m| m.is_file())
        .unwrap_or(false);
    let mut selected = custom_path::canonicalize_selected(
        selected_path,
        &custom_context,
        if is_file { "file" } else { "dir" },
    )?;
    if approval.kind.as_deref() == Some("file") {
        // a file approval takes the file itself, or a folder that holds it
        let destination = if selected.kind.as_deref() == Some("file") {
            selected.path.clone()
        } else {
            let relative = approval
                .files
                .first()
                .map(|f| f.relative_path.clone())
                .unwrap_or_default();
            std::path::Path::new(&selected.path)
                .join(relative)
                .to_string_lossy()
                .into_owned()
        };
        selected = custom_path::validate_bound_for_restore(
            &approval.raw_path,
            &destination,
            &custom_context,
        )?;
    } else if selected.kind.as_deref() != Some("dir") {
        return fail("cloud_save_custom_path_not_directory");
    }
    custom_path_store::assert_no_overlap(
        ctx,
        &approval.game_id,
        &selected.path,
        &context,
        Some(&approval.raw_path),
        approval
            .files
            .iter()
            .map(|f| f.relative_path.clone())
            .collect(),
    )?;
    let mut map = pending().lock().unwrap_or_else(|e| e.into_inner());
    let p = map
        .get_mut(&scope)
        .ok_or("cloud_save_custom_path_approval_not_found")?;
    p.approval.selected_path = Some(selected.path);
    p.approved_selected_path = None;
    Ok(p.approval.clone())
}

fn bind(
    ctx: &Ctx,
    id: &str,
    purpose: &str,
    remove: bool,
    assert_can_bind: &dyn Fn() -> Result<()>,
) -> Result<CustomPathApproval> {
    let scope = find_scope(id)?;
    let (approval, context, approved) = {
        let map = pending().lock().unwrap_or_else(|e| e.into_inner());
        let p = map
            .get(&scope)
            .ok_or("cloud_save_custom_path_approval_not_found")?;
        (
            p.approval.clone(),
            p.context.clone(),
            p.approved_selected_path.clone(),
        )
    };
    let game = approval.game_id.clone();
    let assert_can_register = || -> Result<()> {
        if sync::is_deletion_active(&game) {
            return fail("cloud_save_delete_active");
        }
        assert_can_bind()
    };
    assert_can_register()?;
    if approval.purpose != purpose {
        return fail("cloud_save_custom_path_approval_purpose_mismatch");
    }
    let Some(mut selected) = approval.selected_path.clone() else {
        return fail("cloud_save_custom_path_approval_path_required");
    };
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    if approved.as_deref() == Some(selected.as_str()) {
        selected = custom_path::validate_bound_for_restore(
            &approval.raw_path,
            &selected,
            &custom_context,
        )?
        .path;
    } else if Some(&selected) == approval.suggested_path.as_ref() && approval.can_use_suggested_path
    {
        selected = custom_path::validate_for_restore(&approval.raw_path, &custom_context)?
            .ok_or("cloud_save_custom_path_approval_path_required")?
            .path;
    } else if approval.kind.as_deref() == Some("file") {
        selected = custom_path::validate_bound_for_restore(
            &approval.raw_path,
            &selected,
            &custom_context,
        )?
        .path;
    } else {
        selected = custom_path::canonicalize_selected(&selected, &custom_context, "dir")?.path;
    }
    let mut binding =
        custom_path::bind_to_local_path(&approval.raw_path, &selected, &custom_context)?;
    binding.kind = approval.kind.clone();
    assert_can_register()?;
    custom_path_store::register_without_overlap(
        ctx,
        &game,
        &binding,
        &context,
        Some(&approval.raw_path),
        approval
            .files
            .iter()
            .map(|f| f.relative_path.clone())
            .collect(),
        "confirmed",
    )?;
    if remove {
        pending()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&scope);
    }
    Ok(approval)
}

/// Confirms a pre-launch approval.
pub fn confirm_pre_launch(ctx: &Ctx, id: &str) -> Result<GameId> {
    Ok(bind(ctx, id, "pre-launch", true, &|| Ok(()))?.game_id)
}

/// Confirms a manual sync's approval.
pub fn confirm_manual(
    ctx: &Ctx,
    id: &str,
    game: &GameId,
    assert_can_bind: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let scope = find_scope(id)?;
    if scope != game.scope_key() {
        return fail("cloud_save_custom_path_approval_game_mismatch");
    }
    bind(ctx, id, "manual-sync", false, assert_can_bind).map(|_| ())
}

/// Confirms a rebind approval; returns the rebound raw path.
pub fn confirm_rebind(
    ctx: &Ctx,
    id: &str,
    game: &GameId,
    assert_can_bind: &dyn Fn() -> Result<()>,
) -> Result<String> {
    let scope = find_scope(id)?;
    if scope != game.scope_key() {
        return fail("cloud_save_custom_path_approval_game_mismatch");
    }
    Ok(bind(ctx, id, "custom-path-rebind", true, assert_can_bind)?.raw_path)
}

pub fn dismiss(id: &str) -> Result<()> {
    let scope = find_scope(id)?;
    pending()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&scope);
    Ok(())
}

pub fn dismiss_for_raw_path(game: &GameId, raw_path: &str) {
    let mut map = pending().lock().unwrap_or_else(|e| e.into_inner());
    if map
        .get(&game.scope_key())
        .is_some_and(|p| p.approval.raw_path == raw_path)
    {
        map.remove(&game.scope_key());
    }
}

pub enum ModalSyncResult {
    ApprovalRequired(CustomPathApproval),
    Completed(SyncResult),
}

/// A sync started from the cloud save modal.
pub fn sync_from_modal(
    ctx: &Ctx,
    game: &GameId,
    approval_id: Option<&str>,
    on_progress: Option<sync::SyncProgressFn>,
) -> Result<ModalSyncResult> {
    if ctx.game_running(game) {
        return fail("Cloud saves cannot be synchronized while game is running");
    }
    let assert_can_continue = || -> Result<()> {
        if ctx.game_running(game) {
            return fail("Cloud saves cannot be synchronized while game is running");
        }
        if sync::is_sync_active(game) {
            return fail("cloud_save_custom_path_sync_active");
        }
        Ok(())
    };
    if approval_id.is_some() {
        assert_can_continue()?;
    }
    ctx.assert_subscription()?;
    sync::assert_runtime_available(ctx, game)?;

    if let Some(id) = approval_id {
        confirm_manual(ctx, id, game, &assert_can_continue)?;
    }
    let mut context = context::game_context(ctx, game, None)?;
    if let Some(approval) = create_manual(ctx, game, &context, approval_id)? {
        return Ok(ModalSyncResult::ApprovalRequired(approval));
    }
    if let Some(id) = approval_id {
        let restored = sync::sync_game(
            ctx,
            game,
            SyncTrigger::CustomPathRebind,
            on_progress.clone(),
            Some(context.clone()),
            None,
        )?;
        if restored.final_state == crate::model::CloudSaveState::Conflict {
            let _ = dismiss(id);
            return Ok(ModalSyncResult::Completed(restored));
        }
        context = context::game_context(ctx, game, None)?;
        if let Some(approval) = create_manual(ctx, game, &context, Some(id))? {
            return Ok(ModalSyncResult::ApprovalRequired(approval));
        }
    }
    let result = sync::sync_game(
        ctx,
        game,
        SyncTrigger::Manual,
        on_progress,
        Some(context),
        None,
    )?;
    if let Some(id) = approval_id {
        let _ = dismiss(id);
    }
    Ok(ModalSyncResult::Completed(result))
}
