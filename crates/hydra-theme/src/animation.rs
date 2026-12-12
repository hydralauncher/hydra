//! `@keyframes` and `animation`: an element's animation, resolved against
//! the theme's keyframes into frames of the properties the UI can animate
//! (opacity, transform, colors, shadows, a decoration's box and background
//! position).
//!
//! Only an element's first animation that has usable frames is kept: GPUI
//! drives one animation per element.

use std::collections::HashMap;

use crate::cascade::Computed;
use crate::css::{Keyframe, split_top_level};
use crate::values::{self, Color, Easing, Length, Shadow, TransformOp};

#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub duration_ms: f32,
    pub delay_ms: f32,
    /// The default timing function between two frames (a frame's own
    /// `animation-timing-function` overrides it for the segment it starts).
    pub easing: Easing,
    /// None: `infinite`.
    pub iterations: Option<f32>,
    pub alternate: bool,
    pub reverse: bool,
    /// Sorted by offset, 0 to 1.
    pub frames: Vec<Frame>,
}

/// One keyframe's values (None: the frame leaves the property alone).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub offset: f32,
    pub easing: Option<Easing>,
    pub opacity: Option<f32>,
    pub transform: Option<Vec<TransformOp>>,
    pub background: Option<Color>,
    /// Per background layer, topmost first: the axes the frame sets.
    pub background_position: Option<Vec<(Option<Length>, Option<Length>)>>,
    pub border_color: Option<Color>,
    pub color: Option<Color>,
    pub shadows: Option<Vec<Shadow>>,
    /// `top`, `right`, `bottom`, `left`.
    pub inset: [Option<Length>; 4],
    pub width: Option<Length>,
    pub height: Option<Length>,
}

impl Frame {
    fn animates(&self) -> bool {
        let bare = Frame {
            offset: self.offset,
            easing: self.easing,
            ..Default::default()
        };
        *self != bare
    }
}

/// The keyframe selector's offset: `from`, `to`, `<percent>`.
pub fn keyframe_offset(selector: &str) -> Option<f32> {
    let s = selector.trim().to_ascii_lowercase();
    match s.as_str() {
        "from" => Some(0.0),
        "to" => Some(1.0),
        _ => {
            let p = s.strip_suffix('%')?.trim().parse::<f32>().ok()?;
            (0.0..=100.0).contains(&p).then_some(p / 100.0)
        }
    }
}

fn frame(offset: f32, decls: &[crate::css::Declaration], vars: &HashMap<String, String>) -> Frame {
    let lookup = |name: &str| vars.get(name).cloned();
    let mut props: HashMap<String, String> = HashMap::new();
    for decl in decls {
        let Some(value) = values::substitute_vars(&decl.value, &lookup) else {
            continue;
        };
        match values::expand_shorthand(&decl.name, &value) {
            Some(longhands) => props.extend(longhands),
            None => {
                props.insert(decl.name.clone(), value);
            }
        }
    }
    let get = |name: &str| props.get(name).map(String::as_str);
    let len = |name: &str| {
        get(name).and_then(|v| {
            (!v.trim().eq_ignore_ascii_case("auto"))
                .then(|| values::parse_length(v, 16.0))
                .flatten()
        })
    };
    Frame {
        offset,
        easing: get("animation-timing-function").and_then(values::parse_easing),
        opacity: get("opacity").and_then(values::parse_alpha),
        transform: get("transform").and_then(values::parse_transform),
        background: get("background-color").and_then(values::parse_color),
        background_position: background_positions(&get),
        border_color: get("border-top-color").and_then(values::parse_color),
        color: get("color").and_then(values::parse_color),
        shadows: get("box-shadow").and_then(values::parse_shadows),
        inset: values::SIDES.map(len),
        width: len("width"),
        height: len("height"),
    }
}

/// `background-position` (or its `-x` / `-y` longhands) per layer.
fn background_positions<'a>(
    get: &impl Fn(&str) -> Option<&'a str>,
) -> Option<Vec<(Option<Length>, Option<Length>)>> {
    if let Some(v) = get("background-position") {
        let list: Vec<_> = split_top_level(v, ',')
            .iter()
            .filter_map(|p| values::parse_position(p))
            .map(|(x, y)| (Some(x), Some(y)))
            .collect();
        return (!list.is_empty()).then_some(list);
    }
    let axis = |name: &str| -> Vec<Option<Length>> {
        get(name)
            .map(|v| {
                split_top_level(v, ',')
                    .iter()
                    .map(|p| axis_length(p))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (xs, ys) = (axis("background-position-x"), axis("background-position-y"));
    let n = xs.len().max(ys.len());
    (n > 0).then(|| {
        (0..n)
            .map(|i| (xs.get(i).copied().flatten(), ys.get(i).copied().flatten()))
            .collect()
    })
}

/// One axis of a background position: a length or a side keyword.
fn axis_length(value: &str) -> Option<Length> {
    match value.trim().to_ascii_lowercase().as_str() {
        "left" | "top" => Some(Length::Percent(0.0)),
        "center" => Some(Length::Percent(50.0)),
        "right" | "bottom" => Some(Length::Percent(100.0)),
        v => values::parse_length(v, 16.0),
    }
}

/// The element's first animation with frames the UI can draw.
pub fn resolve(c: &Computed, keyframes: &HashMap<String, Vec<Keyframe>>) -> Option<Animation> {
    let list = |name: &str, default: &str| -> Vec<String> {
        let items: Vec<String> = split_top_level(c.get(name).unwrap_or(default), ',')
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        if items.is_empty() {
            vec![default.to_string()]
        } else {
            items
        }
    };
    let names = list("animation-name", "none");
    let durations = list("animation-duration", "0s");
    let easings = list("animation-timing-function", "ease");
    let delays = list("animation-delay", "0s");
    let counts = list("animation-iteration-count", "1");
    let directions = list("animation-direction", "normal");
    let states = list("animation-play-state", "running");
    for (i, raw) in names.iter().enumerate() {
        let name = values::unquote(raw);
        if name.eq_ignore_ascii_case("none") {
            continue;
        }
        let Some(frames) = keyframes.get(&name) else {
            continue;
        };
        let pick = |l: &Vec<String>| l[i % l.len()].to_ascii_lowercase();
        let duration_ms = values::parse_time(&pick(&durations)).unwrap_or(0.0);
        if duration_ms <= 0.0 || pick(&states) == "paused" {
            continue;
        }
        let mut out: Vec<Frame> = frames
            .iter()
            .map(|k| frame(k.offset, &k.declarations, &c.vars))
            .collect();
        if !out.iter().any(Frame::animates) {
            continue;
        }
        out.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        let count = pick(&counts);
        let direction = pick(&directions);
        return Some(Animation {
            name,
            duration_ms,
            delay_ms: values::parse_time(&pick(&delays)).unwrap_or(0.0),
            easing: values::parse_easing(&pick(&easings))
                .unwrap_or(Easing::CubicBezier(0.25, 0.1, 0.25, 1.0)),
            iterations: if count == "infinite" {
                None
            } else {
                Some(count.parse::<f32>().unwrap_or(1.0).max(0.0))
            },
            alternate: direction.starts_with("alternate"),
            reverse: direction == "reverse" || direction == "alternate-reverse",
            frames: out,
        });
    }
    None
}
