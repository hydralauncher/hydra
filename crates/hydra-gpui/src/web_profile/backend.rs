//! No web renderer in this build: the GPUI profile stays.

use gpui::{App, Window};

pub const NAME: &str = "none";
pub const LABEL: &str = "GPUI";

pub fn available() -> bool {
    false
}

pub fn open(_url: &str, _cx: &mut App) {}

pub fn show(_cx: &mut App) {}

pub fn hide(_cx: &mut App) {}

pub fn set_frame(_frame: (f32, f32, f32, f32), _window: &mut Window) {}

pub fn main_moved() {}
