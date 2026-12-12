//! The Epic library snapshot in chunks of at most 250 games and 1 MiB.

use serde::Serialize;

use crate::error::{Result, err};
use crate::library::{EPIC_SNAPSHOT_MAX_GAMES, SnapshotGame};

pub const EPIC_SNAPSHOT_CHUNK_GAMES: usize = 250;
pub const EPIC_SNAPSHOT_MAX_CHUNKS: usize = 100;
pub const EPIC_SNAPSHOT_MAX_CHUNK_BYTES: usize = 1024 * 1024;

/// The body of PUT …/snapshot/chunks/:index.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub connection_id: String,
    pub total_chunks: usize,
    pub games: Vec<SnapshotGame>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Probe<'a> {
    connection_id: &'a str,
    total_chunks: usize,
    games: &'a [SnapshotGame],
}

/// The byte length of `value`'s compact JSON.
pub fn json_len(value: &impl Serialize) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |v| v.len())
}

pub fn build_chunks(connection_id: &str, games: &[SnapshotGame]) -> Result<Vec<Chunk>> {
    if games.len() > EPIC_SNAPSHOT_MAX_GAMES {
        return err("snapshot-too-large");
    }
    // Reserve the largest totalChunks representation before partitioning.
    let fits = |rows: &[SnapshotGame]| {
        rows.len() <= EPIC_SNAPSHOT_CHUNK_GAMES
            && json_len(&Probe {
                connection_id,
                total_chunks: EPIC_SNAPSHOT_MAX_CHUNKS,
                games: rows,
            }) <= EPIC_SNAPSHOT_MAX_CHUNK_BYTES
    };
    let mut chunks: Vec<Vec<SnapshotGame>> = vec![Vec::new()];
    for game in games {
        if !fits(std::slice::from_ref(game)) {
            return err("snapshot-too-large");
        }
        let current = chunks.last_mut().expect("one chunk");
        current.push(game.clone());
        if !fits(current) {
            let game = current.pop().expect("just pushed");
            chunks.push(vec![game]);
        }
    }
    if chunks.len() > EPIC_SNAPSHOT_MAX_CHUNKS {
        return err("snapshot-too-large");
    }
    let total = chunks.len();
    Ok(chunks
        .into_iter()
        .map(|games| Chunk {
            connection_id: connection_id.to_string(),
            total_chunks: total,
            games,
        })
        .collect())
}
