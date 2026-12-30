#![no_std]
#![allow(clippy::missing_safety_doc)]

extern crate alloc;

mod env;
mod id;
mod layout;
mod region;
mod session;
mod slot;
mod status;
mod ticket;
mod watch;

pub use env::{
    ENV_DISABLE, ENV_ENABLE, ENV_SESSION, ENV_STEAM_APP_ID, ROOTS_EXTENSION, ROOTS_FOLDER,
    STEAM_KEY_PREFIX,
};
pub use id::{
    POSIX_NAME_CAPACITY, SESSION_ID_HEX_LENGTH, SessionId, WINDOWS_NAME_CAPACITY,
    instance_mutex_name, posix_session_name, session_id, session_name, ticket_name,
};
pub use layout::{
    BYTES_PER_PIXEL, FORMAT_RGBA8_STRAIGHT, FRAME_SLOTS, FRAME_TIMES, HEADER_SIZE,
    HEARTBEAT_TIMEOUT_MS, MAGIC, MAPPING_SIZE, MAX_FRAME_HEIGHT, MAX_FRAME_TIME_US,
    MAX_FRAME_WIDTH, PAGE_SIZE, PROCESS_SLOT_SIZE, PROCESS_SLOTS, RELEASE, SLOT_SIZE, VERSION,
};
pub use session::{Frame, Placement, SessionView, TargetRect, ViewError};
pub use slot::{FrameTimes, ProcessSlot, SlotSnapshot, present_source};
pub use status::{Api, ProcessKind, evidence, hooks, reason};
pub use ticket::{
    MAX_ENTRIES, MAX_MODULES, MODULE_PATH_UNITS, ModuleStamp, TICKET_MAGIC, TICKET_SIZE,
    TICKET_VERSION, TargetEntry, TargetKind, TicketView,
};
pub use watch::HostWatch;
