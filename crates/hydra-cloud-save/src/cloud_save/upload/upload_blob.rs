use reqwest::header::{HeaderValue, CONTENT_LENGTH};

use crate::cloud_save::error::Error;
use crate::cloud_save::http::blob_http_client;

fn upload_error(error: reqwest::Error) -> Error {
    Error::from_reason(format!(
        "Failed to upload local save file: {}",
        error.without_url()
    ))
}

pub async fn upload_local_save_blob(
    absolute_path: String,
    upload_url: String,
    content_length: String,
    checksum_sha256: String,
) -> Result<(), Error> {
    let expected_size = content_length
        .parse::<u64>()
        .map_err(|_| Error::from_reason("Invalid upload Content-Length"))?;
    let content_length_header = HeaderValue::from_str(&content_length)
        .map_err(|_| Error::from_reason("Invalid upload Content-Length"))?;
    let checksum_header = HeaderValue::from_str(&checksum_sha256)
        .map_err(|_| Error::from_reason("Invalid upload SHA-256 checksum"))?;
    if checksum_sha256.is_empty() {
        return Err(Error::from_reason("Invalid upload SHA-256 checksum"));
    }

    let file = tokio::fs::File::open(&absolute_path)
        .await
        .map_err(|error| Error::from_reason(format!("Failed to open local save file: {error}")))?;
    let metadata = file.metadata().await.map_err(|error| {
        Error::from_reason(format!("Failed to inspect local save file: {error}"))
    })?;
    if !metadata.is_file() {
        return Err(Error::from_reason("Local save path is not a file"));
    }
    if metadata.len() != expected_size {
        return Err(Error::from_reason("cloud_save_upload_source_size_changed"));
    }

    let response = blob_http_client()
        .map_err(Error::from_reason)?
        .put(upload_url)
        .header(CONTENT_LENGTH, content_length_header)
        .header("x-amz-checksum-sha256", checksum_header)
        .body(file)
        .send()
        .await
        .map_err(upload_error)?;
    if matches!(response.status().as_u16(), 401 | 403) {
        return Err(Error::from_reason("cloud_save_upload_url_expired"));
    }
    response.error_for_status().map_err(upload_error)?;

    Ok(())
}
