//! The pieces the screenshot screens share: the stats (the like chip and the
//! comment count), the progressive image, the sidebar box's thumbnail, the
//! card (profile / game / tile), the local tile, the segmented toggle and
//! the hotkey tip.
//!
//! They are built inside `hub.update` (they read and request pictures);
//! their handlers are plain App closures, so a click never runs inside the
//! entity that drew it.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ObjectFit, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px, svg,
};
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::feed::Screenshot;

use super::hub::{self, Hub};
use super::{t, viewer_id};
use crate::assets::icon;
use crate::components::title_tip::title;
use crate::theme::{self, black, ease, hex, white};

/// The screenshot screens' transition.
pub const TRANSITION_MS: f32 = 200.0;
/// Their fast transition.
pub const FAST_MS: f32 = 150.0;

pub type OpenFn = Rc<dyn Fn(&Screenshot, &mut Window, &mut App)>;
pub type LocalFn = Rc<dyn Fn(&LocalScreenshot, &mut Window, &mut App)>;

fn device(w: f32) -> u32 {
    (w * crate::app::scale()).ceil().max(1.0) as u32
}

// ---- the stats -------------------------------------------------------------

/// .screenshot-stat-chip: 24px, 0 8px, a 1px white .15 border, radius 4,
/// black .55 over an 8px backdrop blur, white .85 12px text.
fn chip() -> Div {
    div()
        .h(px(24.))
        .px(px(8.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .border_1()
        .border_color(white(0.15))
        .rounded(px(4.))
        .bg(black(0.55))
        .backdrop_blur(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(16.))
        .whitespace_nowrap()
}

/// The like count's roll (the old number leaves down and fades in 0.2s,
/// then the new one comes in from above).
fn rolling_count(count: i64, roll: Option<(i64, f32)>) -> Div {
    let (previous, t) = roll.unwrap_or((count, 1.0));
    if t >= 1.0 || previous == count {
        return div().child(count.to_string());
    }
    if t < 0.5 {
        let p = ease(t * 2.0);
        div()
            .relative()
            .top(px(10. * p))
            .opacity(1.0 - p)
            .child(previous.to_string())
    } else {
        let p = ease(t * 2.0 - 1.0);
        div()
            .relative()
            .top(px(-10. * (1.0 - p)))
            .opacity(p)
            .child(count.to_string())
    }
}

/// The like button: the heart and the count; locked while the click's
/// 400ms animation runs and while the request is out.
pub fn like_button(
    h: &Hub,
    s: &Screenshot,
    disabled: bool,
    id: ElementId,
    now: Instant,
) -> Stateful<Div> {
    let roll = h.like_roll(&s.id, now);
    let locked = disabled || roll.is_some();
    let liked = s.liked_by_me;
    // --active: #fff; the hover (not disabled) turns it $muted-color
    let rest = if liked { hex(0xffffff) } else { white(0.85) };
    let group = SharedString::from(format!("like-{id}"));
    let heart = svg()
        .path(icon(if liked { "heart-fill" } else { "heart" }))
        .size(px(14.))
        .flex_none()
        .text_color(rest)
        .when(!locked, |d| {
            d.group_hover(group.clone(), |st| st.text_color(hex(theme::MUTED)))
        });
    let mut el = chip()
        .id(id)
        .group(group)
        .text_color(rest)
        .transitions(|tr| {
            tr.bg(millis(TRANSITION_MS as u64).with_easing(ease))
                .text_color(millis(TRANSITION_MS as u64).with_easing(ease))
        })
        // a press on the chip isn't a press on the thumbnail under it
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(heart)
        .child(rolling_count(s.like_count, roll));
    if !locked {
        let screenshot = s.clone();
        el = el
            // a button: a 2px muted outline 2px outside on keyboard focus
            .map(|d| crate::components::focus::keyboard_button_muted(d, 2.))
            .cursor_pointer()
            .hover(|st| st.bg(black(0.75)).text_color(hex(theme::MUTED)))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                hub::toggle_like(&screenshot, cx);
            });
    }
    el
}

/// The comment count (titled "N comments").
pub fn comment_count(count: i64, id: ElementId) -> Stateful<Div> {
    chip()
        .id(id)
        .text_color(white(0.85))
        .child(
            svg()
                .path(icon("comment"))
                .size(px(14.))
                .flex_none()
                .text_color(white(0.85)),
        )
        .child(count.to_string())
}

/// The stats: the like chip, then the comment count (when comments
/// are on). The like waits while liking and for unapproved screenshots.
pub fn stats(h: &Hub, s: &Screenshot, show_comments: bool, key: &str, now: Instant) -> Div {
    let disabled = h.is_liking(&s.id) || !s.is_approved();
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(like_button(
            h,
            s,
            disabled,
            ElementId::Name(format!("{key}-like").into()),
            now,
        ))
        .when(show_comments, |d| {
            d.child(comment_count(
                s.comment_count,
                ElementId::Name(format!("{key}-comments").into()),
            ))
        })
}

// ---- the progressive image ---------------------------------------------------

/// What a progressive picture drew.
pub struct Media {
    pub element: AnyElement,
    /// the picture has a URL that hasn't failed (and isn't being refreshed)
    pub has_image: bool,
    pub animating: bool,
}

/// The ThumbHash (blur 12px, 1.1x: a tiny image stretched) with the
/// picture fading in over it (0.15s), object-fit: cover. A hidden spoiler
/// (`filter: blur(blur_full)`) shows the ThumbHash alone, or without one a
/// copy blurred on a worker: the blurred picture itself, magnified, came
/// out with stray white texels on the GPU (both with GPUI's blur filter and
/// with a pre-blurred copy). On reveal the picture
/// fades in as `blur` eases to 0; `scale` is the 1.12x. A picture that
/// fails to load asks for fresh URLs once (`hub::refresh_image`).
#[allow(clippy::too_many_arguments)]
pub fn progressive(
    h: &mut Hub,
    hcx: &mut Context<Hub>,
    s: &Screenshot,
    url: Option<&str>,
    w: f32,
    radius: f32,
    blur: f32,
    blur_full: f32,
    scale: f32,
    now: Instant,
) -> Media {
    let refreshing = h.is_refreshing(&s.id);
    let hidden_t = if blur_full > 0.0 {
        (blur / blur_full).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let url = url.filter(|u| !u.is_empty());
    let hash = h.thumbhash(s.thumb_hash.as_deref(), now);
    let pic = url
        .filter(|_| hidden_t < 0.999)
        .map(|u| h.picture(u, device(w * scale), now, hcx));
    let blurred = url
        .filter(|_| hidden_t > 0.001 && hash.is_none())
        .map(|u| h.picture_blurred(u, device(w * scale), blur_full, now, hcx));
    let failed = pic.as_ref().or(blurred.as_ref()).is_some_and(|p| p.failed);
    if failed && !refreshing {
        let screenshot = s.clone();
        hcx.defer(move |cx| hub::refresh_image(&screenshot, cx));
    }
    let has_image = url.is_some_and(|u| !u.is_empty()) && !failed && !refreshing;
    let animating =
        pic.as_ref().is_some_and(|p| p.fading()) || blurred.as_ref().is_some_and(|p| p.fading());
    let grow = (scale - 1.0) / 2.0 * 100.0;
    let layer = |d: Div| {
        if grow > 0.01 {
            d.absolute()
                .top(gpui::relative(-grow / 100.0))
                .left(gpui::relative(-grow / 100.0))
                .w(gpui::relative(scale))
                .h(gpui::relative(scale))
        } else {
            d.absolute().inset_0()
        }
    };
    let element = layer(div())
        .children(hash.filter(|_| has_image).map(|hash| {
            // .progressive-screenshot-image__layer--placeholder: 1.1x
            div()
                .absolute()
                .top(gpui::relative(-0.05))
                .left(gpui::relative(-0.05))
                .w(gpui::relative(1.1))
                .h(gpui::relative(1.1))
                .child(img(hash).size_full().object_fit(ObjectFit::Fill))
        }))
        .children(
            pic.filter(|_| has_image)
                .and_then(|p| p.image.clone().map(|i| (i, p.fade)))
                .map(|(image, fade)| {
                    let alpha = ease(fade) * (1.0 - hidden_t);
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .when(radius > 0.0 && grow <= 0.01, |d| d.rounded(px(radius)))
                        .object_fit(ObjectFit::Cover)
                        .when(alpha < 0.999, |d| d.opacity(alpha))
                }),
        )
        .children(
            blurred
                .filter(|_| has_image)
                .and_then(|p| p.image.clone().map(|i| (i, p.fade)))
                .map(|(image, fade)| {
                    let alpha = ease(fade) * hidden_t;
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .when(radius > 0.0 && grow <= 0.01, |d| d.rounded(px(radius)))
                        .object_fit(ObjectFit::Cover)
                        .when(alpha < 0.999, |d| d.opacity(alpha))
                }),
        )
        .into_any_element();
    Media {
        element,
        has_image,
        animating,
    }
}

/// The spoiler's filter now: (blurred, blur radius, scale), easing out over
/// 0.2s once revealed.
fn spoiler_filter(h: &Hub, s: &Screenshot, hidden: bool, blur: f32, now: Instant) -> (f32, f32) {
    if hidden {
        return (blur, 1.12);
    }
    if !s.is_spoiler && s.is_sensitive != Some(true) {
        return (0.0, 1.0);
    }
    let p = ease(h.reveal_progress(&s.id, now));
    (blur * (1.0 - p), 1.12 - 0.12 * p)
}

/// The click on a thumbnail: the sensitive confirmation (then open), the
/// spoiler reveal, or open.
fn on_thumbnail_click(s: &Screenshot, open: OpenFn, window: &mut Window, cx: &mut App) {
    let (viewer, show) = (viewer_id(), super::preferences().show_sensitive);
    let hub = hub::hub(cx);
    let (sensitive, spoiler) = {
        let h = hub.read(cx);
        (
            h.sensitive_hidden(s, viewer.as_deref(), show),
            h.spoiler_hidden(s),
        )
    };
    if sensitive {
        let screenshot = s.clone();
        hub::request_sensitive_reveal(
            s,
            Some(Box::new(move |window, cx| open(&screenshot, window, cx))),
            cx,
        );
    } else if spoiler {
        let id = s.id.clone();
        hub.update(cx, |h, cx| h.reveal_spoiler(&id, cx));
    } else {
        open(s, window, cx);
    }
}

/// The brightness veil over a picture (filter: brightness(b) as black at
/// 1 - b), easing 0.2s with the hover.
fn veil(id: ElementId, group: SharedString, rest: f32, hover: f32, radius: f32) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .bg(black(rest))
        .transitions(|tr| tr.bg(millis(TRANSITION_MS as u64).with_easing(ease)))
        .group_hover(group, move |st| st.bg(black(hover)))
}

/// The hidden screenshot's label: the shield or the closed eye over the text.
fn hidden_badge(sensitive: bool, label: SharedString, icon_size: f32, gap: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(gap))
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(
            svg()
                .path(icon(if sensitive { "shield" } else { "eye-closed" }))
                .size(px(icon_size))
                .text_color(hex(theme::MUTED)),
        )
        .child(label)
}

// ---- the sidebar box's thumbnail -------------------------------------------

/// The sidebar box's thumbnail (game-screenshots-box__item): 16:9, a 1px
/// border, radius 6, the picture dimming to 0.75 on hover; a spoiler or a
/// sensitive screenshot blurred 14px at 0.55 brightness with its label;
/// the stats in the top right corner.
#[allow(clippy::too_many_arguments)]
pub fn box_thumbnail(
    h: &mut Hub,
    hcx: &mut Context<Hub>,
    s: &Screenshot,
    w: f32,
    show_comments: bool,
    open: OpenFn,
    now: Instant,
) -> (AnyElement, bool) {
    let viewer = viewer_id();
    let sensitive = h.sensitive_hidden(s, viewer.as_deref(), super::preferences().show_sensitive);
    let spoiler = h.spoiler_hidden(s);
    let blurred = sensitive || spoiler;
    let (blur, scale) = spoiler_filter(h, s, blurred, 14.0, now);
    let url = s.thumbnail_url.as_deref().or(s.image_url.as_deref());
    let media = progressive(h, hcx, s, url, w, 5.0, blur, 14.0, scale, now);
    let group = SharedString::from(format!("box-thumb-{}", s.id));
    let screenshot = s.clone();
    let mut button = div()
        .id(ElementId::Name(format!("box-thumb-{}", s.id).into()))
        .group(group.clone())
        .absolute()
        .inset_0()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.04))
        .overflow_hidden()
        .cursor_pointer()
        .on_click(move |_, window, cx| on_thumbnail_click(&screenshot, open.clone(), window, cx));
    if blurred {
        button = title(button, hub::hidden_label(sensitive));
    }
    if media.has_image {
        button = button.child(media.element).child(veil(
            ElementId::Name(format!("box-veil-{}", s.id).into()),
            group,
            if blurred { 0.45 } else { 0.0 },
            if blurred { 0.58 } else { 0.25 },
            5.0,
        ));
    } else {
        button = button.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image"))
                        .size(px(20.))
                        .text_color(hex(theme::BODY)),
                ),
        );
    }
    if blurred {
        button = button.child(hidden_badge(
            sensitive,
            t(if sensitive { "sensitive" } else { "spoiler" }),
            16.0,
            4.0,
        ));
    }
    let el = div()
        .relative()
        .w(px(w))
        .h(px(w * 9.0 / 16.0))
        .child(button)
        .child(div().absolute().top(px(6.)).right(px(6.)).child(stats(
            h,
            s,
            show_comments,
            &format!("box-{}", s.id),
            now,
        )))
        .into_any_element();
    (el, media.animating)
}

// ---- the card ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardVariant {
    /// the profile tab: a bordered card with the game and the date under it
    Profile,
    /// the community's screenshots: the author and the upload date over it
    Game,
    /// my screenshots: the picture alone
    Tile,
}

/// The card's height at width `w`.
pub fn card_height(variant: CardVariant, w: f32) -> f32 {
    let media = w * 9.0 / 16.0;
    match variant {
        // .screenshot-card__details: 12px padding, the game row (18px icon
        // in a 19px line) and the 12px date (16px), 4px apart; the borders
        CardVariant::Profile => (w - 2.0) * 9.0 / 16.0 + 2.0 + 12.0 + 19.0 + 4.0 + 16.0 + 12.0,
        _ => media,
    }
}

/// A glass chip (.screenshot-card__glass / __badge): 24px, black .55 over
/// an 8px blur, a white .15 border, radius 4, 12px.
fn glass() -> Div {
    div()
        .h(px(24.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .border_1()
        .border_color(white(0.15))
        .bg(black(0.55))
        .backdrop_blur(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .whitespace_nowrap()
}

/// A screenshot's card.
#[allow(clippy::too_many_arguments)]
pub fn card(
    h: &mut Hub,
    hcx: &mut Context<Hub>,
    s: &Screenshot,
    variant: CardVariant,
    w: f32,
    is_owner: bool,
    show_comments: bool,
    open: OpenFn,
    now: Instant,
) -> (AnyElement, bool) {
    let viewer = viewer_id();
    let sensitive = h.sensitive_hidden(s, viewer.as_deref(), super::preferences().show_sensitive);
    let spoiler = h.spoiler_hidden(s);
    let blurred = sensitive || spoiler;
    let (blur, scale) = spoiler_filter(h, s, blurred, 18.0, now);
    let url = s.thumbnail_url.as_deref().or(s.image_url.as_deref());
    let bordered_media = variant != CardVariant::Profile;
    let radius = if bordered_media { 7.0 } else { 0.0 };
    let media_w = if bordered_media { w } else { w - 2.0 };
    let media = progressive(h, hcx, s, url, media_w, radius, blur, 18.0, scale, now);
    let key = format!("card-{}", s.id);
    let group = SharedString::from(format!("{key}-group"));
    let screenshot = s.clone();
    let mut button = div()
        .id(ElementId::Name(format!("{key}-media").into()))
        // a button: a 2px muted outline 2px inside on keyboard focus
        .map(|d| crate::components::focus::keyboard_button_muted(d, -2.))
        .group(group.clone())
        .relative()
        .w(px(media_w))
        .h(px(media_w * 9.0 / 16.0))
        .flex_none()
        .bg(white(0.04))
        .overflow_hidden()
        .cursor_pointer()
        .when(bordered_media, |d| {
            d.rounded(px(8.)).border_1().border_color(theme::border())
        })
        .on_click(move |_, window, cx| on_thumbnail_click(&screenshot, open.clone(), window, cx));
    if media.has_image {
        button = button.child(media.element).child(veil(
            ElementId::Name(format!("{key}-veil").into()),
            group.clone(),
            if blurred { 0.45 } else { 0.0 },
            if blurred { 0.58 } else { 0.4 },
            radius,
        ));
    } else {
        button = button.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image-24"))
                        .size(px(28.))
                        .text_color(hex(theme::BODY)),
                ),
        );
    }
    if blurred {
        // .screenshot-card__spoiler: 18px icon, 8px gap and padding
        button = button.child(
            hidden_badge(sensitive, hub::hidden_label(sensitive), 18.0, 8.0)
                .p(px(8.))
                .text_center(),
        );
    } else {
        // .screenshot-card__hover: the magnifier fades in (0.2s)
        button = button.child(
            div()
                .id(ElementId::Name(format!("{key}-hover").into()))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .transitions(|tr| tr.opacity(millis(TRANSITION_MS as u64).with_easing(ease)))
                .group_hover(group, |st| st.opacity(1.0))
                .child(
                    svg()
                        .path(icon("search-24"))
                        .size(px(22.))
                        .text_color(hex(theme::MUTED)),
                ),
        );
    }
    // .screenshot-card__badges (the owner's private / friends-only)
    let badge = is_owner
        .then(|| match s.visibility.as_deref() {
            Some("PRIVATE") => Some(("lock", "visibility_private")),
            Some("FRIENDS") => Some(("people", "visibility_friends")),
            _ => None,
        })
        .flatten()
        .map(|(glyph, label)| {
            div().absolute().top(px(8.)).left(px(8.)).child(title(
                glass()
                    .id(ElementId::Name(format!("{key}-visibility").into()))
                    .w(px(24.))
                    .justify_center()
                    .child(
                        svg()
                            .path(icon(glyph))
                            .size(px(12.))
                            .text_color(white(0.85)),
                    ),
                t(label),
            ))
        });
    let stats_inset = if variant == CardVariant::Tile {
        6.0
    } else {
        8.0
    };
    let stats_el = div()
        .absolute()
        .top(px(stats_inset))
        .right(px(stats_inset))
        .child(stats(h, s, show_comments, &key, now));
    let overlay = (variant == CardVariant::Game).then(|| {
        // .screenshot-card__overlay: the author and the upload date
        let avatar = s
            .owner
            .profile_image_url
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| h.picture(u, device(18.0), now, hcx));
        let path = super::profile_path(&s.owner.id);
        let author_group = SharedString::from(format!("{key}-author"));
        div()
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                glass()
                    .id(ElementId::Name(format!("{key}-author-link").into()))
                    // a link: the focus ring, Enter only
                    .map(crate::components::focus::keyboard_link)
                    .group(author_group.clone())
                    .min_w_0()
                    .pl(px(2.))
                    .pr(px(8.))
                    .gap(px(4.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(white(0.92))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        super::viewer::close_viewer(cx);
                        super::modal::close_modal(cx);
                        crate::shell::navigate(path.clone(), cx)
                    })
                    .child(
                        div()
                            .size(px(18.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(white(0.1))
                            .children(avatar.and_then(|p| p.image).map(|image| {
                                img(image)
                                    .rounded(px(4.))
                                    .size_full()
                                    .object_fit(ObjectFit::Cover)
                            })),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .border_b_1()
                            .border_color(white(0.0))
                            .group_hover(author_group, |st| st.border_color(white(0.92)))
                            .child(crate::app::collapse_spaces(&s.owner.display_name)),
                    ),
            )
            .child(title(
                glass()
                    .id(ElementId::Name(format!("{key}-uploaded").into()))
                    .flex_none()
                    .px(px(8.))
                    .text_color(white(0.92))
                    .child(super::format_distance(s.created_at)),
                super::t_with(
                    "uploaded_on",
                    &[("date", super::format_date_time(s.created_at).into())],
                ),
            ))
    });
    let details = (variant == CardVariant::Profile).then(|| {
        let icon_pic = s
            .game_icon_url
            .as_deref()
            .filter(|u| !u.is_empty())
            .map(|u| h.picture(u, device(18.0), now, hcx));
        let game_name = super::game_title(s);
        let game_group = SharedString::from(format!("{key}-game"));
        let link = super::game_path(s);
        let game = div()
            .id(ElementId::Name(format!("{key}-game-link").into()))
            .group(game_group.clone())
            .max_w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(theme::BODY_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(hex(theme::MUTED))
            .child(
                div()
                    .size(px(18.))
                    .flex_none()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(theme::border())
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match icon_pic.and_then(|p| p.image) {
                        Some(image) => d.child(
                            img(image)
                                .rounded(px(4.))
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                        None => d.child(
                            svg()
                                .path(icon("image"))
                                .size(px(12.))
                                .text_color(hex(theme::BODY)),
                        ),
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .border_b_1()
                    .border_color(white(0.0))
                    .when(link.is_some(), |d| {
                        d.group_hover(game_group, |st| st.border_color(hex(theme::MUTED)))
                    })
                    .child(game_name),
            )
            .when_some(link, |d, path| {
                // a link: the focus ring, Enter only
                d.map(crate::components::focus::keyboard_link)
                    .cursor_pointer()
                    .on_click(move |_, _, cx| crate::shell::navigate(path.clone(), cx))
            });
        div()
            .p(px(12.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .child(game)
            .child(title(
                div()
                    .id(ElementId::Name(format!("{key}-captured").into()))
                    .max_w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .opacity(0.75)
                    .child(super::format_distance(s.captured_at)),
                super::t_with(
                    "captured_on",
                    &[("date", super::format_date_time(s.captured_at).into())],
                ),
            ))
    });
    let el = div()
        .relative()
        .w(px(w))
        .flex()
        .flex_col()
        .when(variant == CardVariant::Profile, |d| {
            d.rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::BACKGROUND))
                .overflow_hidden()
        })
        .child(button)
        .children(badge)
        .child(stats_el)
        .children(overlay)
        .children(details)
        .into_any_element();
    (el, media.animating)
}

/// .screenshot-grid: auto-fill columns at least `min` wide, 12px apart:
/// (columns, card width).
pub fn grid_columns(width: f32, min: f32) -> (usize, f32) {
    let cols = (((width + 12.0) / (min + 12.0)).floor() as usize).max(1);
    let w = (width - 12.0 * (cols as f32 - 1.0)) / cols as f32;
    (cols, w)
}

// ---- the local tile --------------------------------------------------------------

/// The 22px spinner (a white .25 ring with its top white, 0.8s a turn).
pub fn ring_spinner(window: &mut Window) -> AnyElement {
    window.request_animation_frame();
    let turn = (crate::app::now_ms() % 800) as f32 / 800.0 * std::f32::consts::TAU;
    div()
        .relative()
        .size(px(22.))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(white(0.25))
        .child(
            svg()
                .absolute()
                .top(px(-2.))
                .left(px(-2.))
                .path(icon("ring-arc-22"))
                .size(px(22.))
                .text_color(hex(0xffffff))
                .with_transformation(gpui::Transformation::rotate(gpui::radians(turn))),
        )
        .into_any_element()
}

/// The local tile: the preview (dimmed while uploading, with the
/// spinner and the progress), "Upload failed", and the delete button in the
/// bottom right (with its tooltip) until it uploads.
#[allow(clippy::too_many_arguments)]
pub fn local_tile(
    h: &mut Hub,
    hcx: &mut Context<Hub>,
    s: &LocalScreenshot,
    w: f32,
    card: bool,
    open: LocalFn,
    now: Instant,
    window: &mut Window,
) -> AnyElement {
    let radius = if card { 8.0 } else { 6.0 };
    let status = h.upload_status(s);
    let uploading = status.is_some();
    let upload_failed = !uploading && s.state == "failed";
    let can_delete = !uploading && s.state != "uploaded";
    let busy = h.is_local_busy(&s.client_id);
    let path = s.preview_path.clone().unwrap_or_else(|| s.path.clone());
    let pic = h.picture(&format!("local:{path}"), device(w), now, hcx);
    let group = SharedString::from(format!("local-tile-{}", s.client_id));
    let screenshot = s.clone();
    let mut media = div()
        .id(ElementId::Name(
            format!("local-media-{}", s.client_id).into(),
        ))
        .group(group.clone())
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.04))
        .overflow_hidden()
        .cursor_pointer()
        .on_click(move |_, window, cx| open(&screenshot, window, cx));
    if pic.failed {
        media = media.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("image"))
                        .size(px(20.))
                        .text_color(hex(theme::BODY)),
                ),
        );
    } else {
        if let Some(image) = pic.image.clone() {
            media = media.child(
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius - 1.0))
                    .object_fit(ObjectFit::Cover)
                    .when(pic.fade < 0.999, |d| d.opacity(ease(pic.fade))),
            );
        }
        // brightness .75 on hover, .45 while uploading
        media = media.child(veil(
            ElementId::Name(format!("local-veil-{}", s.client_id).into()),
            group,
            if uploading { 0.55 } else { 0.0 },
            if uploading { 0.55 } else { 0.25 },
            radius - 1.0,
        ));
    }
    let label = status.map(|(state, progress)| {
        if state == "queued" {
            crate::app::tr("screenshots_capture.queued")
        } else {
            let percent = (progress.clamp(0.0, 1.0) * 100.0).round() as i64;
            crate::app::tr_with(
                "screenshots_capture.uploading",
                &[("progress", percent.to_string().into())],
            )
        }
    });
    let delete = can_delete.then(|| {
        let screenshot = s.clone();
        let tip_owner = format!("local-delete-{}", s.client_id);
        let button = div()
            .id(ElementId::Name(tip_owner.clone().into()))
            .size(px(26.))
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .border_1()
            .border_color(white(0.12))
            .bg(black(0.55))
            .backdrop_blur(px(8.))
            .transitions(|tr| tr.bg(millis(FAST_MS as u64).with_easing(ease)))
            .when(busy, |d| d.opacity(theme::DISABLED_OPACITY))
            .when(!busy, |d| {
                d.cursor_pointer()
                    .hover(|st| st.bg(hex(theme::DANGER)))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        hub::request_local_delete(&screenshot, cx);
                    })
            })
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                svg()
                    .path(icon("trash-14"))
                    .size(px(14.))
                    .text_color(hex(0xffffff)),
            );
        crate::components::tooltip::attach(
            button,
            tip_owner,
            t("delete_screenshot"),
            crate::components::tooltip::Place::Top,
        )
    });
    div()
        .relative()
        .w(px(w))
        .h(px(w * 9.0 / 16.0))
        .child(media)
        .children(label.map(|label| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(0xffffff))
                .child(ring_spinner(window))
                .child(label)
        }))
        .when(upload_failed, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(px(6.))
                    .px(px(8.))
                    .py(px(2.))
                    .rounded_full()
                    .border_1()
                    .border_color(white(0.2))
                    .bg(theme::with_alpha(hex(theme::DANGER), 0.85))
                    .backdrop_blur(px(8.))
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(px(16.))
                    .text_color(hex(0xffffff))
                    .child(crate::app::tr("screenshots_capture.upload_failed")),
            )
        })
        .children(delete.map(|d| {
            div()
                .absolute()
                .right(px(6.))
                .bottom(px(6.))
                .flex()
                .gap(px(4.))
                .child(d)
        }))
        .into_any_element()
}

// ---- the hotkey tip --------------------------------------------------------------

/// "Press <kbd>F10</kbd> while playing…": the words flow around the key cap
/// like inline text (centered, 1.6 line height).
pub fn hotkey_tip(size: f32, centered: bool) -> Div {
    let hotkey = hydra_core::screenshots::preferences::format_hotkey(&super::preferences().hotkey);
    let text = t_with_raw("no_screenshots_hotkey_tip", &hotkey);
    let line = (size * 1.6).round();
    let (before, rest) = text.split_once("<0>").unwrap_or((text.as_str(), ""));
    let (inside, after) = rest.split_once("</0>").unwrap_or((rest, ""));
    let words = |part: &str| -> Vec<AnyElement> {
        part.split(' ')
            .filter(|w| !w.is_empty())
            .map(|w| div().child(w.to_string()).into_any_element())
            .collect()
    };
    let kbd = div()
        .mx(px(4.))
        .px(px(8.))
        .py(px(1.))
        .border_1()
        .border_b_2()
        .border_color(white(0.2))
        .rounded(px(4.))
        .bg(white(0.06))
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(16.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(inside.to_string());
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .when(centered, |d| d.justify_center())
        .gap_x(px(size * 0.26))
        .text_size(px(size))
        .line_height(px(line))
        .children(words(before))
        .child(kbd)
        .children(words(after))
}

fn t_with_raw(key: &str, hotkey: &str) -> String {
    crate::app::tr_with_string(
        &format!("screenshots.{key}"),
        &[("hotkey", hotkey.to_string().into())],
    )
}

// ---- the segmented toggle ------------------------------------------------------------

/// screenshot-segmented-toggle: 2px inside a 1px border (radius 8, white
/// .03), options 30px tall, 0 12px, radius 6, 13px medium; the active one
/// white .1 and $muted-color, the others $subtle-color ($body on hover),
/// 0.15s.
pub fn segmented<T: Copy + PartialEq + 'static>(
    id: &str,
    value: T,
    options: Vec<(T, SharedString, Option<&'static str>)>,
    on_change: Rc<dyn Fn(T, &mut Window, &mut App)>,
) -> Div {
    segmented_sized(id, value, options, on_change, false)
}

/// .screenshot-comments__sort: 26px options, 0 8px, 12px text.
pub fn segmented_small<T: Copy + PartialEq + 'static>(
    id: &str,
    value: T,
    options: Vec<(T, SharedString, Option<&'static str>)>,
    on_change: Rc<dyn Fn(T, &mut Window, &mut App)>,
) -> Div {
    segmented_sized(id, value, options, on_change, true)
}

fn segmented_sized<T: Copy + PartialEq + 'static>(
    id: &str,
    value: T,
    options: Vec<(T, SharedString, Option<&'static str>)>,
    on_change: Rc<dyn Fn(T, &mut Window, &mut App)>,
    small: bool,
) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .border_1()
        .border_color(theme::border())
        .rounded(px(8.))
        .bg(white(0.03))
        .children(
            options
                .into_iter()
                .enumerate()
                .map(|(i, (option, label, glyph))| {
                    let active = option == value;
                    let on_change = on_change.clone();
                    let color = if active {
                        hex(theme::MUTED)
                    } else {
                        hex(theme::SUBTLE)
                    };
                    let group = SharedString::from(format!("{id}-{i}"));
                    div()
                        .id(ElementId::Name(format!("{id}-{i}").into()))
                        .group(group.clone())
                        .h(px(if small { 26. } else { 30. }))
                        .px(px(if small { 8. } else { 12. }))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .rounded(px(6.))
                        .bg(if active { white(0.1) } else { white(0.0) })
                        .text_size(px(if small {
                            theme::SMALL_SIZE
                        } else {
                            theme::HINT_SIZE
                        }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .cursor_pointer()
                        .transitions(|tr| {
                            tr.bg(millis(FAST_MS as u64).with_easing(ease))
                                .text_color(millis(FAST_MS as u64).with_easing(ease))
                        })
                        .when(!active, |d| d.hover(|st| st.text_color(hex(theme::BODY))))
                        .on_click(move |_, window, cx| {
                            if !active {
                                on_change(option, window, cx);
                            }
                        })
                        .children(glyph.map(|g| {
                            svg()
                                .path(icon(g))
                                .size(px(14.))
                                .flex_none()
                                .text_color(color)
                                .when(!active, |d| {
                                    d.group_hover(group.clone(), |st| {
                                        st.text_color(hex(theme::BODY))
                                    })
                                })
                        }))
                        .child(label)
                }),
        )
}
