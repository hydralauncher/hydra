use gpui::{
    Div, FontFeatures, FontWeight, Rgba, SharedString, Styled, TextRun, Window, div, font, px,
};

pub const BODY: &str = "Noto Sans";
pub const NUMBERS: &str = "Space Grotesk";

pub fn label(size: f32, line: f32, weight: FontWeight, color: Rgba) -> Div {
    div()
        .font_family(BODY)
        .text_size(px(size))
        .line_height(px(line))
        .font_weight(weight)
        .text_color(color)
        .whitespace_nowrap()
}

pub fn number(size: f32, line: f32, weight: FontWeight, color: Rgba) -> Div {
    label(size, line, weight, color)
        .font_family(NUMBERS)
        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
}

pub fn width(window: &mut Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let mut face = font(BODY);
    face.weight = weight;
    let run = TextRun {
        len: text.len(),
        font: face,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    let line =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_owned()), px(size), &[run]);
    f32::from(line.width())
}

fn ellipsized(window: &mut Window, text: &str, size: f32, weight: FontWeight, max: f32) -> String {
    if width(window, text, size, weight) <= max {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let (mut low, mut high) = (0, ends.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        let shown = format!("{}…", text[..ends[mid]].trim_end());
        if width(window, &shown, size, weight) <= max {
            low = mid;
        } else {
            high = mid;
        }
    }
    let end = ends.get(low).copied().unwrap_or(0);
    format!("{}…", text[..end].trim_end())
}

pub fn single(window: &mut Window, text: &str, size: f32, weight: FontWeight, max: f32) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    ellipsized(window, &flat, size, weight, max)
}

pub fn clamp_two(
    window: &mut Window,
    text: &str,
    size: f32,
    weight: FontWeight,
    max: f32,
) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut first = String::new();
    let mut taken = 0;
    for word in &words {
        let next = if first.is_empty() {
            (*word).to_owned()
        } else {
            format!("{first} {word}")
        };
        if !first.is_empty() && width(window, &next, size, weight) > max {
            break;
        }
        first = next;
        taken += 1;
    }
    let mut lines = vec![ellipsized(window, &first, size, weight, max)];
    if taken < words.len() {
        let rest = words[taken..].join(" ");
        lines.push(ellipsized(window, &rest, size, weight, max));
    }
    lines
}
