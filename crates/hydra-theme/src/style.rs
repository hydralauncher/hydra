//! A slot's computed theme style as typed values: what the native UI can
//! draw of it. Every field is `None` when the theme leaves it alone, so the
//! native default stays.

use crate::cascade::Computed;
use crate::values::{self, Background, BackgroundLonghands, Color, Length, Shadow};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    Uppercase,
    Lowercase,
    Capitalize,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// `line-height`: a multiple of the font size, or pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Relative(f32),
    Px(f32),
}

/// `text-decoration-line`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoration {
    None,
    Underline,
    LineThrough,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxStyle {
    /// Any background longhand set: the whole background as the theme has
    /// it (a shorthand resets the image when only a color is given).
    pub background: Option<Background>,
    /// `color` set on the element itself.
    pub color: Option<Color>,
    /// `color` as inherited (the element's own, else an ancestor's).
    pub inherited_color: Option<Color>,
    /// Per side (top, right, bottom, left).
    pub border_width: [Option<f32>; 4],
    pub border_color: [Option<Color>; 4],
    /// Corners (top-left, top-right, bottom-right, bottom-left).
    pub radius: [Option<Length>; 4],
    pub shadows: Option<Vec<Shadow>>,
    pub opacity: Option<f32>,
    /// `font-family` set on the element itself.
    pub font_family: Option<Vec<String>>,
    pub inherited_font_family: Option<Vec<String>>,
    pub font_weight: Option<f32>,
    pub font_size: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_transform: Option<TextTransform>,
    pub text_shadows: Option<Vec<Shadow>>,
    pub line_height: Option<LineHeight>,
    pub text_align: Option<TextAlign>,
    /// `font-style: italic | oblique` (Some(false): normal).
    pub italic: Option<bool>,
    pub decoration: Option<Decoration>,
    /// `white-space: nowrap | pre` (Some(false): normal / wrapping).
    pub nowrap: Option<bool>,
    /// `text-overflow: ellipsis` (Some(false): clip).
    pub ellipsis: Option<bool>,
    /// The box (applied only where a slot allows it: they move the native
    /// layout). Sides are top, right, bottom, left; a margin of None in a
    /// set side is `auto`.
    pub padding: [Option<Length>; 4],
    pub margin: [Option<Option<Length>>; 4],
    /// (row, column)
    pub gap: (Option<Length>, Option<Length>),
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub min_width: Option<Length>,
    pub min_height: Option<Length>,
    pub max_width: Option<Length>,
    pub max_height: Option<Length>,
    /// `transform` (Some(empty): `none`).
    pub transform: Option<Vec<values::TransformOp>>,
    /// `animation` against the theme's `@keyframes` (set by
    /// [`crate::ThemeStyles::compute`]).
    pub animation: Option<crate::animation::Animation>,
    /// `outline`: (width, color; None is `currentColor`). Some((0, _)) for
    /// `outline: none`, which takes a native focus ring away.
    pub outline: Option<(f32, Option<Color>)>,
    /// `-webkit-line-clamp` / `line-clamp` (with `display: -webkit-box`):
    /// at most this many lines, the last one ellipsized.
    pub line_clamp: Option<usize>,
    /// `filter: blur(<px>)` (GPUI draws no other filter).
    pub filter_blur: Option<f32>,
    /// `cursor`: the last keyword of the list (`url(…)` images skipped).
    pub cursor: Option<String>,
    /// `transition` entries (None when unset).
    pub transitions: Option<Vec<values::Transition>>,
    /// `position: absolute | fixed` (a decoration's box).
    pub positioned: bool,
    /// `top`, `right`, `bottom`, `left`.
    pub inset: [Option<Length>; 4],
    pub z_index: Option<i32>,
    pub backdrop_blur: Option<f32>,
    /// `display: none` or `visibility: hidden`.
    pub hidden: bool,
    /// `display: none` (out of the layout; `visibility: hidden` keeps the space).
    pub display_none: bool,
    /// `content` on `::before`/`::after` (a string).
    pub content: Option<String>,
    /// `fill` (icons).
    pub fill: Option<Color>,
    /// `animation: none` (`animation-name: none`): a native animation (a
    /// skeleton's shimmer) rests too.
    pub animation_none: bool,
    /// `overflow` (`-x`, `-y`): `Some(true)` clips (`hidden`, `clip`),
    /// `Some(false)` shows (`visible`); `auto` / `scroll` stay native (Hydra
    /// draws its own scroll areas).
    pub overflow_clip: [Option<bool>; 2],
    /// `align-items`, `justify-content`, `align-self` keywords (lowercase,
    /// `!important` dropped), for the UI to map onto its flex styles.
    pub align_items: Option<String>,
    pub justify_content: Option<String>,
    pub align_self: Option<String>,
    /// `flex-direction` (or the direction in `flex-flow`) keyword.
    pub flex_direction: Option<String>,
    /// `aspect-ratio` as width / height (`16 / 9`, `1.5`; `auto` is none).
    pub aspect_ratio: Option<f32>,
    /// `grid-template-columns` as Hydra's grids take it.
    pub grid_columns: Option<GridColumns>,
    /// A grid whose `grid-template-rows` has a flexible (`fr`) track: its
    /// rows share the box's height (a page laid out to fill the window).
    pub grid_fill_rows: bool,
    /// A grid with `grid-auto-flow: column`: its items go on one row.
    pub grid_flow_column: bool,
    /// The image in `mask-image` / `mask` (or `-webkit-`): an icon drawn
    /// in the background's color.
    pub mask_image: Option<String>,
    /// `order` (a flex item placed before or after its siblings).
    pub order: Option<i32>,
    /// `background-clip: text` (or `-webkit-`): the background paints the
    /// glyphs (gradient text).
    pub clip_text: bool,
}

/// The most columns a theme's grid gets (a page builds one element per
/// column: `repeat(4294967295, 1fr)` must not).
pub const MAX_GRID_COLUMNS: usize = 12;

/// A grid's columns: a count (`repeat(3, 1fr)`, `1fr 1fr`) or as many as
/// fit at a minimum width (`repeat(auto-fill, minmax(260px, 1fr))`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridColumns {
    Count(u32),
    MinWidth(f32),
}

impl GridColumns {
    /// The column count in `width` with `gap` between columns (at least 1).
    pub fn count(self, width: f32, gap: f32) -> usize {
        let n = match self {
            GridColumns::Count(n) => n as usize,
            GridColumns::MinWidth(min) if min + gap > 0.0 && width.is_finite() => {
                ((width + gap) / (min + gap)).floor() as usize
            }
            GridColumns::MinWidth(_) => 1,
        };
        n.clamp(1, MAX_GRID_COLUMNS)
    }
}

fn grid_columns(v: &str) -> Option<GridColumns> {
    let v = v.replace("!important", "").trim().to_ascii_lowercase();
    let px = |t: &str| t.trim().strip_suffix("px")?.trim().parse::<f32>().ok();
    if let Some(inner) = v.strip_prefix("repeat(").and_then(|r| r.strip_suffix(')')) {
        let (count, track) = inner.split_once(',')?;
        let count = count.trim();
        if let Ok(n) = count.parse::<u32>() {
            return Some(GridColumns::Count(n));
        }
        if count == "auto-fill" || count == "auto-fit" {
            let track = track.trim();
            let min = match track.strip_prefix("minmax(") {
                Some(args) => args.split(',').next()?,
                None => track,
            };
            return px(min).filter(|m| *m > 0.0).map(GridColumns::MinWidth);
        }
        return None;
    }
    // `1fr 1fr 1fr`, `minmax(0, 1fr) minmax(240px, 380px)`: the top-level
    // tracks
    let mut depth = 0;
    let mut n = 0;
    let mut in_track = false;
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c.is_whitespace() && depth == 0 => {
                in_track = false;
                continue;
            }
            _ => {}
        }
        if !in_track {
            in_track = true;
            n += 1;
        }
    }
    (n > 0 && depth == 0).then_some(GridColumns::Count(n))
}

impl BoxStyle {
    pub fn from_computed(c: &Computed) -> BoxStyle {
        let inherited_color = c
            .inherited
            .get("color")
            .and_then(|v| values::parse_color(v));
        let current = |v: &str| -> Option<Color> {
            if v.trim().eq_ignore_ascii_case("currentcolor") {
                inherited_color
            } else {
                values::parse_color(v)
            }
        };
        let font_size = c
            .get("font-size")
            .and_then(|v| values::parse_length_px(v, 14.0));
        let em = font_size.unwrap_or(14.0);

        let bg = BackgroundLonghands {
            color: c.get("background-color"),
            image: c.get("background-image"),
            size: c.get("background-size"),
            position: c.get("background-position"),
            repeat: c.get("background-repeat"),
            attachment: c.get("background-attachment"),
        };
        let background =
            (bg.color.is_some() || bg.image.is_some()).then(|| values::parse_background(&bg));

        let mut border_width = [None; 4];
        let mut border_color = [None; 4];
        for (i, side) in values::SIDES.iter().enumerate() {
            let style = c.get(&format!("border-{side}-style"));
            let none = style.is_some_and(|s| {
                let s = s.trim().to_ascii_lowercase();
                s == "none" || s == "hidden"
            });
            border_width[i] = if none {
                Some(0.0)
            } else {
                c.get(&format!("border-{side}-width"))
                    .and_then(values::parse_border_width)
            };
            border_color[i] = c.get(&format!("border-{side}-color")).and_then(current);
        }
        let mut radius = [None; 4];
        for (i, corner) in values::CORNERS.iter().enumerate() {
            radius[i] = c
                .get(&format!("border-{corner}-radius"))
                .and_then(|v| values::parse_radius(v, em));
        }
        let shadows = c
            .get("box-shadow")
            .and_then(values::parse_shadows)
            .map(|list| {
                list.into_iter()
                    .map(|mut s| {
                        s.color = s.color.or(inherited_color);
                        s
                    })
                    .collect()
            });
        let text_shadows = c.get("text-shadow").and_then(values::parse_shadows);
        let display_none = c
            .get("display")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("none"));
        let is_grid = keyword(c.get("display")).is_some_and(|v| v == "grid" || v == "inline-grid");
        let invisible = c.get("visibility").is_some_and(|v| {
            let v = v.trim().to_ascii_lowercase();
            v == "hidden" || v == "collapse"
        });
        let text_transform =
            c.get("text-transform")
                .and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
                    "uppercase" => Some(TextTransform::Uppercase),
                    "lowercase" => Some(TextTransform::Lowercase),
                    "capitalize" => Some(TextTransform::Capitalize),
                    "none" => Some(TextTransform::None),
                    _ => None,
                });
        let line_height = c.get("line-height").and_then(|v| {
            let v = v.trim();
            if v.eq_ignore_ascii_case("normal") {
                return None;
            }
            match values::parse_number(v) {
                Some(n) => Some(LineHeight::Relative(n)),
                None => match values::parse_length(v, em)? {
                    Length::Px(px) => Some(LineHeight::Px(px)),
                    Length::Percent(p) => Some(LineHeight::Relative(p / 100.0)),
                },
            }
        });
        let text_align =
            c.get("text-align")
                .and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
                    "left" | "start" | "justify" => Some(TextAlign::Left),
                    "center" => Some(TextAlign::Center),
                    "right" | "end" => Some(TextAlign::Right),
                    _ => None,
                });
        let italic = c.get("font-style").map(|v| {
            let v = v.trim().to_ascii_lowercase();
            v.starts_with("italic") || v.starts_with("oblique")
        });
        let decoration = c
            .get("text-decoration-line")
            .or_else(|| c.get("text-decoration"))
            .and_then(|v| {
                let v = v.to_ascii_lowercase();
                if v.contains("underline") {
                    Some(Decoration::Underline)
                } else if v.contains("line-through") {
                    Some(Decoration::LineThrough)
                } else if v.split_whitespace().any(|w| w == "none") {
                    Some(Decoration::None)
                } else {
                    None
                }
            });
        let nowrap =
            c.get("white-space")
                .and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
                    "nowrap" | "pre" => Some(true),
                    "normal" | "pre-wrap" | "pre-line" | "break-spaces" => Some(false),
                    _ => None,
                });
        let ellipsis = c
            .get("text-overflow")
            .map(|v| v.trim().eq_ignore_ascii_case("ellipsis"));
        let len = |name: &str| -> Option<Length> {
            let v = c.get(name)?;
            if matches!(
                v.trim(),
                "auto" | "none" | "fit-content" | "max-content" | "min-content"
            ) {
                return None;
            }
            values::parse_length(v, em)
        };
        let padding = values::SIDES.map(|side| len(&format!("padding-{side}")));
        let margin = values::SIDES.map(|side| {
            let v = c.get(&format!("margin-{side}"))?;
            if v.trim().eq_ignore_ascii_case("auto") {
                Some(None)
            } else {
                values::parse_length(v, em).map(Some)
            }
        });
        let content = c.get("content").and_then(|v| {
            let v = v.trim();
            (v.starts_with('"') || v.starts_with('\'')).then(|| values::unquote(v))
        });
        BoxStyle {
            background,
            color: c.get("color").and_then(current),
            inherited_color,
            border_width,
            border_color,
            radius,
            shadows,
            opacity: c.get("opacity").and_then(values::parse_alpha),
            font_family: c.get("font-family").map(values::parse_font_family),
            inherited_font_family: c
                .inherited
                .get("font-family")
                .map(|v| values::parse_font_family(v)),
            font_weight: c.get("font-weight").and_then(values::parse_font_weight),
            font_size,
            letter_spacing: c
                .get("letter-spacing")
                .and_then(|v| values::parse_length_px(v, em)),
            text_transform,
            text_shadows,
            line_height,
            text_align,
            italic,
            decoration,
            nowrap,
            ellipsis,
            padding,
            margin,
            gap: (len("row-gap"), len("column-gap")),
            width: len("width"),
            height: len("height"),
            min_width: len("min-width"),
            min_height: len("min-height"),
            max_width: len("max-width"),
            max_height: len("max-height"),
            transform: c.get("transform").and_then(values::parse_transform),
            animation: None,
            outline: {
                let width = c.get("outline-width");
                let style = c.get("outline-style");
                let color = c.get("outline-color");
                (width.is_some() || style.is_some()).then(|| {
                    let style = style.unwrap_or("none").trim().to_ascii_lowercase();
                    let w = if style == "none" || style == "hidden" {
                        0.0
                    } else {
                        width.and_then(values::parse_border_width).unwrap_or(3.0)
                    };
                    (w, color.and_then(values::parse_color))
                })
            },
            filter_blur: c.get("filter").and_then(values::parse_blur),
            line_clamp: c
                .get("-webkit-line-clamp")
                .or_else(|| c.get("line-clamp"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .filter(|n| *n > 0),
            cursor: c.get("cursor").and_then(|v| {
                crate::css::split_top_level(v, ',')
                    .iter()
                    .map(|p| p.trim().to_ascii_lowercase())
                    .rfind(|p| !p.is_empty() && !p.contains('('))
            }),
            transitions: values::parse_transitions(
                c.get("transition-property"),
                c.get("transition-duration"),
                c.get("transition-timing-function"),
                c.get("transition-delay"),
            ),
            positioned: c.get("position").is_some_and(|p| {
                let p = p.trim().to_ascii_lowercase();
                p == "absolute" || p == "fixed"
            }),
            inset: values::SIDES.map(|side| {
                let v = c.get(side)?;
                (!v.trim().eq_ignore_ascii_case("auto"))
                    .then(|| values::parse_length(v, em))
                    .flatten()
            }),
            z_index: c.get("z-index").and_then(|v| v.trim().parse::<i32>().ok()),
            backdrop_blur: c
                .get("backdrop-filter")
                .or_else(|| c.get("-webkit-backdrop-filter"))
                .and_then(values::parse_blur),
            hidden: display_none || invisible,
            display_none,
            content,
            fill: c.get("fill").and_then(current),
            animation_none: c
                .get("animation-name")
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("none")),
            align_items: keyword(c.get("align-items")),
            justify_content: keyword(c.get("justify-content")),
            align_self: keyword(c.get("align-self")),
            aspect_ratio: c.get("aspect-ratio").and_then(aspect_ratio),
            grid_columns: c.get("grid-template-columns").and_then(grid_columns),
            grid_fill_rows: is_grid
                && c.get("grid-template-rows").is_some_and(|v| {
                    v.split_whitespace().any(|t| {
                        t.ends_with("fr") && t.trim_end_matches("fr").parse::<f32>().is_ok()
                    })
                }),
            mask_image: ["mask-image", "-webkit-mask-image", "mask", "-webkit-mask"]
                .iter()
                .find_map(|p| first_url(c.get(p)?)),
            grid_flow_column: is_grid
                && keyword(c.get("grid-auto-flow")).is_some_and(|v| v.starts_with("column")),
            order: keyword(c.get("order")).and_then(|v| v.parse::<i32>().ok()),
            clip_text: ["background-clip", "-webkit-background-clip"]
                .iter()
                .any(|p| keyword(c.get(p)).is_some_and(|v| v == "text")),
            flex_direction: keyword(c.get("flex-direction")).or_else(|| {
                keyword(c.get("flex-flow"))?
                    .split_whitespace()
                    .find(|w| w.starts_with("row") || w.starts_with("column"))
                    .map(str::to_string)
            }),
            overflow_clip: ["overflow-x", "overflow-y"].map(|axis| {
                let v = c.get(axis).or_else(|| c.get("overflow"))?;
                // the two-value shorthand: `overflow: hidden visible`
                let mut words = v.split_whitespace();
                let first = words.next()?;
                let word = if axis == "overflow-y" {
                    words.next().unwrap_or(first)
                } else {
                    first
                };
                match word
                    .trim_end_matches("!important")
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "hidden" | "clip" => Some(true),
                    "visible" => Some(false),
                    _ => None,
                }
            }),
        }
    }

    pub fn has_border(&self) -> bool {
        self.border_width.iter().any(Option::is_some)
            || self.border_color.iter().any(Option::is_some)
    }

    /// The text color: the element's own, else inherited.
    /// The color gradient text (`background-clip: text`) is drawn in: its
    /// background's color, else the first stop of its first gradient (GPUI
    /// fills glyphs with one color).
    pub fn clip_text_color(&self) -> Option<Color> {
        if !self.clip_text {
            return None;
        }
        let bg = self.background.as_ref()?;
        bg.layers
            .iter()
            .find_map(|l| match &l.image {
                values::Image::Linear(g) => g.stops.first().map(|s| s.color),
                values::Image::Radial(g) => g.stops.first().map(|s| s.color),
                values::Image::Url(_) => None,
            })
            .or(bg.color)
    }

    pub fn text_color(&self) -> Option<Color> {
        self.color.or(self.inherited_color)
    }
}

/// A keyword value: trimmed, lowercase, without `!important`.
/// `aspect-ratio: 16 / 9` or `1.5` (an `auto` before or after the ratio is
/// dropped) as width / height.
fn aspect_ratio(v: &str) -> Option<f32> {
    let v = v.replace("!important", "").replace("auto", "");
    let mut parts = v.split('/').map(|p| p.trim().parse::<f32>().ok());
    let w = parts.next()??;
    let h = parts.next().unwrap_or(Some(1.0))?;
    (w > 0.0 && h > 0.0).then_some(w / h)
}

/// The first `url(...)` in a value, unquoted (quotes inside a quoted data
/// URL stay: `url("data:image/svg+xml;utf8,<svg width='43'...>")`).
fn first_url(v: &str) -> Option<String> {
    let start = v.find("url(")? + 4;
    let rest = v[start..].trim_start();
    let url = match rest.chars().next()? {
        q @ ('"' | '\'') => {
            let body = &rest[1..];
            let end = body.find(q)?;
            &body[..end]
        }
        _ => &rest[..rest.find(')')?],
    };
    let url = url.trim();
    (!url.is_empty()).then(|| url.to_string())
}

fn keyword(v: Option<&str>) -> Option<String> {
    let v = v?
        .trim()
        .trim_end_matches("!important")
        .trim()
        .to_ascii_lowercase();
    (!v.is_empty()).then_some(v)
}
