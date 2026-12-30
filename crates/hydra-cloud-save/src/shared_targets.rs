use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use crate::cloud_save::identity::normalize_rule_path;
use crate::cloud_save::manifest::types::{CloudSaveRule, CloudSaveRuleCondition};
use crate::cloud_save::path_resolution::{
    resolve_save_rules, ResolveSaveRulesInput, ResolvedCloudSaveRule,
};
use crate::cloud_save::restore::canonical_target_key;
use crate::context::GameContext;
use crate::ctx::Ctx;
use crate::custom_path;
use crate::custom_path_store;
use crate::error::Result;
use crate::model::{FileIdentity, GameId, RestoreManifest, SnapshotFile, SnapshotRef, SyncAnchor};
use crate::restore_plan;

const BACKUP_DIRECTORY: &str = "cloud-save-backups";

#[derive(Clone, Debug)]
pub struct SharedTargets {
    pub manifest: RestoreManifest,
    pub source_by_entry_id: HashMap<String, SnapshotFile>,
    pub kept_id_by_entry_id: HashMap<String, String>,
    pub kept_entry_ids: HashSet<String>,
    pub cloud_only_entry_ids: HashSet<String>,
    pub superseded: Vec<SnapshotFile>,
}

fn file_name(file: &SnapshotFile) -> String {
    file.relative_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

fn candidates(files: &[SnapshotFile]) -> BTreeMap<String, Vec<SnapshotFile>> {
    let mut by_name: HashMap<(&str, String), Vec<&SnapshotFile>> = HashMap::new();
    for file in files {
        if !file.raw_path.starts_with(custom_path::PREFIX) {
            by_name
                .entry((&file.variant_id, file_name(file)))
                .or_default()
                .push(file);
        }
    }
    let mut by_raw: BTreeMap<String, Vec<SnapshotFile>> = BTreeMap::new();
    for group in by_name.into_values() {
        if group.iter().any(|f| f.raw_path != group[0].raw_path) {
            for file in group {
                by_raw
                    .entry(file.raw_path.clone())
                    .or_default()
                    .push(file.clone());
            }
        }
    }
    by_raw
}

fn conditions<'a>(rules: &'a [CloudSaveRule], raw_path: &str) -> Vec<&'a CloudSaveRuleCondition> {
    let matching: Vec<&CloudSaveRule> = rules
        .iter()
        .filter(|r| normalize_rule_path(&r.raw_path) == raw_path)
        .collect();
    if matching.iter().any(|r| r.when.is_empty()) {
        return Vec::new();
    }
    matching.into_iter().flat_map(|r| &r.when).collect()
}

fn covers(kept: &[&CloudSaveRuleCondition], other: &[&CloudSaveRuleCondition]) -> bool {
    let same = |left: &Option<String>, right: &Option<String>| match (left, right) {
        (None, _) => true,
        (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
        (Some(_), None) => false,
    };
    kept.is_empty()
        || (!other.is_empty()
            && other.iter().all(|o| {
                kept.iter()
                    .any(|k| same(&k.os, &o.os) && same(&k.store, &o.store))
            }))
}

fn portable_target(rules: &[CloudSaveRule], file: &SnapshotFile) -> Option<String> {
    let rule = rules
        .iter()
        .find(|r| normalize_rule_path(&r.raw_path) == file.raw_path)?;
    let is_glob = |segment: &str| segment.contains(['*', '?', '[', '{']);
    let mut segments: Vec<&str> = file
        .raw_path
        .split('/')
        .take_while(|segment| !is_glob(segment))
        .collect();
    let has_glob = segments.len() < file.raw_path.split('/').count();
    if has_glob || rule.kind == "dir" {
        segments.push(&file.relative_path);
    }
    Some(
        segments
            .join("/")
            .replace("%LOCALAPPDATA%", "<winLocalAppData>")
            .replace("%APPDATA%", "<winAppData>")
            .replace("<winLocalAppData>", "<home>/AppData/Local")
            .replace("<winAppData>", "<home>/AppData/Roaming")
            .to_lowercase(),
    )
}

fn scan_priority(
    resolved: &[ResolvedCloudSaveRule],
    file: &SnapshotFile,
    target_key: &str,
    case_sensitive: bool,
) -> u8 {
    resolved
        .iter()
        .filter(|rule| normalize_rule_path(&rule.raw_path) == file.raw_path)
        .flat_map(|rule| &rule.resolved_paths)
        .filter(|path| !path.dynamic)
        .map(|path| {
            if canonical_target_key(&path.path, case_sensitive) == target_key {
                2
            } else {
                1
            }
        })
        .max()
        .unwrap_or(0)
}

fn agreed(anchor: Option<&SyncAnchor>, file: &SnapshotFile) -> bool {
    let id = file.file_key();
    anchor.is_some_and(|anchor| {
        !anchor.unresolved_remote_entry_ids.contains(&id)
            && anchor.entries.iter().any(|entry| {
                entry.file_key() == id
                    && entry.hash == file.hash
                    && entry.size_bytes == file.size_bytes
            })
    })
}

pub fn collapse(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
    manifest: &RestoreManifest,
    anchor: Option<&SyncAnchor>,
    preferred_entry_ids: &HashSet<String>,
) -> Result<Option<SharedTargets>> {
    if crate::emulator::provider_kind(context.game.as_ref()).is_some() {
        return Ok(None);
    }
    let candidates = candidates(&manifest.files);
    if candidates.is_empty() {
        return Ok(None);
    }
    let path_context = &context.path_context;
    let case_sensitive =
        path_context.platform == "linux" && !path_context.uses_windows_compatibility();
    let mut by_target: BTreeMap<(String, String), Vec<SnapshotFile>> = BTreeMap::new();
    for files in candidates.values() {
        let used: HashSet<&String> = files.iter().map(|f| &f.variant_id).collect();
        let subset = RestoreManifest {
            variants: manifest
                .variants
                .iter()
                .filter(|v| used.contains(&v.variant_id))
                .cloned()
                .collect(),
            files: files.clone(),
            ..manifest.clone()
        };
        let plan = match restore_plan::resolve_targets(
            ctx,
            &subset,
            Some(path_context),
            Some(&[]),
            None,
        ) {
            Ok(plan) => plan,
            Err(error) if restore_plan::is_unavailable_environment(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        for action in plan.actions {
            by_target
                .entry((
                    action.file.variant_id.clone(),
                    canonical_target_key(&action.target_path, case_sensitive),
                ))
                .or_default()
                .push(action.file);
        }
    }
    by_target.retain(|_, files| files.len() > 1);
    if by_target.is_empty() {
        return Ok(None);
    }

    let rules = custom_path_store::approved_rules(ctx, game, context)?;
    let resolved = resolve_save_rules(ResolveSaveRulesInput {
        shop: path_context.shop.clone(),
        object_id: path_context.object_id.clone(),
        platform: path_context.platform.clone(),
        home_dir: path_context.home_dir.clone(),
        documents_dir: path_context.documents_dir.clone(),
        app_data_dir: path_context.app_data_dir.clone(),
        executable_path: path_context.executable_path.clone(),
        wine_prefix_path: path_context.wine_prefix_path.clone(),
        steam_path: path_context.steam_path.clone(),
        rules: rules.clone(),
    })?;

    let mut shared = SharedTargets {
        manifest: manifest.clone(),
        source_by_entry_id: HashMap::new(),
        kept_id_by_entry_id: HashMap::new(),
        kept_entry_ids: HashSet::new(),
        cloud_only_entry_ids: HashSet::new(),
        superseded: Vec::new(),
    };
    let mut replacements: HashMap<String, SnapshotFile> = HashMap::new();
    let mut dropped: HashSet<String> = HashSet::new();
    for ((_, target_key), mut files) in by_target {
        files.sort_by_cached_key(|file| {
            (
                !preferred_entry_ids.contains(&file.file_key()),
                std::cmp::Reverse(scan_priority(&resolved, file, &target_key, case_sensitive)),
                file.raw_path.clone(),
                file.relative_path.clone(),
            )
        });
        let kept = files.remove(0);
        let kept_id = kept.file_key();
        let modified = |file: &SnapshotFile| crate::contract::parse_date_ms(&file.last_modified_at);
        let mut content = &kept;
        for file in &files {
            if !agreed(anchor, file) && modified(file) > modified(content) {
                content = file;
            }
        }
        if content.hash != kept.hash {
            shared.superseded.push(kept.clone());
            shared
                .source_by_entry_id
                .insert(kept_id.clone(), content.clone());
            replacements.insert(
                kept_id.clone(),
                SnapshotFile {
                    variant_id: kept.variant_id.clone(),
                    raw_path: kept.raw_path.clone(),
                    relative_path: kept.relative_path.clone(),
                    ..content.clone()
                },
            );
        }
        let kept_conditions = conditions(&rules, &kept.raw_path);
        let kept_target = portable_target(&rules, &kept);
        for file in &files {
            let id = file.file_key();
            shared
                .kept_id_by_entry_id
                .insert(id.clone(), kept_id.clone());
            if kept_target.is_some()
                && portable_target(&rules, file) == kept_target
                && covers(&kept_conditions, &conditions(&rules, &file.raw_path))
            {
                if file.hash != content.hash {
                    shared.superseded.push(file.clone());
                }
                dropped.insert(id);
            } else {
                shared.cloud_only_entry_ids.insert(id);
            }
        }
        shared.kept_entry_ids.insert(kept_id);
    }
    shared.manifest.files = manifest
        .files
        .iter()
        .filter(|f| !dropped.contains(&f.file_key()))
        .map(|f| {
            replacements
                .remove(&f.file_key())
                .unwrap_or_else(|| f.clone())
        })
        .collect();
    Ok(Some(shared))
}

pub fn backup_root(ctx: &Ctx, game: &GameId, snapshot: &SnapshotRef) -> PathBuf {
    let segment = |value: &str| -> String {
        value
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    ctx.user_data
        .join(BACKUP_DIRECTORY)
        .join(segment(&game.shop))
        .join(segment(&game.object_id))
        .join(format!("{}-v{}", segment(&snapshot.id), snapshot.version))
}
