use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::model::Anchor;

const FILE_NAME: &str = "overlay-sessions.json";

#[derive(Serialize, Deserialize)]
pub(crate) struct Persisted {
    pub(crate) key: String,
    pub(crate) anchor: Anchor,
}

fn path() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|folder| folder.join(FILE_NAME))
}

pub(crate) fn load() -> Vec<Persisted> {
    path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(crate) fn save(sessions: &[Persisted]) {
    let Some(path) = path() else {
        return;
    };
    let Ok(bytes) = serde_json::to_vec(sessions) else {
        return;
    };
    if let Some(folder) = path.parent() {
        let _ = fs::create_dir_all(folder);
    }
    let partial = path.with_extension("json.partial");
    let written = fs::write(&partial, bytes).and_then(|()| fs::rename(&partial, &path));
    if let Err(error) = written {
        log::error!("The overlay sessions were not saved: {error}");
    }
}
