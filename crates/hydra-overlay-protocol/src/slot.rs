use core::marker::PhantomData;
use core::sync::atomic::Ordering;

use crate::layout::{PROCESS_SLOT_SIZE, header, process_slot};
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

#[derive(Clone, Copy)]
pub struct ProcessSlot<'view> {
    region: Region,
    base: usize,
    view: PhantomData<&'view SessionView>,
}

impl ProcessSlot<'_> {
    pub(crate) fn new(region: Region, index: usize) -> Self {
        Self {
            region,
            base: header::PROCESS_TABLE + index * PROCESS_SLOT_SIZE,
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
        }
        claimed
    }

    pub fn release(&self) {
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

    pub fn record_present(&self, now_ms: u32) {
        self.region
            .wide(self.at(process_slot::PRESENTS))
            .fetch_add(1, Ordering::AcqRel);
        self.region
            .store(self.at(process_slot::LAST_PRESENT_MS), now_ms);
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
