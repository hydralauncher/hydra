//! One source's matched downloads on disk: a JSON list per game, then the
//! list of games, then where that list starts (8 bytes, little endian).

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::File;
use std::io::{BufWriter, Read, Result, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::feed::Download;

const FOOTER_BYTES: u64 = 8;

#[derive(Serialize, Deserialize)]
struct Footer {
    name: String,
    /// `shop:objectId` to where its list starts and how long it is.
    games: Games,
}

struct Game {
    key_end: u32,
    length: u32,
    offset: u64,
}

#[derive(Default)]
struct Games {
    keys: String,
    games: Vec<Game>,
}

impl Games {
    fn push(&mut self, key: &str, (offset, length): (u64, u32)) {
        self.keys.push_str(key);
        self.games.push(Game {
            key_end: self.keys.len() as u32,
            length,
            offset,
        });
    }

    fn key(&self, index: usize) -> &str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.games[previous].key_end);
        &self.keys[start as usize..self.games[index].key_end as usize]
    }

    fn list(&self, index: usize) -> (u64, u32) {
        let game = &self.games[index];
        (game.offset, game.length)
    }

    fn iter(&self) -> impl Iterator<Item = (&str, (u64, u32))> {
        (0..self.games.len()).map(|index| (self.key(index), self.list(index)))
    }

    fn get(&self, key: &str) -> Option<(u64, u32)> {
        let (mut low, mut high) = (0, self.games.len());
        while low < high {
            let middle = low + (high - low) / 2;
            match self.key(middle).cmp(key) {
                Ordering::Equal => return Some(self.list(middle)),
                Ordering::Less => low = middle + 1,
                Ordering::Greater => high = middle,
            }
        }
        None
    }

    fn sorted(&self) -> Self {
        let mut order: Vec<usize> = (0..self.games.len()).collect();
        order.sort_by(|a, b| self.key(*a).cmp(self.key(*b)));
        let mut sorted = Self {
            keys: String::with_capacity(self.keys.len()),
            games: Vec::with_capacity(self.games.len()),
        };
        for (position, index) in order.iter().enumerate() {
            let next = order.get(position + 1);
            if next.is_none_or(|next| self.key(*next) != self.key(*index)) {
                sorted.push(self.key(*index), self.list(*index));
            }
        }
        sorted
    }
}

impl Serialize for Games {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

impl<'de> Deserialize<'de> for Games {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct GamesVisitor;

        impl<'de> Visitor<'de> for GamesVisitor {
            type Value = Games;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a map of games")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Games, A::Error> {
                let mut games = Games::default();
                while let Some((key, list)) = map.next_entry::<String, (u64, u32)>()? {
                    games.push(&key, list);
                }
                Ok(games.sorted())
            }
        }

        deserializer.deserialize_map(GamesVisitor)
    }
}

pub struct IndexFile {
    path: PathBuf,
    contents: Footer,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Seen<'a> {
    #[serde(borrow)]
    title: Cow<'a, str>,
    #[serde(borrow)]
    upload_date: Cow<'a, str>,
    #[serde(borrow)]
    created_at: Cow<'a, str>,
}

/// The download as the game page lists it.
pub fn item(download: &Download, created_at: &str) -> Value {
    json!({
        "title": download.title,
        "fileSize": download.file_size,
        "uris": download.uris,
        "uriGroups": download.uri_groups,
        "platform": download.platform,
        "tags": download.tags,
        "filePassword": download.file_password,
        "defaultCommandArgs": download.launch_args,
        "uploadDate": download.upload_date,
        "createdAt": created_at,
    })
}

impl IndexFile {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let end = file.seek(SeekFrom::End(-(FOOTER_BYTES as i64)))?;
        let mut start = [0; FOOTER_BYTES as usize];
        file.read_exact(&mut start)?;
        file.seek(SeekFrom::Start(u64::from_le_bytes(start)))?;
        let mut footer = Vec::new();
        let length = end.saturating_sub(u64::from_le_bytes(start));
        file.take(length).read_to_end(&mut footer)?;
        Ok(Self {
            path: path.to_path_buf(),
            contents: serde_json::from_slice(&footer)?,
        })
    }

    /// Writes the index at `path`. Downloads that `previous` has keep the time
    /// they were first seen; in the first index that is their upload date.
    pub fn write(
        path: &Path,
        name: &str,
        games: &BTreeMap<String, Vec<&Download>>,
        previous: Option<&IndexFile>,
        now: &str,
    ) -> Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        let mut footer = Footer {
            name: name.to_string(),
            games: Games::default(),
        };
        let mut offset = 0;
        let mut previous_file = None;
        for (game, downloads) in games {
            crate::work_pace::rest();
            let known = previous.map(|index| (index, index.read(&mut previous_file, game)));
            let known: Option<Vec<Seen>> = known.as_ref().map(|(index, list)| index.parse(list));
            // keyed: a source can list any number of downloads for one game
            let known: Option<HashMap<_, _>> = known.as_ref().map(|items| {
                items
                    .iter()
                    .map(|item| {
                        let key = (&*item.title, &*item.upload_date);
                        (key, &*item.created_at)
                    })
                    .collect()
            });
            let mut items: Vec<Value> = Vec::with_capacity(downloads.len());
            let mut positions = HashMap::with_capacity(downloads.len());
            for download in downloads {
                let key = (download.title.as_str(), download.upload_date.as_str());
                let first_seen = match &known {
                    Some(known) => known.get(&key).copied().unwrap_or(now),
                    None => key.1.min(now),
                };
                let next = item(download, first_seen);
                match positions.entry(key) {
                    Entry::Occupied(position) => items[*position.get()] = next,
                    Entry::Vacant(position) => {
                        position.insert(items.len());
                        items.push(next);
                    }
                }
            }
            let bytes = serde_json::to_vec(&items)?;
            out.write_all(&bytes)?;
            footer.games.push(game, (offset, bytes.len() as u32));
            offset += bytes.len() as u64;
        }
        serde_json::to_writer(&mut out, &footer)?;
        out.write_all(&offset.to_le_bytes())?;
        out.into_inner()
            .map_err(|error| error.into_error())?
            .sync_all()
    }

    pub fn name(&self) -> &str {
        &self.contents.name
    }

    pub fn has(&self, game: &str) -> bool {
        self.contents.games.get(game).is_some()
    }

    pub fn games(&self) -> impl Iterator<Item = &str> {
        self.contents.games.iter().map(|(key, _)| key)
    }

    pub fn downloads(&self, game: &str) -> Vec<Value> {
        self.parse(&self.read(&mut None, game))
    }

    fn read(&self, file: &mut Option<File>, game: &str) -> Vec<u8> {
        let Some((offset, length)) = self.contents.games.get(game) else {
            return Vec::new();
        };
        let mut read = || -> Result<Vec<u8>> {
            let file = match file {
                Some(file) => file,
                None => file.insert(File::open(&self.path)?),
            };
            file.seek(SeekFrom::Start(offset))?;
            let mut bytes = vec![0; length as usize];
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        read().unwrap_or_else(|error| {
            self.log_unreadable(&error);
            Vec::new()
        })
    }

    fn parse<'a, T: Deserialize<'a>>(&self, list: &'a [u8]) -> Vec<T> {
        if list.is_empty() {
            return Vec::new();
        }
        serde_json::from_slice(list).unwrap_or_else(|error| {
            self.log_unreadable(&error);
            Vec::new()
        })
    }

    fn log_unreadable(&self, error: &dyn fmt::Display) {
        log::error!("[download-sources] read {}: {error}", self.path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_found_as_in_a_map() {
        let keys = ["steam:9", "epic:b", "steam:10", "", "steam:1", "épic:ü"];
        let expected: HashMap<String, (u64, u32)> = keys
            .iter()
            .enumerate()
            .map(|(index, key)| (key.to_string(), (index as u64 * 10, index as u32)))
            .collect();
        let games: Games =
            serde_json::from_str(&serde_json::to_string(&expected).unwrap()).unwrap();
        for (key, list) in &expected {
            assert_eq!(games.get(key), Some(*list));
        }
        for key in ["steam:", "steam:11", "steam:99", "a", "zz"] {
            assert_eq!(games.get(key), None);
        }
        let written = serde_json::to_string(&games).unwrap();
        let read: HashMap<String, (u64, u32)> = serde_json::from_str(&written).unwrap();
        assert_eq!(read, expected);
        let sorted: Vec<&str> = games.iter().map(|(key, _)| key).collect();
        assert!(sorted.is_sorted());
    }

    #[test]
    fn the_last_list_of_a_repeated_game_counts() {
        let games: Games = serde_json::from_str(r#"{"b":[1,1],"a":[2,2],"b":[3,3]}"#).unwrap();
        assert_eq!(games.get("b"), Some((3, 3)));
        assert_eq!(games.get("a"), Some((2, 2)));
        assert_eq!(games.iter().count(), 2);
        assert_eq!(Games::default().get("a"), None);
    }
}
