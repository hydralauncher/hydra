#[cfg(windows)]
mod early;
#[cfg(windows)]
mod error;
mod layer;
#[cfg(windows)]
mod load;
#[cfg(windows)]
mod offsets;
#[cfg(unix)]
mod preload;
#[cfg(windows)]
mod probe;
#[cfg(unix)]
mod roots;
mod session_channel;
mod staging;
#[cfg(windows)]
mod ticket;
#[cfg(windows)]
mod wow64;

#[cfg(windows)]
pub use early::SuspendedChild;
#[cfg(windows)]
pub use error::{InjectError, TicketError};
pub use hydra_overlay_protocol as protocol;
pub use layer::{LayerError, sync as sync_layer};
#[cfg(windows)]
pub use load::{PendingLoad, start_remote_load, start_remote_load_x86};
#[cfg(windows)]
pub use offsets::OffsetTable;
#[cfg(unix)]
pub use preload::{gl_preload, gl_preload_for_steam};
#[cfg(windows)]
pub use probe::{ProcessState, inspect, inspect_x86, is_x86};
#[cfg(unix)]
pub use roots::{RootsError, publish_roots, sweep_roots, withdraw_roots};
pub use session_channel::{ChannelError, SessionChannel};
#[cfg(windows)]
pub use staging::{HOOK_LIBRARY, HOOK_LIBRARY_X86};
pub use staging::{
    StagingError, VULKAN_LIBRARY, VULKAN_LIBRARY_X86, source_path, stage, stage_file,
};
#[cfg(windows)]
pub use ticket::Ticket;
