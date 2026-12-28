//! Everything the game page knows about a game, split into what it derives
//! (pure, [`derive`]) and what it asks for (request descriptors the page
//! runs on workers through the existing services, then hands back).
//!
//! | What | Here | Rust service that answers it |
//! |---|---|---|
//! | The shown game, its operational, download and catalogue copies, artwork identity, running state | [`derive`] → [`GameDetailsView`] | `crate::library` (the whole library), `crate::running_games` |
//! | The route game, read again (the operational copy's record) | [`update_game_target`], [`RouteGame`] | `hydra_core::library::game_by_object_id` |
//! | Shop details, stats and assets (with the artwork identity) | [`details_requests`], [`DetailsLoader`], [`merge_shop_details`] | hydra-gpui `game::data::load_details` / `epic_details::fetch` / `classics_data`, `game::data::fetch_stats`, `services::game_assets::get_game_assets` + `game::data::with_artwork_selection` |
//! | how-long-to-beat, ProtonDB | [`DetailsRequests::hltb_and_protondb`] (the identity) | hydra-gpui `game::data::fetch_hltb` / `fetch_protondb` |
//! | achievements (unlocked, or RetroAchievements for a LaunchBox game with a key) | [`achievements_request`] | hydra-gpui `services::achievements::sync_and_get` / `retro_achievements` |
//! | Steam / Epic sync on the game page | [`sync_targets`] | hydra-gpui `services::steam_sync::sync_game_on_game_page`, `services::epic::sync_game_on_game_page` |
//! | Opening and closing the game | [`open_game_action`] | `hydra_emulators::launch::open_classics_game`, `hydra_launch::launch_game` (or `services::games::play`), `services::games::close` |
//! | Favourites | [`favorite_action`], [`favorite_toast_source`] | `hydra_core::library_actions::set_favorite` per member |
//! | Preferred assets | [`preferred_assets`] | |
//!
//! Refreshes: the details and the route game again on a library batch
//! ([`refresh_on_event`]); everything again when the catalogue identity
//! changes; the achievements when their identity changes; the sync when
//! the set of synced members changes.

use hydra_core::library::{LibraryGame, Presentation};
use serde_json::{Value, json};

use crate::Obj;
use crate::events::DataEvent;
use crate::helpers::preferred_assets::{
    ResolvedPreferredGameAssets, resolve_preferred_game_assets,
};
use crate::library::{download_game, find_library_game_presentation, operational_game};
use crate::running_games::RunningGamesStore;

/// A game's shop and object id.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub shop: String,
    pub object_id: String,
}

impl Identity {
    pub fn new(shop: &str, object_id: &str) -> Self {
        Self {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
        }
    }

    fn of(game: &LibraryGame) -> Self {
        Self::new(game.shop(), game.object_id())
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }
}

/// The route's game as the library answered it, and the library it was
/// read next to (it counts only while that library is the current one).
#[derive(Clone, Debug, PartialEq)]
pub struct RouteGame {
    pub key: String,
    pub library_generation: u64,
    pub game: Option<LibraryGame>,
}

/// The page's inputs.
pub struct GameDetailsInput<'a> {
    /// The route's game.
    pub object_id: &'a str,
    pub shop: &'a str,
    /// The achievements page keeps the route's identity instead of the
    /// operational copy's.
    pub lock_achievement_identity: bool,
    /// The whole library (concealed games included) and its generation.
    pub download_library: &'a [LibraryGame],
    pub library_generation: u64,
    pub running_games: &'a RunningGamesStore,
    pub route_game: Option<&'a RouteGame>,
    /// Whether the preferences hold a RetroAchievements web API key.
    pub has_retro_achievements_key: bool,
}

/// What the page derives from its inputs.
#[derive(Clone, Debug)]
pub struct GameDetailsView {
    pub route: Identity,
    pub presentation: Option<Presentation>,
    /// The operational copy (or the fresh route game).
    pub game: Option<LibraryGame>,
    /// The copy whose download the page shows.
    pub download_game: Option<LibraryGame>,
    /// Whose store page this is.
    pub catalogue: Identity,
    /// Whose artwork selection the shop assets are composed with.
    pub artwork: Identity,
    pub is_game_running: bool,
    pub running_session_duration_in_millis: Option<f64>,
    pub should_use_retro_achievements: bool,
    /// The achievements' identity (see `lock_achievement_identity`).
    pub achievement_identity: Identity,
}

/// Each genre's string, or its object's `name` (else `description`),
/// trimmed; empty ones and case-insensitive repeats dropped.
pub fn extract_genre_names(genres: &[Value]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    genres
        .iter()
        .map(|genre| match genre {
            Value::String(s) => s.trim().to_string(),
            Value::Object(o) => match o.get("name") {
                Some(Value::String(name)) => name.trim().to_string(),
                _ => o
                    .get("description")
                    .and_then(Value::as_str)
                    .map(|d| d.trim().to_string())
                    .unwrap_or_default(),
            },
            _ => String::new(),
        })
        .filter(|genre| !genre.is_empty() && seen.insert(genre.to_lowercase()))
        .collect()
}

/// The page's derivations from its inputs.
pub fn derive(input: &GameDetailsInput) -> GameDetailsView {
    let presentation = find_library_game_presentation(
        input.download_library,
        input.shop,
        input.object_id,
        &input.running_games.running_game_ids(),
    );
    derive_with(input, presentation)
}

pub fn derive_with(
    input: &GameDetailsInput,
    presentation: Option<Presentation>,
) -> GameDetailsView {
    let route = Identity::new(input.shop, input.object_id);
    let fresh_route_game = input
        .route_game
        .filter(|r| r.key == route.key() && r.library_generation == input.library_generation)
        .and_then(|r| r.game.clone());
    let operational = presentation.as_ref().map(|p| operational_game(p).clone());
    let game = match (&fresh_route_game, &operational) {
        (Some(fresh), Some(op)) if fresh.id() == op.id() => Some(fresh.clone()),
        (_, Some(op)) => Some(op.clone()),
        (fresh, None) => fresh.clone(),
    };
    let download = presentation
        .as_ref()
        .map(|p| download_game(p).clone())
        .or_else(|| game.clone());

    let game_catalogue = game
        .as_ref()
        .and_then(|g| g.get("catalogueGame"))
        .and_then(Value::as_object);
    let catalogue = match &presentation {
        Some(p) => Identity::new(&p.catalogue_shop, &p.catalogue_object_id),
        None => Identity::new(
            game_catalogue
                .and_then(|c| c.get("shop"))
                .and_then(Value::as_str)
                .unwrap_or(input.shop),
            game_catalogue
                .and_then(|c| c.get("objectId"))
                .and_then(Value::as_str)
                .unwrap_or(input.object_id),
        ),
    };
    let artwork = game
        .as_ref()
        .map(Identity::of)
        .unwrap_or_else(|| catalogue.clone());
    let running = game
        .as_ref()
        .and_then(|g| input.running_games.running_game(Some(g.id())));
    let game_shop = game
        .as_ref()
        .map(|g| g.shop().to_string())
        .unwrap_or_else(|| input.shop.to_string());
    let achievement_identity = if input.lock_achievement_identity {
        route.clone()
    } else {
        game.as_ref()
            .map(Identity::of)
            .unwrap_or_else(|| route.clone())
    };

    GameDetailsView {
        is_game_running: running.is_some(),
        running_session_duration_in_millis: running.map(|r| r.session_duration_in_millis),
        should_use_retro_achievements: game_shop == "launchbox" && input.has_retro_achievements_key,
        route,
        presentation,
        game,
        download_game: download,
        catalogue,
        artwork,
        achievement_identity,
    }
}

/// The identity the route game is read again for: the operational copy, or
/// (when the library has none yet) the operational copy of a fresh library
/// read, or the route.
pub fn update_game_target(
    view: &GameDetailsView,
    read_library: impl FnOnce() -> Vec<LibraryGame>,
    running_ids: &[String],
) -> Identity {
    if let Some(game) = &view.game {
        return Identity::of(game);
    }
    let library = read_library();
    find_library_game_presentation(
        &library,
        &view.route.shop,
        &view.route.object_id,
        running_ids,
    )
    .map(|p| Identity::of(operational_game(&p)))
    .unwrap_or_else(|| view.route.clone())
}

/// One shop details or assets call: the catalogue game, with the owned
/// copy's artwork selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogueRequest {
    pub catalogue: Identity,
    pub artwork: Identity,
}

/// What a details load asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetailsRequests {
    /// The shop details, in the language (none for a custom game).
    pub shop_details: Option<(CatalogueRequest, String)>,
    /// The stats (none for a custom game).
    pub stats: Option<Identity>,
    /// The assets.
    pub assets: CatalogueRequest,
    /// The game how-long-to-beat and ProtonDB are asked for (none for a
    /// custom game); the requests are the main window's
    /// (`game::data::fetch_hltb`, `fetch_protondb`).
    pub hltb_and_protondb: Option<Identity>,
}

/// The requests for the view, in `language`.
pub fn details_requests(view: &GameDetailsView, language: &str) -> DetailsRequests {
    let catalogue = &view.catalogue;
    let request = CatalogueRequest {
        catalogue: catalogue.clone(),
        artwork: view.artwork.clone(),
    };
    let custom = catalogue.shop == "custom";
    DetailsRequests {
        shop_details: (!custom).then(|| (request.clone(), language.to_string())),
        stats: (!custom).then(|| catalogue.clone()),
        assets: request,
        hltb_and_protondb: (!custom).then(|| catalogue.clone()),
    }
}

/// The details page of a game the store has nothing for.
pub fn fallback_shop_details(object_id: &str, assets: Option<Obj>) -> Obj {
    let name = assets
        .as_ref()
        .and_then(|a| a.get("title"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let requirements = json!({ "minimum": "", "recommended": "" });
    let value = json!({
        "objectId": object_id,
        "name": name,
        "steam_appid": 0,
        "detailed_description": "",
        "about_the_game": "",
        "short_description": "",
        "developers": [],
        "publishers": [],
        "genres": [],
        "supported_languages": "",
        "screenshots": [],
        "pc_requirements": requirements,
        "mac_requirements": requirements,
        "linux_requirements": requirements,
        "release_date": { "coming_soon": false, "date": "" },
        "content_descriptors": { "ids": [] },
        "assets": assets.map(Value::Object).unwrap_or(Value::Null),
    });
    match value {
        Value::Object(map) => map,
        _ => Obj::new(),
    }
}

/// The details the page shows: the store's, with the assets answer in
/// place of theirs when there is one; else the fallback.
pub fn merge_shop_details(
    shop_details: Option<Obj>,
    assets: Option<Obj>,
    catalogue_object_id: &str,
) -> Obj {
    match shop_details {
        Some(mut details) => {
            if let Some(assets) = assets {
                details.insert("assets".into(), Value::Object(assets));
            }
            details
        }
        None => fallback_shop_details(catalogue_object_id, assets),
    }
}

/// The details loads: a load started later wins, the earlier one's answers
/// are dropped.
#[derive(Clone, Debug, Default)]
pub struct DetailsLoader {
    generation: u64,
    pub shop_details: Option<Obj>,
    pub stats: Option<Value>,
    pub is_loading: bool,
    pub is_refreshing: bool,
}

impl DetailsLoader {
    /// A new route (catalogue identity): everything is forgotten, and the
    /// first load shows the loading state.
    pub fn reset(&mut self) {
        self.shop_details = None;
        self.stats = None;
    }

    /// A load starts: the ticket of this load.
    pub fn begin(&mut self, show_loading_state: bool) -> u64 {
        self.generation += 1;
        if show_loading_state {
            self.is_loading = true;
        } else {
            self.is_refreshing = true;
        }
        self.generation
    }

    /// The load's answers. False (nothing applied) for a load a later one
    /// replaced.
    pub fn finish(
        &mut self,
        ticket: u64,
        shop_details: Option<Obj>,
        assets: Option<Obj>,
        stats: Option<Value>,
        catalogue_object_id: &str,
    ) -> bool {
        if ticket != self.generation {
            return false;
        }
        self.shop_details = Some(merge_shop_details(
            shop_details,
            assets,
            catalogue_object_id,
        ));
        self.stats = stats;
        self.is_loading = false;
        self.is_refreshing = false;
        true
    }

    /// The load failed: only the flags.
    pub fn fail(&mut self, ticket: u64) {
        if ticket == self.generation {
            self.is_loading = false;
            self.is_refreshing = false;
        }
    }
}

/// Whether a library batch refreshes the page (the route game and the
/// details again).
pub fn refresh_on_event(event: &DataEvent) -> bool {
    matches!(event, DataEvent::LibraryBatchComplete)
}

/// The achievements call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AchievementsRequest {
    /// RetroAchievements' achievements instead of the unlocked ones.
    pub retro_achievements: bool,
    pub identity: Identity,
}

/// None for a custom game (no achievements).
pub fn achievements_request(view: &GameDetailsView) -> Option<AchievementsRequest> {
    (view.achievement_identity.shop != "custom").then(|| AchievementsRequest {
        retro_achievements: view.should_use_retro_achievements,
        identity: view.achievement_identity.clone(),
    })
}

/// The members (or the game) with an active Steam or Epic import; each is
/// synced once per change of the set. When one reports a change the route
/// game is read again.
pub fn sync_targets(view: &GameDetailsView) -> Vec<Identity> {
    let members: Vec<LibraryGame> = match (&view.presentation, &view.game) {
        (Some(p), _) => p.members.clone(),
        (None, Some(game)) => vec![game.clone()],
        (None, None) => Vec::new(),
    };
    members
        .iter()
        .filter(|m| m.flag("hasActiveSteamImport") || m.flag("hasActiveEpicImport"))
        .map(Identity::of)
        .filter(|i| i.shop == "steam" || i.shop == "epic")
        .collect()
}

/// What opening the game does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenAction {
    /// Opens a classics game (the launch sound first).
    Classics(Identity),
    /// Launches the game's executable (the launch sound first).
    Game {
        identity: Identity,
        executable_path: String,
        launch_options: Option<String>,
    },
}

/// None without a game, or without an executable (not LaunchBox).
pub fn open_game_action(view: &GameDetailsView) -> Option<OpenAction> {
    let game = view.game.as_ref()?;
    if game.shop() == "launchbox" {
        return Some(OpenAction::Classics(Identity::of(game)));
    }
    let executable_path = game.executable_path()?.to_string();
    Some(OpenAction::Game {
        identity: Identity::of(game),
        executable_path,
        launch_options: game.str("launchOptions").map(str::to_string),
    })
}

/// The game to close.
pub fn close_game_target(view: &GameDetailsView) -> Option<Identity> {
    view.game.as_ref().map(Identity::of)
}

/// Whether it was a favourite (of the group), and each real identity to
/// add or remove (the members, in their order).
pub fn favorite_action(view: &GameDetailsView) -> Option<(bool, Vec<Identity>)> {
    let game = view.game.as_ref()?;
    let was_favorite = match &view.presentation {
        Some(p) => p.game.flag("favorite"),
        None => game.flag("favorite"),
    };
    let members = match &view.presentation {
        Some(p) => p.members.iter().map(Identity::of).collect(),
        None => vec![Identity::of(game)],
    };
    Some((was_favorite, members))
}

/// The preferred assets of the shown game (else the route's), with the
/// shop details' assets.
pub fn preferred_assets(
    view: &GameDetailsView,
    shop_details: Option<&Obj>,
) -> ResolvedPreferredGameAssets {
    let game = view
        .presentation
        .as_ref()
        .map(|p| &p.game)
        .or(view.game.as_ref());
    let assets = shop_details
        .and_then(|d| d.get("assets"))
        .and_then(Value::as_object);
    resolve_preferred_game_assets(game.map(|g| &*g.0), assets)
}

/// The toast's source for a favourite change.
pub fn favorite_toast_source(preferred: &ResolvedPreferredGameAssets) -> Obj {
    let assets = &preferred.assets;
    let mut source = Obj::new();
    source.insert("title".into(), json!(assets.title));
    for (key, value) in [
        ("iconUrl", &assets.icon_url),
        ("coverImageUrl", &assets.cover_image_url),
        ("libraryImageUrl", &assets.library_image_url),
        ("libraryHeroImageUrl", &assets.library_hero_image_url),
    ] {
        source.insert(key.into(), json!(value));
    }
    source
}

/// The failure toast's message.
pub fn favorite_error_message(title: &str) -> String {
    format!("{title} couldn't be updated right now.")
}

/// The failure toast's title.
pub const FAVORITE_ERROR_TITLE: &str = "Failed to update favorites";
