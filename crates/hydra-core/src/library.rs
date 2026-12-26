//! The library, as the UI sees it.
//!
//! In order of use:
//! - stored games + downloads + shop assets + artwork selection ->
//!   [`LibraryGame`]
//! - Steam/Epic copies of one catalogue game shown as one row
//! - sorting
//! - category, source and platform filters
//!
//! Games stay JSON objects, so fields this module doesn't know about survive
//! untouched; typed accessors cover what the UI reads.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_db::{Db, RawEntries, keys};
use serde::de::{Deserialize, DeserializeOwned, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{Map, Value};

use crate::library_row::{Cell, Row, Sharing};

pub type Obj = Map<String, Value>;

/// One library row.
///
/// Shared, not copied: a game's JSON (its stored document, download, shop
/// assets and artwork) is ~30 KB, and the library page, the sidebar, the
/// shell and the grouping each kept their own copy of every game (~80 MB for
/// a 943-game library). A clone is a reference count; a change copies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryGame(pub Row);

/// A grouped row: the projected game plus its members.
#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    pub game: LibraryGame,
    pub members: Vec<LibraryGame>,
    /// Index into `members`.
    pub operational: usize,
    pub catalogue_shop: String,
    pub catalogue_object_id: String,
}

impl LibraryGame {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key).filter(|v| !v.is_null())
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }
    /// Truthiness for the boolean-ish fields Hydra stores: missing, null,
    /// false, 0, NaN and "" are false.
    pub fn flag(&self, key: &str) -> bool {
        truthy(self.0.get(key))
    }
    pub fn number(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Value::as_f64)
    }

    pub fn id(&self) -> &str {
        self.str("id").unwrap_or_default()
    }
    pub fn shop(&self) -> &str {
        self.str("shop").unwrap_or_default()
    }
    pub fn object_id(&self) -> &str {
        self.str("objectId").unwrap_or_default()
    }
    pub fn title(&self) -> &str {
        self.str("title").unwrap_or_default()
    }
    pub fn identity_key(&self) -> String {
        format!("{}:{}", self.shop(), self.object_id())
    }
    /// The catalogue game this row stands for: `catalogueGame`, else the
    /// game itself.
    pub fn catalogue_identity(&self) -> (String, String) {
        match self.get("catalogueGame").and_then(Value::as_object) {
            Some(catalogue) => (
                catalogue
                    .get("shop")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                catalogue
                    .get("objectId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ),
            None => (self.shop().to_string(), self.object_id().to_string()),
        }
    }
    pub fn download(&self) -> Option<&Obj> {
        self.get("download").and_then(Value::as_object)
    }
    pub fn download_status(&self) -> Option<&str> {
        self.download()
            .and_then(|d| d.get("status"))
            .and_then(Value::as_str)
    }
    pub fn download_queued(&self) -> bool {
        self.download().is_some_and(|d| truthy(d.get("queued")))
    }
    pub fn executable_path(&self) -> Option<&str> {
        self.str("executablePath").filter(|s| !s.is_empty())
    }
    /// Hydra, Steam and Epic playtime added up, in milliseconds.
    pub fn displayed_play_time(&self) -> f64 {
        [
            "playTimeInMilliseconds",
            "steamPlayTimeInMilliseconds",
            "epicPlayTimeInMilliseconds",
        ]
        .iter()
        .map(|k| self.number(k).unwrap_or(0.0).max(0.0))
        .sum()
    }
    pub fn is_installed(&self) -> bool {
        self.executable_path().is_some()
            || self.get("installedSizeInBytes").is_some()
            || (self.shop() == "launchbox" && self.discs_len() > 0)
    }
    pub fn is_playable(&self) -> bool {
        self.executable_path().is_some() || (self.shop() == "launchbox" && self.discs_len() > 0)
    }
    fn discs_len(&self) -> usize {
        self.get("discs")
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    }
    /// `collectionIds`, or the single `collectionId` of an older record.
    pub fn collection_ids(&self) -> Vec<String> {
        if let Some(ids) = self.0.get("collectionIds").and_then(Value::as_array) {
            return ids
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
        }
        self.str("collectionId")
            .map(|id| vec![id.to_string()])
            .unwrap_or_default()
    }

    /// Sets one field (the row is copied, its other values stay shared).
    pub fn set(&mut self, key: &str, value: Value) {
        self.0.set(key, value);
    }
    fn shared(&self, key: &str) -> Option<&Arc<Cell>> {
        self.0.shared(key).filter(|value| !value.is_null())
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Who the Epic imports in this database belong to.
pub use crate::api::AuthContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    Visible,
    Hidden,
    All,
}

/// Not deleted, and concealed or not as the collection asks.
fn belongs_to(game: &Obj, collection: Collection) -> bool {
    !truthy(game.get("isDeleted"))
        && match collection {
            Collection::All => true,
            Collection::Hidden => truthy(game.get("isConcealed")),
            Collection::Visible => !truthy(game.get("isConcealed")),
        }
}

/// The game as the signed-in account sees it: an Epic import of another
/// account (or of anyone while signed out) loses its Epic playtime, and a
/// game that came from Epic counts as deleted.
fn contextual_epic_game(mut game: Obj, context: Option<&AuthContext>) -> Obj {
    let has_epic = truthy(game.get("hasActiveEpicImport"))
        || truthy(game.get("epicPlayTimeInMilliseconds"))
        || truthy(game.get("epicImportScope"))
        || game.get("source").and_then(Value::as_str) == Some("epic");
    if !has_epic {
        return game;
    }
    let scope = game.get("epicImportScope").and_then(Value::as_object);
    if let (Some(context), Some(scope)) = (context, scope)
        && scope.get("environment").and_then(Value::as_str) == Some(context.environment.as_str())
        && scope.get("userId").and_then(Value::as_str) == Some(context.user_id.as_str())
    {
        return game;
    }
    game.insert("hasActiveEpicImport".into(), Value::Bool(false));
    game.insert("epicPlayTimeInMilliseconds".into(), Value::from(0));
    game.remove("epicImportScope");
    if game.get("source").and_then(Value::as_str) == Some("epic") {
        game.insert("isDeleted".into(), Value::Bool(true));
    }
    game
}

/// The shop assets with the selected artwork's URLs in place, plus
/// `selectedArtworkTypes`.
pub fn compose_assets_with_artwork(assets: Option<Obj>, selection: Option<&Obj>) -> Option<Obj> {
    let mut assets = assets?;
    let Some(selected) = selection
        .and_then(|s| s.get("selected"))
        .and_then(Value::as_object)
    else {
        return Some(assets);
    };
    let pick = |kind: &str| {
        selected
            .get(kind)
            .and_then(Value::as_object)
            .and_then(|o| o.get("url"))
            .filter(|v| !v.is_null())
            .cloned()
    };
    for (kind, field) in [
        ("icon", "iconUrl"),
        ("logo", "logoImageUrl"),
        ("hero", "libraryHeroImageUrl"),
        ("grid", "coverImageUrl"),
    ] {
        if let Some(url) = pick(kind) {
            assets.insert(field.into(), url);
        }
    }
    assets.insert(
        "selectedArtworkTypes".into(),
        Value::Array(selected.keys().cloned().map(Value::String).collect()),
    );
    Some(assets)
}

const FEW_GAMES: usize = 64;

struct Records {
    sublevel: &'static str,
    entries: RawEntries,
}

impl Records {
    fn read(
        db: &Db,
        sublevel: &'static str,
        keys: &HashSet<&str>,
    ) -> Result<Self, hydra_db::Error> {
        let entries = if keys.len() <= FEW_GAMES {
            let mut keys: Vec<&str> = keys.iter().copied().collect();
            keys.sort_unstable();
            db.raw_entries_of(sublevel, &keys)
        } else {
            // One scan per sublevel: point lookups in LevelDB cost far more than a
            // sequential read.
            db.raw_entries(sublevel, |key| {
                std::str::from_utf8(key).is_ok_and(|key| keys.contains(key))
            })?
        };
        Ok(Self { sublevel, entries })
    }

    fn get(&self, key: &str) -> Option<Obj> {
        parse_record(self.sublevel, key, self.entries.get(key)?)
    }
}

fn parse_record<T: DeserializeOwned>(sublevel: &str, key: &str, record: &[u8]) -> Option<T> {
    serde_json::from_slice(record)
        .inspect_err(|error| log::info!("library: skipping {sublevel}/{key}: {error}"))
        .ok()
}

const IDENTITY_FIELDS: [&str; 7] = [
    "isDeleted",
    "isConcealed",
    "hasActiveEpicImport",
    "epicPlayTimeInMilliseconds",
    "epicImportScope",
    "source",
    "catalogueGame",
];

struct Identity(Obj);

impl<'de> Deserialize<'de> for Identity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = Identity;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a game")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Identity, A::Error> {
                let mut fields = Obj::new();
                while let Some(key) = map.next_key::<String>()? {
                    if IDENTITY_FIELDS.contains(&key.as_str()) {
                        fields.insert(key, map.next_value()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(Identity(fields))
            }
        }

        deserializer.deserialize_map(Fields)
    }
}

fn catalogue_key(key: &str, game: &Obj) -> String {
    match game.get("catalogueGame").and_then(Value::as_object) {
        Some(c) => keys::game(
            c.get("shop").and_then(Value::as_str).unwrap_or_default(),
            c.get("objectId")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ),
        None => key.to_string(),
    }
}

fn put(row: &mut Obj, key: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            row.insert(key.to_string(), value);
        }
        None => {
            row.remove(key);
        }
    }
}

/// The library of a collection: what the UI builds everything from.
pub fn load_library(
    db: &Db,
    collection: Collection,
    auth: Option<&AuthContext>,
) -> Result<Vec<LibraryGame>, hydra_db::Error> {
    let stored = db.raw_entries(keys::GAMES, |_| true)?;
    let entries: Vec<(&str, String, &[u8])> = stored
        .iter()
        .filter_map(|(key, record)| {
            let key = std::str::from_utf8(key).ok()?;
            let Identity(game) = parse_record(keys::GAMES, key, record)?;
            if !belongs_to(&game, collection) {
                return None;
            }
            let game = contextual_epic_game(game, auth);
            (!truthy(game.get("isDeleted"))).then(|| (key, catalogue_key(key, &game), record))
        })
        .collect();
    if entries.is_empty() {
        return Ok(Vec::new());
    }

    let game_keys: HashSet<&str> = entries.iter().map(|(key, ..)| *key).collect();
    let asset_keys: HashSet<&str> = entries.iter().map(|(_, key, _)| key.as_str()).collect();
    let downloads = Records::read(db, keys::DOWNLOADS, &game_keys)?;
    let selections = Records::read(db, keys::ARTWORK_SELECTION, &game_keys)?;
    let assets = Records::read(db, keys::GAME_SHOP_ASSETS, &asset_keys)?;

    let mut sharing = Sharing::default();
    let mut shop_cache_platforms: Option<HashMap<String, String>> = None;
    let mut steam_libraries: Option<Vec<PathBuf>> = None;
    let mut library = Vec::with_capacity(entries.len());
    for (key, catalogue_key, record) in &entries {
        let Some(game) = parse_record(keys::GAMES, key, record) else {
            continue;
        };
        let game = contextual_epic_game(game, auth);
        let download = downloads.get(key);
        let shop_assets = assets.get(catalogue_key);
        let selection = selections.get(key);

        let shop = game
            .get("shop")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let catalogue_is_steam = game
            .get("catalogueGame")
            .and_then(|c| c.get("shop"))
            .and_then(Value::as_str)
            == Some("steam");
        let epic_without_icon = shop == "epic"
            && !catalogue_is_steam
            && shop_assets.as_ref().is_some_and(|a| {
                !truthy(
                    a.get("epicArtworkUpdatedAtByType")
                        .and_then(|t| t.get("icon")),
                )
            });
        let shop_assets = shop_assets.map(|mut assets| {
            if epic_without_icon {
                assets.insert("iconUrl".into(), Value::Null);
            }
            assets
        });
        let composed = compose_assets_with_artwork(shop_assets, selection.as_ref());

        let installer_size = resolve_installer_size(&game, download.as_ref());
        let mut installed_size = game
            .get("installedSizeInBytes")
            .filter(|v| !v.is_null())
            .cloned();
        if installed_size.as_ref().is_some_and(truthy_value)
            && let Some(exe) = game.get("executablePath").and_then(Value::as_str)
            && let Some(dir) = Path::new(exe).parent()
            && !dir.exists()
        {
            installed_size = None;
        }
        let checks_files = shop != "custom" && shop != "launchbox";
        let stored_executable = game
            .get("executablePath")
            .and_then(Value::as_str)
            .filter(|exe| !exe.is_empty());
        let executable_gone = checks_files
            && stored_executable
                .is_some_and(|exe| missing_on_available_storage(exe, &mut steam_libraries));
        let download_gone = !executable_gone
            && stored_executable.is_none()
            && shop != "launchbox"
            && installed_size.as_ref().is_some_and(truthy_value)
            && download_folder_gone(download.as_ref(), &mut steam_libraries);
        if executable_gone || download_gone {
            installed_size = None;
        }

        let mut platform = game.get("platform").filter(|v| !v.is_null()).cloned();
        if shop == "launchbox" && platform.is_none() {
            let cache = shop_cache_platforms.get_or_insert_with(|| platforms_from_shop_cache(db));
            if let Some(found) = cache.get(*key) {
                platform = Some(Value::String(found.clone()));
            }
        }

        let own = |field: &str| game.get(field).cloned();
        let game_shop = own("shop").unwrap_or(Value::Null);
        let game_object_id = own("objectId").unwrap_or(Value::Null);
        let game_title = own("title").unwrap_or(Value::Null);
        let own_fields = [
            "unlockedAchievementCount",
            "achievementCount",
            "customIconUrl",
            "customLogoImageUrl",
            "customHeroImageUrl",
            "customCoverImageUrl",
        ]
        .map(|field| (field, own(field)));
        let assets_have_icon = composed
            .as_ref()
            .is_some_and(|assets| assets.contains_key("iconUrl"));
        let assets_have_title = composed
            .as_ref()
            .and_then(|assets| assets.get("title"))
            .and_then(Value::as_str)
            .is_some_and(|title| !title.is_empty());

        let mut row = Obj::new();
        row.insert("id".into(), Value::String(key.to_string()));
        row.extend(game);
        if executable_gone {
            row.insert("executablePath".into(), Value::Null);
        }
        put(&mut row, "installerSizeInBytes", installer_size);
        row.insert(
            "installedSizeInBytes".into(),
            installed_size.unwrap_or(Value::Null),
        );
        row.insert(
            "download".into(),
            download.map(Value::Object).unwrap_or(Value::Null),
        );
        row.extend(composed.unwrap_or_default());
        row.insert("shop".into(), game_shop);
        row.insert("objectId".into(), game_object_id);
        if shop == "epic" && !catalogue_is_steam && !assets_have_icon {
            row.insert("iconUrl".into(), Value::Null);
        }
        if !assets_have_title {
            row.insert("title".into(), game_title);
        }
        row.insert("platform".into(), platform.unwrap_or(Value::Null));
        for (field, value) in own_fields {
            put(&mut row, field, value);
        }
        library.push(LibraryGame(Row::from_object(row, &mut sharing)));
    }
    Ok(library)
}

/// One stored game with its download, without the shop assets
/// [`load_library`] adds. `None` for a missing or deleted game (an Epic
/// import of another account counts as deleted). A LaunchBox game without a
/// platform takes the first one in the shop cache, and the record keeps it.
/// The achievement counts are the larger of the record's and the watcher's
/// memory.
pub fn game_by_object_id(
    db: &Db,
    shop: &str,
    object_id: &str,
    auth: Option<&AuthContext>,
    memory: &crate::achievement_store::Memory,
) -> Option<LibraryGame> {
    use crate::achievement_store::{resolve_achievement_count, resolve_unlocked_achievement_count};

    let key = keys::game(shop, object_id);
    let stored: Obj = db.get_in(keys::GAMES, &key)?;
    let mut game = contextual_epic_game(stored, auth);
    if truthy(game.get("isDeleted")) {
        return None;
    }

    if game.get("shop").and_then(Value::as_str) == Some("launchbox")
        && !truthy(game.get("platform"))
        && let Some(platform) = cached_platform(db, &key)
    {
        game.insert("platform".into(), Value::String(platform.clone()));
        let _ = crate::library_actions::update_game_record(db, &key, |record| {
            record.insert("platform".into(), Value::String(platform));
        });
    }

    let unlocked = resolve_unlocked_achievement_count(
        memory,
        shop,
        object_id,
        game.get("unlockedAchievementCount").and_then(Value::as_f64),
    );
    let total = resolve_achievement_count(
        memory,
        shop,
        object_id,
        game.get("achievementCount").and_then(Value::as_f64),
    );
    let download: Option<Obj> = db.get_in(keys::DOWNLOADS, &key);

    game.insert("id".into(), Value::String(key));
    game.insert(
        "download".into(),
        download.map(Value::Object).unwrap_or(Value::Null),
    );
    game.insert("unlockedAchievementCount".into(), json_count(unlocked));
    game.insert("achievementCount".into(), json_count(total));
    Some(LibraryGame(game.into()))
}

/// A count as a JSON integer when it is one (readers use `as_u64`).
fn json_count(count: f64) -> Value {
    if count.fract() == 0.0 && count >= 0.0 {
        Value::from(count as u64)
    } else {
        Value::from(count)
    }
}

/// The first cached shop details of the game (any language) that name a
/// platform.
fn cached_platform(db: &Db, game_key: &str) -> Option<String> {
    let prefix = format!("{game_key}:");
    db.entries_with_prefix::<Obj>(keys::GAME_SHOP_CACHE, &prefix)
        .ok()?
        .into_iter()
        .find_map(|(_, value)| {
            value
                .get("platform")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
        })
}

fn truthy_value(value: &Value) -> bool {
    truthy(Some(value))
}

fn missing_on_available_storage(path: &str, steam_libraries: &mut Option<Vec<PathBuf>>) -> bool {
    if Path::new(path).exists() {
        return false;
    }
    let libraries = steam_libraries.get_or_insert_with(|| {
        crate::steam_apps::steam_location()
            .map(|steam| crate::steam_apps::library_folders(&steam))
            .unwrap_or_default()
    });
    crate::scan::executable_gone(path, libraries)
}

fn download_folder_gone(
    download: Option<&Obj>,
    steam_libraries: &mut Option<Vec<PathBuf>>,
) -> bool {
    let Some(download) = download else {
        return false;
    };
    let Some(root) = download
        .get("downloadPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
    else {
        return false;
    };
    let Some(folder) = download
        .get("folderName")
        .and_then(Value::as_str)
        .filter(|f| !f.is_empty())
    else {
        return false;
    };
    let path = Path::new(root).join(folder);
    if path.exists() {
        return false;
    }
    let root_path = Path::new(root);
    if root_path.is_dir() {
        let empty = std::fs::read_dir(root_path).is_ok_and(|mut e| e.next().is_none());
        return !(empty && storage_offline(root_path));
    }
    missing_on_available_storage(&path.to_string_lossy(), steam_libraries)
}

#[cfg(unix)]
fn storage_offline(root: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    fn is_mount_point(path: &Path) -> bool {
        let Some(parent) = path.parent() else {
            return true;
        };
        match (std::fs::metadata(path), std::fs::metadata(parent)) {
            (Ok(a), Ok(b)) => a.dev() != b.dev(),
            _ => false,
        }
    }

    let Ok(fstab) = std::fs::read_to_string("/etc/fstab") else {
        return false;
    };
    let targets: Vec<String> = fstab
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_whitespace().nth(1))
        .map(|t| t.replace("\\040", " "))
        .collect();
    root.ancestors()
        .filter(|a| *a != Path::new("/") && !a.as_os_str().is_empty())
        .any(|a| targets.iter().any(|t| Path::new(t) == a) && !is_mount_point(a))
}

#[cfg(not(unix))]
fn storage_offline(_root: &Path) -> bool {
    false
}

/// Clears the installer size when the installer was deleted outside Hydra.
fn resolve_installer_size(game: &Obj, download: Option<&Obj>) -> Option<Value> {
    let size = game.get("installerSizeInBytes").cloned();
    let (Some(size_value), Some(download)) = (size.as_ref(), download) else {
        return size;
    };
    if !truthy_value(size_value) {
        return size;
    }
    let folder = download
        .get("folderName")
        .and_then(Value::as_str)
        .filter(|f| !f.is_empty());
    let base = download.get("downloadPath").and_then(Value::as_str);
    match (folder, base) {
        (Some(folder), Some(base)) if !Path::new(base).join(folder).exists() => Some(Value::Null),
        _ => size,
    }
}

/// The first cached shop details with a platform, per game key.
fn platforms_from_shop_cache(db: &Db) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let _ = db.for_each::<Platform>(keys::GAME_SHOP_CACHE, |key, Platform(platform)| {
        let Some(platform) = platform else {
            return;
        };
        // `shop:objectId:language`
        if let Some((game_key, _language)) = key.rsplit_once(':') {
            out.entry(game_key.to_string()).or_insert(platform);
        }
    });
    out
}

struct Platform(Option<String>);

impl<'de> Deserialize<'de> for Platform {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;

        impl<'de> Visitor<'de> for Fields {
            type Value = Platform;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("shop details")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Platform, A::Error> {
                let mut platform = None;
                while let Some(key) = map.next_key::<String>()? {
                    if key == "platform" {
                        platform = match map.next_value::<Value>()? {
                            Value::String(name) => Some(name),
                            _ => None,
                        };
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(Platform(platform))
            }
        }

        deserializer.deserialize_map(Fields)
    }
}

fn store_priority(shop: &str) -> u8 {
    if shop == "steam" { 0 } else { 1 }
}

/// The member the row acts on: running first, then installed, then Steam.
fn select_operational(games: &[LibraryGame], running: &HashSet<String>) -> usize {
    let mut order: Vec<usize> = (0..games.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&games[a], &games[b]);
        let is_running =
            |g: &LibraryGame| running.contains(g.id()) || running.contains(&g.identity_key());
        is_running(b)
            .cmp(&is_running(a))
            .then(
                b.executable_path()
                    .is_some()
                    .cmp(&a.executable_path().is_some()),
            )
            .then(store_priority(a.shop()).cmp(&store_priority(b.shop())))
            .then(a.identity_key().cmp(&b.identity_key()))
    });
    order[0]
}

pub fn is_downloading(game: &LibraryGame) -> bool {
    matches!(game.download_status(), Some("active" | "extracting"))
        || game
            .download()
            .is_some_and(|d| d.get("extracting") == Some(&Value::Bool(true)))
}

fn download_priority(game: &LibraryGame) -> u8 {
    if is_downloading(game) {
        3
    } else if game.download_queued() || game.download_status() == Some("waiting") {
        2
    } else if matches!(game.download_status(), Some("paused" | "error")) {
        1
    } else {
        0
    }
}

/// The member whose download the row shows: downloading first, then
/// queued, then paused or failed; the operational member otherwise.
fn select_download(games: &[LibraryGame], operational: &LibraryGame) -> LibraryGame {
    let mut candidates: Vec<&LibraryGame> =
        games.iter().filter(|g| download_priority(g) > 0).collect();
    let operational_key = operational.identity_key();
    candidates.sort_by(|a, b| {
        download_priority(b)
            .cmp(&download_priority(a))
            .then((b.identity_key() == operational_key).cmp(&(a.identity_key() == operational_key)))
            .then(store_priority(a.shop()).cmp(&store_priority(b.shop())))
            .then(a.identity_key().cmp(&b.identity_key()))
    });
    candidates
        .first()
        .map(|g| (*g).clone())
        .unwrap_or_else(|| operational.clone())
}

/// Latest/earliest of ISO date strings, ignoring invalid ones.
fn pick_date<'a>(values: impl Iterator<Item = Option<&'a Arc<Cell>>>, latest: bool) -> Arc<Cell> {
    let mut best: Option<(i64, &Arc<Cell>)> = None;
    for value in values.flatten() {
        let Some(ms) = value.as_str().and_then(parse_iso_millis) else {
            continue;
        };
        let better = match best {
            None => true,
            Some((current, _)) => {
                if latest {
                    ms > current
                } else {
                    ms < current
                }
            }
        };
        if better {
            best = Some((ms, value));
        }
    }
    best.map(|(_, v)| v.clone()).unwrap_or_default()
}

/// Milliseconds since the epoch for the ISO-8601 strings stored dates use.
pub fn parse_iso_millis(text: &str) -> Option<i64> {
    // YYYY-MM-DDTHH:MM:SS(.sss)?Z
    let bytes = text.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let num = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hour, minute, second) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let mut millis = 0;
    if bytes.get(19) == Some(&b'.') {
        let digits: String = text[20..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let padded = format!("{digits:0<3}");
        millis = padded[..3].parse::<i64>().ok()?;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let (y, m) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis)
}

fn catalogue_game(operational: &LibraryGame, (shop, object_id): &(String, String)) -> Arc<Cell> {
    let mut game = Obj::new();
    game.insert("shop".into(), Value::String(shop.clone()));
    game.insert("objectId".into(), Value::String(object_id.clone()));
    let known = operational.shared("catalogueGame").filter(|known| {
        known
            .as_object()
            .is_some_and(|known| known.iter().eq(&game))
    });
    match known {
        Some(known) => known.clone(),
        None => Arc::new(Value::Object(game).into()),
    }
}

fn project_group(
    members: Vec<LibraryGame>,
    running: &HashSet<String>,
    sharing: &mut Sharing,
) -> Presentation {
    let operational_index = select_operational(&members, running);
    let operational = members[operational_index].clone();
    let candidates: Vec<(String, String)> = members
        .iter()
        .map(LibraryGame::catalogue_identity)
        .collect();
    let catalogue = candidates
        .iter()
        .find(|(shop, _)| shop == "steam")
        .unwrap_or(&candidates[0])
        .clone();
    let catalogue_key = format!("{}:{}", catalogue.0, catalogue.1);
    let presentation = members
        .iter()
        .find(|m| m.identity_key() == catalogue_key)
        .or_else(|| {
            members.iter().find(|m| {
                let (s, o) = m.catalogue_identity();
                format!("{s}:{o}") == catalogue_key
            })
        })
        .unwrap_or(&operational)
        .clone();

    let mut shops: Vec<String> = Vec::new();
    for member in &members {
        let list: Vec<String> = match member.get("availableShops").and_then(Value::as_array) {
            Some(list) => list
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            None => vec![member.shop().to_string()],
        };
        for shop in list {
            if !shops.contains(&shop) {
                shops.push(shop);
            }
        }
    }
    shops.sort_by_key(|s| store_priority(s));

    let mut game = operational.0.edit();
    let canonical = presentation
        .shared("canonicalId")
        .or_else(|| members.iter().find_map(|m| m.shared("canonicalId")))
        .cloned();
    game.set_opt("canonicalId", canonical);
    for field in [
        "title",
        "iconUrl",
        "logoImageUrl",
        "libraryHeroImageUrl",
        "libraryImageUrl",
        "coverImageUrl",
        "logoPosition",
        "downloadSources",
        "selectedArtworkTypes",
        "images",
    ] {
        game.set_opt(field, presentation.0.shared(field).cloned());
    }
    let custom_candidates: Vec<&LibraryGame> = std::iter::once(&operational)
        .chain(std::iter::once(&presentation))
        .chain(members.iter())
        .collect();
    for field in [
        "customIconUrl",
        "customLogoImageUrl",
        "customHeroImageUrl",
        "customCoverImageUrl",
    ] {
        let value = custom_candidates
            .iter()
            .find(|m| m.flag(field))
            .and_then(|m| m.shared(field).cloned())
            .unwrap_or_else(|| sharing.shared(Value::Null));
        game.set(field, value);
    }
    let download_game = select_download(&members, &operational);
    let download_game_id = match download_game.0.shared("id") {
        Some(id) if id.is_string() => id.clone(),
        _ => sharing.shared(Value::String(String::new())),
    };
    game.set("downloadGameId", download_game_id);
    game.set("catalogueGame", catalogue_game(&operational, &catalogue));
    game.set(
        "availableShops",
        sharing.shared(Value::Array(shops.into_iter().map(Value::String).collect())),
    );
    for field in [
        "playTimeInMilliseconds",
        "steamPlayTimeInMilliseconds",
        "epicPlayTimeInMilliseconds",
    ] {
        let total: f64 = members
            .iter()
            .map(|m| m.number(field).unwrap_or(0.0).max(0.0))
            .sum();
        game.set(field, sharing.shared(Value::from(total)));
    }
    let any = |field: &str| members.iter().any(|m| m.flag(field));
    for field in [
        "hasActiveSteamImport",
        "hasActiveEpicImport",
        "favorite",
        "isPinned",
        "isHiddenFromOthers",
    ] {
        game.set(field, sharing.shared(Value::Bool(any(field))));
    }
    game.set(
        "isConcealed",
        sharing.shared(Value::Bool(members.iter().all(|m| m.flag("isConcealed")))),
    );
    game.set(
        "pinnedDate",
        pick_date(members.iter().map(|m| m.0.shared("pinnedDate")), true),
    );
    let mut collection_ids: Vec<String> = Vec::new();
    for member in &members {
        for id in member.collection_ids() {
            if !collection_ids.contains(&id) {
                collection_ids.push(id);
            }
        }
    }
    game.set(
        "collectionIds",
        sharing.shared(Value::Array(
            collection_ids.into_iter().map(Value::String).collect(),
        )),
    );
    game.set(
        "lastTimePlayed",
        pick_date(members.iter().map(|m| m.0.shared("lastTimePlayed")), true),
    );
    game.set(
        "addedToLibraryAt",
        pick_date(
            members.iter().map(|m| m.0.shared("addedToLibraryAt")),
            false,
        ),
    );

    let game = LibraryGame(game.finish());
    Presentation {
        game,
        members,
        operational: operational_index,
        catalogue_shop: catalogue.0,
        catalogue_object_id: catalogue.1,
    }
}

/// Steam/Epic copies of one catalogue game as one row: only confirmed
/// catalogue links merge rows.
pub fn group_library_games(games: &[LibraryGame], running_ids: &[String]) -> Vec<Presentation> {
    let running: HashSet<String> = running_ids.iter().cloned().collect();
    let mut sharing = Sharing::default();
    group_members(games)
        .into_iter()
        .map(|members| project_group(members, &running, &mut sharing))
        .collect()
}

pub fn group_library_games_sharing(
    games: &[LibraryGame],
    known: &[Presentation],
) -> Vec<Presentation> {
    let address = |game: &LibraryGame| game.0.address();
    let known: HashMap<usize, &Presentation> = known
        .iter()
        .filter_map(|group| Some((address(group.members.first()?), group)))
        .collect();
    let running = HashSet::new();
    let mut sharing = Sharing::default();
    group_members(games)
        .into_iter()
        .map(|members| {
            let same = known.get(&address(&members[0])).filter(|group| {
                group
                    .members
                    .iter()
                    .map(address)
                    .eq(members.iter().map(address))
            });
            match same {
                Some(group) => (*group).clone(),
                None => project_group(members, &running, &mut sharing),
            }
        })
        .collect()
}

fn group_members(games: &[LibraryGame]) -> Vec<Vec<LibraryGame>> {
    let mut confirmed: HashMap<String, HashSet<String>> = HashMap::new();
    for game in games {
        let Some(canonical) = game.str("canonicalId").filter(|c| !c.is_empty()) else {
            continue;
        };
        if game.flag("isDeleted") || !matches!(game.shop(), "steam" | "epic") {
            continue;
        }
        let (shop, object) = game.catalogue_identity();
        confirmed
            .entry(format!("{shop}:{object}"))
            .or_default()
            .insert(canonical.to_string());
    }
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<LibraryGame>> = HashMap::new();
    let mut seen = HashSet::new();
    for game in games {
        let identity = game.identity_key();
        if game.flag("isDeleted") || !seen.insert(identity.clone()) {
            continue;
        }
        let canonical = game
            .str("canonicalId")
            .filter(|c| !c.is_empty())
            .map(str::to_string)
            .or_else(|| {
                confirmed
                    .get(&identity)
                    .filter(|set| set.len() == 1)
                    .and_then(|set| set.iter().next().cloned())
            });
        let key = match (matches!(game.shop(), "steam" | "epic"), canonical) {
            (true, Some(canonical)) => format!("catalogue:{canonical}"),
            _ => identity,
        };
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(game.clone());
    }
    order
        .into_iter()
        .filter_map(|key| groups.remove(&key))
        .collect()
}

/// Sort options of the library display menu and the sidebar filter menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    TitleAsc,
    TitleDesc,
    RecentlyPlayed,
    MostPlayed,
    Achievements,
    InstalledFirst,
    /// The library page's own order (drag to reorder; the page sorts it,
    /// the comparator falls back to title order).
    Custom,
}

impl SortBy {
    pub fn parse(value: &str) -> Self {
        match value {
            "title_desc" => SortBy::TitleDesc,
            "recently_played" => SortBy::RecentlyPlayed,
            "most_played" => SortBy::MostPlayed,
            "achievements" => SortBy::Achievements,
            "installed_first" => SortBy::InstalledFirst,
            "custom" => SortBy::Custom,
            _ => SortBy::TitleAsc,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            SortBy::TitleAsc => "title_asc",
            SortBy::TitleDesc => "title_desc",
            SortBy::RecentlyPlayed => "recently_played",
            SortBy::MostPlayed => "most_played",
            SortBy::Achievements => "achievements",
            SortBy::InstalledFirst => "installed_first",
            SortBy::Custom => "custom",
        }
    }
}

fn title_collator() -> &'static icu_collator::CollatorBorrowed<'static> {
    use std::sync::OnceLock;
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR.get_or_init(|| {
        let mut options = icu_collator::options::CollatorOptions::default();
        // Primary strength: ignore case and accents.
        options.strength = Some(icu_collator::options::Strength::Primary);
        icu_collator::Collator::try_new(Default::default(), options)
            .expect("root collation data is compiled in")
    })
}

/// Title order that ignores case and accents.
pub fn compare_titles(a: &str, b: &str) -> Ordering {
    title_collator().compare(a, b)
}

/// Locale order with the default options: case and accents only break ties
/// (unlike `str::cmp`, which puts every capital first).
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    use std::sync::OnceLock;
    static COLLATOR: OnceLock<icu_collator::CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR
        .get_or_init(|| {
            icu_collator::Collator::try_new(Default::default(), Default::default())
                .expect("root collation data is compiled in")
        })
        .compare(a, b)
}

pub fn sort_games(games: &mut [Presentation], sort_by: SortBy) {
    games.sort_by(|a, b| compare_presentations(a, b, sort_by));
}

/// The comparator of [`sort_games`].
pub fn compare_presentations(a: &Presentation, b: &Presentation, sort_by: SortBy) -> Ordering {
    {
        let (a, b) = (&a.game, &b.game);
        let first = match sort_by {
            SortBy::RecentlyPlayed => recently_played(a, b),
            SortBy::MostPlayed => Some(
                b.displayed_play_time()
                    .partial_cmp(&a.displayed_play_time())
                    .unwrap_or(Ordering::Equal),
            ),
            SortBy::Achievements => Some(achievement_rate(a, b)),
            SortBy::InstalledFirst => Some(b.is_installed().cmp(&a.is_installed())),
            SortBy::TitleDesc => return compare_titles(b.title(), a.title()),
            SortBy::TitleAsc | SortBy::Custom => Some(Ordering::Equal),
        };
        match first {
            // An undecided comparison counts as equal, with no title fallback.
            None => Ordering::Equal,
            Some(Ordering::Equal) => compare_titles(a.title(), b.title()),
            Some(order) => order,
        }
    }
}

/// Most recently played first; `None` when a play date can't be read.
fn recently_played(a: &LibraryGame, b: &LibraryGame) -> Option<Ordering> {
    // Only a null `lastTimePlayed` is never played: an absent field counts
    // as played, with no date to read.
    let played = |g: &LibraryGame| g.0.get("lastTimePlayed") != Some(&Value::Null);
    let (a_played, b_played) = (played(a), played(b));
    if a_played && b_played {
        let time = |g: &LibraryGame| g.str("lastTimePlayed").and_then(parse_iso_millis);
        return match (time(a), time(b)) {
            (Some(a), Some(b)) => Some(b.cmp(&a)),
            _ => None,
        };
    }
    Some(b_played.cmp(&a_played))
}

/// Higher completion rate first, then more unlocked; games without
/// achievements last.
fn achievement_rate(a: &LibraryGame, b: &LibraryGame) -> Ordering {
    let a_total = a.number("achievementCount").unwrap_or(0.0);
    let b_total = b.number("achievementCount").unwrap_or(0.0);
    if a_total == 0.0 || b_total == 0.0 {
        if a_total == b_total {
            return Ordering::Equal;
        }
        return if a_total == 0.0 {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    let a_unlocked = a.number("unlockedAchievementCount").unwrap_or(0.0);
    let b_unlocked = b.number("unlockedAchievementCount").unwrap_or(0.0);
    let rate = b_unlocked * a_total - a_unlocked * b_total;
    if rate != 0.0 {
        return if rate > 0.0 {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }
    (b_unlocked - a_unlocked)
        .partial_cmp(&0.0)
        .unwrap_or(Ordering::Equal)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    All,
    Pc,
    Classics,
}

impl Category {
    pub fn parse(value: &str) -> Self {
        match value {
            "pc" | "steam_library" => Category::Pc,
            "classics" => Category::Classics,
            _ => Category::All,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Pc => "pc",
            Self::Classics => "classics",
        }
    }

    pub fn shows_sources(self) -> bool {
        matches!(self, Category::All | Category::Pc)
    }
    pub fn shows_platforms(self) -> bool {
        matches!(self, Category::All | Category::Classics)
    }
}

/// Where the game came from: an Epic or Steam import, else Hydra.
pub fn game_source(game: &LibraryGame) -> &'static str {
    if game.shop() == "epic" && game.flag("hasActiveEpicImport") {
        "epic"
    } else if game.0.get("hasActiveSteamImport") == Some(&Value::Bool(true)) {
        "steam"
    } else {
        "hydra"
    }
}

/// The rows of a category with the chosen sources (PC games) and platforms
/// (classics).
pub fn filter_games<'a>(
    games: &'a [Presentation],
    category: Category,
    sources: &[String],
    platforms: &[String],
) -> Vec<&'a Presentation> {
    let classics = |p: &Presentation| p.game.shop() == "launchbox";
    let in_category: Vec<&Presentation> = games
        .iter()
        .filter(|p| match category {
            Category::Pc => !classics(p),
            Category::Classics => classics(p),
            Category::All => true,
        })
        .collect();
    let sources: HashSet<&str> = if category.shows_sources() {
        sources.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    let platforms: HashSet<&str> = if category.shows_platforms() {
        platforms.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    if sources.is_empty() && platforms.is_empty() {
        return in_category;
    }
    in_category
        .into_iter()
        .filter(|p| {
            if classics(p) {
                return platforms.is_empty()
                    || p.game
                        .str("platform")
                        .is_some_and(|pl| platforms.contains(pl));
            }
            sources.is_empty() || p.members.iter().any(|m| sources.contains(game_source(m)))
        })
        .collect()
}

/// The sources the library has, and whether any game is an import.
pub fn available_sources(games: &[Presentation]) -> (Vec<&'static str>, bool) {
    let mut set = HashSet::from(["hydra"]);
    let mut imported = false;
    for group in games {
        for member in &group.members {
            set.insert(game_source(member));
            if member.0.get("hasActiveSteamImport") == Some(&Value::Bool(true))
                || (member.shop() == "epic" && member.flag("hasActiveEpicImport"))
            {
                imported = true;
            }
        }
    }
    (
        ["hydra", "steam", "epic"]
            .into_iter()
            .filter(|s| set.contains(s))
            .collect(),
        imported,
    )
}

/// The import badge of a row: Steam before Epic.
pub fn badge_source(group: &Presentation) -> Option<&'static str> {
    let active: Vec<&LibraryGame> = group
        .members
        .iter()
        .filter(|m| !m.flag("isDeleted"))
        .collect();
    if active
        .iter()
        .any(|m| m.0.get("hasActiveSteamImport") == Some(&Value::Bool(true)))
    {
        Some("steam")
    } else if active
        .iter()
        .any(|m| m.0.get("hasActiveEpicImport") == Some(&Value::Bool(true)))
    {
        Some("epic")
    } else {
        None
    }
}

/// The title without diacritics, in lowercase, for the sidebar filter.
pub fn search_key(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let base = fold_diacritic(ch);
        let _ = write!(out, "{}", base.to_lowercase());
    }
    out
}

/// Latin letters with diacritics -> base letter.
fn fold_diacritic(ch: char) -> char {
    const MAP: &[(&str, char)] = &[
        ("ÀÁÂÃÄÅĀĂĄǍǺ", 'A'),
        ("àáâãäåāăąǎǻª", 'a'),
        ("ÇĆĈĊČ", 'C'),
        ("çćĉċč", 'c'),
        ("ÐĎĐ", 'D'),
        ("ðďđ", 'd'),
        ("ÈÉÊËĒĔĖĘĚ", 'E'),
        ("èéêëēĕėęě", 'e'),
        ("ĜĞĠĢ", 'G'),
        ("ĝğġģ", 'g'),
        ("ĤĦ", 'H'),
        ("ĥħ", 'h'),
        ("ÌÍÎÏĨĪĬĮİǏ", 'I'),
        ("ìíîïĩīĭįıǐ", 'i'),
        ("Ĵ", 'J'),
        ("ĵ", 'j'),
        ("Ķ", 'K'),
        ("ķ", 'k'),
        ("ĹĻĽĿŁ", 'L'),
        ("ĺļľŀł", 'l'),
        ("ÑŃŅŇ", 'N'),
        ("ñńņňŉ", 'n'),
        ("ÒÓÔÕÖØŌŎŐƠǑǾ", 'O'),
        ("òóôõöøōŏőơǒǿº", 'o'),
        ("ŔŖŘ", 'R'),
        ("ŕŗř", 'r'),
        ("ŚŜŞŠ", 'S'),
        ("śŝşšſ", 's'),
        ("ŢŤŦ", 'T'),
        ("ţťŧ", 't'),
        ("ÙÚÛÜŨŪŬŮŰŲƯǓǕǗǙǛ", 'U'),
        ("ùúûüũūŭůűųưǔǖǘǚǜ", 'u'),
        ("ÝŸŶ", 'Y'),
        ("ýÿŷ", 'y'),
        ("Ŵ", 'W'),
        ("ŵ", 'w'),
        ("ŹŻŽ", 'Z'),
        ("źżž", 'z'),
    ];
    if ch.is_ascii() {
        return ch;
    }
    for (set, base) in MAP {
        if set.contains(ch) {
            return *base;
        }
    }
    ch
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hidden_and_shared_rows_match_the_whole_library() {
        let dir = std::env::temp_dir().join(format!("hydra-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(&dir).unwrap();
        for index in 0..FEW_GAMES + 10 {
            let id = index.to_string();
            let mut game = json!({ "shop": "steam", "objectId": id, "title": "Stored" });
            game["isConcealed"] = json!(index % 10 == 0);
            game["isDeleted"] = json!(index == 20);
            db.put_in(keys::GAMES, &keys::game("steam", &id), &game)
                .unwrap();
            let assets = json!({ "title": format!("Title {id}"), "iconUrl": "icon" });
            db.put_in(keys::GAME_SHOP_ASSETS, &keys::game("steam", &id), &assets)
                .unwrap();
        }
        let copy = json!({
            "shop": "epic",
            "objectId": "copy",
            "title": "Copy",
            "canonicalId": "one",
            "catalogueGame": { "shop": "steam", "objectId": "1" },
        });
        db.put_in(keys::GAMES, "epic:copy", &copy).unwrap();

        let all = load_library(&db, Collection::All, None).unwrap();
        let concealed = |concealed: bool| -> Vec<LibraryGame> {
            all.iter()
                .filter(|game| game.flag("isConcealed") == concealed)
                .cloned()
                .collect()
        };
        let title = |id: &str| {
            all.iter()
                .find(|game| game.object_id() == id)
                .unwrap()
                .title()
        };
        assert_eq!(all.len(), FEW_GAMES + 10);
        assert_eq!((title("1"), title("copy")), ("Title 1", "Title 1"));
        let hidden = load_library(&db, Collection::Hidden, None).unwrap();
        assert_eq!(hidden.len(), 7);
        assert_eq!(hidden, concealed(true));
        let visible = concealed(false);
        assert_eq!(
            load_library(&db, Collection::Visible, None).unwrap(),
            visible
        );

        let groups = group_library_games(&visible, &[]);
        assert_eq!(
            group_library_games_sharing(&all, &groups),
            group_library_games(&all, &[])
        );
        drop(db);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
