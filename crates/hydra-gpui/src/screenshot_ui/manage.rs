//! The owner's settings for an uploaded screenshot: the manage modal (the
//! owner controls in a modal: the description with its counter, visibility,
//! spoiler, comments, a custom game's title) and [`update_screenshot`],
//! which the modal and the panel's inline description edit save through
//! (optimistic, rolled back on error).

use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::*, px,
};
use gpui_elements::editable_text::actions::{Enter, Escape};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::Options;
use hydra_core::screenshots::feed::{self as logic, Edit, Screenshot, Settings, UpdateRequest};
use hydra_core::screenshots::preferences::{
    CUSTOM_GAME_TITLE_MAX_LENGTH, DESCRIPTION_MAX_LENGTH, VISIBILITY_OPTIONS,
    sanitize_description_input,
};
use serde_json::Value;

use super::hub;
use super::t;
use crate::components::checkbox::checkbox;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::select::{Select, SelectOption};
use crate::components::text_field::{FieldTheme, field, text_state};
use crate::components::toast;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex};

// ---- update_screenshot -----------------------------------------------------------

fn set_updating(id: &str, on: bool, cx: &mut App) -> bool {
    let Some(viewer) = super::viewer::entity(cx) else {
        return true;
    };
    viewer.update(cx, |v, cx| {
        let changed = if on {
            v.actions.updating.insert(id.to_string())
        } else {
            v.actions.updating.remove(id)
        };
        cx.notify();
        changed
    })
}

/// An update of the screenshot is out.
pub fn is_updating(id: &str, cx: &App) -> bool {
    super::viewer::entity(cx).is_some_and(|v| v.read(cx).actions.updating.contains(id))
}

/// False when an update of it is already out; else the change shows at once
/// and PATCH /profile/screenshots/:id runs behind it (then the response's
/// fields and its text moderation toast, or the old fields back and the
/// error's toast).
pub fn update_screenshot(s: &Screenshot, update: UpdateRequest, cx: &mut App) -> bool {
    update_screenshot_with(s, update, None, cx)
}

/// What a caller with its own toasts gets back from [`update_screenshot_with`]:
/// the response (its `textModeration`) or the error's API code.
pub type UpdateDone = Box<dyn FnOnce(Result<&Value, Option<&str>>, &mut App) + Send>;

/// [`update_screenshot`] whose outcome goes to `done` instead of this
/// window's toasts (Big Picture's lightbox shows its own).
pub fn update_screenshot_with(
    s: &Screenshot,
    update: UpdateRequest,
    done: Option<UpdateDone>,
    cx: &mut App,
) -> bool {
    if !set_updating(&s.id, true, cx) {
        return false;
    }
    hub::apply_everywhere(&s.id, &Edit::Patch(logic::edited_fields(&update, None)), cx);
    let api = crate::app::api();
    let path = logic::profile_screenshot_path(&s.id);
    let body = update.to_json();
    let screenshot = s.clone();
    crate::ui_thread::spawn(
        "screenshot-update",
        move || {
            api.patch(&path, &body, Options::default())
                .map_err(|e| e.to_string())
        },
        move |result: Result<Value, String>, cx| {
            let id = screenshot.id.clone();
            match result {
                Ok(response) => {
                    let parsed = Screenshot::from_value(&response);
                    hub::apply_everywhere(
                        &id,
                        &Edit::Patch(logic::edited_fields(&update, parsed.as_ref())),
                        cx,
                    );
                    if let Some(done) = done {
                        done(Ok(&response), cx);
                        set_updating(&id, false, cx);
                        return;
                    }
                    let moderation = response.get("textModeration");
                    let hidden = |field: &str| {
                        moderation
                            .and_then(|m| m.get(field))
                            .and_then(Value::as_str)
                            == Some("hidden")
                    };
                    if hidden("title") {
                        toast::warning(t("title_not_allowed"), cx);
                    } else if hidden("description") {
                        toast::warning(t("description_only_visible_to_you"), cx);
                    } else {
                        toast::success(t("changes_saved"), cx);
                    }
                }
                Err(error) => {
                    log::error!(target: "renderer", "Failed to update screenshot: {error}");
                    hub::apply_everywhere(
                        &id,
                        &Edit::Patch(logic::edited_fields(&update, Some(&screenshot))),
                        cx,
                    );
                    if let Some(done) = done {
                        done(Err(logic::api_error_code(&error)), cx);
                        set_updating(&id, false, cx);
                        return;
                    }
                    match logic::api_error_code(&error) {
                        Some("screenshots/text-change-rate-limit-unavailable") => {
                            toast::error(t("text_changes_temporarily_unavailable"), cx)
                        }
                        Some("screenshots/moderation-in-progress") => {
                            toast::error(t("moderation_in_progress"), cx)
                        }
                        _ => {
                            if !hub::handle_access_error(&screenshot, &error, cx) {
                                toast::error(t("update_failed"), cx);
                            }
                        }
                    }
                }
            }
            set_updating(&id, false, cx);
        },
    );
    true
}

// ---- the manage modal --------------------------------------------------------------

struct Open {
    screenshot: Screenshot,
    values: Settings,
    anim: ModalAnim,
}

pub struct ManageModal {
    current: Option<Open>,
    description: Entity<EditableTextState>,
    custom_title: Entity<EditableTextState>,
    select: Select,
    focus: FocusHandle,
    _subs: Vec<Subscription>,
}

struct ManageGlobal(Entity<ManageModal>);

impl Global for ManageGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        let description = text_state(cx);
        let custom_title = text_state(cx);
        let subs = vec![
            cx.subscribe(
                &description,
                |m: &mut ManageModal, state, _: &TextChanged, cx| {
                    // each change is sanitized (it keeps 200)
                    let text = state.read(cx).as_str().to_string();
                    let clean = sanitize_description_input(&text);
                    if clean != text {
                        state.update(cx, |s, cx| s.emplace(&clean, cx));
                    }
                    if let Some(o) = m.current.as_mut() {
                        o.values.description = clean;
                    }
                    cx.notify();
                },
            ),
            cx.subscribe(
                &custom_title,
                |m: &mut ManageModal, state, _: &TextChanged, cx| {
                    // at most CUSTOM_GAME_TITLE_MAX_LENGTH (UTF-16 units)
                    let text = state.read(cx).as_str().to_string();
                    if text.encode_utf16().count() > CUSTOM_GAME_TITLE_MAX_LENGTH {
                        let mut cut = String::new();
                        for c in text.chars() {
                            if cut.encode_utf16().count() + c.len_utf16()
                                > CUSTOM_GAME_TITLE_MAX_LENGTH
                            {
                                break;
                            }
                            cut.push(c);
                        }
                        state.update(cx, |s, cx| s.emplace(&cut, cx));
                        return;
                    }
                    if let Some(o) = m.current.as_mut() {
                        o.values.custom_game_title = text;
                    }
                    cx.notify();
                },
            ),
        ];
        ManageModal {
            current: None,
            description,
            custom_title,
            select: Select::default(),
            focus: cx.focus_handle(),
            _subs: subs,
        }
    });
    cx.set_global(ManageGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<ManageModal>> {
    cx.try_global::<ManageGlobal>().map(|g| g.0.clone())
}

/// Open the modal: the form starts from the screenshot's settings.
pub fn open(s: &Screenshot, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        let values = logic::read_settings(s);
        m.description
            .update(cx, |t, cx| t.emplace(&values.description, cx));
        m.custom_title
            .update(cx, |t, cx| t.emplace(&values.custom_game_title, cx));
        m.select.close();
        m.current = Some(Open {
            screenshot: s.clone(),
            values,
            anim: ModalAnim::opening(),
        });
        cx.notify();
    });
}

impl ManageModal {
    /// The X, Escape, Cancel, a saved form.
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.anim.close();
        }
        self.select.close();
        cx.notify();
    }

    /// Nothing changed closes; else [`update_screenshot`], which closes it
    /// unless an update is already out.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_ref() else {
            return;
        };
        if o.anim.closing || is_updating(&o.screenshot.id, cx) {
            return;
        }
        let update = logic::settings_update(&o.screenshot, &o.values);
        if update.is_empty() {
            self.close(cx);
            return;
        }
        let screenshot = o.screenshot.clone();
        let weak = cx.entity().downgrade();
        // after this update: update_screenshot notifies the viewer and the lists
        cx.defer(move |cx| {
            if update_screenshot(&screenshot, update, cx) {
                let _ = weak.update(cx, |m, cx| m.close(cx));
            }
        });
    }

    fn set_visibility(&mut self, value: SharedString, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.values.visibility = value.to_string();
        }
        cx.notify();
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

/// A labelled field (a text field's or select's label above, 8px apart).
fn labelled(label: SharedString, field: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().text_color(hex(theme::BODY)).child(label))
        .child(field)
}

impl Render for ManageModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.current = None;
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
        let s = o.screenshot.clone();
        let values = o.values.clone();
        let updating = is_updating(&s.id, cx);
        let dim =
            |d: gpui::Stateful<gpui::Div>| d.when(updating, |d| d.opacity(theme::DISABLED_OPACITY));
        // ---- the description and its counter
        let description = dim(field(
            "screenshot-manage-description",
            &self.description,
            t("add_description"),
            FieldTheme::Primary,
            None,
            !updating,
            false,
        ));
        let count = values.description.encode_utf16().count();
        let description = labelled(t("description"), description).child(
            div()
                .text_size(px(11.67))
                .text_color(hex(theme::BODY))
                .child(format!("{count}/{DESCRIPTION_MAX_LENGTH}")),
        );
        let blocked_note = (s.description_moderation_status.as_deref() == Some("BLOCKED")
            && values.description == s.description.clone().unwrap_or_default())
        .then(|| {
            // __note: margin-top -8 under the 16px gap
            div()
                .mt(px(-8.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::WARNING))
                .child(t("description_only_visible_to_you"))
        });
        // ---- visibility (the select as wide as its longest option)
        let options: Vec<SelectOption> = VISIBILITY_OPTIONS
            .iter()
            .map(|v| {
                SelectOption::new(
                    v.to_string(),
                    t(&format!("visibility_{}", v.to_lowercase())),
                )
            })
            .collect();
        let select_width = options
            .iter()
            .map(|opt| text_width(&opt.label, theme::BODY_SIZE, window))
            .fold(0.0f32, f32::max)
            + 44.0;
        let select = self.select.render(
            "screenshot-manage-visibility",
            &options,
            &values.visibility,
            false,
            window,
            cx,
            |m: &mut ManageModal| &mut m.select,
            ManageModal::set_visibility,
        );
        let visibility = labelled(
            t("visibility"),
            div()
                .w(px(select_width))
                .when(updating, |d| d.opacity(theme::DISABLED_OPACITY))
                .child(select),
        );
        // ---- the checkboxes
        let spoiler = checkbox(
            "screenshot-manage-spoiler",
            values.is_spoiler,
            t("mark_as_spoiler"),
            updating,
        )
        .when(!updating, |d| {
            d.on_click(cx.listener(|m: &mut ManageModal, _, _, cx| {
                if let Some(o) = m.current.as_mut() {
                    o.values.is_spoiler = !o.values.is_spoiler;
                }
                cx.notify();
            }))
        });
        let comments = super::comments_enabled().then(|| {
            checkbox(
                "screenshot-manage-comments",
                values.comments_enabled,
                t("allow_comments"),
                updating,
            )
            .when(!updating, |d| {
                d.on_click(cx.listener(|m: &mut ManageModal, _, _, cx| {
                    if let Some(o) = m.current.as_mut() {
                        o.values.comments_enabled = !o.values.comments_enabled;
                    }
                    cx.notify();
                }))
            })
        });
        let custom_title = s.is_custom_game.then(|| {
            labelled(
                t("custom_game_title"),
                dim(field(
                    "screenshot-manage-title",
                    &self.custom_title,
                    t("custom_game"),
                    FieldTheme::Primary,
                    None,
                    !updating,
                    false,
                )),
            )
        });
        let actions = div()
            .flex()
            .justify_end()
            .gap(px(8.))
            .child(
                button("screenshot-manage-cancel", ButtonTheme::Outline)
                    .label(t("cancel"))
                    .disabled(updating)
                    .on_click(cx.listener(|m: &mut ManageModal, _, _, cx| m.close(cx))),
            )
            .child(
                button("screenshot-manage-save", ButtonTheme::Primary)
                    .label(t("save"))
                    .disabled(updating)
                    .on_click(cx.listener(|m: &mut ManageModal, _, _, cx| m.submit(cx))),
            );
        // .screenshot-manage-modal: min(480px, 100vw - 64px)
        let width = 480.0f32.min(f32::from(window.viewport_size().width) - 64.0);
        let body = div()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(description)
            .children(blocked_note)
            .child(visibility)
            .child(spoiler)
            .children(comments)
            .children(custom_title)
            .child(actions)
            .into_any_element();
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "screenshot-manage",
            ModalSpec {
                title: t("screenshot_settings"),
                description: None,
                large: false,
                no_padding: false,
                count: None,
            },
            &o.anim,
            now,
            body,
            move |_, cx| {
                // a click outside closes it unless it is saving
                let _ = weak.update(cx, |m, cx| {
                    let busy = m
                        .current
                        .as_ref()
                        .is_some_and(|o| is_updating(&o.screenshot.id, cx));
                    if !busy {
                        m.close(cx);
                    }
                });
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            // Escape closes it (from a field too); Enter in a field submits
            .capture_action(cx.listener(|m: &mut ManageModal, _: &Escape, _, cx| {
                cx.stop_propagation();
                m.close(cx);
            }))
            .on_action(cx.listener(|m: &mut ManageModal, _: &Enter, _, cx| m.submit(cx)))
            .on_key_down(
                cx.listener(|m: &mut ManageModal, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        m.close(cx);
                    }
                }),
            )
            .child(frame)
            .into_any_element()
    }
}
