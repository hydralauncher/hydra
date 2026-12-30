//! The Emulation tab's detail views: an emulator's and RetroArch's, with
//! their sections (executable, BIOS, firmware, cores, ROM folders, library
//! stats, ROMs detected) and the remove modals.
//!
//! The Memory Card Backups and Saves tabs are `crate::emulation_saves::detail_view`.
//! The save location row (RPCS3's configuration folder, shadPS4's data
//! folder) is a section of its own. shadPS4's firmware modules (optional)
//! and trophy key are resources of the PS4 detail.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, div, img,
    linear_color_stop, linear_gradient, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_emulators::config::{self, EmulatorConfig, RetroArchConfig};
use hydra_emulators::{bios, detect, known, retroarch};
use serde_json::Value;

use super::SettingsPage;
use super::emulation::relative_short;
use crate::app::{self, tr, tr_count, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::modal::{self, Confirm};
use crate::components::select::SelectOption;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast, tooltip};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const PAGE_SIZE: usize = 12;

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

fn tw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    tr_with(&format!("settings.{key}"), args)
}

#[derive(Clone, Default)]
struct Rom {
    object_id: String,
    title: String,
    icon_url: Option<String>,
    size: Option<f64>,
    skus: Vec<String>,
    /// RetroArch's ROMs: the platform's label.
    platform: Option<&'static str>,
}

pub(super) struct Detail {
    /// "ps1".."dolphin" | "retroarch"
    target: String,
    tab: &'static str,
    busy: bool,
    exe_exists: bool,
    bios: Option<(bool, Option<String>)>,
    bios_checking: bool,
    firmware: Option<(bool, Option<String>)>,
    firmware_checking: bool,
    /// shadPS4's trophy key (PS4): (installed, the user folder)
    trophy_key: Option<(bool, String)>,
    trophy_key_checking: bool,
    redetecting: bool,
    /// The save location's status (PS3, PS4; None: not read yet or failed)
    save_location: Option<hydra_emulators::save_location::SaveLocationStatus>,
    save_location_busy: bool,
    cores_installing: bool,
    /// "FCEUmm: Downloading 40%"
    core_status: Option<String>,
    roms: Vec<Rom>,
    query: String,
    page: usize,
    covers: HashMap<String, Option<std::sync::Arc<gpui::RenderImage>>>,
    search: Entity<EditableTextState>,
    _search_sub: Subscription,
    /// bumped when the target changes, so late answers are dropped
    generation: u64,
    started: Instant,
}

/// The detail's tabs per system for this app session.
#[derive(Default)]
pub(super) struct Tabs(HashMap<String, &'static str>);

/// The executable picker; `HYDRA_DEV_PICK_FILE` answers it in scripted runs.
pub(crate) fn pick_executable(current: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
        return Some(PathBuf::from(path));
    }
    let mut dialog = crate::services::file_dialog::FileDialog::new();
    if let Some(dir) = current.and_then(|c| Path::new(c).parent()) {
        dialog = dialog.set_directory(dir);
    }
    if cfg!(windows) {
        dialog = dialog.add_filter("Executable", &["exe"]);
    } else if cfg!(target_os = "macos") {
        dialog = dialog.add_filter("Application", &["app"]);
    }
    dialog.pick_file()
}

/// The folder picker; `HYDRA_DEV_PICK_FOLDER` answers it in scripted runs.
pub fn pick_folder(current: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDER") {
        return Some(PathBuf::from(path));
    }
    let mut dialog = crate::services::file_dialog::FileDialog::new();
    if let Some(dir) = current {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder()
}

/// The save location's status (`None`: it failed, or the system has none),
/// through [`dev_save_location`].
pub(crate) fn save_location_status(
    db: &hydra_db::Db,
    system: &str,
) -> Option<hydra_emulators::save_location::SaveLocationStatus> {
    dev_save_location(hydra_emulators::save_location::status(db, system))
}

/// In a test run `HYDRA_DEV_SAVE_LOCATION=checking` never answers (10
/// minutes), `=error` fails and any other status (`ambiguous`, `missing`,
/// …) replaces the one of the real answer, for screenshots of the settings
/// section and the cloud save panel's setup card.
pub(crate) fn dev_save_location(
    status: Option<hydra_emulators::save_location::SaveLocationStatus>,
) -> Option<hydra_emulators::save_location::SaveLocationStatus> {
    let status = status?;
    if !hydra_core::test_mode::account_writes_blocked() {
        return Some(status);
    }
    match std::env::var("HYDRA_DEV_SAVE_LOCATION").ok().as_deref() {
        None | Some("") => Some(status),
        Some("checking") => {
            std::thread::sleep(std::time::Duration::from_secs(600));
            Some(status)
        }
        Some("error") => None,
        Some(other) => {
            let known = [
                "ready",
                "not-configured",
                "missing",
                "ambiguous",
                "invalid-selection",
            ];
            Some(hydra_emulators::save_location::SaveLocationStatus {
                status: known.into_iter().find(|s| *s == other)?,
                ..status
            })
        }
    }
}

/// Checks the executable and saves it with its version; false when it isn't
/// the system's emulator.
pub fn set_emulator_executable(db: &hydra_db::Db, system: &str, path: &str) -> bool {
    let Some(binary) = known::known_binary(system) else {
        return false;
    };
    let resolved = detect::find_mac_app_bundle_root(path).unwrap_or_else(|| path.to_string());
    if !detect::is_valid_for_binary(&resolved, binary.binary) {
        return false;
    }
    let version = detect::emulator_version(&resolved, binary);
    // the probe can take seconds: check the file again before saving it
    if !detect::is_valid_for_binary(&resolved, binary.binary) {
        return false;
    }
    config::update_emulator_config(db, system, |current| EmulatorConfig {
        executable_path: Some(resolved.clone()),
        detected_version: version.clone(),
        detected_at: Some(config::now_ms()),
        ..current
    });
    // the system's emulator gets the RetroAchievements credentials
    hydra_emulators::ra_credentials::sync(
        db,
        hydra_emulators::ra_credentials::Only::for_system(system),
    );
    true
}

/// The firmware guide: shadPS4's quick start for PS4, Sony's firmware page
/// for PS3.
pub(super) fn firmware_guide_url(system: &str, language: &str) -> String {
    if system == "ps4" {
        hydra_emulators::shadps4::QUICK_START_URL.to_string()
    } else {
        firmware_page_url(language)
    }
}

/// Sony's PS3 system software page, in the closest locale.
pub(super) fn firmware_page_url(language: &str) -> String {
    let locale = match language {
        "pt-BR" => "pt-br",
        "pt-PT" => "pt-pt",
        "es" => "es-es",
        "ru" => "ru-ru",
        _ => "en-us",
    };
    format!("https://www.playstation.com/{locale}/support/hardware/ps3/system-software/")
}

/// A ROM row: the cover the ROMs section shows (customIconUrl, the icon,
/// the custom cover, the cover, the library image; the shop assets composed
/// with the game's artwork selection), the size and the discs' serials.
fn rom_of(
    db: &hydra_db::Db,
    key: &str,
    game: &Value,
    platform: Option<&'static str>,
    discs: &[&Value],
) -> Rom {
    let assets: Option<serde_json::Map<String, Value>> =
        db.get_in(hydra_db::keys::GAME_SHOP_ASSETS, key);
    let selection: Option<serde_json::Map<String, Value>> =
        db.get_in(hydra_db::keys::ARTWORK_SELECTION, key);
    let assets = hydra_core::library::compose_assets_with_artwork(assets, selection.as_ref())
        .map(Value::Object);
    let text = |v: Option<&Value>, k: &str| {
        v.and_then(|v| v.get(k))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let icon = text(Some(game), "customIconUrl")
        .or_else(|| text(assets.as_ref(), "iconUrl"))
        .or_else(|| text(Some(game), "iconUrl"))
        .or_else(|| text(Some(game), "customCoverImageUrl"))
        .or_else(|| text(assets.as_ref(), "coverImageUrl"))
        .or_else(|| text(assets.as_ref(), "libraryImageUrl"));
    Rom {
        object_id: text(Some(game), "objectId").unwrap_or_default(),
        title: text(Some(game), "title").unwrap_or_default(),
        icon_url: icon,
        size: game.get("romSizeBytes").and_then(Value::as_f64),
        skus: discs
            .iter()
            .filter_map(|d| d.get("sku").and_then(Value::as_str))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        platform,
    }
}

/// The library's RetroArch games with a disc in one of its ROM folders (no
/// serials).
fn list_retroarch_roms(db: &hydra_db::Db, folders: &[String]) -> Vec<Rom> {
    if folders.is_empty() {
        return Vec::new();
    }
    let mut roms = Vec::new();
    for (key, game) in db
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
    {
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || game.get("shop").and_then(Value::as_str) != Some("launchbox")
        {
            continue;
        }
        let Some(platform) =
            known::platform_to_retroarch_platform(game.get("platform").and_then(Value::as_str))
        else {
            continue;
        };
        let in_folder = game
            .get("discs")
            .and_then(Value::as_array)
            .is_some_and(|discs| {
                discs.iter().any(|d| {
                    d.get("path").and_then(Value::as_str).is_some_and(|p| {
                        folders
                            .iter()
                            .any(|f| hydra_emulators::import::is_within(p, f))
                    })
                })
            });
        if !in_folder {
            continue;
        }
        let label = known::retroarch_platform_label(platform);
        roms.push(rom_of(db, &key, &game, Some(label), &[]));
    }
    roms.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    roms
}

/// This system's library games with a disc in a ROM folder.
fn list_emulator_roms(
    db: &hydra_db::Db,
    system: &str,
    config: Option<&EmulatorConfig>,
) -> Vec<Rom> {
    let folders: Vec<String> = config
        .map(|c| c.rom_folders.iter().map(|f| f.path.clone()).collect())
        .unwrap_or_default();
    if folders.is_empty() {
        return Vec::new();
    }
    let mut roms = Vec::new();
    for (key, game) in db
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
    {
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || game.get("shop").and_then(Value::as_str) != Some("launchbox")
            || known::platform_to_system(game.get("platform").and_then(Value::as_str))
                != Some(system)
        {
            continue;
        }
        let discs: Vec<&Value> = game
            .get("discs")
            .and_then(Value::as_array)
            .map(|d| d.iter().collect())
            .unwrap_or_default();
        let in_folder = discs.iter().any(|d| {
            d.get("path").and_then(Value::as_str).is_some_and(|p| {
                folders
                    .iter()
                    .any(|f| hydra_emulators::import::is_within(p, f))
            })
        });
        if !in_folder {
            continue;
        }
        roms.push(rom_of(db, &key, &game, None, discs.as_slice()));
    }
    roms.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    roms
}

/// The regions of the SKUs, in a fixed order.
fn regions(skus: &[String]) -> Vec<&'static str> {
    let found: Vec<&str> = skus
        .iter()
        .filter_map(|s| hydra_emulators::discs::sku_region(s))
        .collect();
    [
        ("US", "us"),
        ("EU", "eu"),
        ("JP", "jp"),
        ("KR", "kr"),
        ("ASIA", "asia"),
    ]
    .iter()
    .filter(|(r, _)| found.contains(r))
    .map(|(_, f)| *f)
    .collect()
}

/// The library's classics games for this emulator.
fn emulator_games_count(db: &hydra_db::Db, target: &str) -> usize {
    db.values::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
        .iter()
        .filter(|g| g.get("isDeleted").and_then(Value::as_bool) != Some(true))
        .filter(|g| {
            known::is_classics_game_for(
                g.get("platform").and_then(Value::as_str),
                g.get("shop").and_then(Value::as_str).unwrap_or_default(),
                target,
            )
        })
        .count()
}

/// The emulator's games leave the library.
fn remove_classics_games(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    target: &str,
) -> usize {
    let mut removed = 0;
    for (key, game) in db
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
    {
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true)
            || !known::is_classics_game_for(
                game.get("platform").and_then(Value::as_str),
                game.get("shop").and_then(Value::as_str).unwrap_or_default(),
                target,
            )
        {
            continue;
        }
        let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
        let object_id = game
            .get("objectId")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let ok = if api.is_logged_in() {
            hydra_core::library_actions::remove_from_library(db, api, shop, object_id).is_ok()
        } else {
            matches!(
                hydra_core::library_actions::update_game_record(db, &key, |g| {
                    g.insert("isDeleted".into(), serde_json::json!(true));
                }),
                Ok(Some(_))
            )
        };
        if ok {
            removed += 1;
        }
    }
    removed
}

/// The 3px dot between meta items.
fn dot() -> gpui::Div {
    div()
        .size(px(3.))
        .flex_none()
        .rounded_full()
        .bg(hex(theme::SUBTLE))
}

/// The title, the description and the trailing controls.
fn section_header(
    title: SharedString,
    description: SharedString,
    trailing: Option<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    // __section-header h3: 20px, 600, -0.42px
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .letter_spacing(px(-0.42))
                        .text_color(hex(theme::MUTED))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::SUBTLE))
                        .child(description),
                ),
        )
        .children(trailing)
        .into_any_element()
}

/// A check (or a warning) and its label.
fn status_pill(detected: bool, label: SharedString) -> AnyElement {
    let color = if detected {
        hex(theme::BODY)
    } else {
        hex(theme::WARNING)
    };
    div()
        .flex_none()
        .rounded(px(8.))
        .bg(theme::rgba8(192, 193, 199, 0.12))
        .pl(px(8.))
        .pr(px(12.))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(4.))
        .child(
            svg()
                // the filled check / the alert (the outline triangle), 14px
                .path(icon(if detected {
                    "check-circle-fill-14"
                } else {
                    "alert-14"
                }))
                .size(px(14.))
                .text_color(color),
        )
        .child(
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(color)
                .child(label),
        )
        .into_any_element()
}

/// One resource of the Emulator tab (executable, BIOS, firmware, cores).
struct Resource {
    id: &'static str,
    title: SharedString,
    description: SharedString,
    detected: bool,
    status: SharedString,
    path: String,
    placeholder: SharedString,
    path_enabled: bool,
    link: Option<SharedString>,
    link_external: bool,
    /// The header link takes clicks (the firmware and trophy key guides
    /// always do; the cores folder's reset not while busy).
    link_enabled: bool,
    redetect: bool,
    browse: bool,
    spinning: bool,
    enabled: bool,
}

impl SettingsPage {
    fn detail_config(&self) -> Option<EmulatorConfig> {
        let target = &self.emulation.detail.as_ref()?.target;
        self.emulation.configs.get(target).cloned()
    }

    fn detail_retroarch(&self) -> Option<RetroArchConfig> {
        self.emulation.retroarch.clone()
    }

    pub(super) fn detail_target(&self) -> String {
        self.emulation
            .detail
            .as_ref()
            .map(|d| d.target.clone())
            .unwrap_or_default()
    }

    /// The display name of the detail's emulator.
    fn binary_name(&self) -> String {
        if self.detail_target() == "retroarch" {
            return "RetroArch".into();
        }
        self.detail_config()
            .map(|c| known::binary_label(&c.binary).to_string())
            .unwrap_or_default()
    }

    /// `HYDRA_DEV_EMULATOR_DETAIL=<system>[:<tab>[:rescan]]` opens a detail
    /// view (on a tab) once the Emulation tab has loaded, for screenshots;
    /// `:rescan` then rescans its ROM folders (the scan-complete toast).
    pub(super) fn dev_open_detail(&mut self, cx: &mut Context<Self>) {
        static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let Ok(value) = std::env::var("HYDRA_DEV_EMULATOR_DETAIL") else {
            return;
        };
        if DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (system, tab) = value.split_once(':').unwrap_or((value.as_str(), ""));
        let (tab, action) = tab.split_once(':').unwrap_or((tab, ""));
        let tab: &'static str = match tab {
            "rom-folders" => "rom-folders",
            "memory-cards" => "memory-cards",
            "saves" => "saves",
            "library" => "library",
            _ => "emulator",
        };
        self.emulation.tabs.0.insert(system.to_string(), tab);
        self.open_detail(system, cx);
        if action == "rescan" {
            self.rescan(cx);
        }
    }

    /// The detail view for a system (or "retroarch").
    pub(super) fn open_detail(&mut self, target: &str, cx: &mut Context<Self>) {
        let generation = self
            .emulation
            .detail
            .as_ref()
            .map(|d| d.generation + 1)
            .unwrap_or(0);
        let tab = self
            .emulation
            .tabs
            .0
            .get(target)
            .copied()
            .unwrap_or("emulator");
        let search = text_state(cx);
        let sub = cx.subscribe(&search, |page: &mut Self, state, _: &TextChanged, cx| {
            let query = state.read(cx).as_str().to_string();
            crate::services::analytics::searched("emulator_roms", &query);
            if let Some(d) = page.emulation.detail.as_mut() {
                d.query = query;
                d.page = 0;
            }
            cx.notify();
        });
        self.emulation.detail = Some(Detail {
            target: target.to_string(),
            tab,
            busy: false,
            exe_exists: true,
            bios: None,
            bios_checking: false,
            firmware: None,
            firmware_checking: false,
            trophy_key: None,
            trophy_key_checking: false,
            redetecting: false,
            save_location: None,
            save_location_busy: false,
            cores_installing: false,
            core_status: None,
            roms: Vec::new(),
            query: String::new(),
            page: 0,
            covers: HashMap::new(),
            search,
            _search_sub: sub,
            generation,
            started: Instant::now(),
        });
        self.scroll.reset();
        self.refresh_detail(cx);
        if tab == "memory-cards" || tab == "saves" {
            crate::emulation_saves::detail_shown(target, cx);
        }
        cx.notify();
    }

    /// `/settings?tab=emulation&system=…&section=…` (the classics launch
    /// errors): that system's detail view, on its Emulator tab for
    /// `section=emulator`.
    pub fn open_emulation_link(
        &mut self,
        system: Option<&str>,
        section: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(system) = system.filter(|s| known::SYSTEMS.contains(s) || *s == "retroarch")
        else {
            return;
        };
        if section == Some("emulator") {
            self.emulation.tabs.0.insert(system.to_string(), "emulator");
        }
        self.open_detail(system, cx);
    }

    fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.emulation.detail = None;
        self.scroll.reset();
        self.refresh_emulation(cx);
        cx.notify();
    }

    /// Reload the configs (after a change made here), then the checks.
    fn reload_detail(&mut self, cx: &mut Context<Self>) {
        let db = app::db();
        self.emulation.configs = config::get_all_emulator_configs(&db);
        self.emulation.retroarch = Some(retroarch::get_config(&db));
        cx.notify();
    }

    pub(super) fn refresh_detail_pub(&mut self, cx: &mut Context<Self>) {
        self.refresh_detail(cx);
    }

    /// The executable, BIOS / firmware checks and the ROM list, off the UI thread.
    fn refresh_detail(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        let (target, generation) = (d.target.clone(), d.generation);
        d.bios_checking = target == "ps1" || target == "ps2";
        d.firmware_checking = target == "ps3" || target == "ps4";
        d.trophy_key_checking = target == "ps4";
        let configs = self.emulation.configs.clone();
        let retroarch = self.emulation.retroarch.clone();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-detail-checks",
            move || {
                let exe = if target == "retroarch" {
                    retroarch.as_ref().and_then(|c| c.executable_path.clone())
                } else {
                    configs.get(&target).and_then(|c| c.executable_path.clone())
                };
                let exists = exe.as_deref().is_some_and(|p| Path::new(p).exists());
                let config = configs.get(&target).cloned();
                let bios = (target == "ps1" || target == "ps2").then(|| {
                    let found = bios::installed_bios_dir(
                        &target,
                        exe.as_deref(),
                        config.as_ref().and_then(|c| c.bios_path.as_deref()),
                    );
                    if let Some(found) = &found
                        && config.as_ref().and_then(|c| c.bios_path.as_deref())
                            != Some(found.as_str())
                    {
                        let found = found.clone();
                        config::update_emulator_config(&db, &target, |mut c| {
                            c.bios_path = Some(found);
                            c
                        });
                    }
                    (found.is_some(), found)
                });
                let firmware = (target == "ps3" || target == "ps4")
                    .then(|| bios::firmware_status(&target, exe.as_deref()));
                let trophy_key = (target == "ps4")
                    .then(|| hydra_emulators::shadps4::trophy_key_status(exe.as_deref()));
                let save_location = save_location_status(&db, &target);
                let roms = Some(if target == "retroarch" {
                    let folders: Vec<String> = retroarch
                        .as_ref()
                        .map(|c| c.rom_folders.iter().map(|f| f.path.clone()).collect())
                        .unwrap_or_default();
                    list_retroarch_roms(&db, &folders)
                } else {
                    list_emulator_roms(&db, &target, config.as_ref())
                });
                (
                    exists,
                    bios,
                    (firmware, save_location, trophy_key),
                    roms,
                    config::get_all_emulator_configs(&db),
                )
            },
            move |(exists, bios, (firmware, save_location, trophy_key), roms, configs), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    d.exe_exists = exists;
                    d.bios_checking = false;
                    d.firmware_checking = false;
                    d.trophy_key_checking = false;
                    if bios.is_some() {
                        d.bios = bios;
                    }
                    if firmware.is_some() {
                        d.firmware = firmware;
                    }
                    if trophy_key.is_some() {
                        d.trophy_key = trophy_key;
                    }
                    if save_location.is_some() {
                        d.save_location = save_location;
                    }
                    if let Some(roms) = roms {
                        d.roms = roms;
                    }
                    page.emulation.configs = configs;
                    cx.notify();
                });
            },
        );
    }

    // ---- executable

    fn redetect_executable(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        d.busy = true;
        d.redetecting = true;
        let (target, generation) = (d.target.clone(), d.generation);
        cx.notify();
        let db = app::db();
        let downloads = crate::pages::recompilation::downloads_path();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-redetect",
            move || {
                if target == "retroarch" {
                    let before = retroarch::get_config(&db);
                    let after = retroarch::detect_and_save(&db, true, Some(&downloads), &user_data);
                    return (
                        (before.executable_path, before.detected_version),
                        (after.executable_path, after.detected_version),
                    );
                }
                let before = config::get_emulator_config(&db, &target);
                let Some(binary) = known::known_binary(&target) else {
                    return ((None, None), (None, None));
                };
                let found = detect::detect(
                    binary,
                    &detect::DetectOptions {
                        resolve_version: true,
                        include_drive_roots: true,
                        download_directories: detect::download_directories(Some(downloads)),
                    },
                );
                // keep a still-valid path when nothing was found
                let after = config::update_emulator_config(&db, &target, |current| match &found {
                    Some(found) => EmulatorConfig {
                        executable_path: Some(found.executable_path.clone()),
                        detected_version: found
                            .detected_version
                            .clone()
                            .or(current.detected_version.clone()),
                        detected_at: Some(config::now_ms()),
                        ..current
                    },
                    None => {
                        let valid = current
                            .executable()
                            .is_some_and(|p| detect::is_valid_for_binary(p, binary.binary));
                        EmulatorConfig {
                            executable_path: if valid {
                                current.executable_path.clone()
                            } else {
                                None
                            },
                            detected_version: if valid {
                                current.detected_version.clone()
                            } else {
                                None
                            },
                            detected_at: if valid { current.detected_at } else { None },
                            ..current
                        }
                    }
                });
                (
                    (before.executable_path, before.detected_version),
                    (after.executable_path, after.detected_version),
                )
            },
            move |(previous, next), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    d.busy = false;
                    d.redetecting = false;
                    page.reload_detail(cx);
                    // the re-detect's toast
                    let name = page.binary_name();
                    if next.0.is_none() {
                        toast::error(tw("redetect_not_found", &[("name", name.into())]), cx);
                    } else if next.0 != previous.0 {
                        toast::success(t("redetect_path_updated"), cx);
                    } else if let Some(version) = next.1.filter(|v| Some(v) != previous.1.as_ref())
                    {
                        toast::success(
                            tw("redetect_version_updated", &[("version", version.into())]),
                            cx,
                        );
                    } else {
                        toast::success(t("redetect_unchanged"), cx);
                    }
                    page.refresh_detail(cx);
                });
            },
        );
    }

    fn browse_executable(&mut self, cx: &mut Context<Self>) {
        let target = self.detail_target();
        let current = if target == "retroarch" {
            self.detail_retroarch().and_then(|c| c.executable_path)
        } else {
            self.detail_config().and_then(|c| c.executable_path)
        };
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-pick-executable",
            move || pick_executable(current.as_deref()),
            move |picked, cx| {
                let Some(picked) = picked else { return };
                let picked = picked.to_string_lossy().into_owned();
                let _ = weak.update(cx, |page, cx| {
                    if let Some(d) = page.emulation.detail.as_mut() {
                        d.busy = true;
                    }
                    cx.notify();
                    let weak = cx.entity().downgrade();
                    ui_thread::spawn(
                        "emulator-set-executable",
                        move || {
                            if target == "retroarch" {
                                retroarch::set_executable(&db, Some(&picked), &user_data).is_some()
                            } else {
                                set_emulator_executable(&db, &target, &picked)
                            }
                        },
                        move |ok, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                if let Some(d) = page.emulation.detail.as_mut() {
                                    d.busy = false;
                                }
                                if !ok {
                                    toast::error(t("emulator_invalid_executable"), cx);
                                }
                                page.reload_detail(cx);
                                page.refresh_detail(cx);
                            });
                        },
                    );
                });
            },
        );
    }

    // ---- BIOS / firmware

    fn probe_bios(
        &mut self,
        announce: bool,
        override_path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let config = self.detail_config();
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        d.bios_checking = true;
        let (target, generation) = (d.target.clone(), d.generation);
        cx.notify();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-bios",
            move || {
                let manual = override_path.or(config.as_ref().and_then(|c| c.bios_path.clone()));
                let exe = config.as_ref().and_then(|c| c.executable_path.clone());
                let found = bios::installed_bios_dir(&target, exe.as_deref(), manual.as_deref());
                if let Some(found) = &found
                    && manual.as_deref() != Some(found.as_str())
                {
                    let found = found.clone();
                    config::update_emulator_config(&db, &target, |mut c| {
                        c.bios_path = Some(found);
                        c
                    });
                }
                found
            },
            move |found, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    let installed = found.is_some();
                    d.bios_checking = false;
                    d.bios = Some((installed, found));
                    page.reload_detail(cx);
                    if announce {
                        if installed {
                            toast::success(t("setup_bios_found"), cx);
                        } else {
                            toast::error(t("setup_bios_not_yet"), cx);
                        }
                    }
                });
            },
        );
    }

    fn browse_bios(&mut self, cx: &mut Context<Self>) {
        let target = self.detail_target();
        let current = self.detail_config().and_then(|c| c.bios_path);
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-pick-bios",
            move || {
                let picked = pick_folder(current.as_deref())?;
                // the BIOS path: only an existing folder
                let resolved = picked
                    .is_dir()
                    .then(|| picked.to_string_lossy().into_owned());
                Some(
                    config::update_emulator_config(&db, &target, |mut c| {
                        c.bios_path = resolved.clone();
                        c
                    })
                    .bios_path,
                )
            },
            move |next, cx| {
                let Some(next) = next else { return };
                let _ = weak.update(cx, |page, cx| {
                    page.reload_detail(cx);
                    page.probe_bios(false, next, cx);
                });
            },
        );
    }

    /// RPCS3's firmware, or shadPS4's modules (which are optional, so not
    /// finding them isn't an error).
    fn probe_firmware(&mut self, announce: bool, cx: &mut Context<Self>) {
        let exe = self.detail_config().and_then(|c| c.executable_path);
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        d.firmware_checking = true;
        let (target, generation) = (d.target.clone(), d.generation);
        cx.notify();
        let weak = cx.entity().downgrade();
        let ps4 = target == "ps4";
        ui_thread::spawn(
            "emulator-firmware",
            move || bios::firmware_status(&target, exe.as_deref()),
            move |(installed, dir), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    d.firmware_checking = false;
                    d.firmware = Some((installed, dir));
                    if announce {
                        if installed {
                            toast::success(t("setup_firmware_found"), cx);
                        } else if !ps4 {
                            toast::error(t("setup_firmware_not_yet"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The Emulator tab shown again (back from another tab): its BIOS,
    /// firmware and trophy key sections probe again.
    fn probe_emulator_tab(&mut self, cx: &mut Context<Self>) {
        let target = self.detail_target();
        if target == "ps1" || target == "ps2" {
            self.probe_bios(false, None, cx);
        }
        if target == "ps3" || target == "ps4" {
            self.probe_firmware(false, cx);
        }
        if target == "ps4" {
            self.probe_trophy_key(false, cx);
        }
    }

    /// The trophy key's probe; `announce` is the re-detect's toast.
    fn probe_trophy_key(&mut self, announce: bool, cx: &mut Context<Self>) {
        let exe = self.detail_config().and_then(|c| c.executable_path);
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        d.trophy_key_checking = true;
        let generation = d.generation;
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-trophy-key",
            move || hydra_emulators::shadps4::trophy_key_status(exe.as_deref()),
            move |(installed, folder), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    d.trophy_key_checking = false;
                    d.trophy_key = Some((installed, folder));
                    if announce {
                        if installed {
                            toast::success(t("trophy_key_found"), cx);
                        } else {
                            toast::error(t("trophy_key_not_found"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    // ---- RetroArch cores

    /// Installs every RetroArch core, the cores folder rescanned first.
    fn redetect_cores(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        if d.cores_installing {
            return;
        }
        d.cores_installing = true;
        cx.notify();
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let temp = std::env::temp_dir();
        let weak = cx.entity().downgrade();
        let progress_weak = weak.clone();
        ui_thread::spawn(
            "retroarch-cores",
            move || {
                let current = retroarch::get_config(&db);
                retroarch::set_cores_dir(&db, current.cores_dir.as_deref(), &user_data);
                let client = hydra_store::http_client();
                let mut failed = 0;
                for core in &known::RETROARCH_CORES {
                    let label = core.display_name;
                    let weak = progress_weak.clone();
                    let result = retroarch::install_core(
                        &db,
                        &client,
                        core.name,
                        &user_data,
                        &temp,
                        move |p| {
                            // the progress arrives on this worker; the UI
                            // strings live on the UI thread
                            let phase = p.phase;
                            let percent = p
                                .total
                                .filter(|t| *t > 0)
                                .map_or(0, |total| p.loaded * 100 / total);
                            let weak = weak.clone();
                            ui_thread::invoke(move |cx| {
                                let text = match phase {
                                    "downloading" => Some(tw(
                                        "setup_install_downloading",
                                        &[("percent", (percent as f64).into())],
                                    )),
                                    "extracting" => Some(t("setup_install_extracting")),
                                    _ => None,
                                };
                                let status = text.map(|text| format!("{label}: {text}"));
                                let _ = weak.update(cx, |page, cx| {
                                    if let Some(d) = page.emulation.detail.as_mut() {
                                        d.core_status = status;
                                    }
                                    cx.notify();
                                });
                            });
                        },
                    );
                    if let Err(error) = &result {
                        log::error!(
                            "Failed to install the RetroArch core {}: {error}",
                            core.name
                        );
                        failed += 1;
                    }
                }
                (failed, retroarch::get_config(&db))
            },
            move |(failed, next), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(d) = page.emulation.detail.as_mut() {
                        d.cores_installing = false;
                        d.core_status = None;
                    }
                    let installed = next.cores.values().filter(|c| c.installed).count();
                    page.emulation.retroarch = Some(next);
                    if failed > 0 {
                        toast::error(
                            tr_with(
                                "settings.retroarch_cores_install_failed",
                                &[("count", (failed as f64).into())],
                            ),
                            cx,
                        );
                    } else if installed == known::RETROARCH_CORES.len() {
                        toast::success(t("retroarch_cores_ready"), cx);
                    } else {
                        toast::success(
                            tw(
                                "retroarch_cores_installed_count",
                                &[
                                    ("installed", (installed as f64).into()),
                                    ("total", (known::RETROARCH_CORES.len() as f64).into()),
                                ],
                            ),
                            cx,
                        );
                    }
                    cx.notify();
                });
            },
        );
    }

    fn browse_cores_dir(&mut self, cx: &mut Context<Self>) {
        let current = self.detail_retroarch().and_then(|c| c.cores_dir);
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "retroarch-pick-cores",
            move || {
                let picked = pick_folder(current.as_deref())?;
                Some(retroarch::set_cores_dir(
                    &db,
                    Some(&picked.to_string_lossy()),
                    &user_data,
                ))
            },
            move |next, cx| {
                let Some(next) = next else { return };
                let _ = weak.update(cx, |page, cx| {
                    page.emulation.retroarch = Some(next);
                    cx.notify();
                });
            },
        );
    }

    fn reset_cores_dir(&mut self, cx: &mut Context<Self>) {
        let db = app::db();
        let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
        let next = retroarch::set_cores_dir(&db, None, &user_data);
        self.emulation.retroarch = Some(next);
        cx.notify();
    }

    // ---- ROM folders

    fn rescan(&mut self, cx: &mut Context<Self>) {
        let folders = if self.detail_target() == "retroarch" {
            self.detail_retroarch()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        } else {
            self.detail_config()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        };
        if folders.is_empty() {
            toast::error(t("no_rom_folder"), cx);
            return;
        }
        let target = self.detail_target();
        let folders = folders
            .into_iter()
            .map(|f| (f.path, f.scan_subfolders))
            .collect();
        crate::services::classics_scan::start(&target, folders, true, cx);
        cx.notify();
    }

    /// A scan settled: new configs and ROMs.
    pub(super) fn on_scan_settled(&mut self, cx: &mut Context<Self>) {
        // a failed RetroArch scan toasts (the setup wizard takes it while it
        // is open)
        if self.emulation.setup.is_none()
            && self.detail_target() == "retroarch"
            && let Some(message) = crate::services::classics_scan::take_error("retroarch", cx)
        {
            toast::error(message, cx);
        }
        self.reload_detail(cx);
        self.refresh_detail(cx);
    }

    fn add_folder(&mut self, cx: &mut Context<Self>) {
        let target = self.detail_target();
        let known_paths: Vec<String> = if target == "retroarch" {
            self.detail_retroarch()
                .map(|c| c.rom_folders.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default()
        } else {
            self.detail_config()
                .map(|c| c.rom_folders.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default()
        };
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-add-folder",
            move || {
                let picked = pick_folder(None)?;
                let path = picked.to_string_lossy().into_owned();
                if known_paths.contains(&path) {
                    return Some(Err(()));
                }
                let folders: Vec<(String, bool)> = if target == "retroarch" {
                    retroarch::add_rom_folder(&db, &path, true)
                        .rom_folders
                        .iter()
                        .map(|f| (f.path.clone(), f.scan_subfolders))
                        .collect()
                } else {
                    // the folder is registered, then it alone is scanned
                    hydra_emulators::import::ensure_rom_folder_registered(
                        &db, &target, &path, true,
                    );
                    vec![(path, true)]
                };
                Some(Ok((target, folders)))
            },
            move |added, cx| {
                let Some(added) = added else { return };
                let Ok((target, folders)) = added else {
                    toast::error(t("folder_already_added"), cx);
                    return;
                };
                let _ = weak.update(cx, |page, cx| {
                    page.reload_detail(cx);
                    crate::services::classics_scan::start(&target, folders, true, cx);
                });
            },
        );
    }

    fn toggle_subfolders(&mut self, id: String, cx: &mut Context<Self>) {
        let target = self.detail_target();
        if let Some(d) = self.emulation.detail.as_mut() {
            d.busy = true;
        }
        cx.notify();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-toggle-subfolders",
            move || {
                if target == "retroarch" {
                    let current = retroarch::get_config(&db);
                    let value = !current
                        .rom_folders
                        .iter()
                        .any(|f| f.id == id && f.scan_subfolders);
                    retroarch::toggle_subfolders(&db, &id, value);
                    return;
                }
                // subfolders toggled: rescan that folder's counts
                let current = config::get_emulator_config(&db, &target);
                if let (Some(folder), Some(binary)) = (
                    current.rom_folders.iter().find(|f| f.id == id).cloned(),
                    known::known_binary(&target),
                ) {
                    let value = !folder.scan_subfolders;
                    let scan = hydra_emulators::scan::scan_rom_folder(
                        Path::new(&folder.path),
                        binary,
                        value,
                        None,
                        |_| {},
                    );
                    config::update_emulator_config(&db, &target, |mut c| {
                        for f in c.rom_folders.iter_mut().filter(|f| f.id == id) {
                            f.scan_subfolders = value;
                            f.file_count = scan.file_count;
                            f.size_bytes = scan.size_bytes;
                            f.last_scan_at = Some(config::now_ms());
                        }
                        config::recompute_totals(c)
                    });
                }
            },
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(d) = page.emulation.detail.as_mut() {
                        d.busy = false;
                    }
                    page.reload_detail(cx);
                });
            },
        );
    }

    fn change_folder(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(current) = self.detail_retroarch() else {
            return;
        };
        let Some(folder) = current.rom_folders.iter().find(|f| f.id == id).cloned() else {
            return;
        };
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "retroarch-change-folder",
            move || {
                let picked = pick_folder(Some(&folder.path))?;
                let path = picked.to_string_lossy().into_owned();
                if path == folder.path {
                    return None;
                }
                if current.rom_folders.iter().any(|f| f.path == path) {
                    return Some(None);
                }
                Some(Some(retroarch::change_rom_folder(&db, &folder.id, &path)))
            },
            move |result, cx| match result {
                None => {}
                Some(None) => toast::error(t("folder_already_added"), cx),
                Some(Some(next)) => {
                    let folders: Vec<(String, bool)> = next
                        .rom_folders
                        .iter()
                        .map(|f| (f.path.clone(), f.scan_subfolders))
                        .collect();
                    let _ = weak.update(cx, |page, cx| {
                        page.emulation.retroarch = Some(next);
                        crate::services::classics_scan::start("retroarch", folders, true, cx);
                        cx.notify();
                    });
                }
            },
        );
    }

    fn confirm_remove_folder(&mut self, id: String, cx: &mut Context<Self>) {
        let retro = self.detail_target() == "retroarch";
        let folders = if retro {
            self.detail_retroarch()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        } else {
            self.detail_config()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        };
        let Some(folder) = folders.into_iter().find(|f| f.id == id) else {
            return;
        };
        let target = self.detail_target();
        let weak = cx.entity().downgrade();
        modal::confirm(
            Confirm::new(
                t("remove_rom_folder_title"),
                tw(
                    "remove_rom_folder_description",
                    &[("path", folder.path.into())],
                ),
                t("remove"),
                t("cancel_remove"),
                false,
                move |_, cx| {
                    let db = app::db();
                    if retro {
                        retroarch::remove_rom_folder(&db, &id);
                    } else {
                        config::update_emulator_config(&db, &target, |mut c| {
                            c.rom_folders.retain(|f| f.id != id);
                            config::recompute_totals(c)
                        });
                    }
                    let _ = weak.update(cx, |page, cx| {
                        page.reload_detail(cx);
                        page.refresh_detail(cx);
                    });
                },
            ),
            cx,
        );
    }

    fn confirm_remove_emulator(&mut self, cx: &mut Context<Self>) {
        let name = self.binary_name();
        let target = self.detail_target();
        let db = app::db();
        let count = emulator_games_count(&db, &target);
        let weak = cx.entity().downgrade();
        let mut confirm = Confirm::new(
            tw("remove_emulator_title", &[("name", name.clone().into())]),
            tw(
                "remove_emulator_description",
                &[("name", name.clone().into())],
            ),
            t("remove"),
            t("cancel_remove"),
            false,
            |_, _| {},
        )
        // Dialogs.busy: the dialog waits for the removal
        .keep_open();
        if count > 0 {
            confirm.checkbox = Some(tr_count(
                "settings.remove_emulator_games",
                count as f64,
                &[("name", name.clone().into())],
            ));
        }
        confirm.on_confirm = Box::new(move |checked, _, _cx| {
            let remove_games = count > 0 && checked;
            let (db, api) = (app::db(), app::api());
            let target = target.clone();
            let name = name.clone();
            let weak = weak.clone();
            ui_thread::spawn(
                "emulator-remove",
                move || {
                    if target == "retroarch" {
                        retroarch::remove(&db);
                    } else {
                        config::update_emulator_config(&db, &target, |c| EmulatorConfig {
                            executable_path: None,
                            detected_version: None,
                            detected_at: None,
                            bios_path: None,
                            rom_folders: Vec::new(),
                            last_scan_at: None,
                            total_files: 0.0,
                            total_size_bytes: 0.0,
                            ..c
                        });
                    }
                    if remove_games {
                        remove_classics_games(&db, &api, &target)
                    } else {
                        0
                    }
                },
                move |removed, cx| {
                    modal::finish_confirm(cx);
                    if removed > 0 {
                        crate::shell::reload_library(cx);
                    }
                    let title = tw("remove_emulator_success", &[("name", name.into())]);
                    let message = (removed > 0).then(|| {
                        tr_count(
                            "settings.remove_emulator_games_removed",
                            removed as f64,
                            &[],
                        )
                    });
                    toast::show(toast::Kind::Success, title, message, toast::DEFAULT_MS, cx);
                    let _ = weak.update(cx, |page, cx| page.close_detail(cx));
                },
            );
        });
        // the button reads "Removing…" while it runs
        modal::confirm_with_busy_label(confirm, t("remove_emulator_removing"), cx);
    }

    // ---- the save location

    /// The picked folder through the location's setter (RPCS3's
    /// configuration root, shadPS4's data folder), then the status again; an
    /// invalid folder toasts.
    fn select_save_location(&mut self, root: String, cx: &mut Context<Self>) {
        let Some(d) = self.emulation.detail.as_mut() else {
            return;
        };
        let Some(prefix) = hydra_emulators::save_location::key_prefix(&d.target) else {
            return;
        };
        d.save_location_busy = true;
        let (target, generation) = (d.target.clone(), d.generation);
        let db = app::db();
        let weak = cx.entity().downgrade();
        cx.notify();
        ui_thread::spawn(
            "emulator-save-location",
            move || {
                let ok = hydra_emulators::save_location::select(&db, &target, &root).is_ok();
                (ok, save_location_status(&db, &target))
            },
            move |(ok, status), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if !ok {
                        toast::error(t(&format!("{prefix}_invalid_selection")), cx);
                    }
                    // the saved config again
                    page.reload_detail(cx);
                    let Some(d) = page.emulation.detail.as_mut() else {
                        return;
                    };
                    if d.generation != generation {
                        return;
                    }
                    d.save_location_busy = false;
                    d.save_location = status;
                    cx.notify();
                });
            },
        );
    }

    /// The folder picker, starting at the chosen or resolved folder.
    fn browse_save_location(&mut self, cx: &mut Context<Self>) {
        let Some(status) = self
            .emulation
            .detail
            .as_ref()
            .and_then(|d| d.save_location.clone())
        else {
            return;
        };
        let current = status.selected_root.or(status.resolved_root);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulator-save-location-pick",
            move || pick_folder(current.as_deref()),
            move |picked, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    page.select_save_location(picked.to_string_lossy().into_owned(), cx)
                });
            },
        );
    }

    /// The save location: hidden until the status is read, and
    /// while the status is ready with a single folder.
    fn save_location_row(
        &self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.emulation.detail.as_ref()?;
        let prefix = hydra_emulators::save_location::key_prefix(&d.target)?;
        let key = |suffix: &str| t(&format!("{prefix}_{suffix}"));
        let status = d.save_location.as_ref()?;
        let state = status.status;
        let hydra_emulators::save_location::Choices {
            selected_root: selected,
            roots,
        } = hydra_emulators::save_location::choices(Some(status));
        if state == "ready" && roots.len() <= 1 {
            return None;
        }
        let configured = self
            .detail_config()
            .is_some_and(|c| c.executable().is_some());
        let disabled = d.busy || d.save_location_busy || !configured;
        let select_disabled = disabled || roots.is_empty();
        let mut options = Vec::new();
        if selected.is_empty() {
            options.push(SelectOption::new("", key("no_folder")));
        }
        options.extend(
            roots
                .iter()
                .map(|r| SelectOption::new(r.clone(), r.clone())),
        );
        let field = self.emulation.save_location_select.render(
            "save-location-select",
            &options,
            &selected,
            false,
            window,
            cx,
            |page| &mut page.emulation.save_location_select,
            |page, value, _, cx| {
                if !value.is_empty() {
                    page.select_save_location(value.to_string(), cx);
                }
            },
        );
        let ready = state == "ready";
        let header = section_header(
            key("title"),
            if ready {
                key("description")
            } else {
                key(state)
            },
            Some(status_pill(
                ready,
                if ready {
                    key("ready")
                } else {
                    t("not_detected")
                },
            )),
        );
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(header)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            // .emulator-detail__config-root-select; a disabled
                            // select-field is at 0.5 and takes no presses
                            div()
                                .relative()
                                .flex_1()
                                .min_w(px(240.))
                                .when(select_disabled, |d| d.opacity(0.5))
                                .child(field)
                                .when(select_disabled, |d| {
                                    d.child(
                                        div()
                                            .id("save-location-select-disabled")
                                            .absolute()
                                            .inset_0()
                                            .occlude()
                                            .cursor(gpui::CursorStyle::OperationNotAllowed),
                                    )
                                }),
                        )
                        .child(
                            button("save-location-browse", ButtonTheme::Primary)
                                .glyph("file-directory-16", 16.)
                                .label(key("browse"))
                                .disabled(disabled)
                                .on_click(
                                    cx.listener(|page, _, _, cx| page.browse_save_location(cx)),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    // ---- the view

    fn resources(&self) -> Vec<Resource> {
        let Some(d) = self.emulation.detail.as_ref() else {
            return Vec::new();
        };
        let retro = d.target == "retroarch";
        let executable = if retro {
            self.detail_retroarch()
                .and_then(|c| c.executable().map(str::to_string))
        } else {
            self.detail_config()
                .and_then(|c| c.executable().map(str::to_string))
        };
        let configured = executable.is_some();
        let name = self.binary_name();
        let mut out = vec![Resource {
            id: "executable",
            title: t("executable_path_title"),
            description: t("executable_path_description"),
            detected: configured && d.exe_exists,
            status: if !configured {
                t("not_detected")
            } else if d.exe_exists {
                t("synced")
            } else {
                t("executable_missing")
            },
            path: executable.unwrap_or_default(),
            placeholder: t("select_executable_placeholder"),
            path_enabled: !d.busy,
            link: None,
            link_external: false,
            link_enabled: false,
            redetect: true,
            browse: true,
            spinning: d.redetecting,
            enabled: !d.busy,
        }];
        if d.target == "ps1" || d.target == "ps2" {
            let installed = d.bios.as_ref().is_some_and(|b| b.0);
            let path = d
                .bios
                .as_ref()
                .and_then(|b| b.1.clone())
                .or(self.detail_config().and_then(|c| c.bios_path));
            out.push(Resource {
                id: "bios",
                title: t("bios_section_title"),
                description: tw("bios_section_description", &[("name", name.clone().into())]),
                detected: installed,
                status: if installed {
                    t("setup_bios_found")
                } else {
                    t("not_detected")
                },
                path: path.unwrap_or_default(),
                placeholder: t("bios_folder_none"),
                path_enabled: !d.busy,
                link: None,
                link_external: false,
                link_enabled: false,
                redetect: true,
                browse: true,
                spinning: d.bios_checking,
                enabled: !d.busy,
            });
        }
        if d.target == "ps3" || d.target == "ps4" {
            let ps4 = d.target == "ps4";
            let installed = d.firmware.as_ref().is_some_and(|f| f.0);
            let path = d.firmware.as_ref().and_then(|f| f.1.clone());
            out.push(Resource {
                id: "firmware",
                title: t("firmware_section_title"),
                description: if ps4 {
                    t("firmware_section_description_ps4")
                } else {
                    t("firmware_section_description")
                },
                // shadPS4's modules are optional: never a missing state
                detected: ps4 || installed,
                status: if installed {
                    t("setup_firmware_found")
                } else if ps4 {
                    t("firmware_status_optional")
                } else {
                    t("not_detected")
                },
                path_enabled: path.is_some(),
                path: path.unwrap_or_default(),
                placeholder: t("setup_firmware_not_yet"),
                link: Some(if ps4 {
                    t("firmware_guide_link")
                } else {
                    t("firmware_official_link")
                }),
                link_external: true,
                link_enabled: true,
                redetect: true,
                browse: false,
                spinning: d.firmware_checking,
                enabled: !d.busy,
            });
        }
        if d.target == "ps4" {
            let (installed, folder) = d.trophy_key.clone().unwrap_or_default();
            out.push(Resource {
                id: "trophy_key",
                title: t("trophy_key_section_title"),
                description: t("trophy_key_section_description"),
                detected: installed,
                status: if installed {
                    t("trophy_key_found")
                } else {
                    t("not_detected")
                },
                path_enabled: !folder.is_empty(),
                path: folder,
                placeholder: t("trophy_key_not_found"),
                link: Some(t("firmware_guide_link")),
                link_external: true,
                link_enabled: true,
                redetect: true,
                browse: false,
                spinning: d.trophy_key_checking,
                enabled: !d.busy,
            });
        }
        if retro && let Some(c) = self.detail_retroarch() {
            let installed = known::RETROARCH_CORES
                .iter()
                .filter(|core| c.cores.get(core.name).is_some_and(|s| s.installed))
                .count();
            let all = installed == known::RETROARCH_CORES.len();
            let status: SharedString = if let Some(status) = d.core_status.clone() {
                status.into()
            } else if all {
                t("retroarch_cores_ready")
            } else {
                tw(
                    "retroarch_cores_installed_count",
                    &[
                        ("installed", (installed as f64).into()),
                        ("total", (known::RETROARCH_CORES.len() as f64).into()),
                    ],
                )
            };
            out.push(Resource {
                id: "cores",
                title: t("retroarch_cores_section_title"),
                description: known::RETROARCH_CORES
                    .iter()
                    .map(|core| core.display_name)
                    .collect::<Vec<_>>()
                    .join(" · ")
                    .into(),
                detected: all,
                status,
                path: c.cores_dir.clone().unwrap_or_default(),
                placeholder: t("retroarch_cores_folder_default"),
                path_enabled: !d.busy && !d.cores_installing,
                link: c
                    .cores_dir
                    .is_some()
                    .then(|| t("retroarch_cores_folder_reset")),
                link_external: false,
                link_enabled: !d.busy && !d.cores_installing,
                redetect: true,
                browse: true,
                spinning: d.cores_installing,
                enabled: !d.busy && !d.cores_installing,
            });
        }
        out
    }

    fn resource_action(&mut self, id: &'static str, action: &'static str, cx: &mut Context<Self>) {
        match (id, action) {
            ("executable", "redetect") => self.redetect_executable(cx),
            ("bios", "redetect") => self.probe_bios(true, None, cx),
            ("firmware", "redetect") => self.probe_firmware(true, cx),
            ("cores", "redetect") => self.redetect_cores(cx),
            ("executable", "browse" | "path") => self.browse_executable(cx),
            ("bios", "browse" | "path") => self.browse_bios(cx),
            ("cores", "browse" | "path") => self.browse_cores_dir(cx),
            ("firmware", "path") => {
                if let Some(path) = self
                    .emulation
                    .detail
                    .as_ref()
                    .and_then(|d| d.firmware.clone())
                    .and_then(|f| f.1)
                {
                    if self.detail_target() == "ps4" {
                        // the modules folder opens, made when missing
                        let path = path.clone();
                        std::thread::spawn(move || hydra_launch::open_folder(&path));
                    } else {
                        crate::game::reveal(Path::new(&path));
                    }
                }
            }
            ("firmware", "link") => crate::services::checkout::open_external(&firmware_guide_url(
                &self.detail_target(),
                app::i18n().language(),
            )),
            ("trophy_key", "redetect") => self.probe_trophy_key(true, cx),
            ("trophy_key", "path") => {
                if let Some((_, folder)) = self
                    .emulation
                    .detail
                    .as_ref()
                    .and_then(|d| d.trophy_key.clone())
                    .filter(|(_, folder)| !folder.is_empty())
                {
                    let folder = folder.clone();
                    std::thread::spawn(move || hydra_launch::open_folder(&folder));
                }
            }
            ("trophy_key", "link") => {
                crate::services::checkout::open_external(hydra_emulators::shadps4::QUICK_START_URL)
            }
            ("cores", "link") => self.reset_cores_dir(cx),
            _ => {}
        }
    }

    fn resource_row(&self, res: Resource, cx: &mut Context<Self>) -> AnyElement {
        let id = res.id;
        let spin = self
            .emulation
            .detail
            .as_ref()
            .map(|d| d.started.elapsed().as_secs_f32() / 0.9 * std::f32::consts::TAU)
            .unwrap_or(0.0);
        let link = res.link.clone().map(|text| {
            let enabled = res.link_enabled;
            let group: SharedString = format!("res-link-{id}").into();
            div()
                .id(group.clone())
                .group(group.clone())
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .when(enabled, |d| {
                    d.on_click(
                        cx.listener(move |page, _, _, cx| page.resource_action(id, "link", cx)),
                    )
                })
                .when(res.link_external, |d| {
                    d.child(
                        svg()
                            .path(icon("link-external-12"))
                            .size(px(12.))
                            .text_color(hex(theme::SUBTLE))
                            .when(enabled, |s| {
                                s.group_hover(group.clone(), |s| s.text_color(hex(theme::BODY)))
                            }),
                    )
                })
                .child(
                    // body and underlined under the pointer, while enabled
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .when(enabled, |s| {
                            s.group_hover(group.clone(), |s| {
                                s.text_color(hex(theme::BODY)).underline()
                            })
                        })
                        .child(text),
                )
        });
        let trailing = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .children(link)
            .child(status_pill(res.detected, res.status.clone()))
            .into_any_element();
        let has_path = !res.path.is_empty();
        let path_box = div()
            .id(SharedString::from(format!("res-path-{id}")))
            .flex_1()
            .min_w(px(240.))
            .overflow_hidden()
            .h(px(45.))
            .px(px(17.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .transitions(|t| t.border_color(millis(120).with_easing(ease)))
            .when(!res.path_enabled, |d| {
                d.opacity(0.6)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            })
            .when(res.path_enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(white(0.2)))
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.resource_action(id, "path", cx)),
                    )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(if has_path {
                        hex(theme::BODY)
                    } else {
                        hex(theme::SUBTLE)
                    })
                    .child(if has_path {
                        SharedString::from(res.path.clone())
                    } else {
                        res.placeholder.clone()
                    }),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(section_header(
                res.title.clone(),
                res.description.clone(),
                Some(trailing),
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.))
                    .child(path_box)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(8.))
                            .when(res.redetect, |d| {
                                d.child(
                                    button(
                                        SharedString::from(format!("res-redetect-{id}")),
                                        ButtonTheme::Outline,
                                    )
                                    .glyph_rotated(
                                        "sync-13",
                                        13.,
                                        if res.spinning { spin } else { 0.0 },
                                    )
                                    .label(t("re_detect"))
                                    .disabled(!res.enabled || res.spinning)
                                    .on_click(cx.listener(
                                        move |page, _, _, cx| {
                                            page.resource_action(id, "redetect", cx)
                                        },
                                    )),
                                )
                            })
                            .when(res.browse, |d| {
                                d.child(
                                    button(
                                        SharedString::from(format!("res-browse-{id}")),
                                        ButtonTheme::Primary,
                                    )
                                    .glyph("file-directory-16", 16.)
                                    .label(t("browse"))
                                    .disabled(!res.enabled)
                                    .on_click(cx.listener(
                                        move |page, _, _, cx| {
                                            page.resource_action(id, "browse", cx)
                                        },
                                    )),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_emulator_tab(&self, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = self.emulation.detail.as_ref() else {
            return div().into_any_element();
        };
        let busy = d.busy;
        let name = self.binary_name();
        let configured = if d.target == "retroarch" {
            self.detail_retroarch()
                .is_some_and(|c| c.executable().is_some())
        } else {
            self.detail_config()
                .is_some_and(|c| c.executable().is_some())
        };
        let mut col = div().flex().flex_col().gap(px(28.));
        for res in self.resources() {
            let is_bios = res.id == "bios";
            let is_executable = res.id == "executable";
            col = col.child(self.resource_row(res, cx));
            if is_executable && let Some(row) = self.save_location_row(window, cx) {
                col = col.child(row);
            }
            if is_bios {
                col = col.child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            div().pt(px(4.)).child(
                                svg()
                                    .path(icon("info-14"))
                                    .size(px(14.))
                                    .text_color(hex(theme::SUBTLE)),
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .line_height(px(22.))
                                .text_color(hex(theme::SUBTLE))
                                .child(tw("bios_note", &[("name", name.clone().into())])),
                        ),
                );
            }
        }
        if configured {
            // RetroArch's: disabled={busy || scan.active}
            let busy = busy
                || (self
                    .emulation
                    .detail
                    .as_ref()
                    .is_some_and(|d| d.target == "retroarch")
                    && crate::services::classics_scan::is_active_kind(true, cx));
            col = col.child(
                div().pt(px(4.)).flex().child(
                    div()
                        .id("remove-emulator")
                        .group("remove-emulator")
                        .py(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when(busy, |d| {
                            d.opacity(0.5)
                                .cursor(gpui::CursorStyle::OperationNotAllowed)
                        })
                        .when(!busy, |d| {
                            d.cursor_pointer().on_click(
                                cx.listener(|page, _, _, cx| page.confirm_remove_emulator(cx)),
                            )
                        })
                        .child(
                            svg()
                                .path(icon("trash-14"))
                                .size(px(14.))
                                .text_color(hex(theme::SUBTLE))
                                .when(!busy, |s| {
                                    s.group_hover("remove-emulator", |s| {
                                        s.text_color(hex(theme::ERROR))
                                    })
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .when(!busy, |s| {
                                    s.group_hover("remove-emulator", |s| {
                                        s.text_color(hex(theme::ERROR))
                                    })
                                })
                                .child(t("remove_emulator")),
                        ),
                ),
            );
        }
        col.into_any_element()
    }

    fn render_folders_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = self.emulation.detail.as_ref() else {
            return div().into_any_element();
        };
        let retro = d.target == "retroarch";
        // the ROM folders: disabled while busy or while this page's kind of
        // scan runs (RetroArch's, or an emulator's)
        let enabled = !d.busy && !crate::services::classics_scan::is_active_kind(retro, cx);
        let folders = if retro {
            self.detail_retroarch()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        } else {
            self.detail_config()
                .map(|c| c.rom_folders)
                .unwrap_or_default()
        };
        let language = app::i18n().language().to_string();
        let rows: Vec<AnyElement> = folders
            .into_iter()
            .map(|f| {
                let files = tr_with(
                    if f.file_count == 1.0 {
                        "settings.file_count_one"
                    } else {
                        "settings.file_count_other"
                    },
                    &[("count", f.file_count.into())],
                );
                let last_scan = match f.last_scan_at {
                    Some(ts) => tw(
                        "last_scan_relative",
                        &[(
                            "value",
                            relative_short(ts as i64, config::now_ms() as i64, &language).into(),
                        )],
                    ),
                    None => t("last_scan_never"),
                };
                let (toggle_id, change_id, remove_id) = (f.id.clone(), f.id.clone(), f.id.clone());
                let icon_button = |id: String, glyph: &'static str, danger: bool| {
                    let group: SharedString = id.clone().into();
                    div()
                        .id(SharedString::from(id))
                        .group(group.clone())
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(!enabled, |d| d.opacity(0.5))
                        .when(enabled, |d| d.cursor_pointer())
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(16.))
                                .text_color(hex(theme::SUBTLE))
                                .when(enabled && danger, |s| {
                                    s.group_hover(group, |s| s.text_color(hex(theme::ERROR)))
                                }),
                        )
                };
                div()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(hex(theme::DARK_BACKGROUND))
                    .p(px(17.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        svg()
                            .path(icon("file-directory-24"))
                            .size(px(24.))
                            .flex_none()
                            .text_color(hex(theme::BODY)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(f.path.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(files)
                                    .child(dot())
                                    .child(last_scan),
                            ),
                    )
                    .child(
                        checkbox(
                            SharedString::from(format!("subfolders-{}", f.id)),
                            f.scan_subfolders,
                            t("scan_subfolders"),
                            !enabled,
                        )
                        .when(enabled, |d| {
                            d.on_click(cx.listener(move |page, _, _, cx| {
                                page.toggle_subfolders(toggle_id.clone(), cx)
                            }))
                        }),
                    )
                    .when(retro, |d| {
                        let button =
                            icon_button(format!("folder-change-{}", f.id), "pencil", false).when(
                                enabled,
                                |d| {
                                    d.on_click(cx.listener(move |page, _, _, cx| {
                                        page.change_folder(change_id.clone(), cx)
                                    }))
                                },
                            );
                        d.child(tooltip::attach(
                            button,
                            format!("folder-change-tip-{}", f.id),
                            t("setup_rom_change"),
                            tooltip::Place::Top,
                        ))
                    })
                    .child(
                        icon_button(format!("folder-remove-{}", f.id), "x-16", true).when(
                            enabled,
                            |d| {
                                d.on_click(cx.listener(move |page, _, _, cx| {
                                    page.confirm_remove_folder(remove_id.clone(), cx)
                                }))
                            },
                        ),
                    )
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(section_header(
                t("rom_folders_section_title"),
                t("rom_folders_section_description"),
                Some(
                    button("add-rom-folder", ButtonTheme::Outline)
                        .glyph("plus-14", 14.)
                        .label(t("add_folder"))
                        .disabled(!enabled)
                        .on_click(cx.listener(|page, _, _, cx| page.add_folder(cx)))
                        .into_any_element(),
                ),
            ))
            .child(div().flex().flex_col().gap(px(8.)).map(|d| {
                if rows.is_empty() {
                    d.child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("no_rom_folder")),
                    )
                } else {
                    d.children(rows)
                }
            }))
            .into_any_element()
    }

    fn render_library_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(target) = self.emulation.detail.as_ref().map(|d| d.target.clone()) else {
            return div().into_any_element();
        };
        let retro = target == "retroarch";
        let label = if retro {
            "RetroArch".to_string()
        } else {
            known::system_label(&target).to_string()
        };
        let (total_files, total_size, last_scan, folder_count) = if retro {
            let c = self.detail_retroarch().unwrap_or_default();
            (
                c.total_files,
                c.total_size_bytes,
                c.last_scan_at,
                c.rom_folders.len(),
            )
        } else {
            let c = self.detail_config().unwrap_or_default();
            (
                c.total_files,
                c.total_size_bytes,
                c.last_scan_at,
                c.rom_folders.len(),
            )
        };
        let language = app::i18n().language().to_string();
        let format_last_scan = |ts: Option<f64>| {
            ts.map_or("—".to_string(), |ts| {
                relative_short(ts as i64, config::now_ms() as i64, &language)
            })
        };
        let storage_caption = if total_files == 0.0 {
            t("stat_storage_caption_zero")
        } else {
            let folders_label = tr_with(
                if folder_count == 1 {
                    "settings.folder_count_one"
                } else {
                    "settings.folder_count_other"
                },
                &[("count", (folder_count as f64).into())],
            );
            tw(
                if total_files == 1.0 {
                    "stat_storage_caption_one"
                } else {
                    "stat_storage_caption_other"
                },
                &[
                    ("count", total_files.into()),
                    ("folders", folders_label.to_string().into()),
                ],
            )
        };
        let stats = [
            (
                "emulation-gamepad-16",
                t("stat_games"),
                app::i18n().format_number(total_files),
                tw("stat_games_caption", &[("system", label.clone().into())]),
            ),
            (
                "database-16",
                t("stat_storage"),
                crate::data::format_bytes(total_size),
                storage_caption,
            ),
            (
                "clock-16",
                t("stat_last_scan"),
                format_last_scan(last_scan),
                t("stat_last_scan_caption"),
            ),
        ];
        let stat_cards = stats.into_iter().map(|(glyph, name, value, caption)| {
            div()
                .flex_1()
                .rounded(px(8.))
                .border_1()
                .border_color(white(0.06))
                .bg(hex(theme::DARK_BACKGROUND))
                // __stat: padding 16px inside its border
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(16.))
                                .text_color(hex(theme::SUBTLE)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::SUBTLE))
                                .child(name),
                        ),
                )
                .child(
                    div()
                        .text_size(px(28.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(18.))
                        .text_color(hex(theme::SUBTLE))
                        .child(caption),
                )
        });
        let platform_counts: Vec<String> = if retro {
            let c = self.detail_retroarch().unwrap_or_default();
            known::RETROARCH_PLATFORMS
                .iter()
                .map(|p| {
                    format!(
                        "{} {}",
                        known::retroarch_platform_label(p),
                        c.per_platform_counts.get(*p).copied().unwrap_or(0.0)
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let library = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(section_header(
                t("library_section_title"),
                tw(
                    "library_section_description",
                    &[("system", label.clone().into())],
                ),
                Some(
                    button("library-rescan", ButtonTheme::Outline)
                        .glyph("sync-13", 13.)
                        .label(t("rescan"))
                        // disabled={busy || scan.active}
                        .disabled(
                            self.emulation.detail.as_ref().is_some_and(|d| d.busy)
                                || crate::services::classics_scan::is_active_kind(retro, cx),
                        )
                        .on_click(cx.listener(|page, _, _, cx| page.rescan(cx)))
                        .into_any_element(),
                ),
            ))
            .child(div().flex().gap(px(12.)).children(stat_cards))
            .when(!platform_counts.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .children(platform_counts.into_iter().enumerate().map(|(i, c)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .when(i > 0, |d| d.child(dot()))
                                .child(
                                    div()
                                        .text_size(px(theme::HINT_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(c),
                                )
                        })),
                )
            });
        let mut col = div().flex().flex_col().gap(px(28.)).child(library);
        // RetroArch shows its ROMs once a scan ran
        let scanned = self
            .detail_retroarch()
            .is_some_and(|c| c.last_scan_at.is_some());
        if !retro || scanned {
            col = col.child(self.render_roms(&label, cx));
        }
        col.into_any_element()
    }

    fn render_roms(&mut self, label: &str, cx: &mut Context<Self>) -> AnyElement {
        let scale = app::scale();
        let Some(d) = self.emulation.detail.as_mut() else {
            return div().into_any_element();
        };
        let query = d.query.trim().to_lowercase();
        let filtered: Vec<Rom> = d
            .roms
            .iter()
            .filter(|r| {
                query.is_empty()
                    || r.title.to_lowercase().contains(&query)
                    || r.skus.iter().any(|s| s.to_lowercase().contains(&query))
                    || r.platform
                        .is_some_and(|p| p.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        let page_count = filtered.len().div_ceil(PAGE_SIZE).max(1);
        d.page = d.page.min(page_count - 1);
        let page = d.page;
        let empty = d.roms.is_empty();
        let search = d.search.clone();
        // lazy 32px covers for the rows on the page
        let shown: Vec<Rom> = filtered
            .iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .cloned()
            .collect();
        let mut rows = Vec::new();
        for rom in shown {
            let cover = match (d.covers.get(&rom.object_id), &rom.icon_url) {
                (Some(cover), _) => cover.clone(),
                (None, Some(url)) => {
                    d.covers.insert(rom.object_id.clone(), None);
                    let weak = cx.entity().downgrade();
                    let key = rom.object_id.clone();
                    crate::images::load_square(url.clone(), 32, cx, move |image, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(d) = page.emulation.detail.as_mut() {
                                d.covers.insert(key, Some(image));
                            }
                            cx.notify();
                        });
                    });
                    None
                }
                (None, None) => None,
            };
            let _ = scale;
            let object_id = rom.object_id.clone();
            let title = rom.title.clone();
            let group: SharedString = format!("rom-{}", rom.object_id).into();
            rows.push(
                div()
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .id(group.clone())
                            .group(group.clone())
                            .max_w(gpui::relative(0.7))
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |_, _, _, cx| {
                                crate::shell::navigate(
                                    format!(
                                        "/game/launchbox/{object_id}?title={}",
                                        crate::nav::encode(&title)
                                    ),
                                    cx,
                                )
                            }))
                            .child(
                                div()
                                    .size(px(32.))
                                    .flex_none()
                                    .rounded(px(4.))
                                    .overflow_hidden()
                                    .children(cover.map(|c| img(c).rounded(px(4.)).size_full())),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(theme::MUTED))
                                    .opacity(0.8)
                                    .group_hover(group, |s| s.opacity(1.0).underline())
                                    .child(rom.title.clone()),
                            ),
                    )
                    // __rom-leader: border-bottom 1px dashed rgba(255,255,255,.12)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(24.))
                            .border_b_1()
                            .border_dashed()
                            .border_dashed_length(3.)
                            .border_dashed_gap(2.)
                            .border_color(white(0.12)),
                    )
                    .children(rom.size.map(|s| {
                        div()
                            .text_color(hex(theme::MUTED))
                            .opacity(0.5)
                            .child(crate::data::format_bytes(s))
                    }))
                    // RetroArch's rows: the platform, like the size
                    .children(
                        rom.platform
                            .map(|p| div().text_color(hex(theme::MUTED)).opacity(0.5).child(p)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(4.))
                            .children(regions(&rom.skus).into_iter().map(|flag| {
                                img(format!("images/flags/{flag}.png"))
                                    .w(px(18.))
                                    .h(px(10.125))
                                    .rounded(px(4.))
                            })),
                    )
                    .into_any_element(),
            );
        }
        let pager = |id: &'static str,
                     glyph: &'static str,
                     enabled: bool,
                     to: usize,
                     cx: &mut Context<Self>| {
            let hover_group = SharedString::from(format!("{id}-hover"));
            div()
                .id(id)
                .group(hover_group.clone())
                .size(px(32.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .justify_center()
                .when(!enabled, |d| {
                    d.opacity(0.4)
                        .cursor(gpui::CursorStyle::OperationNotAllowed)
                })
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.border_color(white(0.2)))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            if let Some(d) = page.emulation.detail.as_mut() {
                                d.page = to;
                            }
                            cx.notify();
                        }))
                })
                // the icon dims to muted under the pointer (enabled only)
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(16.))
                        .text_color(hex(theme::BODY))
                        .when(enabled, |s| {
                            s.group_hover(hover_group, |s| s.text_color(hex(theme::MUTED)))
                        }),
                )
        };
        let no_results = filtered.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(section_header(
                t("roms_detected_title"),
                tw(
                    "roms_detected_description",
                    &[("system", label.to_string().into())],
                ),
                None,
            ))
            .map(|d| {
                if empty {
                    return d.child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("no_roms_detected")),
                    );
                }
                d.child(text_field(
                    "roms-search",
                    &search,
                    t("roms_search_placeholder"),
                    FieldTheme::Primary,
                ))
                .map(|d| {
                    if no_results {
                        d.child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(t("roms_no_results")),
                        )
                    } else {
                        d.child(div().flex().flex_col().children(rows))
                    }
                })
                .when(page_count > 1, |d| {
                    d.child(
                        div()
                            .pt(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(16.))
                            .child(pager(
                                "roms-prev",
                                "chevron-left",
                                page > 0,
                                page.saturating_sub(1),
                                cx,
                            ))
                            .child(
                                div()
                                    .min_w(px(64.))
                                    .text_center()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr_with(
                                        "settings.pagination_page_of",
                                        &[
                                            ("page", ((page + 1) as f64).into()),
                                            ("total", (page_count as f64).into()),
                                        ],
                                    )),
                            )
                            .child(pager(
                                "roms-next",
                                "chevron-right",
                                page + 1 < page_count,
                                page + 1,
                                cx,
                            )),
                    )
                })
            })
            .into_any_element()
    }

    /// The back link, the summary card, the tabs and
    /// the active tab.
    pub(super) fn render_detail(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(d) = self.emulation.detail.as_ref() else {
            return div().into_any_element();
        };
        let target = d.target.clone();
        let tab = d.tab;
        let retro = target == "retroarch";
        if d.redetecting
            || d.bios_checking
            || d.firmware_checking
            || d.trophy_key_checking
            || d.cores_installing
        {
            window.request_animation_frame();
        }
        let (executable, version, total_files) = if retro {
            let c = self.detail_retroarch().unwrap_or_default();
            (
                c.executable().map(str::to_string),
                c.detected_version.clone(),
                c.total_files,
            )
        } else {
            let c = self.detail_config().unwrap_or_default();
            (
                c.executable().map(str::to_string),
                c.detected_version.clone(),
                c.total_files,
            )
        };
        let name = self.binary_name();
        let title = if retro {
            "RetroArch".to_string()
        } else {
            known::system_label(&target).to_string()
        };
        let binary = if retro {
            "retroarch".to_string()
        } else {
            known::known_binary(&target)
                .map(|b| b.binary.to_string())
                .unwrap_or_default()
        };
        let busy = d.busy;
        // scan.active: an emulator's scan (any system) here, RetroArch's on
        // RetroArch's page (the other kind's scan runs on beside it)
        let scanning = crate::services::classics_scan::is_active_kind(retro, cx);
        let spin = d.started.elapsed().as_secs_f32() / 0.9 * std::f32::consts::TAU;
        if scanning {
            window.request_animation_frame();
        }
        let detected = if executable.is_some() {
            tw("detected", &[("name", name.into())])
        } else {
            t("not_detected")
        };
        let back = div()
            .id("emulation-back")
            .group("emulation-back")
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(|page, _, _, cx| page.close_detail(cx)))
            .child(
                svg()
                    .path(icon("chevron-left-12"))
                    .size(px(12.))
                    .text_color(hex(theme::SUBTLE))
                    .group_hover("emulation-back", |s| s.text_color(hex(theme::MUTED))),
            )
            .child(
                div()
                    .text_color(hex(theme::SUBTLE))
                    .group_hover("emulation-back", |s| s.text_color(hex(theme::MUTED)))
                    .child(t("back_to_emulation")),
            );
        let summary = div()
            .rounded(px(8.))
            .border_1()
            .border_color(white(0.06))
            .bg(linear_gradient(
                90.,
                linear_color_stop(theme::rgba8(250, 250, 250, 0.08), 0.),
                linear_color_stop(theme::rgba8(250, 250, 250, 0.04), 1.),
            ))
            // __hero: padding 32px inside its border
            .p(px(32.))
            .flex()
            .items_center()
            .gap(px(24.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(32.))
                            // the normal line height for 32px Noto Sans
                            // (34 + 9), where 1.362 would give 43.6
                            .line_height(px(43.))
                            .font_weight(FontWeight::BOLD)
                            // __hero-title: letter-spacing -0.64px
                            .letter_spacing(px(-0.64))
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .text_size(px(theme::HINT_SIZE))
                            .when(!binary.is_empty(), |d| {
                                d.child(
                                    img(format!("images/emulators/{binary}.png"))
                                        .size(px(18.))
                                        .rounded(px(4.))
                                        .object_fit(gpui::ObjectFit::Contain),
                                )
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::MUTED))
                                    .child(detected),
                            )
                            .children(version.filter(|v| !v.is_empty()).map(|v| {
                                div().text_color(hex(theme::SUBTLE)).child(format!("v{v}"))
                            }))
                            .child(dot())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().size(px(6.)).rounded_full().bg(hex(theme::BODY)))
                                    .child(div().text_color(hex(theme::BODY)).child(tw(
                                        "games_found_other",
                                        &[("count", total_files.into())],
                                    ))),
                            ),
                    ),
            )
            .child(
                button("detail-rescan", ButtonTheme::Primary)
                    .glyph_rotated("sync-16", 16., if scanning { spin } else { 0.0 })
                    .label(t("rescan_library"))
                    .disabled(busy || scanning)
                    .on_click(cx.listener(|page, _, _, cx| page.rescan(cx))),
            );
        // the tabs this emulator has
        let memory_cards = target == "ps1" || target == "ps2";
        let emulator_saves = crate::emulation_saves::supports_emulator_saves(&target);
        let mut tabs: Vec<(&'static str, SharedString)> = vec![
            ("emulator", t("tab_emulator")),
            ("rom-folders", t("tab_rom_folders")),
        ];
        if memory_cards {
            tabs.push(("memory-cards", t("tab_memory_card_backups")));
        }
        if emulator_saves {
            tabs.push(("saves", t("tab_saves")));
        }
        tabs.push(("library", t("tab_library")));
        let tab = if (tab == "memory-cards" && !memory_cards) || (tab == "saves" && !emulator_saves)
        {
            "emulator"
        } else {
            tab
        };
        let tab_row = div()
            .relative()
            .flex()
            .gap(px(8.))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(theme::border()),
            )
            .children(tabs.into_iter().map(|(id, label)| {
                let active = tab == id;
                let target = target.clone();
                div()
                    .id(SharedString::from(format!("detail-tab-{id}")))
                    .relative()
                    // __tab: 12px 16px around a 22px line, its 2px border
                    // under it, over the row's 1px rule (margin-bottom -1px)
                    .h(px(48.))
                    .pt(px(12.))
                    .px(px(16.))
                    .flex()
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        let mut changed = false;
                        if let Some(d) = page.emulation.detail.as_mut() {
                            changed = d.tab != id;
                            d.tab = id;
                        }
                        page.emulation.tabs.0.insert(target.clone(), id);
                        if id == "memory-cards" || id == "saves" {
                            crate::emulation_saves::detail_shown(&target, cx);
                        }
                        // the Emulator tab's sections mount again
                        if changed && id == "emulator" {
                            page.probe_emulator_tab(cx);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("detail-tab-label-{id}")))
                            .text_size(px(16.))
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(hex(theme::MUTED))
                            .opacity(if active { 0.8 } else { 0.5 })
                            .transitions(|t| t.opacity(millis(120).with_easing(ease)))
                            .when(!active, |d| d.hover(|s| s.opacity(0.8)))
                            .child(label),
                    )
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(2.))
                                .bg(hex(theme::MUTED)),
                        )
                    })
            }));
        let body = match tab {
            "memory-cards" => {
                crate::emulation_saves::detail_view::memory_cards_tab(&target, window, cx)
            }
            "saves" => crate::emulation_saves::detail_view::saves_tab(&target, window, cx),
            "rom-folders" => self.render_folders_tab(cx),
            "library" => self.render_library_tab(cx),
            _ => self.render_emulator_tab(window, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .child(div().flex().child(back))
            .child(summary)
            // the scan indicator, as a section
            .children(crate::services::classics_scan::indicator(retro, window, cx))
            .child(tab_row)
            .child(body)
            .into_any_element()
    }
}
