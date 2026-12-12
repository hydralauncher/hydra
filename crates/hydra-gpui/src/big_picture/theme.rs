//! Big Picture's tokens and its font: Space Grotesk 300 to 700, with the
//! platform's sans-serif behind it for the scripts the font lacks (Cyrillic,
//! Greek).

use gpui::Rgba;

/// A color with its alpha kept in 8 bits (`rgba(..., 0.06)` is 15/255), so
/// a translucent fill blends to the same 8-bit value.
pub fn rgba8(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    crate::theme::rgba8(r, g, b, quantize_alpha(a))
}

/// `a` rounded to an 8-bit alpha.
pub fn quantize_alpha(a: f32) -> f32 {
    (a.clamp(0.0, 1.0) * 255.0).round() / 255.0
}

/// `rgba(255, 255, 255, a)` with an 8-bit alpha.
pub fn white(a: f32) -> Rgba {
    rgba8(255, 255, 255, a)
}

/// `rgba(0, 0, 0, a)` with an 8-bit alpha.
pub fn black(a: f32) -> Rgba {
    rgba8(0, 0, 0, a)
}

/// A color with its alpha replaced (8-bit, as `color-mix(.., transparent)` gives).
pub fn with_alpha(c: Rgba, a: f32) -> Rgba {
    crate::theme::with_alpha(c, quantize_alpha(a))
}

/// `--font-space-grotesk`
pub const FONT: &str = "Space Grotesk";

/// The fonts behind Space Grotesk: the platform's sans-serif (Arial on
/// Windows, Helvetica on macOS, the fontconfig default elsewhere), then the
/// fonts for symbols and emoji.
#[cfg(windows)]
const FONT_FALLBACKS: &[&str] = &[
    "Arial",
    "Segoe UI Emoji",
    "Cambria Math",
    "Segoe UI Symbol",
    "Segoe UI Historic",
];
#[cfg(target_os = "macos")]
const FONT_FALLBACKS: &[&str] = &[
    "Helvetica",
    "Apple Color Emoji",
    "STIX Two Math",
    "Apple Symbols",
];
#[cfg(not(any(windows, target_os = "macos")))]
const FONT_FALLBACKS: &[&str] = &[
    "DejaVu Sans",
    "Noto Color Emoji",
    "Noto Sans Math",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
];

/// The window's font: Space Grotesk with [`FONT_FALLBACKS`] behind it.
pub fn root_font<E: gpui::Styled>(mut el: E) -> E {
    let style = el.text_style();
    style.font_family = Some(FONT.into());
    style.font_fallbacks = Some(gpui::FontFallbacks::from_fonts(
        FONT_FALLBACKS.iter().map(|f| f.to_string()).collect(),
    ));
    el
}

/// Space Grotesk's `line-height: normal`: (984 + 292) / 1000 of the size
/// (hhea ascent and descent, no line gap).
pub const LINE_HEIGHT_NORMAL: f32 = 1.276;

/// The `line-height: normal` box for Space Grotesk at `size`: the ascent
/// and the descent are rounded to whole pixels apart (14px gives 18, 16px
/// 21, 13px 17).
pub fn normal_line_height(size: f32) -> gpui::Pixels {
    gpui::px((0.984 * size).round() + (0.292 * size).round())
}

/// `line-height: normal` of a line showing `text`: the line box grows to
/// every font the line uses, so an emoji (drawn with Segoe UI
/// Emoji, ascent 2210 / descent 514 per 2048) makes a 14px line 19px
/// tall instead of 18 ("Finals Week ✍🏻" on Home).
pub fn normal_line_height_for(text: &str, size: f32) -> gpui::Pixels {
    let base = normal_line_height(size);
    let emoji = text.chars().any(|c| {
        matches!(c as u32,
            0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x1F000..=0x1FAFF | 0xFE0F)
    });
    if !emoji {
        return base;
    }
    let segoe = (2210. / 2048. * size).round() + (514. / 2048. * size).round();
    base.max(gpui::px(segoe))
}

/// The window's background, `#0a0a0a`.
pub const WINDOW_BACKGROUND: u32 = 0x0a0a0a;

/// `--primary`
pub fn primary() -> Rgba {
    rgba8(255, 255, 255, 1.0)
}
/// `--secondary`
pub fn secondary() -> Rgba {
    rgba8(20, 20, 20, 1.0)
}
/// `--tertiary`
pub fn tertiary() -> Rgba {
    rgba8(185, 2, 2, 1.0)
}
/// `--success`
pub fn success() -> Rgba {
    rgba8(138, 235, 19, 1.0)
}
/// `--alert`
pub fn alert() -> Rgba {
    rgba8(243, 198, 17, 1.0)
}
/// `--error`
pub fn error() -> Rgba {
    rgba8(225, 29, 72, 1.0)
}
/// `--sucess-secondary` (sic)
pub fn success_secondary() -> Rgba {
    rgba8(138, 235, 19, 0.5)
}
/// `--alert-secondary`
pub fn alert_secondary() -> Rgba {
    rgba8(243, 198, 17, 0.5)
}
/// `--error-secondary`
pub fn error_secondary() -> Rgba {
    rgba8(225, 29, 72, 0.5)
}
/// `--sucess-background`
pub fn success_background() -> Rgba {
    rgba8(138, 235, 19, 0.05)
}
/// `--alert-background`
pub fn alert_background() -> Rgba {
    rgba8(243, 198, 17, 0.05)
}
/// `--error-background`
pub fn error_background() -> Rgba {
    rgba8(225, 29, 72, 0.05)
}
/// `--background`
pub fn background() -> Rgba {
    rgba8(8, 8, 8, 1.0)
}
/// `--surface`
pub fn surface() -> Rgba {
    rgba8(14, 14, 14, 1.0)
}
/// `--text`
pub fn text() -> Rgba {
    rgba8(206, 206, 206, 1.0)
}
/// `--text-secondary`
pub fn text_secondary() -> Rgba {
    rgba8(131, 131, 131, 1.0)
}
/// `--text-error`
pub fn text_error() -> Rgba {
    rgba8(225, 29, 72, 1.0)
}
/// CSS `color-mix(in srgb, a (1 - t), b t)`: interpolated with premultiplied
/// alpha, so a translucent colour's own colour weighs by its alpha
/// (`color-mix(in srgb, var(--border) 90%, var(--primary))` is a 19% gray of
/// 137, not the 33 a straight mix gives).
pub fn color_mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0., 1.);
    let alpha = a.alpha * (1. - t) + b.alpha * t;
    if alpha <= 0. {
        return Rgba::new(0., 0., 0., 0.);
    }
    let channel = |x: f32, y: f32| (x * a.alpha * (1. - t) + y * b.alpha * t) / alpha;
    Rgba::new(
        channel(a.red, b.red),
        channel(a.green, b.green),
        channel(a.blue, b.blue),
        alpha,
    )
}

/// `--border`
pub fn border() -> Rgba {
    rgba8(8, 8, 8, 0.1)
}
/// `--secondary-border`
pub fn secondary_border() -> Rgba {
    rgba8(255, 255, 255, 0.1)
}
/// `--tertiary-border`
pub fn tertiary_border() -> Rgba {
    rgba8(185, 2, 2, 0.1)
}
/// `--error-border`
pub fn error_border() -> Rgba {
    rgba8(225, 29, 72, 0.1)
}
/// `--primary-hover`
pub fn primary_hover() -> Rgba {
    rgba8(255, 255, 255, 0.8)
}
/// `--secondary-hover`
pub fn secondary_hover() -> Rgba {
    rgba8(255, 255, 255, 0.15)
}
/// `--tertiary-hover`
pub fn tertiary_hover() -> Rgba {
    rgba8(185, 2, 2, 0.5)
}
/// `--error-hover`
pub fn error_hover() -> Rgba {
    rgba8(225, 29, 72, 0.2)
}

/// `--spacing-unit` (0.25rem)
pub const SPACING_UNIT: f32 = 4.0;
/// `calc(var(--spacing-unit) * n)`
pub const fn spacing(n: f32) -> f32 {
    SPACING_UNIT * n
}
/// `--big-picture-header-height`
pub const HEADER_HEIGHT: f32 = 56.0;
