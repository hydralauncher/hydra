//! The on-screen keyboard that opens when a text field takes the focus in
//! gamepad mode, types into it, and closes on B, Escape, Enter, physical
//! typing, a press outside or the mouse taking over.
//!
//! The layouts, ids, shortcut labels and wrap-around overrides are
//! `hydra_bp_nav::virtual_keyboard`. Here: the keyboard's state and effects
//! (focus in / out, the hotkeys, the accelerated holds of X, LB and RB), the
//! dock with its 180ms height / opacity / y / scale motion, the keys and
//! their 240ms pulse.
//!
//! The field keeps the keyboard focus while the navigation focus walks the
//! keys.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, ElementTransform, FocusHandle, FontWeight, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, WeakFocusHandle, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use hydra_bp_nav::helpers::{GAMEPAD_REPEAT_INITIAL_DELAY, get_gamepad_repeat_interval};
use hydra_bp_nav::input_mode::InputMode;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::virtual_keyboard::{
    self as vk, KeyKind, KeyPosition, Layer as KeyLayer, LayoutKey,
    VIRTUAL_KEYBOARD_AVOIDANCE_MARGIN, VIRTUAL_KEYBOARD_BACKSPACE_KEY_ID,
    VIRTUAL_KEYBOARD_ENTER_KEY_ID, VIRTUAL_KEYBOARD_FIRST_KEY_ID, VIRTUAL_KEYBOARD_LAYER_ID,
    VIRTUAL_KEYBOARD_REGION_ID, VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID,
};

use super::input::{self, Field};
use super::modal::out_quint;
use super::outline;
use crate::big_picture::app::BigPicture;
use crate::big_picture::motion::{Tween, ease_out};
use crate::big_picture::nav::input::{Listen, PadButton, is_button_pressed, listen};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;

/// A pressed key's pulse (ease-out).
const PULSE_MS: f32 = 240.;
/// The dock's enter / exit (cubic-bezier(0.22, 1, 0.36, 1)).
const MOTION_MS: f32 = 180.;

/// A field's identity: its focus handle, held weakly.
type FieldKey = WeakFocusHandle;

thread_local! {
    /// The field the keyboard types into.
    static TARGET: RefCell<Option<FieldKey>> = const { RefCell::new(None) };
    /// A field's primary action opening the keyboard, for the next frame.
    static PENDING_OPEN: RefCell<Option<FieldKey>> = const { RefCell::new(None) };
}

fn set_store_target(key: Option<FieldKey>) {
    TARGET.with(|t| *t.borrow_mut() = key);
}

/// The keyboard types into that field.
pub fn is_target(field: &FocusHandle) -> bool {
    TARGET.with(|t| t.borrow().as_ref().is_some_and(|key| key == field))
}

/// Opens the keyboard on a field, on the next frame.
pub fn request_open(key: FieldKey, window: &mut Window) {
    PENDING_OPEN.with(|p| *p.borrow_mut() = Some(key));
    window.refresh();
}

thread_local! {
    /// A close asked by a field's owner, and whether it restores the focus.
    static PENDING_CLOSE: RefCell<Option<(FieldKey, bool)>> = const { RefCell::new(None) };
}

/// Closes the keyboard if it types into `field`: runs before the next
/// frame.
pub fn request_close(field: &FocusHandle, restore_focus: bool, window: &mut Window) {
    if is_target(field) {
        PENDING_CLOSE.with(|p| *p.borrow_mut() = Some((field.downgrade(), restore_focus)));
        window.refresh();
    }
}

fn same(a: &Option<FieldKey>, b: &FocusHandle) -> bool {
    a.as_ref().is_some_and(|a| a == b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayoutMode {
    Floating,
    /// The dock takes its place in the layout and the page above it shrinks.
    Avoiding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Hold {
    Backspace,
    Left,
    Right,
}

impl Hold {
    fn button(self) -> PadButton {
        match self {
            Hold::Backspace => PadButton::X,
            Hold::Left => PadButton::LeftBumper,
            Hold::Right => PadButton::RightBumper,
        }
    }
}

/// A key's background: transitions between its resting colors.
struct KeyBg {
    from: Rgba,
    to: Rgba,
    t: Tween,
}

pub struct VirtualKeyboardState {
    target: Option<Field>,
    shift: bool,
    layer: KeyLayer,
    layout_mode: LayoutMode,
    /// The pulsing key and when its animation started.
    pulse: Option<(String, Instant)>,
    /// The field the keyboard was just closed on: its focus doesn't open it
    /// again until the focus leaves it.
    suppressed: Option<FieldKey>,
    /// The field the keyboard opened on (its blur closes the keyboard).
    active: Option<FieldKey>,
    /// Whether the navigation focus goes back when the keyboard's layer
    /// goes.
    restore_on_unmount: bool,
    /// The layer switched: where the focus was, for the key to focus on the
    /// new layer.
    pending_layer_focus: Option<KeyPosition>,
    /// The field that had the keyboard focus last frame (focus in / out).
    last_focused: Option<FieldKey>,
    /// Check on the next frame whether the focus left.
    focus_out_check: Option<FieldKey>,
    /// The field to focus again on the next frame (after a close that keeps
    /// it).
    refocus: Option<gpui::FocusHandle>,
    /// The input mode last frame.
    mode_seen: InputMode,
    /// The dock's presence: 0 gone, 1 shown.
    motion: Tween,
    /// What the dock showed when it began to leave (the exit renders it).
    shown_layer: KeyLayer,
    shown_shift: bool,
    /// The running accelerated holds and their generation.
    holds: HashMap<Hold, u64>,
    hold_generation: u64,
    hovered_key: Option<String>,
    key_bgs: RefCell<HashMap<String, KeyBg>>,
    /// The avoidance checks after it opened (two frames, then 200ms).
    opened_at: Option<Instant>,
    avoid_checks: u8,
    /// The keyboard is placed left of the target's side anchor, this far
    /// from the right edge.
    side_inset: Option<f32>,
    /// The side anchor it was computed for.
    side_anchor_seen: Option<String>,
    /// The dock's height 250ms after an open.
    last_dock_h: f32,
}

impl Default for VirtualKeyboardState {
    fn default() -> Self {
        VirtualKeyboardState {
            target: None,
            shift: false,
            layer: KeyLayer::Alphabetic,
            layout_mode: LayoutMode::Floating,
            pulse: None,
            suppressed: None,
            active: None,
            restore_on_unmount: true,
            pending_layer_focus: None,
            last_focused: None,
            focus_out_check: None,
            refocus: None,
            mode_seen: InputMode::Gamepad,
            motion: Tween::new(0., MOTION_MS, out_quint),
            shown_layer: KeyLayer::Alphabetic,
            shown_shift: false,
            holds: HashMap::new(),
            hold_generation: 0,
            hovered_key: None,
            key_bgs: RefCell::new(HashMap::new()),
            opened_at: None,
            avoid_checks: 0,
            side_inset: None,
            side_anchor_seen: None,
            last_dock_h: FALLBACK_DOCK_HEIGHT,
        }
    }
}

impl VirtualKeyboardState {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }

    fn mounted(&self, now: Instant) -> bool {
        self.target.is_some() || self.motion.running(now)
    }
}

/// The dock's geometry at a window size (narrow at 960px and under).
struct Metrics {
    narrow: bool,
    pad_top: f32,
    pad_side: f32,
    pad_bottom: f32,
    aside_w: f32,
    aside_h: f32,
    gap: f32,
    row_h: f32,
    col_w: f32,
    font: f32,
}

/// The layout's left edge: the sidebar spacer and its margin.
fn layout_left() -> f32 {
    crate::big_picture::layout::sidebar::COLLAPSED_WIDTH + theme::spacing(4.)
}

/// The keyboard's widest, its side gutters, the dock height assumed until
/// one is measured, and when it is measured after an open.
const MAX_WIDTH: f32 = 1200.;
const HORIZONTAL_GUTTER: f32 = 64.;
const FALLBACK_DOCK_HEIGHT: f32 = 480.;
const SETTLE_DELAY_MS: f32 = 250.;

/// The dock's metrics; `side_inset` places the keyboard left of a side
/// anchor.
fn metrics(window: &Window, side_inset: Option<f32>) -> Metrics {
    let viewport = f32::from(window.viewport_size().width);
    let narrow = viewport <= 960.;
    let (pad_top, pad_side, pad_bottom) = if narrow {
        (theme::spacing(2.), theme::spacing(4.), theme::spacing(3.))
    } else {
        (theme::spacing(3.), theme::spacing(8.), theme::spacing(5.))
    };
    // width: min(1200px, calc(100vw - 64px)) (narrow: 100vw - 32px), and
    // the flex item shrinks to the dock's content box; placed left:
    // `width: min(1200px, 100%)` and `padding-right: inset + 16px`
    let wanted = if side_inset.is_some() {
        MAX_WIDTH
    } else if narrow {
        viewport - theme::spacing(8.)
    } else {
        (viewport - theme::spacing(16.)).min(MAX_WIDTH)
    };
    let pad_right = side_inset.map_or(pad_side, |inset| inset + theme::spacing(4.));
    let content = viewport - layout_left() - pad_side - pad_right;
    let aside_w = wanted.min(content).max(0.);
    let (gap, row_h, font) = if narrow {
        (theme::SPACING_UNIT, 60., 14.)
    } else {
        (theme::spacing(2.), 65., 16.)
    };
    let inner = aside_w - 2. - 2. * theme::spacing(4.);
    let columns = vk::VIRTUAL_KEYBOARD_COLUMNS as f32;
    let col_w = ((inner - gap * (columns - 1.)) / columns).max(0.);
    let aside_h = 2. + 2. * theme::spacing(4.) + 5. * row_h + 4. * gap;
    Metrics {
        narrow,
        pad_top,
        pad_side,
        pad_bottom,
        aside_w,
        aside_h,
        gap,
        row_h,
        col_w,
        font,
    }
}

/// How much of the window's bottom the open keyboard takes.
pub fn open_height(window: &Window) -> f32 {
    let m = metrics(window, None);
    m.pad_top + m.aside_h + m.pad_bottom
}

/// `color-mix(in srgb, var(--primary) <p>%, var(--secondary))`
fn primary_mix(p: f32) -> Rgba {
    crate::theme::mix(theme::secondary(), theme::primary(), p)
}

/// A key's resting background.
fn key_bg(kind: &KeyKind, hovered: bool, active: bool) -> Rgba {
    let character = matches!(kind, KeyKind::Character(_));
    if character {
        if hovered || active {
            theme::secondary_hover()
        } else {
            theme::secondary()
        }
    } else if hovered || active {
        primary_mix(0.14)
    } else {
        primary_mix(0.08)
    }
}

/// A key's pulse: from `--secondary-hover` to `--secondary`, interpolated
/// premultiplied.
fn pulse_bg(p: f32) -> Rgba {
    let from = theme::secondary_hover();
    let to = theme::secondary();
    let alpha = from.alpha + (to.alpha - from.alpha) * p;
    let channel = |a: f32, b: f32| {
        let premultiplied = a * from.alpha + (b * to.alpha - a * from.alpha) * p;
        if alpha > 0. {
            premultiplied / alpha
        } else {
            0.
        }
    };
    Rgba::new(
        channel(from.red, to.red),
        channel(from.green, to.green),
        channel(from.blue, to.blue),
        alpha,
    )
}

/// The previous character boundary before `index` (one step of the caret).
fn prev_boundary(text: &str, index: usize) -> usize {
    text[..index.min(text.len())]
        .char_indices()
        .next_back()
        .map_or(0, |(i, _)| i)
}

fn next_boundary(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    text[index..]
        .chars()
        .next()
        .map_or(text.len(), |c| index + c.len_utf8())
}

impl BigPicture {
    fn keyboard_enabled() -> bool {
        crate::app::preferences()
            .get("bigPictureVirtualKeyboardEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// Opens the keyboard on `field` (in gamepad mode, while the preference
    /// is on).
    fn keyboard_open(&mut self, field: Field, window: &mut Window) {
        if !Self::keyboard_enabled() || nav::input_mode() != InputMode::Gamepad {
            return;
        }
        let now = Instant::now();
        let kb = &mut self.keyboard;
        kb.suppressed = None;
        let is_new = !same(&kb.active, &field.focus);
        kb.active = Some(field.focus.downgrade());
        kb.restore_on_unmount = true;
        set_store_target(Some(field.focus.downgrade()));
        if is_new {
            kb.layer = KeyLayer::Alphabetic;
            kb.shift = false;
            kb.layout_mode = LayoutMode::Floating;
        }
        if kb.target.is_none() {
            // the dock enters from height 0, opacity 0
            kb.motion.set(1., now);
            kb.opened_at = Some(now);
            kb.avoid_checks = 0;
        }
        kb.target = Some(field);
        // the render keeps the motion's frames coming
        window.refresh();
    }

    /// Closes the keyboard: `restore_focus` gives the navigation focus back,
    /// `refocus_target` then focuses the field again on the next frame.
    pub(in crate::big_picture) fn keyboard_close(
        &mut self,
        restore_focus: bool,
        refocus_target: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let Some(current) = self.keyboard.target.take() else {
            // the shared target may be set without an open keyboard
            set_store_target(None);
            return;
        };
        let kb = &mut self.keyboard;
        kb.restore_on_unmount = restore_focus;
        kb.focus_out_check = None;
        kb.shown_layer = kb.layer;
        kb.shown_shift = kb.shift;
        let focused = current.focus.is_focused(window);
        let mut dismissed = false;
        if restore_focus {
            kb.suppressed = Some(current.focus.downgrade());
            if !refocus_target && focused {
                window.focus(&self.root_focus, cx);
            }
        } else {
            kb.suppressed = Some(current.focus.downgrade());
            if focused {
                window.focus(&self.root_focus, cx);
            }
            dismissed = true;
        }
        let kb = &mut self.keyboard;
        kb.active = None;
        set_store_target(None);
        kb.shift = false;
        kb.layer = KeyLayer::Alphabetic;
        kb.layout_mode = LayoutMode::Floating;
        kb.pulse = None;
        kb.holds.clear();
        kb.hold_generation += 1;
        kb.motion.set(0., now);
        if restore_focus && refocus_target {
            kb.refocus = Some(current.focus.clone());
        }
        window.refresh();
        // the header search closes with it
        if dismissed && current.focus == self.header.search.focus {
            self.header_keyboard_dismissed(window, cx);
        }
        cx.notify();
    }

    fn pulse_key(&mut self, id: String) {
        // the pulse starts again on the next frame
        let start = Instant::now() + Duration::from_millis(16);
        self.keyboard.pulse = Some((id, start));
    }

    /// The live target, or the keyboard closes (the field is gone).
    fn keyboard_target(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Field> {
        let target = self.keyboard.target.clone()?;
        if target.text.upgrade().is_none() || input::field(&target.focus.downgrade()).is_none() {
            self.keyboard_close(false, true, window, cx);
            return None;
        }
        Some(target)
    }

    fn keyboard_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(
            &mut gpui_elements::editable_text::EditableTextState,
            &mut Context<gpui_elements::editable_text::EditableTextState>,
        ),
    ) -> bool {
        let Some(target) = self.keyboard_target(window, cx) else {
            return false;
        };
        let Some(text) = target.text.upgrade() else {
            return false;
        };
        // the field takes the focus back
        if !target.focus.is_focused(window) {
            window.focus(&target.focus, cx);
        }
        text.update(cx, edit);
        true
    }

    /// Types `value` over the selection.
    fn keyboard_insert(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let max_length = self
            .keyboard
            .target
            .as_ref()
            .and_then(|t| t.info.max_length);
        let value = value.to_string();
        if self.keyboard_edit(window, cx, move |state, cx| {
            let text = state.as_str().to_string();
            let (anchor, caret) = state.selection_bytes();
            let (start, end) = (anchor.min(caret), anchor.max(caret));
            // the max length counts what stays
            let allowed: String = match max_length {
                Some(max) => {
                    let kept = text.chars().count() - text[start..end].chars().count();
                    value.chars().take(max.saturating_sub(kept)).collect()
                }
                None => value,
            };
            if allowed.is_empty() {
                return;
            }
            state.replace_bytes(start..end, &allowed, cx);
        }) {
            self.keyboard.shift = false;
        }
    }

    /// Deletes the selection, or the character before the caret.
    fn keyboard_backspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keyboard_edit(window, cx, |state, cx| {
            let text = state.as_str().to_string();
            let (anchor, caret) = state.selection_bytes();
            let (start, end) = (anchor.min(caret), anchor.max(caret));
            if start == 0 && end == 0 {
                return;
            }
            let from = if start == end {
                prev_boundary(&text, start)
            } else {
                start
            };
            state.replace_bytes(from..end, "", cx);
        });
    }

    /// Clears the field.
    fn keyboard_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keyboard_edit(window, cx, |state, cx| state.emplace("", cx));
    }

    /// Moves the caret one character, or to the selection's edge.
    fn keyboard_move_cursor(&mut self, left: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.keyboard_edit(window, cx, move |state, cx| {
            let text = state.as_str().to_string();
            let (anchor, caret) = state.selection_bytes();
            let (start, end) = (anchor.min(caret), anchor.max(caret));
            let next = match (left, start == end) {
                (true, true) => prev_boundary(&text, start),
                (true, false) => start,
                (false, true) => next_boundary(&text, end),
                (false, false) => end,
            };
            state.move_to(next, cx);
        });
    }

    /// Enter: a single-line field submits its form and the keyboard closes.
    fn keyboard_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.keyboard_target(window, cx) else {
            return;
        };
        if target.info.rich {
            // the rich text editor: its form's submit, or a new line
            match target.info.submit.clone() {
                Some(submit) => window.defer(cx, move |window, cx| (submit.0)(window, cx)),
                None => self.keyboard_insert("\n", window, cx),
            }
            return;
        }
        if target.focus == self.header.search.focus {
            // the header search's submit
            self.submit_search(window, cx);
        } else if let Some(submit) = target.info.submit.clone() {
            // another owner's form: its handler updates its own view
            window.defer(cx, move |window, cx| (submit.0)(window, cx));
        }
        self.keyboard_close(true, true, window, cx);
    }

    /// Switches between the letters and the symbols.
    fn keyboard_toggle_layer(&mut self) {
        let kb = &mut self.keyboard;
        let layout = vk::layout(kb.layer);
        let current = nav::current_focus_id();
        let position = match vk::find_by_id(&layout, current.as_deref()) {
            Some(key) => vk::key_position(key),
            None => vk::key_position(
                vk::find_by_id(&layout, Some(VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID))
                    .unwrap_or(&layout[0]),
            ),
        };
        kb.pending_layer_focus = Some(position);
        kb.layer = match kb.layer {
            KeyLayer::Alphabetic => {
                kb.shift = false;
                KeyLayer::Symbols
            }
            KeyLayer::Symbols => KeyLayer::Alphabetic,
        };
    }

    /// A key press.
    fn keyboard_key(&mut self, key: &LayoutKey, window: &mut Window, cx: &mut Context<Self>) {
        self.pulse_key(vk::key_id(&key.kind));
        match &key.kind {
            KeyKind::Character(value) => {
                let value = if self.keyboard.shift {
                    value.to_uppercase()
                } else {
                    value.clone()
                };
                self.keyboard_insert(&value, window, cx);
            }
            KeyKind::Space => self.keyboard_insert(" ", window, cx),
            KeyKind::Backspace => self.keyboard_backspace(window, cx),
            KeyKind::Clear => self.keyboard_clear(window, cx),
            KeyKind::Enter => self.keyboard_enter(window, cx),
            KeyKind::CursorLeft => self.keyboard_move_cursor(true, window, cx),
            KeyKind::CursorRight => self.keyboard_move_cursor(false, window, cx),
            KeyKind::ToggleLayer => self.keyboard_toggle_layer(),
            KeyKind::Shift => self.keyboard.shift = !self.keyboard.shift,
        }
        cx.notify();
    }

    /// The back hotkey: the sidebar search keeps the focus, any other field
    /// loses it.
    fn keyboard_hotkey_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keep = self
            .keyboard
            .target
            .as_ref()
            .is_some_and(|t| t.info.sidebar_library_search);
        let header = self
            .keyboard
            .target
            .as_ref()
            .is_some_and(|t| t.focus == self.header.search.focus);
        self.keyboard_close(keep, keep, window, cx);
        if header {
            self.header_refocus_search_trigger();
            cx.notify();
        }
    }

    fn keyboard_hotkey(&mut self, kind: KeyKind, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            KeyKind::Space => {
                self.pulse_key(vk::key_id(&KeyKind::Space));
                self.keyboard_insert(" ", window, cx);
            }
            KeyKind::Shift => {
                if self.keyboard.layer != KeyLayer::Alphabetic {
                    return;
                }
                self.pulse_key(vk::key_id(&KeyKind::Shift));
                self.keyboard.shift = !self.keyboard.shift;
            }
            KeyKind::ToggleLayer => {
                self.pulse_key(VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID.to_string());
                self.keyboard_toggle_layer();
            }
            KeyKind::Enter => {
                self.pulse_key(VIRTUAL_KEYBOARD_ENTER_KEY_ID.to_string());
                self.keyboard_enter(window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn keyboard_hold_action(&mut self, hold: Hold, window: &mut Window, cx: &mut Context<Self>) {
        match hold {
            Hold::Backspace => {
                self.pulse_key(VIRTUAL_KEYBOARD_BACKSPACE_KEY_ID.to_string());
                self.keyboard_backspace(window, cx);
            }
            Hold::Left => self.keyboard_move_cursor(true, window, cx),
            Hold::Right => self.keyboard_move_cursor(false, window, cx),
        }
        cx.notify();
    }

    fn keyboard_hold_stop(&mut self, hold: Hold) {
        if self.keyboard.holds.remove(&hold).is_some() {
            self.keyboard.hold_generation += 1;
        }
    }

    /// An accelerated hold: once at the press, again after 400ms, then at
    /// the gamepad repeat interval while the button stays down.
    fn keyboard_hold_start(&mut self, hold: Hold, window: &mut Window, cx: &mut Context<Self>) {
        if self.keyboard.target.is_none() || self.keyboard.holds.contains_key(&hold) {
            return;
        }
        self.keyboard.hold_generation += 1;
        let generation = self.keyboard.hold_generation;
        self.keyboard.holds.insert(hold, generation);
        self.keyboard_hold_action(hold, window, cx);
        let handle = window.window_handle();
        cx.spawn(async move |this, cx| {
            let mut delay = GAMEPAD_REPEAT_INITIAL_DELAY as u64;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let live = cx
                    .update_window(handle, |_, window, cx| {
                        this.update(cx, |root, cx| {
                            let live = root.keyboard.holds.get(&hold) == Some(&generation)
                                && root.keyboard.target.is_some()
                                && is_button_pressed(hold.button());
                            if live {
                                root.keyboard_hold_action(hold, window, cx);
                            } else if root.keyboard.holds.get(&hold) == Some(&generation) {
                                root.keyboard.holds.remove(&hold);
                            }
                            live
                        })
                        .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !live {
                    return;
                }
                delay = get_gamepad_repeat_interval() as u64;
            }
        })
        .detach();
    }

    /// The header search's reaction to the keyboard closing.
    fn header_keyboard_dismissed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.header_dismiss_from_keyboard(window, cx);
    }

    /// The window's key down (capture phase) while the keyboard is open:
    /// Escape closes it (the field loses the focus, the navigation focus
    /// comes back), physical typing closes it and types.
    pub(in crate::big_picture) fn keyboard_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.keyboard.target.is_none() {
            if self.header_search_open() && event.keystroke.key == "escape" {
                self.close_search_keeping_focus(window, cx);
                return true;
            }
            return false;
        }
        let keystroke = &event.keystroke;
        if keystroke.key == "escape" {
            // handled: the navigation takes no back action from it
            let header_target = self
                .keyboard
                .target
                .as_ref()
                .is_some_and(|t| t.focus == self.header.search.focus);
            self.keyboard_close(true, false, window, cx);
            // the header search closes on the Escape too; when it was the
            // target, the navigation focus isn't restored
            if self.header_search_open() {
                if header_target {
                    self.keyboard.restore_on_unmount = false;
                }
                self.close_search_keeping_focus(window, cx);
            }
            return true;
        }
        // physical typing: a character, Backspace or Delete, without
        // Ctrl, Cmd or Alt
        let m = &keystroke.modifiers;
        if m.control || m.platform || m.alt {
            return false;
        }
        let typing = keystroke
            .key_char
            .as_ref()
            .is_some_and(|c| c.chars().count() == 1)
            || keystroke.key == "backspace"
            || keystroke.key == "delete";
        if typing {
            self.keyboard_close(true, true, window, cx);
        }
        false
    }

    /// The window's pointer down (capture phase): a press outside the field
    /// and the dock closes the keyboard.
    pub(in crate::big_picture) fn keyboard_pointer_down(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.keyboard.target.as_ref() else {
            return;
        };
        let in_target = target
            .info
            .focus_item
            .as_deref()
            .and_then(nav::item_bounds)
            .is_some_and(|b| b.contains(&position));
        if in_target || self.keyboard_dock_bounds(window).contains(&position) {
            return;
        }
        self.keyboard_close(false, true, window, cx);
    }

    /// The dock's box now (it grows from the bottom while it opens).
    pub(in crate::big_picture) fn keyboard_dock_bounds(
        &self,
        window: &Window,
    ) -> gpui::Bounds<gpui::Pixels> {
        let m = metrics(window, self.keyboard.side_inset);
        let viewport = window.viewport_size();
        let h = self.keyboard_dock_height(&m, Instant::now());
        let left = layout_left();
        gpui::Bounds::new(
            gpui::point(px(left), viewport.height - px(h)),
            gpui::size(viewport.width - px(left), px(h)),
        )
    }

    fn keyboard_dock_height(&self, m: &Metrics, now: Instant) -> f32 {
        let full = m.pad_top + m.aside_h + m.pad_bottom;
        // border-box: the padding stays when the height is under it
        (full * self.keyboard.motion.value(now)).max(m.pad_top + m.pad_bottom)
    }

    /// The keyboard's effects, once per frame before the shell renders.
    pub(in crate::big_picture) fn keyboard_effects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = nav::input_mode();
        // gamepad -> mouse blurs the field and closes
        if self.keyboard.mode_seen != mode {
            let was_gamepad = self.keyboard.mode_seen == InputMode::Gamepad;
            self.keyboard.mode_seen = mode;
            if was_gamepad && mode == InputMode::Mouse {
                if input::any_focused(window) {
                    window.focus(&self.root_focus, cx);
                }
                self.keyboard_close(false, true, window, cx);
            }
        }
        // the preference turned off
        if !Self::keyboard_enabled() && self.keyboard.target.is_some() {
            self.keyboard_close(false, true, window, cx);
        }
        // a close that keeps the field focuses it again, a frame later
        if let Some(refocus) = self.keyboard.refocus.take()
            && input::field(&refocus.downgrade()).is_some()
            && !refocus.is_focused(window)
        {
            window.focus(&refocus, cx);
        }
        // focus out / focus in
        let focused = input::focused_field(window);
        let focused_key = focused.as_ref().map(|f| f.focus.downgrade());
        if let Some(blurred) = self.keyboard.focus_out_check.take()
            && self.keyboard.active.as_ref() == Some(&blurred)
            && focused.is_none()
        {
            self.keyboard_close(false, true, window, cx);
        }
        if focused_key != self.keyboard.last_focused {
            let previous = std::mem::replace(&mut self.keyboard.last_focused, focused_key);
            if let Some(previous) = previous {
                if self.keyboard.suppressed.as_ref() == Some(&previous) {
                    self.keyboard.suppressed = None;
                } else if self.keyboard.active.as_ref() == Some(&previous) {
                    self.keyboard.focus_out_check = Some(previous);
                    window.request_animation_frame();
                }
            }
            if let Some(field) = focused.clone()
                && !same(&self.keyboard.suppressed, &field.focus)
            {
                self.keyboard_open(field, window);
            }
        }
        // a close asked by a field's owner
        if let Some((key, restore)) = PENDING_CLOSE.with(|p| p.borrow_mut().take())
            && self
                .keyboard
                .target
                .as_ref()
                .is_some_and(|t| t.focus.downgrade() == key)
        {
            self.keyboard_close(restore, restore, window, cx);
        }
        // a field's primary action opens the keyboard
        if let Some(key) = PENDING_OPEN.with(|p| p.borrow_mut().take())
            && let Some(field) = input::field(&key)
        {
            self.keyboard_open(field, window);
        }
        // the target is gone
        if self.keyboard.target.is_some() {
            self.keyboard_target(window, cx);
        }
        // the layer switched: focus the key closest to where the focus was
        // (once the new keys are laid out)
        if let Some(position) = self.keyboard.pending_layer_focus {
            let layout = vk::layout(self.keyboard.layer);
            let id = vk::closest_by_position(&layout, position)
                .map(|key| vk::key_id(&key.kind))
                .unwrap_or_else(|| VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID.to_string());
            if nav::item_bounds(&id).is_some() || self.keyboard.target.is_none() {
                self.keyboard.pending_layer_focus = None;
                if self.keyboard.target.is_some() {
                    nav::set_focus(&id, window);
                }
            } else {
                window.request_animation_frame();
            }
        }
        self.keyboard_side_inset(window);
        self.keyboard_avoidance(window);
    }

    /// The side placement: left of an anchor the centred keyboard would
    /// cover, with the dock height measured 250ms after an open.
    fn keyboard_side_inset(&mut self, window: &mut Window) {
        // closed: the leaving dock keeps its placement
        let Some(target) = self.keyboard.target.as_ref() else {
            return;
        };
        let anchor = target.info.side_anchor.clone();
        if let Some(opened) = self.keyboard.opened_at
            && opened.elapsed().as_secs_f32() * 1000. >= SETTLE_DELAY_MS
        {
            let m = metrics(window, self.keyboard.side_inset);
            self.keyboard.last_dock_h = m.pad_top + m.aside_h + m.pad_bottom;
        }
        let key = anchor.as_ref().map(|(id, _)| id.clone());
        if key == self.keyboard.side_anchor_seen && self.keyboard.side_inset.is_some() {
            return;
        }
        let Some((item, reach)) = anchor else {
            self.keyboard.side_inset = None;
            self.keyboard.side_anchor_seen = None;
            return;
        };
        let Some(rect) = nav::item_bounds(&item) else {
            // measured once it is laid out
            window.request_animation_frame();
            return;
        };
        self.keyboard.side_anchor_seen = key;
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let left = f32::from(rect.left()) - reach;
        let (right, bottom) = (vw, f32::from(rect.bottom()));
        let centered_w = MAX_WIDTH.min(vw - HORIZONTAL_GUTTER);
        let centered_left = (vw - centered_w) / 2.;
        let centered_top = vh - self.keyboard.last_dock_h;
        let covered =
            bottom > centered_top && right > centered_left && left < centered_left + centered_w;
        self.keyboard.side_inset = covered.then_some(vw - left);
    }

    /// Two frames and 200ms after it opened: a target behind the dock
    /// switches to the avoiding layout and scrolls above the keyboard.
    fn keyboard_avoidance(&mut self, window: &mut Window) {
        let Some(opened) = self.keyboard.opened_at else {
            return;
        };
        let Some(target) = self.keyboard.target.as_ref() else {
            self.keyboard.opened_at = None;
            return;
        };
        // no avoidance beside a side anchor
        if target.info.side_anchor.is_some() {
            return;
        }
        let elapsed = opened.elapsed().as_secs_f32() * 1000.;
        let due = match self.keyboard.avoid_checks {
            0 => elapsed >= 33.,
            1 => elapsed >= 200.,
            _ => {
                self.keyboard.opened_at = None;
                return;
            }
        };
        window.request_animation_frame();
        if !due {
            return;
        }
        self.keyboard.avoid_checks += 1;
        let Some(item) = target.info.focus_item.clone() else {
            return;
        };
        let Some(rect) = nav::item_bounds(&item) else {
            return;
        };
        let dock = self.keyboard_dock_bounds(window);
        if self.keyboard.layout_mode == LayoutMode::Floating && rect.intersects(&dock) {
            self.keyboard.layout_mode = LayoutMode::Avoiding;
        }
        if self.keyboard.layout_mode == LayoutMode::Avoiding {
            nav::scroll_item_above(
                &item,
                f32::from(dock.top()),
                VIRTUAL_KEYBOARD_AVOIDANCE_MARGIN as f32,
                window,
            );
        }
    }

    /// The keyboard's render: the screen actions and listeners while open,
    /// the navigation layer and the dock (a portal over the shell), and in
    /// the avoiding mode the dock's place at the bottom of the layout.
    pub(in crate::big_picture) fn render_virtual_keyboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        let now = Instant::now();
        let this = cx.entity().downgrade();
        let open = self.keyboard.target.is_some();

        // the keyboard's screen actions while open
        let mut actions = ScreenActions::default();
        if open {
            let back = this.clone();
            actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| {
                    let _ = back.update(cx, |root, cx| root.keyboard_hotkey_back(window, cx));
                },
            )));
            let space = this.clone();
            actions.press.y = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| {
                    let _ = space.update(cx, |root, cx| {
                        root.keyboard_hotkey(KeyKind::Space, window, cx)
                    });
                },
            )));
            for (button, kind) in [
                (PadButton::LeftStickPress, KeyKind::Shift),
                (PadButton::RightStickPress, KeyKind::ToggleLayer),
                (PadButton::RightTrigger, KeyKind::Enter),
            ] {
                let this = this.clone();
                listen(
                    format!("virtual-keyboard-{button:?}"),
                    Listen::Button(button),
                    Handler::new(move |window, cx| {
                        let kind = kind.clone();
                        let _ = this.update(cx, |root, cx| root.keyboard_hotkey(kind, window, cx));
                    }),
                );
            }
            for hold in [Hold::Backspace, Hold::Left, Hold::Right] {
                let started = this.clone();
                let released = this.clone();
                listen(
                    format!("virtual-keyboard-hold-{hold:?}"),
                    Listen::Button(hold.button()),
                    Handler::new(move |window, cx| {
                        let _ = started
                            .update(cx, |root, cx| root.keyboard_hold_start(hold, window, cx));
                    }),
                );
                listen(
                    format!("virtual-keyboard-hold-release-{hold:?}"),
                    Listen::ButtonReleased(hold.button()),
                    Handler::new(move |_, cx| {
                        let _ = released.update(cx, |root, _| root.keyboard_hold_stop(hold));
                    }),
                );
            }
        }
        nav::screen_actions_keyboard(actions);

        if !self.keyboard.mounted(now) {
            self.keyboard.key_bgs.borrow_mut().clear();
            return (None, None);
        }
        if self.keyboard.motion.running(now) {
            window.request_animation_frame();
        }
        let side_inset = self.keyboard.side_inset;
        let m = metrics(window, side_inset);
        let (layer, shift) = if open {
            (self.keyboard.layer, self.keyboard.shift)
        } else {
            (self.keyboard.shown_layer, self.keyboard.shown_shift)
        };
        let layout = vk::layout(layer);
        let overrides = vk::navigation_overrides(&layout);
        let pointer = nav::pointer_events();

        // a navigation layer with a grid group, outside the content region
        let keys = nav::elements::without_region(|| {
            Layer::new(VIRTUAL_KEYBOARD_LAYER_ID)
                .root_region(VIRTUAL_KEYBOARD_REGION_ID)
                .initial_focus(VIRTUAL_KEYBOARD_FIRST_KEY_ID)
                .restore_focus_on_unmount(self.keyboard.restore_on_unmount)
                .scope(|| {
                    Group::grid(VIRTUAL_KEYBOARD_REGION_ID).scope(|| {
                        layout
                            .iter()
                            .map(|key| {
                                self.render_key(
                                    key,
                                    layer,
                                    shift,
                                    &m,
                                    overrides.get(&vk::key_id(&key.kind)).cloned(),
                                    pointer,
                                    now,
                                    window,
                                    cx,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                })
        });

        let t = self.keyboard.motion.value(now);
        let dock_h = self.keyboard_dock_height(&m, now);
        // the keyboard: stretched to the dock's content box while the
        // dock grows (align-items: stretch), never under its padding
        let aside_h = (dock_h - m.pad_top - m.pad_bottom).max(2. + 2. * theme::spacing(4.));
        let (y, scale) = if open {
            // enters from y 32, scale 0.98 to y 0, scale 1
            (32. * (1. - t), 0.98 + 0.02 * t)
        } else {
            // leaves to y 24, scale 0.98
            (24. * (1. - t), 0.98 + 0.02 * t)
        };
        let gradient_top = crate::theme::mix(theme::background(), theme::secondary(), 0.78);
        let grid_h = 5. * m.row_h + 4. * m.gap;
        let grid_w = m.aside_w - 2. - 2. * theme::spacing(4.);
        let aside = div()
            .id("virtual-keyboard")
            .relative()
            .flex_none()
            .w(px(m.aside_w))
            .h(px(aside_h))
            .p(px(theme::spacing(4.)))
            .rounded(px(theme::spacing(4.)))
            .border_1()
            .border_color(theme::secondary_border())
            // the gradient over var(--background) composes to an opaque one
            .bg(linear_gradient(
                180.,
                linear_color_stop(gradient_top, 0.),
                linear_color_stop(theme::background(), 1.),
            ))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(24.), theme::black(0.58)).blur_radius(px(80. / 2.)),
            ])
            .transform(ElementTransform::translate(px(0.), px(y)).then_scale(scale))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                // the keys (overflow visible: the keys poke
                // out of the stretched aside while it grows)
                div()
                    .relative()
                    .flex_none()
                    .w(px(grid_w))
                    .h(px(grid_h))
                    .children(keys),
            );
        let dock = div()
            .id("virtual-keyboard-dock")
            .absolute()
            .left(px(layout_left()))
            .right_0()
            .bottom_0()
            .h(px(dock_h))
            .overflow_hidden()
            .flex()
            .flex_row()
            // placed left: at the start, clear of the anchor
            .map(|d| match side_inset {
                Some(inset) => d.justify_start().pr(px(inset + theme::spacing(4.))),
                None => d.justify_center().pr(px(m.pad_side)),
            })
            .pt(px(m.pad_top))
            .pb(px(m.pad_bottom))
            .pl(px(m.pad_side))
            .opacity(t)
            .when(t < 1., |d| d.opacity_group())
            .child(aside)
            .into_any_element();
        let spacer = (self.keyboard.layout_mode == LayoutMode::Avoiding)
            .then(|| div().flex_none().w_full().h(px(dock_h)).into_any_element());
        let _ = m.narrow;
        (Some(dock), spacer)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_key(
        &self,
        key: &LayoutKey,
        layer: KeyLayer,
        shift: bool,
        m: &Metrics,
        overrides: Option<hydra_bp_nav::FocusOverrides>,
        pointer: bool,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = vk::key_id(&key.kind);
        let x = (key.column - 1) as f32 * (m.col_w + m.gap);
        let y = (key.row - 1) as f32 * (m.row_h + m.gap);
        let w = key.column_span as f32 * m.col_w + (key.column_span - 1) as f32 * m.gap;
        let h = key.row_span as f32 * m.row_h + (key.row_span - 1) as f32 * m.gap;
        let label: SharedString = match &key.kind {
            KeyKind::Character(_) if layer == KeyLayer::Alphabetic && shift => {
                key.label.to_uppercase().into()
            }
            _ => key.label.clone().into(),
        };
        let shortcut = vk::shortcut_label(&key.kind, layer);
        let active = key.kind == KeyKind::Shift && shift;
        let hovered = pointer && self.keyboard.hovered_key.as_deref() == Some(id.as_str());

        // background: the pulse, else the resting color through its
        // 250ms ease-in-out transition
        let target = key_bg(&key.kind, hovered, active);
        let bg = {
            let mut bgs = self.keyboard.key_bgs.borrow_mut();
            let entry = bgs.entry(id.clone()).or_insert_with(|| KeyBg {
                from: target,
                to: target,
                t: Tween::new(1., 250., crate::theme::ease_in_out),
            });
            if entry.to != target {
                let current = crate::theme::mix(entry.from, entry.to, entry.t.value(now));
                entry.from = current;
                entry.to = target;
                entry.t.animate(0., 1., now);
            }
            if entry.t.running(now) {
                window.request_animation_frame();
            }
            crate::theme::mix(entry.from, entry.to, entry.t.value(now))
        };
        let bg = match &self.keyboard.pulse {
            Some((pulsing, start)) if *pulsing == id => {
                let elapsed = now.saturating_duration_since(*start).as_secs_f32() * 1000.;
                if now < *start {
                    window.request_animation_frame();
                    bg
                } else if elapsed < PULSE_MS {
                    window.request_animation_frame();
                    pulse_bg(ease_out(elapsed / PULSE_MS))
                } else {
                    bg
                }
            }
            _ => bg,
        };
        let focus_visible = nav::is_focus_visible(&id);
        // Text antialiasing once the keyboard is open: grayscale, but LCD
        // for the labels of q, a and the action keys but Backspace and
        // Clear, and the badges of Enter, 123# and Space.
        let label_lcd = match &key.kind {
            KeyKind::Character(value) => {
                layer == KeyLayer::Alphabetic && matches!(value.as_str(), "q" | "a")
            }
            KeyKind::Backspace | KeyKind::Clear => false,
            _ => true,
        };
        let badge_lcd = matches!(
            key.kind,
            KeyKind::Enter | KeyKind::ToggleLayer | KeyKind::Space
        );

        let this = cx.entity().downgrade();
        let pressed = key.clone();
        let click = Handler::new(move |window, cx| {
            let key = pressed.clone();
            let _ = this.update(cx, |root, cx| root.keyboard_key(&key, window, cx));
        });
        let hover_this = cx.entity().downgrade();
        let hover_id = id.clone();
        let el = div()
            .id(SharedString::from(id.clone()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .flex()
            .items_center()
            .justify_center()
            .px(px(theme::spacing(2.)))
            .rounded(px(theme::SPACING_UNIT))
            .bg(bg)
            .text_color(theme::text())
            .text_size(px(m.font))
            .line_height(px(16.59))
            .font_weight(FontWeight::NORMAL)
            .when(pointer, |d| {
                d.cursor_pointer().on_hover(move |hovered, _, cx| {
                    let hovered = *hovered;
                    let id = hover_id.clone();
                    let _ = hover_this.update(cx, |root, cx| {
                        if hovered {
                            root.keyboard.hovered_key = Some(id);
                        } else if root.keyboard.hovered_key.as_deref() == Some(id.as_str()) {
                            root.keyboard.hovered_key = None;
                        }
                        cx.notify();
                    });
                })
            })
            .child(
                // the label, line height 1
                div()
                    .when(!label_lcd, |d| d.grayscale_text())
                    .line_height(px(m.font))
                    .whitespace_nowrap()
                    .child(label.clone()),
            )
            .children(shortcut.map(|shortcut| {
                let (size, pad, font) = if m.narrow {
                    (18., theme::SPACING_UNIT, 9.)
                } else {
                    (20., theme::spacing(1.5), 10.)
                };
                div()
                    .when(!badge_lcd, |d| d.grayscale_text())
                    .absolute()
                    .right(px(theme::SPACING_UNIT))
                    .bottom(px(theme::SPACING_UNIT))
                    .flex()
                    .justify_center()
                    .min_w(px(size))
                    .h(px(size))
                    .px(px(pad))
                    .rounded(px(999.))
                    .text_color(theme::text_secondary())
                    .text_size(px(font))
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(size))
                    .whitespace_nowrap()
                    .child(shortcut)
            }))
            .when(focus_visible, |d| {
                d.child(outline(1., 2., theme::SPACING_UNIT, theme::primary()))
            });
        let mut item = FocusItem::new(id.clone())
            .label(label.to_string())
            .on_click(click);
        if let Some(overrides) = overrides {
            item = item.navigation_overrides(overrides);
        }
        item.wrap(el).into_any_element()
    }
}
