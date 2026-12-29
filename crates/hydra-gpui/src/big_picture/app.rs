//! The root of the Big Picture window: the app layer, the shell region
//! (sidebar | content), the content region (header over the routed page),
//! and the bridges (history, state, input mode, auto-scroll, audio) that
//! hang off it.
//!
//! The sidebar, the header and the pages are parts of this one view: GPUI
//! builds the whole tree in this render, in tree order, so the focus items
//! register in that order.

use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    Styled, Subscription, Window, div, prelude::*, px,
};
use hydra_bp_nav::history::NavigationType as HistoryNavigationType;
use hydra_bp_nav::input_mode::InputMode;
use hydra_bp_nav::{FocusDirection, FocusOverrides};

use super::layout::{self, header::HeaderState, sidebar::SidebarState};
use super::nav::{self, elements::Group, elements::Layer, layout as ids};
use super::pages;
use super::router::{NavigationType, Route, Router};
use super::theme;
use crate::services::mem_stats;

pub struct BigPicture {
    pub(super) router: Router,
    pub(super) root_focus: FocusHandle,
    pub(super) sidebar: SidebarState,
    pub(super) header: HeaderState,
    pub(super) pages: pages::Pages,
    /// What this render put in portals: built in tree order, drawn over the
    /// app.
    pub(super) portals: Vec<AnyElement>,
    /// The executable's file list over a question (`prompts`).
    pub(super) prompt_explorer: super::modals::file_explorer::FileExplorerModal,
    /// The folder list of the open download dialog.
    pub(super) explorer: super::modals::file_explorer::FileExplorerModal,
    /// Why a compatibility switch can't change.
    pub(super) tool_dialog: super::modals::compat_tool::ToolDialog,
    prompts_dev: bool,
    /// The on-screen keyboard.
    pub(super) keyboard: super::components::virtual_keyboard::VirtualKeyboardState,
    /// The toast host and its store.
    pub(super) toast: super::components::toast::ToastHost,
    /// The pathname whose entry focus hasn't landed yet.
    pending_route_focus: Option<String>,
    /// The location key the history bridge last recorded.
    history_key: Option<String>,
    /// The session was seen signed in (the notification count was fetched
    /// with the account).
    signed_in_seen: bool,
    /// Its window (analytics' screens).
    window: gpui::WindowId,
    _subs: Vec<Subscription>,
}

impl Drop for BigPicture {
    fn drop(&mut self) {
        nav::cursor::release();
    }
}

/// The sidebar leaves the window for the collections' screens.
const SIDEBAR_TRAVEL: f32 = layout::sidebar::COLLAPSED_WIDTH;

impl BigPicture {
    pub fn new(path: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        nav::reset();
        let router = Router::new(path);
        let pathname = router.location().pathname.clone();
        let this = cx.entity().downgrade();
        let root_focus = cx.focus_handle();
        // one entry back, for the back action; Escape in a text field blurs it
        nav::with(|state| {
            state.pathname = pathname.clone();
            state.input.go_back = Some(nav::Handler::new({
                let this = this.clone();
                move |_, cx| {
                    let _ = this.update(cx, |root, cx| root.go(-1, cx));
                }
            }));
            state.input.blur_editable = Some(nav::Handler::new({
                let root_focus = root_focus.clone();
                move |window, cx| window.focus(&root_focus, cx)
            }));
        });
        let mut subs = vec![
            cx.observe_window_activation(window, |_, window, cx| {
                nav::input::window_activation_changed(window);
                mem_stats::rest_while_away(mem_stats::REST_AFTER_LEAVING, cx);
                cx.notify();
            }),
            // the session (avatar, name, notification count) and the
            // preferences redraw the shell
            cx.observe(&crate::app::session(cx), |root, session, cx| {
                // the dropdown's first fetch needs the account: once the
                // session is signed in, fetch the count again
                let signed_in = session.read(cx).signed_in;
                let sync = session.read(cx).unread_notifications;
                if signed_in && !root.signed_in_seen {
                    root.signed_in_seen = true;
                    root.notifications_refresh(cx);
                } else if root.sidebar.notifications.seen_sync != Some(sync) {
                    // the count changed: fetch the list again
                    root.notifications_refresh(cx);
                }
                root.sidebar.notifications.seen_sync = Some(sync);
                cx.notify();
            }),
        ];
        // the download packets (the downloads page's stats, the sidebar's
        // status line)
        if let Some(downloads) = crate::services::downloads::state(cx) {
            subs.push(cx.observe(&downloads, |_, _, cx| cx.notify()));
        }
        if let Some(testing) = crate::notices::testing(cx) {
            subs.push(cx.observe(&testing, |_, _, cx| cx.notify()));
        }
        if let Some(updates) = crate::services::achievements::updates(cx) {
            subs.push(cx.observe(&updates, |root, updates, cx| {
                if let Some((shop, id, list)) = updates.read(cx).last.as_ref()
                    && root.pages.achievements_updated(shop, id, list)
                {
                    cx.notify();
                }
            }));
        }
        let mut root = BigPicture {
            sidebar: SidebarState::new(cx),
            header: HeaderState::new(cx),
            pages: pages::Pages::new(this, window, cx),
            portals: Vec::new(),
            keyboard: Default::default(),
            toast: Default::default(),
            prompt_explorer: super::prompts::new_explorer(),
            explorer: super::modals::file_explorer::new_window_explorer(),
            tool_dialog: Default::default(),
            prompts_dev: false,
            router,
            root_focus,
            pending_route_focus: Some(pathname),
            history_key: None,
            signed_in_seen: false,
            window: window.window_handle().window_id(),
            _subs: subs,
        };
        root.location_changed(cx);
        // the notifications dropdown's first fetch
        root.notifications_refresh(cx);
        root
    }

    pub fn pathname(&self) -> &str {
        &self.router.location().pathname
    }

    pub fn search(&self) -> &str {
        &self.router.location().search
    }

    pub fn route(&self) -> Route {
        self.router.location().route()
    }

    /// The library reloaded.
    pub fn library_changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Opens `path`, as a push or in place of the current entry.
    pub fn navigate(&mut self, path: &str, replace: bool, cx: &mut Context<Self>) {
        self.router.navigate(path, replace);
        self.location_changed(cx);
    }

    pub fn push(&mut self, path: &str, cx: &mut Context<Self>) {
        self.navigate(path, false, cx);
    }

    /// Opens `path`, in place of the current entry when it is the same page.
    pub fn open_page(&mut self, path: &str, cx: &mut Context<Self>) {
        let replace = self.router.shows(path);
        self.navigate(path, replace, cx);
    }

    /// Moves `delta` entries back or forward in the history.
    pub fn go(&mut self, delta: isize, cx: &mut Context<Self>) {
        let from = self.router.index();
        if self.router.go(delta) {
            self.location_changed(cx);
            if self.notifications_went_back(from, cx) {
                // the list has the focus, not the page under it
                self.pending_route_focus = None;
            }
        }
    }

    /// The location changed: the navigation history records it, and a new
    /// pathname waits for its entry focus.
    fn location_changed(&mut self, cx: &mut Context<Self>) {
        let location = self.router.location().clone();
        let navigation_type = match self.router.navigation_type {
            NavigationType::Pop => HistoryNavigationType::Pop,
            NavigationType::Push => HistoryNavigationType::Push,
            NavigationType::Replace => HistoryNavigationType::Replace,
        };
        let pathname_changed = nav::with(|state| {
            let changed = state.pathname != location.pathname;
            state.pathname = location.pathname.clone();
            // the history records each location key once
            if self.history_key.as_deref() != Some(location.key.as_str()) {
                state.history.apply_location(
                    &location.key,
                    &location.pathname,
                    navigation_type,
                    "",
                );
            }
            changed
        });
        self.history_key = Some(location.key.clone());
        crate::services::analytics::show(
            self.window,
            crate::analytics_names::big_picture_route(&location.route()),
            &location.pathname,
        );
        let from_notifications =
            navigation_type == HistoryNavigationType::Push && self.notifications_page_opened();
        if pathname_changed || from_notifications {
            self.pending_route_focus = Some(location.pathname.clone());
        }
        self.pages.location_changed(&location, cx);
        cx.notify();
    }

    pub(super) fn clear_pending_route_focus(&mut self) {
        self.pending_route_focus = None;
    }

    /// The route's entry focus hasn't landed yet (a page's own focus effect
    /// that must come after it waits).
    pub fn route_focus_pending(&self) -> bool {
        self.pending_route_focus.as_deref() == Some(self.pathname())
    }

    /// Once the page's entry region exists, the focus enters it: at the item
    /// the page restores, else from the right (not at the remembered item).
    fn focus_route_entry(&mut self, window: &mut Window) {
        let pathname = self.pathname().to_string();
        if self.pending_route_focus.as_deref() != Some(pathname.as_str()) {
            return;
        }
        let Some(region) = ids::get_big_picture_content_entry_region_id_from_pathname(&pathname)
        else {
            return;
        };
        if !nav::has_region(region) {
            return;
        }
        let restored = self
            .pages
            .restored_focus(&self.route())
            .and_then(|id| nav::set_focus(id, window));
        if restored.is_some()
            || nav::set_focus_region(region, FocusDirection::Right, Some(false), window).is_some()
        {
            self.pending_route_focus = None;
        }
    }

    /// `dump <file>` of the test script.
    pub fn dev_dump(&mut self, window: &mut Window, cx: &mut Context<Self>) -> String {
        let mut json: serde_json::Value = serde_json::from_str(&nav::dump()).unwrap_or_default();
        let session = crate::app::session(cx).read(cx);
        json["shell"] = serde_json::json!({
            "signedIn": session.signed_in,
            "notificationCount": self.sidebar.notifications.unread_count(),
            "sessionNotificationCount": session.unread_notifications,
            "apiLoggedIn": crate::app::api().is_logged_in(),
            "sidebarExpanded": self.sidebar.expanded(window),
            "headerSearchOpen": self.header_search_open(),
            "libraryGames": super::library::games().len(),
            "pathname": self.pathname(),
            "search": self.search(),
            "notifications": self.notifications_dump(),
        });
        serde_json::to_string_pretty(&json).unwrap_or_default()
    }
}

impl Render for BigPicture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        super::motion::begin_draw();
        super::drift::begin_draw();
        let navigation_revision = nav::revision();
        if window.focused(cx).is_none() {
            window.focus(&self.root_focus, cx);
        }
        self.focus_route_entry(window);
        if !self.route_focus_pending()
            && let Route::Game { shop, object_id } = self.route()
        {
            self.pages.game.go_to_reviews(&shop, &object_id, window);
        }
        // test samples, once the library is there
        if !self.prompts_dev && !super::library::games().is_empty() {
            self.prompts_dev = true;
            super::prompts::dev_samples(cx);
            super::modals::download_game::dev_samples(self, cx);
            super::modals::file_explorer::dev_samples(self);
            self.notifications_dev_open(cx);
        }
        self.notifications_effects(window, cx);
        self.keyboard_effects(window, cx);
        self.header_effects(window, cx);
        self.sidebar_search_effects(window, cx);
        // the navigation sounds play in gamepad mode, when enabled
        let sounds = crate::app::preferences()
            .get("bigPictureSoundsEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        nav::audio::set_enabled(sounds && nav::input_mode() == InputMode::Gamepad);
        nav::sync_os_cursor(
            window.is_window_active() || super::dev::input_always_active(),
            cx,
        );

        let pathname = self.pathname().to_string();
        // left from the content goes to the sidebar item of the page
        let left_target = match ids::get_big_picture_game_route_match(&pathname) {
            Some(game) => {
                ids::get_big_picture_sidebar_library_game_focus_id(&game.shop, &game.object_id)
            }
            None => ids::get_big_picture_sidebar_item_id_from_pathname(&pathname, layout::IS_DEV)
                .unwrap_or(ids::sidebar_item_ids::LIBRARY)
                .to_string(),
        };
        let content_overrides = FocusOverrides::new().with(
            FocusDirection::Left,
            nav::get_item_focus_target(&left_target),
        );
        let route = self.route();
        self.portals.clear();
        let mut keyboard_dock = None;

        let app = Layer::new(ids::BIG_PICTURE_APP_LAYER_ID)
            .root_region(ids::BIG_PICTURE_SHELL_REGION_ID)
            .initial_focus_region(ids::BIG_PICTURE_CONTENT_REGION_ID)
            .scope(|| {
                Group::horizontal(ids::BIG_PICTURE_SHELL_REGION_ID)
                    .auto_scroll_mode(hydra_bp_nav::FocusAutoScrollMode::Auto)
                    .scope(|| {
                        // the sidebar is built first (its focus items
                        // register first); it is drawn last, over the content
                        let (sidebar, overlay) = self.render_sidebar(window, cx);
                        let content = Group::vertical(ids::BIG_PICTURE_CONTENT_REGION_ID)
                            .navigation_overrides(content_overrides)
                            .scope(|| {
                                let header = self.render_header(window, cx);
                                let page = self.pages.render(&route, window, cx);
                                // over the dialogs of the page
                                self.explorer.render(window);
                                self.tool_dialog.render(window, cx);
                                self.render_prompts(window, cx);
                                // the on-screen keyboard after the
                                // content; its dock is drawn over the shell
                                let (dock, keyboard_spacer) =
                                    self.render_virtual_keyboard(window, cx);
                                keyboard_dock = dock;
                                // the page modals: over the page, under
                                // the header and the sidebar
                                let layer = super::components::modal::take_layer_portals();
                                let viewport = window.viewport_size();
                                let layer = (!layer.is_empty()).then(|| {
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left(px(-(layout::sidebar::COLLAPSED_WIDTH
                                            + theme::spacing(4.))))
                                        .w(viewport.width)
                                        .h(viewport.height)
                                        .children(layer)
                                });
                                // out of the way of the collections' screens
                                let level = self.pages.chrome_level();
                                let header = if level > 0. {
                                    div().opacity(1. - level).child(header).into_any_element()
                                } else {
                                    header
                                };
                                // the content column
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .child(nav::elements::region_probe(
                                        ids::BIG_PICTURE_CONTENT_REGION_ID,
                                    ))
                                    // the page, under the header
                                    .child(
                                        div()
                                            .flex_1()
                                            .w_full()
                                            .min_w_0()
                                            .min_h_0()
                                            .overflow_hidden()
                                            .pt(px(theme::HEADER_HEIGHT))
                                            .children(page),
                                    )
                                    .children(layer)
                                    // the dock's place in the avoiding mode
                                    .children(keyboard_spacer)
                                    // the header, over the page
                                    .child(header)
                            });
                        let level = self.pages.chrome_level();
                        let sidebar = if level > 0. {
                            // absolute: the sidebar's own place in the row
                            div()
                                .absolute()
                                .inset_0()
                                .transform(gpui::ElementTransform::translate(
                                    px(-SIDEBAR_TRAVEL * level),
                                    px(0.),
                                ))
                                .child(sidebar)
                                .into_any_element()
                        } else {
                            sidebar
                        };
                        // the shell row
                        div()
                            .relative()
                            .flex()
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .child(nav::elements::region_probe(
                                ids::BIG_PICTURE_SHELL_REGION_ID,
                            ))
                            .children(self.pages.take_backdrop())
                            // the collapsed sidebar's place
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(layout::sidebar::COLLAPSED_WIDTH))
                                    .mr(px(theme::spacing(4.))),
                            )
                            .child(content)
                            // the drawer's overlay, then the sidebar over
                            // it
                            .child(overlay)
                            .child(sidebar)
                    })
            });
        // the toasts, under the keyboard
        let toast = self.render_toast_host(window, cx);
        // the navigation diagnostics, over the rest
        let diagnostics = self.render_diagnostics(window, cx);

        // the window's root
        div()
            .id("big-picture")
            .track_focus(&self.root_focus)
            // the on-screen keyboard sees key and pointer presses first
            .capture_key_down(cx.listener(|root, event, window, cx| {
                if root.keyboard_key_down(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_any_mouse_down(cx.listener(
                |root, event: &gpui::MouseDownEvent, window, cx| {
                    root.keyboard_pointer_down(event.position, window, cx);
                },
            ))
            .on_key_down(|event, window, cx| {
                if nav::input::key_down(event, window, cx) {
                    cx.stop_propagation();
                }
            })
            .on_key_up(|event, window, cx| nav::input::key_up(event, window, cx))
            .on_modifiers_changed(|event, window, cx| {
                nav::input::modifiers_changed(event, window, cx)
            })
            .on_mouse_move(|event, window, _| nav::input::pointer_activity(event.position, window))
            .capture_any_mouse_down(|event, window, _| {
                nav::input::pointer_used();
                nav::input::pointer_activity(event.position, window)
            })
            .on_scroll_wheel(|event, window, _| {
                nav::input::pointer_used();
                nav::input::pointer_activity(event.position, window)
            })
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .overflow_hidden()
            .bg(crate::theme::hex(theme::WINDOW_BACKGROUND))
            .map(theme::root_font)
            // the default text: 14px, the body colour
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .text_color(crate::theme::hex(crate::theme::BODY))
            .child(app)
            .children(std::mem::take(&mut self.portals))
            .children(toast)
            // over the viewers, their modals and the toasts, which are window
            // portals (deferred, priority 2)
            .children(keyboard_dock.map(|dock| gpui::deferred(dock).priority(3)))
            .children(cloud_gift_modal(window, cx))
            .children(diagnostics)
            .child(nav::elements::commit_probe(navigation_revision))
    }
}

/// The main app's gift overlay, drawn over this window's app while a gift
/// shows, with the modal's navigation layer: Accept first, the buyer's
/// profile above it, Decide later below; B does nothing.
fn cloud_gift_modal(window: &mut Window, cx: &mut Context<BigPicture>) -> Option<AnyElement> {
    use crate::big_picture::nav::Handler;
    use crate::big_picture::nav::elements::{FocusItem, Group, Layer};
    use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
    if !crate::cloud_gift::bp_shown(cx) {
        return None;
    }
    use crate::cloud_gift::BP_MESSAGE as MESSAGE;
    use crate::cloud_gift::{BP_ACCEPT as ACCEPT, BP_BUYER as BUYER, BP_LATER as LATER};
    use hydra_bp_nav::screen_actions::ScreenActionDefinition;
    let overlay = crate::cloud_gift::entity(cx)?;
    const REGION: &str = "big-picture-cloud-gift-modal-content";
    // once the reveal is complete the items are focusable (Accept keeps
    // the initial focus; `steal_focus_on_appear` lands on it after the
    // reveal anyway)
    let revealed = crate::cloud_gift::bp_revealed(cx);
    let has_message = crate::cloud_gift::bp_has_message(cx);
    let mut actions = hydra_bp_nav::screen_actions::ScreenActions::default();
    actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, _| {})));
    // the focused message card scrolls 96px a step, then lets the focus go
    if has_message && nav::current_focus_id().as_deref() == Some(MESSAGE) {
        let step = |down: bool| {
            Handler::new(move |window, cx| {
                if !crate::cloud_gift::bp_scroll_message(down, cx) {
                    nav::move_focus(
                        if down {
                            FocusDirection::Down
                        } else {
                            FocusDirection::Up
                        },
                        window,
                    );
                }
            })
        };
        actions.direction.down = Some(ScreenActionDefinition::Handler(step(true)));
        actions.direction.up = Some(ScreenActionDefinition::Handler(step(false)));
    }
    nav::screen_actions("big-picture-cloud-gift-modal", actions);
    let item = |id: &'static str,
                up: Option<&'static str>,
                down: Option<&'static str>,
                press: Option<Handler>| {
        let mut overrides = FocusOverrides::new();
        overrides.set(FocusDirection::Up, up.map(FocusOverrideTarget::item));
        overrides.set(FocusDirection::Down, down.map(FocusOverrideTarget::item));
        let item = FocusItem::new(id)
            .navigation_overrides(overrides)
            .focusable(revealed || id == ACCEPT);
        match press {
            Some(press) => item.primary(press),
            None => item,
        }
        .wrap(div().id(id).size(px(1.)))
    };
    let focus = nav::elements::without_region(|| {
        Layer::new("big-picture-cloud-gift-modal-layer")
            .root_region(REGION)
            .initial_focus(ACCEPT)
            .scope(|| {
                Group::vertical(REGION).scope(|| {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .flex()
                        .flex_col()
                        .child(nav::elements::region_probe(REGION))
                        .children(has_message.then(|| item(MESSAGE, None, Some(BUYER), None)))
                        .child(item(
                            BUYER,
                            has_message.then_some(MESSAGE),
                            Some(ACCEPT),
                            Some(Handler::new(|_, cx| crate::cloud_gift::bp_open_buyer(cx))),
                        ))
                        .child(item(
                            ACCEPT,
                            Some(BUYER),
                            Some(LATER),
                            Some(Handler::new(|_, cx| {
                                if crate::cloud_gift::bp_revealed(cx) {
                                    crate::cloud_gift::bp_accept(cx);
                                }
                            })),
                        ))
                        .child(item(
                            LATER,
                            Some(ACCEPT),
                            None,
                            Some(Handler::new(|_, cx| crate::cloud_gift::bp_decide_later(cx))),
                        ))
                })
            })
    });
    let size = window.viewport_size();
    Some(
        gpui::deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(size.width)
                .h(size.height)
                .child(overlay)
                .child(focus),
        )
        .priority(5)
        .into_any_element(),
    )
}

#[allow(dead_code)]
fn _any(_: AnyElement) {}
