//! A modal with a text field: the label above the field (40px, dark), the
//! error under it, Cancel and the action; the action stays off until there
//! is text when `needs_text`, and both go quiet while `busy`. Escape and
//! Cancel close it; Enter submits only when `submit_on_enter` (the
//! collection modals have no form, so Enter does nothing there).

use std::rc::Rc;
use std::time::Instant;

use gpui::Focusable;
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MotionDurationExt, ParentElement, Render, SharedString, Styled, Window, div,
    millis, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};

use super::modal::{ModalAnim, ModalSpec, modal_frame};
use super::{ButtonTheme, button};
use crate::theme::{self, ease, hex, white};

gpui::actions!(
    prompt,
    [
        /// Escape in the field (over the field's own Escape).
        ClosePrompt,
    ]
);

/// Escape closes the dialog even from the field.
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![
        gpui::KeyBinding::new("escape", ClosePrompt, Some("PromptDialog > EditableText")),
        gpui::KeyBinding::new("escape", ClosePrompt, Some("PromptDialog")),
    ]
}

pub struct Prompt {
    pub title: SharedString,
    pub description: Option<SharedString>,
    /// A confirmation's text above the field.
    pub body: Option<SharedString>,
    pub label: SharedString,
    pub placeholder: SharedString,
    pub text: String,
    pub confirm_label: SharedString,
    /// An icon on the confirm button (the report flag).
    pub confirm_icon: Option<&'static str>,
    pub cancel_label: SharedString,
    /// The most characters the field takes.
    pub max_len: Option<usize>,
    pub needs_text: bool,
    pub submit_on_enter: bool,
    pub on_submit: Rc<dyn Fn(String, &mut Window, &mut App)>,
}

struct Open {
    prompt: Prompt,
    anim: ModalAnim,
    error: Option<SharedString>,
    busy: bool,
    confirm_label: SharedString,
    on_closed: Option<Box<dyn FnOnce(&mut Window, &mut App)>>,
    /// Answers above the field, of which one can be picked.
    choices: Vec<SharedString>,
    chosen: Option<usize>,
}

pub struct Prompts {
    current: Option<Open>,
    field: Entity<EditableTextState>,
    focus: FocusHandle,
    /// what had the focus before the prompt took it
    opener: crate::components::focus::Opener,
    _sub: gpui::Subscription,
}

struct PromptGlobal(Entity<Prompts>);

impl Global for PromptGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let field = super::text_field::text_state(cx);
        let sub = cx.subscribe(&field, |p: &mut Prompts, state, _: &TextChanged, cx| {
            // the length limit; editing clears the error
            if let Some(open) = p.current.as_mut() {
                if let Some(max) = open.prompt.max_len {
                    let text = state.read(cx).as_str().to_string();
                    if text.chars().count() > max {
                        let cut: String = text.chars().take(max).collect();
                        state.update(cx, |t, cx| t.emplace(&cut, cx));
                    }
                }
                open.error = None;
            }
            cx.notify();
        });
        Prompts {
            current: None,
            field,
            focus: cx.focus_handle(),
            opener: Default::default(),
            _sub: sub,
        }
    });
    cx.set_global(PromptGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Prompts>> {
    cx.try_global::<PromptGlobal>().map(|g| g.0.clone())
}

/// A prompt is open.
pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).current.is_some())
}

pub fn show(prompt: Prompt, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |p, cx| {
        let text = prompt.text.clone();
        p.field.update(cx, |t, cx| t.emplace(&text, cx));
        p.current = Some(Open {
            confirm_label: prompt.confirm_label.clone(),
            prompt,
            anim: ModalAnim::opening(),
            error: None,
            busy: false,
            on_closed: None,
            choices: Vec::new(),
            chosen: None,
        });
        cx.notify();
    });
}

/// Offers answers above the field of the prompt that was just shown.
pub fn offer(choices: Vec<SharedString>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |p, cx| {
        if let Some(open) = p.current.as_mut() {
            open.choices = choices;
            cx.notify();
        }
    });
}

/// The picked answer of those from `offer`.
pub fn chosen(cx: &App) -> Option<usize> {
    entity(cx)?.read(cx).current.as_ref()?.chosen
}

/// The field's error (under it).
pub fn set_error(error: impl Into<SharedString>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let error = error.into();
    entity.update(cx, |p, cx| {
        if let Some(open) = p.current.as_mut() {
            open.error = Some(error);
            cx.notify();
        }
    });
}

/// Busy: the field and buttons go quiet; the action's label changes.
pub fn set_busy(busy: bool, label: impl Into<SharedString>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let label = label.into();
    entity.update(cx, |p, cx| {
        if let Some(open) = p.current.as_mut() {
            open.busy = busy;
            open.confirm_label = label;
            cx.notify();
        }
    });
}

/// Runs once the dialog is gone (closed, cancelled or done).
pub fn on_closed(f: impl FnOnce(&mut Window, &mut App) + 'static, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |p, _| {
        if let Some(open) = p.current.as_mut() {
            open.on_closed = Some(Box::new(f));
        }
    });
}

pub fn close(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |p, cx| p.close(cx));
}

impl Prompts {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.current.as_mut() {
            open.anim.close();
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).as_str().to_string();
        let Some(open) = self.current.as_ref() else {
            return;
        };
        if open.busy || open.anim.closing || (open.prompt.needs_text && text.trim().is_empty()) {
            return;
        }
        let submit = open.prompt.on_submit.clone();
        // outside this update: the handler may close or reopen the prompt
        window.defer(cx, move |window, cx| submit(text, window, cx));
    }
}

impl Render for Prompts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            if let Some(f) = self.current.take().and_then(|o| o.on_closed) {
                window.defer(cx, f);
            }
        }
        let field_focus = self.field.read(cx).focus_handle(cx);
        let Some(open) = self.current.as_ref() else {
            let own = self.focus.clone();
            self.opener.give_back(&[&own, &field_focus], window, cx);
            return div().into_any_element();
        };
        if open.anim.running(now) {
            window.request_animation_frame();
        }
        if !open.anim.closing
            && !field_focus.contains_focused(window, cx)
            && !self.focus.is_focused(window)
        {
            self.opener.take(&self.focus, window, cx);
            window.focus(&field_focus, cx);
        }
        let text = self.field.read(cx).as_str().to_string();
        let busy = open.busy;
        let error = open.error.clone();
        let disabled = busy || (open.prompt.needs_text && text.trim().is_empty());
        let p = &open.prompt;
        let weak = cx.entity().downgrade();
        // the X, the backdrop and Cancel do nothing while busy
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |p, cx| {
                if !p.current.as_ref().is_some_and(|o| o.busy) {
                    p.close(cx);
                }
            });
        };
        let field = div()
            .id("prompt-field")
            .h(px(40.))
            .px(px(9.))
            .rounded(px(8.))
            .border_1()
            .bg(hex(theme::BACKGROUND))
            .border_color(if error.is_some() {
                hex(theme::DANGER)
            } else {
                theme::border()
            })
            .transitions(|t| t.border_color(millis(200).with_easing(ease)))
            .when(error.is_none(), |d| {
                d.hover(|s| s.border_color(white(0.5)))
                    .focus(|s| s.border_color(hex(0xdadbe1)))
            })
            .when(busy, |d| d.opacity(theme::DISABLED_OPACITY))
            .flex()
            .items_center()
            .child(
                gpui_elements::editable_text::text_input("prompt-input")
                    .state(self.field.downgrade())
                    .placeholder(p.placeholder.clone())
                    .placeholder_color(theme::hsla(hex(0x757575)))
                    .caret_color(theme::hsla(hex(0xdadbe1)))
                    .caret_w(px(1.))
                    .w_full()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(hex(0xdadbe1))
                    .map(|input| super::input_viewport::input_viewport(input, &self.field)),
            );
        let choices = open.choices.iter().enumerate().map(|(index, label)| {
            let weak = cx.entity().downgrade();
            crate::game::compat::radio_row(
                index,
                label.clone(),
                SharedString::default(),
                open.chosen == Some(index),
                move |cx| {
                    let _ = weak.update(cx, |p, cx| {
                        if let Some(open) = p.current.as_mut() {
                            open.chosen = Some(index);
                        }
                        cx.notify();
                    });
                },
            )
        });
        let choices = (!open.choices.is_empty()).then(|| div().flex().flex_col().children(choices));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(p.body.clone().map(|b| {
                div()
                    .text_size(px(16.))
                    .text_color(hex(theme::BODY))
                    .child(b)
            }))
            .children(choices)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(p.label.clone()),
                    )
                    .child(field)
                    .children(error.map(|e| {
                        div()
                            .text_size(px(11.67))
                            .text_color(hex(theme::ERROR))
                            .child(e)
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        button("prompt-cancel", ButtonTheme::Outline)
                            .theme_slot(crate::custom_theme::slot::MODAL_BUTTON_OUTLINE)
                            .label(p.cancel_label.clone())
                            .disabled(busy)
                            .on_click({
                                let close = close.clone();
                                move |_, window, cx| close(window, cx)
                            }),
                    )
                    .child(
                        match p.confirm_icon {
                            Some(glyph) => button("prompt-ok", ButtonTheme::Primary)
                                .theme_slot(crate::custom_theme::slot::MODAL_BUTTON_PRIMARY)
                                .glyph(glyph, 14.),
                            None => button("prompt-ok", ButtonTheme::Primary)
                                .theme_slot(crate::custom_theme::slot::MODAL_BUTTON_PRIMARY),
                        }
                        .label(open.confirm_label.clone())
                        .disabled(disabled)
                        .on_click(
                            cx.listener(|p: &mut Prompts, _, window, cx| p.submit(window, cx)),
                        ),
                    ),
            )
            .into_any_element();
        let submit_on_enter = p.submit_on_enter;
        let frame = modal_frame(
            "prompt-dialog",
            ModalSpec {
                title: p.title.clone(),
                description: p.description.clone(),
                large: false,
                no_padding: false,
                count: None,
            },
            &open.anim,
            now,
            body,
            close,
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("PromptDialog")
            .on_action(cx.listener(|p: &mut Prompts, _: &ClosePrompt, _, cx| {
                if !p.current.as_ref().is_some_and(|o| o.busy) {
                    p.close(cx);
                }
            }))
            // the single-line field hands Enter up (a form's submit)
            .on_action(cx.listener(
                move |p: &mut Prompts,
                      _: &gpui_elements::editable_text::actions::Enter,
                      window,
                      cx| {
                    if submit_on_enter {
                        p.submit(window, cx);
                    }
                },
            ))
            .on_key_down(cx.listener(|_: &mut Prompts, _: &KeyDownEvent, _, _| {}))
            .child(frame)
            .into_any_element()
    }
}
