//! Design tokens, and the CSS timing functions the transitions use.

use std::time::Instant;

use gpui::{Hsla, Rgba};

pub const FONT: &str = "Noto Sans";

/// The window root's font: [`FONT`] with the fonts Chromium's system
/// fallback finds for what Noto Sans lacks (math letters, symbols, historic
/// scripts). Parley's own fallback looks fonts up per script, and for the
/// Common script it found none for, say, U+1D56C (a leaderboard name drew
/// boxes). The emoji font comes first: parley tries these families for
/// emoji clusters too, before its emoji font, and the symbol fonts have
/// monochrome emoji.
pub fn root_font<E: gpui::Styled>(mut el: E) -> E {
    let family = OVERRIDES
        .with(|o| o.borrow().font.clone())
        .unwrap_or_else(|| FONT.into());
    let style = el.text_style();
    style.font_family = Some(family);
    style.font_fallbacks = Some(gpui::FontFallbacks::from_fonts(
        FONT_FALLBACKS.iter().map(|f| f.to_string()).collect(),
    ));
    el
}

#[cfg(windows)]
const FONT_FALLBACKS: &[&str] = &[
    "Segoe UI Emoji",
    "Cambria Math",
    "Segoe UI Symbol",
    "Segoe UI Historic",
];
#[cfg(target_os = "macos")]
const FONT_FALLBACKS: &[&str] = &["Apple Color Emoji", "STIX Two Math", "Apple Symbols"];
#[cfg(not(any(windows, target_os = "macos")))]
const FONT_FALLBACKS: &[&str] = &[
    "Noto Color Emoji",
    "Noto Sans Math",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "DejaVu Sans",
];

/// A design token's color. The active custom theme's text color stands in
/// for [`BODY`] (a theme's `body { color }` reaches what inherits it).
pub fn hex(rgb: u32) -> Rgba {
    if rgb == BODY
        && let Some(body) = OVERRIDES.with(|o| o.borrow().body)
    {
        return body;
    }
    gpui::rgb(rgb)
}

/// What the active custom theme replaces (custom_theme).
#[derive(Default)]
struct Overrides {
    body: Option<Rgba>,
    font: Option<gpui::SharedString>,
}

thread_local! {
    static OVERRIDES: std::cell::RefCell<Overrides> = std::cell::RefCell::new(Overrides::default());
}

/// The custom theme's body text color and window font (None: the native ones).
pub fn set_overrides(body: Option<Rgba>, font: Option<gpui::SharedString>) {
    OVERRIDES.with(|o| *o.borrow_mut() = Overrides { body, font });
}

/// `rgba(r, g, b, a)` as CSS writes it.
pub fn rgba8(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
}

pub fn white(a: f32) -> Rgba {
    rgba8(255, 255, 255, a)
}

pub fn black(a: f32) -> Rgba {
    rgba8(0, 0, 0, a)
}

pub fn hsla(c: Rgba) -> Hsla {
    gpui::rgb_to_hsla(c)
}

pub fn with_alpha(mut c: Rgba, a: f32) -> Rgba {
    c.alpha *= a;
    c
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba::new(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
        a.alpha + (b.alpha - a.alpha) * t,
    )
}

/// (r, g, b, a) in 0..1.
pub fn parts(c: Rgba) -> [f32; 4] {
    [c.red, c.green, c.blue, c.alpha]
}

pub const BACKGROUND: u32 = 0x121212;
pub const DARK_BACKGROUND: u32 = 0x0d0d0d;
pub const MUTED: u32 = 0xf0f1f7;
pub const BODY: u32 = 0xd0d1d7;
pub const TEXT_SELECTION: u32 = 0x3e62c099;
pub const HIDDEN_CARET: u32 = 0x00000000;
pub const SUBTLE: u32 = 0x8e919b;
pub const WARNING: u32 = 0xffc107;
pub const BRAND_TEAL: u32 = 0x16b195;
pub const ERROR: u32 = 0xe11d48;
pub const DANGER: u32 = 0x801d1e;
pub const SUCCESS: u32 = 0x1c9749;
pub const BRAND_BLUE: u32 = 0x3e62c0;
pub const DISABLED_OPACITY: f32 = 0.5;
pub const ACTIVE_OPACITY: f32 = 0.7;

pub fn border() -> Rgba {
    white(0.08)
}

pub const BODY_SIZE: f32 = 14.0;
pub const HINT_SIZE: f32 = 13.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const TINY_SIZE: f32 = 11.0;
/// Chromium doesn't inherit font-size into <button>/<input>: 13.33px.
pub const BUTTON_SIZE: f32 = 13.33;

/// Software rendering: the main window draws on Windows' WARP (Direct3D on
/// the CPU, a PC whose GPU has no Direct3D 11 driver). Set once the main
/// window exists ([`note_renderer`]).
static SOFTWARE_RENDERING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether the main window draws on the CPU ([`SOFTWARE_RENDERING`]): motion
/// is reduced, trailers wait for their play button and animated images hold
/// their first frame, since every frame costs CPU time the app needs.
pub fn software_rendering() -> bool {
    SOFTWARE_RENDERING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The main window's GPU, once it exists: written to the log (the GPU
/// library's own lines don't reach the log files), and on software
/// rendering motion is reduced from then on, as with Windows' "Show
/// animations" off.
pub fn note_renderer(window: &gpui::Window, cx: &mut gpui::App) {
    let Some(gpu) = window.gpu_specs() else {
        log::info!("GPU: unknown");
        return;
    };
    log::info!(
        "GPU: {} ({} {}){}",
        gpu.device_name,
        gpu.driver_name,
        gpu.driver_info,
        if gpu.is_software_emulated {
            ", software rendering"
        } else {
            ""
        }
    );
    if let Some(skipped) = crate::services::rendering::skipped_legacy_gpu() {
        log::warn!("GPU: {skipped} not used: it is on AMD's legacy driver");
    }
    crate::services::analytics::note_window(&gpu, window, cx);
    if gpu.is_software_emulated {
        let already = SOFTWARE_RENDERING.swap(true, std::sync::atomic::Ordering::Relaxed);
        #[cfg(windows)]
        hydra_media::video::use_cpu_frames();
        cx.set_reduce_motion(true);
        hydra_theme::css::set_reduced_motion(true);
        // what scrolls under the pointer changes hover once the wheel pauses, not every frame
        gpui::set_hover_delay_after_scroll(SCROLL_HOVER_DELAY);
        // a reopened main window finds the theme already stripped
        if !already {
            crate::custom_theme::reapply(cx);
        }
    }
}

/// On software rendering, how long the wheel pauses before what scrolled under
/// the pointer takes the hover (Chromium also updates hover once a scroll
/// settles, not on every scrolled frame).
pub const SCROLL_HOVER_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

/// prefers-reduced-motion: Chromium reads "Show animations in Windows"
/// (SPI_GETCLIENTAREAANIMATION). Software rendering reduces it too.
pub fn reduced_motion() -> bool {
    software_rendering() || system_reduced_motion()
}

#[cfg(windows)]
pub fn system_reduced_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut std::ffi::c_void,
            ini: u32,
        ) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut enabled: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    ok != 0 && enabled == 0
}

#[cfg(not(windows))]
pub fn system_reduced_motion() -> bool {
    false
}

// ---- CSS timing functions ---------------------------------------------------

/// `cubic-bezier(x1, y1, x2, y2)`, solved for x like Chromium (Newton, then bisection).
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    let sample_x = |s: f32| ((ax * s + bx) * s + cx) * s;
    let sample_dx = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;
    let mut s = t;
    for _ in 0..8 {
        let x = sample_x(s) - t;
        if x.abs() < 1e-5 {
            return ((ay * s + by) * s + cy) * s;
        }
        let d = sample_dx(s);
        if d.abs() < 1e-6 {
            break;
        }
        s -= x / d;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    s = t;
    for _ in 0..32 {
        let x = sample_x(s);
        if (x - t).abs() < 1e-5 {
            break;
        }
        if x < t {
            lo = s;
        } else {
            hi = s;
        }
        s = (lo + hi) / 2.0;
    }
    ((ay * s + by) * s + cy) * s
}

pub fn ease(t: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.0, t)
}

pub fn ease_out(t: f32) -> f32 {
    cubic_bezier(0.0, 0.0, 0.58, 1.0, t)
}

pub fn ease_in(t: f32) -> f32 {
    cubic_bezier(0.42, 0.0, 1.0, 1.0, t)
}

pub fn ease_in_out(t: f32) -> f32 {
    cubic_bezier(0.42, 0.0, 0.58, 1.0, t)
}

/// A CSS transition on one number: retargets from where it is, like the
/// browser does when a :hover flips mid-transition (same duration again).
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Option<Instant>,
    duration_ms: f32,
    easing: fn(f32) -> f32,
}

impl Tween {
    pub fn new(value: f32, duration_ms: f32, easing: fn(f32) -> f32) -> Self {
        Self {
            from: value,
            to: value,
            start: None,
            duration_ms,
            easing,
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            return self.to;
        };
        let t = (now.duration_since(start).as_secs_f32() * 1000.0 / self.duration_ms).min(1.0);
        self.from + (self.to - self.from) * (self.easing)(t)
    }

    pub fn running(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|s| now.duration_since(s).as_secs_f32() * 1000.0 < self.duration_ms)
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn set(&mut self, to: f32, now: Instant) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        // software rendering: transitions end at once (each step is a frame
        // drawn on the CPU)
        if software_rendering() {
            self.jump(to);
            return;
        }
        self.from = self.value(now);
        self.to = to;
        self.start = Some(now);
    }

    pub fn jump(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.start = None;
    }
}

/// CSS `monospace`, Chromium's default fixed font: Consolas on Windows,
/// Menlo on macOS, fontconfig's `monospace` on Linux (DejaVu Sans Mono on
/// most systems). Only name families the system has: GPUI draws a missing
/// family's text glyph by glyph from the window's fallback fonts (on Linux
/// a friend code's digits came from Noto Color Emoji, which has them for
/// the keycaps, between letters from another font).
pub fn monospace() -> &'static str {
    if cfg!(windows) {
        "Consolas"
    } else if cfg!(target_os = "macos") {
        "Menlo"
    } else {
        static FAMILY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        FAMILY.get_or_init(|| {
            hydra_core::process::command("fc-match")
                .args(["-f", "%{family[0]}", "monospace"])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok())
                .map(|family| family.trim().to_string())
                .filter(|family| !family.is_empty())
                .unwrap_or_else(|| "DejaVu Sans Mono".to_string())
        })
    }
}

/// `font-family: <families>, monospace`: the first of `families` the system
/// has, else [`monospace`].
pub fn monospace_stack(families: &'static [&'static str], cx: &gpui::App) -> gpui::SharedString {
    thread_local! {
        static FOUND: std::cell::RefCell<std::collections::HashMap<usize, gpui::SharedString>> =
            Default::default();
    }
    let key = families.as_ptr() as usize;
    if let Some(found) = FOUND.with(|f| f.borrow().get(&key).cloned()) {
        return found;
    }
    let names = cx.text_system().all_font_names();
    let found: gpui::SharedString = families
        .iter()
        .find(|family| names.iter().any(|n| n == *family))
        .copied()
        .unwrap_or_else(monospace)
        .to_string()
        .into();
    FOUND.with(|f| f.borrow_mut().insert(key, found.clone()));
    found
}
