//! The toasts Big Picture shows when a game is added to or removed from the
//! library or the favourites, with the game's picture and an accent colour
//! taken from its art.
//!
//! The colour needs the picture decoded, which is the UI's job (its image
//! loader): [`game_toast_visual`] says which picture to show and which one
//! to take the colour from, and [`DominantColorCache`] keeps the answers per
//! address.

use std::collections::HashMap;

use super::preferred_assets::resolve_preferred_game_assets;
use crate::Obj;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastMutation {
    Added,
    Removed,
}

/// A game toast as the builders fill it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameToast {
    pub title: String,
    pub message: String,
    pub image_url: Option<String>,
    pub color: Option<String>,
}

/// What a game toast shows before the colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameToastVisual {
    /// The cover, else the icon.
    pub image_url: Option<String>,
    /// The picture the accent colour comes from: hero, landscape, cover, icon.
    pub color_source: Option<String>,
}

fn non_empty(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}

/// The toast's pictures before the colour lookup. `game` is a library row,
/// or a catalogue game with its art.
pub fn game_toast_visual(game: &Obj) -> GameToastVisual {
    let resolved = resolve_preferred_game_assets(Some(game), None);
    GameToastVisual {
        image_url: non_empty(resolved.cover_src.clone())
            .or_else(|| non_empty(resolved.icon_src.clone())),
        color_source: [
            resolved.hero_src,
            resolved.landscape_src,
            resolved.cover_src,
            resolved.icon_src,
        ]
        .into_iter()
        .find(|s| !s.is_empty()),
    }
}

/// The library toast's title and message (English only).
pub fn library_toast_text(title: &str, mutation: ToastMutation) -> (String, String) {
    match mutation {
        ToastMutation::Added => (
            format!("{title} was added to your library"),
            "Ready to launch from your collection whenever you want.".into(),
        ),
        ToastMutation::Removed => (
            format!("{title} was removed from your library"),
            "You can add it back anytime from the catalogue.".into(),
        ),
    }
}

/// The favourite toast's title and message.
pub fn favorite_toast_text(title: &str, mutation: ToastMutation) -> (String, String) {
    let message = match mutation {
        ToastMutation::Added => "Was added to your favorites for quicker access.",
        ToastMutation::Removed => "Was removed from your favorites.",
    };
    (title.to_string(), message.to_string())
}

/// `color` is the caller's override, else the dominant colour of the
/// toast's colour source (looked up through the cache by the caller).
pub fn library_toast(game: &Obj, mutation: ToastMutation, color: Option<String>) -> GameToast {
    let (title, message) = library_toast_text(game_title(game), mutation);
    GameToast {
        title,
        message,
        image_url: game_toast_visual(game).image_url,
        color,
    }
}

pub fn favorite_toast(game: &Obj, mutation: ToastMutation, color: Option<String>) -> GameToast {
    let (title, message) = favorite_toast_text(game_title(game), mutation);
    GameToast {
        title,
        message,
        image_url: game_toast_visual(game).image_url,
        color,
    }
}

fn game_title(game: &Obj) -> &str {
    game.get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
}

/// The colour (or none) found for each picture address, for the life of
/// the window.
#[derive(Debug, Default)]
pub struct DominantColorCache {
    colors: HashMap<String, Option<String>>,
}

impl DominantColorCache {
    /// A known answer, `None` when the picture still has to be read.
    pub fn get(&self, image_url: &str) -> Option<Option<String>> {
        self.colors.get(image_url).cloned()
    }

    pub fn insert(&mut self, image_url: &str, color: Option<String>) {
        self.colors.insert(image_url.to_string(), color);
    }
}
