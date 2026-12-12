//! The user's screenshots of a game: this game's local screenshots that
//! aren't uploaded yet, merged with the signed-in user's uploads of it. An
//! upload that just finished stays as its local tile until the uploads list
//! has been read again.

use std::collections::{HashMap, HashSet};

use gpui::{App, Entity};
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::Screenshot;
use hydra_core::screenshots::mine::{self as logic, MineItem, Status};

use super::feed::{Feed, Source};
use super::{hub, viewer_id};

/// One of the user's screenshots: local or uploaded.
pub use super::viewer::Entry as MineEntry;

/// What the views draw.
pub struct MineState {
    pub items: Vec<MineEntry>,
    pub status: Status,
    pub local_failed: bool,
    pub published_failed: bool,
    pub can_fetch_published: bool,
}

pub struct Mine {
    pub shop: String,
    pub object_id: String,
    sort: &'static str,
    take: usize,
    pub feed: Entity<Feed>,
    /// the feed request current when each upload was seen
    upload_seen_at: HashMap<String, u64>,
    /// the hub's settled count last seen
    settled_seen: u64,
}

/// The user's uploads of the game, when they can be fetched (signed in, not
/// a custom game).
fn published_source(shop: &str, object_id: &str, sort: &str, take: usize) -> Option<Source> {
    let user_id = viewer_id()?;
    (shop != "custom").then(|| Source::User {
        user_id,
        sort: sort.to_string(),
        shop: Some(shop.to_string()),
        object_id: Some(object_id.to_string()),
        take,
        needs_auth: true,
    })
}

impl Mine {
    pub fn new(shop: &str, object_id: &str, sort: &'static str, take: usize, cx: &mut App) -> Self {
        let feed = Feed::create(published_source(shop, object_id, sort, take), cx);
        Mine {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
            sort,
            take,
            feed,
            upload_seen_at: HashMap::new(),
            settled_seen: 0,
        }
    }

    /// The merged list now (call from render: it starts the reads it needs).
    pub fn state(&mut self, cx: &mut App) -> MineState {
        let source = published_source(&self.shop, &self.object_id, self.sort, self.take);
        let can_fetch_published = source.is_some();
        self.feed.update(cx, |f, cx| f.set_source(source, cx));
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let (list, loaded, failed, uploaded_ids, settled) = hub(cx).update(cx, |h, cx| {
            let g = h.local_game(&shop, &object_id, cx);
            (
                g.list.clone(),
                g.loaded,
                g.failed,
                g.uploaded_ids.clone(),
                g.settled,
            )
        });
        // an upload finished: read the uploads again
        if settled != self.settled_seen {
            self.settled_seen = settled;
            if can_fetch_published {
                self.feed.update(cx, |f, cx| f.refresh(cx));
            }
        }
        let feed = self.feed.read(cx);
        let latest = feed.latest_request_id();
        self.upload_seen_at
            .retain(|id, _| uploaded_ids.contains(id));
        for id in &uploaded_ids {
            self.upload_seen_at.entry(id.clone()).or_insert(latest);
        }
        let pending = logic::pending_for_game(&list, &shop, &object_id);
        let visible = if !can_fetch_published || uploaded_ids.is_empty() {
            pending
        } else {
            let feed_ids: HashSet<&str> = feed.items.iter().map(|s| s.id.as_str()).collect();
            let awaiting: Vec<LocalScreenshot> = list
                .iter()
                .filter(|s| {
                    uploaded_ids.contains(&s.client_id)
                        && !self
                            .upload_seen_at
                            .get(&s.client_id)
                            .is_some_and(|seen| feed.loaded_request_id > *seen)
                        && !s
                            .screenshot_id
                            .as_deref()
                            .is_some_and(|id| feed_ids.contains(id))
                })
                .cloned()
                .collect();
            if awaiting.is_empty() {
                pending
            } else {
                let mut all = pending;
                all.extend(awaiting);
                all.sort_by(|a, b| b.captured_at.cmp(&a.captured_at));
                all
            }
        };
        let uploaded: Vec<Screenshot> = if can_fetch_published {
            feed.items.clone()
        } else {
            Vec::new()
        };
        let in_range = if self.sort == "recent" {
            let oldest = uploaded.iter().map(|s| s.captured_at).min();
            logic::within_loaded_uploads(visible, oldest, can_fetch_published && feed.has_more())
        } else {
            visible
        };
        let local_times: Vec<i64> = in_range.iter().map(|s| s.captured_at).collect();
        let uploaded_times: Vec<i64> = uploaded.iter().map(|s| s.captured_at).collect();
        let items = logic::merge(&local_times, &uploaded_times, self.sort)
            .into_iter()
            .map(|item| match item {
                MineItem::Local(i) => MineEntry::Local(in_range[i].clone()),
                MineItem::Uploaded(i) => MineEntry::Uploaded(uploaded[i].clone()),
            })
            .collect();
        let status = logic::status(
            loaded,
            failed,
            can_fetch_published,
            feed.has_loaded,
            feed.has_failed,
        );
        MineState {
            items,
            status,
            local_failed: failed,
            published_failed: can_fetch_published && feed.has_failed,
            can_fetch_published,
        }
    }
}
