//! The remote settings file: who is tracked. Never cached on disk.

use std::io::Read;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::clock;

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BYTES: u64 = 64 * 1024;
const FILE_VERSION: u32 = 1;
const MAX_PERCENT: f64 = 100.0;
/// Of the 10,000 buckets.
const BUCKETS_PER_PERCENT: f64 = 100.0;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Share {
    percent: f64,
    errors_percent: f64,
    detail_percent: f64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    version: u32,
    enabled: bool,
    neo: Share,
    /// Accounts to look at, whatever the percentages say: `{hash, until}`. An
    /// entry that isn't one is skipped.
    #[serde(default)]
    users: Value,
}

/// What this install sends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gates {
    pub usage: bool,
    pub errors: bool,
    pub detail: bool,
    /// The signed-in account is on the list: the higher caps.
    pub listed: bool,
}

impl Gates {
    pub fn any(self) -> bool {
        self.usage || self.errors
    }
}

impl Settings {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let settings: Settings = serde_json::from_slice(bytes).ok()?;
        let Share {
            percent,
            errors_percent,
            detail_percent,
        } = settings.neo;
        let valid = settings.version == FILE_VERSION
            && [percent, errors_percent, detail_percent]
                .iter()
                .all(|p| (0.0..=MAX_PERCENT).contains(p));
        valid.then_some(settings)
    }

    pub fn gates(&self, bucket: u16, user: Option<&str>) -> Gates {
        if self.enabled && user.is_some_and(|id| self.lists(id)) {
            return Gates {
                usage: true,
                errors: true,
                detail: true,
                listed: true,
            };
        }
        let in_share =
            |percent: f64| self.enabled && f64::from(bucket) < percent * BUCKETS_PER_PERCENT;
        let usage = in_share(self.neo.percent);
        Gates {
            usage,
            errors: in_share(self.neo.errors_percent),
            detail: usage && in_share(self.neo.detail_percent),
            listed: false,
        }
    }

    /// The file is public, so it holds hashes instead of ids.
    fn lists(&self, id: &str) -> bool {
        let Some(users) = self.users.as_array().filter(|u| !u.is_empty()) else {
            return false;
        };
        let hash: String = Sha256::digest(format!("hydra-analytics:{id}"))
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let now = clock::iso(clock::wall(clock::up_ms()));
        let today = &now[..10];
        users.iter().any(|user| {
            user["hash"] == hash.as_str() && user["until"].as_str().is_some_and(|u| today <= u)
        })
    }
}

/// Reads the file (background thread). `None`: unreachable or not valid.
pub fn fetch(client: &reqwest::blocking::Client, url: &str) -> Option<Settings> {
    let response = client.get(url).timeout(TIMEOUT).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let date = response
        .headers()
        .get(reqwest::header::DATE)
        .and_then(|d| d.to_str().ok())
        .map(str::to_string);
    let mut body = Vec::new();
    response.take(MAX_BYTES).read_to_end(&mut body).ok()?;
    let settings = Settings::parse(&body)?;
    if let Some(date) = date {
        clock::correct(&date);
    }
    Some(settings)
}
