//! The screenshot lightbox's sidebar while it shows a local (not uploaded)
//! screenshot of My Screenshots, with its review fields and drafts.
//!
//! The summary (the game's title, the capture date, "Not uploaded"), the
//! review fields of a local or failed screenshot (the custom game's title,
//! the description, spoiler, comments, visibility, and the upload quality
//! without Hydra Cloud), Upload / Retry and Delete with its confirmation.
//!
//! Writes, all through the main app's local screenshot service and never
//! pressed in a test: a field's change saves the draft 400 ms later (the
//! data folder only), Upload (an account write), Delete. The title and
//! description are the shared `InlineTextField`
//! (`components/inline_text_field.rs`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::screenshots::{Draft, LocalScreenshot};

use crate::app::tr;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::exact;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::segmented_control::SegmentedControl;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::theme::white;

const DRAFT_SAVE_MS: u64 = 400;

/// The screenshot's state lets its review be edited.
fn editable(s: &LocalScreenshot) -> bool {
    matches!(s.state.as_str(), "local" | "failed")
}

/// The focus ids of a screenshot's fields.
struct FieldIds {
    title: String,
    description: String,
    spoiler: String,
    comments: String,
    visibility: String,
    quality: String,
}

fn field_ids(client_id: &str) -> FieldIds {
    let id = |name: &str| format!("local-screenshot-sidebar-{name}:{client_id}");
    FieldIds {
        title: id("title"),
        description: id("description"),
        spoiler: id("spoiler"),
        comments: id("comments"),
        visibility: id("visibility"),
        quality: id("quality"),
    }
}

fn upload_id(client_id: &str) -> String {
    format!("local-screenshot-sidebar-upload:{client_id}")
}

fn delete_id(client_id: &str) -> String {
    format!("local-screenshot-sidebar-delete:{client_id}")
}

/// The sidebar's entry focus id: the stage's right target.
pub fn entry_focus_id(s: &LocalScreenshot) -> Option<String> {
    if !editable(s) {
        return None;
    }
    let ids = field_ids(&s.client_id);
    Some(if s.shop == "custom" {
        ids.title
    } else {
        ids.description
    })
}

/// A screenshot's review draft.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewDraft {
    pub is_spoiler: bool,
    pub visibility: String,
    pub comments_enabled: bool,
    pub custom_game_title: String,
    pub description: String,
}

/// A field's change.
#[derive(Clone, Debug, Default)]
struct DraftEdit {
    is_spoiler: Option<bool>,
    visibility: Option<String>,
    comments_enabled: Option<bool>,
    custom_game_title: Option<String>,
    description: Option<String>,
}

impl DraftEdit {
    fn merge(&mut self, other: DraftEdit) {
        if other.is_spoiler.is_some() {
            self.is_spoiler = other.is_spoiler;
        }
        if other.visibility.is_some() {
            self.visibility = other.visibility;
        }
        if other.comments_enabled.is_some() {
            self.comments_enabled = other.comments_enabled;
        }
        if other.custom_game_title.is_some() {
            self.custom_game_title = other.custom_game_title;
        }
        if other.description.is_some() {
            self.description = other.description;
        }
    }
}

/// The record's review draft (`default_visibility` when it has none)
/// with the edits on top.
fn review_draft(
    s: &LocalScreenshot,
    edit: Option<&DraftEdit>,
    default_visibility: &str,
) -> ReviewDraft {
    let mut draft = ReviewDraft {
        is_spoiler: s.is_spoiler,
        visibility: if s.visibility.is_empty() {
            default_visibility.to_string()
        } else {
            s.visibility.clone()
        },
        comments_enabled: s.comments_enabled.unwrap_or(true),
        custom_game_title: s.custom_game_title.clone().unwrap_or_default(),
        description: s.description.clone().unwrap_or_default(),
    };
    if let Some(e) = edit {
        if let Some(v) = e.is_spoiler {
            draft.is_spoiler = v;
        }
        if let Some(v) = &e.visibility {
            draft.visibility = v.clone();
        }
        if let Some(v) = e.comments_enabled {
            draft.comments_enabled = v;
        }
        if let Some(v) = &e.custom_game_title {
            draft.custom_game_title = v.clone();
        }
        if let Some(v) = &e.description {
            draft.description = v.clone();
        }
    }
    draft
}

/// The sidebar's state across screenshots: the draft edits, the saves
/// waiting (by generation), the pending action and the delete
/// confirmation.
#[derive(Default)]
struct State {
    edits: HashMap<String, DraftEdit>,
    pending: HashMap<String, (u64, Draft)>,
    generation: u64,
    /// The pending action per screenshot: "upload" | "delete"
    action: HashMap<String, &'static str>,
    /// The confirmation's screenshot and the focus after the delete.
    delete: Option<(String, Option<String>)>,
    delete_motion: ModalMotion,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn default_visibility() -> String {
    let prefs = crate::app::preferences();
    let empty = serde_json::Map::new();
    hydra_core::screenshots::preferences::resolve(prefs.as_object().unwrap_or(&empty))
        .default_visibility
}

/// The screenshot's draft.
pub fn draft(s: &LocalScreenshot) -> ReviewDraft {
    let visibility = default_visibility();
    STATE.with(|st| review_draft(s, st.borrow().edits.get(&s.client_id), &visibility))
}

/// Applies a field's change: the edit shows at once; the draft is saved
/// 400 ms after the last change.
fn update_draft(s: &LocalScreenshot, update: DraftEdit, cx: &mut App) {
    let visibility = default_visibility();
    let (client_id, generation) = STATE.with(|st| {
        let mut st = st.borrow_mut();
        let edit = st.edits.entry(s.client_id.clone()).or_default();
        edit.merge(update);
        let next = review_draft(s, Some(&edit.clone()), &visibility);
        st.generation += 1;
        let generation = st.generation;
        let title = next.custom_game_title.trim().to_string();
        st.pending.insert(
            s.client_id.clone(),
            (
                generation,
                Draft {
                    is_spoiler: Some(next.is_spoiler),
                    visibility: Some(next.visibility.clone()),
                    comments_enabled: Some(next.comments_enabled),
                    custom_game_title: Some((!title.is_empty()).then_some(title)),
                    description: Some(hydra_core::screenshots::preferences::normalize_description(
                        Some(&next.description),
                    )),
                },
            ),
        );
        (s.client_id.clone(), generation)
    });
    redraw(cx);
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(DRAFT_SAVE_MS))
            .await;
        let _ = cx.update(|_| save(&client_id, Some(generation)));
    })
    .detach();
}

/// Saves the waiting draft (a write to the data folder's record).
fn save(client_id: &str, generation: Option<u64>) {
    let draft = STATE.with(|st| {
        let mut st = st.borrow_mut();
        let due = st
            .pending
            .get(client_id)
            .is_some_and(|(g, _)| generation.is_none_or(|want| *g == want));
        if due {
            st.pending.remove(client_id).map(|(_, d)| d)
        } else {
            None
        }
    });
    let Some(draft) = draft else { return };
    let client_id = client_id.to_string();
    std::thread::spawn(move || {
        if crate::screenshots::update_local_screenshot_draft(&client_id, draft).is_none() {
            log::error!("Failed to save the screenshot draft ({client_id})");
        }
    });
}

/// Saves every waiting draft now (the viewer moves on or closes).
pub fn flush_drafts() {
    let ids: Vec<String> = STATE.with(|st| st.borrow().pending.keys().cloned().collect());
    for id in ids {
        save(&id, None);
    }
}

/// Drops the waiting draft (before an upload).
fn cancel_draft(client_id: &str) {
    STATE.with(|st| st.borrow_mut().pending.remove(client_id));
}

/// The upload button's label key.
fn upload_label_key(uploading: bool, can_retry: bool) -> &'static str {
    if uploading {
        "big_picture.screenshots_uploading"
    } else if can_retry {
        "big_picture.screenshots_review_retry"
    } else {
        "big_picture.screenshots_review_upload"
    }
}

/// The screenshot's upload is in flight.
fn upload_in_flight(s: &LocalScreenshot) -> bool {
    s.is_active_upload()
}

/// The upload options of a draft: comments stay on while the comments
/// feature is off.
fn upload_options(
    draft: &ReviewDraft,
    custom: bool,
    comments_feature: bool,
) -> crate::screenshots::UploadOptions {
    let title = draft.custom_game_title.trim();
    crate::screenshots::UploadOptions {
        is_spoiler: draft.is_spoiler,
        visibility: draft.visibility.clone(),
        comments_enabled: Some(draft.comments_enabled || !comments_feature),
        custom_game_title: (custom && !title.is_empty()).then(|| title.to_string()),
        description: Some(hydra_core::screenshots::preferences::normalize_description(
            Some(&draft.description),
        )),
    }
}

/// Uploads: signed in, the waiting draft dropped, then the upload (an
/// account write; never pressed in a test).
fn upload(s: &LocalScreenshot, cx: &mut App) {
    if crate::app::user_details().is_none() {
        crate::big_picture::components::toast::show_error(
            tr("big_picture.screenshots_sign_in_to_upload").to_string(),
            settings_toast(),
            cx,
        );
        return;
    }
    cancel_draft(&s.client_id);
    let options = upload_options(
        &draft(s),
        s.shop == "custom",
        crate::screenshot_ui::comments_enabled(),
    );
    run_action(s.client_id.clone(), "upload", cx, move |client_id| {
        let queued = crate::screenshots::upload_local_screenshot(client_id, options)?;
        if queued.state == "deleted" {
            return Err("screenshot_missing".into());
        }
        Ok(())
    });
}

fn settings_toast() -> hydra_bp_data::toast::ToastOptions<Handler> {
    let mut options: hydra_bp_data::toast::ToastOptions<Handler> = Default::default();
    options.fallback_visual = Some(hydra_bp_data::toast::FallbackVisual::Settings);
    options
}

/// Runs an action: the pending action while it runs, an error toast if it
/// fails; `done` with whether it worked.
fn run_action(
    client_id: String,
    action: &'static str,
    cx: &mut App,
    task: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
) {
    run_action_then(client_id, action, cx, task, |_, _| {});
}

fn run_action_then(
    client_id: String,
    action: &'static str,
    cx: &mut App,
    task: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
    done: impl FnOnce(bool, &mut App) + Send + 'static,
) {
    let started = STATE.with(|st| {
        let mut st = st.borrow_mut();
        if st.action.contains_key(&client_id) {
            return false;
        }
        st.action.insert(client_id.clone(), action);
        true
    });
    if !started {
        return;
    }
    redraw(cx);
    let id = client_id.clone();
    crate::ui_thread::spawn(
        "bp-local-screenshot-action",
        move || task(&id),
        move |result, cx| {
            STATE.with(|st| st.borrow_mut().action.remove(&client_id));
            let ok = match result {
                Ok(()) => true,
                Err(e) => {
                    log::error!("Failed to {action} the local screenshot: {e}");
                    crate::big_picture::components::toast::show_error(
                        tr("big_picture.screenshots_review_action_failed").to_string(),
                        settings_toast(),
                        cx,
                    );
                    false
                }
            };
            done(ok, cx);
            redraw(cx);
        },
    );
}

/// Deletes: the focus moves to its target after the delete first, then
/// the screenshot is deleted; back to Delete if it failed; the
/// confirmation closes.
fn remove(cx: &mut App) {
    let Some((client_id, focus_after)) = STATE.with(|st| st.borrow().delete.clone()) else {
        return;
    };
    if let Some(id) = focus_after.clone() {
        request_focus(id, cx);
    }
    let delete_focus = delete_id(&client_id);
    let deleted_id = client_id.clone();
    run_action_then(
        client_id,
        "delete",
        cx,
        |client_id| {
            if !crate::screenshots::delete_local_screenshot(client_id) {
                return Err("screenshot_not_deleted".into());
            }
            Ok(())
        },
        move |ok, cx| {
            if ok {
                super::super::screenshots::lightbox::close_deleted_local(
                    &deleted_id,
                    focus_after.as_deref(),
                    cx,
                );
            } else if focus_after.is_some() {
                request_focus(delete_focus, cx);
            }
            STATE.with(|st| {
                st.borrow_mut()
                    .delete_motion
                    .set_visible(false, Instant::now())
            });
        },
    );
}

fn request_focus(id: String, cx: &mut App) {
    if let Some(window) = cx.active_window() {
        let _ = window.update(cx, |_, window, _| {
            nav::request_focus_when_available(&id, window)
        });
    }
}

/// An inline text field (the shared component): the custom game's title
/// or the description; a saved value goes into the draft.
#[allow(clippy::too_many_arguments)]
fn inline_text_field(
    s: &LocalScreenshot,
    focus_id: String,
    value: &str,
    placeholder: SharedString,
    glyph: &'static str,
    disabled: bool,
    overrides: FocusOverrides,
    width: f32,
    title: bool,
    window: &mut Window,
) -> AnyElement {
    use crate::big_picture::components::inline_text_field::{InlineTextField, Look};
    use hydra_core::screenshots::preferences as prefs;
    let target = s.clone();
    InlineTextField {
        focus_id,
        label: tr(if title {
            "big_picture.screenshots_custom_title_label"
        } else {
            "big_picture.screenshots_description_label"
        }),
        value: value.to_string(),
        placeholder,
        max_length: if title {
            prefs::CUSTOM_GAME_TITLE_MAX_LENGTH
        } else {
            prefs::DESCRIPTION_MAX_LENGTH
        },
        allow_empty: true,
        disabled,
        icon: Some((glyph, 18.)),
        navigation_overrides: Some(overrides),
        navigation_order: None,
        sanitize: (!title).then_some(prefs::sanitize_description_input as fn(&str) -> String),
        on_save: std::rc::Rc::new(move |value, _, cx| {
            let edit = if title {
                DraftEdit {
                    custom_game_title: Some(value),
                    ..DraftEdit::default()
                }
            } else {
                DraftEdit {
                    description: Some(value),
                    ..DraftEdit::default()
                }
            };
            update_draft(&target, edit, cx);
            true
        }),
        look: Look::BASE,
        width,
    }
    .render(window)
}

/// The sidebar: `stage` is the viewer's stage (the fields' left target),
/// `focus_after_delete` where the focus goes after a delete.
pub fn render(
    s: &LocalScreenshot,
    stage: FocusOverrideTarget,
    focus_after_delete: Option<String>,
    width: f32,
    window: &mut Window,
) -> AnyElement {
    let client_id = s.client_id.clone();
    let custom = s.shop == "custom";
    let undecided = s.state == "local";
    let can_retry = s.state == "failed"
        && hydra_core::screenshots::preferences::is_upload_retryable(s.last_error.as_deref());
    let can_upload = undecided || can_retry;
    let pending = STATE.with(|st| st.borrow().action.get(&client_id).copied());
    let busy = pending.is_some();
    let subscribed = crate::services::library_sync::has_active_subscription();
    let comments_feature = crate::screenshot_ui::comments_enabled();
    let ids = field_ids(&client_id);
    // the last review field's focus id
    let last_field = if subscribed {
        ids.visibility.clone()
    } else {
        ids.quality.clone()
    };
    let is_editable = editable(s);
    let uploading = pending == Some("upload") || upload_in_flight(s);
    let has_form = is_editable || uploading;
    let shows_upload = can_upload || uploading;
    let locked = busy || uploading;
    let upload_focus = upload_id(&client_id);
    let delete_focus = delete_id(&client_id);
    let draft = draft(s);
    let status = if uploading {
        "big_picture.screenshots_uploading"
    } else {
        match (s.state.as_str(), s.moderation_status.as_deref()) {
            ("uploaded", Some("APPROVED")) => "big_picture.screenshots_uploaded",
            ("uploaded", Some("BLOCKED")) => "big_picture.screenshots_review_upload_blocked",
            ("uploaded", _) => "big_picture.screenshots_under_review",
            ("failed", _) => "screenshots_capture.upload_failed",
            _ => "big_picture.screenshots_not_uploaded",
        }
    };
    let block = || FocusOverrideTarget::Block;
    let item = |id: &str| FocusOverrideTarget::item(id);
    // the details: 24 20 16 padding
    let inner_w = width - 40.;

    Group::vertical(format!("local-screenshot-sidebar:{client_id}")).scope(|| {
        let summary = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(2.)))
            .min_w_0()
            .child(
                // the game's title: 18px / 600
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(18.))
                    .line_height(theme::normal_line_height(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .child(crate::screenshot_ui::local_title(s)),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(theme::normal_line_height(13.))
                    .text_color(theme::text_secondary())
                    .child(super::super::screenshots::lightbox::capture_date(
                        s.captured_at,
                    )),
            )
            // the badge
            .child(
                div()
                    .flex_none()
                    .self_start()
                    .py(px(2.))
                    .px(px(theme::spacing(2.)))
                    .border_1()
                    .border_color(white(0.12))
                    .rounded(px(999.))
                    .text_size(px(12.))
                    .line_height(theme::normal_line_height(12.))
                    .text_color(theme::text_secondary())
                    .child(tr(status)),
            );

        let fields = has_form.then(|| {
            let after_spoiler = if comments_feature {
                ids.comments.clone()
            } else {
                ids.visibility.clone()
            };
            let before_visibility = if comments_feature {
                ids.comments.clone()
            } else {
                ids.spoiler.clone()
            };
            let down = item(if can_upload {
                &upload_focus
            } else {
                &delete_focus
            });
            let mut col = div().flex().flex_col().gap(px(theme::spacing(4.)));
            if custom {
                col = col.child(inline_text_field(
                    s,
                    ids.title.clone(),
                    draft.custom_game_title.trim(),
                    tr("big_picture.screenshots_custom_game"),
                    "pencil-simple",
                    locked,
                    FocusOverrides::new()
                        .with(FocusDirection::Up, block())
                        .with(FocusDirection::Left, stage.clone())
                        .with(FocusDirection::Right, block()),
                    inner_w,
                    true,
                    window,
                ));
            }
            col = col.child(inline_text_field(
                s,
                ids.description.clone(),
                &draft.description,
                tr("big_picture.screenshots_add_description"),
                "plus-bold",
                locked,
                FocusOverrides::new()
                    .with(
                        FocusDirection::Up,
                        if custom { item(&ids.title) } else { block() },
                    )
                    .with(FocusDirection::Left, stage.clone())
                    .with(FocusDirection::Right, block()),
                inner_w,
                false,
                window,
            ));
            let shot = s.clone();
            col = col.child(
                Checkbox::new(ids.spoiler.clone(), draft.is_spoiler)
                    .block(true)
                    .label(tr("big_picture.screenshots_mark_spoiler"))
                    .secondary_text(tr("big_picture.screenshots_mark_spoiler_description"))
                    .disabled(locked)
                    .width(inner_w)
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Up, item(&ids.description))
                            .with(FocusDirection::Down, item(&after_spoiler))
                            .with(FocusDirection::Left, stage.clone())
                            .with(FocusDirection::Right, block()),
                    )
                    .on_change(move |v, _, cx| {
                        update_draft(
                            &shot,
                            DraftEdit {
                                is_spoiler: Some(v),
                                ..Default::default()
                            },
                            cx,
                        )
                    })
                    .render(),
            );
            if comments_feature {
                let shot = s.clone();
                col = col.child(
                    Checkbox::new(ids.comments.clone(), draft.comments_enabled)
                        .block(true)
                        .label(tr("big_picture.screenshots_allow_comments"))
                        .disabled(locked)
                        .width(inner_w)
                        .navigation_overrides(
                            FocusOverrides::new()
                                .with(FocusDirection::Up, item(&ids.spoiler))
                                .with(FocusDirection::Down, item(&ids.visibility))
                                .with(FocusDirection::Left, stage.clone())
                                .with(FocusDirection::Right, block()),
                        )
                        .on_change(move |v, _, cx| {
                            update_draft(
                                &shot,
                                DraftEdit {
                                    comments_enabled: Some(v),
                                    ..Default::default()
                                },
                                cx,
                            )
                        })
                        .render(),
                );
            }
            let shot = s.clone();
            col = col.child(
                SegmentedControl::new(
                    ids.visibility.clone(),
                    draft.visibility.clone(),
                    vec![
                        (
                            "PUBLIC".into(),
                            tr("big_picture.screenshots_visibility_public"),
                        ),
                        (
                            "FRIENDS".into(),
                            tr("big_picture.screenshots_visibility_friends"),
                        ),
                        (
                            "PRIVATE".into(),
                            tr("big_picture.screenshots_visibility_private"),
                        ),
                    ],
                    move |v, _, cx| {
                        update_draft(
                            &shot,
                            DraftEdit {
                                visibility: Some(v.to_string()),
                                ..Default::default()
                            },
                            cx,
                        )
                    },
                )
                .label(tr("big_picture.screenshots_visibility_label"))
                .disabled(locked)
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(FocusDirection::Up, item(&before_visibility))
                        .with(
                            FocusDirection::Down,
                            if subscribed {
                                down.clone()
                            } else {
                                item(&ids.quality)
                            },
                        )
                        .with(FocusDirection::Left, stage.clone()),
                )
                .render(),
            );
            if !subscribed {
                // the quality options; picking 1080p only explains Hydra Cloud
                col = col.child(
                    DropdownSelect::new(
                        ids.quality.clone(),
                        "STANDARD",
                        vec![
                            DropdownOption::new("STANDARD", "720p"),
                            DropdownOption::new("CLOUD", "1080p"),
                        ],
                        |v, _, cx| {
                            if v == "CLOUD" {
                                let mut options: hydra_bp_data::toast::ToastOptions<Handler> =
                                    Default::default();
                                options.message = Some(
                                    tr("big_picture.screenshots_review_quality_cloud_message")
                                        .to_string(),
                                );
                                crate::big_picture::components::toast::show_error(
                                    tr("big_picture.screenshots_review_quality_cloud_title")
                                        .to_string(),
                                    options,
                                    cx,
                                );
                            }
                        },
                    )
                    .label(tr("big_picture.screenshots_review_quality"))
                    .disabled(locked)
                    .width(inner_w)
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Up, item(&ids.visibility))
                            .with(FocusDirection::Down, down.clone())
                            .with(FocusDirection::Left, stage.clone())
                            .with(FocusDirection::Right, block()),
                    )
                    .render(window),
                );
            }
            col
        });

        let footer = has_form.then(|| {
            Group::horizontal(format!("local-screenshot-sidebar-actions:{client_id}")).scope(|| {
                let upload_button = shows_upload.then(|| {
                    let shot = s.clone();
                    Button::new(
                        upload_focus.clone(),
                        tr(upload_label_key(uploading, can_retry)),
                    )
                    .full_width()
                    .icon(
                        if can_retry {
                            "arrow-clockwise"
                        } else {
                            "cloud-arrow-up"
                        },
                        18.,
                    )
                    .disabled(busy || uploading)
                    .loading(uploading && !crate::theme::software_rendering())
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Left, stage.clone())
                            .with(FocusDirection::Up, item(&last_field)),
                    )
                    // an account write: never pressed in a test
                    .accept_mouse_in_gamepad_mode()
                    .on_click(Handler::new(move |_, cx| upload(&shot, cx)))
                    .render(window)
                });
                let mut delete = Button::new(delete_focus.clone(), "")
                    .variant(Variant::Danger)
                    .size(Size::Icon)
                    .icon("trash", 20.)
                    .disabled(locked)
                    .loading(pending == Some("delete"))
                    .accept_mouse_in_gamepad_mode()
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(
                                FocusDirection::Left,
                                if shows_upload {
                                    item(&upload_focus)
                                } else {
                                    stage.clone()
                                },
                            )
                            .with(FocusDirection::Right, block())
                            .with(FocusDirection::Up, item(&last_field)),
                    )
                    .on_click({
                        let client_id = client_id.clone();
                        let focus_after = focus_after_delete.clone();
                        Handler::new(move |_, cx| {
                            STATE.with(|st| {
                                let mut st = st.borrow_mut();
                                st.delete = Some((client_id.clone(), focus_after.clone()));
                                st.delete_motion.set_visible(true, Instant::now());
                            });
                            redraw(cx);
                        })
                    });
                delete.label = None;
                // the actions: gap 8; Upload flex 1
                div()
                    .flex()
                    .gap(px(theme::spacing(2.)))
                    .child(nav::elements::region_probe(&format!(
                        "local-screenshot-sidebar-actions:{client_id}"
                    )))
                    .children(upload_button.map(|b| div().flex_1().min_w_0().child(b)))
                    .child(div().flex_none().child(delete.render(window)))
                    .into_any_element()
            })
        });

        // the details (flex 1, scrolls) with the footer at the bottom
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(nav::elements::region_probe(&format!(
                "local-screenshot-sidebar:{client_id}"
            )))
            .child(
                div()
                    .id(SharedString::from(format!(
                        "local-screenshot-details:{client_id}"
                    )))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .pt(px(theme::spacing(6.)))
                    .px(px(theme::spacing(5.)))
                    .pb(px(theme::spacing(4.)))
                    .child(summary)
                    .children(fields)
                    .child(
                        div()
                            .mt_auto()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(3.)))
                            .children(footer),
                    ),
            )
            .into_any_element()
    })
}

/// The sidebar's confirmation modal (the game page draws it after the
/// lightbox; it goes to the modal layer).
pub fn render_delete(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
    let now = Instant::now();
    let (mounted, loading) = STATE.with(|st| {
        let st = st.borrow();
        let loading = st
            .delete
            .as_ref()
            .is_some_and(|(id, _)| st.action.get(id) == Some(&"delete"));
        (st.delete_motion.mounted(now), loading)
    });
    if !mounted {
        return None;
    }
    let motion = STATE.with(|st| std::mem::take(&mut st.borrow_mut().delete_motion));
    let modal = ConfirmationModal {
        layer_id: "local-screenshot-sidebar-delete-confirmation".into(),
        title: exact(&tr("big_picture.screenshots_review_delete_title")),
        description: exact(&tr("big_picture.screenshots_review_delete_description")),
        confirm_label: exact(&tr("big_picture.screenshots_review_delete")),
        cancel_label: exact(&tr("big_picture.screenshots_cancel")),
        on_close: Handler::new(|_, cx| {
            STATE.with(|st| {
                st.borrow_mut()
                    .delete_motion
                    .set_visible(false, Instant::now())
            });
            redraw(cx);
        }),
        // the delete: never pressed in a test
        on_confirm: Handler::new(|_, cx| remove(cx)),
        loading,
        danger: true,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render(&motion, window);
    STATE.with(|st| st.borrow_mut().delete_motion = motion);
    modal.map(|modal| crate::big_picture::components::window_portal(modal, window))
}
