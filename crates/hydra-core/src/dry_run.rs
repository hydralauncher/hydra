//! Test switches that keep writes to the account (and the save files they
//! would replace) from happening while the app is exercised.

use serde_json::Value;

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

/// `HYDRA_CLOUD_SAVE_DRY_RUN=1`: every cloud save network write is logged
/// and skipped: v2 uploads (prepare, file PUTs, commit), restores and
/// downloads, snapshot deletions.
pub fn cloud_save() -> bool {
    flag("HYDRA_CLOUD_SAVE_DRY_RUN")
}

/// The guard for one cloud save write: true (and a log line) when it must
/// be skipped.
pub fn skip_cloud_save(what: &str) -> bool {
    if !cloud_save() {
        return false;
    }
    log::info!("[Cloud Save] dry run: skipped {what}");
    eprintln!("[cloud-save] dry run: skipped {what}");
    true
}

/// The error a skipped write answers with (callers treat it as a failure,
/// so nothing local records a write that didn't happen).
pub const CLOUD_SAVE_DRY_RUN_ERROR: &str = "cloud_save_dry_run";

/// `HYDRA_SOUVENIR_DRY_RUN=1` (also on with `HYDRA_LIBRARY_SYNC_DRY_RUN` and
/// `HYDRA_DEV_SOUVENIR_SYNC_MOCK`): every souvenir write is answered
/// locally. The grouped souvenir worker's upload reservation, picture PUT
/// and achievements PUT (`souvenir_worker/host.rs`), and any other write
/// to a souvenir path (`/profile/souvenirs/…`, `/users/…/souvenirs/…`,
/// `/presigned-urls/achievement-image`: delete, visibility, like, report)
/// through [`souvenir_write`].
pub fn souvenirs() -> bool {
    flag("HYDRA_SOUVENIR_DRY_RUN")
        || flag("HYDRA_LIBRARY_SYNC_DRY_RUN")
        || flag("HYDRA_DEV_SOUVENIR_SYNC_MOCK")
}

/// `HYDRA_SOUVENIR_DRY_RUN=<error code>`: the code the dry run's upload
/// reservation fails with (None for `1` / `true`: everything succeeds).
pub fn souvenir_failure() -> Option<String> {
    let value = std::env::var("HYDRA_SOUVENIR_DRY_RUN").ok()?;
    let value = value.trim();
    (!value.is_empty() && !matches!(value, "0" | "1" | "true")).then(|| value.to_string())
}

/// A souvenir write's local answer in the dry run (None: send it).
pub fn souvenir_write(method: &str, path: &str) -> Option<Value> {
    if method.eq_ignore_ascii_case("get") || !souvenirs() {
        return None;
    }
    let path = path.split('?').next().unwrap_or_default();
    let souvenir_path = path.starts_with("/profile/souvenirs/")
        || path == "/presigned-urls/achievement-image"
        || (path.starts_with("/users/") && path.contains("/souvenirs/"));
    if !souvenir_path {
        return None;
    }
    log::info!("[souvenir dry run] skipped {method} {path}");
    Some(Value::Object(Default::default()))
}
