use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_uint, c_void};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Bounds, Corners, CursorStyle, ImageId, Keystroke, Modifiers, MouseButton, Pixels,
    RenderImage, ScrollDelta, Window,
};
use gtk::gdk::ffi as gdk_ffi;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use webkit2gtk::{HitTestResultExt, WebViewExt};
use wry::{WebViewBuilderExtUnix, WebViewExtUnix};

use crate::services::auth_gtk;

const EVENT_POLL_INTERVAL: Duration = Duration::from_millis(8);
const WHEEL_LINES_PER_STEP: f32 = 3.0;
const WHEEL_PIXELS_PER_STEP: f32 = 30.0;
const ANIMATED_IMAGE_ASYNC_DECODING: &CStr = c"AnimatedImageAsyncDecoding";
const SMOOTH_ANIMATED_WEBP_VERSION: (c_uint, c_uint) = (2, 50);

unsafe extern "C" {
    fn webkit_get_major_version() -> c_uint;
    fn webkit_get_minor_version() -> c_uint;
    fn webkit_settings_get_all_features() -> *mut c_void;
    fn webkit_feature_list_get_length(list: *mut c_void) -> usize;
    fn webkit_feature_list_get(list: *mut c_void, index: usize) -> *mut c_void;
    fn webkit_feature_list_unref(list: *mut c_void);
    fn webkit_feature_get_identifier(feature: *mut c_void) -> *const c_char;
    fn webkit_settings_set_feature_enabled(
        settings: *mut c_void,
        feature: *mut c_void,
        enabled: glib::ffi::gboolean,
    );
}

struct Page {
    webview: wry::WebView,
    view: webkit2gtk::WebView,
    window: gtk::OffscreenWindow,
    _context: wry::WebContext,
}

struct Frame {
    tile: ImageId,
    size: (u32, u32),
    image: Arc<RenderImage>,
}

impl Drop for Frame {
    fn drop(&mut self) {
        gpui::release_shared_tile(self.tile);
    }
}

struct State {
    page: Option<Page>,
    shown: bool,
    size: (f32, f32),
    scale: f32,
    dirty: bool,
    frame: Option<Frame>,
    cursor: CursorStyle,
    link: bool,
    buttons: u32,
    inside: bool,
    focused: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            page: None,
            shown: false,
            size: (0.0, 0.0),
            scale: 1.0,
            dirty: false,
            frame: None,
            cursor: CursorStyle::Arrow,
            link: false,
            buttons: 0,
            inside: false,
            focused: false,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static CURSORS: RefCell<Vec<(gdk::Cursor, CursorStyle)>> = const { RefCell::new(Vec::new()) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn gtk_objects() -> Option<(webkit2gtk::WebView, gtk::OffscreenWindow)> {
    with(|s| {
        s.page
            .as_ref()
            .map(|page| (page.view.clone(), page.window.clone()))
    })
}

fn view_window() -> Option<gdk::Window> {
    gtk_objects().and_then(|(view, _)| view.window())
}

pub fn prepare() {
    for name in [
        "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
    ] {
        if std::env::var_os(name).is_none() {
            unsafe { std::env::set_var(name, "1") };
        }
    }
}

pub fn open(url: &str, script: &str, cx: &mut App) {
    let loaded = with(|s| {
        s.page
            .as_ref()
            .map(|page| page.webview.load_url(url).is_ok())
    });
    if loaded.is_none() {
        create(url, script, cx);
    }
}

pub fn evaluate(script: &str) {
    with(|s| {
        if let Some(page) = s.page.as_ref()
            && let Err(error) = page.webview.evaluate_script(script)
        {
            log::error!("web profile script: {error}");
        }
    });
}

fn image_surface(width: i32, height: i32) -> cairo::Surface {
    let image = cairo::ImageSurface::create(cairo::Format::ARgb32, width.max(1), height.max(1))
        .or_else(|_| cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1))
        .expect("an image surface");
    cairo::Surface::clone(&image)
}

fn page_builder<'a>(
    builder: wry::WebViewBuilder<'a>,
    url: &str,
    script: &str,
) -> wry::WebViewBuilder<'a> {
    let origin = super::origin_of(url);
    let nav_origin = origin.clone();
    builder
        .with_url(url)
        .with_initialization_script(script)
        .with_background_color((0x12, 0x12, 0x12, 0xff))
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            if super::is_same_origin(&request.uri().to_string(), &origin) {
                super::deliver(request.into_body());
            }
        })
        .with_navigation_handler(move |url: String| {
            let allowed = url == "about:blank" || super::is_same_origin(&url, &nav_origin);
            if !allowed {
                super::open_outside(&url);
            }
            allowed
        })
        .with_new_window_req_handler(|url, _| {
            super::open_outside(&url);
            wry::NewWindowResponse::Deny
        })
}

fn webkit_version() -> (c_uint, c_uint) {
    unsafe { (webkit_get_major_version(), webkit_get_minor_version()) }
}

fn disable_feature(settings: &webkit2gtk::Settings, identifier: &CStr) {
    let settings = settings.as_ptr() as *mut c_void;
    let found = unsafe {
        let features = webkit_settings_get_all_features();
        let feature = (0..webkit_feature_list_get_length(features))
            .map(|index| webkit_feature_list_get(features, index))
            .find(|feature| CStr::from_ptr(webkit_feature_get_identifier(*feature)) == identifier);
        if let Some(feature) = feature {
            webkit_settings_set_feature_enabled(settings, feature, glib::ffi::GFALSE);
        }
        webkit_feature_list_unref(features);
        feature.is_some()
    };
    if !found {
        log::warn!("web profile: WebKit has no {identifier:?} feature");
    }
}

fn create(url: &str, script: &str, cx: &mut App) {
    if !auth_gtk::ensure_gtk() {
        log::error!("web profile: GTK did not start");
        return;
    }
    let window = gtk::OffscreenWindow::new();
    window.realize();
    if let Some(gdk_window) = window.window() {
        gdk_window.connect_create_surface(|_, width, height| image_surface(width, height));
    }
    let mut context =
        wry::WebContext::new(hydra_db::paths::native_user_data().map(|d| d.join("WebKitGTK")));
    let builder = page_builder(
        wry::WebViewBuilder::new_with_web_context(&mut context),
        url,
        script,
    );
    let webview = match builder.build_gtk(&window) {
        Ok(webview) => webview,
        Err(error) => {
            log::error!("web profile webview: {error}");
            return;
        }
    };
    let view = webview.webview();
    let version = webkit_version();
    if version < SMOOTH_ANIMATED_WEBP_VERSION {
        log::warn!(
            "web profile: animated images can use a lot of memory on WebKitGTK {}.{}",
            version.0,
            version.1
        );
    } else if let Some(settings) = WebViewExt::settings(&view) {
        disable_feature(&settings, ANIMATED_IMAGE_ASYNC_DECODING);
    }
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_mouse_target_changed(|_, hit, _| {
        let link = hit.context_is_link();
        if with(|s| std::mem::replace(&mut s.link, link)) != link {
            refresh_cursor();
        }
    });
    window.connect_damage_event(|_, _| {
        with(|s| s.dirty = true);
        false
    });
    window.show_all();
    if let Some(gdk_window) = view.window() {
        gdk_window.connect_notify_local(Some("cursor"), |_, _| refresh_cursor());
    }
    view.grab_focus();
    with(|s| {
        s.page = Some(Page {
            webview,
            view,
            window,
            _context: context,
        })
    });
    apply_size();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(EVENT_POLL_INTERVAL).await;
            if !with(|s| s.page.is_some()) {
                break;
            }
            auth_gtk::pump();
            cx.update(present);
        }
    })
    .detach();
}

fn present(cx: &mut App) {
    if !with(|s| s.shown && std::mem::take(&mut s.dirty)) {
        return;
    }
    let Some((_, window)) = gtk_objects() else {
        return;
    };
    let Some((size, bytes)) = capture(&window) else {
        return;
    };
    let Some(pixels) = image::RgbaImage::from_raw(size.0, size.1, bytes) else {
        return;
    };
    let image = with(|s| {
        let tile = match s.frame.take() {
            Some(mut frame) if frame.size == size => {
                std::mem::replace(&mut frame.tile, RenderImage::new_shared_tile())
            }
            _ => RenderImage::new_shared_tile(),
        };
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]).sharing_tile(tile));
        s.frame = Some(Frame {
            tile,
            size,
            image: image.clone(),
        });
        image
    });
    let shown = crate::shell::main_window(cx)
        .and_then(|main| {
            main.update(cx, |_, window, _| window.show_shared_frame(&image))
                .ok()
        })
        .unwrap_or(false);
    if !shown {
        super::super::redraw(cx);
    }
}

fn capture(window: &gtk::OffscreenWindow) -> Option<((u32, u32), Vec<u8>)> {
    let surface = window.surface()?;
    let scale = window.scale_factor().max(1);
    let (width, height) = (window.allocated_width(), window.allocated_height());
    if width <= 1 || height <= 1 {
        return None;
    }
    let direct = cairo::ImageSurface::try_from(surface.clone())
        .ok()
        .filter(|image| scale == 1 && image.width() == width && image.height() == height);
    let image = match direct {
        Some(image) => image,
        None => {
            let image =
                cairo::ImageSurface::create(cairo::Format::ARgb32, width * scale, height * scale)
                    .ok()?;
            let context = cairo::Context::new(&image).ok()?;
            context.scale(scale as f64, scale as f64);
            context.set_source_surface(&surface, 0.0, 0.0).ok()?;
            context.set_operator(cairo::Operator::Source);
            context.paint().ok()?;
            image
        }
    };
    image.flush();
    let (w, h) = (image.width() as usize, image.height() as usize);
    let stride = image.stride() as usize;
    let mut bytes = Vec::with_capacity(w * h * 4);
    image
        .with_data(|data| {
            for row in data.chunks(stride).take(h) {
                bytes.extend_from_slice(&row[..w * 4]);
            }
        })
        .ok()?;
    Some(((w as u32, h as u32), bytes))
}

fn image() -> Option<Arc<RenderImage>> {
    with(|s| s.frame.as_ref().map(|frame| frame.image.clone()))
}

pub fn ready() -> bool {
    with(|s| s.frame.is_some())
}

pub fn paint(bounds: Bounds<Pixels>, window: &mut Window) {
    if let Some(image) = image() {
        let _ = window.paint_image(bounds, bounds, Corners::default(), 0.0, image, 0, false);
    }
}

pub fn cursor() -> CursorStyle {
    with(|s| {
        if s.link && s.cursor == CursorStyle::Arrow {
            CursorStyle::PointingHand
        } else {
            s.cursor
        }
    })
}

fn refresh_cursor() {
    let style = view_window()
        .and_then(|window| window.cursor())
        .map(|cursor| style_of(&cursor))
        .unwrap_or(CursorStyle::Arrow);
    let before = cursor();
    with(|s| s.cursor = style);
    if cursor() != before {
        super::request_redraw();
    }
}

fn style_of(cursor: &gdk::Cursor) -> CursorStyle {
    CURSORS.with(|cursors| {
        let mut cursors = cursors.borrow_mut();
        if cursors.is_empty() {
            let display = cursor.display();
            for (name, style) in [
                ("pointer", CursorStyle::PointingHand),
                ("hand2", CursorStyle::PointingHand),
                ("text", CursorStyle::IBeam),
                ("xterm", CursorStyle::IBeam),
                ("grab", CursorStyle::OpenHand),
                ("grabbing", CursorStyle::ClosedHand),
                ("not-allowed", CursorStyle::OperationNotAllowed),
                ("crosshair", CursorStyle::Crosshair),
                ("col-resize", CursorStyle::ResizeLeftRight),
                ("ew-resize", CursorStyle::ResizeLeftRight),
                ("row-resize", CursorStyle::ResizeUpDown),
                ("ns-resize", CursorStyle::ResizeUpDown),
            ] {
                if let Some(named) = gdk::Cursor::from_name(&display, name) {
                    cursors.push((named, style));
                }
            }
        }
        cursors
            .iter()
            .find(|(named, _)| named == cursor)
            .map(|(_, style)| *style)
            .unwrap_or(CursorStyle::Arrow)
    })
}

pub fn set_frame(frame: Bounds<Pixels>, window: &mut Window) {
    let size = (f32::from(frame.size.width), f32::from(frame.size.height));
    let target = (size, window.scale_factor());
    let changed = with(|s| {
        let before = (s.size, s.scale);
        (s.size, s.scale) = target;
        before != target
    });
    if changed {
        apply_size();
    }
}

fn gdk_scale() -> f32 {
    gtk_objects()
        .map(|(_, window)| window.scale_factor().max(1) as f32)
        .unwrap_or(1.0)
}

fn apply_size() {
    let Some((view, _)) = gtk_objects() else {
        return;
    };
    let ((w, h), scale) = with(|s| (s.size, s.scale.max(1.0)));
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let gdk_scale = gdk_scale();
    let width = (w * scale / gdk_scale).ceil() as i32;
    let height = (h * scale / gdk_scale).ceil() as i32;
    view.set_zoom_level((scale / gdk_scale) as f64);
    view.set_size_request(width.max(1), height.max(1));
    with(|s| s.dirty = true);
    auth_gtk::pump();
}

pub fn show(_cx: &mut App) {
    with(|s| {
        s.shown = true;
        s.dirty = true;
    });
    if let Some((_, window)) = gtk_objects() {
        window.show();
    }
}

pub fn hide(_cx: &mut App) {
    let was = with(|s| std::mem::take(&mut s.shown));
    leave();
    focus(false);
    if was && let Some((_, window)) = gtk_objects() {
        window.hide();
    }
}

fn to_view(position: (f32, f32)) -> (f64, f64) {
    let scale = with(|s| s.scale.max(1.0)) / gdk_scale();
    ((position.0 * scale) as f64, (position.1 * scale) as f64)
}

fn state_of(modifiers: &Modifiers, buttons: u32) -> u32 {
    let mut state = buttons;
    if modifiers.shift {
        state |= gdk_ffi::GDK_SHIFT_MASK;
    }
    if modifiers.control {
        state |= gdk_ffi::GDK_CONTROL_MASK;
    }
    if modifiers.alt {
        state |= gdk_ffi::GDK_MOD1_MASK;
    }
    if modifiers.platform {
        state |= gdk_ffi::GDK_SUPER_MASK | gdk_ffi::GDK_MOD4_MASK;
    }
    state
}

fn now() -> u32 {
    (glib::monotonic_time() / 1000) as u32
}

fn new_event(kind: gdk_ffi::GdkEventType, target: &gdk::Window) -> *mut gdk_ffi::GdkEvent {
    let keyboard = kind == gdk_ffi::GDK_KEY_PRESS
        || kind == gdk_ffi::GDK_KEY_RELEASE
        || kind == gdk_ffi::GDK_FOCUS_CHANGE;
    let device = gdk::Display::default()
        .and_then(|display| display.default_seat())
        .and_then(|seat| {
            if keyboard {
                seat.keyboard()
            } else {
                seat.pointer()
            }
        });
    unsafe {
        let event = gdk_ffi::gdk_event_new(kind);
        let window: *mut gdk_ffi::GdkWindow = target.to_glib_none().0;
        (*event).any.window = glib::gobject_ffi::g_object_ref(window as *mut _) as *mut _;
        (*event).any.send_event = 1;
        if let Some(device) = device {
            gdk_ffi::gdk_event_set_device(event, device.to_glib_none().0);
            gdk_ffi::gdk_event_set_source_device(event, device.to_glib_none().0);
        }
        event
    }
}

fn deliver(event: *mut gdk_ffi::GdkEvent) {
    unsafe {
        gdk_ffi::gdk_error_trap_push();
        gtk::ffi::gtk_main_do_event(event);
        gdk_ffi::gdk_error_trap_pop_ignored();
        gdk_ffi::gdk_event_free(event);
    }
    auth_gtk::pump();
}

fn crossing(kind: gdk_ffi::GdkEventType, at: (f64, f64), state: u32) {
    let Some(target) = view_window() else {
        return;
    };
    let event = new_event(kind, &target);
    unsafe {
        let crossing = &mut (*event).crossing;
        crossing.time = now();
        (crossing.x, crossing.y) = at;
        (crossing.x_root, crossing.y_root) = at;
        crossing.mode = gdk_ffi::GDK_CROSSING_NORMAL;
        crossing.detail = gdk_ffi::GDK_NOTIFY_ANCESTOR;
        crossing.state = state;
    }
    deliver(event);
}

pub fn mouse_move(position: (f32, f32), modifiers: &Modifiers) {
    let Some(target) = view_window() else {
        return;
    };
    let at = to_view(position);
    let (entered, buttons) = with(|s| (!std::mem::replace(&mut s.inside, true), s.buttons));
    let state = state_of(modifiers, buttons);
    if entered {
        crossing(gdk_ffi::GDK_ENTER_NOTIFY, at, state);
    }
    let event = new_event(gdk_ffi::GDK_MOTION_NOTIFY, &target);
    unsafe {
        let motion = &mut (*event).motion;
        motion.time = now();
        (motion.x, motion.y) = at;
        (motion.x_root, motion.y_root) = at;
        motion.state = state;
    }
    deliver(event);
}

pub fn leave() {
    let (was_inside, buttons) = with(|s| (std::mem::replace(&mut s.inside, false), s.buttons));
    if was_inside && buttons == 0 {
        crossing(gdk_ffi::GDK_LEAVE_NOTIFY, (-1.0, -1.0), 0);
    }
}

fn button_number(button: MouseButton) -> (u32, u32) {
    match button {
        MouseButton::Left => (1, gdk_ffi::GDK_BUTTON1_MASK),
        MouseButton::Middle => (2, gdk_ffi::GDK_BUTTON2_MASK),
        MouseButton::Right => (3, gdk_ffi::GDK_BUTTON3_MASK),
        MouseButton::Navigate(gpui::NavigationDirection::Back) => (8, 0),
        MouseButton::Navigate(gpui::NavigationDirection::Forward) => (9, 0),
    }
}

pub fn mouse_button(position: (f32, f32), button: MouseButton, down: bool, modifiers: &Modifiers) {
    let Some(target) = view_window() else {
        return;
    };
    let (number, mask) = button_number(button);
    let held = with(|s| s.buttons);
    if !down && mask != 0 && held & mask == 0 {
        return;
    }
    if down {
        focus(true);
    }
    let at = to_view(position);
    let kind = if down {
        gdk_ffi::GDK_BUTTON_PRESS
    } else {
        gdk_ffi::GDK_BUTTON_RELEASE
    };
    let event = new_event(kind, &target);
    unsafe {
        let event = &mut (*event).button;
        event.time = now();
        (event.x, event.y) = at;
        (event.x_root, event.y_root) = at;
        event.button = number;
        event.state = state_of(modifiers, held);
    }
    with(|s| {
        if down {
            s.buttons |= mask;
        } else {
            s.buttons &= !mask;
        }
    });
    deliver(event);
}

pub fn scroll(position: (f32, f32), delta: ScrollDelta, modifiers: &Modifiers) {
    let Some(target) = view_window() else {
        return;
    };
    let (dx, dy) = match delta {
        ScrollDelta::Lines(lines) => (
            -lines.x / WHEEL_LINES_PER_STEP,
            -lines.y / WHEEL_LINES_PER_STEP,
        ),
        ScrollDelta::Pixels(pixels) => (
            -f32::from(pixels.x) / WHEEL_PIXELS_PER_STEP,
            -f32::from(pixels.y) / WHEEL_PIXELS_PER_STEP,
        ),
    };
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    let at = to_view(position);
    let event = new_event(gdk_ffi::GDK_SCROLL, &target);
    unsafe {
        let scroll = &mut (*event).scroll;
        scroll.time = now();
        (scroll.x, scroll.y) = at;
        (scroll.x_root, scroll.y_root) = at;
        scroll.direction = gdk_ffi::GDK_SCROLL_SMOOTH;
        scroll.delta_x = dx as f64;
        scroll.delta_y = dy as f64;
        scroll.state = state_of(modifiers, with(|s| s.buttons));
    }
    deliver(event);
}

pub fn focus(focused: bool) {
    let Some(target) = gtk_objects().and_then(|(_, window)| window.window()) else {
        return;
    };
    if with(|s| std::mem::replace(&mut s.focused, focused)) == focused {
        return;
    }
    let event = new_event(gdk_ffi::GDK_FOCUS_CHANGE, &target);
    unsafe {
        (*event).focus_change.in_ = focused as i16;
    }
    deliver(event);
}

fn keyval_of(keystroke: &Keystroke) -> Option<u32> {
    let name = match keystroke.key.as_str() {
        "enter" => "Return",
        "tab" => "Tab",
        "backspace" => "BackSpace",
        "escape" => "Escape",
        "delete" => "Delete",
        "insert" => "Insert",
        "left" => "Left",
        "right" => "Right",
        "up" => "Up",
        "down" => "Down",
        "home" => "Home",
        "end" => "End",
        "pageup" => "Page_Up",
        "pagedown" => "Page_Down",
        "space" => "space",
        key if key.len() > 1 && key.starts_with('f') && key[1..].parse::<u8>().is_ok() => {
            return keyval_named(&key.to_uppercase());
        }
        _ => {
            let text = keystroke
                .key_char
                .as_deref()
                .filter(|text| text.chars().count() == 1)
                .unwrap_or(&keystroke.key);
            let mut chars = text.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) => Some(unsafe { gdk_ffi::gdk_unicode_to_keyval(c as u32) }),
                _ => None,
            };
        }
    };
    keyval_named(name)
}

fn keyval_named(name: &str) -> Option<u32> {
    let keyval = unsafe { gdk_ffi::gdk_keyval_from_name(name.to_glib_none().0) };
    (keyval != 0 && keyval != 0x00ff_ffff).then_some(keyval)
}

pub fn key(keystroke: &Keystroke, down: bool) {
    let Some(target) = view_window() else {
        return;
    };
    let Some(keyval) = keyval_of(keystroke) else {
        return;
    };
    let text = keystroke
        .key_char
        .clone()
        .filter(|_| !keystroke.modifiers.control && !keystroke.modifiers.platform)
        .unwrap_or_default();
    let kind = if down {
        gdk_ffi::GDK_KEY_PRESS
    } else {
        gdk_ffi::GDK_KEY_RELEASE
    };
    let event = new_event(kind, &target);
    unsafe {
        let key = &mut (*event).key;
        key.time = now();
        key.keyval = keyval;
        key.state = state_of(&keystroke.modifiers, with(|s| s.buttons));
        if let Some(display) = gdk::Display::default() {
            let keymap = gdk_ffi::gdk_keymap_get_for_display(display.to_glib_none().0);
            let mut keys: *mut gdk_ffi::GdkKeymapKey = std::ptr::null_mut();
            let mut count = 0;
            if gdk_ffi::gdk_keymap_get_entries_for_keyval(keymap, keyval, &mut keys, &mut count)
                != 0
            {
                if count > 0 {
                    key.hardware_keycode = (*keys).keycode as u16;
                    key.group = (*keys).group as u8;
                }
                glib::ffi::g_free(keys as *mut _);
            }
        }
        key.string = glib::ffi::g_strdup(text.to_glib_none().0);
        key.length = text.len() as i32;
    }
    deliver(event);
}
