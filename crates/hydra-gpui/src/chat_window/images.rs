//! Images in messages: the grid (one keeps its shape, two to four fill a
//! fixed width), spoilers blurred until revealed, the upload bar and the
//! checking pulse, the blocked and failed overlays, removed images; the
//! status line under a message; the lightbox.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, div, img,
    millis, prelude::*, px, svg,
};
use hydra_core::chat::{self, ChatMessage, ChatMessageStatus};
use hydra_media::images::{self as media, Op};

use super::ChatWindow;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

const POP: u32 = 0x1c1c1c;

/// The open lightbox: the message's key and the attachment's id.
pub(super) struct Lightbox {
    key: String,
    id: String,
    opened: Instant,
}

/// The pulse of "checking" (0.35 to 1 each second).
fn pulse() -> f32 {
    let t = (app::now_ms() % 1000) as f32 / 1000.0;
    0.35 + 0.65 * (0.5 - 0.5 * (t * std::f32::consts::TAU).cos())
}

/// Corners: images take the bubble's outer corners; a caption under them
/// keeps the bottom ones tight.
pub(super) fn corners(
    mine: bool,
    first: bool,
    last: bool,
    captioned: bool,
    below_images: bool,
) -> (f32, f32, f32, f32) {
    let r = |round: bool| if round { 12.0 } else { 4.0 };
    if mine {
        (
            12.0,
            r(first && !below_images),
            r(!captioned),
            r(last && !captioned),
        )
    } else {
        (
            r(first && !below_images),
            12.0,
            r(last && !captioned),
            r(!captioned),
        )
    }
}

/// `e` with `radii` on its corners.
fn with_corners<E: Styled>(e: E, radii: gpui::Corners<gpui::Pixels>) -> E {
    e.rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_br(radii.bottom_right)
        .rounded_bl(radii.bottom_left)
}

/// The upload bar's layer: as wide as the frame's inside and taller than its
/// bottom corners, so a 3px clip of it keeps the frame's rounding.
fn bar_layer(
    width: f32,
    radii: gpui::Corners<gpui::Pixels>,
    fill: impl Into<gpui::Fill>,
) -> gpui::Div {
    div()
        .absolute()
        .left_0()
        .bottom_0()
        .w(px(width))
        .h(px(24.))
        .rounded_bl(radii.bottom_left)
        .rounded_br(radii.bottom_right)
        .bg(fill)
}

impl ChatWindow {
    /// A picture by its source (http, a local path, or the sender's own
    /// "memory:" copy), processed once by `op` and cached under `key`.
    pub(super) fn op_picture(
        &mut self,
        key: String,
        src: &str,
        op: Op,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        let done = move |image: Arc<RenderImage>, cx: &mut gpui::App| {
            let _ = weak.update(cx, |w, cx| {
                w.images.insert(key, Some(image));
                cx.notify();
            });
        };
        let to_render = |pixels: media::Pixels| {
            Arc::new(RenderImage::new(vec![::image::Frame::new(
                pixels.into_bgra(),
            )]))
        };
        if let Some(id) = src.strip_prefix("memory:") {
            let Some(bytes) = self.draft_bytes.get(id).cloned() else {
                return None;
            };
            std::thread::spawn(move || {
                if let Some(pixels) = media::decode_bytes(&bytes, op) {
                    let image = to_render(pixels);
                    crate::ui_thread::invoke(move |cx| done(image, cx));
                }
            });
            return None;
        }
        let source: media::Source = if src.starts_with("http") {
            src.to_string().into()
        } else {
            std::path::PathBuf::from(src).into()
        };
        app::loader().run(move |http| {
            let Some(decoded) =
                media::fetch(http, &source).and_then(|bytes| media::open_bytes(&bytes))
            else {
                log::warn!(target: "renderer", "chat image: failed to load");
                return;
            };
            let image = to_render(media::to_pixels(decoded, op));
            crate::ui_thread::invoke(move |cx| done(image, cx));
        });
        None
    }

    /// The images' block (None without attachments).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_images(
        &mut self,
        m: &ChatMessage,
        key: &str,
        mine: bool,
        first: bool,
        last: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let attachments = m.attachments.clone().unwrap_or_default();
        if attachments.is_empty() {
            return None;
        }
        let scale = app::scale();
        let captioned = !m.is_hidden && (!m.text.is_empty() || m.reply_to.is_some());
        let (tl, tr_, bl, br) = corners(mine, first, last, captioned, false);
        let sizes: Vec<(Option<u32>, Option<u32>)> =
            attachments.iter().map(|a| (a.width, a.height)).collect();
        let layout = chat::get_chat_image_layout(&sizes);
        let busy = matches!(
            m.status,
            ChatMessageStatus::Pending | ChatMessageStatus::Checking
        );
        let rings = self.bubble_rings(key, m.seq, window);
        let frame = div()
            .relative()
            .w(px(layout.width as f32))
            .rounded_tl(px(tl))
            .rounded_tr(px(tr_))
            .rounded_bl(px(bl))
            .rounded_br(px(br))
            .shadow(rings)
            .border_1()
            .overflow_hidden();
        if m.is_hidden {
            // removed by moderation: the frame keeps its room
            let height = layout
                .cells
                .first()
                .map_or(0, |c| c.height)
                .max(chat::REMOVED_IMAGES_MIN_HEIGHT) as f32;
            let count = attachments.len();
            return Some(
                frame
                    .h(px(height))
                    .border_color(white(0.2))
                    .px(px(8.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("eye-closed"))
                            .size(px(16.))
                            .text_color(hex(theme::SUBTLE)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(app::i18n().t_count(
                                "chat_window.image_removed",
                                count as f64,
                                &[("count", count.to_string().into())],
                            )),
                    )
                    .child(
                        div()
                            .text_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(tr("chat_window.image_removed_description")),
                    )
                    .into_any_element(),
            );
        }
        // the cells' places: wide ones (and a single image) take the row
        let inner = layout.width as f32 - 2.0;
        let column = if layout.columns == 2 {
            (inner - 2.0) / 2.0
        } else {
            inner
        };
        let (mut y, mut x_slot, mut row_height) = (0.0f32, 0, 0.0f32);
        let mut places: Vec<(f32, f32, f32, f32)> = Vec::new();
        for i in 0..attachments.len() {
            let cell = layout.cells.get(i).cloned().unwrap_or(chat::ChatImageCell {
                height: 120,
                is_wide: false,
            });
            let wide = cell.is_wide || layout.columns == 1;
            let (x, width) = if wide {
                if x_slot != 0 {
                    y += row_height + 2.0;
                    x_slot = 0;
                }
                (0.0, inner)
            } else {
                (x_slot as f32 * (column + 2.0), column)
            };
            let h = cell.height as f32;
            places.push((x, y, width, h));
            row_height = row_height.max(h);
            if wide {
                y += h + 2.0;
                row_height = 0.0;
            } else {
                x_slot += 1;
                if x_slot == 2 {
                    x_slot = 0;
                    y += row_height + 2.0;
                    row_height = 0.0;
                }
            }
        }
        if x_slot != 0 {
            y += row_height + 2.0;
        }
        let height = (y - 2.0).max(0.0) + 2.0;
        // a div clips square: the cells and overlays round the frame's
        // corners themselves, inside its 1px border
        let inside = |r: f32| px((r - 1.0).max(0.0));
        let frame_radii = gpui::Corners {
            top_left: inside(tl),
            top_right: inside(tr_),
            bottom_right: inside(br),
            bottom_left: inside(bl),
        };
        let content = height - 2.0;
        let at = |a: f32, b: f32| (a - b).abs() < 0.5;
        let mut cells: Vec<AnyElement> = Vec::new();
        for (attachment, &(x, y, width, h)) in attachments.iter().zip(&places) {
            let (left, top) = (at(x, 0.0), at(y, 0.0));
            let (right, bottom) = (at(x + width, inner), at(y + h, content));
            let keep = |on: bool, r: gpui::Pixels| if on { r } else { px(0.) };
            let radii = gpui::Corners {
                top_left: keep(left && top, frame_radii.top_left),
                top_right: keep(right && top, frame_radii.top_right),
                bottom_right: keep(right && bottom, frame_radii.bottom_right),
                bottom_left: keep(left && bottom, frame_radii.bottom_left),
            };
            let src = attachment.local_url.clone().or(attachment.url.clone());
            let covered = attachment.spoiler
                && m.status != ChatMessageStatus::Blocked
                && !self.revealed.contains(&attachment.id);
            let blurred_needed = covered || m.status == ChatMessageStatus::Blocked;
            let (pw, ph) = ((width * scale).ceil() as u32, (h * scale).ceil() as u32);
            let picture = src.as_ref().and_then(|src| {
                if blurred_needed {
                    let op = Op::CoverBlur {
                        width: pw,
                        height: ph,
                        sigma: 24.0 * scale,
                        pad: 0,
                        darken: if covered { 0.55 } else { 0.6 },
                        background: Some([0x1c, 0x1c, 0x1c]),
                    };
                    self.op_picture(format!("blur{pw}x{ph}|{src}"), src, op, cx)
                } else {
                    self.op_picture(
                        format!("cell{pw}x{ph}|{src}"),
                        src,
                        Op::Cover {
                            width: pw,
                            height: ph,
                        },
                        cx,
                    )
                }
            });
            let sent = m.status == ChatMessageStatus::Sent;
            let openable = sent && src.is_some();
            let (msg_key, id) = (key.to_string(), attachment.id.clone());
            cells.push(
                with_corners(
                    div().id(SharedString::from(format!("img-{}-{}", key, attachment.id))),
                    radii,
                )
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(width))
                .h(px(h))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .group(SharedString::from(format!("img-{}", attachment.id)))
                .children(picture.map(|p| {
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(if busy || m.status == ChatMessageStatus::Failed {
                            0.55
                        } else {
                            1.0
                        })
                        .transitions(|t| t.opacity(millis(300).with_easing(ease)))
                        .child(crate::components::cover::cover_corners(p, radii))
                }))
                .when(sent && !covered, |d| {
                    d.child(
                        with_corners(div(), radii).absolute().inset_0().group_hover(
                            SharedString::from(format!("img-{}", attachment.id)),
                            |s| s.bg(white(0.05)),
                        ),
                    )
                })
                .when(covered, |d| {
                    d.child(
                        div()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(4.))
                            .bg(theme::rgba8(18, 18, 18, 0.8))
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("chat_window.spoiler").to_uppercase()),
                    )
                })
                .when(openable, |d| {
                    // a button: keyboard focus draws a 2px muted
                    // outline 2px inside
                    d.map(|d| crate::components::focus::keyboard_button_muted(d, -2.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |w, _, window, cx| {
                            if covered {
                                w.revealed.insert(id.clone());
                            } else {
                                // the lightbox opens, then its close
                                // button takes the focus
                                let close = w.lightbox_close.clone();
                                w.lightbox_opener.take(&close, window, cx);
                                window.focus(&close, cx);
                                w.lightbox = Some(Lightbox {
                                    key: msg_key.clone(),
                                    id: id.clone(),
                                    opened: Instant::now(),
                                });
                            }
                            cx.notify();
                        }))
                })
                .into_any_element(),
            );
        }
        let progress = if m.status == ChatMessageStatus::Checking {
            1.0
        } else {
            m.upload_progress.unwrap_or(0.0) as f32
        };
        let retry_key = key.to_string();
        Some(
            frame
                .h(px(height))
                .bg(hex(POP))
                .border_color(theme::border())
                // (absolute children start inside the border)
                .child(div().absolute().inset_0().children(cells))
                // the upload bar (a pulse while the server checks them)
                .when(busy, |d| {
                    if m.status == ChatMessageStatus::Checking {
                        window.request_animation_frame();
                    }
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(3.))
                            .overflow_hidden()
                            .child(bar_layer(inner, frame_radii, theme::rgba8(18, 18, 18, 0.6)))
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top_0()
                                    .bottom_0()
                                    .w(gpui::relative(progress.clamp(0.0, 1.0)))
                                    .overflow_hidden()
                                    .opacity(if m.status == ChatMessageStatus::Checking {
                                        pulse()
                                    } else {
                                        1.0
                                    })
                                    .child(bar_layer(inner, frame_radii, hex(theme::MUTED))),
                            ),
                    )
                })
                .when(m.status == ChatMessageStatus::Blocked, |d| {
                    d.child(
                        with_corners(div(), frame_radii)
                            .absolute()
                            .inset_0()
                            .bg(theme::rgba8(18, 18, 18, 0.55))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon("eye-closed-20"))
                                    .size(px(20.))
                                    .text_color(hex(theme::MUTED)),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::HINT_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(tr("chat_window.image_not_sent")),
                            ),
                    )
                })
                .when(m.status == ChatMessageStatus::Failed, |d| {
                    d.child(
                        with_corners(div(), frame_radii)
                            .absolute()
                            .inset_0()
                            .bg(theme::rgba8(18, 18, 18, 0.45))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .id(SharedString::from(format!("img-retry-{key}")))
                                    // a button: the ring, the hover's border
                                    .tab_index(0)
                                    .focus_visible(|s| {
                                        crate::components::focus::focus_ring(s)
                                            .border_color(white(0.4))
                                    })
                                    .h(px(32.))
                                    .px(px(13.))
                                    .rounded(px(6.))
                                    .bg(theme::rgba8(18, 18, 18, 0.85))
                                    .border_1()
                                    .border_color(white(0.16))
                                    .hover(|s| s.border_color(white(0.4)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .on_click(
                                        cx.listener(move |w, _, _, cx| w.retry(&retry_key, cx)),
                                    )
                                    .child(
                                        svg()
                                            .path(icon("sync"))
                                            .size(px(14.))
                                            .text_color(hex(theme::MUTED)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::HINT_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(tr("chat_window.retry")),
                                    ),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// Under the body: "Not sent · Retry" for text, or the images' status
    /// with Retry / Remove.
    pub(super) fn status_line(
        &mut self,
        m: &ChatMessage,
        key: &str,
        mine: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let count = m.attachment_count();
        let has_images = count > 0;
        let failed = m.status == ChatMessageStatus::Failed;
        let status_text = if has_images {
            let n = [("count", count.to_string().into())];
            match m.status {
                ChatMessageStatus::Pending => crate::app::tr_with(
                    "chat_window.sending_progress",
                    &[(
                        "percent",
                        ((m.upload_progress.unwrap_or(0.0) * 100.0).round() as i64)
                            .to_string()
                            .into(),
                    )],
                )
                .to_string(),
                ChatMessageStatus::Checking => {
                    app::i18n().t_count("chat_window.checking_images", count as f64, &n)
                }
                ChatMessageStatus::Blocked => {
                    app::i18n().t_count("chat_window.images_blocked", count as f64, &n)
                }
                ChatMessageStatus::Failed => {
                    if m.failure == Some(chat::ChatFailure::DailyLimit) {
                        tr("chat_window.images_daily_limit").to_string()
                    } else {
                        tr("chat_window.images_failed").to_string()
                    }
                }
                ChatMessageStatus::Sent => String::new(),
            }
        } else {
            String::new()
        };
        if status_text.is_empty() && !(failed && !has_images) {
            return None;
        }
        let action = |id: String, label: SharedString| {
            div()
                .id(SharedString::from(id))
                // a button: white on keyboard focus
                .tab_index(0)
                .focus_visible(|s| {
                    crate::components::focus::focus_ring(s).text_color(gpui::white())
                })
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .underline()
                .hover(|s| s.text_color(gpui::white()))
                .cursor_pointer()
                .child(label)
        };
        let (retry_key, remove_key) = (key.to_string(), key.to_string());
        // the failed text's retry (no actions then: the row's react handle
        // is free); its keyboard focus underlines the label
        let retry_focus = self.row_focus_for(key, cx).react.clone();
        let retry_visible = failed
            && !has_images
            && retry_focus.is_focused(window)
            && window.last_input_was_keyboard();
        let checking = m.status == ChatMessageStatus::Checking;
        if checking {
            window.request_animation_frame();
        }
        Some(
            div()
                .mt(px(4.))
                .h(px(17.))
                .flex()
                .items_center()
                .gap(px(8.))
                .when(mine, |d| d.justify_end())
                .text_size(px(theme::SMALL_SIZE))
                .when(failed && !has_images, |d| {
                    d.child(
                        div()
                            .id(SharedString::from(format!("retry-{key}")))
                            // a button: the ring (its keyboard focus
                            // underline below)
                            .track_focus(&retry_focus)
                            .focus_visible(crate::components::focus::focus_ring)
                            .group(SharedString::from(format!("retry-{key}")))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(hex(theme::ERROR))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(move |w, _, _, cx| w.retry(&retry_key.clone(), cx)),
                            )
                            .child(
                                svg()
                                    .path(icon("alert-12"))
                                    .size(px(12.))
                                    .text_color(hex(theme::ERROR)),
                            )
                            .child(
                                div()
                                    .when(retry_visible, |d| d.underline())
                                    .group_hover(SharedString::from(format!("retry-{key}")), |s| {
                                        s.underline()
                                    })
                                    .child(format!(
                                        "{} · {}",
                                        tr("chat_window.send_failed"),
                                        tr("chat_window.retry")
                                    )),
                            ),
                    )
                })
                .when(!status_text.is_empty(), |d| {
                    d.child(
                        div()
                            .text_color(hex(theme::SUBTLE))
                            .opacity(if checking { pulse() } else { 1.0 })
                            .child(status_text.clone()),
                    )
                })
                .when(failed && has_images, |d| {
                    let retry_key = key.to_string();
                    d.child(
                        action(format!("img-status-retry-{key}"), tr("chat_window.retry"))
                            .on_click(cx.listener(move |w, _, _, cx| w.retry(&retry_key, cx))),
                    )
                })
                .when(
                    (failed || m.status == ChatMessageStatus::Blocked) && has_images,
                    |d| {
                        d.child(
                            action(format!("img-status-remove-{key}"), tr("chat_window.remove"))
                                .on_click(
                                    cx.listener(move |w, _, _, cx| {
                                        w.remove_unsent(&remove_key, cx)
                                    }),
                                ),
                        )
                    },
                )
                .into_any_element(),
        )
    }

    /// A modal dialog: Tab stays on its one button.
    fn lightbox_keys(
        el: gpui::Stateful<gpui::Div>,
        close: gpui::FocusHandle,
    ) -> gpui::Stateful<gpui::Div> {
        let back = close.clone();
        el.on_action(move |_: &crate::components::focus::FocusNext, window, cx| {
            window.focus(&close, cx)
        })
        .on_action(
            move |_: &crate::components::focus::FocusPrevious, window, cx| window.focus(&back, cx),
        )
    }

    pub(super) fn close_lightbox(&mut self, cx: &mut Context<Self>) -> bool {
        if self.lightbox.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    /// The lightbox: the image contained (never past its size), its sender
    /// and time above; a click anywhere closes it (fades in over 160ms).
    pub(super) fn render_lightbox(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.lightbox.is_none() {
            let close = self.lightbox_close.clone();
            self.lightbox_opener.give_back(&[&close], window, cx);
            return None;
        }
        let lb = self.lightbox.as_ref()?;
        let opened = lb.opened;
        let c = self.active_conversation()?.clone();
        let m = c
            .messages
            .iter()
            .find(|m| super::composer::item_key(m) == lb.key)?;
        if m.is_hidden {
            return None;
        }
        let a = m.attachments.as_ref()?.iter().find(|a| a.id == lb.id)?;
        let url = a.url.clone().or(a.local_url.clone())?;
        let who = if m.from_me {
            tr("chat_window.you").to_string()
        } else {
            crate::app::collapse_spaces(&c.friend.display_name)
        };
        let when = chat::time::parse_ms(&m.created_at)
            .map(super::view::time_label)
            .unwrap_or_default();
        let caption = format!("{who} · {when}");
        let size = window.viewport_size();
        let (ww, wh) = (f32::from(size.width), f32::from(size.height));
        let device = (ww.max(400.0) * app::scale().max(1.0)) as u32;
        let picture = self.op_picture(
            format!("full{device}|{url}"),
            &url,
            Op::MaxWidth(device),
            cx,
        );
        let t = (opened.elapsed().as_secs_f32() / 0.16).min(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let (stage_w, stage_h) = (ww - 48.0, wh - 96.0);
        let image = picture.map(|p| {
            let s = p.size(0);
            let scale = app::scale().max(1.0);
            let (nw, nh) = (s.width.0 as f32 / scale, s.height.0 as f32 / scale);
            let ratio = nw / nh.max(1.0);
            let fit_w = stage_w.min(stage_h * ratio).min(nw);
            div()
                .w(px(fit_w))
                .h(px(fit_w / ratio))
                .rounded(px(4.))
                .overflow_hidden()
                .child(
                    img(p)
                        .size_full()
                        .rounded(px(4.))
                        .object_fit(gpui::ObjectFit::Contain),
                )
        });
        Some(
            div()
                .id("chat-lightbox")
                .absolute()
                .inset_0()
                .map(crate::overlay::block_presses)
                .opacity(theme::ease(t))
                .bg(theme::rgba8(8, 8, 8, 0.94))
                .cursor_pointer()
                .on_click(cx.listener(|w, _, _, cx| {
                    w.close_lightbox(cx);
                }))
                .map(|d| Self::lightbox_keys(d, self.lightbox_close.clone()))
                .child(
                    div()
                        .h(px(48.))
                        .pl(px(16.))
                        .pr(px(8.))
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(caption),
                        )
                        .child(
                            div()
                                .id("chat-lightbox-close")
                                // the close button: the ring, white .08 on
                                // keyboard focus
                                .track_focus(&self.lightbox_close)
                                .focus_visible(|s| {
                                    crate::components::focus::focus_ring(s).bg(white(0.08))
                                })
                                .on_click(cx.listener(|w, _, _, cx| {
                                    cx.stop_propagation();
                                    w.close_lightbox(cx);
                                }))
                                .size(px(40.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(white(0.08)))
                                .child(
                                    svg()
                                        .path(icon("x"))
                                        .size(px(16.))
                                        .text_color(hex(theme::MUTED)),
                                ),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(24.))
                        .top(px(48.))
                        .w(px(stage_w))
                        .h(px(stage_h))
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(image),
                )
                .into_any_element(),
        )
    }
}
