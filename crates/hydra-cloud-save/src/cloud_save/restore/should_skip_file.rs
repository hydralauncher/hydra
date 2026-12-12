use std::path::Path;

use crate::cloud_save::error::Error;
use crate::cloud_save::hashing::hash_file;

use super::validation::validate_hash;

fn should_skip(local_path: &str, expected_hash: &str) -> Result<bool, String> {
    let path = Path::new(local_path);
    if !path
        .try_exists()
        .map_err(|error| format!("Failed to inspect local restore file: {error}"))?
    {
        return Ok(false);
    }

    hash_file(local_path)
        .map(|actual_hash| actual_hash == expected_hash)
        .map_err(|error| format!("Failed to hash local restore file: {error}"))
}

pub async fn should_skip_restore_file(
    local_path: String,
    expected_hash: String,
) -> Result<bool, Error> {
    validate_hash(&expected_hash).map_err(Error::from_reason)?;
    tokio::task::spawn_blocking(move || should_skip(&local_path, &expected_hash))
        .await
        .map_err(|error| Error::from_reason(error.to_string()))?
        .map_err(Error::from_reason)
}
