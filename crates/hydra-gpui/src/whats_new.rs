//! The "what's new" window: the newest release notes the site lists
//! (`changelog/releases.json`) that aren't newer than the running app, in a
//! tall modal over the app. It opens by itself once per release (on the
//! first run too) and records the release once it has been drawn.
//!
//! The modal's card is 720px wide and as tall as the window allows (the
//! backdrop's 24px around it); its content pads 24px 32px 96px. From the
//! top: the cover (3:1, opens full size), the version and the date and
//! author (mono, uppercase), the title, the release's markdown in the site's
//! changelog styles (15px on 24px lines; its videos play inline with the
//! game page's player and go fullscreen, its pictures open full size), the
//! link to the full release notes, then the discussion: the reactions on
//! the left, the comment count, the comment field, and the comments with
//! their replies (most liked first), more of them loading as the list
//! scrolls near its end, under two skeleton rows.
//!
//! A pill floats 20px over the card's bottom edge while the discussion is
//! below the fold: the three reactions and the comment count, which scrolls
//! down to the discussion. It scales to .85 and fades out (140ms,
//! cubic-bezier(.4,0,1,1)) once the discussion is in view, and back in
//! (220ms scale / 160ms opacity, cubic-bezier(.2,0,0,1)); no motion under
//! reduced motion.
//!
//! Reactions, likes and comments need a signed-in user (the sign-in window
//! opens otherwise). Reactions and likes change at once and go back if the
//! API refuses them; a new comment shows once the API has it (the public
//! comment list is cached at the edge, so it isn't read again).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, BoxShadow, ClickEvent, Context, DispatchPhase, Entity,
    FocusHandle, FontWeight, Global, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    MouseUpEvent, ObjectFit, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, actions, canvas, div, img, point, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::changelog::{self, Comment, Release};
use hydra_i18n::Arg;

use crate::app::{tr, tr_count, tr_with};
use crate::assets::icon;
use crate::components::modal::{Extras, ModalAnim, ModalSpec, modal_frame_box_with};
use crate::components::text_field::text_state;
use crate::components::{ButtonTheme, button};
use crate::game::media::{Player, paint_frame};
use crate::game::player_ui::{self, Chrome, Host, Parts, Variant};
use crate::pages::recompilation::markdown::{self, Block, Loaded, Look};
use crate::theme::{self, Tween, black, hex, white};

/// Where the releases come from (and their media paths are relative to).
const SITE: &str = "https://hydralauncher.gg";
/// The release last shown (its id).
const SEEN_KEY: &str = "whatsNewSeenRelease";
/// After the start, so the window doesn't race the app's own first frames.
const START_DELAY: Duration = Duration::from_secs(3);

const CARD_WIDTH: f32 = 720.;
const PAD_X: f32 = 32.;
/// The content column: the card inside its 1px border and the padding.
const COLUMN: f32 = CARD_WIDTH - 2. - 2. * PAD_X;
const SKELETON_BAND: u32 = 0x444444;
/// How close to the end of the list (px) the next page starts loading.
const LOAD_AHEAD: f32 = 600.;
/// The discussion counts as in view once its top is this far above the
/// card's bottom edge.
const IN_VIEW_MARGIN: f32 = 120.;
const JUMP_MS: f32 = 450.;
/// Space left above the discussion when the pill scrolls to it.
const JUMP_MARGIN: f32 = 24.;
/// Videos (and pictures still loading) are 16:9; the cover is 3:1.
const VIDEO_ASPECT: f32 = 16. / 9.;
const COVER_ASPECT: f32 = 3.;
/// The floating pill: its height, its distance from the card's bottom and
/// the scale it grows from (and shrinks back to).
const PILL_HEIGHT: f32 = 44.;
const PILL_BOTTOM: f32 = 20.;
const PILL_START_SCALE: f32 = 0.85;
/// Pictures' and videos' corners (the site's 8px), and the picture's own
/// inside their 1px border: GPUI clips children to a square box, so the
/// picture is rounded itself or its corners cover the border's.
const MEDIA_RADIUS: f32 = 8.;
const MEDIA_INNER_RADIUS: f32 = MEDIA_RADIUS - 1.;
/// The picture viewer's close button.
const ROUND_BUTTON: f32 = 36.;
/// Comment and reply avatars.
const AVATAR: f32 = 56.;
const REPLY_AVATAR: f32 = 44.;
/// The comment field's line height and its padding (top and bottom, with
/// the border).
const FIELD_LINE: f32 = 20.;
const FIELD_CHROME: f32 = 22.;

/// The reaction kinds (the API's order) and their emoji.
const EMOJI: [&str; 3] = ["🔥", "👍", "👀"];

actions!(whats_new, [CloseWhatsNew]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![
        gpui::KeyBinding::new("escape", CloseWhatsNew, Some("WhatsNew > EditableText")),
        gpui::KeyBinding::new("escape", CloseWhatsNew, Some("WhatsNew")),
    ]
}

/// One video in the release's body.
struct Video {
    src: String,
    poster: Option<String>,
}

struct Open {
    release: Release,
    /// "Welcome back!" for someone who has used Hydra (signed in or with a
    /// library), else the first-run title.
    welcome_back: bool,
    blocks: Vec<Block>,
    videos: Vec<Video>,
    /// The body's pictures (not videos), once per time each is shown.
    pictures: Vec<String>,
    /// Every picture: the cover, the body's, the posters and the avatars.
    images: HashMap<String, Loaded>,
    requested: HashSet<String>,
    /// The pictures that couldn't be read.
    failed: HashSet<String>,
    anim: ModalAnim,
    recorded: bool,
    counts: [i64; 3],
    /// The viewer's reactions, by kind.
    reactions: Choices,
    /// The comments the viewer likes, by ID.
    likes: Choices,
    /// The API session the viewer's state was read for.
    auth_generation: u64,
    comments: Vec<Comment>,
    total: i64,
    cursor: Option<String>,
    loading: bool,
    loaded: bool,
    load_failed: bool,
    posting: bool,
    post_error: Option<SharedString>,
    /// The comment whose reply field is open.
    reply_to: Option<String>,
    /// The video playing (its index in `videos`).
    active: Option<usize>,
    video_hovered: bool,
    fullscreen: bool,
    os_fullscreen: bool,
    os_fullscreen_ours: bool,
    /// The picture shown full size.
    viewer: Option<String>,
    pill: Tween,
    pill_on: bool,
    /// The discussion's top in window coordinates, from its last paint.
    discussion_top: Rc<Cell<Option<f32>>>,
    /// The scroll to the discussion: from, to, start.
    jump: Option<(f32, f32, Instant)>,
    since: Instant,
}

/// The viewer's reactions (or comment likes): what they chose, as drawn,
/// what the API has, and the request out for each. One request at a time
/// per reaction or comment: a choice made while one is out is sent when it
/// answers, so answers can't arrive out of order.
#[derive(Default)]
struct Choices {
    chosen: HashSet<String>,
    saved: HashSet<String>,
    /// The state sent, by key, while its answer is out.
    sending: HashMap<String, bool>,
}

fn set_member(set: &mut HashSet<String>, key: &str, on: bool) {
    if on {
        set.insert(key.to_string());
    } else {
        set.remove(key);
    }
}

impl Choices {
    fn has(&self, key: &str) -> bool {
        self.chosen.contains(key)
    }

    /// Nothing out and nothing left to send.
    fn settled(&self, key: &str) -> bool {
        !self.sending.contains_key(key) && self.has(key) == self.saved.contains(key)
    }

    /// The viewer's choices as the API has them (one with a request out
    /// keeps the viewer's).
    fn load(&mut self, saved: Vec<String>) {
        self.saved = saved.into_iter().collect();
        let mut chosen: HashSet<String> = self
            .saved
            .iter()
            .filter(|k| !self.sending.contains_key(*k))
            .cloned()
            .collect();
        chosen.extend(
            self.chosen
                .iter()
                .filter(|k| self.sending.contains_key(*k))
                .cloned(),
        );
        self.chosen = chosen;
    }

    /// Flips `key`: whether it is on now, and the state to send.
    fn flip(&mut self, key: &str) -> (bool, Option<bool>) {
        let on = !self.has(key);
        set_member(&mut self.chosen, key, on);
        (on, self.next(key))
    }

    /// The state to send for `key`: the viewer's choice when the API has
    /// another one and no request is out.
    fn next(&mut self, key: &str) -> Option<bool> {
        let on = self.has(key);
        if self.sending.contains_key(key) || on == self.saved.contains(key) {
            return None;
        }
        self.sending.insert(key.to_string(), on);
        Some(on)
    }

    /// The API's answer to `on` for `key`. Accepted, it is the API's state;
    /// refused, the viewer's choice goes back to the API's unless they
    /// changed it since. Gives the choice not sent yet (+1 / -1 / 0, the
    /// drawn count against the API's) and the next state to send.
    fn answered(&mut self, key: &str, on: bool, accepted: bool) -> (i64, Option<bool>) {
        self.sending.remove(key);
        if accepted {
            set_member(&mut self.saved, key, on);
        } else if self.has(key) == on {
            let saved = self.saved.contains(key);
            set_member(&mut self.chosen, key, saved);
        }
        let pending = i64::from(self.has(key)) - i64::from(self.saved.contains(key));
        (pending, self.next(key))
    }
}

pub struct WhatsNew {
    current: Option<Open>,
    focus: FocusHandle,
    composer: Entity<EditableTextState>,
    reply: Entity<EditableTextState>,
    player: Option<Player>,
    chrome: Chrome,
    _subs: Vec<gpui::Subscription>,
}

struct WhatsNewGlobal(Entity<WhatsNew>);

impl Global for WhatsNewGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let composer = text_state(cx);
        let reply = text_state(cx);
        let mut subs = Vec::new();
        for state in [&composer, &reply] {
            subs.push(cx.subscribe(
                state,
                move |w: &mut WhatsNew, state, _: &TextChanged, cx| {
                    // the API's limit; editing clears the error
                    let text = state.read(cx).as_str().to_string();
                    if text.chars().count() > changelog::MAX_COMMENT_CHARS {
                        let cut: String = text.chars().take(changelog::MAX_COMMENT_CHARS).collect();
                        state.update(cx, |t, cx| t.emplace(&cut, cx));
                    }
                    if let Some(o) = w.current.as_mut() {
                        o.post_error = None;
                    }
                    cx.notify();
                },
            ));
        }
        WhatsNew {
            current: None,
            focus: cx.focus_handle(),
            composer,
            reply,
            player: None,
            chrome: Chrome::default(),
            _subs: subs,
        }
    });
    cx.set_global(WhatsNewGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<WhatsNew>> {
    cx.try_global::<WhatsNewGlobal>().map(|g| g.0.clone())
}

/// After the start: the newest release the app has, unless it was shown
/// already. Test runs skip it; `HYDRA_DEV_WHATS_NEW=1` shows it anyway (and
/// records nothing), `HYDRA_DEV_WHATS_NEW=<site>` from another copy of the
/// site (`http://127.0.0.1:4321`).
static STARTUP_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn mark_startup_checked() {
    STARTUP_CHECKED.store(true, std::sync::atomic::Ordering::Release);
}

pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).current.is_some())
}

pub fn startup_pending(cx: &App) -> bool {
    !STARTUP_CHECKED.load(std::sync::atomic::Ordering::Acquire) || is_open(cx)
}

pub fn schedule(cx: &mut App) {
    let dev = std::env::var("HYDRA_DEV_WHATS_NEW").ok();
    let forced = dev.is_some();
    if !forced && hydra_core::test_mode::account_writes_blocked() {
        mark_startup_checked();
        return;
    }
    let site = dev
        .filter(|v| v.starts_with("http"))
        .map(|v| v.trim_end_matches('/').to_string())
        .unwrap_or_else(|| SITE.to_string());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(START_DELAY).await;
        cx.update(|_| check(site, forced));
    })
    .detach();
}

/// The site's language for the app's: the changelog is in English,
/// Portuguese, Spanish and Russian.
fn site_language(app: &str) -> Option<&'static str> {
    match app.split(['-', '_']).next().unwrap_or_default() {
        "pt" => Some("pt"),
        "es" => Some("es"),
        "ru" => Some("ru"),
        _ => None,
    }
}

fn releases_url(site: &str, language: Option<&str>) -> String {
    match language {
        Some(lang) => format!("{site}/{lang}/changelog/releases.json"),
        None => format!("{site}/changelog/releases.json"),
    }
}

fn fetch_releases(url: &str) -> Result<Vec<Release>, String> {
    let text = hydra_store::http_client()
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.text())
        .map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(changelog::parse_releases(&value))
}

/// The English list decides the release (a translation can lag behind);
/// the user's language's copy of it is shown when there is one.
fn check(site: String, forced: bool) {
    let language = site_language(crate::app::i18n().language());
    let version = hydra_core::config::app_version();
    crate::ui_thread::spawn(
        "whats-new",
        move || {
            let english = fetch_releases(&releases_url(&site, None))?;
            let Some(release) = changelog::pick_release(&english, version).cloned() else {
                return Ok(None);
            };
            let localized = language
                .and_then(|lang| fetch_releases(&releases_url(&site, Some(lang))).ok())
                .and_then(|list| list.into_iter().find(|r| r.id == release.id));
            Ok::<_, String>(Some(localized.unwrap_or(release)))
        },
        move |result, cx| {
            match result {
                Ok(Some(release)) => {
                    let seen = crate::app::storage_get(SEEN_KEY);
                    if forced || seen.as_deref() != Some(release.id.as_str()) {
                        open(release, forced, cx);
                    }
                }
                Ok(None) => {}
                Err(e) => log::warn!("what's new: couldn't read the releases: {e}"),
            }
            mark_startup_checked();
        },
    );
}

fn open(release: Release, forced: bool, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let welcome_back = crate::app::api().is_logged_in() || !crate::app::library().is_empty();
    entity.update(cx, |w, cx| {
        w.start(release, welcome_back, cx);
        if forced && let Some(o) = w.current.as_mut() {
            // a dev run doesn't take the real one's turn
            o.recorded = true;
        }
        cx.notify();
    });
}

/// `![](video.mp4 "poster.webp")`: each video's poster, by the video's
/// resolved source.
fn video_posters(markdown: &str, base: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = markdown;
    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find(')') else { break };
        let inner = rest[..end].trim();
        let (src, title) = match inner.split_once(char::is_whitespace) {
            Some((src, title)) => (src, Some(title.trim().trim_matches('"'))),
            None => (inner, None),
        };
        if is_video(src)
            && let (Some(src), Some(poster)) = (
                markdown::https_url(src, base),
                title.and_then(|t| markdown::https_url(t, base)),
            )
        {
            out.insert(src, poster);
        }
        rest = &rest[end..];
    }
    out
}

fn is_video(src: &str) -> bool {
    let path = src
        .split(['?', '#'])
        .next()
        .unwrap_or(src)
        .to_ascii_lowercase();
    [".mp4", ".webm", ".mov"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

/// "https://hydralauncher.gg/pt/changelog/4.4.1" -> "https://hydralauncher.gg/".
fn origin_of(url: &str) -> String {
    url.find("://")
        .and_then(|i| url[i + 3..].find('/').map(|j| &url[..i + 3 + j]))
        .map(|origin| format!("{origin}/"))
        .unwrap_or_else(|| format!("{SITE}/"))
}

impl WhatsNew {
    fn start(&mut self, release: Release, welcome_back: bool, cx: &mut Context<Self>) {
        let base = origin_of(&release.url);
        let blocks = markdown::parse(
            &release.body,
            &markdown::Base {
                links: base.clone(),
                images: base.clone(),
            },
        );
        let posters = video_posters(&release.body, &base);
        let (mut videos, mut pictures) = (Vec::new(), Vec::new());
        for src in markdown::image_sources(&blocks) {
            if is_video(&src) {
                let poster = posters.get(&src).cloned();
                videos.push(Video { src, poster });
            } else {
                pictures.push(src);
            }
        }
        self.composer.update(cx, |t, cx| t.emplace("", cx));
        self.reply.update(cx, |t, cx| t.emplace("", cx));
        let slug = release.id.clone();
        let mut open = Open {
            release,
            welcome_back,
            blocks,
            videos,
            pictures,
            images: HashMap::new(),
            requested: HashSet::new(),
            failed: HashSet::new(),
            anim: ModalAnim::opening(),
            recorded: false,
            counts: [0; 3],
            reactions: Choices::default(),
            likes: Choices::default(),
            auth_generation: crate::app::api().auth_generation(),
            comments: Vec::new(),
            total: 0,
            cursor: None,
            loading: false,
            loaded: false,
            load_failed: false,
            posting: false,
            post_error: None,
            reply_to: None,
            active: None,
            video_hovered: false,
            fullscreen: false,
            os_fullscreen: false,
            os_fullscreen_ours: false,
            viewer: None,
            pill: Tween::new(0.0, 220.0, pill_in),
            pill_on: false,
            discussion_top: Rc::new(Cell::new(None)),
            jump: None,
            since: Instant::now(),
        };
        let mut wanted: Vec<String> = open.release.cover.iter().cloned().collect();
        wanted.extend(open.pictures.iter().cloned());
        wanted.extend(open.videos.iter().filter_map(|v| v.poster.clone()));
        for url in wanted {
            request_image(&mut open, url, cx);
        }
        self.current = Some(open);
        self.load_reactions(&slug);
        self.load_mine(&slug);
        self.load_comments(cx);
    }

    fn load_reactions(&mut self, slug: &str) {
        let slug = slug.to_string();
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "whats-new-reactions",
            {
                let slug = slug.clone();
                move || changelog::reactions(&api, &slug)
            },
            move |result, cx| {
                let Ok(counts) = result else { return };
                with_open(&slug, cx, |o| o.counts = counts);
            },
        );
    }

    fn load_mine(&mut self, slug: &str) {
        let api = crate::app::api();
        if !api.is_logged_in() {
            return;
        }
        let slug = slug.to_string();
        let generation = api.auth_generation();
        crate::ui_thread::spawn(
            "whats-new-mine",
            {
                let slug = slug.clone();
                move || changelog::mine(&api, &slug)
            },
            move |result, cx| {
                let Ok(mine) = result else { return };
                with_account(&slug, generation, cx, |o| {
                    o.reactions.load(mine.reactions);
                    o.likes.load(mine.liked);
                });
            },
        );
    }

    /// The next page of comments (the first one when none came yet).
    fn load_comments(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        if o.loading || (o.loaded && o.cursor.is_none()) {
            return;
        }
        o.loading = true;
        o.load_failed = false;
        let slug = o.release.id.clone();
        let cursor = o.cursor.clone();
        let api = crate::app::api();
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "whats-new-comments",
            {
                let slug = slug.clone();
                move || changelog::comments(&api, &slug, cursor.as_deref())
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    let Some(o) = w.current.as_mut().filter(|o| o.release.id == slug) else {
                        return;
                    };
                    o.loading = false;
                    match result {
                        Ok(page) => {
                            o.loaded = true;
                            // a page from the cache can be older than a
                            // comment posted here: the count never goes down
                            o.total = o.total.max(page.total);
                            o.cursor = page.next_cursor;
                            // a comment that moved between pages (top order)
                            // shows once
                            let known: HashSet<String> =
                                o.comments.iter().map(|c| c.id.clone()).collect();
                            o.comments
                                .extend(page.items.into_iter().filter(|c| !known.contains(&c.id)));
                        }
                        Err(e) => {
                            log::warn!("what's new: couldn't load the comments: {e:?}");
                            o.load_failed = true;
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Closes the picture or the full-screen video first. False when that was
    /// all there was to close.
    fn close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(o) = self.current.as_mut() else {
            return false;
        };
        if o.viewer.take().is_some() {
            cx.notify();
            return false;
        }
        if o.fullscreen {
            o.fullscreen = false;
            cx.notify();
            return false;
        }
        if o.anim.closing {
            return false;
        }
        o.anim.close();
        if let Some(p) = self.player.as_mut() {
            p.pause();
        }
        cx.notify();
        true
    }

    /// Signed in, or the sign-in window opens (and false).
    fn signed_in(cx: &mut App) -> bool {
        if crate::app::api().is_logged_in() {
            return true;
        }
        crate::services::auth::sign_in(cx);
        false
    }

    fn toggle_reaction(&mut self, index: usize, cx: &mut Context<Self>) {
        if !Self::signed_in(cx) {
            return;
        }
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let (on, send) = o.reactions.flip(changelog::REACTION_KINDS[index]);
        o.counts[index] = (o.counts[index] + if on { 1 } else { -1 }).max(0);
        if let Some(on) = send {
            send_reaction(o.release.id.clone(), o.auth_generation, index, on);
        }
        cx.notify();
    }

    fn toggle_like(&mut self, id: String, cx: &mut Context<Self>) {
        if !Self::signed_in(cx) {
            return;
        }
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let (on, send) = o.likes.flip(&id);
        let delta = if on { 1 } else { -1 };
        set_likes(&mut o.comments, &id, |likes| (likes + delta).max(0));
        if let Some(on) = send {
            send_like(o.release.id.clone(), o.auth_generation, id, on);
        }
        cx.notify();
    }

    /// Posts the comment field (or the open reply field).
    fn post(&mut self, reply: bool, cx: &mut Context<Self>) {
        if !Self::signed_in(cx) {
            return;
        }
        let state = if reply { &self.reply } else { &self.composer };
        let body = state.read(cx).as_str().trim().to_string();
        let Some(o) = self.current.as_mut() else {
            return;
        };
        if body.is_empty() || o.posting {
            return;
        }
        let parent = if reply {
            let Some(parent) = o.reply_to.clone() else {
                return;
            };
            Some(parent)
        } else {
            None
        };
        o.posting = true;
        o.post_error = None;
        let slug = o.release.id.clone();
        let api = crate::app::api();
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "whats-new-comment",
            {
                let (slug, parent) = (slug.clone(), parent.clone());
                move || changelog::post_comment(&api, &slug, &body, parent.as_deref())
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    let Some(o) = w.current.as_mut().filter(|o| o.release.id == slug) else {
                        return;
                    };
                    o.posting = false;
                    match result {
                        Ok(comment) => {
                            o.total += 1;
                            if let Some(avatar) = comment.author.profile_image_url.clone() {
                                request_image(o, avatar, cx);
                            }
                            match &parent {
                                Some(parent) => {
                                    if let Some(c) = o.comments.iter_mut().find(|c| &c.id == parent)
                                    {
                                        c.replies.push(comment);
                                        c.reply_count += 1;
                                    }
                                    o.reply_to = None;
                                    w.reply.update(cx, |t, cx| t.emplace("", cx));
                                }
                                None => {
                                    o.comments.insert(0, comment);
                                    w.composer.update(cx, |t, cx| t.emplace("", cx));
                                }
                            }
                        }
                        Err(e) => {
                            log::warn!("what's new: comment refused: {e:?}");
                            o.post_error = Some(tr("whats_new.comment_failed"));
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    fn play_video(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let Some(video) = o.videos.get(index) else {
            return;
        };
        if let Some(mut old) = self.player.take() {
            old.pause();
            old.release(window);
        }
        self.player = Some(Player::open(
            index,
            video.src.clone(),
            Vec::new(),
            720,
            true,
            None,
        ));
        self.chrome = Chrome::default();
        self.chrome.wake();
        o.active = Some(index);
        cx.notify();
    }

    /// A press on the playing video: play / pause, a double press goes
    /// fullscreen.
    fn press_video(&mut self, ev: &ClickEvent, cx: &mut Context<Self>) {
        if let Some(p) = self.player.as_mut() {
            if p.playing && !p.ended {
                p.pause();
            } else {
                p.play();
            }
            let playing = p.playing;
            self.chrome.flash(playing);
            self.chrome.wake();
        }
        if ev.click_count() == 2 {
            self.toggle_video_fullscreen(Variant::Inline, Instant::now());
        }
        cx.notify();
    }

    /// Fullscreen video also makes the window fullscreen, and leaving it
    /// restores the window unless it was fullscreen before (the game page's
    /// rule).
    fn sync_os_fullscreen(&mut self, window: &mut Window) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let want = o.fullscreen && !o.anim.closing;
        if want && !o.os_fullscreen {
            o.os_fullscreen = true;
            o.os_fullscreen_ours = !window.is_fullscreen();
            if o.os_fullscreen_ours {
                window.toggle_fullscreen();
            }
        } else if !want && o.os_fullscreen {
            o.os_fullscreen = false;
            if std::mem::take(&mut o.os_fullscreen_ours) && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
        }
    }

    /// Scrolls the content to the discussion.
    fn jump_to_discussion(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_mut() else {
            return;
        };
        let handle = &o.anim.scroll.handle;
        let Some(top) = o.discussion_top.get() else {
            return;
        };
        let viewport = handle.bounds();
        let max = f32::from(handle.max_offset().y).max(0.0);
        let offset = -f32::from(handle.offset().y);
        let to = (top - f32::from(viewport.origin.y) + offset - JUMP_MARGIN).clamp(0.0, max);
        if theme::reduced_motion() {
            handle.set_offset(point(px(0.), px(-to)));
        } else {
            o.jump = Some((offset, to, Instant::now()));
        }
        cx.notify();
    }
}

/// The pill's ease in (cubic-bezier(.2,0,0,1)) and out (.4,0,1,1).
fn pill_in(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.0, 0.0, 1.0, t)
}

fn pill_out(t: f32) -> f32 {
    theme::cubic_bezier(0.4, 0.0, 1.0, 1.0, t)
}

fn set_likes(comments: &mut [Comment], id: &str, f: impl Fn(i64) -> i64) {
    for c in comments.iter_mut() {
        if c.id == id {
            c.likes = f(c.likes);
            return;
        }
        for r in c.replies.iter_mut() {
            if r.id == id {
                r.likes = f(r.likes);
                return;
            }
        }
    }
}

/// `f` on the window's release when it is still `slug`'s, then a redraw.
fn with_open(slug: &str, cx: &mut App, f: impl FnOnce(&mut Open)) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |w, cx| {
        if let Some(o) = w.current.as_mut().filter(|o| o.release.id == slug) {
            f(o);
            cx.notify();
        }
    });
}

/// [`with_open`] for an answer about the viewer's own choices: dropped
/// when the account changed since the request went out.
fn with_account(slug: &str, generation: u64, cx: &mut App, f: impl FnOnce(&mut Open)) {
    if crate::app::api().auth_generation() != generation {
        return;
    }
    with_open(slug, cx, |o| {
        if o.auth_generation == generation {
            f(o);
        }
    });
}

/// Sends a reaction; once it answers, the viewer's latest choice if it
/// changed meanwhile.
fn send_reaction(slug: String, generation: u64, index: usize, on: bool) {
    let kind = changelog::REACTION_KINDS[index];
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "whats-new-react",
        {
            let slug = slug.clone();
            move || changelog::react(&api, &slug, kind, on)
        },
        move |result, cx| {
            let mut again = None;
            with_account(&slug, generation, cx, |o| {
                let before = o.reactions.has(kind);
                let (pending, next) = o.reactions.answered(kind, on, result.is_ok());
                match result {
                    Ok(counts) => {
                        for (i, other) in changelog::REACTION_KINDS.iter().enumerate() {
                            if i == index {
                                o.counts[i] = (counts[i] + pending).max(0);
                            } else if o.reactions.settled(other) {
                                o.counts[i] = counts[i];
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("what's new: reaction refused: {e:?}");
                        let undo = i64::from(o.reactions.has(kind)) - i64::from(before);
                        o.counts[index] = (o.counts[index] + undo).max(0);
                    }
                }
                again = next;
            });
            if let Some(on) = again {
                send_reaction(slug, generation, index, on);
            }
        },
    );
}

/// [`send_reaction`] for a comment's like.
fn send_like(slug: String, generation: u64, id: String, on: bool) {
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "whats-new-like",
        {
            let (slug, id) = (slug.clone(), id.clone());
            move || changelog::like_comment(&api, &slug, &id, on)
        },
        move |result, cx| {
            let mut again = None;
            with_account(&slug, generation, cx, |o| {
                let before = o.likes.has(&id);
                let (pending, next) = o.likes.answered(&id, on, result.is_ok());
                match result {
                    Ok(likes) => set_likes(&mut o.comments, &id, |_| (likes + pending).max(0)),
                    Err(e) => {
                        log::warn!("what's new: like refused: {e:?}");
                        let undo = i64::from(o.likes.has(&id)) - i64::from(before);
                        set_likes(&mut o.comments, &id, |likes| (likes + undo).max(0));
                    }
                }
                again = next;
            });
            if let Some(on) = again {
                send_like(slug, generation, id, on);
            }
        },
    );
}

fn request_image(o: &mut Open, url: String, cx: &mut Context<WhatsNew>) {
    if !o.requested.insert(url.clone()) {
        return;
    }
    let slug = o.release.id.clone();
    let weak = cx.entity().downgrade();
    markdown::try_load_image(url.clone(), move |loaded, cx| {
        let _ = weak.update(cx, |w, cx| {
            if let Some(o) = w.current.as_mut().filter(|o| o.release.id == slug) {
                match loaded {
                    Some(loaded) => {
                        o.images.insert(url, loaded);
                    }
                    None => {
                        o.failed.insert(url);
                    }
                }
                cx.notify();
            }
        });
    });
}

/// A loaded picture (decoded, or an SVG) and its natural size.
fn picture(loaded: Option<&Loaded>) -> Option<(gpui::ImageSource, f32, f32)> {
    Some(match loaded? {
        Loaded::Raster(image, w, h) => (image.clone().into(), *w, *h),
        Loaded::Svg(image, w, h) => (image.clone().into(), *w, *h),
    })
}

/// The release's look: the site's changelog article.
const RELEASE_LOOK: Look = Look {
    text_size: 15.,
    line_height: 24.,
    para_line_height: 24.,
    heading_sizes: [22., 18., 16., 15., 14., 13.],
    heading_weight: FontWeight::SEMIBOLD,
    heading_margins: (32., 12.),
    heading_rule: false,
};

impl Host for WhatsNew {
    fn parts(&mut self) -> Parts<'_> {
        Parts {
            player: self.player.as_mut(),
            chrome: &mut self.chrome,
        }
    }

    /// The player's fullscreen button: in and out of fullscreen.
    fn toggle_video_fullscreen(&mut self, _: Variant, _: Instant) {
        if let Some(o) = self.current.as_mut() {
            o.fullscreen = !o.fullscreen;
        }
        self.chrome.wake();
    }
}

/// A round 36px button with an icon (the viewer's close).
fn round_icon_button(id: &'static str, name: &str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(ROUND_BUTTON))
        .rounded_full()
        .bg(white(0.1))
        .hover(|s| s.bg(white(0.16)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(icon(name)).size(px(18.)).text_color(white(0.9)))
}

/// A reaction: the emoji and its count. `pill`: the floating bar's round
/// one, else the discussion's bordered one.
fn reaction_button(
    id: impl Into<gpui::ElementId>,
    index: usize,
    count: i64,
    pressed: bool,
    pill: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .text_color(hex(theme::MUTED))
        .map(|d| {
            if pill {
                d.h(px(34.))
                    .px(px(10.))
                    .rounded_full()
                    .when(pressed, |d| d.bg(white(0.1)))
                    .hover(|s| s.bg(white(0.08)))
            } else {
                d.min_h(px(36.))
                    .px(px(12.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if pressed { white(0.2) } else { theme::border() })
                    .when(pressed, |d| d.bg(white(0.1)))
                    .hover(|s| s.bg(white(0.06)))
            }
        })
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(16.))
                .child(EMOJI[index]),
        )
        .child(
            div()
                .font_family(theme::monospace())
                .text_size(px(12.))
                .child(count.max(0).to_string()),
        )
}

fn admin_chip() -> AnyElement {
    div()
        .flex_none()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(4.))
        .bg(hex(0xdadbe1))
        .font_family(theme::monospace())
        .text_size(px(11.))
        .line_height(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(0x151515))
        .child("ADMIN")
        .into_any_element()
}

/// A comment's avatar: the picture (square, radius 4), the Hydra logo for
/// the team, else the person icon.
fn avatar(size: f32, team: bool, picture: Option<gpui::ImageSource>) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match (team, picture) {
            (_, Some(image)) => d.child(
                img(image)
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Cover),
            ),
            (true, None) => d.child(
                svg()
                    .path(icon("hydra-logo"))
                    .size(px(size * 0.5))
                    .text_color(hex(theme::MUTED)),
            ),
            (false, None) => d.child(
                svg()
                    .path(icon("person"))
                    .size(px(size * 0.4))
                    .text_color(hex(theme::SUBTLE)),
            ),
        })
        .into_any_element()
}

/// The comment field (or a reply's): a multi-line field and its buttons.
fn composer_field(
    id: &'static str,
    state: &Entity<EditableTextState>,
    placeholder: SharedString,
    lines: f32,
    disabled: bool,
) -> AnyElement {
    div()
        .id(id)
        .w_full()
        .min_h(px(lines * FIELD_LINE + FIELD_CHROME))
        .flex()
        .flex_col()
        .cursor_text()
        .px(px(10.))
        .py(px(10.))
        .rounded(px(8.))
        .bg(hex(theme::DARK_BACKGROUND))
        .border_1()
        .border_color(theme::border())
        .hover(|s| s.border_color(white(0.5)))
        .focus(|s| s.border_color(hex(0xdadbe1)))
        .when(disabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .child(
            gpui_elements::editable_text::text_area(SharedString::from(format!("{id}-input")))
                .state(state.downgrade())
                .accepts_input(!disabled)
                .placeholder(placeholder)
                .placeholder_color(theme::hsla(hex(0x757575)))
                .caret_color(theme::hsla(hex(0xdadbe1)))
                .caret_w(px(1.))
                .w_full()
                .min_h(px(lines * FIELD_LINE))
                .text_size(px(theme::BUTTON_SIZE))
                .line_height(px(FIELD_LINE))
                .text_color(hex(0xdadbe1)),
        )
        .into_any_element()
}

fn char_counter(state: &Entity<EditableTextState>, cx: &App) -> AnyElement {
    let count = state.read(cx).as_str().chars().count();
    div()
        .flex_none()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(format!("{count}/{}", changelog::MAX_COMMENT_CHARS))
        .into_any_element()
}

impl WhatsNew {
    /// A video in the body: its poster and play button, or the player.
    fn video_element(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        let height = (COLUMN / VIDEO_ASPECT).round();
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let poster = o.videos[index]
            .poster
            .as_ref()
            .and_then(|p| picture(o.images.get(p)))
            .map(|(image, ..)| image);
        let active = o.active == Some(index) && !o.fullscreen;
        let hovered = o.video_hovered;
        let frame = active
            .then_some(self.player.as_ref())
            .flatten()
            .and_then(|p| p.frame.clone().map(|f| (f, p.fit.clone())));
        let chrome = if active {
            player_ui::render_parts(self.parts(), Variant::Inline, hovered, now, cx)
        } else {
            None
        };
        let base = div()
            .id(("whats-new-video", index))
            .relative()
            .w(px(COLUMN))
            .h(px(height))
            .flex_none()
            .rounded(px(MEDIA_RADIUS))
            .overflow_hidden()
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .children(poster.filter(|_| frame.is_none()).map(|image| {
                img(image)
                    .size_full()
                    .rounded(px(MEDIA_INNER_RADIUS))
                    .object_fit(ObjectFit::Cover)
            }))
            .children(frame.map(|(frame, fit)| {
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let s = frame.size();
                        let rect = contain(bounds, s.width.0 as f32 / s.height.0.max(1) as f32);
                        paint_frame(
                            window,
                            bounds,
                            rect,
                            gpui::Corners::all(px(MEDIA_INNER_RADIUS)),
                            frame.clone(),
                            &fit,
                        );
                    },
                )
                .absolute()
                .inset_0()
            }));
        if active {
            base.on_hover(cx.listener(|w, hovered: &bool, _, cx| {
                if let Some(o) = w.current.as_mut() {
                    o.video_hovered = *hovered;
                }
                w.chrome.wake();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|w, _: &MouseMoveEvent, _, cx| {
                w.chrome.wake();
                cx.notify();
            }))
            .on_click(cx.listener(|w, ev: &ClickEvent, _, cx| w.press_video(ev, cx)))
            .children(chrome)
            .into_any_element()
        } else {
            // the player's big play button, before the video loads
            base.cursor_pointer()
                .on_click(cx.listener(move |w, _, window, cx| w.play_video(index, window, cx)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .size(px(56.))
                                .rounded_full()
                                .border_1()
                                .border_color(white(0.15))
                                .bg(black(0.55))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("play-fill"))
                                        .size(px(30.))
                                        .ml(px(4.))
                                        .text_color(hex(0xffffff)),
                                ),
                        ),
                )
                .into_any_element()
        }
    }

    /// A picture in the body (its `n`th) or the cover: the column's width
    /// at most, opening full size. None when it couldn't be read.
    fn picture_element(
        &self,
        src: &str,
        n: usize,
        cover: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let o = self.current.as_ref()?;
        if o.failed.contains(src) {
            return None;
        }
        let loaded = picture(o.images.get(src));
        let (w, h) = match (&loaded, cover) {
            (_, true) => (COLUMN, (COLUMN / COVER_ASPECT).round()),
            (Some((_, nw, nh)), false) => {
                let w = nw.clamp(1., COLUMN);
                (w, (w * nh / nw.max(1.)).round())
            }
            (None, false) => (COLUMN, (COLUMN / VIDEO_ASPECT).round()),
        };
        let Some((image, ..)) = loaded else {
            return Some(
                crate::components::skeleton::skeleton(
                    Some(w),
                    h,
                    MEDIA_RADIUS,
                    o.since,
                    hex(SKELETON_BAND),
                )
                .into_any_element(),
            );
        };
        let id: gpui::ElementId = if cover {
            "whats-new-cover".into()
        } else {
            ("whats-new-picture", n).into()
        };
        let src = src.to_string();
        Some(
            div()
                .id(id)
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(px(MEDIA_RADIUS))
                .overflow_hidden()
                .border_1()
                .border_color(theme::border())
                .cursor_pointer()
                .on_click(cx.listener(move |w, _, _, cx| {
                    if let Some(o) = w.current.as_mut() {
                        o.viewer = Some(src.clone());
                    }
                    cx.notify();
                }))
                .child(
                    img(image)
                        .size_full()
                        .rounded(px(MEDIA_INNER_RADIUS))
                        .object_fit(ObjectFit::Cover),
                )
                .into_any_element(),
        )
    }

    fn render_comment(
        &self,
        c: &Comment,
        reply: bool,
        now_ms: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let language = crate::app::i18n().language().to_string();
        let size = if reply { REPLY_AVATAR } else { AVATAR };
        let picture = c
            .author
            .profile_image_url
            .as_ref()
            .and_then(|u| picture(o.images.get(u)))
            .map(|(image, ..)| image);
        let name: SharedString = if c.author.display_name.is_empty() {
            "Anonymous".into()
        } else {
            crate::app::collapse_spaces(&c.author.display_name).into()
        };
        let date: SharedString =
            hydra_i18n::date::format_distance(&language, c.created_at, now_ms, true).into();
        let liked = o.likes.has(&c.id);
        let like_id = c.id.clone();
        let reply_id = c.id.clone();
        let reply_open = !reply && o.reply_to.as_deref() == Some(c.id.as_str());
        let posting = o.posting;
        let actions = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                button(
                    SharedString::from(format!("whats-new-like-{}", c.id)),
                    ButtonTheme::Dark,
                )
                .small(true)
                .glyph(if liked { "thumbs-up-fill" } else { "thumbs-up" }, 16.)
                .label(c.likes.max(0).to_string())
                .on_click(cx.listener(move |w, _, _, cx| w.toggle_like(like_id.clone(), cx))),
            )
            .when(!reply, |d| {
                d.child(
                    button(
                        SharedString::from(format!("whats-new-reply-{}", c.id)),
                        ButtonTheme::Dark,
                    )
                    .small(true)
                    .glyph("reply", 16.)
                    .label(tr("whats_new.reply"))
                    .on_click(cx.listener(move |w, _, _, cx| {
                        if !Self::signed_in(cx) {
                            return;
                        }
                        if let Some(o) = w.current.as_mut() {
                            o.reply_to = Some(reply_id.clone());
                        }
                        w.reply.update(cx, |t, cx| t.emplace("", cx));
                        cx.notify();
                    })),
                )
            });
        let reply_form = reply_open.then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .pt(px(4.))
                .child(composer_field(
                    "whats-new-reply-field",
                    &self.reply,
                    tr("whats_new.reply_placeholder"),
                    2.,
                    posting,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            button("whats-new-reply-send", ButtonTheme::Primary)
                                .small(true)
                                .label(tr("whats_new.reply"))
                                .disabled(posting)
                                .on_click(cx.listener(|w, _, _, cx| w.post(true, cx))),
                        )
                        .child(
                            button("whats-new-reply-cancel", ButtonTheme::Outline)
                                .small(true)
                                .label(tr("whats_new.cancel"))
                                .on_click(cx.listener(|w, _, _, cx| {
                                    if let Some(o) = w.current.as_mut() {
                                        o.reply_to = None;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1())
                        .child(char_counter(&self.reply, cx)),
                )
        });
        let replies: Vec<AnyElement> = if reply {
            Vec::new()
        } else {
            c.replies
                .iter()
                .map(|r| self.render_comment(r, true, now_ms, cx))
                .collect()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .when(!reply, |d| {
                d.py(px(20.)).border_t_1().border_color(theme::border())
            })
            .when(reply, |d| d.pt(px(12.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(avatar(size, c.author.is_team, picture))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .items_center()
                            .gap_x(px(12.))
                            .gap_y(px(4.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(name),
                                    )
                                    .when(c.author.is_team, |d| d.child(admin_chip())),
                            )
                            .child(
                                div()
                                    .font_family(theme::monospace())
                                    .text_size(px(12.))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(date),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .text_color(hex(theme::BODY))
                    .child(SharedString::from(c.body.clone())),
            )
            .child(actions)
            .children(reply_form)
            .when(!replies.is_empty(), |d| {
                d.child(div().ml(px(28.)).flex().flex_col().children(replies))
            })
            .into_any_element()
    }

    fn skeleton_row(&self, name_width: f32) -> AnyElement {
        let since = self.current.as_ref().map_or_else(Instant::now, |o| o.since);
        let band = hex(SKELETON_BAND);
        div()
            .py(px(20.))
            .border_t_1()
            .border_color(theme::border())
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(crate::components::skeleton::skeleton(
                        Some(56.),
                        56.,
                        4.,
                        since,
                        band,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .justify_between()
                            .gap(px(12.))
                            .child(crate::components::skeleton::skeleton(
                                Some(name_width),
                                14.,
                                4.,
                                since,
                                band,
                            ))
                            .child(crate::components::skeleton::skeleton(
                                Some(88.),
                                12.,
                                4.,
                                since,
                                band,
                            )),
                    ),
            )
            .child(crate::components::skeleton::skeleton(
                None, 14., 4., since, band,
            ))
            .into_any_element()
    }

    /// The reactions, the count, the field and the comments.
    fn discussion(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let now_ms = crate::app::now_ms();
        let reactions = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children((0..3).map(|i| {
                let kind = changelog::REACTION_KINDS[i];
                reaction_button(
                    ("whats-new-reaction", i),
                    i,
                    o.counts[i],
                    o.reactions.has(kind),
                    false,
                )
                .on_click(cx.listener(move |w, _, _, cx| w.toggle_reaction(i, cx)))
            }));
        let posting = o.posting;
        let count_label = tr_count("whats_new.comment_count", o.total as f64, &[]);
        let form = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pb(px(20.))
            .child(composer_field(
                "whats-new-composer",
                &self.composer,
                tr("whats_new.comment_placeholder"),
                3.,
                posting,
            ))
            .children(o.post_error.clone().map(|e| {
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::ERROR))
                    .child(e)
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        button("whats-new-comment", ButtonTheme::Primary)
                            .label(tr("whats_new.comment"))
                            .disabled(posting)
                            .on_click(cx.listener(|w, _, _, cx| w.post(false, cx))),
                    )
                    .child(char_counter(&self.composer, cx)),
            );
        let comments: Vec<AnyElement> = o
            .comments
            .iter()
            .map(|c| self.render_comment(c, false, now_ms, cx))
            .collect();
        let empty = o.loaded && o.comments.is_empty() && !o.loading;
        let failed = o.load_failed;
        let loading = o.loading || (!o.loaded && !failed);
        let top = o.discussion_top.clone();
        div()
            .relative()
            .mt(px(16.))
            .pt(px(32.))
            .border_t_1()
            .border_color(theme::border())
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                // where the discussion is: the pill and the jump read it
                canvas(
                    move |bounds, _, _| top.set(Some(f32::from(bounds.origin.y))),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_0(),
            )
            .child(reactions)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pb(px(12.))
                            .font_family(theme::monospace())
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(hex(theme::SUBTLE))
                            .child(SharedString::from(count_label.to_uppercase())),
                    )
                    .child(form)
                    .children(comments)
                    .when(empty, |d| {
                        d.child(
                            div()
                                .py(px(20.))
                                .border_t_1()
                                .border_color(theme::border())
                                .text_size(px(14.))
                                .text_color(hex(theme::SUBTLE))
                                .child(tr("whats_new.no_comments")),
                        )
                    })
                    .when(loading, |d| {
                        d.child(self.skeleton_row(96.))
                            .child(self.skeleton_row(72.))
                    })
                    .when(failed, |d| {
                        d.child(
                            div()
                                .py(px(20.))
                                .border_t_1()
                                .border_color(theme::border())
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(tr("whats_new.load_failed")),
                                )
                                .child(
                                    button("whats-new-retry", ButtonTheme::Outline)
                                        .small(true)
                                        .label(tr("whats_new.try_again"))
                                        .on_click(cx.listener(|w, _, _, cx| {
                                            w.load_comments(cx);
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The floating bar: the reactions and the jump to the discussion.
    fn pill(&self, t: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let o = self.current.as_ref()?;
        if t <= 0.001 {
            return None;
        }
        let count = tr_count("whats_new.comment_count", o.total as f64, &[]);
        let interactive = o.pill_on;
        let bar = div()
            .id("whats-new-pill")
            .h(px(PILL_HEIGHT))
            .p(px(4.))
            .rounded_full()
            .border_1()
            .border_color(white(0.12))
            .bg(hex(theme::DARK_BACKGROUND))
            .shadow(vec![BoxShadow {
                color: black(0.5).into(),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .flex()
            .items_center()
            .gap(px(2.))
            .opacity(t)
            .when(t < 0.999, |d| {
                d.transform(gpui::ElementTransform::scale(
                    PILL_START_SCALE + (1. - PILL_START_SCALE) * t,
                ))
            })
            .when(interactive, |d| d.map(crate::overlay::block_presses))
            .children((0..3).map(|i| {
                let kind = changelog::REACTION_KINDS[i];
                reaction_button(
                    ("whats-new-pill-reaction", i),
                    i,
                    o.counts[i],
                    o.reactions.has(kind),
                    true,
                )
                .when(interactive, |d| {
                    d.on_click(cx.listener(move |w, _, _, cx| w.toggle_reaction(i, cx)))
                })
            }))
            .child(div().w(px(1.)).h(px(20.)).mx(px(2.)).bg(white(0.12)))
            .child(
                div()
                    .id("whats-new-pill-comments")
                    .h(px(34.))
                    .pl(px(12.))
                    .pr(px(10.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(white(0.08)))
                    .text_size(px(13.))
                    .text_color(hex(theme::BODY))
                    .child(
                        svg()
                            .path(icon("comment"))
                            .size(px(14.))
                            .text_color(white(0.8)),
                    )
                    .child(div().whitespace_nowrap().child(count))
                    .child(
                        svg()
                            .path(icon("chevron-down"))
                            .size(px(14.))
                            .text_color(white(0.6)),
                    )
                    .when(interactive, |d| {
                        d.on_click(cx.listener(|w, _, _, cx| w.jump_to_discussion(cx)))
                    }),
            );
        Some(
            div()
                .absolute()
                .bottom(px(PILL_BOTTOM))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(bar)
                .into_any_element(),
        )
    }

    /// The video over the whole window.
    fn fullscreen_layer(&mut self, now: Instant, cx: &mut Context<Self>) -> AnyElement {
        let hovered = self.current.as_ref().is_some_and(|o| o.video_hovered);
        let chrome = player_ui::render_parts(self.parts(), Variant::Fullscreen, hovered, now, cx);
        let frame = self
            .player
            .as_ref()
            .and_then(|p| p.frame.clone().map(|f| (f, p.fit.clone())));
        div()
            .id("whats-new-fullscreen")
            .absolute()
            .inset_0()
            .bg(black(1.0))
            .map(crate::overlay::block_presses)
            .on_hover(cx.listener(|w, hovered: &bool, _, cx| {
                if let Some(o) = w.current.as_mut() {
                    o.video_hovered = *hovered;
                }
                w.chrome.wake();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|w, _: &MouseMoveEvent, _, cx| {
                if let Some(o) = w.current.as_mut() {
                    o.video_hovered = true;
                }
                w.chrome.wake();
                cx.notify();
            }))
            .on_click(cx.listener(|w, ev: &ClickEvent, _, cx| w.press_video(ev, cx)))
            .children(frame.map(|(frame, fit)| {
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let s = frame.size();
                        let rect = contain(bounds, s.width.0 as f32 / s.height.0.max(1) as f32);
                        paint_frame(
                            window,
                            bounds,
                            rect,
                            gpui::Corners::default(),
                            frame.clone(),
                            &fit,
                        );
                    },
                )
                .absolute()
                .inset_0()
            }))
            .children(chrome)
            .into_any_element()
    }

    /// A picture full size.
    fn viewer_layer(&self, src: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let o = self.current.as_ref()?;
        let (image, ..) = picture(o.images.get(src))?;
        let close = cx.listener(|w, _, _, cx| {
            if let Some(o) = w.current.as_mut() {
                o.viewer = None;
            }
            cx.notify();
        });
        Some(
            div()
                .id("whats-new-viewer")
                .absolute()
                .inset_0()
                .bg(black(0.9))
                .map(crate::overlay::block_presses)
                .p(px(64.))
                .on_click(close)
                .child(img(image).size_full().object_fit(ObjectFit::Contain))
                .child(
                    round_icon_button("whats-new-viewer-close", "x")
                        .absolute()
                        .top(px(16.))
                        .right(px(16.))
                        .on_click(cx.listener(|w, _, _, cx| {
                            if let Some(o) = w.current.as_mut() {
                                o.viewer = None;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

fn contain(b: gpui::Bounds<gpui::Pixels>, aspect: f32) -> gpui::Bounds<gpui::Pixels> {
    let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
    let (w, h) = if aspect > bw / bh.max(1.) {
        (bw, bw / aspect.max(0.01))
    } else {
        (bh * aspect, bh)
    };
    gpui::Bounds::new(
        point(
            b.origin.x + px((bw - w) / 2.),
            b.origin.y + px((bh - h) / 2.),
        ),
        gpui::size(px(w), px(h)),
    )
}

impl Render for WhatsNew {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.current = None;
            if let Some(mut p) = self.player.take() {
                p.pause();
                p.release(window);
            }
        }
        self.sync_os_fullscreen(window);
        let Some(o) = self.current.as_mut() else {
            return div().into_any_element();
        };
        // drawn: this release won't open by itself again
        if !std::mem::replace(&mut o.recorded, true) {
            crate::app::storage_set(SEEN_KEY, &o.release.id);
        }
        // signed in or out since the viewer's state was read
        let generation = crate::app::api().auth_generation();
        if generation != o.auth_generation {
            o.auth_generation = generation;
            o.reactions = Choices::default();
            o.likes = Choices::default();
            let slug = o.release.id.clone();
            self.load_mine(&slug);
        }
        let Some(o) = self.current.as_mut() else {
            return div().into_any_element();
        };
        if o.anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !o.anim.closing {
            window.focus(&self.focus, cx);
        }

        // the scroll to the discussion
        let handle = o.anim.scroll.handle.clone();
        if let Some((from, to, at)) = o.jump {
            let t = (now.duration_since(at).as_secs_f32() * 1000. / JUMP_MS).min(1.0);
            let y = from + (to - from) * theme::ease(t);
            handle.set_offset(point(px(0.), px(-y)));
            if t >= 1.0 {
                o.jump = None;
            } else {
                window.request_animation_frame();
            }
        }
        let viewport = handle.bounds();
        let max = f32::from(handle.max_offset().y).max(0.0);
        let offset = -f32::from(handle.offset().y);
        // the pill: out once the discussion is in view
        let bottom = f32::from(viewport.origin.y + viewport.size.height);
        let in_view = o
            .discussion_top
            .get()
            .is_some_and(|top| top < bottom - IN_VIEW_MARGIN);
        let want = !in_view && f32::from(viewport.size.height) > 0.0;
        if want != o.pill_on {
            o.pill_on = want;
            let (ms, easing): (f32, fn(f32) -> f32) = if want {
                (220., pill_in)
            } else {
                (140., pill_out)
            };
            let target = if want { 1.0 } else { 0.0 };
            if theme::reduced_motion() {
                o.pill.jump(target);
            } else {
                o.pill = Tween::new(o.pill.value(now), ms, easing);
                o.pill.set(target, now);
            }
        }
        let pill_t = o.pill.value(now);
        if o.pill.running(now) {
            window.request_animation_frame();
        }
        // more comments as the list nears its end
        let near_end = max > 0.0 && max - offset < LOAD_AHEAD;
        if near_end && o.loaded && o.cursor.is_some() && !o.loading && !o.load_failed {
            self.load_comments(cx);
        }
        // the avatars of the comments shown
        if let Some(o) = self.current.as_mut() {
            let avatars: Vec<String> = o
                .comments
                .iter()
                .flat_map(|c| std::iter::once(c).chain(c.replies.iter()))
                .filter_map(|c| c.author.profile_image_url.clone())
                .filter(|u| !o.requested.contains(u))
                .collect();
            for url in avatars {
                request_image(o, url, cx);
            }
        }

        // the video
        if let Some(p) = self.player.as_mut() {
            p.tick();
            p.drop_retired(window);
            if p.playing {
                window.request_animation_frame();
            }
        }
        if self.player.is_some() && self.chrome.running(now) {
            window.request_animation_frame();
        }

        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let release = o.release.clone();
        let language = crate::app::i18n().language().to_string();
        let title = tr_with(
            if o.welcome_back {
                "whats_new.title"
            } else {
                "whats_new.title_first"
            },
            &[("version", Arg::Text(release.version.clone()))],
        );
        let date = release.date.get(..10).unwrap_or_default();
        let date = hydra_i18n::date::format_release_date(&language, date);
        let meta = match &release.author {
            Some(author) => format!("{date} · {author}"),
            None => date,
        };
        let fullscreen = o.fullscreen && self.player.is_some();
        let viewer = o.viewer.clone();
        let anim = o.anim.clone();
        let blocks = o.blocks.clone();
        let pictures = o.pictures.clone();
        let video_srcs: Vec<String> = o.videos.iter().map(|v| v.src.clone()).collect();
        let images = o.images.clone();

        // one element each time a source is shown
        let mut media: HashMap<String, Vec<AnyElement>> = HashMap::new();
        for (index, src) in video_srcs.into_iter().enumerate() {
            let el = self.video_element(index, cx);
            media.entry(src).or_default().push(el);
        }
        for (n, src) in pictures.iter().enumerate() {
            if let Some(el) = self.picture_element(src, n, false, cx) {
                media.entry(src.clone()).or_default().push(el);
            }
        }
        let cover = release
            .cover
            .as_ref()
            .and_then(|src| self.picture_element(src, 0, true, cx));
        let body_text = markdown::render_with(
            &blocks,
            COLUMN,
            &images,
            Some(&mut media),
            RELEASE_LOOK,
            "whats-new",
            window,
        );
        let url = release.url.clone();
        let read_more = div()
            .id("whats-new-read-more")
            .self_start()
            .mt(px(8.))
            .ml(px(-10.))
            .min_h(px(28.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(white(0.06)))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(hex(theme::BODY))
            .on_click({
                let url = url.clone();
                move |_, _, _| crate::services::checkout::open_external(&url)
            })
            .child(tr("whats_new.read_more"))
            .child(
                svg()
                    .path(icon("link-external-12"))
                    .size(px(12.))
                    .text_color(white(0.8)),
            );
        let body = div()
            .pt(px(24.))
            .px(px(PAD_X))
            .pb(px(96.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .text_size(px(15.))
            .line_height(px(24.))
            .text_color(hex(theme::BODY))
            .children(cover)
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .font_family(theme::monospace())
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::MUTED))
                                    .child(SharedString::from(release.version.clone())),
                            )
                            .child(
                                div()
                                    .font_family(theme::monospace())
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(SharedString::from(meta.to_uppercase())),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(22.))
                            .line_height(px(27.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(SharedString::from(release.title.clone())),
                    ),
            )
            .child(body_text)
            .child(read_more)
            .child(self.discussion(cx))
            .into_any_element();

        let link = div()
            .id("whats-new-website")
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.opacity(0.75))
            .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
            .child(
                svg()
                    .path(icon("link-external"))
                    .size(px(18.))
                    .text_color(hex(theme::BODY)),
            );
        let link = crate::components::tooltip::attach(
            link,
            "whats-new-website",
            tr("whats_new.open_website"),
            crate::components::tooltip::Place::Bottom,
        )
        .into_any_element();
        let pill = self.pill(pill_t, cx);
        let weak = cx.entity().downgrade();
        let height = f32::from(window.viewport_size().height);
        let frame = modal_frame_box_with(
            "whats-new",
            ModalSpec {
                title,
                description: None,
                large: true,
                no_padding: true,
                count: None,
            },
            CARD_WIDTH,
            height,
            Extras {
                header_actions: Some(link),
                overlay: pill,
            },
            &anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |w, cx| w.close(cx));
            },
        );
        let fullscreen_layer = fullscreen.then(|| self.fullscreen_layer(now, cx));
        let viewer_layer = viewer.and_then(|src| self.viewer_layer(&src, cx));
        div()
            .size_full()
            .key_context("WhatsNew")
            .track_focus(&self.focus)
            .on_action(cx.listener(|w, _: &CloseWhatsNew, _, cx| {
                if w.close(cx) {
                    crate::services::analytics::used_one(
                        "modal_dismiss",
                        Some("whats_new"),
                        hydra_analytics::Input::Keyboard,
                    );
                }
            }))
            // scrubbing and the volume drag follow the pointer anywhere
            .on_mouse_move_all({
                let weak = cx.entity().downgrade();
                move |ev: &MouseMoveEvent, phase, _, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = weak.update(cx, |w, cx| {
                        if player_ui::drag_move(w.parts(), ev.position.x) {
                            cx.notify();
                        }
                    });
                }
            })
            .on_mouse_up_all({
                let weak = cx.entity().downgrade();
                move |ev: &MouseUpEvent, phase, _, _, cx| {
                    if phase != DispatchPhase::Capture || ev.button != MouseButton::Left {
                        return;
                    }
                    let _ = weak.update(cx, |w, cx| {
                        if player_ui::drag_up(w.parts()) {
                            cx.notify();
                        }
                    });
                }
            })
            .child(frame)
            .children(fullscreen_layer)
            .children(viewer_layer)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_video_posters() {
        let md = "Hi\n\n![](/media/video/a.mp4 \"/media/video/a.webp\")\n\n![x](/media/b.png)";
        let posters = video_posters(md, "https://hydralauncher.gg/");
        assert_eq!(
            posters
                .get("https://hydralauncher.gg/media/video/a.mp4")
                .map(String::as_str),
            Some("https://hydralauncher.gg/media/video/a.webp")
        );
        assert_eq!(posters.len(), 1);
    }

    #[test]
    fn choices_send_one_request_at_a_time() {
        let mut c = Choices::default();
        // on, then off before the answer: one request out
        assert_eq!(c.flip("fire"), (true, Some(true)));
        assert_eq!(c.flip("fire"), (false, None));
        // it lands: the API has it on, so off goes next
        assert_eq!(c.answered("fire", true, true), (-1, Some(false)));
        assert!(!c.settled("fire"));
        assert_eq!(c.answered("fire", false, true), (0, None));
        assert!(c.settled("fire") && !c.has("fire"));
    }

    #[test]
    fn choices_refused_goes_back() {
        let mut c = Choices::default();
        c.load(vec!["like".into()]);
        assert!(c.has("like"));
        assert_eq!(c.flip("like"), (false, Some(false)));
        assert_eq!(c.answered("like", false, false), (0, None));
        assert!(c.has("like") && c.settled("like"));
        // the other kinds stay as they were
        assert!(!c.has("eyes") && c.settled("eyes"));
    }

    #[test]
    fn choices_load_keeps_a_request_out() {
        let mut c = Choices::default();
        assert_eq!(c.flip("eyes"), (true, Some(true)));
        c.load(vec!["fire".into()]);
        assert!(c.has("eyes") && c.has("fire"));
    }

    #[test]
    fn site_language_and_origin() {
        assert_eq!(site_language("pt-BR"), Some("pt"));
        assert_eq!(site_language("ru"), Some("ru"));
        assert_eq!(site_language("de"), None);
        assert_eq!(
            origin_of("https://hydralauncher.gg/pt/changelog/4.4.1"),
            "https://hydralauncher.gg/"
        );
    }
}
