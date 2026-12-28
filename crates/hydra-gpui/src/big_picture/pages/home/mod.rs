//! The home page: the featured game's hero, "Popular on Hydra" (weekly,
//! vertical cards), "Trending Right Now" (hot, horizontal cards) and the
//! hard platinums grid, with the store game menu, the download modals and
//! the library's remove confirmation.
//!
//! The page is mounted while `/` is the route: leaving it drops its data
//! and state, coming back fetches again.
//!
//! Account writes wired but never run in tests: Add to Library (hero and
//! menu), favorites, Uninstall / Remove from Library (the confirmation's
//! confirm). Share opens the Steam store page.

mod data;
mod hero;

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use self::data::{CatalogueCategory, HomeGame};
use super::library::art;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::challenge_game_card::ChallengeGameCard;
use crate::big_picture::components::context_menu::ContextMenu;
use crate::big_picture::components::focus_carousel::{
    CardVariant, CarouselItem, CarouselItems, FocusCarousel, FocusCarouselState,
};
use crate::big_picture::components::game_context_menu_items::{
    CatalogMenuArgs, LibraryMenuHandlers, catalog_game_items, library_game_items,
};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::vertical_game_card::{Cover, cover_art_at};
use crate::big_picture::modals::download_game::{DownloadGame, DownloadGameModal};
use crate::big_picture::nav::{
    self, Handler, ItemActions, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;

/// The page's scroll box (the test script's `scroll page`).
const SCROLL_ID: &str = "page";
const PAGE_REGION_ID: &str = nav_ids::HOME_PAGE_REGION_ID;
const HARD_PLATINUMS_GRID_REGION_ID: &str = "home-hard-platinums-grid";
const TRENDING_GAMES_CAROUSEL_REGION_ID: &str = "home-trending-games-carousel";
const WEEKLY_GAMES_CAROUSEL_REGION_ID: &str = "home-weekly-games-carousel";
/// The challenge grid's row gap, then its column gap.
const GRID_ROW_GAP: f32 = 16.;
const GRID_COLUMN_GAP: f32 = 128.;

fn identity(game: &HomeGame) -> String {
    hydra_bp_data::helpers::game::game_identity_key(&game.shop, &game.object_id, Some("-"))
}

fn challenge_item_id(game: &HomeGame) -> String {
    format!("home-challenge-game-{}", identity(game))
}

fn trending_item_id(game: &HomeGame) -> String {
    format!("home-trending-game-{}", identity(game))
}

fn weekly_item_id(game: &HomeGame) -> String {
    format!("home-weekly-game-{}", identity(game))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Hero,
    Weekly,
    Trending,
    Challenge,
}

/// The open store game menu.
#[derive(Clone)]
struct CatalogMenu {
    game: HomeGame,
    at: (f32, f32),
    restore_focus_id: String,
}

/// A library action waiting for its confirmation.
#[derive(Clone)]
struct Pending {
    remove_files: bool,
    game: LibraryGame,
    restore_focus_id: Option<String>,
    /// The archive the files came from is still there, and whether it goes
    /// too.
    archive: Option<bool>,
}

pub struct HomePage {
    this: WeakEntity<BigPicture>,
    mounted: bool,
    /// Bumped on every mount: answers for an older mount are dropped.
    generation: u64,
    featured: Option<HomeGame>,
    weekly: Vec<HomeGame>,
    hot: Vec<HomeGame>,
    hard_platinums: Vec<HomeGame>,
    scroll: ScrollHandle,
    hero: super::library::hero::HeroState,
    hero_adding: bool,
    weekly_carousel: FocusCarouselState,
    trending_carousel: FocusCarouselState,
    /// The focus the hero effect last saw.
    last_focus: Option<String>,
    menu: Option<CatalogMenu>,
    adding_catalog_key: Option<String>,
    favorite_loading: Option<String>,
    /// The download modal of the menu, and the hero's own.
    download_modal: DownloadGameModal,
    hero_download_modal: DownloadGameModal,
    /// The game settings modal (the card menu's Options; it unmounts on
    /// close, the focus back to the menu's opener)
    settings_modal: crate::big_picture::modals::game_settings::GameSettingsModal,
    pending: Option<Pending>,
    pending_motion: ModalMotion,
    pending_submitting: bool,
    /// The challenge grid's navigation, measured after layout.
    challenge_overrides: HashMap<String, FocusOverrides>,
}

fn download_modal_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.home.download_modal
}

fn hero_download_modal_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.home.hero_download_modal
}

fn settings_modal_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::game_settings::GameSettingsModal {
    &mut root.pages.home.settings_modal
}

fn settings_download_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.home.settings_modal.download_modal
}

fn settings_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.pages.home.settings_modal.explorer
}

fn weekly_access(root: &mut BigPicture) -> &mut FocusCarouselState {
    &mut root.pages.home.weekly_carousel
}

fn trending_access(root: &mut BigPicture) -> &mut FocusCarouselState {
    &mut root.pages.home.trending_carousel
}

/// A handler that runs `f` on the home page and redraws.
fn page_handler(
    this: &WeakEntity<BigPicture>,
    f: impl Fn(&mut HomePage, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = this.clone();
    let f = std::rc::Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        let _ = this.update(cx, |root, cx| {
            f(&mut root.pages.home, window, cx);
            cx.notify();
        });
    })
}

fn navigate_handler(path: String) -> Handler {
    Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    })
}

/// The download modal's game from a store game or a library game.
fn download_props(obj: &hydra_bp_data::Obj) -> DownloadGame {
    let text = |key: &str| {
        obj.get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    DownloadGame {
        object_id: text("objectId").unwrap_or_default(),
        shop: text("shop").unwrap_or_default(),
        title: text("title").unwrap_or_default(),
        library_hero_image_url: text("libraryHeroImageUrl"),
        platform: text("platform"),
    }
}

impl HomePage {
    /// The download modal of the page's cards (tests open it on samples).
    pub(in crate::big_picture) fn download_modal(&mut self) -> &mut DownloadGameModal {
        &mut self.download_modal
    }

    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        HomePage {
            this,
            mounted: false,
            generation: 0,
            featured: None,
            weekly: Vec::new(),
            hot: Vec::new(),
            hard_platinums: Vec::new(),
            scroll: ScrollHandle::new(),
            hero: Default::default(),
            hero_adding: false,
            weekly_carousel: Default::default(),
            trending_carousel: Default::default(),
            last_focus: None,
            menu: None,
            adding_catalog_key: None,
            favorite_loading: None,
            download_modal: DownloadGameModal::new(download_modal_access, "home-download-modal"),
            hero_download_modal: DownloadGameModal::new(
                hero_download_modal_access,
                "home-hero-download-modal",
            ),
            settings_modal: crate::big_picture::modals::game_settings::GameSettingsModal::new(
                settings_modal_access,
                settings_download_access,
                settings_explorer_access,
                "sidebar-modal-home-game-settings",
            ),
            pending: None,
            pending_motion: ModalMotion::new(),
            pending_submitting: false,
            challenge_overrides: HashMap::new(),
        }
    }

    /// The route left `/`: the page unmounts.
    pub fn unmount(&mut self) {
        if !self.mounted {
            return;
        }
        let this = self.this.clone();
        let generation = self.generation;
        *self = HomePage::new(this);
        self.generation = generation;
    }

    /// The page's mount: the four requests and a library refresh.
    fn mount(&mut self, cx: &mut Context<BigPicture>) {
        self.mounted = true;
        self.generation += 1;
        crate::big_picture::library::reload(cx);
        self.fetch("bp-home-featured", data::fetch_featured, |page, game| {
            page.featured = game
        });
        self.fetch(
            "bp-home-weekly",
            || data::fetch_category(CatalogueCategory::Weekly),
            |page, games| page.weekly = games,
        );
        self.fetch(
            "bp-home-hot",
            || data::fetch_category(CatalogueCategory::Hot),
            |page, games| page.hot = games,
        );
        self.fetch(
            "bp-home-hard-platinums",
            || data::fetch_category(CatalogueCategory::Achievements),
            |page, games| page.hard_platinums = games,
        );
    }

    fn fetch<T: Send + 'static>(
        &self,
        name: &str,
        work: impl FnOnce() -> T + Send + 'static,
        apply: fn(&mut HomePage, T),
    ) {
        let this = self.this.clone();
        let generation = self.generation;
        crate::ui_thread::spawn(name, work, move |value, cx| {
            let _ = this.update(cx, |root, cx| {
                let page = &mut root.pages.home;
                if page.mounted && page.generation == generation {
                    apply(page, value);
                    cx.notify();
                }
            });
        });
    }

    fn available_sections(&self) -> Vec<Section> {
        let mut sections = Vec::new();
        if self.featured.is_some() {
            sections.push(Section::Hero);
        }
        if !self.weekly.is_empty() {
            sections.push(Section::Weekly);
        }
        if !self.hot.is_empty() {
            sections.push(Section::Trending);
        }
        if !self.hard_platinums.is_empty() {
            sections.push(Section::Challenge);
        }
        sections
    }

    /// Opens the store game menu.
    fn open_menu(&mut self, game: HomeGame, at: (f32, f32), restore_focus_id: String) {
        self.menu = Some(CatalogMenu {
            game,
            at,
            restore_focus_id,
        });
        crate::big_picture::components::context_menu::opened();
    }

    /// Opens a card's menu (a carousel or challenge card) at `at`, giving the
    /// focus back to `item_id` when it closes.
    fn menu_opener(
        &self,
        game: &HomeGame,
        item_id: &str,
    ) -> std::rc::Rc<dyn Fn((f32, f32), &mut Window, &mut gpui::App)> {
        let this = self.this.clone();
        let game = game.clone();
        let item_id = item_id.to_string();
        std::rc::Rc::new(move |at, _window, cx| {
            let (game, item_id) = (game.clone(), item_id.clone());
            let _ = this.update(cx, |root, cx| {
                root.pages.home.open_menu(game, at, item_id);
                cx.notify();
            });
        })
    }

    /// Opens the menu's download modal, which unmounts on close and gives the
    /// focus back to the menu's opener.
    fn open_download_from_menu(&mut self, props: DownloadGame, cx: &mut Context<BigPicture>) {
        let restore = self.menu.as_ref().map(|m| m.restore_focus_id.clone());
        self.download_modal.open(props, cx);
        self.download_modal.on_close(true, restore);
    }

    /// Opens the game settings modal for the card's library game; closing
    /// gives the focus back to the menu's opener.
    fn open_settings_from_menu(&mut self, game: &LibraryGame, cx: &mut Context<BigPicture>) {
        let restore = self.menu.as_ref().map(|m| m.restore_focus_id.clone());
        self.settings_modal.open(game, cx);
        self.settings_modal.set_unmount_on_close(true);
        self.settings_modal.set_restore_focus(restore);
    }

    /// Adds the game to the favorites, or removes it.
    fn toggle_favorite(&mut self, game: &LibraryGame, cx: &mut Context<BigPicture>) {
        let id = game.id().to_string();
        self.favorite_loading = Some(id.clone());
        let (db, api) = (crate::app::db(), crate::app::api());
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        let favorite = !game.flag("favorite");
        let this = self.this.clone();
        let obj = game.0.to_object();
        let _ = cx;
        crate::ui_thread::spawn(
            "bp-home-favorite",
            move || {
                hydra_core::library_actions::set_favorite(&db, &api, &shop, &object_id, favorite)
                    .map_err(|error| log::error!("Failed to update favorites: {error}"))
                    .is_ok()
            },
            move |ok, cx| {
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                let _ = this.update(cx, |root, cx| {
                    use hydra_bp_data::helpers::library_toast::{ToastMutation, favorite_toast};
                    if ok {
                        let toast = favorite_toast(
                            &obj,
                            if favorite {
                                ToastMutation::Added
                            } else {
                                ToastMutation::Removed
                            },
                            None,
                        );
                        root.toast_show(
                            hydra_bp_data::toast::ToastType::Success,
                            toast.title,
                            hydra_bp_data::toast::ToastOptions {
                                message: Some(toast.message),
                                image_url: toast.image_url,
                                ..Default::default()
                            },
                            cx,
                        );
                    } else {
                        let title = obj
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        root.toast_show(
                            hydra_bp_data::toast::ToastType::Error,
                            "Failed to update favorites".into(),
                            hydra_bp_data::toast::ToastOptions {
                                message: Some(format!("{title} couldn't be updated right now.")),
                                ..Default::default()
                            },
                            cx,
                        );
                    }
                    let page = &mut root.pages.home;
                    if page.favorite_loading.as_deref() == Some(id.as_str()) {
                        page.favorite_loading = None;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Adds the game to the library and shows the "added" toast (the hero and
    /// the menu).
    fn add_to_library(&mut self, game: &HomeGame, from_hero: bool, color: Option<String>) {
        let key = game.key();
        if from_hero {
            self.hero_adding = true;
        } else {
            self.adding_catalog_key = Some(key);
        }
        let (shop, object_id, title) = (
            game.shop.clone(),
            game.object_id.clone(),
            game.title.clone(),
        );
        let obj = game.obj.clone();
        let this = self.this.clone();
        crate::ui_thread::spawn(
            "bp-home-add-to-library",
            move || {
                hydra_core::library_actions::add_to_library(
                    &crate::app::db(),
                    &crate::app::api(),
                    &shop,
                    &object_id,
                    &title,
                    None,
                )
            },
            move |result, cx| {
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                let _ = this.update(cx, |root, cx| {
                    match result {
                        Ok(_) => {
                            use hydra_bp_data::helpers::library_toast::{
                                ToastMutation, library_toast,
                            };
                            let toast = library_toast(&obj, ToastMutation::Added, color);
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Success,
                                toast.title,
                                hydra_bp_data::toast::ToastOptions {
                                    message: Some(toast.message),
                                    image_url: toast.image_url,
                                    color: toast.color,
                                    ..Default::default()
                                },
                                cx,
                            );
                        }
                        Err(error) => {
                            log::error!("Failed to add game to library: {error}");
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Error,
                                crate::app::tr("game_details.failed_add_to_library").into(),
                                Default::default(),
                                cx,
                            );
                        }
                    }
                    let page = &mut root.pages.home;
                    if from_hero {
                        page.hero_adding = false;
                    } else {
                        page.adding_catalog_key = None;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Asks to remove the game's files, or the game from the library.
    fn request_pending(&mut self, game: &LibraryGame, remove_files: bool) {
        self.pending = Some(Pending {
            remove_files,
            game: game.clone(),
            restore_focus_id: self.menu.as_ref().map(|m| m.restore_focus_id.clone()),
            archive: (remove_files
                && crate::big_picture::layout::sidebar::keeps_source_archive(game))
            .then_some(false),
        });
        self.pending_submitting = false;
        self.pending_motion = ModalMotion::new();
        self.pending_motion.set_visible(true, Instant::now());
    }

    /// Closes the pending action's confirmation.
    fn close_pending(&mut self, window: &mut Window) {
        let Some(action) = self.pending.take() else {
            return;
        };
        self.pending_submitting = false;
        if let Some(id) = action.restore_focus_id {
            nav::request_focus_when_available(&id, window);
        }
    }

    /// Runs the pending action.
    fn confirm_pending(&mut self) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        if self.pending_submitting {
            return;
        }
        self.pending_submitting = true;
        let this = self.this.clone();
        let remove_files = action.remove_files;
        let removed = action.game.clone();
        let title = action.game.title().to_string();
        crate::big_picture::layout::sidebar::execute_pending_action(
            &action.game,
            remove_files,
            action.archive == Some(true),
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    match result {
                        Ok(()) => {
                            if !remove_files {
                                let (toast_title, options) =
                                    crate::big_picture::layout::sidebar::removed_toast(&removed);
                                root.toast_show(
                                    hydra_bp_data::toast::ToastType::Success,
                                    toast_title,
                                    options,
                                    cx,
                                );
                            }
                            let page = &mut root.pages.home;
                            let restore = page.pending.take().and_then(|a| {
                                a.remove_files.then_some(a.restore_focus_id).flatten()
                            });
                            page.pending_submitting = false;
                            if let Some(id) = restore {
                                cx.defer(move |cx| {
                                    if let Some(window) = crate::big_picture::window() {
                                        let _ = window.update(cx, |_, window, _| {
                                            nav::request_focus_when_available(&id, window);
                                        });
                                    }
                                });
                            }
                        }
                        Err(error) => {
                            log::error!("Failed to execute library action: {error}");
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Error,
                                "Failed to update library".into(),
                                hydra_bp_data::toast::ToastOptions {
                                    message: Some(title.clone()),
                                    ..Default::default()
                                },
                                cx,
                            );
                            root.pages.home.pending_submitting = false;
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The page for `/`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        art::begin_frame();
        if !self.mounted {
            self.mount(cx);
        }
        let viewport = window.viewport_size();
        // the content area (the window less the sidebar spacer)
        let page_w = (f32::from(viewport.width) - 88.).max(1.);
        // the carousels and the challenge section: 64px sides
        let inner_w = (page_w - 2. * theme::spacing(16.)).max(1.);
        let library = crate::big_picture::library::games();

        // the hero's effect: focusing one of its actions shows it whole
        let focus = nav::current_focus_id().or_else(|| self.last_focus.clone());
        if focus != self.last_focus {
            if focus.as_deref().is_some_and(hero::is_action) {
                nav::scroll::animate(
                    SCROLL_ID,
                    hydra_bp_nav::auto_scroll::ScrollOffsets { left: 0., top: 0. },
                    window,
                );
            }
            self.last_focus = focus;
        }

        let sections = self.available_sections();
        let region_target =
            |section: Section, entry: FocusDirection| -> Option<FocusOverrideTarget> {
                let region = match section {
                    Section::Hero => return None,
                    Section::Weekly => WEEKLY_GAMES_CAROUSEL_REGION_ID,
                    Section::Trending => TRENDING_GAMES_CAROUSEL_REGION_ID,
                    Section::Challenge => HARD_PLATINUMS_GRID_REGION_ID,
                };
                Some(FocusOverrideTarget::Region {
                    region_id: region.into(),
                    entry_direction: Some(entry),
                    initial_focus_id: None,
                    prefer_remembered_focus: None,
                })
            };
        let next_below = |section: Section| {
            let index = sections.iter().position(|s| *s == section)?;
            let next = *sections.get(index + 1)?;
            region_target(next, FocusDirection::Right)
        };
        let hero_actions_target = FocusOverrideTarget::Region {
            region_id: hero::ACTIONS_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Right),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        };
        let previous_above = |section: Section| -> FocusOverrideTarget {
            let index = sections.iter().position(|s| *s == section);
            let previous = match index {
                Some(i) if i > 0 => sections[i - 1],
                _ => Section::Hero,
            };
            region_target(previous, FocusDirection::Right).unwrap_or(hero_actions_target.clone())
        };

        let this = self.this.clone();
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(PAGE_REGION_ID).scope(|| {
                // the hero
                let hero = self.featured.clone().map(|game| {
                    let state = hydra_bp_data::helpers::library_game_state::library_game_state(
                        &library,
                        &game.shop,
                        &game.object_id,
                    );
                    let down = sections
                        .iter()
                        .find(|s| **s != Section::Hero)
                        .and_then(|s| region_target(*s, FocusDirection::Right));
                    let up = FocusOverrideTarget::Region {
                        region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
                        entry_direction: Some(FocusDirection::Down),
                        initial_focus_id: None,
                        prefer_remembered_focus: None,
                    };
                    let open = navigate_handler(hydra_bp_data::helpers::game::game_details_path(
                        &game.shop,
                        &game.object_id,
                        Some(&game.title),
                    ));
                    // the hero's Launch Game / Download Game
                    let download_or_play = {
                        let library_game = state.library_game.clone();
                        let props = download_props(&game.obj);
                        let this = this.clone();
                        Handler::new(move |_, cx| match &library_game {
                            Some(lg) if hydra_bp_data::library_page::is_playable(lg) => {
                                crate::big_picture::layout::sidebar::launch_library_game(lg, cx)
                            }
                            _ => {
                                let props = props.clone();
                                let _ = this.update(cx, |root, cx| {
                                    let modal = &mut root.pages.home.hero_download_modal;
                                    modal.open(props, cx);
                                    modal.on_close(false, None);
                                });
                            }
                        })
                    };
                    let (element, dominant) = hero::render(
                        &mut self.hero,
                        hero::HeroProps {
                            game: &game,
                            library_game: state.library_game.as_ref(),
                            down,
                            up,
                            adding: self.hero_adding,
                            on_open: open,
                            on_download_or_play: download_or_play,
                            on_add_to_library: {
                                let game = game.clone();
                                page_handler(&this, move |page, _, _| {
                                    if !page.hero_adding {
                                        page.add_to_library(&game, true, None);
                                    }
                                })
                            },
                        },
                        page_w,
                        window,
                    );
                    let _ = dominant;
                    element
                });

                let weekly = self.render_carousel(
                    "Popular on Hydra",
                    CardVariant::Vertical,
                    WEEKLY_GAMES_CAROUSEL_REGION_ID,
                    Section::Weekly,
                    &hero_actions_target,
                    next_below(Section::Weekly),
                    inner_w,
                    window,
                );
                let trending = self.render_carousel(
                    "Trending Right Now",
                    CardVariant::Horizontal,
                    TRENDING_GAMES_CAROUSEL_REGION_ID,
                    Section::Trending,
                    &previous_above(Section::Trending),
                    next_below(Section::Trending),
                    inner_w,
                    window,
                );
                let challenge = (!self.hard_platinums.is_empty()).then(|| {
                    let up = match previous_above(Section::Challenge) {
                        FocusOverrideTarget::Region { region_id, .. } => region_id,
                        _ => hero::ACTIONS_REGION_ID.into(),
                    };
                    self.render_challenge(&up, inner_w, window)
                });

                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .w(px(page_w))
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .children(hero)
                    .children(weekly)
                    .children(trending)
                    .children(challenge)
                    .into_any_element()
            })
        });

        let menu = self.render_menu(window, cx);
        let download_modal = self.download_modal.render(window, cx);
        let hero_download_modal = self.hero_download_modal.render(window, cx);
        // the game settings modal: the record of the game it was opened for
        // (drawn in the layer)
        let settings_game = self.settings_modal.visible().then(|| {
            crate::big_picture::library::with_store(|s| {
                s.download_library()
                    .iter()
                    .find(|g| self.settings_modal.is_for(g))
                    .cloned()
            })
        });
        let settings_modal =
            self.settings_modal
                .render(settings_game.flatten().as_ref(), window, cx);
        let pending = self.render_pending(window);
        art::end_frame(window);

        // the page, its top pulled up by the header's height; the scroll box
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("home-page")
                                    .size_full()
                                    // the page's own background, in the scrolled layer, so the row
                                    // titles on it are LCD
                                    .bg(theme::background())
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .child(content),
                            ),
                    ),
            )
            .children(menu)
            .children(download_modal)
            .children(hero_download_modal)
            .children(settings_modal)
            .children(pending)
            .into_any_element()
    }

    /// A focus carousel of the page (nothing without games).
    #[allow(clippy::too_many_arguments)]
    fn render_carousel(
        &mut self,
        title: &str,
        variant: CardVariant,
        region_id: &str,
        section: Section,
        up: &FocusOverrideTarget,
        down: Option<FocusOverrideTarget>,
        width: f32,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let games = match section {
            Section::Weekly => &self.weekly,
            _ => &self.hot,
        };
        if games.is_empty() {
            return None;
        }
        let count = games.len();
        let items: Vec<CarouselItem> = games
            .iter()
            .enumerate()
            .map(|(index, game)| {
                let item_id = match section {
                    Section::Weekly => weekly_item_id(game),
                    _ => trending_item_id(game),
                };
                // the weekly / hot carousel's navigation overrides
                let mut overrides = FocusOverrides::new();
                if index == 0 {
                    overrides.set(
                        FocusDirection::Left,
                        Some(nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME)),
                    );
                }
                if index + 1 == count {
                    overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
                }
                overrides.set(FocusDirection::Up, Some(up.clone()));
                if let Some(down) = &down {
                    overrides.set(FocusDirection::Down, Some(down.clone()));
                }
                let image_url = match variant {
                    CardVariant::Vertical => {
                        hydra_bp_data::helpers::image::game_cover_image_source(&game.obj)
                    }
                    CardVariant::Horizontal => {
                        hydra_bp_data::helpers::image::game_landscape_image_source(&game.obj)
                    }
                };
                CarouselItem {
                    item_id: item_id.clone(),
                    title: game.title.clone().into(),
                    image_url,
                    download_source_count: game.download_sources.len(),
                    overrides,
                    on_activate: navigate_handler(hydra_bp_data::helpers::game::game_details_path(
                        &game.shop,
                        &game.object_id,
                        Some(&game.title),
                    )),
                    on_context_menu: Some(self.menu_opener(game, &item_id)),
                }
            })
            .collect();
        let state = match section {
            Section::Weekly => &mut self.weekly_carousel,
            _ => &mut self.trending_carousel,
        };
        let carousel = FocusCarousel {
            title: Some(crate::big_picture::components::exact(title)),
            region_id: region_id.to_string(),
            variant,
            card_width: variant.card_width(),
            width,
            show_right_fade: true,
            items: CarouselItems::Few(items),
            access: match section {
                Section::Weekly => weekly_access,
                _ => trending_access,
            },
        }
        .render(state, window);
        // the carousel's padding: 0 64px 64px
        Some(
            div()
                .px(px(theme::spacing(16.)))
                .pb(px(theme::spacing(16.)))
                .child(carousel)
                .into_any_element(),
        )
    }

    /// The challenge section: the title and the grid.
    fn render_challenge(&mut self, up_region: &str, width: f32, window: &mut Window) -> AnyElement {
        // the challenge grid's navigation: rows of the measured items
        let ids: Vec<String> = self.hard_platinums.iter().map(challenge_item_id).collect();
        self.challenge_overrides = challenge_overrides(&ids, up_region);
        // two equal columns; 3 columns at 2560x1440 and up
        let viewport = window.viewport_size();
        let columns = if f32::from(viewport.width) >= 2560. && f32::from(viewport.height) >= 1440. {
            3.
        } else {
            2.
        };
        let column_w = ((width - GRID_COLUMN_GAP * (columns - 1.)) / columns).max(0.);
        let (cover_w, cover_h) = ChallengeGameCard::cover_size();
        let this = self.this.clone();
        let grid = Group::grid(HARD_PLATINUMS_GRID_REGION_ID).scope(|| {
            let cards: Vec<AnyElement> = self
                .hard_platinums
                .clone()
                .into_iter()
                .map(|game| {
                    let item_id = challenge_item_id(&game);
                    let open = navigate_handler(hydra_bp_data::helpers::game::game_details_path(
                        &game.shop,
                        &game.object_id,
                        Some(&game.title),
                    ));
                    let opener = self.menu_opener(&game, &item_id);
                    let mut actions = ItemActions {
                        primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(
                            open.clone(),
                        ),
                        ..Default::default()
                    };
                    {
                        let opener = opener.clone();
                        let target = item_id.clone();
                        actions.press.y = Some(Handler::new(move |window, cx| {
                            if let Some(bounds) = nav::item_bounds(&target) {
                                let center = bounds.center();
                                opener((f32::from(center.x), f32::from(center.y)), window, cx);
                            }
                        }));
                    }
                    let cover =
                        match hydra_bp_data::helpers::image::game_landscape_image_source(&game.obj)
                            .filter(|u| !u.is_empty())
                        {
                            None => Cover::Placeholder,
                            // the cover sits inside the card's 1px border
                            Some(url) => match cover_art_at(
                                &url,
                                cover_w,
                                cover_h,
                                window,
                                nav::item_bounds(&item_id).map(|b| {
                                    (f32::from(b.origin.x) + 1., f32::from(b.origin.y) + 1.)
                                }),
                            ) {
                                art::Art::Ready { image, .. } => Cover::Image(image),
                                _ => Cover::Loading,
                            },
                        };
                    let card =
                        ChallengeGameCard::new(format!("{item_id}-card"), game.title.clone())
                            .cover(cover)
                            .genres(game.genres.clone())
                            .download_sources(game.download_sources.clone())
                            .lit(nav::is_focus_visible(&item_id))
                            .focus_visible(nav::is_focus_visible(&item_id))
                            .render(window);
                    let mut item = FocusItem::new(item_id.clone())
                        .actions(actions)
                        .on_click(open);
                    if let Some(overrides) = self.challenge_overrides.get(&item_id) {
                        item = item.navigation_overrides(overrides.clone());
                    }
                    item.wrap(
                        div()
                            .id(SharedString::from(item_id.clone()))
                            .relative()
                            .w(px(column_w))
                            .min_w_0()
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                cx.stop_propagation();
                                opener(
                                    (f32::from(event.position.x), f32::from(event.position.y)),
                                    window,
                                    cx,
                                );
                            })
                            .child(card),
                    )
                    .into_any_element()
                })
                .collect();
            div()
                .relative()
                .flex()
                .flex_wrap()
                .gap_x(px(GRID_COLUMN_GAP))
                .gap_y(px(GRID_ROW_GAP))
                .w(px(width))
                .child(nav::elements::region_probe(HARD_PLATINUMS_GRID_REGION_ID))
                .children(cards)
                .into_any_element()
        });
        let _ = this;
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(5.)))
            .px(px(theme::spacing(16.)))
            .pb(px(theme::spacing(16.)))
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(26.4))
                    .text_color(theme::text())
                    .child(crate::big_picture::components::exact(
                        "Challenge yourself: Hard platinums",
                    )),
            )
            .child(grid)
            .into_any_element()
    }

    /// The context menu for the store game the menu opened on.
    fn render_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        let menu = self.menu.clone()?;
        let this = self.this.clone();
        let target = menu.game.clone();
        let library = crate::big_picture::library::games();
        let presentation = hydra_bp_data::library::find_library_game_presentation(
            &library,
            &target.shop,
            &target.object_id,
            &[],
        );
        let view_achievements = navigate_handler(
            hydra_bp_data::helpers::game::game_achievements_path(&target.shop, &target.object_id),
        );
        let items = match presentation {
            Some(presentation) => {
                let game = hydra_bp_data::library::operational_game(&presentation).clone();
                let with_game =
                    |f: fn(&mut HomePage, &LibraryGame, &mut Window, &mut Context<BigPicture>)| {
                        let game = game.clone();
                        page_handler(&this, move |page, window, cx| f(page, &game, window, cx))
                    };
                library_game_items(
                    &game,
                    LibraryMenuHandlers {
                        // launches a playable game, else opens the download modal
                        launch_or_download: with_game(|page, game, _, cx| {
                            if hydra_bp_data::library_page::is_playable(game) {
                                crate::big_picture::layout::sidebar::launch_library_game(game, cx);
                            } else {
                                page.open_download_from_menu(download_props(&game.0), cx);
                            }
                        }),
                        toggle_favorite: with_game(|page, game, _, cx| {
                            page.toggle_favorite(game, cx)
                        }),
                        view_achievements: Some(view_achievements),
                        share: None,
                        collection: None,
                        conceal: None,
                        // Options: the game settings modal
                        options: Some(with_game(|page, game, _, cx| {
                            page.open_settings_from_menu(game, cx)
                        })),
                        uninstall: Some(with_game(|page, game, _, _| {
                            page.request_pending(game, true)
                        })),
                        remove_from_library: Some(with_game(|page, game, _, _| {
                            page.request_pending(game, false)
                        })),
                    },
                    self.favorite_loading.as_deref() == Some(game.id()),
                )
            }
            None => {
                let can_add = target.shop != "custom";
                let key = target.key();
                catalog_game_items(CatalogMenuArgs {
                    can_add_to_library: can_add,
                    adding_to_library: self.adding_catalog_key.as_deref() == Some(key.as_str()),
                    achievement_count: target
                        .obj
                        .get("achievementCount")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.),
                    open_download_options: {
                        let props = download_props(&target.obj);
                        page_handler(&this, move |page, _, cx| {
                            page.open_download_from_menu(props.clone(), cx)
                        })
                    },
                    add_to_library: {
                        let game = target.clone();
                        page_handler(&this, move |page, _, _| {
                            page.add_to_library(&game, false, None)
                        })
                    },
                    view_achievements,
                    share: {
                        let (shop, object_id) = (target.shop.clone(), target.object_id.clone());
                        Handler::new(move |_, _| {
                            if shop == "steam" {
                                crate::services::checkout::open_external(&format!(
                                    "https://store.steampowered.com/app/{object_id}/"
                                ));
                            } else {
                                log::info!(
                                    "Big Picture catalog context menu share {object_id} {shop}"
                                );
                            }
                        })
                    },
                })
            }
        };
        if items.is_empty() {
            return None;
        }
        let _ = cx;
        let close = page_handler(&this, |page, _, _| page.menu = None);
        Some(
            ContextMenu {
                key: "home-catalog".into(),
                items,
                position: menu.at,
                on_close: close,
                restore_focus_id: Some(menu.restore_focus_id),
            }
            .render(window),
        )
    }

    /// The pending action's confirmation modal.
    fn render_pending(&mut self, window: &mut Window) -> Option<AnyElement> {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        let action = self.pending.clone()?;
        let this = self.this.clone();
        let title = action.game.title().to_string();
        let modal = ConfirmationModal {
            layer_id: "home-pending-action-confirmation".into(),
            title: if action.remove_files {
                "Remove downloaded files?".into()
            } else {
                "Remove from library?".into()
            },
            description: if action.remove_files {
                "This deletes the downloaded game files from disk.".into()
            } else {
                format!("Remove {title} from your library. Downloaded files will not be deleted.")
                    .into()
            },
            confirm_label: if action.remove_files {
                "Remove files".into()
            } else {
                "Remove".into()
            },
            cancel_label: "Cancel".into(),
            on_close: page_handler(&this, |page, window, _| page.close_pending(window)),
            on_confirm: page_handler(&this, |page, _, _| page.confirm_pending()),
            loading: self.pending_submitting,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render_with_source_archive(
            &self.pending_motion,
            action.archive.map(|checked| {
                let this = this.clone();
                confirmation::SourceArchiveOption {
                    checked,
                    on_change: std::rc::Rc::new(move |checked, _, cx| {
                        let _ = this.update(cx, |root, cx| {
                            if let Some(action) = &mut root.pages.home.pending {
                                action.archive = Some(checked);
                            }
                            cx.notify();
                        });
                    }),
                }
            }),
            window,
        )?;
        crate::big_picture::components::modal::layer_portal(modal);
        None
    }
}

/// The challenge grid's navigation overrides from the items' last
/// measured rectangles (none before the first layout).
fn challenge_overrides(ids: &[String], up_region: &str) -> HashMap<String, FocusOverrides> {
    struct Item {
        id: String,
        top: f64,
        left: f64,
        center_x: f64,
    }
    let items: Vec<Item> = ids
        .iter()
        .filter_map(|id| {
            let b = nav::item_bounds(id)?;
            Some(Item {
                id: id.clone(),
                top: f64::from(f32::from(b.origin.y)),
                left: f64::from(f32::from(b.origin.x)),
                center_x: f64::from(f32::from(b.origin.x) + f32::from(b.size.width) / 2.),
            })
        })
        .collect();
    let rows = hydra_bp_nav::helpers::group_items_into_rows(items, |i| i.top, |i| i.left);
    let mut map = HashMap::new();
    for (row_index, row) in rows.iter().enumerate() {
        for (index, item) in row.iter().enumerate() {
            let mut overrides = FocusOverrides::new();
            if index > 0 {
                overrides.set(
                    FocusDirection::Left,
                    Some(FocusOverrideTarget::item(row[index - 1].id.clone())),
                );
            }
            overrides.set(
                FocusDirection::Right,
                Some(match row.get(index + 1) {
                    Some(right) => FocusOverrideTarget::item(right.id.clone()),
                    None => FocusOverrideTarget::Block,
                }),
            );
            let closest = |row: Option<&Vec<Item>>| {
                row.and_then(|row| {
                    hydra_bp_nav::helpers::get_closest_item_by_center_x(row, item.center_x, |i| {
                        i.center_x
                    })
                    .map(|i| i.id.clone())
                })
            };
            let up = if row_index > 0 {
                closest(rows.get(row_index - 1))
            } else {
                None
            };
            overrides.set(
                FocusDirection::Up,
                Some(match up {
                    Some(id) => FocusOverrideTarget::item(id),
                    None => FocusOverrideTarget::Region {
                        region_id: up_region.into(),
                        entry_direction: Some(FocusDirection::Down),
                        initial_focus_id: None,
                        prefer_remembered_focus: None,
                    },
                }),
            );
            overrides.set(
                FocusDirection::Down,
                Some(match closest(rows.get(row_index + 1)) {
                    Some(id) => FocusOverrideTarget::item(id),
                    None => FocusOverrideTarget::Block,
                }),
            );
            map.insert(item.id.clone(), overrides);
        }
    }
    map
}
