//! The lightbox's Report on another user's screenshot: a reason (the
//! shared `DropdownSelect`), the optional details (`Input`, at most
//! `REPORT_DESCRIPTION_MAX_LENGTH`), Cancel and Send report, in a 560px
//! modal.
//!
//! Send report is `POST /users/{owner}/screenshots/{id}/report` with
//! hydra-core's `report_path` and `normalize_report` (the ones the main
//! window's report uses), then the "Screenshot reported" toast, or
//! "already reported", or the error toast. A report reaches another user:
//! the API client refuses it in a test run, and tests never press Send
//! report.

use std::cell::RefCell;
use std::time::Instant;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_core::api::Options;
use hydra_core::screenshots::feed::{self as logic, Screenshot};

use crate::app::tr;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::exact;
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::nav::{Handler, elements::Group};
use crate::big_picture::theme;

const LAYER_ID: &str = "screenshot-report-modal-layer";
const REGION_ID: &str = "screenshot-report-modal";
const REASON_FOCUS_ID: &str = "screenshot-report-reason";
const DESCRIPTION_FOCUS_ID: &str = "screenshot-report-description";
const CANCEL_FOCUS_ID: &str = "screenshot-report-cancel";
const SUBMIT_FOCUS_ID: &str = "screenshot-report-submit";

struct State {
    motion: ModalMotion,
    target: Option<Screenshot>,
    /// The comments panel's report: the comment's id; its title and reasons
    /// are the comment ones.
    comment: Option<String>,
    /// The souvenir lightbox's report: the owner and the souvenir (its own
    /// ids, labels and reasons).
    souvenir: Option<(String, String)>,
    reason: String,
    description: InputState,
    submitting: bool,
}

/// The souvenir report's reasons.
const SOUVENIR_REASONS: [&str; 5] = ["hate", "sexual_content", "violence", "spam", "other"];

fn reasons(comment: bool) -> &'static [&'static str] {
    if comment {
        &logic::COMMENT_REPORT_REASONS
    } else {
        &logic::REPORT_REASONS
    }
}

/// The comments panel's report: the same modal with
/// `screenshots_comment_report` and the comment reasons.
pub fn open_comment(shot: &Screenshot, comment_id: &str, cx: &mut App) {
    open_for(Some(shot), Some(comment_id.to_string()), None, cx);
}

/// The souvenir lightbox's Report.
pub fn open_souvenir(owner: &str, souvenir_id: &str, cx: &mut App) {
    open_for(
        None,
        None,
        Some((owner.to_string(), souvenir_id.to_string())),
        cx,
    );
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// The screenshots reported this session: their button reads Reported and
    /// is disabled.
    static REPORTED: RefCell<std::collections::HashSet<String>> = RefCell::default();
}

fn t(key: &str) -> gpui::SharedString {
    exact(&tr(&format!("big_picture.{key}")))
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Whether `id` was reported (the lightbox's Report reads Reported).
pub fn is_reported(id: &str) -> bool {
    REPORTED.with(|r| r.borrow().contains(id))
}

/// The lightbox's Report: the reason resets to the first one, the details
/// clear.
pub fn open(shot: &Screenshot, cx: &mut App) {
    open_for(Some(shot), None, None, cx);
}

fn open_for(
    shot: Option<&Screenshot>,
    comment: Option<String>,
    souvenir: Option<(String, String)>,
    cx: &mut App,
) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    // signed out: the sign-in instead
    if crate::app::user_details().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let shot = shot.cloned();
    root.update(cx, |_, cx| {
        let created = STATE.with(|s| s.borrow().is_none());
        let description = if created {
            Some(InputState::new(cx))
        } else {
            None
        };
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(description) = description {
                *s = Some(State {
                    motion: ModalMotion::new(),
                    target: None,
                    comment: None,
                    souvenir: None,
                    reason: String::new(),
                    description,
                    submitting: false,
                });
            }
            if let Some(state) = s.as_mut() {
                state.target = shot;
                state.reason = if souvenir.is_some() {
                    SOUVENIR_REASONS[0].to_string()
                } else {
                    reasons(comment.is_some())[0].to_string()
                };
                state.comment = comment;
                state.souvenir = souvenir;
                state.submitting = false;
                state.description.info_mut().max_length =
                    Some(logic::REPORT_DESCRIPTION_MAX_LENGTH);
                state.motion.set_visible(true, Instant::now());
            }
        });
        let text = STATE.with(|s| s.borrow().as_ref().map(|s| s.description.text.clone()));
        if let Some(text) = text {
            text.update(cx, |text, cx| text.emplace("", cx));
        }
        cx.notify();
    });
}

/// Closes the modal (not while submitting).
fn close(cx: &mut App) {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut()
            && !state.submitting
        {
            state.motion.set_visible(false, Instant::now());
        }
    });
    redraw(cx);
}

/// Sends the report, then closes when it was accepted.
fn submit(cx: &mut App) {
    let details = STATE.with(|s| {
        s.borrow().as_ref().map(|s| {
            (
                s.target.clone(),
                s.comment.clone(),
                s.souvenir.clone(),
                s.reason.clone(),
                s.description.text.clone(),
            )
        })
    });
    let Some((shot, comment, souvenir, reason, description)) = details else {
        return;
    };
    let text = description.read(cx).as_str().to_string();
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            state.submitting = true;
        }
    });
    redraw(cx);
    if let Some((owner, id)) = souvenir {
        submit_souvenir(&owner, &id, reason, text);
        return;
    }
    let Some(shot) = shot else { return };
    let body = logic::normalize_report(&reason, Some(text.as_str()));
    if let Some(comment) = comment {
        submit_comment(&shot, &comment, body);
        return;
    }
    let path = logic::report_path(&shot.owner.id, &shot.id);
    let api = crate::app::api();
    let id = shot.id.clone();
    crate::ui_thread::spawn(
        "big-picture-screenshot-report",
        move || {
            api.post(&path, &body, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        move |result, cx| {
            let code = result
                .as_ref()
                .err()
                .and_then(|e| logic::api_error_code(e))
                .map(str::to_string);
            let accepted = match (&result, code.as_deref()) {
                (Ok(()), _) => {
                    crate::big_picture::components::toast::show_success(
                        t("screenshots_reported_toast").to_string(),
                        Default::default(),
                        cx,
                    );
                    true
                }
                (Err(_), Some("screenshots/already-reported")) => {
                    crate::big_picture::components::toast::show_success(
                        t("screenshots_error_already_reported").to_string(),
                        Default::default(),
                        cx,
                    );
                    true
                }
                (Err(error), code) => {
                    log::error!("Failed to report screenshot: {error}");
                    // the error toast; a screenshot that is gone closes the
                    // modal
                    crate::big_picture::components::toast::show_error(
                        super::error_message(code),
                        Default::default(),
                        cx,
                    );
                    code == Some("screenshots/not-found")
                }
            };
            if accepted {
                REPORTED.with(|r| r.borrow_mut().insert(id));
            }
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.submitting = false;
                    if accepted {
                        state.motion.set_visible(false, Instant::now());
                    }
                }
            });
            redraw(cx);
        },
    );
}

/// The souvenir lightbox's report: the profile page's request; 2xx
/// reported, 404 gone, 429 rate limited (the main viewer's answers).
fn submit_souvenir(owner: &str, id: &str, reason: String, description: String) {
    let description = (!description.trim().is_empty()).then_some(description);
    let done_id = id.to_string();
    crate::pages::profile::souvenir_requests::report(
        owner,
        id,
        reason,
        description,
        move |(status, error), cx| {
            let toast_key = |key: &str| exact(&tr(&format!("user_profile.{key}"))).to_string();
            let accepted = match status {
                200..=299 => {
                    crate::big_picture::pages::profile::souvenir_lightbox::mark_reported(&done_id);
                    crate::big_picture::components::toast::show_success(
                        toast_key("souvenir_reported"),
                        super::settings_toast(),
                        cx,
                    );
                    true
                }
                404 => {
                    crate::big_picture::components::toast::show_error(
                        toast_key("souvenir_report_unavailable"),
                        super::settings_toast(),
                        cx,
                    );
                    true
                }
                429 => {
                    crate::big_picture::components::toast::show_error(
                        toast_key("souvenir_report_rate_limited"),
                        super::settings_toast(),
                        cx,
                    );
                    false
                }
                _ => {
                    if let Some(error) = &error {
                        log::error!("Failed to report souvenir: {error}");
                    }
                    crate::big_picture::components::toast::show_error(
                        toast_key("souvenir_report_failed"),
                        super::settings_toast(),
                        cx,
                    );
                    false
                }
            };
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.submitting = false;
                    if accepted {
                        state.motion.set_visible(false, Instant::now());
                    }
                }
            });
            redraw(cx);
        },
    );
}

/// The comments panel's report: the main app's comment report request;
/// "Comment reported", or "already reported" (both close), or the error
/// toast.
fn submit_comment(shot: &Screenshot, comment: &str, body: serde_json::Value) {
    crate::screenshot_ui::request_comment_report(
        &shot.owner.id,
        &shot.id,
        comment,
        body,
        move |result, cx| {
            let code = result.as_ref().err().and_then(|e| logic::api_error_code(e));
            let accepted = match (&result, code) {
                (Ok(()), _) => {
                    crate::big_picture::components::toast::show_success(
                        t("screenshots_comment_reported").to_string(),
                        super::settings_toast(),
                        cx,
                    );
                    true
                }
                (Err(_), Some("screenshots/already-reported")) => {
                    crate::big_picture::components::toast::show_success(
                        t("screenshots_error_already_reported").to_string(),
                        super::settings_toast(),
                        cx,
                    );
                    true
                }
                (Err(error), code) => {
                    log::error!("Failed to report the screenshot comment: {error}");
                    crate::big_picture::components::toast::show_error(
                        super::error_message(code),
                        super::settings_toast(),
                        cx,
                    );
                    false
                }
            };
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.submitting = false;
                    if accepted {
                        state.motion.set_visible(false, Instant::now());
                    }
                }
            });
            redraw(cx);
        },
    );
}

/// The portal, while the modal is mounted (over the lightbox).
pub fn render(window: &mut Window) -> Option<AnyElement> {
    STATE.with(|s| {
        let s = s.borrow();
        let state = s.as_ref()?;
        let submitting = state.submitting;
        // 560px, at most the window less 64px
        let style = ModalStyle {
            width: 560f32.min(f32::from(window.viewport_size().width) - 64.),
            ..ModalStyle::default()
        };
        let comment = state.comment.is_some();
        let souvenir = state.souvenir.is_some();
        // the ids and labels: the souvenir report's (user_profile) or the
        // screenshot report's
        let up = |key: &str| exact(&tr(&format!("user_profile.{key}")));
        let (region_id, reason_id, description_id, cancel_id, submit_id) = if souvenir {
            (
                "souvenir-report-modal",
                "souvenir-report-reason",
                "souvenir-report-description",
                "souvenir-report-cancel",
                "souvenir-report-submit",
            )
        } else {
            (
                REGION_ID,
                REASON_FOCUS_ID,
                DESCRIPTION_FOCUS_ID,
                CANCEL_FOCUS_ID,
                SUBMIT_FOCUS_ID,
            )
        };
        let options: Vec<DropdownOption> = if souvenir {
            SOUVENIR_REASONS
                .iter()
                .map(|r| DropdownOption::new(*r, up(&format!("report_reason_{r}"))))
                .collect()
        } else {
            reasons(comment)
                .iter()
                .map(|r| DropdownOption::new(*r, t(&format!("screenshots_report_reason_{r}"))))
                .collect()
        };
        let title = if souvenir {
            up("report_souvenir")
        } else if comment {
            t("screenshots_comment_report")
        } else {
            t("screenshots_report_title")
        };
        let (reason_label, details_label, placeholder, cancel_label, submit_label) = if souvenir {
            (
                up("report_souvenir_reason_label"),
                up("report_description_optional"),
                up("report_description_placeholder"),
                up("delete_souvenir_modal_cancel_button"),
                up("report"),
            )
        } else {
            (
                t("screenshots_report_reason"),
                t("screenshots_report_description"),
                t("screenshots_report_description_placeholder"),
                t("screenshots_cancel"),
                t("screenshots_report_submit"),
            )
        };
        let element = Modal {
            layer_id: LAYER_ID.into(),
            title,
            description: None,
            initial_focus_id: Some(reason_id.into()),
            on_close: Handler::new(|_, cx| close(cx)),
            close_on_backdrop: !submitting,
            close_on_b: !submitting,
            busy: submitting,
            style,
            cover_image: None,
        }
        .render(&state.motion, window, |window| {
            Group::vertical(region_id).scope(|| {
                let reason = DropdownSelect {
                    focus_id: reason_id.into(),
                    label: Some(reason_label),
                    hide_label: false,
                    leading_icon: None,
                    disabled: submitting,
                    value: state.reason.clone(),
                    options,
                    on_value_change: std::rc::Rc::new(|value: &str, _, cx: &mut App| {
                        let value = value.to_string();
                        STATE.with(|s| {
                            if let Some(state) = s.borrow_mut().as_mut() {
                                state.reason = value;
                            }
                        });
                        redraw(cx);
                    }),
                    navigation_overrides: None,
                    menu_region_id: None,
                    width: None,
                    trigger_size: None,
                    min_width: None,
                    content_width: false,
                    text_size: 14.,
                }
                .render(window);
                let details = InputField {
                    input: Input {
                        state: &state.description,
                        focus_id: description_id,
                        placeholder,
                        icon_left: None,
                        navigation_overrides: None,
                        collapsed: false,
                    },
                    extras: InputExtras {
                        label: Some(details_label),
                        disabled: submitting,
                        ..Default::default()
                    },
                }
                .render(window);
                let actions = Group::horizontal("screenshot-report-modal-actions")
                    .generated()
                    .scope(|| {
                        // Cancel and Send report 16px apart
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(16.))
                            .mt(px(theme::spacing(2.)))
                            .child(
                                Button::new(cancel_id, cancel_label)
                                    .variant(Variant::Secondary)
                                    .disabled(submitting)
                                    .on_click(Handler::new(|_, cx| close(cx)))
                                    .render(window),
                            )
                            .child(
                                Button::new(submit_id, submit_label)
                                    .loading(submitting)
                                    .on_click(Handler::new(|_, cx| submit(cx)))
                                    .render(window),
                            )
                    });
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .child(crate::big_picture::nav::elements::region_probe(region_id))
                    .child(reason)
                    .child(details)
                    .child(actions)
                    .into_any_element()
            })
        })?;
        // over the lightbox: a window portal declared after the viewer's
        Some(crate::big_picture::components::window_portal(
            element, window,
        ))
    })
}
