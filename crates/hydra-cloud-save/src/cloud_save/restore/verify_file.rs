use crate::cloud_save::error::Error;
use crate::cloud_save::hashing::hash_file;

use super::types::VerifyDownloadedRestoreFileResult;
use super::validation::validate_hash;

pub async fn verify_downloaded_restore_file(
    temp_path: String,
    expected_hash: String,
) -> Result<VerifyDownloadedRestoreFileResult, Error> {
    validate_hash(&expected_hash).map_err(Error::from_reason)?;
    let actual_hash = tokio::task::spawn_blocking(move || hash_file(&temp_path))
        .await
        .map_err(|error| Error::from_reason(error.to_string()))?
        .map_err(|error| Error::from_reason(format!("Failed to hash restore file: {error}")))?;
    let ok = actual_hash == expected_hash;

    Ok(VerifyDownloadedRestoreFileResult {
        ok,
        reason: (!ok).then(|| "hash_mismatch".to_string()),
    })
}
