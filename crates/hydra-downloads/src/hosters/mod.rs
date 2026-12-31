//! Turn a file hoster's page link into a direct download link (GoFile,
//! PixelDrain, Datanodes, Mediafire, FuckingFast, Rootz,
//! FileKeeper).
//!
//! [`scripts`] replaces most of these modules: one of them is only used until
//! the app has the script for its links.

pub mod datanodes;
pub mod filekeeper;
pub mod fuckingfast;
pub mod gofile;
pub mod mediafire;
pub mod pixeldrain;
pub mod rootz;
pub mod scripts;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use hydra_core::api::{HydraApi, Options as ApiOptions};
use serde_json::Value;

use crate::errors::{DlError, DlResult};

/// The /features flag that turns on multi-part hoster downloads.
pub const MULTIPART_HOSTER_DOWNLOADS_FEATURE: &str = "MULTIPART_HOSTER_DOWNLOADS";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// What the hosters need from the app.
#[derive(Clone)]
pub struct Context {
    pub api: Option<Arc<HydraApi>>,
    /// The app's data folder (gofile-guest-token.json lives there).
    pub user_data: PathBuf,
    pub scripts: Arc<scripts::Scripts>,
}

/// An async client that follows redirects, for the hosters' pages and APIs.
pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| client_builder().build().expect("hoster HTTP client"))
}

fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(crate::user_agent::browser())
        .connect_timeout(CONNECT_TIMEOUT)
}

/// A blocking Hydra API call off the async runtime.
pub(crate) async fn api_post(
    ctx: &Context,
    path: &str,
    body: Value,
    needs_subscription: bool,
) -> DlResult<Value> {
    let api = ctx
        .api
        .clone()
        .ok_or(DlError::Api(hydra_core::api::ApiError::NotLoggedIn))?;
    let path = path.to_string();
    tokio::task::spawn_blocking(move || {
        // signed in first, then the subscription
        if !api.is_logged_in() {
            return Err(DlError::Api(hydra_core::api::ApiError::NotLoggedIn));
        }
        if needs_subscription && !has_active_subscription(&api) {
            return Err(DlError::SubscriptionRequired);
        }
        api.post(&path, &body, ApiOptions::default())
            .map_err(DlError::from)
    })
    .await
    .map_err(|e| DlError::msg(e.to_string()))?
}

/// Whether the user's subscription is active: `subscription.expiresAt` of a
/// fresh /profile/me is in the future.
fn has_active_subscription(api: &HydraApi) -> bool {
    let active = |user: &Value| {
        user.get("subscription")
            .and_then(|s| s.get("expiresAt"))
            .and_then(Value::as_str)
            .and_then(hydra_core::library::parse_iso_millis)
            .is_some_and(|at| at > chrono::Utc::now().timestamp_millis())
    };
    if !api.is_logged_in() {
        return false;
    }
    if let Ok(user) = api.get(
        "/profile/me",
        &hydra_core::api::me_query(),
        ApiOptions::default(),
    ) && active(&user)
    {
        return true;
    }
    false
}

/// Whether GET /features (10s) lists multi-part hoster downloads; off on any
/// error.
pub async fn multipart_enabled(ctx: &Context) -> bool {
    let Some(api) = ctx.api.clone() else {
        // a test has no API to ask
        return cfg!(test);
    };
    tokio::task::spawn_blocking(move || {
        match api.get(
            "/features",
            &[],
            ApiOptions {
                needs_auth: false,
                timeout: Some(Duration::from_secs(10)),
            },
        ) {
            Ok(Value::Array(features)) => features
                .iter()
                .any(|f| f.as_str() == Some(MULTIPART_HOSTER_DOWNLOADS_FEATURE)),
            Ok(_) => false,
            Err(error) => {
                log::error!("[DownloadManager] Could not load feature flags: {error}");
                false
            }
        }
    })
    .await
    .unwrap_or(false)
}

/// An error unless multi-part hoster downloads are on.
pub async fn assert_multipart_enabled(ctx: &Context) -> DlResult<()> {
    if multipart_enabled(ctx).await {
        Ok(())
    } else {
        Err(DlError::msg("Multi-part hoster downloads are turned off."))
    }
}
