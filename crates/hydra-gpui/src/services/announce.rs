use std::path::PathBuf;
use std::rc::Rc;

use gpui::{App, SharedString};
use hydra_core::achievement_watcher::{NotificationInfo, UnlockNotice};
use hydra_db::keys;
use serde_json::Value;

use super::notify;
use crate::notices::{self, Click, Kind, Lines, Notice, Picture, Tier};
use crate::{app, ui_thread};

const RARE_BELOW: f64 = 10.0;
const ULTRA_BELOW: f64 = 5.0;
const CARDS_MAX: usize = 3;
const FAN_MAX: usize = 3;

pub fn picture(url: &str) -> Option<Picture> {
    if let Some(local) = url.strip_prefix("local:") {
        return Some(Picture::File(PathBuf::from(local)));
    }
    (!url.is_empty()).then(|| Picture::Url(url.to_string()))
}

pub fn open_page(path: String) -> Click {
    Rc::new(move |cx| {
        if !crate::big_picture::open_page(&path, cx) {
            crate::shell::focus_main_and_navigate(path.clone(), cx);
        }
    })
}

fn open_achievements(unlock: &UnlockNotice) -> Click {
    let (shop, object_id) = (unlock.shop.clone(), unlock.object_id.clone());
    let title = unlock.game_title.clone();
    Rc::new(move |cx| {
        let path = hydra_bp_data::helpers::game::game_achievements_path(&shop, &object_id);
        if !crate::big_picture::open_page(&path, cx) {
            crate::shell::focus_main_and_navigate(
                crate::nav::achievements_path(&shop, &object_id, &title, None),
                cx,
            );
        }
    })
}

pub fn for_this_account(click: Click, cx: &App) -> Click {
    let user_id = app::session(cx).read(cx).user_id.clone();
    Rc::new(move |cx| {
        if app::session(cx).read(cx).user_id == user_id {
            click(cx);
        }
    })
}

pub(crate) fn count(key: &str, count: usize) -> SharedString {
    app::tr_count(key, count as f64, &[("count", (count as i64).into())])
}

pub(crate) fn progress(unlocked: usize, total: usize, game: &str) -> SharedString {
    if total == 0 {
        return game.to_string().into();
    }
    app::tr_with(
        "notices.progress_in_game",
        &[
            ("unlocked", (unlocked as i64).into()),
            ("total", (total as i64).into()),
            ("game", game.to_string().into()),
        ],
    )
}

fn unlock_percentage(classic: bool, info: &NotificationInfo, rate: Option<f64>) -> Option<f64> {
    if classic {
        return rate.filter(|rate| *rate > 0.0);
    }
    info.points
        .filter(|points| *points > 0)
        .map(|points| ((50.0 - (points as f64).sqrt()) * 2.0).max(0.0))
}

fn tier(percentage: Option<f64>) -> Tier {
    match percentage {
        Some(p) if p < ULTRA_BELOW => Tier::Ultra,
        Some(p) if p < RARE_BELOW => Tier::Rare,
        _ => Tier::Common,
    }
}

pub(crate) fn unlock_tier(classic: bool, info: &NotificationInfo, rate: Option<f64>) -> Tier {
    tier(unlock_percentage(classic, info, rate))
}

fn rarity_label(classic: bool, percentage: f64) -> SharedString {
    if classic || percentage < RARE_BELOW {
        format!("{percentage:.1}%").into()
    } else {
        format!("{percentage:.0}%").into()
    }
}

pub(crate) fn headline_key(tier: Tier, hidden: bool) -> &'static str {
    match tier {
        Tier::Ultra => "notices.achievement_ultra",
        Tier::Rare if hidden => "notices.achievement_rare_hidden",
        Tier::Rare => "notices.achievement_rare",
        _ if hidden => "notices.achievement_hidden",
        _ => "notices.achievement_unlocked",
    }
}

pub(crate) fn achievement(
    unlock: &UnlockNotice,
    index: usize,
    unlocked: usize,
    art: Option<&Picture>,
) -> Notice {
    let info = &unlock.achievements[index];
    let classic = unlock.shop == "launchbox";
    let percentage = unlock_percentage(
        classic,
        info,
        unlock.unlock_percentages.get(index).copied().flatten(),
    );
    let mut notice = Notice::new(
        Kind::Achievement,
        info.title.clone(),
        info.description.clone().unwrap_or_default(),
    );
    notice.classic = classic;
    notice.hidden = info.hidden;
    notice.game = Some(unlock.game_title.clone().into());
    notice.picture =
        picture(&info.icon_url).or_else(|| unlock.game_icon.as_deref().and_then(picture));
    notice.rarity = percentage.map(|p| rarity_label(classic, p));
    if info.platinum {
        let total = unlock.total_count as i64;
        notice.tier = Tier::Platinum;
        notice.roll = vec![(total - 1).max(0), total];
        notice.total = Some(total);
        notice.others = unlock
            .other_icons
            .iter()
            .filter_map(|url| picture(url))
            .collect();
        notice.art = art.cloned();
        return notice;
    }
    notice.tier = tier(percentage);
    notice.points = info.points.filter(|points| *points > 0);
    notice.headline = Some(Lines {
        title: app::tr(headline_key(notice.tier, info.hidden)),
        body: progress(unlocked, unlock.total_count, &unlock.game_title),
    });
    notice
}

pub fn achievements(unlock: &UnlockNotice, art: Option<Picture>, cx: &mut App) {
    let len = unlock.achievements.len();
    let regular: Vec<usize> = (0..len)
        .filter(|i| !unlock.achievements[*i].platinum)
        .collect();
    let unlocked_at = |index: usize| unlock.unlocked_count.saturating_sub(len - 1 - index);
    if regular.len() > CARDS_MAX {
        let mut several = Notice::new(
            Kind::Several,
            count("notices.new_achievements", regular.len()),
            progress(
                unlock.unlocked_count,
                unlock.total_count,
                &unlock.game_title,
            ),
        );
        several.classic = unlock.shop == "launchbox";
        several.game = Some(unlock.game_title.clone().into());
        several.fan = regular
            .iter()
            .filter_map(|i| picture(&unlock.achievements[*i].icon_url))
            .take(FAN_MAX)
            .collect();
        several.on_click = Some(open_achievements(unlock));
        notices::push(several, cx);
    } else {
        for index in &regular {
            let mut notice = achievement(unlock, *index, unlocked_at(*index), None);
            notice.on_click = Some(open_achievements(unlock));
            notices::push(notice, cx);
        }
    }
    for index in 0..len {
        if unlock.achievements[index].platinum {
            let mut notice = achievement(unlock, index, unlocked_at(index), art.as_ref());
            notice.on_click = Some(open_achievements(unlock));
            notices::push(notice, cx);
        }
    }
}

pub fn combined_achievements(games: usize, achievements: usize, icons: &[String], cx: &mut App) {
    let mut notice = Notice::new(
        Kind::Across,
        count("notices.new_achievements", achievements),
        count("notices.across_games", games),
    );
    notice.fan = icons
        .iter()
        .filter_map(|url| picture(url))
        .take(FAN_MAX)
        .collect();
    notices::push(notice, cx);
}

fn game(game_id: &str) -> Option<Value> {
    app::db().get_in::<Value>(keys::GAMES, game_id)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn game_path(game: &Value) -> String {
    format!("/game/{}/{}", text(game, "shop"), text(game, "objectId"))
}

fn about_game(kind: Kind, title: String, body: String, game: Value) {
    let (db, api) = (app::db(), app::api());
    let session = notices::account_session();
    std::thread::spawn(move || {
        let assets = super::game_assets::get_game_assets(
            &db,
            &api,
            &text(&game, "shop"),
            &text(&game, "objectId"),
            false,
        );
        let cover = assets
            .map(|assets| text(&Value::Object(assets), "coverImageUrl"))
            .filter(|url| !url.is_empty())
            .or_else(|| Some(text(&game, "coverImageUrl")).filter(|url| !url.is_empty()))
            .unwrap_or_else(|| text(&game, "iconUrl"));
        ui_thread::invoke(move |cx| {
            if notices::account_session() != session {
                return;
            }
            let mut notice = Notice::new(kind, title, body);
            notice.game = Some(text(&game, "title").into());
            notice.picture = picture(&cover);
            notice.on_click = Some(open_page(game_path(&game)));
            notices::push(notice, cx);
        });
    });
}

fn list(kind: &str, title: &str, body: &str, game: &Value) {
    let icon = Some(text(game, "iconUrl")).filter(|u| !u.is_empty());
    notify::create_local(kind, title, body, icon.as_deref(), Some(&game_path(game)));
}

pub fn download_complete(game_id: &str) {
    let Some(game) = game(game_id) else { return };
    let title = app::tr_string("notifications.download_complete");
    let body = app::tr_with_string(
        "notifications.game_ready_to_install",
        &[("title", text(&game, "title").into())],
    );
    list("DOWNLOAD_COMPLETE", &title, &body, &game);
    if app::preference("downloadNotificationsEnabled") {
        about_game(Kind::Download, title, body, game);
    }
}

pub fn download_halted(game_id: &str) {
    let Some(game) = game(game_id) else { return };
    let title = app::tr_string("notifications.download_halted");
    let body = app::tr_with_string(
        "notifications.download_halted_no_disk_space",
        &[("title", text(&game, "title").into())],
    );
    list("DOWNLOAD_HALTED", &title, &body, &game);
    if app::preference("downloadNotificationsEnabled") {
        about_game(Kind::Halted, title, body, game);
    }
}

pub fn extraction_complete(game_id: &str) {
    let Some(game) = game(game_id) else { return };
    let title = app::tr_string("notifications.extraction_complete");
    let body = app::tr_with_string(
        "notifications.game_extracted",
        &[("title", text(&game, "title").into())],
    );
    list("EXTRACTION_COMPLETE", &title, &body, &game);
    about_game(Kind::Extracted, title, body, game);
}

pub fn friend_request(display_name: &str, profile_picture: Option<String>, cx: &mut App) {
    let mut notice = Notice::new(
        Kind::Request,
        app::tr_string("notifications.new_friend_request_title"),
        app::tr_with_string(
            "notifications.new_friend_request_description",
            &[("displayName", display_name.to_string().into())],
        ),
    );
    notice.picture = profile_picture.as_deref().and_then(picture);
    notice.on_click = Some(for_this_account(
        Rc::new(|cx| crate::friends_window::open(false, cx)),
        cx,
    ));
    notices::push(notice, cx);
}

pub struct Playing {
    pub friend_id: Option<String>,
    pub display_name: String,
    pub profile_picture: Option<String>,
    pub shop: Option<String>,
    pub object_id: Option<String>,
    pub game_title: Option<String>,
}

pub fn friend_started_playing(playing: Playing) {
    let (db, api) = (app::db(), app::api());
    let session = notices::account_session();
    std::thread::spawn(move || {
        let icon = playing
            .shop
            .as_deref()
            .zip(playing.object_id.as_deref())
            .and_then(|(shop, object_id)| {
                super::game_assets::get_game_assets(&db, &api, shop, object_id, false)
            })
            .map(|assets| text(&Value::Object(assets), "iconUrl"));
        ui_thread::invoke(move |cx| {
            if notices::account_session() != session {
                return;
            }
            let game_title = playing.game_title.unwrap_or_default();
            let mut notice = Notice::new(
                Kind::Playing,
                app::tr_with_string(
                    "notices.started_playing",
                    &[("displayName", playing.display_name.into())],
                ),
                game_title.clone(),
            );
            notice.game = (!game_title.is_empty()).then(|| game_title.into());
            notice.picture = playing.profile_picture.as_deref().and_then(picture);
            notice.thumb = icon.as_deref().and_then(picture);
            notice.on_click = playing
                .friend_id
                .map(|id| for_this_account(open_page(format!("/profile/{id}")), cx));
            notices::push(notice, cx);
        });
    });
}
