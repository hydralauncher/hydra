//! The game settings' Launch tab: the executable (or a classic's discs),
//! the Steam / Epic playtime opt-in, the shortcuts and the launch options.
//!
//! Writes: the launch options (500ms after typing stops, and on blur), the
//! executable path (unless another game uses it), Hydra playtime: the local
//! game record, then the library reloads. Shortcuts write the desktop, the
//! Start Menu or Steam's shortcuts.vdf: wired, never pressed in tests.

use std::time::Duration;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use hydra_bp_data::toast::ToastOptions;
use hydra_bp_nav::{FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;
use serde_json::{Value, json};

use super::{Access, Flow, GameSettingsModal, handler, settings_section, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::{ease_in_out_200, toast};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;

pub const PRIMARY_CONTROL_ID: &str = "game-launch-settings-primary-control";
const OPTIONS_INPUT_ID: &str = "game-launch-settings-options-input";
const OPTIONS_CLEAR_ID: &str = "game-launch-settings-options-clear";
const SHORTCUT_DESKTOP_ID: &str = "game-launch-settings-shortcut-desktop";
const SHORTCUT_STEAM_ID: &str = "game-launch-settings-shortcut-steam";
const SHORTCUT_START_MENU_ID: &str = "game-launch-settings-shortcut-start-menu";
const EXEC_PATH_SELECT_ID: &str = "game-launch-settings-exec-path-select";
const EXEC_PATH_CLEAR_ID: &str = "game-launch-settings-exec-path-clear";
const HYDRA_PLAYTIME_ID: &str = "game-launch-settings-hydra-playtime";

/// The launch tab's state (and the tab's own pickers).
#[derive(Default)]
pub struct LaunchState {
    /// The launch options field (the input's own text).
    launch_options: Option<InputState>,
    _launch_options_changed: Option<Subscription>,
    /// The launch options last written.
    persisted: String,
    /// Bumped on every edit: a debounce that finds it moved is stale.
    debounce: u64,
    /// The input had the keyboard last frame (its blur persists).
    input_focused: bool,
    steam_shortcut_exists: bool,
    creating_steam_shortcut: bool,
    /// Bumped on every open: late answers of an older session are dropped.
    session: u64,
    pub(super) exec_picker_open: bool,
    /// The recompilation port the open question is about.
    port_to_remove: Option<PortRemoval>,
    port_motion: crate::big_picture::components::modal::ModalMotion,
}

/// A recompilation port about to be removed from its game. A `linked` one
/// lives in the player's own folder: it is unlinked and nothing in the folder
/// is deleted. Any other was installed by Hydra and is uninstalled.
#[derive(Clone)]
struct PortRemoval {
    port: hydra_emulators::recompilation::Ref,
    label: String,
    linked: bool,
}

/// Asks to remove a port, once a worker has read whether it is linked.
fn ask_port_removal(
    access: Access,
    object_id: &str,
    slug: &str,
    label: String,
    cx: &mut gpui::App,
) {
    let Some(port) = hydra_emulators::recompilation::Ref::parse(object_id, slug) else {
        return;
    };
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    let checked = port.clone();
    update(access, cx, move |m, _| {
        let session = m.launch.session;
        crate::ui_thread::spawn(
            "bp-recompilation-linked",
            move || hydra_emulators::recompilation::install_state(&db, &checked, &downloads).linked,
            move |linked, cx| {
                update(access, cx, |m, _| {
                    // the settings were closed, or opened for another game
                    if m.launch.session == session && m.visible() {
                        m.launch.open_port_removal(PortRemoval {
                            port,
                            label,
                            linked,
                        });
                    }
                })
            },
        );
    });
}

/// Unlinks or uninstalls the port, tells the result, reloads the library.
fn remove_port(removal: PortRemoval) {
    let PortRemoval {
        port,
        label,
        linked,
    } = removal;
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    crate::ui_thread::spawn(
        "bp-recompilation-remove",
        move || {
            if linked {
                hydra_emulators::recompilation::unlink(&db, &port, &downloads)
            } else {
                hydra_emulators::recompilation::uninstall(&db, &port, &downloads)
            }
        },
        move |result, cx| {
            let reason = result.reason.as_deref();
            if result.ok {
                let done = if result.folder_missing {
                    "recompilation.removed_folder_missing"
                } else if linked {
                    "recompilation.unlink_done"
                } else {
                    "recompilation.uninstall_done"
                };
                toast::show_success(
                    tr_with(done, &[("name", label.as_str().into())]).to_string(),
                    Default::default(),
                    cx,
                );
            } else if reason != Some("not_installed") {
                // a running or installing port isn't a failure
                if !matches!(reason, Some("running" | "already_installing")) {
                    log::error!(
                        "Failed to remove recompilation: {}",
                        reason.unwrap_or_default()
                    );
                }
                let failed = if linked {
                    "recompilation.unlink_failed"
                } else {
                    "recompilation.uninstall_failed"
                };
                toast::show_error(tr(failed).to_string(), Default::default(), cx);
            }
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
        },
    );
}

impl LaunchState {
    fn open_port_removal(&mut self, removal: PortRemoval) {
        self.port_to_remove = Some(removal);
        self.port_motion
            .set_visible(true, std::time::Instant::now());
    }

    fn close_port_removal(&mut self) {
        self.port_motion
            .set_visible(false, std::time::Instant::now());
    }

    /// The launch tab's `ConfirmationModal` for a recompilation port: the main
    /// window's unlink or uninstall question. Uninstalling deletes files:
    /// tests confirm it on sample folders only.
    pub(super) fn render_port_confirmation(&mut self, access: Access, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        if !self.port_motion.mounted(std::time::Instant::now()) {
            return;
        }
        let Some(removal) = self.port_to_remove.clone() else {
            return;
        };
        let (title, description, confirm) = if removal.linked {
            (
                "recompilation.unlink_title",
                "recompilation.unlink_description",
                "recompilation.unlink",
            )
        } else {
            (
                "recompilation.uninstall_title",
                "recompilation.uninstall_description",
                "recompilation.uninstall",
            )
        };
        let linked = removal.linked;
        let exact = crate::big_picture::components::exact;
        let modal = ConfirmationModal {
            layer_id: "game-launch-settings-port-removal".into(),
            title: exact(&tr_with(title, &[("name", removal.label.as_str().into())])),
            description: exact(&tr(description)),
            confirm_label: exact(&tr(confirm)),
            cancel_label: exact(&tr("recompilation.cancel")),
            on_close: Handler::new(move |_, cx| {
                update(access, cx, |m, _| m.launch.close_port_removal())
            }),
            on_confirm: Handler::new(move |_, cx| {
                update(access, cx, |m, _| m.launch.close_port_removal());
                remove_port(removal.clone());
            }),
            loading: false,
            danger: !linked,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.port_motion, window);
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }
}

impl LaunchState {
    pub(super) fn open(
        &mut self,
        access: Access,
        game: &LibraryGame,
        cx: &mut Context<BigPicture>,
    ) {
        self.session += 1;
        let options = game.str("launchOptions").unwrap_or_default().to_string();
        let input = InputState::new(cx);
        input.set_value(&options, cx);
        self.persisted = options;
        self._launch_options_changed = Some(cx.subscribe(
            &input.text,
            move |root: &mut BigPicture, _, _: &gpui_elements::editable_text::TextChanged, cx| {
                access(root).launch.schedule_persist(access, cx);
                cx.notify();
            },
        ));
        self.launch_options = Some(input);
        self.input_focused = false;
        self.exec_picker_open = false;
        self.creating_steam_shortcut = false;
        // whether the Steam shortcut exists (not for custom games)
        self.steam_shortcut_exists = false;
        if game.shop() != "custom" {
            let (shop, object_id, session) = (
                game.shop().to_string(),
                game.object_id().to_string(),
                self.session,
            );
            let handles = crate::services::steam_shortcuts::Handles::take();
            crate::ui_thread::spawn(
                "bp-steam-shortcut-check",
                move || {
                    crate::services::steam_shortcuts::check_blocking(
                        handles.as_ref(),
                        &shop,
                        &object_id,
                    )
                },
                move |exists: bool, cx| {
                    update(access, cx, |m, _| {
                        if m.launch.session == session {
                            m.launch.steam_shortcut_exists = exists;
                        }
                    })
                },
            );
        }
    }

    /// The modal closes: the pending debounce is dropped (the input's blur
    /// has written the edit already).
    pub(super) fn close(&mut self, _access: Access, _cx: &mut Context<BigPicture>) {
        self.debounce += 1;
    }

    fn value(&self, cx: &gpui::App) -> String {
        self.launch_options
            .as_ref()
            .map(|i| i.value(cx))
            .unwrap_or_default()
    }

    /// The debounce effect: 500ms after the last change, persist.
    fn schedule_persist(&mut self, access: Access, cx: &mut Context<BigPicture>) {
        self.debounce += 1;
        if self.value(cx) == self.persisted {
            return;
        }
        let ticket = self.debounce;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = this.update(cx, |root: &mut BigPicture, cx| {
                let modal = access(root);
                if modal.launch.debounce == ticket && modal.visible() {
                    modal
                        .launch
                        .persist(&modal.shop.clone(), &modal.object_id.clone(), cx);
                }
            });
        })
        .detach();
    }

    /// Writes the launch options (whitespace only is null), then reloads
    /// the library.
    fn persist(&mut self, shop: &str, object_id: &str, cx: &mut Context<BigPicture>) {
        self.debounce += 1;
        let value = self.value(cx);
        if value == self.persisted {
            return;
        }
        let key = hydra_db::keys::game(shop, object_id);
        let written =
            hydra_core::library_actions::update_game_record(&crate::app::db(), &key, |game| {
                game.insert(
                    "launchOptions".into(),
                    if value.trim().is_empty() {
                        Value::Null
                    } else {
                        json!(value)
                    },
                );
            });
        match written {
            Ok(_) => {
                self.persisted = value;
                crate::big_picture::library::reload(cx);
            }
            Err(error) => {
                log::error!("Failed to save the launch options: {error}");
                toast::show_error(
                    tr("game_details.edit_game_modal_failed"),
                    ToastOptions::default(),
                    cx,
                )
            }
        }
    }

    pub(super) fn render(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        top: f32,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        // the sections' width inside the tab's 24px padding
        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        // the input's blur writes the launch options
        let focused = self
            .launch_options
            .as_ref()
            .is_some_and(|i| i.focus.is_focused(window));
        if self.input_focused && !focused {
            self.persist(game.shop(), game.object_id(), cx);
        }
        self.input_focused = focused;

        let shop = game.shop();
        let discs = game
            .get("discs")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let steam_imported =
            shop == "steam" && game.get("hasActiveSteamImport") == Some(&json!(true));
        let epic_imported = shop == "epic" && game.get("hasActiveEpicImport") == Some(&json!(true));
        Group::vertical("game-launch-settings-tab")
            .generated()
            .scope(|| {
                let first = if shop == "launchbox" {
                    self.discs_section(access, game, width, &mut flow, window)
                } else {
                    executable_section(access, game, width, &mut flow, window)
                };
                let playtime = (steam_imported || epic_imported).then(|| {
                    flow.advance(16.);
                    playtime_section(
                        access,
                        game,
                        if epic_imported { "epic" } else { "steam" },
                        width,
                        &mut flow,
                        window,
                    )
                });
                let shortcuts = (shop != "launchbox" || discs > 0 || self.steam_shortcut_exists)
                    .then(|| {
                        flow.advance(16.);
                        self.shortcut_section(access, game, discs, width, &mut flow, window)
                    });
                flow.advance(16.);
                let options = self.launch_options_section(access, width, &mut flow, cx, window);
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .w_full()
                    .min_w_0()
                    .p(px(theme::spacing(6.)))
                    .child(nav::elements::region_probe("game-launch-settings-tab"))
                    .child(first)
                    .children(playtime)
                    .children(shortcuts)
                    .child(options)
                    .into_any_element()
            })
    }

    /// The shortcuts section.
    fn shortcut_section(
        &self,
        access: Access,
        game: &LibraryGame,
        discs: usize,
        width: f32,
        flow: &mut Flow,
        window: &mut Window,
    ) -> AnyElement {
        let can_create = game.shop() != "launchbox" || discs > 0;
        let custom = game.shop() == "custom";
        let left_to = |id: &str| FocusOverrides {
            left: Some(FocusOverrideTarget::item(id)),
            ..FocusOverrides::default()
        };
        let row = Group::horizontal("game-launch-settings-shortcuts-row")
            .generated()
            .scope(|| {
                let desktop = can_create.then(|| {
                    Button::new(SHORTCUT_DESKTOP_ID, tr("game_details.create_shortcut"))
                        .variant(Variant::Secondary)
                        .fill()
                        .icon("monitor-lucide-16", 16.)
                        .on_click(handler(access, move |m, _, cx| {
                            create_shortcut(&m.shop, &m.object_id, Location::Desktop, cx)
                        }))
                        .render(window)
                });
                let steam = if custom {
                    None
                } else if self.steam_shortcut_exists {
                    let mut b =
                        Button::new(SHORTCUT_STEAM_ID, tr("game_details.delete_steam_shortcut"))
                            .variant(Variant::Danger)
                            .fill()
                            .loading(self.creating_steam_shortcut)
                            .icon_asset("steam-logo", 20.)
                            .on_click(handler(access, move |m, _, cx| {
                                steam_shortcut_action(access, m, false, cx)
                            }));
                    if can_create {
                        b = b.navigation_overrides(left_to(SHORTCUT_DESKTOP_ID));
                    }
                    Some(b.render(window))
                } else if can_create {
                    Some(
                        Button::new(SHORTCUT_STEAM_ID, tr("game_details.create_steam_shortcut"))
                            .variant(Variant::Secondary)
                            .fill()
                            .loading(self.creating_steam_shortcut)
                            .icon_asset("steam-logo", 20.)
                            .on_click(handler(access, move |m, _, cx| {
                                steam_shortcut_action(access, m, true, cx)
                            }))
                            .navigation_overrides(left_to(SHORTCUT_DESKTOP_ID))
                            .render(window),
                    )
                } else {
                    None
                };
                let start_menu = (can_create && cfg!(windows)).then(|| {
                    Button::new(
                        SHORTCUT_START_MENU_ID,
                        tr("game_details.create_start_menu_shortcut"),
                    )
                    .variant(Variant::Secondary)
                    .fill()
                    .on_click(handler(access, move |m, _, cx| {
                        create_shortcut(&m.shop, &m.object_id, Location::StartMenu, cx)
                    }))
                    .navigation_overrides(left_to(if custom {
                        SHORTCUT_DESKTOP_ID
                    } else {
                        SHORTCUT_STEAM_ID
                    }))
                    .render(window)
                });
                div()
                    .relative()
                    .flex()
                    .gap(px(16.))
                    .w_full()
                    .child(nav::elements::region_probe(
                        "game-launch-settings-shortcuts-row",
                    ))
                    .children(desktop)
                    .children(steam)
                    .children(start_menu)
            });
        settings_section(
            tr("game_details.shortcuts_section_title"),
            tr("game_details.shortcuts_section_description"),
            width,
            flow,
            44.,
            content(row),
            window,
        )
        .into_any_element()
    }

    /// The launch options section.
    fn launch_options_section(
        &self,
        access: Access,
        width: f32,
        flow: &mut Flow,
        cx: &mut Context<BigPicture>,
        window: &mut Window,
    ) -> AnyElement {
        let empty = self.value(cx).trim().is_empty();
        let row = Group::horizontal("game-launch-settings-launch-options-row")
            .generated()
            .scope(|| {
                let input = self.launch_options.as_ref().map(|state| {
                    div().flex_1().min_w_0().child(
                        Input {
                            state,
                            focus_id: OPTIONS_INPUT_ID,
                            placeholder: tr("game_details.launch_options_placeholder"),
                            icon_left: None,
                            navigation_overrides: None,
                            collapsed: false,
                        }
                        .render(window),
                    )
                });
                let clear = Button::new(OPTIONS_CLEAR_ID, tr("big_picture.clear_launch_args"))
                    .variant(Variant::Danger)
                    .icon("trash-lucide-16", 16.)
                    .disabled(empty)
                    .on_click(handler(access, move |m, _, cx| {
                        // clear: the debounce writes it
                        if let Some(input) = &m.launch.launch_options {
                            input.set_value("", cx);
                        }
                    }))
                    .navigation_overrides(FocusOverrides {
                        left: Some(FocusOverrideTarget::item(OPTIONS_INPUT_ID)),
                        ..FocusOverrides::default()
                    })
                    .render(window);
                div()
                    .relative()
                    .flex()
                    .items_end()
                    .gap(px(16.))
                    .w_full()
                    .min_w_0()
                    .child(nav::elements::region_probe(
                        "game-launch-settings-launch-options-row",
                    ))
                    .children(input)
                    .child(clear)
            });
        // launch_options_description_linux (with <code>%command%</code>) on Linux
        let description = if cfg!(target_os = "linux") {
            tr("game_details.launch_options_description_linux")
        } else {
            tr("game_details.launch_options_description")
        };
        settings_section(
            tr("game_details.launch_options"),
            description,
            width,
            flow,
            44.,
            content(row),
            window,
        )
        .into_any_element()
    }
}

/// A section's content column.
fn content(child: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .min_w_0()
        .child(child)
}

/// The executable section.
fn executable_section(
    access: Access,
    game: &LibraryGame,
    width: f32,
    flow: &mut Flow,
    window: &mut Window,
) -> AnyElement {
    let path = game
        .executable_path()
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let pointer = nav::pointer_events();
    let row = Group::horizontal("game-launch-settings-exec-path-group")
        .generated()
        .scope(|| {
            let open = handler(access, move |m, _, cx| m.open_exec_picker(cx));
            let focus_visible = nav::is_focus_visible(PRIMARY_CONTROL_ID);
            // the executable path button
            let field = FocusItem::new(PRIMARY_CONTROL_ID)
                .primary(open.clone())
                .on_click(open)
                .wrap(
                    div()
                        .id(PRIMARY_CONTROL_ID)
                        .flex()
                        .items_center()
                        .flex_1()
                        .w_full()
                        .min_w_0()
                        .h(px(44.))
                        .py(px(theme::spacing(2.)))
                        .px(px(theme::spacing(4.)))
                        .rounded(px(theme::spacing(2.)))
                        .border_1()
                        .border_color(if focus_visible {
                            theme::white(0.6)
                        } else {
                            theme::secondary_border()
                        })
                        .bg(theme::background())
                        .text_color(if path.is_some() {
                            theme::text()
                        } else {
                            theme::text_secondary()
                        })
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .transitions(|t| t.border_color(ease_in_out_200()))
                        .when(pointer, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.border_color(theme::white(0.6)))
                        })
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(SharedString::from(path.clone().unwrap_or_else(|| {
                                    tr("game_details.no_executable_selected").to_string()
                                }))),
                        ),
                );
            let to_field = FocusOverrides {
                left: Some(FocusOverrideTarget::item(PRIMARY_CONTROL_ID)),
                ..FocusOverrides::default()
            };
            let action = if path.is_some() {
                Button::new(EXEC_PATH_CLEAR_ID, tr("big_picture.clear_executable_path"))
                    .variant(Variant::Danger)
                    .icon("trash-lucide-16", 16.)
                    .on_click(handler(access, move |m, _, cx| {
                        clear_executable_path(access, &m.shop, &m.object_id, cx)
                    }))
                    .navigation_overrides(to_field)
            } else {
                Button::new(
                    EXEC_PATH_SELECT_ID,
                    tr("big_picture.select_executable_path"),
                )
                .variant(Variant::Secondary)
                .icon("folder-open-lucide-16", 16.)
                .on_click(handler(access, move |m, _, cx| m.open_exec_picker(cx)))
                .navigation_overrides(to_field)
            };
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(16.))
                .w_full()
                .child(nav::elements::region_probe(
                    "game-launch-settings-exec-path-group",
                ))
                .child(field)
                .child(action.render(window))
        });
    settings_section(
        tr("game_details.executable_section_title"),
        tr("game_details.executable_section_description"),
        width,
        flow,
        44.,
        content(row),
        window,
    )
    .into_any_element()
}

/// The playtime section (`source` "steam" or "epic").
fn playtime_section(
    access: Access,
    game: &LibraryGame,
    source: &str,
    width: f32,
    flow: &mut Flow,
    window: &Window,
) -> AnyElement {
    let non_steam = source == "steam"
        && crate::services::steam_executable_check::is_non_steam_executable(&game.0);
    let enabled = game.get("enableHydraPlaytimeTracking") == Some(&json!(true));
    // the block checkbox: 8px padding around the 16px label (and the
    // tooltip's lines at 1.4)
    let checkbox_h = if non_steam {
        let text = tr("game_details.steam_playtime_non_steam_executable_tooltip");
        let lines = super::line_count(&text, 14., width - 40., window);
        32. + lines as f32 * super::chromium_line(19.6)
    } else {
        32.
    };
    let mut checkbox = Checkbox::new(HYDRA_PLAYTIME_ID, non_steam || enabled)
        .label(tr("game_details.enable_hydra_playtime_tracking"))
        .block(true)
        .disabled(non_steam);
    if non_steam {
        checkbox = checkbox.secondary_text(tr(
            "game_details.steam_playtime_non_steam_executable_tooltip",
        ));
    }
    let checkbox = checkbox.on_change(move |checked, _, cx| {
        if non_steam {
            return;
        }
        update(access, cx, |m, cx| {
            set_hydra_playtime_enabled(&m.shop, &m.object_id, checked, cx)
        });
    });
    settings_section(
        tr(&format!("game_details.{source}_playtime_tracking_title")),
        tr(&format!(
            "game_details.{source}_playtime_tracking_description"
        )),
        width,
        flow,
        checkbox_h,
        content(checkbox.render()),
        window,
    )
    .into_any_element()
}

/// Turns Hydra playtime tracking on or off for the game.
fn set_hydra_playtime_enabled(
    shop: &str,
    object_id: &str,
    enabled: bool,
    cx: &mut Context<BigPicture>,
) {
    let key = hydra_db::keys::game(shop, object_id);
    match hydra_core::library_actions::update_game_record(&crate::app::db(), &key, |game| {
        game.insert("enableHydraPlaytimeTracking".into(), json!(enabled));
    }) {
        Ok(_) => {
            if enabled {
                crate::services::games::enable_hydra_playtime_for_running_session(&key);
            }
            crate::big_picture::library::reload(cx);
        }
        Err(error) => {
            log::error!("Failed to update Hydra playtime tracking: {error}");
            toast::show_error(
                tr("game_details.steam_playtime_tracking_error"),
                ToastOptions::default(),
                cx,
            )
        }
    }
}

/// A picked executable: refuse a path another game uses, else write it
/// and reload the library.
pub(super) fn process_exec_path(
    shop: &str,
    object_id: &str,
    path: String,
    cx: &mut Context<BigPicture>,
) {
    let key = hydra_db::keys::game(shop, object_id);
    // a path another game uses
    let in_use = crate::app::db()
        .entries::<Value>(hydra_db::keys::GAMES)
        .unwrap_or_default()
        .into_iter()
        .find(|(other, game)| {
            *other != key
                && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
                && game.get("executablePath").and_then(Value::as_str) == Some(path.as_str())
        });
    if let Some((_, other)) = in_use {
        let title = other
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        toast::show_error(
            tr_with(
                "game_details.executable_path_in_use",
                &[("game", title.as_str().into())],
            ),
            ToastOptions::default(),
            cx,
        );
        return;
    }
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    cx.defer(move |cx| {
        crate::services::installer::update_executable_path(
            &shop,
            &object_id,
            Some(path),
            cx,
            crate::big_picture::library::reload,
        );
    });
}

/// Clears the executable path.
fn clear_executable_path(
    _access: Access,
    shop: &str,
    object_id: &str,
    cx: &mut Context<BigPicture>,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    cx.defer(move |cx| {
        crate::services::installer::update_executable_path(
            &shop,
            &object_id,
            None,
            cx,
            crate::big_picture::library::reload,
        );
    });
}

use crate::services::game_shortcuts::Location;

/// Creates a shortcut at `location` on a worker, then the toast.
fn create_shortcut(shop: &str, object_id: &str, location: Location, _cx: &mut Context<BigPicture>) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let handles = (Some(crate::app::db()), Some(crate::app::api()));
    crate::ui_thread::spawn(
        "bp-create-shortcut",
        move || {
            crate::services::game_shortcuts::create(&handles, &shop, &object_id, location)
                .map(|_| ())
        },
        |result, cx| match result {
            Ok(()) => toast::show_success(
                tr("game_details.create_shortcut_success"),
                ToastOptions::default(),
                cx,
            ),
            Err(error) => {
                log::error!("Failed to create shortcut: {error}");
                toast::show_error(
                    tr("game_details.create_shortcut_error"),
                    ToastOptions::default(),
                    cx,
                );
            }
        },
    );
}

/// Creates or deletes the Steam shortcut: loading, the action, the toast
/// with "you might need to restart Steam", the new state, the library
/// reload.
fn steam_shortcut_action(
    access: Access,
    m: &mut GameSettingsModal,
    create: bool,
    _cx: &mut Context<BigPicture>,
) {
    if m.shop == "custom" || m.launch.creating_steam_shortcut {
        return;
    }
    m.launch.creating_steam_shortcut = true;
    let (shop, object_id, session) = (m.shop.clone(), m.object_id.clone(), m.launch.session);
    let handles = crate::services::steam_shortcuts::Handles::take();
    crate::ui_thread::spawn(
        "bp-steam-shortcut",
        move || {
            if create {
                crate::services::steam_shortcuts::create_blocking(
                    handles.as_ref(),
                    &shop,
                    &object_id,
                    false,
                )
                .map(|_| ())
            } else {
                crate::services::steam_shortcuts::delete_blocking(
                    handles.as_ref(),
                    &shop,
                    &object_id,
                )
                .map(|_| ())
            }
        },
        move |result, cx| {
            if let Err(error) = &result {
                if create {
                    log::error!("Failed to create Steam shortcut: {error}");
                } else {
                    log::error!("Failed to delete Steam shortcut: {error}");
                }
            }
            let ok = result.is_ok();
            if ok {
                toast::show_success(
                    tr(if create {
                        "game_details.create_shortcut_success"
                    } else {
                        "game_details.delete_shortcut_success"
                    }),
                    ToastOptions {
                        message: Some(
                            tr("game_details.you_might_need_to_restart_steam").to_string(),
                        ),
                        ..ToastOptions::default()
                    },
                    cx,
                );
            } else {
                toast::show_error(
                    tr(if create {
                        "game_details.create_shortcut_error"
                    } else {
                        "game_details.delete_shortcut_error"
                    }),
                    ToastOptions::default(),
                    cx,
                );
            }
            update(access, cx, |m, cx| {
                if m.launch.session == session {
                    if ok {
                        m.launch.steam_shortcut_exists = create;
                    }
                    m.launch.creating_steam_shortcut = false;
                }
                crate::big_picture::library::reload(cx);
            });
        },
    );
}

// ---- the classics discs section ----

const ADD_DISC_FILE_ID: &str = "game-launch-settings-add-disc-file";
const ADD_DISC_EXECUTABLE_ID: &str = "game-launch-settings-add-disc-executable";
const EMPTY_ADD_EXECUTABLE_ID: &str = "game-launch-settings-empty-add-executable";
const DONT_ASK_DISC_ID: &str = "game-launch-settings-dont-ask-disc";

/// Applies a disc patch to the game's record, then the library reload.
/// Local records only; tests never press the controls.
pub(super) fn patch_discs(
    shop: &str,
    object_id: &str,
    patch: hydra_emulators::discs::DiscPatch,
    _cx: &mut gpui::App,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "bp-classics-disc-update",
        move || hydra_emulators::discs::update_classics_disc(&db, &shop, &object_id, patch),
        |result, cx| {
            if let Err(e) = result {
                log::error!("updateClassicsDisc failed: {e}");
            }
            crate::big_picture::library::reload(cx);
        },
    );
}

/// The patch that adds the disc (or executable) at `path`, selected.
pub(super) fn added_disc_patch(
    game: &LibraryGame,
    path: String,
    executable: bool,
) -> hydra_emulators::discs::DiscPatch {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
    let label = if executable {
        hydra_emulators::discs::strip_extension(&name).to_string()
    } else {
        let discs: Vec<serde_json::Map<String, Value>> = game
            .get("discs")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
            .unwrap_or_default();
        hydra_emulators::discs::next_disc_label(&discs)
    };
    let mut disc = serde_json::Map::new();
    disc.insert("path".into(), json!(path));
    disc.insert("label".into(), json!(label));
    disc.insert("fileName".into(), json!(name));
    if executable {
        disc.insert("isExecutable".into(), json!(true));
    }
    hydra_emulators::discs::DiscPatch {
        add_disc: Some(disc),
        selected_disc_path: Some(Some(path)),
        ..Default::default()
    }
}

/// The disc picker's filters: the ROM extensions (RetroArch's, else the
/// emulator's), then all files.
pub(super) fn disc_picker_filters(
    platform: Option<&str>,
) -> Vec<hydra_core::file_explorer::FileFilter> {
    use hydra_emulators::known;
    let strip = |e: &&str| e.trim_start_matches('.').to_string();
    let extensions: Vec<String> =
        if let Some(retroarch) = known::platform_to_retroarch_platform(platform) {
            known::platform_rom_extensions(retroarch)
                .iter()
                .map(strip)
                .collect()
        } else if let Some(system) = known::platform_to_system(platform)
            && let Some(binary) = known::KNOWN_BINARIES.iter().find(|b| b.system == system)
        {
            binary.rom_extensions.iter().map(strip).collect()
        } else {
            vec!["*".into()]
        };
    vec![
        hydra_core::file_explorer::FileFilter {
            name: tr("game_details.rom_file").to_string(),
            extensions,
        },
        hydra_core::file_explorer::FileFilter {
            name: tr("game_details.all_files").to_string(),
            extensions: vec!["*".into()],
        },
    ]
}

/// A disc option's icon: the executable's file icon (TODO(core), the
/// phosphor File until then), the region's flag, else a disc; 24px.
fn disc_option_icon(disc: &crate::big_picture::modals::disc_selection::Disc) -> AnyElement {
    if disc.is_executable {
        return crate::big_picture::components::icon("file", 24., theme::text_secondary())
            .into_any_element();
    }
    match disc.region {
        Some(region) => gpui::img(gpui::SharedString::from(crate::emulation_saves::flag_path(
            region,
        )))
        .size(px(24.))
        .object_fit(gpui::ObjectFit::Contain)
        .into_any_element(),
        None => gpui::svg()
            .path(crate::assets::icon("disc-3-20"))
            .pixel_exact()
            .size(px(24.))
            .text_color(theme::text_secondary())
            .into_any_element(),
    }
}

/// An executable's file name without its extension, else the disc's label.
fn disc_label(disc: &crate::big_picture::modals::disc_selection::Disc) -> String {
    if disc.is_executable {
        hydra_emulators::discs::strip_extension(&disc.file_name).to_string()
    } else {
        disc.label.clone()
    }
}

/// A `DiscPatch` handler for the section's buttons.
fn disc_patch_handler(
    shop: &str,
    object_id: &str,
    patches: Vec<hydra_emulators::discs::DiscPatch>,
) -> crate::big_picture::nav::Handler {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    crate::big_picture::nav::Handler::new(move |_, cx| {
        for patch in patches.clone() {
            patch_discs(&shop, &object_id, patch, cx);
        }
    })
}

impl LaunchState {
    /// The classics discs section.
    fn discs_section(
        &self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        flow: &mut Flow,
        window: &mut Window,
    ) -> AnyElement {
        use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
        use crate::big_picture::modals::disc_selection::{Disc, discs_of};
        use hydra_emulators::discs::DiscPatch;
        let discs: Vec<Disc> = discs_of(&game.0);
        let selected_path = game.str("selectedDiscPath").map(str::to_string);
        let selected = discs
            .iter()
            .find(|d| Some(&d.path) == selected_path.as_ref())
            .or(discs.first())
            .cloned();
        let has_discs = !discs.is_empty();
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        // a row of buttons sharing the width, 16px apart
        let row = |buttons: Vec<AnyElement>| {
            div()
                .flex()
                .w_full()
                .gap(px(theme::spacing(4.)))
                .children(buttons)
                .into_any_element()
        };
        let add_disc = handler(access, |m, _, cx| m.open_disc_picker(false, cx));
        let add_executable = handler(access, |m, _, cx| m.open_disc_picker(true, cx));
        let (content, content_h) = Group::vertical("game-launch-settings-discs")
            .generated()
            .scope(|| {
                let mut children: Vec<AnyElement> = Vec::new();
                let mut content_h = 0.;
                if let Some(selected) = selected.as_ref().filter(|_| has_discs) {
                    let options = discs
                        .iter()
                        .map(|disc| {
                            let d = disc.clone();
                            DropdownOption::new(disc.path.clone(), disc_label(disc))
                                .description(disc.file_name.clone())
                                .icon_element(move || disc_option_icon(&d))
                        })
                        .collect();
                    let (s, o) = (shop.clone(), object_id.clone());
                    // select a disc
                    let select = DropdownSelect::new(
                        PRIMARY_CONTROL_ID,
                        selected.path.clone(),
                        options,
                        move |value, _, cx| {
                            let patch = DiscPatch {
                                selected_disc_path: Some(Some(value.to_string())),
                                ..Default::default()
                            };
                            patch_discs(&s, &o, patch, cx)
                        },
                    )
                    .width(width);
                    children.push(select.render(window));
                    content_h += 60.;
                } else {
                    // the placeholder field, then Add Disc / Executable
                    children.push(
                        div()
                            .flex()
                            .items_center()
                            .h(px(44.))
                            .px(px(16.))
                            .rounded(px(theme::spacing(2.)))
                            .border_1()
                            .border_color(theme::white(0.1))
                            .text_color(theme::text_secondary())
                            .text_size(px(14.))
                            .child(crate::big_picture::components::exact(&tr(
                                "game_details.no_discs_found",
                            )))
                            .into_any_element(),
                    );
                    let empty = Group::horizontal("game-launch-settings-discs-empty")
                        .generated()
                        .scope(|| {
                            row(vec![
                                Button::new(PRIMARY_CONTROL_ID, tr("game_details.add_disc"))
                                    .variant(Variant::Primary)
                                    .icon_asset("disc-3-20", 20.)
                                    .fill()
                                    .on_click(add_disc.clone())
                                    .render(window),
                                Button::new(
                                    EMPTY_ADD_EXECUTABLE_ID,
                                    tr("game_details.add_executable_option"),
                                )
                                .variant(Variant::Secondary)
                                .icon("file", 20.)
                                .fill()
                                .on_click(add_executable.clone())
                                .render(window),
                            ])
                        });
                    children.push(empty);
                    content_h += 44. + 16. + 44.;
                }
                if has_discs {
                    let add = Group::horizontal("game-launch-settings-discs-add")
                        .generated()
                        .scope(|| {
                            row(vec![
                                Button::new(ADD_DISC_FILE_ID, tr("game_details.add_disc"))
                                    .variant(Variant::Secondary)
                                    .icon_asset("disc-3-20", 20.)
                                    .fill()
                                    .on_click(add_disc.clone())
                                    .render(window),
                                Button::new(
                                    ADD_DISC_EXECUTABLE_ID,
                                    tr("game_details.add_executable_option"),
                                )
                                .variant(Variant::Secondary)
                                .icon("file", 20.)
                                .fill()
                                .on_click(add_executable.clone())
                                .render(window),
                            ])
                        });
                    children.push(add);
                    // a recompilation port asks to unlink or uninstall first (Remove
                    // All skips the ports: the main window's patch)
                    let remove_selected = selected.as_ref().map(|disc| {
                        let slug = game
                            .get("discs")
                            .and_then(Value::as_array)
                            .and_then(|list| {
                                list.iter().find(|d| {
                                    d.get("path").and_then(Value::as_str)
                                        == Some(disc.path.as_str())
                                })
                            })
                            .and_then(|d| d.get("recompilationSlug"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let handler = match slug {
                            Some(slug) => {
                                let (object_id, label) = (object_id.clone(), disc.label.clone());
                                Handler::new(move |_, cx| {
                                    ask_port_removal(access, &object_id, &slug, label.clone(), cx)
                                })
                            }
                            None => disc_patch_handler(
                                &shop,
                                &object_id,
                                vec![DiscPatch {
                                    remove_disc_path: Some(disc.path.clone()),
                                    ..Default::default()
                                }],
                            ),
                        };
                        Button::new(
                            "game-launch-settings-remove-selected-disc",
                            tr("game_details.remove_selected_disc"),
                        )
                        .variant(Variant::Danger)
                        .icon("trash-lucide-16", 16.)
                        .fill()
                        .on_click(handler)
                        .render(window)
                    });
                    let remove_all = Button::new(
                        "game-launch-settings-remove-all-discs",
                        tr("game_details.remove_all_discs"),
                    )
                    .variant(Variant::Danger)
                    .icon("trash-lucide-16", 16.)
                    .fill()
                    .on_click(disc_patch_handler(
                        &shop,
                        &object_id,
                        discs
                            .iter()
                            .map(|d| DiscPatch {
                                remove_disc_path: Some(d.path.clone()),
                                ..Default::default()
                            })
                            .collect(),
                    ))
                    .render(window);
                    let remove = Group::horizontal("game-launch-settings-discs-remove")
                        .generated()
                        .scope(|| row(remove_selected.into_iter().chain([remove_all]).collect()));
                    children.push(remove);
                    content_h += 16. + 44. + 16. + 44.;
                }
                if discs.len() > 1 {
                    let (s, o) = (shop.clone(), object_id.clone());
                    children.push(
                        Checkbox::new(DONT_ASK_DISC_ID, game.flag("dontAskDiscSelection"))
                            .label(tr("game_details.dont_ask_disc_again"))
                            .block(true)
                            .on_change(move |checked, _, cx| {
                                let patch = DiscPatch {
                                    dont_ask_disc_selection: Some(checked),
                                    ..Default::default()
                                };
                                patch_discs(&s, &o, patch, cx)
                            })
                            .render(),
                    );
                    content_h += 16. + 32.;
                }
                (
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .w_full()
                        .children(children)
                        .into_any_element(),
                    content_h,
                )
            });
        settings_section(
            tr("game_details.discs_section_title"),
            tr("game_details.discs_section_description"),
            width,
            flow,
            content_h,
            content,
            window,
        )
        .into_any_element()
    }
}
