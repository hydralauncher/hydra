//! The screenshot feed as an entity: a cursor-paged list of uploaded
//! screenshots, read on a worker.
//! A new source resets it; `reload` reads the first page again, `refresh`
//! as many pages as were loaded, `load_more` the next one. Writes made while
//! pages are in flight replay over them through the ledger, so an older
//! response never undoes a like.

use gpui::{App, AppContext, Context, Entity};
use hydra_core::api::{HydraApi, Options};
use hydra_core::screenshots::feed::{self as logic, Edit, FeedLedger, FeedRead, Page, Screenshot};

use super::{hub, mono_ms};

/// Where the pages come from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A user's screenshots (the profile tab, my uploads of a game)
    User {
        user_id: String,
        sort: String,
        shop: Option<String>,
        object_id: Option<String>,
        take: usize,
        needs_auth: bool,
    },
    /// A game's screenshots (the community's)
    Game {
        shop: String,
        object_id: String,
        sort: String,
        take: usize,
        needs_auth: bool,
    },
}

impl Source {
    /// One page (on a worker: `api` comes from the UI thread).
    fn fetch(&self, api: &HydraApi, cursor: Option<&str>) -> Result<Page, String> {
        let (path, query, needs_auth) = match self {
            Source::User {
                user_id,
                sort,
                shop,
                object_id,
                take,
                needs_auth,
            } => {
                let (path, query) = logic::user_screenshots_path(
                    user_id,
                    cursor,
                    *take,
                    sort,
                    shop.as_deref(),
                    object_id.as_deref(),
                );
                (path, query, *needs_auth)
            }
            Source::Game {
                shop,
                object_id,
                sort,
                take,
                needs_auth,
            } => {
                let (path, query) =
                    logic::game_screenshots_path(shop, object_id, cursor, *take, sort);
                (path, query, *needs_auth)
            }
        };
        api.get(
            &path,
            &query,
            Options {
                needs_auth,
                timeout: None,
            },
        )
        .map(|value| Page::from_value(&value))
        .map_err(|e| e.to_string())
    }
}

type TotalListener = Box<dyn Fn(i64, &mut App)>;

pub struct Feed {
    source: Option<Source>,
    pub items: Vec<Screenshot>,
    pub next_cursor: Option<String>,
    pub total: Option<i64>,
    pub hidden_reason: Option<String>,
    pub loading: bool,
    pub has_loaded: bool,
    pub has_failed: bool,
    pub load_more_failed: bool,
    request_id: u64,
    pub loaded_request_id: u64,
    loaded_pages: usize,
    ledger: FeedLedger,
    /// the server's total (the profile tab's count)
    on_total: Option<TotalListener>,
}

impl Feed {
    /// A feed reading `source` (None: not enabled yet).
    pub fn create(source: Option<Source>, cx: &mut App) -> Entity<Feed> {
        let feed = cx.new(|_| Feed {
            source: None,
            items: Vec::new(),
            next_cursor: None,
            total: None,
            hidden_reason: None,
            loading: false,
            has_loaded: false,
            has_failed: false,
            load_more_failed: false,
            request_id: 0,
            loaded_request_id: 0,
            loaded_pages: 0,
            ledger: FeedLedger::default(),
            on_total: None,
        });
        let weak = feed.downgrade();
        hub(cx).update(cx, |h, _| h.register(weak));
        feed.update(cx, |f, cx| f.set_source(source, cx));
        feed
    }

    pub fn source(&self) -> Option<&Source> {
        self.source.as_ref()
    }

    pub fn on_total(&mut self, listener: impl Fn(i64, &mut App) + 'static) {
        self.on_total = Some(Box::new(listener));
    }

    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    /// The id of the latest page request.
    pub fn latest_request_id(&self) -> u64 {
        self.request_id
    }

    /// The feed key changed: start over (None: disabled).
    pub fn set_source(&mut self, source: Option<Source>, cx: &mut Context<Self>) {
        if self.source == source && (self.has_loaded || self.loading || source.is_none()) {
            return;
        }
        self.source = source;
        self.request_id += 1;
        self.ledger.reset();
        self.items.clear();
        self.next_cursor = None;
        self.total = None;
        self.hidden_reason = None;
        self.loaded_pages = 0;
        self.has_loaded = false;
        self.has_failed = false;
        self.load_more_failed = false;
        self.loading = false;
        if self.source.is_some() {
            self.reload(cx);
        }
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.read_pages(1, cx);
    }

    /// The pages loaded so far, again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read_pages(self.loaded_pages.max(1), cx);
    }

    fn read_pages(&mut self, page_count: usize, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        self.request_id += 1;
        let request = self.request_id;
        self.ledger.cancel_reads();
        let read = self.ledger.begin_read(mono_ms());
        self.loading = true;
        self.has_failed = false;
        self.load_more_failed = false;
        cx.notify();
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "screenshots-feed",
            move || {
                // the first pages
                let mut page = source.fetch(&api, None)?;
                let mut items = std::mem::take(&mut page.items);
                let mut loaded = 1;
                while loaded < page_count {
                    let Some(cursor) = page.next_cursor.clone() else {
                        break;
                    };
                    match source.fetch(&api, Some(&cursor)) {
                        Ok(mut next) => {
                            let next_items = std::mem::take(&mut next.items);
                            logic::merge_pages(&mut items, &next_items, |s| &s.id);
                            page = next;
                            loaded += 1;
                        }
                        Err(_) => {
                            page.next_cursor = None;
                            break;
                        }
                    }
                }
                Ok::<_, String>((page, items, loaded))
            },
            move |result, cx| {
                let _ = weak.update(cx, |feed, cx| feed.finish_read(request, read, result, cx));
            },
        );
    }

    fn finish_read(
        &mut self,
        request: u64,
        read: FeedRead,
        result: Result<(Page, Vec<Screenshot>, usize), String>,
        cx: &mut Context<Self>,
    ) {
        if request != self.request_id {
            self.ledger.end_read(&read);
            return;
        }
        self.loading = false;
        self.has_loaded = true;
        match result {
            Ok((page, items, loaded)) => {
                let merged = self.ledger.accept_page(items, &read);
                self.recount(&merged.recount_ids, cx);
                self.loaded_pages = loaded;
                self.items = merged.items;
                self.next_cursor = page.next_cursor;
                self.total = page.total.map(|t| (t + merged.net_count_delta).max(0));
                if let Some(total) = self.total {
                    self.report_total(total, cx);
                }
                self.hidden_reason = page.hidden_reason;
                self.loaded_request_id = request;
            }
            Err(error) => {
                log::error!(target: "renderer", "Failed to load screenshots: {error}");
                self.items.clear();
                self.next_cursor = None;
                self.total = None;
                self.hidden_reason = None;
                self.has_failed = true;
            }
        }
        // (after the page took the writes made meanwhile)
        self.ledger.end_read(&read);
        cx.notify();
    }

    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.ledger.has_pending_reads() {
            return;
        }
        let (Some(source), Some(cursor)) = (self.source.clone(), self.next_cursor.clone()) else {
            return;
        };
        let request = self.request_id;
        let read = self.ledger.begin_read(mono_ms());
        self.loading = true;
        self.load_more_failed = false;
        cx.notify();
        let weak = cx.entity().downgrade();
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "screenshots-feed-more",
            move || source.fetch(&api, Some(&cursor)),
            move |result, cx| {
                let _ = weak.update(cx, |feed, cx| {
                    if request != feed.request_id {
                        feed.ledger.end_read(&read);
                        return;
                    }
                    feed.loading = false;
                    match result {
                        Ok(page) => {
                            let merged = feed.ledger.accept_page(page.items, &read);
                            feed.recount(&merged.recount_ids, cx);
                            feed.loaded_pages += 1;
                            logic::merge_pages(&mut feed.items, &merged.items, |s| &s.id);
                            feed.next_cursor = page.next_cursor;
                            if let Some(total) = page.total
                                && !merged.has_later_writes
                            {
                                feed.total = Some(total.max(0));
                                feed.report_total(total.max(0), cx);
                            }
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load more screenshots: {error}");
                            feed.load_more_failed = true;
                        }
                    }
                    feed.ledger.end_read(&read);
                    cx.notify();
                });
            },
        );
    }

    fn report_total(&self, total: i64, cx: &mut Context<Self>) {
        if self.on_total.is_some() {
            let weak = cx.entity().downgrade();
            // outside this update: the listener may read the feed
            cx.defer(move |cx| {
                if let Some(feed) = weak.upgrade() {
                    let listener = feed.update(cx, |f, _| f.on_total.take());
                    if let Some(listener) = listener {
                        listener(total, cx);
                        feed.update(cx, |f, _| {
                            if f.on_total.is_none() {
                                f.on_total = Some(listener);
                            }
                        });
                    }
                }
            });
        }
    }

    /// The comment counts that moved while a page was in flight are fetched
    /// again.
    fn recount(&self, ids: &std::collections::HashSet<String>, cx: &mut Context<Self>) {
        for id in ids {
            let Some(item) = self.items.iter().find(|s| &s.id == id).cloned() else {
                continue;
            };
            let started = self.ledger.write_version();
            let request = self.request_id;
            let weak = cx.entity().downgrade();
            super::hub::fetch_screenshot(
                item.owner.id.clone(),
                item.id.clone(),
                move |result, cx| {
                    let Ok(Some(fresh)) = result else { return };
                    let _ = weak.update(cx, |feed, cx| {
                        if feed.request_id != request
                            || feed.ledger.recount_is_stale(&fresh.id, started)
                        {
                            return;
                        }
                        if let Some(s) = feed.items.iter_mut().find(|s| s.id == fresh.id) {
                            s.comment_count = fresh.comment_count;
                            cx.notify();
                        }
                    });
                },
            );
        }
    }

    /// Apply `edit` to the screenshot `id`.
    pub fn patch_item(&mut self, id: &str, edit: &Edit, cx: &mut Context<Self>) {
        self.ledger.record_write(id, Some(edit));
        let mut changed = false;
        for item in self.items.iter_mut().filter(|s| s.id == id) {
            edit.apply(item);
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    /// Drop the screenshot `id` from the list.
    pub fn remove_item(&mut self, id: &str, cx: &mut Context<Self>) {
        self.ledger.record_write(id, None);
        let before = self.items.len();
        self.items.retain(|s| s.id != id);
        if self.items.len() != before {
            self.total = self.total.map(|t| (t - 1).max(0));
            cx.notify();
        }
    }
}
