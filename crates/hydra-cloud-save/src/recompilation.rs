//! Recompilation (PC port) cloud saves: the ids, the port's save rules from
//! recompilation-saves.json and the port's cloud save record.
//!
//! The ports live in hydra-emulators, which depends on this crate, so it
//! registers a [`Provider`] at startup (like the emulator save providers):
//! the save map, the installed port's executable and the port's path
//! templates. Without one, port ids still parse (their snapshots are
//! recognized and never mixed up with the classics game they belong to) but
//! aren't synced.

use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::cloud_save::manifest::types::CloudSaveRuleCondition;
use crate::cloud_save::manifest::RecompilationSaveRule;
use crate::context::PathContext;
use crate::ctx::{game_str, Ctx};
use crate::model::GameId;

pub fn to_cloud_save_object_id(object_id: &str, slug: &str) -> String {
    format!("{object_id}:{slug}")
}

/// `^(\d{1,20}):([a-z0-9][a-z0-9._-]{0,99})$`, case-insensitive.
pub fn parse_cloud_save_object_id(shop: &str, object_id: &str) -> Option<(String, String)> {
    if shop != "launchbox" {
        return None;
    }
    let (id, slug) = object_id.split_once(':')?;
    let id_ok = (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    let mut chars = slug.bytes();
    let first_ok = chars.next().is_some_and(|b| b.is_ascii_alphanumeric());
    let rest_ok = slug.len() <= 100
        && slug
            .bytes()
            .skip(1)
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    (id_ok && first_ok && rest_ok).then(|| (id.to_string(), slug.to_string()))
}

/// The `{ shop, objectId, recompilationSlug? }` the API takes.
pub fn api_game(shop: &str, object_id: &str) -> Value {
    match parse_cloud_save_object_id(shop, object_id) {
        Some((id, slug)) => json!({ "shop": shop, "objectId": id, "recompilationSlug": slug }),
        None => json!({ "shop": shop, "objectId": object_id }),
    }
}

/// The same game as query parameters (for GET requests).
pub fn api_game_query(shop: &str, object_id: &str) -> Vec<(&'static str, String)> {
    match parse_cloud_save_object_id(shop, object_id) {
        Some((id, slug)) => vec![
            ("shop", shop.to_string()),
            ("objectId", id),
            ("recompilationSlug", slug),
        ],
        None => vec![
            ("shop", shop.to_string()),
            ("objectId", object_id.to_string()),
        ],
    }
}

// ---- the provider ----

/// What hydra-emulators knows about the ports.
pub trait Provider: Send + Sync {
    /// recompilation-saves.json
    fn save_map_json(&self) -> &str;
    /// The executable of an installed port.
    fn installed_executable(&self, object_id: &str, slug: &str) -> Option<String>;
    /// Resolves a path template against `base_directory`, normalized (a
    /// trailing separator kept).
    fn resolve_path(&self, template: &str, base_directory: &Path) -> String;
    fn runs_through_proton(&self, _executable_path: &str) -> bool {
        false
    }
    fn resolve_proton_path(&self, slug: &str, template: &str, base_directory: &Path) -> String {
        let _ = slug;
        self.resolve_path(template, base_directory)
    }
    fn wine_prefix(&self, _slug: &str) -> Option<String> {
        None
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
struct SaveMapEntry {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    tags: Vec<String>,
    /// Same location on every OS.
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    when: Option<Vec<Condition>>,
    /// A location whose folder differs per OS: it syncs under one name and
    /// each machine restores it into its own folder.
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    paths: Option<IndexMap<String, Option<String>>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Condition {
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    store: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct SaveMapGame {
    #[serde(default)]
    saves: Option<Vec<SaveMapEntry>>,
}

struct Registered {
    provider: Arc<dyn Provider>,
    /// `{ saves } | undefined` per slug
    map: IndexMap<String, Option<SaveMapGame>>,
}

fn registry() -> &'static RwLock<Option<Arc<Registered>>> {
    static REGISTRY: OnceLock<RwLock<Option<Arc<Registered>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Makes the ports' saves available (hydra-emulators at startup).
pub fn register(provider: Arc<dyn Provider>) {
    let map = serde_json::from_str(provider.save_map_json()).unwrap_or_else(|error| {
        log::error!("[Cloud Save] Unreadable recompilation save map: {error}");
        IndexMap::new()
    });
    *registry().write().unwrap_or_else(|e| e.into_inner()) =
        Some(Arc::new(Registered { provider, map }));
}

fn registered() -> Option<Arc<Registered>> {
    registry().read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn is_registered() -> bool {
    registered().is_some()
}

const LOGICAL_SAVE_ROOT: &str = "<recompilation>";

/// The port's rules (None: not a port, or a port without an entry in the
/// save map). `launch_executable_path` is the port's executable as Hydra
/// launches it: the path context holds it with links resolved, and on Linux
/// an AppImage's `AppRun` is a link into `usr/bin`, while the port runs from
/// the folder that holds `AppRun`.
pub fn save_rules(
    path_context: &PathContext,
    launch_executable_path: Option<&str>,
) -> Option<Vec<RecompilationSaveRule>> {
    let (_, slug) = parse_cloud_save_object_id(&path_context.shop, &path_context.object_id)?;
    let registered = registered()?;
    let game = registered.map.get(&slug)?;
    let executable_path = launch_executable_path
        .filter(|p| !p.is_empty())
        .or(path_context.executable_path.as_deref());
    let entries = game.as_ref().and_then(|g| g.saves.as_ref());
    Some(
        entries
            .into_iter()
            .flatten()
            .flat_map(|entry| {
                rules_for_entry(
                    &slug,
                    entry,
                    &path_context.platform,
                    executable_path,
                    registered.provider.as_ref(),
                )
            })
            .collect(),
    )
}

fn rules_for_entry(
    slug: &str,
    entry: &SaveMapEntry,
    platform: &str,
    executable_path: Option<&str>,
    provider: &dyn Provider,
) -> Vec<RecompilationSaveRule> {
    let kind = if entry.kind == "file" { "file" } else { "dir" };
    if let Some(path) = entry.path.as_deref().filter(|p| !p.is_empty()) {
        return vec![RecompilationSaveRule {
            raw_path: path.to_string(),
            kind: kind.to_string(),
            tags: entry.tags.clone(),
            when: entry
                .when
                .iter()
                .flatten()
                .map(|c| CloudSaveRuleCondition {
                    os: c.os.clone(),
                    store: c.store.clone(),
                })
                .collect(),
            preferred_path: None,
        }];
    }
    let (Some(id), Some(paths)) = (entry.id.as_deref().filter(|i| !i.is_empty()), &entry.paths)
    else {
        return Vec::new();
    };
    let mut rule = RecompilationSaveRule {
        raw_path: format!(
            "{LOGICAL_SAVE_ROOT}/{id}{}",
            if kind == "dir" { "/" } else { "" }
        ),
        kind: kind.to_string(),
        tags: entry.tags.clone(),
        // Limited to the OSes that have a folder, so on any other OS the
        // cloud copy is left for another machine instead of counting as
        // missing.
        when: paths
            .keys()
            .map(|os| CloudSaveRuleCondition {
                os: Some(os.clone()),
                store: None,
            })
            .collect(),
        preferred_path: None,
    };
    let via_proton = executable_path.is_some_and(|p| provider.runs_through_proton(p));
    let platform = if via_proton { "windows" } else { platform };
    let Some(template) = paths
        .get(platform)
        .and_then(|t| t.as_deref())
        .filter(|t| !t.is_empty())
    else {
        return vec![rule];
    };
    if template.contains("<base>") && executable_path.is_none() {
        return Vec::new();
    }
    // Same resolution as the port's ROM paths: environment folders
    // (XDG_DATA_HOME included) and the folder of the port's executable, as a
    // literal path.
    let base = executable_path
        .and_then(|p| Path::new(p).parent())
        .unwrap_or(Path::new("."));
    rule.preferred_path = Some(if via_proton {
        provider.resolve_proton_path(slug, template, base)
    } else {
        provider.resolve_path(template, base)
    });
    vec![rule]
}

/// The cloud save record of an installed port with an entry in the save
/// map.
pub fn cloud_save_game(ctx: &Ctx, game: &GameId) -> Option<Value> {
    let (object_id, slug) = parse_cloud_save_object_id(&game.shop, &game.object_id)?;
    let registered = registered()?;
    if !registered.map.contains_key(&slug) {
        return None;
    }
    let executable = registered
        .provider
        .installed_executable(&object_id, &slug)
        .filter(|p| !p.is_empty())?;
    let base_game = ctx.game(&GameId::new(&game.shop, &object_id));
    let title = game_str(base_game.as_ref(), "title").unwrap_or(&slug);
    Some(port_record(
        registered.provider.as_ref(),
        game,
        &slug,
        title,
        &executable,
    ))
}

fn port_record(
    provider: &dyn Provider,
    game: &GameId,
    slug: &str,
    title: &str,
    executable: &str,
) -> Value {
    let wine_prefix = provider
        .runs_through_proton(executable)
        .then(|| provider.wine_prefix(slug))
        .flatten();
    json!({
        "shop": game.shop,
        "objectId": game.object_id,
        "title": title,
        "iconUrl": null,
        "libraryHeroImageUrl": null,
        "logoImageUrl": null,
        "playTimeInMilliseconds": 0,
        "lastTimePlayed": null,
        "remoteId": null,
        "isDeleted": false,
        "executablePath": executable,
        "winePrefixPath": wine_prefix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Port {
        proton: bool,
    }

    impl Provider for Port {
        fn save_map_json(&self) -> &str {
            "{}"
        }
        fn installed_executable(&self, _object_id: &str, _slug: &str) -> Option<String> {
            None
        }
        fn resolve_path(&self, template: &str, _base_directory: &Path) -> String {
            template.to_string()
        }
        fn runs_through_proton(&self, _executable_path: &str) -> bool {
            self.proton
        }
        fn wine_prefix(&self, slug: &str) -> Option<String> {
            Some(format!("/prefixes/recompilation-{slug}"))
        }
    }

    fn record(proton: bool) -> Value {
        let game = GameId::new("launchbox", "20330:bloodborne-pc");
        port_record(
            &Port { proton },
            &game,
            "bloodborne-pc",
            "Bloodborne",
            "/ports/Bloodborne.exe",
        )
    }

    #[test]
    fn a_proton_port_syncs_in_the_prefix_it_runs_in() {
        assert_eq!(
            game_str(Some(&record(true)), "winePrefixPath"),
            Some("/prefixes/recompilation-bloodborne-pc")
        );
    }

    #[test]
    fn a_native_port_has_no_prefix() {
        assert_eq!(game_str(Some(&record(false)), "winePrefixPath"), None);
    }
}
