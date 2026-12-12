//! The notification card: its keyframes as per-frame values and the 360x180
//! box that holds it. The card is laid out with absolute boxes; content-in's
//! `scale()` and ellipses-out's `scale: 1.5` are element transforms.
//! The gradients the trophy, the chip and the platinum card use, and the
//! blurred shine, are drawn once on the CPU into small textures.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, BoxShadow, FontWeight, IntoElement, ParentElement, RenderImage, Rgba, SharedString,
    Styled, StyledImage, TextRun, Window, div, img, point, prelude::FluentBuilder, px, svg,
};
use image::RgbaImage;

use crate::assets::icon;
use crate::gradients::render_linear;
use crate::images::render_image;
use crate::theme::{self, black, hex, white};

/// Hidden width of the collapsed card (content-in / content-wait).
pub const COLLAPSED: f32 = 80.0;
/// The 360px box less its 40px horizontal margin.
pub const EXPANDED: f32 = 320.0;
pub(super) const OPENING: f32 = 1_800.0;
/// How long a card shows before it closes (ms).
pub const SHOWN: f32 = 4_000.0;
/// How long the closing lasts (ms).
pub const CLOSING: f32 = 450.0;
pub const WIDTH: f32 = 360.0;
pub const HEIGHT: f32 = 180.0;
const MARGIN_X: f32 = 40.0;
const MARGIN_TOP: f32 = 52.0;
const MARGIN_BOTTOM: f32 = 28.0;
/// the text column: 320 - padding (8 + 16) - icon 64 - gap 8
const TEXT_WIDTH: f32 = 224.0;
const LINE: f32 = 20.0;
const HIDDEN_ICON_INDENT: f32 = 20.0;
const HIDDEN_ICON_TOP: f32 = 3.0;
const HIDDEN_ICON_SIZE: f32 = 16.0;
const TITLE_MAX_LINES: usize = 3;

// ---- frames -------------------------------------------------------------

/// One animation frame of the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub outer_width: f32,
    pub outer_scale: f32,
    pub outer_opacity: f32,
    pub outer_dy: f32,
    pub dark_opacity: f32,
    pub trophy_opacity: f32,
    pub ellipses_opacity: f32,
    pub ellipses_scale: f32,
    pub title_dy: f32,
    pub title_opacity: f32,
    pub description_dy: f32,
    pub description_opacity: f32,
    pub chip_dy: f32,
    pub chip_opacity: f32,
    pub shine_x: f32,
}

/// CSS `ease-in-out`: cubic-bezier(0.42, 0, 0.58, 1).
pub fn ease_in_out(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let bezier = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..30 {
        let mid = (low + high) / 2.0;
        if bezier(mid, 0.42, 0.58) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    bezier((low + high) / 2.0, 0.0, 1.0)
}

/// Eased progress of a keyframe segment that starts at `start` and lasts `duration`.
fn segment(t: f32, start: f32, duration: f32) -> f32 {
    ease_in_out((t - start) / duration)
}

/// The card `t` ms after it started playing.
pub fn frame_at(t: f32) -> Frame {
    let intro = if t < 450.0 {
        segment(t, 0.0, 450.0)
    } else {
        1.0
    };
    let reveal = segment(t, 900.0, 450.0);
    let revealing = t >= 900.0;
    let ellipses = if t < 900.0 {
        segment(t, 0.0, 900.0)
    } else {
        1.0
    };
    Frame {
        // content-in (scale, opacity), content-wait, content-expand
        outer_scale: intro,
        outer_opacity: intro,
        outer_width: if t < 900.0 {
            COLLAPSED
        } else {
            COLLAPSED + (EXPANDED - COLLAPSED) * reveal
        },
        outer_dy: 0.0,
        // dark-overlay: 0.7 until 50%, then out (900ms)
        dark_opacity: if t < 450.0 {
            0.7
        } else {
            0.7 * (1.0 - segment(t, 450.0, 450.0))
        },
        // trophy-out: 1 until 50%, then out (900ms)
        trophy_opacity: if t < 450.0 {
            1.0
        } else {
            1.0 - segment(t, 450.0, 450.0)
        },
        // ellipses-out: fade and grow to 1.5 (900ms), then the element's own opacity 0
        ellipses_opacity: if t < 900.0 { 1.0 - ellipses } else { 0.0 },
        ellipses_scale: if t < 900.0 { 1.0 + 0.5 * ellipses } else { 1.0 },
        // title-in / description-in at 900ms (hidden by the collapsed card before)
        title_dy: if revealing {
            10.0 * (1.0 - reveal)
        } else {
            0.0
        },
        title_opacity: if revealing { reveal } else { 1.0 },
        description_dy: if revealing {
            20.0 * (1.0 - reveal)
        } else {
            0.0
        },
        description_opacity: if revealing { reveal } else { 1.0 },
        // chip-stand-by, then chip-in at 900ms
        chip_dy: if revealing {
            20.0 * (1.0 - reveal)
        } else {
            0.0
        },
        chip_opacity: if revealing { reveal } else { 0.0 },
        // --rare shine at 1350ms
        shine_x: if (1350.0..OPENING).contains(&t) {
            420.0 * segment(t, 1350.0, 450.0)
        } else {
            0.0
        },
    }
}

/// `--closing`: every other animation off, content-out on the card and the chip.
pub fn closing_frame(t: f32) -> Frame {
    let out = segment(t, 0.0, CLOSING);
    Frame {
        outer_width: EXPANDED,
        outer_scale: 1.0,
        outer_opacity: 1.0 - out,
        outer_dy: -20.0 * out,
        dark_opacity: 0.0,
        trophy_opacity: 0.0,
        ellipses_opacity: 0.0,
        ellipses_scale: 1.0,
        title_dy: 0.0,
        title_opacity: 1.0,
        description_dy: 0.0,
        description_opacity: 1.0,
        chip_dy: -20.0 * out,
        chip_opacity: 1.0 - out,
        shine_x: 0.0,
    }
}

/// The frame `t` ms into a card's life (4s shown, then the closing).
pub fn frame_for(t: f32) -> Frame {
    if t < SHOWN {
        frame_at(t)
    } else {
        closing_frame(t - SHOWN)
    }
}

// ---- the card's content ---------------------------------------------------

/// What one notification shows.
#[derive(Clone)]
pub struct CardData {
    pub title: SharedString,
    pub description: SharedString,
    /// the achievement icon; None: the Hydra logo stand-in (contain)
    pub icon: Option<Arc<RenderImage>>,
    pub hidden: bool,
    pub rare: bool,
    pub platinum: bool,
    /// "+2440"; None: no chip
    pub points: Option<SharedString>,
    /// A screenshot toast: "screenshot" | "screenshot-error" (the camera or
    /// alert glyph in a tinted box, no trophy overlay, no sound).
    pub variant: Option<&'static str>,
}

impl CardData {
    fn is_screenshot_error(&self) -> bool {
        self.variant == Some("screenshot-error")
    }

    /// --screenshot-error: the description clamps at 3 lines, else 2.
    fn description_max_lines(&self) -> usize {
        if self.is_screenshot_error() { 3 } else { 2 }
    }
}

// ---- textures -------------------------------------------------------------

/// The 14 stops of the --rare (gold) and --platinum (teal) gradients.
const GOLD: [(u32, f32); 14] = [
    (0xe8ad15, 18.96),
    (0xd5900f, 26.41),
    (0xe8ad15, 29.99),
    (0xe4aa15, 38.89),
    (0xca890e, 42.43),
    (0xca880e, 46.59),
    (0xecbe1a, 50.08),
    (0xecbd1a, 53.48),
    (0xb3790d, 57.39),
    (0x66470a, 75.64),
    (0xa37a13, 78.2),
    (0x987112, 79.28),
    (0x503808, 83.6),
    (0x3e2d08, 85.77),
];
const TEAL: [(u32, f32); 14] = [
    (0x15e8d6, 18.96),
    (0x0fd5a7, 26.41),
    (0x15e8b7, 29.99),
    (0x15e4b4, 38.89),
    (0x0eca7f, 42.43),
    (0x0eca9e, 46.59),
    (0x1aecbb, 50.08),
    (0x1aecb0, 53.48),
    (0x0db392, 57.39),
    (0x0a6648, 75.64),
    (0x13a38b, 78.2),
    (0x129862, 79.28),
    (0x085042, 83.6),
    (0x083e31, 85.77),
];

fn stops(list: &[(u32, f32)]) -> Vec<(Rgba, f32)> {
    list.iter().map(|(c, p)| (hex(*c), p / 100.0)).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Tint {
    Gold,
    Teal,
}

impl Tint {
    fn stops(self) -> Vec<(Rgba, f32)> {
        stops(match self {
            Tint::Gold => &GOLD,
            Tint::Teal => &TEAL,
        })
    }
}

#[derive(Default)]
struct Textures {
    /// by (tint, device px)
    trophies: HashMap<(Tint, u32), Arc<RenderImage>>,
    /// by (tint, angle, device w, device h)
    chips: HashMap<(Tint, u32, u32, u32), Arc<RenderImage>>,
    /// by (device w, device h)
    platinum: HashMap<(u32, u32), Arc<RenderImage>>,
    /// by device scale (x100)
    shine: HashMap<u32, Arc<RenderImage>>,
}

thread_local! {
    static TEXTURES: RefCell<Textures> = RefCell::new(Textures::default());
}

fn device(v: f32, scale: f32) -> u32 {
    (v * scale).round().max(1.0) as u32
}

/// trophy.svg as a mask over the 118deg gradient (`mask-image` + background).
fn trophy(tint: Tint, scale: f32) -> Option<Arc<RenderImage>> {
    let size = device(36.0, scale);
    if let Some(image) = TEXTURES.with(|t| t.borrow().trophies.get(&(tint, size)).cloned()) {
        return Some(image);
    }
    let svg = crate::assets::bytes("icons/notification-trophy.svg")?;
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let k = size as f32 / 36.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let mut fill = render_linear(size, size, &[(118.0, tint.stops())], 1.0);
    for (x, y, p) in fill.enumerate_pixels_mut() {
        let mask = pixmap.pixel(x, y).map_or(0, |m| m.alpha());
        p.0[3] = ((p.0[3] as u32 * mask as u32) / 255) as u8;
    }
    let image = render_image(fill);
    TEXTURES.with(|t| t.borrow_mut().trophies.insert((tint, size), image.clone()));
    Some(image)
}

/// The chip's gradient (gold at 160deg, teal at 118deg), w x 24.
fn chip_fill(tint: Tint, w: f32, scale: f32) -> Arc<RenderImage> {
    let angle = if tint == Tint::Gold { 160 } else { 118 };
    let (dw, dh) = (device(w, scale), device(24.0, scale));
    let key = (tint, angle, dw, dh);
    if let Some(image) = TEXTURES.with(|t| t.borrow().chips.get(&key).cloned()) {
        return image;
    }
    let image = render_image(render_linear(dw, dh, &[(angle as f32, tint.stops())], 1.0));
    TEXTURES.with(|t| t.borrow_mut().chips.insert(key, image.clone()));
    image
}

/// --platinum __container: linear-gradient(94deg, #1c1c1c -25%, #044838 100%).
fn platinum_fill(w: f32, h: f32, scale: f32) -> Arc<RenderImage> {
    let key = (device(w, scale), device(h, scale));
    if let Some(image) = TEXTURES.with(|t| t.borrow().platinum.get(&key).cloned()) {
        return image;
    }
    let image = render_image(render_linear(
        key.0,
        key.1,
        &[(94.0, vec![(hex(0x1c1c1c), -0.25), (hex(0x044838), 1.0)])],
        1.0,
    ));
    TEXTURES.with(|t| t.borrow_mut().platinum.insert(key, image.clone()));
    image
}

/// The --rare shine (`__container::before`): a 29x134 #d9d9d9 bar rotated
/// 36deg, blur(8px), at opacity .2. The image is the bar's bounds plus three
/// blur radii; its center is the bar's center.
const SHINE_HALF_W: f32 = 76.0;
const SHINE_HALF_H: f32 = 87.0;

fn shine(scale: f32) -> Arc<RenderImage> {
    let key = (scale * 100.0).round() as u32;
    if let Some(image) = TEXTURES.with(|t| t.borrow().shine.get(&key).cloned()) {
        return image;
    }
    let (w, h) = (
        device(SHINE_HALF_W * 2.0, scale),
        device(SHINE_HALF_H * 2.0, scale),
    );
    let (sin, cos) = 36f32.to_radians().sin_cos();
    // coverage of the rotated bar, 4x4 samples per pixel
    let mut cover = vec![0.0f32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = (x as f32 + (sx as f32 + 0.5) / 4.0) / scale - SHINE_HALF_W;
                    let py = (y as f32 + (sy as f32 + 0.5) / 4.0) / scale - SHINE_HALF_H;
                    // undo rotate(36deg)
                    let u = px * cos + py * sin;
                    let v = -px * sin + py * cos;
                    if u.abs() <= 14.5 && v.abs() <= 67.0 {
                        hits += 1;
                    }
                }
            }
            cover[(y * w + x) as usize] = hits as f32 / 16.0;
        }
    }
    // blur(8px): a Gaussian with a standard deviation of 8px, separable
    let sigma = 8.0 * scale;
    let radius = (sigma * 3.0).ceil() as i32;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    let kernel: Vec<f32> = kernel.iter().map(|k| k / sum).collect();
    let blur = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![0.0f32; src.len()];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut acc = 0.0;
                for (i, k) in kernel.iter().enumerate() {
                    let d = i as i32 - radius;
                    let (sx, sy) = if horizontal { (x + d, y) } else { (x, y + d) };
                    if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                        acc += k * src[(sy as u32 * w + sx as u32) as usize];
                    }
                }
                out[(y as u32 * w + x as u32) as usize] = acc;
            }
        }
        out
    };
    let blurred = blur(&blur(&cover, true), false);
    let mut img = RgbaImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let a = blurred[(y * w + x) as usize] * 0.2;
        *p = image::Rgba([
            0xd9,
            0xd9,
            0xd9,
            (a * 255.0).round().clamp(0.0, 255.0) as u8,
        ]);
    }
    let image = render_image(img);
    TEXTURES.with(|t| t.borrow_mut().shine.insert(key, image.clone()));
    image
}

/// Drop the textures (the card left for good).
pub fn release(window: &mut Window) {
    let textures = TEXTURES.with(|t| std::mem::take(&mut *t.borrow_mut()));
    for image in textures
        .trophies
        .into_values()
        .chain(textures.chips.into_values())
        .chain(textures.platinum.into_values())
        .chain(textures.shine.into_values())
    {
        let _ = window.drop_image(image);
    }
}

// ---- layout ---------------------------------------------------------------

fn lines(text: &str, bold: bool, width: f32, window: &mut Window) -> usize {
    if text.is_empty() {
        return 0;
    }
    let mut font = gpui::font(theme::FONT);
    if bold {
        font.weight = FontWeight::BOLD;
    }
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::hsla(hex(theme::MUTED)),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    window
        .text_system()
        .shape_text(
            SharedString::from(text.to_string()),
            px(theme::BODY_SIZE),
            &[run],
            Some(px(width)),
            None,
        )
        .map(|s| s.line_count())
        .unwrap_or(1)
}

fn hidden_title_split(title: &str, window: &mut Window) -> usize {
    if title.is_empty() {
        return 0;
    }
    let mut font = gpui::font(theme::FONT);
    font.weight = FontWeight::BOLD;
    let run = TextRun {
        len: title.len(),
        font,
        color: theme::hsla(hex(theme::MUTED)),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    let Ok(shaped) = window.text_system().shape_text(
        SharedString::from(title.to_string()),
        px(theme::BODY_SIZE),
        &[run],
        Some(px(TEXT_WIDTH - HIDDEN_ICON_INDENT)),
        None,
    ) else {
        return 0;
    };
    let end = shaped
        .visual_lines()
        .first()
        .map_or(title.len(), |l| l.text_range.end)
        .min(title.len());
    if end >= title.len() {
        return end;
    }
    let before = title[..end].chars().next_back();
    let after = title[end..].chars().next();
    match (before, after) {
        (Some(b), Some(a))
            if b.is_ascii_alphanumeric()
                && a.is_ascii_alphanumeric()
                && !title[..end].contains(char::is_whitespace) =>
        {
            0
        }
        _ => end,
    }
}

/// The text column's measured lines: (title lines <= 3, description lines <= 2)
/// and, for a hidden title, the byte where its first line ends.
pub fn measure(data: &CardData, window: &mut Window) -> (usize, usize, usize) {
    let description =
        lines(&data.description, false, TEXT_WIDTH, window).min(data.description_max_lines());
    if data.hidden {
        let split = hidden_title_split(&data.title, window);
        let rest = data.title[split..].trim_start();
        let rest_lines = if rest.is_empty() {
            0
        } else {
            lines(rest, true, TEXT_WIDTH, window).min(TITLE_MAX_LINES - 1)
        };
        return (1 + rest_lines, description, split);
    }
    (
        lines(&data.title, true, TEXT_WIDTH, window).clamp(1, TITLE_MAX_LINES),
        description,
        0,
    )
}

fn chip_text_width(text: &str, window: &mut Window) -> f32 {
    let mut font = gpui::font(theme::FONT);
    font.weight = FontWeight::BOLD;
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::hsla(hex(theme::MUTED)),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_string()),
        px(theme::BODY_SIZE),
        &[run],
    );
    f32::from(shaped.width)
}

fn tint_of(data: &CardData) -> Option<Tint> {
    if data.platinum {
        Some(Tint::Teal)
    } else if data.rare {
        Some(Tint::Gold)
    } else {
        None
    }
}

/// `.achievement-notification`: the 360x180 box with the card anchored by
/// `right` / `bottom` (the position's side), at frame `f`.
pub fn render(
    data: &CardData,
    measured: (usize, usize, usize),
    f: &Frame,
    right: bool,
    bottom: bool,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let tint = tint_of(data);
    let (title_lines, description_lines, title_split) = measured;
    let title_h = title_lines as f32 * LINE;
    let text_h = title_h
        + if description_lines > 0 {
            4.0 + description_lines as f32 * LINE
        } else {
            0.0
        };
    // __container: padding 8 16 8 8 around max(icon 64, text)
    let content_h = text_h.max(64.0);
    let inner_h = content_h + 16.0;
    // __outer-container: the container plus its 1px border
    let (w, h) = (f.outer_width, inner_h + 2.0);
    let x0 = if right {
        WIDTH - MARGIN_X - w
    } else {
        MARGIN_X
    };
    let y0 = (if bottom {
        HEIGHT - MARGIN_BOTTOM - h
    } else {
        MARGIN_TOP
    }) + f.outer_dy;
    // content-in: transform scale(s) around the 80px box's center
    let s = f.outer_scale.max(0.0);
    // a custom theme's div.achievement-notification__container (the
    // --rare / --platinum one when the card is)
    let root_slot = if data.platinum {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_PLATINUM
    } else if data.rare {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_RARE
    } else {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION
    };
    let container_slot = if data.platinum {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_PLATINUM_CONTAINER
    } else if data.rare {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_RARE_CONTAINER
    } else {
        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_CONTAINER
    };
    // the padding box (inside the border), clipped
    let mut clip = div()
        .absolute()
        .left_0()
        .top_0()
        .w(px(w - 2.0))
        .h(px(h - 2.0))
        .overflow_hidden();
    // __container's background: 320 wide, revealed by the outer width
    clip = clip.child(match data.platinum {
        true => img(platinum_fill(EXPANDED, inner_h, scale))
            .absolute()
            .left_0()
            .top_0()
            .w(px(EXPANDED))
            .h(px(inner_h))
            .into_any_element(),
        false => div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(EXPANDED))
            .h(px(inner_h))
            .bg(hex(theme::BACKGROUND))
            .into_any_element(),
    });
    // the theme's container background over the native one (the platinum
    // fill stays under a theme that doesn't restyle it)
    if crate::custom_theme::apply::has_background(container_slot) {
        clip = clip.child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(EXPANDED))
                .h(px(inner_h))
                .map(|d| crate::custom_theme::apply::surface(d, container_slot, 0.)),
        );
    }
    // --rare: the shine behind the content (top -50%, left -60px)
    if data.rare {
        let center_x = -60.0 + 14.5 + f.shine_x;
        let center_y = -(h - 2.0) / 2.0 + 67.0;
        clip = clip.child(
            img(shine(scale))
                .absolute()
                .left(px(center_x - SHINE_HALF_W))
                .top(px(center_y - SHINE_HALF_H))
                .w(px(SHINE_HALF_W * 2.0))
                .h(px(SHINE_HALF_H * 2.0)),
        );
    }
    // __icon: 64x64, radius 2, vertically centered; --rare / --platinum
    // outline and glow
    let icon_y = 8.0 + (content_h - 64.0) / 2.0;
    let ring = tint.map(|t| if t == Tint::Teal { 0x0cf1ca } else { 0xf4a510 });
    let picture = match &data.icon {
        // --screenshot __icon: the camera or alert glyph (28) centered on
        // rgba(255,255,255,.06) in the muted color, or the error color on
        // its 0.16 tint
        _ if data.variant.is_some() => {
            let error = data.is_screenshot_error();
            let color = if error { theme::ERROR } else { theme::MUTED };
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(if error {
                    theme::with_alpha(hex(theme::ERROR), 0.16)
                } else {
                    white(0.06)
                })
                .child(
                    svg()
                        .path(icon(if error {
                            "alert-24"
                        } else {
                            "device-camera-24"
                        }))
                        .size(px(28.0))
                        .text_color(hex(color)),
                )
                .into_any_element()
        }
        Some(image) => img(image.clone())
            .size_full()
            .rounded(px(2.0))
            .object_fit(gpui::ObjectFit::Fill)
            .into_any_element(),
        None => img(SharedString::from("icons/hydra-notification.svg"))
            .size_full()
            .rounded(px(2.0))
            .object_fit(gpui::ObjectFit::Contain)
            .into_any_element(),
    };
    clip = clip.child(
        div()
            .absolute()
            .left(px(8.0))
            .top(px(icon_y))
            .size(px(64.0))
            .rounded(px(2.0))
            // img.achievement-notification__icon
            .map(|d| {
                crate::custom_theme::apply::base(
                    d,
                    crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_ICON,
                )
            })
            .when_some(ring, |d, ring| {
                d.shadow(vec![BoxShadow {
                    color: crate::theme::rgba8(
                        (ring >> 16) as u8,
                        (ring >> 8) as u8,
                        ring as u8,
                        0.25,
                    )
                    .into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(12.0),
                    spread_radius: px(0.),
                    inset: false,
                }])
            })
            .child(
                div()
                    .size_full()
                    .rounded(px(2.0))
                    .overflow_hidden()
                    .child(picture),
            )
            .when_some(ring, |d, ring| {
                d.child(
                    div()
                        .absolute()
                        .left(px(-1.0))
                        .top(px(-1.0))
                        .size(px(66.0))
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(hex(ring)),
                )
            }),
    );
    // __text-container: title (3 lines), description (2 lines); only once
    // the card is wider than the icon column
    if w > COLLAPSED {
        let text_x = 8.0 + 64.0 + 8.0;
        let text_y = 8.0 + (content_h - text_h) / 2.0;
        clip = clip.child(
            div()
                .absolute()
                .left(px(text_x))
                .top(px(text_y + f.title_dy))
                .w(px(TEXT_WIDTH))
                .h(px(title_h))
                .opacity(f.title_opacity)
                .when(data.hidden, |d| {
                    d.child(
                        svg()
                            .path(icon("eye-closed-16"))
                            .absolute()
                            .left_0()
                            .top(px(HIDDEN_ICON_TOP))
                            .size(px(HIDDEN_ICON_SIZE))
                            // span.achievement-notification__hidden-icon
                            .text_color(
                                crate::custom_theme::apply::icon_color(
                                    crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_HIDDEN_ICON,
                                )
                                .unwrap_or(theme::with_alpha(hex(theme::MUTED), 0.5)),
                            ),
                    )
                })
                .when(data.hidden, |d| {
                    let first = data.title[..title_split].trim_end().to_string();
                    let rest = data.title[title_split..].trim_start().to_string();
                    d.child(
                        div()
                            .absolute()
                            .left(px(HIDDEN_ICON_INDENT))
                            .top_0()
                            .w(px(TEXT_WIDTH - HIDDEN_ICON_INDENT))
                            .line_height(px(LINE))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_TITLE,
                                )
                            })
                            .child(first),
                    )
                    .when(!rest.is_empty(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(px(LINE))
                                .w(px(TEXT_WIDTH))
                                .line_height(px(LINE))
                                .line_clamp(TITLE_MAX_LINES - 1)
                                .text_ellipsis()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .map(|d| {
                                    crate::custom_theme::apply::text(
                                        d,
                                        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_TITLE,
                                    )
                                })
                                .child(rest),
                        )
                    })
                })
                .when(!data.hidden, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(TEXT_WIDTH))
                            .line_height(px(LINE))
                            .line_clamp(TITLE_MAX_LINES)
                            .text_ellipsis()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_TITLE,
                                )
                            })
                            .child(data.title.clone()),
                    )
                }),
        );
        if description_lines > 0 {
            clip = clip.child(
                div()
                    .absolute()
                    .left(px(text_x))
                    .top(px(text_y + title_h + 4.0 + f.description_dy))
                    .w(px(TEXT_WIDTH))
                    .line_height(px(LINE))
                    .line_clamp(data.description_max_lines())
                    .text_ellipsis()
                    .opacity(f.description_opacity)
                    .text_color(hex(theme::BODY))
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_DESCRIPTION,
                        )
                    })
                    .child(data.description.clone()),
            );
        }
    }
    // __additional-overlay (at the padding box origin): the dark square,
    // the trophy, the ellipses (display: none on a screenshot toast)
    let overlay = data.variant.is_none();
    if overlay && f.dark_opacity > 0.0 {
        clip = clip.child(
            div()
                .absolute()
                .left(px(8.0))
                .top(px(8.0))
                .size(px(64.0))
                .bg(black(1.0))
                // __dark-overlay (its fade stays the native one)
                .map(|d| {
                    crate::custom_theme::apply::base(
                        d,
                        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_DARK_OVERLAY,
                    )
                })
                .opacity(f.dark_opacity),
        );
    }
    if overlay && f.trophy_opacity > 0.0 {
        let trophy_el = match tint.and_then(|t| trophy(t, scale)) {
            Some(image) => img(image).size(px(36.0)).into_any_element(),
            None => svg()
                .path(icon("notification-trophy"))
                .size(px(36.0))
                .text_color(white(1.0))
                .into_any_element(),
        };
        clip = clip.child(
            div()
                .absolute()
                .left(px(22.0))
                .top(px(22.0))
                // __trophy-overlay
                .map(|d| {
                    crate::custom_theme::apply::base(
                        d,
                        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_TROPHY_OVERLAY,
                    )
                })
                .opacity(f.trophy_opacity)
                .child(trophy_el),
        );
    }
    if overlay && f.ellipses_opacity > 0.0 {
        clip = clip.child(
            img(SharedString::from("icons/notification-ellipses.png"))
                .absolute()
                .left(px(8.0))
                .top(px(8.0))
                .size(px(64.0))
                // __ellipses-overlay
                .map(|i| {
                    crate::custom_theme::apply::base(
                        i,
                        crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_ELLIPSES_OVERLAY,
                    )
                })
                .transform(gpui::ElementTransform::scale(f.ellipses_scale))
                .opacity(f.ellipses_opacity),
        );
    }
    let outer = div()
        .absolute()
        .left(px(x0))
        .top(px(y0))
        .w(px(w))
        .h(px(h))
        .when(s != 1.0, |d| d.transform(gpui::ElementTransform::scale(s)))
        .opacity(f.outer_opacity)
        // the card fades as one picture (the body under the text and icon)
        .opacity_group()
        .border_1()
        .border_color(white(0.1))
        // box-shadow: 0px 2px 16px 0px rgba(0, 0, 0, 0.25)
        .shadow(vec![BoxShadow {
            color: black(0.25).into(),
            offset: point(px(0.), px(2.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.),
            inset: false,
        }])
        // div.achievement-notification__outer-container (its border, radius
        // and shadow; the container's background is inside the clip)
        .map(|d| {
            crate::custom_theme::apply::base(
                d,
                crate::custom_theme::slot::ACHIEVEMENT_NOTIFICATION_OUTER,
            )
        })
        .child(clip);
    // __chip: +points, right 8px; top -12px under the top margin, or
    // bottom 70px over the bottom one
    let chip = data
        .points
        .clone()
        .filter(|_| f.chip_opacity > 0.0)
        .map(|points| {
            let chip_w = 8.0 + 16.0 + 4.0 + chip_text_width(&points, window) + 8.0;
            let chip_x = (if right {
                WIDTH - 8.0 - MARGIN_X
            } else {
                WIDTH - 8.0
            }) - chip_w;
            let chip_y = (if bottom {
                HEIGHT - 70.0 - MARGIN_BOTTOM - 24.0
            } else {
                MARGIN_TOP - 12.0
            }) + f.chip_dy;
            use crate::custom_theme::{apply, slot};
            // div.achievement-notification__chip (the variant's)
            let chip_slot = match tint {
                Some(Tint::Gold) => slot::ACHIEVEMENT_NOTIFICATION_RARE_CHIP,
                Some(Tint::Teal) => slot::ACHIEVEMENT_NOTIFICATION_PLATINUM_CHIP,
                None => slot::ACHIEVEMENT_NOTIFICATION_CHIP,
            };
            let themed_fill = apply::has_background(chip_slot);
            let label_ink = apply::text_color(slot::ACHIEVEMENT_NOTIFICATION_CHIP_LABEL)
                .or_else(|| apply::text_color(chip_slot));
            let ink = label_ink.unwrap_or(if tint.is_some() {
                white(1.0)
            } else {
                hex(theme::BACKGROUND)
            });
            let icon_ink =
                apply::icon_color(slot::ACHIEVEMENT_NOTIFICATION_CHIP_ICON).unwrap_or(ink);
            div()
                .absolute()
                .left(px(chip_x))
                .top(px(chip_y))
                .w(px(chip_w))
                .h(px(24.))
                .opacity(f.chip_opacity)
                .opacity_group()
                .rounded_full()
                .overflow_hidden()
                .map(|d| apply::surface(d, chip_slot, 12.))
                .map(|d| match tint.filter(|_| !themed_fill) {
                    Some(t) => d.child(
                        img(chip_fill(t, chip_w, scale))
                            .absolute()
                            .left_0()
                            .top_0()
                            .size_full()
                            .rounded_full(),
                    ),
                    None if themed_fill => d,
                    None => d.bg(hex(theme::MUTED)),
                })
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(
                            svg()
                                .path(icon("hydra-notification"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(icon_ink),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(ink)
                                .whitespace_nowrap()
                                .map(|d| apply::text(d, slot::ACHIEVEMENT_NOTIFICATION_CHIP_LABEL))
                                .child(points),
                        ),
                )
        });
    div()
        .relative()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .flex_none()
        .map(theme::root_font)
        .text_size(px(theme::BODY_SIZE))
        // div.achievement-notification (--rare / --platinum): its text and
        // the theme's entrance animation
        .map(|d| crate::custom_theme::apply::text(d, root_slot))
        .child(outer)
        .children(chip)
        .map(|d| crate::custom_theme::apply::animate(d, root_slot, "theme-anim-notification"))
}
