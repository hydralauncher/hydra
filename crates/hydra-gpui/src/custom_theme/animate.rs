//! A theme's `animation` on an element. GPUI drives one linear pass over
//! the animation's duration (its delay, iteration count and direction as
//! a [`gpui::Motion`]); each frame interpolates the theme's keyframes,
//! easing every segment with its timing function as CSS does.
//!
//! A property a keyframe leaves out is interpolated between the keyframes
//! that set it. Before the first and after the last, CSS uses the
//! element's own value: the theme's style for the element ([`Own`]), else
//! the nearest keyframe's value is held (Hydra's native values aren't
//! exposed).

use std::time::Duration;

use gpui::{
    AnimationExt, AnyElement, Corners, ElementId, IntoElement, ParentElement, Pixels, Styled, px,
};
use hydra_theme::BoxStyle;
use hydra_theme::animation::{Animation, Frame};
use hydra_theme::values::{Background, Color, Easing, Length, Shadow, TransformOp};

use super::{apply, paint};

/// Renders at most this often: decorations loop for as long as they show.
const MAX_FPS: f32 = 60.0;

/// The shortest span between keyframes, so two at one offset never divide
/// by zero.
const MIN_SPAN: f32 = 1e-6;

/// A CSS timing function at `x` (0 to 1).
pub fn ease(easing: Easing, x: f32) -> f32 {
    match easing {
        Easing::Linear => x,
        Easing::CubicBezier(x1, y1, x2, y2) => crate::theme::cubic_bezier(x1, y1, x2, y2, x),
        Easing::Steps(n, start) => {
            let n = n as f32;
            let step = if start {
                (x * n).ceil()
            } else {
                (x * n).floor()
            };
            (step / n).clamp(0.0, 1.0)
        }
    }
}

/// The element's own values, which keyframes without a 0% / 100% frame
/// ease from / to: the theme's style for it.
#[derive(Clone)]
pub struct Own {
    opacity: Option<f32>,
    background: Option<Color>,
    border_color: Option<Color>,
    color: Option<Color>,
    shadows: Option<Vec<Shadow>>,
    inset: [Option<Length>; 4],
    width: Option<Length>,
    height: Option<Length>,
}

impl Own {
    /// `style`'s values.
    pub fn of(style: &BoxStyle) -> Self {
        Self {
            opacity: style.opacity,
            background: style.background.as_ref().and_then(|b| b.color),
            border_color: style.border_color.iter().flatten().next().copied(),
            color: style.color,
            shadows: style.shadows.clone(),
            inset: style.inset,
            width: style.width,
            height: style.height,
        }
    }
}

/// `property`'s value at `t` from the frames that set it. CSS fills a
/// missing 0% / 100% frame with the element's own value: `own`, which the
/// frames ease from / to; unknown (None), the nearest frame's value holds,
/// so a property set only in a middle frame still shows.
fn track<T: Clone>(
    anim: &Animation,
    t: f32,
    get: impl Fn(&Frame) -> Option<T>,
    lerp: impl Fn(&T, &T, f32) -> T,
    own: Option<T>,
) -> Option<T> {
    let mut prev: Option<(f32, T, Easing)> = None;
    for frame in &anim.frames {
        let Some(value) = get(frame) else { continue };
        if frame.offset >= t {
            return match prev {
                // before the first frame that sets it: from the own value
                None if frame.offset > 0.0 => {
                    let Some(own) = own else { return Some(value) };
                    let span = frame.offset.max(MIN_SPAN);
                    Some(lerp(
                        &own,
                        &value,
                        ease(anim.easing, (t / span).clamp(0.0, 1.0)),
                    ))
                }
                None => Some(value),
                Some((at, from, easing)) => {
                    let span = (frame.offset - at).max(MIN_SPAN);
                    Some(lerp(
                        &from,
                        &value,
                        ease(easing, ((t - at) / span).clamp(0.0, 1.0)),
                    ))
                }
            };
        }
        prev = Some((frame.offset, value, frame.easing.unwrap_or(anim.easing)));
    }
    let (at, from, easing) = prev?;
    if at >= 1.0 {
        return Some(from);
    }
    // after the last frame that sets it: to the own value
    let Some(own) = own else { return Some(from) };
    let span = (1.0 - at).max(MIN_SPAN);
    Some(lerp(
        &from,
        &own,
        ease(easing, ((t - at) / span).clamp(0.0, 1.0)),
    ))
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn mix_color(a: &Color, b: &Color, k: f32) -> Color {
    Color {
        r: mix(a.r, b.r, k),
        g: mix(a.g, b.g, k),
        b: mix(a.b, b.b, k),
        a: mix(a.a, b.a, k),
    }
}

fn mix_length(a: &Length, b: &Length, k: f32) -> Length {
    match (a, b) {
        (Length::Px(x), Length::Px(y)) => Length::Px(mix(*x, *y, k)),
        (Length::Percent(x), Length::Percent(y)) => Length::Percent(mix(*x, *y, k)),
        // different units step halfway
        _ => {
            if k < 0.5 {
                *a
            } else {
                *b
            }
        }
    }
}

fn mix_shadows(a: &[Shadow], b: &[Shadow], k: f32) -> Vec<Shadow> {
    if a.len() != b.len() {
        return if k < 0.5 { a.to_vec() } else { b.to_vec() };
    }
    a.iter()
        .zip(b)
        .map(|(a, b)| Shadow {
            inset: a.inset,
            x: mix(a.x, b.x, k),
            y: mix(a.y, b.y, k),
            blur: mix(a.blur, b.blur, k),
            spread: mix(a.spread, b.spread, k),
            color: match (a.color, b.color) {
                (Some(x), Some(y)) => Some(mix_color(&x, &y, k)),
                (x, y) => x.or(y),
            },
        })
        .collect()
}

/// A transform list as translate, uniform scale and rotation (applied in
/// that order, as `translate() rotate() scale()`).
#[derive(Clone, Copy)]
struct Parts {
    x: f32,
    y: f32,
    scale: f32,
    rotate: f32,
}

fn parts(ops: &[TransformOp]) -> Parts {
    let mut p = Parts {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotate: 0.0,
    };
    for op in ops {
        match *op {
            TransformOp::Translate(x, y) => {
                p.x += x;
                p.y += y;
            }
            TransformOp::Scale(x, y) if x.abs() < 1e-3 || y.abs() < 1e-3 => p.scale = 0.0,
            TransformOp::Scale(x, y) => p.scale *= (x + y) / 2.0,
            TransformOp::Rotate(deg) => p.rotate += deg,
        }
    }
    p
}

fn transform(p: Parts) -> gpui::ElementTransform {
    gpui::ElementTransform::scale(1.0)
        .then_translate(px(p.x), px(p.y))
        .then_rotate(gpui::radians(p.rotate.to_radians()))
        .then_scale(p.scale.max(0.0))
        .origin(gpui::relative(0.5), gpui::relative(0.5))
}

/// The element with the animation's values at `t`.
fn frame<E: Styled + ParentElement>(
    mut el: E,
    anim: &Animation,
    own: &Own,
    t: f32,
    layer: Option<&(Background, Corners<Pixels>)>,
) -> E {
    if let Some(v) = track(
        anim,
        t,
        |f| f.opacity,
        |a, b, k| mix(*a, *b, k),
        Some(own.opacity.unwrap_or(1.0)),
    ) {
        el = el.opacity(v.clamp(0.0, 1.0));
    }
    if let Some(p) = track(
        anim,
        t,
        |f| f.transform.as_deref().map(parts),
        |a, b, k| Parts {
            x: mix(a.x, b.x, k),
            y: mix(a.y, b.y, k),
            scale: mix(a.scale, b.scale, k),
            rotate: mix(a.rotate, b.rotate, k),
        },
        Some(parts(&[])),
    ) {
        el = el.transform(transform(p));
    }
    if let Some(c) = track(anim, t, |f| f.background, mix_color, own.background) {
        el = el.bg(apply::rgba(c));
    }
    if let Some(c) = track(anim, t, |f| f.border_color, mix_color, own.border_color) {
        el = el.border_color(apply::rgba(c));
    }
    if let Some(c) = track(anim, t, |f| f.color, mix_color, own.color) {
        el = el.text_color(apply::rgba(c));
    }
    if let Some(list) = track(
        anim,
        t,
        |f| f.shadows.clone(),
        |a, b, k| mix_shadows(a, b, k),
        own.shadows.clone(),
    ) {
        el = el.shadow(apply::box_shadows(&list));
    }
    {
        let s = el.style();
        let len = |l: Length| gpui::Length::Definite(apply::definite(l));
        for (i, side) in [
            &mut s.inset.top,
            &mut s.inset.right,
            &mut s.inset.bottom,
            &mut s.inset.left,
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(l) = track(anim, t, |f| f.inset[i], mix_length, own.inset[i]) {
                *side = Some(len(l));
            }
        }
        if let Some(l) = track(anim, t, |f| f.width, mix_length, own.width) {
            s.size.width = Some(len(l));
        }
        if let Some(l) = track(anim, t, |f| f.height, mix_length, own.height) {
            s.size.height = Some(len(l));
        }
    }
    if let Some((bg, radii)) = layer {
        let mut bg = bg.clone();
        if let Some(list) = track(
            anim,
            t,
            |f| f.background_position.clone(),
            |a, b, k| {
                let axis = |x: &Option<Length>, y: &Option<Length>| match (x, y) {
                    (Some(x), Some(y)) => Some(mix_length(x, y, k)),
                    (x, y) => x.or(*y),
                };
                (0..a.len().max(b.len()))
                    .map(|i| {
                        let (ax, ay) = a.get(i).copied().unwrap_or((None, None));
                        let (bx, by) = b.get(i).copied().unwrap_or((None, None));
                        (axis(&ax, &bx), axis(&ay, &by))
                    })
                    .collect::<Vec<_>>()
            },
            // the layers' own positions
            Some(
                bg.layers
                    .iter()
                    .map(|l| (Some(l.position.0), Some(l.position.1)))
                    .collect(),
            ),
        ) {
            for (layer, (x, y)) in bg.layers.iter_mut().zip(list) {
                if let Some(x) = x {
                    layer.position.0 = x;
                }
                if let Some(y) = y {
                    layer.position.1 = y;
                }
            }
        }
        el = el.child(paint::layer(bg, *radii));
    }
    el
}

/// `el` running `anim`. `own`: the element's theme style, the values
/// missing endpoint frames ease from / to. `layer`: a background drawn on
/// every frame (its position animated), for an element whose keyframes
/// pan it.
pub fn animated<E>(
    el: E,
    anim: Animation,
    own: Own,
    id: impl Into<ElementId>,
    layer: Option<(Background, Corners<Pixels>)>,
) -> AnyElement
where
    E: IntoElement + Styled + ParentElement + 'static,
{
    // never panics: a time out of Duration's range (or NaN) rests
    let secs = |ms: f32| Duration::try_from_secs_f32(ms.max(0.0) / 1000.0).unwrap_or_default();
    let mut motion = gpui::Motion::new(secs(anim.duration_ms)).with_delay(secs(anim.delay_ms));
    if anim.alternate {
        motion = motion.alternate();
    }
    motion = match anim.iterations {
        None => motion.repeat_forever(),
        Some(n) => motion.iterations((n.ceil() as u32).max(1)),
    };
    let reverse = anim.reverse;
    el.with_animation(
        id,
        gpui::Animation::new(motion).with_max_fps(MAX_FPS),
        move |el, delta| {
            let t = if reverse { 1.0 - delta } else { delta };
            frame(el, &anim, &own, t, layer.as_ref())
        },
    )
    .into_any_element()
}
