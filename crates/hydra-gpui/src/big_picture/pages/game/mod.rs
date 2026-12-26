//! The game page.
//!
//! Slices: the frame, the hero and the playtime bar (here and `hero.rs`),
//! the main column (`media.rs`, `description.rs`, `similar.rs`), the
//! sidebar (`sidebar.rs`) and the modals (game settings, cloud save,
//! download, executable picker, disc selection). Not here yet
//! (TODO(core)): the store selection.
//!
//! Data: `hydra_bp_data::game_details` (the derived view on the shell's
//! download library) and the main window's fetchers (`game::data`,
//! `game::classics_data`): the shop details (raw, as the API answers
//! them), the assets with the artwork selection, stats, HowLongToBeat,
//! ProtonDB, similar games, achievements. Reads only.

mod description;
mod hero;
pub(in crate::big_picture) mod local_sidebar;
mod media;
pub(crate) mod media_viewer;
mod my_screenshots;
mod reviews;
mod screenshots_modal;
mod sidebar;
mod similar;

use std::time::Duration;

use futures::StreamExt;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::game_details::{self as details, GameDetailsInput, GameDetailsView, Identity};
use hydra_bp_data::running_games::RunningGamesStore;
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::super::app::BigPicture;
use super::library::art;
use super::library::hero::HeroState;
use crate::big_picture::components::exact;
use crate::big_picture::modals::blocked_launch;
use crate::big_picture::modals::disc_selection::{self, DiscSelectionModal, DiscSelectionProps};
use crate::big_picture::modals::download_game::{DownloadGame, DownloadGameModal};
use crate::big_picture::modals::game_settings::{GameSettingsModal, cloud_modals};
use crate::big_picture::nav::{self, elements::Group, layout as nav_ids};
use crate::big_picture::theme;
use crate::game::data as game_data;
use crate::game::epic_update::{self, EpicHero, EpicUpdate};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget};

/// The page's navigation ids.
pub(super) mod ids {
    pub const PAGE_REGION_ID: &str = "game-page";
    pub const HERO_ACTIONS_REGION_ID: &str = "game-hero-actions";
    pub const HERO_PRIMARY_ACTION_ID: &str = "game-hero-primary-action";
    pub const HERO_DOWNLOAD_OPTIONS_ID: &str = "game-hero-download-options";
    pub const HERO_OPEN_SETTINGS_ID: &str = "game-hero-open-settings";
    pub const HERO_OPEN_CLOUD_SAVE_ID: &str = "game-hero-open-cloud-save";
    pub const HERO_TOGGLE_FAVORITE_ID: &str = "game-hero-toggle-favorite";
    pub const MEDIA_CAROUSEL_REGION_ID: &str = "game-media-carousel";
    pub const SIDEBAR_STATS_ID: &str = "game-sidebar-stats";
}

/// `HYDRA_BP_DEV_OPEN=<name>`: a test opens a state that only a press
/// reaches. Honoured only in test mode (`hydra_core::test_mode`).
pub(crate) fn dev_open(name: &str) -> bool {
    hydra_core::test_mode::account_writes_blocked()
        && std::env::var("HYDRA_BP_DEV_OPEN").is_ok_and(|v| v == name)
}

/// The running games: the main app's process watcher sessions
/// (`services::games`). The watcher is never built in test mode, so a test
/// stands a game in with `HYDRA_BP_STUB_RUNNING=<shop:objectId>[,..]` (test
/// mode only; a 25 minute session).
pub(crate) fn running_games() -> RunningGamesStore {
    use hydra_bp_data::running_games::RunningGame;
    let mut games: Vec<RunningGame> = crate::services::games::running_sessions()
        .into_iter()
        .map(|(id, ms)| RunningGame {
            id,
            session_duration_in_millis: ms as f64,
        })
        .collect();
    if hydra_core::test_mode::account_writes_blocked()
        && let Ok(stub) = std::env::var("HYDRA_BP_STUB_RUNNING")
    {
        games.extend(
            stub.split(',')
                .filter(|id| !id.trim().is_empty())
                .map(|id| RunningGame {
                    id: id.trim().to_string(),
                    session_duration_in_millis: 25. * 60_000.,
                }),
        );
    }
    let mut store = RunningGamesStore::default();
    store.set_running_games(games);
    store
}

/// The page's scroll box.
const SCROLL_ID: &str = "page";
/// The sidebar's width.
const SIDEBAR_W: f32 = 500.;
/// The press that opened the page counts this long after it.
const OPENING_PRESS: std::time::Duration = std::time::Duration::from_millis(100);

/// What one route's loads answered.
struct Data {
    route: Identity,
    generation: u64,
    /// The shop details (raw), once answered.
    details: Option<Obj>,
    details_done: bool,
    nsfw_checked: bool,
    /// The assets with the artwork selection.
    assets: Option<Obj>,
    assets_done: bool,
    stats: Option<game_data::Stats>,
    hltb: Option<Vec<game_data::Hltb>>,
    protondb: Option<Option<game_data::ProtonDb>>,
    achievements: Option<Vec<hydra_core::achievements::Achievement>>,
    similar: Option<Vec<game_data::Similar>>,
    /// The description's sections, once the details answered.
    sections: Option<Vec<Vec<hydra_bp_data::description::Node>>>,
    /// The first page of reviews and their total.
    reviews: Option<(Vec<hydra_core::reviews::Review>, i64)>,
    /// The reviews' paging and votes in flight.
    reviews_more: reviews::More,
    /// My Screenshots' feeds.
    my_screenshots: my_screenshots::MyScreenshots,
}

/// Where a review's notification leads.
struct GoToReviews {
    review: Option<String>,
    /// A press after this cancels the jump.
    since: std::time::Instant,
}

pub struct GamePage {
    #[allow(dead_code)]
    this: WeakEntity<BigPicture>,
    scroll: ScrollHandle,
    hero: HeroState,
    data: Option<Data>,
    generation: u64,
    /// The game the cloud save state was opened for.
    cloud_game: Option<Identity>,
    cloud_poll: bool,
    /// The question of a launch the cloud saves stopped, until the game's
    /// cloud saves are ready to show it.
    pub(in crate::big_picture) blocked_launch: Option<blocked_launch::Link>,
    /// The Epic build's update check, and what the hero showed for it.
    epic_update: EpicUpdate,
    epic_hero: Option<EpicHero>,
    title: Option<String>,
    /// The reviews get the focus once they are loaded.
    go_to_reviews: Option<GoToReviews>,
    last_focus: Option<String>,
    /// The main column's last focused item.
    last_main_focus: Option<String>,
    carousel: media::Carousel,
    similar_state: similar::SimilarState,
    /// The requirements' tab: recommended.
    recommended: bool,
    /// The download modal.
    download_modal: DownloadGameModal,
    /// The game settings modal.
    settings_modal: GameSettingsModal,
    /// The cloud save modal (the hero's cloud button).
    pub(in crate::big_picture) cloud_modal:
        crate::big_picture::modals::game_settings::cloud::HeroModal,
    /// The disc selection modal, for LaunchBox games.
    disc_modal: DiscSelectionModal,
    nsfw_motion: crate::big_picture::components::modal::ModalMotion,
    /// A `HYDRA_BP_DEV_OPEN` state was opened once (tests).
    dev_opened: bool,
    /// The executable picker's file explorer, also the cloud save path
    /// approval's (`cloud_modals.rs`).
    pub(in crate::big_picture) picker_explorer:
        crate::big_picture::modals::file_explorer::FileExplorerModal,
    /// The screenshots modal (My Screenshots' View all).
    shots_modal: screenshots_modal::ScreenshotsModal,
    /// The description's stick scrolling and focus effects.
    desc: description::DescriptionScroll,
    /// The description's video clips (the main window's player).
    pub(in crate::big_picture) desc_clips: crate::game::desc_clip::DescClips,
    /// The page's scroll top the last render laid out with.
    layout_offset: f32,
}

/// A focus region's entry from `direction`, remembered focus first.
fn region_entry(region_id: &str, direction: FocusDirection) -> FocusOverrideTarget {
    FocusOverrideTarget::Region {
        region_id: region_id.to_string(),
        entry_direction: Some(direction),
        initial_focus_id: None,
        prefer_remembered_focus: Some(true),
    }
}

/// The navigation targets between the page's sections, from what the page
/// has (media, a description, similar games, comments).
struct Targets {
    has_media: bool,
    description: Option<FocusOverrideTarget>,
    description_bottom: Option<FocusOverrideTarget>,
    similar: Option<FocusOverrideTarget>,
    comments: Option<FocusOverrideTarget>,
}

impl Targets {
    fn new(has_media: bool, has_description: bool, has_similar: bool, has_comments: bool) -> Self {
        Targets {
            has_media,
            description: has_description.then(|| nav::get_item_focus_target(description::BODY_ID)),
            description_bottom: has_description
                .then(|| nav::get_item_focus_target(description::BOTTOM_ENTRY_ID)),
            similar: has_similar.then(|| region_entry(similar::REGION_ID, FocusDirection::Down)),
            comments: has_comments
                .then(|| region_entry(reviews::ACTION_ROWS_REGION_ID, FocusDirection::Down)),
        }
    }

    fn hero_actions_left() -> FocusOverrideTarget {
        region_entry(ids::HERO_ACTIONS_REGION_ID, FocusDirection::Left)
    }

    /// The sidebar's return target into the main column: its last focused
    /// item (the description body only while at least half of it shows), else
    /// the carousel (its remembered item stands for the active media item),
    /// else the hero's actions.
    fn main_return(
        &self,
        last_main: Option<&str>,
        description_visible: bool,
    ) -> FocusOverrideTarget {
        match last_main {
            Some(id) if id != description::BODY_ID => return nav::get_item_focus_target(id),
            Some(id) if description_visible => return nav::get_item_focus_target(id),
            _ => {}
        }
        if self.has_media {
            return region_entry(ids::MEDIA_CAROUSEL_REGION_ID, FocusDirection::Left);
        }
        Self::hero_actions_left()
    }

    /// The next content's entry: the description, else the similar games, else
    /// the comments.
    fn next_content(&self) -> Option<FocusOverrideTarget> {
        self.description
            .clone()
            .or_else(|| self.similar.clone())
            .or_else(|| self.comments.clone())
    }

    /// The content below the hero (the carousel stands for the active media
    /// item: its remembered item).
    fn below_hero(&self) -> FocusOverrideTarget {
        if self.has_media {
            return region_entry(ids::MEDIA_CAROUSEL_REGION_ID, FocusDirection::Down);
        }
        self.next_content().unwrap_or(FocusOverrideTarget::Block)
    }

    /// Where up leads from the description body.
    fn description_up(&self) -> FocusOverrideTarget {
        if self.has_media {
            region_entry(ids::MEDIA_CAROUSEL_REGION_ID, FocusDirection::Up)
        } else {
            region_entry(ids::HERO_ACTIONS_REGION_ID, FocusDirection::Up)
        }
    }

    /// Where up leads from the comments.
    fn comments_top(&self) -> FocusOverrideTarget {
        if self.similar.is_some() {
            return region_entry(similar::REGION_ID, FocusDirection::Up);
        }
        if let Some(bottom) = &self.description_bottom {
            return bottom.clone();
        }
        if self.has_media {
            return self.below_hero();
        }
        Self::hero_actions_left()
    }

    /// Where up leads from the similar games.
    fn similar_top(&self) -> FocusOverrideTarget {
        if let Some(bottom) = &self.description_bottom {
            return bottom.clone();
        }
        if self.has_media {
            return region_entry(ids::MEDIA_CAROUSEL_REGION_ID, FocusDirection::Up);
        }
        Self::hero_actions_left()
    }
}

/// The description body's direction actions while it has the focus: up /
/// down step the page until the description's edge shows, then leave;
/// left to Home, right to the sidebar's stats.
fn description_actions(
    up: FocusOverrideTarget,
    down: Option<FocusOverrideTarget>,
) -> nav::ScreenActionSet {
    use hydra_bp_nav::screen_actions::ScreenActionDefinition as Def;
    let vertical = |down: bool, leave: Option<FocusOverrideTarget>| {
        Some(Def::Handler(nav::Handler::new(move |window, cx| {
            let Some(root) = crate::big_picture::root() else {
                return;
            };
            let moved = root.update(cx, |root, cx| {
                let page = &mut root.pages.game;
                let bounds = description::Bounds::of(&page.scroll, page.layout_offset);
                let moved = description::step(&mut page.desc, bounds, down, &page.scroll, window);
                if moved {
                    cx.notify();
                }
                moved
            });
            if !moved && let Some(target) = &leave {
                description::focus_target(target, window);
            }
        })))
    };
    let mut actions = nav::ScreenActionSet::default();
    actions.direction.up = vertical(false, Some(up));
    actions.direction.down = vertical(true, down);
    actions.direction.left = Some(Def::Handler(nav::Handler::new(|window, _| {
        nav::set_focus(nav_ids::sidebar_item_ids::HOME, window);
    })));
    actions.direction.right = Some(Def::Handler(nav::Handler::new(|window, _| {
        nav::set_focus(ids::SIDEBAR_STATS_ID, window);
    })));
    actions
}

/// Where the focus is, for the description body's focus effect.
fn focus_came() -> description::Came {
    if nav::focus_within_region(reviews::ACTION_ROWS_REGION_ID)
        || nav::focus_within_region(similar::REGION_ID)
    {
        description::Came::Below
    } else if nav::focus_within_region(sidebar::REGION_ID)
        || nav::focus_within_region(nav_ids::BIG_PICTURE_SIDEBAR_REGION_ID)
    {
        description::Came::Sidebar
    } else {
        description::Came::Elsewhere
    }
}

impl GamePage {
    pub(in crate::big_picture) fn achievements_updated(
        &mut self,
        shop: &str,
        object_id: &str,
        list: &[hydra_core::achievements::Achievement],
    ) -> bool {
        match self
            .data
            .as_mut()
            .filter(|d| d.route.shop == shop && d.route.object_id == object_id)
        {
            Some(data) => {
                data.achievements = Some(list.to_vec());
                true
            }
            None => false,
        }
    }

    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        GamePage {
            this,
            scroll: ScrollHandle::new(),
            hero: HeroState::default(),
            data: None,
            generation: 0,
            cloud_game: None,
            cloud_poll: false,
            blocked_launch: None,
            epic_update: Default::default(),
            epic_hero: None,
            title: None,
            go_to_reviews: None,
            last_focus: None,
            last_main_focus: None,
            carousel: media::Carousel::default(),
            desc_clips: Default::default(),
            similar_state: similar::SimilarState::default(),
            recommended: false,
            download_modal: DownloadGameModal::new(download_modal_access, "game-download-modal"),
            settings_modal: GameSettingsModal::new(
                settings_modal_access,
                settings_download_access,
                settings_explorer_access,
                "sidebar-modal-game-settings",
            ),
            cloud_modal: Default::default(),
            disc_modal: DiscSelectionModal::new("disc-selection-modal"),
            nsfw_motion: Default::default(),
            dev_opened: false,
            shots_modal: Default::default(),
            picker_explorer: crate::big_picture::modals::file_explorer::FileExplorerModal::new(
                picker_explorer_access,
                "game-executable-picker",
            ),
            desc: Default::default(),
            layout_offset: 0.,
        }
    }

    /// The route's game changed: everything loads again.
    fn load(&mut self, route: Identity, cx: &mut Context<BigPicture>) {
        // a pending classics launch belongs to the page that asked
        crate::big_picture::classics_launch::reset();
        blocked_launch::conflict::reset(&route.shop, &route.object_id);
        blocked_launch::epic::reset(&route.shop, &route.object_id);
        self.epic_hero = None;
        self.generation += 1;
        let generation = self.generation;
        self.data = Some(Data {
            route: route.clone(),
            generation,
            details: None,
            details_done: false,
            nsfw_checked: false,
            assets: None,
            assets_done: false,
            stats: None,
            hltb: None,
            protondb: None,
            achievements: None,
            similar: None,
            sections: None,
            reviews: None,
            reviews_more: Default::default(),
            // the wait starts with the game
            my_screenshots: my_screenshots::MyScreenshots {
                since: Some(std::time::Instant::now()),
                ..Default::default()
            },
        });
        self.hero = HeroState::default();
        self.carousel = media::Carousel::default();
        self.similar_state = similar::SimilarState::default();
        self.title = None;
        self.nsfw_motion = Default::default();
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));

        let shop = route.shop.clone();
        let id = route.object_id.clone();
        let db = crate::app::db();
        let api = crate::app::api();
        let language = crate::app::i18n().language().to_string();

        if shop == "custom" {
            // the shop details and the assets are null for custom games
            if let Some(data) = &mut self.data {
                data.details_done = true;
                data.assets_done = true;
            }
            return;
        }

        if shop == "launchbox" {
            // a LaunchBox game: the details and the assets together, the
            // artwork selection over the assets
            let (db, api, object_id, language) = (db.clone(), api.clone(), id.clone(), language);
            crate::ui_thread::spawn(
                "bp-game-classics",
                move || {
                    let (details, assets) = crate::game::classics_data::fetch(
                        Some(&db),
                        Some(&api),
                        &object_id,
                        &language,
                    );
                    let selection: Option<Obj> = db.get_in(
                        hydra_db::keys::ARTWORK_SELECTION,
                        &hydra_db::keys::game("launchbox", &object_id),
                    );
                    let assets = hydra_core::library::compose_assets_with_artwork(
                        assets.and_then(|a| a.as_object().cloned()),
                        selection.as_ref(),
                    );
                    // with a RetroAchievements key a classic's achievements come
                    // from RetroAchievements
                    let achievements =
                        crate::services::achievements::uses_retro_achievements(&api, "launchbox")
                            .then(|| {
                                let ra_game_id = details
                                    .as_ref()
                                    .and_then(|d| d.get("retroAchievementsGameId"))
                                    .and_then(Value::as_i64);
                                crate::services::achievements::retro_achievements(
                                    &api,
                                    &db,
                                    "launchbox",
                                    &object_id,
                                    ra_game_id,
                                )
                            });
                    (
                        details.and_then(|d| d.as_object().cloned()),
                        assets,
                        achievements,
                    )
                },
                move |(details, assets, achievements), cx| {
                    with_page(cx, generation, |data| {
                        data.details = details;
                        data.details_done = true;
                        data.assets = assets;
                        data.assets_done = true;
                        if achievements.is_some() {
                            data.achievements = achievements;
                        }
                    });
                },
            );
        } else {
            let app_id = if shop == "steam" {
                id.parse::<u64>().unwrap_or(0)
            } else {
                0
            };
            {
                let (db, language) = (db.clone(), language.clone());
                crate::ui_thread::spawn(
                    "bp-game-details",
                    move || {
                        (app_id > 0)
                            .then(|| steam_details(&db, app_id, &language))
                            .flatten()
                    },
                    move |details, cx| {
                        with_page(cx, generation, |data| {
                            data.details = details;
                            data.details_done = true;
                        });
                    },
                );
            }
            {
                let (db, api, shop, id) = (db.clone(), api.clone(), shop.clone(), id.clone());
                crate::ui_thread::spawn(
                    "bp-game-assets",
                    move || assets_object(&db, &api, &shop, &id, app_id),
                    move |assets, cx| {
                        with_page(cx, generation, |data| {
                            data.assets = Some(assets);
                            data.assets_done = true;
                        });
                    },
                );
            }
        }

        // My Screenshots: the pending local ones and the user's uploads,
        // then the community's top ones when there are none of either
        load_my_screenshots(shop.clone(), id.clone(), generation, 0, Vec::new());

        // the reviews' first page
        {
            let (shop, id) = (shop.clone(), id.clone());
            crate::ui_thread::spawn(
                "bp-game-reviews",
                move || reviews::fetch(&shop, &id, 0),
                move |page, cx| {
                    with_page(cx, generation, |data| {
                        let page = page.unwrap_or_default();
                        data.reviews_more = reviews::More::first_page(page.0.len());
                        data.reviews = Some(page);
                    });
                },
            );
        }

        // the sidebar's and the similar games' data
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        cx.spawn(async move |this, cx| {
            while let Some(msg) = rx.next().await {
                let alive = this.update(cx, |root: &mut BigPicture, cx| {
                    root.pages.game.on_data(generation, msg);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let db = crate::app::db();
        game_data::fetch_stats(
            api.clone(),
            db.clone(),
            shop.clone(),
            id.clone(),
            tx.clone(),
        );
        // asked on every platform (the section shows on Linux only:
        // `sidebar::show_protondb`)
        game_data::fetch_protondb(api.clone(), shop.clone(), id.clone(), tx.clone());
        game_data::fetch_hltb(
            api.clone(),
            shop.clone(),
            id.clone(),
            crate::app::i18n().t("game_details.hours"),
            crate::app::i18n().t("game_details.minutes"),
            tx.clone(),
        );
        game_data::fetch_similar(
            api.clone(),
            db.clone(),
            shop.clone(),
            id.clone(),
            tx.clone(),
        );
        if !crate::services::achievements::uses_retro_achievements(&api, &shop) {
            game_data::fetch_achievements(api, db, shop, id, tx);
        }
    }

    fn on_data(&mut self, generation: u64, msg: game_data::Msg) {
        let Some(data) = self.data.as_mut().filter(|d| d.generation == generation) else {
            return;
        };
        match msg {
            game_data::Msg::Stats(stats) => data.stats = Some(stats),
            game_data::Msg::Hltb(list) => data.hltb = Some(list),
            game_data::Msg::ProtonDb(answer) => data.protondb = Some(answer),
            game_data::Msg::Similar(list) => data.similar = Some(list),
            game_data::Msg::Achievements { list, .. } => data.achievements = Some(list),
            _ => {}
        }
    }

    /// The focus goes to the reviews once they load: to `review`, else to the
    /// user's own, else to the first.
    pub fn show_reviews(&mut self, review: Option<String>) {
        self.go_to_reviews = Some(GoToReviews {
            review,
            since: std::time::Instant::now(),
        });
    }

    /// Runs once the page of `shop` and `object_id` took its first focus.
    pub fn go_to_reviews(&mut self, shop: &str, object_id: &str, window: &mut Window) {
        let Some(go) = &self.go_to_reviews else {
            return;
        };
        let moved =
            nav::input::idle_for().is_some_and(|idle| idle + OPENING_PRESS < go.since.elapsed());
        if moved {
            self.go_to_reviews = None;
            return;
        }
        let route = Identity::new(shop, object_id);
        let Some((list, _)) = self
            .data
            .as_ref()
            .filter(|d| d.route == route)
            .and_then(|d| d.reviews.as_ref())
        else {
            return;
        };
        let me = crate::app::user_details()
            .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
        let id = reviews::landing(list, go.review.as_deref(), me.as_deref())
            .map(|review| reviews::vote_id(&review.id, true));
        // none drawn yet, or none at all
        if id.is_none_or(|id| nav::set_focus(&id, window).is_some()) {
            self.go_to_reviews = None;
        }
    }

    pub fn render(
        &mut self,
        shop: &str,
        object_id: &str,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let route = Identity::new(shop, object_id);
        if self.data.as_ref().map(|d| &d.route) != Some(&route) {
            self.load(route.clone(), cx);
        }
        art::begin_frame();

        // the game's details view
        let view = crate::big_picture::library::with_store(|store| {
            let running = running_games();
            let running_ids = running.running_game_ids();
            let presentation = store.presentation(shop, object_id, &running_ids);
            let input = GameDetailsInput {
                object_id,
                shop,
                lock_achievement_identity: false,
                download_library: store.download_library(),
                library_generation: store.generation(),
                running_games: &running,
                route_game: None,
                has_retro_achievements_key: false,
            };
            details::derive_with(&input, presentation)
        });
        self.sync_cloud_save(&view, cx);
        self.sync_epic_update(view.game.as_ref(), window, cx);

        // the description's sections, once per answer
        if let Some(data) = self.data.as_mut()
            && data.details_done
            && data.sections.is_none()
        {
            let html = data
                .details
                .as_ref()
                .and_then(|d| d.get("detailed_description"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            data.sections = Some(hydra_bp_data::description::description_sections(html));
        }
        if let Some(data) = self.data.as_mut()
            && data.details_done
            && data.assets_done
            && !data.nsfw_checked
        {
            data.nsfw_checked = true;
            if needs_nsfw_warning(data.details.as_ref()) {
                self.nsfw_motion
                    .set_visible(true, std::time::Instant::now());
            }
        }
        let data = self.data.as_ref().expect("loaded above");
        let shop_details = (data.details_done && data.assets_done).then(|| {
            details::merge_shop_details(
                data.details.clone(),
                data.assets.clone(),
                &view.catalogue.object_id,
            )
        });

        // the header's title: the resolved game title
        let presentation_game = view.presentation.as_ref().map(|p| &p.game);
        let display_game = presentation_game.or(view.game.as_ref());
        let preferred = details::preferred_assets(&view, shop_details.as_ref());
        let title = if !preferred.assets.title.is_empty() {
            preferred.assets.title.clone()
        } else {
            view.game
                .as_ref()
                .map(|g| g.title().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Download Game".to_string())
        };
        if self.title.as_deref() != Some(title.as_str()) {
            nav::set_history_top_title(&title);
            self.title = Some(title.clone());
        }
        // the download modal's game
        let platform = shop_details
            .as_ref()
            .and_then(|details| details.get("platform"))
            .and_then(serde_json::Value::as_str);
        let download_props =
            download_game_props(&view, shop, object_id, &title, platform, &preferred);

        // (a frame without a focused item is not a change: the effect keys
        // on the current focus, which keeps its value through a re-render)
        let focus = nav::current_focus_id().or_else(|| self.last_focus.clone());
        // the description's scroll (a frame after its effect asked for it)
        self.desc.drive(
            nav::is_focused(description::BODY_ID),
            description::Bounds::of(&self.scroll, self.layout_offset),
            &self.scroll,
            window,
        );
        if focus != self.last_focus {
            // the hero's effect: focusing one of its actions shows it whole
            if focus.as_deref().is_some_and(is_hero_action) {
                nav::scroll::animate(
                    SCROLL_ID,
                    hydra_bp_nav::auto_scroll::ScrollOffsets { left: 0., top: 0. },
                    window,
                );
            }
            // the description's effects (the bottom entry, the body's
            // scroll, a scroll cancelled when the focus leaves)
            let bounds = description::Bounds::of(&self.scroll, self.layout_offset);
            self.desc
                .focus_changed(focus.as_deref(), focus_came(), bounds, &self.scroll, window);
            // main content: inside the page, outside its sidebar and the
            // app's sidebar
            if focus.is_some()
                && nav::focus_within_region(ids::PAGE_REGION_ID)
                && !nav::focus_within_region(sidebar::REGION_ID)
                && !nav::focus_within_region("big-picture-sidebar")
            {
                self.last_main_focus = focus.clone();
            }
            self.last_focus = focus;
        }
        self.layout_offset = -f32::from(self.scroll.offset().y);

        let nsfw_blocked = self.nsfw_motion.visible();
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(ids::PAGE_REGION_ID).scope(|| {
                match shop_details.as_ref().filter(|_| !nsfw_blocked) {
                    // loading, or no shop details
                    None => div()
                        .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
                        .child(div().text_color(gpui::white()).child(exact("Loading...")))
                        .into_any_element(),
                    Some(shop_details) => {
                        let sections = data.sections.as_deref().unwrap_or_default();
                        let has_description = !sections.is_empty();
                        let similar_games = data.similar.as_deref();
                        let similar_ready = similar_games.is_some_and(|g| !g.is_empty());
                        let has_comments = shop != "custom"
                            && data
                                .reviews
                                .as_ref()
                                .is_some_and(|(list, _)| !list.is_empty());
                        let targets = Targets::new(
                            has_media(shop_details),
                            has_description,
                            similar_ready,
                            has_comments,
                        );
                        let hero = hero::render(
                            &mut self.hero,
                            hero::HeroProps {
                                shop_details,
                                game: display_game,
                                operational: view.game.as_ref(),
                                download_game: view.download_game.as_ref(),
                                is_game_running: view.is_game_running,
                                can_add_to_library: shop != "custom",
                                down: targets.below_hero(),
                                sidebar_entry: nav::get_item_focus_target(ids::SIDEBAR_STATS_ID),
                                cloud: cloud_button(&view),
                                on_download: open_download_modal(download_props.clone()),
                                on_open_settings: open_settings_modal(view.game.clone()),
                                on_toggle_favorite: toggle_favorite_handler(&view, &preferred),
                                on_add_to_library: add_to_library_handler(
                                    shop,
                                    object_id,
                                    &title,
                                    shop_details
                                        .get("platform")
                                        .and_then(serde_json::Value::as_str)
                                        .map(str::to_string),
                                    &preferred,
                                ),
                                on_extract: extract_handler(view.download_game.as_ref()),
                                on_install: install_handler(view.download_game.as_ref()),
                                on_select_executable: select_executable_handler(
                                    view.download_game.as_ref(),
                                ),
                                epic: self.epic_hero.clone(),
                                epic_starting: self.epic_update.starting(),
                                on_epic_update: epic_update_handler(view.game.as_ref()),
                            },
                            window,
                        );
                        // the main layout: the column, 64px, the 500px sidebar
                        let column_w = (f32::from(window.viewport_size().width)
                            - 88.
                            - theme::spacing(16.)
                            - theme::spacing(24.)
                            - 64.
                            - SIDEBAR_W)
                            .max(1.);
                        let sidebar_entry = nav::get_item_focus_target(ids::SIDEBAR_STATS_ID);
                        if has_description && nav::is_focused(description::BODY_ID) {
                            nav::screen_actions(
                                "game-description-body",
                                description_actions(
                                    targets.description_up(),
                                    targets.similar.clone().or_else(|| targets.comments.clone()),
                                ),
                            );
                        }
                        // the next content's entry: the description, similar games, comments
                        let next_content = targets.next_content();
                        let items = media::media_items(shop_details);
                        let carousel = media::render(
                            &mut self.carousel,
                            &items,
                            media::CarouselProps {
                                width: column_w,
                                down: next_content,
                                sidebar_entry: sidebar_entry.clone(),
                            },
                            window,
                        );
                        let description = has_description.then(|| {
                            description::render(
                                sections,
                                column_w,
                                sidebar_entry.clone(),
                                &mut self.desc_clips,
                                self.this.clone(),
                                window,
                            )
                        });
                        // the similar games: hidden for custom games, loading (skeleton),
                        // empty, ready
                        let similar = (shop != "custom").then(|| match similar_games {
                            Some(games) if similar_ready => similar::render(
                                &mut self.similar_state,
                                similar::SimilarProps {
                                    games,
                                    source_shop: shop,
                                    source_id: object_id,
                                    width: column_w,
                                    up: targets.similar_top(),
                                    down: targets
                                        .comments
                                        .clone()
                                        .unwrap_or(FocusOverrideTarget::Block),
                                },
                                window,
                            ),
                            Some(_) => similar::empty(),
                            // the skeleton while it loads
                            None => similar::skeleton(column_w, window),
                        });
                        let main_column = div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .children(carousel)
                            .children(description)
                            .when_some(similar, |d, similar| {
                                d.child(crate::big_picture::components::divider::horizontal(
                                    32., 0.,
                                ))
                                .child(similar)
                            })
                            .when(shop != "custom", |d| {
                                let (list, total) = data
                                    .reviews
                                    .as_ref()
                                    .map(|(l, t)| (l.as_slice(), *t))
                                    .unwrap_or((&[], 0));
                                let generation = data.generation;
                                let on_vote = |review_id: &str, up: bool| {
                                    let (shop, id, review_id) = (
                                        shop.to_string(),
                                        object_id.to_string(),
                                        review_id.to_string(),
                                    );
                                    nav::Handler::new(move |_, cx| {
                                        reviews::vote(
                                            generation,
                                            shop.clone(),
                                            id.clone(),
                                            review_id.clone(),
                                            up,
                                            cx,
                                        )
                                    })
                                };
                                let on_load_more = {
                                    let (shop, id) = (shop.to_string(), object_id.to_string());
                                    nav::Handler::new(move |_, cx| {
                                        reviews::load_more(generation, shop.clone(), id.clone(), cx)
                                    })
                                };
                                d.child(crate::big_picture::components::divider::horizontal(
                                    32., 0.,
                                ))
                                .child(reviews::render(
                                    list,
                                    total,
                                    &data.reviews_more,
                                    &on_vote,
                                    on_load_more,
                                    &targets.comments_top(),
                                    window,
                                ))
                            });
                        // the sidebar's return target into the main column
                        let main_return = targets.main_return(
                            self.last_main_focus.as_deref(),
                            description::Bounds::of(&self.scroll, self.layout_offset)
                                .is_some_and(|b| b.visible_enough_for_return()),
                        );
                        let sidebar = sidebar::render(
                            sidebar::SidebarProps {
                                shop,
                                object_id,
                                shop_details,
                                stats: data.stats.as_ref(),
                                hltb: data.hltb.as_deref(),
                                protondb: data.protondb.as_ref().and_then(Option::as_ref),
                                achievements: data.achievements.as_deref(),
                                recommended: self.recommended,
                                my_screenshots: &data.my_screenshots,
                                community_shop: shop,
                                // the description's entry, else the sidebar's
                                // return target
                                screenshots_left: targets
                                    .description
                                    .clone()
                                    .unwrap_or_else(|| main_return.clone()),
                                sections_left: main_return.clone(),
                            },
                            window,
                        );
                        let content = div()
                            .flex()
                            .flex_col()
                            .pt(px(theme::spacing(6.)))
                            .pr(px(theme::spacing(24.)))
                            .pb(px(theme::spacing(6.)))
                            .pl(px(theme::spacing(16.)))
                            .child(match view.game.as_ref().zip(self.epic_hero.as_ref()) {
                                Some((game, EpicHero::Updating | EpicHero::Resume))
                                    if !view.is_game_running =>
                                {
                                    update_bar(game)
                                }
                                _ => playtime_bar(
                                    view.game.as_ref(),
                                    display_game,
                                    view.is_game_running,
                                    view.running_session_duration_in_millis,
                                ),
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap(px(64.))
                                    .py(px(64.))
                                    .min_w_0()
                                    .child(main_column)
                                    .child(sidebar),
                            );
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
                            .child(hero)
                            .child(content)
                            .into_any_element()
                    }
                }
            })
        });
        let modal = self.download_modal.render(window, cx);
        // the cloud save modal
        self.cloud_modal.render(window);
        let settings_modal = self.settings_modal.render(view.game.as_ref(), window, cx);
        // the disc selection modal, for LaunchBox games
        let disc_modal = match view.game.as_ref().filter(|g| g.shop() == "launchbox") {
            Some(game) => {
                // a test hook: the modal opens only from Play, which tests
                // never press, once the page is loaded and focused
                if !self.dev_opened
                    && shop_details.is_some()
                    && nav::current_focus_id().is_some()
                    && dev_open("disc-selection")
                {
                    self.dev_opened = true;
                    self.disc_modal.open();
                }
                // HYDRA_BP_DEV_OPEN=classics-already-running: the launch's
                // "RPCS3 is already running" confirmation (screenshots)
                if !self.dev_opened
                    && shop_details.is_some()
                    && nav::current_focus_id().is_some()
                    && dev_open("classics-already-running")
                {
                    self.dev_opened = true;
                    let object_id = game.object_id().to_string();
                    cx.defer(move |cx| {
                        crate::big_picture::classics_launch::game_page_error(
                            &object_id,
                            None,
                            hydra_emulators::launch::LaunchError::EmulatorAlreadyRunning,
                            cx,
                        )
                    });
                }
                let cover = [
                    &preferred.hero_src,
                    &preferred.landscape_src,
                    &preferred.icon_src,
                ]
                .into_iter()
                .find(|s| !s.is_empty())
                .cloned();
                let props = DiscSelectionProps {
                    cover_image: cover,
                    discs: disc_selection::discs_of(&game.0),
                    default_disc_path: game.str("selectedDiscPath").map(str::to_string),
                    default_dont_ask: game.flag("dontAskDiscSelection"),
                    on_close: nav::Handler::new(|_, cx| {
                        if let Some(root) = crate::big_picture::root() {
                            root.update(cx, |root, cx| {
                                root.pages.game.disc_modal.close();
                                cx.notify();
                            });
                        }
                    }),
                    on_confirm: {
                        let object_id = game.object_id().to_string();
                        std::rc::Rc::new(move |path, dont_ask, _, cx| {
                            confirm_disc(&object_id, path, dont_ask, cx)
                        })
                    },
                };
                self.disc_modal.render(props, disc_modal_access, window)
            }
            None => None,
        };
        // a test hook: the picker opens only from the finished-download
        // step, which needs a download without an executable
        if !self.dev_opened
            && shop_details.is_some()
            && nav::current_focus_id().is_some()
            && dev_open("executable-picker")
        {
            self.dev_opened = true;
            let (shop, object_id) = (shop.to_string(), object_id.to_string());
            cx.defer(move |cx| {
                crate::big_picture::modals::executable_picker::open(
                    picker_explorer_access,
                    &shop,
                    &object_id,
                    None,
                    cx,
                )
            });
        }
        // the cloud save path approval and RetroArch battery modals (over
        // the settings' or the hero's cloud save modal)
        cloud_modals::render(window);
        let ready = shop_details.is_some() && nav::current_focus_id().is_some();
        if ready && !self.dev_opened && blocked_launch::epic::open_dev(shop, object_id) {
            self.dev_opened = true;
        }
        blocked_launch::conflict::render(ready, window);
        blocked_launch::epic::render(
            ready,
            match &self.epic_hero {
                Some(EpicHero::Available(version)) => version.as_deref(),
                _ => None,
            },
            self.epic_update.checking(),
            epic_update_handler(view.game.as_ref()),
            window,
        );
        self.picker_explorer.render(window);
        // the media viewer (the carousel's, over everything)
        let media_viewer = media::render_viewer(&mut self.carousel, window, cx);
        if let Some(el) = screenshots_modal::render(&mut self.shots_modal, window, cx) {
            crate::big_picture::components::modal::layer_portal(el);
        }
        art::end_frame(window);
        // a trailer plays: pause it once the page isn't drawn any more
        if self.carousel.needs_watcher() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(250))
                        .await;
                    let still = this
                        .update(cx, |root, _| root.pages.game.carousel.pause_if_hidden())
                        .unwrap_or(false);
                    if !still {
                        break;
                    }
                }
            })
            .detach();
        }

        let scroll = div()
            .id("scroll-area-page")
            .relative()
            .size_full()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("game-page-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    // the page's background inside the scroller's layer (text on it
                    // is LCD)
                    .child(div().min_h_full().bg(theme::background()).child(content)),
            );
        div()
            .relative()
            .size_full()
            .child(
                // pulled up under the header: its top at -header, its height 100% + header
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .child(scroll),
            )
            .children(modal)
            .children(settings_modal)
            .children(disc_modal)
            .children(self.render_nsfw_warning(&title, window, cx))
            .children(media_viewer)
            .children(super::screenshots::lightbox::render(window))
            // the lightbox's modals: manage and report over the viewer
            .children(super::screenshots::manage_modal::render(window, cx))
            .children(super::screenshots::report_modal::render(window))
            .children(super::screenshots::lightbox::render_delete(window))
            .children(super::screenshots::sensitive_modal::render(window))
            .children(my_screenshots::render_local_delete(window))
            .children(local_sidebar::render_delete(window))
            .children({
                // "RPCS3 is already running" (a pending classics launch)
                crate::big_picture::classics_launch::render_pending(
                    view.game.as_ref().map(|g| g.object_id()),
                    window,
                );
                None::<AnyElement>
            })
            .into_any_element()
    }

    fn render_nsfw_warning(
        &self,
        title: &str,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        let confirm_root = cx.entity().downgrade();
        let close_root = confirm_root.clone();
        let modal = ConfirmationModal {
            layer_id: "game-nsfw-content-warning".into(),
            title: exact(&crate::app::tr("game_details.nsfw_content_title")),
            description: exact(&crate::app::tr_with(
                "game_details.nsfw_content_description",
                &[("title", title.to_string().into())],
            )),
            confirm_label: exact(&crate::app::tr("game_details.allow_nsfw_content")),
            cancel_label: exact(&crate::app::tr("game_details.refuse_nsfw_content")),
            on_close: nav::Handler::new(move |_, cx| {
                let _ = close_root.update(cx, |root, cx| {
                    let page = &mut root.pages.game;
                    page.nsfw_motion
                        .set_visible(false, std::time::Instant::now());
                    if let Some(data) = page.data.as_mut() {
                        data.nsfw_checked = false;
                    }
                    if root.router.can_go_back() {
                        root.go(-1, cx);
                    } else {
                        root.navigate("/", false, cx);
                    }
                    cx.notify();
                });
            }),
            on_confirm: nav::Handler::new(move |_, cx| {
                let _ = confirm_root.update(cx, |root, cx| {
                    root.pages
                        .game
                        .nsfw_motion
                        .set_visible(false, std::time::Instant::now());
                    cx.notify();
                });
            }),
            loading: false,
            danger: false,
            close_on_backdrop: false,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.nsfw_motion, window);
        modal.map(|m| crate::big_picture::components::window_portal(m, window))
    }

    /// The cloud save state is another game's (a settings modal left open took
    /// it): the page opens its own again.
    pub(in crate::big_picture) fn recheck_cloud_game(&mut self) {
        self.cloud_game
            .take_if(|g| !crate::cloud_save::page::shows_game(&g.shop, &g.object_id));
    }

    /// The cloud save state for the game (the main window's cloud save
    /// state, opened for this game). While it refreshes the page polls it, so
    /// its updates redraw.
    /// Checks the Epic build for an update again.
    pub(in crate::big_picture) fn recheck_epic_update(&mut self) {
        self.epic_update.refresh(true, &epic_host());
    }

    /// The Epic build's update state; its end is a toast.
    fn sync_epic_update(
        &mut self,
        game: Option<&LibraryGame>,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        let hero = game.and_then(|game| self.epic_update.hero(game, &epic_host()));
        if hero == self.epic_hero {
            return;
        }
        let before = std::mem::replace(&mut self.epic_hero, hero);
        if self.epic_hero == Some(EpicHero::Updating) {
            // its progress comes with the downloads' packets
            crate::big_picture::init_downloads_store();
            if nav::is_focused(ids::HERO_PRIMARY_ACTION_ID) {
                nav::request_focus_when_available(ids::HERO_OPEN_SETTINGS_ID, window);
            }
        }
        if let Some(game) = game
            && update_finished(
                before.as_ref(),
                self.epic_hero.as_ref(),
                game.download_status(),
            )
        {
            let message = crate::app::tr_with(
                "big_picture.epic_update_ready",
                &[("game", game.title().to_string().into())],
            );
            let image_url = game.str("iconUrl").map(str::to_string);
            cx.defer(move |cx| {
                crate::big_picture::components::toast::show_success(
                    exact("Update complete"),
                    hydra_bp_data::toast::ToastOptions {
                        message: Some(message.to_string()),
                        image_url,
                        ..Default::default()
                    },
                    cx,
                )
            });
        }
    }

    fn sync_cloud_save(&mut self, view: &GameDetailsView, cx: &mut Context<BigPicture>) {
        let target = view
            .game
            .as_ref()
            .map(|g| Identity::new(g.shop(), g.object_id()))
            .unwrap_or_else(|| view.route.clone());
        if self.cloud_game.as_ref() != Some(&target) {
            crate::cloud_save::page::open(&target.shop, &target.object_id, false, false);
            // the dev mock (`HYDRA_CLOUD_SAVE_MOCK`) fills the cloud save UI
            // state when a game opens, as the main window's page does
            if crate::cloud_save::ui::mock::state().is_some() {
                crate::cloud_save::ui::on_game_opened(&target.shop, &target.object_id);
            }
            self.cloud_game = Some(target);
        }
        let state = crate::cloud_save::page::state();
        // the question opens once the game is eligible and the page's first
        // focus landed (the dialog's layer then takes the focus over it)
        if state.eligible
            && nav::current_focus_id().is_some()
            && let Some(game) = &self.cloud_game
            && let Some(link) = self.blocked_launch.take()
        {
            match link {
                blocked_launch::Link::Conflict => {
                    blocked_launch::conflict::open(&game.shop, &game.object_id);
                }
                blocked_launch::Link::PathApproval => {
                    crate::cloud_save::page::open(&game.shop, &game.object_id, false, true);
                }
                blocked_launch::Link::Battery(kind) => {
                    cloud_modals::open_battery_from_launch(&game.shop, &game.object_id, kind);
                }
            }
        }
        if (state.refreshing || state.syncing) && !self.cloud_poll {
            self.cloud_poll = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let _ = this.update(cx, |root: &mut BigPicture, cx| {
                    root.pages.game.cloud_poll = false;
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

/// The game page as the host of its Epic update.
fn epic_host() -> epic_update::Host {
    use crate::big_picture::components::toast;
    epic_update::Host {
        access: std::sync::Arc::new(|cx, change| {
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, cx| {
                    change(&mut root.pages.game.epic_update);
                    cx.notify();
                });
            }
        }),
        error: |title, message, cx| {
            toast::show_error(
                title,
                hydra_bp_data::toast::ToastOptions {
                    message,
                    ..Default::default()
                },
                cx,
            )
        },
        reload_library: crate::big_picture::library::reload,
    }
}

/// Starts the Epic update, or resumes the one that stopped. The button goes
/// away, so the focus goes to the options.
fn epic_update_handler(game: Option<&LibraryGame>) -> nav::Handler {
    let game = game.cloned();
    nav::Handler::new(move |window, cx| {
        let Some(game) = &game else { return };
        let host = epic_host();
        let resume = epic_update::update_interrupted(game.download());
        if !(resume && epic_update::resume_queued(game, &host)) {
            let started = crate::big_picture::root().map(|root| {
                root.update(cx, |root, cx| {
                    cx.notify();
                    root.pages.game.epic_update.start(resume, &host, cx)
                })
            });
            if let Some(Err(error)) = started {
                host.update_failed(error, cx);
                return;
            }
        }
        nav::request_focus_when_available(ids::HERO_OPEN_SETTINGS_ID, window);
    })
}

/// The playtime bar's place while an Epic update runs or waits to resume:
/// its transfer, its percentage and its progress.
fn update_bar(game: &LibraryGame) -> AnyElement {
    let live = super::downloads::live_stats(Some(game));
    let paused = epic_update::update_interrupted(game.download());
    let title = if paused {
        exact("Paused")
    } else {
        crate::app::tr("game_details.epic_updating")
    };
    let detail = match live.eta.as_str() {
        "--" => live.transfer.clone(),
        eta => format!("{} \u{b7} {eta}", live.transfer),
    };
    let strong = |text: SharedString| {
        div()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text())
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .min_h(px(76.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(theme::secondary())
        .text_size(px(16.))
        .line_height(px(19.2))
        .text_color(theme::text_secondary())
        .child(
            div()
                .flex()
                .justify_between()
                .gap(px(24.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .min_w_0()
                        .child(strong(title))
                        .child(detail),
                )
                .child(strong(live.progress_label.clone().into())),
        )
        .child(
            div()
                .h(px(6.))
                .rounded(px(3.))
                .overflow_hidden()
                .bg(theme::white(0.18))
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(live.progress.clamp(0., 1.) as f32))
                        .rounded(px(3.))
                        .bg(theme::white(1.)),
                ),
        )
        .into_any_element()
}

/// An update that ended with a playable game.
fn update_finished(
    before: Option<&EpicHero>,
    now: Option<&EpicHero>,
    status: Option<&str>,
) -> bool {
    before == Some(&EpicHero::Updating)
        && !matches!(now, Some(EpicHero::Updating | EpicHero::Resume))
        && status == Some("complete")
}

fn needs_nsfw_warning(details: Option<&Obj>) -> bool {
    let adult = details
        .and_then(|d| d.get("content_descriptors"))
        .and_then(|c| c.get("ids"))
        .and_then(Value::as_array)
        .is_some_and(|ids| {
            ids.iter().any(|v| {
                v.as_i64() == Some(crate::pages::profile::souvenirs::ADULT_ONLY_SEXUAL_CONTENT)
            })
        });
    adult && !crate::services::prefs::flag(&crate::services::prefs::get(), "disableNsfwAlert")
}

/// The game page's download modal, from the root.
fn download_modal_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.game.download_modal
}

/// The game page's executable picker (its file explorer), from the root.
fn picker_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.pages.game.picker_explorer
}

/// Extracts the game's download, then reloads the library.
fn extract_handler(download_game: Option<&LibraryGame>) -> nav::Handler {
    let target = download_game.map(|g| (g.shop().to_string(), g.object_id().to_string()));
    nav::Handler::new(move |_, cx| {
        let Some((shop, object_id)) = &target else {
            return;
        };
        crate::services::downloads::extract(&format!("{shop}:{object_id}"));
        crate::big_picture::library::reload(cx);
    })
}

/// Runs the game's installer (gated in test mode), its failure toast, then
/// the library.
fn install_handler(download_game: Option<&LibraryGame>) -> nav::Handler {
    let target = download_game.map(|g| (g.shop().to_string(), g.object_id().to_string()));
    nav::Handler::new(move |_, _| {
        let Some((shop, object_id)) = target.clone() else {
            return;
        };
        let handles = crate::services::installer::Handles::current();
        crate::ui_thread::spawn(
            "bp-open-game-installer",
            move || crate::services::installer::open_game_installer(handles, &shop, &object_id),
            |opened, cx| {
                if !opened {
                    crate::big_picture::components::toast::show_error(
                        crate::app::tr("downloads.installer_launch_failed"),
                        hydra_bp_data::toast::ToastOptions::default(),
                        cx,
                    );
                }
                crate::big_picture::library::reload(cx);
            },
        );
    })
}

/// The executable picker for the download copy (a pick saves it and the
/// library reloads).
fn select_executable_handler(download_game: Option<&LibraryGame>) -> nav::Handler {
    let target = download_game.map(|g| (g.shop().to_string(), g.object_id().to_string()));
    nav::Handler::new(move |_, cx| {
        if let Some((shop, object_id)) = &target {
            crate::big_picture::modals::executable_picker::open(
                picker_explorer_access,
                shop,
                object_id,
                None,
                cx,
            );
        }
    })
}

/// The game page's disc selection modal, from the root.
fn disc_modal_access(root: &mut BigPicture) -> &mut DiscSelectionModal {
    &mut root.pages.game.disc_modal
}

/// Plays a classic: launch at once when there is nothing to pick (no disc,
/// or one disc with a remembered path) or the remembered disc may be used
/// without asking; else open the disc selection.
pub(in crate::big_picture) fn play_classics(game: &LibraryGame, cx: &mut gpui::App) {
    let discs = disc_selection::discs_of(&game.0);
    // a `selectedDiscPath` that isn't null (a missing one counts)
    let selected_not_null = !game.0.get("selectedDiscPath").is_some_and(Value::is_null);
    if discs.is_empty() || (discs.len() == 1 && selected_not_null) {
        crate::big_picture::classics_launch::launch_from_game_page(game.object_id(), None, false);
        return;
    }
    if game.flag("dontAskDiscSelection")
        && let Some(selected) = game.str("selectedDiscPath").filter(|s| !s.is_empty())
    {
        crate::big_picture::classics_launch::launch_from_game_page(
            game.object_id(),
            Some(selected.to_string()),
            false,
        );
        return;
    }
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.pages.game.disc_modal.open();
            cx.notify();
        });
    }
}

/// Confirms the disc: close, remember the disc (then the library reloads;
/// a failure is not fatal), then launch it.
fn confirm_disc(object_id: &str, path: String, dont_ask: bool, cx: &mut gpui::App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.pages.game.disc_modal.close();
            cx.notify();
        });
    }
    let db = crate::app::db();
    let object_id = object_id.to_string();
    crate::ui_thread::spawn(
        "bp-classics-disc",
        {
            let (object_id, path) = (object_id.clone(), path.clone());
            move || {
                let _ = hydra_emulators::discs::update_classics_disc(
                    &db,
                    "launchbox",
                    &object_id,
                    hydra_emulators::discs::DiscPatch {
                        selected_disc_path: Some(Some(path)),
                        dont_ask_disc_selection: Some(dont_ask),
                        ..Default::default()
                    },
                );
            }
        },
        move |_, cx| {
            crate::big_picture::library::reload(cx);
            crate::big_picture::classics_launch::launch_from_game_page(
                &object_id,
                Some(path),
                false,
            );
        },
    );
}

/// The game page's settings modal, from the root.
fn settings_modal_access(root: &mut BigPicture) -> &mut GameSettingsModal {
    &mut root.pages.game.settings_modal
}

/// The settings modal's Download tab's download modal, from the root.
fn settings_download_access(root: &mut BigPicture) -> &mut DownloadGameModal {
    &mut root.pages.game.settings_modal.download_modal
}

/// The settings modal's file explorer, from the root.
fn settings_explorer_access(
    root: &mut BigPicture,
) -> &mut crate::big_picture::modals::file_explorer::FileExplorerModal {
    &mut root.pages.game.settings_modal.explorer
}

/// A game toast (favorite or library) as a Big Picture success toast.
fn show_game_toast(toast: hydra_bp_data::helpers::library_toast::GameToast, cx: &mut gpui::App) {
    crate::big_picture::components::toast::show_success(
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

/// Toggles the favorite: every member through the main app's
/// `set_favorite` (the API's favorite / unfavorite PUT and the record),
/// then the library again and the favorite toast; "Failed to update
/// favorites" on an error. A write: never pressed in a test (test mode
/// refuses the PUT in the API client).
fn toggle_favorite_handler(
    view: &GameDetailsView,
    preferred: &hydra_bp_data::helpers::preferred_assets::ResolvedPreferredGameAssets,
) -> nav::Handler {
    let action = details::favorite_action(view);
    let source = details::favorite_toast_source(preferred);
    nav::Handler::new(move |_, _| {
        let Some((was_favorite, members)) = action.clone() else {
            return;
        };
        let source = source.clone();
        let (db, api) = (crate::app::db(), crate::app::api());
        crate::ui_thread::spawn(
            "bp-game-favorite",
            move || {
                members.iter().all(|m| {
                    hydra_core::library_actions::set_favorite(
                        &db,
                        &api,
                        &m.shop,
                        &m.object_id,
                        !was_favorite,
                    )
                    .map_err(|error| log::error!("Failed to update favorites: {error}"))
                    .is_ok()
                })
            },
            move |ok, cx| {
                use hydra_bp_data::helpers::library_toast::{ToastMutation, favorite_toast};
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                if ok {
                    let mutation = if was_favorite {
                        ToastMutation::Removed
                    } else {
                        ToastMutation::Added
                    };
                    show_game_toast(favorite_toast(&source, mutation, None), cx);
                } else {
                    let title = source
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    crate::big_picture::components::toast::show_error(
                        "Failed to update favorites",
                        hydra_bp_data::toast::ToastOptions {
                            message: Some(format!("{title} couldn't be updated right now.")),
                            ..Default::default()
                        },
                        cx,
                    );
                }
            },
        );
    })
}

thread_local! {
    /// A game is being added to the library.
    static ADDING_TO_LIBRARY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Adds the game to the library: the main app's `add_to_library` (the
/// record, then `POST /profile/games`), the library again and the "added"
/// toast. A write: never pressed in a test (test mode refuses the POST).
fn add_to_library_handler(
    shop: &str,
    object_id: &str,
    title: &str,
    platform: Option<String>,
    preferred: &hydra_bp_data::helpers::preferred_assets::ResolvedPreferredGameAssets,
) -> nav::Handler {
    let (shop, object_id, title) = (shop.to_string(), object_id.to_string(), title.to_string());
    let source = details::favorite_toast_source(preferred);
    nav::Handler::new(move |_, _| {
        if ADDING_TO_LIBRARY.with(|a| a.replace(true)) {
            return;
        }
        let (shop, object_id, title, platform) = (
            shop.clone(),
            object_id.clone(),
            title.clone(),
            platform.clone(),
        );
        let source = source.clone();
        crate::ui_thread::spawn(
            "bp-game-add-to-library",
            move || {
                hydra_core::library_actions::add_to_library(
                    &crate::app::db(),
                    &crate::app::api(),
                    &shop,
                    &object_id,
                    &title,
                    platform.as_deref(),
                )
            },
            move |result, cx| {
                use hydra_bp_data::helpers::library_toast::{ToastMutation, library_toast};
                ADDING_TO_LIBRARY.with(|a| a.set(false));
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                match result {
                    Ok(_) => {
                        show_game_toast(library_toast(&source, ToastMutation::Added, None), cx)
                    }
                    Err(error) => {
                        log::error!("Failed to add game to library: {error}");
                        crate::big_picture::components::toast::show_error(
                            crate::app::tr("game_details.failed_add_to_library"),
                            Default::default(),
                            cx,
                        );
                    }
                }
            },
        );
    })
}

impl GamePage {
    /// A screenshot write elsewhere (a like): My Screenshots' box and the
    /// View all modal.
    pub(in crate::big_picture) fn apply_screenshot_edit(
        &mut self,
        id: &str,
        edit: &hydra_core::screenshots::feed::Edit,
    ) {
        if let Some(data) = self.data.as_mut() {
            data.my_screenshots.apply_edit(id, edit);
        }
        self.shots_modal.apply_edit(id, edit);
    }

    /// A screenshot deleted (the lightbox's delete): My Screenshots' box
    /// and the View all modal drop it.
    pub(in crate::big_picture) fn remove_screenshot(&mut self, id: &str) {
        if let Some(data) = self.data.as_mut() {
            data.my_screenshots.remove(id);
        }
        self.shots_modal.remove(id);
    }

    /// The cloud modal's Select Executable: the settings modal for the game
    /// the cloud state was opened for (its library record).
    pub(in crate::big_picture) fn open_settings_modal_for_cloud(
        &mut self,
        cx: &mut Context<BigPicture>,
    ) {
        let Some(target) = self.cloud_game.clone() else {
            return;
        };
        let game = crate::big_picture::library::with_store(|s| {
            s.download_library()
                .iter()
                .find(|g| g.shop() == target.shop && g.object_id() == target.object_id)
                .cloned()
        });
        if let Some(game) = game {
            self.settings_modal.open(&game, cx);
        }
    }
}

/// Opens the settings modal (it renders only with a library game).
fn open_settings_modal(game: Option<LibraryGame>) -> nav::Handler {
    nav::Handler::new(move |_, cx| {
        let Some(game) = game.clone() else { return };
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                root.pages.game.settings_modal.open(&game, cx)
            });
        }
    })
}

/// The download modal's game: the download copy's identity (else the
/// game's, else the route's), the resolved title and the preferred
/// hero.
fn download_game_props(
    view: &GameDetailsView,
    shop: &str,
    object_id: &str,
    title: &str,
    platform: Option<&str>,
    preferred: &hydra_bp_data::helpers::preferred_assets::ResolvedPreferredGameAssets,
) -> DownloadGame {
    let identity = view.download_game.as_ref().or(view.game.as_ref());
    DownloadGame {
        object_id: identity
            .map(|g| g.object_id().to_string())
            .unwrap_or_else(|| object_id.to_string()),
        shop: identity
            .map(|g| g.shop().to_string())
            .unwrap_or_else(|| shop.to_string()),
        title: title.to_string(),
        library_hero_image_url: Some(preferred.hero_src.clone()).filter(|s| !s.is_empty()),
        platform: identity
            .and_then(|g| g.str("platform"))
            .or(platform)
            .map(str::to_string),
    }
}

/// Opens the download modal.
fn open_download_modal(game: DownloadGame) -> nav::Handler {
    nav::Handler::new(move |_, cx| {
        let game = game.clone();
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| root.pages.game.download_modal.open(game, cx));
        }
    })
}

/// My Screenshots for the sidebar box: the pending local screenshots and
/// the first page of uploads on a worker, then the community's top ones
/// when the user has none of either.
fn load_my_screenshots(
    shop: String,
    id: String,
    generation: u64,
    revision: u64,
    awaiting: Vec<String>,
) {
    listen_local_screenshots();
    // the pending local screenshots and the uploads feed read on their own
    // (the local list is quick; the box settles 1.5s later without the
    // uploads)
    let (local_shop, local_id) = (shop.clone(), id.clone());
    crate::ui_thread::spawn(
        "bp-game-my-local-screenshots",
        move || my_screenshots::fetch_local(&local_shop, &local_id),
        move |local, cx| {
            with_page(cx, generation, |data| {
                data.my_screenshots.local.get_or_insert(local);
            });
            load_community_if_empty(generation, cx);
        },
    );
    load_mine_screenshots(shop, id, generation, revision, awaiting);
}

fn load_mine_screenshots(
    shop: String,
    id: String,
    generation: u64,
    revision: u64,
    awaiting: Vec<String>,
) {
    crate::ui_thread::spawn(
        "bp-game-my-screenshots",
        move || {
            my_screenshots::read_owner_feed(|| my_screenshots::fetch_mine(&shop, &id), &awaiting)
        },
        move |mut mine, cx| {
            let applied = with_page_route(cx, generation, |data| {
                let shots = &mut data.my_screenshots;
                if shots.mine_revision != revision {
                    return false;
                }
                if matches!(&mine, Some(Ok(_))) {
                    my_screenshots::settle_local_uploads(&mut shots.local);
                }
                match (&shots.mine, &mut mine) {
                    (Some(Ok(current)), Some(Ok(refreshed))) => {
                        refreshed.retain_loaded(&current.items, &current.next_cursor);
                    }
                    (Some(Ok(_)), _) => {
                        shots.more_loading = false;
                        return true;
                    }
                    _ => {}
                }
                shots.mine = mine;
                shots.more_loading = false;
                shots.more_failed = false;
                true
            });
            if applied == Some(true) {
                sync_my_screenshots(generation, cx);
                load_community_if_empty(generation, cx);
            }
        },
    );
}

/// The community's top screenshots once the user has none of either (both
/// reads in, the uploads answered empty).
fn load_community_if_empty(generation: u64, cx: &mut gpui::App) {
    let community = with_page_route(cx, generation, |data| {
        let s = &data.my_screenshots;
        let empty = s.local.as_ref().is_some_and(|l| l.is_empty())
            && matches!(&s.mine, Some(Ok(page)) if page.items.is_empty())
            && s.community.is_none();
        empty.then(|| (data.route.shop.clone(), data.route.object_id.clone()))
    })
    .flatten();
    if let Some((shop, id)) =
        community.filter(|(shop, _)| shop != "custom" && !my_screenshots::community_hidden())
    {
        crate::ui_thread::spawn(
            "bp-game-community-screenshots",
            move || my_screenshots::fetch_community(&shop, &id),
            move |page, cx| {
                with_page(cx, generation, |data| {
                    data.my_screenshots.community = Some(page);
                });
            },
        );
    }
}

/// The shown game's pending local screenshots follow the service (a
/// capture, an upload's progress and end, a delete).
fn listen_local_screenshots() {
    thread_local! {
        static LISTENING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if LISTENING.with(|l| l.replace(true)) {
        return;
    }
    crate::screenshots::on_local_screenshots_change(|list, cx| {
        let Some(root) = crate::big_picture::root() else {
            return;
        };
        let list = list.to_vec();
        cx.defer(move |cx| {
            super::screenshots::lightbox::update_local_snapshot(&list);
            let update = root.update(cx, |root, cx| {
                let data = root.pages.game.data.as_mut()?;
                let (shop, id) = (&data.route.shop, &data.route.object_id);
                let shots = &mut data.my_screenshots;
                let (changed, refresh) = my_screenshots::replace_local(
                    &mut shots.local,
                    &mut shots.observed_uploads,
                    &list,
                    shop,
                    id,
                );
                if changed {
                    cx.notify();
                }
                let refresh = if refresh {
                    shots.mine_revision += 1;
                    shots.more_loading = true;
                    Some((
                        shop.clone(),
                        id.clone(),
                        shots.mine_revision,
                        my_screenshots::awaiting_uploads(&shots.local),
                    ))
                } else {
                    None
                };
                Some((data.generation, changed, refresh))
            });
            if let Some((generation, changed, refresh)) = update {
                if changed {
                    sync_my_screenshots(generation, cx);
                }
                if let Some((shop, id, revision, awaiting)) = refresh {
                    load_mine_screenshots(shop, id, generation, revision, awaiting);
                }
            }
            screenshots_modal::update_local_snapshot(&list, cx);
        });
    });
}

/// The partial notice's Retry: the box loads again.
pub(super) fn retry_my_screenshots(cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let request = root.update(cx, |root, cx| {
        let data = root.pages.game.data.as_mut()?;
        data.my_screenshots.mine = None;
        data.my_screenshots.mine_revision += 1;
        cx.notify();
        Some((
            data.route.shop.clone(),
            data.route.object_id.clone(),
            data.generation,
            data.my_screenshots.mine_revision,
            my_screenshots::awaiting_uploads(&data.my_screenshots.local),
        ))
    });
    if let Some((shop, id, generation, revision, awaiting)) = request {
        load_my_screenshots(shop, id, generation, revision, awaiting);
    }
}

/// Applies an answer to the page when it is still for `generation`.
/// [`with_page`] that hands back what `f` returns (`None` when the page
/// moved on).
/// The sidebar box's next page (or its retry): the next page of the
/// user's uploads, appended; then the open lightbox follows the entries.
pub(in crate::big_picture) fn load_more_my_screenshots(cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let request = root.update(cx, |root, _| {
        let data = root.pages.game.data.as_mut()?;
        let shots = &mut data.my_screenshots;
        if shots.more_loading {
            return None;
        }
        let cursor = match &shots.mine {
            Some(Ok(page)) => page.next_cursor.clone()?,
            _ => return None,
        };
        shots.more_loading = true;
        shots.more_failed = false;
        Some((
            data.route.shop.clone(),
            data.route.object_id.clone(),
            cursor,
            data.generation,
            shots.mine_revision,
        ))
    });
    let Some((shop, id, cursor, generation, revision)) = request else {
        return;
    };
    crate::ui_thread::spawn(
        "bp-game-my-screenshots-more",
        move || my_screenshots::fetch_mine_page(&shop, &id, Some(&cursor)),
        move |page, cx| {
            with_page(cx, generation, |data| {
                let shots = &mut data.my_screenshots;
                if shots.mine_revision != revision {
                    return;
                }
                shots.more_loading = false;
                match (page, shots.mine.as_mut()) {
                    (Some(Ok(next)), Some(Ok(current))) => {
                        hydra_core::screenshots::feed::merge_pages(
                            &mut current.items,
                            &next.items,
                            |s| s.id.as_str(),
                        );
                        current.next_cursor = next.next_cursor;
                    }
                    _ => shots.more_failed = true,
                }
            });
            sync_my_screenshots(generation, cx);
        },
    );
}

fn sync_my_screenshots(generation: u64, cx: &mut gpui::App) {
    let synced = root_data(cx, generation, |data| {
        let shots = &data.my_screenshots;
        (
            my_screenshots::viewer_entries(shots),
            matches!(&shots.mine, Some(Ok(p)) if p.next_cursor.is_some()),
            shots.more_failed,
        )
    });
    if let Some((entries, has_more, failed)) = synced {
        super::screenshots::lightbox::sync_entries(
            my_screenshots::MINE_PAGING,
            entries,
            has_more,
            failed,
            cx,
        );
    }
}

/// Reads the page's data (no redraw).
fn root_data<R>(cx: &mut gpui::App, generation: u64, f: impl FnOnce(&Data) -> R) -> Option<R> {
    let root = crate::big_picture::root()?;
    let data = root.read(cx).pages.game.data.as_ref()?;
    (data.generation == generation).then(|| f(data))
}

fn with_page_route<R>(
    cx: &mut gpui::App,
    generation: u64,
    f: impl FnOnce(&mut Data) -> R,
) -> Option<R> {
    let mut out = None;
    with_page(cx, generation, |data| out = Some(f(data)));
    out
}

fn with_page(cx: &mut gpui::App, generation: u64, f: impl FnOnce(&mut Data)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            if let Some(data) = root
                .pages
                .game
                .data
                .as_mut()
                .filter(|d| d.generation == generation)
            {
                f(data);
                cx.notify();
            }
        });
    }
}

fn is_hero_action(id: &str) -> bool {
    [
        ids::HERO_PRIMARY_ACTION_ID,
        ids::HERO_DOWNLOAD_OPTIONS_ID,
        ids::HERO_OPEN_SETTINGS_ID,
        ids::HERO_OPEN_CLOUD_SAVE_ID,
        ids::HERO_TOGGLE_FAVORITE_ID,
    ]
    .contains(&id)
}

/// The game has media: trailers or screenshots.
fn has_media(shop_details: &Obj) -> bool {
    ["movies", "screenshots"].iter().any(|key| {
        shop_details
            .get(*key)
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    })
}

/// The hero's cloud save button, when the game is eligible for cloud
/// saves.
fn cloud_button(view: &GameDetailsView) -> Option<(&'static str, SharedString)> {
    use hydra_cloud_save::presentation::{Icon, PresentationInput, presentation};
    let game = view.game.as_ref()?;
    if !hydra_cloud_save::eligibility::is_v2_eligible(
        game.shop(),
        game.str("platform"),
        game.object_id(),
    ) {
        return None;
    }
    let state = crate::cloud_save::page::state();
    let overview = state.overview.as_ref();
    let shown = presentation(PresentationInput {
        can_use_cloud_saves: state.access == "open",
        has_executable_path: state.has_executable_path,
        is_checking: state.has_executable_path && state.refreshing && overview.is_none(),
        is_syncing: state.syncing,
        has_error: state.has_error(),
        has_unconfigured_custom_paths: overview
            .is_some_and(|o| o.unconfigured_custom_path_count > 0),
        state: overview.map(|o| o.state),
        progress_stage: if state.syncing {
            state.progress.as_ref().map(|p| p.stage)
        } else {
            None
        },
    });
    let icon = match shown.icon {
        Icon::CloudSlash => "cloud-slash-fill",
        Icon::CloudX => "cloud-x-fill",
        Icon::Spinner => "circle-notch",
        Icon::Upload => "cloud-arrow-up-fill",
        Icon::Restore => "cloud-arrow-down-fill",
        Icon::Synced => "cloud-check-fill",
        Icon::Warning => "cloud-warning-fill",
        Icon::Cloud => "cloud-fill",
    };
    Some((
        icon,
        crate::app::tr(&format!("game_details.{}", shown.label_key)),
    ))
}

/// The shop details for a Steam game, raw: the shop cache, else Steam's
/// answer (stored there by `game::data::load_details`).
fn steam_details(db: &hydra_db::Db, app_id: u64, language: &str) -> Option<Obj> {
    use hydra_db::keys;
    let steam_language = hydra_store::steam::steam_language(language);
    let key = keys::game_shop_cache_item("steam", &app_id.to_string(), steam_language);
    let read = || {
        db.get_in::<Value>(keys::GAME_SHOP_CACHE, &key)
            .and_then(|v| v.as_object().cloned())
    };
    read().or_else(|| {
        game_data::load_details(db, app_id, language)?;
        read()
    })
}

/// The assets with the artwork selection, for the achievements page
/// (blocking: a worker). A LaunchBox game's come with its details.
pub(in crate::big_picture) fn assets_record(
    db: &std::sync::Arc<hydra_db::Db>,
    api: &std::sync::Arc<hydra_core::api::HydraApi>,
    shop: &str,
    object_id: &str,
) -> Obj {
    if shop == "launchbox" {
        let (_, assets) = crate::game::classics_data::fetch(Some(db), Some(api), object_id, "en");
        let selection: Option<Obj> = db.get_in(
            hydra_db::keys::ARTWORK_SELECTION,
            &hydra_db::keys::game("launchbox", object_id),
        );
        return hydra_core::library::compose_assets_with_artwork(
            assets.and_then(|a| a.as_object().cloned()),
            selection.as_ref(),
        )
        .unwrap_or_default();
    }
    let app_id = if shop == "steam" {
        object_id.parse::<u64>().unwrap_or(0)
    } else {
        0
    };
    assets_object(db, api, shop, object_id, app_id)
}

/// The assets with the artwork selection: the stored record (its title
/// and the rest), with the resolved pictures over it.
fn assets_object(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    shop: &str,
    object_id: &str,
    app_id: u64,
) -> Obj {
    // the stored record while it is under 8 hours old, else
    // `GET /games/{shop}/{id}/assets` (stored again); its answer wins over
    // the shop details' own assets. load_assets below reads the record it
    // stored.
    let mut record: Obj =
        crate::services::game_assets::get_game_assets(db, api, shop, object_id, false)
            .or_else(|| {
                db.get_in::<Value>(
                    hydra_db::keys::GAME_SHOP_ASSETS,
                    &hydra_db::keys::game(shop, object_id),
                )
                .and_then(|v| v.as_object().cloned())
            })
            .unwrap_or_default();
    let assets = game_data::load_assets(db, api, shop, object_id, app_id);
    for (key, value) in [
        ("libraryHeroImageUrl", assets.hero),
        ("logoImageUrl", assets.logo),
        ("coverImageUrl", assets.cover),
        ("libraryImageUrl", assets.library),
        ("iconUrl", assets.icon),
    ] {
        if let Some(value) = value {
            record.insert(key.into(), Value::String(value));
        }
    }
    record
}

/// The playtime bar.
fn playtime_bar(
    game: Option<&LibraryGame>,
    presentation_game: Option<&LibraryGame>,
    is_game_running: bool,
    running_session_ms: Option<f64>,
) -> AnyElement {
    let language = crate::app::i18n().language().to_string();
    let displayed = presentation_game.or(game);
    let seconds = displayed.map_or(0., |g| g.displayed_play_time() / 1000.);
    let format_play_time = |seconds: f64| -> String {
        let label = hydra_bp_data::format::play_time_label(&language, seconds);
        let count: hydra_i18n::Arg = match label.formatted_count {
            Some(text) => text.into(),
            None => label.count.into(),
        };
        crate::app::tr_count(
            &format!("big_picture.{}", label.key),
            label.count,
            &[("count", count)],
        )
        .to_string()
    };
    // the title / subtitle: 16px, line height 1.2
    let line = |child: gpui::Div| {
        child
            .flex()
            .flex_row()
            .text_size(px(16.))
            .line_height(px(19.2))
            .text_color(theme::text_secondary())
    };
    let strong = |text: String| {
        div()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text())
            .child(text)
    };
    let title = if is_game_running {
        line(div()).child(exact("Playing now"))
    } else {
        line(div())
            .child(exact("Played for").to_string() + " ")
            .child(strong(format_play_time(seconds)))
    };
    let subtitle = if is_game_running {
        let session = running_session_ms.unwrap_or(0.) / 1000.;
        let label = if session < 60. {
            "less than a minute".to_string()
        } else {
            format_play_time(session)
        };
        Some(
            line(div())
                .child(exact("Playing for").to_string() + " ")
                .child(strong(label)),
        )
    } else if let Some(last) = displayed.and_then(|g| g.str("lastTimePlayed")) {
        let now = chrono::Utc::now().timestamp_millis();
        let at = chrono::DateTime::parse_from_rfc3339(last)
            .map(|d| d.timestamp_millis())
            .unwrap_or(now);
        Some(line(div()).child(format!(
            "{} {}",
            exact("Last played"),
            hydra_bp_data::format::format_distance(&language, at, now, true)
        )))
    } else if seconds > 0. {
        None
    } else {
        Some(line(div()).child(format!(
            "You haven't played {} yet",
            displayed.map(|g| g.title()).unwrap_or_default()
        )))
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .min_h(px(76.))
        .p(px(16.))
        .rounded(px(12.))
        .bg(theme::secondary())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .min_w_0()
                .child(title)
                .children(subtitle),
        )
        .into_any_element()
}
