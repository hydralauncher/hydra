use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, Corners, EntityId, ImagePlacement, IntoElement,
    MovableImage, Pixels, RenderImage, Styled, Window, canvas, px,
};

use crate::pace::DECORATIVE;
use crate::services::covered;

const SLACK: Duration = Duration::from_millis(3);

type Motion = Box<dyn Fn() -> ImagePlacement>;

struct Moving {
    image: MovableImage,
    motion: Motion,
}

thread_local! {
    static MOVING: RefCell<Vec<Moving>> = const { RefCell::new(Vec::new()) };
    static IS_WAITING: Cell<bool> = const { Cell::new(false) };
    static MOVED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn begin_draw() {
    MOVING.take();
}

pub fn moving(
    image: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) -> Arc<RenderImage> + 'static,
    is_round: bool,
    motion: impl Fn() -> ImagePlacement + 'static,
    window: &Window,
) -> gpui::Canvas<()> {
    let view = window.current_view();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let image = image(bounds, window, cx);
            let radius = if is_round {
                bounds.size.height / 2.
            } else {
                px(0.)
            };
            let painted =
                window.paint_movable_image(bounds, Corners::all(radius), image, &motion());
            let Ok(Some(image)) = painted else {
                return;
            };
            if crate::big_picture::dev::frozen() {
                return;
            }
            MOVING.with_borrow_mut(|moving| {
                moving.push(Moving {
                    image,
                    motion: Box::new(motion),
                })
            });
            MOVED_AT.set(Some(Instant::now()));
            wait(view, window);
        },
    )
}

pub fn drifting(
    image: Arc<RenderImage>,
    motion: impl Fn() -> ImagePlacement + 'static,
    window: &Window,
) -> AnyElement {
    moving(|_, _, _| image, false, motion, window)
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element()
}

fn wait(view: EntityId, window: &Window) {
    if IS_WAITING.replace(true) {
        return;
    }
    window.on_next_frame(move |window, cx| {
        IS_WAITING.set(false);
        step(view, window, cx);
    });
}

fn step(view: EntityId, window: &mut Window, cx: &mut App) {
    let has_any = MOVING.with_borrow(|moving| !moving.is_empty());
    if !has_any || covered::is_covered(window) {
        return;
    }
    let now = Instant::now();
    let is_due = MOVED_AT
        .get()
        .is_none_or(|at| now.duration_since(at) + SLACK >= DECORATIVE);
    if is_due {
        let is_moved = MOVING.with_borrow_mut(|moving| {
            moving
                .iter_mut()
                .all(|moving| window.move_image(&mut moving.image, &(moving.motion)()))
        });
        if !is_moved {
            cx.notify(view);
            return;
        }
        MOVED_AT.set(Some(now));
    }
    wait(view, window);
}

pub fn shine(image: Arc<RenderImage>, track: f32, is_round: bool, window: &Window) -> AnyElement {
    let w = track * 0.62;
    let motion = move || {
        let ease = |t: f32| crate::theme::cubic_bezier(0.4, 0., 0.2, 1., t);
        let p = ((crate::big_picture::motion::clock_ms() % 1700.) / 1700.) as f32;
        let opacity = if p < 0.14 {
            0.5 * ease(p / 0.14)
        } else if p < 0.82 {
            0.5
        } else {
            0.5 * (1. - ease((p - 0.82) / 0.18))
        };
        ImagePlacement {
            offset: gpui::point(px(-w + 2.62 * w * ease(p)), px(0.)),
            opacity,
            ..Default::default()
        }
    };
    moving(|_, _, _| image, is_round, motion, window)
        .absolute()
        .top_0()
        .left_0()
        .w(px(w))
        .h(px(4.))
        .into_any_element()
}
