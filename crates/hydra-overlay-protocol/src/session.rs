use alloc::vec::Vec;
use core::ptr::NonNull;
use core::sync::atomic::{Ordering, fence};

use crate::layout::{
    BYTES_PER_PIXEL, FORMAT_RGBA8_STRAIGHT, FRAME_SLOTS, HEADER_SIZE, MAGIC, MAPPING_SIZE,
    MAX_FRAME_HEIGHT, MAX_FRAME_WIDTH, PROCESS_SLOTS, SLOT_SIZE, VERSION, frame_slot, header,
};
use crate::region::Region;
use crate::slot::ProcessSlot;
use crate::status::ProcessKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewError {
    BadMagic,
    VersionMismatch { found: u32 },
    FrameSize { width: u32, height: u32 },
    InvalidPlacement(Placement),
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub seq: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub placement: Placement,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Placement {
    pub x: u32,
    pub y: u32,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct TargetRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Placement {
    fn contains(self, width: u32, height: u32) -> bool {
        (self.canvas_width == 0 && self.canvas_height == 0)
            || (self
                .canvas_width
                .checked_sub(self.x)
                .is_some_and(|remaining| width <= remaining)
                && self
                    .canvas_height
                    .checked_sub(self.y)
                    .is_some_and(|remaining| height <= remaining))
    }

    pub fn target(
        self,
        width: u32,
        height: u32,
        region_width: u32,
        region_height: u32,
    ) -> TargetRect {
        let (rw, rh) = (region_width as f32, region_height as f32);
        if self.canvas_width == 0 || self.canvas_height == 0 {
            return TargetRect {
                x: 0.0,
                y: 0.0,
                width: rw,
                height: rh,
            };
        }
        let sx = rw / self.canvas_width as f32;
        let sy = rh / self.canvas_height as f32;
        let x = (self.x as f32 * sx).min(rw);
        let y = (self.y as f32 * sy).min(rh);
        TargetRect {
            x,
            y,
            width: (width as f32 * sx).min(rw - x),
            height: (height as f32 * sy).min(rh - y),
        }
    }
}

pub struct SessionView {
    region: Region,
}

impl SessionView {
    pub unsafe fn create(base: NonNull<u8>) -> Self {
        let view = Self {
            region: Region::new(base),
        };
        view.region.store(header::VERSION, VERSION);
        view.region.store(header::HEADER_SIZE, HEADER_SIZE as u32);
        view.region.store(header::MAPPING_SIZE, MAPPING_SIZE as u32);
        view.region.store(header::MAGIC, MAGIC);
        view
    }

    pub unsafe fn attach(base: NonNull<u8>) -> Result<Self, ViewError> {
        let view = Self {
            region: Region::new(base),
        };
        if view.region.load(header::MAGIC) != MAGIC {
            return Err(ViewError::BadMagic);
        }
        match view.region.load(header::VERSION) {
            VERSION => Ok(view),
            found => Err(ViewError::VersionMismatch { found }),
        }
    }

    pub fn is_initialized(base: NonNull<u8>) -> bool {
        Region::new(base).load(header::MAGIC) == MAGIC
    }

    pub fn host_pid(&self) -> u32 {
        self.region.load(header::HOST_PID)
    }

    pub fn set_host_pid(&self, pid: u32) {
        self.region.store(header::HOST_PID, pid);
    }

    pub fn heartbeat(&self) -> u32 {
        self.region.load(header::HOST_HEARTBEAT)
    }

    pub fn beat(&self) -> u32 {
        self.region
            .word(header::HOST_HEARTBEAT)
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    pub fn visible(&self) -> bool {
        self.region.load(header::VISIBLE) != 0
    }

    pub fn set_visible(&self, visible: bool) {
        self.region.store(header::VISIBLE, u32::from(visible));
    }

    pub fn frame_seq(&self) -> u32 {
        self.region.load(header::FRAME_SEQ) >> 1
    }

    fn slot_field(&self, slot: usize, field: usize) -> usize {
        header::FRAME_SLOTS + slot * header::FRAME_SLOT_STRIDE + field
    }

    pub unsafe fn write_frame(
        &self,
        width: u32,
        height: u32,
        placement: Placement,
        pixels: &[u8],
    ) -> Result<(), ViewError> {
        if width == 0
            || height == 0
            || width > MAX_FRAME_WIDTH
            || height > MAX_FRAME_HEIGHT
            || pixels.len() != width as usize * height as usize * BYTES_PER_PIXEL
        {
            return Err(ViewError::FrameSize { width, height });
        }
        if !placement.contains(width, height) {
            return Err(ViewError::InvalidPlacement(placement));
        }
        let previous = self.region.load(header::FRAME_SEQ);
        let slot = ((previous as usize & 1) + 1) % FRAME_SLOTS;
        let sequence = self
            .region
            .word(self.slot_field(slot, frame_slot::WRITE_SEQ));
        let generation =
            ((previous >> 1).wrapping_add(1) & crate::layout::FRAME_GENERATION_MASK).max(1);
        let opened = (generation << 1) | 1;
        sequence.store(opened, Ordering::Relaxed);
        fence(Ordering::Release);
        self.region
            .store(self.slot_field(slot, frame_slot::WIDTH), width);
        self.region
            .store(self.slot_field(slot, frame_slot::HEIGHT), height);
        self.region.store(
            self.slot_field(slot, frame_slot::STRIDE),
            width * BYTES_PER_PIXEL as u32,
        );
        self.region.store(
            self.slot_field(slot, frame_slot::FORMAT),
            FORMAT_RGBA8_STRAIGHT,
        );
        for (field, value) in [
            (frame_slot::PLACE_X, placement.x),
            (frame_slot::PLACE_Y, placement.y),
            (frame_slot::CANVAS_WIDTH, placement.canvas_width),
            (frame_slot::CANVAS_HEIGHT, placement.canvas_height),
        ] {
            self.region.store(self.slot_field(slot, field), value);
        }
        for (index, bytes) in pixels.chunks_exact(4).enumerate() {
            self.region
                .word(HEADER_SIZE + slot * SLOT_SIZE + index * 4)
                .store(
                    u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
                    Ordering::Relaxed,
                );
        }
        sequence.store(generation << 1, Ordering::Release);
        self.region
            .word(header::FRAME_SEQ)
            .store((generation << 1) | slot as u32, Ordering::Release);
        Ok(())
    }

    pub fn copy_frame(&self, pixels: &mut Vec<u8>) -> Option<Frame> {
        let publication = self.region.word(header::FRAME_SEQ).load(Ordering::Acquire);
        let seq = publication >> 1;
        if seq == 0 {
            return None;
        }
        let slot = publication as usize & 1;
        let sequence = self
            .region
            .word(self.slot_field(slot, frame_slot::WRITE_SEQ));
        let before = sequence.load(Ordering::Acquire);
        if before != seq << 1 {
            return None;
        }
        let width = self.region.load(self.slot_field(slot, frame_slot::WIDTH));
        let height = self.region.load(self.slot_field(slot, frame_slot::HEIGHT));
        let stride = self.region.load(self.slot_field(slot, frame_slot::STRIDE));
        if width == 0
            || height == 0
            || width > MAX_FRAME_WIDTH
            || height > MAX_FRAME_HEIGHT
            || stride != width * BYTES_PER_PIXEL as u32
        {
            return None;
        }
        let load = |field| self.region.load(self.slot_field(slot, field));
        let placement = Placement {
            x: load(frame_slot::PLACE_X),
            y: load(frame_slot::PLACE_Y),
            canvas_width: load(frame_slot::CANVAS_WIDTH),
            canvas_height: load(frame_slot::CANVAS_HEIGHT),
        };
        if !placement.contains(width, height) {
            return None;
        }
        let length = width as usize * height as usize * BYTES_PER_PIXEL;
        pixels.resize(length, 0);
        let destination = pixels.as_mut_slice();
        for (index, bytes) in destination.chunks_exact_mut(4).enumerate() {
            bytes.copy_from_slice(
                &self
                    .region
                    .word(HEADER_SIZE + slot * SLOT_SIZE + index * 4)
                    .load(Ordering::Relaxed)
                    .to_ne_bytes(),
            );
        }
        fence(Ordering::Acquire);
        if sequence.load(Ordering::Relaxed) != before {
            return None;
        }
        Some(Frame {
            seq,
            width,
            height,
            stride,
            placement,
        })
    }

    pub fn process_slot(&self, index: usize) -> Option<ProcessSlot<'_>> {
        (index < PROCESS_SLOTS).then(|| ProcessSlot::new(self.region, index))
    }

    pub fn process_slots(&self) -> impl Iterator<Item = (usize, ProcessSlot<'_>)> + '_ {
        (0..PROCESS_SLOTS).map(|index| (index, ProcessSlot::new(self.region, index)))
    }

    pub fn find_process_slot(&self, pid: u32) -> Option<(usize, ProcessSlot<'_>)> {
        self.process_slots().find(|(_, slot)| slot.pid() == pid)
    }

    pub fn claim_process_slot(
        &self,
        pid: u32,
        nonce: u32,
        kind: ProcessKind,
        dll_version: u32,
    ) -> Option<(usize, ProcessSlot<'_>)> {
        if let Some(found) = self.find_process_slot(pid) {
            return Some(found);
        }
        self.process_slots()
            .find(|(_, slot)| slot.claim(pid, nonce, kind, dll_version) || slot.pid() == pid)
    }
}
