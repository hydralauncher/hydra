//! While a managed launch's game process is observed, its playtime goes to
//! Epic's library service in whole 60-second intervals (the rest when the
//! session ends). A submitted interval is never replayed: Epic's writes are
//! additive.
//!
//! `HYDRA_EPIC_DRY_RUN=1` logs the intervals instead of sending them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::cancel::Cancel;
use crate::error::{EpicError, Result};
use crate::session::{Context, SessionProvider};
use crate::sources::{EPIC_PLAYTIME_ORIGIN, client};

const REPORT_INTERVAL_SECONDS: i64 = 60;
const OBSERVATION_GAP: Duration = Duration::from_secs(10);
const MAX_PENDING: usize = 2;
const TIMEOUT: Duration = Duration::from_secs(15);

pub trait PlaytimeHost: Send + Sync {
    fn provider(&self) -> &SessionProvider;
    fn current(&self, context: &Context) -> bool;
    /// A confirmed write: refresh the game's Epic playtime.
    fn confirmed(&self, object_id: &str, context: &Context);
    fn error(&self, object_id: &str, code: &str);
}

#[derive(Clone, Copy)]
struct Segment {
    utc: i64,
    monotonic: Instant,
    observed: Instant,
    cursor: i64,
}

#[derive(Default)]
struct State {
    segment: Option<Segment>,
    last_end: i64,
    closed: bool,
    pending: usize,
}

pub struct PlaySession {
    pub object_id: String,
    pub context: Context,
    pub artifact_id: String,
    cancel: Cancel,
    state: Mutex<State>,
    tail: Mutex<()>,
}

pub struct PlaytimeReporter {
    host: Arc<dyn PlaytimeHost>,
    machine_id: String,
    sessions: Mutex<Vec<Arc<PlaySession>>>,
    suspended: AtomicBool,
    draining: AtomicBool,
    dry_run: bool,
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_default()
}

impl PlaytimeReporter {
    pub fn new(host: Arc<dyn PlaytimeHost>) -> Arc<Self> {
        Arc::new(PlaytimeReporter {
            host,
            machine_id: uuid::Uuid::new_v4().to_string(),
            sessions: Mutex::new(Vec::new()),
            suspended: AtomicBool::new(false),
            draining: AtomicBool::new(false),
            dry_run: crate::runtime::dry_run(),
        })
    }

    pub fn begin(
        self: &Arc<Self>,
        object_id: &str,
        context: &Context,
        artifact_id: &str,
    ) -> Arc<PlaySession> {
        let session = Arc::new(PlaySession {
            object_id: object_id.to_string(),
            context: context.clone(),
            artifact_id: artifact_id.to_string(),
            cancel: Cancel::new(),
            state: Mutex::new(State::default()),
            tail: Mutex::new(()),
        });
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(session.clone());
        self.observe(&session);
        session
    }

    pub fn observe(self: &Arc<Self>, session: &Arc<PlaySession>) {
        if self.draining.load(Ordering::SeqCst)
            || session
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .closed
        {
            return;
        }
        if self.suspended.load(Ordering::SeqCst) || !self.host.current(&session.context) {
            self.interrupt(session);
            return;
        }
        let now = Instant::now();
        let gap = {
            let state = session.state.lock().unwrap_or_else(|e| e.into_inner());
            state.segment.is_some_and(|s| {
                now < s.observed || now.duration_since(s.observed) > OBSERVATION_GAP
            })
        };
        if gap {
            self.interrupt(session);
        }
        {
            let mut state = session.state.lock().unwrap_or_else(|e| e.into_inner());
            match state.segment.as_mut() {
                Some(segment) => segment.observed = now,
                None => {
                    let utc = crate::time::now_ms() / 1000 * 1000;
                    // A backwards clock change must not overlap submitted intervals.
                    if utc < state.last_end {
                        return;
                    }
                    state.segment = Some(Segment {
                        utc,
                        monotonic: now,
                        observed: now,
                        cursor: 0,
                    });
                }
            }
        }
        self.flush(session, true);
    }

    pub fn interrupt(self: &Arc<Self>, session: &Arc<PlaySession>) {
        self.flush(session, false);
        session
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .segment = None;
    }

    pub fn interrupt_all(self: &Arc<Self>) {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for session in sessions {
            self.interrupt(&session);
        }
    }

    pub fn suspend(self: &Arc<Self>) {
        self.suspended.store(true, Ordering::SeqCst);
        self.interrupt_all();
    }

    pub fn resume(&self) {
        self.suspended.store(false, Ordering::SeqCst);
    }

    pub fn finish(self: &Arc<Self>, session: &Arc<PlaySession>) {
        {
            let mut state = session.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.closed {
                return;
            }
            state.closed = true;
        }
        self.interrupt(session);
        self.forget_if_idle(session);
    }

    pub fn discard(&self, session: &Arc<PlaySession>) {
        {
            let mut state = session.state.lock().unwrap_or_else(|e| e.into_inner());
            state.closed = true;
            state.segment = None;
        }
        session.cancel.cancel();
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|s| !Arc::ptr_eq(s, session));
    }

    /// invalidate(): an account or link change drops every session.
    pub fn invalidate(&self) {
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for session in sessions {
            self.discard(&session);
        }
    }

    /// The quit didn't happen.
    pub fn restore_after_failed_shutdown(&self) {
        self.draining.store(false, Ordering::SeqCst);
    }

    /// drain(): flush what was observed before quitting.
    pub fn drain(self: &Arc<Self>) {
        self.draining.store(true, Ordering::SeqCst);
        let sessions = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for session in &sessions {
            self.finish(session);
        }
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline
            && sessions
                .iter()
                .any(|s| s.state.lock().unwrap_or_else(|e| e.into_inner()).pending > 0)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.invalidate();
    }

    fn forget_if_idle(&self, session: &Arc<PlaySession>) {
        let state = session.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.closed && state.pending == 0 {
            drop(state);
            self.sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|s| !Arc::ptr_eq(s, session));
        }
    }

    fn flush(self: &Arc<Self>, session: &Arc<PlaySession>, full_only: bool) {
        loop {
            let interval = {
                let mut state = session.state.lock().unwrap_or_else(|e| e.into_inner());
                let Some(segment) = state.segment.as_mut() else {
                    return;
                };
                let end = segment.observed.duration_since(segment.monotonic).as_secs() as i64;
                if end <= segment.cursor {
                    return;
                }
                let seconds = REPORT_INTERVAL_SECONDS.min(end - segment.cursor);
                if full_only && seconds < REPORT_INTERVAL_SECONDS {
                    return;
                }
                let start = segment.utc + segment.cursor * 1000;
                segment.cursor += seconds;
                let end_time = segment.utc + segment.cursor * 1000;
                state.last_end = end_time;
                if state.pending >= MAX_PENDING {
                    None
                } else {
                    state.pending += 1;
                    Some((start, end_time))
                }
            };
            let Some((start, end)) = interval else {
                self.host.error(&session.object_id, "operation-in-progress");
                continue;
            };
            let (this, session) = (self.clone(), session.clone());
            std::thread::spawn(move || {
                let _tail = session.tail.lock().unwrap_or_else(|e| e.into_inner());
                this.send(&session, start, end);
                session
                    .state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .pending -= 1;
                this.forget_if_idle(&session);
            });
        }
    }

    fn send(&self, session: &PlaySession, start: i64, end: i64) {
        let cancel = session.cancel.with_timeout(TIMEOUT);
        match self.put(session, start, end, &cancel) {
            Ok(()) => {
                if !cancel.is_cancelled() && self.host.current(&session.context) {
                    self.host.confirmed(&session.object_id, &session.context);
                }
            }
            Err(error) => {
                if !session.cancel.is_cancelled() {
                    let code = if cancel.is_cancelled() {
                        "timeout"
                    } else {
                        error.code()
                    };
                    self.host.error(&session.object_id, code);
                }
            }
        }
    }

    fn assert_current(&self, session: &PlaySession, cancel: &Cancel) -> Result<()> {
        cancel.check()?;
        if !self.host.current(&session.context) {
            return Err(EpicError::new("stale-connection"));
        }
        Ok(())
    }

    fn put(&self, session: &PlaySession, start: i64, end: i64, cancel: &Cancel) -> Result<()> {
        self.assert_current(session, cancel)?;
        let current = || self.host.current(&session.context);
        let provider = self.host.provider();
        let payload = json!({
            "playtimeAddList": [{
                "machineId": self.machine_id,
                "artifactId": session.artifact_id,
                "startTime": iso(start),
                "endTime": iso(end),
                "startSegment": true,
                "endSegment": true,
            }]
        });
        let url = format!(
            "{EPIC_PLAYTIME_ORIGIN}/library/api/public/playtime/account/{}/bulk",
            session.context.connection.epic_account_id
        );
        if self.dry_run {
            eprintln!("[epic] dry run: skipped PUT {url} {payload}");
            return Ok(());
        }
        let mut token = provider.token(&session.context, cancel, &current, false)?;
        for attempt in 0..2 {
            self.assert_current(session, cancel)?;
            let response = client()
                .put(&url)
                .bearer_auth(&token)
                .json(&payload)
                .timeout(TIMEOUT)
                .send()
                .map_err(|_| EpicError::new("network"))?;
            let status = response.status().as_u16();
            if response.status().is_success() {
                return Ok(());
            }
            if status == 401 && attempt == 0 {
                self.assert_current(session, cancel)?;
                token = provider.token(&session.context, cancel, &current, true)?;
                continue;
            }
            return Err(EpicError::new(match status {
                401 => "session-expired",
                403 => "source-permission",
                429 => "rate-limit",
                _ => "api-unavailable",
            }));
        }
        Err(EpicError::new("session-expired"))
    }
}
