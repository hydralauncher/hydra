use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tokio::io::AsyncWriteExt;

use crate::cloud_save::error::Error;
use crate::cloud_save::http::blob_http_client;

use super::validation::{validate_hash, validate_path_component, validate_size};

fn build_paths(temp_root: &str, snapshot_id: &str, hash: &str) -> (PathBuf, PathBuf) {
    let directory = Path::new(temp_root)
        .join("hydra-cloud-saves")
        .join(snapshot_id);
    (
        directory.join(format!("{hash}.blob")),
        directory.join(format!("{hash}.blob.part")),
    )
}

async fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn download_error(stage: &str, error: reqwest::Error) -> String {
    format!("{stage}: {}", error.without_url())
}

async fn download_blob(
    client: &reqwest::Client,
    download_url: String,
    expected_size: u64,
    final_path: &Path,
    partial_path: &Path,
) -> Result<(), String> {
    let mut response = client
        .get(download_url)
        .send()
        .await
        .map_err(|error| download_error("Failed to download restore blob", error))?
        .error_for_status()
        .map_err(|error| download_error("Failed to download restore blob", error))?;
    if response
        .content_length()
        .is_some_and(|content_length| content_length != expected_size)
    {
        return Err("cloud_save_restore_download_size_mismatch".to_string());
    }
    let parent = final_path
        .parent()
        .ok_or_else(|| "cloud_save_invalid_restore_temp_path".to_string())?;
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|error| format!("Failed to create restore temporary directory: {error}"))?;
    remove_if_exists(partial_path)
        .await
        .map_err(|error| format!("Failed to clear partial restore blob: {error}"))?;
    let mut output = tokio::fs::File::create(partial_path)
        .await
        .map_err(|error| format!("Failed to create temporary restore blob: {error}"))?;

    let mut downloaded_size = 0_u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| download_error("Failed to read restore blob response", error))?
    {
        downloaded_size = downloaded_size
            .checked_add(chunk.len() as u64)
            .ok_or_else(|| "cloud_save_restore_download_size_mismatch".to_string())?;
        if downloaded_size > expected_size {
            return Err("cloud_save_restore_download_size_mismatch".to_string());
        }
        output
            .write_all(&chunk)
            .await
            .map_err(|error| format!("Failed to write temporary restore blob: {error}"))?;
    }
    if downloaded_size != expected_size {
        return Err("cloud_save_restore_download_size_mismatch".to_string());
    }
    output
        .flush()
        .await
        .map_err(|error| format!("Failed to flush temporary restore blob: {error}"))?;
    output
        .sync_all()
        .await
        .map_err(|error| format!("Failed to sync temporary restore blob: {error}"))?;
    drop(output);

    remove_if_exists(final_path)
        .await
        .map_err(|error| format!("Failed to replace temporary restore blob: {error}"))?;
    tokio::fs::rename(partial_path, final_path)
        .await
        .map_err(|error| format!("Failed to finalize temporary restore blob: {error}"))
}

pub async fn download_restore_blob_to_temp(
    snapshot_id: String,
    hash: String,
    expected_size_bytes: f64,
    download_url: String,
    temp_root: String,
) -> Result<String, Error> {
    validate_path_component(&snapshot_id).map_err(Error::from_reason)?;
    validate_hash(&hash).map_err(Error::from_reason)?;
    validate_size(expected_size_bytes).map_err(Error::from_reason)?;
    if temp_root.is_empty() {
        return Err(Error::from_reason("cloud_save_invalid_restore_temp_root"));
    }

    let (final_path, partial_path) = build_paths(&temp_root, &snapshot_id, &hash);
    let client = blob_http_client().map_err(Error::from_reason)?;
    if let Err(error) = download_blob(
        client,
        download_url,
        expected_size_bytes as u64,
        &final_path,
        &partial_path,
    )
    .await
    {
        let _ = remove_if_exists(&partial_path).await;
        return Err(Error::from_reason(error));
    }

    Ok(final_path.to_string_lossy().to_string())
}

pub async fn cleanup_restore_temp_snapshot(
    snapshot_id: String,
    temp_root: String,
) -> Result<(), Error> {
    validate_path_component(&snapshot_id).map_err(Error::from_reason)?;
    if temp_root.is_empty() {
        return Err(Error::from_reason("cloud_save_invalid_restore_temp_root"));
    }
    let directory = Path::new(&temp_root)
        .join("hydra-cloud-saves")
        .join(snapshot_id);
    match tokio::fs::remove_dir_all(directory).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(Error::from_reason(format!(
            "Failed to clean restore temporary directory: {error}"
        ))),
    }
}
