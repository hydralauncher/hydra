//! Gamepad input for Big Picture, in three layers:
//!
//! - [`backend`] and [`hub`]: a sampler thread that fills four slots with
//!   [`RawGamepad`]s shaped like the W3C Gamepad API's `Gamepad` objects
//!   (ids, button and axis order, values).
//! - [`service`], [`layout`], [`repeat`]: the gamepad service, layouts and
//!   repeat timings as a pure state machine on a caller-owned clock.
//! - [`navigation`], [`input_mode`]: the gamepad half of navigation input
//!   (directions, press and hold of A / B / X / Y / Start / Select) and of
//!   the input mode.
//!
//! Two ways to consume it from a window, both pumped on the UI thread when
//! the hub wakes it:
//!
//! - [`NavInputStream`]: the active controller's inputs as [`NavInput`]s,
//!   the shape of the shell's `big_picture::nav::input::NavInput`, for a
//!   navigation that keeps the hold sessions itself (the shell's). The
//!   [`nav_input_adapter!`] macro writes the conversion into the shell's
//!   enum;
//! - [`BigPictureInput`]: the same service plus the hold sessions, as
//!   [`NavAction`]s answered by a callback.

pub mod backend;
pub mod hub;
pub mod input;
pub mod input_mode;
pub mod layout;
pub mod nav_input;
pub mod navigation;
pub mod raw;
pub mod repeat;
pub mod service;
pub mod types;

pub use hub::{GamepadHub, HubEvent, HubEventKind, Pace};
pub use input::BigPictureInput;
pub use layout::{gamepad_layout, Layout, Platform};
pub use nav_input::{NavInput, NavInputStream};
pub use navigation::{HoldButton, NavAction, NavigationInput};
pub use raw::{Gamepads, RawButton, RawGamepad};
pub use service::{GamepadInfo, GamepadService, GamepadState};
pub use types::*;
