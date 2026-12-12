//! CSS values the native UI can draw: colors, lengths, backgrounds (colors,
//! images, gradients), borders, radii, shadows and font families, plus
//! `var()` substitution and the shorthands' longhands.
//!
//! Parsers return `None` for what they don't understand; the cascade then
//! leaves the native default in place, as a browser would for an invalid
//! value.

use crate::css::split_top_level;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0.0, 0.0, 0.0, 0.0);

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
        Color { r, g, b, a }
    }

    pub fn from_rgb_u32(rgb: u32, a: f32) -> Color {
        Color {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a,
        }
    }

    pub fn with_alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    /// Relative luminance (sRGB), for picking readable text.
    pub fn luminance(self) -> f32 {
        let lin = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }
}

/// Removes one level of quotes (`"Nunito"` → `Nunito`) and CSS escapes.
pub fn unquote(value: &str) -> String {
    let v = value.trim();
    let inner = if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        &v[1..v.len() - 1]
    } else {
        v
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        // CSS escapes: up to 6 hex digits (`\A` a line feed, `\201C` a
        // quote) and one optional whitespace after, or the next character
        // as itself (a backslash-newline continues the string)
        let mut hex = String::new();
        while hex.len() < 6 && chars.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
            hex.extend(chars.next());
        }
        if hex.is_empty() {
            match chars.next() {
                Some('\n') | None => {}
                Some(next) => out.push(next),
            }
            continue;
        }
        if chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
        out.push(match code {
            0 => '\u{FFFD}',
            code => char::from_u32(code).unwrap_or('\u{FFFD}'),
        });
    }
    out
}

/// Splits at whitespace outside parentheses and strings.
pub fn split_whitespace_top(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut current = String::new();
    for c in text.chars() {
        if let Some(q) = quote {
            current.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                current.push(c);
            }
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            c if c.is_whitespace() && depth <= 0 => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
            }
            // `center/cover`: the slash is its own word
            '/' if depth <= 0 => {
                if !current.is_empty() {
                    parts.push(std::mem::take(&mut current));
                }
                parts.push("/".into());
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// `name(args)` → (lowercase name, args).
pub fn function(value: &str) -> Option<(String, &str)> {
    let v = value.trim();
    let open = v.find('(')?;
    if !v.ends_with(')') {
        return None;
    }
    let name = v[..open].trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some((name.to_ascii_lowercase(), &v[open + 1..v.len() - 1]))
}

// ---- var() -------------------------------------------------------------------

/// Replaces every `var(--name, fallback)` with the custom property's value
/// (or the fallback). `None` when a variable has neither: the declaration is
/// then invalid at computed-value time and the property keeps its default.
pub fn substitute_vars(value: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    substitute_depth(value, lookup, 0)
}

fn substitute_depth(
    value: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
    depth: usize,
) -> Option<String> {
    if depth > 16 {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    let Some(start) = lower.find("var(") else {
        return Some(value.to_string());
    };
    // the matching parenthesis
    let bytes = value.as_bytes();
    let mut level = 0;
    let mut end = None;
    for (i, &b) in bytes.iter().enumerate().skip(start + 3) {
        match b {
            b'(' => level += 1,
            b')' => {
                level -= 1;
                if level == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let end = end?;
    let inner = &value[start + 4..end];
    let (name, fallback) = match inner.find(',') {
        Some(comma) => (inner[..comma].trim(), Some(inner[comma + 1..].trim())),
        None => (inner.trim(), None),
    };
    let replacement = match lookup(name) {
        Some(v) => substitute_depth(&v, lookup, depth + 1)?,
        None => substitute_depth(fallback?, lookup, depth + 1)?,
    };
    // the next independent var() is at the same nesting depth
    let rest = substitute_depth(&value[end + 1..], lookup, depth)?;
    Some(format!("{}{}{}", &value[..start], replacement, rest))
}

// ---- numbers and lengths -------------------------------------------------------

pub fn parse_number(value: &str) -> Option<f32> {
    value.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Px(f32),
    Percent(f32),
}

impl Length {
    /// Pixels against a reference size (a percentage's base).
    pub fn resolve(self, base: f32) -> f32 {
        match self {
            Length::Px(px) => px,
            Length::Percent(p) => base * p / 100.0,
        }
    }
}

pub fn parse_length(value: &str, font_size: f32) -> Option<Length> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(p) = v.strip_suffix('%') {
        return parse_number(p).map(Length::Percent);
    }
    parse_length_px(&v, font_size).map(Length::Px)
}

/// A length in pixels; `em` against `font_size`, `rem` against 16px (the
/// root font size themes are made for), `vw`/`vh` against the window size
/// themes are made for.
pub fn parse_length_px(value: &str, font_size: f32) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if let Some((name, args)) = function(&v) {
        return match name.as_str() {
            "calc" => eval_calc(args, font_size),
            "min" => split_top_level(args, ',')
                .iter()
                .filter_map(|a| parse_length_px(a, font_size))
                .reduce(f32::min),
            "max" => split_top_level(args, ',')
                .iter()
                .filter_map(|a| parse_length_px(a, font_size))
                .reduce(f32::max),
            "clamp" => {
                let parts: Vec<f32> = split_top_level(args, ',')
                    .iter()
                    .filter_map(|a| parse_length_px(a, font_size))
                    .collect();
                (parts.len() == 3).then(|| parts[1].clamp(parts[0], parts[2].max(parts[0])))
            }
            _ => None,
        };
    }
    let (viewport_w, viewport_h) = crate::css::viewport();
    let units: [(&str, f32); 9] = [
        ("px", 1.0),
        ("rem", 16.0),
        ("em", font_size),
        ("pt", 4.0 / 3.0),
        ("vw", viewport_w / 100.0),
        ("vh", viewport_h / 100.0),
        ("vmin", viewport_w.min(viewport_h) / 100.0),
        ("vmax", viewport_w.max(viewport_h) / 100.0),
        ("pc", 16.0),
    ];
    for (unit, factor) in units {
        if let Some(n) = v.strip_suffix(unit) {
            if unit.starts_with('v') {
                // the styles depend on the window's size: a resize recomputes
                crate::css::note_viewport_unit();
            }
            return parse_number(n).map(|n| n * factor);
        }
    }
    // unitless zero (and unitless numbers, which Chromium rejects; 0 is the common case)
    parse_number(&v).filter(|n| *n == 0.0)
}

/// `calc()` over lengths and numbers: + - * / with parentheses.
fn eval_calc(expr: &str, font_size: f32) -> Option<f32> {
    // `*` and `/` bind tighter: each term is a product of factors, the
    // terms are summed with their signs
    let tokens = split_whitespace_top(expr);
    let mut sum = 0.0;
    let mut sign = 1.0;
    let mut term: Option<f32> = None;
    let mut mul: Option<char> = None;
    for token in tokens {
        match token.as_str() {
            "+" | "-" => {
                sum += sign * term.take()?;
                sign = if token == "-" { -1.0 } else { 1.0 };
            }
            "*" | "/" => {
                term?;
                mul = token.chars().next();
            }
            t => {
                let value = if t.starts_with('(') && t.ends_with(')') {
                    eval_calc(&t[1..t.len() - 1], font_size)?
                } else {
                    parse_length_px(t, font_size).or_else(|| parse_number(t))?
                };
                term = Some(match (term, mul.take()) {
                    (Some(lhs), Some('*')) => lhs * value,
                    (Some(lhs), Some('/')) => lhs / value,
                    _ => value,
                });
            }
        }
    }
    sum += sign * term?;
    Some(sum).filter(|v| v.is_finite())
}

/// `opacity`: a number or a percentage.
pub fn parse_alpha(value: &str) -> Option<f32> {
    let v = value.trim();
    let a = match v.strip_suffix('%') {
        Some(p) => parse_number(p)? / 100.0,
        None => parse_number(v)?,
    };
    Some(a.clamp(0.0, 1.0))
}

// ---- colors ----------------------------------------------------------------------

pub fn parse_color(value: &str) -> Option<Color> {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some((name, args)) = function(v) {
        return match name.as_str() {
            "rgb" | "rgba" | "hsl" | "hsla" if crate::color_spaces::is_relative(args) => {
                crate::color_spaces::parse(&name, args)
            }
            "rgb" | "rgba" => parse_rgb(args),
            "hsl" | "hsla" => parse_hsl(args),
            "hwb" | "lab" | "lch" | "oklab" | "oklch" => crate::color_spaces::parse(&name, args),
            "color-mix" => parse_color_mix(args),
            _ => None,
        };
    }
    let lower = v.to_ascii_lowercase();
    if lower == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    NAMED_COLORS
        .binary_search_by(|(name, _)| name.cmp(&lower.as_str()))
        .ok()
        .map(|i| Color::from_rgb_u32(NAMED_COLORS[i].1, 1.0))
}

fn parse_hex(hex: &str) -> Option<Color> {
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u32::from_str_radix(&hex[i..i + 1], 16).ok();
    let pair = |i: usize| u32::from_str_radix(&hex[i..i + 2], 16).ok();
    let (r, g, b, a) = match hex.len() {
        3 => (digit(0)? * 17, digit(1)? * 17, digit(2)? * 17, 255),
        4 => (
            digit(0)? * 17,
            digit(1)? * 17,
            digit(2)? * 17,
            digit(3)? * 17,
        ),
        6 => (pair(0)?, pair(2)?, pair(4)?, 255),
        8 => (pair(0)?, pair(2)?, pair(4)?, pair(6)?),
        _ => return None,
    };
    Some(Color::rgba(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        a as f32 / 255.0,
    ))
}

/// The components of `rgb()`/`hsl()`, legacy (commas) or modern (spaces and
/// a slash before the alpha).
fn color_components(args: &str) -> Option<(Vec<String>, Option<String>)> {
    let args = args.trim();
    if split_top_level(args, ',').len() > 1 {
        let mut parts = split_top_level(args, ',');
        let alpha = (parts.len() == 4).then(|| parts.pop()).flatten();
        return (parts.len() == 3).then_some((parts, alpha));
    }
    let words = split_whitespace_top(args);
    let mut parts = Vec::new();
    let mut alpha = None;
    let mut after_slash = false;
    for w in words {
        if w == "/" {
            after_slash = true;
        } else if after_slash {
            alpha = Some(w);
        } else {
            parts.push(w);
        }
    }
    (parts.len() == 3).then_some((parts, alpha))
}

fn parse_rgb(args: &str) -> Option<Color> {
    let (parts, alpha) = color_components(args)?;
    let channel = |s: &str| -> Option<f32> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("none") {
            return Some(0.0);
        }
        let v = match s.strip_suffix('%') {
            Some(p) => parse_number(p)? / 100.0,
            None => parse_number(s)? / 255.0,
        };
        Some(v.clamp(0.0, 1.0))
    };
    let a = match alpha {
        Some(a) => parse_alpha(&a)?,
        None => 1.0,
    };
    Some(Color::rgba(
        channel(&parts[0])?,
        channel(&parts[1])?,
        channel(&parts[2])?,
        a,
    ))
}

fn parse_hsl(args: &str) -> Option<Color> {
    let (parts, alpha) = color_components(args)?;
    let hue = {
        let h = parts[0].trim().to_ascii_lowercase();
        if let Some(d) = h.strip_suffix("deg") {
            parse_number(d)?
        } else if let Some(t) = h.strip_suffix("turn") {
            parse_number(t)? * 360.0
        } else if let Some(r) = h.strip_suffix("rad") {
            parse_number(r)?.to_degrees()
        } else {
            parse_number(&h)?
        }
    };
    let pct = |s: &str| -> Option<f32> {
        let s = s.trim();
        let n = parse_number(s.strip_suffix('%').unwrap_or(s))?;
        Some((n / 100.0).clamp(0.0, 1.0))
    };
    let (s, l) = (pct(&parts[1])?, pct(&parts[2])?);
    let a = match alpha {
        Some(a) => parse_alpha(&a)?,
        None => 1.0,
    };
    let h = hue.rem_euclid(360.0) / 360.0;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    Some(Color::rgba(
        channel(h + 1.0 / 3.0),
        channel(h),
        channel(h - 1.0 / 3.0),
        a,
    ))
}

/// `color-mix(in srgb, a 40%, b)`: premultiplied sRGB interpolation.
fn parse_color_mix(args: &str) -> Option<Color> {
    let parts = split_top_level(args, ',');
    if parts.len() != 3 {
        return None;
    }
    // `in <space> [hue method]`
    let space = parts[0]
        .split_whitespace()
        .nth(1)
        .unwrap_or("srgb")
        .to_ascii_lowercase();
    let color_and_pct = |s: &str| -> Option<(Color, Option<f32>)> {
        let words = split_whitespace_top(s);
        let mut color = None;
        let mut pct = None;
        for w in words {
            if let Some(p) = w.strip_suffix('%') {
                pct = Some(parse_number(p)? / 100.0);
            } else {
                color = Some(parse_color(&w)?);
            }
        }
        Some((color?, pct))
    };
    let (a, pa) = color_and_pct(&parts[1])?;
    let (b, pb) = color_and_pct(&parts[2])?;
    let wa = match (pa, pb) {
        (Some(pa), Some(pb)) if pa + pb > 0.0 => pa / (pa + pb),
        (Some(pa), _) => pa,
        (None, Some(pb)) => 1.0 - pb,
        (None, None) => 0.5,
    };
    Some(crate::color_spaces::mix_in(
        &space,
        a,
        b,
        wa.clamp(0.0, 1.0),
    ))
}

// ---- backgrounds ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Image {
    Url(String),
    Linear(LinearGradient),
    Radial(RadialGradient),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorStop {
    pub color: Color,
    /// 0..1 along the gradient line, filled in for stops without one.
    pub position: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    /// CSS angle: 0deg points up, 90deg right.
    pub angle_deg: f32,
    pub stops: Vec<ColorStop>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadialGradient {
    pub circle: bool,
    /// Center as fractions of the box.
    pub center: (f32, f32),
    pub stops: Vec<ColorStop>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Auto,
    Cover,
    Contain,
    Explicit(Option<Length>, Option<Length>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub image: Image,
    pub size: Size,
    /// Fractions of (box - image) like CSS percentages, or pixel offsets.
    pub position: (Length, Length),
    pub repeat: bool,
    /// `background-attachment: fixed`: positioned against the window.
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Background {
    pub color: Option<Color>,
    /// Topmost first, as CSS lists them.
    pub layers: Vec<Layer>,
}

impl Background {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty() && self.color.is_none_or(|c| c.a <= 0.0)
    }

    /// One color standing in for the whole background (the average of a
    /// gradient), where only a color can be drawn.
    pub fn flat_color(&self) -> Option<Color> {
        for layer in &self.layers {
            let stops = match &layer.image {
                Image::Linear(g) => &g.stops,
                Image::Radial(g) => &g.stops,
                Image::Url(_) => continue,
            };
            if stops.is_empty() {
                continue;
            }
            let n = stops.len() as f32;
            let sum = stops.iter().fold([0.0f32; 4], |acc, s| {
                [
                    acc[0] + s.color.r,
                    acc[1] + s.color.g,
                    acc[2] + s.color.b,
                    acc[3] + s.color.a,
                ]
            });
            return Some(Color::rgba(sum[0] / n, sum[1] / n, sum[2] / n, sum[3] / n));
        }
        self.color
    }
}

/// The background longhands' values (after `var()` substitution).
#[derive(Clone, Debug, Default)]
pub struct BackgroundLonghands<'a> {
    pub color: Option<&'a str>,
    pub image: Option<&'a str>,
    pub size: Option<&'a str>,
    pub position: Option<&'a str>,
    pub repeat: Option<&'a str>,
    pub attachment: Option<&'a str>,
}

pub fn parse_background(longhands: &BackgroundLonghands) -> Background {
    let color = longhands.color.and_then(parse_color);
    let images: Vec<Option<Image>> = longhands
        .image
        .map(|v| {
            split_top_level(v, ',')
                .iter()
                .map(|i| parse_image(i))
                .collect()
        })
        .unwrap_or_default();
    let list =
        |v: Option<&str>| -> Vec<String> { v.map(|v| split_top_level(v, ',')).unwrap_or_default() };
    let sizes = list(longhands.size);
    let positions = list(longhands.position);
    let repeats = list(longhands.repeat);
    let attachments = list(longhands.attachment);
    // a shorter list repeats (CSS backgrounds 3, "layering")
    let pick = |v: &Vec<String>, i: usize| -> Option<String> {
        (!v.is_empty()).then(|| v[i % v.len()].clone())
    };
    let mut layers = Vec::new();
    for (i, image) in images.into_iter().enumerate() {
        let Some(image) = image else { continue };
        let size = pick(&sizes, i)
            .map(|s| parse_size(&s))
            .unwrap_or(Size::Auto);
        let position = pick(&positions, i)
            .and_then(|p| parse_position(&p))
            .unwrap_or((Length::Percent(0.0), Length::Percent(0.0)));
        let repeat = pick(&repeats, i).is_none_or(|r| {
            let r = r.to_ascii_lowercase();
            !(r.contains("no-repeat"))
        });
        let fixed = pick(&attachments, i).is_some_and(|a| a.trim().eq_ignore_ascii_case("fixed"));
        layers.push(Layer {
            image,
            size,
            position,
            repeat,
            fixed,
        });
    }
    Background { color, layers }
}

pub fn parse_image(value: &str) -> Option<Image> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return None;
    }
    let (name, args) = function(v)?;
    match name.as_str() {
        "url" => {
            let url = unquote(args);
            (!url.is_empty()).then_some(Image::Url(url))
        }
        "linear-gradient" | "repeating-linear-gradient" | "-webkit-linear-gradient" => {
            parse_linear(args, name == "-webkit-linear-gradient").map(Image::Linear)
        }
        "radial-gradient" | "repeating-radial-gradient" | "-webkit-radial-gradient" => {
            parse_radial(args).map(Image::Radial)
        }
        // a conic gradient's colors, drawn around the box's center
        "conic-gradient" | "repeating-conic-gradient" => parse_radial(args).map(Image::Radial),
        "image-set" | "-webkit-image-set" => split_top_level(args, ',')
            .first()
            .and_then(|first| split_whitespace_top(first).into_iter().next())
            .and_then(|first| {
                if first.starts_with('"') || first.starts_with('\'') {
                    Some(Image::Url(unquote(&first)))
                } else {
                    parse_image(&first)
                }
            }),
        _ => None,
    }
}

fn parse_angle(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(d) = v.strip_suffix("deg") {
        return parse_number(d);
    }
    if let Some(t) = v.strip_suffix("turn") {
        return parse_number(t).map(|t| t * 360.0);
    }
    if let Some(g) = v.strip_suffix("grad") {
        return parse_number(g).map(|g| g * 0.9);
    }
    if let Some(r) = v.strip_suffix("rad") {
        return parse_number(r).map(f32::to_degrees);
    }
    (v == "0").then_some(0.0)
}

fn side_angle(words: &[&str]) -> Option<f32> {
    let has = |w: &str| words.contains(&w);
    let angle = match (has("top"), has("bottom"), has("left"), has("right")) {
        (true, false, false, false) => 0.0,
        (false, false, false, true) => 90.0,
        (false, true, false, false) => 180.0,
        (false, false, true, false) => 270.0,
        (true, false, false, true) => 45.0,
        (false, true, false, true) => 135.0,
        (false, true, true, false) => 225.0,
        (true, false, true, false) => 315.0,
        _ => return None,
    };
    Some(angle)
}

fn parse_linear(args: &str, legacy: bool) -> Option<LinearGradient> {
    let parts = split_top_level(args, ',');
    let mut angle = 180.0;
    let mut first_stop = 0;
    if let Some(first) = parts.first() {
        let lower = first.to_ascii_lowercase();
        if let Some(a) = parse_angle(&lower) {
            angle = if legacy { 90.0 - a } else { a };
            first_stop = 1;
        } else if let Some(rest) = lower.strip_prefix("to ") {
            let words: Vec<&str> = rest.split_whitespace().collect();
            angle = side_angle(&words)?;
            first_stop = 1;
        } else if legacy {
            // -webkit-linear-gradient(top, …) names where it starts
            let words: Vec<&str> = lower.split_whitespace().collect();
            if let Some(a) = side_angle(&words) {
                angle = (a + 180.0) % 360.0;
                first_stop = 1;
            }
        }
    }
    let stops = parse_stops(&parts[first_stop..])?;
    Some(LinearGradient {
        angle_deg: angle,
        stops,
    })
}

fn parse_radial(args: &str) -> Option<RadialGradient> {
    let parts = split_top_level(args, ',');
    let mut first_stop = 0;
    let mut circle = false;
    let mut center = (0.5, 0.5);
    if let Some(first) = parts.first() {
        let lower = first.to_ascii_lowercase();
        if parse_color(
            split_whitespace_top(&lower)
                .first()
                .map(String::as_str)
                .unwrap_or(""),
        )
        .is_none()
        {
            first_stop = 1;
            circle = lower.contains("circle");
            if let Some(at) = lower.find("at ")
                && let Some((x, y)) = parse_position(&lower[at + 3..])
            {
                let frac = |l: Length| match l {
                    Length::Percent(p) => p / 100.0,
                    Length::Px(_) => 0.5,
                };
                center = (frac(x), frac(y));
            }
        }
    }
    let stops = parse_stops(&parts[first_stop..])?;
    Some(RadialGradient {
        circle,
        center,
        stops,
    })
}

/// Color stops with their positions filled in (CSS Images 3, "color stop
/// fixup"): missing ends at 0 and 1, missing middles spread evenly, and each
/// at least the one before. Two-position stops become two stops.
fn parse_stops(parts: &[String]) -> Option<Vec<ColorStop>> {
    let mut raw: Vec<(Color, Option<f32>)> = Vec::new();
    for part in parts {
        let words = split_whitespace_top(part);
        let mut color = None;
        let mut positions = Vec::new();
        for w in &words {
            if let Some(c) = parse_color(w) {
                color = Some(c);
            } else if let Some(l) = parse_length(w, 16.0) {
                positions.push(match l {
                    Length::Percent(p) => p / 100.0,
                    // without the box's size, pixels are read against a 1000px line
                    Length::Px(px) => px / 1000.0,
                });
            } else if parse_angle(w).is_some() {
                // conic stop angles
                positions.push(parse_angle(w)? / 360.0);
            }
        }
        match color {
            Some(c) => {
                if positions.is_empty() {
                    raw.push((c, None));
                } else {
                    for p in positions {
                        raw.push((c, Some(p)));
                    }
                }
            }
            // a color hint (a bare position between two stops): ignored
            None if !positions.is_empty() => {}
            None => return None,
        }
    }
    if raw.is_empty() {
        return None;
    }
    if raw.len() == 1 {
        raw.push((raw[0].0, None));
    }
    let n = raw.len();
    if raw[0].1.is_none() {
        raw[0].1 = Some(0.0);
    }
    if raw[n - 1].1.is_none() {
        raw[n - 1].1 = Some(1.0);
    }
    let mut max_so_far = raw[0].1.unwrap_or(0.0);
    for stop in raw.iter_mut() {
        if let Some(p) = stop.1.as_mut() {
            if *p < max_so_far {
                *p = max_so_far;
            }
            max_so_far = *p;
        }
    }
    let mut i = 0;
    while i < n {
        if raw[i].1.is_some() {
            i += 1;
            continue;
        }
        let start = i - 1;
        let mut end = i;
        while raw[end].1.is_none() {
            end += 1;
        }
        let (a, b) = (raw[start].1.unwrap_or(0.0), raw[end].1.unwrap_or(1.0));
        let span = (end - start) as f32;
        for (k, stop) in raw.iter_mut().enumerate().take(end).skip(start + 1) {
            stop.1 = Some(a + (b - a) * (k - start) as f32 / span);
        }
        i = end;
    }
    Some(
        raw.into_iter()
            .map(|(color, p)| ColorStop {
                color,
                position: p.unwrap_or(0.0),
            })
            .collect(),
    )
}

fn parse_size(value: &str) -> Size {
    let words: Vec<String> = split_whitespace_top(&value.to_ascii_lowercase());
    match words.as_slice() {
        [w] if w == "cover" => Size::Cover,
        [w] if w == "contain" => Size::Contain,
        [w] if w == "auto" => Size::Auto,
        [w] => Size::Explicit(parse_length(w, 16.0), None),
        [w, h] => Size::Explicit(parse_length(w, 16.0), parse_length(h, 16.0)),
        _ => Size::Auto,
    }
}

/// `background-position` (one to four values) as (x, y).
pub fn parse_position(value: &str) -> Option<(Length, Length)> {
    let words: Vec<String> = split_whitespace_top(&value.to_ascii_lowercase());
    let keyword = |w: &str| -> Option<(char, f32)> {
        match w {
            "left" => Some(('x', 0.0)),
            "right" => Some(('x', 100.0)),
            "top" => Some(('y', 0.0)),
            "bottom" => Some(('y', 100.0)),
            "center" => Some(('c', 50.0)),
            _ => None,
        }
    };
    // one or two values of lengths and `center` only: each in its place
    // (`center 20px` centers horizontally, 20px down)
    if words.len() <= 2 && words.iter().all(|w| w == "center" || keyword(w).is_none()) {
        let at = |w: Option<&String>| -> Option<Length> {
            match w.map(String::as_str) {
                None | Some("center") => Some(Length::Percent(50.0)),
                Some(w) => parse_length(w, 16.0),
            }
        };
        return Some((at(words.first())?, at(words.get(1))?));
    }
    let mut x = None;
    let mut y = None;
    let mut centers = 0;
    let mut lengths = Vec::new();
    let mut last_axis = None;
    for w in &words {
        if let Some((axis, pct)) = keyword(w) {
            match axis {
                'x' => x = Some(Length::Percent(pct)),
                'y' => y = Some(Length::Percent(pct)),
                _ => centers += 1,
            }
            last_axis = Some(axis);
        } else {
            let l = parse_length(w, 16.0)?;
            // an offset after a keyword (`right 10px`) applies to it
            match last_axis {
                Some('x') => {
                    if let (Some(Length::Percent(p)), Length::Px(px)) = (x, l) {
                        x = Some(if p >= 100.0 {
                            Length::Percent(100.0)
                        } else {
                            Length::Px(px)
                        });
                    }
                }
                Some('y') => {
                    if let (Some(Length::Percent(p)), Length::Px(px)) = (y, l) {
                        y = Some(if p >= 100.0 {
                            Length::Percent(100.0)
                        } else {
                            Length::Px(px)
                        });
                    }
                }
                _ => lengths.push(l),
            }
        }
    }
    for l in lengths {
        if x.is_none() {
            x = Some(l);
        } else if y.is_none() {
            y = Some(l);
        }
    }
    for _ in 0..centers {
        if x.is_none() {
            x = Some(Length::Percent(50.0));
        } else if y.is_none() {
            y = Some(Length::Percent(50.0));
        }
    }
    Some((
        x.unwrap_or(Length::Percent(50.0)),
        y.unwrap_or(Length::Percent(50.0)),
    ))
}

/// Longhands of a `background` shorthand (its layers joined back with commas).
pub fn expand_background(value: &str) -> Vec<(&'static str, String)> {
    let layers = split_top_level(value, ',');
    let mut images = Vec::new();
    let mut sizes = Vec::new();
    let mut positions = Vec::new();
    let mut repeats = Vec::new();
    let mut attachments = Vec::new();
    let mut color = "transparent".to_string();
    let count = layers.len();
    for (index, layer) in layers.iter().enumerate() {
        let words = split_whitespace_top(layer);
        let mut image = "none".to_string();
        let mut position: Vec<String> = Vec::new();
        let mut size: Vec<String> = Vec::new();
        let mut repeat = "repeat".to_string();
        let mut attachment = "scroll".to_string();
        let mut after_slash = false;
        for w in words {
            let lower = w.to_ascii_lowercase();
            if w == "/" {
                after_slash = true;
                continue;
            }
            if after_slash
                && (lower == "cover"
                    || lower == "contain"
                    || lower == "auto"
                    || parse_length(&lower, 16.0).is_some())
            {
                size.push(w);
                continue;
            }
            after_slash = false;
            if lower == "none" || parse_image(&w).is_some() {
                image = w;
            } else if matches!(
                lower.as_str(),
                "repeat" | "no-repeat" | "repeat-x" | "repeat-y" | "space" | "round"
            ) {
                repeat = lower;
            } else if matches!(lower.as_str(), "fixed" | "scroll" | "local") {
                attachment = lower;
            } else if matches!(
                lower.as_str(),
                "border-box" | "padding-box" | "content-box" | "text"
            ) {
            } else if matches!(
                lower.as_str(),
                "left" | "right" | "top" | "bottom" | "center"
            ) || parse_length(&lower, 16.0).is_some()
            {
                position.push(w);
            } else if index + 1 == count && parse_color(&w).is_some() {
                color = w;
            }
        }
        images.push(image);
        positions.push(if position.is_empty() {
            "0% 0%".to_string()
        } else {
            position.join(" ")
        });
        sizes.push(if size.is_empty() {
            "auto".to_string()
        } else {
            size.join(" ")
        });
        repeats.push(repeat);
        attachments.push(attachment);
    }
    vec![
        ("background-color", color),
        ("background-image", images.join(", ")),
        ("background-size", sizes.join(", ")),
        ("background-position", positions.join(", ")),
        ("background-repeat", repeats.join(", ")),
        ("background-attachment", attachments.join(", ")),
    ]
}

// ---- borders, radii, shadows -------------------------------------------------------

pub const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
pub const CORNERS: [&str; 4] = ["top-left", "top-right", "bottom-right", "bottom-left"];

/// 1-4 values → top, right, bottom, left.
fn four(values: &[String]) -> Option<[String; 4]> {
    let v = values;
    Some(match v.len() {
        1 => [v[0].clone(), v[0].clone(), v[0].clone(), v[0].clone()],
        2 => [v[0].clone(), v[1].clone(), v[0].clone(), v[1].clone()],
        3 => [v[0].clone(), v[1].clone(), v[2].clone(), v[1].clone()],
        4 => [v[0].clone(), v[1].clone(), v[2].clone(), v[3].clone()],
        _ => return None,
    })
}

fn is_border_style(w: &str) -> bool {
    matches!(
        w,
        "none"
            | "hidden"
            | "dotted"
            | "dashed"
            | "solid"
            | "double"
            | "groove"
            | "ridge"
            | "inset"
            | "outset"
    )
}

/// `border` / `border-top` …: (width, style, color), each defaulting to its
/// initial value as the shorthand resets it.
fn border_parts(value: &str) -> (String, String, String) {
    let mut width = "medium".to_string();
    let mut style = "none".to_string();
    let mut color = "currentcolor".to_string();
    for w in split_whitespace_top(value) {
        let lower = w.to_ascii_lowercase();
        if is_border_style(&lower) {
            style = lower;
        } else if matches!(lower.as_str(), "thin" | "medium" | "thick")
            || parse_length_px(&lower, 16.0).is_some()
        {
            width = lower;
        } else {
            color = w;
        }
    }
    (width, style, color)
}

/// Longhands of a shorthand, or None when `name` is not one.
/// A CSS easing function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Easing {
    Linear,
    CubicBezier(f32, f32, f32, f32),
    /// `steps(n, …)`; `true` when the first step is at the start
    /// (`jump-start`, `step-start`).
    Steps(u32, bool),
}

/// One entry of a `transition` list.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    /// The property, lowercase (`all`, `background-color`, `none`…).
    pub property: String,
    pub duration_ms: f32,
    pub delay_ms: f32,
    pub easing: Easing,
}

/// A `<time>` in milliseconds (`0.3s`, `300ms`, `0`).
pub fn parse_time(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    let ms = if let Some(ms) = v.strip_suffix("ms") {
        ms.trim().parse::<f32>().ok()?
    } else if let Some(s) = v.strip_suffix('s') {
        s.trim().parse::<f32>().ok()? * 1000.0
    } else if v == "0" {
        0.0
    } else {
        return None;
    };
    // finite and within what a Duration holds (a day is plenty for UI
    // motion; a negative delay starts mid-animation, its length is kept)
    ms.is_finite().then(|| ms.clamp(-MAX_TIME_MS, MAX_TIME_MS))
}

/// The longest time a theme's transition or animation takes (a day).
const MAX_TIME_MS: f32 = 86_400_000.0;

/// A `transition-timing-function` / `animation-timing-function` value.
pub fn parse_easing(value: &str) -> Option<Easing> {
    let v = value.trim().to_ascii_lowercase();
    Some(match v.as_str() {
        "linear" => Easing::Linear,
        "ease" => Easing::CubicBezier(0.25, 0.1, 0.25, 1.0),
        "ease-in" => Easing::CubicBezier(0.42, 0.0, 1.0, 1.0),
        "ease-out" => Easing::CubicBezier(0.0, 0.0, 0.58, 1.0),
        "ease-in-out" => Easing::CubicBezier(0.42, 0.0, 0.58, 1.0),
        "step-start" => Easing::Steps(1, true),
        "step-end" => Easing::Steps(1, false),
        _ => {
            let (name, args) = function(&v)?;
            let parts: Vec<String> = split_top_level(args, ',')
                .iter()
                .map(|p| p.trim().to_string())
                .collect();
            match name.as_str() {
                "cubic-bezier" => {
                    let n: Vec<f32> = parts.iter().filter_map(|p| parse_number(p)).collect();
                    if n.len() != 4 {
                        return None;
                    }
                    Easing::CubicBezier(n[0].clamp(0.0, 1.0), n[1], n[2].clamp(0.0, 1.0), n[3])
                }
                "steps" => {
                    let n = parts.first()?.parse::<u32>().ok()?.max(1);
                    let start = parts.get(1).is_some_and(|p| {
                        matches!(p.as_str(), "start" | "jump-start" | "jump-both")
                    });
                    Easing::Steps(n, start)
                }
                // linear(<points>): drawn as a straight line
                "linear" => Easing::Linear,
                _ => return None,
            }
        }
    })
}

/// The `transition-*` longhands as entries: one per property, the other
/// lists repeated to match (CSS's list rule). None when no transition is
/// set.
pub fn parse_transitions(
    property: Option<&str>,
    duration: Option<&str>,
    easing: Option<&str>,
    delay: Option<&str>,
) -> Option<Vec<Transition>> {
    if property.is_none() && duration.is_none() {
        return None;
    }
    let list = |v: Option<&str>, default: &str| -> Vec<String> {
        let items: Vec<String> = split_top_level(v.unwrap_or(default), ',')
            .iter()
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        if items.is_empty() {
            vec![default.to_string()]
        } else {
            items
        }
    };
    let properties = list(property, "all");
    let durations = list(duration, "0s");
    let easings = list(easing, "ease");
    let delays = list(delay, "0s");
    Some(
        properties
            .iter()
            .enumerate()
            .map(|(i, p)| Transition {
                property: p.clone(),
                duration_ms: parse_time(&durations[i % durations.len()])
                    .unwrap_or(0.0)
                    .max(0.0),
                delay_ms: parse_time(&delays[i % delays.len()]).unwrap_or(0.0),
                easing: parse_easing(&easings[i % easings.len()])
                    .unwrap_or(Easing::CubicBezier(0.25, 0.1, 0.25, 1.0)),
            })
            .collect(),
    )
}

pub fn expand_shorthand(name: &str, value: &str) -> Option<Vec<(String, String)>> {
    let lower_value = value.trim();
    let side_props = |side: &str, (w, s, c): (String, String, String)| {
        vec![
            (format!("border-{side}-width"), w),
            (format!("border-{side}-style"), s),
            (format!("border-{side}-color"), c),
        ]
    };
    let out = match name {
        "background" => expand_background(lower_value)
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        "border" => {
            let parts = border_parts(lower_value);
            SIDES
                .iter()
                .flat_map(|side| side_props(side, parts.clone()))
                .collect()
        }
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            side_props(&name["border-".len()..], border_parts(lower_value))
        }
        "border-inline" => ["left", "right"]
            .iter()
            .flat_map(|side| side_props(side, border_parts(lower_value)))
            .collect(),
        "border-block" => ["top", "bottom"]
            .iter()
            .flat_map(|side| side_props(side, border_parts(lower_value)))
            .collect(),
        "padding" | "margin" => {
            let values = four(&split_whitespace_top(lower_value))?;
            SIDES
                .iter()
                .zip(values)
                .map(|(side, v)| (format!("{name}-{side}"), v))
                .collect()
        }
        "padding-inline" | "margin-inline" => {
            let base = name.trim_end_matches("-inline");
            let words = split_whitespace_top(lower_value);
            let (a, b) = (
                words.first()?.clone(),
                words.get(1).or(words.first())?.clone(),
            );
            vec![(format!("{base}-left"), a), (format!("{base}-right"), b)]
        }
        "padding-block" | "margin-block" => {
            let base = name.trim_end_matches("-block");
            let words = split_whitespace_top(lower_value);
            let (a, b) = (
                words.first()?.clone(),
                words.get(1).or(words.first())?.clone(),
            );
            vec![(format!("{base}-top"), a), (format!("{base}-bottom"), b)]
        }
        "outline" => {
            let (w, s, c) = border_parts(lower_value);
            vec![
                ("outline-width".to_string(), w),
                ("outline-style".to_string(), s),
                ("outline-color".to_string(), c),
            ]
        }
        "animation" => {
            let mut lists: [Vec<String>; 8] = Default::default();
            for item in split_top_level(lower_value, ',') {
                let mut slots: [Option<String>; 8] = Default::default();
                for word in split_whitespace_top(&item) {
                    let lower = word.to_ascii_lowercase();
                    let i = if parse_time(&word).is_some() {
                        if slots[1].is_none() { 1 } else { 3 }
                    } else if parse_easing(&word).is_some() {
                        2
                    } else if lower == "infinite" || lower.parse::<f32>().is_ok() {
                        4
                    } else if matches!(
                        lower.as_str(),
                        "normal" | "reverse" | "alternate" | "alternate-reverse"
                    ) {
                        5
                    } else if matches!(lower.as_str(), "forwards" | "backwards" | "both") {
                        6
                    } else if matches!(lower.as_str(), "running" | "paused") {
                        7
                    } else {
                        0
                    };
                    slots[i] = Some(word);
                }
                let defaults = ["none", "0s", "ease", "0s", "1", "normal", "none", "running"];
                for (i, list) in lists.iter_mut().enumerate() {
                    list.push(slots[i].take().unwrap_or_else(|| defaults[i].to_string()));
                }
            }
            let names = [
                "animation-name",
                "animation-duration",
                "animation-timing-function",
                "animation-delay",
                "animation-iteration-count",
                "animation-direction",
                "animation-fill-mode",
                "animation-play-state",
            ];
            names
                .iter()
                .zip(lists)
                .map(|(n, l)| (n.to_string(), l.join(", ")))
                .collect()
        }
        "transition" => {
            let (mut props, mut durs, mut eases, mut delays) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for item in split_top_level(lower_value, ',') {
                let (mut prop, mut dur, mut ease, mut delay) = (None, None, None, None);
                for word in split_whitespace_top(&item) {
                    if parse_time(&word).is_some() {
                        if dur.is_none() {
                            dur = Some(word);
                        } else {
                            delay = Some(word);
                        }
                    } else if parse_easing(&word).is_some() {
                        ease = Some(word);
                    } else {
                        prop = Some(word);
                    }
                }
                props.push(prop.unwrap_or_else(|| "all".into()));
                durs.push(dur.unwrap_or_else(|| "0s".into()));
                eases.push(ease.unwrap_or_else(|| "ease".into()));
                delays.push(delay.unwrap_or_else(|| "0s".into()));
            }
            vec![
                ("transition-property".to_string(), props.join(", ")),
                ("transition-duration".to_string(), durs.join(", ")),
                ("transition-timing-function".to_string(), eases.join(", ")),
                ("transition-delay".to_string(), delays.join(", ")),
            ]
        }
        "inset" => {
            let values = four(&split_whitespace_top(lower_value))?;
            SIDES
                .iter()
                .zip(values)
                .map(|(side, v)| (side.to_string(), v))
                .collect()
        }
        "gap" | "grid-gap" => {
            let words = split_whitespace_top(lower_value);
            let row = words.first()?.clone();
            let column = words.get(1).cloned().unwrap_or_else(|| row.clone());
            vec![
                ("row-gap".to_string(), row),
                ("column-gap".to_string(), column),
            ]
        }
        "border-width" | "border-style" | "border-color" => {
            let suffix = &name["border-".len()..];
            let values = four(&split_whitespace_top(lower_value))?;
            SIDES
                .iter()
                .zip(values)
                .map(|(side, v)| (format!("border-{side}-{suffix}"), v))
                .collect()
        }
        "font" => {
            let words = split_whitespace_top(lower_value);
            let size_at = words.iter().position(|w| {
                let w = w.to_ascii_lowercase();
                parse_length_px(&w, 16.0).is_some()
                    || w.ends_with('%')
                    || matches!(
                        w.as_str(),
                        "small"
                            | "medium"
                            | "large"
                            | "x-large"
                            | "xx-large"
                            | "smaller"
                            | "larger"
                    )
            })?;
            let mut out = Vec::new();
            for w in &words[..size_at] {
                let l = w.to_ascii_lowercase();
                if l == "italic" || l == "oblique" {
                    out.push(("font-style".to_string(), l));
                } else if parse_font_weight(&l).is_some() && l != "normal" {
                    out.push(("font-weight".to_string(), l));
                }
            }
            out.push(("font-size".to_string(), words[size_at].clone()));
            let mut rest = size_at + 1;
            if words.get(rest).map(String::as_str) == Some("/") {
                if let Some(lh) = words.get(rest + 1) {
                    out.push(("line-height".to_string(), lh.clone()));
                }
                rest += 2;
            }
            let family = words[rest.min(words.len())..].join(" ");
            if !family.is_empty() {
                out.push(("font-family".to_string(), family));
            }
            out
        }
        "border-radius" => {
            // the horizontal radii (before a `/`)
            let horizontal = lower_value.split('/').next().unwrap_or(lower_value);
            let values = four(&split_whitespace_top(horizontal))?;
            CORNERS
                .iter()
                .zip(values)
                .map(|(corner, v)| (format!("border-{corner}-radius"), v))
                .collect()
        }
        _ => return None,
    };
    Some(out)
}

/// One corner's radius: the horizontal one of `<h> [<v>]`, whole
/// functions kept (`calc(6px * 1.5)`).
pub fn parse_radius(value: &str, font_size: f32) -> Option<Length> {
    let first = split_whitespace_top(value).into_iter().next()?;
    parse_length(&first, font_size)
}

pub fn parse_border_width(value: &str) -> Option<f32> {
    match value.trim().to_ascii_lowercase().as_str() {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        other => parse_length_px(other, 16.0).map(|w| w.max(0.0)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub inset: bool,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Option<Color>,
}

/// `box-shadow` / `text-shadow`: `none` is an empty list.
pub fn parse_shadows(value: &str) -> Option<Vec<Shadow>> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    for part in split_top_level(value, ',') {
        let mut lengths = Vec::new();
        let mut color = None;
        let mut inset = false;
        for w in split_whitespace_top(&part) {
            if w.eq_ignore_ascii_case("inset") {
                inset = true;
            } else if let Some(l) = parse_length_px(&w, 16.0) {
                lengths.push(l);
            } else {
                let c = parse_color(&w)?;
                color = Some(c);
            }
        }
        if lengths.len() < 2 {
            return None;
        }
        out.push(Shadow {
            inset,
            x: lengths[0],
            y: lengths[1],
            blur: lengths.get(2).copied().unwrap_or(0.0).max(0.0),
            spread: lengths.get(3).copied().unwrap_or(0.0),
            color,
        });
    }
    Some(out)
}

// ---- fonts ------------------------------------------------------------------------------

/// `font-family` as a list of names, generic families included as keywords.
pub fn parse_font_family(value: &str) -> Vec<String> {
    split_top_level(value, ',')
        .into_iter()
        .map(|f| unquote(&f))
        .filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("inherit"))
        .collect()
}

/// `font-weight`: a number or a keyword.
pub fn parse_font_weight(value: &str) -> Option<f32> {
    match value.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(400.0),
        "bold" => Some(700.0),
        "bolder" => Some(700.0),
        "lighter" => Some(300.0),
        other => parse_number(other).filter(|w| (1.0..=1000.0).contains(w)),
    }
}

/// One `transform` function the UI can draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TransformOp {
    Translate(f32, f32),
    Scale(f32, f32),
    /// Degrees, clockwise.
    Rotate(f32),
}

/// `transform`: `none` is an empty list; functions GPUI can't draw (skew,
/// 3D rotations, percentage translations) are left out.
pub fn parse_transform(value: &str) -> Option<Vec<TransformOp>> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let mut ops = Vec::new();
    for f in split_whitespace_top(v) {
        let (name, args) = function(&f)?;
        let a: Vec<String> = split_top_level(args, ',');
        let a: Vec<String> = if a.len() == 1 {
            split_whitespace_top(&a[0])
        } else {
            a
        };
        let len = |s: &String| parse_length_px(s, 16.0);
        let num = |s: &String| {
            let s = s.trim();
            match s.strip_suffix('%') {
                Some(p) => parse_number(p).map(|n| n / 100.0),
                None => parse_number(s),
            }
        };
        let op = match name.as_str() {
            "translate" | "translate3d" => {
                let x = a.first().and_then(len);
                let y = a.get(1).map(len).unwrap_or(Some(0.0));
                match (x, y) {
                    (Some(x), Some(y)) => Some(TransformOp::Translate(x, y)),
                    _ => None,
                }
            }
            "translatex" => a
                .first()
                .and_then(len)
                .map(|x| TransformOp::Translate(x, 0.0)),
            "translatey" => a
                .first()
                .and_then(len)
                .map(|y| TransformOp::Translate(0.0, y)),
            "scale" | "scale3d" => {
                let x = a.first().and_then(num)?;
                let y = a.get(1).and_then(num).unwrap_or(x);
                Some(TransformOp::Scale(x, y))
            }
            "scalex" => a.first().and_then(num).map(|x| TransformOp::Scale(x, 1.0)),
            "scaley" => a.first().and_then(num).map(|y| TransformOp::Scale(1.0, y)),
            "rotate" | "rotatez" => a
                .first()
                .and_then(|s| parse_angle(s))
                .map(TransformOp::Rotate),
            _ => None,
        };
        if let Some(op) = op {
            ops.push(op);
        }
    }
    Some(ops)
}

/// The blur radius of `backdrop-filter: blur(N)`.
pub fn parse_blur(value: &str) -> Option<f32> {
    split_whitespace_top(value).iter().find_map(|f| {
        let (name, args) = function(f)?;
        (name == "blur")
            .then(|| parse_length_px(args, 16.0))
            .flatten()
    })
}

/// CSS named colors, sorted for binary search.
static NAMED_COLORS: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];
