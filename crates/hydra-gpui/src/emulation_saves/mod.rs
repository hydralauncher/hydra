//! Emulation saves in the app: the game options modal's emulation saves,
//! the emulator detail's Memory Card Backups tab, its Saves tab for PPSSPP
//! and Dolphin, and their modals (restore, rename, memory card scan). The
//! work is `hydra_emulators::{memcard, emulation_saves, file_saves}`.
//!
//! `HYDRA_DEV_EMULATION_SAVES=fixture` answers the cloud list with made-up
//! saves and counts as a subscriber (uploads, restores, renames and
//! deletions still go through `HYDRA_CLOUD_SAVE_DRY_RUN`), for screenshots.

pub mod detail_view;
pub mod game_view;
mod modals;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::{AnyElement, App, IntoElement, Styled, Window, px, svg};
use hydra_emulators::emulation_saves::{self as cloud, BackupProgress, CloudSave};
use hydra_emulators::memcard::{Console, records::SaveRecord};
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::toast;
use crate::ui_thread;

pub use modals::{entity, install, key_bindings, run_scan};

/// Where an action started, so its list reloads afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Game,
    Detail,
}

/// The game options modal's emulation saves.
#[derive(Default)]
pub struct GameState {
    pub platform: String,
    pub object_id: String,
    pub generation: u64,
    pub cloud: Vec<CloudSave>,
    pub records: Vec<SaveRecord>,
    pub loading: bool,
    pub uploading_key: Option<String>,
}

/// The detail's Memory Card Backups tab (PS1 / PS2) or Saves tab (PSP,
/// Dolphin).
#[derive(Default)]
pub struct DetailState {
    /// "ps1" | "ps2" | "psp" | "dolphin"
    pub system: String,
    pub generation: u64,
    pub records: Vec<SaveRecord>,
    /// the Saves tab's local saves: (platform, save)
    pub local: Vec<(String, SaveRecord)>,
    pub local_loading: bool,
    pub query: String,
    /// card paths
    pub collapsed: HashSet<String>,
    pub did_init_collapse: bool,
    pub pages: HashMap<String, usize>,
    pub exporting_key: Option<String>,
    pub backing_up_key: Option<String>,
    pub cloud: Vec<CloudSave>,
    pub cloud_refreshing: bool,
    /// when each card's chevron last turned
    pub toggled: HashMap<String, std::time::Instant>,
}

#[derive(Default)]
pub struct State {
    pub game: GameState,
    pub detail: DetailState,
    /// the running card backups: "platform:card" -> progress
    pub backups: HashMap<String, BackupProgress>,
    modals: modals::ModalState,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn t(key: &str) -> String {
    tr(&format!("settings.{key}")).to_string()
}

fn tw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> String {
    tr_with(&format!("settings.{key}"), args).to_string()
}

fn render() {
    ui_thread::invoke(|cx| cx.refresh_windows());
}

pub(crate) fn http() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(cloud::transfer_client)
}

pub fn mock() -> bool {
    std::env::var("HYDRA_DEV_EMULATION_SAVES").is_ok_and(|v| v == "fixture")
}

/// The user has an active Hydra Cloud subscription.
pub fn subscribed(cx: &App) -> bool {
    mock() || app::session(cx).read(cx).has_subscription
}

/// The save's key.
pub fn record_key(record: &SaveRecord) -> String {
    record.key()
}

/// 1024-based, one decimal under 100.
pub fn format_bytes(bytes: f64) -> String {
    if bytes <= 0.0 || !bytes.is_finite() {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let i = ((bytes.ln() / 1024f64.ln()).floor() as usize).min(UNITS.len() - 1);
    let value = bytes / 1024f64.powi(i as i32);
    if value >= 100.0 || i == 0 {
        format!("{} {}", js_round(value, 0), UNITS[i])
    } else {
        format!("{} {}", js_round(value, 1), UNITS[i])
    }
}

/// `value` with `digits` decimals, for display.
fn js_round(value: f64, digits: i32) -> String {
    format!("{value:.*}", digits as usize)
}

/// The local date and time in en-US's form ("6/15/2021, 12:45:30 PM"),
/// "—" without a date.
pub fn format_date(iso: Option<&str>) -> String {
    use chrono::{Local, TimeZone, Timelike};
    let Some(ms) = iso.and_then(hydra_core::library::parse_iso_millis) else {
        return "—".into();
    };
    let Some(d) = Local.timestamp_millis_opt(ms).single() else {
        return "—".into();
    };
    let (pm, hour) = d.hour12();
    format!(
        "{}, {hour}:{:02}:{:02} {}",
        d.format("%-m/%-d/%Y"),
        d.minute(),
        d.second(),
        if pm { "PM" } else { "AM" }
    )
}

/// The region of the serial in an on-card folder name.
pub fn region_from_save_identity(identity: &str) -> Option<&'static str> {
    hydra_emulators::discs::sku_region(&strip_region_marker(&identity.trim().to_uppercase()))
}

/// `/^B[A-Z](?=[A-Z]{4}[-_ .]?\d{5})/` removed.
fn strip_region_marker(upper: &str) -> String {
    let b = upper.as_bytes();
    let serial_follows = |body: &[u8]| {
        body.len() >= 9 && body[..4].iter().all(u8::is_ascii_uppercase) && {
            let at = if matches!(body[4], b'-' | b'_' | b' ' | b'.') {
                5
            } else {
                4
            };
            body.get(at..at + 5)
                .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
        }
    };
    if b.len() > 2 && b[0] == b'B' && b[1].is_ascii_uppercase() && serial_follows(&b[2..]) {
        upper[2..].to_string()
    } else {
        upper.to_string()
    }
}

/// A cloud save's region: from its metadata's serial, else its identity.
pub fn cloud_save_region(save: &CloudSave) -> Option<&'static str> {
    let metadata_sku = save.metadata.as_ref().and_then(|m| {
        m.get("discId")
            .and_then(Value::as_str)
            .or_else(|| m.get("gameId").and_then(Value::as_str))
    });
    match metadata_sku {
        Some(sku) => hydra_emulators::discs::sku_region(sku),
        None => region_from_save_identity(&save.save_identity),
    }
}

/// The region's pixel flag.
pub fn flag_path(region: &str) -> String {
    format!("images/flags/{}.png", region.to_lowercase())
}

/// A turning sync icon (`animation: spin <period> linear infinite`).
pub fn spinner(
    glyph: &str,
    size: f32,
    color: gpui::Rgba,
    period_ms: f32,
    window: &mut Window,
) -> AnyElement {
    window.request_animation_frame();
    let turn = (app::now_ms() as f32 % period_ms) / period_ms;
    svg()
        .path(icon(glyph))
        .size(px(size))
        .flex_none()
        .text_color(color)
        .with_transformation(gpui::Transformation::rotate(gpui::radians(
            turn * std::f32::consts::TAU,
        )))
        .into_any_element()
}

/// The chevron's turn (0 collapsed, 1 expanded), eased over 150ms after a toggle.
pub fn chevron_progress(card: &str, expanded: bool, window: &mut Window) -> f32 {
    let target = if expanded { 1.0 } else { 0.0 };
    let Some(at) = with(|s| s.detail.toggled.get(card).copied()) else {
        return target;
    };
    let t = at.elapsed().as_secs_f32() / 0.15;
    if t >= 1.0 {
        return target;
    }
    window.request_animation_frame();
    let eased = crate::theme::ease(t);
    if expanded { eased } else { 1.0 - eased }
}

/// The emulator's system for an emulation save platform.
pub fn console(platform: &str) -> Option<Console> {
    Console::from_platform(platform)
}

/// The local saves of a platform: the PS1 / PS2 memory card saves, or the
/// PSP, GameCube and Wii file saves. Blocking (the file saves read the emulators' folders and may ask the
/// shop details).
fn local_saves(h: &Handles, platform: &str) -> Vec<SaveRecord> {
    match console(platform) {
        Some(console) => hydra_emulators::memcard::records::list(&h.db, console),
        None => cloud::list_local(&h.api, &h.db, platform),
    }
}

/// The local save platforms: PPSSPP's saves, or Dolphin's GameCube and Wii
/// saves.
pub fn local_save_platforms(system: &str) -> &'static [&'static str] {
    if system == "psp" {
        &["psp"]
    } else {
        &["gamecube", "wii"]
    }
}

/// The emulator has the Saves tab.
pub fn supports_emulator_saves(system: &str) -> bool {
    matches!(system, "psp" | "dolphin")
}

/// The downloads folder (a Wii save is exported under it); read on the UI
/// thread.
pub(crate) fn downloads_path() -> PathBuf {
    crate::services::prefs::get()
        .get("downloadsPath")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::game::default_downloads_path()))
}

/// The API and the database for a worker thread (their accessors are the
/// UI thread's).
pub(crate) struct Handles {
    pub api: std::sync::Arc<hydra_core::api::HydraApi>,
    pub db: std::sync::Arc<hydra_db::Db>,
}

pub(crate) fn handles() -> Handles {
    Handles {
        api: app::api(),
        db: app::db(),
    }
}

/// The cloud saves, or the fixture saves (also Big Picture's emulation
/// detail).
pub(crate) fn list_cloud(h: &Handles, platform: &str, object_id: Option<&str>) -> Vec<CloudSave> {
    if mock() {
        return fixture_saves(platform, object_id);
    }
    cloud::list(&h.api, &h.db, platform, object_id)
}

fn fixture_saves(platform: &str, object_id: Option<&str>) -> Vec<CloudSave> {
    let (identity, file, label) = match platform {
        "ps1" => (
            "BASLUS-00594DATA",
            "Metal_Gear_Solid.mcs",
            "Metal Gear Solid",
        ),
        "ps2" => ("BASLUS-20552", "Ratchet___Clank.psu", "Ratchet & Clank"),
        "psp" => ("ULUS10041SAVE00", "ULUS10041.zip", "Lumines"),
        "gamecube" => ("GALE01", "GALE01-SuperSmashBros0110290334.gci", "Melee"),
        _ => ("0001000052534245", "0001000052534245.bin", "RSBE01"),
    };
    // the file saves' metadata, so their restore targets show
    let metadata = match platform {
        "psp" => Some(
            serde_json::json!({ "schemaVersion": 1, "artifactFormat": "ppsspp-savedata-zip", "discId": "ULUS10041", "savedataDirectory": "ULUS10041SAVE00" }),
        ),
        "gamecube" => Some(
            serde_json::json!({ "schemaVersion": 1, "artifactFormat": "dolphin-gci", "gameId": "GALE01", "slot": "A", "region": "USA", "internalFileName": "SuperSmashBros0110290334" }),
        ),
        "wii" => Some(
            serde_json::json!({ "schemaVersion": 1, "artifactFormat": "dolphin-wii-data-bin", "titleId": "0001000052534245", "gameId": "RSBE01" }),
        ),
        _ => None,
    };
    let save = |i: usize, label: Option<&str>, host: Option<&str>, days: i64| CloudSave {
        id: format!("fixture-{platform}-{i}"),
        platform: platform.to_string(),
        save_identity: identity.to_string(),
        artifact_length_in_bytes: 8192.0 * (i as f64 + 1.0),
        file_name: file.to_string(),
        hostname: host.map(str::to_string),
        local_last_modified_at: Some(cloud::iso((1_731_000_000_000 - days * 86_400_000) as f64)),
        label: label.map(str::to_string),
        object_id: object_id.map(str::to_string),
        metadata: metadata.clone(),
        ..Default::default()
    };
    vec![
        save(0, Some(label), Some("DESKTOP-HYDRA"), 0),
        save(1, None, Some("steamdeck"), 3),
        save(2, Some(&format!("{label} (backup)")), None, 40),
    ]
}

// ---- the game options modal's emulation saves ----------------------------

/// The emulation saves platform of a library game that has them: a classics
/// game on PS1, PS2, PSP, GameCube or Wii.
pub fn game_platform(shop: &str, object_id: &str) -> Option<&'static str> {
    let game: Value = app::db().get_in(
        hydra_db::keys::GAMES,
        &hydra_db::keys::game(shop, object_id),
    )?;
    if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let shop = game.get("shop").and_then(Value::as_str).unwrap_or(shop);
    let platform = game.get("platform").and_then(Value::as_str);
    hydra_core::cloud_save_visibility::get_cloud_save_visibility(shop, platform).emulation_saves
}

/// The options modal switched to `category`: the emulation saves category
/// loads the game's saves.
pub fn category_shown(shop: &str, object_id: &str, category: &str) {
    if category != hydra_core::cloud_save_visibility::EMULATION_SAVES_CATEGORY {
        return;
    }
    if let Some(platform) = game_platform(shop, object_id) {
        let object_id = object_id.to_string();
        ui_thread::invoke(move |cx| game_shown(platform, &object_id, cx));
    }
}

/// The options modal shows a launchbox game's emulation saves: load them.
pub fn game_shown(platform: &str, object_id: &str, cx: &mut App) {
    with(|s| {
        if s.game.platform != platform || s.game.object_id != object_id {
            s.game = GameState {
                platform: platform.to_string(),
                object_id: object_id.to_string(),
                generation: s.game.generation + 1,
                ..Default::default()
            };
        }
    });
    game_load(cx);
}

/// Load the game's cloud saves and the platform's local saves.
pub fn game_load(cx: &mut App) {
    if !subscribed(cx) {
        with(|s| {
            s.game.cloud.clear();
            s.game.records.clear();
        });
        render();
        return;
    }
    let (platform, object_id, generation) = with(|s| {
        s.game.loading = true;
        (
            s.game.platform.clone(),
            s.game.object_id.clone(),
            s.game.generation,
        )
    });
    render();
    let h = handles();
    ui_thread::spawn(
        "emulation-saves-game",
        move || {
            let local = local_saves(&h, &platform);
            let cloud: Vec<CloudSave> = list_cloud(&h, &platform, Some(&object_id))
                .into_iter()
                .filter(|save| save.object_id.as_deref() == Some(object_id.as_str()))
                .collect();
            (cloud, local)
        },
        move |(cloud, local), cx| {
            with(|s| {
                if s.game.generation == generation {
                    s.game.cloud = cloud;
                    s.game.records = local;
                    s.game.loading = false;
                }
            });
            cx.refresh_windows();
        },
    );
}

// ---- the detail's Memory Card Backups tab ---------------------------------

/// The Memory Card Backups tab shows `system`'s cards.
pub fn detail_shown(system: &str, cx: &mut App) {
    let changed = with(|s| {
        let changed = s.detail.system != system;
        if changed {
            s.detail = DetailState {
                system: system.to_string(),
                generation: s.detail.generation + 1,
                ..Default::default()
            };
        }
        changed
    });
    if changed {
        modals::clear_search(cx);
    }
    if supports_emulator_saves(system) {
        detail_load_local();
    } else {
        detail_load_records();
    }
    detail_load_cloud(cx);
}

/// The Saves tab's load: every platform's local saves.
pub fn detail_load_local() {
    let (system, generation) = with(|s| {
        s.detail.local_loading = true;
        (s.detail.system.clone(), s.detail.generation)
    });
    render();
    let h = handles();
    ui_thread::spawn(
        "emulation-saves-local",
        move || {
            local_save_platforms(&system)
                .iter()
                .flat_map(|p| {
                    local_saves(&h, p)
                        .into_iter()
                        .map(|save| (p.to_string(), save))
                })
                .collect::<Vec<_>>()
        },
        move |saves, cx| {
            with(|s| {
                if s.detail.generation == generation {
                    s.detail.local = saves;
                    s.detail.local_loading = false;
                }
            });
            cx.refresh_windows();
        },
    );
}

/// The Memory Card Backups tab's load: the cards' saves.
pub fn detail_load_records() {
    let (system, generation) = with(|s| (s.detail.system.clone(), s.detail.generation));
    let h = handles();
    ui_thread::spawn(
        "emulation-saves-records",
        move || local_saves(&h, &system),
        move |records, cx| {
            with(|s| {
                if s.detail.generation != generation {
                    return;
                }
                // every card starts collapsed once the first list arrives
                if !s.detail.did_init_collapse && !records.is_empty() {
                    s.detail.did_init_collapse = true;
                    s.detail.collapsed = records.iter().map(|r| r.card_file_path.clone()).collect();
                }
                s.detail.records = records;
            });
            cx.refresh_windows();
        },
    );
}

/// The platforms whose cloud saves an emulator shows (Dolphin: GameCube and Wii).
pub fn cloud_platforms(system: &str) -> Vec<&str> {
    if system == "dolphin" {
        vec!["gamecube", "wii"]
    } else {
        vec![system]
    }
}

/// The cloud saves section's load.
pub fn detail_load_cloud(cx: &mut App) {
    if !subscribed(cx) {
        with(|s| s.detail.cloud.clear());
        render();
        return;
    }
    let (system, generation) = with(|s| {
        s.detail.cloud_refreshing = true;
        (s.detail.system.clone(), s.detail.generation)
    });
    render();
    let h = handles();
    ui_thread::spawn(
        "emulation-saves-cloud",
        move || {
            cloud_platforms(&system)
                .into_iter()
                .flat_map(|p| list_cloud(&h, p, None))
                .collect::<Vec<_>>()
        },
        move |saves, cx| {
            with(|s| {
                if s.detail.generation == generation {
                    s.detail.cloud = saves;
                    s.detail.cloud_refreshing = false;
                }
            });
            cx.refresh_windows();
        },
    );
}

fn reload(origin: Origin, cx: &mut App) {
    match origin {
        Origin::Game => game_load(cx),
        Origin::Detail => detail_load_cloud(cx),
    }
}

// ---- actions --------------------------------------------------------------

/// How an upload ends: Ok, or the error's toast text. The main window
/// toasts; Big Picture's emulation saves tab shows its own toasts.
pub type Notify = Box<dyn FnOnce(Result<(), String>, &mut App) + Send>;

fn main_window_notify() -> Notify {
    Box::new(|result, cx| match result {
        Ok(()) => toast::success(t("cloud_backup_success"), cx),
        Err(message) => toast::error(message, cx),
    })
}

/// One save to the cloud.
pub fn upload(origin: Origin, platform: String, record: &SaveRecord, cx: &mut App) {
    upload_with(origin, platform, record, main_window_notify(), cx);
}

/// [`upload`] that ends through `notify` (Big Picture's toasts).
pub fn upload_with(
    origin: Origin,
    platform: String,
    record: &SaveRecord,
    notify: Notify,
    cx: &mut App,
) {
    let key = record_key(record);
    let (card, folder) = (record.card_file_path.clone(), record.folder_name.clone());
    with(|s| match origin {
        Origin::Game => s.game.uploading_key = Some(key),
        Origin::Detail => s.detail.backing_up_key = Some(key),
    });
    cx.refresh_windows();
    let h = handles();
    ui_thread::spawn(
        "emulation-save-upload",
        move || cloud::upload_save(&h.api, &h.db, http(), &platform, &card, &folder),
        move |result, cx| {
            with(|s| match origin {
                Origin::Game => s.game.uploading_key = None,
                Origin::Detail => s.detail.backing_up_key = None,
            });
            match result {
                Ok(_) => {
                    notify(Ok(()), cx);
                    reload(origin, cx);
                }
                Err(e) => {
                    log::error!("Failed to upload emulation save: {e}");
                    notify(Err(t("cloud_backup_failed")), cx);
                }
            }
            cx.refresh_windows();
        },
    );
}

/// The key the game's emulation saves mark while a picked data.bin uploads.
pub const WII_DATA_BIN_KEY: &str = "wii-data-bin";

/// "Browse files": a data.bin Dolphin exported, uploaded for the game; its
/// error message is the toast.
pub fn upload_wii(_cx: &mut App) {
    let game = wii_game();
    let notify = main_window_notify();
    ui_thread::spawn(
        "emulation-save-pick-wii",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(PathBuf::from(path));
            }
            crate::services::file_dialog::FileDialog::new()
                .add_filter("Dolphin Wii Save", &["bin"])
                .pick_file()
        },
        move |picked, cx| {
            if let Some(picked) = picked {
                upload_wii_file(picked, game, notify, cx);
            }
        },
    );
}

/// The game whose saves show, for [`upload_wii_file`]: its object id, and
/// which showing of it.
pub type WiiGame = (String, u64);

pub fn wii_game() -> WiiGame {
    with(|s| (s.game.object_id.clone(), s.game.generation))
}

/// Uploads the picked data.bin for `game`; ends through `notify`. Shared
/// with Big Picture.
pub fn upload_wii_file(
    picked: PathBuf,
    (object_id, generation): WiiGame,
    notify: Notify,
    cx: &mut App,
) {
    with(|s| {
        if s.game.generation == generation {
            s.game.uploading_key = Some(WII_DATA_BIN_KEY.into());
        }
    });
    cx.refresh_windows();
    let h = handles();
    ui_thread::spawn(
        "emulation-save-upload-wii",
        move || cloud::upload_wii(&h.api, &h.db, http(), &picked, &object_id),
        move |result, cx| {
            with(|s| {
                if s.game.uploading_key.as_deref() == Some(WII_DATA_BIN_KEY) {
                    s.game.uploading_key = None;
                }
            });
            match result {
                Ok(_) => {
                    notify(Ok(()), cx);
                    game_load(cx);
                }
                Err(e) => {
                    log::error!("Failed to upload the Wii data.bin: {e}");
                    let message = match e {
                        cloud::Error::Other(message) => message,
                        _ => t("cloud_backup_failed"),
                    };
                    notify(Err(message), cx);
                }
            }
            cx.refresh_windows();
        },
    );
}

fn backup_key(platform: &str, card: &str) -> String {
    format!("{platform}:{card}")
}

/// A card's backup progress: (backing up, total, done, label, percent).
pub fn card_backup_progress(
    platform: &str,
    card: &str,
    record_count: usize,
) -> (bool, usize, usize, Option<String>, f32) {
    with(|s| {
        let progress = s.backups.get(&backup_key(platform, card));
        let total = progress.map(|p| p.total).unwrap_or(record_count);
        let done = progress.map(|p| p.processed).unwrap_or(0);
        let percent = if total > 0 {
            ((done as f32 / total as f32) * 100.0).round().min(100.0)
        } else {
            0.0
        };
        (
            progress.is_some(),
            total,
            done,
            progress.and_then(|p| p.current_label.clone()),
            percent,
        )
    })
}

/// What a caller does once a card's backup ends: `(uploaded, total)`.
pub type BackupDone = Box<dyn FnOnce(usize, usize, &mut App) + Send>;

/// Back up every save of one card, with progress.
/// `on_done` None: the main window's toast and cloud list reload; Big
/// Picture passes its own.
pub fn backup_card(
    platform: String,
    card: String,
    record_count: usize,
    on_done: Option<BackupDone>,
    cx: &mut App,
) {
    let Some(console) = console(&platform) else {
        return;
    };
    let key = backup_key(&platform, &card);
    with(|s| {
        s.backups.insert(
            key.clone(),
            BackupProgress {
                platform: platform.clone(),
                card_file_path: card.clone(),
                total: record_count,
                ..Default::default()
            },
        )
    });
    cx.refresh_windows();
    let progress_key = key.clone();
    let h = handles();
    ui_thread::spawn(
        "emulation-save-backup-card",
        move || {
            cloud::upload_card(&h.api, &h.db, http(), console, &card, &mut |p| {
                let p = p.clone();
                let key = progress_key.clone();
                ui_thread::invoke(move |cx| {
                    with(|s| {
                        // finished cards drop out
                        if p.processed >= p.total {
                            s.backups.remove(&key);
                        } else if s.backups.contains_key(&key) {
                            s.backups.insert(key, p);
                        }
                    });
                    cx.refresh_windows();
                });
            })
        },
        move |(uploaded, total), cx| {
            with(|s| s.backups.remove(&key));
            if let Some(on_done) = on_done {
                on_done(uploaded, total, cx);
                cx.refresh_windows();
                return;
            }
            // the success toast even when a dry run uploads none
            toast::success(
                tw(
                    "cloud_backup_all_done",
                    &[
                        ("uploaded", (uploaded as i64).into()),
                        ("total", (total as i64).into()),
                    ],
                ),
                cx,
            );
            detail_load_cloud(cx);
            cx.refresh_windows();
        },
    );
}

/// Export: the save dialog, then the `.mcs` / `.psu`.
pub fn export(record: &SaveRecord, cx: &mut App) {
    let Some(console) = with(|s| console(&s.detail.system)) else {
        return;
    };
    let key = record_key(record);
    let (card, folder) = (record.card_file_path.clone(), record.folder_name.clone());
    let suggested = record.sku.clone().unwrap_or_else(|| folder.clone());
    with(|s| s.detail.exporting_key = Some(key));
    cx.refresh_windows();
    ui_thread::spawn(
        "emulation-save-export",
        move || -> Result<Option<String>, String> {
            let dest = match std::env::var_os("HYDRA_DEV_SAVE_FILE") {
                Some(path) => Some(PathBuf::from(path)),
                None => pick_export_destination(console, &suggested),
            };
            let Some(dest) = dest else {
                return Ok(None);
            };
            export_save_to(console, &card, &folder, &dest).map(Some)
        },
        move |result, cx| {
            with(|s| s.detail.exporting_key = None);
            match result {
                Ok(Some(location)) => toast::success(
                    tw("memcard_export_success", &[("path", location.into())]),
                    cx,
                ),
                Ok(None) => {}
                Err(e) => {
                    log::error!("Failed to export memory card save: {e}");
                    toast::error(t("memcard_export_failed"), cx);
                }
            }
            cx.refresh_windows();
        },
    );
}

/// The file type a save of `console` is exported as.
pub fn export_extension(console: Console) -> &'static str {
    match console {
        Console::Ps1 => "mcs",
        Console::Ps2 => "psu",
    }
}

/// The export's save dialog (`<suggested>.mcs` / `.psu`). Blocking.
pub fn pick_export_destination(console: Console, suggested: &str) -> Option<PathBuf> {
    let ext = export_extension(console);
    let name = match console {
        Console::Ps1 => "PS1 Save",
        Console::Ps2 => "PS2 Save",
    };
    crate::services::file_dialog::FileDialog::new()
        .set_file_name(format!("{suggested}.{ext}"))
        .add_filter(name, &[ext])
        .save_file()
}

/// The export after the dialog: the save's `.mcs` / `.psu` written to
/// `dest`; its path, or the error. Blocking.
pub fn export_save_to(
    console: Console,
    card: &str,
    folder: &str,
    dest: &std::path::Path,
) -> Result<String, String> {
    std::fs::write(dest, exported(console, card, folder)?).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().into_owned())
}

fn exported(console: Console, card: &str, folder: &str) -> Result<Vec<u8>, String> {
    let (bytes, _) = console
        .export(std::path::Path::new(card), folder)
        .ok_or_else(|| format!("Save \"{folder}\" not found on {card}"))?;
    Ok(bytes)
}

/// The file name Hydra gives an exported save, without its extension. The
/// save's name comes from the card's file: it must not lead elsewhere.
pub fn export_stem(record: &SaveRecord) -> String {
    let name = record.sku.as_deref().unwrap_or(&record.folder_name);
    hydra_core::screenshots::paths::sanitize_path_segment(name)
}

/// Why [`export_save_into`] failed.
pub enum ExportError {
    /// The save can't be read off the card.
    Save(String),
    /// Nothing can be written in the folder.
    Folder(std::io::Error),
}

/// Exports a save into `into` under a free name (`stem`, `stem (2)`, ...):
/// no file is ever replaced. Its path. Blocking. Big Picture's export.
pub fn export_save_into(
    console: Console,
    record: &SaveRecord,
    into: &std::path::Path,
) -> Result<String, ExportError> {
    use std::io::Write;
    let bytes = exported(console, &record.card_file_path, &record.folder_name)
        .map_err(ExportError::Save)?;
    let (mut file, path) = hydra_core::file_explorer::create_numbered(
        into,
        &export_stem(record),
        export_extension(console),
    )
    .map_err(ExportError::Folder)?;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        // a half-written save is worse than none; the file is ours
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(ExportError::Folder(error));
    }
    Ok(path.to_string_lossy().into_owned())
}

/// The forget-card confirmation (Hydra's list only; the card is untouched).
pub fn confirm_forget_card(card: String, label: String, cx: &mut App) {
    use crate::components::modal::{self, Confirm};
    modal::confirm(
        Confirm::new(
            t("forget_memcard_card_title").into(),
            tw("forget_memcard_card_description", &[("name", label.into())]).into(),
            t("forget_memcard_card_confirm").into(),
            t("cancel_remove").into(),
            true,
            move |_, _| {
                let system = with(|s| s.detail.system.clone());
                if let Some(console) = console(&system) {
                    hydra_emulators::memcard::records::forget_card(&app::db(), console, &card);
                }
                detail_load_records();
            },
        ),
        cx,
    );
}

/// The delete confirmation for a cloud save.
pub fn confirm_delete(origin: Origin, save: &CloudSave, cx: &mut App) {
    use crate::components::modal::{self, Confirm};
    let id = save.id.clone();
    modal::confirm(
        Confirm::new(
            t("cloud_delete_title").into(),
            tw("cloud_delete_description", &[("name", save.name().into())]).into(),
            t("cloud_delete").into(),
            t("cancel_remove").into(),
            true,
            move |_, _| {
                let h = handles();
                ui_thread::spawn(
                    "emulation-save-delete",
                    move || cloud::delete(&h.api, &h.db, &id),
                    move |result, cx| match result {
                        Ok(()) => {
                            toast::success(t("cloud_delete_success"), cx);
                            reload(origin, cx);
                        }
                        Err(e) => log::error!("Failed to delete emulation save: {e}"),
                    },
                );
            },
        ),
        cx,
    );
}

/// The restore modal.
pub fn open_restore(origin: Origin, platform: &str, save: &CloudSave, cx: &mut App) {
    modals::open_restore(origin, platform.to_string(), save.clone(), cx);
}

/// The rename modal.
pub fn open_rename(origin: Origin, save: &CloudSave, cx: &mut App) {
    modals::open_rename(origin, save.clone(), cx);
}

/// The memory card scan modal: auto-detect, or the picked files.
pub fn open_scan(manual: Option<Vec<PathBuf>>, cx: &mut App) {
    let system = with(|s| s.detail.system.clone());
    if let Some(console) = console(&system) {
        modals::open_scan(console, manual, cx);
    }
}

/// Pick the card files, then scan them.
pub fn pick_cards(_cx: &mut App) {
    let Some(console) = with(|s| console(&s.detail.system)) else {
        return;
    };
    ui_thread::spawn(
        "emulation-saves-pick-cards",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                return Some(vec![PathBuf::from(path)]);
            }
            crate::services::file_dialog::FileDialog::new()
                .add_filter(console.pick_filter_name(), console.pick_extensions())
                .pick_files()
                .filter(|files| !files.is_empty())
        },
        move |files, cx| {
            if let Some(files) = files {
                modals::open_scan(console, Some(files), cx);
            }
        },
    );
}

/// The scan ended: reload the saves and toast the result.
fn scan_complete(saves: usize, matched: usize, cx: &mut App) {
    detail_load_records();
    toast::success(
        tw(
            "memcard_scan_done_toast",
            &[
                ("saves", (saves as i64).into()),
                ("matched", (matched as i64).into()),
            ],
        ),
        cx,
    );
}
