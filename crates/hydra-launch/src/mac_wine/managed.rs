//! The Wine runtime Hydra downloads when a Windows game first needs it.
//!
//! `pin.json` names the one runtime this version of Hydra was tested with: its
//! manifest's address and its archive's SHA-256. The manifest
//! (`tools/package/package-wine-runtime.py` writes it) has to carry the
//! signature hydra-update checks releases with, and the archive has to have
//! the pinned hash. An update is a new pin in a new Hydra.
//!
//! In `<userData>/mac-wine`:
//! - `downloads/<sha256>.part`: an interrupted download goes on from there;
//! - `runtimes/<sha256>`: a runtime, whole or not there at all. A game that
//!   runs keeps its folder, so an update never waits for it;
//! - `refused.json`: runtimes that didn't start here, not used again.
//!
//! The runtime before the pinned one stays: it plays games until an update has
//! arrived, when that doesn't start, and for the older Hydra a rolled back
//! app update puts back.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::runtime::{Runtime, data_folder, is_runtime};

/// A pin file to use instead, and with it another feed (development).
pub const PIN_VARIABLE: &str = "HYDRA_MAC_WINE_PIN";
const BUILT_IN_PIN: &str = include_str!("pin.json");
const SCHEMA: u32 = 1;
const NAME: &str = "hydra-wine";
/// Written last into a runtime's folder.
const MARKER_FILE: &str = ".hydra-runtime.json";
const REFUSED_FILE: &str = "refused.json";
/// Names in `runtimes` that aren't a runtime: one being unpacked or deleted.
const PARTIAL_PREFIX: &str = ".part-";
const TRASH_PREFIX: &str = ".trash-";
/// Left free on the disk, for prefixes and saves.
const SPARE_SPACE: u64 = 512 << 20;
/// Tries in a row that bring no byte.
const ATTEMPTS: u32 = 5;
const FIRST_START_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Pin {
    pub version: String,
    /// The manifest's address; its signature is `<manifest>.sig`, and the
    /// archive lies beside it.
    pub manifest: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Archive {
    file: String,
    size: u64,
    sha256: String,
    installed_size: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema: u32,
    name: String,
    version: String,
    minimum_macos: String,
    /// The developer who signed the loader, for a build with a profile.
    team: Option<String>,
    archive: Archive,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Marker {
    version: String,
    sha256: String,
    /// Milliseconds since 1970.
    installed_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The server can't be reached, or stopped answering.
    Network(String),
    /// What arrived isn't what was published.
    Damaged(String),
    /// Bytes that have to be free.
    NoSpace(u64),
    NeedsMacos(String),
    /// It was unpacked but doesn't start.
    DoesNotStart(String),
    Disk(String),
    Cancelled,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Network(e) => write!(f, "download: {e}"),
            Failure::Damaged(e) => write!(f, "refused: {e}"),
            Failure::NoSpace(bytes) => write!(f, "{} MB have to be free", bytes >> 20),
            Failure::NeedsMacos(version) => write!(f, "needs macOS {version}"),
            Failure::DoesNotStart(e) => write!(f, "doesn't start: {e}"),
            Failure::Disk(e) => write!(f, "{e}"),
            Failure::Cancelled => write!(f, "cancelled"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Download,
    Unpack,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Nothing is published for this version of Hydra.
    Unavailable,
    /// It will be downloaded when a game needs it.
    Missing,
    Working {
        step: Step,
        percent: u8,
    },
    Installed {
        version: String,
    },
    /// The last try; another runtime may still be there.
    Failed(Failure),
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn disk(path: &Path, needed: u64) -> impl Fn(std::io::Error) -> Failure {
    move |error| match error.kind() {
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
            Failure::NoSpace(needed)
        }
        _ => Failure::Disk(format!("{}: {error}", path.display())),
    }
}

/// A SHA-256 in lower case, which is also a safe file name.
fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn pin() -> Option<Pin> {
    let text = match super::runtime::replacement(PIN_VARIABLE) {
        Some(path) => std::fs::read_to_string(&path)
            .inspect_err(|e| log::error!("[mac_wine] {PIN_VARIABLE}: {e}"))
            .ok()?,
        None => BUILT_IN_PIN.to_string(),
    };
    let pin: Option<Pin> = serde_json::from_str(&text)
        .inspect_err(|e| log::error!("[mac_wine] invalid pin: {e}"))
        .ok()?;
    pin.filter(|pin| is_hash(&pin.sha256))
}

/// The runtimes of one data folder.
#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    pub fn new(user_data: &Path) -> Store {
        Store {
            folder: data_folder(user_data),
        }
    }

    fn runtimes(&self) -> PathBuf {
        self.folder.join("runtimes")
    }

    fn marker(&self, sha256: &str) -> Option<Marker> {
        let folder = self.runtimes().join(sha256);
        let marker: Marker =
            serde_json::from_slice(&std::fs::read(folder.join(MARKER_FILE)).ok()?).ok()?;
        (marker.sha256 == sha256 && is_runtime(&folder)).then_some(marker)
    }

    fn refused(&self) -> Vec<String> {
        std::fs::read(self.folder.join(REFUSED_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn set_refused(&self, sha256: &str, refuse: bool) {
        let mut refused = self.refused();
        refused.retain(|other| other != sha256);
        if refuse {
            refused.push(sha256.to_string());
        }
        let written = serde_json::to_vec(&refused)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(self.folder.join(REFUSED_FILE), bytes));
        if let Err(error) = written {
            log::warn!("[mac_wine] {REFUSED_FILE}: {error}");
        }
    }

    /// What is installed and may be used: the pinned one, then the newest.
    fn usable(&self, pin: &Pin) -> Vec<Marker> {
        let refused = self.refused();
        let mut found: Vec<Marker> = std::fs::read_dir(self.runtimes())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| self.marker(entry.file_name().to_str()?))
            .filter(|marker| !refused.contains(&marker.sha256))
            .collect();
        found.sort_by_key(|m| (m.sha256 != pin.sha256, std::cmp::Reverse(m.installed_at)));
        found
    }

    fn has(&self, pin: &Pin) -> bool {
        self.marker(&pin.sha256).is_some()
    }

    /// The runtime a game starts with.
    pub(super) fn runtime(&self, pin: &Pin) -> Option<Runtime> {
        self.usable(pin)
            .iter()
            .find_map(|marker| Runtime::managed(&self.runtimes().join(&marker.sha256)))
    }

    /// The runtime to go back to when `runtime` fails.
    fn fallback(&self, pin: &Pin, runtime: &Runtime) -> Option<Runtime> {
        self.usable(pin)
            .iter()
            .filter_map(|marker| Runtime::managed(&self.runtimes().join(&marker.sha256)))
            .find(|other| other.root != runtime.root)
    }

    fn refuse(&self, runtime: &Runtime) {
        if let Some(sha256) = runtime.root.file_name().and_then(|n| n.to_str()) {
            log::error!("[mac_wine] going back from runtime {sha256}");
            self.set_refused(sha256, true);
        }
    }

    /// Deletes what no game needs: every runtime but the pinned one and the
    /// newest other one that works, and what an interrupted run left. A
    /// runtime with a running program stays until the next time.
    pub fn remove_unused(&self, pin: &Pin, running: &[PathBuf]) -> usize {
        let keep: Vec<String> = self
            .usable(pin)
            .into_iter()
            .map(|marker| marker.sha256)
            .take(2)
            .collect();
        let mut removed = 0;
        for entry in std::fs::read_dir(self.runtimes())
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let folder = entry.path();
            // a program names its file by the real path
            let real = folder.canonicalize().unwrap_or_else(|_| folder.clone());
            if keep.contains(&name) || running.iter().any(|program| program.starts_with(&real)) {
                continue;
            }
            let trash = if name.starts_with(TRASH_PREFIX) {
                folder
            } else {
                // gone at once for whoever looks for a runtime now
                let trash = self
                    .runtimes()
                    .join(format!("{TRASH_PREFIX}{}", uuid::Uuid::new_v4()));
                if std::fs::rename(&folder, &trash).is_err() {
                    continue;
                }
                trash
            };
            match std::fs::remove_dir_all(&trash) {
                Ok(()) => removed += 1,
                Err(error) => log::warn!("[mac_wine] {}: {error}", trash.display()),
            }
        }
        removed
    }

    fn downloads(&self) -> PathBuf {
        self.folder.join("downloads")
    }

    /// Downloads and installs the pinned runtime. `progress` gets each step
    /// with the bytes done and in total.
    pub fn install(
        &self,
        client: &Client,
        pin: &Pin,
        key: Option<&[u8]>,
        progress: &dyn Fn(Step, u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), Failure> {
        let manifest = fetch_manifest(client, pin, key)?;
        if let Some(system) = hydra_update::bundle::system_version()
            && !hydra_update::bundle::runs_on(&manifest.minimum_macos, &system)
        {
            return Err(Failure::NeedsMacos(manifest.minimum_macos));
        }
        for folder in [self.downloads(), self.runtimes()] {
            std::fs::create_dir_all(&folder).map_err(disk(&folder, 0))?;
        }
        let part = self.downloads().join(format!("{}.part", pin.sha256));
        self.keep_only(&part);
        let have = std::fs::metadata(&part).map_or(0, |m| m.len());
        let needed = manifest.archive.size.saturating_sub(have)
            + manifest.archive.installed_size
            + SPARE_SPACE;
        if free_space(&self.folder).is_some_and(|free| free < needed) {
            return Err(Failure::NoSpace(needed));
        }
        let url = archive_url(pin, &manifest);
        download(
            client,
            &url,
            &part,
            &manifest.archive,
            needed,
            &|done| progress(Step::Download, done, manifest.archive.size),
            cancel,
        )?;
        self.unpack(&part, pin, &manifest, needed, progress, cancel)?;
        if let Err(error) = std::fs::remove_file(&part) {
            log::warn!("[mac_wine] {}: {error}", part.display());
        }
        Ok(())
    }

    /// Another version's unfinished download is of no use any more.
    fn keep_only(&self, part: &Path) {
        for entry in std::fs::read_dir(self.downloads())
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.path() != part {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    fn unpack(
        &self,
        archive: &Path,
        pin: &Pin,
        manifest: &Manifest,
        needed: u64,
        progress: &dyn Fn(Step, u64, u64),
        cancel: &AtomicBool,
    ) -> Result<(), Failure> {
        let partial = self
            .runtimes()
            .join(format!("{PARTIAL_PREFIX}{}", uuid::Uuid::new_v4()));
        let result = (|| {
            std::fs::create_dir(&partial).map_err(disk(&partial, needed))?;
            extract(archive, &partial, manifest, needed, progress, cancel)?;
            if !is_runtime(&partial) {
                return Err(Failure::Damaged("the archive holds no runtime".into()));
            }
            hydra_update::bundle::verify_code(
                &partial.join("lib/wine/aarch64-unix/wine.app"),
                manifest.team.as_deref(),
            )
            .map_err(Failure::Damaged)?;
            starts(&partial).map_err(Failure::DoesNotStart)?;
            let marker = Marker {
                version: manifest.version.clone(),
                sha256: pin.sha256.clone(),
                installed_at: now_ms(),
            };
            let bytes = serde_json::to_vec(&marker).map_err(|e| Failure::Disk(e.to_string()))?;
            std::fs::write(partial.join(MARKER_FILE), bytes).map_err(disk(&partial, needed))?;
            let folder = self.runtimes().join(&pin.sha256);
            if folder.exists() {
                // damaged, or it wouldn't be installed again
                let trash = self
                    .runtimes()
                    .join(format!("{TRASH_PREFIX}{}", uuid::Uuid::new_v4()));
                std::fs::rename(&folder, &trash).map_err(disk(&folder, needed))?;
                let _ = std::fs::remove_dir_all(&trash);
            }
            std::fs::rename(&partial, &folder).map_err(disk(&folder, needed))?;
            self.set_refused(&pin.sha256, false);
            log::info!("[mac_wine] installed runtime {}", manifest.version);
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&partial);
        }
        if matches!(result, Err(Failure::DoesNotStart(_))) {
            self.set_refused(&pin.sha256, true);
        }
        result
    }
}

fn free_space(folder: &Path) -> Option<u64> {
    fs2::available_space(folder).ok()
}

/// The archive lies beside its manifest.
fn archive_url(pin: &Pin, manifest: &Manifest) -> String {
    let folder = pin
        .manifest
        .rsplit_once('/')
        .map_or("", |(folder, _)| folder);
    hydra_update::manifest::resolve(folder, &manifest.archive.file)
}

fn fetch_manifest(client: &Client, pin: &Pin, key: Option<&[u8]>) -> Result<Manifest, Failure> {
    let get = |url: &str| hydra_update::download::fetch(client, url).map_err(Failure::Network);
    let bytes = get(&pin.manifest)?;
    match key {
        Some(key) => {
            let signature = get(&format!("{}.sig", pin.manifest))?;
            let signature = String::from_utf8_lossy(&signature).into_owned();
            hydra_update::verify::check_signature(&bytes, &signature, key)
                .map_err(Failure::Damaged)?;
        }
        None => log::warn!(
            "[mac_wine] no public key in this build, only the pinned hash protects the runtime"
        ),
    }
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|e| Failure::Damaged(format!("invalid manifest: {e}")))?;
    if manifest.schema != SCHEMA || manifest.name != NAME {
        return Err(Failure::Damaged("not a manifest this Hydra reads".into()));
    }
    if manifest.archive.sha256 != pin.sha256 || manifest.version != pin.version {
        return Err(Failure::Damaged(format!(
            "the server has runtime {}, this Hydra was made for {}",
            manifest.version, pin.version
        )));
    }
    Ok(manifest)
}

/// Brings `part` to the archive's full size, from where it is, and checks
/// its hash. A part that turns out wrong is deleted.
fn download(
    client: &Client,
    url: &str,
    part: &Path,
    archive: &Archive,
    needed: u64,
    progress: &dyn Fn(u64),
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let failed = disk(part, needed);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(part)
        .map_err(&failed)?;
    let mut hasher = Sha256::new();
    let mut done = 0;
    let mut buffer = vec![0_u8; 1 << 16];
    loop {
        let read = file.read(&mut buffer).map_err(&failed)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        done += read as u64;
    }
    if done > archive.size {
        file.set_len(0).map_err(&failed)?;
        (hasher, done) = (Sha256::new(), 0);
    }
    if done > 0 {
        log::info!(
            "[mac_wine] going on with the runtime download at {done} of {}",
            archive.size
        );
    }
    let mut failures = 0;
    while done < archive.size {
        progress(done);
        let before = done;
        let error = match request(client, url, done) {
            Ok((mut response, from_start)) => {
                if from_start && done > 0 {
                    file.set_len(0).map_err(&failed)?;
                    (hasher, done) = (Sha256::new(), 0);
                }
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Failure::Cancelled);
                    }
                    let read = match response.read(&mut buffer) {
                        Ok(0) => break "the connection closed early".to_string(),
                        Ok(read) => read,
                        Err(error) => break error.to_string(),
                    };
                    if done + read as u64 > archive.size {
                        drop(file);
                        let _ = std::fs::remove_file(part);
                        return Err(Failure::Damaged("the archive is too large".into()));
                    }
                    file.write_all(&buffer[..read]).map_err(&failed)?;
                    hasher.update(&buffer[..read]);
                    done += read as u64;
                    progress(done);
                    if done == archive.size {
                        break String::new();
                    }
                }
            }
            Err(Failure::Network(error)) => error,
            Err(other) => return Err(other),
        };
        if done >= archive.size {
            break;
        }
        failures = if done > before { 1 } else { failures + 1 };
        log::warn!("[mac_wine] runtime download at {done}: {error}");
        if failures >= ATTEMPTS {
            return Err(Failure::Network(error));
        }
        // 1, 2, 4, 8 seconds, without missing a cancel
        for _ in 0..(10 << (failures - 1)) {
            if cancel.load(Ordering::Relaxed) {
                return Err(Failure::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    file.sync_all().map_err(&failed)?;
    let actual = hex(&hasher.finalize());
    if actual != archive.sha256 {
        drop(file);
        let _ = std::fs::remove_file(part);
        return Err(Failure::Damaged(format!(
            "the archive has SHA-256 {actual}, expected {}",
            archive.sha256
        )));
    }
    Ok(())
}

/// The archive from `offset`; true when the server sends all of it instead.
fn request(client: &Client, url: &str, offset: u64) -> Result<(Response, bool), Failure> {
    let mut request = client.get(url).header("Accept-Encoding", "identity");
    if offset > 0 {
        request = request.header("Range", format!("bytes={offset}-"));
    }
    let response = request
        .send()
        .map_err(|e| Failure::Network(e.to_string()))?;
    let status = response.status();
    if status == StatusCode::PARTIAL_CONTENT {
        let range = response
            .headers()
            .get("Content-Range")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        if range.starts_with(&format!("bytes {offset}-")) {
            return Ok((response, false));
        }
        return Err(Failure::Network(format!("{url}: unexpected range {range}")));
    }
    if status.is_success() {
        return Ok((response, true));
    }
    Err(Failure::Network(format!("{url}: HTTP {}", status.as_u16())))
}

/// Counts what is read, and ends the reading on a cancel.
struct Watched<'a, R> {
    inner: R,
    done: u64,
    progress: &'a dyn Fn(u64),
    cancel: &'a AtomicBool,
}

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let read = self.inner.read(buffer)?;
        self.done += read as u64;
        (self.progress)(self.done);
        Ok(read)
    }
}

fn extract(
    archive: &Path,
    folder: &Path,
    manifest: &Manifest,
    needed: u64,
    progress: &dyn Fn(Step, u64, u64),
    cancel: &AtomicBool,
) -> Result<(), Failure> {
    let failed = disk(folder, needed);
    let watched = Watched {
        inner: std::fs::File::open(archive).map_err(&failed)?,
        done: 0,
        progress: &|done| progress(Step::Unpack, done, manifest.archive.size),
        cancel,
    };
    let decoder = zstd::Decoder::new(watched).map_err(&failed)?;
    let mut tar = tar::Archive::new(decoder);
    // Wine updates a prefix when the time of its wine.inf changes
    tar.set_preserve_mtime(true);
    tar.set_preserve_permissions(true);
    tar.unpack(folder).map_err(|error| {
        if cancel.load(Ordering::Relaxed) {
            return Failure::Cancelled;
        }
        // tar wraps the error of the write in its own
        let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&error);
        while let Some(cause) = source {
            if let Some(io) = cause.downcast_ref::<std::io::Error>()
                && io.kind() == std::io::ErrorKind::StorageFull
            {
                return Failure::NoSpace(needed);
            }
            source = cause.source();
        }
        failed(error)
    })
}

/// Wine runs at all: macOS accepts its signature and this Mac its build.
fn starts(root: &Path) -> Result<(), String> {
    if hydra_core::test_mode::block("Wine's first start (mac_wine)") {
        return Ok(());
    }
    let mut command = hydra_core::process::command(root.join("bin/wine"));
    crate::restore_startup_environment(&mut command);
    let mut child = command
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + FIRST_START_TIMEOUT;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(status.to_string()),
            None if std::time::Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out".into());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// The one download of this process; whoever needs the runtime joins it.
struct Job {
    working: Mutex<Working>,
    changed: Condvar,
    cancel: AtomicBool,
}

struct Working {
    step: Step,
    percent: u8,
    result: Option<Result<(), Failure>>,
}

static JOB: Mutex<Option<Arc<Job>>> = Mutex::new(None);
static LAST_FAILURE: Mutex<Option<Failure>> = Mutex::new(None);
type Listener = Box<dyn Fn() + Send + Sync>;
static LISTENER: std::sync::OnceLock<Listener> = std::sync::OnceLock::new();

fn guard<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Called, on any thread, whenever `state` changed.
pub fn on_change(listener: impl Fn() + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(listener));
}

fn changed() {
    if let Some(listener) = LISTENER.get() {
        listener();
    }
}

fn store() -> Option<Store> {
    Some(Store::new(&hydra_db::paths::native_user_data()?))
}

/// Where the managed runtime stands.
pub fn state() -> State {
    let (Some(pin), Some(store)) = (pin(), store()) else {
        return State::Unavailable;
    };
    if let Some(job) = guard(&JOB).as_ref() {
        let working = guard(&job.working);
        return State::Working {
            step: working.step,
            percent: working.percent,
        };
    }
    if let Some(failure) = guard(&LAST_FAILURE).clone() {
        return State::Failed(failure);
    }
    match store.usable(&pin).first() {
        Some(marker) => State::Installed {
            version: marker.version.clone(),
        },
        None => State::Missing,
    }
}

/// The runtime to go back to when a downloaded one fails.
pub(super) fn previous(runtime: &Runtime) -> Option<Runtime> {
    if runtime.source != super::runtime::Source::Managed {
        return None;
    }
    store()?.fallback(&pin()?, runtime)
}

/// `runtime` failed where the one before it worked.
pub(super) fn refuse(runtime: &Runtime) {
    if let Some(store) = store() {
        store.refuse(runtime);
        changed();
    }
}

/// Whether the pinned runtime is still to come.
pub(super) fn is_missing() -> bool {
    match (pin(), store()) {
        (Some(pin), Some(store)) => !store.has(&pin) && !store.refused().contains(&pin.sha256),
        _ => false,
    }
}

impl Job {
    fn report(&self, step: Step, done: u64, total: u64) {
        let percent = (done.min(total) * 100 / total.max(1)) as u8;
        {
            let mut working = guard(&self.working);
            if (working.step, working.percent) == (step, percent) {
                return;
            }
            (working.step, working.percent) = (step, percent);
        }
        self.changed.notify_all();
        changed();
    }
}

/// Starts the download, or finds the one that runs.
fn start() -> Option<Arc<Job>> {
    let (pin, store) = (pin()?, store()?);
    let mut current = guard(&JOB);
    if let Some(job) = current.as_ref() {
        return Some(job.clone());
    }
    let job = Arc::new(Job {
        working: Mutex::new(Working {
            step: Step::Download,
            percent: 0,
            result: None,
        }),
        changed: Condvar::new(),
        cancel: AtomicBool::new(false),
    });
    *current = Some(job.clone());
    drop(current);
    *guard(&LAST_FAILURE) = None;
    changed();
    let worker = job.clone();
    std::thread::spawn(move || {
        let run = std::panic::AssertUnwindSafe(|| {
            let config = hydra_update::Config::from_env().map_err(Failure::Damaged)?;
            store.install(
                &hydra_update::client(),
                &pin,
                config.public_key.as_deref(),
                &|step, done, total| worker.report(step, done, total),
                &worker.cancel,
            )
        });
        let result = std::panic::catch_unwind(run)
            .unwrap_or_else(|_| Err(Failure::Disk("the installation panicked".into())));
        match &result {
            Ok(()) => {
                let removed = store.remove_unused(&pin, &running_programs());
                log::info!("[mac_wine] removed {removed} unused runtimes");
            }
            Err(Failure::Cancelled) => log::info!("[mac_wine] the runtime download was cancelled"),
            Err(failure) => {
                // errors reach the crash reports: only what we can fix
                let level = match failure {
                    Failure::Network(_) | Failure::NoSpace(_) | Failure::NeedsMacos(_) => {
                        log::Level::Warn
                    }
                    _ => log::Level::Error,
                };
                log::log!(level, "[mac_wine] runtime {}: {failure}", pin.version);
                *guard(&LAST_FAILURE) = Some(failure.clone());
            }
        }
        *guard(&JOB) = None;
        guard(&worker.working).result = Some(result);
        worker.changed.notify_all();
        changed();
    });
    Some(job)
}

/// A test run downloads only from a feed on this machine.
fn blocked() -> bool {
    !pin().is_some_and(|pin| pin.manifest.starts_with("http://127.0.0.1:"))
        && hydra_core::test_mode::block("Wine download (mac_wine)")
}

/// Downloads the pinned runtime, or waits for the download that runs, with
/// its progress. Blocks; call it from a worker.
pub fn download_and_wait(on_progress: impl Fn(Step, u8)) -> Result<(), Failure> {
    if blocked() {
        return Err(Failure::Cancelled);
    }
    let Some(job) = start() else {
        return Err(Failure::Network("nothing is published".into()));
    };
    let mut shown = None;
    let mut working = guard(&job.working);
    loop {
        if let Some(result) = &working.result {
            return result.clone();
        }
        let now = (working.step, working.percent);
        if shown != Some(now) {
            shown = Some(now);
            drop(working);
            on_progress(now.0, now.1);
            working = guard(&job.working);
            continue;
        }
        working = job.changed.wait(working).unwrap_or_else(|e| e.into_inner());
    }
}

/// Starts the download without waiting for it. A runtime that was refused
/// gets another chance: the user asked.
pub fn download_now() {
    if blocked() {
        return;
    }
    start();
}

pub fn cancel() {
    if let Some(job) = guard(&JOB).as_ref() {
        job.cancel.store(true, Ordering::Relaxed);
    }
}

fn running_programs() -> Vec<PathBuf> {
    crate::processes::list()
        .into_iter()
        .filter_map(|process| process.exe.map(PathBuf::from))
        .collect()
}

/// Once per start of Hydra: removes unused runtimes, and brings the pinned
/// one when an older one is installed. Whoever never played a Windows game
/// downloads nothing.
pub fn maintain() {
    if hydra_core::test_mode::block("Wine upkeep (mac_wine)") {
        return;
    }
    let (Some(pin), Some(store)) = (pin(), store()) else {
        return;
    };
    if guard(&JOB).is_some() {
        return;
    }
    store.remove_unused(&pin, &running_programs());
    if is_missing() && !store.usable(&pin).is_empty() {
        start();
    }
}

#[cfg(test)]
#[path = "managed_tests.rs"]
mod tests;
