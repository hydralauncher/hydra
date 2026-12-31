//! The file hosters that come from scripts: the links they open and which
//! hosters the user turned off. hydra-downloads loads the scripts and
//! publishes them here, where the download options are made.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

use hydra_db::{Db, keys};
use regex::{Regex, RegexBuilder};
use serde_json::{Map, Value};

use crate::repacks::Downloader;

/// The user preference with each hoster's `enabled` and `settings`, by key.
pub const PREFERENCE: &str = "hosters";

/// What the names of scripts without a downloader of their own hash to, so
/// that a stored download still names its script after a restart.
const FIRST_NUMBER: i64 = 1 << 24;
const LAST_NUMBER: i64 = (1 << 25) - 1;

const REGEX_SIZE_LIMIT: usize = 1 << 20;

/// A script without a downloader of its own.
#[derive(Clone, Debug)]
pub struct Hoster {
    pub downloader: Downloader,
    pub name: String,
    pub links: Vec<Regex>,
}

#[derive(Default)]
struct Registry {
    hosters: Vec<Hoster>,
    /// The domains TorBox downloads from, once it named them
    torbox: Option<Vec<String>>,
    off: BTreeSet<Downloader>,
}

static REGISTRY: RwLock<Registry> = RwLock::new(Registry {
    hosters: Vec::new(),
    torbox: None,
    off: BTreeSet::new(),
});
static REVISION: AtomicU64 = AtomicU64::new(0);

fn read<T>(f: impl FnOnce(&Registry) -> T) -> T {
    f(&REGISTRY.read().unwrap_or_else(PoisonError::into_inner))
}

/// The downloader of the script `key`.
pub fn downloader(key: &str) -> Downloader {
    let hash = key.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    Downloader::Script(hash >> 8)
}

pub(crate) const fn number(script: u32) -> i64 {
    FIRST_NUMBER + script as i64
}

pub(crate) fn from_number(number: i64) -> Option<Downloader> {
    (FIRST_NUMBER..=LAST_NUMBER)
        .contains(&number)
        .then(|| Downloader::Script((number - FIRST_NUMBER) as u32))
}

/// The links a manifest's `matches` names: a text where `*` is any
/// characters, or a regular expression. `None` for one that can't be read.
pub fn link_pattern(entry: &Value) -> Option<Regex> {
    let pattern = match entry {
        Value::String(text) => format!("^{}$", regex::escape(text).replace("\\*", ".*")),
        _ => entry.get("regex")?.as_str()?.to_string(),
    };
    RegexBuilder::new(&pattern)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
        .ok()
}

/// Replaces the scripts' hosters.
pub fn publish(hosters: Vec<Hoster>) {
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    registry.hosters = hosters;
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Replaces the hosters that are off.
pub fn set_off(off: BTreeSet<Downloader>) {
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    if registry.off != off {
        registry.off = off;
        REVISION.fetch_add(1, Ordering::Relaxed);
    }
}

/// What TorBox opens before it names its hosters.
const TORBOX_DOMAINS: [&str; 1] = ["1fichier.com"];

/// Replaces the domains of the file hosters TorBox downloads from.
pub fn set_torbox_domains(domains: Option<Vec<String>>) {
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    if registry.torbox != domains {
        registry.torbox = domains;
        REVISION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Whether TorBox downloads the file hoster's link `uri`.
pub fn torbox_opens(uri: &str) -> bool {
    if !uri.starts_with("https://") && !uri.starts_with("http://") {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(uri) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let is_at = |domain: &str| {
        host.strip_suffix(domain)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    read(|registry| match &registry.torbox {
        Some(domains) => domains.iter().any(|domain| is_at(domain)),
        None => TORBOX_DOMAINS.into_iter().any(is_at),
    })
}

/// Changes with the hosters: a view that filtered by them filters again.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

pub fn is_off(downloader: Downloader) -> bool {
    read(|registry| registry.off.contains(&downloader))
}

/// Whether a script's hoster can be used now.
pub fn is_known(downloader: Downloader) -> bool {
    read(|registry| registry.hosters.iter().any(|h| h.downloader == downloader))
}

/// Every script's hoster, on or off.
pub fn downloaders() -> Vec<Downloader> {
    read(|registry| registry.hosters.iter().map(|h| h.downloader).collect())
}

pub fn name(downloader: Downloader) -> Option<String> {
    read(|registry| {
        let hoster = registry.hosters.iter().find(|h| h.downloader == downloader);
        hoster.map(|h| h.name.clone())
    })
}

/// The scripts' hosters that open `uri`.
pub fn for_uri(uri: &str) -> Vec<Downloader> {
    if !uri.starts_with("https://") && !uri.starts_with("http://") {
        return Vec::new();
    }
    read(|registry| {
        let hosters = registry.hosters.iter();
        hosters
            .filter(|h| h.links.iter().any(|link| link.is_match(uri)))
            .map(|h| h.downloader)
            .collect()
    })
}

/// What the user set, by the hoster's key.
pub fn preferences(db: &Db) -> Map<String, Value> {
    db.get::<Map<String, Value>>(keys::USER_PREFERENCES)
        .and_then(|mut preferences| preferences.remove(PREFERENCE))
        .and_then(|hosters| match hosters {
            Value::Object(hosters) => Some(hosters),
            _ => None,
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::repacks;

    #[test]
    fn a_script_keeps_its_number() {
        let bzzhr = downloader("bzzhr");
        assert_eq!(Downloader::from_i64(bzzhr.number()), Some(bzzhr));
        assert_ne!(bzzhr, downloader("user/bzzhr"));
        assert_eq!(Downloader::from_i64(FIRST_NUMBER - 1), None);
        assert_eq!(Downloader::from_i64(LAST_NUMBER + 1), None);
    }

    #[test]
    fn patterns_match_whole_links() {
        let link = link_pattern(&json!("https://a.example/*")).unwrap();
        assert!(link.is_match("https://a.example/x?y=1"));
        assert!(!link.is_match("https://b.example/?https://a.example/x"));
        assert!(!link.is_match("https://aXexample/x"));
        let link = link_pattern(&json!({ "regex": "^https?://a/\\d+$" })).unwrap();
        assert!(link.is_match("http://a/12") && !link.is_match("http://a/b"));
        assert!(link_pattern(&json!({ "regex": "(" })).is_none());
        assert!(link_pattern(&json!(3)).is_none());
    }

    #[test]
    fn torbox_opens_the_domains_it_names() {
        // before TorBox answered; other tests rely on this one too
        assert!(torbox_opens("https://1fichier.com/?abc"));
        assert!(!torbox_opens("https://torbox-test.example/a"));

        let domains = ["1fichier.com", "rootz.so", "torbox-test.example"].map(String::from);
        set_torbox_domains(Some(domains.to_vec()));
        for uri in [
            "https://torbox-test.example/a",
            "http://www.torbox-test.example/a",
        ] {
            assert_eq!(repacks::downloaders_for_uri(uri), [Downloader::TorBox]);
        }
        assert!(!torbox_opens("https://nottorbox-test.example/a"));
        assert!(!torbox_opens("https://x.example/?torbox-test.example"));
        assert!(!torbox_opens("magnet:?xt=urn:btih:abc"));

        // a hoster that opens the link itself stays the default
        use Downloader::{RealDebrid, Rootz, TorBox};
        let repack = json!({ "uris": ["https://www.rootz.so/d/a"] });
        let repack = repack.as_object().unwrap();
        let picked = |available: &[Downloader]| repacks::default_downloader(repack, available);
        assert_eq!(picked(&[TorBox, Rootz]), Some(Rootz));
        assert_eq!(picked(&[TorBox, Rootz, RealDebrid]), Some(RealDebrid));
        assert_eq!(picked(&[TorBox]), Some(TorBox));
        set_torbox_domains(None);
    }

    #[test]
    fn scripts_add_download_options() {
        let mine = downloader("user/options-test");
        let hoster = Hoster {
            downloader: mine,
            name: "Mine".into(),
            links: vec![
                link_pattern(&json!("https://options-test.example/*")).unwrap(),
                link_pattern(&json!("https://gofile.io/d/options-test")).unwrap(),
            ],
        };
        let own = "https://options-test.example/1";
        let part = "https://options-test.example/2";
        let shared = "https://gofile.io/d/options-test";
        assert!(repacks::downloaders_for_uri(own).is_empty());

        publish(vec![hoster]);
        assert_eq!(repacks::downloaders_for_uri(own), [mine]);
        assert_eq!(mine.name(), "Mine");
        // Hydra's own hoster for the same link comes first.
        assert_eq!(
            repacks::downloaders_for_uri(shared),
            [Downloader::Gofile, mine]
        );

        let repack = json!({ "uris": [own], "uriGroups": [[part, own]] });
        let kept = repacks::filter_downloadable(vec![repack.clone()], true, &[mine]);
        assert_eq!(kept[0]["uris"], json!([own, part]));
        let options =
            repacks::download_options(kept[0].as_object().unwrap(), &Default::default(), &[mine]);
        assert_eq!(options.len(), 1);
        assert!(options[0].available && options[0].downloader == mine);
        // off
        assert!(repacks::filter_downloadable(vec![repack], true, &[Downloader::Gofile]).is_empty());
        publish(Vec::new());
    }
}
