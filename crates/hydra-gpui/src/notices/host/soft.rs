use std::cell::RefCell;
use std::time::Duration;

use anyhow::{Context as _, Result};
use gpui::{
    AnyWindowHandle, App, AppContext, DevicePixels, Entity, MouseButton, OffscreenWindow,
    OffscreenWindowOptions, size,
};
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux,
    EventMask, ImageFormat, ImageOrder, PropMode, StackMode, VisualClass, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::game_overlay::{Offscreen, Readback};

use super::Host;
use super::linux;
use super::view::NoticeWindow;

const POLL: Duration = Duration::from_millis(8);
const RAISE_EVERY: u32 = 60;
const OPAQUE: u8 = 128;
const LATE_FRAMES: u32 = 5;
const REQUEST_HEADER: usize = 64;

struct Current {
    handle: AnyWindowHandle,
    window: u32,
    hovered: bool,
}

thread_local! {
    static CURRENT: RefCell<Option<Current>> = const { RefCell::new(None) };
}

struct Presenter {
    conn: RustConnection,
    window: u32,
    gc: u32,
    depth: u8,
    shaped: bool,
    swap: bool,
    mapped: bool,
    ticks: u32,
    pixels: Vec<u8>,
    mask: Vec<u8>,
    offscreen: OffscreenWindow<NoticeWindow>,
    renderer: Offscreen,
    drawn: bool,
    late: u32,
}

pub fn owned(handle: AnyWindowHandle) -> bool {
    CURRENT.with_borrow(|current| current.as_ref().is_some_and(|c| c.handle == handle))
}

pub fn hovered(handle: AnyWindowHandle) -> bool {
    CURRENT.with_borrow(|current| {
        current
            .as_ref()
            .is_some_and(|c| c.handle == handle && c.hovered)
    })
}

pub fn shape(rect: Option<(i32, i32, i32, i32)>) {
    if let Some(window) = CURRENT.with_borrow(|current| current.as_ref().map(|c| c.window)) {
        linux::set_input_shape(window as isize, rect);
    }
}

pub fn open(
    bounds: (i32, i32, i32, i32),
    scale: f32,
    host: Entity<Host>,
    cx: &mut App,
) -> Result<AnyWindowHandle> {
    let (x, y, width, height) = bounds;
    let width = u16::try_from(width.max(1))?;
    let height = u16::try_from(height.max(1))?;
    let (conn, screen_index) = x11rb::connect(None)?;
    let screen = conn
        .setup()
        .roots
        .get(screen_index)
        .context("no X screen")?
        .clone();
    let wanted = |depth: u8| {
        screen
            .allowed_depths
            .iter()
            .filter(|d| d.depth == depth)
            .flat_map(|d| &d.visuals)
            .find(|v| {
                v.class == VisualClass::TRUE_COLOR
                    && (v.red_mask, v.green_mask, v.blue_mask) == (0xff0000, 0xff00, 0xff)
            })
            .map(|v| (depth, v.visual_id))
    };
    let argb = linux::composited().then(|| wanted(32)).flatten();
    let shaped = argb.is_none();
    let (depth, visual) = argb.or_else(|| wanted(24)).context("no usable X visual")?;
    let window = conn.generate_id()?;
    let colormap = conn.generate_id()?;
    conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)?
        .check()?;
    conn.create_window(
        depth,
        window,
        screen.root,
        i16::try_from(x)?,
        i16::try_from(y)?,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        visual,
        &CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .override_redirect(1)
            .colormap(colormap)
            .event_mask(
                EventMask::BUTTON_RELEASE | EventMask::ENTER_WINDOW | EventMask::LEAVE_WINDOW,
            ),
    )?
    .check()?;
    let atom = |name: &[u8]| -> Result<u32> { Ok(conn.intern_atom(false, name)?.reply()?.atom) };
    let kind = atom(b"_NET_WM_WINDOW_TYPE")?;
    let notification = atom(b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
    conn.change_property32(
        PropMode::REPLACE,
        window,
        kind,
        AtomEnum::ATOM,
        &[notification],
    )?;
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Hydra",
    )?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, window, &CreateGCAux::new())?.check()?;

    let renderer = Offscreen::new(None)?;
    let offscreen = cx.open_offscreen_window(
        OffscreenWindowOptions {
            size: size(DevicePixels(width.into()), DevicePixels(height.into())),
            scale_factor: scale,
        },
        renderer.boxed(),
        move |window, cx| cx.new(|cx| NoticeWindow::new(host, window, cx)),
    )?;
    let handle = AnyWindowHandle::from(offscreen.handle());
    CURRENT.set(Some(Current {
        handle,
        window,
        hovered: false,
    }));
    linux::set_input_shape(window as isize, None);
    let swap = conn.setup().image_byte_order == ImageOrder::LSB_FIRST;
    let mut presenter = Presenter {
        conn,
        window,
        gc,
        depth,
        shaped,
        swap,
        mapped: false,
        ticks: 0,
        pixels: Vec::new(),
        mask: Vec::new(),
        offscreen,
        renderer,
        drawn: false,
        late: 0,
    };
    cx.spawn(async move |cx| {
        loop {
            if !cx.update(|cx| presenter.alive(cx)) {
                break;
            }
            if let Err(error) = cx.update(|cx| presenter.pump(cx)) {
                log::error!(target: "hydra::notices", "the X11 notification window failed: {error:#}");
                cx.update(|cx| {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                });
                break;
            }
            cx.background_executor().timer(POLL).await;
        }
        CURRENT.with_borrow_mut(|current| {
            if current.as_ref().is_some_and(|c| c.handle == handle) {
                *current = None;
            }
        });
    })
    .detach();
    Ok(handle)
}

impl Presenter {
    fn alive(&self, cx: &mut App) -> bool {
        AnyWindowHandle::from(self.offscreen.handle())
            .update(cx, |_, _, _| ())
            .is_ok()
    }

    fn pump(&mut self, cx: &mut App) -> Result<()> {
        while let Some(event) = self.conn.poll_for_event()? {
            match event {
                Event::EnterNotify(_) => self.hover(true),
                Event::LeaveNotify(_) => self.hover(false),
                Event::ButtonRelease(event) => {
                    let button = match event.detail {
                        1 => MouseButton::Left,
                        2 => MouseButton::Middle,
                        3 => MouseButton::Right,
                        _ => continue,
                    };
                    super::pointer_released(button, cx);
                }
                Event::Error(error) => {
                    log::warn!(target: "hydra::notices", "X11 refused a request: {error:?}");
                }
                _ => {}
            }
        }
        if self.drawn {
            let renderer = self.renderer.clone();
            let mut result = Ok(());
            match renderer.read_pending(|frame| result = self.present(&frame)) {
                Ok(true) => {
                    self.drawn = false;
                    self.late = 0;
                }
                Ok(false) => {}
                Err(error) => {
                    self.drawn = false;
                    self.late += 1;
                    if self.late >= LATE_FRAMES {
                        return Err(error);
                    }
                }
            }
            result?;
        }
        let redraw = !self.drawn
            && if self.late > 0 {
                self.offscreen.force_frame(cx)?
            } else {
                self.offscreen.frame(cx)?
            };
        if redraw {
            self.renderer.queue_readback()?;
            self.drawn = true;
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.mapped && self.ticks.is_multiple_of(RAISE_EVERY) {
            self.conn.configure_window(
                self.window,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )?;
            self.conn.flush()?;
        }
        Ok(())
    }

    fn hover(&self, on: bool) {
        CURRENT.with_borrow_mut(|current| {
            if let Some(current) = current.as_mut().filter(|c| c.window == self.window) {
                current.hovered = on;
            }
        });
    }

    fn present(&mut self, frame: &Readback<'_>) -> Result<()> {
        let (width, height) = (frame.width as usize, frame.height as usize);
        let row = width * 4;
        self.pixels.clear();
        self.pixels.reserve(row * height);
        for line in frame.pixels.chunks(frame.row_pitch).take(height) {
            self.pixels.extend_from_slice(&line[..row]);
        }
        if self.shaped {
            self.cut(width, height)?;
        }
        if frame.bgra_order != self.swap {
            for pixel in self.pixels.chunks_exact_mut(4) {
                if self.swap {
                    pixel.swap(0, 2);
                } else {
                    pixel.reverse();
                }
            }
        }
        if !self.mapped {
            self.conn
                .map_window(self.window)?
                .check()
                .context("the window didn't map")?;
            self.mapped = true;
        }
        let limit = self
            .conn
            .maximum_request_bytes()
            .saturating_sub(REQUEST_HEADER);
        let rows = (limit / row).clamp(1, height.max(1));
        for (index, strip) in self.pixels.chunks(rows * row).enumerate() {
            self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                width as u16,
                (strip.len() / row) as u16,
                0,
                (index * rows) as i16,
                0,
                self.depth,
                strip,
            )?;
        }
        self.conn.sync()?;
        Ok(())
    }

    fn cut(&mut self, width: usize, height: usize) -> Result<()> {
        let setup = self.conn.setup();
        let pad = usize::from(setup.bitmap_format_scanline_pad).max(8);
        let least = setup.bitmap_format_bit_order == ImageOrder::LSB_FIRST;
        let stride = width.div_ceil(pad) * pad / 8;
        self.mask.clear();
        self.mask.resize(stride * height, 0);
        for (y, line) in self.pixels.chunks_exact(width * 4).enumerate() {
            for (x, pixel) in line.chunks_exact(4).enumerate() {
                if pixel[3] >= OPAQUE {
                    let bit = if least { x % 8 } else { 7 - x % 8 };
                    self.mask[y * stride + x / 8] |= 1 << bit;
                }
            }
        }
        let pixmap = self.conn.generate_id()?;
        let gc = self.conn.generate_id()?;
        self.conn
            .create_pixmap(1, pixmap, self.window, width as u16, height as u16)?;
        self.conn
            .create_gc(gc, pixmap, &CreateGCAux::new().foreground(1).background(0))?;
        let limit = self
            .conn
            .maximum_request_bytes()
            .saturating_sub(REQUEST_HEADER);
        let rows = (limit / stride).clamp(1, height.max(1));
        for (index, strip) in self.mask.chunks(rows * stride).enumerate() {
            self.conn.put_image(
                ImageFormat::XY_BITMAP,
                pixmap,
                gc,
                width as u16,
                (strip.len() / stride) as u16,
                0,
                (index * rows) as i16,
                0,
                1,
                strip,
            )?;
        }
        self.conn
            .shape_mask(SO::SET, SK::BOUNDING, self.window, 0, 0, pixmap)?;
        self.conn.free_gc(gc)?;
        self.conn.free_pixmap(pixmap)?;
        Ok(())
    }
}
