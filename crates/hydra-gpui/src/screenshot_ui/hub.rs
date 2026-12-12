//! What every screenshot view shares, as one global entity the views
//! observe:
//!
//! - the spoiler and sensitive reveals (for the session, every list at
//!   once);
//! - likes in flight and the like button's 400ms lock / count roll;
//! - the pictures (`images::Store`) and the image refresher's cooldown;
//! - this session's local screenshots per game (read once, then kept up to
//!   date as they change) and the upload progress;
//! - the write bus: a like, an edit or a removal reaches every live feed.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, Global, RenderImage, SharedString, WeakEntity, Window,
};
use hydra_core::api::Options;
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::{self as logic, Edit, ImageRefresher, Patch, Screenshot};
use hydra_core::screenshots::mine;

use super::feed::Feed;
use super::images::{self, Pic, Store};
use super::{t, viewer_id};
use crate::components::modal::{self, Confirm};
use crate::components::toast;

/// LIKE_ANIMATION_DURATION_MS
pub const LIKE_ANIMATION_MS: f32 = 400.0;

/// One game's local screenshots.
#[derive(Default)]
pub struct LocalGame {
    pub list: Vec<LocalScreenshot>,
    pub loaded: bool,
    pub failed: bool,
    loading: bool,
    /// screenshots this view saw go from pending to uploaded
    pub uploaded_ids: HashSet<String>,
    /// bumped when one of them finished uploading (the feed refreshes)
    pub settled: u64,
}

impl LocalGame {
    /// The new list: track the uploads that finished, and bump `settled`
    /// when one did.
    fn replace(&mut self, list: Vec<LocalScreenshot>) {
        let was_pending: HashSet<&str> = self
            .list
            .iter()
            .filter(|s| mine::is_pending(s))
            .map(|s| s.client_id.as_str())
            .collect();
        let uploaded: HashSet<String> = list
            .iter()
            .filter(|s| {
                s.state == "uploaded"
                    && (self.uploaded_ids.contains(&s.client_id)
                        || was_pending.contains(s.client_id.as_str()))
            })
            .map(|s| s.client_id.clone())
            .collect();
        if list
            .iter()
            .any(|s| s.state == "uploaded" && was_pending.contains(s.client_id.as_str()))
        {
            self.settled += 1;
        }
        self.uploaded_ids = uploaded;
        self.list = list;
        self.loaded = true;
        self.failed = false;
    }
}

pub struct Hub {
    /// when each was revealed (the 0.2s blur / scale transition)
    revealed_spoilers: HashMap<String, Instant>,
    revealed_sensitive: HashMap<String, Instant>,
    /// local screenshots being deleted
    local_busy: HashSet<String>,
    liking: HashSet<String>,
    /// per screenshot: the like count before the last click, and when
    like_started: HashMap<String, (i64, Instant)>,
    pub(super) images: Store,
    refresher: ImageRefresher,
    /// screenshots whose image is being refreshed
    refreshing: HashSet<String>,
    feeds: Vec<WeakEntity<Feed>>,
    games: HashMap<String, LocalGame>,
    /// on-local-screenshots-change broadcasts so far
    snapshots: u64,
    upload_progress: HashMap<String, (String, f64)>,
}

struct HubGlobal(Entity<Hub>);

impl Global for HubGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Hub {
        revealed_spoilers: HashMap::new(),
        revealed_sensitive: HashMap::new(),
        local_busy: HashSet::new(),
        liking: HashSet::new(),
        like_started: HashMap::new(),
        images: Store::default(),
        refresher: ImageRefresher::default(),
        refreshing: HashSet::new(),
        feeds: Vec::new(),
        games: HashMap::new(),
        snapshots: 0,
        upload_progress: HashMap::new(),
    });
    cx.set_global(HubGlobal(entity.clone()));
    let weak = entity.downgrade();
    crate::screenshots::on_local_screenshots_change(move |list, cx| {
        let list = list.to_vec();
        let _ = weak.update(cx, |hub, cx| hub.on_local_change(list, cx));
    });
    let weak = entity.downgrade();
    crate::screenshots::on_upload_progress(move |progress, cx| {
        let progress = progress.clone();
        let _ = weak.update(cx, |hub, cx| {
            if matches!(progress.state.as_str(), "queued" | "uploading") {
                hub.upload_progress.insert(
                    progress.client_id.clone(),
                    (progress.state.clone(), progress.progress.unwrap_or(0.0)),
                );
            } else {
                hub.upload_progress.remove(&progress.client_id);
            }
            cx.notify();
        });
    });
}

pub fn hub(cx: &App) -> Entity<Hub> {
    cx.global::<HubGlobal>().0.clone()
}

fn game_key(shop: &str, object_id: &str) -> String {
    format!("{shop}:{object_id}")
}

impl Hub {
    // ---- spoilers and sensitive screenshots -----------------------------

    /// The screenshot is a spoiler not revealed yet.
    pub fn spoiler_hidden(&self, s: &Screenshot) -> bool {
        s.is_spoiler && !self.revealed_spoilers.contains_key(&s.id)
    }

    /// 0..1 since the screenshot was revealed (1: long ago or never hidden).
    pub fn reveal_progress(&self, id: &str, now: Instant) -> f32 {
        let at = match (
            self.revealed_spoilers.get(id),
            self.revealed_sensitive.get(id),
        ) {
            (Some(a), Some(b)) => Some((*a).max(*b)),
            (a, b) => a.or(b).copied(),
        };
        at.map_or(1.0, |at| {
            (now.duration_since(at).as_secs_f32() * 1000.0 / super::widgets::TRANSITION_MS).min(1.0)
        })
    }

    /// The screenshot is sensitive and hidden for `viewer` (`show`: the
    /// preference to show sensitive screenshots, read now).
    pub fn sensitive_hidden(&self, s: &Screenshot, viewer: Option<&str>, show: bool) -> bool {
        s.is_sensitive == Some(true)
            && !show
            && Some(s.owner.id.as_str()) != viewer
            && !self.revealed_sensitive.contains_key(&s.id)
    }

    pub fn reveal_spoiler(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.revealed_spoilers.contains_key(id) {
            self.revealed_spoilers
                .insert(id.to_string(), Instant::now());
            cx.notify();
        }
    }

    fn reveal_sensitive(&mut self, id: &str, spoiler: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.revealed_sensitive.entry(id.to_string()).or_insert(now);
        if spoiler {
            self.revealed_spoilers.entry(id.to_string()).or_insert(now);
        }
        cx.notify();
    }

    pub fn is_local_busy(&self, client_id: &str) -> bool {
        self.local_busy.contains(client_id)
    }

    // ---- likes ------------------------------------------------------------

    pub fn is_liking(&self, id: &str) -> bool {
        self.liking.contains(id)
    }

    /// The like button's animation (400ms after a click) and the count
    /// before it (the roll from the old number to the new one).
    pub fn like_roll(&self, id: &str, now: Instant) -> Option<(i64, f32)> {
        self.like_started.get(id).and_then(|(count, at)| {
            let t = now.duration_since(*at).as_secs_f32() * 1000.0 / LIKE_ANIMATION_MS;
            (t < 1.0).then_some((*count, t))
        })
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.like_started
            .values()
            .any(|(_, at)| now.duration_since(*at).as_secs_f32() * 1000.0 < LIKE_ANIMATION_MS)
            || self.images.animating(now)
            || self
                .revealed_spoilers
                .values()
                .chain(self.revealed_sensitive.values())
                .any(|at| {
                    now.duration_since(*at).as_secs_f32() * 1000.0 < super::widgets::TRANSITION_MS
                })
    }

    // ---- pictures ---------------------------------------------------------

    /// `url` decoded at least `width` device pixels wide.
    pub fn picture(&mut self, url: &str, width: u32, now: Instant, cx: &mut Context<Self>) -> Pic {
        let (pic, job) = self.images.get(url, url, width, None, now);
        self.start(job, cx);
        pic
    }

    /// `filter: blur(css_px)` of `url` drawn `width` device pixels wide: a
    /// quarter-size copy blurred on a worker (the GPU stretches it).
    pub fn picture_blurred(
        &mut self,
        url: &str,
        width: u32,
        css_px: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Pic {
        let small = (width / 4).max(16);
        let sigma = css_px * crate::app::scale() * small as f32 / width.max(1) as f32;
        let key = format!("blur{css_px}:{url}");
        let (pic, job) = self.images.get(&key, url, small, Some(sigma), now);
        self.start(job, cx);
        pic
    }

    fn start(&mut self, job: Option<images::Job>, cx: &mut Context<Self>) {
        if let Some(job) = job {
            let weak = cx.entity().downgrade();
            images::load(job, move |key, result, cx| {
                let _ = weak.update(cx, |hub, cx| {
                    hub.images.finish(&key, result);
                    cx.notify();
                });
            });
        }
    }

    pub fn thumbhash(&mut self, hash: Option<&str>, now: Instant) -> Option<Arc<RenderImage>> {
        hash.filter(|h| !h.is_empty())
            .and_then(|h| self.images.thumbhash(h, now))
    }

    pub fn sweep(&mut self, window: &mut Window, now: Instant) {
        self.images.sweep(window, now);
    }

    pub fn is_refreshing(&self, id: &str) -> bool {
        self.refreshing.contains(id)
    }

    // ---- the write bus ----------------------------------------------------

    pub(super) fn register(&mut self, feed: WeakEntity<Feed>) {
        self.feeds.retain(|f| f.upgrade().is_some());
        self.feeds.push(feed);
    }

    fn live_feeds(&mut self) -> Vec<Entity<Feed>> {
        self.feeds.retain(|f| f.upgrade().is_some());
        self.feeds.iter().filter_map(WeakEntity::upgrade).collect()
    }

    // ---- local screenshots ------------------------------------------------

    /// This game's local screenshots, loading them the first time.
    pub fn local_game(
        &mut self,
        shop: &str,
        object_id: &str,
        cx: &mut Context<Self>,
    ) -> &LocalGame {
        let key = game_key(shop, object_id);
        let needs_load = self
            .games
            .get(&key)
            .is_none_or(|g| !g.loaded && !g.loading && !g.failed);
        if needs_load {
            self.load_local(shop, object_id, cx);
        }
        self.games.entry(key).or_default()
    }

    /// The game's local screenshots (missing files pruned).
    fn load_local(&mut self, shop: &str, object_id: &str, cx: &mut Context<Self>) {
        let key = game_key(shop, object_id);
        let game = self.games.entry(key.clone()).or_default();
        game.loading = true;
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        let started = self.snapshots;
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "screenshots-local",
            // (reading the store can't fail)
            move || {
                if super::mock_enabled() {
                    return super::local_mock::for_game(&shop, &object_id);
                }
                crate::screenshots::local_screenshots_for_game(&shop, &object_id)
            },
            move |list, cx| {
                let _ = weak.update(cx, |hub, cx| {
                    let stale = hub.snapshots != started;
                    let game = hub.games.entry(key).or_default();
                    game.loading = false;
                    // a broadcast came in meanwhile: it is newer
                    if !(stale && game.loaded) {
                        game.replace(list);
                    }
                    cx.notify();
                });
            },
        );
    }

    /// A game's local screenshots without loading them.
    pub fn local_game_ref(&self, shop: &str, object_id: &str) -> Option<&LocalGame> {
        self.games.get(&game_key(shop, object_id))
    }

    /// Try again (the partial notice, the failed state).
    pub fn retry_local(&mut self, shop: &str, object_id: &str, cx: &mut Context<Self>) {
        if let Some(game) = self.games.get_mut(&game_key(shop, object_id)) {
            game.loaded = false;
            game.failed = false;
        }
        self.load_local(shop, object_id, cx);
        cx.notify();
    }

    pub(super) fn on_local_change(&mut self, list: Vec<LocalScreenshot>, cx: &mut Context<Self>) {
        self.snapshots += 1;
        for (key, game) in self.games.iter_mut() {
            let for_game: Vec<LocalScreenshot> = list
                .iter()
                .filter(|s| {
                    s.object_id
                        .as_deref()
                        .is_some_and(|id| game_key(&s.shop, id) == *key)
                })
                .cloned()
                .collect();
            game.replace(for_game);
        }
        cx.notify();
    }

    /// The upload status: queued / uploading with its progress (0..1).
    pub fn upload_status(&self, s: &LocalScreenshot) -> Option<(String, f64)> {
        if !matches!(s.state.as_str(), "queued" | "uploading") {
            return None;
        }
        Some(
            self.upload_progress
                .get(&s.client_id)
                .cloned()
                .unwrap_or_else(|| (s.state.clone(), s.upload_progress.unwrap_or(0.0))),
        )
    }
}

// ---- actions (from click handlers: no entity is being updated) ------------

/// Apply `edit` to every list that has the screenshot (through the bus).
pub fn apply_everywhere(id: &str, edit: &Edit, cx: &mut App) {
    let feeds = hub(cx).update(cx, |h, _| h.live_feeds());
    for feed in feeds {
        feed.update(cx, |f, cx| f.patch_item(id, edit, cx));
    }
    super::viewer::patch_detached(id, edit, cx);
    // Big Picture's own copies (its lightbox and feeds), when it is open
    crate::big_picture::apply_screenshot_edit(id, edit, cx);
}

/// The user's screenshots changed (the danger zone deleted some): every
/// game's local list and the games' own uploads are read again.
pub fn notify_my_game_screenshots_changed(cx: &mut App) {
    let hub = hub(cx);
    let feeds = hub.update(cx, |h, cx| {
        let games: Vec<String> = h.games.keys().cloned().collect();
        for key in games {
            if let Some((shop, object_id)) = key.split_once(':') {
                h.retry_local(shop, object_id, cx);
            }
        }
        h.live_feeds()
    });
    for feed in feeds {
        feed.update(cx, |f, cx| {
            if matches!(
                f.source(),
                Some(super::feed::Source::User { shop: Some(_), .. })
            ) {
                f.refresh(cx);
            }
        });
    }
}

/// Remove the screenshot from every list (through the bus).
pub fn remove_everywhere(id: &str, cx: &mut App) {
    let feeds = hub(cx).update(cx, |h, _| h.live_feeds());
    for feed in feeds {
        feed.update(cx, |f, cx| f.remove_item(id, cx));
    }
    // Big Picture's own lists, when it is open
    crate::big_picture::remove_screenshot(id, cx);
}

/// DELETE /profile/screenshots/:id (this viewer's delete and Big Picture's
/// lightbox): gone already counts as deleted; once it is gone it leaves
/// every list and the local record forgets it.
/// `done` gets the request's result.
pub fn delete_screenshot(
    id: String,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = logic::profile_screenshot_path(&id);
    crate::ui_thread::spawn(
        "screenshot-delete",
        move || {
            api.delete(&path, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        move |result, cx| {
            let gone = match &result {
                Ok(()) => true,
                Err(e) => logic::api_error_code(e) == Some("screenshots/not-found"),
            };
            if gone {
                remove_everywhere(&id, cx);
                let forget = vec![id];
                std::thread::spawn(move || {
                    crate::screenshots::forget_published_screenshots(&forget);
                });
            }
            done(result, cx);
        },
    );
}

/// An access error: not found removes it, private says so. True when handled.
pub(super) fn handle_access_error(s: &Screenshot, message: &str, cx: &mut App) -> bool {
    match logic::api_error_code(message) {
        Some("screenshots/not-found") => {
            super::viewer::mark_failure(&s.id, "unavailable", cx);
            remove_everywhere(&s.id, cx);
            toast::error(t("screenshot_unavailable"), cx);
            true
        }
        Some("screenshots/private") => {
            super::viewer::mark_failure(&s.id, "private", cx);
            toast::error(t("screenshot_private"), cx);
            true
        }
        _ => false,
    }
}

/// Like or unlike: optimistic, rolled back on error.
pub fn toggle_like(s: &Screenshot, cx: &mut App) {
    if viewer_id().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let started = hub(cx).update(cx, |h, cx| {
        if h.liking.contains(&s.id) || h.like_roll(&s.id, Instant::now()).is_some() {
            return false;
        }
        h.liking.insert(s.id.clone());
        h.like_started
            .insert(s.id.clone(), (s.like_count, Instant::now()));
        cx.notify();
        true
    });
    if !started {
        return;
    }
    let optimistic = logic::toggled_like(s);
    let previous = Patch {
        like_count: Some(s.like_count),
        liked_by_me: Some(s.liked_by_me),
        ..Patch::default()
    };
    let like = optimistic.liked_by_me == Some(true);
    apply_everywhere(&s.id, &Edit::Patch(optimistic), cx);
    let api = crate::app::api();
    let path = logic::like_path(&s.owner.id, &s.id);
    let screenshot = s.clone();
    crate::ui_thread::spawn(
        "screenshot-like",
        move || {
            let result = if like {
                api.put(&path, &serde_json::Value::Null, Options::default())
            } else {
                api.delete(&path, Options::default())
            };
            result.map(|_| ()).map_err(|e| e.to_string())
        },
        move |result, cx| {
            hub(cx).update(cx, |h, cx| {
                h.liking.remove(&screenshot.id);
                cx.notify();
            });
            if let Err(error) = result {
                log::error!(target: "renderer", "Failed to update screenshot like: {error}");
                apply_everywhere(&screenshot.id, &Edit::Patch(previous), cx);
                if !handle_access_error(&screenshot, &error, cx) {
                    toast::error(t("like_failed"), cx);
                }
            }
        },
    );
}

/// GET /users/:owner/screenshots/:id.
pub fn fetch_screenshot(
    owner: String,
    id: String,
    done: impl FnOnce(Result<Option<Screenshot>, String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let signed_in = viewer_id().is_some();
    crate::ui_thread::spawn(
        "screenshot-fetch",
        move || {
            api.get(
                &logic::user_screenshot_path(&owner, &id),
                &[],
                Options {
                    needs_auth: signed_in,
                    timeout: None,
                },
            )
            .map(|value| Screenshot::from_value(&value))
            .map_err(|e| e.to_string())
        },
        done,
    );
}

/// A broken (expired) image URL is fetched again, once per 30s per
/// screenshot; the new URLs patch every list.
pub fn refresh_image(s: &Screenshot, cx: &mut App) {
    let start = hub(cx).update(cx, |h, cx| {
        let ok = h.refresher.start(&s.id, crate::app::now_ms());
        if ok {
            h.refreshing.insert(s.id.clone());
            cx.notify();
        }
        ok
    });
    if !start {
        return;
    }
    let id = s.id.clone();
    fetch_screenshot(s.owner.id.clone(), s.id.clone(), move |result, cx| {
        hub(cx).update(cx, |h, cx| {
            h.refresher.finish(&id);
            h.refreshing.remove(&id);
            cx.notify();
        });
        match result {
            Ok(Some(fresh)) => apply_everywhere(
                &id,
                &Edit::Patch(Patch {
                    image_url: Some(fresh.image_url),
                    thumbnail_url: Some(fresh.thumbnail_url),
                    ..Patch::default()
                }),
                cx,
            ),
            Ok(None) => {}
            Err(error) => {
                log::error!(target: "renderer", "Failed to refresh screenshot: {error}");
                if let Some(failure) = logic::failure_for(logic::api_error_code(&error)) {
                    super::viewer::mark_failure(&id, failure, cx);
                }
            }
        }
    });
}

/// The sensitive screenshot modal, then `then` once revealed (the thumbnail
/// opens the viewer). "Always show" saves showSensitiveScreenshots.
pub fn request_sensitive_reveal(
    s: &Screenshot,
    then: Option<Box<dyn FnOnce(&mut Window, &mut App)>>,
    cx: &mut App,
) {
    let (id, spoiler) = (s.id.clone(), s.is_spoiler);
    let mut confirm = Confirm::new(
        t("sensitive_modal_title"),
        t(if spoiler {
            "sensitive_modal_description_spoiler"
        } else {
            "sensitive_modal_description"
        }),
        t("sensitive_modal_confirm"),
        t("cancel"),
        false,
        |_, _| {},
    );
    confirm.checkbox = Some(crate::app::tr("settings.screenshots_show_sensitive"));
    confirm.checkbox_hint = Some(t("sensitive_modal_settings_hint"));
    confirm.on_confirm = Box::new(move |always, window, cx| {
        if always {
            let mut patch = serde_json::Map::new();
            patch.insert("showSensitiveScreenshots".into(), true.into());
            crate::services::prefs::update(patch, cx);
        }
        hub(cx).update(cx, |h, cx| h.reveal_sensitive(&id, spoiler, cx));
        if let Some(then) = then {
            then(window, cx);
        }
    });
    modal::confirm(confirm, cx);
}

/// The hidden label for a blurred screenshot (sensitive, else spoiler).
pub fn hidden_label(sensitive: bool) -> SharedString {
    t(if sensitive {
        "sensitive_content"
    } else {
        "spoiler_reveal"
    })
}

/// Delete a local screenshot: the confirmation, then the deletion and its
/// toast.
pub fn request_local_delete(s: &LocalScreenshot, cx: &mut App) {
    let client_id = s.client_id.clone();
    let confirm = Confirm::new(
        t("delete_local_screenshot_title"),
        t("delete_local_screenshot_description"),
        t("delete"),
        t("cancel"),
        true,
        move |_, cx| {
            hub(cx).update(cx, |h, cx| {
                h.local_busy.insert(client_id.clone());
                cx.notify();
            });
            let id = client_id.clone();
            crate::ui_thread::spawn(
                "screenshot-local-delete",
                move || crate::screenshots::delete_local_screenshot(&id),
                move |_, cx| {
                    hub(cx).update(cx, |h, cx| {
                        h.local_busy.remove(&client_id);
                        cx.notify();
                    });
                    toast::success(t("screenshot_deleted"), cx);
                },
            );
        },
    );
    modal::confirm(confirm, cx);
}
