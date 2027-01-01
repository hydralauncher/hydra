mod drive;
mod ffi;
mod store;
mod tuning;
mod validation;

use ffi::{Handle, Params, Result, Resume, Session};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use store::{Record, Store};
use tokio::sync::oneshot;

const CONTROL_POLL_INTERVAL: Duration = Duration::from_millis(25);
const METADATA_CACHE_TTL: Duration = Duration::from_secs(300);
const METADATA_QUEUE_TIMEOUT: Duration = Duration::from_secs(5);
const PRIORITY_APPLY_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_METADATA_JOBS: usize = 2;
const MAX_METADATA_CACHE_ENTRIES: usize = 128;
const MAX_TORRENT_FILES: i32 = 100_000;
const MAX_KNOWN_TORRENTS: usize = 16;
const DEFAULT_FILE_PRIORITY: u8 = 4;
const SAVE_INTERVAL: Duration = Duration::from_secs(60);
/// A torrent is saved soon after its metadata arrived and its files were
/// checked, before someone else changes them.
const STARTING_SAVE_INTERVAL: Duration = Duration::from_secs(1);
/// A paused torrent's last writes finish before it is saved.
const PAUSE_SAVE_DELAY: Duration = Duration::from_secs(5);
const SESSION_SAVE_INTERVAL: Duration = Duration::from_secs(600);
const NETWORK_CHECK_INTERVAL: Duration = Duration::from_secs(10);
const SWARM_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// A torrent with fewer connected and known peers gets the built-in trackers.
const THIN_SWARM: i32 = 50;
/// So does one whose metadata takes longer.
const METADATA_PATIENCE: Duration = Duration::from_secs(9);
/// A download connects only over TCP for this long. libtorrent tries uTP
/// first, which is slower on fast and on distant lines, and waits seconds for
/// the peers that don't answer it. After this it reaches those without TCP.
const TCP_HEAD_START: Duration = Duration::from_secs(10);
/// Files are checked with this many threads on a drive that reads several
/// places at once. A hard disk would lose time moving between them.
const HASHING_THREADS: u32 = 4;
const HASHING_THREADS_ON_HARD_DISKS: u32 = 1;
const CHECKING_FILES_STATE: i32 = 1;
const FINISHED_STATE: i32 = 4;
const SEEDING_STATE: i32 = 5;
const CHECKING_RESUME_DATA_STATE: i32 = 7;

type Reply = oneshot::Sender<Result<Value>>;
struct Request {
    method: String,
    params: Value,
    reply: Reply,
}
enum Command {
    Request(Request),
    Shutdown,
}

fn selection_priorities(indices: &[i64], count: i32) -> Result<Vec<u8>> {
    if indices.iter().any(|i| *i < 0 || *i >= count as i64) {
        return Err("invalid_file_indices".into());
    }
    if indices.is_empty() {
        return Err("empty_selection".into());
    }
    let mut values = vec![0; count as usize];
    for index in indices {
        values[*index as usize] = 1;
    }
    Ok(values)
}
fn selection_is_applied(handle: &Handle, indices: Option<&[i64]>) -> Result<bool> {
    let Some(indices) = indices else {
        return Ok(true);
    };
    if handle.status()?.metadata == 0 {
        return Ok(false);
    }
    let (_, _, count) = handle.info()?;
    match selection_priorities(indices, count) {
        Ok(values) => handle.priorities_match(&values),
        Err(_) => Ok(false),
    }
}
struct Download {
    handle: Rc<Handle>,
    selected_size: Option<i64>,
    save_path: String,
    /// Its drive has no moving parts
    solid_state: bool,
    /// Names its resume data (None for a magnet without a v1 hash)
    hash: Option<String>,
    saved: Saved,
    /// Added again to check its files: it only uploads, and what the store
    /// knows about it stays until the check ends
    verifying: bool,
}
impl Download {
    /// Whether its files are being checked, or will be once it has its metadata.
    fn is_unchecked(&self) -> bool {
        self.handle
            .status()
            .is_ok_and(|s| s.metadata == 0 || is_checking(s.state))
    }
    fn is_mid_verification(&self) -> bool {
        self.verifying && self.is_unchecked()
    }
}
/// The resume data last written for a download.
struct Saved {
    bytes: i64,
    at: Option<SystemTime>,
    next: Instant,
    files: Vec<PathBuf>,
}
impl Saved {
    fn never() -> Self {
        Saved {
            bytes: -1,
            at: None,
            next: Instant::now(),
            files: vec![],
        }
    }
}
fn is_checking(state: i32) -> bool {
    state == CHECKING_FILES_STATE || state == CHECKING_RESUME_DATA_STATE
}
fn is_finished(state: i32) -> bool {
    state == FINISHED_STATE || state == SEEDING_STATE
}
fn is_complete(handle: &Handle) -> bool {
    handle.status().is_ok_and(|s| is_finished(s.state))
}
/// `done`, and so `bytesDownloaded`, counts only the valid pieces: during a
/// check it stalls on missing ones, `reported` does not.
fn progress(state: i32, reported: f64, done: i64, size: i64) -> f64 {
    if state == CHECKING_FILES_STATE || size <= 0 {
        reported
    } else {
        (done as f64 / size as f64).clamp(0.0, 1.0)
    }
}
enum JobKind {
    Files {
        hash: String,
    },
    Selection {
        game: String,
        indices: Vec<i64>,
        priorities: Option<Vec<u8>>,
        activate: bool,
    },
}
struct Job {
    handle: Rc<Handle>,
    kind: JobKind,
    deadline: Instant,
    reply: Reply,
}
struct Waiting {
    request: Request,
    deadline: Instant,
}
struct Cached {
    value: Value,
    created: Instant,
}
/// How a game's torrent starts.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    Download,
    Seed,
    /// Checks every file against the torrent's hashes and downloads nothing
    Verify,
}
/// A torrent to add.
struct Source<'a> {
    magnet: &'a str,
    path: &'a str,
    /// Only upload, or only look the metadata up
    seed: bool,
    /// Read its files again, and only upload however long that takes. It
    /// never takes over the torrent a metadata lookup holds, which would not
    /// check the files or only go on with a check that was stopped.
    recheck: bool,
    selective: bool,
    trackers: &'a [String],
}
struct Pooled {
    handle: Rc<Handle>,
    delete_partfile: bool,
    save_path: String,
    added: Instant,
    /// None once it has the built-in trackers
    next_swarm_check: Option<Instant>,
}
/// Where the engine listens and what it keeps between runs.
#[derive(Default)]
pub struct Options {
    /// The port to listen on; the session takes another one when this one is refused.
    pub port: u16,
    /// The folder of the DHT's nodes and the torrents' resume data (None:
    /// nothing is kept)
    pub state_dir: Option<PathBuf>,
    /// More `name=value` lines of libtorrent settings (the speed benchmark)
    pub settings: String,
}
struct Engine {
    downloads: BTreeMap<String, Download>,
    /// The metadata and peers of torrents looked up lately, by info hash
    known: HashMap<String, (Instant, Vec<u8>)>,
    store: Option<Store>,
    next_session_save: Instant,
    jobs: Vec<Job>,
    waiting: VecDeque<Waiting>,
    cache: HashMap<String, Cached>,
    pool: Vec<Pooled>,
    active: Option<String>,
    fallback_trackers: Vec<String>,
    port: u16,
    /// The network interface the user chose (null: none)
    interface: Value,
    /// The addresses it listens on
    listening: (String, String),
    next_network_check: Instant,
    dht_started: bool,
    /// When connecting over uTP is allowed again (None: it is)
    utp_from: Option<Instant>,
    limit: i32,
    // Drop last, after every handle. Its destructor can wait for disk/network IO.
    session: Session,
}
impl Engine {
    fn new(options: Options) -> Result<Self> {
        let port = validation::usable_port(options.port);
        let store = options.state_dir.and_then(|dir| {
            Store::open(dir)
                .inspect_err(|e| log::warn!("Torrent state folder: {e}"))
                .ok()
        });
        let listening = validation::binding(&Value::Null, port, &validation::internet_addresses());
        let settings = format!(
            "{}listen_interfaces={}\n{}",
            tuning::SETTINGS,
            listening.0,
            options.settings
        );
        let state = store.as_ref().and_then(Store::session);
        Ok(Self {
            session: Session::new(&settings, state.as_deref())?,
            store,
            known: HashMap::new(),
            next_session_save: Instant::now() + SESSION_SAVE_INTERVAL,
            port,
            interface: Value::Null,
            listening,
            next_network_check: Instant::now() + NETWORK_CHECK_INTERVAL,
            dht_started: false,
            utp_from: None,
            limit: 0,
            active: None,
            downloads: BTreeMap::new(),
            jobs: vec![],
            waiting: VecDeque::new(),
            cache: HashMap::new(),
            pool: vec![],
            fallback_trackers: serde_json::from_str(include_str!("trackers.json"))
                .map_err(|_| "internal_error")?,
        })
    }
    fn run(&mut self, receiver: mpsc::Receiver<Command>) {
        loop {
            match receiver.recv_timeout(CONTROL_POLL_INTERVAL) {
                Ok(Command::Request(request)) => self.dispatch(request),
                Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
            self.poll();
        }
        for job in self.jobs.drain(..) {
            let _ = job.reply.send(Err("torrent_shutdown".into()));
        }
        for waiting in self.waiting.drain(..) {
            let _ = waiting.request.reply.send(Err("torrent_shutdown".into()));
        }
        for command in receiver.try_iter() {
            if let Command::Request(r) = command {
                let _ = r.reply.send(Err("torrent_shutdown".into()));
            }
        }
    }
    /// Writes what the next run needs, then stops the session. Stopping can
    /// take seconds, and the system may not wait that long. The session's last
    /// writes change the files, so the records are written again after it.
    fn close(mut self) {
        let Some(store) = self.store.take() else {
            return;
        };
        let mut records = vec![];
        for (game, download) in &mut self.downloads {
            // only the running download: a new record would hide a change
            // someone else made to the files of the others
            if self.active.as_ref() == Some(game) && !is_complete(&download.handle) {
                download.saved.bytes = -1;
            }
            records.extend(Self::resume_to_save(&store, download));
        }
        for record in &records {
            store.save_resume(record.clone());
        }
        if let Ok(state) = self.session.state() {
            store.save_session(&state);
        }
        drop(self);
        for record in records {
            store.save_resume(record);
        }
    }
    /// Listens where the user chose or, without a choice, on the network that
    /// reaches the internet now: it changes with a VPN, Wi-Fi or a new address.
    fn listen(&mut self) {
        self.next_network_check = Instant::now() + NETWORK_CHECK_INTERVAL;
        let own = validation::internet_addresses();
        let listening = validation::binding(&self.interface, self.port, &own);
        // between two networks: wait for the next one
        let offline = own.is_empty() && self.listening.1 == listening.1;
        if listening == self.listening || offline {
            return;
        }
        let (listen, outgoing) = &listening;
        let settings = format!("listen_interfaces={listen}\noutgoing_interfaces={outgoing}");
        // Best effort: an interface that is gone must not stop the downloads.
        match self.session.apply(&settings) {
            Ok(()) => self.listening = listening,
            Err(e) => log::warn!("Torrent interface: {e}"),
        }
    }
    /// The DHT starts once the names of its first nodes are looked up.
    /// libtorrent doesn't announce the torrents added before that for up to 15
    /// minutes, and the session starts with the first torrent: announce them.
    fn announce_to_started_dht(&mut self) {
        if self.dht_started || !self.session.dht_running().unwrap_or(false) {
            return;
        }
        self.dht_started = true;
        for entry in &self.pool {
            if let Err(error) = entry.handle.dht_announce() {
                log::warn!("DHT: {error}");
            }
        }
    }
    fn set_utp(&self, allowed: bool) {
        let setting = format!("enable_outgoing_utp={}", u8::from(allowed));
        if let Err(error) = self.session.apply(&setting) {
            log::warn!("uTP: {error}");
        }
    }
    fn start_with_tcp(&mut self) {
        self.set_utp(false);
        self.utp_from = Some(Instant::now() + TCP_HEAD_START);
    }
    fn allow_utp(&mut self) {
        if self.utp_from.is_some_and(|from| from <= Instant::now()) {
            self.utp_from = None;
            self.set_utp(true);
        }
    }
    /// How many threads check files once `game` starts on a drive that is
    /// `solid_state`. All checks share them, so one on a hard disk decides.
    fn hashing_threads(&self, game: &str, solid_state: bool) -> u32 {
        let on_hard_disk = |(other, download): (&String, &Download)| {
            other != game && !download.solid_state && download.is_unchecked()
        };
        if solid_state && !self.downloads.iter().any(on_hard_disk) {
            HASHING_THREADS
        } else {
            HASHING_THREADS_ON_HARD_DISKS
        }
    }
    fn set_hashing_threads(&self, threads: u32) {
        if let Err(error) = self.session.apply(&format!("hashing_threads={threads}")) {
            log::warn!("Hashing threads: {error}");
        }
    }
    /// Adds the built-in trackers to the torrents whose own trackers and the
    /// DHT find few peers. A healthy swarm does better without them: they
    /// mostly add dead addresses to try.
    fn help_thin_swarms(&mut self) {
        let now = Instant::now();
        for entry in &mut self.pool {
            let Some(check) = entry.next_swarm_check.filter(|check| *check <= now) else {
                continue;
            };
            entry.next_swarm_check = Some(check + SWARM_CHECK_INTERVAL);
            let Ok(status) = entry.handle.status() else {
                continue;
            };
            // it looks for peers once its files are checked
            if is_checking(status.state) {
                continue;
            }
            let thin = status.peers + status.candidates < THIN_SWARM;
            let unanswered = status.metadata == 0 && entry.added.elapsed() > METADATA_PATIENCE;
            if !thin && !unanswered {
                continue;
            }
            for tracker in &self.fallback_trackers {
                if let Err(error) = entry.handle.add_tracker(tracker) {
                    log::warn!("Tracker: {error}");
                }
            }
            entry.next_swarm_check = None;
            // few peers: each way to reach one counts
            self.utp_from = self.utp_from.map(|from| from.min(now));
        }
    }
    fn limit(&self) -> Result<()> {
        self.session
            .apply(&format!("download_rate_limit={}", self.limit))
    }
    /// The resume data of `download` when it is worth saving: the metadata is
    /// known, the files are not being checked (their pieces are incomplete
    /// then) and something changed.
    fn resume_to_save(store: &Store, download: &mut Download) -> Option<Record> {
        let hash = download.hash.clone()?;
        if store.take_failure(&hash) {
            download.saved.bytes = -1;
            download.saved.at = None;
        }
        let status = download.handle.status().ok()?;
        if status.metadata == 0 || is_checking(status.state) || status.done == download.saved.bytes
        {
            return None;
        }
        if download.saved.files.is_empty() {
            let (_, _, count) = download.handle.info().ok()?;
            download.saved.files = (0..count)
                .filter_map(|index| download.handle.file(index).ok())
                .map(|(path, _)| path)
                // the pieces shared with files the user did not pick
                .chain([format!(".{hash}.parts")])
                .map(|path| Path::new(&download.save_path).join(path))
                .collect();
        }
        let now = SystemTime::now();
        let data = download.handle.resume_data().ok()?;
        download.saved.bytes = status.done;
        let since = download.saved.at.replace(now);
        Some(Record {
            hash,
            data,
            folder: download.save_path.clone(),
            finished: is_finished(status.state),
            files: download.saved.files.clone(),
            since,
        })
    }
    fn save(&mut self, game: &str) {
        let (Some(store), Some(download)) = (&self.store, self.downloads.get_mut(game)) else {
            return;
        };
        if let Some(record) = Self::resume_to_save(store, download) {
            store.save_resume(record);
        }
    }
    fn save_due(&mut self) {
        let now = Instant::now();
        let due: Vec<String> = self
            .downloads
            .iter()
            .filter(|(_, d)| d.saved.next <= now)
            .map(|(game, _)| game.clone())
            .collect();
        for game in due {
            let starting = self.downloads[&game]
                .handle
                .status()
                .is_ok_and(|s| s.metadata == 0 || is_checking(s.state));
            self.save(&game);
            if let Some(download) = self.downloads.get_mut(&game) {
                let interval = if starting {
                    STARTING_SAVE_INTERVAL
                } else {
                    SAVE_INTERVAL
                };
                download.saved.next = now + interval;
            }
        }
        if self.next_session_save <= now {
            self.next_session_save = now + SESSION_SAVE_INTERVAL;
            if let (Some(store), Ok(state)) = (&self.store, self.session.state()) {
                store.save_session(&state);
            }
        }
    }
    /// Keeps a looked-up torrent's metadata and peers, so that its download
    /// starts without asking the swarm again.
    fn remember(&mut self, hash: &str, handle: &Handle) {
        let Ok(data) = handle.resume_data() else {
            return;
        };
        if self.known.len() >= MAX_KNOWN_TORRENTS {
            let oldest = self.known.iter().min_by_key(|(_, (at, _))| *at);
            if let Some(oldest) = oldest.map(|(hash, _)| hash.clone()) {
                self.known.remove(&oldest);
            }
        }
        self.known.insert(hash.to_string(), (Instant::now(), data));
    }
    /// What an earlier run or a metadata lookup knew about a torrent.
    fn resume_for(&self, hash: Option<&str>, folder: &str, seed: bool) -> Option<Resume> {
        let hash = hash?;
        let saved = self.store.as_ref().and_then(|store| store.resume(hash));
        if let Some(saved) = saved {
            return Some(Resume {
                pieces: saved.is_trusted_in(folder, seed),
                data: saved.data,
            });
        }
        self.known.get(hash).map(|(_, data)| Resume {
            data: data.clone(),
            pieces: false,
        })
    }
    fn params(&self, source: &Source, resume: Option<&Resume>) -> Result<Params> {
        let params = Params::new(
            source.magnet,
            source.path,
            source.seed,
            source.selective,
            resume,
        )?;
        let existing = params.trackers()?;
        // help_thin_swarms adds them to the others
        let fallback: &[String] = if existing.is_empty() && source.trackers.is_empty() {
            &self.fallback_trackers
        } else {
            &[]
        };
        for (tracker, tier) in validation::additional_trackers(&existing, source.trackers, fallback)
        {
            params.append_tracker(&tracker, tier)?;
        }
        Ok(params)
    }
    fn add(
        &mut self,
        source: Source,
        game: Option<&str>,
        resume: Option<Resume>,
    ) -> Result<Rc<Handle>> {
        let params = self.params(&source, resume.as_ref())?;
        let handle = self.session.add(&params)?;
        let (handle, replaced) =
            self.replace_unowned_handle(handle, params, &source, game, resume)?;
        let Source {
            path,
            seed,
            recheck,
            selective,
            trackers,
            ..
        } = source;
        // libtorrent may return an existing handle for the same info hash.
        // Metadata lookup must not remove or change the active download.
        for entry in &self.pool {
            if handle.same(&entry.handle)? {
                // Metadata jobs may borrow an owned handle, but two game IDs
                // cannot independently pause/cancel the same libtorrent torrent.
                if let Some(game) = game {
                    if self.downloads.iter().any(|(owner, download)| {
                        owner != game && Rc::ptr_eq(&download.handle, &entry.handle)
                    }) {
                        return Err("torrent_in_use".into());
                    }
                }
                for tracker in trackers {
                    if let Err(error) = entry.handle.add_tracker(tracker) {
                        log::warn!("Tracker: {error}");
                    }
                }
                let has_download = self
                    .downloads
                    .values()
                    .any(|d| Rc::ptr_eq(&d.handle, &entry.handle));
                if !seed && !has_download {
                    entry.handle.pause()?;
                    if entry.handle.status()?.metadata != 0 {
                        let (_, _, count) = entry.handle.info()?;
                        entry.handle.prioritize(&vec![
                            if selective {
                                0
                            } else {
                                DEFAULT_FILE_PRIORITY
                            };
                            count as usize
                        ])?;
                    }
                    entry.handle.download_mode(selective)?;
                    entry.handle.resume()?;
                }
                return Ok(entry.handle.clone());
            }
        }
        let handle = Rc::new(handle);
        self.pool.push(Pooled {
            handle: handle.clone(),
            delete_partfile: true,
            save_path: path.to_string(),
            added: Instant::now(),
            next_swarm_check: Some(Instant::now() + SWARM_CHECK_INTERVAL),
        });
        self.move_jobs(replaced, &handle);
        if recheck {
            handle.check()?;
        } else {
            handle.resume()?;
        }
        Ok(handle)
    }
    /// A game download whose torrent a metadata lookup still holds in
    /// another folder (the temp folder), or whose files must be checked:
    /// remove that torrent and add it again, so the download is saved where
    /// the user asked. It starts with the metadata and peers the lookup found.
    fn replace_unowned_handle(
        &mut self,
        handle: Handle,
        mut params: Params,
        source: &Source,
        game: Option<&str>,
        resume: Option<Resume>,
    ) -> Result<(Handle, Option<Rc<Handle>>)> {
        if game.is_none() {
            return Ok((handle, None));
        }
        let Some(index) = self.unowned_entry_to_replace(&handle, source)? else {
            return Ok((handle, None));
        };
        if resume.is_none() {
            if let Ok(data) = self.pool[index].handle.resume_data() {
                let looked_up = Resume {
                    data,
                    pieces: false,
                };
                params = self.params(source, Some(&looked_up))?;
            }
        }
        // Keep the pool entry when removing its torrent fails.
        self.session
            .remove(&self.pool[index].handle, self.pool[index].delete_partfile)?;
        let stale = self.pool.remove(index);
        Ok((self.session.add(&params)?, Some(stale.handle)))
    }
    /// Hands the metadata jobs that held the replaced torrent the new one.
    fn move_jobs(&mut self, stale: Option<Rc<Handle>>, handle: &Rc<Handle>) {
        let Some(stale) = stale else {
            return;
        };
        for job in &mut self.jobs {
            if Rc::ptr_eq(&job.handle, &stale) {
                job.handle = handle.clone();
            }
        }
    }
    fn unowned_entry_to_replace(&self, handle: &Handle, source: &Source) -> Result<Option<usize>> {
        for (index, entry) in self.pool.iter().enumerate() {
            if handle.same(&entry.handle)? {
                let owned = self
                    .downloads
                    .values()
                    .any(|d| Rc::ptr_eq(&d.handle, &entry.handle));
                return Ok(
                    (!owned && (source.recheck || entry.save_path != source.path)).then_some(index),
                );
            }
        }
        Ok(None)
    }
    fn collect_handles(&mut self) {
        self.pool.retain(|entry| {
            if Rc::strong_count(&entry.handle) == 1 {
                if let Err(e) = self.session.remove(&entry.handle, entry.delete_partfile) {
                    log::warn!("Torrent cleanup: {e}");
                }
                false
            } else {
                true
            }
        });
    }
    fn status(download: &Download) -> Result<Value> {
        let s = download.handle.status()?;
        let (name, size, _) = if s.metadata != 0 {
            download.handle.info()?
        } else {
            (String::new(), 0, 0)
        };
        let size = if s.wanted > 0 {
            s.wanted
        } else {
            download.selected_size.unwrap_or(size)
        };
        let done = if s.done >= 0 {
            s.done
        } else if size > 0 {
            (s.progress * size as f64) as i64
        } else {
            s.downloaded
        };
        let progress = progress(s.state, s.progress, done, size);
        Ok(
            json!({"folderName": name, "fileSize": size, "progress": progress,
            "downloadSpeed": s.download_rate, "uploadSpeed": s.upload_rate,
            "numPeers": s.peers, "numSeeds": s.seeds, "status": s.state, "bytesDownloaded": done,
            "error": s.error != 0}),
        )
    }
    fn dispatch(&mut self, request: Request) {
        let result = match request.method.as_str() {
            "status" => self
                .active
                .as_ref()
                .and_then(|id| self.downloads.get(id))
                .and_then(|d| Self::status(d).ok())
                .unwrap_or(Value::Null),
            "seed_status" => Value::Array(
                self.downloads
                    .iter()
                    .filter_map(|(id, d)| {
                        let mut status = Self::status(d).ok()?;
                        if status["status"] != SEEDING_STATE {
                            return None;
                        }
                        status["gameId"] = json!(id);
                        Some(status)
                    })
                    .collect(),
            ),
            "verify_status" => request.params["game_id"]
                .as_str()
                .and_then(|id| self.downloads.get(id))
                .and_then(|d| Self::status(d).ok())
                .unwrap_or(Value::Null),
            "download_files" => self.download_files(&request.params).unwrap_or(Value::Null),
            "torrent_files" => {
                self.files(request);
                return;
            }
            "action" => {
                self.action(request);
                return;
            }
            _ => {
                let _ = request.reply.send(Err("method_not_found".into()));
                return;
            }
        };
        let _ = request.reply.send(Ok(result));
    }
    /// The paths (inside the save path) and sizes of the files at
    /// `file_indices` of a download, or of all its files. Null until its
    /// metadata is known.
    fn download_files(&self, params: &Value) -> Result<Value> {
        let indices = validation::indices(&params["file_indices"])?;
        let Some(download) = params["game_id"]
            .as_str()
            .and_then(|id| self.downloads.get(id))
        else {
            return Ok(Value::Null);
        };
        if download.handle.status()?.metadata == 0 {
            return Ok(Value::Null);
        }
        let (_, _, count) = download.handle.info()?;
        (0..count)
            .filter(|index| {
                indices
                    .as_ref()
                    .is_none_or(|picked| picked.binary_search(&i64::from(*index)).is_ok())
            })
            .map(|index| {
                let (path, length) = download.handle.file(index)?;
                Ok(json!({"path": path, "length": length}))
            })
            .collect::<Result<Vec<_>>>()
            .map(Value::Array)
    }
    fn files(&mut self, request: Request) {
        let validated = validation::magnet(&request.params["magnet"]);
        let (magnet, hash) = match validated {
            Ok(v) => v,
            Err(e) => {
                let _ = request.reply.send(Err(e));
                return;
            }
        };
        if let Some(cached) = self.cache.get(&hash) {
            if cached.created.elapsed() < METADATA_CACHE_TTL {
                let _ = request.reply.send(Ok(cached.value.clone()));
                return;
            }
        }
        let trackers = match validation::trackers(&request.params["trackers"]) {
            Ok(v) => v,
            Err(e) => {
                let _ = request.reply.send(Err(e));
                return;
            }
        };
        if self
            .jobs
            .iter()
            .filter(|j| matches!(j.kind, JobKind::Files { .. }))
            .count()
            >= MAX_METADATA_JOBS
        {
            self.waiting.push_back(Waiting {
                request,
                deadline: Instant::now() + METADATA_QUEUE_TIMEOUT,
            });
            return;
        }
        let timeout = validation::timeout(&request.params["timeout_ms"]);
        let temp = std::env::temp_dir().to_string_lossy().into_owned();
        let source = Source {
            magnet: &magnet,
            path: &temp,
            seed: true,
            recheck: false,
            selective: false,
            trackers: &trackers,
        };
        let resume = self.resume_for(Some(&hash), &temp, true);
        match self.add(source, None, resume) {
            Ok(handle) => self.jobs.push(Job {
                handle,
                kind: JobKind::Files { hash },
                deadline: Instant::now() + Duration::from_millis(timeout),
                reply: request.reply,
            }),
            Err(e) => {
                let _ = request.reply.send(Err(e));
            }
        }
    }
    /// Lets go of a game's torrent. A finished one keeps its resume data (it
    /// may seed later); a cancelled download starts over.
    fn release(&mut self, game: &str) {
        let Some(mut download) = self.downloads.remove(game) else {
            return;
        };
        let Some(store) = &self.store else {
            return;
        };
        if download.is_mid_verification() {
            // stopped half way: it found out nothing
            return;
        }
        if is_complete(&download.handle) {
            if let Some(record) = Self::resume_to_save(store, &mut download) {
                store.save_resume(record);
            }
        } else if let Some(hash) = &download.hash {
            store.forget(hash);
        }
    }
    fn cancel_jobs(&mut self, game: &str) {
        let jobs = std::mem::take(&mut self.jobs);
        for job in jobs {
            if matches!(&job.kind, JobKind::Selection { game: id, .. } if id == game) {
                let _ = job.reply.send(Err("torrent_cancelled".into()));
            } else {
                self.jobs.push(job);
            }
        }
    }
    fn action(&mut self, request: Request) {
        let action = request.params["action"].as_str().unwrap_or_default();
        let game = request.params["game_id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if [
            "start",
            "verify",
            "pause",
            "cancel",
            "resume_seeding",
            "pause_seeding",
        ]
        .contains(&action)
            && game.is_empty()
        {
            let _ = request.reply.send(Err("invalid_game_id".into()));
            return;
        }
        let start = match action {
            "start" => Some(Start::Download),
            "resume_seeding" => Some(Start::Seed),
            "verify" => Some(Start::Verify),
            _ => None,
        };
        if let Some(start) = start {
            self.start(request, game, start);
            return;
        }
        let result = (|| -> Result<()> {
            match action {
                "pause" | "cancel" | "pause_seeding" => {
                    self.cancel_jobs(&game);
                    if let Some(d) = self.downloads.get_mut(&game) {
                        d.handle.pause()?;
                        d.saved.next = Instant::now() + PAUSE_SAVE_DELAY;
                        if action == "pause" && !is_complete(&d.handle) {
                            d.saved.bytes = -1;
                        }
                    }
                    if action != "pause" {
                        self.release(&game);
                    }
                    if action != "pause_seeding" && self.active.as_deref() == Some(&game) {
                        self.active = None;
                    }
                }
                "set_download_limit" => {
                    self.limit =
                        validation::integer(&request.params["max_download_speed_bytes_per_second"])
                            .unwrap_or(0)
                            .clamp(0, i32::MAX as i64) as i32;
                    self.limit()?;
                }
                "set_network_interface" => {
                    self.interface = request.params["interface"].clone();
                    self.listen();
                }
                _ => return Err("invalid_action".into()),
            }
            Ok(())
        })();
        let _ = request.reply.send(result.map(|_| Value::Null));
    }
    fn start(&mut self, request: Request, game: String, start: Start) {
        // a verification only uploads: it must not fetch what it finds missing
        let seed = start != Start::Download;
        let verify = start == Start::Verify;
        let result = (|| -> Result<Option<Job>> {
            let magnet = request.params["url"].as_str().ok_or("invalid_url")?;
            if !magnet.starts_with("magnet") {
                return Err("invalid_url".into());
            }
            let path = request.params["save_path"]
                .as_str()
                .ok_or("invalid_save_path")?;
            let indices = if start == Start::Seed {
                None
            } else {
                validation::indices(&request.params["file_indices"])?
            };
            let trackers = validation::trackers(&request.params["trackers"])?;
            let hash = validation::magnet(&request.params["url"])
                .ok()
                .map(|(_, hash)| hash);
            self.cancel_jobs(&game);
            let solid_state = drive::is_solid_state(Path::new(path));
            self.set_hashing_threads(self.hashing_threads(&game, solid_state));
            if !seed {
                self.start_with_tcp();
            }
            // Resume in place (keeping peers and state) unless the folder or
            // the file selection changed; then add the torrent again. A
            // verification always adds it again: that is what checks the files.
            // So does seeding one whose verification was stopped half way.
            let stopped_check = start == Start::Seed
                && self
                    .downloads
                    .get(&game)
                    .is_some_and(Download::is_mid_verification);
            let in_place = !verify && !stopped_check;
            if let Some(existing) = self.downloads.get_mut(&game).filter(|_| in_place) {
                if existing.save_path == path
                    && selection_is_applied(&existing.handle, indices.as_deref())?
                {
                    if !seed {
                        // a verified torrent only uploaded until now
                        existing.handle.download_mode(indices.is_some())?;
                    }
                    existing.verifying = false;
                    existing.solid_state = solid_state;
                    if seed && !is_complete(&existing.handle) {
                        // what it lacks is downloaded by a repair only
                        existing.handle.check()?;
                    } else {
                        existing.handle.resume()?;
                    }
                    for tracker in &trackers {
                        if let Err(e) = existing.handle.add_tracker(tracker) {
                            log::warn!("Tracker: {e}");
                        }
                    }
                    if !seed {
                        self.active = Some(game.clone());
                    }
                    return Ok(None);
                }
            }
            if verify {
                // what a stopped check goes back to
                self.save(&game);
            }
            let mut resume = self.resume_for(hash.as_deref(), path, seed);
            if verify {
                if let Some(resume) = &mut resume {
                    resume.pieces = false;
                }
                if self.active.as_deref() == Some(&game) {
                    self.active = None;
                }
            }
            if let Some(old) = self.downloads.remove(&game) {
                old.handle.pause()?;
                // Its last writes may still be on their way to the disk: keep
                // what it knew but check the files.
                if old.hash == hash && !(stopped_check && resume.is_some()) {
                    resume = old.handle.resume_data().ok().map(|data| Resume {
                        data,
                        pieces: false,
                    });
                }
                for entry in &mut self.pool {
                    if Rc::ptr_eq(&old.handle, &entry.handle) {
                        entry.delete_partfile = false;
                    }
                }
                drop(old);
                self.collect_handles();
            }
            self.limit()?;
            let source = Source {
                magnet,
                path,
                seed,
                recheck: verify || stopped_check,
                selective: indices.is_some(),
                trackers: &trackers,
            };
            let handle = self.add(source, Some(&game), resume)?;
            self.downloads.insert(
                game.clone(),
                Download {
                    handle: handle.clone(),
                    selected_size: None,
                    save_path: path.to_string(),
                    solid_state,
                    hash,
                    saved: Saved::never(),
                    verifying: verify || stopped_check,
                },
            );
            if let Some(indices) = indices {
                // Reply is installed below after the fallible preparation completes.
                let (placeholder, _) = oneshot::channel();
                Ok(Some(Job {
                    handle,
                    kind: JobKind::Selection {
                        game: game.clone(),
                        indices,
                        priorities: None,
                        activate: !seed,
                    },
                    deadline: Instant::now()
                        + Duration::from_millis(validation::timeout(
                            &request.params["metadata_timeout_ms"],
                        )),
                    reply: placeholder,
                }))
            } else {
                if !seed {
                    self.active = Some(game.clone());
                }
                Ok(None)
            }
        })();
        match result {
            Ok(Some(mut job)) => {
                job.reply = request.reply;
                self.jobs.push(job);
            }
            Ok(None) => {
                let _ = request.reply.send(Ok(Value::Null));
            }
            Err(e) => {
                let _ = request.reply.send(Err(e));
            }
        }
    }
    fn poll_job(&mut self, job: &mut Job) -> Result<Option<Value>> {
        if job.handle.status()?.metadata == 0 {
            if Instant::now() >= job.deadline {
                return Err("metadata_timeout".into());
            }
            return Ok(None);
        }
        match &mut job.kind {
            JobKind::Files { hash } => {
                let (name, size, count) = job.handle.info()?;
                if count > MAX_TORRENT_FILES {
                    return Err("too_many_files".into());
                }
                let mut files = Vec::with_capacity(count as usize);
                for index in 0..count {
                    let (path, length) = job.handle.file(index)?;
                    files.push(json!({"index": index, "path": path, "length": length}));
                }
                let value =
                    json!({"infoHash": hash, "name": name, "totalSize": size, "files": files});
                if self.cache.len() >= MAX_METADATA_CACHE_ENTRIES {
                    if let Some(oldest) = self
                        .cache
                        .iter()
                        .min_by_key(|(_, c)| c.created)
                        .map(|(k, _)| k.clone())
                    {
                        self.cache.remove(&oldest);
                    }
                }
                self.remember(&hash.clone(), &job.handle);
                self.cache.insert(
                    hash.clone(),
                    Cached {
                        value: value.clone(),
                        created: Instant::now(),
                    },
                );
                Ok(Some(value))
            }
            JobKind::Selection {
                game,
                indices,
                priorities,
                activate,
            } => {
                if priorities.is_none() {
                    let (_, _, count) = job.handle.info()?;
                    let values = selection_priorities(indices, count)?;
                    let mut selected_size = 0;
                    for index in indices.iter() {
                        selected_size += job.handle.file(*index as i32)?.1;
                    }
                    // Not paused meanwhile: that would drop the peers the
                    // metadata came from, and no file is wanted yet.
                    job.handle.prioritize(&values)?;
                    if let Some(d) = self.downloads.get_mut(game) {
                        d.selected_size = Some(selected_size);
                    }
                    *priorities = Some(values);
                    job.deadline = Instant::now() + PRIORITY_APPLY_TIMEOUT;
                }
                if !job.handle.priorities_match(priorities.as_ref().unwrap())?
                    && Instant::now() < job.deadline
                {
                    return Ok(None);
                }
                if *activate {
                    job.handle.resume()?;
                    self.active = Some(game.clone());
                } else {
                    job.handle.check()?;
                }
                Ok(Some(Value::Null))
            }
        }
    }
    fn poll(&mut self) {
        let jobs = std::mem::take(&mut self.jobs);
        for mut job in jobs {
            match self.poll_job(&mut job) {
                Ok(None) => self.jobs.push(job),
                Ok(Some(value)) => {
                    let _ = job.reply.send(Ok(value));
                }
                Err(error) => {
                    if let JobKind::Selection { game, .. } = &job.kind {
                        self.downloads.remove(game);
                    }
                    let _ = job.reply.send(Err(error));
                }
            }
        }
        let waiting = std::mem::take(&mut self.waiting);
        for w in waiting {
            if Instant::now() >= w.deadline {
                let _ = w.request.reply.send(Err("metadata_busy".into()));
            } else if self
                .jobs
                .iter()
                .filter(|j| matches!(j.kind, JobKind::Files { .. }))
                .count()
                < MAX_METADATA_JOBS
            {
                self.files(w.request);
            } else {
                self.waiting.push_back(w);
            }
        }
        if self.next_network_check <= Instant::now() {
            self.listen();
        }
        self.announce_to_started_dht();
        self.help_thin_swarms();
        self.allow_utp();
        self.save_due();
        self.collect_handles();
    }
}

pub mod rewrite_api;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_shows_its_own_progress() {
        const DOWNLOADING_STATE: i32 = 3;
        assert_eq!(progress(CHECKING_FILES_STATE, 0.75, 10, 100), 0.75);
        assert_eq!(progress(DOWNLOADING_STATE, 0.75, 10, 100), 0.1);
        assert_eq!(progress(DOWNLOADING_STATE, 0.75, 0, 0), 0.75);
    }

    const MAGNET: &str = "magnet:?xt=urn:btih:00000000000000000000000000000000000000a1";

    /// An engine that talks to nobody.
    fn offline() -> Engine {
        let settings = "enable_dht=0\nenable_lsd=0\nenable_upnp=0\nenable_natpmp=0\n\
            listen_interfaces=127.0.0.1:0\n";
        Engine::new(Options {
            settings: settings.into(),
            ..Options::default()
        })
        .unwrap()
    }

    fn request(method: &str, params: Value) -> Request {
        Request {
            method: method.into(),
            params,
            reply: oneshot::channel().0,
        }
    }

    #[test]
    fn a_check_on_a_hard_disk_keeps_its_thread() {
        let mut engine = offline();
        let (first, second) = ("custom:1", "custom:2");
        let temp = std::env::temp_dir().to_string_lossy().into_owned();
        let params = json!({ "url": MAGNET, "save_path": temp });
        engine.start(
            request("action", params.clone()),
            first.into(),
            Start::Verify,
        );

        engine.downloads.get_mut(first).unwrap().solid_state = true;
        assert_eq!(engine.hashing_threads(second, true), HASHING_THREADS);
        assert_eq!(
            engine.hashing_threads(second, false),
            HASHING_THREADS_ON_HARD_DISKS
        );
        engine.downloads.get_mut(first).unwrap().solid_state = false;
        assert_eq!(
            engine.hashing_threads(second, true),
            HASHING_THREADS_ON_HARD_DISKS
        );
        // it starts again, now on another drive
        assert_eq!(engine.hashing_threads(first, true), HASHING_THREADS);
        let solid_state = drive::is_solid_state(&std::env::temp_dir());
        let download = engine.downloads.get_mut(first).unwrap();
        download.solid_state = !solid_state;
        let handle = download.handle.clone();
        engine.start(request("action", params), first.into(), Start::Download);
        let download = &engine.downloads[first];
        assert!(Rc::ptr_eq(&download.handle, &handle));
        assert_eq!(download.solid_state, solid_state);
    }

    #[test]
    fn a_verification_does_not_take_over_a_metadata_lookup() {
        let mut engine = offline();
        let temp = std::env::temp_dir().to_string_lossy().into_owned();
        engine.files(request("files", json!({ "magnet": MAGNET, "url": MAGNET })));
        assert_eq!(engine.jobs.len(), 1);
        let looked_up = engine.jobs[0].handle.clone();

        // in the lookup's own folder: the torrent would be reused as it is
        let params = json!({ "url": MAGNET, "save_path": temp });
        engine.start(request("action", params), "custom:1".into(), Start::Verify);
        let checked = &engine.downloads["custom:1"];
        assert!(checked.verifying);
        assert!(!Rc::ptr_eq(&checked.handle, &looked_up));
        assert!(Rc::ptr_eq(&checked.handle, &engine.jobs[0].handle));
        assert_eq!(engine.pool.len(), 1);
    }
}
