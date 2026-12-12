//! A value shown as text in a dashed outline that turns into a text field.
//!
//! At rest: the trigger (the value, or the placeholder after its icon) in a
//! 1px outline of 6px dashes and 5px gaps with 10px corners, white at 0.3
//! (#fff while focused, 0.2s). A starts editing (`start_editing`): the
//! field holds the value, takes the focus and opens the virtual keyboard on
//! the next frame; the outline's dashes join into a solid line (0.35s), its
//! corners go to 6px and it turns #dadbe1 (0.2s).
//!
//! While editing: A opens the keyboard again, Enter (or the keyboard's
//! Enter) commits, B and Escape revert (`revert`), and leaving the field
//! commits unless the keyboard types into it. `commit` closes the keyboard
//! and keeps the value when it is unchanged or empty (unless
//! `allow_empty`), else calls `on_save` and stops editing when it returns
//! true. Typing at `max_length` flashes the limit: the outline in `--error`
//! and a 300ms wiggle (`wiggle`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, Styled, Window, div, img, prelude::*, px,
};
use gpui_elements::editable_text::text_input;
use hydra_bp_nav::FocusOverrides;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

use super::input::InputState;
use super::{fx, icon, virtual_keyboard};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;
use crate::theme::hsla;

/// How long the limit flashes.
const LIMIT_FEEDBACK_MS: f32 = 300.;
/// How long the dashes take to join, and the corners and the colour to
/// change.
const JOIN_MS: f32 = 350.;
const SHAPE_MS: f32 = 200.;

/// The field's look: the trigger and the input share it.
#[derive(Clone, Copy)]
pub struct Look {
    pub font_size: f32,
    pub weight: FontWeight,
    pub line_height: Option<f32>,
    /// The vertical padding (`0 12px` by default; the lightbox's
    /// description: `8px 12px`).
    pub pad_y: f32,
}

impl Look {
    /// The default: 15px / 600, padded `0 12px`.
    pub const BASE: Look = Look {
        font_size: 15.,
        weight: FontWeight::SEMIBOLD,
        line_height: None,
        pad_y: 0.,
    };
    /// The screenshot lightbox's description: 1.25rem / 700 / 1.3, padded
    /// `8px 12px`.
    pub const DESCRIPTION: Look = Look {
        font_size: 20.,
        weight: FontWeight::BOLD,
        line_height: Some(26.),
        pad_y: 8.,
    };
}

/// Saves a value: true when it was taken (editing stops).
pub type OnSave = Rc<dyn Fn(String, &mut Window, &mut App) -> bool>;

pub struct InlineTextField {
    pub focus_id: String,
    /// The field's label (not drawn).
    #[allow(dead_code)]
    pub label: SharedString,
    pub value: String,
    pub placeholder: SharedString,
    pub max_length: usize,
    pub allow_empty: bool,
    pub disabled: bool,
    /// The placeholder's icon (shown while there is no value).
    pub icon: Option<(&'static str, f32)>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub navigation_order: Option<f64>,
    pub sanitize: Option<fn(&str) -> String>,
    pub on_save: OnSave,
    pub look: Look,
    /// The field's width (its outline is drawn at that size).
    pub width: f32,
}

struct Editing {
    input: InputState,
    /// The field had the keyboard focus last frame (its blur commits).
    had_focus: bool,
    /// The draft last seen (a longer one at the limit flashes it).
    seen: String,
    committing: bool,
}

#[derive(Default)]
struct FieldState {
    editing: Option<Editing>,
    /// Since when the limit flashes.
    limit: Option<Instant>,
}

thread_local! {
    static FIELDS: RefCell<HashMap<String, FieldState>> = RefCell::new(HashMap::new());
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Whether the field under `focus_id` is being edited.
pub fn is_editing(focus_id: &str) -> bool {
    FIELDS.with(|f| {
        f.borrow()
            .get(focus_id)
            .is_some_and(|s| s.editing.is_some())
    })
}

/// Stops every edit (the screenshot shown changed).
pub fn reset_all() {
    FIELDS.with(|f| f.borrow_mut().clear());
}

/// The input takes the focus and the keyboard opens on it.
fn open_keyboard(focus_id: &str, window: &mut Window, cx: &mut App) {
    let focus = FIELDS.with(|f| {
        f.borrow()
            .get(focus_id)
            .and_then(|s| s.editing.as_ref())
            .map(|e| e.input.focus.clone())
    });
    if let Some(focus) = focus {
        focus.focus(window, cx);
        virtual_keyboard::request_open(focus.downgrade(), window);
    }
}

/// Starts editing: the draft is the value; the focus and the keyboard on
/// the next frame.
fn start_editing(
    focus_id: String,
    value: String,
    max_length: usize,
    window: &mut Window,
    cx: &mut App,
) {
    let input = InputState::new_in(cx);
    input.set_value(&value, cx);
    input.info_mut().focus_item = Some(focus_id.clone());
    input.info_mut().max_length = Some(max_length);
    FIELDS.with(|f| {
        let mut f = f.borrow_mut();
        let state = f.entry(focus_id.clone()).or_default();
        state.editing = Some(Editing {
            input,
            had_focus: false,
            seen: value,
            committing: false,
        });
    });
    window.on_next_frame(move |window, cx| {
        nav::set_focus(&focus_id, window);
        open_keyboard(&focus_id, window, cx);
        redraw(cx);
    });
    redraw(cx);
}

/// The keyboard leaves the input, without giving the focus back.
fn close_keyboard(focus_id: &str, window: &mut Window) {
    let focus = FIELDS.with(|f| {
        f.borrow()
            .get(focus_id)
            .and_then(|s| s.editing.as_ref())
            .map(|e| e.input.focus.clone())
    });
    if let Some(focus) = focus {
        virtual_keyboard::request_close(&focus, false, window);
    }
}

fn finish(focus_id: &str) {
    FIELDS.with(|f| {
        if let Some(state) = f.borrow_mut().get_mut(focus_id) {
            state.editing = None;
        }
    });
}

/// Reverts: the keyboard closes, the draft goes, the focus comes back to
/// the field on the next frame.
fn revert(focus_id: String, window: &mut Window, cx: &mut App) {
    close_keyboard(&focus_id, window);
    finish(&focus_id);
    window.on_next_frame(move |window, _| {
        nav::set_focus(&focus_id, window);
    });
    redraw(cx);
}

/// Commits the draft: an unchanged or empty one (unless `allow_empty`)
/// stops editing, any other goes to `on_save`.
fn commit(
    focus_id: String,
    value: String,
    allow_empty: bool,
    on_save: OnSave,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(draft) = FIELDS.with(|f| {
        let mut f = f.borrow_mut();
        let editing = f.get_mut(&focus_id)?.editing.as_mut()?;
        if editing.committing {
            return None;
        }
        Some(editing.input.value(cx))
    }) else {
        return;
    };
    let next = draft.trim().to_string();
    if next == value.trim() || (next.is_empty() && !allow_empty) {
        close_keyboard(&focus_id, window);
        finish(&focus_id);
        redraw(cx);
        return;
    }
    FIELDS.with(|f| {
        if let Some(e) = f
            .borrow_mut()
            .get_mut(&focus_id)
            .and_then(|s| s.editing.as_mut())
        {
            e.committing = true;
        }
    });
    close_keyboard(&focus_id, window);
    let saved = on_save(next, window, cx);
    FIELDS.with(|f| {
        if let Some(state) = f.borrow_mut().get_mut(&focus_id) {
            if saved {
                state.editing = None;
            } else if let Some(e) = state.editing.as_mut() {
                e.committing = false;
            }
        }
    });
    redraw(cx);
}

/// The draft follows the input: the sanitized text cut to the limit; a
/// longer one at the limit flashes it.
fn sync_draft(
    focus_id: &str,
    sanitize: Option<fn(&str) -> String>,
    max_length: usize,
    cx: &mut App,
) {
    let update = FIELDS.with(|f| {
        let mut f = f.borrow_mut();
        let state = f.get_mut(focus_id)?;
        let editing = state.editing.as_mut()?;
        let raw = editing.input.value(cx);
        if raw == editing.seen {
            return None;
        }
        let cleaned = sanitize.map_or_else(|| raw.clone(), |s| s(&raw));
        let grew = raw.chars().count() > editing.seen.chars().count();
        if cleaned.chars().count() >= max_length && grew {
            state.limit = Some(Instant::now());
        }
        let kept: String = cleaned.chars().take(max_length).collect();
        editing.seen = kept.clone();
        (kept != raw).then(|| (editing.input.text.clone(), kept))
    });
    if let Some((text, kept)) = update {
        text.update(cx, |t, cx| t.emplace(&kept, cx));
    }
}

/// The outline at its stage: `join` 0 dashed .. 1 solid, `editing` 0 .. 1
/// for the corner, `color` the stroke, `alpha` its opacity.
fn outline(
    width: f32,
    height: f32,
    scale: f32,
    join: f32,
    shape: f32,
    color: [u8; 3],
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    // quantized: a transition shows 16 steps (the art cache keeps them)
    let q = |v: f32| (v.clamp(0., 1.) * 16.).round() / 16.;
    let (join, shape) = (q(join), q(shape));
    stroke_outline(
        width,
        height,
        scale,
        6. + 5. * join,
        5. - 5. * join,
        10. - 4. * shape,
        color,
    )
}

/// The outline: a 1px rounded rectangle inset 0.5px, stroked with `dash` /
/// `gap` dashes from the top edge's start, clockwise.
pub fn stroke_outline(
    w: f32,
    h: f32,
    scale: f32,
    dash: f32,
    gap: f32,
    radius: f32,
    color: [u8; 3],
) -> Option<std::sync::Arc<gpui::RenderImage>> {
    let (dw, dh) = ((w * scale).round() as u32, (h * scale).round() as u32);
    let key = format!(
        "bp-inline-outline:{dw}x{dh}:{dash}:{gap}:{radius}:{:02x}{:02x}{:02x}",
        color[0], color[1], color[2]
    );
    art::art(&key, move |_| {
        let (x0, y0) = (0.5 * scale, 0.5 * scale);
        let (rw, rh) = (dw as f32 - scale, dh as f32 - scale);
        let r = (radius * scale).min(rw / 2.).min(rh / 2.);
        let (dash, gap) = (dash * scale, gap * scale);
        let straight_w = rw - 2. * r;
        let straight_h = rh - 2. * r;
        let arc = std::f32::consts::FRAC_PI_2 * r;
        let mut out = image::RgbaImage::new(dw.max(1), dh.max(1));
        for (px_, py_, p) in out.enumerate_pixels_mut() {
            let (x, y) = (px_ as f32 + 0.5 - x0, py_ as f32 + 0.5 - y0);
            // the nearest point of the outline and the arc length there
            let (dist, s) = if x >= r && x <= r + straight_w && (y < rh / 2.) {
                (y.abs(), x - r)
            } else if y >= r && y <= r + straight_h && x >= rw / 2. {
                ((x - rw).abs(), straight_w + arc + (y - r))
            } else if x >= r && x <= r + straight_w {
                (
                    (y - rh).abs(),
                    straight_w + arc + straight_h + arc + (r + straight_w - x),
                )
            } else if y >= r && y <= r + straight_h {
                (
                    x.abs(),
                    2. * straight_w + straight_h + 3. * arc + (r + straight_h - y),
                )
            } else {
                // a corner: (centre, the arc's start along the path)
                let (cx, cy, base, from) = if x > rw / 2. && y < rh / 2. {
                    (r + straight_w, r, straight_w, -std::f32::consts::FRAC_PI_2)
                } else if x > rw / 2. {
                    (
                        r + straight_w,
                        r + straight_h,
                        straight_w + arc + straight_h,
                        0.,
                    )
                } else if y > rh / 2. {
                    (
                        r,
                        r + straight_h,
                        2. * straight_w + 2. * arc + straight_h,
                        std::f32::consts::FRAC_PI_2,
                    )
                } else {
                    (
                        r,
                        r,
                        2. * straight_w + 2. * straight_h + 3. * arc,
                        std::f32::consts::PI,
                    )
                };
                let (dx, dy) = (x - cx, y - cy);
                let mut angle = dy.atan2(dx) - from;
                while angle < 0. {
                    angle += std::f32::consts::TAU;
                }
                (((dx * dx + dy * dy).sqrt() - r).abs(), base + angle * r)
            };
            let stroke = (scale * 0.5 + 0.5 - dist).clamp(0., 1.);
            if stroke <= 0. {
                continue;
            }
            let on = if gap <= 0.01 {
                1.
            } else {
                let phase = s.rem_euclid(dash + gap);
                (dash - phase + 0.5).clamp(0., 1.) * (phase + 0.5).clamp(0., 1.)
            };
            let alpha = stroke * on;
            if alpha > 0. {
                p.0 = [color[0], color[1], color[2], (alpha * 255.).round() as u8];
            }
        }
        Some(Made::from(out))
    })
    .image()
}

/// The limit's wiggle (300ms, `ease` per step): 0, -3px at 25%, 3px at
/// 75%, 0.
fn wiggle(t: f32) -> f32 {
    let ease = crate::theme::ease;
    if t < 0.25 {
        -3. * ease(t / 0.25)
    } else if t < 0.75 {
        -3. + 6. * ease((t - 0.25) / 0.5)
    } else {
        3. - 3. * ease((t - 0.75) / 0.25)
    }
}

impl InlineTextField {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let InlineTextField {
            focus_id,
            label: _,
            value,
            placeholder,
            max_length,
            allow_empty,
            disabled,
            icon: glyph,
            navigation_overrides,
            navigation_order,
            sanitize,
            on_save,
            look,
            width,
        } = self;
        let scale = window.scale_factor();
        let now = Instant::now();
        let focused = nav::is_focused(&focus_id);
        let (editing_input, limit_since) = FIELDS.with(|f| {
            let f = f.borrow();
            let state = f.get(&focus_id);
            (
                state
                    .and_then(|s| s.editing.as_ref())
                    .map(|e| (e.input.text.clone(), e.input.focus.clone(), e.had_focus)),
                state.and_then(|s| s.limit),
            )
        });
        let editing = editing_input.is_some();
        // the limit flashes for LIMIT_FEEDBACK_MS
        let limit_t = limit_since
            .map(|since| now.duration_since(since).as_secs_f32() * 1000. / LIMIT_FEEDBACK_MS)
            .filter(|t| *t < 1.);
        if limit_t.is_some() {
            window.request_animation_frame();
        }

        // the outline's transitions
        let stroke_on = fx::level(
            &format!("{focus_id}-stroke"),
            focused || editing,
            SHAPE_MS,
            crate::theme::ease,
            window,
        );
        let join = fx::level(
            &format!("{focus_id}-join"),
            editing,
            JOIN_MS,
            crate::theme::ease,
            window,
        );
        let shape = fx::level(
            &format!("{focus_id}-shape"),
            editing,
            SHAPE_MS,
            crate::theme::ease,
            window,
        );
        let (color, alpha) = if limit_t.is_some() {
            ([0xe1, 0x1d, 0x48], 1.)
        } else if editing {
            ([0xda, 0xdb, 0xe1], 1.)
        } else {
            ([0xff, 0xff, 0xff], 0.3 + 0.7 * stroke_on)
        };
        let outline_img = outline(width, 44f32.max(0.), scale, join, shape, color);

        let text_style = |d: gpui::Div| {
            d.text_size(px(look.font_size))
                .line_height(look.line_height.map_or_else(
                    || theme::normal_line_height(look.font_size),
                    |l| px(l).into(),
                ))
                .font_weight(look.weight)
        };

        // the input's blur commits; its text follows the limit
        if let Some((_, focus, had_focus)) = &editing_input {
            let has_focus = focus.is_focused(window);
            let blurred = *had_focus && !has_focus && !virtual_keyboard::is_target(focus);
            FIELDS.with(|f| {
                if let Some(e) = f
                    .borrow_mut()
                    .get_mut(&focus_id)
                    .and_then(|s| s.editing.as_mut())
                {
                    e.had_focus = has_focus;
                }
            });
            let (id, value, save) = (focus_id.clone(), value.clone(), on_save.clone());
            window.on_next_frame(move |window, cx| {
                sync_draft(&id, sanitize, max_length, cx);
                if blurred {
                    commit(id, value, allow_empty, save, window, cx);
                }
            });
        }

        // primary: open the keyboard while editing, else start editing
        let press = {
            let (id, value) = (focus_id.clone(), value.clone());
            Handler::new(move |window, cx| {
                if disabled {
                    return;
                }
                if is_editing(&id) {
                    open_keyboard(&id, window, cx);
                } else {
                    start_editing(id.clone(), value.clone(), max_length, window, cx);
                }
            })
        };
        // B reverts while the field's layer is on top
        if editing {
            let id = focus_id.clone();
            let mut actions = ScreenActions::default();
            actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| revert(id.clone(), window, cx),
            )));
            nav::screen_actions(format!("{focus_id}-editing-back"), actions);
        }

        let content: AnyElement = match &editing_input {
            Some((text, _, _)) => {
                let (submit_id, submit_value, submit_save) =
                    (focus_id.clone(), value.clone(), on_save.clone());
                let escape_id = focus_id.clone();
                // the form's submit: the keyboard's Enter and a physical one
                FIELDS.with(|f| {
                    if let Some(e) = f.borrow().get(&focus_id).and_then(|s| s.editing.as_ref()) {
                        let (id, value, save) = (focus_id.clone(), value.clone(), on_save.clone());
                        e.input.info_mut().submit = Some(Handler::new(move |window, cx| {
                            commit(
                                id.clone(),
                                value.clone(),
                                allow_empty,
                                save.clone(),
                                window,
                                cx,
                            )
                        }));
                    }
                });
                text_style(div())
                    .id(SharedString::from(format!("{focus_id}-input-box")))
                    .flex_1()
                    .min_w_0()
                    .min_h(px(44.))
                    .flex()
                    .items_center()
                    .px(px(theme::spacing(3.)))
                    .py(px(look.pad_y))
                    .capture_action(
                        move |_: &gpui_elements::editable_text::actions::Enter, window, cx| {
                            cx.stop_propagation();
                            commit(
                                submit_id.clone(),
                                submit_value.clone(),
                                allow_empty,
                                submit_save.clone(),
                                window,
                                cx,
                            );
                        },
                    )
                    .capture_action(
                        move |_: &gpui_elements::editable_text::actions::Escape, window, cx| {
                            cx.stop_propagation();
                            revert(escape_id.clone(), window, cx);
                        },
                    )
                    .child(
                        text_input(SharedString::from(format!("{focus_id}-input")))
                            .grayscale_text()
                            .state(text.downgrade())
                            .placeholder(placeholder.clone())
                            .placeholder_color(theme::text_secondary())
                            .selection_color(hsla(theme::rgba8(0x3e, 0x62, 0xc0, 1.0)))
                            .caret_color(hsla(theme::text()))
                            .caret_w(px(1.))
                            .flex_1()
                            .min_w_0()
                            .text_color(theme::text())
                            .whitespace_nowrap(),
                    )
                    .into_any_element()
            }
            None => {
                let filled = !value.is_empty();
                let text = if filled {
                    SharedString::from(value.clone())
                } else {
                    placeholder.clone()
                };
                text_style(div())
                    .flex_1()
                    .min_w_0()
                    .min_h(px(44.))
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(2.)))
                    .px(px(theme::spacing(3.)))
                    .py(px(look.pad_y))
                    .text_color(if filled {
                        theme::text()
                    } else {
                        theme::text_secondary()
                    })
                    .when(disabled, |d| d.opacity(0.5))
                    .when(nav::pointer_events() && !disabled, |d| d.cursor_pointer())
                    .when_some(glyph.filter(|_| !filled), |d, (name, size)| {
                        d.child(icon(name, size, theme::text_secondary()))
                    })
                    .child(div().min_w_0().child(text))
                    .into_any_element()
            }
        };

        let mut item = FocusItem::new(focus_id.clone())
            .navigation_state(if disabled {
                hydra_bp_nav::NavigationNodeState::Disabled
            } else {
                hydra_bp_nav::NavigationNodeState::Active
            })
            .primary(press.clone())
            .on_click(press);
        if let Some(overrides) = navigation_overrides {
            item = item.navigation_overrides(overrides);
        }
        if let Some(order) = navigation_order {
            item = item.navigation_order(order);
        }
        let shift = limit_t.map_or(0., wiggle);
        item.wrap(
            div()
                .id(SharedString::from(focus_id))
                .relative()
                .flex()
                .items_center()
                .w(px(width))
                .min_h(px(44.))
                .when(shift != 0., |d| {
                    d.transform(ElementTransform::translate(px(shift), px(0.)))
                })
                .children(outline_img.map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                        .opacity(alpha)
                }))
                .child(content),
        )
        .into_any_element()
    }
}
