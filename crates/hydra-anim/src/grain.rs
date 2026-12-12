//! Film grain: a tile of black and white specks, for a backdrop.

use image::{Rgba, RgbaImage};

/// The most opaque a speck gets, of 255.
const MAX_ALPHA: f32 = 46.0;
/// How opaque a speck one standard deviation out is, of 255.
const DEVIATION: f32 = 15.0;

/// A `side` x `side` tile. The same every time.
pub fn tile(side: u32) -> RgbaImage {
    // xorshift32
    let mut state = 0x9e37_79b9_u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 8) as f32 / (1 << 24) as f32
    };
    RgbaImage::from_fn(side, side, |_, _| {
        // Box-Muller: normally distributed
        let radius = (-2.0 * next().max(1e-6).ln()).sqrt();
        let value = radius * (std::f32::consts::TAU * next()).cos();
        let level = if value > 0.0 { 255 } else { 0 };
        let alpha = (value.abs() * DEVIATION).min(MAX_ALPHA) as u8;
        Rgba([level, level, level, alpha])
    })
}
