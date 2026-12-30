use alloc::vec::Vec;
use core::marker::PhantomData;
use core::sync::atomic::Ordering;

use crate::layout::{
    FRAME_TIMES, MAX_FRAME_TIME_US, PAGE_SIZE, PROCESS_SLOT_SIZE, TIMING_SLOT_SIZE, header,
    process_slot, timing_slot,
};
use crate::region::Region;
use crate::session::SessionView;
use crate::status::{Api, ProcessKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotSnapshot {
    pub pid: u32,
    pub nonce: u32,
    pub kind: Option<ProcessKind>,
    pub dll_version: u32,
    pub pointer_bits: u32,
    pub hooks: u32,
    pub swap_chains: u32,
    pub presents: u64,
    pub draws: u64,
    pub drawn_seq: u32,
    pub new_frames: u32,
    pub last_present_ms: u32,
    pub last_draw_ms: u32,
    pub vulkan_present_ms: u32,
    pub gl_draw_ms: u32,
    pub api: Api,
    pub backbuffer_width: u32,
    pub backbuffer_height: u32,
    pub queue_evidence: u32,
    pub last_error: u32,
    pub error_count: u32,
}

/// Where a reader of a process's frame times stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameTimes {
    /// Pass it back as `since` to read on from here.
    pub next: u32,
    /// Frames presented since `since` that had already been overwritten.
    pub missed: u32,
}

const READ_ATTEMPTS: usize = 3;
/// Presents of other sources in a row after which the counted one is gone.
const RIVAL_PRESENTS: u32 = 8;

/// Names what a process presents with (a swap chain, a window) for
/// `record_present`, from its handle or address.
pub fn present_source(raw: u64) -> u32 {
    ((raw ^ (raw >> 32)) as u32).max(1)
}

#[derive(Clone, Copy)]
pub struct ProcessSlot<'view> {
    region: Region,
    base: usize,
    timing: usize,
    view: PhantomData<&'view SessionView>,
}

impl ProcessSlot<'_> {
    pub(crate) fn new(region: Region, index: usize) -> Self {
        Self {
            region,
            base: header::PROCESS_TABLE + index * PROCESS_SLOT_SIZE,
            timing: PAGE_SIZE + index * TIMING_SLOT_SIZE,
            view: PhantomData,
        }
    }

    fn at(&self, field: usize) -> usize {
        self.base + field
    }

    pub fn pid(&self) -> u32 {
        self.region.load(self.at(process_slot::PID))
    }

    pub fn claim(&self, pid: u32, nonce: u32, kind: ProcessKind, dll_version: u32) -> bool {
        let claimed = self
            .region
            .word(self.at(process_slot::PID))
            .compare_exchange(0, pid, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if claimed {
            self.region.store(self.at(process_slot::NONCE), nonce);
            self.region.store(self.at(process_slot::KIND), kind as u32);
            self.region
                .store(self.at(process_slot::DLL_VERSION), dll_version);
            self.region
                .store(self.at(process_slot::POINTER_BITS), usize::BITS);
            self.reset_frame_times();
        }
        claimed
    }

    fn reset_frame_times(&self) {
        self.region.store(self.timing + timing_slot::LAST_US, 0);
        self.region.store(self.timing + timing_slot::COUNT, 0);
        self.region.store(self.timing + timing_slot::SOURCE, 0);
        self.region.store(self.timing + timing_slot::RIVALS, 0);
    }

    /// Whether presents of `source` are the process's frames. One frame can
    /// pass through several presents: OpenGL and Vulkan drivers may present
    /// through DXGI, and each layer's library shares this slot. So only one
    /// source counts, until it stops presenting while another goes on.
    fn counts(&self, source: u32) -> bool {
        let counted = self.region.word(self.timing + timing_slot::SOURCE);
        let rivals = self.region.word(self.timing + timing_slot::RIVALS);
        let current = counted.load(Ordering::Acquire);
        if current == source {
            rivals.store(0, Ordering::Release);
            return true;
        }
        if current != 0 && rivals.fetch_add(1, Ordering::AcqRel) + 1 < RIVAL_PRESENTS {
            return false;
        }
        let taken = counted
            .compare_exchange(current, source, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if taken {
            rivals.store(0, Ordering::Release);
            // The time since the old source's last present is no frame.
            self.region.store(self.timing + timing_slot::LAST_US, 0);
        }
        taken
    }

    pub fn release(&self) {
        self.reset_frame_times();
        for field in (process_slot::NONCE..=process_slot::POINTER_BITS).step_by(4) {
            self.region.store(self.at(field), 0);
        }
        self.region.store(self.at(process_slot::PID), 0);
    }

    pub fn set_hooks(&self, bits: u32) {
        self.region
            .word(self.at(process_slot::HOOKS))
            .fetch_or(bits, Ordering::AcqRel);
    }

    pub fn set_swap_chains(&self, count: u32) {
        self.region.store(self.at(process_slot::SWAPCHAINS), count);
    }

    /// `now_us` is a monotonic clock in microseconds, of which only the
    /// distance to the previous present matters: it may wrap. `source` comes
    /// from `present_source`.
    pub fn record_present(&self, now_ms: u32, now_us: u32, source: u32) {
        self.region
            .store(self.at(process_slot::LAST_PRESENT_MS), now_ms);
        if !self.counts(source) {
            return;
        }
        self.region
            .wide(self.at(process_slot::PRESENTS))
            .fetch_add(1, Ordering::AcqRel);
        let now_us = now_us.max(1);
        let last = self
            .region
            .word(self.timing + timing_slot::LAST_US)
            .swap(now_us, Ordering::AcqRel);
        let interval = now_us.wrapping_sub(last);
        if last == 0 || interval == 0 || interval > MAX_FRAME_TIME_US {
            return;
        }
        let count = self.region.word(self.timing + timing_slot::COUNT);
        let index = count.load(Ordering::Acquire) as usize % FRAME_TIMES;
        self.region
            .store(self.timing + timing_slot::TIMES + index * 4, interval);
        count.fetch_add(1, Ordering::AcqRel);
    }

    /// Appends to `times` the intervals between presents, in microseconds and
    /// oldest first, recorded after `since`; with no `since`, only tells where
    /// the process stands. The process keeps the last `FRAME_TIMES` of them.
    pub fn frame_times(&self, since: Option<u32>, times: &mut Vec<u32>) -> FrameTimes {
        let count = self.region.word(self.timing + timing_slot::COUNT);
        let Some(since) = since else {
            return FrameTimes {
                next: count.load(Ordering::Acquire),
                missed: 0,
            };
        };
        let start = times.len();
        let mut result = FrameTimes::default();
        for _ in 0..READ_ATTEMPTS {
            times.truncate(start);
            let end = count.load(Ordering::Acquire);
            let pending = end.wrapping_sub(since);
            let kept = pending.min(FRAME_TIMES as u32);
            let first = end.wrapping_sub(kept);
            times.extend((0..kept).map(|offset| {
                let index = first.wrapping_add(offset) as usize % FRAME_TIMES;
                self.region
                    .load(self.timing + timing_slot::TIMES + index * 4)
            }));
            result = FrameTimes {
                next: end,
                missed: pending - kept,
            };
            let written = count.load(Ordering::Acquire).wrapping_sub(first);
            if written <= FRAME_TIMES as u32 {
                break;
            }
        }
        result
    }

    pub fn record_draw(&self, now_ms: u32, api: Api, width: u32, height: u32, seq: u32) {
        let drawn = self.region.word(self.at(process_slot::DRAWN_SEQ));
        if drawn
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |last| {
                let distance = seq.wrapping_sub(last) & crate::layout::FRAME_GENERATION_MASK;
                (seq != 0 && (last == 0 || (distance != 0 && distance < (1 << 30)))).then_some(seq)
            })
            .is_ok()
        {
            self.region
                .word(self.at(process_slot::NEW_FRAMES))
                .fetch_add(1, Ordering::AcqRel);
        }
        self.region
            .wide(self.at(process_slot::DRAWS))
            .fetch_add(1, Ordering::AcqRel);
        self.region
            .store(self.at(process_slot::LAST_DRAW_MS), now_ms);
        self.region
            .store(self.at(process_slot::LAST_API), api as u32);
        self.region
            .store(self.at(process_slot::BACKBUFFER_WIDTH), width);
        self.region
            .store(self.at(process_slot::BACKBUFFER_HEIGHT), height);
    }

    pub fn set_api(&self, api: Api, width: u32, height: u32) {
        self.region
            .store(self.at(process_slot::LAST_API), api as u32);
        self.region
            .store(self.at(process_slot::BACKBUFFER_WIDTH), width);
        self.region
            .store(self.at(process_slot::BACKBUFFER_HEIGHT), height);
    }

    pub fn set_vulkan_present(&self, now_ms: u32) {
        self.region
            .store(self.at(process_slot::VULKAN_PRESENT_MS), now_ms);
    }

    pub fn vulkan_present(&self) -> u32 {
        self.region.load(self.at(process_slot::VULKAN_PRESENT_MS))
    }

    pub fn set_gl_draw(&self, now_ms: u32) {
        self.region.store(self.at(process_slot::GL_DRAW_MS), now_ms);
    }

    pub fn gl_draw(&self) -> u32 {
        self.region.load(self.at(process_slot::GL_DRAW_MS))
    }

    pub fn set_queue_evidence(&self, evidence: u32) {
        self.region
            .store(self.at(process_slot::QUEUE_EVIDENCE), evidence);
    }

    pub fn last_error(&self) -> u32 {
        self.region.load(self.at(process_slot::LAST_ERROR))
    }

    pub fn set_error(&self, code: u32) {
        if self.region.load(self.at(process_slot::LAST_ERROR)) != code {
            self.region
                .word(self.at(process_slot::ERROR_COUNT))
                .fetch_add(1, Ordering::AcqRel);
        }
        self.region.store(self.at(process_slot::LAST_ERROR), code);
    }

    pub fn snapshot(&self) -> SlotSnapshot {
        let load = |field| self.region.load(self.at(field));
        SlotSnapshot {
            pid: load(process_slot::PID),
            nonce: load(process_slot::NONCE),
            kind: ProcessKind::from_raw(load(process_slot::KIND)),
            dll_version: load(process_slot::DLL_VERSION),
            pointer_bits: load(process_slot::POINTER_BITS),
            hooks: load(process_slot::HOOKS),
            swap_chains: load(process_slot::SWAPCHAINS),
            presents: self.region.load_wide(self.at(process_slot::PRESENTS)),
            draws: self.region.load_wide(self.at(process_slot::DRAWS)),
            drawn_seq: load(process_slot::DRAWN_SEQ),
            new_frames: load(process_slot::NEW_FRAMES),
            last_present_ms: load(process_slot::LAST_PRESENT_MS),
            last_draw_ms: load(process_slot::LAST_DRAW_MS),
            vulkan_present_ms: load(process_slot::VULKAN_PRESENT_MS),
            gl_draw_ms: load(process_slot::GL_DRAW_MS),
            api: Api::from_raw(load(process_slot::LAST_API)),
            backbuffer_width: load(process_slot::BACKBUFFER_WIDTH),
            backbuffer_height: load(process_slot::BACKBUFFER_HEIGHT),
            queue_evidence: load(process_slot::QUEUE_EVIDENCE),
            last_error: load(process_slot::LAST_ERROR),
            error_count: load(process_slot::ERROR_COUNT),
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use core::ptr::NonNull;
    use std::vec;
    use std::vec::Vec;

    use super::*;
    use crate::layout::HEADER_SIZE;
    use crate::status::ProcessKind;

    const PID: u32 = 7;
    const FRAME_US: u32 = 16_667;
    const GAME: u32 = 1;
    const DRIVER: u32 = 2;

    fn with_slot(test: impl FnOnce(ProcessSlot<'_>)) {
        let mut header = vec![0u64; HEADER_SIZE / 8];
        let base = NonNull::new(header.as_mut_ptr().cast::<u8>()).unwrap();
        let view = unsafe { SessionView::create(base) };
        let (_, slot) = view
            .claim_process_slot(PID, 1, ProcessKind::Vulkan, 1)
            .unwrap();
        test(slot);
    }

    fn present(slot: &ProcessSlot<'_>, frames: u32, from_us: u32) {
        for frame in 0..frames {
            slot.record_present(0, from_us.wrapping_add(frame * FRAME_US), GAME);
        }
    }

    #[test]
    fn the_first_present_has_no_interval() {
        with_slot(|slot| {
            present(&slot, 1, 100);
            assert_eq!(slot.frame_times(None, &mut Vec::new()).next, 0);
        });
    }

    #[test]
    fn intervals_come_back_oldest_first() {
        with_slot(|slot| {
            let start = slot.frame_times(None, &mut Vec::new()).next;
            slot.record_present(0, 1000, GAME);
            slot.record_present(0, 3000, GAME);
            slot.record_present(0, 6000, GAME);
            let mut times = Vec::new();
            let read = slot.frame_times(Some(start), &mut times);
            assert_eq!(times, [2000, 3000]);
            assert_eq!(read, FrameTimes { next: 2, missed: 0 });
            assert_eq!(slot.frame_times(Some(read.next), &mut times).next, 2);
            assert_eq!(times.len(), 2);
        });
    }

    #[test]
    fn a_slow_reader_is_told_what_it_missed() {
        with_slot(|slot| {
            present(&slot, FRAME_TIMES as u32 + 11, 1);
            let mut times = Vec::new();
            let read = slot.frame_times(Some(0), &mut times);
            assert_eq!(times.len(), FRAME_TIMES);
            assert_eq!(read.missed, 10);
            assert!(times.iter().all(|micros| *micros == FRAME_US));
        });
    }

    #[test]
    fn a_pause_is_not_a_frame() {
        with_slot(|slot| {
            slot.record_present(0, 1, GAME);
            slot.record_present(0, MAX_FRAME_TIME_US + 2, GAME);
            slot.record_present(0, MAX_FRAME_TIME_US + 2 + FRAME_US, GAME);
            let mut times = Vec::new();
            slot.frame_times(Some(0), &mut times);
            assert_eq!(times, [FRAME_US]);
        });
    }

    #[test]
    fn the_clock_may_wrap() {
        with_slot(|slot| {
            present(&slot, 3, u32::MAX - FRAME_US);
            let mut times = Vec::new();
            slot.frame_times(Some(0), &mut times);
            assert_eq!(times, [FRAME_US, FRAME_US]);
        });
    }

    #[test]
    fn a_frame_presented_twice_counts_once() {
        with_slot(|slot| {
            for frame in 0..5 {
                let at = 1 + frame * FRAME_US;
                slot.record_present(frame, at, GAME);
                slot.record_present(frame, at + 200, DRIVER);
            }
            let mut times = Vec::new();
            slot.frame_times(Some(0), &mut times);
            assert_eq!(times, [FRAME_US; 4]);
            assert_eq!(slot.snapshot().presents, 5);
        });
    }

    #[test]
    fn a_new_source_takes_over_once_the_old_one_stops() {
        with_slot(|slot| {
            present(&slot, 3, 1);
            let later = 1_000_000;
            for frame in 0..RIVAL_PRESENTS + 2 {
                slot.record_present(9, later + frame * FRAME_US, DRIVER);
            }
            let mut times = Vec::new();
            slot.frame_times(Some(0), &mut times);
            assert_eq!(times, [FRAME_US; 4]);
            assert_eq!(slot.snapshot().last_present_ms, 9);
        });
    }

    #[test]
    fn a_source_is_never_the_empty_one() {
        assert_eq!(present_source(0), 1);
        assert_eq!(present_source(0x1_0000_0001), 1);
        assert_ne!(present_source(0x7ff0_1000), present_source(0x7ff0_2000));
    }

    #[test]
    fn a_new_process_starts_from_nothing() {
        with_slot(|slot| {
            present(&slot, 5, 1);
            slot.release();
            assert!(slot.claim(PID, 2, ProcessKind::Vulkan, 1));
            assert_eq!(slot.frame_times(None, &mut Vec::new()).next, 0);
        });
    }
}
