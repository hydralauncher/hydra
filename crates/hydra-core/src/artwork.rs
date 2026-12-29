//! Custom game artwork: SteamGridDB pages from the Hydra API, the artwork
//! selection record, the custom asset fields and the cloud copies of both.

use std::path::{Path, PathBuf};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::api::{ApiError, HydraApi, Options};
use crate::library_actions;

pub const PAGE_SIZE: usize = 50;
/// The API's limit for a title search.
const TITLE_MAX_CHARS: usize = 200;
const MAX_UPLOAD_BYTES: u64 = 20 * 1024 * 1024;

/// "icon" | "logo" | "hero" | "grid"
pub const ASSET_TYPES: [&str; 4] = ["icon", "logo", "hero", "grid"];

/// The API's artwork kind for an asset type.
pub fn kind(asset_type: &str) -> &'static str {
    match asset_type {
        "grid" => "grids",
        "hero" => "heroes",
        "logo" => "logos",
        _ => "icons",
    }
}

/// The game fields of a manual (custom) asset: (url, original path).
pub fn manual_fields(asset_type: &str) -> (&'static str, &'static str) {
    match asset_type {
        "logo" => ("customLogoImageUrl", "customOriginalLogoPath"),
        "hero" => ("customHeroImageUrl", "customOriginalHeroPath"),
        "grid" => ("customCoverImageUrl", "customOriginalCoverPath"),
        _ => ("customIconUrl", "customOriginalIconPath"),
    }
}

/// The record field with a custom game's own artwork, which has no shop
/// artwork under it.
pub fn custom_game_field(asset_type: &str) -> &'static str {
    match asset_type {
        "logo" => "logoImageUrl",
        "hero" => "libraryHeroImageUrl",
        "grid" => "customCoverImageUrl",
        _ => "iconUrl",
    }
}

/// The artwork a custom game shows: an older version's custom asset, then
/// the SteamGridDB pick, then the game's own.
pub fn custom_game_url(game: &Obj, selection: Option<&Value>, asset_type: &str) -> Option<String> {
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
    };
    text(game.get(manual_fields(asset_type).0))
        .or_else(|| text(selection?.get("selected")?.get(asset_type)?.get("url")))
        .or_else(|| text(game.get(custom_game_field(asset_type))))
}

/// Sets or clears one artwork of a custom game. Returns the previous URL.
fn set_custom_game_artwork(
    db: &Db,
    object_id: &str,
    asset_type: &str,
    url: Option<String>,
    original: Option<String>,
    artwork_id: Option<i64>,
) -> Option<String> {
    let key = keys::game("custom", object_id);
    let game = db.get_in::<Obj>(keys::GAMES, &key)?;
    let previous = custom_game_url(
        &game,
        selection(db, "custom", object_id).as_ref(),
        asset_type,
    );
    let changes = [(asset_type, url.clone())];
    if let Err(error) = store_custom_game(db, object_id, None, &changes) {
        log::error!("Failed to update custom game artwork: {error}");
        return previous;
    }
    if let (Some(url), Some(id)) = (&url, artwork_id) {
        let mut selected = current_selected(db, "custom", object_id);
        selected.insert(asset_type.into(), json!({ "url": url, "artworkId": id }));
        write_selection(db, "custom", object_id, selected);
    }
    let _ = library_actions::update_game_record(db, &key, |game| {
        let field = match asset_type {
            "logo" => "originalLogoPath",
            "hero" => "originalHeroPath",
            "grid" => "customOriginalCoverPath",
            _ => "originalIconPath",
        };
        game.insert(field.into(), json!(original));
    });
    crate::custom_games_sync::changed("custom");
    previous
}

/// Writes a custom game's title (None keeps it) and the given artwork to its
/// own fields, and deletes the local files it no longer shows.
fn store_custom_game(
    db: &Db,
    object_id: &str,
    title: Option<String>,
    changes: &[(&str, Option<String>)],
) -> Result<(), String> {
    library_actions::with_write_lock(|| store_custom_game_locked(db, object_id, title, changes))
}

/// [`store_custom_game`] for a caller that holds the write lock.
pub(crate) fn store_custom_game_locked(
    db: &Db,
    object_id: &str,
    title: Option<String>,
    changes: &[(&str, Option<String>)],
) -> Result<(), String> {
    let key = keys::game("custom", object_id);
    let game = db
        .get_in::<Obj>(keys::GAMES, &key)
        .ok_or("Game not found")?;
    let picks = selection(db, "custom", object_id);
    let next = |asset_type: &str| {
        changes
            .iter()
            .find(|(changed, _)| *changed == asset_type)
            .map_or_else(
                || custom_game_url(&game, picks.as_ref(), asset_type),
                |(_, url)| url.clone(),
            )
    };
    let update = crate::scan::CustomGameUpdate {
        title: title.unwrap_or_else(|| {
            game.get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        }),
        icon_url: next("icon"),
        logo_image_url: next("logo"),
        library_hero_image_url: next("hero"),
        custom_cover_image_url: Some(next("grid")),
        ..Default::default()
    };
    let mut stored = crate::scan::update_custom_game_locked(db, &key, &update)?;
    // The own fields hold the artwork now, not the older version's ones.
    for asset_type in ["icon", "logo", "hero"] {
        stored.insert(manual_fields(asset_type).0.into(), Value::Null);
    }
    db.put_in(keys::GAMES, &key, &stored)
        .map_err(|error| error.to_string())?;
    let mut selected = current_selected(db, "custom", object_id);
    for (asset_type, url) in changes {
        selected.remove(*asset_type);
        let previous = custom_game_url(&game, picks.as_ref(), asset_type);
        if previous != *url
            && let Some(path) = previous.as_deref().and_then(|p| p.strip_prefix("local:"))
        {
            let _ = std::fs::remove_file(path);
        }
    }
    write_selection(db, "custom", object_id, selected);
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtworkItem {
    pub id: i64,
    pub url: String,
    pub thumb: String,
}

impl ArtworkItem {
    /// A video in the url or the thumbnail.
    pub fn is_animated(&self) -> bool {
        is_video(&self.url) || is_video(&self.thumb)
    }

    /// The thumbnail unless it is a video.
    pub fn display_source(&self) -> &str {
        if is_video(&self.thumb) {
            &self.url
        } else {
            &self.thumb
        }
    }

    /// The URL to draw: `.ico` icons use the thumbnail.
    pub fn renderable_url(&self, asset_type: &str) -> &str {
        let ico = self
            .url
            .split('?')
            .next()
            .is_some_and(|u| u.to_lowercase().ends_with(".ico"));
        if asset_type == "icon" && ico && !self.thumb.is_empty() && !is_video(&self.thumb) {
            &self.thumb
        } else {
            &self.url
        }
    }
}

/// A `.webm` or `.mp4` URL.
pub fn is_video(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url).to_lowercase();
    path.ends_with(".webm") || path.ends_with(".mp4")
}

pub struct ArtworkPage {
    pub items: Vec<ArtworkItem>,
    pub has_more: bool,
    /// `cache: "stale"`: the API answered from a stale cache (`x-hydra-cache`).
    pub stale: bool,
}

/// GET /games/:shop/:objectId/artwork/:kind with the per-kind filters; a
/// 404 is an empty page.
pub fn fetch_page(
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    asset_type: &str,
    page: usize,
) -> Result<ArtworkPage, ApiError> {
    let path = format!("/games/{shop}/{object_id}/artwork/{}", kind(asset_type));
    fetch_artwork(api, &path, None, asset_type, page)
}

/// GET /artwork/:kind: the SteamGridDB game that matches `title` best (Hydra
/// Cloud only).
pub fn fetch_title_page(
    api: &HydraApi,
    title: &str,
    asset_type: &str,
    page: usize,
) -> Result<ArtworkPage, ApiError> {
    let path = format!("/artwork/{}", kind(asset_type));
    let title: String = title.trim().chars().take(TITLE_MAX_CHARS).collect();
    fetch_artwork(api, &path, Some(title), asset_type, page)
}

fn fetch_artwork(
    api: &HydraApi,
    path: &str,
    title: Option<String>,
    asset_type: &str,
    page: usize,
) -> Result<ArtworkPage, ApiError> {
    let kind = kind(asset_type);
    let mut query: Vec<(&str, String)> = vec![("nsfw", "false".into())];
    query.extend(title.map(|title| ("title", title)));
    match kind {
        "grids" => {
            query.push(("dimensions", "600x900,342x482,660x930".into()));
            query.push(("mimes", "image/png,image/jpeg,image/webp".into()));
        }
        "heroes" => query.push(("mimes", "image/png,image/jpeg,image/webp".into())),
        "logos" => query.push(("mimes", "image/png,image/webp".into())),
        _ => query.push(("mimes", "image/png,image/vnd.microsoft.icon".into())),
    }
    query.push(("limit", PAGE_SIZE.to_string()));
    query.push(("page", page.to_string()));
    let (body, cache) = match api.get_with_header(path, &query, "x-hydra-cache", Options::default())
    {
        Ok(answer) => answer,
        Err(ApiError::Status { status: 404, .. }) => {
            return Ok(ArtworkPage {
                items: Vec::new(),
                has_more: false,
                stale: false,
            });
        }
        Err(error) => return Err(error),
    };
    let items: Vec<ArtworkItem> = body
        .get("data")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    Some(ArtworkItem {
                        id: item.get("id")?.as_i64()?,
                        url: item.get("url")?.as_str()?.to_string(),
                        thumb: item
                            .get("thumb")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ArtworkPage {
        has_more: items.len() == PAGE_SIZE,
        items,
        stale: cache.as_deref() == Some("stale"),
    })
}

/// The selected artwork id per asset type.
pub fn selected_id(db: &Db, shop: &str, object_id: &str, asset_type: &str) -> Option<i64> {
    db.get_in::<Value>(keys::ARTWORK_SELECTION, &keys::game(shop, object_id))?
        .get("selected")?
        .get(asset_type)?
        .get("artworkId")?
        .as_i64()
}

/// The whole `gamesArtworkSelection` record of a game (`objectId`, `shop`,
/// `selected` per asset type, `updatedAt`), or None. Big Picture's
/// customization tab reads all the asset types at once.
pub fn selection(db: &Db, shop: &str, object_id: &str) -> Option<Value> {
    db.get_in::<Value>(keys::ARTWORK_SELECTION, &keys::game(shop, object_id))
}

fn write_selection(db: &Db, shop: &str, object_id: &str, selected: Map<String, Value>) {
    let key = keys::game(shop, object_id);
    if selected.is_empty() {
        let _ = db.delete_in(keys::ARTWORK_SELECTION, &key);
    } else {
        let _ = db.put_in(
            keys::ARTWORK_SELECTION,
            &key,
            &json!({
                "objectId": object_id,
                "shop": shop,
                "selected": selected,
                "updatedAt": chrono_now_ms(),
            }),
        );
    }
}

fn chrono_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

fn current_selected(db: &Db, shop: &str, object_id: &str) -> Map<String, Value> {
    db.get_in::<Value>(keys::ARTWORK_SELECTION, &keys::game(shop, object_id))
        .and_then(|v| v.get("selected").and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

/// Pick (an animated SteamGridDB item) or clear; either way the manual
/// asset of that type goes away.
pub fn set_selection(
    db: &Db,
    shop: &str,
    object_id: &str,
    asset_type: &str,
    pick: Option<(&str, i64)>,
) {
    if shop == "custom" {
        let (url, id) = pick.unzip();
        set_custom_game_artwork(db, object_id, asset_type, url.map(str::to_string), None, id);
        return;
    }
    let mut selected = current_selected(db, shop, object_id);
    match pick {
        Some((url, id)) => {
            selected.insert(asset_type.into(), json!({ "url": url, "artworkId": id }));
        }
        None => {
            selected.remove(asset_type);
        }
    }
    let key = keys::game(shop, object_id);
    let (url_field, original_field) = manual_fields(asset_type);
    let mut local_to_delete = None;
    let _ = library_actions::update_game_record(db, &key, |game| {
        let existing = game
            .get(url_field)
            .and_then(Value::as_str)
            .map(str::to_string);
        if existing.is_some() || game.get(original_field).is_some_and(|v| !v.is_null()) {
            local_to_delete = existing.and_then(|e| e.strip_prefix("local:").map(str::to_string));
            game.insert(url_field.into(), Value::Null);
            game.insert(original_field.into(), Value::Null);
        }
    });
    write_selection(db, shop, object_id, selected);
    if let Some(path) = local_to_delete {
        let _ = std::fs::remove_file(path);
    }
}

/// One custom asset change for `update_custom_asset`.
pub struct AssetChange<'a> {
    pub asset_type: &'a str,
    /// `local:<path>` or None to remove the custom asset.
    pub url: Option<String>,
    /// `customOriginal*Path`: the file or artwork URL it came from.
    pub original: Option<String>,
    /// The SteamGridDB artwork the file came from.
    pub artwork_id: Option<i64>,
}

/// [`update_game_custom_assets`] for one asset type, with the artwork
/// selection reconciled, deleting the replaced local file. Returns the
/// previous URL.
pub fn update_custom_asset(
    db: &Db,
    shop: &str,
    object_id: &str,
    change: &AssetChange,
) -> Option<String> {
    if shop == "custom" {
        return set_custom_game_artwork(
            db,
            object_id,
            change.asset_type,
            change.url.clone(),
            change.original.clone(),
            change.artwork_id,
        );
    }
    let key = keys::game(shop, object_id);
    let (url_field, original_field) = manual_fields(change.asset_type);
    let mut previous = None;
    let _ = library_actions::update_game_record(db, &key, |game| {
        previous = game
            .get(url_field)
            .and_then(Value::as_str)
            .map(str::to_string);
        game.insert(
            url_field.into(),
            change.url.as_ref().map_or(Value::Null, |u| json!(u)),
        );
        game.insert(
            original_field.into(),
            change.original.as_ref().map_or(Value::Null, |o| json!(o)),
        );
    });
    // Reconcile the artwork selection.
    let mut selected = current_selected(db, shop, object_id);
    let before = selected.clone();
    match (&change.url, change.artwork_id) {
        (None, _) => {
            selected.remove(change.asset_type);
        }
        (Some(url), Some(id)) if url.starts_with("local:") && previous.as_deref() != Some(url) => {
            selected.insert(
                change.asset_type.into(),
                json!({ "url": url, "artworkId": id }),
            );
        }
        (Some(url), _) if previous.as_deref() != Some(url) => {
            selected.remove(change.asset_type);
        }
        _ => {}
    }
    if selected != before {
        write_selection(db, shop, object_id, selected);
    }
    if let Some(old) = previous
        .as_deref()
        .filter(|old| Some(*old) != change.url.as_deref())
        .and_then(|old| old.strip_prefix("local:"))
    {
        let _ = std::fs::remove_file(old);
    }
    previous
}

/// One asset type of an [`update_game_custom_assets`] call. `None` is a
/// field the call leaves out; `Some(None)` clears it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomAssetField {
    /// `customIconUrl` / `customLogoImageUrl` / `customHeroImageUrl` /
    /// `customCoverImageUrl`
    pub url: Option<Option<String>>,
    /// `customOriginal*Path`
    pub original: Option<Option<String>>,
    /// The SteamGridDB artwork the file came from.
    pub artwork_id: Option<i64>,
    /// Clear this type's artwork selection.
    pub clear_selection: bool,
}

/// The changes of one [`update_game_custom_assets`] call. `assets` follows
/// [`ASSET_TYPES`] (icon, logo, hero, grid).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomAssetsUpdate {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub assets: [CustomAssetField; 4],
}

/// What [`update_game_custom_assets`] leaves for the cloud copy: run
/// [`sync_custom_assets_to_cloud`] with it when the user is logged in with
/// an active subscription.
#[derive(Clone, Debug, PartialEq)]
pub enum CloudArtworkChange {
    Delete {
        asset_type: &'static str,
    },
    Upload {
        asset_type: &'static str,
        local_url: String,
    },
}

/// The artwork selection after the changes, and whether it changed.
fn reconcile_selection(
    current: &Map<String, Value>,
    previous: &Obj,
    update: &CustomAssetsUpdate,
) -> (Map<String, Value>, bool) {
    let mut selected = current.clone();
    let mut changed = false;
    for (asset_type, field) in ASSET_TYPES.iter().zip(&update.assets) {
        if field.clear_selection {
            changed |= selected.remove(*asset_type).is_some();
            continue;
        }
        let Some(next) = &field.url else { continue };
        let (url_field, _) = manual_fields(asset_type);
        let previous_url = previous.get(url_field).and_then(Value::as_str);
        if next.as_deref() == previous_url {
            continue;
        }
        if let (Some(url), Some(id)) = (next, field.artwork_id)
            && url.starts_with("local:")
        {
            selected.insert((*asset_type).into(), json!({ "url": url, "artworkId": id }));
            changed = true;
            continue;
        }
        changed |= selected.remove(*asset_type).is_some();
    }
    (selected, changed)
}

type Obj = Map<String, Value>;

/// The title and any of the four custom assets in one call. The record gets
/// the fields the call names, the shop assets the title, the artwork
/// selection is reconciled, and the replaced `local:` files are deleted.
/// Returns the updated record (the stored one if the game went away
/// meanwhile) and the cloud changes for the caller. The caller then reloads
/// the library. Err when the game is not in the library ("Game not found").
pub fn update_game_custom_assets(
    db: &Db,
    update: &CustomAssetsUpdate,
) -> Result<(Obj, Vec<CloudArtworkChange>), String> {
    let key = keys::game(&update.shop, &update.object_id);
    let existing: Obj = db
        .get_in(keys::GAMES, &key)
        .ok_or_else(|| "Game not found".to_string())?;
    let existing_url = |asset_type: &str| {
        existing
            .get(manual_fields(asset_type).0)
            .and_then(Value::as_str)
            .map(str::to_string)
    };

    // The local files the new assets replace.
    let old_paths: Vec<String> = ASSET_TYPES
        .iter()
        .zip(&update.assets)
        .filter_map(|(asset_type, field)| {
            let old = existing_url(asset_type).filter(|old| !old.is_empty())?;
            let next = field.url.as_ref()?;
            (next.as_deref() != Some(old.as_str()))
                .then(|| old.strip_prefix("local:").map(str::to_string))
                .flatten()
        })
        .collect();

    // The game record.
    let updated = library_actions::update_game_record(db, &key, |game| {
        game.insert("title".into(), json!(update.title));
        for (asset_type, field) in ASSET_TYPES.iter().zip(&update.assets) {
            let (url_field, original_field) = manual_fields(asset_type);
            if let Some(url) = &field.url {
                game.insert(url_field.into(), json!(url));
            }
            if let Some(original) = &field.original {
                game.insert(original_field.into(), json!(original));
            }
        }
    })
    .map_err(|e| e.to_string())?
    .unwrap_or_else(|| existing.clone());

    // The shop assets.
    if let Some(mut assets) = db.get_in::<Obj>(keys::GAME_SHOP_ASSETS, &key) {
        assets.insert("title".into(), json!(update.title));
        let _ = db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets);
    }

    // The artwork selection.
    let current = current_selected(db, &update.shop, &update.object_id);
    let (selected, changed) = reconcile_selection(&current, &existing, update);
    if changed {
        write_selection(db, &update.shop, &update.object_id, selected);
    }

    // Delete the replaced files.
    for path in old_paths {
        if Path::new(&path).exists()
            && let Err(error) = std::fs::remove_file(&path)
        {
            log::warn!("Failed to delete old custom asset {path}: {error}");
        }
    }

    // What the cloud copy needs.
    let cloud = ASSET_TYPES
        .iter()
        .zip(&update.assets)
        .filter_map(|(asset_type, field)| {
            let next = field.url.as_ref()?;
            let old = existing_url(asset_type);
            if *next == old {
                return None;
            }
            match next {
                None => old
                    .filter(|o| !o.is_empty())
                    .map(|_| CloudArtworkChange::Delete { asset_type }),
                Some(url) if url.starts_with("local:") => Some(CloudArtworkChange::Upload {
                    asset_type,
                    local_url: url.clone(),
                }),
                Some(_) => None,
            }
        })
        .collect();

    Ok((updated, cloud))
}

/// [`delete_cloud`] / [`upload_cloud`] for each change, errors logged.
/// Blocks: run on a worker, and only when logged in with an active
/// subscription.
pub fn sync_custom_assets_to_cloud(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    shop: &str,
    object_id: &str,
    changes: &[CloudArtworkChange],
) {
    for change in changes {
        match change {
            CloudArtworkChange::Delete { asset_type } => {
                delete_cloud(api, shop, object_id, asset_type)
            }
            CloudArtworkChange::Upload {
                asset_type,
                local_url,
            } => {
                if let Err(error) = upload_cloud(api, http, shop, object_id, asset_type, local_url)
                {
                    log::error!("Failed to sync custom artwork upload: {error}");
                }
            }
        }
    }
}

/// Copies the file to `<Assets>/custom-games/<type>-<id><ext>`.
pub fn copy_custom_asset(
    assets_dir: &Path,
    source: &Path,
    asset_type: &str,
) -> std::io::Result<PathBuf> {
    let dir = assets_dir.join("custom-games");
    std::fs::create_dir_all(&dir)?;
    let extension = source
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let unique = format!(
        "{:x}{:x}",
        chrono_now_ms(),
        std::process::id() as u64 ^ (source.to_string_lossy().len() as u64)
    );
    let destination = dir.join(format!("{asset_type}-{unique}{extension}"));
    std::fs::copy(source, &destination)?;
    Ok(destination)
}

/// `HYDRA_LIBRARY_SYNC_DRY_RUN`: the custom artwork's writes to the account
/// (part of the synced library) are logged and skipped, so the
/// Customization tab can be exercised on a real account.
fn skip_write(what: &str, shop: &str, object_id: &str, asset_type: &str) -> bool {
    if !crate::library_sync::dry_run() {
        return false;
    }
    log::info!("[artwork] dry run: skipped {what} {shop}:{object_id} {asset_type}");
    true
}

/// Subscribers: PUT the chosen SteamGridDB URL.
pub fn sync_steamgriddb(
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    asset_type: &str,
    url: &str,
) -> bool {
    if skip_write("saveSteamGridDbArtwork", shop, object_id, asset_type) {
        return true;
    }
    api.put(
        &format!(
            "/profile/games/{shop}/{object_id}/artwork/{}",
            kind(asset_type)
        ),
        &json!({ "source": "steamgriddb", "url": url }),
        Options::default(),
    )
    .is_ok()
}

/// Subscribers: delete the cloud copy of the custom artwork.
pub fn delete_cloud(api: &HydraApi, shop: &str, object_id: &str, asset_type: &str) {
    if skip_write("deleteCustomArtwork", shop, object_id, asset_type) {
        return;
    }
    let _ = api.delete(
        &format!(
            "/profile/games/{shop}/{object_id}/artwork/{}",
            kind(asset_type)
        ),
        Options::default(),
    );
}

/// Subscribers: upload URL, PUT the bytes, then point the artwork at the
/// uploaded image. Returns its URL, or None when nothing was uploaded.
pub fn upload_cloud(
    api: &HydraApi,
    http: &reqwest::blocking::Client,
    shop: &str,
    object_id: &str,
    asset_type: &str,
    local_url: &str,
) -> Result<Option<String>, String> {
    let Some(path) = local_url.strip_prefix("local:") else {
        return Ok(None);
    };
    if skip_write("uploadCustomArtwork", shop, object_id, asset_type) {
        return Ok(None);
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_UPLOAD_BYTES {
        return Ok(None);
    }
    let extension = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let (ext, mime) = match extension.as_str() {
        "png" => ("png", "image/png"),
        "jpg" | "jpeg" => (extension.as_str(), "image/jpeg"),
        "webp" => ("webp", "image/webp"),
        "gif" => ("gif", "image/gif"),
        // Otherwise the magic bytes.
        _ if bytes.starts_with(b"\x89PNG") => ("png", "image/png"),
        _ if bytes.starts_with(b"\xFF\xD8\xFF") => ("jpg", "image/jpeg"),
        _ if bytes.starts_with(b"GIF8") => ("gif", "image/gif"),
        _ if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" => {
            ("webp", "image/webp")
        }
        _ => return Ok(None),
    };
    let kind = kind(asset_type);
    let target = api
        .post(
            &format!("/profile/games/{shop}/{object_id}/artwork/{kind}/upload-url"),
            &json!({ "imageExt": ext, "imageLength": bytes.len() }),
            Options::default(),
        )
        .map_err(|e| e.to_string())?;
    let presigned = target
        .get("presignedUrl")
        .and_then(Value::as_str)
        .ok_or("no presigned url")?;
    let image_url = target
        .get("imageUrl")
        .and_then(Value::as_str)
        .ok_or("no image url")?;
    http.put(presigned)
        .header("Content-Type", mime)
        .body(bytes)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    api.put(
        &format!("/profile/games/{shop}/{object_id}/artwork/{kind}"),
        &json!({ "source": "upload", "url": image_url }),
        Options::default(),
    )
    .map_err(|e| e.to_string())?;
    Ok(Some(image_url.to_string()))
}
