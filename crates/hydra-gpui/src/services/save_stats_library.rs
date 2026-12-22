//! The save stats parsers: a library built from a private repository and
//! downloaded through hydra-api (`GET /save-stats/parsers`), so parsers
//! change without a Hydra release.
//!
//! The answer holds a manifest, its Ed25519 signature and a short-lived link
//! per file. Nothing is loaded unless the signature matches
//! `HYDRA_SAVE_STATS_PUBLIC_KEY` (fixed at build time) and the file's sha512
//! matches the manifest; a build without the key loads nothing. The copy kept
//! in Hydra's data folder is checked the same way each time it is loaded.
//!
//! The C interface is `src/ffi.rs` of that repository: JSON in, JSON out.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hydra_cloud_save::save_files::LocalSaveFile;
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_update::verify;
use libloading::Library;
use serde_json::{Value, json};

/// The interface this build speaks (`ABI` in the library's `ffi.rs`).
const ABI: u64 = 1;
const MANIFEST_SCHEMA: u64 = 1;
const PATH: &str = "/save-stats/parsers";
const FOLDER: &str = "save-stats";
const RELEASE_FILE: &str = "release.json";
const NOT_FOUND: u16 = 404;
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(10 * 60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// The library is about 13 MB; the manifest's size is refused past this.
const MAX_FILE_BYTES: u64 = 128 << 20;

type Abi = unsafe extern "C" fn() -> u32;
type Games = unsafe extern "C" fn(*mut usize) -> *mut u8;
type Parse = unsafe extern "C" fn(*const u8, usize, *mut usize) -> *mut u8;
type Free = unsafe extern "C" fn(*mut u8, usize);

struct Game {
    contract_version: u32,
    steam_app_ids: Vec<String>,
}

/// A loaded library. Never unloaded: a newer release is loaded next to it.
pub struct Parsers {
    pub version: String,
    games: Vec<Game>,
    parse: Parse,
    free: Free,
}

struct State {
    parsers: Option<&'static Parsers>,
    next_check: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    parsers: None,
    next_check: None,
});

/// The parsers, downloaded or updated first when it is time to check. Blocks
/// on the network: for the save stats worker only. `None` when there are
/// none to use.
pub fn current(api: &HydraApi) -> Option<&'static Parsers> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    if state.next_check.is_some_and(|at| Instant::now() < at) {
        return state.parsers;
    }
    let wait = match refresh(api, &mut state) {
        Ok(()) => CHECK_EVERY,
        Err(error) => {
            log::warn!("Save stats parsers: {error}");
            RETRY_AFTER_FAILURE
        }
    };
    state.next_check = Some(Instant::now() + wait);
    state.parsers
}

fn refresh(api: &HydraApi, state: &mut State) -> Result<(), String> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("HYDRA_SAVE_STATS_LIBRARY") {
        if state.parsers.is_none() {
            state.parsers = Some(load(Path::new(&path), "local")?);
        }
        return Ok(());
    }
    let Some(key) = verify::public_key(env!("HYDRA_BUILD_HYDRA_SAVE_STATS_PUBLIC_KEY"))? else {
        log::debug!("Save stats parsers: this build has no public key for them");
        return Ok(());
    };
    let dir = hydra_db::paths::native_user_data()
        .ok_or("no data folder")?
        .join(FOLDER);

    let release = match api.get(PATH, &[], Options::default()) {
        Ok(release) => release,
        Err(ApiError::Status {
            status: NOT_FOUND, ..
        }) => return Ok(()),
        Err(error) => {
            if state.parsers.is_none() {
                state.parsers = kept(&dir, &key);
            }
            return Err(format!("could not check for a release: {error}"));
        }
    };
    let manifest = Manifest::verified(&release, &key)?;
    if state
        .parsers
        .is_some_and(|parsers| parsers.version == manifest.version)
    {
        return Ok(());
    }
    let file = dir.join(manifest.local_name());
    if !manifest.matches(&file) {
        let url = release["files"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|link| link["name"] == manifest.file_name.as_str())
            .and_then(|link| link["url"].as_str())
            .ok_or("the release has no link to its file")?;
        download(url, &manifest, &dir, &file)?;
    }
    let parsers = load(&file, &manifest.version)?;
    let kept = json!({ "manifest": release["manifest"], "signature": release["signature"] });
    if let Err(error) = std::fs::write(dir.join(RELEASE_FILE), kept.to_string()) {
        log::warn!("Could not keep the save stats parsers' manifest: {error}");
    }
    remove_others(&dir, &file);
    log::info!(
        "Save stats parsers {} loaded ({} games)",
        parsers.version,
        parsers.games.len()
    );
    state.parsers = Some(parsers);
    Ok(())
}

/// The release of the last run, for when the API can't be reached.
fn kept(dir: &Path, key: &[u8]) -> Option<&'static Parsers> {
    let release = serde_json::from_slice(&std::fs::read(dir.join(RELEASE_FILE)).ok()?).ok()?;
    let manifest = Manifest::verified(&release, key).ok()?;
    let file = dir.join(manifest.local_name());
    if !manifest.matches(&file) {
        return None;
    }
    load(&file, &manifest.version)
        .inspect_err(|error| log::warn!("Save stats parsers: {error}"))
        .ok()
}

/// What a signed manifest says about this platform's file.
struct Manifest {
    version: String,
    file_name: String,
    size: u64,
    sha512: String,
}

impl Manifest {
    fn verified(release: &Value, key: &[u8]) -> Result<Self, String> {
        let text = |key: &str| {
            release[key]
                .as_str()
                .ok_or_else(|| format!("the release has no {key}"))
        };
        let manifest = text("manifest")?;
        verify::check_signature(manifest.as_bytes(), text("signature")?, key)?;
        let manifest: Value = serde_json::from_str(manifest).map_err(|error| error.to_string())?;
        if manifest["schema"].as_u64() != Some(MANIFEST_SCHEMA)
            || manifest["abi"].as_u64() != Some(ABI)
        {
            return Err("the release is for another version of Hydra".into());
        }
        let arch = if cfg!(target_arch = "x86_64") {
            "x64"
        } else {
            "arm64"
        };
        let file = manifest["files"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|file| file["os"] == std::env::consts::OS && file["arch"] == arch)
            .ok_or("the release has no file for this platform")?;
        let parsed = Manifest {
            version: manifest["version"].as_str().unwrap_or_default().into(),
            file_name: file["name"].as_str().unwrap_or_default().into(),
            size: file["size"].as_u64().unwrap_or_default(),
            sha512: file["sha512"].as_str().unwrap_or_default().into(),
        };
        // both become a file name
        let plain = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        };
        if !plain(&parsed.version) || !plain(&parsed.file_name) || parsed.size > MAX_FILE_BYTES {
            return Err("the release's manifest is not valid".into());
        }
        Ok(parsed)
    }

    fn local_name(&self) -> String {
        format!("{}-{}", self.version, self.file_name)
    }

    fn matches(&self, file: &Path) -> bool {
        verify::sha512_file(file).is_ok_and(|sha512| verify::same_sha512(&sha512, &self.sha512))
    }
}

fn download(url: &str, manifest: &Manifest, dir: &Path, file: &Path) -> Result<(), String> {
    use std::io::Read as _;

    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    // `without_url`: the link is signed, so it stays out of the logs.
    let response = reqwest::blocking::Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .and_then(|client| client.get(url).send())
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("download failed: {}", error.without_url()))?;
    let mut bytes = Vec::new();
    response
        .take(manifest.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("download failed: {error}"))?;
    let partial = dir.join(format!("{}.partial", manifest.local_name()));
    std::fs::write(&partial, &bytes).map_err(|error| error.to_string())?;
    if !manifest.matches(&partial) {
        let _ = std::fs::remove_file(&partial);
        return Err("the downloaded file does not match its manifest".into());
    }
    std::fs::rename(&partial, file).map_err(|error| error.to_string())
}

/// Earlier releases. One still loaded can't be removed on Windows; a later
/// run removes it.
fn remove_others(dir: &Path, current: &Path) {
    let others = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path != current && path.file_name() != Some(RELEASE_FILE.as_ref()));
    for path in others {
        let _ = std::fs::remove_file(path);
    }
}

fn open(path: &Path) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    // SAFETY: the file is the one whose signed hash was just checked. The
    // flags keep its imports to System32.
    unsafe {
        use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WindowsLibrary};
        WindowsLibrary::load_with_flags(path, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Library::from)
    }
    #[cfg(not(windows))]
    // SAFETY: the file is the one whose signed hash was just checked.
    unsafe {
        Library::new(path)
    }
}

fn load(path: &Path, version: &str) -> Result<&'static Parsers, String> {
    let library = open(path).map_err(|error| format!("could not load the library: {error}"))?;
    // SAFETY: the signatures are the library's `ffi.rs` ones for `ABI`, which
    // is checked before any other function is called.
    let (games, parse, free) = unsafe {
        let abi = *library
            .get::<Abi>(b"hydra_save_stats_abi\0")
            .map_err(|error| error.to_string())?;
        if u64::from(abi()) != ABI {
            return Err("the library has another interface".into());
        }
        (
            *library
                .get::<Games>(b"hydra_save_stats_games\0")
                .map_err(|error| error.to_string())?,
            *library
                .get::<Parse>(b"hydra_save_stats_parse\0")
                .map_err(|error| error.to_string())?,
            *library
                .get::<Free>(b"hydra_save_stats_free\0")
                .map_err(|error| error.to_string())?,
        )
    };
    let mut len = 0;
    // SAFETY: `len` is writable, and the answer is taken once.
    let list = unsafe { take(games(&mut len), len, free) }.ok_or("the library lists no games")?;
    let games = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|game| {
            Some(Game {
                contract_version: u32::try_from(game["contractVersion"].as_u64()?).ok()?,
                steam_app_ids: game["steamAppIds"]
                    .as_array()?
                    .iter()
                    .filter_map(|id| id.as_str().map(str::to_string))
                    .collect(),
            })
        })
        .collect();
    std::mem::forget(library);
    Ok(Box::leak(Box::new(Parsers {
        version: version.to_string(),
        games,
        parse,
        free,
    })))
}

/// Reads and frees an answer of the library.
///
/// # Safety
/// `answer` and `len` must come from one call of the library `free` is from,
/// and be passed here once.
unsafe fn take(answer: *mut u8, len: usize, free: Free) -> Option<Value> {
    if answer.is_null() {
        return None;
    }
    // SAFETY: the library returned `len` readable bytes, freed only here.
    unsafe {
        let value = serde_json::from_slice(std::slice::from_raw_parts(answer, len)).ok();
        free(answer, len);
        value
    }
}

impl Parsers {
    /// The game's contract version, when the library reads it.
    pub fn contract_version(&self, shop: &str, object_id: &str) -> Option<u32> {
        (shop == "steam").then_some(())?;
        self.games
            .iter()
            .find(|game| game.steam_app_ids.iter().any(|id| id == object_id))
            .map(|game| game.contract_version)
    }

    /// The game's stats document, `{game, contractVersion, data}`; `None`
    /// when the files gave nothing.
    pub fn parse(&self, shop: &str, object_id: &str, files: &[LocalSaveFile]) -> Option<Value> {
        let files: Vec<Value> = files
            .iter()
            .filter_map(|file| {
                Some(json!({
                    "rawPath": file.raw_path,
                    "relativePath": file.relative_path,
                    "path": path_text(&file.absolute_path)?,
                    "size": file.size,
                    "modifiedAtMs": file.modified_at_ms,
                    "storeUserId": file.store_user_id,
                }))
            })
            .collect();
        let request = json!({ "shop": shop, "objectId": object_id, "files": files }).to_string();
        let mut len = 0;
        // SAFETY: `request` outlives the call, `len` is writable, and the
        // answer is taken once.
        unsafe {
            let answer = (self.parse)(request.as_ptr(), request.len(), &mut len);
            take(answer, len, self.free)
        }
    }
}

/// JSON can't carry a path that isn't Unicode: that file is left out.
fn path_text(path: &Path) -> Option<&str> {
    let text = path.to_str();
    if text.is_none() {
        log::warn!("A save file is skipped: its path is not Unicode");
    }
    text
}
