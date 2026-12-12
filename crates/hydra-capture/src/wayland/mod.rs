//! On a Wayland session a game's window is only reachable through the
//! ScreenCast portal. Hydra asks the portal to share the game's window when
//! the game starts (souvenirs) or on the first screenshot, keeps the stream
//! open (5 fps) while the game runs and grabs its current frame for each
//! souvenir or screenshot.
//!
//! - [`Registry`]: the sessions per game, with their reasons (souvenir,
//!   screenshot), their state (pending, ready, failed and why) and one share
//!   per window key (the game's executable, so two library entries of one
//!   game share a prompt), released when its last game stops.
//! - [`portal`]: the ScreenCast portal over D-Bus (one window, no cursor).
//! - `pipewire_stream`: the portal's PipeWire stream, its latest frame kept
//!   as BGRA (feature `pipewire`, libpipewire-0.3).
//!
//! The app decides which reasons are eligible (preferences, subscription)
//! and when to prepare and stop; nothing here reads them.

pub mod global_shortcuts;
#[cfg(feature = "pipewire")]
mod pipewire_stream;
pub mod portal;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::window_capture::CaptureError;
use crate::Frame;

/// Why a game keeps a capture session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    Souvenir,
    Screenshot,
}

/// Where a game's capture session stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Ready,
    Failed,
}

/// Why a capture session failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    ShareCancelled,
    PortalUnavailable,
    CaptureError,
}

impl Failure {
    pub fn as_str(self) -> &'static str {
        match self {
            Failure::ShareCancelled => "share_cancelled",
            Failure::PortalUnavailable => "portal_unavailable",
            Failure::CaptureError => "capture_error",
        }
    }
}

/// An open window share.
pub trait Share: Send + Sync {
    /// The window's current frame (BGRA).
    fn frame(&self) -> Result<Frame, CaptureError>;
    /// The stream ended (the user stopped sharing, the window closed).
    fn ended(&self) -> bool;
}

/// Opens a window share (the portal prompt, then the stream). Blocking.
pub type Opener = Box<dyn Fn() -> Result<Arc<dyn Share>, Failure> + Send + Sync>;

const CLOSED: &str = "Wayland game window capture session was closed";
pub const PREPARATION_WAIT: Duration = Duration::from_millis(1_500);

struct Session {
    token: u64,
    state: State,
    failure: Option<Failure>,
    share_key: Option<String>,
    reasons: HashSet<Reason>,
    share: Option<Arc<dyn Share>>,
}

struct SharedWindow {
    share: Arc<dyn Share>,
    users: HashSet<u64>,
}

#[derive(Default)]
struct Inner {
    sessions: HashMap<String, Session>,
    shares: HashMap<String, SharedWindow>,
    /// Share keys whose prompt is open.
    opening: HashSet<String>,
    /// How the last prompt per share key failed (what its waiters get).
    open_failures: HashMap<String, Failure>,
    next_token: u64,
}

pub struct Registry {
    inner: Mutex<Inner>,
    changed: Condvar,
    opener: Opener,
}

impl Registry {
    pub fn new(opener: Opener) -> Self {
        Self {
            inner: Mutex::default(),
            changed: Condvar::new(),
            opener,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Prepares a game's session. Blocks while the portal prompt is open
    /// (call it from a worker). `eligible` says whether a reason may keep a
    /// session (screenshots on; a subscriber with souvenirs on); `share_key`
    /// is the game's executable path, else its key.
    pub fn prepare(
        &self,
        game_key: &str,
        share_key: &str,
        reason: Reason,
        eligible: &dyn Fn(Reason) -> bool,
    ) {
        let mut inner = self.lock();
        // a failed session is retried by a screenshot, keeping its reasons
        let mut reasons = HashSet::new();
        if reason == Reason::Screenshot
            && inner.sessions.get(game_key).map(|s| s.state) == Some(State::Failed)
        {
            if let Some(failed) = inner.sessions.remove(game_key) {
                reasons = failed.reasons;
            }
        }
        if let Some(existing) = inner.sessions.get_mut(game_key) {
            if eligible(reason) {
                existing.reasons.insert(reason);
            }
            return;
        }
        reasons.insert(reason);
        reasons.retain(|r| eligible(*r));
        if reasons.is_empty() {
            return;
        }
        inner.next_token += 1;
        let token = inner.next_token;
        inner.sessions.insert(
            game_key.to_string(),
            Session {
                token,
                state: State::Pending,
                failure: None,
                share_key: Some(share_key.to_string()),
                reasons,
                share: None,
            },
        );
        let share = self.acquire(inner, share_key, token);
        let mut inner = self.lock();
        let current = inner
            .sessions
            .get(game_key)
            .is_some_and(|s| s.token == token);
        match share {
            Ok(share) if current => {
                let session = inner.sessions.get_mut(game_key).expect("current session");
                session.state = State::Ready;
                session.share = Some(share);
                log::info!("Wayland game window capture was prepared ({game_key})");
            }
            // stopped while the prompt was open
            Ok(_) => release(&mut inner, share_key, token),
            Err(failure) => {
                if let Some(session) = inner
                    .sessions
                    .get_mut(game_key)
                    .filter(|s| s.token == token)
                {
                    session.state = State::Failed;
                    session.failure = Some(failure);
                    log::warn!(
                        "Wayland game window capture was not prepared ({game_key}): {}",
                        failure.as_str()
                    );
                }
            }
        }
        drop(inner);
        self.changed.notify_all();
    }

    /// The share already open for this key, the one
    /// being opened (waited for), or a new one.
    fn acquire(
        &self,
        mut inner: MutexGuard<'_, Inner>,
        share_key: &str,
        token: u64,
    ) -> Result<Arc<dyn Share>, Failure> {
        let mut waited = false;
        loop {
            if let Some(shared) = inner.shares.get_mut(share_key) {
                if !shared.share.ended() {
                    shared.users.insert(token);
                    return Ok(shared.share.clone());
                }
                inner.shares.remove(share_key);
            }
            if !inner.opening.contains(share_key) {
                if waited {
                    // the prompt this one waited for failed: no second prompt
                    return Err(inner
                        .open_failures
                        .get(share_key)
                        .copied()
                        .unwrap_or(Failure::CaptureError));
                }
                break;
            }
            waited = true;
            inner = self.changed.wait(inner).unwrap_or_else(|e| e.into_inner());
        }
        inner.opening.insert(share_key.to_string());
        drop(inner);
        let opened = (self.opener)();
        let mut inner = self.lock();
        inner.opening.remove(share_key);
        match &opened {
            Ok(_) => inner.open_failures.remove(share_key),
            Err(failure) => inner.open_failures.insert(share_key.to_string(), *failure),
        };
        let result = opened.map(|share| {
            inner.shares.insert(
                share_key.to_string(),
                SharedWindow {
                    share: share.clone(),
                    users: HashSet::from([token]),
                },
            );
            share
        });
        drop(inner);
        self.changed.notify_all();
        result
    }

    /// A game's session state; no session reads as failed.
    pub fn state(&self, game_key: &str) -> State {
        let mut inner = self.lock();
        mark_ended(&mut inner, game_key);
        inner
            .sessions
            .get(game_key)
            .map_or(State::Failed, |s| s.state)
    }

    /// How a game's session failed.
    pub fn failure(&self, game_key: &str) -> Option<Failure> {
        self.lock().sessions.get(game_key).and_then(|s| s.failure)
    }

    pub fn has_session(&self, game_key: &str) -> bool {
        self.lock().sessions.contains_key(game_key)
    }

    /// The session's current frame, waiting until the prompt is answered
    /// (`wait` None) or for at most `wait`.
    pub fn frame(&self, game_key: &str, wait: Option<Duration>) -> Result<Frame, CaptureError> {
        let deadline = wait.map(|w| Instant::now() + w);
        let mut inner = self.lock();
        let share = loop {
            let Some(session) = inner.sessions.get(game_key) else {
                return Err(CaptureError::Failed(
                    "No Wayland game window capture session is available".into(),
                ));
            };
            if session.state != State::Pending {
                break session.share.clone();
            }
            match deadline {
                Some(deadline) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(CaptureError::Failed(
                            "Wayland game window capture is not ready, the window share was not granted yet".into(),
                        ));
                    }
                    inner = self
                        .changed
                        .wait_timeout(inner, deadline - now)
                        .unwrap_or_else(|e| e.into_inner())
                        .0;
                }
                None => inner = self.changed.wait(inner).unwrap_or_else(|e| e.into_inner()),
            }
        };
        drop(inner);
        let share = share.ok_or_else(|| CaptureError::Failed(CLOSED.into()))?;
        if share.ended() {
            // the capture window closed: the session failed (share_cancelled)
            mark_ended(&mut self.lock(), game_key);
            return Err(CaptureError::Failed(CLOSED.into()));
        }
        share.frame()
    }

    /// Drops `reason` (or every reason); the
    /// session ends with its last one and the share with its last game.
    pub fn stop(&self, game_key: &str, reason: Option<Reason>) {
        let mut inner = self.lock();
        let Some(session) = inner.sessions.get_mut(game_key) else {
            return;
        };
        if let Some(reason) = reason {
            session.reasons.remove(&reason);
            if !session.reasons.is_empty() {
                return;
            }
        }
        let session = inner.sessions.remove(game_key).expect("session");
        if let Some(share_key) = &session.share_key {
            release(&mut inner, share_key, session.token);
        }
        drop(inner);
        self.changed.notify_all();
    }

    /// Drops `reason` (or every reason) from every game's session.
    pub fn stop_all(&self, reason: Option<Reason>) {
        let keys: Vec<String> = self.lock().sessions.keys().cloned().collect();
        for key in keys {
            self.stop(&key, reason);
        }
    }

    /// The games with a session (for the preference side effects).
    pub fn game_keys(&self) -> Vec<String> {
        self.lock().sessions.keys().cloned().collect()
    }
}

/// Drops a game's use of a share; the last one closes it.
fn release(inner: &mut Inner, share_key: &str, token: u64) {
    let Some(shared) = inner.shares.get_mut(share_key) else {
        return;
    };
    if !shared.users.remove(&token) || !shared.users.is_empty() {
        return;
    }
    // dropping the last handle closes the stream and the portal session
    inner.shares.remove(share_key);
}

/// The capture window's "closed": a ready session whose stream ended is
/// failed (share_cancelled) and its share forgotten.
fn mark_ended(inner: &mut Inner, game_key: &str) {
    let Some(session) = inner.sessions.get_mut(game_key) else {
        return;
    };
    if session.state != State::Ready || !session.share.as_ref().is_some_and(|s| s.ended()) {
        return;
    }
    session.state = State::Failed;
    session.failure = Some(Failure::ShareCancelled);
    session.share = None;
    let (token, share_key) = (session.token, session.share_key.clone());
    if let Some(share_key) = share_key {
        release(inner, &share_key, token);
    }
}

/// The production opener: the portal's window share and its PipeWire
/// stream, the first frame awaited for up to `first_frame`.
pub fn portal_opener(first_frame: Duration) -> Opener {
    Box::new(move || open_portal_share(first_frame))
}

#[cfg(feature = "pipewire")]
fn open_portal_share(first_frame: Duration) -> Result<Arc<dyn Share>, Failure> {
    let share = portal::open_window_share().map_err(|error| {
        // a cancelled prompt or a desktop without the portal is expected
        if matches!(error, portal::ShareError::Failed(_)) {
            log::error!("Wayland window share failed: {error:?}");
        } else {
            log::warn!("Wayland window share failed: {error:?}");
        }
        error.failure()
    })?;
    match pipewire_stream::Stream::connect(share, first_frame) {
        Ok(stream) => Ok(Arc::new(stream)),
        Err(error) => {
            log::error!("Wayland screen stream failed: {error}");
            Err(Failure::CaptureError)
        }
    }
}

#[cfg(not(feature = "pipewire"))]
fn open_portal_share(_first_frame: Duration) -> Result<Arc<dyn Share>, Failure> {
    log::warn!("Wayland window capture needs the `pipewire` feature");
    Err(Failure::CaptureError)
}

/// One frame of a PipeWire video buffer as BGRA, tightly packed: `format`
/// is the negotiated SPA video format (BGRx, BGRA, RGBx, RGBA), `stride`
/// the buffer's row length in bytes. The x formats get an opaque alpha.
pub fn to_bgra(
    data: &[u8],
    width: u32,
    height: u32,
    stride: usize,
    format: PixelLayout,
) -> Option<Frame> {
    let row = width as usize * 4;
    if width == 0
        || height == 0
        || stride < row
        || data.len() < stride * (height as usize - 1) + row
    {
        return None;
    }
    let mut pixels = Vec::with_capacity(row * height as usize);
    for y in 0..height as usize {
        let line = &data[y * stride..y * stride + row];
        match format {
            PixelLayout::Bgrx | PixelLayout::Bgra => pixels.extend_from_slice(line),
            PixelLayout::Rgbx | PixelLayout::Rgba => {
                for px in line.chunks_exact(4) {
                    pixels.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
                }
            }
        }
    }
    if matches!(format, PixelLayout::Bgrx | PixelLayout::Rgbx) {
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Some(Frame {
        width,
        height,
        pixels,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelLayout {
    Bgrx,
    Bgra,
    Rgbx,
    Rgba,
}
