//! The accent colour Big Picture takes out of a picture (hero buttons,
//! library cards, the downloads hero, library toasts), and whether text on
//! it is light or dark.
//!
//! [`dominant_color`] downscales the picture to 48x48 with a triangle
//! filter; [`dominant_color_of_pixels`] picks the colour from those
//! pixels.

use std::collections::HashMap;

/// The side of the square a picture is sampled at.
pub const SAMPLE_SIZE: u32 = 48;
const ALPHA_THRESHOLD: u8 = 128;
const QUANTIZATION_STEP: f64 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgb {
    r: f64,
    g: f64,
    b: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Hsl {
    h: f64,
    s: f64,
    l: f64,
}

/// Rounds half up, for the non-negative values used here.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn clamp_channel(value: f64) -> u8 {
    js_round(value).clamp(0.0, 255.0) as u8
}

fn rgb_to_hex(color: Rgb) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        clamp_channel(color.r),
        clamp_channel(color.g),
        clamp_channel(color.b)
    )
}

fn rgb_to_hsl(color: Rgb) -> Hsl {
    let red = color.r / 255.0;
    let green = color.g / 255.0;
    let blue = color.b / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let lightness = (max + min) / 2.0;

    if delta == 0.0 {
        return Hsl {
            h: 0.0,
            s: 0.0,
            l: lightness,
        };
    }

    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());

    // Ties between channels go to red, then green.
    let hue = if max == red {
        ((green - blue) / delta) % 6.0
    } else if max == green {
        (blue - red) / delta + 2.0
    } else {
        (red - green) / delta + 4.0
    };

    Hsl {
        h: (hue * 60.0 + 360.0) % 360.0,
        s: saturation,
        l: lightness,
    }
}

fn hsl_to_rgb(color: Hsl) -> Rgb {
    let chroma = (1.0 - (2.0 * color.l - 1.0).abs()) * color.s;
    let segment = color.h / 60.0;
    let x = chroma * (1.0 - ((segment % 2.0) - 1.0).abs());

    let (red, green, blue) = if (0.0..1.0).contains(&segment) {
        (chroma, x, 0.0)
    } else if segment < 2.0 {
        (x, chroma, 0.0)
    } else if segment < 3.0 {
        (0.0, chroma, x)
    } else if segment < 4.0 {
        (0.0, x, chroma)
    } else if segment < 5.0 {
        (x, 0.0, chroma)
    } else {
        (chroma, 0.0, x)
    };

    let offset = color.l - chroma / 2.0;
    Rgb {
        r: (red + offset) * 255.0,
        g: (green + offset) * 255.0,
        b: (blue + offset) * 255.0,
    }
}

#[derive(Debug, Clone, Copy)]
struct Metrics {
    saturation: f64,
    lightness: f64,
    chroma: f64,
    value: f64,
}

fn color_metrics(color: Rgb) -> Metrics {
    let hsl = rgb_to_hsl(color);
    let max = color.r.max(color.g).max(color.b) / 255.0;
    let min = color.r.min(color.g).min(color.b) / 255.0;
    Metrics {
        saturation: hsl.s,
        lightness: hsl.l,
        chroma: (max - min) * 255.0,
        value: max,
    }
}

/// At least 68% saturated, between 42% and 62% light.
fn boost_accent_color(color: Rgb) -> Rgb {
    let hsl = rgb_to_hsl(color);
    hsl_to_rgb(Hsl {
        h: hsl.h,
        s: hsl.s.clamp(0.68, 1.0),
        l: hsl.l.clamp(0.42, 0.62),
    })
}

fn quantize_channel(value: u8) -> u32 {
    (js_round(f64::from(value) / QUANTIZATION_STEP) * QUANTIZATION_STEP).min(255.0) as u32
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    count: u32,
    r: f64,
    g: f64,
    b: f64,
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    count: u32,
    color: Rgb,
    metrics: Metrics,
    population: f64,
}

impl Entry {
    fn lightness_penalty(&self) -> f64 {
        (self.metrics.lightness - 0.52).abs()
    }

    fn score(&self) -> f64 {
        self.metrics.saturation * 4.2 + (self.metrics.chroma / 255.0) * 3.4 + self.population * 1.8
            - self.lightness_penalty() * 1.4
    }
}

/// The most vibrant candidate: the best score, then the larger population,
/// then the lightness nearest 52%; the earlier candidate on a full tie (the
/// sort is stable).
fn most_vibrant(candidates: &[Entry]) -> Option<Entry> {
    let mut sorted = candidates.to_vec();
    sorted.sort_by(|a, b| {
        b.score()
            .total_cmp(&a.score())
            .then(b.population.total_cmp(&a.population))
            .then(a.lightness_penalty().total_cmp(&b.lightness_penalty()))
    });
    sorted.first().copied()
}

/// The accent colour of sampled pixels: `rgba` is `sample_size` x
/// `sample_size` straight-alpha RGBA. `#rrggbb`, or None when every pixel
/// is transparent.
pub fn dominant_color_of_pixels(rgba: &[u8], sample_size: u32) -> Option<String> {
    let mut order: Vec<Bucket> = Vec::new();
    let mut index_by_key: HashMap<(u32, u32, u32), usize> = HashMap::new();

    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < ALPHA_THRESHOLD {
            continue;
        }
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        let key = (
            quantize_channel(r),
            quantize_channel(g),
            quantize_channel(b),
        );
        match index_by_key.get(&key) {
            Some(&index) => {
                let bucket = &mut order[index];
                bucket.count += 1;
                bucket.r += f64::from(r);
                bucket.g += f64::from(g);
                bucket.b += f64::from(b);
            }
            None => {
                index_by_key.insert(key, order.len());
                order.push(Bucket {
                    count: 1,
                    r: f64::from(r),
                    g: f64::from(g),
                    b: f64::from(b),
                });
            }
        }
    }

    let total = f64::from(sample_size) * f64::from(sample_size);
    let mut entries: Vec<Entry> = order
        .iter()
        .map(|bucket| {
            let count = f64::from(bucket.count);
            let color = Rgb {
                r: bucket.r / count,
                g: bucket.g / count,
                b: bucket.b / count,
            };
            Entry {
                count: bucket.count,
                color,
                metrics: color_metrics(color),
                population: count / total,
            }
        })
        .collect();

    // By count, descending; stable, so buckets of the same size
    // stay in the order their first pixel was met.
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.count));
    let dominant = *entries.first()?;

    let accent_candidates: Vec<Entry> = entries
        .iter()
        .filter(|entry| {
            entry.population >= 0.015
                && entry.metrics.saturation >= 0.22
                && entry.metrics.chroma >= 32.0
                && entry.metrics.lightness >= 0.12
                && entry.metrics.lightness <= 0.82
                && entry.metrics.value >= 0.18
        })
        .copied()
        .collect();

    let accent_safe_candidates: Vec<Entry> = entries
        .iter()
        .filter(|entry| {
            entry.population >= 0.008
                && entry.metrics.saturation >= 0.12
                && entry.metrics.chroma >= 18.0
                && entry.metrics.lightness >= 0.08
                && entry.metrics.lightness <= 0.88
        })
        .copied()
        .collect();

    let selected = most_vibrant(&accent_candidates)
        .or_else(|| most_vibrant(&accent_safe_candidates))
        .unwrap_or(dominant);

    Some(rgb_to_hex(boost_accent_color(selected.color)))
}

/// The accent colour of a decoded picture: stretched to 48x48, then
/// [`dominant_color_of_pixels`]. Decoding and this resize are work for a
/// worker thread; cache the result per picture.
pub fn dominant_color(image: &image::DynamicImage) -> Option<String> {
    let sample = hydra_anim::resize::resize_rgba(
        &image.to_rgba8(),
        SAMPLE_SIZE,
        SAMPLE_SIZE,
        image::imageops::FilterType::Triangle,
    );
    dominant_color_of_pixels(sample.as_raw(), SAMPLE_SIZE)
}

/// Which of Big Picture's two text colours reads best on a background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContrastText {
    /// `var(--primary)`.
    Light,
    /// `var(--background)`.
    Dark,
}

impl ContrastText {
    /// The colour as a CSS value.
    pub fn css(self) -> &'static str {
        match self {
            ContrastText::Light => "var(--primary)",
            ContrastText::Dark => "var(--background)",
        }
    }
}

/// `#rgb`, `#rrggbb`, with or without the `#`.
pub fn parse_hex_color(value: &str) -> Option<(u8, u8, u8)> {
    let trimmed = value.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let expanded: String = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_string(),
        _ => return None,
    };
    let channel = |at: usize| u8::from_str_radix(&expanded[at..at + 2], 16).ok();
    Some((channel(0)?, channel(2)?, channel(4)?))
}

fn relative_luminance_of_channel(channel: f64) -> f64 {
    let normalized = channel / 255.0;
    if normalized <= 0.03928 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: (u8, u8, u8)) -> f64 {
    0.2126 * relative_luminance_of_channel(f64::from(color.0))
        + 0.7152 * relative_luminance_of_channel(f64::from(color.1))
        + 0.0722 * relative_luminance_of_channel(f64::from(color.2))
}

fn contrast_ratio(foreground: (u8, u8, u8), background: (u8, u8, u8)) -> f64 {
    let a = luminance(foreground);
    let b = luminance(background);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// White (#fff) against near black (#080808) by WCAG contrast; light wins a
/// tie, and no (or an unreadable) colour gets the dark text.
pub fn contrast_text_color(background_color: Option<&str>) -> ContrastText {
    let Some(background) = background_color
        .filter(|value| !value.is_empty())
        .and_then(parse_hex_color)
    else {
        return ContrastText::Dark;
    };

    let light = contrast_ratio((255, 255, 255), background);
    let dark = contrast_ratio((8, 8, 8), background);
    if light >= dark {
        ContrastText::Light
    } else {
        ContrastText::Dark
    }
}
