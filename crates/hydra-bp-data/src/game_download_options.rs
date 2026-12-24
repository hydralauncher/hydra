//! The download modal's repacks of a game.
//!
//! 1. The user's download sources, newest first. None:
//!    "no-configured-sources".
//! 2. The game's downloads in them ([`download_sources::downloads`]). None:
//!    "no-game-sources".
//! 3. Those that can be downloaded with the `enabled` downloaders (multi-part hoster links only with the
//!    `MULTIPART_HOSTER_DOWNLOADS` feature). None: "no-download-options".
//! 4. `POST /hosters/availability` for the VikingFile links; the offline
//!    ones join `unavailableUris`.
//!
//! [`fetch_download_options`] runs the steps on a worker and reports each
//! state as it changes; the caller drops the reports of a request it no
//! longer wants (`signal.cancelled`).

use hydra_core::api::{HydraApi, Options};
use hydra_core::download_sources;
use hydra_core::repacks::{self, Downloader};
use hydra_db::Db;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyStateReason {
    NoConfiguredSources,
    NoGameSources,
    NoDownloadOptions,
}

impl EmptyStateReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoConfiguredSources => "no-configured-sources",
            Self::NoGameSources => "no-game-sources",
            Self::NoDownloadOptions => "no-download-options",
        }
    }
}

/// The download options' state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadOptionsState {
    /// The repacks.
    pub download_options: Vec<Value>,
    /// The download sources, newest first
    pub local_download_sources: Vec<Value>,
    pub is_checking_sources: bool,
    pub is_loading: bool,
    pub empty_state_reason: Option<EmptyStateReason>,
}

impl DownloadOptionsState {
    /// The state before a load (and after its inputs change): `should_load` is
    /// whether the modal is visible and the game isn't a custom one.
    pub fn initial(should_load: bool) -> Self {
        Self {
            is_checking_sources: should_load,
            is_loading: should_load,
            ..Default::default()
        }
    }
}

/// `report` gets each state in order (one per step). Blocking: run it on a
/// worker.
pub fn fetch_download_options(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    multipart_hoster_downloads: bool,
    enabled: &[Downloader],
    mut report: impl FnMut(&DownloadOptionsState),
) -> DownloadOptionsState {
    let mut state = DownloadOptionsState {
        is_checking_sources: true,
        ..Default::default()
    };
    report(&state);

    let sources = download_sources::stored(db);
    let has_sources = !sources.is_empty();
    state.local_download_sources = sources;
    if !has_sources {
        state.download_options.clear();
        state.is_checking_sources = false;
        state.is_loading = false;
        state.empty_state_reason = Some(EmptyStateReason::NoConfiguredSources);
        report(&state);
        return state;
    }
    report(&state);

    let downloads = download_sources::downloads(db, shop, object_id);
    let reason = if downloads.is_empty() {
        EmptyStateReason::NoGameSources
    } else {
        EmptyStateReason::NoDownloadOptions
    };
    let options = repacks::filter_downloadable(downloads, multipart_hoster_downloads, enabled);
    state.empty_state_reason = options.is_empty().then_some(reason);
    state.download_options = options;
    state.is_checking_sources = false;
    state.is_loading = false;
    report(&state);
    if state.download_options.is_empty() {
        return state;
    }

    // the hosters' availability (its errors are an empty answer)
    let urls = repacks::hoster_availability_uris(&state.download_options);
    if urls.is_empty() {
        return state;
    }
    let results: Vec<(String, bool)> = api
        .post(
            "/hosters/availability",
            &json!({ "urls": urls }),
            Options::public(),
        )
        .ok()
        .and_then(|response| response.get("results").and_then(Value::as_array).cloned())
        .map(|results| {
            results
                .iter()
                .filter_map(|r| {
                    Some((
                        r.get("url")?.as_str()?.to_string(),
                        r.get("available")?.as_bool()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    if results.is_empty() {
        return state;
    }
    repacks::apply_hoster_availability(&mut state.download_options, &results);
    report(&state);
    state
}
