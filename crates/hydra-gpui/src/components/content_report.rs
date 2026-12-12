//! The content report modal: the report form the souvenir and screenshot
//! viewers share (a reason select as wide as its longest option, an
//! optional description, the Report button). The caller gets the reason and
//! the trimmed description, sends the report and closes the modal when it
//! was accepted.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Window, actions, div, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_i18n::Arg;

use super::modal::{ModalAnim, ModalSpec, modal_frame};
use super::select::{Select, SelectOption};
use super::text_field::{FieldTheme, text_state};
use super::{ButtonTheme, button};
use crate::app::{tr, tr_with};
use crate::theme::{self, hex};

const DEFAULT_MAX_DESCRIPTION: usize = 255;

actions!(content_report, [CloseContentReport]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    vec![
        gpui::KeyBinding::new(
            "escape",
            CloseContentReport,
            Some("ContentReport > EditableText"),
        ),
        gpui::KeyBinding::new("escape", CloseContentReport, Some("ContentReport")),
    ]
}

pub struct Spec {
    pub title: SharedString,
    pub reason_label: SharedString,
    /// (value, label), the first one preselected
    pub reasons: Vec<(String, SharedString)>,
    /// The description's length limit (None: 255)
    pub max_description: Option<usize>,
}

type Submit = Rc<dyn Fn(String, Option<String>, &mut App)>;
type Closed = Rc<dyn Fn(&mut App)>;

struct Open {
    spec: Spec,
    anim: ModalAnim,
    reason: String,
    error: Option<SharedString>,
    submitting: bool,
    on_submit: Submit,
    on_closed: Closed,
}

pub struct ContentReport {
    current: Option<Open>,
    select: Select,
    description: Entity<EditableTextState>,
    focus: FocusHandle,
    _sub: gpui::Subscription,
}

struct ContentReportGlobal(Entity<ContentReport>);

impl Global for ContentReportGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let description = text_state(cx);
        let sub = cx.subscribe(
            &description,
            |r: &mut ContentReport, state, _: &TextChanged, cx| {
                // the length limit; editing clears the error
                let max = r
                    .current
                    .as_ref()
                    .map(|o| o.spec.max_description.unwrap_or(DEFAULT_MAX_DESCRIPTION))
                    .unwrap_or(DEFAULT_MAX_DESCRIPTION);
                let text = state.read(cx).as_str().to_string();
                if text.chars().count() > max {
                    let cut: String = text.chars().take(max).collect();
                    state.update(cx, |t, cx| t.emplace(&cut, cx));
                }
                if let Some(o) = r.current.as_mut() {
                    o.error = None;
                }
                cx.notify();
            },
        );
        ContentReport {
            current: None,
            select: Select::default(),
            description,
            focus: cx.focus_handle(),
            _sub: sub,
        }
    });
    cx.set_global(ContentReportGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<ContentReport>> {
    cx.try_global::<ContentReportGlobal>().map(|g| g.0.clone())
}

/// The report modal: `on_submit` gets the reason and the description
/// (trimmed, None when blank); `on_closed` runs once it is gone.
pub fn open(
    spec: Spec,
    on_submit: impl Fn(String, Option<String>, &mut App) + 'static,
    on_closed: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |r, cx| {
        // on open: the first reason, an empty description
        let reason = spec
            .reasons
            .first()
            .map(|(v, _)| v.clone())
            .unwrap_or_default();
        r.description.update(cx, |t, cx| t.emplace("", cx));
        r.select.close();
        r.current = Some(Open {
            spec,
            anim: ModalAnim::opening(),
            reason,
            error: None,
            submitting: false,
            on_submit: Rc::new(on_submit),
            on_closed: Rc::new(on_closed),
        });
        cx.notify();
    });
}

/// While submitting, the fields and the button are disabled.
pub fn set_submitting(submitting: bool, cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |r, cx| {
            if let Some(o) = r.current.as_mut() {
                o.submitting = submitting;
            }
            cx.notify();
        });
    }
}

/// Close it with the exit animation.
pub fn close(cx: &mut App) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |r, cx| r.close(cx));
    }
}

impl ContentReport {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.anim.close();
        }
        self.select.close();
        cx.notify();
    }

    /// The description at most 255 after trim, then the caller's submit.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let description = self.description.read(cx).as_str().trim().to_string();
        let Some(o) = self.current.as_mut() else {
            return;
        };
        if o.submitting || o.anim.closing {
            return;
        }
        let max = o.spec.max_description.unwrap_or(DEFAULT_MAX_DESCRIPTION);
        if description.chars().count() > max {
            o.error = Some(tr_with(
                "game_details.max_length_field",
                &[("length", Arg::Number(max as f64))],
            ));
            cx.notify();
            return;
        }
        let (reason, on_submit) = (o.reason.clone(), o.on_submit.clone());
        // after this update: the handler calls set_submitting / close, which
        // update this modal again
        let description = (!description.is_empty()).then_some(description);
        cx.defer(move |cx| on_submit(reason, description, cx));
    }
}

/// The text's width at `size` in the window's font.
fn text_width(text: &str, size: f32, window: &mut Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    let shaped =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_string()), px(size), &[run]);
    f32::from(shaped.width)
}

impl Render for ContentReport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            if let Some(o) = self.current.take() {
                (o.on_closed)(cx);
            }
        }
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        if o.anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.contains_focused(window, cx) && !o.anim.closing {
            window.focus(&self.focus, cx);
        }
        let submitting = o.submitting;
        let options: Vec<SelectOption> = o
            .spec
            .reasons
            .iter()
            .map(|(v, l)| SelectOption::new(v.clone(), l.clone()))
            .collect();
        // the select is as wide as its longest option
        let select_width = options
            .iter()
            .map(|opt| text_width(&opt.label, theme::BODY_SIZE, window))
            .fold(0.0f32, f32::max)
            + 44.0;
        let reason = o.reason.clone();
        let select = self.select.render_with(
            "content-report-reason",
            &options,
            &reason,
            false,
            crate::components::select::SelectLook {
                fit_content: false,
                disabled: o.submitting,
            },
            window,
            cx,
            |r: &mut ContentReport| &mut r.select,
            |r: &mut ContentReport, value, _, cx| {
                if let Some(o) = r.current.as_mut() {
                    o.reason = value.to_string();
                }
                cx.notify();
            },
        );
        let error = o.error.clone();
        // the error keeps the danger border under the pointer and focus too;
        // no edits while it submits
        let field = crate::components::text_field::field(
            "content-report-description",
            &self.description,
            tr("user_profile.report_description_placeholder"),
            FieldTheme::Primary,
            None,
            !submitting,
            error.is_some(),
        )
        .when(submitting, |d| d.opacity(theme::DISABLED_OPACITY));
        // __form (gap 16): reason, description, Report (margin-top 8)
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(o.spec.reason_label.clone()),
                    )
                    .child(
                        div()
                            .w(px(select_width))
                            .when(submitting, |d| d.opacity(theme::DISABLED_OPACITY))
                            .child(select),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("user_profile.report_description_optional")),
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
                div().pt(px(8.)).flex().justify_end().child(
                    button("content-report-submit", ButtonTheme::Primary)
                        .label(tr("user_profile.report"))
                        .disabled(submitting)
                        .on_click(cx.listener(|r: &mut ContentReport, _, _, cx| r.submit(cx))),
                ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "content-report",
            ModalSpec {
                title: o.spec.title.clone(),
                description: None,
                large: false,
                no_padding: false,
                count: None,
            },
            &o.anim,
            now,
            body,
            move |_, cx| {
                // no outside click while it submits
                let _ = weak.update(cx, |r, cx| {
                    if !r.current.as_ref().is_some_and(|o| o.submitting) {
                        r.close(cx);
                    }
                });
            },
        );
        div()
            .size_full()
            .key_context("ContentReport")
            .track_focus(&self.focus)
            // Escape closes it even while it submits (only the outside
            // press waits)
            .on_action(
                cx.listener(|r: &mut ContentReport, _: &CloseContentReport, _, cx| r.close(cx)),
            )
            // the single-line field hands Enter up (the form's submit)
            .on_action(cx.listener(
                |r: &mut ContentReport, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                    r.submit(cx)
                },
            ))
            .child(frame)
            .into_any_element()
    }
}
