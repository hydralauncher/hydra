//! Whether a game is in the library and can be launched.

use hydra_core::library::LibraryGame;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryGameState {
    pub library_game: Option<LibraryGame>,
    pub is_in_library: bool,
    /// The library row has an executable path.
    pub has_executable: bool,
}

/// The first library row of that game.
pub fn library_game_state(
    library: &[LibraryGame],
    shop: &str,
    object_id: &str,
) -> LibraryGameState {
    let library_game = library
        .iter()
        .find(|game| game.shop() == shop && game.object_id() == object_id)
        .cloned();
    LibraryGameState {
        is_in_library: library_game.is_some(),
        has_executable: library_game
            .as_ref()
            .and_then(|game| game.str("executablePath"))
            .is_some_and(|path| !path.is_empty()),
        library_game,
    }
}
