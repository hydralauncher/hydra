//! The in-window leaderboard notifications: while the main window is
//! focused, `services::leaderboard_notifications` hands a leaderboard
//! notification to the window instead of the OS. A rank change with a
//! moment (leader, top 3, top 100) slams in over the window (`slam.rs`) when
//! the `leaderboardSlamEnabled` preference is on (the default), one at a
//! time; the others are toasts bottom right (at most 3, 5s each, the newest
//! at the bottom) that slide up into place (0.5s, cubic-bezier(0.2, 1, 0.3,
//! 1)). A toast's click or the slam's View leaderboard opens the
//! notification's target.

pub mod icon;
pub mod slam;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, BoxShadow, Context, ElementTransform, Entity, FontWeight, Global,
    InteractiveElement, IntoElement, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::*, px,
};
use serde_json::{Map, Value};

use crate::app;
use crate::theme::{self, black, hex, white};

const MAX_TOASTS: usize = 3;
const TOAST_DURATION: Duration = Duration::from_millis(5_000);
const TOAST_IN_SECONDS: f32 = 0.5;
const TOAST_WIDTH: f32 = 340.0;
/// The tile's logo (37px, object-fit: contain).
const TILE_LOGO: f32 = 37.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub shop: String,
    pub object_id: String,
    pub title: String,
}

/// A leaderboard notification's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// kind "missing_photo" (else "rank")
    pub missing_photo: bool,
    pub metric: String,
    /// scope "friends" (else "global")
    pub friends: bool,
    pub game: Option<Game>,
    pub rank: i64,
    pub previous_rank: Option<i64>,
    /// direction "down" (else "up")
    pub down: bool,
    pub moment: Option<&'static str>,
    pub cloud_rank: Option<i64>,
    pub push: bool,
}

/// A positive integer rank: a number, a numeric string or `true` (1).
fn to_rank(v: Option<&Value>) -> Option<i64> {
    let n = match v? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let s = s.trim();
            if s.is_empty() {
                0.0
            } else {
                s.parse::<f64>().ok()?
            }
        }
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => return None,
    };
    (n.fract() == 0.0 && n > 0.0 && n < 9.0e15).then_some(n as i64)
}

/// A non-empty string.
fn to_text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

impl Info {
    /// The fields of a `LEADERBOARD_RANK_CHANGED` or
    /// `LEADERBOARD_MISSING_PHOTO` notification.
    pub fn parse(n: &Value) -> Option<Info> {
        let kind = n.get("type").and_then(Value::as_str).unwrap_or_default();
        let is_rank = kind == "LEADERBOARD_RANK_CHANGED";
        let is_missing_photo = kind == "LEADERBOARD_MISSING_PHOTO";
        if !is_rank && !is_missing_photo {
            return None;
        }
        let vars = n.get("variables").filter(|v| v.is_object())?;
        let metric = to_text(vars.get("metric"))?;
        let rank = to_rank(vars.get(if is_rank {
            "newRank"
        } else {
            "missingPhotoRank"
        }))?;
        let shop = to_text(vars.get("shop"));
        let object_id = to_text(vars.get("objectId"));
        let moment = ["leader", "top3", "top100"]
            .into_iter()
            .find(|m| vars.get("moment").and_then(Value::as_str) == Some(*m));
        let game = match (shop, object_id) {
            (Some(shop), Some(object_id))
                if vars.get("boardType").and_then(Value::as_str) == Some("game") =>
            {
                Some(Game {
                    shop,
                    object_id,
                    title: to_text(vars.get("gameTitle")).unwrap_or_default(),
                })
            }
            _ => None,
        };
        let push = vars
            .get("push")
            .is_some_and(|p| p == &Value::Bool(true) || p.as_str() == Some("true"));
        Some(Info {
            missing_photo: is_missing_photo,
            metric,
            friends: is_rank && vars.get("scope").and_then(Value::as_str) == Some("friends"),
            game,
            rank,
            previous_rank: if is_rank {
                to_rank(vars.get("previousRank"))
            } else {
                None
            },
            down: is_rank && vars.get("direction").and_then(Value::as_str) == Some("down"),
            moment,
            cloud_rank: if is_rank {
                to_rank(vars.get("cloudRank"))
            } else {
                None
            },
            push,
        })
    }

    /// The places moved, if there was a previous rank.
    pub fn delta(&self) -> Option<i64> {
        self.previous_rank.map(|p| (p - self.rank).abs())
    }

    fn scope(&self) -> &'static str {
        if self.friends { "friends" } else { "global" }
    }
}

/// The board's name: the metric, with the game or the scope.
pub fn board_label(info: &Info) -> String {
    let i18n = app::i18n();
    let key = format!("leaderboards.metric_{}", info.metric);
    let metric = match i18n.t(&key) {
        value if value == key => info.metric.clone(),
        value => value,
    };
    match &info.game {
        Some(game) => i18n.t_with(
            "notifications_page.leaderboard_board_game",
            &[
                ("metric", metric.into()),
                ("game", game.title.clone().into()),
            ],
        ),
        None => i18n.t_with(
            &format!("notifications_page.leaderboard_board_{}", info.scope()),
            &[("metric", metric.into())],
        ),
    }
}

/// The toast title's translation key.
fn toast_title_key(info: &Info) -> &'static str {
    if info.missing_photo {
        "notifications_page.leaderboard_toast_missing_photo"
    } else if info.down {
        "notifications_page.leaderboard_toast_down"
    } else {
        "notifications_page.leaderboard_toast_up"
    }
}

fn toast_title(info: &Info) -> String {
    app::i18n().t_with(toast_title_key(info), &[("rank", info.rank.into())])
}

/// The toast's subtitle: the board, then "this week" or, for a drop,
/// "there's still time until Sunday".
fn toast_subtitle(info: &Info) -> String {
    let when = app::i18n().t(if info.down {
        "notifications_page.leaderboard_time_left"
    } else {
        "notifications_page.leaderboard_this_week"
    });
    format!("{} · {when}", board_label(info))
}

/// One notification handed to the layer.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub info: Info,
    pub url: Option<String>,
}

impl Item {
    fn from_value(n: &Value) -> Option<Item> {
        Some(Item {
            id: field(n, "id"),
            info: Info::parse(n)?,
            url: n.get("url").and_then(Value::as_str).map(str::to_string),
        })
    }
}

/// Opens the notification's target: the profile editor for a missing photo,
/// else its URL.
fn open(item: &Item, cx: &mut App) {
    let user_id = app::session(cx).read(cx).user_id.to_string();
    let target = if item.info.missing_photo && !user_id.is_empty() {
        Some(format!("/profile/{user_id}?edit=profile"))
    } else {
        item.url.clone()
    };
    if let Some(path) = target {
        crate::shell::navigate(path, cx);
    }
}

/// The first of `keys` whose asset isn't null or missing (an empty string
/// counts, and then shows nothing).
pub(crate) fn nullish(assets: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| assets.get(*k).and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// The game's assets (`get_game_assets`) on a worker thread, handed back on the
/// UI thread.
pub(crate) fn load_assets(
    game: &Game,
    done: impl FnOnce(Option<Map<String, Value>>, &mut App) + Send + 'static,
) {
    let (shop, object_id) = (game.shop.clone(), game.object_id.clone());
    let (db, api) = (app::db(), app::api());
    std::thread::spawn(move || {
        let assets =
            crate::services::game_assets::get_game_assets(&db, &api, &shop, &object_id, false);
        crate::ui_thread::invoke(move |cx| done(assets, cx));
    });
}

struct Toast {
    item: Item,
    started: Instant,
    /// the game tile's background (`libraryHeroImageUrl`, else
    /// `coverImageUrl`)
    hero: Option<Arc<RenderImage>>,
    /// the game tile's logo (`logoImageUrl`, else `iconUrl`)
    logo: Option<Arc<RenderImage>>,
}

pub struct Toasts {
    list: Vec<Toast>,
    /// textures to drop with the next frame (dismissed toasts')
    stale: Vec<Arc<RenderImage>>,
}

struct LayerGlobal {
    toasts: Entity<Toasts>,
    slam: Entity<slam::SlamLayer>,
}

impl Global for LayerGlobal {}

pub fn install(cx: &mut App) {
    let toasts = cx.new(|_| Toasts {
        list: Vec::new(),
        stale: Vec::new(),
    });
    let slam = cx.new(|_| slam::SlamLayer::default());
    cx.set_global(LayerGlobal { toasts, slam });
}

/// The toast stack while it has toasts (the shell's window layer).
pub fn toasts_entity(cx: &App) -> Option<Entity<Toasts>> {
    cx.try_global::<LayerGlobal>()
        .map(|g| g.toasts.clone())
        .filter(|e| {
            let e = e.read(cx);
            !e.list.is_empty() || !e.stale.is_empty()
        })
}

/// The slam while one shows (the shell's window layer).
pub fn slam_entity(cx: &App) -> Option<Entity<slam::SlamLayer>> {
    cx.try_global::<LayerGlobal>()
        .map(|g| g.slam.clone())
        .filter(|e| e.read(cx).visible())
}

fn slam_enabled() -> bool {
    crate::services::prefs::get()
        .get("leaderboardSlamEnabled")
        .and_then(Value::as_bool)
        != Some(false)
}

/// A notification from the publisher.
pub fn push(notification: &Value, cx: &mut App) {
    let Some(item) = Item::from_value(notification) else {
        return;
    };
    let Some(global) = cx.try_global::<LayerGlobal>() else {
        return;
    };
    let (toasts, slam) = (global.toasts.clone(), global.slam.clone());
    if !item.info.missing_photo && item.info.moment.is_some() && slam_enabled() {
        // the game's logo first, then the slam
        match item.info.game.clone() {
            Some(game) => load_assets(&game, move |assets, cx| {
                let logo = assets.and_then(|a| nullish(&a, &["logoImageUrl", "iconUrl"]));
                slam::push(&slam, item, logo, cx);
            }),
            None => slam::push(&slam, item, None, cx),
        }
        return;
    }
    toasts.update(cx, |t, cx| t.push(item, cx));
    cx.refresh_windows();
}

impl Toasts {
    fn push(&mut self, item: Item, cx: &mut Context<Self>) {
        let id = item.id.clone();
        if let Some(game) = item.info.game.clone() {
            let weak = cx.weak_entity();
            let id = id.clone();
            load_assets(&game, move |assets, cx| {
                let Some(assets) = assets else {
                    return;
                };
                let hero = nullish(&assets, &["libraryHeroImageUrl", "coverImageUrl"]);
                let logo = nullish(&assets, &["logoImageUrl", "iconUrl"]);
                if let Some(url) = hero {
                    let (weak, id) = (weak.clone(), id.clone());
                    crate::images::load_square(url, 44, cx, move |image, cx| {
                        let _ = weak.update(cx, |t, cx| t.set_image(&id, image, true, cx));
                    });
                }
                if let Some(url) = logo {
                    let device = (TILE_LOGO * app::scale()).ceil() as u32;
                    let (weak, id) = (weak.clone(), id.clone());
                    crate::images::load_processed(
                        url,
                        move |img| {
                            let d = device.max(1);
                            if img.width() > d || img.height() > d {
                                hydra_anim::resize::resize(
                                    &img,
                                    d,
                                    d,
                                    image::imageops::FilterType::CatmullRom,
                                )
                                .into_rgba8()
                            } else {
                                img.to_rgba8()
                            }
                        },
                        move |image, cx| {
                            let _ = weak.update(cx, |t, cx| t.set_image(&id, image, false, cx));
                        },
                    );
                }
            });
        }
        self.list.push(Toast {
            item,
            started: Instant::now(),
            hero: None,
            logo: None,
        });
        // the newest MAX_TOASTS stay
        while self.list.len() > MAX_TOASTS {
            let old = self.list.remove(0);
            self.stale.extend(old.hero.into_iter().chain(old.logo));
        }
        // each toast's own 5s timer
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_DURATION).await;
            let _ = this.update(cx, |t, cx| t.dismiss(&id, cx));
        })
        .detach();
        cx.notify();
    }

    fn set_image(&mut self, id: &str, image: Arc<RenderImage>, hero: bool, cx: &mut Context<Self>) {
        let Some(toast) = self.list.iter_mut().find(|t| t.item.id == id) else {
            return;
        };
        let slot = if hero {
            &mut toast.hero
        } else {
            &mut toast.logo
        };
        if let Some(old) = slot.replace(image) {
            self.stale.push(old);
        }
        cx.notify();
    }

    fn dismiss(&mut self, id: &str, cx: &mut Context<Self>) {
        let before = self.list.len();
        let mut kept = Vec::with_capacity(before);
        for toast in self.list.drain(..) {
            if toast.item.id == id {
                self.stale.extend(toast.hero.into_iter().chain(toast.logo));
            } else {
                kept.push(toast);
            }
        }
        self.list = kept;
        if self.list.len() != before {
            cx.notify();
            cx.refresh_windows();
        }
    }
}

impl Render for Toasts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        if self.list.is_empty() {
            return div().into_any_element();
        }
        let now = Instant::now();
        let reduced = crate::components::gamification::reduced_motion();
        let mut animating = false;
        let avatar = app::session(cx).read(cx).avatar.clone();
        let toasts = self
            .list
            .iter()
            .enumerate()
            .map(|(index, toast)| {
                // sliding in: from opacity 0 and 16px down
                let t =
                    (now.duration_since(toast.started).as_secs_f32() / TOAST_IN_SECONDS).min(1.0);
                let k = if reduced {
                    1.0
                } else {
                    theme::cubic_bezier(0.2, 1.0, 0.3, 1.0, t)
                };
                animating |= t < 1.0 && !reduced;
                let item = toast.item.clone();
                let info = &toast.item.info;
                let id = item.id.clone();
                div()
                    .id(("leaderboard-toast", index))
                    .w(px(TOAST_WIDTH))
                    .p(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(white(0.1))
                    .bg(hex(0x1c1c1c))
                    .shadow(vec![BoxShadow {
                        color: black(0.5).into(),
                        offset: point(px(0.), px(12.)),
                        blur_radius: px(32.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .cursor_pointer()
                    .map(crate::overlay::block_presses)
                    .when(k < 1.0, |d| {
                        // faded as one picture: the shadow stays under the body
                        d.opacity(k)
                            .opacity_group()
                            .transform(ElementTransform::translate(px(0.), px(16.0 * (1.0 - k))))
                    })
                    .on_click(cx.listener(move |t, _, _, cx| {
                        t.dismiss(&id, cx);
                        let item = item.clone();
                        cx.defer(move |cx| open(&item, cx));
                    }))
                    .child(icon::notification_icon(
                        info,
                        toast.hero.clone(),
                        toast.logo.clone(),
                        avatar.clone(),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(toast_title(info)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(toast_subtitle(info)),
                            ),
                    )
                    .children(icon::rank_chip(info))
            })
            .collect::<Vec<_>>();
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .right(px(16.))
                    .bottom(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(toasts),
            )
            .into_any_element()
    }
}

/// A mock notification for the dev hook.
pub(crate) fn mock(id: usize, kind: &str) -> Value {
    let now = chrono_now();
    let mut vars = serde_json::json!({
        "metric": "playtime",
        "newRank": 12,
        "previousRank": 18,
        "direction": "up",
        "scope": "global",
        "push": true,
    });
    let set = |vars: &mut Value, k: &str, v: Value| {
        vars.as_object_mut().unwrap().insert(k.into(), v);
    };
    let mut kind_name = "LEADERBOARD_RANK_CHANGED";
    match kind {
        "down" => {
            set(&mut vars, "direction", "down".into());
            set(&mut vars, "newRank", 9.into());
            set(&mut vars, "previousRank", 4.into());
        }
        "photo" => {
            kind_name = "LEADERBOARD_MISSING_PHOTO";
            set(&mut vars, "missingPhotoRank", 7.into());
        }
        "friends" => {
            set(&mut vars, "scope", "friends".into());
            set(&mut vars, "metric", "achievements".into());
            set(&mut vars, "newRank", 2.into());
            set(&mut vars, "previousRank", 3.into());
        }
        "game" => {
            set(&mut vars, "boardType", "game".into());
            set(&mut vars, "shop", "steam".into());
            set(&mut vars, "objectId", "1091500".into());
            set(&mut vars, "gameTitle", "Cyberpunk 2077".into());
            set(&mut vars, "newRank", 5.into());
            set(&mut vars, "previousRank", Value::Null);
        }
        "leader" => {
            set(&mut vars, "moment", "leader".into());
            set(&mut vars, "newRank", 1.into());
            set(&mut vars, "previousRank", 2.into());
        }
        "slam-game" => {
            set(&mut vars, "moment", "top3".into());
            set(&mut vars, "boardType", "game".into());
            set(&mut vars, "shop", "steam".into());
            set(&mut vars, "objectId", "1091500".into());
            set(&mut vars, "gameTitle", "Cyberpunk 2077".into());
            set(&mut vars, "newRank", 3.into());
            set(&mut vars, "previousRank", 6.into());
        }
        "top100" => {
            set(&mut vars, "moment", "top100".into());
            set(&mut vars, "newRank", 87.into());
            set(&mut vars, "previousRank", Value::Null);
        }
        _ => {}
    }
    serde_json::json!({
        "id": format!("dev-leaderboard-{id}"),
        "type": kind_name,
        "createdAt": now,
        "url": "/leaderboards/playtime",
        "variables": vars,
    })
}

fn chrono_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// HYDRA_DEV_LEADERBOARD_LAYER=<kinds>: hands made-up notifications to the
/// layer 2s after start, 0.4s apart, as if the window were focused (dev; no
/// API call but the game assets). Kinds: up, down, photo, friends, game
/// (toasts), leader, slam-game, top100 (slams); `1` is up,down,game.
pub fn dev_hook(cx: &mut App) {
    let Ok(spec) = std::env::var("HYDRA_DEV_LEADERBOARD_LAYER") else {
        return;
    };
    let spec = if spec == "1" {
        "up,down,game".to_string()
    } else {
        spec
    };
    let kinds: Vec<String> = spec.split(',').map(|s| s.trim().to_string()).collect();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        for (i, kind) in kinds.iter().enumerate() {
            let n = mock(i, kind);
            let _ = cx.update(|cx| push(&n, cx));
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
        }
    })
    .detach();
}
