//! The game achievements page: the hero (the game's art drifting, the
//! logo), the user summary, the toolbar (search, status and sort menus,
//! points), and the virtual list of sets and achievements (`row.rs`), with
//! the souvenir viewer (`souvenir.rs`).
//!
//! The list is virtual: only the entries near the view are built, each
//! placed at its start; an entry's size is its estimate (92 a row, 72 a
//! set header) until it has been laid out once, then its measured height,
//! rounded. Transitions: the hero drift (20s ease-in-out, mirrored), the
//! bars' width (0.4s ease), the reveal keyframes (0.25s ease-out), the set
//! caret (0.15s ease), the souvenir overlay (0.2s ease) and the viewer's
//! backdrop (0.2s ease-in-out).

mod row;
mod souvenir;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

use futures::StreamExt;
use gpui::{
    AnyElement, Context, ElementTransform, FontWeight, ImageSource, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, ScrollHandle, Styled, StyledImage, WeakEntity, Window,
    div, img, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::achievement_list::{self, Entry, Sort, Status};
use hydra_bp_data::game_details::{self as details, GameDetailsInput, Identity};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::achievements::Achievement;

use super::super::app::BigPicture;
use super::library::art::{self, Made};
use super::library::hero::{overlay_gradient, tight_line};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::{exact, icon, outline};
use crate::big_picture::drift::drifting;
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::game::data as game_data;
use crate::theme::white;

const PAGE_REGION_ID: &str = "game-achievements-page";
const LIST_REGION_ID: &str = "game-achievements-list";
const TOOLBAR_REGION_ID: &str = "game-achievements-toolbar";
const SUMMARY_ID: &str = "game-achievements-summary";
const SEARCH_ID: &str = "game-achievements-search";
const STATUS_ID: &str = "game-achievements-status";
const SORT_ID: &str = "game-achievements-sort";
const SCROLL_ID: &str = "page";
/// The list's box (where the list starts in the scroller).
const LIST_PROBE: &str = "game-achievements-list-box";
/// The estimated row and set header heights, the gap and the overscan.
const ROW_ESTIMATE: f32 = 92.;
const SET_ESTIMATE: f32 = 72.;
const GAP: f32 = 4.;
const OVERSCAN: usize = 6;
const HERO_HEIGHT: f32 = 460.;
/// The hero art's drift: 20s each way.
const DRIFT_MS: f32 = 20_000.;
/// The reveal keyframes.
const REVEAL_MS: f32 = 250.;

struct Data {
    route: Identity,
    generation: u64,
    assets: Option<Obj>,
    achievements: Option<Vec<Achievement>>,
}

/// The virtual list's sizes: measured entries (rounded), the others
/// estimated.
#[derive(Default)]
struct Virtual {
    sizes: HashMap<String, f32>,
    /// The entries built on the last frame, to measure on this one.
    rendered: Vec<String>,
}

impl Virtual {
    /// Measures the entries laid out last frame.
    fn measure(&mut self) {
        for id in &self.rendered {
            if let Some(bounds) = nav::item_bounds(id) {
                let height = f32::from(bounds.size.height).round();
                if height > 0. {
                    let old = self.sizes.insert(id.clone(), height);
                    if old != Some(height) && crate::big_picture::dev::trace_on("achievements") {
                        eprintln!(
                            "bp trace achievements measure t={:.1} {id} {old:?} -> {height}",
                            crate::big_picture::dev::trace_ms(Instant::now()),
                        );
                    }
                }
            }
        }
    }
}

/// One entry's place in the list: its start from the list's top, its size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    start: f32,
    size: f32,
}

/// The measurements: each entry after the last one and the gap.
fn slots(sizes: &[f32]) -> Vec<Slot> {
    let mut start = 0.;
    sizes
        .iter()
        .map(|&size| {
            let slot = Slot { start, size };
            start += size + GAP;
            slot
        })
        .collect()
}

/// The visible range: the first entry starting at or before the scroll
/// offset (a binary search), every entry until one ends past the view,
/// then the overscan on both sides. `margin` is the list's top in the
/// scroller's content.
fn visible_range(slots: &[Slot], margin: f32, offset: f32, outer: f32) -> Option<(usize, usize)> {
    let last = slots.len().checked_sub(1)?;
    let start_of = |i: usize| margin + slots[i].start;
    let (first, end) = if slots.len() <= 1 {
        (0, last)
    } else {
        let (mut low, mut high) = (0isize, last as isize);
        let mut found = None;
        while low <= high {
            let middle = (low + high) / 2;
            let value = start_of(middle as usize);
            if value < offset {
                low = middle + 1;
            } else if value > offset {
                high = middle - 1;
            } else {
                found = Some(middle as usize);
                break;
            }
        }
        let first = found.unwrap_or(if low > 0 { low as usize - 1 } else { 0 });
        let mut end = first;
        while end < last && start_of(end) + slots[end].size < offset + outer {
            end += 1;
        }
        (first, end)
    };
    Some((first.saturating_sub(OVERSCAN), (end + OVERSCAN).min(last)))
}

/// The frame interval the focus scroll steps on (60 Hz).
const FRAME_MS: f32 = 1000. / 60.;
/// When the focus scroll's first step runs, in ms after the focus moved.
const FIRST_STEP_MS: f32 = 7.;
/// The focus scroll's duration and its safe margin.
const SCROLL_MS: f32 = 180.;
const SAFE_MARGIN: f32 = 96.;

/// One leg of a focus scroll: when it started (ms after the focus), from,
/// to, and where a re-run of the bridge stopped it (ms, top).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg {
    start: f32,
    from: f32,
    to: f32,
    cut: Option<(f32, f32)>,
}

fn ease_out_cubic(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

impl Leg {
    /// Its scroll top at `ms`, and whether it is over.
    fn at(&self, ms: f32) -> (f32, bool) {
        if let Some((at, top)) = self.cut
            && ms >= at
        {
            return (top, true);
        }
        let t = ((ms - self.start) / SCROLL_MS).clamp(0., 1.);
        (
            self.from + (self.to - self.from) * ease_out_cubic(t),
            t >= 1.,
        )
    }
}

/// The plan's scroll top at `ms` and whether it is over.
fn plan_at(legs: &[Leg], ms: f32) -> (f32, bool) {
    let index = legs.iter().rposition(|leg| leg.start <= ms).unwrap_or(0);
    let (top, over) = legs[index].at(ms);
    (top, over && index + 1 == legs.len())
}

/// The keep-visible target for the entry (its top in the scroller's
/// content, its height) with the page at `top`.
fn keep_visible(top: f32, item_top: f32, item_height: f32, view: f32, max: f32) -> f32 {
    let margin = SAFE_MARGIN.min((view / 2. - 1.).max(0.));
    let rect_top = item_top - top;
    let rect_bottom = rect_top + item_height;
    let delta = if rect_top < margin {
        rect_top - margin
    } else if rect_bottom > view - margin {
        rect_bottom - (view - margin)
    } else {
        0.
    };
    (top + delta).clamp(0., max)
}

/// The page's focus scroll, frame by frame. The bridge's animation eases
/// to the target, one step per 60 Hz frame (whole-pixel scroll tops). A
/// step that moves the virtual range mounts and unmounts rows; their
/// registrations change the navigation snapshot, so on the next frame,
/// right after that frame's step, the bridge runs again for the same
/// focus: keep-visible. The entry inside the safe area: an animation to
/// where the page is, which cancels the running one (the scroll stops
/// there). Outside it (1280 high: the row still under the bottom margin):
/// a new 180 ms animation to the margin's edge, its first step a frame
/// later at the same phase.
fn focus_scroll_plan(
    from: f32,
    target: f32,
    range: impl Fn(f32) -> Option<(usize, usize)>,
    keep_visible: impl Fn(f32) -> f32,
) -> Vec<Leg> {
    let mut legs = vec![Leg {
        start: 0.,
        from,
        to: target,
        cut: None,
    }];
    let mut seen = range(from.round());
    let mut rerun = false;
    for frame in 0..240 {
        let ms = FIRST_STEP_MS + FRAME_MS * frame as f32;
        let leg = legs.last_mut().expect("one leg at least");
        if ms < leg.start {
            continue;
        }
        let (top, over) = leg.at(ms);
        let top = top.round();
        if rerun {
            rerun = false;
            let to = keep_visible(top).round();
            if (to - top).abs() < 0.5 {
                // an animation to the current top: cancelled, still
                leg.cut = Some((ms, top));
                return legs;
            }
            if !over {
                leg.cut = Some((ms, top));
            }
            legs.push(Leg {
                start: ms + FRAME_MS - FIRST_STEP_MS,
                from: top,
                to,
                cut: None,
            });
        }
        let now = range(top);
        if now != seen {
            seen = now;
            rerun = true;
        }
        if over && !rerun && legs.last().is_some_and(|leg| leg.start <= ms) {
            return legs;
        }
    }
    legs
}

pub struct GameAchievementsPage {
    this: WeakEntity<BigPicture>,
    scroll: ScrollHandle,
    /// The focus the virtual-range scroll last saw.
    last_focus: Option<String>,
    data: Option<Data>,
    generation: u64,
    title: Option<String>,
    /// The toolbar's search, status filter and sort, and the collapsed sets.
    search: Option<InputState>,
    status: Status,
    sort: Sort,
    collapsed: BTreeSet<String>,
    /// The revealed achievements, and when the last revealed row's keyframes
    /// started (again when the row is built again).
    revealed: BTreeSet<String>,
    last_revealed: Option<String>,
    reveal_since: Option<Instant>,
    souvenir: Option<souvenir::Open>,
    /// The hero's drift starts when it mounts.
    hero_since: Option<Instant>,
    /// A direction was pressed: the summary's ring is hidden until then.
    has_navigated: bool,
    summary_focused: bool,
    /// The scroll offset the last render saw: the one its layout used.
    layout_offset: f32,
    virt: Virtual,
    /// The bars' width transitions (0.4s ease), by bar.
    bars: HashMap<String, Tween>,
    /// The focus scroll being played (`follow_virtual_range`).
    focus_scroll: Option<FocusScroll>,
}

/// A planned focus scroll: when it started, its legs, and the offset it set
/// last (anything else moving the page ends it).
struct FocusScroll {
    started: Instant,
    legs: Vec<Leg>,
    applied: f32,
}

impl GameAchievementsPage {
    pub(in crate::big_picture) fn achievements_updated(
        &mut self,
        shop: &str,
        object_id: &str,
        list: &[Achievement],
    ) -> bool {
        match self
            .data
            .as_mut()
            .filter(|d| d.route.shop == shop && d.route.object_id == object_id)
        {
            Some(data) => {
                data.achievements = Some(list.to_vec());
                true
            }
            None => false,
        }
    }

    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        GameAchievementsPage {
            this,
            scroll: ScrollHandle::new(),
            last_focus: None,
            data: None,
            generation: 0,
            title: None,
            search: None,
            status: Status::All,
            sort: Sort::MostCommon,
            collapsed: BTreeSet::new(),
            revealed: BTreeSet::new(),
            last_revealed: None,
            reveal_since: None,
            souvenir: None,
            hero_since: None,
            has_navigated: false,
            summary_focused: false,
            layout_offset: 0.,
            virt: Virtual::default(),
            bars: HashMap::new(),
            focus_scroll: None,
        }
    }

    fn load(&mut self, route: Identity, cx: &mut Context<BigPicture>) {
        self.generation += 1;
        let generation = self.generation;
        self.data = Some(Data {
            route: route.clone(),
            generation,
            assets: None,
            achievements: None,
        });
        self.title = None;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        // a new page: its state starts over
        if let Some(search) = &self.search {
            search.set_value("", cx);
        }
        self.status = Status::All;
        self.sort = Sort::MostCommon;
        self.collapsed.clear();
        self.revealed.clear();
        self.last_revealed = None;
        self.reveal_since = None;
        self.souvenir = None;
        self.hero_since = None;
        self.has_navigated = false;
        self.summary_focused = false;
        self.layout_offset = 0.;
        self.virt = Virtual::default();
        self.bars.clear();
        self.focus_scroll = None;
        let (shop, id) = (route.shop.clone(), route.object_id.clone());
        let (db, api) = (crate::app::db(), crate::app::api());
        {
            let (db, api, shop, id) = (db.clone(), api.clone(), shop.clone(), id.clone());
            crate::ui_thread::spawn(
                "bp-achievements-assets",
                move || super::game::assets_record(&db, &api, &shop, &id),
                move |assets, cx| {
                    with_page(cx, generation, |data| data.assets = Some(assets));
                },
            );
        }
        if crate::services::achievements::uses_retro_achievements(&api, &shop) {
            let (db, api, id) = (db.clone(), api.clone(), id.clone());
            crate::ui_thread::spawn(
                "bp-achievements-ra",
                move || {
                    let (details, _) =
                        crate::game::classics_data::fetch(Some(&db), Some(&api), &id, "en");
                    let ra_game_id = details
                        .as_ref()
                        .and_then(|d| d.get("retroAchievementsGameId"))
                        .and_then(serde_json::Value::as_i64);
                    crate::services::achievements::retro_achievements(
                        &api,
                        &db,
                        "launchbox",
                        &id,
                        ra_game_id,
                    )
                },
                move |list, cx| {
                    with_page(cx, generation, |data| data.achievements = Some(list));
                },
            );
        } else {
            let (tx, mut rx) = futures::channel::mpsc::unbounded();
            cx.spawn(async move |this, cx| {
                while let Some(msg) = rx.next().await {
                    if let game_data::Msg::Achievements { list, .. } = msg {
                        let _ = this.update(cx, |root: &mut BigPicture, cx| {
                            if let Some(data) = root
                                .pages
                                .game_achievements
                                .data
                                .as_mut()
                                .filter(|d| d.generation == generation)
                            {
                                data.achievements = Some(list);
                                cx.notify();
                            }
                        });
                    }
                }
            })
            .detach();
            game_data::fetch_achievements(api, db, shop, id, tx);
        }
    }

    /// The search field, made on first use; a change re-renders the page.
    fn search_state(&mut self, cx: &mut Context<BigPicture>) -> &InputState {
        if self.search.is_none() {
            let state = InputState::new(cx);
            cx.subscribe(
                &state.text,
                |_: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                    crate::services::analytics::searched("achievements", state.read(cx).as_str());
                    cx.notify()
                },
            )
            .detach();
            self.search = Some(state);
        }
        self.search.as_ref().expect("made above")
    }

    /// The list's top in the scroller's content and the scroller's height
    /// (as laid out last frame), and its scroll offset now.
    fn scroll_geometry(&self, window: &Window) -> (f32, f32, f32) {
        let offset = -f32::from(self.scroll.offset().y);
        let scroller = self.scroll.bounds();
        let outer = if scroller.size.height > px(0.) {
            f32::from(scroller.size.height)
        } else {
            f32::from(window.viewport_size().height)
        };
        let margin = crate::big_picture::components::fx::bounds(LIST_PROBE)
            // laid out at the offset the last render saw (a script or the
            // wheel may have moved it since)
            .map(|list| {
                f32::from(list.origin.y) - f32::from(scroller.origin.y) + self.layout_offset
            })
            .unwrap_or(0.);
        (margin, outer, offset)
    }

    /// A focus change onto an entry: the page's whole focus scroll, planned
    /// on 60 Hz frames ([`focus_scroll_plan`]) and played by
    /// [`Self::drive_focus_scroll`] instead of the bridge's animation. The
    /// bridge's prefer-center target is computed here the same way (the
    /// entry's centre on the scroller's centre, clamped).
    fn follow_virtual_range(&mut self, list: &[Slot], window: &mut Window) {
        let focus = nav::current_focus_id();
        if focus == self.last_focus {
            return;
        }
        self.last_focus = focus.clone();
        self.focus_scroll = None;
        let Some(id) = focus.filter(|id| id.starts_with("achievement-")) else {
            return;
        };
        let Some(item) = nav::item_bounds(&id) else {
            return;
        };
        let (margin, view, offset) = self.scroll_geometry(window);
        let scroller_top = f32::from(self.scroll.bounds().origin.y);
        let max = f32::from(self.scroll.max_offset().y).max(0.);
        let item_top = f32::from(item.origin.y) - scroller_top + self.layout_offset;
        let item_height = f32::from(item.size.height);
        let target = (item_top + item_height / 2. - view / 2.).clamp(0., max);
        let from = offset.round();
        if (target - from).abs() < 0.5 {
            return;
        }
        let legs = focus_scroll_plan(
            from,
            target,
            |at| visible_range(list, margin, at, view),
            |at| keep_visible(at, item_top, item_height, view, max),
        );
        if crate::big_picture::dev::trace_on("achievements") {
            eprintln!(
                "bp trace achievements plan t={:.1} focus={id} from={from} target={target} \
                 margin={margin} view={view} max={max} item={item_top}+{item_height} legs={legs:?}",
                crate::big_picture::dev::trace_ms(Instant::now()),
            );
        }
        // the bridge started its own animation for this focus: the plan
        // stands for it
        nav::scroll::cancel(SCROLL_ID);
        self.focus_scroll = Some(FocusScroll {
            started: Instant::now(),
            legs,
            applied: from,
        });
    }

    /// Plays the planned focus scroll: the offset for now, before the
    /// virtual range is placed. Anything else that moved the page (the
    /// wheel, a script's `scroll`, another animation) ends it; the
    /// bridge's own re-runs meanwhile (the range changed, keep-visible) are
    /// part of the plan, so their animations are cancelled.
    fn drive_focus_scroll(&mut self, window: &mut Window) {
        let Some(plan) = self.focus_scroll.as_mut() else {
            return;
        };
        let now = -f32::from(self.scroll.offset().y);
        if (now - plan.applied).abs() > 0.5 {
            crate::big_picture::dev::trace("achievements", "plan abandoned at", now);
            self.focus_scroll = None;
            return;
        }
        let ms = plan.started.elapsed().as_secs_f32() * 1000.;
        let (top, done) = plan_at(&plan.legs, ms);
        let top = top.round();
        nav::scroll::cancel(SCROLL_ID);
        self.scroll.set_offset(gpui::point(px(0.), px(-top)));
        crate::big_picture::dev::trace("achievements", "scroll", top);
        if done {
            self.focus_scroll = None;
        } else {
            plan.applied = top;
            window.request_animation_frame();
        }
    }

    /// A bar's width now, easing to `to` (a fraction) over 0.4s when it
    /// changes; a bar seen for the first time stands at its value.
    fn bar_width(&mut self, key: &str, to: f32, window: &mut Window) -> f32 {
        let now = Instant::now();
        let tween = self
            .bars
            .entry(key.to_string())
            .or_insert_with(|| Tween::new(to, 400., crate::theme::ease));
        tween.set(to, now);
        if tween.running(now) {
            window.request_animation_frame();
        }
        tween.value(now)
    }

    fn screen_actions(&self) {
        let mut actions = nav::ScreenActionSet::default();
        if !self.has_navigated {
            for direction in [
                FocusDirection::Up,
                FocusDirection::Down,
                FocusDirection::Left,
                FocusDirection::Right,
            ] {
                let this = self.this.clone();
                let handler = Handler::new(move |window, cx| {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.game_achievements.has_navigated = true;
                        cx.notify();
                    });
                    nav::move_focus(direction, window);
                });
                let slot = match direction {
                    FocusDirection::Up => &mut actions.direction.up,
                    FocusDirection::Down => &mut actions.direction.down,
                    FocusDirection::Left => &mut actions.direction.left,
                    FocusDirection::Right => &mut actions.direction.right,
                };
                *slot = Some(ScreenActionDefinition::Handler(handler));
            }
        }
        // B closes the souvenir first (else the page goes back, as the
        // shell's own back does)
        if self.souvenir.is_some() {
            let this = self.this.clone();
            actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.game_achievements.souvenir = None;
                        cx.notify();
                    });
                },
            )));
        }
        nav::screen_actions("game-achievements-page", actions);
    }

    pub fn render(
        &mut self,
        shop: &str,
        object_id: &str,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let route = Identity::new(shop, object_id);
        if self.data.as_ref().map(|d| &d.route) != Some(&route) {
            self.load(route, cx);
        }
        self.search_state(cx);
        art::begin_frame();
        let view = crate::big_picture::library::with_store(|store| {
            let running = super::game::running_games();
            let running_ids = running.running_game_ids();
            let presentation = store.presentation(shop, object_id, &running_ids);
            let input = GameDetailsInput {
                object_id,
                shop,
                lock_achievement_identity: true,
                download_library: store.download_library(),
                library_generation: store.generation(),
                running_games: &running,
                route_game: None,
                has_retro_achievements_key: false,
            };
            details::derive_with(&input, presentation)
        });
        let data = self.data.as_ref().expect("loaded above");
        let game = view
            .presentation
            .as_ref()
            .map(|p| &p.game)
            .or(view.game.as_ref());
        let preferred = hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets(
            game.map(|g| &*g.0),
            data.assets.as_ref(),
        );
        let title = Some(preferred.assets.title.clone())
            .filter(|t| !t.is_empty())
            .or_else(|| game.map(|g| g.title().to_string()))
            .unwrap_or_default();
        if !title.is_empty() && self.title.as_deref() != Some(title.as_str()) {
            nav::set_history_top_title(&title);
            self.title = Some(title);
        }
        self.screen_actions();

        // loading: "Loading..."
        if data.assets.is_none() {
            art::end_frame(window);
            let loading = nav::elements::in_scroll(SCROLL_ID, || {
                Group::vertical(PAGE_REGION_ID).scope(|| {
                    div()
                        .p(px(24.))
                        .text_color(white(1.))
                        .child("Loading...")
                        .into_any_element()
                })
            });
            return div()
                .relative()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .top(px(-theme::HEADER_HEIGHT))
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .bg(theme::background())
                        .child(loading),
                )
                .into_any_element();
        }

        let achievements = data.achievements.clone().unwrap_or_default();
        let hero_since = *self.hero_since.get_or_insert_with(Instant::now);
        let show_hidden = crate::services::prefs::flag(
            &crate::services::prefs::get(),
            "showHiddenAchievementsDescription",
        );
        let subscribed = crate::services::library_sync::has_active_subscription();
        let search = self
            .search
            .as_ref()
            .map(|s| s.value(cx))
            .unwrap_or_default();
        let revealed = self.revealed.clone();
        let concealed = |a: &Achievement| {
            achievement_list::is_concealed(a, show_hidden)
                && !revealed.contains(achievement_list::key(a))
        };
        let visible = achievement_list::filter_and_sort_with(
            &achievements,
            &search,
            self.status,
            self.sort,
            &concealed,
        );
        let entries = achievement_list::entries(&achievements, &visible, &self.collapsed);
        let entry_ids: Vec<String> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Set { key, .. } => row::set_id(key),
                Entry::Achievement(a) => row::row_id(achievement_list::key(a)),
            })
            .collect();

        // the virtual list: measure what was laid out, then place the range
        self.virt.measure();
        let sizes: Vec<f32> = entries
            .iter()
            .zip(&entry_ids)
            .map(|(entry, id)| {
                self.virt.sizes.get(id).copied().unwrap_or(match entry {
                    Entry::Set { .. } => SET_ESTIMATE,
                    Entry::Achievement(_) => ROW_ESTIMATE,
                })
            })
            .collect();
        let list_slots = slots(&sizes);
        let total = list_slots.last().map(|s| s.start + s.size).unwrap_or(0.);
        self.follow_virtual_range(&list_slots, window);
        self.drive_focus_scroll(window);
        let (margin, outer, offset) = self.scroll_geometry(window);
        let range = visible_range(&list_slots, margin, offset, outer);
        if crate::big_picture::dev::trace_on("achievements")
            && let Some((first, last)) = range
        {
            crate::big_picture::dev::trace("achievements", "range first", first as f32);
            crate::big_picture::dev::trace("achievements", "range last", last as f32);
            crate::big_picture::dev::trace("achievements", "margin", margin);
        }
        self.layout_offset = offset;
        let rendered: Vec<String> = range
            .map(|(first, last)| entry_ids[first..=last].to_vec())
            .unwrap_or_default();
        // a row built again restarts its keyframes (revealed on mount)
        let before: HashSet<&String> = self.virt.rendered.iter().collect();
        if let Some(last) = &self.last_revealed {
            let id = row::row_id(last);
            if rendered.contains(&id) && !before.contains(&id) {
                self.reveal_since = Some(Instant::now());
            }
        }
        if rendered.iter().any(|id| !self.virt.sizes.contains_key(id)) {
            // measured on the next frame
            window.request_animation_frame();
        }
        self.virt.rendered = rendered;

        let unlocked = achievements.iter().filter(|a| a.unlocked).count();
        let summary_fraction = if achievements.is_empty() {
            0.
        } else {
            unlocked as f32 / achievements.len() as f32
        };
        let summary_bar = self.bar_width("summary", summary_fraction, window);
        // the summary scrolls the page to its top when it takes the focus
        let summary_focused = nav::is_focused(SUMMARY_ID);
        if summary_focused && !self.summary_focused {
            nav::scroll::animate(
                SCROLL_ID,
                hydra_bp_nav::auto_scroll::ScrollOffsets { left: 0., top: 0. },
                window,
            );
        }
        self.summary_focused = summary_focused;

        let first_id = entry_ids.first().cloned();
        let language = crate::app::i18n().language().to_string();
        let reveal_t = self.reveal_since.map(|since| {
            let t = (since.elapsed().as_secs_f32() * 1000. / REVEAL_MS).min(1.);
            if t < 1. {
                window.request_animation_frame();
            }
            crate::theme::cubic_bezier(0., 0., 0.58, 1., t)
        });
        // the sets' bars in the range, eased before the entries are built
        let mut set_bars: HashMap<usize, f32> = HashMap::new();
        if let Some((first, last)) = range {
            for (index, entry) in entries.iter().enumerate().take(last + 1).skip(first) {
                if let Entry::Set {
                    key,
                    total,
                    unlocked,
                    ..
                } = entry
                {
                    let fraction = *unlocked as f32 / (*total).max(1) as f32;
                    set_bars.insert(
                        index,
                        self.bar_width(&format!("set-{key}"), fraction, window),
                    );
                }
            }
        }
        let last_revealed = self.last_revealed.clone();
        let page = self.this.clone();
        // the entries are declared inside the list's group (built inside
        // its scope)
        let build_list = |window: &mut Window| -> Vec<AnyElement> {
            let mut list_children: Vec<AnyElement> = Vec::new();
            let Some((first, last)) = range else {
                return list_children;
            };
            for index in first..=last {
                let top = list_slots[index].start;
                let overrides = (index == 0).then(|| {
                    FocusOverrides::new()
                        .with(FocusDirection::Up, FocusOverrideTarget::item(SEARCH_ID))
                });
                match &entries[index] {
                    Entry::Set {
                        key,
                        set,
                        total,
                        unlocked,
                        expanded,
                    } => {
                        let bar = set_bars.get(&index).copied().unwrap_or(0.);
                        let toggle = {
                            let this = page.clone();
                            let key = key.clone();
                            Handler::new(move |_, cx| {
                                let key = key.clone();
                                let _ = this.update(cx, |root, cx| {
                                    let collapsed = &mut root.pages.game_achievements.collapsed;
                                    if !collapsed.remove(&key) {
                                        collapsed.insert(key);
                                    }
                                    cx.notify();
                                });
                            })
                        };
                        list_children.push(
                            row::SetHeader {
                                key,
                                set: *set,
                                expanded: *expanded,
                                unlocked: *unlocked,
                                total: *total,
                                order: index,
                                overrides,
                                spaced: index > 0,
                                top,
                                bar,
                                on_toggle: toggle,
                            }
                            .render(window),
                        );
                    }
                    Entry::Achievement(a) => {
                        let key = achievement_list::key(a).to_string();
                        let is_concealed = concealed(a);
                        let on_reveal = is_concealed.then(|| {
                            let this = page.clone();
                            let key = key.clone();
                            Handler::new(move |_, cx| {
                                let key = key.clone();
                                let _ = this.update(cx, |root, cx| {
                                    let page = &mut root.pages.game_achievements;
                                    page.revealed.insert(key.clone());
                                    page.last_revealed = Some(key);
                                    page.reveal_since = Some(Instant::now());
                                    cx.notify();
                                });
                            })
                        });
                        let has_souvenir =
                            a.unlocked && a.image_url.as_deref().is_some_and(|u| !u.is_empty());
                        let on_souvenir = has_souvenir.then(|| {
                            let this = page.clone();
                            let src = a.image_url.clone().unwrap_or_default();
                            let alt = crate::app::tr_with(
                                "achievement.souvenir_alt",
                                &[("achievement", a.display_name.clone().into())],
                            );
                            Handler::new(move |_, cx| {
                                let (src, alt) = (src.clone(), alt.to_string());
                                let _ = this.update(cx, |root, cx| {
                                    root.pages.game_achievements.souvenir = Some(souvenir::Open {
                                        src,
                                        alt,
                                        since: Instant::now(),
                                    });
                                    cx.notify();
                                });
                            })
                        });
                        let reveal = (last_revealed.as_deref() == Some(key.as_str()))
                            .then_some(reveal_t)
                            .flatten();
                        list_children.push(
                            row::Row {
                                achievement: a,
                                concealed: is_concealed,
                                reveal,
                                show_points: subscribed,
                                order: index,
                                overrides,
                                top,
                                language: &language,
                                on_reveal,
                                on_souvenir,
                            }
                            .render(window),
                        );
                    }
                }
            }
            list_children
        };

        let this = self.this.clone();
        let status = self.status;
        let sort = self.sort;
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(PAGE_REGION_ID).scope(|| {
                let hero = hero(&preferred.hero_src, &preferred.logo_src, hero_since, window);
                let summary = summary(
                    unlocked,
                    achievements.len(),
                    summary_bar,
                    self.has_navigated,
                );
                let toolbar = toolbar(
                    &achievements,
                    self.search.as_ref().expect("made above"),
                    status,
                    sort,
                    first_id.as_deref(),
                    subscribed,
                    &this,
                    window,
                );
                let list = Group::vertical(LIST_REGION_ID).scope(|| {
                    if entries.is_empty() {
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(nav::elements::region_probe(LIST_REGION_ID))
                            .child(row::empty())
                            .into_any_element()
                    } else {
                        div()
                            .relative()
                            .w_full()
                            .h(px(total))
                            .child(nav::elements::region_probe(LIST_REGION_ID))
                            .child(crate::big_picture::components::fx::probe(LIST_PROBE))
                            .children(build_list(window))
                            .into_any_element()
                    }
                });
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .pt(px(24.))
                    .px(px(96.))
                    .pb(px(64.))
                    .child(summary)
                    .child(toolbar)
                    .child(div().flex().flex_col().gap(px(4.)).child(list));
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .child(hero)
                    .child(body)
                    .into_any_element()
            })
        });
        let viewer = self.souvenir.as_ref().map(|open| {
            let this = self.this.clone();
            souvenir::render(
                open,
                Handler::new(move |_, cx| {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.game_achievements.souvenir = None;
                        cx.notify();
                    });
                }),
                window,
            )
        });
        art::end_frame(window);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("game-achievements-scroll")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    // the page's background inside the scroller's layer
                                    .child(
                                        div().min_h_full().bg(theme::background()).child(content),
                                    ),
                            ),
                    ),
            )
            .children(viewer)
            .into_any_element()
    }
}

fn with_page(cx: &mut gpui::App, generation: u64, f: impl FnOnce(&mut Data)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            if let Some(data) = root
                .pages
                .game_achievements
                .data
                .as_mut()
                .filter(|d| d.generation == generation)
            {
                f(data);
                cx.notify();
            }
        });
    }
}

/// The hero: the art (cover) drifting, the overlay gradient, the logo at
/// the bottom left.
fn hero(hero_src: &str, logo_src: &str, since: Instant, window: &mut Window) -> AnyElement {
    let scale = window.scale_factor();
    let width = (f32::from(window.viewport_size().width) - 88.).max(1.);
    let (w, h) = (
        (width * scale).round() as u32,
        (HERO_HEIGHT * scale).round() as u32,
    );
    let bg = (!hero_src.is_empty()).then(|| {
        art::picture(
            &format!("bp-ach-hero:{w}x{h}:{hero_src}"),
            hero_src,
            move |image| Made::from(art::cover_fill(&image, w, h)),
        )
    });
    let logo = (!logo_src.is_empty()).then(|| {
        let lw = (337. * scale).round() as u32;
        art::picture(
            &format!("bp-game-logo:{lw}:{logo_src}"),
            logo_src,
            // the same picture as the game page's hero logo (one key)
            move |image| Made::from(art::contain_fit_trilinear(&image, lw, lw * 20)),
        )
    });
    // the drift: scale 1 -> 1.08, x / y 0 -> -8, 20s ease-in-out, mirrored
    let progress = move || {
        if crate::big_picture::dev::frozen() {
            return 0.;
        }
        let t = since.elapsed().as_secs_f32() * 1000. / DRIFT_MS;
        let cycle = t.floor();
        let frac = t - cycle;
        let progress = if cycle as i64 % 2 == 0 {
            frac
        } else {
            1. - frac
        };
        crate::big_picture::motion::ease_in_out(progress)
    };
    let fill = |image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
    };
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .children(bg.and_then(|a| a.image()).map(|image| {
            let motion = move || {
                let v = progress();
                gpui::ImagePlacement {
                    transform: ElementTransform::translate(px(-8. * v), px(-8. * v))
                        .then_scale(1. + 0.08 * v),
                    ..Default::default()
                }
            };
            drifting(image, motion, window)
        }))
        .children(overlay_gradient(h).image().map(fill))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_end()
                .pt(px(theme::HEADER_HEIGHT + 48.))
                .px(px(96.))
                .pb(px(48.))
                .children(logo.and_then(|l| l.ready()).map(|(image, (lw, lh))| {
                    img(ImageSource::Render(image))
                        .flex_none()
                        .w(px(lw as f32 / scale))
                        .h(px(lh as f32 / scale))
                        .object_fit(ObjectFit::Fill)
                })),
        )
        .into_any_element()
}

fn user_details() -> (Option<String>, Option<String>) {
    let details = crate::app::user_details().filter(serde_json::Value::is_object);
    let text = |key: &str| {
        details
            .as_ref()
            .and_then(|d| d.get(key))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    (
        text("displayName"),
        text("profileImageUrl").filter(|u| !u.is_empty()),
    )
}

/// A 6px progress bar (fully rounded), its fill `fraction` wide.
fn bar(width: Option<f32>, fraction: f32) -> gpui::Div {
    div()
        .relative()
        .h(px(6.))
        .rounded(px(300.))
        .bg(white(0.12))
        .map(|d| match width {
            Some(w) => d.w(px(w)).flex_none().overflow_hidden(),
            None => d.w_full(),
        })
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(gpui::relative(fraction.clamp(0., 1.)))
                .rounded(px(300.))
                .bg(theme::text()),
        )
}

/// The user summary: avatar, name, the unlocked count and the progress.
/// The page focuses it when it opens; its ring stays hidden until a
/// direction is pressed.
fn summary(unlocked: usize, total: usize, bar_width: f32, has_navigated: bool) -> AnyElement {
    let (name, avatar) = user_details();
    let picture = avatar.map(|src| {
        art::picture(&format!("bp-ach-avatar:78:{src}"), &src, move |image| {
            Made::from(art::cover_fill(&image, 78, 78))
        })
    });
    let percentage = if total > 0 {
        unlocked as f64 / total as f64 * 100.
    } else {
        0.
    };
    let focus_visible = nav::is_focus_visible(SUMMARY_ID) && has_navigated;
    FocusItem::new(SUMMARY_ID)
        .steal_focus_on_appear(true)
        .suppress_auto_scroll(true)
        .actions(nav::ItemActions {
            primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Off,
            ..Default::default()
        })
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, FocusOverrideTarget::Block)
                .with(FocusDirection::Down, FocusOverrideTarget::item(SEARCH_ID)),
        )
        .wrap(
            div()
                .id(SUMMARY_ID)
                .relative()
                .flex()
                .items_center()
                .gap(px(16.))
                .p(px(16.))
                .rounded(px(12.))
                .bg(theme::secondary())
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(80.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(white(0.1))
                        .bg(theme::background())
                        .overflow_hidden()
                        .map(|d| match picture.as_ref().and_then(|p| p.image()) {
                            Some(image) => d.child(
                                img(ImageSource::Render(image))
                                    .size_full()
                                    .rounded(px(7.))
                                    .object_fit(ObjectFit::Fill),
                            ),
                            None if picture.is_none() => {
                                d.child(icon("user", 32., theme::text_secondary()))
                            }
                            None => d,
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(px(8.))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .justify_between()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(16.))
                                                .line_height(px(19.2))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme::text())
                                                .child(name.unwrap_or_else(|| "Anonymous".into())),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .h(px(20.))
                                                .text_size(px(16.))
                                                .line_height(px(19.2))
                                                .text_color(theme::text_secondary())
                                                .child(icon("trophy", 20., theme::text_secondary()))
                                                .child(format!("{unlocked} / {total}")),
                                        ),
                                )
                                .child(
                                    tight_line(16., 16.)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::text())
                                        .whitespace_nowrap()
                                        .child(achievement_list::format_progress_percentage(
                                            percentage,
                                        )),
                                ),
                        )
                        .child(bar(None, bar_width)),
                )
                .when(focus_visible, |d| d.child(outline(2., 4., 12., white(1.)))),
        )
        .into_any_element()
}

/// A toolbar dropdown select (the shell's): its label hidden, a leading
/// icon, as wide as its trigger's content.
#[allow(clippy::too_many_arguments)]
fn select(
    id: &'static str,
    icon_name: &'static str,
    value: &str,
    options: Vec<DropdownOption>,
    overrides: FocusOverrides,
    on_change: impl Fn(&str, &WeakEntity<BigPicture>, &mut gpui::App) + 'static,
    this: &WeakEntity<BigPicture>,
    window: &mut Window,
) -> AnyElement {
    let this = this.clone();
    div()
        .flex_none()
        .child(
            DropdownSelect::new(id, value, options, move |value, _, cx| {
                on_change(value, &this, cx)
            })
            .hide_label(true)
            .content_width(true)
            .leading_icon(icon_name, 22.)
            .navigation_overrides(overrides)
            .render(window),
        )
        .into_any_element()
}

/// The toolbar.
#[allow(clippy::too_many_arguments)]
fn toolbar(
    list: &[Achievement],
    search: &InputState,
    status: Status,
    sort: Sort,
    first_entry: Option<&str>,
    subscribed: bool,
    this: &WeakEntity<BigPicture>,
    window: &mut Window,
) -> AnyElement {
    let (all, unlocked, locked) = achievement_list::status_counts(list);
    let earned: i64 = list
        .iter()
        .filter(|a| a.unlocked)
        .filter_map(|a| a.points)
        .sum();
    let total: i64 = list.iter().filter_map(|a| a.points).sum();
    let number = |v: i64| crate::app::i18n().format_number(v as f64);
    let item = FocusOverrideTarget::item;
    let up = item(SUMMARY_ID);
    let down = match first_entry {
        Some(id) => item(id),
        None => FocusOverrideTarget::Block,
    };
    let overrides = |left: FocusOverrideTarget, right: FocusOverrideTarget| {
        FocusOverrides::new()
            .with(FocusDirection::Left, left)
            .with(FocusDirection::Right, right)
            .with(FocusDirection::Up, up.clone())
            .with(FocusDirection::Down, down.clone())
    };
    Group::horizontal(TOOLBAR_REGION_ID).scope(|| {
        let field = Input {
            state: search,
            focus_id: SEARCH_ID,
            placeholder: crate::app::tr("achievement.search_achievements").into(),
            icon_left: Some("magnifying-glass"),
            navigation_overrides: Some(overrides(FocusOverrideTarget::Block, item(STATUS_ID))),
            collapsed: false,
        }
        .render(window);
        let status_select = select(
            STATUS_ID,
            match status {
                Status::All => "trophy",
                Status::Unlocked => "lock-open",
                Status::Locked => "lock",
            },
            status.as_str(),
            [
                (Status::All, all),
                (Status::Unlocked, unlocked),
                (Status::Locked, locked),
            ]
            .into_iter()
            .map(|(s, count)| {
                DropdownOption::new(
                    s.as_str(),
                    crate::app::tr_with(
                        &format!("achievement.filter_{}", s.as_str()),
                        &[("count", count.to_string().into())],
                    ),
                )
            })
            .collect(),
            overrides(item(SEARCH_ID), item(SORT_ID)),
            |value, this, cx| {
                if let Some(status) = Status::ALL.into_iter().find(|s| s.as_str() == value) {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.game_achievements.status = status;
                        cx.notify();
                    });
                }
            },
            this,
            window,
        );
        let sort_select = select(
            SORT_ID,
            match sort {
                Sort::MostCommon => "sort-descending",
                Sort::MostRare => "sort-ascending",
                Sort::RecentlyUnlocked => "clock",
            },
            sort.as_str(),
            Sort::ALL
                .into_iter()
                .map(|s| {
                    DropdownOption::new(
                        s.as_str(),
                        crate::app::tr(&format!("achievement.sort_{}", s.as_str())),
                    )
                })
                .collect(),
            overrides(item(STATUS_ID), FocusOverrideTarget::Block),
            |value, this, cx| {
                if let Some(sort) = Sort::ALL.into_iter().find(|s| s.as_str() == value) {
                    let _ = this.update(cx, |root, cx| {
                        root.pages.game_achievements.sort = sort;
                        cx.notify();
                    });
                }
            },
            this,
            window,
        );
        // the controls are 16px apart
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(nav::elements::region_probe(TOOLBAR_REGION_ID))
            .child(div().w(px(480.)).max_w_full().child(field))
            .child(status_select)
            .child(sort_select)
            .child(
                // pushed right; 16px / 600, the label 400 secondary
                div()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .whitespace_nowrap()
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(theme::text_secondary())
                            .child(exact(&crate::app::tr("achievement.earned_points"))),
                    )
                    .child(icon("medal-fill", 18., theme::text()))
                    .child(if subscribed {
                        div()
                            .child(format!("{} / {}", number(earned), number(total)))
                            .into_any_element()
                    } else {
                        div()
                            .text_color(theme::alert())
                            .child("??? / ???")
                            .into_any_element()
                    }),
            )
            .into_any_element()
    })
}
