//! Drag to reorder in the custom sort.
//!
//! - A press on a card that moves more than 4px from where it was pressed
//!   lifts it: an overlay copy follows the pointer, turned 3deg and scaled
//!   1.05 with a white ring and a shadow (lifted over 0.18s ease-out), while
//!   the card's own slot dims (opacity .2, scale .94, grayscale, 0.2s ease)
//!   under a dashed outline.
//! - The slot under the pointer (from the resting grid, gaps counting for
//!   the card on their left and above) takes the dragged card at once; the
//!   cards in between slide (transform 0.24s cubic-bezier(.2, 0, 0, 1)). A
//!   new move waits until the pointer has gone 12px from the last one.
//!   Near the top or bottom edge (96px) the list scrolls, up to 22px a
//!   frame the closer it gets.
//! - Releasing over the grid keeps the order (saved when it changed) and
//!   the card glides from the overlay into its slot (0.24s); Escape or a
//!   release outside the grid puts everything back.
//! - A release that never reached the window (made over another window,
//!   after Alt+Tab) ends the drag as a release outside the grid, on the
//!   first pointer event that finds the button up.
//! - The slot check runs again whenever the list moves under the pointer
//!   (the wheel, the autoscroll, the toolbar hiding): the scroll listener
//!   on the games scroll.
//!
//! The cards slide only while a drag runs and for 0.24s after it.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, BoxShadow, Context, CursorStyle, ElementTransform, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Styled, Window, div, prelude::*,
    px,
};
use hydra_core::collection_order::OrderGame;
use hydra_core::library::{Presentation, SortBy};

use super::custom_order;
use super::{GAP, Grid, LibraryPage};
use crate::theme::{self, Tween, black, white};

/// The settle and the cards' slides: 0.24s.
pub(super) const MOVE_MS: f32 = 240.0;
/// The drag-source look: opacity, scale and grayscale, 0.2s ease.
const SOURCE_MS: f32 = 200.0;
const SOURCE_OPACITY: f32 = 0.2;
const SOURCE_SCALE: f32 = 0.94;
/// The lift: 0.18s ease-out.
const LIFT_MS: f32 = 180.0;
/// The overlay card's tilt.
const TILT_DEG: f32 = 3.0;
const TILT_SCALE: f32 = 1.05;
/// A new move waits until the pointer has gone this far from the last one.
const MOVE_MIN_DISTANCE: f32 = 12.0;
/// A drag starts once the pointer is more than 4px from the press on
/// either axis.
const DRAG_THRESHOLD: f32 = 4.0;
/// The autoscroll's edge zone and its largest step (px per frame).
const EDGE_ZONE: f32 = 96.0;
const MAX_STEP: f32 = 22.0;
const FRAME_MS: f32 = 1000.0 / 60.0;

/// cubic-bezier(0.2, 0, 0, 1): the slide and the settle.
pub(super) fn ease_move(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.0, 0.0, 1.0, t)
}

fn ms(since: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(since).as_secs_f32() * 1000.0
}

/// A press on a card, not a drag yet.
pub(super) struct Press {
    key: String,
    at: Point<Pixels>,
}

/// The drag.
pub(super) struct Drag {
    pub source_key: String,
    /// The previewed order.
    pub order: Vec<String>,
    /// Each shown card's place when the drag began: the cards keep that paint
    /// order while it runs.
    pub resting: HashMap<String, usize>,
    /// The cards as shown when it began.
    start: Vec<Rc<Presentation>>,
    /// The pointer's offset in the card it grabbed.
    grab: (f32, f32),
    /// The overlay's size (the card's at the start).
    size: (f32, f32),
    pointer: Point<Pixels>,
    /// Where (in the grid) the last move happened.
    last_move: Option<(f32, f32)>,
    /// The scroll offset and the grid's top at the last slot check: when
    /// either changes, the list moved under the pointer.
    checked: (f32, f32),
    lifted: Instant,
    /// The last autoscroll step.
    scrolled: Option<Instant>,
}

/// A card's slide to a new slot (one transform transition for x and y).
#[derive(Clone, Copy)]
struct Glide {
    from: (f32, f32),
    to: (f32, f32),
    start: Option<Instant>,
}

impl Glide {
    fn at(to: (f32, f32)) -> Self {
        Glide {
            from: to,
            to,
            start: None,
        }
    }

    fn value(&self, now: Instant) -> (f32, f32) {
        let Some(start) = self.start else {
            return self.to;
        };
        let e = ease_move((ms(start, now) / MOVE_MS).min(1.0));
        (
            self.from.0 + (self.to.0 - self.from.0) * e,
            self.from.1 + (self.to.1 - self.from.1) * e,
        )
    }

    fn running(&self, now: Instant) -> bool {
        self.start.is_some_and(|s| ms(s, now) < MOVE_MS)
    }

    /// Retargets from where it is, over the whole duration (a transition
    /// interrupted by a new value).
    fn set(&mut self, to: (f32, f32), now: Instant) {
        if (to.0 - self.to.0).abs() < 0.01 && (to.1 - self.to.1).abs() < 0.01 {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = Some(now);
    }
}

/// The dropped card gliding from the overlay into its slot.
struct Settle {
    key: String,
    /// The overlay's place less the slot's, at the drop.
    delta: (f32, f32),
    started: Instant,
}

/// The cards' motion around a drag.
#[derive(Default)]
pub(super) struct Reorder {
    /// On from a drag's start to MOVE_MS after its end.
    on: bool,
    until: Option<Instant>,
    /// Reduced motion at the drag's start: no slides.
    reduced: bool,
    slots: HashMap<String, Glide>,
    /// The drag-source look per card, 0..1 (eased both ways).
    sources: HashMap<String, Tween>,
    settle: Option<Settle>,
}

/// How a card draws this frame in the custom sort.
pub(super) struct Look {
    /// Its place in the scroll content (before the scroll offset).
    pub x: f32,
    pub y: f32,
    /// The drag-source look (0..1).
    pub source: f32,
    /// The settle's transform (opacity 1, no filter, while it runs).
    pub settle: Option<ElementTransform>,
    /// The dashed outline of the dragged card's slot.
    pub outline: bool,
}

impl LibraryPage {
    pub(super) fn custom_sort(&self) -> bool {
        self.filters.sort_by == SortBy::Custom
    }

    /// The collection whose order the page shows (not Favorites or Hidden).
    pub(super) fn order_collection_id(&self) -> Option<String> {
        self.filters
            .collection
            .clone()
            .filter(|id| id != crate::data::FAVORITES_COLLECTION_ID)
            .filter(|id| id != crate::data::HIDDEN_COLLECTION_ID)
    }

    /// Reads the local order again when the account changes (none signed
    /// out).
    pub(super) fn sync_order_account(&mut self, cx: &gpui::App) {
        let account = {
            let session = crate::app::session(cx).read(cx);
            (session.signed_in && !session.user_id.is_empty()).then(|| session.user_id.to_string())
        };
        if self.order_account.as_ref() == Some(&account) {
            return;
        }
        self.custom_order = custom_order::read(account.as_deref());
        self.order_account = Some(account);
        if self.custom_sort() {
            self.apply_filters(false);
        }
    }

    /// The collection's order, or the local one.
    pub(super) fn saved_order(&self) -> Vec<String> {
        self.collection_order
            .clone()
            .unwrap_or_else(|| self.custom_order.clone())
    }

    /// The scroll area in window coordinates (the drop target).
    fn scroll_bounds(&self, grid: &Grid) -> Option<gpui::Bounds<Pixels>> {
        let page = self.page_bounds.get()?;
        Some(gpui::Bounds {
            origin: gpui::point(
                page.origin.x + px(grid.scroll_x),
                page.origin.y + px(grid.scroll_y),
            ),
            size: gpui::size(px(grid.scroll_w), px(grid.scroll_h)),
        })
    }

    /// Card `index`'s place in the scroll content.
    pub(super) fn slot_xy(grid: &Grid, index: usize) -> (f32, f32) {
        let (row, col) = (index / grid.columns, index % grid.columns);
        (
            4.0 + col as f32 * (grid.card_w + GAP),
            4.0 + row as f32 * grid.row_step,
        )
    }

    /// A left press on the page: on a card in the custom sort, it may become
    /// a drag.
    pub(super) fn press_card(&mut self, ev: &MouseDownEvent, window: &mut Window) {
        self.press = None;
        if !self.custom_sort() || self.drag.is_some() || self.menu.is_some() {
            return;
        }
        let now = Instant::now();
        let grid = self.grid(window, now);
        let offset = self.scroll.offset(now);
        if let Some(index) = self.card_at(&grid, offset, ev.position) {
            self.press = Some(Press {
                key: self.shown_keys[index].clone(),
                at: ev.position,
            });
        }
    }

    /// Any pointer move in the window (a press past the threshold starts the
    /// drag; a drag follows the pointer).
    pub(super) fn drag_pointer_move(
        &mut self,
        ev: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_none() {
            let Some(press) = &self.press else {
                return;
            };
            if ev.pressed_button != Some(MouseButton::Left) {
                self.press = None;
                return;
            }
            let dx = f32::from(ev.position.x - press.at.x);
            let dy = f32::from(ev.position.y - press.at.y);
            if dx.abs() <= DRAG_THRESHOLD && dy.abs() <= DRAG_THRESHOLD {
                return;
            }
            if let Some(press) = self.press.take() {
                self.start_drag(press.key, press.at, ev.position, window, cx);
            }
            return;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            // the release went to another window (Alt+Tab): the drag ends with no
            // drop on the grid
            self.finish_drag(false, window, cx);
            return;
        }
        if let Some(drag) = self.drag.as_mut() {
            drag.pointer = ev.position;
        }
        self.update_hovered_slot(window, Instant::now());
        cx.notify();
    }

    /// Any left press in the window while a drag runs: its release was lost
    /// (a press needs the button up first), so the drag ended there, outside
    /// the grid. The press itself goes on as usual.
    pub(super) fn drag_pointer_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            self.finish_drag(false, window, cx);
        }
    }

    /// Any release in the window: the drop. True when it ended a drag (the
    /// release goes no further: no click).
    pub(super) fn drag_pointer_up(
        &mut self,
        ev: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.press = None;
        if self.drag.is_none() {
            return false;
        }
        if let Some(drag) = self.drag.as_mut() {
            drag.pointer = ev.position;
        }
        let grid = self.grid(window, Instant::now());
        let inside = self
            .scroll_bounds(&grid)
            .is_some_and(|b| b.contains(&ev.position));
        self.finish_drag(inside, window, cx);
        true
    }

    /// Lifts the card. The overlay keeps the offset of the point that was
    /// pressed, not of the one that crossed the threshold; `pointer` is where
    /// it is now.
    fn start_drag(
        &mut self,
        key: String,
        pressed: Point<Pixels>,
        pointer: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let (Some(&index), Some(page)) = (self.shown_index.get(&key), self.page_bounds.get())
        else {
            return;
        };
        let grid = self.grid(window, now);
        let offset = self.scroll.offset(now);
        let (sx, sy) = Self::slot_xy(&grid, index);
        let origin = (
            f32::from(page.origin.x) + grid.scroll_x + sx,
            f32::from(page.origin.y) + grid.scroll_y + sy - offset,
        );
        self.set_hovered(None, now);
        self.drag = Some(Drag {
            source_key: key.clone(),
            order: self.saved_order(),
            resting: self
                .shown_keys
                .iter()
                .enumerate()
                .map(|(i, k)| (k.clone(), i))
                .collect(),
            start: self.ordered.clone(),
            grab: (
                f32::from(pressed.x) - origin.0,
                f32::from(pressed.y) - origin.1,
            ),
            size: (grid.card_w, grid.card_h),
            pointer,
            last_move: None,
            checked: (offset, grid.scroll_y),
            lifted: now,
            scrolled: None,
        });
        self.reorder.on = true;
        self.reorder.reduced = theme::reduced_motion();
        self.reorder.until = None;
        self.reorder.settle = None;
        let reduced = self.reorder.reduced;
        let source = self
            .reorder
            .sources
            .entry(key)
            .or_insert_with(|| Tween::new(0.0, SOURCE_MS, theme::ease));
        if reduced {
            source.jump(1.0);
        } else {
            source.set(1.0, now);
        }
        // Escape reaches the page wherever the dragged card scrolls to
        window.focus(&self.drag_focus.clone(), cx);
        cx.notify();
    }

    /// The dragged card takes the slot under the pointer.
    pub(super) fn update_hovered_slot(&mut self, window: &Window, now: Instant) {
        let Some(page) = self.page_bounds.get() else {
            return;
        };
        let grid = self.grid(window, now);
        let offset = self.scroll.offset(now);
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.checked = (offset, grid.scroll_y);
        let x = f32::from(drag.pointer.x - page.origin.x) - grid.scroll_x - 4.0;
        let y = f32::from(drag.pointer.y - page.origin.y) - grid.scroll_y - 4.0 + offset;
        if let Some((lx, ly)) = drag.last_move
            && (x - lx).hypot(y - ly) < MOVE_MIN_DISTANCE
        {
            return;
        }
        // the grid cell under the pointer
        let column = (x / (grid.card_w + GAP)).floor();
        let row = (y / grid.row_step).floor();
        if column < 0.0 || column >= grid.columns as f32 || row < 0.0 {
            return;
        }
        let index = row as usize * grid.columns + column as usize;
        let source = drag.source_key.clone();
        let Some(hovered) = self.shown_keys.get(index).cloned() else {
            return;
        };
        if hovered != source
            && self.preview_move_onto(&source, &hovered)
            && let Some(drag) = self.drag.as_mut()
        {
            drag.last_move = Some((x, y));
        }
    }

    /// Moves `source` onto `target` in the previewed order (false when either
    /// isn't shown).
    fn preview_move_onto(&mut self, source: &str, target: &str) -> bool {
        let place = |key: &str| {
            self.ordered
                .iter()
                .position(|g| custom_order::game_key(&g.game) == key)
        };
        let (Some(source_index), Some(target_index)) = (place(source), place(target)) else {
            return false;
        };
        let Some(drag) = &self.drag else {
            return false;
        };
        let order = custom_order::move_in_order(
            &drag.order,
            &self.ordered,
            source,
            target,
            source_index < target_index,
        );
        if let Some(drag) = self.drag.as_mut() {
            drag.order = order;
        }
        self.apply_filters(false);
        true
    }

    /// The drop (`inside`: over the grid) or a cancel.
    pub(super) fn finish_drag(
        &mut self,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let Some(drag) = self.drag.take() else {
            return;
        };
        let overlay = (
            f32::from(drag.pointer.x) - drag.grab.0,
            f32::from(drag.pointer.y) - drag.grab.1,
        );
        let start_keys: Vec<String> = drag
            .start
            .iter()
            .map(|g| custom_order::game_key(&g.game))
            .collect();
        let previewed: Vec<String> = custom_order::sort_groups(drag.start.clone(), &drag.order)
            .iter()
            .map(|g| custom_order::game_key(&g.game))
            .collect();
        let commit = inside && !custom_order::same_order(&previewed, &start_keys);
        if commit {
            self.commit_order(drag.order, cx);
        }
        // the drag's order gives way to the saved one (the committed order)
        self.apply_filters(false);
        let reduced = self.reorder.reduced;
        if commit
            && !reduced
            && let (Some(&index), Some(page)) = (
                self.shown_index.get(&drag.source_key),
                self.page_bounds.get(),
            )
        {
            let grid = self.grid(window, now);
            let offset = self.scroll.offset(now);
            let (sx, sy) = Self::slot_xy(&grid, index);
            let slot = (
                f32::from(page.origin.x) + grid.scroll_x + sx,
                f32::from(page.origin.y) + grid.scroll_y + sy - offset,
            );
            self.reorder.settle = Some(Settle {
                key: drag.source_key.clone(),
                delta: (overlay.0 - slot.0, overlay.1 - slot.1),
                started: now,
            });
        }
        if let Some(source) = self.reorder.sources.get_mut(&drag.source_key) {
            if reduced {
                source.jump(0.0);
            } else {
                source.set(0.0, now);
            }
        }
        self.reorder.until = Some(now + Duration::from_millis(MOVE_MS as u64));
        cx.notify();
    }

    /// Saves the order: the local order, or the collection's through the API.
    fn commit_order(&mut self, order: Vec<String>, cx: &mut Context<Self>) {
        let Some(collection_id) = self.order_collection_id() else {
            self.save_custom_order(order);
            return;
        };
        let groups: Vec<Rc<Presentation>> = self
            .groups
            .iter()
            .chain(self.hidden.iter())
            .cloned()
            .collect();
        let next = custom_order::expand_collection_order(&order, &self.collection_games, &groups);
        let current = custom_order::expand_collection_order(
            self.collection_order.as_deref().unwrap_or_default(),
            &self.collection_games,
            &groups,
        );
        let keys = |games: &[OrderGame]| games.iter().map(OrderGame::key).collect::<Vec<_>>();
        if custom_order::same_order(&keys(&next), &keys(&current)) {
            return;
        }
        self.commit_collection_order(collection_id, next, false, cx);
    }

    /// Saves the local order: the keys of games no longer in the library drop
    /// out, once the hidden games of this account are known.
    fn save_custom_order(&mut self, order: Vec<String>) {
        let known: std::collections::HashSet<String> = self
            .groups
            .iter()
            .chain(self.hidden.iter())
            .flat_map(|g| g.members.iter().map(custom_order::game_key))
            .collect();
        let account = self.order_account.clone().flatten();
        let hidden_known = account.is_none() || (!self.hidden_loading && !self.hidden_failed);
        let next: Vec<String> = if hidden_known {
            order
                .into_iter()
                .filter(|key| known.contains(key))
                .collect()
        } else {
            order
        };
        custom_order::write(account.as_deref(), &next);
        self.custom_order = next;
    }

    /// Shows the collection's order at once, saves it (one save at a time),
    /// and the "couldn't save" toast when it fails. `reset`: the reset's
    /// success toast after the save.
    fn commit_collection_order(
        &mut self,
        collection_id: String,
        games: Vec<OrderGame>,
        reset: bool,
        cx: &mut Context<Self>,
    ) {
        super::order_saves::begin(&collection_id, games.iter().map(OrderGame::key).collect());
        self.apply_filters(false);
        let page = cx.entity().downgrade();
        // queued here, on the UI thread, so the saves go out in drop order
        hydra_core::collection_order::set_collection_game_order(
            crate::app::db(),
            crate::app::api(),
            collection_id,
            games,
            move |result| {
                let failed = result.is_err();
                crate::ui_thread::invoke(move |cx| {
                    if failed {
                        crate::components::toast::error(
                            crate::app::tr("library.custom_order_save_failed"),
                            cx,
                        );
                    } else if reset {
                        crate::components::toast::success(
                            crate::app::tr("library.custom_order_reset"),
                            cx,
                        );
                    }
                    super::order_saves::finish(cx);
                    let _ = page.update(cx, |_, cx| cx.notify());
                });
            },
        );
    }

    /// The display menu's "Reset custom order", confirmed.
    fn reset_custom_order(&mut self, cx: &mut Context<Self>) {
        if let Some(collection_id) = self.order_collection_id() {
            self.commit_collection_order(collection_id, Vec::new(), true, cx);
            return;
        }
        self.custom_order.clear();
        custom_order::write(self.order_account.clone().flatten().as_deref(), &[]);
        crate::components::toast::success(crate::app::tr("library.custom_order_reset"), cx);
        self.apply_filters(false);
        cx.notify();
    }

    /// The reset confirmation (a danger confirmation).
    pub(super) fn confirm_reset_order(&mut self, cx: &mut Context<Self>) {
        let description = if self.order_collection_id().is_some() {
            "library.reset_collection_order_description"
        } else {
            "library.reset_custom_order_description"
        };
        let page = cx.entity().downgrade();
        crate::components::modal::confirm(
            crate::components::modal::Confirm::new(
                crate::app::tr("library.reset_custom_order_title"),
                crate::app::tr(description),
                crate::app::tr("library.reset_custom_order_confirm"),
                crate::app::tr("sidebar.cancel"),
                true,
                move |_, cx| {
                    let _ = page.update(cx, |page, cx| page.reset_custom_order(cx));
                },
            ),
            cx,
        );
    }

    /// Once per frame: the drag's autoscroll, the end of the motion after a
    /// drop. True while something moves.
    pub(super) fn drive_reorder(&mut self, grid: &Grid, now: Instant, window: &mut Window) -> bool {
        let mut moving = false;
        if let Some(until) = self.reorder.until
            && now >= until
            && self.drag.is_none()
        {
            self.reorder.on = false;
            self.reorder.until = None;
            self.reorder.slots.clear();
        }
        self.reorder
            .sources
            .retain(|_, t| t.running(now) || t.target() > 0.0);
        if self
            .reorder
            .settle
            .as_ref()
            .is_some_and(|s| ms(s.started, now) >= MOVE_MS)
        {
            self.reorder.settle = None;
        }
        // (a held drag draws only when the pointer moves; a slide asks for
        // its own frames)
        moving |= self.reorder.until.is_some()
            || self.reorder.settle.is_some()
            || self.reorder.sources.values().any(|t| t.running(now));
        // the autoscroll near the top or bottom edge
        if let (Some(page), Some(drag)) = (self.page_bounds.get(), self.drag.as_mut()) {
            let top = f32::from(page.origin.y) + grid.scroll_y;
            let bottom = top + grid.scroll_h;
            let y = f32::from(drag.pointer.y);
            let step = |distance: f32| (MAX_STEP * (1.0 - distance.max(0.0) / EDGE_ZONE)).ceil();
            let delta = if y - top < EDGE_ZONE {
                -step(y - top)
            } else if bottom - y < EDGE_ZONE {
                step(bottom - y)
            } else {
                0.0
            };
            if delta == 0.0 {
                drag.scrolled = None;
            } else {
                // one step a frame at 60Hz
                let dt = drag
                    .scrolled
                    .map_or(FRAME_MS, |at| ms(at, now))
                    .clamp(0.0, 50.0);
                drag.scrolled = Some(now);
                let offset = self.scroll.offset(now);
                let next = (offset + delta * dt / FRAME_MS).clamp(0.0, grid.max_scroll);
                if (next - offset).abs() > 0.001 {
                    self.scroll.set(next);
                    // the scroll event's hit test
                    self.update_hovered_slot(window, now);
                }
                moving = true;
            }
        }
        // the scroll listener's hit test: the list moved under the pointer
        // (the wheel's smooth scroll, the scrollbar, the toolbar sliding)
        if let Some(drag) = &self.drag {
            let offset = self.scroll.offset(now);
            if (offset - drag.checked.0).abs() > 0.01
                || (grid.scroll_y - drag.checked.1).abs() > 0.01
            {
                self.update_hovered_slot(window, now);
            }
        }
        moving
    }

    /// Card `key` at shown place `index` this frame.
    pub(super) fn look(&mut self, key: &str, index: usize, grid: &Grid, now: Instant) -> Look {
        let target = Self::slot_xy(grid, index);
        let (x, y) = if self.reorder.on && !self.reorder.reduced {
            let glide = self
                .reorder
                .slots
                .entry(key.to_string())
                .or_insert_with(|| Glide::at(target));
            glide.set(target, now);
            if glide.running(now) {
                self.needs_frame = true;
            }
            glide.value(now)
        } else {
            target
        };
        let source = self.reorder.sources.get(key).map_or(0.0, |t| t.value(now));
        let settle = self
            .reorder
            .settle
            .as_ref()
            .filter(|s| s.key == key)
            .map(|s| {
                let p = ease_move((ms(s.started, now) / MOVE_MS).min(1.0));
                ElementTransform::translate(px(s.delta.0 * (1.0 - p)), px(s.delta.1 * (1.0 - p)))
                    .then_rotate_degrees(TILT_DEG * (1.0 - p))
                    .then_scale(TILT_SCALE + (1.0 - TILT_SCALE) * p)
            });
        let outline = self.drag.as_ref().is_some_and(|d| d.source_key == key);
        Look {
            x,
            y,
            source,
            settle,
            outline,
        }
    }

    /// A card that left the screen (out of the virtualized rows) slides no
    /// more: coming back, it starts at its slot.
    pub(super) fn keep_slots(&mut self, drawn: &std::collections::HashSet<String>) {
        self.reorder.slots.retain(|key, _| drawn.contains(key));
    }

    /// The order the cards on screen paint in: the drag's resting order
    /// while it runs.
    pub(super) fn paint_order(&self, indices: &mut [usize]) {
        if let Some(drag) = &self.drag {
            indices.sort_by_key(|i| {
                self.shown_keys
                    .get(*i)
                    .and_then(|k| drag.resting.get(k))
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
    }

    /// The slot's dashed outline.
    pub(super) fn outline(x: f32, y: f32, w: f32, h: f32) -> AnyElement {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .rounded(px(8.))
            .border_2()
            .border_dashed()
            // dashes on the 2px border: 3x long, 2x apart
            .border_dashed_length(3.0)
            .border_dashed_gap(2.0)
            .border_color(white(0.35))
            .into_any_element()
    }

    /// The overlay following the pointer, drawn over everything: `card` is the
    /// copy of the dragged card at the overlay's size.
    pub(super) fn drag_overlay(
        &mut self,
        now: Instant,
        card: impl FnOnce(&mut Self, (f32, f32), usize) -> Option<AnyElement>,
    ) -> Option<AnyElement> {
        let page = self.page_bounds.get()?;
        let drag = self.drag.as_ref()?;
        let index = *self.shown_index.get(&drag.source_key)?;
        let (w, h) = drag.size;
        let x = f32::from(drag.pointer.x - page.origin.x) - drag.grab.0;
        let y = f32::from(drag.pointer.y - page.origin.y) - drag.grab.1;
        let elapsed = ms(drag.lifted, now);
        let lift = if self.reorder.reduced {
            1.0
        } else {
            theme::ease_out((elapsed / LIFT_MS).min(1.0))
        };
        if lift < 1.0 {
            self.needs_frame = true;
        }
        let card = card(self, (w, h), index)?;
        // box-shadow: 0 0 0 1px rgba(255,255,255,.5), 0 20px 40px rgba(0,0,0,.6),
        // from 0 0 0 0 transparent, 0 8px 10px -2px rgba(0,0,0,.5)
        let shadows = vec![
            BoxShadow::new(px(0.), px(0.), white(0.5 * lift)).spread_radius(px(lift)),
            BoxShadow::new(px(0.), px(8. + 12. * lift), black(0.5 + 0.1 * lift))
                .blur_radius(px(10. + 30. * lift))
                .spread_radius(px(-2. + 2. * lift)),
        ];
        let lifted = div()
            .relative()
            .size_full()
            .rounded(px(8.))
            .shadow(shadows)
            .transform(
                ElementTransform::rotate_degrees(TILT_DEG * lift)
                    .then_scale(1.0 + (TILT_SCALE - 1.0) * lift),
            )
            .child(card);
        Some(
            gpui::deferred(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(w))
                    .h(px(h))
                    .child(lifted),
            )
            .priority(50)
            .into_any_element(),
        )
    }

    /// The drag's window-wide pointer: an arrow over the grid, "no drop"
    /// elsewhere (no drop target there).
    pub(super) fn drag_cursor(
        &self,
        grid: &Grid,
    ) -> Option<impl Fn(Point<Pixels>) -> Option<CursorStyle> + 'static> {
        self.drag.as_ref()?;
        let bounds = self.scroll_bounds(grid)?;
        Some(move |p: Point<Pixels>| {
            Some(if bounds.contains(&p) {
                CursorStyle::Arrow
            } else {
                CursorStyle::OperationNotAllowed
            })
        })
    }

    /// Leaving the page (or the sort) mid-drag puts everything back.
    pub(super) fn drop_drag_state(&mut self) {
        self.press = None;
        self.drag = None;
        self.reorder = Reorder::default();
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The previewed order while a drag runs.
    pub(super) fn preview_order(&self) -> Option<&[String]> {
        self.drag.as_ref().map(|d| d.order.as_slice())
    }

    /// The dragged card's art stays loaded wherever it scrolls (its overlay
    /// shows it).
    pub(super) fn dragged_index(&self) -> Option<usize> {
        self.drag
            .as_ref()
            .and_then(|d| self.shown_index.get(&d.source_key).copied())
    }
}

// ---- scripted checks ------------------------------------------------------------

thread_local! {
    /// The dev hooks still to run (once each).
    static DEV_PENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

fn dev_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty() && v != "0")
}

impl LibraryPage {
    /// Dev hooks, once the cards show:
    /// - `HYDRA_DEV_LIBRARY_SORT=custom` starts in that sort,
    ///   `HYDRA_DEV_LIBRARY_VIEW=large` (grid, compact) in that view;
    /// - `HYDRA_DEV_LIBRARY_COLLECTION=first` picks the first collection
    ///   with two games or more (`=<id>`: that one);
    /// - `HYDRA_DEV_LIBRARY_MENU=display` opens the sort menu, `=reset` the
    ///   reset confirmation, `=reset-confirmed` resets as its Reset does;
    /// - `HYDRA_DEV_LIBRARY_DRAG=<from>:<to>[:drop]` drags shown card
    ///   `from` onto card `to` and holds it there (`drop`: releases it over
    ///   the grid a second later; `:wheel[:<n>]`: a second later, `n` wheel
    ///   notches down (3 lines each, 400ms apart, default 3) at the held
    ///   pointer, and the drag stays held). The held drag has no button
    ///   down, so a scripted `move` (HYDRA_MAIN_SCRIPT) ends it as a lost
    ///   release.
    pub(super) fn dev_hooks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !DEV_PENDING.with(|p| p.get()) {
            return;
        }
        let wanted = [
            "HYDRA_DEV_LIBRARY_SORT",
            "HYDRA_DEV_LIBRARY_VIEW",
            "HYDRA_DEV_LIBRARY_COLLECTION",
            "HYDRA_DEV_LIBRARY_MENU",
            "HYDRA_DEV_LIBRARY_DRAG",
        ];
        if !wanted.iter().any(|name| dev_var(name).is_some()) {
            DEV_PENDING.with(|p| p.set(false));
            return;
        }
        if self.loading || self.page_bounds.get().is_none() {
            window.request_animation_frame();
            return;
        }
        if self.shown.is_empty() || self.sort_trigger.get().is_none() {
            // (the trigger's bounds come with a frame)
            window.request_animation_frame();
            return;
        }
        DEV_PENDING.with(|p| p.set(false));
        if dev_var("HYDRA_DEV_LIBRARY_SORT").as_deref() == Some("custom") {
            self.filters.sort_by = SortBy::Custom;
        }
        if let Some(view) = dev_var("HYDRA_DEV_LIBRARY_VIEW") {
            self.filters.view = crate::data::ViewMode::parse(&view);
        }
        if let Some(choice) = dev_var("HYDRA_DEV_LIBRARY_COLLECTION") {
            let id = if choice == "first" {
                // the first collection (in library order) on two cards or more
                let mut counts: Vec<(String, usize)> = Vec::new();
                for group in &self.groups {
                    for id in group.game.collection_ids() {
                        match counts.iter_mut().find(|(c, _)| *c == id) {
                            Some(entry) => entry.1 += 1,
                            None => counts.push((id, 1)),
                        }
                    }
                }
                counts.into_iter().find(|(_, n)| *n >= 2).map(|(id, _)| id)
            } else {
                Some(choice)
            };
            eprintln!("[dev] library collection: {id:?}");
            self.filters.collection = id;
        }
        self.apply_filters(false);
        match dev_var("HYDRA_DEV_LIBRARY_MENU").as_deref() {
            Some("display") => cx.defer_in(window, |this, window, cx| {
                this.toggle_menu(super::Menu::Display, window, cx)
            }),
            Some("reset") => cx.defer_in(window, |this, _, cx| this.confirm_reset_order(cx)),
            // the confirmation's Reset, pressed
            Some("reset-confirmed") => {
                cx.defer_in(window, |this, _, cx| this.reset_custom_order(cx))
            }
            _ => {}
        }
        let Some(spec) = dev_var("HYDRA_DEV_LIBRARY_DRAG") else {
            return;
        };
        let parts: Vec<&str> = spec.split(':').collect();
        let (Some(from), Some(to)) = (
            parts.first().and_then(|p| p.parse::<usize>().ok()),
            parts.get(1).and_then(|p| p.parse::<usize>().ok()),
        ) else {
            return;
        };
        let drop = parts.get(2) == Some(&"drop");
        let wheel = (parts.get(2) == Some(&"wheel")).then(|| {
            parts
                .get(3)
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(3)
        });
        // 2.5s in, once the covers show (for recordings of the slide)
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.dev_drag(from, to, drop, window, cx)
            });
            let Some(notches) = wheel else {
                return;
            };
            cx.background_executor()
                .timer(Duration::from_millis(1000))
                .await;
            for _ in 0..notches {
                let Ok(Some(position)) =
                    this.read_with(cx, |this, _| this.drag.as_ref().map(|d| d.pointer))
                else {
                    return;
                };
                eprintln!("[dev] library drag: wheel down");
                // through the window, as a real wheel (outside the page's
                // update: the page's own handler takes it)
                let _ = cx.update(|window, cx| {
                    window.dispatch_event(
                        gpui::PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                            position,
                            delta: gpui::ScrollDelta::Lines(gpui::point(0.0, -3.0)),
                            modifiers: Default::default(),
                            touch_phase: gpui::TouchPhase::Moved,
                        }),
                        cx,
                    );
                    window.refresh();
                });
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
            }
        })
        .detach();
    }

    fn dev_drag(
        &mut self,
        from: usize,
        to: usize,
        drop: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let (Some(page), Some(key)) = (self.page_bounds.get(), self.shown_keys.get(from).cloned())
        else {
            return;
        };
        let grid = self.grid(window, now);
        let offset = self.scroll.offset(now);
        // grabbed a little left of and above its middle, held over the
        // target's lower right so the slot shows beside the overlay
        let at = |index: usize, fx: f32, fy: f32| {
            let (x, y) = Self::slot_xy(&grid, index);
            gpui::point(
                page.origin.x + px(grid.scroll_x + x + grid.card_w * fx),
                page.origin.y + px(grid.scroll_y + y - offset + grid.card_h * fy),
            )
        };
        eprintln!("[dev] library drag: {key} from #{from} onto #{to}");
        let pressed = at(from, 0.4, 0.45);
        self.start_drag(key, pressed, pressed, window, cx);
        if let Some(drag) = self.drag.as_mut() {
            drag.pointer = at(to.min(self.shown.len().saturating_sub(1)), 0.8, 0.8);
        }
        self.update_hovered_slot(window, now);
        cx.notify();
        if drop {
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let _ = this.update_in(cx, |this, window, cx| {
                    eprintln!("[dev] library drag: drop");
                    this.finish_drag(true, window, cx)
                });
            })
            .detach();
        }
    }
}

/// The card's drag-source look for a progress `t`: (opacity, scale).
pub(super) fn source_look(t: f32) -> (f32, f32) {
    (
        1.0 + (SOURCE_OPACITY - 1.0) * t,
        1.0 + (SOURCE_SCALE - 1.0) * t,
    )
}
