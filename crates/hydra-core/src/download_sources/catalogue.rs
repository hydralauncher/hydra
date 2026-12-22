//! The catalogue's titles (`GET /catalogue/titles`), which downloads are
//! matched against.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use serde::Deserialize;

/// A game page of the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameId {
    pub shop: String,
    pub object_id: String,
}

impl GameId {
    pub fn new(shop: &str, object_id: &str) -> Self {
        Self {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
        }
    }

    pub fn steam(object_id: &str) -> Self {
        Self::new("steam", object_id)
    }

    /// `shop:objectId`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }
}

#[derive(Deserialize)]
#[serde(from = "(String, String, Option<String>, u32)")]
pub struct SteamGame {
    pub id: String,
    pub title: String,
    pub english_title: Option<String>,
    pub group: u32,
}

impl From<(String, String, Option<String>, u32)> for SteamGame {
    fn from((id, title, english_title, group): (String, String, Option<String>, u32)) -> Self {
        Self {
            id,
            title,
            english_title,
            group,
        }
    }
}

type EpicRow = (String, String, String, String, String, u32, Option<String>);

/// An Epic listing and the page that shows it, which can be a Steam page.
#[derive(Deserialize)]
#[serde(from = "EpicRow")]
pub struct EpicListing {
    pub object_id: String,
    pub title: String,
    pub page: GameId,
    pub kind: String,
    pub group: u32,
    pub executable_id: Option<String>,
}

impl From<EpicRow> for EpicListing {
    fn from((object_id, title, shop, page_id, kind, group, executable_id): EpicRow) -> Self {
        Self {
            object_id,
            title,
            page: GameId {
                shop,
                object_id: page_id,
            },
            kind,
            group,
            executable_id,
        }
    }
}

#[derive(Deserialize)]
#[serde(from = "(String, String, Vec<String>, Vec<String>)")]
pub struct ConsoleGame {
    pub id: String,
    pub title: String,
    pub alternate_names: Vec<String>,
    pub skus: Vec<String>,
}

impl From<(String, String, Vec<String>, Vec<String>)> for ConsoleGame {
    fn from(
        (id, title, alternate_names, skus): (String, String, Vec<String>, Vec<String>),
    ) -> Self {
        Self {
            id,
            title,
            alternate_names,
            skus,
        }
    }
}

#[derive(Deserialize)]
pub struct Catalogue {
    pub steam: Vec<SteamGame>,
    pub epic: Vec<EpicListing>,
    /// By platform key, such as `ps2`.
    pub launchbox: HashMap<String, Vec<ConsoleGame>>,
}

impl Catalogue {
    /// Reads the titles as the API sends them: JSON compressed with zstd.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let json = zstd::decode_all(File::open(path)?)?;
        Ok(serde_json::from_slice(&json)?)
    }

    /// The pages of Epic ids that are not page ids themselves.
    pub fn epic_pages(&self) -> HashMap<String, GameId> {
        let mut pages = HashMap::new();
        let mut ambiguous = Vec::new();
        for listing in &self.epic {
            let Some(id) = &listing.executable_id else {
                continue;
            };
            let known = pages.insert(id.clone(), listing.page.clone());
            if known.is_some_and(|known| known != listing.page) {
                ambiguous.push(id);
            }
        }
        for id in ambiguous {
            pages.remove(id);
        }
        for listing in &self.epic {
            pages.insert(listing.object_id.clone(), listing.page.clone());
        }
        pages.retain(|id, page| page.shop != "epic" || page.object_id != *id);
        pages
    }
}
