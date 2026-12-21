//! A PS4 port's trophies while it runs. The port's trophy file (`trophies` in
//! recompilation-meta.json, `{titleId}` from the chosen game folder) is read
//! on the shared trophy file watcher; the catalogue keeps only the trophies
//! it knows, and for Shadow of the Colossus Hydra grants the platinum the
//! port never unlocks. Port unlocks never take a souvenir.
//!
//! A reset while the port is open leaves its files alone (the port may hold
//! them and keeps its trophies in memory): the watcher ignores what they
//! have, and takes those trophies out once the port closes. When Hydra
//! quits first, that clean-up is saved beside the port
//! (`.hydra-trophy-reset.json`) and runs before the next launch; if it
//! fails it stays saved, the next session ignores those trophies and tries
//! again when the port closes.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hydra_core::achievement_store::{self, StoredUnlock};
use hydra_core::api::HydraApi;
use hydra_db::Db;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::recompilation::{self, Ref};
use crate::recompilation_trophies::{self as trophies, Source};
use crate::trophy_file_watcher::{self, Reader, TrophyFileWatcher};

const TITLE_ID_TOKEN: &str = "{titleId}";
const PENDING_RESET_FILE: &str = ".hydra-trophy-reset.json";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// None when the file can't be read.
fn read_text(file: &Path) -> Option<String> {
    fs::read(file)
        .ok()
        .map(|data| String::from_utf8_lossy(&data).into_owned())
}

/// A file's identity: the inode, on Windows the NTFS file index.
#[cfg(unix)]
fn file_identity(file: &fs::File) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    file.metadata().ok().map(|m| m.ino())
}

#[cfg(windows)]
fn file_identity(file: &fs::File) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is the open file's, `info` a valid out pointer.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    (ok != 0).then_some(((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64)
}

fn path_identity(file: &Path) -> Option<(u64, u64)> {
    let handle = fs::File::open(file).ok()?;
    let size = handle.metadata().ok()?.len();
    Some((file_identity(&handle)?, size))
}

/// Where the SotC log stood at a reset made while the port ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogResetMark {
    pub ino: u64,
    pub offset: u64,
}

/// The trophy lines written before the reset taken out of the log. A log the
/// port rotated since (another file) is left alone.
fn strip_log_before_mark(file: &Path, mark: LogResetMark) -> std::io::Result<()> {
    let Some((ino, size)) = path_identity(file) else {
        return Ok(());
    };
    if ino != mark.ino || size < mark.offset {
        return Ok(());
    }
    let data = fs::read(file)?;
    let offset = (mark.offset as usize).min(data.len());
    let head = String::from_utf8_lossy(&data[..offset]).into_owned();
    let stripped = trophies::strip_log_lines(&head);
    if stripped != head {
        let mut out = stripped.into_bytes();
        out.extend_from_slice(&data[offset..]);
        fs::write(file, out)?;
    }
    Ok(())
}

/// The trophy ids the log had before the reset mark.
fn log_trophy_ids_before_mark(file: &Path, mark: Option<LogResetMark>) -> Vec<String> {
    let (Some(mark), Ok(data)) = (mark, fs::read(file)) else {
        return Vec::new();
    };
    let offset = (mark.offset as usize).min(data.len());
    trophies::parse_log_lines(&String::from_utf8_lossy(&data[..offset]))
        .into_iter()
        .map(|id| id.to_string())
        .collect()
}

/// Reads on from where the log stood (the port may still write to it, so
/// Hydra never rewrites it while it runs); the rotated copies are read once,
/// first.
#[derive(Default)]
struct LogReader {
    history: Vec<PathBuf>,
    /// trophy id -> when this session first saw it
    seen: Vec<(String, i64)>,
    identity: Option<u64>,
    offset: u64,
    has_read_history: bool,
    /// Where the log was at a reset; its trophy lines up to there are taken
    /// out once the port closes, or the next session would read them back
    /// from the rotated log.
    reset_mark: Option<LogResetMark>,
}

impl LogReader {
    fn remember(&mut self, contents: &str) {
        let now = now_ms();
        for id in trophies::parse_log_lines(contents) {
            let id = id.to_string();
            if !self.seen.iter().any(|(known, _)| *known == id) {
                self.seen.push((id, now));
            }
        }
    }

    fn forget(&mut self, file: Option<&Path>) {
        self.seen.clear();
        self.has_read_history = true;
        if let Some((ino, size)) = file.and_then(path_identity) {
            self.identity = Some(ino);
            self.offset = size;
            self.reset_mark = Some(LogResetMark { ino, offset: size });
        }
    }

    fn read(&mut self, file: &Path) -> Option<Vec<StoredUnlock>> {
        if !self.has_read_history {
            self.has_read_history = true;
            for rotated in self.history.clone() {
                if let Some(contents) = read_text(&rotated) {
                    self.remember(&contents);
                }
            }
        }
        let mut handle = fs::File::open(file).ok()?;
        let size = handle.metadata().ok()?.len();
        let identity = file_identity(&handle);
        if identity != self.identity || size < self.offset {
            self.identity = identity;
            self.offset = 0;
        }
        let from = self.offset;
        if size > from {
            let mut buffer = Vec::new();
            handle.seek(SeekFrom::Start(from)).ok()?;
            (&mut handle)
                .take(size - from)
                .read_to_end(&mut buffer)
                .ok()?;
            let end = buffer
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |at| at + 1);
            self.remember(&String::from_utf8_lossy(&buffer[..end]));
            self.offset = from + end as u64;
        }
        Some(
            self.seen
                .iter()
                .map(|(name, time)| StoredUnlock::new(name.clone(), *time))
                .collect(),
        )
    }
}

/// One per source kind.
enum KindReader {
    Bitmask,
    EarnedJson,
    IdTimeLines,
    Jsonl,
    Log(LogReader),
}

impl KindReader {
    fn new(source: &Source, files: &TrophyFiles) -> Self {
        match source.kind.as_str() {
            "bitmask" => KindReader::Bitmask,
            "earned-json" => KindReader::EarnedJson,
            "id-time-lines" => KindReader::IdTimeLines,
            "jsonl" => KindReader::Jsonl,
            _ => KindReader::Log(LogReader {
                history: files.history.clone(),
                ..Default::default()
            }),
        }
    }

    fn read(&mut self, file: &Path) -> Option<Vec<StoredUnlock>> {
        match self {
            KindReader::Bitmask => fs::read(file)
                .ok()
                .map(|data| trophies::parse_bitmask(&data, now_ms())),
            KindReader::EarnedJson => read_text(file).map(|c| trophies::parse_earned_json(&c)),
            KindReader::IdTimeLines => read_text(file).map(|c| trophies::parse_id_time_lines(&c)),
            KindReader::Jsonl => read_text(file).map(|c| trophies::parse_json_lines(&c)),
            KindReader::Log(log) => log.read(file),
        }
    }

    fn forget(&mut self, file: Option<&Path>) {
        if let KindReader::Log(log) = self {
            log.forget(file);
        }
    }

    fn reset_mark(&self) -> Option<LogResetMark> {
        match self {
            KindReader::Log(log) => log.reset_mark,
            _ => None,
        }
    }
}

/// Where a port keeps its trophies on this machine.
#[derive(Clone, Debug)]
pub struct TrophyFiles {
    pub source: Source,
    pub file: PathBuf,
    pub history: Vec<PathBuf>,
    pub reset_files: Vec<PathBuf>,
}

/// The handles the paths are resolved with.
#[derive(Clone)]
pub struct Context {
    pub db: Arc<Db>,
    pub downloads: PathBuf,
}

/// None without a source for this system, or while a `{titleId}` path has no
/// chosen game.
pub fn resolve_files(
    ctx: &Context,
    r: &Ref,
    title_id_override: Option<&str>,
) -> Option<TrophyFiles> {
    let base = recompilation::base_directory(&recompilation::install_directory(
        &ctx.db,
        &r.slug,
        &ctx.downloads,
    ));
    let source = trophies::source(&r.slug)?;
    let template = source.path_template_for(&r.slug)?.to_string();
    let title_id = if template.contains(TITLE_ID_TOKEN) {
        Some(match title_id_override {
            Some(id) => id.to_string(),
            None => recompilation::chosen_title_id(&ctx.db, r, &ctx.downloads)?,
        })
    } else {
        None
    };
    let resolve = |value: &str| {
        let value = match &title_id {
            Some(id) => value.replace(TITLE_ID_TOKEN, id),
            None => value.to_string(),
        };
        recompilation::resolve_path(&value, &base, "")
    };
    Some(TrophyFiles {
        file: resolve(&template),
        history: source.history.iter().map(|h| resolve(h)).collect(),
        reset_files: source
            .reset_files
            .get(crate::recompilation_proton::port_platform(&r.slug).key())
            .into_iter()
            .flatten()
            .map(|f| resolve(f))
            .collect(),
        source,
    })
}

/// A `{titleId}` port's files for each of its games (every region).
pub fn resolve_all_files(ctx: &Context, r: &Ref) -> Vec<TrophyFiles> {
    let _ = recompilation::install_directory(&ctx.db, &r.slug, &ctx.downloads);
    let per_title = trophies::source(&r.slug)
        .and_then(|s| {
            s.path_template_for(&r.slug)
                .map(|t| t.contains(TITLE_ID_TOKEN))
        })
        .unwrap_or(false);
    let title_ids = if per_title {
        recompilation::rom_meta(&r.slug)
            .map(|m| m.title_ids)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if title_ids.is_empty() {
        return resolve_files(ctx, r, None).into_iter().collect();
    }
    title_ids
        .iter()
        .filter_map(|id| resolve_files(ctx, r, Some(id)))
        .collect()
}

/// Written only when the change changed something.
fn rewrite_text(file: &Path, change: impl FnOnce(&str) -> String) -> std::io::Result<()> {
    let Some(contents) = read_text(file) else {
        return Ok(());
    };
    let changed = change(&contents);
    if changed != contents {
        fs::write(file, changed)?;
    }
    Ok(())
}

/// The trophies of a reset taken out of the port's files once it closed,
/// keeping the ones earned after it (the log kind is its reader's).
fn remove_reset_trophies(files: &TrophyFiles, ids: &[String]) -> std::io::Result<()> {
    match files.source.kind.as_str() {
        "bitmask" => {
            if let Ok(data) = fs::read(&files.file) {
                fs::write(&files.file, trophies::remove_from_bitmask(&data, ids))?;
            }
        }
        "id-time-lines" => {
            rewrite_text(&files.file, |c| trophies::remove_from_id_time_lines(c, ids))?
        }
        "jsonl" => rewrite_text(&files.file, |c| trophies::remove_from_json_lines(c, ids))?,
        "earned-json" => {
            for file in [files.file.clone(), backup_of(&files.file)] {
                rewrite_text(&file, |c| trophies::remove_from_earned_json(c, ids))?;
            }
        }
        _ => {}
    }
    for file in &files.reset_files {
        rewrite_text(file, |c| trophies::remove_from_id_lines(c, ids))?;
    }
    Ok(())
}

/// `<file>.bak`
pub(crate) fn backup_of(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(".bak");
    PathBuf::from(name)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PendingReset {
    #[serde(default)]
    ids: Vec<String>,
    #[serde(default)]
    log: Option<LogResetMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
}

fn pending_reset_path(ctx: &Context, slug: &str) -> PathBuf {
    recompilation::install_directory(&ctx.db, slug, &ctx.downloads).join(PENDING_RESET_FILE)
}

/// Added to a reset saved before.
fn save_pending_reset(ctx: &Context, slug: &str, pending: PendingReset) -> Result<(), String> {
    let file = pending_reset_path(ctx, slug);
    let previous: Option<PendingReset> = match read_text(&file) {
        Some(saved) => Some(serde_json::from_str(&saved).map_err(|e| e.to_string())?),
        None => None,
    };
    let mut ids = previous.as_ref().map(|p| p.ids.clone()).unwrap_or_default();
    for id in pending.ids {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let merged = PendingReset {
        ids,
        log: pending.log.or(previous.as_ref().and_then(|p| p.log)),
        file: pending.file.or(previous.and_then(|p| p.file)),
    };
    fs::write(file, serde_json::to_string(&merged).unwrap_or_default()).map_err(|e| e.to_string())
}

/// A reset of the closed port cleared everything.
pub fn clear_pending_reset(ctx: &Context, slug: &str) {
    let _ = fs::remove_file(pending_reset_path(ctx, slug));
}

/// An unreadable one is dropped.
fn read_pending_reset(ctx: &Context, slug: &str) -> Option<PendingReset> {
    let contents = read_text(&pending_reset_path(ctx, slug))?;
    match serde_json::from_str(&contents) {
        Ok(pending) => Some(pending),
        Err(_) => {
            clear_pending_reset(ctx, slug);
            None
        }
    }
}

/// Runs a clean-up saved when Hydra quit with the port open. When it fails (a
/// file still locked), it stays saved.
pub fn apply_pending_reset(ctx: &Context, r: &Ref) -> Result<(), String> {
    let Some(pending) = read_pending_reset(ctx, &r.slug) else {
        return Ok(());
    };
    let files = resolve_files(ctx, r, None).map(|mut files| {
        if let Some(file) = &pending.file {
            files.file = PathBuf::from(file);
        }
        files
    });
    if let Some(files) = files {
        remove_reset_trophies(&files, &pending.ids).map_err(|e| e.to_string())?;
        if let Some(mark) = pending.log {
            strip_log_before_mark(&files.file, mark).map_err(|e| e.to_string())?;
        }
    }
    clear_pending_reset(ctx, &r.slug);
    Ok(())
}

/// The watcher's reader: the files are resolved on the first read that can.
struct PortReader {
    ctx: Context,
    r: Ref,
    source: Source,
    files: Option<TrophyFiles>,
    reader: Option<KindReader>,
}

impl PortReader {
    fn reader(&mut self) -> Option<&mut KindReader> {
        let files = self.files.as_ref()?;
        if self.reader.is_none() {
            self.reader = Some(KindReader::new(&self.source, files));
        }
        self.reader.as_mut()
    }
}

impl Reader for PortReader {
    fn resolve_file(&mut self) -> Option<PathBuf> {
        if self.files.is_none() {
            self.files = resolve_files(&self.ctx, &self.r, None);
        }
        self.files.as_ref().map(|f| f.file.clone())
    }

    fn read_unlocks(&mut self, file: &Path) -> Option<Vec<StoredUnlock>> {
        self.reader()?.read(file)
    }

    fn complete_unlocks(
        &mut self,
        unlocks: Vec<StoredUnlock>,
        catalogue: &[String],
        game: &Value,
    ) -> Vec<StoredUnlock> {
        let known = trophies::keep_catalogue_trophies(unlocks, catalogue);
        if !self.source.grant_platinum {
            return known;
        }
        let text = |key: &str| game.get(key).and_then(Value::as_str).unwrap_or_default();
        let already = achievement_store::memory().unlocked(text("shop"), text("objectId"));
        trophies::with_hydra_platinum(known, catalogue, &already)
    }

    fn on_forget(&mut self, file: Option<&Path>) {
        if let Some(reader) = self.reader() {
            reader.forget(file);
        }
    }
}

pub struct Watcher {
    ctx: Context,
    r: Ref,
    watcher: TrophyFileWatcher<PortReader>,
    /// The trophies reset while the port ran (or saved from before).
    reset_ids: Mutex<Vec<String>>,
}

/// None for a port without a trophy source on this system.
pub fn start(ctx: Context, api: Arc<HydraApi>, r: &Ref, game_key: &str) -> Option<Arc<Watcher>> {
    let source = trophies::source(&r.slug)?;
    source.path_template_for(&r.slug)?;
    let watcher = TrophyFileWatcher::start(
        trophy_file_watcher::Options {
            db: ctx.db.clone(),
            api,
            game_key: game_key.to_string(),
            label: r.slug.clone(),
            skip_souvenir_capture: true,
        },
        PortReader {
            ctx: ctx.clone(),
            r: r.clone(),
            source,
            files: None,
            reader: None,
        },
    );
    let watcher = Arc::new(Watcher {
        ctx,
        r: r.clone(),
        watcher,
        reset_ids: Mutex::new(Vec::new()),
    });
    // A clean-up that could not run before this launch: its trophies are
    // not imported, and it is tried again when the port closes.
    if let Some(pending) = read_pending_reset(&watcher.ctx, &r.slug) {
        watcher.add_reset_ids(&pending.ids);
        watcher.watcher.ignore(&pending.ids);
    }
    Some(watcher)
}

impl Watcher {
    fn add_reset_ids(&self, ids: &[String]) {
        let mut reset = self.reset_ids.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            if !reset.contains(id) {
                reset.push(id.clone());
            }
        }
    }

    /// On a reset while the port runs: the ignored trophy names.
    pub fn forget(&self) -> Vec<String> {
        let ids = self.watcher.forget();
        self.add_reset_ids(&ids);
        ids
    }

    /// The last read; then, with the port closed, the reset's trophies taken
    /// out of its files, or, with the port still open (Hydra quits first),
    /// that clean-up saved for the next launch.
    pub fn finish(&self, port_closed: bool) {
        self.watcher.finish();
        let (files, log_mark) = self.watcher.with_reader(|reader| {
            (
                reader.files.clone(),
                reader.reader.as_ref().and_then(KindReader::reset_mark),
            )
        });
        let Some(files) = files else {
            return;
        };
        let reset_ids = self
            .reset_ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if reset_ids.is_empty() && log_mark.is_none() {
            return;
        }
        let result = if port_closed {
            remove_reset_trophies(&files, &reset_ids)
                .and_then(|_| match log_mark {
                    Some(mark) => strip_log_before_mark(&files.file, mark),
                    None => Ok(()),
                })
                .map(|_| clear_pending_reset(&self.ctx, &self.r.slug))
                .map_err(|e| e.to_string())
        } else {
            let mut ids = reset_ids;
            for id in log_trophy_ids_before_mark(&files.file, log_mark) {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            save_pending_reset(
                &self.ctx,
                &self.r.slug,
                PendingReset {
                    ids,
                    log: log_mark,
                    file: Some(files.file.to_string_lossy().into_owned()),
                },
            )
        };
        if let Err(error) = result {
            log::error!(
                target: "achievements",
                "Failed to clean the {} trophies after a reset: {error}",
                self.r.slug
            );
        }
    }
}
