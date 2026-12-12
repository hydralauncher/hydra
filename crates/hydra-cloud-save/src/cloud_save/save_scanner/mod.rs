mod glob;
mod scan_path;
mod scan_rules;
mod types;

use crate::cloud_save::error::Error;
use crate::cloud_save::path_resolution::ResolvedCloudSaveRule;

pub(crate) use scan_path::scan_resolved_path;
pub use types::ScannedCloudSaveRule;

pub async fn scan_resolved_save_rules(
    rules: Vec<ResolvedCloudSaveRule>,
) -> Result<Vec<ScannedCloudSaveRule>, Error> {
    tokio::task::spawn_blocking(move || scan_rules::scan_rules(rules))
        .await
        .map_err(|error| Error::from_reason(error.to_string()))?
        .map_err(Error::from_reason)
}
