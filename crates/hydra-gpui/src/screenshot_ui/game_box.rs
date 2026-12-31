//! The game page's sidebar screenshots section. The signed-in user's
//! screenshots of the game (local ones not uploaded yet, then the uploads,
//! newest first), four at most in a 2x2 grid; with none, the community's
//! top four (unless hidden in Settings), else the empty state with the
//! hotkey tip. "View all" opens the modal.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, prelude::*, px, svg,
};
use hydra_core::screenshots::mine::Status;

use super::feed::{Feed, Source};
use super::mine::{Mine, MineEntry, MineState};
use super::viewer::{self, Entry, NavList};
use super::widgets::{self, OpenFn};
use super::{hub, t, viewer_id};
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

/// SIDEBAR_SCREENSHOT_COUNT
const COUNT: usize = 4;

pub struct GameBox {
    /// the library game (my screenshots) and the catalogue game (the community's)
    library: (String, String),
    community: (String, String),
    mine: Mine,
    community_feed: Entity<Feed>,
    width: f32,
    started: Instant,
    state: Option<MineState>,
    /// every merged entry (the viewer steps through them, past the four)
    all_items: Vec<MineEntry>,
    falls_back: bool,
    _subscriptions: Vec<Subscription>,
}

impl GameBox {
    pub fn new(
        library: (String, String),
        community: (String, String),
        cx: &mut Context<Self>,
    ) -> Self {
        let mine = Mine::new(&library.0, &library.1, "recent", COUNT, cx);
        let community_feed = Feed::create(None, cx);
        let subscriptions = vec![
            cx.observe(&hub(cx), |_, _, cx| cx.notify()),
            cx.observe(&mine.feed, |_, _, cx| cx.notify()),
            cx.observe(&community_feed, |_, _, cx| cx.notify()),
        ];
        GameBox {
            library,
            community,
            mine,
            community_feed,
            width: 0.0,
            started: Instant::now(),
            state: None,
            all_items: Vec::new(),
            falls_back: false,
            _subscriptions: subscriptions,
        }
    }

    /// The Settings switch, or a custom game: nobody else has that one.
    fn hides_community(&self) -> bool {
        self.community.0 == "custom" || super::preferences().hide_community
    }

    /// Before the page builds the section: the width, the state and the
    /// title ("Community Screenshots" when it falls back to them).
    pub fn prepare(&mut self, width: f32, cx: &mut Context<Self>) -> SharedString {
        self.width = width;
        let state = self.mine.state(cx);
        let community_hidden = self.hides_community();
        let no_mine = state.status != Status::Loading
            && state.status != Status::Failed
            && state.status != Status::Partial
            && state.items.is_empty();
        self.falls_back = no_mine && !community_hidden;
        // the community's feed reads only to fall back
        let source = self.falls_back.then(|| Source::Game {
            shop: self.community.0.clone(),
            object_id: self.community.1.clone(),
            sort: "top".into(),
            take: COUNT,
            needs_auth: viewer_id().is_some(),
        });
        self.community_feed
            .update(cx, |f, cx| f.set_source(source, cx));
        self.state = Some(state);
        if self.falls_back {
            t("community_screenshots_tab")
        } else {
            t("my_screenshots")
        }
    }

    fn view_all(&self, tab: &'static str) -> AnyElement {
        let (library, community) = (self.library.clone(), self.community.clone());
        button(
            SharedString::from(format!("box-view-all-{tab}")),
            ButtonTheme::Outline,
        )
        .label(t("view_all"))
        .on_click(move |_, _, cx| {
            super::open_modal(library.clone(), community.clone(), tab, cx);
        })
        .w_full()
        .into_any_element()
    }

    fn skeleton(&self, inner: f32) -> Vec<AnyElement> {
        let half = (inner - 8.0) / 2.0;
        let cell = || {
            crate::components::skeleton::skeleton(
                Some(half),
                half * 9.0 / 16.0,
                6.0,
                self.started,
                hex(0x2a2a2a),
            )
        };
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().gap(px(8.)).child(cell()).child(cell()))
                .child(div().flex().gap(px(8.)).child(cell()).child(cell()))
                .into_any_element(),
            crate::components::skeleton::skeleton(None, 40.0, 8.0, self.started, hex(0x2a2a2a))
                .into_any_element(),
        ]
    }

    /// The empty state: "No screenshots for this game yet" and the hotkey tip.
    fn empty_state(title: SharedString, extra: Option<AnyElement>) -> AnyElement {
        div()
            .pt(px(8.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(hex(theme::MUTED))
                    .child(
                        svg()
                            .path(icon("image"))
                            .size(px(16.))
                            .flex_none()
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(title),
            )
            .children(extra)
            .into_any_element()
    }

    /// The partial notice: what failed to load, and Try again.
    fn partial_notice(local_failed: bool, published_failed: bool, mine: &Mine) -> AnyElement {
        partial_notice(local_failed, published_failed, mine)
    }
}

/// The partial notice: what failed to load, and Try again.
pub(super) fn partial_notice(
    local_failed: bool,
    published_failed: bool,
    mine: &Mine,
) -> AnyElement {
    let feed = mine.feed.clone();
    let (shop, object_id) = (mine.shop.clone(), mine.object_id.clone());
    div()
        .mb(px(12.))
        .px(px(12.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.04))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::BODY))
        .child(
            svg()
                .path(icon("alert-14"))
                .size(px(14.))
                .flex_none()
                .text_color(hex(theme::BODY)),
        )
        // the column's stretch is what wraps the text beside the link
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().w_full().child(t(if local_failed {
                    "local_screenshots_load_failed"
                } else {
                    "published_screenshots_load_failed"
                }))),
        )
        .child(
            div()
                .id("mine-partial-retry")
                .flex_none()
                .cursor_pointer()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .underline()
                .on_click(move |_, _, cx| {
                    if local_failed {
                        let (shop, object_id) = (shop.clone(), object_id.clone());
                        hub(cx).update(cx, |h, cx| h.retry_local(&shop, &object_id, cx));
                    }
                    if published_failed {
                        feed.update(cx, |f, cx| f.reload(cx));
                    }
                })
                .child(t("retry")),
        )
        .into_any_element()
}

impl GameBox {
    /// The grid: two columns; one or two screenshots span the width, and a
    /// third one under a pair.
    fn grid(cells: Vec<(AnyElement, bool)>) -> AnyElement {
        let n = cells.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut iter = cells.into_iter();
        let full_rows = match n {
            1 | 2 => n,
            _ => 0,
        };
        for _ in 0..full_rows {
            if let Some((cell, _)) = iter.next() {
                rows.push(cell);
            }
        }
        let rest: Vec<(AnyElement, bool)> = iter.collect();
        let mut rest = rest.into_iter().peekable();
        while let Some((a, _)) = rest.next() {
            match rest.next() {
                Some((b, _)) => rows.push(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(a)
                        .child(b)
                        .into_any_element(),
                ),
                None => rows.push(a),
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(rows)
            .into_any_element()
    }

    /// The cells' widths for `n` screenshots.
    fn widths(n: usize, inner: f32) -> Vec<f32> {
        let half = (inner - 8.0) / 2.0;
        match n {
            1 => vec![inner],
            2 => vec![inner, inner],
            3 => vec![half, half, inner],
            _ => vec![half; n],
        }
    }
}

impl Render for GameBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let state = match self.state.take() {
            Some(s) => s,
            None => {
                let width = self.width;
                self.prepare(width, cx);
                self.state.take().unwrap_or(MineState {
                    items: Vec::new(),
                    status: Status::Loading,
                    local_failed: false,
                    published_failed: false,
                    can_fetch_published: false,
                })
            }
        };
        let inner = (self.width - 32.0).max(0.0);
        let show_comments = super::comments_enabled();
        let community_hidden = self.hides_community();
        let hub_entity = hub(cx);
        let mut children: Vec<AnyElement> = Vec::new();
        let mut animating = false;
        match state.status {
            Status::Loading => {
                children.extend(self.skeleton(inner));
                crate::pace::request_frame(window, crate::pace::DECORATIVE);
            }
            Status::Failed => {
                let mine_retry = (
                    self.mine.shop.clone(),
                    self.mine.object_id.clone(),
                    self.mine.feed.clone(),
                );
                children.push(Self::empty_state(
                    t("screenshots_load_failed"),
                    Some(
                        button("box-retry", ButtonTheme::Outline)
                            .label(t("retry"))
                            .on_click(move |_, _, cx| {
                                let (shop, object_id, feed) = mine_retry.clone();
                                hub(cx).update(cx, |h, cx| h.retry_local(&shop, &object_id, cx));
                                feed.update(cx, |f, cx| {
                                    if f.source().is_some() {
                                        f.reload(cx);
                                    }
                                });
                            })
                            .into_any_element(),
                    ),
                ));
            }
            _ => {
                let partial = (state.status == Status::Partial).then(|| {
                    Self::partial_notice(state.local_failed, state.published_failed, &self.mine)
                });
                let top: Vec<MineEntry> = state.items.iter().take(COUNT).cloned().collect();
                if top.is_empty() && partial.is_some() {
                    children.extend(partial);
                    children.push(self.view_all("mine"));
                } else if top.is_empty() && community_hidden {
                    children.push(Self::empty_state(
                        t("no_game_screenshots_yet"),
                        Some(widgets::hotkey_tip(theme::SMALL_SIZE, true).into_any_element()),
                    ));
                    children.push(self.view_all("mine"));
                } else if top.is_empty() {
                    // the community's screenshots
                    let feed = self.community_feed.read(cx);
                    let items: Vec<_> = feed.items.iter().take(COUNT).cloned().collect();
                    let loading = !feed.has_loaded && !feed.has_failed;
                    if loading && items.is_empty() {
                        children.extend(self.skeleton(inner));
                        window.request_animation_frame();
                    } else if items.is_empty() {
                        children.push(Self::empty_state(
                            t("no_game_screenshots_yet"),
                            Some(widgets::hotkey_tip(theme::SMALL_SIZE, true).into_any_element()),
                        ));
                    } else {
                        let feed_entity = self.community_feed.clone();
                        let open: OpenFn = Rc::new(move |s, window, cx| {
                            viewer::open_viewer(
                                NavList::feed(feed_entity.clone(), None),
                                Entry::Uploaded(s.clone()),
                                window,
                                cx,
                            );
                        });
                        let widths = Self::widths(items.len(), inner);
                        let cells = hub_entity.update(cx, |h, hcx| {
                            items
                                .iter()
                                .zip(widths)
                                .map(|(s, w)| {
                                    widgets::box_thumbnail(
                                        h,
                                        hcx,
                                        s,
                                        w,
                                        show_comments,
                                        open.clone(),
                                        now,
                                    )
                                })
                                .collect::<Vec<_>>()
                        });
                        animating |= cells.iter().any(|(_, a)| *a);
                        children.push(Self::grid(cells));
                        children.push(self.view_all("community"));
                    }
                } else {
                    children.extend(partial);
                    self.all_items = state.items.clone();
                    let weak = cx.entity().downgrade();
                    let nav = NavList::entries(
                        self.mine.feed.clone(),
                        Rc::new(move |cx| {
                            weak.upgrade()
                                .map(|b| b.read(cx).all_items.clone())
                                .unwrap_or_default()
                        }),
                        self.library.clone(),
                    );
                    let open: OpenFn = {
                        let nav = nav.clone();
                        Rc::new(move |s, window, cx| {
                            viewer::open_viewer(nav.clone(), Entry::Uploaded(s.clone()), window, cx)
                        })
                    };
                    let open_local: widgets::LocalFn = Rc::new(move |s, window, cx| {
                        viewer::open_viewer(nav.clone(), Entry::Local(s.clone()), window, cx)
                    });
                    let widths = Self::widths(top.len(), inner);
                    let cells = hub_entity.update(cx, |h, hcx| {
                        top.iter()
                            .zip(widths)
                            .map(|(entry, w)| match entry {
                                MineEntry::Uploaded(s) => widgets::box_thumbnail(
                                    h,
                                    hcx,
                                    s,
                                    w,
                                    show_comments,
                                    open.clone(),
                                    now,
                                ),
                                MineEntry::Local(s) => (
                                    widgets::local_tile(
                                        h,
                                        hcx,
                                        s,
                                        w,
                                        false,
                                        open_local.clone(),
                                        now,
                                        window,
                                    ),
                                    false,
                                ),
                            })
                            .collect::<Vec<_>>()
                    });
                    animating |= cells.iter().any(|(_, a)| *a);
                    children.push(Self::grid(cells));
                    children.push(self.view_all("mine"));
                }
            }
        }
        hub_entity.update(cx, |h, _| {
            animating |= h.animating(now);
            h.sweep(window, now);
        });
        if animating {
            window.request_animation_frame();
        }
        div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(children)
    }
}
