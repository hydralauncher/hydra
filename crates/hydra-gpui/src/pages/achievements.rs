//! pages/achievements: a game's achievements with the banner (hero, logo,
//! summaries), the sticky toolbar (search, status, sort, earned points),
//! achievement sets with collapsible headers, rows with click-to-reveal,
//! souvenir thumbnails and their lightbox, hardcore badges, and another
//! user's achievements (`?userId=`).
//!
//! The comparison with another user is achievements_compare.rs.
//!
//! A LaunchBox game's list comes from RetroAchievements when a Web API key
//! is saved; without one the toolbar shows the RetroAchievements connect
//! banner (components/ra_connect.rs).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Pixels, Render, RenderImage, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Transformation, Window, canvas, div, img,
    linear_color_stop, linear_gradient, millis, prelude::*, px, radians, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::achievement_compare::Compared;
use hydra_core::achievement_list::{self, Entry, Sort, Status};
use hydra_core::achievements::Achievement;
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::dropdown::{self, Align, Item};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::title_tip::title as native_title;
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::theme::{self, Tween, black, ease, hex, white};
use crate::ui_thread;

#[path = "achievements_compare.rs"]
mod compare;

const BRAND_TEAL: u32 = 0x16b195;

/// .achievements__toolbar on one row: 16px padding, the 40px field, the border.
const TOOLBAR_HEIGHT: f32 = 40. + 32. + 1.;

const LIST_PAD: f32 = 16.;
const GAP: f32 = 8.;
const SET_LEAD: f32 = 8.;
const OVERSCAN: usize = 6;
const EMPTY_STATE_HEIGHT: f32 = 96. + 19.;
const ESTIMATED_ROW: f32 = 90.;
const ESTIMATED_SET: f32 = 40.;
const ESTIMATED_COMPARE_ROW: f32 = 90.;
const ESTIMATED_COMPARE_ROW_NARROW: f32 = 150.;
const ESTIMATED_COMPARE_SET: f32 = 40.;
const ESTIMATED_COMPARE_SET_NARROW: f32 = 72.;

#[derive(Clone, PartialEq)]
struct DerivedKey {
    list_rev: u64,
    search_text: String,
    status: Status,
    sort: Sort,
    filter: hydra_core::achievement_compare::Filter,
    comparing: bool,
    show_hidden: bool,
    revealed_rev: u64,
    collapsed_rev: u64,
}

struct Derived {
    key: DerivedKey,
    viewer: Vec<bool>,
    groups: Option<Vec<achievement_list::SetGroup>>,
    sets: Option<Vec<achievement_list::VisibleSet>>,
    entries: Vec<Entry>,
    counts: (usize, usize, usize),
    compare_counts: [usize; 5],
    points: String,
    own_unlocked: i64,
    own_total: i64,
}

#[derive(Clone, Copy)]
struct Slot {
    start: f32,
    size: f32,
}

fn set_id(key: &str) -> String {
    format!("#set-{key}")
}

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

pub struct AchievementsPage {
    generation: u64,
    shop: String,
    object_id: String,
    title: SharedString,
    achievements: Vec<Achievement>,
    own_loaded: bool,
    /// another user's page, and their list
    user_id: Option<String>,
    compared: Option<Compared>,
    target: Vec<Achievement>,
    /// comparing with the other user, and the comparison filter
    comparing: bool,
    filter: hydra_core::achievement_compare::Filter,
    filter_anchor: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// the toolbar's width (the compare grid's columns follow it)
    list_width: Rc<std::cell::Cell<f32>>,
    /// the own toolbar's height as laid out (it wraps when narrow)
    toolbar_height: Rc<std::cell::Cell<f32>>,
    /// the game details' `retroAchievementsGameId` (LaunchBox games)
    ra_game_id: Option<i64>,
    other_avatar: Option<Arc<RenderImage>>,
    hero: Option<Arc<RenderImage>>,
    logo: Option<Arc<RenderImage>>,
    has_logo: bool,
    search: Entity<EditableTextState>,
    search_text: String,
    status: Status,
    sort: Sort,
    revealed: HashSet<String>,
    last_revealed: Option<(String, Instant)>,
    collapsed: HashSet<String>,
    list_rev: u64,
    revealed_rev: u64,
    collapsed_rev: u64,
    derived: Option<Rc<Derived>>,
    heights: Rc<RefCell<HashMap<String, f32>>>,
    heights_width: f32,
    heights_comparing: bool,
    anchor: Option<(DerivedKey, usize, f32)>,
    content_synced: f32,
    chevrons: HashMap<String, Tween>,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    scroll: ScrollArea,
    status_anchor: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    sort_anchor: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// the souvenir lightbox (upscaled)
    souvenir: Option<(SharedString, Option<Arc<RenderImage>>, Tween)>,
    /// The lightbox's close button under the pointer (0.2s).
    souvenir_close: Tween,
    /// The hero logo under the pointer: 1.05x (0.2s).
    logo_hover: Tween,
    /// The lightbox takes the keys (Escape) when it opens.
    souvenir_focus: gpui::FocusHandle,
    souvenir_focus_pending: bool,
    _sub: gpui::Subscription,
}

impl gpui::EventEmitter<NavEvent> for AchievementsPage {}

/// The unlocked share as a percentage; "0%" when there are none.
fn percent(unlocked: i64, total: i64) -> String {
    if total > 0 {
        crate::pages::downloads::format_progress(unlocked as f64 / total as f64, 2)
    } else {
        "0%".into()
    }
}

/// The icon, or `gray:<icon>` (decoded gray) when locked: the icon in
/// grayscale, never Steam's `icongray` (some games' gray icons are tinted,
/// e.g. GTA V's green ones).
fn icon_url(a: &Achievement, unlocked: bool) -> String {
    if unlocked {
        a.icon.clone()
    } else if a.icon.is_empty() {
        String::new()
    } else {
        format!("gray:{}", a.icon)
    }
}

/// The souvenir, only on unlocked rows.
fn souvenir_url(a: &Achievement) -> Option<String> {
    a.image_url.clone().filter(|u| a.unlocked && !u.is_empty())
}

fn set_name(set: &Option<hydra_core::achievements::AchievementSet>) -> SharedString {
    match set {
        None => tr("achievement.achievement_set_other"),
        Some(set) => set
            .name
            .clone()
            .map(SharedString::from)
            .unwrap_or_else(|| tr("achievement.achievement_set_base_game")),
    }
}

impl AchievementsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = text_state(cx);
        let sub = cx.subscribe(
            &search,
            |page: &mut AchievementsPage, state, _: &TextChanged, cx| {
                page.search_text = state.read(cx).as_str().to_string();
                crate::services::analytics::searched("achievements", &page.search_text);
                cx.notify();
            },
        );
        if let Some(updates) = crate::services::achievements::updates(cx) {
            cx.observe(&updates, |page: &mut AchievementsPage, updates, cx| {
                if let Some((shop, id, list)) = updates.read(cx).last.as_ref()
                    && *shop == page.shop
                    && *id == page.object_id
                {
                    page.achievements = list.clone();
                    page.list_rev += 1;
                    cx.notify();
                }
            })
            .detach();
        }
        cx.observe(&app::session(cx), |_, _, cx| cx.notify())
            .detach();
        AchievementsPage {
            generation: 0,
            shop: String::new(),
            object_id: String::new(),
            title: SharedString::default(),
            achievements: Vec::new(),
            own_loaded: false,
            user_id: None,
            compared: None,
            target: Vec::new(),
            comparing: false,
            filter: hydra_core::achievement_compare::Filter::All,
            filter_anchor: Default::default(),
            list_width: Rc::new(std::cell::Cell::new(932.0)),
            toolbar_height: Rc::new(std::cell::Cell::new(TOOLBAR_HEIGHT)),
            ra_game_id: None,
            other_avatar: None,
            hero: None,
            logo: None,
            has_logo: false,
            search,
            search_text: String::new(),
            status: Status::All,
            sort: Sort::parse("most_common"),
            revealed: HashSet::new(),
            last_revealed: None,
            collapsed: HashSet::new(),
            list_rev: 0,
            revealed_rev: 0,
            collapsed_rev: 0,
            derived: None,
            heights: Rc::new(RefCell::new(HashMap::new())),
            heights_width: 0.0,
            heights_comparing: false,
            anchor: None,
            content_synced: 0.0,
            chevrons: HashMap::new(),
            icons: HashMap::new(),
            scroll: ScrollArea::new(),
            status_anchor: Default::default(),
            sort_anchor: Default::default(),
            souvenir: None,
            souvenir_close: Tween::new(0.0, 200.0, ease),
            logo_hover: Tween::new(0.0, 200.0, ease),
            souvenir_focus: cx.focus_handle(),
            souvenir_focus_pending: false,
            _sub: sub,
        }
    }

    /// The /achievements route (title, shop, objectId, userId).
    pub fn open(
        &mut self,
        shop: &str,
        object_id: &str,
        title: &str,
        user_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let me = app::session(cx).read(cx).user_id.to_string();
        let other = user_id
            .filter(|id| !id.is_empty() && *id != me)
            .map(str::to_string);
        self.generation += 1;
        let generation = self.generation;
        if self.shop != shop || self.object_id != object_id {
            self.icons.clear();
        }
        self.shop = shop.to_string();
        self.object_id = object_id.to_string();
        self.title = title.to_string().into();
        self.achievements.clear();
        self.list_rev += 1;
        self.own_loaded = false;
        self.user_id = other.clone();
        self.compared = None;
        self.comparing = false;
        self.filter = hydra_core::achievement_compare::Filter::All;
        self.target.clear();
        self.list_rev += 1;
        self.other_avatar = None;
        self.hero = None;
        self.logo = None;
        self.has_logo = false;
        self.ra_game_id = None;
        self.search_text.clear();
        let search = self.search.clone();
        search.update(cx, |t, cx| t.emplace("", cx));
        self.status = Status::All;
        self.sort = Sort::parse("most_common");
        self.revealed.clear();
        self.revealed_rev += 1;
        self.last_revealed = None;
        self.collapsed.clear();
        self.collapsed_rev += 1;
        self.souvenir = None;
        self.scroll.reset();
        self.load_artwork(generation, cx);
        crate::services::achievements::viewing("achievements", shop, object_id);
        let (api, db) = (app::api(), app::db());
        let weak = cx.entity().downgrade();
        {
            let (api, db) = (api.clone(), db.clone());
            let (shop, object_id) = (shop.to_string(), object_id.to_string());
            let language = app::i18n().language().to_string();
            let retro_achievements =
                crate::services::achievements::uses_retro_achievements(&api, &shop);
            ui_thread::spawn(
                "achievements-page",
                move || {
                    // a classic's shop details first (the banner, and the
                    // RetroAchievements game id), like the context
                    let ra_game_id = (shop == "launchbox")
                        .then(|| {
                            crate::game::launchbox_ra_game_id(&db, &api, &object_id, &language)
                        })
                        .flatten();
                    let list = if retro_achievements {
                        Ok(crate::services::achievements::retro_achievements(
                            &api, &db, &shop, &object_id, ra_game_id,
                        ))
                    } else {
                        crate::services::achievements::sync_and_get(&api, &db, &shop, &object_id)
                    };
                    (ra_game_id, list)
                },
                move |(ra_game_id, result), cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        page.ra_game_id = ra_game_id;
                        match result {
                            Ok(list) => {
                                page.achievements = list;
                                page.list_rev += 1;
                            }
                            Err(error) => log::error!(target: "renderer", "achievements: {error}"),
                        }
                        page.own_loaded = true;
                        cx.notify();
                    });
                },
            );
        }
        // the other user's unlocks, for the comparison
        if let Some(user_id) = other {
            let (shop, object_id) = (shop.to_string(), object_id.to_string());
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "achievements-compare",
                move || {
                    // HYDRA_DEV_COMPARE_MOCK=1: a made-up comparison (no request)
                    if std::env::var_os("HYDRA_DEV_COMPARE_MOCK").is_some() {
                        return Ok(compare::mock());
                    }
                    crate::services::achievements::first_sync(&shop, &object_id);
                    hydra_core::achievement_compare::compared(
                        &api,
                        &db,
                        hydra_core::achievement_store::memory(),
                        &shop,
                        &object_id,
                        &user_id,
                    )
                },
                move |result, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.generation != generation {
                            return;
                        }
                        match result {
                            Ok(compared) => {
                                if let Some(url) = compared.target_picture.clone() {
                                    let weak = cx.entity().downgrade();
                                    crate::images::load_square(url, 64, cx, move |image, cx| {
                                        let _ = weak.update(cx, |page, cx| {
                                            if page.generation == generation {
                                                page.other_avatar = Some(image);
                                                cx.notify();
                                            }
                                        });
                                    });
                                }
                                page.target = compared.target_achievements();
                                page.compared = Some(compared);
                                page.list_rev += 1;
                            }
                            Err(error) => {
                                log::error!(target: "renderer", "achievements: compare: {error}")
                            }
                        }
                        cx.notify();
                    });
                },
            );
        }
        cx.notify();
    }

    /// The hero and logo images: the custom artwork, else the shop assets.
    fn load_artwork(&mut self, generation: u64, cx: &mut Context<Self>) {
        let db = app::db();
        let key = hydra_db::keys::game(&self.shop, &self.object_id);
        let game: Option<Value> = db.get_in(hydra_db::keys::GAMES, &key);
        let stored: Option<Value> = db.get_in(hydra_db::keys::GAME_SHOP_ASSETS, &key);
        let field = |v: &Option<Value>, k: &str| {
            v.as_ref()
                .and_then(|v| v.get(k))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let hero = field(&game, "customHeroImageUrl").or(field(&stored, "libraryHeroImageUrl"));
        let logo = field(&game, "customLogoImageUrl").or(field(&stored, "logoImageUrl"));
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "achievements-artwork",
            move || {
                let (mut hero, mut logo) = (hero, logo);
                if hero.is_none() || logo.is_none() {
                    let api = hydra_core::config::api_url();
                    if let Some(assets) = hydra_store::steam::hydra_assets(
                        &hydra_store::http_client(),
                        &api,
                        &shop,
                        &object_id,
                    ) {
                        hero = hero.or(assets.hero);
                        logo = logo.or(assets.logo);
                    }
                }
                (hero, logo)
            },
            move |(hero, logo), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    page.has_logo = logo.is_some();
                    let scale = app::scale();
                    if let Some(url) = hero {
                        let weak = cx.entity().downgrade();
                        crate::images::load_max_width(
                            url,
                            (1200.0 * scale).ceil() as u32,
                            move |image, cx| {
                                let _ = weak.update(cx, |page, cx| {
                                    if page.generation == generation {
                                        page.hero = Some(image);
                                        cx.notify();
                                    }
                                });
                            },
                        );
                    }
                    if let Some(url) = logo {
                        let weak = cx.entity().downgrade();
                        crate::images::load_max_width(
                            url,
                            (200.0 * scale).ceil() as u32,
                            move |image, cx| {
                                let _ = weak.update(cx, |page, cx| {
                                    if page.generation == generation {
                                        page.logo = Some(image);
                                        cx.notify();
                                    }
                                });
                            },
                        );
                    }
                    cx.notify();
                });
            },
        );
    }

    fn list(&self) -> &[Achievement] {
        if self.user_id.is_some() {
            &self.target
        } else {
            &self.achievements
        }
    }

    fn derived(&mut self, show_hidden: bool) -> Rc<Derived> {
        let key = DerivedKey {
            list_rev: self.list_rev,
            search_text: self.search_text.clone(),
            status: self.status,
            sort: self.sort,
            filter: self.filter,
            comparing: self.comparing(),
            show_hidden,
            revealed_rev: self.revealed_rev,
            collapsed_rev: self.collapsed_rev,
        };
        if let Some(derived) = &self.derived
            && derived.key == key
        {
            return derived.clone();
        }
        let derived = Rc::new(self.compute_derived(key));
        self.derived = Some(derived.clone());
        derived
    }

    fn compute_derived(&self, key: DerivedKey) -> Derived {
        let list = self.list();
        let show_hidden = key.show_hidden;
        let comparing = key.comparing;
        let filter = key.filter;
        let viewer: Vec<bool> = list.iter().map(|a| self.viewer_unlocked(a)).collect();
        let concealed = |a: &Achievement| {
            achievement_list::is_concealed(
                &Achievement {
                    unlocked: self.viewer_unlocked(a),
                    hidden: a.hidden,
                    ..Achievement::default()
                },
                show_hidden,
            ) && !self.revealed.contains(achievement_list::key(a))
        };
        let status = if comparing { Status::All } else { key.status };
        let visible: Vec<usize> =
            if !comparing || filter == hydra_core::achievement_compare::Filter::All {
                achievement_list::filter_and_sort(
                    list,
                    &key.search_text,
                    status,
                    key.sort,
                    concealed,
                    achievement_list::SearchNormalization::CharMap,
                )
            } else {
                let candidate_index: Vec<usize> = (0..list.len())
                    .filter(|&i| filter.matches(viewer[i], list[i].unlocked))
                    .collect();
                let candidates: Vec<Achievement> =
                    candidate_index.iter().map(|&i| list[i].clone()).collect();
                achievement_list::filter_and_sort(
                    &candidates,
                    &key.search_text,
                    status,
                    key.sort,
                    concealed,
                    achievement_list::SearchNormalization::CharMap,
                )
                .into_iter()
                .map(|i| candidate_index[i])
                .collect()
            };
        let compare_counts = {
            use hydra_core::achievement_compare::Filter;
            let count = |f: Filter| {
                (0..list.len())
                    .filter(|&i| f.matches(viewer[i], list[i].unlocked))
                    .count()
            };
            [
                list.len(),
                count(Filter::Both),
                count(Filter::Neither),
                count(Filter::Owner),
                count(Filter::Target),
            ]
        };
        let groups = achievement_list::group_by_set(list);
        let sets = groups
            .as_ref()
            .map(|g| achievement_list::visible_sets(g, &visible, list, |a| a.unlocked));
        let entries = achievement_list::list_entries(sets.as_deref(), &visible, &self.collapsed);
        let counts = achievement_list::status_counts(list);
        let earned: i64 = list
            .iter()
            .filter(|a| a.unlocked)
            .filter_map(|a| a.points)
            .sum();
        let total_points: i64 = list.iter().filter_map(|a| a.points).sum();
        let points = match (&self.compared, self.user_id.is_some()) {
            (Some(c), true) => format!("{} / {}", c.target.points.unwrap_or(0), c.points_total),
            _ => format!("{earned} / {total_points}"),
        };
        Derived {
            key,
            viewer,
            groups,
            sets,
            entries,
            counts,
            compare_counts,
            points,
            own_unlocked: self.achievements.iter().filter(|a| a.unlocked).count() as i64,
            own_total: self.achievements.len() as i64,
        }
    }

    /// An icon or souvenir (gray when the key starts with `gray:`).
    fn image(&mut self, key: &str, width: f32, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if key.is_empty() {
            return None;
        }
        if let Some(image) = self.icons.get(key) {
            return image.clone();
        }
        self.icons.insert(key.to_string(), None);
        let weak = cx.entity().downgrade();
        let k = key.to_string();
        let done = move |image: Arc<RenderImage>, cx: &mut gpui::App| {
            let _ = weak.update(cx, |page, cx| {
                if let Some(icon) = page.icons.get_mut(&k) {
                    *icon = Some(image);
                    cx.notify();
                }
            });
        };
        match key.strip_prefix("gray:") {
            Some(url) => crate::images::load_square_grayscale(url.to_string(), width as u32, done),
            None => crate::images::load_max_width(
                key.to_string(),
                (width * app::scale()).ceil() as u32,
                done,
            ),
        }
        None
    }

    fn open_souvenir(
        &mut self,
        url: String,
        title: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let alt = tr_with(
            "achievement.souvenir_alt",
            &[("achievement", title.as_str().into())],
        );
        // image-appear: 0.3s cubic-bezier(0.34, 1.56, 0.64, 1)
        let mut appear = Tween::new(0.0, 300.0, |t| {
            theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t)
        });
        appear.set(1.0, Instant::now());
        self.souvenir = Some((alt, None, appear));
        self.souvenir_focus_pending = true;
        // 88% of the window, in physical pixels
        let width = f32::from(window.viewport_size().width) * app::scale() * 0.88;
        let weak = cx.entity().downgrade();
        let generation = self.generation;
        crate::images::load_max_width(url, width.ceil() as u32, move |image, cx| {
            let _ = weak.update(cx, |page, cx| {
                if page.generation == generation
                    && let Some(s) = page.souvenir.as_mut()
                {
                    s.1 = Some(image);
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    fn close_souvenir(&mut self, cx: &mut Context<Self>) {
        self.souvenir = None;
        self.souvenir_close.jump(0.0);
        cx.notify();
    }

    fn summary(
        &self,
        avatar: Option<Arc<RenderImage>>,
        name: SharedString,
        unlocked: i64,
        total: i64,
    ) -> AnyElement {
        let completed = total > 0 && unlocked >= total;
        let fraction = if total > 0 {
            (unlocked as f32 / total as f32).min(1.0)
        } else {
            0.0
        };
        use crate::custom_theme::{apply, slot};
        // div.achievements-content__user-summary
        div()
            .h(px(80.))
            .px(px(16.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(16.))
            .map(|d| {
                apply::boxed(
                    apply::surface(d, slot::ACHIEVEMENTS_USER_SUMMARY, 0.),
                    slot::ACHIEVEMENTS_USER_SUMMARY,
                    apply::BoxProps::INNER_HEIGHT,
                )
            })
            .child(
                // div.achievements-content__profile-avatar
                div()
                    .size(px(64.))
                    .flex_none()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| {
                        apply::boxed(
                            apply::surface(d, slot::ACHIEVEMENTS_PROFILE_AVATAR, 4.),
                            slot::ACHIEVEMENTS_PROFILE_AVATAR,
                            apply::BoxProps::SIZE,
                        )
                    })
                    .map(|d| match avatar {
                        Some(image) => d.child(img(image).rounded(px(4.)).size_full()),
                        None => d.child(
                            svg()
                                .path(icon("person"))
                                .size(px(24.))
                                .text_color(hex(theme::MUTED)),
                        ),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(8.))
                    // div.achievements-content__user-summary__container
                    .map(|d| {
                        apply::boxed(
                            apply::surface(d, slot::ACHIEVEMENTS_USER_SUMMARY_CONTAINER, 0.),
                            slot::ACHIEVEMENTS_USER_SUMMARY_CONTAINER,
                            apply::BoxProps::INNER,
                        )
                    })
                    .child(
                        // h1
                        div()
                            .h(px(24.))
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .map(|d| apply::text(d, slot::ACHIEVEMENTS_USER_NAME))
                            .child(name),
                    )
                    .child(
                        div()
                            .h(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(!completed, |d| {
                                d.child(
                                    svg().path(icon("trophy-13")).size(px(13.)).text_color(
                                        apply::icon_color(slot::ACHIEVEMENTS_TROPHY_COUNT)
                                            .unwrap_or(hex(theme::MUTED)),
                                    ),
                                )
                            })
                            .child(
                                // __stats__trophy-count
                                div()
                                    .flex_1()
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| apply::text(d, slot::ACHIEVEMENTS_TROPHY_COUNT))
                                    .child(format!("{unlocked} / {total}")),
                            )
                            .map(|d| {
                                if completed {
                                    d.child(
                                        svg()
                                            .path(icon("trophy-13"))
                                            .size(px(13.))
                                            .text_color(hex(BRAND_TEAL)),
                                    )
                                } else {
                                    // __stats__percentage
                                    d.child(
                                        div()
                                            .text_color(hex(theme::MUTED))
                                            .map(|d| apply::text(d, slot::ACHIEVEMENTS_PERCENTAGE))
                                            .child(percent(unlocked, total)),
                                    )
                                }
                            }),
                    )
                    .child(progress_bar(8.0, fraction, completed, true)),
            )
            .into_any_element()
    }
}

/// A row's stat pill (`__item-percentage`, `__item-points`): the theme's
/// box over the native one.
fn meta_box<E: gpui::Styled + gpui::ParentElement>(el: E, slot: &str) -> E {
    use crate::custom_theme::apply;
    apply::boxed(apply::surface(el, slot, 0.), slot, apply::BoxProps::INNER)
}

/// A stat pill's glyph color: the theme's text color, else `native`.
fn meta_ink(slot: &str, native: gpui::Rgba) -> gpui::Rgba {
    crate::custom_theme::apply::icon_color(slot).unwrap_or(native)
}

/// The progress track and its fill; the platinum gradient when complete.
/// `themed`: the summary's `__stats__progress-track` / `-bar` slots.
fn progress_bar(height: f32, fraction: f32, completed: bool, themed: bool) -> gpui::Div {
    use crate::custom_theme::{apply, slot};
    let bar_bg = themed && apply::has_background(slot::ACHIEVEMENTS_PROGRESS_BAR);
    div()
        .h(px(height))
        .w_full()
        .rounded(px(4.))
        .bg(white(0.15))
        .overflow_hidden()
        .when(themed, |d| {
            apply::boxed(
                apply::surface(d, slot::ACHIEVEMENTS_PROGRESS_TRACK, 4.),
                slot::ACHIEVEMENTS_PROGRESS_TRACK,
                apply::BoxProps {
                    height: true,
                    ..Default::default()
                },
            )
        })
        .child(
            div()
                .id("fill")
                .h_full()
                .w(gpui::relative(fraction.clamp(0.0, 1.0)))
                .rounded(px(4.))
                .transitions(|t| t.w(millis(200).with_easing(ease)))
                .map(|d| {
                    if bar_bg {
                        // the theme's fill (the platinum gradient is native)
                        apply::surface(d, slot::ACHIEVEMENTS_PROGRESS_BAR, 4.)
                    } else if completed {
                        d.child(crate::gradients::platinum_fill())
                    } else {
                        d.bg(hex(theme::MUTED))
                    }
                }),
        )
}

/// achievement-select's trigger: the icon, the label, the chevron; its
/// bounds go to `anchor` for the menu.
fn trigger(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    anchor: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .h(px(40.))
        .px(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .hover(|s| s.border_color(white(0.5)))
        .bg(hex(theme::BACKGROUND))
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(16.))
                .flex_none()
                .text_color(hex(0xdadbe1)),
        )
        .child(
            div()
                .flex_1()
                .whitespace_nowrap()
                .text_color(hex(0xdadbe1))
                .child(label),
        )
        .child(
            svg()
                .path(icon("chevron-down-12"))
                .size(px(12.))
                .flex_none()
                .text_color(hex(theme::MUTED)),
        )
        .child(
            canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
}

impl Render for AchievementsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let session = app::session(cx).read(cx);
        let (own_avatar, own_name, subscriber) = (
            session.avatar.clone(),
            SharedString::from(crate::app::collapse_spaces(&session.display_name)),
            session.has_subscription,
        );
        let show_hidden = crate::services::prefs::get()
            .get("showHiddenAchievementsDescription")
            .and_then(Value::as_bool)
            == Some(true);
        let language = app::i18n().language().to_string();
        let derived = self.derived(show_hidden);
        let comparing = self.comparing();
        let viewer = &derived.viewer;
        let groups = &derived.groups;
        let sets = &derived.sets;
        let entries = &derived.entries;
        let counts = derived.counts;
        let compare_counts = derived.compare_counts;
        let points = derived.points.clone();
        let loading = !self.own_loaded || (self.user_id.is_some() && self.compared.is_none());
        let other = self.user_id.is_some();
        let logo_scale = 1.0 + 0.05 * self.logo_hover.value(now);
        // ---- the banner
        let summaries: Vec<AnyElement> = {
            let mut out = Vec::new();
            if let (true, Some(c)) = (comparing, &self.compared) {
                out.push(self.summary(
                    own_avatar.clone(),
                    own_name.clone(),
                    c.owner.unlocked,
                    c.owner.total,
                ));
            }
            if !other {
                out.push(self.summary(
                    own_avatar.clone(),
                    own_name.clone(),
                    derived.own_unlocked,
                    derived.own_total,
                ));
            } else if let Some(c) = &self.compared {
                out.push(self.summary(
                    self.other_avatar.clone(),
                    c.target_name.clone().into(),
                    c.target.unlocked,
                    c.target.total,
                ));
            }
            out
        };
        let banner_h = 150.0 + 16.0 + summaries.len().max(1) as f32 * 80.0;
        let shop = self.shop.clone();
        let object_id = self.object_id.clone();
        let title = self.title.clone();
        let banner = div()
            .relative()
            .h(px(banner_h))
            .w_full()
            .overflow_hidden()
            .bg(linear_gradient(
                180.,
                linear_color_stop(hex(0x101010), 0.),
                linear_color_stop(hex(0x0a0a0a), 1.),
            ))
            // __section__container (its banner)
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::ACHIEVEMENTS_SECTION_CONTAINER,
                    0.,
                )
            })
            .children(self.hero.clone().map(|image| {
                // __banner-background
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
                    .map(|i| {
                        crate::custom_theme::apply::base(
                            i,
                            crate::custom_theme::slot::ACHIEVEMENTS_BANNER_IMAGE,
                        )
                    })
            }))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(black(0.15), 0.),
                linear_color_stop(hex(theme::BACKGROUND), 1.),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(black(0.55), 0.),
                linear_color_stop(black(0.0), 0.55),
            )))
            .child(
                div()
                    .id("achievements-logo")
                    .absolute()
                    // transform: scale(1.05) on hover (0.2s), around its center
                    .left(px(16.))
                    .top(px(16.))
                    .h(px(100.))
                    .max_w(px(200.))
                    .map(|d| crate::components::grow::scaled(d, logo_scale))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_hover(cx.listener(|page: &mut AchievementsPage, h: &bool, _, cx| {
                        page.logo_hover
                            .set(if *h { 1.0 } else { 0.0 }, Instant::now());
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavEvent::Navigate(format!(
                            "/game/{shop}/{object_id}?title={}",
                            crate::nav::encode(&title)
                        )))
                    }))
                    .map(|d| match (&self.logo, self.has_logo) {
                        (Some(image), _) => d.child(
                            // __hero__content__game-logo
                            img(image.clone())
                                .w(px(200.))
                                .h(px(100.))
                                .object_fit(gpui::ObjectFit::Contain)
                                .map(|i| {
                                    crate::custom_theme::apply::base(
                                        i,
                                        crate::custom_theme::slot::ACHIEVEMENTS_GAME_LOGO,
                                    )
                                }),
                        ),
                        (None, true) => d.w(px(200.)),
                        (None, false) => d.child(
                            div()
                                .text_size(px(32.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(0xffffff))
                                .child(self.title.clone()),
                        ),
                    }),
            )
            .when(other, |d| {
                // __compare-button: outline, right of the logo
                d.child(
                    div().absolute().right(px(16.)).top(px(46.)).child(
                        button("compare-toggle", ButtonTheme::Outline)
                            .theme_slot(crate::custom_theme::slot::ACHIEVEMENTS_COMPARE_BUTTON)
                            .glyph(if self.comparing { "x-16" } else { "people" }, 16.)
                            .label(tr(if self.comparing {
                                "achievement.stop_comparing"
                            } else {
                                "achievement.compare_with_me"
                            }))
                            .on_click(cx.listener(move |page: &mut AchievementsPage, _, _, cx| {
                                page.toggle_compare(subscriber, cx)
                            }))
                            // rgba(0,0,0,.4) at rest
                            .bg(black(0.4)),
                    ),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(px(150.))
                    .left_0()
                    .right_0()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    // __achievements-summary-wrapper
                    .map(|d| {
                        let slot = crate::custom_theme::slot::ACHIEVEMENTS_SUMMARY_WRAPPER;
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slot, 0.),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER,
                        )
                    })
                    .children(summaries),
            );
        // ---- the sticky toolbar
        let status = self.status;
        let sort = self.sort;
        let status_label = match status {
            Status::Unlocked => tr("achievement.unlocked"),
            Status::Locked => tr("achievement.locked"),
            _ => tr("achievement.all_achievements"),
        };
        let status_glyph = match status {
            Status::Unlocked => "unlock",
            Status::Locked => "lock",
            _ => "trophy",
        };
        let sort_key = match sort {
            Sort::MostRare => "most_rare",
            Sort::RecentlyUnlocked => "recently_unlocked",
            _ => "most_common",
        };
        let sort_glyph = match sort_key {
            "most_rare" => "sort-asc",
            "recently_unlocked" => "clock",
            _ => "sort-desc",
        };
        let status_anchor = self.status_anchor.clone();
        let sort_anchor = self.sort_anchor.clone();
        let sort_el = trigger(
            "achievements-sort",
            sort_glyph,
            tr(&format!("achievement.sort_{sort_key}")),
            self.sort_anchor.clone(),
        )
        .on_click(cx.listener(move |_page: &mut AchievementsPage, _, _, cx| {
            let Some(anchor) = sort_anchor.get() else {
                return;
            };
            let items = vec![
                Item::new(
                    "most_common",
                    tr("achievement.sort_most_common"),
                    "sort-desc",
                )
                .checked(sort_key == "most_common"),
                Item::new("most_rare", tr("achievement.sort_most_rare"), "sort-asc")
                    .checked(sort_key == "most_rare"),
                Item::new(
                    "recently_unlocked",
                    tr("achievement.sort_recently_unlocked"),
                    "clock",
                )
                .checked(sort_key == "recently_unlocked"),
            ];
            let weak = cx.entity().downgrade();
            dropdown::show(
                items,
                anchor,
                Align::Start,
                move |id, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.sort = Sort::parse(id);
                        cx.notify();
                    });
                },
                cx,
            );
        }));
        let (toolbar, toolbar_h) = if comparing {
            let grid = self.grid();
            self.compare_toolbar(
                &grid,
                own_avatar.clone(),
                own_name.clone(),
                compare_counts,
                sort_el.into_any_element(),
                cx,
            )
        } else {
            // .achievements__toolbar wraps (flex-wrap) when the row is full:
            // its height as laid out is measured for the space under the banner
            let ra_banner = self.user_id.is_none()
                && crate::components::ra_connect::wanted(&self.shop, self.ra_game_id);
            let measured = self.toolbar_height.clone();
            let toolbar = div()
                .relative()
                .w_full()
                .bg(hex(theme::BACKGROUND))
                .border_b_1()
                .border_color(theme::border())
                .px(px(24.))
                .py(px(16.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(
                    canvas(
                        move |b, window, _| {
                            let height = f32::from(b.size.height);
                            if (measured.replace(height) - height).abs() > 0.5 {
                                window.refresh();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(div().w(px(360.)).max_w_full().child(text_field(
                    "achievements-search",
                    &self.search,
                    tr("achievement.search_achievements"),
                    FieldTheme::Primary,
                )))
                .child(
                    div().w(px(210.)).child(
                        trigger(
                            "achievements-status",
                            status_glyph,
                            status_label,
                            self.status_anchor.clone(),
                        )
                        .on_click(cx.listener(
                            move |_page: &mut AchievementsPage, _, _, cx| {
                                let Some(anchor) = status_anchor.get() else {
                                    return;
                                };
                                let items = vec![
                                    Item::new("all", tr("achievement.all_achievements"), "trophy")
                                        .count(counts.0)
                                        .checked(status == Status::All),
                                    Item::new("unlocked", tr("achievement.unlocked"), "unlock")
                                        .count(counts.1)
                                        .checked(status == Status::Unlocked),
                                    Item::new("locked", tr("achievement.locked"), "lock")
                                        .count(counts.2)
                                        .checked(status == Status::Locked),
                                ];
                                let weak = cx.entity().downgrade();
                                dropdown::show(
                                    items,
                                    anchor,
                                    Align::Start,
                                    move |id, _, cx| {
                                        let _ = weak.update(cx, |page, cx| {
                                            page.status = Status::parse(id);
                                            cx.notify();
                                        });
                                    },
                                    cx,
                                );
                            },
                        )),
                    ),
                )
                .child(sort_el)
                // __toolbar-end: margin-left auto
                .child(
                    div()
                        .ml_auto()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .when(ra_banner, |d| {
                            d.child(crate::components::ra_connect::banner(
                                "achievements-ra-connect",
                                false,
                            ))
                        })
                        .child(
                            div()
                                .id("earned-points")
                                .group("earned-points")
                                .flex()
                                .flex_none()
                                .whitespace_nowrap()
                                .items_center()
                                .gap(px(8.))
                                .when(!subscriber, |d| {
                                    // --locked: the `title`, the value underlined on hover
                                    native_title(
                                        d.cursor_pointer().on_click(|_, _, _| {
                                            crate::hydra_cloud::show("achievements-points");
                                        }),
                                        tr("achievement.how_to_earn_achievements_points"),
                                    )
                                })
                                .child(
                                    div()
                                        .text_color(hex(theme::BODY))
                                        .child(tr("achievement.earned_points")),
                                )
                                .child(
                                    svg()
                                        .path(icon("hydra-source"))
                                        .size(px(18.))
                                        .text_color(hex(theme::MUTED)),
                                )
                                .child(
                                    div()
                                        .id("earned-points-value")
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                        .when(!subscriber, |d| {
                                            d.group_hover("earned-points", |s| s.underline())
                                        })
                                        .child(if subscriber {
                                            points
                                        } else {
                                            "??? / ???".to_string()
                                        }),
                                ),
                        ),
                );
            (
                toolbar.into_any_element(),
                self.toolbar_height.get().max(TOOLBAR_HEIGHT),
            )
        };
        // ---- the rows
        let list_width = self.scroll.viewport_width();
        if (self.heights_width - list_width).abs() > 0.5 || self.heights_comparing != comparing {
            self.heights.borrow_mut().clear();
            self.heights_width = list_width;
            self.heights_comparing = comparing;
        }
        let narrow = comparing && self.grid().narrow;
        let sizes: Vec<f32> = {
            let list = self.list();
            let heights = self.heights.borrow();
            entries
                .iter()
                .enumerate()
                .map(|(position, entry)| match *entry {
                    Entry::Set { set, .. } => {
                        let id = set_id(&sets.as_ref().unwrap()[set].key);
                        let estimate = match (comparing, narrow) {
                            (false, _) => ESTIMATED_SET,
                            (true, false) => ESTIMATED_COMPARE_SET,
                            (true, true) => ESTIMATED_COMPARE_SET_NARROW,
                        };
                        heights.get(&id).copied().unwrap_or(estimate)
                            + if position > 0 { SET_LEAD } else { 0. }
                    }
                    Entry::Achievement(i) => {
                        let estimate = match (comparing, narrow) {
                            (false, _) => ESTIMATED_ROW,
                            (true, false) => ESTIMATED_COMPARE_ROW,
                            (true, true) => ESTIMATED_COMPARE_ROW_NARROW,
                        };
                        heights
                            .get(achievement_list::key(&list[i]))
                            .copied()
                            .unwrap_or(estimate)
                    }
                })
                .collect()
        };
        let slot_list = slots(&sizes);
        let list_h = LIST_PAD * 2.
            + slot_list
                .last()
                .map(|slot| slot.start + slot.size)
                .unwrap_or(0.0);
        let margin = banner_h + toolbar_h + LIST_PAD;
        let shift = self.anchor.take().and_then(|(key, position, start)| {
            if key != derived.key {
                return None;
            }
            Some(slot_list.get(position)?.start - start)
        });
        if let Some(delta) = shift
            && delta.abs() > 0.5
        {
            self.scroll.shift(delta);
        }
        let offset = self.scroll.settle(now);
        let first = slot_list.partition_point(|slot| margin + slot.start + slot.size <= offset);
        if first < slot_list.len() && offset > margin {
            self.anchor = Some((derived.key.clone(), first, slot_list[first].start));
        }
        let range = visible_range(
            &slot_list,
            margin,
            offset,
            f32::from(window.viewport_size().height),
        );
        let mut rows: Vec<(usize, String, f32, AnyElement)> = Vec::new();
        for position in range.into_iter().flat_map(|(first, last)| first..=last) {
            match entries[position] {
                Entry::Set { set, expanded } => {
                    let set = &sets.as_ref().unwrap()[set];
                    let key = set.key.clone();
                    let lead = if position > 0 { SET_LEAD } else { 0. };
                    let row_id = set_id(&key);
                    let target = if expanded { 1.0 } else { 0.0 };
                    let chevron = self
                        .chevrons
                        .entry(key.clone())
                        .or_insert_with(|| Tween::new(target, 150.0, ease));
                    chevron.set(target, now);
                    let turn = chevron.value(now);
                    if comparing {
                        let owner_count = groups
                            .as_ref()
                            .and_then(|g| g.iter().find(|g| g.key == set.key))
                            .map(|g| g.members.iter().filter(|&&i| viewer[i]).count())
                            .unwrap_or(0);
                        let grid = self.grid();
                        let header = self.compare_set_header(
                            &grid,
                            key.clone(),
                            set_name(&set.set),
                            turn,
                            format!("{owner_count} / {}", set.total),
                            format!("{} / {}", set.unlocked, set.total),
                            cx,
                        );
                        rows.push((position, row_id, lead, header));
                        continue;
                    }
                    let completed = set.total > 0 && set.unlocked >= set.total;
                    let fraction = if set.total > 0 {
                        set.unlocked as f32 / set.total as f32
                    } else {
                        0.0
                    };
                    rows.push((
                        position,
                        row_id,
                        lead,
                        div()
                            .child(
                                div()
                                    .id(SharedString::from(format!("set-{key}")))
                                    .h(px(40.))
                                    .px(px(13.))
                                    .rounded(px(8.))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .hover(|s| s.bg(hex(theme::DARK_BACKGROUND)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |page: &mut AchievementsPage, _, _, cx| {
                                            if !page.collapsed.remove(&key) {
                                                page.collapsed.insert(key.clone());
                                            }
                                            page.collapsed_rev += 1;
                                            cx.notify();
                                        },
                                    ))
                                    .child(
                                        svg()
                                            .path(icon("chevron-down"))
                                            .size(px(16.))
                                            .text_color(hex(theme::BODY))
                                            .with_transformation(Transformation::rotate(radians(
                                                -std::f32::consts::FRAC_PI_2 * (1.0 - turn),
                                            ))),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(16.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(set_name(&set.set)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.33))
                                            .text_color(hex(theme::BODY))
                                            .child(format!("{} / {}", set.unlocked, set.total)),
                                    )
                                    .child(
                                        div()
                                            .w(px(160.))
                                            .child(progress_bar(6.0, fraction, completed, false)),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(5. * 7.6))
                                            .flex()
                                            .justify_end()
                                            .text_size(px(13.33))
                                            .text_color(if completed {
                                                hex(BRAND_TEAL)
                                            } else {
                                                hex(theme::BODY)
                                            })
                                            .child(percent(set.unlocked as i64, set.total as i64)),
                                    ),
                            )
                            .into_any_element(),
                    ));
                }
                Entry::Achievement(i) => {
                    let a = self.list()[i].clone();
                    let key = achievement_list::key(&a).to_string();
                    let key_id = key.clone();
                    // concealed by the viewer's unlocks (the comparison's owner stats)
                    let is_concealed = achievement_list::is_concealed(
                        &Achievement {
                            unlocked: viewer[i],
                            hidden: a.hidden,
                            ..Achievement::default()
                        },
                        show_hidden,
                    ) && !self.revealed.contains(&key);
                    // a revealed row fades its content in (250ms ease-out)
                    let fade = self
                        .last_revealed
                        .as_ref()
                        .filter(|(k, _)| *k == key)
                        .map(|(_, at)| {
                            (now.duration_since(*at).as_secs_f32() * 1000.0 / 250.0).min(1.0)
                        })
                        .map(|t| theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t))
                        .unwrap_or(1.0);
                    if comparing {
                        let grid = self.grid();
                        let row = self.compare_row(
                            &grid,
                            &a,
                            key,
                            is_concealed,
                            fade,
                            &own_name,
                            &language,
                            cx,
                        );
                        rows.push((position, key_id, 0., row));
                        continue;
                    }
                    let icon_image = self.image(&icon_url(&a, a.unlocked), 64.0, cx);
                    let souvenir = souvenir_url(&a);
                    let souvenir_image = souvenir.as_ref().and_then(|u| self.image(u, 120.0, cx));
                    let format_time =
                        |t: i64| hydra_i18n::date::format_achievement_unlock(&language, t);
                    let unlock_time = a.unlock_time.map(format_time);
                    let hardcore = a.hardcore_unlock_time.map(format_time);
                    let percentage = a
                        .global_unlock_percentage
                        .map(|p| achievement_list::format_percentage(p, &language));
                    let reveal_key = key.clone();
                    let souvenir_title = a.display_name.clone();
                    let picture = if is_concealed {
                        div()
                            .size(px(64.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme::border())
                            .bg(hex(theme::BACKGROUND))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon("eye-closed-24"))
                                    .size(px(24.))
                                    .text_color(hex(theme::BODY)),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .relative()
                            .size(px(64.))
                            .child(
                                div()
                                    .size_full()
                                    .rounded(px(6.))
                                    .overflow_hidden()
                                    .bg(if icon_image.is_some() {
                                        white(0.0)
                                    } else {
                                        hex(0x1c1c1c)
                                    })
                                    // img.achievements__item-image {--locked}:
                                    // its corners clip, its border and shadow frame it
                                    .map(|d| {
                                        crate::custom_theme::apply::base(
                                            d,
                                            if a.unlocked {
                                                crate::custom_theme::slot::ACHIEVEMENT_ITEM_IMAGE
                                            } else {
                                                crate::custom_theme::slot::ACHIEVEMENT_ITEM_IMAGE_LOCKED
                                            },
                                        )
                                    })
                                    .children(icon_image.map(|image| {
                                        crate::components::cover::cover_rounded(image, 6.0)
                                            .when(!a.unlocked, |i| i.opacity(0.6))
                                    })),
                            )
                            .when(a.unlocked, |d| {
                                d.child(crate::components::tooltip::attach(
                                    div()
                                        .id(SharedString::from(format!("unlocked-{key}")))
                                        .absolute()
                                        .left(px(64. - 18. + 5.))
                                        .top(px(64. - 18. + 5.))
                                        .size(px(20.))
                                        .rounded_full()
                                        .bg(hex(theme::DARK_BACKGROUND))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg()
                                                .path(icon("check-circle-fill"))
                                                .size(px(16.))
                                                .text_color(hex(0xffffff)),
                                        ),
                                    format!("unlocked-{key}"),
                                    tr("achievement.unlocked"),
                                    crate::components::tooltip::Place::Top,
                                ))
                            })
                            .into_any_element()
                    };
                    // li.achievements__item {--unlocked}
                    let (item_slot, title_slot) = if a.unlocked {
                        (
                            crate::custom_theme::slot::ACHIEVEMENT_ITEM_UNLOCKED,
                            crate::custom_theme::slot::ACHIEVEMENT_ITEM_UNLOCKED_TITLE,
                        )
                    } else {
                        (
                            crate::custom_theme::slot::ACHIEVEMENT_ITEM,
                            crate::custom_theme::slot::ACHIEVEMENT_ITEM_TITLE,
                        )
                    };
                    rows.push((
                        position,
                        key_id,
                        0.,
                        div()
                            .id(SharedString::from(format!("achievement-{key}")))
                            .group("achievement-row")
                            .relative()
                            .min_h(px(64. + 26.))
                            .p(px(13.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(if is_concealed {
                                theme::border()
                            } else if a.unlocked {
                                white(0.06)
                            } else {
                                white(0.0)
                            })
                            // .achievements__item--concealed: border-style dashed
                            .when(is_concealed, |d| d.border_dashed())
                            .bg(hex(theme::DARK_BACKGROUND))
                            .map(|d| crate::custom_theme::apply::surface(d, item_slot, 8.))
                            .transitions(|t| crate::custom_theme::apply::eased(t.bg(millis(100).with_easing(ease)), item_slot))
                            .hover(move |s| crate::custom_theme::apply::hover(s.bg(theme::border()), item_slot))
                            .when(is_concealed, |d| {
                                d.cursor_pointer().on_click(cx.listener(move |page: &mut AchievementsPage, _, _, cx| {
                                    page.revealed.insert(reveal_key.clone());
                                    page.revealed_rev += 1;
                                    page.last_revealed = Some((reveal_key.clone(), Instant::now()));
                                    cx.notify();
                                }))
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(16.))
                                    .when(fade < 0.999, |d| d.opacity(fade))
                                    .child(picture)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .justify_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(8.))
                                                    // the viewer's unlock
                                                    .when(a.hidden && !viewer[i], |d| {
                                                        d.child(native_title(
                                                            div()
                                                                .id(SharedString::from(format!("hidden-{key}")))
                                                                .flex()
                                                                .child(
                                                                    svg()
                                                                        .path(icon("eye-closed"))
                                                                        .size(px(12.))
                                                                        // span.achievements__item-hidden-icon
                                                                        .text_color(
                                                                            crate::custom_theme::apply::icon_color(
                                                                                crate::custom_theme::slot::ACHIEVEMENT_ITEM_HIDDEN_ICON,
                                                                            )
                                                                            .unwrap_or(theme::with_alpha(hex(theme::BODY), 0.8)),
                                                                        ),
                                                                ),
                                                            tr("achievement.hidden_achievement_tooltip"),
                                                        ))
                                                    })
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .text_ellipsis()
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(hex(theme::MUTED))
                                                            .map(|d| crate::custom_theme::apply::text(d, title_slot))
                                                            .child(if is_concealed {
                                                                tr("achievement.hidden_achievement")
                                                            } else {
                                                                a.display_name.clone().into()
                                                            }),
                                                    )
                                                    .when_some(hardcore.clone().filter(|_| !is_concealed), |d, time| {
                                                        let tip = tr_with(
                                                            "achievement.hardcore_unlocked_at",
                                                            &[("date", time.as_str().into())],
                                                        );
                                                        // a native `title`
                                                        d.child(native_title(
                                                            div()
                                                                .id(SharedString::from(format!("hardcore-{key}")))
                                                                .px(px(8.))
                                                                .py(px(2.))
                                                                .rounded(px(4.))
                                                                .bg(theme::rgba8(255, 193, 7, 0.12))
                                                                .text_size(px(11.))
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(hex(0xffc107))
                                                                .child(tr("achievement.hardcore").to_uppercase()),
                                                            tip,
                                                        ))
                                                    }),
                                            )
                                            .when(is_concealed || !a.description.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .text_color(hex(theme::BODY))
                                                        .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::ACHIEVEMENT_ITEM_DESCRIPTION))
                                                        .when(is_concealed, |t| {
                                                            t.group_hover("achievement-row", |s| s.text_color(hex(theme::MUTED)))
                                                        })
                                                        .child(if is_concealed {
                                                            tr("achievement.click_to_reveal")
                                                        } else {
                                                            a.description.clone().into()
                                                        }),
                                                )
                                            })
                                            .when_some(unlock_time.filter(|_| !is_concealed), |d, time| {
                                                d.child(
                                                    div()
                                                        .text_size(px(11.67))
                                                        .text_color(hex(theme::BODY))
                                                        .child(tr_with("achievement.unlocked_at", &[("date", time.as_str().into())])),
                                                )
                                            }),
                                    )
                                    .when_some(souvenir.filter(|_| a.unlocked), |d, url| {
                                        d.child(native_title(
                                            div()
                                                .id(SharedString::from(format!("souvenir-{key}")))
                                                .group("souvenir")
                                                .relative()
                                                .w(px(120.))
                                                .h(px(64.))
                                                .flex_none()
                                                .rounded(px(6.))
                                                .overflow_hidden()
                                                .bg(hex(theme::BACKGROUND))
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |page: &mut AchievementsPage, _, window, cx| {
                                                    page.open_souvenir(url.clone(), souvenir_title.clone(), window, cx)
                                                }))
                                                .children(souvenir_image.map(|image| {
                                                    crate::components::cover::cover_rounded(image, 6.0)
                                                }))
                                                .child(
                                                    div()
                                                        .id("souvenir-shade")
                                                        .absolute()
                                                        .inset_0()
                                                        .bg(black(0.0))
                                                        .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                                        .group_hover("souvenir", |s| s.bg(black(0.4)))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path(icon("search-20"))
                                                                .id("souvenir-zoom")
                                                                .size(px(20.))
                                                                .text_color(theme::with_alpha(hex(theme::MUTED), 0.0))
                                                                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                                                                .group_hover("souvenir", |s| s.text_color(hex(theme::MUTED))),
                                                        ),
                                                ),
                                            tr("achievement.view_souvenir"),
                                        ))
                                    })
                                    .child(
                                        div()
                                            .w(px(88.))
                                            .flex_none()
                                            .flex()
                                            .flex_col()
                                            .justify_center()
                                            .gap(px(8.))
                                            .when_some(percentage, |d, p| {
                                                let tip = tr_with(
                                                    "achievement.unlock_percentage_tooltip",
                                                    &[("percentage", p.as_str().into())],
                                                );
                                                d.child(native_title(
                                                    div()
                                                        .id(SharedString::from(format!("percentage-{key}")))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(8.))
                                                        // span.achievements__item-percentage
                                                        .map(|d| meta_box(d, crate::custom_theme::slot::ACHIEVEMENT_ITEM_PERCENTAGE))
                                                        .child(svg().path(icon("people")).size(px(16.)).text_color(meta_ink(crate::custom_theme::slot::ACHIEVEMENT_ITEM_PERCENTAGE, hex(theme::MUTED))))
                                                        .child(
                                                            div()
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(hex(theme::MUTED))
                                                                .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::ACHIEVEMENT_ITEM_PERCENTAGE))
                                                                .child(p),
                                                        ),
                                                    tip,
                                                ))
                                            })
                                            .when(subscriber && a.points.is_some(), |d| {
                                                let tip = tr_with(
                                                    "achievement.achievement_earn_points",
                                                    &[("points", (a.points.unwrap_or(0) as f64).into())],
                                                );
                                                d.child(native_title(
                                                    div()
                                                        .id(SharedString::from(format!("points-{key}")))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(7.))
                                                        // div.achievements__item-points
                                                        .map(|d| meta_box(d, crate::custom_theme::slot::ACHIEVEMENT_ITEM_POINTS))
                                                        .child(svg().path(icon("hydra-source")).size(px(18.)).text_color(meta_ink(crate::custom_theme::slot::ACHIEVEMENT_ITEM_POINTS, hex(theme::BODY))))
                                                        .child(
                                                            div()
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(hex(theme::BODY))
                                                                .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::ACHIEVEMENT_ITEM_POINTS))
                                                                .child(a.points.unwrap_or(0).to_string()),
                                                        ),
                                                    tip,
                                                ))
                                            }),
                                    ),
                            )
                            .into_any_element(),
                    ));
                }
            }
        }
        let reveal_running = self
            .last_revealed
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at).as_millis() < 250);
        let chevrons_running = self.chevrons.values().any(|t| t.running(now));
        let view_id = cx.entity_id();
        let wrapped: Vec<AnyElement> = rows
            .into_iter()
            .map(|(position, id, lead, element)| {
                let slot = slot_list[position];
                let heights = self.heights.clone();
                div()
                    .absolute()
                    .left(px(LIST_PAD))
                    .right(px(LIST_PAD))
                    .top(px(LIST_PAD + slot.start + lead))
                    .child(
                        canvas(
                            move |b, window, _| {
                                let height = f32::from(b.size.height).round();
                                let mut heights = heights.borrow_mut();
                                if heights.get(&id).copied() != Some(height) {
                                    heights.insert(id, height);
                                    window.on_next_frame(move |window, cx| {
                                        cx.notify(view_id);
                                        window.refresh();
                                    });
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(element)
                    .into_any_element()
            })
            .collect();
        let list_block_h = if loading {
            0.0
        } else if entries.is_empty() {
            EMPTY_STATE_HEIGHT
        } else {
            list_h
        };
        let expected_content_h = banner_h + toolbar_h + list_block_h;
        if (self.scroll.content_height() - expected_content_h).abs() > 0.5
            && (self.content_synced - expected_content_h).abs() > 0.5
        {
            self.content_synced = expected_content_h;
            window.request_animation_frame();
            crate::shell::animating();
        }
        let list_el = if loading {
            div().into_any_element()
        } else if entries.is_empty() {
            div()
                .h(px(EMPTY_STATE_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(theme::BODY))
                .child(tr("achievement.no_achievements_found"))
                .into_any_element()
        } else {
            let cut = (offset - banner_h).max(0.0);
            div()
                .relative()
                .w_full()
                .h(px(list_h))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(cut))
                        .bottom_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .top(px(-cut))
                                .h(px(list_h))
                                .children(wrapped),
                        ),
                )
                .into_any_element()
        };
        let toolbar_top = (banner_h - offset).max(0.0);
        let content = div()
            .flex()
            .flex_col()
            .child(banner)
            .child(div().h(px(toolbar_h)))
            .child(list_el);
        let body = self.scroll.render(now, window, content);
        if reveal_running
            || chevrons_running
            || self.souvenir.as_ref().is_some_and(|s| s.2.running(now))
            || self.souvenir_close.running(now)
            || self.logo_hover.running(now)
        {
            window.request_animation_frame();
            crate::shell::animating();
        }
        // ---- the souvenir lightbox: an rgba(0,0,0,.8) overlay, the souvenir
        // at 88% of the window popping in (image-appear: scale .85 -> 1 and
        // the fade, 0.3s with an overshoot), the close button, Escape; it
        // goes at once
        if std::mem::take(&mut self.souvenir_focus_pending) {
            self.souvenir_focus.focus(window, cx);
        }
        let close_hover = self.souvenir_close.value(now);
        let focus = self.souvenir_focus.clone();
        let lightbox = self.souvenir.as_ref().map(|(alt, image, appear)| {
            let t = appear.value(now);
            let scale = 0.85 + 0.15 * t;
            let viewport = window.viewport_size();
            let (vw, vh) = (
                f32::from(viewport.width) * 0.88,
                f32::from(viewport.height) * 0.88,
            );
            let picture = image.clone().map(|image| {
                let size = image.size(0);
                let (iw, ih) = (size.width.0 as f32, size.height.0 as f32);
                let fit = (vw / iw.max(1.0)).min(vh / ih.max(1.0));
                let (w, h) = (iw * fit * scale, ih * fit * scale);
                div()
                    .id("souvenir-image")
                    .w(px(w))
                    .h(px(h))
                    .rounded(px(8.))
                    .shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(8.), black(0.5)).blur_radius(px(32.)),
                    ])
                    .when(t < 0.999, |d| d.opacity(t.clamp(0.0, 1.0)))
                    // a press on the image keeps it open
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        img(image)
                            .size_full()
                            .rounded(px(8.))
                            .object_fit(gpui::ObjectFit::Contain),
                    )
            });
            let _ = alt;
            crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                div()
                    .id("souvenir-lightbox")
                    .absolute()
                    .inset_0()
                    .map(crate::overlay::block_presses)
                    .track_focus(&focus)
                    .on_key_down(cx.listener(
                        |page: &mut AchievementsPage, ev: &gpui::KeyDownEvent, _, cx| {
                            if ev.keystroke.key == "escape" {
                                page.close_souvenir(cx);
                                cx.stop_propagation();
                            }
                        },
                    ))
                    .bg(black(0.8))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|page: &mut AchievementsPage, _, _, cx| {
                            page.close_souvenir(cx)
                        }),
                    )
                    .children(picture)
                    // __close-button: 42px, top 40, right 32; hover darker and 1.1x (0.2s)
                    .child({
                        let s = 1.0 + 0.1 * close_hover;
                        let size = 42.0 * s;
                        div()
                            .id("souvenir-close")
                            .absolute()
                            .top(px(40.0 - (size - 42.0) / 2.0))
                            .right(px(32.0 - (size - 42.0) / 2.0))
                            .size(px(size))
                            .rounded_full()
                            .border_1()
                            .border_color(theme::border())
                            .bg(black(0.5 + 0.3 * close_hover))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_hover(cx.listener(
                                |page: &mut AchievementsPage, h: &bool, _, cx| {
                                    page.souvenir_close
                                        .set(if *h { 1.0 } else { 0.0 }, Instant::now());
                                    cx.notify();
                                },
                            ))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_click(cx.listener(|page: &mut AchievementsPage, _, _, cx| {
                                page.close_souvenir(cx)
                            }))
                            .child(
                                svg()
                                    .path(icon("x"))
                                    .size(px(24.))
                                    .text_color(hex(theme::BODY)),
                            )
                    }),
            )
        });
        div()
            .id("achievements-page")
            .relative()
            .size_full()
            .text_size(px(theme::BODY_SIZE))
            .on_scroll_wheel(cx.listener(
                |page: &mut AchievementsPage, ev: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(ev) {
                        cx.notify();
                    }
                },
            ))
            .child(body)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right(px(18.))
                    .top(px(toolbar_top))
                    .child(toolbar)
                    // the compare grid's columns follow this width
                    .child({
                        let width = self.list_width.clone();
                        canvas(
                            move |b, _, _| width.set(f32::from(b.size.width)),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0()
                    }),
            )
            .children(lightbox)
    }
}
