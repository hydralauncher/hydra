//! A select: the field and, open, its list in the shared menu surface
//! (`components::menu_surface`): as wide as the field (wider for a longer
//! option), 6px under it (above when there's more room there), the chosen
//! option's check in the leading slot, scrolling past 360px. The field:
//! 40px, radius 8, 1px border (white .5 hover, #dadbe1 while focused:
//! select-field--focused), the arrow 21px from the right, turning over while
//! the list opens. Opens on mousedown.
//!
//! The keyboard: a tab stop (no ring); closed, Up / Down / Left / Right /
//! Home / End and typed letters change the value at once, Space / Enter /
//! F4 / Alt+Up / Alt+Down open the list; open, Up / Down / Home / End move
//! the highlight, Enter / Space pick it, Tab picks it and moves on, Escape
//! closes.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, ElementTransform, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MotionDurationExt, MouseButton, MouseDownEvent, ParentElement, PathBuilder,
    Pixels, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, millis, point,
    px,
};

use crate::components::menu_surface::{self, Motion, Origin, Row};
use crate::overlay::{priority, window_layer};
use crate::theme::{self, ease, hex, white};

/// How a field looks besides its options (see `Select::render_with`).
#[derive(Clone, Copy, Default)]
pub struct SelectLook {
    pub fit_content: bool,
    pub disabled: bool,
}

/// A label's width in the field's 14px text.
fn label_width(text: &SharedString, window: &Window) -> f32 {
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::font(theme::FONT),
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    window
        .text_system()
        .shape_text(text.clone(), px(theme::BODY_SIZE), &[run], None, None)
        .map(|s| f32::from(s.width()))
        .unwrap_or(0.0)
}

#[derive(Clone)]
pub struct SelectOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// The open/hover state a view keeps for each select it shows.
#[derive(Default)]
pub struct Select {
    pub open: bool,
    hovered: Option<usize>,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The open list's scroll (the highlighted row is kept in view).
    scroll: gpui::ScrollHandle,
    /// Typeahead: the letters typed and when the last came.
    search: (String, Option<Instant>),
    /// The list's open and close (it fades out after `close`).
    motion: Option<Motion>,
}

/// The option the letters typed so far select (a repeated letter cycles
/// through the options it starts, more letters match a prefix from the
/// current option on), or None.
fn type_ahead(
    select: &mut Select,
    ch: &str,
    options: &[SelectOption],
    current: usize,
) -> Option<usize> {
    let now = Instant::now();
    let (search, last) = &mut select.search;
    if last.is_none_or(|l| now.duration_since(l).as_millis() > 1000) {
        search.clear();
    }
    *last = Some(now);
    search.push_str(&ch.to_lowercase());
    let chars: Vec<char> = search.chars().collect();
    let repeated = chars.iter().all(|c| *c == chars[0]);
    let (needle, start) = if repeated {
        (chars[0].to_string(), current + 1)
    } else {
        (search.clone(), current)
    };
    let n = options.len();
    (0..n)
        .map(|k| (start + k) % n.max(1))
        .find(|&i| options[i].label.to_lowercase().starts_with(&needle))
}

impl Select {
    pub fn close(&mut self) {
        if self.open
            && let Some(motion) = self.motion.as_mut()
        {
            motion.close(Instant::now());
        }
        self.open = false;
        self.hovered = None;
    }

    /// Opens the list with `current` scrolled into view, highlighted when
    /// the keyboard opened it.
    fn open_at(&mut self, current: usize, highlight: bool) {
        self.open = true;
        self.hovered = highlight.then_some(current);
        self.scroll.scroll_to_item(current);
        self.motion = Some(Motion::opening(Instant::now()));
    }

    /// The keyboard (see the module doc); true when the key was used.
    fn key(
        &mut self,
        ev: &KeyDownEvent,
        options: &[SelectOption],
        value: &str,
    ) -> (bool, Option<SharedString>) {
        let key = ev.keystroke.key.as_str();
        let alt = ev.keystroke.modifiers.alt;
        let n = options.len();
        if n == 0 {
            return (false, None);
        }
        let current = options
            .iter()
            .position(|o| o.value.as_ref() == value)
            .unwrap_or(0);
        if self.open {
            let at = self.hovered.unwrap_or(current);
            let moved = match key {
                "down" if !alt => Some((at + 1).min(n - 1)),
                "up" if !alt => Some(at.saturating_sub(1)),
                "home" | "pageup" => Some(0),
                "end" | "pagedown" => Some(n - 1),
                "enter" | "space" | "tab" => {
                    let chosen = options[at].value.clone();
                    self.close();
                    // Tab moves on after the pick
                    return (key != "tab", Some(chosen));
                }
                "escape" => {
                    self.close();
                    return (true, None);
                }
                _ => ev
                    .keystroke
                    .key_char
                    .as_deref()
                    .filter(|t| t.chars().count() == 1 && !t.trim().is_empty())
                    .and_then(|ch| type_ahead(self, ch, options, at)),
            };
            if let Some(i) = moved {
                self.hovered = Some(i);
                self.scroll.scroll_to_item(i);
            }
            return (moved.is_some(), None);
        }
        let next = match key {
            "space" | "enter" | "f4" => {
                self.open_at(current, true);
                return (true, None);
            }
            "down" | "up" if alt => {
                self.open_at(current, true);
                return (true, None);
            }
            "down" | "right" => Some((current + 1).min(n - 1)),
            "up" | "left" => Some(current.saturating_sub(1)),
            "home" | "pageup" => Some(0),
            "end" | "pagedown" => Some(n - 1),
            _ => ev
                .keystroke
                .key_char
                .as_deref()
                .filter(|t| t.chars().count() == 1 && !t.trim().is_empty())
                .and_then(|ch| type_ahead(self, ch, options, current)),
        };
        match next {
            Some(i) if i != current => (true, Some(options[i].value.clone())),
            Some(_) => (true, None),
            None => (false, None),
        }
    }

    /// The field (and, while open, the popup at window level). `get` finds
    /// this `Select` in the view; `on_change` gets the chosen value. The
    /// field fills its parent; see `render_with` for a field as wide as its
    /// widest option and the disabled state.
    #[allow(clippy::too_many_arguments)]
    pub fn render<V: 'static>(
        &self,
        id: &'static str,
        options: &[SelectOption],
        value: &str,
        dark: bool,
        window: &mut Window,
        cx: &mut Context<V>,
        get: fn(&mut V) -> &mut Select,
        on_change: fn(&mut V, SharedString, &mut Window, &mut Context<V>),
    ) -> AnyElement {
        self.render_with(
            id,
            options,
            value,
            dark,
            SelectLook::default(),
            window,
            cx,
            get,
            on_change,
        )
    }

    /// `render` with the field's look: `fit_content` makes the field as wide
    /// as its widest option, `disabled` its disabled state (.5, no hover
    /// border, `not-allowed`, no list, no keys, out of the tab order).
    #[allow(clippy::too_many_arguments)]
    pub fn render_with<V: 'static>(
        &self,
        id: &'static str,
        options: &[SelectOption],
        value: &str,
        dark: bool,
        look: SelectLook,
        window: &mut Window,
        cx: &mut Context<V>,
        get: fn(&mut V) -> &mut Select,
        on_change: fn(&mut V, SharedString, &mut Window, &mut Context<V>),
    ) -> AnyElement {
        let disabled = look.disabled;
        // the widest label, with the field's 12px start, 28px end (arrow) and border
        let fit_width = look.fit_content.then(|| {
            let widest = options
                .iter()
                .map(|o| label_width(&o.label, window))
                .fold(0.0f32, f32::max);
            widest.ceil() + 12.0 + 28.0 + 2.0
        });
        let current = options
            .iter()
            .find(|o| o.value.as_ref() == value)
            .map(|o| o.label.clone())
            .unwrap_or_default();
        let anchor = self.anchor.clone();
        let open = self.open;
        // the field's focus: a tab stop, focused by a press too
        let focus: FocusHandle = window
            .use_keyed_state(
                SharedString::from(format!("{id}-select-focus")),
                cx,
                |_, cx| cx.focus_handle().tab_stop(true),
            )
            .read(cx)
            .clone()
            .tab_stop(!disabled);
        let focused = focus.is_focused(window);
        let keys_options: Vec<SelectOption> = options.to_vec();
        let keys_value = value.to_string();
        let press_focus = focus.clone();
        let current_index = options
            .iter()
            .position(|o| o.value.as_ref() == value)
            .unwrap_or(0);
        let open = open && !disabled;
        // the list's progress (it keeps drawing while it fades out)
        let now = Instant::now();
        let motion = self.motion.filter(|m| !disabled && !m.finished(now));
        let t = motion.map_or(0.0, |m| m.value(now));
        if motion.is_some_and(|m| m.running(now)) {
            window.request_animation_frame();
        }
        let field = div()
            .id(id)
            .when(!disabled, |d| d.track_focus(&focus))
            .relative()
            .h(px(40.))
            .map(|d| match fit_width {
                Some(w) => d.w(px(w)).max_w_full().flex_none(),
                None => d.w_full(),
            })
            .when(disabled, |d| {
                d.opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            })
            .rounded(px(8.))
            .border_1()
            .border_color(if open || focused {
                hex(0xdadbe1)
            } else {
                theme::border()
            })
            .on_key_down(
                cx.listener(move |view: &mut V, ev: &KeyDownEvent, window, cx| {
                    let (used, change) = get(view).key(ev, &keys_options, &keys_value);
                    if used {
                        cx.stop_propagation();
                    }
                    if let Some(chosen) = change {
                        on_change(view, chosen, window, cx);
                    }
                    cx.notify();
                }),
            )
            .bg(hex(if dark {
                theme::BACKGROUND
            } else {
                theme::DARK_BACKGROUND
            }))
            // div.select-field > select.select-field__option (one box here)
            .relative()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::SELECT_FIELD, 8.)
            })
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::SELECT_FIELD_OPTION,
                    8.,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::text(d, crate::custom_theme::slot::SELECT_FIELD_OPTION)
            })
            .map(|d| {
                // its height here; its padding on the inner row (below)
                crate::custom_theme::apply::boxed(
                    d,
                    crate::custom_theme::slot::SELECT_FIELD_OPTION,
                    crate::custom_theme::apply::BoxProps {
                        height: true,
                        ..Default::default()
                    },
                )
            })
            .transitions(|t| {
                crate::custom_theme::apply::eased(
                    t.border_color(millis(200).with_easing(ease)),
                    crate::custom_theme::slot::SELECT_FIELD,
                )
            })
            .when(!open && !disabled, |d| {
                d.hover(|s| {
                    crate::custom_theme::apply::hover(
                        s.border_color(white(0.5)),
                        crate::custom_theme::slot::SELECT_FIELD,
                    )
                })
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view: &mut V, _, window, cx| {
                    if disabled {
                        return;
                    }
                    window.focus(&press_focus, cx);
                    let select = get(view);
                    if select.open {
                        select.close();
                    } else {
                        // the chosen row in view (no highlight until hovered)
                        select.open_at(current_index, false);
                    }
                    cx.notify();
                }),
            )
            .child(
                canvas(move |b, _, _| anchor.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(8.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .flex()
                    .items_center()
                    .pl(px(12.))
                    .pr(px(28.))
                    // select.select-field__option's padding (the chevron sits
                    // in its right padding)
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            d,
                            crate::custom_theme::slot::SELECT_FIELD_OPTION,
                            crate::custom_theme::apply::BoxProps {
                                padding: true,
                                ..Default::default()
                            },
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(0xdadbe1))
                            .child(current),
                    )
                    .child(
                        // the arrow: "M 1 1 L 5 5 L 9 1", 1.5px
                        canvas(
                            |_, _, _| (),
                            |bounds, _, window, _| {
                                let o = bounds.origin;
                                let mut path = PathBuilder::stroke(px(1.5));
                                path.move_to(point(o.x + px(1.), o.y + px(1.)));
                                path.line_to(point(o.x + px(5.), o.y + px(5.)));
                                path.line_to(point(o.x + px(9.), o.y + px(1.)));
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, hex(0xdadbe1));
                                }
                            },
                        )
                        .absolute()
                        .right(px(11.))
                        .top(px(16.))
                        .w(px(10.))
                        .h(px(6.))
                        // it turns over with the list
                        .when(t > 0.001, |d| {
                            d.transform(ElementTransform::rotate_degrees(180.0 * t))
                        }),
                    ),
            )
            .into_any_element();
        // open, or fading out after a close
        if motion.is_none() {
            return field;
        }
        let Some(anchor) = self.anchor.get() else {
            return field;
        };
        let closing = !open;
        let hovered = self.hovered;
        let rows = options.iter().enumerate().map(|(i, option)| {
            let r = Row::new(option.label.clone())
                .checked(option.value.as_ref() == value)
                .highlighted(hovered == Some(i));
            let el = menu_surface::row(SharedString::from(format!("{id}-option-{i}")), r);
            if closing {
                return el;
            }
            let chosen = option.value.clone();
            el.on_hover(cx.listener(move |view: &mut V, hovering: &bool, _, cx| {
                if *hovering {
                    get(view).hovered = Some(i);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |view: &mut V, _, window, cx| {
                get(view).close();
                on_change(view, chosen.clone(), window, cx);
                cx.notify();
            }))
        });
        let field_bounds = anchor;
        // under the field, or above it when there's more room there, at most
        // 360px tall (the rest scrolls) and stopping at the window's margin
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let wanted = (options.len() as f32 * menu_surface::ROW_HEIGHT
            + 2.0 * (menu_surface::INSET + 1.0))
            .min(menu_surface::MAX_HEIGHT);
        let (ay, ah) = (f32::from(anchor.origin.y), f32::from(anchor.size.height));
        let below_top = ay + ah + menu_surface::GAP;
        let space_below = (vh - menu_surface::MARGIN - below_top).max(0.0);
        let space_above = (ay - menu_surface::GAP - menu_surface::MARGIN).max(0.0);
        let up = wanted > space_below && space_above > space_below;
        let height = wanted.min(if up { space_above } else { space_below });
        let top = if up {
            ay - menu_surface::GAP - height
        } else {
            below_top
        };
        let width = f32::from(anchor.size.width);
        let left = f32::from(anchor.origin.x).clamp(
            menu_surface::MARGIN,
            (vw - width - menu_surface::MARGIN).max(0.0),
        );
        let popup = menu_surface::surface(
            SharedString::from(format!("{id}-popup")),
            t,
            closing,
            Origin::new(0.5, if up { 1.0 } else { 0.0 }),
        )
        .absolute()
        .left(px(left))
        .top(px(top))
        // at least the field, wider for a longer option
        .min_w(px(width))
        .max_w(px(menu_surface::MAX_WIDTH.max(width)))
        .h(px(height))
        .when(!closing, |d| {
            // a press on the list reaches nothing under it (a text field
            // there would take its focus)
            d.map(crate::overlay::block_presses)
                .on_mouse_down_out(
                    cx.listener(move |view: &mut V, ev: &MouseDownEvent, _, cx| {
                        // a press on the field is the field's own toggle
                        if field_bounds.contains(&ev.position) {
                            return;
                        }
                        get(view).close();
                        cx.notify();
                    }),
                )
        })
        .child(
            menu_surface::scroll_list(
                SharedString::from(format!("{id}-scrollbar")),
                div()
                    .id("select-rows")
                    .h_full()
                    .flex()
                    .flex_col()
                    .children(rows),
                Some(&self.scroll),
                window,
                cx,
            )
            .flex_1()
            .min_h_0(),
        );
        div()
            .size_full()
            .child(field)
            .child(window_layer(window, priority::MENU, popup))
            .into_any_element()
    }
}

use gpui::prelude::FluentBuilder;
