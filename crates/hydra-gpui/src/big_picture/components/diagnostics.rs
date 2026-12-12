//! The navigation diagnostics: the launcher button pinned to a corner or an
//! edge (`bigPictureDiagnosticsEnabled`, `bigPictureDiagnosticsPosition`)
//! and its panel: the controllers, the focus, the layers, the counts and the
//! gamepad visualizer.
//!
//! Space Grotesk 12px, the buttons at 13.333px; the panel min(520px, 100vw
//! - 48px) wide and min(72vh, 100vh - 96px) tall at most, scrolling. The
//! visualizer's SVGs are rasterized with resvg (as GPUI rasterizes SVG),
//! their labels drawn as text.
//!
//! Its buttons are not focus items: the mouse opens it. Log snapshot writes
//! the same JSON to the clipboard and the log.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};
use hydra_gamepad::{Button, GamepadEvent, InputStatus};

use crate::big_picture::app::BigPicture;
use crate::big_picture::nav;
use crate::big_picture::nav::gamepad::PadDebug;
use crate::big_picture::theme;

/// The buttons the panel tracks, with their labels.
const DEBUG_BUTTONS: [(&str, Button); 10] = [
    ("A", Button::A),
    ("B", Button::B),
    ("X", Button::X),
    ("Y", Button::Y),
    ("Start", Button::Start),
    ("Select", Button::Back),
    ("Dpad Up", Button::DpadUp),
    ("Dpad Down", Button::DpadDown),
    ("Dpad Left", Button::DpadLeft),
    ("Dpad Right", Button::DpadRight),
];

const SCROLL_ID: &str = "big-picture-diagnostics-panel";

/// The held or last input, as the panel shows it.
#[derive(Clone)]
struct LocalInput {
    label: String,
    source: &'static str,
    started_at: Instant,
}

/// The last controller event, accepted or not, as the panel shows it.
#[derive(Clone)]
struct EventDebug {
    gamepad_index: usize,
    label: String,
    source: &'static str,
    status: InputStatus,
    active_gamepad_index: Option<usize>,
    echo_of_gamepad_index: Option<usize>,
    echo_suppression_ms: Option<u64>,
    started_at: Instant,
}

#[derive(Default)]
struct State {
    /// The panel is open.
    open: bool,
    last_input: Option<LocalInput>,
    active_input: Option<LocalInput>,
    last_event: Option<EventDebug>,
    /// The ∞ vibration is on.
    infinite: bool,
    infinite_task: Option<gpui::Task<()>>,
    tick_task: Option<gpui::Task<()>>,
    scroll: ScrollHandle,
    /// Rasterized SVGs by their state key.
    pictures: HashMap<String, Arc<RenderImage>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// The preferences (or, in a test window, `HYDRA_BP_DIAGNOSTICS=<position>`).
fn enabled_position() -> Option<String> {
    if crate::big_picture::dev::input_always_active()
        && let Ok(position) = std::env::var("HYDRA_BP_DIAGNOSTICS")
        && !position.is_empty()
    {
        return Some(position);
    }
    let preferences = crate::app::preferences();
    let enabled = preferences
        .get("bigPictureDiagnosticsEnabled")
        .and_then(|v| v.as_bool())
        == Some(true);
    enabled.then(|| {
        preferences
            .get("bigPictureDiagnosticsPosition")
            .and_then(|v| v.as_str())
            .unwrap_or("bottom-center")
            .to_string()
    })
}

/// The test script's `diagnostics open|close`.
pub fn set_open(open: bool) {
    STATE.with(|state| state.borrow_mut().open = open);
}

/// The panel's listeners for the debug buttons and the left stick, which
/// exist while it is open and see every event, accepted or not. True when
/// the panel should redraw.
pub fn record_events(events: &[GamepadEvent]) -> bool {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if !state.open || enabled_position().is_none() {
            return false;
        }
        for event in events {
            let record = match event {
                GamepadEvent::ButtonPress(press) => DEBUG_BUTTONS
                    .iter()
                    .find(|(_, button)| *button == press.button)
                    .map(|(label, _)| {
                        (
                            press.gamepad_index,
                            label.to_string(),
                            "gamepad-button",
                            press.meta,
                        )
                    }),
                GamepadEvent::StickMove(movement)
                    if movement.side == hydra_gamepad::StickSide::Left =>
                {
                    Some((
                        movement.gamepad_index,
                        format!("left-stick.{}", movement.direction.as_str()),
                        "left-stick",
                        movement.meta,
                    ))
                }
                _ => None,
            };
            if let Some((gamepad_index, label, source, meta)) = record {
                state.last_event = Some(EventDebug {
                    gamepad_index,
                    label,
                    source,
                    status: meta.status,
                    active_gamepad_index: meta.active_gamepad_index,
                    echo_of_gamepad_index: meta.echo_of_gamepad_index,
                    echo_suppression_ms: meta.echo_suppression_ms,
                    started_at: Instant::now(),
                });
            }
        }
        true
    })
}

fn format_ms(duration: Duration) -> String {
    format!("{}ms", duration.as_millis())
}

/// The platform, as the snapshot names it.
fn runtime_platform() -> &'static str {
    if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "unknown"
    }
}

/// The vendor and product ids in a controller's id (`Vendor: xxxx Product:
/// yyyy`).
fn vendor_product(id: &str) -> Option<(String, String)> {
    let lower = id.to_ascii_lowercase();
    let v = lower.find("vendor:")?;
    let p = lower.find("product:")?;
    let take = |from: usize| -> Option<String> {
        let rest = lower[from..].trim_start();
        let hex: String = rest.chars().take(4).collect();
        (hex.len() == 4 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
    };
    Some((take(v + 7)?, take(p + 8)?))
}

/// The stick's direction, `none` while both axes are under 0.5.
fn stick_direction(x: f64, y: f64) -> &'static str {
    if x.abs() < 0.5 && y.abs() < 0.5 {
        "none"
    } else if x.abs() > y.abs() {
        if x > 0. { "right" } else { "left" }
    } else if y > 0. {
        "down"
    } else {
        "up"
    }
}

/// `value` with `digits` decimals.
fn fixed(value: f64, digits: usize) -> String {
    let s = format!("{value:.digits$}");
    // only an exact zero loses its sign: a negative value that rounds to
    // zero prints as -0.00
    if value == 0. {
        s.trim_start_matches('-').to_string()
    } else {
        s
    }
}

fn raster(svg: &str, w: u32, h: u32, scale: f32) -> Option<Arc<RenderImage>> {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    let size = tree.size();
    let k = (w as f32 / size.width())
        .min(h as f32 / size.height())
        .min(scale * 100.);
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut image = image::RgbaImage::new(w.max(1), h.max(1));
    for (dst, src) in image.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        dst.0 = [c.red(), c.green(), c.blue(), c.alpha()];
    }
    Some(crate::images::render_image(image))
}

/// A rasterized SVG, kept by `key` (the panel's state changes the fills).
fn picture(key: String, svg: impl FnOnce() -> String, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    if let Some(image) = STATE.with(|state| state.borrow().pictures.get(&key).cloned()) {
        return Some(image);
    }
    let image = raster(&svg(), w, h, 1.)?;
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state.pictures.len() > 32 {
            state.pictures.clear();
        }
        state.pictures.insert(key, image.clone());
    });
    Some(image)
}

/// The theme's colours as the SVGs' `var(--…)` fills.
mod css {
    /// `--secondary`
    pub const SECONDARY: &str = "rgb(20,20,20)";
    /// `--text-secondary`
    pub const TEXT_SECONDARY: &str = "rgb(131,131,131)";
    /// `--secondary-border`
    pub const SECONDARY_BORDER: &str = "rgba(255,255,255,0.1)";
    /// `--surface`
    pub const SURFACE: &str = "rgb(14,14,14)";
    /// `--text`
    pub const TEXT: &str = "rgb(206,206,206)";
}

fn text_px(size: f32) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
}

/// A row: a 120px label, 8px, the value (wrapping anywhere).
fn row(label: &str, value: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .gap(px(8.))
        .items_start()
        .child(
            div()
                .flex_none()
                .w(px(120.))
                .text_color(theme::text_secondary())
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(theme::text())
                .child(value.into()),
        )
}

/// A section: the title in `--primary` (bold 12px), the rows 4px apart.
fn section(title: &str, rows: Vec<gpui::Div>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(6.))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_color(theme::primary())
                .child(title.to_string()),
        )
        .child(div().flex().flex_col().gap(px(4.)).children(rows))
}

/// A button of the panel: 13.333px, centred text.
fn button(id: &str, label: &str) -> gpui::Stateful<gpui::Div> {
    text_px(13.333)
        .id(SharedString::from(format!("big-picture-diagnostics-{id}")))
        .flex()
        .justify_center()
        .cursor_pointer()
        .child(label.to_string())
}

/// An axis's value: a 5 x 34 bar and the label over the value.
fn axis_value(label: &str, value: f64) -> gpui::Div {
    let normalized = ((value + 1.) / 2.).clamp(0., 1.) as f32;
    let height = value.abs() as f32 * 0.5 * 34.;
    let top = if value < 0. { normalized * 34. } else { 17. };
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div().flex_none().w(px(6.)).child(
                div()
                    .relative()
                    .w(px(5.))
                    .h(px(34.))
                    .bg(theme::secondary())
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(top))
                            .h(px(height))
                            .bg(theme::text_secondary()),
                    ),
            ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .whitespace_nowrap()
                .child(
                    text_px(11.)
                        .text_color(theme::text_secondary())
                        .child(label.to_string()),
                )
                .child(
                    text_px(16.)
                        .text_color(theme::text())
                        .child(fixed(value, 5)),
                ),
        )
}

/// A stick's circle: 112 x 112.
fn stick_circle(x: f64, y: f64, scale: f32) -> AnyElement {
    let (cx, cy) = (56. + x.clamp(-1., 1.) * 48., 56. + y.clamp(-1., 1.) * 48.);
    let soft = css::SECONDARY_BORDER;
    let line = css::TEXT_SECONDARY;
    let dot = css::TEXT;
    let size = (112. * scale).round() as u32;
    let svg = move || {
        format!(
            r#"<svg width="112" height="112" viewBox="0 0 112 112" fill="none" xmlns="http://www.w3.org/2000/svg">
<circle cx="56" cy="56" r="55" stroke="{soft}" stroke-width="1"/>
<line x1="1" y1="56" x2="111" y2="56" stroke="{soft}"/>
<line x1="56" y1="1" x2="56" y2="111" stroke="{soft}"/>
<line x1="56" y1="56" x2="{cx}" y2="{cy}" stroke="{line}"/>
<circle cx="{cx}" cy="{cy}" r="4" fill="{dot}"/>
</svg>"#
        )
    };
    match picture(format!("stick:{size}:{cx:.3}:{cy:.3}"), svg, size, size) {
        Some(image) => img(ImageSource::Render(image))
            .flex_none()
            .w(px(112.))
            .h(px(112.))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
        None => div().w(px(112.)).h(px(112.)).into_any_element(),
    }
}

/// A stick's panel: 76px of readings, 12px, the 112px circle.
fn stick_panel(title: &str, x: f64, y: f64, axes: (&str, &str), scale: f32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_none()
                .w(px(76.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    text_px(11.)
                        .whitespace_nowrap()
                        .text_color(theme::text_secondary())
                        .child(title.to_string()),
                )
                .child(axis_value(axes.0, x))
                .child(axis_value(axes.1, y)),
        )
        .child(stick_circle(x, y, scale))
}

/// A trigger's meter.
fn trigger_meter(label: &str, value: f64) -> gpui::Div {
    let normalized = value.clamp(0., 1.) as f32;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            text_px(11.)
                .flex()
                .justify_between()
                .text_color(theme::text_secondary())
                .child(label.to_string())
                .child(fixed(value, 5)),
        )
        .child(
            div()
                .h(px(10.))
                .overflow_hidden()
                .rounded(px(999.))
                .bg(theme::secondary())
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(normalized))
                        .bg(theme::text_secondary()),
                ),
        )
}

/// The visualizer's SVG (`viewBox 0 0 441 403`) with the state's fills.
fn visualizer_svg(pad: &PadDebug) -> String {
    let pressed = |button: Button| pad.pressed.contains(&button);
    let active = "#ffffff";
    let body = css::SECONDARY;
    let line = css::TEXT_SECONDARY;
    let soft = css::SECONDARY_BORDER;
    let inactive = css::SURFACE;
    let fill = |button: Button| {
        if pressed(button) { active } else { inactive }
    };
    let dpad = |button: Button| if pressed(button) { active } else { "none" };
    let clamp = |v: f64| v.clamp(-1., 1.);
    let [lx, ly, rx, ry] = pad.axes;
    let (ldx, ldy) = (113. + clamp(lx) * 16., 160. + clamp(ly) * 16.);
    let (rdx, rdy) = (278. + clamp(rx) * 16., 238. + clamp(ry) * 16.);
    let deflection = |x: f64, y: f64| clamp(x).hypot(clamp(y)).min(1.);
    let (ldef, rdef) = (deflection(lx, ly), deflection(rx, ry));
    let [lt, rt] = pad.triggers.map(|v| v.clamp(0., 1.));
    let trigger = |path: &str, value: f64| {
        format!(
            r#"<path d="{path}" fill="{inactive}" stroke="{line}" stroke-width="3"/><path d="{path}" fill="{active}" fill-opacity="{value}"/>"#
        )
    };
    const LT: &str = "M152.5 37C152.5 41.1421 149.142 44.5 145 44.5H132C127.858 44.5 124.5 41.1421 124.5 37V16.5C124.5 8.76801 130.768 2.5 138.5 2.5C146.232 2.5 152.5 8.76801 152.5 16.5V37Z";
    const RT: &str = "M317.5 37C317.5 41.1421 314.142 44.5 310 44.5H297C292.858 44.5 289.5 41.1421 289.5 37V16.5C289.5 8.76801 295.768 2.5 303.5 2.5C311.232 2.5 317.5 8.76801 317.5 16.5V37Z";
    let face = [
        (329., 138., Button::Y),
        (351., 160., Button::B),
        (329., 182., Button::A),
        (307., 160., Button::X),
    ]
    .iter()
    .map(|(x, y, button)| {
        format!(
            r#"<circle cx="{x}" cy="{y}" r="13" fill="{}" stroke="{line}" stroke-width="2"/>"#,
            fill(*button)
        )
    })
    .collect::<String>();
    format!(
        r#"<svg width="441" height="403" viewBox="0 0 441 403" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M220.5 92.0001C200.5 92.0001 154 92.0001 128 92.0001C95.5 92.0001 66.5 109.5 55 137.5C43.5 165.5 4 271.1 4 317.5C4 363.9 17.5 378.5 49.5 378.5C81.5 378.5 105 294.5 150 294.5C195 294.5 220.5 294.5 220.5 294.5C220.5 294.5 245.5 294.5 290.5 294.5C335.5 294.5 359 378.5 391 378.5C423 378.5 436.5 363.9 436.5 317.5C436.5 271.1 397 165.5 385.5 137.5C374 109.5 345 92.0001 312.5 92.0001C286.5 92.0001 240 92.0001 220.5 92.0001Z" fill="{body}" stroke="{line}" stroke-width="3"/>
<line x1="30" y1="210" x2="130" y2="300" stroke-width="3" stroke="{soft}"/>
<line x1="411" y1="210" x2="311" y2="300" stroke-width="3" stroke="{soft}"/>
<g>{lt_path}</g>
<g>{rt_path}</g>
<rect x="111.5" y="61.5" width="41" height="13" rx="6.5" fill="{lb}" stroke="{line}" stroke-width="3"/>
<rect x="289.5" y="61.5" width="41" height="13" rx="6.5" fill="{rb}" stroke="{line}" stroke-width="3"/>
<circle cx="113" cy="160" r="37.5" stroke="{soft}" stroke-width="3"/>
<circle cx="278" cy="238" r="37.5" stroke="{soft}" stroke-width="3"/>
<circle cx="166" cy="238" r="37.5" stroke="{soft}" stroke-width="3"/>
<circle cx="329" cy="160" r="37.5" stroke="{soft}" stroke-width="3"/>
<circle cx="113" cy="160" r="28" fill="{inactive}" stroke="{line}" stroke-width="3"/>
<circle cx="{ldx}" cy="{ldy}" r="14" fill="{soft}"/>
<circle cx="{ldx}" cy="{ldy}" r="14" fill="{active}" fill-opacity="{ldef}"/>
<circle cx="278" cy="238" r="28" fill="{inactive}" stroke="{line}" stroke-width="3"/>
<circle cx="{rdx}" cy="{rdy}" r="14" fill="{soft}"/>
<circle cx="{rdx}" cy="{rdy}" r="14" fill="{active}" fill-opacity="{rdef}"/>
<path d="M177.669 222.335C180.793 219.21 180.816 213.997 176.868 212.014C176.327 211.743 175.776 211.491 175.215 211.258C172.182 210.002 168.931 209.355 165.648 209.355C162.365 209.355 159.114 210.002 156.081 211.258C155.521 211.491 154.969 211.743 154.429 212.014C150.48 213.997 150.503 219.21 153.627 222.335L159.991 228.698C163.116 231.823 168.181 231.823 171.305 228.698L177.669 222.335Z" fill="{up}" stroke="{line}" stroke-width="3"/>
<path d="M181.447 249.669C184.571 252.793 189.785 252.816 191.768 248.868C192.039 248.327 192.291 247.776 192.523 247.215C193.78 244.182 194.426 240.931 194.426 237.648C194.426 234.365 193.78 231.114 192.523 228.081C192.291 227.521 192.039 226.969 191.768 226.429C189.785 222.48 184.571 222.503 181.447 225.627L175.083 231.991C171.959 235.116 171.959 240.181 175.083 243.305L181.447 249.669Z" fill="{right}" stroke="{line}" stroke-width="3"/>
<path d="M154.113 253.447C150.989 256.571 150.966 261.785 154.914 263.767C155.455 264.039 156.006 264.291 156.566 264.523C159.6 265.78 162.85 266.426 166.134 266.426C169.417 266.426 172.667 265.78 175.701 264.523C176.261 264.291 176.812 264.039 177.353 263.767C181.301 261.785 181.279 256.571 178.154 253.447L171.79 247.083C168.666 243.959 163.601 243.959 160.477 247.083L154.113 253.447Z" fill="{down}" stroke="{line}" stroke-width="3"/>
<path d="M150.335 226.113C147.21 222.989 141.997 222.966 140.014 226.914C139.743 227.455 139.491 228.006 139.258 228.566C138.002 231.6 137.355 234.85 137.355 238.134C137.355 241.417 138.002 244.667 139.258 247.701C139.491 248.261 139.743 248.812 140.014 249.353C141.997 253.301 147.21 253.279 150.335 250.154L156.698 243.79C159.823 240.666 159.823 235.601 156.698 232.477L150.335 226.113Z" fill="{left}" stroke="{line}" stroke-width="3"/>
{face}
<circle cx="185" cy="162" r="10" fill="{back}" stroke="{line}" stroke-width="3"/>
<circle cx="259" cy="162" r="10" fill="{start}" stroke="{line}" stroke-width="3"/>
</svg>"#,
        lt_path = trigger(LT, lt),
        rt_path = trigger(RT, rt),
        lb = fill(Button::LeftBumper),
        rb = fill(Button::RightBumper),
        up = dpad(Button::DpadUp),
        right = dpad(Button::DpadRight),
        down = dpad(Button::DpadDown),
        left = dpad(Button::DpadLeft),
        back = fill(Button::Back),
        start = fill(Button::Start),
    )
}

/// The gamepad visualizer: the controller drawing (460px wide in the panel),
/// the stick panels, the triggers and the vibration buttons.
fn visualizer(pad: &PadDebug, infinite: bool, scale: f32, width: f32) -> gpui::Div {
    let k = width / 441.;
    let height = 403. * k;
    let (w, h) = (
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    );
    let key = format!(
        "pad:{w}x{h}:{:?}:{:.4?}:{:.4?}",
        pad.pressed, pad.axes, pad.triggers
    );
    let drawing = picture(key, || visualizer_svg(pad), w, h);
    // the face buttons' letters: centred, 4px under the point, 11px bold
    let letters = [
        ("Y", 329., 138., Button::Y),
        ("B", 351., 160., Button::B),
        ("A", 329., 182., Button::A),
        ("X", 307., 160., Button::X),
    ]
    .map(|(label, x, y, button)| {
        let size = 11. * k;
        let ascent = (0.984 * size).round();
        let color = if pad.pressed.contains(&button) {
            theme::background()
        } else {
            theme::text_secondary()
        };
        div()
            .absolute()
            .left(px(x * k - 20.))
            .w(px(40.))
            .top(px((y + 4.) * k - ascent))
            .flex()
            .justify_center()
            .text_size(px(size))
            .line_height(theme::normal_line_height(size))
            .font_weight(FontWeight::BOLD)
            .text_color(color)
            .child(label)
    });
    let [lx, ly, rx, ry] = pad.axes;
    div()
        .flex_none()
        .p(px(12.))
        .rounded(px(16.))
        .border_1()
        .border_color(theme::secondary_border())
        .bg(theme::background())
        .child(
            // the drawing sits on a text line: the font's descent adds under it
            div()
                .relative()
                .w(px(width))
                .h(px(height + (0.292f32 * 12.).round()))
                .children(drawing.map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(px(w as f32 / scale))
                        .h(px(h as f32 / scale))
                        .object_fit(ObjectFit::Fill)
                }))
                .children(letters),
        )
        .child(
            div()
                .mt(px(12.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .child(div().flex_1().min_w_0().child(stick_panel(
                            "L STICK",
                            lx,
                            ly,
                            ("AXIS 0", "AXIS 1"),
                            scale,
                        )))
                        .child(div().flex_1().min_w_0().child(stick_panel(
                            "R STICK",
                            rx,
                            ry,
                            ("AXIS 2", "AXIS 3"),
                            scale,
                        ))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(trigger_meter("Left trigger", pad.triggers[0]))
                        .child(trigger_meter("Right trigger", pad.triggers[1])),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(
                            button("vibrate", "Vibration, 1 sec")
                                .flex_1()
                                .min_w_0()
                                .text_color(theme::text())
                                .rounded(px(8.))
                                .bg(theme::secondary())
                                .py(px(8.))
                                .px(px(12.))
                                .on_click(|_, _, _| {
                                    nav::gamepad::vibrate(1000, 0.45, 0.85);
                                }),
                        )
                        .child(
                            button(
                                "vibrate-infinite",
                                if infinite {
                                    "Stop vibration"
                                } else {
                                    "Vibration, \u{221e}"
                                },
                            )
                            .flex_1()
                            .min_w_0()
                            .text_color(theme::text())
                            .rounded(px(8.))
                            .bg(if infinite {
                                theme::success()
                            } else {
                                theme::secondary()
                            })
                            .py(px(8.))
                            .px(px(12.))
                            .on_click(|_, window, cx| {
                                toggle_infinite(window, cx);
                                window.refresh();
                            }),
                        ),
                ),
        )
}

/// The ∞ button: 700ms of rumble now and every 650ms; stopping sends a
/// 1ms zero rumble.
fn toggle_infinite(_window: &mut Window, cx: &mut gpui::App) {
    let on = STATE.with(|state| {
        let mut state = state.borrow_mut();
        state.infinite = !state.infinite;
        state.infinite
    });
    if on {
        let task = cx.spawn(async move |cx| {
            loop {
                nav::gamepad::vibrate(700, 0.45, 0.85);
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
            }
        });
        STATE.with(|state| state.borrow_mut().infinite_task = Some(task));
    } else {
        STATE.with(|state| state.borrow_mut().infinite_task = None);
        nav::gamepad::vibrate(1, 0., 0.);
    }
}

/// Log snapshot: the snapshot to the log and the clipboard.
fn log_snapshot(text: serde_json::Value, cx: &mut gpui::App) {
    let text = serde_json::to_string_pretty(&text).unwrap_or_default();
    log::info!(target: "renderer", "[navigation-diagnostics] {text}");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
}

impl BigPicture {
    /// The diagnostics: drawn over everything (z-index 1000).
    pub(crate) fn render_diagnostics(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(position) = enabled_position() else {
            // diagnostics off: the panel closes
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                if state.open {
                    state.open = false;
                    state.infinite = false;
                    state.infinite_task = None;
                }
            });
            return None;
        };
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let scale = window.scale_factor();
        let open = STATE.with(|state| state.borrow().open);
        let edge = theme::spacing(6.);
        let top = position.starts_with("top");

        let panel = open.then(|| self.render_diagnostics_panel(vw, vh, scale, window, cx));
        let launcher = text_px(13.333)
            .id("big-picture-diagnostics-launcher")
            .flex_none()
            .flex()
            .justify_center()
            .whitespace_nowrap()
            .text_color(theme::primary())
            .border_1()
            .border_color(theme::secondary_border())
            .rounded(px(999.))
            .py(px(theme::spacing(3.)))
            .px(px(theme::spacing(4.)))
            .bg(theme::surface())
            // the fixed container is a layer of its own, not opaque (the
            // panel scrolls in its own): the label is drawn grayscale
            .grayscale_text()
            .cursor_pointer()
            .on_click(|_, window, _| {
                STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    state.open = !state.open;
                    if !state.open {
                        state.infinite = false;
                        state.infinite_task = None;
                    }
                });
                window.refresh();
            })
            .child(if open {
                "Close diagnostics"
            } else {
                "Open diagnostics"
            });
        // flex column (column-reverse at the top), items aligned to the side
        let column = div()
            .flex()
            .map(|d| {
                if top {
                    d.flex_col_reverse()
                } else {
                    d.flex_col()
                }
            })
            .map(|d| {
                if position.ends_with("center") {
                    d.items_center()
                } else if position.ends_with("right") {
                    d.items_end()
                } else {
                    d.items_start()
                }
            })
            .gap(px(theme::spacing(3.)))
            .text_size(px(12.))
            .line_height(theme::normal_line_height(12.))
            .map(crate::overlay::block_presses)
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .children(panel)
            .child(launcher);
        let host = div().absolute().map(|d| {
            if top {
                d.top(px(edge))
            } else {
                d.bottom(px(edge))
            }
        });
        let host = if position.ends_with("center") {
            // left: 50%; transform: translateX(-50%)
            host.left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(column)
        } else if position.ends_with("right") {
            host.right(px(edge)).child(column)
        } else {
            host.left(px(edge)).child(column)
        };
        Some(host.into_any_element())
    }

    fn render_diagnostics_panel(
        &mut self,
        vw: f32,
        vh: f32,
        scale: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pad = nav::gamepad::debug();
        let navigation = nav::debug();
        let now = Instant::now();

        // the pressed buttons, the left stick, the held and last input
        let pressed: Vec<&str> = DEBUG_BUTTONS
            .iter()
            .filter(|(_, button)| pad.pressed.contains(button))
            .map(|(label, _)| *label)
            .collect();
        let [lx, ly, ..] = pad.axes;
        let direction = stick_direction(lx, ly);
        let active_label = pressed
            .first()
            .map(|label| label.to_string())
            .or_else(|| (direction != "none").then(|| format!("left-stick.{direction}")));
        let source = if pressed.is_empty() {
            "left-stick"
        } else {
            "gamepad-button"
        };
        let (last_input, active_input, last_event, infinite, scroll) = STATE.with(|state| {
            let mut state = state.borrow_mut();
            match &active_label {
                None => state.active_input = None,
                Some(label) => {
                    if state.active_input.as_ref().map(|i| &i.label) != Some(label) {
                        let input = LocalInput {
                            label: label.clone(),
                            source,
                            started_at: now,
                        };
                        state.last_input = Some(input.clone());
                        state.active_input = Some(input);
                    }
                }
            }
            (
                state.last_input.clone(),
                state.active_input.clone(),
                state.last_event.clone(),
                state.infinite,
                state.scroll.clone(),
            )
        });
        // the 100ms clock while an input is held
        if active_input.is_some() {
            let pending = STATE.with(|state| state.borrow().tick_task.is_some());
            if !pending {
                let task = cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(100))
                        .await;
                    STATE.with(|state| state.borrow_mut().tick_task = None);
                    let _ = this.update(cx, |_, cx| cx.notify());
                });
                STATE.with(|state| state.borrow_mut().tick_task = Some(task));
            }
        }

        let none = || "None".to_string();
        let active_raw = pad
            .active
            .as_ref()
            .and_then(|active| pad.raw.iter().find(|(index, _)| *index == active.index))
            .map(|(_, raw)| raw);
        let raw_pressed = |raw: &hydra_gamepad::RawGamepad| {
            let list: Vec<String> = raw
                .buttons
                .iter()
                .enumerate()
                .filter(|(_, b)| b.pressed || b.value > 0.01)
                .map(|(i, b)| format!("b{i}:{}", fixed(b.value, 2)))
                .collect();
            if list.is_empty() {
                none()
            } else {
                list.join(", ")
            }
        };
        let raw_axes = |raw: &hydra_gamepad::RawGamepad| {
            let list: Vec<String> = raw
                .axes
                .iter()
                .enumerate()
                .filter(|(_, v)| v.abs() > 0.01)
                .map(|(i, v)| format!("a{i}:{}", fixed(*v, 2)))
                .collect();
            if list.is_empty() {
                none()
            } else {
                list.join(", ")
            }
        };
        let pads = if pad.connected.is_empty() {
            none()
        } else {
            pad.connected
                .iter()
                .map(|gamepad| {
                    let raw = pad
                        .raw
                        .iter()
                        .find(|(index, _)| *index == gamepad.index)
                        .map(|(_, raw)| raw);
                    let vp = raw
                        .and_then(|raw| vendor_product(&raw.id))
                        .map(|(v, p)| format!(" {v}:{p}"))
                        .unwrap_or_default();
                    let mapping = raw
                        .map(|raw| {
                            format!(
                                " {}",
                                if raw.mapping.is_empty() {
                                    "none"
                                } else {
                                    raw.mapping
                                }
                            )
                        })
                        .unwrap_or_default();
                    format!("#{}: {}{mapping}{vp}", gamepad.index, gamepad.layout)
                })
                .collect::<Vec<_>>()
                .join(" \u{b7} ")
        };
        let input_repeat = match (&active_input, &last_input) {
            (Some(active), _) if now.duration_since(active.started_at).as_millis() >= 400 => {
                "held".to_string()
            }
            (_, Some(_)) => "single".to_string(),
            _ => none(),
        };
        let event_rows = match &last_event {
            None => [none(), none(), none(), none()],
            Some(event) => [
                format!("#{} {}.{}", event.gamepad_index, event.source, event.label),
                format_ms(now.duration_since(event.started_at)),
                format!(
                    "{} -> active #{}",
                    event.status.as_str(),
                    event
                        .active_gamepad_index
                        .map_or("none".to_string(), |i| i.to_string())
                ),
                match event.echo_of_gamepad_index {
                    None => none(),
                    Some(index) => format!(
                        "of #{index} ({})",
                        format_ms(Duration::from_millis(
                            event.echo_suppression_ms.unwrap_or(0)
                        ))
                    ),
                },
            ],
        };
        let [event_pad, event_age, event_status, event_echo] = event_rows;

        let orientation = navigation
            .region
            .as_ref()
            .map(|region| match region.orientation {
                hydra_bp_nav::FocusOrientation::Vertical => "vertical",
                hydra_bp_nav::FocusOrientation::Horizontal => "horizontal",
                hydra_bp_nav::FocusOrientation::Grid => "grid",
            });
        let focused_actions = navigation
            .actions
            .map(|meta| {
                let list: Vec<&str> = [
                    (meta.has_primary, "primary"),
                    (meta.has_secondary, "secondary"),
                    (meta.has_press_x, "press.x"),
                    (meta.has_press_y, "press.y"),
                    (meta.has_hold_a, "hold.a"),
                    (meta.has_hold_b, "hold.b"),
                    (meta.has_hold_x, "hold.x"),
                    (meta.has_hold_y, "hold.y"),
                ]
                .into_iter()
                .filter_map(|(on, name)| on.then_some(name))
                .collect();
                if list.is_empty() {
                    none()
                } else {
                    list.join(", ")
                }
            })
            .unwrap_or_else(none);
        let snapshot = &navigation.snapshot;
        let remembered = navigation
            .region
            .as_ref()
            .and_then(|region| snapshot.last_focused_in_region(&region.id))
            .map(str::to_string)
            .unwrap_or_else(none);
        // listenerCount: the navigation's subscribers (the state bridge;
        // the screenshot hotkey recorder adds one while recording)
        let listeners = 1;

        let snapshot_json = serde_json::json!({
            "gamepad": {
                "hasGamepadConnected": !pad.connected.is_empty(),
                "activeGamepadIndex": pad.active.as_ref().map(|a| a.index),
                "runtimePlatform": runtime_platform(),
                "pressedButtons": pressed,
                "leftStick": { "x": lx, "y": ly, "direction": direction },
            },
            "navigation": {
                "currentFocusId": navigation.current_focus_id,
                "regionPath": navigation.region_path,
                "activeLayerId": snapshot.active_layer_id,
                "layerIds": snapshot.layer_ids,
                "nodeCount": snapshot.node_count,
                "regionCount": snapshot.region_count,
            },
        });

        let header = div()
            .flex()
            .flex_none()
            .justify_between()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::primary())
                    .child("Diagnostics"),
            )
            .child(
                button("log-snapshot", "Log snapshot")
                    .flex_none()
                    .text_color(theme::text())
                    .border_1()
                    .border_color(theme::secondary_border())
                    .rounded(px(theme::spacing(2.)))
                    .py(px(theme::spacing(1.5)))
                    .px(px(theme::spacing(3.)))
                    .on_click({
                        let snapshot_json = snapshot_json.clone();
                        move |_, _, cx| log_snapshot(snapshot_json.clone(), cx)
                    }),
            );

        let width = 520f32.min(vw - theme::spacing(12.));
        let max_height = (vh * 0.72).min(vh - theme::spacing(24.));
        let content_width = width - 2. - 32.;
        let sections = vec![
            header,
            section(
                "Input / Gamepad",
                vec![
                    row(
                        "activeGamepad",
                        pad.active
                            .as_ref()
                            .map_or_else(none, |a| format!("#{} {}", a.index, a.name)),
                    ),
                    row("connected", pad.connected.len().to_string()),
                    row(
                        "activeIndex",
                        pad.active
                            .as_ref()
                            .map_or_else(none, |a| a.index.to_string()),
                    ),
                    row(
                        "layout",
                        pad.active
                            .as_ref()
                            .map_or_else(none, |a| a.layout.to_string()),
                    ),
                    row("platform", runtime_platform()),
                    row(
                        "browserMap",
                        active_raw.map_or_else(none, |raw| {
                            if raw.mapping.is_empty() {
                                "none".to_string()
                            } else {
                                raw.mapping.to_string()
                            }
                        }),
                    ),
                    row(
                        "vid/pid",
                        active_raw
                            .and_then(|raw| vendor_product(&raw.id))
                            .map_or_else(none, |(v, p)| format!("{v}:{p}")),
                    ),
                    row(
                        "rawCounts",
                        active_raw.map_or_else(none, |raw| {
                            format!("{} buttons / {} axes", raw.buttons.len(), raw.axes.len())
                        }),
                    ),
                    row("pads", pads),
                    row(
                        "pressedButtons",
                        if pressed.is_empty() {
                            none()
                        } else {
                            pressed.join(", ")
                        },
                    ),
                    row(
                        "leftStick",
                        format!("{direction} ({}, {})", fixed(lx, 2), fixed(ly, 2)),
                    ),
                    row("rawButtons", active_raw.map_or_else(none, raw_pressed)),
                    row("rawAxes", active_raw.map_or_else(none, raw_axes)),
                    row("inputRepeat", input_repeat),
                    row(
                        "holdProgress",
                        active_input.as_ref().map_or_else(none, |input| {
                            format!(
                                "{} {}",
                                input.label,
                                format_ms(now.duration_since(input.started_at))
                            )
                        }),
                    ),
                    row("lastEventPad", event_pad),
                    row("eventAge", event_age),
                    row("eventStatus", event_status),
                    row("eventEcho", event_echo),
                ],
            ),
            section(
                "Focus",
                vec![
                    row(
                        "currentFocusId",
                        navigation.current_focus_id.clone().unwrap_or_else(none),
                    ),
                    row(
                        "currentRegionId",
                        navigation
                            .region
                            .as_ref()
                            .map_or_else(none, |region| region.id.clone()),
                    ),
                    row(
                        "regionPath",
                        if navigation.region_path.is_empty() {
                            none()
                        } else {
                            navigation.region_path.join(" > ")
                        },
                    ),
                    row("orientation", orientation.map_or_else(none, str::to_string)),
                    row(
                        "itemState",
                        navigation
                            .node
                            .as_ref()
                            .map_or_else(none, |node| node.navigation_state.as_str().to_string()),
                    ),
                    row("remembered", remembered),
                ],
            ),
            section(
                "Movement",
                vec![
                    row(
                        "lastInput",
                        last_input
                            .as_ref()
                            .map_or_else(none, |input| format!("{}.{}", input.source, input.label)),
                    ),
                    row("moveResult", "Not tracked by isolated debug"),
                ],
            ),
            section(
                "Actions",
                vec![
                    row("lastAction", "Not tracked by isolated debug"),
                    row("focusedActions", focused_actions),
                ],
            ),
            section(
                "Layers",
                vec![
                    row(
                        "activeLayerId",
                        snapshot.active_layer_id.clone().unwrap_or_else(none),
                    ),
                    row(
                        "layerStack",
                        if snapshot.layer_ids.is_empty() {
                            none()
                        } else {
                            snapshot.layer_ids.join(" > ")
                        },
                    ),
                ],
            ),
            section(
                "Counts",
                vec![
                    row("nodes", snapshot.node_count.to_string()),
                    row("regions", snapshot.region_count.to_string()),
                    row("layers", snapshot.layer_count.to_string()),
                    row("listeners", listeners.to_string()),
                ],
            ),
            section(
                "Gamepad Visualizer",
                vec![visualizer(&pad, infinite, scale, content_width - 2. - 24.)],
            ),
        ];

        div()
            .relative()
            .flex_none()
            .w(px(width))
            .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
            .child(
                div()
                    .id(SCROLL_ID)
                    .w_full()
                    .max_h(px(max_height))
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .p(px(theme::spacing(4.)))
                    .rounded(px(theme::spacing(3.)))
                    .border_1()
                    .border_color(theme::secondary_border())
                    .bg(theme::surface())
                    .text_color(theme::text())
                    .children(sections),
            )
            .into_any_element()
    }
}
