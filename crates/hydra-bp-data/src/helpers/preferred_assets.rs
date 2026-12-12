//! A game's artwork, preferring the user's custom assets, then the shop
//! assets, then the record's own.

use serde_json::Value;

use super::image::resolve_image_source;
use crate::{Obj, text};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PreferredGameAssets {
    pub object_id: String,
    pub shop: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub logo_image_url: Option<String>,
    pub library_hero_image_url: Option<String>,
    pub library_image_url: Option<String>,
    pub cover_image_url: Option<String>,
    pub logo_position: Option<String>,
    /// The download sources, from the shop assets when they have the key, else
    /// the game's (`None`: neither has it).
    pub download_sources: Option<Value>,
}

/// The same plus the sources to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResolvedPreferredGameAssets {
    pub assets: PreferredGameAssets,
    pub icon_src: String,
    pub logo_src: String,
    pub hero_src: String,
    pub cover_src: String,
    pub landscape_src: String,
}

fn owned(value: Option<&str>) -> Option<String> {
    value.map(str::to_string)
}

pub fn preferred_game_assets(game: Option<&Obj>, assets: Option<&Obj>) -> PreferredGameAssets {
    let first = |pairs: &[(Option<&Obj>, &str)]| {
        owned(pairs.iter().find_map(|(record, key)| text(*record, key)))
    };
    PreferredGameAssets {
        object_id: first(&[(assets, "objectId"), (game, "objectId")]).unwrap_or_default(),
        shop: first(&[(assets, "shop"), (game, "shop")]).unwrap_or_else(|| "steam".into()),
        title: first(&[(assets, "title"), (game, "title")]).unwrap_or_default(),
        icon_url: first(&[
            (game, "customIconUrl"),
            (assets, "iconUrl"),
            (game, "iconUrl"),
        ]),
        logo_image_url: first(&[
            (game, "customLogoImageUrl"),
            (assets, "logoImageUrl"),
            (game, "logoImageUrl"),
        ]),
        library_hero_image_url: first(&[
            (game, "customHeroImageUrl"),
            (assets, "libraryHeroImageUrl"),
            (game, "libraryHeroImageUrl"),
        ]),
        library_image_url: first(&[(assets, "libraryImageUrl"), (game, "libraryImageUrl")]),
        cover_image_url: first(&[
            (game, "customCoverImageUrl"),
            (assets, "coverImageUrl"),
            (game, "coverImageUrl"),
        ]),
        logo_position: first(&[(assets, "logoPosition"), (game, "logoPosition")]),
        download_sources: match (assets, game) {
            (Some(assets), _) if assets.contains_key("downloadSources") => {
                assets.get("downloadSources").cloned()
            }
            (_, Some(game)) if game.contains_key("downloadSources") => {
                game.get("downloadSources").cloned()
            }
            _ => None,
        },
    }
}

/// The first source that resolves to an address.
fn first_resolved(sources: &[(Option<&Obj>, &str)]) -> String {
    sources
        .iter()
        .map(|(record, key)| resolve_image_source(text(*record, key)))
        .find(|source| !source.is_empty())
        .unwrap_or_default()
}

pub fn resolve_preferred_game_assets(
    game: Option<&Obj>,
    assets: Option<&Obj>,
) -> ResolvedPreferredGameAssets {
    let preferred = preferred_game_assets(game, assets);
    ResolvedPreferredGameAssets {
        icon_src: resolve_image_source(preferred.icon_url.as_deref()),
        logo_src: resolve_image_source(preferred.logo_image_url.as_deref()),
        hero_src: first_resolved(&[
            (game, "customHeroImageUrl"),
            (assets, "libraryHeroImageUrl"),
            (game, "libraryHeroImageUrl"),
            (assets, "libraryImageUrl"),
            (game, "libraryImageUrl"),
            (assets, "iconUrl"),
            (game, "iconUrl"),
        ]),
        cover_src: first_resolved(&[
            (game, "customCoverImageUrl"),
            (game, "customHeroImageUrl"),
            (assets, "coverImageUrl"),
            (game, "coverImageUrl"),
            (assets, "libraryImageUrl"),
            (game, "libraryImageUrl"),
            (assets, "iconUrl"),
            (game, "iconUrl"),
        ]),
        landscape_src: first_resolved(&[
            (game, "customHeroImageUrl"),
            (assets, "libraryImageUrl"),
            (game, "libraryImageUrl"),
            (assets, "coverImageUrl"),
            (game, "coverImageUrl"),
            (assets, "iconUrl"),
            (game, "iconUrl"),
        ]),
        assets: preferred,
    }
}
