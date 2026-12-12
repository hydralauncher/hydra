//! The Screenshots tab (behind the SCREENSHOTS flag): the game filter
//! (GET /users/:id/screenshots/games, kept per profile in
//! `profile-screenshot-game:<id>`) and the Recent / Top sort
//! (`profile-screenshot-sort-by`), then the cards with their game and
//! capture date, paged on near the end of the page; only the rows near the
//! view are built. The empty states (failed, private, filtered, someone
//! else's, mine with the hotkey tip) and `?screenshot=` links, which open
//! the viewer on that screenshot.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, Entity, IntoElement, ParentElement, SharedString, Styled,
    Subscription, Window, canvas, div, prelude::*, px,
};
use hydra_core::api::Options;
use hydra_core::screenshots::feed::{
    self as logic, ALL_GAMES_FILTER, GameFilterItem, TotalUpdate, apply_total_update,
};

use super::{BoundsCell, ProfilePage, num};
use crate::app;
use crate::components::dropdown::{self, Item};
use crate::components::{ButtonTheme, button};
use crate::screenshot_ui::widgets::{self, CardVariant, OpenFn};
use crate::screenshot_ui::{Entry, Feed, NavList, Source, open_viewer, t};
use crate::theme::{self, hex};
use crate::ui_thread;

const SORT_KEY: &str = "profile-screenshot-sort-by";
const GAME_KEY: &str = "profile-screenshot-game";

#[derive(Default)]
pub(super) struct Screenshots {
    pub feed: Option<Entity<Feed>>,
    pub games: Vec<GameFilterItem>,
    pub games_loaded: bool,
    request: u64,
    pub sort: &'static str,
    pub game_filter: String,
    /// The server's total (None: the profile's screenshotCount)
    pub total: Option<i64>,
    /// ?screenshot= waiting for the tab, and the route to put back without it
    pub requested: Option<String>,
    clear_route: Option<String>,
    pub grid_top: Rc<Cell<Option<f32>>>,
    pub game_anchor: BoundsCell,
    pub sort_anchor: BoundsCell,
    subscription: Option<Subscription>,
}

/// "0", "1", …: dropdown ids for the games (they need 'static strs).
fn index_id(i: usize) -> &'static str {
    thread_local! {
        static IDS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        while ids.len() <= i {
            let n = ids.len();
            ids.push(Box::leak(n.to_string().into_boxed_str()));
        }
        ids[i]
    })
}

impl ProfilePage {
    /// A profile opened: forget the last one's tab.
    pub(super) fn reset_screenshots(&mut self) {
        self.screenshots = Screenshots {
            sort: "recent",
            game_filter: ALL_GAMES_FILTER.into(),
            ..Screenshots::default()
        };
    }

    /// `?screenshot=` (a notification): the tab opens it once it shows.
    pub(super) fn request_screenshot(&mut self, id: String, clear_route: String) {
        self.screenshots.requested = Some(id);
        self.screenshots.clear_route = Some(clear_route);
    }

    /// The tab opens (afresh for each user): the games, then
    /// the first page with the stored sort and game.
    pub(super) fn open_screenshots(&mut self, cx: &mut Context<Self>) {
        let user_id = self.user_id.clone();
        if user_id.is_empty() {
            return;
        }
        let requested = self.screenshots.requested.take();
        let clear_route = self.screenshots.clear_route.take();
        let total = self.screenshots.total;
        let request = self.screenshots.request + 1;
        self.screenshots = Screenshots {
            sort: match app::storage_get(SORT_KEY).as_deref() {
                Some("top") => "top",
                _ => "recent",
            },
            game_filter: app::storage_get(&format!("{GAME_KEY}:{user_id}"))
                .unwrap_or_else(|| ALL_GAMES_FILTER.into()),
            total,
            request,
            requested,
            clear_route,
            ..Screenshots::default()
        };
        let feed = Feed::create(None, cx);
        let weak = cx.entity().downgrade();
        feed.update(cx, |f, _| {
            // the tab's count follows the server unless filtered
            f.on_total(move |total, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let filtered = page.screenshots.game_filter != ALL_GAMES_FILTER;
                    let current = page.screenshots_count();
                    page.screenshots.total = Some(apply_total_update(
                        current,
                        TotalUpdate::Server {
                            total,
                            is_filtered: filtered,
                        },
                    ));
                    cx.notify();
                });
            });
        });
        self.screenshots.subscription = Some(cx.observe(&feed, |_, _, cx| cx.notify()));
        self.screenshots.feed = Some(feed);
        let api = app::api();
        let signed_in = crate::screenshot_ui::viewer_id().is_some();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-screenshot-games",
            move || {
                api.get(
                    &logic::user_screenshot_games_path(&user_id),
                    &[],
                    Options {
                        needs_auth: signed_in,
                        timeout: None,
                    },
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let s = &mut page.screenshots;
                    if s.request != request {
                        return;
                    }
                    s.games = match result {
                        Ok(value) => GameFilterItem::list_from_value(&value),
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load screenshot games: {error}");
                            Vec::new()
                        }
                    };
                    s.games_loaded = true;
                    page.sync_screenshots_source(cx);
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// The selected game, when the stored one is still in the list.
    fn selected_game(&self) -> Option<&GameFilterItem> {
        let s = &self.screenshots;
        s.games.iter().find(|g| g.filter_value() == s.game_filter)
    }

    fn effective_filter(&self) -> String {
        if self.screenshots.games_loaded && self.selected_game().is_none() {
            ALL_GAMES_FILTER.into()
        } else {
            self.screenshots.game_filter.clone()
        }
    }

    /// The feed's source (the user, the viewer, the sort and the game) once
    /// the games are in.
    fn sync_screenshots_source(&mut self, cx: &mut Context<Self>) {
        let Some(feed) = self.screenshots.feed.clone() else {
            return;
        };
        let source = self.screenshots.games_loaded.then(|| {
            let game = self.selected_game().cloned();
            Source::User {
                user_id: self.user_id.clone(),
                sort: self.screenshots.sort.to_string(),
                shop: game.as_ref().map(|g| g.shop.clone()),
                object_id: game.and_then(|g| g.object_id),
                take: crate::screenshot_ui::PAGE_SIZE,
                needs_auth: crate::screenshot_ui::viewer_id().is_some(),
            }
        });
        feed.update(cx, |f, cx| f.set_source(source, cx));
    }

    /// The tab's count: the server's total, else the profile's
    /// screenshotCount, else 0
    pub(super) fn screenshots_count(&self) -> i64 {
        self.screenshots.total.unwrap_or_else(|| {
            self.profile
                .as_ref()
                .map(|p| num(p, "screenshotCount") as i64)
                .unwrap_or(0)
        })
    }

    pub(super) fn load_more_screenshots(&mut self, cx: &mut Context<Self>) {
        if let Some(feed) = self.screenshots.feed.clone() {
            let can = {
                let f = feed.read(cx);
                f.has_loaded && f.has_more() && !f.loading && !f.load_more_failed
            };
            if can {
                cx.defer(move |cx| feed.update(cx, |f, cx| f.load_more(cx)));
            }
        }
    }

    fn screenshot_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let effective = self.effective_filter();
        let selected = self.selected_game().cloned();
        let game_label: SharedString = match &selected {
            Some(game) if effective != ALL_GAMES_FILTER => self.game_option_label(game),
            _ => t("all_games"),
        };
        let sort = self.screenshots.sort;
        let game_anchor = self.screenshots.game_anchor.clone();
        let sort_anchor = self.screenshots.sort_anchor.clone();
        let games = self.screenshots.games.clone();
        let labels: Vec<SharedString> = games.iter().map(|g| self.game_option_label(g)).collect();
        let now = Instant::now();
        let hub = crate::screenshot_ui::hub(cx);
        let icons: Vec<_> = hub.update(cx, |h, hcx| {
            games
                .iter()
                .map(|g| {
                    g.icon_url
                        .as_deref()
                        .filter(|u| !u.is_empty())
                        .and_then(|u| {
                            h.picture(u, (16.0 * app::scale()).ceil() as u32, now, hcx)
                                .image
                        })
                })
                .collect()
        });
        let game_trigger = self
            .filter_trigger(
                "profile-screenshot-game",
                t("game"),
                if effective == ALL_GAMES_FILTER {
                    "stack-14"
                } else {
                    "image"
                },
                game_label,
                self.screenshots.game_anchor.clone(),
                window,
                cx,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                let Some(anchor) = game_anchor.get() else {
                    return;
                };
                let mut items = vec![
                    Item::new("all", t("all_games"), "stack-14")
                        .checked(effective == ALL_GAMES_FILTER),
                ];
                for (i, game) in games.iter().enumerate() {
                    items.push(
                        Item::new(index_id(i), labels[i].clone(), "image")
                            .image(icons[i].clone())
                            .checked(game.filter_value() == effective),
                    );
                }
                let values: Vec<String> = games.iter().map(GameFilterItem::filter_value).collect();
                let weak = cx.entity().downgrade();
                dropdown::show_filter(
                    items,
                    anchor,
                    move |id, _, cx| {
                        let value = if id == "all" {
                            ALL_GAMES_FILTER.to_string()
                        } else {
                            id.parse::<usize>()
                                .ok()
                                .and_then(|i| values.get(i).cloned())
                                .unwrap_or_else(|| ALL_GAMES_FILTER.into())
                        };
                        let _ = weak.update(cx, |page, cx| {
                            app::storage_set(&format!("{GAME_KEY}:{}", page.user_id), &value);
                            page.screenshots.game_filter = value;
                            page.sync_screenshots_source(cx);
                            cx.notify();
                        });
                    },
                    cx,
                );
            }));
        let sort_trigger = self
            .filter_trigger(
                "profile-screenshot-sort",
                t("sort_by"),
                if sort == "top" { "flame" } else { "history-14" },
                t(if sort == "top" {
                    "sort_top"
                } else {
                    "sort_recent"
                }),
                self.screenshots.sort_anchor.clone(),
                window,
                cx,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                let Some(anchor) = sort_anchor.get() else {
                    return;
                };
                let items = vec![
                    Item::new("recent", t("sort_recent"), "history-14").checked(sort == "recent"),
                    Item::new("top", t("sort_top"), "flame").checked(sort == "top"),
                ];
                let weak = cx.entity().downgrade();
                dropdown::show_filter(
                    items,
                    anchor,
                    move |id, _, cx| {
                        let next = if id == "top" { "top" } else { "recent" };
                        let _ = weak.update(cx, |page, cx| {
                            app::storage_set(SORT_KEY, next);
                            page.screenshots.sort = next;
                            page.sync_screenshots_source(cx);
                            cx.notify();
                        });
                    },
                    cx,
                );
            }));
        div()
            .mb(px(16.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(game_trigger)
            .child(sort_trigger)
    }

    /// A game option's label: "Title (n)", with the store when two games share
    /// the title; custom games together.
    fn game_option_label(&self, game: &GameFilterItem) -> SharedString {
        let title = |g: &GameFilterItem| -> String {
            if g.shop == "custom" {
                t("custom_games").to_string()
            } else {
                g.title
                    .clone()
                    .unwrap_or_else(|| t("unknown_game").to_string())
            }
        };
        let name = title(game);
        let same = self
            .screenshots
            .games
            .iter()
            .filter(|g| title(g) == name)
            .count();
        if game.shop == "custom" || same < 2 {
            crate::screenshot_ui::t_with(
                "game_filter_option",
                &[
                    ("title", name.into()),
                    ("amount", game.count.to_string().into()),
                ],
            )
        } else {
            crate::screenshot_ui::t_with(
                "game_filter_option_with_store",
                &[
                    ("title", name.into()),
                    (
                        "store",
                        t(&format!("store_{}", game.shop)).to_string().into(),
                    ),
                    ("amount", game.count.to_string().into()),
                ],
            )
        }
    }

    fn screenshots_empty(
        &self,
        failed: bool,
        hidden_reason: Option<String>,
        filtered: bool,
    ) -> AnyElement {
        let me = self.is_me();
        let body = |content: Div| div().pt(px(16.)).child(content).into_any_element();
        if failed {
            let feed = self.screenshots.feed.clone();
            return body(Self::empty_copy(
                None,
                t("screenshots_load_failed"),
                None,
                Some(
                    button("profile-screenshots-retry", ButtonTheme::Outline)
                        .label(t("retry"))
                        .on_click(move |_, _, cx| {
                            if let Some(feed) = feed.clone() {
                                feed.update(cx, |f, cx| f.reload(cx));
                            }
                        }),
                ),
            ));
        }
        if !me && let Some(reason) = hidden_reason {
            // a locked profile
            return body(Self::empty_copy(
                Some("lock-24"),
                t(if reason == "FRIENDS_ONLY" {
                    "screenshots_friends_only"
                } else {
                    "screenshots_private"
                }),
                None,
                None,
            ));
        }
        if filtered {
            return body(Self::empty_copy(
                None,
                t("no_screenshots_for_game"),
                None,
                None,
            ));
        }
        if !me {
            return body(Self::empty_copy(
                Some("image-24"),
                t("no_user_screenshots"),
                Some(t("no_user_screenshots_description")),
                None,
            ));
        }
        body(
            Self::empty_copy(Some("device-camera-24"), t("no_screenshots"), None, None).child(
                div()
                    .max_w(px(420.))
                    .text_color(hex(theme::BODY))
                    .child(widgets::hotkey_tip(theme::BODY_SIZE, true)),
            ),
        )
    }

    pub(super) fn render_screenshots(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.screenshots.feed.is_none() {
            self.open_screenshots(cx);
        }
        let since = now.duration_since(self.tab_shown_at).as_secs_f32();
        let tab_t = theme::ease((since / 0.2).min(1.0));
        let mut animating = since < 0.2;
        let Some(feed_entity) = self.screenshots.feed.clone() else {
            return div().into_any_element();
        };
        // ?screenshot=: opened once the tab is up, then the parameter goes
        if let Some(id) = self.screenshots.requested.take() {
            if crate::screenshot_ui::is_mock_local(&id) {
                // HYDRA_SCREENSHOTS_MOCK: a local screenshot's review panel
                let feed = feed_entity.clone();
                cx.defer_in(window, move |_, window, cx| {
                    crate::screenshot_ui::open_mock_local(feed, &id, window, cx)
                });
            } else {
                let nav = NavList::feed(feed_entity.clone(), None);
                let owner = self.user_id.clone();
                cx.defer(move |cx| crate::screenshot_ui::open_by_id(nav, owner, id, cx));
            }
            if let Some(route) = self.screenshots.clear_route.take() {
                crate::shell::replace_current(route, cx);
            }
        }
        let (items, initial, failed, hidden_reason, loading, has_more, more_failed) = {
            let f = feed_entity.read(cx);
            (
                f.items.clone(),
                !f.has_loaded || (f.loading && f.items.is_empty()),
                f.has_failed,
                f.hidden_reason.clone(),
                f.loading,
                f.has_more(),
                f.load_more_failed,
            )
        };
        let filtered = self.effective_filter() != ALL_GAMES_FILTER;
        let show_filters = !self.screenshots.games.is_empty() && hidden_reason.is_none();
        let mut column = div()
            .relative()
            .left(px(-10. * (1.0 - tab_t)))
            .when(tab_t < 1.0, |d| d.opacity(tab_t))
            .flex()
            .flex_col();
        if show_filters {
            column = column.child(self.screenshot_filters(window, cx));
        }
        if initial {
            column = column.child(
                div()
                    .p(px(16.))
                    .flex()
                    .justify_center()
                    .text_color(hex(theme::BODY))
                    .child(t("loading_screenshots")),
            );
        } else if items.is_empty() {
            column = column.child(self.screenshots_empty(failed, hidden_reason, filtered));
        }
        if !items.is_empty() {
            // .screenshot-grid--large, only the rows near the view built
            let (cols, card_w) = widgets::grid_columns(width, 290.0);
            let card_h = widgets::card_height(CardVariant::Profile, card_w);
            let row_step = card_h + 12.0;
            let rows = items.len().div_ceil(cols);
            let viewport_top = self.scroll.offset(now);
            let viewport_h = self.scroll.viewport_height().max(800.0);
            let grid_top = self.screenshots.grid_top.get().unwrap_or(0.0);
            let view_top = viewport_top - grid_top;
            let first_row = ((view_top / row_step).floor() as i64 - 2).max(0) as usize;
            let shown_rows = (viewport_h / row_step).ceil() as usize + 5;
            let first = (first_row * cols).min(items.len());
            let last = ((first_row + shown_rows) * cols).min(items.len());
            let me = self.is_me();
            let show_comments = crate::screenshot_ui::comments_enabled();
            let nav = NavList::feed(feed_entity.clone(), None);
            let open: OpenFn = Rc::new(move |s, window, cx| {
                open_viewer(nav.clone(), Entry::Uploaded(s.clone()), window, cx)
            });
            let hub = crate::screenshot_ui::hub(cx);
            let (cards, anim) = hub.update(cx, |h, hcx| {
                let mut out = Vec::new();
                let mut anim = false;
                for (i, s) in items.iter().enumerate().take(last).skip(first) {
                    let (x, y) = (
                        (i % cols) as f32 * (card_w + 12.0),
                        (i / cols) as f32 * row_step,
                    );
                    let (el, a) = widgets::card(
                        h,
                        hcx,
                        s,
                        CardVariant::Profile,
                        card_w,
                        me,
                        show_comments,
                        open.clone(),
                        now,
                    );
                    anim |= a;
                    out.push(div().absolute().left(px(x)).top(px(y)).child(el));
                }
                anim |= h.animating(now);
                h.sweep(window, now);
                (out, anim)
            });
            animating |= anim;
            let top_cell = self.screenshots.grid_top.clone();
            let (viewport_y, offset_now) = (self.scroll.viewport_top(), viewport_top);
            column = column.child(
                div()
                    .relative()
                    .h(px(rows as f32 * row_step - 12.0))
                    .children(cards)
                    .child(
                        // the grid's top in the scrolled content
                        canvas(
                            move |b, _, _| {
                                top_cell.set(Some(f32::from(b.origin.y) - viewport_y + offset_now));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            );
            if loading {
                column = column.child(
                    div()
                        .p(px(16.))
                        .flex()
                        .justify_center()
                        .text_color(hex(theme::BODY))
                        .child(t("loading_screenshots")),
                );
            }
        }
        if more_failed {
            let feed = feed_entity.clone();
            column = column.child(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .text_color(hex(theme::BODY))
                    .child(t("load_more_failed"))
                    .child(
                        button("profile-screenshots-more-retry", ButtonTheme::Outline)
                            .label(t("retry"))
                            .on_click(move |_, _, cx| feed.update(cx, |f, cx| f.load_more(cx))),
                    ),
            );
        }
        // a page that doesn't fill the view asks for more
        if has_more && !loading && !more_failed && self.scroll.max() <= 48.0 && !initial {
            self.load_more_screenshots(cx);
        }
        if animating {
            window.request_animation_frame();
            crate::shell::animating();
        }
        column.into_any_element()
    }
}
