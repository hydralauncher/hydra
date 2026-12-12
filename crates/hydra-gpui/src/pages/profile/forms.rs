//! The profile's form modals: add friend (the own friend code, sending a
//! request, the sent requests with cancel) and report profile (reason and
//! description).

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, millis,
    prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::Options;
use hydra_core::profile;
use serde_json::{Value, json};

use super::rail::profile_avatar;
use super::{ProfilePage, opt_text, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::select::{Select, SelectOption};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::toast;
use crate::nav::NavEvent;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const REPORT_REASONS: [&str; 5] = ["hate", "sexual_content", "violence", "spam", "other"];

#[derive(Default)]
pub(super) struct Forms {
    code: Option<Entity<EditableTextState>>,
    code_text: String,
    sent: Vec<Value>,
    adding: bool,
    reason: SharedString,
    reason_select: Select,
    description: Option<Entity<EditableTextState>>,
    description_text: String,
    description_error: SharedString,
    report_submitted: bool,
    reporting: bool,
    _subs: Vec<gpui::Subscription>,
}

fn labeled(label: SharedString, field: impl IntoElement, error: Option<SharedString>) -> gpui::Div {
    labeled_with(label, field, error, None)
}

/// [`labeled`] over a text field: the `<label>` of `.text-field-container`.
fn field_labeled(
    label: SharedString,
    field: impl IntoElement,
    error: Option<SharedString>,
) -> gpui::Div {
    labeled_with(
        label,
        field,
        error,
        Some(crate::custom_theme::slot::TEXT_FIELD_LABEL),
    )
}

fn labeled_with(
    label: SharedString,
    field: impl IntoElement,
    error: Option<SharedString>,
    slot: Option<&'static str>,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_color(hex(theme::BODY))
                .when_some(slot, crate::custom_theme::apply::text)
                .child(label),
        )
        .child(field)
        .children(error.filter(|e| !e.is_empty()).map(|e| {
            div()
                .text_size(px(11.67))
                .text_color(hex(theme::ERROR))
                .child(e)
        }))
}

fn form_button(
    id: &'static str,
    primary: bool,
    label: SharedString,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        // the shared Button (the ring; disabled ones aren't stops)
        .when(enabled, crate::components::focus::keyboard_button)
        .h(px(40.))
        .px(px(17.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .border_1()
        .text_size(px(theme::BUTTON_SIZE))
        .map(|d| {
            if primary {
                d.border_color(white(0.0))
                    .bg(hex(theme::MUTED))
                    .text_color(hex(0x000000))
                    .when(enabled, |d| d.hover(|s| s.bg(hex(0xdadbe1))))
            } else {
                d.border_color(theme::border())
                    .text_color(hex(theme::MUTED))
                    .when(enabled, |d| d.hover(|s| s.bg(white(0.1))))
            }
        })
        .transitions(|t| t.bg(millis(200).with_easing(ease)))
        .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .when(enabled, |d| d.cursor_pointer())
        .child(label)
}

impl ProfilePage {
    // ---- add friend -------------------------------------------------------

    pub(super) fn open_add_friend(&mut self, cx: &mut Context<Self>) {
        let code = self
            .forms
            .code
            .get_or_insert_with(|| text_state(cx))
            .clone();
        code.update(cx, |t, cx| t.emplace("", cx));
        self.forms.code_text.clear();
        self.forms.adding = false;
        let sub = cx.subscribe(&code, |page: &mut Self, state, _: &TextChanged, cx| {
            page.forms.code_text = state.read(cx).as_str().to_string();
            cx.notify();
        });
        self.forms._subs.push(sub);
        if app::session(cx).read(cx).signed_in {
            self.fetch_requests(cx);
        }
        self.open_modal(super::modals::Kind::AddFriend, cx);
    }

    /// The friend requests: the SENT ones show here.
    fn fetch_requests(&mut self, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-requests",
            move || api.get("/profile/friend-requests", &[], Options::default()),
            move |result, cx| {
                if let Ok(Value::Array(requests)) = result {
                    let _ = weak.update(cx, |page, cx| {
                        page.forms.sent = requests
                            .into_iter()
                            .filter(|r| text(r, "type") == "SENT")
                            .collect();
                        cx.notify();
                    });
                }
            },
        );
    }

    /// POST /profile/friend-requests { friendCode }.
    fn add_friend(&mut self, cx: &mut Context<Self>) {
        let code = self.forms.code_text.trim().to_string();
        if code.chars().count() != 8 {
            toast::error(tr("user_profile.friend_code_length_error"), cx);
            return;
        }
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        self.forms.adding = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-request-send",
            move || {
                api.post(
                    "/profile/friend-requests",
                    &json!({ "friendCode": code }),
                    Options::default(),
                )
                .map_err(|e| e.to_string())
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.forms.adding = false;
                    match result {
                        Ok(_) => {
                            if let Some(code) = page.forms.code.clone() {
                                code.update(cx, |t, cx| t.emplace("", cx));
                            }
                            toast::success(tr("user_profile.request_sent"), cx);
                            page.fetch_requests(cx);
                        }
                        Err(error) => {
                            // a code that doesn't exist or is already a friend is
                            // the user's to fix
                            if hydra_core::chat::get_add_friend_error_key(&error).is_none() {
                                log::error!(target: "renderer", "Failed to send a friend request: {error}");
                            }
                            toast::error(tr("user_profile.error_adding_friend"), cx)
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// DELETE /profile/friend-requests/{id}.
    fn cancel_sent(&mut self, id: String, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "friend-request-cancel",
            move || {
                api.delete(
                    &format!("/profile/friend-requests/{id}"),
                    Options::default(),
                )
                .map_err(|e| e.to_string())
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| match result {
                    Ok(_) => page.fetch_requests(cx),
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to cancel a friend request: {error}");
                        toast::error(tr("user_profile.try_again"), cx)
                    }
                });
            },
        );
    }

    pub(super) fn add_friend_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let my_code = app::user_details()
            .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_default();
        let code = self.forms.code.clone().unwrap_or_else(|| text_state(cx));
        let adding = self.forms.adding;
        let typed = self.forms.code_text.trim().to_string();
        let pending =
            typed.chars().count() == 8 && self.forms.sent.iter().any(|r| text(r, "id") == typed);
        let sent = self.forms.sent.clone();
        let mut rows = Vec::new();
        for request in &sent {
            let id = text(request, "id");
            let avatar = self.small_image(&text(request, "profileImageUrl"), 40.0, cx);
            let has_avatar = opt_text(request, "profileImageUrl").is_some();
            let (open_id, cancel_id) = (id.clone(), id.clone());
            rows.push(
                div()
                    .id(SharedString::from(format!("sent-{id}")))
                    // .add-friend-modal__friend-item, a <button> (the ring)
                    .map(crate::components::focus::keyboard_button)
                    .p(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .rounded(px(8.))
                    .bg(white(0.05))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(|s| s.bg(white(0.1)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.close_modal_pub(cx);
                        cx.emit(NavEvent::Navigate(format!("/profile/{open_id}")));
                    }))
                    .child(profile_avatar(avatar, has_avatar, 40.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(crate::app::collapse_spaces(&text(request, "displayName"))),
                    )
                    .child(
                        form_button(
                            "sent-cancel",
                            false,
                            tr("user_profile.cancel_request"),
                            true,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            cx.stop_propagation();
                            page.cancel_sent(cancel_id.clone(), cx);
                        })),
                    )
                    .into_any_element(),
            );
        }
        div()
            .min_w(px(400.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .when(!my_code.is_empty(), |d| {
                let copy_code = my_code.clone();
                d.child(
                    div()
                        .p(px(13.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(white(0.1))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::MUTED))
                                .child(tr("user_profile.your_friend_code")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .font_family(theme::monospace())
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .child(my_code.clone()),
                        )
                        // title={t("copy_friend_code")}
                        .child(crate::components::title_tip::title(
                            div()
                                .id("copy-my-code")
                                .map(crate::components::focus::keyboard_button)
                                .size(px(24.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                .hover(|s| s.bg(white(0.1)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        copy_code.clone(),
                                    ));
                                    toast::success(tr("user_profile.friend_code_copied"), cx);
                                }))
                                .child(
                                    svg()
                                        .path(icon("copy-16"))
                                        .size(px(16.))
                                        .text_color(hex(theme::BODY)),
                                ),
                            tr("user_profile.copy_friend_code"),
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(div().flex_1().child(field_labeled(
                        tr("user_profile.friend_code"),
                        text_field("add-friend-code", &code, "", FieldTheme::Primary),
                        None,
                    )))
                    .child(
                        form_button(
                            "add-friend-send",
                            true,
                            if adding {
                                tr("user_profile.sending")
                            } else {
                                tr("user_profile.add")
                            },
                            !adding,
                        )
                        .when(!adding, |d| {
                            d.on_click(cx.listener(|page, _, _, cx| page.add_friend(cx)))
                        }),
                    )
                    .child(
                        form_button(
                            "add-friend-see",
                            false,
                            tr("user_profile.see_profile"),
                            !adding,
                        )
                        .when(!adding, |d| {
                            d.on_click(cx.listener(|page, _, _, cx| {
                                let code = page.forms.code_text.trim().to_string();
                                if code.chars().count() != 8 {
                                    toast::error(tr("user_profile.friend_code_length_error"), cx);
                                    return;
                                }
                                page.close_modal_pub(cx);
                                cx.emit(NavEvent::Navigate(format!("/profile/{code}")));
                            }))
                        }),
                    ),
            )
            .when(pending, |d| {
                d.child(
                    div()
                        .h(px(25.))
                        .rounded(px(4.))
                        .bg(white(0.05))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(tr("user_profile.pending")),
                )
            })
            .when(!rows.is_empty(), |d| {
                d.child(
                    div()
                        .pt(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(tr("user_profile.pending")),
                        )
                        .child(div().flex().flex_col().gap(px(8.)).children(rows)),
                )
            })
            .into_any_element()
    }

    // ---- report-profile -----------------------------------------------------

    pub(super) fn open_report(&mut self, cx: &mut Context<Self>) {
        // signed out, the sign-in instead of the modal
        if !crate::app::api().is_logged_in() {
            crate::services::auth::sign_in(cx);
            return;
        }
        let description = self
            .forms
            .description
            .get_or_insert_with(|| text_state(cx))
            .clone();
        description.update(cx, |t, cx| t.emplace("", cx));
        self.forms.description_text.clear();
        self.forms.description_error = SharedString::default();
        self.forms.report_submitted = false;
        self.forms.reporting = false;
        self.forms.reason = "hate".into();
        self.forms.reason_select.close();
        let sub = cx.subscribe(
            &description,
            |page: &mut Self, state, _: &TextChanged, cx| {
                page.forms.description_text = state.read(cx).as_str().to_string();
                if page.forms.report_submitted {
                    page.validate_report();
                }
                cx.notify();
            },
        );
        self.forms._subs.push(sub);
        self.open_modal(super::modals::Kind::Report, cx);
    }

    fn validate_report(&mut self) -> bool {
        let description = &self.forms.description_text;
        let error: SharedString = if description.is_empty() {
            tr("user_profile.required_field")
        } else if description.chars().count() > profile::MAX_REPORT_DESCRIPTION_LENGTH {
            app::i18n()
                .t_with(
                    "game_details.max_length_field",
                    &[(
                        "length",
                        hydra_i18n::Arg::Number(profile::MAX_REPORT_DESCRIPTION_LENGTH as f64),
                    )],
                )
                .into()
        } else {
            SharedString::default()
        };
        let ok = error.is_empty();
        self.forms.description_error = error;
        ok
    }

    /// POST /users/{id}/report { reason, description }.
    fn submit_report(&mut self, cx: &mut Context<Self>) {
        self.forms.report_submitted = true;
        if !self.validate_report() {
            cx.notify();
            return;
        }
        if !app::session(cx).read(cx).signed_in {
            crate::services::auth::sign_in(cx);
            return;
        }
        let Some(profile) = &self.profile else { return };
        let user_id = text(profile, "id");
        let body = json!({ "reason": self.forms.reason.to_string(), "description": self.forms.description_text });
        self.forms.reporting = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-report",
            move || {
                api.post(
                    &format!("/users/{user_id}/report"),
                    &body,
                    Options::default(),
                )
                .map_err(|e| e.to_string())
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.forms.reporting = false;
                    match result {
                        Ok(_) => {
                            toast::success(tr("user_profile.profile_reported"), cx);
                            page.close_modal_pub(cx);
                        }
                        Err(error) => log::error!(target: "renderer", "report profile: {error}"),
                    }
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn report_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let description = self
            .forms
            .description
            .clone()
            .unwrap_or_else(|| text_state(cx));
        let options: Vec<SelectOption> = REPORT_REASONS
            .iter()
            .map(|r| SelectOption::new(*r, tr(&format!("user_profile.report_reason_{r}"))))
            .collect();
        let reason = self.forms.reason.clone();
        let select = self.forms.reason_select.render_with(
            "profile-report-reason",
            &options,
            &reason,
            false,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut Self| &mut page.forms.reason_select,
            |page: &mut Self, value, _, cx| {
                page.forms.reason = value;
                cx.notify();
            },
        );
        let reporting = self.forms.reporting;
        div()
            .w(px(420.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(labeled(
                tr("user_profile.report_reason_label"),
                div().flex().child(select),
                None,
            ))
            .child(field_labeled(
                tr("user_profile.report_description"),
                text_field(
                    "profile-report-description",
                    &description,
                    tr("user_profile.report_description_placeholder"),
                    FieldTheme::Primary,
                ),
                Some(self.forms.description_error.clone()),
            ))
            .child(
                div().pt(px(8.)).flex().justify_end().child(
                    form_button(
                        "profile-report-submit",
                        true,
                        tr("user_profile.report"),
                        !reporting,
                    )
                    .when(!reporting, |d| {
                        d.on_click(cx.listener(|page, _, _, cx| page.submit_report(cx)))
                    }),
                ),
            )
            .into_any_element()
    }
}
