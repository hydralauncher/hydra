use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime};

use super::file::hash_file;
use super::types::{HashFilesResult, HashedLocalFile, LocalFileHashCacheEntry};

pub struct HashFilesBestEffortResult {
    pub result: HashFilesResult,
    pub failures: Vec<(String, String)>,
}

pub const MAX_CONCURRENT_HASHES: usize = 8;
const SHA256_HEX_HASH_LENGTH: usize = 64;
const HASH_ALGORITHM: &str = "sha256";
const CACHE_RACY_TIMESTAMP_WINDOW: Duration = Duration::seconds(2);
static HASHING_POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();

fn hashing_pool() -> &'static rayon::ThreadPool {
    HASHING_POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(MAX_CONCURRENT_HASHES)
            .thread_name(|index| format!("cloud-save-hash-{index}"))
            .build()
            .expect("failed to create cloud save hashing pool")
    })
}

fn offset_datetime(value: SystemTime) -> Result<OffsetDateTime, String> {
    let datetime = match value.duration_since(UNIX_EPOCH) {
        Ok(duration) => Duration::try_from(duration)
            .ok()
            .and_then(|duration| OffsetDateTime::UNIX_EPOCH.checked_add(duration)),
        Err(error) => Duration::try_from(error.duration())
            .ok()
            .and_then(|duration| OffsetDateTime::UNIX_EPOCH.checked_sub(duration)),
    }
    .ok_or_else(|| "cloud_save_invalid_file_timestamp".to_string())?;

    (0..=9999)
        .contains(&datetime.year())
        .then_some(datetime)
        .ok_or_else(|| "cloud_save_invalid_file_timestamp".to_string())
}

pub(crate) fn format_modified_at(modified: SystemTime) -> Result<String, String> {
    let datetime = offset_datetime(modified)?;
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}Z",
        datetime.year(),
        u8::from(datetime.month()),
        datetime.day(),
        datetime.hour(),
        datetime.minute(),
        datetime.second(),
        datetime.nanosecond()
    ))
}

#[cfg(unix)]
fn metadata_fingerprint(_path: &str, metadata: &fs::Metadata) -> Option<String> {
    use std::os::unix::fs::MetadataExt;

    Some(format!(
        "unix:{}:{}:{}:{}",
        metadata.dev(),
        metadata.ino(),
        metadata.ctime(),
        metadata.ctime_nsec()
    ))
}

#[cfg(windows)]
fn metadata_fingerprint(path: &str, metadata: &fs::Metadata) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO,
    };

    let file = fs::File::open(path).ok()?;
    let mut basic_info = FILE_BASIC_INFO::default();
    // SAFETY: `file` keeps the handle alive and `basic_info` provides the
    // correctly sized writable buffer required for `FileBasicInfo`.
    let succeeded = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            std::ptr::from_mut(&mut basic_info).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if succeeded == 0 {
        return None;
    }

    Some(format!(
        "windows:{}:{}:{}",
        metadata.creation_time(),
        metadata.file_attributes(),
        basic_info.ChangeTime
    ))
}

#[cfg(not(any(unix, windows)))]
fn metadata_fingerprint(_path: &str, _metadata: &fs::Metadata) -> Option<String> {
    None
}

fn cache_timestamp_is_stable(modified: SystemTime, hashed_at: &str) -> bool {
    let Ok(modified) = offset_datetime(modified) else {
        return false;
    };
    let Ok(hashed_at) = OffsetDateTime::parse(hashed_at, &Rfc3339) else {
        return false;
    };

    // Filesystems with coarse mtimes can report the same timestamp for two
    // adjacent writes. Rehash once after that window before trusting the cache.
    hashed_at
        .checked_sub(CACHE_RACY_TIMESTAMP_WINDOW)
        .is_some_and(|safe_before| modified <= safe_before)
}

fn is_valid_hash(hash: &str) -> bool {
    hash.len() == SHA256_HEX_HASH_LENGTH
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn hash_file_with_cache(
    absolute_path: String,
    cached: Option<&LocalFileHashCacheEntry>,
) -> Result<HashedLocalFile, String> {
    let metadata = fs::metadata(&absolute_path).map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("cloud_save_hash_path_is_not_file".to_string());
    }

    let size_bytes = metadata.len() as f64;
    let modified = metadata.modified().map_err(|error| error.to_string())?;
    let last_modified_at = format_modified_at(modified)?;
    let metadata_fingerprint = metadata_fingerprint(&absolute_path, &metadata);
    let cached = cached.filter(|entry| {
        entry.absolute_path == absolute_path
            && entry.size_bytes == size_bytes
            && entry.last_modified_at == last_modified_at
            && entry.algorithm.as_deref() == Some(HASH_ALGORITHM)
            && is_valid_hash(&entry.hash)
            && metadata_fingerprint.is_some()
            && entry.metadata_fingerprint == metadata_fingerprint
            && entry
                .hashed_at
                .as_deref()
                .is_some_and(|hashed_at| cache_timestamp_is_stable(modified, hashed_at))
    });
    let cached =
        cached.and_then(|entry| entry.hashed_at.as_ref().map(|hashed_at| (entry, hashed_at)));
    let (hash, hashed_at) = match cached {
        Some((entry, hashed_at)) => (entry.hash.clone(), hashed_at.clone()),
        None => (
            hash_file(&absolute_path)?,
            format_modified_at(SystemTime::now())?,
        ),
    };

    Ok(HashedLocalFile {
        absolute_path,
        size_bytes,
        last_modified_at,
        hash,
        hashed_at,
        metadata_fingerprint,
    })
}

pub fn hash_files(
    absolute_paths: Vec<String>,
    hash_cache: Vec<LocalFileHashCacheEntry>,
) -> Result<HashFilesResult, String> {
    let result = hash_files_best_effort(absolute_paths, hash_cache);
    if let Some((_, error)) = result.failures.into_iter().next() {
        return Err(error);
    }
    Ok(result.result)
}

pub fn hash_files_best_effort(
    absolute_paths: Vec<String>,
    hash_cache: Vec<LocalFileHashCacheEntry>,
) -> HashFilesBestEffortResult {
    let paths = absolute_paths
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let cache_by_path = hash_cache
        .into_iter()
        .map(|entry| (entry.absolute_path.clone(), entry))
        .collect::<HashMap<_, _>>();

    let results = hashing_pool().install(|| {
        paths
            .into_par_iter()
            .map(|absolute_path| {
                let cached = cache_by_path.get(&absolute_path);
                let path = absolute_path.clone();
                hash_file_with_cache(absolute_path, cached).map_err(|error| (path, error))
            })
            .collect::<Vec<_>>()
    });
    let mut files = Vec::new();
    let mut failures = Vec::new();
    for result in results {
        match result {
            Ok(file) => files.push(file),
            Err(failure) => failures.push(failure),
        }
    }
    let hash_cache = files
        .iter()
        .map(|file| LocalFileHashCacheEntry {
            absolute_path: file.absolute_path.clone(),
            size_bytes: file.size_bytes,
            last_modified_at: file.last_modified_at.clone(),
            hash: file.hash.clone(),
            algorithm: Some(HASH_ALGORITHM.to_string()),
            hashed_at: Some(file.hashed_at.clone()),
            metadata_fingerprint: file.metadata_fingerprint.clone(),
        })
        .collect();

    HashFilesBestEffortResult {
        result: HashFilesResult { files, hash_cache },
        failures,
    }
}
