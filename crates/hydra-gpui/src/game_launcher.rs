//! The game launcher window: a frameless 550x320 window centered on the
//! primary display while a game starts, with the cover over its blurred
//! self, the title, what the launch is doing (the common redistributables
//! preflight, the compatibility layer, the achievements file) with the
//! stepping dots, Open Hydra while the main window is hidden, the playtime,
//! achievements and Proton.
//!
//! It opens once the cover is loaded and its average color picked (the
//! background is composed once on a worker: the blurred cover, or the
//! default gradient, under the dark overlay and the accent glow), and closes
//! itself 5 s after the preflight is done (1 s once the game started), or
//! when the process watcher sees a game open (Linux: it shows the game
//! started first).
//!
//! `HYDRA_DEV_GAME_LAUNCHER=<shop>:<objectId>` opens it for a library game
//! without launching anything; `HYDRA_DEV_GAME_LAUNCHER_STATUS=<preflight|
//! installing|compat|compat-failed|achievements>` holds it on a status.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, RenderImage, SharedString, Styled, StyledImage, Window, WindowBounds,
    WindowControlArea, WindowOptions, div, img, prelude::*, px, size, svg,
};
use hydra_db::keys;
use image::{Rgba as Px, RgbaImage, imageops::FilterType};
use serde_json::{Map, Value};

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex};

const WIDTH: f32 = 550.;
const HEIGHT: f32 = 320.;
/// The background is composed at 2x for HiDPI screens.
const SCALE: u32 = 2;
/// Below this many minutes the playtime shows in minutes, else in hours.
const MAX_MINUTES: f64 = 120.;
/// The auto close's delays: after the preflight, and once the game started.
const AUTO_CLOSE: Duration = Duration::from_millis(5_000);
const STARTED_CLOSE: Duration = Duration::from_millis(1_000);
/// A preflight that hasn't reported after 3 s isn't running.
const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(3);

/// The compatibility layer's status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compat {
    #[default]
    Idle,
    Preparing,
    /// macOS: Hydra's Wine, on the first Windows game.
    DownloadingWine,
    InstallingWine,
    /// What Steam does before its game runs, as the text's key.
    Steam(&'static str),
    SteamStops,
    SteamGameRuns,
    Failed,
}

/// The launch's statuses and the preflight progress.
#[derive(Clone, Debug, Default)]
struct Statuses {
    key: String,
    preflight: Option<(String, Option<String>)>,
    compat: Compat,
    compat_detail: Option<String>,
    achievements: Option<(String, Option<String>)>,
    game_started: bool,
}

thread_local! {
    static STATUSES: RefCell<Statuses> = RefCell::new(Statuses::default());
    static OPEN: RefCell<Option<AnyWindowHandle>> = const { RefCell::new(None) };
}

fn redraw(cx: &mut App) {
    if let Some(handle) = OPEN.with(|o| *o.borrow()) {
        let _ = handle.update(cx, |_, window, _| window.refresh());
    }
}

/// The preflight's progress (any thread).
pub fn preflight_progress(status: &'static str, detail: Option<String>) {
    crate::ui_thread::invoke(move |cx| {
        STATUSES.with(|s| s.borrow_mut().preflight = Some((status.to_string(), detail)));
        redraw(cx);
    });
}

/// A launch status for the launch's game (any thread):
/// preparing_compatibility_layer, compatibility_layer_ready,
/// compatibility_layer_failed, game_started, generating_achievements,
/// downloading_achievement_icons.
pub fn status(key: &str, status: &str, detail: Option<String>) {
    let (key, status) = (key.to_string(), status.to_string());
    crate::ui_thread::invoke(move |cx| {
        STATUSES.with(|s| {
            let mut s = s.borrow_mut();
            if s.key != key {
                return;
            }
            match status.as_str() {
                "preparing_compatibility_layer" => {
                    s.compat = Compat::Preparing;
                    s.compat_detail = detail;
                }
                "downloading_wine" => {
                    s.compat = Compat::DownloadingWine;
                    s.compat_detail = detail;
                }
                "installing_wine" => {
                    s.compat = Compat::InstallingWine;
                    s.compat_detail = detail;
                }
                "starting_steam" => s.compat = Compat::Steam("mac_steam.starting"),
                "steam_asks_licence" => s.compat = Compat::Steam("mac_steam.asks_licence"),
                "steam_asks" => s.compat = Compat::Steam("mac_steam.asks"),
                "steam_updates" => s.compat = Compat::Steam("mac_steam.updates"),
                "steam_prepares" => s.compat = Compat::Steam("mac_steam.prepares"),
                "steam_stops" => s.compat = Compat::SteamStops,
                "steam_game_runs" => s.compat = Compat::SteamGameRuns,
                "compatibility_layer_ready" => {
                    s.compat = Compat::Idle;
                    s.compat_detail = None;
                }
                "game_started" => {
                    s.compat = Compat::Idle;
                    s.compat_detail = None;
                    s.game_started = true;
                }
                "compatibility_layer_failed" => {
                    s.compat = Compat::Failed;
                    s.compat_detail = detail;
                }
                _ => s.achievements = Some((status, detail)),
            }
        });
        redraw(cx);
    });
}

/// The games the process watcher saw open (read by the umu reporter's
/// threads).
static DETECTED: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

fn with_detected<R>(f: impl FnOnce(&mut std::collections::HashSet<String>) -> R) -> R {
    let mut detected = DETECTED.lock().unwrap_or_else(|e| e.into_inner());
    f(detected.get_or_insert_with(Default::default))
}

/// The launch code's statuses (hydra_launch::launcher_status) go here.
struct Sink;

impl hydra_launch::launcher_status::Sink for Sink {
    fn status(&self, key: &str, value: &str, detail: Option<String>) {
        status(key, value, detail);
    }

    fn game_detected(&self, key: &str) -> bool {
        with_detected(|d| d.contains(key))
    }
}

fn install_sink() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| hydra_launch::launcher_status::install(Arc::new(Sink)));
}

/// The process watcher saw `key` open: Windows closes the window, Linux
/// shows the game started first.
pub fn on_game_opened(key: &str, cx: &mut App) {
    if cfg!(target_os = "linux") {
        with_detected(|d| d.insert(key.to_string()));
    }
    if OPEN.with(|o| o.borrow().is_none()) {
        return;
    }
    if cfg!(target_os = "linux") {
        status(key, "game_started", None);
    } else {
        close(cx);
    }
}

/// Closes the window (a window still loading never opens).
pub fn close(cx: &mut App) {
    STATUSES.with(|s| s.borrow_mut().key.clear());
    remove_window(cx);
}

fn remove_window(cx: &mut App) {
    if let Some(handle) = OPEN.with(|o| o.borrow_mut().take()) {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

/// What the window shows of the game.
struct Data {
    title: SharedString,
    play_time: f64,
    achievements: (u64, u64),
    proton: Option<String>,
    cover: Option<Arc<RenderImage>>,
    background: Arc<RenderImage>,
}

/// The cover to show: the custom cover, the shop's cover or library art,
/// the icons, else Steam's library art.
fn cover_source(
    shop: &str,
    object_id: &str,
    game: Option<&Map<String, Value>>,
    assets: Option<&Map<String, Value>>,
) -> Option<String> {
    let text = |map: Option<&Map<String, Value>>, key: &str| {
        map.and_then(|m| m.get(key))
            .and_then(Value::as_str)
            .map(|s| s.replace('\\', "/").trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let icon = game
        .and_then(|g| g.get("iconUrl"))
        .filter(|v| !v.is_null())
        .map(|_| text(game, "iconUrl"))
        .unwrap_or_else(|| text(assets, "iconUrl"));
    text(game, "customCoverImageUrl")
        .or_else(|| text(assets, "coverImageUrl"))
        .or_else(|| text(assets, "libraryImageUrl"))
        .or_else(|| text(game, "customIconUrl"))
        .or(icon)
        .or_else(|| {
            (shop == "steam" && !object_id.is_empty()).then(|| {
                format!(
                    "https://shared.steamstatic.com/store_item_assets/steam/apps/{object_id}/library_600x900_2x.jpg"
                )
            })
        })
}

/// How long the cached assets stay fresh (8 hours).
const ASSETS_CACHE: i64 = 1000 * 60 * 60 * 8;

fn has_cover(assets: &Map<String, Value>) -> bool {
    ["coverImageUrl", "libraryImageUrl"].iter().any(|k| {
        assets
            .get(*k)
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    })
}

/// The launcher's assets: the cached ones with the picked artwork, then,
/// when they have no cover, the API's (unless the cache is under 8 hours
/// old; the answer goes into the assets cache; Epic's default artwork
/// resolved on either). Blocks.
fn launcher_assets(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    shop: &str,
    object_id: &str,
) -> Option<Map<String, Value>> {
    if shop == "custom" {
        return None;
    }
    let key = keys::game(shop, object_id);
    let selection: Option<Value> = db.get_in(keys::ARTWORK_SELECTION, &key);
    let with_artwork = |mut assets: Map<String, Value>| {
        hydra_core::steam_shortcuts::compose_with_artwork(&mut assets, selection.as_ref());
        assets
    };
    let cached: Option<Map<String, Value>> = db.get_in(keys::GAME_SHOP_ASSETS, &key);
    let local = cached.clone().map(with_artwork);
    if local.as_ref().is_some_and(has_cover) {
        return local;
    }
    let now = chrono::Utc::now().timestamp_millis();
    let fresh = cached.as_ref().is_some_and(|c| {
        c.get("updatedAt")
            .and_then(Value::as_i64)
            .is_some_and(|t| t + ASSETS_CACHE > now)
    });
    if fresh {
        let Some(cached) = cached.filter(|_| shop == "epic") else {
            return local;
        };
        // Epic's default artwork on the cache, kept with its time
        let mut resolved = epic_default_artwork(api, cached.clone(), Some(&cached), now);
        let mut stored = resolved.clone();
        if let Some(updated_at) = cached.get("updatedAt") {
            stored.insert("updatedAt".into(), updated_at.clone());
        }
        let _ = db.put_in(keys::GAME_SHOP_ASSETS, &key, &stored);
        resolved = with_artwork(resolved);
        return Some(resolved);
    }
    let fetched = api
        .get(
            &format!("/games/{shop}/{object_id}/assets"),
            &[],
            hydra_core::api::Options::public(),
        )
        .ok()
        .and_then(|v| v.as_object().cloned());
    let Some(mut fetched) = fetched else {
        return local;
    };
    if shop == "epic" {
        fetched = epic_default_artwork(api, fetched, cached.as_ref(), now);
    }
    // the cached title stays when it differs
    let mut stored = fetched.clone();
    if let Some(title) = cached
        .as_ref()
        .and_then(|c| c.get("title"))
        .filter(|t| t.as_str().is_some_and(|t| !t.is_empty()))
    {
        stored.insert("title".into(), title.clone());
    }
    stored.insert("updatedAt".into(), Value::from(now));
    let _ = db.put_in(keys::GAME_SHOP_ASSETS, &key, &stored);
    fetched = with_artwork(fetched);
    // a cover, or the first assets there are
    if local.is_none() || has_cover(&fetched) {
        Some(fetched)
    } else {
        local
    }
}

/// Epic's default artwork (blocking).
fn epic_default_artwork(
    api: &hydra_core::api::HydraApi,
    assets: Map<String, Value>,
    cached: Option<&Map<String, Value>>,
    now: i64,
) -> Map<String, Value> {
    crate::services::game_assets::resolve_epic(api, assets, cached, now)
}

/// The mean color of the opaque pixels.
fn average(image: &RgbaImage) -> [f32; 3] {
    let (mut sum, mut n) = ([0f64; 3], 0f64);
    for p in image.pixels() {
        if p[3] == 0 {
            continue;
        }
        for c in 0..3 {
            sum[c] += p[c] as f64;
        }
        n += 1.0;
    }
    if n == 0.0 {
        return [0.0; 3];
    }
    [
        (sum[0] / n) as f32,
        (sum[1] / n) as f32,
        (sum[2] / n) as f32,
    ]
}

/// A color darkened: HSL lightness × (1 − amount), at `alpha`.
pub fn darken(rgb: [f32; 3], amount: f32, alpha: f32) -> gpui::Rgba {
    let [r, g, b] = rgb.map(|c| c / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    let (h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h / 6.0, s)
    };
    let l = l * (1.0 - amount);
    let hue = |p: f32, q: f32, mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    let (r, g, b) = if s == 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        (
            hue(p, q, h + 1.0 / 3.0),
            hue(p, q, h),
            hue(p, q, h - 1.0 / 3.0),
        )
    };
    gpui::Rgba::new(r, g, b, alpha)
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> gpui::Rgba {
    theme::rgba8(r, g, b, a)
}

/// `src` over `dst` (straight alpha).
fn blend(dst: &mut RgbaImage, src: &RgbaImage) {
    for (d, s) in dst.pixels_mut().zip(src.pixels()) {
        let sa = s[3] as f32 / 255.0;
        let da = d[3] as f32 / 255.0;
        let a = sa + da * (1.0 - sa);
        if a <= 0.0 {
            *d = Px([0, 0, 0, 0]);
            continue;
        }
        let mix =
            |sc: u8, dc: u8| ((sc as f32 * sa + dc as f32 * da * (1.0 - sa)) / a).round() as u8;
        *d = Px([
            mix(s[0], d[0]),
            mix(s[1], d[1]),
            mix(s[2], d[2]),
            (a * 255.0).round() as u8,
        ]);
    }
}

/// The glow: an ellipse from the top right corner, the color fading out
/// halfway to the farthest corner; the ellipse keeps the box's aspect.
fn glow(w: u32, h: u32, color: gpui::Rgba) -> RgbaImage {
    let (fw, fh) = (w as f32, h as f32);
    let (rx, ry) = (fw * std::f32::consts::SQRT_2, fh * std::f32::consts::SQRT_2);
    RgbaImage::from_fn(w, h, |x, y| {
        let dx = (x as f32 + 0.5 - fw) / rx;
        let dy = (y as f32 + 0.5) / ry;
        let t = (dx * dx + dy * dy).sqrt() / 0.5;
        let a = color.alpha * (1.0 - t).clamp(0.0, 1.0);
        Px([
            (color.red * 255.0) as u8,
            (color.green * 255.0) as u8,
            (color.blue * 255.0) as u8,
            (a * 255.0).round() as u8,
        ])
    })
}

/// The window's background: the blurred cover (or the default gradient),
/// the overlay, the glow.
fn compose(cover: Option<&RgbaImage>, accent: Option<[f32; 3]>) -> RgbaImage {
    let (w, h) = (WIDTH as u32 * SCALE, HEIGHT as u32 * SCALE);
    let mut out = match cover {
        // the cover 20px past each edge, scaled 1.1, covering, blurred 20px;
        // blurred at an eighth of the size, then scaled up
        Some(cover) => {
            let bw = ((WIDTH + 40.) * 1.1) as f32 * SCALE as f32;
            let bh = ((HEIGHT + 40.) * 1.1) as f32 * SCALE as f32;
            let s = (bw / cover.width() as f32).max(bh / cover.height() as f32);
            let (cw, ch) = (
                (cover.width() as f32 * s / 8.0).max(1.0) as u32,
                (cover.height() as f32 * s / 8.0).max(1.0) as u32,
            );
            let small = image::imageops::resize(cover, cw, ch, FilterType::Triangle);
            let blurred = image::imageops::blur(&small, 20.0 * SCALE as f32 / 8.0);
            let full = image::imageops::resize(
                &blurred,
                (cw * 8).max(w),
                (ch * 8).max(h),
                FilterType::Triangle,
            );
            let (x, y) = ((full.width() - w) / 2, (full.height() - h) / 2);
            image::imageops::crop_imm(&full, x, y, w, h).to_image()
        }
        None => crate::gradients::render_linear(
            w,
            h,
            &[(
                135.,
                vec![
                    (hex(theme::DARK_BACKGROUND), 0.0),
                    (hex(0x1a1a2e), 0.5),
                    (hex(0x16213e), 1.0),
                ],
            )],
            1.0,
        ),
    };
    // the dark overlay
    let overlay = crate::gradients::render_linear(
        w,
        h,
        &[(
            135.,
            vec![
                (rgba(0, 0, 0, 0.75), 0.0),
                (rgba(0, 0, 0, 0.85), 0.5),
                (rgba(0, 0, 0, 0.9), 1.0),
            ],
        )],
        1.0,
    );
    blend(&mut out, &overlay);
    // the glow: the accent's, else the brand teal
    let color = accent
        .map(|a| darken(a, 0.3, 0.15))
        .unwrap_or_else(|| rgba(22, 177, 149, 0.15));
    blend(&mut out, &glow(w, h, color));
    out
}

/// Fetch a cover (http, `local:` or a path).
fn load_cover(http: &reqwest::blocking::Client, url: &str) -> Option<RgbaImage> {
    let source: hydra_media::images::Source = if url.starts_with("http") {
        url.to_string().into()
    } else {
        std::path::PathBuf::from(url.strip_prefix("local:").unwrap_or(url)).into()
    };
    let image = hydra_media::images::fetch(http, &source)
        .and_then(|bytes| hydra_media::images::open_bytes(&bytes))?;
    Some(image.to_rgba8())
}

/// Gathers the game, its cover and colors on a worker, then opens the
/// window.
pub fn open(shop: &str, object_id: &str, cx: &mut App) {
    install_sink();
    close(cx);
    let key = keys::game(shop, object_id);
    // the previous launch's statuses go
    STATUSES.with(|s| {
        *s.borrow_mut() = Statuses {
            key: key.clone(),
            ..Default::default()
        }
    });
    with_detected(|d| d.remove(&key));
    let (db, api) = (app::db(), app::api());
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    app::loader().run(move |http| {
        let game: Option<Map<String, Value>> = db.get_in(keys::GAMES, &key);
        let assets = launcher_assets(&db, &api, &shop, &object_id);
        let stats = hydra_core::library::game_by_object_id(
            &db,
            &shop,
            &object_id,
            api.auth_context().as_ref(),
            hydra_core::achievement_store::memory(),
        )
        .or_else(|| {
            game.clone()
                .map(|g| hydra_core::library::LibraryGame(g.into()))
        });
        let title = game
            .as_ref()
            .and_then(|g| g.get("title"))
            .or_else(|| assets.as_ref().and_then(|a| a.get("title")))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let count = |k: &str| stats.as_ref().and_then(|g| g.number(k)).unwrap_or(0.0) as u64;
        let windows_exe = game
            .as_ref()
            .and_then(|g| g.get("executablePath"))
            .and_then(Value::as_str)
            .is_some_and(|e| e.to_lowercase().ends_with(".exe"));
        // the Proton version a Windows executable runs with (Linux)
        let proton = (cfg!(target_os = "linux") && windows_exe)
            .then(|| {
                let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
                hydra_launch::compatibility_context(
                    game.as_ref(),
                    prefs.as_ref().and_then(Value::as_object),
                    &object_id,
                )
                .proton_path
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            })
            .flatten();
        let cover = cover_source(&shop, &object_id, game.as_ref(), assets.as_ref())
            .and_then(|url| load_cover(http, &url));
        let accent = cover.as_ref().map(average);
        let background = compose(cover.as_ref(), accent);
        let achievements = (count("unlockedAchievementCount"), count("achievementCount"));
        let data = Data {
            title: title.into(),
            play_time: stats.map_or(0.0, |g| g.displayed_play_time()),
            achievements,
            proton,
            cover: cover.map(crate::images::render_image),
            background: crate::images::render_image(background),
        };
        crate::ui_thread::invoke(move |cx| show(key, data, cx));
    });
}

fn show(key: String, data: Data, cx: &mut App) {
    // a newer launch replaced this one meanwhile
    if STATUSES.with(|s| s.borrow().key != key) {
        return;
    }
    remove_window(cx);
    let main_window_open = crate::shell::main_window_visible(cx);
    let bounds = Bounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        // over the focused main window: Hyprland floats it at its size
        kind: if crate::services::prefs::hyprland() {
            gpui::WindowKind::Floating
        } else {
            gpui::WindowKind::Normal
        },
        is_resizable: false,
        is_minimizable: false,
        window_decorations: Some(gpui::WindowDecorations::Client),
        app_id: Some(crate::services::taskbar_identity::APP_ID.into()),
        ..Default::default()
    };
    let result = crate::services::taskbar_identity::open_window(cx, options, |window, cx| {
        window.on_window_should_close(cx, |_, _| {
            OPEN.with(|o| o.borrow_mut().take());
            true
        });
        crate::services::analytics::watch(window, "window.game_launcher", cx);
        // no title bar to hold it, but window lists show it
        #[cfg(target_os = "linux")]
        window.set_window_title(&data.title);
        cx.new(|cx| GameLauncher::new(data, main_window_open, cx))
    });
    match result {
        Ok(handle) => OPEN.with(|o| *o.borrow_mut() = Some(handle.into())),
        Err(error) => log::error!("game launcher window: {error}"),
    }
}

pub struct GameLauncher {
    data: Data,
    main_window_open: bool,
    shown: Instant,
    /// When the auto close fires (set while it may close).
    close_at: Option<Instant>,
    _ticker: gpui::Task<()>,
}

impl GameLauncher {
    fn new(data: Data, main_window_open: bool, cx: &mut Context<Self>) -> Self {
        // the dots step every 375 ms; the auto close is checked on the ticks
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(125))
                    .await;
                let alive = this
                    .update(cx, |launcher, cx| {
                        if launcher.close_at.is_some_and(|at| Instant::now() >= at) {
                            cx.defer(close);
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });
        GameLauncher {
            data,
            main_window_open,
            shown: Instant::now(),
            close_at: None,
            _ticker: ticker,
        }
    }

    /// The status line.
    fn message(s: &Statuses) -> SharedString {
        match s.preflight.as_ref().map(|(st, d)| (st.as_str(), d)) {
            Some(("checking", _)) => return tr("game_launcher.preflight_checking"),
            Some(("downloading", _)) => return tr("game_launcher.preflight_downloading"),
            Some(("installing", Some(detail))) => {
                return tr_with(
                    "game_launcher.preflight_installing_detail",
                    &[("detail", detail.clone().into())],
                );
            }
            Some(("installing", None)) => return tr("game_launcher.preflight_installing"),
            _ => {}
        }
        match (s.compat, &s.compat_detail) {
            (Compat::Failed, _) => return tr("game_launcher.compatibility_layer_failed"),
            (Compat::Preparing, Some(detail)) => {
                return tr_with(
                    "game_launcher.preparing_compatibility_layer_detail",
                    &[("detail", detail.clone().into())],
                );
            }
            (Compat::DownloadingWine | Compat::InstallingWine, percent) => {
                return crate::services::mac_wine::progress_text(
                    if s.compat == Compat::DownloadingWine {
                        "mac_wine.downloading"
                    } else {
                        "mac_wine.installing"
                    },
                    percent.as_deref().unwrap_or("0"),
                );
            }
            (Compat::Steam(text), _) => return tr(text),
            (Compat::SteamStops, _) => return tr("mac_steam.stops"),
            (Compat::SteamGameRuns, _) => return tr("mac_steam.game_runs"),
            (Compat::Preparing, None) => return tr("game_launcher.preparing_compatibility_layer"),
            _ => {}
        }
        match s.achievements.as_ref().map(|(st, d)| (st.as_str(), d)) {
            Some(("generating_achievements", _)) => tr("game_launcher.generating_achievements"),
            Some(("downloading_achievement_icons", Some(detail))) => tr_with(
                "game_launcher.downloading_achievement_icons_detail",
                &[("detail", detail.clone().into())],
            ),
            Some(("downloading_achievement_icons", None)) => {
                tr("game_launcher.downloading_achievement_icons")
            }
            _ => tr("game_launcher.launching_base"),
        }
    }
}

/// Gives up the start of a game that waits for Steam.
fn stop_steam(key: &str) {
    #[cfg(target_os = "macos")]
    hydra_launch::mac_wine::steam::stop_start(key);
    status(key, "steam_stops", None);
}

/// Whether the window may close on its own.
pub fn can_auto_close(
    preflight_finished: bool,
    generating_achievements: bool,
    compat: Compat,
) -> bool {
    preflight_finished
        && !generating_achievements
        && matches!(compat, Compat::Idle | Compat::SteamGameRuns)
}

/// The playtime: minutes below two hours, then hours.
fn play_time(ms: f64) -> SharedString {
    let minutes = ms / 60000.0;
    if minutes < MAX_MINUTES {
        tr_with(
            "game_launcher.amount_minutes_short",
            &[("amount", format!("{minutes:.0}").into())],
        )
    } else {
        tr_with(
            "game_launcher.amount_hours_short",
            &[("amount", format!("{:.1}", minutes / 60.0).into())],
        )
    }
}

impl Render for GameLauncher {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let s = STATUSES.with(|s| s.borrow().clone());
        let preflight_done = matches!(
            s.preflight.as_ref().map(|(st, _)| st.as_str()),
            Some("complete" | "error")
        );
        let finished = preflight_done
            || (s.preflight.is_none() && now.duration_since(self.shown) >= PREFLIGHT_TIMEOUT);
        let generating = s
            .achievements
            .as_ref()
            .is_some_and(|(st, _)| st == "generating_achievements");
        if can_auto_close(finished, generating, s.compat) {
            if self.close_at.is_none() {
                let delay = if s.game_started {
                    STARTED_CLOSE
                } else {
                    AUTO_CLOSE
                };
                self.close_at = Some(now + delay);
            }
        } else {
            self.close_at = None;
        }
        let failed = s.compat == Compat::Failed;
        // the actions
        let show_open_hydra = !self.main_window_open;
        // while Steam prepares the game this window is the only way to stop it,
        // so it stays
        let waits_for_steam = matches!(s.compat, Compat::Steam(_));
        let show_close = s.compat != Compat::Idle && !waits_for_steam;
        // the dots: four steps over 1.5 s
        // where Hydra works; a question to the user is a sentence with its own end
        let dots = match s.compat {
            Compat::Steam("mac_steam.asks" | "mac_steam.asks_licence") => "",
            _ => ["", ".", "..", "..."][((app::now_ms() % 1500) / 375) as usize],
        };
        let d = &self.data;
        let cover_h = HEIGHT - 48.;
        // the info column's width: the window less the padding, the gap and the cover
        let cover_w = d
            .cover
            .as_ref()
            .map(|image| {
                let size = image.size(0);
                ((HEIGHT - 48.) * size.width.0 as f32 / size.height.0.max(1) as f32).min(180.)
            })
            .unwrap_or(180.);
        let info_w = WIDTH - 48. - 16. - cover_w;
        let cover: gpui::AnyElement = match d.cover.clone() {
            Some(image) => {
                let size = image.size(0);
                let aspect = size.width.0 as f32 / size.height.0.max(1) as f32;
                let w = (cover_h * aspect).min(180.);
                img(image)
                    .w(px(w))
                    .h(px(cover_h))
                    .flex_none()
                    .rounded(px(8.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element()
            }
            None => div()
                .w(px(180.))
                .h(px(cover_h))
                .flex_none()
                .rounded(px(8.))
                .bg(hex(theme::DARK_BACKGROUND))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image"))
                        .size(px(32.))
                        .text_color(hex(theme::MUTED)),
                )
                .into_any_element(),
        };
        let stat = |glyph: &str, text: SharedString| {
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(theme::HINT_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(14.))
                        .text_color(hex(theme::SUBTLE)),
                )
                .child(text)
        };
        let (unlocked, total) = d.achievements;
        let stats = (d.play_time > 0.0 || total > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .pt(px(16.))
                .when(d.play_time > 0.0, |e| {
                    e.child(stat("clock-14", play_time(d.play_time)))
                })
                .when(total > 0, |e| {
                    e.child(stat("trophy-14", format!("{unlocked}/{total}").into()))
                })
                .children(d.proton.clone().map(|p| stat("tools-14", p.into())))
        });
        let actions = (show_open_hydra || show_close || waits_for_steam).then(|| {
            div()
                .flex()
                .gap(px(8.))
                .w_full()
                .when(show_open_hydra, |e| {
                    e.child(
                        div().flex_1().mt(px(16.)).child(
                            button("launcher-open-hydra", ButtonTheme::Primary)
                                .label(tr("game_launcher.open_hydra"))
                                .on_click(move |_, _, cx| {
                                    crate::services::deeplink::show_main_window(cx);
                                    if !waits_for_steam {
                                        cx.defer(close);
                                    }
                                })
                                .w_full(),
                        ),
                    )
                })
                .when(waits_for_steam, |e| {
                    let key = s.key.clone();
                    e.child(
                        div().flex_1().mt(px(16.)).child(
                            button("launcher-stop", ButtonTheme::Outline)
                                .label(tr("mac_steam.stop"))
                                .on_click(move |_, _, _| stop_steam(&key))
                                .w_full(),
                        ),
                    )
                })
                .when(show_close, |e| {
                    e.child(
                        div().flex_1().mt(px(16.)).child(
                            button("launcher-close", ButtonTheme::Outline)
                                .label(tr("game_launcher.close"))
                                .on_click(|_, _, cx| cx.defer(close))
                                .w_full(),
                        ),
                    )
                })
        });
        div()
            .id("game-launcher")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hex(0x1c1c1c))
            .text_size(px(theme::BODY_SIZE))
            .map(theme::root_font)
            // the composed background (cover, overlay, glow)
            .child(
                img(d.background.clone())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
            // the window drags from anywhere but the content
            .child(
                div()
                    .id("launcher-drag")
                    .absolute()
                    .inset_0()
                    .window_control_area(WindowControlArea::Drag),
            )
            // the logo badge
            .child(
                div()
                    .absolute()
                    .top(px(16.))
                    .right(px(16.))
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .child(
                        svg()
                            .path(icon("hydra-logo"))
                            .w(px(28.))
                            .h(px(28. * 49. / 55.))
                            .text_color(theme::with_alpha(hex(theme::BODY), 0.6)),
                    ),
            )
            .child(
                div().size_full().p(px(24.)).flex().child(
                    div()
                        .id("launcher-content")
                        .flex()
                        .flex_1()
                        .gap(px(16.))
                        .min_h_0()
                        .child(cover)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .w(px(info_w))
                                .flex_none()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .justify_center()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .flex_1()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .pr(px(40.))
                                                .text_size(px(20.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(theme::BODY))
                                                .overflow_hidden()
                                                .text_ellipsis()
                                                .whitespace_nowrap()
                                                .child(d.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .text_color(hex(if failed {
                                                    theme::ERROR
                                                } else {
                                                    theme::MUTED
                                                }))
                                                .child(match waits_for_steam {
                                                    // Steam's sentences wrap
                                                    true => div()
                                                        .min_w_0()
                                                        .child(format!(
                                                            "{}{dots}",
                                                            Self::message(&s)
                                                        ))
                                                        .into_any_element(),
                                                    false => Self::message(&s).into_any_element(),
                                                })
                                                .when(!failed && !waits_for_steam, |e| {
                                                    e.child(div().w(px(20.)).child(dots))
                                                }),
                                        )
                                        .when_some(
                                            s.compat_detail.clone().filter(|_| failed),
                                            |e, detail| {
                                                e.child(
                                                    div()
                                                        .text_size(px(theme::SMALL_SIZE))
                                                        .text_color(hex(theme::BODY))
                                                        .w_full()
                                                        .line_clamp(2)
                                                        .child(detail),
                                                )
                                            },
                                        )
                                        .children(waits_for_steam.then(|| {
                                            div()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(hex(theme::BODY))
                                                .w_full()
                                                .child(tr("mac_steam.stop_hint"))
                                        }))
                                        .children(actions),
                                )
                                .children(stats),
                        ),
                ),
            )
    }
}

/// `HYDRA_DEV_GAME_LAUNCHER=<shop>:<objectId>`: the window for a library
/// game, nothing launched (`HYDRA_DEV_ACHIEVEMENT_EXPORT=<executable>` runs
/// the achievements export for it).
pub fn dev_open(cx: &mut App) {
    let Ok(target) = std::env::var("HYDRA_DEV_GAME_LAUNCHER") else {
        return;
    };
    let Some((shop, object_id)) = target.split_once(':') else {
        return;
    };
    open(shop, object_id, cx);
    let key = keys::game(shop, object_id);
    match std::env::var("HYDRA_DEV_GAME_LAUNCHER_STATUS").as_deref() {
        Ok("preflight") => preflight_progress("checking", None),
        Ok("installing") => preflight_progress("installing", Some("vcredist_2015-2022_x64".into())),
        Ok("compat") => status(
            &key,
            "preparing_compatibility_layer",
            Some("GE-Proton10-4".into()),
        ),
        Ok("compat-failed") => status(
            &key,
            "compatibility_layer_failed",
            Some("umu-run exited with code 1: Proton could not create the prefix".into()),
        ),
        Ok(steam) if steam.starts_with("steam_") => status(&key, steam, None),
        Ok("achievements") => status(&key, "generating_achievements", None),
        _ => {}
    }
    crate::services::achievement_export::dev_run(&key);
}
