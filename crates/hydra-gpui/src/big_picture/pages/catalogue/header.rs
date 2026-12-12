//! The catalogue's header: the summary line ("Sorted by" / "Showing search
//! results for"), the active filter chips (at most two rows, the rest
//! behind a "+N" chip, then "Clear all"), the PC / Classics segmented tabs,
//! the Filters button and the sort select, in the header controls' grid
//! group.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;

use super::data::{FilterType, Metadata, Mode, SORT_OPTIONS, Values, js_number};
use super::geometry::{self, Position};
use crate::big_picture::components::chip::Chip;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant};
use crate::big_picture::components::{css, exact, fx, icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

pub const HEADER_CONTROLS_REGION_ID: &str = "catalogue-header-controls";
pub const FILTERS_BUTTON_ID: &str = "catalogue-filters-button";
pub const SORT_SELECT_ID: &str = "catalogue-sort-select";
pub const CLEAR_FILTERS_ID: &str = "catalogue-clear-filters";
pub const HIDDEN_FILTERS_BUTTON_ID: &str = "catalogue-hidden-filters-button";
pub const MODE_MODERN_ID: &str = "catalogue-mode-modern";
pub const MODE_CLASSICS_ID: &str = "catalogue-mode-classics";
const CHIP_PREFIX: &str = "catalogue-filter-chip:";
const MAX_ROWS: usize = 2;

/// The focus id of an active filter's chip.
pub fn chip_focus_id(filter: FilterType, value: &str) -> String {
    format!("{CHIP_PREFIX}{}:{value}", filter.key())
}

fn is_chip_id(id: &str) -> bool {
    id.starts_with(CHIP_PREFIX)
}

/// The colour a filter chip's colour name stands for.
pub fn chip_color(name: &str) -> gpui::Rgba {
    match name {
        "teal" => rgba8(0, 128, 128, 1.),
        "magenta" => rgba8(255, 0, 255, 1.),
        "yellow" => rgba8(255, 255, 0, 1.),
        "red" => rgba8(255, 0, 0, 1.),
        "cyan" => rgba8(0, 255, 255, 1.),
        "lime" => rgba8(0, 255, 0, 1.),
        _ => theme::text(),
    }
}

/// An active filter.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterItem {
    pub filter: FilterType,
    /// The value as the URL keeps it (a tag id printed by `js_number`).
    pub value: String,
    pub label: String,
}

impl FilterItem {
    fn key(&self) -> String {
        format!("{}:{}", self.filter.key(), self.value)
    }
}

/// The active filters, from the values and the metadata.
pub fn active_filters(values: &Values, meta: &Metadata) -> Vec<FilterItem> {
    let mut list = Vec::new();
    let label_of = |filter: FilterType, value: &str| {
        meta.entries(filter, values.mode)
            .into_iter()
            .find(|(_, v)| v == value)
            .map(|(label, _)| label)
            .unwrap_or_else(|| value.to_string())
    };
    if values.mode == Mode::Classics {
        for value in &values.platforms {
            list.push(FilterItem {
                filter: FilterType::Platforms,
                label: label_of(FilterType::Platforms, value),
                value: value.clone(),
            });
        }
    }
    for value in &values.genres {
        list.push(FilterItem {
            filter: FilterType::Genres,
            label: value.clone(),
            value: value.clone(),
        });
    }
    if values.mode == Mode::Modern {
        for tag in &values.tags {
            let value = js_number(*tag);
            list.push(FilterItem {
                filter: FilterType::Tags,
                label: label_of(FilterType::Tags, &value),
                value,
            });
        }
    }
    for (filter, items) in [
        (FilterType::Publishers, &values.publishers),
        (FilterType::Developers, &values.developers),
    ] {
        for value in items {
            list.push(FilterItem {
                filter,
                label: value.clone(),
                value: value.clone(),
            });
        }
    }
    for value in &values.download_source_fingerprints {
        list.push(FilterItem {
            filter: FilterType::DownloadSourceFingerprints,
            label: label_of(FilterType::DownloadSourceFingerprints, value),
            value: value.clone(),
        });
    }
    list
}

/// What the hidden measuring row's probes measured.
struct Measurements {
    container_width: f32,
    gap: f32,
    chips: HashMap<String, f32>,
    hidden: HashMap<usize, f32>,
    clear_all: f32,
}

fn measure_key(kind: &str, key: &str) -> String {
    format!("catalogue-measure-{kind}-{key}")
}

fn measurements(filters: &[FilterItem]) -> Measurements {
    let width = |key: String| fx::bounds(&key).map(|b| f32::from(b.size.width));
    Measurements {
        container_width: width("catalogue-filters-container".into()).unwrap_or(0.),
        gap: theme::spacing(2.),
        chips: filters
            .iter()
            .filter_map(|f| Some((f.key(), width(measure_key("chip", &f.key()))?)))
            .collect(),
        hidden: (1..=filters.len())
            .filter_map(|n| Some((n, width(measure_key("hidden", &n.to_string()))?)))
            .collect(),
        clear_all: width(measure_key("clear", "all")).unwrap_or(0.),
    }
}

/// Whether the widths fit in `max_rows` rows of `container`.
fn fits_within_rows(widths: &[f32], container: f32, gap: f32, max_rows: usize) -> bool {
    let mut rows = 1;
    let mut current = 0.;
    for &w in widths {
        if current == 0. {
            current = w;
            continue;
        }
        if current + gap + w <= container {
            current += gap + w;
            continue;
        }
        rows += 1;
        current = w;
        if rows > max_rows {
            return false;
        }
    }
    true
}

/// How many chips show and how many hide behind "+N": (visible, hidden).
fn visible_layout(filters: &[FilterItem], m: &Measurements) -> (usize, usize) {
    if filters.is_empty() {
        return (0, 0);
    }
    if m.container_width <= 0. || m.clear_all <= 0. {
        return (0, filters.len());
    }
    let widths: Vec<f32> = filters
        .iter()
        .map(|f| m.chips.get(&f.key()).copied().unwrap_or(0.))
        .collect();
    if widths.iter().any(|w| *w <= 0.) || m.hidden.len() < filters.len() {
        return (0, filters.len());
    }
    for visible in (0..=filters.len()).rev() {
        let hidden = filters.len() - visible;
        let mut items: Vec<f32> = widths[..visible].to_vec();
        if hidden > 0 {
            match m.hidden.get(&hidden) {
                Some(w) if *w > 0. => items.push(*w),
                _ => return (0, filters.len()),
            }
        }
        items.push(m.clear_all);
        if fits_within_rows(&items, m.container_width, m.gap, MAX_ROWS) {
            return (visible, hidden);
        }
    }
    (0, filters.len())
}

/// What the header hands back to the page.
pub enum HeaderEvent {
    Mode(Mode),
    Sort(usize),
    Remove(FilterItem, usize),
    RemoveAll,
    OpenFilters,
}

pub type OnEvent = std::rc::Rc<dyn Fn(HeaderEvent, &mut Window, &mut App)>;

/// The header's state between frames: the overrides measured last frame.
#[derive(Default)]
pub struct HeaderState {
    pub overrides: HashMap<String, FocusOverrides>,
    /// The header's focus ids at the last render.
    pub ids: Vec<String>,
}

pub struct HeaderProps<'a> {
    pub values: &'a Values,
    pub meta: &'a Metadata,
    pub grid_ids: &'a [String],
    pub suppress_auto_scroll: bool,
    pub on_event: OnEvent,
}

/// The positions of `ids` as the last layout measured them.
pub fn positions(ids: &[String]) -> Vec<Position> {
    ids.iter()
        .filter_map(|id| {
            let b = nav::item_bounds(id)?;
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            if w <= 0. || h <= 0. {
                return None;
            }
            Some(Position {
                id: id.clone(),
                left: f64::from(f32::from(b.origin.x)),
                top: f64::from(f32::from(b.origin.y)),
                width: f64::from(w),
                height: f64::from(h),
            })
        })
        .collect()
}

pub fn render(
    state: &mut HeaderState,
    props: HeaderProps,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    // every control is declared inside the header's grid group
    Group::grid(HEADER_CONTROLS_REGION_ID).scope(|| render_controls(state, props, window, cx))
}

fn render_controls(
    state: &mut HeaderState,
    props: HeaderProps,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let values = props.values;
    let filters = active_filters(values, props.meta);
    let m = measurements(&filters);
    let (visible_count, hidden_count) = visible_layout(&filters, &m);
    let visible: Vec<FilterItem> = filters[..visible_count].to_vec();

    // the header's focus ids
    let mut ids = vec![MODE_MODERN_ID.to_string(), MODE_CLASSICS_ID.to_string()];
    ids.extend(visible.iter().map(|f| chip_focus_id(f.filter, &f.value)));
    if hidden_count > 0 {
        ids.push(HIDDEN_FILTERS_BUTTON_ID.into());
    }
    if !filters.is_empty() {
        ids.push(CLEAR_FILTERS_ID.into());
    }
    ids.push(FILTERS_BUTTON_ID.into());
    ids.push(SORT_SELECT_ID.into());
    let header_positions = positions(&ids);
    let grid_positions = positions(props.grid_ids);
    state.overrides = geometry::header_overrides(
        &ids,
        &header_positions,
        &grid_positions,
        &geometry::HeaderIds {
            modern: MODE_MODERN_ID,
            classics: MODE_CLASSICS_ID,
            hidden: HIDDEN_FILTERS_BUTTON_ID,
            clear: CLEAR_FILTERS_ID,
            filters: FILTERS_BUTTON_ID,
            sort: SORT_SELECT_ID,
            is_chip: is_chip_id,
        },
    );
    state.ids = ids;
    let overrides = |id: &str| state.overrides.get(id).cloned();

    let on_event = props.on_event.clone();
    let emit = move |event: fn() -> HeaderEvent| {
        let on_event = on_event.clone();
        Handler::new(move |window, cx| on_event(event(), window, cx))
    };

    // the summary line
    let has_active = !values.title.is_empty() || !filters.is_empty();
    let summary_text: SharedString = if has_active {
        if values.title.is_empty() {
            "Showing search results for ".into()
        } else {
            // the title in English curly quotes
            format!(
                "Showing search results for \u{201c}{}\u{201d}",
                values.title
            )
            .into()
        }
    } else {
        format!("Sorted by: {}", exact(values.sort_option().label)).into()
    };
    let chips_row = (!filters.is_empty()).then(|| {
        let mut row = div()
            .relative()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(px(theme::spacing(2.)))
            .min_w_0()
            .child(fx::probe("catalogue-filters-container"));
        for (index, filter) in visible.iter().enumerate() {
            let focus_id = chip_focus_id(filter.filter, &filter.value);
            let on_event = props.on_event.clone();
            let item = filter.clone();
            let mut chip = Chip::new(focus_id.clone(), filter.label.clone())
                .color(chip_color(filter.filter.color()))
                .focus_id(focus_id.clone())
                .on_remove(Handler::new(move |window, cx| {
                    on_event(HeaderEvent::Remove(item.clone(), index), window, cx)
                }));
            if let Some(o) = overrides(&focus_id) {
                chip = chip.navigation_overrides(o);
            }
            row = row.child(chip.render());
        }
        if hidden_count > 0 {
            let mut chip = Chip::new(HIDDEN_FILTERS_BUTTON_ID, format!("+{hidden_count}"))
                .focus_id(HIDDEN_FILTERS_BUTTON_ID)
                .on_click(emit(|| HeaderEvent::OpenFilters));
            if let Some(o) = overrides(HIDDEN_FILTERS_BUTTON_ID) {
                chip = chip.navigation_overrides(o);
            }
            row = row.child(chip.render());
        }
        row.child(clear_button(
            Some(CLEAR_FILTERS_ID),
            overrides(CLEAR_FILTERS_ID),
            Some(emit(|| HeaderEvent::RemoveAll)),
        ))
    });
    // the hidden measuring row: every chip, every "+N", "Clear all", laid
    // out but never seen
    let measuring = (!filters.is_empty()).then(|| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .h(px(0.))
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(theme::spacing(2.)))
            .children(filters.iter().map(|f| {
                div()
                    .flex_none()
                    .relative()
                    .child(fx::probe(measure_key("chip", &f.key())))
                    .child(
                        Chip::new(format!("measure-{}", f.key()), f.label.clone())
                            .color(chip_color(f.filter.color()))
                            .on_remove(Handler::new(|_, _| {}))
                            .render(),
                    )
            }))
            .children((1..=filters.len()).map(|n| {
                div()
                    .flex_none()
                    .relative()
                    .child(fx::probe(measure_key("hidden", &n.to_string())))
                    .child(Chip::new(format!("measure-hidden-{n}"), format!("+{n}")).render())
            }))
            .child(
                div()
                    .flex_none()
                    .relative()
                    .child(fx::probe(measure_key("clear", "all")))
                    .child(clear_button(None, None, None)),
            )
    });
    let summary = div()
        .flex()
        .flex_1()
        .flex_col()
        .gap(px(theme::spacing(2.)))
        .min_w_0()
        .child(
            div().child(
                div()
                    .text_size(px(18.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .line_height(theme::normal_line_height(18.))
                    .text_color(white(0.8))
                    .child(summary_text),
            ),
        )
        .child(
            div()
                .relative()
                .min_w_0()
                .children(chips_row)
                .children(measuring),
        );

    // the mode tabs (in the header's group, not a focus region of their own)
    let modern_overrides = overrides(MODE_MODERN_ID);
    let classics_overrides = overrides(MODE_CLASSICS_ID);
    let mut modern = TabsItem::new("modern", "PC")
        .id(MODE_MODERN_ID)
        .label_element(|state, _| mode_label("PC", None, state.color));
    modern.navigation_overrides = modern_overrides;
    let mut classics = TabsItem::new("classics", "Classics")
        .id(MODE_CLASSICS_ID)
        .label_element(|state, _| mode_label("Classics", Some(()), state.color));
    classics.navigation_overrides = classics_overrides;
    let on_mode = props.on_event.clone();
    let mut tabs = Tabs::new(
        "catalogue-mode",
        vec![modern, classics],
        values.mode.as_str(),
        move |value, window, cx| {
            let mode = if value == "classics" {
                Mode::Classics
            } else {
                Mode::Modern
            };
            on_mode(HeaderEvent::Mode(mode), window, cx);
        },
    )
    .variant(Variant::Segmented)
    .select_on_focus(false)
    .manage_focus_region(false)
    .content_width(true);
    tabs.ignore_initial_focus_selection = true;
    let tabs = tabs.render(window, cx);

    let filters_button = filters_button(
        overrides(FILTERS_BUTTON_ID),
        emit(|| HeaderEvent::OpenFilters),
        props.suppress_auto_scroll,
    );

    let on_sort = props.on_event.clone();
    let mut sort = DropdownSelect::new(
        SORT_SELECT_ID,
        values.sort_option().value,
        SORT_OPTIONS
            .iter()
            .map(|o| DropdownOption::new(o.value, o.label))
            .collect(),
        move |value, window, cx| {
            let index = SORT_OPTIONS
                .iter()
                .position(|o| o.value == value)
                .unwrap_or(0);
            on_sort(HeaderEvent::Sort(index), window, cx);
        },
    )
    .label("Sort by")
    .hide_label(true)
    .leading_icon("sort-ascending", 22.)
    .width(260.);
    if let Some(o) = overrides(SORT_SELECT_ID) {
        sort = sort.navigation_overrides(o);
    }

    let actions = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(theme::spacing(3.)))
        .children(tabs)
        .child(filters_button)
        .child(div().flex_none().w(px(260.)).child(sort.render(window)));

    div()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(8.)))
        .child(nav::elements::region_probe(HEADER_CONTROLS_REGION_ID))
        .child(summary)
        .child(actions)
        .into_any_element()
}

/// A mode tab's content: the 16px icon, 8px, the label.
fn mode_label(label: &'static str, classics: Option<()>, color: gpui::Rgba) -> AnyElement {
    let glyph = if classics.is_some() {
        // the classics icon keeps its gradient stroke
        gpui::img(crate::assets::icon("classics"))
            .size(px(16.))
            .flex_none()
            .into_any_element()
    } else {
        // the desktop icon (octicon, 16)
        gpui::svg()
            .path(crate::assets::icon("device-desktop"))
            .pixel_exact()
            .size(px(16.))
            .flex_none()
            .text_color(color)
            .into_any_element()
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme::spacing(2.)))
        .min_w_0()
        .child(glyph)
        .child(label)
        .into_any_element()
}

/// The "Clear all" button, underlined.
fn clear_button(
    focus_id: Option<&str>,
    overrides: Option<FocusOverrides>,
    on_click: Option<Handler>,
) -> AnyElement {
    let pointer = nav::pointer_events();
    let focus_visible = focus_id.is_some_and(nav::is_focus_visible);
    let id: SharedString = focus_id.unwrap_or("catalogue-clear-measure").into();
    let button = div()
        .id(id.clone())
        .relative()
        .flex_none()
        .p(px(theme::spacing(2.)))
        .rounded(px(theme::spacing(2.)))
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .text_color(theme::text())
        .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
        .when(pointer && on_click.is_some(), |d| {
            d.cursor_pointer().hover(|s| s.opacity(0.8))
        })
        .child(div().underline().child(exact("Clear all")))
        .when(focus_visible, |d| {
            d.child(outline(1., 2., theme::spacing(2.), theme::primary()))
        });
    match (focus_id, on_click) {
        (Some(focus_id), Some(click)) => {
            let mut item = FocusItem::new(focus_id)
                .primary(click.clone())
                .on_click(click);
            if let Some(o) = overrides {
                item = item.navigation_overrides(o);
            }
            item.wrap(button).into_any_element()
        }
        _ => button.into_any_element(),
    }
}

/// The rounded Filters button with its 20px funnel icon.
fn filters_button(
    overrides: Option<FocusOverrides>,
    on_click: Handler,
    suppress_auto_scroll: bool,
) -> AnyElement {
    let pointer = nav::pointer_events();
    let focus_visible = nav::is_focus_visible(FILTERS_BUTTON_ID);
    let ease = || css(200, crate::theme::ease_in_out);
    let button = div()
        .id(FILTERS_BUTTON_ID)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(theme::spacing(2.)))
        .h(px(44.))
        .px(px(theme::spacing(4.)))
        .rounded(px(theme::spacing(2.)))
        .border_1()
        // primary mixed 45% into the secondary border
        .border_color(if focus_visible {
            white(0.505)
        } else {
            theme::secondary_border()
        })
        .bg(theme::background())
        .text_size(px(14.))
        .line_height(px(16.59))
        .text_color(theme::text())
        .transitions(|t| t.border_color(ease()).bg(ease()))
        .when(pointer && !focus_visible, |d| {
            // primary mixed 2% into the background
            d.cursor_pointer().hover(|s| {
                s.border_color(theme::secondary_hover())
                    .bg(rgba8(13, 13, 13, 1.))
            })
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .h_full()
                .child(icon("funnel", 20., theme::text_secondary())),
        )
        .child(
            div()
                .flex()
                .items_center()
                .h_full()
                .whitespace_nowrap()
                .child(exact("Filters")),
        )
        // a 1px ring of the primary at 35%
        .when(focus_visible, |d| {
            d.child(outline(1., 0., theme::spacing(2.), white(0.35)))
        });
    let mut item = FocusItem::new(FILTERS_BUTTON_ID)
        .label("Filters")
        .primary(on_click.clone())
        .on_click(on_click)
        .suppress_auto_scroll(suppress_auto_scroll);
    if let Some(o) = overrides {
        item = item.navigation_overrides(o);
    }
    item.wrap(button).into_any_element()
}
