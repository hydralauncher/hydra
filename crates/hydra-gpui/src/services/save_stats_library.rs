//! The save stats parsers: a library built in a private repository and shipped
//! beside the executable (`tools/save-stats.json` pins its version, the
//! packaging scripts fetch it).
//!
//! Debug builds look in `binaries/save-stats/` first, where
//! `tools/save-stats.py` puts a published or a local build, or at the path in
//! `HYDRA_SAVE_STATS_LIBRARY`. They load a copy and load it again when the file
//! changes, so it can be replaced while Hydra runs.
//!
//! The C interface is `src/ffi.rs` of that repository: JSON in, JSON out.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use hydra_cloud_save::save_files::LocalSaveFile;
use libloading::Library;
use serde_json::{Value, json};

/// The interface this build speaks (`ABI` in the library's `ffi.rs`).
const ABI: u64 = 1;
const FILE_NAME: &str = if cfg!(windows) {
    "hydra_save_stats.dll"
} else {
    "libhydra_save_stats.so"
};

type Abi = unsafe extern "C" fn() -> u32;
type Games = unsafe extern "C" fn(*mut usize) -> *mut u8;
type Parse = unsafe extern "C" fn(*const u8, usize, *mut usize) -> *mut u8;
type Free = unsafe extern "C" fn(*mut u8, usize);

struct Game {
    contract_version: u32,
    steam_app_ids: Vec<String>,
}

/// A loaded library. Never unloaded: a debug build loads a changed one next to
/// it.
pub struct Parsers {
    /// Tells one file from another in a debug build, where it can change.
    pub build: String,
    games: Vec<Game>,
    parse: Parse,
    free: Free,
}

/// Where `tools/save-stats.py` puts the library, and debug builds their copies
/// of it: in the repository, so only the developer writes there.
#[cfg(debug_assertions)]
const DEV_FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../binaries/save-stats");

struct Loaded {
    file: PathBuf,
    modified: Option<SystemTime>,
    parsers: &'static Parsers,
}

static LOADED: Mutex<Option<Loaded>> = Mutex::new(None);

/// The parsers, loaded once. `None` when that fails: the next call tries again.
pub fn current() -> Option<&'static Parsers> {
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(loaded) = &*loaded
        && !cfg!(debug_assertions)
    {
        return Some(loaded.parsers);
    }
    let Some(file) = find() else {
        log::warn!("Save stats: {FILE_NAME} is missing");
        return None;
    };
    let modified = std::fs::metadata(&file)
        .and_then(|data| data.modified())
        .ok();
    if let Some(loaded) = &*loaded
        && loaded.file == file
        && loaded.modified == modified
    {
        return Some(loaded.parsers);
    }
    let parsers = load_file(&file, modified)
        .inspect(|parsers| {
            log::info!("Save stats parsers loaded ({} games)", parsers.games.len());
        })
        .inspect_err(|error| log::warn!("Save stats parsers: {error}"))
        .ok()?;
    *loaded = Some(Loaded {
        file,
        modified,
        parsers,
    });
    Some(parsers)
}

fn find() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        if let Some(path) = std::env::var_os("HYDRA_SAVE_STATS_LIBRARY") {
            return Some(PathBuf::from(path)).filter(|file| file.is_file());
        }
        let fetched = Path::new(DEV_FOLDER).join(FILE_NAME);
        if fetched.is_file() {
            return Some(fetched);
        }
    }
    let beside = std::env::current_exe().ok()?.parent()?.join(FILE_NAME);
    beside.is_file().then_some(beside)
}

#[cfg(not(debug_assertions))]
fn load_file(file: &Path, _modified: Option<SystemTime>) -> Result<&'static Parsers, String> {
    load(file, String::new())
}

/// Loads a copy: Windows locks a loaded file and never loads one path twice.
#[cfg(debug_assertions)]
fn load_file(file: &Path, modified: Option<SystemTime>) -> Result<&'static Parsers, String> {
    let build = modified
        .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_nanos())
        .to_string();
    let folder = Path::new(DEV_FOLDER).join("loaded");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    // Copies of earlier runs; those still loaded stay.
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
    let copy = folder.join(format!("{}-{build}-{FILE_NAME}", std::process::id()));
    std::fs::copy(file, &copy).map_err(|error| format!("could not copy the library: {error}"))?;
    load(&copy, build)
}

fn open(path: &Path) -> Result<Library, libloading::Error> {
    #[cfg(windows)]
    // SAFETY: the file ships with Hydra (or a developer put it there). The
    // flags keep its imports to System32.
    unsafe {
        use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WindowsLibrary};
        WindowsLibrary::load_with_flags(path, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Library::from)
    }
    #[cfg(not(windows))]
    // SAFETY: the file ships with Hydra (or a developer put it there).
    unsafe {
        Library::new(path)
    }
}

fn load(path: &Path, build: String) -> Result<&'static Parsers, String> {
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
        build,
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
