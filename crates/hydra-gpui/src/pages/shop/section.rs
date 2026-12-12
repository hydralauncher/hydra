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

use super::card::{self, Shown};
use super::icon::{Slot, glyph_name};
use super::{INK, SUBTLE, ShopPage, line, line_strong, ts, ts_with};
use crate::assets::icon;
use crate::components::title_tip::title;
use crate::scroll::SmoothScroll;
use crate::theme::{self, Tween, hex, white};

const HEADER_HEIGHT: f32 = 32.0;
const SECTION_MARGIN: f32 = 32.0;
const BODY_GAP: f32 = 16.0;
const CARD_GAP: f32 = 16.0;
const PITCH: f32 = card::WIDTH + CARD_GAP;
const ROW_TOP: f32 = 2.0;
const DEFAULT_ROW_HEIGHT: f32 = 234.0;
const NEAR_VERTICAL: f32 = 60.0;
const NEAR_HORIZONTAL: f32 = PITCH / 2.0;
const LIVE_BUDGET: usize = 44;
const STEP_COOLDOWN_MS: u64 = 280;
const GLIDE_MS: f32 = 300.0;

fn delayed(t: f32) -> f32 {
    theme::ease(((t * 300.0 - 100.0) / 200.0).clamp(0.0, 1.0))
}

pub struct SectionState {
    pub collapsed: bool,
    height: Tween,
    opacity: Tween,
    lift: Tween,
    chevron: Tween,
    scroll: SmoothScroll,
    last_step: Option<Instant>,
    max_x: f32,
    client: f32,
    row_height: Rc<Cell<f32>>,
}

impl Default for SectionState {
    fn default() -> Self {
        SectionState {
            collapsed: false,
            height: Tween::new(1.0, 300.0, theme::ease),
            opacity: Tween::new(1.0, 300.0, delayed),
            lift: Tween::new(1.0, 300.0, theme::ease),
            chevron: Tween::new(0.0, 150.0, theme::ease),
            scroll: SmoothScroll::default(),
            last_step: None,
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
            self.height = Tween::new(h, 200.0, theme::ease);
            self.opacity = Tween::new(o, 100.0, theme::ease);
            self.lift = Tween::new(y, 100.0, theme::ease);
            self.height.set(0.0, now);
            self.opacity.set(0.0, now);
            self.lift.set(0.0, now);
        } else {
            self.height = Tween::new(h, 300.0, theme::ease);
            self.opacity = Tween::new(o, 300.0, delayed);
            self.lift = Tween::new(y, 300.0, theme::ease);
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
        ScrollDelta::Lines(l) => (l.x * 40.0, l.y * 40.0),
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
    height: f32,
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
            .last_step
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(STEP_COOLDOWN_MS))
        {
            return;
        }
        let here = state.scroll.target();
        let next = if delta > 0.0 {
            (((here + 0.5) / PITCH).floor() + 1.0) * PITCH
        } else {
            ((here - 0.5) / PITCH).floor() * PITCH
        };
        let target = state.snapped(next.max(0.0));
        if (target - here).abs() < 0.5 {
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
        let viewport_h = self.scroll.viewport_height();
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
            + if empty.is_some() { 102.0 } else { 0.0 };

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
            rows.push(Row { index, y, height });
            y += height;
        }

        let mut seen: HashSet<String> = HashSet::new();
        let mut live = 0usize;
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
                ((scroll_w / width - 0.01).ceil() as usize).max(1)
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

            let near_vertical = row.y + row.height > offset - NEAR_VERTICAL
                && row.y < offset + viewport_h + NEAR_VERTICAL;
            let cards: Vec<AnyElement> = if body {
                visible
                    .iter()
                    .enumerate()
                    .map(|(position, &frame_index)| {
                        let frame = &collection.frames[frame_index];
                        let left = position as f32 * PITCH;
                        let near = near_vertical
                            && left + card::WIDTH > x - NEAR_HORIZONTAL
                            && left < x + width + NEAR_HORIZONTAL;
                        let near = near && live < LIVE_BUDGET;
                        live += usize::from(near);
                        let started = *appear.entry(frame.key.clone()).or_insert(now);
                        seen.insert(frame.key.clone());
                        let t = (now.duration_since(started).as_secs_f32() * 1000.0
                            / card::APPEAR_MS)
                            .min(1.0);
                        if t < 1.0 && !crate::components::gamification::reduced_motion() {
                            *animating = true;
                        }
                        let appear_t = if crate::components::gamification::reduced_motion() {
                            1.0
                        } else {
                            theme::ease_out(t)
                        };
                        card::render(
                            Shown {
                                frame,
                                collection,
                                coins,
                                now_ms,
                                near,
                                appear: appear_t,
                                dots: dots.clone(),
                            },
                            animating,
                            window,
                            cx,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };

            let title_slug = slug.clone();
            let header = div()
                .flex()
                .items_center()
                .gap(px(12.))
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

            let row_h = row_cell.get();
            let slug_wheel = slug.clone();
            let carousel = div()
                .id(SharedString::from(format!("shop-row-{slug}")))
                .relative()
                .w_full()
                .h(px(row_h))
                .overflow_hidden()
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
                                        && (row_cell.replace(height) - height).abs() > 0.5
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
                                            px(-20.0 * (1.0 - lift)),
                                        ))
                                        .child(carousel),
                                ),
                        )
                    })
                    .into_any_element(),
            );
        }
        appear.retain(|key, _| seen.contains(key));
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
        let motion = gpui::millis(150).with_easing(theme::ease);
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
