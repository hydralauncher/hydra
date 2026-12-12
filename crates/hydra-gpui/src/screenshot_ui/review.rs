//! The viewer's panel for a screenshot that isn't uploaded, with the review
//! the upload takes: the custom game's title and the description (inline
//! edit fields), who can see it and the upload quality (segmented controls,
//! the indicator sliding 0.4s with cubic-bezier(0.34, 1.4, 0.64, 1)),
//! spoiler and comments, then Upload / Uploading… / Retry and Delete.
//! The fields are a draft per screenshot saved 300ms after the last change, and at once when the field saves, the
//! upload starts or the viewer moves on.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    canvas, div, millis, prelude::*, px, svg,
};
use hydra_core::screenshots::preferences::{
    CUSTOM_GAME_TITLE_MAX_LENGTH, DESCRIPTION_MAX_LENGTH, VISIBILITY_OPTIONS, is_upload_retryable,
    normalize_description, sanitize_description_input,
};
use hydra_core::screenshots::{Draft, LocalScreenshot};

use super::viewer::Viewer;
use super::{format_date_time, local_title, viewer_id};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::inline_edit::{self, InlineEdit, Variant};
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button};
use crate::screenshots::UploadOptions;
use crate::theme::{self, Tween, ease, hex, white};

/// DRAFT_SAVE_DELAY_MS
const DRAFT_SAVE_MS: u64 = 300;
/// AWAITED_UPLOAD_STATE_TIMEOUT_MS
const AWAITED_MS: u64 = 5000;
/// the segmented indicator's slide
const SLIDE_MS: f32 = 400.0;

fn tc(key: &str) -> SharedString {
    crate::app::tr(&format!("screenshots_capture.{key}"))
}

fn segment_ease(t: f32) -> f32 {
    theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, t)
}

/// The review's fields for one screenshot.
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewDraft {
    pub is_spoiler: bool,
    pub visibility: String,
    pub comments_enabled: bool,
    pub custom_game_title: String,
    pub description: String,
}

impl ReviewDraft {
    /// The draft from the screenshot's saved fields.
    pub fn from(s: &LocalScreenshot) -> Self {
        ReviewDraft {
            is_spoiler: s.is_spoiler,
            visibility: s.visibility.clone(),
            comments_enabled: s.comments_enabled.unwrap_or(true),
            custom_game_title: s.custom_game_title.clone().unwrap_or_default(),
            description: s.description.clone().unwrap_or_default(),
        }
    }

    /// The draft as the local screenshot saves it.
    fn to_draft(&self) -> Draft {
        Draft {
            is_spoiler: Some(self.is_spoiler),
            visibility: Some(self.visibility.clone()),
            comments_enabled: Some(self.comments_enabled),
            custom_game_title: Some(Some(self.custom_game_title.clone())),
            description: Some(Some(self.description.clone())),
        }
    }

    /// The upload's options (comments stay on where the feature is off).
    pub fn upload_options(&self, s: &LocalScreenshot, comments_feature: bool) -> UploadOptions {
        let title = self.custom_game_title.trim();
        UploadOptions {
            is_spoiler: self.is_spoiler,
            visibility: self.visibility.clone(),
            comments_enabled: Some(self.comments_enabled || !comments_feature),
            custom_game_title: (s.shop == "custom" && !title.is_empty()).then(|| title.to_string()),
            description: Some(normalize_description(Some(&self.description))),
        }
    }
}

/// The fields can change: the screenshot is local or its upload failed.
fn editable(s: &LocalScreenshot) -> bool {
    matches!(s.state.as_str(), "local" | "failed")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    Upload,
    Delete,
}

struct Segmented {
    slide: Tween,
    width: Rc<Cell<f32>>,
}

/// What the viewer keeps for the review panel.
#[derive(Default)]
pub struct State {
    drafts: HashMap<String, ReviewDraft>,
    /// drafts waiting for their save (the generation of the last change)
    dirty: HashMap<String, u64>,
    generation: u64,
    title_edits: HashMap<String, Entity<InlineEdit>>,
    description_edits: HashMap<String, Entity<InlineEdit>>,
    segmented: HashMap<String, Segmented>,
    pending: HashMap<String, Pending>,
    /// the state the upload was asked from, until the list moves on (or 5s)
    awaited: HashMap<String, (String, Instant)>,
}

impl State {
    /// The screenshot's draft, else one from its saved fields.
    fn draft(&self, s: &LocalScreenshot) -> ReviewDraft {
        self.drafts
            .get(&s.client_id)
            .cloned()
            .unwrap_or_else(|| ReviewDraft::from(s))
    }

    /// The draft fields have the keyboard.
    pub fn input_focused(&self, window: &Window, cx: &App) -> bool {
        self.title_edits
            .values()
            .chain(self.description_edits.values())
            .any(|e| e.read(cx).input_focused(window, cx))
    }
}

fn persist(client_id: &str, draft: Draft, cx: &mut App) {
    if super::mock_enabled() {
        super::local_mock::apply_draft(client_id, &draft, cx);
        return;
    }
    let id = client_id.to_string();
    std::thread::spawn(move || {
        if crate::screenshots::update_local_screenshot_draft(&id, draft).is_none() {
            log::error!(target: "renderer", "Failed to save the screenshot draft {id}");
        }
    });
}

/// Every draft waiting for its save is saved now.
pub fn flush(v: &mut Viewer, cx: &mut Context<Viewer>) {
    let dirty: Vec<String> = v.review.dirty.drain().map(|(id, _)| id).collect();
    for id in dirty {
        if let Some(draft) = v.review.drafts.get(&id).map(ReviewDraft::to_draft) {
            cx.defer(move |cx| persist(&id, draft, cx));
        }
    }
}

/// A changed draft: kept, then saved 300ms after the last change.
fn update_draft(v: &mut Viewer, client_id: &str, draft: ReviewDraft, cx: &mut Context<Viewer>) {
    v.review.drafts.insert(client_id.to_string(), draft);
    v.review.generation += 1;
    let generation = v.review.generation;
    v.review.dirty.insert(client_id.to_string(), generation);
    let id = client_id.to_string();
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(DRAFT_SAVE_MS))
            .await;
        let _ = this.update(cx, |v, cx| {
            if v.review.dirty.get(&id) == Some(&generation) {
                v.review.dirty.remove(&id);
                if let Some(draft) = v.review.drafts.get(&id).map(ReviewDraft::to_draft) {
                    cx.defer(move |cx| persist(&id, draft, cx));
                }
            }
        });
    })
    .detach();
    cx.notify();
}

/// A draft change from outside the viewer's update (a field's save).
fn change_draft(s: &LocalScreenshot, f: impl FnOnce(&mut ReviewDraft), commit: bool, cx: &mut App) {
    let Some(viewer) = super::viewer::entity(cx) else {
        return;
    };
    viewer.update(cx, |v, cx| {
        let mut draft = v.review.draft(s);
        f(&mut draft);
        update_draft(v, &s.client_id, draft, cx);
        if commit {
            flush(v, cx);
        }
    });
}

fn has_active_subscription() -> bool {
    crate::app::user_details()
        .and_then(|u| {
            u.get("subscription")?
                .get("expiresAt")?
                .as_str()
                .and_then(hydra_core::library::parse_iso_millis)
        })
        .is_some_and(|expires| expires > crate::app::now_ms())
}

/// The Hydra Cloud badge: "Hydra Cloud" on the darkened teal-to-blue
/// gradient.
fn cloud_badge() -> AnyElement {
    div()
        .flex_none()
        .px(px(8.))
        .rounded(px(4.))
        .bg(gpui::linear_gradient(
            270.,
            gpui::linear_color_stop(hex(0x0f7b67), 0.5),
            gpui::linear_color_stop(hex(0x2b4486), 1.0),
        ))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(0xffffff))
        .whitespace_nowrap()
        .child("Hydra Cloud")
        .into_any_element()
}

struct SegOption {
    value: &'static str,
    label: SharedString,
    locked: bool,
    addon: Option<AnyElement>,
}

/// A segmented control (who can see it, the upload quality).
#[allow(clippy::too_many_arguments)]
fn segmented(
    v: &mut Viewer,
    key: String,
    label: SharedString,
    options: Vec<SegOption>,
    value: &str,
    disabled: bool,
    on_change: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    now: Instant,
    window: &mut Window,
) -> AnyElement {
    let n = options.len().max(1) as f32;
    let index = options.iter().position(|o| o.value == value).unwrap_or(0) as f32;
    let seg = v
        .review
        .segmented
        .entry(key.clone())
        .or_insert_with(|| Segmented {
            slide: Tween::new(index, SLIDE_MS, segment_ease),
            width: Rc::new(Cell::new(0.0)),
        });
    seg.slide.set(index, now);
    if seg.slide.running(now) {
        window.request_animation_frame();
    }
    // (100% - 4px - (n - 1) * 2px) / n wide, translateX(i * (100% + 2px))
    let track_w = seg.width.get();
    let inner = (track_w - 2.0 - 4.0 - (n - 1.0) * 2.0).max(0.0);
    let ind_w = inner / n;
    let x = 2.0 + seg.slide.value(now) * (ind_w + 2.0);
    let width_cell = seg.width.clone();
    let mut track = div()
        .relative()
        .flex()
        .gap(px(2.))
        .p(px(2.))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .bg(hex(theme::BACKGROUND))
        .when(disabled, |d| d.opacity(0.5))
        .child(
            canvas(
                move |b, _, _| width_cell.set(f32::from(b.size.width)),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .when(track_w > 0.0, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(1.))
                    .bottom(px(1.))
                    .left(px(x - 1.0))
                    .w(px(ind_w))
                    .rounded(px(6.))
                    .bg(hex(0x262626))
                    .border_1()
                    .border_color(white(0.06)),
            )
        });
    for (i, option) in options.into_iter().enumerate() {
        let selected = option.value == value;
        let on_change = on_change.clone();
        let value = option.value;
        track = track.child(
            div()
                .id(SharedString::from(format!("{key}-{i}")))
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(32.))
                .px(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .rounded(px(6.))
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::BOLD)
                .whitespace_nowrap()
                .text_color(hex(if selected { theme::MUTED } else { theme::BODY }))
                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                .map(|d| {
                    if disabled {
                        d.cursor(gpui::CursorStyle::OperationNotAllowed)
                    } else {
                        d.cursor_pointer()
                            .hover(|s| s.text_color(hex(theme::MUTED)))
                            .on_click(move |_, window, cx| on_change(value, window, cx))
                    }
                })
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .when(option.locked, |d| d.opacity(0.5))
                        .child(option.label),
                )
                .children(option.addon),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().text_color(hex(theme::BODY)).child(label))
        .child(track)
        .into_any_element()
}

/// The field entity for `client_id`, made the first time.
fn field(
    map: &mut HashMap<String, Entity<InlineEdit>>,
    client_id: &str,
    make: impl FnOnce() -> inline_edit::Options,
    initial: &str,
    cx: &mut App,
) -> Entity<InlineEdit> {
    map.entry(client_id.to_string())
        .or_insert_with(|| inline_edit::new(make(), initial.to_string(), cx))
        .clone()
}

/// The panel of a screenshot that isn't uploaded.
pub fn render(
    v: &mut Viewer,
    s: &LocalScreenshot,
    window: &mut Window,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let now = Instant::now();
    let id = s.client_id.clone();
    // the awaited upload state: until the list moves on from it, or 5s
    if let Some((state, at)) = v.review.awaited.get(&id)
        && (*state != s.state || now.duration_since(*at) >= Duration::from_millis(AWAITED_MS))
    {
        v.review.awaited.remove(&id);
    }
    if v.review.awaited.contains_key(&id) {
        window.request_animation_frame();
    }
    let pending = v.review.pending.get(&id).copied();
    let awaited = v.review.awaited.contains_key(&id);
    let busy = pending.is_some() || awaited;
    let upload_pending = pending == Some(Pending::Upload) || awaited;
    let uploading = upload_pending
        || matches!(s.state.as_str(), "queued" | "uploading")
        || (s.state == "uploaded" && s.moderation_status.as_deref() != Some("BLOCKED"));
    let draft = v.review.draft(s);
    let form_disabled = busy || !editable(s);
    let comments_feature = super::comments_enabled();
    // ---- the custom game's title and the description
    let title_field = (s.shop == "custom" && editable(s)).then(|| {
        let edit = field(
            &mut v.review.title_edits,
            &id,
            || inline_edit::Options {
                id: format!("review-title-{id}").into(),
                label: tc("custom_game_title_edit"),
                placeholder: Some(tc("custom_game_default_title")),
                max_len: CUSTOM_GAME_TITLE_MAX_LENGTH,
                allow_empty: true,
                multiline: false,
                sanitize: None,
                variant: Variant::Title,
            },
            &draft.custom_game_title,
            cx,
        );
        let screenshot = s.clone();
        let on_save: inline_edit::SaveFn = Rc::new(move |value, cx| {
            let screenshot = screenshot.clone();
            // after the field's update
            cx.defer(move |cx| {
                change_draft(
                    &screenshot,
                    |d| d.custom_game_title = value.trim().to_string(),
                    true,
                    cx,
                )
            });
            true
        });
        edit.update(cx, |e, cx| {
            e.sync(&draft.custom_game_title, busy, false, on_save, cx)
        });
        edit.into_any_element()
    });
    let description = {
        let edit = field(
            &mut v.review.description_edits,
            &id,
            || inline_edit::Options {
                id: format!("review-description-{id}").into(),
                label: tc("description_label"),
                placeholder: Some(tc("description_add")),
                max_len: DESCRIPTION_MAX_LENGTH,
                allow_empty: true,
                multiline: true,
                sanitize: Some(sanitize_description_input),
                variant: Variant::Plain,
            },
            &draft.description,
            cx,
        );
        let screenshot = s.clone();
        let on_save: inline_edit::SaveFn = Rc::new(move |value, cx| {
            let screenshot = screenshot.clone();
            cx.defer(move |cx| change_draft(&screenshot, |d| d.description = value, true, cx));
            true
        });
        edit.update(cx, |e, cx| {
            e.sync(&draft.description, form_disabled, false, on_save, cx)
        });
        edit.into_any_element()
    };
    // ---- who can see it, the quality
    let visibility = {
        let screenshot = s.clone();
        let on_change: Rc<dyn Fn(&'static str, &mut Window, &mut App)> =
            Rc::new(move |value, _, cx| {
                change_draft(&screenshot, |d| d.visibility = value.to_string(), false, cx)
            });
        let options = VISIBILITY_OPTIONS
            .iter()
            .map(|v| SegOption {
                value: v,
                label: tc(match *v {
                    "FRIENDS" => "visibility_friends_short",
                    "PRIVATE" => "visibility_private",
                    _ => "visibility_public",
                }),
                locked: false,
                addon: None,
            })
            .collect();
        segmented(
            v,
            format!("review-visibility-{id}"),
            tc("visibility_label"),
            options,
            &draft.visibility,
            form_disabled,
            on_change,
            now,
            window,
        )
    };
    let quality = (!has_active_subscription()).then(|| {
        let on_change: Rc<dyn Fn(&'static str, &mut Window, &mut App)> = Rc::new(|value, _, _| {
            if value == "CLOUD" {
                crate::hydra_cloud::show("achievements");
            }
        });
        segmented(
            v,
            format!("review-quality-{id}"),
            tc("upload_quality"),
            vec![
                SegOption {
                    value: "STANDARD",
                    label: "720p".into(),
                    locked: false,
                    addon: None,
                },
                SegOption {
                    value: "CLOUD",
                    label: "1080p".into(),
                    locked: true,
                    addon: Some(cloud_badge()),
                },
            ],
            "STANDARD",
            form_disabled,
            on_change,
            now,
            window,
        )
    });
    // ---- spoiler (with its hint) and comments
    let spoiler = {
        let screenshot = s.clone();
        let checked = draft.is_spoiler;
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                checkbox(
                    format!("review-spoiler-{id}"),
                    checked,
                    tc("spoiler_label"),
                    form_disabled,
                )
                .when(!form_disabled, |d| {
                    d.on_click(move |_, _, cx| {
                        change_draft(&screenshot, |d| d.is_spoiler = !checked, false, cx)
                    })
                }),
            )
            .child(
                div()
                    .pl(px(28.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .opacity(0.7)
                    .child(tc("spoiler_hint")),
            )
    };
    let comments = comments_feature.then(|| {
        let screenshot = s.clone();
        let checked = draft.comments_enabled;
        checkbox(
            format!("review-comments-{id}"),
            checked,
            super::t("allow_comments"),
            form_disabled,
        )
        .when(!form_disabled, |d| {
            d.on_click(move |_, _, cx| {
                change_draft(&screenshot, |d| d.comments_enabled = !checked, false, cx)
            })
        })
    });
    // ---- the action buttons
    let delete = {
        let screenshot = s.clone();
        let off = busy || uploading;
        tooltip::attach(
            button(format!("review-delete-{id}"), ButtonTheme::Danger)
                .disabled(off)
                .glyph("trash-16", 16.0)
                .on_click(move |_, _, cx| request_delete(&screenshot, cx))
                .w(px(40.))
                .flex_none()
                .px_0(),
            format!("review-delete-{id}"),
            tc("delete"),
            Place::Top,
        )
    };
    let upload_button = if uploading {
        Some(
            button(format!("review-upload-{id}"), ButtonTheme::Primary)
                .disabled(true)
                .child(spinner(window))
                .label(tc("uploading_button"))
                .build()
                .flex_1()
                .gap(px(8.)),
        )
    } else if s.state == "local" {
        let screenshot = s.clone();
        Some(
            button(format!("review-upload-{id}"), ButtonTheme::Primary)
                .disabled(busy)
                .glyph("upload", 16.0)
                .label(tc("upload"))
                .on_click(move |_, _, cx| upload(&screenshot, cx))
                .flex_1()
                .gap(px(8.)),
        )
    } else if s.state == "failed" && is_upload_retryable(s.last_error.as_deref()) {
        let screenshot = s.clone();
        Some(
            button(format!("review-upload-{id}"), ButtonTheme::Outline)
                .disabled(busy)
                .label(tc("retry"))
                .on_click(move |_, _, cx| upload(&screenshot, cx))
                .flex_1(),
        )
    } else {
        None
    };
    let show_actions = uploading || matches!(s.state.as_str(), "local" | "failed");
    // ---- the panel (.local-screenshot-panel: 16px padding and gaps)
    div()
        .id("viewer-local")
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(16.))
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
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(local_title(s))
                        .child(div().opacity(0.6).child("·"))
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .opacity(0.8)
                                .child(format_date_time(s.captured_at)),
                        ),
                )
                .when(s.state != "uploaded", |d| {
                    d.child(
                        div()
                            .self_start()
                            .px(px(8.))
                            .py(px(2.))
                            .rounded_full()
                            .border_1()
                            .border_color(theme::border())
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(tc("not_uploaded")),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(title_field)
                .child(description)
                .child(visibility)
                .children(quality)
                .child(spoiler)
                .children(comments),
        )
        .when(show_actions, |d| {
            d.child(
                div()
                    .mt_auto()
                    .flex()
                    .gap(px(8.))
                    .children(upload_button)
                    .child(delete),
            )
        })
        .into_any_element()
}

/// .screenshot-review-item__upload-spinner: 14px, a 2px ring with its top
/// open, a turn every 0.8s.
fn spinner(window: &mut Window) -> AnyElement {
    window.request_animation_frame();
    let turn = (crate::app::now_ms() % 800) as f32 / 800.0 * std::f32::consts::TAU;
    svg()
        .path(icon("ring-arc-22"))
        .size(px(14.))
        .flex_none()
        .text_color(crate::components::Button::foreground(
            ButtonTheme::Primary,
            true,
        ))
        .with_transformation(gpui::Transformation::rotate(gpui::radians(turn)))
        .into_any_element()
}

fn set_pending(client_id: &str, pending: Option<Pending>, cx: &mut App) {
    let Some(viewer) = super::viewer::entity(cx) else {
        return;
    };
    viewer.update(cx, |v, cx| {
        match pending {
            Some(p) => {
                v.review.pending.insert(client_id.to_string(), p);
            }
            None => {
                v.review.pending.remove(client_id);
            }
        }
        cx.notify();
    });
}

/// Upload: signed in, the drafts saved, then the upload with the draft's
/// options; a queued answer from another state waits for the list to catch
/// up.
fn upload(s: &LocalScreenshot, cx: &mut App) {
    if viewer_id().is_none() {
        toast::error(tc("upload_sign_in_required"), cx);
        return;
    }
    let Some(viewer) = super::viewer::entity(cx) else {
        return;
    };
    let draft = viewer.update(cx, |v, cx| {
        flush(v, cx);
        v.review.draft(s)
    });
    let options = draft.upload_options(s, super::comments_enabled());
    let id = s.client_id.clone();
    let requested = s.state.clone();
    set_pending(&id, Some(Pending::Upload), cx);
    let done = move |result: Result<LocalScreenshot, String>, cx: &mut App| {
        set_pending(&id, None, cx);
        match result {
            Ok(queued) => {
                if queued.state != requested
                    && let Some(viewer) = super::viewer::entity(cx)
                {
                    viewer.update(cx, |v, cx| {
                        v.review
                            .awaited
                            .insert(id.clone(), (requested.clone(), Instant::now()));
                        cx.notify();
                    });
                }
            }
            Err(error) => {
                log::error!(target: "renderer", "Failed to upload the screenshot: {error}");
                let key = if error.contains("user not logged in") {
                    "upload_sign_in_required"
                } else if error.contains("screenshot_missing") {
                    "error_missing_file"
                } else {
                    "error_generic"
                };
                toast::error(tc(key), cx);
            }
        }
    };
    if super::mock_enabled() {
        // nothing leaves the app: the mock list plays the upload
        let id = s.client_id.clone();
        cx.defer(move |cx| {
            let result =
                super::local_mock::upload(&id, cx).ok_or_else(|| "screenshot_missing".into());
            done(result, cx);
        });
        return;
    }
    let client = s.client_id.clone();
    crate::ui_thread::spawn(
        "screenshot-review-upload",
        move || crate::screenshots::upload_local_screenshot(&client, options),
        done,
    );
}

/// Delete: the confirmation, then the deletion.
fn request_delete(s: &LocalScreenshot, cx: &mut App) {
    let client_id = s.client_id.clone();
    let confirm = Confirm::new(
        tc("delete_confirm_title"),
        tc("delete_confirm_description"),
        tc("delete_confirm_button"),
        tc("cancel"),
        true,
        move |_, cx| {
            let id = client_id.clone();
            set_pending(&id, Some(Pending::Delete), cx);
            if super::mock_enabled() {
                super::local_mock::remove(&id, cx);
                set_pending(&id, None, cx);
                return;
            }
            let client = id.clone();
            crate::ui_thread::spawn(
                "screenshot-review-delete",
                move || crate::screenshots::delete_local_screenshot(&client),
                move |_, cx| set_pending(&id, None, cx),
            );
        },
    );
    modal::confirm(confirm, cx);
}

/// A `?screenshot=` id that names a mock local screenshot (`mock-local-*`).
pub fn is_mock_local(id: &str) -> bool {
    super::mock_enabled() && id.starts_with("mock-local-")
}
