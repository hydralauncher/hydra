//! pages/profile: the profile's data (profile, stats, library pages,
//! badges), the hero (banner or avatar color, friend code, current game,
//! the profile actions) and the content (tabs, the library tab with its
//! filters and pinned games, the right rail).

mod edit;
mod forms;
mod hero;
mod library;
mod lightbox;
mod missions;
mod modals;
pub(crate) mod pills;
mod rail;
mod reviews;
mod screenshots;
pub(crate) mod souvenir_requests;
pub(crate) mod souvenirs;
mod trails;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Pixels, Render, RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement,
    Styled, Task, Window, canvas, div, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::profile::{self, Platform, Relation, Sort, Tab};
use serde_json::Value;

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::ScrollArea;
use crate::components::selectable_text::SelectableText;
use crate::components::toast;
use crate::nav::NavEvent;
use crate::theme::{self, Tween, hex};
use crate::ui_thread;

pub(super) fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(super) fn opt_text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

pub(super) fn num(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

pub(super) fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(super) fn format_number(value: f64) -> String {
    app::i18n().format_number(value)
}

/// The play time line ("12 hours", "45 min", short: "12h").
pub(super) fn play_time(seconds: f64, short: bool) -> String {
    let (key, amount) = profile::play_time(seconds, short, format_number);
    app::i18n().t_with(&format!("user_profile.{key}"), &[("amount", amount.into())])
}

/// The game page's route: /game/{shop}/{objectId}?title=…
pub(super) fn game_details_path(game: &Value) -> String {
    let identity = game
        .get("catalogueGame")
        .filter(|c| c.is_object())
        .unwrap_or(game);
    format!(
        "/game/{}/{}?title={}",
        text(identity, "shop"),
        text(identity, "objectId"),
        crate::nav::encode(&text(game, "title"))
    )
}

pub(super) type BoundsCell = Rc<std::cell::Cell<Option<Bounds<Pixels>>>>;

pub struct ProfilePage {
    /// The signed-in user's own profile kept loaded while another route
    /// shows (left, or loaded ahead): the next visit paints it at once and
    /// asks again behind it.
    parked: bool,
    /// When the profile's requests last went out.
    requested_at: Option<Instant>,
    user_id: String,
    /// Bumped when another profile opens: late responses are dropped.
    generation: u64,
    profile: Option<Value>,
    stats: Option<Value>,
    badge_catalog: Vec<Value>,
    platform: Platform,
    sort: Sort,
    /// The stored sort when the page opened (the prefetch).
    prefetched_sort: Option<Sort>,
    loaded_sort: Option<Sort>,
    requested_sort: Option<Sort>,
    library: Vec<Value>,
    pinned: Vec<Value>,
    /// Not in the stats' `libraryCount`.
    custom_games_count: f64,
    library_page: usize,
    has_more: bool,
    loading_library: bool,
    loaded_library: bool,
    library_request: u64,
    stats_request: u64,
    reviews_total: i64,
    reviews: Vec<reviews::Review>,
    reviews_loading: bool,
    voting: HashSet<String>,
    review_text: HashMap<String, SelectableText>,
    review_text_seen: HashSet<String>,
    tab_shown_at: Instant,
    souvenirs: souvenirs::Souvenirs,
    missions_tab: missions::MissionsTab,
    pills: pills::Pills,
    screenshots: screenshots::Screenshots,
    lightbox: lightbox::Lightbox,
    modals: modals::Modals,
    forms: forms::Forms,
    edit: edit::Edit,
    tab: Tab,
    busy: bool,
    copied: bool,
    // view
    avatar: Option<crate::anim_image::Picture>,
    hero_colors: ([u8; 4], [u8; 4]),
    banner: Option<crate::anim_image::Picture>,
    local_banner: Option<String>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    covers: library::Covers,
    card_tweens: HashMap<String, Tween>,
    hovered_card: Option<String>,
    /// the card under a press (its scale(1.02))
    pressed_card: Option<String>,
    copy_tween: Tween,
    /// __avatar-button's glow, 5px -> 10px on hover (0.3s ease)
    avatar_glow: Tween,
    copy_hovered: bool,
    /// The copy button holds a press (its hover stays through it).
    copy_pressed: bool,
    tab_x: Tween,
    tab_w: Tween,
    tab_bounds: [BoundsCell; 5],
    /// the rail's sections, the missions sidebar's (missions::SECTIONS),
    /// then the rail's Level box (rail::LEVEL_SECTION)
    section_open: [bool; 8],
    section_tweens: [Tween; 8],
    section_cells: [Rc<std::cell::Cell<Option<f32>>>; 8],
    section_heights: HashMap<usize, f32>,
    platform_anchor: BoundsCell,
    /// the library grid's top in the scrolled content
    grid_top: Rc<std::cell::Cell<Option<f32>>>,
    autoplay_animated: bool,
    /// the reviews column's top in the scrolled content (reviews.rs)
    reviews_top: Rc<std::cell::Cell<Option<f32>>>,
    stats_task: Option<Task<()>>,
    sort_anchor: BoundsCell,
    scroll: ScrollArea,
    started: Instant,
}

impl gpui::EventEmitter<NavEvent> for ProfilePage {}

fn tab_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.9, 0.3, 1.0, t)
}

/// A kept profile whose requests went out less than this ago is shown as it
/// is; older, it is shown and asked again.
const REVALIDATE_AFTER: Duration = Duration::from_secs(10);

impl ProfilePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // the filter triggers show whether their menu is open
        if let Some(menus) = crate::components::dropdown::entity(cx) {
            cx.observe(&menus, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&app::session(cx), |_, _, cx| cx.notify())
            .detach();
        // the level box, the pills and the Missions sidebar follow the progress
        if let Some(gamification) = crate::services::gamification::entity(cx) {
            cx.observe(&gamification, |_, _, cx| cx.notify()).detach();
            // the Missions tab refreshes after a playtime sync
            cx.subscribe(
                &gamification,
                |page, _, _: &crate::services::gamification::GameSynced, cx| {
                    page.on_game_synced(cx)
                },
            )
            .detach();
        }
        if let Some(games) = crate::services::games::entity(cx) {
            cx.observe(&games, |_, _, cx| cx.notify()).detach();
        }
        ProfilePage {
            parked: false,
            requested_at: None,
            user_id: String::new(),
            generation: 0,
            profile: None,
            stats: None,
            badge_catalog: Vec::new(),
            platform: Platform::parse(None),
            sort: Sort::parse(None),
            prefetched_sort: None,
            loaded_sort: None,
            requested_sort: None,
            library: Vec::new(),
            pinned: Vec::new(),
            custom_games_count: 0.0,
            library_page: 0,
            has_more: true,
            loading_library: false,
            loaded_library: false,
            library_request: 0,
            stats_request: 0,
            reviews_total: 0,
            reviews: Vec::new(),
            reviews_loading: false,
            voting: HashSet::new(),
            review_text: HashMap::new(),
            review_text_seen: HashSet::new(),
            tab_shown_at: Instant::now(),
            souvenirs: souvenirs::Souvenirs::default(),
            missions_tab: missions::MissionsTab::default(),
            pills: Default::default(),
            screenshots: screenshots::Screenshots::default(),
            lightbox: lightbox::Lightbox::default(),
            modals: modals::Modals::default(),
            forms: forms::Forms::default(),
            edit: edit::Edit::default(),
            tab: Tab::Library,
            busy: false,
            copied: false,
            avatar: None,
            hero_colors: (profile::DEFAULT_BACKGROUND, profile::DEFAULT_BACKGROUND),
            banner: None,
            local_banner: None,
            images: HashMap::new(),
            covers: library::Covers::default(),
            card_tweens: HashMap::new(),
            hovered_card: None,
            pressed_card: None,
            copy_tween: Tween::new(0.0, 200.0, theme::ease_in_out),
            avatar_glow: Tween::new(0.0, 300.0, theme::ease),
            copy_hovered: false,
            copy_pressed: false,
            tab_x: Tween::new(0.0, 350.0, tab_curve),
            tab_w: Tween::new(0.0, 350.0, tab_curve),
            tab_bounds: Default::default(),
            section_open: [true; 8],
            section_tweens: std::array::from_fn(|_| Tween::new(1.0, 300.0, theme::ease)),
            section_cells: Default::default(),
            section_heights: HashMap::new(),
            platform_anchor: Default::default(),
            grid_top: Default::default(),
            autoplay_animated: false,
            reviews_top: Default::default(),
            stats_task: None,
            sort_anchor: Default::default(),
            scroll: ScrollArea::new(),
            started: Instant::now(),
        }
    }

    fn signed_in_user_id() -> Option<String> {
        app::user_details()
            .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
            .filter(|id| !id.is_empty())
    }

    pub(super) fn is_me(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(|p| Self::signed_in_user_id().as_deref() == Some(text(p, "id").as_str()))
    }

    pub(super) fn subscribed(&self) -> bool {
        self.profile
            .as_ref()
            .is_some_and(|p| flag(p, "hasActiveSubscription"))
    }

    /// The /profile/:userId route (tab, edit, screenshot, souvenir params).
    pub fn open(&mut self, user_id: &str, params: &[(String, String)], cx: &mut Context<Self>) {
        let prefs = crate::services::prefs::get();
        self.autoplay_animated = crate::services::prefs::flag(&prefs, "autoplayAnimatedArtwork");
        let param = |name: &str| {
            params
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str())
        };
        let screenshots_enabled = crate::screenshot_ui::enabled();
        // the Missions tab: the own profile with the GAMIFICATION flag
        let can_show_missions =
            missions::enabled() && Self::signed_in_user_id().as_deref() == Some(user_id);
        // the hero: the own profile refreshes the progress
        if Self::signed_in_user_id().as_deref() == Some(user_id) {
            crate::services::gamification::refresh(cx);
        }
        let mut tab = profile::requested_tab(
            param("tab"),
            param("screenshot").is_some(),
            screenshots_enabled,
            can_show_missions,
        );
        // ?screenshot= (screenshot notifications): the Screenshots tab, then
        // the viewer on it; the parameter goes once it's handled
        let screenshot_target = param("screenshot")
            .filter(|s| !s.is_empty() && screenshots_enabled)
            .map(str::to_string);
        let screenshot_clear_route = {
            let query: Vec<String> = params
                .iter()
                .filter(|(k, _)| k != "screenshot")
                .map(|(k, v)| format!("{}={}", crate::nav::encode(k), crate::nav::encode(v)))
                .collect();
            if query.is_empty() {
                format!("/profile/{user_id}")
            } else {
                format!("/profile/{user_id}?{}", query.join("&"))
            }
        };
        // ?souvenir= (souvenir like notifications) opens the Souvenirs tab,
        // then the souvenir in the lightbox once its page is loaded
        let souvenir_target = param("souvenir")
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if souvenir_target.is_some() {
            tab = profile::Tab::Souvenirs;
        }
        let clear_route = {
            let query: Vec<String> = params
                .iter()
                .filter(|(k, _)| k != "souvenir")
                .map(|(k, v)| format!("{}={}", crate::nav::encode(k), crate::nav::encode(v)))
                .collect();
            if query.is_empty() {
                format!("/profile/{user_id}")
            } else {
                format!("/profile/{user_id}?{}", query.join("&"))
            }
        };
        if !self.parked && self.user_id == user_id && self.profile.is_some() {
            // a notification link to the profile that is already open
            if param("tab").is_some() || souvenir_target.is_some() {
                self.set_tab(tab, cx);
            }
            if let Some(target) = souvenir_target {
                self.request_souvenir(target, clear_route, cx);
            }
            if let Some(id) = screenshot_target {
                self.request_screenshot(id, screenshot_clear_route);
                cx.notify();
            }
            return;
        }
        // the own profile, kept since the last visit or loaded ahead: what
        // it has stays on screen
        let resume = std::mem::take(&mut self.parked)
            && self.user_id == user_id
            && Self::signed_in_user_id().as_deref() == Some(user_id);
        // its requests went out moments ago (a prefetch still on its way, or
        // a quick return): no second round
        let recent = resume
            && self
                .requested_at
                .is_some_and(|at| at.elapsed() < REVALIDATE_AFTER);
        if !resume {
            self.generation += 1;
            self.images.clear();
            self.covers = library::Covers::default();
            self.user_id = user_id.to_string();
            self.profile = None;
            self.stats = None;
            self.library.clear();
            self.pinned.clear();
            self.library_page = 0;
            self.has_more = true;
            self.loading_library = false;
            self.loaded_library = false;
            self.loaded_sort = None;
            self.requested_sort = None;
            self.library_request += 1;
            self.stats_request += 1;
            self.reviews_total = 0;
            self.reviews.clear();
            self.review_text.clear();
            self.reviews_loading = false;
            self.voting.clear();
            self.avatar = None;
            self.local_banner = None;
            self.banner = None;
            self.hero_colors = (profile::DEFAULT_BACKGROUND, profile::DEFAULT_BACKGROUND);
        }
        self.tab = tab;
        self.tab_shown_at = Instant::now();
        if tab == Tab::Missions {
            self.open_missions(cx);
        }
        if resume {
            self.covers.retry_failed();
        }
        self.platform = Platform::parse(app::storage_get("profile-platform").as_deref());
        self.sort = Sort::parse(app::storage_get("profile-sort-by").as_deref());
        self.prefetched_sort = Some(self.sort);
        self.copied = false;
        self.busy = false;
        self.card_tweens.clear();
        self.hovered_card = None;
        self.pressed_card = None;
        self.scroll.reset();
        self.started = Instant::now();
        // the cards' stats cycle (unlocked / points) flips on the wall clock
        self.stats_task = Some(cx.spawn(async move |page, cx| {
            let mut last = library::stats_up();
            loop {
                cx.background_executor()
                    .timer(library::next_stats_flip())
                    .await;
                let up = library::stats_up();
                if up != last {
                    last = up;
                    if cx.update(crate::services::covered::is_main_covered) {
                        continue;
                    }
                    if page.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }
        }));
        // stats and the first library page start with the
        // stored filter and sort, then the profile itself.
        if !recent {
            self.requested_at = Some(Instant::now());
            self.load_stats(cx);
            self.load_library(true, cx);
            if resume {
                self.refresh_souvenirs(cx);
            } else {
                self.open_souvenirs(cx);
            }
        }
        self.reset_screenshots();
        if let Some(id) = screenshot_target {
            self.request_screenshot(id, screenshot_clear_route);
        }
        if let Some(target) = souvenir_target {
            self.request_souvenir(target, clear_route, cx);
        }
        if !recent {
            self.load_profile(true, cx);
            self.load_badges(cx);
        }
        cx.notify();
    }

    /// The signed-in user's own profile, loaded before it is opened (at
    /// startup and after a sign-in) and kept as a left profile is.
    pub fn prefetch(&mut self, user_id: &str, cx: &mut Context<Self>) {
        // a profile is on screen, or this one is already kept
        if (!self.parked && !self.user_id.is_empty()) || (self.parked && self.user_id == user_id) {
            return;
        }
        self.parked = false;
        self.open(user_id, &[], cx);
        self.stats_task = None;
        self.parked = true;
    }

    /// The kept profile goes (signed out, or another account).
    pub fn forget(&mut self) {
        if std::mem::take(&mut self.parked) {
            self.drop_profile();
        }
    }

    /// Leaving the profile route: the pictures go, except the signed-in
    /// user's own profile, which stays loaded for the next visit.
    pub fn close(&mut self) {
        // the shell closes the page on every other route
        if self.parked {
            return;
        }
        self.stats_task = None;
        self.modals.open = None;
        self.covers.stop_animations();
        self.lightbox.open_id = None;
        self.lightbox.shown.jump(0.0);
        self.lightbox.images.clear();
        self.reset_screenshots();
        if !self.user_id.is_empty()
            && Self::signed_in_user_id().as_deref() == Some(self.user_id.as_str())
        {
            self.parked = true;
            self.covers.trim();
            return;
        }
        self.drop_profile();
    }

    fn drop_profile(&mut self) {
        self.generation += 1;
        self.requested_at = None;
        self.images.clear();
        self.covers = library::Covers::default();
        self.avatar = None;
        self.banner = None;
        self.local_banner = None;
        self.souvenirs.thumbs.clear();
        self.user_id.clear();
        self.profile = None;
    }

    /// The tab on screen: the Library while a requested Screenshots or
    /// Missions tab isn't allowed (its flag not answered yet, or off), and
    /// the tab once its flag allows it; the requested tab is kept for that.
    fn shown_tab(&self) -> Tab {
        match self.tab {
            Tab::Screenshots if !crate::screenshot_ui::enabled() => Tab::Library,
            Tab::Missions if !self.can_show_missions() => Tab::Library,
            tab => tab,
        }
    }

    pub(super) fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if (tab == Tab::Missions && !self.can_show_missions())
            || (tab == Tab::Screenshots && !crate::screenshot_ui::enabled())
        {
            return;
        }
        if self.tab != tab {
            self.covers.stop_animations();
            self.tab_shown_at = Instant::now();
            // the Screenshots tab starts again: a fresh list
            if tab == Tab::Screenshots {
                self.open_screenshots(cx);
            }
            // the Missions tab opens: load the missions, trails and progress
            if tab == Tab::Missions {
                self.open_missions(cx);
            }
        }
        self.tab = tab;
        cx.notify();
    }

    // ---- loading --------------------------------------------------------

    /// Loads the profile. `first` is a newly opened profile, whose reviews
    /// load too; a reload after a friend action or an edit only refreshes the
    /// profile, as the reviews follow the profile's id.
    fn load_profile(&mut self, first: bool, cx: &mut Context<Self>) {
        let api = app::api();
        let (user_id, generation) = (self.user_id.clone(), self.generation);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-load",
            move || {
                // signed in, the request revalidates an expired token (the
                // relation and private fields depend on it)
                let options = if api.is_logged_in() {
                    Options::default()
                } else {
                    Options::public()
                };
                api.get(
                    &format!("/users/{user_id}"),
                    &[("shop", "steam".into()), ("shop", "launchbox".into())],
                    options,
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    match result {
                        Ok(profile) if profile.is_object() => page.on_profile(profile, first, cx),
                        // loaded ahead, off screen: the visit asks again
                        _ if page.parked => page.requested_at = None,
                        // a refresh behind the kept profile: it stays
                        _ if page.profile.is_some() && page.is_me() => {}
                        other => {
                            // a 404 is a profile that doesn't exist
                            if let Err(error) = &other
                                && !matches!(
                                    error,
                                    hydra_core::api::ApiError::Status { status: 404, .. }
                                )
                            {
                                log::error!(target: "renderer", "Failed to load the profile: {error}");
                            }
                            toast::error(tr("user_profile.user_not_found"), cx);
                            cx.emit(NavEvent::Back);
                        }
                    }
                });
            },
        );
    }

    /// After a friend action: the profile again (and the library and stats).
    pub(super) fn reload_pub(&mut self, cx: &mut Context<Self>) {
        self.reload(cx);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.covers.retry_failed();
        self.load_stats(cx);
        self.load_library(true, cx);
        self.load_profile(false, cx);
    }

    fn on_profile(&mut self, profile: Value, first: bool, cx: &mut Context<Self>) {
        // the souvenir upload queue, for the signed-in user's own profile
        let me = app::user_details()
            .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
            .is_some_and(|id| id == text(&profile, "id"));
        crate::souvenir_sync::refresh(me);
        let avatar_url = opt_text(&profile, "profileImageUrl").map(str::to_string);
        let banner_url = opt_text(&profile, "backgroundImageUrl").map(str::to_string);
        let previous_avatar = self
            .profile
            .as_ref()
            .and_then(|p| opt_text(p, "profileImageUrl").map(str::to_string));
        let has_subscription = flag(&profile, "hasActiveSubscription");
        // the prefetch used the stored sort, which
        // may need Hydra Cloud the profile doesn't have.
        let correct_sort = self.requested_sort != Some(self.sort.effective(has_subscription));
        self.profile = Some(profile);
        if first || avatar_url != previous_avatar {
            self.load_avatar(avatar_url, cx);
        }
        let banner_current =
            banner_url.is_some() && banner_url == self.local_banner && self.banner.is_some();
        if !banner_current {
            self.local_banner = None;
            self.load_banner(banner_url, cx);
        }
        if correct_sort {
            self.load_library(true, cx);
        }
        if first {
            self.load_reviews(cx);
        }
        cx.notify();
    }

    fn load_stats(&mut self, cx: &mut Context<Self>) {
        self.stats_request += 1;
        let (api, user_id, platform, request) = (
            app::api(),
            self.user_id.clone(),
            self.platform,
            self.stats_request,
        );
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-stats",
            move || {
                api.get(
                    &format!("/users/{user_id}/stats"),
                    &profile::stats_query(platform),
                    Options::public(),
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.stats_request != request {
                        return;
                    }
                    if let Ok(stats) = result
                        && stats.is_object()
                    {
                        page.stats = Some(stats);
                        cx.notify();
                    }
                });
            },
        );
    }

    pub(super) fn effective_sort(&self) -> Sort {
        match &self.profile {
            Some(p) => self.sort.effective(flag(p, "hasActiveSubscription")),
            // the prefetch: the stored sort as is
            None => self.sort,
        }
    }

    pub(super) fn load_library(&mut self, reset: bool, cx: &mut Context<Self>) {
        let sort = self.effective_sort();
        if reset {
            self.library_request += 1;
            self.library_page = 0;
            self.has_more = true;
            self.loading_library = true;
            self.requested_sort = Some(sort);
        }
        let (api, user_id, platform, request) = (
            app::api(),
            self.user_id.clone(),
            self.platform,
            self.library_request,
        );
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-library",
            move || profile::fetch_library_page(&api, &user_id, 0, platform, Some(sort)),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.library_request != request {
                        return;
                    }
                    page.loaded_sort = Some(sort);
                    match result {
                        Ok(first) => {
                            page.has_more = first.library.len() == profile::LIBRARY_PAGE_SIZE;
                            page.library = first.library;
                            page.pinned = first.pinned;
                            page.custom_games_count = first.custom_games_count;
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "profile library: {error}");
                            page.library.clear();
                            page.pinned.clear();
                            page.has_more = false;
                        }
                    }
                    page.loading_library = false;
                    page.loaded_library = true;
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// The next 48, deduplicated by objectId.
    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.shown_tab() != Tab::Library
            || self.loading_library
            || !self.has_more
            || !self.loaded_library
        {
            return;
        }
        let sort = self.effective_sort();
        self.loading_library = true;
        let next = self.library_page + 1;
        let (api, user_id, platform, request) = (
            app::api(),
            self.user_id.clone(),
            self.platform,
            self.library_request,
        );
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-library-more",
            move || {
                profile::fetch_library_page(
                    &api,
                    &user_id,
                    next * profile::LIBRARY_PAGE_SIZE,
                    platform,
                    Some(sort),
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.library_request != request {
                        return;
                    }
                    page.loading_library = false;
                    match result {
                        Ok(profile::LibraryPage { library, .. }) if !library.is_empty() => {
                            let existing: HashSet<String> =
                                page.library.iter().map(|g| text(g, "objectId")).collect();
                            page.has_more = library.len() == profile::LIBRARY_PAGE_SIZE;
                            page.library.extend(
                                library
                                    .into_iter()
                                    .filter(|g| !existing.contains(&text(g, "objectId"))),
                            );
                            page.library_page = next;
                        }
                        _ => page.has_more = false,
                    }
                    cx.notify();
                });
            },
        );
    }

    fn load_badges(&mut self, cx: &mut Context<Self>) {
        let lang = app::i18n()
            .language()
            .split('-')
            .next()
            .unwrap_or("en")
            .to_string();
        let (api, generation) = (app::api(), self.generation);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-badges",
            move || api.get("/badges", &[("locale", lang)], Options::public()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    if let Ok(Value::Array(badges)) = result {
                        page.badge_catalog = badges;
                        cx.notify();
                    }
                });
            },
        );
    }

    /// The avatar at 96px and its color average for the hero gradient.
    fn load_avatar(&mut self, url: Option<String>, cx: &mut Context<Self>) {
        let Some(url) = url else { return };
        let generation = self.generation;
        let scale = app::scale();
        let weak = cx.entity().downgrade();
        let size = (96.0 * scale).ceil() as u32;
        let (tx, rx) = std::sync::mpsc::channel::<([u8; 4], [u8; 4])>();
        let sent = std::sync::atomic::AtomicBool::new(false);
        crate::images::load_processed_animated(
            url,
            move |img| {
                let img = img.into_rgba8();
                if !sent.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    let average = profile::average_color(img.as_raw());
                    let _ = tx.send(profile::hero_gradient(average));
                }
                crate::anim_image::fill(img, size, size)
            },
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation != generation {
                        return;
                    }
                    if let Ok(colors) = rx.try_recv() {
                        page.hero_colors = colors;
                    }
                    page.avatar = Some(image);
                    cx.notify();
                });
            },
        );
    }

    /// The banner from a picked file, shown while it uploads.
    pub(super) fn show_local_banner(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        self.load_banner(Some(path.to_string_lossy().to_string()), cx);
    }

    fn load_banner(&mut self, url: Option<String>, cx: &mut Context<Self>) {
        let Some(url) = url else {
            self.banner = None;
            return;
        };
        let generation = self.generation;
        let width = (1600.0 * app::scale()).ceil() as u32;
        let weak = cx.entity().downgrade();
        crate::images::load_processed_animated(
            url,
            move |img| crate::anim_image::fit_width(img.into_rgba8(), width),
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.generation == generation {
                        page.banner = Some(image);
                        cx.notify();
                    }
                });
            },
        );
    }

    /// A small remote image (icons, avatars, badges) at `size` CSS px.
    pub(super) fn small_image(
        &mut self,
        url: &str,
        size: f32,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if url.is_empty() {
            return None;
        }
        let key = format!("{size}|{url}");
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::images::load_max_width(
            url.to_string(),
            (size * app::scale()).ceil() as u32,
            move |image, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(slot) = page.images.get_mut(&key) {
                        *slot = Some(image);
                        cx.notify();
                    }
                });
            },
        );
        None
    }

    // ---- actions --------------------------------------------------------

    fn copy_friend_code(&mut self, cx: &mut Context<Self>) {
        let Some(profile) = &self.profile else { return };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text(profile, "id")));
        self.copied = true;
        // each copy's own 1.2s animation: a later copy
        // doesn't push the first one's end back
        cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1200))
                .await;
            let _ = page.update(cx, |page, cx| {
                page.copied = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn open_current_game(&mut self, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            return;
        };
        if self.is_me() {
            let shown = crate::services::games::entity(cx).and_then(|g| g.read(cx).shown.clone());
            let title = app::session(cx)
                .read(cx)
                .running_game
                .as_ref()
                .map(|(t, _)| t.to_string())
                .unwrap_or_default();
            if let Some(key) = shown
                && let Some((shop, object_id)) = key.split_once(':')
            {
                cx.emit(NavEvent::Navigate(format!(
                    "/game/{shop}/{object_id}?title={}",
                    crate::nav::encode(&title)
                )));
            }
            return;
        }
        if let Some(game) = profile.get("currentGame").filter(|g| g.is_object()) {
            cx.emit(NavEvent::Navigate(game_details_path(game)));
        }
    }

    /// A friend action. The writes only run on an explicit click.
    fn friend_action(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let Some(profile) = self.profile.clone() else {
            return;
        };
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        let user_id = text(&profile, "id");
        let relation = profile.get("relation").cloned().unwrap_or(Value::Null);
        let target = hydra_core::profile::friend_action_target(action, &user_id, &relation);
        self.busy = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-friend-action",
            move || {
                hydra_core::profile::friend_action(&api, action, &target).map_err(|e| e.to_string())
            },
            move |result, cx| {
                if result.is_ok() {
                    crate::services::realtime::on_friend_action(action, cx);
                }
                let _ = weak.update(cx, |page, cx| {
                    page.busy = false;
                    match result {
                        Ok(()) if action == "BLOCK" => {
                            toast::success(tr("user_profile.user_blocked_successfully"), cx);
                            cx.emit(NavEvent::Back);
                        }
                        Ok(()) => page.reload(cx),
                        Err(error) => {
                            log::error!(target: "renderer", "friend action {action}: {error}");
                            toast::error(tr("user_profile.try_again"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The gift button: sign in first, else the checkout's /gift page.
    fn gift(&mut self, cx: &mut Context<Self>) {
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        let Some(profile) = &self.profile else { return };
        crate::services::checkout::open_checkout(
            crate::services::checkout::CheckoutOptions::gift_for(&text(profile, "id")),
        );
    }

    // ---- tabs -------------------------------------------------------------

    fn render_tabs(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let souvenirs = self
            .profile
            .as_ref()
            .map(|p| num(p, "souvenirsCount") as i64)
            .unwrap_or(0)
            .max(self.souvenirs.total);
        let mut tabs = vec![
            (Tab::Library, tr("user_profile.library"), 0),
            (
                Tab::Reviews,
                tr("user_profile.user_reviews"),
                self.reviews_total,
            ),
            (Tab::Souvenirs, tr("user_profile.souvenirs"), souvenirs),
        ];
        if crate::screenshot_ui::enabled() {
            tabs.push((
                Tab::Screenshots,
                crate::screenshot_ui::t("tab_title"),
                self.screenshots_count(),
            ));
        }
        if self.can_show_missions() {
            tabs.push((Tab::Missions, tr("user_profile.missions_tab"), 0));
        }
        let shown = self.shown_tab();
        let active = tabs.iter().position(|(t, _, _)| *t == shown).unwrap_or(0);
        if let Some(b) = self.tab_bounds[active].get() {
            let parent = self.tab_bounds[0]
                .get()
                .map(|b| f32::from(b.origin.x))
                .unwrap_or(0.0);
            let x = f32::from(b.origin.x) - parent;
            let w = f32::from(b.size.width);
            if self.tab_w.target() == 0.0 {
                self.tab_x.jump(x);
                self.tab_w.jump(w);
            } else {
                self.tab_x.set(x, now);
                self.tab_w.set(w, now);
            }
        }
        if self.tab_x.running(now) || self.tab_w.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let (ix, iw) = (self.tab_x.value(now), self.tab_w.value(now));
        // the row stays inside the main column (a narrow window used to push
        // the last tab under the rail)
        div()
            .relative()
            .h(px(36.))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme::white(0.1))
            .child(
                div()
                    .h(px(35.))
                    .flex()
                    .gap(px(8.))
                    .children(
                        tabs.into_iter()
                            .enumerate()
                            .map(|(i, (tab, label, count))| {
                                let is_active = tab == shown;
                                let cell = self.tab_bounds[i].clone();
                                div()
                                    .id(SharedString::from(format!("profile-tab-{}", tab.as_str())))
                                    .map(crate::components::focus::keyboard_button)
                                    .relative()
                                    .h_full()
                                    .px(px(16.))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .cursor_pointer()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_active {
                                        hex(theme::MUTED)
                                    } else {
                                        hex(theme::SUBTLE)
                                    })
                                    // button.profile-content__tab {--active}
                                    .map(|d| {
                                        let slot = if is_active {
                                            crate::custom_theme::slot::PROFILE_TAB_ACTIVE
                                        } else {
                                            crate::custom_theme::slot::PROFILE_TAB
                                        };
                                        crate::custom_theme::apply::text(
                                            crate::custom_theme::apply::surface(d, slot, 0.),
                                            slot,
                                        )
                                    })
                                    .transitions(|t| {
                                        crate::custom_theme::apply::eased(
                                            {
                                                t.text_color(gpui::MotionDurationExt::with_easing(
                                                    gpui::millis(200),
                                                    theme::ease,
                                                ))
                                            },
                                            crate::custom_theme::slot::PROFILE_TAB,
                                        )
                                    })
                                    .when(!is_active, |d| {
                                        d.hover(|s| {
                                            crate::custom_theme::apply::hover(
                                                s.text_color(hex(theme::BODY)),
                                                crate::custom_theme::slot::PROFILE_TAB,
                                            )
                                        })
                                    })
                                    .on_click(
                                        cx.listener(move |page, _, _, cx| page.set_tab(tab, cx)),
                                    )
                                    .child(label)
                                    .when(count > 0, |d| {
                                        // __tab-badge: weight 600, line-height 1
                                        d.child(
                                            div()
                                                .h(px(18.))
                                                .min_w(px(18.))
                                                .px(px(4.))
                                                .rounded_full()
                                                .bg(theme::white(0.15))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(theme::TINY_SIZE))
                                                .line_height(gpui::relative(1.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme::white(0.9))
                                                .child(count.to_string()),
                                        )
                                    })
                                    .child(
                                        canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                                            .absolute()
                                            .inset_0(),
                                    )
                            }),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(px(33.))
                    .left(px(ix))
                    .w(px(iw))
                    .h(px(2.))
                    .bg(hex(0xffffff))
                    // div.profile-content__tab-underline (its width follows
                    // the active tab)
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::PROFILE_TAB_UNDERLINE,
                                0.,
                            ),
                            crate::custom_theme::slot::PROFILE_TAB_UNDERLINE,
                            crate::custom_theme::apply::BoxProps {
                                height: true,
                                ..Default::default()
                            },
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for ProfilePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.covers.drop_retired(window);
        // ?souvenir=: its page loaded, the lightbox opens
        if let Some(id) = self.souvenirs.pending_open.take() {
            self.open_souvenir(id, window, cx);
        }
        let now = Instant::now();
        let loaded = self.profile.is_some();
        let me = self.is_me();
        let locked = self
            .profile
            .as_ref()
            .is_some_and(|p| profile::is_locked(p, me));
        let page_w = self.scroll.viewport_width();
        let has_games = !self.library.is_empty() || !self.pinned.is_empty();
        let friends = self
            .profile
            .as_ref()
            .and_then(|p| p.get("friends"))
            .and_then(Value::as_array)
            .map(|f| !f.is_empty())
            .unwrap_or(false);
        let show_rail =
            loaded && (has_games || friends || me || self.profile_gamification().is_some());
        // $page-rail-width: clamp(280px, 28%, 380px) of the section's content box
        let rail_w = (0.28 * (page_w - 48.0)).clamp(280.0, 380.0);
        let main_w = (page_w - 48.0 - if show_rail { rail_w + 24.0 } else { 0.0 }).max(0.0);
        let hero = self.render_hero(now, window, cx);
        let mut column = div().flex().flex_col().child(hero);
        if loaded && locked {
            column = column.child(
                div()
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .mb(px(16.))
                            .size(px(60.))
                            .rounded_full()
                            .bg(theme::white(0.06))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon("lock-24"))
                                    .size(px(24.))
                                    .text_color(hex(theme::MUTED)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(tr("user_profile.locked_profile")),
                    ),
            );
        } else if loaded {
            let tabs = self.render_tabs(now, window, cx);
            // the missions tab swaps the rail for its sidebar (once the
            // progress loaded); the other tabs keep the rail
            let rail = if self.tab == Tab::Missions && self.can_show_missions() {
                self.render_missions_rail(now, window, cx)
            } else if show_rail {
                Some(self.render_rail(now, window, cx))
            } else {
                None
            };
            let body: AnyElement = match self.shown_tab() {
                Tab::Library => self.render_library(main_w, now, window, cx),
                Tab::Reviews => self.render_reviews(now, window, cx),
                Tab::Souvenirs => self.render_souvenirs(main_w, now, window, cx),
                Tab::Screenshots => self.render_screenshots(main_w, now, window, cx),
                Tab::Missions => self.render_missions(main_w, now, window, cx),
            };
            column = column.child(
                // section.profile-content__section
                div()
                    .p(px(24.))
                    .flex()
                    .items_start()
                    .gap(px(24.))
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::PROFILE_CONTENT,
                            0.,
                        )
                    })
                    .child(
                        div()
                            .w(px(main_w))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .child(tabs)
                            .child(div().h(px(16.)))
                            .child(body),
                    )
                    .when_some(rail, |d, rail| {
                        d.child(div().w(px(rail_w)).flex_none().child(rail))
                    }),
            );
        }
        // near the end: the next library page
        let max = self.scroll.max();
        let offset = self.scroll.offset(now);
        if max > 0.0
            && offset + self.scroll.viewport_height() >= (max + self.scroll.viewport_height()) * 0.9
        {
            if self.shown_tab() == Tab::Souvenirs {
                self.load_more_souvenirs(cx);
            } else if self.shown_tab() == Tab::Screenshots {
                self.load_more_screenshots(cx);
            } else {
                self.load_more(cx);
            }
        }
        let body = self.scroll.render(now, window, column);
        let _ = SharedString::default();
        let lightbox = self.render_lightbox(now, window, cx);
        let modals = self.render_modals(now, window, cx);
        let edit = self.render_edit(now, window, cx);
        div()
            .id("profile-page")
            .size_full()
            .text_size(px(theme::BODY_SIZE))
            .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
            .children(lightbox)
            .children(modals)
            .children(edit)
    }
}

/// Relation for the hero's buttons.
pub(super) fn relation_of(page: &ProfilePage) -> Option<Relation> {
    let me = page.is_me();
    page.profile.as_ref().map(|p| profile::relation(p, me))
}
