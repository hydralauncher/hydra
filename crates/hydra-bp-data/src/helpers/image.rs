//! Which picture of a game Big Picture shows, and how a stored image
//! address becomes one the image loader reads (`local:` for a file on disk,
//! forward slashes).

use crate::{Obj, text};

/// Web, `data:` and `blob:` addresses as they are; `local:` paths and
/// absolute paths as `local:` with forward slashes; anything else with
/// forward slashes; empty for nothing.
pub fn resolve_image_source(image_url: Option<&str>) -> String {
    let Some(url) = image_url.map(str::trim).filter(|u| !u.is_empty()) else {
        return String::new();
    };
    if ["http://", "https://", "data:", "blob:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        return url.to_string();
    }
    if let Some(path) = url.strip_prefix("local:") {
        return format!("local:{}", path.replace('\\', "/"));
    }
    let normalized = url.replace('\\', "/");
    let bytes = normalized.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    if drive || normalized.starts_with('/') {
        return format!("local:{normalized}");
    }
    normalized
}

/// The resolved, non-empty, first-seen-only sources of `keys`.
fn unique_sources(game: &Obj, keys: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in keys {
        let source = resolve_image_source(text(Some(game), key));
        if !source.is_empty() && !out.contains(&source) {
            out.push(source);
        }
    }
    out
}

/// Cover, library image, icon.
pub fn game_image_sources(game: &Obj) -> Vec<String> {
    unique_sources(game, &["coverImageUrl", "libraryImageUrl", "iconUrl"])
}

/// Library image, cover, custom icon, icon.
pub fn game_landscape_image_sources(game: &Obj) -> Vec<String> {
    unique_sources(
        game,
        &[
            "libraryImageUrl",
            "coverImageUrl",
            "customIconUrl",
            "iconUrl",
        ],
    )
}

/// The first of the custom hero, the hero, the library image, the custom
/// icon and the icon.
pub fn game_horizontal_image_source(game: &Obj) -> String {
    [
        "customHeroImageUrl",
        "libraryHeroImageUrl",
        "libraryImageUrl",
        "customIconUrl",
        "iconUrl",
    ]
    .iter()
    .map(|key| resolve_image_source(text(Some(game), key)))
    .find(|source| !source.is_empty())
    .unwrap_or_default()
}

/// The cover, else the library image, else the icon (not resolved; an empty
/// string is kept).
pub fn game_cover_image_source(game: &Obj) -> Option<String> {
    text(Some(game), "coverImageUrl")
        .or_else(|| text(Some(game), "libraryImageUrl"))
        .or_else(|| text(Some(game), "iconUrl"))
        .map(str::to_string)
}

/// The library image, else the cover, else the icon.
pub fn game_landscape_image_source(game: &Obj) -> Option<String> {
    text(Some(game), "libraryImageUrl")
        .or_else(|| text(Some(game), "coverImageUrl"))
        .or_else(|| text(Some(game), "iconUrl"))
        .map(str::to_string)
}
