pub mod icon;
pub mod slam;

use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext, Entity, Global};
use serde_json::{Map, Value};

use crate::app;
use crate::notices::{Kind, Notice};
use crate::pages::notifications_data::leaderboard_text;

const ROLL_STEPS: i64 = 3;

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

fn target(item: &Item, cx: &App) -> Option<String> {
    let user_id = app::session(cx).read(cx).user_id.to_string();
    if item.info.missing_photo && !user_id.is_empty() {
        Some(format!("/profile/{user_id}?edit=profile"))
    } else {
        item.url.clone()
    }
}

fn open(item: &Item, cx: &mut App) {
    if let Some(path) = target(item, cx) {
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

struct LayerGlobal {
    slam: Entity<slam::SlamLayer>,
}

impl Global for LayerGlobal {}

pub fn install(cx: &mut App) {
    let slam = cx.new(|_| slam::SlamLayer::default());
    cx.set_global(LayerGlobal { slam });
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

pub fn push(notification: &Value, focused: bool, cx: &mut App) {
    let Some(item) = Item::from_value(notification) else {
        return;
    };
    if item.info.down {
        return;
    }
    if focused
        && !item.info.missing_photo
        && item.info.moment.is_some()
        && slam_enabled()
        && let Some(global) = cx.try_global::<LayerGlobal>()
    {
        let slam = global.slam.clone();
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
    if let Some(notice) = notice(notification, item, cx) {
        crate::notices::push(notice, cx);
    }
}

fn kind(info: &Info) -> Kind {
    if info.missing_photo {
        return Kind::MissingPhoto;
    }
    match info.moment {
        Some("leader") if info.friends => Kind::LeadFriends,
        Some("leader") => Kind::Lead,
        Some("top3") => Kind::Top3,
        Some("top100") => Kind::Top100,
        _ => Kind::Climb,
    }
}

fn roll(rank: i64, previous: Option<i64>) -> Vec<i64> {
    match previous.filter(|previous| *previous > rank) {
        Some(previous) => {
            let steps = (previous - rank).min(ROLL_STEPS);
            (0..=steps)
                .map(|step| previous - (previous - rank) * step / steps)
                .collect()
        }
        None => vec![rank],
    }
}

fn notice(notification: &Value, item: Item, cx: &App) -> Option<Notice> {
    let (title, body, _) = leaderboard_text(notification)?;
    let mut notice = Notice::new(kind(&item.info), title, body);
    notice.roll = roll(item.info.rank, item.info.previous_rank);
    notice.game = item.info.game.as_ref().map(|g| g.title.clone().into());
    notice.picture = crate::services::announce::picture(&app::session(cx).read(cx).avatar_url);
    notice.on_click = Some(crate::services::announce::for_this_account(
        Rc::new(move |cx: &mut App| {
            if let Some(path) = target(&item, cx) {
                crate::shell::focus_main_and_navigate(path, cx);
            }
        }),
        cx,
    ));
    Some(notice)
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

pub fn dev_hook(cx: &mut App) {
    let Ok(spec) = std::env::var("HYDRA_DEV_LEADERBOARD_LAYER") else {
        return;
    };
    let spec = if spec == "1" {
        "up,photo,game".to_string()
    } else {
        spec
    };
    let kinds: Vec<String> = spec.split(',').map(|s| s.trim().to_string()).collect();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        for (i, kind) in kinds.iter().enumerate() {
            let n = mock(i, kind);
            let _ = cx.update(|cx| push(&n, true, cx));
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
        }
    })
    .detach();
}
