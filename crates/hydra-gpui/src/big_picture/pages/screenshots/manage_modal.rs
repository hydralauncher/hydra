//! The lightbox's manage modal on the user's own screenshot: who can see
//! it (the shared `DropdownSelect`), the game title of a custom game, the
//! description (at most `DESCRIPTION_MAX_LENGTH`, its counter as the hint),
//! the moderation note, Mark as spoiler and Allow comments, Cancel and
//! Save, in a 560px modal.
//!
//! The values start from hydra-core's `read_settings` and Save sends its
//! `settings_update` through the main app's `update_screenshot` (the
//! optimistic patch on every copy, Big Picture's too, then the PATCH or
//! the rollback). Nothing changed closes it. Save writes the user's
//! screenshot: tests never press it.

use std::cell::RefCell;
use std::time::Instant;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_core::screenshots::feed::{self as logic, Screenshot, Settings};
use hydra_core::screenshots::preferences as sp;

use crate::app::tr;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::exact;
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::nav::{Handler, elements::Group};
use crate::big_picture::theme;

const LAYER_ID: &str = "screenshot-manage-modal-layer";
const REGION_ID: &str = "screenshot-manage-modal";
const VISIBILITY_FOCUS_ID: &str = "screenshot-manage-visibility";
const SPOILER_FOCUS_ID: &str = "screenshot-manage-spoiler";
const COMMENTS_FOCUS_ID: &str = "screenshot-manage-comments";
const TITLE_FOCUS_ID: &str = "screenshot-manage-title";
const DESCRIPTION_FOCUS_ID: &str = "screenshot-manage-description";
const CANCEL_FOCUS_ID: &str = "screenshot-manage-cancel";
const SAVE_FOCUS_ID: &str = "screenshot-manage-save";

struct State {
    motion: ModalMotion,
    target: Option<Screenshot>,
    visibility: String,
    is_spoiler: bool,
    comments_enabled: bool,
    title: InputState,
    description: InputState,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn t(key: &str) -> gpui::SharedString {
    exact(&tr(&format!("big_picture.{key}")))
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            f(state);
        }
    });
    redraw(cx);
}

/// Opens the modal, its values from the screenshot's settings.
pub fn open(shot: &Screenshot, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let shot = shot.clone();
    root.update(cx, |_, cx| {
        if STATE.with(|s| s.borrow().is_none()) {
            let (title, description) = (InputState::new(cx), InputState::new(cx));
            title.info_mut().max_length = Some(sp::CUSTOM_GAME_TITLE_MAX_LENGTH);
            description.info_mut().max_length = Some(sp::DESCRIPTION_MAX_LENGTH);
            STATE.with(|s| {
                *s.borrow_mut() = Some(State {
                    motion: ModalMotion::new(),
                    target: None,
                    visibility: String::new(),
                    is_spoiler: false,
                    comments_enabled: true,
                    title,
                    description,
                })
            });
        }
        let initial = logic::read_settings(&shot);
        let texts = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let state = s.as_mut()?;
            state.visibility = initial.visibility.clone();
            state.is_spoiler = initial.is_spoiler;
            state.comments_enabled = initial.comments_enabled;
            state.target = Some(shot);
            state.motion.set_visible(true, Instant::now());
            Some((state.title.text.clone(), state.description.text.clone()))
        });
        if let Some((title, description)) = texts {
            let custom = initial.custom_game_title.clone();
            title.update(cx, |text, cx| text.emplace(&custom, cx));
            description.update(cx, |text, cx| text.emplace(&initial.description, cx));
        }
        cx.notify();
    });
}

/// Closes the modal.
fn close(cx: &mut App) {
    with_state(cx, |state| state.motion.set_visible(false, Instant::now()));
}

/// Save: the changed fields through the main app's update, then close.
fn save(cx: &mut App) {
    let values = STATE.with(|s| {
        s.borrow().as_ref().and_then(|state| {
            let shot = state.target.clone()?;
            Some((
                shot,
                state.visibility.clone(),
                state.is_spoiler,
                state.comments_enabled,
                state.title.text.clone(),
                state.description.text.clone(),
            ))
        })
    });
    let Some((shot, visibility, is_spoiler, comments_enabled, title, description)) = values else {
        return;
    };
    let values = Settings {
        visibility,
        is_spoiler,
        comments_enabled,
        custom_game_title: title.read(cx).as_str().to_string(),
        // the description cleaned as on input
        description: sp::sanitize_description_input(description.read(cx).as_str()),
    };
    let update = logic::settings_update(&shot, &values);
    if update.is_empty() || crate::screenshot_ui::update_screenshot(&shot, update, cx) {
        close(cx);
    }
}

/// The portal, while the modal is mounted (over the lightbox).
pub fn render(window: &mut Window, cx: &App) -> Option<AnyElement> {
    STATE.with(|s| {
        let s = s.borrow();
        let state = s.as_ref()?;
        let shot = state.target.as_ref()?;
        // the main app's update is optimistic and the modal closes as it
        // starts, so it never shows a pending save
        let saving = false;
        // 560px, at most the window less 64px
        let style = ModalStyle {
            width: 560f32.min(f32::from(window.viewport_size().width) - 64.),
            ..ModalStyle::default()
        };
        let description_value = state.description.value(cx);
        let blocked_note = shot.description_moderation_status.as_deref() == Some("BLOCKED")
            && description_value == shot.description.clone().unwrap_or_default();
        let element = Modal {
            layer_id: LAYER_ID.into(),
            title: t("screenshots_manage_title"),
            description: None,
            initial_focus_id: Some(VISIBILITY_FOCUS_ID.into()),
            on_close: Handler::new(|_, cx| close(cx)),
            close_on_backdrop: !saving,
            close_on_b: !saving,
            busy: saving,
            style,
            cover_image: None,
        }
        .render(&state.motion, window, |window| {
            Group::vertical(REGION_ID).scope(|| {
                let visibility = DropdownSelect {
                    focus_id: VISIBILITY_FOCUS_ID.into(),
                    label: Some(t("screenshots_visibility_label")),
                    hide_label: false,
                    leading_icon: None,
                    disabled: saving,
                    value: state.visibility.clone(),
                    options: [
                        ("PUBLIC", "screenshots_visibility_public"),
                        ("FRIENDS", "screenshots_visibility_friends"),
                        ("PRIVATE", "screenshots_visibility_private"),
                    ]
                    .into_iter()
                    .map(|(value, key)| DropdownOption::new(value, t(key)))
                    .collect(),
                    on_value_change: std::rc::Rc::new(|value: &str, _, cx: &mut App| {
                        let value = value.to_string();
                        with_state(cx, |state| state.visibility = value);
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
                let title = shot.is_custom_game.then(|| {
                    InputField {
                        input: Input {
                            state: &state.title,
                            focus_id: TITLE_FOCUS_ID,
                            placeholder: t("screenshots_custom_game"),
                            icon_left: None,
                            navigation_overrides: None,
                            collapsed: false,
                        },
                        extras: InputExtras {
                            label: Some(t("screenshots_custom_title_label")),
                            disabled: saving,
                            ..Default::default()
                        },
                    }
                    .render(window)
                });
                let description = InputField {
                    input: Input {
                        state: &state.description,
                        focus_id: DESCRIPTION_FOCUS_ID,
                        placeholder: t("screenshots_description_placeholder"),
                        icon_left: None,
                        navigation_overrides: None,
                        collapsed: false,
                    },
                    extras: InputExtras {
                        label: Some(t("screenshots_description_label")),
                        disabled: saving,
                        hint: Some(
                            format!(
                                "{}/{}",
                                description_value.encode_utf16().count(),
                                sp::DESCRIPTION_MAX_LENGTH
                            )
                            .into(),
                        ),
                        ..Default::default()
                    },
                }
                .render(window);
                let note = blocked_note.then(|| {
                    div()
                        .text_size(px(13.))
                        .line_height(theme::normal_line_height(13.))
                        .text_color(theme::text_secondary())
                        .child(exact(&tr("screenshots.description_only_visible_to_you")))
                });
                let spoiler = Checkbox::new(SPOILER_FOCUS_ID, state.is_spoiler)
                    .label(t("screenshots_mark_spoiler"))
                    .secondary_text(t("screenshots_mark_spoiler_description"))
                    .block(true)
                    .disabled(saving)
                    .on_change(|checked, _, cx| with_state(cx, |s| s.is_spoiler = checked))
                    .render();
                // the screenshot comments feature
                let comments = crate::screenshot_ui::comments_enabled().then(|| {
                    Checkbox::new(COMMENTS_FOCUS_ID, state.comments_enabled)
                        .label(t("screenshots_allow_comments"))
                        .block(true)
                        .disabled(saving)
                        .on_change(|checked, _, cx| {
                            with_state(cx, |s| s.comments_enabled = checked)
                        })
                        .render()
                });
                let actions = Group::horizontal("screenshot-manage-modal-actions")
                    .generated()
                    .scope(|| {
                        // Cancel and Save 16px apart
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(16.))
                            .mt(px(theme::spacing(2.)))
                            .child(
                                Button::new(CANCEL_FOCUS_ID, t("screenshots_cancel"))
                                    .variant(Variant::Secondary)
                                    .disabled(saving)
                                    .on_click(Handler::new(|_, cx| close(cx)))
                                    .render(window),
                            )
                            .child(
                                Button::new(SAVE_FOCUS_ID, t("screenshots_save"))
                                    .loading(saving)
                                    .on_click(Handler::new(|_, cx| save(cx)))
                                    .render(window),
                            )
                    });
                // the fields 16px apart
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(crate::big_picture::nav::elements::region_probe(REGION_ID))
                    .child(visibility)
                    .children(title)
                    .child(description)
                    .children(note)
                    .child(spoiler)
                    .children(comments)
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
