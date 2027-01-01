//! The three-way merge of local files, the active remote snapshot and the
//! anchor (the last agreed snapshot), file by file. Anything changed on both
//! sides becomes a conflict for the user; a deletion only counts when the
//! scan of its folder was complete.
//!
//! Emulator atomic groups (an RPCS3 slot, a RetroArch state with its
//! picture, RetroArch's battery files) change together: when both sides
//! changed a group, every file of it is a conflict.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::error::{fail, Result};
use crate::model::{
    AnchorEntry, ConflictResolution, Coverage, FileIdentity, SnapshotFile, SnapshotVariant,
    SyncAnchor,
};
use crate::snapshot::LocalSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Bidirectional,
    RestoreOnly,
    UploadOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub entry_id: String,
    pub local: Option<SnapshotFile>,
    pub remote: Option<SnapshotFile>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeResult {
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<SnapshotFile>,
    pub conflicts: Vec<Conflict>,
    pub restore_entry_ids: Vec<String>,
    pub delete_remote_entry_ids: Vec<String>,
    pub delete_local_entry_ids: Vec<String>,
    pub unresolved_remote_entry_ids: Vec<String>,
    pub partial: bool,
}

pub struct MergeInput<'a> {
    pub local_files: &'a [SnapshotFile],
    pub local_variants: &'a [SnapshotVariant],
    pub coverage: &'a [Coverage],
    pub remote_variants: &'a [SnapshotVariant],
    pub remote_files: &'a [SnapshotFile],
    pub base: Option<&'a SyncAnchor>,
    pub direction: Direction,
    pub resolutions: Option<&'a HashMap<String, ConflictResolution>>,
    pub preserve_local_missing_raw_paths: &'a HashSet<String>,
    pub preserve_local_missing_entry_ids: &'a HashSet<String>,
    pub preserve_cloud_only_entry_ids: &'a HashSet<String>,
    pub restorable_emulator_entry_ids: &'a HashSet<String>,
    pub restore_missing_entry_ids: &'a HashSet<String>,
    pub treat_local_as_new_raw_paths: &'a HashSet<String>,
}

impl<'a> MergeInput<'a> {
    pub fn from_local(local: &'a LocalSnapshot, empty: &'a HashSet<String>) -> Self {
        MergeInput {
            local_files: &local.files,
            local_variants: &local.variants,
            coverage: &local.coverage,
            remote_variants: &[],
            remote_files: &[],
            base: None,
            direction: Direction::Bidirectional,
            resolutions: None,
            preserve_local_missing_raw_paths: empty,
            preserve_local_missing_entry_ids: empty,
            preserve_cloud_only_entry_ids: empty,
            restorable_emulator_entry_ids: empty,
            restore_missing_entry_ids: empty,
            treat_local_as_new_raw_paths: empty,
        }
    }
}

#[derive(Clone, Copy)]
struct Bytes<'a> {
    hash: &'a str,
    size: u64,
}

fn same_bytes(left: Option<Bytes>, right: Option<Bytes>) -> bool {
    matches!((left, right), (Some(l), Some(r)) if l.hash == r.hash && l.size == r.size)
}

fn bytes(file: &SnapshotFile) -> Bytes<'_> {
    Bytes {
        hash: &file.hash,
        size: file.size_bytes,
    }
}

fn index_unique(files: &[SnapshotFile]) -> Result<HashMap<String, &SnapshotFile>> {
    let mut out = HashMap::new();
    for file in files {
        if out.insert(file.file_key(), file).is_some() {
            return fail("Duplicate composite Cloud Save file identity");
        }
    }
    Ok(out)
}

fn is_emulator_raw_path(raw_path: &str) -> bool {
    raw_path.starts_with("<emulator>/")
}

struct CoverageState {
    has_coverage: bool,
    foreign_environment: bool,
    incomplete: bool,
    proves_deletion: bool,
}

fn is_incomplete(item: &Coverage) -> bool {
    item.outcome != "foreign-environment"
        && (!item.enumerated_completely
            || item.outcome == "failed"
            || item.outcome == "partial"
            || item.outcome == "unresolved")
}

fn coverage_state(coverage: &[Coverage], file: &SnapshotFile) -> CoverageState {
    let items: Vec<&Coverage> = coverage
        .iter()
        .filter(|item| {
            item.variant_id
                .as_deref()
                .is_none_or(|v| v.is_empty() || v == file.variant_id)
                && item
                    .raw_path
                    .as_deref()
                    .is_none_or(|v| v.is_empty() || v == file.raw_path)
                && item
                    .relative_path
                    .as_deref()
                    .is_none_or(|v| v.is_empty() || v == file.relative_path)
        })
        .collect();
    let foreign = !items.is_empty() && items.iter().all(|i| i.outcome == "foreign-environment");
    let incomplete = items.iter().any(|i| is_incomplete(i));
    let selected_complete = items
        .iter()
        .any(|i| i.selected_root && i.outcome == "scanned" && i.enumerated_completely);
    CoverageState {
        has_coverage: !items.is_empty(),
        foreign_environment: foreign,
        incomplete,
        proves_deletion: selected_complete && !incomplete,
    }
}

fn merge_variant_metadata(
    local: &[SnapshotVariant],
    remote: &[SnapshotVariant],
    used: &BTreeSet<String>,
) -> Result<Vec<SnapshotVariant>> {
    let mut variants: HashMap<&str, &SnapshotVariant> = HashMap::new();
    for variant in local.iter().chain(remote.iter()) {
        if let Some(current) = variants.get(variant.variant_id.as_str()) {
            if !current.same_as(variant) {
                return fail("Divergent Cloud Save metadata for the same variant");
            }
        }
        variants.insert(&variant.variant_id, variant);
    }
    used.iter()
        .map(|id| {
            variants
                .get(id.as_str())
                .map(|v| (*v).clone())
                .ok_or_else(|| "Cloud Save file has no variant metadata".into())
        })
        .collect()
}

pub fn merge(input: &MergeInput) -> Result<MergeResult> {
    let local_by_id = index_unique(input.local_files)?;
    let remote_by_id = index_unique(input.remote_files)?;
    let unresolved_base: HashSet<&String> = input
        .base
        .map(|b| b.unresolved_remote_entry_ids.iter().collect())
        .unwrap_or_default();
    let base_by_id: HashMap<String, Bytes> = input
        .base
        .map(|b| {
            b.entries
                .iter()
                .map(|e| (e.file_key(), e))
                .filter(|(id, e)| {
                    !unresolved_base.contains(id)
                        && !input.treat_local_as_new_raw_paths.contains(&e.raw_path)
                })
                .map(|(id, e)| {
                    (
                        id,
                        Bytes {
                            hash: &e.hash,
                            size: e.size_bytes,
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    let ids: BTreeSet<&String> = local_by_id.keys().chain(remote_by_id.keys()).collect();
    let mut files: Vec<SnapshotFile> = Vec::new();
    let mut conflicts = Vec::new();
    let mut restore = BTreeSet::new();
    let mut delete_remote = BTreeSet::new();
    let mut delete_local = BTreeSet::new();
    let mut unresolved = BTreeSet::new();
    let restore_empty_local = input.local_files.is_empty() && !input.remote_files.is_empty();

    // The atomic group key (and whether it is a RetroArch group), from the id.
    let group_of = |id: &str| -> Option<(String, bool)> {
        let (variant, raw, relative) = serde_json::from_str::<(String, String, String)>(id).ok()?;
        let key = crate::emulator::atomic_group_key(&variant, &raw, &relative)?;
        let retroarch = crate::emulator::retroarch_group_key(&variant, &raw, &relative).is_some();
        Some((key, retroarch))
    };
    let mut slot_changes: HashMap<String, (bool, bool)> = HashMap::new();
    for id in &ids {
        let Some((key, _)) = group_of(id) else {
            continue;
        };
        let local = local_by_id.get(*id).copied();
        let remote = remote_by_id.get(*id).copied();
        let base = base_by_id.get(*id).copied();
        if same_bytes(local.map(bytes), remote.map(bytes)) {
            continue;
        }
        let changes = slot_changes.entry(key).or_default();
        changes.0 |= match local {
            Some(local) => !same_bytes(Some(bytes(local)), base),
            None => {
                base.is_some()
                    && remote.is_some_and(|r| coverage_state(input.coverage, r).proves_deletion)
            }
        };
        changes.1 |= match remote {
            Some(remote) => !same_bytes(Some(bytes(remote)), base),
            None => base.is_some(),
        };
    }
    let divergent: HashSet<String> = slot_changes
        .into_iter()
        .filter(|(_, (local, remote))| *local && *remote)
        .map(|(key, _)| key)
        .collect();

    for id in ids {
        let local = local_by_id.get(id).copied();
        let remote = remote_by_id.get(id).copied();
        let base = base_by_id.get(id).copied();
        let resolution = input.resolutions.and_then(|r| r.get(id)).copied();

        if let Some((key, retroarch)) = group_of(id) {
            if divergent.contains(&key)
                && (retroarch
                    || local.is_some()
                    || remote.is_none_or(|r| coverage_state(input.coverage, r).proves_deletion))
            {
                if same_bytes(local.map(bytes), remote.map(bytes)) {
                    if let Some(remote) = remote {
                        files.push(remote.clone());
                    }
                    continue;
                }
                match resolution {
                    Some(ConflictResolution::KeepLocal) => match local {
                        Some(local) => files.push(local.clone()),
                        None => {
                            delete_remote.insert(id.clone());
                        }
                    },
                    Some(ConflictResolution::KeepRemote) => match remote {
                        Some(remote) => {
                            files.push(remote.clone());
                            restore.insert(id.clone());
                        }
                        None => {
                            delete_local.insert(id.clone());
                        }
                    },
                    None => {
                        if let Some(remote) = remote {
                            files.push(remote.clone());
                        }
                        conflicts.push(Conflict {
                            entry_id: id.clone(),
                            local: local.cloned(),
                            remote: remote.cloned(),
                        });
                    }
                }
                continue;
            }
        }

        match (local, remote) {
            (Some(local), None) => {
                let Some(base) = base else {
                    files.push(local.clone());
                    continue;
                };
                if same_bytes(Some(bytes(local)), Some(base)) {
                    delete_local.insert(id.clone());
                    continue;
                }
                if resolution == Some(ConflictResolution::KeepRemote) {
                    delete_local.insert(id.clone());
                } else {
                    files.push(local.clone());
                    if resolution.is_none() {
                        conflicts.push(Conflict {
                            entry_id: id.clone(),
                            local: Some(local.clone()),
                            remote: None,
                        });
                    }
                }
            }
            (None, Some(remote)) => {
                if input.preserve_cloud_only_entry_ids.contains(id) {
                    files.push(remote.clone());
                    continue;
                }
                if input.preserve_local_missing_entry_ids.contains(id) {
                    files.push(remote.clone());
                    unresolved.insert(id.clone());
                    continue;
                }
                if input.restore_missing_entry_ids.contains(id)
                    || input
                        .preserve_local_missing_raw_paths
                        .contains(&remote.raw_path)
                {
                    files.push(remote.clone());
                    restore.insert(id.clone());
                    continue;
                }
                let coverage = coverage_state(input.coverage, remote);
                if coverage.foreign_environment {
                    files.push(remote.clone());
                    continue;
                }
                if coverage.incomplete && input.restorable_emulator_entry_ids.contains(id) {
                    files.push(remote.clone());
                    restore.insert(id.clone());
                    unresolved.insert(id.clone());
                    continue;
                }
                if restore_empty_local {
                    files.push(remote.clone());
                    if !coverage.incomplete || !is_emulator_raw_path(&remote.raw_path) {
                        restore.insert(id.clone());
                    }
                    if base.is_none() || !coverage.has_coverage || coverage.incomplete {
                        unresolved.insert(id.clone());
                    }
                    continue;
                }
                let Some(base) = base else {
                    files.push(remote.clone());
                    unresolved.insert(id.clone());
                    if !coverage.incomplete {
                        restore.insert(id.clone());
                    }
                    continue;
                };
                if !coverage.proves_deletion {
                    files.push(remote.clone());
                    unresolved.insert(id.clone());
                    if !coverage.incomplete {
                        restore.insert(id.clone());
                    }
                    continue;
                }
                if same_bytes(Some(bytes(remote)), Some(base)) {
                    if input.direction == Direction::RestoreOnly {
                        files.push(remote.clone());
                        restore.insert(id.clone());
                    } else {
                        delete_remote.insert(id.clone());
                    }
                    continue;
                }
                if resolution == Some(ConflictResolution::KeepLocal) {
                    delete_remote.insert(id.clone());
                } else {
                    files.push(remote.clone());
                    if resolution == Some(ConflictResolution::KeepRemote) {
                        restore.insert(id.clone());
                    } else {
                        conflicts.push(Conflict {
                            entry_id: id.clone(),
                            local: None,
                            remote: Some(remote.clone()),
                        });
                    }
                }
            }
            (Some(local), Some(remote)) => {
                if same_bytes(Some(bytes(local)), Some(bytes(remote))) {
                    files.push(remote.clone());
                    continue;
                }
                let local_equals_base = same_bytes(Some(bytes(local)), base);
                let remote_equals_base = same_bytes(Some(bytes(remote)), base);
                if base.is_some() && remote_equals_base && !local_equals_base {
                    files.push(local.clone());
                    continue;
                }
                if base.is_some() && local_equals_base && !remote_equals_base {
                    files.push(remote.clone());
                    restore.insert(id.clone());
                    continue;
                }
                if resolution == Some(ConflictResolution::KeepLocal) {
                    files.push(local.clone());
                } else {
                    files.push(remote.clone());
                    if resolution == Some(ConflictResolution::KeepRemote) {
                        restore.insert(id.clone());
                    } else {
                        conflicts.push(Conflict {
                            entry_id: id.clone(),
                            local: Some(local.clone()),
                            remote: Some(remote.clone()),
                        });
                    }
                }
            }
            (None, None) => {}
        }
    }

    let incomplete_coverage = input.coverage.iter().any(is_incomplete);
    let used: BTreeSet<String> = files.iter().map(|f| f.variant_id.clone()).collect();
    let partial = incomplete_coverage
        || !unresolved.is_empty()
        || (input.direction == Direction::UploadOnly && !delete_local.is_empty());
    Ok(MergeResult {
        variants: merge_variant_metadata(input.local_variants, input.remote_variants, &used)?,
        files,
        conflicts,
        restore_entry_ids: restore.into_iter().collect(),
        delete_remote_entry_ids: delete_remote.into_iter().collect(),
        delete_local_entry_ids: delete_local.into_iter().collect(),
        unresolved_remote_entry_ids: unresolved.into_iter().collect(),
        partial,
    })
}

fn stable_id(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.len().to_string().as_bytes());
        hasher.update(b":");
        hasher.update(part.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

fn observation_coverage(
    file: &SnapshotFile,
    outcome: &str,
    complete: bool,
    warnings: Vec<String>,
) -> Coverage {
    Coverage {
        candidate_id: stable_id(&[
            "remote-target",
            &file.variant_id,
            &file.raw_path,
            &file.relative_path,
            outcome,
        ]),
        rule_id: stable_id(&["remote-target-rule", &file.raw_path]),
        variant_id: Some(file.variant_id.clone()),
        raw_path: Some(file.raw_path.clone()),
        relative_path: Some(file.relative_path.clone()),
        selected_root: true,
        authority: "exact".into(),
        outcome: outcome.into(),
        enumerated_completely: complete,
        warning_codes: warnings,
    }
}

/// A restore target as the engine resolves it, with what is on disk there now.
pub struct ObservedTarget<'a> {
    pub file: &'a SnapshotFile,
    pub target_path: &'a str,
    pub restore_root_path: &'a str,
    pub observed: Option<(String, u64, String)>,
}

fn observation_path_key(value: &str, local: &LocalSnapshot) -> String {
    let canonical = crate::paths::realpath(value).unwrap_or_else(|| crate::paths::resolve(value));
    use unicode_normalization::UnicodeNormalization;
    let normalized: String = canonical.replace('\\', "/").nfc().collect();
    let case_sensitive = local.path_context.platform == "linux"
        && !local
            .path_context
            .executable_path
            .as_deref()
            .is_some_and(|p| p.to_lowercase().ends_with(".exe"));
    if case_sensitive {
        normalized
    } else {
        normalized.to_lowercase()
    }
}

fn variant_user_segment(variant: &SnapshotVariant) -> String {
    match variant.kind.as_str() {
        "opaque-folder" => variant.concrete_folder_id.clone().unwrap_or_default(),
        "steam-account" => variant.steam_id64.clone().unwrap_or_default(),
        _ => "__unbound__".into(),
    }
}

/// A scanned file that goes by the name the cloud has for it.
#[derive(Clone, Debug)]
pub struct Rename {
    pub scanned: SnapshotFile,
    pub cloud: SnapshotFile,
}

/// Remote files missing from the scan whose restore target already holds a
/// file count as observed locally.
///
/// The scan names a file after one of the rules that find it, and Windows and
/// Proton can pick different rules. A file the cloud has under another name
/// only takes that name, or each change of machine would upload it twice.
/// Returns those files too.
pub fn reconcile_remote_target_observations(
    local: &LocalSnapshot,
    remote_variants: &[SnapshotVariant],
    remote_files: &[SnapshotFile],
    actions: &[ObservedTarget],
    blocked: &[(&SnapshotFile, String)],
    deferred: &[(&SnapshotFile, String)],
) -> Result<(LocalSnapshot, Vec<Rename>)> {
    let mut renames = Vec::new();
    let remote_by_id: HashMap<String, &SnapshotFile> =
        remote_files.iter().map(|f| (f.file_key(), f)).collect();
    let mut local_ids: HashSet<String> = local.files.iter().map(|f| f.file_key()).collect();
    let mut source_by_path: HashMap<String, String> = local
        .source_files
        .iter()
        .map(|f| (observation_path_key(&f.absolute_path, local), f.file_key()))
        .collect();
    let mut out = local.clone();
    let mut variant_by_id: BTreeMap<String, SnapshotVariant> = local
        .variants
        .iter()
        .map(|v| (v.variant_id.clone(), v.clone()))
        .collect();
    for variant in remote_variants {
        if let Some(existing) = variant_by_id.get(&variant.variant_id) {
            if !existing.same_as(variant) {
                return fail("Divergent Cloud Save metadata for the same variant");
            }
        }
        variant_by_id.insert(variant.variant_id.clone(), variant.clone());
    }
    for (file, reason) in blocked {
        if !local_ids.contains(&file.file_key()) {
            out.coverage.push(observation_coverage(
                file,
                "partial",
                false,
                vec![reason.clone()],
            ));
        }
    }
    for (file, reason) in deferred {
        if !local_ids.contains(&file.file_key()) {
            out.coverage.push(observation_coverage(
                file,
                "foreign-environment",
                true,
                vec![reason.clone()],
            ));
        }
    }
    for target in actions {
        let entry_id = target.file.file_key();
        if local_ids.contains(&entry_id) {
            continue;
        }
        let Some((observed_hash, observed_size, observed_modified)) = &target.observed else {
            continue;
        };
        let remote = remote_by_id.get(&entry_id);
        let variant = variant_by_id.get(&target.file.variant_id);
        let (Some(remote), Some(variant)) = (remote, variant) else {
            return fail("Resolved Cloud Save target is missing remote metadata");
        };
        let path_key = observation_path_key(target.target_path, local);
        if let Some(existing) = source_by_path.get(&path_key) {
            if existing != &entry_id {
                let scanned = out.files.iter().find(|f| {
                    f.file_key() == *existing
                        && !remote_by_id.contains_key(existing)
                        && f.variant_id == remote.variant_id
                        && f.raw_path != remote.raw_path
                        && ![f, remote].iter().any(|f| {
                            is_emulator_raw_path(&f.raw_path)
                                || f.raw_path.starts_with(crate::custom_path::PREFIX)
                        })
                });
                let Some(scanned) = scanned.cloned() else {
                    out.coverage.push(observation_coverage(
                        remote,
                        "partial",
                        false,
                        vec!["remote-target-identity-overlap".into()],
                    ));
                    continue;
                };
                out.files.retain(|f| f.file_key() != *existing);
                out.source_files.retain(|f| f.file_key() != *existing);
                local_ids.remove(existing);
                renames.push(Rename {
                    scanned,
                    cloud: (*remote).clone(),
                });
            }
        }
        let observed = SnapshotFile {
            variant_id: remote.variant_id.clone(),
            raw_path: remote.raw_path.clone(),
            relative_path: remote.relative_path.clone(),
            hash: observed_hash.clone(),
            size_bytes: *observed_size,
            last_modified_at: observed_modified.clone(),
            state_metadata: remote.state_metadata.clone(),
        };
        let rule_id = stable_id(&["remote-target-rule", &remote.raw_path]);
        let source = crate::snapshot::SourceFile {
            variant_id: observed.variant_id.clone(),
            rule_id: rule_id.clone(),
            raw_path: observed.raw_path.clone(),
            relative_path: observed.relative_path.clone(),
            absolute_path: target.target_path.to_string(),
            hash: observed.hash.clone(),
            size_bytes: observed.size_bytes,
            last_modified_at: observed.last_modified_at.clone(),
            local_bindings: crate::snapshot::LocalBindings {
                environment_id: local.environment_id.clone(),
                root_id: stable_id(&[
                    "remote-target-root",
                    &local.environment_id,
                    target.restore_root_path,
                ]),
                prefix_generation_id: None,
                concrete_user_segment: variant_user_segment(variant),
                concrete_path: target.restore_root_path.to_string(),
            },
            confidence: "exact".into(),
            provenance: vec![format!("remote-target:{rule_id}")],
            state_metadata: observed.state_metadata.clone(),
        };
        out.files.push(observed);
        out.source_files.push(source);
        out.coverage
            .push(observation_coverage(remote, "scanned", true, Vec::new()));
        local_ids.insert(entry_id.clone());
        source_by_path.insert(path_key, entry_id);
    }
    out.files.sort_by_key(|f| f.file_key());
    out.source_files.sort_by_key(|f| f.file_key());
    let used: HashSet<&String> = out.files.iter().map(|f| &f.variant_id).collect();
    out.variants = variant_by_id
        .into_values()
        .filter(|v| used.contains(&v.variant_id))
        .collect();
    out.aggregate_hash = crate::snapshot::aggregate_hash(&out.variants, &out.files)?;
    Ok((out, renames))
}

/// The last sync can know a renamed file by its scanned name only. Without the
/// cloud's name, a change on one side would look like a change on both.
pub fn rename_base_entries(base: &mut SyncAnchor, renames: &[Rename]) {
    for Rename { scanned, cloud } in renames {
        let scanned_id = scanned.file_key();
        if base.unresolved_remote_entry_ids.contains(&scanned_id) {
            continue;
        }
        let Some(entry) = base.entries.iter().find(|e| e.file_key() == scanned_id) else {
            continue;
        };
        let entry = AnchorEntry {
            raw_path: cloud.raw_path.clone(),
            relative_path: cloud.relative_path.clone(),
            ..entry.clone()
        };
        let id = entry.file_key();
        base.entries.retain(|e| e.file_key() != id);
        base.unresolved_remote_entry_ids.retain(|e| *e != id);
        base.entries.push(entry);
    }
}

/// What to remember of a cloud save this device is in step with. A renamed file
/// is there under both names: once the cloud has no such file, the scan is all
/// that names it, and the deletion must still find its last sync.
pub fn base_entries(
    cloud: &[SnapshotFile],
    renames: &[Rename],
    unresolved: &[String],
) -> Vec<AnchorEntry> {
    let ids: HashSet<String> = cloud.iter().map(|f| f.file_key()).collect();
    let scanned = renames
        .iter()
        .filter(|r| !ids.contains(&r.scanned.file_key()))
        .filter_map(|r| {
            let id = r.cloud.file_key();
            let file = cloud
                .iter()
                .find(|f| f.file_key() == id && !unresolved.contains(&id))?;
            Some(AnchorEntry {
                raw_path: r.scanned.raw_path.clone(),
                relative_path: r.scanned.relative_path.clone(),
                ..AnchorEntry::from(file)
            })
        });
    cloud.iter().map(AnchorEntry::from).chain(scanned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::PathContext;
    use crate::model::GameId;
    use crate::snapshot::{aggregate_hash, LocalBindings, SourceFile};

    const FOLDER: &str = "<home>/saves";
    const FILE: &str = "<home>/saves/settings.json";
    const TARGET: &str = "/home/player/saves/settings.json";

    fn named(raw_path: &str, relative_path: &str, hash: &str) -> SnapshotFile {
        SnapshotFile {
            variant_id: "default".into(),
            raw_path: raw_path.into(),
            relative_path: relative_path.into(),
            hash: hash.into(),
            size_bytes: 1,
            last_modified_at: "2027-01-01T00:00:00.000Z".into(),
            state_metadata: None,
        }
    }

    fn variants() -> Vec<SnapshotVariant> {
        vec![SnapshotVariant {
            variant_id: "default".into(),
            kind: "default".into(),
            steam_id64: None,
            concrete_folder_id: None,
        }]
    }

    /// `settings.json`, found by the folder's rule, as `hash`.
    fn scan(hash: &str) -> LocalSnapshot {
        let file = named(FOLDER, "settings.json", hash);
        LocalSnapshot {
            game_id: GameId::new("steam", "1"),
            manifest_key: None,
            rule_source_revision: String::new(),
            discovery_engine_version: 4,
            coverage: vec![observation_coverage(&file, "scanned", true, Vec::new())],
            variants: variants(),
            aggregate_hash: aggregate_hash(&variants(), std::slice::from_ref(&file))
                .unwrap_or_default(),
            source_files: vec![SourceFile {
                variant_id: file.variant_id.clone(),
                rule_id: "folder".into(),
                raw_path: file.raw_path.clone(),
                relative_path: file.relative_path.clone(),
                absolute_path: TARGET.into(),
                hash: file.hash.clone(),
                size_bytes: file.size_bytes,
                last_modified_at: file.last_modified_at.clone(),
                local_bindings: LocalBindings {
                    environment_id: "here".into(),
                    root_id: "root".into(),
                    prefix_generation_id: None,
                    concrete_user_segment: "__default__".into(),
                    concrete_path: "/home/player/saves".into(),
                },
                confidence: "exact".into(),
                provenance: Vec::new(),
                state_metadata: None,
            }],
            files: vec![file],
            environment_id: "here".into(),
            path_context: PathContext {
                shop: "steam".into(),
                object_id: "1".into(),
                platform: "linux".into(),
                home_dir: "/home/player".into(),
                documents_dir: None,
                app_data_dir: None,
                executable_path: Some("/games/game.exe".into()),
                wine_prefix_path: None,
                steam_path: None,
                store_user_context: Default::default(),
            },
            custom_path_raw_paths: Vec::new(),
        }
    }

    /// The scan with `remote` matched to it, then merged with the files of the
    /// last sync, if there was one.
    fn sync(
        local: &LocalSnapshot,
        remote: &[SnapshotFile],
        last: Option<&[SnapshotFile]>,
    ) -> (LocalSnapshot, MergeResult) {
        let scanned: HashSet<String> = local.files.iter().map(|f| f.file_key()).collect();
        let actions: Vec<ObservedTarget> = remote
            .iter()
            .filter(|f| !scanned.contains(&f.file_key()))
            .map(|file| ObservedTarget {
                file,
                target_path: TARGET,
                restore_root_path: "/home/player/saves",
                observed: Some((
                    local.files[0].hash.clone(),
                    1,
                    local.files[0].last_modified_at.clone(),
                )),
            })
            .collect();
        let (local, renames) =
            reconcile_remote_target_observations(local, &variants(), remote, &actions, &[], &[])
                .unwrap();
        let mut base = last.map(|files| {
            let entries = files.iter().map(AnchorEntry::from).collect();
            crate::anchors::new_anchor("here", "snapshot", 1, "", entries, Vec::new())
        });
        if let Some(base) = &mut base {
            rename_base_entries(base, &renames);
        }
        let empty = HashSet::new();
        let merged = merge(&MergeInput {
            remote_variants: &variants(),
            remote_files: remote,
            base: base.as_ref(),
            ..MergeInput::from_local(&local, &empty)
        })
        .unwrap();
        (local, merged)
    }

    #[test]
    fn a_renamed_file_is_remembered_under_both_names() {
        let cloud = [named(FILE, "settings.json", "b")];
        let renames = [Rename {
            scanned: named(FOLDER, "settings.json", "a"),
            cloud: cloud[0].clone(),
        }];
        let known = |unresolved: &[String]| -> Vec<(String, String)> {
            base_entries(&cloud, &renames, unresolved)
                .into_iter()
                .map(|e| (e.raw_path, e.hash))
                .collect()
        };
        let (file, folder) = ((FILE.into(), "b".into()), (FOLDER.into(), "b".into()));
        assert_eq!(known(&[]), [file, folder]);
        // not restored here: the scanned name must not claim the cloud's content
        assert_eq!(known(&[cloud[0].file_key()]).len(), 1);
    }

    fn hashes(files: &[SnapshotFile]) -> Vec<(&str, &str)> {
        files
            .iter()
            .map(|f| (f.raw_path.as_str(), f.hash.as_str()))
            .collect()
    }

    #[test]
    fn a_file_keeps_the_only_name_the_cloud_has() {
        let remote = [named(FILE, "settings.json", "a")];
        let (local, merged) = sync(&scan("a"), &remote, None);
        assert_eq!(hashes(&local.files), [(FILE, "a")]);
        assert_eq!(local.source_files.len(), 1);
        assert_eq!(merged.files, remote);
        assert!(!merged.partial);
    }

    #[test]
    fn a_renamed_file_keeps_its_last_sync() {
        let last = [named(FOLDER, "settings.json", "a")];
        let (_, edited_here) = sync(
            &scan("b"),
            &[named(FILE, "settings.json", "a")],
            Some(&last),
        );
        assert!(edited_here.conflicts.is_empty());
        assert_eq!(hashes(&edited_here.files), [(FILE, "b")]);
        let (_, edited_there) = sync(
            &scan("a"),
            &[named(FILE, "settings.json", "b")],
            Some(&last),
        );
        assert!(edited_there.conflicts.is_empty());
        assert_eq!(edited_there.restore_entry_ids.len(), 1);
        let (_, edited_twice) = sync(
            &scan("b"),
            &[named(FILE, "settings.json", "c")],
            Some(&last),
        );
        assert_eq!(edited_twice.conflicts.len(), 1);
    }

    #[test]
    fn two_names_of_one_rule_stay_two_files() {
        let remote = [
            named(FOLDER, "settings.json", "a"),
            named(FOLDER, "Settings.json", "b"),
        ];
        let (local, merged) = sync(&scan("a"), &remote, None);
        assert_eq!(local.files.len(), 1);
        assert!(merged.partial);
        assert_eq!(merged.unresolved_remote_entry_ids, [remote[1].file_key()]);
    }
}
