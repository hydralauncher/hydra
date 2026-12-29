use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, DisplayId, Entity, Pixels, WindowBounds,
    WindowOptions, point, px, size,
};

use super::Host;
use super::view::{Frame, NoticeWindow};

#[cfg(windows)]
use super::windows as platform;

#[cfg(target_os = "linux")]
use super::linux as platform;

#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "linux")]
static NO_LAYER_SHELL: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
pub struct Spec {
    pub frame: Frame,
    pub display: Option<DisplayId>,
    bounds: Bounds<Pixels>,
    physical: (i32, i32, i32, i32),
    scale: f32,
    #[cfg(target_os = "linux")]
    soft: bool,
    #[cfg(target_os = "linux")]
    layer: bool,
    #[cfg(target_os = "linux")]
    position: &'static str,
}

#[derive(Clone, Copy)]
pub struct Surface {
    pub handle: AnyWindowHandle,
    pub spec: Spec,
}

#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub position: &'a str,
    pub layer: bool,
    pub full: bool,
    pub reach: f32,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub soft: bool,
}

#[cfg(any(windows, target_os = "linux"))]
fn main_handle(cx: &mut App) -> (Option<isize>, f32) {
    crate::shell::main_window(cx)
        .and_then(|main| {
            main.update(cx, |_, window, _| {
                (platform::handle(window), window.scale_factor())
            })
            .ok()
        })
        .unwrap_or((None, 1.0))
}

fn logical((x, y, width, height): (i32, i32, i32, i32), scale: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(px(x as f32 / scale), px(y as f32 / scale)),
        size(px(width as f32 / scale), px(height as f32 / scale)),
    )
}

#[cfg(any(windows, target_os = "linux"))]
fn fixed(request: Request, monitor: platform::Monitor, cx: &App) -> Spec {
    let (x, y, width, height) = if request.layer || request.full {
        monitor.bounds
    } else {
        monitor.work
    };
    let scale = monitor.scale;
    let mut geometry = super::view::geometry(
        request.position,
        (width as f32 / scale, height as f32 / scale),
        request.full,
        request.reach,
    );
    if request.full && !request.layer {
        let (work_x, work_y, work_width, work_height) = monitor.work;
        let (left, top) = super::view::box_origin(
            request.position,
            (work_width as f32 / scale, work_height as f32 / scale),
        );
        geometry.card_box = (
            left + (work_x - x) as f32 / scale,
            top + (work_y - y) as f32 / scale,
        );
    }
    let window = geometry.window;
    let mut physical = (
        x + (window.x * scale).round() as i32,
        y + (window.y * scale).round() as i32,
        (window.width * scale).ceil() as i32,
        (window.height * scale).ceil() as i32,
    );
    let display = cx
        .displays()
        .into_iter()
        .find(|display| {
            let origin = display.bounds().origin;
            let near = |logical: Pixels, device: i32| {
                (f32::from(logical) * scale - device as f32).abs() < 2.0
            };
            near(origin.x, monitor.bounds.0) && near(origin.y, monitor.bounds.1)
        })
        .or_else(|| cx.primary_display())
        .map(|display| display.id());
    if hydra_core::test_mode::account_writes_blocked() {
        #[cfg(windows)]
        {
            physical.0 = platform::desktop_left() - physical.2 - 100;
        }
        #[cfg(not(windows))]
        {
            physical.0 = -physical.2 - 100;
        }
    }
    Spec {
        frame: Frame::Fixed(geometry),
        display,
        bounds: logical(physical, scale),
        physical,
        scale,
        #[cfg(target_os = "linux")]
        soft: request.soft,
        #[cfg(target_os = "linux")]
        layer: request.layer,
        #[cfg(target_os = "linux")]
        position: interned(request.position),
    }
}

#[cfg(windows)]
pub fn spec(request: Request, cx: &mut App) -> Option<Spec> {
    let monitor = if request.layer {
        platform::foreground_monitor()
    } else {
        platform::main_monitor(main_handle(cx).0)
    }?;
    Some(fixed(request, monitor, cx))
}

#[cfg(target_os = "linux")]
fn interned(position: &str) -> &'static str {
    [
        "top-center",
        "top-right",
        "bottom-left",
        "bottom-center",
        "bottom-right",
    ]
    .into_iter()
    .find(|p| *p == position)
    .unwrap_or("top-left")
}

#[cfg(target_os = "linux")]
pub fn spec(request: Request, cx: &mut App) -> Option<Spec> {
    if platform::wayland() && hydra_core::test_mode::account_writes_blocked() {
        return None;
    }
    if request.soft && platform::wayland() {
        let subject = request.layer.then(platform::foreground).flatten();
        let monitor = platform::monitor(subject, platform::text_scale())?;
        return Some(fixed(request, monitor, cx));
    }
    if !platform::wayland() {
        let (main, scale) = main_handle(cx);
        let subject = if request.layer {
            platform::foreground().or(main)
        } else {
            main
        };
        let monitor = platform::monitor(subject, scale)?;
        return Some(fixed(request, monitor, cx));
    }
    let display = crate::shell::main_window(cx)
        .and_then(|main| {
            main.update(cx, |_, window, cx| window.display(cx))
                .ok()
                .flatten()
        })
        .or_else(|| cx.primary_display())?;
    let screen = display.bounds().size;
    let screen = (f32::from(screen.width), f32::from(screen.height));
    let bounds = if request.full {
        size(px(0.0), px(0.0))
    } else {
        size(
            px(super::super::card::BOX_WIDTH),
            px(super::super::card::BOX_HEIGHT + request.reach),
        )
    };
    Some(Spec {
        frame: Frame::Anchored {
            full: request.full,
            screen,
            reach: request.reach,
        },
        display: Some(display.id()),
        bounds: Bounds::new(point(px(0.0), px(0.0)), bounds),
        physical: (0, 0, 0, 0),
        scale: 1.0,
        soft: false,
        layer: request.layer,
        position: interned(request.position),
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn spec(_: Request, _: &mut App) -> Option<Spec> {
    None
}

#[cfg(target_os = "linux")]
fn kind(spec: &Spec) -> gpui::WindowKind {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    if !platform::wayland() {
        return gpui::WindowKind::PopUp;
    }
    let bottom = spec.position.starts_with("bottom");
    let edge = if bottom { Anchor::BOTTOM } else { Anchor::TOP };
    let anchor = if matches!(spec.frame, Frame::Anchored { full: true, .. }) {
        Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
    } else if spec.position.ends_with("right") {
        edge | Anchor::RIGHT
    } else if spec.position.ends_with("left") {
        edge | Anchor::LEFT
    } else {
        edge
    };
    let margin = (!matches!(spec.frame, Frame::Anchored { full: true, .. }))
        .then(|| (px(-32.0), px(-8.0), px(-32.0), px(-8.0)));
    gpui::WindowKind::LayerShell(LayerShellOptions {
        namespace: "hydra-notification".into(),
        layer: Layer::Overlay,
        anchor,
        exclusive_zone: spec.layer.then(|| px(-1.0)),
        exclusive_edge: None,
        margin,
        keyboard_interactivity: KeyboardInteractivity::None,
    })
}

#[cfg(not(target_os = "linux"))]
fn kind(_: &Spec) -> gpui::WindowKind {
    gpui::WindowKind::PopUp
}

pub fn open(spec: Spec, host: Entity<Host>, cx: &mut App) -> anyhow::Result<Surface> {
    #[cfg(target_os = "linux")]
    if spec.soft {
        let handle = super::soft::open(spec.physical, spec.scale, host, cx)?;
        return Ok(Surface { handle, spec });
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(spec.bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: kind(&spec),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        display_id: spec.display,
        #[cfg(target_os = "linux")]
        linux_window_background: gpui::LinuxWindowBackground::Transparent,
        #[cfg(windows)]
        windows_window_background: gpui::WindowsWindowBackground::Transparent,
        keep_given_bounds: true,
        ..Default::default()
    };
    let handle = cx.open_window(options, move |window, cx| {
        #[cfg(windows)]
        if let Some(hwnd) = platform::handle(window) {
            platform::prepare(hwnd, spec.physical);
        }
        cx.new(|cx| NoticeWindow::new(host, window, cx))
    });
    #[cfg(target_os = "linux")]
    if handle
        .as_ref()
        .is_err_and(|error| error.is::<gpui::layer_shell::LayerShellNotSupportedError>())
    {
        NO_LAYER_SHELL.store(true, Ordering::Relaxed);
    }
    let handle = handle?;
    Ok(Surface {
        handle: handle.into(),
        spec,
    })
}

impl Surface {
    #[cfg(windows)]
    fn hwnd(&self, cx: &mut App) -> Option<isize> {
        self.handle
            .update(cx, |_, window, _| platform::handle(window))
            .ok()
            .flatten()
    }

    pub fn alive(&self, cx: &mut App) -> bool {
        self.handle.update(cx, |_, _, _| ()).is_ok()
    }

    #[cfg(windows)]
    pub fn place(&mut self, spec: Spec, cx: &mut App) -> bool {
        if let Some(hwnd) = self.hwnd(cx) {
            crate::ui_thread::defer(move || {
                platform::set_click_through(hwnd, true);
                platform::set_bounds(hwnd, spec.physical);
            });
        }
        self.spec = spec;
        true
    }

    #[cfg(not(windows))]
    pub fn place(&mut self, spec: Spec, _: &mut App) -> bool {
        self.spec == spec
    }

    pub fn set_visible(&self, visible: bool, cx: &mut App) {
        let _ = self
            .handle
            .update(cx, |_, window, _| window.set_visible(visible));
    }

    #[cfg(windows)]
    pub fn hovered(&self, card: Option<super::view::Rect>, cx: &mut App) -> bool {
        let Some(hwnd) = self.hwnd(cx) else {
            return false;
        };
        let inside = card.zip(platform::cursor()).is_some_and(|(card, (x, y))| {
            card.contains(
                (x - self.spec.physical.0) as f32 / self.spec.scale,
                (y - self.spec.physical.1) as f32 / self.spec.scale,
            )
        });
        platform::set_click_through(hwnd, !inside);
        inside
    }

    #[cfg(not(windows))]
    pub fn hovered(&self, card: Option<super::view::Rect>, cx: &mut App) -> bool {
        #[cfg(target_os = "linux")]
        if self.spec.soft {
            return card.is_some() && super::soft::hovered(self.handle);
        }
        card.is_some()
            && self
                .handle
                .update(cx, |_, window, _| window.is_window_hovered())
                .unwrap_or(false)
    }

    pub fn close(self, cx: &mut App) {
        let _ = self
            .handle
            .update(cx, |_, window, _| window.remove_window());
    }
}

#[cfg(target_os = "linux")]
fn device(rect: super::view::Rect, scale: f32) -> (i32, i32, i32, i32) {
    (
        (rect.x * scale) as i32,
        (rect.y * scale) as i32,
        (rect.width * scale) as i32,
        (rect.height * scale) as i32,
    )
}

#[cfg(target_os = "linux")]
pub fn native() -> bool {
    if platform::wayland() {
        !NO_LAYER_SHELL.load(Ordering::Relaxed)
    } else {
        platform::composited()
    }
}

#[cfg(target_os = "linux")]
pub fn shape(rect: Option<super::view::Rect>, window: &mut gpui::Window) {
    if super::soft::owned(window.window_handle()) {
        super::soft::shape(rect.map(|r| device(r, window.scale_factor())));
    } else if platform::wayland() {
        let region: Vec<Bounds<Pixels>> = rect
            .map(|r| Bounds::new(point(px(r.x), px(r.y)), size(px(r.width), px(r.height))))
            .into_iter()
            .collect();
        window.set_input_region(Some(&region));
    } else if let Some(id) = platform::handle(window) {
        let scale = window.scale_factor();
        platform::set_input_shape(id, rect.map(|r| device(r, scale)));
    }
}
