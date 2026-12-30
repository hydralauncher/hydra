use std::sync::Arc;

use hydra_launch::overlay::{SessionHandle, SlotSnapshot, sessions, tick_ms};

pub const PRESENT_FRESH_MS: u32 = 1000;
pub const DRAW_FRESH_MS: u32 = 1500;

pub fn presenting(slot: &SlotSnapshot, now: u32) -> bool {
    slot.presents != 0 && now.wrapping_sub(slot.last_present_ms) <= PRESENT_FRESH_MS
}

pub fn drawing(slot: &SlotSnapshot, now: u32) -> bool {
    slot.draws != 0 && now.wrapping_sub(slot.last_draw_ms) <= DRAW_FRESH_MS
}

/// The process whose frames the metrics are about: one that draws the overlay
/// before one that only presents, then the one `held` so far, then the last to
/// present.
pub fn leading(
    slots: Vec<SlotSnapshot>,
    held: Option<(u32, u32)>,
    now: u32,
) -> Option<SlotSnapshot> {
    slots
        .into_iter()
        .filter(|slot| presenting(slot, now))
        .min_by_key(|slot| {
            (
                !drawing(slot, now),
                held != Some((slot.pid, slot.nonce)),
                now.wrapping_sub(slot.last_present_ms),
            )
        })
}

pub fn current() -> Option<Arc<SessionHandle>> {
    let active = sessions();
    if active.is_empty() {
        return None;
    }
    decide(active, foreground(), tick_ms())
}

#[cfg(not(target_os = "linux"))]
fn foreground() -> Option<u32> {
    hydra_capture::foreground::foreground_window().and_then(|window| window.process_id)
}

#[cfg(target_os = "linux")]
fn foreground() -> Option<u32> {
    let pid = linux::FOREGROUND.load(std::sync::atomic::Ordering::Relaxed);
    (pid != 0).then_some(pid)
}

pub fn sessions_changed() {
    crate::screenshots::on_overlay_sessions_change();
    crate::ui_thread::invoke(super::ensure_loop);
    #[cfg(target_os = "linux")]
    linux::wake();
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
        mpsc,
    };

    use super::sessions;

    pub static FOREGROUND: AtomicU32 = AtomicU32::new(0);
    static WAKE: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();

    pub fn wake() {
        let sender = WAKE.get_or_init(|| {
            let (sender, receiver) = mpsc::sync_channel(1);
            if let Err(error) = std::thread::Builder::new()
                .name("overlay-foreground".into())
                .spawn(move || {
                    loop {
                        if sessions().is_empty() {
                            FOREGROUND.store(0, Ordering::Relaxed);
                            if receiver.recv().is_err() {
                                return;
                            }
                        } else {
                            let pid = hydra_capture::foreground::foreground_window()
                                .and_then(|window| window.process_id)
                                .unwrap_or(0);
                            FOREGROUND.store(pid, Ordering::Relaxed);
                            if let Err(mpsc::RecvTimeoutError::Disconnected) =
                                receiver.recv_timeout(super::super::ROUTE_POLL)
                            {
                                return;
                            }
                        }
                    }
                })
            {
                log::warn!("Overlay foreground watcher unavailable: {error}");
            }
            sender
        });
        let _ = sender.try_send(());
    }
}

fn decide(
    sessions: Vec<Arc<SessionHandle>>,
    foreground: Option<u32>,
    now: u32,
) -> Option<Arc<SessionHandle>> {
    sessions
        .into_iter()
        .filter(|session| foreground.is_none_or(|pid| session.has_member(pid)))
        .filter_map(|session| {
            let age = session
                .slots()
                .iter()
                .filter(|slot| presenting(slot, now))
                .map(|slot| now.wrapping_sub(slot.last_present_ms))
                .min()?;
            Some((age, session))
        })
        .min_by(|(a, left), (b, right)| a.cmp(b).then_with(|| left.key().cmp(right.key())))
        .map(|(_, session)| session)
}
