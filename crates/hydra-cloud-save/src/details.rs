//! What the game page shows: the cloud save overview and the file browser's
//! details.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::analyze::{self, Analysis, AnalyzeOptions};
use crate::automatic;
use crate::ctx::Ctx;
use crate::custom_path;
use crate::error::{fail, Result};
use crate::merge::Direction;
use crate::model::{
    CloudSaveState, ComparisonStatus, FileDetails, FileIdentity, GameId, LocalSnapshotSummary,
    Overview, SnapshotFile, SnapshotVariant, UnresolvedCustomPath, V2Comparison, V2File,
    V2LocalSource, V2SnapshotSource, V2Variant,
};
use crate::sync;

/// Remote custom locations with no local binding, sorted by raw path.
pub fn unconfigured_custom_path_candidates<'a>(
    files: &'a [SnapshotFile],
    bound: &HashSet<String>,
) -> Vec<(String, Vec<&'a SnapshotFile>)> {
    let mut by_raw: BTreeMap<String, Vec<&SnapshotFile>> = BTreeMap::new();
    for file in files {
        if !file.raw_path.starts_with(custom_path::PREFIX) || bound.contains(&file.raw_path) {
            continue;
        }
        by_raw.entry(file.raw_path.clone()).or_default().push(file);
    }
    by_raw.into_iter().collect()
}

fn analysis_state(analysis: &Analysis) -> CloudSaveState {
    if analysis.state == CloudSaveState::Untracked {
        analyze::first_sync_state(analysis)
    } else {
        analysis.state
    }
}

pub fn overview(ctx: &Ctx, game: &GameId) -> Result<Overview> {
    ctx.assert_subscription()?;
    let analysis = analyze::analyze(
        ctx,
        game,
        None,
        Direction::Bidirectional,
        AnalyzeOptions::default(),
    )?;
    let automatic = automatic::is_enabled(ctx, game);
    let state = analysis_state(&analysis);
    let unresolved: HashSet<&String> = analysis
        .anchor
        .iter()
        .flat_map(|a| a.unresolved_remote_entry_ids.iter())
        .chain(analysis.merge.unresolved_remote_entry_ids.iter())
        .collect();
    let bound: HashSet<String> = analysis
        .custom_path_bindings
        .ready
        .iter()
        .map(|b| b.raw_path.clone())
        .chain(
            analysis
                .custom_path_bindings
                .unresolved
                .iter()
                .map(|u| u.raw_path.clone()),
        )
        .collect();
    let remote_files = analysis
        .remote_manifest
        .as_ref()
        .map(|m| m.files.as_slice())
        .unwrap_or(&[]);
    let unconfigured = unconfigured_custom_path_candidates(remote_files, &bound).len() as u64;
    automatic::record_latest_observation(game, &automatic::observation_key(&analysis));
    let mut updated_at: Option<(i64, String)> = None;
    for file in &analysis.local.files {
        let ms = crate::contract::parse_date_ms(&file.last_modified_at).unwrap_or(i64::MIN);
        if updated_at.as_ref().is_none_or(|(at, _)| ms > *at) {
            updated_at = Some((ms, file.last_modified_at.clone()));
        }
    }
    let unresolved_variants: HashSet<&String> = remote_files
        .iter()
        .filter(|f| unresolved.contains(&f.file_key()))
        .map(|f| &f.variant_id)
        .collect();
    Ok(Overview {
        state,
        has_changed: state != CloudSaveState::Synced,
        active_remote_snapshot: analysis.active_remote_snapshot.clone(),
        local_snapshot_summary: LocalSnapshotSummary {
            updated_at: updated_at.map(|(_, v)| v),
            total_size_bytes: analysis.local.total_size_bytes(),
        },
        is_automatic_sync_enabled: automatic,
        suggested_action: sync::suggested_action(
            state,
            analysis.merge.restore_entry_ids.len() + analysis.merge.delete_local_entry_ids.len(),
        ),
        discovered_variant_count: analysis.local.variants.len() as u64,
        unresolved_remote_variant_count: unresolved_variants.len() as u64,
        unconfigured_custom_path_count: unconfigured,
        custom_path_count: bound.len() as u64,
        warnings: analysis
            .local
            .coverage
            .iter()
            .filter(|c| !c.warning_codes.is_empty())
            .cloned()
            .collect(),
    })
}

fn user_label(variant: &SnapshotVariant) -> String {
    if variant.kind == "default" {
        return "Default".into();
    }
    let display = if variant.kind == "steam-account" {
        variant.steam_id64.clone().unwrap_or_default()
    } else {
        variant.concrete_folder_id.clone().unwrap_or_default()
    };
    let chars: Vec<char> = display.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
    format!(
        "{} ••••{tail}",
        if variant.kind == "steam-account" {
            "Steam"
        } else {
            "Profile"
        }
    )
}

fn describe_unregistered(
    raw_path: &str,
    context: &custom_path::CustomPathContext,
) -> UnresolvedCustomPath {
    let unresolved = |hint: Option<String>, state: &str, reason: &str| UnresolvedCustomPath {
        raw_path: raw_path.to_string(),
        path_hint: hint,
        kind: None,
        state: state.into(),
        reason: reason.into(),
        registered: false,
    };
    if let Some(hint) = custom_path::legacy_path_hint(raw_path) {
        return unresolved(Some(hint), "needs-confirmation", "legacy");
    }
    match custom_path::decode(raw_path, context) {
        Ok(decoded) => unresolved(Some(decoded.path), "needs-confirmation", "unregistered"),
        Err(error) => {
            let foreign = matches!(
                error.message.as_str(),
                "cloud_save_custom_path_foreign_platform" | "cloud_save_custom_path_non_portable"
            );
            let recoverable = matches!(
                error.message.as_str(),
                "cloud_save_custom_path_wine_prefix_unavailable"
                    | "cloud_save_custom_path_wine_profile_unavailable"
                    | "cloud_save_custom_path_token_unavailable"
                    | "cloud_save_custom_path_store_user_unavailable"
                    | "cloud_save_custom_path_store_user_ambiguous"
                    | "cloud_save_custom_path_legacy"
            );
            if !foreign && !recoverable {
                unresolved(None, "invalid", "invalid")
            } else {
                unresolved(
                    None,
                    "needs-confirmation",
                    if foreign {
                        "foreign-platform"
                    } else {
                        "unregistered"
                    },
                )
            }
        }
    }
}

pub fn file_details(ctx: &Ctx, game: &GameId) -> Result<FileDetails> {
    ctx.assert_subscription()?;
    let analysis = analyze::analyze(
        ctx,
        game,
        None,
        Direction::Bidirectional,
        AnalyzeOptions::default(),
    )?;
    let state = analysis_state(&analysis);
    let custom_context = custom_path::context_from_path_context(&analysis.local.path_context);
    let (remote_variants, remote_files) =
        match (&analysis.active_remote_snapshot, &analysis.remote_manifest) {
            (Some(active), Some(manifest)) => {
                if manifest.snapshot.id != active.id
                    || manifest.snapshot.version != active.version
                    || manifest.snapshot.object_id != game.object_id
                    || manifest.snapshot.shop != game.shop
                {
                    return fail("Active snapshot manifest does not belong to the game");
                }
                (manifest.variants.clone(), manifest.files.clone())
            }
            _ => (Vec::new(), Vec::new()),
        };

    let mut variant_by_id: HashMap<String, SnapshotVariant> = HashMap::new();
    for variant in analysis.local.variants.iter().chain(remote_variants.iter()) {
        if let Some(current) = variant_by_id.get(&variant.variant_id) {
            if !current.same_as(variant) {
                return fail("Divergent Cloud Save variant metadata");
            }
        }
        variant_by_id.insert(variant.variant_id.clone(), variant.clone());
    }
    let source_by_key: HashMap<String, &crate::snapshot::SourceFile> = analysis
        .local
        .source_files
        .iter()
        .map(|f| (f.file_key(), f))
        .collect();
    if analysis.local.source_files.len() != analysis.local.files.len() {
        return fail("Local cloud save file sources do not match the snapshot");
    }
    let mut local_files: Vec<V2File> = analysis
        .local
        .files
        .iter()
        .map(|file| {
            let source = source_by_key.get(&file.file_key());
            let variant = variant_by_id.get(&file.variant_id);
            match (source, variant) {
                (Some(source), Some(variant))
                    if source.hash == file.hash && source.size_bytes == file.size_bytes =>
                {
                    Ok(V2File {
                        variant_id: file.variant_id.clone(),
                        raw_path: file.raw_path.clone(),
                        relative_path: file.relative_path.clone(),
                        size_bytes: file.size_bytes,
                        last_modified_at: Some(source.last_modified_at.clone()),
                        user_label: user_label(variant),
                        display_name: None,
                        source: "local".into(),
                        absolute_path: Some(source.absolute_path.clone()),
                    })
                }
                _ => fail("Local cloud save source does not match its snapshot"),
            }
        })
        .collect::<Result<_>>()?;
    let mut remote_details: Vec<V2File> = remote_files
        .iter()
        .map(|file| {
            let variant = variant_by_id
                .get(&file.variant_id)
                .ok_or_else(|| crate::Error::new("Remote Cloud Save variant is missing"))?;
            Ok(V2File {
                variant_id: file.variant_id.clone(),
                raw_path: file.raw_path.clone(),
                relative_path: file.relative_path.clone(),
                size_bytes: file.size_bytes,
                last_modified_at: Some(file.last_modified_at.clone()),
                user_label: user_label(variant),
                display_name: None,
                source: "remote".into(),
                absolute_path: None,
            })
        })
        .collect::<Result<_>>()?;
    // the emulator's own file names (RetroArch)
    let provider = crate::emulator::provider_for(analysis.context.game.as_ref());
    if let (Some(provider), Some(record)) = (&provider, analysis.context.game.as_ref()) {
        provider.set_display_names(record, &mut local_files, &mut remote_details);
    }

    let conflict_ids: HashSet<&String> = analysis
        .merge
        .conflicts
        .iter()
        .map(|c| &c.entry_id)
        .collect();
    let mut ids_by_variant: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in local_files.iter().chain(remote_details.iter()) {
        ids_by_variant
            .entry(file.variant_id.clone())
            .or_default()
            .insert(file.file_key());
    }
    let variants: Vec<V2Variant> = ids_by_variant
        .iter()
        .map(|(variant_id, ids)| {
            let coverage: Vec<_> = analysis
                .local
                .coverage
                .iter()
                .filter(|c| c.variant_id.as_deref() == Some(variant_id.as_str()))
                .collect();
            let warnings: BTreeSet<String> = coverage
                .iter()
                .flat_map(|c| c.warning_codes.iter().cloned())
                .collect();
            V2Variant {
                variant_id: variant_id.clone(),
                user_label: variant_by_id
                    .get(variant_id)
                    .map(user_label)
                    .unwrap_or_default(),
                file_count: ids.len() as u64,
                conflict_count: ids.iter().filter(|id| conflict_ids.contains(id)).count() as u64,
                active: coverage.iter().any(|c| c.authority == "authoritative"),
                warning_codes: warnings.into_iter().collect(),
            }
        })
        .collect();

    let unresolved_ids: HashSet<String> = analysis
        .anchor
        .as_ref()
        .map(|a| a.unresolved_remote_entry_ids.clone())
        .unwrap_or_else(|| analysis.merge.unresolved_remote_entry_ids.clone())
        .into_iter()
        .collect();
    let unresolved_variant_count = remote_files
        .iter()
        .filter(|f| unresolved_ids.contains(&f.file_key()))
        .map(|f| &f.variant_id)
        .collect::<HashSet<_>>()
        .len() as u64;

    let active_snapshot = match &analysis.active_remote_snapshot {
        Some(active) => {
            let total: u64 = remote_files.iter().map(|f| f.size_bytes).sum();
            if remote_files.len() as u64 != active.file_count || total != active.total_size_bytes {
                return fail("Active snapshot manifest does not match its summary");
            }
            Some(V2SnapshotSource {
                snapshot_id: active.id.clone(),
                version: active.version,
                updated_at: active.updated_at.clone(),
                file_count: remote_details.len() as u64,
                total_size_bytes: total,
                files: remote_details.clone(),
            })
        }
        None => None,
    };

    let ready: HashSet<&String> = analysis
        .custom_path_bindings
        .ready
        .iter()
        .map(|b| &b.raw_path)
        .collect();
    let mut unresolved_by_raw: BTreeMap<String, UnresolvedCustomPath> = analysis
        .custom_path_bindings
        .unresolved
        .iter()
        .map(|u| (u.raw_path.clone(), u.clone()))
        .collect();
    for file in &remote_files {
        if file.raw_path.starts_with(custom_path::PREFIX)
            && !ready.contains(&file.raw_path)
            && !unresolved_by_raw.contains_key(&file.raw_path)
        {
            unresolved_by_raw.insert(
                file.raw_path.clone(),
                describe_unregistered(&file.raw_path, &custom_context),
            );
        }
    }

    let comparisons = if state == CloudSaveState::Conflict {
        let local_by: HashMap<String, &V2File> =
            local_files.iter().map(|f| (f.file_key(), f)).collect();
        let local_hash: HashMap<String, &String> = analysis
            .local
            .files
            .iter()
            .map(|f| (f.file_key(), &f.hash))
            .collect();
        let remote_by: HashMap<String, &V2File> =
            remote_details.iter().map(|f| (f.file_key(), f)).collect();
        let remote_hash: HashMap<String, &String> = remote_files
            .iter()
            .map(|f| (f.file_key(), &f.hash))
            .collect();
        let ids: BTreeSet<&String> = local_by.keys().chain(remote_by.keys()).collect();
        ids.into_iter()
            .map(|id| {
                let local = local_by.get(id).map(|f| (*f).clone());
                let remote = remote_by.get(id).map(|f| (*f).clone());
                let identity = local
                    .as_ref()
                    .or(remote.as_ref())
                    .cloned()
                    .unwrap_or_else(|| unreachable!());
                let status = match (&local, &remote) {
                    (_, None) => ComparisonStatus::LocalOnly,
                    (None, _) => ComparisonStatus::RemoteOnly,
                    _ if local_hash.get(id) == remote_hash.get(id) => ComparisonStatus::Unchanged,
                    _ => ComparisonStatus::Modified,
                };
                V2Comparison {
                    variant_id: identity.variant_id,
                    raw_path: identity.raw_path,
                    relative_path: identity.relative_path,
                    status,
                    local,
                    remote,
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    let emulator_destinations = match (&provider, analysis.context.game.as_ref()) {
        (Some(_), Some(record)) => {
            let pending: HashSet<String> = analysis
                .merge
                .unresolved_remote_entry_ids
                .iter()
                .cloned()
                .collect();
            let automatic: HashSet<String> = analysis
                .restorable_emulator_entry_ids
                .iter()
                .cloned()
                .collect();
            Some(crate::emulator_destination::for_details(
                ctx,
                record,
                &remote_files,
                &pending,
                &automatic,
            ))
        }
        _ => None,
    };
    let total = analysis.local.total_size_bytes();
    Ok(FileDetails {
        state,
        local: V2LocalSource {
            file_count: local_files.len() as u64,
            total_size_bytes: total,
            files: local_files,
        },
        active_snapshot,
        custom_paths: analysis.custom_path_bindings.ready.clone(),
        unresolved_custom_paths: unresolved_by_raw.into_values().collect(),
        comparisons,
        variants,
        unresolved_remote_variant_count: unresolved_variant_count,
        emulator_destinations,
    })
}
