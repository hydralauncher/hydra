use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hydra_core::api::{HydraApi, Options};
use serde_json::Value;

use crate::recompilation::{Ref, executable_override_for};
use crate::recompilation_proton::PortPlatform;

const ZIP_TAIL_BYTES: u64 = 66_000;
const ZIP_END_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_END_SIGNATURE: u32 = 0x0606_4b50;
const ZIP_ENTRY_SIGNATURE: u32 = 0x0201_4b50;
const FOLDER_SCAN_DEPTH: usize = 3;
const MIN_NAME_WORD_LENGTH: usize = 3;
const INDEX_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ZIP_INDEX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PARALLEL_INDEX_READS: usize = 4;
const CACHE_FOR: Duration = Duration::from_secs(10 * 60);
const GENERIC_WORDS: [&str; 10] = [
    "the",
    "recomp",
    "recompiled",
    "recomped",
    "decomp",
    "port",
    "edition",
    "launcher",
    "remastered",
    "public",
];
const SKIPPED_PROGRAM_WORDS: [&str; 7] = [
    "unins",
    "setup",
    "install",
    "crash",
    "vcredist",
    "vc_redist",
    "dxsetup",
];
const OTHER_BUILD_WORDS: [&str; 6] = ["arm64", "aarch64", "flatpak", "debug", "symbols", "source"];
const NOT_PROGRAMS: [&str; 4] = ["license", "readme", "version", "changelog"];

#[derive(Clone, Debug)]
struct ZipEntry {
    name: String,
    crc32: u32,
    size: u64,
}

#[derive(Clone, Debug)]
enum NameMatcher {
    Same(String),
    AppImage(String),
}

impl NameMatcher {
    fn matches(&self, file_name: &str) -> bool {
        let lower = file_name.to_lowercase();
        match self {
            NameMatcher::Same(expected) => lower == expected.to_lowercase(),
            NameMatcher::AppImage(word) => {
                lower.ends_with(".appimage") && leading_word(&lower) == *word
            }
        }
    }
}

fn leading_word(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_string()
}

type Cache<T> = Mutex<Option<HashMap<String, (Instant, T)>>>;

fn cached<T: Clone>(cache: &Cache<T>, key: &str) -> Option<T> {
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(key))
        .filter(|(at, _)| at.elapsed() < CACHE_FOR)
        .map(|(_, value)| value.clone())
}

fn store<T>(cache: &Cache<T>, key: &str, value: T) {
    cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key.to_string(), (Instant::now(), value));
}

fn fetch_range(
    client: &reqwest::blocking::Client,
    url: &str,
    start: u64,
    end: u64,
) -> Option<Vec<u8>> {
    let response = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={start}-{end}"))
        .timeout(INDEX_TIMEOUT)
        .send()
        .ok()?;
    if response.status().as_u16() != 206 {
        return None;
    }
    response.bytes().ok().map(|b| b.to_vec())
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

fn read_zip_entries(
    client: &reqwest::blocking::Client,
    url: &str,
    size: u64,
) -> Option<Vec<ZipEntry>> {
    if size == 0 {
        return None;
    }
    let tail_start = size.saturating_sub(ZIP_TAIL_BYTES);
    let tail = fetch_range(client, url, tail_start, size - 1)?;
    if tail.len() < 22 {
        return None;
    }
    let end = (0..=tail.len() - 22)
        .rev()
        .find(|&i| u32_at(&tail, i) == Some(ZIP_END_SIGNATURE))?;
    let mut index_size = u64::from(u32_at(&tail, end + 12)?);
    let mut index_start = u64::from(u32_at(&tail, end + 16)?);
    if index_start == 0xffff_ffff {
        let zip64 = (0..end)
            .rev()
            .find(|&i| u32_at(&tail, i) == Some(ZIP64_END_SIGNATURE))?;
        index_size = u64_at(&tail, zip64 + 40)?;
        index_start = u64_at(&tail, zip64 + 48)?;
    }
    if index_size == 0 {
        return Some(Vec::new());
    }
    if index_size > MAX_ZIP_INDEX_BYTES {
        return None;
    }
    let index_end = index_start.checked_add(index_size - 1)?;
    if index_end >= size {
        return None;
    }
    let index = fetch_range(client, url, index_start, index_end)?;
    let mut entries = Vec::new();
    let mut offset = 0usize;
    while offset + 46 <= index.len() {
        if u32_at(&index, offset) != Some(ZIP_ENTRY_SIGNATURE) {
            break;
        }
        let name_length = usize::from(u16_at(&index, offset + 28)?);
        let extra_length = usize::from(u16_at(&index, offset + 30)?);
        let comment_length = usize::from(u16_at(&index, offset + 32)?);
        let name = index.get(offset + 46..offset + 46 + name_length)?;
        entries.push(ZipEntry {
            name: String::from_utf8_lossy(name).replace('\\', "/"),
            crc32: u32_at(&index, offset + 16)?,
            size: u64::from(u32_at(&index, offset + 24)?),
        });
        offset += 46 + name_length + extra_length + comment_length;
    }
    Some(entries)
}

static ZIP_INDEXES: Cache<Option<Arc<Vec<ZipEntry>>>> = Mutex::new(None);

fn read_zip_entries_cached(
    client: &reqwest::blocking::Client,
    url: &str,
    size: u64,
) -> Option<Arc<Vec<ZipEntry>>> {
    if let Some(found) = cached(&ZIP_INDEXES, url) {
        return found;
    }
    let read = read_zip_entries(client, url, size).map(Arc::new);
    store(&ZIP_INDEXES, url, read.clone());
    read
}

static RELEASE_LISTS: Cache<Arc<Vec<Value>>> = Mutex::new(None);

fn published_at(release: &Value) -> i64 {
    release
        .get("publishedAt")
        .and_then(Value::as_str)
        .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

fn is_latest(release: &Value) -> bool {
    release.get("isLatest").and_then(Value::as_bool) == Some(true)
}

fn releases_cached(api: &HydraApi, r: &Ref) -> Option<Arc<Vec<Value>>> {
    let key = format!("{}:{}", r.object_id, r.slug);
    if let Some(found) = cached(&RELEASE_LISTS, &key) {
        return Some(found);
    }
    let response = api
        .get(
            &format!(
                "/games/launchbox/{}/recompilations/{}/releases",
                r.object_id, r.slug
            ),
            &[],
            Options::public(),
        )
        .ok()?;
    let mut releases = response
        .get("releases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    releases.sort_by(|a, b| {
        is_latest(b)
            .cmp(&is_latest(a))
            .then(published_at(b).cmp(&published_at(a)))
    });
    let releases = Arc::new(releases);
    store(&RELEASE_LISTS, &key, releases.clone());
    Some(releases)
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn assets(release: &Value) -> Vec<Value> {
    release
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn is_install_target(asset: &Value, platform: PortPlatform) -> bool {
    asset.get("isInstallTarget").and_then(Value::as_bool) == Some(true)
        && text(asset, "os") == platform.os()
}

fn is_version_part(part: &str) -> bool {
    let digits = part.strip_prefix('v').unwrap_or(part);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn asset_key(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty() && !is_version_part(part))
        .collect::<Vec<_>>()
        .join("-")
}

fn pick_release_assets(
    release: &Value,
    platform: PortPlatform,
    latest_key: Option<&str>,
) -> Vec<Value> {
    let all = assets(release);
    if let Some(marked) = all.iter().find(|a| is_install_target(a, platform)) {
        return vec![marked.clone()];
    }
    let mut candidates: Vec<Value> = all
        .into_iter()
        .filter(|a| {
            let name = text(a, "name").to_lowercase();
            text(a, "os") == platform.os() && !OTHER_BUILD_WORDS.iter().any(|w| name.contains(w))
        })
        .collect();
    candidates.sort_by_key(|a| Some(asset_key(text(a, "name")).as_str()) != latest_key);
    candidates
}

fn list_release_assets(releases: &[Value], platform: PortPlatform) -> Vec<(Value, Value)> {
    let latest_key = releases.first().and_then(|r| {
        assets(r)
            .into_iter()
            .find(|a| is_install_target(a, platform))
            .map(|a| asset_key(text(&a, "name")))
    });
    releases
        .iter()
        .flat_map(|release| {
            pick_release_assets(release, platform, latest_key.as_deref())
                .into_iter()
                .map(move |asset| (release.clone(), asset))
        })
        .collect()
}

fn is_zip(asset: &Value) -> bool {
    text(asset, "name").to_lowercase().ends_with(".zip")
}

fn asset_size(asset: &Value) -> u64 {
    asset.get("size").and_then(Value::as_u64).unwrap_or(0)
}

pub fn warm_release_indexes(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    platform: PortPlatform,
) {
    let Some(releases) = releases_cached(api, r) else {
        return;
    };
    let candidates: Vec<(Value, Value)> = list_release_assets(&releases, platform)
        .into_iter()
        .filter(|(_, asset)| is_zip(asset))
        .collect();
    for chunk in candidates.chunks(MAX_PARALLEL_INDEX_READS) {
        std::thread::scope(|scope| {
            for (_, asset) in chunk {
                scope.spawn(|| {
                    read_zip_entries_cached(client, text(asset, "url"), asset_size(asset))
                });
            }
        });
    }
}

fn crc32_file(path: &Path) -> Option<u32> {
    let mut file = fs::File::open(path).ok()?;
    let mut crc = flate2::Crc::new();
    let mut buffer = vec![0u8; crate::recompilation::READ_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        crc.update(&buffer[..read]);
    }
    Some(crc.sum())
}

fn base_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn read_indexes(
    client: &reqwest::blocking::Client,
    candidates: &[(Value, Value)],
    read: &std::sync::atomic::AtomicU64,
    total: u64,
    on_progress: &(dyn Fn(u64, u64) + Sync),
) -> Vec<Option<Arc<Vec<ZipEntry>>>> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = candidates
            .iter()
            .map(|(_, asset)| {
                scope.spawn(move || {
                    let index = is_zip(asset)
                        .then(|| {
                            read_zip_entries_cached(client, text(asset, "url"), asset_size(asset))
                        })
                        .flatten();
                    let done = read.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    on_progress(done, total);
                    index
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    })
}

pub fn identify_folder_version(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    program: &Path,
    platform: PortPlatform,
    on_progress: &(dyn Fn(u64, u64) + Sync),
) -> Option<String> {
    let size = fs::metadata(program).ok()?.len();
    let program_name = program.file_name()?.to_string_lossy().to_lowercase();
    let releases = releases_cached(api, r)?;
    let candidates = list_release_assets(&releases, platform);
    let total = candidates.len().max(1) as u64;
    on_progress(0, total);
    let read = std::sync::atomic::AtomicU64::new(0);
    let mut local_crc: Option<Option<u32>> = None;
    let mut local_sha: Option<Option<String>> = None;
    for chunk in candidates.chunks(MAX_PARALLEL_INDEX_READS) {
        let indexes = read_indexes(client, chunk, &read, total, on_progress);
        for ((release, asset), entries) in chunk.iter().zip(indexes) {
            if let Some(entries) = entries {
                let Some(entry) = entries
                    .iter()
                    .find(|e| e.size == size && base_name(&e.name).to_lowercase() == program_name)
                else {
                    continue;
                };
                let crc = *local_crc.get_or_insert_with(|| crc32_file(program));
                if crc == Some(entry.crc32) {
                    return Some(text(release, "version").to_string());
                }
            } else if let Some(expected) = asset.get("sha256").and_then(Value::as_str)
                && asset_size(asset) == size
            {
                let sha = local_sha
                    .get_or_insert_with(|| crate::recompilation::sha256_file(program).ok())
                    .clone();
                if sha.as_deref() == Some(expected) {
                    return Some(text(release, "version").to_string());
                }
            }
        }
    }
    None
}

fn name_words(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= MIN_NAME_WORD_LENGTH && !GENERIC_WORDS.contains(w))
        .map(str::to_string)
        .collect()
}

fn is_program_name(file_name: &str, platform: PortPlatform) -> bool {
    let lower = file_name.to_lowercase();
    if SKIPPED_PROGRAM_WORDS.iter().any(|w| lower.contains(w)) {
        return false;
    }
    if platform == PortPlatform::Windows {
        return lower.ends_with(".exe");
    }
    lower.ends_with(".appimage")
        || lower.ends_with(".x86_64")
        || (!lower.contains('.') && !NOT_PROGRAMS.contains(&lower.as_str()))
}

fn pick_release_program(
    names: &[String],
    port_name: &str,
    platform: PortPlatform,
) -> Option<String> {
    let words = name_words(port_name);
    let mut programs: Vec<&String> = names
        .iter()
        .filter(|n| !n.ends_with('/'))
        .filter(|n| is_program_name(base_name(n), platform))
        .collect();
    let depth = |n: &str| n.split('/').count();
    let matches = |n: &str| {
        let base = base_name(n).to_lowercase();
        words.iter().any(|w| base.contains(w.as_str()))
    };
    programs.sort_by(|a, b| {
        depth(a)
            .cmp(&depth(b))
            .then(matches(b).cmp(&matches(a)))
            .then(a.cmp(b))
    });
    programs.first().copied().cloned()
}

fn release_program(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    port_name: &str,
    platform: PortPlatform,
) -> Option<NameMatcher> {
    let releases = releases_cached(api, r)?;
    let asset = assets(releases.first()?)
        .into_iter()
        .find(|a| is_install_target(a, platform))?;
    let name = text(&asset, "name").to_string();
    let lower = name.to_lowercase();
    if lower.ends_with(".appimage") {
        return Some(NameMatcher::AppImage(leading_word(&name)));
    }
    if is_program_name(&name, platform) {
        return Some(NameMatcher::Same(name));
    }
    if !lower.ends_with(".zip") {
        return None;
    }
    let entries = read_zip_entries_cached(client, text(&asset, "url"), asset_size(&asset))?;
    let names: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    pick_release_program(&names, port_name, platform)
        .map(|p| NameMatcher::Same(base_name(&p).to_string()))
}

static RELEASE_PROGRAMS: Cache<Option<NameMatcher>> = Mutex::new(None);

fn release_program_cached(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    port_name: &str,
    platform: PortPlatform,
) -> Option<NameMatcher> {
    let key = format!("{}:{}:{}", r.object_id, r.slug, platform.key());
    if let Some(found) = cached(&RELEASE_PROGRAMS, &key) {
        return found;
    }
    let found = release_program(api, client, r, port_name, platform);
    store(&RELEASE_PROGRAMS, &key, found.clone());
    found
}

pub fn warm_folder_check(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    port_name: &str,
    platforms: &[PortPlatform],
) {
    for &platform in platforms {
        release_program_cached(api, client, r, port_name, platform);
        warm_release_indexes(api, client, r, platform);
    }
}

fn expected_programs(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    port_name: &str,
    platform: PortPlatform,
) -> Vec<NameMatcher> {
    let mut expected = Vec::new();
    if let Some(name) = executable_override_for(&r.slug, platform) {
        expected.push(NameMatcher::Same(
            base_name(&name.replace('\\', "/")).to_string(),
        ));
    }
    if let Some(program) = release_program_cached(api, client, r, port_name, platform) {
        expected.push(program);
    }
    expected
}

fn find_file(directory: &Path, matches: &dyn Fn(&str) -> bool, depth: usize) -> Option<PathBuf> {
    if depth > FOLDER_SCAN_DEPTH {
        return None;
    }
    let mut entries: Vec<_> = fs::read_dir(directory).ok()?.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in &entries {
        if entry.file_type().is_ok_and(|t| t.is_file())
            && matches(&entry.file_name().to_string_lossy())
        {
            return Some(entry.path());
        }
    }
    for entry in &entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) || name.starts_with('.') {
            continue;
        }
        if let Some(found) = find_file(&entry.path(), matches, depth + 1) {
            return Some(found);
        }
    }
    None
}

pub fn resolve_picked_folder(directory: &Path) -> PathBuf {
    let visible: Vec<_> = fs::read_dir(directory)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    match visible.as_slice() {
        [only] if only.file_type().is_ok_and(|t| t.is_dir()) => only.path(),
        _ => directory.to_path_buf(),
    }
}

pub struct FolderCheck {
    pub fits: bool,
    pub executable: Option<PathBuf>,
}

pub fn check_picked_folder(
    api: &HydraApi,
    client: &reqwest::blocking::Client,
    r: &Ref,
    directory: &Path,
    port_name: &str,
    platforms: &[PortPlatform],
) -> FolderCheck {
    for &platform in platforms {
        let Some(name) = executable_override_for(&r.slug, platform) else {
            continue;
        };
        let expected = NameMatcher::Same(base_name(&name.replace('\\', "/")).to_string());
        if let Some(found) = find_file(directory, &|n| expected.matches(n), 0) {
            return FolderCheck {
                fits: true,
                executable: Some(found),
            };
        }
    }
    for &platform in platforms {
        let expected = expected_programs(api, client, r, port_name, platform);
        if expected.is_empty() {
            continue;
        }
        let found = find_file(directory, &|n| expected.iter().any(|m| m.matches(n)), 0);
        return FolderCheck {
            fits: found.is_some(),
            executable: found,
        };
    }
    let words = name_words(port_name);
    let named = find_file(
        directory,
        &|n| {
            let lower = n.to_lowercase();
            platforms.iter().any(|&p| is_program_name(n, p))
                && words.iter().any(|w| lower.contains(w.as_str()))
        },
        0,
    );
    FolderCheck {
        fits: named.is_some(),
        executable: named,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_key_drops_versions() {
        assert_eq!(
            asset_key("Zelda64Recomp-v1.2.0-Windows.zip"),
            "zelda64recomp-windows-zip"
        );
        assert_eq!(asset_key("port_1_5_linux.AppImage"), "port-linux-appimage");
    }

    #[test]
    fn program_names() {
        assert!(is_program_name(
            "Zelda64Recompiled.exe",
            PortPlatform::Windows
        ));
        assert!(!is_program_name("unins000.exe", PortPlatform::Windows));
        assert!(is_program_name("game.x86_64", PortPlatform::Linux));
        assert!(!is_program_name("README", PortPlatform::Linux));
        assert!(!is_program_name("lib.so", PortPlatform::Linux));
    }

    #[test]
    fn picks_shallow_named_program() {
        let names = vec![
            "deep/folder/Other.exe".to_string(),
            "Zelda64Recompiled.exe".to_string(),
            "Helper.exe".to_string(),
        ];
        assert_eq!(
            pick_release_program(&names, "Zelda 64: Recompiled", PortPlatform::Windows).as_deref(),
            Some("Zelda64Recompiled.exe")
        );
    }

    #[test]
    fn appimage_matcher_ignores_version() {
        let matcher = NameMatcher::AppImage(leading_word("Port-1.0.AppImage"));
        assert!(matcher.matches("Port-2.0.AppImage"));
        assert!(!matcher.matches("Other-2.0.AppImage"));
    }
}
