mod types;

use std::collections::{btree_map::Entry, BTreeMap, HashSet};
use std::path::Path;

use super::error::Error;
use super::identity::{
    build_snapshot_variant, local_id, normalize_text, portable_bindings, store_user_identity,
    LocalResolutionBindings, SnapshotVariant, UserLocationCoverage, DISCOVERY_ENGINE_VERSION,
};
use super::local_snapshot::types::DiscoveredLocalSaveFile;
use super::local_snapshot::{
    build_local_game_snapshot, BuildLocalGameSnapshotInput, LocalGameSnapshotWithHash,
};
use super::manifest::types::{CloudSaveGameId, CloudSaveRule};
use super::manifest::{get_save_rules_for_game, GetSaveRulesForGameInput};
use super::path_resolution::{resolve_save_rules, ResolveSaveRulesInput};
use super::save_scanner::{scan_resolved_save_rules, ScannedCloudSaveRule};

pub use types::BuildLocalGameSnapshotPipelineInput;

/// Coverage warning: files were found, but only settings (`config`-tagged
/// rules) and Steam emulator bookkeeping, while the game has rules for save
/// files. The upload still runs; the panel suggests adding the save folder.
pub const SAVE_FILES_MISSING_WARNING: &str = "save-files-missing";

const DYNAMIC_PATH_PRIORITY: u8 = 0;
const STATIC_PATH_PRIORITY: u8 = 1;
const STATIC_FILE_PRIORITY: u8 = 2;

fn coverage_authority(identity_authority: &str) -> String {
    match identity_authority {
        "active" => "authoritative",
        "known" | "literal" => "exact",
        _ => "inferred",
    }
    .to_string()
}

fn collect_discovered_files(
    shop: &str,
    object_id: &str,
    save_namespace_key: &str,
    environment_id: &str,
    scanned_rules: Vec<ScannedCloudSaveRule>,
) -> Result<
    (
        Vec<SnapshotVariant>,
        Vec<DiscoveredLocalSaveFile>,
        Vec<UserLocationCoverage>,
    ),
    String,
> {
    let mut discovered_by_path = BTreeMap::new();
    let mut coverage = Vec::new();
    let mut identity_by_candidate = BTreeMap::<String, (String, String)>::new();
    let mut variants_by_id = BTreeMap::<String, SnapshotVariant>::new();

    for rule in scanned_rules {
        let path_priority = if rule
            .resolved_paths
            .iter()
            .any(|path| !path.dynamic && Path::new(&path.path).is_file())
        {
            STATIC_FILE_PRIORITY
        } else if rule.resolved_paths.iter().any(|path| !path.dynamic) {
            STATIC_PATH_PRIORITY
        } else {
            DYNAMIC_PATH_PRIORITY
        };
        // A custom rule that overlaps a manifest rule must not rename an
        // already tracked file and create a second remote identity.
        let priority = (rule.source != "custom", path_priority);
        for scanned_path in rule.scanned_paths {
            let store_user = store_user_identity(shop, scanned_path.store_user_id.as_deref());
            let authority = store_user.authority.clone();
            let coverage_authority = coverage_authority(&authority);
            let concrete_user_segment = store_user.concrete_folder_id.clone();
            let bindings = portable_bindings(shop, object_id, store_user);
            let variant =
                build_snapshot_variant(save_namespace_key, &bindings, scanned_path.case_sensitive);
            let variant_id = variant.variant_id.clone();
            if let Some(existing) = variants_by_id.insert(variant_id.clone(), variant.clone()) {
                if existing.kind != variant.kind
                    || existing.steam_id64 != variant.steam_id64
                    || existing.concrete_folder_id != variant.concrete_folder_id
                {
                    return Err("cloud_save_variant_metadata_mismatch".to_string());
                }
            }
            identity_by_candidate.insert(
                scanned_path.candidate_id.clone(),
                (variant_id.clone(), coverage_authority.clone()),
            );
            for file in scanned_path.files {
                let relative_path = normalize_text(&file.relative_path.replace('\\', "/"));
                let provenance = vec![format!("{}:{}", rule.source, rule.rule_id)];
                let discovered = DiscoveredLocalSaveFile {
                    variant_id: variant_id.clone(),
                    rule_id: rule.rule_id.clone(),
                    raw_path: rule.raw_path.clone(),
                    absolute_path: file.absolute_path.clone(),
                    relative_path,
                    local_bindings: LocalResolutionBindings {
                        environment_id: environment_id.to_string(),
                        root_id: local_id(&[environment_id, &scanned_path.resolved_path]),
                        prefix_generation_id: None,
                        concrete_user_segment: concrete_user_segment.clone(),
                        concrete_path: scanned_path.resolved_path.clone(),
                    },
                    confidence: coverage_authority.clone(),
                    provenance,
                };

                match discovered_by_path.entry(file.absolute_path) {
                    Entry::Vacant(entry) => {
                        entry.insert((priority, discovered));
                    }
                    Entry::Occupied(mut entry) => {
                        let (existing_priority, existing) = entry.get_mut();
                        let replace = priority > *existing_priority
                            || (priority == *existing_priority
                                && (
                                    &discovered.variant_id,
                                    &discovered.raw_path,
                                    &discovered.relative_path,
                                ) < (
                                    &existing.variant_id,
                                    &existing.raw_path,
                                    &existing.relative_path,
                                ));
                        if replace {
                            let mut replacement = discovered;
                            replacement
                                .provenance
                                .extend(existing.provenance.iter().cloned());
                            replacement.provenance.sort();
                            replacement.provenance.dedup();
                            entry.insert((priority, replacement));
                        } else {
                            existing.provenance.extend(discovered.provenance);
                            existing.provenance.sort();
                            existing.provenance.dedup();
                        }
                    }
                }
            }
        }

        for mut item in rule.coverage {
            if let Some((variant_id, authority)) = identity_by_candidate.get(&item.candidate_id) {
                item.variant_id = Some(variant_id.clone());
                item.authority = authority.clone();
            }
            coverage.push(item);
        }
    }

    let mut discovered_by_identity = BTreeMap::new();
    let mut ambiguous = HashSet::new();
    for (_, discovered) in discovered_by_path.into_values() {
        let identity = (
            discovered.variant_id.clone(),
            discovered.raw_path.clone(),
            discovered.relative_path.clone(),
        );
        match discovered_by_identity.entry(identity.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(discovered);
            }
            Entry::Occupied(entry) if entry.get().absolute_path != discovered.absolute_path => {
                ambiguous.insert(identity);
                coverage.push(UserLocationCoverage {
                    candidate_id: local_id(&[
                        "ambiguous",
                        &discovered.variant_id,
                        &discovered.raw_path,
                        &discovered.relative_path,
                    ]),
                    rule_id: discovered.rule_id.clone(),
                    variant_id: Some(discovered.variant_id.clone()),
                    raw_path: Some(discovered.raw_path.clone()),
                    relative_path: Some(discovered.relative_path.clone()),
                    selected_root: true,
                    authority: discovered.confidence.clone(),
                    outcome: "partial".to_string(),
                    enumerated_completely: false,
                    warning_codes: vec!["ambiguous-location".to_string()],
                });
            }
            Entry::Occupied(_) => {}
        }
    }
    for identity in ambiguous {
        discovered_by_identity.remove(&identity);
    }
    coverage.sort_by(|left, right| {
        left.rule_id
            .cmp(&right.rule_id)
            .then_with(|| left.variant_id.cmp(&right.variant_id))
            .then_with(|| left.candidate_id.cmp(&right.candidate_id))
    });

    Ok((
        variants_by_id.into_values().collect(),
        discovered_by_identity.into_values().collect(),
        coverage,
    ))
}

/// Folders where Steam emulators keep each game's saves together with their
/// own bookkeeping (Goldberg/GSE, CODEX, RUNE, EMPRESS, OnlineFix, RLD!, 1911).
const STEAM_EMULATOR_FOLDERS: [&str; 11] = [
    "gse saves",
    "goldberg steamemu saves",
    "goldberg socialclub emu saves",
    "steamemu",
    "codex",
    "rune",
    "empress",
    "onlinefix",
    "online-fix",
    "rld!",
    ".1911",
];

fn is_steam_emulator_raw_path(raw_path: &str) -> bool {
    raw_path
        .replace('\\', "/")
        .to_ascii_lowercase()
        .split('/')
        .any(|segment| STEAM_EMULATOR_FOLDERS.contains(&segment))
}

/// Files Steam emulators keep next to a game's saves: achievements, stats,
/// leaderboards, playtime, images and their own settings.
fn is_emulator_bookkeeping(relative_path: &str) -> bool {
    let lower = relative_path.replace('\\', "/").to_ascii_lowercase();
    let segments = lower.split('/').collect::<Vec<_>>();
    let Some(name) = segments.last() else {
        return false;
    };
    let folders = &segments[..segments.len() - 1];
    if folders.iter().any(|folder| {
        matches!(
            *folder,
            "images"
                | "steam_settings"
                | "steam_misc"
                | "settings"
                | "achievement_images"
                | "controller"
                | "stats"
                | "leaderboard"
                | "leaderboards"
        ) || folder.starts_with("achiev")
    }) {
        return true;
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    matches!(
        (stem, extension),
        ("achievements" | "achievement", "json" | "ini" | "bin")
            | ("stats", "ini" | "bin" | "json")
            | ("leaderboards" | "leaderboard", "ini" | "json" | "txt")
            | ("playtime", "txt")
            | ("user_stats", "ini")
            | (".aw-seed", "json")
            | ("steam_appid", "txt")
    )
}

/// The `save-files-missing` coverage warning, when it applies.
fn save_files_missing(
    rules: &[CloudSaveRule],
    files: &[DiscoveredLocalSaveFile],
) -> Option<UserLocationCoverage> {
    let save_rule_ids = rules
        .iter()
        .filter(|rule| rule.tags.iter().any(|tag| tag == "save"))
        .map(|rule| rule.rule_id.as_str())
        .collect::<HashSet<_>>();
    if save_rule_ids.is_empty() || files.is_empty() {
        return None;
    }
    let config_rule_ids = rules
        .iter()
        .filter(|rule| rule.tags.iter().any(|tag| tag == "config"))
        .map(|rule| rule.rule_id.as_str())
        .collect::<HashSet<_>>();
    let rule_of = |provenance: &str| provenance.split_once(':').map(|(_, id)| id.to_string());
    // A save is a file from a save rule, or from an untagged rule (the
    // manifest does not say, so it is not flagged), except emulator
    // bookkeeping in a Steam emulator's folder. Settings are files whose
    // rules are all `config` rules.
    let holds_save = files.iter().any(|file| {
        if is_steam_emulator_raw_path(&file.raw_path) {
            return !is_emulator_bookkeeping(&file.relative_path);
        }
        // A file found by several rules lists all of them in its provenance.
        let rule_ids = std::iter::once(file.rule_id.clone())
            .chain(file.provenance.iter().filter_map(|p| rule_of(p)))
            .collect::<Vec<_>>();
        rule_ids
            .iter()
            .any(|id| save_rule_ids.contains(id.as_str()))
            || !rule_ids
                .iter()
                .all(|id| config_rule_ids.contains(id.as_str()))
    });
    (!holds_save).then(|| UserLocationCoverage {
        candidate_id: local_id(&[SAVE_FILES_MISSING_WARNING]),
        rule_id: SAVE_FILES_MISSING_WARNING.to_string(),
        variant_id: None,
        // No rule has this raw path, so the merge never counts this item as
        // coverage of a file: it only carries the warning to the panel.
        raw_path: Some(format!("<{SAVE_FILES_MISSING_WARNING}>")),
        relative_path: None,
        selected_root: false,
        authority: "inferred".to_string(),
        outcome: "scanned".to_string(),
        enumerated_completely: true,
        warning_codes: vec![SAVE_FILES_MISSING_WARNING.to_string()],
    })
}

pub async fn build_local_game_snapshot_pipeline(
    input: BuildLocalGameSnapshotPipelineInput,
) -> Result<LocalGameSnapshotWithHash, Error> {
    let shop = input.shop.clone();
    let object_id = input.object_id.clone();
    let hash_cache = input.hash_cache.clone();
    let discovery = discover(input).await?;
    build_local_game_snapshot(BuildLocalGameSnapshotInput {
        game_id: CloudSaveGameId { shop, object_id },
        manifest_key: discovery.manifest_key,
        rule_source_revision: discovery.rule_source_revision,
        discovery_engine_version: DISCOVERY_ENGINE_VERSION,
        coverage: discovery.coverage,
        variants: discovery.variants,
        files: discovery.files,
        hash_cache,
    })
    .await
}

/// The files a snapshot of the game would hold, named as the snapshot names
/// them: the same rules, resolution and scan as
/// [`build_local_game_snapshot_pipeline`], with no file hashed or read.
/// `input.hash_cache` is not used. The variants carry the store user each
/// file's `variant_id` names.
pub(crate) async fn discover_local_save_files(
    input: BuildLocalGameSnapshotPipelineInput,
) -> Result<(Vec<SnapshotVariant>, Vec<DiscoveredLocalSaveFile>), Error> {
    let discovery = discover(input).await?;
    Ok((discovery.variants, discovery.files))
}

struct Discovery {
    manifest_key: Option<String>,
    rule_source_revision: String,
    variants: Vec<SnapshotVariant>,
    files: Vec<DiscoveredLocalSaveFile>,
    coverage: Vec<UserLocationCoverage>,
}

async fn discover(input: BuildLocalGameSnapshotPipelineInput) -> Result<Discovery, Error> {
    let shop = input.shop;
    let object_id = input.object_id;
    let save_namespace_key = format!("{shop}:{object_id}");
    let save_rules = get_save_rules_for_game(GetSaveRulesForGameInput {
        shop: shop.clone(),
        object_id: object_id.clone(),
        title: input.title,
        remote_id: input.remote_id,
        user_data_path: input.user_data_path,
        source_url: input.source_url,
        recompilation_rules: input.recompilation_rules,
    })
    .await?;
    let manifest_key = save_rules.manifest_key;
    let rule_source_revision = save_rules.rule_source_revision;
    let mut rules = save_rules.rules;
    rules.extend(input.extra_rules.unwrap_or_default());
    let tagged_rules = rules.clone();
    let resolved_rules = resolve_save_rules(ResolveSaveRulesInput {
        shop: shop.clone(),
        object_id: object_id.clone(),
        platform: input.platform,
        home_dir: input.home_dir,
        documents_dir: input.documents_dir,
        app_data_dir: input.app_data_dir,
        executable_path: input.executable_path,
        wine_prefix_path: input.wine_prefix_path,
        steam_path: input.steam_path,
        rules,
    })?;
    let scanned_rules = scan_resolved_save_rules(resolved_rules).await?;
    let environment_id = input.environment_id;
    let (variants, files, mut coverage) = tokio::task::spawn_blocking(move || {
        collect_discovered_files(
            &shop,
            &object_id,
            &save_namespace_key,
            &environment_id,
            scanned_rules,
        )
    })
    .await
    .map_err(|error| Error::from_reason(error.to_string()))?
    .map_err(Error::from_reason)?;
    if let Some(warning) = save_files_missing(&tagged_rules, &files) {
        coverage.push(warning);
    }
    Ok(Discovery {
        manifest_key,
        rule_source_revision,
        variants,
        files,
        coverage,
    })
}
