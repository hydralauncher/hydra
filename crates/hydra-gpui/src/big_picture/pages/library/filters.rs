//! The library's controls: "Your Library", the toolbar (search, sort, filter
//! and console, the collections, list / grid) and the tab row with its
//! bumper badges.

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, img, prelude::FluentBuilder, px,
};
use hydra_bp_data::library_page::{self as data, SecondaryFilter, SortOption, ViewMode};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::cards::{CardGeom, library_cover};
use super::collections::{art, console_title, is_collection_tab};
use super::ids_local as ids;
use super::{LibraryPage, page_handler};
use crate::big_picture::components::bumper_badge::bumper_badge;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::input::{Input, InputExtras, InputField};
use crate::big_picture::components::tabs::{Tabs, TabsItem};
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::{exact, icon, outline_around_border};
use crate::big_picture::layout::header::HEADER_SEARCH_INPUT_ID;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
    layout as nav_ids,
};
use crate::big_picture::theme;
use crate::theme::white;

pub const SORT_OPTIONS: [(SortOption, &str); 6] = [
    (SortOption::LastPlayed, "Last Played"),
    (SortOption::Playtime, "Most Played"),
    (SortOption::TitleAsc, "Alphabetical (A-Z)"),
    (SortOption::TitleDesc, "Alphabetical (Z-A)"),
    (SortOption::AddedDesc, "Newest Added"),
    (SortOption::AddedAsc, "Oldest Added"),
];

pub const FILTER_OPTIONS: [(SecondaryFilter, &str); 4] = [
    (SecondaryFilter::AllGames, "All Games"),
    (SecondaryFilter::Installed, "Installed"),
    (SecondaryFilter::NotInstalled, "Not Installed"),
    (SecondaryFilter::NeverPlayed, "Never Played"),
];

pub struct TabSpec {
    pub value: String,
    pub focus_id: String,
    pub label: SharedString,
}

/// The controls' sizes: a field's height, its text, a tab's text and the
/// height of the toolbar (two rows on a handheld).
struct BarSizes {
    field: f32,
    text: f32,
    tab: f32,
    toolbar: f32,
}

const TV: BarSizes = BarSizes {
    field: 64.,
    text: 24.,
    tab: 20.,
    toolbar: 64.,
};
const HANDHELD: BarSizes = BarSizes {
    field: 52.,
    text: 18.,
    tab: 16.,
    toolbar: 116.,
};
/// Over the controls, "Your Library" with its gap, and the tab row.
const TOP: f32 = 16.;
const TITLE_HEIGHT: f32 = 52.;
const TABS_HEIGHT: f32 = 80.;
/// A field's side padding.
const FIELD_PADDING: f32 = 18.;
const FIELD_LINE: f32 = 1.185;
const FIELD_CARET: f32 = 18.;
const SEARCH_WIDTH: f32 = 450.;
const DISABLED: f32 = 0.4;
/// The focused field's border, and the line around it.
const FOCUS_BORDER: f32 = 0.505;
const FOCUS_LINE: f32 = 0.35;
/// The first collection's covers on the Collections button.
const MINI_COVERS: usize = 3;
const MINI_COVER_WIDTH: f32 = 22.;
const MINI_COVER_STEP: f32 = 14.;
const MINI_COVER_RADIUS: f32 = 3.;
const CONSOLE_PICTURE: (f32, f32) = (44., 32.);

fn bar(tv: bool) -> &'static BarSizes {
    if tv { &TV } else { &HANDHELD }
}

/// How high the controls are on `tab`.
pub(super) fn height(tab: &str, tv: bool) -> f32 {
    let title = if is_collection_tab(tab) {
        0.
    } else {
        TITLE_HEIGHT
    };
    TOP + title + bar(tv).toolbar + TABS_HEIGHT
}

/// A button in the toolbar's look; `picture` leads its text.
struct BarButton {
    id: &'static str,
    picture: AnyElement,
    label: SharedString,
    /// It opens a choice.
    caret: bool,
    disabled: bool,
    overrides: FocusOverrides,
    on_click: Handler,
}

impl BarButton {
    fn render(self, sizes: &BarSizes) -> AnyElement {
        let focused = nav::is_focus_visible(self.id);
        let pointer = nav::pointer_events() && !self.disabled;
        let color = if self.disabled {
            theme::text_secondary()
        } else {
            theme::text()
        };
        let button = div()
            .id(self.id)
            .relative()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .h(px(sizes.field))
            .px(px(FIELD_PADDING))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(if focused {
                white(FOCUS_BORDER)
            } else {
                theme::secondary_border()
            })
            .bg(theme::background())
            .text_size(px(sizes.text))
            .line_height(px((sizes.text * FIELD_LINE).round()))
            .text_color(color)
            .when(self.disabled, |d| d.opacity(DISABLED))
            .when(pointer && !focused, |d| {
                d.hover(|s| s.border_color(theme::secondary_hover()))
            })
            .child(self.picture)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(self.label),
            )
            .when(self.caret, |d| {
                d.child(icon("caret-down", FIELD_CARET, theme::text_secondary()))
            })
            .when(focused, |d| {
                d.child(outline_around_border(
                    1.,
                    0.,
                    theme::spacing(2.),
                    1.,
                    white(FOCUS_LINE),
                ))
            });
        if self.disabled {
            return button.into_any_element();
        }
        FocusItem::new(self.id)
            .label(self.id)
            .navigation_overrides(self.overrides)
            .on_click(self.on_click)
            .wrap(button)
            .into_any_element()
    }
}

impl LibraryPage {
    /// The header: the title, the toolbar and the tab row.
    pub(super) fn render_filters(
        &mut self,
        tab: &str,
        tabs: &[TabSpec],
        first_content_item: Option<String>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyElement {
        let tv = Sizes::is_tv(window);
        let sizes = bar(tv);
        let collection = is_collection_tab(tab);
        let this = self.this.clone();
        let item = |id: &str| FocusOverrideTarget::item(id);
        let down = match &first_content_item {
            Some(id) => item(id),
            None => FocusOverrideTarget::Block,
        };
        let up = if collection {
            item(HEADER_SEARCH_INPUT_ID)
        } else {
            FocusOverrideTarget::Region {
                region_id: ids::HERO_ACTIONS_REGION_ID.into(),
                entry_direction: Some(FocusDirection::Up),
                initial_focus_id: None,
                prefer_remembered_focus: None,
            }
        };
        let overrides = |left: FocusOverrideTarget, right: FocusOverrideTarget| {
            FocusOverrides::new()
                .with(FocusDirection::Left, left)
                .with(FocusDirection::Right, right)
                .with(FocusDirection::Up, up.clone())
                .with(FocusDirection::Down, down.clone())
        };

        let title = (!collection).then(|| {
            div()
                .h(px(TITLE_HEIGHT))
                .text_size(px(Sizes::of(window).body))
                .font_weight(FontWeight::BOLD)
                .line_height(theme::normal_line_height(Sizes::of(window).body))
                .child(exact("Your Library"))
        });

        let view_mode = self.view_mode;
        let has_consoles = !self.data.consoles.is_empty();
        let console_works = has_consoles && tab != "moderns";
        // the console is skipped where it doesn't work
        let before_collections = if console_works {
            ids::FILTERS_CONSOLE_SELECT_ID
        } else {
            ids::FILTERS_FILTER_SELECT_ID
        };
        let after_filter = if console_works {
            ids::FILTERS_CONSOLE_SELECT_ID
        } else {
            ids::FILTERS_COLLECTIONS_BUTTON_ID
        };
        let mini = self.collections_picture(sizes, window);

        let toolbar = Group::horizontal(ids::FILTERS_TOOLBAR_REGION_ID)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, up.clone())
                    .with(FocusDirection::Down, down.clone()),
            )
            .scope(|| {
                let search = InputField {
                    input: Input {
                        state: &self.search,
                        focus_id: ids::FILTERS_SEARCH_INPUT_ID,
                        placeholder: exact("Search library"),
                        icon_left: Some("magnifying-glass"),
                        navigation_overrides: Some(overrides(
                            nav::get_item_focus_target(nav_ids::sidebar_item_ids::LIBRARY),
                            item(ids::FILTERS_SORT_SELECT_ID),
                        )),
                        collapsed: false,
                    },
                    extras: InputExtras {
                        size: Some((sizes.text, sizes.field)),
                        ..Default::default()
                    },
                }
                .render(window);
                let select = |id: &'static str,
                              value: &str,
                              options: Vec<DropdownOption>,
                              choose: fn(&mut LibraryPage, &str)| {
                    let this = this.clone();
                    DropdownSelect::new(id, value, options, move |value, _, cx| {
                        let value = value.to_string();
                        let _ = this.update(cx, |root, cx| {
                            choose(&mut root.pages.library, &value);
                            cx.notify();
                        });
                    })
                    .text_size(sizes.text)
                    .trigger_size(sizes.field, FIELD_PADDING)
                    .hide_label(true)
                };
                let sort = select(
                    ids::FILTERS_SORT_SELECT_ID,
                    self.sort_by.as_str(),
                    SORT_OPTIONS
                        .iter()
                        .map(|(value, label)| DropdownOption::new(value.as_str(), exact(label)))
                        .collect(),
                    LibraryPage::choose_sort,
                )
                .leading_icon("sort-ascending", sizes.text)
                .navigation_overrides(overrides(
                    item(ids::FILTERS_SEARCH_INPUT_ID),
                    item(ids::FILTERS_FILTER_SELECT_ID),
                ))
                .render(window);
                let filter = select(
                    ids::FILTERS_FILTER_SELECT_ID,
                    self.filter_by.as_str(),
                    FILTER_OPTIONS
                        .iter()
                        .map(|(value, label)| DropdownOption::new(value.as_str(), exact(label)))
                        .collect(),
                    LibraryPage::choose_filter,
                )
                .leading_icon("funnel", sizes.text)
                .navigation_overrides(overrides(
                    item(ids::FILTERS_SORT_SELECT_ID),
                    item(after_filter),
                ))
                .render(window);
                let console = has_consoles.then(|| {
                    let chosen =
                        data::active_console(tab, &self.console, &self.data.consoles).to_string();
                    BarButton {
                        id: ids::FILTERS_CONSOLE_SELECT_ID,
                        picture: console_picture(&chosen, sizes, window),
                        label: console_title(&chosen),
                        caret: true,
                        disabled: !console_works,
                        overrides: overrides(
                            item(ids::FILTERS_FILTER_SELECT_ID),
                            item(ids::FILTERS_COLLECTIONS_BUTTON_ID),
                        ),
                        on_click: page_handler(&this, |page, window, _| page.open_consoles(window)),
                    }
                    .render(sizes)
                });
                let collections = BarButton {
                    id: ids::FILTERS_COLLECTIONS_BUTTON_ID,
                    picture: mini,
                    label: exact("Collections"),
                    caret: false,
                    disabled: false,
                    overrides: overrides(
                        item(before_collections),
                        item(ids::FILTERS_LIST_VIEW_BUTTON_ID),
                    ),
                    on_click: page_handler(&this, |page, window, cx| page.open_browser(window, cx)),
                }
                .render(sizes);
                let mut view_button = |mode: ViewMode| {
                    let (focus_id, icon_name, left, right) = match mode {
                        ViewMode::List => (
                            ids::FILTERS_LIST_VIEW_BUTTON_ID,
                            "list-dashes",
                            item(ids::FILTERS_COLLECTIONS_BUTTON_ID),
                            item(ids::FILTERS_GRID_VIEW_BUTTON_ID),
                        ),
                        ViewMode::Grid => (
                            ids::FILTERS_GRID_VIEW_BUTTON_ID,
                            "squares-four",
                            item(ids::FILTERS_LIST_VIEW_BUTTON_ID),
                            FocusOverrideTarget::Block,
                        ),
                    };
                    let mut button = Button::new(focus_id, "")
                        .variant(if view_mode == mode {
                            Variant::Primary
                        } else {
                            Variant::Secondary
                        })
                        .size(Size::Icon)
                        .icon_square(sizes.field)
                        .icon(icon_name, sizes.text)
                        .navigation_overrides(overrides(left, right))
                        .on_click(page_handler(&this, move |page, _, _| {
                            page.set_view_mode(mode);
                        }));
                    button.label = None;
                    button.render(window)
                };
                let list_button = view_button(ViewMode::List);
                let grid_button = view_button(ViewMode::Grid);
                div()
                    .relative()
                    .flex()
                    .h(px(sizes.toolbar))
                    .justify_between()
                    .gap(px(theme::spacing(3.)))
                    // on a handheld the buttons take a row of their own
                    .when(!tv, |d| d.flex_col())
                    .child(nav::elements::region_probe(ids::FILTERS_TOOLBAR_REGION_ID))
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .h(px(sizes.field))
                            .items_center()
                            .gap(px(theme::spacing(3.)))
                            .when(tv, |d| d.flex_1())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .when(tv, |d| d.max_w(px(SEARCH_WIDTH)))
                                    .child(search),
                            )
                            .child(sort)
                            .child(filter)
                            .children(console),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .h(px(sizes.field))
                            .items_center()
                            .justify_end()
                            .gap(px(theme::spacing(2.)))
                            .child(collections)
                            .child(list_button)
                            .child(grid_button),
                    )
            });

        let tabs = self.render_tabs(tab, tabs, sizes, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .h(px(height(tab, tv)))
            .pt(px(TOP))
            .px(px(theme::spacing(16.)))
            .children(title)
            .child(toolbar)
            .child(tabs)
            .into_any_element()
    }

    /// The covers of the first collection, else a folder.
    fn collections_picture(&mut self, sizes: &BarSizes, window: &mut Window) -> AnyElement {
        let covers = self.first_covers(MINI_COVERS);
        if covers.is_empty() {
            return icon("folder", sizes.text, theme::text()).into_any_element();
        }
        let geom = CardGeom::new(MINI_COVER_WIDTH + 2.);
        let width = MINI_COVER_WIDTH + MINI_COVER_STEP * (covers.len() - 1) as f32;
        let covers: Vec<_> = covers
            .iter()
            .enumerate()
            .rev()
            .map(|(index, row)| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(index as f32 * MINI_COVER_STEP))
                    .w(px(geom.cover_w))
                    .h(px(geom.cover_h))
                    .rounded(px(MINI_COVER_RADIUS))
                    .overflow_hidden()
                    .bg(theme::surface())
                    .children(library_cover(row, geom, window).media)
            })
            .collect();
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(geom.cover_h))
            .children(covers)
            .into_any_element()
    }

    /// LB, the tabs (LB / RB step them while the focus is in the page), RB.
    fn render_tabs(
        &mut self,
        tab: &str,
        tabs: &[TabSpec],
        sizes: &BarSizes,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyElement {
        let this = self.this.clone();
        let items = tabs
            .iter()
            .map(|tab| TabsItem::new(tab.value.clone(), tab.label.clone()).id(tab.focus_id.clone()))
            .collect();
        let row = Tabs::new(
            "library-filters-tabs",
            items,
            tab.to_string(),
            move |value, window, cx| {
                let value = value.to_string();
                let _ = this.update(cx, |root, cx| {
                    root.pages.library.step_tab(&value, window);
                    cx.notify();
                });
            },
        )
        .text_size(sizes.tab)
        .items_focusable(false)
        .parent_region_id(ids::PAGE_REGION_ID)
        .render(window, cx);
        div()
            .flex()
            .flex_none()
            .h(px(TABS_HEIGHT))
            .items_center()
            .gap(px(theme::spacing(3.)))
            .child(bumper_badge("LB", false))
            .child(div().flex_1().min_w_0().children(row))
            .child(bumper_badge("RB", false))
            .into_any_element()
    }
}

/// The chosen console's picture, else a controller.
fn console_picture(console: &str, sizes: &BarSizes, window: &Window) -> AnyElement {
    let Some(name) = art::console_picture(console) else {
        return icon("game-controller", sizes.text, theme::text()).into_any_element();
    };
    let scale = window.scale_factor();
    let (w, h) = CONSOLE_PICTURE;
    let size = ((w * scale).round() as u32, (h * scale).round() as u32);
    div()
        .flex()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .items_center()
        .justify_center()
        .children(art::console(name, size).ready().map(|(image, (w, h))| {
            img(ImageSource::Render(image))
                .w(px(w as f32 / scale))
                .h(px(h as f32 / scale))
        }))
        .into_any_element()
}

/// A tab label's laid-out width (14px, regular), before rounding.
pub(in crate::big_picture) fn text_width(text: &SharedString, window: &mut Window) -> f32 {
    let mut style = window.text_style();
    style.font_family = theme::FONT.into();
    style.font_size = px(14.).into();
    style.font_weight = FontWeight::NORMAL;
    let run = style.to_run(text.len());
    let line = window
        .text_system()
        .shape_line(text.clone(), px(14.), &[run]);
    f32::from(line.width)
}
