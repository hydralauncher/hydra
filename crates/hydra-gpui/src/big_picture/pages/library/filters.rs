//! The library's header: "Your Library", the toolbar (search, sort and
//! filter selects, list / grid) and the tab row with its bumper badges, on
//! the shell's `DropdownSelect`, `Tabs` and `bumper_badge`.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use hydra_bp_data::library_page::{SecondaryFilter, SortOption, ViewMode};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::ids_local as ids;
use super::{LibraryPage, page_handler};
use crate::big_picture::components::bumper_badge::bumper_badge;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::exact;
use crate::big_picture::components::input::Input;
use crate::big_picture::components::tabs::{Tabs, TabsItem};
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::theme;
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

impl LibraryPage {
    /// The header: the title, the toolbar and the tab row.
    pub(super) fn render_filters(
        &mut self,
        tabs: &[TabSpec],
        first_content_item: Option<String>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyElement {
        let this = self.this.clone();
        let down = match &first_content_item {
            Some(id) => FocusOverrideTarget::item(id.clone()),
            None => FocusOverrideTarget::Block,
        };
        let up = FocusOverrideTarget::Region {
            region_id: ids::HERO_ACTIONS_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Up),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        };
        let overrides = |left: FocusOverrideTarget, right: FocusOverrideTarget| {
            FocusOverrides::new()
                .with(FocusDirection::Left, left)
                .with(FocusDirection::Right, right)
                .with(FocusDirection::Up, up.clone())
                .with(FocusDirection::Down, down.clone())
        };
        let item = FocusOverrideTarget::item;

        let header = div().flex().child(
            div()
                .text_size(px(21.))
                .font_weight(FontWeight::BOLD)
                .line_height(theme::normal_line_height(21.))
                .child(exact("Your Library")),
        );

        let view_mode = self.view_mode;

        let toolbar = Group::horizontal(ids::FILTERS_TOOLBAR_REGION_ID)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, up.clone())
                    .with(FocusDirection::Down, down.clone()),
            )
            .scope(|| {
                let search = Input {
                    state: &self.search,
                    focus_id: ids::FILTERS_SEARCH_INPUT_ID,
                    placeholder: exact("Search library"),
                    icon_left: Some("magnifying-glass"),
                    navigation_overrides: Some(overrides(
                        nav::get_item_focus_target(nav_ids::sidebar_item_ids::LIBRARY),
                        item(ids::FILTERS_SORT_SELECT_ID),
                    )),
                    collapsed: false,
                }
                .render(window);
                let sort = {
                    let this = this.clone();
                    DropdownSelect::new(
                        ids::FILTERS_SORT_SELECT_ID,
                        self.sort_by.as_str(),
                        SORT_OPTIONS
                            .iter()
                            .map(|(value, label)| DropdownOption::new(value.as_str(), exact(label)))
                            .collect(),
                        move |value, _, cx| {
                            let value = value.to_string();
                            let _ = this.update(cx, |root, cx| {
                                root.pages.library.choose_sort(&value);
                                cx.notify();
                            });
                        },
                    )
                    .leading_icon("sort-ascending", 22.)
                    // .library-filters__select { width: fit-content }: the
                    // trigger is as wide as its content (no 220px minimum)
                    .hide_label(true)
                    .navigation_overrides(overrides(
                        item(ids::FILTERS_SEARCH_INPUT_ID),
                        item(ids::FILTERS_FILTER_SELECT_ID),
                    ))
                    .render(window)
                };
                let filter = {
                    let this = this.clone();
                    DropdownSelect::new(
                        ids::FILTERS_FILTER_SELECT_ID,
                        self.filter_by.as_str(),
                        FILTER_OPTIONS
                            .iter()
                            .map(|(value, label)| DropdownOption::new(value.as_str(), exact(label)))
                            .collect(),
                        move |value, _, cx| {
                            let value = value.to_string();
                            let _ = this.update(cx, |root, cx| {
                                root.pages.library.choose_filter(&value);
                                cx.notify();
                            });
                        },
                    )
                    .leading_icon("funnel", 20.)
                    .hide_label(true)
                    .navigation_overrides(overrides(
                        item(ids::FILTERS_SORT_SELECT_ID),
                        item(ids::FILTERS_LIST_VIEW_BUTTON_ID),
                    ))
                    .render(window)
                };
                let mut view_button = |mode: ViewMode| {
                    let (focus_id, icon_name, left, right) = match mode {
                        ViewMode::List => (
                            ids::FILTERS_LIST_VIEW_BUTTON_ID,
                            "list-dashes",
                            item(ids::FILTERS_FILTER_SELECT_ID),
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
                        .icon(icon_name, 24.)
                        .navigation_overrides(overrides(left, right))
                        .on_click(page_handler(&this, move |page, _, _| {
                            page.set_view_mode(mode);
                        }));
                    button.label = None;
                    button.render(window)
                };
                let list_button = view_button(ViewMode::List);
                let grid_button = view_button(ViewMode::Grid);
                // `@media (max-width: 1440px)`: the toolbar wraps, the
                // search grows to the selects (no 450px cap) and the view
                // buttons take a row of their own, right-aligned
                let narrow = f32::from(window.viewport_size().width) <= 1440.;
                div()
                    .relative()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(theme::spacing(4.)))
                    .when(narrow, |d| d.flex_wrap())
                    .child(nav::elements::region_probe(ids::FILTERS_TOOLBAR_REGION_ID))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(theme::spacing(3.)))
                            .when(narrow, |d| d.w_full().flex_wrap())
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .when(!narrow, |d| d.max_w(px(450.)))
                                    .child(search),
                            )
                            .child(super::hero::vertical_divider())
                            .child(sort)
                            .child(filter),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(theme::spacing(2.)))
                            .when(narrow, |d| d.w_full().justify_end())
                            .child(list_button)
                            .child(grid_button),
                    )
            });

        let tabs = self.render_tabs(tabs, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(4.)))
            .px(px(theme::spacing(16.)))
            .child(header)
            .child(toolbar)
            .child(tabs)
            .into_any_element()
    }

    /// `.library-filters__tabs`: LB, the shared `Tabs` (items not
    /// focusable; LB / RB step them while the focus is in the page), RB.
    fn render_tabs(
        &mut self,
        tabs: &[TabSpec],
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
            self.tab.clone(),
            move |value, _, cx| {
                let value = value.to_string();
                let _ = this.update(cx, |root, cx| {
                    root.pages.library.set_tab(&value);
                    cx.notify();
                });
            },
        )
        .items_focusable(false)
        .parent_region_id(ids::PAGE_REGION_ID)
        .render(window, cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .pt(px(theme::spacing(6.)))
            .pb(px(theme::spacing(4.)))
            .child(bumper_badge("LB", false))
            .child(div().flex_1().min_w_0().children(row))
            .child(bumper_badge("RB", false))
            .into_any_element()
    }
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

#[allow(unused)]
fn _handler(_: Handler) {}
