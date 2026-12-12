//! My Screenshots' View all. A 1280x880 modal whose header holds the My
//! Screenshots / Community Screenshots tabs between LB / RB badges (the
//! bumpers switch them). Mine: the user's uploads of the game, 24 a page,
//! grouped by capture day (Today, Yesterday, else the weekday and date) in
//! a grid of cards at least 260px wide, then Load more; the empty message
//! (hotkey hint, Browse community or Close) and the failure message with
//! Retry. Community: Hide spoilers, the Recent / Top sort, cards at least
//! 360px wide with their author, Load more; when the user hid community
//! screenshots, the notice with Go to settings / Proceed anyway. A card
//! opens the screenshot lightbox on the list it belongs to.
//!
//! Reads only: `GET /users/{me}/screenshots?take=24&sort=recent&shop&objectId`
//! and `GET /games/{shop}/{objectId}/screenshots?take=24&sort=..`, with
//! their cursors.
//!
//! Mine also shows the pending local screenshots (local tiles, card look)
//! among the uploads, by capture day.
//!
//! Also: the partial notice (the uploads failing beside a read local
//! list), the spoiler auto-paging (resumed by Load more), the community
//! sort kept in local storage (`big-picture:game-screenshots-sort`), and
//! the bumper fallback while the focus is outside the modal.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, ScrollHandle, SharedString, Styled,
    Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::api::Options;
use hydra_core::screenshots::feed::merge_pages;
use hydra_core::screenshots::feed::{Page, Screenshot};

use super::super::screenshots::{self, Card};
use crate::app::tr;
use crate::big_picture::components::bumper_badge::bumper_badge;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::segmented_control::SegmentedControl;
use crate::big_picture::components::tabs::{Tabs, TabsItem};
use crate::big_picture::components::{icon, skeleton};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

const LAYER_ID: &str = "game-screenshots-modal-layer";
const REGION_ID: &str = "game-screenshots-modal";
const TOOLBAR_REGION_ID: &str = "game-screenshots-modal-toolbar";
const GRID_REGION_ID: &str = "game-screenshots-modal-grid";
const LIST_REGION_ID: &str = "game-screenshots-modal-list";
const LIST_SCROLL_ID: &str = "game-screenshots-modal-scroll";
const MINE_GRID_REGION_ID: &str = "game-screenshots-modal-mine-grid";
const SORT_ID: &str = "game-screenshots-modal-sort";
const SPOILERS_ID: &str = "game-screenshots-modal-spoilers";
const LOAD_MORE_ID: &str = "game-screenshots-modal-load-more";
const RETRY_ID: &str = "game-screenshots-modal-retry";
const BROWSE_COMMUNITY_ID: &str = "game-screenshots-modal-browse-community";
const CLOSE_ID: &str = "game-screenshots-modal-close";
const COMMUNITY_SETTINGS_ID: &str = "game-screenshots-modal-community-settings";
const COMMUNITY_PROCEED_ID: &str = "game-screenshots-modal-community-proceed";
const MINE_LOAD_MORE_ID: &str = "game-screenshots-modal-mine-load-more";
const MINE_RETRY_ID: &str = "game-screenshots-modal-mine-retry";
/// The community sort's key in local storage.
const SORT_STORAGE_KEY: &str = "big-picture:game-screenshots-sort";
/// A page's size, and the skeleton's card count.
const PAGE_SIZE: usize = 24;
const SKELETON_COUNT: usize = 6;

fn item_id(id: &str) -> String {
    format!("game-screenshots-modal-item-{id}")
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Mine,
    Community,
}

/// One screenshot feed.
#[derive(Default)]
struct Feed {
    items: Vec<Screenshot>,
    next: Option<String>,
    loaded: bool,
    /// The first page failed / a later page failed.
    failed_initial: bool,
    failed_page: bool,
    loading_more: bool,
    generation: u64,
}

impl Feed {
    fn has_more(&self) -> bool {
        self.next.is_some()
    }
}

impl ScreenshotsModal {
    /// A write elsewhere (a like): both tabs' copies follow.
    pub fn apply_edit(&mut self, id: &str, edit: &hydra_core::screenshots::feed::Edit) {
        for feed in [&mut self.mine, &mut self.community] {
            for s in feed.items.iter_mut().filter(|s| s.id == id) {
                edit.apply(s);
            }
        }
    }

    /// A delete elsewhere: both tabs drop it.
    pub fn remove(&mut self, id: &str) {
        for feed in [&mut self.mine, &mut self.community] {
            feed.items.retain(|s| s.id != id);
        }
    }
}

/// The modal's state (the game page keeps it).
#[derive(Default)]
pub struct ScreenshotsModal {
    pub motion: ModalMotion,
    open_revision: u64,
    tab: Tab,
    shop: String,
    object_id: String,
    community_shop: String,
    community_object_id: String,
    mine: Feed,
    community: Feed,
    sort: &'static str,
    hide_spoilers: bool,
    /// The spoiler paging.
    paging: hydra_core::screenshots::feed::SpoilerPaging,
    opened_community: bool,
    community_stale: bool,
    proceeded: bool,
    scroll: ScrollHandle,
    /// The tab's pending local screenshots (None until read).
    local: Option<Vec<hydra_core::screenshots::LocalScreenshot>>,
    observed_uploads: std::collections::HashMap<String, Option<String>>,
}

impl ScreenshotsModal {
    pub fn is_open(&self) -> bool {
        self.motion.visible()
    }
}

/// Runs `f` on the modal (outside its own update) and redraws.
fn with_modal(cx: &mut App, f: impl FnOnce(&mut ScreenshotsModal)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.game.shots_modal);
            cx.notify();
        });
    }
}

/// View all: opens on My Screenshots.
pub fn open(
    shop: &str,
    object_id: &str,
    community_shop: &str,
    community_object_id: &str,
    cx: &mut App,
) {
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let (shop_for_local, object_for_local) = (shop.clone(), object_id.clone());
    let (cshop, cobject) = (community_shop.to_string(), community_object_id.to_string());
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let open_revision = root.update(cx, |root, cx| {
        let modal = &mut root.pages.game.shots_modal;
        // the stored sort
        let sort = if crate::app::storage_get(SORT_STORAGE_KEY).as_deref() == Some("top") {
            "top"
        } else {
            "recent"
        };
        *modal = ScreenshotsModal {
            open_revision: modal.open_revision + 1,
            sort,
            shop,
            object_id,
            community_shop: cshop,
            community_object_id: cobject,
            ..ScreenshotsModal::default()
        };
        modal.motion.set_visible(true, std::time::Instant::now());
        cx.notify();
        modal.open_revision
    });
    fetch(Tab::Mine, false, cx);
    // the Mine tab's pending local screenshots
    let (shop, object_id) = (shop_for_local, object_for_local);
    crate::ui_thread::spawn(
        "bp-screenshots-modal-local",
        move || super::my_screenshots::fetch_local(&shop, &object_id),
        move |local, cx| {
            with_modal(cx, move |modal| {
                if modal.open_revision == open_revision {
                    modal.local.get_or_insert(local);
                }
            });
        },
    );
}

pub fn update_local_snapshot(list: &[hydra_core::screenshots::LocalScreenshot], cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let update = root.update(cx, |root, cx| {
        let modal = &mut root.pages.game.shots_modal;
        if !modal.is_open() {
            return None;
        }
        let (changed, refresh) = super::my_screenshots::replace_local(
            &mut modal.local,
            &mut modal.observed_uploads,
            list,
            &modal.shop,
            &modal.object_id,
        );
        if changed {
            cx.notify();
        }
        let community = modal.opened_community
            && modal.community_shop != "custom"
            && (!super::my_screenshots::community_hidden() || modal.proceeded);
        if refresh {
            modal.community_stale = true;
        }
        Some((changed, refresh, community))
    });
    if let Some((changed, refresh, community)) = update {
        if changed {
            sync_mine(cx);
        }
        if refresh {
            fetch_page(Tab::Mine, false, true, cx);
            if community {
                fetch_page(Tab::Community, false, true, cx);
            }
        }
    }
}

fn close(cx: &mut App) {
    with_modal(cx, |modal| {
        modal.motion.set_visible(false, std::time::Instant::now());
    });
}

/// The first page of a feed, or the next one (`more`), on a worker.
fn fetch(tab: Tab, more: bool, cx: &mut App) {
    fetch_page(tab, more, false, cx);
}

fn fetch_page(tab: Tab, more: bool, refresh: bool, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let request = root.update(cx, |root, _| {
        let modal = &mut root.pages.game.shots_modal;
        let (shop, object, sort) = match tab {
            Tab::Mine => (modal.shop.clone(), modal.object_id.clone(), "recent"),
            Tab::Community => (
                modal.community_shop.clone(),
                modal.community_object_id.clone(),
                modal.sort,
            ),
        };
        let feed = match tab {
            Tab::Mine => &mut modal.mine,
            Tab::Community => &mut modal.community,
        };
        let cursor = if more { feed.next.clone() } else { None };
        if more {
            if cursor.is_none() || feed.loading_more {
                return None;
            }
            feed.loading_more = true;
        } else {
            feed.generation += 1;
            feed.loading_more = true;
        }
        Some((
            shop,
            object,
            sort,
            cursor,
            feed.generation,
            modal.open_revision,
            if tab == Tab::Mine && !more {
                super::my_screenshots::awaiting_uploads(&modal.local)
            } else {
                Vec::new()
            },
        ))
    });
    let Some((shop, object, sort, cursor, generation, open_revision, awaiting)) = request else {
        return;
    };
    let user = crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
    let signed_in = user.is_some();
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-game-screenshots-modal",
        move || {
            let (path, query) = match tab {
                Tab::Mine => {
                    let Some(user) = user else {
                        return Err(());
                    };
                    hydra_core::screenshots::feed::user_screenshots_path(
                        &user,
                        cursor.as_deref(),
                        PAGE_SIZE,
                        "recent",
                        Some(&shop),
                        Some(&object),
                    )
                }
                Tab::Community => hydra_core::screenshots::feed::game_screenshots_path(
                    &shop,
                    &object,
                    cursor.as_deref(),
                    PAGE_SIZE,
                    sort,
                ),
            };
            let query: Vec<(&str, String)> = query.iter().map(|(k, v)| (*k, v.clone())).collect();
            let fetch = || {
                api.get(
                    &path,
                    &query,
                    if signed_in {
                        Options::default()
                    } else {
                        Options::public()
                    },
                )
                .map(|v| Page::from_value(&v))
                .map_err(|_| ())
            };
            super::my_screenshots::read_owner_feed(|| Some(fetch()), &awaiting).unwrap_or(Err(()))
        },
        move |result: Result<Page, ()>, cx| {
            with_modal(cx, |modal| {
                if modal.open_revision != open_revision {
                    return;
                }
                let feed = match tab {
                    Tab::Mine => &mut modal.mine,
                    Tab::Community => &mut modal.community,
                };
                if feed.generation != generation {
                    return;
                }
                feed.loading_more = false;
                match result {
                    Ok(mut page) => {
                        if more {
                            merge_pages(&mut feed.items, &page.items, |item| item.id.as_str());
                        } else {
                            if tab == Tab::Mine {
                                super::my_screenshots::settle_local_uploads(&mut modal.local);
                            } else {
                                modal.community_stale = false;
                            }
                            if refresh {
                                page.retain_loaded(&feed.items, &feed.next);
                            }
                            feed.items = page.items;
                        }
                        feed.next = page.next_cursor;
                        feed.loaded = true;
                        feed.failed_initial = false;
                        feed.failed_page = false;
                    }
                    Err(()) if more => feed.failed_page = true,
                    Err(()) if refresh && feed.loaded && !feed.failed_initial => {}
                    Err(()) => {
                        feed.loaded = true;
                        feed.failed_initial = true;
                    }
                }
            });
            // the lightbox opened on the community feed follows it (the
            // shown list: spoilers out while they're hidden)
            if tab == Tab::Community
                && let Some(root) = crate::big_picture::root()
            {
                let (items, has_more, failed) = {
                    let modal = &root.read(cx).pages.game.shots_modal;
                    let hide = modal.hide_spoilers;
                    let feed = &modal.community;
                    let items: Vec<Screenshot> = feed
                        .items
                        .iter()
                        .filter(|s| !(hide && s.is_spoiler))
                        .cloned()
                        .collect();
                    (items, feed.has_more(), feed.failed_page)
                };
                screenshots::lightbox::sync(COMMUNITY_PAGING, &items, has_more, failed, cx);
                spoiler_paging(cx);
            }
            // the lightbox opened on the tab's own entries follows them
            if tab == Tab::Mine {
                sync_mine(cx);
            }
        },
    );
}

const COMMUNITY_PAGING: &str = "game-screenshots-modal-community";
const MINE_PAGING: &str = "game-screenshots-modal-mine";

fn sync_mine(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let modal = &root.read(cx).pages.game.shots_modal;
    let entries = mine_viewer(modal).entries;
    let has_more = modal.mine.has_more();
    let failed = modal.mine.failed_page;
    screenshots::lightbox::sync_entries(MINE_PAGING, entries, has_more, failed, cx);
}

/// The Mine tab's lightbox slot: the pending local ones (with more
/// uploads to load, only those as new as the oldest loaded upload) and the
/// uploads in the shown order (grouped by capture day), a deleted local
/// one's focus to the next shown card, else the previous, and the feed's
/// paging.
fn mine_viewer(state: &ScreenshotsModal) -> super::my_screenshots::ViewerSlot {
    use super::my_screenshots::Entry;
    let feed = &state.mine;
    let local = hydra_core::screenshots::mine::within_loaded_uploads(
        state.local.clone().unwrap_or_default(),
        feed.items.last().map(|s| s.captured_at),
        feed.has_more(),
    );
    let entries = super::my_screenshots::merged(&local, &feed.items);
    let times: Vec<i64> = entries.iter().map(|e| e.captured_at()).collect();
    let groups = hydra_core::screenshots::feed::group_by_capture_day(&times);
    let shown: Vec<Entry> = groups
        .iter()
        .flat_map(|(_, indices)| indices.iter().map(|i| entries[*i]))
        .collect();
    let card_id = |e: &Entry| match e {
        Entry::Local(l) => item_id(&format!("mine-local:{}", l.client_id)),
        Entry::Uploaded(s) => item_id(&format!("mine-{}", s.id)),
    };
    let mut focus_after = std::collections::HashMap::new();
    for (i, e) in shown.iter().enumerate() {
        if let Entry::Local(l) = e {
            let next = shown
                .get(i + 1)
                .or(i.checked_sub(1).and_then(|p| shown.get(p)))
                .map(card_id);
            focus_after.insert(l.client_id.clone(), next);
        }
    }
    super::my_screenshots::ViewerSlot {
        entries: shown
            .iter()
            .map(|e| match e {
                Entry::Local(l) => screenshots::lightbox::Entry::Local((*l).clone()),
                Entry::Uploaded(s) => screenshots::lightbox::Entry::Uploaded((*s).clone()),
            })
            .collect(),
        focus_after,
        paging: Some(screenshots::lightbox::Paging {
            source: MINE_PAGING,
            has_more: feed.has_more(),
            failed: feed.failed_page,
            load_more: |cx| fetch(Tab::Mine, true, cx),
        }),
    }
}

/// The lightbox's paging on the community feed.
fn community_paging(feed: &Feed) -> screenshots::lightbox::Paging {
    screenshots::lightbox::Paging {
        source: COMMUNITY_PAGING,
        has_more: feed.has_more(),
        failed: feed.failed_page,
        load_more: |cx| fetch(Tab::Community, true, cx),
    }
}

/// Selects a tab: the community feed loads when first opened; the tab's
/// first item takes the focus on the next frame.
fn select_tab(tab: Tab, window: &mut Window, cx: &mut App) {
    let mut load = None;
    let mut target = String::new();
    with_modal(cx, |modal| {
        let blocked = super::my_screenshots::community_hidden() && !modal.proceeded;
        if tab == Tab::Community
            && (!modal.opened_community || (modal.tab != tab && modal.community_stale))
        {
            modal.opened_community = true;
            if !blocked && !modal.community.loading_more {
                load = Some(modal.community.loaded && !modal.community.failed_initial);
            }
        }
        modal.tab = tab;
        target = match tab {
            Tab::Community if blocked => COMMUNITY_SETTINGS_ID.to_string(),
            Tab::Community => SORT_ID.to_string(),
            Tab::Mine => modal
                .mine
                .items
                .first()
                .map(|s| item_id(&format!("mine-{}", s.id)))
                .unwrap_or_else(|| {
                    if modal.community_shop != "custom" && !blocked {
                        BROWSE_COMMUNITY_ID.to_string()
                    } else {
                        CLOSE_ID.to_string()
                    }
                }),
        };
    });
    if let Some(refresh) = load {
        fetch_page(Tab::Community, false, refresh, cx);
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(32))
                .await;
            let _ = cx.update(|window, _| {
                nav::set_focus(&target, window);
                window.refresh();
            });
        })
        .detach();
}

/// The modal in the modal layer, while mounted.
pub fn render(
    state: &mut ScreenshotsModal,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let viewport = window.viewport_size();
    let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
    let width = 1280f32.min(vw - 96.);
    let has_community = state.community_shop != "custom";
    let blocked = super::my_screenshots::community_hidden() && !state.proceeded;
    let tab = if has_community { state.tab } else { Tab::Mine };

    let header = has_community.then(|| {
        let items = vec![
            TabsItem::new("mine", tr("screenshots.my_screenshots")),
            TabsItem::new("community", tr("screenshots.community_screenshots_tab")),
        ];
        let value = if tab == Tab::Mine {
            "mine"
        } else {
            "community"
        };
        let tabs = Tabs::new(
            "game-screenshots-modal-tabs",
            items,
            value,
            |value, window, cx| {
                select_tab(
                    if value == "community" {
                        Tab::Community
                    } else {
                        Tab::Mine
                    },
                    window,
                    cx,
                )
            },
        )
        .parent_region_id(REGION_ID)
        .manage_focus_region(false)
        .items_focusable(false)
        .fill(true)
        .render(window, cx);
        // the bumper fallback: LB / RB still step the tabs while the modal's
        // layer is active but the focus is outside it (none, or a vanished
        // item's), where the tabs' own bumpers don't listen
        if nav::active_layer_id().as_deref() == Some(LAYER_ID)
            && !nav::focus_within_region(REGION_ID)
        {
            use crate::big_picture::nav::input::{Listen, PadButton, listen};
            for (button, next) in [
                (
                    PadButton::LeftBumper,
                    (tab == Tab::Community).then_some(Tab::Mine),
                ),
                (
                    PadButton::RightBumper,
                    (tab == Tab::Mine).then_some(Tab::Community),
                ),
            ] {
                if let Some(next) = next {
                    listen(
                        format!("game-screenshots-modal-bumper-{button:?}"),
                        Listen::Button(button),
                        Handler::new(move |window, cx| select_tab(next, window, cx)),
                    );
                }
            }
        }
        // the tabs: the badges sit 15px above the tabs' bottom; 48px clear
        // of the close button
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(12.))
            .mr(px(48.))
            .child(bumper_badge("LB", false).mb(px(15.)))
            .child(div().flex_1().min_w_0().children(tabs))
            .child(bumper_badge("RB", false).mb(px(15.)))
            .into_any_element()
    });
    let style = ModalStyle {
        width,
        height: Some(880f32.min(vh - 64.)),
        content_padding: (24., 24., 0., 24.),
        header_content: header.map(|el| std::rc::Rc::new(std::cell::Cell::new(Some(el)))),
        ..ModalStyle::default()
    };
    let list_w = width - 2. - 48. - 16.;
    let scroll = state.scroll.clone();
    let initial = match tab {
        Tab::Mine => state
            .mine
            .items
            .first()
            .map(|s| item_id(&format!("mine-{}", s.id)))
            .or_else(|| {
                state.mine.loaded.then(|| {
                    if has_community && !blocked {
                        BROWSE_COMMUNITY_ID.to_string()
                    } else {
                        CLOSE_ID.to_string()
                    }
                })
            }),
        Tab::Community => Some(
            if blocked {
                COMMUNITY_SETTINGS_ID
            } else {
                SORT_ID
            }
            .to_string(),
        ),
    };
    let state = &*state;
    Modal {
        layer_id: LAYER_ID.into(),
        title: tr("screenshots.tab_title"),
        description: None,
        initial_focus_id: initial,
        on_close: Handler::new(|_, cx| close(cx)),
        close_on_backdrop: true,
        close_on_b: true,
        busy: false,
        style,
        cover_image: None,
    }
    .render(&state.motion, window, |window| {
        Group::vertical(REGION_ID).scope(|| {
            let body = match tab {
                Tab::Mine => nav::elements::in_scroll(LIST_SCROLL_ID, || {
                    mine_panel(state, list_w, has_community && !blocked, window)
                }),
                Tab::Community if blocked => hidden_notice(window),
                Tab::Community => community_panel(state, list_w, window),
            };
            div()
                .flex()
                .flex_col()
                .size_full()
                .min_h_0()
                .gap(px(16.))
                .child(nav::elements::region_probe(REGION_ID))
                .child(body)
                .map(|d| {
                    let _ = &scroll;
                    d
                })
                .into_any_element()
        })
    })
}

/// The modal's scroll box.
fn scroll_box(scroll: &ScrollHandle, order: f64, children: Vec<AnyElement>) -> AnyElement {
    Group::vertical(LIST_REGION_ID)
        .navigation_order(order)
        .scope(|| {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(nav::elements::scroll_probe(LIST_SCROLL_ID, scroll))
                .child(nav::elements::region_probe(LIST_REGION_ID))
                .child(
                    div()
                        .id(LIST_SCROLL_ID)
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .gap(px(24.))
                        .pt(px(8.))
                        .px(px(8.))
                        .pb(px(24.))
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .children(children),
                )
                .into_any_element()
        })
}

/// Columns at least `min` wide filling `width`, `gap` apart: the count
/// and the columns' width.
fn columns(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let n = (((width + gap) / (min + gap)).floor() as usize).max(1);
    (n, (width - gap * (n as f32 - 1.)) / n as f32)
}

/// A grid of cards.
fn card_grid(
    region: String,
    items: &[&Screenshot],
    ids: Vec<String>,
    list: Vec<Screenshot>,
    (n, w): (usize, f32),
    (row_gap, col_gap): (f32, f32),
    mine: bool,
    paging: Option<screenshots::lightbox::Paging>,
    window: &mut Window,
) -> AnyElement {
    Group::grid(region.clone()).scope(|| {
        let mut rows = Vec::new();
        for (r, chunk) in items.chunks(n).enumerate() {
            let mut row = div().flex().gap(px(col_gap));
            for (c, s) in chunk.iter().enumerate() {
                let index = r * n + c;
                let list = list.clone();
                let card = Card {
                    screenshot: s,
                    focus_id: ids[index].clone(),
                    show_owner_details: mine,
                    show_author: !mine,
                    overrides: FocusOverrides::new(),
                    on_activate: Handler::new(move |_, cx| match paging {
                        Some(paging) => {
                            screenshots::lightbox::open_paged(list.clone(), index, paging, cx)
                        }
                        None => screenshots::lightbox::open(list.clone(), index, cx),
                    }),
                    width: Some(w),
                    meta: if mine {
                        screenshots::MetaPlacement::None
                    } else {
                        screenshots::MetaPlacement::Overlay
                    },
                    // a card's like toggles it
                    likeable: true,
                    on_like: Some(screenshots::like(s)),
                }
                .render(window);
                row = row.child(div().flex_none().w(px(w)).child(card));
            }
            rows.push(row);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(row_gap))
            .child(nav::elements::region_probe(&region))
            .children(rows)
            .into_any_element()
    })
}

/// One capture day of My Screenshots: upload cards (no meta) and local
/// tiles (card look), ids `mine-<id>` / `mine-local:<clientId>`. Each
/// opens the lightbox on the tab's entries at its own place.
fn mine_grid(
    region: String,
    items: &[super::my_screenshots::Entry],
    viewer: &super::my_screenshots::ViewerSlot,
    (n, w): (usize, f32),
    window: &mut Window,
) -> AnyElement {
    use super::my_screenshots::{Entry, TileVariant, local_tile};
    Group::grid(region.clone()).scope(|| {
        let mut rows = Vec::new();
        for chunk in items.chunks(n) {
            let mut row = div().flex().gap(px(16.));
            for entry in chunk {
                let card = match entry {
                    Entry::Local(s) => local_tile(
                        s,
                        item_id(&format!("mine-local:{}", s.client_id)),
                        w,
                        TileVariant::Card,
                        FocusOverrides::new(),
                        None,
                        Some(viewer.open(&format!("local:{}", s.client_id))),
                        window,
                    ),
                    Entry::Uploaded(s) => Card {
                        screenshot: s,
                        focus_id: item_id(&format!("mine-{}", s.id)),
                        show_owner_details: true,
                        show_author: false,
                        overrides: FocusOverrides::new(),
                        on_activate: viewer.open(&s.id),
                        width: Some(w),
                        meta: screenshots::MetaPlacement::None,
                        likeable: true,
                        on_like: Some(screenshots::like(s)),
                    }
                    .render(window),
                };
                row = row.child(div().flex_none().w(px(w)).child(card));
            }
            rows.push(row);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(nav::elements::region_probe(&region))
            .children(rows)
            .into_any_element()
    })
}

/// The skeleton grid.
fn skeleton_grid(list_w: f32, window: &mut Window) -> AnyElement {
    let (n, w) = columns(list_w, 260., 16.);
    let mut rows = Vec::new();
    for chunk in (0..SKELETON_COUNT).collect::<Vec<_>>().chunks(n) {
        rows.push(div().flex().gap(px(16.)).children(chunk.iter().map(|_| {
            skeleton::skeleton(1500., window)
                .flex_none()
                .w(px(w))
                .h(px(w * 9. / 16.))
                .rounded(px(12.))
        })));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(24.))
        .children(rows)
        .into_any_element()
}

/// The modal's message.
fn message(glyph: Option<&'static str>, text: SharedString, extra: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .py(px(40.))
        .text_color(theme::text_secondary())
        .children(glyph.map(|g| icon(g, 28., theme::text_secondary())))
        .child(
            div()
                .text_size(px(15.))
                .line_height(theme::normal_line_height(15.))
                .child(text),
        )
        .children(extra)
        .into_any_element()
}

fn small_button(
    id: &'static str,
    label: SharedString,
    glyph: Option<&'static str>,
    on_click: Handler,
    window: &mut Window,
) -> AnyElement {
    let mut button = Button::new(id, label)
        .variant(Variant::Secondary)
        .size(Size::Small)
        .on_click(on_click);
    if let Some(glyph) = glyph {
        button = button.icon(glyph, 18.);
    }
    button.render(window)
}

/// The Load more button.
fn load_more(id: &'static str, feed: &Feed, tab: Tab, window: &mut Window) -> AnyElement {
    let label = tr(if feed.failed_page {
        "big_picture.screenshots_retry"
    } else {
        "big_picture.screenshots_load_more"
    });
    let button = Button::new(id, label)
        .variant(Variant::Secondary)
        .size(Size::Small)
        .loading(feed.loading_more)
        // the next page: the spoiler paging resumes (a pause after five
        // hidden pages), then the next page
        .on_click(Handler::new(move |_, cx| {
            if tab == Tab::Community {
                with_modal(cx, |m| m.paging = m.paging.resume());
            }
            fetch(tab, true, cx)
        }))
        .render(window);
    div()
        .flex()
        .justify_center()
        .child(button)
        .into_any_element()
}

/// The My Screenshots tab.
fn mine_panel(
    state: &ScreenshotsModal,
    list_w: f32,
    can_browse: bool,
    window: &mut Window,
) -> AnyElement {
    let feed = &state.mine;
    let mut children = Vec::new();
    // the status: the uploads failing beside a read local list is
    // partial (the notice and Retry over what there is)
    use hydra_core::screenshots::mine::Status;
    let published_enabled = crate::app::user_details().is_some();
    let status = hydra_core::screenshots::mine::status(
        state.local.is_some(),
        false,
        published_enabled,
        feed.loaded || feed.failed_initial,
        feed.failed_initial,
    );
    let partial = status == Status::Partial;
    let partial_notice = |window: &mut Window| {
        // the partial notice (navigation order -1)
        let mut retry = Button::new(MINE_RETRY_ID, tr("big_picture.screenshots_retry"))
            .variant(Variant::Secondary)
            .size(Size::Small)
            .icon("arrow-clockwise", 18.)
            .on_click(Handler::new(|_, cx| fetch(Tab::Mine, false, cx)));
        retry.navigation_order = Some(-1.);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(theme::spacing(2.)))
            .text_color(theme::text_secondary())
            .text_center()
            .child(tr("screenshots.published_screenshots_load_failed"))
            .child(retry.render(window))
            .into_any_element()
    };
    // the notice leads the list (alone when there is nothing local)
    if partial {
        children.push(partial_notice(window));
        if state.local.as_ref().is_none_or(Vec::is_empty) {
            return scroll_box(&state.scroll, 0., children);
        }
    }
    if feed.failed_initial && !partial {
        let retry = small_button(
            MINE_RETRY_ID,
            tr("big_picture.screenshots_retry"),
            Some("arrow-clockwise"),
            Handler::new(|_, cx| fetch(Tab::Mine, false, cx)),
            window,
        );
        children.push(message(
            None,
            tr("screenshots.published_screenshots_load_failed"),
            vec![retry],
        ));
    } else if status == Status::Loading {
        children.push(skeleton_grid(list_w, window));
    } else if feed.items.is_empty() && state.local.as_ref().is_none_or(Vec::is_empty) {
        let hint = div()
            .max_w(px(520.))
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .text_center()
            .grayscale_text()
            .line_height(px(19.6))
            .opacity(0.85)
            .child(hotkey_hint())
            .into_any_element();
        let action = if can_browse {
            small_button(
                BROWSE_COMMUNITY_ID,
                tr("big_picture.screenshots_browse_community"),
                Some("users-three"),
                Handler::new(|window, cx| select_tab(Tab::Community, window, cx)),
                window,
            )
        } else {
            small_button(
                CLOSE_ID,
                tr("big_picture.screenshots_close"),
                Some("x"),
                Handler::new(|_, cx| close(cx)),
                window,
            )
        };
        children.push(message(
            Some("image"),
            tr("big_picture.screenshots_empty_filtered"),
            vec![hint, action],
        ));
    } else {
        // the entries: the pending local ones (with more uploads to load,
        // only those as new as the oldest loaded upload) and the uploads,
        // newest first (a local one first on a tie), grouped by capture day
        let local = hydra_core::screenshots::mine::within_loaded_uploads(
            state.local.clone().unwrap_or_default(),
            feed.items.last().map(|s| s.captured_at),
            feed.has_more(),
        );
        let entries = super::my_screenshots::merged(&local, &feed.items);
        let times: Vec<i64> = entries.iter().map(|e| e.captured_at()).collect();
        let groups = hydra_core::screenshots::feed::group_by_capture_day(&times);
        let viewer = mine_viewer(state);
        let grid_columns = columns(list_w, 260., 16.);
        for (index, (day, indices)) in groups.iter().enumerate() {
            let items: Vec<super::my_screenshots::Entry> =
                indices.iter().map(|i| entries[*i]).collect();
            // each card opens the lightbox on the whole list
            let grid = mine_grid(
                format!("{MINE_GRID_REGION_ID}:{day}"),
                &items,
                &viewer,
                grid_columns,
                window,
            );
            children.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(index > 0, |d| d.mt(px(16.)))
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(theme::normal_line_height(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(crate::screenshot_ui::modal::day_label(*day)),
                    )
                    .child(grid)
                    .into_any_element(),
            );
        }
        if feed.has_more() {
            children.push(load_more(MINE_LOAD_MORE_ID, feed, Tab::Mine, window));
        }
    }
    scroll_box(&state.scroll, 0., children)
}

/// The notice shown when the user hides community screenshots.
fn hidden_notice(window: &mut Window) -> AnyElement {
    let settings = small_button(
        COMMUNITY_SETTINGS_ID,
        tr("big_picture.screenshots_go_to_settings"),
        Some("gear"),
        Handler::new(|_, cx| {
            close(cx);
            crate::big_picture::navigate(
                "/settings?tab=screenshots&section=hide-community-screenshots",
                cx,
            );
        }),
        window,
    );
    let proceed = small_button(
        COMMUNITY_PROCEED_ID,
        tr("big_picture.screenshots_proceed_anyway"),
        Some("users-three"),
        Handler::new(|_, cx| {
            with_modal(cx, |modal| modal.proceeded = true);
            fetch(Tab::Community, false, cx);
        }),
        window,
    );
    let actions = Group::horizontal("game-screenshots-modal-community-actions")
        .generated()
        .scope(|| {
            div()
                .flex()
                .gap(px(12.))
                .child(settings)
                .child(proceed)
                .into_any_element()
        });
    message(
        Some("eye-slash"),
        tr("big_picture.screenshots_community_hidden"),
        vec![actions],
    )
}

/// The community feed's spoiler paging: with spoilers hidden, pages that
/// show nothing new load on their own (at most five in a row).
fn spoiler_paging(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let load = root.update(cx, |root, _| {
        let modal = &mut root.pages.game.shots_modal;
        let hide = modal.hide_spoilers;
        let feed = &modal.community;
        let loaded = feed.items.len();
        let visible = feed
            .items
            .iter()
            .filter(|s| !(hide && s.is_spoiler))
            .count();
        let can_load_more = feed.has_more() && !feed.loading_more && !feed.failed_page;
        modal.paging = modal.paging.track(loaded, visible);
        modal.paging.should_auto_load(hide, can_load_more)
    });
    if load {
        fetch(Tab::Community, true, cx);
    }
}

/// The Community tab.
fn community_panel(state: &ScreenshotsModal, list_w: f32, window: &mut Window) -> AnyElement {
    let toolbar = Group::horizontal(TOOLBAR_REGION_ID)
        .navigation_order(0.)
        .scope(|| {
            let spoilers = Checkbox::new(SPOILERS_ID, state.hide_spoilers)
                .label(tr("big_picture.screenshots_hide_spoilers"))
                .on_change(|checked, _, cx| {
                    with_modal(cx, |m| m.hide_spoilers = checked);
                    spoiler_paging(cx);
                })
                .render();
            let sort = SegmentedControl::new(
                SORT_ID,
                state.sort,
                vec![
                    ("recent".into(), tr("big_picture.screenshots_sort_recent")),
                    ("top".into(), tr("big_picture.screenshots_sort_top")),
                ],
                |value, _, cx| {
                    let sort = if value == "top" { "top" } else { "recent" };
                    // the sort is stored
                    crate::app::storage_set(SORT_STORAGE_KEY, sort);
                    with_modal(cx, |m| {
                        m.sort = sort;
                        m.community = Feed {
                            generation: m.community.generation,
                            ..Feed::default()
                        };
                    });
                    fetch(Tab::Community, false, cx);
                },
            )
            // no visible label; the options' icons, as wide as their content
            .option_icons(vec![
                Some(("clock-counter-clockwise-bold", 16.)),
                Some(("fire-bold", 16.)),
            ])
            .content_width(true)
            .render();
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(nav::elements::region_probe(TOOLBAR_REGION_ID))
                .child(spoilers)
                // the sort: not shrinking, at the right
                .child(div().flex_none().ml_auto().child(sort))
                .into_any_element()
        });
    let list = nav::elements::in_scroll(LIST_SCROLL_ID, || community_list(state, list_w, window));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(px(16.))
        .child(toolbar)
        .child(list)
        .into_any_element()
}

fn community_list(state: &ScreenshotsModal, list_w: f32, window: &mut Window) -> AnyElement {
    let feed = &state.community;
    let hide = state.hide_spoilers;
    let visible: Vec<&Screenshot> = feed
        .items
        .iter()
        .filter(|s| !(hide && s.is_spoiler))
        .collect();
    let mut children = Vec::new();
    if !visible.is_empty() {
        let ids = visible.iter().map(|s| item_id(&s.id)).collect();
        let list = visible.iter().map(|s| (*s).clone()).collect();
        children.push(card_grid(
            GRID_REGION_ID.to_string(),
            &visible,
            ids,
            list,
            columns(list_w, 360., 16.),
            (16., 16.),
            false,
            Some(community_paging(feed)),
            window,
        ));
    } else if !feed.loaded {
        children.push(skeleton_grid(list_w, window));
    } else if feed.failed_initial {
        let retry = small_button(
            RETRY_ID,
            tr("big_picture.screenshots_retry"),
            Some("arrow-clockwise"),
            Handler::new(|_, cx| fetch(Tab::Community, false, cx)),
            window,
        );
        children.push(message(
            None,
            tr("big_picture.screenshots_load_failed"),
            vec![retry],
        ));
    } else {
        children.push(message(
            Some("image"),
            tr(if feed.items.is_empty() {
                "big_picture.screenshots_empty_other"
            } else {
                "big_picture.screenshots_all_spoilers"
            }),
            Vec::new(),
        ));
    }
    if feed.has_more() && !feed.items.is_empty() {
        children.push(load_more(LOAD_MORE_ID, feed, Tab::Community, window));
    }
    scroll_box(&state.scroll, 1., children)
}

#[allow(dead_code)]
fn _overrides(_: FocusDirection, _: FocusOverrideTarget) {}

/// The hotkey hint.
fn hotkey_hint() -> SharedString {
    let prefs = crate::app::preferences();
    let hotkey = hydra_core::screenshots::preferences::format_hotkey(
        &hydra_core::screenshots::preferences::normalize_hotkey(prefs.get("screenshotHotkey")),
    );
    crate::app::tr_with(
        "big_picture.screenshots_empty_own_hint",
        &[("hotkey", hotkey.into())],
    )
}
