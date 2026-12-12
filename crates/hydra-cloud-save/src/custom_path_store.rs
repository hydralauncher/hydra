//! The custom save locations a user registered for a game
//! (`cloud-save-custom-paths` sublevel), their binding state, overlaps and
//! the ones inside the install folder, resolved against this machine.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cloud_save::custom_path_overlap::{
    check_cloud_save_custom_path_overlap, CheckCloudSaveCustomPathOverlapInput,
    CheckCloudSaveCustomPathOverlapResult,
};
use crate::cloud_save::manifest::types::{CloudSaveRule, CloudSaveRuleCondition};
use crate::context::{GameContext, PathContext};
use crate::ctx::Ctx;
use crate::custom_path::{self, CustomPathContext};
use crate::error::{Error, Result};
use crate::model::{CustomPath, CustomPathBindings, GameId, SnapshotFile, UnresolvedCustomPath};
use crate::util::sha256_hex;

const SUBLEVEL: &str = hydra_db::keys::CLOUD_SAVE_CUSTOM_PATHS;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCustomPath {
    pub raw_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// The stored entries that are valid, normalized.
pub fn normalize_entries(value: Option<&Value>) -> Vec<StoredCustomPath> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    let allowed = [
        "rawPath",
        "syncState",
        "tracking",
        "storeUserId",
        "localPath",
        "kind",
    ];
    let valid: Vec<&serde_json::Map<String, Value>> = items
        .iter()
        .filter_map(Value::as_object)
        .filter(|r| {
            let s = |k: &str| r.get(k);
            s("rawPath")
                .and_then(Value::as_str)
                .is_some_and(|p| p.starts_with("<custom>"))
                && s("syncState")
                    .is_none_or(|v| matches!(v.as_str(), Some("pending" | "confirmed")))
                && s("tracking").is_none_or(|v| matches!(v.as_str(), Some("tracked" | "ignored")))
                && s("storeUserId").is_none_or(Value::is_string)
                && s("localPath").is_none_or(Value::is_string)
                && s("kind").is_none_or(|v| matches!(v.as_str(), Some("file" | "dir")))
                && r.keys().all(|k| allowed.contains(&k.as_str()))
        })
        .collect();
    let text = |r: &serde_json::Map<String, Value>, k: &str| {
        r.get(k).and_then(Value::as_str).map(str::to_string)
    };
    let ignored: HashSet<String> = valid
        .iter()
        .filter(|r| text(r, "tracking").as_deref() == Some("ignored"))
        .filter_map(|r| text(r, "rawPath"))
        .collect();
    let mut by_raw: BTreeMap<String, StoredCustomPath> = BTreeMap::new();
    for r in valid {
        let raw = text(r, "rawPath").unwrap_or_default();
        if ignored.contains(&raw) {
            continue;
        }
        let existing = by_raw.get(&raw).cloned();
        let sync_state = if text(r, "tracking").as_deref() == Some("tracked") {
            "confirmed".to_string()
        } else {
            text(r, "syncState")
                .or(existing.as_ref().and_then(|e| e.sync_state.clone()))
                .unwrap_or_else(|| "confirmed".into())
        };
        by_raw.insert(
            raw.clone(),
            StoredCustomPath {
                raw_path: raw,
                sync_state: Some(sync_state),
                store_user_id: text(r, "storeUserId")
                    .or(existing.as_ref().and_then(|e| e.store_user_id.clone())),
                local_path: text(r, "localPath")
                    .or(existing.as_ref().and_then(|e| e.local_path.clone())),
                kind: text(r, "kind").or(existing.as_ref().and_then(|e| e.kind.clone())),
            },
        );
    }
    by_raw.into_values().collect()
}

pub fn track_entries(
    entries: Vec<StoredCustomPath>,
    tracked: &[CustomPath],
    sync_state: &str,
) -> Vec<StoredCustomPath> {
    let mut by_raw: Vec<StoredCustomPath> = entries;
    for t in tracked {
        let existing = by_raw.iter().position(|e| e.raw_path == t.raw_path);
        let previous = existing.map(|i| by_raw[i].clone());
        let entry = StoredCustomPath {
            raw_path: t.raw_path.clone(),
            sync_state: Some(sync_state.to_string()),
            store_user_id: t
                .store_user_id
                .clone()
                .or(previous.as_ref().and_then(|e| e.store_user_id.clone())),
            local_path: Some(t.path.clone())
                .or(previous.as_ref().and_then(|e| e.local_path.clone())),
            kind: t
                .kind
                .clone()
                .or(previous.as_ref().and_then(|e| e.kind.clone())),
        };
        match existing {
            Some(i) => by_raw[i] = entry,
            None => by_raw.push(entry),
        }
    }
    by_raw
}

pub fn reconcile_entries(
    entries: Vec<StoredCustomPath>,
    remote: &HashSet<String>,
) -> Vec<StoredCustomPath> {
    entries
        .into_iter()
        .filter_map(|mut entry| {
            if remote.contains(&entry.raw_path) {
                entry.sync_state = Some("confirmed".into());
                Some(entry)
            } else if entry.sync_state.as_deref() == Some("pending") {
                Some(entry)
            } else {
                None
            }
        })
        .collect()
}

fn classify(error: &Error) -> (&'static str, &'static str) {
    match error.message.as_str() {
        "cloud_save_custom_path_wine_prefix_unavailable" => {
            ("recoverable", "wine-prefix-unavailable")
        }
        "cloud_save_custom_path_wine_profile_unavailable" => {
            ("recoverable", "wine-profile-unavailable")
        }
        "cloud_save_custom_path_token_unavailable" => ("recoverable", "environment-unavailable"),
        "cloud_save_custom_path_store_user_unavailable"
        | "cloud_save_custom_path_store_user_ambiguous" => {
            ("recoverable", "account-selection-required")
        }
        "cloud_save_custom_path_legacy" => ("needs-confirmation", "legacy"),
        "cloud_save_custom_path_foreign_platform" | "cloud_save_custom_path_non_portable" => {
            ("needs-confirmation", "foreign-platform")
        }
        _ => ("invalid", "invalid"),
    }
}

/// A local path learned for an entry that had none yet.
struct Migration {
    raw_path: String,
    local_path: String,
    store_user_id: Option<String>,
}

fn resolve_stored(stored: &StoredCustomPath, context: &CustomPathContext) -> Result<CustomPath> {
    if stored.local_path.is_none()
        && stored.raw_path.contains("<storeUserId>")
        && stored.store_user_id.is_none()
        && context.store_user_ids.len() != 1
    {
        return Err(Error::new("cloud_save_custom_path_store_user_ambiguous"));
    }
    let binding_context = CustomPathContext {
        preferred_store_user_id: stored.store_user_id.clone().or_else(|| {
            stored
                .raw_path
                .contains("<storeUserId>")
                .then(|| context.store_user_ids.first().cloned())
                .flatten()
        }),
        ..context.clone()
    };
    match &stored.local_path {
        Some(local) => custom_path::bind_to_local_path(&stored.raw_path, local, &binding_context),
        None => custom_path::decode(&stored.raw_path, &binding_context),
    }
}

fn resolve_bindings(
    entries: &[StoredCustomPath],
    context: &CustomPathContext,
) -> (CustomPathBindings, Vec<Migration>) {
    let mut bindings = CustomPathBindings::default();
    let mut migrations = Vec::new();
    for stored in entries {
        match resolve_stored(stored, context) {
            Ok(mut custom) => {
                if stored.store_user_id.is_some() {
                    custom.store_user_id = stored.store_user_id.clone();
                }
                if stored.kind.is_some() {
                    custom.kind = stored.kind.clone();
                }
                if stored.local_path.is_none() {
                    migrations.push(Migration {
                        raw_path: stored.raw_path.clone(),
                        local_path: custom.path.clone(),
                        store_user_id: custom.store_user_id.clone(),
                    });
                }
                bindings.ready.push(custom);
            }
            Err(error) => {
                let (state, reason) = classify(&error);
                bindings.unresolved.push(UnresolvedCustomPath {
                    raw_path: stored.raw_path.clone(),
                    path_hint: stored
                        .local_path
                        .clone()
                        .or_else(|| custom_path::legacy_path_hint(&stored.raw_path)),
                    kind: stored.kind.clone(),
                    state: state.into(),
                    reason: reason.into(),
                    registered: true,
                });
            }
        }
    }
    (bindings, migrations)
}

fn apply_migrations(
    entries: Vec<StoredCustomPath>,
    migrations: &[Migration],
) -> Vec<StoredCustomPath> {
    let by_raw: HashMap<&str, &Migration> = migrations
        .iter()
        .map(|m| (m.raw_path.as_str(), m))
        .collect();
    entries
        .into_iter()
        .map(|mut entry| {
            if let Some(m) = by_raw.get(entry.raw_path.as_str()) {
                if entry.local_path.is_none() {
                    entry.local_path = Some(m.local_path.clone());
                    entry.store_user_id = entry.store_user_id.or(m.store_user_id.clone());
                }
            }
            entry
        })
        .collect()
}

/// Serializes mutations of one game's entries.
fn store_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn storage_key_for(ctx: &Ctx, game: &GameId) -> Result<String> {
    Ok(custom_path::storage_key(
        &ctx.user_id()?,
        &game.shop,
        &game.object_id,
    ))
}

fn read_entries(ctx: &Ctx, key: &str) -> Vec<StoredCustomPath> {
    normalize_entries(ctx.db.get_in::<Value>(SUBLEVEL, key).as_ref())
}

fn write_entries(ctx: &Ctx, key: &str, entries: &[StoredCustomPath]) -> Result<()> {
    let value = serde_json::to_value(entries).unwrap_or(Value::Null);
    let normalized = normalize_entries(Some(&value));
    if normalized.is_empty() {
        ctx.db.delete_in(SUBLEVEL, key)?;
    } else {
        ctx.db.put_in(SUBLEVEL, key, &normalized)?;
    }
    Ok(())
}

fn mutate(
    ctx: &Ctx,
    game: &GameId,
    f: impl FnOnce(Vec<StoredCustomPath>) -> Result<Vec<StoredCustomPath>>,
) -> Result<()> {
    let key = storage_key_for(ctx, game)?;
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    let entries = read_entries(ctx, &key);
    write_entries(ctx, &key, &f(entries)?)
}

/// Runs `operation` with the current bindings while holding the store;
/// `remove` drops one entry.
pub fn with_store_mutation<T>(
    ctx: &Ctx,
    game: &GameId,
    context: &CustomPathContext,
    operation: impl FnOnce(&str, &CustomPathBindings, &mut dyn FnMut(&str) -> Result<()>) -> Result<T>,
) -> Result<T> {
    let key = storage_key_for(ctx, game)?;
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = read_entries(ctx, &key);
    let (bindings, migrations) = resolve_bindings(&entries, context);
    if !migrations.is_empty() {
        entries = apply_migrations(entries, &migrations);
        write_entries(ctx, &key, &entries)?;
    }
    let key_for_remove = key.clone();
    let mut remove = |raw_path: &str| -> Result<()> {
        entries.retain(|e| e.raw_path != raw_path);
        write_entries(ctx, &key_for_remove, &entries)
    };
    operation(&key, &bindings, &mut remove)
}

pub fn bindings(
    ctx: &Ctx,
    game: &GameId,
    context: &CustomPathContext,
) -> Result<CustomPathBindings> {
    let key = storage_key_for(ctx, game)?;
    let entries = read_entries(ctx, &key);
    let (bindings, migrations) = resolve_bindings(&entries, context);
    if !migrations.is_empty() {
        let _ = mutate(ctx, game, |current| {
            Ok(apply_migrations(current, &migrations))
        });
    }
    Ok(bindings)
}

/// -> (bindings, pending raw paths)
pub fn tracking_state(
    ctx: &Ctx,
    game: &GameId,
    context: &CustomPathContext,
) -> Result<(CustomPathBindings, Vec<String>)> {
    let key = storage_key_for(ctx, game)?;
    let entries = read_entries(ctx, &key);
    let (bindings, migrations) = resolve_bindings(&entries, context);
    if !migrations.is_empty() {
        let _ = mutate(ctx, game, |current| {
            Ok(apply_migrations(current, &migrations))
        });
    }
    let pending = entries
        .iter()
        .filter(|e| e.sync_state.as_deref() == Some("pending"))
        .map(|e| e.raw_path.clone())
        .collect();
    Ok((bindings, pending))
}

/// Reconciles with the remote snapshot -> (bindings, pending raw paths)
pub fn reconcile_with_remote(
    ctx: &Ctx,
    game: &GameId,
    remote_raw_paths: &[String],
    context: &CustomPathContext,
) -> Result<(CustomPathBindings, Vec<String>)> {
    let key = storage_key_for(ctx, game)?;
    let remote: HashSet<String> = remote_raw_paths.iter().cloned().collect();
    let _guard = store_lock().lock().unwrap_or_else(|e| e.into_inner());
    let entries = read_entries(ctx, &key);
    let reconciled = reconcile_entries(entries, &remote);
    let (bindings, migrations) = resolve_bindings(&reconciled, context);
    write_entries(ctx, &key, &apply_migrations(reconciled, &migrations))?;
    let pending = bindings
        .ready
        .iter()
        .map(|b| b.raw_path.clone())
        .filter(|raw| !remote.contains(raw))
        .collect();
    Ok((bindings, pending))
}

pub fn register(
    ctx: &Ctx,
    game: &GameId,
    paths: &[CustomPath],
    sync_state: &str,
    assert_current: Option<&dyn Fn(&CustomPathBindings) -> Result<()>>,
    context: &CustomPathContext,
) -> Result<()> {
    mutate(ctx, game, |entries| {
        if let Some(check) = assert_current {
            let (bindings, _) = resolve_bindings(&entries, context);
            check(&bindings)?;
        }
        Ok(track_entries(entries, paths, sync_state))
    })
}

pub fn remove(ctx: &Ctx, game: &GameId, raw_path: &str) -> Result<()> {
    mutate(ctx, game, |entries| {
        Ok(entries
            .into_iter()
            .filter(|e| e.raw_path != raw_path)
            .collect())
    })
}

pub fn is_registered(ctx: &Ctx, game: &GameId, raw_path: &str) -> Result<bool> {
    let key = storage_key_for(ctx, game)?;
    Ok(read_entries(ctx, &key)
        .iter()
        .any(|e| e.raw_path == raw_path))
}

pub fn confirm(ctx: &Ctx, game: &GameId, remote_raw_paths: &[String]) -> Result<()> {
    let remote: HashSet<&String> = remote_raw_paths.iter().collect();
    mutate(ctx, game, |entries| {
        Ok(entries
            .into_iter()
            .map(|mut e| {
                if remote.contains(&e.raw_path) {
                    e.sync_state = Some("confirmed".into());
                }
                e
            })
            .collect())
    })
}

pub fn to_rule(custom: &CustomPath) -> CloudSaveRule {
    CloudSaveRule {
        rule_id: format!("custom-{}", sha256_hex(&custom.raw_path)),
        kind: custom.kind.clone().unwrap_or_else(|| "dir".into()),
        raw_path: custom.raw_path.clone(),
        source: "custom".into(),
        tags: vec!["save".into()],
        when: vec![CloudSaveRuleCondition {
            os: Some(custom.platform.clone()),
            store: None,
        }],
        preferred_path: Some(custom.path.clone()),
    }
}

/// The manifest's rules for the game (a recompilation port's own rules,
/// [`crate::recompilation::save_rules`]).
pub fn approved_rules(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
) -> Result<Vec<CloudSaveRule>> {
    use crate::cloud_save::manifest::{get_save_rules_for_game, GetSaveRulesForGameInput};
    let rules = crate::block_on(get_save_rules_for_game(GetSaveRulesForGameInput {
        shop: game.shop.clone(),
        object_id: game.object_id.clone(),
        title: crate::ctx::game_str(context.game.as_ref(), "title").map(str::to_string),
        remote_id: crate::ctx::game_str(context.game.as_ref(), "remoteId").map(str::to_string),
        user_data_path: ctx.user_data.to_string_lossy().into_owned(),
        source_url: None,
        recompilation_rules: crate::recompilation::save_rules(
            &context.path_context,
            crate::ctx::game_str(context.game.as_ref(), "executablePath"),
        ),
    }))?;
    Ok(rules.rules)
}

fn check_overlap(
    game: &GameId,
    selected_path: &str,
    path_context: &PathContext,
    approved: &[CloudSaveRule],
    custom_paths: &[CustomPath],
    current_raw_path: Option<&str>,
    remote_relative_paths: Vec<String>,
) -> Result<CheckCloudSaveCustomPathOverlapResult> {
    let mut rules = approved.to_vec();
    rules.extend(
        custom_paths
            .iter()
            .filter(|c| Some(c.raw_path.as_str()) != current_raw_path)
            .map(to_rule),
    );
    Ok(check_cloud_save_custom_path_overlap(
        CheckCloudSaveCustomPathOverlapInput {
            shop: game.shop.clone(),
            object_id: game.object_id.clone(),
            platform: path_context.platform.clone(),
            home_dir: path_context.home_dir.clone(),
            documents_dir: path_context.documents_dir.clone(),
            app_data_dir: path_context.app_data_dir.clone(),
            executable_path: path_context.executable_path.clone(),
            wine_prefix_path: path_context.wine_prefix_path.clone(),
            steam_path: path_context.steam_path.clone(),
            rules,
            selected_path: selected_path.to_string(),
            remote_relative_paths,
        },
    )?)
}

pub fn overlap_error_code(reason: Option<&str>) -> &'static str {
    match reason {
        Some("custom-location-overlap") => "cloud_save_custom_path_custom_location_overlap",
        Some("remote-target-mapped") => "cloud_save_custom_path_remote_target_overlap",
        _ => "cloud_save_custom_path_mapped_location_overlap",
    }
}

pub fn assert_no_overlap(
    ctx: &Ctx,
    game: &GameId,
    selected_path: &str,
    context: &GameContext,
    current_raw_path: Option<&str>,
    remote_relative_paths: Vec<String>,
) -> Result<()> {
    let bindings = bindings(
        ctx,
        game,
        &custom_path::context_from_path_context(&context.path_context),
    )?;
    let approved = approved_rules(ctx, game, context)?;
    let result = check_overlap(
        game,
        selected_path,
        &context.path_context,
        &approved,
        &bindings.ready,
        current_raw_path,
        remote_relative_paths,
    )?;
    if result.has_overlap {
        return Err(Error::new(overlap_error_code(result.reason.as_deref())));
    }
    Ok(())
}

pub fn register_without_overlap(
    ctx: &Ctx,
    game: &GameId,
    custom: &CustomPath,
    context: &GameContext,
    current_raw_path: Option<&str>,
    remote_relative_paths: Vec<String>,
    sync_state: &str,
) -> Result<()> {
    let approved = approved_rules(ctx, game, context)?;
    let custom_context = custom_path::context_from_path_context(&context.path_context);
    let check = |bindings: &CustomPathBindings| -> Result<()> {
        let result = check_overlap(
            game,
            &custom.path,
            &context.path_context,
            &approved,
            &bindings.ready,
            current_raw_path,
            remote_relative_paths.clone(),
        )?;
        if result.has_overlap {
            return Err(Error::new(overlap_error_code(result.reason.as_deref())));
        }
        Ok(())
    };
    register(
        ctx,
        game,
        std::slice::from_ref(custom),
        sync_state,
        Some(&check),
        &custom_context,
    )
}

/// Ready bindings that overlap a manifest location or another custom
/// location become unresolved.
pub fn usable_bindings(
    ctx: &Ctx,
    game: &GameId,
    context: &GameContext,
    approved: Option<&[CloudSaveRule]>,
    remote_files: &[SnapshotFile],
    supplied: Option<CustomPathBindings>,
) -> Result<CustomPathBindings> {
    let bindings = match supplied {
        Some(b) => b,
        None => bindings(
            ctx,
            game,
            &custom_path::context_from_path_context(&context.path_context),
        )?,
    };
    if bindings.ready.is_empty() {
        return Ok(bindings);
    }
    let owned;
    let approved = match approved {
        Some(rules) => rules,
        None => {
            owned = approved_rules(ctx, game, context)?;
            &owned
        }
    };
    let mut remote_by_raw: HashMap<&str, Vec<String>> = HashMap::new();
    for file in remote_files {
        remote_by_raw
            .entry(file.raw_path.as_str())
            .or_default()
            .push(file.relative_path.clone());
    }
    let mut ready = Vec::new();
    let mut unresolved = bindings.unresolved.clone();
    for binding in &bindings.ready {
        let result = check_overlap(
            game,
            &binding.path,
            &context.path_context,
            approved,
            &bindings.ready,
            Some(&binding.raw_path),
            remote_by_raw
                .get(binding.raw_path.as_str())
                .cloned()
                .unwrap_or_default(),
        )?;
        if !result.has_overlap {
            ready.push(binding.clone());
            continue;
        }
        unresolved.push(UnresolvedCustomPath {
            raw_path: binding.raw_path.clone(),
            path_hint: Some(binding.path.clone()),
            kind: None,
            state: "needs-confirmation".into(),
            reason: if result.reason.as_deref() == Some("custom-location-overlap") {
                "custom-location-overlap".into()
            } else {
                "mapped-location-overlap".into()
            },
            registered: true,
        });
    }
    Ok(CustomPathBindings { ready, unresolved })
}

fn normalize_for_comparison(value: &str, platform: &str) -> String {
    let separator = if platform == "windows" { '\\' } else { '/' };
    let replaced = if platform == "windows" {
        value.replace('/', "\\")
    } else {
        value.to_string()
    };
    let mut parts: Vec<&str> = Vec::new();
    let absolute_prefix: String;
    let rest: &str;
    if platform == "windows" && replaced.len() >= 2 && replaced.as_bytes()[1] == b':' {
        absolute_prefix = replaced[..2].to_string();
        rest = &replaced[2..];
    } else {
        absolute_prefix = String::new();
        rest = &replaced;
    }
    for part in rest.split(separator) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    let joined = format!(
        "{absolute_prefix}{separator}{}",
        parts.join(&separator.to_string())
    );
    if platform == "windows" {
        joined.to_lowercase()
    } else {
        joined
    }
}

pub fn is_within_root(candidate: &str, root: &str, platform: &str) -> bool {
    let candidate = normalize_for_comparison(candidate, platform);
    let root = normalize_for_comparison(root, platform);
    let separator = if platform == "windows" { "\\" } else { "/" };
    candidate == root
        || candidate.starts_with(&format!("{}{separator}", root.trim_end_matches(separator)))
}

fn is_absolute_for(path: &str, platform: &str) -> bool {
    if platform == "windows" {
        let b = path.as_bytes();
        (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && (b[2] == b'/' || b[2] == b'\\'))
            || path.starts_with("\\\\")
            || path.starts_with('/')
            || path.starts_with('\\')
    } else {
        path.starts_with('/')
    }
}

/// Files found by the manifest rules, outside every custom location.
pub fn deletable_source_files<'a>(
    sources: &'a [crate::snapshot::SourceFile],
    bindings: &CustomPathBindings,
    platform: &str,
) -> Vec<&'a crate::snapshot::SourceFile> {
    let custom_raw: HashSet<&String> = bindings
        .ready
        .iter()
        .map(|b| &b.raw_path)
        .chain(bindings.unresolved.iter().map(|u| &u.raw_path))
        .collect();
    let roots: Vec<&str> = bindings
        .ready
        .iter()
        .map(|b| b.path.as_str())
        .chain(
            bindings
                .unresolved
                .iter()
                .filter_map(|u| u.path_hint.as_deref())
                .filter(|hint| is_absolute_for(hint, platform)),
        )
        .collect();
    sources
        .iter()
        .filter(|f| {
            !custom_raw.contains(&f.raw_path)
                && !roots
                    .iter()
                    .any(|root| is_within_root(&f.absolute_path, root, platform))
        })
        .collect()
}

pub fn can_delete_installation_owned(trigger: crate::model::SyncTrigger) -> bool {
    trigger == crate::model::SyncTrigger::PostExit
}

/// Custom locations inside the game's install folder (or Wine prefix),
/// whose files a reinstall removes.
pub fn installation_owned_raw_paths(
    bindings: &CustomPathBindings,
    path_context: &PathContext,
) -> HashSet<String> {
    let canonical = |v: &str| crate::paths::realpath(v).unwrap_or_else(|| crate::paths::resolve(v));
    let mut roots = Vec::new();
    if let Some(exe) = &path_context.executable_path {
        roots.push(
            crate::game_root::find_game_root_from_exe(exe)
                .unwrap_or_else(|| crate::paths::dirname(exe)),
        );
    }
    if let Some(prefix) = &path_context.wine_prefix_path {
        roots.push(prefix.clone());
    }
    if roots.is_empty() {
        return HashSet::new();
    }
    let roots: Vec<String> = roots.iter().map(|r| canonical(r)).collect();
    bindings
        .ready
        .iter()
        .filter(|c| {
            let path = canonical(&c.path);
            roots
                .iter()
                .any(|root| is_within_root(&path, root, &path_context.platform))
        })
        .map(|c| c.raw_path.clone())
        .collect()
}
