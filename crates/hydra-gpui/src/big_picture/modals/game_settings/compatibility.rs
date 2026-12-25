//! The game settings' Compatibility tab, for a sofa: the game's Wine prefix
//! (Select through Big Picture's folder list, Use default), the Proton
//! versions and the GameMode / MangoHud / Proton logs switches.
//!
//! Shown on Linux: the main window's `game::compat::available()`, which
//! `HYDRA_DEV_SHOW_COMPATIBILITY` also turns on, to see the tab on another
//! system. Its loads and writes are the main window's (`game::compat`).

use std::path::Path;
use std::time::Instant;

use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use hydra_bp_nav::FocusDirection;
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::{Access, handler, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::exact;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::prefix_question;
use crate::big_picture::components::proton_choices::{choices, folder_name, is_gone};
use crate::big_picture::components::tv_dialog::{
    Hint, OUTLINE, Pad, Rows, Sizes, TvButton, TvDialog, hints, paragraph, scrolled,
};
use crate::big_picture::components::tv_section::{column, folder_row, section, small_text};
use crate::big_picture::modals::compat_tool::{Switch, row};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::game::compat;
use crate::services::epic_prefix::Repair;

/// The tab's primary control: the folder's Select button.
pub(super) const PRIMARY_CONTROL_ID: &str = "game-compatibility-settings-primary-control";
const DEFAULT_ID: &str = "game-compatibility-settings-wine-default";
const PROTON_LIST: &str = "game-compatibility-settings-proton";
const REGION_ID: &str = "game-compatibility-settings-tab";
const SCROLL_ID: &str = "game-compatibility-settings-scroll";
const KEEP_ID: &str = "game-compatibility-default-cancel";
const USE_DEFAULT_ID: &str = "game-compatibility-default-accept";
const OLDER_ID: &str = "game-compatibility-settings-wine-older";
const KEEP_CURRENT_ID: &str = "game-compatibility-older-keep";
const USE_OLDER_ID: &str = "game-compatibility-older-accept";

fn t(key: &str) -> SharedString {
    exact(&tr(key))
}

#[derive(Default)]
pub(super) struct CompatibilityState {
    /// The game it is mounted for.
    mounted: Option<(String, String)>,
    scroll: gpui::ScrollHandle,
    /// "Use the default folder?" and the two folders it shows.
    question: ModalMotion,
    folders: Option<(String, String)>,
    /// The question about the older prefix, and what it shows.
    older_question: ModalMotion,
    older: Option<Repair>,
    /// The question's Yes took away the button under it.
    focus_select: bool,
}

/// The prefix of the game's own, if it has one.
fn own_prefix(game: &LibraryGame) -> Option<String> {
    game.str("winePrefixPath")
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

/// Auto's second line: what the game runs with.
fn auto_detail(tools: Option<&compat::Tools>) -> SharedString {
    let preferences = crate::app::preferences();
    let default = preferences
        .get("defaultProtonPath")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if default.is_empty() || is_gone(default, tools) {
        return t("game_details.proton_source_umu_default");
    }
    tr_with(
        "big_picture.compat_proton_default",
        &[("name", folder_name(default).to_string().into())],
    )
}

/// The game's folder is the default one from now on.
fn use_default(cx: &mut App) {
    let _ = compat::bp_set_wine_prefix(None, cx);
    crate::big_picture::library::reload(cx);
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
        window: &mut Window,
    ) -> AnyElement {
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        let key = (shop.clone(), object_id.clone());
        if self.mounted.as_ref() != Some(&key) {
            // the tab's data loads once per game
            compat::bp_opened(&shop, &object_id);
            self.mounted = Some(key);
            self.scroll = Default::default();
        }
        if std::mem::take(&mut self.focus_select) {
            window.on_next_frame(|window, _| {
                nav::set_focus(PRIMARY_CONTROL_ID, window);
            });
        }
        let record: &serde_json::Map<String, Value> = &game.0;
        let sizes = Sizes::of(window);
        let tools = compat::tools();
        let own = own_prefix(game);
        let older = compat::older_prefix(&shop, &object_id, record);
        // a managed Epic install says itself where it runs
        let shown = own
            .clone()
            .or_else(|| {
                compat::bp_linux_compatibility(&shop, &object_id, record)
                    .map(|answer| answer.wine_prefix_path)
            })
            .or_else(|| compat::default_prefix(&object_id, record))
            .unwrap_or_default();

        let versions = choices(
            (
                t("game_details.proton_version_auto"),
                auto_detail(tools.as_ref()),
            ),
            game.str("protonPath").unwrap_or_default(),
            "Not installed any more. This game uses the default.",
            tools.as_ref(),
        );
        let switches: Vec<(Switch, &'static str)> = [
            (Switch::GameMode, "game-compatibility-settings-gamemode"),
            (Switch::MangoHud, "game-compatibility-settings-mangohud"),
            (Switch::ProtonLogs, "game-compatibility-settings-proton-log"),
        ]
        .into_iter()
        .filter(|(switch, _)| {
            *switch != Switch::ProtonLogs || !compat::is_managed_epic(&shop, record)
        })
        .collect();

        let mut folder_ids = vec![PRIMARY_CONTROL_ID.to_string()];
        if own.is_some() {
            folder_ids.push(DEFAULT_ID.to_string());
        }
        let rows = Rows::new(
            std::iter::once(folder_ids)
                .chain(older.iter().map(|_| vec![OLDER_ID.to_string()]))
                .chain(versions.iter().map(|v| vec![v.id(PROTON_LIST)]))
                .chain(switches.iter().map(|(_, id)| vec![id.to_string()])),
        )
        .columns()
        // the tabs
        .edge(FocusDirection::Left, None);

        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(REGION_ID).generated().scope(|| {
                let start = shown.clone();
                let mut buttons = vec![
                    TvButton::new(PRIMARY_CONTROL_ID, exact("Select"))
                        .icon("folder-open")
                        .on_click(Handler::new(move |_, cx| {
                            let start = Some(start.clone()).filter(|path| !path.is_empty());
                            update(access, cx, move |m, cx| {
                                m.open_wine_prefix_picker(start, cx)
                            })
                        }))
                        .render(&sizes, &rows, window),
                ];
                if let Some(own) = own.clone() {
                    let default = compat::default_prefix(&object_id, record).unwrap_or_default();
                    buttons.push(
                        TvButton::new(DEFAULT_ID, exact("Use default"))
                            .on_click(Handler::new(move |_, cx| {
                                let folders = (own.clone(), default.clone());
                                // nothing to lose sight of in a folder that
                                // isn't there
                                let ask = Path::new(&own).exists();
                                update(access, cx, move |m, _| {
                                    if ask {
                                        m.compatibility.folders = Some(folders);
                                        m.compatibility.question.set_visible(true, Instant::now());
                                    } else {
                                        m.compatibility.focus_select = true;
                                    }
                                });
                                if !ask {
                                    use_default(cx);
                                }
                            }))
                            .render(&sizes, &rows, window),
                    );
                }
                let folder =
                    section(
                        t("game_details.wine_prefix"),
                        Some(t("game_details.wine_prefix_description")),
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(sizes.gap / 3.))
                            .child(folder_row(shown.clone().into(), false, buttons, &sizes))
                            .child(small_text(
                                exact(if own.is_some() {
                                    "This game has its own folder."
                                } else {
                                    "This game uses the default folder."
                                }),
                                &sizes,
                            ))
                            .children(older.map(|repair| {
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(sizes.gap * 2. / 3.))
                                    .pt(px(sizes.gap / 3.))
                                    .child(div().flex_1().min_w(px(sizes.body * 17.)).child(
                                        small_text(t("game_details.epic_prefix_found"), &sizes),
                                    ))
                                    .child(
                                        TvButton::new(
                                            OLDER_ID,
                                            t("game_details.epic_prefix_use_older"),
                                        )
                                        .on_click(handler(access, move |m, _, _| {
                                            let state = &mut m.compatibility;
                                            state.older = Some(repair.clone());
                                            state.older_question.set_visible(true, Instant::now());
                                        }))
                                        .render(&sizes, &rows, window),
                                    )
                            })),
                        &sizes,
                    );
                let versions = versions
                    .iter()
                    .map(|choice| {
                        let keep = choice.gone || choice.chosen;
                        choice
                            .button(PROTON_LIST, move |path, cx| {
                                if !keep {
                                    compat::bp_select_proton(path, cx);
                                    crate::big_picture::library::reload(cx);
                                }
                            })
                            .render(&sizes, &rows, window)
                    })
                    .collect();
                let proton = section(
                    t("game_details.proton_version"),
                    Some(t("game_details.proton_version_description")),
                    column(versions, &sizes),
                    &sizes,
                );
                let switches = switches
                    .iter()
                    .map(|(switch, id)| {
                        let switch = *switch;
                        let own = record.get(switch.key()).and_then(Value::as_bool) == Some(true);
                        row(switch, id, Some(own), tools.as_ref(), move |on, cx| {
                            compat::bp_set_flag(switch.key(), on, cx);
                            crate::big_picture::library::reload(cx);
                        })
                        .render(&sizes, &rows, window)
                    })
                    .collect();
                let options = section(
                    t("game_details.additional_options"),
                    Some(t("big_picture.additional_options_description")),
                    column(switches, &sizes),
                    &sizes,
                );
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px((sizes.gap * 1.4).round()))
                    .w_full()
                    .min_w_0()
                    .p(px(OUTLINE))
                    .child(nav::elements::region_probe(REGION_ID))
                    .child(folder)
                    .child(proton)
                    .child(options)
                    .into_any_element()
            })
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .p(px(sizes.pad))
            .gap(px(sizes.gap))
            .child(scrolled(SCROLL_ID, &self.scroll, 0., content))
            .child(div().flex_none().mt_auto().child(hints(
                vec![
                    Hint::new(Pad::Confirm, "Select"),
                    Hint::new(Pad::Back, "Close"),
                ],
                &sizes,
            )))
            .into_any_element()
    }

    /// "Use this game's older folder?", over the settings.
    fn render_older_question(&mut self, access: Access, game: &LibraryGame, window: &mut Window) {
        if !self.older_question.mounted(Instant::now()) {
            self.older = None;
            return;
        }
        let Some(repair) = self.older.clone() else {
            return;
        };
        let choose = |use_older: bool| {
            let (object_id, repair) = (game.object_id().to_string(), repair.clone());
            Handler::new(move |_, cx| {
                let mut asked = false;
                update(access, cx, |m, _| {
                    let state = &mut m.compatibility;
                    // a second press while the question closes
                    asked = state.older_question.visible();
                    state.older_question.set_visible(false, Instant::now());
                    // the button under the question goes
                    state.focus_select = asked && use_older;
                });
                if asked {
                    compat::answer_older_prefix(&object_id, &repair, use_older, cx);
                }
            })
        };
        TvDialog {
            layer_id: "game-compatibility-older",
            title: tr("game_details.epic_prefix_title"),
            initial_focus: KEEP_CURRENT_ID.into(),
            back_label: prefix_question::KEEP,
            on_close: choose(false),
            busy: false,
            narrow: false,
            rows: Rows::new([vec![KEEP_CURRENT_ID, USE_OLDER_ID]]),
            footer: prefix_question::buttons((KEEP_CURRENT_ID, USE_OLDER_ID), choose),
        }
        .render(&self.older_question, window, |sizes, _, _| {
            prefix_question::content(&repair, sizes)
        });
    }

    /// The questions over the settings.
    pub(super) fn render_question(
        &mut self,
        access: Access,
        game: &LibraryGame,
        window: &mut Window,
    ) {
        self.render_older_question(access, game, window);
        if !self.question.mounted(Instant::now()) {
            self.folders = None;
            return;
        }
        let Some((now, default)) = self.folders.clone() else {
            return;
        };
        let cancel = handler(access, |m, _, _| {
            m.compatibility.question.set_visible(false, Instant::now())
        });
        let accept = Handler::new(move |_, cx| {
            let mut asked = false;
            update(access, cx, |m, _| {
                let state = &mut m.compatibility;
                // a second press while the question closes
                asked = state.question.visible();
                state.question.set_visible(false, Instant::now());
                state.focus_select = asked;
            });
            if asked {
                use_default(cx);
            }
        });
        TvDialog {
            layer_id: "game-compatibility-default",
            title: exact("Use the default folder?"),
            initial_focus: KEEP_ID.into(),
            back_label: "Cancel",
            on_close: cancel.clone(),
            busy: false,
            narrow: true,
            rows: Rows::new([vec![KEEP_ID, USE_DEFAULT_ID]]),
            footer: vec![
                TvButton::new(KEEP_ID, exact("Cancel")).on_click(cancel),
                TvButton::new(USE_DEFAULT_ID, exact("Use default")).on_click(accept),
            ],
        }
        .render(&self.question, window, |sizes, _, _| {
            let folder = |name: &str, path: String| {
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(small_text(exact(name), sizes))
                    .child(paragraph(path, sizes))
                    .into_any_element()
            };
            vec![
                paragraph(
                    tr_with(
                        "big_picture.compat_use_default_description",
                        &[("game", game.title().to_string().into())],
                    ),
                    sizes,
                ),
                folder("Now", now),
                folder("Default", default),
            ]
        });
    }
}

impl super::GameSettingsModal {
    /// Select: Big Picture's folder list at the shown prefix. A folder that
    /// isn't a prefix keeps the list open.
    fn open_wine_prefix_picker(
        &mut self,
        start: Option<String>,
        cx: &mut gpui::Context<BigPicture>,
    ) {
        let access = self.access;
        self.explorer.open_large(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: t("game_details.wine_prefix"),
                initial_path: start,
                filters: Vec::new(),
                select_directory: true,
                select_file_and_directory: false,
                on_select: std::rc::Rc::new(move |path, cx| {
                    match compat::bp_set_wine_prefix(Some(path.clone()), cx) {
                        Ok(()) => {
                            update(access, cx, |m, _| m.explorer.close());
                            crate::big_picture::library::reload(cx);
                        }
                        Err((_, why)) => {
                            update(access, cx, |m, _| m.explorer.refuse(&path, t(why)))
                        }
                    }
                }),
            },
            cx,
        );
    }
}
