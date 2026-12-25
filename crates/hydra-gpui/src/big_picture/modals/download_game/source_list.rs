//! The source list step: search, the source carousel and the sort select,
//! then the options (skeletons, an empty state, the Steam option, the
//! repacks).
//!
//! The carousel is a clipped, translated row (`embla`: the snaps and the
//! scroll body, the focus's threshold alignment).

use std::time::Instant;

use gpui::{
    AnyElement, Context, ElementTransform, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::game_download_options::EmptyStateReason;
use hydra_bp_data::helpers::download_options::{js_date_parse, sort_download_options};
use hydra_bp_nav::{FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::source_option::{SourceOption, StoreOption, anchor_skeleton_large, option_skeleton};
use super::{DownloadGameModal, ListKey, handler, search_query_preview, source_focus_id, update};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::Button;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::empty_state::EmptyState;
use crate::big_picture::components::exact;
use crate::big_picture::components::input::{Input, InputExtras, InputField};
use crate::big_picture::components::source_anchor::{Size as AnchorSize, SourceAnchor};
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use hydra_bp_data::helpers::download_options::DownloadOptionsSortBy;

const SEARCH_ID: &str = "download-game-modal-search";
const CAROUSEL_REGION_ID: &str = "download-game-modal-source-carousel";
const SETTINGS_BUTTON_ID: &str = "download-game-modal-empty-state-settings";

fn str_of<'a>(option: &'a Obj, key: &str) -> &'a str {
    option.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn id_of(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

impl DownloadGameModal {
    /// The Steam option's game: the library group's active Steam import
    /// that has no executable, or one that isn't Steam's.
    fn steam_member(&self) -> Option<String> {
        let (shop, object_id) = (self.game.shop.clone(), self.game.object_id.clone());
        let presentation = crate::big_picture::library::with_store(|store| {
            hydra_bp_data::library::find_library_game_presentation(
                &store.download_library(),
                &shop,
                &object_id,
                &[],
            )
        })?;
        let member = presentation
            .members
            .iter()
            .filter(|g| !g.flag("isDeleted"))
            .find(|g| {
                g.shop() == "steam" && g.get("hasActiveSteamImport") == Some(&Value::Bool(true))
            })?;
        let no_executable = member.str("executablePath").is_none_or(str::is_empty)
            || crate::services::steam_executable_check::is_non_steam_executable(&member.0);
        no_executable.then(|| member.object_id().to_string())
    }

    pub(super) fn render_source_list(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let access = self.access;
        let sizes = Sizes::of(window);
        let pad = (sizes.pad * 0.7).round();
        let term = self
            .search
            .as_ref()
            .map(|s| s.value(cx))
            .unwrap_or_default();
        let lower = term.to_lowercase();
        let trimmed = term.trim().to_string();
        let data = &self.data;
        let loading = data.is_checking_sources || data.is_loading;
        let structural = !loading && data.empty_state_reason.is_some();

        let sources: Vec<(String, String)> = data
            .local_download_sources
            .iter()
            .map(|s| {
                (
                    id_of(s.get("id")),
                    s.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )
            })
            .collect();
        let first_source_focus = sources
            .first()
            .map(|(id, name)| source_focus_id(id, name, 0));

        let filtered = |selected: &[String]| -> Vec<Obj> {
            let options: Vec<Obj> = self
                .data
                .download_options
                .iter()
                .filter_map(Value::as_object)
                .filter(|o| str_of(o, "title").to_lowercase().contains(&lower))
                .filter(|o| {
                    selected.is_empty() || selected.contains(&id_of(o.get("downloadSourceId")))
                })
                .cloned()
                .collect();
            options
        };
        let sorted = sort_download_options(&filtered(&self.selected_sources), self.sort);
        let search_empty = !loading && !structural && sorted.is_empty() && !trimmed.is_empty();
        let steam_term = trimmed.to_lowercase();
        let steam = self.steam_member().filter(|_| {
            !loading
                && self.selected_sources.is_empty()
                && (steam_term.is_empty()
                    || "steam".contains(&steam_term)
                    || self.game.title.to_lowercase().contains(&steam_term))
        });
        // the Epic option: the group's Epic import in the current link, no
        // source picked, the term matching "epic games" or the title
        let epic = self.epic_member().filter(|_| {
            !loading
                && self.selected_sources.is_empty()
                && (steam_term.is_empty()
                    || "epic games".contains(&steam_term)
                    || self.game.title.to_lowercase().contains(&steam_term))
        });
        let has_official = steam.is_some() || epic.is_some();
        let show_structural = structural && !has_official;
        let show_search_empty = search_empty && !has_official;

        let mut selected_sorted = self.selected_sources.clone();
        selected_sorted.sort();
        let target = if loading {
            ListKey::Loading
        } else if show_structural {
            ListKey::Empty(
                self.data
                    .empty_state_reason
                    .unwrap_or(EmptyStateReason::NoDownloadOptions),
            )
        } else if show_search_empty {
            ListKey::SearchEmpty
        } else {
            ListKey::Sorted(self.sort, selected_sorted)
        };
        let (key, opacity, y) = self.presence.step(&target, now);

        // the list for `key` (an exiting one draws what it showed)
        let scroll_id = format!("{}-source-options", self.layer_id);
        let mut items: Vec<AnyElement> = Vec::new();
        nav::elements::in_scroll(&scroll_id, || {
            match &key {
                ListKey::Loading => {
                    for _ in 0..5 {
                        items.push(option_skeleton(&sizes, window));
                    }
                }
                ListKey::Empty(_) => {
                    let open_settings = Handler::new(move |window, cx| {
                        update(access, cx, |m| m.close());
                        let _ = window;
                        crate::big_picture::navigate("/settings?tab=downloads&section=sources", cx);
                    });
                    let mut button = Button::new(SETTINGS_BUTTON_ID, exact("Open Settings"))
                        .on_click(open_settings);
                    button.steal_focus_on_appear = true;
                    items.push(
                    div()
                        .pt(px(theme::spacing(2.)))
                        .pb(px(theme::spacing(5.)))
                        .child(
                            EmptyState::new(exact("No download options"))
                                .icon("magnifying-glass-bold")
                                .description(exact(
                                    "Open Settings to review your download sources and look for more options.",
                                ))
                                .action(button.render(window))
                                .render(window),
                        )
                        .into_any_element(),
                );
                }
                ListKey::SearchEmpty => {
                    let clear = Handler::new(move |_, cx| clear_search(access, cx));
                    let title = crate::app::i18n()
                        .exact(&format!(
                            "No results for \"{}\"",
                            search_query_preview(&trimmed)
                        ))
                        .to_string();
                    items.push(
                    div()
                        .pt(px(theme::spacing(2.)))
                        .pb(px(theme::spacing(5.)))
                        .child(
                            EmptyState::new(title)
                                .icon("magnifying-glass-bold")
                                .description(exact(
                                    "Try another search or clear it to browse all available download options.",
                                ))
                                .action(
                                    Button::new("download-game-modal-clear-search", exact("Clear search"))
                                        .on_click(clear)
                                        .render(window),
                                )
                                .render(window),
                        )
                        .into_any_element(),
                );
                }
                ListKey::Sorted(sort, sources_key) => {
                    let list = sort_download_options(&filtered(sources_key), *sort);
                    let up_to_sources = |first: bool| {
                        first
                            .then(|| first_source_focus.clone())
                            .flatten()
                            .filter(|_| !structural)
                            .map(|id| FocusOverrides {
                                up: Some(FocusOverrideTarget::Item { item_id: id }),
                                ..Default::default()
                            })
                    };
                    if let Some(app_id) = steam.clone() {
                        let select = Handler::new(move |window, cx| {
                            // install on Steam (a real action: never pressed in tests)
                            install_on_steam(&app_id);
                            update(access, cx, |m| m.close());
                            let _ = window;
                        });
                        items.push(
                            StoreOption {
                                focus_id: "download-game-modal-steam-option".into(),
                                logo: "bi-steam",
                                title: self.game.title.clone().into(),
                                label: crate::app::tr("game_details.download_on_steam"),
                                steal_focus_on_appear: true,
                                overrides: up_to_sources(true),
                                on_select: select,
                                sizes,
                            }
                            .render(),
                        );
                    }
                    if let Some(member) = epic.clone() {
                        // the install modal (the option reads "Download on
                        // Epic Games": never pressed in a test)
                        let select = Handler::new(move |_, cx| {
                            let member = member.clone();
                            update(access, cx, move |m| m.open_epic(member));
                        });
                        items.push(
                            StoreOption {
                                focus_id: super::epic::OPTION_ID.into(),
                                logo: "epic-integration-logo",
                                title: self.game.title.clone().into(),
                                label: crate::app::tr("game_details.download_on_epic"),
                                steal_focus_on_appear: steam.is_none(),
                                overrides: None,
                                on_select: select,
                                sizes,
                            }
                            .render(),
                        );
                    }
                    if has_official && !list.is_empty() {
                        items.push(
                            div()
                                .flex_none()
                                .w_full()
                                .h(px(1.))
                                .bg(theme::border())
                                .into_any_element(),
                        );
                    }
                    let language = crate::app::i18n().language().to_string();
                    let names: std::collections::HashMap<&str, &str> = sources
                        .iter()
                        .map(|(id, name)| (id.as_str(), name.as_str()))
                        .collect();
                    for (index, option) in list.iter().enumerate() {
                        let source_id = id_of(option.get("downloadSourceId"));
                        let source_name = names
                            .get(source_id.as_str())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| str_of(option, "downloadSourceName").to_string());
                        let date = option
                            .get("uploadDate")
                            .and_then(Value::as_str)
                            .and_then(js_date_parse)
                            .map(|ms| hydra_bp_data::format::format_date(&language, ms as i64))
                            .unwrap_or_default();
                        let value = Value::Object(option.clone());
                        let select = handler(access, move |m, _| m.next_step(value.clone()));
                        let first = index == 0 && !has_official;
                        items.push(
                            SourceOption {
                                focus_id: format!(
                                    "download-game-option-{}",
                                    id_of(option.get("id"))
                                ),
                                title: str_of(option, "title").to_string().into(),
                                source_name: source_name.into(),
                                file_size: str_of(option, "fileSize").to_string().into(),
                                upload_date: date.into(),
                                steal_focus_on_appear: first,
                                overrides: up_to_sources(first),
                                on_select: select,
                                sizes,
                            }
                            .render(),
                        );
                    }
                }
            }
        });

        let options = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(nav::elements::scroll_probe(
                &scroll_id,
                &self.options_scroll,
            ))
            .child(
                div()
                    .id("download-game-modal-options")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.options_scroll)
                    // the options' text is drawn grayscale too, as the
                    // dialog's
                    .grayscale_text()
                    .pb(px(theme::spacing(6.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .opacity(opacity)
                            .when(opacity < 1., |d| d.opacity_group())
                            .transform(ElementTransform::translate(px(0.), px(y)))
                            .children(items),
                    ),
            );

        let toolbar = (!structural).then(|| {
            // the carousel and the threshold alignment: the track's translate
            let focus_ids: Vec<String> = sources
                .iter()
                .enumerate()
                .map(|(index, (id, name))| source_focus_id(id, name, index))
                .collect();
            let (translate, moving) = super::embla::frame(&focus_ids, loading, now);
            if moving {
                window.request_animation_frame();
            }
            let carousel = Group::horizontal(CAROUSEL_REGION_ID).scope(|| {
                let slides: Vec<AnyElement> = if loading {
                    (0..5)
                        .map(|_| {
                            div()
                                .flex_none()
                                .p(px(3.))
                                .child(anchor_skeleton_large(&sizes, window))
                                .into_any_element()
                        })
                        .collect()
                } else {
                    sources
                        .iter()
                        .enumerate()
                        .map(|(index, (id, name))| {
                            let toggle = {
                                let id = id.clone();
                                handler(access, move |m, _| {
                                    if let Some(at) =
                                        m.selected_sources.iter().position(|s| *s == id)
                                    {
                                        m.selected_sources.remove(at);
                                    } else {
                                        m.selected_sources.push(id.clone());
                                    }
                                })
                            };
                            let focus_id = source_focus_id(id, name, index);
                            div()
                                .relative()
                                .flex_none()
                                .min_w_0()
                                .p(px(3.))
                                .child(crate::big_picture::components::fx::probe(
                                    super::embla::slide_probe(index),
                                ))
                                .child(
                                    SourceAnchor::new(name.clone())
                                        .link(focus_id, Some(toggle))
                                        .size(AnchorSize::Large)
                                        .text_size(sizes.small)
                                        .selected(self.selected_sources.contains(id))
                                        .render(),
                                )
                                .into_any_element()
                        })
                        .collect()
                };
                // the track, translated
                div()
                    .id("download-game-modal-sources")
                    .relative()
                    .left(px(translate))
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(1.5)))
                    .pl(px(3.))
                    .pr(px(4.))
                    .child(crate::big_picture::components::fx::probe(
                        super::embla::TRACK_PROBE,
                    ))
                    .child(crate::big_picture::nav::elements::region_probe(
                        CAROUSEL_REGION_ID,
                    ))
                    .children(slides)
            });
            Group::horizontal("download-game-modal-toolbar")
                .generated()
                .scope(|| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .gap(px(theme::spacing(4.)))
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .child(crate::big_picture::components::fx::probe(
                                    super::embla::VIEWPORT_PROBE,
                                ))
                                .child(carousel),
                        )
                        .child(
                            Group::horizontal("download-game-modal-sort")
                                .generated()
                                .scope(|| self.render_sort_select(window)),
                        )
                })
        });
        let search = (!structural)
            .then(|| self.search.as_ref())
            .flatten()
            .map(|state| {
                InputField {
                    input: Input {
                        state,
                        focus_id: SEARCH_ID,
                        placeholder: exact("Search options"),
                        icon_left: Some("magnifying-glass"),
                        navigation_overrides: None,
                        collapsed: false,
                    },
                    extras: InputExtras {
                        size: Some((sizes.small, sizes.button)),
                        ..Default::default()
                    },
                }
                .render(window)
            });

        {
            {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(theme::spacing(4.)))
                    .pt(px(pad))
                    .px(px(pad))
                    .children(search)
                    .children(toolbar)
                    .child(options)
                    .into_any_element()
            }
        }
    }
}

fn clear_search(access: super::Access, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    root.update(cx, |root, cx| {
        let modal = access(root);
        if let Some(search) = &modal.search {
            search.set_value("", cx);
        }
        cx.notify();
    });
}

/// Installs the game on Steam: `steam://install/<appid>`.
fn install_on_steam(app_id: &str) {
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    crate::services::checkout::open_external(&format!("steam://install/{app_id}"));
    crate::services::steam_install_watch::watch_app_install(app_id);
}

/// The sort select's options.
const SORT_OPTIONS: [(DownloadOptionsSortBy, &str); 4] = [
    (DownloadOptionsSortBy::Newest, "Newest"),
    (DownloadOptionsSortBy::Oldest, "Oldest"),
    (DownloadOptionsSortBy::Largest, "Largest"),
    (DownloadOptionsSortBy::Smallest, "Smallest"),
];

impl DownloadGameModal {
    /// The sort select: a 22px sort-ascending icon before the value, as
    /// wide as its content.
    fn render_sort_select(&mut self, window: &mut Window) -> AnyElement {
        let access = self.access;
        // the content's width: the borders, 16px padding, the 22px icon,
        // 8px, the value, 12px and the 18px chevron
        let label = SORT_OPTIONS
            .iter()
            .find(|(s, _)| *s == self.sort)
            .map(|(_, l)| exact(l))
            .unwrap_or_default();
        // (a set width is rounded before layout: rounded down, "Newest"
        // lost its last letters to the ellipsis)
        let text = Sizes::of(window).small;
        let label = crate::big_picture::pages::library::filters::text_width(&label, window);
        let width = (94. + label * text / 14.).ceil();
        let options = SORT_OPTIONS
            .iter()
            .map(|(sort, label)| DropdownOption::new(sort.as_str(), exact(label)))
            .collect();
        DropdownSelect::new(
            "download-game-modal-sort-select",
            self.sort.as_str(),
            options,
            move |value, _, cx| {
                if let Some(sort) = DownloadOptionsSortBy::parse(value) {
                    update(access, cx, |m| m.sort = sort);
                }
            },
        )
        .leading_icon("sort-ascending", 22.)
        .text_size(text)
        .width(width)
        .render(window)
    }
}
