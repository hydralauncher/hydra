use std::cell::RefCell;

use gpui::{
    App, Bounds, CursorStyle, Keystroke, Modifiers, MouseButton, NavigationDirection, Pixels,
    ScrollDelta, SurfaceSource, Window,
};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler, CoreWebView2EnvironmentOptions,
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, CursorChangedEventHandler,
    ExecuteScriptCompletedHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, WebMessageReceivedEventHandler, take_pwstr,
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

use crate::hydra_cloud_page::native;
use crate::ui_thread;

const BROWSER_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

struct Portal {
    generation: u64,
    device: IDCompositionDevice,
    parent: IDCompositionVisual,
    visual: IDCompositionVisual,
    clip: IDCompositionRectangleClip,
}

struct Page {
    composition: ICoreWebView2CompositionController,
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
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
    shown: bool,
    focused: bool,
    frame: (f32, f32, f32, f32),
    scale: f32,
    main: isize,
    placed: Option<(i32, i32, i32, i32, u32)>,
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

pub fn open(url: &str, script: &str, _cx: &mut App) {
    let origin = super::origin_of(url);
    let webview = with(|s| {
        s.origin = origin;
        s.script = script.to_string();
        if s.page.is_none() {
            s.pending_url = Some(url.to_string());
        }
        s.page.as_ref().map(|page| page.webview.clone())
    });
    match webview {
        Some(webview) => {
            let url = HSTRING::from(url);
            if let Err(error) = unsafe { webview.Navigate(&url) } {
                log::error!("web profile navigate: {error}");
            }
        }
        None => start(),
    }
}

fn start() {
    let go = with(|s| {
        let go = s.main != 0 && s.page.is_none() && !s.creating && s.pending_url.is_some();
        if go {
            s.creating = true;
        }
        go
    });
    if go {
        create();
    }
}

fn language() -> String {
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

fn create() {
    let folder = hydra_db::paths::native_user_data()
        .map(|d| HSTRING::from(d.join("WebView2").as_os_str()))
        .unwrap_or_default();
    let options = CoreWebView2EnvironmentOptions::default();
    unsafe {
        options.set_additional_browser_arguments(BROWSER_ARGUMENTS.to_string());
        options.set_language(language());
    }
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|result, environment| {
            match result.and_then(|_| environment.ok_or_else(missing)) {
                Ok(environment) => create_controller(environment),
                Err(error) => {
                    log::error!("web profile environment: {error}");
                    with(|s| s.creating = false);
                }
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
        log::error!("web profile environment: {error}");
        with(|s| s.creating = false);
    }
}

fn create_controller(environment: ICoreWebView2Environment) {
    let main = with(|s| s.main);
    let environment = match environment.cast::<ICoreWebView2Environment3>() {
        Ok(environment) => environment,
        Err(error) => {
            log::error!("web profile: WebView2 has no visual hosting: {error}");
            with(|s| s.creating = false);
            return;
        }
    };
    let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(
        |result, composition| {
            with(|s| s.creating = false);
            match result.and_then(|_| composition.ok_or_else(missing)) {
                Ok(composition) => {
                    if let Err(error) = attach(composition) {
                        log::error!("web profile webview: {error}");
                    }
                }
                Err(error) => log::error!("web profile webview: {error}"),
            }
            Ok(())
        },
    ));
    let started =
        unsafe { environment.CreateCoreWebView2CompositionController(HWND(main as _), &handler) };
    if let Err(error) = started {
        log::error!("web profile webview: {error}");
        with(|s| s.creating = false);
    }
}

fn attach(composition: ICoreWebView2CompositionController) -> windows::core::Result<()> {
    let controller: ICoreWebView2Controller = composition.cast()?;
    let webview = unsafe { controller.CoreWebView2()? };
    unsafe {
        if let Ok(controller) = controller.cast::<ICoreWebView2Controller2>() {
            controller.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 255,
                R: 0x12,
                G: 0x12,
                B: 0x12,
            })?;
        }
        if let Ok(controller) = controller.cast::<ICoreWebView2Controller3>() {
            controller.SetShouldDetectMonitorScaleChanges(false)?;
        }
        let settings = webview.Settings()?;
        settings.SetAreDevToolsEnabled(true)?;
        settings.SetIsStatusBarEnabled(false)?;
        controller.SetIsVisible(false)?;

        let mut token = 0i64;
        composition.add_CursorChanged(
            &CursorChangedEventHandler::create(Box::new(|sender, _| {
                if let Some(sender) = sender {
                    let mut id = 0u32;
                    if sender.SystemCursorId(&mut id).is_ok() {
                        set_cursor(cursor_style(id));
                    }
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
                let mut source = PWSTR::null();
                args.Source(&mut source)?;
                let source = take_pwstr(source);
                if super::origin_of(&source) != with(|s| s.origin.clone()) {
                    return Ok(());
                }
                let mut message = PWSTR::null();
                if args.TryGetWebMessageAsString(&mut message).is_ok() {
                    let message = take_pwstr(message);
                    ui_thread::invoke(move |cx| super::super::on_message(&message, cx));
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
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                let origin = with(|s| s.origin.clone());
                if uri != "about:blank" && !super::same_origin(&uri, &origin) {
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
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                super::open_outside(&take_pwstr(uri));
                args.SetHandled(true)?;
                Ok(())
            })),
            &mut token,
        )?;
        webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, _| {
                if !with(|s| std::mem::replace(&mut s.loaded, true)) {
                    ui_thread::invoke(super::super::redraw);
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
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
        let url = HSTRING::from(url);
        unsafe { webview.Navigate(&url)? };
    }
    sync();
    Ok(())
}

fn cursor_style(id: u32) -> CursorStyle {
    match id {
        32513 => CursorStyle::IBeam,
        32649 => CursorStyle::PointingHand,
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
        ui_thread::invoke(super::super::redraw);
    }
}

pub fn set_frame(frame: (f32, f32, f32, f32), window: &mut Window) {
    let main = native::main_hwnd(window);
    with(|s| {
        s.frame = frame;
        s.scale = window.scale_factor();
        s.main = main;
    });
    start();
    sync();
}

fn sync() {
    let main = with(|s| s.main);
    if main == 0 {
        return;
    }
    let layer = gpui_windows::native_layer(HWND(main as _));
    with(|s| {
        let (Some(page), Some(layer)) = (s.page.as_ref(), layer) else {
            return;
        };
        if s.portal.as_ref().map(|p| p.generation) != Some(layer.generation) {
            match make_portal(&layer, &page.composition) {
                Ok(portal) => {
                    if let Some(old) = s.portal.replace(portal) {
                        unsafe {
                            let _ = old.parent.RemoveVisual(&old.visual);
                            let _ = old.device.Commit();
                        }
                    }
                    s.placed = None;
                }
                Err(error) => {
                    log::error!("web profile portal: {error}");
                    return;
                }
            }
        }
        let Some(portal) = s.portal.as_ref() else {
            return;
        };
        let (x, y, w, h) = s.frame;
        let scale = s.scale;
        let rect = (
            (x * scale).round() as i32,
            (y * scale).round() as i32,
            (w * scale).round().max(0.0) as i32,
            (h * scale).round().max(0.0) as i32,
            (scale * 1000.0) as u32 | (s.shown as u32) << 31,
        );
        if s.placed == Some(rect) {
            return;
        }
        s.placed = Some(rect);
        let (x, y, w, h, _) = rect;
        let visible = s.shown && w > 0 && h > 0;
        unsafe {
            let _ = portal.visual.SetOffsetX2(x as f32);
            let _ = portal.visual.SetOffsetY2(y as f32);
            let _ = portal.clip.SetRight2(w as f32);
            let _ = portal.clip.SetBottom2(h as f32);
            let _ = portal.device.Commit();
            if let Ok(controller) = page.controller.cast::<ICoreWebView2Controller3>() {
                let _ = controller.SetRasterizationScale(scale as f64);
            }
            let _ = page.controller.SetBounds(RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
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

pub fn main_moved() {}

pub fn show(_cx: &mut App) {
    with(|s| {
        s.shown = true;
        s.placed = None;
    });
    sync();
}

pub fn hide(cx: &mut App) {
    let was = with(|s| {
        s.placed = None;
        std::mem::take(&mut s.shown)
    });
    if !was {
        return;
    }
    focus(false);
    sync();
    if let Some(main) = crate::shell::main_window(cx) {
        let _ = main.update(cx, |_, window, _| window.activate());
    }
}

pub fn ready() -> bool {
    with(|s| s.loaded && s.page.is_some() && s.portal.is_some())
}

pub fn paint(bounds: Bounds<Pixels>, window: &mut Window) {
    if ready() {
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
    (match button {
        MouseButton::Left => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_LEFT_BUTTON,
        MouseButton::Right => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_RIGHT_BUTTON,
        MouseButton::Middle => COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_MIDDLE_BUTTON,
        MouseButton::Navigate(NavigationDirection::Back) => {
            COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_X_BUTTON1
        }
        MouseButton::Navigate(NavigationDirection::Forward) => {
            COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_X_BUTTON2
        }
    })
    .0 as u32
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
    let kind = match (button, down) {
        (MouseButton::Left, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
        (MouseButton::Left, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
        (MouseButton::Right, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
        (MouseButton::Right, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
        (MouseButton::Middle, true) => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
        (MouseButton::Middle, false) => COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
        (MouseButton::Navigate(_), true) => COREWEBVIEW2_MOUSE_EVENT_KIND_X_BUTTON_DOWN,
        (MouseButton::Navigate(_), false) => COREWEBVIEW2_MOUSE_EVENT_KIND_X_BUTTON_UP,
    };
    let data = match button {
        MouseButton::Navigate(NavigationDirection::Back) => 1,
        MouseButton::Navigate(NavigationDirection::Forward) => 2,
        _ => 0,
    };
    send(kind, position, data, modifiers);
}

pub fn scroll(position: (f32, f32), delta: ScrollDelta, modifiers: &Modifiers) {
    let (x, y) = match delta {
        ScrollDelta::Lines(lines) => (lines.x * 40.0, lines.y * 40.0),
        ScrollDelta::Pixels(pixels) => (f32::from(pixels.x) * 1.2, f32::from(pixels.y) * 1.2),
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

pub fn evaluate(script: &str) {
    let Some(webview) = with(|s| s.page.as_ref().map(|page| page.webview.clone())) else {
        return;
    };
    let script = HSTRING::from(script);
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    if let Err(error) = unsafe { webview.ExecuteScript(&script, &done) } {
        log::error!("web profile script: {error}");
    }
}

pub fn key(_keystroke: &Keystroke, _down: bool) {}
