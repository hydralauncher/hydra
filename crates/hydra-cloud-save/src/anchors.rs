//! The last snapshot this environment agreed with (the merge base), per
//! user, game and environment, in the `cloud-save-sync-anchors` sublevel.

use std::collections::HashSet;

use serde_json::Value;

use crate::contract::{is_date, is_hash, parse_date_ms};
use crate::ctx::Ctx;
use crate::error::{fail, Result};
use crate::model::{FileIdentity, GameId, SyncAnchor};

const SUBLEVEL: &str = hydra_db::keys::CLOUD_SAVE_SYNC_ANCHORS;

fn is_valid(anchor: &SyncAnchor, environment_id: &str) -> bool {
    if anchor.schema_version != 4
        || anchor.environment_id.is_empty()
        || anchor.environment_id != environment_id
        || anchor.base_snapshot_id.is_empty()
        || anchor.base_version < 1
        || anchor.base_version > 9_007_199_254_740_991
        || !is_hash(&anchor.base_aggregate_hash)
        || !is_date(&anchor.updated_at)
    {
        return false;
    }
    let mut ids = HashSet::new();
    for entry in &anchor.entries {
        let id = entry.file_key();
        if !is_hash(&entry.variant_id)
            || entry.raw_path.is_empty()
            || entry.relative_path.is_empty()
            || !ids.insert(id)
            || !is_hash(&entry.hash)
        {
            return false;
        }
    }
    let mut cloud_ids = HashSet::new();
    if anchor
        .cloud_entries
        .iter()
        .any(|entry| !cloud_ids.insert(entry.file_key()) || !is_hash(&entry.hash))
    {
        return false;
    }
    anchor
        .unresolved_remote_entry_ids
        .iter()
        .all(|id| ids.contains(id))
}

fn legacy_key(user_id: &str, game: &GameId) -> String {
    serde_json::to_string(&[user_id, &game.shop, &game.object_id]).unwrap_or_default()
}

fn environment_key(user_id: &str, game: &GameId, environment_id: &str) -> String {
    serde_json::to_string(&[
        user_id,
        &game.shop,
        &game.object_id,
        "environment",
        environment_id,
    ])
    .unwrap_or_default()
}

pub fn is_key_for_game(key: &str, user_id: &str, game: &GameId) -> bool {
    let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(key) else {
        return false;
    };
    if parts.first().and_then(Value::as_str) != Some(user_id)
        || parts.get(1).and_then(Value::as_str) != Some(game.shop.as_str())
        || parts.get(2).and_then(Value::as_str) != Some(game.object_id.as_str())
    {
        return false;
    }
    parts.len() == 3
        || (parts.len() == 5 && parts[3].as_str() == Some("environment") && parts[4].is_string())
}

pub fn environment_from_key(key: &str, user_id: &str, game: &GameId) -> Option<String> {
    let Ok(Value::Array(parts)) = serde_json::from_str::<Value>(key) else {
        return None;
    };
    if parts.len() != 5
        || parts[0].as_str() != Some(user_id)
        || parts[1].as_str() != Some(game.shop.as_str())
        || parts[2].as_str() != Some(game.object_id.as_str())
        || parts[3].as_str() != Some("environment")
    {
        return None;
    }
    parts[4].as_str().map(str::to_string)
}

/// Raw entries: values that don't parse as an anchor read as `None`.
fn all_entries(ctx: &Ctx) -> Vec<(String, Option<SyncAnchor>)> {
    ctx.db
        .entries::<Value>(SUBLEVEL)
        .unwrap_or_default()
        .into_iter()
        .map(|(key, value)| (key, serde_json::from_value::<SyncAnchor>(value).ok()))
        .collect()
}

pub fn for_environment(
    ctx: &Ctx,
    game: &GameId,
    environment_id: &str,
) -> Result<Option<SyncAnchor>> {
    let key = environment_key(&ctx.user_id()?, game, environment_id);
    let raw: Option<Value> = ctx.db.get_in(SUBLEVEL, &key);
    let anchor = raw
        .as_ref()
        .and_then(|v| serde_json::from_value::<SyncAnchor>(v.clone()).ok());
    match anchor {
        Some(anchor) if is_valid(&anchor, environment_id) => Ok(Some(anchor)),
        _ => {
            if raw.is_some() {
                let _ = ctx.db.delete_in(SUBLEVEL, &key);
            }
            Ok(None)
        }
    }
}

pub fn for_snapshot(ctx: &Ctx, game: &GameId, snapshot_id: &str) -> Result<Option<SyncAnchor>> {
    let user_id = ctx.user_id()?;
    let mut matched: Option<SyncAnchor> = None;
    for (key, anchor) in all_entries(ctx) {
        let (Some(environment), Some(anchor)) =
            (environment_from_key(&key, &user_id, game), anchor)
        else {
            continue;
        };
        if is_valid(&anchor, &environment)
            && anchor.base_snapshot_id == snapshot_id
            && matched
                .as_ref()
                .is_none_or(|m| parse_date_ms(&anchor.updated_at) > parse_date_ms(&m.updated_at))
        {
            matched = Some(anchor);
        }
    }
    Ok(matched)
}

pub fn get(
    ctx: &Ctx,
    game: &GameId,
    environment_id: &str,
    allow_environment_fallback: bool,
) -> Result<Option<SyncAnchor>> {
    if let Some(anchor) = for_environment(ctx, game, environment_id)? {
        return Ok(Some(anchor));
    }
    let user_id = ctx.user_id()?;
    let _ = ctx.db.delete_in(SUBLEVEL, &legacy_key(&user_id, game));
    if !allow_environment_fallback {
        return Ok(None);
    }
    let mut latest: Option<(i64, SyncAnchor)> = None;
    for (key, anchor) in all_entries(ctx) {
        let (Some(environment), Some(anchor)) =
            (environment_from_key(&key, &user_id, game), anchor)
        else {
            continue;
        };
        if !is_valid(&anchor, &environment) {
            continue;
        }
        let updated = parse_date_ms(&anchor.updated_at).unwrap_or(i64::MIN);
        if latest.as_ref().is_none_or(|(at, _)| updated > *at) {
            latest = Some((updated, anchor));
        }
    }
    Ok(latest.map(|(_, a)| a))
}

pub fn save(ctx: &Ctx, game: &GameId, environment_id: &str, anchor: SyncAnchor) -> Result<()> {
    if anchor.schema_version != 4 || anchor.environment_id != environment_id {
        return fail("Invalid Cloud Save V4 sync anchor");
    }
    let mut anchor = anchor;
    anchor.entries.sort_by_key(|e| e.file_key());
    if anchor
        .entries
        .windows(2)
        .any(|pair| pair[0].file_key() == pair[1].file_key())
    {
        return fail("Duplicate file identity in Cloud Save V4 sync anchor");
    }
    let mut unresolved: Vec<String> = anchor
        .unresolved_remote_entry_ids
        .iter()
        .cloned()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    unresolved.sort();
    anchor.unresolved_remote_entry_ids = unresolved;
    if !is_valid(&anchor, environment_id) {
        return fail("Invalid Cloud Save V4 sync anchor");
    }
    let user_id = ctx.user_id()?;
    ctx.db.put_in(
        SUBLEVEL,
        &environment_key(&user_id, game, environment_id),
        &anchor,
    )?;
    let _ = ctx.db.delete_in(SUBLEVEL, &legacy_key(&user_id, game));
    Ok(())
}

pub fn clear(ctx: &Ctx, game: &GameId) -> Result<()> {
    let user_id = ctx.user_id()?;
    for (key, _) in all_entries(ctx) {
        if is_key_for_game(&key, &user_id, game) {
            ctx.db.delete_in(SUBLEVEL, &key)?;
        }
    }
    Ok(())
}

/// Every anchor key of a game.
pub fn keys_for_game(ctx: &Ctx, game: &GameId) -> Result<Vec<String>> {
    let user_id = ctx.user_id()?;
    Ok(all_entries(ctx)
        .into_iter()
        .filter(|(key, _)| is_key_for_game(key, &user_id, game))
        .map(|(key, _)| key)
        .collect())
}

/// The anchor for a freshly committed or restored snapshot.
pub fn new_anchor(
    environment_id: &str,
    snapshot_id: &str,
    version: u64,
    aggregate_hash: &str,
    entries: Vec<crate::model::AnchorEntry>,
    unresolved: Vec<String>,
) -> SyncAnchor {
    SyncAnchor {
        schema_version: 4,
        environment_id: environment_id.to_string(),
        base_snapshot_id: snapshot_id.to_string(),
        base_version: version,
        base_aggregate_hash: aggregate_hash.to_string(),
        entries,
        unresolved_remote_entry_ids: unresolved,
        cloud_entries: Vec::new(),
        updated_at: crate::util::now_iso(),
    }
}
