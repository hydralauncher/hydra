//! The sidebar: profile, menu, the filter field and the virtualized game
//! list (42px rows, overscan 5) with lazily loaded 20px icons.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use futures::StreamExt;
use gpui::{
    App, Bounds, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Pixels, Render, ScrollWheelEvent, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, canvas, div, img, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, StringStorage, TextChanged, text_input};
use hydra_core::library::{self, Presentation};
use hydra_media::images::Loader;

#[path = "sidebar_favorite.rs"]
mod favorite_motion;
#[path = "sidebar_filter.rs"]
mod filter_menu;

use crate::assets::icon;
use crate::components::download_icon::DownloadIcon;
use crate::components::focus::{FocusNext, FocusPrevious};
use crate::components::menu_surface::{self, Row};
use crate::custom_theme::{apply, slot};
use crate::data::{self, Shared, SidebarFilters, SidebarRow};
use crate::images::{ImageCache, Recipe};
use crate::nav::{GameRoute, NavEvent, RouteName};
use crate::scroll::SmoothScroll;
use crate::shell::{self, TITLE_BAR_HEIGHT};
use crate::theme::{self, black, ease, hex, white};

const ROW_PITCH: f32 = 42.0;
/// The profile dropdown's items at most (See profile, Notifications, Friends,
/// Need help for subscribers, Sign out).
const MENU_ITEMS: usize = 5;
const ROW_HEIGHT: f32 = 36.0;
const LABEL_LINE_HEIGHT: f32 = 1.35;
const LABEL_VERTICAL_OFFSET: f32 = 1.;
const PROFILE_NAME_LINE_HEIGHT: f32 = 20.;
const OVERSCAN: usize = 5;
/// The list's top inside the sidebar: 8 + profile 67 + menu 244 + 16 + search 40 + 16.
const LIST_TOP: f32 = 391.0;
/// The white wash over the selected row (and a lit row, at its light).
const ROW_WASH: f32 = 0.1;
/// The gliding row's shadow, at full lift: drawn from this lift up, this
/// far down (px), this dark and this soft (px).
const LIFT_SHADOW_FROM: f32 = 0.01;
const LIFT_SHADOW_Y: f32 = 4.0;
const LIFT_SHADOW_ALPHA: f32 = 0.55;
const LIFT_SHADOW_BLUR: f32 = 14.0;
/// An 8-bit color channel: its mask and its full value.
const CHANNEL_MASK: u32 = 0xff;
const CHANNEL_MAX: f32 = 255.0;
/// One channel's value set in all three (a grey).
const GREY_CHANNELS: u32 = 0x01_01_01;

/// `white(alpha)` laid over a grey `background`, as one opaque color.
fn opaque_wash(background: u32, alpha: f32) -> gpui::Rgba {
    let grey = (background & CHANNEL_MASK) as f32;
    let value = (grey + (CHANNEL_MAX - grey) * alpha).round() as u32;
    hex(value * GREY_CHANNELS)
}

pub struct Sidebar {
    shared: Rc<Shared>,
    filters: SidebarFilters,
    loading: bool,
    /// the library as the shell gave it, and in the sidebar's order
    groups: Vec<Presentation>,
    ordered: Vec<Presentation>,
    keys: Vec<String>,
    /// sidebar-filter-menu: opened at, and the trigger's bounds
    filter_menu: Option<Instant>,
    /// The filter menu's open and its fade out after a close.
    filter_motion: menu_surface::Motion,
    filter_anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// the filter menu's keyboard and focus
    filter_nav: filter_menu::FilterNav,
    /// the game list skeleton's shimmer clock
    skeleton_started: Instant,
    /// dragging the edge (stored when the drag ends)
    resizing: bool,
    /// Any filter applies (the "no results" line's condition).
    has_filter: bool,
    rows: Vec<SidebarRow>,
    /// A favorite moving to its place (sidebar_favorite.rs).
    favorite_motion: favorite_motion::FavoriteMotion,
    filter: Entity<EditableTextState>,
    filter_text: String,
    scroll: SmoothScroll,
    /// The game list's draggable scrollbar thumb.
    thumb: crate::components::scroll_area::Thumb,
    list_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    icons: ImageCache,
    avatar: ImageCache,
    user: Option<data::User>,
    selected: Option<SharedString>,
    /// The game the last single click landed on: a double click counts only
    /// when both clicks hit the same row (GPUI counts clicks by time and
    /// distance, so two quick clicks on neighbouring rows read as one).
    last_click: Option<SharedString>,
    shadow: theme::Tween,
    /// The GLOBAL_LEADERBOARDS feature from the cached flags (no /features
    /// call).
    leaderboards: bool,
    on_library: bool,
    /// The shell's current page (the active menu entry).
    route: RouteName,
    /// The Downloads entry's icon.
    download_icon: DownloadIcon,
    /// .sidebar-profile__dropdown
    menu_open: bool,
    menu_alive: bool,
    menu_t: theme::Tween,
    chevron: theme::Tween,
    profile_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The profile button's focus, and the dropdown items': Tab walks from
    /// the button into the open dropdown and on to the rest of the sidebar
    /// (the items paint in a window layer, last in GPUI's tab order, so they
    /// aren't tab stops; `menu_tab` moves between them).
    profile_focus: gpui::FocusHandle,
    menu_focus: [gpui::FocusHandle; MENU_ITEMS],
    /// The items the open dropdown shows (Need help is for subscribers).
    menu_len: usize,
    /// The live download: its game id and formatted progress.
    live: Option<(String, String)>,
    _subs: Vec<Subscription>,
}

/// The live download's game and formatted progress, from the downloads
/// entity.
fn live_download(cx: &App) -> Option<(String, String)> {
    // HYDRA_DEV_SIDEBAR_DOWNLOAD=<game id>=<progress 0..1>: a live download
    // for that row without downloading
    if let Ok(dev) = std::env::var("HYDRA_DEV_SIDEBAR_DOWNLOAD")
        && let Some((id, progress)) = dev.rsplit_once('=')
        && let Ok(progress) = progress.parse::<f64>()
    {
        return Some((
            id.to_string(),
            crate::pages::downloads::format_progress(progress, 2),
        ));
    }
    let state = crate::services::downloads::state(cx)?;
    let packet = state.read(cx).last_packet.as_ref()?;
    Some((
        packet.game_id.clone(),
        crate::pages::downloads::format_progress(packet.progress, 2),
    ))
}

impl Sidebar {
    pub fn new(
        shared: Rc<Shared>,
        loader: Loader,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filters = SidebarFilters::stored(&shared.db);
        let filter = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
        // a tab stop
        let filter_focus = gpui::Focusable::focus_handle(filter.read(cx), cx);
        crate::components::focus::register_field(filter.entity_id(), filter_focus);
        let indicator = crate::services::download_indicator::entity(cx);
        let target = indicator
            .as_ref()
            .map(|i| i.read(cx).target.clone())
            .unwrap_or_default();
        let mut subs =
            vec![
                cx.subscribe(&filter, |this: &mut Self, state, _: &TextChanged, cx| {
                    this.filter_text = state.read(cx).as_str().to_string();
                    crate::services::analytics::searched("sidebar_search", &this.filter_text);
                    this.refilter(cx);
                }),
            ];

        if let Some(indicator) = indicator {
            subs.push(cx.observe(&indicator, |_, _, cx| cx.notify()));
        }
        // the profile row follows the session (name, avatar, running game, unread)
        subs.push(cx.observe(&crate::app::session(cx), |_, _, cx| cx.notify()));
        if let Some(decky) = crate::services::decky::entity(cx) {
            subs.push(cx.observe(&decky, |_, _, cx| cx.notify()));
        }
        // the downloading row's title follows the progress packets
        if let Some(downloads) = crate::services::downloads::state(cx) {
            subs.push(cx.observe(&downloads, |this: &mut Self, _, cx| {
                let live = live_download(cx);
                if live != this.live {
                    this.live = live;
                    cx.notify();
                }
            }));
        }

        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let (atx, mut arx) = futures::channel::mpsc::unbounded();
        cx.spawn(async move |this, cx| {
            while let Some(done) = rx.next().await {
                if this
                    .update(cx, |s: &mut Sidebar, cx| {
                        if s.icons.finish(done) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Some(done) = arx.next().await {
                let _ = this.update(cx, |s: &mut Sidebar, cx| {
                    if s.avatar.finish(done) {
                        cx.notify();
                    }
                });
            }
        })
        .detach();

        let user = data::cached_user(&shared.db);
        let mut avatar = ImageCache::new(loader.clone(), atx);
        if let Some(url) = user.as_ref().and_then(|u| u.avatar_url.clone()) {
            let px = (35.0 * window.scale_factor()).ceil() as u32;
            avatar.set_wanted(HashSet::from([url.clone()]));
            avatar.request(&url, Recipe::Square { px }, px);
        }
        let leaderboards = data::local_storage(&shared.db, "features")
            .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
            .is_some_and(|f| f.iter().any(|n| n == "GLOBAL_LEADERBOARDS"));
        Sidebar {
            shared,
            filters,
            loading: true,
            skeleton_started: Instant::now(),
            groups: Vec::new(),
            ordered: Vec::new(),
            filter_menu: None,
            filter_motion: menu_surface::Motion::closed(),
            filter_anchor: Rc::new(Cell::new(None)),
            filter_nav: filter_menu::FilterNav::new(cx),
            resizing: false,
            has_filter: false,
            keys: Vec::new(),
            rows: Vec::new(),
            favorite_motion: Default::default(),
            filter,
            filter_text: String::new(),
            scroll: SmoothScroll::default(),
            thumb: Default::default(),
            list_bounds: Rc::new(Cell::new(None)),
            icons: ImageCache::new(loader, tx).with_failed_retry(),
            avatar,
            user,
            selected: None,
            last_click: None,
            shadow: theme::Tween::new(0.0, 200.0, ease),
            leaderboards,
            on_library: true,
            route: RouteName::Library,
            download_icon: DownloadIcon::new(target),
            menu_open: false,
            menu_alive: false,
            menu_t: theme::Tween::new(0.0, 200.0, ease),
            chevron: theme::Tween::new(0.0, 150.0, ease),
            profile_bounds: Rc::new(Cell::new(None)),
            profile_focus: cx.focus_handle().tab_stop(true),
            menu_focus: std::array::from_fn(|_| cx.focus_handle()),
            menu_len: MENU_ITEMS - 1,
            live: live_download(cx),
            _subs: subs,
        }
    }

    pub fn width(&self) -> f32 {
        self.filters.width
    }

    pub fn set_library(
        &mut self,
        groups: &[Presentation],
        list: Option<data::SidebarList>,
        cx: &mut Context<Self>,
    ) {
        self.groups = groups.to_vec();
        self.loading = false;
        let old = std::mem::take(&mut self.rows);
        match list.filter(|list| list.filters.orders_like(&self.filters)) {
            Some(list) => {
                self.ordered = list.ordered;
                self.keys = list.keys;
                let badges = data::SidebarBadges::of(&crate::services::prefs::get());
                if self.filter_text.trim().is_empty()
                    && list.filters.shows_like(&self.filters)
                    && list.badges == badges
                {
                    self.rows = list.rows;
                    self.has_filter = list.has_filter;
                } else {
                    self.refresh_rows();
                }
            }
            None => {
                self.ordered = data::sidebar_order(groups, &self.filters);
                self.keys = data::sidebar_keys(&self.ordered);
                self.refresh_rows();
            }
        }
        let now = Instant::now();
        let view = self.list_view(now);
        self.favorite_motion.diff(&old, &self.rows, view, now);
        cx.notify();
    }

    /// The list's visible span, list px (unbounded before its first layout).
    fn list_view(&self, now: Instant) -> std::ops::Range<f32> {
        let top = self.scroll.offset(now);
        match self.list_bounds.get() {
            Some(bounds) => top..top + f32::from(bounds.size.height),
            None => f32::NEG_INFINITY..f32::INFINITY,
        }
    }

    /// The filter changed: the rows are rebuilt and shown from the top. A
    /// favorite's motion stops: its places belong to the old rows.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.refresh_rows();
        self.favorite_motion = Default::default();
        self.scroll.set(0.0);
        cx.notify();
    }

    fn refresh_rows(&mut self) {
        let visible =
            data::sidebar_visible(&self.ordered, &self.keys, &self.filter_text, &self.filters);
        self.has_filter = data::sidebar_has_filter(&self.ordered, &self.filter_text, &self.filters);
        let badges = data::SidebarBadges::of(&crate::services::prefs::get());
        self.rows = visible
            .into_iter()
            .map(|i| data::sidebar_row(&self.ordered[i], badges))
            .collect();
    }

    fn list_height(&self, window: &Window) -> f32 {
        self.list_bounds
            .get()
            .map(|b| f32::from(b.size.height))
            .unwrap_or_else(|| {
                f32::from(window.viewport_size().height) - TITLE_BAR_HEIGHT - LIST_TOP
            })
    }

    fn max_scroll(&self, window: &Window) -> f32 {
        let content = self.rows.len() as f32 * ROW_PITCH + 16.0;
        (content - self.list_height(window) + 6.0).max(0.0)
    }

    fn on_wheel(&mut self, event: &ScrollWheelEvent, window: &mut Window, cx: &mut Context<Self>) {
        let max = self.max_scroll(window);
        if self.scroll.wheel(event, max, Instant::now()) {
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// The row at `index`, moved and lit by `fx` (a favorite's motion).
    fn row(
        &self,
        index: usize,
        row: &SidebarRow,
        width: f32,
        offset: f32,
        fx: favorite_motion::Fx,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active = self.selected.as_ref() == Some(&row.id);
        let icon_art = row
            .icon_url
            .as_ref()
            .and_then(|url| self.icons.get(url))
            .map(|a| a.image.clone());
        let id = row.id.clone();
        let title = row.title.clone();
        // the title: the live download's progress, else the download state
        let shown_title: SharedString = match (&self.live, row.download_state) {
            (Some((game_id, percentage)), _) if game_id.as_str() == row.id.as_ref() => {
                crate::app::tr_with(
                    "sidebar.downloading",
                    &[
                        ("title", row.title.as_ref().into()),
                        ("percentage", percentage.as_str().into()),
                    ],
                )
            }
            (_, Some(key)) => crate::app::tr_with(key, &[("title", row.title.as_ref().into())]),
            _ => row.title.clone(),
        };
        let route = (row.shop.clone(), row.object_id.clone());
        let group: SharedString = format!("sidebar-row-{}", row.id).into();
        let wash = f32::max(if active { ROW_WASH } else { 0.0 }, ROW_WASH * fx.lit);
        // the lifted row hides the rows it passes: the same wash, opaque
        let base_bg = if fx.lifted {
            opaque_wash(theme::DARK_BACKGROUND, wash)
        } else {
            white(wash)
        };
        let (item_slot, button_slot, label_slot) = if active {
            (
                slot::SIDEBAR_GAME_ACTIVE,
                slot::SIDEBAR_GAME_ACTIVE_BUTTON,
                slot::SIDEBAR_GAME_ACTIVE_LABEL,
            )
        } else {
            (
                slot::SIDEBAR_GAME,
                slot::SIDEBAR_GAME_BUTTON,
                slot::SIDEBAR_GAME_LABEL,
            )
        };
        let icon_box = div()
            .relative()
            .w(px(20.))
            .h(px(20.))
            .flex_none()
            .map(|d| match (&icon_art, row.fallback) {
                (Some(image), _) => d.child(
                    img(image.clone())
                        .size(px(20.))
                        .rounded(px(4.))
                        .map(|i| apply::base(i, slot::SIDEBAR_GAME_ICON)),
                ),
                (None, 1) => d.child(
                    svg()
                        .path(icon("steam-logo"))
                        .size(px(20.))
                        .text_color(hex(theme::MUTED)),
                ),
                (None, 2) => d.child(
                    svg()
                        .path(icon("epic-logo"))
                        .size(px(20.))
                        .text_color(hex(theme::MUTED)),
                ),
                _ => d,
            })
            .when(row.library_badge != 0, |d| {
                // .steam-library-badge--sidebar: 12px at right/bottom -3px
                // (its blur(4px) backdrop isn't drawn).
                let w = if row.badge_both { 20.0 } else { 12.0 };
                // the library badge's tooltip
                let label = crate::app::tr(if row.badge_both {
                    "library.imported_from_steam_and_epic"
                } else if row.library_badge == 2 {
                    "library.imported_from_epic"
                } else {
                    "library.imported_from_steam"
                });
                let owner = format!("sidebar-import-{}", row.id);
                d.child(crate::components::tooltip::attach(
                    div()
                        .id(SharedString::from(owner.clone()))
                        .absolute()
                        .left(px(23.0 - w))
                        .top(px(11.))
                        .w(px(w))
                        .h(px(12.))
                        .rounded(px(6.))
                        .bg(black(0.6))
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(1.), black(0.5)).blur_radius(px(3.)),
                        ])
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(2.))
                        .child(
                            svg()
                                .path(icon(if row.library_badge == 2 {
                                    "epic-logo"
                                } else {
                                    "bi-steam"
                                }))
                                .size(px(8.))
                                .text_color(hex(0xffffff)),
                        )
                        .when(row.badge_both, |d| {
                            d.child(
                                div()
                                    .text_size(px(theme::TINY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(0xffffff))
                                    .child("+"),
                            )
                        }),
                    owner,
                    label,
                    crate::components::tooltip::Place::Top,
                ))
            });
        div()
            .id(("sidebar-row", index))
            .group(group.clone())
            .absolute()
            .left_0()
            .top(px(index as f32 * ROW_PITCH - offset + fx.dy))
            .w(px(width))
            .h(px(ROW_HEIGHT))
            .rounded(px(4.))
            .bg(base_bg)
            // the gliding row's shadow over the rows it passes
            .when(fx.lift > LIFT_SHADOW_FROM, |d| {
                d.shadow(vec![
                    gpui::BoxShadow::new(
                        px(0.),
                        px(LIFT_SHADOW_Y * fx.lift),
                        black(LIFT_SHADOW_ALPHA * fx.lift),
                    )
                    .blur_radius(px(LIFT_SHADOW_BLUR * fx.lift)),
                ])
            })
            .map(|d| apply::surface(d, item_slot, 4.))
            .map(|d| apply::surface(d, button_slot, 4.))
            // rows sit at fixed offsets: padding and gap only
            .map(|d| apply::boxed(d, item_slot, apply::BoxProps::INNER))
            .map(|d| apply::boxed(d, button_slot, apply::BoxProps::INNER))
            // a muted game's row (icon and all) dims to .5, back to full
            // under the pointer (0.1s)
            .opacity(if row.muted {
                theme::DISABLED_OPACITY
            } else {
                1.0
            })
            // a moving row is drawn as each frame says
            .when(!fx.active, |d| {
                d.transitions(|t| {
                    crate::custom_theme::apply::eased(
                        crate::custom_theme::apply::eased(
                            {
                                t.bg(millis(100).with_easing(ease))
                                    .opacity(millis(100).with_easing(ease))
                            },
                            item_slot,
                        ),
                        button_slot,
                    )
                })
                .hover(move |s| {
                    apply::hover(
                        apply::hover(s.bg(white(0.15)).opacity(1.0), item_slot),
                        button_slot,
                    )
                })
            })
            .cursor_pointer()
            // a <button>: Tab, Enter / Space, the ring
            .map(crate::components::focus::keyboard_button)
            .flex()
            .items_center()
            .px(px(8.))
            .gap(px(8.))
            // the game context menu
            .on_mouse_down(gpui::MouseButton::Right, {
                let id = id.clone();
                cx.listener(move |this, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(group) = this.ordered.iter().find(|g| g.game.id() == id.as_ref()) {
                        crate::services::game_menu::show(
                            std::rc::Rc::new(group.clone()),
                            f32::from(ev.position.x),
                            f32::from(ev.position.y),
                            None,
                            cx,
                        );
                    }
                })
            })
            // the row's game page: details and hero art ahead of the click
            // (after the pointer rests 120ms; a game fetched in the last 20s
            // isn't fetched again)
            .on_hover({
                let route = route.clone();
                move |hovered, _, _| crate::game::prefetch::hovered(&route.0, &route.1, *hovered)
            })
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, _, cx| {
                // a double click: play, or the warning toast
                if ev.click_count() == 2 && this.last_click.as_ref() == Some(&id) {
                    this.last_click = None;
                    this.play_or_warn(&id, cx);
                    return;
                }
                this.last_click = Some(id.clone());
                this.selected = Some(id.clone());
                cx.emit(NavEvent::game(GameRoute {
                    shop: route.0.clone(),
                    object_id: route.1.clone(),
                    title: title.to_string(),
                }));
                cx.notify();
            }))
            .child(icon_box)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .top(px(LABEL_VERTICAL_OFFSET))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(theme::BUTTON_SIZE))
                    .line_height(gpui::relative(LABEL_LINE_HEIGHT))
                    .text_color(hex(theme::MUTED))
                    .map(|d| apply::text(d, label_slot))
                    .child(shown_title),
            )
            .when(!row.badge.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(4.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme::rgba8(34, 197, 94, 0.5))
                        .bg(theme::rgba8(34, 197, 94, 0.15))
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::rgba8(187, 247, 208, 1.0))
                        // span.sidebar__game-badge
                        .map(|d| {
                            let slot = crate::custom_theme::slot::SIDEBAR_GAME_BADGE;
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::text(
                                    crate::custom_theme::apply::surface(d, slot, 6.),
                                    slot,
                                ),
                                slot,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .child(row.badge.clone()),
                )
            })
            .when(row.favorite, |d| {
                d.child(
                    svg()
                        .path(icon("heart-fill-12"))
                        .size(px(12.))
                        .flex_none()
                        .text_color(theme::with_alpha(hex(theme::MUTED), 0.85))
                        .opacity(fx.heart_alpha)
                        .with_transformation(gpui::Transformation::scale(gpui::size(
                            fx.heart_scale,
                            fx.heart_scale,
                        ))),
                )
            })
            .map(|d| apply::over(d, item_slot, 4.))
    }
}

/// .sidebar__menu-item
fn menu_item(
    id: &'static str,
    glyph: gpui::AnyElement,
    label: SharedString,
    active: bool,
    flash: f32,
) -> gpui::Stateful<gpui::Div> {
    // li.sidebar__menu-item {--active} > button.sidebar__menu-item-button > span
    let (item, button, label_slot) = if active {
        (
            slot::SIDEBAR_MENU_ITEM_ACTIVE,
            slot::SIDEBAR_MENU_ITEM_ACTIVE_BUTTON,
            slot::SIDEBAR_MENU_ITEM_ACTIVE_LABEL,
        )
    } else {
        (
            slot::SIDEBAR_MENU_ITEM,
            slot::SIDEBAR_MENU_ITEM_BUTTON,
            slot::SIDEBAR_MENU_ITEM_LABEL,
        )
    };
    div()
        .id(id)
        .relative()
        .h(px(36.))
        .rounded(px(4.))
        .bg(if active { white(0.1) } else { white(0.0) })
        // flex before the theme: its direction, alignment and padding win
        .flex()
        .items_center()
        .px(px(8.))
        .gap(px(8.))
        .map(|d| apply::surface(d, item, 4.))
        .map(|d| apply::surface(d, button, 4.))
        // the button sits inside the li: its `background: transparent`
        // shows the li's (Azzarath's white active row), not nothing
        .map(|d| {
            if apply::clear_background(button) {
                apply::surface(d, item, 4.)
            } else {
                d
            }
        })
        .map(|d| apply::boxed(d, item, apply::BoxProps::ROW))
        .map(|d| apply::boxed(d, button, apply::BoxProps::INNER_HEIGHT))
        .transitions(|t| {
            crate::custom_theme::apply::eased(
                crate::custom_theme::apply::eased(t.bg(millis(100).with_easing(ease)), item),
                button,
            )
        })
        .hover(move |s| apply::hover(apply::hover(s.bg(white(0.15)), item), button))
        .cursor_pointer()
        // .sidebar__menu-item-button: Tab, Enter / Space, the ring
        .map(crate::components::focus::keyboard_button)
        // the Downloads row flashes once when a download lands
        .when(flash > 0.001, |d| {
            d.child(div().absolute().inset_0().rounded(px(4.)).bg(white(flash)))
        })
        .child(glyph)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .top(px(LABEL_VERTICAL_OFFSET))
                .text_size(px(theme::BUTTON_SIZE))
                .line_height(gpui::relative(LABEL_LINE_HEIGHT))
                .text_color(hex(theme::MUTED))
                // the li's and the button's color and font, which the span
                // inherits (all three are this one element)
                .map(|d| apply::text(d, item))
                .map(|d| apply::text(d, button))
                .map(|d| apply::text(d, label_slot))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(label),
        )
        // ::before / ::after over the item (an accent bar on the active one)
        .map(|d| apply::over(d, item, 4.))
}

/// A sidebar menu row's glyph color (its `svg`): the theme's, else muted.
fn menu_icon_color(active: bool) -> gpui::Rgba {
    let (icon, button, item) = if active {
        (
            slot::SIDEBAR_MENU_ITEM_ACTIVE_ICON,
            slot::SIDEBAR_MENU_ITEM_ACTIVE_BUTTON,
            slot::SIDEBAR_MENU_ITEM_ACTIVE,
        )
    } else {
        (
            slot::SIDEBAR_MENU_ITEM_ICON,
            slot::SIDEBAR_MENU_ITEM_BUTTON,
            slot::SIDEBAR_MENU_ITEM,
        )
    };
    // the svg's own color, else the color it inherits from the button and
    // the li (`.sidebar__menu-item { color }` reaches the glyph)
    apply::icon_color(icon)
        .or_else(|| apply::text_color(button))
        .or_else(|| apply::text_color(item))
        .unwrap_or(hex(theme::MUTED))
}

/// .sidebar__play-button / the filter menu trigger: 16px `<button>`s, tab
/// stops with the ring; `on_key` is their Enter / Space (the pointer acts on
/// press).
fn icon_toggle(
    id: &'static str,
    glyph: &'static str,
    active: bool,
    focus: Option<&gpui::FocusHandle>,
    on_key: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let (base, hover) = if active {
        (hex(0xffffff), white(0.7))
    } else {
        (hex(theme::MUTED), white(0.8))
    };
    // button.sidebar__play-button / button.sidebar__add-button
    let slot = if id == "playable" && active {
        // sidebar__play-button--active (playable only)
        slot::SIDEBAR_PLAY_BUTTON_ACTIVE
    } else if id == "playable" {
        slot::SIDEBAR_PLAY_BUTTON
    } else {
        slot::SIDEBAR_ADD_BUTTON
    };
    let base = apply::text_color(slot).unwrap_or(base);
    // each toggle names itself in a tooltip above it
    let tip = crate::app::tr(if id == "playable" {
        "library.show_installed_only"
    } else {
        "sidebar.filter_sort_tooltip"
    });
    let el = div()
        .id(id)
        .group(id)
        // the filter menu's trigger (it has a focus handle): the press that
        // opens the menu leaves the focus to the menu
        .map(|d| match focus {
            Some(focus) => crate::components::focus::menu_trigger(d.track_focus(focus)),
            None => crate::components::focus::keyboard_button(d),
        })
        .on_click(move |ev, window, cx| {
            if ev.is_keyboard() {
                on_key(window, cx);
            }
        })
        .cursor_pointer()
        .size(px(16.))
        .flex_none()
        .relative()
        .map(|d| apply::surface(d, slot, 4.))
        // the theme's timing (no native transition here)
        .map(|d| apply::transitions(d, slot))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(16.))
                .text_color(base)
                .group_hover(id, move |s| s.text_color(hover)),
        );
    crate::components::tooltip::attach(el, id, tip, crate::components::tooltip::Place::Top)
}

impl gpui::EventEmitter<NavEvent> for Sidebar {}

/// The sidebar's width changed (the handle is dragging).
pub struct SidebarResized(pub f32);

impl gpui::EventEmitter<SidebarResized> for Sidebar {}

/// .sidebar__handle's drag (nothing follows the pointer).
struct ResizeDrag;

impl Render for ResizeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Sidebar {
    /// The shell's route: the game page's row is the active one, and the
    /// Library entry only while on the library.
    pub fn set_active(
        &mut self,
        route: RouteName,
        game: Option<GameRoute>,
        cx: &mut Context<Self>,
    ) {
        self.route = route;
        self.on_library = route == RouteName::Library;
        self.selected = game.and_then(|g| {
            self.rows
                .iter()
                .find(|r| r.shop == g.shop && r.object_id == g.object_id)
                .map(|r| r.id.clone())
        });
        cx.notify();
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // a theme that turns the sidebar into a bar across the window (14
        // store themes) styles its colors only: Hydra keeps its column
        apply::with_native_layout(apply::spans_window(slot::SIDEBAR), || {
            self.render_sidebar(window, cx)
        })
    }
}

impl Sidebar {
    fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let now = Instant::now();
        self.icons.drop_evicted(window);
        // the edge's drag ended: the width is stored (width-committed)
        if self.resizing && !cx.has_active_drag() {
            self.resizing = false;
            crate::app::storage_set("sidebarWidth", &format!("{}", self.filters.width.round()));
        }
        let filter_menu_layer = self.render_filter_menu(self.filter_anchor.get(), window, cx);
        let max = self.max_scroll(window);
        if let Some(dragged) = self.thumb.take_pending() {
            self.scroll.set(dragged.clamp(0.0, max));
        }
        self.scroll.clamp(max);
        let offset = self.scroll.offset(now);
        if self.scroll.animating(now) {
            window.request_animation_frame();
            shell::animating();
        }
        self.shadow.set(if offset > 0.0 { 1.0 } else { 0.0 }, now);
        if self.shadow.running(now) {
            window.request_animation_frame();
            shell::animating();
        }

        // Rows on screen plus overscan, and the rows a favorite's motion
        // carries through view from outside them; their icons load, the rest
        // are dropped.
        let height = self.list_height(window);
        let first = ((offset / ROW_PITCH).floor() as usize).saturating_sub(OVERSCAN);
        let count = (height / ROW_PITCH).ceil() as usize + 2 * OVERSCAN;
        let last = (first + count).min(self.rows.len());
        // a favorite toggled: the rows ease to their new places and the
        // toggled row glides over them (sidebar_favorite.rs)
        self.favorite_motion.frame(now);
        if self.favorite_motion.animating(now) {
            window.request_animation_frame();
            shell::animating();
        }
        let drawn_range = first..last;
        let mut drawn: Vec<usize> = drawn_range.clone().collect();
        // a row from outside that range while it passes through view
        drawn.extend(
            self.favorite_motion
                .moving(now)
                .filter(|&(i, key, y)| {
                    !drawn_range.contains(&i)
                        && y + ROW_HEIGHT > offset
                        && y < offset + height
                        && self
                            .rows
                            .get(i)
                            .is_some_and(|row| favorite_motion::key(row) == key)
                })
                .map(|(i, _, _)| i),
        );
        let scale = window.scale_factor();
        let icon_px = (20.0 * scale).ceil() as u32;
        let wanted: HashSet<String> = drawn
            .iter()
            .filter_map(|&i| self.rows[i].icon_url.clone())
            .collect();
        let mut wanted = wanted;
        if let Some((_, url)) = crate::app::session(cx).read(cx).running_game.as_ref()
            && !url.is_empty()
        {
            wanted.insert(format!("wide:{url}"));
        }
        if let Some(url) = crate::app::session(cx).read(cx).running_disc.as_ref()
            && !url.is_empty()
        {
            wanted.insert(format!("disc:{url}"));
        }
        self.icons.set_wanted(wanted);
        for &i in &drawn {
            if let Some(url) = &self.rows[i].icon_url {
                self.icons
                    .request(url, Recipe::SquareContain { px: icon_px }, icon_px);
            }
        }

        let list_width = f32::from(
            self.list_bounds
                .get()
                .map(|b| b.size.width)
                .unwrap_or(px(self.filters.width - 17.0)),
        );
        // the toggled row last, over the rows it passes
        if let Some(at) = self.favorite_motion.lead(now).and_then(|key| {
            drawn
                .iter()
                .position(|&i| favorite_motion::key(&self.rows[i]) == key)
        }) {
            let lead = drawn.remove(at);
            drawn.push(lead);
        }
        let rows: Vec<_> = drawn
            .into_iter()
            .map(|i| {
                let row = self.rows[i].clone();
                let fx = self.favorite_motion.fx(&row, i, now);
                self.row(i, &row, list_width - 16.0, offset, fx, cx)
            })
            .collect();

        let content_height = self.rows.len() as f32 * ROW_PITCH + 16.0;
        let shadow = self.shadow.value(now);
        let list_bounds = self.list_bounds.clone();
        self.thumb.set_view(cx.entity_id());
        let thumb = self.thumb.clone();
        let scrollbar = (max > 0.0).then(|| {
            crate::components::scroll_area::scrollbar(
                height - 6.0,
                content_height,
                offset,
                max,
                thumb,
            )
        });

        // ---- .sidebar-profile: the session's avatar and name (or Sign in),
        // the running game and the menu's chevron
        let session = crate::app::session(cx).read(cx);
        let signed_in = session.signed_in;
        let profile_name: SharedString = if signed_in {
            crate::app::collapse_spaces(&session.display_name).into()
        } else {
            self.shared.tr("sidebar.sign_in")
        };
        // the startup user's picture (decoded with the window) only while the
        // session still shows that picture: not after a sign-out or a switch
        // to another account
        let avatar = session.avatar.clone().or_else(|| {
            self.user
                .as_ref()
                .and_then(|u| u.avatar_url.as_deref())
                .filter(|url| **url == *session.avatar_url)
                .and_then(|url| self.avatar.get(url))
                .map(|a| a.image.clone())
        });
        let unread_chat = session.unread_chat;
        let running = session
            .running_game
            .clone()
            .filter(|(title, _)| signed_in && !title.is_empty());
        // 24px wide, as tall as its own aspect makes it
        let running_icon = running.as_ref().and_then(|(_, url)| {
            (!url.is_empty() && session.running_disc.is_none())
                .then(|| {
                    let px_ = (24.0 * scale).ceil() as u32;
                    let key = format!("wide:{url}");
                    self.icons.request(&key, Recipe::Width { px: px_ }, px_);
                    self.icons
                        .get(&key)
                        .map(|a| (a.image.clone(), 24.0 / a.aspect.max(0.01)))
                })
                .flatten()
        });
        // a PlayStation / GameCube / Wii classic's spinning
        // disc instead of the icon, its art (32px, cover) once it loaded
        let disc_art = session
            .running_disc
            .clone()
            .filter(|_| running.is_some())
            .map(|url| {
                (!url.is_empty())
                    .then(|| {
                        let px_ = (crate::components::classic_disc::SIZE * scale).ceil() as u32;
                        let key = format!("disc:{url}");
                        self.icons.request(&key, Recipe::Square { px: px_ }, px_);
                        self.icons.get(&key).map(|a| a.image.clone())
                    })
                    .flatten()
            });
        let menu_t = self.menu_t.value(now);
        let chevron_t = self.chevron.value(now);
        if self.menu_t.running(now) || self.chevron.running(now) {
            window.request_animation_frame();
            shell::animating();
        }
        if self.menu_alive && !self.menu_open && !self.menu_t.running(now) {
            self.menu_alive = false;
        }
        let profile_bounds = self.profile_bounds.clone();
        let menu_open = self.menu_open;

        // div.sidebar-profile > button.sidebar-profile__button
        let profile_at_end = apply::order(slot::SIDEBAR_PROFILE).is_some_and(|o| o > 0);
        let profile = div()
            .relative()
            .px(px(16.))
            .pr(px(17.))
            .py(px(8.))
            .map(|d| {
                apply::boxed(
                    apply::surface(d, slot::SIDEBAR_PROFILE, 0.),
                    slot::SIDEBAR_PROFILE,
                    apply::BoxProps::ROW,
                )
            })
            .child(
                div()
                    .id("profile")
                    .relative()
                    .rounded(px(4.))
                    .bg(if menu_open { white(0.15) } else { white(0.0) })
                    // layout before the theme: its padding and alignment win
                    .p(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .map(|d| apply::surface(d, slot::SIDEBAR_PROFILE_BUTTON, 4.))
                    .map(|d| apply::boxed(d, slot::SIDEBAR_PROFILE_BUTTON, apply::BoxProps::INNER))
                    .transitions(|t| {
                        crate::custom_theme::apply::eased(
                            t.bg(millis(100).with_easing(ease)),
                            slot::SIDEBAR_PROFILE_BUTTON,
                        )
                    })
                    .hover(|s| apply::hover(s.bg(white(0.15)), slot::SIDEBAR_PROFILE_BUTTON))
                    .cursor_pointer()
                    // .sidebar-profile__button: Tab, Enter / Space, the ring;
                    // Tab goes on into the open dropdown
                    .track_focus(&self.profile_focus)
                    .map(crate::components::focus::keyboard_button)
                    .on_action(
                        cx.listener(|this: &mut Sidebar, _: &FocusNext, window, cx| {
                            if this.menu_open {
                                this.menu_focus[0].focus(window, cx);
                            } else {
                                cx.propagate();
                            }
                        }),
                    )
                    .on_click(cx.listener(move |this: &mut Sidebar, _, _, cx| {
                        if !crate::app::session(cx).read(cx).signed_in {
                            crate::services::auth::sign_in(cx);
                            return;
                        }
                        this.toggle_menu(!this.menu_open, cx);
                    }))
                    .child(
                        canvas(move |b, _, _| profile_bounds.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        // span.sidebar-profile__avatar: as big as its avatar
                        // (a theme's 100px one too)
                        div()
                            .relative()
                            .flex_none()
                            .flex()
                            .child(
                                div()
                                    .size(px(35.))
                                    .flex_none()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(hex(theme::BACKGROUND))
                                    // div.profile-avatar
                                    .map(|d| {
                                        apply::boxed(
                                            apply::base(d, slot::SIDEBAR_AVATAR),
                                            slot::SIDEBAR_AVATAR,
                                            apply::BoxProps::SIZE,
                                        )
                                    })
                                    .overflow_hidden()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .map(|d| match avatar {
                                        Some(image) => {
                                            d.child(img(image).rounded(px(3.)).size_full())
                                        }
                                        None => d.child(
                                            svg()
                                                .path(icon("person"))
                                                .size(px(21.))
                                                .text_color(hex(theme::MUTED)),
                                        ),
                                    }),
                            )
                            // unread chat: a red dot on the avatar
                            .when(signed_in && unread_chat > 0, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .right(px(-2.))
                                        .top(px(-2.))
                                        .size(px(10.))
                                        .rounded_full()
                                        .bg(hex(theme::ERROR))
                                        .border_2()
                                        .border_color(hex(theme::DARK_BACKGROUND)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            // div.sidebar-profile__button-information
                            .map(|d| apply::base(d, slot::SIDEBAR_PROFILE_INFO))
                            .child(
                                div()
                                    .relative()
                                    .top(px(LABEL_VERTICAL_OFFSET))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::BODY_SIZE))
                                    .line_height(px(PROFILE_NAME_LINE_HEIGHT))
                                    .font_weight(FontWeight::BOLD)
                                    // p.sidebar-profile__button-title has no
                                    // color of its own: the button's
                                    .text_color(
                                        apply::text_color(slot::SIDEBAR_PROFILE_BUTTON)
                                            .unwrap_or(hex(theme::MUTED)),
                                    )
                                    .map(|d| apply::text(d, slot::SIDEBAR_PROFILE_TITLE))
                                    .child(profile_name),
                            )
                            .children(running.as_ref().map(|(title, _)| {
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(11.67))
                                    .text_color(
                                        apply::text_color(slot::SIDEBAR_PROFILE_BUTTON)
                                            .unwrap_or(hex(theme::MUTED)),
                                    )
                                    .map(|d| apply::text(d, slot::SIDEBAR_PROFILE_SUBTITLE))
                                    .child(title.clone())
                            })),
                    )
                    .when(running.is_some(), |d| {
                        d.child(match (disc_art, running_icon) {
                            (Some(art), _) => crate::components::classic_disc::disc(art, window),
                            (None, Some((image, h))) => div()
                                .w(px(24.))
                                .h(px(h))
                                .flex_none()
                                .rounded(px(4.))
                                .overflow_hidden()
                                .child(img(image).rounded(px(4.)).w(px(24.)).h(px(h)))
                                .into_any_element(),
                            (None, None) => svg()
                                .path(icon("steam-logo"))
                                .size(px(24.))
                                .flex_none()
                                .text_color(hex(theme::MUTED))
                                .into_any_element(),
                        })
                    })
                    .when(signed_in, |d| {
                        d.child(
                            svg()
                                .path(icon("chevron-down-12"))
                                .size(px(12.))
                                .flex_none()
                                .text_color(theme::with_alpha(
                                    hex(theme::MUTED),
                                    0.5 + 0.5 * chevron_t,
                                ))
                                .with_transformation(gpui::Transformation::rotate(gpui::radians(
                                    std::f32::consts::PI * chevron_t,
                                ))),
                        )
                    }),
            );
        let profile_menu_layer = (self.menu_alive && signed_in)
            .then(|| self.profile_menu(menu_t, window, cx))
            .flatten();

        let tr = |k: &str| self.shared.tr(k);
        let route = self.route;
        // the row's svg: the theme's `svg` / `.octicon` color for it
        let glyph_el = |glyph: &'static str, page: RouteName| {
            svg()
                .path(icon(glyph))
                .size(px(16.))
                .flex_none()
                .text_color(menu_icon_color(route == page))
                .into_any_element()
        };
        let entry = |id: &'static str,
                     glyph: gpui::AnyElement,
                     label: SharedString,
                     path: &'static str,
                     page: RouteName,
                     flash: f32,
                     cx: &mut Context<Self>| {
            menu_item(id, glyph, label, route == page, flash)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Navigate(path.into()))))
        };
        // the Downloads icon: the indicator's look, its catch and the row flash
        let (shown, landed_at) = crate::services::download_indicator::entity(cx)
            .map(|i| {
                let i = i.read(cx);
                (i.shown(), i.landed_at)
            })
            .unwrap_or((crate::services::download_indicator::IDLE, None));
        self.download_icon.apply(shown, now);
        if self.download_icon.running(now, landed_at) {
            window.request_animation_frame();
            shell::animating();
        }
        let flash = landed_at
            .map(|at| {
                crate::components::download_icon::flash(
                    now.duration_since(at).as_secs_f32() * 1000.0,
                )
            })
            .unwrap_or(0.0);
        let download_glyph = self
            .download_icon
            .element(
                menu_icon_color(route == RouteName::Downloads),
                now,
                landed_at,
            )
            .into_any_element();
        let menu = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pb(px(8.))
            .child(entry(
                "home",
                glyph_el("home", RouteName::Home),
                tr("sidebar.home"),
                "/",
                RouteName::Home,
                0.0,
                cx,
            ))
            .child(entry(
                "catalogue",
                glyph_el("apps", RouteName::Catalogue),
                tr("sidebar.catalogue"),
                "/catalogue",
                RouteName::Catalogue,
                0.0,
                cx,
            ))
            .child(entry(
                "library",
                glyph_el("book", RouteName::Library),
                tr("sidebar.library"),
                "/library",
                RouteName::Library,
                0.0,
                cx,
            ))
            .child(entry(
                "downloads",
                download_glyph,
                tr("sidebar.downloads"),
                "/downloads",
                RouteName::Downloads,
                flash,
                cx,
            ))
            .when(self.leaderboards, |d| {
                d.child(
                    entry(
                        "leaderboards",
                        glyph_el("leaderboards", RouteName::Leaderboards),
                        tr("sidebar.leaderboards"),
                        "/leaderboards",
                        RouteName::Leaderboards,
                        0.0,
                        cx,
                    )
                    // the boards are on their way before the click
                    .on_hover(|hovered, _, cx| {
                        if *hovered {
                            crate::ui_thread::background(|| {
                                crate::pages::leaderboards::prefetch(cx)
                            });
                        }
                    }),
                )
            })
            .child(entry(
                "settings",
                glyph_el("gear", RouteName::Settings),
                tr("sidebar.settings"),
                "/settings",
                RouteName::Settings,
                0.0,
                cx,
            ))
            // the Decky plugin (Linux, with ~/homebrew)
            .children(crate::services::decky::sidebar_item(cx));

        // a theme's narrow rail (`.sidebar { width: 72px }`): the two buttons
        // on a row over the field, as its `.sidebar__search-row` grid does,
        // and a magnifier for the placeholder
        let narrow = apply::themed_width(slot::SIDEBAR, self.filters.width) < 150.;
        let filter_field = div()
            .id("sidebar-filter")
            .when_some(
                crate::components::focus::field_handle(self.filter.entity_id()),
                |d, handle| d.track_focus(&handle),
            )
            .flex_1()
            .min_w_0()
            .when(narrow, |d| d.flex_none().w_full())
            .h(px(40.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::BACKGROUND))
            .map(|d| apply::surface(d, slot::SIDEBAR_SEARCH, 8.))
            .map(|d| apply::boxed(d, slot::SIDEBAR_SEARCH, apply::BoxProps::INNER_HEIGHT))
            // the input's own padding (the input sits inside the field)
            .map(|d| apply::boxed(d, slot::SIDEBAR_SEARCH_INPUT, apply::BoxProps::INNER))
            .transitions(|t| {
                crate::custom_theme::apply::eased(
                    t.border_color(millis(200).with_easing(ease)),
                    slot::SIDEBAR_SEARCH,
                )
            })
            .hover(|s| apply::hover(s.border_color(white(0.5)), slot::SIDEBAR_SEARCH))
            .focus(|s| apply::focus(s.border_color(hex(0xdadbe1)), slot::SIDEBAR_SEARCH))
            .flex()
            .items_center()
            .px(px(8.))
            // div.text-field-container (`display: none` drops the field)
            .when(apply::removed(slot::SIDEBAR_SEARCH_FIELD), |d| d.hidden())
            .when(narrow && !self.has_filter, |d| {
                d.relative().child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icon("search-20"))
                                .size(px(15.))
                                .text_color(menu_icon_color(false)),
                        ),
                )
            })
            .child(
                text_input("sidebar-filter-input")
                    .state(self.filter.downgrade())
                    .placeholder(if narrow {
                        SharedString::default()
                    } else {
                        tr("sidebar.filter")
                    })
                    .placeholder_color(apply::placeholder(
                        slot::SIDEBAR_SEARCH_INPUT,
                        hex(0x757575),
                    ))
                    .map(|i| match apply::selection(slot::SIDEBAR_SEARCH_INPUT) {
                        Some(c) => i.selection_color(c),
                        None => i,
                    })
                    .caret_color(theme::hsla(hex(0xdadbe1)))
                    .caret_w(px(1.))
                    .w_full()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(
                        apply::text_color(slot::SIDEBAR_SEARCH_INPUT).unwrap_or(hex(0xdadbe1)),
                    )
                    .map(|input| {
                        crate::components::input_viewport::input_viewport(input, &self.filter)
                    }),
            )
            .when(!self.filter_text.is_empty(), |d| {
                d.child(
                    div()
                        .id("sidebar-filter-clear")
                        .map(crate::components::focus::keyboard_button)
                        .map(crate::components::focus::keep_focus)
                        .cursor_pointer()
                        .group("sidebar-filter-clear")
                        .ml(px(4.))
                        .size(px(20.))
                        .flex_none()
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(white(0.08)))
                        .child(
                            svg()
                                .path(icon("x-small"))
                                .size(px(12.))
                                .text_color(hex(theme::SUBTLE))
                                .group_hover("sidebar-filter-clear", |s| {
                                    s.text_color(hex(theme::MUTED))
                                }),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.filter.update(cx, |s, cx| s.emplace("", cx));
                            gpui::Focusable::focus_handle(this.filter.read(cx), cx)
                                .focus(window, cx);
                        })),
                )
            });

        let playable = self.filters.playable_only;
        let playable_button = div()
            .when(narrow, |d| d.flex_1().flex().justify_center())
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    crate::services::analytics::pressed("sidebar_playable");
                    this.toggle_playable(cx);
                }),
            )
            .child(icon_toggle(
                "playable",
                if playable {
                    "check-circle-fill"
                } else {
                    "check-circle"
                },
                playable,
                None,
                {
                    let this = cx.entity().downgrade();
                    move |_, cx| {
                        crate::services::analytics::typed("sidebar_playable");
                        let _ = this.update(cx, |this, cx| this.toggle_playable(cx));
                    }
                },
            ));
        let filter_button = {
            let anchor = self.filter_anchor.clone();
            div()
                .when(narrow, |d| d.flex_1().flex().justify_center())
                .when(!narrow, |d| d.pr(px(8.)))
                .relative()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        crate::services::analytics::pressed("sidebar_filters");
                        this.toggle_filter_menu(window, cx);
                    }),
                )
                .child(icon_toggle(
                    "sidebar-filters",
                    "sliders",
                    self.filter_menu.is_some(),
                    Some(&self.filter_nav.trigger),
                    {
                        let this = cx.entity().downgrade();
                        move |window, cx| {
                            crate::services::analytics::typed("sidebar_filters");
                            let _ = this.update(cx, |this, cx| this.toggle_filter_menu(window, cx));
                        }
                    },
                ))
                .child(
                    gpui::canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
        };
        let search_row = if narrow {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .map(|d| apply::surface(d, slot::SIDEBAR_SEARCH_ROW, 10.))
                .map(|d| apply::boxed(d, slot::SIDEBAR_SEARCH_ROW, apply::BoxProps::INNER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(playable_button)
                        .child(filter_button),
                )
                .child(filter_field)
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(filter_field)
                .child(playable_button)
                .child(filter_button)
        };

        let list = div()
            .id("sidebar-list")
            .relative()
            .flex_1()
            .min_h_0()
            // margin-right: -16px (the list runs under the sidebar padding)
            .mr(px(-16.))
            .overflow_hidden()
            // div.sidebar__game-list-scroll
            .map(|d| apply::surface(d, slot::SIDEBAR_GAME_LIST, 0.))
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .child(
                canvas(
                    move |bounds, _, _| list_bounds.set(Some(bounds)),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            // .sidebar__game-skeleton while the library loads
            .when(self.loading, |d| {
                window.request_animation_frame();
                d.child(game_list_skeleton(self.skeleton_started))
            })
            .when(
                !self.loading && self.rows.is_empty() && self.has_filter,
                |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(16.))
                            .w_full()
                            .flex()
                            .justify_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("library.no_results")),
                    )
                },
            )
            .children(rows)
            // .sidebar__game-list--scrolled: inset 0 6px 6px -4px rgba(0,0,0,.5)
            .when(shadow > 0.0, |d| {
                d.child(div().absolute().top_0().left_0().w_full().h(px(6.)).bg(
                    gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(black(0.5 * shadow), 0.0),
                        gpui::linear_color_stop(black(0.0), 1.0),
                    ),
                ))
            })
            .children(scrollbar);

        let (profile_first, profile_last) = if profile_at_end {
            (None, Some(profile))
        } else {
            (Some(profile), None)
        };
        div()
            .id("sidebar")
            .relative()
            .size_full()
            .bg(hex(theme::DARK_BACKGROUND))
            .map(|d| apply::surface(d, slot::SIDEBAR, 0.))
            .map(|d| apply::surface(d, slot::SIDEBAR_CONTAINER, 0.))
            // Shift+Tab onto the profile button with the dropdown open lands
            // on its last item (the items come after the button)
            .on_action(
                cx.listener(|this: &mut Sidebar, _: &FocusPrevious, window, cx| {
                    window.focus_prev(cx);
                    if this.menu_open && this.profile_focus.is_focused(window) {
                        this.menu_focus[this.menu_len - 1].focus(window, cx);
                    }
                }),
            )
            // the whole sidebar dims to .7 while its edge drags (0.2s)
            .opacity(if self.resizing {
                theme::ACTIVE_OPACITY
            } else {
                1.0
            })
            .transitions(|t| t.opacity(millis(200).with_easing(ease)))
            .children(profile_menu_layer)
            .children(filter_menu_layer)
            // .sidebar__handle: 5px at the edge, col-resize; 200..450px
            .on_drag_move(cx.listener(
                |this: &mut Sidebar, ev: &gpui::DragMoveEvent<ResizeDrag>, _, cx| {
                    let width = (f32::from(ev.event.position.x) - f32::from(ev.bounds.origin.x))
                        .clamp(200.0, 450.0);
                    if (width - this.filters.width).abs() >= 0.5 {
                        this.filters.width = width;
                        this.resizing = true;
                        cx.emit(SidebarResized(width));
                        cx.notify();
                    }
                },
            ))
            .flex()
            .flex_col()
            .pt(px(8.))
            // div.sidebar__container's padding (a profile at the foot keeps
            // its margin from the window's edge)
            .map(|d| apply::boxed(d, slot::SIDEBAR_CONTAINER, apply::BoxProps::INNER))
            // a theme's .sidebar::before text (a title over the profile)
            .children(apply::generated(
                slot::SIDEBAR,
                hydra_theme::PseudoElement::Before,
            ))
            .children(profile_first)
            // div.sidebar__content
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .pl(px(16.))
                    .pr(px(17.))
                    .gap(px(16.))
                    .map(|d| {
                        apply::boxed(
                            apply::surface(d, slot::SIDEBAR_CONTENT, 0.),
                            slot::SIDEBAR_CONTENT,
                            apply::BoxProps::INNER,
                        )
                    })
                    .child(menu)
                    .child(search_row)
                    .child(list),
            )
            // a theme's `order` on .sidebar-profile puts it after the content
            .children(profile_last)
            // border-right: solid 1px $border-color (a theme's border instead)
            .when(!apply::has_border(slot::SIDEBAR), |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .w(px(1.))
                        .h_full()
                        .bg(theme::border()),
                )
            })
            // .sidebar__handle comes last in the <aside> (after the container),
            // so last in the sidebar's tab order and on top
            .child(
                div()
                    .id("sidebar-handle")
                    // .sidebar__handle is a <button> (a tab stop that does nothing)
                    .map(crate::components::focus::keyboard_button)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(px(5.))
                    .map(|d| apply::base(d, slot::SIDEBAR_HANDLE))
                    // above the game list's scrollbar (it takes presses in
                    // the capture phase, so the edge beside the list didn't
                    // drag): the handle's 5px block the presses under them;
                    // the wheel still scrolls the list
                    .block_mouse_except_scroll()
                    .cursor(gpui::CursorStyle::ResizeLeftRight)
                    .on_drag(ResizeDrag, |_, _, _, cx| cx.new(|_| ResizeDrag)),
            )
            // a theme's .sidebar animation (an entrance)
            .map(|d| apply::animate(d, slot::SIDEBAR, "theme-anim-sidebar"))
    }
}

/// The scrollbar: 9px, track rgba(0,0,0,.2) on #0d0d0d, thumb
/// rgba(255,255,255,.15), min 32px.
pub fn scrollbar(
    track: f32,
    content: f32,
    viewport: f32,
    offset: f32,
    max: f32,
) -> impl IntoElement {
    let thumb_h = if content <= 0.0 {
        track
    } else {
        (track * viewport / content).max(32.0)
    };
    let y = if max <= 0.0 {
        0.0
    } else {
        (track - thumb_h) * (offset / max).clamp(0.0, 1.0)
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .w(px(9.))
        .h(px(track))
        .bg(hex(theme::DARK_BACKGROUND))
        .child(div().absolute().inset_0().bg(black(0.2)))
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(y))
                .w(px(9.))
                .h(px(thumb_h))
                .rounded(px(24.))
                .bg(white(0.15)),
        )
}

impl Sidebar {
    /// Open or close the profile menu (200ms ease-out in, 150ms ease-in out).
    /// A double click on a game: play it, or the toast that says what is
    /// missing (an executable, or a classic's disc).
    fn play_or_warn(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(game) = self
            .ordered
            .iter()
            .find(|g| g.game.id() == id)
            .map(|g| g.game.clone())
        else {
            return;
        };
        let classics = game.shop() == "launchbox";
        let can_play = game.executable_path().is_some_and(|p| !p.is_empty())
            || (classics
                && game
                    .get("discs")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|d| !d.is_empty()));
        if can_play {
            crate::services::games::play(game.shop(), game.object_id(), cx);
            return;
        }
        let hint = if classics {
            crate::app::tr_with(
                "sidebar.game_has_no_disc_hint",
                &[
                    (
                        "options",
                        crate::app::tr("game_details.options").to_string().into(),
                    ),
                    (
                        "settings",
                        crate::app::tr("sidebar.settings").to_string().into(),
                    ),
                    (
                        "emulation",
                        crate::app::tr("settings.emulation").to_string().into(),
                    ),
                ],
            )
        } else {
            crate::app::tr_with(
                "sidebar.game_has_no_executable_hint",
                &[
                    (
                        "options",
                        crate::app::tr("game_details.options").to_string().into(),
                    ),
                    (
                        "locations",
                        crate::app::tr("game_details.settings_category_locations")
                            .to_string()
                            .into(),
                    ),
                ],
            )
        };
        crate::components::toast::warning(hint, cx);
    }

    /// .sidebar__play-button: show installed games only.
    fn toggle_playable(&mut self, cx: &mut Context<Self>) {
        self.filters.playable_only = !self.filters.playable_only;
        crate::app::storage_set(
            "sidebar-playable-only",
            if self.filters.playable_only {
                "true"
            } else {
                "false"
            },
        );
        self.refilter(cx);
    }

    fn toggle_menu(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.menu_open == open {
            return;
        }
        let now = Instant::now();
        self.menu_open = open;
        if open {
            self.menu_alive = true;
            // Session.prefetch-friends: the Friends window opens on real data
            crate::friends_window::prefetch();
            self.menu_t = theme::Tween::new(
                self.menu_t.value(now),
                menu_surface::OPEN_MS,
                menu_surface::ease_open,
            );
        } else {
            self.menu_t = theme::Tween::new(
                self.menu_t.value(now),
                menu_surface::CLOSE_MS,
                menu_surface::ease_close,
            );
        }
        self.menu_t.set(if open { 1.0 } else { 0.0 }, now);
        self.chevron.set(if open { 1.0 } else { 0.0 }, now);
        cx.notify();
    }

    /// A dropdown item's keyboard side: a `<button>` (Enter / Space press it,
    /// the ring on keyboard focus, a press focuses it) whose Tab / Shift+Tab
    /// walk the items between the profile button and what follows it.
    fn menu_item_keys(
        &self,
        el: gpui::Stateful<gpui::Div>,
        index: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        el.track_focus(&self.menu_focus[index])
            .focus_visible(crate::components::focus::focus_ring)
            .on_action(
                cx.listener(move |this: &mut Sidebar, _: &FocusNext, window, cx| {
                    match this
                        .menu_focus
                        .get(index + 1)
                        .filter(|_| index + 1 < this.menu_len)
                    {
                        Some(next) => next.focus(window, cx),
                        None => {
                            this.profile_focus.focus(window, cx);
                            window.focus_next(cx);
                        }
                    }
                }),
            )
            .on_action(
                cx.listener(move |this: &mut Sidebar, _: &FocusPrevious, window, cx| {
                    match index.checked_sub(1) {
                        Some(previous) => this.menu_focus[previous].focus(window, cx),
                        None => this.profile_focus.focus(window, cx),
                    }
                }),
            )
    }

    /// .sidebar-profile__dropdown: See profile, Notifications, Friends,
    /// Need help (subscribers), Sign out; under the profile button.
    fn profile_menu(
        &mut self,
        t: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let button = self.profile_bounds.get()?;
        let session = crate::app::session(cx).read(cx);
        let (unread, friends, chat, user_id) = (
            session.unread_notifications,
            session.friends_online,
            session.unread_chat,
            session.user_id.clone(),
        );
        let count = |n: u32| -> Option<SharedString> {
            (n > 0).then(|| {
                if n > 99 {
                    "99+".into()
                } else {
                    n.to_string().into()
                }
            })
        };
        // the shared menu rows, the status badges after the label
        let item = |id: &'static str,
                    glyph: &'static str,
                    label: SharedString,
                    danger: bool,
                    badges: [Option<(SharedString, gpui::Rgba)>; 2]| {
            menu_surface::row_in(
                menu_surface::Slots::PROFILE_MENU,
                id,
                Row::new(label).icon(glyph).danger(danger),
            )
            .children(badges.into_iter().flatten().map(|(text, color)| {
                div()
                    .flex_none()
                    .h(px(18.))
                    .min_w(px(18.))
                    .px(px(4.))
                    .rounded(px(9.))
                    .bg(color)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(0xffffff))
                    .child(text)
            }))
        };
        let close = |this: &mut Sidebar, cx: &mut Context<Sidebar>| this.toggle_menu(false, cx);
        let support = crate::services::support::available();
        self.menu_len = if support { MENU_ITEMS } else { MENU_ITEMS - 1 };
        let items = div()
            .flex()
            .flex_col()
            .child(
                item(
                    "menu-profile",
                    "person",
                    self.shared.tr("user_profile.see_profile"),
                    false,
                    [None, None],
                )
                .map(|el| self.menu_item_keys(el, 0, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    close(this, cx);
                    if !user_id.is_empty() {
                        cx.emit(NavEvent::Navigate(format!("/profile/{user_id}")));
                    }
                })),
            )
            .child(
                item(
                    "menu-notifications",
                    "bell",
                    self.shared.tr("sidebar.notifications"),
                    false,
                    [count(unread).map(|c| (c, hex(theme::SUCCESS))), None],
                )
                .map(|el| self.menu_item_keys(el, 1, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    close(this, cx);
                    cx.emit(NavEvent::Navigate("/notifications".into()));
                })),
            )
            .child(
                item(
                    "menu-friends",
                    "people",
                    self.shared.tr("sidebar.friends"),
                    false,
                    [
                        count(friends).map(|c| (c, hex(theme::SUCCESS))),
                        count(chat).map(|c| (c, hex(theme::ERROR))),
                    ],
                )
                .map(|el| self.menu_item_keys(el, 2, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    close(this, cx);
                    crate::friends_window::open(false, cx);
                })),
            )
            // Need help?: the support conversation in the chat window
            // (subscribers)
            .when(support, |d| {
                d.child(
                    item(
                        "menu-support",
                        "comment",
                        self.shared.tr("sidebar.need_help"),
                        false,
                        [None, None],
                    )
                    .map(|el| self.menu_item_keys(el, 3, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        close(this, cx);
                        crate::services::support::open(cx);
                    })),
                )
            })
            .child(menu_surface::separator_in(
                menu_surface::Slots::PROFILE_MENU,
            ))
            .child(
                item(
                    "menu-sign-out",
                    "sign-out",
                    self.shared.tr("user_profile.sign_out"),
                    true,
                    [None, None],
                )
                .map(|el| self.menu_item_keys(el, self.menu_len - 1, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    close(this, cx);
                    this.menu_alive = false;
                    crate::services::auth::confirm_sign_out(cx);
                })),
            );
        let left = f32::from(button.origin.x);
        let top = f32::from(button.origin.y + button.size.height) + menu_surface::GAP;
        // a theme that puts the profile at the sidebar's foot opens the menu
        // upward, at its own width (`bottom: calc(100% + 4px); width: 240px`)
        let upward = apply::order(slot::SIDEBAR_PROFILE).is_some_and(|o| o > 0);
        let width = if upward {
            apply::themed_width(
                slot::PROFILE_MENU,
                (f32::from(button.size.width) + 1.0).max(240.0),
            )
        } else {
            f32::from(button.size.width) + 1.0
        };
        let bottom = f32::from(window.viewport_size().height - button.origin.y) + menu_surface::GAP;
        let closing = !self.menu_open;
        // the shared menu box, growing from the profile button
        let menu = menu_surface::surface_in(
            menu_surface::Slots::PROFILE_MENU,
            "profile-menu",
            t,
            closing,
            menu_surface::Origin::new(0.5, if upward { 1.0 } else { 0.0 }),
        )
        .absolute()
        .left(px(left))
        .map(|d| {
            if upward {
                d.bottom(px(bottom))
            } else {
                d.top(px(top))
            }
        })
        .w(px(width))
        .when(!closing, |d| {
            d.occlude()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        })
        .child(items)
        .when(closing, |d| d.child(menu_surface::fading_cover()));
        // a press outside closes it (Popup)
        let layer = div()
            .id("profile-menu-layer")
            .absolute()
            .inset_0()
            .when(self.menu_open, |d| {
                d.occlude().on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this: &mut Sidebar, _, _, cx| this.toggle_menu(false, cx)),
                )
            })
            .child(menu);
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MENU,
            layer.into_any_element(),
        ))
    }
}

/// The game list's skeleton: 16 rows, a 20x20 icon and a 12px full-width
/// title (radius 4), each 42px tall, clear of the list's 16px right margin.
fn game_list_skeleton(started: Instant) -> gpui::AnyElement {
    use crate::components::skeleton::skeleton;
    div()
        .absolute()
        .top_0()
        .left_0()
        .right(px(16.))
        .flex()
        .flex_col()
        .children((0..16usize).map(|i| {
            div()
                .id(("sidebar-skeleton", i))
                .h(px(42.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(skeleton(Some(20.), 20., 4., started, hex(0x444444)))
                .child(
                    div()
                        .flex_1()
                        .child(skeleton(None, 12., 4., started, hex(0x444444))),
                )
        }))
        .into_any_element()
}
