//! A download folder card (its title and path, the disk's used share as a
//! bar, free and total space), a focus item when it can be pressed. Used by
//! the download modal and the file explorer modal.
//!
//! The path's `direction: rtl` ellipsis cuts its start; the whole path shows
//! in a tooltip on hover while it is cut.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*, px, relative,
};
use hydra_bp_nav::NavigationNodeState;

use crate::big_picture::components::tooltip::Tooltip;
use crate::big_picture::components::{copy_size, css, icon, outline_around_border};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

pub struct UserDiskItem {
    pub focus_id: String,
    pub title: SharedString,
    pub path: SharedString,
    pub free_bytes: Option<f64>,
    pub total_bytes: Option<f64>,
    pub selected: bool,
    pub show_selected_indicator: bool,
    pub steal_focus_on_appear: bool,
    pub disabled: bool,
    pub on_click: Option<Handler>,
    /// `.download-game-modal__directory-disk { margin-top: 4px }`
    pub margin_top: f32,
}

impl UserDiskItem {
    pub fn render(self) -> AnyElement {
        self.render_with(None)
    }

    /// [`UserDiskItem::render`] with `top_right_content` (an action in the
    /// `.user-disk-item__top-right` slot, before the selected indicator).
    pub fn render_with(self, top_right_content: Option<AnyElement>) -> AnyElement {
        let has_usage = self.free_bytes.is_some() && self.total_bytes.is_some();
        let free = self.free_bytes.unwrap_or(0.).max(0.);
        let total = self.total_bytes.unwrap_or(0.).max(0.);
        let used = (total - free).max(0.);
        let ratio = if total > 0. {
            (used / total).clamp(0., 1.) as f32
        } else {
            0.
        };
        let interactive = self.on_click.is_some() && !self.disabled;
        let focused = nav::is_focused(&self.focus_id);
        let pointer = nav::pointer_events();
        // 0.58 / 0.46 / 0.42 for the parts of a disabled card
        let dim = |level: f32| if self.disabled { level } else { 1. };
        let background = if self.selected && self.disabled {
            // color-mix(surface 72%, background)
            theme::rgba8(12, 12, 12, 1.)
        } else if self.selected {
            theme::surface()
        } else if self.disabled {
            // color-mix(background 94%, surface 6%)
            theme::rgba8(8, 8, 8, 1.)
        } else {
            theme::background()
        };
        let border = if self.disabled {
            theme::white(0.072)
        } else {
            theme::secondary_border()
        };
        let line = |text: SharedString, color: gpui::Rgba| {
            let size = copy_size::note(14.);
            div()
                .text_size(px(size))
                // `line-height: 1.35`: 18.9, floored to Chromium's 1/64px
                // (18.890625; 18.89 floored to 18.875)
                .line_height(px(size * 1.35))
                .text_color(color)
                .whitespace_nowrap()
                .child(text)
        };

        let indicator = (self.show_selected_indicator && self.selected).then(|| {
            div().flex().items_center().opacity(dim(0.46)).child(icon(
                "check-circle-fill",
                18.,
                theme::primary(),
            ))
        });
        let top_right = (top_right_content.is_some() || indicator.is_some()).then(|| {
            div()
                .absolute()
                .top(px(theme::spacing(3.)))
                .right(px(theme::spacing(3.)))
                .flex()
                .items_center()
                .gap(px(theme::spacing(1.5)))
                .children(top_right_content.map(|action| div().flex().items_center().child(action)))
                .children(indicator)
        });
        let header = div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(2.)))
                    .min_w_0()
                    .child(div().opacity(dim(0.58)).child(icon(
                        if self.selected {
                            "folder-open-fill"
                        } else {
                            "folder-open-duotone"
                        },
                        20.,
                        theme::text(),
                    )))
                    .child(
                        line(self.title.clone(), theme::text())
                            .min_w_0()
                            .opacity(dim(0.58)),
                    ),
            )
            .child({
                // a tooltip with the whole path above it while the ellipsis cuts it
                let key = format!("{}:{}", self.focus_id, self.path);
                let path = line(self.path.clone(), theme::text_secondary())
                    .relative()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis_start()
                    .opacity(dim(0.46))
                    .child(truncation_probe(key.clone(), self.path.clone()));
                div().w_full().min_w_0().flex().child(
                    Tooltip::new(
                        SharedString::from(format!("disk-path-{key}")),
                        self.path.clone(),
                    )
                    .active(truncated(&key))
                    .fill(true)
                    .render_any(path.into_any_element()),
                )
            });
        let usage = has_usage.then(|| {
            let metric = |value: String, label: &'static str, color: gpui::Rgba, level: f32| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(1.5)))
                    .opacity(level)
                    .child(line(value.into(), color))
                    .child(line(crate::big_picture::components::exact(label), color))
            };
            div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(3.)))
                .child(
                    div()
                        .w_full()
                        .h(px(theme::SPACING_UNIT))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(theme::secondary_border())
                        .opacity(dim(0.42))
                        .child(
                            div()
                                .h_full()
                                .w(relative(ratio))
                                .rounded_full()
                                .bg(theme::text())
                                .opacity(dim(0.58)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(theme::spacing(4.)))
                        .child(metric(
                            crate::data::format_bytes(free),
                            "Free",
                            theme::text(),
                            dim(0.58),
                        ))
                        .child(metric(
                            crate::data::format_bytes(total),
                            "Total",
                            theme::text_secondary(),
                            dim(0.46),
                        )),
                )
        });

        let card = div()
            .id(SharedString::from(format!(
                "user-disk-item-{}",
                self.focus_id
            )))
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(6.)))
            .w_full()
            .min_w_0()
            .mt(px(self.margin_top))
            .p(px(theme::spacing(4.)))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(theme::text())
            .transitions(|t| {
                t.border_color(css(150, crate::theme::ease))
                    .bg(css(150, crate::theme::ease))
            })
            .when(interactive && pointer, |d| {
                d.cursor_pointer()
                    .hover(|s| s.border_color(theme::text_secondary()))
            })
            .children(top_right)
            .child(header)
            .children(usage)
            // [data-focused="true"]: outline 1px primary, offset 3px
            .when(focused && !self.disabled, |d| {
                d.child(outline_around_border(
                    1.,
                    3.,
                    theme::spacing(2.),
                    1.,
                    theme::primary(),
                ))
            });

        match self.on_click {
            Some(click) => {
                let mut item = FocusItem::new(self.focus_id.clone())
                    .steal_focus_on_appear(self.steal_focus_on_appear);
                if self.disabled {
                    item = item.navigation_state(NavigationNodeState::Disabled);
                } else {
                    item = item.primary(click.clone()).on_click(click);
                }
                item.wrap(card).into_any_element()
            }
            None => card.into_any_element(),
        }
    }
}

thread_local! {
    /// Whether each card's path is cut: wider than its box.
    static TRUNCATED: std::cell::RefCell<std::collections::HashMap<String, bool>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn truncated(key: &str) -> bool {
    TRUNCATED.with(|t| t.borrow().get(key).copied().unwrap_or(false))
}

/// After layout, compares the path's shaped width with its box; the window
/// redraws when the result flips.
fn truncation_probe(key: String, text: SharedString) -> AnyElement {
    gpui::canvas(
        move |bounds, window, _| {
            let style = window.text_style();
            let size = style.font_size.to_pixels(window.rem_size());
            let run = style.to_run(text.len());
            let width = window
                .text_system()
                .shape_line(text.clone(), size, &[run])
                .width;
            let cut = width > bounds.size.width + px(0.5);
            if TRUNCATED.with(|t| t.borrow_mut().insert(key.clone(), cut)) != Some(cut) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
