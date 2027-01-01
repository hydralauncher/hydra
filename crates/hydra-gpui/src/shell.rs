//! The window: the 40px title bar over the sidebar and the routed page (no
//! header, no bottom panel), with a history for the title bar's
//! back/forward arrows.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use futures::channel::oneshot;
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton, NavigationDirection,
    ParentElement, Render, StyleRefinement, Styled, Window, canvas, div, px,
};
use hydra_core::library::Presentation;
use hydra_media::images::Loader;

use crate::data::{Loaded, Shared};
use crate::game::GamePage;
use crate::library::LibraryPage;
use crate::nav::{GameRoute, Location, NavEvent, RouteName};
use crate::services::mem_stats;
use crate::sidebar::Sidebar;
use crate::theme;
use crate::titlebar::TitleBar;
use crate::{Args, frames};
use gpui::prelude::FluentBuilder;

thread_local! {
    /// Set by any view that asked for another animation frame this frame.
    pub static ANIMATING: Cell<bool> = const { Cell::new(false) };
    /// The `.container` width (the window right of the sidebar), for
    /// page-max-width / page-min-width container queries.
    static CONTAINER_WIDTH: Cell<f32> = const { Cell::new(0.0) };
}

/// The app container's width (`@container app-container`) as of this frame.
pub fn container_width() -> f32 {
    CONTAINER_WIDTH.with(Cell::get)
}

pub fn animating() {
    ANIMATING.with(|a| a.set(true));
}

pub const TITLE_BAR_HEIGHT: f32 = 40.0;

pub struct Shell {
    /// The window's own focus (the document body): the keys reach the
    /// shell's handlers (Tab) while nothing else is focused.
    root_focus: gpui::FocusHandle,
    shared: Rc<Shared>,
    args: Rc<Args>,
    loader: Loader,
    title_bar: Entity<TitleBar>,
    sidebar: Entity<Sidebar>,
    page: Entity<LibraryPage>,
    game: Option<Entity<GamePage>>,
    context_game_options: Option<Entity<GamePage>>,
    home: Option<Entity<crate::pages::home::HomePage>>,
    /// The catalogue keeps its filters, page and mode for the session.
    catalogue: Option<Entity<crate::pages::catalogue::CataloguePage>>,
    /// A search from another page: the catalogue's title once it is up.
    pending_catalogue_title: Option<String>,
    /// The speed history lives in the download slice for the session.
    downloads: Option<Entity<crate::pages::downloads::DownloadsPage>>,
    settings: Option<Entity<crate::pages::settings::SettingsPage>>,
    notifications: Option<Entity<crate::pages::notifications::NotificationsPage>>,
    shop: Option<Entity<crate::pages::shop::ShopPage>>,
    achievements: Option<Entity<crate::pages::achievements::AchievementsPage>>,
    recompilation: Option<Entity<crate::pages::recompilation::RecompilationPage>>,
    leaderboards: Option<Entity<crate::pages::leaderboards::LeaderboardsPage>>,
    profile: Option<Entity<crate::pages::profile::ProfilePage>>,
    web_profile: Option<Entity<crate::web_profile::WebProfilePage>>,
    /// The account whose profile and leaderboards were loaded ahead.
    warmed_user: Option<String>,
    /// The startup round of `warm` ran.
    warmed: bool,
    groups: Rc<Vec<Presentation>>,
    /// `groups` with the concealed games (the game page's lookup).
    all_groups: Rc<Vec<Presentation>>,
    /// The history: paths, and the current entry.
    history: Vec<String>,
    index: usize,
    /// Where the catalogue was left, by history entry.
    catalogue_places: HashMap<usize, crate::pages::catalogue::Place>,
    /// Middle-click autoscroll while active.
    autoscroll: Option<crate::autoscroll::Autoscroll>,
    sidebar_width: f32,
}

/// The path the window opens on: `--game`, `--path`, else the Library with
/// `launchToLibraryPage` on, Home with it off.
fn start_path(args: &Args) -> String {
    if let Some(game) = &args.game {
        return game.path();
    }
    if let Some(path) = &args.path {
        return path.clone();
    }
    if crate::app::preference("launchToLibraryPage") {
        "/library".into()
    } else {
        "/".into()
    }
}

/// Lets any code navigate (notifications, deep links, menus in other views).
struct ShellHandle {
    window: gpui::AnyWindowHandle,
    shell: gpui::WeakEntity<Shell>,
}

impl gpui::Global for ShellHandle {}

/// `navigate(path)` from anywhere. Runs after the current event, so it is
/// safe to call from inside the window's own handlers.
/// The game page on screen: (shop, objectId).
pub fn current_game(cx: &gpui::App) -> Option<(String, String)> {
    let handle = cx.try_global::<ShellHandle>()?;
    let shell = handle.shell.upgrade()?;
    let route = shell.read(cx).location().game()?;
    Some((route.shop, route.object_id))
}

/// The main window's route is the settings page (its sections are mounted).
pub fn on_settings(cx: &gpui::App) -> bool {
    cx.try_global::<ShellHandle>()
        .and_then(|handle| handle.shell.upgrade())
        .is_some_and(|shell| shell.read(cx).location().route() == crate::nav::RouteName::Settings)
}

/// The open game page re-reads its Epic install options when the Epic
/// connection is (re)established.
pub fn epic_connection_changed(cx: &mut gpui::App) {
    let Some(handle) = cx.try_global::<ShellHandle>() else {
        return;
    };
    let Some(shell) = handle.shell.upgrade() else {
        return;
    };
    if let Some(game) = shell.read(cx).game.clone() {
        game.update(cx, |page, cx| page.epic_connection_changed(cx));
    }
}

/// The Notifications page while it is on screen.
pub fn open_notifications(
    cx: &gpui::App,
) -> Option<Entity<crate::pages::notifications::NotificationsPage>> {
    let handle = cx.try_global::<ShellHandle>()?;
    let shell = handle.shell.upgrade()?;
    let shell = shell.read(cx);
    (shell.location().route() == RouteName::Notifications)
        .then(|| shell.notifications.clone())
        .flatten()
}

pub fn profile_page_changed(cx: &mut gpui::App) {
    cx.defer(|cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        let _ = window.update(cx, |_, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.swap_profile_page(window, cx));
        });
    });
}

pub fn navigate(path: impl Into<String>, cx: &mut gpui::App) {
    send(NavEvent::Navigate(path.into()), cx);
}

/// The main window's handle, once it is open.
pub fn main_window(cx: &gpui::App) -> Option<gpui::AnyWindowHandle> {
    cx.try_global::<ShellHandle>().map(|h| h.window)
}

thread_local! {
    /// The main window's title as last set.
    static WINDOW_TITLE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// The window title: "Hydra — <game>" on a game page with its title, else
/// "Hydra". Set only when it changes.
pub fn set_window_title(game: Option<&str>, window: &mut Window) {
    let base = "Hydra";
    let title = match game.filter(|g| !g.is_empty()) {
        Some(game) => format!("{base} — {game}"),
        None => base.to_string(),
    };
    let changed = WINDOW_TITLE.with(|t| {
        let mut t = t.borrow_mut();
        if *t == title {
            return false;
        }
        *t = title.clone();
        true
    });
    if changed {
        window.set_window_title(&title);
    }
}

/// The main window is on screen: shown, not minimized, not covered.
pub fn main_window_visible(cx: &mut gpui::App) -> bool {
    main_window(cx)
        .and_then(|handle| handle.update(cx, |_, window, _| window.is_visible()).ok())
        .unwrap_or(false)
}

/// A fresh history on `path` (the tray's new main window).
pub fn reset_to(path: impl Into<String>, cx: &mut gpui::App) {
    send(NavEvent::Reset(path.into()), cx);
}

/// The main window has the focus.
pub fn main_window_active(cx: &gpui::App) -> bool {
    cx.try_global::<ShellHandle>()
        .is_some_and(|h| cx.active_window() == Some(h.window))
}

/// The main window comes up on `path` (from the friends or chat window).
pub fn focus_main_and_navigate(path: impl Into<String>, cx: &mut gpui::App) {
    let path = path.into();
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        // restore, show (from the tray too), focus
        crate::services::deeplink::show_main_window(cx);
        let _ = window.update(cx, |_, window, cx| {
            if let Some(shell) = shell.upgrade() {
                shell.update(cx, |s, cx| s.on_nav(NavEvent::Navigate(path), window, cx));
            }
        });
    });
}

/// The search while typing, after a pause: the library's query, or the
/// catalogue's title (applied now on the catalogue, on its next visit
/// elsewhere). Nothing navigates.
pub fn live_search(query: String, on_library: bool, cx: &mut gpui::App) {
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        let _ = window.update(cx, |_, _, cx| {
            let Some(shell) = shell.upgrade() else { return };
            if on_library {
                let page = shell.read(cx).page.clone();
                page.update(cx, |p, cx| p.set_query(query, cx));
                return;
            }
            shell.update(cx, |s, cx| {
                if s.location().route() == RouteName::Catalogue
                    && let Some(page) = s.catalogue.clone()
                {
                    page.update(cx, |p, cx| p.set_title(&query, cx));
                } else {
                    s.pending_catalogue_title = Some(query);
                }
            });
        });
    });
}

/// A submitted search: the library applies the query now; elsewhere the
/// catalogue opens on it as its title.
pub fn submit_search(query: String, on_library: bool, cx: &mut gpui::App) {
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        let _ = window.update(cx, |_, window, cx| {
            let Some(shell) = shell.upgrade() else { return };
            if on_library {
                let page = shell.read(cx).page.clone();
                page.update(cx, |p, cx| p.set_query(query, cx));
                return;
            }
            shell.update(cx, |s, cx| {
                if s.location().route() == RouteName::Catalogue
                    && let Some(page) = s.catalogue.clone()
                {
                    page.update(cx, |p, cx| p.set_title(&query, cx));
                } else {
                    s.pending_catalogue_title = Some(query);
                    s.on_nav(NavEvent::Navigate("/catalogue".into()), window, cx);
                }
            });
        });
    });
}

/// A collection was deleted: the library leaves it if it was selected.
pub fn on_collection_deleted(id: String, cx: &mut gpui::App) {
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        if let Some(shell) = handle.shell.upgrade() {
            let page = shell.read(cx).page.clone();
            page.update(cx, |p, cx| p.on_collection_deleted(&id, cx));
        }
    });
}

/// Replace the current history entry's URL (the page stays as it is).
pub fn replace_current(path: impl Into<String>, cx: &mut gpui::App) {
    send(NavEvent::Replace(path.into()), cx);
}

/// The library reloads asked for, and the newest one shown: a read that
/// finishes after a newer one is dropped (it holds older data).
static LOADS_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
thread_local! {
    static LOAD_SHOWN: Cell<u64> = const { Cell::new(0) };
}

/// The newest library load shown (UI thread): a load's ticket from
/// [`reload_library`] is at most this once its library reached the views.
pub fn library_load_shown() -> u64 {
    LOAD_SHOWN.get()
}

/// Read the library again on a worker, then show it.
pub fn reload_library(cx: &mut gpui::App) {
    reload_library_ticket(cx);
}

/// [`reload_library`], returning the load's ticket (see
/// [`library_load_shown`]).
pub fn reload_library_ticket(_cx: &mut gpui::App) -> u64 {
    #[cfg(target_os = "linux")]
    hydra_launch::overlay::steam_options::library_changed();
    let db = crate::app::db();
    let asked = LOADS_ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    crate::ui_thread::spawn(
        "library-load",
        move || crate::data::load(&db),
        move |loaded, cx| {
            if LOAD_SHOWN.get() > asked {
                return;
            }
            LOAD_SHOWN.set(asked);
            crate::services::favorites::reload_shown(asked);
            let Some(handle) = cx.try_global::<ShellHandle>() else {
                return;
            };
            if let Some(shell) = handle.shell.upgrade() {
                shell.update(cx, |s, cx| s.apply_library(loaded, cx));
            }
            crate::web_profile::library_changed(cx);
            crate::services::mem_stats::trim_soon(cx);
            crate::services::mem_stats::settle_soon();
        },
    );
    asked
}

/// The newest library reload still reading (UI thread), if any: it may have
/// read the database before a write that just landed.
pub fn reload_in_flight() -> Option<u64> {
    let asked = LOADS_ASKED.load(std::sync::atomic::Ordering::Relaxed);
    (asked > LOAD_SHOWN.get()).then_some(asked)
}

/// Favorite toggles shown before their writes land (services/favorites.rs):
/// the loaded library is shown again with the pending choices, and every
/// row that holds one (sidebar, library page, game page) redraws with it.
pub fn apply_pending_favorites(cx: &mut gpui::App) {
    let Some(handle) = cx.try_global::<ShellHandle>() else {
        return;
    };
    if let Some(shell) = handle.shell.upgrade() {
        shell.update(cx, |s, cx| s.show_pending_favorites(cx));
    }
}

pub(crate) fn open_context_game_options(
    route: GameRoute,
    entry: Presentation,
    category: &'static str,
    cx: &mut gpui::App,
) {
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        let _ = window.update(cx, |_, window, cx| {
            if let Some(shell) = shell.upgrade() {
                shell.update(cx, |s, cx| {
                    s.release_context_game_options(window, cx);
                    s.context_game_options = Some(cx.new(|cx| {
                        GamePage::new_context_options(
                            s.shared.clone(),
                            s.loader.clone(),
                            s.args.clone(),
                            route,
                            entry,
                            category,
                            window,
                            cx,
                        )
                    }));
                    cx.notify();
                });
            }
        });
    });
}

pub(crate) fn clear_context_game_options(id: gpui::EntityId, cx: &mut gpui::App) {
    let Some(handle) = cx.try_global::<ShellHandle>() else {
        return;
    };
    let (window, shell) = (handle.window, handle.shell.clone());
    let _ = window.update(cx, |_, window, cx| {
        if let Some(shell) = shell.upgrade() {
            shell.update(cx, |s, cx| {
                if s.context_game_options
                    .as_ref()
                    .is_some_and(|modal| modal.entity_id() == id)
                {
                    s.release_context_game_options(window, cx);
                    cx.notify();
                }
            });
        }
    });
}

pub fn send(event: NavEvent, cx: &mut gpui::App) {
    cx.defer(move |cx| {
        let Some(handle) = cx.try_global::<ShellHandle>() else {
            return;
        };
        let (window, shell) = (handle.window, handle.shell.clone());
        let _ = window.update(cx, |_, window, cx| {
            if let Some(shell) = shell.upgrade() {
                shell.update(cx, |s, cx| s.on_nav(event, window, cx));
            }
        });
    });
}

impl Shell {
    /// The sidebar's width under a theme's `.sidebar` width limits.
    fn themed_sidebar_width(&self) -> f32 {
        crate::custom_theme::apply::themed_width(
            crate::custom_theme::slot::SIDEBAR,
            self.sidebar_width,
        )
    }

    pub fn new(
        shared: Rc<Shared>,
        args: Rc<Args>,
        library: oneshot::Receiver<Loaded>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let loader = Loader::new(6);
        let sidebar = cx.new(|cx| Sidebar::new(shared.clone(), loader.clone(), window, cx));
        let sidebar_width = sidebar.read(cx).width();
        let page =
            cx.new(|cx| LibraryPage::new(shared.clone(), loader.clone(), args.clone(), window, cx));
        let title_bar = cx.new(|cx| TitleBar::new(shared.clone(), page.downgrade(), window, cx));
        for sub in [
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &sidebar,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            ),
            cx.subscribe_in(
                &sidebar,
                window,
                |this: &mut Shell, _, ev: &crate::sidebar::SidebarResized, _, cx| {
                    this.sidebar_width = ev.0;
                    // .title-bar__brand: var(--sidebar-width), set while dragging
                    let width = ev.0;
                    this.title_bar
                        .update(cx, |bar, cx| bar.set_sidebar_width(width, cx));
                    cx.notify();
                },
            ),
            cx.subscribe_in(
                &title_bar,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            ),
            // a Wayland decoration configure comes as an appearance change:
            // render, so note_decorations sees the new frame
            cx.observe_window_appearance(window, |_: &mut Shell, _, cx| cx.notify()),
        ] {
            sub.detach();
        }
        mem_stats::rest_while_away(mem_stats::REST_AFTER_START, cx);
        cx.observe_window_activation(window, |_, _, cx| {
            mem_stats::rest_while_away(mem_stats::REST_AFTER_LEAVING, cx)
        })
        .detach();
        if crate::autoscroll::Autoscroll::enabled() {
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() && this.autoscroll.take().is_some() {
                    cx.notify();
                }
            })
            .detach();
        }
        // a download flying into the sidebar draws at window level
        if let Some(indicator) = crate::services::download_indicator::entity(cx) {
            cx.observe(&indicator, |_, i, cx| {
                if i.read(cx).animating() {
                    cx.notify();
                }
            })
            .detach();
        }

        cx.spawn(async move |this, cx| {
            let Ok(loaded) = library.await else { return };
            let _ = this.update(cx, |shell: &mut Shell, cx| shell.apply_library(loaded, cx));
        })
        .detach();

        if let Some(seconds) = args.quit_after {
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs_f32(seconds))
                    .await;
                let _ = cx.update(|cx| crate::services::quit::request(cx, true));
            })
            .detach();
        }

        let mut shell = Shell {
            root_focus: cx.focus_handle(),
            shared,
            args: args.clone(),
            loader,
            title_bar,
            sidebar,
            page,
            game: None,
            context_game_options: None,
            home: None,
            catalogue: None,
            pending_catalogue_title: None,
            downloads: None,
            settings: None,
            notifications: None,
            shop: None,
            achievements: None,
            recompilation: None,
            leaderboards: None,
            profile: None,
            web_profile: None,
            warmed_user: None,
            warmed: false,
            groups: Rc::new(Vec::new()),
            all_groups: Rc::new(Vec::new()),
            history: vec![start_path(&args)],
            catalogue_places: HashMap::new(),
            index: 0,
            autoscroll: None,
            sidebar_width,
        };
        shell.show(window, cx);
        // the own profile and the leaderboards load ahead: once the first
        // route is up, and again when the account changes
        cx.observe_in(
            &crate::app::session(cx),
            window,
            |shell: &mut Shell, _, window, cx| shell.warm(window, cx),
        )
        .detach();
        cx.defer_in(window, |shell: &mut Shell, window, cx| {
            shell.warm(window, cx)
        });
        let handle = ShellHandle {
            window: window.window_handle(),
            shell: cx.entity().downgrade(),
        };
        cx.set_global(handle);
        shell
    }

    /// A (re)loaded library reaches every view that shows it.
    fn apply_library(&mut self, loaded: crate::data::Loaded, cx: &mut Context<Self>) {
        // the favorites still being written show their new state over what
        // was read (services/favorites.rs)
        let pending = crate::services::favorites::pending();
        let sidebar_list = loaded.sidebar.filter(|_| pending.is_empty());
        let (groups, all_groups) = if pending.is_empty() {
            (loaded.groups, loaded.all_groups)
        } else {
            (
                crate::services::favorites::with_pending(&loaded.groups, &pending),
                crate::services::favorites::with_pending(&loaded.all_groups, &pending),
            )
        };
        let old = [
            std::mem::replace(&mut self.groups, Rc::new(groups.clone())),
            std::mem::replace(&mut self.all_groups, Rc::new(all_groups)),
        ];
        crate::app::set_library(self.groups.clone());
        // Big Picture's library reloads with it
        crate::big_picture::library_changed(cx);
        self.sidebar
            .update(cx, |s, cx| s.set_library(&groups, sidebar_list, cx));
        // the Epic library artwork queue (signed in)
        crate::services::epic_artwork_queue::schedule(&groups);
        crate::services::missing_artwork::schedule(&groups);
        let library_shown = self.location().route() == RouteName::Library;
        self.page.update(cx, |p, cx| {
            p.set_library(groups, loaded.library_len, cx);
            if !library_shown {
                p.drop_cards();
            }
        });
        // the record may have changed (executable chosen, game added or removed)
        crate::cloud_save::page::refresh_game();
        // a library batch finished: the emulation cards and the recompilation
        // ports' ROM state
        if let Some(settings) = self.settings.clone() {
            settings.update(cx, |p, cx| p.on_library_changed(cx));
        }
        if let Some(recompilation) = self.recompilation.clone() {
            recompilation.update(cx, |p, cx| p.on_library_changed(cx));
        }
        // A page opened before the library loaded (`--game`) gets its entry now.
        if let (Some(game), Some(route)) = (self.game.clone(), self.location().game()) {
            let entry = self.find_entry(&route);
            game.update(cx, |g, cx| g.set_entry(entry, cx));
            self.sidebar
                .update(cx, |s, cx| s.set_active(RouteName::Game, Some(route), cx));
        }
        crate::app::drop_library(old);
        cx.refresh_windows();
    }

    /// `apply_pending_favorites`: the library as loaded, shown again
    /// (apply_library lays the pending choices over it).
    fn show_pending_favorites(&mut self, cx: &mut Context<Self>) {
        let groups = (*self.groups).clone();
        let all_groups = (*self.all_groups).clone();
        let library_len = groups.len();
        self.apply_library(
            crate::data::Loaded {
                groups,
                all_groups,
                library_len,
                sidebar: None,
                millis: 0,
            },
            cx,
        );
    }

    fn location(&self) -> Location {
        Location::parse(&self.history[self.index])
    }

    pub fn on_nav(&mut self, event: NavEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.location().route() == RouteName::Catalogue
            && let Some(page) = &self.catalogue
        {
            let place = page.read(cx).place();
            self.catalogue_places.insert(self.index, place);
        }
        match event {
            NavEvent::Navigate(path) => {
                if self.history[self.index] == path {
                    return;
                }
                self.history.truncate(self.index + 1);
                let left = self.index;
                self.catalogue_places.retain(|entry, _| *entry <= left);
                self.history.push(path);
                self.index += 1;
            }
            NavEvent::Replace(path) => {
                if self.history[self.index] != path {
                    self.autoscroll = None;
                }
                self.history[self.index] = path;
                cx.notify();
                return;
            }
            NavEvent::Reset(path) => {
                self.history = vec![path];
                self.index = 0;
                self.catalogue_places.clear();
            }
            NavEvent::Back if self.index > 0 => self.index -= 1,
            NavEvent::Forward if self.index + 1 < self.history.len() => self.index += 1,
            _ => return,
        }
        self.show(window, cx);
    }

    /// Mount the current route. A game page that closes drops its images and
    /// video frames from the GPU atlas; leaving the library drops its covers.
    /// The profile page, created on its first use.
    fn profile_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::pages::profile::ProfilePage> {
        if let Some(page) = &self.profile {
            return page.clone();
        }
        let page = cx.new(crate::pages::profile::ProfilePage::new);
        cx.subscribe_in(
            &page,
            window,
            |this: &mut Shell, _, ev: &NavEvent, window, cx| this.on_nav(ev.clone(), window, cx),
        )
        .detach();
        self.profile = Some(page.clone());
        page
    }

    fn web_profile_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<crate::web_profile::WebProfilePage> {
        if let Some(page) = &self.web_profile {
            return page.clone();
        }
        let page = cx.new(crate::web_profile::WebProfilePage::new);
        cx.subscribe_in(
            &page,
            window,
            |this: &mut Shell, _, ev: &NavEvent, window, cx| this.on_nav(ev.clone(), window, cx),
        )
        .detach();
        self.web_profile = Some(page.clone());
        page
    }

    /// Loads the signed-in user's profile and the leaderboards before they
    /// are opened, once per account; a sign-out drops the kept profile.
    /// `HYDRA_PREFETCH=0` turns it off.
    fn warm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user_id = {
            let session = crate::app::session(cx).read(cx);
            (session.signed_in && !session.user_id.is_empty()).then(|| session.user_id.to_string())
        };
        let first = !std::mem::replace(&mut self.warmed, true);
        if !first && self.warmed_user == user_id {
            return;
        }
        if self.warmed_user.is_some()
            && let Some(page) = &self.profile
        {
            page.update(cx, |p, _| p.forget());
        }
        if !first && let Some(page) = &self.web_profile {
            page.update(cx, |p, cx| p.account_changed(cx));
        }
        self.warmed_user = user_id.clone();
        if !first {
            crate::services::features::account_changed(cx);
        }
        if std::env::var("HYDRA_PREFETCH").is_ok_and(|v| v == "0") {
            return;
        }
        // the catalogue's filter lists and first results, whoever is signed in
        if first && self.catalogue.is_none() {
            let page = cx.new(crate::pages::catalogue::CataloguePage::new_ahead);
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            )
            .detach();
            self.catalogue = Some(page);
        }
        // asked ahead: behind whatever the route on screen is waiting on
        crate::ui_thread::background(|| {
            self.prefetch_profile(window, cx);
            crate::pages::leaderboards::prefetch(cx);
        });
    }

    fn prefetch_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(user_id) = self.warmed_user.clone() else {
            return;
        };
        if crate::web_profile::enabled() {
            let page = self.web_profile_page(window, cx);
            page.update(cx, |p, cx| p.prefetch(&user_id, window, cx));
        } else {
            let page = self.profile_page(window, cx);
            page.update(cx, |p, cx| p.prefetch(&user_id, cx));
        }
    }

    fn swap_profile_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::web_profile::enabled()
            && let Some(page) = self.web_profile.take()
        {
            page.update(cx, |p, cx| {
                p.close(cx);
                p.account_changed(cx);
            });
        }
        if self.location().route() == RouteName::Profile {
            if let Some(page) = &self.profile {
                page.update(cx, |p, _| p.close());
            }
            self.show(window, cx);
        } else if !std::env::var("HYDRA_PREFETCH").is_ok_and(|v| v == "0") {
            crate::ui_thread::background(|| self.prefetch_profile(window, cx));
        }
        cx.notify();
    }

    fn release_context_game_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(options) = self.context_game_options.take() {
            options.update(cx, |page, _| page.release(window));
        }
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.autoscroll = None;
        self.release_context_game_options(window, cx);
        // what the page we left freed goes back to the system
        crate::services::mem_stats::trim_soon(cx);
        crate::services::mem_stats::settle_soon();
        let location = self.location();
        let route = location.route();
        let mut randomizer = None;
        if let Some(old) = self.game.take() {
            randomizer = old.update(cx, |g, _| g.take_randomizer());
            old.update(cx, |g, _| g.release(window));
            // navigating away from the game page
            crate::cloud_save::page::close();
            crate::cloud_save::ui::on_game_closed();
        }
        if let Some(old) = self.home.take() {
            old.update(cx, |h, _| h.release(window));
        }
        if route != RouteName::Catalogue
            && let Some(catalogue) = &self.catalogue
        {
            catalogue.update(cx, |c, _| c.release(window));
        }
        if route != RouteName::Library {
            self.page.update(cx, |p, _| p.release_images(window));
        } else {
            // the account's library, unless merged within 60s
            crate::services::library_sync::refresh_library_assets(cx);
        }
        // `/library?openScanModal=true` (the scan's notification)
        if route == RouteName::Library && location.param("openScanModal") == Some("true") {
            crate::library_modals::open_scan(cx);
        }
        if route == RouteName::Downloads && self.downloads.is_none() {
            let page = cx.new(crate::pages::downloads::DownloadsPage::new);
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            )
            .detach();
            self.downloads = Some(page);
        }
        if route != RouteName::Downloads
            && let Some(page) = &self.downloads
        {
            page.update(cx, |p, _| p.release(window));
        }
        if route == RouteName::Catalogue {
            // only Back and Forward find a place here
            let place = self.catalogue_places.get(&self.index).copied();
            let returning = place
                .zip(self.catalogue.as_ref())
                .is_some_and(|(place, page)| page.read(cx).is_current(place));
            // Settings > Download sources: "N download options" opens the
            // catalogue on that source (coming back keeps what was changed
            // there since)
            if !returning
                && let (Some(id), Some(page)) =
                    (location.param("downloadSourceId"), &self.catalogue)
            {
                let id = id.to_string();
                page.update(cx, |p, cx| p.show_download_source(&id, cx));
            }
            match &self.catalogue {
                Some(page) => page.update(cx, |p, cx| p.on_enter(cx)),
                None => {
                    let page = cx.new(crate::pages::catalogue::CataloguePage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.catalogue = Some(page);
                }
            }
            if let (Some(title), Some(page)) =
                (self.pending_catalogue_title.take(), &self.catalogue)
            {
                page.update(cx, |p, cx| p.set_title(&title, cx));
            }
            // after the title: a new search starts at the top
            if let (Some(place), Some(page)) = (place, &self.catalogue) {
                page.update(cx, |p, cx| p.restore(place, cx));
            }
        }
        if route == RouteName::Settings {
            let tab = location.param("tab").map(str::to_string);
            let page = match &self.settings {
                Some(page) => page.clone(),
                None => {
                    let page = cx.new(|cx| crate::pages::settings::SettingsPage::new(window, cx));
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.settings = Some(page.clone());
                    page
                }
            };
            let urls = location.param("urls").map(str::to_string);
            let system = location.param("system").map(str::to_string);
            let section = location.param("section").map(str::to_string);
            // the `#fragment` (Location drops it): the souvenir toggle link
            let hash = self.history[self.index]
                .split_once('#')
                .map(|(_, h)| h.to_string());
            page.update(cx, |p, cx| {
                p.open(tab.as_deref(), urls.as_deref(), cx);
                p.reveal_hash(hash.as_deref(), cx);
                // `?system=…&section=emulator`: the emulator's detail view
                p.open_emulation_link(system.as_deref(), section.as_deref(), cx);
                // `?theme=…&authorId=…&authorName=…` (install-theme): the import modal
                p.open_theme_import(
                    location.param("theme"),
                    location.param("authorId"),
                    location.param("authorName"),
                    cx,
                );
            });
        }
        if route != RouteName::Profile
            && let Some(page) = &self.profile
        {
            page.update(cx, |p, _| p.close());
        }
        if route != RouteName::Profile
            && let Some(page) = &self.web_profile
        {
            page.update(cx, |p, cx| p.close(cx));
        }
        if route == RouteName::Profile && crate::web_profile::enabled() {
            let page = self.web_profile_page(window, cx);
            let path = crate::web_profile::web_path(&location);
            page.update(cx, |p, cx| p.open(&path, cx));
        } else if route == RouteName::Profile {
            let page = self.profile_page(window, cx);
            let user_id = location
                .pathname
                .trim_start_matches('/')
                .split('/')
                .nth(1)
                .unwrap_or_default()
                .to_string();
            let params = crate::web_profile::native_query(&location);
            page.update(cx, |p, cx| p.open(&user_id, &params, cx));
        }
        if route != RouteName::Leaderboards
            && let Some(page) = &self.leaderboards
        {
            page.update(cx, |p, _| p.close());
        }
        if route == RouteName::Leaderboards {
            let page = match &self.leaderboards {
                Some(page) => page.clone(),
                None => {
                    let page = cx.new(crate::pages::leaderboards::LeaderboardsPage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.leaderboards = Some(page.clone());
                    page
                }
            };
            let params = location.query.clone();
            page.update(cx, |p, cx| p.open(&params, cx));
        }
        if route != RouteName::Recompilation
            && let Some(page) = &self.recompilation
        {
            page.update(cx, |p, _| p.close());
        }
        if route == RouteName::Recompilation {
            let page = match &self.recompilation {
                Some(page) => page.clone(),
                None => {
                    let page = cx.new(crate::pages::recompilation::RecompilationPage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.recompilation = Some(page.clone());
                    page
                }
            };
            let segments: Vec<String> = location.segments().iter().map(|s| s.to_string()).collect();
            let object_id = segments.first().cloned().unwrap_or_default();
            let slug = segments.get(1).cloned().unwrap_or_default();
            // ?rom=1 (the ROM step) or ?rom=update (the game update step)
            let open_rom = location.param("rom");
            let conflict = location.param("openCloudSaveConflict") == Some("1");
            page.update(cx, |p, cx| {
                p.open(&object_id, &slug, open_rom, conflict, cx)
            });
        }
        if route == RouteName::Achievements {
            let page = match &self.achievements {
                Some(page) => page.clone(),
                None => {
                    let page = cx.new(crate::pages::achievements::AchievementsPage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.achievements = Some(page.clone());
                    page
                }
            };
            let param = |name: &str| location.param(name).unwrap_or_default().to_string();
            let (shop, object_id, title, user_id) = (
                param("shop"),
                param("objectId"),
                param("title"),
                param("userId"),
            );
            page.update(cx, |p, cx| {
                p.open(&shop, &object_id, &title, Some(user_id.as_str()), cx)
            });
        }
        if route != RouteName::Shop
            && let Some(page) = &self.shop
        {
            page.update(cx, |p, _| p.close());
        }
        if route == RouteName::Shop {
            match &self.shop {
                Some(page) => page.update(cx, |p, cx| p.open(cx)),
                None => {
                    let page = cx.new(crate::pages::shop::ShopPage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.shop = Some(page);
                }
            }
        }
        if route == RouteName::Notifications {
            match &self.notifications {
                Some(page) => page.update(cx, |p, cx| p.on_enter(cx)),
                None => {
                    let page = cx.new(crate::pages::notifications::NotificationsPage::new);
                    cx.subscribe_in(
                        &page,
                        window,
                        |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                            this.on_nav(ev.clone(), window, cx)
                        },
                    )
                    .detach();
                    self.notifications = Some(page);
                }
            }
        }
        if route == RouteName::Home {
            let page = cx.new(|cx| crate::pages::home::HomePage::new(window, cx));
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            )
            .detach();
            self.home = Some(page);
        }
        let active = location.game();
        if let Some(game) = active.clone() {
            let entry = self.find_entry(&game);
            let (shared, loader, args) =
                (self.shared.clone(), self.loader.clone(), self.args.clone());
            // the cloud saves of this game (openCloudSaveConflict / PathApproval from the launch gate)
            crate::cloud_save::ui::on_game_opened(&game.shop, &game.object_id);
            crate::cloud_save::page::open(
                &game.shop,
                &game.object_id,
                location.param("openCloudSaveConflict") == Some("1"),
                location.param("openCloudSavePathApproval") == Some("1"),
            );
            crate::cloud_save::emulator::open_battery_conflict(
                location.param("openCloudSaveBatteryConflict"),
            );
            let page = cx.new(|cx| GamePage::new(shared, loader, args, game, entry, window, cx));
            if location.param("reviews") == Some("true") {
                page.update(cx, |p, cx| p.scroll_to_reviews_later(cx));
            }
            // a random game on every game page; the button with fromRandomizer
            page.update(cx, |p, cx| p.load_random_game(cx));
            if location
                .param("fromRandomizer")
                .is_some_and(|v| !v.is_empty())
            {
                page.update(cx, |p, cx| p.enable_randomizer(randomizer, cx));
            }
            cx.subscribe_in(
                &page,
                window,
                |this: &mut Shell, _, ev: &NavEvent, window, cx| {
                    this.on_nav(ev.clone(), window, cx)
                },
            )
            .detach();
            self.game = Some(page);
        }
        let (can_back, can_forward) = (self.index > 0, self.index + 1 < self.history.len());
        let on_library = route == RouteName::Library;
        let path = self.location().to_path();
        // Hydra Support tells the team which screen the user writes from
        crate::services::support::set_screen(&path);
        self.title_bar.update(cx, |t, cx| {
            t.set_nav(can_back, can_forward, on_library, path, cx)
        });
        // the search field follows the library query, else the catalogue's
        // title (every other page shows it too: an empty field there was
        // applied as the title and reset the catalogue on the way back)
        let catalogue_title = || {
            self.pending_catalogue_title.clone().unwrap_or_else(|| {
                self.catalogue
                    .as_ref()
                    .map(|c| c.read(cx).title())
                    .unwrap_or_default()
            })
        };
        let (search_route, search_text) = match route {
            RouteName::Library => ("library", self.page.read(cx).query()),
            RouteName::Catalogue => ("catalogue", catalogue_title()),
            _ => ("other", catalogue_title()),
        };
        crate::search::set_route(search_route, search_text, cx);
        self.track_screen(&location, window, cx);
        self.sidebar
            .update(cx, |s, cx| s.set_active(route, active, cx));
        cx.notify();
    }

    /// Analytics' screen of `location`. Two games (or profiles, or lists of
    /// achievements) are two views.
    fn track_screen(&self, location: &Location, window: &Window, cx: &gpui::App) {
        let route = location.route();
        let screen = match &self.settings {
            Some(page) if route == RouteName::Settings => {
                crate::analytics_names::settings_screen(page.read(cx).category())
            }
            _ => crate::analytics_names::route(route),
        };
        let path;
        let view = match route {
            RouteName::Game | RouteName::Recompilation => location.pathname.as_str(),
            RouteName::Profile => location.segments().first().copied().unwrap_or_default(),
            RouteName::Achievements => {
                path = location.to_path();
                path.as_str()
            }
            _ => "",
        };
        crate::services::analytics::show(window.window_handle().window_id(), screen, view);
    }

    /// The library row a game page belongs to, concealed games included
    /// (from the whole library, not the visible one).
    fn find_entry(&self, route: &GameRoute) -> Option<Presentation> {
        let key = format!("{}:{}", route.shop, route.object_id);
        self.all_groups
            .iter()
            .find(|g| g.members.iter().any(|m| m.identity_key() == key))
            .or_else(|| {
                self.all_groups.iter().find(|g| {
                    g.catalogue_shop == route.shop && g.catalogue_object_id == route.object_id
                })
            })
            .cloned()
    }
}

/// Client-side decorations (Linux): 5px edges and 16px corners (an L of 16 x 5 on each side) while the window isn't
/// maximized. Windows resizes natively.
pub(crate) fn resize_handles(window: &Window) -> Vec<gpui::AnyElement> {
    use gpui::{CursorStyle as C, ResizeEdge as E};
    if cfg!(windows)
        || crate::services::prefs::native_decorations()
        || window.is_maximized()
        || window.is_fullscreen()
    {
        return Vec::new();
    }
    let (t, c) = (5.0, 16.0);
    let handle = |id: &'static str, edge: E, cursor: C| {
        div()
            .id(id)
            .absolute()
            .occlude()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
    };
    let (nwse, nesw) = (C::ResizeUpLeftDownRight, C::ResizeUpRightDownLeft);
    vec![
        handle("resize-top", E::Top, C::ResizeUpDown)
            .top_0()
            .left(px(c))
            .right(px(c))
            .h(px(t)),
        handle("resize-bottom", E::Bottom, C::ResizeUpDown)
            .bottom_0()
            .left(px(c))
            .right(px(c))
            .h(px(t)),
        handle("resize-left", E::Left, C::ResizeLeftRight)
            .left_0()
            .top(px(c))
            .bottom(px(c))
            .w(px(t)),
        handle("resize-right", E::Right, C::ResizeLeftRight)
            .right_0()
            .top(px(c))
            .bottom(px(c))
            .w(px(t)),
        handle("resize-tl-h", E::TopLeft, nwse)
            .top_0()
            .left_0()
            .w(px(c))
            .h(px(t)),
        handle("resize-tl-v", E::TopLeft, nwse)
            .top_0()
            .left_0()
            .w(px(t))
            .h(px(c)),
        handle("resize-tr-h", E::TopRight, nesw)
            .top_0()
            .right_0()
            .w(px(c))
            .h(px(t)),
        handle("resize-tr-v", E::TopRight, nesw)
            .top_0()
            .right_0()
            .w(px(t))
            .h(px(c)),
        handle("resize-bl-h", E::BottomLeft, nesw)
            .bottom_0()
            .left_0()
            .w(px(c))
            .h(px(t)),
        handle("resize-bl-v", E::BottomLeft, nesw)
            .bottom_0()
            .left_0()
            .w(px(t))
            .h(px(c)),
        handle("resize-br-h", E::BottomRight, nwse)
            .bottom_0()
            .right_0()
            .w(px(c))
            .h(px(t)),
        handle("resize-br-v", E::BottomRight, nwse)
            .bottom_0()
            .right_0()
            .w(px(t))
            .h(px(c)),
    ]
    .into_iter()
    .map(|d| d.into_any_element())
    .collect()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::gradients::drop_retired_platinum_textures(window);
        // a custom theme's @media queries follow the window's size
        crate::custom_theme::viewport(window.viewport_size(), cx);
        frames::begin();
        ANIMATING.with(|a| a.set(false));
        // the system's frame came or went: the cached title bar shows or
        // hides the logo and the window buttons
        if crate::services::prefs::note_decorations(window) {
            let title_bar = self.title_bar.clone();
            cx.defer(move |cx| title_bar.update(cx, |_, cx| cx.notify()));
        }
        // nothing focused (a modal that held the keys closed): the page
        // that takes keys gets them back, else the shell's own handle
        if window.focused(cx).is_none() {
            let on_game = self.location().route() == RouteName::Game;
            match page_focus().filter(|_| on_game) {
                Some(handle) => window.focus(&handle, cx),
                None => window.focus(&self.root_focus, cx),
            }
        }
        // after a page panicked, the error fallback instead of the app
        // (services::error_screen)
        if let Some(screen) = crate::components::error_fallback::screen(cx) {
            self.autoscroll = None;
            set_window_title(None, window);
            return crate::components::focus::handle_tab(div().id("shell"))
                .track_focus(&self.root_focus)
                .size_full()
                .map(theme::root_font)
                .text_size(px(theme::BODY_SIZE))
                .line_height(gpui::relative(1.362))
                .text_color(theme::hex(theme::MUTED))
                .child(screen);
        }
        crate::services::error_screen::arm();
        CONTAINER_WIDTH
            .with(|w| w.set(f32::from(window.viewport_size().width) - self.themed_sidebar_width()));
        let route = self.location().route();
        // the game page sets its own title (it knows the game's name)
        if route != RouteName::Game {
            set_window_title(None, window);
        }
        let content = match (route, &self.game) {
            (RouteName::Game, Some(game)) => game.clone().into_any_element(),
            (RouteName::Library, _) => self.page.clone().into_any_element(),
            (RouteName::Downloads, _) if self.downloads.is_some() => {
                self.downloads.clone().unwrap().into_any_element()
            }
            (RouteName::Catalogue, _) if self.catalogue.is_some() => {
                self.catalogue.clone().unwrap().into_any_element()
            }
            (RouteName::Profile, _) if self.web_profile.is_some() => {
                self.web_profile.clone().unwrap().into_any_element()
            }
            (RouteName::Profile, _) if self.profile.is_some() => {
                self.profile.clone().unwrap().into_any_element()
            }
            (RouteName::Leaderboards, _) if self.leaderboards.is_some() => {
                self.leaderboards.clone().unwrap().into_any_element()
            }
            (RouteName::Recompilation, _) if self.recompilation.is_some() => {
                self.recompilation.clone().unwrap().into_any_element()
            }
            (RouteName::Achievements, _) if self.achievements.is_some() => {
                self.achievements.clone().unwrap().into_any_element()
            }
            (RouteName::Notifications, _) if self.notifications.is_some() => {
                self.notifications.clone().unwrap().into_any_element()
            }
            (RouteName::Shop, _) if self.shop.is_some() => {
                self.shop.clone().unwrap().into_any_element()
            }
            (RouteName::Settings, _) if self.settings.is_some() => {
                self.settings.clone().unwrap().into_any_element()
            }
            (RouteName::Home, _) if self.home.is_some() => {
                self.home.clone().unwrap().into_any_element()
            }
            (route, _) => not_ported(route).into_any_element(),
        };
        crate::components::focus::handle_tab(div().id("shell"))
            .track_focus(&self.root_focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::hex(theme::BACKGROUND))
            .map(theme::root_font)
            // the body font size and Noto Sans' natural line height:
            // window-level layers (modals) inherit these instead of GPUI's
            // 16px and golden-ratio lines
            .text_size(px(theme::BODY_SIZE))
            .line_height(gpui::relative(1.362))
            .text_color(theme::hex(theme::MUTED))
            // a custom theme's window background (html, body, #root, main)
            .children(crate::custom_theme::root_layer())
            // Chromium's middle-click autoscroll (Windows)
            .when(crate::autoscroll::Autoscroll::enabled(), |d| {
                d.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        if this.autoscroll.take().is_none() {
                            this.autoscroll =
                                Some(crate::autoscroll::Autoscroll::start(ev.position));
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Middle,
                    cx.listener(|this, ev: &gpui::MouseUpEvent, _, cx| {
                        if let Some(a) = this.autoscroll.as_mut()
                            && a.release(ev.position)
                        {
                            this.autoscroll = None;
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, _| {
                    if let Some(a) = this.autoscroll.as_mut() {
                        a.moved(ev.position);
                    }
                }))
                .capture_any_mouse_down(cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                    // any other press ends it (and is swallowed, like Chromium)
                    if ev.button != MouseButton::Middle && this.autoscroll.take().is_some() {
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .capture_key_down(cx.listener(
                    |this, ev: &gpui::KeyDownEvent, _, cx| {
                        if ev.keystroke.key == "escape" && this.autoscroll.take().is_some() {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    },
                ))
            })
            // The mouse's back/forward buttons, like Chromium.
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| {
                    crate::services::analytics::pressed("nav_back");
                    this.on_nav(NavEvent::Back, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| {
                    crate::services::analytics::pressed("nav_forward");
                    this.on_nav(NavEvent::Forward, window, cx);
                }),
            )
            // The title bar and the sidebar are cached views: scrolling the
            // page doesn't rebuild them.
            .child(
                self.title_bar
                    .clone()
                    .cached(StyleRefinement::default().w_full().h(px(TITLE_BAR_HEIGHT))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .w(px(self.themed_sidebar_width()))
                            .h_full()
                            .flex_none()
                            .child(
                                self.sidebar
                                    .clone()
                                    .cached(StyleRefinement::default().size_full()),
                            ),
                    )
                    // article.container > section.container__content: a
                    // custom theme's backgrounds behind the page
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .map(|d| {
                                crate::custom_theme::apply::surface(
                                    d,
                                    crate::custom_theme::slot::CONTAINER,
                                    0.,
                                )
                            })
                            .child(
                                div()
                                    .relative()
                                    .size_full()
                                    .map(|d| {
                                        crate::custom_theme::apply::surface(
                                            d,
                                            crate::custom_theme::slot::CONTENT,
                                            0.,
                                        )
                                    })
                                    // section.container__content has no
                                    // padding of its own (each page pads
                                    // itself): a theme's adds around the page
                                    .flex()
                                    .flex_col()
                                    // (a theme with a top-bar sidebar pads
                                    // the content to clear its bar: Hydra keeps
                                    // the sidebar a column, so not that)
                                    .when(
                                        !crate::custom_theme::apply::spans_window(
                                            crate::custom_theme::slot::SIDEBAR,
                                        ),
                                        |d| {
                                            crate::custom_theme::apply::boxed(
                                                d,
                                                crate::custom_theme::slot::CONTENT,
                                                crate::custom_theme::apply::BoxProps {
                                                    gap: false,
                                                    ..crate::custom_theme::apply::BoxProps::INNER
                                                },
                                            )
                                        },
                                    )
                                    .child(content)
                                    // a theme's .container__content animation
                                    .map(|d| {
                                        crate::custom_theme::apply::animate(
                                            d,
                                            crate::custom_theme::slot::CONTENT,
                                            "theme-anim-content",
                                        )
                                    }),
                            )
                            .map(|d| {
                                crate::custom_theme::apply::animate(
                                    d,
                                    crate::custom_theme::slot::CONTAINER,
                                    "theme-anim-container",
                                )
                            }),
                    ),
            )
            // a custom theme's body / #root ::before / ::after over the app
            .children(crate::custom_theme::root_overlays())
            .children(resize_handles(window))
            // the image crop over the modal that opened it, under the dialogs
            .children(crate::components::image_crop::entity(cx).map(|crop| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL + 2, crop)
            }))
            .children(crate::components::modal::entity(cx).map(|dialogs| {
                crate::overlay::window_layer(window, crate::overlay::priority::CONFIRM, dialogs)
            }))
            // the screenshot lightbox over the screenshots modal, under the dialogs
            .children(crate::screenshot_ui::modal_entity(cx).map(|modal| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, modal)
            }))
            .children(crate::screenshot_ui::viewer_entity(cx).map(|viewer| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, viewer)
            }))
            .children(crate::souvenir_sync::entity(cx).map(|cleanup| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, cleanup)
            }))
            .children(
                crate::components::feedback_modal::entity(cx).map(|feedback| {
                    crate::overlay::window_layer(window, crate::overlay::priority::MODAL, feedback)
                }),
            )
            .children(crate::components::content_report::entity(cx).map(|report| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, report)
            }))
            .children(crate::whats_new::entity(cx).map(|notes| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, notes)
            }))
            .children(crate::recap_takeover::entity(cx).map(|takeover| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, takeover)
            }))
            .children(crate::screenshot_ui::manage_entity(cx).map(|manage| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, manage)
            }))
            // the emulation saves' restore, rename and memory card scan modals
            .children(crate::emulation_saves::entity(cx).map(|layers| {
                crate::overlay::window_layer(
                    window,
                    crate::overlay::priority::EMULATION_SAVES,
                    layers,
                )
            }))
            .children(
                crate::pages::settings::replacement::entity(cx).map(|modal| {
                    crate::overlay::window_layer(window, crate::overlay::priority::MODAL, modal)
                }),
            )
            .children(crate::hydra_cloud::entity(cx).map(|modal| {
                crate::overlay::window_layer(window, crate::overlay::priority::TOP_MODAL, modal)
            }))
            // the cloud gift notification
            .children(crate::cloud_gift::entity(cx).map(|gift| {
                crate::overlay::window_layer(window, crate::overlay::priority::GIFT, gift)
            }))
            .children(crate::cloud_save::entity(cx).map(|layers| {
                crate::overlay::window_layer(window, crate::overlay::priority::CLOUD_SAVE, layers)
            }))
            .children(self.context_game_options.clone())
            .children(crate::library_modals::entity(cx).map(|modals| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, modals)
            }))
            .children(crate::components::prompt::entity(cx).map(|prompts| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, prompts)
            }))
            .children(crate::services::classics::entity(cx).map(|picker| {
                crate::overlay::window_layer(window, crate::overlay::priority::MODAL, picker)
            }))
            .children(
                crate::services::classics_scan::entities(cx)
                    .into_iter()
                    .map(|scan| {
                        crate::overlay::window_layer(window, crate::overlay::priority::MODAL, scan)
                    }),
            )
            .children(crate::update_callout::entity(cx).map(|callout| {
                crate::overlay::window_layer(
                    window,
                    crate::overlay::priority::UPDATE_CALLOUT,
                    callout,
                )
            }))
            .children(crate::controllers::offer::entity(cx).map(|offer| {
                crate::overlay::window_layer(
                    window,
                    crate::overlay::priority::UPDATE_CALLOUT,
                    offer,
                )
            }))
            .children(crate::components::dropdown::entity(cx).map(|menus| {
                crate::overlay::window_layer(window, crate::overlay::priority::MENU, menus)
            }))
            .children(crate::search::entity(cx).map(|search| {
                crate::overlay::window_layer(window, crate::overlay::priority::MENU, search)
            }))
            .children(crate::components::context_menu::entity(cx).map(|menus| {
                // under the modals while one it opened shows
                let priority = if crate::components::context_menu::under_modal(cx) {
                    crate::overlay::priority::MODAL - 1
                } else {
                    crate::overlay::priority::MENU
                };
                crate::overlay::window_layer(window, priority, menus)
            }))
            .children(
                crate::services::download_indicator::render_flyer(window, cx).map(|flyer| {
                    crate::overlay::window_layer(window, crate::overlay::priority::FLIGHT, flyer)
                }),
            )
            .children(
                crate::components::gamification::level_up::entity(cx).map(|level_up| {
                    crate::overlay::window_layer(
                        window,
                        crate::overlay::priority::LEVEL_UP,
                        level_up,
                    )
                }),
            )
            .children(crate::components::tooltip::entity(cx).map(|tips| {
                crate::overlay::window_layer(window, crate::overlay::priority::TOAST, tips)
            }))
            .children(crate::components::toast::entity(cx).map(|toasts| {
                crate::overlay::window_layer(window, crate::overlay::priority::TOAST, toasts)
            }))
            .children(
                crate::components::gamification::effects::entity(cx).map(|fx| {
                    crate::overlay::window_layer(window, crate::overlay::priority::CONFETTI, fx)
                }),
            )
            .children(
                crate::components::leaderboard_notification::toasts_entity(cx).map(|toasts| {
                    crate::overlay::window_layer(
                        window,
                        crate::overlay::priority::LEADERBOARD_TOASTS,
                        toasts,
                    )
                }),
            )
            .children(
                crate::components::leaderboard_notification::slam_entity(cx).map(|slam| {
                    crate::overlay::window_layer(
                        window,
                        crate::overlay::priority::LEADERBOARD_SLAM,
                        slam,
                    )
                }),
            )
            .children(
                crate::components::transform_check::render(window, cx).map(|check| {
                    crate::overlay::window_layer(
                        window,
                        crate::overlay::priority::NOTIFICATION,
                        check,
                    )
                }),
            )
            .children(crate::achievement_notification::entity(cx).map(|overlay| {
                crate::overlay::window_layer(
                    window,
                    crate::overlay::priority::NOTIFICATION,
                    overlay,
                )
            }))
            .children(self.autoscroll.as_mut().map(|a| {
                a.tick(window);
                crate::overlay::window_layer(window, crate::overlay::priority::TOAST, a.anchor())
            }))
            // Painted last: the frame's CPU time ends here.
            .child(
                canvas(
                    |_, _, _| (),
                    |_, _, _, _| {
                        frames::end(ANIMATING.with(|a| a.get()));
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}

/// A page Hydra doesn't draw yet (only development builds reach it).
fn not_ported(route: RouteName) -> impl IntoElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme::BODY_SIZE))
        .text_color(theme::hex(theme::MUTED))
        .child(format!("{route:?}: not ported to GPUI yet"))
}

thread_local! {
    /// The current page's own focus (the game page's keys), weakly held.
    static PAGE_FOCUS: std::cell::RefCell<Option<gpui::WeakFocusHandle>> =
        const { std::cell::RefCell::new(None) };
}

/// A page that takes keys registers its focus while it is on screen.
pub fn set_page_focus(handle: Option<&gpui::FocusHandle>) {
    PAGE_FOCUS.with(|p| *p.borrow_mut() = handle.map(|h| h.downgrade()));
}

fn page_focus() -> Option<gpui::FocusHandle> {
    PAGE_FOCUS.with(|p| p.borrow().as_ref().and_then(|h| h.upgrade()))
}
