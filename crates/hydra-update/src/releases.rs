//! Hydra's release feed: hydra-api's `GET /neo/releases`, which relays the
//! manifest the release workflow signed for the newest stable release and the
//! newest prerelease (`tools/release/manifest.py` writes them).
//!
//! The response is `{"stable": Signed | null, "beta": Signed | null}`, where
//! each `Signed` is `{"manifest": "<the manifest's exact text>",
//! "signature": "<base64 Ed25519 of those bytes>"}`. The API never signs:
//! the key lives in the workflow, the app carries the public half.
//!
//! What the client decides on its own:
//! - the channel: stable, plus beta for "Get updates early";
//! - the rollout: a stable bucket per install and release
//!   (`sha256(install id + ":" + version)`), compared with the schedule's
//!   percentage for now; early access gets a release at once when the
//!   manifest lets insiders through;
//! - pulled versions: never installed, and an install running one skips the
//!   rollout to leave it (so does one below `minimumVersion`);
//! - the release file: platform, architecture and the kind this copy
//!   installs (`zip` folder or app bundle, `appimage`), else the manual link.

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::manifest::{self, FileInfo, UpdateInfo};
use crate::{Config, Release, Target, download, verify};

#[derive(Clone, Debug, Deserialize)]
pub struct Signed {
    pub manifest: String,
    pub signature: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Envelope {
    #[serde(default)]
    pub stable: Option<Signed>,
    #[serde(default)]
    pub beta: Option<Signed>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// `YYYY-MM-DDTHH:MM:SSZ`
    pub at: String,
    pub percentage: u8,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Rollout {
    #[serde(default)]
    pub halted: bool,
    /// Early access gets the release before the schedule reaches it.
    #[serde(default)]
    pub insiders: bool,
    #[serde(default)]
    pub schedule: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    /// windows, linux, macos
    pub platform: String,
    /// x64, arm64
    pub arch: String,
    /// zip, appimage, deb, dmg
    pub kind: String,
    pub url: String,
    pub sha512: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub summary: std::collections::BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    pub channel: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub minimum_version: Option<String>,
    #[serde(default)]
    pub rollout: Rollout,
    #[serde(default)]
    pub notes: Notes,
    #[serde(default)]
    pub release_page: Option<String>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(default)]
    pub pulled: Vec<String>,
}

pub const SCHEMA: u32 = 1;

/// The manifest inside `signed`, once its signature checks out. Without a
/// public key in the build (development), an unsigned manifest is read.
pub fn open(signed: &Signed, key: Option<&[u8]>) -> Result<Manifest, String> {
    match key {
        Some(key) => verify::check_signature(signed.manifest.as_bytes(), &signed.signature, key)?,
        None => log::warn!("Auto-update: no public key in this build, the manifest isn't verified"),
    }
    let manifest: Manifest = serde_json::from_str(&signed.manifest)
        .map_err(|e| format!("invalid release manifest: {e}"))?;
    if manifest.schema != SCHEMA {
        return Err(format!(
            "release manifest schema {} (this build reads {SCHEMA})",
            manifest.schema
        ));
    }
    if manifest::version(&manifest.version).is_none() {
        return Err(format!("invalid release version {:?}", manifest.version));
    }
    Ok(manifest)
}

/// Seconds since the epoch for an RFC 3339 time (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn parse_time(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|t| t.timestamp())
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Rollout {
    /// The schedule's percentage at `now`: its last step that started.
    pub fn percentage(&self, now: i64) -> u8 {
        if self.halted {
            return 0;
        }
        self.schedule
            .iter()
            .filter_map(|s| Some((parse_time(&s.at)?, s.percentage.min(100))))
            .filter(|(at, _)| *at <= now)
            .max_by_key(|(at, _)| *at)
            .map(|(_, p)| p)
            .unwrap_or(0)
    }
}

/// This install's place in `version`'s rollout, 0..100.
pub fn bucket(install_id: &str, version: &str) -> u8 {
    let digest = Sha256::digest(format!("{install_id}:{version}").as_bytes());
    (u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 100) as u8
}

pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

pub fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

fn kinds(target: &Target) -> &'static [&'static str] {
    match target {
        Target::Folder { .. } | Target::Bundle { .. } => &["zip"],
        Target::AppImage { .. } => &["appimage"],
        Target::Manual { .. } => {
            if cfg!(target_os = "linux") {
                &["appimage", "deb"]
            } else if cfg!(target_os = "macos") {
                &["dmg", "zip"]
            } else {
                &["zip"]
            }
        }
    }
}

/// Who is asking: what the rollout needs to know about this install.
#[derive(Clone, Debug)]
pub struct Client<'a> {
    pub current: &'a str,
    pub install_id: &'a str,
    pub early_access: bool,
    /// Versions this install rolled back from: never offered again.
    pub refused: &'a [String],
    pub now: i64,
}

/// Why a newer release isn't offered yet (for the log).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Offer(Box<Manifest>),
    UpToDate,
    Waiting {
        version: String,
        bucket: u8,
        percentage: u8,
    },
    Skipped {
        version: String,
        reason: &'static str,
    },
}

/// The release this install should take from `manifests`, if any.
fn same_version(a: &str, b: &str) -> bool {
    manifest::version(a).is_some() && manifest::version(a) == manifest::version(b)
}

fn pulled_versions(manifests: &[Manifest]) -> Vec<&str> {
    manifests
        .iter()
        .flat_map(|m| m.pulled.iter().map(String::as_str))
        .collect()
}

/// Why `version` must not be installed (any more), if it mustn't: pulled,
/// rolled back on this install, or its rollout halted.
pub fn withdrawn(manifests: &[Manifest], client: &Client, version: &str) -> Option<&'static str> {
    if pulled_versions(manifests)
        .iter()
        .any(|p| same_version(p, version))
    {
        return Some("pulled");
    }
    if client.refused.iter().any(|r| same_version(r, version)) {
        return Some("rolled back on this install");
    }
    if manifests
        .iter()
        .any(|m| same_version(&m.version, version) && m.rollout.halted)
    {
        return Some("rollout halted");
    }
    None
}

/// The release this install should take from `manifests`: the newest one
/// of its channels that isn't withdrawn and whose rollout reached it. When
/// none is offered, why the newest one isn't.
pub fn decide(manifests: &[Manifest], client: &Client) -> Decision {
    let pulled = pulled_versions(manifests);
    let mut candidates: Vec<&Manifest> = manifests
        .iter()
        .filter(|m| client.early_access || m.channel == "stable")
        .filter(|m| manifest::is_newer(&m.version, client.current))
        .collect();
    candidates.sort_by_key(|m| std::cmp::Reverse(manifest::version(&m.version)));
    let running_pulled = pulled.iter().any(|p| same_version(p, client.current));
    let mut first: Option<Decision> = None;
    for candidate in candidates {
        let version = candidate.version.clone();
        if let Some(reason) = withdrawn(manifests, client, &version) {
            first.get_or_insert(Decision::Skipped { version, reason });
            continue;
        }
        let below_minimum = candidate
            .minimum_version
            .as_deref()
            .is_some_and(|min| manifest::is_newer(min, client.current));
        let insider = client.early_access && candidate.rollout.insiders;
        if below_minimum || running_pulled || insider {
            return Decision::Offer(Box::new(candidate.clone()));
        }
        let percentage = candidate.rollout.percentage(client.now);
        let bucket = bucket(client.install_id, &version);
        if bucket < percentage {
            return Decision::Offer(Box::new(candidate.clone()));
        }
        first.get_or_insert(Decision::Waiting {
            version,
            bucket,
            percentage,
        });
    }
    first.unwrap_or(Decision::UpToDate)
}

/// The offered manifest as the download and staging code takes it.
pub fn release(manifest: &Manifest, target: &Target) -> Result<Release, String> {
    let artifact = kinds(target)
        .iter()
        .find_map(|kind| {
            manifest
                .artifacts
                .iter()
                .find(|a| a.platform == platform() && a.arch == arch() && a.kind == *kind)
        })
        .ok_or_else(|| {
            format!(
                "no {}-{} release file in {}",
                platform(),
                arch(),
                manifest.version
            )
        })?;
    let file = FileInfo {
        url: artifact.url.clone(),
        sha512: artifact.sha512.clone(),
        size: artifact.size,
    };
    let ext = if artifact.kind == "appimage" {
        "AppImage"
    } else {
        artifact.kind.as_str()
    };
    Ok(Release {
        file_name: manifest::safe_file_name(&artifact.url, ext),
        url: artifact.url.clone(),
        info: UpdateInfo {
            version: manifest.version.clone(),
            files: vec![file.clone()],
            path: None,
            sha512: None,
            release_date: manifest.published_at.clone(),
            release_name: None,
        },
        file,
    })
}

/// The page a manual install opens: the release file for this platform,
/// else the manifest's page.
pub fn manual_page(manifest: &Manifest, target: &Target) -> Option<String> {
    release(manifest, target)
        .ok()
        .map(|r| r.url)
        .or_else(|| manifest.release_page.clone())
}

/// The feed's manifests, each verified.
pub fn fetch(
    client: &reqwest::blocking::Client,
    url: &str,
    config: &Config,
) -> Result<Vec<Manifest>, String> {
    let bytes = download::fetch(client, url)?;
    let envelope: Envelope =
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid release feed: {e}"))?;
    let mut manifests = Vec::new();
    for signed in [envelope.stable, envelope.beta].into_iter().flatten() {
        manifests.push(open(&signed, config.public_key.as_deref())?);
    }
    Ok(manifests)
}
