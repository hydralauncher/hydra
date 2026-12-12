//! The gamification pieces the Missions tab uses: pixel art (crisp cells,
//! `round(size / cells)` each), the pixel, done, progress, coin, boost and
//! flame icons, the reward chips and the XP bar.

pub mod art;
pub mod effects;
pub mod frame;
pub mod level_up;
pub mod slam;

use std::sync::OnceLock;

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, PathBuilder, PathStyle, Rgba,
    SharedString, StrokeOptions, Styled, canvas, div, fill, linear_color_stop, linear_gradient,
    point, px, size,
};
use hydra_core::gamification::{
    self as logic, BAYER_4X4, DIM_COLOR, PALETTE_CLOUD, PALETTE_COIN, PALETTE_FLAME, mix,
};
use lyon::tessellation::LineCap;

use crate::app;
use crate::theme::{self, hex, white};

const INK: u32 = 0xf0f1f7;
const SPINNER: u32 = 0x3a3b40;

/// Pixel art: each row a string, each character a cell colored by `colors`.
pub fn pixel_art(
    rows: &'static [&'static str],
    colors: Vec<(char, Rgba)>,
    size_px: f32,
) -> AnyElement {
    let cells = rows.len().max(1);
    let cell = (size_px / cells as f32).round().max(1.0);
    let side = cell * cells as f32;
    div()
        .size(px(side))
        .flex_none()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for (y, row) in rows.iter().enumerate() {
                        for (x, c) in row.chars().enumerate() {
                            let Some((_, color)) = colors.iter().find(|(k, _)| *k == c) else {
                                continue;
                            };
                            let origin = point(
                                bounds.origin.x + px(x as f32 * cell),
                                bounds.origin.y + px(y as f32 * cell),
                            );
                            window.paint_quad(fill(
                                gpui::Bounds::new(origin, size(px(cell), px(cell))),
                                *color,
                            ));
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// [`pixel_art`] scaled to exactly `side` (a scale transform on the canvas:
/// the cells needn't be whole pixels), in one color.
pub fn pixel_art_exact(rows: &'static [&'static str], color: Rgba, side: f32) -> AnyElement {
    let cells = rows.len().max(1);
    let cell = side / cells as f32;
    div()
        .size(px(side))
        .flex_none()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for (y, row) in rows.iter().enumerate() {
                        for (x, c) in row.chars().enumerate() {
                            if c != '#' {
                                continue;
                            }
                            let origin = point(
                                bounds.origin.x + px(x as f32 * cell),
                                bounds.origin.y + px(y as f32 * cell),
                            );
                            window.paint_quad(fill(
                                gpui::Bounds::new(origin, size(px(cell), px(cell))),
                                color,
                            ));
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Reduced motion: Windows' "Show animations in Windows" setting
/// (SPI_GETCLIENTAREAANIMATION), read again every 2s. Software rendering
/// reduces it too.
pub fn reduced_motion() -> bool {
    if crate::theme::software_rendering() {
        return true;
    }
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    thread_local! {
        static CACHED: Cell<Option<(bool, Instant)>> = const { Cell::new(None) };
    }
    if let Some((value, at)) = CACHED.with(Cell::get)
        && at.elapsed() < Duration::from_secs(2)
    {
        return value;
    }
    let value = read_reduced_motion();
    CACHED.with(|c| c.set(Some((value, Instant::now()))));
    value
}

#[cfg(windows)]
fn read_reduced_motion() -> bool {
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
fn read_reduced_motion() -> bool {
    false
}

fn ink(dim: bool) -> Rgba {
    hex(if dim { DIM_COLOR } else { INK })
}

pub fn pixel_icon(name: &str, size_px: f32, dim: bool) -> AnyElement {
    pixel_art(art::icon(name), vec![('#', ink(dim))], size_px)
}

/// A dotted disc with a hollow check.
fn done_rows() -> &'static [&'static str] {
    static ROWS: OnceLock<Vec<&'static str>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let check: Vec<(i32, i32)> = [
            (3, 8),
            (4, 9),
            (5, 10),
            (6, 11),
            (7, 10),
            (8, 9),
            (9, 8),
            (10, 7),
            (11, 6),
            (12, 5),
        ]
        .iter()
        .flat_map(|&(x, y)| [(x, y), (x, y - 1)])
        .collect();
        let center = 7.5f32;
        (0..16)
            .map(|y: i32| {
                let row: String = (0..16)
                    .map(|x: i32| {
                        let inside = (x as f32 - center).powi(2) + (y as f32 - center).powi(2)
                            <= 7.6f32.powi(2);
                        if !inside || check.contains(&(x, y)) {
                            return '.';
                        }
                        let shade = 1.0 - ((x + y - 12) as f32 / 18.0).max(0.0) * 0.7;
                        if (BAYER_4X4[(y % 4) as usize][(x % 4) as usize] as f32) < shade * 16.0 {
                            '#'
                        } else {
                            '.'
                        }
                    })
                    .collect();
                &*Box::leak(row.into_boxed_str())
            })
            .collect()
    })
}

pub fn done_icon(size_px: f32, dim: bool) -> AnyElement {
    pixel_art(done_rows(), vec![('#', ink(dim))], size_px)
}

/// The in-progress icon: eight rays, stroke size * 0.1, round caps.
pub fn progress_icon(size_px: f32) -> AnyElement {
    div()
        .size(px(size_px))
        .flex_none()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let center = size_px / 2.0;
                    let width = size_px * 0.1;
                    for index in 0..8 {
                        let angle = ((index * 45 - 90) as f32).to_radians();
                        let at = |r: f32| {
                            point(
                                bounds.origin.x + px(center + angle.cos() * size_px * r),
                                bounds.origin.y + px(center + angle.sin() * size_px * r),
                            )
                        };
                        let mut path =
                            PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(
                                StrokeOptions::default()
                                    .with_line_width(width)
                                    .with_line_cap(LineCap::Round),
                            ));
                        path.move_to(at(0.2));
                        path.line_to(at(0.42));
                        if let Ok(path) = path.build() {
                            window.paint_path(path, hex(SPINNER));
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// The coin / boost shading: `#` light, `+` the color, `:` dark.
pub(crate) fn shaded(color: u32) -> Vec<(char, Rgba)> {
    vec![
        ('#', hex(mix(color, 0xffffff, 0.45))),
        ('+', hex(color)),
        (':', hex(mix(color, 0x000000, 0.45))),
    ]
}

pub fn coin_icon(size_px: f32) -> AnyElement {
    pixel_art(art::COIN_ROWS, shaded(PALETTE_COIN), size_px)
}

pub fn boost_icon(size_px: f32) -> AnyElement {
    pixel_art(art::BOOST_ROWS, shaded(PALETTE_CLOUD), size_px)
}

/// The grid and colors of a streak stage: dim, ember, flame, then a flame
/// with a lit core (orange, blue, violet).
pub fn flame_stage_art(stage: usize) -> (&'static [&'static str], Vec<(char, Rgba)>) {
    match stage {
        0 => (art::FLAME_ROWS, vec![('#', hex(DIM_COLOR))]),
        1 => (art::FLAME_EMBER_ROWS, vec![('#', hex(0xd0d1d7))]),
        2 => (art::FLAME_ROWS, vec![('#', hex(PALETTE_FLAME))]),
        3 => (
            art::FLAME_CORE_ROWS,
            vec![('#', hex(PALETTE_FLAME)), ('o', hex(0xffcf4a))],
        ),
        4 => (
            art::FLAME_CORE_ROWS,
            vec![('#', hex(0x3d8bff)), ('o', hex(0xd6f1ff))],
        ),
        _ => (
            art::FLAME_CORE_ROWS,
            vec![('#', hex(0xa463ff)), ('o', hex(0xffd9f6))],
        ),
    }
}

pub fn flame_icon(days: i64, size_px: f32) -> AnyElement {
    let (rows, colors) = flame_stage_art(logic::streak_stage_index(days));
    pixel_art(rows, colors, size_px)
}

pub fn number(n: i64) -> String {
    app::i18n().format_number(n as f64)
}

/// The reward chips: +XP, +coins, and the Hydra Cloud boost when there is
/// one. `id`: the boost chip's element and tooltip owner.
pub fn reward_chips(id: SharedString, xp: i64, coins: i64, boost: Option<f64>) -> AnyElement {
    let chip = |bg: Rgba, color: Rgba| {
        div()
            .h(px(20.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .text_size(px(theme::TINY_SIZE))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(color)
    };
    let mut row = div().flex().items_center().gap(px(4.)).flex_none();
    if xp > 0 {
        row = row.child(
            chip(theme::with_alpha(hex(0xa463ff), 0.2), hex(0xcda9ff))
                .px(px(8.))
                .child(format!("+{} XP", number(xp))),
        );
    }
    if coins > 0 {
        row = row.child(
            chip(theme::with_alpha(hex(PALETTE_COIN), 0.16), hex(0x8dc8ff))
                .gap(px(4.))
                .pl(px(4.))
                .pr(px(8.))
                .child(coin_icon(16.))
                .child(format!("+{}", number(coins))),
        );
    }
    if let Some(percent) = boost.filter(|_| xp > 0 || coins > 0) {
        let label = app::tr_with(
            "user_profile.cloud_boost_chip",
            &[("percent", format!("{percent}").into())],
        );
        // the boost's name in a tooltip above the chip
        row = row.child(crate::components::tooltip::attach(
            chip(theme::with_alpha(hex(PALETTE_CLOUD), 0.18), hex(0x7fe3cf))
                .id(id.clone())
                .gap(px(4.))
                .pl(px(4.))
                .pr(px(8.))
                .child(boost_icon(16.))
                .child(format!("+{percent}%")),
            id,
            label,
            crate::components::tooltip::Place::Top,
        ));
    }
    row.into_any_element()
}

/// The XP bar: a 4px track with the ramp's gradient over the earned part.
pub fn xp_bar(xp: i64, xp_to_next_level: Option<i64>) -> AnyElement {
    xp_bar_trail(xp, xp_to_next_level, 0.0)
}

/// [`xp_bar`] with `trail` (0..1, the hover halo's intensity): a dotted trail
/// after the fill, in the gradient's last color.
pub fn xp_bar_trail(xp: i64, xp_to_next_level: Option<i64>, trail: f32) -> AnyElement {
    let fraction = match xp_to_next_level {
        None => 1.0,
        Some(total) if total > 0 => (xp as f32 / total as f32).clamp(0.0, 1.0),
        Some(_) => 1.0,
    };
    let (c0, c55, c1) = (
        hex(logic::ramp_color(0.0)),
        hex(logic::ramp_color(0.55)),
        hex(logic::ramp_color(1.0)),
    );
    div()
        .h(px(4.))
        .w_full()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    window.paint_quad(fill(bounds, white(logic::BAR_TRACK_ALPHA)));
                    let filled = f32::from(bounds.size.width) * fraction;
                    // the gradient's three stops, as two spans
                    let split = filled * 0.55;
                    let span = |from: f32, to: f32, a: Rgba, b: Rgba| {
                        (
                            gpui::Bounds::new(
                                point(bounds.origin.x + px(from), bounds.origin.y),
                                size(px(to - from), bounds.size.height),
                            ),
                            linear_gradient(
                                90.,
                                linear_color_stop(a, 0.),
                                linear_color_stop(b, 1.),
                            ),
                        )
                    };
                    for (rect, gradient) in
                        [span(0.0, split, c0, c55), span(split, filled, c55, c1)]
                    {
                        window.paint_quad(fill(rect, gradient));
                    }
                    let width = f32::from(bounds.size.width);
                    if trail > 0.0 && fraction < 1.0 {
                        const CELL: f32 = 2.0;
                        let reach = (width * 0.22).max(24.0) * trail;
                        let mut x = filled;
                        while x < width.min(filled + reach) {
                            let mut y = 0.0;
                            while y < 4.0 {
                                let threshold = BAYER_4X4[((y / CELL) as usize) % 4]
                                    [((x / CELL).floor() as usize) % 4]
                                    as f32;
                                if threshold < (1.0 - (x - filled) / reach) * 16.0 * 0.9 {
                                    window.paint_quad(fill(
                                        gpui::Bounds::new(
                                            point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                                            size(px(CELL), px(CELL)),
                                        ),
                                        c1,
                                    ));
                                }
                                y += CELL;
                            }
                            x += CELL;
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
