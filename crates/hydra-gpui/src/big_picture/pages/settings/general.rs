//! The General settings tab: the download directories (default folder
//! select, Add Directory, the disk cards), the language row and the
//! behavior checkboxes.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::{Map, Value};

use super::section::{settings_section, text};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::{css, icon};
use crate::big_picture::modals::user_disk_item::UserDiskItem;
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;

pub const DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID: &str = "download-directories-default-select";
const DOWNLOAD_DIRECTORIES_ADD_BUTTON_ID: &str = "download-directories-add-button";
const DOWNLOAD_DIRECTORIES_REGION_ID: &str = "download-directories-region";
const DOWNLOAD_DIRECTORIES_CONTROLS_REGION_ID: &str = "download-directories-controls-region";
const DOWNLOAD_DIRECTORIES_DISKS_REGION_ID: &str = "download-directories-disks-region";
pub const LANGUAGE_SECTION_BUTTON_ID: &str = "language-section-button";
const BEHAVIOR_SECTION_REGION_ID: &str = "behavior-section-region";
const USAGE_ANALYTICS_ID: &str = "usage-analytics";
/// The most download folders.
const MAX_DOWNLOAD_DIRECTORIES: usize = 5;

/// One folder card.
#[derive(Clone, Debug)]
pub struct Directory {
    pub title: String,
    pub path: String,
    pub free: Option<f64>,
    pub total: Option<f64>,
    pub selected: bool,
    pub can_remove: bool,
}

/// What the General tab loads on mount.
#[derive(Default)]
pub struct GeneralState {
    pub directories: Vec<Directory>,
    pub default_path: String,
    pub saved_paths: usize,
    pub loaded: bool,
}

/// A folder card's focus id.
fn card_focus_id(path: &str) -> String {
    let normalized: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    format!("download-directories-{}", normalized.to_lowercase())
}

/// The download folders and their disk usage (blocking).
pub fn load() -> GeneralState {
    let fallback = crate::game::default_downloads_path();
    let preferences = crate::app::preferences();
    let prefs = preferences.as_object().cloned().unwrap_or_default();
    let resolved = hydra_core::download_directories::resolve(&prefs, &fallback);
    let directories = resolved
        .all_paths
        .iter()
        .map(|path| {
            let usage = hydra_downloads::manager::disk_usage(std::path::Path::new(path));
            Directory {
                // the title: the last path segment
                title: path
                    .split(['\\', '/'])
                    .filter(|s| !s.is_empty())
                    .next_back()
                    .unwrap_or(path)
                    .to_string(),
                path: path.clone(),
                free: usage.as_ref().map(|u| u.free as f64),
                total: usage.as_ref().map(|u| u.total as f64),
                selected: *path == resolved.default_path,
                can_remove: resolved.saved_paths.contains(path),
            }
        })
        .collect();
    GeneralState {
        directories,
        default_path: resolved.default_path.clone(),
        saved_paths: resolved.saved_paths.len(),
        loaded: true,
    }
}

/// Up from the page's top row: back to the header.
fn header_return() -> FocusOverrideTarget {
    FocusOverrideTarget::Region {
        region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: None,
        prefer_remembered_focus: None,
    }
}

/// Writes the preferences through the shell's prefs service (the local
/// preferences; nothing reaches the account).
fn update_preferences(patch: Map<String, Value>, cx: &mut App) {
    crate::services::prefs::update(patch, cx);
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// The General settings section.
pub fn render(state: &GeneralState, width: f32, window: &mut Window) -> AnyElement {
    let directories = directories_section(state, width, window);
    let language = language_section(window);
    let behavior = behavior_section();
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(directories)
        .child(language)
        .child(behavior)
        .into_any_element()
}

/// The folder grid's rows: (index, start column, end column) per row.
fn grid_rows(count: usize) -> Vec<Vec<(usize, u8, u8)>> {
    match count.min(MAX_DOWNLOAD_DIRECTORIES) {
        1 => vec![vec![(0, 1, 6)]],
        2 => vec![vec![(0, 1, 3), (1, 4, 6)]],
        3 => vec![vec![(0, 1, 2), (1, 3, 4), (2, 5, 6)]],
        4 => vec![vec![(0, 1, 3), (1, 4, 6)], vec![(2, 1, 3), (3, 4, 6)]],
        5 => vec![
            vec![(0, 1, 2), (1, 3, 4), (2, 5, 6)],
            vec![(3, 1, 3), (4, 4, 6)],
        ],
        _ => Vec::new(),
    }
}

/// A folder card's navigation overrides in the grid.
fn card_overrides(count: usize, index: usize, ids: &[String]) -> Option<FocusOverrides> {
    let rows = grid_rows(count);
    let row_index = rows
        .iter()
        .position(|row| row.iter().any(|s| s.0 == index))?;
    let row = &rows[row_index];
    let slot_index = row.iter().position(|s| s.0 == index)?;
    let slot = row[slot_index];
    let closest = |candidates: &Vec<(usize, u8, u8)>| {
        let overlap = |a: (usize, u8, u8), b: (usize, u8, u8)| {
            (a.2.min(b.2) as i32 - a.1.max(b.1) as i32 + 1).max(0)
        };
        let center = |s: (usize, u8, u8)| (s.1 as f32 + s.2 as f32) / 2.;
        let mut sorted: Vec<(usize, u8, u8)> = candidates.clone();
        sorted.sort_by(|a, b| {
            overlap(slot, *b)
                .cmp(&overlap(slot, *a))
                .then(
                    (center(slot) - center(*a))
                        .abs()
                        .total_cmp(&(center(slot) - center(*b)).abs()),
                )
                .then(a.0.cmp(&b.0))
        });
        sorted.first().copied()
    };
    let item = |i: usize| FocusOverrideTarget::item(ids[i].clone());
    let mut overrides = FocusOverrides::new();
    overrides.set(
        FocusDirection::Left,
        Some(if slot_index > 0 {
            item(row[slot_index - 1].0)
        } else if index == 0 {
            nav::get_item_focus_target(nav_ids::sidebar_item_ids::SETTINGS)
        } else {
            FocusOverrideTarget::Block
        }),
    );
    overrides.set(
        FocusDirection::Right,
        Some(match row.get(slot_index + 1) {
            Some(next) => item(next.0),
            None => FocusOverrideTarget::Block,
        }),
    );
    let above = (row_index > 0)
        .then(|| closest(&rows[row_index - 1]))
        .flatten();
    overrides.set(
        FocusDirection::Up,
        Some(match above {
            Some(slot) => item(slot.0),
            // the top row: up to the controls above
            None => FocusOverrideTarget::item(match count {
                0 | 1 => DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID,
                2 if index == 0 => DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID,
                2 => DOWNLOAD_DIRECTORIES_ADD_BUTTON_ID,
                _ if index == 2 => DOWNLOAD_DIRECTORIES_ADD_BUTTON_ID,
                _ => DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID,
            }),
        }),
    );
    let below = rows.get(row_index + 1).and_then(closest);
    if let Some(slot) = below {
        overrides.set(FocusDirection::Down, Some(item(slot.0)));
    }
    Some(overrides)
}

fn directories_section(state: &GeneralState, width: f32, window: &mut Window) -> AnyElement {
    let ids: Vec<String> = state
        .directories
        .iter()
        .map(|d| card_focus_id(&d.path))
        .collect();
    let first = ids.first().cloned();
    let can_add = state.loaded
        && state.saved_paths < hydra_core::download_directories::MAX_OPTIONAL_DOWNLOAD_DIRECTORIES;
    let content = Group::vertical(DOWNLOAD_DIRECTORIES_REGION_ID).scope(|| {
        let mut controls_overrides =
            FocusOverrides::new().with(FocusDirection::Up, header_return());
        if let Some(first) = &first {
            controls_overrides.set(
                FocusDirection::Down,
                Some(FocusOverrideTarget::item(first.clone())),
            );
        }
        let controls = Group::horizontal(DOWNLOAD_DIRECTORIES_CONTROLS_REGION_ID)
            .navigation_overrides(controls_overrides)
            .scope(|| {
                let down = first.clone().map(FocusOverrideTarget::item);
                let mut select_overrides = FocusOverrides::new()
                    .with(FocusDirection::Up, header_return())
                    .with(
                        FocusDirection::Right,
                        FocusOverrideTarget::item(DOWNLOAD_DIRECTORIES_ADD_BUTTON_ID),
                    );
                select_overrides.set(FocusDirection::Down, down.clone());
                let options: Vec<DropdownOption> = state
                    .directories
                    .iter()
                    .map(|d| DropdownOption::new(d.path.clone(), d.title.clone()))
                    .collect();
                let select = DropdownSelect::new(
                    DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID,
                    state.default_path.clone(),
                    options,
                    |value, _, cx| {
                        // the default folder, saved
                        let value = value.to_string();
                        let fallback = crate::game::default_downloads_path();
                        let prefs = crate::app::preferences()
                            .as_object()
                            .cloned()
                            .unwrap_or_default();
                        let mut next = prefs.clone();
                        next.insert("downloadsPath".into(), Value::String(value.clone()));
                        let patch =
                            hydra_core::download_directories::preferences_for(&next, &fallback);
                        update_preferences(patch, cx);
                        crate::big_picture::pages::settings::reload_general(cx);
                    },
                )
                .hide_label(true)
                // the select's trigger
                .trigger_size(40., theme::spacing(2.))
                .navigation_overrides(select_overrides)
                .render(window);
                let mut add_overrides = FocusOverrides::new()
                    .with(FocusDirection::Up, header_return())
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID),
                    );
                add_overrides.set(FocusDirection::Down, down);
                let add = Button::new(DOWNLOAD_DIRECTORIES_ADD_BUTTON_ID, "Add Directory")
                    .variant(Variant::Secondary)
                    .size(Size::Small)
                    .icon("plus-circle", 20.)
                    .disabled(!can_add)
                    .navigation_overrides(add_overrides)
                    .on_click(Handler::new(|_, cx| open_directory_picker(cx)))
                    .render(window);
                div()
                    .relative()
                    .flex()
                    .items_stretch()
                    .flex_wrap()
                    // the controls 16px apart
                    .gap(px(16.))
                    .w_full()
                    .child(nav::elements::region_probe(
                        DOWNLOAD_DIRECTORIES_CONTROLS_REGION_ID,
                    ))
                    .child(div().flex_1().min_w_0().child(select))
                    .child(add)
                    .into_any_element()
            });
        let count = state.directories.len();
        let disks = Group::grid(DOWNLOAD_DIRECTORIES_DISKS_REGION_ID)
            .navigation_overrides(FocusOverrides::new().with(
                FocusDirection::Up,
                FocusOverrideTarget::Region {
                    region_id: DOWNLOAD_DIRECTORIES_CONTROLS_REGION_ID.into(),
                    entry_direction: Some(FocusDirection::Up),
                    initial_focus_id: None,
                    prefer_remembered_focus: Some(true),
                },
            ))
            .scope(|| {
                // six equal columns, 16px apart
                let column = (width - 5. * theme::spacing(4.)) / 6.;
                let rows = grid_rows(count);
                let row_elements: Vec<AnyElement> = rows
                    .iter()
                    .map(|row| {
                        let cards: Vec<AnyElement> = row
                            .iter()
                            .map(|&(index, start, end)| {
                                let d = &state.directories[index];
                                let span = (end - start + 1) as f32;
                                let w = column * span + theme::spacing(4.) * (span - 1.);
                                let card = UserDiskItem {
                                    focus_id: ids[index].clone(),
                                    // the exact-text translation: "Downloads" reads
                                    // "Download"
                                    title: crate::big_picture::components::exact(&d.title),
                                    path: d.path.clone().into(),
                                    free_bytes: d.free,
                                    total_bytes: d.total,
                                    selected: d.selected,
                                    show_selected_indicator: false,
                                    steal_focus_on_appear: false,
                                    disabled: false,
                                    on_click: None,
                                    margin_top: 0.,
                                };
                                // a focus item without a press (primary:
                                // "off"); an added folder: Y and its dots
                                // button open the Remove menu
                                let mut item = FocusItem::new(ids[index].clone());
                                if let Some(o) = card_overrides(count, index, &ids) {
                                    item = item.navigation_overrides(o);
                                }
                                let mut action = None;
                                if d.can_remove {
                                    let (path, card_id) = (d.path.clone(), ids[index].clone());
                                    let mut actions = nav::ItemActions::default();
                                    actions.press.y = Some({
                                        let (path, card_id) = (path.clone(), card_id.clone());
                                        Handler::new(move |_, cx| {
                                            open_directory_menu(
                                                path.clone(),
                                                &card_id,
                                                card_id.clone(),
                                                cx,
                                            )
                                        })
                                    });
                                    item = item.actions(actions);
                                    action = Some(directory_action(path, card_id, window));
                                }
                                let card = item.wrap(
                                    div()
                                        .id(SharedString::from(format!("{}-cell", ids[index])))
                                        .child(card.render_with(action)),
                                );
                                div().w(px(w)).min_w_0().child(card).into_any_element()
                            })
                            .collect();
                        div()
                            .flex()
                            .gap(px(theme::spacing(4.)))
                            .children(cards)
                            .into_any_element()
                    })
                    .collect();
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .w_full()
                    .child(nav::elements::region_probe(
                        DOWNLOAD_DIRECTORIES_DISKS_REGION_ID,
                    ))
                    .children(row_elements)
                    .into_any_element()
            });
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.))
            .w_full()
            .child(nav::elements::region_probe(DOWNLOAD_DIRECTORIES_REGION_ID))
            .child(controls)
            .child(disks)
            .into_any_element()
    });
    settings_section(
        "Downloads Directories",
        text(
            "Choose the default download location and add new directories for future game downloads.",
        ),
        Some(content),
    )
}

/// The language section: the description's "Contribute!" link and the
/// language row (a full-width secondary small button: flag, name, caret).
fn language_section(window: &mut Window) -> AnyElement {
    let _ = window;
    let language = crate::app::preferences()
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("en")
        .to_string();
    let (name, flag) = language_option(&language);
    let name_size = crate::big_picture::components::copy_size::label(14.);
    let focus_visible = nav::is_focus_visible(LANGUAGE_SECTION_BUTTON_ID);
    let pointer = nav::pointer_events();
    let description = div()
        .flex()
        .flex_wrap()
        .child(crate::big_picture::components::exact(
            "Don't see your language on the list?",
        ))
        .child("\u{a0}")
        .child(
            div()
                .id("language-section-contribute")
                .opacity(0.85)
                .underline()
                .when(pointer, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.opacity(1.))
                        .on_click(|_, _, _| {
                            crate::services::checkout::open_external(
                                "https://github.com/hydralauncher/hydra",
                            )
                        })
                })
                .child("Contribute!"),
        )
        .into_any_element();
    let row = div()
        .id(LANGUAGE_SECTION_BUTTON_ID)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(3.)))
        .w_full()
        .min_w(px(240.))
        .h(px(crate::big_picture::components::copy_size::field(40.)))
        .px(px(theme::spacing(4.)))
        .rounded(px(theme::SPACING_UNIT))
        .bg(theme::secondary())
        .border_1()
        .border_color(theme::secondary_border())
        .text_color(theme::text())
        .whitespace_nowrap()
        .transitions(|t| t.bg(css(250, crate::theme::ease_in_out)))
        .when(pointer, |d| {
            d.cursor_pointer().hover(|s| s.bg(theme::secondary_hover()))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .children(flag.map(|cc| {
                    // a colored SVG picture, 24px wide, its own height
                    gpui::img(SharedString::from(format!(
                        "images/language-flags/{cc}.svg"
                    )))
                    .w(px(24.))
                    .h(px(16.))
                    .flex_none()
                    .rounded(px(2.))
                }))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(name_size))
                        .line_height(px(name_size * 1.185))
                        .child(name),
                ),
        )
        .child(icon("caret-right", 18., theme::text()))
        .when(focus_visible, |d| {
            d.child(crate::big_picture::components::outline_around_border(
                1.,
                2.,
                theme::SPACING_UNIT,
                1.,
                theme::primary(),
            ))
        });
    let button = FocusItem::new(LANGUAGE_SECTION_BUTTON_ID)
        .navigation_overrides(FocusOverrides::new().with(
            FocusDirection::Down,
            FocusOverrideTarget::Region {
                region_id: BEHAVIOR_SECTION_REGION_ID.into(),
                entry_direction: Some(FocusDirection::Down),
                initial_focus_id: None,
                prefer_remembered_focus: Some(false),
            },
        ))
        // the language picker
        .on_click(Handler::new(|_, cx| super::language_modal::open(cx)))
        .wrap(row)
        .into_any_element();
    settings_section("Language", description, Some(button))
}

/// A language's flag.
pub(super) fn language_flag(language: &str) -> Option<&'static str> {
    Some(match language {
        "pt-BR" => "br",
        "pt-PT" => "pt",
        "en" => "us",
        "de" => "de",
        "el" => "gr",
        "es" | "ca" => "es",
        "nl" => "nl",
        "fr" => "fr",
        "hu" => "hu",
        "it" => "it",
        "pl" => "pl",
        "ru" => "ru",
        "tr" => "tr",
        "be" => "by",
        "uk" => "ua",
        "zh" => "cn",
        "id" => "id",
        "ko" => "kr",
        "da" => "dk",
        "ar" => "sa",
        "fa" => "ir",
        "fi" => "fi",
        "ro" => "ro",
        "bg" => "bg",
        "kk" => "kz",
        "cs" => "cz",
        "nb" => "no",
        "et" => "ee",
        "uz" => "uz",
        "sv" => "se",
        "lv" => "lv",
        "vi" => "vn",
        "ja" => "jp",
        "sl" => "si",
        _ => return None,
    })
}

/// The current language's own name (its `language_name`) and its flag
/// (country-flag-icons' 3x2 drawings, in `assets/images/language-flags`).
fn language_option(language: &str) -> (String, Option<&'static str>) {
    let key = if hydra_i18n::language_name(language).is_some() {
        language
    } else {
        "en"
    };
    (
        hydra_i18n::language_name(key).unwrap_or_else(|| "English".into()),
        language_flag(key),
    )
}

/// The behavior section.
fn behavior_section() -> AnyElement {
    let prefs = crate::app::preferences();
    let flag = |key: &str| prefs.get(key).and_then(Value::as_bool).unwrap_or(false);
    let run_at_startup = flag("runAtStartup");
    let usage_analytics = prefs
        .as_object()
        .is_none_or(crate::services::analytics::enabled);
    // (focus id, label, checked, disabled, preference key)
    let mut items: Vec<(&str, &str, bool, bool, &str)> = vec![
        (
            "prefer-quit-instead-of-hiding",
            "Don't hide Hydra when closing",
            flag("preferQuitInsteadOfHiding"),
            false,
            "preferQuitInsteadOfHiding",
        ),
        (
            "hide-to-tray-on-game-start",
            "Hide Hydra to tray on game startup",
            flag("hideToTrayOnGameStart"),
            false,
            "hideToTrayOnGameStart",
        ),
    ];
    // the start-up options
    items.push((
        "launch-with-system",
        "Launch Hydra on system start-up",
        run_at_startup,
        false,
        "runAtStartup",
    ));
    items.push((
        "launch-minimized",
        "Launch Hydra minimized",
        run_at_startup && flag("startMinimized"),
        !run_at_startup,
        "startMinimized",
    ));
    items.push((
        "launch-to-library-page",
        "Launch Hydra in the Library page",
        flag("launchToLibraryPage"),
        false,
        "launchToLibraryPage",
    ));
    // usage analytics, with its description
    let usage_label = crate::app::tr("settings.usage_analytics");
    if crate::services::analytics::available() {
        items.push((
            USAGE_ANALYTICS_ID,
            &usage_label,
            usage_analytics,
            false,
            crate::services::analytics::PREF,
        ));
    }
    let focusable: Vec<&str> = items.iter().filter(|i| !i.3).map(|i| i.0).collect();
    let content = Group::vertical(BEHAVIOR_SECTION_REGION_ID).scope(|| {
        let boxes: Vec<AnyElement> = items
            .iter()
            .map(|&(id, label, checked, disabled, key)| {
                let pos = focusable.iter().position(|f| *f == id);
                let mut overrides = FocusOverrides::new();
                if let Some(pos) = pos {
                    overrides.set(
                        FocusDirection::Up,
                        Some(FocusOverrideTarget::item(if pos > 0 {
                            focusable[pos - 1]
                        } else {
                            LANGUAGE_SECTION_BUTTON_ID
                        })),
                    );
                    overrides.set(
                        FocusDirection::Down,
                        Some(match focusable.get(pos + 1) {
                            Some(next) => FocusOverrideTarget::item(*next),
                            None => FocusOverrideTarget::Block,
                        }),
                    );
                }
                let key = key.to_string();
                let mut checkbox =
                    Checkbox::new(id, checked).label(crate::big_picture::components::exact(label));
                if id == USAGE_ANALYTICS_ID {
                    checkbox = checkbox
                        .secondary_text(crate::app::tr("settings.usage_analytics_description"));
                }
                checkbox
                    .block(true)
                    .disabled(disabled)
                    .navigation_overrides(overrides)
                    .on_change(move |checked, _, cx| {
                        let mut patch = Map::new();
                        patch.insert(key.clone(), Value::Bool(checked));
                        update_preferences(patch, cx);
                        // the two start-up options also set the system's auto launch
                        if key == "runAtStartup" || key == "startMinimized" {
                            let prefs = crate::app::preferences();
                            let enabled = prefs
                                .get("runAtStartup")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            let minimized = prefs
                                .get("startMinimized")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            crate::services::autolaunch::apply(enabled, minimized);
                        }
                    })
                    .render()
            })
            .collect();
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(BEHAVIOR_SECTION_REGION_ID))
            .children(boxes)
            .into_any_element()
    });
    let _ = FontWeight::NORMAL;
    settings_section(
        "Behavior",
        text("Quality of Life stuff to make your experience better."),
        Some(content),
    )
}

/// Add Directory: the `FileExplorerModal`, folders only, from the default
/// folder.
fn open_directory_picker(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    root.update(cx, |root, cx| {
        let page = &mut root.pages.settings;
        let initial = Some(page.general.default_path.clone()).filter(|p| !p.is_empty());
        page.file_picker.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: crate::app::tr("big_picture.file_explorer_select_download_directory"),
                initial_path: initial,
                select_directory: true,
                on_select: std::rc::Rc::new(|path, cx| {
                    let known = known_directory(&path);
                    if let Some(root) = crate::big_picture::root() {
                        root.update(cx, |root, cx| {
                            let picker = &mut root.pages.settings.file_picker;
                            if known {
                                picker.refuse(
                                    &path,
                                    crate::big_picture::components::exact("Folder already added"),
                                );
                            } else {
                                picker.close();
                            }
                            cx.notify();
                        });
                    }
                    if !known {
                        add_directory(&path, cx);
                    }
                }),
                ..Default::default()
            },
        );
        cx.notify();
    });
}

/// A folder's action: the dots (18, bold) of a secondary icon `Button`
/// stripped to the icon (no box, no padding, not focusable); a press opens
/// the menu at the button's center.
fn directory_action(path: String, card_id: String, window: &mut Window) -> AnyElement {
    let key = format!("{card_id}-action");
    let hover_key = key.clone();
    let el = div()
        .id(SharedString::from(key.clone()))
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme::text())
        .child(crate::big_picture::components::fx::probe(key.clone()))
        .child(crate::big_picture::components::icon(
            "dots-three-vertical-bold",
            18.,
            theme::text(),
        ))
        .when(crate::big_picture::nav::pointer_events(), |d| {
            d.cursor_pointer().on_click(move |_, _, cx| {
                open_directory_menu(path.clone(), &hover_key, card_id.clone(), cx)
            })
        });
    let _ = window;
    el.into_any_element()
}

thread_local! {
    /// The open folder menu: the folder, where it opens, the card to give the
    /// focus back to.
    static DIRECTORY_MENU: std::cell::RefCell<Option<(String, (f32, f32), String)>> =
        const { std::cell::RefCell::new(None) };
}

/// Opens the folder menu at the element's center.
fn open_directory_menu(path: String, at_id: &str, card_id: String, cx: &mut App) {
    let at = crate::big_picture::nav::item_bounds(at_id)
        .or_else(|| crate::big_picture::components::fx::bounds(at_id))
        .map(|b| (f32::from(b.center().x), f32::from(b.center().y)))
        .unwrap_or((0., 0.));
    crate::big_picture::components::context_menu::opened();
    DIRECTORY_MENU.with(|m| *m.borrow_mut() = Some((path, at, card_id)));
    crate::big_picture::pages::settings::reload_general(cx);
}

/// The folder's context menu ("Remove"), while open.
pub fn render_directory_menu(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::components::context_menu::{ContextMenu, ContextMenuItem};
    let (path, at, card_id) = DIRECTORY_MENU.with(|m| m.borrow().clone())?;
    let remove_path = path.clone();
    Some(
        ContextMenu {
            key: "download-directories".into(),
            items: vec![
                ContextMenuItem::new(format!("remove-{path}"), "Remove")
                    .icon("trash", 18.)
                    .danger(true)
                    .on_select(Handler::new(move |_, cx| {
                        remove_directory(&remove_path, cx)
                    })),
            ],
            position: at,
            on_close: Handler::new(|_, cx| {
                DIRECTORY_MENU.with(|m| *m.borrow_mut() = None);
                crate::big_picture::pages::settings::reload_general(cx);
            }),
            restore_focus_id: Some(card_id),
        }
        .render(window),
    )
}

/// Removes a folder (hydra-core's `download_directories::remove`), then
/// the local preferences. A test never removes one.
fn remove_directory(path: &str, cx: &mut App) {
    use hydra_core::download_directories as dirs;
    DIRECTORY_MENU.with(|m| *m.borrow_mut() = None);
    let fallback = crate::game::default_downloads_path();
    let prefs = crate::app::preferences()
        .as_object()
        .cloned()
        .unwrap_or_default();
    update_preferences(dirs::remove(&prefs, path, &fallback), cx);
    crate::big_picture::pages::settings::reload_general(cx);
}

/// The default downloads folder, and the folders of the settings.
fn resolved_directories() -> (String, hydra_core::download_directories::Resolved) {
    let fallback = crate::game::default_downloads_path();
    let prefs = crate::app::preferences()
        .as_object()
        .cloned()
        .unwrap_or_default();
    let resolved = hydra_core::download_directories::resolve(&prefs, &fallback);
    (fallback, resolved)
}

/// The settings list `path` already.
fn known_directory(path: &str) -> bool {
    let (fallback, resolved) = resolved_directories();
    path.trim() == fallback || resolved.all_paths.iter().any(|known| known == path.trim())
}

/// Adds the picked folder unless it is already there or the list is full
/// (hydra-core's `download_directories`), then the local preferences.
fn add_directory(path: &str, cx: &mut App) {
    use hydra_core::download_directories as dirs;
    let (fallback, resolved) = resolved_directories();
    let next = path.trim().to_string();
    if next.is_empty()
        || known_directory(&next)
        || resolved.saved_paths.len() >= dirs::MAX_OPTIONAL_DOWNLOAD_DIRECTORIES
    {
        return;
    }
    let created_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let mut directories = vec![serde_json::json!({
        "path": next, "createdAt": created_at, "source": "manual"
    })];
    directories.extend(resolved.directories.iter().map(
        |d| serde_json::json!({ "path": d.path, "createdAt": d.created_at, "source": d.source }),
    ));
    let mut wanted = Map::new();
    wanted.insert(
        "downloadsPath".into(),
        resolved
            .persisted_default_path
            .clone()
            .map_or(Value::Null, Value::from),
    );
    wanted.insert("downloadDirectories".into(), Value::Array(directories));
    update_preferences(dirs::preferences_for(&wanted, &fallback), cx);
    crate::big_picture::pages::settings::reload_general(cx);
}
