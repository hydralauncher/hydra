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

fn wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}')
}

fn closing(c: char) -> bool {
    matches!(
        c,
        '、' | '。'
            | '，'
            | '．'
            | '！'
            | '？'
            | '：'
            | '；'
            | '）'
            | '」'
            | '』'
            | '】'
            | '》'
            | 'ー'
    )
}

fn joins(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036f}' | '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}')
}

fn fitting(window: &mut Window, text: &str, size: f32, weight: FontWeight, max: f32) -> usize {
    let ends: Vec<usize> = text.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
    let (mut low, mut high) = (0, ends.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        if width(window, &text[..ends[mid]], size, weight) <= max {
            low = mid;
        } else {
            high = mid;
        }
    }
    ends.get(low).copied().unwrap_or(text.len())
}

fn break_point(text: &str, fit: usize) -> usize {
    let (mut natural, mut forced) = (None, None);
    let mut previous = None;
    for (i, c) in text.char_indices().take_while(|(i, _)| *i <= fit) {
        if let Some(before) = previous {
            if c == ' ' || before == ' ' || (wide(c) || wide(before)) && !closing(c) && !joins(c) {
                natural = Some(i);
            }
            if !joins(c) && before != '\u{200d}' {
                forced = Some(i);
            }
        }
        previous = Some(c);
    }
    natural.or(forced).unwrap_or(fit)
}

pub fn clamp_two(
    window: &mut Window,
    text: &str,
    size: f32,
    weight: FontWeight,
    max: f32,
) -> Vec<String> {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if width(window, &flat, size, weight) <= max {
        return vec![flat];
    }
    let at = break_point(&flat, fitting(window, &flat, size, weight, max));
    let (first, rest) = flat.split_at(at);
    let mut lines = vec![first.trim_end().to_owned()];
    let rest = rest.trim_start();
    if !rest.is_empty() {
        lines.push(ellipsized(window, rest, size, weight, max));
    }
    lines
}
