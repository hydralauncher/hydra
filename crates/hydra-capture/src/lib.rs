//! Game window capture and the screenshot hotkey.
//!
//! A single window is captured with Windows Graphics Capture on Windows and
//! XComposite + GetImage on X11 (`window_capture`).

#[allow(dead_code)]
pub mod window_bounds;

#[allow(dead_code)]
pub mod window_order;

#[allow(dead_code)]
pub mod window_client;

#[allow(dead_code)]
pub mod active_window;

#[allow(dead_code)]
pub mod kde_focus;

/// Linux process evidence from `/proc`, also used by `hydra-launch`'s
/// process watcher.
#[allow(dead_code)]
pub mod linux_process;

#[allow(dead_code)]
pub mod desktop_duplication;

#[allow(dead_code)]
pub mod screenshot_input;

pub mod foreground;
pub mod frame;
pub mod processes;
#[cfg(target_os = "linux")]
pub mod wayland;
pub mod window_capture;

pub use desktop_duplication::{encode_bgra_screenshot, DesktopFrame as Frame, EncodedScreenshot};
