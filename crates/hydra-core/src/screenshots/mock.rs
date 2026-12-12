//! `HYDRA_SCREENSHOTS_MOCK` (dev only): uploaded screenshots and their
//! comments answered from memory, so the viewer, the comments, the owner's
//! controls and the reports can be checked without touching real content.
//! Every screenshot call (the lists, one screenshot, likes, settings,
//! removal, reports, comments and their votes) is answered here; nothing
//! about screenshots reaches the network. Images are Steam store art.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{Value, json};

use super::comments::Comment;
use super::feed::{Author, Screenshot};
use crate::api::ApiError;

/// The games the fake screenshots belong to (Steam app ids and titles).
const GAMES: [(&str, &str); 4] = [
    ("1091500", "Cyberpunk 2077"),
    ("292030", "The Witcher 3: Wild Hunt"),
    ("1245620", "ELDEN RING"),
    ("1174180", "Red Dead Redemption 2"),
];

pub struct Store {
    me: Author,
    screenshots: Vec<Screenshot>,
    comments: HashMap<String, Vec<Comment>>,
    seq: u64,
    now: i64,
    /// `HYDRA_SCREENSHOTS_MOCK_FAIL_PAGE`: the next profile page asked with
    /// a cursor fails once (the row's retry tile).
    fail_next_cursor_page: bool,
}

fn person(id: &str, name: &str) -> Author {
    Author {
        id: id.into(),
        display_name: name.into(),
        profile_image_url: None,
        background_image_url: None,
    }
}

fn art(app: &str) -> String {
    format!(
        "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{app}/header.jpg"
    )
}

impl Store {
    /// Fake screenshots for `me` (the signed-in user) and two other people,
    /// spread over a few games, with comments on some.
    pub fn new(me: Author, now: i64) -> Self {
        let others = [person("mock-ana", "Ana"), person("mock-ben", "Ben")];
        let hour = 3_600_000;
        let mut screenshots = Vec::new();
        let mut n = 0;
        for (g, (app, title)) in GAMES.iter().enumerate() {
            for k in 0..3 {
                n += 1;
                let owner = match (g + k) % 3 {
                    0 => me.clone(),
                    i => others[i - 1].clone(),
                };
                let mine = owner.id == me.id;
                screenshots.push(Screenshot {
                    id: format!("mock-shot-{n}"),
                    owner,
                    image_url: Some(art(app)),
                    thumbnail_url: Some(art(app)),
                    thumb_hash: None,
                    width: 460.0,
                    height: 215.0,
                    captured_at: now - n as i64 * 7 * hour,
                    created_at: now - n as i64 * 6 * hour,
                    shop: "steam".into(),
                    object_id: Some(app.to_string()),
                    is_custom_game: false,
                    game_title: Some(title.to_string()),
                    game_icon_url: None,
                    is_spoiler: n == 5,
                    is_sensitive: Some(false),
                    description: match n % 4 {
                        1 => Some(format!("Night ride through {title}")),
                        2 => Some("Photo mode, no HUD".into()),
                        _ => None,
                    },
                    description_moderation_status: None,
                    like_count: (n * 3 % 11) as i64,
                    comment_count: 0,
                    liked_by_me: n == 2,
                    comments_enabled: n != 4,
                    can_comment: n != 4,
                    visibility: mine.then(|| "PUBLIC".to_string()),
                    moderation_status: None,
                    moderation_reason: None,
                });
            }
        }
        let mut store = Store {
            me,
            screenshots,
            comments: HashMap::new(),
            seq: 0,
            now,
            fail_next_cursor_page: false,
        };
        // comments: yours, others' (one long, one with marks), on several
        let samples = [
            (1, "<p>Great shot!</p>"),
            (
                0,
                "<p>The <strong>lighting</strong> here is <em>unreal</em>.</p>",
            ),
            (
                2,
                "<p>Where is this? I looked everywhere in the badlands and couldn't find \
                 the spot, is it after the second act?</p><p>Thanks!</p>",
            ),
        ];
        let ids: Vec<String> = store.screenshots.iter().map(|s| s.id.clone()).collect();
        for (i, id) in ids.iter().enumerate().filter(|(i, _)| i % 2 == 0) {
            for (k, (who, body)) in samples.iter().enumerate().take(3 - i % 3) {
                let author = match who {
                    0 => store.me.clone(),
                    w => others[w - 1].clone(),
                };
                let created = now - ((i * 5 + k) as i64 + 1) * hour;
                store.push_comment(id, author, body, created);
            }
        }
        store
    }

    /// Every screenshot the signed-in user doesn't own is sensitive.
    fn mark_others_sensitive(&mut self) {
        let me = self.me.id.clone();
        for shot in self.screenshots.iter_mut().filter(|s| s.owner.id != me) {
            shot.is_sensitive = Some(true);
        }
    }

    fn push_comment(&mut self, screenshot_id: &str, author: Author, body: &str, created: i64) {
        self.seq += 1;
        let own = author.id == self.me.id;
        let screenshot_owner = self
            .screenshots
            .iter()
            .find(|s| s.id == screenshot_id)
            .map(|s| s.owner.id.clone())
            .unwrap_or_default();
        let comment = Comment {
            id: format!("mock-comment-{}", self.seq),
            body_html: body.to_string(),
            created_at: created,
            edited_at: None,
            author,
            upvotes: (self.seq % 4) as i64,
            downvotes: (self.seq % 2) as i64,
            my_vote: None,
            is_hidden: false,
            is_own: own,
            can_delete: own || screenshot_owner == self.me.id,
            moderation: None,
        };
        self.comments
            .entry(screenshot_id.to_string())
            .or_default()
            .insert(0, comment);
        if let Some(s) = self.screenshots.iter_mut().find(|s| s.id == screenshot_id) {
            s.comment_count += 1;
        }
    }

    fn page(items: Vec<&Screenshot>) -> Value {
        let total = items.len();
        json!({ "items": items, "nextCursor": null, "total": total })
    }

    /// [`Self::page`] cut to `take` items from the offset `cursor`, with the
    /// next offset as `nextCursor` while items are left.
    fn paged(items: Vec<&Screenshot>, take: Option<usize>, cursor: Option<usize>) -> Value {
        let total = items.len();
        let start = cursor.unwrap_or(0).min(total);
        let end = take.map_or(total, |take| (start + take).min(total));
        let next = (end < total).then(|| end.to_string());
        json!({ "items": items[start..end], "nextCursor": next, "total": total })
    }

    /// `HYDRA_SCREENSHOTS_MOCK_OWN=<n>`: `n` more screenshots of the
    /// signed-in user (a profile row long enough to scroll and page).
    fn add_own(&mut self, extra: usize) {
        let hour = 3_600_000;
        for k in 0..extra {
            let n = self.screenshots.len() + 1;
            let (app, title) = GAMES[k % GAMES.len()];
            let mut shot = self.screenshots[0].clone();
            shot.id = format!("mock-shot-{n}");
            shot.owner = self.me.clone();
            shot.image_url = Some(art(app));
            shot.thumbnail_url = Some(art(app));
            shot.captured_at = self.now - n as i64 * 7 * hour;
            shot.created_at = self.now - n as i64 * 6 * hour;
            shot.object_id = Some(app.to_string());
            shot.game_title = Some(title.to_string());
            shot.is_spoiler = false;
            shot.description = None;
            shot.like_count = (n * 3 % 11) as i64;
            shot.liked_by_me = false;
            shot.visibility = Some("PUBLIC".to_string());
            self.screenshots.push(shot);
        }
    }

    fn sorted<'a>(mut items: Vec<&'a Screenshot>, query: &str) -> Vec<&'a Screenshot> {
        if query.contains("sort=top") {
            items.sort_by(|a, b| b.like_count.cmp(&a.like_count));
        } else {
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        }
        items
    }

    /// Answers a call, or None when it isn't about screenshots. A write to a
    /// screenshot path is always answered, even for an unknown id.
    pub fn answer(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Option<Result<Value, ApiError>> {
        let write = method != "get" && path.contains("screenshots");
        self.route(method, path, body)
            .or_else(|| write.then(|| Ok(Value::Null)))
    }

    fn route(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Option<Result<Value, ApiError>> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let param = |name: &str| {
            query.split('&').find_map(|kv| {
                kv.split_once('=')
                    .filter(|(k, _)| *k == name)
                    .map(|(_, v)| v.to_string())
            })
        };
        let seg: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let ok = |v: Value| Some(Ok(v));
        match (method, seg.as_slice()) {
            // the game page's community list
            ("get", ["games", _, object_id, "screenshots"]) => {
                let items = self
                    .screenshots
                    .iter()
                    .filter(|s| s.object_id.as_deref() == Some(*object_id))
                    .collect();
                ok(Self::page(Self::sorted(items, query)))
            }
            // the signed-in user's screenshots of a game (Mine)
            ("get", ["profile", "screenshots"]) => {
                let object_id = param("objectId");
                let items = self
                    .screenshots
                    .iter()
                    .filter(|s| s.owner.id == self.me.id)
                    .filter(|s| object_id.is_none() || s.object_id == object_id)
                    .collect();
                ok(Self::page(Self::sorted(items, query)))
            }
            ("patch", ["profile", "screenshots", id]) => {
                let update = body.cloned().unwrap_or(Value::Null);
                let s = self.screenshots.iter_mut().find(|s| s.id == *id)?;
                if let Some(d) = update.get("description") {
                    s.description = d.as_str().filter(|d| !d.is_empty()).map(str::to_string);
                }
                if let Some(v) = update.get("visibility").and_then(Value::as_str) {
                    s.visibility = Some(v.to_string());
                }
                if let Some(v) = update.get("isSpoiler").and_then(Value::as_bool) {
                    s.is_spoiler = v;
                }
                if let Some(v) = update.get("commentsEnabled").and_then(Value::as_bool) {
                    s.comments_enabled = v;
                    s.can_comment = v;
                }
                if let Some(v) = update.get("customGameTitle")
                    && s.is_custom_game
                {
                    s.game_title = v.as_str().map(str::to_string);
                }
                // ScreenshotUpdateResponse: the screenshot and its text
                // moderation side by side
                let mut response = serde_json::to_value(&*s).unwrap_or(Value::Null);
                if let Some(map) = response.as_object_mut() {
                    map.insert("textModeration".into(), Value::Null);
                }
                ok(response)
            }
            // the danger zone's "delete my screenshots of this game"
            ("delete", ["profile", "screenshots"]) => {
                let object_id = param("objectId");
                let me = self.me.id.clone();
                let before = self.screenshots.len();
                self.screenshots
                    .retain(|s| !(s.owner.id == me && s.object_id == object_id));
                ok(json!({ "deleted": before - self.screenshots.len() }))
            }
            ("delete", ["profile", "screenshots", id]) => {
                self.screenshots.retain(|s| s.id != *id);
                ok(Value::Null)
            }
            ("get", ["users", user, "screenshots"]) => {
                let object_id = param("objectId");
                let items = self
                    .screenshots
                    .iter()
                    .filter(|s| s.owner.id == *user)
                    .filter(|s| object_id.is_none() || s.object_id == object_id)
                    .collect();
                // `take` and `cursor` (an offset here): one page when the
                // list fits, as before
                let take = param("take").and_then(|t| t.parse().ok());
                let cursor: Option<usize> = param("cursor").and_then(|c| c.parse().ok());
                if cursor.is_some() && std::mem::take(&mut self.fail_next_cursor_page) {
                    return Some(Err(ApiError::Network("mock: failed page".into())));
                }
                ok(Self::paged(Self::sorted(items, query), take, cursor))
            }
            ("get", ["users", user, "screenshots", "games"]) => {
                let mut games: Vec<Value> = Vec::new();
                for (app, title) in GAMES {
                    let count = self
                        .screenshots
                        .iter()
                        .filter(|s| s.owner.id == *user && s.object_id.as_deref() == Some(app))
                        .count();
                    if count > 0 {
                        games.push(json!({ "shop": "steam", "objectId": app, "title": title, "count": count }));
                    }
                }
                ok(Value::Array(games))
            }
            ("get", ["users", _, "screenshots", id]) => {
                let s = self.screenshots.iter().find(|s| s.id == *id);
                match s {
                    Some(s) => ok(json!(s)),
                    None => Some(Err(not_found("screenshots/not-found"))),
                }
            }
            (_, ["users", _, "screenshots", id, "like"]) => {
                let s = self.screenshots.iter_mut().find(|s| s.id == *id)?;
                let like = method == "put";
                if s.liked_by_me != like {
                    s.liked_by_me = like;
                    s.like_count += if like { 1 } else { -1 };
                }
                ok(json!({ "likeCount": s.like_count, "likedByMe": s.liked_by_me }))
            }
            ("post", ["users", _, "screenshots", _, "report"]) => ok(Value::Null),
            ("get", ["users", _, "screenshots", id, "comments"]) => {
                let mut items = self.comments.get(*id).cloned().unwrap_or_default();
                if query.contains("sort=top") {
                    items.sort_by_key(|c| -(c.upvotes - c.downvotes));
                } else {
                    items.sort_by_key(|c| -c.created_at);
                }
                let total = items.len();
                ok(json!({ "items": items, "total": total, "nextCursor": null }))
            }
            ("post", ["users", _, "screenshots", id, "comments"]) => {
                let html = body
                    .and_then(|b| b.get("bodyHtml"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                self.now += 1000;
                let (me, now) = (self.me.clone(), self.now);
                self.push_comment(id, me, &html, now);
                ok(json!(self.comments[*id][0]))
            }
            ("patch", ["users", _, "screenshots", id, "comments", cid]) => {
                let html = body
                    .and_then(|b| b.get("bodyHtml"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                self.now += 1000;
                let now = self.now;
                let c = self
                    .comments
                    .get_mut(*id)?
                    .iter_mut()
                    .find(|c| c.id == *cid)?;
                c.body_html = html;
                c.edited_at = Some(now);
                ok(json!(c))
            }
            ("delete", ["users", _, "screenshots", id, "comments", cid]) => {
                if let Some(list) = self.comments.get_mut(*id) {
                    list.retain(|c| c.id != *cid);
                }
                if let Some(s) = self.screenshots.iter_mut().find(|s| s.id == *id) {
                    s.comment_count = (s.comment_count - 1).max(0);
                }
                ok(Value::Null)
            }
            ("put", ["users", _, "screenshots", id, "comments", cid, vote]) => {
                let c = self
                    .comments
                    .get_mut(*id)?
                    .iter_mut()
                    .find(|c| c.id == *cid)?;
                let kind = if *vote == "upvote" {
                    "UPVOTE"
                } else {
                    "DOWNVOTE"
                };
                let patch = super::comments::voted(c, kind);
                patch.apply(c);
                ok(json!({ "upvotes": c.upvotes, "downvotes": c.downvotes, "myVote": c.my_vote }))
            }
            ("post", ["users", _, "screenshots", _, "comments", _, "report"]) => ok(Value::Null),
            _ => None,
        }
    }
}

fn not_found(code: &str) -> ApiError {
    ApiError::Status {
        status: 404,
        body: Some(json!({ "code": code })),
    }
}

/// Installs the mock as the API's responder.
pub fn install(me: Author, now: i64) {
    let mut store = Store::new(me, now);
    // dev knobs for the profile row (Big Picture): more own screenshots,
    // and a failed next page
    if let Some(extra) = std::env::var("HYDRA_SCREENSHOTS_MOCK_OWN")
        .ok()
        .and_then(|n| n.trim().parse::<usize>().ok())
    {
        store.add_own(extra.min(200));
    }
    store.fail_next_cursor_page = std::env::var_os("HYDRA_SCREENSHOTS_MOCK_FAIL_PAGE").is_some();
    // HYDRA_SCREENSHOTS_MOCK_SENSITIVE (test runs only): another person's
    // screenshots are marked sensitive, for the sensitive gate's modal
    if std::env::var_os("HYDRA_SCREENSHOTS_MOCK_SENSITIVE").is_some()
        && crate::test_mode::account_writes_blocked()
    {
        store.mark_others_sensitive();
    }
    let store = Mutex::new(store);
    crate::api::set_mock(Box::new(move |method, path, body| {
        store.lock().ok()?.answer(method, path, body)
    }));
}
