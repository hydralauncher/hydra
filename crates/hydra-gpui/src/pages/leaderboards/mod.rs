//! pages/leaderboards: the viewer's races of the week.
//! The week header with the reset countdown and the scope selector, the rail
//! of boards (`side.rs`: the metric boards, the viewer's games, the stats
//! item), one board as a race (`board.rs`: the face-off, what it takes to
//! pass, the ranking around the two) and the stats tab with the badges
//! (`stats.rs`). The page needs an account: signed out, it asks to sign in.

mod board;
mod side;
mod stats;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, RenderImage,
    ScrollWheelEvent, SharedString, Styled, Task, Window, div, px,
};
use hydra_core::leaderboards::{self as lb, Board, Metric, MyGame, Request, ValueType};
use hydra_core::rival::{self, Bundle, Race, RaceKind};
use hydra_i18n::Arg;
use serde_json::Value;

use crate::anim_image::{Picture, fill};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::services::features;
use crate::services::leaderboards::{self as api, FetchError};
use crate::theme::{self, hex};

const SCOPE_STORAGE_KEY: &str = "leaderboard-scope";
/// Friends first: it is the scope the page opens on.
pub(crate) const SCOPES: [&str; 2] = ["friends", "global"];
const BUNDLE_PATH: &str = "/leaderboards";
const LEADERBOARD_REPORTS: &str = "LEADERBOARD_REPORTS";
const REPORT_DESCRIPTION_MAX_LENGTH: usize = 255;
const RATE_LIMITED_ERROR: &str = "user/report-rate-limited";
const GLOBAL_LEADERBOARDS: &str = "GLOBAL_LEADERBOARDS";
const LEADER_BADGES: &str = "LEADERBOARD_BADGES";
const COUNTDOWN_TICK: Duration = Duration::from_secs(30);
const WEEK_END_RETRY_BASE_MS: i64 = 30_000;
const WEEK_END_RETRY_MAX_MS: i64 = 5 * 60_000;
/// .leaderboards-rival__rail
const RAIL_WIDTH: f32 = 336.0;
const KEEP_CLOSED_BYTES: usize = 16 * 1024 * 1024;
/// Games whose art fills the header of a board that is not about one game.
const ART_GAMES: usize = 5;

/// The friends ranking opens first until the viewer picks a scope.
fn stored_scope() -> String {
    app::storage_get(SCOPE_STORAGE_KEY)
        .filter(|scope| SCOPES.contains(&scope.as_str()))
        .unwrap_or_else(|| "friends".into())
}

/// What the page opens with (the week's boards and the viewer's games for
/// the stored scope), asked ahead through the response cache: at startup and
/// when the pointer reaches the sidebar item. Requests already answered in
/// the last 60s, or on their way, are not sent again. `HYDRA_PREFETCH=0`
/// turns it off.
pub fn prefetch(cx: &mut gpui::App) {
    if std::env::var("HYDRA_PREFETCH").is_ok_and(|v| v == "0")
        || !features::enabled(GLOBAL_LEADERBOARDS)
        || api::attribution_pending()
        || !app::session(cx).read(cx).signed_in
    {
        return;
    }
    let scope = stored_scope();
    api::fetch(&rival::my_games_request(&scope), |_, _| {}, cx);
    api::fetch(&rival::bundle_request(&scope), |_, _| {}, cx);
}

/// A resource's state: the request it is for, its data and flags.
pub(super) struct Res<T> {
    key: String,
    data: Option<T>,
    loading: bool,
    error: bool,
}

impl<T> Default for Res<T> {
    fn default() -> Self {
        Res {
            key: String::new(),
            data: None,
            loading: false,
            error: false,
        }
    }
}

/// The title and art of a game that a link opened and the viewer's list of
/// games does not have.
#[derive(Clone, Default)]
struct GameAssets {
    title: String,
    cover: Option<String>,
    hero: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Pic {
    Avatar,
    /// The 96px faces of a race.
    Face,
    /// 960x112
    Row,
    /// 960x240
    Header,
    /// 88x128
    Cover,
    /// a game icon on a badge's 44px cover
    Icon,
}

/// A board of the rail: a metric of the week, or one of the viewer's games.
pub(super) struct RailItem {
    pub key: String,
    pub title: String,
    pub metric: Metric,
    pub game: Option<MyGame>,
    /// None while the board loads, and when the value is unknown.
    pub value: Option<f64>,
    pub race: Option<Race>,
}

/// The rail and the board it has open, for one frame.
pub(super) struct View {
    pub items: Vec<RailItem>,
    pub open_key: Option<String>,
    pub open_item: Option<usize>,
    /// The open board's game (shop, object id), listed in the rail or linked.
    pub open_game: Option<(String, String)>,
    /// The board where the viewer is closest to moving up.
    pub closest: Option<usize>,
    pub seconds_left: f64,
}

impl View {
    /// The open board's metric: a game board ranks playtime.
    pub fn metric(&self) -> Metric {
        self.open_item
            .map(|index| self.items[index].metric.clone())
            .unwrap_or_else(game_metric)
    }
}

fn game_metric() -> Metric {
    Metric {
        id: rival::GAME_METRIC.into(),
        value_type: ValueType::Duration,
        label: rival::GAME_METRIC.into(),
    }
}

/// The art of a board that is not about one game: the week's games side by
/// side, composed into one image off the UI thread.
#[derive(Default)]
struct Art {
    key: String,
    image: Option<Arc<RenderImage>>,
    wanted: String,
    /// Replaced images, to drop from the GPU atlas at the next frame.
    stale: Vec<Arc<RenderImage>>,
}

struct HeldPicture {
    picture: Option<Picture>,
    drawn: u64,
    landing: Option<u64>,
}

impl HeldPicture {
    fn bytes(&self) -> usize {
        self.picture.as_ref().map_or(0, |picture| {
            let size = picture.size();
            size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4
        })
    }
}

pub struct LeaderboardsPage {
    open: bool,
    last_link: String,
    // what the viewer asked for
    tab: String,
    metric: Option<String>,
    scope: String,
    selected_game: Option<String>,
    linked: Option<(String, String)>,
    /// A link or a click picked the board; until then the closest race opens.
    picked: bool,
    /// The board ("key:scope") whose whole ranking the viewer asked for.
    expanded: Option<String>,
    // data
    rival: Res<Bundle>,
    metrics: Res<Vec<Metric>>,
    game_metrics: Res<Vec<Metric>>,
    games: Res<Vec<MyGame>>,
    last_games: Option<Vec<MyGame>>,
    game_board: Res<Board>,
    full_board: Res<Board>,
    global_rival: Res<Bundle>,
    global_game: Res<Board>,
    assets: HashMap<String, Option<GameAssets>>,
    activity: Res<lb::PlayActivity>,
    friends: Res<Vec<lb::FriendStreak>>,
    badges: Res<lb::Badges>,
    /// main requests the API rejected with a 400 this session
    rejected: std::collections::HashSet<String>,
    friends_visible: usize,
    badges_expanded: bool,
    heat_hover: Option<usize>,
    /// The heatmap tip's label and its measured width (it is placed by it).
    heat_tip_w: std::rc::Rc<std::cell::RefCell<(String, f32)>>,
    heat_bounds: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    friends_scroll: ScrollArea,
    // view state
    last_period: Option<(Option<String>, Option<String>)>,
    week_clock: i64,
    week_key: String,
    countdown: Option<Task<()>>,
    countdown_end: i64,
    next_attempt: i64,
    attempts: u32,
    images: HashMap<String, HeldPicture>,
    frame: u64,
    landing_frame: Option<u64>,
    art: Art,
    /// The face-off on screen and when it entered (the entry motion).
    enter: Option<(String, Instant)>,
    /// The open game and whether it can be launched from here.
    playable: Option<(String, bool)>,
    /// The ranking's top edge in the window (last frame): a whole ranking
    /// builds only the rows near the viewport.
    list_top: std::rc::Rc<std::cell::Cell<Option<f32>>>,
    scroll: ScrollArea,
    started: Instant,
}

impl gpui::EventEmitter<NavEvent> for LeaderboardsPage {}

// ---- strings ------------------------------------------------------------

fn tr_s(key: &str) -> String {
    app::i18n().t(key)
}

fn tr_count(key: &str, count: f64, args: &[(&str, Arg)]) -> String {
    app::i18n().t_count(key, count, args)
}

/// `t(key, { defaultValue })`: i18next returns the key without its namespace
/// when nothing matches.
fn or_default(key: &str, value: String, default: impl FnOnce() -> String) -> String {
    let bare = key.split_once('.').map(|(_, k)| k).unwrap_or(key);
    if value == bare { default() } else { value }
}

fn number(value: f64) -> String {
    app::i18n().format_number(value)
}

pub(super) fn metric_label(metric: &Metric) -> String {
    let key = format!("leaderboards.metric_{}", metric.id);
    or_default(&key, tr_s(&key), || metric.label.clone())
}

pub(super) fn format_value(metric: &Metric, value: f64) -> String {
    match metric.value_type {
        ValueType::Duration => {
            let (unit, amount) = lb::duration_parts(value, lb::MAX_MINUTES_TO_SHOW_IN_PLAYTIME);
            app::i18n().t_with(
                &format!("leaderboards.value_{unit}"),
                &[("amount", number(amount).into())],
            )
        }
        ValueType::Days => tr_count("leaderboards.days_count", value, &[]),
        ValueType::Count => {
            let amount = number(value);
            let key = format!("leaderboards.value_{}", metric.id);
            let text = tr_count(&key, value, &[("amount", amount.clone().into())]);
            or_default(&key, text, || amount)
        }
    }
}

pub(super) fn ordinal(rank: u32) -> String {
    app::i18n().t_with(
        "leaderboards.ordinal",
        &[("rank", number(rank as f64).into())],
    )
}

/// The metric's line icon.
pub(crate) fn metric_icon(metric: &str) -> SharedString {
    match metric {
        "playtime" | "games" | "friends" | "achievements" | "souvenirs" | "streak" | "sessions"
        | "reviews" => icon(&format!("metric-{metric}")),
        _ => icon("metric-default"),
    }
}

// ---- the text of a race ---------------------------------------------------

/// Hours and minutes: a gap of 20 minutes must not read as "0.3 h".
pub(super) fn duration(seconds: f64) -> String {
    let total = (seconds / 60.0).round().max(1.0) as i64;
    let (hours, minutes) = (total / 60, total % 60);
    let i18n = app::i18n();
    if hours == 0 {
        return i18n.t_with(
            "leaderboards.duration_minutes",
            &[("minutes", minutes.to_string().into())],
        );
    }
    if minutes == 0 {
        return i18n.t_with(
            "leaderboards.value_hours",
            &[("amount", number(hours as f64).into())],
        );
    }
    i18n.t_with(
        "leaderboards.duration_hours_minutes",
        &[
            ("hours", number(hours as f64).into()),
            ("minutes", minutes.to_string().into()),
        ],
    )
}

pub(super) fn rival_title(metric: &Metric) -> String {
    if metric.id == "games" {
        tr_s("leaderboards.rival_games_played")
    } else {
        metric_label(metric)
    }
}

pub(super) fn rival_value(metric: &Metric, amount: f64) -> String {
    if metric.value_type == ValueType::Duration {
        duration(amount)
    } else {
        format_value(metric, amount)
    }
}

/// An amount inside a sentence, which names the unit the board leaves out.
pub(super) fn rival_amount(metric: &Metric, gap: f64) -> String {
    if metric.value_type == ValueType::Duration {
        return duration(gap);
    }
    let key = format!("leaderboards.insight_amount_{}", metric.id);
    let text = tr_count(&key, gap, &[("amount", number(gap).into())]);
    or_default(&key, text, || format_value(metric, gap))
}

pub(super) fn rival_unit(metric: &Metric, count: f64) -> String {
    if metric.id == rival::STREAK_METRIC {
        return tr_count("leaderboards.days_unit", count, &[]);
    }
    let key = format!("leaderboards.rival_unit_{}", metric.id);
    or_default(&key, tr_count(&key, count, &[]), String::new)
}

/// Where the viewer stands: "#4 of 12 friends", "Top 3% of 5,000 players".
pub(super) fn place(race: &Race, scope: &str) -> String {
    let total: Arg = number(race.total).into();
    let rank: Arg = number(race.rank as f64).into();
    let i18n = app::i18n();
    if scope == "friends" {
        return i18n.t_with(
            "leaderboards.rival_place_friends",
            &[("rank", rank), ("total", total)],
        );
    }
    match race.top_percent {
        Some(percent) => i18n.t_with(
            "leaderboards.rival_place_top",
            &[("percent", number(percent).into()), ("total", total)],
        ),
        None => i18n.t_with(
            "leaderboards.rival_place_players",
            &[("rank", rank), ("total", total)],
        ),
    }
}

/// The race in one line (the rail): "20 min behind Ana".
pub(super) fn race_line(race: &Race, metric: &Metric) -> String {
    let gap: Arg = rival_amount(metric, race.gap).into();
    let name: Arg = race
        .rival
        .as_ref()
        .and_then(|rival| rival.user.as_ref())
        .map(|user| app::collapse_spaces(&user.display_name))
        .unwrap_or_default()
        .into();
    let i18n = app::i18n();
    match race.kind {
        RaceKind::Alone => tr_s("leaderboards.rival_race_alone"),
        RaceKind::Unranked => {
            let key = format!("leaderboards.insight_unranked_{}", metric.id);
            or_default(&key, tr_s(&key), || tr_s("leaderboards.insight_unranked"))
        }
        RaceKind::Outside => i18n.t_with("leaderboards.rival_race_outside", &[("amount", gap)]),
        RaceKind::Tie => i18n.t_with("leaderboards.rival_race_tied", &[("name", name)]),
        RaceKind::Lead => i18n.t_with(
            "leaderboards.rival_race_ahead",
            &[("amount", gap), ("name", name)],
        ),
        RaceKind::Behind => i18n.t_with(
            "leaderboards.rival_race_behind",
            &[("amount", gap), ("name", name)],
        ),
        RaceKind::Solo => String::new(),
    }
}

impl LeaderboardsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.observe(&app::session(cx), |page: &mut Self, _, cx| {
            page.ensure_loaded(cx);
            cx.notify();
        })
        .detach();
        LeaderboardsPage {
            open: false,
            last_link: String::new(),
            tab: "ranking".into(),
            metric: None,
            scope: "friends".into(),
            selected_game: None,
            linked: None,
            picked: false,
            expanded: None,
            rival: Res::default(),
            metrics: Res::default(),
            game_metrics: Res::default(),
            games: Res::default(),
            last_games: None,
            game_board: Res::default(),
            full_board: Res::default(),
            global_rival: Res::default(),
            global_game: Res::default(),
            assets: HashMap::new(),
            activity: Res::default(),
            friends: Res::default(),
            badges: Res::default(),
            rejected: Default::default(),
            friends_visible: lb::FRIEND_STREAK_PAGE_SIZE,
            badges_expanded: false,
            heat_hover: None,
            heat_tip_w: Default::default(),
            heat_bounds: Default::default(),
            friends_scroll: ScrollArea::new(),
            last_period: None,
            week_clock: 0,
            week_key: String::new(),
            countdown: None,
            countdown_end: 0,
            next_attempt: 0,
            attempts: 0,
            images: HashMap::new(),
            frame: 0,
            landing_frame: None,
            art: Art::default(),
            enter: None,
            playable: None,
            list_top: Default::default(),
            scroll: ScrollArea::new(),
            started: Instant::now(),
        }
    }

    fn signed_in(cx: &gpui::App) -> bool {
        app::session(cx).read(cx).signed_in
    }

    /// The /leaderboards route (tab, shop, objectId, scope, metric, source).
    pub fn open(&mut self, params: &[(String, String)], cx: &mut Context<Self>) {
        let link = params
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let was_open = std::mem::replace(&mut self.open, true);
        if was_open && self.last_link == link {
            return;
        }
        self.last_link = link;
        if features::loaded() && !features::enabled(GLOBAL_LEADERBOARDS) {
            cx.emit(NavEvent::Navigate("/".into()));
            return;
        }
        let param = |name: &str| {
            params
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
                .filter(|v| !v.is_empty())
        };
        let tab = param("tab").filter(|t| lb::TABS.contains(&t.as_str()));
        let linked = match (param("shop"), param("objectId")) {
            (Some(shop), Some(object_id)) => Some((shop, object_id)),
            _ => None,
        };
        let scope = param("scope").filter(|p| SCOPES.contains(&p.as_str()));
        let metric = param("metric");
        let source = param("source");
        // a link picks the board; without one, the closest race opens
        let picks = tab.is_some() || metric.is_some();
        if !was_open {
            // a fresh page
            self.tab = tab.clone().unwrap_or_else(|| "ranking".into());
            self.metric = if linked.is_some() {
                None
            } else {
                metric.clone()
            };
            self.scope = scope.clone().unwrap_or_else(stored_scope);
            self.selected_game = linked.as_ref().map(|(shop, id)| lb::game_key(shop, id));
            self.picked = picks;
            self.expanded = None;
            self.enter = None;
            self.playable = None;
            self.list_top.set(None);
            self.week_clock = app::now_ms();
            self.week_key.clear();
            self.last_period = None;
            self.reset_view();
            // a remount reads the cache again (60s), else asks the API
            for key in [
                &mut self.rival.key,
                &mut self.game_metrics.key,
                &mut self.games.key,
                &mut self.game_board.key,
                &mut self.full_board.key,
                &mut self.global_rival.key,
                &mut self.global_game.key,
                &mut self.activity.key,
                &mut self.friends.key,
                &mut self.badges.key,
            ] {
                key.clear();
            }
            self.last_games = None;
            self.scroll.reset();
            self.started = Instant::now();
        } else {
            // the effects that follow the URL while the page is open
            if let Some(m) = &metric
                && linked.is_none()
            {
                self.metric = Some(m.clone());
            }
            if let Some(scope) = &scope {
                self.scope = scope.clone();
            }
            if let Some(tab) = &tab {
                self.tab = tab.clone();
            }
            if let Some((shop, id)) = &linked {
                self.selected_game = Some(lb::game_key(shop, id));
            }
            self.picked |= picks;
        }
        self.linked = linked.clone();
        // the board a notification opened is
        // loaded again, with its source
        if let (Some(source), Some(_)) = (source, &metric) {
            let request = match &linked {
                Some((shop, object_id)) => rival::game_request(shop, object_id, &self.scope),
                None => rival::bundle_request(&self.scope),
            };
            api::attribute(
                match &linked {
                    Some(_) => request.path.clone(),
                    None => BUNDLE_PATH.into(),
                },
                scope.clone().unwrap_or_else(|| "global".into()),
                "week".into(),
                source,
            );
            api::evict(&request);
            self.rival.key.clear();
            self.game_board.key.clear();
        }
        self.ensure_loaded(cx);
        cx.notify();
    }

    /// The page left the screen.
    pub fn close(&mut self) {
        self.open = false;
        self.countdown = None;
        self.trim_images();
    }

    fn trim_images(&mut self) {
        let (frame, landing) = (self.frame, self.landing_frame);
        let on_screen = |held: &HeldPicture| {
            held.drawn == frame || (held.landing.is_some() && held.landing == landing)
        };
        let mut others: Vec<(u64, usize)> = self
            .images
            .values()
            .filter(|held| held.picture.is_some() && !on_screen(held))
            .map(|held| (held.drawn, held.bytes()))
            .collect();
        others.sort_unstable_by_key(|(drawn, _)| std::cmp::Reverse(*drawn));
        let mut bytes = 0;
        let oldest = others
            .iter()
            .take_while(|(_, size)| {
                bytes += size;
                bytes <= KEEP_CLOSED_BYTES
            })
            .last()
            .map(|(drawn, _)| *drawn);
        self.images.retain(|_, held| {
            held.picture.is_none()
                || on_screen(held)
                || oldest.is_some_and(|oldest| held.drawn >= oldest)
        });
    }

    fn reset_view(&mut self) {
        self.friends_visible = lb::FRIEND_STREAK_PAGE_SIZE;
        self.badges_expanded = false;
        self.friends_scroll.reset();
    }

    // ---- loading --------------------------------------------------------

    /// Loads `request` into the resource `slot` picks, keeping the answer
    /// only while the slot still wants that request.
    fn load<T: 'static>(
        &mut self,
        request: Request,
        slot: fn(&mut Self) -> &mut Res<T>,
        normalize: fn(&Value) -> Option<T>,
        cx: &mut Context<Self>,
    ) {
        self.load_with(request, slot, normalize, None, cx);
    }

    /// `load` with a fallback: a 400 is retried once with it and remembered
    /// for the session.
    fn load_with<T: 'static>(
        &mut self,
        request: Request,
        slot: fn(&mut Self) -> &mut Res<T>,
        normalize: fn(&Value) -> Option<T>,
        fallback: Option<(Request, fn(&Value) -> Option<T>)>,
        cx: &mut Context<Self>,
    ) {
        let key = request.key(api::account_id().as_deref());
        let rejected = self.rejected.contains(&key);
        let res = slot(self);
        if res.key == key && (res.data.is_some() || res.loading || res.error) {
            return;
        }
        if res.key != key {
            res.data = None;
        }
        // an answer past its 60s shows while the new one loads
        if res.data.is_none() {
            res.data = api::peek_stale(&request).and_then(|v| normalize(&v));
        }
        res.key = key.clone();
        res.loading = res.data.is_none();
        res.error = false;
        let weak = cx.entity().downgrade();
        let settle = move |data: Option<T>, cx: &mut gpui::App| {
            let _ = weak.update(cx, |page: &mut Self, cx| {
                let res = slot(page);
                if res.key != key {
                    return;
                }
                res.loading = false;
                // a refresh that failed keeps the answer on screen
                if data.is_some() || res.data.is_none() {
                    res.error = data.is_none();
                    res.data = data;
                }
                if let Some(games) = page.games.data.clone() {
                    page.last_games = Some(games);
                }
                page.ensure_loaded(cx);
                cx.notify();
            });
        };
        let settle: Box<dyn FnOnce(Option<T>, &mut gpui::App)> = Box::new(settle);
        fn run_fallback<T: 'static>(
            fallback: (Request, fn(&Value) -> Option<T>),
            settle: Box<dyn FnOnce(Option<T>, &mut gpui::App)>,
            cx: &mut gpui::App,
        ) {
            let (request, normalize) = fallback;
            api::fetch(
                &request,
                move |result, cx| settle(result.ok().and_then(|v| normalize(&v)), cx),
                cx,
            );
        }
        if rejected && let Some(fallback) = fallback {
            run_fallback(fallback, settle, cx);
            return;
        }
        let evict = request.clone();
        let main_key = request.key(api::account_id().as_deref());
        let weak = cx.entity().downgrade();
        api::fetch(
            &request,
            move |result, cx| match result {
                Ok(value) => {
                    let data = normalize(&value);
                    if data.is_none() {
                        api::evict(&evict);
                    }
                    settle(data, cx)
                }
                Err(FetchError::BadRequest) if fallback.is_some() => {
                    let _ = weak.update(cx, |page, _| {
                        page.rejected.insert(main_key);
                    });
                    if let Some(fallback) = fallback {
                        run_fallback(fallback, settle, cx);
                    }
                }
                Err(_) => settle(None, cx),
            },
            cx,
        );
    }

    /// The requests the view depends on; the ones already made stay as they
    /// are. Signed out, the page asks for nothing.
    fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.open || !Self::signed_in(cx) {
            return;
        }
        let scope = self.scope.clone();
        self.load(
            rival::my_games_request(&scope),
            |s| &mut s.games,
            lb::normalize_my_games,
            cx,
        );
        self.load(
            rival::bundle_request(&scope),
            |s| &mut s.rival,
            rival::normalize_bundle,
            cx,
        );
        // the races request also carries the metric catalogue
        self.metrics = Res {
            key: self.rival.key.clone(),
            data: self.rival.data.as_ref().map(|b| b.metrics.clone()),
            loading: self.rival.loading,
            error: self.rival.error,
        };
        if self.effective_tab() != "stats" {
            self.load_open_board(cx);
            return;
        }
        self.load_with(
            Request::new(
                "/users/me/play-activity",
                &[("weeks", lb::PLAY_ACTIVITY_WEEKS.to_string())],
                true,
            ),
            |s| &mut s.activity,
            |v| lb::normalize_play_activity(v, lb::PLAY_ACTIVITY_WEEKS),
            Some((
                Request::new(
                    "/users/me/play-activity",
                    &[("weeks", lb::PLAY_ACTIVITY_FALLBACK_WEEKS.to_string())],
                    true,
                ),
                |v| lb::normalize_play_activity(v, lb::PLAY_ACTIVITY_FALLBACK_WEEKS),
            )),
            cx,
        );
        self.load(
            Request::new("/users/me/friends/streaks", &[], true),
            |s| &mut s.friends,
            lb::normalize_friend_streaks,
            cx,
        );
        if features::enabled(LEADER_BADGES) {
            self.load(
                lb::metrics_request("game"),
                |s| &mut s.game_metrics,
                lb::normalize_metrics,
                cx,
            );
            self.load(
                Request::new("/users/me/leaderboard-badges", &[], true),
                |s| &mut s.badges,
                lb::normalize_badges,
                cx,
            );
        }
    }

    /// What the open board needs beyond the rail's requests: a game's own
    /// board, the whole ranking once asked for, and the viewer's place among
    /// all players on a board without friends.
    fn load_open_board(&mut self, cx: &mut Context<Self>) {
        let view = self.view();
        let scope = self.scope.clone();
        let game = view.open_game.clone();
        match &game {
            Some((shop, object_id)) => {
                self.load(
                    rival::game_request(shop, object_id, &scope),
                    |s| &mut s.game_board,
                    lb::normalize_board,
                    cx,
                );
                if view.open_item.is_none() {
                    self.load_assets(shop, object_id, cx);
                }
            }
            None => self.game_board = Res::default(),
        }
        // the whole ranking belongs to the board it was asked on
        if self.expanded != self.board_key(&view) {
            self.expanded = None;
        }
        if self.expanded.is_some() {
            self.load(
                self.full_request(&view),
                |s| &mut s.full_board,
                lb::normalize_board,
                cx,
            );
        } else {
            self.full_board = Res::default();
        }
        let alone = self
            .open_race(&view)
            .is_some_and(|race| race.kind == RaceKind::Alone);
        if !alone {
            return;
        }
        match &game {
            Some((shop, object_id)) => self.load(
                rival::game_request(shop, object_id, "global"),
                |s| &mut s.global_game,
                lb::normalize_board,
                cx,
            ),
            None => self.load(
                rival::bundle_request("global"),
                |s| &mut s.global_rival,
                rival::normalize_bundle,
                cx,
            ),
        }
    }

    /// The game's assets: the shop assets cache (8 hours), else the API.
    fn load_assets(&mut self, shop: &str, object_id: &str, cx: &mut Context<Self>) {
        let key = lb::game_key(shop, object_id);
        if self.assets.contains_key(&key) {
            return;
        }
        self.assets.insert(key.clone(), None);
        let (db, api) = (app::db(), app::api());
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "leaderboards-assets",
            move || {
                let db_key = hydra_db::keys::game(&shop, &object_id);
                let cached: Option<Value> = db.get_in(hydra_db::keys::GAME_SHOP_ASSETS, &db_key);
                // the stale cache when the API fails
                let assets = crate::services::game_assets::get_game_assets(
                    &db, &api, &shop, &object_id, false,
                )
                .map(Value::Object)
                .or(cached);
                let text = |v: &Value, k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
                assets.map(|a| GameAssets {
                    title: text(&a, "title").unwrap_or_default(),
                    cover: text(&a, "coverImageUrl"),
                    hero: text(&a, "libraryHeroImageUrl"),
                })
            },
            move |parsed, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.assets.insert(key, Some(parsed.unwrap_or_default()));
                    cx.notify();
                });
            },
        );
    }

    // ---- derived view state ---------------------------------------------

    fn shown_games(&self) -> Vec<MyGame> {
        self.games
            .data
            .clone()
            .or_else(|| {
                if self.games.loading {
                    self.last_games.clone()
                } else {
                    None
                }
            })
            .unwrap_or_default()
    }

    /// Without a game to show, a link to the games falls back to the metrics.
    fn effective_tab(&self) -> String {
        let has_no_game =
            self.linked.is_none() && !self.games.loading && self.shown_games().is_empty();
        if self.tab == "games" && has_no_game {
            return "ranking".into();
        }
        self.tab.clone()
    }

    fn ranking_metric(&self) -> Option<Metric> {
        let metrics = self.metrics.data.as_ref()?;
        metrics
            .iter()
            .find(|m| Some(&m.id) == self.metric.as_ref())
            .or(metrics.first())
            .cloned()
    }

    /// The viewer's (rank, value) on each metric's board of the week: the
    /// same places as the rail, where tied players share the better one.
    /// None until the boards load.
    pub(super) fn standings(&self) -> Option<HashMap<String, (u32, f64)>> {
        let bundle = self.rival.data.as_ref()?;
        Some(
            bundle
                .metrics
                .iter()
                .filter_map(|metric| {
                    let race = rival::board_race(
                        bundle.boards.get(&metric.id),
                        &self.scope,
                        &metric.id,
                        metric.value_type == ValueType::Duration,
                        0.0,
                    )?;
                    (race.kind != RaceKind::Unranked)
                        .then(|| (metric.id.clone(), (race.rank, race.value)))
                })
                .collect(),
        )
    }

    /// The rail's boards with their races, and the one that is open.
    pub(super) fn view(&self) -> View {
        let (_, end) = self.week_span();
        let seconds_left = ((end - app::now_ms()) as f64 / 1000.0).max(0.0);
        let scope = self.scope.as_str();
        let bundle = self.rival.data.as_ref();
        let mut items: Vec<RailItem> = self
            .metrics
            .data
            .iter()
            .flatten()
            .map(|metric| {
                let board = bundle.and_then(|b| b.boards.get(&metric.id));
                RailItem {
                    key: format!("metric:{}", metric.id),
                    title: rival_title(metric),
                    metric: metric.clone(),
                    game: None,
                    value: board.and_then(|b| b.viewer).map(|v| v.value),
                    race: rival::board_race(
                        board,
                        scope,
                        &metric.id,
                        metric.value_type == ValueType::Duration,
                        seconds_left,
                    ),
                }
            })
            .collect();
        let metric_count = items.len();
        let games = self.shown_games();
        items.extend(games.iter().map(|game| RailItem {
            key: format!("game:{}", game.key()),
            title: game.title.clone(),
            metric: game_metric(),
            game: Some(game.clone()),
            value: game.value,
            race: Some(rival::game_race(game, scope, seconds_left)),
        }));
        let loaded = !self.rival.loading && !self.games.loading;
        let closest = loaded
            .then(|| rival::closest(items.iter().map(|i| i.race.as_ref().map(|r| r.score))))
            .flatten();
        let tab = self.effective_tab();
        let open_key = if tab == "games" {
            // a linked game outside the viewer's list is not in the rail;
            // otherwise the first game stands in for an unlisted one
            let listed = games.iter().any(|g| Some(g.key()) == self.selected_game);
            if listed {
                self.selected_game.clone()
            } else if self.linked.is_some() {
                None
            } else {
                games.first().map(MyGame::key)
            }
            .map(|key| format!("game:{key}"))
        } else if self.picked {
            self.ranking_metric().map(|m| format!("metric:{}", m.id))
        } else if loaded {
            closest
                .or((metric_count > 0).then_some(0))
                .map(|index| items[index].key.clone())
        } else {
            None
        };
        let open_item = open_key
            .as_ref()
            .and_then(|key| items.iter().position(|item| &item.key == key));
        let open_game = open_item
            .and_then(|index| items[index].game.as_ref())
            .map(|game| (game.shop.clone(), game.object_id.clone()))
            .or_else(|| {
                if open_item.is_none() && tab == "games" {
                    self.linked.clone()
                } else {
                    None
                }
            });
        View {
            items,
            open_key,
            open_item,
            open_game,
            closest,
            seconds_left,
        }
    }

    /// The open board with the scope: what the entry motion and the whole
    /// ranking belong to.
    pub(super) fn board_key(&self, view: &View) -> Option<String> {
        let key = match (&view.open_key, &view.open_game) {
            (Some(key), _) => key.clone(),
            (None, Some((shop, object_id))) => format!("game:{}", lb::game_key(shop, object_id)),
            (None, None) => return None,
        };
        Some(format!("{key}:{}", self.scope))
    }

    /// The full request for the open board.
    fn full_request(&self, view: &View) -> Request {
        rival::full_request(
            &view.metric().id,
            view.open_game
                .as_ref()
                .map(|(shop, object_id)| (shop.as_str(), object_id.as_str())),
            &self.scope,
        )
    }

    /// The open board's short answer (a game's own request, else its part of
    /// the week's bundle) and whether it failed.
    pub(super) fn open_board(&self, view: &View) -> (Option<&Board>, bool) {
        if let Some((shop, object_id)) = &view.open_game {
            // the answer of another game or scope is not this board's
            let key =
                rival::game_request(shop, object_id, &self.scope).key(api::account_id().as_deref());
            if self.game_board.key != key {
                return (None, false);
            }
            return (self.game_board.data.as_ref(), self.game_board.error);
        }
        let board = view.open_item.and_then(|index| {
            let bundle = self.rival.data.as_ref()?;
            bundle.boards.get(&view.items[index].metric.id)
        });
        (board, self.rival.error)
    }

    pub(super) fn open_race(&self, view: &View) -> Option<Race> {
        let metric = view.metric();
        rival::board_race(
            self.open_board(view).0,
            &self.scope,
            &metric.id,
            metric.value_type == ValueType::Duration,
            view.seconds_left,
        )
    }

    /// The whole ranking of the open board, once asked for and loaded.
    pub(super) fn whole_board(&self, view: &View) -> Option<&Board> {
        if self.expanded.is_none() || self.expanded != self.board_key(view) {
            return None;
        }
        let key = self.full_request(view).key(api::account_id().as_deref());
        self.full_board
            .data
            .as_ref()
            // a full answer without the viewer is an old API's, unless the
            // viewer has no place on this board either
            .filter(|board| {
                let unplaced = self.open_board(view).0.is_none_or(|b| b.viewer.is_none());
                self.full_board.key == key && (board.viewer.is_some() || unplaced)
            })
    }

    /// The viewer's (rank, total) among all players, for a board without
    /// friends.
    pub(super) fn global_standing(&self, view: &View) -> Option<(u32, f64)> {
        let board = match &view.open_game {
            Some(_) => self.global_game.data.as_ref(),
            None => self
                .global_rival
                .data
                .as_ref()
                .and_then(|bundle| bundle.boards.get(&view.metric().id)),
        }?;
        let total = board.total.filter(|total| *total > 0.0)?;
        Some((board.viewer?.rank, total))
    }

    /// The open board's title: the rail item's, a linked game's, else the
    /// metric's.
    pub(super) fn open_title(&self, view: &View) -> String {
        if let Some(index) = view.open_item {
            return view.items[index].title.clone();
        }
        match &view.open_game {
            Some((shop, object_id)) => self
                .assets
                .get(&lb::game_key(shop, object_id))
                .cloned()
                .flatten()
                .map(|assets| assets.title)
                .unwrap_or_default(),
            None => self
                .ranking_metric()
                .map(|metric| rival_title(&metric))
                .unwrap_or_default(),
        }
    }

    /// The game's art, or the art of the viewer's games of the week.
    pub(super) fn art_urls(&self, view: &View) -> Vec<String> {
        let art =
            |hero: &Option<String>, cover: &Option<String>| hero.clone().or_else(|| cover.clone());
        let Some((shop, object_id)) = &view.open_game else {
            return self
                .shown_games()
                .iter()
                .take(ART_GAMES)
                .filter_map(|game| art(&game.hero_image_url, &game.cover_image_url))
                .collect();
        };
        let listed = view
            .open_item
            .and_then(|index| view.items[index].game.as_ref());
        match listed {
            Some(game) => art(&game.hero_image_url, &game.cover_image_url),
            None => self
                .assets
                .get(&lb::game_key(shop, object_id))
                .cloned()
                .flatten()
                .and_then(|assets| art(&assets.hero, &assets.cover)),
        }
        .into_iter()
        .collect()
    }

    /// The week of the loaded boards (or the last one seen), else the clock.
    fn week_span(&self) -> (i64, i64) {
        let loaded = self.rival.data.as_ref().and_then(|bundle| {
            bundle
                .boards
                .values()
                .find(|board| board.period_end.is_some())
                .map(|b| (b.period_start.clone(), b.period_end.clone()))
        });
        let reference = loaded
            .or_else(|| self.last_period.clone())
            .map(|(start, end)| Board {
                period_start: start,
                period_end: end,
                ..Default::default()
            });
        let clock = if self.week_clock == 0 {
            app::now_ms()
        } else {
            self.week_clock
        };
        lb::resolve_week_range(reference.as_ref(), clock)
    }

    /// `week_span`, remembered: a new week starts the stats' lists over.
    fn week_range(&mut self) -> (i64, i64) {
        let range = self.week_span();
        if let Some(bundle) = &self.rival.data
            && let Some(board) = bundle.boards.values().find(|b| b.period_end.is_some())
        {
            self.last_period = Some((board.period_start.clone(), board.period_end.clone()));
        }
        let key = lb::iso_day(range.0);
        if !self.week_key.is_empty() && self.week_key != key {
            self.reset_view();
        }
        self.week_key = key;
        range
    }

    /// The week's countdown: a tick every 30s; at the week's end the
    /// cache goes and every board is asked again (with backoff).
    fn start_countdown(&mut self, end: i64, cx: &mut Context<Self>) {
        if self.countdown.is_some() && self.countdown_end == end {
            return;
        }
        self.countdown_end = end;
        self.next_attempt = end;
        self.attempts = 0;
        self.countdown = Some(cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(COUNTDOWN_TICK).await;
                let alive = page.update(cx, |page, cx| {
                    let now = app::now_ms();
                    if now >= page.next_attempt {
                        page.next_attempt = now
                            + WEEK_END_RETRY_MAX_MS
                                .min(WEEK_END_RETRY_BASE_MS * 2i64.pow(page.attempts.min(10)));
                        page.attempts += 1;
                        // the week ended: drop the cache, move the clock, ask again
                        api::clear();
                        page.week_clock = now;
                        page.retry_all(cx);
                    }
                    // the closest race can change as the week runs out
                    page.ensure_loaded(cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        }));
    }

    /// The week's boards and the viewer's games again.
    fn retry_all(&mut self, cx: &mut Context<Self>) {
        for key in [
            &mut self.rival.key,
            &mut self.games.key,
            &mut self.game_board.key,
            &mut self.full_board.key,
            &mut self.global_rival.key,
            &mut self.global_game.key,
        ] {
            key.clear();
        }
        self.ensure_loaded(cx);
    }

    /// The open board again, after it failed.
    pub(super) fn retry_board(&mut self, cx: &mut Context<Self>) {
        self.rival.key.clear();
        self.game_board.key.clear();
        self.ensure_loaded(cx);
        cx.notify();
    }

    // ---- actions ----------------------------------------------------------

    /// Leaving a linked game drops the link from the URL.
    fn drop_game_link(&mut self, cx: &mut Context<Self>) {
        if self.linked.take().is_some() {
            crate::shell::replace_current("/leaderboards", cx);
        }
    }

    fn change_view(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.tab = tab.to_string();
        self.picked = true;
        self.drop_game_link(cx);
        self.scroll.reset();
        self.ensure_loaded(cx);
        cx.notify();
    }

    fn open_metric(&mut self, id: &str, cx: &mut Context<Self>) {
        self.metric = Some(id.to_string());
        self.change_view("ranking", cx);
    }

    fn open_game(&mut self, key: &str, cx: &mut Context<Self>) {
        self.selected_game = Some(key.to_string());
        self.change_view("games", cx);
    }

    /// A rail item's board ("metric:<id>" or "game:<shop>:<objectId>").
    pub(super) fn open_item(&mut self, key: &str, cx: &mut Context<Self>) {
        match key.split_once(':') {
            Some(("game", game)) => self.open_game(game, cx),
            Some((_, metric)) => self.open_metric(metric, cx),
            None => {}
        }
    }

    fn set_scope(&mut self, value: &str, cx: &mut Context<Self>) {
        app::storage_set(SCOPE_STORAGE_KEY, value);
        self.scope = value.to_string();
        self.ensure_loaded(cx);
        cx.notify();
    }

    /// "View full ranking": the open board's whole list; a second click
    /// asks again after a failure.
    pub(super) fn expand(&mut self, board_key: String, cx: &mut Context<Self>) {
        self.expanded = Some(board_key);
        self.full_board.key.clear();
        self.ensure_loaded(cx);
        cx.notify();
    }

    /// "Add friends": the friends window, in add mode.
    pub(super) fn find_friends(&mut self, cx: &mut Context<Self>) {
        crate::friends_window::open(true, cx);
    }

    /// Whether the game has something to launch (an executable, or a
    /// classic's disc) and is not running, read from the library once per
    /// game.
    pub(super) fn can_play(&mut self, shop: &str, object_id: &str, cx: &gpui::App) -> bool {
        let key = hydra_db::keys::game(shop, object_id);
        let known = self
            .playable
            .as_ref()
            .filter(|(game, _)| *game == key)
            .map(|(_, playable)| *playable);
        let playable = known.unwrap_or_else(|| {
            let game: Option<Value> = app::db().get_in(hydra_db::keys::GAMES, &key);
            game.is_some_and(|game| {
                let deleted = game.get("isDeleted").and_then(Value::as_bool) == Some(true);
                let executable = game
                    .get("executablePath")
                    .and_then(Value::as_str)
                    .is_some_and(|path| !path.is_empty());
                let discs = game
                    .get("discs")
                    .and_then(Value::as_array)
                    .is_some_and(|discs| !discs.is_empty());
                !deleted && (executable || (shop == "launchbox" && discs))
            })
        });
        let running = crate::services::games::is_running(&lb::game_key(shop, object_id), cx);
        self.playable = Some((key, playable));
        playable && !running
    }

    /// The report button shows to viewers with LEADERBOARD_REPORTS.
    pub(super) fn can_report(&self) -> bool {
        app::api().is_logged_in() && features::enabled(LEADERBOARD_REPORTS)
    }

    /// The report modal: POST /users/:id/report with the board's context.
    pub(super) fn report(
        &mut self,
        entry: lb::Entry,
        metric: Metric,
        game: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        let scope = self.scope.clone();
        let value = rival_value(&metric, entry.value);
        let body = tr_with(
            "leaderboards.report_cheater_description",
            &[
                (
                    "name",
                    crate::app::collapse_spaces(&entry.user.display_name).into(),
                ),
                ("rank", entry.rank.to_string().into()),
                ("value", value.into()),
            ],
        );
        let entry = std::rc::Rc::new(entry);
        crate::components::prompt::show(
            crate::components::prompt::Prompt {
                title: tr("leaderboards.report_cheater_title"),
                description: None,
                body: Some(body),
                label: tr("leaderboards.report_cheater_details"),
                placeholder: tr("leaderboards.report_cheater_details_placeholder"),
                text: String::new(),
                confirm_label: tr("leaderboards.report_cheater_confirm"),
                confirm_icon: Some("report-12"),
                cancel_label: tr("leaderboards.report_cheater_cancel"),
                max_len: Some(REPORT_DESCRIPTION_MAX_LENGTH),
                needs_text: false,
                submit_on_enter: true,
                on_submit: std::rc::Rc::new(move |description, _, cx| {
                    let api = app::api();
                    crate::components::prompt::set_busy(
                        true,
                        tr("leaderboards.report_cheater_confirm"),
                        cx,
                    );
                    let mut context = serde_json::json!({
                        "source": "leaderboard",
                        "metric": metric.id,
                        "window": "week",
                        "scope": scope,
                        "rank": entry.rank,
                        "value": entry.value,
                    });
                    if let Some((shop, object_id)) = &game {
                        context["shop"] = Value::String(shop.clone());
                        context["objectId"] = Value::String(object_id.clone());
                    }
                    let mut body = serde_json::json!({ "reason": "cheating", "context": context });
                    let description = description.trim().to_string();
                    if !description.is_empty() {
                        body["description"] = Value::String(description);
                    }
                    let path = format!("/users/{}/report", entry.user.id);
                    crate::ui_thread::spawn(
                        "leaderboard-report",
                        move || {
                            api.post(&path, &body, hydra_core::api::Options::default())
                                .map(|_| ())
                                .map_err(|e| {
                                    let rate_limited = e.to_string().contains(RATE_LIMITED_ERROR)
                                        || e.code() == Some(RATE_LIMITED_ERROR);
                                    (e.to_string(), rate_limited)
                                })
                        },
                        |result, cx| {
                            crate::components::prompt::set_busy(
                                false,
                                tr("leaderboards.report_cheater_confirm"),
                                cx,
                            );
                            match result {
                                Ok(()) => {
                                    crate::components::toast::success(
                                        tr("leaderboards.report_cheater_sent"),
                                        cx,
                                    );
                                    crate::components::prompt::close(cx);
                                }
                                Err((error, rate_limited)) => {
                                    log::error!(target: "renderer", "leaderboards: report failed: {error}");
                                    crate::components::toast::error(
                                        tr(if rate_limited {
                                            "leaderboards.report_cheater_rate_limited"
                                        } else {
                                            "leaderboards.report_cheater_failed"
                                        }),
                                        cx,
                                    );
                                }
                            }
                        },
                    );
                }),
            },
            cx,
        );
    }

    // ---- images -----------------------------------------------------------

    pub(super) fn image(
        &mut self,
        url: Option<&str>,
        pic: Pic,
        cx: &mut Context<Self>,
    ) -> Option<Picture> {
        let url = url.filter(|u| !u.is_empty())?;
        let key = format!("{pic:?}|{url}");
        let (drawn, landing) = (
            self.frame,
            self.landing_frame.filter(|frame| *frame == self.frame),
        );
        if let Some(held) = self.images.get_mut(&key) {
            held.drawn = drawn;
            held.landing = landing.or(held.landing);
            return held.picture.clone();
        }
        self.images.insert(
            key.clone(),
            HeldPicture {
                picture: None,
                drawn,
                landing,
            },
        );
        let scale = app::scale();
        let weak = cx.entity().downgrade();
        let done = move |image: Picture, cx: &mut gpui::App| {
            let _ = weak.update(cx, |page, cx| {
                if let Some(held) = page.images.get_mut(&key) {
                    held.picture = Some(image);
                    cx.notify();
                }
            });
        };
        let px = move |v: f32| (v * scale).ceil().max(1.0) as u32;
        crate::images::load_processed_animated(
            url.to_string(),
            // object-fit: cover (anim_image's scaling: it runs on every
            // frame of an animated picture)
            move |img| match pic {
                Pic::Avatar => fill(img.into_rgba8(), px(64.0), px(64.0)),
                Pic::Face => fill(img.into_rgba8(), px(96.0), px(96.0)),
                Pic::Row => fill(img.into_rgba8(), 960, 112),
                Pic::Header => fill(img.into_rgba8(), 960, 240),
                Pic::Cover => fill(img.into_rgba8(), 88, 128),
                Pic::Icon => fill(img.into_rgba8(), px(44.0), px(44.0)),
            },
            done,
        );
        None
    }

    /// The week's games as one image `width` wide (board.rs composes it on
    /// the loader's worker). The last one made shows while a new one loads.
    pub(super) fn slices_art(
        &mut self,
        urls: &[String],
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        for image in self.art.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        if urls.is_empty() {
            return None;
        }
        // a width step: resizing the window composes it again only now and then
        let width = (width / 64.0).ceil().max(1.0) * 64.0;
        let key = format!("{width}|{}", urls.join("|"));
        if self.art.key != key && self.art.wanted != key {
            self.art.wanted = key.clone();
            let weak = cx.entity().downgrade();
            crate::images::load_composed(
                urls.to_vec(),
                move |images| board::compose_slices(images, width),
                move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.art.wanted != key {
                            return;
                        }
                        page.art.stale.extend(page.art.image.replace(image));
                        page.art.key = key;
                        cx.notify();
                    });
                },
            );
        }
        self.art.image.clone()
    }

    // ---- header -----------------------------------------------------------

    fn header_title(text: impl Into<SharedString>) -> gpui::Div {
        div()
            .min_h(px(24.))
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .text_color(hex(theme::MUTED))
            .child(text.into())
    }

    fn render_header(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let (start, end) = self.week_range();
        let language = app::i18n().language().to_string();
        let (days, hours, minutes) = lb::countdown_parts(end, app::now_ms());
        let i18n = app::i18n();
        let countdown = if days > 0 {
            i18n.t_with(
                "leaderboards.countdown_days",
                &[
                    ("days", days.to_string().into()),
                    ("hours", hours.to_string().into()),
                ],
            )
        } else if hours > 0 {
            i18n.t_with(
                "leaderboards.countdown_hours",
                &[
                    ("hours", hours.to_string().into()),
                    ("minutes", minutes.to_string().into()),
                ],
            )
        } else {
            i18n.t_with(
                "leaderboards.countdown_minutes",
                &[("minutes", minutes.to_string().into())],
            )
        };
        let title = hydra_i18n::intl::week_range(&language, start, end - 1);
        let subtitle = i18n.t_with("leaderboards.resets_in", &[("countdown", countdown.into())]);
        self.start_countdown(end, cx);
        div()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(24.))
            .border_b_1()
            .border_color(theme::border())
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(Self::header_title(title))
                    .child(
                        div()
                            .min_h(px(16.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(subtitle),
                    ),
            )
            .child(board::selector(
                "lb-scope",
                tr("leaderboards.scope_label"),
                SCOPES
                    .iter()
                    .map(|id| ((*id).into(), tr(&format!("leaderboards.scope_{id}"))))
                    .collect(),
                &self.scope.clone(),
                |page: &mut Self, id, cx| page.set_scope(id, cx),
                cx,
            ))
            .into_any_element()
    }

    /// Signed out: the page is the viewer's own races, so it has
    /// nothing to show a visitor.
    fn render_sign_in(&self) -> gpui::AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(24.))
                    .border_b_1()
                    .border_color(theme::border())
                    .child(Self::header_title(tr("leaderboards.title"))),
            )
            .child(
                div()
                    .flex_1()
                    .p(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(board::block_message(
                        Some("trophy-24"),
                        tr("leaderboards.rival_sign_in_title"),
                        tr("leaderboards.rival_sign_in_description"),
                        button("lb-sign-in", ButtonTheme::Primary)
                            .label(tr("leaderboard.sign_in"))
                            .on_click(|_, _, cx| crate::services::auth::sign_in(cx)),
                    )),
            )
            .into_any_element()
    }
}

impl Render for LeaderboardsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let page = div()
            .id("leaderboards-page")
            .size_full()
            .text_size(px(theme::BODY_SIZE));
        if !Self::signed_in(cx) {
            // no countdown, no request: nothing here changes until sign-in
            self.countdown = None;
            return page.child(self.render_sign_in());
        }
        let tab = self.effective_tab();
        self.frame += 1;
        if !self.picked && self.linked.is_none() && self.expanded.is_none() && tab == "ranking" {
            self.landing_frame = Some(self.frame);
        }
        let page_w = self.scroll.viewport_width();
        if page_w <= 0.0 {
            // the first frame measures the page; with the boards already in
            // the cache nothing else would draw the one that lays them out
            window.request_animation_frame();
        }
        let wide = page_w + 9.0 >= 1750.0;
        let max_board = if wide { 1680.0 } else { 1200.0 };
        let stats_w = (page_w - RAIL_WIDTH - 48.0).max(0.0);
        let board_w = stats_w.min(max_board);
        let header = self.render_header(cx);
        let view = self.view();
        let rail = self.render_rail(&view, &tab, cx);
        let content: gpui::AnyElement = if tab == "stats" {
            self.render_stats(stats_w, now, window, cx)
        } else {
            self.render_race(&view, board_w, now, window, cx)
        };
        let column = div()
            .min_h(px(f32::max(self.scroll.viewport_height(), 0.0)))
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().flex_1().flex().child(rail).child(
                    div().flex_1().min_w_0().p(px(24.)).child(
                        div().flex().justify_center().child(
                            div()
                                .w(px(if tab == "stats" { stats_w } else { board_w }))
                                .child(content),
                        ),
                    ),
                ),
            );
        let body = self.scroll.render(now, window, column);
        page.on_scroll_wheel(
            cx.listener(|page: &mut Self, ev: &ScrollWheelEvent, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }),
        )
        .child(body)
    }
}

/// A rich line: spans with `<b>` parts bold in the muted color.
pub(super) fn rich_line(key: &str, args: &[(&str, Arg)]) -> gpui::StyledText {
    let spans = app::i18n().rich(key, None, args);
    let mut text = String::new();
    let mut runs = Vec::new();
    for span in spans {
        let start = text.len();
        text.push_str(&span.text);
        if span.bold && !span.text.trim().is_empty() {
            runs.push((
                start..text.len(),
                gpui::HighlightStyle {
                    color: Some(theme::hsla(hex(theme::MUTED))),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
            ));
        }
    }
    gpui::StyledText::new(text).with_highlights(runs)
}
