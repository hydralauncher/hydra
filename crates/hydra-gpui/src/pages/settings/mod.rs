//! pages/settings: a bordered box (24px in, radius 8, shadow) with the
//! category list (220..320px, dark) and the scrolling panel.

pub(crate) mod account;
mod appearance;
pub(crate) mod compat;
mod debrid;
mod developer;
pub(crate) mod emulation;
pub(crate) mod emulator_detail;
mod emulator_setup;
pub(crate) mod integrations;
mod logic;
mod pr_builds;
pub(crate) mod replacement;
pub(crate) mod screenshots;
mod sources;

use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::Focusable;
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    MouseButton, MouseMoveEvent, ParentElement, Render, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged, text_area};
use hydra_core::big_picture::{
    BigPicturePreferences, DiagnosticsPosition, OnControllerConnect, preference_keys,
};
use hydra_core::download_directories::{self, Prepared};
use serde_json::{Map, Value, json};

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::input_viewport::{area_viewport, input_viewport};
use crate::components::modal::{self, Confirm};
use crate::components::select::{Select, SelectOption};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::services::{achievement_samples, prefs};
use crate::theme::{self, black, ease, hex, white};
use crate::ui_thread;
use logic::pref_bool;

/// The last category's `localStorage` key (the Electron app's)
const SETTINGS_CATEGORY_KEY: &str = "settings-category";

/// .settings__container's border-radius, and the radius inside its 1px border.
const SETTINGS_RADIUS: f32 = 8.0;
const SETTINGS_INNER_RADIUS: f32 = SETTINGS_RADIUS - 1.0;
const TRACKER_LINE_HEIGHT: f32 = 18.0;

/// The categories in order.
fn categories(cx: &gpui::App) -> Vec<(&'static str, SharedString, &'static str)> {
    let mut list = vec![
        ("general", tr("settings.general"), ""),
        ("downloads", tr("settings.downloads"), ""),
        ("download_sources", tr("settings.download_sources"), ""),
        ("notifications", tr("settings.notifications"), ""),
        ("content_gameplay", tr("settings.content_gameplay"), ""),
    ];
    if crate::services::features::enabled("SCREENSHOTS") {
        list.push(("screenshots", tr("settings.screenshots_category"), ""));
    }
    list.push(("big_picture", tr("settings.big_picture"), ""));
    list.push(("integrations", tr("settings.integrations"), ""));
    list.push(("compatibility", tr("settings.compatibility"), ""));
    if app::session(cx).read(cx).signed_in {
        list.push((
            "account_privacy",
            format!("{} & {}", tr("settings.account"), tr("settings.privacy")).into(),
            "",
        ));
    }
    if developer::available(cx) {
        list.push(("developer", tr("settings.developer"), ""));
    }
    list.push(("emulation", tr("settings.emulation"), "classics"));
    list
}

fn category_icon(id: &str) -> &'static str {
    match id {
        "general" => "gear",
        "downloads" => "download",
        "download_sources" => "link",
        "notifications" => "bell",
        "content_gameplay" => "play",
        "screenshots" => "camera",
        "big_picture" => "video",
        "integrations" => "cloud",
        "compatibility" => "wrench",
        "account_privacy" => "shield-check",
        "developer" => "code-16",
        _ => "gamepad-2",
    }
}

fn language_options() -> &'static [SelectOption] {
    static OPTIONS: OnceLock<Vec<SelectOption>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut options: Vec<SelectOption> = hydra_i18n::languages()
            .map(|code| {
                SelectOption::new(
                    code,
                    hydra_i18n::language_name(code).unwrap_or_else(|| code.to_string()),
                )
            })
            .collect();
        options.sort_by(|a, b| a.label.as_ref().cmp(b.label.as_ref()));
        options
    })
}

pub struct SettingsPage {
    category: &'static str,
    scroll: ScrollArea,
    /// `#achievement-souvenirs`: the souvenir toggle scrolls to the middle
    /// once laid out
    reveal_souvenirs: bool,
    souvenirs_toggle: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    language: Select,
    network: Select,
    /// Windows: where the windows draw (`renderingMode`).
    rendering: Select,
    /// `bigPictureOnControllerConnect`
    on_controller_connect: Select,
    diagnostics_position: Select,
    position: Select,
    sound: Select,
    test_game: Select,
    max_speed: Entity<EditableTextState>,
    manual_trackers: Entity<EditableTextState>,
    trackers_url: Entity<EditableTextState>,
    trackers_generation: u64,
    trackers_error: Option<SharedString>,
    volume: u32,
    volume_drag: Option<gpui::Bounds<gpui::Pixels>>,
    volume_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    volume_generation: u64,
    sources: Vec<Value>,
    sources_loaded: bool,
    sources_syncing: bool,
    /// The sources that the running sync is done with.
    sources_synced: HashSet<String>,
    sources_removing: bool,
    sources_poll: Option<gpui::Task<()>>,
    add_source: Option<sources::AddSource>,
    profile_visibility: Select,
    souvenirs_visibility: Select,
    screenshots_visibility: Select,
    comments_policy: Select,
    pending_environment: Option<hydra_core::config::Environment>,
    pr_builds: pr_builds::State,
    blocked: Vec<account::Blocked>,
    debrid: debrid::Forms,
    emulation: emulation::State,
    compat: compat::State,
    shots: screenshots::State,
    scan_settled: u64,
    account_busy: bool,
    unblocking: bool,
    /// General's Appearance cards (the `themes` sublevel, newest first).
    themes: Vec<hydra_theme::store::Theme>,
    /// The last prefs filled into the fields (they refill on open).
    _subs: Vec<gpui::Subscription>,
}

impl gpui::EventEmitter<NavEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let max_speed = text_state(cx);
        let manual_trackers = text_state(cx);
        let trackers_url = text_state(cx);
        let speed_focus = max_speed.read(cx).focus_handle(cx);
        let url_focus = trackers_url.read(cx).focus_handle(cx);
        let mut subs = vec![
            // the speed limit is saved when its field loses focus
            cx.on_focus_out(&speed_focus, window, |page: &mut SettingsPage, _, _, cx| {
                page.commit_max_speed(cx)
            }),
            // debounce(save, 1000) while typing; the URL also saves on blur
            cx.subscribe(
                &manual_trackers,
                |page: &mut SettingsPage, _, _: &TextChanged, cx| page.debounce_trackers(cx),
            ),
            cx.subscribe(
                &trackers_url,
                |page: &mut SettingsPage, _, _: &TextChanged, cx| page.debounce_trackers(cx),
            ),
            cx.on_focus_out(&url_focus, window, |page: &mut SettingsPage, _, _, cx| {
                page.trackers_generation += 1;
                page.save_trackers_from_form(None, cx);
            }),
            cx.observe(&app::session(cx), |_, _, cx| cx.notify()),
            // the Steam card refreshes when the window gets focus
            cx.observe_window_activation(window, |page: &mut SettingsPage, window, cx| {
                if window.is_window_active() && page.category == "integrations" {
                    integrations::on_window_focus(cx);
                }
            }),
        ];
        // a classics scan settled: the open detail reloads its configs and ROMs
        for scan in crate::services::classics_scan::entities(cx) {
            subs.push(cx.observe(&scan, |page: &mut SettingsPage, _, cx| {
                let settled = crate::services::classics_scan::settled(cx);
                if settled != page.scan_settled {
                    page.scan_settled = settled;
                    if page.emulation.detail.is_some() {
                        page.on_scan_settled(cx);
                    } else {
                        page.refresh_emulation(cx);
                    }
                }
                cx.notify();
            }));
        }
        // the integration cards' state (its window and requests update it)
        if let Some(cards) = integrations::entity(cx) {
            subs.push(cx.observe(&cards, |_, _, cx| cx.notify()));
        }
        let mut page = SettingsPage {
            category: "general",
            scroll: ScrollArea::new().with_track_radius(SETTINGS_INNER_RADIUS),
            reveal_souvenirs: false,
            souvenirs_toggle: Default::default(),
            language: Select::default(),
            network: Select::default(),
            rendering: Select::default(),
            on_controller_connect: Select::default(),
            diagnostics_position: Select::default(),
            position: Select::default(),
            sound: Select::default(),
            test_game: Select::default(),
            max_speed,
            manual_trackers,
            trackers_url,
            trackers_generation: 0,
            trackers_error: None,
            volume: 15,
            volume_drag: None,
            volume_bounds: Default::default(),
            volume_generation: 0,
            sources: Vec::new(),
            sources_loaded: false,
            sources_syncing: false,
            sources_synced: HashSet::new(),
            sources_removing: false,
            sources_poll: None,
            add_source: None,
            profile_visibility: Select::default(),
            souvenirs_visibility: Select::default(),
            screenshots_visibility: Select::default(),
            comments_policy: Select::default(),
            pending_environment: None,
            pr_builds: Default::default(),
            blocked: Vec::new(),
            debrid: Default::default(),
            emulation: Default::default(),
            compat: Default::default(),
            shots: Default::default(),
            scan_settled: 0,
            account_busy: false,
            unblocking: false,
            themes: Vec::new(),
            _subs: subs,
        };
        page.fill_fields(cx);
        page.refresh_themes();
        page
    }

    /// The /settings route opened (`?tab=` picks the category).
    /// `?tab=` picks the category; `?urls=` (hydralauncher://install-source)
    /// opens Download sources with the add modal prefilled.
    pub fn open(&mut self, tab: Option<&str>, source_url: Option<&str>, cx: &mut Context<Self>) {
        // `?tab=` (a category id, or an old numeric tab), else the last
        // category (localStorage "settings-category"), else General
        let legacy = |tab: &str| match tab.parse::<u32>().ok()? {
            0 | 3 => Some("general"),
            1 => Some("content_gameplay"),
            2 => Some("downloads"),
            4 => Some("integrations"),
            5 => Some("account_privacy"),
            _ => None,
        };
        let stored = crate::app::storage_get(SETTINGS_CATEGORY_KEY);
        let wanted = tab
            .and_then(|t| legacy(t).or(Some(t)))
            .or(stored.as_deref());
        let available = categories(cx);
        let find = |id: Option<&str>| {
            available
                .iter()
                .find(|(c, _, _)| Some(*c) == id)
                .map(|(c, _, _)| *c)
        };
        // a tab that isn't shown falls back to the stored one, then General
        let category = find(wanted)
            .or_else(|| find(stored.as_deref()))
            .unwrap_or("general");
        self.fill_fields(cx);
        if let Some(url) = source_url.filter(|u| !u.is_empty()) {
            self.select("download_sources", cx);
            self.open_add_source(url, cx);
            return;
        }
        self.emulation_category(category, true);
        self.select(category, cx);
    }

    /// The location's `#fragment`: `#achievement-souvenirs` (the profile's
    /// souvenir settings link) brings the souvenir toggle to the middle of
    /// the page once it's laid out. Its focus() draws nothing (checkboxes
    /// have no visible ring).
    pub fn reveal_hash(&mut self, hash: Option<&str>, cx: &mut Context<Self>) {
        if hash == Some("achievement-souvenirs") && self.category == "content_gameplay" {
            self.reveal_souvenirs = true;
            self.souvenirs_toggle.set(None);
            cx.notify();
        }
    }

    /// The toggle scrolled to the middle, after layout.
    fn reveal_souvenirs_toggle(&mut self, cx: &mut Context<Self>) {
        let Some(bounds) = self.souvenirs_toggle.get() else {
            // laid out this frame: look again on the next one
            let page = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = page.update(cx, |_, cx| cx.notify());
            });
            return;
        };
        self.reveal_souvenirs = false;
        let center = f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.0;
        let middle = self.scroll.viewport_top() + self.scroll.viewport_height() / 2.0;
        let target = self.scroll.offset(Instant::now()) + center - middle;
        self.scroll.scroll_to(target);
        let page = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = page.update(cx, |_, cx| cx.notify());
        });
    }

    pub fn category(&self) -> &'static str {
        self.category
    }

    fn select(&mut self, id: &'static str, cx: &mut Context<Self>) {
        // localStorage "settings-category" follows the current category
        if crate::app::storage_get(SETTINGS_CATEGORY_KEY).as_deref() != Some(id) {
            crate::app::storage_set(SETTINGS_CATEGORY_KEY, id);
        }
        if self.category != id {
            self.category = id;
            self.scroll.reset();
            self.emulation_category(id, false);
            crate::services::analytics::show_in_main(crate::analytics_names::settings_screen(id));
        }
        if id == "general" {
            self.refresh_themes();
        }
        if id == "screenshots" {
            self.shots_refresh_status(cx);
        }
        if id == "download_sources" {
            self.refresh_sources(cx);
        } else {
            self.sources_poll = None;
        }
        if id == "account_privacy" {
            self.fetch_blocked(cx);
        }
        if id == "developer" {
            self.load_pr_builds(cx);
        }
        if id == "emulation" {
            self.refresh_emulation(cx);
        }
        if id == "integrations" {
            integrations::refresh(cx);
        }
        cx.notify();
    }

    /// The text fields and the volume from the stored preferences.
    fn fill_fields(&mut self, cx: &mut Context<Self>) {
        let p = prefs::get();
        let megabytes = prefs::flag(&p, "showDownloadSpeedInMegabytes");
        let limit = p
            .get("maxDownloadSpeedBytesPerSecond")
            .and_then(Value::as_f64)
            .filter(|v| *v > 0.0)
            .map(|b| logic::format_limit(b, megabytes))
            .unwrap_or_default();
        self.max_speed.update(cx, |t, cx| t.emplace(&limit, cx));
        let manual = p
            .get("globalTrackers")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        self.manual_trackers
            .update(cx, |t, cx| t.emplace(&manual, cx));
        let url = p
            .get("globalTrackersUrl")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        self.trackers_url.update(cx, |t, cx| t.emplace(&url, cx));
        self.trackers_generation += 1;
        self.trackers_error = None;
        self.volume = (p
            .get("achievementSoundVolume")
            .and_then(Value::as_f64)
            .unwrap_or(0.15)
            * 100.0)
            .round()
            .clamp(0.0, 100.0) as u32;
    }

    fn set_pref(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        prefs::update(Map::from_iter([(key.to_string(), value)]), cx);
        cx.notify();
    }

    /// The user's allowLeaderboardNotifications, on when unset.
    fn leaderboard_notifications() -> bool {
        app::user_details()
            .and_then(|u| {
                u.get("allowLeaderboardNotifications")
                    .and_then(Value::as_bool)
            })
            .unwrap_or(true)
    }

    /// PATCH /profile (the value moves once the API agrees).
    fn toggle_leaderboard_notifications(&mut self, cx: &mut Context<Self>) {
        let next = !Self::leaderboard_notifications();
        let api = app::api();
        ui_thread::spawn(
            "leaderboard-notifications",
            move || {
                api.patch(
                    "/profile",
                    &json!({ "allowLeaderboardNotifications": next }),
                    hydra_core::api::Options::default(),
                )
            },
            move |result, cx| match result {
                Ok(_) => app::patch_user_details(
                    &Map::from_iter([("allowLeaderboardNotifications".to_string(), json!(next))]),
                    cx,
                ),
                Err(error) => log::error!(
                    target: "renderer",
                    "Failed to update leaderboard notifications: {error}"
                ),
            },
        );
        cx.notify();
    }

    fn toggle(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if key == "allowLeaderboardNotifications" {
            self.toggle_leaderboard_notifications(cx);
            return;
        }
        let p = prefs::get();
        // the speed unit changed: the typed limit is read in the old unit and
        // shown in the new one (the stored bytes don't change)
        if key == "showDownloadSpeedInMegabytes" {
            let was = prefs::flag(&p, key);
            let text = self.max_speed.read(cx).as_str().to_string();
            let shown = match logic::parse_limit(&text, was) {
                Ok(Some(bytes)) if bytes > 0 => logic::format_limit(bytes as f64, !was),
                _ => String::new(),
            };
            self.max_speed.update(cx, |t, cx| t.emplace(&shown, cx));
        }
        if key == "leaderboardSlamEnabled" && !Self::leaderboard_notifications() {
            return;
        }
        // achievement souvenirs: Wayland asks first
        if key == "enableAchievementSouvenirs"
            && !pref_bool(&p, key)
            && cfg!(target_os = "linux")
            && std::env::var_os("WAYLAND_DISPLAY").is_some()
        {
            let weak = cx.entity().downgrade();
            modal::confirm(
                Confirm::new(
                    tr("settings.wayland_souvenirs_warning_title"),
                    tr("settings.wayland_souvenirs_warning_description"),
                    tr("settings.wayland_souvenirs_warning_confirm"),
                    tr("settings.wayland_souvenirs_warning_cancel"),
                    false,
                    move |_, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.set_pref("enableAchievementSouvenirs", json!(true), cx)
                        });
                    },
                )
                // a click outside doesn't close it
                .pinned_with_cancel(|_, _| {}),
                cx,
            );
            return;
        }
        if key == "appendGlobalTrackers" || key == "appendGlobalTrackersUrl" {
            // the tracker toggles save right away
            self.trackers_generation += 1;
            let mut append_manual = prefs::flag(&p, "appendGlobalTrackers");
            let mut append_url = prefs::flag(&p, "appendGlobalTrackersUrl");
            if key == "appendGlobalTrackers" {
                append_manual = !append_manual;
            } else {
                append_url = !append_url;
            }
            self.save_trackers_from_form(Some((append_manual, append_url)), cx);
            return;
        }
        if key == "startMinimized" && !prefs::flag(&p, "runAtStartup") {
            return;
        }
        let value = !pref_bool(&p, key);
        self.set_pref(key, json!(value), cx);
        if key == "runAtStartup" || key == "startMinimized" {
            // launch at startup, with the toggled form values
            let p = prefs::get();
            crate::services::autolaunch::apply(
                prefs::flag(&p, "runAtStartup"),
                prefs::flag(&p, "startMinimized"),
            );
        }
        // the achievement notification window follows the preference
        if key == "achievementNotificationsEnabled" {
            crate::notices::dispose(cx);
        }
    }

    fn change_downloads_path(&mut self, cx: &mut Context<Self>) {
        let p = prefs::get();
        let fallback = prefs::default_downloads_path();
        let current = p
            .get("downloadsPath")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map_or(fallback.clone(), str::to_string);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-downloads-path",
            move || {
                // HYDRA_DEV_PICK_FOLDERS answers the dialog in scripted runs
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                    return Some(std::path::PathBuf::from(path));
                }
                crate::services::file_dialog::FileDialog::new()
                    .set_directory(&current)
                    .pick_folder()
            },
            move |picked, cx| {
                let Some(picked) = picked else { return };
                if fallback.is_empty() {
                    return;
                }
                let p = prefs::get();
                match download_directories::prepare_default_path_sync(
                    &p,
                    &picked.to_string_lossy(),
                    &fallback,
                ) {
                    Prepared::Noop => {}
                    Prepared::Set { preferences, .. } => {
                        prefs::update(preferences, cx);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    }
                    Prepared::ReplaceRequired {
                        next_path,
                        replaceable,
                        recommended,
                    } => {
                        // every saved slot is used: the replacement modal
                        replacement::open(
                            &next_path,
                            &replaceable,
                            &recommended,
                            move |cx| {
                                let _ = weak.update(cx, |_, cx| cx.notify());
                            },
                            cx,
                        );
                    }
                }
            },
        );
    }

    /// Saves the speed limit field's value (it lost focus).
    fn commit_max_speed(&mut self, cx: &mut Context<Self>) {
        let p = prefs::get();
        let megabytes = prefs::flag(&p, "showDownloadSpeedInMegabytes");
        let text = self.max_speed.read(cx).as_str().to_string();
        let bytes = logic::parse_limit(&text, megabytes).unwrap_or(None);
        prefs::update(
            Map::from_iter([(
                "maxDownloadSpeedBytesPerSecond".to_string(),
                bytes.map_or(Value::Null, |b| json!(b)),
            )]),
            cx,
        );
        let shown = bytes
            .map(|b| logic::format_limit(b as f64, megabytes))
            .unwrap_or_default();
        self.max_speed.update(cx, |t, cx| {
            if t.as_str() != shown {
                t.emplace(&shown, cx)
            }
        });
        cx.notify();
    }

    fn debounce_trackers(&mut self, cx: &mut Context<Self>) {
        self.trackers_generation += 1;
        let generation = self.trackers_generation;
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1000))
                .await;
            let _ = page.update(cx, |page, cx| {
                if page.trackers_generation == generation {
                    page.save_trackers_from_form(None, cx);
                }
            });
        })
        .detach();
    }

    /// Saves the global trackers from the form's values (and the toggles'
    /// new state).
    fn save_trackers_from_form(&mut self, toggles: Option<(bool, bool)>, cx: &mut Context<Self>) {
        let p = prefs::get();
        let (append_manual, append_url) = toggles.unwrap_or((
            prefs::flag(&p, "appendGlobalTrackers"),
            prefs::flag(&p, "appendGlobalTrackersUrl"),
        ));
        let manual = self.manual_trackers.read(cx).as_str().to_string();
        let url = self.trackers_url.read(cx).as_str().to_string();
        let db = app::db();
        let mut stored = p.clone();
        let previous_url = stored
            .get("globalTrackersUrl")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let trimmed = url.trim().to_string();
        let valid: Vec<Value> = logic::parse_trackers(&manual)
            .into_iter()
            .filter(|t| logic::valid_tracker(t))
            .map(Value::from)
            .collect();
        stored.insert("globalTrackers".into(), Value::Array(valid));
        stored.insert("appendGlobalTrackers".into(), json!(append_manual));
        stored.insert("globalTrackersUrl".into(), json!(trimmed));
        stored.insert("appendGlobalTrackersUrl".into(), json!(append_url));
        if db.put(hydra_db::keys::USER_PREFERENCES, &stored).is_err() {
            self.trackers_error = Some(tr("settings.global_trackers_save_error"));
            cx.notify();
            return;
        }
        self.trackers_error = None;
        if !append_url || trimmed.is_empty() || trimmed != previous_url {
            let _ = db.delete(hydra_db::keys::GLOBAL_TRACKERS_URL_CACHE);
        }
        cx.notify();
    }

    fn set_volume_from(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some(b) = self.volume_bounds.get() else {
            return;
        };
        let (left, width) = (f32::from(b.origin.x), f32::from(b.size.width));
        let next =
            (((x - left - 9.0) / (width - 18.0).max(1.0)).clamp(0.0, 1.0) * 100.0).round() as u32;
        if next == self.volume {
            return;
        }
        self.volume = next;
        // 300ms debounce, stored as 0..1
        self.volume_generation += 1;
        let generation = self.volume_generation;
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = page.update(cx, |page, cx| {
                if page.volume_generation == generation {
                    prefs::update(
                        Map::from_iter([(
                            "achievementSoundVolume".to_string(),
                            json!(page.volume as f64 / 100.0),
                        )]),
                        cx,
                    );
                }
            });
        })
        .detach();
        cx.notify();
    }
}

// ---- pieces ---------------------------------------------------------------

/// `.settings-context-panel__group > h3`
fn group_title(text: SharedString) -> gpui::Div {
    div()
        .h(px(22.))
        .flex()
        .items_center()
        .text_size(px(16.38))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::BODY))
        .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H3))
        .map(|d| {
            let slot = crate::custom_theme::slot::SETTINGS_GROUP_TITLE;
            let d = crate::custom_theme::apply::text(d, slot);
            crate::custom_theme::apply::boxed(d, slot, crate::custom_theme::apply::BoxProps::INNER)
        })
        .child(text)
}

/// `div.settings-context-panel__group`: a column whose children are the
/// group's rows. Under a theme each child sits in a row box
/// (`.settings-context-panel__group > *`), the first one after the title
/// (`h3 + *`) with its own slot, so themes that pad and divide the rows
/// instead of the group lay out as intended.
pub(crate) struct Group {
    div: gpui::Div,
    rows: usize,
}

impl Group {
    fn row(&mut self, child: gpui::AnyElement) -> gpui::AnyElement {
        use crate::custom_theme::{apply, slot};
        let Some(active) = crate::custom_theme::current() else {
            return child;
        };
        let slot = if self.rows == 0 {
            slot::SETTINGS_GROUP_ROW_FIRST
        } else {
            slot::SETTINGS_GROUP_ROW
        };
        self.rows += 1;
        if active
            .styles
            .get(slot, hydra_theme::State::Normal)
            .is_none()
        {
            return child;
        }
        let d = div().flex().flex_col().justify_center();
        let d = apply::surface(d, slot, 0.);
        apply::boxed(d, slot, apply::BoxProps::INNER_HEIGHT)
            .child(child)
            .into_any_element()
    }
}

impl gpui::ParentElement for Group {
    fn extend(&mut self, elements: impl IntoIterator<Item = gpui::AnyElement>) {
        let rows: Vec<_> = elements.into_iter().map(|e| self.row(e)).collect();
        self.div.extend(rows);
    }
}

impl gpui::Styled for Group {
    fn style(&mut self) -> &mut gpui::StyleRefinement {
        self.div.style()
    }
}

impl IntoElement for Group {
    type Element = gpui::Div;

    fn into_element(self) -> gpui::Div {
        self.div
    }
}

/// `div.settings-context-panel__group`: a theme's look and padding (call
/// before its children).
fn group_box(d: gpui::Div) -> gpui::Div {
    let slot = crate::custom_theme::slot::SETTINGS_GROUP;
    let d = crate::custom_theme::apply::surface(d, slot, 0.);
    crate::custom_theme::apply::boxed(d, slot, crate::custom_theme::apply::BoxProps::INNER)
}

/// `.settings-context-panel__group > .checkbox-field`: a theme's direction
/// and alignment for a group's checkbox row (Windows-style rows put the box
/// at the end).
pub(crate) fn group_checkbox<E: gpui::Styled>(el: E) -> E {
    crate::custom_theme::apply::flex_layout(el, crate::custom_theme::slot::SETTINGS_GROUP_CHECKBOX)
}

fn group(title: SharedString) -> Group {
    Group {
        div: div()
            .pt(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .map(group_box)
            .child(group_title(title)),
        rows: 0,
    }
}

/// A field with a hint under it (`.text-field-container` / a select with a
/// `<small>`): label, control (`width` when it has a natural one) and hint
/// in a column, or under a theme's two-column row the label and hint on the
/// left and the control on the right.
fn hinted_field(
    label: SharedString,
    control: AnyElement,
    hint: gpui::Div,
    width: Option<f32>,
) -> gpui::Div {
    let field = crate::custom_theme::slot::SETTINGS_GROUP_FIELD;
    if let (Some(hydra_theme::GridColumns::Count(2)), _, column_gap) =
        crate::custom_theme::apply::grid(field)
    {
        return div()
            .flex()
            .items_center()
            .gap(px(column_gap.unwrap_or(16.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_color(hex(theme::BODY)).child(label))
                    .child(hint),
            )
            .child(div().w(px(320.)).flex_none().child(control));
    }
    div()
        .when(width.is_some(), |d| d.py(px(16.)))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().text_color(hex(theme::BODY)).child(label))
        .child(match width {
            Some(w) => div().w(px(w)).child(control).into_any_element(),
            None => control,
        })
        .child(hint)
}

fn labeled(label: SharedString, child: impl IntoElement) -> gpui::Div {
    labeled_with(label, child, None)
}

/// [`labeled`] over a text field: the `<label>` of `.text-field-container`.
fn field_labeled(label: SharedString, child: impl IntoElement) -> gpui::Div {
    labeled_with(
        label,
        child,
        Some(crate::custom_theme::slot::TEXT_FIELD_LABEL),
    )
}

fn labeled_with(
    label: SharedString,
    child: impl IntoElement,
    slot: Option<&'static str>,
) -> gpui::Div {
    // a theme's two-column field row (`.settings-context-panel__group >
    // .select-field__container { display: grid; grid-template-columns:
    // 1fr 380px }`): the label on the left, the control on the right
    let field = crate::custom_theme::slot::SETTINGS_GROUP_FIELD;
    if let (Some(hydra_theme::GridColumns::Count(2)), _, column_gap) =
        crate::custom_theme::apply::grid(field)
    {
        return div()
            .flex()
            .items_center()
            .gap(px(column_gap.unwrap_or(16.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(hex(theme::BODY))
                    .when_some(slot, crate::custom_theme::apply::text)
                    .child(label),
            )
            .child(div().w(px(320.)).flex_none().child(child));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .h(px(19.))
                .flex()
                .items_center()
                .text_color(hex(theme::BODY))
                .when_some(slot, crate::custom_theme::apply::text)
                .child(label),
        )
        .child(child)
}

/// A read-only path in a field's look.
fn path_box(text: String) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .h(px(40.))
        .px(px(9.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(theme::BUTTON_SIZE))
        .text_color(hex(0xdadbe1))
        .child(text)
}

impl SettingsPage {
    fn check(
        &self,
        key: &'static str,
        label: SharedString,
        checked: bool,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        checkbox(
            SharedString::from(format!("check-{key}")),
            checked,
            label,
            !enabled,
        )
        .when(enabled, |d| {
            d.on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| page.toggle(key, cx)))
        })
        .map(group_checkbox)
        .into_any_element()
    }

    /// A checkbox with the label and a .6 hint under it.
    fn hinted(
        &self,
        key: &'static str,
        label: SharedString,
        hint: SharedString,
        checked: bool,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(SharedString::from(format!("hinted-{key}")))
            .flex()
            .items_start()
            .gap(px(8.))
            .map(group_checkbox)
            .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
            .when(enabled, |d| {
                d.cursor_pointer().on_click(
                    cx.listener(move |page: &mut SettingsPage, _, _, cx| page.toggle(key, cx)),
                )
            })
            .child(checkbox(
                SharedString::from(format!("hinted-box-{key}")),
                checked,
                "",
                false,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    // a long hint wraps
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .min_h(px(21.))
                            .text_color(hex(theme::BODY))
                            .child(label),
                    )
                    .child(
                        div()
                            .min_h(px(19.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(theme::with_alpha(hex(theme::BODY), 0.6))
                            .child(hint),
                    ),
            )
            .into_any_element()
    }

    fn general(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = prefs::get();
        let downloads_path = p
            .get("downloadsPath")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(prefs::default_downloads_path);
        let language = logic::resolve_language(p.get("language").and_then(Value::as_str));
        // the languages, ordered by native name
        let options = language_options();
        let language_select = self.language.render_with(
            "settings-language",
            options,
            &language,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.language,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref("language", json!(value.to_string()), cx)
            },
        );
        let run_at_startup_shown = std::env::var_os("PORTABLE_EXECUTABLE_FILE").is_none();
        let run_at_startup = prefs::flag(&p, "runAtStartup");
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                group(tr("settings.app_basics"))
                    .child(field_labeled(
                        tr("settings.downloads_path"),
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(path_box(downloads_path))
                            .child(
                                button("settings-change-path", ButtonTheme::Outline)
                                    .label(tr("settings.change"))
                                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                        page.change_downloads_path(cx)
                                    })),
                            ),
                    ))
                    .child(labeled(
                        tr("settings.language"),
                        div().flex().child(language_select),
                    )),
            )
            .child(
                group(tr("settings.startup_behavior"))
                    .child(self.check(
                        "preferQuitInsteadOfHiding",
                        tr("settings.quit_app_instead_hiding"),
                        prefs::flag(&p, "preferQuitInsteadOfHiding"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "hideToTrayOnGameStart",
                        tr("settings.hide_to_tray_on_game_start"),
                        prefs::flag(&p, "hideToTrayOnGameStart"),
                        true,
                        cx,
                    ))
                    .when(run_at_startup_shown, |d| {
                        d.child(self.check(
                            "runAtStartup",
                            tr("settings.launch_with_system"),
                            run_at_startup,
                            true,
                            cx,
                        ))
                        .child(self.check(
                            "startMinimized",
                            tr("settings.launch_minimized"),
                            run_at_startup && prefs::flag(&p, "startMinimized"),
                            run_at_startup,
                            cx,
                        ))
                    })
                    .child(self.check(
                        "launchToLibraryPage",
                        tr("settings.launch_hydra_in_library_page"),
                        prefs::flag(&p, "launchToLibraryPage"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "openFriendsWindowOnStartup",
                        tr("settings.open_friends_window_on_startup"),
                        prefs::flag(&p, "openFriendsWindowOnStartup"),
                        true,
                        cx,
                    ))
                    .when(crate::services::analytics::available(), |d| {
                        d.child(self.hinted(
                            crate::services::analytics::PREF,
                            tr("settings.usage_analytics"),
                            tr("settings.usage_analytics_description"),
                            pref_bool(&p, crate::services::analytics::PREF),
                            true,
                            cx,
                        ))
                    }),
            )
            .when(cfg!(target_os = "linux"), |d| {
                d.child(
                    // no enableAutoInstall: the AppImage always installs
                    // updates (they aren't optional)
                    group(tr("settings.behavior"))
                        // settings-general__hinted-label: the hint on its own
                        // small line at .6
                        .child(self.hinted(
                            "useNativeWindowDecorations",
                            tr("settings.use_native_window_decorations"),
                            tr("settings.use_native_window_decorations_hint"),
                            prefs::flag(&p, "useNativeWindowDecorations"),
                            true,
                            cx,
                        )),
                )
            })
            .when(cfg!(windows), |d| d.child(self.graphics(&p, window, cx)))
            .child(group(tr("settings.appearance")).child(self.appearance(cx)))
            .child(
                group(tr("settings.updates"))
                    .child(self.hinted(
                        crate::services::app_update::EARLY_ACCESS_PREF,
                        tr("settings.update_early_access"),
                        tr("settings.update_early_access_hint"),
                        prefs::flag(&p, crate::services::app_update::EARLY_ACCESS_PREF),
                        true,
                        cx,
                    ))
                    // stored as its opposite, so the reports are on by default
                    .child(self.hinted(
                        crate::services::app_update::REPORTS_OFF_PREF,
                        tr("settings.update_reports"),
                        tr("settings.update_reports_hint"),
                        !prefs::flag(&p, crate::services::app_update::REPORTS_OFF_PREF),
                        true,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn big_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let preferences = BigPicturePreferences::from_preferences(Some(&prefs::get()));
        let controllers = crate::controllers::settings();
        let choices = OnControllerConnect::ALL.map(|choice| {
            SelectOption::new(
                choice.as_str(),
                tr(&format!(
                    "settings.on_controller_connect_{}",
                    choice.as_str()
                )),
            )
        });
        let on_connect = self.on_controller_connect.render_with(
            "settings-on-controller-connect",
            &choices,
            controllers.on_connect.as_str(),
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.on_controller_connect,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref(
                    preference_keys::ON_CONTROLLER_CONNECT,
                    json!(value.to_string()),
                    cx,
                )
            },
        );
        let positions = DiagnosticsPosition::ALL.map(|position| {
            SelectOption::new(
                position.as_str(),
                tr(&format!(
                    "big_picture.settings_diagnostics_position_{}",
                    position.as_str().replace('-', "_")
                )),
            )
        });
        let diagnostics_position = self.diagnostics_position.render_with(
            "settings-big-picture-diagnostics-position",
            &positions,
            preferences.diagnostics_position.as_str(),
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                disabled: !preferences.diagnostics_enabled,
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.diagnostics_position,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref(
                    preference_keys::DIAGNOSTICS_POSITION,
                    json!(value.to_string()),
                    cx,
                )
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                group(tr("big_picture.settings_startup_section_title"))
                    .child(self.check(
                        preference_keys::LAUNCH_IN_BIG_PICTURE,
                        tr("settings.launch_hydra_in_big_picture"),
                        preferences.launch_in_big_picture,
                        true,
                        cx,
                    ))
                    .child(self.check(
                        preference_keys::LAUNCH_TO_LIBRARY_PAGE,
                        tr("settings.launch_big_picture_in_library_page"),
                        preferences.launch_to_library_page,
                        true,
                        cx,
                    )),
            )
            .child(
                group(tr("big_picture.settings_controller_section_title"))
                    .child(self.hinted(
                        preference_keys::GUIDE_BUTTON,
                        tr("settings.guide_button_opens_big_picture"),
                        tr(&format!(
                            "settings.guide_button_opens_big_picture_hint_{}",
                            crate::controllers::guide_hint()
                        )),
                        controllers.guide,
                        true,
                        cx,
                    ))
                    .child(labeled(
                        tr("settings.on_controller_connect"),
                        div().flex().child(on_connect),
                    )),
            )
            .child(
                group(tr("big_picture.settings_audio_section_title")).child(self.check(
                    preference_keys::SOUNDS_ENABLED,
                    tr("big_picture.settings_enable_big_picture_sounds"),
                    preferences.sounds_enabled,
                    true,
                    cx,
                )),
            )
            .child(
                group(tr("big_picture.settings_input_section_title")).child(self.check(
                    preference_keys::VIRTUAL_KEYBOARD_ENABLED,
                    tr("big_picture.settings_enable_virtual_keyboard"),
                    preferences.virtual_keyboard_enabled,
                    true,
                    cx,
                )),
            )
            .child(
                group(tr("big_picture.settings_diagnostics_section_title"))
                    .child(self.check(
                        preference_keys::DIAGNOSTICS_ENABLED,
                        tr("big_picture.settings_enable_diagnostics"),
                        preferences.diagnostics_enabled,
                        true,
                        cx,
                    ))
                    .child(labeled(
                        tr("big_picture.settings_diagnostics_position"),
                        div().flex().child(diagnostics_position),
                    )),
            )
            .into_any_element()
    }

    /// Windows: where the windows draw. Automatic is the GPU, except an AMD
    /// GPU on AMD's legacy driver (then the CPU, and the hint says so).
    fn graphics(
        &mut self,
        p: &Map<String, Value>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Group {
        use crate::services::rendering;
        let options = [
            SelectOption::new(rendering::AUTO, tr("settings.rendering_auto")),
            SelectOption::new(rendering::GPU, tr("settings.rendering_gpu")),
            SelectOption::new(rendering::SOFTWARE, tr("settings.rendering_software")),
        ];
        let mode = rendering::mode(p.get(rendering::PREF));
        let select = self.rendering.render_with(
            "settings-rendering",
            &options,
            mode,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.rendering,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref(rendering::PREF, json!(value.to_string()), cx)
            },
        );
        let skipped = (mode == rendering::AUTO)
            .then(rendering::skipped_legacy_gpu)
            .flatten();
        // the checkbox hints' look (Updates, below)
        let hint = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(theme::with_alpha(hex(theme::BODY), 0.6))
            .when_some(skipped, |d, gpu| {
                d.child(tr_with(
                    "settings.rendering_legacy_gpu",
                    &[("gpu", gpu.into())],
                ))
            })
            .child(tr("settings.rendering_hint"));
        // the select at its own width, as Language's
        group(tr("settings.graphics")).child(hinted_field(
            tr("settings.rendering"),
            div().flex().child(select).into_any_element(),
            hint,
            None,
        ))
    }

    fn downloads(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = prefs::get();
        let megabytes = prefs::flag(&p, "showDownloadSpeedInMegabytes");
        let unit = if megabytes { "MB/s" } else { "Mbps" };
        let hint_unit = if megabytes {
            tr("settings.max_download_speed_unit_megabytes")
        } else {
            tr("settings.max_download_speed_unit_megabits")
        };
        let selected = p
            .get("torrentNetworkInterface")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let mut options = vec![SelectOption::new(
            "",
            tr("settings.network_interface_default"),
        )];
        for (name, addresses) in logic::network_interfaces() {
            let label = match addresses.iter().find(|a| !a.contains(':')) {
                Some(ipv4) => format!("{name} ({ipv4})"),
                None => name.clone(),
            };
            options.push(SelectOption::new(name, label));
        }
        if !selected.is_empty() && !options.iter().any(|o| o.value.as_ref() == selected) {
            let label = format!(
                "{selected} ({})",
                tr("settings.network_interface_unavailable")
            );
            options.push(SelectOption::new(selected.clone(), label));
        }
        let longest = options
            .iter()
            .map(|o| o.label.chars().count())
            .max()
            .unwrap_or(0);
        let network_select = self.network.render_with(
            "settings-network",
            &options,
            &selected,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.network,
            |page: &mut SettingsPage, value, _, cx| {
                // the network interface applies from the preference change
                page.set_pref("torrentNetworkInterface", json!(value.to_string()), cx)
            },
        );
        let append_manual = prefs::flag(&p, "appendGlobalTrackers");
        let append_url = prefs::flag(&p, "appendGlobalTrackersUrl");
        // "SF Mono", "Fira Code", "Cascadia Code", monospace
        let mono_font = theme::monospace_stack(&["SF Mono", "Fira Code", "Cascadia Code"], cx);
        let mono = |state: &Entity<EditableTextState>,
                    id: &'static str,
                    placeholder: SharedString,
                    multi: bool,
                    enabled: bool| {
            let input_id = SharedString::from(format!("{id}-input"));
            let input = if multi {
                text_area(input_id)
            } else {
                gpui_elements::editable_text::text_input(input_id)
            }
            .state(state.downgrade())
            // disabled while its toggle is off: no edits
            .accepts_input(enabled)
            .placeholder(placeholder)
            .placeholder_color(white(0.4))
            .caret_color(theme::hsla(hex(0xdadbe1)))
            .caret_w(px(1.))
            .size_full()
            .font_family(mono_font.clone())
            .text_size(px(theme::SMALL_SIZE))
            .line_height(px(TRACKER_LINE_HEIGHT))
            .text_color(hex(0xdadbe1));
            let input = if multi {
                area_viewport(input, state).scrollbar_margin(px(13.), px(12.))
            } else {
                input_viewport(input, state)
            };
            div()
                .id(id)
                .relative()
                .w_full()
                // The editor scrolls; clipping also protects the rounded frame.
                .overflow_hidden()
                .h(px(if multi {
                    5. * TRACKER_LINE_HEIGHT + 26.
                } else {
                    TRACKER_LINE_HEIGHT + 26.
                }))
                .px(px(13.))
                .py(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .focus(|s| s.border_color(hex(0xdadbe1)))
                .bg(hex(theme::DARK_BACKGROUND))
                .when(!enabled, |d| d.opacity(0.5))
                .child(input)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                group(tr("settings.download_behavior"))
                    .child(hinted_field(
                        tr_with("settings.max_download_speed", &[("unit", unit.into())]),
                        text_field(
                            "settings-max-speed",
                            &self.max_speed,
                            tr("settings.max_download_speed_unlimited"),
                            FieldTheme::Primary,
                        )
                        .into_any_element(),
                        div()
                            .text_size(px(11.67))
                            .text_color(hex(theme::BODY))
                            .child(tr_with(
                                "settings.max_download_speed_hint",
                                &[("unit", hint_unit.as_ref().into())],
                            )),
                        None,
                    ))
                    .child(hinted_field(
                        tr("settings.network_interface"),
                        network_select.into_any_element(),
                        div()
                            .text_size(px(13.))
                            .text_color(hex(theme::MUTED))
                            .child(tr("settings.network_interface_hint")),
                        Some((longest as f32 * 7.6 + 54.0).max(180.0)),
                    ))
                    .child(self.check(
                        "seedAfterDownloadComplete",
                        tr("settings.seed_after_download_complete"),
                        pref_bool(&p, "seedAfterDownloadComplete"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "extractFilesByDefault",
                        tr("settings.extract_files_by_default"),
                        pref_bool(&p, "extractFilesByDefault"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "showDownloadSpeedInMegabytes",
                        tr("settings.show_download_speed_in_megabytes"),
                        megabytes,
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "deleteArchiveFilesAfterExtractionByDefault",
                        tr("settings.delete_archive_files_after_extraction"),
                        pref_bool(&p, "deleteArchiveFilesAfterExtractionByDefault"),
                        true,
                        cx,
                    ))
                    .when(cfg!(any(windows, target_os = "linux")), |d| {
                        d.child(self.check(
                            "createStartMenuShortcut",
                            tr("settings.create_shortcuts_on_download"),
                            pref_bool(&p, "createStartMenuShortcut"),
                            true,
                            cx,
                        ))
                    }),
            )
            .child(
                group(tr("settings.global_trackers")).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(tr("settings.global_trackers_description")),
                        )
                        .children(self.trackers_error.clone().map(|e| {
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::ERROR))
                                .child(e)
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(self.check(
                                    "appendGlobalTrackers",
                                    tr("settings.global_trackers_append_manual"),
                                    append_manual,
                                    true,
                                    cx,
                                ))
                                .child(mono(
                                    &self.manual_trackers,
                                    "settings-manual-trackers",
                                    tr("settings.global_trackers_manual_placeholder"),
                                    true,
                                    append_manual,
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(self.check(
                                    "appendGlobalTrackersUrl",
                                    tr("settings.global_trackers_append_url"),
                                    append_url,
                                    true,
                                    cx,
                                ))
                                .child(mono(
                                    &self.trackers_url,
                                    "settings-trackers-url",
                                    tr("settings.global_trackers_url_placeholder"),
                                    false,
                                    append_url,
                                )),
                        ),
                ),
            )
            .into_any_element()
    }

    fn notifications(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = prefs::get();
        let show_leaderboard = app::session(cx).read(cx).signed_in
            && crate::services::features::enabled("GLOBAL_LEADERBOARDS");
        let leaderboard = Self::leaderboard_notifications();
        let achievements = pref_bool(&p, "achievementNotificationsEnabled");
        let position = p
            .get("achievementCustomNotificationPosition")
            .and_then(Value::as_str)
            .unwrap_or("top-left")
            .to_string();
        let options: Vec<SelectOption> = [
            "top-left",
            "top-center",
            "top-right",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ]
        .iter()
        .map(|v| SelectOption::new(*v, tr(&format!("settings.{v}"))))
        .collect();
        let position_select = self.position.render_with(
            "settings-position",
            &options,
            &position,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.position,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref(
                    "achievementCustomNotificationPosition",
                    json!(value.to_string()),
                    cx,
                );
                crate::notices::dispose(cx)
            },
        );
        let sound = match p.get("notificationSoundSet").and_then(Value::as_str) {
            Some(set @ ("bronze" | "harp")) => set.to_string(),
            _ => "glass".to_string(),
        };
        let sounds: Vec<SelectOption> = ["glass", "bronze", "harp"]
            .iter()
            .map(|v| SelectOption::new(*v, tr(&format!("settings.notification_sound_{v}"))))
            .collect();
        let sound_select = self.sound.render_with(
            "settings-notification-sound",
            &sounds,
            &sound,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut SettingsPage| &mut page.sound,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref("notificationSoundSet", json!(value.to_string()), cx);
                crate::notices::dispose(cx);
                crate::notices::sound::preview(&value);
            },
        );
        let games = achievement_samples::games();
        let test_game = achievement_samples::chosen(&games);
        let test_games: Vec<SelectOption> = std::iter::once(SelectOption::new(
            "",
            tr("settings.test_notification_sample"),
        ))
        .chain(
            games
                .into_iter()
                .map(|(key, title)| SelectOption::new(key, title)),
        )
        .collect();
        let test_select = self.test_game.render_with(
            "settings-notification-test-game",
            &test_games,
            &test_game,
            false,
            Default::default(),
            window,
            cx,
            |page: &mut SettingsPage| &mut page.test_game,
            |page: &mut SettingsPage, value, _, cx| {
                page.set_pref(
                    achievement_samples::GAME_PREFERENCE,
                    json!(value.to_string()),
                    cx,
                );
            },
        );
        let fraction = self.volume as f32 / 100.0;
        let volume_bounds = self.volume_bounds.clone();
        // the thumb grows 1.1 under the pointer, 1.05 pressed, and its
        // shadow turns to a white glow (0.2s ease)
        let (scale, grow_state) = crate::components::grow::grow(
            "volume-thumb-grow",
            crate::components::grow::GrowSpec {
                hover: 1.1,
                press: 1.05,
                ms: 200.0,
                easing: theme::ease,
            },
            true,
            window,
            cx,
        );
        let hot = crate::components::grow::hover_mix(&grow_state, cx);
        let lerp = |a: f32, b: f32| a + (b - a) * hot;
        let thumb_shadow = gpui::BoxShadow::new(
            px(0.),
            px(2.),
            theme::rgba8(
                (255.0 * hot).round() as u8,
                (255.0 * hot).round() as u8,
                (255.0 * hot).round() as u8,
                lerp(0.3, 0.4),
            ),
        )
        .blur_radius(px(lerp(4.0, 6.0)));
        let slider = div()
            .id("volume-slider")
            .relative()
            .flex_1()
            .h(px(18.))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |page: &mut SettingsPage, ev: &gpui::MouseDownEvent, _, cx| {
                        page.volume_drag = page.volume_bounds.get();
                        page.set_volume_from(f32::from(ev.position.x), cx);
                    },
                ),
            )
            .child(
                canvas(move |b, _, _| volume_bounds.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(6.))
                    .h(px(6.))
                    .rounded(px(3.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(fraction))
                            .bg(hex(theme::MUTED)),
                    ),
            )
            .child(
                div()
                    .id("volume-thumb")
                    .absolute()
                    .top_0()
                    .left(gpui::relative(fraction))
                    .ml(px(-18. * fraction))
                    .size(px(18.))
                    .map(|d| crate::components::grow::scaled(d, scale))
                    .rounded_full()
                    .bg(hex(theme::MUTED))
                    .border_2()
                    .border_color(hex(theme::BACKGROUND))
                    .shadow(vec![thumb_shadow]),
            );
        let slider = crate::components::grow::track(slider, &grow_state);
        let appearance = group(tr("settings.notification_appearance"))
            .child(labeled(
                tr("settings.notification_position"),
                div().flex().child(position_select),
            ))
            .child(labeled(
                tr("settings.notification_sound"),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_none().child(sound_select))
                    .child(
                        button("settings-notification-sound-preview", ButtonTheme::Outline)
                            .child(
                                svg()
                                    .path(icon("play"))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(theme::BODY)),
                            )
                            .on_click(move |_, _, _| crate::notices::sound::preview(&sound)),
                    ),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_color(hex(theme::MUTED))
                            .child(tr("settings.notification_volume")),
                    )
                    .child(
                        div()
                            .w(px(200.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon("unmute"))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(theme::MUTED)),
                            )
                            .child(slider)
                            .child(
                                div()
                                    .min_w(px(40.))
                                    .flex()
                                    .justify_end()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(format!("{}%", self.volume)),
                            ),
                    ),
            )
            .child(labeled(
                tr("settings.test_notification_game"),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(280.)).child(test_select))
                    .child(
                        button("settings-test-notification", ButtonTheme::Primary)
                            .label(tr("settings.test_notification"))
                            .on_click(|_, _, cx| {
                                achievement_samples::show(
                                    |cx| {
                                        crate::components::toast::error(
                                            tr("settings.test_notification_empty"),
                                            cx,
                                        );
                                    },
                                    cx,
                                );
                            }),
                    ),
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(appearance)
            .child(
                group(tr("settings.library_notifications"))
                    .child(self.check(
                        "downloadNotificationsEnabled",
                        tr("settings.enable_download_notifications"),
                        pref_bool(&p, "downloadNotificationsEnabled"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "repackUpdatesNotificationsEnabled",
                        tr("settings.enable_repack_list_notifications"),
                        pref_bool(&p, "repackUpdatesNotificationsEnabled"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "friendRequestNotificationsEnabled",
                        tr("settings.enable_friend_request_notifications"),
                        pref_bool(&p, "friendRequestNotificationsEnabled"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "friendStartGameNotificationsEnabled",
                        tr("settings.enable_friend_start_game_notifications"),
                        pref_bool(&p, "friendStartGameNotificationsEnabled"),
                        true,
                        cx,
                    ))
                    .child(self.check(
                        "chatMessageNotificationsEnabled",
                        tr("settings.enable_chat_message_notifications"),
                        pref_bool(&p, "chatMessageNotificationsEnabled"),
                        true,
                        cx,
                    )),
            )
            .when(show_leaderboard, |d| {
                d.child(
                    group(tr("settings.leaderboard_notifications"))
                        .child(self.hinted(
                            "allowLeaderboardNotifications",
                            tr("settings.enable_leaderboard_notifications"),
                            tr("settings.enable_leaderboard_notifications_hint"),
                            leaderboard,
                            true,
                            cx,
                        ))
                        .child(self.hinted(
                            "leaderboardSlamEnabled",
                            tr("settings.enable_leaderboard_slam"),
                            tr("settings.enable_leaderboard_slam_hint"),
                            leaderboard && pref_bool(&p, "leaderboardSlamEnabled"),
                            leaderboard,
                            cx,
                        )),
                )
            })
            .child(
                group(tr("settings.achievement_notifications")).child(self.check(
                    "achievementNotificationsEnabled",
                    tr("settings.enable_achievement_notifications"),
                    achievements,
                    true,
                    cx,
                )),
            )
            .into_any_element()
    }

    fn content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = prefs::get();
        let rows = |page: &Self,
                    list: &[(&'static str, &'static str)],
                    cx: &mut Context<Self>|
         -> Vec<AnyElement> {
            list.iter()
                .map(|(key, label)| {
                    page.check(
                        key,
                        tr(&format!("settings.{label}")),
                        pref_bool(&p, key),
                        true,
                        cx,
                    )
                })
                .collect()
        };
        let mut content = vec![
            ("autoplayGameTrailers", "autoplay_trailers_on_game_page"),
            ("disableNsfwAlert", "disable_nsfw_alert"),
        ];
        if crate::services::features::enabled("SCREENSHOTS") {
            content.push(("showSensitiveScreenshots", "screenshots_show_sensitive"));
        }
        content.extend([
            (
                "showHiddenAchievementsDescription",
                "show_hidden_achievement_description",
            ),
            (
                "enableNewDownloadOptionsBadges",
                "enable_new_download_options_badges",
            ),
            ("persistFiltersAndSorting", "persist_filters_and_sorting"),
        ]);
        let library = [
            ("hideLibraryGameBadges", "hide_library_game_badges"),
            (
                "hideLibraryReadySizeBadges",
                "hide_library_ready_size_badges",
            ),
            ("hideLibraryClassicsBadges", "hide_library_classics_badges"),
            ("hideSteamLibraryBadges", "hide_library_steam_badges"),
            ("hideEpicLibraryBadges", "hide_library_epic_badges"),
            (
                "hideLibraryAchievementProgress",
                "hide_library_achievement_progress",
            ),
            ("autoplayAnimatedArtwork", "autoplay_animated_artwork"),
        ];
        let classics = [
            ("hideClassicsBookmark", "hide_classics_bookmark"),
            ("classicsUseHeroLayout", "classics_use_hero_layout"),
        ];
        let subscribed = app::session(cx).read(cx).has_subscription;
        let souvenirs = pref_bool(&p, "enableAchievementSouvenirs");
        let screenshots = p
            .get("achievementScreenshotsPath")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                hydra_db::paths::native_user_data()
                    .map(|d| d.join("Screenshots").to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let custom_path = p
            .get("achievementScreenshotsPath")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let can_change = subscribed && souvenirs;
        let mut content_rows = rows(self, &content, cx);
        if crate::services::features::enabled(crate::game::side_prices::FEATURE) {
            content_rows.push(self.hinted(
                crate::game::side_prices::PREF,
                tr("settings.show_instant_gaming_prices"),
                tr("settings.show_instant_gaming_prices_hint"),
                pref_bool(&p, crate::game::side_prices::PREF),
                true,
                cx,
            ));
        }
        // enableSteamAchievements has a guide link (question mark)
        let metadata = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(self.check(
                "enableSteamAchievements",
                tr("settings.enable_steam_achievements"),
                pref_bool(&p, "enableSteamAchievements"),
                true,
                cx,
            ))
            .child(
                div()
                    .id("guide-steam-achievements")
                    .cursor_pointer()
                    // the guide link to the "steam-achievements" article
                    .on_click(|_, _, _| crate::services::help::open_article("steam-achievements"))
                    .child(
                        svg()
                            .path(icon("question-12"))
                            .size(px(12.))
                            .text_color(hex(theme::BODY)),
                    ),
            );
        let souvenirs_row = if subscribed {
            // id="achievement-souvenirs": where `#achievement-souvenirs` scrolls
            let cell = self.souvenirs_toggle.clone();
            if self.reveal_souvenirs {
                self.reveal_souvenirs_toggle(cx);
            }
            div()
                .relative()
                .child(self.check(
                    "enableAchievementSouvenirs",
                    tr("settings.enable_achievement_souvenirs"),
                    souvenirs,
                    true,
                    cx,
                ))
                .child(
                    gpui::canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .into_any_element()
        } else {
            // the paywalled checkbox and the Hydra Cloud badge
            div()
                .id("souvenirs-paywall")
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .on_click(|_, _, _| {
                    crate::hydra_cloud::show("achievements");
                })
                .child(checkbox(
                    "souvenirs-locked",
                    false,
                    tr("settings.enable_achievement_souvenirs"),
                    true,
                ))
                .child(
                    div()
                        .px(px(8.))
                        .rounded(px(4.))
                        .bg(gpui::linear_gradient(
                            270.,
                            gpui::linear_color_stop(hex(0x0f7c68), 0.5),
                            gpui::linear_color_stop(hex(0x2b4587), 1.0),
                        ))
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(0xffffff))
                        .child("Hydra Cloud"),
                )
                .into_any_element()
        };
        let screenshots_path = screenshots.clone();
        let library_rows = rows(self, &library, cx);
        let classics_rows = rows(self, &classics, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(group(tr("settings.content_preferences")).children(content_rows))
            .child(
                group(tr("settings.gameplay_metadata"))
                    .child(metadata)
                    .child(self.check(
                        "enableGogAchievements",
                        tr("settings.enable_gog_achievements"),
                        pref_bool(&p, "enableGogAchievements"),
                        true,
                        cx,
                    ))
                    .child(souvenirs_row)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(field_labeled(
                                tr("settings.screenshots_directory"),
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(path_box(screenshots))
                                    .child(
                                        button("settings-change-screenshots", ButtonTheme::Outline)
                                            .disabled(!can_change)
                                            .glyph("file-directory-14", 14.)
                                            .label(tr("settings.change_screenshots_directory"))
                                            .on_click(cx.listener(
                                                move |page: &mut SettingsPage, _, _, cx| {
                                                    let current = screenshots_path.clone();
                                                    let weak = cx.entity().downgrade();
                                                    ui_thread::spawn(
                                                        "pick-screenshots",
                                                        move || {
                                                            crate::services::file_dialog::FileDialog::new()
                                                                .set_directory(&current)
                                                                .pick_folder()
                                                        },
                                                        move |picked, cx| {
                                                            if let Some(folder) = picked {
                                                                let _ =
                                                                    weak.update(cx, |page, cx| {
                                                                        page.set_pref(
                                                                    "achievementScreenshotsPath",
                                                                    json!(folder.to_string_lossy()),
                                                                    cx,
                                                                )
                                                                    });
                                                            }
                                                        },
                                                    );
                                                    let _ = page;
                                                },
                                            )),
                                    )
                                    .when(custom_path, |d| {
                                        d.child(crate::components::tooltip::attach(
                                            div().id("settings-reset-screenshots-tip").child(
                                                button(
                                                    "settings-reset-screenshots",
                                                    ButtonTheme::Outline,
                                                )
                                                .disabled(!can_change)
                                                .glyph("history-14", 14.)
                                                .on_click(cx.listener(
                                                    |_page: &mut SettingsPage, _, _, cx| {
                                                        prefs::remove(
                                                            &["achievementScreenshotsPath"],
                                                            cx,
                                                        );
                                                        cx.notify();
                                                    },
                                                )),
                                            ),
                                            "settings-reset-screenshots",
                                            tr("settings.reset_screenshots_directory"),
                                            crate::components::tooltip::Place::Top,
                                        ))
                                    }),
                            ))
                            .child(
                                div().flex().child(
                                    button("settings-open-screenshots", ButtonTheme::Outline)
                                        .disabled(!can_change)
                                        .glyph("file-directory-14", 14.)
                                        .label(tr("settings.open_screenshots_directory"))
                                        .on_click(move |_, _, _| {
                                            let path =
                                                std::path::PathBuf::from(&screenshots_open());
                                            let _ = std::fs::create_dir_all(&path);
                                            crate::game::reveal(&path);
                                        }),
                                ),
                            ),
                    ),
            )
            .child(group(tr("settings.library_appearance")).children(library_rows))
            .child(group(tr("settings.classics_appearance")).children(classics_rows))
            .into_any_element()
    }
}

/// The achievement screenshots folder: the preference, else the default.
fn screenshots_open() -> String {
    let p = prefs::get();
    p.get("achievementScreenshotsPath")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            hydra_db::paths::native_user_data()
                .map(|d| d.join("Screenshots").to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the detail is mounted only on the Emulation tab
        crate::services::classics_scan::note_detail_target(
            (self.category == "emulation" && self.emulation.detail.is_some())
                .then(|| self.detail_target()),
        );
        let now = Instant::now();
        let list = categories(cx);
        let label = list
            .iter()
            .find(|(id, _, _)| *id == self.category)
            .map(|(_, l, _)| l.clone())
            .unwrap_or_default();
        let mut previous = "";
        let sidebar_items: Vec<AnyElement> = list
            .iter()
            .map(|(id, text, group)| {
                let start = !group.is_empty() && *group != previous;
                previous = group;
                let id = *id;
                let active = self.category == id;
                let (button_slot, label_slot) = if active {
                    (
                        crate::custom_theme::slot::SETTINGS_SIDEBAR_BUTTON_ACTIVE,
                        crate::custom_theme::slot::SETTINGS_SIDEBAR_BUTTON_ACTIVE_LABEL,
                    )
                } else {
                    (
                        crate::custom_theme::slot::SETTINGS_SIDEBAR_BUTTON,
                        crate::custom_theme::slot::SETTINGS_SIDEBAR_BUTTON_LABEL,
                    )
                };
                // the icon and the label have no color of their own: they
                // inherit the button's (a theme's
                // `.settings__sidebar-button { color }`)
                let button_color = crate::custom_theme::apply::text_color(button_slot)
                    .unwrap_or_else(|| hex(theme::MUTED));
                // …and its `:hover` color, unless the label has its own
                let hover_color = crate::custom_theme::with_style(
                    button_slot,
                    hydra_theme::State::Hover,
                    |s| s.color.map(crate::custom_theme::apply::rgba),
                )
                .flatten()
                .filter(|c| *c != button_color)
                .filter(|_| crate::custom_theme::apply::text_color(label_slot).is_none());
                let group = SharedString::from(format!("settings-cat-{id}"));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .when(start, |d| {
                        d.child(
                            div()
                                .pt(px(8.))
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                // div.settings__sidebar-group
                                .map(|d| {
                                    crate::custom_theme::apply::surface(
                                        d,
                                        crate::custom_theme::slot::SETTINGS_SIDEBAR_GROUP,
                                        0.,
                                    )
                                })
                                // div.settings__sidebar-divider
                                .child(
                                    div().h(px(5.)).child(div().h(px(1.)).bg(white(0.06)).map(|d| {
                                        crate::custom_theme::apply::boxed(
                                            crate::custom_theme::apply::base(
                                                d,
                                                crate::custom_theme::slot::SETTINGS_SIDEBAR_DIVIDER,
                                            ),
                                            crate::custom_theme::slot::SETTINGS_SIDEBAR_DIVIDER,
                                            crate::custom_theme::apply::BoxProps {
                                                height: true,
                                                margin: true,
                                                ..Default::default()
                                            },
                                        )
                                    })),
                                )
                                // span.settings__sidebar-group-label
                                .child(
                                    div()
                                        .pl(px(12.))
                                        .text_size(px(theme::TINY_SIZE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hex(theme::SUBTLE))
                                        .map(|d| {
                                            crate::custom_theme::apply::text(
                                                d,
                                                crate::custom_theme::slot::SETTINGS_SIDEBAR_GROUP_LABEL,
                                            )
                                        })
                                        .child(tr("settings.classics_group")),
                                ),
                        )
                    })
                    .child(
                        div()
                            .id(group.clone())
                            .group(group.clone())
                            .map(crate::components::focus::keyboard_button)
                            .h(px(14. * 1.2 + 16.))
                            .px(px(12.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .bg(if active { white(0.1) } else { white(0.0) })
                            .relative()
                            .map(|d| crate::custom_theme::apply::surface(d, button_slot, 4.))
                            .map(|d| {
                                crate::custom_theme::apply::boxed(
                                    d,
                                    button_slot,
                                    crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                                )
                            })
                            .transitions(|t| {
                                crate::custom_theme::apply::eased(
                                    t.bg(millis(100).with_easing(ease)),
                                    button_slot,
                                )
                            })
                            .hover(move |s| {
                                crate::custom_theme::apply::hover(s.bg(white(0.15)), button_slot)
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                page.select(id, cx)
                            }))
                            .child(
                                svg()
                                    .path(icon(category_icon(id)))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(theme::with_alpha(button_color, 0.9))
                                    .when_some(hover_color, |d, c| {
                                        d.group_hover(group.clone(), move |s| {
                                            s.text_color(theme::with_alpha(c, 0.9))
                                        })
                                    }),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_color(button_color)
                                    .when_some(hover_color, |d, c| {
                                        d.group_hover(group.clone(), move |s| s.text_color(c))
                                    })
                                    .map(|d| crate::custom_theme::apply::text(d, label_slot))
                                    .child(text.clone()),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        // leaving Compatibility stops its polling
        if self.category != "compatibility" && self.compat_loaded() {
            self.compat_left();
        }
        let panel = match self.category {
            "general" => Some(self.general(window, cx)),
            "big_picture" => Some(self.big_picture(window, cx)),
            "downloads" => Some(self.downloads(window, cx)),
            "notifications" => Some(self.notifications(window, cx)),
            "content_gameplay" => Some(self.content(cx)),
            "download_sources" => Some(self.sources_panel(now, window, cx)),
            "account_privacy" => Some(self.account_panel(window, cx)),
            "developer" => Some(self.developer_panel(window, cx)),
            "integrations" => Some(self.integrations_panel(now, window, cx)),
            "emulation" => Some(self.emulation_panel(window, cx)),
            "compatibility" => Some(self.compat_panel(window, cx)),
            "screenshots" => Some(self.screenshots_panel(window, cx)),
            _ => None,
        };
        let column = div()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .when(self.category != "emulation", |d| {
                d.child(
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        // .settings__panel > h2
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::CONTENT_H2,
                            )
                        })
                        .map(|d| {
                            crate::custom_theme::apply::text(
                                d,
                                crate::custom_theme::slot::SETTINGS_TITLE,
                            )
                        })
                        .child(label),
                )
            })
            .children(panel);
        if self.debrid_running(now) {
            window.request_animation_frame();
        }
        let body = self.scroll.render(now, window, column);
        let add_source = self.render_add_source(now, window, cx);
        let emulator_setup = self.render_setup(now, window, cx);
        let classics_onboarding = self.render_emulation_onboarding(window, cx);
        // section.settings__container
        div()
            .id("settings-page")
            .relative()
            .size_full()
            .p(px(24.))
            .map(|d| {
                crate::custom_theme::apply::boxed(
                    crate::custom_theme::apply::surface(d, crate::custom_theme::slot::SETTINGS, 0.),
                    crate::custom_theme::slot::SETTINGS,
                    crate::custom_theme::apply::BoxProps::INNER,
                )
            })
            .on_scroll_wheel(cx.listener(
                |page: &mut SettingsPage, ev: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(ev) {
                        cx.notify();
                    }
                },
            ))
            .on_mouse_move(
                cx.listener(|page: &mut SettingsPage, ev: &MouseMoveEvent, _, cx| {
                    if page.volume_drag.is_some() && ev.pressed_button == Some(MouseButton::Left) {
                        page.set_volume_from(f32::from(ev.position.x), cx);
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page: &mut SettingsPage, _, _, _| page.volume_drag = None),
            )
            .children(add_source)
            .children(emulator_setup)
            .children(classics_onboarding)
            .child(
                div().size_full().pr(px(9.)).child(
                    div()
                        .relative()
                        .size_full()
                        .rounded(px(SETTINGS_RADIUS))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::BACKGROUND))
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(0.), black(0.7)).blur_radius(px(10.)),
                        ])
                        .map(|d| {
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::SETTINGS_CONTENT,
                                SETTINGS_RADIUS,
                            )
                        })
                        .overflow_hidden()
                        .flex()
                        // GPUI clips to a rectangle, not the rounded box: the
                        // sidebar and the scrollbar track (SETTINGS_INNER_RADIUS)
                        // round their own corners to keep the box's
                        .child(
                            div()
                                .id("settings-sidebar")
                                .min_w(px(220.))
                                .max_w(px(320.))
                                .flex_none()
                                .rounded_l(px(SETTINGS_INNER_RADIUS))
                                .bg(hex(theme::DARK_BACKGROUND))
                                .border_r_1()
                                .border_color(theme::border())
                                .map(|d| {
                                    crate::custom_theme::apply::surface(
                                        d,
                                        crate::custom_theme::slot::SETTINGS_SIDEBAR,
                                        SETTINGS_INNER_RADIUS,
                                    )
                                })
                                .p(px(16.))
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .children(sidebar_items),
                        )
                        // div.settings__panel (the scroll is its overflow)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .rounded_r(px(SETTINGS_INNER_RADIUS))
                                .map(|d| {
                                    crate::custom_theme::apply::surface(
                                        d,
                                        crate::custom_theme::slot::SETTINGS_PANEL,
                                        SETTINGS_INNER_RADIUS,
                                    )
                                })
                                .child(body),
                        ),
                ),
            )
    }
}
