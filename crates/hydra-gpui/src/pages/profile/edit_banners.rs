use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, RenderImage, SharedString, WeakEntity};
use hydra_core::profile_banners::{self, TopGame, TopGames};

use super::ProfilePage;
use crate::anim_image::Picture;
use crate::app;
use crate::ui_thread;

const ART_WIDTH: u32 = 480;
const ART_HEIGHT: u32 = 120;
const ICON_PX: u32 = 16;

#[derive(Clone)]
pub(super) struct Banner {
    pub key: String,
    pub title: SharedString,
    pub play_time_in_seconds: f64,
    pub hero_url: String,
    pub art: Option<Picture>,
    pub icon: Option<Arc<RenderImage>>,
}

const STALE_AFTER: Duration = Duration::from_secs(300);

struct Entry {
    started: Instant,
    ready: bool,
    retry: bool,
    banners: Vec<Banner>,
    remaining: usize,
    waiters: Vec<WeakEntity<ProfilePage>>,
}

thread_local! {
    static STORE: RefCell<HashMap<String, Entry>> = RefCell::new(HashMap::new());
}

pub(super) struct Shown {
    pub loading: bool,
    pub banners: Vec<Banner>,
}

pub(super) fn shown(user_id: &str) -> Shown {
    STORE.with(|store| match store.borrow().get(user_id) {
        Some(entry) if entry.ready => Shown {
            loading: false,
            banners: entry.banners.clone(),
        },
        Some(entry) => Shown {
            loading: entry.started.elapsed() < STALE_AFTER,
            banners: Vec::new(),
        },
        None => Shown {
            loading: false,
            banners: Vec::new(),
        },
    })
}

fn notify(waiters: Vec<WeakEntity<ProfilePage>>, cx: &mut App) {
    for waiter in waiters {
        let _ = waiter.update(cx, |_, cx| cx.notify());
    }
}

fn with_entry<R>(user_id: &str, change: impl FnOnce(&mut Entry) -> R) -> Option<R> {
    STORE.with(|store| store.borrow_mut().get_mut(user_id).map(change))
}

fn finish_art(user_id: &str, key: &str, art: Option<Picture>, cx: &mut App) {
    let done = with_entry(user_id, |entry| {
        if let Some(banner) = entry.banners.iter_mut().find(|b| b.key == key) {
            banner.art = art;
        }
        entry.remaining = entry.remaining.saturating_sub(1);
        if entry.remaining == 0 {
            entry.ready = true;
        }
        let waiters = if entry.ready {
            std::mem::take(&mut entry.waiters)
        } else {
            Vec::new()
        };
        (entry.ready, waiters)
    });
    if let Some((true, waiters)) = done {
        notify(waiters, cx);
    }
}

fn load_art(user_id: String, game: &TopGame, cx: &mut App) {
    if game.art_url.is_empty() {
        finish_art(&user_id, &game.key, None, cx);
        return;
    }
    let key = game.key.clone();
    let failed_user = user_id.clone();
    let failed_key = key.clone();
    crate::images::load_processed_animated_or(
        game.art_url.clone(),
        |img| crate::anim_image::fill(img.into_rgba8(), ART_WIDTH, ART_HEIGHT),
        move |picture, cx| finish_art(&user_id, &key, Some(picture), cx),
        move |cx| finish_art(&failed_user, &failed_key, None, cx),
    );
}

fn load_icon(user_id: String, key: String, url: String, cx: &mut App) {
    crate::images::load_square(url, ICON_PX, cx, move |icon, cx| {
        let waiters = with_entry(&user_id, |entry| {
            if let Some(banner) = entry.banners.iter_mut().find(|b| b.key == key) {
                banner.icon = Some(icon);
            }
            entry.ready.then(|| entry.waiters.clone())
        });
        if let Some(Some(waiters)) = waiters {
            notify(waiters, cx);
        }
    });
}

fn loaded(user_id: String, top: TopGames, cx: &mut App) {
    let TopGames { games, complete } = top;
    let banners: Vec<Banner> = games
        .iter()
        .map(|game| Banner {
            key: game.key.clone(),
            title: game.title.clone().into(),
            play_time_in_seconds: game.play_time_in_seconds,
            hero_url: game.hero.url.clone(),
            art: None,
            icon: None,
        })
        .collect();
    let waiters = with_entry(&user_id, |entry| {
        entry.remaining = banners.len();
        entry.retry = !complete;
        entry.ready = banners.is_empty();
        entry.banners = banners;
        if entry.ready {
            std::mem::take(&mut entry.waiters)
        } else {
            Vec::new()
        }
    });
    if let Some(waiters) = waiters {
        notify(waiters, cx);
    }
    for game in &games {
        load_art(user_id.clone(), game, cx);
        if let Some(url) = game.icon_url.clone() {
            load_icon(user_id.clone(), game.key.clone(), url, cx);
        }
    }
}

pub(super) fn preload(user_id: &str, page: WeakEntity<ProfilePage>) {
    let existing = STORE.with(|store| {
        store.borrow_mut().get_mut(user_id).map(|entry| {
            let stale = !entry.ready && entry.started.elapsed() >= STALE_AFTER;
            if !entry.ready && !stale {
                entry.waiters.push(page.clone());
            }
            stale || (entry.ready && entry.retry)
        })
    });
    if existing == Some(false) {
        return;
    }
    STORE.with(|store| {
        store.borrow_mut().insert(
            user_id.to_string(),
            Entry {
                started: Instant::now(),
                ready: false,
                retry: false,
                banners: Vec::new(),
                remaining: 0,
                waiters: vec![page],
            },
        );
    });
    let (api, user) = (app::api(), user_id.to_string());
    let done_user = user.clone();
    ui_thread::background(|| {
        ui_thread::spawn(
            "profile-top-games",
            move || profile_banners::load_top_games(&api, &hydra_store::http_client(), &user),
            move |result, cx| match result {
                Ok(games) => loaded(done_user, games, cx),
                Err(error) => {
                    log::warn!(target: "renderer", "top game banners: {error}");
                    let waiters = STORE.with(|store| store.borrow_mut().remove(&done_user));
                    notify(waiters.map(|entry| entry.waiters).unwrap_or_default(), cx);
                }
            },
        );
    });
}
