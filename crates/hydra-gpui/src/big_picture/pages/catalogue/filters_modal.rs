//! The Filters sidebar modal. A tab per filter type, the search field over
//! a virtual list of 56px checkbox rows, and, while anything is selected,
//! the "selected" column on the right (its width 0 to 256px, 220ms
//! cubic-bezier(0.4, 0, 0.2, 1); its opacity 140ms easeOut after 40ms, out
//! in 80ms). Switching tabs fades the list out (180ms
//! cubic-bezier(0.22, 1, 0.36, 1)), swaps it after 140ms and fades it in.
//! Up / down move through the list a row at a time and keep the row
//! centred (an 180ms easeOutCubic scroll), right / left cross to the
//! selected column and back, holding X clears the selection.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::FocusDirection;
use hydra_bp_nav::screen_actions::ScreenActionDefinition;

use super::CataloguePage;
use super::data::{FilterType, Update, js_number};
use super::header::chip_color;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::sidebar_modal::{
    SidebarModal, SidebarModalState, SidebarModalTab,
};
use crate::big_picture::components::{css, exact, icon};
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

const MODAL_ID: &str = "sidebar-modal-catalogue-filters";
const FOCUS_PREFIX: &str = "catalogue-filters-modal";
const SELECTED_FOCUS_PREFIX: &str = "catalogue-filters-modal-selected";
const ITEM_HEIGHT: f32 = 56.;
/// Rows shown before the list's viewport is measured.
const FALLBACK_VISIBLE_ITEMS: usize = 8;
const SCROLL_MS: f32 = 180.;
const FADE_SWAP_MS: u64 = 140;
/// The selected column's full width.
const SELECTED_WIDTH: f32 = 256.;

const ALL_TYPES: [FilterType; 6] = [
    FilterType::Platforms,
    FilterType::Genres,
    FilterType::Tags,
    FilterType::DownloadSourceIds,
    FilterType::Publishers,
    FilterType::Developers,
];

/// The focus id of a filter type's search field.
fn input_focus_id(filter: FilterType) -> &'static str {
    match filter {
        FilterType::Platforms => "catalogue-filters-modal:input:platforms",
        FilterType::Genres => "catalogue-filters-modal:input:genres",
        FilterType::Tags => "catalogue-filters-modal:input:tags",
        FilterType::DownloadSourceIds => "catalogue-filters-modal:input:downloadSourceIds",
        FilterType::Publishers => "catalogue-filters-modal:input:publishers",
        FilterType::Developers => "catalogue-filters-modal:input:developers",
    }
}

fn filter_from_key(key: &str) -> Option<FilterType> {
    ALL_TYPES.into_iter().find(|f| f.key() == key)
}

/// One row of a filter list.
#[derive(Clone, Debug)]
struct ListItem {
    label: String,
    value: String,
    focus_id: String,
}

/// The rows of a filter's entries whose label contains the search term.
fn list_items(
    entries: &[(String, String)],
    filter: FilterType,
    term: &str,
    prefix: &str,
) -> Vec<ListItem> {
    let term = term.to_lowercase();
    entries
        .iter()
        .filter(|(label, _)| term.is_empty() || label.to_lowercase().contains(&term))
        .map(|(label, value)| ListItem {
            label: label.clone(),
            value: value.clone(),
            focus_id: format!(
                "{prefix}:catalogue-filter-checkbox:{}:{value}",
                filter.key()
            ),
        })
        .collect()
}

/// The virtual list's scroll and its tween.
#[derive(Default)]
struct ListScroll {
    top: f32,
    tween: Option<(f32, f32, Instant)>,
}

impl ListScroll {
    fn value(&mut self, now: Instant, window: &mut Window) -> f32 {
        if let Some((from, to, start)) = self.tween {
            let t = (now.duration_since(start).as_secs_f32() * 1000. / SCROLL_MS).clamp(0., 1.);
            let eased = 1. - (1. - t).powi(3);
            self.top = from + (to - from) * eased;
            if t >= 1. {
                self.top = to;
                self.tween = None;
            } else {
                window.request_animation_frame();
            }
        }
        self.top
    }

    fn animate_to(&mut self, target: f32) {
        if (target - self.top).abs() < f32::EPSILON {
            self.tween = None;
            return;
        }
        self.tween = Some((self.top, target, Instant::now()));
    }

    fn wheel(&mut self, delta: f32, smooth: bool, max: f32) {
        if smooth {
            let target = self.tween.map_or(self.top, |(_, to, _)| to);
            self.animate_to((target - delta).clamp(0., max));
        } else {
            self.jump((self.top - delta).clamp(0., max));
        }
    }

    fn jump(&mut self, top: f32) {
        self.tween = None;
        self.top = top;
    }
}

/// The modal's state, kept while the page is mounted.
pub struct FiltersModal {
    pub frame: SidebarModalState,
    pub visible: bool,
    active: FilterType,
    displayed: FilterType,
    fading: bool,
    fade_generation: u64,
    inputs: HashMap<FilterType, InputState>,
    lists: HashMap<FilterType, ListScroll>,
    /// The last focused row of each filter type's list.
    last_main: HashMap<FilterType, String>,
    last_selected: Option<String>,
    selected_scroll: ScrollHandle,
    /// The selected column: shown, its width and opacity.
    side_shown: Option<bool>,
    side_width: Tween,
    side_opacity: Tween,
}

impl Default for FiltersModal {
    fn default() -> Self {
        FiltersModal {
            frame: SidebarModalState::default(),
            visible: false,
            active: FilterType::Genres,
            displayed: FilterType::Genres,
            fading: false,
            fade_generation: 0,
            inputs: HashMap::new(),
            lists: HashMap::new(),
            last_main: HashMap::new(),
            last_selected: None,
            selected_scroll: ScrollHandle::new(),
            side_shown: None,
            side_width: Tween::new(0., 220., side_ease),
            side_opacity: Tween::new(0., 140., crate::big_picture::motion::ease_out),
        }
    }
}

fn side_ease(t: f32) -> f32 {
    crate::theme::cubic_bezier(0.4, 0., 0.2, 1., t)
}

fn modal(page: &mut CataloguePage) -> &mut FiltersModal {
    &mut page.filters
}

/// A handler that runs `f` on the catalogue page and redraws.
fn page_handler(
    page: &CataloguePage,
    f: impl Fn(&mut CataloguePage, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = page.this.clone();
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        let _ = this.update(cx, |root, cx| {
            f(&mut root.pages.catalogue, window, cx);
            cx.notify();
        });
    })
}

impl CataloguePage {
    /// Opens the modal.
    pub(super) fn show_filters(&mut self) {
        self.filters.visible = true;
        self.filters.frame.set_visible(true);
    }

    /// Closes the modal.
    fn hide_filters(&mut self) {
        self.filters.visible = false;
        self.filters_open = false;
        self.filters.frame.set_visible(false);
    }

    /// The filter types of the current mode.
    fn filter_types(&self) -> Vec<FilterType> {
        match self.values.mode {
            super::data::Mode::Classics => super::data::CLASSICS_FILTER_TYPES.to_vec(),
            super::data::Mode::Modern => super::data::MODERN_FILTER_TYPES.to_vec(),
        }
    }

    /// Switches the tab: the list fades out, swaps 140ms later, then fades
    /// back in.
    fn set_active_filter(&mut self, filter: FilterType, cx: &mut Context<BigPicture>) {
        let m = &mut self.filters;
        m.active = filter;
        if m.active == m.displayed {
            return;
        }
        m.fading = true;
        m.fade_generation += 1;
        let generation = m.fade_generation;
        let this = self.this.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(FADE_SWAP_MS))
                .await;
            let _ = this.update(cx, |root, cx| {
                let m = &mut root.pages.catalogue.filters;
                if m.fade_generation == generation {
                    m.displayed = m.active;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The values of `filter` without / with `value`.
    fn toggled(&self, filter: FilterType, value: &str, checked: bool) -> Update {
        if filter == FilterType::Tags {
            let mut tags: Vec<f64> = self.values.tags.clone();
            if checked {
                if let Ok(n) = value.parse::<f64>() {
                    tags.push(n);
                }
            } else {
                tags.retain(|t| js_number(*t) != value);
            }
            return Update::Tags(tags);
        }
        let mut list = self.values.strings(filter);
        if checked {
            list.push(value.to_string());
        } else {
            list.retain(|v| v != value);
        }
        Update::Strings(filter, list)
    }

    /// The selected values of every filter type, as rows.
    fn selected_items(&self) -> Vec<(FilterType, ListItem)> {
        self.filter_types()
            .into_iter()
            .flat_map(|filter| {
                let selected = self.values.strings(filter);
                if selected.is_empty() {
                    return Vec::new();
                }
                list_items(
                    &self.meta.entries(filter, self.values.mode),
                    filter,
                    "",
                    SELECTED_FOCUS_PREFIX,
                )
                .into_iter()
                .filter(|item| selected.contains(&item.value))
                .map(|item| (filter, item))
                .collect()
            })
            .collect()
    }

    fn term(&self, filter: FilterType, cx: &gpui::App) -> String {
        self.filters
            .inputs
            .get(&filter)
            .map(|s| s.value(cx))
            .unwrap_or_default()
    }

    /// The list's height for `count` rows: the viewport's when they overflow.
    fn list_height(&self, count: usize) -> f32 {
        let viewport =
            crate::big_picture::components::fx::bounds("catalogue-filters-list-viewport")
                .map(|b| f32::from(b.size.height));
        let visible = match viewport {
            None => FALLBACK_VISIBLE_ITEMS,
            Some(h) => ((h / ITEM_HEIGHT).floor() as usize).max(1),
        };
        let rows = ITEM_HEIGHT * count.min(visible) as f32;
        match viewport {
            Some(h) if count > visible => h,
            _ => rows,
        }
    }

    /// Scrolls the list to a row (centred, or at the top), then focuses the
    /// row once it is drawn.
    fn focus_list_item(
        &mut self,
        index: usize,
        centered: bool,
        items: &[ListItem],
        window: &mut Window,
    ) {
        let Some(item) = items.get(index) else {
            return;
        };
        let height = self.list_height(items.len());
        let max_top = (items.len() as f32 * ITEM_HEIGHT - height).max(0.);
        let list = self
            .filters
            .lists
            .entry(self.filters.displayed)
            .or_default();
        if centered {
            let target = index as f32 * ITEM_HEIGHT - (height - ITEM_HEIGHT) / 2.;
            list.animate_to(target.clamp(0., max_top));
        } else {
            // the row at the top
            list.jump((index as f32 * ITEM_HEIGHT).clamp(0., max_top));
        }
        nav::request_focus_when_available(&item.focus_id, window);
        // an event handler: the page's notify draws the next frame
        window.refresh();
    }

    /// Focuses the active list's last focused row while it is still listed,
    /// else the search field.
    fn focus_last_main(&mut self, items: &[ListItem], window: &mut Window) {
        let active = self.filters.active;
        let search = input_focus_id(active);
        let last = self.filters.last_main.get(&active).cloned();
        if let Some(last) = last
            && last != search
            && let Some(index) = items.iter().position(|i| i.focus_id == last)
        {
            self.focus_list_item(index, true, items, window);
            return;
        }
        nav::set_focus(search, window);
    }

    /// Clears the selection (holding X, or the button).
    fn clear_selected(
        &mut self,
        items: &[ListItem],
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        let updates: Vec<Update> = self
            .filter_types()
            .into_iter()
            .map(|filter| match filter {
                FilterType::Tags => Update::Tags(vec![]),
                f => Update::Strings(f, vec![]),
            })
            .collect();
        self.update_search_params(&updates, cx);
        self.focus_last_main(items, window);
    }

    /// The modal, while it is mounted.
    pub(super) fn render_filters_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        let now = Instant::now();
        // the search fields live with the page
        if self.filters.inputs.is_empty() {
            for filter in ALL_TYPES {
                let input = InputState::new(cx);
                cx.subscribe(
                    &input.text,
                    move |_: &mut BigPicture,
                          state,
                          _: &gpui_elements::editable_text::TextChanged,
                          cx| {
                        crate::services::analytics::searched(
                            crate::analytics_names::catalogue_field(filter.key()),
                            state.read(cx).as_str(),
                        );
                    },
                )
                .detach();
                self.filters.inputs.insert(filter, input);
            }
        }
        let types = self.filter_types();
        if !types.contains(&self.filters.active) {
            let first = types.first().copied().unwrap_or(FilterType::Genres);
            self.set_active_filter(first, cx);
        }
        // the fade: in on the frame after the swap
        if self.filters.fading && self.filters.active == self.filters.displayed {
            let this = self.this.clone();
            window.on_next_frame(move |_, cx| {
                let _ = this.update(cx, |root, cx| {
                    root.pages.catalogue.filters.fading = false;
                    cx.notify();
                });
            });
        }
        let fade = crate::big_picture::components::fx::level(
            "catalogue-filters-list-fade",
            !self.filters.fading,
            180.,
            crate::big_picture::components::modal::out_quint,
            window,
        );

        let active = self.filters.active;
        let displayed = self.filters.displayed;
        let mode = self.values.mode;
        let active_items = list_items(
            &self.meta.entries(active, mode),
            active,
            &self.term(active, cx),
            FOCUS_PREFIX,
        );
        let displayed_items = if displayed == active {
            active_items.clone()
        } else {
            list_items(
                &self.meta.entries(displayed, mode),
                displayed,
                &self.term(displayed, cx),
                FOCUS_PREFIX,
            )
        };
        let selected = self.selected_items();

        // the last focused row of each column follows the focus
        let current = nav::current_focus_id();
        let search_id = input_focus_id(active);
        if self.filters.visible
            && let Some(current) = &current
        {
            if current == search_id || active_items.iter().any(|i| &i.focus_id == current) {
                self.filters.last_main.insert(active, current.clone());
            }
            if selected.iter().any(|(_, i)| &i.focus_id == current) {
                self.filters.last_selected = Some(current.clone());
            }
        }
        let last_main = self
            .filters
            .last_main
            .get(&active)
            .filter(|id| *id == search_id || active_items.iter().any(|i| &i.focus_id == *id))
            .cloned()
            .unwrap_or_else(|| search_id.to_string());
        let last_selected = if selected.is_empty() {
            None
        } else {
            self.filters
                .last_selected
                .clone()
                .filter(|id| selected.iter().any(|(_, i)| &i.focus_id == id))
                .or_else(|| selected.first().map(|(_, i)| i.focus_id.clone()))
        };

        self.screen_actions(
            &active_items,
            &selected,
            last_selected.clone(),
            current.as_deref(),
        );

        // the selected column's presence (no transition on the first frame)
        let has_selected = !selected.is_empty();
        let m = &mut self.filters;
        match m.side_shown {
            None => {
                m.side_width
                    .jump(if has_selected { SELECTED_WIDTH } else { 0. });
                m.side_opacity.jump(if has_selected { 1. } else { 0. });
                m.side_shown = Some(has_selected);
            }
            Some(shown) if shown != has_selected => {
                m.side_width
                    .set(if has_selected { SELECTED_WIDTH } else { 0. }, now);
                m.side_opacity = if has_selected {
                    Tween::new(
                        m.side_opacity.value(now),
                        140.,
                        crate::big_picture::motion::ease_out,
                    )
                    .delay(40.)
                } else {
                    Tween::new(
                        m.side_opacity.value(now),
                        80.,
                        crate::big_picture::motion::ease_out,
                    )
                };
                m.side_opacity.set(if has_selected { 1. } else { 0. }, now);
                m.side_shown = Some(has_selected);
            }
            _ => {}
        }
        let side_w = m.side_width.value(now);
        let side_opacity = m.side_opacity.value(now);
        if m.side_width.running(now) || m.side_opacity.running(now) {
            window.request_animation_frame();
        }

        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let mut modal = SidebarModal::controlled(
            MODAL_ID,
            exact("Filters"),
            active.key(),
            page_handler(self, |page, _, _| page.hide_filters()),
        );
        modal.tabs = types
            .iter()
            .map(|f| SidebarModalTab::new(f.key(), exact(f.label())))
            .collect();
        modal.content_entry_focus_id = Some(last_main.clone());
        modal.on_active_tab_change = Some({
            let this = self.this.clone();
            Rc::new(move |key, _, cx| {
                let Some(filter) = filter_from_key(key) else {
                    return;
                };
                let _ = this.update(cx, |root, cx| {
                    root.pages.catalogue.set_active_filter(filter, cx);
                    cx.notify();
                });
            })
        });
        // min width min(92%, 1152px), max width min(92%, 1344px) of the
        // window, height min(672px, the window's - 64px)
        let base = (vw * 0.92).min(1024.);
        modal.width = Some(base.max((vw * 0.92).min(1152.)).min((vw * 0.92).min(1344.)));
        modal.height = Some(672f32.min(vh - 64.));
        modal.content_overflow_hidden = true;

        // the frame's state leaves the page while the content renders
        let mut frame = std::mem::take(&mut self.filters.frame);
        let rendered = modal.render(&mut frame, window, |_, window| {
            self.render_filters_content(
                displayed,
                &displayed_items,
                &selected,
                fade,
                side_w,
                side_opacity,
                window,
                cx,
            )
        });
        self.filters.frame = frame;
        if let Some(el) = rendered {
            crate::big_picture::components::modal::layer_portal(el);
        }
    }

    /// The modal's navigation and the hold-X action.
    fn screen_actions(
        &mut self,
        items: &[ListItem],
        selected: &[(FilterType, ListItem)],
        last_selected: Option<String>,
        current: Option<&str>,
    ) {
        let mut actions = nav::ScreenActionSet::default();
        let visible = self.filters.visible;
        let search_id = input_focus_id(self.filters.active);
        let item_index = current.and_then(|c| items.iter().position(|i| i.focus_id == c));
        let selected_index =
            current.and_then(|c| selected.iter().position(|(_, i)| i.focus_id == c));
        let has_search = current == Some(search_id);
        let has_main = visible && (has_search || item_index.is_some());
        let has_side = visible && selected_index.is_some();
        let items: Rc<Vec<ListItem>> = Rc::new(items.to_vec());
        let selected_ids: Rc<Vec<String>> =
            Rc::new(selected.iter().map(|(_, i)| i.focus_id.clone()).collect());

        // up / down within a list
        let vertical = |down: bool| {
            let items = items.clone();
            let selected_ids = selected_ids.clone();
            page_handler(self, move |page, window, _| {
                if let Some(index) = selected_index {
                    let next = if down {
                        index + 1
                    } else {
                        index.wrapping_sub(1)
                    };
                    if let Some(id) = selected_ids.get(next) {
                        nav::set_focus(id, window);
                    }
                    return;
                }
                if has_search {
                    if down && !items.is_empty() {
                        page.focus_list_item(0, false, &items, window);
                    }
                    return;
                }
                let Some(index) = item_index else {
                    nav::move_focus(
                        if down {
                            FocusDirection::Down
                        } else {
                            FocusDirection::Up
                        },
                        window,
                    );
                    return;
                };
                if !down && index == 0 {
                    nav::set_focus(search_id, window);
                    return;
                }
                let next = if down { index + 1 } else { index - 1 };
                if next < items.len() {
                    page.focus_list_item(next, true, &items, window);
                }
            })
        };
        // right / left between the list and the selected column
        let horizontal = |right: bool| {
            let items = items.clone();
            let last_selected = last_selected.clone();
            page_handler(self, move |page, window, _| {
                if right && (has_search || item_index.is_some()) {
                    if let Some(id) = &last_selected {
                        nav::set_focus(id, window);
                    }
                    return;
                }
                if !right && selected_index.is_some() {
                    page.focus_last_main(&items, window);
                    return;
                }
                if right && selected_index.is_some() {
                    return;
                }
                nav::move_focus(
                    if right {
                        FocusDirection::Right
                    } else {
                        FocusDirection::Left
                    },
                    window,
                );
            })
        };
        if has_main {
            actions.direction.right = Some(ScreenActionDefinition::Handler(horizontal(true)));
            actions.direction.up = Some(ScreenActionDefinition::Handler(vertical(false)));
            actions.direction.down = Some(ScreenActionDefinition::Handler(vertical(true)));
        } else if has_side {
            actions.direction.left = Some(ScreenActionDefinition::Handler(horizontal(false)));
            actions.direction.right = Some(ScreenActionDefinition::Handler(horizontal(true)));
            actions.direction.up = Some(ScreenActionDefinition::Handler(vertical(false)));
            actions.direction.down = Some(ScreenActionDefinition::Handler(vertical(true)));
        }
        nav::screen_actions("catalogue-filters-modal-navigation", actions);

        let mut hold = nav::ScreenActionSet::default();
        if visible && !selected.is_empty() {
            let items = items.clone();
            hold.hold.x = Some(ScreenActionDefinition::Handler(page_handler(
                self,
                move |page, window, cx| page.clear_selected(&items, window, cx),
            )));
        }
        nav::screen_actions("catalogue-filters-modal-clear", hold);
    }

    #[allow(clippy::too_many_arguments)]
    fn render_filters_content(
        &mut self,
        displayed: FilterType,
        items: &[ListItem],
        selected: &[(FilterType, ListItem)],
        fade: f32,
        side_w: f32,
        side_opacity: f32,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let now = Instant::now();
        let color = chip_color(displayed.color());
        let checked_values = self.values.strings(displayed);

        // the search field of the displayed type
        let search = self.filters.inputs.get(&displayed).map(|state| {
            InputField {
                input: Input {
                    state,
                    focus_id: input_focus_id(displayed),
                    placeholder: format!("Search {}", displayed.label().to_lowercase()).into(),
                    icon_left: Some("magnifying-glass"),
                    navigation_overrides: None,
                    collapsed: false,
                },
                extras: InputExtras {
                    icon_left_size: Some(24.),
                    ..Default::default()
                },
            }
            .render(window)
        });

        // the virtual list: rows inside the scroll window, plus one each side
        let height = self.list_height(items.len());
        let max_top = (items.len() as f32 * ITEM_HEIGHT - height).max(0.);
        let list = self.filters.lists.entry(displayed).or_default();
        if list.top > max_top {
            list.jump(max_top);
        }
        let top = list.value(now, window);
        let at_bottom = top >= max_top - 1.;
        let first = ((top / ITEM_HEIGHT).floor() as usize).saturating_sub(1);
        let last = (((top + height) / ITEM_HEIGHT).ceil() as usize + 1).min(items.len());
        let rows: Vec<AnyElement> = (first..last.max(first))
            .filter_map(|index| items.get(index).map(|item| (index, item)))
            .map(|(index, item)| {
                let checked = checked_values.contains(&item.value);
                let toggle = {
                    let (value, filter) = (item.value.clone(), displayed);
                    page_handler(self, move |page, _, cx| {
                        let checked = page.values.strings(filter).contains(&value);
                        let update = page.toggled(filter, &value, !checked);
                        page.update_search_params(&[update], cx);
                    })
                };
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(index as f32 * ITEM_HEIGHT - top))
                    .h(px(ITEM_HEIGHT))
                    .py(px(4.))
                    .child(filter_checkbox(
                        &item.focus_id,
                        &item.label,
                        color,
                        checked,
                        false,
                        toggle,
                    ))
                    .into_any_element()
            })
            .collect();
        let wheel_this = self.this.clone();
        let list_box = if items.is_empty() {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .text_size(px(14.))
                .text_color(theme::text_secondary())
                .child(exact("No results found"))
                .into_any_element()
        } else {
            div()
                .id("catalogue-filters-list")
                .relative()
                .w_full()
                .h(px(height))
                .overflow_hidden()
                .on_scroll_wheel(move |event, window, cx| {
                    let delta = f32::from(event.delta.pixel_delta(px(ITEM_HEIGHT)).y);
                    let _ = wheel_this.update(cx, |root, cx| {
                        let page = &mut root.pages.catalogue;
                        let shown = page.filters.displayed;
                        if let Some(list) = page.filters.lists.get_mut(&shown) {
                            list.wheel(delta, !event.delta.precise(), max_top);
                        }
                        cx.notify();
                    });
                    window.refresh();
                })
                .children(rows)
                .into_any_element()
        };
        // the list's viewport and its fade
        let viewport = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(crate::big_picture::components::fx::probe(
                "catalogue-filters-list-viewport",
            ))
            .child(list_box)
            .when(!(at_bottom || items.is_empty()), |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(72.))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(
                                crate::theme::with_alpha(theme::surface(), 0.),
                                0.,
                            ),
                            gpui::linear_color_stop(theme::surface(), 0.97),
                        )),
                )
            });
        let main = div().relative().flex_1().min_w_0().min_h_0().child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .min_h_0()
                .p(px(24.))
                .children(search.map(|s| div().flex_none().child(s)))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .opacity(fade)
                        .child(viewport),
                ),
        );

        let side =
            (side_w > 0.).then(|| self.render_selected(selected, side_w, side_opacity, window));
        let _ = cx;
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .overflow_hidden()
            .child(main)
            .children(side)
            .into_any_element()
    }

    /// The selected column.
    fn render_selected(
        &mut self,
        selected: &[(FilterType, ListItem)],
        width: f32,
        opacity: f32,
        window: &mut Window,
    ) -> AnyElement {
        let rows: Vec<AnyElement> = selected
            .iter()
            .enumerate()
            .map(|(index, (filter, item))| {
                // a removed row passes the focus to the next row (or the one
                // before), else to the main column's last
                let next = selected
                    .get(index + 1)
                    .or_else(|| index.checked_sub(1).and_then(|i| selected.get(i)))
                    .map(|(_, i)| i.focus_id.clone());
                let (filter, value) = (*filter, item.value.clone());
                let remove = page_handler(self, move |page, window, cx| {
                    let update = page.toggled(filter, &value, false);
                    page.update_search_params(&[update], cx);
                    match &next {
                        Some(id) => {
                            nav::request_focus_when_available(id, window);
                        }
                        None => {
                            let items = list_items(
                                &page.meta.entries(page.filters.active, page.values.mode),
                                page.filters.active,
                                &page.term(page.filters.active, cx),
                                FOCUS_PREFIX,
                            );
                            page.focus_last_main(&items, window);
                        }
                    }
                });
                filter_checkbox(
                    &item.focus_id,
                    &item.label,
                    chip_color(filter.color()),
                    true,
                    true,
                    remove,
                )
            })
            .collect();
        // at the bottom: overflowing and scrolled to its end
        let max = f32::from(self.filters.selected_scroll.max_offset().y);
        let scrolled = -f32::from(self.filters.selected_scroll.offset().y);
        let at_bottom = max > 1. && scrolled >= max - 8.;
        let clear = {
            let items = list_items(
                &self.meta.entries(self.filters.active, self.values.mode),
                self.filters.active,
                "",
                FOCUS_PREFIX,
            );
            page_handler(self, move |page, window, cx| {
                page.clear_selected(&items, window, cx)
            })
        };
        let pointer = nav::pointer_events();
        let _ = window;
        div()
            .relative()
            .flex()
            .flex_none()
            .w(px(width))
            .h_full()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(SELECTED_WIDTH))
                    .h_full()
                    .min_h_0()
                    .p(px(24.))
                    .overflow_hidden()
                    .bg(theme::background())
                    .opacity(opacity)
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("catalogue-filters-selected-list")
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .gap(px(theme::spacing(2.)))
                                    .w_full()
                                    .h_full()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.filters.selected_scroll)
                                    .children(rows),
                            )
                            .when(!at_bottom, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom_0()
                                        .h(px(72.))
                                        .bg(gpui::linear_gradient(
                                            180.,
                                            gpui::linear_color_stop(
                                                crate::theme::with_alpha(theme::background(), 0.),
                                                0.,
                                            ),
                                            gpui::linear_color_stop(theme::background(), 0.97),
                                        )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .pt(px(theme::spacing(2.)))
                            .bg(theme::background())
                            .child(
                                div()
                                    .id("catalogue-filters-clear-selected")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(8.))
                                    .w_full()
                                    .min_h(px(40.))
                                    .px(px(16.))
                                    .rounded(px(6.))
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .text_color(theme::text_secondary())
                                    .transitions(|t| t.text_color(css(120, crate::theme::ease)))
                                    .when(pointer, |d| {
                                        d.cursor_pointer()
                                            .hover(|s| s.bg(white(0.08)).text_color(theme::text()))
                                            .on_click(move |_, window, cx| (clear.0)(window, cx))
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .justify_center()
                                            .size(px(22.))
                                            .rounded_full()
                                            .bg(rgba8(255, 255, 255, 1.))
                                            .child(icon("x-bold", 14., theme::background())),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .line_height(theme::normal_line_height(14.))
                                            .child(exact("Hold to Clear")),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// A filter checkbox row (the checkbox, or the "remove" variant).
fn filter_checkbox(
    focus_id: &str,
    label: &str,
    color: gpui::Rgba,
    checked: bool,
    remove: bool,
    on_change: Handler,
) -> AnyElement {
    let focused = nav::is_focused(focus_id);
    let pointer = nav::pointer_events();
    let box_ = if remove {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .ml_auto()
            .rounded(px(4.))
            .bg(rgba8(217, 217, 217, 1.))
            .child(icon("x-bold", 12., rgba8(11, 11, 11, 1.)))
    } else {
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .ml_auto()
            .rounded(px(4.))
            .border_1()
            .border_color(rgba8(217, 217, 217, 1.))
            .when(checked, |d| d.bg(rgba8(217, 217, 217, 1.)))
            .when(!(focused || checked), |d| d.invisible())
            // the 22px check icon shrinks to the box's 14px content box
            .when(checked, |d| {
                d.child(icon("check-bold", 14., rgba8(11, 11, 11, 1.)))
            })
    };
    let row = div()
        .id(SharedString::from(focus_id.to_string()))
        .relative()
        .flex()
        .items_center()
        .gap(px(16.))
        .w_full()
        .h(px(48.))
        .min_w_0()
        .p(px(16.))
        .border_1()
        .border_color(white(0.02))
        .rounded(px(10.))
        .bg(theme::secondary())
        .text_color(theme::text())
        .when(pointer, |d| d.cursor_pointer())
        // a 1.5px rgba(255, 255, 255, 0.86) inset ring: inside the border
        .when(focused, |d| {
            d.child(div().absolute().inset_0().rounded(px(9.)).shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(0.), white(0.86))
                            .spread_radius(px(1.5))
                            .inset(),
                    ]))
        })
        .child(div().flex_none().size(px(12.)).rounded_full().bg(color))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .line_height(theme::normal_line_height(14.))
                .text_color(theme::text())
                .child(label.to_string()),
        )
        .child(box_);
    FocusItem::new(focus_id.to_string())
        .label(label.to_string())
        .primary(on_change.clone())
        .on_click(on_change)
        .wrap(row)
        .into_any_element()
}
