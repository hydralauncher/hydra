//! The catalogue's titles (`GET /catalogue/titles`), which downloads are
//! matched against.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::marker::PhantomData;
use std::ops::Deref;
use std::path::Path;

use serde::de::{Deserialize, Deserializer, SeqAccess, Visitor};
use serde_json::value::RawValue;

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
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Text<'a>(#[serde(borrow)] pub Cow<'a, str>);

impl Deref for Text<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

#[derive(serde::Deserialize)]
pub struct SteamGame<'a> {
    #[serde(borrow)]
    pub id: Text<'a>,
    #[serde(borrow)]
    pub title: Text<'a>,
    #[serde(borrow)]
    pub english_title: Option<Text<'a>>,
    pub group: u32,
}

/// An Epic listing and the page that shows it, which can be a Steam page.
#[derive(serde::Deserialize)]
pub struct EpicListing<'a> {
    #[serde(borrow)]
    pub object_id: Text<'a>,
    #[serde(borrow)]
    pub title: Text<'a>,
    #[serde(borrow)]
    pub shop: Text<'a>,
    #[serde(borrow)]
    pub page_id: Text<'a>,
    #[serde(borrow)]
    pub kind: Text<'a>,
    pub group: u32,
    #[serde(borrow)]
    pub executable_id: Option<Text<'a>>,
}

impl EpicListing<'_> {
    fn page(&self) -> GameId {
        GameId::new(&self.shop, &self.page_id)
    }
}

#[derive(serde::Deserialize)]
pub struct ConsoleGame<'a> {
    #[serde(borrow)]
    pub id: Text<'a>,
    #[serde(borrow)]
    pub title: Text<'a>,
    #[serde(borrow)]
    pub alternate_names: Vec<Text<'a>>,
    #[serde(borrow)]
    pub skus: Vec<Text<'a>>,
}

#[derive(serde::Deserialize)]
pub struct PcGames<'a> {
    #[serde(borrow)]
    pub steam: Vec<SteamGame<'a>>,
    #[serde(borrow)]
    pub epic: Vec<EpicListing<'a>>,
}

struct Checked<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for Checked<T> {
    type Value = Self;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self, A::Error> {
        while items.next_element::<T>()?.is_some() {
            crate::work_pace::rest();
        }
        Ok(self)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Checked<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(Self(PhantomData))
    }
}

#[derive(serde::Deserialize)]
struct Contents<'a> {
    #[serde(borrow, rename = "steam")]
    _steam: Checked<SteamGame<'a>>,
    #[serde(borrow, rename = "epic")]
    _epic: Checked<EpicListing<'a>>,
    #[serde(borrow)]
    launchbox: HashMap<String, Checked<ConsoleGame<'a>>>,
}

#[derive(serde::Deserialize)]
struct EpicGames<'a> {
    #[serde(borrow)]
    epic: Vec<EpicListing<'a>>,
}

#[derive(serde::Deserialize)]
struct ConsoleGames<'a> {
    /// By platform key, such as `ps2`.
    #[serde(borrow)]
    launchbox: HashMap<String, &'a RawValue>,
}

pub struct Catalogue {
    json: Box<[u8]>,
    pub platforms: Vec<String>,
}

impl Catalogue {
    /// Reads the titles as the API sends them: JSON compressed with zstd.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        Self::parse(zstd::decode_all(File::open(path)?)?)
    }

    fn parse(json: Vec<u8>) -> std::io::Result<Self> {
        let contents: Contents = serde_json::from_slice(&json)?;
        let platforms = contents.launchbox.into_keys().collect();
        Ok(Self {
            json: json.into(),
            platforms,
        })
    }

    pub fn pc_games(&self) -> PcGames<'_> {
        serde_json::from_slice(&self.json).expect("the titles were checked")
    }

    pub fn console_games(&self, platform: &str) -> Vec<ConsoleGame<'_>> {
        let consoles: ConsoleGames =
            serde_json::from_slice(&self.json).expect("the titles were checked");
        consoles
            .launchbox
            .get(platform)
            .map_or_else(Vec::new, |games| {
                serde_json::from_str(games.get()).expect("the titles were checked")
            })
    }

    /// The pages of Epic ids that are not page ids themselves.
    pub fn epic_pages(&self) -> HashMap<String, GameId> {
        let EpicGames { epic } =
            serde_json::from_slice(&self.json).expect("the titles were checked");
        let mut pages = HashMap::new();
        let mut ambiguous = Vec::new();
        for listing in &epic {
            let Some(id) = &listing.executable_id else {
                continue;
            };
            let page = listing.page();
            let known = pages.insert(id.to_string(), page.clone());
            if known.is_some_and(|known| known != page) {
                ambiguous.push(id);
            }
        }
        for id in ambiguous {
            pages.remove(&**id);
        }
        for listing in &epic {
            pages.insert(listing.object_id.to_string(), listing.page());
        }
        pages.retain(|id, page| page.shop != "epic" || page.object_id != *id);
        pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_titles_are_checked_when_read() {
        let read = |json: &str| Catalogue::parse(json.as_bytes().to_vec());
        let titles = read(
            r#"{"steam":[["1","A \"B\"",null,0],["2","C","D",7]],
                "epic":[["e","T","steam","2","game",7,"x"],["f","U","epic","f","demo",0,null]],
                "launchbox":{"ps2":[["9","P",["Q"],["SLUS-1"]]]},"other":1}"#,
        )
        .unwrap();
        let games = titles.pc_games();
        assert_eq!(&*games.steam[0].title, "A \"B\"");
        assert_eq!(games.steam[1].english_title.as_deref(), Some("D"));
        assert_eq!((&*games.epic[0].page_id, games.epic[0].group), ("2", 7));
        assert_eq!(titles.platforms, ["ps2"]);
        assert_eq!(&*titles.console_games("ps2")[0].skus[0], "SLUS-1");
        assert!(titles.console_games("wii").is_empty());
        let pages = titles.epic_pages();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages["x"], GameId::new("steam", "2"));
        for broken in [
            r#"{"steam":[],"epic":[]}"#,
            r#"{"steam":[["1","A",null]],"epic":[],"launchbox":{}}"#,
            r#"{"steam":[["1","A",null,0,1]],"epic":[],"launchbox":{}}"#,
            r#"{"steam":[],"epic":[["e"]],"launchbox":{}}"#,
            r#"{"steam":[],"epic":[],"launchbox":{"ps2":[["9","P",[1],[]]]}}"#,
            r#"{"steam":[],"epic":[],"launchbox":{}} x"#,
        ] {
            assert!(read(broken).is_err(), "{broken}");
        }
    }
}
