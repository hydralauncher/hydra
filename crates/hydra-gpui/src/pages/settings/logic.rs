//! The Settings page's preference logic: defaults, the speed limit's text,
//! trackers, network adapters.

use serde_json::{Map, Value};

/// Preferences whose checkbox defaults to on.
pub fn pref_bool(p: &Map<String, Value>, key: &str) -> bool {
    let default = matches!(
        key,
        "extractFilesByDefault"
            | "deleteArchiveFilesAfterExtractionByDefault"
            | "createStartMenuShortcut"
            | "friendStartGameNotificationsEnabled"
            | "chatMessageNotificationsEnabled"
            | "leaderboardSlamEnabled"
            | "leaderboardDropNotificationsEnabled"
            | "achievementNotificationsEnabled"
            | "achievementCustomNotificationsEnabled"
            | "autoplayGameTrailers"
            | "enableNewDownloadOptionsBadges"
            | "showInstantGamingPrices"
            | "usageAnalytics"
            | "enableGogAchievements"
            | "enableSteamAchievements"
            | "bigPictureGuideButtonEnabled"
            | "bigPictureSoundsEnabled"
            | "bigPictureVirtualKeyboardEnabled"
    ) || (key == "enableAchievementSouvenirs" && !cfg!(target_os = "linux"))
        || (key == "bigPictureLaunchToLibraryPage" && pref_bool(p, "launchToLibraryPage"));
    p.get(key).and_then(Value::as_bool).unwrap_or(default)
}

pub fn format_limit(bytes: f64, megabytes: bool) -> String {
    let value = if megabytes {
        bytes / (1024.0 * 1024.0)
    } else {
        bytes * 8.0 / 1e6
    };
    if value.fract() == 0.0 {
        format!("{value}")
    } else {
        let rounded = (value * 100.0).round() / 100.0;
        format!("{rounded}")
    }
}

/// The speed limit field's text as bytes per second: Ok(None) clears the
/// limit, Err for garbage.
pub fn parse_limit(text: &str, megabytes: bool) -> Result<Option<u64>, ()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    // only the leading number counts
    let end = trimmed
        .char_indices()
        .take_while(|(i, c)| {
            c.is_ascii_digit() || *c == '.' || (*i == 0 && (*c == '-' || *c == '+'))
        })
        .count();
    let parsed: f64 = trimmed[..end].parse().map_err(|_| ())?;
    if parsed <= 0.0 {
        return Ok(None);
    }
    Ok(Some(if megabytes {
        (parsed * 1024.0 * 1024.0).floor()
    } else {
        (parsed * 1e6 / 8.0).floor()
    } as u64))
}

/// Non-internal network interfaces, IPv4 first.
pub fn network_interfaces() -> Vec<(String, Vec<String>)> {
    let mut list: Vec<(String, Vec<String>)> = Vec::new();
    for iface in if_addrs::get_if_addrs().unwrap_or_default() {
        if iface.is_loopback() {
            continue;
        }
        let address = iface.ip().to_string();
        match list.iter_mut().find(|(name, _)| *name == iface.name) {
            Some((_, addresses)) => addresses.push(address),
            None => list.push((iface.name.clone(), vec![address])),
        }
    }
    for (_, addresses) in &mut list {
        addresses.sort_by_key(|a| a.contains(':'));
    }
    list
}

/// http(s)/udp/ws(s) with a host
pub fn valid_tracker(url: &str) -> bool {
    if url.contains(":///") {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "udp" | "ws" | "wss"
    ) && !host.is_empty()
}

pub fn parse_trackers(text: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for line in text.split(['\r', '\n']).map(str::trim) {
        if !line.is_empty() && !line.starts_with('#') && !list.iter().any(|l| l == line) {
            list.push(line.to_string());
        }
    }
    list
}

pub fn resolve_language(language: Option<&str>) -> String {
    let languages: Vec<&str> = hydra_i18n::languages().collect();
    let language = language.unwrap_or("en");
    if let Some(exact) = languages.iter().find(|l| **l == language) {
        return exact.to_string();
    }
    let base = language.split('-').next().unwrap_or("en");
    languages
        .iter()
        .find(|l| l.starts_with(base))
        .map_or_else(|| "en".to_string(), |l| l.to_string())
}
