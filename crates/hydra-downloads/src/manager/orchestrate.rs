//! The debrid side of the queue: downloads waiting for a debrid service to
//! prepare their files ("awaiting debrid"), the readiness poll that starts
//! them (debridAutoResume within a 5-minute window), Real-Debrid magnets
//! prepared in the background, "add to queue", queue positions and the
//! paused list order.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hydra_core::repacks::Downloader;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::resolve::{downloader_of, text};
use super::{Event, Manager, now_ms};
use crate::debrid::torbox::is_passing;
use crate::errors::{DlError, DlResult, is_debrid_pending};
use crate::layout::{self, Download};

const DEBRID_PREPARATION_WINDOW_MS: f64 = 5.0 * 60.0 * 1000.0;
/// TorBox downloads a hoster's whole file before it serves it.
const WEB_PREPARATION_WINDOW_MS: f64 = 3.0 * 60.0 * 60.0 * 1000.0;

/// How long a download waits for its debrid service on its own.
fn preparation_window(download: &Download) -> f64 {
    let is_magnet = text(download, "uri").is_some_and(|uri| uri.starts_with("magnet:"));
    if downloader_of(download) == Some(Downloader::TorBox) && !is_magnet {
        WEB_PREPARATION_WINDOW_MS
    } else {
        DEBRID_PREPARATION_WINDOW_MS
    }
}
const DEBRID_READINESS_POLL: Duration = Duration::from_millis(5000);
const DEBRID_READINESS_WATCHER: Duration = Duration::from_millis(5000);

const DEBRID_FIELDS: [&str; 3] = [
    "debridQueueOnly",
    "debridQueuePosition",
    "debridPreparationDeadline",
];

/// The preparations in flight, by download.
#[derive(Default)]
pub(crate) struct Preparations {
    versions: HashMap<String, u64>,
    controllers: HashMap<String, (u64, CancellationToken)>,
    pending_background: HashMap<String, u64>,
    next_request: u64,
    last_poll: HashMap<String, Instant>,
    shutting_down: bool,
}

/// A preparation's handle: a signal, and whether it is still the newest.
#[derive(Clone)]
pub(crate) struct Preparation {
    key: String,
    version: u64,
    pub signal: CancellationToken,
}

fn flag(download: &Download, key: &str) -> bool {
    download.get(key).and_then(Value::as_bool) == Some(true)
}

fn clear_debrid(download: &mut Download) {
    for key in DEBRID_FIELDS {
        download.remove(key);
    }
}

impl Manager {
    fn preparations(&self) -> std::sync::MutexGuard<'_, Preparations> {
        self.preparations.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn invalidate_background_start(&self, key: &str) {
        let mut p = self.preparations();
        p.pending_background.remove(key);
        if let Some((_, token)) = p.controllers.remove(key) {
            token.cancel();
        }
        *p.versions.entry(key.to_string()).or_insert(0) += 1;
    }

    pub(crate) fn begin_preparation(&self, key: &str) -> DlResult<Preparation> {
        if self.preparations().shutting_down {
            return Err(DlError::Aborted);
        }
        self.invalidate_background_start(key);
        let mut p = self.preparations();
        let version = p.versions.get(key).copied().unwrap_or(0);
        let signal = CancellationToken::new();
        p.controllers
            .insert(key.to_string(), (version, signal.clone()));
        Ok(Preparation {
            key: key.to_string(),
            version,
            signal,
        })
    }

    pub(crate) fn has_current_version(&self, preparation: &Preparation) -> bool {
        self.preparations().versions.get(&preparation.key).copied() == Some(preparation.version)
    }

    pub(crate) fn is_current(&self, preparation: &Preparation) -> bool {
        !preparation.signal.is_cancelled() && self.has_current_version(preparation)
    }

    pub(crate) fn dispose(&self, preparation: &Preparation) {
        let mut p = self.preparations();
        if p.controllers
            .get(&preparation.key)
            .is_some_and(|(v, _)| *v == preparation.version)
        {
            p.controllers.remove(&preparation.key);
        }
    }

    /// Shutdown: every pending preparation stops.
    pub fn cancel_pending_debrid_preparations(&self) {
        let keys: Vec<String> = {
            let mut p = self.preparations();
            p.shutting_down = true;
            p.pending_background.clear();
            p.controllers.keys().cloned().collect()
        };
        for key in keys {
            self.invalidate_background_start(&key);
        }
        self.clear_reconnect_grace();
    }

    pub fn prepares_real_debrid_in_background(download: &Download) -> bool {
        downloader_of(download) == Some(Downloader::RealDebrid)
            && text(download, "uri").is_some_and(|u| u.starts_with("magnet:"))
    }

    pub(crate) fn validate_or_mark_pending(&self, download: &mut Download) -> DlResult<()> {
        let downloader = downloader_of(download);
        match self
            .runtime
            .block_on(self.validate_js_download(download, None))
        {
            Ok(()) => Ok(()),
            Err(error) if downloader.is_some_and(|d| is_debrid_pending(&error, d)) => {
                download.insert("awaitingDebrid".into(), json!(true));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    /// Paused at the front of the paused list while the service prepares it.
    pub(crate) fn save_awaiting(
        &self,
        download: &Download,
        is_current: &dyn Fn() -> bool,
    ) -> Option<Download> {
        if !is_current() {
            return None;
        }
        let mut next = download.clone();
        let keep_deadline = flag(download, "debridAutoResume")
            && download
                .get("debridPreparationDeadline")
                .and_then(Value::as_f64)
                .is_some_and(f64::is_finite);
        let deadline = if keep_deadline {
            download
                .get("debridPreparationDeadline")
                .cloned()
                .unwrap_or(Value::Null)
        } else {
            json!(now_ms() + preparation_window(download))
        };
        next.insert("awaitingDebrid".into(), json!(true));
        next.insert("debridAutoResume".into(), json!(true));
        next.insert("debridPreparationDeadline".into(), deadline);
        let next = layout::as_paused(next, "paused");
        layout::put(&self.db, &next);
        if !is_current() {
            return None;
        }
        let id = layout::id(download);
        let downloads = layout::all(&self.db);
        let state = layout::normalized(&self.db, &downloads);
        layout::set_queues(
            &self.db,
            &downloads,
            state.queue_order.into_iter().filter(|e| *e != id).collect(),
            layout::with_inserted_id(&state.paused_order, &id, Some(0)),
        );
        self.emit(Event::Updated);
        Some(next)
    }

    fn save_preparation_error(&self, download: &Download, is_current: &dyn Fn() -> bool) {
        if !is_current() {
            return;
        }
        let mut next = download.clone();
        next.insert("awaitingDebrid".into(), json!(false));
        next.insert("debridAutoResume".into(), json!(false));
        clear_debrid(&mut next);
        layout::put(&self.db, &layout::as_paused(next, "error"));
        if !is_current() {
            return;
        }
        layout::sync(&self.db, &layout::all(&self.db));
        self.emit(Event::Updated);
    }

    /// The window passed; it stays paused.
    fn expire_preparation(&self, download: &Download) {
        let Some(mut current) = layout::get(&self.db, &layout::id(download)) else {
            return;
        };
        if !flag(&current, "awaitingDebrid")
            || !flag(&current, "debridAutoResume")
            || layout::status(&current) != "paused"
            || current.get("debridPreparationDeadline") != download.get("debridPreparationDeadline")
        {
            return;
        }
        current.insert("queued".into(), json!(false));
        current.insert("debridAutoResume".into(), json!(false));
        clear_debrid(&mut current);
        layout::put(&self.db, &current);
        self.emit(Event::Updated);
    }

    pub(crate) fn is_awaiting_ready(
        &self,
        download: &mut Download,
        signal: Option<&CancellationToken>,
    ) -> DlResult<bool> {
        if !flag(download, "awaitingDebrid") {
            return Ok(true);
        }
        let downloader = downloader_of(download);
        if let Some(downloader) = downloader {
            self.assert_downloader_enabled(downloader)?;
        }
        let result = if Self::prepares_real_debrid_in_background(download) {
            self.runtime
                .block_on(self.prepare_real_debrid_download(download, signal))
        } else {
            self.runtime
                .block_on(self.validate_js_download(download, signal))
                .map(|()| true)
        };
        match result {
            Err(error) if downloader.is_some_and(|d| is_debrid_pending(&error, d)) => Ok(false),
            // it waits already: a moment without an answer doesn't end that
            Err(error) if downloader == Some(Downloader::TorBox) && is_passing(&error) => {
                log::warn!("[TorBox] Could not check a download: {error}");
                Ok(false)
            }
            other => other,
        }
    }

    fn prepare_real_debrid_for_queue(
        &self,
        download: &mut Download,
        is_current: &dyn Fn() -> bool,
        signal: Option<&CancellationToken>,
    ) -> DlResult<bool> {
        if !Self::prepares_real_debrid_in_background(download) {
            return Ok(true);
        }
        match self
            .runtime
            .block_on(self.prepare_real_debrid_download(download, signal))
        {
            Ok(true) => Ok(is_current()),
            Ok(false) => {
                if is_current() {
                    self.save_awaiting(download, is_current);
                }
                Ok(false)
            }
            Err(_) if !is_current() => Ok(false),
            Err(error) if is_debrid_pending(&error, Downloader::RealDebrid) => {
                self.save_awaiting(download, is_current);
                Ok(false)
            }
            Err(error) => {
                let mut failed = download.clone();
                failed.insert("status".into(), json!("error"));
                failed.insert("queued".into(), json!(false));
                failed.insert("awaitingDebrid".into(), json!(false));
                failed.insert("debridAutoResume".into(), json!(false));
                clear_debrid(&mut failed);
                layout::put(&self.db, &failed);
                self.emit(Event::Updated);
                Err(error)
            }
        }
    }

    /// Queues it, then starts the queue's head when nothing runs (Real-Debrid
    /// magnets are prepared first).
    pub(crate) fn start_prepared(
        self: &Arc<Self>,
        download: Download,
        preparation: Option<&Preparation>,
    ) -> DlResult<()> {
        let owned = match preparation {
            Some(_) => None,
            None => Some(self.begin_preparation(&layout::id(&download))?),
        };
        let Some(preparation) = preparation.or(owned.as_ref()) else {
            return Ok(());
        };
        let is_current = || self.is_current(preparation);
        let mut download = download;
        let result = (|| {
            if !self.prepare_real_debrid_for_queue(
                &mut download,
                &is_current,
                Some(&preparation.signal),
            )? {
                return Ok(());
            }
            let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
            if !is_current() {
                return Ok(());
            }
            let id = layout::id(&download);
            if let Some(current) = layout::get(&self.db, &id)
                && (layout::is_active_like(&current) || layout::is_terminal(&current))
            {
                return Ok(());
            }
            let queue_only = flag(&download, "debridQueueOnly");
            let position = download
                .get("debridQueuePosition")
                .and_then(Value::as_u64)
                .map(|p| p as usize);
            self.queue_download(download.clone(), position);
            if !is_current() {
                return Ok(());
            }
            // Read the slot after preparation and queue persistence.
            let result = if queue_only {
                Ok(())
            } else {
                self.activate_next_queued_checked()
            };
            self.emit(Event::Updated);
            result
        })();
        if let Some(owned) = owned.as_ref() {
            self.dispose(owned);
        }
        result
    }

    /// Real-Debrid magnets wait as "awaiting debrid" while Real-Debrid
    /// prepares them.
    pub(crate) fn prepare_and_start(self: &Arc<Self>, download: Download) -> DlResult<()> {
        let key = layout::id(&download);
        let request = {
            let mut p = self.preparations();
            if p.shutting_down {
                return Ok(());
            }
            p.next_request += 1;
            let request = p.next_request;
            p.pending_background.insert(key.clone(), request);
            request
        };
        // a background preparation
        let preparation = {
            let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
            let pending =
                self.preparations().pending_background.get(&key).copied() == Some(request);
            let current = layout::get(&self.db, &key);
            let busy = current
                .as_ref()
                .is_some_and(|c| layout::is_active_like(c) || layout::is_terminal(c));
            let preparation = if pending && !busy {
                let preparation = self.begin_preparation(&key)?;
                // Persist the waiting intent first, so completion and restart
                // can't pick an item whose files are still being prepared.
                self.save_awaiting(&download, &|| self.is_current(&preparation));
                Some(preparation)
            } else {
                None
            };
            let mut p = self.preparations();
            if p.pending_background.get(&key).copied() == Some(request) {
                p.pending_background.remove(&key);
            }
            preparation
        };
        let Some(preparation) = preparation else {
            return Ok(());
        };
        if !self.is_current(&preparation) {
            self.dispose(&preparation);
            return Ok(());
        }
        let result = self.start_prepared(download, Some(&preparation));
        self.dispose(&preparation);
        match result {
            Err(error) if self.is_current(&preparation) => Err(error),
            _ => Ok(()),
        }
    }

    /// "Add to queue": an idle queue stays manual, a running one continues.
    pub fn enqueue_prepared(self: &Arc<Self>, download: Download) {
        let mut queued = download.clone();
        queued.insert("debridQueueOnly".into(), json!(!self.has_active_download()));
        if flag(&download, "awaitingDebrid") {
            self.save_awaiting(&queued, &|| true);
        } else if Self::prepares_real_debrid_in_background(&download) {
            let this = self.clone();
            std::thread::spawn(move || {
                if let Err(error) = this.prepare_and_start(queued) {
                    log::error!("Failed to prepare queued download: {error}");
                }
            });
        } else {
            self.queue_download(download, None);
        }
        self.emit(Event::Updated);
    }

    fn activate_ready_debrid(
        self: &Arc<Self>,
        download: &Download,
        preparation: &Preparation,
    ) -> DlResult<()> {
        let is_current = || self.is_current(preparation);
        if !is_current() {
            return Ok(());
        }
        let id = layout::id(download);
        let Some(current) = layout::get(&self.db, &id) else {
            return Ok(());
        };
        if !is_current()
            || !flag(&current, "awaitingDebrid")
            || !flag(&current, "debridAutoResume")
            || current.get("uri") != download.get("uri")
        {
            return Ok(());
        }
        let mut ready = current.clone();
        if let Some(torrent) = download.get("realDebridTorrentId") {
            ready.insert("realDebridTorrentId".into(), torrent.clone());
        }
        ready.insert("awaitingDebrid".into(), json!(false));
        ready.insert("debridAutoResume".into(), json!(false));
        ready.remove("debridQueueOnly");
        ready.remove("debridPreparationDeadline");
        if flag(&current, "debridQueueOnly") {
            let position = ready
                .get("debridQueuePosition")
                .and_then(Value::as_u64)
                .map(|p| p as usize);
            self.queue_download(ready, position);
            self.emit(Event::Updated);
            return Ok(());
        }
        let downloads = layout::all(&self.db);
        if !is_current() {
            return Ok(());
        }
        let state = layout::normalized(&self.db, &downloads);
        if self.has_active_transfer(&downloads)
            || !layout::queued_in_order(&downloads, &state).is_empty()
        {
            let position = ready
                .get("debridQueuePosition")
                .and_then(Value::as_u64)
                .map(|p| p as usize);
            self.queue_download(ready, position);
            if !is_current() {
                return Ok(());
            }
            let result = self.activate_next_queued_checked();
            self.emit(Event::Updated);
            return result;
        }
        let activated = self.activate_download_checked(ready.clone())?;
        if activated.is_none() || !is_current() {
            return Ok(());
        }
        layout::remove(&self.db, &id, &layout::all(&self.db));
        self.emit(Event::Updated);
        Ok(())
    }

    fn awaiting_debrid(&self) -> Vec<Download> {
        let mut awaiting = self
            .awaiting_debrid
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let refreshed = awaiting.refresh(&self.db, |_, download: Value| {
            let Value::Object(download) = download else {
                return None;
            };
            let is_awaiting = layout::status(&download) == "paused"
                && flag(&download, "awaitingDebrid")
                && flag(&download, "debridAutoResume");
            is_awaiting.then_some(download)
        });
        if refreshed.is_err() {
            return Vec::new();
        }
        awaiting.entries().values().cloned().collect()
    }

    /// One readiness check per waiting download every 5 seconds, until its
    /// deadline.
    pub fn poll_awaiting_debrid(self: &Arc<Self>) {
        if self.preparations().shutting_down {
            return;
        }
        let now = now_ms();
        for download in self.awaiting_debrid() {
            let key = layout::id(&download);
            let deadline = download
                .get("debridPreparationDeadline")
                .and_then(Value::as_f64)
                .filter(|d| d.is_finite());
            let Some(deadline) = deadline.filter(|d| *d > now) else {
                self.invalidate_background_start(&key);
                self.expire_preparation(&download);
                continue;
            };
            {
                let mut p = self.preparations();
                let recent = p
                    .last_poll
                    .get(&key)
                    .is_some_and(|at| at.elapsed() < DEBRID_READINESS_POLL);
                // offline, the poll waits (its network error would turn the
                // waiting download into an error)
                if !self.is_online() || p.controllers.contains_key(&key) || recent {
                    continue;
                }
                p.last_poll.insert(key.clone(), Instant::now());
            }
            let Ok(preparation) = self.begin_preparation(&key) else {
                continue;
            };
            let this = self.clone();
            std::thread::Builder::new()
                .name("debrid-readiness".into())
                .spawn(move || this.run_readiness_poll(download, preparation, deadline - now))
                .ok();
        }
    }

    /// One readiness poll.
    fn run_readiness_poll(
        self: Arc<Self>,
        download: Download,
        preparation: Preparation,
        remaining_ms: f64,
    ) {
        let key = layout::id(&download);
        let downloader = downloader_of(&download);
        // The deadline also stops a provider call that ignores cancellation.
        let timer = {
            let signal = preparation.signal.clone();
            let wait = Duration::from_millis(remaining_ms.max(0.0) as u64);
            self.runtime.spawn(async move {
                tokio::time::sleep(wait).await;
                signal.cancel();
            })
        };
        let mut probe = download.clone();
        let result = self.is_awaiting_ready(&mut probe, Some(&preparation.signal));
        timer.abort();
        let outcome = (|| -> DlResult<()> {
            let ready = result?;
            if !self.is_current(&preparation) {
                return Ok(());
            }
            if !ready {
                let Some(mut current) = layout::get(&self.db, &key) else {
                    return Ok(());
                };
                if !self.is_current(&preparation) || !flag(&current, "debridAutoResume") {
                    return Ok(());
                }
                // Preparation can discover the cloud torrent ID before its files.
                if let Some(torrent) = probe.get("realDebridTorrentId") {
                    current.insert("realDebridTorrentId".into(), torrent.clone());
                }
                layout::put(&self.db, &current);
                return Ok(());
            }
            let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
            self.activate_ready_debrid(&probe, &preparation)
        })();
        if let Err(error) = outcome
            && self.has_current_version(&preparation)
        {
            if preparation.signal.is_cancelled() {
                self.expire_preparation(&download);
            } else if !downloader.is_some_and(|d| is_debrid_pending(&error, d)) {
                self.save_preparation_error(&download, &|| self.is_current(&preparation));
                self.emit(Event::Failed {
                    game_id: layout::id(&download),
                    error: match downloader {
                        Some(downloader) => crate::errors::describe(&error, downloader),
                        None => error.message(),
                    },
                });
                log::error!("Failed to prepare pending debrid download: {error}");
            }
        }
        self.dispose(&preparation);
    }

    /// The readiness watcher (every 5 seconds).
    pub fn spawn_debrid_watch_loop(self: &Arc<Self>) {
        let this = self.clone();
        std::thread::Builder::new()
            .name("debrid-watcher".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(DEBRID_READINESS_WATCHER);
                    this.poll_awaiting_debrid();
                }
            })
            .expect("debrid watcher");
    }

    /// A resume's readiness step: `Ok(None)` when the download is now waiting
    /// for its debrid service.
    pub(crate) fn ready_for_resume(
        &self,
        download: Download,
        strategy: &str,
        target: Option<usize>,
        preparation: &Preparation,
    ) -> DlResult<Option<Download>> {
        let mut resuming = download;
        resuming.insert("debridAutoResume".into(), json!(true));
        resuming.insert(
            "debridQueueOnly".into(),
            json!(strategy == "queue" && !self.has_active_download()),
        );
        match target.filter(|_| strategy == "queue") {
            Some(target) => resuming.insert("debridQueuePosition".into(), json!(target)),
            None => resuming.remove("debridQueuePosition"),
        };
        let deadline = now_ms() + preparation_window(&resuming);
        resuming.insert("debridPreparationDeadline".into(), json!(deadline));
        let is_current = || self.is_current(preparation);
        match self.is_awaiting_ready(&mut resuming, Some(&preparation.signal)) {
            Ok(true) => {}
            Ok(false) => {
                self.save_awaiting(&resuming, &is_current);
                return Ok(None);
            }
            Err(error) => {
                if is_current() {
                    self.save_preparation_error(&resuming, &is_current);
                    return Err(error);
                }
                return Ok(None);
            }
        }
        if !is_current() {
            return Ok(None);
        }
        resuming.insert("awaitingDebrid".into(), json!(false));
        Ok(Some(resuming))
    }

    // ---- queue order

    pub fn set_queue_position(&self, shop: &str, object_id: &str, target: usize) -> bool {
        let downloads = layout::all(&self.db);
        let state = layout::sync(&self.db, &downloads);
        let id = format!("{shop}:{object_id}");
        if !layout::queued_in_order(&downloads, &state)
            .iter()
            .any(|d| layout::id(d) == id)
        {
            return false;
        }
        layout::set_queues(
            &self.db,
            &downloads,
            layout::with_inserted_id(&state.queue_order, &id, Some(target)),
            state.paused_order,
        );
        self.emit(Event::Updated);
        true
    }

    pub fn set_paused_position(&self, shop: &str, object_id: &str, target: usize) -> bool {
        let downloads = layout::all(&self.db);
        let state = layout::sync(&self.db, &downloads);
        let id = format!("{shop}:{object_id}");
        if !layout::paused_in_order(&downloads, &state)
            .iter()
            .any(|d| layout::id(d) == id)
        {
            return false;
        }
        layout::set_queues(
            &self.db,
            &downloads,
            state.queue_order,
            layout::with_inserted_id(&state.paused_order, &id, Some(target)),
        );
        self.emit(Event::Updated);
        true
    }

    /// One step up or down the queue.
    pub fn move_in_queue(&self, shop: &str, object_id: &str, up: bool) -> bool {
        let downloads = layout::all(&self.db);
        let state = layout::record(&self.db);
        let id = format!("{shop}:{object_id}");
        let queued = layout::queued_in_order(&downloads, &state);
        let Some(current) = queued.iter().position(|d| layout::id(d) == id) else {
            return false;
        };
        let target = if up {
            current.saturating_sub(1)
        } else {
            current + 1
        };
        if up && current == 0 {
            // the first one stays at the front
            return self.set_queue_position(shop, object_id, 0);
        }
        self.set_queue_position(shop, object_id, target)
    }

    // ---- Big Picture's downloads page

    /// Big Picture's downloads page moving a download between the hero, the
    /// queue and the paused list.
    ///
    /// - A download waiting for its debrid service is resumed instead
    ///   (`"queue"` strategy for the queue, `"interruptActive"` for the
    ///   hero), outside the activation lock, as the Resume action does.
    ///   Moving it to the paused list is an ordinary move.
    /// - `Hero` runs under the activation lock: the other active download is
    ///   paused and queued, this one starts. If it now waits for its debrid
    ///   service, the interrupted one starts again (false). A start that
    ///   fails is an error, and the interrupted one stays queued.
    /// - `Queue` / `Paused` put it at `target` (the end when `None`). The
    ///   hero leaving the hero area starts the next queued download.
    /// - Pausing an active TorBox ZIP that cannot resume needs `confirmed`
    ///   (false otherwise, nothing changed).
    ///
    /// Blocks while a transfer pauses or starts: call it from a worker.
    pub fn move_download_placement(
        self: &Arc<Self>,
        shop: &str,
        object_id: &str,
        target_area: PlacementTarget,
        target: Option<usize>,
        confirmed: bool,
    ) -> DlResult<bool> {
        let id = format!("{shop}:{object_id}");
        if layout::get(&self.db, &id).is_some_and(|d| flag(&d, "awaitingDebrid"))
            && target_area != PlacementTarget::Paused
        {
            let strategy = match target_area {
                PlacementTarget::Queue => "queue",
                _ => "interruptActive",
            };
            return self.resume_checked(shop, object_id, strategy, target);
        }
        if target_area == PlacementTarget::Hero {
            let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
            return self.apply_download_placement(&id, target_area, target, confirmed);
        }
        self.apply_download_placement(&id, target_area, target, confirmed)
    }

    fn apply_download_placement(
        self: &Arc<Self>,
        id: &str,
        target_area: PlacementTarget,
        target: Option<usize>,
        confirmed: bool,
    ) -> DlResult<bool> {
        let Some(mut download) = layout::get(&self.db, id) else {
            return Ok(false);
        };
        if layout::is_completed_like(&download) || layout::status(&download) == "removed" {
            return Ok(false);
        }
        if flag(&download, "awaitingDebrid") && target_area != PlacementTarget::Paused {
            return Ok(false);
        }
        if target_area == PlacementTarget::Paused {
            if layout::is_active_like(&download)
                && !confirmed
                && self.requires_pause_confirmation(id)
            {
                return Ok(false);
            }
            self.invalidate_background_start(id);
            download.insert("debridAutoResume".into(), json!(false));
            clear_debrid(&mut download);
        }

        let downloads = layout::all(&self.db);
        let state = layout::sync(&self.db, &downloads);
        let current_active = downloads
            .iter()
            .find(|d| layout::is_active_like(d) && layout::id(d) != id)
            .cloned();
        let view = layout::big_picture_view(&downloads, &state);
        let is_hero = view.hero_id.as_deref() == Some(id);
        let queue_ids: Vec<String> = view.queue_ids.into_iter().filter(|e| e != id).collect();
        let paused_ids: Vec<String> = view.paused_ids.into_iter().filter(|e| e != id).collect();

        match target_area {
            PlacementTarget::Hero => {
                if let Some(active) = current_active.clone() {
                    self.pause_and_requeue(active);
                }
                if self.activate_download_checked(download)?.is_none() {
                    self.restore_interrupted(current_active);
                    return Ok(false);
                }
                layout::set_queues(&self.db, &layout::all(&self.db), queue_ids, paused_ids);
                self.emit(Event::Updated);
                Ok(true)
            }
            PlacementTarget::Queue => {
                // It queues the record read above, so the progress the pause
                // just saved is not kept (the partial file is).
                if is_hero && layout::is_active_like(&download) {
                    self.pause_runtime(id);
                    self.emit(Event::Progress(None));
                }
                layout::put(&self.db, &layout::as_queued(download));
                let downloads = layout::all(&self.db);
                layout::set_queues(
                    &self.db,
                    &downloads,
                    layout::with_inserted_id(&queue_ids, id, target),
                    paused_ids,
                );
                self.clear_queue_verify_attempt(id);
                if is_hero {
                    self.start_next_queued_without(id);
                } else {
                    self.emit(Event::Updated);
                }
                Ok(true)
            }
            PlacementTarget::Paused => {
                if is_hero && layout::is_active_like(&download) {
                    let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
                    self.pause_download(download, "paused", true);
                } else {
                    layout::put(&self.db, &layout::as_paused(download, "paused"));
                }
                layout::set_queues(
                    &self.db,
                    &layout::all(&self.db),
                    queue_ids,
                    layout::with_inserted_id(&paused_ids, id, target),
                );
                self.emit(Event::Updated);
                Ok(true)
            }
        }
    }

    /// The interrupted download goes to the front of the queue.
    fn pause_and_requeue(self: &Arc<Self>, download: Download) {
        let id = layout::id(&download);
        self.invalidate_background_start(&id);
        if layout::is_active_like(&download) {
            self.pause_runtime(&id);
            self.emit(Event::Progress(None));
        }
        let mut saved = layout::get(&self.db, &id).unwrap_or(download);
        saved.insert("debridAutoResume".into(), json!(false));
        clear_debrid(&mut saved);
        let queued = layout::as_queued(saved);
        layout::put(&self.db, &queued);
        self.queue_download(queued, Some(0));
        self.emit(Event::Updated);
    }

    fn restore_interrupted(self: &Arc<Self>, previous: Option<Download>) {
        let Some(previous) = previous else { return };
        let id = layout::id(&previous);
        match self.activate_download_checked(previous) {
            Ok(Some(_)) => {
                layout::remove(&self.db, &id, &layout::all(&self.db));
                self.emit(Event::Updated);
            }
            Ok(None) => {}
            Err(error) => {
                log::error!(
                    "[DownloadOrchestrator] Could not restore the interrupted download {error}"
                )
            }
        }
    }

    /// The next queued download other than the one that just left the hero
    /// area; if that one cannot start, the queue goes on as usual.
    fn start_next_queued_without(self: &Arc<Self>, id: &str) {
        let _activation = self.activation.lock().unwrap_or_else(|e| e.into_inner());
        let downloads: Vec<Download> = layout::all(&self.db)
            .into_iter()
            .filter(|d| layout::id(d) != id)
            .collect();
        if self.has_active_transfer(&downloads) {
            return;
        }
        let state = layout::normalize(&downloads, &layout::record(&self.db));
        let Some(next) = layout::next_queued(&downloads, &state) else {
            self.release_disk_hold();
            self.emit(Event::Updated);
            return;
        };
        self.release_disk_hold();
        if let Ok(Some(_)) = self.activate_download_checked(next) {
            self.emit(Event::Updated);
            return;
        }
        self.start_next_queued();
    }
}

/// Where `move_download_placement` moves a download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementTarget {
    Hero,
    Queue,
    Paused,
}
