//! Hover and press scales: the state eases the scale and `scaled` draws the
//! element through a scale transform around its center. Layout ignores the
//! transform, so neighbours don't move; hover and clicks follow the scaled
//! box.

use std::time::Instant;

use gpui::{
    App, Context, Div, ElementId, Entity, InteractiveElement, MouseButton, Stateful,
    StatefulInteractiveElement, Styled, Window,
};

use crate::theme::Tween;

#[derive(Clone, Copy)]
pub struct GrowSpec {
    /// the scale under the pointer (1.0: none)
    pub hover: f32,
    /// the scale while pressed (1.0: none)
    pub press: f32,
    pub ms: f32,
    pub easing: fn(f32) -> f32,
}

pub struct Grow {
    spec: GrowSpec,
    hovered: bool,
    pressed: bool,
    enabled: bool,
    scale: Tween,
    /// 0..1 toward the hover look (shadows that ease with the scale)
    hot: Tween,
}

impl Grow {
    fn target(&self) -> f32 {
        if !self.enabled {
            1.0
        } else if self.pressed {
            self.spec.press
        } else if self.hovered {
            self.spec.hover
        } else {
            1.0
        }
    }

    fn retarget(&mut self, cx: &mut Context<Self>) {
        let want = self.target();
        if self.scale.target() != want {
            self.scale.set(want, Instant::now());
            cx.notify();
        }
        let hot = if self.enabled && self.hovered {
            1.0
        } else {
            0.0
        };
        if self.hot.target() != hot {
            self.hot.set(hot, Instant::now());
            cx.notify();
        }
    }
}

/// The element `id`'s state and its scale now (requesting frames while it
/// eases). `enabled: false` keeps it at 1.
pub fn grow(
    id: impl Into<ElementId>,
    spec: GrowSpec,
    enabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> (f32, Entity<Grow>) {
    let state = window.use_keyed_state(id, cx, |_, _| Grow {
        spec,
        hovered: false,
        pressed: false,
        enabled,
        scale: Tween::new(1.0, spec.ms, spec.easing),
        hot: Tween::new(0.0, spec.ms, spec.easing),
    });
    let now = Instant::now();
    let (scale, running) = state.update(cx, |g, cx| {
        if g.enabled != enabled {
            g.enabled = enabled;
            g.retarget(cx);
        }
        (
            g.scale.value(now),
            g.scale.running(now) || g.hot.running(now),
        )
    });
    if running {
        window.request_animation_frame();
        crate::shell::animating();
    }
    (scale, state)
}

/// 0..1 toward the hover look, eased like the scale.
pub fn hover_mix(state: &Entity<Grow>, cx: &App) -> f32 {
    state.read(cx).hot.value(Instant::now())
}

/// The pointer's hover and press feed `state`.
pub fn track(el: Stateful<Div>, state: &Entity<Grow>) -> Stateful<Div> {
    let (hover, down, up) = (state.clone(), state.clone(), state.clone());
    el.on_hover(move |h, _, cx| {
        hover.update(cx, |g, cx| {
            g.hovered = *h;
            if !*h {
                g.pressed = false;
            }
            g.retarget(cx);
        });
    })
    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
        down.update(cx, |g, cx| {
            g.pressed = true;
            g.retarget(cx);
        });
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        up.update(cx, |g, cx| {
            g.pressed = false;
            g.retarget(cx);
        });
    })
}

/// `el` drawn at `scale` around its center.
pub fn scaled<E: Styled>(el: E, scale: f32) -> E {
    if (scale - 1.0).abs() > 0.0005 {
        el.transform(gpui::ElementTransform::scale(scale))
    } else {
        el
    }
}
