//! The filter rail: the mode toggle, the recompilation filter toggle, the
//! release year section and the filter sections (a collapsible card with a
//! search field, group tabs and a 28px-row virtual list of checkboxes),
//! plus the filter chips in the header.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Rgba, ScrollWheelEvent, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Transformation, Window, canvas, div, millis,
    prelude::*, px, radians, svg,
};
use hydra_core::name_list::NameList;
use serde_json::Value;

use super::{CataloguePage, Mode, data, language};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::block_window::View;
use crate::components::checkbox::{BoxSlots, checkbox_in, checkbox_in_list};
use crate::components::focus;
use crate::components::text_field::{FieldTheme, text_field};
use crate::theme::{self, black, ease, hex, white};

const ROW: f32 = 28.0;
const VISIBLE_ROWS: usize = 10;
/// A theme's slider thumb without a px width or height: the browser's
/// 16px range-input thumb.
const DEFAULT_THEME_THUMB_SIZE: f32 = 16.0;

/// `color-mix(in srgb, a p%, b (1-p)%)`
fn mix(a: Rgba, b: Rgba, p: f32) -> Rgba {
    theme::mix(b, a, p)
}

/// filter-item: orb (the filter's type in a tooltip above it), label (max
/// 220px, ellipsis), the remove "×" (the only part that removes).
pub fn chip(
    index: usize,
    label: String,
    kind: SharedString,
    color: Rgba,
    on_remove: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Stateful<gpui::Div> {
    let bg = mix(hex(theme::DARK_BACKGROUND), color, 0.84);
    let border = mix(white(0.08), color, 0.7);
    let x_color = mix(hex(theme::BODY), color, 0.84);
    div()
        .id(("filter-chip", index))
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(32.))
        .max_w_full()
        .pl(px(8.))
        .pr(px(4.))
        .py(px(4.))
        .rounded(px(8.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::BODY))
        // div.filter-item
        .map(|d| {
            let slot = crate::custom_theme::slot::FILTER_ITEM;
            crate::custom_theme::apply::boxed(
                crate::custom_theme::apply::text(
                    crate::custom_theme::apply::surface(d, slot, 8.),
                    slot,
                ),
                slot,
                crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
            )
        })
        .child(crate::components::tooltip::attach(
            // div.filter-item__orb (its color is the filter's, inline)
            div()
                .id(("filter-chip-orb", index))
                .size(px(9.))
                .flex_none()
                .rounded_full()
                .shadow(vec![
                    BoxShadow::new(px(0.), px(0.), black(0.28)).spread_radius(px(2.)),
                ])
                .map(|d| {
                    let slot = crate::custom_theme::slot::FILTER_ITEM_ORB;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::base(d, slot),
                        slot,
                        crate::custom_theme::apply::BoxProps::SIZE,
                    )
                })
                .bg(color),
            SharedString::from(format!("filter-chip-orb-{index}")),
            kind,
            crate::components::tooltip::Place::Top,
        ))
        .child(
            div()
                .max_w(px(220.))
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .line_height(gpui::relative(1.2))
                // span.filter-item__label
                .map(|d| {
                    crate::custom_theme::apply::text(
                        d,
                        crate::custom_theme::slot::FILTER_ITEM_LABEL,
                    )
                })
                .child(label),
        )
        .child(
            div()
                .id(("filter-chip-x", index))
                // outline 2px solid var(--filter-item-color), offset 1px
                .map(|d| focus::keyboard_button_outline(d, color, 2., 1.))
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // button.filter-item__remove-button
                .map(|d| {
                    crate::custom_theme::apply::with_hover(
                        crate::custom_theme::apply::surface(d, REMOVE, 0.),
                        REMOVE,
                    )
                })
                .on_click(on_remove)
                .group(SharedString::from(format!("chip-{index}")))
                .child(
                    svg()
                        .path(icon("x-small"))
                        .size(px(14.))
                        .text_color(
                            crate::custom_theme::apply::icon_color(REMOVE).unwrap_or(x_color),
                        )
                        .id(SharedString::from(format!("chip-x-{index}")))
                        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                        .group_hover(SharedString::from(format!("chip-{index}")), |s| {
                            s.text_color(hex(theme::BODY))
                        }),
                ),
        )
}

/// button.filter-item__remove-button's theme slot.
const REMOVE: &str = crate::custom_theme::slot::FILTER_ITEM_REMOVE;

fn mode_toggle(page: &CataloguePage, cx: &mut Context<CataloguePage>) -> AnyElement {
    let option =
        |id: &'static str, glyph: &'static str, size: f32, label: SharedString, mode: Mode| {
            let active = page.mode == mode;
            // button.catalogue-mode-toggle__option {--active}
            let slot = if active {
                crate::custom_theme::slot::CATALOGUE_MODE_OPTION_ACTIVE
            } else {
                crate::custom_theme::slot::CATALOGUE_MODE_OPTION
            };
            let ink = crate::custom_theme::apply::icon_color(slot).unwrap_or(hex(if active {
                theme::MUTED
            } else {
                theme::SUBTLE
            }));
            div()
                .id(id)
                .group(id)
                .map(focus::keyboard_button)
                // horizontal-stretch: the room left after each label's own
                // width is shared, so the longer label keeps its text
                .flex_grow(1.)
                .flex_shrink(1.)
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .px(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(if active { theme::border() } else { white(0.0) })
                .bg(if active { white(0.04) } else { white(0.0) })
                .text_size(px(theme::HINT_SIZE))
                // bold: there is no SemiBold face here
                .font_weight(FontWeight::BOLD)
                .text_color(hex(if active { theme::MUTED } else { theme::SUBTLE }))
                .map(|d| {
                    crate::custom_theme::apply::text(
                        crate::custom_theme::apply::surface(d, slot, 6.),
                        slot,
                    )
                })
                .transitions(move |t| {
                    crate::custom_theme::apply::eased(
                        t.bg(millis(150).with_easing(ease))
                            .border_color(millis(150).with_easing(ease))
                            .text_color(millis(150).with_easing(ease)),
                        slot,
                    )
                })
                .hover(move |s| {
                    crate::custom_theme::apply::hover(s.text_color(hex(theme::MUTED)), slot)
                })
                .cursor_pointer()
                .whitespace_nowrap()
                .child(if glyph == "classics" {
                    // the classics icon keeps its rainbow stroke in both states
                    gpui::img(icon(glyph))
                        .size(px(size))
                        .flex_none()
                        .into_any_element()
                } else {
                    // the tinted icon follows the label (muted when active or hovered)
                    svg()
                        .path(icon(glyph))
                        .size(px(size))
                        .flex_none()
                        .text_color(ink)
                        .group_hover(id, |s| s.text_color(hex(theme::MUTED)))
                        .into_any_element()
                })
                .child(div().overflow_hidden().text_ellipsis().child(label))
                .on_click(
                    cx.listener(move |page: &mut CataloguePage, _, _, cx| page.set_mode(mode, cx)),
                )
        };
    div()
        .flex()
        .gap(px(2.))
        .w_full()
        .h(px(40.))
        .p(px(2.))
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(white(0.06))
        .rounded(px(8.))
        // div.catalogue-mode-toggle
        .map(|d| {
            let slot = crate::custom_theme::slot::CATALOGUE_MODE_TOGGLE;
            crate::custom_theme::apply::boxed(
                crate::custom_theme::apply::surface(d, slot, 8.),
                slot,
                crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
            )
        })
        .child(option(
            "mode-modern",
            "device-desktop",
            14.,
            tr("catalogue.mode_modern_games"),
            Mode::Modern,
        ))
        .child(option(
            "mode-classics",
            "classics",
            16.,
            tr("catalogue.mode_classics"),
            Mode::Classics,
        ))
        .into_any_element()
}

/// The card around a section: header button (chevron, orb, title, count)
/// and the content that collapses (grid-template-rows 0.3s ease).
fn section_card(
    id: SharedString,
    key: &'static str,
    title: SharedString,
    color: Rgba,
    count: Option<SharedString>,
    content: AnyElement,
    page: &CataloguePage,
    now: Instant,
    release: bool,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let section = if release {
        &page.release
    } else {
        &page.sections[key]
    };
    let open_t = section.open_tween.value(now);
    let chevron = section.chevron.value(now);
    let inner = section.inner_height.clone();
    let measured = inner.get();
    let animating = section.open_tween.running(now);
    let header = div()
        .id(id)
        .map(focus::keyboard_button)
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(16.))
        .py(px(20.))
        // the card's 12px corners inside its 1px border: GPUI clips the
        // card to a rectangle, so the hover fill needs its own corners
        .rounded_t(px(11.))
        .when(open_t <= 0.0, |d| d.rounded_b(px(11.)))
        .bg(hex(theme::BACKGROUND))
        // a themed .filter-section shows through its header
        .when(
            crate::custom_theme::apply::has_background(crate::custom_theme::slot::FILTER_SECTION),
            |d| d.bg(gpui::transparent_black()),
        )
        .text_color(hex(theme::MUTED))
        .map(|d| {
            crate::custom_theme::apply::text(d, crate::custom_theme::slot::FILTER_SECTION_TITLE)
        })
        // button.filter-section__button: a theme's height, padding,
        // direction (the chevron at the end) and hover
        .map(|d| {
            let slot = crate::custom_theme::slot::FILTER_SECTION_BUTTON;
            let d = crate::custom_theme::apply::flex_layout(d, slot);
            crate::custom_theme::apply::boxed(
                d,
                slot,
                crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
            )
        })
        .transitions(|t| t.bg(millis(200).with_easing(ease)))
        .hover(|s| {
            crate::custom_theme::apply::hover(
                s.bg(white(0.1)),
                crate::custom_theme::slot::FILTER_SECTION_BUTTON,
            )
        })
        .active(|s| s.opacity(theme::ACTIVE_OPACITY))
        .cursor_pointer()
        .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
            let section = if release {
                &mut page.release
            } else {
                page.sections.get_mut(key).unwrap()
            };
            section.open = !section.open;
            let now = Instant::now();
            section
                .open_tween
                .set(if section.open { 1.0 } else { 0.0 }, now);
            section
                .chevron
                .set(if section.open { 1.0 } else { 0.0 }, now);
            cx.notify();
        }))
        .child(
            svg()
                .path(icon("chevron-down"))
                .size(px(16.))
                .flex_none()
                .text_color(hex(theme::MUTED))
                .with_transformation(Transformation::rotate(radians(
                    std::f32::consts::PI * chevron,
                ))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                // div.filter-section__orb (its color inline)
                .child(
                    div()
                        .size(px(10.))
                        .flex_none()
                        .rounded_full()
                        .map(|d| {
                            let slot = crate::custom_theme::slot::FILTER_SECTION_ORB;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::base(d, slot),
                                slot,
                                crate::custom_theme::apply::BoxProps::SIZE,
                            )
                        })
                        .bg(color),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(title),
                )
                .children(count.map(|c| {
                    div()
                        .flex_none()
                        .min_w(px(24.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(white(0.1))
                        .text_color(white(0.7))
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .justify_center()
                        // span.filter-section__header-count
                        .map(|d| {
                            let slot = crate::custom_theme::slot::FILTER_SECTION_HEADER_COUNT;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::text(
                                    crate::custom_theme::apply::surface(d, slot, 6.),
                                    slot,
                                ),
                                slot,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .child(c)
                })),
        );
    // The content's natural height is measured each frame; while it opens
    // or closes, the box is that height times the tween.
    let body = div()
        .relative()
        .bg(hex(theme::DARK_BACKGROUND))
        .when(
            crate::custom_theme::apply::has_background(crate::custom_theme::slot::FILTER_SECTION),
            |d| d.bg(gpui::transparent_black()),
        )
        // div.filter-section__content
        .map(|d| {
            crate::custom_theme::apply::surface(
                d,
                crate::custom_theme::slot::FILTER_SECTION_CONTENT,
                0.,
            )
        })
        .overflow_hidden()
        .map(|d| {
            if animating || open_t < 0.999 {
                d.h(px(measured * open_t))
            } else {
                d
            }
        })
        .child(
            div()
                .p(px(16.))
                // div.filter-section__content-inner
                .map(|d| {
                    crate::custom_theme::apply::boxed(
                        d,
                        crate::custom_theme::slot::FILTER_SECTION_CONTENT_INNER,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .child(
                    canvas(
                        move |b, _, _| inner.set(f32::from(b.size.height)),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(content),
        );
    div()
        .relative()
        .w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(white(0.05))
        .bg(hex(theme::BACKGROUND))
        .shadow(vec![
            BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(12.)),
        ])
        .map(|d| {
            crate::custom_theme::apply::surface(d, crate::custom_theme::slot::FILTER_SECTION, 12.)
        })
        .overflow_hidden()
        .child(header)
        .child(body)
        .into_any_element()
}

fn clear_or_count(
    id: SharedString,
    selected: usize,
    available: usize,
    count_text: Option<SharedString>,
    on_clear: impl Fn(&mut CataloguePage, &mut Context<CataloguePage>) + 'static,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let i18n = app::i18n();
    if selected > 0 {
        div()
            .id(id)
            .mb(px(12.))
            // 2px solid $muted-color, offset 1px
            .map(|d| focus::keyboard_button_muted(d, 1.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .underline()
            .cursor_pointer()
            .child(tr_with(
                "catalogue.clear_filters",
                &[(
                    "filterCount",
                    i18n.format_number(selected as f64).as_str().into(),
                )],
            ))
            .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| on_clear(page, cx)))
            .into_any_element()
    } else {
        // span.filter-section__count
        div()
            .mb(px(12.))
            .text_size(px(theme::SMALL_SIZE))
            .map(|d| {
                crate::custom_theme::apply::text(d, crate::custom_theme::slot::FILTER_SECTION_COUNT)
            })
            .child(count_text.unwrap_or_else(|| {
                tr_with(
                    "catalogue.filter_count",
                    &[(
                        "filterCount",
                        i18n.format_number(available as f64).as_str().into(),
                    )],
                )
            }))
            .into_any_element()
    }
}

/// One filter row: (label, value, checked, platform group).
pub(super) type Row = (String, String, bool, Option<&'static str>);

/// A filter section's rows.
pub(crate) enum Rows {
    /// Built for the section: (label, value, checked, platform group).
    Built(Vec<Row>),
    /// A developer or publisher list (over 100k names each), read where the
    /// page keeps it. Building rows from these lists on every visit took
    /// about 30 ms of the catalogue's first frame on a fast PC (about a
    /// second on a slow one) and held some 35 MB while the page was open.
    Names {
        names: Arc<NameList>,
        /// Publishers show with their HTML entities decoded.
        decode: bool,
        /// The section's checked values.
        selected: Vec<String>,
    },
}

impl Rows {
    pub(super) fn len(&self) -> usize {
        match self {
            Rows::Built(rows) => rows.len(),
            Rows::Names { names, .. } => names.len(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(super) fn label(&self, index: usize) -> Cow<'_, str> {
        match self {
            Rows::Built(rows) => Cow::Borrowed(&rows[index].0),
            Rows::Names { names, decode, .. } => {
                let name = &names[index];
                if *decode && name.contains('&') {
                    Cow::Owned(data::decode_html(name))
                } else {
                    Cow::Borrowed(name)
                }
            }
        }
    }

    pub(super) fn value(&self, index: usize) -> &str {
        match self {
            Rows::Built(rows) => &rows[index].1,
            Rows::Names { names, .. } => &names[index],
        }
    }

    pub(super) fn checked(&self, index: usize) -> bool {
        match self {
            Rows::Built(rows) => rows[index].2,
            Rows::Names {
                names, selected, ..
            } => selected.iter().any(|s| s == &names[index]),
        }
    }

    pub(super) fn group(&self, index: usize) -> Option<&'static str> {
        match self {
            Rows::Built(rows) => rows[index].3,
            Rows::Names { .. } => None,
        }
    }

    /// How many rows are checked.
    fn checked_count(&self) -> usize {
        match self {
            Rows::Built(rows) => rows.iter().filter(|r| r.2).count(),
            Rows::Names { selected, .. } if selected.is_empty() => 0,
            Rows::Names { .. } => (0..self.len()).filter(|&i| self.checked(i)).count(),
        }
    }
}

fn rows_for(page: &CataloguePage, key: &'static str) -> (Rows, bool) {
    let f = &page.filters;
    let language = language();
    let checked = |list: &[String], v: &str| list.iter().any(|x| x == v);
    let names = |list: Option<&Arc<NameList>>, decode: bool, selected: &[String]| Rows::Names {
        names: list.cloned().unwrap_or_default(),
        decode,
        selected: selected.to_vec(),
    };
    let sources = || -> Vec<Row> {
        page.sources
            .iter()
            .map(|s| {
                let id = hydra_core::download_sources::id_of(s);
                let is_checked = checked(&f.download_source_ids, &id);
                (
                    s.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    id,
                    is_checked,
                    None,
                )
            })
            .collect()
    };
    if page.mode == Mode::Classics {
        let lb = page.launchbox.as_ref();
        let loading = lb.is_none();
        let rows = match key {
            "platforms" => lb
                .map(|l| {
                    l.platforms
                        .iter()
                        .map(|(k, n)| {
                            (
                                data::platform_label(n).to_string(),
                                k.clone(),
                                checked(&f.platforms, k),
                                Some(data::platform_group(n)),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
            "genres" => lb
                .map(|l| {
                    l.genres
                        .iter()
                        .map(|g| (g.clone(), g.clone(), checked(&f.genres, g), None))
                        .collect()
                })
                .unwrap_or_default(),
            "developers" => {
                return (
                    names(lb.map(|l| &l.developers), false, &f.developers),
                    loading,
                );
            }
            "publishers" => {
                return (
                    names(lb.map(|l| &l.publishers), true, &f.publishers),
                    loading,
                );
            }
            _ => sources(),
        };
        return (Rows::Built(rows), loading && key != "downloadSourceIds");
    }
    match key {
        "genres" => {
            let en = page.genres.get("en");
            let local = page.genres.get(&language);
            let mut rows: Vec<Row> = match (local, en) {
                (Some(local), Some(en)) => local
                    .iter()
                    .zip(en.iter())
                    .map(|(l, e)| (l.clone(), e.clone(), checked(&f.genres, e), None))
                    .collect(),
                _ => Vec::new(),
            };
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            (Rows::Built(rows), local.is_none())
        }
        "tags" => {
            let tags = page.tags.get(&language);
            let mut rows: Vec<Row> = tags
                .map(|t| {
                    t.iter()
                        .map(|(name, id)| (name.clone(), id.to_string(), f.tags.contains(id), None))
                        .collect()
                })
                .unwrap_or_default();
            rows.sort_by(|a, b| a.0.cmp(&b.0));
            (Rows::Built(rows), tags.is_none())
        }
        "developers" => (
            names(page.developers.as_ref(), false, &f.developers),
            page.developers.is_none(),
        ),
        "publishers" => (
            names(page.publishers.as_ref(), true, &f.publishers),
            page.publishers.is_none(),
        ),
        _ => (Rows::Built(sources()), false),
    }
}

/// rows_for, rebuilt only when the mode, the language, the lists or this
/// section's selection change.
fn cached_rows(page: &CataloguePage, key: &'static str) -> (Rc<Rows>, bool) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (page.mode == Mode::Classics).hash(&mut h);
    language().hash(&mut h);
    page.lists_version.hash(&mut h);
    let f = &page.filters;
    match key {
        "tags" => f.tags.hash(&mut h),
        "genres" => f.genres.hash(&mut h),
        "developers" => f.developers.hash(&mut h),
        "publishers" => f.publishers.hash(&mut h),
        "platforms" => f.platforms.hash(&mut h),
        _ => f.download_source_ids.hash(&mut h),
    }
    let stamp = h.finish();
    if let Some((s, rows, loading)) = page.rail_rows.borrow().get(key)
        && *s == stamp
    {
        return (rows.clone(), *loading);
    }
    let (rows, loading) = rows_for(page, key);
    let rows = Rc::new(rows);
    page.rail_rows
        .borrow_mut()
        .insert(key, (stamp, rows.clone(), loading));
    (rows, loading)
}

/// A section's rows after its tab and search: (the rows they came from, the
/// tab, the search, the visible rows' indexes, the checked count). Walking
/// every developer and publisher per frame, lowercasing each for the
/// search, cost several ms a frame while the page scrolled.
pub(super) type Visible = (Rc<Rows>, Option<String>, String, Rc<Vec<u32>>, usize);

fn visible_rows(
    page: &CataloguePage,
    key: &'static str,
    rows: &Rc<Rows>,
    group: Option<&str>,
    search: &str,
) -> (Rc<Vec<u32>>, usize) {
    if let Some((r, g, s, visible, selected)) = page.rail_visible.borrow().get(key)
        && Rc::ptr_eq(r, rows)
        && g.as_deref() == group
        && s == search
    {
        return (visible.clone(), *selected);
    }
    let search_lower = search.to_lowercase();
    let visible: Rc<Vec<u32>> = Rc::new(if group.is_none() && search_lower.is_empty() {
        (0..rows.len() as u32).collect()
    } else {
        (0..rows.len())
            .filter(|&i| group.is_none_or(|g| rows.group(i) == Some(g)))
            .filter(|&i| {
                search_lower.is_empty() || rows.label(i).to_lowercase().contains(&search_lower)
            })
            .map(|i| i as u32)
            .collect()
    });
    let selected = rows.checked_count();
    page.rail_visible.borrow_mut().insert(
        key,
        (
            rows.clone(),
            group.map(str::to_string),
            search.to_string(),
            visible.clone(),
            selected,
        ),
    );
    (visible, selected)
}

fn toggle_value(page: &mut CataloguePage, key: &str, value: &str, cx: &mut Context<CataloguePage>) {
    if key == "tags" {
        let id: i64 = value.parse().unwrap_or_default();
        if let Some(i) = page.filters.tags.iter().position(|t| *t == id) {
            page.filters.tags.remove(i);
        } else {
            page.filters.tags.push(id);
        }
    } else if let Some(list) = page.filters.list_mut(key) {
        if let Some(i) = list.iter().position(|v| v == value) {
            list.remove(i);
        } else {
            list.push(value.to_string());
        }
    }
    page.page = 1;
    page.refresh(cx);
}

fn platform_groups(key: &str, rows: &Rows) -> Vec<(&'static str, &'static str)> {
    // classics platforms: Sony / Nintendo / Other tabs (only those with items)
    if key != "platforms" {
        return Vec::new();
    }
    [
        ("Sony", "sony"),
        ("Nintendo", "nintendo"),
        ("Other", "other"),
    ]
    .into_iter()
    .filter(|(_, g)| (0..rows.len()).any(|i| rows.group(i) == Some(*g)))
    .collect()
}

fn section_title(key: &str) -> SharedString {
    match key {
        "genres" => tr("catalogue.genres"),
        "tags" => tr("catalogue.tags"),
        "downloadSourceIds" => tr("catalogue.download_sources"),
        "developers" => tr("catalogue.developers"),
        "publishers" => tr("catalogue.publishers"),
        _ => tr("catalogue.platforms"),
    }
}

fn row_in_view(y: f32, view: View) -> bool {
    y + 2.0 * ROW >= view.offset && y <= view.offset + view.height + ROW
}

fn filter_section(
    page: &CataloguePage,
    index: usize,
    key: &'static str,
    now: Instant,
    cx: &mut Context<CataloguePage>,
) -> Option<AnyElement> {
    let (rows_rc, loading) = cached_rows(page, key);
    let rows: &Rows = &rows_rc;
    if rows.is_empty() && !loading {
        return None;
    }
    let section = &page.sections[key];
    let i18n = app::i18n();
    let available = rows.len();
    let groups = platform_groups(key, rows);
    let active_group = section
        .group
        .clone()
        .filter(|g| groups.iter().any(|(_, v)| v == g))
        .or_else(|| {
            groups
                .iter()
                .find(|(_, g)| {
                    (0..rows.len()).any(|i| rows.checked(i) && rows.group(i) == Some(*g))
                })
                .map(|(_, g)| g.to_string())
        })
        .or_else(|| groups.first().map(|(_, g)| g.to_string()));
    let (visible_indexes, selected) = visible_rows(
        page,
        key,
        &rows_rc,
        active_group.as_deref(),
        &section.search_text,
    );
    let visible: &[u32] = &visible_indexes;
    let list_h = ROW * visible.len().min(VISIBLE_ROWS) as f32;
    let max_offset = (ROW * visible.len() as f32 - list_h).max(0.0);
    let offset = section.list_scroll.offset(now).clamp(0.0, max_offset);
    let first = (offset / ROW).floor() as usize;
    let last = ((offset + list_h) / ROW).ceil() as usize;
    let moving = page.scroll.animating(now) || section.list_scroll.animating(now);
    let view = page.rail_blocks.view();
    let block_top = page.rail_blocks.top_of(index);
    let on_screen = view
        .filter(|_| {
            moving && !section.open_tween.running(now) && !page.rail_blocks.holds_focus(index)
        })
        .zip(section.list_inset.get())
        .zip(block_top());
    let list_rows = visible
        .iter()
        .enumerate()
        .skip(first)
        .take(last.saturating_sub(first) + 1)
        .filter(move |(i, _)| {
            on_screen.is_none_or(|((view, inset), top)| {
                row_in_view(top + inset + *i as f32 * ROW - offset, view)
            })
        })
        .map(|(i, index)| {
            let index = *index as usize;
            let label = SharedString::from(rows.label(index).into_owned());
            let value = rows.value(index).to_string();
            let checked = rows.checked(index);
            // div.filter-section__item (a virtual list's row: its box stays)
            div()
                .absolute()
                .left_0()
                .right(px(if max_offset > 0.0 { 12. } else { 0. }))
                .top(px(i as f32 * ROW - offset))
                .h(px(ROW))
                .map(|d| {
                    crate::custom_theme::apply::surface(
                        d,
                        crate::custom_theme::slot::FILTER_SECTION_ITEM,
                        0.,
                    )
                })
                .map(|d| {
                    crate::custom_theme::apply::with_hover(
                        d,
                        crate::custom_theme::slot::FILTER_SECTION_ITEM,
                    )
                })
                .child(
                    checkbox_in_list(
                        BoxSlots::FILTER,
                        SharedString::from(format!("{key}-{value}")),
                        checked,
                        label,
                        moving,
                    )
                    .text_size(px(theme::BODY_SIZE))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .on_click(cx.listener(
                        move |page: &mut CataloguePage, _, _, cx| {
                            toggle_value(page, key, &value, cx)
                        },
                    )),
                )
        });
    // the list's scrollbar shows while the pointer is over it
    let group = SharedString::from(format!("{key}-list-group"));
    let scrollbar = (max_offset > 0.0).then(|| {
        let thumb = (list_h * list_h / (ROW * visible.len() as f32)).max(24.0);
        let y = (list_h - thumb) * offset / max_offset;
        div()
            .absolute()
            .right_0()
            .top_0()
            .w(px(8.))
            .h(px(list_h))
            .group_hover(group.clone(), |s| s.bg(white(0.03)))
            .child(
                div()
                    .absolute()
                    .top(px(y))
                    .w(px(8.))
                    .h(px(thumb))
                    .rounded(px(24.))
                    .group_hover(group.clone(), |s| s.bg(white(0.08))),
            )
    });
    let list = div()
        .id(SharedString::from(format!("{key}-list")))
        .group(group)
        .relative()
        .h(px(if loading && rows.is_empty() {
            ROW * VISIBLE_ROWS as f32
        } else {
            list_h
        }))
        .overflow_hidden()
        .on_scroll_wheel(cx.listener(
            move |page: &mut CataloguePage, ev: &ScrollWheelEvent, window, cx| {
                if max_offset > 0.0 {
                    let s = page.sections.get_mut(key).unwrap();
                    s.list_scroll.clamp(max_offset);
                    s.list_scroll
                        .wheel(ev, max_offset, std::time::Instant::now());
                    cx.stop_propagation();
                    cx.notify();
                }
                let _ = window;
            },
        ))
        .children(view.map(|view| {
            let inset = section.list_inset.clone();
            canvas(
                move |bounds, _, _| {
                    let y = f32::from(bounds.origin.y) - view.origin + view.offset;
                    inset.set(block_top().map(|top| y - top));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        }))
        .children(list_rows)
        .children(scrollbar);
    let tabs = (groups.len() > 1).then(|| {
        div()
            .flex()
            .gap(px(4.))
            .p(px(4.))
            .mb(px(12.))
            .rounded(px(8.))
            .bg(white(0.04))
            .children(groups.iter().map(|(label, value)| {
                let active = active_group.as_deref() == Some(*value);
                let in_group = (0..rows.len())
                    .filter(|&i| rows.checked(i) && rows.group(i) == Some(*value))
                    .count();
                let value = value.to_string();
                div()
                    .id(SharedString::from(format!("tab-{value}")))
                    // 2px solid $muted-color, offset -2px
                    .map(|d| focus::keyboard_button_muted(d, -2.))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(6.))
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(if active { theme::BODY } else { theme::MUTED }))
                    .bg(if active { white(0.1) } else { white(0.0) })
                    .when(active, |d| {
                        d.shadow(vec![
                            BoxShadow::new(px(0.), px(1.), black(0.25)).blur_radius(px(3.)),
                        ])
                    })
                    .transitions(|t| {
                        t.bg(millis(150).with_easing(ease))
                            .text_color(millis(150).with_easing(ease))
                    })
                    .when(!active, |d| {
                        d.hover(|s| s.text_color(hex(theme::BODY)).bg(white(0.05)))
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                        let s = page.sections.get_mut(key).unwrap();
                        s.group = Some(value.clone());
                        s.list_scroll.set(0.0);
                        let search = s.search.clone();
                        search.update(cx, |t, cx| t.emplace("", cx));
                        cx.notify();
                    }))
                    .child(label.to_string())
                    .when(in_group > 0, |d| {
                        d.child(
                            div()
                                .min_w(px(18.))
                                .h(px(18.))
                                .px(px(4.))
                                .rounded_full()
                                .bg(white(0.1))
                                .text_color(hex(theme::BODY))
                                .text_size(px(theme::TINY_SIZE))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(i18n.format_number(in_group as f64)),
                        )
                    })
            }))
    });
    let content = div()
        .flex()
        .flex_col()
        .child(clear_or_count(
            SharedString::from(format!("{key}-clear")),
            selected,
            available,
            None,
            move |page, cx| {
                if key == "tags" {
                    page.filters.tags.clear();
                } else if let Some(list) = page.filters.list_mut(key) {
                    list.clear();
                }
                page.page = 1;
                page.refresh(cx);
            },
            cx,
        ))
        .children(tabs)
        // div.text-field-container.filter-section__search
        .child(
            div()
                .mb(px(12.))
                .map(|d| {
                    let slot = crate::custom_theme::slot::FILTER_SECTION_SEARCH;
                    crate::custom_theme::apply::boxed(
                        crate::custom_theme::apply::surface(d, slot, 0.),
                        slot,
                        crate::custom_theme::apply::BoxProps::INNER,
                    )
                })
                .child(text_field(
                    SharedString::from(format!("{key}-search")),
                    &section.search,
                    tr("catalogue.search"),
                    FieldTheme::Dark,
                )),
        )
        .child(list)
        .into_any_element();
    let title = section_title(key);
    let count = (!(loading && rows.is_empty())).then(|| {
        SharedString::from(
            i18n.format_number(if selected > 0 { selected } else { available } as f64),
        )
    });
    Some(section_card(
        SharedString::from(format!("{key}-section")),
        key,
        title,
        data::category_color(key),
        count,
        content,
        page,
        now,
        false,
        cx,
    ))
}

fn release_year(page: &CataloguePage, now: Instant, cx: &mut Context<CataloguePage>) -> AnyElement {
    let min = data::MIN_RELEASE_YEAR;
    let max = data::current_year();
    let (gte, lte) = page
        .filters
        .release_year
        .map(|(g, l)| (g.unwrap_or(min), l.unwrap_or(max)))
        .unwrap_or((min, max));
    let active = page.filters.release_year.is_some();
    let color = data::category_color("releaseYear");
    let pct = |y: i32| (y - min) as f32 / (max - min).max(1) as f32;
    let (a, b) = (pct(gte), pct(lte));
    let track = page.track.clone();
    let themed_track =
        crate::custom_theme::apply::background_color(crate::custom_theme::slot::RELEASE_YEAR_TRACK);
    // the range input's ::-webkit-slider-thumb (its fill, size, border and
    // glow) and ::-webkit-slider-runnable-track (the unfilled rail)
    let thumb_style = {
        use hydra_theme::{PseudoElement, State};
        let range = crate::custom_theme::slot::RELEASE_YEAR_RANGE;
        crate::custom_theme::current().and_then(|a| {
            a.styles
                .pseudo(range, State::Normal, PseudoElement::SliderThumb)
                .cloned()
        })
    };
    let rail_color = crate::custom_theme::apply::pseudo_background(
        crate::custom_theme::slot::RELEASE_YEAR_RANGE,
        hydra_theme::State::Normal,
        hydra_theme::PseudoElement::SliderTrack,
    );
    let slider = div()
        .id("release-year-slider")
        .relative()
        .h(px(28.))
        .w_full()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(
                move |page: &mut CataloguePage, ev: &gpui::MouseDownEvent, window, cx| {
                    let Some(bounds) = page.track.get() else {
                        return;
                    };
                    crate::services::analytics::pressed_on("release-year-slider");
                    let x =
                        f32::from(ev.position.x - bounds.origin.x) / f32::from(bounds.size.width);
                    // the nearer thumb; at the top end the gte thumb is on top
                    let thumb = if (x - a).abs() < (x - b).abs() || (gte == max && x >= a) {
                        0
                    } else {
                        1
                    };
                    // pressing a thumb focuses its range input
                    window.focus(&page.year_focus[thumb], cx);
                    page.drag_thumb = Some(thumb);
                    set_year_from(page, thumb, f32::from(ev.position.x), cx);
                },
            ),
        )
        .child(
            canvas(move |b, _, _| track.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    // a theme's .release-year-section__track color: the
                    // range and the thumbs' centers (a #454545 ring around)
                    let color = themed_track.unwrap_or(color);
                    let w = f32::from(bounds.size.width);
                    let y = bounds.origin.y + bounds.size.height / 2.0 - px(2.);
                    let seg = |from: f32, to: f32, c: Rgba, window: &mut gpui::Window| {
                        if to <= from {
                            return;
                        }
                        window.paint_quad(
                            gpui::PaintQuad::new(gpui::Bounds {
                                origin: gpui::point(bounds.origin.x + px(from * w), y),
                                size: gpui::size(px((to - from) * w), px(4.)),
                            })
                            .background(c),
                        );
                    };
                    // the track (radius 4 at its ends)
                    window.paint_quad(
                        gpui::PaintQuad::new(gpui::Bounds {
                            origin: gpui::point(bounds.origin.x, y),
                            size: gpui::size(bounds.size.width, px(4.)),
                        })
                        .background(rail_color.unwrap_or(white(0.12)))
                        .corner_radii(gpui::Corners::all(px(4.))),
                    );
                    seg(a, b, color, window);
                    for t in [a, b] {
                        let c = gpui::point(
                            bounds.origin.x + px(8.0 + t * (w - 16.0)),
                            bounds.origin.y + bounds.size.height / 2.0,
                        );
                        if let Some(style) = &thumb_style {
                            let px_of = |l: Option<hydra_theme::values::Length>| match l {
                                Some(hydra_theme::values::Length::Px(v)) if v > 0.0 => Some(v),
                                _ => None,
                            };
                            let size = px_of(style.width)
                                .or(px_of(style.height))
                                .unwrap_or(DEFAULT_THEME_THUMB_SIZE);
                            let thumb =
                                gpui::Bounds::centered_at(c, gpui::size(px(size), px(size)));
                            let radius = gpui::Corners::all(px(size / 2.));
                            if let Some(list) = &style.shadows {
                                let shadows = crate::custom_theme::apply::box_shadows(list);
                                window.paint_drop_shadows(thumb, radius, 0.0, &shadows);
                            }
                            let fill = style
                                .background
                                .as_ref()
                                .and_then(|b| b.flat_color())
                                .map(crate::custom_theme::apply::rgba)
                                .unwrap_or(hex(theme::MUTED));
                            let mut quad = gpui::PaintQuad::new(thumb)
                                .background(fill)
                                .corner_radii(radius);
                            if let (Some(w), Some(bc)) = (
                                style.border_width.iter().flatten().next(),
                                style.border_color.iter().flatten().next(),
                            ) {
                                quad = quad
                                    .border_widths(gpui::Edges::all(px(*w)))
                                    .border_color(crate::custom_theme::apply::rgba(*bc));
                            }
                            window.paint_quad(quad);
                            continue;
                        }
                        if themed_track.is_some() {
                            let ring = gpui::Bounds::centered_at(c, gpui::size(px(20.), px(20.)));
                            window.paint_quad(
                                gpui::PaintQuad::new(ring)
                                    .background(hex(0x454545))
                                    .corner_radii(gpui::Corners::all(px(10.))),
                            );
                            let dot = gpui::Bounds::centered_at(c, gpui::size(px(10.), px(10.)));
                            window.paint_quad(
                                gpui::PaintQuad::new(dot)
                                    .background(color)
                                    .corner_radii(gpui::Corners::all(px(5.))),
                            );
                            continue;
                        }
                        let thumb = gpui::Bounds::centered_at(c, gpui::size(px(16.), px(16.)));
                        window.paint_drop_shadows(
                            thumb,
                            gpui::Corners::all(px(8.)),
                            0.0,
                            &[BoxShadow::new(px(0.), px(1.), black(0.5)).blur_radius(px(4.))],
                        );
                        window.paint_quad(
                            gpui::PaintQuad::new(thumb)
                                .background(hex(theme::MUTED))
                                .corner_radii(gpui::Corners::all(px(8.))),
                        );
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        // the two `<input type="range">`s (gte, then lte, in the tab order):
        // their thumbs take the arrows, Page Up / Down, Home and End, and
        // draw `:focus-visible::-webkit-slider-thumb { outline: 2px solid
        // rgba(255, 255, 255, .5); outline-offset: 2px }`
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(px(16.))
                .children([a, b].into_iter().enumerate().map(|(thumb, t)| {
                    let outline = gpui::Outline {
                        color: theme::hsla(white(0.5)),
                        width: px(2.),
                        offset: px(2.),
                    };
                    div()
                        .id(("release-year-thumb", thumb))
                        .track_focus(&page.year_focus[thumb])
                        .absolute()
                        .top(px(6.))
                        .left(gpui::relative(t))
                        .size(px(16.))
                        .rounded_full()
                        .focus_visible(move |mut s| {
                            s.outline = Some(outline);
                            s
                        })
                        .on_key_down(cx.listener(
                            move |page: &mut CataloguePage, ev: &gpui::KeyDownEvent, _, cx| {
                                if year_key(page, thumb, &ev.keystroke, cx) {
                                    cx.stop_propagation();
                                }
                            },
                        ))
                })),
        );
    let content = div()
        .flex()
        .flex_col()
        .child(clear_or_count(
            "release-clear".into(),
            usize::from(active),
            0,
            Some(tr("catalogue.filter_by_release_year")),
            |page, cx| {
                page.filters.release_year = None;
                page.page = 1;
                page.refresh(cx);
            },
            cx,
        ))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(white(0.86))
                // div.release-year-section__labels
                .map(|d| {
                    crate::custom_theme::apply::text(
                        d,
                        crate::custom_theme::slot::RELEASE_YEAR_LABELS,
                    )
                })
                .font_weight(FontWeight::SEMIBOLD)
                .child(gte.to_string())
                .child(lte.to_string()),
        )
        .child(slider)
        .into_any_element();
    section_card(
        "release-section".into(),
        "release",
        tr("catalogue.release_year"),
        color,
        None,
        content,
        page,
        now,
        true,
        cx,
    )
}

/// The thumb under the pointer follows it; values snap to whole years.
fn set_year_from(page: &mut CataloguePage, thumb: usize, x: f32, cx: &mut Context<CataloguePage>) {
    let Some(bounds) = page.track.get() else {
        return;
    };
    let min = data::MIN_RELEASE_YEAR;
    let max = data::current_year();
    let w = f32::from(bounds.size.width) - 16.0;
    let t = ((x - f32::from(bounds.origin.x) - 8.0) / w.max(1.0)).clamp(0.0, 1.0);
    let year = min + ((max - min) as f32 * t).round() as i32;
    set_year(page, thumb, year, cx);
}

/// A range input's keys (horizontal): Left / Down a year less, Right / Up a
/// year more, Page Down / Up a tenth of the range (rounded to whole years),
/// Home / End the ends. `true` when it was one of them (handled: the page
/// doesn't scroll).
fn year_key(
    page: &mut CataloguePage,
    thumb: usize,
    key: &gpui::Keystroke,
    cx: &mut Context<CataloguePage>,
) -> bool {
    // (Blink doesn't look at the modifiers here)
    let min = data::MIN_RELEASE_YEAR;
    let max = data::current_year();
    let (gte, lte) = page
        .filters
        .release_year
        .map(|(g, l)| (g.unwrap_or(min), l.unwrap_or(max)))
        .unwrap_or((min, max));
    let current = if thumb == 0 { gte } else { lte };
    // max(step, (max - min) / 10), then rounded to the step
    let big = ((max - min) as f64 / 10.0).max(1.0);
    let next = match key.key.as_str() {
        "left" | "down" => current - 1,
        "right" | "up" => current + 1,
        "pageup" => (current as f64 + big).round() as i32,
        "pagedown" => (current as f64 - big).round() as i32,
        "home" => min,
        "end" => max,
        _ => return false,
    };
    set_year(page, thumb, next.clamp(min, max), cx);
    true
}

/// One thumb's new value: the gte thumb stops at lte and the lte thumb at
/// gte; an end of the range means no bound.
fn set_year(page: &mut CataloguePage, thumb: usize, year: i32, cx: &mut Context<CataloguePage>) {
    let min = data::MIN_RELEASE_YEAR;
    let max = data::current_year();
    let (gte, lte) = page
        .filters
        .release_year
        .map(|(g, l)| (g.unwrap_or(min), l.unwrap_or(max)))
        .unwrap_or((min, max));
    let (gte, lte) = if thumb == 0 {
        (year.min(lte), lte)
    } else {
        (gte, year.max(gte))
    };
    let next_gte = (gte != min).then_some(gte);
    let next_lte = (lte != max).then_some(lte);
    let next = (next_gte.is_some() || next_lte.is_some()).then_some((next_gte, next_lte));
    if next != page.filters.release_year {
        page.filters.release_year = next;
        page.page = 1;
        page.refresh(cx);
    }
}

pub fn on_drag_move(
    page: &mut CataloguePage,
    ev: &MouseMoveEvent,
    _: &mut Window,
    cx: &mut Context<CataloguePage>,
) {
    if let Some(thumb) = page.drag_thumb {
        if ev.pressed_button != Some(MouseButton::Left) {
            page.drag_thumb = None;
            return;
        }
        set_year_from(page, thumb, f32::from(ev.position.x), cx);
    }
}

pub fn on_drag_end(
    page: &mut CataloguePage,
    _: &MouseUpEvent,
    _: &mut Window,
    _: &mut Context<CataloguePage>,
) {
    page.drag_thumb = None;
}

fn sections(
    page: &CataloguePage,
    keys: &[&'static str],
    now: Instant,
    children: &mut Vec<AnyElement>,
    cx: &mut Context<CataloguePage>,
) {
    for (index, key) in keys.iter().enumerate() {
        let section = &page.sections[key];
        let moving = section.open_tween.running(now) || section.chevron.running(now);
        if !moving && page.rail_blocks.skipped_height(index).is_some() {
            children.push(page.rail_blocks.block(index, None));
        } else if let Some(content) = filter_section(page, index, key, now, cx) {
            children.push(page.rail_blocks.block(index, Some(content)));
        }
    }
}

pub fn rail(
    page: &mut CataloguePage,
    now: Instant,
    view: Option<View>,
    window: &gpui::Window,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let key = page.blocks_key(page.results_w.get().to_bits());
    page.rail_blocks
        .begin(key, super::MODERN_SECTIONS.len(), view, window, cx);
    let mut children: Vec<AnyElement> = vec![mode_toggle(page, cx)];
    if page.mode == Mode::Classics && crate::services::features::enabled("RECOMPILATIONS") {
        let checked = page.filters.recompilation.as_deref() == Some("has");
        let t = page.recomp_switch.value(now);
        // the recompilation filter toggle: a card like a section header with a
        // 32x18 switch (knob 14px, translateX 14px, 0.2s ease)
        children.push(
            div()
                .id("recomp-toggle")
                .map(focus::keyboard_button)
                .flex()
                .items_center()
                .gap(px(8.))
                .w_full()
                .px(px(16.))
                .py(px(20.))
                .rounded(px(12.))
                .border_1()
                .border_color(white(0.05))
                .bg(hex(theme::BACKGROUND))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(12.)),
                ])
                .text_color(hex(theme::MUTED))
                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                .hover(|s| s.bg(white(0.1)))
                .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                .cursor_pointer()
                .child(
                    div()
                        .size(px(10.))
                        .flex_none()
                        .rounded_full()
                        .bg(data::category_color("recompilation")),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(tr("catalogue.recompilations_filter")),
                )
                .child(
                    div()
                        .relative()
                        .ml_auto()
                        .flex_none()
                        .w(px(32.))
                        .h(px(18.))
                        .rounded_full()
                        .bg(theme::mix(hex(0x2a2a2c), hex(theme::MUTED), t))
                        .child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .left(px(2. + 14. * t))
                                .size(px(14.))
                                .rounded_full()
                                .bg(theme::mix(
                                    hex(theme::SUBTLE),
                                    hex(theme::DARK_BACKGROUND),
                                    t,
                                )),
                        ),
                )
                .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                    page.filters.recompilation = if checked { None } else { Some("has".into()) };
                    page.page = 1;
                    page.refresh(cx);
                }))
                .into_any_element(),
        );
        sections(page, &super::CLASSICS_SECTIONS, now, &mut children, cx);
    } else {
        // the ProtonDB features: Linux only
        if data::show_proton() {
            children.push(proton(page, now, cx));
        }
        children.push(release_year(page, now, cx));
        sections(page, &super::MODERN_SECTIONS, now, &mut children, cx);
    }
    // .catalogue__filters-container > .catalogue__filters-sections
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(12.))
        .map(|d| {
            crate::custom_theme::apply::boxed(
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::CATALOGUE_FILTERS,
                    0.,
                ),
                crate::custom_theme::slot::CATALOGUE_FILTERS,
                crate::custom_theme::apply::BoxProps::INNER,
            )
        })
        .children(children)
        .into_any_element()
}

/// The ProtonDB section: the minimum ProtonDB tier (clicking the chosen
/// tier clears it) and Steam Deck compatibility.
fn proton(page: &mut CataloguePage, now: Instant, cx: &mut Context<CataloguePage>) -> AnyElement {
    let selected = data::PROTON_THRESHOLDS
        .iter()
        .find(|(_, _, tiers, _)| data::same_values(&page.filters.protondb, tiers))
        .map(|(value, ..)| *value);
    let mut tiers = Vec::new();
    for (i, (value, key, values, color)) in data::PROTON_THRESHOLDS.iter().enumerate() {
        let checked = selected == Some(*value);
        let dot = &mut page.proton_dots[i];
        let want = if checked { 1.0 } else { 0.0 };
        if dot.target() != want {
            dot.set(want, now);
        }
        let t = dot.value(now);
        let values: Vec<String> = values.iter().map(|v| v.to_string()).collect();
        // a radio group: Tab reaches the checked one, or with none checked
        // the first (last going back), and leaves the group from any of
        // them; the arrows move to the previous / next one (wrapping) and
        // check it, Space clicks it (the checked one clears). No ring.
        let handles = page.proton_focus.clone();
        let focus = handles[i].clone().tab_stop(selected.is_none() || checked);
        let n = handles.len();
        tiers.push(
            div()
                .id(("proton-tier", i))
                .track_focus(&focus)
                .h(px(28.))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .when(selected.is_none(), |d| {
                    let (first, last) = (handles[0].clone(), handles[n - 1].clone());
                    d.on_action(move |_: &focus::FocusNext, window, cx| {
                        window.focus(&last, cx);
                        window.focus_next(cx);
                    })
                    .on_action(move |_: &focus::FocusPrevious, window, cx| {
                        window.focus(&first, cx);
                        window.focus_prev(cx);
                    })
                })
                .on_key_down(cx.listener(
                    move |page: &mut CataloguePage, ev: &gpui::KeyDownEvent, window, cx| {
                        let to = match ev.keystroke.key.as_str() {
                            "up" | "left" => (i + n - 1) % n,
                            "down" | "right" => (i + 1) % n,
                            _ => return,
                        };
                        cx.stop_propagation();
                        window.focus(&page.proton_focus[to], cx);
                        let (_, _, values, _) = data::PROTON_THRESHOLDS[to];
                        page.filters.protondb = values.iter().map(|v| v.to_string()).collect();
                        page.page = 1;
                        page.refresh(cx);
                    },
                ))
                .on_click(cx.listener(move |page, ev: &gpui::ClickEvent, _, cx| {
                    // Enter doesn't click a radio (no form to submit)
                    if let gpui::ClickEvent::Keyboard(k) = ev
                        && k.button == gpui::KeyboardButton::Enter
                    {
                        return;
                    }
                    page.filters.protondb = if checked { Vec::new() } else { values.clone() };
                    page.page = 1;
                    page.refresh(cx);
                }))
                // the radio: its 8px dot scales in (150ms)
                .child(
                    div()
                        .size(px(20.))
                        .flex_none()
                        .rounded_full()
                        .border_1()
                        .border_color(if checked {
                            hex(theme::BODY)
                        } else {
                            theme::border()
                        })
                        .bg(if checked {
                            white(0.0)
                        } else {
                            hex(theme::DARK_BACKGROUND)
                        })
                        .transitions(|tr| {
                            tr.bg(millis(200).with_easing(ease))
                                .border_color(millis(200).with_easing(ease))
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(8. * t)).rounded_full().bg(white(t))),
                )
                // __option-orb: 8px in a 1px rgba(0,0,0,.35) ring
                .child(
                    div()
                        .size(px(10.))
                        .flex_none()
                        .rounded_full()
                        .bg(black(0.35))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(8.)).rounded_full().bg(hex(*color))),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if checked {
                            hex(theme::MUTED)
                        } else {
                            white(0.86)
                        })
                        .child(tr(key)),
                )
                .into_any_element(),
        );
    }
    let deck = data::deck_compatible(&page.filters.deck);
    let label = |text: SharedString| {
        div()
            .h(px(17.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::MUTED))
            .child(text)
    };
    let content = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(label(tr("catalogue.protondb_minimum")))
                .child(div().flex().flex_col().gap(px(8.)).children(tiers)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon("steam-deck-logo"))
                                .size(px(14.))
                                .flex_none()
                                .text_color(hex(0xffffff)),
                        )
                        .child(label(tr("catalogue.steam_deck_minimum"))),
                )
                .child(
                    checkbox_in(
                        BoxSlots::FILTER,
                        "proton-deck",
                        deck,
                        tr("catalogue.steam_deck_compatible"),
                        false,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.filters.deck = if deck {
                            Vec::new()
                        } else {
                            vec!["playable".into(), "verified".into()]
                        };
                        page.page = 1;
                        page.refresh(cx);
                    })),
                ),
        )
        .into_any_element();
    section_card(
        "proton-section".into(),
        "protondb",
        tr("catalogue.protondb"),
        hex(0xf50057),
        None,
        content,
        page,
        now,
        false,
        cx,
    )
}
