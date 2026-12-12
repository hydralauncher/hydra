//! A native-looking tooltip for an element's title: after the pointer rests
//! on the element for 500ms (the Windows hover time), a small box under the
//! cursor with the text, gone when the pointer leaves or presses. It stays
//! where it opened while the pointer moves inside the element.
//!
//! GPUI's own element tooltip has exactly that lifecycle (shown after
//! 500ms at the cursor, kept in place, cleared on leave, press and scroll),
//! so this only gives it the native look. On Windows the tooltip stays light
//! whatever the system theme (the common controls tooltip, 9pt Segoe UI, a
//! 1px grey frame), drawn below the cursor's hotspot. On Linux it takes the
//! desktop theme's tooltip colors, a 1px border in the text color, 4 / 8 /
//! 5 / 8px insets with the border, square corners, the UI font, one line up
//! to 800px (or half the screen), 10px right of and 15px below the cursor.

use gpui::{
    App, AppContext, Div, IntoElement, ParentElement, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::{hex, rgba8};

/// The cursor's height under its hotspot: the box opens below the arrow.
#[cfg(not(target_os = "linux"))]
const CURSOR_OFFSET: f32 = 18.0;

#[cfg(windows)]
const FONT: &str = "Segoe UI";
#[cfg(not(windows))]
const FONT: &str = crate::theme::FONT;

struct TitleTip {
    text: SharedString,
}

#[cfg(not(target_os = "linux"))]
impl Render for TitleTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div().pt(px(CURSOR_OFFSET)).child(
            div()
                .max_w(px(400.))
                .px(px(6.))
                .py(px(3.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgba8(0, 0, 0, 0.18))
                .bg(hex(0xf9f9f9))
                .shadow_sm()
                .font_family(FONT)
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(hex(0x1b1b1b))
                .child(self.text.clone()),
        )
    }
}

/// `el` shows `text` in the native tooltip while the pointer rests on it
/// (an empty text shows nothing).
pub fn title(el: Stateful<Div>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    if text.is_empty() {
        return el;
    }
    el.tooltip(move |_, cx: &mut App| {
        let text = text.clone();
        cx.new(|_| TitleTip { text }).into()
    })
}

/// The Linux tooltip: the desktop theme's tooltip colors, read from KDE's
/// color scheme (as the Breeze GTK theme exports them); elsewhere GTK's
/// Adwaita tooltip.
#[cfg(target_os = "linux")]
impl Render for TitleTip {
    fn render(&mut self, window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let (background, foreground) = linux_colors();
        // 800px, at most half the display
        let max_w = (f32::from(window.viewport_size().width) / 2.0).clamp(200.0, 800.0);
        // 10px right of and 15px below the cursor
        div().pl(px(10.)).pt(px(15.)).child(
            div()
                .max_w(px(max_w))
                // insets of 4, 8, 5, 8 (top, left, bottom, right), the 1px
                // border included
                .pt(px(3.))
                .pb(px(4.))
                .px(px(7.))
                .border_1()
                .border_color(foreground)
                .bg(background)
                .font_family(FONT)
                // the UI font: 10pt at 96 dpi
                .text_size(px(40.0 / 3.0))
                .line_height(px(18.))
                .text_color(foreground)
                .child(self.text.clone()),
        )
    }
}

/// The desktop theme's tooltip background and text, read once: KDE's
/// `[Colors:Tooltip]` (kdeglobals, as the Breeze GTK theme exports it to
/// GTK apps; Breeze's own when the scheme doesn't set them), else
/// Adwaita's (`tooltip.background`: black at .8, white text).
#[cfg(target_os = "linux")]
fn linux_colors() -> (gpui::Rgba, gpui::Rgba) {
    static COLORS: std::sync::OnceLock<(gpui::Rgba, gpui::Rgba)> = std::sync::OnceLock::new();
    *COLORS.get_or_init(|| {
        let kde = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|d| d.to_ascii_uppercase().contains("KDE"));
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")));
        let scheme = config
            .and_then(|dir| std::fs::read_to_string(dir.join("kdeglobals")).ok())
            .map(|text| kde_tooltip_colors(&text))
            .unwrap_or((None, None));
        match scheme {
            (Some(bg), Some(fg)) => (bg, fg),
            // Breeze (light): the scheme only lists what it changes
            _ if kde => (
                scheme.0.unwrap_or(rgba8(247, 247, 247, 1.0)),
                scheme.1.unwrap_or(rgba8(35, 38, 41, 1.0)),
            ),
            _ => (rgba8(0, 0, 0, 0.8), hex(0xffffff)),
        }
    })
}

/// `BackgroundNormal` / `ForegroundNormal` ("r,g,b") of kdeglobals'
/// `[Colors:Tooltip]` group.
#[cfg(target_os = "linux")]
fn kde_tooltip_colors(text: &str) -> (Option<gpui::Rgba>, Option<gpui::Rgba>) {
    let parse = |value: &str| {
        let parts: Vec<u8> = value
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        (parts.len() >= 3).then(|| rgba8(parts[0], parts[1], parts[2], 1.0))
    };
    let mut in_group = false;
    let (mut bg, mut fg) = (None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == "[Colors:Tooltip]";
        } else if in_group && let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "BackgroundNormal" => bg = parse(value),
                "ForegroundNormal" => fg = parse(value),
                _ => {}
            }
        }
    }
    (bg, fg)
}
