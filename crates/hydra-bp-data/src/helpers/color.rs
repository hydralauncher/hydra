//! The dominant colour helpers of `hydra_core::dominant_color` (the 48x48
//! sample, the quantised buckets, the vibrancy score, the accent boost and
//! the contrast check), re-exported so the pages find every helper in one
//! place.
//!
//! - [`dominant_color`] works on the decoded picture (the caller loads it
//!   and keeps the cache).
//! - [`contrast_text_color`]: `var(--primary)` or `var(--background)`.

pub use hydra_core::dominant_color::{
    ContrastText, SAMPLE_SIZE, contrast_text_color, dominant_color, dominant_color_of_pixels,
    parse_hex_color,
};
