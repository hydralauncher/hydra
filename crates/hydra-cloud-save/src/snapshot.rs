//! What is on disk now, as a snapshot, and its aggregate hash.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::cloud_save::hashing::{
    build_snapshot_aggregate_hash, BuildSnapshotAggregateHashInput, LocalFileHashCacheEntry,
    SnapshotAggregateHashFile,
};
use crate::cloud_save::identity::{LocalResolutionBindings, SnapshotVariant as NativeVariant};
use crate::cloud_save::local_snapshot::LocalGameSnapshotWithHash;
use crate::cloud_save::pipeline::{
    build_local_game_snapshot_pipeline, BuildLocalGameSnapshotPipelineInput,
};
use crate::context::{GameContext, PathContext};
use crate::ctx::{game_str, Ctx};
use crate::custom_path_store;
use crate::error::Result;
use crate::model::{
    file_key, Coverage, CustomPathBindings, FileIdentity, GameId, SnapshotFile, SnapshotVariant,
    StateMetadata,
};
use crate::util::sha256_hex;

/// `LocalGameSnapshotSourceFile`: a snapshot file and where it is on disk.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFile {
    pub variant_id: String,
    pub rule_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub absolute_path: String,
    pub hash: String,
    pub size_bytes: u64,
    pub last_modified_at: String,
    pub local_bindings: LocalBindings,
    pub confidence: String,
    pub provenance: Vec<String>,
    pub state_metadata: Option<crate::model::StateMetadata>,
}

/// `LocalResolutionBindings`
#[derive(Clone, Debug, PartialEq)]
pub struct LocalBindings {
    pub environment_id: String,
    pub root_id: String,
    pub prefix_generation_id: Option<String>,
    pub concrete_user_segment: String,
    pub concrete_path: String,
}

impl From<LocalResolutionBindings> for LocalBindings {
    fn from(b: LocalResolutionBindings) -> Self {
        LocalBindings {
            environment_id: b.environment_id,
            root_id: b.root_id,
            prefix_generation_id: b.prefix_generation_id,
            concrete_user_segment: b.concrete_user_segment,
            concrete_path: b.concrete_path,
        }
    }
}

impl FileIdentity for SourceFile {
    fn variant_id(&self) -> &str {
        &self.variant_id
    }
    fn raw_path(&self) -> &str {
        &self.raw_path
    }
    fn relative_path(&self) -> &str {
        &self.relative_path
    }
}

impl SourceFile {
    pub fn snapshot_file(&self) -> SnapshotFile {
        SnapshotFile {
            variant_id: self.variant_id.clone(),
            raw_path: self.raw_path.clone(),
            relative_path: self.relative_path.clone(),
            hash: self.hash.clone(),
            size_bytes: self.size_bytes,
            last_modified_at: self.last_modified_at.clone(),
            state_metadata: self.state_metadata.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LocalSnapshot {
    pub game_id: GameId,
    pub manifest_key: Option<String>,
    pub rule_source_revision: String,
    pub discovery_engine_version: u32,
    pub coverage: Vec<Coverage>,
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<SnapshotFile>,
    pub source_files: Vec<SourceFile>,
    pub aggregate_hash: String,
    pub environment_id: String,
    pub path_context: PathContext,
    pub custom_path_raw_paths: Vec<String>,
}

impl LocalSnapshot {
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn total_size_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size_bytes).sum()
    }
}

fn to_native_variant(v: &SnapshotVariant) -> NativeVariant {
    NativeVariant {
        variant_id: v.variant_id.clone(),
        kind: v.kind.clone(),
        steam_id64: v.steam_id64.clone(),
        concrete_folder_id: v.concrete_folder_id.clone(),
    }
}

fn from_native_variant(v: NativeVariant) -> SnapshotVariant {
    SnapshotVariant {
        variant_id: v.variant_id,
        kind: v.kind,
        steam_id64: v.steam_id64,
        concrete_folder_id: v.concrete_folder_id,
    }
}

/// The native V1 hash, with emulator state metadata folded in when
/// present.
pub fn aggregate_hash(variants: &[SnapshotVariant], files: &[SnapshotFile]) -> Result<String> {
    let base = build_snapshot_aggregate_hash(BuildSnapshotAggregateHashInput {
        variants: variants.iter().map(to_native_variant).collect(),
        files: files
            .iter()
            .map(|f| SnapshotAggregateHashFile {
                variant_id: f.variant_id.clone(),
                raw_path: f.raw_path.clone(),
                relative_path: f.relative_path.clone(),
                hash: f.hash.clone(),
                size_bytes: f.size_bytes as f64,
            })
            .collect(),
    })?;
    Ok(fold_state_metadata(base, files))
}

fn fold_state_metadata(base: String, files: &[SnapshotFile]) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct State<'a> {
        key: String,
        emulator_id: &'a str,
        core_id: Option<&'a str>,
        version: Option<&'a str>,
        host_platform: Option<&'a str>,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Payload<'a> {
        version: u32,
        base_hash: &'a str,
        states: Vec<State<'a>>,
    }
    let mut states: Vec<State> = files
        .iter()
        .filter_map(|f| {
            let m = f.state_metadata.as_ref()?;
            Some(State {
                key: f.file_key(),
                emulator_id: &m.emulator_id,
                core_id: m.core_id.as_deref(),
                version: m.version.as_deref(),
                host_platform: m.host_platform.as_deref(),
            })
        })
        .collect();
    if states.is_empty() {
        return base;
    }
    states.sort_by(|a, b| a.key.cmp(&b.key));
    sha256_hex(
        &serde_json::to_string(&Payload {
            version: 2,
            base_hash: &base,
            states,
        })
        .unwrap_or_default(),
    )
}

fn hash_cache_key(game: &GameId) -> String {
    game.level_key()
}

fn coverage_json(c: &Coverage) -> serde_json::Value {
    serde_json::json!({
        "candidateId": c.candidate_id,
        "ruleId": c.rule_id,
        "variantId": c.variant_id,
        "rawPath": c.raw_path,
        "relativePath": c.relative_path,
        "selectedRoot": c.selected_root,
        "authority": c.authority,
        "outcome": c.outcome,
        "enumeratedCompletely": c.enumerated_completely,
        "warningCodes": c.warning_codes,
    })
}

/// The emulator half of [`build`]: the provider's files, plus the custom
/// paths' files that are this game's saves, through the engine's local
/// snapshot.
#[allow(clippy::too_many_arguments)]
fn emulator_snapshot(
    provider: &dyn crate::emulator::Provider,
    record: &serde_json::Value,
    game: &GameId,
    variant: &SnapshotVariant,
    discovery: &crate::emulator::Discovery,
    custom: Option<LocalGameSnapshotWithHash>,
    ready: &[crate::model::CustomPath],
    extra_rules: &[crate::cloud_save::manifest::types::CloudSaveRule],
    hash_cache: Vec<LocalFileHashCacheEntry>,
    savedata_title_ids: Option<&[String]>,
) -> Result<LocalGameSnapshotWithHash> {
    use serde_json::json;
    let mut coverage: Vec<serde_json::Value> =
        discovery.coverage.iter().map(coverage_json).collect();
    if !extra_rules.is_empty() && custom.is_none() {
        for rule in extra_rules {
            coverage.push(json!({
                "candidateId": sha256_hex(&rule.raw_path),
                "ruleId": rule.rule_id,
                "rawPath": rule.raw_path,
                "selectedRoot": false,
                "authority": "exact",
                "outcome": "partial",
                "enumeratedCompletely": false,
                "warningCodes": ["custom-path-discovery-unavailable"],
            }));
        }
    }
    let provider_paths: HashSet<&str> = discovery
        .files
        .iter()
        .map(|f| f.absolute_path.as_str())
        .collect();
    let is_save = provider.is_game_save_file(record, savedata_title_ids);
    let mut files: Vec<serde_json::Value> = discovery
        .files
        .iter()
        .map(|f| {
            json!({
                "variantId": f.variant_id,
                "ruleId": f.rule_id,
                "rawPath": f.raw_path,
                "relativePath": f.relative_path,
                "absolutePath": f.absolute_path,
                "localBindings": {
                    "environmentId": f.environment_id,
                    "rootId": f.root_id,
                    "concreteUserSegment": f.concrete_user_segment.as_deref().unwrap_or("__default__"),
                    "concretePath": f.concrete_path,
                },
                "confidence": "exact",
                "provenance": f.provenance,
            })
        })
        .collect();
    // new Map([variant, ...custom variants]): the last value per id, the
    // first position.
    let mut variants: Vec<serde_json::Value> =
        vec![json!({ "variantId": variant.variant_id, "kind": variant.kind })];
    if let Some(custom) = &custom {
        for file in &custom.source_files {
            if !file.raw_path.starts_with("<custom>")
                || provider_paths.contains(file.absolute_path.as_str())
            {
                continue;
            }
            let Some(binding) = ready.iter().find(|b| b.raw_path == file.raw_path) else {
                continue;
            };
            let path = std::path::Path::new(&file.absolute_path);
            let eligible = is_save(path)
                || (binding.kind.as_deref() == Some("file")
                    && provider.is_extra_manual_file(record, path));
            if !eligible {
                continue;
            }
            files.push(json!({
                "variantId": file.variant_id,
                "ruleId": file.rule_id,
                "rawPath": file.raw_path,
                "relativePath": file.relative_path,
                "absolutePath": file.absolute_path,
                "localBindings": {
                    "environmentId": file.local_bindings.environment_id,
                    "rootId": file.local_bindings.root_id,
                    "prefixGenerationId": file.local_bindings.prefix_generation_id,
                    "concreteUserSegment": file.local_bindings.concrete_user_segment,
                    "concretePath": file.local_bindings.concrete_path,
                },
                "confidence": file.confidence,
                "provenance": file.provenance,
            }));
        }
        for v in &custom.variants {
            let value = json!({
                "variantId": v.variant_id,
                "kind": v.kind,
                "steamId64": v.steam_id64,
                "concreteFolderId": v.concrete_folder_id,
            });
            match variants
                .iter()
                .position(|e| e["variantId"] == json!(v.variant_id))
            {
                Some(index) => variants[index] = value,
                None => variants.push(value),
            }
        }
        for c in &custom.coverage {
            if c.raw_path
                .as_deref()
                .is_some_and(|r| r.starts_with("<custom>"))
            {
                coverage.push(json!({
                    "candidateId": c.candidate_id,
                    "ruleId": c.rule_id,
                    "variantId": c.variant_id,
                    "rawPath": c.raw_path,
                    "relativePath": c.relative_path,
                    "selectedRoot": c.selected_root,
                    "authority": c.authority,
                    "outcome": c.outcome,
                    "enumeratedCompletely": c.enumerated_completely,
                    "warningCodes": c.warning_codes,
                }));
            }
        }
    }
    let hash_cache = match custom {
        Some(c) => c.hash_cache,
        None => hash_cache,
    };
    let input = crate::restore_plan::native(json!({
        "gameId": { "shop": game.shop, "objectId": game.object_id },
        "ruleSourceRevision": discovery.revision,
        "discoveryEngineVersion": 4,
        "coverage": coverage,
        "variants": variants,
        "files": files,
        "hashCache": hash_cache,
    }))?;
    Ok(crate::block_on(
        crate::cloud_save::local_snapshot::build_local_game_snapshot(input),
    )?)
}

pub fn build(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
    bindings: Option<CustomPathBindings>,
    remote_files: &[SnapshotFile],
    savedata_title_ids: Option<&[String]>,
) -> Result<LocalSnapshot> {
    let path_context = &context.path_context;
    let hash_cache: Vec<LocalFileHashCacheEntry> = ctx
        .db
        .get_in(
            hydra_db::keys::CLOUD_SAVE_LOCAL_HASH_CACHE,
            &hash_cache_key(game),
        )
        .unwrap_or_default();
    let bindings = match bindings {
        Some(b) => b,
        None => custom_path_store::usable_bindings(ctx, game, context, None, remote_files, None)?,
    };
    let extra_rules: Vec<_> = bindings
        .ready
        .iter()
        .map(custom_path_store::to_rule)
        .collect();
    let mut custom_path_raw_paths: Vec<String> =
        bindings.ready.iter().map(|b| b.raw_path.clone()).collect();
    custom_path_raw_paths.sort();
    let recompilation_rules = crate::recompilation::save_rules(
        path_context,
        game_str(context.game.as_ref(), "executablePath"),
    );
    let pipeline_input =
        |hash_cache: Vec<LocalFileHashCacheEntry>| BuildLocalGameSnapshotPipelineInput {
            shop: game.shop.clone(),
            object_id: game.object_id.clone(),
            title: game_str(context.game.as_ref(), "title").map(str::to_string),
            remote_id: game_str(context.game.as_ref(), "remoteId").map(str::to_string),
            user_data_path: ctx.user_data.to_string_lossy().into_owned(),
            source_url: None,
            platform: path_context.platform.clone(),
            home_dir: path_context.home_dir.clone(),
            documents_dir: path_context.documents_dir.clone(),
            app_data_dir: path_context.app_data_dir.clone(),
            executable_path: path_context.executable_path.clone(),
            wine_prefix_path: path_context.wine_prefix_path.clone(),
            steam_path: path_context.steam_path.clone(),
            environment_id: context.environment_id.clone(),
            hash_cache,
            extra_rules: Some(extra_rules.clone()),
            recompilation_rules: recompilation_rules.clone(),
        };
    let emulator = crate::emulator::provider_for(context.game.as_ref());
    let mut state_metadata: HashMap<String, StateMetadata> = HashMap::new();
    let native = match (emulator, context.game.as_ref()) {
        (Some(provider), Some(record)) => {
            // The caller's savedata title ids, else the provider's.
            let savedata_title_ids = match savedata_title_ids {
                Some(ids) => Some(ids.to_vec()),
                None => crate::emulator_disc_identity::savedata_title_ids(record),
            };
            let (variant, discovery) = crate::emulator::discover(
                provider.as_ref(),
                record,
                &context.environment_id,
                remote_files,
                savedata_title_ids.as_deref(),
            );
            for file in &discovery.files {
                let metadata = file.state_metadata.clone().or_else(|| {
                    crate::emulator::parse_rpcs3_savestate_raw_path(&file.raw_path).map(|_| {
                        StateMetadata {
                            emulator_id: "rpcs3".into(),
                            core_id: None,
                            version: None,
                            host_platform: None,
                        }
                    })
                });
                if let Some(metadata) = metadata {
                    state_metadata.insert(
                        file_key(&file.variant_id, &file.raw_path, &file.relative_path),
                        metadata,
                    );
                }
            }
            let custom = if extra_rules.is_empty() {
                None
            } else {
                crate::block_on(build_local_game_snapshot_pipeline(pipeline_input(
                    hash_cache.clone(),
                )))
                .ok()
            };
            emulator_snapshot(
                provider.as_ref(),
                record,
                game,
                &variant,
                &discovery,
                custom,
                &bindings.ready,
                &extra_rules,
                hash_cache,
                savedata_title_ids.as_deref(),
            )?
        }
        _ => crate::block_on(build_local_game_snapshot_pipeline(pipeline_input(
            hash_cache,
        )))?,
    };

    let key = hash_cache_key(game);
    if native.hash_cache.is_empty() {
        ctx.db
            .delete_in(hydra_db::keys::CLOUD_SAVE_LOCAL_HASH_CACHE, &key)?;
    } else {
        ctx.db.put_in(
            hydra_db::keys::CLOUD_SAVE_LOCAL_HASH_CACHE,
            &key,
            &native.hash_cache,
        )?;
    }

    let variants: Vec<SnapshotVariant> = native
        .variants
        .into_iter()
        .map(from_native_variant)
        .collect();
    let files: Vec<SnapshotFile> = native
        .files
        .into_iter()
        .map(|f| SnapshotFile {
            variant_id: f.variant_id,
            raw_path: f.raw_path,
            relative_path: f.relative_path,
            hash: f.hash,
            size_bytes: f.size_bytes as u64,
            last_modified_at: f.last_modified_at,
            state_metadata: None,
        })
        .map(|mut f| {
            f.state_metadata = state_metadata.get(&f.file_key()).cloned();
            f
        })
        .collect();
    let source_files: Vec<SourceFile> = native
        .source_files
        .into_iter()
        .map(|f| SourceFile {
            variant_id: f.variant_id,
            rule_id: f.rule_id,
            raw_path: f.raw_path,
            relative_path: f.relative_path,
            absolute_path: f.absolute_path,
            hash: f.hash,
            size_bytes: f.size_bytes as u64,
            last_modified_at: f.last_modified_at,
            local_bindings: f.local_bindings.into(),
            confidence: f.confidence,
            provenance: f.provenance,
            state_metadata: None,
        })
        .map(|mut f| {
            f.state_metadata = state_metadata.get(&f.file_key()).cloned();
            f
        })
        .collect();
    let coverage = native
        .coverage
        .into_iter()
        .map(|c| Coverage {
            candidate_id: c.candidate_id,
            rule_id: c.rule_id,
            variant_id: c.variant_id,
            raw_path: c.raw_path,
            relative_path: c.relative_path,
            selected_root: c.selected_root,
            authority: c.authority,
            outcome: c.outcome,
            enumerated_completely: c.enumerated_completely,
            warning_codes: c.warning_codes,
        })
        .collect();
    let aggregate_hash = aggregate_hash(&variants, &files)?;
    Ok(LocalSnapshot {
        game_id: game.clone(),
        manifest_key: native.manifest_key,
        rule_source_revision: native.rule_source_revision,
        discovery_engine_version: native.discovery_engine_version,
        coverage,
        variants,
        files,
        source_files,
        aggregate_hash,
        environment_id: context.environment_id.clone(),
        path_context: path_context.clone(),
        custom_path_raw_paths,
    })
}
