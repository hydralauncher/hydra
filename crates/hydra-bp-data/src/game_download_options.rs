//! The download modal's repacks of a game.
//!
//! 1. The user's download sources (the `downloadSources` LevelDB sublevel,
//!    newest first). None: "no-configured-sources".
//! 2. A game whose `downloadSources` is a known empty list:
//!    "no-game-sources", nothing is asked.
//! 3. `GET /games/{shop}/{objectId}/download-sources?take=100&skip=0&downloadSourceIds[]=..`
//!    (no auth), filtered to what can be downloaded (multi-part hoster
//!    links only with the `MULTIPART_HOSTER_DOWNLOADS` feature). None:
//!    "no-download-options".
//! 4. `POST /hosters/availability` for the VikingFile links; the offline
//!    ones join `unavailableUris`.
//!
//! [`fetch_download_options`] runs the steps on a worker and reports each
//! state as it changes; the caller drops the reports of a request it no
//! longer wants (`signal.cancelled`).

use hydra_core::api::{HydraApi, Options};
use hydra_core::repacks;
use hydra_db::{Db, keys};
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

pub fn known_game_sources_empty_state_reason(
    download_sources: Option<&[String]>,
) -> Option<EmptyStateReason> {
    download_sources
        .filter(|sources| sources.is_empty())
        .map(|_| EmptyStateReason::NoGameSources)
}

impl DownloadOptionsState {
    /// The state before a load (and after its inputs change): `should_load` is
    /// whether the modal is visible and the game isn't a custom one.
    pub fn initial(should_load: bool, known: Option<EmptyStateReason>) -> Self {
        let loading = should_load && known.is_none();
        Self {
            is_checking_sources: loading,
            is_loading: loading,
            empty_state_reason: if should_load { known } else { None },
            ..Default::default()
        }
    }

    /// The state without a fetch: not loading, or a known empty list.
    pub fn settled(should_load: bool, known: Option<EmptyStateReason>) -> Self {
        Self {
            empty_state_reason: if should_load { known } else { None },
            ..Default::default()
        }
    }
}

/// Newest first by `createdAt` (by the raw value, a missing one last;
/// strings compare as strings).
pub fn sorted_download_sources(db: &Db) -> Result<Vec<Value>, hydra_db::Error> {
    let mut sources = db.values::<Value>(keys::DOWNLOAD_SOURCES)?;
    sort_download_sources(&mut sources);
    Ok(sources)
}

fn compare_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x
            .as_f64()
            .partial_cmp(&y.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal),
        _ => a
            .as_str()
            .unwrap_or_default()
            .cmp(b.as_str().unwrap_or_default()),
    }
}

/// [`sorted_download_sources`]' order on a list.
fn sort_download_sources(sources: &mut [Value]) {
    sources.sort_by(|a, b| {
        let key = |v: &Value| v.get("createdAt").filter(|c| !c.is_null()).cloned();
        match (key(a), key(b)) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(x), Some(y)) => compare_values(&y, &x),
        }
    });
}

/// `report` gets each state in order (one per step). Blocking: run it on a
/// worker.
pub fn fetch_download_options(
    db: &Db,
    api: &HydraApi,
    shop: &str,
    object_id: &str,
    known: Option<EmptyStateReason>,
    multipart_hoster_downloads: bool,
    mut report: impl FnMut(&DownloadOptionsState),
) -> DownloadOptionsState {
    let mut state = DownloadOptionsState {
        is_checking_sources: true,
        ..Default::default()
    };
    report(&state);

    let sources = sorted_download_sources(db).unwrap_or_default();
    state.local_download_sources = sources.clone();
    if sources.is_empty() {
        state.download_options.clear();
        state.is_checking_sources = false;
        state.is_loading = false;
        state.empty_state_reason = Some(EmptyStateReason::NoConfiguredSources);
        report(&state);
        return state;
    }
    report(&state);

    if let Some(reason) = known {
        state.download_options.clear();
        state.is_checking_sources = false;
        state.is_loading = false;
        state.empty_state_reason = Some(reason);
        report(&state);
        return state;
    }

    state.is_checking_sources = false;
    state.is_loading = true;
    report(&state);

    let mut query: Vec<(&str, String)> = vec![("take", "100".into()), ("skip", "0".into())];
    for source in &sources {
        if let Some(id) = source.get("id").and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        }) {
            query.push(("downloadSourceIds[]", id));
        }
    }
    let path = format!("/games/{shop}/{object_id}/download-sources");
    let options = match api.get(&path, &query, Options::public()) {
        Ok(Value::Array(items)) => repacks::filter_downloadable(items, multipart_hoster_downloads),
        Ok(_) => Vec::new(),
        Err(_) => {
            state.download_options.clear();
            state.empty_state_reason = Some(EmptyStateReason::NoDownloadOptions);
            state.is_checking_sources = false;
            state.is_loading = false;
            report(&state);
            return state;
        }
    };

    state.empty_state_reason = options
        .is_empty()
        .then_some(EmptyStateReason::NoDownloadOptions);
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
