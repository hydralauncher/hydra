//! Hero art prefetch on hover: a game card or row the pointer rests on for
//! `DEBOUNCE` has its shop details, assets, hero and logo loaded before the
//! click, so the game page opens with its art ready instead of the
//! skeleton.
//!
//! - The details go into the same gameShopCache the page reads (a Steam
//!   answer is stored there; launchbox through `classics_data::fetch`), the
//!   image bytes into hydra-media's disk cache.
//! - The assets and the decoded hero and logo are kept here briefly (the
//!   last `ART_GAMES` games, `KEEP` each) and handed to the page:
//!   `data::fetch_assets` asks [`assets`], `PageImages::request` takes the
//!   decoded image ([`take_art`]) instead of decoding it again.
//! - Two worker threads of their own (the in-flight cap): the page's and the
//!   covers' image workers never queue behind a 4K hero. Only the newest
//!   hover waits; a game prefetched within `KEEP` isn't fetched again.
//!
//! The UI thread only records the hover (a mutex and a condvar notify).
//! `HYDRA_PREFETCH=0` turns it off (for A/B measurements).

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use hydra_store::steam;
use serde_json::Value;

use super::media::{self, Img, Recipe};

/// How long the pointer rests on a card before its game is prefetched.
const DEBOUNCE: Duration = Duration::from_millis(120);
/// Prefetches running at once (one thread each).
const WORKERS: usize = 2;
/// Prefetched art and assets not claimed by a page within this are dropped,
/// and a game hovered again after it is prefetched again.
const KEEP: Duration = Duration::from_secs(20);
/// Games whose decoded art is held at once.
const ART_GAMES: usize = 2;
/// Games whose assets are held at once.
const ASSET_GAMES: usize = 32;

/// The page's logo recipe (`apply_custom_art`).
pub(super) const LOGO: Recipe = Recipe::MaxWidth(600);

struct Job {
    shop: String,
    object_id: String,
    since: Instant,
    db: Arc<Db>,
    api: Arc<HydraApi>,
    locale: String,
    scale: f32,
}

impl Job {
    fn key(&self) -> String {
        game_key(&self.shop, &self.object_id)
    }
}

struct Art {
    game: String,
    key: String,
    img: Img,
    at: Instant,
}

#[derive(Default)]
struct State {
    /// The card under the pointer, waiting for its debounce.
    pending: Option<Job>,
    /// Games started recently (dedupe), oldest first.
    recent: VecDeque<(String, Instant)>,
    workers: usize,
    assets: VecDeque<(String, steam::Assets, Instant)>,
    art: Vec<Art>,
}

fn shared() -> &'static (Mutex<State>, Condvar) {
    static SHARED: OnceLock<(Mutex<State>, Condvar)> = OnceLock::new();
    SHARED.get_or_init(Default::default)
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    shared().0.lock().unwrap_or_else(|e| e.into_inner())
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("HYDRA_PREFETCH").map_or(true, |v| v != "0"))
}

fn game_key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

fn art_key(url: &str, recipe: Recipe) -> String {
    format!("{recipe:?} {url}")
}

/// The pointer entered (`on`) or left a game's card. UI thread.
pub fn hovered(shop: &str, object_id: &str, on: bool) {
    if !enabled() || shop.is_empty() || shop == "custom" || object_id.is_empty() {
        return;
    }
    if !on {
        cancel(shop, object_id);
        return;
    }
    let key = game_key(shop, object_id);
    let now = Instant::now();
    {
        let state = lock();
        if state.pending.as_ref().is_some_and(|p| p.key() == key)
            || state
                .recent
                .iter()
                .any(|(k, at)| *k == key && now.duration_since(*at) < KEEP)
        {
            return;
        }
    }
    let job = Job {
        shop: shop.to_string(),
        object_id: object_id.to_string(),
        since: now,
        db: crate::app::db(),
        api: crate::app::api(),
        locale: crate::app::i18n().language().to_string(),
        scale: crate::app::scale(),
    };
    let mut state = lock();
    state.pending = Some(job);
    while state.workers < WORKERS {
        state.workers += 1;
        let spawned = std::thread::Builder::new()
            .name(format!("hero-prefetch-{}", state.workers))
            .spawn(worker);
        if spawned.is_err() {
            state.workers -= 1;
            break;
        }
    }
    drop(state);
    shared().1.notify_one();
}

/// The game's page opened (it loads everything itself) or the pointer left
/// the card before the debounce: the waiting prefetch is dropped.
pub fn cancel(shop: &str, object_id: &str) {
    let key = game_key(shop, object_id);
    let mut state = lock();
    if state.pending.as_ref().is_some_and(|p| p.key() == key) {
        state.pending = None;
    }
}

/// The assets a prefetch loaded for this game, if it's recent.
pub(super) fn assets(shop: &str, object_id: &str) -> Option<steam::Assets> {
    let key = game_key(shop, object_id);
    let state = lock();
    state
        .assets
        .iter()
        .rev()
        .find(|(k, _, at)| *k == key && at.elapsed() < KEEP)
        .map(|(_, assets, _)| assets.clone())
}

/// A prefetched image decoded by `recipe` (handed over once). UI thread.
pub(super) fn take_art(url: &str, recipe: Recipe) -> Option<Img> {
    let key = art_key(url, recipe);
    let mut state = lock();
    let index = state.art.iter().position(|a| a.key == key)?;
    let art = state.art.swap_remove(index);
    (art.at.elapsed() < KEEP).then_some(art.img)
}

fn worker() {
    let (_, cvar) = shared();
    loop {
        let job = {
            let mut state = lock();
            loop {
                let now = Instant::now();
                state.art.retain(|a| now.duration_since(a.at) < KEEP);
                state
                    .recent
                    .retain(|(_, at)| now.duration_since(*at) < KEEP);
                state
                    .assets
                    .retain(|(_, _, at)| now.duration_since(*at) < KEEP);
                match state.pending.as_ref().map(|p| p.since + DEBOUNCE) {
                    Some(due) if due <= now => {
                        let job = state.pending.take().expect("pending job");
                        state.recent.push_back((job.key(), now));
                        break job;
                    }
                    Some(due) => {
                        state = cvar
                            .wait_timeout(state, due - now)
                            .unwrap_or_else(|e| e.into_inner())
                            .0;
                    }
                    // wake up once more to drop what nobody claimed
                    None if !state.art.is_empty() || !state.assets.is_empty() => {
                        state = cvar
                            .wait_timeout(state, KEEP)
                            .unwrap_or_else(|e| e.into_inner())
                            .0;
                    }
                    None => state = cvar.wait(state).unwrap_or_else(|e| e.into_inner()),
                }
            }
        };
        run(job);
        hydra_media::images::release_free_memory();
    }
}

/// What a page needs to show its hero: the details, the assets (with the
/// game's custom hero and logo), the decoded hero and logo.
fn run(job: Job) {
    // a hover's requests go behind the ones a screen is waiting on
    hydra_core::api_gate::with_priority(hydra_core::api_gate::Priority::Background, || {
        run_job(job)
    });
}

fn run_job(job: Job) {
    let started = Instant::now();
    let game = job.key();
    let http = hydra_store::http_client();
    let record: Option<Value> = job
        .db
        .get_in(keys::GAMES, &keys::game(&job.shop, &job.object_id));
    let custom = |key: &str| -> Option<String> {
        record
            .as_ref()
            .and_then(|r| r.get(key)?.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let mut art: Vec<(String, Recipe)> = Vec::new();
    let assets = if job.shop == "launchbox" {
        let (details, assets) =
            super::classics_data::fetch(Some(&job.db), Some(&job.api), &job.object_id, &job.locale);
        let classics =
            super::classics_data::classics(details.as_ref(), assets.as_ref(), record.as_ref());
        if let Some(cover) = classics.cover {
            // set_classics' cover recipe
            art.push((cover, Recipe::MaxWidth((400.0 * job.scale).ceil() as u32)));
        }
        let field = |key: &str| {
            assets
                .as_ref()
                .and_then(|a| a.get(key))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        steam::Assets {
            hero: field("libraryHeroImageUrl"),
            hero_position_y: None,
            logo: field("logoImageUrl"),
            cover: field("coverImageUrl"),
            library: field("libraryImageUrl"),
            icon: field("iconUrl"),
        }
    } else {
        let app_id = if job.shop == "steam" {
            job.object_id.parse::<u64>().unwrap_or(0)
        } else {
            0
        };
        let assets = std::thread::scope(|scope| {
            if app_id > 0 {
                let (db, locale) = (&job.db, &job.locale);
                scope.spawn(move || super::data::load_details(db, app_id, locale));
            }
            super::data::load_assets(&job.db, &job.api, &job.shop, &job.object_id, app_id)
        });
        lock()
            .assets
            .push_back((game.clone(), assets.clone(), Instant::now()));
        assets
    };
    {
        let mut state = lock();
        while state.assets.len() > ASSET_GAMES {
            state.assets.pop_front();
        }
    }
    if let Some(hero) = custom("customHeroImageUrl").or(assets.hero) {
        art.insert(0, (hero, Recipe::Full));
    }
    if let Some(logo) = custom("customLogoImageUrl").or(assets.logo) {
        art.push((logo, LOGO));
    }
    let mut loaded = 0;
    for (url, recipe) in &art {
        let Some(img) = media::load(&http, url, *recipe) else {
            continue;
        };
        loaded += 1;
        let mut state = lock();
        state.art.push(Art {
            game: game.clone(),
            key: art_key(url, *recipe),
            img,
            at: Instant::now(),
        });
        keep_newest_games(&mut state.art, ART_GAMES);
    }
    if loaded == 0 && !art.is_empty() {
        // offline or a broken link: a later hover tries again
        lock().recent.retain(|(k, _)| *k != game);
    }
    eprintln!(
        "prefetch: {game} in {} ms ({loaded}/{} images)",
        started.elapsed().as_millis(),
        art.len()
    );
}

/// Drop the art of all but the `games` most recently prefetched games.
fn keep_newest_games(art: &mut Vec<Art>, games: usize) {
    let mut newest: Vec<&str> = Vec::new();
    for a in art.iter().rev() {
        if !newest.contains(&a.game.as_str()) {
            newest.push(&a.game);
        }
    }
    if newest.len() <= games {
        return;
    }
    let keep: Vec<String> = newest[..games].iter().map(|g| g.to_string()).collect();
    art.retain(|a| keep.contains(&a.game));
}
