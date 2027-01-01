//! One file over several connections.
//!
//! Each connection takes a range of the file ([`Segments`]), and how many run
//! follows the speed they reach and what the server allows ([`Connections`]).
//! A connection that fails, stalls or is refused goes on alone, or ends, while
//! the others keep downloading; the attempt fails only when none is left.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::Response;
use reqwest::header::{HeaderMap, HeaderValue};
use tokio::task::{JoinHandle, JoinSet, spawn_blocking};
use tokio::time::{MissedTickBehavior, timeout};
use tokio_util::sync::CancellationToken;

use super::{
    BeforeComplete, Fail, HttpDownloader, INITIAL_RETRY_DELAY_MS, MAX_PARALLEL_CONNECTIONS,
    MAX_RETRY_AFTER, MAX_SAFE_INTEGER, MAX_STATUS_RETRY_ATTEMPTS, STALL_TIMEOUT, header,
    is_retryable, is_retryable_status, parse_retry_after, range_total, strong_validator,
};
use crate::connections::Connections;
use crate::range_state::{self, RangeState, SavedRange};
use crate::segments::Segments;
use crate::throttle::Throttle;

/// A connection writes this much at once, which keeps the file in few pieces.
const BLOCK: usize = 4 * 1024 * 1024;
const SPARE_BLOCKS: usize = 2;
/// A slow connection writes what it has after this.
const BLOCK_AGE: Duration = Duration::from_secs(10);
/// A connection's speed is the one of this long ago until now.
const SPEED_WINDOW: Duration = Duration::from_secs(2);
/// Seconds a speed is measured over at least, so a tiny range gives no huge one.
const SHORTEST_MEASURE: f64 = 0.001;
/// HTTP statuses that mean too many connections or too much traffic.
const LIMIT_STATUSES: [u16; 3] = [429, 503, 509];
const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(1);
/// New connections start this far apart.
const TICK: Duration = Duration::from_millis(250);
/// A silent connection is replaced after this, while others receive data.
const STALLED_ALONE: Duration = Duration::from_secs(10);
const FAILURES_IN_A_ROW: u32 = 3;
/// A connection that is slow for this many [`SPEED_WINDOW`]s makes room for a
/// new one, which may reach a better server or route.
const SLOW_WINDOWS: u32 = 2;
/// Slow connections replaced in one file: some servers are just uneven.
const MOST_REPLACED: u32 = 6;
/// A connection that got this far before it failed was a good one.
const GOOD_PROGRESS: u64 = 4 * 1024 * 1024;
const FIRST_RETRY_MS: u64 = 500;
/// A server may count a connection this long after it closed.
const CLOSING: Duration = Duration::from_secs(3);

pub(super) struct ParallelRanges {
    pub url: String,
    pub headers: HeaderMap,
    /// The answer to the request for the first range
    pub first: Response,
    pub file: PathBuf,
    pub start_byte: u64,
    pub total: u64,
    pub range_size: u64,
    pub resource_id: Option<String>,
    /// The most connections at once
    pub connections: usize,
    /// The most requests
    pub max_ranges: usize,
    pub token: CancellationToken,
    pub throttle: Arc<Throttle>,
    pub before_complete: Option<BeforeComplete>,
}

struct Shared {
    state: Mutex<RangeState>,
    file: Arc<File>,
    path: PathBuf,
    segments: Mutex<Segments>,
    crew: Mutex<Crew>,
    first: Mutex<Option<(Response, SavedRange)>>,
    url: String,
    headers: HeaderMap,
    validator: String,
    total: u64,
    token: CancellationToken,
    throttle: Arc<Throttle>,
    spares: Mutex<Vec<Vec<u8>>>,
}

/// The connections of a download.
struct Crew {
    connections: Connections,
    /// In the order they started
    running: Vec<usize>,
    /// Those that wait for the server's answer
    asking: usize,
    /// Those whose range the server is sending
    receiving: usize,
    /// When one last closed before its range ended
    closed: Option<Instant>,
    /// The server asked for no requests until then
    quiet_until: Option<Instant>,
    /// Slow connections that made room for a new one
    replaced: u32,
}

impl Crew {
    /// Whether a slow connection may make room for a new one.
    fn replace_one(&mut self) -> bool {
        let may = self.replaced < MOST_REPLACED;
        self.replaced += u32::from(may);
        may
    }
}

/// Counts a connection while it runs.
struct Member<'a> {
    shared: &'a Shared,
    connection: usize,
}

impl Member<'_> {
    /// Takes this connection out when the download now wants fewer. The newest
    /// goes first: the others have reached their speed.
    fn leave_if_newest(&self) -> bool {
        let mut crew = self.shared.crew.lock().unwrap();
        let extra = crew.running.len() > crew.connections.wanted()
            && crew.running.last() == Some(&self.connection);
        if extra {
            crew.running.pop();
        }
        extra
    }

    /// The same for a connection that failed: it is no loss.
    fn leave_if_extra(&self) -> bool {
        let mut crew = self.shared.crew.lock().unwrap();
        let extra = crew.running.len() > crew.connections.wanted();
        if extra {
            crew.running.retain(|running| *running != self.connection);
        }
        extra
    }
}

impl Drop for Member<'_> {
    fn drop(&mut self) {
        let mut crew = self.shared.crew.lock().unwrap();
        crew.running.retain(|running| *running != self.connection);
    }
}

/// Counts a request: while it waits for its answer, then while it receives.
struct Request<'a> {
    shared: &'a Shared,
    answered: bool,
    /// The whole body was read, so its connection stays open
    finished: bool,
}

impl<'a> Request<'a> {
    fn new(shared: &'a Shared) -> Self {
        shared.crew.lock().unwrap().asking += 1;
        Request {
            shared,
            answered: false,
            finished: false,
        }
    }

    fn answered(&mut self) {
        let mut crew = self.shared.crew.lock().unwrap();
        crew.asking -= 1;
        crew.receiving += 1;
        self.answered = true;
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        let mut crew = self.shared.crew.lock().unwrap();
        if self.answered {
            crew.receiving -= 1;
            if !self.finished {
                crew.closed = Some(Instant::now());
            }
        } else {
            crew.asking -= 1;
        }
    }
}

/// Collects a connection's bytes and writes each block while the next one
/// arrives.
struct Writer {
    shared: Arc<Shared>,
    block: Vec<u8>,
    /// Where `block` belongs in the file
    offset: u64,
    since: Instant,
    /// The previous block
    writing: Option<JoinHandle<io::Result<()>>>,
}

impl Writer {
    fn new(shared: Arc<Shared>) -> Self {
        Writer {
            shared,
            block: Vec::new(),
            offset: 0,
            since: Instant::now(),
            writing: None,
        }
    }

    /// `bytes` belong at `offset`, right after the previous ones.
    async fn push(&mut self, mut bytes: &[u8], mut offset: u64) -> Result<(), Fail> {
        while !bytes.is_empty() {
            if self.block.is_empty() {
                self.offset = offset;
                self.since = Instant::now();
            }
            let length = self.block.len();
            let (fitting, rest) = bytes.split_at(bytes.len().min(BLOCK - length));
            let needed = length + fitting.len();
            if self.block.capacity() < needed {
                let capacity = (self.block.capacity() * 2).clamp(needed, BLOCK);
                self.block.reserve_exact(capacity - length);
            }
            self.block.extend_from_slice(fitting);
            if self.block.len() == BLOCK || self.since.elapsed() >= BLOCK_AGE {
                self.write().await?;
            }
            offset += fitting.len() as u64;
            bytes = rest;
        }
        Ok(())
    }

    async fn write(&mut self) -> Result<(), Fail> {
        self.wait().await?;
        if self.block.is_empty() {
            return Ok(());
        }
        let block = std::mem::replace(&mut self.block, self.shared.spare_block());
        let (shared, offset) = (self.shared.clone(), self.offset);
        self.writing = Some(spawn_blocking(move || {
            write_at(&shared.file, &block, offset)?;
            let end = offset + block.len() as u64;
            range_state::mark_saved(&mut shared.state.lock().unwrap(), offset, end);
            shared.keep_spare(block);
            Ok(())
        }));
        Ok(())
    }

    async fn wait(&mut self) -> Result<(), Fail> {
        if let Some(writing) = self.writing.take() {
            let written = writing.await.map_err(|e| Fail::Other(e.to_string()))?;
            written.map_err(|_| Fail::other("Could not write the downloaded byte range"))?;
        }
        Ok(())
    }

    /// Everything received is in the file after this.
    async fn finish(&mut self) -> Result<(), Fail> {
        self.write().await?;
        self.wait().await
    }
}

enum Ended {
    Range,
    /// The download wants fewer connections.
    Extra,
}

impl Shared {
    fn spare_block(&self) -> Vec<u8> {
        self.spares.lock().unwrap().pop().unwrap_or_default()
    }

    fn keep_spare(&self, mut block: Vec<u8>) {
        block.clear();
        let mut spares = self.spares.lock().unwrap();
        if spares.len() < SPARE_BLOCKS {
            spares.push(block);
        }
    }

    /// fsync the file, then save the ranges written so far.
    async fn persist(&self) -> Result<(), Fail> {
        let snapshot = self.state.lock().unwrap().clone();
        let file = self.file.clone();
        spawn_blocking(move || file.sync_data())
            .await
            .map_err(|e| Fail::Other(e.to_string()))?
            .map_err(|e| Fail::Other(e.to_string()))?;
        range_state::save(&self.path, &snapshot).map_err(Fail::Other)
    }

    fn is_complete(&self) -> bool {
        range_state::missing(&self.state.lock().unwrap()).is_empty()
    }

    /// The bytes left of `connection`'s range.
    fn left(&self, connection: usize) -> u64 {
        self.segments.lock().unwrap().left(connection)
    }

    /// Whether more than one connection receives data now.
    fn several_receive(&self) -> bool {
        self.crew.lock().unwrap().receiving > 1
    }

    /// Waits as long as the server asked for.
    async fn wait_for_quiet(&self) -> Result<(), Fail> {
        loop {
            let until = self.crew.lock().unwrap().quiet_until;
            let delay = until.map_or(Duration::ZERO, |at| {
                at.saturating_duration_since(Instant::now())
            });
            if delay.is_zero() {
                return Ok(());
            }
            self.pause(delay).await?;
        }
    }

    async fn pause(&self, delay: Duration) -> Result<(), Fail> {
        tokio::select! {
            _ = tokio::time::sleep(delay) => Ok(()),
            _ = self.token.cancelled() => Err(Fail::Aborted),
        }
    }
}

impl HttpDownloader {
    /// Ok(false): the requests ran out before the file was complete.
    pub(super) async fn download_parallel_ranges(&self, job: ParallelRanges) -> Result<bool, Fail> {
        let Some(validator) = strong_validator(&job.first) else {
            return Err(Fail::RangeUnsupported(
                "The download server did not provide a byte-range validator".into(),
            ));
        };
        let saved = range_state::read(&job.file).map_err(Fail::Other)?;
        let resource = range_state::resource_id(job.resource_id.as_deref());
        if let Some(saved) = saved.as_ref()
            && (saved.total != job.total
                || saved.validator != validator
                || saved.resource_id != resource)
        {
            return Err(Fail::other(
                "The download resource changed. Keeping the saved partial file.",
            ));
        }
        if job.range_size == 0
            || job.range_size > MAX_SAFE_INTEGER
            || job.connections == 0
            || job.connections > MAX_PARALLEL_CONNECTIONS
            || job.max_ranges == 0
        {
            return Err(Fail::other("Invalid parallel download limits"));
        }
        let state = saved.unwrap_or(RangeState {
            version: 1,
            total: job.total,
            validator: validator.clone(),
            resource_id: resource,
            ranges: if job.start_byte > 0 {
                vec![[0, job.start_byte]]
            } else {
                Vec::new()
            },
        });
        let file = open(&job.file).map_err(|e| Fail::Other(e.to_string()))?;
        let sparse = set_sparse(&file, true);
        let missing = range_state::missing(&state);
        // what the request for the first range asked for
        let first = missing
            .first()
            .map(|[start, end]| [*start, start.saturating_add(job.range_size).min(*end)]);
        let shared = Arc::new(Shared {
            spares: Mutex::default(),
            segments: Mutex::new(Segments::new(
                missing,
                job.range_size,
                sparse,
                job.max_ranges,
            )),
            crew: Mutex::new(Crew {
                connections: Connections::new(&job.url, job.connections, Instant::now()),
                running: Vec::new(),
                asking: 0,
                receiving: 0,
                closed: None,
                quiet_until: None,
                replaced: 0,
            }),
            state: Mutex::new(state),
            file: Arc::new(file),
            path: job.file.clone(),
            first: Mutex::new(first.map(|range| (job.first, range))),
            url: job.url,
            headers: job.headers,
            validator,
            total: job.total,
            token: job.token,
            throttle: job.throttle,
        });
        let result = self.run_connections(&shared).await;
        let persisted = shared.persist().await;
        result?;
        persisted?;
        if !shared.is_complete() {
            return Ok(false);
        }
        if sparse {
            set_sparse(&shared.file, false);
        }
        if let Some(hook) = job.before_complete {
            hook(&job.file).map_err(Fail::Other)?;
        }
        range_state::remove(&job.file);
        Ok(true)
    }

    async fn run_connections(&self, shared: &Arc<Shared>) -> Result<(), Fail> {
        shared.persist().await?;
        let mut tasks = JoinSet::new();
        let mut next = 0;
        let mut start_one = |tasks: &mut JoinSet<Result<(), Fail>>| {
            let (this, shared, connection) = (self.clone(), shared.clone(), next);
            shared.crew.lock().unwrap().running.push(connection);
            next += 1;
            tasks.spawn(async move { this.run_connection(&shared, connection).await });
        };
        let wanted = shared.crew.lock().unwrap().connections.wanted();
        for _ in 0..wanted {
            start_one(&mut tasks);
        }
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut last_checkpoint = Instant::now();
        let mut first_error = None;
        while !tasks.is_empty() {
            tokio::select! {
                Some(joined) = tasks.join_next() => {
                    let outcome = joined.unwrap_or_else(|e| Err(Fail::Other(e.to_string())));
                    if let Err(error) = outcome && first_error.is_none() {
                        // the other connections stop too
                        shared.token.cancel();
                        first_error = Some(error);
                    }
                }
                _ = tick.tick(), if !shared.token.is_cancelled() => {
                    let bytes = self.lock().attempt_bytes_received;
                    let has_work = {
                        let mut segments = shared.segments.lock().unwrap();
                        segments.set_limited(shared.throttle.is_limited());
                        segments.has_work(Instant::now())
                    };
                    let more = {
                        let mut crew = shared.crew.lock().unwrap();
                        let running = crew.running.len();
                        let before = crew.connections.wanted();
                        crew.connections.update(Instant::now(), bytes, running, has_work);
                        let wanted = crew.connections.wanted();
                        if wanted != before {
                            log::info!("[JsHttpDownloader] {wanted} connections instead of {before}");
                        }
                        has_work && running < wanted
                    };
                    if more {
                        start_one(&mut tasks);
                    }
                    if last_checkpoint.elapsed() >= CHECKPOINT_INTERVAL {
                        last_checkpoint = Instant::now();
                        if let Err(error) = shared.persist().await {
                            shared.token.cancel();
                            first_error.get_or_insert(error);
                        }
                    }
                }
            }
        }
        match first_error {
            Some(error) => Err(error),
            None if shared.token.is_cancelled() => Err(Fail::Aborted),
            None => Ok(()),
        }
    }

    /// One connection: range after range until none is left. An error ends the
    /// whole attempt.
    async fn run_connection(&self, shared: &Arc<Shared>, connection: usize) -> Result<(), Fail> {
        let member = Member { shared, connection };
        let mut writer = Writer::new(shared.clone());
        let mut speed = None;
        let mut failures = 0;
        let mut refusals = 0;
        loop {
            if shared.token.is_cancelled() {
                return Err(Fail::Aborted);
            }
            let (response, range) = {
                // locked until the range is reserved, or another connection
                // could take the range that `first` already answers
                let mut first = shared.first.lock().unwrap();
                let mut segments = shared.segments.lock().unwrap();
                match first.take() {
                    Some((response, range)) if segments.take_exact(connection, range) => {
                        (Some(response), range)
                    }
                    _ => match segments.take(connection, speed, Instant::now()) {
                        Some(range) => (None, range),
                        None => return Ok(()),
                    },
                }
            };
            let mut received = 0;
            let result = self
                .run_range(
                    &member,
                    range,
                    response,
                    &mut received,
                    &mut writer,
                    &mut speed,
                )
                .await;
            writer.finish().await?;
            shared.segments.lock().unwrap().release(connection);
            if received >= GOOD_PROGRESS {
                failures = 0;
            }
            let error = match result {
                Ok(Ended::Range) => {
                    (failures, refusals) = (0, 0);
                    continue;
                }
                Ok(Ended::Extra) => return Ok(()),
                Err(error) => error,
            };
            let now = Instant::now();
            let retry_after = match &error {
                Fail::RangeStatus { retry_after, .. } => {
                    parse_retry_after(retry_after.as_deref()).map(|d| d.min(MAX_RETRY_AFTER))
                }
                _ => None,
            };
            let (receiving, others, closing) = {
                let mut crew = shared.crew.lock().unwrap();
                if let Some(delay) = retry_after {
                    crew.quiet_until = crew.quiet_until.max(Some(now + delay));
                }
                (
                    crew.receiving > 0,
                    crew.receiving + crew.asking,
                    crew.closed.is_some_and(|at| now - at < CLOSING),
                )
            };
            match &error {
                Fail::RangeStatus { code, .. } if closing && refusals == 0 => {
                    refusals += 1;
                    log::info!(
                        "[JsHttpDownloader] Connection refused (HTTP {code}) while another closes"
                    );
                    shared.pause(CLOSING).await?;
                }
                Fail::RangeStatus { code, .. } if receiving => {
                    log::info!(
                        "[JsHttpDownloader] Connection refused (HTTP {code}); going on with {others}"
                    );
                    let is_limit = LIMIT_STATUSES.contains(code);
                    let mut crew = shared.crew.lock().unwrap();
                    crew.connections.refused(others, is_limit, now);
                }
                Fail::RangeStatus { code, .. }
                    if is_retryable_status(*code) && refusals < MAX_STATUS_RETRY_ATTEMPTS =>
                {
                    shared.crew.lock().unwrap().connections.lost(others, now);
                    if member.leave_if_extra() {
                        return Ok(());
                    }
                    let backoff = Duration::from_millis(INITIAL_RETRY_DELAY_MS << refusals);
                    refusals += 1;
                    let delay = retry_after.map_or(backoff, |d| d.max(backoff));
                    log::info!(
                        "[JsHttpDownloader] Connection refused (HTTP {code}). Retry {refusals}/{MAX_STATUS_RETRY_ATTEMPTS} in {}ms",
                        delay.as_millis()
                    );
                    shared.pause(delay).await?;
                }
                Fail::RangeUnsupported(_) if receiving => {
                    let mut crew = shared.crew.lock().unwrap();
                    crew.connections.refused(others, false, now);
                }
                error if !matches!(error, Fail::RangeUnsupported(_)) && is_retryable(error) => {
                    failures += 1;
                    log::info!(
                        "[JsHttpDownloader] Connection failed ({}) after {received} bytes; {others} others go on",
                        error.message()
                    );
                    if failures < FAILURES_IN_A_ROW {
                        let delay =
                            Duration::from_millis(FIRST_RETRY_MS << failures.saturating_sub(1));
                        shared.pause(delay).await?;
                    } else if receiving {
                        shared.crew.lock().unwrap().connections.lost(others, now);
                    } else {
                        return Err(error.clone());
                    }
                }
                _ => return Err(error),
            }
            if member.leave_if_extra() {
                return Ok(());
            }
        }
    }

    /// Receives a range. `writer` may still hold its last bytes afterwards.
    #[allow(clippy::too_many_arguments)]
    async fn run_range(
        &self,
        member: &Member<'_>,
        [start, end]: SavedRange,
        response: Option<Response>,
        received: &mut u64,
        writer: &mut Writer,
        speed: &mut Option<f64>,
    ) -> Result<Ended, Fail> {
        let Member { shared, connection } = *member;
        if response.is_none() {
            shared.wait_for_quiet().await?;
        }
        let mut request = Request::new(shared);
        let mut response = match response {
            Some(response) => response,
            None => self.request_range(shared, start, end).await?,
        };
        if range_total(&response, start, end - 1) != Some(shared.total)
            || strong_validator(&response).as_deref() != Some(shared.validator.as_str())
        {
            if response.status().as_u16() >= 400 {
                return Err(Fail::RangeStatus {
                    code: response.status().as_u16(),
                    retry_after: header(&response, "retry-after").map(str::to_string),
                });
            }
            return Err(Fail::RangeUnsupported(
                "The download server stopped serving matching byte ranges".into(),
            ));
        }
        request.answered();
        let began = Instant::now();
        let mut window = (began, 0);
        let mut slow_windows = 0;
        loop {
            let offset = start + *received;
            let waiting = Instant::now();
            let chunk = loop {
                let patience = if shared.several_receive() {
                    STALLED_ALONE
                } else {
                    STALL_TIMEOUT
                };
                tokio::select! {
                    chunk = timeout(TICK, response.chunk()) => match chunk {
                        Ok(chunk) => break chunk.map_err(super::network)?,
                        Err(_) if waiting.elapsed() >= patience => {
                            return Err(Fail::Retryable("no data from the connection".into()));
                        }
                        // another connection took over the rest of the range
                        Err(_) if offset < end && shared.left(connection) == 0 => {
                            return Ok(Ended::Range);
                        }
                        Err(_) => {}
                    },
                    _ = shared.token.cancelled() => return Err(Fail::Aborted),
                }
            };
            let Some(chunk) = chunk else {
                // the whole body was read, so the connection serves the next range
                if offset == end {
                    request.finished = true;
                    if window.0 == began {
                        *speed = Some(
                            *received as f64 / began.elapsed().as_secs_f64().max(SHORTEST_MEASURE),
                        );
                    }
                    return Ok(Ended::Range);
                }
                return Err(Fail::Retryable(
                    "Byte range ended before its expected size".into(),
                ));
            };
            if offset + chunk.len() as u64 > end {
                return Err(Fail::RangeUnsupported(
                    "The server sent more data than the requested byte range".into(),
                ));
            }
            if !self.lock().is_paused {
                shared.throttle.wait(chunk.len(), &shared.token).await;
            }
            if shared.token.is_cancelled() {
                return Err(Fail::Aborted);
            }
            let (since, before) = window;
            let measured = since.elapsed() >= SPEED_WINDOW;
            if measured {
                *speed = Some((*received - before) as f64 / since.elapsed().as_secs_f64());
                window = (Instant::now(), *received);
            }
            // less when another connection took the end of the range
            let mine = shared.segments.lock().unwrap().claim(
                connection,
                chunk.len() as u64,
                *speed,
                Instant::now(),
            );
            writer.push(&chunk[..mine as usize], offset).await?;
            *received += mine;
            {
                let mut s = self.lock();
                s.url_refresh_attempted = false;
                s.attempt_bytes_received += mine;
                s.bytes_downloaded += mine;
                s.is_reconnecting = false;
                s.update_speed();
            }
            let left = shared.left(connection);
            if left == 0 && start + *received < end {
                return Ok(Ended::Range);
            }
            if left > 0 && member.leave_if_newest() {
                return Ok(Ended::Extra);
            }
            if measured {
                let now = Instant::now();
                let slow = shared.segments.lock().unwrap().is_slow(connection, now);
                slow_windows = if slow { slow_windows + 1 } else { 0 };
                if slow_windows >= SLOW_WINDOWS && shared.crew.lock().unwrap().replace_one() {
                    log::info!("[JsHttpDownloader] Replacing a slow connection");
                    *speed = None;
                    return Ok(Ended::Range);
                }
            }
        }
    }

    async fn request_range(&self, shared: &Shared, start: u64, end: u64) -> Result<Response, Fail> {
        let value =
            |text: &str| HeaderValue::from_str(text).map_err(|e| Fail::Other(e.to_string()));
        let mut headers = shared.headers.clone();
        headers.insert("range", value(&format!("bytes={start}-{}", end - 1))?);
        headers.insert("if-range", value(&shared.validator)?);
        let request = self.inner.client.get(&shared.url).headers(headers).send();
        tokio::select! {
            response = timeout(STALL_TIMEOUT, request) => match response {
                Ok(response) => response.map_err(super::network),
                Err(_) => Err(Fail::Retryable("no answer from the server".into())),
            },
            _ = shared.token.cancelled() => Err(Fail::Aborted),
        }
    }
}

/// Windows gives each block of a sparse file one place on the disk only when
/// it writes the block at once, so not through the cache.
#[cfg(windows)]
fn open(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_WRITE_THROUGH;
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_WRITE_THROUGH)
        .open(path)
}

#[cfg(not(windows))]
fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(path)
}

#[cfg(windows)]
fn write_at(file: &File, mut bytes: &[u8], mut offset: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !bytes.is_empty() {
        let written = file.seek_write(bytes, offset)?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
        offset += written as u64;
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_at(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.write_all_at(bytes, offset)
}

/// Windows fills a file with zeros up to a write past its end, which doubles
/// the writes of a file that several connections fill at once. A sparse file
/// has none of that. Returns whether writes past the end are cheap.
#[cfg(windows)]
fn set_sparse(file: &File, sparse: bool) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::{FILE_SET_SPARSE_BUFFER, FSCTL_SET_SPARSE};
    let input = FILE_SET_SPARSE_BUFFER { SetSparse: sparse };
    let mut returned = 0;
    // SAFETY: the handle is open for writing and `input` outlives the call
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            std::ptr::from_ref(&input).cast(),
            size_of::<FILE_SET_SPARSE_BUFFER>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        ) != 0
    }
}

#[cfg(not(windows))]
fn set_sparse(_: &File, _: bool) -> bool {
    true
}
