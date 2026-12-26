use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;

const WORKERS: usize = 4;
const TAIL: usize = 256 * 1024;
const WORKER_IDLE: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const RATE_SAMPLE: Duration = Duration::from_millis(400);
const GIVE_UP_CHECK: Duration = Duration::from_millis(100);
const HEADER_CHUNK_BYTES: usize = 8 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;
const MAX_RESERVED_BYTES: usize = 16 * 1024 * 1024;
const START_TOLERANCE_SECONDS: f64 = 1e-3;
const BITS_PER_BYTE: f64 = 8.0;
const NEWEST_RATE_WEIGHT: f64 = 0.4;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(250), Duration::from_millis(1000)];
const FINISH_ANYWAY: usize = 192 * 1024;
const SPOOL_LIMIT: u64 = 512 * 1024 * 1024;
const RETAINED: usize = 3;
const METERED_BYTES: usize = 96 * 1024;

pub(crate) type Key = (usize, usize);

fn http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("HTTP client")
    })
}

static RATE: AtomicU64 = AtomicU64::new(0);
static RECEIVED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn bits_per_second() -> Option<f64> {
    Some(f64::from_bits(RATE.load(Ordering::Relaxed))).filter(|rate| *rate > 0.0)
}

pub(crate) fn set_bits_per_second(rate: f64) {
    RATE.store(rate.to_bits(), Ordering::Relaxed);
}

fn measured(sample: f64) {
    set_bits_per_second(bits_per_second().map_or(sample, |rate| {
        rate * (1.0 - NEWEST_RATE_WEIGHT) + sample * NEWEST_RATE_WEIGHT
    }));
}

pub(crate) struct Variant {
    pub(crate) height: u32,
    pub(crate) bandwidth: f64,
    url: String,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Segment {
    pub(crate) start: f64,
    pub(crate) duration: f64,
    url: String,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Track {
    init: Option<String>,
    pub(crate) segments: Vec<Segment>,
}

impl Track {
    pub(crate) fn duration(&self) -> f64 {
        self.segments.last().map_or(0.0, |s| s.start + s.duration)
    }

    pub(crate) fn segment_at(&self, time: f64) -> usize {
        self.segments
            .partition_point(|s| s.start <= time + START_TOLERANCE_SECONDS)
            .saturating_sub(1)
    }

    fn url(&self, piece: usize) -> Option<&str> {
        match piece {
            0 => self.init.as_deref(),
            n => self.segments.get(n - 1).map(|s| s.url.as_str()),
        }
    }

    pub(crate) fn first_piece(&self) -> usize {
        usize::from(self.init.is_none())
    }
}

fn absolute(base: &str, uri: &str) -> String {
    match reqwest::Url::parse(base).and_then(|base| base.join(uri)) {
        Ok(url) => url.into(),
        Err(_) => uri.to_string(),
    }
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = line.split_once(':')?.1;
    loop {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let (value, next) = quoted.split_once('"')?;
                (value, next.trim_start_matches(','))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        if key.trim() == name {
            return Some(value);
        }
        rest = next;
    }
}

fn parse_master(url: &str, text: &str) -> (Vec<Variant>, Option<String>) {
    let (mut variants, mut audio) = (Vec::new(), None);
    let mut pending = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with("#EXT-X-STREAM-INF") {
            pending = Some(line);
        } else if line.starts_with("#EXT-X-MEDIA:") {
            if attribute(line, "TYPE") == Some("AUDIO")
                && let Some(uri) = attribute(line, "URI")
            {
                audio = Some(absolute(url, uri));
            }
        } else if !line.starts_with('#')
            && let Some(info) = pending.take()
        {
            variants.push(Variant {
                height: attribute(info, "RESOLUTION")
                    .and_then(|size| size.split_once('x')?.1.parse().ok())
                    .unwrap_or(0),
                bandwidth: attribute(info, "BANDWIDTH")
                    .and_then(|bits| bits.parse().ok())
                    .unwrap_or(0.0),
                url: absolute(url, line),
            });
        }
    }
    variants.sort_by(|a, b| {
        (a.height, a.bandwidth)
            .partial_cmp(&(b.height, b.bandwidth))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    (variants, audio)
}

fn parse_track(url: &str, text: &str) -> Result<Track, String> {
    let mut track = Track {
        init: None,
        segments: Vec::new(),
    };
    let (mut start, mut pending, mut ended) = (0.0, None, false);
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(info) = line.strip_prefix("#EXTINF:") {
            pending = info.split(',').next().and_then(|d| d.parse::<f64>().ok());
        } else if line.starts_with("#EXT-X-MAP:") {
            if track.init.is_some() || attribute(line, "BYTERANGE").is_some() {
                return Err("unsupported playlist".into());
            }
            track.init = attribute(line, "URI").map(|uri| absolute(url, uri));
        } else if line.starts_with("#EXT-X-ENDLIST") {
            ended = true;
        } else if line.starts_with("#EXT-X-BYTERANGE")
            || line.starts_with("#EXT-X-DISCONTINUITY")
            || line.starts_with("#EXT-X-KEY") && attribute(line, "METHOD") != Some("NONE")
        {
            return Err("unsupported playlist".into());
        } else if !line.starts_with('#') {
            let duration = pending.take().ok_or("segment without a duration")?;
            track.segments.push(Segment {
                start,
                duration,
                url: absolute(url, line),
            });
            start += duration;
        }
    }
    if track.segments.is_empty() || !ended {
        return Err("unsupported playlist".into());
    }
    Ok(track)
}

fn is_media_file(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        ["mp4", "m4v", "webm", "mov", "mkv", "mpd"]
            .iter()
            .any(|media| extension.eq_ignore_ascii_case(media))
    })
}

fn get(url: &str) -> Result<reqwest::blocking::Response, reqwest::Error> {
    http().get(url).send()?.error_for_status()
}

fn retried<T>(mut attempt: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for delay in RETRY_DELAYS {
        match attempt() {
            Ok(value) => return Ok(value),
            Err(_) => std::thread::sleep(delay),
        }
    }
    attempt()
}

fn fetch_text(url: &str) -> Result<Option<(String, String)>, String> {
    let mut response = get(url).map_err(|e| e.to_string())?;
    let from = response.url().to_string();
    let mut bytes = Vec::new();
    let mut chunk = [0; HEADER_CHUNK_BYTES];
    loop {
        let n = response.read(&mut chunk).map_err(|e| e.to_string())?;
        bytes.extend_from_slice(&chunk[..n]);
        let header = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        let header = header.trim_ascii_start();
        if (header.len() >= 7 || n == 0) && !header.starts_with(b"#EXTM3U") {
            return Ok(None);
        }
        if n == 0 {
            return Ok(String::from_utf8(bytes).ok().map(|text| (from, text)));
        }
    }
}

struct Spool {
    file: Option<File>,
    len: AtomicU64,
}

impl Spool {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hydra-trailer-{}-{n}.tmp", std::process::id()));
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;
            const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
            options
                .attributes(FILE_ATTRIBUTE_TEMPORARY)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
        }
        let file = options.open(&path).ok();
        #[cfg(not(windows))]
        let _ = std::fs::remove_file(&path);
        Spool {
            file,
            len: AtomicU64::new(0),
        }
    }

    fn store(&self, bytes: &[u8]) -> Option<u64> {
        let file = self.file.as_ref()?;
        let size = bytes.len() as u64;
        let at = self
            .len
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |len| {
                Some(len + size).filter(|end| *end <= SPOOL_LIMIT)
            })
            .ok()?;
        let mut written = 0;
        while written < bytes.len() {
            let (rest, offset) = (&bytes[written..], at + written as u64);
            #[cfg(windows)]
            let n = std::os::windows::fs::FileExt::seek_write(file, rest, offset);
            #[cfg(unix)]
            let n = std::os::unix::fs::FileExt::write_at(file, rest, offset);
            written += n.ok().filter(|n| *n > 0)?;
        }
        Some(at)
    }

    fn read(&self, buffer: &mut [u8], at: u64) -> io::Result<usize> {
        let file = self.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
        #[cfg(windows)]
        return std::os::windows::fs::FileExt::seek_read(file, buffer, at);
        #[cfg(unix)]
        return std::os::unix::fs::FileExt::read_at(file, buffer, at);
    }
}

enum Piece {
    Loading {
        bytes: Vec<u8>,
        total: Option<usize>,
        since: Instant,
    },
    Held(Arc<Vec<u8>>),
    Spooled {
        at: u64,
        len: usize,
    },
    Failed(String),
}

impl Piece {
    fn is_whole(&self) -> bool {
        matches!(self, Piece::Held(_) | Piece::Spooled { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Priority {
    Now,
    Pointed,
    Next,
    Later,
    Preview,
}

impl Priority {
    const ALL: [Priority; 5] = [
        Priority::Now,
        Priority::Pointed,
        Priority::Next,
        Priority::Later,
        Priority::Preview,
    ];

    fn plays(self) -> bool {
        matches!(self, Priority::Now | Priority::Next | Priority::Later)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    pub(crate) key: Key,
    pub(crate) priority: Priority,
}

#[derive(Clone, Copy)]
enum Task {
    Track(usize),
    Piece(Want),
}

#[derive(Default)]
struct State {
    tracks: HashMap<usize, Result<Arc<Track>, String>>,
    wanted_tracks: Vec<usize>,
    pieces: HashMap<Key, Piece>,
    wants: Vec<(u64, Vec<Want>)>,
    active: Vec<Want>,
    workers: usize,
    idle: usize,
    closed: bool,
}

impl State {
    fn wanted(&self, key: Key) -> bool {
        self.wants
            .iter()
            .any(|(_, wants)| wants.iter().any(|want| want.key == key))
    }

    fn next_task(&self) -> Option<Task> {
        if let Some(track) = self.wanted_tracks.last() {
            return Some(Task::Track(*track));
        }
        Priority::ALL
            .into_iter()
            .filter(|priority| self.has_room(*priority))
            .find_map(|priority| {
                self.wants
                    .iter()
                    .flat_map(|(_, wants)| wants)
                    .find(|w| w.priority == priority && !self.pieces.contains_key(&w.key))
            })
            .map(|want| Task::Piece(*want))
    }

    fn has_room(&self, priority: Priority) -> bool {
        let busy = |want: &&Want| match self.pieces.get(&want.key) {
            Some(Piece::Loading { bytes, total, .. }) => {
                total.is_none_or(|total| total.saturating_sub(bytes.len()) > TAIL)
            }
            _ => false,
        };
        let playing = self
            .active
            .iter()
            .filter(|want| want.priority.plays())
            .filter(busy)
            .count();
        let previews = self
            .active
            .iter()
            .filter(|want| !want.priority.plays())
            .count();
        match priority {
            Priority::Now | Priority::Pointed => true,
            Priority::Next | Priority::Later => playing == 0,
            Priority::Preview => previews < if playing == 0 { 2 } else { 1 },
        }
    }
}

struct Inner {
    variants: Vec<Variant>,
    audio: Option<String>,
    is_unsupported: AtomicBool,
    spool: Spool,
    state: Mutex<State>,
    changed: Condvar,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn track_url(&self, track: usize) -> Option<&str> {
        match self.variants.get(track) {
            Some(variant) => Some(&variant.url),
            None => self.audio.as_deref(),
        }
    }

    fn fetch_track(&self, index: usize) -> Result<Arc<Track>, String> {
        let url = self.track_url(index).ok_or("no such track")?;
        let result = retried(|| fetch_text(url)).and_then(|text| {
            let track = match text {
                Some((from, text)) => parse_track(&from, &text),
                None => Err("not a playlist".into()),
            };
            if track.is_err() {
                self.is_unsupported.store(true, Ordering::Relaxed);
            }
            track.map(Arc::new)
        });
        self.lock().tracks.insert(index, result.clone());
        self.changed.notify_all();
        result
    }

    fn work(self: Arc<Self>) {
        let mut state = self.lock();
        loop {
            if state.closed {
                break;
            }
            let Some(task) = state.next_task() else {
                state.idle += 1;
                let (next, waited) = self
                    .changed
                    .wait_timeout_while(state, WORKER_IDLE, |state| {
                        !state.closed && state.next_task().is_none()
                    })
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                state = next;
                state.idle -= 1;
                if waited.timed_out() {
                    break;
                }
                continue;
            };
            match task {
                Task::Track(track) => {
                    state.wanted_tracks.retain(|wanted| *wanted != track);
                    drop(state);
                    let _ = self.fetch_track(track);
                }
                Task::Piece(want) => {
                    let url = state
                        .tracks
                        .get(&want.key.0)
                        .and_then(|track| track.as_ref().ok()?.url(want.key.1))
                        .map(str::to_string);
                    state.pieces.insert(
                        want.key,
                        Piece::Loading {
                            bytes: Vec::new(),
                            total: None,
                            since: Instant::now(),
                        },
                    );
                    state.active.push(want);
                    drop(state);
                    self.download(want.key, url.as_deref());
                    let mut state = self.lock();
                    if let Some(at) = state.active.iter().position(|a| a.key == want.key) {
                        state.active.swap_remove(at);
                    }
                    drop(state);
                    self.changed.notify_all();
                }
            }
            state = self.lock();
        }
        state.workers -= 1;
        drop(state);
        forget_unused();
    }

    fn download(&self, key: Key, url: Option<&str>) {
        let result = match url {
            Some(url) => retried(|| self.download_once(key, url)),
            None => Err("no such segment".into()),
        };
        let bytes = match result {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                self.lock().pieces.remove(&key);
                return;
            }
            Err(error) => {
                self.lock().pieces.insert(key, Piece::Failed(error));
                return;
            }
        };
        self.changed.notify_all();
        if let Some(at) = self.spool.store(&bytes) {
            let len = bytes.len();
            self.lock().pieces.insert(key, Piece::Spooled { at, len });
        }
    }

    fn download_once(&self, key: Key, url: &str) -> Result<Option<Arc<Vec<u8>>>, String> {
        let mut response = get(url).map_err(|e| e.to_string())?;
        let expected = response.content_length().map(|len| len as usize);
        let started = Instant::now();
        let before = RECEIVED.load(Ordering::Relaxed);
        if let Some(Piece::Loading {
            bytes,
            total,
            since,
        }) = self.lock().pieces.get_mut(&key)
        {
            bytes.clear();
            bytes.reserve_exact(expected.unwrap_or(0).min(MAX_RESERVED_BYTES));
            *total = expected;
            *since = started;
        }
        let mut chunk = vec![0; CHUNK_BYTES];
        loop {
            let n = response.read(&mut chunk).map_err(|e| e.to_string())?;
            RECEIVED.fetch_add(n as u64, Ordering::Relaxed);
            let mut state = self.lock();
            let unwanted = state.closed || !state.wanted(key);
            let Some(Piece::Loading { bytes, .. }) = state.pieces.get_mut(&key) else {
                return Ok(None);
            };
            bytes.extend_from_slice(&chunk[..n]);
            let left = expected.map_or(usize::MAX, |total| total.saturating_sub(bytes.len()));
            if unwanted && left > FINISH_ANYWAY {
                return Ok(None);
            }
            if n > 0 {
                drop(state);
                self.changed.notify_all();
                continue;
            }
            if expected.is_some_and(|total| total != bytes.len()) {
                return Err("the segment was cut short".into());
            }
            let bytes = Arc::new(std::mem::take(bytes));
            state.pieces.insert(key, Piece::Held(bytes.clone()));
            drop(state);
            let seconds = started.elapsed().as_secs_f64();
            if bytes.len() >= METERED_BYTES && seconds > 0.0 {
                let received = RECEIVED.load(Ordering::Relaxed) - before;
                measured(received as f64 * BITS_PER_BYTE / seconds);
            }
            return Ok(Some(bytes));
        }
    }
}

static OPEN: Mutex<Vec<(String, Weak<Stream>)>> = Mutex::new(Vec::new());
static RECENT: Mutex<Vec<Arc<Stream>>> = Mutex::new(Vec::new());

fn forget_unused() {
    let unused: Vec<_> = {
        let mut recent = RECENT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recent
            .extract_if(.., |stream| Arc::strong_count(stream) == 1)
            .collect()
    };
    drop(unused);
}

pub(crate) struct Stream {
    inner: Arc<Inner>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.inner.lock().closed = true;
        self.inner.changed.notify_all();
    }
}

impl Stream {
    pub(crate) fn open(url: &str) -> Result<Option<Arc<Stream>>, String> {
        if !url.starts_with("http") || is_media_file(url) {
            return Ok(None);
        }
        if let Some(stream) = Stream::opened(url) {
            if stream.is_unsupported() {
                return Ok(None);
            }
            stream.inner.lock().forget_failures();
            return Ok(Some(stream));
        }
        let Some((from, text)) = retried(|| fetch_text(url))? else {
            return Ok(None);
        };
        let mut state = State::default();
        let (variants, audio) = if text.contains("#EXT-X-STREAM-INF") {
            parse_master(&from, &text)
        } else {
            let Ok(track) = parse_track(&from, &text) else {
                return Ok(None);
            };
            state.tracks.insert(0, Ok(Arc::new(track)));
            let only = Variant {
                height: 0,
                bandwidth: 0.0,
                url: from,
            };
            (vec![only], None)
        };
        if variants.is_empty() {
            return Ok(None);
        }
        let stream = Arc::new(Stream {
            inner: Arc::new(Inner {
                variants,
                audio,
                is_unsupported: AtomicBool::new(false),
                spool: Spool::new(),
                state: Mutex::new(state),
                changed: Condvar::new(),
            }),
        });
        let mut open = OPEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        open.retain(|(_, stream)| stream.strong_count() > 0);
        open.push((url.to_string(), Arc::downgrade(&stream)));
        drop(open);
        let mut recent = RECENT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recent.push(stream.clone());
        let oldest = (recent.len() > RETAINED).then(|| recent.remove(0));
        drop(recent);
        drop(oldest);
        Ok(Some(stream))
    }

    fn opened(url: &str) -> Option<Arc<Stream>> {
        let open = OPEN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        open.iter()
            .rev()
            .find(|(opened, _)| opened == url)
            .and_then(|(_, stream)| stream.upgrade())
    }

    pub(crate) fn variants(&self) -> &[Variant] {
        &self.inner.variants
    }

    pub(crate) fn audio_track(&self) -> Option<usize> {
        self.inner
            .audio
            .is_some()
            .then_some(self.inner.variants.len())
    }

    pub(crate) fn pick(&self, height: u32) -> usize {
        self.inner
            .variants
            .iter()
            .position(|variant| variant.height >= height)
            .unwrap_or(self.inner.variants.len() - 1)
    }

    pub(crate) fn track(&self, index: usize) -> Result<Arc<Track>, String> {
        let known = self.inner.lock().tracks.get(&index).cloned();
        known.unwrap_or_else(|| self.inner.fetch_track(index))
    }

    pub(crate) fn supported_track(&self, index: usize) -> Result<Option<Arc<Track>>, String> {
        let track = self.track(index);
        if self.is_unsupported() {
            return Ok(None);
        }
        track.map(Some)
    }

    fn is_unsupported(&self) -> bool {
        self.inner.is_unsupported.load(Ordering::Relaxed)
    }

    pub(crate) fn known_track(&self, index: usize) -> Option<Arc<Track>> {
        let mut state = self.inner.lock();
        if let Some(track) = state.tracks.get(&index) {
            return track.as_ref().ok().cloned();
        }
        if !state.wanted_tracks.contains(&index) {
            state.wanted_tracks.push(index);
            self.start_workers(&mut state, 1);
            drop(state);
            self.inner.changed.notify_all();
        }
        None
    }

    fn start_workers(&self, state: &mut State, tasks: usize) {
        let missing = tasks
            .saturating_sub(state.idle)
            .min(WORKERS - state.workers);
        for _ in 0..missing {
            let inner = self.inner.clone();
            let started = std::thread::Builder::new()
                .name("video-download".into())
                .spawn(move || inner.work());
            if started.is_ok() {
                state.workers += 1;
            }
        }
    }

    pub(crate) fn want(&self, owner: u64, wants: Vec<Want>) {
        let mut state = self.inner.lock();
        let at = state.wants.iter().position(|(id, _)| *id == owner);
        match at {
            Some(at) => state.wants[at].1 = wants,
            None => state.wants.push((owner, wants)),
        }
        state.drop_held();
        let missing = state
            .wants
            .iter()
            .flat_map(|(_, wants)| wants)
            .filter(|want| !state.pieces.contains_key(&want.key))
            .count();
        self.start_workers(&mut state, missing);
        drop(state);
        self.inner.changed.notify_all();
    }

    pub(crate) fn unwant(&self, owner: u64) {
        let mut state = self.inner.lock();
        state.wants.retain(|(id, _)| *id != owner);
        state.drop_held();
    }

    pub(crate) fn is_whole(&self, key: Key) -> bool {
        self.inner
            .lock()
            .pieces
            .get(&key)
            .is_some_and(Piece::is_whole)
    }

    pub(crate) fn retry(&self, key: Key) {
        let mut state = self.inner.lock();
        if matches!(state.pieces.get(&key), Some(Piece::Failed(_))) {
            state.pieces.remove(&key);
            drop(state);
            self.inner.changed.notify_all();
        }
    }

    pub(crate) fn is_started(&self, key: Key) -> bool {
        self.inner.lock().pieces.contains_key(&key)
    }

    pub(crate) fn failure(&self, key: Key) -> Option<String> {
        match self.inner.lock().pieces.get(&key) {
            Some(Piece::Failed(error)) => Some(error.clone()),
            _ => None,
        }
    }

    pub(crate) fn loaded(&self, key: Key) -> f64 {
        match self.inner.lock().pieces.get(&key) {
            Some(piece) if piece.is_whole() => 1.0,
            Some(Piece::Loading {
                bytes,
                total: Some(total),
                ..
            }) if *total > 0 => bytes.len() as f64 / *total as f64,
            _ => 0.0,
        }
    }

    pub(crate) fn time_left(&self, key: Key) -> Option<(f64, f64)> {
        match self.inner.lock().pieces.get(&key) {
            Some(Piece::Loading {
                bytes,
                total: Some(total),
                since,
            }) if since.elapsed() >= RATE_SAMPLE && !bytes.is_empty() => {
                let rate = bytes.len() as f64 / since.elapsed().as_secs_f64();
                Some((
                    (total.saturating_sub(bytes.len())) as f64 / rate,
                    rate * BITS_PER_BYTE,
                ))
            }
            _ => None,
        }
    }

    pub(crate) fn poke(&self) {
        drop(self.inner.lock());
        self.inner.changed.notify_all();
    }

    pub(crate) fn wait(&self, timeout: Duration) {
        let state = self.inner.lock();
        let _ = self.inner.changed.wait_timeout(state, timeout);
    }

    pub(crate) fn reader(
        &self,
        track: usize,
        piece: usize,
        next: impl FnMut(usize) -> bool + Send + 'static,
        give_up: impl FnMut() -> bool + Send + 'static,
    ) -> Reader {
        let first = self
            .inner
            .lock()
            .tracks
            .get(&track)
            .and_then(|track| Some(track.as_ref().ok()?.first_piece()))
            .unwrap_or(1);
        Reader {
            inner: self.inner.clone(),
            track,
            piece: if first == 0 { 0 } else { piece },
            start: piece,
            offset: 0,
            next: Box::new(next),
            give_up: Box::new(give_up),
        }
    }
}

impl State {
    fn forget_failures(&mut self) {
        self.tracks.retain(|_, track| track.is_ok());
        self.pieces
            .retain(|_, piece| !matches!(piece, Piece::Failed(_)));
    }

    fn drop_held(&mut self) {
        let wants = std::mem::take(&mut self.wants);
        self.pieces.retain(|key, piece| {
            !matches!(piece, Piece::Held(_))
                || key.1 == 0
                || wants
                    .iter()
                    .any(|(_, wants)| wants.iter().any(|want| want.key == *key))
        });
        self.wants = wants;
    }
}

pub(crate) struct Reader {
    inner: Arc<Inner>,
    track: usize,
    piece: usize,
    start: usize,
    offset: usize,
    next: Box<dyn FnMut(usize) -> bool + Send>,
    give_up: Box<dyn FnMut() -> bool + Send>,
}

enum Found {
    Copied(usize),
    Spooled(u64, usize),
    End,
    Wait,
}

impl Reader {
    fn look(&self, state: &State, buffer: &mut [u8]) -> io::Result<Found> {
        let from = |bytes: &[u8], buffer: &mut [u8]| {
            let rest = &bytes[self.offset.min(bytes.len())..];
            let n = rest.len().min(buffer.len());
            buffer[..n].copy_from_slice(&rest[..n]);
            n
        };
        Ok(match state.pieces.get(&(self.track, self.piece)) {
            Some(Piece::Loading { bytes, .. }) => match from(bytes, buffer) {
                0 => Found::Wait,
                n => Found::Copied(n),
            },
            Some(Piece::Held(bytes)) => match from(bytes, buffer) {
                0 => Found::End,
                n => Found::Copied(n),
            },
            Some(Piece::Spooled { len, .. }) if self.offset >= *len => Found::End,
            Some(Piece::Spooled { at, len }) => Found::Spooled(
                at + self.offset as u64,
                (len - self.offset).min(buffer.len()),
            ),
            Some(Piece::Failed(error)) => return Err(io::Error::other(error.clone())),
            None => Found::Wait,
        })
    }
}

impl Read for Reader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let inner = self.inner.clone();
        let mut state = inner.lock();
        loop {
            match self.look(&state, buffer)? {
                Found::Copied(n) => {
                    self.offset += n;
                    return Ok(n);
                }
                Found::Spooled(at, len) => {
                    drop(state);
                    let n = inner.spool.read(&mut buffer[..len], at)?;
                    if n == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    self.offset += n;
                    return Ok(n);
                }
                Found::End => {
                    drop(state);
                    let next = match self.piece {
                        0 => self.start,
                        piece if (self.next)(piece + 1) => piece + 1,
                        _ => return Ok(0),
                    };
                    (self.piece, self.offset) = (next, 0);
                    state = inner.lock();
                }
                Found::Wait => {
                    drop(state);
                    if (self.give_up)() {
                        return Err(io::Error::other("interrupted"));
                    }
                    state = inner.lock();
                    if matches!(self.look(&state, buffer)?, Found::Wait) {
                        state = inner
                            .changed
                            .wait_timeout(state, GIVE_UP_CHECK)
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};

    const MASTER: &str = "#EXTM3U\n#EXT-X-VERSION:7\n\
        #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"audio\",NAME=\"A, B\",URI=\"audio.m3u8\"\n\
        #EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=1,BANDWIDTH=5800000,CODECS=\"avc1.640029,mp4a.40.2\",RESOLUTION=1920x1080,AUDIO=\"audio\"\n\
        high.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=640x360,AUDIO=\"audio\"\n\
        low.m3u8?t=1\n";
    const TRACK: &str = "#EXTM3U\n#EXT-X-TARGETDURATION:3\n#EXT-X-MAP:URI=\"d/init.m4s\"\n\
        #EXTINF:3,\nd/1.m4s\n#EXTINF:3,\nd/2.m4s\n#EXTINF:1.5,\nd/3.m4s\n#EXT-X-ENDLIST\n";

    #[test]
    fn reads_a_master_playlist() {
        let (variants, audio) = parse_master("https://host/a/master.m3u8?t=5", MASTER);
        assert_eq!(audio.as_deref(), Some("https://host/a/audio.m3u8"));
        let read: Vec<_> = variants
            .iter()
            .map(|v| (v.height, v.bandwidth, v.url.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (360, 1_000_000.0, "https://host/a/low.m3u8?t=1"),
                (1080, 5_800_000.0, "https://host/a/high.m3u8"),
            ]
        );
    }

    #[test]
    fn finds_the_segment_at_a_time() {
        let track = parse_track("https://host/a/high.m3u8", TRACK).unwrap();
        assert_eq!(track.duration(), 7.5);
        assert_eq!(track.url(0), Some("https://host/a/d/init.m4s"));
        assert_eq!(track.url(3), Some("https://host/a/d/3.m4s"));
        for (time, segment) in [
            (-1.0, 0),
            (0.0, 0),
            (2.99, 0),
            (3.0, 1),
            (6.2, 2),
            (99.0, 2),
        ] {
            assert_eq!(track.segment_at(time), segment, "{time}");
        }
    }

    #[test]
    fn leaves_other_playlists_to_ffmpeg() {
        let live = TRACK.replace("#EXT-X-ENDLIST\n", "");
        let locked = TRACK.replace("#EXT-X-MAP", "#EXT-X-KEY:METHOD=AES-128\n#EXT-X-MAP");
        let ranges = TRACK.replace("d/1.m4s", "#EXT-X-BYTERANGE:5@0\nd/1.m4s");
        for text in [live, locked, ranges] {
            assert!(parse_track("https://host/a.m3u8", &text).is_err());
        }
    }

    #[test]
    fn leaves_unsupported_child_playlists_to_ffmpeg() {
        let server = Server::start("", 0);
        let url = format!("{}/ranged.m3u8", server.url);
        let stream = Stream::open(&url).unwrap().unwrap();
        assert!(stream.supported_track(0).unwrap().is_some());
        let audio = stream.audio_track().unwrap();
        assert!(stream.supported_track(audio).unwrap().is_none());
        assert!(Stream::open(&url).unwrap().is_none());
        assert_eq!(server.count("/ranged.m3u8"), 1);
    }

    #[test]
    fn a_playlist_that_cannot_be_downloaded_is_an_error() {
        let server = Server::start("/audio.m3u8", usize::MAX);
        let url = format!("{}/master.m3u8", server.url);
        let stream = Stream::open(&url).unwrap().unwrap();
        let audio = stream.audio_track().unwrap();
        assert!(stream.supported_track(audio).is_err());
        assert!(Stream::open(&url).unwrap().is_some());
    }

    struct Server {
        url: String,
        requests: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        fn start(broken: &'static str, failures: usize) -> Server {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let requests: Arc<Mutex<Vec<String>>> = Arc::default();
            let log = requests.clone();
            std::thread::spawn(move || {
                for client in listener.incoming().flatten() {
                    let log = log.clone();
                    std::thread::spawn(move || serve(client, &log, broken, failures));
                }
            });
            Server { url, requests }
        }

        fn count(&self, path: &str) -> usize {
            let requests = self.requests.lock().unwrap();
            requests.iter().filter(|p| p.as_str() == path).count()
        }
    }

    fn body(path: &str) -> Vec<u8> {
        match path {
            "/master.m3u8" => MASTER.into(),
            "/ranged.m3u8" => MASTER.replace("audio.m3u8", "ranges.m3u8").into(),
            "/ranges.m3u8" => TRACK
                .replace("d/1.m4s", "#EXT-X-BYTERANGE:5@0\nd/1.m4s")
                .into(),
            "/high.m3u8" | "/low.m3u8?t=1" | "/audio.m3u8" => TRACK.into(),
            "/d/init.m4s" => b"init".to_vec(),
            _ => path.bytes().cycle().take(100_000).collect(),
        }
    }

    fn serve(client: TcpStream, log: &Mutex<Vec<String>>, broken: &str, failures: usize) {
        let mut writer = client.try_clone().unwrap();
        let mut lines = BufReader::new(client).lines();
        while let Some(Ok(request)) = lines.next() {
            let path = request.split(' ').nth(1).unwrap_or_default().to_string();
            while lines
                .next()
                .is_some_and(|line| line.is_ok_and(|l| !l.is_empty()))
            {}
            let seen = {
                let mut log = log.lock().unwrap();
                log.push(path.clone());
                log.iter().filter(|p| **p == path).count()
            };
            let (status, body) = if path == broken && seen <= failures {
                ("500 Broken", Vec::new())
            } else {
                ("200 OK", body(&path))
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            if writer.write_all(head.as_bytes()).is_err() || writer.write_all(&body).is_err() {
                return;
            }
        }
    }

    fn want(track: usize, pieces: impl IntoIterator<Item = usize>) -> Vec<Want> {
        pieces
            .into_iter()
            .map(|piece| Want {
                key: (track, piece),
                priority: Priority::Now,
            })
            .collect()
    }

    fn read(stream: &Stream, from: usize, to: usize) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        stream
            .reader(1, from, move |piece| piece <= to, || false)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    #[test]
    fn segments_are_downloaded_once() {
        let server = Server::start("", 0);
        let url = format!("{}/master.m3u8", server.url);
        let stream = Stream::open(&url).unwrap().unwrap();
        let again = Stream::open(&url).unwrap().unwrap();
        assert!(Arc::ptr_eq(&stream, &again));
        assert_eq!(stream.audio_track(), Some(2));
        assert_eq!(stream.pick(240), 0);
        assert_eq!(stream.pick(1080), 1);
        stream.track(1).unwrap();
        stream.want(1, want(1, 0..4));
        let expected: Vec<u8> = ["/d/init.m4s", "/d/1.m4s", "/d/2.m4s", "/d/3.m4s"]
            .into_iter()
            .flat_map(body)
            .collect();
        assert_eq!(read(&stream, 1, 3).unwrap(), expected);
        let mut later = body("/d/init.m4s");
        later.extend(body("/d/3.m4s"));
        assert_eq!(read(&stream, 3, 3).unwrap(), later);
        assert_eq!(read(&stream, 1, 3).unwrap(), expected);
        for path in ["/master.m3u8", "/d/init.m4s", "/d/1.m4s", "/d/3.m4s"] {
            assert_eq!(server.count(path), 1, "{path}");
        }
    }

    #[test]
    fn a_failed_segment_is_tried_again() {
        let server = Server::start("/d/2.m4s", 2);
        let stream = Stream::open(&format!("{}/master.m3u8", server.url))
            .unwrap()
            .unwrap();
        stream.track(1).unwrap();
        stream.want(1, want(1, 0..3));
        assert_eq!(read(&stream, 2, 2).unwrap().len(), 100_004);
        assert_eq!(server.count("/d/2.m4s"), 3);
    }

    #[test]
    fn a_segment_that_keeps_failing_is_an_error() {
        let server = Server::start("/d/2.m4s", 3);
        let stream = Stream::open(&format!("{}/master.m3u8", server.url))
            .unwrap()
            .unwrap();
        stream.track(1).unwrap();
        stream.want(1, want(1, 0..3));
        assert!(read(&stream, 2, 2).is_err());
        assert!(stream.failure((1, 2)).is_some());
        stream.retry((1, 2));
        stream.want(1, want(1, 0..3));
        assert_eq!(read(&stream, 2, 2).unwrap().len(), 100_004);
    }

    #[test]
    fn previews_end_when_their_start_keeps_failing() {
        let server = Server::start("/d/init.m4s", usize::MAX);
        let storyboard = crate::video::Storyboard::open(format!("{}/master.m3u8", server.url));
        let started = Instant::now();
        while !storyboard.finished() {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn reading_stops_when_told_to() {
        let server = Server::start("", 0);
        let stream = Stream::open(&format!("{}/master.m3u8", server.url))
            .unwrap()
            .unwrap();
        stream.track(1).unwrap();
        let mut reader = stream.reader(1, 1, |_| true, || true);
        assert!(reader.read(&mut [0; 16]).is_err());
    }

    #[test]
    fn urgent_pieces_go_first() {
        let mut state = State::default();
        let piece = |n, priority| Want {
            key: (0, n),
            priority,
        };
        let loading = |total| Piece::Loading {
            bytes: Vec::new(),
            total,
            since: Instant::now(),
        };
        let next = |state: &State| match state.next_task() {
            Some(Task::Piece(want)) => Some(want.key.1),
            _ => None,
        };
        state.wants = vec![
            (1, vec![piece(5, Priority::Preview)]),
            (2, vec![piece(2, Priority::Next), piece(1, Priority::Now)]),
        ];
        assert_eq!(next(&state), Some(1));
        state.active.push(piece(1, Priority::Now));
        state.pieces.insert((0, 1), loading(Some(TAIL * 4)));
        assert_eq!(next(&state), Some(5));
        state.active.push(piece(5, Priority::Preview));
        state.pieces.insert((0, 5), loading(None));
        assert_eq!(next(&state), None);
        state.pieces.insert((0, 1), loading(Some(TAIL)));
        assert_eq!(next(&state), Some(2));
    }
}
