//! Frames for slow decorative motion, paced below the display's rate.
//!
//! GPUI draws the whole window for every frame a view asks for, so a shine
//! crossing a 40px strip at ~70 px/s drew the game page (its blurs
//! included) 144 to 240 times a second on fast monitors. Motion that slow
//! reads the same at 60 fps. A browser re-rasters only that layer; GPUI has
//! no layers, so these frames come at most once per interval instead, each
//! on a vsync. A frame the view draws for another reason (a trailer frame)
//! counts as one.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{AppContext, Context, EntityId, Task, Window};

/// 60 fps: the most decorative motion draws at.
pub const DECORATIVE: Duration = Duration::from_micros(16_667);

/// Vsync jitter. The check runs on vsyncs, so the time since the last frame
/// is a whole number of display frames: at 60 Hz the next one (16.7 ms)
/// counts, at 144 Hz the second (13.9 ms, 72 fps), at 240 Hz the fourth
/// (60 fps).
const SLACK: Duration = Duration::from_millis(3);

#[derive(Default)]
struct Paced {
    pending: bool,
    /// The vsync of the last frame that drew the motion.
    last: Option<Instant>,
    /// The vsync the check last ran on, and the last time the view drew the
    /// motion: a draw after a vsync belongs to that vsync's frame.
    checked: Option<Instant>,
    drawn: Option<Instant>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<EntityId, Paced>> = RefCell::new(HashMap::new());
}

#[derive(Default)]
pub struct Alarm(Option<(Instant, Task<()>)>);

impl Alarm {
    pub fn set<T: 'static>(&mut self, at: Option<Instant>, now: Instant, cx: &mut Context<T>) {
        let Some(at) = at.filter(|at| *at > now) else {
            self.0 = None;
            return;
        };
        if self
            .0
            .as_ref()
            .is_some_and(|(pending, _)| *pending > now && *pending <= at)
        {
            return;
        }
        let wait = at.duration_since(now);
        let task = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(wait).await;
            let _ = view.update(cx, |_, cx| cx.notify());
        });
        self.0 = Some((at, task));
    }
}

/// `request_animation_frame` for the view being drawn, but no sooner than
/// `interval` after the last frame that drew it.
pub fn request_frame(window: &mut Window, interval: Duration) {
    let view = window.current_view();
    let first = VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        // views gone (a game page left) stop asking: forget them
        if views.len() > 32 {
            let now = Instant::now();
            views.retain(|_, p| {
                p.pending
                    || p.drawn
                        .is_some_and(|d| now.duration_since(d) < Duration::from_secs(5))
            });
        }
        let paced = views.entry(view).or_default();
        paced.drawn = Some(Instant::now());
        !std::mem::replace(&mut paced.pending, true)
    });
    if first {
        wait(window, view, interval);
    }
}

fn wait(window: &mut Window, view: EntityId, interval: Duration) {
    window.on_next_frame(move |window, cx| {
        let now = Instant::now();
        let due = VIEWS.with(|views| {
            let mut views = views.borrow_mut();
            let paced = views.entry(view).or_default();
            if let (Some(checked), Some(drawn)) = (paced.checked, paced.drawn)
                && drawn >= checked
            {
                paced.last = Some(paced.last.map_or(checked, |last| last.max(checked)));
            }
            paced.checked = Some(now);
            let due = paced
                .last
                .is_none_or(|last| now.duration_since(last) + SLACK >= interval);
            if due {
                paced.pending = false;
                paced.last = Some(now);
            }
            due
        });
        if due {
            cx.notify(view);
        } else {
            wait(window, view, interval);
        }
    });
}
