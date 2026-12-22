//! One source's matched downloads on disk: a JSON list per game, then the
//! list of games, then where that list starts (8 bytes, little endian).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufWriter, Read, Result, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::feed::Download;

const FOOTER_BYTES: u64 = 8;

#[derive(Serialize, Deserialize)]
struct Footer {
    name: String,
    /// `shop:objectId` to where its list starts and how long it is.
    games: HashMap<String, (u64, u32)>,
}

pub struct IndexFile {
    path: PathBuf,
    contents: Footer,
}

fn text<'a>(item: &'a Value, key: &str) -> &'a str {
    item.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The download as the game page lists it.
fn item(download: &Download, created_at: &str) -> Value {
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
            games: HashMap::with_capacity(games.len()),
        };
        let mut offset = 0;
        for (game, downloads) in games {
            let known = previous.map(|index| index.downloads(game));
            // keyed: a source can list any number of downloads for one game
            let known: Option<HashMap<_, _>> = known.as_ref().map(|items| {
                items
                    .iter()
                    .map(|item| {
                        let key = (text(item, "title"), text(item, "uploadDate"));
                        (key, text(item, "createdAt"))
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
            footer
                .games
                .insert(game.clone(), (offset, bytes.len() as u32));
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
        self.contents.games.contains_key(game)
    }

    pub fn games(&self) -> impl Iterator<Item = &String> {
        self.contents.games.keys()
    }

    pub fn downloads(&self, game: &str) -> Vec<Value> {
        let Some((offset, length)) = self.contents.games.get(game) else {
            return Vec::new();
        };
        let read = || -> Result<Vec<Value>> {
            let mut file = File::open(&self.path)?;
            file.seek(SeekFrom::Start(*offset))?;
            let mut bytes = vec![0; *length as usize];
            file.read_exact(&mut bytes)?;
            Ok(serde_json::from_slice(&bytes)?)
        };
        read().unwrap_or_else(|error| {
            log::error!("[download-sources] read {}: {error}", self.path.display());
            Vec::new()
        })
    }
}
