use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::feed::Download;

#[derive(Serialize, Deserialize)]
pub struct KnownMatches {
    version: u32,
    titles: String,
    pages: HashMap<u64, Vec<String>>,
}

pub fn key(download: &Download) -> u64 {
    let mut hasher = DefaultHasher::new();
    (&download.title, &download.platform).hash(&mut hasher);
    hasher.finish()
}

impl KnownMatches {
    pub fn new(version: u32, titles: &str) -> Self {
        Self {
            version,
            titles: titles.to_string(),
            pages: HashMap::new(),
        }
    }

    pub fn open(path: &Path, version: u32, titles: &str) -> Option<Self> {
        let file = BufReader::new(File::open(path).ok()?);
        let known: Self = serde_json::from_reader(file).ok()?;
        (known.version == version && known.titles == titles).then_some(known)
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        serde_json::to_writer(&mut out, self)?;
        out.flush()
    }

    pub fn contains(&self, key: u64) -> bool {
        self.pages.contains_key(&key)
    }

    pub fn pages(&self, key: u64) -> &[String] {
        self.pages.get(&key).map_or(&[], Vec::as_slice)
    }

    pub fn insert(&mut self, key: u64, pages: Vec<String>) {
        self.pages.insert(key, pages);
    }

    pub fn keep_only(&mut self, keys: &[u64]) {
        let used: std::collections::HashSet<&u64> = keys.iter().collect();
        self.pages.retain(|key, _| used.contains(key));
    }
}
