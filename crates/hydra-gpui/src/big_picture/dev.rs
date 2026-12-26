//! Test hooks for the Big Picture window, so a window at an exact client
//! size can be driven by a script and captured.
//!
//! - `HYDRA_BP_SIZE=1920x1080` (with `--big-picture`): a plain window of
//!   that client size instead of fullscreen. Its input counts as active
//!   while it is not focused, so a script drives it from behind other
//!   windows. With `--hidden` it is a background test window: shown
//!   without taking the focus (`SW_SHOWNOACTIVATE`), silent, the main
//!   window never shown, not even when it closes. `tools/window-shot.ps1`
//!   (PrintWindow) captures it while it is covered; `-ToBack` sends it
//!   behind the other windows.
//! - `HYDRA_BP_PATH=/library`: the first route, over the preferences.
//! - `HYDRA_BP_FREEZE=1`: endless hero drifts stand at their first frame.
//! - `HYDRA_BP_SCRIPT="wait 1500; shot C:\out\home.png; key down; wait 300;
//!   shot C:\out\down.png; quit"`: commands run in order once the window is
//!   open:
//!   - `wait <ms>`
//!   - `key <keystroke>`: a GPUI keystroke through the window's own key
//!     handling (`down`, `enter`, `escape`, `shift-tab`, `a`)
//!   - `pad <input>`: a navigation input as the gamepad would send it (the
//!     names of `nav::input::NavInput`: `up`, `confirm`, `back`, `lb`, ...)
//!   - `nav <path>`: navigate
//!   - `focus <sel>`: focuses a focus item (the navigation follows in
//!     gamepad mode); `navfocus <sel>`: the navigation's focus in any mode.
//!     `<sel>` is `#id`, `[id^=prefix]` or a bare id
//!   - `focustext <text>`, `navfocustext <text>`, `presstext <text>`: the
//!     focus item showing exactly that text
//!   - `press <sel>`: clicks a focus item
//!   - `scroll <id|page> <top>`: a scroll box's scroll top, at once
//!     (`page` is the page content's own box)
//!   - `move <x> <y>`, `click <x> <y>`: the mouse, through the window's own
//!     event handling (a move switches to mouse mode)
//!   - `drag <x1> <y1> <x2> <y2> <ms>`: the left button held from one point
//!     to the other, a move every 1/60 s
//!   - `dump <file>`: the focus tree and every focus item's rectangle, JSON
//!   - `shot <file.png>`: the last presented frame of the client area
//!     (PrintWindow, as `tools/window-shot.ps1` does; Windows only)
//!   - `measure <size> <weight> <text>`: prints the shaped width of a text
//!     in Space Grotesk; wrap the text in backticks to keep edge spaces,
//!     `…` is the ellipsis
//!   - `cursor`: prints whether the OS cursor is showing (the display count
//!     of the UI thread) and the input mode
//!   - `controller ..`, `around ..`: pretend controllers and surroundings
//!     (`crate::controllers::dev`)
//!   - `quit`

use std::cell::Cell;
use std::time::Duration;

const CURSOR_REDRAW_WAIT_MS: u64 = 100;

use gpui::{AnyWindowHandle, App, AppContext};

thread_local! {
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    /// Buttons that are not focus items (the settings tabs) by their text,
    /// as last drawn: `presstext` clicks them, `focustext` focuses them
    /// (nothing to draw).
    static PLAIN_BUTTONS: std::cell::RefCell<std::collections::HashMap<String, super::nav::Handler>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

static SCRIPT_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A button that is not a focus item, drawn with `text` (kept only while a
/// test script runs).
pub fn plain_button(text: &str, click: &super::nav::Handler) {
    if SCRIPT_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
        PLAIN_BUTTONS.with(|b| b.borrow_mut().insert(text.to_string(), click.clone()));
    }
}

fn plain_button_by_text(text: &str) -> Option<super::nav::Handler> {
    PLAIN_BUTTONS.with(|b| b.borrow().get(text.trim()).cloned())
}

/// `--hidden` at startup (main.rs).
pub fn set_hidden(hidden: bool) {
    HIDDEN.with(|h| h.set(hidden));
}

/// `HYDRA_BP_SIZE=WxH`: the client size of a windowed Big Picture.
pub fn fixed_size() -> Option<(f32, f32)> {
    let value = std::env::var("HYDRA_BP_SIZE").ok()?;
    let (w, h) = value.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// The background test window: a fixed size and `--hidden`.
pub fn hidden() -> bool {
    fixed_size().is_some() && HIDDEN.with(Cell::get)
}

/// A test window's input is live without the window focus (a script
/// drives it from behind the other windows).
pub fn input_always_active() -> bool {
    fixed_size().is_some()
}

/// `HYDRA_BP_PATH`
pub fn start_path() -> Option<String> {
    std::env::var("HYDRA_BP_PATH")
        .ok()
        .filter(|p| !p.is_empty())
}

/// `HYDRA_BP_SCRIPT`, once the window is open.
pub fn run_script(window: AnyWindowHandle, cx: &mut App) {
    let Ok(script) = std::env::var("HYDRA_BP_SCRIPT") else {
        return;
    };
    let commands: Vec<String> = script
        .split(';')
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    if commands.iter().any(|c| c.starts_with("bounds ")) {
        super::components::fx::record_exact(true);
    }
    SCRIPT_RUNNING.store(true, std::sync::atomic::Ordering::Relaxed);
    cx.spawn(async move |cx| {
        for command in commands {
            if std::env::var_os("HYDRA_BP_TRACE").is_some() {
                // the commands on the traces' clock (a press's start)
                eprintln!(
                    "bp trace script t={:.1} {command}",
                    trace_ms(std::time::Instant::now())
                );
            }
            let (name, arg) = match command.split_once(char::is_whitespace) {
                Some((name, arg)) => (name, arg.trim()),
                None => (command.as_str(), ""),
            };
            match name {
                "wait" => {
                    let ms = arg.parse().unwrap_or(0);
                    cx.background_executor()
                        .timer(Duration::from_millis(ms))
                        .await;
                }
                "waitimages" => {
                    // every picture asked for (the art store's and the
                    // image caches' jobs) loaded or failed, checked every
                    // 50 ms until three checks in a row see none loading (a
                    // finished picture is drawn on the next frame and may
                    // ask for others), at most `arg` ms (10 s)
                    let timeout = Duration::from_millis(arg.parse().unwrap_or(10_000));
                    let started = std::time::Instant::now();
                    let mut quiet = 0;
                    loop {
                        let loading = super::pages::library::art::in_flight()
                            + crate::images::IN_FLIGHT.load(std::sync::atomic::Ordering::Relaxed);
                        quiet = if loading == 0 { quiet + 1 } else { 0 };
                        if quiet >= 3 {
                            eprintln!(
                                "bp script: waitimages {} ms",
                                started.elapsed().as_millis()
                            );
                            break;
                        }
                        if started.elapsed() >= timeout {
                            eprintln!("bp script: waitimages timed out, {loading} loading");
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(50))
                            .await;
                    }
                }
                "key" | "keydown" | "keyup" => {
                    // `key`: down and up; `keydown` holds
                    let arg = arg.to_string();
                    let name = name.to_string();
                    let _ =
                        cx.update_window(window, |_, window, cx| {
                            match gpui::Keystroke::parse(&arg) {
                                Ok(keystroke) => {
                                    if name != "keyup" {
                                        window.dispatch_keystroke(keystroke.clone(), cx);
                                    }
                                    if name != "keydown" {
                                        window.dispatch_event(
                                            gpui::PlatformInput::KeyUp(gpui::KeyUpEvent {
                                                keystroke,
                                            }),
                                            cx,
                                        );
                                    }
                                }
                                Err(error) => eprintln!("bp script: key {arg:?}: {error}"),
                            }
                        });
                }
                "pad" => {
                    let arg = arg.to_string();
                    // not inside the root's update: the handlers update it
                    let _ = cx.update_window(window, |_, window, cx| pad(&arg, window, cx));
                }
                "nav" => {
                    let arg = arg.to_string();
                    let _ = cx.update(|cx| super::navigate(&arg, cx));
                }
                "focus" | "navfocus" | "focustext" | "navfocustext" => {
                    // a plain focus (the navigation follows in gamepad
                    // mode) or the navigation's focus
                    let id = if name.ends_with("text") {
                        by_text(arg)
                    } else {
                        resolve(arg)
                    };
                    let Some(id) = id else {
                        if name == "focustext" && plain_button_by_text(arg).is_some() {
                            // a plain button: not a focus item, nothing
                            // moves or draws
                            eprintln!(
                                "bp script: {name} {arg:?}: a plain button, DOM focus only"
                            );
                        } else {
                            eprintln!("bp script: {name} {arg:?}: no focus item");
                        }
                        continue;
                    };
                    let nav_focus = name.starts_with("nav");
                    let _ = cx.update_window(window, |_, window, _| {
                        let landed = (nav_focus
                            || super::nav::input_mode()
                                == hydra_bp_nav::input_mode::InputMode::Gamepad)
                            && super::nav::set_focus(&id, window).as_deref() == Some(id.as_str());
                        if !landed && !nav_focus {
                            // the plain focus and its scroll where the
                            // navigation doesn't follow
                            if super::nav::dom_focus(&id) {
                                eprintln!("bp script: {name} {id:?}: DOM focus only");
                            }
                        } else if !landed {
                            eprintln!("bp script: {name} {id:?}: the focus did not land");
                        }
                        window.refresh();
                    });
                }
                "press" | "presstext" => {
                    // a click on a focus item
                    let id = if name == "presstext" {
                        by_text(arg)
                    } else {
                        resolve(arg)
                    };
                    let Some(id) = id else {
                        if let Some(click) =
                            (name == "presstext").then(|| plain_button_by_text(arg)).flatten()
                        {
                            let _ = cx.update_window(window, |_, window, cx| {
                                (click.0)(window, cx);
                                window.refresh();
                            });
                        } else {
                            eprintln!("bp script: {name} {arg:?}: no focus item");
                        }
                        continue;
                    };
                    let _ = cx.update_window(window, |_, window, cx| {
                        if !super::nav::click_item(&id, window, cx) {
                            eprintln!("bp script: {name} {id:?}: no clickable focus item");
                        }
                    });
                }
                "scroll" => {
                    // scroll <container id | page> <top>: the scroll top, at once
                    let mut parts = arg.split_whitespace();
                    let (Some(id), Some(top)) = (
                        parts.next(),
                        parts.next().and_then(|t| t.parse::<f32>().ok()),
                    ) else {
                        eprintln!("bp script: scroll <id|page> <top>");
                        continue;
                    };
                    let id = id.to_string();
                    let _ = cx.update_window(window, |_, window, _| {
                        match super::nav::set_scroll_top(&id, top) {
                            Some((top, max)) => {
                                eprintln!("bp script: scroll {id} {{top: {top}, max: {max}}}")
                            }
                            None => eprintln!("bp script: scroll {id:?}: no such scroll box"),
                        }
                        window.refresh();
                    });
                }
                // a press, a move with the left button held, a release (the
                // downloads page's drag and drop)
                "mousedown" | "dragmove" | "mouseup" => {
                    let mut parts = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                    let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
                        eprintln!("bp script: {name} <x> <y>");
                        continue;
                    };
                    let name = name.to_string();
                    let _ = cx.update_window(window, |_, window, cx| {
                        let position = gpui::point(gpui::px(x), gpui::px(y));
                        let event = match name.as_str() {
                            "mousedown" => gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                button: gpui::MouseButton::Left,
                                position,
                                modifiers: Default::default(),
                                click_count: 1,
                                first_mouse: false,
                            }),
                            "dragmove" => gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position,
                                pressed_button: Some(gpui::MouseButton::Left),
                                modifiers: Default::default(),
                            }),
                            _ => gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                button: gpui::MouseButton::Left,
                                position,
                                modifiers: Default::default(),
                                click_count: 1,
                            }),
                        };
                        window.dispatch_event(event, cx);
                        window.refresh();
                    });
                }
                "drag" => {
                    // drag <x1> <y1> <x2> <y2> <ms>: a move to the start,
                    // the left button down, one move with it held every
                    // 1/60 s (evenly spaced, the last at x2, y2 after <ms>),
                    // the release at once
                    let v: Vec<f32> = arg
                        .split_whitespace()
                        .filter_map(|v| v.parse::<f32>().ok())
                        .collect();
                    let [x1, y1, x2, y2, ms] = v[..] else {
                        eprintln!("bp script: drag <x1> <y1> <x2> <y2> <ms>");
                        continue;
                    };
                    let steps = ((ms / (1000. / 60.)).round() as usize).max(1);
                    let send = |input: gpui::PlatformInput, what: &str, cx: &mut gpui::AsyncApp| {
                        let what = what.to_string();
                        let _ = cx.update_window(window, |_, window, cx| {
                            eprintln!(
                                "bp script: drag {what} t={:.1}",
                                trace_ms(std::time::Instant::now())
                            );
                            window.dispatch_event(input, cx);
                            window.refresh();
                        });
                    };
                    let at = |x: f32, y: f32| gpui::point(gpui::px(x), gpui::px(y));
                    send(
                        gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                            position: at(x1, y1),
                            pressed_button: None,
                            modifiers: Default::default(),
                        }),
                        &format!("move {x1} {y1}"),
                        cx,
                    );
                    send(
                        gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                            button: gpui::MouseButton::Left,
                            position: at(x1, y1),
                            modifiers: Default::default(),
                            click_count: 1,
                            first_mouse: false,
                        }),
                        &format!("down {x1} {y1}"),
                        cx,
                    );
                    let start = std::time::Instant::now();
                    for i in 1..=steps {
                        let f = i as f32 / steps as f32;
                        let deadline = start + Duration::from_secs_f32(ms * f / 1000.);
                        let now = std::time::Instant::now();
                        if deadline > now {
                            cx.background_executor().timer(deadline - now).await;
                        }
                        // whole pixels, as a real mouse gives
                        let (x, y) = (
                            (x1 + (x2 - x1) * f).floor(),
                            (y1 + (y2 - y1) * f).floor(),
                        );
                        send(
                            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position: at(x, y),
                                pressed_button: Some(gpui::MouseButton::Left),
                                modifiers: Default::default(),
                            }),
                            &format!("held {x:.1} {y:.1}"),
                            cx,
                        );
                    }
                    send(
                        gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                            button: gpui::MouseButton::Left,
                            position: at(x2, y2),
                            modifiers: Default::default(),
                            click_count: 1,
                        }),
                        &format!("up {x2} {y2}"),
                        cx,
                    );
                }
                "move" | "click" => {
                    // the mouse through the window's own event handling
                    let mut parts = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                    let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
                        eprintln!("bp script: {name} <x> <y>");
                        continue;
                    };
                    let click = name == "click";
                    let _ = cx.update_window(window, |_, window, cx| {
                        let position = gpui::point(gpui::px(x), gpui::px(y));
                        window.dispatch_event(
                            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position,
                                pressed_button: None,
                                modifiers: Default::default(),
                            }),
                            cx,
                        );
                        if click {
                            for down in [true, false] {
                                let event = if down {
                                    gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                        button: gpui::MouseButton::Left,
                                        position,
                                        modifiers: Default::default(),
                                        click_count: 1,
                                        first_mouse: false,
                                    })
                                } else {
                                    gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                        button: gpui::MouseButton::Left,
                                        position,
                                        modifiers: Default::default(),
                                        click_count: 1,
                                    })
                                };
                                window.dispatch_event(event, cx);
                            }
                        }
                        window.refresh();
                    });
                }
                "dump" => {
                    let arg = arg.to_string();
                    let _ = cx.update_window(window, |_, window, cx| {
                        window.draw(cx).clear(cx);
                        if let Some(root) = super::root() {
                            let json = root.update(cx, |root, cx| root.dev_dump(window, cx));
                            match std::fs::write(&arg, json) {
                                Ok(()) => eprintln!("bp script: wrote {arg}"),
                                Err(error) => eprintln!("bp script: dump {arg}: {error}"),
                            }
                        }
                    });
                }
                "shot" => shot(window, arg, cx),
                "diagnostics" => {
                    // the overlay's launcher button (open | close)
                    super::components::diagnostics::set_open(arg == "open");
                    let _ = cx.update_window(window, |_, window, _| window.refresh());
                }
                "toast" => {
                    // the component lab's toast buttons
                    let arg = arg.to_string();
                    let _ = cx.update(|cx| lab_toast(&arg, cx));
                }
                "bounds" => {
                    // bounds <key prefix>: every probe under that prefix,
                    // unsnapped (x, y, width, height)
                    for key in super::components::fx::exact_keys(arg) {
                        if let Some(b) = super::components::fx::exact_bounds(&key) {
                            eprintln!(
                                "bp script: bounds {key} {} {} {} {}",
                                f32::from(b.origin.x),
                                f32::from(b.origin.y),
                                f32::from(b.size.width),
                                f32::from(b.size.height)
                            );
                        }
                    }
                }
                "measure" => {
                    // measure <size> <weight> <text>: the shaped advance
                    // width
                    let mut parts = arg.splitn(3, ' ');
                    let (Some(size), Some(weight), Some(text)) = (
                        parts.next().and_then(|s| s.parse::<f32>().ok()),
                        parts.next().and_then(|w| w.parse::<f32>().ok()),
                        parts.next(),
                    ) else {
                        eprintln!("bp script: measure <size> <weight> <text>");
                        continue;
                    };
                    // `ls=<px> ` before the text: a letter spacing
                    let (spacing, text) = match text
                        .strip_prefix("ls=")
                        .and_then(|rest| rest.split_once(' '))
                    {
                        Some((ls, text)) => (ls.parse::<f32>().ok(), text),
                        None => (None, text),
                    };
                    // `text` in backticks keeps its edge spaces
                    let text = text.trim_matches('`').replace("\\u2026", "\u{2026}");
                    let text = gpui::SharedString::from(text);
                    let _ = cx.update_window(window, |_, window, _| {
                        let mut style = window.text_style();
                        style.font_family = super::theme::FONT.into();
                        style.font_size = gpui::px(size).into();
                        style.font_weight = gpui::FontWeight(weight);
                        style.letter_spacing = spacing.map(gpui::px);
                        let run = style.to_run(text.len());
                        let line =
                            window
                                .text_system()
                                .shape_line(text.clone(), gpui::px(size), &[run]);
                        // the text element's path (a document)
                        let doc = window
                            .text_system()
                            .shape_text_with_options(
                                text.clone(),
                                gpui::px(size),
                                &[style.to_run(text.len())],
                                Default::default(),
                            )
                            .map(|d| f32::from(d.width()))
                            .unwrap_or(-1.);
                        // laid out again in the width it measured (taffy's
                        // second pass: a definite alignment width)
                        let aligned = window
                            .text_system()
                            .shape_text_with_options(
                                text.clone(),
                                gpui::px(size),
                                &[style.to_run(text.len())],
                                gpui::TextLayoutOptions {
                                    alignment_width: Some(gpui::px(
                                        (doc * 64.).ceil() / 64.,
                                    )),
                                    ..Default::default()
                                },
                            )
                            .map(|d| f32::from(d.width()))
                            .unwrap_or(-1.);
                        // an anonymous paragraph's path (`layout_inline`)
                        let runs = [style.to_run(text.len())];
                        let styles = [gpui::InlineTextStyle {
                            range: 0..text.len(),
                            font_size: gpui::px(size),
                            line_height: gpui::px(size * 1.3),
                        }];
                        let inline = window.text_system().layout_inline(gpui::InlineLayoutRequest {
                            text: text.as_ref(),
                            runs: &runs,
                            text_styles: &styles,
                            boxes: &[],
                            font_size: gpui::px(size),
                            line_height: gpui::px(size * 1.3),
                            text_metrics: Default::default(),
                            options: Default::default(),
                            bidi_scopes: &[],
                        });
                        eprintln!(
                            "bp script: measure {text:?} {} (document {doc}, aligned {aligned}, inline {})",
                            f32::from(line.width),
                            f32::from(inline.size.width)
                        );
                    });
                }
                "cursor" => {
                    cx.background_executor()
                        .timer(Duration::from_millis(CURSOR_REDRAW_WAIT_MS))
                        .await;
                    let showing = cx.update(|cx| super::nav::cursor::showing(cx));
                    eprintln!(
                        "bp script: cursor showing={showing:?} mode={:?}",
                        super::nav::input_mode()
                    );
                }
                "quit" => {
                    super::nav::gamepad::stop();
                    let _ = cx.update(|cx| cx.quit());
                    return;
                }
                other => {
                    if !crate::controllers::dev::run(other, arg, cx).await {
                        eprintln!("bp script: unknown command {other:?}");
                    }
                }
            }
        }
    })
    .detach();
}

/// A script's selector to a focus item id: `#id`, `[id^=prefix]` (the
/// first mounted match), a bare id, or one of the known class selectors.
fn resolve(selector: &str) -> Option<String> {
    let selector = selector.split_whitespace().next()?.trim();
    match selector {
        ".header__search-trigger" => return Some("header-search-input".into()),
        "page" => return None,
        _ => {}
    }
    if let Some(rest) = selector.strip_prefix("[id^=") {
        let prefix = rest.trim_end_matches(']').trim_matches(['"', '\'']);
        return super::nav::mounted_items()
            .into_iter()
            .map(|(id, _, _)| id)
            .find(|id| id.starts_with(prefix));
    }
    Some(selector.strip_prefix('#').unwrap_or(selector).to_string())
}

/// `presstext` / `focustext`: the first mounted focus item whose visible
/// text is exactly `text` (laid out ones first).
fn by_text(text: &str) -> Option<String> {
    let text = text.trim();
    let items = super::nav::mounted_items();
    items
        .iter()
        .find(|(_, label, rect)| label.as_deref().map(str::trim) == Some(text) && rect.is_some())
        .or_else(|| {
            items
                .iter()
                .find(|(_, label, _)| label.as_deref().map(str::trim) == Some(text))
        })
        .map(|(id, _, _)| id.clone())
}

/// `toast <basic|fallback|accent|action|library-added|library-removed|error>`:
/// the component lab's toast buttons, with a sample game's picture and
/// accent color (Balatro, steam 2379780).
pub(in crate::big_picture) fn lab_toast(kind: &str, cx: &mut App) {
    use super::components::toast;
    use hydra_bp_data::toast::{ToastAction, ToastOptions};
    const IMAGE: &str = "https://shared.steamstatic.com/store_item_assets/steam/apps/2379780/library_600x900_2x.jpg";
    const COLOR: &str = "rgb(1, 111, 213)";
    let image = Some(IMAGE.to_string());
    let opts = |message: &str, color: bool| ToastOptions {
        message: Some(message.to_string()),
        image_url: image.clone(),
        color: color.then(|| COLOR.to_string()),
        ..ToastOptions::default()
    };
    match kind {
        "basic" => toast::show_success(
            "New friend request",
            opts("Irlan has sent you a friend request.", false),
            cx,
        ),
        "fallback" => toast::show_warning(
            "Controller battery running low",
            ToastOptions {
                message: Some("Plug it in now so your session keeps going uninterrupted.".into()),
                ..ToastOptions::default()
            },
            cx,
        ),
        "accent" => toast::show_success(
            "Download finished - Balatro",
            opts("Install now and jump back in right away.", true),
            cx,
        ),
        "action" => toast::show_success(
            "Download finished - Balatro",
            ToastOptions {
                action: Some(ToastAction {
                    label: "Install".into(),
                    on_click: super::nav::Handler::new(|_, _| {}),
                }),
                ..opts("Install now and start playing.", true)
            },
            cx,
        ),
        "library-added" => toast::show_success(
            "Balatro was added to your library",
            opts(
                "Ready to launch from your collection whenever you want.",
                true,
            ),
            cx,
        ),
        "library-removed" => toast::show_success(
            "Balatro was removed from your library",
            opts("You can add it back anytime from the catalogue.", true),
            cx,
        ),
        "error" => toast::show_error(
            "Unable to sync cloud save",
            opts(
                "Hydra couldn't reach the cloud right now. Try again in a few minutes.",
                false,
            ),
            cx,
        ),
        // an integration's saved token, which no test saves: the confetti
        "confetti" => toast::show_success(
            "Real-Debrid connected",
            ToastOptions {
                celebration: Some(hydra_bp_data::toast::Celebration::Confetti),
                ..ToastOptions::default()
            },
            cx,
        ),
        other => eprintln!("bp script: toast {other:?}: unknown"),
    }
}

/// `HYDRA_BP_FREEZE=1`: the endless hero drifts stand at their first frame,
/// so captures seconds apart compare.
pub fn frozen() -> bool {
    std::env::var("HYDRA_BP_FREEZE").is_ok_and(|v| v == "1")
}

/// `HYDRA_BP_DEBUG_COVERS=1`: the library covers log their picture size
/// against the bounds they are painted in (`bp cover ...`).
pub fn debug_covers() -> bool {
    std::env::var("HYDRA_BP_DEBUG_COVERS").is_ok_and(|v| v == "1")
}

/// `HYDRA_BP_TRACE_CAROUSEL=1`: every carousel frame while it moves or is
/// held is logged (`bp carousel <region> t=<ms> x=<translate>`), with the
/// script's drag events on the same clock ([`trace_ms`]).
pub fn trace_carousel() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("HYDRA_BP_TRACE_CAROUSEL").is_ok_and(|v| v == "1"))
}

/// `HYDRA_BP_TRACE=<kinds>` (comma-separated: `modal`, `media`, or `all`):
/// transitions of those kinds log every rendered frame while their value
/// moves, as `bp trace <kind> <name> t=<ms> v=<value>` on the [`trace_ms`]
/// clock (the frame's render time: exact durations, where an outside
/// recorder sees a frame only every 60-95 ms). `achievements`: the
/// achievements page's focus scroll plan, its scroll top and virtual range
/// per frame, and each entry's measured height when it changes.
pub fn trace_on(kind: &str) -> bool {
    static KINDS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    KINDS
        .get_or_init(|| {
            std::env::var("HYDRA_BP_TRACE")
                .unwrap_or_default()
                .split(',')
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect()
        })
        .iter()
        .any(|k| k == kind || k == "all")
}

/// Log `name`'s `value` this frame under [`trace_on`]`(kind)` when it
/// changed since the last frame logged (its first and last values
/// included, so a run's start and end frames are both in the log).
pub fn trace(kind: &str, name: &str, value: f32) {
    if !trace_on(kind) {
        return;
    }
    thread_local! {
        static LAST: std::cell::RefCell<std::collections::HashMap<String, f32>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let key = format!("{kind} {name}");
    let changed = LAST.with(|last| {
        let mut last = last.borrow_mut();
        let changed = last.get(&key).is_none_or(|v| (v - value).abs() > 1e-6);
        last.insert(key.clone(), value);
        changed
    });
    if changed {
        let t = trace_ms(std::time::Instant::now());
        eprintln!("bp trace {key} t={t:.1} v={value:.4}");
    }
}

/// Milliseconds from the first call (the traces' clock).
pub fn trace_ms(now: std::time::Instant) -> f64 {
    static ZERO: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let zero = *ZERO.get_or_init(|| now);
    now.saturating_duration_since(zero).as_secs_f64() * 1000.
}

/// `pad <input>`: `up`, `down`, `left`, `right` (a direction), or a
/// button name for a press and release (`a`, `b`, `x`, `y`, `start`,
/// `select`, `lb`, `rb`, `lt`, `rt`, `l3`, `r3`); `+a` / `-a` press or
/// release only.
fn pad(input: &str, window: &mut gpui::Window, cx: &mut App) {
    use super::nav::input::{NavInput, PadButton, dispatch};
    use hydra_bp_nav::FocusDirection;
    let direction = match input {
        "up" => Some(FocusDirection::Up),
        "down" => Some(FocusDirection::Down),
        "left" => Some(FocusDirection::Left),
        "right" => Some(FocusDirection::Right),
        _ => None,
    };
    if let Some(direction) = direction {
        // a fake standard gamepad's D-pad press: `NavInput::AnyButtonPress`,
        // the direction, then the store's edges
        let button = match direction {
            FocusDirection::Up => PadButton::DpadUp,
            FocusDirection::Down => PadButton::DpadDown,
            FocusDirection::Left => PadButton::DpadLeft,
            FocusDirection::Right => PadButton::DpadRight,
        };
        dispatch(NavInput::AnyButtonPress, window, cx);
        dispatch(NavInput::Direction(direction), window, cx);
        dispatch(
            NavInput::Button {
                button,
                pressed: true,
            },
            window,
            cx,
        );
        dispatch(
            NavInput::Button {
                button,
                pressed: false,
            },
            window,
            cx,
        );
        return;
    }
    let (name, edges): (&str, &[bool]) = match input.split_at_checked(1) {
        Some(("+", name)) => (name, &[true]),
        Some(("-", name)) => (name, &[false]),
        _ => (input, &[true, false]),
    };
    let button = match name {
        "a" => PadButton::A,
        "b" => PadButton::B,
        "x" => PadButton::X,
        "y" => PadButton::Y,
        "start" => PadButton::Start,
        "select" => PadButton::Back,
        "lb" => PadButton::LeftBumper,
        "rb" => PadButton::RightBumper,
        "lt" => PadButton::LeftTrigger,
        "rt" => PadButton::RightTrigger,
        "home" => PadButton::Home,
        "l3" => PadButton::LeftStickPress,
        "r3" => PadButton::RightStickPress,
        other => {
            eprintln!("bp script: unknown pad input {other:?}");
            return;
        }
    };
    for &pressed in edges {
        if pressed {
            dispatch(NavInput::AnyButtonPress, window, cx);
        }
        dispatch(NavInput::Button { button, pressed }, window, cx);
    }
}

/// `shot <file.png>`: the window's last presented frame, read the way
/// `tools/window-shot.ps1` reads it (PrintWindow with PW_CLIENTONLY |
/// PW_RENDERFULLCONTENT), so it works while the window is covered and at an
/// exact moment of a script (a transition's frames).
#[cfg(windows)]
fn shot(window: AnyWindowHandle, path: &str, cx: &mut gpui::AsyncApp) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let hwnd = cx.update_window(
        window,
        |_, window, _| match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
            _ => None,
        },
    );
    let Ok(Some(hwnd)) = hwnd else {
        eprintln!("bp script: shot {path}: no window handle");
        return;
    };
    match print_window(hwnd as _) {
        Some(image) => match image.save(path) {
            Ok(()) => eprintln!(
                "bp script: wrote {path} ({}x{})",
                image.width(),
                image.height()
            ),
            Err(error) => eprintln!("bp script: shot {path}: {error}"),
        },
        None => eprintln!("bp script: shot {path}: PrintWindow failed"),
    }
}

#[cfg(windows)]
fn print_window(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<image::RgbaImage> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(
            hwnd: windows_sys::Win32::Foundation::HWND,
            hdc: *mut core::ffi::c_void,
            flags: u32,
        ) -> i32;
    }
    const PW_CLIENTONLY: u32 = 1;
    const PW_RENDERFULLCONTENT: u32 = 2;

    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap as _);
        let printed = PrintWindow(hwnd, dc as _, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0;
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let read = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            pixels.as_mut_ptr() as _,
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(dc, old);
        DeleteObject(bitmap as _);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        if !printed || read == 0 {
            return None;
        }
        // BGRA -> RGBA, opaque
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        image::RgbaImage::from_raw(w as u32, h as u32, pixels)
    }
}

/// `shot <file.png>` on Linux (X11 only, for runs under a private Xvfb, see
/// docs/development.md, "Validating work"): ImageMagick's `import` reads the window's
/// pixels from the X server. It runs to the end on the UI thread, so no new frame is presented
/// meanwhile: the shot is the frame of that moment, as on Windows.
#[cfg(target_os = "linux")]
fn shot(window: AnyWindowHandle, path: &str, cx: &mut gpui::AsyncApp) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let xid = cx.update_window(
        window,
        |_, window, _| match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xlib(handle)) => Some(handle.window as u64),
            Ok(RawWindowHandle::Xcb(handle)) => Some(handle.window.get() as u64),
            _ => None,
        },
    );
    let Ok(Some(xid)) = xid else {
        eprintln!("bp script: shot {path}: not an X11 window");
        return;
    };
    let status = std::process::Command::new("import")
        .args(["-window", &format!("0x{xid:x}"), path])
        .stdin(std::process::Stdio::null())
        .status();
    match status {
        Ok(status) if status.success() => match image::image_dimensions(path) {
            Ok((w, h)) => eprintln!("bp script: wrote {path} ({w}x{h})"),
            Err(error) => eprintln!("bp script: shot {path}: {error}"),
        },
        Ok(status) => eprintln!("bp script: shot {path}: import exited with {status}"),
        Err(error) => eprintln!("bp script: shot {path}: import: {error}"),
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn shot(_window: AnyWindowHandle, path: &str, _cx: &mut gpui::AsyncApp) {
    eprintln!("bp script: shot {path}: Windows and Linux only");
}

/// `HYDRA_BP_ONSCREEN=1` (Linux only): the background test window opens at
/// the display's origin instead of left of it, so a private Xvfb display can
/// capture it. Only for a display nobody looks at (an Xvfb of your own,
/// `GDK_BACKEND=x11`, `WAYLAND_DISPLAY` unset), never WSLg's.
pub fn onscreen_test_window() -> bool {
    cfg!(target_os = "linux") && std::env::var("HYDRA_BP_ONSCREEN").as_deref() == Ok("1")
}

/// The main window is a background test window: it must stay there.
pub fn main_test() -> bool {
    hidden() && std::env::var_os("HYDRA_MAIN_TEST").is_some()
}

/// `HYDRA_MAIN_TEST=WxH` with `--hidden`: the main window (not Big Picture)
/// as a background test window, just left of the desktop at that client
/// size, shown without the focus, for captures of the desktop UI
/// (`HYDRA_MAIN_SCRIPT`). Returns its bounds.
pub fn main_test_bounds(
    hidden: bool,
    display: gpui::Bounds<gpui::Pixels>,
) -> Option<gpui::WindowBounds> {
    if !hidden {
        return None;
    }
    let value = std::env::var("HYDRA_MAIN_TEST").ok()?;
    let (w, h) = value.split_once('x')?;
    let (w, h): (f32, f32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
        gpui::point(display.origin.x - gpui::px(w + 100.), display.origin.y),
        gpui::size(gpui::px(w), gpui::px(h)),
    )))
}

/// `HYDRA_MAIN_SCRIPT` for the `HYDRA_MAIN_TEST` window: `wait <ms>`,
/// `nav <path>` (the shell's router), `move` / `click` / `down` / `up <x> <y>`
/// and `wheel <x> <y> <dy>` (the mouse through the window's own event
/// handling; a `move` between a `down` and its `up` has the left button
/// held, a drag), `key <keystroke>`, `type <text>`, `shot <png>`,
/// `notifshot <prefix> <count> <ms>` (the achievement notification host),
/// `controller ..` and `around ..` (`crate::controllers::dev`), `quit`.
pub fn run_main_script(cx: &mut App) {
    let Ok(script) = std::env::var("HYDRA_MAIN_SCRIPT") else {
        return;
    };
    let commands: Vec<String> = script
        .split(';')
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    cx.spawn(async move |cx| {
        // a `down` without its `up` holds the left button: the `move`s in
        // between are drag moves (pressed_button Left), as a real mouse's
        let mut held = false;
        for command in commands {
            let (name, arg) = match command.split_once(char::is_whitespace) {
                Some((name, arg)) => (name, arg.trim().to_string()),
                None => (command.as_str(), String::new()),
            };
            match name {
                "wait" => {
                    let ms = arg.parse().unwrap_or(0);
                    cx.background_executor()
                        .timer(Duration::from_millis(ms))
                        .await;
                }
                "nav" => {
                    let _ = cx.update(|cx| crate::shell::navigate(arg, cx));
                }
                "shot" => {
                    let window = cx.update(|cx| crate::shell::main_window(cx));
                    match window {
                        Some(window) => shot(window, &arg, cx),
                        None => eprintln!("main script: shot {arg}: no main window"),
                    }
                }
                // `notifshot <prefix> <count> <ms>`: the achievement
                // notification host window (Windows), `count` captures `ms`
                // apart as <prefix>-NNN.png, while it is open
                "notifshot" => {
                    let mut parts = arg.split_whitespace();
                    let prefix = parts.next().unwrap_or_default().to_string();
                    let count: usize = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
                    let every: u64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(250);
                    for index in 0..count {
                        let window =
                            cx.update(|cx| crate::achievement_notification::host_window(cx));
                        if let Some(window) = window {
                            shot(window, &format!("{prefix}-{index:03}.png"), cx);
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(every))
                            .await;
                    }
                }
                "move" | "click" => {
                    let mut parts = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                    let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
                        eprintln!("main script: {name} <x> <y>");
                        continue;
                    };
                    let Some(window) = cx.update(|cx| crate::shell::main_window(cx)) else {
                        eprintln!("main script: {name}: no main window");
                        continue;
                    };
                    let click = name == "click";
                    let _ = cx.update_window(window, |_, window, cx| {
                        let position = gpui::point(gpui::px(x), gpui::px(y));
                        window.dispatch_event(
                            gpui::PlatformInput::MouseMove(gpui::MouseMoveEvent {
                                position,
                                pressed_button: (held && !click).then_some(gpui::MouseButton::Left),
                                modifiers: Default::default(),
                            }),
                            cx,
                        );
                        if click {
                            window.dispatch_event(
                                gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                                    button: gpui::MouseButton::Left,
                                    position,
                                    modifiers: Default::default(),
                                    click_count: 1,
                                    first_mouse: false,
                                }),
                                cx,
                            );
                            window.dispatch_event(
                                gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                                    button: gpui::MouseButton::Left,
                                    position,
                                    modifiers: Default::default(),
                                    click_count: 1,
                                }),
                                cx,
                            );
                        }
                        window.refresh();
                    });
                }
                "down" | "up" | "mdown" | "mup" | "wheel" => {
                    let values: Vec<f32> = arg
                        .split_whitespace()
                        .filter_map(|v| v.parse::<f32>().ok())
                        .collect();
                    let (Some(&x), Some(&y)) = (values.first(), values.get(1)) else {
                        eprintln!("main script: {name} <x> <y> [dy]");
                        continue;
                    };
                    let Some(window) = cx.update(|cx| crate::shell::main_window(cx)) else {
                        eprintln!("main script: {name}: no main window");
                        continue;
                    };
                    let position = gpui::point(gpui::px(x), gpui::px(y));
                    match name {
                        "down" => held = true,
                        "up" => held = false,
                        _ => {}
                    }
                    let input = match name {
                        "mdown" => gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                            button: gpui::MouseButton::Middle,
                            position,
                            modifiers: Default::default(),
                            click_count: 1,
                            first_mouse: false,
                        }),
                        "mup" => gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                            button: gpui::MouseButton::Middle,
                            position,
                            modifiers: Default::default(),
                            click_count: 1,
                        }),
                        "down" => gpui::PlatformInput::MouseDown(gpui::MouseDownEvent {
                            button: gpui::MouseButton::Left,
                            position,
                            modifiers: Default::default(),
                            click_count: 1,
                            first_mouse: false,
                        }),
                        "up" => gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
                            button: gpui::MouseButton::Left,
                            position,
                            modifiers: Default::default(),
                            click_count: 1,
                        }),
                        // `wheel x y dy`: dy > 0 scrolls the content down.
                        _ => gpui::PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
                            position,
                            delta: gpui::ScrollDelta::Pixels(gpui::point(
                                gpui::px(0.),
                                gpui::px(-values.get(2).copied().unwrap_or(0.)),
                            )),
                            modifiers: Default::default(),
                            touch_phase: gpui::TouchPhase::Moved,
                        }),
                    };
                    let _ = cx.update_window(window, |_, window, cx| {
                        window.dispatch_event(input, cx);
                        window.refresh();
                    });
                }
                // `key escape`, `key enter`, `key ctrl-a` (gpui keystroke syntax);
                // `type <text>` types each character as a keystroke.
                "key" | "type" => {
                    let keystrokes: Vec<gpui::Keystroke> = if name == "key" {
                        match gpui::Keystroke::parse(&arg) {
                            Ok(keystroke) => vec![keystroke],
                            Err(_) => {
                                eprintln!("main script: key {arg}: not a keystroke");
                                continue;
                            }
                        }
                    } else {
                        arg.chars()
                            .map(|c| gpui::Keystroke {
                                modifiers: Default::default(),
                                key: if c == ' ' {
                                    "space".to_string()
                                } else {
                                    c.to_lowercase().to_string()
                                },
                                key_char: Some(c.to_string()),
                            })
                            .collect()
                    };
                    let Some(window) = cx.update(|cx| crate::shell::main_window(cx)) else {
                        eprintln!("main script: {name}: no main window");
                        continue;
                    };
                    let _ = cx.update_window(window, |_, window, cx| {
                        for keystroke in keystrokes {
                            window.dispatch_keystroke(keystroke, cx);
                        }
                        window.refresh();
                    });
                }
                "quit" => {
                    let _ = cx.update(|cx| cx.quit());
                    return;
                }
                other => {
                    if !crate::controllers::dev::run(other, &arg, cx).await {
                        eprintln!("main script: unknown command {other}");
                    }
                }
            }
        }
    })
    .detach();
}
