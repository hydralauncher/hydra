//! Steam's non-Steam game shortcuts: `userdata/<id>/config/shortcuts.vdf`
//! and the grid artwork next to it. Reading and writing the binary file,
//! checking, creating and deleting a game's shortcut, its artwork, and the
//! classics' Hydra launch target.
//!
//! The file is kept as a lossless tree, so the other shortcuts are written
//! back byte for byte; only the `shortcuts` entries are renumbered 0..n.
//! Field names are matched without case: Steam itself writes `AppName`,
//! other tools write `appname`.

use std::path::{Path, PathBuf};

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::library_actions;

type Obj = Map<String, Value>;

const TYPE_MAP: u8 = 0x00;
const TYPE_STRING: u8 = 0x01;
const TYPE_INT: u8 = 0x02;
const MAP_END: u8 = 0x08;

/// A binary VDF value: a map, a string or an int32.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Map(Vec<(String, Node)>),
    /// The raw bytes (UTF-8 in practice), written back unchanged.
    Str(Vec<u8>),
    Int(u32),
}

impl Node {
    pub fn str(value: &str) -> Self {
        Node::Str(value.as_bytes().to_vec())
    }

    /// The field `key` of a map, without case.
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Node::Str(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        }
    }

    pub fn int(&self, key: &str) -> Option<u32> {
        match self.get(key)? {
            Node::Int(value) => Some(*value),
            _ => None,
        }
    }
}

fn read_cstr(buf: &[u8], i: &mut usize) -> Result<Vec<u8>, String> {
    let start = *i;
    let end = buf[start..]
        .iter()
        .position(|b| *b == 0)
        .ok_or("shortcuts.vdf: unterminated string")?;
    *i = start + end + 1;
    Ok(buf[start..start + end].to_vec())
}

fn parse_map(buf: &[u8], i: &mut usize, depth: usize) -> Result<Vec<(String, Node)>, String> {
    if depth > 32 {
        return Err("shortcuts.vdf: nested too deep".into());
    }
    let mut entries = Vec::new();
    while *i < buf.len() {
        let kind = buf[*i];
        *i += 1;
        if kind == MAP_END {
            break;
        }
        let key = String::from_utf8_lossy(&read_cstr(buf, i)?).into_owned();
        let value = match kind {
            TYPE_MAP => Node::Map(parse_map(buf, i, depth + 1)?),
            TYPE_STRING => Node::Str(read_cstr(buf, i)?),
            TYPE_INT => {
                let bytes = buf
                    .get(*i..*i + 4)
                    .ok_or("shortcuts.vdf: truncated number")?;
                *i += 4;
                Node::Int(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            }
            // Refusing keeps a file this reader doesn't understand from being
            // rewritten.
            other => return Err(format!("shortcuts.vdf: unknown type {other:#x} at {key}")),
        };
        entries.push((key, value));
    }
    Ok(entries)
}

/// The file's top-level map.
pub fn parse(buf: &[u8]) -> Result<Node, String> {
    let mut i = 0;
    Ok(Node::Map(parse_map(buf, &mut i, 0)?))
}

fn write_value(node: &Node, out: &mut Vec<u8>) {
    match node {
        Node::Str(bytes) => {
            out.extend_from_slice(bytes);
            out.push(0);
        }
        Node::Int(value) => out.extend_from_slice(&value.to_le_bytes()),
        Node::Map(entries) => {
            for (key, value) in entries {
                out.push(match value {
                    Node::Map(_) => TYPE_MAP,
                    Node::Str(_) => TYPE_STRING,
                    Node::Int(_) => TYPE_INT,
                });
                out.extend_from_slice(key.as_bytes());
                out.push(0);
                write_value(value, out);
            }
            out.push(MAP_END);
        }
    }
}

/// A file of `shortcuts`, keyed "0".."n-1".
pub fn write(shortcuts: &[Node]) -> Vec<u8> {
    let entries = shortcuts
        .iter()
        .enumerate()
        .map(|(index, shortcut)| (index.to_string(), shortcut.clone()))
        .collect();
    let root = Node::Map(vec![("shortcuts".into(), Node::Map(entries))]);
    let mut out = Vec::new();
    write_value(&root, &mut out);
    out
}

/// The `shortcuts` entries of a parsed file.
pub fn entries(root: &Node) -> Vec<Node> {
    match root.get("shortcuts") {
        Some(Node::Map(entries)) => entries.iter().map(|(_, v)| v.clone()).collect(),
        _ => Vec::new(),
    }
}

/// CRC-32/ISO-HDLC over the bytes.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The shortcut's app id: the CRC-32 of the executable path and the name,
/// with the top bit set.
pub fn app_id(exe_path: &str, game_name: &str) -> u32 {
    crc32(format!("{exe_path}{game_name}").as_bytes()) | 0x8000_0000
}

/// The path's folder, `.` when it has none.
fn dirname(path: &str) -> String {
    match Path::new(path).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_string_lossy().into_owned(),
        _ => ".".into(),
    }
}

/// A new shortcut entry.
pub fn compose(
    title: &str,
    executable_path: &str,
    icon_path: Option<&str>,
    open_vr: bool,
    app_id_seed: Option<&str>,
    launch_options: &str,
) -> Node {
    let flag = |value: bool| Node::Int(u32::from(value));
    Node::Map(vec![
        (
            "appid".into(),
            Node::Int(app_id(executable_path, app_id_seed.unwrap_or(title))),
        ),
        ("appname".into(), Node::str(title)),
        ("Exe".into(), Node::str(&format!("\"{executable_path}\""))),
        (
            "StartDir".into(),
            Node::str(&format!("\"{}\"", dirname(executable_path))),
        ),
        ("icon".into(), Node::str(icon_path.unwrap_or_default())),
        ("ShortcutPath".into(), Node::str("")),
        ("LaunchOptions".into(), Node::str(launch_options)),
        ("IsHidden".into(), flag(false)),
        ("AllowDesktopConfig".into(), flag(true)),
        ("AllowOverlay".into(), flag(true)),
        ("OpenVR".into(), flag(open_vr)),
        ("Devkit".into(), flag(false)),
        ("DevkitGameID".into(), Node::str("")),
        ("DevkitOverrideAppID".into(), flag(false)),
        ("LastPlayTime".into(), Node::Int(0)),
        ("FlatpakAppID".into(), Node::str("")),
    ])
}

/// The Steam users: the folders under `userdata` (numeric names only).
pub fn user_ids(steam: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(steam.join("userdata")) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    ids.sort();
    ids
}

fn config_dir(steam: &Path, user: &str) -> PathBuf {
    steam.join("userdata").join(user).join("config")
}

/// The user's shortcuts (none when there is no file).
pub fn read_shortcuts(steam: &Path, user: &str) -> Result<Vec<Node>, String> {
    let path = config_dir(steam, user).join("shortcuts.vdf");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(entries(&parse(&bytes)?))
}

pub fn write_shortcuts(steam: &Path, user: &str, shortcuts: &[Node]) -> Result<(), String> {
    let path = config_dir(steam, user).join("shortcuts.vdf");
    std::fs::write(&path, write(shortcuts)).map_err(|e| format!("{}: {e}", path.display()))
}

/// `hydralauncher://run?shop=…&objectId=…`, the values form-encoded.
pub fn run_deep_link(shop: &str, object_id: &str) -> String {
    let encode = |text: &str| -> String {
        text.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                    (b as char).to_string()
                }
                b' ' => "+".to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    format!(
        "hydralauncher://run?shop={}&objectId={}",
        encode(shop),
        encode(object_id)
    )
}

/// Hydra's launch target: the AppImage, the snap command, else this exe.
pub fn hydra_executable_path() -> String {
    if let Some(app_image) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        return app_image.to_string_lossy().into_owned();
    }
    if let Ok(instance) = std::env::var("SNAP_INSTANCE_NAME")
        && !instance.is_empty()
    {
        let snap_name = std::env::var("SNAP_NAME")
            .unwrap_or_else(|_| instance.split('_').next().unwrap_or_default().to_string());
        let app_name = std::env::var("SNAP_APP_NAME").unwrap_or_else(|_| snap_name.clone());
        let command = if app_name == snap_name {
            instance
        } else {
            format!("{instance}.{app_name}")
        };
        return format!("/snap/bin/{command}");
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The deep link, quoted for a Linux Exec line.
pub fn shortcut_arguments(deep_link: &str) -> String {
    if cfg!(target_os = "linux") {
        format!("\"{}\"", deep_link.replace('"', "\\\""))
    } else {
        deep_link.to_string()
    }
}

fn text(game: &Obj, key: &str) -> Option<String> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn shortcut_app_id(game: &Obj) -> Option<u32> {
    game.get("steamShortcutAppId")
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
        .filter(|id| *id != 0)
}

/// A shortcut for the game found without its app id: the classics by launch
/// options, other games by executable or title.
fn matches_game(game: &Obj, shop: &str, object_id: &str, shortcut: &Node) -> bool {
    if shop == "launchbox" {
        let arguments = shortcut_arguments(&run_deep_link(shop, object_id));
        return shortcut.text("LaunchOptions").as_deref() == Some(arguments.as_str());
    }
    let executable = text(game, "executablePath");
    (executable.is_some() && shortcut.text("Exe") == executable)
        || shortcut.text("appname") == text(game, "title")
}

fn has_launch_target(game: &Obj, shop: &str) -> bool {
    text(game, "executablePath").is_some() || shop == "launchbox"
}

/// Whether any Steam user has the game's shortcut. A match found by name or
/// executable stores its app id on the game.
pub fn check(db: &Db, steam: Option<&Path>, shop: &str, object_id: &str) -> Result<bool, String> {
    let key = keys::game(shop, object_id);
    let Some(game) = db.get_in::<Obj>(keys::GAMES, &key) else {
        return Ok(false);
    };
    if !has_launch_target(&game, shop) {
        return Ok(false);
    }
    let Some(steam) = steam else {
        return Ok(false);
    };
    let users = user_ids(steam);
    if users.is_empty() {
        return Ok(false);
    }
    let find = |predicate: &dyn Fn(&Node) -> bool| -> Result<Option<Node>, String> {
        for user in &users {
            if let Some(found) = read_shortcuts(steam, user)?.into_iter().find(predicate) {
                return Ok(Some(found));
            }
        }
        Ok(None)
    };
    if let Some(stored) = shortcut_app_id(&game)
        && find(&|item: &Node| {
            item.int("appid") == Some(stored)
                && (shop != "launchbox" || matches_game(&game, shop, object_id, item))
        })?
        .is_some()
    {
        return Ok(true);
    }
    let Some(found) = find(&|item: &Node| matches_game(&game, shop, object_id, item))? else {
        return Ok(false);
    };
    // Store the app id on the game.
    if shortcut_app_id(&game).is_none()
        && let Some(app_id) = found.int("appid").filter(|id| *id != 0)
    {
        let _ = library_actions::update_game_record(db, &key, |game| {
            game.insert("steamShortcutAppId".into(), json!(app_id));
        });
        log::info!("Updated game {key} with steamShortcutAppId: {app_id}");
    }
    Ok(true)
}

/// The format Steam wants for an artwork file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetFormat {
    Ico,
    Jpeg,
    Png,
}

/// Keeps a file already in the format, else converts it (the icon as a
/// 256x256 cover crop, JPEGs over black).
pub fn convert_asset(source: &[u8], format: AssetFormat) -> Result<Vec<u8>, String> {
    use image::ImageFormat;
    let detected = image::guess_format(source).ok();
    match (format, detected) {
        (AssetFormat::Ico, Some(ImageFormat::Ico))
        | (AssetFormat::Png, Some(ImageFormat::Png))
        | (AssetFormat::Jpeg, Some(ImageFormat::Jpeg)) => return Ok(source.to_vec()),
        _ => {}
    }
    let image = image::load_from_memory(source).map_err(|e| e.to_string())?;
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        AssetFormat::Ico => image
            .resize_to_fill(256, 256, image::imageops::FilterType::Lanczos3)
            .write_to(&mut out, ImageFormat::Ico),
        AssetFormat::Png => image.write_to(&mut out, ImageFormat::Png),
        AssetFormat::Jpeg => {
            // Over black, JPEG quality 90.
            let rgba = image.to_rgba8();
            let rgb = image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let [r, g, b, a] = rgba.get_pixel(x, y).0;
                let over = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
                image::Rgb([over(r), over(g), over(b)])
            });
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
                .encode_image(&rgb)
                .map_err(|e| e.to_string())
                .map(|_| ())?;
            Ok(())
        }
    }
    .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// The artwork Steam shows for the shortcut, as URLs (`local:` for files).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetUrls {
    pub icon: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub cover: Option<String>,
    pub library: Option<String>,
}

/// The shop assets with the picked artwork in place of the shop's.
pub fn compose_with_artwork(assets: &mut Obj, selection: Option<&Value>) {
    let Some(selected) = selection.and_then(|s| s.get("selected")) else {
        return;
    };
    for (kind, field) in [
        ("icon", "iconUrl"),
        ("logo", "logoImageUrl"),
        ("hero", "libraryHeroImageUrl"),
        ("grid", "coverImageUrl"),
    ] {
        if let Some(url) = selected
            .get(kind)
            .and_then(|s| s.get("url"))
            .and_then(Value::as_str)
        {
            assets.insert(field.into(), json!(url));
        }
    }
}

/// The game's custom artwork, else the shop's.
pub fn asset_urls(game: &Obj, assets: Option<&Obj>) -> AssetUrls {
    let asset = |key: &str| assets.and_then(|a| text(a, key));
    AssetUrls {
        icon: text(game, "customIconUrl").or_else(|| asset("iconUrl")),
        hero: text(game, "customHeroImageUrl").or_else(|| asset("libraryHeroImageUrl")),
        logo: text(game, "customLogoImageUrl").or_else(|| asset("logoImageUrl")),
        cover: text(game, "customCoverImageUrl").or_else(|| asset("coverImageUrl")),
        library: asset("libraryImageUrl"),
    }
}

/// Fetch (or read a `local:` file), convert, save. None on any failure (the
/// shortcut is made without it).
fn download_asset(
    path: &Path,
    format: AssetFormat,
    url: Option<&str>,
    fetch: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<PathBuf> {
    let url = url?;
    let result = (|| -> Result<PathBuf, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let source = match url.strip_prefix("local:") {
            Some(local) => std::fs::read(local).map_err(|e| e.to_string())?,
            None => fetch(url).ok_or_else(|| format!("download failed: {url}"))?,
        };
        let converted = convert_asset(&source, format)?;
        std::fs::write(path, converted).map_err(|e| e.to_string())?;
        Ok(path.to_path_buf())
    })();
    match result {
        Ok(path) => Some(path),
        Err(error) => {
            log::error!("Failed to download asset {error}");
            None
        }
    }
}

/// The Steam shortcut's downloaded artwork, in `<Assets>/<shop>-<objectId>`.
#[derive(Clone, Debug, Default)]
pub struct Downloaded {
    pub icon: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub cover: Option<PathBuf>,
    pub library: Option<PathBuf>,
}

/// Downloads and converts the shortcut's artwork.
pub fn download_assets(
    assets_dir: &Path,
    urls: &AssetUrls,
    fetch: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Downloaded {
    let get = |name: &str, format, url: &Option<String>| {
        download_asset(&assets_dir.join(name), format, url.as_deref(), fetch)
    };
    Downloaded {
        icon: get("icon.ico", AssetFormat::Ico, &urls.icon),
        hero: get("hero.jpg", AssetFormat::Jpeg, &urls.hero),
        logo: get("logo.png", AssetFormat::Png, &urls.logo),
        cover: get("cover.jpg", AssetFormat::Jpeg, &urls.cover),
        library: get("library.jpg", AssetFormat::Jpeg, &urls.library),
    }
}

/// Skips a user who already has it (same title, or the same launch options
/// for classics), copies the grid artwork, appends the shortcut.
fn add_for_user(
    steam: &Path,
    user: &str,
    shortcut: &Node,
    title: &str,
    shop: &str,
    assets: &Downloaded,
) -> Result<(), String> {
    log::info!("Adding shortcut for Steam user {user}");
    let mut shortcuts = read_shortcuts(steam, user)?;
    let duplicate = if shop == "launchbox" {
        let options = shortcut.text("LaunchOptions");
        shortcuts.iter().any(|s| s.text("LaunchOptions") == options)
    } else {
        shortcuts
            .iter()
            .any(|s| s.text("appname").as_deref() == Some(title))
    };
    if duplicate {
        return Ok(());
    }
    let app_id = shortcut.int("appid").unwrap_or_default();
    let grid = config_dir(steam, user).join("grid");
    std::fs::create_dir_all(&grid).map_err(|e| e.to_string())?;
    for (source, name) in [
        (&assets.hero, format!("{app_id}_hero.jpg")),
        (&assets.logo, format!("{app_id}_logo.png")),
        (&assets.cover, format!("{app_id}p.jpg")),
        (&assets.library, format!("{app_id}.jpg")),
    ] {
        if let Some(source) = source.as_ref().filter(|s| s.exists()) {
            log::info!("Copying Steam asset {}", source.display());
            std::fs::copy(source, grid.join(&name)).map_err(|e| e.to_string())?;
        }
    }
    shortcuts.push(shortcut.clone());
    write_shortcuts(steam, user, &shortcuts)
}

/// What [`create`] needs besides the database.
pub struct CreateEnv<'a> {
    pub steam: Option<&'a Path>,
    /// `<userData>/Assets`
    pub assets_root: &'a Path,
    /// The shop assets (with the artwork selection applied); None for custom games.
    pub shop_assets: Option<Obj>,
    pub fetch: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// `~/.local/share/Steam`, where the shortcut's Wine prefix goes on Linux.
    pub linux_steam_root: Option<PathBuf>,
}

/// The shortcut for every Steam user, its artwork in their grid folders, the
/// app id on the game (and on Linux, Steam's compatdata prefix as the game's
/// Wine prefix).
pub fn create(
    db: &Db,
    env: &CreateEnv<'_>,
    shop: &str,
    object_id: &str,
    open_vr: bool,
) -> Result<(), String> {
    let key = keys::game(shop, object_id);
    let Some(game) = db.get_in::<Obj>(keys::GAMES, &key) else {
        return Ok(());
    };
    if !has_launch_target(&game, shop) {
        return Err("No executable path found for game".into());
    }
    let is_classics = shop == "launchbox";
    if is_classics {
        let disc = text(&game, "selectedDiscPath").or_else(|| {
            game.get("discs")
                .and_then(Value::as_array)
                .and_then(|d| d.first())
                .and_then(|d| d.get("path"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        if !disc.is_some_and(|d| Path::new(&d).exists()) {
            return Err("Classic games need an available disc before creating a shortcut".into());
        }
    }
    let steam = env.steam.ok_or("No Steam user ID found")?;
    let users = user_ids(steam);
    if users.is_empty() {
        log::error!("No Steam user ID found");
        return Err("No Steam user ID found".into());
    }
    let urls = asset_urls(&game, env.shop_assets.as_ref());
    let downloaded = download_assets(
        &env.assets_root.join(format!("{shop}-{object_id}")),
        &urls,
        env.fetch,
    );
    let title = text(&game, "title").unwrap_or_default();
    let deep_link = is_classics.then(|| run_deep_link(shop, object_id));
    let (executable, launch_options) = match &deep_link {
        Some(link) => (hydra_executable_path(), shortcut_arguments(link)),
        None => (
            text(&game, "executablePath").unwrap_or_default(),
            String::new(),
        ),
    };
    let icon = downloaded
        .icon
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let shortcut = compose(
        &title,
        &executable,
        icon.as_deref(),
        open_vr,
        deep_link.as_deref(),
        &launch_options,
    );
    for user in &users {
        add_for_user(steam, user, &shortcut, &title, shop, &downloaded)?;
    }
    let app_id = shortcut.int("appid").unwrap_or_default();
    let _ = library_actions::update_game_record(db, &key, |game| {
        game.insert("steamShortcutAppId".into(), json!(app_id));
    });
    // On Linux, Steam's compatdata prefix becomes the game's Wine prefix.
    if cfg!(target_os = "linux")
        && !is_classics
        && text(&game, "winePrefixPath").is_none()
        && let Some(root) = &env.linux_steam_root
    {
        let prefix = root
            .join("steamapps")
            .join("compatdata")
            .join(app_id.to_string())
            .join("pfx");
        std::fs::create_dir_all(&prefix).map_err(|e| e.to_string())?;
        let _ = library_actions::update_game_record(db, &key, |game| {
            game.insert("steamShortcutAppId".into(), json!(app_id));
            game.insert(
                "winePrefixPath".into(),
                json!(prefix.to_string_lossy().into_owned()),
            );
        });
    }
    Ok(())
}

/// The shortcut and its grid artwork from every Steam user, then the app id
/// from the game. False when there was nothing to do.
pub fn delete(db: &Db, steam: Option<&Path>, shop: &str, object_id: &str) -> Result<bool, String> {
    let key = keys::game(shop, object_id);
    let Some(game) = db.get_in::<Obj>(keys::GAMES, &key) else {
        log::info!("[deleteSteamShortcut] No game or executable found for {shop}-{object_id}");
        return Ok(false);
    };
    if !has_launch_target(&game, shop) {
        log::info!("[deleteSteamShortcut] No game or executable found for {shop}-{object_id}");
        return Ok(false);
    }
    let title = text(&game, "title").unwrap_or_default();
    let Some(app_id) = shortcut_app_id(&game) else {
        log::info!("[deleteSteamShortcut] No Steam App ID for {title}");
        return Ok(false);
    };
    let users = steam.map(user_ids).unwrap_or_default();
    let Some(steam) = steam.filter(|_| !users.is_empty()) else {
        log::error!("[deleteSteamShortcut] No Steam users found");
        return Ok(false);
    };
    log::info!("[deleteSteamShortcut] Removing Steam shortcut for {title} (AppID: {app_id})");
    for user in &users {
        let shortcuts = read_shortcuts(steam, user)?;
        if !shortcuts.iter().any(|s| s.int("appid") == Some(app_id)) {
            log::info!("[deleteSteamShortcut] No matching shortcut for user {user}");
            continue;
        }
        let kept: Vec<Node> = shortcuts
            .into_iter()
            .filter(|s| s.int("appid") != Some(app_id))
            .collect();
        write_shortcuts(steam, user, &kept)?;
        log::info!("[deleteSteamShortcut] Shortcut removed for user {user}");
        let grid = config_dir(steam, user).join("grid");
        for file in [
            format!("{app_id}_hero.jpg"),
            format!("{app_id}_logo.png"),
            format!("{app_id}p.jpg"),
            format!("{app_id}.jpg"),
            format!("{app_id}.ico"),
        ] {
            let path = grid.join(&file);
            if path.exists() && std::fs::remove_file(&path).is_ok() {
                log::info!("[deleteSteamShortcut] Deleted asset: {file}");
            }
        }
    }
    let _ = library_actions::update_game_record(db, &key, |game| {
        game.remove("steamShortcutAppId");
    });
    log::info!("[deleteSteamShortcut] Cleared steamShortcutAppId for {title}");
    Ok(true)
}
