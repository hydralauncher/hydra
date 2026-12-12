use crate::layout::HEARTBEAT_TIMEOUT_MS;
use crate::session::SessionView;

#[derive(Clone, Copy, Debug)]
pub struct HostWatch {
    last_heartbeat: u32,
    changed_at_ms: u32,
    seen: bool,
}

impl HostWatch {
    pub const fn new() -> Self {
        Self {
            last_heartbeat: 0,
            changed_at_ms: 0,
            seen: false,
        }
    }

    pub fn is_alive(&mut self, view: &SessionView, now_ms: u32) -> bool {
        let heartbeat = view.heartbeat();
        if !self.seen || heartbeat != self.last_heartbeat {
            self.seen = true;
            self.last_heartbeat = heartbeat;
            self.changed_at_ms = now_ms;
            return true;
        }
        now_ms.wrapping_sub(self.changed_at_ms) <= HEARTBEAT_TIMEOUT_MS
    }
}

impl Default for HostWatch {
    fn default() -> Self {
        Self::new()
    }
}
