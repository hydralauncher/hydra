//! The game options modal: the game's settings in a large modal with a
//! category sidebar (210px, dark) and the panel: General (title, Steam/Epic
//! playtime tracking, launch options), Locations (executable), Downloads,
//! Danger zone.
//!
//! Customization is game/assets.rs; Hydra Cloud (cloud saves v2) shows the
//! cloud save panel, and a classics game's Hydra Cloud its emulation saves
//! (`emulation_saves::game_view`).
//!
//! Compatibility (Linux) is game/compat.rs; Epic cloud is game/epic_cloud.rs.
//!
//! Shortcuts, tracking executables, the save folder lookup, reset
//! achievements and Steam's uninstall are game/option_actions.rs.

use std::path::Path;
use std::time::{Duration, Instant};

use gpui::Focusable;
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, millis,
    prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::cloud_save_visibility::{
    self as visibility, AccessAction, CategoryAvailability, EMULATION_SAVES_CATEGORY,
};
use hydra_core::library_actions;
use hydra_db::keys;
use serde_json::{Map, Value, json};

use super::GamePage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::modal::{self, Confirm, ModalAnim, ModalSpec, modal_frame};
use crate::components::selectable_text::SelectableText;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, ease, hex, white};
use crate::{shell, ui_thread};

pub struct OptionsModal {
    pub anim: ModalAnim,
    pub(super) category: &'static str,
    pub(super) shop: String,
    pub(super) object_id: String,
    pub(super) record_identity: (String, String),
    /// the game's title when the modal opened (the blur compares against it)
    title: String,
    title_field: Entity<EditableTextState>,
    title_busy: bool,
    launch_field: Entity<EditableTextState>,
    launch_text: String,
    launch_generation: u64,
    deleting: bool,
    /// Locations: Transfer Game (transfer_ui.rs)
    pub(super) transfer: super::transfer_ui::TransferForm,
    /// General: a classics game's discs (options_discs.rs)
    pub(super) discs: super::options_discs::DiscField,
    prefix_text: SelectableText,
    _subs: Vec<gpui::Subscription>,
}

fn text(game: &Map<String, Value>, key: &str) -> String {
    game.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(super) fn key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

pub(super) fn record(key: &str) -> Map<String, Value> {
    app::db()
        .get_in::<Map<String, Value>>(keys::GAMES, key)
        .unwrap_or_default()
}

fn download(key: &str) -> Option<Map<String, Value>> {
    app::db().get_in::<Map<String, Value>>(keys::DOWNLOADS, key)
}

/// The General section shown (the modal opening on General, or the General
/// category picked): a PS4 game's folder is asked for again, the update row
/// hidden until the answer.
fn general_mounted(shop: &str, object_id: &str) {
    let game = record(&key(shop, object_id));
    let platform = game.get("platform").and_then(Value::as_str);
    if hydra_core::emulation::platform_to_system(platform) == Some("ps4") {
        crate::services::ps4_pkg::ask_game_folder(
            shop,
            object_id,
            &crate::services::ps4_pkg::disc_key(&game),
            false,
        );
    }
}

/// Which cloud categories show, and what picking one does.
fn cloud_availability(shop: &str, object_id: &str) -> CategoryAvailability {
    let game = record(&key(shop, object_id));
    let platform = game.get("platform").and_then(Value::as_str);
    let visibility = visibility::get_cloud_save_visibility(shop, platform);
    // the dev mock (HYDRA_CLOUD_SAVE_MOCK) stands in for a subscriber
    let cloud_mock = crate::cloud_save::ui::mock::state().is_some();
    // the session's active subscription (the cloud save context keeps it)
    let subscribed =
        cloud_mock || hydra_cloud_save::ctx::try_ctx().is_some_and(|c| c.has_active_subscription());
    CategoryAvailability {
        access: visibility::access_action(cloud_mock || app::api().is_logged_in(), subscribed),
        show_v2: visibility.show_v2,
        show_emulation_saves: crate::emulation_saves::game_platform(shop, object_id).is_some(),
        // Epic cloud settings for the page's Epic member
        show_epic_cloud: crate::game::epic_cloud_available(),
        show_downloads: true,
    }
}

/// Picking a category: hidden cloud categories can't be picked, and Hydra
/// Cloud needs an active subscription (else the Hydra Cloud paywall).
fn allow_category(shop: &str, object_id: &str, category: &str) -> bool {
    if category != "hydra_cloud" && category != EMULATION_SAVES_CATEGORY {
        return true;
    }
    let availability = cloud_availability(shop, object_id);
    let shown = if category == "hydra_cloud" {
        availability.show_v2
    } else {
        availability.show_emulation_saves
    };
    if !shown {
        return false;
    }
    match availability.access {
        AccessAction::Open => true,
        AccessAction::Paywall => {
            crate::hydra_cloud::show("backup");
            false
        }
        AccessAction::SignIn => false,
    }
}

/// The categories the sidebar shows: ids, icons and labels.
fn categories(shop: &str, object_id: &str) -> Vec<(&'static str, &'static str, SharedString)> {
    let mut list = vec![(
        "general",
        "gear",
        tr("game_details.settings_category_general"),
    )];
    if shop != "launchbox" {
        list.push((
            "locations",
            "file-directory",
            tr("game_details.settings_category_locations"),
        ));
    }
    list.push((
        "assets",
        "image",
        tr("game_details.settings_category_customization"),
    ));
    // the cloud categories (both Hydra Cloud categories are labelled
    // "Hydra Cloud": a game never has both)
    for id in visibility::cloud_categories(cloud_availability(shop, object_id)) {
        if id == "epic_cloud" {
            list.push(("epic_cloud", "epic-integration-logo", "Epic Games".into()));
        } else {
            list.push((
                id,
                "cloud",
                tr("game_details.settings_category_hydra_cloud"),
            ));
        }
    }
    // the Wine prefix configuration (Linux)
    if super::compat::available() {
        list.push((
            "compatibility",
            "wrench",
            tr("game_details.settings_category_compatibility"),
        ));
    }
    list.push((
        "downloads",
        "download",
        tr("game_details.settings_category_downloads"),
    ));
    list.push((
        "danger_zone",
        "alert",
        tr("game_details.settings_category_danger_zone"),
    ));
    list
}

#[cfg(target_os = "linux")]
fn sync_steam_overlay(cx: &mut Context<GamePage>) {
    use hydra_launch::overlay::steam_options::{Outcome, sync};
    let db = app::db();
    let outcome = cx.background_spawn(async move { sync(&db) });
    cx.spawn(async move |_, cx| {
        if outcome.await == Outcome::WaitingForSteam {
            cx.update(|cx| toast::warning(tr("game_details.overlay_close_steam"), cx));
        }
    })
    .detach();
}

impl GamePage {
    /// The hero's Options (or the edit button on "general").
    pub(crate) fn open_options(
        &mut self,
        category: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shop, object_id) = (self.route.shop.clone(), self.route.object_id.clone());
        let game = record(&key(&shop, &object_id));
        let record_identity = self.record_identity(&game);
        // the Epic cloud section's game: the group's Epic import
        super::epic_cloud::set_member(
            self.entry
                .as_ref()
                .and_then(|e| super::epic_install::epic_member(&e.members))
                .map(|m| m.0.to_object()),
        );
        // the group's title, else the record's: a grouped game's record can
        // sit under another key, and an empty title also made the title
        // field's blur toast "fill all required fields"
        let title = self
            .entry
            .as_ref()
            .map(|e| e.game.title().to_string())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| text(&game, "title"));
        let title = if title.trim().is_empty() {
            self.title.to_string()
        } else {
            title
        };
        let title_field = text_state(cx);
        title_field.update(cx, |t, cx| t.emplace(&title, cx));
        let launch = text(&game, "launchOptions");
        let launch_field = text_state(cx);
        launch_field.update(cx, |t, cx| t.emplace(&launch, cx));
        let focus = title_field.read(cx).focus_handle(cx);
        let subs = vec![
            // the title saves when its field loses focus
            cx.on_focus_out(&focus, window, |page: &mut GamePage, _, _, cx| {
                page.commit_title(cx)
            }),
            // the launch options save 1s after the last edit
            cx.subscribe(
                &launch_field,
                |page: &mut GamePage, state, _: &TextChanged, cx| {
                    let value = state.read(cx).as_str().to_string();
                    let Some(o) = page.options.as_mut() else {
                        return;
                    };
                    if value == o.launch_text {
                        return;
                    }
                    o.launch_text = value.clone();
                    o.launch_generation += 1;
                    let generation = o.launch_generation;
                    cx.spawn(async move |page, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1000))
                            .await;
                        let _ = page.update(cx, |page, cx| {
                            if page
                                .options
                                .as_ref()
                                .is_some_and(|o| o.launch_generation == generation)
                            {
                                page.save_launch_options(&value, cx);
                            }
                        });
                    })
                    .detach();
                    cx.notify();
                },
            ),
        ];
        // on open, unavailable categories fall back to General (a visible
        // but locked Hydra Cloud would show the paywall)
        let category = if categories(&shop, &object_id)
            .iter()
            .any(|c| c.0 == category)
            && allow_category(&shop, &object_id, category)
        {
            category
        } else {
            "general"
        };
        super::option_actions::opened(&shop, &object_id);
        super::assets::decode_prefetched(&shop, &object_id);
        // the emulation saves, on their category
        crate::emulation_saves::category_shown(&shop, &object_id, category);
        if category == "general" {
            general_mounted(&shop, &object_id);
        }
        if category == "hydra_cloud" && self.options_opener.is_some() {
            self.options_cloud = crate::cloud_save::page::OptionsGame::open(&shop, &object_id);
        }
        self.options = Some(OptionsModal {
            anim: ModalAnim::opening(),
            category,
            shop,
            object_id,
            record_identity,
            title,
            title_field,
            title_busy: false,
            launch_field,
            launch_text: launch,
            launch_generation: 0,
            deleting: false,
            transfer: super::transfer_ui::TransferForm::new(cx),
            discs: Default::default(),
            prefix_text: SelectableText::new(cx),
            _subs: subs,
        });
        // no page blur under it: that is only the NSFW warning's; the modal's own
        // backdrop (blur(2px), black 70%) is all that covers the page
        self.want_focus = true;
        cx.notify();
    }

    /// The game the options modal is open for.
    pub(crate) fn options_game(&self) -> Option<(String, String)> {
        self.options
            .as_ref()
            .map(|o| (o.shop.clone(), o.object_id.clone()))
    }

    pub(crate) fn close_options(&mut self, cx: &mut Context<Self>) {
        self.commit_title(cx);
        super::my_screenshots::unmount();
        if let Some(o) = self.options.as_mut() {
            o.anim.close();
        }
        cx.notify();
    }

    /// The title field lost focus: an empty title goes back with a toast; a
    /// new one is saved on the record and its shop assets.
    fn commit_title(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let value = o.title_field.read(cx).as_str().trim().to_string();
        let original = o.title.clone();
        let field = o.title_field.clone();
        if value.is_empty() {
            field.update(cx, |t, cx| t.emplace(&original, cx));
            toast::error(tr("game_details.edit_game_modal_fill_required"), cx);
            return;
        }
        if value == original.trim() {
            return;
        }
        let k = key(&o.shop, &o.object_id);
        self.set_title(&k, &value, cx);
    }

    /// Saves the title on the record and its shop assets, or on a custom
    /// game (its artwork passed back unchanged).
    fn set_title(&mut self, k: &str, title: &str, cx: &mut Context<Self>) {
        let db = app::db();
        let updated = if k.starts_with("custom:") {
            let game = record(k);
            let url = |field: &str| {
                game.get(field)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            let update = hydra_core::scan::CustomGameUpdate {
                title: title.to_string(),
                icon_url: url("iconUrl"),
                logo_image_url: url("logoImageUrl"),
                library_hero_image_url: url("libraryHeroImageUrl"),
                ..Default::default()
            };
            hydra_core::scan::update_custom_game(&db, k, &update).map(Some)
        } else {
            let updated = library_actions::update_game_record(&db, k, |game| {
                game.insert("title".into(), json!(title));
            })
            .map_err(|e| e.to_string());
            if let Some(mut assets) = db.get_in::<Map<String, Value>>(keys::GAME_SHOP_ASSETS, k) {
                assets.insert("title".into(), json!(title));
                let _ = db.put_in(keys::GAME_SHOP_ASSETS, k, &assets);
            }
            updated
        };
        match updated {
            Ok(Some(_)) => {
                if let Some(o) = self.options.as_mut() {
                    o.title = title.to_string();
                    let field = o.title_field.clone();
                    let title = title.to_string();
                    field.update(cx, |t, cx| {
                        if t.as_str() != title {
                            t.emplace(&title, cx)
                        }
                    });
                }
                self.title = title.to_string().into();
                if k.starts_with("custom:") {
                    // its download options are found by title
                    self.fetch_download_options(cx);
                }
                shell::reload_library(cx);
            }
            Ok(None) => toast::error(tr("game_details.edit_game_modal_failed"), cx),
            Err(error) => {
                log::error!("Failed to update the game title: {error}");
                toast::error(tr("game_details.edit_game_modal_failed"), cx);
            }
        }
        cx.notify();
    }

    /// Resets the title to the catalogue's (the game's assets).
    fn reset_title(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_mut() else {
            return;
        };
        if o.shop == "custom" {
            // a custom game's title comes from its executable's name
            let k = key(&o.shop, &o.object_id);
            let title = record(&k)
                .get("executablePath")
                .and_then(Value::as_str)
                .map(|p| {
                    hydra_core::scan::title_from_executable(p)
                        .trim()
                        .to_string()
                })
                .unwrap_or_default();
            if !title.is_empty() {
                self.set_title(&k, &title, cx);
            }
            return;
        }
        o.title_busy = true;
        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "reset-title",
            move || {
                crate::services::game_assets::get_game_assets(&db, &api, &shop, &object_id, true)
                    .and_then(|v| v.get("title").and_then(Value::as_str).map(str::to_string))
                    .filter(|t| !t.is_empty())
                    .map(|title| (key(&shop, &object_id), title))
            },
            move |title, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(o) = page.options.as_mut() {
                        o.title_busy = false;
                    }
                    match title {
                        Some((k, title)) => page.set_title(&k, &title, cx),
                        None => {
                            log::error!("Failed to reset the game title");
                            toast::error(tr("game_details.edit_game_modal_failed"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn save_launch_options(&mut self, value: &str, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let trimmed = value.trim().to_string();
        let _ =
            library_actions::update_game_record(&app::db(), &key(&o.shop, &o.object_id), |game| {
                game.insert(
                    "launchOptions".into(),
                    if trimmed.is_empty() {
                        Value::Null
                    } else {
                        json!(trimmed)
                    },
                );
            });
        cx.notify();
    }

    /// Turns Hydra's playtime tracking on or off for the game.
    fn toggle_hydra_tracking(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let k = key(&o.shop, &o.object_id);
        let enabled = record(&k)
            .get("enableHydraPlaytimeTracking")
            .and_then(Value::as_bool)
            != Some(true);
        match library_actions::update_game_record(&app::db(), &k, |game| {
            game.insert("enableHydraPlaytimeTracking".into(), json!(enabled));
        }) {
            Ok(Some(_)) => {
                if enabled {
                    crate::services::games::enable_hydra_playtime_for_running_session(&k);
                }
            }
            Ok(None) => toast::error(tr("game_details.steam_playtime_tracking_error"), cx),
            Err(error) => {
                log::error!("Failed to update Hydra playtime tracking: {error}");
                toast::error(tr("game_details.steam_playtime_tracking_error"), cx);
            }
        }
        cx.notify();
    }

    fn toggle_overlay(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let k = key(&o.shop, &o.object_id);
        let enabled = !hydra_launch::overlay::enabled_for(Some(&record(&k)));
        let _ = library_actions::update_game_record(&app::db(), &k, |game| {
            game.insert("overlayEnabled".into(), json!(enabled));
        });
        #[cfg(target_os = "linux")]
        sync_steam_overlay(cx);
        cx.notify();
    }

    fn toggle_achievement_hook(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let k = key(&o.shop, &o.object_id);
        let enabled = !hydra_launch::achievement_hook::enabled_for(Some(&record(&k)));
        let _ = library_actions::update_game_record(&app::db(), &k, |game| {
            game.insert(
                hydra_launch::achievement_hook::ENABLED_FIELD.into(),
                json!(enabled),
            );
        });
        cx.notify();
    }

    /// Picks the executable, refuses one another game uses, then saves it.
    fn select_executable(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let k = key(&o.shop, &o.object_id);
        let start =
            download(&k).map(|d| Path::new(&text(&d, "downloadPath")).join(text(&d, "folderName")));
        let label = tr("game_details.game_executable").to_string();
        let all_files = tr("game_details.all_files").to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-executable",
            move || {
                // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    return Some(path.to_string_lossy().into_owned());
                }
                let mut dialog = crate::services::file_dialog::FileDialog::new();
                dialog = if cfg!(windows) {
                    dialog.add_filter(&label, &["exe", "lnk", "bat", "cmd"])
                } else if cfg!(target_os = "linux") {
                    dialog
                        .add_filter(
                            &label,
                            &[
                                "exe", "lnk", "bat", "cmd", "AppImage", "sh", "x86_64", "x86",
                                "run",
                            ],
                        )
                        .add_filter(&all_files, &["*"])
                } else {
                    dialog.add_filter(&label, &["app"])
                };
                if let Some(folder) = start.filter(|f| f.is_dir()) {
                    dialog = dialog.set_directory(folder);
                }
                dialog.pick_file().map(|p| p.to_string_lossy().into_owned())
            },
            move |picked, cx| {
                let Some(path) = picked else { return };
                // another game already uses this executable
                let in_use = app::db()
                    .entries::<Value>(keys::GAMES)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|(other, game)| {
                        *other != k
                            && game.get("executablePath").and_then(Value::as_str)
                                == Some(path.as_str())
                    });
                if let Some((_, game)) = in_use {
                    let title = game
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    toast::error(
                        tr_with(
                            "game_details.executable_path_in_use",
                            &[("game", title.as_str().into())],
                        ),
                        cx,
                    );
                    return;
                }
                let _ = weak.update(cx, |page, cx| page.set_executable(Some(path), cx));
            },
        );
    }

    /// Saves the executable path (services/installer.rs, shared with the
    /// Downloads page's executable picker), then a redraw.
    fn set_executable(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let (shop, object_id) = (o.shop.clone(), o.object_id.clone());
        let weak = cx.entity().downgrade();
        crate::services::installer::update_executable_path(
            &shop,
            &object_id,
            path,
            cx,
            move |cx| {
                let _ = weak.update(cx, |_, cx| cx.notify());
            },
        );
    }

    /// Remove from library: every member of the group, cancelling an active
    /// download first.
    fn remove_from_library(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        let members: Vec<(String, String, bool)> = self
            .entry
            .as_ref()
            .map(|e| {
                e.members
                    .iter()
                    .map(|m| {
                        let downloading = m
                            .get("download")
                            .and_then(|d| d.get("status"))
                            .and_then(Value::as_str)
                            == Some("active");
                        (m.shop().to_string(), m.object_id().to_string(), downloading)
                    })
                    .collect()
            })
            .unwrap_or_else(|| vec![(o.shop.clone(), o.object_id.clone(), false)]);
        let weak = cx.entity().downgrade();
        let custom = o.shop == "custom" && self.options_opener.is_none();
        // the confirmation: the description under the title, then Cancel
        // and Remove at the end of the body
        let mut confirm = Confirm::new(
            tr("game_details.remove_from_library_title"),
            tr_with(
                crate::services::custom_games::remove_description(&o.shop, &o.object_id),
                &[("game", o.title.as_str().into())],
            ),
            tr("game_details.remove"),
            tr("game_details.cancel"),
            true,
            move |_, _cx| {
                for (shop, object_id, _) in members.iter().filter(|(_, _, active)| *active) {
                    crate::services::downloads::cancel(shop, object_id);
                }
                let (db, api) = (app::db(), app::api());
                ui_thread::spawn(
                    "remove-from-library",
                    move || {
                        members.iter().try_for_each(|(shop, object_id, _)| {
                            library_actions::remove_from_library(&db, &api, shop, object_id)
                                .map_err(|e| format!("{e:?}"))
                        })
                    },
                    move |result, cx| {
                        match result {
                            // no toast (only the context menu's removal has
                            // one); the modal closes and a custom game's page
                            // goes home
                            Ok(()) => {
                                let _ = weak.update(cx, |page, cx| page.close_options(cx));
                                if custom {
                                    shell::navigate("/", cx);
                                }
                            }
                            Err(error) => {
                                log::error!("Failed to remove from library: {error}");
                                toast::error(tr("game_details.failed_remove_from_library"), cx);
                            }
                        }
                        shell::reload_library(cx);
                    },
                );
            },
        );
        confirm.delete_layout = true;
        modal::confirm(confirm, cx);
    }

    /// Remove files: the confirmation, then the game's folder deleted (an
    /// Epic install through its own removal), or Steam's uninstall.
    fn remove_files(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.options.as_ref() else {
            return;
        };
        // Steam's uninstall when Steam installed it
        if super::option_actions::steam_target_remove_files(cx) {
            return;
        }
        let k = key(&o.shop, &o.object_id);
        let has_archive = hydra_downloads::removal::has_source_archive(&app::db(), &k);
        let weak = cx.entity().downgrade();
        modal::confirm(
            Confirm {
                title: tr("downloads.delete_modal_title"),
                description: tr("downloads.delete_modal_description"),
                confirm_label: tr("downloads.delete"),
                cancel_label: tr("downloads.cancel"),
                danger: true,
                delete_layout: true,
                note: None,
                link: None,
                checkbox: has_archive.then(|| tr("downloads.delete_source_archive")),
                checkbox_hint: None,
                require_checkbox: false,
                keep_open: false,
                pinned: false,
                on_cancel: None,
                on_confirm: Box::new(move |checked, _, cx| {
                    let delete_archive = has_archive && checked;
                    // the game's download, now: active or extracting (a PKG
                    // extraction too)
                    let downloading =
                        download(&k).is_some_and(|d| hydra_downloads::layout::is_active_like(&d));
                    if downloading {
                        toast::error(tr("game_details.remove_files_downloading"), cx);
                        return;
                    }
                    let _ = weak.update(cx, |page, cx| {
                        if let Some(o) = page.options.as_mut() {
                            o.deleting = true;
                        }
                        cx.notify();
                    });
                    let weak = weak.clone();
                    // the game is marked as deleting (the game menu follows it)
                    crate::services::deleting::begin(&k, cx);
                    let deleting_key = k.clone();
                    // Epic installs: the managed folder and Legendary's record
                    let remove = crate::services::epic::removal(&k, delete_archive);
                    ui_thread::spawn(
                        "remove-files",
                        move || remove(&app::db()),
                        move |result, cx| {
                            crate::services::deleting::end(&deleting_key, cx);
                            if let Err(error) = result {
                                log::error!("Failed to remove files: {error}");
                                toast::error(tr("game_details.remove_files_failed"), cx);
                            }
                            let _ = weak.update(cx, |page, cx| {
                                if let Some(o) = page.options.as_mut() {
                                    o.deleting = false;
                                }
                                cx.notify();
                            });
                            crate::services::downloads::touch(cx);
                            shell::reload_library(cx);
                        },
                    );
                }),
            },
            cx,
        );
    }

    pub(super) fn render_context_options(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if std::mem::take(&mut self.want_focus) {
            self.focus.focus(window, cx);
        }
        let now = Instant::now();
        if let Some(options) = self.options.as_ref() {
            if options.category == "downloads" && self.download.repacks_state.is_none() {
                self.fetch_download_options(cx);
            } else if options.category == "danger_zone"
                && app::api().is_logged_in()
                && !std::mem::replace(&mut self.options_achievements_requested, true)
            {
                self.refetch_achievements();
            }
        }
        let overlays = self.render_overlays(now, window, cx);
        if self.options.is_none() && self.playtime.is_none() && !self.download.is_open() {
            if let Some(opener) = self.options_opener.as_mut() {
                opener.give_back(&[&self.focus], window, cx);
            }
            let id = cx.entity_id();
            cx.defer(move |cx| shell::clear_context_game_options(id, cx));
        }
        if std::mem::take(&mut self.needs_frame)
            || self.download.running(now)
            || self.download.pulsing()
        {
            window.request_animation_frame();
            shell::animating();
        }
        div()
            .absolute()
            .inset_0()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|page, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    page.on_key(event, window, cx);
                }
            }))
            .children(overlays)
            .into_any_element()
    }

    pub(crate) fn render_options(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.options.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.options = None;
        }
        // a category that went away (signed out, the subscription ended): General
        if let Some(o) = self.options.as_mut()
            && !categories(&o.shop, &o.object_id)
                .iter()
                .any(|c| c.0 == o.category)
        {
            o.category = "general";
            general_mounted(&o.shop, &o.object_id);
        }
        self.prepare_option_discs(now, cx);
        let o = self.options.as_ref()?;
        if o.anim.running(now) {
            self.needs_frame = true;
        }
        let k = key(&o.shop, &o.object_id);
        let game = record(&k);
        let dl = download(&k);
        let custom = o.shop == "custom";
        let flag = |name: &str| game.get(name).and_then(Value::as_bool) == Some(true);
        let sidebar =
            div()
                .w(px(210.))
                .flex_none()
                .bg(hex(theme::DARK_BACKGROUND))
                .border_r_1()
                .border_color(theme::border())
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                // aside.game-options-modal__sidebar
                .map(|d| {
                    let slot = crate::custom_theme::slot::GAME_OPTIONS_SIDEBAR;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::surface(d, slot, 0.),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .children(categories(&o.shop, &o.object_id).into_iter().map(
                    |(id, glyph, label)| {
                        let active = o.category == id;
                        use crate::custom_theme::{apply, slot as s};
                        // button.game-options-modal__sidebar-button {--active}
                        let slot = if active {
                            s::GAME_OPTIONS_SIDEBAR_BUTTON_ACTIVE
                        } else {
                            s::GAME_OPTIONS_SIDEBAR_BUTTON
                        };
                        div()
                            .id(SharedString::from(format!("options-{id}")))
                            .h(px(14. * 1.2 + 24.))
                            .px(px(12.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .bg(if active { white(0.1) } else { white(0.0) })
                            .map(|d| {
                                apply::boxed(
                                    apply::text(apply::surface(d, slot, 4.), slot),
                                    slot,
                                    apply::BoxProps::ROW,
                                )
                            })
                            .transitions(move |t| {
                                apply::eased(t.bg(millis(100).with_easing(ease)), slot)
                            })
                            .hover(move |st| apply::hover(st.bg(white(0.15)), slot))
                            .cursor_pointer()
                            .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                if let Some(o) = page.options.as_mut()
                                    && allow_category(&o.shop, &o.object_id, id)
                                {
                                    if id == "general" && o.category != "general" {
                                        general_mounted(&o.shop, &o.object_id);
                                    }
                                    if id == "hydra_cloud"
                                        && page.options_opener.is_some()
                                        && page.options_cloud.is_none()
                                    {
                                        page.options_cloud =
                                            crate::cloud_save::page::OptionsGame::open(
                                                &o.shop,
                                                &o.object_id,
                                            );
                                    }
                                    o.category = id;
                                    crate::emulation_saves::category_shown(
                                        &o.shop,
                                        &o.object_id,
                                        id,
                                    );
                                }
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(icon(glyph))
                                    .size(px(16.))
                                    // span.game-options-modal__sidebar-button-icon
                                    .text_color(
                                        apply::icon_color(s::GAME_OPTIONS_SIDEBAR_BUTTON_ICON)
                                            .or_else(|| apply::icon_color(slot))
                                            .unwrap_or(theme::with_alpha(hex(theme::MUTED), 0.9)),
                                    ),
                            )
                            .child(
                                div()
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| apply::text(d, slot))
                                    .child(label),
                            )
                    },
                ));
        let header = |title: SharedString, description: Option<SharedString>| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .text_size(px(21.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        .child(title),
                )
                .children(description.map(|d| div().text_color(hex(theme::BODY)).child(d)))
        };
        // the General category: one heading size (16px, bold) with a softer
        // description (13px at 65%), 4px apart
        let general_header = |title: SharedString, description: Option<SharedString>| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::BODY))
                        .child(title),
                )
                .children(description.map(|d| {
                    div()
                        .text_size(px(13.))
                        .text_color(theme::with_alpha(hex(theme::BODY), 0.65))
                        .child(d)
                }))
        };
        let outline =
            |id: &'static str, label: SharedString| button(id, ButtonTheme::Outline).label(label);
        let my_screenshots = o.category == "danger_zone" && crate::screenshot_ui::enabled();
        if !my_screenshots {
            super::my_screenshots::unmount();
        }
        let panel: AnyElement = match o.category {
            "general" => {
                let steam_import = (o.shop == "steam" && flag("hasActiveSteamImport"))
                    || (o.shop == "epic" && flag("hasActiveEpicImport"));
                let source = if o.shop == "epic" { "epic" } else { "steam" };
                let has_launch = !o.launch_text.trim().is_empty();
                let show_launch = o.shop != "launchbox"
                    || game
                        .get("discs")
                        .and_then(Value::as_array)
                        .is_some_and(|d| {
                            d.iter().any(|disc| {
                                disc.get("isExecutable").and_then(Value::as_bool) == Some(true)
                            })
                        });
                let mut sections: Vec<AnyElement> = Vec::new();
                sections.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.edit_game_modal_title")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(text_field(
                                    "options-title",
                                    &o.title_field,
                                    tr("game_details.edit_game_modal_enter_title"),
                                    FieldTheme::Dark,
                                ))
                                .child(
                                    outline("options-title-clear", tr("game_details.clear"))
                                        .flex_none()
                                        .disabled(o.title_busy)
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            page.reset_title(cx)
                                        })),
                                ),
                        )
                        .into_any_element(),
                );
                // a classics game's discs (in place of the executable)
                sections.extend(self.option_discs(&game, general_header, window, cx));
                if steam_import {
                    sections.push(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.))
                                .child(general_header(
                                    tr(&format!("game_details.{source}_playtime_tracking_title")),
                                    Some(tr(&format!(
                                        "game_details.{source}_playtime_tracking_description"
                                    ))),
                                ))
                                .child({
                                    // Hydra always tracks a non-Steam
                                    // executable
                                    let non_steam =
                                        crate::services::steam_executable_check::is_non_steam_executable(
                                            &game,
                                        );
                                    let field = checkbox(
                                        "options-hydra-tracking",
                                        non_steam || flag("enableHydraPlaytimeTracking"),
                                        tr("game_details.enable_hydra_playtime_tracking"),
                                        non_steam,
                                    )
                                    .when(!non_steam, |c| {
                                        c.on_click(cx.listener(
                                            |page: &mut GamePage, _, _, cx| {
                                                page.toggle_hydra_tracking(cx)
                                            },
                                        ))
                                    });
                                    if non_steam {
                                        crate::components::tooltip::attach(
                                            field,
                                            "options-hydra-tracking",
                                            tr("game_details.steam_playtime_non_steam_executable_tooltip"),
                                            crate::components::tooltip::Place::Top,
                                        )
                                    } else {
                                        field
                                    }
                                })
                                .into_any_element(),
                    );
                }
                sections.extend(self.option_shortcuts(
                    &o.shop,
                    &o.object_id,
                    &game,
                    general_header,
                    window,
                ));
                // the launch options: a classics game's only with an
                // executable disc
                if show_launch {
                    sections.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(general_header(
                                tr("game_details.launch_options"),
                                Some(tr("game_details.launch_options_description")),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(text_field(
                                        "options-launch",
                                        &o.launch_field,
                                        tr("game_details.launch_options_placeholder"),
                                        FieldTheme::Dark,
                                    ))
                                    .when(has_launch, |d| {
                                        d.child(
                                            outline(
                                                "options-launch-clear",
                                                tr("game_details.clear"),
                                            )
                                            .flex_none()
                                            .on_click(
                                                cx.listener(|page: &mut GamePage, _, _, cx| {
                                                    if let Some(o) = page.options.as_mut() {
                                                        o.launch_generation += 1;
                                                        o.launch_text.clear();
                                                        let field = o.launch_field.clone();
                                                        field.update(cx, |t, cx| t.emplace("", cx));
                                                    }
                                                    page.save_launch_options("", cx);
                                                }),
                                            ),
                                        )
                                    }),
                            )
                            .into_any_element(),
                    );
                }
                if cfg!(any(windows, target_os = "linux")) {
                    sections.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(general_header(
                                tr("game_details.overlay_title"),
                                Some(tr("game_details.overlay_description")),
                            ))
                            .child(
                                checkbox(
                                    "options-overlay",
                                    hydra_launch::overlay::enabled_for(Some(&game)),
                                    tr("game_details.overlay_enable"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |page: &mut GamePage, _, _, cx| page.toggle_overlay(cx),
                                )),
                            )
                            .into_any_element(),
                    );
                }
                if cfg!(any(windows, target_os = "linux"))
                    && hydra_launch::achievement_hook::applies_to(&game)
                {
                    sections.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(general_header(
                                tr("game_details.achievement_hook_title"),
                                Some(tr("game_details.achievement_hook_description")),
                            ))
                            .child(
                                checkbox(
                                    "options-achievement-hook",
                                    hydra_launch::achievement_hook::enabled_for(Some(&game)),
                                    tr("game_details.achievement_hook_enable"),
                                    false,
                                )
                                .on_click(cx.listener(
                                    |page: &mut GamePage, _, _, cx| {
                                        page.toggle_achievement_hook(cx)
                                    },
                                )),
                            )
                            .into_any_element(),
                    );
                }
                general_panel(sections)
            }
            "locations" => {
                let executable = text(&game, "executablePath");
                let has_exe = !executable.is_empty();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(header(
                        tr("game_details.executable_section_title"),
                        Some(tr("game_details.executable_section_description")),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(crate::components::tooltip::attach(
                                div()
                                    .id("options-exe-path")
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
                                    .map(|d| {
                                        if has_exe {
                                            d.text_color(hex(0xdadbe1)).child(executable.clone())
                                        } else {
                                            d.text_color(hex(0x757575))
                                                .child(tr("game_details.no_executable_selected"))
                                        }
                                    }),
                                "options-exe-path",
                                executable.clone(),
                                crate::components::tooltip::Place::Top,
                            ))
                            .child(
                                button("options-select-exe", ButtonTheme::Outline)
                                    .glyph("file", 16.)
                                    .label(tr("game_details.select_executable"))
                                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                        page.select_executable(cx)
                                    })),
                            )
                            .when(has_exe, |d| {
                                d.child(
                                    outline("options-exe-clear", tr("game_details.clear"))
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            page.set_executable(None, cx)
                                        })),
                                )
                            }),
                    )
                    // the executable's buttons: 4px under the field
                    .child({
                        let path = executable.clone();
                        div()
                            .pt(px(4.))
                            .flex()
                            .gap(px(8.))
                            .when(has_exe, |d| {
                                d.child(
                                    button("options-exe-folder", ButtonTheme::Outline)
                                        .glyph("folder-open-14", 14.)
                                        .label(tr("game_details.open_folder"))
                                        .on_click(move |_, _, _| reveal(Path::new(&path))),
                                )
                            })
                            .children(self.option_save_folder(&o.shop))
                    })
                    .children(self.option_tracking(&o.shop, &o.object_id, &game))
                    .children(self.render_transfer(&game, cx))
                    .into_any_element()
            }
            "downloads" => {
                // the game's download is active or extracting
                let downloading = dl
                    .as_ref()
                    .is_some_and(hydra_downloads::layout::is_active_like);
                let has_path = dl
                    .as_ref()
                    .is_some_and(|d| !text(d, "downloadPath").is_empty());
                let has_source = self.download_summary().is_some()
                    || (o.shop == "steam" && flag("hasActiveSteamImport"));
                let deleting = o.deleting;
                let location = dl
                    .as_ref()
                    .map(|d| Path::new(&text(d, "downloadPath")).join(text(d, "folderName")));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(header(
                        tr("game_details.downloads_section_title"),
                        Some(tr("game_details.downloads_section_description")),
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                outline(
                                    "options-download-options",
                                    tr("game_details.open_download_options"),
                                )
                                .disabled(deleting || downloading || !has_source)
                                .on_click(cx.listener(
                                    |page: &mut GamePage, _, _, cx| page.open_repacks(cx),
                                )),
                            )
                            .when(has_path, |d| {
                                d.child(
                                    outline(
                                        "options-download-location",
                                        tr("game_details.open_download_location"),
                                    )
                                    .disabled(deleting)
                                    .on_click(
                                        move |_, _, _| {
                                            if let Some(path) = &location {
                                                reveal(path);
                                            }
                                        },
                                    ),
                                )
                            }),
                    )
                    .into_any_element()
            }
            // Customization
            "assets" => {
                let page = cx.entity().downgrade();
                super::assets::panel(
                    &o.record_identity.0,
                    &o.record_identity.1,
                    move |_, cx| {
                        let _ = page.update(cx, |page, cx| page.close_options(cx));
                        crate::shell::navigate("/settings?tab=content_gameplay", cx);
                    },
                    window,
                    cx,
                )
            }
            "compatibility" => {
                super::compat::panel(&o.shop, &o.object_id, &o.prefix_text, window, cx)
            }
            // Epic Games cloud saves
            "epic_cloud" => {
                let running = crate::services::games::is_running(&key(&o.shop, &o.object_id), cx);
                super::epic_cloud::panel(running, window, cx)
            }
            // a classics game's Hydra Cloud: its emulation saves
            EMULATION_SAVES_CATEGORY => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(crate::emulation_saves::game_view::render(window, cx))
                .into_any_element(),
            // Hydra Cloud: the title, the description, the panel (the
            // header's lines 4px apart, the description at 20px)
            "hydra_cloud" => div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .h(px(28.))
                                .flex()
                                .items_center()
                                .text_size(px(21.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.cloud_save_v2_modal_title")),
                        )
                        .child(
                            div()
                                .line_height(px(20.))
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.cloud_save_v2_modal_description")),
                        ),
                )
                .when(
                    self.options_opener.is_none()
                        || crate::cloud_save::page::shows_game(&o.shop, &o.object_id),
                    |d| d.child(crate::cloud_save::panel(true, window)),
                )
                .into_any_element(),
            // Danger zone: a table of what it is, what it does and its
            // action; a row that can't act says why
            _ => {
                let has_files = dl
                    .as_ref()
                    .is_some_and(|d| !text(d, "downloadPath").is_empty());
                // the Hydra download is active, or extracting (a PKG
                // extraction included)
                let downloading = has_files
                    && dl
                        .as_ref()
                        .is_some_and(hydra_downloads::layout::is_active_like);
                // Remove files targets the Hydra download, else the Steam install
                let remove_target = has_files || super::option_actions::has_steam_target();
                let can_remove_files = !o.deleting && !downloading && remove_target;
                let signed_in = app::api().is_logged_in();
                let has_achievements = self
                    .achievements
                    .as_ref()
                    .is_some_and(|list| list.iter().any(|a| a.unlocked));
                let can_reset_achievements = self.can_reset_achievements(o.deleting);
                let play_time = {
                    // the displayed playtime
                    let ms: f64 = [
                        "playTimeInMilliseconds",
                        "steamPlayTimeInMilliseconds",
                        "epicPlayTimeInMilliseconds",
                    ]
                    .iter()
                    .map(|k| game.get(*k).and_then(Value::as_f64).unwrap_or(0.0).max(0.0))
                    .sum();
                    let minutes = ms / 60_000.0;
                    if minutes < 120.0 {
                        tr_with(
                            "game_details.amount_minutes",
                            &[("amount", format!("{minutes:.0}").into())],
                        )
                    } else {
                        tr_with(
                            "game_details.amount_hours",
                            &[(
                                "amount",
                                app::i18n().format_number((minutes / 60.0).round()).into(),
                            )],
                        )
                    }
                };
                let danger = |id: &'static str, label: SharedString| {
                    button(id, ButtonTheme::Danger).label(label)
                };
                let achievements_description = if !signed_in {
                    tr("game_details.danger_achievements_sign_in")
                } else if !has_achievements {
                    tr("game_details.danger_achievements_none")
                } else {
                    tr("game_details.danger_achievements_description")
                };
                let files_description = if downloading {
                    tr("game_details.danger_files_downloading")
                } else if !remove_target {
                    tr("game_details.danger_files_none")
                } else {
                    tr("game_details.danger_files_description")
                };
                let mut rows = vec![
                    danger_row(
                        tr("game_details.danger_playtime_label"),
                        tr_with(
                            "game_details.danger_playtime_description",
                            &[("time", play_time.to_string().into())],
                        ),
                        false,
                        warning_button(
                            "options-update-playtime",
                            tr("game_details.danger_change"),
                            cx.listener(|page: &mut GamePage, _, _, cx| {
                                page.open_playtime(super::playtime::Kind::Update, cx)
                            }),
                        ),
                    ),
                    danger_row(
                        tr("game_details.danger_reset_playtime_label"),
                        tr("game_details.danger_reset_playtime_description"),
                        false,
                        danger("options-reset-playtime", tr("game_details.danger_reset")).on_click(
                            cx.listener(|page: &mut GamePage, _, _, cx| {
                                page.open_playtime(super::playtime::Kind::Reset, cx)
                            }),
                        ),
                    ),
                ];
                if !custom {
                    rows.push(danger_row(
                        tr("game_details.danger_achievements_label"),
                        achievements_description,
                        !can_reset_achievements,
                        danger(
                            "options-reset-achievements",
                            tr("game_details.danger_reset"),
                        )
                        .disabled(!can_reset_achievements)
                        .on_click(cx.listener(
                            |page: &mut GamePage, _, _, cx| page.open_reset_achievements(cx),
                        )),
                    ));
                    rows.push(danger_row(
                        tr("game_details.danger_files_label"),
                        files_description,
                        !can_remove_files,
                        danger("options-remove-files", tr("game_details.danger_remove"))
                            .disabled(!can_remove_files)
                            .on_click(
                                cx.listener(|page: &mut GamePage, _, _, cx| page.remove_files(cx)),
                            ),
                    ));
                }
                rows.push(danger_row(
                    tr("game_details.danger_library_label"),
                    tr("game_details.danger_library_description"),
                    o.deleting,
                    danger("options-remove", tr("game_details.danger_remove"))
                        .disabled(o.deleting)
                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                            page.remove_from_library(cx)
                        })),
                ));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    // the title 16px bold; the description 13px at 65%
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::BODY))
                                    .child(tr("game_details.danger_zone_section_title")),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::with_alpha(hex(theme::BODY), 0.65))
                                    .child(tr("game_details.danger_zone_section_description")),
                            ),
                    )
                    // the table: 8px under the header, rows split by a line
                    .child(div().mt(px(8.)).flex().flex_col().children(
                        rows.into_iter().enumerate().map(|(i, row)| {
                            row.when(i > 0, |r| r.border_t_1().border_color(white(0.06)))
                        }),
                    ))
                    // my screenshots (the SCREENSHOTS flag)
                    .when(my_screenshots, |d| {
                        d.child(super::my_screenshots::section(
                            &o.shop,
                            &o.object_id,
                            cx.entity().downgrade(),
                        ))
                    })
                    .into_any_element()
            }
        };
        let body = div()
            .min_h(px(520.))
            .flex()
            .child(sidebar)
            .child(
                div()
                    .id("options-panel")
                    .flex_1()
                    .min_w_0()
                    .p(px(20.))
                    .child(panel),
            )
            .into_any_element();
        let _ = window;
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "game-options",
            ModalSpec {
                title: o.title.clone().into(),
                description: None,
                large: true,
                no_padding: true,
                count: None,
            },
            &o.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_options(cx));
            },
        ))
    }
}

/// The General tab's sections, 20px apart, each after the first under a
/// thin line with 20px above its content.
fn general_panel(sections: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        .children(sections.into_iter().enumerate().map(|(i, section)| {
            if i == 0 {
                section
            } else {
                div()
                    .border_t_1()
                    .border_color(white(0.06))
                    .pt(px(20.))
                    .child(section)
                    .into_any_element()
            }
        }))
        .into_any_element()
}

/// A General tab row's button (a row's buttons, the disc actions): the
/// buttons share the row's line (flex 1 1 auto) with 12px sides and at
/// least 6.5rem, long labels give up space first and end in "…"
/// (`label_truncated`); the title shows the whole label on hover. `icon`
/// is the leading glyph's size, if any.
///
/// A button's flex base size is its content (the label, the icon and the
/// 8px gap, the 12px sides and the border), with min-width only clamping
/// the hypothetical size, so short labels grow from their own width
/// ("Desktop" 261px, "Start Menu" 279px in a 548px row). Taffy clamps
/// a content flex basis by the min width, which would give every short
/// label the same 104px start: the basis is measured here instead.
pub(super) fn row_button(
    el: gpui::Stateful<gpui::Div>,
    label: SharedString,
    icon: Option<f32>,
    window: &mut Window,
) -> AnyElement {
    let run = window.text_style().to_run(label.len());
    let text_w = f32::from(
        window
            .text_system()
            .shape_line(label.clone(), px(theme::BUTTON_SIZE), &[run])
            .width,
    );
    let basis = text_w + icon.map_or(0.0, |size| size + 8.0) + 2.0 * 12.0 + 2.0;
    crate::components::title_tip::title(
        el.flex_auto()
            .flex_basis(px(basis))
            .min_w(px(104.))
            .px(px(12.))
            .overflow_hidden()
            .whitespace_nowrap(),
        label,
    )
    .into_any_element()
}

/// A danger zone row: the label (160px, bold 14px), what it does (13px at
/// 65%) and its action (104px wide); a disabled row dims its texts to .55.
fn danger_row(
    label: SharedString,
    description: SharedString,
    disabled: bool,
    action: gpui::Stateful<gpui::Div>,
) -> gpui::Div {
    let dim = |d: gpui::Div| d.when(disabled, |d| d.opacity(0.55));
    div()
        .py(px(14.))
        .flex()
        .items_center()
        .gap(px(16.))
        .child(dim(div()
            .w(px(160.))
            .flex_none()
            .text_size(px(14.))
            .font_weight(FontWeight::BOLD)
            .child(label)))
        .child(dim(div()
            .flex_1()
            .min_w_0()
            .text_size(px(13.))
            .text_color(theme::with_alpha(hex(theme::BODY), 0.65))
            .child(description)))
        .child(div().flex_none().child(action.w(px(104.)).justify_center()))
}

/// The danger zone's Change playtime (the warning button): the outline
/// button's box (40px, 8px 16px, radius 8, 1px border, 0.2s, .7 while
/// pressed) in the warning colors of the change playtime modal it opens:
/// the warning color at .1 on a .3 border, .18 under the pointer.
fn warning_button(
    id: &'static str,
    label: SharedString,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let warning = hex(theme::WARNING);
    crate::components::focus::keyboard_button(
        div()
            .id(id)
            .min_h(px(40.))
            .px(px(16.))
            .py(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::with_alpha(warning, 0.3))
            .bg(theme::with_alpha(warning, 0.1))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .cursor_pointer()
            .transitions(|t| {
                t.bg(millis(200).with_easing(ease))
                    .border_color(millis(200).with_easing(ease))
                    .opacity(millis(200).with_easing(ease))
            })
            .hover(move |s| s.bg(theme::with_alpha(warning, 0.18)))
            .active(|s| s.opacity(theme::ACTIVE_OPACITY))
            .child(
                div()
                    .text_size(px(theme::BUTTON_SIZE))
                    .whitespace_nowrap()
                    .text_color(warning)
                    .child(label),
            )
            .on_click(on_click),
    )
}

/// Shows a file in its folder, or opens a folder, in the file manager.
pub fn reveal(path: &Path) {
    if hydra_core::test_mode::block("reveal in the file manager") {
        let _ = path;
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = if path.is_file() {
            let target = path.to_string_lossy().replace('/', "\\");
            hydra_core::process::command("explorer")
                .raw_arg(format!("/select,\"{target}\""))
                .spawn()
        } else {
            hydra_core::process::command("explorer").arg(path).spawn()
        };
    }
    #[cfg(not(windows))]
    {
        let target = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = hydra_core::process::command("xdg-open").arg(target).spawn();
    }
}
