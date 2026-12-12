use std::cell::Cell;
use std::collections::HashSet;
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, ScrollDelta, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, prelude::*, px, svg,
};

use super::card::{self, Live, Shown};
use super::icon::{Slot, glyph_name};
use super::{INK, SUBTLE, ShopPage, line, line_strong, ts, ts_with};
use crate::assets::icon;
use crate::components::filter_trigger::HOVER_MS;
use crate::components::title_tip::title;
use crate::custom_theme::{apply, slot};
use crate::scroll::SmoothScroll;
use crate::theme::{self, Tween, hex, white};

const HEADER_HEIGHT: f32 = 32.0;
const SECTION_MARGIN: f32 = 32.0;
const BODY_GAP: f32 = 16.0;
const CARD_GAP: f32 = 16.0;
const PITCH: f32 = card::WIDTH + CARD_GAP;
const ROW_TOP: f32 = 2.0;
const DEFAULT_ROW_HEIGHT: f32 = 234.0;
pub const LIVE_BUDGET: usize = 44;
const BUILD_MARGIN: f32 = PITCH;
const STEP_COOLDOWN_MS: u64 = 280;
const WHEEL_THRESHOLD: f32 = 24.0;
const WHEEL_IDLE_MS: u64 = 160;
const GLIDE_MS: f32 = 300.0;
const SECTION_MS: f32 = 300.0;
const COLLAPSE_HEIGHT_MS: f32 = 200.0;
const COLLAPSE_FADE_MS: f32 = 100.0;
const FADE_DELAY_MS: f32 = 100.0;
const CHEVRON_MS: f32 = 150.0;
const LINE_PX: f32 = 40.0;
const EMPTY_HEIGHT: f32 = 102.0;
const LIFT_OFFSET: f32 = 20.0;
const SNAP_EPSILON: f32 = 0.5;
const PAGE_SLACK: f32 = 0.01;
const MS_PER_SECOND: f32 = 1000.0;

fn delayed(t: f32) -> f32 {
    theme::ease(((t * SECTION_MS - FADE_DELAY_MS) / (SECTION_MS - FADE_DELAY_MS)).clamp(0.0, 1.0))
}

pub struct SectionState {
    pub collapsed: bool,
    height: Tween,
    opacity: Tween,
    lift: Tween,
    chevron: Tween,
    scroll: SmoothScroll,
    last_step: Option<Instant>,
    wheel_acc: f32,
    wheel_at: Option<Instant>,
    max_x: f32,
    client: f32,
    row_height: Rc<Cell<f32>>,
}

impl Default for SectionState {
    fn default() -> Self {
        SectionState {
            collapsed: false,
            height: Tween::new(1.0, SECTION_MS, theme::ease),
            opacity: Tween::new(1.0, SECTION_MS, delayed),
            lift: Tween::new(1.0, SECTION_MS, theme::ease),
            chevron: Tween::new(0.0, CHEVRON_MS, theme::ease),
            scroll: SmoothScroll::default(),
            last_step: None,
            wheel_acc: 0.0,
            wheel_at: None,
            max_x: 0.0,
            client: 0.0,
            row_height: Rc::new(Cell::new(DEFAULT_ROW_HEIGHT)),
        }
    }
}

impl SectionState {
    fn toggle(&mut self, now: Instant) {
        self.collapsed = !self.collapsed;
        let (h, o, y) = (
            self.height.value(now),
            self.opacity.value(now),
            self.lift.value(now),
        );
        if self.collapsed {
            self.height = Tween::new(h, COLLAPSE_HEIGHT_MS, theme::ease);
            self.opacity = Tween::new(o, COLLAPSE_FADE_MS, theme::ease);
            self.lift = Tween::new(y, COLLAPSE_FADE_MS, theme::ease);
            self.height.set(0.0, now);
            self.opacity.set(0.0, now);
            self.lift.set(0.0, now);
        } else {
            self.height = Tween::new(h, SECTION_MS, theme::ease);
            self.opacity = Tween::new(o, SECTION_MS, delayed);
            self.lift = Tween::new(y, SECTION_MS, theme::ease);
            self.height.set(1.0, now);
            self.opacity.set(1.0, now);
            self.lift.set(1.0, now);
        }
        self.chevron
            .set(if self.collapsed { 1.0 } else { 0.0 }, now);
    }

    fn running(&self, now: Instant) -> bool {
        self.height.running(now)
            || self.opacity.running(now)
            || self.lift.running(now)
            || self.chevron.running(now)
            || self.scroll.animating(now)
    }

    fn snapped(&self, x: f32) -> f32 {
        if x >= self.max_x - 0.5 {
            self.max_x
        } else {
            ((x / PITCH).round() * PITCH).clamp(0.0, self.max_x)
        }
    }
}

fn horizontal_delta(event: &ScrollWheelEvent) -> Option<f32> {
    let (dx, dy) = match event.delta {
        ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
        ScrollDelta::Lines(l) => (l.x * LINE_PX, l.y * LINE_PX),
    };
    if dx.abs() > dy.abs() && dx != 0.0 {
        Some(-dx)
    } else if event.modifiers.shift && dy != 0.0 {
        Some(-dy)
    } else {
        None
    }
}

fn header_icon(slot: Option<&Slot>, glyph: &'static str) -> AnyElement {
    match slot {
        Some(Slot::Ready(image)) => div()
            .size(px(HEADER_HEIGHT))
            .flex_none()
            .rounded(px(4.))
            .border_1()
            .border_color(line())
            .bg(white(0.04))
            .overflow_hidden()
            .child(
                img(image.clone())
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .into_any_element(),
        Some(Slot::Loading) => div()
            .size(px(HEADER_HEIGHT))
            .flex_none()
            .rounded(px(8.))
            .border_1()
            .border_color(line())
            .bg(white(0.04))
            .into_any_element(),
        _ => div()
            .size(px(HEADER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(line())
            .bg(white(0.04))
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(INK)),
            )
            .into_any_element(),
    }
}

struct Row {
    index: usize,
    y: f32,
}

impl ShopPage {
    pub(super) fn carousel_wheel(
        &mut self,
        slug: &str,
        event: &ScrollWheelEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(delta) = horizontal_delta(event) else {
            return;
        };
        cx.stop_propagation();
        let Some(state) = self.sections.get_mut(slug) else {
            return;
        };
        let now = Instant::now();
        if state
            .wheel_at
            .is_none_or(|t| now.duration_since(t) > Duration::from_millis(WHEEL_IDLE_MS))
        {
            state.wheel_acc = 0.0;
        }
        state.wheel_at = Some(now);
        if state
            .last_step
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(STEP_COOLDOWN_MS))
        {
            state.wheel_acc = 0.0;
            return;
        }
        state.wheel_acc += delta;
        if state.wheel_acc.abs() < WHEEL_THRESHOLD {
            return;
        }
        let delta = std::mem::take(&mut state.wheel_acc);
        let here = state.scroll.target();
        let next = if delta > 0.0 {
            (((here + 0.5) / PITCH).floor() + 1.0) * PITCH
        } else {
            ((here - 0.5) / PITCH).floor() * PITCH
        };
        let target = state.snapped(next.max(0.0));
        if (target - here).abs() < SNAP_EPSILON {
            return;
        }
        state.last_step = Some(now);
        state.scroll.glide(target, state.max_x, now, GLIDE_MS);
        cx.notify();
    }

    fn carousel_goto(&mut self, slug: &str, page: usize, cx: &mut Context<Self>) {
        let Some(state) = self.sections.get_mut(slug) else {
            return;
        };
        let target = state.snapped(page as f32 * state.client);
        state
            .scroll
            .glide(target, state.max_x, Instant::now(), GLIDE_MS);
        cx.notify();
    }

    fn toggle_section(&mut self, slug: &str, cx: &mut Context<Self>) {
        let state = self.sections.entry(slug.to_string()).or_default();
        state.toggle(Instant::now());
        cx.notify();
    }

    pub(super) fn render_collections(
        &mut self,
        coins: i64,
        now: Instant,
        animating: &mut bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rail = self.render_rail(window, cx);
        let width = self.content_width();
        let offset = self.scroll.settle(now);
        let viewport_h = match self.scroll.viewport_height() {
            h if h > 0.0 => h,
            _ => f32::from(window.viewport_size().height),
        };
        let labels = card::Labels::new();
        let modal_open = self.modal.is_some();
        let mut budget = LIVE_BUDGET;
        let dots = self.dots(window.scale_factor());
        let now_ms = crate::app::now_ms();
        let total: usize = self.visible.iter().map(Vec::len).sum();
        let empty = (total == 0).then(|| {
            self.render_empty(ts(if self.collections.is_empty() {
                "empty_shop"
            } else {
                "empty_results"
            }))
        });
        let top = self.bar_height.get()
            + super::BAR_MARGIN
            + super::RAIL_HEIGHT
            + super::RAIL_MARGIN
            + if empty.is_some() { EMPTY_HEIGHT } else { 0.0 };

        let mut rows = Vec::new();
        let mut y = top;
        for &index in &self.order {
            let collection = &self.collections[index];
            if self.visible[index].is_empty() {
                continue;
            }
            let state = self.sections.entry(collection.slug.clone()).or_default();
            let open = state.height.value(now).max(0.0);
            let body = open > 0.0 || state.height.running(now);
            let height = HEADER_HEIGHT
                + if body {
                    BODY_GAP + state.row_height.get() * open
                } else {
                    0.0
                }
                + SECTION_MARGIN;
            rows.push(Row { index, y });
            y += height;
        }

        let mut appear = std::mem::take(&mut self.appear);
        let mut sections: Vec<AnyElement> = Vec::with_capacity(rows.len());
        for row in &rows {
            let collection = &self.collections[row.index];
            let visible = &self.visible[row.index];
            let slug = collection.slug.clone();
            let glyph = glyph_name(collection.icon_name.as_deref());
            let slot = self.icons.get(&slug).cloned();
            let state = self.sections.entry(slug.clone()).or_default();
            let open = state.height.value(now).max(0.0);
            let opacity = state.opacity.value(now).clamp(0.0, 1.0);
            let lift = state.lift.value(now);
            let chevron = state.chevron.value(now);
            let body = open > 0.0 || state.height.running(now);
            if state.running(now) {
                *animating = true;
            }

            let count = visible.len() as f32;
            let scroll_w = count * card::WIDTH + (count - 1.0).max(0.0) * CARD_GAP;
            let max_x = (scroll_w - width).max(0.0);
            state.max_x = max_x;
            state.client = width;
            state.scroll.clamp(max_x);
            let x = state.scroll.offset(now);
            let pages = if width > 0.0 {
                ((scroll_w / width - PAGE_SLACK).ceil() as usize).max(1)
            } else {
                1
            };
            let current = if x + width >= scroll_w - 1.0 {
                pages - 1
            } else {
                ((x / width.max(1.0)).round() as usize).min(pages - 1)
            };
            let collapsed = state.collapsed;
            let row_cell = state.row_height.clone();

            let row_h = row_cell.get();
            let row_top = row.y + HEADER_HEIGHT + BODY_GAP;
            let on_screen_v = row_top < offset + viewport_h && row_top + row_h > offset;
            let cards: Vec<AnyElement> = if body {
                let bylines = labels.byline(collection);
                let tall = visible.iter().any(|&i| {
                    let frame = &collection.frames[i];
                    frame.is_owned && !frame.is_equipped
                });
                let first =
                    (((x - BUILD_MARGIN) / PITCH).floor().max(0.0) as usize).min(visible.len());
                let last = (((x + width + BUILD_MARGIN) / PITCH).ceil().max(0.0) as usize)
                    .clamp(first, visible.len());
                let spacer = (first > 0).then(|| {
                    div()
                        .w(px(first as f32 * PITCH - CARD_GAP))
                        .h(px(1.))
                        .flex_none()
                        .into_any_element()
                });
                let built = visible[first..last]
                    .iter()
                    .enumerate()
                    .map(|(i, &frame_index)| {
                        let frame = &collection.frames[frame_index];
                        let left = (first + i) as f32 * PITCH;
                        let on_screen = on_screen_v && left + card::WIDTH > x && left < x + width;
                        let live = if on_screen && !modal_open && budget > 0 {
                            budget -= 1;
                            Live::Animated
                        } else {
                            Live::Still
                        };
                        let started = *appear.entry(frame.key.clone()).or_insert(now);
                        let t = (now.duration_since(started).as_secs_f32() * MS_PER_SECOND
                            / card::APPEAR_MS)
                            .min(1.0);
                        let reduced = crate::components::gamification::reduced_motion();
                        if t < 1.0 && !reduced {
                            *animating = true;
                        }
                        let appear_t = if reduced { 1.0 } else { theme::ease_out(t) };
                        card::render(
                            Shown {
                                frame,
                                labels: &labels,
                                byline: &bylines,
                                coins,
                                now_ms,
                                live,
                                tall,
                                appear: appear_t,
                                dots: dots.clone(),
                            },
                            animating,
                            window,
                            cx,
                        )
                    });
                spacer.into_iter().chain(built).collect()
            } else {
                Vec::new()
            };

            let title_slug = slug.clone();
            let header = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .map(|d| apply::base(d, slot::SHOP_COLLECTION_HEADER))
                .child(header_icon(slot.as_ref(), glyph))
                .child(
                    div()
                        .id(SharedString::from(format!("shop-title-{slug}")))
                        .map(crate::components::focus::keyboard_button)
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |page, _, _, cx| page.toggle_section(&title_slug, cx)),
                        )
                        .child(
                            div()
                                .text_size(px(20.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(INK))
                                .map(|d| apply::base(d, slot::SHOP_COLLECTION_TITLE))
                                .child(collection.title.clone()),
                        )
                        .child(
                            svg()
                                .path(icon("octicons/chevron-down"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(SUBTLE))
                                .with_transformation(gpui::Transformation::rotate(gpui::radians(
                                    -PI / 2.0 * chevron,
                                ))),
                        ),
                )
                .child(div().flex_1().min_w(px(24.)).h(px(1.)).bg(line()))
                .child(self.render_author(collection))
                .when(!collapsed && pages > 1, |d| {
                    d.child(self.render_dots(&slug, pages, current, cx))
                });

            let slug_wheel = slug.clone();
            let carousel = div()
                .id(SharedString::from(format!("shop-row-{slug}")))
                .relative()
                .w_full()
                .h(px(row_h))
                .overflow_hidden()
                .map(|d| apply::base(d, slot::SHOP_CAROUSEL))
                .on_scroll_wheel(cx.listener(move |page, ev: &ScrollWheelEvent, _, cx| {
                    page.carousel_wheel(&slug_wheel, ev, cx)
                }))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(-x))
                        .flex()
                        .gap(px(CARD_GAP))
                        .pt(px(ROW_TOP))
                        .child(
                            canvas(
                                move |b, window, _| {
                                    let height = f32::from(b.size.height);
                                    if height > 0.0
                                        && (row_cell.replace(height) - height).abs()
                                            > super::HEIGHT_EPSILON
                                    {
                                        window.refresh();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .children(cards),
                );
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .mb(px(SECTION_MARGIN))
                    .map(|d| apply::base(d, slot::SHOP_COLLECTION))
                    .child(header)
                    .when(body, |d| {
                        d.child(
                            div()
                                .mt(px(BODY_GAP))
                                .h(px(row_h * open))
                                .overflow_hidden()
                                .opacity(opacity)
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(row_h))
                                        .transform(ElementTransform::translate(
                                            px(0.),
                                            px(-LIFT_OFFSET * (1.0 - lift)),
                                        ))
                                        .child(carousel),
                                ),
                        )
                    })
                    .into_any_element(),
            );
        }
        let alive: HashSet<&str> = rows
            .iter()
            .flat_map(|row| {
                let collection = &self.collections[row.index];
                self.visible[row.index]
                    .iter()
                    .map(|&i| collection.frames[i].key.as_str())
            })
            .collect();
        appear.retain(|key, _| alive.contains(key.as_str()));
        drop(alive);
        self.appear = appear;

        div()
            .flex()
            .flex_col()
            .child(rail)
            .children(empty)
            .children(sections)
            .into_any_element()
    }

    fn render_author(&self, collection: &hydra_core::frames::ShopCollection) -> AnyElement {
        let name = format!("@{}", collection.author.name);
        let who = match collection.author.url.clone().filter(|u| !u.is_empty()) {
            Some(url) => div()
                .id(SharedString::from(format!(
                    "shop-author-{}",
                    collection.slug
                )))
                .map(crate::components::focus::keyboard_button)
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(INK))
                .underline()
                .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                .child(name)
                .into_any_element(),
            None => div()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(INK))
                .child(name)
                .into_any_element(),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(SUBTLE))
            .map(|d| apply::base(d, slot::SHOP_COLLECTION_AUTHOR))
            .child(ts("by"))
            .child(who)
            .into_any_element()
    }

    fn render_dots(
        &self,
        slug: &str,
        pages: usize,
        current: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let motion = gpui::millis(HOVER_MS).with_easing(theme::ease);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .children((0..pages).map(|page| {
                let active = page == current;
                let slug = slug.to_string();
                let motion = motion.clone();
                let dot = div()
                    .id(SharedString::from(format!("shop-dot-{slug}-{page}")))
                    .map(crate::components::focus::keyboard_button)
                    .py(px(6.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |p, _, _, cx| p.carousel_goto(&slug, page, cx)))
                    .child(
                        div()
                            .h(px(3.))
                            .w(px(if active { 20.0 } else { 12.0 }))
                            .rounded(px(2.))
                            .bg(if active { hex(INK) } else { line_strong() })
                            .transitions(move |t| t.w(motion.clone()).bg(motion.clone())),
                    );
                title(
                    dot,
                    ts_with("carousel_page", &[("page", ((page + 1) as i64).into())]),
                )
            }))
            .into_any_element()
    }
}
