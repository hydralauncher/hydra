use super::status_text::reason_text;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use hydra_overlay_host::protocol::reason;

use super::clock::tick_ms;
#[cfg(windows)]
use super::injector::{Event, Injector};
use super::membership::{Contention, classify};
use super::model::{Anchor, Phase, ProcessId};
use super::persist::{self, Persisted};
#[cfg(windows)]
use super::policy::Policy;
use super::registry::{self, SessionHandle};
#[cfg(windows)]
use super::snapshot::Process;
use super::snapshot::{Scanner, Snapshot};

const TICK: Duration = Duration::from_secs(1);
const LAYER_PREPARE_TIMEOUT: Duration = Duration::from_secs(2);
const LAYER_RETRY: Duration = Duration::from_secs(30);
const LAUNCH_CEILING: Duration = Duration::from_secs(30 * 60);
const LINGER_WINDOW: Duration = Duration::from_secs(90);
#[cfg(unix)]
const SLOT_SILENT_MS: u32 = 10_000;

pub(crate) enum Command {
    Prepare {
        lease: u64,
        key: String,
        anchor: Anchor,
        ready: Sender<Option<Arc<SessionHandle>>>,
    },
    Abort(u64),
    Track {
        lease: u64,
        handle: Arc<SessionHandle>,
        anchor: Anchor,
        root: Option<ProcessId>,
        #[cfg(windows)]
        early: Option<(hydra_overlay_host::Ticket, bool)>,
    },
    Restore(Arc<hydra_db::Db>),
}

static SENDER: OnceLock<Sender<Command>> = OnceLock::new();
static NEXT_LEASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(crate) fn prepare(key: &str, anchor: Anchor) -> Option<(u64, Arc<SessionHandle>)> {
    let lease = NEXT_LEASE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (ready, completion) = mpsc::channel();
    send(Command::Prepare {
        lease,
        key: key.to_string(),
        anchor,
        ready,
    });
    match completion.recv_timeout(LAYER_PREPARE_TIMEOUT) {
        Ok(Some(handle)) => Some((lease, handle)),
        Ok(None) => None,
        Err(_) => {
            send(Command::Abort(lease));
            log::warn!("Overlay registration did not finish before launch");
            None
        }
    }
}

pub(crate) fn send(command: Command) {
    let sender = SENDER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        let started = thread::Builder::new()
            .name("hydra-overlay-supervisor".into())
            .spawn(move || Supervisor::new(receiver).run());
        if let Err(error) = started {
            log::error!("The overlay supervisor did not start: {error}");
        }
        sender
    });
    let _ = sender.send(command);
}

#[derive(Default)]
struct Seen {
    drew: bool,
    error: u32,
}

struct Tracked {
    lease: u64,
    handle: Arc<SessionHandle>,
    anchor: Anchor,
    phase: Phase,
    since: Instant,
    known: HashSet<ProcessId>,
    #[cfg(windows)]
    injector: Injector,
    #[cfg(windows)]
    skipped: HashSet<(String, &'static str)>,
    seen: HashMap<u32, Seen>,
    #[cfg(unix)]
    roots_error: Option<String>,
}

impl Tracked {
    fn new(handle: Arc<SessionHandle>, anchor: Anchor, phase: Phase) -> Self {
        Self {
            lease: 0,
            handle,
            anchor,
            phase,
            since: Instant::now(),
            known: HashSet::new(),
            #[cfg(windows)]
            injector: Injector::default(),
            #[cfg(windows)]
            skipped: HashSet::new(),
            seen: HashMap::new(),
            #[cfg(unix)]
            roots_error: None,
        }
    }

    fn enter(&mut self, phase: Phase, now: Instant) {
        if self.phase != phase {
            log::info!(
                "Overlay session {}: {:?} to {phase:?}",
                self.handle.key(),
                self.phase
            );
            self.phase = phase;
            self.since = now;
        }
    }
}

#[derive(Default)]
struct LayerRegistration {
    applied: Option<Vec<String>>,
    failure: Option<String>,
}

impl LayerRegistration {
    fn pending(&self) -> bool {
        self.applied.is_none() || self.failure.is_some()
    }

    fn sync(&mut self, steam_ids: Vec<String>) {
        if self.applied.as_ref() == Some(&steam_ids) && self.failure.is_none() {
            return;
        }
        match hydra_overlay_host::sync_layer(&steam_ids) {
            Ok(skipped) => {
                self.applied = Some(steam_ids);
                self.failure = None;
                match skipped {
                    None => log::info!("The Vulkan layer is registered"),
                    Some(error) => {
                        log::warn!("The Vulkan layer is registered for 64-bit games only: {error}")
                    }
                }
            }
            Err(error) => {
                let message = error.to_string();
                if self.failure.as_deref() != Some(message.as_str()) {
                    log::warn!("The Vulkan layer registration failed, retrying: {message}");
                    self.failure = Some(message);
                }
            }
        }
    }
}

struct Supervisor {
    receiver: Receiver<Command>,
    tracked: HashMap<String, Tracked>,
    provisional: HashMap<u64, (Arc<SessionHandle>, Anchor)>,
    scanner: Scanner,
    layer: LayerRegistration,
    #[cfg(windows)]
    policy: Policy,
}

impl Supervisor {
    fn new(receiver: Receiver<Command>) -> Self {
        Self {
            receiver,
            tracked: HashMap::new(),
            provisional: HashMap::new(),
            scanner: Scanner::new(),
            layer: LayerRegistration::default(),
            #[cfg(windows)]
            policy: Policy::detect(),
        }
    }

    fn run(mut self) {
        loop {
            let command = if !self.tracked.is_empty() {
                match self.receiver.recv_timeout(TICK) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else if self.layer.pending() {
                match self.receiver.recv_timeout(LAYER_RETRY) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match self.receiver.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            let mut dirty = false;
            let commands: Vec<Command> = command
                .into_iter()
                .chain(self.receiver.try_iter())
                .collect();
            for command in commands {
                dirty |= self.apply(command);
            }
            dirty |= self.tick();
            self.sync_layer();
            if dirty {
                self.persist();
            }
        }
    }

    fn sync_layer(&mut self) {
        let mut steam_ids: Vec<_> = self
            .tracked
            .values()
            .filter(|tracked| tracked.phase != Phase::Lingering)
            .filter_map(|tracked| tracked.anchor.app_id.clone())
            .chain(
                self.provisional
                    .values()
                    .filter_map(|(_, anchor)| anchor.app_id.clone()),
            )
            .collect();
        steam_ids.sort();
        steam_ids.dedup();
        self.layer.sync(steam_ids);
    }

    fn contention(&self, key: &str, anchor: &Anchor) -> Contention {
        if anchor.shared_since.is_none() {
            return Contention::default();
        }
        Contention {
            foreign: self
                .tracked
                .iter()
                .filter(|(other, tracked)| {
                    other.as_str() != key && tracked.anchor.shared_since.is_some()
                })
                .flat_map(|(_, tracked)| tracked.anchor.roots.iter().copied())
                .collect(),
            launch_pending: self.provisional.values().any(|(handle, pending)| {
                handle.key() != key && pending.shares_program_with(anchor)
            }),
        }
    }

    fn settle_shared(&mut self, key: &str, lease: u64, anchor: &Anchor) -> bool {
        let mut superseded = self.provisional.iter().any(|(other, (handle, pending))| {
            *other > lease && handle.key() != key && anchor.shares_program_with(pending)
        });
        for (other, tracked) in &mut self.tracked {
            if other == key || !anchor.shares_program_with(&tracked.anchor) {
                continue;
            }
            if tracked.lease > lease {
                superseded = true;
            } else {
                tracked.anchor.keep_known_processes_only();
            }
        }
        superseded
    }

    fn apply(&mut self, command: Command) -> bool {
        match command {
            Command::Prepare {
                lease,
                key,
                anchor,
                ready,
            } => {
                let handle = self
                    .provisional
                    .values()
                    .find(|(handle, _)| handle.key() == key)
                    .map(|(handle, _)| handle.clone())
                    .or_else(|| registry::find(&key));
                let handle = match handle.map(Ok).unwrap_or_else(|| SessionHandle::open(&key)) {
                    Ok(handle) => handle,
                    Err(error) => {
                        log::error!("The overlay session for {key} could not be created: {error}");
                        let _ = ready.send(None);
                        return false;
                    }
                };
                #[cfg(unix)]
                if !self.tracked.contains_key(handle.key()) {
                    let _ = hydra_overlay_host::publish_roots(handle.id(), &anchor.install_roots);
                }
                self.settle_shared(&key, lease, &anchor);
                self.provisional.insert(lease, (handle.clone(), anchor));
                self.sync_layer();
                if self.layer.failure.is_some() {
                    log::warn!(
                        "Overlay layer was not ready before launch; registration will retry"
                    );
                } else {
                    log::info!("Overlay layer is ready before launch");
                }
                let _ = ready.send(Some(handle));
                false
            }
            Command::Abort(lease) => {
                if let Some((handle, _)) = self.provisional.remove(&lease) {
                    if !self.tracked.contains_key(handle.key())
                        && !self
                            .provisional
                            .values()
                            .any(|(other, _)| other.id() == handle.id())
                    {
                        handle.discard();
                        #[cfg(unix)]
                        hydra_overlay_host::withdraw_roots(handle.id());
                    }
                }
                false
            }
            Command::Track {
                lease,
                handle,
                mut anchor,
                root,
                #[cfg(windows)]
                early,
            } => {
                self.provisional.remove(&lease);
                if let Some(root) = root {
                    anchor.roots.push(root);
                }
                let key = handle.key().to_string();
                let superseded = self.settle_shared(&key, lease, &anchor);
                let tracked = match self.tracked.entry(key) {
                    std::collections::hash_map::Entry::Occupied(entry) => {
                        let tracked = entry.into_mut();
                        tracked.anchor.merge(anchor);
                        tracked.enter(Phase::Launching, Instant::now());
                        tracked.since = Instant::now();
                        tracked
                    }
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let handle = registry::insert(handle);
                        entry.insert(Tracked::new(handle, anchor, Phase::Launching))
                    }
                };
                tracked.lease = lease;
                if superseded {
                    tracked.anchor.keep_known_processes_only();
                }
                #[cfg(windows)]
                if let (Some(root), Some((ticket, queued))) = (root, early) {
                    tracked.injector.adopt(root.pid, ticket, queued);
                }
                true
            }
            Command::Restore(db) => self.restore(&db),
        }
    }

    fn restore(&mut self, db: &hydra_db::Db) -> bool {
        #[cfg(unix)]
        hydra_overlay_host::sweep_roots(&[]);
        let persisted = persist::load();
        if persisted.is_empty() {
            return false;
        }
        let snapshot = self.scanner.scan();
        for entry in persisted {
            let mut anchor = entry.anchor;
            anchor.sanitize();
            let game: Option<serde_json::Value> = db.get_in(hydra_db::keys::GAMES, &entry.key);
            let download: Option<serde_json::Value> =
                db.get_in(hydra_db::keys::DOWNLOADS, &entry.key);
            let game = game.as_ref().and_then(serde_json::Value::as_object);
            if !super::enabled_for(game) {
                continue;
            }
            if let Some(executable) = game
                .and_then(|game| game.get("executablePath"))
                .and_then(serde_json::Value::as_str)
            {
                anchor.merge(Anchor::from_game(
                    executable,
                    game,
                    download.as_ref().and_then(serde_json::Value::as_object),
                    None,
                    None,
                    None,
                ));
            }
            let mut known = HashSet::new();
            let members = classify(&mut anchor, &snapshot, &mut known, &Contention::default());
            if members.strong.is_empty() {
                continue;
            }
            let guardable = |path: &&std::path::PathBuf| {
                path.is_absolute() && path.is_file() && {
                    #[cfg(windows)]
                    {
                        path.extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
                    }
                    #[cfg(not(windows))]
                    {
                        true
                    }
                }
            };
            let mut candidates: Vec<_> = anchor.executables.iter().filter(guardable).collect();
            if candidates.is_empty() {
                candidates = members
                    .strong
                    .iter()
                    .filter_map(|id| snapshot.get(id.pid))
                    .filter(|process| {
                        #[cfg(windows)]
                        {
                            self.policy.allows(process, &anchor)
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = process;
                            true
                        }
                    })
                    .filter_map(|process| process.exe.as_ref())
                    .filter(guardable)
                    .collect();
            }
            if candidates.is_empty() {
                log::info!(
                    "Overlay session {} was not restored: no usable executable",
                    entry.key
                );
                continue;
            }
            if candidates.iter().any(|path| {
                path.to_str().is_none_or(|executable| {
                    let steam = anchor.app_id.as_deref().and_then(|id| {
                        let paths = hydra_core::steam_link::SteamPaths::detect();
                        crate::steam_protocol::resolve(id, executable, None, &paths.libraries)
                    });
                    let roots = super::detection_roots(
                        executable,
                        game,
                        download.as_ref().and_then(serde_json::Value::as_object),
                        steam
                            .as_ref()
                            .map(|target| target.install_directory.as_path()),
                    );
                    !super::wanted(&entry.key, executable, game, &roots)
                })
            }) {
                continue;
            }
            let handle = match SessionHandle::open(&entry.key) {
                Ok(handle) => registry::insert(handle),
                Err(error) => {
                    log::warn!(
                        "The overlay session {} was not restored: {error}",
                        entry.key
                    );
                    continue;
                }
            };
            log::info!("Overlay session {} restored", entry.key);
            let mut tracked = Tracked::new(handle, anchor, Phase::Running);
            tracked.known = known;
            self.tracked.insert(entry.key, tracked);
        }
        true
    }

    fn tick(&mut self) -> bool {
        if self.tracked.is_empty() {
            return false;
        }
        let now = Instant::now();
        #[cfg(windows)]
        self.policy.refresh();
        let snapshot = self.scanner.scan();
        let mut dirty = false;
        let mut ended = Vec::new();
        let contentions: Vec<Contention> = self
            .tracked
            .iter()
            .map(|(key, tracked)| self.contention(key, &tracked.anchor))
            .collect();
        for ((key, tracked), contention) in self.tracked.iter_mut().zip(&contentions) {
            let before = tracked.anchor.roots.len();
            tracked.handle.beat();
            #[cfg(windows)]
            let alive = advance(tracked, &snapshot, contention, &self.policy, now);
            #[cfg(not(windows))]
            let alive = advance(tracked, &snapshot, contention, now);
            if !alive {
                ended.push(key.clone());
            }
            publish_roots(tracked);
            dirty |= before != tracked.anchor.roots.len();
        }
        for key in ended {
            if let Some(tracked) = self.tracked.remove(&key) {
                log::info!("Overlay session {key} ended");
                registry::remove(tracked.handle.key());
                if !self
                    .provisional
                    .values()
                    .any(|(handle, _)| handle.id() == tracked.handle.id())
                {
                    tracked.handle.discard();
                    #[cfg(unix)]
                    hydra_overlay_host::withdraw_roots(tracked.handle.id());
                }
                dirty = true;
            }
        }
        dirty
    }

    fn persist(&self) {
        let sessions: Vec<Persisted> = self
            .tracked
            .iter()
            .map(|(key, tracked)| Persisted {
                key: key.clone(),
                anchor: tracked.anchor.clone(),
            })
            .collect();
        persist::save(&sessions);
    }
}

#[cfg(unix)]
fn publish_roots(tracked: &mut Tracked) {
    let published =
        hydra_overlay_host::publish_roots(tracked.handle.id(), &tracked.anchor.install_roots);
    let message = published.err().map(|error| error.to_string());
    if message != tracked.roots_error {
        if let Some(message) = &message {
            log::warn!(
                "The session roots of {} could not be published, games without the session token or SteamAppId will not find it: {message}",
                tracked.handle.key()
            );
        }
        tracked.roots_error = message;
    }
}

#[cfg(windows)]
fn publish_roots(_tracked: &mut Tracked) {}

fn advance(
    tracked: &mut Tracked,
    snapshot: &Snapshot,
    contention: &Contention,
    #[cfg(windows)] policy: &Policy,
    now: Instant,
) -> bool {
    let members = classify(
        &mut tracked.anchor,
        snapshot,
        &mut tracked.known,
        contention,
    );
    let alive = !members.strong.is_empty();
    match tracked.phase {
        Phase::Launching | Phase::Lingering if alive => tracked.enter(Phase::Running, now),
        Phase::Running if !alive => tracked.enter(Phase::Lingering, now),
        Phase::Launching if now.duration_since(tracked.since) > LAUNCH_CEILING => return false,
        Phase::Lingering if now.duration_since(tracked.since) > LINGER_WINDOW => return false,
        _ => {}
    }
    let key = tracked.handle.key().to_string();
    #[cfg(windows)]
    {
        let session = tracked.handle.id();
        for id in members.strong.iter() {
            let Some(process) = snapshot.get(id.pid) else {
                continue;
            };
            if let Some(reason) = policy.exclusion(process, &tracked.anchor) {
                if tracked.skipped.insert((process.name.clone(), reason)) {
                    log::info!(
                        "Overlay skipped {} (pid {}) for {key}: {reason}",
                        process.name,
                        process.id.pid
                    );
                }
                continue;
            }
            if let Some(event) = tracked.injector.ensure(process, session, now) {
                log_event(&key, process, &event);
            }
        }
        tracked
            .injector
            .forget_missing(|pid| snapshot.contains(pid));
    }
    tracked.handle.set_status(super::SessionStatus {
        phase: tracked.phase,
        members: members
            .strong
            .iter()
            .filter_map(|id| {
                let process = snapshot.get(id.pid)?;
                Some(super::MemberStatus {
                    pid: id.pid,
                    exe: process.name.clone(),
                    #[cfg(windows)]
                    injection: tracked.injector.status(id.pid),
                    #[cfg(not(windows))]
                    injection: super::InjectionStatus::NotNeeded,
                })
            })
            .collect(),
    });
    observe_slots(tracked, snapshot, &key);
    true
}

#[cfg(windows)]
fn log_event(key: &str, process: &Process, event: &Event) {
    let (name, pid) = (&process.name, process.id.pid);
    match event {
        Event::Loaded => log::info!("Overlay loaded in {name} (pid {pid}) for {key}"),
        Event::PendingTimeout => {
            log::warn!("Overlay injection into {name} (pid {pid}) for {key} is still pending")
        }
        Event::Unsupported => log::info!(
            "Overlay skipped for {key}: {name} (pid {pid}) has a different architecture than Hydra"
        ),
        Event::Denied => log::info!(
            "Overlay not injected into {name} (pid {pid}) for {key}: it runs with higher privileges"
        ),
        Event::Failed(message) => {
            log::warn!(
                "Overlay injection into {name} (pid {pid}) for {key} failed, retrying: {message}"
            )
        }
    }
}

fn slot_gone(snapshot: &Snapshot, pid: u32, last_present_ms: u32, now: u32) -> bool {
    #[cfg(windows)]
    {
        let _ = (last_present_ms, now);
        !snapshot.contains(pid)
    }
    #[cfg(unix)]
    {
        let _ = (snapshot, pid);
        now.wrapping_sub(last_present_ms) > SLOT_SILENT_MS
    }
}

fn observe_slots(tracked: &mut Tracked, snapshot: &Snapshot, key: &str) {
    let view = tracked.handle.view();
    let now = tick_ms();
    for (_, slot) in view.process_slots() {
        let state = slot.snapshot();
        if state.pid == 0 {
            continue;
        }
        if slot_gone(snapshot, state.pid, state.last_present_ms, now) {
            slot.release();
            tracked.seen.remove(&state.pid);
            continue;
        }
        let seen = tracked.seen.entry(state.pid).or_default();
        if state.draws > 0 && !seen.drew {
            seen.drew = true;
            log::info!(
                "Overlay drew in {key} (pid {}): {:?} {}x{}",
                state.pid,
                state.api,
                state.backbuffer_width,
                state.backbuffer_height
            );
        }
        if state.last_error != seen.error {
            seen.error = state.last_error;
            if state.last_error != reason::NONE {
                log::info!(
                    "Overlay in {key} (pid {}): {} (presents {}, draws {}, idle {} ms)",
                    state.pid,
                    reason_text(state.last_error),
                    state.presents,
                    state.draws,
                    now.wrapping_sub(state.last_present_ms)
                );
            }
        }
    }
}
