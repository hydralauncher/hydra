//! electron-builder's update info files (`latest.yml`, `latest-linux.yml`,
//! ...): the version, the release files with their base64 sha512 and size,
//! and the legacy top-level `path` / `sha512`.

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub url: String,
    pub sha512: String,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    #[serde(default)]
    pub files: Vec<FileInfo>,
    /// Legacy single-file fields (electron-builder still writes them).
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub release_name: Option<String>,
}

impl UpdateInfo {
    /// The release files: `files`, else the legacy `path` + `sha512`.
    pub fn file_list(&self) -> Vec<FileInfo> {
        if !self.files.is_empty() {
            return self.files.clone();
        }
        match (&self.path, &self.sha512) {
            (Some(path), Some(sha512)) => vec![FileInfo {
                url: path.clone(),
                sha512: sha512.clone(),
                size: None,
            }],
            _ => Vec::new(),
        }
    }
}

pub fn parse(text: &str) -> Result<UpdateInfo, String> {
    let info: UpdateInfo =
        serde_yaml_ng::from_str(text).map_err(|e| format!("invalid update info: {e}"))?;
    if info.version.trim().is_empty() {
        return Err("invalid update info: no version".into());
    }
    if info.file_list().is_empty() {
        return Err("invalid update info: no files".into());
    }
    Ok(info)
}

/// The version without a leading `v` (GitHub tags), parsed as semver.
pub fn version(text: &str) -> Option<semver::Version> {
    semver::Version::parse(text.trim().trim_start_matches('v')).ok()
}

/// The feed's version is greater than ours, never a downgrade (semver: a
/// prerelease sorts before its release).
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (version(latest), version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

fn file_name(url: &str) -> &str {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

/// The first file whose name ends with one of `extensions` (case-insensitive),
/// in that order of preference. Files built for another architecture
/// (`arm64` / `aarch64` in the name) are skipped on x86_64 and preferred on
/// ARM.
pub fn pick<'a>(files: &'a [FileInfo], extensions: &[&str], arm: bool) -> Option<&'a FileInfo> {
    let is_arm = |f: &FileInfo| {
        let name = file_name(&f.url).to_ascii_lowercase();
        name.contains("arm64") || name.contains("aarch64")
    };
    for ext in extensions {
        let suffix = format!(".{}", ext.to_ascii_lowercase());
        let matching: Vec<&FileInfo> = files
            .iter()
            .filter(|f| file_name(&f.url).to_ascii_lowercase().ends_with(&suffix))
            .collect();
        if let Some(file) = matching
            .iter()
            .find(|f| is_arm(f) == arm)
            .or_else(|| if arm { matching.first() } else { None })
        {
            return Some(file);
        }
    }
    None
}

/// A file's URL: an absolute URL stays, a relative one is resolved against
/// the folder the update info came from.
pub fn resolve(base: &str, url: &str) -> String {
    if url.starts_with("https://") || url.starts_with("http://") {
        return url.to_string();
    }
    let base = base.trim_end_matches('/');
    let url = url.trim_start_matches("./").trim_start_matches('/');
    // electron-builder writes file names as they are; spaces need escaping
    format!("{base}/{}", url.replace(' ', "%20"))
}

/// A file name safe to write into the cache folder: the URL's last segment
/// (percent-decoded spaces), else `update.<ext>`.
pub fn safe_file_name(url: &str, fallback_ext: &str) -> String {
    let name = file_name(url).replace("%20", " ");
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '+'));
    if ok {
        name
    } else {
        format!("update.{fallback_ext}")
    }
}
