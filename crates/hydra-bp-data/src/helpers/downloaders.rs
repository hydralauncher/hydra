//! Which downloaders the download modal offers for a repack, and in which
//! order.

use std::collections::HashSet;

use hydra_core::repacks::{Downloader, downloaders_for_uri};
use serde_json::Value;

use crate::{Obj, field, truthy};

/// The preference holding a debrid token.
pub fn preference_key(downloader: Downloader) -> Option<&'static str> {
    match downloader {
        Downloader::RealDebrid => Some("realDebridApiToken"),
        Downloader::Premiumize => Some("premiumizeApiToken"),
        Downloader::AllDebrid => Some("allDebridApiToken"),
        Downloader::TorBox => Some("torBoxApiToken"),
        _ => None,
    }
}

/// The feature a downloader needs enabled.
pub fn feature_flag(downloader: Downloader) -> Option<&'static str> {
    match downloader {
        Downloader::Premiumize => Some("PREMIUMIZE"),
        Downloader::AllDebrid => Some("ALLDEBRID"),
        _ => None,
    }
}

/// No token needed, or the token is set.
pub fn is_configured(downloader: Downloader, preferences: Option<&Obj>) -> bool {
    match preference_key(downloader) {
        None => true,
        Some(key) => truthy(field(preferences, key)),
    }
}

/// VikingFile needs a subscription.
fn subscription_satisfied(downloader: Downloader, has_active_subscription: bool) -> bool {
    downloader != Downloader::VikingFile || has_active_subscription
}

fn feature_enabled(downloader: Downloader, enabled_features: Option<&[String]>) -> bool {
    match feature_flag(downloader) {
        None => true,
        Some(flag) => enabled_features.is_some_and(|f| f.iter().any(|e| e == flag)),
    }
}

/// Configured first, then unconfigured, torrent last.
fn sort_rank(downloader: Downloader, preferences: Option<&Obj>) -> u8 {
    if downloader == Downloader::Torrent {
        2
    } else if is_configured(downloader, preferences) {
        0
    } else {
        1
    }
}

/// By rank, keeping the given order within a rank.
pub fn sort_available_downloaders(
    downloaders: &[Downloader],
    preferences: Option<&Obj>,
) -> Vec<Downloader> {
    let mut sorted = downloaders.to_vec();
    sorted.sort_by_key(|d| sort_rank(*d, preferences));
    sorted
}

/// A downloader the modal offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloaderAvailability {
    pub downloader: Downloader,
    /// One of the repack's links is for this downloader.
    pub can_handle: bool,
    /// One of those links is not among the unavailable ones.
    pub has_available_uri: bool,
    /// Its token is set (and VikingFile has a subscription).
    pub is_configured: bool,
    pub is_available: bool,
    /// The first available link for it.
    pub available_uri: Option<String>,
}

/// Every downloader but Epic and Nimbus (and the feature-gated ones that
/// are off), available ones first, then the ones that can handle a link,
/// then the rest, otherwise in `Downloader` order.
pub fn downloader_availability_options(
    repack: &Obj,
    preferences: Option<&Obj>,
    enabled_features: Option<&[String]>,
    has_active_subscription: bool,
) -> Vec<DownloaderAvailability> {
    let strings = |key: &str| -> Vec<&str> {
        repack
            .get(key)
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };
    let unavailable: HashSet<&str> = strings("unavailableUris").into_iter().collect();

    // (downloader, has an available link, that link) in first-seen order
    let mut seen: Vec<(Downloader, bool, Option<String>)> = Vec::new();
    for uri in strings("uris") {
        let is_available = !unavailable.contains(uri);
        for downloader in downloaders_for_uri(uri) {
            match seen.iter_mut().find(|(d, _, _)| *d == downloader) {
                Some((_, has_available, available_uri)) => {
                    *has_available |= is_available;
                    if is_available && available_uri.is_none() {
                        *available_uri = Some(uri.to_string());
                    }
                }
                None => seen.push((
                    downloader,
                    is_available,
                    is_available.then(|| uri.to_string()),
                )),
            }
        }
    }

    let mut options: Vec<DownloaderAvailability> = Downloader::ALL
        .into_iter()
        .filter(|d| *d != Downloader::Epic && *d != Downloader::Hydra)
        .filter(|d| feature_enabled(*d, enabled_features))
        .map(|downloader| {
            let status = seen.iter().find(|(d, _, _)| *d == downloader);
            let can_handle = status.is_some();
            let has_available_uri = status.is_some_and(|(_, available, _)| *available);
            let is_configured = is_configured(downloader, preferences)
                && subscription_satisfied(downloader, has_active_subscription);
            DownloaderAvailability {
                downloader,
                can_handle,
                has_available_uri,
                is_configured,
                is_available: can_handle && has_available_uri && is_configured,
                available_uri: status.and_then(|(_, _, uri)| uri.clone()),
            }
        })
        .collect();
    options.sort_by_key(|o| {
        if o.is_available {
            0
        } else if o.can_handle {
            1
        } else {
            2
        }
    });
    options
}
