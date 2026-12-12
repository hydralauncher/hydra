//! A value shown as text in a dashed outline that turns into a field on
//! click. The outline's dashes join into a solid line while editing (dash
//! and gap `6 5` to `11 0` over 0.35s, the radius 8 to 6 and the stroke
//! color over 0.2s, all `ease`); typing or pasting past `max_len` wiggles
//! the field 3px (0.3s) with the stroke in the error color. Enter saves,
//! Escape cancels, leaving the field saves; an empty value only saves with
//! `allow_empty`, an unchanged one just closes.
//!
//! The owner's `on_save` answers at once whether the field may close. Call
//! [`InlineEdit::sync`] from the owner's render with the current state.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Rgba, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, prelude::*, px,
};
use gpui_elements::editable_text::actions::{Enter, Escape};
use gpui_elements::editable_text::{
    EditableTextState, StringStorage, TextChanged, text_area, text_input,
};

use crate::components::input_viewport::{area_viewport, input_viewport};
use crate::components::title_tip::title;
use crate::theme::{self, Tween, ease, hex, white};

/// The limit feedback: the wiggle and the red stroke.
const LIMIT_MS: f32 = 300.0;
/// The dashes joining into a line.
const JOIN_MS: f32 = 350.0;
/// The radius and the stroke color.
const SHAPE_MS: f32 = 200.0;
/// The description's outline fading in and out.
const OUTLINE_FADE_MS: f32 = 150.0;
/// How far the wiggle moves.
const WIGGLE: f32 = 3.0;
/// The outline's dash and gap at rest.
const DASH: f32 = 6.0;
const GAP: f32 = 5.0;

/// The caller's variant of the field's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// The plain field: 40px (76px multiline), 14px text.
    Plain,
    /// The screenshot lightbox's description: the panel's 18px / 600
    /// description, no padding and no outline until it is edited.
    Description,
    /// The screenshot review item's title: an 18px / 600 one-line title,
    /// 36px, as wide as its text.
    Title,
}

pub type SaveFn = Rc<dyn Fn(String, &mut App) -> bool>;

pub struct Options {
    pub id: SharedString,
    pub label: SharedString,
    /// defaults to the label
    pub placeholder: Option<SharedString>,
    pub max_len: usize,
    pub allow_empty: bool,
    pub multiline: bool,
    pub sanitize: Option<fn(&str) -> String>,
    pub variant: Variant,
}

struct Editing {
    state: Entity<EditableTextState>,
    /// the value as last accepted (each edit is checked against it)
    value: String,
    locked_width: Option<f32>,
    _subs: Vec<Subscription>,
}

/// A color transition (the stroke's, 0.2s `ease`).
#[derive(Clone, Copy)]
struct ColorTween {
    from: Rgba,
    to: Rgba,
    t: Tween,
}

impl ColorTween {
    fn new(c: Rgba) -> Self {
        Self {
            from: c,
            to: c,
            t: Tween::new(1.0, SHAPE_MS, ease),
        }
    }

    fn value(&self, now: Instant) -> Rgba {
        theme::mix(self.from, self.to, self.t.value(now))
    }

    fn set(&mut self, to: Rgba, now: Instant) {
        if self.to == to {
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.t.jump(0.0);
        self.t.set(1.0, now);
    }

    fn running(&self, now: Instant) -> bool {
        self.t.running(now)
    }
}

pub struct InlineEdit {
    opts: Options,
    initial: String,
    disabled: bool,
    saving: bool,
    on_save: SaveFn,
    editing: Option<Editing>,
    hovered: bool,
    /// the root's width, measured each frame (the editing width locks to it)
    width: Rc<Cell<f32>>,
    join: Tween,
    shape: Tween,
    outline: Tween,
    stroke: ColorTween,
    limit_at: Option<Instant>,
    trigger_focus: FocusHandle,
    /// focus the trigger on the next frame (a finished edit restores focus)
    focus_trigger: bool,
    /// focus the field on the next frame (editing started)
    focus_input: bool,
}

impl InlineEdit {
    pub fn new(opts: Options, initial: impl Into<String>, cx: &mut Context<Self>) -> Self {
        let rest = theme::border();
        Self {
            opts,
            initial: initial.into(),
            disabled: false,
            saving: false,
            on_save: Rc::new(|_, _| true),
            editing: None,
            hovered: false,
            width: Rc::new(Cell::new(0.0)),
            join: Tween::new(0.0, JOIN_MS, ease),
            shape: Tween::new(0.0, SHAPE_MS, ease),
            outline: Tween::new(0.0, OUTLINE_FADE_MS, ease),
            stroke: ColorTween::new(rest),
            limit_at: None,
            trigger_focus: cx.focus_handle(),
            focus_trigger: false,
            focus_input: false,
        }
    }

    /// The owner's current value, disabled and saving state, and save
    /// callback.
    pub fn sync(
        &mut self,
        initial: &str,
        disabled: bool,
        saving: bool,
        on_save: SaveFn,
        cx: &mut Context<Self>,
    ) {
        self.on_save = on_save;
        if self.initial != initial || self.disabled != disabled || self.saving != saving {
            self.initial = initial.to_string();
            self.disabled = disabled;
            self.saving = saving;
            cx.notify();
        }
    }

    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    /// The field has the keyboard (keys typed into it aren't the page's).
    pub fn input_focused(&self, window: &Window, cx: &App) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|e| e.state.read(cx).focus_handle(cx).is_focused(window))
    }

    fn placeholder(&self) -> SharedString {
        self.opts
            .placeholder
            .clone()
            .unwrap_or_else(|| self.opts.label.clone())
    }

    /// The width locks to what it is now; the field opens with the value
    /// and the caret at its end.
    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.editing.is_some() {
            return;
        }
        let state = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
        state.update(cx, |s, cx| s.emplace(&self.initial, cx));
        let handle = state.read(cx).focus_handle(cx);
        let subs = vec![
            cx.subscribe(&state, |this: &mut Self, _, _: &TextChanged, cx| {
                this.on_changed(cx)
            }),
            cx.on_blur(&handle, window, |this: &mut Self, window, cx| {
                this.commit(false, window, cx)
            }),
        ];
        let width = self.width.get();
        self.editing = Some(Editing {
            state,
            value: self.initial.clone(),
            locked_width: (width > 0.0).then_some(width),
            _subs: subs,
        });
        self.focus_input = true;
        cx.notify();
    }

    fn finish(&mut self, restore_focus: bool, cx: &mut Context<Self>) {
        self.editing = None;
        self.limit_at = None;
        self.focus_trigger = restore_focus;
        cx.notify();
    }

    /// Escape: closes without saving.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.finish(true, cx);
        }
    }

    /// Enter, or leaving the field.
    fn commit(&mut self, restore_focus: bool, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        if self.saving {
            return;
        }
        let value = editing.value.clone();
        if (!self.opts.allow_empty && value.trim().is_empty()) || value == self.initial {
            self.finish(restore_focus, cx);
            return;
        }
        if (self.on_save)(value, cx) {
            self.finish(restore_focus, cx);
        }
    }

    /// The edit just made, checked against `max_len` and `sanitize`: what
    /// was inserted is cut to the room left (the limit signals when it
    /// didn't fit), then sanitized.
    fn on_changed(&mut self, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_mut() else {
            return;
        };
        let current = editing.state.read(cx).as_str().to_string();
        if current == editing.value {
            return;
        }
        let (start, old_end, new_end) = diff(&editing.value, &current);
        let inserted = &current[start..new_end];
        let kept = utf16_len(&editing.value) - utf16_len(&editing.value[start..old_end]);
        let room = self.opts.max_len.saturating_sub(kept);
        let over = utf16_len(inserted) > room;
        let mut fixed = if over {
            cut_utf16(inserted, room).to_string()
        } else {
            inserted.to_string()
        };
        if let Some(sanitize) = self.opts.sanitize {
            fixed = sanitize(&fixed);
        }
        if fixed != inserted {
            editing
                .state
                .update(cx, |s, cx| s.replace_bytes(start..new_end, &fixed, cx));
        }
        editing.value = editing.state.read(cx).as_str().to_string();
        if over {
            self.signal_limit();
        }
        cx.notify();
    }

    /// The wiggle restarts.
    fn signal_limit(&mut self) {
        self.limit_at = Some(Instant::now());
    }

    fn limit_active(&self, now: Instant) -> bool {
        self.limit_at
            .is_some_and(|at| now.duration_since(at).as_secs_f32() * 1000.0 < LIMIT_MS)
    }
}

impl Focusable for InlineEdit {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.editing {
            Some(e) => e.state.read(cx).focus_handle(cx),
            None => self.trigger_focus.clone(),
        }
    }
}

/// The wiggle: 0, -3, 3, -3, 3, 0 at every fifth, each step eased.
fn wiggle(elapsed_ms: f32) -> f32 {
    const STOPS: [f32; 6] = [0.0, -WIGGLE, WIGGLE, -WIGGLE, WIGGLE, 0.0];
    let t = (elapsed_ms / LIMIT_MS).clamp(0.0, 1.0) * 5.0;
    let i = (t.floor() as usize).min(4);
    let local = ease(t - i as f32);
    STOPS[i] + (STOPS[i + 1] - STOPS[i]) * local
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The longest prefix of `s` at most `units` UTF-16 code units long (never
/// half a character).
fn cut_utf16(s: &str, units: usize) -> &str {
    let mut used = 0;
    for (i, c) in s.char_indices() {
        used += c.len_utf16();
        if used > units {
            return &s[..i];
        }
    }
    s
}

/// The byte ranges where two texts differ: (start, old end, new end).
fn diff(old: &str, new: &str) -> (usize, usize, usize) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, a), b)| a == b)
        .last()
        .map_or(0, |((i, a), _)| i + a.len_utf8());
    let max_suffix = (old.len() - prefix).min(new.len() - prefix);
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |acc, n| {
            *acc += n;
            Some(*acc)
        })
        .take_while(|n| *n <= max_suffix)
        .last()
        .unwrap_or(0);
    (prefix, old.len() - suffix, new.len() - suffix)
}

impl Render for InlineEdit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let editing = self.editing.is_some();
        let variant = self.opts.variant;
        let multiline = self.opts.multiline;
        if std::mem::take(&mut self.focus_input)
            && let Some(e) = &self.editing
        {
            let handle = e.state.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
        if std::mem::take(&mut self.focus_trigger) && !editing {
            window.focus(&self.trigger_focus, cx);
        }
        // ---- the outline's state
        let limit = self.limit_active(now);
        if self.limit_at.is_some() && !limit {
            self.limit_at = None;
        }
        let stroke = if limit {
            hex(theme::ERROR)
        } else if editing {
            hex(0xdadbe1)
        } else if self.hovered && !self.disabled {
            white(0.5)
        } else {
            theme::border()
        };
        self.stroke.set(stroke, now);
        let target = if editing { 1.0 } else { 0.0 };
        self.join.set(target, now);
        self.shape.set(target, now);
        self.outline.set(target, now);
        let join = self.join.value(now);
        let radius = 8.0 - 2.0 * self.shape.value(now);
        let outline_opacity = if variant == Variant::Description {
            self.outline.value(now)
        } else {
            1.0
        };
        let dx = self.limit_at.map_or(0.0, |at| {
            wiggle(now.duration_since(at).as_secs_f32() * 1000.0)
        });
        if limit
            || self.join.running(now)
            || self.shape.running(now)
            || self.outline.running(now)
            || self.stroke.running(now)
        {
            window.request_animation_frame();
        }
        let dash = DASH + GAP * join;
        let gap = GAP * (1.0 - join);
        let outline = div()
            .absolute()
            .inset_0()
            .rounded(px(radius))
            .border_1()
            .border_color(self.stroke.value(now))
            .when(gap > 0.01, |d| {
                d.border_dashed()
                    .border_dashed_length(dash)
                    .border_dashed_gap(gap)
            })
            .when(outline_opacity < 0.999, |d| d.opacity(outline_opacity));
        // ---- the text (18px / 600 for the description and the title)
        let (size, weight) = match variant {
            Variant::Plain => (theme::BODY_SIZE, FontWeight::NORMAL),
            Variant::Description | Variant::Title => (theme::BODY_SIZE + 4.0, FontWeight::BOLD),
        };
        let pad_x = if variant == Variant::Description && !editing {
            0.0
        } else {
            12.0
        };
        let id = self.opts.id.clone();
        let body: AnyElement = match &self.editing {
            Some(e) => {
                let input_id = SharedString::from(format!("{id}-input"));
                let field = if multiline {
                    text_area(input_id).w_full().flex_1().line_height(px(20.))
                } else {
                    text_input(input_id).w_full()
                };
                let field = field
                    .state(e.state.downgrade())
                    .accepts_input(!self.saving)
                    .placeholder(self.placeholder())
                    .placeholder_color(hex(0x757575))
                    .caret_color(theme::hsla(hex(0xdadbe1)))
                    .caret_w(px(1.))
                    .text_size(px(size))
                    .font_weight(weight)
                    .text_color(hex(theme::MUTED));
                let field = if multiline {
                    area_viewport(field, &e.state).scrollbar_margin(px(12.), px(10.))
                } else {
                    input_viewport(field, &e.state)
                };
                div()
                    .id(SharedString::from(format!("{id}-box")))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.))
                    .when(multiline, |d| d.py(px(10.)).flex().flex_col())
                    .when(!multiline, |d| {
                        d.h(px(if variant == Variant::Title {
                            36.0
                        } else {
                            38.0
                        }))
                        .flex()
                        .items_center()
                    })
                    .cursor_text()
                    .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                        cx.stop_propagation();
                        this.commit(true, window, cx);
                    }))
                    .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                        cx.stop_propagation();
                        this.cancel(cx);
                    }))
                    .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                        // Shift+Enter too: every Enter saves
                        if ev.keystroke.key == "enter" {
                            cx.stop_propagation();
                            this.commit(true, window, cx);
                        }
                    }))
                    .when(self.saving, |d| d.opacity(theme::DISABLED_OPACITY))
                    .child(field)
                    .into_any_element()
            }
            None => {
                let filled = !self.initial.is_empty();
                let text: SharedString = if filled {
                    self.initial.clone().into()
                } else {
                    self.placeholder()
                };
                let label = self.opts.label.clone();
                let tip = (text != label).then_some(label);
                let color = if variant == Variant::Description || filled {
                    hex(theme::MUTED)
                } else {
                    hex(theme::BODY)
                };
                let disabled = self.disabled;
                let trigger = div()
                    .id(SharedString::from(format!("{id}-trigger")))
                    .track_focus(&self.trigger_focus)
                    .flex_1()
                    .min_w_0()
                    .px(px(pad_x))
                    .flex()
                    .when(multiline, |d| {
                        d.items_start().py(px(10.)).line_height(px(20.))
                    })
                    .when(!multiline, |d| d.items_center())
                    .when(variant == Variant::Description, |d| {
                        d.line_height(gpui::relative(1.35))
                    })
                    .text_size(px(size))
                    .font_weight(weight)
                    .text_color(color)
                    .map(|d| {
                        if disabled {
                            d.opacity(theme::DISABLED_OPACITY)
                                .cursor(gpui::CursorStyle::OperationNotAllowed)
                        } else {
                            d.cursor_pointer()
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)))
                        }
                    })
                    .child(match variant {
                        Variant::Title => div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(text)
                            .into_any_element(),
                        _ => div().min_w_0().child(text).into_any_element(),
                    });
                match tip {
                    Some(tip) => title(trigger, tip).into_any_element(),
                    None => trigger.into_any_element(),
                }
            }
        };
        let width_cell = self.width.clone();
        let locked = self.editing.as_ref().and_then(|e| e.locked_width);
        let min_h = match (variant, multiline) {
            (Variant::Description, _) => 0.0,
            (Variant::Title, _) => 36.0,
            (Variant::Plain, true) => 76.0,
            (Variant::Plain, false) => 40.0,
        };
        div()
            .id(ElementId::Name(format!("{id}-field").into()))
            .relative()
            .left(px(dx))
            .flex()
            .min_w_0()
            .min_h(px(min_h))
            .when(variant == Variant::Title, |d| d.self_start().max_w_full())
            .when_some(locked, |d, w| d.w(px(w)).flex_none())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .child(outline)
            .child(body)
            .child(
                canvas(
                    move |b, _, _| width_cell.set(f32::from(b.size.width)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}

/// A field in an entity of its own.
pub fn new(opts: Options, initial: impl Into<String>, cx: &mut App) -> Entity<InlineEdit> {
    let initial = initial.into();
    cx.new(|cx| InlineEdit::new(opts, initial, cx))
}
