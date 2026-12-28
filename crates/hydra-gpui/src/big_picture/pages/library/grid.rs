//! The games of the page: rows of cards (or the list), only the visible ones
//! built, and how they move when the list changes. A card's place in the
//! layout is always its last one; a transform draws it on the way there.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, Bounds, Styled, Window, div, point, prelude::*, px, size};
use hydra_bp_data::library_page::{CONCEALED_TAB, ViewMode};
use hydra_bp_nav::auto_scroll::{ScrollOffsets, get_prefer_center_target};
use hydra_bp_nav::geometry::{Rect, ScrollContainer};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::Presentation;

use super::art;
use super::cards::{self, CardGeom, CardLook};
use super::collections::{COVER_RATIO, is_collection_tab, pile_start};
use super::stage::{
    FOLD, FOLD_GAP_DELAY_MS, Flight, GAP, GONE, Leave, OPEN, OPEN_STAGGER_MAX, OPEN_STAGGER_MS,
    Pose, REVEAL_GAP_DELAY_MS, SLIDE, SLIDE_STAGGER_MAX, SLIDE_STAGGER_MS, SORT, Stage, Timing,
};
use super::{LibraryPage, SCROLL_ID, filters, ids_local as ids};
use crate::big_picture::components::css_shadow;
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::vertical_game_card::{Cover, VerticalGameCard};
use crate::big_picture::nav::{
    self,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;

/// The grid's side padding, then its row gap.
const GRID_PADDING: f32 = 64.;
const LIST_PADDING_NARROW: f32 = 24.;
const ROW_GAP: f32 = 64.;
const LIST_ROW_GAP: f32 = 32.;
/// Under the first games of a collection.
const FIRST_ROW_ROOM: f32 = 24.;
/// Rows beyond the viewport, each side, whose cards take part in a motion.
const OVERSCAN_ROWS: usize = 1;
const ROWS_AHEAD: usize = 2;
/// The lit card is this much larger, and glows in its cover's colour.
const LIT_GROWTH: f32 = 0.045;
const LIT_GLOW: f32 = 0.5;
const LIT_GLOW_DROP: f32 = 18.;
const LIT_GLOW_BLUR: f32 = 60.;
const CARD_OUTSET: f32 = 96.;

/// From this window width on: the columns and the gap between them. The
/// widest one first.
const GRID_COLUMNS: [(f32, usize, f32); 3] = [(2560., 6, 32.), (1920., 5, 32.), (1280., 4, 32.)];
const LIST_COLUMNS: [(f32, usize, f32); 3] = [(2240., 4, 32.), (LIST_WIDE, 3, 32.), (0., 2, 16.)];
const LIST_WIDE: f32 = 1281.;
/// Narrower windows get as many columns of this width as fit.
const NARROW_CARD: f32 = 260.;
const NARROW_GAP: f32 = 24.;
const SMALL_WINDOW: f32 = 720.;
const SMALL_GAP: f32 = 16.;
/// A game that comes into the list grows into its place.
const ENTER_SCALE: f32 = 0.86;
const LEAVE_SCALE: f32 = 0.9;
/// What a game folded shut keeps of its width.
const FOLDED: f32 = 0.02;

/// How the cards get to their new places.
#[derive(Clone, Debug)]
pub(super) enum GridMotion {
    /// From the browser: these covers from where they are, the others out of
    /// the card.
    Open {
        covers: HashMap<String, Pose>,
        pile: Option<Pose>,
    },
    /// The next tab from the right (1) or the left (-1).
    Slide(f32),
    /// Another order, another choice, another view.
    Sort,
    /// One game left the list: concealed, or taken out.
    Fold,
    /// One game left the concealed ones.
    Reveal,
}

/// A card as it was drawn last, its cover in the window.
pub(super) struct DrawnCard {
    pub row: Rc<Presentation>,
    pub pose: Pose,
    pub geom: CardGeom,
}

impl DrawnCard {
    /// Its place as an upright cover (the list's are wide).
    pub fn cover(&self) -> Pose {
        let mut pose = self.pose;
        pose.w = pose.h / COVER_RATIO;
        pose
    }
}

/// A game that left the list, on its way out.
pub(super) struct Leaver {
    row: Rc<Presentation>,
    geom: CardGeom,
}

pub(super) struct ItemsOf {
    shown: Rc<Vec<Rc<Presentation>>>,
    columns: usize,
    list: bool,
    own_scroll: bool,
}

impl PartialEq for ItemsOf {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.shown, &other.shown)
            && self.columns == other.columns
            && self.list == other.list
            && self.own_scroll == other.own_scroll
    }
}

/// The grid's (or the list's) places.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub list: bool,
    pub columns: usize,
    pub padding: f32,
    pub gap: f32,
    pub geom: CardGeom,
    pitch: f32,
    row_gap: f32,
}

impl Layout {
    pub fn new(view: ViewMode, viewport_w: f32) -> Self {
        let list = view == ViewMode::List;
        let page_w = viewport_w - super::PAGE_LEFT;
        let padding = if list && viewport_w < LIST_WIDE {
            LIST_PADDING_NARROW
        } else {
            GRID_PADDING
        };
        let grid_w = page_w - 2. * padding;
        let steps = if list { LIST_COLUMNS } else { GRID_COLUMNS };
        let step = steps.iter().find(|(from, ..)| viewport_w >= *from);
        let (columns, gap) = step.map_or_else(
            || {
                let fit = (grid_w + NARROW_GAP) / (NARROW_CARD + NARROW_GAP);
                let gap = if viewport_w <= SMALL_WINDOW {
                    SMALL_GAP
                } else {
                    NARROW_GAP
                };
                (fit.floor().max(1.) as usize, gap)
            },
            |(_, columns, gap)| (*columns, *gap),
        );
        let card_w = (grid_w - gap * (columns - 1) as f32) / columns as f32;
        let geom = if list {
            CardGeom::horizontal(card_w)
        } else {
            CardGeom::new(card_w)
        };
        let row_gap = if list { LIST_ROW_GAP } else { ROW_GAP };
        Layout {
            list,
            columns,
            padding,
            gap,
            geom,
            pitch: geom.height + row_gap,
            row_gap,
        }
    }

    /// The top left of card `index`, from the grid's.
    fn card(&self, index: usize) -> (f32, f32) {
        let (row, column) = (index / self.columns, index % self.columns);
        (
            self.padding + column as f32 * (self.geom.width + self.gap),
            row as f32 * self.pitch,
        )
    }

    /// The cover of card `index`, from the grid's top left.
    fn slot(&self, index: usize) -> Pose {
        let (x, y) = self.card(index);
        // inside the card's border
        Pose::at(x + 1., y + 1., self.geom.cover_w, self.geom.cover_h)
    }

    pub fn height(&self, count: usize) -> f32 {
        let rows = count.div_ceil(self.columns);
        (rows as f32 * self.pitch - self.row_gap).max(0.)
    }
}

/// `pose` as wide as `slot` is for its height: a cover on its way between
/// the browser and the list's wide cards.
fn as_wide_as(pose: Pose, slot: &Pose) -> Pose {
    Pose {
        w: pose.h * slot.w / slot.h.max(1.),
        ..pose
    }
}

fn ids_of(rows: &[Rc<Presentation>]) -> Vec<&str> {
    rows.iter().map(|row| row.game.id()).collect()
}

/// How the list gets from `before` to `after` in one tab.
fn change(before: &[&str], after: &[&str], concealed: bool) -> GridMotion {
    let left: HashSet<_> = after.iter().collect();
    let gone = before.iter().filter(|id| !left.contains(id)).count();
    if gone == 1 && after.len() + 1 == before.len() {
        if concealed {
            GridMotion::Reveal
        } else {
            GridMotion::Fold
        }
    } else {
        GridMotion::Sort
    }
}

impl LibraryPage {
    /// The focus id of a game's card.
    pub(super) fn item_id(&self, game_id: &str) -> String {
        match self.view_mode {
            ViewMode::Grid => ids::grid_item_id(game_id),
            ViewMode::List => ids::list_item_id(game_id),
        }
    }

    pub(super) fn cover_geom(&self, window: &Window) -> CardGeom {
        Layout::new(ViewMode::Grid, f32::from(window.viewport_size().width)).geom
    }

    /// Takes the rows the data now has, and says how the cards get there.
    pub(super) fn refresh_shown(&mut self, window: &mut Window) {
        let key = (self.data_key.clone(), self.view_mode);
        let same_data = self
            .shown_of
            .as_ref()
            .is_some_and(|data| Rc::ptr_eq(data, &self.data));
        if same_data && self.shown_key.as_ref() == Some(&key) {
            return;
        }
        let rows: Vec<Rc<Presentation>> = self.data.filtered_rows().cloned().collect();
        let tab = self.active_tab();
        let first = self.shown_key.is_none();
        let same_tab = self.shown_tab == tab;
        let view_changed = self
            .shown_key
            .as_ref()
            .is_some_and(|key| key.1 != self.view_mode);
        let (before, after) = (ids_of(&self.shown), ids_of(&rows));
        let changed = before != after || view_changed || !same_tab;
        if !first && changed && self.grid_motion.is_none() {
            self.grid_motion = Some(if same_tab && !view_changed {
                change(&before, &after, tab == CONCEALED_TAB)
            } else {
                GridMotion::Sort
            });
        }
        let focus = self.grid_focus.as_ref().and_then(|(id, index)| {
            if after.contains(&id.as_str()) {
                return None;
            }
            let next = if same_tab {
                after.get((*index).min(after.len().saturating_sub(1)))
            } else {
                after.first()
            };
            Some((id.clone(), next.map(|id| id.to_string())))
        });
        // a game in both lists keeps the focus, at its new place
        if let Some((id, index)) = &mut self.grid_focus
            && let Some(place) = after.iter().position(|other| other == id)
        {
            *index = place;
        }
        self.shown = Rc::new(rows);
        self.shown_of = Some(self.data.clone());
        self.shown_key = Some(key);
        self.shown_tab = tab;
        if let Some((gone, next)) = focus {
            self.focus_after(&gone, next.as_deref(), window);
        }
    }

    /// The focused game left the list: `next` took its place.
    fn focus_after(&mut self, gone: &str, next: Option<&str>, window: &mut Window) {
        let is_gone = |id: &str| id == ids::grid_item_id(gone) || id == ids::list_item_id(gone);
        let was_focused = self.shelf.wanted_focus().is_some_and(is_gone)
            || nav::current_focus_id().is_none_or(|id| is_gone(&id));
        let to = match next {
            Some(id) => self.item_id(id),
            None => ids::FILTERS_COLLECTIONS_BUTTON_ID.to_string(),
        };
        self.grid_focus = next.map(|id| {
            let index = self.shown.iter().position(|row| row.game.id() == id);
            (id.to_string(), index.unwrap_or(0))
        });
        if self.shelf.is_open() {
            self.shelf.set_back_to(to);
        } else if was_focused {
            self.shelf.focus_soon(to, window);
        }
    }

    /// Where the page rests with the focus on the first games of a
    /// collection: they are whole, under as much of its name as fits.
    pub(super) fn first_row_scroll(&self, tab: &str, window: &Window) -> f32 {
        let viewport = window.viewport_size();
        let tv = Sizes::is_tv(window);
        let layout = Layout::new(self.view_mode, f32::from(viewport.width));
        let bottom = self.head_height(tab, tv) + filters::height(tab, tv) + layout.geom.height;
        (bottom + FIRST_ROW_ROOM - f32::from(viewport.height))
            .max(0.)
            .round()
    }

    /// Where the page rests with the focus on game `index`: where the focus
    /// itself would scroll it.
    pub(super) fn resting_scroll(&self, index: usize, window: &Window) -> f32 {
        let tab = self.active_tab();
        let viewport = window.viewport_size();
        let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
        let layout = Layout::new(self.view_mode, w);
        if index < layout.columns && is_collection_tab(&tab) {
            return self.first_row_scroll(&tab, window);
        }
        let tv = Sizes::is_tv(window);
        let grid_top = self.head_height(&tab, tv) + filters::height(&tab, tv);
        let page_h = grid_top + layout.height(self.shown.len()) + super::PAGE_PADDING_BOTTOM;
        let (x, y) = layout.card(index);
        let card = Rect::new(
            x.into(),
            (grid_top + y).into(),
            layout.geom.width.into(),
            layout.geom.height.into(),
        );
        let container = ScrollContainer {
            id: SCROLL_ID.into(),
            rect: Rect::new(0., 0., w.into(), h.into()),
            scroll_left: 0.,
            scroll_top: 0.,
            scroll_width: w.into(),
            scroll_height: page_h.into(),
            client_width: w.into(),
            client_height: h.into(),
        };
        get_prefer_center_target(&card, &container).top.round() as f32
    }

    /// Remembers which game has the focus, for when it leaves the list.
    pub(super) fn follow_grid_focus(&mut self, window: &mut Window) {
        if self.shelf.is_open() {
            self.focus_seen = None;
            return;
        }
        // the focus rests elsewhere until the game it goes to is drawn
        if self.shelf.wanted_focus().is_some() {
            return;
        }
        let Some(id) = nav::current_focus_id() else {
            return;
        };
        let tab = self.active_tab();
        if self.focus_seen.as_ref() != Some(&id) {
            let layout = Layout::new(self.view_mode, f32::from(window.viewport_size().width));
            let mut first_row = self.shown.iter().take(layout.columns);
            if is_collection_tab(&tab) && first_row.any(|row| self.item_id(row.game.id()) == id) {
                let top = self.first_row_scroll(&tab, window).into();
                nav::scroll::animate(SCROLL_ID, ScrollOffsets { left: 0., top }, window);
            }
            self.focus_seen = Some(id.clone());
        }
        let game = id
            .strip_prefix(ids::GRID_ITEM_PREFIX)
            .or_else(|| id.strip_prefix(ids::LIST_ITEM_PREFIX));
        if let Some(game) = game {
            if self.grid_focus.as_ref().is_some_and(|(id, _)| id == game) {
                return;
            }
            if let Some(index) = self.shown.iter().position(|row| row.game.id() == game) {
                self.grid_focus = Some((game.to_string(), index));
            }
        } else if id.starts_with(ids::FILTERS_PREFIX) || id.starts_with(ids::HERO_PREFIX) {
            self.grid_focus = None;
        }
    }

    /// Sends the cards drawn last on their way out, but for the ones in
    /// `stays`. `top` is the page's scroll.
    pub(super) fn send_off(
        &mut self,
        how: impl Fn(Pose) -> Leave,
        stays: impl Fn(&str) -> bool,
        top: f32,
        now: Instant,
    ) {
        for card in std::mem::take(&mut self.drawn) {
            let id = card.row.game.id().to_string();
            if stays(&id) {
                continue;
            }
            let pose = card.pose.moved(-super::PAGE_LEFT, top);
            let leaver = Leaver {
                row: card.row,
                geom: card.geom,
            };
            self.leaving.send_off(
                format!("{}:{id}", self.leave_count),
                leaver,
                pose,
                how(pose),
                now,
            );
        }
        self.leave_count += 1;
    }

    /// Gives the cards their flights for the change that just happened.
    fn start_motion(
        &mut self,
        motion: GridMotion,
        layout: &Layout,
        grid_top: f32,
        visible: std::ops::RangeInclusive<usize>,
        page_w: f32,
        now: Instant,
    ) {
        let scroll = self.scroll_y();
        let before: HashMap<String, Pose> = self
            .drawn
            .iter()
            .map(|card| {
                let pose = card.pose.moved(-super::PAGE_LEFT, scroll);
                (card.row.game.id().to_string(), pose)
            })
            .collect();
        let shown = self.shown.clone();
        let stays: HashSet<&str> = match motion {
            GridMotion::Slide(_) => HashSet::new(),
            _ => shown.iter().map(|row| row.game.id()).collect(),
        };
        let away = |pose: Pose| Leave::To(pose.scaled(LEAVE_SCALE).opacity(0.), GONE);
        let leave = |pose: Pose| match motion {
            GridMotion::Slide(side) => Leave::To(pose.moved(-side * page_w, 0.), SLIDE),
            GridMotion::Fold => Leave::To(pose.squeeze(FOLDED).opacity(0.), FOLD),
            GridMotion::Reveal => Leave::Reveal,
            _ => away(pose),
        };
        self.send_off(leave, |id| stays.contains(id), scroll, now);
        self.flights.clear();
        self.labels_from = matches!(motion, GridMotion::Open { .. }).then_some(now);
        for (index, row) in shown.iter().enumerate() {
            let id = row.game.id();
            let near = visible.contains(&(index / layout.columns));
            let slot = layout.slot(index).moved(0., grid_top);
            let known = before.get(id).copied();
            if !near && known.is_none() {
                continue;
            }
            let enter = slot.scaled(ENTER_SCALE).opacity(0.);
            let (from, timing): (Pose, Timing) = match &motion {
                GridMotion::Open { covers, pile } => {
                    let from = match (covers.get(id), pile) {
                        (Some(pose), _) => {
                            let pose = pose.moved(-super::PAGE_LEFT, scroll);
                            as_wide_as(pose, &slot)
                        }
                        (None, Some(pile)) => {
                            pile_start(pile.moved(-super::PAGE_LEFT, scroll), slot)
                        }
                        (None, None) => enter,
                    };
                    let wait = index.min(OPEN_STAGGER_MAX) as f32 * OPEN_STAGGER_MS;
                    (from, OPEN.delay(wait))
                }
                GridMotion::Slide(side) => {
                    let column = index % layout.columns;
                    let order = if *side > 0. {
                        column
                    } else {
                        layout.columns - 1 - column
                    };
                    let wait = order.min(SLIDE_STAGGER_MAX) as f32 * SLIDE_STAGGER_MS;
                    (slot.moved(side * page_w, 0.), SLIDE.delay(wait))
                }
                GridMotion::Sort => (known.unwrap_or(enter), SORT),
                GridMotion::Fold => (known.unwrap_or(enter), GAP.delay(FOLD_GAP_DELAY_MS)),
                GridMotion::Reveal => (known.unwrap_or(enter), GAP.delay(REVEAL_GAP_DELAY_MS)),
            };
            self.flights
                .insert(id.to_string(), Flight::new(from, slot, timing, now));
        }
    }

    /// The cards on their way out, over the page.
    pub(super) fn render_leaving(&mut self, now: Instant, window: &mut Window) -> Vec<AnyElement> {
        if self.leaving.is_empty() {
            return Vec::new();
        }
        self.leaving.sweep(now);
        if self.leaving.running(now) {
            window.request_animation_frame();
        }
        let leaving: Stage<Leaver> = std::mem::take(&mut self.leaving);
        let cards = leaving
            .drawn(now)
            .map(|drawn| still_card(drawn.content, &drawn.pose, window))
            .collect();
        self.leaving = leaving;
        cards
    }

    /// The grid: rows of vertical cards, only the visible ones built.
    pub(super) fn render_grid(
        &mut self,
        grid_top: f32,
        now: Instant,
        window: &mut Window,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let (viewport_w, viewport_h) = (f32::from(viewport.width), f32::from(viewport.height));
        let page_w = viewport_w - super::PAGE_LEFT;
        let layout = Layout::new(self.view_mode, viewport_w);
        let scroll_y = self.scroll_y();
        let shown = self.shown.clone();
        let rows = shown.len().div_ceil(layout.columns);
        let row_at = |y: f32| ((y - grid_top) / layout.pitch).floor().max(0.) as usize;
        let last = rows.saturating_sub(1);
        let from = row_at(scroll_y).saturating_sub(OVERSCAN_ROWS);
        let to = (row_at(scroll_y + viewport_h).min(last) + OVERSCAN_ROWS).min(last);
        if let Some(motion) = self.grid_motion.take() {
            self.start_motion(motion, &layout, grid_top, from..=to, page_w, now);
        }
        let flying = self.flights.values().any(|flight| flight.running(now));
        if flying {
            window.request_animation_frame();
        }
        let label_level = self.labels_from.map_or(1., |since| {
            let t = now.duration_since(since).as_secs_f32() * 1000. / OPEN.ms;
            t.min(1.)
        });
        if label_level >= 1. {
            self.labels_from = None;
        }
        let region = if layout.list {
            ids::FOCUS_LIST_REGION_ID
        } else {
            ids::FOCUS_GRID_REGION_ID
        };
        let origin = self.origin.get();
        self.drawn.clear();
        let own_scroll = is_collection_tab(&self.shown_tab);

        Group::grid(region).scope(|| {
            let items = self.grid_items(region, &shown, &layout, own_scroll);
            nav::elements::declare_block(
                &items,
                Rc::new(move |index| {
                    let (x, y) = layout.card(index);
                    Some(Bounds::new(
                        point(origin.x + px(x), origin.y + px(grid_top + y - scroll_y)),
                        size(px(layout.geom.width), px(layout.geom.height)),
                    ))
                }),
            );
            let columns = layout.columns;
            let first_visible = row_at(scroll_y - CARD_OUTSET);
            let last_visible = row_at(scroll_y + viewport_h + CARD_OUTSET).min(last);
            let near_from = first_visible.saturating_sub(ROWS_AHEAD) * columns;
            let near_to = ((last_visible + ROWS_AHEAD + 1) * columns).min(shown.len());
            let mut indices: BTreeSet<usize> = (near_from..near_to).collect();
            if flying {
                let running = self.flights.iter().filter(|(_, f)| f.running(now));
                indices.extend(running.filter_map(|(id, _)| items.position(&self.item_id(id))));
            }
            let focus = nav::current_focus_id().and_then(|id| items.position(&id));
            let menu = self.context_menu.as_ref().map(|menu| menu.game_id.clone());
            let scale = window.scale_factor();
            // (in front, card): the lit card over the others
            let mut built: Vec<(i32, AnyElement)> = Vec::new();
            for index in indices {
                let row = &shown[index];
                let r = index / columns;
                let (x, y) = layout.card(index);
                let id = row.game.id();
                let flight = self.flights.get(id).copied();
                // the grid's origin is on a whole pixel, the cards'
                // aren't (fractional columns and rows). The scroll
                // offset is left out: it would make a new picture on
                // every frame of a scroll.
                let geom = CardGeom {
                    origin: Some((x, y)),
                    img_dest: true,
                    ..layout.geom
                };
                let slot = layout.slot(index).moved(0., grid_top);
                let is_flying = flight.is_some_and(|flight| flight.running(now));
                let is_drawn = is_flying || (from..=to).contains(&r);
                let is_visible = is_flying || (first_visible..=last_visible).contains(&r);
                let is_near_focus = focus.is_some_and(|focus| is_beside(index, focus, columns));
                if !is_visible && !is_near_focus && menu.as_deref() != Some(id) {
                    self.card_fx.update(&self.item_id(id), false, now);
                    art::in_list(true, || cards::load_ahead(row, geom, scale));
                    if is_drawn {
                        self.drawn.push(DrawnCard {
                            row: row.clone(),
                            pose: slot.moved(super::PAGE_LEFT, -scroll_y),
                            geom,
                        });
                    }
                    continue;
                }
                let mut pose = flight.map_or(slot, |flight| flight.toward(slot, now));
                let look = CardLook {
                    label: label_level,
                    moved: flight.is_some(),
                    own_scroll: r == 0 && own_scroll,
                };
                let overrides = self.card_overrides(&shown, index, &layout);
                let card = art::in_list(!is_visible, || {
                    self.vertical_card(row, geom, overrides, look, window)
                });
                if !layout.list {
                    pose = pose.scaled(1. + LIT_GROWTH * card.level);
                }
                let glow = card.dominant.filter(|_| card.level > 0.).map(|color| {
                    css_shadow(
                        0.,
                        LIT_GLOW_DROP,
                        LIT_GLOW_BLUR,
                        super::fade(color, LIT_GLOW * card.level),
                    )
                });
                if is_drawn {
                    self.drawn.push(DrawnCard {
                        row: row.clone(),
                        pose: pose.moved(super::PAGE_LEFT, -scroll_y),
                        geom,
                    });
                }
                built.push((
                    stacking(index, card.level),
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .rounded(px(theme::spacing(2.)))
                        .opacity(pose.opacity)
                        .when(pose != slot, |d| {
                            d.transform(
                                pose.transform_from(&slot)
                                    .origin(px(1. + geom.cover_w / 2.), px(1. + geom.cover_h / 2.)),
                            )
                        })
                        .children(glow.map(|glow| {
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w(px(geom.width))
                                .h(px(geom.height))
                                .rounded(px(theme::spacing(2.)))
                                .shadow(vec![glow])
                        }))
                        .child(card.element)
                        .into_any_element(),
                ));
            }
            built.sort_by_key(|(front, _)| *front);
            let height = layout.height(shown.len());
            div()
                .relative()
                .w_full()
                .h(px(height))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(layout.padding))
                        .w(px(page_w - 2. * layout.padding))
                        .h(px(height))
                        .child(nav::elements::region_probe(region)),
                )
                .children(built.into_iter().map(|(_, card)| card))
                .into_any_element()
        })
    }

    fn grid_items(
        &mut self,
        region: &str,
        shown: &Rc<Vec<Rc<Presentation>>>,
        layout: &Layout,
        own_scroll: bool,
    ) -> Rc<nav::Block> {
        let of = ItemsOf {
            shown: shown.clone(),
            columns: layout.columns,
            list: layout.list,
            own_scroll,
        };
        if let Some((made_of, items)) = &self.grid_items
            && *made_of == of
        {
            return items.clone();
        }
        let items = nav::elements::block(region, || {
            for (index, row) in shown.iter().enumerate() {
                FocusItem::new(self.item_id(row.game.id()))
                    .suppress_auto_scroll(own_scroll && index < layout.columns)
                    .navigation_overrides(self.card_overrides(shown, index, layout))
                    .mount();
            }
        });
        self.grid_items = Some((of, items.clone()));
        items
    }

    /// Row navigation over the grid's rows.
    fn card_overrides(
        &self,
        shown: &[Rc<Presentation>],
        index: usize,
        layout: &Layout,
    ) -> FocusOverrides {
        let columns = layout.columns;
        let (row, col) = (index / columns, index % columns);
        let rows = shown.len().div_ceil(columns);
        let at = |i: usize| FocusOverrideTarget::item(self.item_id(shown[i].game.id()));
        let mut o = FocusOverrides::new();
        if col > 0 {
            o = o.with(FocusDirection::Left, at(index - 1));
        }
        o.with(
            FocusDirection::Right,
            if col + 1 < columns && index + 1 < shown.len() {
                at(index + 1)
            } else {
                FocusOverrideTarget::Block
            },
        )
        .with(
            FocusDirection::Up,
            if row > 0 {
                at(index - columns)
            } else {
                FocusOverrideTarget::Region {
                    region_id: ids::FILTERS_TOOLBAR_REGION_ID.into(),
                    entry_direction: Some(FocusDirection::Down),
                    initial_focus_id: None,
                    prefer_remembered_focus: None,
                }
            },
        )
        .with(
            FocusDirection::Down,
            if row + 1 < rows {
                at(((row + 1) * columns + col).min(shown.len() - 1))
            } else {
                FocusOverrideTarget::Block
            },
        )
    }
}

fn is_beside(index: usize, focus: usize, columns: usize) -> bool {
    let distance = index.abs_diff(focus);
    let is_same_row = index / columns == focus / columns;
    distance == 0 || distance == columns || (distance == 1 && is_same_row)
}

fn stacking(index: usize, lit: f32) -> i32 {
    if lit > 0. {
        i32::MAX
    } else {
        // the first ones out of the pile are in front
        -(index as i32)
    }
}

/// A card that only leaves: no focus item, no menu.
fn still_card(leaver: &Leaver, pose: &Pose, window: &mut Window) -> AnyElement {
    let geom = CardGeom {
        origin: None,
        img_dest: false,
        ..leaver.geom
    };
    let game = &leaver.row.game;
    let (left, top) = (
        (pose.x - geom.cover_w / 2.).round() - 1.,
        (pose.y - geom.cover_h / 2.).round() - 1.,
    );
    let slot = Pose::at(left + 1., top + 1., geom.cover_w, geom.cover_h);
    let media = cards::moving_cover(&leaver.row, leaver.geom, false, window).media;
    let card = if geom.horizontal {
        div()
            .m(px(1.))
            .relative()
            .w(px(geom.cover_w))
            .h(px(geom.cover_h))
            .rounded(px(theme::SPACING_UNIT))
            .overflow_hidden()
            .bg(theme::surface())
            .children(media)
            .into_any_element()
    } else {
        let language = crate::app::i18n().language().to_string();
        let card = VerticalGameCard::new(
            format!("library-leaving-{}", game.id()),
            geom.width,
            game.title().to_string(),
            cards::playtime_label(game, &language),
        );
        card.cover(media.map_or(Cover::Loading, Cover::Media))
            .render(window)
    };
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .opacity(pose.opacity)
        .transform(
            pose.transform_from(&slot)
                .origin(px(1. + geom.cover_w / 2.), px(1. + geom.cover_h / 2.)),
        )
        .child(card)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_leaves_folds_or_is_revealed() {
        let before = ["a", "b", "c"];
        assert!(matches!(
            change(&before, &["a", "c"], false),
            GridMotion::Fold
        ));
        assert!(matches!(
            change(&before, &["a", "c"], true),
            GridMotion::Reveal
        ));
    }

    #[test]
    fn any_other_change_reorders_the_grid() {
        let before = ["a", "b", "c"];
        for after in [
            &["c", "b", "a"][..],
            &["a"],
            &["a", "b", "c", "d"],
            &["a", "d"],
        ] {
            assert!(matches!(change(&before, after, false), GridMotion::Sort));
        }
    }

    #[test]
    fn a_wide_card_keeps_the_height_of_the_cover() {
        let slot = Pose::new(0., 0., 460., 215.);
        let pose = as_wide_as(Pose::new(5., 6., 100., 150.), &slot);
        assert_eq!(pose.h, 150.);
        assert!((pose.w / pose.h - 460. / 215.).abs() < 0.001);
    }
}
