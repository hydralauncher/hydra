use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use hydra_overlay_host::protocol::SessionId;
use hydra_overlay_host::{
    HOOK_LIBRARY, HOOK_LIBRARY_X86, InjectError, OffsetTable, PendingLoad, ProcessState,
    StagingError, Ticket, inspect, inspect_x86, is_x86, stage, start_remote_load,
    start_remote_load_x86,
};

use super::model::ProcessId;
use super::snapshot::Process;

const TRANSIENT_FIRST: Duration = Duration::from_secs(2);
const TRANSIENT_LONGEST: Duration = Duration::from_secs(60);
const DENIED_FIRST: Duration = Duration::from_secs(30);
const DENIED_LONGEST: Duration = Duration::from_secs(600);
const MAX_BACKOFF_EXPONENT: u32 = 10;
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);
const EARLY_GRACE: Duration = Duration::from_secs(5);

pub(crate) struct Flavor {
    library: &'static str,
    inspect: fn(u32, &str) -> Result<ProcessState, InjectError>,
    start: fn(u32, &Path) -> Result<PendingLoad, InjectError>,
    staged: Mutex<Option<PathBuf>>,
}

pub(crate) static X64: Flavor = Flavor {
    library: HOOK_LIBRARY,
    inspect,
    start: start_remote_load,
    staged: Mutex::new(None),
};
static X86: Flavor = Flavor {
    library: HOOK_LIBRARY_X86,
    inspect: inspect_x86,
    start: start_remote_load_x86,
    staged: Mutex::new(None),
};

impl Flavor {
    fn of(pid: u32) -> Result<&'static Self, InjectError> {
        Ok(if is_x86(pid)? { &X86 } else { &X64 })
    }

    pub(crate) fn staged(&self) -> Result<PathBuf, StagingError> {
        let mut staged = self.staged.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(path) = staged.as_ref().filter(|path| path.is_file()) {
            return Ok(path.clone());
        }
        let path = stage(self.library)?;
        *staged = Some(path.clone());
        Ok(path)
    }

    fn state(&self, pid: u32) -> Result<ProcessState, InjectError> {
        (self.inspect)(pid, self.library)
    }

    fn load(&self, pid: u32) -> Result<PendingLoad, InjectError> {
        (self.start)(pid, &self.staged()?)
    }
}

pub(crate) enum Event {
    Loaded,
    PendingTimeout,
    Unsupported,
    Denied,
    Failed(String),
}

enum State {
    Unknown,
    Queued(Instant),
    Pending {
        load: PendingLoad,
        since: Instant,
        warned: bool,
    },
    Loaded,
    Unsupported,
    Waiting {
        until: Instant,
        status: super::InjectionStatus,
    },
}

struct Tracked {
    id: ProcessId,
    state: State,
    attempts: u32,
    last_failure: Option<String>,
}

#[derive(Default)]
pub(crate) struct Injector {
    tracked: HashMap<u32, Tracked>,
    tickets: HashMap<u32, Ticket>,
}

impl Injector {
    pub(crate) fn adopt(&mut self, pid: u32, ticket: Ticket, queued: bool) {
        self.tickets.insert(pid, ticket);
        if queued {
            self.tracked.insert(
                pid,
                Tracked {
                    id: ProcessId { pid, start_time: 0 },
                    state: State::Queued(Instant::now()),
                    last_failure: None,
                    attempts: 0,
                },
            );
        }
    }

    pub(crate) fn status(&self, pid: u32) -> super::InjectionStatus {
        use super::InjectionStatus;
        match self.tracked.get(&pid).map(|tracked| &tracked.state) {
            None => InjectionStatus::NotNeeded,
            Some(State::Unknown) => InjectionStatus::Waiting,
            Some(State::Queued(_) | State::Pending { .. }) => InjectionStatus::Pending,
            Some(State::Loaded) => InjectionStatus::Injected,
            Some(State::Unsupported) => InjectionStatus::Unsupported,
            Some(State::Waiting { status, .. }) => *status,
        }
    }

    pub(crate) fn forget_missing(&mut self, alive: impl Fn(u32) -> bool) {
        self.tracked.retain(|pid, _| alive(*pid));
        self.tickets.retain(|pid, _| alive(*pid));
    }

    pub(crate) fn ensure(
        &mut self,
        process: &Process,
        session: SessionId,
        now: Instant,
    ) -> Option<Event> {
        let pid = process.id.pid;
        self.ensure_ticket(pid, session);
        let tracked = self.tracked.entry(pid).or_insert_with(|| Tracked {
            id: process.id,
            state: State::Unknown,
            last_failure: None,
            attempts: 0,
        });
        if tracked.id.start_time == 0 {
            tracked.id = process.id;
        }
        if tracked.id != process.id {
            *tracked = Tracked {
                id: process.id,
                state: State::Unknown,
                last_failure: None,
                attempts: 0,
            };
        }
        let has_ticket = self.tickets.contains_key(&pid);
        advance(tracked, has_ticket, now)
    }

    fn ensure_ticket(&mut self, pid: u32, session: SessionId) {
        if self.tickets.contains_key(&pid) {
            return;
        }
        if let Ok(ticket) = Ticket::publish(pid, session, &OffsetTable::shared()) {
            self.tickets.insert(pid, ticket);
        }
    }
}

fn finish_load(tracked: &mut Tracked, now: Instant) -> Option<Event> {
    match Flavor::of(tracked.id.pid).and_then(|flavor| flavor.state(tracked.id.pid)) {
        Ok(state) if state.loaded => {
            tracked.state = State::Loaded;
            tracked.last_failure = None;
            tracked.attempts = 0;
            Some(Event::Loaded)
        }
        Ok(_) => fail(tracked, InjectError::LoadRefused, now),
        Err(error) => fail(tracked, error, now),
    }
}

fn advance(tracked: &mut Tracked, has_ticket: bool, now: Instant) -> Option<Event> {
    match &mut tracked.state {
        State::Loaded | State::Unsupported => return None,
        State::Waiting { until, .. } if now < *until => return None,
        State::Pending {
            load,
            since,
            warned,
        } => {
            if load.poll().is_some() {
                return finish_load(tracked, now);
            }
            if !*warned && now.duration_since(*since) >= LOAD_TIMEOUT {
                *warned = true;
                return Some(Event::PendingTimeout);
            }
            return None;
        }
        _ => {}
    }
    let queued_at = match tracked.state {
        State::Queued(at) => Some(at),
        _ => None,
    };
    let pid = tracked.id.pid;
    let flavor = match Flavor::of(pid) {
        Ok(flavor) => flavor,
        Err(error) => return fail(tracked, error, now),
    };
    let inspected = flavor.state(pid);
    let state = match inspected {
        Ok(state) if state.loaded => {
            let first = !matches!(tracked.state, State::Loaded);
            tracked.state = State::Loaded;
            tracked.last_failure = None;
            tracked.attempts = 0;
            return first.then_some(Event::Loaded);
        }
        Ok(state) => state,
        Err(error) => return fail(tracked, error, now),
    };
    if !state.ready || queued_at.is_some_and(|at| now.duration_since(at) < EARLY_GRACE) {
        return None;
    }
    if !has_ticket {
        return fail(tracked, InjectError::NotReady, now);
    }
    match flavor.load(pid) {
        Ok(load) => {
            tracked.state = State::Pending {
                load,
                since: now,
                warned: false,
            };
            None
        }
        Err(error) => fail(tracked, error, now),
    }
}

fn fail(tracked: &mut Tracked, error: InjectError, now: Instant) -> Option<Event> {
    tracked.attempts = tracked.attempts.saturating_add(1);
    let attempts = tracked.attempts;
    let status = match error {
        InjectError::Denied => super::InjectionStatus::Denied,
        InjectError::LoadRefused => super::InjectionStatus::Refused,
        _ => super::InjectionStatus::Waiting,
    };
    let (denied, first, longest) = match error {
        InjectError::Unsupported => {
            tracked.state = State::Unsupported;
            return Some(Event::Unsupported);
        }
        InjectError::Denied => (true, DENIED_FIRST, DENIED_LONGEST),
        _ => (false, TRANSIENT_FIRST, TRANSIENT_LONGEST),
    };
    let delay = first
        .saturating_mul(1u32 << (attempts - 1).min(MAX_BACKOFF_EXPONENT))
        .min(longest);
    tracked.state = State::Waiting {
        until: now + delay,
        status,
    };
    let message = error.to_string();
    if denied {
        let announce = attempts == 1;
        return announce.then_some(Event::Denied);
    }
    if tracked.last_failure.as_deref() == Some(message.as_str()) {
        return None;
    }
    tracked.last_failure = Some(message.clone());
    Some(Event::Failed(message))
}
