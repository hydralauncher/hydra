//! The running games. The source is the launch watcher
//! (`hydra_launch::watcher::Watcher` behind hydra-gpui's `services::games`):
//! the shell hands each list to [`RunningGamesStore::set_running_games`].

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct RunningGame {
    /// "shop:objectId"
    pub id: String,
    pub session_duration_in_millis: f64,
}

#[derive(Clone, Debug, Default)]
pub struct RunningGamesStore {
    running_games_by_id: HashMap<String, RunningGame>,
}

impl RunningGamesStore {
    /// The list replaces the previous one.
    pub fn set_running_games(&mut self, games: Vec<RunningGame>) {
        self.running_games_by_id = games.into_iter().map(|g| (g.id.clone(), g)).collect();
    }

    pub fn running_games_by_id(&self) -> &HashMap<String, RunningGame> {
        &self.running_games_by_id
    }

    pub fn running_game(&self, game_id: Option<&str>) -> Option<&RunningGame> {
        self.running_games_by_id.get(game_id?)
    }

    pub fn is_running(&self, game_id: Option<&str>) -> bool {
        self.running_game(game_id).is_some()
    }

    /// The ids in locale order (what `group_library_games` gets as
    /// `running_ids`).
    pub fn running_game_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.running_games_by_id.keys().cloned().collect();
        ids.sort_by(|a, b| hydra_core::library::locale_compare(a, b));
        ids
    }
}
