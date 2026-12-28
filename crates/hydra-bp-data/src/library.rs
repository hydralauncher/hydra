//! The library, a game's library state, the active download check and the
//! library group that presents a game.
//!
//! Big Picture always reads the whole library, concealed games included:
//! the downloads page and the download modal need the concealed games'
//! downloads. The library it shows hides them.

use std::cell::RefCell;

use hydra_core::library::{Collection, LibraryGame, Presentation, group_library_games};
use hydra_db::Db;

use crate::events::DataEvent;
use crate::helpers::library_game_state::{LibraryGameState, library_game_state};

/// Every stored game, concealed or not. Blocking (a LevelDB scan): run it on
/// a worker.
pub fn read_library(db: &Db, auth: Option<&hydra_core::library::AuthContext>) -> Vec<LibraryGame> {
    match hydra_core::library::load_library(db, Collection::All, auth) {
        Ok(games) => games,
        Err(error) => {
            log::error!("Big Picture could not read the library: {error}");
            Vec::new()
        }
    }
}

/// The library's state.
#[derive(Clone, Debug, Default)]
pub struct LibraryStore {
    download_library: Vec<LibraryGame>,
    /// Bumped on every update, for the pages that compare libraries (the game
    /// page's route game).
    generation: u64,
    found: RefCell<Option<Found>>,
}

#[derive(Clone, Debug)]
struct Found {
    shop: String,
    object_id: String,
    running_ids: Vec<String>,
    presentation: Option<Presentation>,
}

impl LibraryStore {
    /// Every game, concealed included.
    pub fn download_library(&self) -> &[LibraryGame] {
        &self.download_library
    }

    /// The games that are not concealed.
    pub fn library(&self) -> Vec<LibraryGame> {
        self.download_library
            .iter()
            .filter(|game| !game.flag("isConcealed"))
            .cloned()
            .collect()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn set(&mut self, download_library: Vec<LibraryGame>) {
        self.download_library = download_library;
        self.generation += 1;
        self.found.take();
    }

    pub fn presentation(
        &self,
        shop: &str,
        object_id: &str,
        running_ids: &[String],
    ) -> Option<Presentation> {
        let mut found = self.found.borrow_mut();
        if let Some(found) = found.as_ref()
            && found.shop == shop
            && found.object_id == object_id
            && found.running_ids == running_ids
        {
            return found.presentation.clone();
        }
        let presentation =
            find_library_game_presentation(&self.download_library, shop, object_id, running_ids);
        *found = Some(Found {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
            running_ids: running_ids.to_vec(),
            presentation: presentation.clone(),
        });
        presentation
    }

    /// Reads the library again on a library batch, a downloads update and the
    /// window's library update.
    pub fn on_event(event: &DataEvent) -> bool {
        matches!(
            event,
            DataEvent::LibraryBatchComplete
                | DataEvent::DownloadsUpdated
                | DataEvent::LibraryUpdate
        )
    }

    /// Against the shown library (concealed games are not "in the library"
    /// there).
    pub fn game_state(&self, shop: Option<&str>, object_id: Option<&str>) -> LibraryGameState {
        match (shop, object_id) {
            (Some(shop), Some(object_id)) => library_game_state(&self.library(), shop, object_id),
            _ => LibraryGameState::default(),
        }
    }
}

/// Whether a download (of any game, concealed included) is running or
/// extracting, so a new one is queued instead of started. Reads the
/// library with the concealed games.
pub fn read_active_library_download(get_library: impl FnOnce(bool) -> Vec<LibraryGame>) -> bool {
    get_library(true).iter().any(|game| {
        game.download().is_some_and(|download| {
            matches!(
                download.get("status").and_then(serde_json::Value::as_str),
                Some("active" | "extracting")
            ) || crate::truthy(download.get("extracting"))
        })
    })
}

/// The group that owns that identity, else the only group whose catalogue
/// game it is.
pub fn find_library_game_presentation(
    games: &[LibraryGame],
    shop: &str,
    object_id: &str,
    running_ids: &[String],
) -> Option<Presentation> {
    let key = format!("{shop}:{object_id}");
    let groups = group_library_games(games, running_ids);
    if let Some(owned) = groups.iter().find(|group| {
        group
            .members
            .iter()
            .any(|member| member.identity_key() == key)
    }) {
        return Some(owned.clone());
    }
    let mut matching = groups
        .into_iter()
        .filter(|group| format!("{}:{}", group.catalogue_shop, group.catalogue_object_id) == key);
    let first = matching.next()?;
    matching.next().is_none().then_some(first)
}

/// The presentation's operational game.
pub fn operational_game(presentation: &Presentation) -> &LibraryGame {
    &presentation.members[presentation.operational]
}

/// The presentation's download game, which `group_library_games` records as
/// `downloadGameId`.
pub fn download_game(presentation: &Presentation) -> &LibraryGame {
    let id = presentation.game.str("downloadGameId");
    presentation
        .members
        .iter()
        .find(|member| Some(member.id()) == id)
        .unwrap_or_else(|| operational_game(presentation))
}
