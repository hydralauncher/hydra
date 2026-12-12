//! Moving downloads between the hero, the queue and the paused list: the
//! move mode (X on a queued or paused card, D-pad up / down, A confirms, B
//! cancels), mouse drag and drop (sticky targets, the card's midpoint rule,
//! the hero assist and the edge auto-scroll), the preview layout both
//! draw, the optimistic layout after a commit, and the commit calls.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Bounds, IntoElement, Pixels, Point, Window, canvas, prelude::*};
use hydra_bp_data::download_moves::{self as moves, Area, Commit, Layout, MoveMode, Target};
use hydra_bp_data::downloads::DownloadsPageGames;
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::service::{FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::menu::page_handler;
use super::{DownloadsPage, SCROLL_ID, hero_primary_focus_id, main_focus_id};
use crate::big_picture::app::BigPicture;
use crate::big_picture::nav;

/// The room a preview scroll keeps above and below its target.
const SAFE_MARGIN: f32 = 96.;
/// A preview scroll's duration.
const PREVIEW_SCROLL_MS: f32 = 180.;
const CROSS_SECTION_CENTER_THRESHOLD: f32 = 96.;
/// The edge auto-scroll: its zone, and its smallest and largest step.
const EDGE_ZONE: f32 = 120.;
const EDGE_MIN_STEP: f32 = 8.;
const EDGE_MAX_STEP: f32 = 30.;
/// Windows' drag threshold (`SM_CXDRAG` / `SM_CYDRAG`): a native drag
/// starts once the pointer leaves a 4px box around the press.
const DRAG_THRESHOLD: f32 = 4.;

/// The drop targets' rectangles, measured while painting.
#[derive(Default)]
pub(super) struct DropRects {
    pub hero: Option<Bounds<Pixels>>,
    pub queue: Option<Bounds<Pixels>>,
    pub paused: Option<Bounds<Pixels>>,
}

/// A press on a drag source that may become a drag.
pub(super) struct Drag {
    pub source: String,
    pub area: Area,
    pub start: Point<Pixels>,
    /// Where the pointer is, and where in the card it grabbed (the drag
    /// image's offset).
    pub pointer: Point<Pixels>,
    pub grab: Point<Pixels>,
    pub card_size: (f32, f32),
    pub started: bool,
    /// The sticky drop target.
    pub target: Option<Target>,
    pub preview: Option<Layout>,
    /// The drag assist last targeted the hero.
    pub last_assist_hero: bool,
}

/// The optimistic layout after a commit.
pub(super) struct Optimistic {
    pub source: String,
    pub target: Target,
    pub layout: Layout,
}

/// The preview scroll: 180ms easeOutCubic on the page's scroll box.
pub(super) struct ScrollTween {
    from: f32,
    to: f32,
    at: Instant,
}

impl DownloadsPage {
    /// The preview layout over the page's real areas.
    pub(super) fn base_layout(&self, source: &str) -> Layout {
        Layout {
            source: source.to_string(),
            hero: self.actual.active.as_ref().map(|g| g.id().to_string()),
            queue: self
                .actual
                .queued
                .iter()
                .map(|g| g.id().to_string())
                .collect(),
            paused: self
                .actual
                .paused
                .iter()
                .map(|g| g.id().to_string())
                .collect(),
        }
    }

    /// A game can go to the hero: no active download, or one that isn't
    /// extracting.
    pub(super) fn can_promote(&self) -> bool {
        !self.actual.active.as_ref().is_some_and(is_extracting)
    }

    /// The active download can leave the hero.
    fn can_move_from_hero(&self) -> bool {
        self.actual
            .active
            .as_ref()
            .is_some_and(|g| !is_extracting(g))
    }

    /// The preview layout: the move mode's, the drag's, then the optimistic
    /// one.
    fn preview_layout(&self) -> Option<&Layout> {
        self.move_mode
            .as_ref()
            .map(|m| &m.layout)
            .or_else(|| self.drag.as_ref().and_then(|d| d.preview.as_ref()))
            .or_else(|| self.optimistic.as_ref().map(|o| &o.layout))
    }

    /// The areas as the preview places them.
    pub(super) fn rendered_games(&mut self, actual: DownloadsPageGames) -> DownloadsPageGames {
        self.actual = actual;
        // the optimistic layout goes once the real one matches; a hero
        // promotion once it is the hero
        if let Some(optimistic) = &self.optimistic {
            let actual = self.base_layout(&optimistic.source);
            let done = match optimistic.target {
                Target::Hero => actual.hero.as_deref() == Some(optimistic.source.as_str()),
                _ => actual.same_lists(&optimistic.layout),
            };
            if done {
                self.optimistic = None;
            }
        }
        let Some(layout) = self.preview_layout().cloned() else {
            return self.actual.clone();
        };
        let find = |id: &String| -> Option<LibraryGame> {
            self.actual
                .active
                .iter()
                .chain(&self.actual.queued)
                .chain(&self.actual.paused)
                .find(|g| g.id() == id)
                .cloned()
        };
        DownloadsPageGames {
            active: layout.hero.as_ref().and_then(find),
            queued: layout.queue.iter().filter_map(find).collect(),
            paused: layout.paused.iter().filter_map(find).collect(),
            completed: self.actual.completed.clone(),
            view: self.actual.view.clone(),
        }
    }

    /// The page's navigation: up / down walk the cards across the sections;
    /// down from the last one is blocked.
    pub(super) fn nav_overrides(&self, focus_id: &str) -> Option<FocusOverrides> {
        let sections: [Vec<String>; 4] = [
            self.shown
                .active
                .iter()
                .map(|_| hero_primary_focus_id())
                .collect(),
            self.shown
                .queued
                .iter()
                .map(|g| main_focus_id(g.id()))
                .collect(),
            self.shown
                .paused
                .iter()
                .map(|g| main_focus_id(g.id()))
                .collect(),
            self.shown
                .completed
                .iter()
                .map(|g| main_focus_id(g.id()))
                .collect(),
        ];
        let (section, index) = sections
            .iter()
            .enumerate()
            .find_map(|(s, items)| items.iter().position(|id| id == focus_id).map(|i| (s, i)))?;
        let items = &sections[section];
        let previous = sections[..section]
            .iter()
            .rev()
            .find(|c| !c.is_empty())
            .and_then(|c| c.last().cloned());
        let next = sections[section + 1..]
            .iter()
            .find(|c| !c.is_empty())
            .and_then(|c| c.first().cloned());
        let up = index
            .checked_sub(1)
            .and_then(|i| items.get(i).cloned())
            .or(previous);
        let down = items.get(index + 1).cloned().or(next);
        Some(FocusOverrides {
            up: up.map(FocusOverrideTarget::item),
            down: Some(down.map_or(FocusOverrideTarget::Block, FocusOverrideTarget::item)),
            ..Default::default()
        })
    }

    // ---- the move mode

    /// Starts the move mode on `game_id`.
    pub(super) fn begin_move(&mut self, game_id: &str) {
        if self.move_mode.is_some() {
            return;
        }
        let base = self.base_layout(game_id);
        if base.placement() == Some(Target::Hero) && !self.can_move_from_hero() {
            return;
        }
        self.menu = None;
        self.move_mode = MoveMode::begin(&base, game_id);
        self.last_move_area = self.move_mode.as_ref().map(|m| m.target.area());
        self.cross_section = false;
    }

    /// The focus id that stands for a placement.
    fn focus_for(area: Area, game_id: &str) -> String {
        match area {
            Area::Hero => hero_primary_focus_id(),
            _ => main_focus_id(game_id),
        }
    }

    /// Cancels the move mode.
    fn cancel_move(&mut self) {
        if let Some(mode) = self.move_mode.take() {
            self.pending_focus = Some(Self::focus_for(mode.source_area, &mode.layout.source));
        }
    }

    /// Moves the card one place up or down.
    fn step_move(&mut self, up: bool) {
        let can_promote = self.can_promote();
        if let Some(mode) = &mut self.move_mode {
            mode.step(up, can_promote);
        }
    }

    /// Confirms the move.
    fn confirm_move(&mut self, cx: &mut App) {
        let Some(mode) = self.move_mode.as_ref() else {
            return;
        };
        if mode.committing {
            return;
        }
        let Some(placement) = mode.layout.placement() else {
            return;
        };
        let (source, area) = (mode.layout.source.clone(), mode.source_area);
        if mode.unchanged() {
            self.pending_focus = Some(Self::focus_for(area, &source));
            self.move_mode = None;
            return;
        }
        let source_index = self.index_in_area(&source, area);
        self.begin_optimistic(&source, area, placement);
        if let Some(commit) = moves::commit_for_placement(area, source_index, placement) {
            self.commit(&source, commit, cx);
        }
        self.move_mode = None;
    }

    fn index_in_area(&self, id: &str, area: Area) -> Option<usize> {
        let list = match area {
            Area::Hero => return None,
            Area::Queue => &self.actual.queued,
            Area::Paused => &self.actual.paused,
        };
        list.iter().position(|g| g.id() == id)
    }

    /// Shows the move's result until the real layout matches it.
    fn begin_optimistic(&mut self, source: &str, area: Area, target: Target) {
        let layout =
            moves::build_preview(&self.base_layout(source), area, target, self.can_promote());
        let Some(placement) = layout.placement() else {
            return;
        };
        self.pending_focus = Some(match placement {
            Target::Hero => hero_primary_focus_id(),
            _ => main_focus_id(source),
        });
        self.optimistic = Some(Optimistic {
            source: source.to_string(),
            target: placement,
            layout,
        });
    }

    /// The page's placement calls: start now, move to paused (behind the
    /// generated-ZIP pause warning), send to the queue, and set a queued or
    /// paused position.
    fn commit(&mut self, game_id: &str, commit: Commit, cx: &mut App) {
        let Some(game) = self
            .actual
            .active
            .iter()
            .chain(&self.actual.queued)
            .chain(&self.actual.paused)
            .find(|g| g.id() == game_id)
            .cloned()
        else {
            return;
        };
        match commit {
            Commit::ToPaused(index) => self.move_to_paused(&game, Some(index), cx),
            other => run_placement(&game, other, false, cx),
        }
    }

    /// Moves a download to the paused list: the generated-ZIP warning first.
    pub(super) fn move_to_paused(
        &mut self,
        game: &LibraryGame,
        index: Option<usize>,
        cx: &mut App,
    ) {
        if crate::services::downloads::requires_pause_confirmation(game.shop(), game.object_id()) {
            self.optimistic = None;
            self.open_pause_warning(game, super::PauseRequest::Move(index));
            return;
        }
        let index = index.unwrap_or(self.actual.paused.len());
        run_placement(game, Commit::ToPaused(index), false, cx);
    }

    /// The move mode's screen actions (none outside it).
    pub(super) fn move_screen_actions(&self) {
        let mut actions = nav::ScreenActionSet::default();
        if self.move_mode.is_some() {
            let this = &self.this;
            actions.press.a = Some(ScreenActionDefinition::Handler(page_handler(
                this,
                |page, _, cx| page.confirm_move(cx),
            )));
            actions.press.b = Some(ScreenActionDefinition::Handler(page_handler(
                this,
                |page, _, _| page.cancel_move(),
            )));
            actions.direction.up = Some(ScreenActionDefinition::Handler(page_handler(
                this,
                |page, _, _| page.step_move(true),
            )));
            actions.direction.down = Some(ScreenActionDefinition::Handler(page_handler(
                this,
                |page, _, _| page.step_move(false),
            )));
            let noop = || ScreenActionDefinition::Handler(nav::Handler::new(|_, _| {}));
            actions.direction.left = Some(noop());
            actions.direction.right = Some(noop());
        }
        nav::screen_actions("downloads-move-mode", actions);
    }

    /// The move mode's effects after a render: the moved card takes the
    /// focus, and a jump between the queue and the paused list scrolls it
    /// toward the middle.
    pub(super) fn move_effects(&mut self, window: &mut Window) {
        let Some(mode) = &self.move_mode else {
            self.last_move_key = None;
            self.last_move_area = None;
            return;
        };
        let Some(placement) = mode.layout.placement() else {
            return;
        };
        let key = placement.key();
        if self.last_move_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.last_move_key = Some(key);
        self.last_move_area = Some(placement.area());
        let target_id = match placement {
            Target::Hero => hero_primary_focus_id(),
            _ => main_focus_id(&mode.layout.source),
        };
        let cross = self.cross_section;
        let source = mode.layout.source.clone();
        let this = self.this.clone();
        window.on_next_frame(move |window, cx| {
            nav::set_focus(&target_id, window);
            if cross {
                let _ = this.update(cx, |root, _| {
                    root.pages.downloads.scroll_preview_into_view(
                        Target::Queue(0),
                        &source,
                        true,
                        CROSS_SECTION_CENTER_THRESHOLD,
                    );
                });
            }
        });
    }

    /// Scrolls the source's card (or the hero drop target) into view.
    fn scroll_preview_into_view(
        &mut self,
        target: Target,
        source: &str,
        center: bool,
        threshold: f32,
    ) {
        let Some(container) = nav::scroll_bounds(SCROLL_ID) else {
            return;
        };
        let rect = match target {
            Target::Hero => self.drop_rects.borrow().hero,
            _ => nav::item_bounds(&main_focus_id(source)),
        };
        let Some(rect) = rect else {
            return;
        };
        let top = -f32::from(self.scroll.offset().y);
        let max = f32::from(self.scroll.max_offset().y).max(0.);
        let (c_top, c_bottom) = (f32::from(container.top()), f32::from(container.bottom()));
        let (t_top, t_bottom) = (f32::from(rect.top()), f32::from(rect.bottom()));
        let next = if center {
            let delta = (t_top + t_bottom) / 2. - (c_top + c_bottom) / 2.;
            if delta.abs() <= threshold {
                return;
            }
            top + delta
        } else if t_top < c_top + SAFE_MARGIN {
            top + (t_top - (c_top + SAFE_MARGIN))
        } else if t_bottom > c_bottom - SAFE_MARGIN {
            top + (t_bottom - (c_bottom - SAFE_MARGIN))
        } else {
            return;
        };
        let to = next.clamp(0., max);
        if (to - top).abs() < 0.01 {
            return;
        }
        self.scroll_tween = Some(ScrollTween {
            from: top,
            to,
            at: Instant::now(),
        });
    }

    /// Advances the preview scroll.
    pub(super) fn tick_scroll(&mut self, window: &mut Window) {
        let Some(tween) = &self.scroll_tween else {
            return;
        };
        let t = (tween.at.elapsed().as_secs_f32() * 1000. / PREVIEW_SCROLL_MS).clamp(0., 1.);
        let eased = 1. - (1. - t).powi(3);
        let top = tween.from + (tween.to - tween.from) * eased;
        self.scroll
            .set_offset(gpui::point(Pixels::ZERO, gpui::px(-top)));
        if t >= 1. {
            self.scroll_tween = None;
        } else {
            window.request_animation_frame();
        }
    }

    // ---- mouse drag and drop

    /// A left press on a drag source's card.
    pub(super) fn press_card(&mut self, game_id: &str, area: Area, at: Point<Pixels>) {
        if self.move_mode.is_some() || (area == Area::Hero && !self.can_move_from_hero()) {
            return;
        }
        let rect = match area {
            Area::Hero => self.drop_rects.borrow().hero,
            _ => nav::item_bounds(&main_focus_id(game_id)),
        };
        let (origin, size) = rect
            .map(|r| {
                (
                    r.origin,
                    (f32::from(r.size.width), f32::from(r.size.height)),
                )
            })
            .unwrap_or((at, (0., 0.)));
        self.drag = Some(Drag {
            source: game_id.to_string(),
            area,
            start: at,
            pointer: at,
            grab: at - origin,
            card_size: size,
            started: false,
            target: None,
            preview: None,
            last_assist_hero: false,
        });
    }

    /// The pointer moved with the button down.
    fn drag_move(&mut self, at: Point<Pixels>) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        drag.pointer = at;
        if !drag.started {
            let d = at - drag.start;
            if f32::from(d.x).abs() <= DRAG_THRESHOLD && f32::from(d.y).abs() <= DRAG_THRESHOLD {
                return false;
            }
            // the drag starts
            drag.started = true;
            self.menu = None;
        }
        self.update_drag_target();
        self.edge_scroll_step();
        true
    }

    /// The innermost drop target under the pointer; sticky: leaving every
    /// target keeps the last one.
    fn update_drag_target(&mut self) {
        let can_promote = self.can_promote();
        let can_from_hero = self.can_move_from_hero();
        let Some(drag) = &self.drag else {
            return;
        };
        let (x, y) = (drag.pointer.x, drag.pointer.y);
        let point = gpui::point(x, y);
        let rects = self.drop_rects.borrow();
        let can_drop = drag.area != Area::Hero || can_from_hero;
        let mut found: Option<Target> = None;
        for (area, list) in [
            (Area::Queue, &self.shown.queued),
            (Area::Paused, &self.shown.paused),
        ] {
            if !can_drop {
                break;
            }
            for (index, game) in list.iter().enumerate() {
                if let Some(rect) = nav::item_bounds(&main_focus_id(game.id()))
                    && rect.contains(&point)
                {
                    let at = moves::card_drop_index(
                        index,
                        f32::from(y),
                        f32::from(rect.top()),
                        f32::from(rect.size.height),
                    );
                    found = Some(Target::for_area(area, at));
                }
            }
            let container = if area == Area::Queue {
                rects.queue
            } else {
                rects.paused
            };
            if found.is_none()
                && let Some(rect) = container
                && rect.contains(&point)
            {
                found = Some(Target::for_area(area, list.len()));
            }
        }
        if found.is_none()
            && drag.area != Area::Hero
            && can_promote
            && rects.hero.is_some_and(|r| r.contains(&point))
        {
            found = Some(Target::Hero);
        }
        drop(rects);
        let Some(target) = found else {
            return;
        };
        self.set_drag_target(target);
    }

    /// The drag's new target: the hero assist, then the drag preview.
    fn set_drag_target(&mut self, target: Target) {
        let can_promote = self.can_promote();
        let Some(drag) = &self.drag else {
            return;
        };
        let (source, area) = (drag.source.clone(), drag.area);
        let new_hero = target == Target::Hero && !drag.last_assist_hero;
        let base = self.base_layout(&source);
        let preview = moves::build_preview(&base, area, target, can_promote);
        let changed_key = drag
            .preview
            .as_ref()
            .and_then(Layout::placement)
            .map(Target::key)
            != preview.placement().map(Target::key);
        if let Some(drag) = &mut self.drag {
            drag.last_assist_hero = target == Target::Hero;
            drag.target = Some(target);
            drag.preview = Some(preview.clone());
        }
        if new_hero {
            self.scroll_preview_into_view(Target::Hero, &source, true, 0.);
        } else if changed_key && let Some(placement) = preview.placement() {
            // the drag preview's own scroll (keep-visible, prefer-center
            // for the hero)
            self.scroll_preview_into_view(placement, &source, placement == Target::Hero, 0.);
        }
    }

    /// One edge auto-scroll step while the pointer is within 120px of the
    /// page's top or bottom edge.
    fn edge_scroll_step(&mut self) -> bool {
        let Some(drag) = &self.drag else {
            return false;
        };
        if !drag.started {
            return false;
        }
        let Some(container) = nav::scroll_bounds(SCROLL_ID) else {
            return false;
        };
        let y = f32::from(drag.pointer.y);
        let top_zone = f32::from(container.top()) + EDGE_ZONE;
        let bottom_zone = f32::from(container.bottom()) - EDGE_ZONE;
        let delta = if y < top_zone {
            -EDGE_MIN_STEP.max(EDGE_MAX_STEP * ((top_zone - y) / EDGE_ZONE).clamp(0., 1.))
        } else if y > bottom_zone {
            EDGE_MIN_STEP.max(EDGE_MAX_STEP * ((y - bottom_zone) / EDGE_ZONE).clamp(0., 1.))
        } else {
            return false;
        };
        let top = -f32::from(self.scroll.offset().y);
        let max = f32::from(self.scroll.max_offset().y).max(0.);
        let next = (top + delta).clamp(0., max);
        if (next - top).abs() < 0.01 {
            return false;
        }
        self.scroll_tween = None;
        self.scroll
            .set_offset(gpui::point(Pixels::ZERO, gpui::px(-next)));
        true
    }

    /// The press ended: a drop (a click when it never moved far enough).
    fn drag_end(&mut self, cx: &mut App) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.started {
            return;
        }
        // the card's click after a drop doesn't open it
        self.suppress_open = true;
        let Some(target) = drag.target else {
            return;
        };
        self.begin_optimistic(&drag.source, drag.area, target);
        let source_index = self.index_in_area(&drag.source, drag.area);
        match moves::commit_for_drop(drag.area, source_index, target) {
            Some(commit) => self.commit(&drag.source, commit, cx),
            None => self.optimistic = None,
        }
    }

    /// While a press may become a drag: the pointer's moves and its release
    /// anywhere in the window, and the edge auto-scroll's frames.
    pub(super) fn drag_layer(&self, window: &mut Window) -> Option<gpui::AnyElement> {
        let drag = self.drag.as_ref()?;
        if drag.started {
            window.request_animation_frame();
        }
        let this = self.this.clone();
        Some(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let moved = this.clone();
                    window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture {
                            return;
                        }
                        let _ = moved.update(cx, |root, cx| {
                            let page = &mut root.pages.downloads;
                            if ev.pressed_button != Some(gpui::MouseButton::Left) {
                                page.drag_end(cx);
                            } else {
                                page.drag_move(ev.position);
                            }
                            cx.notify();
                        });
                    });
                    let released = this.clone();
                    window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, _, cx| {
                        if phase != gpui::DispatchPhase::Capture
                            || ev.button != gpui::MouseButton::Left
                        {
                            return;
                        }
                        let _ = released.update(cx, |root, cx| {
                            root.pages.downloads.drag_end(cx);
                            cx.notify();
                        });
                    });
                },
            )
            .absolute()
            .size_0()
            .into_any_element(),
        )
    }

    /// A frame of the drag: the edge auto-scroll keeps scrolling while the
    /// pointer rests in a zone, and the target follows the content.
    pub(super) fn drag_frame(&mut self) {
        if self.edge_scroll_step() {
            self.update_drag_target();
        }
    }

    /// The press on a card turned into a drop: its click doesn't open it.
    pub(super) fn take_suppressed_open(&mut self) -> bool {
        std::mem::take(&mut self.suppress_open)
    }
}

/// A measuring probe: the element's bounds go into `slot`.
pub(super) fn rect_probe(
    rects: &Rc<RefCell<DropRects>>,
    pick: fn(&mut DropRects) -> &mut Option<Bounds<Pixels>>,
) -> impl IntoElement {
    let rects = rects.clone();
    canvas(
        move |bounds, _, _| *pick(&mut rects.borrow_mut()) = Some(bounds),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The download is extracting.
fn is_extracting(game: &LibraryGame) -> bool {
    game.download()
        .and_then(|d| d.get("extracting"))
        .and_then(|v| v.as_bool())
        == Some(true)
}

/// Run a placement call on a worker, then reload the library.
pub(super) fn run_placement(game: &LibraryGame, commit: Commit, confirmed: bool, _cx: &mut App) {
    use hydra_downloads::manager::PlacementTarget;
    let Some(manager) = crate::services::downloads::manager() else {
        return;
    };
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    crate::ui_thread::spawn(
        "bp-downloads-placement",
        move || match commit {
            Commit::StartNow => manager
                .move_download_placement(&shop, &object_id, PlacementTarget::Hero, None, confirmed)
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Commit::ToPaused(i) => manager
                .move_download_placement(
                    &shop,
                    &object_id,
                    PlacementTarget::Paused,
                    Some(i),
                    confirmed,
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Commit::ToQueue(i) => manager
                .move_download_placement(
                    &shop,
                    &object_id,
                    PlacementTarget::Queue,
                    Some(i),
                    confirmed,
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
            Commit::QueuePosition(i) => {
                manager.set_queue_position(&shop, &object_id, i);
                Ok(())
            }
            Commit::PausedPosition(i) => {
                manager.set_paused_position(&shop, &object_id, i);
                Ok(())
            }
        },
        |result, cx| {
            if let Err(error) = result {
                log::error!("Failed to move the download: {error}");
            }
            crate::services::downloads::touch(cx);
            crate::big_picture::library::reload(cx);
        },
    );
}

/// The card's press handlers and its drag source data.
pub(super) fn card_press(
    this: &gpui::WeakEntity<BigPicture>,
    game_id: String,
    area: Area,
) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |event, _, cx| {
        let _ = this.update(cx, |root, cx| {
            root.pages
                .downloads
                .press_card(&game_id, area, event.position);
            cx.notify();
        });
    }
}
