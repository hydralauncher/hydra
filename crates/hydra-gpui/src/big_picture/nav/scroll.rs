//! The animated scrolling (180 ms, ease-out cubic, one animation per
//! container, a new one cancels the running one) for the requests the
//! auto-scroll bridge computes when the focus moves.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use gpui::{App, Window, point, px};
use hydra_bp_nav::auto_scroll::{ScrollOffsets, ScrollRequest, animated_scroll_position};

use super::with;

/// The fallback container: the window itself, which never scrolls in Big
/// Picture.
pub const WINDOW_CONTAINER: &str = "#window";

struct Animation {
    from: ScrollOffsets,
    target: ScrollOffsets,
    started: Instant,
}

thread_local! {
    /// The running animation of each container.
    static ANIMATIONS: RefCell<HashMap<String, Animation>> = RefCell::new(HashMap::new());
}

pub(super) fn reset() {
    ANIMATIONS.with(|a| a.borrow_mut().clear());
}

fn offsets(container: &str) -> Option<ScrollOffsets> {
    with(|nav| {
        nav.scrolls.get(container).map(|entry| {
            let offset = entry.handle.offset();
            ScrollOffsets {
                left: -(f32::from(offset.x) as f64),
                top: -(f32::from(offset.y) as f64),
            }
        })
    })
}

fn apply(container: &str, to: ScrollOffsets) {
    with(|nav| {
        if let Some(entry) = nav.scrolls.get(container) {
            entry
                .handle
                // whole-pixel scroll offsets: a top of 543.725 lands on
                // 544
                .set_offset(point(
                    px(-(to.left.round() as f32)),
                    px(-(to.top.round() as f32)),
                ));
        }
    });
}

/// Animates `container` to `target`, from where it is now.
pub fn animate(container: &str, target: ScrollOffsets, window: &mut Window) {
    cancel(container);
    let Some(from) = offsets(container) else {
        return;
    };
    if target.left - from.left == 0.0 && target.top - from.top == 0.0 {
        return;
    }
    ANIMATIONS.with(|a| {
        a.borrow_mut().insert(
            container.to_string(),
            Animation {
                from,
                target,
                started: Instant::now(),
            },
        )
    });
    window.request_animation_frame();
}

/// Stops the container's running animation.
pub fn cancel(container: &str) {
    ANIMATIONS.with(|a| a.borrow_mut().remove(container));
}

/// The requests of one focus change, started in order.
pub(super) fn start(requests: Vec<ScrollRequest>, window: &mut Window, _cx: &mut App) {
    for request in requests {
        if request.container_id == WINDOW_CONTAINER {
            continue;
        }
        animate(&request.container_id, request.target, window);
    }
    tick(window);
}

/// One frame's step of every running animation.
fn tick(window: &mut Window) {
    let steps: Vec<(String, ScrollOffsets, bool)> = ANIMATIONS.with(|a| {
        a.borrow()
            .iter()
            .map(|(container, animation)| {
                let elapsed = animation.started.elapsed().as_secs_f64() * 1000.0;
                let (position, finished) =
                    animated_scroll_position(animation.from, animation.target, elapsed);
                (container.clone(), position, finished)
            })
            .collect()
    });
    if steps.is_empty() {
        return;
    }
    for (container, position, finished) in steps {
        apply(&container, position);
        if finished {
            cancel(&container);
        }
    }
    // the scrolled content is laid out with the new offset on the next frame
    window.request_animation_frame();
}
