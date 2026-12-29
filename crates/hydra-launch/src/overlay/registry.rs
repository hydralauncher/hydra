use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use hydra_overlay_host::protocol::{
    FrameTimes, MAX_FRAME_HEIGHT, MAX_FRAME_WIDTH, SessionId, SessionView, session_id,
};
use hydra_overlay_host::{ChannelError, SessionChannel};

use super::clock::{screen_size, tick_ms};

const FRESH_MS: u32 = 2000;
const DRAWING_MS: u32 = 1500;

#[derive(Clone, Copy, Debug)]
pub enum InjectionStatus {
    NotNeeded,
    Pending,
    Injected,
    Denied,
    Unsupported,
    Refused,
    Waiting,
}

#[derive(Clone, Debug)]
pub struct MemberStatus {
    pub pid: u32,
    pub exe: String,
    pub injection: InjectionStatus,
}

#[derive(Clone, Debug)]
pub struct SessionStatus {
    pub phase: super::SessionPhase,
    pub members: Vec<MemberStatus>,
}

pub struct SessionHandle {
    key: String,
    id: SessionId,
    channel: SessionChannel,
    status: Mutex<SessionStatus>,
}

impl SessionHandle {
    pub(crate) fn open(key: &str) -> Result<Arc<Self>, ChannelError> {
        let id = session_id(key);
        Ok(Arc::new(Self {
            key: key.to_string(),
            id,
            channel: SessionChannel::open_or_create(id)?,
            status: Mutex::new(SessionStatus {
                phase: super::SessionPhase::Launching,
                members: Vec::new(),
            }),
        }))
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn view(&self) -> &SessionView {
        self.channel.view()
    }

    pub fn write_frame(
        &self,
        width: u32,
        height: u32,
        placement: hydra_overlay_host::protocol::Placement,
        fill: impl FnOnce(&mut [u8]),
    ) -> Result<(), ChannelError> {
        self.channel.write_frame(width, height, placement, fill)
    }

    pub fn canvas_hint(&self) -> (u32, u32) {
        let now = tick_ms();
        let drawn = self
            .view()
            .process_slots()
            .map(|(_, slot)| slot.snapshot())
            .filter(|slot| slot.pid != 0 && slot.backbuffer_width > 0 && slot.backbuffer_height > 0)
            .filter(|slot| now.wrapping_sub(slot.last_present_ms) <= FRESH_MS)
            .max_by_key(|slot| {
                u64::from(slot.backbuffer_width) * u64::from(slot.backbuffer_height)
            });
        let (width, height) = match drawn {
            Some(slot) => (slot.backbuffer_width, slot.backbuffer_height),
            None => screen_size(),
        };
        (
            width.clamp(1, MAX_FRAME_WIDTH),
            height.clamp(1, MAX_FRAME_HEIGHT),
        )
    }

    pub fn drawing(&self) -> usize {
        let now = tick_ms();
        self.view()
            .process_slots()
            .map(|(_, slot)| slot.snapshot())
            .filter(|slot| {
                slot.pid != 0
                    && slot.draws != 0
                    && now.wrapping_sub(slot.last_draw_ms) <= DRAWING_MS
            })
            .count()
    }

    pub(crate) fn beat(&self) {
        self.view().beat();
    }

    pub(crate) fn discard(&self) {
        self.channel.discard();
    }

    pub(crate) fn set_status(&self, status: SessionStatus) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    pub fn status(&self) -> SessionStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn has_member(&self, pid: u32) -> bool {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .members
            .iter()
            .any(|member| member.pid == pid)
    }

    pub fn slots(&self) -> Vec<super::SlotSnapshot> {
        self.view()
            .process_slots()
            .map(|(_, slot)| slot.snapshot())
            .filter(|slot| slot.pid != 0)
            .collect()
    }

    /// The frame times the process in `slot` has recorded since `since`
    /// (see [`ProcessSlot::frame_times`]); `None` once that slot belongs to
    /// another process.
    pub fn frame_times(
        &self,
        slot: &super::SlotSnapshot,
        since: Option<u32>,
        times: &mut Vec<u32>,
    ) -> Option<FrameTimes> {
        self.view()
            .process_slots()
            .map(|(_, live)| live)
            .find(|live| {
                let current = live.snapshot();
                current.pid == slot.pid && current.nonce == slot.nonce
            })
            .map(|live| live.frame_times(since, times))
    }

    pub fn set_visible(&self, visible: bool) {
        self.view().set_visible(visible);
    }
}

type Sessions = Mutex<HashMap<String, Arc<SessionHandle>>>;

static SESSIONS: OnceLock<Sessions> = OnceLock::new();
static LISTENER: OnceLock<fn()> = OnceLock::new();

fn sessions_map() -> &'static Sessions {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sessions() -> Vec<Arc<SessionHandle>> {
    sessions_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .cloned()
        .collect()
}

pub fn on_sessions_change(listener: fn()) {
    let _ = LISTENER.set(listener);
}

pub(crate) fn notify() {
    if let Some(listener) = LISTENER.get() {
        listener();
    }
}

pub(crate) fn insert(handle: Arc<SessionHandle>) -> Arc<SessionHandle> {
    let (handle, added) = {
        let mut map = sessions_map().lock().unwrap_or_else(|e| e.into_inner());
        match map.get(handle.key()) {
            Some(existing) => (existing.clone(), false),
            None => {
                map.insert(handle.key().to_string(), handle.clone());
                (handle, true)
            }
        }
    };
    if added {
        notify();
    }
    handle
}

pub(crate) fn remove(key: &str) {
    let removed = sessions_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(key)
        .is_some();
    if removed {
        notify();
    }
}

pub(crate) fn find(key: &str) -> Option<Arc<SessionHandle>> {
    sessions_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(key)
        .cloned()
}
