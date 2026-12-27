//! macOS has no web profile yet: `AVAILABLE` keeps the native profile page
//! in its place. GPUI draws the whole window in one Metal layer, so a
//! WKWebView above it would cover the menus, modals and toasts drawn over
//! the page; it needs a hole in that layer, like the Windows one.

use gpui::{
    App, Bounds, CursorStyle, Keystroke, Modifiers, MouseButton, Pixels, ScrollDelta, Window,
};

pub const AVAILABLE: bool = false;

pub fn open(_url: &str, _script: &str, _cx: &mut App) {}

pub fn evaluate(_script: &str) {}

pub fn show(_cx: &mut App) {}

pub fn hide(_cx: &mut App) {}

pub fn set_frame(_frame: Bounds<Pixels>, _window: &mut Window) {}

pub fn paint(_bounds: Bounds<Pixels>, _window: &mut Window) {}

pub fn cursor() -> CursorStyle {
    CursorStyle::Arrow
}

pub fn mouse_move(_position: (f32, f32), _modifiers: &Modifiers) {}

pub fn leave() {}

pub fn mouse_button(
    _position: (f32, f32),
    _button: MouseButton,
    _down: bool,
    _modifiers: &Modifiers,
) {
}

pub fn scroll(_position: (f32, f32), _delta: ScrollDelta, _modifiers: &Modifiers) {}

pub fn focus(_focused: bool) {}

pub fn key(_keystroke: &Keystroke, _down: bool) {}
