//! The game page's description region: the sections of
//! `hydra_bp_data::description` laid out with Big Picture's base styles
//! (no margins on headings and `p`, `ul` without bullets or padding), `p`
//! at 16px with 12px margins, pictures full width with a 5px radius and
//! 12px margins, text at `rgba(255,255,255,.8)`. Margins collapse between
//! siblings and through a block's first and last child; each section's
//! content is a `flow-root` (no collapse out of it).
//!
//! The region scrolls with the stick ([`DescriptionScroll`]: the page
//! scrolls by steps, the bottom entry and the body's focus effects).
//! Animated pictures (GIF / WebP / APNG) play through `anim_image`
//! (`art::animated`).
//!
//! A video (muted, inline) shows its poster, then plays through the main
//! window's description clips (`game::desc_clip::DescClips`, hydra-media's
//! `Clip`) while at least half of it is inside the page's scroll box (it
//! pauses otherwise), full width with its 5px corners.

use std::time::Instant;

use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, ImageSource, IntoElement, ObjectFit,
    ParentElement, ScrollHandle, SharedString, Styled, StyledImage, StyledText, Window, div, img,
    prelude::*, px,
};
use hydra_bp_data::description::{Inline, Node, collapse_line};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::super::library::art::{self, Made};
use crate::big_picture::components::outline;
use crate::big_picture::nav::{self, elements::FocusItem, elements::Group, layout as nav_ids};
use crate::big_picture::theme;
use crate::theme::white;

pub const REGION_ID: &str = "game-description";
pub const BODY_ID: &str = "game-description-body";
pub const BOTTOM_ENTRY_ID: &str = "game-description-bottom-entry";

/// The scroll step, the edge tolerance, the focus entry margin and the
/// scroll's duration.
const SCROLL_STEP: f32 = 180.;
const EDGE_TOLERANCE: f32 = 4.;
const ENTRY_MARGIN: f32 = 32.;
const SCROLL_MS: f32 = 220.;

/// Where the focus was before it reached the body (the region it was in).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Came {
    #[default]
    Elsewhere,
    /// The comments' action rows or the similar games.
    Below,
    /// The game's sidebar or Big Picture's sidebar.
    Sidebar,
}

/// The description's scroll bounds, in the page scroller's content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub top: f32,
    pub bottom: f32,
    pub client: f32,
    pub max: f32,
    pub view_top: f32,
}

impl Bounds {
    /// The body as laid out last frame (at `layout_offset`), the page now.
    pub fn of(scroll: &ScrollHandle, layout_offset: f32) -> Option<Bounds> {
        let body = nav::item_bounds(BODY_ID)?;
        let page = scroll.bounds();
        if page.size.height <= px(0.) {
            return None;
        }
        let top = layout_offset + f32::from(body.origin.y) - f32::from(page.origin.y);
        Some(Bounds {
            top,
            bottom: top + f32::from(body.size.height),
            client: f32::from(page.size.height),
            max: f32::from(scroll.max_offset().y).max(0.),
            view_top: -f32::from(scroll.offset().y),
        })
    }

    fn view_bottom(&self) -> f32 {
        self.view_top + self.client
    }

    /// At least half of the body is inside the page's viewport.
    pub fn visible_enough_for_return(&self) -> bool {
        let height = self.bottom - self.top;
        if height <= 0. {
            return false;
        }
        let visible = (self.bottom.min(self.view_bottom()) - self.top.max(self.view_top)).max(0.);
        visible / height >= 0.5
    }

    /// The top that shows the description's end `ENTRY_MARGIN` above the
    /// page's bottom.
    fn bottom_entry(&self) -> f32 {
        (self.bottom - self.client + ENTRY_MARGIN)
            .max(0.)
            .min(self.max)
    }
}

/// The description's scrolling: the page scrolls by steps (220 ms
/// ease-out cubic, its own animation; one at a time), the bottom entry's
/// jump, and the body's focus effect.
#[derive(Default)]
pub struct DescriptionScroll {
    animation: Option<(Instant, f32, f32)>,
    /// The next body focus keeps the description's scroll.
    preserve: bool,
    came: Came,
    /// The body's effect scrolls on the next frame: to this top, from
    /// wherever the page is then.
    pending: Option<f32>,
    /// The body's effect runs once more on the next frame: the focus change
    /// re-registers items, and the second run finds the previous focus
    /// already the body (the description's own region) and the preserve flag
    /// spent, so it scrolls to the description's top less the margin: up from
    /// the similar games to the bottom entry lands the page at `top - 32`, not
    /// at the bottom entry.
    rerun: bool,
}

impl DescriptionScroll {
    /// Scrolls the page by `delta`: false when the page can't move.
    pub fn scroll_by(&mut self, delta: f32, scroll: &ScrollHandle, window: &mut Window) -> bool {
        let max = f32::from(scroll.max_offset().y).max(0.);
        let now = -f32::from(scroll.offset().y);
        let next = (now + delta).min(max).max(0.);
        if next == now {
            return false;
        }
        self.animation = Some((Instant::now(), now, next));
        // (also called from input handlers: a refresh, not an animation
        // frame; `drive` asks for those)
        window.refresh();
        true
    }

    /// The focus moved (`previous` to `current`): the page's three effects.
    pub fn focus_changed(
        &mut self,
        current: Option<&str>,
        came: Came,
        bounds: Option<Bounds>,
        scroll: &ScrollHandle,
        window: &mut Window,
    ) {
        if current != Some(BODY_ID) {
            self.animation = None;
            self.pending = None;
            if current.is_some() {
                self.came = came;
            }
        }
        let Some(bounds) = bounds else {
            return;
        };
        if current == Some(BOTTOM_ENTRY_ID) {
            // at once, then the body takes the focus on the next frame
            self.preserve = true;
            scroll.set_offset(gpui::point(px(0.), px(-bounds.bottom_entry().round())));
            window.on_next_frame(|window, _| {
                nav::set_focus(BODY_ID, window);
            });
            return;
        }
        if current != Some(BODY_ID) {
            return;
        }
        self.rerun = true;
        window.refresh();
        if std::mem::take(&mut self.preserve) || self.came == Came::Sidebar {
            return;
        }
        let target = match self.came {
            Came::Below => bounds.bottom_entry(),
            _ => (bounds.top - ENTRY_MARGIN).max(0.).min(bounds.max),
        };
        self.pending = Some(target);
        window.refresh();
    }

    /// Each render, before the page is laid out: the body effect's second
    /// run, its pending scroll and the running animation.
    pub fn drive(
        &mut self,
        body_focused: bool,
        bounds: Option<Bounds>,
        scroll: &ScrollHandle,
        window: &mut Window,
    ) {
        if std::mem::take(&mut self.rerun)
            && body_focused
            && let Some(bounds) = bounds
        {
            self.pending = Some((bounds.top - ENTRY_MARGIN).max(0.).min(bounds.max));
        }
        if let Some(target) = self.pending.take() {
            let now = -f32::from(scroll.offset().y);
            self.scroll_by(target - now, scroll, window);
        }
        let Some((started, from, to)) = self.animation else {
            return;
        };
        let t = (started.elapsed().as_secs_f32() * 1000. / SCROLL_MS).min(1.);
        let eased = 1. - (1. - t).powi(3);
        // whole-pixel scroll tops
        let top = (from + (to - from) * eased).round();
        scroll.set_offset(gpui::point(px(0.), px(-top)));
        if t < 1. {
            window.request_animation_frame();
        } else {
            self.animation = None;
        }
    }
}

/// The body's up / down while it has the focus: a step of the page while
/// the description's edge that way is hidden (`true`), else nothing
/// (`false`: the caller leaves for its target).
pub fn step(
    scroll_state: &mut DescriptionScroll,
    bounds: Option<Bounds>,
    down: bool,
    scroll: &ScrollHandle,
    window: &mut Window,
) -> bool {
    let Some(bounds) = bounds else {
        return false;
    };
    if down && bounds.view_bottom() < bounds.bottom - EDGE_TOLERANCE {
        scroll_state.scroll_by(SCROLL_STEP, scroll, window);
        return true;
    }
    if !down && bounds.view_top > bounds.top + EDGE_TOLERANCE {
        scroll_state.scroll_by(-SCROLL_STEP, scroll, window);
        return true;
    }
    false
}

/// Focuses a target: an item by id, a region by its entry, nothing for a
/// block. True when the focus landed.
pub fn focus_target(target: &FocusOverrideTarget, window: &mut Window) -> bool {
    match target {
        FocusOverrideTarget::Item { item_id } => nav::set_focus(item_id, window).is_some(),
        FocusOverrideTarget::Region {
            region_id,
            entry_direction,
            prefer_remembered_focus,
            ..
        } => nav::set_focus_region(
            region_id,
            entry_direction.unwrap_or(FocusDirection::Right),
            *prefer_remembered_focus,
            window,
        )
        .is_some(),
        FocusOverrideTarget::Block => false,
    }
}

/// A laid-out node: the element and its collapsing margins.
struct Laid {
    el: AnyElement,
    top: f32,
    bottom: f32,
}

struct Ctx<'a> {
    width: f32,
    scale: f32,
    window: &'a mut Window,
    clips: &'a mut crate::game::desc_clip::DescClips,
    host: gpui::WeakEntity<crate::big_picture::app::BigPicture>,
}

pub fn render(
    sections: &[Vec<Node>],
    width: f32,
    right: FocusOverrideTarget,
    clips: &mut crate::game::desc_clip::DescClips,
    host: gpui::WeakEntity<crate::big_picture::app::BigPicture>,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let mut cx = Ctx {
        width,
        scale,
        window,
        clips,
        host,
    };
    let blocks: Vec<AnyElement> = sections
        .iter()
        .map(|nodes| {
            // each section's content: flow-root
            let (children, top, bottom) = stack(nodes, 14., &mut cx);
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .pt(px(top))
                        .pb(px(bottom))
                        .children(children),
                )
                .into_any_element()
        })
        .collect();
    let overrides = FocusOverrides::new()
        .with(
            FocusDirection::Left,
            nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME),
        )
        .with(FocusDirection::Right, right)
        .with(FocusDirection::Up, FocusOverrideTarget::Block)
        .with(FocusDirection::Down, FocusOverrideTarget::Block);
    let focus_visible = nav::is_focus_visible(BODY_ID);
    Group::vertical(REGION_ID).scope(|| {
        let body = FocusItem::new(BODY_ID)
            .navigation_overrides(overrides.clone())
            .suppress_auto_scroll(true)
            .wrap(
                div()
                    .id(BODY_ID)
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .min_w_0()
                    .rounded(px(12.))
                    .text_color(white(0.8))
                    .children(blocks)
                    .when(focus_visible, |d| d.child(outline(2., 4., 12., white(1.)))),
            );
        let bottom = FocusItem::new(BOTTOM_ENTRY_ID)
            .navigation_overrides(overrides)
            .suppress_auto_scroll(true)
            .wrap(
                div()
                    .id(BOTTOM_ENTRY_ID)
                    .size(px(1.))
                    .mt(px(-1.))
                    .opacity(0.),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .w_full()
            .min_w_0()
            .child(nav::elements::region_probe(REGION_ID))
            .child(body)
            .child(bottom)
            .into_any_element()
    })
}

/// Siblings in a block: their elements with the collapsed gaps between
/// them, and the first top / last bottom margins left to collapse further.
fn stack(nodes: &[Node], font: f32, cx: &mut Ctx) -> (Vec<AnyElement>, f32, f32) {
    let laid: Vec<Laid> = nodes.iter().filter_map(|n| node(n, font, cx)).collect();
    let mut out = Vec::new();
    let (mut first_top, mut last_bottom) = (0., 0.);
    let mut prev_bottom: Option<f32> = None;
    for item in laid {
        match prev_bottom {
            None => {
                first_top = item.top;
                out.push(item.el);
            }
            Some(bottom) => {
                out.push(
                    div()
                        .flex()
                        .flex_col()
                        .pt(px(bottom.max(item.top)))
                        .child(item.el)
                        .into_any_element(),
                );
            }
        }
        prev_bottom = Some(item.bottom);
        last_bottom = item.bottom;
    }
    (out, first_top, last_bottom)
}

/// (font size, bold, vertical margin in em) per tag, after the resets.
fn block_style(tag: &str, bb_tag: bool, font: f32) -> (f32, bool, f32, f32) {
    let (size, bold, margin) = match tag {
        "p" => (16., false, 12.),
        "h1" => (font * 2., true, 0.),
        "h2" => (font * 1.5, true, 0.),
        "h3" => (font * 1.17, true, 0.),
        "h4" => (font, true, 0.),
        "h5" => (font * 0.83, true, 0.),
        "h6" => (font * 0.67, true, 0.),
        "ol" | "blockquote" | "dl" | "figure" => (font, false, font),
        _ => (font, false, 0.),
    };
    let margin = if bb_tag { 0. } else { margin };
    // (font size, bold, margin top, margin bottom)
    (size, bold, margin, margin)
}

fn node(node: &Node, font: f32, cx: &mut Ctx) -> Option<Laid> {
    match node {
        Node::Inline(line) => Some(Laid {
            el: line_box(line, font, false),
            top: 0.,
            bottom: 0.,
        }),
        Node::Image { src } => Some(Laid {
            el: picture(src, cx),
            top: 12.,
            bottom: 12.,
        }),
        Node::Video { src, poster } => Some(Laid {
            el: video(src.as_deref(), poster.as_deref(), cx),
            top: 12.,
            bottom: 12.,
        }),
        Node::Rule => Some(Laid {
            // hr: 0.5em auto, a 1px inset border on both sides
            el: div()
                .w_full()
                .border_1()
                .border_color(crate::theme::rgba8(128, 128, 128, 1.))
                .into_any_element(),
            top: font * 0.5,
            bottom: font * 0.5,
        }),
        Node::Block {
            tag,
            bb_tag,
            children,
        } => {
            let (size, bold, top, bottom) = block_style(tag, *bb_tag, font);
            let ordered = tag == "ol";
            let (mut inner, first_top, last_bottom) = if ordered {
                (ordered_items(children, size, bold, cx), 0., 0.)
            } else {
                let children: Vec<Node> = children
                    .iter()
                    .map(|c| match c {
                        // a heading's line boxes are bold
                        Node::Inline(line) if bold => Node::Inline(embolden(line)),
                        other => other.clone(),
                    })
                    .collect();
                stack(&children, size, cx)
            };
            if inner.is_empty() {
                return None;
            }
            let indent = match tag.as_str() {
                "ol" => 40.,
                "blockquote" => 40.,
                _ => 0.,
            };
            let el = div()
                .flex()
                .flex_col()
                .min_w_0()
                .text_size(px(size))
                .line_height(theme::normal_line_height(size))
                .when(bold, |d| d.font_weight(FontWeight::BOLD))
                .pl(px(indent))
                .when(tag == "blockquote", |d| d.pr(px(40.)))
                .children(inner.drain(..))
                .into_any_element();
            // margins collapse through the first and last child
            Some(Laid {
                el,
                top: top.max(first_top),
                bottom: bottom.max(last_bottom),
            })
        }
    }
}

fn embolden(line: &[Inline]) -> Vec<Inline> {
    line.iter()
        .map(|i| match i {
            Inline::Text {
                text,
                italic,
                underline,
                href,
                ..
            } => Inline::Text {
                text: text.clone(),
                bold: true,
                italic: *italic,
                underline: *underline,
                href: href.clone(),
            },
            Inline::Break => Inline::Break,
        })
        .collect()
}

/// `ol > li`: decimal markers in the 40px padding.
fn ordered_items(children: &[Node], font: f32, bold: bool, cx: &mut Ctx) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let mut number = 0;
    for child in children {
        let Node::Block { tag, children, .. } = child else {
            if let Some(laid) = node(child, font, cx) {
                out.push(laid.el);
            }
            continue;
        };
        if tag != "li" {
            if let Some(laid) = node(child, font, cx) {
                out.push(laid.el);
            }
            continue;
        }
        number += 1;
        let (inner, _, _) = stack(children, font, cx);
        out.push(
            div()
                .relative()
                .flex()
                .flex_col()
                .child(
                    div()
                        .absolute()
                        .right_full()
                        .top_0()
                        .pr(px(font * 0.3))
                        .when(bold, |d| d.font_weight(FontWeight::BOLD))
                        .child(format!("{number}.")),
                )
                .children(inner)
                .into_any_element(),
        );
    }
    out
}

/// One line box: the runs with their weights, slants and underlines.
fn line_box(line: &[Inline], font: f32, bold: bool) -> AnyElement {
    let mut text = String::new();
    let mut runs: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    for item in collapse_line(line) {
        match item {
            Inline::Break => text.push('\n'),
            Inline::Text {
                text: t,
                bold: b,
                italic,
                underline,
                ..
            } => {
                let start = text.len();
                text.push_str(&t);
                let mut style = HighlightStyle::default();
                if b || bold {
                    style.font_weight = Some(FontWeight::BOLD);
                }
                if italic {
                    style.font_style = Some(FontStyle::Italic);
                }
                if underline {
                    style.underline = Some(gpui::UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    });
                }
                if style != HighlightStyle::default() {
                    runs.push((start..text.len(), style));
                }
            }
        }
    }
    let _ = font;
    div()
        .min_w_0()
        .child(StyledText::new(SharedString::from(text)).with_highlights(runs))
        .into_any_element()
}

/// A description video, full width, its height following: the poster
/// until the clip's first frame, then its frames; it plays while at least
/// half of it shows inside the page (and pauses otherwise).
fn video(src: Option<&str>, poster: Option<&str>, cx: &mut Ctx) -> AnyElement {
    let playing = src.and_then(|src| {
        let key = format!("bp-game-desc-video:{src}");
        cx.clips.frame(
            &key,
            src,
            cx.width,
            |_| crate::big_picture::window(),
            cx.host.clone(),
            |root| &mut root.pages.game.desc_clips,
        )
    });
    let (frame, playback) = match playing {
        Some((frame, playback)) => (frame, Some(playback)),
        None => (None, None),
    };
    let body = match frame {
        Some(image) => {
            let size = image.size(0);
            let aspect = size.width.0 as f32 / (size.height.0.max(1) as f32);
            img(ImageSource::Render(image))
                .w(px(cx.width))
                .h(px(cx.width / aspect.max(0.01)))
                .rounded(px(5.))
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        }
        None => match poster {
            Some(src) => picture(src, cx),
            None => div()
                .w_full()
                .h(px(cx.width * 150. / 300.))
                .rounded(px(5.))
                .into_any_element(),
        },
    };
    div()
        .relative()
        .w_full()
        .child(body)
        .children(playback.map(|playback| {
            // at least half inside the page's scroll box
            gpui::canvas(
                move |bounds: gpui::Bounds<gpui::Pixels>, window: &mut Window, _| {
                    let visible = window.content_mask().bounds.intersect(&bounds);
                    let area = |b: &gpui::Bounds<gpui::Pixels>| {
                        f32::from(b.size.width).max(0.) * f32::from(b.size.height).max(0.)
                    };
                    playback.set_on_screen(
                        area(&bounds) > 0. && area(&visible) / area(&bounds) >= 0.5,
                        window,
                    );
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
            .size_full()
        }))
        .into_any_element()
}

fn picture(src: &str, cx: &mut Ctx) -> AnyElement {
    let w = (cx.width * cx.scale).round() as u32;
    // a GIF / WebP / APNG plays
    if crate::images::is_animated_candidate(src) {
        let key = format!("bp-game-desc-anim:{w}:{src}");
        match art::animated(&key, src, move |frame| {
            crate::anim_image::fit_width(frame, w)
        }) {
            art::Animated::Playing(picture, (pw, ph)) => {
                let h = (ph as f32 * w as f32 / pw.max(1) as f32).round();
                return img(picture)
                    .w(px(w as f32 / cx.scale))
                    .h(px(h / cx.scale))
                    .rounded(px(5.))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element();
            }
            art::Animated::Loading => {
                cx.window.request_animation_frame();
                return div().w_full().into_any_element();
            }
            art::Animated::Still => {}
        }
    }
    let art = art::picture(&format!("bp-game-desc:{w}:{src}"), src, move |image| {
        let (iw, ih) = (image.width().max(1), image.height().max(1));
        let h = ((ih as f64) * (w as f64) / (iw as f64)).round().max(1.) as u32;
        Made::from(art::cover_fill(&image, w, h))
    });
    match art.ready() {
        Some((image, (pw, ph))) => img(ImageSource::Render(image))
            .w(px(pw as f32 / cx.scale))
            .h(px(ph as f32 / cx.scale))
            .rounded(px(5.))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
        // an image without its picture yet takes no height
        None => {
            if !art.is_failed() {
                cx.window.request_animation_frame();
            }
            div().w_full().into_any_element()
        }
    }
}
