//! What the profile's Screenshots section and the game page's My
//! Screenshots share: the screenshot card (the frame, the progressive
//! picture, the spoiler / sensitive blur and its label, the owner badges,
//! the like and comment chips, the game line below), the screenshot row
//! (the row of cards and its edge fade), the revealed spoilers and the
//! sensitive gate's check.
//!
//! The like chip's count rolls when it changes and enters when the card
//! mounts; A opens the lightbox through the caller's handler. The row is
//! its own horizontal scroller (the focus auto-scroll in `item` mode),
//! loads more near its end (the focus within four cards of it, or the
//! sentinel within 640px of the right edge) and shows the retry tile after
//! a failed page.
//!
//! Where the caller makes the cards likeable (the profile's row, the View
//! all modal) the like chip is a button: the hover look and its 0.2s
//! transitions, the hover and press scale, disabled for an unapproved
//! screenshot, and X as the card's secondary action. Its press runs the
//! card's `on_like` ([`like`]: a write that reaches the owner, never
//! pressed in a test).

pub mod comments;
pub mod lightbox;
pub mod manage_modal;
pub mod report_modal;
pub mod sensitive_modal;

/// A screenshot write applied to every Big Picture copy of it (the
/// lightbox, the profile's row, My Screenshots, the View all modal): the
/// main app's `hub::apply_everywhere` calls it, so the like's optimistic
/// patch, its in-flight guard and its rollback are the main app's.
pub fn apply_edit(id: &str, edit: &hydra_core::screenshots::feed::Edit, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    lightbox::apply_edit(id, edit);
    // deferred: a press handler may run inside the root's own update
    let (id, edit) = (id.to_string(), edit.clone());
    cx.defer(move |cx| {
        root.update(cx, |root, cx| {
            root.pages.profile.apply_screenshot_edit(&id, &edit);
            root.pages.game.apply_screenshot_edit(&id, &edit);
            cx.notify();
        });
    });
}

/// A screenshot deleted (through the main app's `remove_everywhere`): the
/// profile's row, My Screenshots and the View all modal drop it. The
/// lightbox keeps it until it closes after the delete confirmation's exit.
pub fn remove(id: &str, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let id = id.to_string();
    cx.defer(move |cx| {
        root.update(cx, |root, cx| {
            root.pages.profile.remove_screenshot(&id);
            root.pages.game.remove_screenshot(&id);
            cx.notify();
        });
    });
}

/// The toasts of the lightbox's writes (the settings icon as fallback).
pub fn settings_toast() -> hydra_bp_data::toast::ToastOptions<nav::Handler> {
    let mut options: hydra_bp_data::toast::ToastOptions<nav::Handler> = Default::default();
    options.fallback_visual = Some(hydra_bp_data::toast::FallbackVisual::Settings);
    options
}

/// The error toast's text for an API error code.
pub fn error_message(code: Option<&str>) -> String {
    let key = match code {
        Some("screenshots/private") => "big_picture.screenshots_error_private",
        Some("screenshots/not-found") => "big_picture.screenshots_error_unavailable",
        Some("screenshots/comments-disabled") => "big_picture.screenshots_error_comments_disabled",
        Some("screenshots/comment-not-allowed") => {
            "big_picture.screenshots_error_comment_not_allowed"
        }
        Some("screenshots/comment-rate-limited") => {
            "big_picture.screenshots_error_comment_rate_limited"
        }
        Some("screenshots/comment-not-found") => "big_picture.screenshots_error_comment_not_found",
        Some("screenshots/already-reported") => "big_picture.screenshots_error_already_reported",
        Some("screenshots/report-rate-limited") => {
            "big_picture.screenshots_error_report_rate_limited"
        }
        Some("screenshots/cannot-report-own") => "big_picture.screenshots_error_cannot_report_own",
        Some("screenshots/comment-rate-limit-unavailable") => {
            "screenshots.comments_temporarily_unavailable"
        }
        Some("screenshots/text-change-rate-limit-unavailable") => {
            "screenshots.text_changes_temporarily_unavailable"
        }
        Some("screenshots/moderation-in-progress") => "screenshots.moderation_in_progress",
        _ => "big_picture.screenshots_error_generic",
    };
    crate::big_picture::components::exact(&crate::app::tr(key)).to_string()
}

use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Instant;

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, Styled, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::screenshots::feed::Screenshot;

use crate::app::tr;
use crate::big_picture::components::{css_shadow, icon, outline};
use crate::big_picture::motion::{Spring, Tween};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::pages::library::art::{self, Canvas, Made};
use crate::big_picture::theme;
use crate::theme::{black, white};

thread_local! {
    /// The spoilers revealed (the cards and the lightbox share them).
    static REVEALED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// The sensitive screenshots revealed.
    static SENSITIVE_REVEALED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Reveals a sensitive screenshot.
pub fn reveal_sensitive(id: &str) {
    SENSITIVE_REVEALED.with(|r| r.borrow_mut().insert(id.to_string()));
}

/// Reveals a spoiler.
pub fn reveal_spoiler(id: &str) {
    REVEALED.with(|r| r.borrow_mut().insert(id.to_string()));
}

/// A spoiler not revealed yet: blurred.
pub fn spoiler_blurred(s: &Screenshot) -> bool {
    s.is_spoiler && !REVEALED.with(|r| r.borrow().contains(&s.id))
}

/// Whether a sensitive screenshot stays hidden for the signed-in viewer
/// and the `showSensitiveScreenshots` preference.
pub fn sensitive_hidden(s: &Screenshot) -> bool {
    if s.is_sensitive != Some(true) {
        return false;
    }
    let viewer = crate::app::user_details()
        .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
    let show = crate::app::preferences()
        .get("showSensitiveScreenshots")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    !show
        && viewer.as_deref() != Some(s.owner.id.as_str())
        && !SENSITIVE_REVEALED.with(|r| r.borrow().contains(&s.id))
}

/// Why a screenshot is blurred: "sensitive" wins over "spoiler".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlurReason {
    Sensitive,
    Spoiler,
}

pub fn blur_reason(s: &Screenshot) -> Option<BlurReason> {
    if sensitive_hidden(s) {
        Some(BlurReason::Sensitive)
    } else if spoiler_blurred(s) {
        Some(BlurReason::Spoiler)
    } else {
        None
    }
}

/// The screenshot's game title, or the custom / unknown game label.
pub fn game_title(s: &Screenshot) -> String {
    match s.game_title.as_deref().filter(|t| !t.is_empty()) {
        Some(title) => title.to_string(),
        None if s.is_custom_game => tr("big_picture.screenshots_custom_game").to_string(),
        None => tr("big_picture.screenshots_unknown_game").to_string(),
    }
}

/// A card's width: 26% of the window, from 280px to 380px.
pub fn card_width(window: &Window) -> f32 {
    (f32::from(window.viewport_size().width) * 0.26).clamp(280., 380.)
}

/// The frame's height: 16:9.
pub fn frame_height(width: f32) -> f32 {
    width * 9. / 16.
}

/// A length in layout units: 1/64px, floored.
pub fn layout_unit(v: f32) -> f32 {
    (v * 64.).floor() / 64.
}

/// The aspect ratio that gives a box `width` wide (rounded to a whole
/// pixel before layout here) its fractional `height`: a height from a
/// ratio keeps its fraction, a set one doesn't.
pub fn exact_ratio(width: f32, height: f32) -> f32 {
    (width + 0.5).floor() / layout_unit(height)
}

/// The picture shown: the thumbnail, else the full image.
thread_local! {
    /// The failed picture URLs a refresh was asked for (once each: a fresh
    /// URL is a new picture).
    static REFRESH_ASKED: RefCell<HashSet<String>> = RefCell::default();
}

fn image_url(s: &Screenshot) -> Option<String> {
    s.thumbnail_url
        .clone()
        .filter(|u| !u.is_empty())
        .or_else(|| s.image_url.clone().filter(|u| !u.is_empty()))
}

/// The picture covering the frame (`w` x `h` logical px).
fn cover_picture(url: &str, w: f32, h: f32, scale: f32) -> art::Art {
    let (dw, dh) = ((w * scale).round() as u32, (h * scale).round() as u32);
    // cover-fitted into the snapped rects (`blink_fit_rects`)
    let snap = art::Snap::img_dest(0., 0., w, h, scale);
    art::picture(
        &format!("bp-screenshot:{dw}x{dh}:{url}"),
        url,
        move |image| Made::from(art::cover_fill_box(&image, dw, dh, snap)),
    )
}

/// The spoiler look: a 36px blur, brightness 0.55 and a 1.12 scale on the
/// picture's box (the progressive image: the thumbhash placeholder, a 12px
/// blur and a 1.15 scale, under the picture), clipped by the frame.
/// Painted on the CPU: the picture covers the scaled box, the placeholder
/// reaches past it, both are blurred as one layer, then darkened and
/// cropped to the frame.
fn spoiler_picture(
    url: &str,
    hash: Option<&str>,
    w: f32,
    h: f32,
    grow: f32,
    scale: f32,
) -> art::Art {
    let (fw, fh) = ((w * scale).round() as usize, (h * scale).round() as usize);
    let hash = hash.unwrap_or_default().to_string();
    art::picture(
        &format!("bp-screenshot-spoiler:{fw}x{fh}:{grow}:{url}"),
        url,
        move |image| {
            let (bw, bh) = (w * scale * grow, h * scale * grow);
            let sigma = 36. * grow * scale;
            let pad = (sigma * 3.).ceil() + bw.max(bh) * 0.08;
            let (cw, ch) = (
                (bw + 2. * pad).ceil() as usize,
                (bh + 2. * pad).ceil() as usize,
            );
            let mut canvas = Canvas::new(cw, ch);
            // the placeholder: cover-fitted to the box, scaled 1.15, a 12px blur
            if let Some(placeholder) = thumbhash_rgba(&hash) {
                let mut layer = Canvas::new(cw, ch);
                let (pw, ph) = (bw * 1.15, bh * 1.15);
                let src = cover_source(placeholder.width(), placeholder.height(), pw, ph);
                layer.draw_scaled(
                    &placeholder,
                    src,
                    [pad - (pw - bw) / 2., pad - (ph - bh) / 2., pw, ph],
                );
                layer.blur(12. * 1.15 * grow * scale);
                canvas.draw_over(&layer, 1.);
            }
            // the picture over it
            let source = image.to_rgba8();
            let mut layer = Canvas::new(cw, ch);
            let src = cover_source(source.width(), source.height(), bw, bh);
            layer.draw_scaled(&source, src, [pad, pad, bw, bh]);
            canvas.draw_over(&layer, 1.);
            canvas.blur(sigma);
            // brightness 0.55 on premultiplied color
            for p in &mut canvas.px {
                for c in p.iter_mut().take(3) {
                    *c *= 0.55;
                }
            }
            // the frame's box inside the canvas
            let x = (pad + (bw - w * scale) / 2.).round() as usize;
            let y = (pad + (bh - h * scale) / 2.).round() as usize;
            Made::from(canvas.crop(x, y, fw.min(cw - x), fh.min(ch - y)).to_image())
        },
    )
}

/// The progressive picture of a screenshot in a `w` x `h` frame, with its
/// 0.15s ease-out fade-in, or the spoiler / sensitive blur (a 36px blur,
/// brightness 0.55, the picture's box scaled by `grow`: 1.12 on the cards,
/// 1 on the game page's thumbnails). The bool: nothing to show (no
/// picture, or it failed), the caller's placeholder goes there. `radius`:
/// the frame's corner radius; a GPUI content mask is square, so the
/// picture is rounded itself (it fills the frame).
pub fn picture(
    s: &Screenshot,
    w: f32,
    h: f32,
    grow: f32,
    radius: f32,
    window: &mut Window,
) -> (Option<AnyElement>, bool) {
    let scale = window.scale_factor();
    let url = image_url(s);
    let art = url.as_deref().map(|url| match blur_reason(s) {
        Some(_) => spoiler_picture(url, s.thumb_hash.as_deref(), w, h, grow, scale),
        None => cover_picture(url, w, h, scale),
    });
    let ready = art.as_ref().and_then(art::Art::image);
    let failed = art.as_ref().is_none_or(art::Art::is_failed);
    // a picture that fails (an expired signed URL) asks for the
    // screenshot again through the main app's refresher (its cooldown
    // keeps it to one try), whose patch reaches this copy
    if art.as_ref().is_some_and(art::Art::is_failed)
        && let Some(url) = url.clone()
        && REFRESH_ASKED.with(|asked| asked.borrow_mut().insert(url))
    {
        let shot = s.clone();
        window.on_next_frame(move |_, cx| crate::screenshot_ui::refresh_image(&shot, cx));
    }
    let fade = crate::big_picture::components::fx::level(
        &format!("bp-screenshot-picture:{}:{w}", s.id),
        ready.is_some(),
        150.,
        crate::big_picture::motion::ease_out,
        window,
    );
    let el = ready.map(|image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
            .rounded(px(radius))
            .when(fade < 1., |d| d.opacity(fade))
            .into_any_element()
    });
    (el, failed)
}

/// The source rectangle a cover fit draws into a `w` x `h` box.
fn cover_source(iw: u32, ih: u32, w: f32, h: f32) -> [f32; 4] {
    let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
    let s = (w / iw).max(h / ih);
    let (sw, sh) = (w / s, h / s);
    [(iw - sw) / 2., (ih - sh) / 2., sw, sh]
}

/// The thumbhash placeholder's picture.
fn thumbhash_rgba(hash: &str) -> Option<image::RgbaImage> {
    use base64::Engine;
    if hash.is_empty() {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(hash)
        .or_else(|_| {
            base64::engine::general_purpose::STANDARD_NO_PAD.decode(hash.trim_end_matches('='))
        })
        .ok()?;
    let (w, h, rgba) = thumbhash::thumb_hash_to_rgba(&bytes).ok()?;
    image::RgbaImage::from_raw(w as u32, h as u32, rgba)
}

/// A 32px glass chip: the badges and the stats.
fn chip(id: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(theme::spacing(0.5)))
        .min_w(px(32.))
        .h(px(32.))
        .px(px(theme::SPACING_UNIT))
        .border_1()
        .border_color(white(0.15))
        .rounded(px(6.))
        .bg(black(0.4))
        .backdrop_blur(px(8.))
        .text_color(white(0.9))
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .whitespace_nowrap()
        .shadow(vec![css_shadow(0., 2., 4., black(0.2))])
}

/// Where a card's meta goes.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MetaPlacement {
    #[default]
    Below,
    /// The author and the upload's age as glass chips on the frame.
    Overlay,
    None,
}

/// One screenshot card.
pub struct Card<'a> {
    pub screenshot: &'a Screenshot,
    pub focus_id: String,
    pub show_owner_details: bool,
    pub show_author: bool,
    pub overrides: FocusOverrides,
    pub on_activate: Handler,
    /// A grid cell's width; None is the card's own (26% of the window, from
    /// 280px to 380px).
    pub width: Option<f32>,
    pub meta: MetaPlacement,
    /// The like chip is a button (and X likes).
    pub likeable: bool,
    /// What the like runs (None: the button is drawn, its press does
    /// nothing).
    pub on_like: Option<Handler>,
}

thread_local! {
    /// Like buttons held down.
    static LIKE_PRESSED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// Each like button's hover mix (the 0.2s background and text color
    /// transitions) and its hover / press scale (a spring: stiffness 550,
    /// damping 30).
    static LIKE_LOOKS: RefCell<std::collections::HashMap<String, (Tween, Spring)>> =
        RefCell::new(std::collections::HashMap::new());
}

#[derive(Clone, Copy)]
struct LikeLook {
    bg: gpui::Rgba,
    color: gpui::Rgba,
    scale: f32,
}

/// The like button's look: hovered (and enabled) darkens the glass to
/// black 0.6 and lifts the text to the text color; 1.05 on hover, 0.95
/// pressed.
fn like_button_look(key: &str, enabled: bool, window: &mut Window) -> LikeLook {
    let pointer = nav::pointer_events();
    let hovered = enabled && pointer && crate::big_picture::components::fx::hovered(key);
    let pressed = hovered && LIKE_PRESSED.with(|p| p.borrow().contains(key));
    let now = Instant::now();
    let (mix, scale, running) = LIKE_LOOKS.with(|looks| {
        let mut looks = looks.borrow_mut();
        let (tween, spring) = looks.entry(key.to_string()).or_insert_with(|| {
            let mut spring = Spring::new(550., 30., 1.);
            spring.set(1., now);
            (Tween::new(0., 200., crate::theme::ease), spring)
        });
        tween.set(if hovered { 1. } else { 0. }, now);
        spring.set(
            if pressed {
                0.95
            } else if hovered {
                1.05
            } else {
                1.
            },
            now,
        );
        let (scale, moving) = spring.value(now);
        (tween.value(now), scale, moving || tween.running(now))
    });
    if running {
        window.request_animation_frame();
    }
    LikeLook {
        bg: crate::theme::mix(black(0.4), black(0.6), mix),
        color: crate::theme::mix(white(0.9), theme::text(), mix),
        scale,
    }
}

impl Card<'_> {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let s = self.screenshot;
        let id = self.focus_id.clone();
        let scale = window.scale_factor();
        let w = self.width.unwrap_or_else(|| card_width(window));
        let h = frame_height(w);
        let reason = blur_reason(s);
        let (image_el, failed) = picture(s, w, h, 1.12, 12., window);
        let _ = scale;
        // no picture: the image icon at 0.55
        let placeholder = failed.then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.55)
                .child(icon("image", 36., theme::text_secondary()))
        });
        let label = reason.map(|reason| {
            let (glyph, text) = match reason {
                BlurReason::Sensitive => (
                    "warning-circle-bold",
                    tr("big_picture.screenshots_sensitive"),
                ),
                BlurReason::Spoiler => ("eye-slash-bold", tr("big_picture.screenshots_spoiler")),
            };
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(theme::SPACING_UNIT))
                .text_color(theme::text())
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .letter_spacing(px(14. * 0.04))
                .child(icon(glyph, 18., theme::text()))
                .child(text.to_uppercase())
        });
        // the corner: the owner's badges, then the like and comment chips
        let mut corner: Vec<AnyElement> = Vec::new();
        if self.show_owner_details {
            let badge = match s.visibility.as_deref() {
                Some("FRIENDS") => Some("users-bold"),
                Some("PRIVATE") => Some("eye-closed-bold"),
                _ => None,
            };
            if let Some(glyph) = badge {
                corner.push(
                    chip(format!("{id}-badge"))
                        .w(px(32.))
                        .px_0()
                        .child(icon(glyph, 18., white(0.9)))
                        .into_any_element(),
                );
            }
        }
        // the count rolls (keyed on it: the old one leaves first)
        let like_key = format!("{id}-like");
        let roll = like_roll(&like_key, s.like_count, window);
        // likeable: a button; else a plain chip
        let approved = s
            .moderation_status
            .as_deref()
            .is_none_or(|status| status == "APPROVED");
        let can_like = self.likeable && approved;
        let look = self
            .likeable
            .then(|| like_button_look(&like_key, can_like, window));
        let fg = look.map_or(white(0.9), |l| l.color);
        let like = chip(like_key.clone())
            .child(icon(
                if s.liked_by_me { "heart-fill" } else { "heart" },
                18.,
                fg,
            ))
            .when_some(look, |chip, look| {
                let pressed_key = like_key.clone();
                let released_key = like_key.clone();
                let on_like = self.on_like.clone();
                let chip = chip
                    .bg(look.bg)
                    .text_color(look.color)
                    // disabled: 0.5 opacity, no pointer cursor
                    .when(!can_like, |d| d.opacity(0.5))
                    .when(can_like && nav::pointer_events(), |d| d.cursor_pointer())
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
                        LIKE_PRESSED.with(|p| p.borrow_mut().insert(pressed_key.clone()));
                        window.refresh();
                    })
                    .on_mouse_up(gpui::MouseButton::Left, move |_, window, _| {
                        LIKE_PRESSED.with(|p| p.borrow_mut().remove(&released_key));
                        window.refresh();
                    })
                    // a write that reaches the owner, never pressed in a
                    // test
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        if can_like && let Some(on_like) = &on_like {
                            (on_like.0)(window, cx);
                        }
                    });
                let chip = crate::big_picture::components::fx::track_hover(chip, like_key.clone());
                crate::components::grow::scaled(chip, look.scale)
            })
            // at rest the text is the chip's own child: a box around it
            // would snap its fractional x (Hydra boxes snap, text doesn't)
            .map(|chip| {
                if roll.opacity >= 1. && roll.y == 0. {
                    chip.child(roll.count.to_string())
                } else {
                    chip.child(
                        div()
                            .relative()
                            .top(px(roll.y))
                            .opacity(roll.opacity)
                            .child(roll.count.to_string()),
                    )
                }
            });
        let mut stats = div()
            .flex()
            .items_center()
            .gap(px(theme::spacing(0.5)))
            .child(like);
        if crate::screenshot_ui::comments_enabled() {
            stats = stats.child(
                chip(format!("{id}-comments"))
                    .child(icon("chat-circle", 18., white(0.9)))
                    .child(s.comment_count.to_string()),
            );
        }
        corner.push(stats.into_any_element());
        let corner = div()
            .absolute()
            .top(px(theme::spacing(1.5)))
            .right(px(theme::spacing(1.5)))
            .flex()
            .items_center()
            .gap(px(theme::spacing(0.5)))
            .max_w(px(w - theme::spacing(3.)))
            // backdrop filters keep the chips' text grayscale
            .grayscale_text()
            .children(corner);

        // the height as a ratio: 187.19 / 213.75px, not the whole pixel a
        // set height rounds to (the rows below were off)
        let frame = div()
            .relative()
            .w(px(w))
            .aspect_ratio(exact_ratio(w, h))
            .flex_none()
            .rounded(px(12.))
            .overflow_hidden()
            .bg(theme::surface())
            .children(image_el)
            .children(placeholder)
            .children(label)
            .child(corner);

        // the meta: the game's icon and title (or the author)
        let meta = if self.show_author {
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(1.5)))
                .min_w_0()
                .px(px(theme::spacing(0.5)))
                .child(avatar_20(s.owner.profile_image_url.as_deref(), scale))
                .child(meta_text(s.owner.display_name.clone()))
        } else {
            let icon_url = s.game_icon_url.clone().filter(|u| !u.is_empty());
            let game_icon = icon_url.and_then(|url| {
                let d = (16. * scale).round() as u32;
                art::picture(
                    &format!("bp-screenshot-icon:{d}:{url}"),
                    &url,
                    move |image| Made::from(art::cover_fill(&image, d, d)),
                )
                .image()
            });
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(1.5)))
                .min_w_0()
                .px(px(theme::spacing(0.5)))
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(16.))
                        .rounded(px(4.))
                        .overflow_hidden()
                        .child(match game_icon {
                            Some(image) => img(ImageSource::Render(image))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(4.))
                                .object_fit(ObjectFit::Fill)
                                .into_any_element(),
                            None => icon("game-controller", 12., theme::text_secondary())
                                .into_any_element(),
                        }),
                )
                .child(meta_text(game_title(s)))
        };

        let lit = nav::is_focused(&id);
        let hover_key = format!("{id}-hover");
        let hovered = crate::big_picture::components::fx::hovered(&hover_key);
        let body = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(theme::spacing(1.5)))
            .w(px(w))
            .when(nav::pointer_events(), |d| d.cursor_pointer())
            .child(match self.meta {
                // the overlay: 6px in from the frame's bottom
                MetaPlacement::Overlay => frame.child(overlay_meta(s, scale)),
                _ => frame,
            })
            .when(self.meta == MetaPlacement::Below, |d| d.child(meta))
            // hovered or focused: 2px white, 4px out, 12px corners
            .when(lit || (hovered && nav::pointer_events()), |d| {
                d.child(outline(2., 4., 12., white(1.)))
            });
        let body = crate::big_picture::components::fx::track_hover(body, hover_key);
        // A: through the sensitive gate, then the caller's handler
        let activate = sensitive_modal::guarded(s, self.on_activate);
        // X likes when the card can be liked
        let secondary = (can_like)
            .then(|| self.on_like.clone())
            .flatten()
            .map(hydra_bp_nav::item_actions::FocusItemSecondaryAction::Handler);
        FocusItem::new(id)
            .navigation_overrides(self.overrides)
            .actions(nav::ItemActions {
                secondary,
                ..Default::default()
            })
            .primary(activate.clone())
            .on_click(activate)
            .wrap(body)
            .into_any_element()
    }
}

/// The like count's roll: a count fades in from 10px above and out 10px
/// down, 0.2s (opacity ease-out, y ease-in-out). A new count waits for the
/// old one to leave; the first count of a mounted card enters too.
#[derive(Clone, Copy)]
enum RollPhase {
    Enter(Instant),
    Exit { start: Instant, next: i64 },
    Rest,
}

#[derive(Clone, Copy)]
struct RollState {
    shown: i64,
    phase: RollPhase,
}

/// The count to draw, its opacity and its `y`.
pub struct Roll {
    pub count: i64,
    pub opacity: f32,
    pub y: f32,
}

const ROLL_MS: f32 = 200.;

/// The roll after this frame's `count` (None: the card just mounted).
fn roll_step(state: Option<RollState>, count: i64, now: Instant) -> RollState {
    let elapsed = |since: Instant| now.saturating_duration_since(since).as_secs_f32() * 1000.;
    let mut state = state.unwrap_or(RollState {
        shown: count,
        phase: RollPhase::Enter(now),
    });
    // settle finished phases (the new count enters when the old one is gone)
    loop {
        match state.phase {
            RollPhase::Exit { start, next } if elapsed(start) >= ROLL_MS => {
                let entered = start + std::time::Duration::from_millis(ROLL_MS as u64);
                state = RollState {
                    shown: next,
                    phase: RollPhase::Enter(entered),
                };
            }
            RollPhase::Enter(start) if elapsed(start) >= ROLL_MS => {
                state.phase = RollPhase::Rest;
            }
            _ => break,
        }
    }
    // a new key: the shown count leaves first (or, already leaving, the
    // newest count is the one that enters)
    if let RollPhase::Exit { next, .. } = &mut state.phase {
        *next = count;
    } else if state.shown != count {
        state.phase = RollPhase::Exit {
            start: now,
            next: count,
        };
    }
    state
}

/// What a roll draws at `now`.
fn roll_at(state: RollState, now: Instant) -> Roll {
    use crate::big_picture::motion::{ease_in_out, ease_out};
    let progress = |since: Instant| {
        (now.saturating_duration_since(since).as_secs_f32() * 1000. / ROLL_MS).clamp(0., 1.)
    };
    let (opacity, y) = match state.phase {
        RollPhase::Enter(start) => {
            let t = progress(start);
            (ease_out(t), -10. * (1. - ease_in_out(t)))
        }
        RollPhase::Exit { start, .. } => {
            let t = progress(start);
            (1. - ease_out(t), 10. * ease_in_out(t))
        }
        RollPhase::Rest => (1., 0.),
    };
    Roll {
        count: state.shown,
        opacity,
        y,
    }
}

fn like_roll(key: &str, count: i64, window: &mut Window) -> Roll {
    let now = Instant::now();
    // element state: gone when the card wasn't drawn in the previous frame
    // (a card that mounts again enters again)
    let state = window.with_global_id(
        gpui::ElementId::Name(format!("bp-like-roll:{key}").into()),
        |id, window| {
            window.with_element_state(id, |state: Option<RollState>, _| {
                let state = roll_step(state, count, now);
                (state, state)
            })
        },
    );
    if !matches!(state.phase, RollPhase::Rest) {
        window.request_animation_frame();
    }
    roll_at(state, now)
}

/// The overlay meta: the author and the upload's age.
fn overlay_meta(s: &Screenshot, scale: f32) -> AnyElement {
    let glass = || {
        div()
            .flex()
            .items_center()
            .gap(px(theme::SPACING_UNIT))
            .min_w_0()
            .h(px(32.))
            .px(px(theme::SPACING_UNIT))
            .border_1()
            .border_color(white(0.15))
            .rounded(px(6.))
            .bg(black(0.4))
            .backdrop_blur(px(8.))
            .text_color(white(0.92))
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .whitespace_nowrap()
            .shadow(vec![css_shadow(0., 2., 4., black(0.2))])
    };
    let language = crate::app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis();
    let age = hydra_bp_data::format::format_distance(&language, s.created_at, now, true);
    div()
        .absolute()
        .left(px(6.))
        .right(px(6.))
        .bottom(px(6.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACING_UNIT))
        .child(
            glass()
                .pl(px(5.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(avatar_20(s.owner.profile_image_url.as_deref(), scale))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(s.owner.display_name.clone()),
                ),
        )
        .child(glass().flex_none().child(age))
        .into_any_element()
}

/// The meta's text.
fn meta_text(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .child(text.into())
}

/// A 20px avatar (4px corners, the user icon as fallback).
fn avatar_20(url: Option<&str>, scale: f32) -> AnyElement {
    let d = (20. * scale).round() as u32;
    let image = url.filter(|u| !u.is_empty()).and_then(|url| {
        art::picture(&format!("bp-avatar:{d}:{url}"), url, move |image| {
            Made::from(art::cover_fill(&image, d, d))
        })
        .image()
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(px(4.))
        .overflow_hidden()
        .when(image.is_none(), |d| d.bg(theme::secondary()))
        .child(match image {
            Some(image) => img(ImageSource::Render(image))
                .size(px(20.))
                .rounded(px(4.))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
            None => icon("user", 12., theme::text_secondary()).into_any_element(),
        })
        .into_any_element()
}

/// The focus this close to the end loads more.
const LOAD_MORE_THRESHOLD: usize = 4;
/// The sentinel loads more this far past the row's right edge.
const LOAD_MORE_PREFETCH_DISTANCE_PX: f32 = 640.;

/// The row's next page: more to load, a page loading, a failed page, the
/// retry tile's id and press, and the loader.
pub struct RowMore {
    pub has_more: bool,
    pub loading: bool,
    pub failed: bool,
    pub retry_id: &'static str,
    pub on_retry: Handler,
    pub on_load_more: std::rc::Rc<dyn Fn(&mut gpui::App)>,
}

/// After a failed page, a dashed tile with "Couldn't load more" and Retry
/// (20% of the window, from 220px to 300px wide, 16px padding, 12px
/// corners; hover or focus: a 2px white outline 4px out). A on it, or a
/// click on it or its button, retries.
fn retry_tile(
    more: &RowMore,
    last_id: Option<&str>,
    up: &FocusOverrideTarget,
    down: &FocusOverrideTarget,
    window: &mut Window,
) -> AnyElement {
    let id = more.retry_id;
    let width = (f32::from(window.viewport_size().width) * 0.2).clamp(220., 300.);
    let lit = nav::is_focused(id);
    let hover_key = format!("{id}-hover");
    let hovered = crate::big_picture::components::fx::hovered(&hover_key);
    let button = div()
        .flex()
        .items_center()
        .gap(px(theme::SPACING_UNIT))
        .py(px(theme::SPACING_UNIT))
        .px(px(theme::spacing(3.)))
        .border_1()
        .border_color(theme::secondary_border())
        .rounded(px(8.))
        .text_color(theme::text())
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(icon("arrow-clockwise", 18., theme::text()))
        .child(tr("big_picture.screenshots_retry"));
    let body = div()
        .id(SharedString::from(id))
        .relative()
        .flex()
        .flex_none()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme::spacing(2.)))
        .w(px(width))
        .p(px(theme::spacing(4.)))
        .border_1()
        .border_dashed()
        .border_dashed_length(3.)
        .border_dashed_gap(3.)
        .border_color(theme::secondary_border())
        .rounded(px(12.))
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .text_center()
        .child(tr("big_picture.screenshots_load_more_failed"))
        .child(button)
        .when(lit || (hovered && nav::pointer_events()), |d| {
            d.child(crate::big_picture::components::outline_around_border(
                2.,
                4.,
                12.,
                1.,
                white(1.),
            ))
        });
    let body = crate::big_picture::components::fx::track_hover(body, hover_key);
    let left = match last_id {
        Some(last) => FocusOverrideTarget::item(last),
        None => FocusOverrideTarget::Block,
    };
    FocusItem::new(id)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, up.clone())
                .with(FocusDirection::Down, down.clone())
                .with(FocusDirection::Left, left)
                .with(FocusDirection::Right, FocusOverrideTarget::Block),
        )
        .primary(more.on_retry.clone())
        .on_click(more.on_retry.clone())
        .wrap(body)
        .into_any_element()
}

/// The screenshot row's inputs.
pub struct Row<'a> {
    pub region_id: String,
    pub items: &'a [Screenshot],
    pub item_id: &'a dyn Fn(&Screenshot) -> String,
    pub show_owner_details: bool,
    pub show_author: bool,
    pub up: FocusOverrideTarget,
    pub down: FocusOverrideTarget,
    pub left: FocusOverrideTarget,
    pub on_activate: &'a dyn Fn(&Screenshot) -> Handler,
    /// The list's own scroller (the caller keeps it).
    pub scroll: gpui::ScrollHandle,
    pub more: RowMore,
    /// The cards' like chips are buttons.
    pub likeable: bool,
}

/// The like: the main app's `toggle_like` (optimistic in its feeds, rolled
/// back on an error; signed out: the sign-in). The write, `PUT` / `DELETE
/// /users/{owner}/screenshots/{id}/like`, reaches another user, so the API
/// client refuses it in a test run
/// (`hydra_core::test_mode::social_write_blocked`); never pressed in a
/// test.
pub fn like(s: &Screenshot) -> Handler {
    let s = s.clone();
    Handler::new(move |_, cx| crate::screenshot_ui::toggle_like(&s, cx))
}

impl Row<'_> {
    /// The row: the list (its own horizontal scroller with a hidden
    /// scrollbar, 8px padding, 12px gaps; a horizontal focus group that
    /// scrolls by item), the retry tile after a failed page, the load-more
    /// sentinel, and the fade on the right (12% of the window, from 80px to
    /// 200px, to the page background).
    pub fn render(self, window: &mut Window) -> AnyElement {
        let ids: Vec<String> = self.items.iter().map(|s| (self.item_id)(s)).collect();
        let more = &self.more;
        let scroll_id = format!("screenshot-row:{}", self.region_id);
        let card_w = card_width(window);
        // the group's element is the scroller itself: the region sits in the
        // page's scroller, its cards in the row's
        let children: Vec<AnyElement> = Group::horizontal(self.region_id.clone())
            .auto_scroll_mode(hydra_bp_nav::FocusAutoScrollMode::Item)
            .scope(|| {
                nav::elements::in_scroll(&scroll_id, || {
                    let mut children: Vec<AnyElement> = self
                        .items
                        .iter()
                        .enumerate()
                        .map(|(index, s)| {
                            let left = match index.checked_sub(1) {
                                Some(previous) => FocusOverrideTarget::item(ids[previous].clone()),
                                None => self.left.clone(),
                            };
                            // the next card, else the retry tile after a
                            // failed page
                            let right = match ids.get(index + 1) {
                                Some(next) => FocusOverrideTarget::item(next.clone()),
                                None if more.failed => FocusOverrideTarget::item(more.retry_id),
                                None => FocusOverrideTarget::Block,
                            };
                            let overrides = FocusOverrides::new()
                                .with(FocusDirection::Up, self.up.clone())
                                .with(FocusDirection::Down, self.down.clone())
                                .with(FocusDirection::Left, left)
                                .with(FocusDirection::Right, right);
                            Card {
                                screenshot: s,
                                focus_id: ids[index].clone(),
                                show_owner_details: self.show_owner_details,
                                show_author: self.show_author,
                                overrides,
                                on_activate: (self.on_activate)(s),
                                width: None,
                                meta: MetaPlacement::Below,
                                likeable: self.likeable,
                                on_like: self.likeable.then(|| like(s)),
                            }
                            .render(window)
                        })
                        .collect();
                    if more.failed {
                        children.push(retry_tile(
                            more,
                            ids.last().map(String::as_str),
                            &self.up,
                            &self.down,
                            window,
                        ));
                    }
                    if more.has_more && !more.failed {
                        // the sentinel: 1px wide
                        children.push(div().flex_none().w(px(1.)).into_any_element());
                    }
                    children
                })
            });
        // load more when the focus is within LOAD_MORE_THRESHOLD of the end,
        // or the sentinel (after the last card and its gap) within
        // LOAD_MORE_PREFETCH_DISTANCE_PX of the row's right edge
        if more.has_more && !more.failed && !more.loading && !ids.is_empty() {
            let focused = nav::current_focus_id()
                .and_then(|focus| ids.iter().position(|id| *id == focus))
                .is_some_and(|index| index + LOAD_MORE_THRESHOLD >= ids.len());
            let viewport = self.scroll.bounds();
            let viewport_w = f32::from(viewport.size.width);
            let sentinel_near = viewport_w > 0. && {
                let scroll_left = -f32::from(self.scroll.offset().x);
                let n = ids.len() as f32;
                let sentinel_x = theme::spacing(2.) + n * (card_w + theme::spacing(3.));
                sentinel_x - scroll_left < viewport_w + LOAD_MORE_PREFETCH_DISTANCE_PX
            };
            if focused || sentinel_near {
                let load_more = more.on_load_more.clone();
                window.on_next_frame(move |_, cx| load_more(cx));
            }
        }
        let fade_w = (f32::from(window.viewport_size().width) * 0.12).clamp(80., 200.);
        let scale = window.scale_factor();
        let device_w = (fade_w * scale).round() as u32;
        let fade = art::art(&format!("bp-screenshot-row-fade:{device_w}"), move |_| {
            Some(Made::from(art::linear_gradient_image(
                device_w,
                1,
                90.,
                &[
                    (art::Premul::rgba(8, 8, 8, 0.), 0.),
                    (art::Premul::rgba(8, 8, 8, 1.), 1.),
                ],
                &[None],
            )))
        });
        div()
            .relative()
            .min_w_0()
            // the list's box (it doesn't move with its own scroll)
            .child(nav::elements::scroll_probe(&scroll_id, &self.scroll))
            .child(nav::elements::region_probe(&self.region_id))
            .child(
                div()
                    .id(SharedString::from(scroll_id.clone()))
                    .relative()
                    .flex()
                    .gap(px(theme::spacing(3.)))
                    .p(px(theme::spacing(2.)))
                    // a GPUI scroller is always a layer, so it paints the
                    // page's own background to keep the page's LCD text (the
                    // same color is under it)
                    .bg(theme::background())
                    // scrolls sideways; a vertical wheel scrolls the page
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .on_scroll_wheel(
                        crate::big_picture::components::scroll_area::wheel_to_horizontal(
                            self.scroll.clone(),
                        ),
                    )
                    .track_scroll(&self.scroll)
                    .children(children),
            )
            .children(fade.image().map(|image| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(px(fade_w))
                    .child(
                        img(ImageSource::Render(image))
                            .size_full()
                            .object_fit(ObjectFit::Fill),
                    )
            }))
            .into_any_element()
    }
}
