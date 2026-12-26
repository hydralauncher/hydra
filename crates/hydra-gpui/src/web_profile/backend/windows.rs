use std::cell::RefCell;

use gpui::{
    App, Bounds, CursorStyle, Keystroke, Modifiers, MouseButton, NavigationDirection, Pixels,
    ScrollDelta, SurfaceSource, Window,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, CursorChangedEventHandler,
    ExecuteScriptCompletedHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, TrySuspendCompletedHandler,
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_POINTER, HWND, POINT, RECT};
use windows::Win32::Globalization::{
    GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME,
};
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionDevice, IDCompositionRectangleClip, IDCompositionVisual,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

const BROWSER_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
const BACKGROUND: COREWEBVIEW2_COLOR = COREWEBVIEW2_COLOR {
    A: 255,
    R: 0x12,
    G: 0x12,
    B: 0x12,
};
const WHEEL_LINE: f32 = 40.0;
const WHEEL_PIXEL: f32 = 1.2;

struct Portal {
    generation: u64,
    device: IDCompositionDevice,
    parent: IDCompositionVisual,
    visual: IDCompositionVisual,
    clip: IDCompositionRectangleClip,
}

impl Portal {
    fn remove(self) {
        unsafe {
            let _ = self.parent.RemoveVisual(&self.visual);
            let _ = self.device.Commit();
        }
    }
}

struct Page {
    composition: ICoreWebView2CompositionController,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
}

#[derive(Clone, Copy, PartialEq)]
struct Placement {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    scale: f32,
    shown: bool,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    portal: Option<Portal>,
    creating: bool,
    pending_url: Option<String>,
    script: String,
    origin: String,
    loaded: bool,
    blank: bool,
    resting: bool,
    shown: bool,
    focused: bool,
    frame: Bounds<Pixels>,
    scale: f32,
    main: isize,
    placed: Option<Placement>,
    cursor: CursorStyle,
    buttons: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn missing() -> windows::core::Error {
    windows::core::Error::from_hresult(E_POINTER)
}

fn webview() -> Option<ICoreWebView2> {
    with(|s| s.page.as_ref().map(|page| page.webview.clone()))
}

fn set_memory_target(webview: &ICoreWebView2, level: COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL) {
    if let Ok(webview) = webview.cast::<ICoreWebView2_19>() {
        let _ = unsafe { webview.SetMemoryUsageTargetLevel(level) };
    }
}

fn resume(webview: &ICoreWebView2) {
    if let Ok(webview) = webview.cast::<ICoreWebView2_3>() {
        let _ = unsafe { webview.Resume() };
    }
}

fn rest() {
    let webview = with(|s| {
        if !s.blank || s.shown || s.resting {
            return None;
        }
        let webview = s.page.as_ref()?.webview.clone();
        s.resting = true;
        Some(webview)
    });
    let Some(webview) = webview else {
        return;
    };
    set_memory_target(&webview, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
    let Ok(suspending) = webview.cast::<ICoreWebView2_3>() else {
        return;
    };
    let suspended = TrySuspendCompletedHandler::create(Box::new(move |_, _| {
        if !with(|s| s.resting) {
            resume(&webview);
        }
        Ok(())
    }));
    let _ = unsafe { suspending.TrySuspend(&suspended) };
}

fn wake() {
    let webview = with(|s| {
        std::mem::take(&mut s.resting)
            .then(|| s.page.as_ref().map(|page| page.webview.clone()))
            .flatten()
    });
    if let Some(webview) = webview {
        resume(&webview);
        set_memory_target(&webview, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
    }
}

fn navigate(webview: &ICoreWebView2, url: &str) {
    wake();
    with(|s| s.blank = url == "about:blank");
    if let Err(error) = unsafe { webview.Navigate(&HSTRING::from(url)) } {
        log::error!("web profile navigate: {error}");
    }
}

pub fn open(url: &str, script: &str, _cx: &mut App) {
    with(|s| {
        s.origin = super::origin_of(url);
        s.script = script.to_string();
        if s.page.is_none() {
            s.pending_url = Some(url.to_string());
        }
    });
    match webview() {
        Some(webview) => navigate(&webview, url),
        None => start(),
    }
}

pub fn evaluate(script: &str) {
    let Some(webview) = webview() else {
        return;
    };
    wake();
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(script), &done) } {
        log::error!("web profile script: {error}");
    }
}

fn start() {
    let go = with(|s| {
        let go = s.main != 0 && s.page.is_none() && !s.creating && s.pending_url.is_some();
        s.creating |= go;
        go
    });
    if go {
        create_environment();
    }
}

fn failed(stage: &str, error: windows::core::Error) {
    log::error!("web profile {stage}: {error}");
    with(|s| s.creating = false);
}

fn ui_language() -> String {
    let mut name = [0u16; MAX_LOCALE_NAME as usize];
    let len = unsafe {
        LCIDToLocaleName(
            GetUserDefaultUILanguage() as u32,
            Some(&mut name),
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    };
    let len = (len.max(1) - 1) as usize;
    String::from_utf16_lossy(&name[..len])
}

fn create_environment() {
    let folder = hydra_db::paths::native_user_data()
        .map(|d| HSTRING::from(d.join("WebView2").as_os_str()))
        .unwrap_or_default();
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        options.set_additional_browser_arguments(BROWSER_ARGUMENTS.to_string());
        options.set_language(ui_language());
    }
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|result, environment| {
            match result.and_then(|_| environment.ok_or_else(missing)) {
                Ok(environment) => create_controller(environment),
                Err(error) => failed("environment", error),
            }
            Ok(())
        }));
    let started = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &folder,
            &ICoreWebView2EnvironmentOptions::from(options),
            &handler,
        )
    };
    if let Err(error) = started {
        failed("environment", error);
    }
}

fn create_controller(environment: ICoreWebView2Environment) {
    let environment = match environment.cast::<ICoreWebView2Environment3>() {
        Ok(environment) => environment,
        Err(error) => return failed("visual hosting", error),
    };
    let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(
        |result, composition| {
            with(|s| s.creating = false);
            let attached = result
                .and_then(|_| composition.ok_or_else(missing))
                .and_then(attach);
            if let Err(error) = attached {
                log::error!("web profile webview: {error}");
            }
            Ok(())
        },
    ));
    let main = HWND(with(|s| s.main) as _);
    if let Err(error) =
        unsafe { environment.CreateCoreWebView2CompositionController(main, &handler) }
    {
        failed("webview", error);
    }
}

fn take_uri(
    read: impl FnOnce(&mut PWSTR) -> windows::core::Result<()>,
) -> windows::core::Result<String> {
    let mut uri = PWSTR::null();
    read(&mut uri)?;
    Ok(take_pwstr(uri))
}

fn add_handlers(
    composition: &ICoreWebView2CompositionController,
    webview: &ICoreWebView2,
) -> windows::core::Result<()> {
    let mut token = 0i64;
    unsafe {
        composition.add_CursorChanged(
            &CursorChangedEventHandler::create(Box::new(|sender, _| {
                let mut id = 0u32;
                if let Some(sender) = sender
                    && sender.SystemCursorId(&mut id).is_ok()
                {
                    set_cursor(cursor_style(id));
                }
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let source = take_uri(|uri| args.Source(uri))?;
                if !super::is_same_origin(&source, &with(|s| s.origin.clone())) {
                    return Ok(());
                }
                let mut message = PWSTR::null();
                if args.TryGetWebMessageAsString(&mut message).is_ok() {
                    super::deliver(take_pwstr(message));
                }
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let uri = take_uri(|uri| args.Uri(uri))?;
                if uri != "about:blank" && !super::is_same_origin(&uri, &with(|s| s.origin.clone()))
                {
                    super::open_outside(&uri);
                    args.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                super::open_outside(&take_uri(|uri| args.Uri(uri))?);
                args.SetHandled(true)?;
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, args| {
                if let Some(args) = args {
                    if has_failed(&args)? {
                        super::load_failed();
                    }
                    let mut success = windows::core::BOOL::default();
                    args.IsSuccess(&mut success)?;
                    if success.as_bool() {
                        crate::ui_thread::invoke(|_| rest());
                    }
                }
                if !with(|s| std::mem::replace(&mut s.loaded, true)) {
                    super::request_redraw();
                }
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                match kind {
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                        crate::ui_thread::invoke(|_| forget_page());
                        super::load_failed();
                    }
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => super::load_failed(),
                    _ => {}
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

fn has_failed(args: &ICoreWebView2NavigationCompletedEventArgs) -> windows::core::Result<bool> {
    let mut success = windows::core::BOOL::default();
    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
    unsafe {
        args.IsSuccess(&mut success)?;
        args.WebErrorStatus(&mut status)?;
    }
    let superseded = status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
        || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED;
    Ok(!success.as_bool() && !superseded)
}

fn forget_page() {
    let (page, portal) = with(|s| {
        s.loaded = false;
        s.resting = false;
        s.focused = false;
        s.placed = None;
        (s.page.take(), s.portal.take())
    });
    if let Some(portal) = portal {
        portal.remove();
    }
    drop(page);
}

fn attach(composition: ICoreWebView2CompositionController) -> windows::core::Result<()> {
    let controller: ICoreWebView2Controller = composition.cast()?;
    let webview = unsafe { controller.CoreWebView2()? };
    unsafe {
        if let Ok(controller) = controller.cast::<ICoreWebView2Controller2>() {
            controller.SetDefaultBackgroundColor(BACKGROUND)?;
        }
        if let Ok(controller) = controller.cast::<ICoreWebView2Controller3>() {
            controller.SetShouldDetectMonitorScaleChanges(false)?;
        }
        let settings = webview.Settings()?;
        settings.SetAreDevToolsEnabled(cfg!(debug_assertions))?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsZoomControlEnabled(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
            settings.SetAreBrowserAcceleratorKeysEnabled(false)?;
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings4>() {
            settings.SetIsGeneralAutofillEnabled(false)?;
            settings.SetIsPasswordAutosaveEnabled(false)?;
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings5>() {
            settings.SetIsPinchZoomEnabled(false)?;
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings6>() {
            settings.SetIsSwipeNavigationEnabled(false)?;
        }
        controller.SetIsVisible(false)?;
    }
    add_handlers(&composition, &webview)?;
    let script = HSTRING::from(with(|s| s.script.clone()));
    unsafe {
        webview.AddScriptToExecuteOnDocumentCreated(
            &script,
            &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(()))),
        )?;
    }
    let pending = with(|s| {
        s.page = Some(Page {
            composition,
            controller,
            webview: webview.clone(),
        });
        s.placed = None;
        s.pending_url.take()
    });
    if let Some(url) = pending {
        navigate(&webview, &url);
    }
    sync();
    Ok(())
}

fn cursor_style(id: u32) -> CursorStyle {
    match id {
        32513 => CursorStyle::IBeam,
        0 | 32649 => CursorStyle::PointingHand,
        32515 => CursorStyle::Crosshair,
        32644 => CursorStyle::ResizeLeftRight,
        32645 => CursorStyle::ResizeUpDown,
        32642 => CursorStyle::ResizeUpLeftDownRight,
        32643 => CursorStyle::ResizeUpRightDownLeft,
        32646 => CursorStyle::ClosedHand,
        32648 => CursorStyle::OperationNotAllowed,
        _ => CursorStyle::Arrow,
    }
}

fn set_cursor(cursor: CursorStyle) {
    if with(|s| std::mem::replace(&mut s.cursor, cursor)) != cursor {
        super::request_redraw();
    }
}

fn main_hwnd(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

pub fn set_frame(frame: Bounds<Pixels>, window: &mut Window) {
    let main = main_hwnd(window);
    with(|s| {
        s.frame = frame;
        s.scale = window.scale_factor();
        s.main = main;
    });
    start();
    sync();
}

fn placement(s: &State) -> Placement {
    let scaled = |value: Pixels| (f32::from(value) * s.scale).round() as i32;
    Placement {
        x: scaled(s.frame.origin.x),
        y: scaled(s.frame.origin.y),
        width: scaled(s.frame.size.width).max(0),
        height: scaled(s.frame.size.height).max(0),
        scale: s.scale,
        shown: s.shown,
    }
}

fn sync() {
    let main = with(|s| s.main);
    if main == 0 {
        return;
    }
    let Some(layer) = gpui_windows::native_layer(HWND(main as _)) else {
        return;
    };
    with(|s| {
        let Some(page) = s.page.as_ref() else {
            return;
        };
        if s.portal.as_ref().map(|p| p.generation) != Some(layer.generation) {
            match make_portal(&layer, &page.composition) {
                Ok(portal) => {
                    if let Some(old) = s.portal.replace(portal) {
                        old.remove();
                    }
                    s.placed = None;
                }
                Err(error) => {
                    log::error!("web profile portal: {error}");
                    return;
                }
            }
        }
        let target = placement(s);
        if s.placed == Some(target) {
            return;
        }
        s.placed = Some(target);
        let (Some(portal), Some(page)) = (s.portal.as_ref(), s.page.as_ref()) else {
            return;
        };
        let visible = target.shown && target.width > 0 && target.height > 0;
        unsafe {
            let _ = portal.visual.SetOffsetX2(target.x as f32);
            let _ = portal.visual.SetOffsetY2(target.y as f32);
            let _ = portal.clip.SetRight2(target.width as f32);
            let _ = portal.clip.SetBottom2(target.height as f32);
            let _ = portal.device.Commit();
            if let Ok(controller) = page.controller.cast::<ICoreWebView2Controller3>() {
                let _ = controller.SetRasterizationScale(target.scale as f64);
            }
            let _ = page.controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: target.width,
                bottom: target.height,
            });
            let _ = page.controller.SetIsVisible(visible);
        }
    });
}

fn make_portal(
    layer: &gpui_windows::NativeLayer,
    composition: &ICoreWebView2CompositionController,
) -> windows::core::Result<Portal> {
    unsafe {
        let visual = layer.device.CreateVisual()?;
        let clip = layer.device.CreateRectangleClip()?;
        visual.SetClip(&clip)?;
        layer.visual.AddVisual(&visual, false, None)?;
        composition.SetRootVisualTarget(&visual)?;
        layer.device.Commit()?;
        Ok(Portal {
            generation: layer.generation,
            device: layer.device.clone(),
            parent: layer.visual.clone(),
            visual,
            clip,
        })
    }
}

pub fn show(_cx: &mut App) {
    with(|s| s.shown = true);
    wake();
    sync();
}

pub fn hide(cx: &mut App) {
    if !with(|s| std::mem::take(&mut s.shown)) {
        return;
    }
    focus(false);
    sync();
    if let Some(main) = crate::shell::main_window(cx) {
        let _ = main.update(cx, |_, window, _| window.activate());
    }
}

pub fn paint(bounds: Bounds<Pixels>, window: &mut Window) {
    if with(|s| s.loaded && s.portal.is_some()) {
        window.paint_surface(bounds, SurfaceSource::WindowsHole);
    }
}

pub fn cursor() -> CursorStyle {
    with(|s| s.cursor)
}

fn virtual_keys(buttons: u32, modifiers: &Modifiers) -> COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS {
    let mut keys = buttons as i32;
    if modifiers.control {
        keys |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_CONTROL.0;
    }
    if modifiers.shift {
        keys |= COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_SHIFT.0;
    }
    COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(keys)
}

fn send(
    kind: COREWEBVIEW2_MOUSE_EVENT_KIND,
    position: (f32, f32),
    data: u32,
    modifiers: &Modifiers,
) {
    with(|s| {
        let Some(page) = s.page.as_ref() else {
            return;
        };
        let point = POINT {
            x: (position.0 * s.scale).round() as i32,
            y: (position.1 * s.scale).round() as i32,
        };
        let keys = virtual_keys(s.buttons, modifiers);
        unsafe {
            let _ = page.composition.SendMouseInput(kind, keys, data, point);
        }
    });
}

pub fn mouse_move(position: (f32, f32), modifiers: &Modifiers) {
    send(COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE, position, 0, modifiers);
}

pub fn leave() {
    send(
        COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE,
        (0.0, 0.0),
        0,
        &Modifiers::default(),
    );
}

fn button_bit(button: MouseButton) -> u32 {
    let key = match button {
        MouseButton::Left => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_LEFT_BUTTON,
        MouseButton::Right => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_RIGHT_BUTTON,
        MouseButton::Middle => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_MIDDLE_BUTTON,
        MouseButton::Navigate(NavigationDirection::Back) => {
            COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_X_BUTTON1
        }
        MouseButton::Navigate(NavigationDirection::Forward) => {
            COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_X_BUTTON2
        }
    };
    key.0 as u32
}

fn button_kind(button: MouseButton, down: bool) -> COREWEBVIEW2_MOUSE_EVENT_KIND {
    match (button, down) {
        (MouseButton::Left, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
        (MouseButton::Left, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
        (MouseButton::Right, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
        (MouseButton::Right, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
        (MouseButton::Middle, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
        (MouseButton::Middle, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
        (MouseButton::Navigate(_), true) => COREWEBVIEW2_MOUSE_EVENT_KIND_X_BUTTON_DOWN,
        (MouseButton::Navigate(_), false) => COREWEBVIEW2_MOUSE_EVENT_KIND_X_BUTTON_UP,
    }
}

pub fn mouse_button(position: (f32, f32), button: MouseButton, down: bool, modifiers: &Modifiers) {
    let bit = button_bit(button);
    let held = with(|s| {
        let held = s.buttons & bit != 0;
        if down {
            s.buttons |= bit;
        } else {
            s.buttons &= !bit;
        }
        held
    });
    if !down && !held {
        return;
    }
    if down {
        focus(true);
    }
    let data = match button {
        MouseButton::Navigate(NavigationDirection::Back) => 1,
        MouseButton::Navigate(NavigationDirection::Forward) => 2,
        _ => 0,
    };
    send(button_kind(button, down), position, data, modifiers);
}

pub fn scroll(position: (f32, f32), delta: ScrollDelta, modifiers: &Modifiers) {
    let (x, y) = match delta {
        ScrollDelta::Lines(lines) => (lines.x * WHEEL_LINE, lines.y * WHEEL_LINE),
        ScrollDelta::Pixels(pixels) => (
            f32::from(pixels.x) * WHEEL_PIXEL,
            f32::from(pixels.y) * WHEEL_PIXEL,
        ),
    };
    if y != 0.0 {
        send(
            COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL,
            position,
            y.round() as i32 as u32,
            modifiers,
        );
    }
    if x != 0.0 {
        send(
            COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL,
            position,
            (-x).round() as i32 as u32,
            modifiers,
        );
    }
}

pub fn focus(focused: bool) {
    let (controller, main) = with(|s| {
        if std::mem::replace(&mut s.focused, focused) == focused {
            return (None, 0);
        }
        (s.page.as_ref().map(|p| p.controller.clone()), s.main)
    });
    let Some(controller) = controller else {
        return;
    };
    unsafe {
        if focused {
            let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        } else if main != 0 {
            let _ = SetFocus(Some(HWND(main as _)));
        }
    }
}

pub fn key(_keystroke: &Keystroke, _down: bool) {}
