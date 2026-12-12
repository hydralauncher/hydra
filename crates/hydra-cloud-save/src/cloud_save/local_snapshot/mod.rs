mod build;
mod guardrails;
pub(crate) mod types;

use crate::cloud_save::error::Error;

pub use types::{BuildLocalGameSnapshotInput, LocalGameSnapshotWithHash};

pub async fn build_local_game_snapshot(
    input: BuildLocalGameSnapshotInput,
) -> Result<LocalGameSnapshotWithHash, Error> {
    tokio::task::spawn_blocking(move || build::build_snapshot(input))
        .await
        .map_err(|error| Error::from_reason(error.to_string()))?
        .map_err(Error::from_reason)
}
