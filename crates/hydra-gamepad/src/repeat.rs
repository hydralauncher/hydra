//! The repeat timings of a held direction or bumper.

/// How long a direction is held before it starts repeating, in ms.
pub const GAMEPAD_REPEAT_INITIAL_DELAY: u64 = 400;
/// The period of the repeats, in ms.
pub const GAMEPAD_REPEAT_INTERVAL: u64 = 81;

/// Held directions repeat at a single steady rate: there is no warm-up
/// ramp, so the first repeat is already as fast as every one after it.
pub fn gamepad_repeat_interval() -> u64 {
    GAMEPAD_REPEAT_INTERVAL
}
