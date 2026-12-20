//! The viewer's side panel: an uploaded screenshot's (its description, the
//! owner and the game, when it was taken, the like, copy, delete and report
//! actions) and a local one's (the game, the date and "Not uploaded").

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ObjectFit, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::{self as logic, Screenshot};

use super::hub::{self, hub};
use super::viewer::{Entry, Viewer, close_viewer};
use super::{format_date_time, game_path, game_title, local_title, profile_path, t, viewer_id};
use crate::assets::icon;
use crate::components::inline_edit;
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::components::tooltip::{self, Place};
use crate::theme::{self, ease, hex, white};
use hydra_core::screenshots::preferences::{DESCRIPTION_MAX_LENGTH, sanitize_description_input};

/// The screenshot actions in flight (the ones the panel shows).
#[derive(Default)]
pub struct Actions {
    pub copying: HashSet<String>,
    pub updating: HashSet<String>,
    pub deleting: HashSet<String>,
    pub reporting: HashSet<String>,
    pub reported: HashSet<String>,
}

fn with_actions(f: impl FnOnce(&mut Actions), cx: &mut App) {
    if let Some(viewer) = super::viewer::entity(cx) {
        viewer.update(cx, |v, cx| {
            f(&mut v.actions);
            cx.notify();
        });
    }
}

pub fn render(
    v: &mut Viewer,
    entry: &Entry,
    window: &mut Window,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    match entry {
        Entry::Uploaded(s) => uploaded_panel(v, s, window, cx),
        Entry::Local(s) => super::review::render(v, s, window, cx),
    }
}

/// A link in the byline: muted, 500, underlined on hover; it closes the
/// viewer and navigates.
fn byline_link(id: String, path: String, children: Vec<AnyElement>) -> Stateful<Div> {
    let group = SharedString::from(format!("{id}-group"));
    div()
        .id(ElementId::Name(id.into()))
        .group(group)
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(theme::MUTED))
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| {
            close_viewer(cx);
            crate::shell::navigate(path.clone(), cx);
        })
        .children(children)
}

/// A small square picture (the avatar, the game icon), or its fallback.
fn small_picture(
    url: Option<&str>,
    size: f32,
    fallback: &'static str,
    fallback_size: f32,
    now: Instant,
    cx: &mut App,
) -> AnyElement {
    let device = (size * crate::app::scale()).ceil() as u32;
    let pic = url
        .filter(|u| !u.is_empty())
        .map(|u| hub(cx).update(cx, |h, hcx| h.picture(u, device, now, hcx)));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .overflow_hidden()
        .bg(theme::border())
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic.and_then(|p| p.image) {
            Some(image) => d.child(
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(ObjectFit::Cover),
            ),
            None => d.child(
                svg()
                    .path(icon(fallback))
                    .size(px(fallback_size))
                    .text_color(hex(theme::BODY)),
            ),
        })
        .into_any_element()
}

/// .screenshot-lightbox__tag
fn tag(glyph: Option<&'static str>, label: SharedString) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.06))
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(theme::BODY))
        .children(glyph.map(|g| {
            svg()
                .path(icon(g))
                .size(px(12.))
                .text_color(hex(theme::BODY))
        }))
        .child(label)
}

/// .screenshot-lightbox__action: 36px tall, 0 12px, a 1px border, radius
/// 6, white .06 (.12 and $muted-color on hover, 0.2s); disabled at 0.5.
fn action(
    id: String,
    icon_only: bool,
    danger: bool,
    disabled: bool,
    active: bool,
) -> Stateful<Div> {
    let color = if danger || active {
        hex(theme::MUTED)
    } else {
        hex(theme::BODY)
    };
    div()
        .id(ElementId::Name(id.into()))
        .min_h(px(36.))
        .when(icon_only, |d| d.w(px(36.)))
        .when(!icon_only, |d| d.px(px(12.)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(if danger { white(0.0) } else { theme::border() })
        .bg(if danger {
            hex(theme::DANGER)
        } else {
            white(0.06)
        })
        .text_size(px(theme::BODY_SIZE))
        .text_color(color)
        .transitions(|tr| {
            tr.bg(millis(200).with_easing(ease))
                .text_color(millis(200).with_easing(ease))
        })
        .map(|d| {
            if disabled {
                d.opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            } else if danger {
                d.cursor_pointer().hover(|s| s.bg(hex(0xb3203f)))
            } else {
                d.cursor_pointer()
                    .hover(|s| s.bg(white(0.12)).text_color(hex(theme::MUTED)))
            }
        })
}

fn action_icon(glyph: &'static str, color: gpui::Rgba) -> AnyElement {
    svg()
        .path(icon(glyph))
        .size(px(16.))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

fn uploaded_panel(
    v: &mut Viewer,
    s: &Screenshot,
    window: &mut Window,
    cx: &mut Context<Viewer>,
) -> AnyElement {
    let now = Instant::now();
    let me = viewer_id();
    let is_owner = me.as_deref() == Some(s.owner.id.as_str());
    let approved = s.is_approved();
    // ---- the info
    let description = s.description.clone().filter(|d| !d.is_empty());
    let author = byline_link(
        format!("viewer-author-{}", s.id),
        profile_path(&s.owner.id),
        vec![
            small_picture(
                s.owner.profile_image_url.as_deref(),
                20.0,
                "person",
                12.0,
                now,
                cx,
            ),
            div()
                .min_w_0()
                .child(crate::app::collapse_spaces(&s.owner.display_name))
                .into_any_element(),
        ],
    );
    let game_icon = small_picture(s.game_icon_url.as_deref(), 18.0, "image", 12.0, now, cx);
    let title = game_title(s);
    let game: AnyElement = match game_path(s) {
        Some(path) => byline_link(
            format!("viewer-game-{}", s.id),
            path,
            vec![game_icon, div().min_w_0().child(title).into_any_element()],
        )
        .into_any_element(),
        None => div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(game_icon)
            .child(title)
            .child(tag(None, t("custom_game_tag")))
            .into_any_element(),
    };
    let visibility = s
        .visibility
        .as_deref()
        .filter(|_| is_owner)
        .and_then(|v| match v {
            "PUBLIC" => Some(("globe", "visibility_public")),
            "FRIENDS" => Some(("people", "visibility_friends")),
            "PRIVATE" => Some(("lock", "visibility_private")),
            _ => None,
        })
        .map(|(glyph, key)| {
            let label = t(key);
            let tip = format!("{}: {label}", t("visibility"));
            tooltip::attach(
                tag(Some(glyph), label)
                    .id("viewer-visibility")
                    .cursor_default(),
                "viewer-visibility",
                tip,
                Place::Top,
            )
        });
    // the owner's inline edit field (keyed by the screenshot and whether it
    // has a description), else the description as a heading
    let owner_field = is_owner.then(|| description_field(v, s, cx));
    let info = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(owner_field)
        .children(description.filter(|_| !is_owner).map(|d| {
            // .screenshot-lightbox__description: 18px, 600, 1.35
            div()
                .text_size(px(theme::BODY_SIZE + 4.0))
                .line_height(gpui::relative(1.35))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(d)
        }))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(theme::BODY))
                .child(author)
                .child(div().opacity(0.6).child("·"))
                .child(game),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .opacity(0.8)
                        .child(crate::app::tr_with(
                            "screenshots.captured_on",
                            &[("date", format_date_time(s.captured_at).into())],
                        )),
                )
                .children(visibility),
        );
    // ---- the actions
    let liking = hub(cx).read(cx).is_liking(&s.id);
    let like_disabled = !approved || liking;
    let like_label = if me.is_none() {
        t("sign_in_to_like")
    } else {
        t(if s.liked_by_me { "unlike" } else { "like" })
    };
    let like = {
        let screenshot = s.clone();
        let el = action(
            format!("viewer-like-{}", s.id),
            false,
            false,
            like_disabled,
            s.liked_by_me,
        )
        .child(action_icon(
            if s.liked_by_me {
                "heart-fill"
            } else {
                "heart-16"
            },
            if s.liked_by_me {
                hex(theme::MUTED)
            } else {
                hex(theme::BODY)
            },
        ))
        .child(s.like_count.to_string());
        let el = if like_disabled {
            el
        } else {
            el.on_click(move |_, _, cx| hub::toggle_like(&screenshot, cx))
        };
        tooltip::attach(el, format!("viewer-like-{}", s.id), like_label, Place::Top)
    };
    let sensitive_hidden =
        hub(cx)
            .read(cx)
            .sensitive_hidden(s, me.as_deref(), super::preferences().show_sensitive);
    let copy_disabled = s.image_url.as_deref().is_none_or(str::is_empty)
        || sensitive_hidden
        || v.actions.copying.contains(&s.id);
    let mut group = div().ml_auto().flex().gap(px(8.));
    {
        let screenshot = s.clone();
        let el = action(
            format!("viewer-copy-{}", s.id),
            true,
            false,
            copy_disabled,
            false,
        )
        .child(action_icon("copy-16", hex(theme::BODY)));
        let el = if copy_disabled {
            el
        } else {
            el.on_click(move |_, _, cx| copy_image(&screenshot, cx))
        };
        group = group.child(tooltip::attach(
            el,
            format!("viewer-copy-{}", s.id),
            t("copy_image"),
            Place::Top,
        ));
    }
    if is_owner {
        // the settings modal (waits while an update is out)
        let updating = v.actions.updating.contains(&s.id);
        let screenshot = s.clone();
        let el = action(
            format!("viewer-manage-{}", s.id),
            true,
            false,
            updating,
            false,
        )
        .child(action_icon("gear", hex(theme::BODY)));
        let el = if updating {
            el
        } else {
            el.on_click(move |_, _, cx| super::manage::open(&screenshot, cx))
        };
        group = group.child(tooltip::attach(
            el,
            format!("viewer-manage-{}", s.id),
            t("manage_screenshot"),
            Place::Top,
        ));
    }
    if is_owner {
        let deleting = v.actions.deleting.contains(&s.id);
        let screenshot = s.clone();
        let el = action(
            format!("viewer-delete-{}", s.id),
            true,
            true,
            deleting,
            false,
        )
        .child(action_icon("trash-16", hex(theme::MUTED)));
        let el = if deleting {
            el
        } else {
            el.on_click(move |_, _, cx| request_delete(&screenshot, cx))
        };
        group = group.child(tooltip::attach(
            el,
            format!("viewer-delete-{}", s.id),
            t("delete_screenshot"),
            Place::Top,
        ));
    }
    if !is_owner && approved {
        let reported = v.actions.reported.contains(&s.id);
        let disabled = reported || v.actions.reporting.contains(&s.id);
        let screenshot = s.clone();
        let el = action(
            format!("viewer-report-{}", s.id),
            true,
            false,
            disabled,
            false,
        )
        .child(action_icon("report", hex(theme::BODY)));
        let el = if disabled {
            el
        } else {
            el.on_click(move |_, _, cx| request_report(&screenshot, cx))
        };
        group = group.child(tooltip::attach(
            el,
            format!("viewer-report-{}", s.id),
            t(if reported {
                "reported"
            } else {
                "report_screenshot"
            }),
            Place::Top,
        ));
    }
    let actions = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(like)
        .child(group);
    let comments = super::comments_enabled() && super::comments::enabled();
    div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .id("viewer-details")
                .when(comments, |d| d.flex_none().max_h(gpui::relative(0.45)))
                .min_h_0()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(info)
                .child(actions),
        )
        .when(comments, |d| {
            d.child(super::comments::render(v, s, window, cx))
        })
        .into_any_element()
}

/// The owner's inline edit field for the description: "Add description" in
/// the dashed box, or the description itself (18px / 600, the outline only
/// while editing). Saving builds the settings update and goes through
/// `manage::update_screenshot`; an unchanged description just closes.
fn description_field(v: &mut Viewer, s: &Screenshot, cx: &mut Context<Viewer>) -> AnyElement {
    let has_description = s.description.as_deref().is_some_and(|d| !d.is_empty());
    let key = format!("{}:{has_description}", s.id);
    let edit = match &v.description_edit {
        Some((k, edit)) if *k == key => edit.clone(),
        _ => {
            let edit = inline_edit::new(
                inline_edit::Options {
                    id: format!("viewer-description-{}", s.id).into(),
                    label: t(if has_description {
                        "edit_description"
                    } else {
                        "add_description"
                    }),
                    placeholder: Some(t("add_description")),
                    max_len: DESCRIPTION_MAX_LENGTH,
                    allow_empty: has_description,
                    multiline: false,
                    sanitize: Some(sanitize_description_input),
                    variant: if has_description {
                        inline_edit::Variant::Description
                    } else {
                        inline_edit::Variant::Plain
                    },
                },
                s.description.clone().unwrap_or_default(),
                cx,
            );
            v.description_edit = Some((key, edit.clone()));
            edit
        }
    };
    let screenshot = s.clone();
    let on_save: inline_edit::SaveFn = Rc::new(move |description, cx| {
        let mut values = logic::read_settings(&screenshot);
        values.description = description;
        let update = logic::settings_update(&screenshot, &values);
        if update.is_empty() {
            return true;
        }
        super::manage::update_screenshot(&screenshot, update, cx)
    });
    let initial = s.description.clone().unwrap_or_default();
    let saving = v.actions.updating.contains(&s.id);
    edit.update(cx, |e, cx| e.sync(&initial, false, saving, on_save, cx));
    edit.into_any_element()
}

// ---- the actions ---------------------------------------------------------------

/// Copy the image: the current image URL, its bytes, the clipboard.
fn copy_image(s: &Screenshot, cx: &mut App) {
    let id = s.id.clone();
    with_actions(
        |a| {
            a.copying.insert(id.clone());
        },
        cx,
    );
    let (owner, sid) = (s.owner.id.clone(), s.id.clone());
    let api = crate::app::api();
    let signed_in = viewer_id().is_some();
    crate::app::loader().run(move |http| {
        // the current image URL, then the bytes
        let bytes = api
            .get(
                &logic::user_screenshot_path(&owner, &sid),
                &[],
                Options {
                    needs_auth: signed_in,
                    timeout: None,
                },
            )
            .ok()
            .and_then(|v| Screenshot::from_value(&v))
            .and_then(|s| s.image_url)
            .filter(|u| u.starts_with("https://"))
            .and_then(|url| {
                let source: hydra_media::images::Source = url.into();
                hydra_media::images::fetch(http, &source)
            })
            .filter(|b| b.len() <= 32 * 1024 * 1024);
        let dib = bytes.as_deref().and_then(crate::clipboard_image::prepare);
        crate::ui_thread::invoke(move |cx| {
            with_actions(
                |a| {
                    a.copying.remove(&sid);
                },
                cx,
            );
            let format = bytes.as_deref().and_then(|b| match image::guess_format(b) {
                Ok(image::ImageFormat::Png) => Some(gpui::ImageFormat::Png),
                Ok(image::ImageFormat::Jpeg) => Some(gpui::ImageFormat::Jpeg),
                Ok(image::ImageFormat::WebP) => Some(gpui::ImageFormat::Webp),
                Ok(image::ImageFormat::Gif) => Some(gpui::ImageFormat::Gif),
                _ => None,
            });
            match (bytes, format) {
                (Some(bytes), Some(format)) => {
                    let image = gpui::Image::from_bytes(format, bytes);
                    if crate::clipboard_image::write(&image, dib, cx) {
                        toast::success(t("image_copied"), cx);
                    } else {
                        toast::error(t("copy_image_failed"), cx);
                    }
                }
                _ => {
                    log::error!(target: "renderer", "Failed to copy the screenshot image");
                    toast::error(t("copy_image_failed"), cx)
                }
            }
        });
    });
}

/// The delete confirmation (its buttons wait while it deletes), then
/// DELETE /profile/screenshots/:id; gone already counts as deleted.
fn request_delete(s: &Screenshot, cx: &mut App) {
    let screenshot = s.clone();
    let confirm = Confirm::new(
        t("delete_screenshot_title"),
        t("delete_screenshot_description"),
        t("delete"),
        t("cancel"),
        true,
        move |_, cx| {
            let id = screenshot.id.clone();
            with_actions(
                |a| {
                    a.deleting.insert(id.clone());
                },
                cx,
            );
            hub::delete_screenshot(id, move |result, cx| {
                let id = screenshot.id.clone();
                with_actions(
                    |a| {
                        a.deleting.remove(&id);
                    },
                    cx,
                );
                modal::finish_confirm(cx);
                let gone = match &result {
                    Ok(()) => true,
                    Err(e) => logic::api_error_code(e) == Some("screenshots/not-found"),
                };
                if !gone {
                    log::error!(target: "renderer", "Failed to delete screenshot: {result:?}");
                    toast::error(t("delete_failed"), cx);
                    return;
                }
                if result.is_ok() {
                    toast::success(t("screenshot_deleted"), cx);
                }
                close_viewer(cx);
            });
        },
    )
    .keep_open();
    modal::confirm(confirm, cx);
}

/// The report modal, then the report.
fn request_report(s: &Screenshot, cx: &mut App) {
    if viewer_id().is_none() {
        crate::services::auth::sign_in(cx);
        return;
    }
    let screenshot = Rc::new(s.clone());
    crate::components::content_report::open(
        crate::components::content_report::Spec {
            title: t("report_screenshot"),
            reason_label: t("report_screenshot_reason_label"),
            reasons: logic::REPORT_REASONS
                .iter()
                .map(|r| (r.to_string(), t(&format!("report_reason_{r}"))))
                .collect(),
            max_description: Some(logic::REPORT_DESCRIPTION_MAX_LENGTH),
        },
        move |reason, description, cx| {
            let s = screenshot.clone();
            let id = s.id.clone();
            with_actions(
                |a| {
                    a.reporting.insert(id.clone());
                },
                cx,
            );
            crate::components::content_report::set_submitting(true, cx);
            let api = crate::app::api();
            let path = logic::report_path(&s.owner.id, &s.id);
            let body = logic::normalize_report(&reason, description.as_deref());
            crate::ui_thread::spawn(
                "screenshot-report",
                move || {
                    api.post(&path, &body, Options::default())
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                },
                move |result, cx| {
                    with_actions(
                        |a| {
                            a.reporting.remove(&id);
                        },
                        cx,
                    );
                    crate::components::content_report::set_submitting(false, cx);
                    let code = result.as_ref().err().and_then(|e| logic::api_error_code(e));
                    match (&result, code) {
                        (Ok(()), _) => {
                            with_actions(
                                |a| {
                                    a.reported.insert(id.clone());
                                },
                                cx,
                            );
                            toast::success(t("screenshot_reported"), cx);
                            crate::components::content_report::close(cx);
                        }
                        (Err(_), Some("screenshots/already-reported")) => {
                            with_actions(
                                |a| {
                                    a.reported.insert(id.clone());
                                },
                                cx,
                            );
                            toast::success(t("screenshot_already_reported"), cx);
                            crate::components::content_report::close(cx);
                        }
                        (Err(_), Some("screenshots/report-rate-limited")) => {
                            toast::error(t("report_rate_limited"), cx);
                        }
                        (Err(error), code) => {
                            log::error!(target: "renderer", "Failed to report screenshot: {error}");
                            match code {
                                Some("screenshots/not-found") => {
                                    super::viewer::mark_failure(&id, "unavailable", cx);
                                    hub::remove_everywhere(&id, cx);
                                    toast::error(t("screenshot_unavailable"), cx);
                                    crate::components::content_report::close(cx);
                                }
                                Some("screenshots/private") => {
                                    super::viewer::mark_failure(&id, "private", cx);
                                    toast::error(t("screenshot_private"), cx);
                                }
                                _ => toast::error(t("report_failed"), cx),
                            }
                        }
                    }
                },
            );
        },
        |_| {},
        cx,
    );
}
