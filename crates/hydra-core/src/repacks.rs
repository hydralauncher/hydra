//! Download options of a game: which downloaders a link supports, which
//! repacks can be downloaded, and archive.org links.

use std::borrow::Cow;
use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::hosters;

/// A downloader. [`Downloader::number`] is the `downloader` field of a stored
/// download record. 10 was VikingFile: old records can still hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Downloader {
    RealDebrid,
    Torrent,
    Gofile,
    PixelDrain,
    Datanodes,
    Mediafire,
    TorBox,
    Hydra,
    FuckingFast,
    Rootz,
    Premiumize,
    AllDebrid,
    ArchiveOrg,
    Epic,
    FileKeeper,
    /// A hoster that only a script knows ([`crate::hosters`]).
    Script(u32),
}

impl Downloader {
    /// Every downloader but the scripts', in numeric order.
    pub const ALL: [Downloader; 15] = [
        Downloader::RealDebrid,
        Downloader::Torrent,
        Downloader::Gofile,
        Downloader::PixelDrain,
        Downloader::Datanodes,
        Downloader::Mediafire,
        Downloader::TorBox,
        Downloader::Hydra,
        Downloader::FuckingFast,
        Downloader::Rootz,
        Downloader::Premiumize,
        Downloader::AllDebrid,
        Downloader::ArchiveOrg,
        Downloader::Epic,
        Downloader::FileKeeper,
    ];

    pub fn from_i64(value: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|d| d.number() == value)
            .or_else(|| hosters::from_number(value))
    }

    pub const fn number(self) -> i64 {
        match self {
            Downloader::RealDebrid => 0,
            Downloader::Torrent => 1,
            Downloader::Gofile => 2,
            Downloader::PixelDrain => 3,
            Downloader::Datanodes => 4,
            Downloader::Mediafire => 5,
            Downloader::TorBox => 6,
            Downloader::Hydra => 7,
            Downloader::FuckingFast => 9,
            Downloader::Rootz => 11,
            Downloader::Premiumize => 12,
            Downloader::AllDebrid => 13,
            Downloader::ArchiveOrg => 14,
            Downloader::Epic => 15,
            Downloader::FileKeeper => 16,
            Downloader::Script(script) => hosters::number(script),
        }
    }

    /// The name shown to the user.
    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Downloader::RealDebrid => "Real-Debrid",
            Downloader::Torrent => "Torrent",
            Downloader::Gofile => "Gofile",
            Downloader::PixelDrain => "PixelDrain",
            Downloader::Datanodes => "Datanodes",
            Downloader::Mediafire => "Mediafire",
            Downloader::TorBox => "TorBox",
            Downloader::Hydra => "Nimbus",
            Downloader::FuckingFast => "FuckingFast",
            Downloader::Rootz => "Rootz",
            Downloader::Premiumize => "Premiumize",
            Downloader::AllDebrid => "AllDebrid",
            Downloader::ArchiveOrg => "Archive.org",
            Downloader::Epic => "Epic Games",
            Downloader::FileKeeper => "FileKeeper",
            Downloader::Script(_) => {
                return hosters::name(self).map_or(Cow::Borrowed("File hoster"), Cow::Owned);
            }
        })
    }

    /// The `/features` flag that offers a file hoster or debrid service. The
    /// others have none here: torrents, Epic, Nimbus and scripts.
    pub fn feature_flag(self) -> Option<&'static str> {
        Some(match self {
            Downloader::RealDebrid => "REAL_DEBRID",
            Downloader::Gofile => "GOFILE",
            Downloader::PixelDrain => "PIXELDRAIN",
            Downloader::Datanodes => "DATANODES",
            Downloader::Mediafire => "MEDIAFIRE",
            Downloader::TorBox => "TORBOX",
            Downloader::FuckingFast => "FUCKINGFAST",
            Downloader::Rootz => "ROOTZ",
            Downloader::Premiumize => "PREMIUMIZE",
            Downloader::AllDebrid => "ALLDEBRID",
            Downloader::ArchiveOrg => "ARCHIVE_ORG",
            Downloader::FileKeeper => "FILEKEEPER",
            Downloader::Torrent | Downloader::Hydra | Downloader::Epic | Downloader::Script(_) => {
                return None;
            }
        })
    }
}

const REAL_DEBRID_HOSTS: [&str; 2] = ["https://1fichier.com", "https://mediafire.com"];

/// The downloaders that can fetch a link, the scripts' last.
pub fn downloaders_for_uri(uri: &str) -> Vec<Downloader> {
    let mut downloaders = own_downloaders_for_uri(uri);
    if hosters::torbox_opens(uri) {
        downloaders.push(Downloader::TorBox);
    }
    downloaders.extend(hosters::for_uri(uri));
    downloaders
}

fn own_downloaders_for_uri(uri: &str) -> Vec<Downloader> {
    use Downloader::*;
    if uri.starts_with("https://gofile.io") {
        return vec![Gofile];
    }
    if uri.starts_with("https://pixeldrain.com") {
        return vec![PixelDrain];
    }
    if uri.starts_with("https://datanodes.to") {
        return vec![Datanodes];
    }
    if uri.starts_with("https://www.mediafire.com") {
        return vec![Mediafire];
    }
    if uri.starts_with("https://fuckingfast.co") || uri.starts_with("https://fuckingfast.net") {
        return vec![FuckingFast];
    }
    if uri.starts_with("https://www.rootz.so") {
        return vec![Rootz];
    }
    if uri.starts_with("https://filekeeper.net/") {
        return vec![FileKeeper];
    }
    if is_archive_org_file_uri(uri) {
        return vec![ArchiveOrg];
    }
    if REAL_DEBRID_HOSTS.iter().any(|host| uri.starts_with(host)) {
        return vec![RealDebrid];
    }
    if uri.starts_with("magnet:") {
        return vec![Torrent, Hydra, TorBox, RealDebrid, Premiumize, AllDebrid];
    }
    Vec::new()
}

/// The downloaders that can fetch any of the links, in first-seen order.
pub fn downloaders_for_uris<'a>(uris: impl IntoIterator<Item = &'a str>) -> Vec<Downloader> {
    let mut seen = Vec::new();
    for uri in uris {
        for downloader in downloaders_for_uri(uri) {
            if !seen.contains(&downloader) {
                seen.push(downloader);
            }
        }
    }
    seen
}

// ---- archive.org --------------------------------------------------------

fn decode_segment(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&segment[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
            // Not valid percent-encoding: keep the segment as is.
            return segment.to_string();
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| segment.to_string())
}

fn valid_identifier(s: &str) -> bool {
    let bytes = s.as_bytes();
    (2..=100).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn has_file_extension(path: &str) -> bool {
    match path.rsplit_once('.') {
        Some((_, ext)) => {
            (1..=10).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        }
        None => false,
    }
}

/// An archive.org file link's (identifier, path).
pub fn parse_archive_org_file_uri(uri: &str) -> Option<(String, String)> {
    let parsed = reqwest::Url::parse(uri.trim()).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_lowercase();
    let pathname = parsed.path();
    let segments: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();
    let identifier_index = if host == "archive.org" || host == "www.archive.org" {
        if segments.first() != Some(&"download") {
            return None;
        }
        1
    } else if host.ends_with(".archive.org") {
        segments.iter().position(|s| *s == "items")? + 1
    } else {
        return None;
    };
    if pathname.ends_with('/') {
        return None;
    }
    let identifier = segments.get(identifier_index)?;
    if !valid_identifier(identifier) {
        return None;
    }
    let path: Vec<String> = segments[identifier_index + 1..]
        .iter()
        .map(|s| decode_segment(s))
        .filter(|s| s != "." && s != "..")
        .collect();
    let path = path.join("/");
    has_file_extension(&path).then(|| (identifier.to_string(), path))
}

pub fn is_archive_org_file_uri(uri: &str) -> bool {
    parse_archive_org_file_uri(uri).is_some()
}

// ---- repacks -------------------------------------------------------------

/// The field of a repack with the links its hosters found offline.
const OFFLINE_LINKS: &str = "offlineLinks";

/// Downloaders that can fetch every part of a URI group in order.
const MULTIPART_DOWNLOADERS: [Downloader; 8] = [
    Downloader::Gofile,
    Downloader::PixelDrain,
    Downloader::Datanodes,
    Downloader::Mediafire,
    Downloader::FuckingFast,
    Downloader::Rootz,
    Downloader::FileKeeper,
    Downloader::TorBox,
];
/// A downloader that can fetch every part of a URI group.
pub fn is_multipart_downloader(downloader: Downloader) -> bool {
    MULTIPART_DOWNLOADERS.contains(&downloader) || matches!(downloader, Downloader::Script(_))
}

const MULTIPART_FEATURE_URI_PREFIXES: [&str; 2] =
    ["https://fuckingfast.net", "https://filekeeper.net/"];

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn group_downloaders(group: &[String]) -> Vec<Downloader> {
    // only a hoster's file has parts
    if group.iter().any(|uri| uri.starts_with("magnet:")) {
        return Vec::new();
    }
    let per_part: Vec<Vec<Downloader>> = group
        .iter()
        .map(|uri| {
            downloaders_for_uri(uri)
                .into_iter()
                .filter(|d| is_multipart_downloader(*d))
                .collect()
        })
        .collect();
    let Some((first, rest)) = per_part.split_first() else {
        return Vec::new();
    };
    first
        .iter()
        .copied()
        .filter(|d| rest.iter().all(|r| r.contains(d)))
        .collect()
}

/// The downloaders of one of a repack's links. The first part of a group
/// stands for the whole group.
pub fn downloaders_for_repack_uri(repack: &Map<String, Value>, uri: &str) -> Vec<Downloader> {
    let groups = repack.get("uriGroups").and_then(Value::as_array);
    let group = groups
        .into_iter()
        .flatten()
        .map(|group| strings(Some(group)))
        .find(|group| group.first().is_some_and(|first| first == uri));
    match group {
        Some(group) => group_downloaders(&group),
        None => downloaders_for_uri(uri),
    }
}

/// A link that only downloaders turned off can fetch. One that no downloader
/// supports isn't.
fn is_turned_off(uri: &str, enabled: &[Downloader]) -> bool {
    let downloaders = downloaders_for_uri(uri);
    !downloaders.is_empty() && !downloaders.iter().any(|d| enabled.contains(d))
}

/// Drop the links of downloaders not in `enabled`, normalize the URI groups
/// and drop multipart hoster downloads, then keep the repacks with at least
/// one downloadable URI.
pub fn filter_downloadable(
    repacks: Vec<Value>,
    multipart: bool,
    enabled: &[Downloader],
) -> Vec<Value> {
    repacks
        .into_iter()
        .filter_map(|repack| {
            let Value::Object(mut repack) = repack else {
                return None;
            };
            let uris_valid = repack.get("uris").is_some_and(Value::is_array);
            let mut uris = strings(repack.get("uris"));
            if uris_valid {
                uris.retain(|uri| !is_turned_off(uri, enabled));
                repack.insert("uris".into(), Value::from(uris.clone()));
            }
            if multipart {
                if repack.contains_key("uriGroups") {
                    let groups: Vec<Vec<String>> = repack
                        .get("uriGroups")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|g| {
                                    let parts: Vec<String> = g
                                        .as_array()?
                                        .iter()
                                        .map(|p| p.as_str().map(str::to_string))
                                        .collect::<Option<_>>()?;
                                    let unique: HashSet<&String> = parts.iter().collect();
                                    (parts.len() > 1
                                        && parts.iter().all(|p| !p.is_empty())
                                        && unique.len() == parts.len())
                                    .then_some(parts)
                                })
                                .filter(|g| {
                                    !uris.contains(&g[0])
                                        && group_downloaders(g).iter().any(|d| enabled.contains(d))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    uris.extend(groups.iter().map(|g| g[0].clone()));
                    repack.insert("uris".into(), Value::from(uris.clone()));
                    repack.insert("uriGroups".into(), Value::from(groups));
                }
            } else {
                if uris_valid {
                    uris.retain(|uri| {
                        !MULTIPART_FEATURE_URI_PREFIXES
                            .iter()
                            .any(|p| uri.starts_with(p))
                    });
                    repack.insert("uris".into(), Value::from(uris.clone()));
                }
                repack.remove("uriGroups");
            }
            let downloadable = repack.get("uris").is_some_and(Value::is_array)
                && !downloaders_for_uris(uris.iter().map(String::as_str)).is_empty();
            downloadable.then_some(Value::Object(repack))
        })
        .collect()
}

/// Keeps what the hosters said about a repack's links: the ones each of them
/// found offline. Another hoster may still open the same link.
pub fn apply_hoster_availability(repack: &mut Value, results: &[(Downloader, String, bool)]) {
    let offline = results.iter().filter(|(_, _, online)| !online);
    let offline: Vec<Value> = offline
        .map(|(downloader, uri, _)| json!([downloader.number(), uri]))
        .collect();
    if let Value::Object(repack) = repack {
        repack.insert(OFFLINE_LINKS.into(), Value::Array(offline));
    }
}

/// Whether a link isn't known to be offline for `downloader`.
fn is_online(repack: &Map<String, Value>, uri: &str, downloader: Downloader) -> bool {
    let has = |key: &str, link: Value| {
        let links = repack.get(key).and_then(Value::as_array);
        links.is_some_and(|links| links.contains(&link))
    };
    !has("unavailableUris", json!(uri)) && !has(OFFLINE_LINKS, json!([downloader.number(), uri]))
}

/// A repack's availability: "online" | "partial" | "offline"
pub fn availability(repack: &Map<String, Value>) -> &'static str {
    let uris = strings(repack.get("uris"));
    let unavailable: HashSet<String> = strings(repack.get("unavailableUris")).into_iter().collect();
    let available = uris.iter().filter(|u| !unavailable.contains(*u)).count();
    if uris.is_empty() || available == 0 {
        "offline"
    } else if available == uris.len() {
        "online"
    } else {
        "partial"
    }
}

// ---- download settings ----------------------------------------------------

/// What the downloader list can offer for a repack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadOption {
    pub downloader: Downloader,
    pub available: bool,
    pub not_configured: bool,
    /// Its links seem to be offline, but it can still try them.
    pub offline: bool,
}

/// Account state the options depend on.
#[derive(Clone, Copy, Debug, Default)]
pub struct OptionsContext {
    pub real_debrid_token: bool,
    pub premiumize_token: bool,
    pub all_debrid_token: bool,
    pub torbox_token: bool,
}

/// One row per downloader in `enabled` a link supports (Nimbus and Epic left
/// out), available first, then offline, then not configured.
pub fn download_options(
    repack: &Map<String, Value>,
    ctx: &OptionsContext,
    enabled: &[Downloader],
) -> Vec<DownloadOption> {
    // (has an available link, has an unavailable link)
    let mut found: Vec<(Downloader, bool, bool)> = Vec::new();
    for uri in strings(repack.get("uris")) {
        for downloader in downloaders_for_repack_uri(repack, &uri) {
            let ok = is_online(repack, &uri, downloader);
            match found.iter_mut().find(|(d, _, _)| *d == downloader) {
                Some(entry) => {
                    entry.1 |= ok;
                    entry.2 |= !ok;
                }
                None => found.push((downloader, ok, !ok)),
            }
        }
    }
    let mut options: Vec<DownloadOption> = Downloader::ALL
        .into_iter()
        .chain(hosters::downloaders())
        .filter(|d| *d != Downloader::Epic && *d != Downloader::Hydra)
        .filter(|d| enabled.contains(d))
        .filter_map(|downloader| {
            let (_, has_available, _) = *found.iter().find(|(d, _, _)| *d == downloader)?;
            let configured = match downloader {
                Downloader::RealDebrid => ctx.real_debrid_token,
                Downloader::Premiumize => ctx.premiumize_token,
                Downloader::AllDebrid => ctx.all_debrid_token,
                Downloader::TorBox => ctx.torbox_token,
                _ => true,
            };
            Some(DownloadOption {
                downloader,
                available: has_available && configured,
                not_configured: has_available && !configured,
                offline: !has_available && configured,
            })
        })
        .collect();
    let priority = |o: &DownloadOption| {
        if o.available {
            0
        } else if o.not_configured {
            2
        } else {
            1
        }
    };
    options.sort_by_key(priority);
    options
}

const DEBRID_SERVICES: [Downloader; 4] = [
    Downloader::RealDebrid,
    Downloader::Premiumize,
    Downloader::AllDebrid,
    Downloader::TorBox,
];

/// A debrid service when one is available, else the first. TorBox gives way to
/// a hoster that opens the same link: it has to download the file first, and
/// limits the links a day.
pub fn default_downloader(
    repack: &Map<String, Value>,
    available: &[Downloader],
) -> Option<Downloader> {
    let opens_directly = |d: &Downloader| {
        available.contains(d) && !DEBRID_SERVICES.contains(d) && *d != Downloader::Torrent
    };
    let torbox_gives_way = uri_for(repack, Downloader::TorBox).is_some_and(|uri| {
        downloaders_for_repack_uri(repack, &uri)
            .iter()
            .any(opens_directly)
    });
    let gives_way = |d: Downloader| d == Downloader::TorBox && torbox_gives_way;
    DEBRID_SERVICES
        .into_iter()
        .find(|d| available.contains(d) && !gives_way(*d))
        .or_else(|| available.iter().copied().find(|d| !gives_way(*d)))
}

/// The room a download leaves on its drive.
const MINIMUM_FREE_DISK_SPACE_BYTES: u64 = 512 * 1024 * 1024;
/// The download engine starts nothing on a drive with less.
const DOWNLOAD_ENGINE_MINIMUM_BYTES: u64 = 1024 * 1024 * 1024;

/// The free space a download of `size` bytes needs before it starts. The
/// download dialogs check it and show it.
pub fn required_free_space(size: u64) -> u64 {
    size.saturating_add(MINIMUM_FREE_DISK_SPACE_BYTES)
        .max(DOWNLOAD_ENGINE_MINIMUM_BYTES)
}

/// "6.98 GB" -> bytes.
pub fn parse_bytes(size: &str) -> Option<u64> {
    const UNITS: [&str; 9] = ["B", "KB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"];
    let size = size.trim();
    let split = size.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))?;
    let (number, unit) = size.split_at(split);
    let unit = unit.trim_start();
    if number.is_empty() || unit.is_empty() || !unit.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    // Commas become dots, and the number stops at a second dot.
    let normalized = number.replace(',', ".");
    let mut seen_dot = false;
    let prefix: String = normalized
        .chars()
        .take_while(|c| {
            if *c == '.' {
                if seen_dot {
                    return false;
                }
                seen_dot = true;
            }
            true
        })
        .collect();
    let value: f64 = prefix.parse().ok()?;
    let index = UNITS.iter().position(|u| *u == unit.to_uppercase())?;
    Some((value * 1024f64.powi(index as i32)).round() as u64)
}

/// The link a downloader uses: the first one it supports that isn't offline,
/// else the first it supports.
pub fn uri_for(repack: &Map<String, Value>, downloader: Downloader) -> Option<String> {
    let online = online_uris(repack, downloader).into_iter().next();
    online.or_else(|| {
        strings(repack.get("uris"))
            .into_iter()
            .find(|uri| downloaders_for_repack_uri(repack, uri).contains(&downloader))
    })
}

/// The links `downloader` supports that aren't known to be offline. TorBox's
/// torrents come first: it often has them already.
pub fn online_uris(repack: &Map<String, Value>, downloader: Downloader) -> Vec<String> {
    let mut uris = strings(repack.get("uris"));
    uris.retain(|uri| {
        downloaders_for_repack_uri(repack, uri).contains(&downloader)
            && is_online(repack, uri, downloader)
    });
    if downloader == Downloader::TorBox {
        uris.sort_by_key(|uri| !uri.starts_with("magnet:"));
    }
    uris
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOFILE: &str = "https://gofile.io/d/abc";
    const PIXELDRAIN: &str = "https://pixeldrain.com/u/abc";
    const MAGNET: &str = "magnet:?xt=urn:btih:abc";

    fn all_but(off: &[Downloader]) -> Vec<Downloader> {
        Downloader::ALL
            .into_iter()
            .filter(|d| !off.contains(d))
            .collect()
    }

    #[test]
    fn links_of_a_downloader_turned_off_are_dropped() {
        let repacks = vec![
            json!({ "id": "both", "uris": [GOFILE, PIXELDRAIN] }),
            json!({ "id": "gofile", "uris": [GOFILE] }),
        ];
        let kept = filter_downloadable(repacks.clone(), false, &all_but(&[Downloader::Gofile]));
        assert_eq!(kept, vec![json!({ "id": "both", "uris": [PIXELDRAIN] })]);
        assert_eq!(
            filter_downloadable(repacks.clone(), false, &Downloader::ALL),
            repacks
        );
    }

    #[test]
    fn multipart_groups_of_a_downloader_turned_off_are_dropped() {
        let parts = ["https://gofile.io/d/1", "https://gofile.io/d/2"];
        let repack = json!({ "uris": [PIXELDRAIN], "uriGroups": [parts] });
        let on = filter_downloadable(vec![repack.clone()], true, &Downloader::ALL);
        assert_eq!(on[0]["uris"], json!([PIXELDRAIN, parts[0]]));
        let off = filter_downloadable(vec![repack], true, &all_but(&[Downloader::Gofile]));
        assert_eq!(off[0]["uris"], json!([PIXELDRAIN]));
        assert_eq!(off[0]["uriGroups"], json!([]));
    }

    #[test]
    fn a_link_that_is_offline_gives_way_to_the_next() {
        let (first, second) = ("https://gofile.io/d/a", "https://gofile.io/d/b");
        let mut repack = json!({ "uris": [first, second] });
        let uri = |repack: &Value| uri_for(repack.as_object().unwrap(), Downloader::Gofile);
        assert_eq!(uri(&repack).as_deref(), Some(first));
        let offline = |link: &str| (Downloader::Gofile, link.to_string(), false);
        // what another hoster can't open says nothing about this one
        let other = (Downloader::PixelDrain, first.to_string(), false);
        apply_hoster_availability(&mut repack, &[other]);
        assert_eq!(uri(&repack).as_deref(), Some(first));
        apply_hoster_availability(&mut repack, &[offline(first)]);
        assert_eq!(uri(&repack).as_deref(), Some(second));
        apply_hoster_availability(&mut repack, &[offline(first), offline(second)]);
        assert_eq!(uri(&repack).as_deref(), Some(first));
        let ctx = OptionsContext::default();
        let options = download_options(repack.as_object().unwrap(), &ctx, &[Downloader::Gofile]);
        assert!(options[0].offline && !options[0].available);
    }

    #[test]
    fn a_magnet_loses_only_the_debrid_services_turned_off() {
        let off = [Downloader::RealDebrid, Downloader::TorBox];
        let kept = filter_downloadable(vec![json!({ "uris": [MAGNET] })], false, &all_but(&off));
        let ctx = OptionsContext {
            real_debrid_token: true,
            torbox_token: true,
            ..Default::default()
        };
        let options = download_options(kept[0].as_object().unwrap(), &ctx, &all_but(&off));
        let offered: Vec<Downloader> = options.iter().map(|o| o.downloader).collect();
        assert_eq!(
            offered,
            [
                Downloader::Torrent,
                Downloader::Premiumize,
                Downloader::AllDebrid
            ]
        );
    }

    #[test]
    fn torbox_is_offered_for_a_hoster_link() {
        let parts = ["https://1fichier.com/?1", "https://1fichier.com/?2"];
        let repack = json!({ "uris": [], "uriGroups": [parts, [MAGNET, "magnet:?b"]] });
        let kept = filter_downloadable(vec![repack], true, &Downloader::ALL);
        assert_eq!(kept[0]["uris"], json!([parts[0]]));
        let repack = kept[0].as_object().unwrap();
        let ctx = OptionsContext {
            torbox_token: true,
            real_debrid_token: true,
            ..Default::default()
        };
        let options = download_options(repack, &ctx, &Downloader::ALL);
        // Real-Debrid opens such a link, but not a download in parts
        let offered: Vec<_> = options
            .iter()
            .map(|o| (o.downloader, o.available))
            .collect();
        assert_eq!(offered, [(Downloader::TorBox, true)]);
        assert!(online_uris(repack, Downloader::RealDebrid).is_empty());
        assert_eq!(
            uri_for(repack, Downloader::TorBox).as_deref(),
            Some(parts[0])
        );
        assert_eq!(
            default_downloader(repack, &[Downloader::TorBox]),
            Some(Downloader::TorBox)
        );
    }

    #[test]
    fn torbox_prefers_its_torrents() {
        use Downloader::{TorBox, Torrent};
        let repack = json!({ "uris": ["https://1fichier.com/?1", MAGNET] });
        let repack = repack.as_object().unwrap();
        assert_eq!(uri_for(repack, TorBox).as_deref(), Some(MAGNET));
        assert_eq!(default_downloader(repack, &[Torrent, TorBox]), Some(TorBox));
    }

    #[test]
    fn every_hoster_and_debrid_service_has_its_own_flag() {
        let flags: Vec<&str> = Downloader::ALL
            .into_iter()
            .filter_map(Downloader::feature_flag)
            .collect();
        let unique: HashSet<&&str> = flags.iter().collect();
        assert_eq!(unique.len(), flags.len());
        assert_eq!(flags.len(), Downloader::ALL.len() - 3);
    }

    #[test]
    fn a_download_needs_its_size_and_a_margin() {
        const MB: u64 = 1024 * 1024;
        assert_eq!(
            required_free_space(15 * 1024 * MB),
            15 * 1024 * MB + 512 * MB
        );
        assert_eq!(required_free_space(8 * MB), 1024 * MB);
        assert_eq!(required_free_space(u64::MAX), u64::MAX);
    }
}
