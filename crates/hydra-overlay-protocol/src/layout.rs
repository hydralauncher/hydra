pub const MAGIC: u32 = u32::from_le_bytes(*b"HOV6");
pub const VERSION: u32 = 6;
pub const RELEASE: &str = env!("CARGO_PKG_VERSION");
pub(crate) const FRAME_GENERATION_MASK: u32 = 0x7fff_ffff;
pub const PAGE_SIZE: usize = 4096;
pub const FRAME_SLOTS: usize = 2;
pub const MAX_FRAME_WIDTH: u32 = 3840;
pub const MAX_FRAME_HEIGHT: u32 = 2160;
pub const BYTES_PER_PIXEL: usize = 4;
pub const SLOT_SIZE: usize = MAX_FRAME_WIDTH as usize * MAX_FRAME_HEIGHT as usize * BYTES_PER_PIXEL;
pub const PROCESS_SLOTS: usize = 32;
pub const PROCESS_SLOT_SIZE: usize = 96;
/// Frame intervals each process keeps for the host, newest over oldest.
pub const FRAME_TIMES: usize = 60;
/// An interval longer than this is a pause (a loading screen, a minimized
/// window), not a frame.
pub const MAX_FRAME_TIME_US: u32 = 5_000_000;
pub(crate) const TIMING_SLOT_SIZE: usize = timing_slot::TIMES + FRAME_TIMES * 4;
pub const HEADER_SIZE: usize = PAGE_SIZE + PROCESS_SLOTS * TIMING_SLOT_SIZE;
pub const MAPPING_SIZE: usize = HEADER_SIZE + FRAME_SLOTS * SLOT_SIZE;
pub const HEARTBEAT_TIMEOUT_MS: u32 = 2500;

pub const FORMAT_RGBA8_STRAIGHT: u32 = 1;

pub(crate) mod header {
    pub const MAGIC: usize = 0;
    pub const VERSION: usize = 4;
    pub const HEADER_SIZE: usize = 8;
    pub const MAPPING_SIZE: usize = 12;
    pub const HOST_PID: usize = 16;
    pub const HOST_HEARTBEAT: usize = 20;
    pub const VISIBLE: usize = 24;
    pub const FRAME_SEQ: usize = 32;
    pub const FRAME_SLOTS: usize = 40;
    pub const FRAME_SLOT_STRIDE: usize = 48;
    pub const PROCESS_TABLE: usize = 256;
}

pub(crate) mod frame_slot {
    pub const WRITE_SEQ: usize = 0;
    pub const WIDTH: usize = 4;
    pub const HEIGHT: usize = 8;
    pub const STRIDE: usize = 12;
    pub const FORMAT: usize = 16;
    pub const PLACE_X: usize = 20;
    pub const PLACE_Y: usize = 24;
    pub const CANVAS_WIDTH: usize = 28;
    pub const CANVAS_HEIGHT: usize = 32;
    pub const FRAME_SEQ: usize = 36;
}

pub(crate) mod process_slot {
    pub const PID: usize = 0;
    pub const NONCE: usize = 4;
    pub const KIND: usize = 8;
    pub const DLL_VERSION: usize = 12;
    pub const HOOKS: usize = 16;
    pub const SWAPCHAINS: usize = 20;
    pub const PRESENTS: usize = 24;
    pub const DRAWS: usize = 32;
    pub const LAST_PRESENT_MS: usize = 40;
    pub const LAST_DRAW_MS: usize = 44;
    pub const VULKAN_PRESENT_MS: usize = 48;
    pub const LAST_API: usize = 52;
    pub const BACKBUFFER_WIDTH: usize = 56;
    pub const BACKBUFFER_HEIGHT: usize = 60;
    pub const QUEUE_EVIDENCE: usize = 64;
    pub const LAST_ERROR: usize = 68;
    pub const ERROR_COUNT: usize = 72;
    pub const GL_DRAW_MS: usize = 76;
    pub const DRAWN_SEQ: usize = 80;
    pub const NEW_FRAMES: usize = 84;
    pub const POINTER_BITS: usize = 88;
}

pub(crate) mod timing_slot {
    pub const COUNT: usize = 0;
    pub const LAST_US: usize = 4;
    pub const SOURCE: usize = 8;
    pub const RIVALS: usize = 12;
    pub const TIMES: usize = 16;
}

const _: () = {
    assert!(HEADER_SIZE.is_multiple_of(PAGE_SIZE));
    assert!(header::PROCESS_TABLE + PROCESS_SLOTS * PROCESS_SLOT_SIZE <= PAGE_SIZE);
    assert!(header::FRAME_SLOTS + FRAME_SLOTS * header::FRAME_SLOT_STRIDE <= header::PROCESS_TABLE);
    assert!(frame_slot::FRAME_SEQ + 4 <= header::FRAME_SLOT_STRIDE);
    assert!(process_slot::POINTER_BITS + 4 <= PROCESS_SLOT_SIZE);
};
