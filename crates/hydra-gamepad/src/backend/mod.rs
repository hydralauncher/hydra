//! Where the controllers' data comes from.
//!
//! A backend reports slots of [`RawGamepad`] shaped like the W3C Gamepad
//! API's `Gamepad` objects: the same kind of ids, button order and values.
//!
//! - Windows: `sdl`, SDL3's gamepad API (XInput, DirectInput,
//!   Windows.Gaming.Input and its own HID drivers for DualShock / DualSense
//!   and Switch Pro), with the SDL controller database. A controller SDL has
//!   a mapping for is rebuilt into the W3C standard layout; one it has no
//!   mapping for falls back to its raw joystick buttons, hat and first
//!   stick, when it looks like a pad.
//! - Windows, only when SDL fails to start: [`xinput`] calls XInput
//!   directly (the id `Xbox 360 Controller (XInput STANDARD GAMEPAD)`, 17
//!   buttons with the Guide button, triggers as analog buttons, rumble);
//!   [`gilrs`] reads the rest.
//! - Linux: [`gilrs`] (feature `gilrs`), which maps devices with the SDL
//!   controller database, rebuilt into the W3C standard layout and an id
//!   built from the device's name, vendor and product.

use std::collections::HashMap;

use crate::layout::Platform;
use crate::raw::{Gamepads, RawGamepad};

#[cfg(feature = "gilrs")]
pub mod gilrs;
#[cfg(windows)]
mod sdl;
#[cfg(windows)]
pub mod xinput;

/// A source of controllers, owned by the sampler thread.
pub trait Backend {
    /// Fills `out` with the controllers connected right now, each with a
    /// key that stays the same while that controller stays connected.
    fn sample(&mut self, out: &mut Vec<(DeviceKey, RawGamepad)>);

    /// Starts or changes a dual-rumble effect (both magnitudes 0 stops it).
    /// False when the device cannot rumble or is gone.
    fn rumble(&mut self, key: DeviceKey, weak: f64, strong: f64) -> bool;

    /// The hub only watches for a controller or its Guide button: the
    /// backend lets go of what makes the computer wake up more often.
    fn set_background(&mut self, _background: bool) {}
}

/// Which backend a device belongs to, and its id there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeviceKey {
    /// An XInput user index (0 to 3).
    XInput(u32),
    /// A gilrs gamepad id.
    Gilrs(usize),
    #[cfg(windows)]
    Sdl(u32),
    /// For tests and fakes.
    Other(u64),
}

/// The platform whose layout tables fit what [`default_backends`] reports.
///
/// The Linux tables in [`crate::layout`] read raw joydev numbering; the
/// gilrs backend already reports the standard layout there, so the
/// platform-neutral tables are the right ones for its data.
pub fn layout_platform() -> Platform {
    if cfg!(target_os = "linux") {
        Platform::Unknown
    } else {
        Platform::current()
    }
}

/// The backends of this platform, in the order they take slots.
pub fn default_backends() -> Vec<Box<dyn Backend>> {
    #[cfg(windows)]
    if let Some(backend) = sdl::SdlBackend::new() {
        return vec![Box::new(backend)];
    }

    #[allow(unused_mut)]
    let mut backends: Vec<Box<dyn Backend>> = Vec::new();
    #[cfg(windows)]
    backends.push(Box::new(xinput::XInputBackend::new()));
    #[cfg(feature = "gilrs")]
    if let Some(backend) = gilrs::GilrsBackend::new() {
        backends.push(Box::new(backend));
    }
    backends
}

/// Gives each device a `Gamepad.index` slot when it appears, kept until it
/// disconnects. A slot is never reused: a controller that reconnects takes
/// the next new index.
#[derive(Debug, Default)]
pub struct SlotAllocator {
    slots: HashMap<DeviceKey, usize>,
    next_index: usize,
}

impl SlotAllocator {
    /// Places the sampled devices in their slots.
    pub fn assign(&mut self, devices: Vec<(DeviceKey, RawGamepad)>) -> Gamepads {
        self.slots
            .retain(|key, _| devices.iter().any(|(device, _)| device == key));

        let mut gamepads = Gamepads::default();
        for (key, gamepad) in devices {
            let index = *self.slots.entry(key).or_insert_with(|| {
                let index = self.next_index;
                self.next_index += 1;
                index
            });
            gamepads.insert(index, gamepad);
        }
        gamepads
    }

    /// The device in a slot.
    pub fn device(&self, index: usize) -> Option<DeviceKey> {
        self.slots
            .iter()
            .find_map(|(&key, &slot)| (slot == index).then_some(key))
    }
}
