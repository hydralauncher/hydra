//! Prepares a snapshot on the API, uploads the blobs it asks for (8 at a
//! time), commits it, and records the anchor.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use base64::Engine as _;
use hydra_core::api::Options;
use serde_json::{json, Value};

use crate::anchors;
use crate::cloud_save::upload::upload_local_save_blob;
use crate::contract::{self, PrepareFile};
use crate::ctx::Ctx;
use crate::error::{fail, Error, Result};
use crate::model::{
    AnchorEntry, FileIdentity, GameId, RemoteGameSnapshot, SnapshotFile, SnapshotVariant,
};
use crate::recompilation;
use crate::snapshot::{aggregate_hash, LocalSnapshot};

pub const MAX_SNAPSHOT_FILE_COUNT: usize = 500;
pub const MAX_SNAPSHOT_SIZE_BYTES: u64 = 2_147_483_647;
const MAX_CONCURRENT_UPLOADS: usize = 8;

#[derive(Clone, Debug)]
pub struct UploadProgress {
    pub completed_files: u64,
    pub total_files: u64,
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub current_file: Option<String>,
}

pub type ProgressFn = Arc<dyn Fn(UploadProgress) + Send + Sync>;

#[derive(Clone, Default)]
pub struct CreateOptions {
    pub base_version: u64,
    pub expected_snapshot_id: Option<String>,
    pub variants: Option<Vec<SnapshotVariant>>,
    pub files: Option<Vec<SnapshotFile>>,
    pub custom_path_raw_paths: Option<Vec<String>>,
    pub aggregate_hash: Option<String>,
    pub unresolved_remote_entry_ids: Vec<String>,
    /// Don't record the anchor.
    pub skip_anchor: bool,
}

pub fn assert_within_limits(files: &[SnapshotFile]) -> Result<()> {
    if files.len() > MAX_SNAPSHOT_FILE_COUNT {
        return fail("cloud_save_too_many_files");
    }
    let mut total = 0u64;
    for file in files {
        total += file.size_bytes;
        if total > MAX_SNAPSHOT_SIZE_BYTES {
            return fail("cloud_save_snapshot_too_large");
        }
    }
    Ok(())
}

fn prepare_payload(
    game: &GameId,
    platform: &str,
    snapshot_hash: &str,
    base_version: u64,
    custom_path_raw_paths: &[String],
    variants: &[SnapshotVariant],
    files: &[SnapshotFile],
    retroarch_game: bool,
) -> Result<Value> {
    let variants_value = serde_json::to_value(variants).unwrap_or(Value::Null);
    let validated_variants = contract::validate_variants(&variants_value, Some(&game.shop))?;
    let files_value = serde_json::to_value(files).unwrap_or(Value::Null);
    contract::validate_files(&files_value, Some(&validated_variants))?;
    let raw_paths =
        contract::validate_custom_path_raw_paths(&Value::from(custom_path_raw_paths.to_vec()))?;
    let active: HashSet<&String> = raw_paths.iter().collect();
    if files
        .iter()
        .any(|f| f.raw_path.starts_with("<custom>") && !active.contains(&f.raw_path))
    {
        return fail("Cloud Save custom file references an inactive path");
    }
    let mut payload = recompilation::api_game(&game.shop, &game.object_id);
    let object = payload.as_object_mut().expect("api game object");
    object.insert("platform".into(), json!(platform));
    if let Some(hostname) = crate::util::hostname() {
        object.insert("hostname".into(), json!(hostname));
    }
    object.insert("snapshotHash".into(), json!(snapshot_hash));
    object.insert("baseVersion".into(), json!(base_version));
    if retroarch_game
        || files
            .iter()
            .any(|f| f.raw_path.starts_with("<emulator>/retroarch-v2/"))
    {
        object.insert("retroArchFormatVersion".into(), json!(2));
    }
    object.insert("customPathRawPaths".into(), json!(raw_paths));
    object.insert("variants".into(), variants_value);
    object.insert("files".into(), files_value);
    Ok(payload)
}

fn should_reprepare(error: &Error) -> bool {
    if error.contains("cloud_save_upload_url_expired") {
        return true;
    }
    let payload = error
        .body
        .as_ref()
        .map(|b| b.to_string())
        .unwrap_or_default();
    error.status.is_some()
        && (payload.contains("game/cloud-save-pending-snapshot-expired")
            || payload.contains("game/cloud-save-pending-snapshot-incomplete")
            || payload.contains("game/cloud-save-pending-snapshot-not-found"))
}

fn is_transport_failure(error: &Error) -> bool {
    if error.transport {
        return true;
    }
    if error.status.is_some() {
        return false;
    }
    let lower = error.message.to_lowercase();
    [
        "request failed with",
        "econn",
        "etimedout",
        "timeout",
        "socket hang up",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Returns the pending snapshot id.
fn upload_snapshot(
    ctx: &Ctx,
    game: &GameId,
    local: &LocalSnapshot,
    on_progress: Option<&ProgressFn>,
    base_version: u64,
    variants: &[SnapshotVariant],
    files: &[SnapshotFile],
    custom_path_raw_paths: &[String],
    snapshot_hash: &str,
) -> Result<String> {
    assert_within_limits(files)?;
    let payload = prepare_payload(
        game,
        &local.path_context.platform,
        snapshot_hash,
        base_version,
        custom_path_raw_paths,
        variants,
        files,
        crate::emulator::provider_kind(ctx.game(game).as_ref()) == Some("retroarch"),
    )?;
    let response = ctx.api.post(
        "/profile/cloud-saves/prepare-snapshot",
        &payload,
        Options::default(),
    )?;
    let response = contract::validate_prepare_response(&response)?;
    if response.snapshot_hash != snapshot_hash {
        return fail("Prepare snapshot hash does not match the proposal");
    }

    let source_by_identity: HashMap<String, &crate::snapshot::SourceFile> = local
        .source_files
        .iter()
        .map(|f| (f.file_key(), f))
        .collect();
    let blob_key =
        |hash: &str, size: u64| serde_json::to_string(&json!([hash, size])).unwrap_or_default();
    let source_by_blob: HashMap<String, &crate::snapshot::SourceFile> = local
        .source_files
        .iter()
        .map(|f| (blob_key(&f.hash, f.size_bytes), f))
        .collect();
    let proposal_by_identity: HashMap<String, &SnapshotFile> =
        files.iter().map(|f| (f.file_key(), f)).collect();
    if proposal_by_identity.len() != files.len()
        || response.files.len() != proposal_by_identity.len()
    {
        return fail("Prepare snapshot response does not cover proposal files");
    }

    struct Job {
        path: String,
        relative_path: String,
        url: String,
        length: String,
        checksum: String,
        count: u64,
        bytes: u64,
    }
    let mut total_bytes = 0u64;
    let mut skipped_files = 0u64;
    let mut skipped_bytes = 0u64;
    // One upload per distinct (hash, size).
    let mut jobs: Vec<Job> = Vec::new();
    let mut job_by_content: HashMap<String, usize> = HashMap::new();
    for item in &response.files {
        let key = match item {
            PrepareFile::Skip { key } | PrepareFile::Upload { key, .. } => key,
        };
        let proposal = proposal_by_identity
            .get(key)
            .ok_or_else(|| Error::new(format!("Unknown prepare response file {key}")))?;
        total_bytes += proposal.size_bytes;
        match item {
            PrepareFile::Skip { .. } => {
                skipped_files += 1;
                skipped_bytes += proposal.size_bytes;
            }
            PrepareFile::Upload {
                upload_url,
                content_length,
                checksum,
                ..
            } => {
                let expected_checksum = hex_to_base64(&proposal.hash)?;
                if *content_length != proposal.size_bytes.to_string()
                    || *checksum != expected_checksum
                {
                    return fail("Prepare upload headers do not match the proposal");
                }
                let source = source_by_identity
                    .get(key)
                    .or_else(|| source_by_blob.get(&blob_key(&proposal.hash, proposal.size_bytes)))
                    .filter(|s| s.hash == proposal.hash && s.size_bytes == proposal.size_bytes)
                    .ok_or_else(|| Error::new(format!("Missing local upload source for {key}")))?;
                let content = blob_key(&source.hash, source.size_bytes);
                match job_by_content.get(&content) {
                    Some(index) => {
                        jobs[*index].count += 1;
                        jobs[*index].bytes += source.size_bytes;
                    }
                    None => {
                        job_by_content.insert(content, jobs.len());
                        jobs.push(Job {
                            path: source.absolute_path.clone(),
                            relative_path: source.relative_path.clone(),
                            url: upload_url.clone(),
                            length: content_length.clone(),
                            checksum: checksum.clone(),
                            count: 1,
                            bytes: source.size_bytes,
                        });
                    }
                }
            }
        }
    }

    let total_files = response.files.len() as u64;
    let completed_files = Arc::new(AtomicU64::new(skipped_files));
    let completed_bytes = Arc::new(AtomicU64::new(skipped_bytes));
    let emit = |current: Option<String>| {
        if let Some(progress) = on_progress {
            progress(UploadProgress {
                completed_files: completed_files.load(Ordering::SeqCst),
                total_files,
                completed_bytes: completed_bytes.load(Ordering::SeqCst),
                total_bytes,
                current_file: current,
            });
        }
    };
    emit(None);

    let failed = Arc::new(AtomicBool::new(false));
    let result: Result<()> = crate::block_on(async {
        let semaphore = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_UPLOADS));
        let mut set = tokio::task::JoinSet::new();
        for job in jobs {
            let semaphore = semaphore.clone();
            let failed = failed.clone();
            set.spawn(async move {
                let _permit = semaphore
                    .acquire_owned()
                    .await
                    .map_err(|e| Error::new(e.to_string()))?;
                if failed.load(Ordering::SeqCst) {
                    return Ok(None);
                }
                match upload_local_save_blob(job.path, job.url, job.length, job.checksum).await {
                    Ok(()) => Ok(Some((job.count, job.bytes, job.relative_path))),
                    Err(error) => {
                        failed.store(true, Ordering::SeqCst);
                        Err(Error::from(error))
                    }
                }
            });
        }
        let mut first_error = None;
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok(Some((count, bytes, relative)))) => {
                    completed_files.fetch_add(count, Ordering::SeqCst);
                    completed_bytes.fetch_add(bytes, Ordering::SeqCst);
                    emit(Some(relative));
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    first_error.get_or_insert(error);
                }
                Err(error) => {
                    first_error.get_or_insert(Error::new(error.to_string()));
                }
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    });
    result?;
    Ok(response.pending_snapshot_id)
}

fn hex_to_base64(hex: &str) -> Result<String> {
    let bytes: Option<Vec<u8>> = (0..hex.len())
        .step_by(2)
        .map(|i| {
            hex.get(i..i + 2)
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        })
        .collect();
    let bytes = bytes.ok_or_else(|| Error::new("Invalid Cloud Save hash"))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn commit(ctx: &Ctx, pending_snapshot_id: &str) -> Result<contract::CommitResponse> {
    let body = json!({ "pendingSnapshotId": pending_snapshot_id });
    let mut last_error = None;
    for attempt in 0..2 {
        match ctx.api.post(
            "/profile/cloud-saves/commit-snapshot",
            &body,
            Options::default(),
        ) {
            Ok(response) => return Ok(contract::validate_commit_response(&response)?),
            Err(error) => {
                let error = Error::from(error);
                if attempt == 0 && is_transport_failure(&error) {
                    last_error = Some(error);
                    continue;
                }
                return Err(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| Error::new("Cloud Save commit did not complete")))
}

/// `assert_environment` runs before each network step.
pub fn create_remote_snapshot(
    ctx: &Ctx,
    game: &GameId,
    local: &LocalSnapshot,
    on_progress: Option<&ProgressFn>,
    options: &CreateOptions,
    assert_environment: Option<&dyn Fn() -> Result<()>>,
) -> Result<RemoteGameSnapshot> {
    if hydra_core::dry_run::skip_cloud_save(&format!(
        "snapshot upload of {}:{}",
        game.shop, game.object_id
    )) {
        return Err(Error::new(hydra_core::dry_run::CLOUD_SAVE_DRY_RUN_ERROR));
    }
    ctx.assert_subscription()?;
    let variants = options
        .variants
        .clone()
        .unwrap_or_else(|| local.variants.clone());
    let files = options.files.clone().unwrap_or_else(|| local.files.clone());
    // A disc-based emulator: only the catalogue's titles go up.
    if let Some(identity) =
        crate::emulator_disc_identity::assert_disc_identity(ctx.game(game).as_ref())?
    {
        let custom_context = crate::custom_path::context_from_path_context(&local.path_context);
        let bindings = crate::custom_path_store::bindings(ctx, game, &custom_context)?;
        identity.assert_snapshot_files(&files, &bindings.ready)?;
    }
    let custom = options
        .custom_path_raw_paths
        .clone()
        .unwrap_or_else(|| local.custom_path_raw_paths.clone());
    let expected_hash = match &options.aggregate_hash {
        Some(hash) => hash.clone(),
        None => aggregate_hash(&variants, &files)?,
    };
    let check_environment = || assert_environment.map_or(Ok(()), |f| f());

    let mut committed = None;
    for attempt in 0..2 {
        let result = (|| -> Result<contract::CommitResponse> {
            check_environment()?;
            let pending = upload_snapshot(
                ctx,
                game,
                local,
                on_progress,
                options.base_version,
                &variants,
                &files,
                &custom,
                &expected_hash,
            )?;
            check_environment()?;
            commit(ctx, &pending)
        })();
        match result {
            Ok(response) => {
                committed = Some(response);
                break;
            }
            Err(error) if attempt == 0 && should_reprepare(&error) => continue,
            Err(error) => return Err(error),
        }
    }
    let committed = committed.ok_or_else(|| Error::new("Cloud Save commit did not complete"))?;
    let total: u64 = files.iter().map(|f| f.size_bytes).sum();
    if committed.version != options.base_version + 1
        || options
            .expected_snapshot_id
            .as_ref()
            .is_some_and(|id| &committed.snapshot_id != id)
        || committed.file_count != files.len() as u64
        || committed.total_size_bytes != total
        || committed.aggregate_hash != expected_hash
    {
        return fail("Committed Cloud Save snapshot is inconsistent");
    }

    if !options.skip_anchor {
        check_environment()?;
        let keys: HashSet<String> = files.iter().map(|f| f.file_key()).collect();
        anchors::save(
            ctx,
            game,
            &local.environment_id,
            anchors::new_anchor(
                &local.environment_id,
                &committed.snapshot_id,
                committed.version,
                &committed.aggregate_hash,
                files.iter().map(AnchorEntry::from).collect(),
                options
                    .unresolved_remote_entry_ids
                    .iter()
                    .filter(|id| keys.contains(*id))
                    .cloned()
                    .collect(),
            ),
        )?;
    }
    Ok(RemoteGameSnapshot {
        id: committed.snapshot_id,
        version: committed.version,
        file_count: committed.file_count,
        total_size_bytes: committed.total_size_bytes,
        aggregate_hash: committed.aggregate_hash,
    })
}
