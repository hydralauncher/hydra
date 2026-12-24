//! The game settings' compatibility tab: the game's Wine prefix (read-only
//! field, Select through Big Picture's file explorer, Clear), the Proton
//! version radios and the GameMode / MangoHud / Proton logs checkboxes.
//!
//! Shown on Linux: the main window's `game::compat::available()`, which
//! `HYDRA_DEV_SHOW_COMPATIBILITY=1` also turns on, to see the layout on
//! another system. Its loads and writes are
//! the main window's (`game::compat::bp_*`: the tools on PATH, the Proton
//! versions, Epic's managed prefix, the record's `winePrefixPath`,
//! `protonPath`, `autoRunGamemode`, `autoRunMangohud`, `protonLogEnabled`).
//!
//! Animations: the radio row's background (0.2s ease-in-out), the
//! circle's border (0.2s).

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::{Access, Flow, settings_section, update};
use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::{ease_in_out_200, exact, toast};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;

/// The tab's primary control (the prefix field).
pub(super) const PRIMARY_CONTROL_ID: &str = "game-compatibility-settings-primary-control";
const WINE_SELECT_ID: &str = "game-compatibility-settings-wine-select";
const WINE_CLEAR_ID: &str = "game-compatibility-settings-wine-clear";
const PROTON_AUTO_ID: &str = "game-compatibility-settings-proton-auto";
const GAMEMODE_ID: &str = "game-compatibility-settings-gamemode";
const MANGOHUD_ID: &str = "game-compatibility-settings-mangohud";
const PROTON_LOG_ID: &str = "game-compatibility-settings-proton-log";

/// A Proton version's focus id.
fn proton_focus_id(path: &str) -> String {
    let token: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("game-compatibility-settings-proton-{token}")
}

fn t(key: &str) -> SharedString {
    exact(&tr(key))
}

#[derive(Default)]
pub(super) struct CompatibilityState {
    /// The game it is mounted for.
    mounted: Option<(String, String)>,
    /// The read-only prefix field.
    field: Option<InputState>,
}

impl CompatibilityState {
    pub(super) fn unmount(&mut self) {
        self.mounted = None;
    }

    /// The compatibility tab.
    pub(super) fn render(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        top: f32,
        window: &mut Window,
        cx: &mut gpui::Context<BigPicture>,
    ) -> AnyElement {
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        let key = (shop.clone(), object_id.clone());
        if self.mounted.as_ref() != Some(&key) {
            // the tab's data loads once per game
            crate::game::compat::bp_opened(&shop, &object_id);
            self.mounted = Some(key);
        }
        let record: &serde_json::Map<String, Value> = &game.0;
        let compatibility = crate::game::compat::bp_linux_compatibility(&shop, &object_id, record);
        let (gamemode_available, mangohud_available, versions) = crate::game::compat::bp_tools();
        let text = |k: &str| {
            record
                .get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let wine_prefix = text("winePrefixPath");
        let selected_proton = text("protonPath").unwrap_or_default();
        // the shown prefix: the record's, else the resolved one
        let displayed = wine_prefix
            .clone()
            .or_else(|| compatibility.as_ref().map(|c| c.wine_prefix_path.clone()))
            .unwrap_or_default();
        // the field stays read-only: it shows the path again on any edit
        let field = self.field.get_or_insert_with(|| InputState::new(cx));
        if field.value(cx) != displayed {
            field.set_value(&displayed, cx);
        }

        let preferences = crate::app::preferences();
        let global = |k: &str| preferences.get(k).and_then(Value::as_bool) == Some(true);
        let (global_gamemode, global_mangohud) =
            (global("autoRunGamemode"), global("autoRunMangohud"));
        let flag = |k: &str| record.get(k).and_then(Value::as_bool) == Some(true);

        // the Proton options: Auto first
        let auto_description: SharedString = compatibility
            .as_ref()
            .map(|c| SharedString::from(c.proton_name.clone()))
            .unwrap_or_else(|| t("game_details.proton_source_umu_default"));
        let mut options: Vec<(String, SharedString, String, SharedString)> = vec![(
            PROTON_AUTO_ID.to_string(),
            t("game_details.proton_version_auto"),
            String::new(),
            auto_description,
        )];
        for (name, path, description) in versions.into_iter().skip(1) {
            options.push((proton_focus_id(&path), name, path, description));
        }

        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        let line14 = f32::from(theme::normal_line_height(14.));
        let line12 = f32::from(theme::normal_line_height(12.));
        let field_state = self.field.as_ref().expect("the field was made above");

        Group::vertical("game-compatibility-settings-tab")
            .generated()
            .scope(|| {
                // Wine prefix
                let row = Group::horizontal("game-compatibility-settings-tab-wine-prefix-row")
                    .generated()
                    .scope(|| {
                        let to_field = FocusOverrides::new().with(
                            FocusDirection::Left,
                            FocusOverrideTarget::item(PRIMARY_CONTROL_ID),
                        );
                        let picker_start = Some(displayed.clone()).filter(|p| !p.is_empty());
                        let select = Button::new(WINE_SELECT_ID, "Select")
                            .variant(Variant::Secondary)
                            .icon("folder-open", 16.)
                            .navigation_overrides(to_field.clone())
                            .on_click(Handler::new(move |_, cx| {
                                let start = picker_start.clone();
                                update(access, cx, move |m, cx| {
                                    m.open_wine_prefix_picker(start, cx)
                                })
                            }))
                            .render(window);
                        let clear = wine_prefix.is_some().then(|| {
                            Button::new(WINE_CLEAR_ID, "Clear")
                                .variant(Variant::Danger)
                                .icon("trash", 16.)
                                .navigation_overrides(to_field)
                                .on_click(Handler::new(|_, cx| {
                                    let _ = crate::game::compat::bp_set_wine_prefix(None, cx);
                                    crate::big_picture::library::reload(cx);
                                }))
                                .render(window)
                        });
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .w_full()
                            .min_w_0()
                            .child(nav::elements::region_probe(
                                "game-compatibility-settings-tab-wine-prefix-row",
                            ))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input {
                                        state: field_state,
                                        focus_id: PRIMARY_CONTROL_ID,
                                        placeholder: t(if shop == "epic" {
                                            "game_details.epic_compatibility_automatic"
                                        } else {
                                            "game_details.no_directory_selected"
                                        }),
                                        icon_left: None,
                                        navigation_overrides: None,
                                        collapsed: false,
                                    }
                                    .render(window),
                                ),
                            )
                            .child(select)
                            .children(clear)
                    });
                let wine = settings_section(
                    tr("game_details.wine_prefix"),
                    tr("game_details.wine_prefix_description"),
                    width,
                    &mut flow,
                    44.,
                    row,
                    window,
                );
                flow.advance(theme::spacing(6.));

                // Proton version
                let radio_h = 16. + line14 + 2. + line12;
                let radios: Vec<AnyElement> = options
                    .iter()
                    .map(|(focus_id, title, path, description)| {
                        radio_row(
                            focus_id,
                            title.clone(),
                            description.clone(),
                            selected_proton == *path,
                            path.clone(),
                            window,
                        )
                    })
                    .collect();
                let proton_h = options.len() as f32 * radio_h
                    + options.len().saturating_sub(1) as f32 * theme::spacing(2.);
                let proton = settings_section(
                    tr("game_details.proton_version"),
                    tr("game_details.proton_version_description"),
                    width,
                    &mut flow,
                    proton_h,
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(2.)))
                        .w_full()
                        .children(radios),
                    window,
                );
                flow.advance(theme::spacing(6.));

                // Additional options
                let secondary = |available: bool, global: bool, kind: &str| {
                    if !available {
                        Some(tr(&format!("game_details.{kind}_not_available_tooltip")))
                    } else if global {
                        Some(tr(&format!(
                            "game_details.{kind}_disabled_due_to_global_setting_tooltip"
                        )))
                    } else {
                        None
                    }
                };
                let check = |id: &'static str,
                             label: SharedString,
                             key: &'static str,
                             available: bool,
                             global: bool,
                             kind: &str| {
                    let note = secondary(available, global, kind);
                    let lines = note
                        .as_ref()
                        .map_or(0, |n| super::line_count(n, 14., width - 40., window));
                    let mut checkbox = Checkbox::new(id, flag(key) || global)
                        .label(label)
                        .block(true)
                        .disabled(!available || global)
                        .on_change(move |checked, _, cx| {
                            crate::game::compat::bp_set_flag(key, checked, cx);
                            crate::big_picture::library::reload(cx);
                        });
                    if let Some(note) = note {
                        checkbox = checkbox.secondary_text(exact(&note));
                    }
                    (
                        checkbox.render(),
                        32. + lines as f32 * super::chromium_line(19.6),
                    )
                };
                let (gamemode, gamemode_h) = check(
                    GAMEMODE_ID,
                    "GameMode".into(),
                    "autoRunGamemode",
                    gamemode_available,
                    global_gamemode,
                    "gamemode",
                );
                let (mangohud, mangohud_h) = check(
                    MANGOHUD_ID,
                    "MangoHud".into(),
                    "autoRunMangohud",
                    mangohud_available,
                    global_mangohud,
                    "mangohud",
                );
                let proton_log =
                    (!crate::game::compat::is_managed_epic(&shop, record)).then(|| {
                        check(
                            PROTON_LOG_ID,
                            t("game_details.save_proton_logs"),
                            "protonLogEnabled",
                            true,
                            global("protonLogEnabled"),
                            "proton_logs",
                        )
                    });
                let (proton_log, proton_log_h) = proton_log.unzip();
                let additional = settings_section(
                    tr("game_details.additional_options"),
                    tr("big_picture.additional_options_description"),
                    width,
                    &mut flow,
                    gamemode_h + mangohud_h + proton_log_h.unwrap_or_default(),
                    div()
                        .w_full()
                        .child(gamemode)
                        .child(mangohud)
                        .children(proton_log),
                    window,
                );

                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(6.)))
                    .w_full()
                    .min_w_0()
                    .p(px(theme::spacing(6.)))
                    .child(nav::elements::region_probe(
                        "game-compatibility-settings-tab",
                    ))
                    .child(wine)
                    .child(proton)
                    .child(additional)
                    .into_any_element()
            })
    }
}

/// A block radio with a two-line label.
fn radio_row(
    focus_id: &str,
    title: SharedString,
    description: SharedString,
    checked: bool,
    path: String,
    window: &mut Window,
) -> AnyElement {
    let pointer = nav::pointer_events();
    let focus_visible = nav::is_focus_visible(focus_id);
    // nothing when it is already checked
    let pick = Handler::new(move |_, cx| {
        if checked {
            return;
        }
        crate::game::compat::bp_select_proton(path.clone(), cx);
        crate::big_picture::library::reload(cx);
    });
    let circle = div()
        .flex_none()
        .size(px(16.))
        .rounded_full()
        .border_1()
        .border_color(theme::primary())
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |d| {
            d.child(div().size(px(8.)).rounded_full().bg(theme::primary()))
        });
    let _ = window;
    FocusItem::new(focus_id)
        .primary(pick.clone())
        .on_click(pick)
        .wrap(
            div()
                .id(SharedString::from(format!("{focus_id}-radio")))
                .relative()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .w_full()
                .p(px(theme::spacing(2.)))
                .rounded(px(theme::spacing(2.)))
                .when(focus_visible, |d| d.bg(theme::secondary()))
                .transitions(|t| t.bg(ease_in_out_200()))
                .when(pointer, |d| {
                    d.cursor_pointer().hover(|s| s.bg(theme::secondary()))
                })
                .child(circle)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text())
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(theme::normal_line_height(12.))
                                .text_color(theme::text_secondary())
                                .child(description),
                        ),
                )
                .when(focus_visible, |d| {
                    // a 1px primary outline, 2px out
                    d.child(crate::big_picture::components::outline(
                        1.,
                        2.,
                        theme::spacing(2.),
                        theme::primary(),
                    ))
                }),
        )
        .into_any_element()
}

impl super::GameSettingsModal {
    /// Select: Big Picture's file explorer, for a folder, at the shown
    /// prefix; a pick sets the prefix.
    fn open_wine_prefix_picker(
        &mut self,
        start: Option<String>,
        cx: &mut gpui::Context<BigPicture>,
    ) {
        let access = self.access;
        self.explorer.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: exact(&tr("game_details.wine_prefix")),
                initial_path: start,
                filters: Vec::new(),
                select_directory: true,
                select_file_and_directory: false,
                on_select: std::rc::Rc::new(move |path, cx| {
                    update(access, cx, |m, _| m.explorer.close());
                    if let Err((title, description)) =
                        crate::game::compat::bp_set_wine_prefix(Some(path), cx)
                    {
                        toast::show_error(
                            tr(title).to_string(),
                            hydra_bp_data::toast::ToastOptions {
                                message: Some(tr(description).to_string()),
                                ..Default::default()
                            },
                            cx,
                        );
                    }
                    crate::big_picture::library::reload(cx);
                }),
            },
            cx,
        );
    }
}
