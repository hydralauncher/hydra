use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::Result;
use gpui::{
    App, AppContext, Context, DevicePixels, IntoElement, OffscreenWindow, OffscreenWindowOptions,
    ParentElement, Render, Size, Styled, Window, div, px,
};
use hydra_launch::overlay::SessionHandle;

use crate::notices::{card, host};

use super::{
    FRAME_INTERVAL, READBACK_RETRY, hud,
    layout::{Layout, Rect},
    panel,
    renderer::{Offscreen, Readback},
    transport,
};

const SLOW_PUBLISH: Duration = Duration::from_millis(12);

#[derive(Clone)]
struct Content {
    layout: Layout,
    panel: Option<panel::Info>,
    hud: Option<hud::Info>,
}

struct Canvas {
    content: Rc<RefCell<Option<Content>>>,
    painted: bool,
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div().relative().size_full().overflow_hidden();
        let Some(content) = self.content.borrow().clone() else {
            return root;
        };
        let layout = content.layout;
        let wrap = |rect: Rect| {
            div()
                .absolute()
                .left(px((rect.x as f32 - layout.bounds.x as f32) / layout.scale))
                .top(px((rect.y as f32 - layout.bounds.y as f32) / layout.scale))
                .w(px(rect.width as f32 / layout.scale))
                .h(px(rect.height as f32 / layout.scale))
        };
        if let Some(rect) = layout.hud
            && let Some(info) = content.hud.as_ref()
        {
            root = root.child(wrap(rect).child(info.render(rect.width as f32 / layout.scale)));
        }
        let geometry = host::Geometry {
            area: (
                layout.placement.canvas_width as f32 / layout.scale,
                layout.placement.canvas_height as f32 / layout.scale,
            ),
            card_box: layout.card_box,
            window: Default::default(),
        };
        if layout.stage
            && let Some(stage) = host::in_game_stage(&geometry, window, cx)
        {
            root = root.child(
                div()
                    .absolute()
                    .left(px(-(layout.bounds.x as f32) / layout.scale))
                    .top(px(-(layout.bounds.y as f32) / layout.scale))
                    .w(px(geometry.area.0))
                    .h(px(geometry.area.1))
                    .child(stage),
            );
        }
        if let Some(rect) = layout.panel
            && let Some(info) = content.panel.as_ref()
        {
            root = root.child(wrap(rect).child(info.render()));
        }
        let drawn = layout
            .card
            .and_then(|rect| Some((rect, host::in_game_card(&geometry, window, cx)?)));
        if let Some((rect, element)) = drawn {
            self.painted = true;
            root = root.child(
                wrap(rect).overflow_hidden().child(
                    div()
                        .absolute()
                        .left(px(layout.card_box.0 - rect.x as f32 / layout.scale))
                        .top(px(layout.card_box.1 - rect.y as f32 / layout.scale))
                        .w(px(card::BOX_WIDTH))
                        .h(px(card::BOX_HEIGHT))
                        .child(element),
                ),
            );
        } else if self.painted {
            self.painted = false;
            card::release(window);
        }
        root
    }
}

pub struct Surface {
    window: OffscreenWindow<Canvas>,
    renderer: Offscreen,
    content: Rc<RefCell<Option<Content>>>,
    queued: Option<Layout>,
    next_frame: Option<Instant>,
    layout: Option<Layout>,
    published: Duration,
}

fn size(layout: Layout) -> Size<DevicePixels> {
    Size {
        width: DevicePixels(layout.bounds.width as i32),
        height: DevicePixels(layout.bounds.height as i32),
    }
}

impl Surface {
    pub fn build(layout: Layout, cx: &mut App) -> Result<Self> {
        let renderer = Offscreen::new(None)?;
        let content = Rc::new(RefCell::new(None));
        let root = content.clone();
        let window = cx.open_offscreen_window(
            OffscreenWindowOptions {
                size: size(layout),
                scale_factor: layout.scale,
            },
            renderer.boxed(),
            move |_, cx| {
                cx.new(|cx: &mut Context<Canvas>| {
                    if let Some(notices) = host::entity(cx) {
                        cx.observe(&notices, |_, _, cx| cx.notify()).detach();
                    }
                    Canvas {
                        content: root,
                        painted: false,
                    }
                })
            },
        )?;
        Ok(Self {
            window,
            renderer,
            content,
            queued: None,
            next_frame: None,
            layout: None,
            published: Duration::ZERO,
        })
    }

    pub fn read(&mut self, session: &SessionHandle, layout: Option<Layout>) -> Result<Option<u32>> {
        let Some(queued) = self.queued else {
            return Ok(None);
        };
        let mut result = Ok(None);
        let ready = self.renderer.read_pending(|frame| {
            if self.layout == Some(queued) && layout == Some(queued) {
                let started = Instant::now();
                result = transport::publish(session, &frame, queued.placement)
                    .map(|()| Some(session.view().frame_seq()))
                    .map_err(anyhow::Error::msg);
                self.published = started.elapsed();
            }
        })?;
        if ready {
            self.queued = None;
        }
        result
    }

    pub fn draw(
        &mut self,
        now: Instant,
        layout: Layout,
        panel: Option<panel::Info>,
        hud: Option<hud::Info>,
        refresh: bool,
        cx: &mut App,
    ) -> Result<()> {
        let deadline = self.next_frame.unwrap_or(now);
        let next = deadline + FRAME_INTERVAL;
        self.next_frame = Some(if next > now {
            next
        } else {
            now + FRAME_INTERVAL
        });
        let changed = self.layout != Some(layout);
        if changed || refresh {
            *self.content.borrow_mut() = Some(Content { layout, panel, hud });
        }
        if changed {
            if !self
                .layout
                .is_some_and(|old| size(old) == size(layout) && old.scale == layout.scale)
            {
                self.window.resize(size(layout), layout.scale, cx);
            }
            self.layout = Some(layout);
        }
        let animating = layout.card.is_some() && host::in_game_animating(cx);
        if if changed || refresh || animating {
            self.window.force_frame(cx)?
        } else {
            self.window.frame(cx)?
        } {
            self.renderer.queue_readback()?;
            self.queued = Some(layout);
        }
        Ok(())
    }

    /// Hands over the pixels of the frame last drawn, once they are ready
    /// (dev.rs).
    pub fn capture(&mut self, read: impl FnOnce(Readback<'_>)) -> Result<bool> {
        let ready = self.renderer.read_pending(read)?;
        if ready {
            self.queued = None;
        }
        Ok(ready)
    }

    pub fn slow(&mut self) -> bool {
        std::mem::take(&mut self.published) > SLOW_PUBLISH
    }

    pub fn invalidate(&mut self) {
        self.layout = None;
        self.next_frame = None;
    }

    pub fn can_draw(&self, now: Instant) -> bool {
        self.queued.is_none() && self.next_frame.is_none_or(|deadline| now >= deadline)
    }

    pub fn next_wake(&self, started: Instant) -> Option<Duration> {
        let deadline = self.next_frame?;
        Some(if self.queued.is_some() || started >= deadline {
            READBACK_RETRY
        } else {
            deadline - started
        })
    }

    pub fn close(self, cx: &mut App) {
        let _ = self
            .window
            .handle()
            .update(cx, |_, window, _| window.remove_window());
    }
}
