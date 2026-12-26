//! A download source in Settings' Downloads tab (name, its download option
//! count, status, URL field and the Remove button).

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
    relative,
};
use hydra_bp_nav::FocusOverrides;

use super::button::{Button, Size, Variant};
use crate::big_picture::nav::Handler;
use crate::big_picture::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Default,
    Success,
    Error,
}

pub struct DownloadSourceCard {
    pub name: SharedString,
    pub count_label: SharedString,
    pub status_label: SharedString,
    pub status_tone: StatusTone,
    pub url: SharedString,
    pub remove_focus_id: String,
    pub remove_overrides: Option<FocusOverrides>,
    pub remove_disabled: bool,
    pub on_remove: Handler,
}

impl DownloadSourceCard {
    pub fn render(self, window: &mut Window) -> AnyElement {
        // .download-source-card__count / __status / __field-label: 14px, 1.4
        let small = |text: SharedString, color: gpui::Rgba| {
            div()
                .text_color(color)
                .text_size(px(super::copy_size::note(14.)))
                .line_height(relative(1.4))
                .child(text)
        };
        let status_color = match self.status_tone {
            StatusTone::Error => theme::error(),
            StatusTone::Default | StatusTone::Success => theme::text_secondary(),
        };
        let mut remove = Button::new(self.remove_focus_id, "Remove")
            .variant(Variant::Secondary)
            .size(Size::Small)
            .icon("minus-circle-bold", 22.)
            .disabled(self.remove_disabled)
            .on_click(self.on_remove)
            // .download-source-card__remove-button
            .min_width(176.);
        remove.radius = Some(theme::spacing(2.));
        if let Some(overrides) = self.remove_overrides {
            remove = remove.navigation_overrides(overrides);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(5.)))
            .w_full()
            .p(px(theme::spacing(4.)))
            .border_1()
            .border_color(theme::secondary_border())
            .rounded(px(theme::spacing(3.)))
            .bg(theme::surface())
            .child(
                // __header
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(theme::spacing(4.)))
                    .child(
                        // __copy
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(1.5)))
                            .min_w_0()
                            .child(
                                // __title: 18px, 500, line-height 1.2
                                div()
                                    .text_color(theme::text())
                                    .text_size(px(super::copy_size::label(18.)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .line_height(relative(1.2))
                                    .child(self.name),
                            )
                            .child(small(self.count_label, theme::text_secondary())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_right()
                            .child(small(self.status_label, status_color)),
                    ),
            )
            .child(
                // __field-row
                div()
                    .flex()
                    .items_end()
                    .gap(px(theme::spacing(2.)))
                    .w_full()
                    .child(
                        // __field
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(2.)))
                            .child(small("Download source URL".into(), theme::text_secondary()))
                            .child(
                                // __field-value
                                div()
                                    .flex()
                                    .items_center()
                                    .min_h(px(super::copy_size::field(40.)))
                                    .w_full()
                                    .min_w_0()
                                    .px(px(theme::spacing(3.)))
                                    .border_1()
                                    .border_color(theme::secondary_border())
                                    .rounded(px(theme::spacing(2.)))
                                    .bg(theme::background())
                                    .text_color(theme::text())
                                    .text_size(px(super::copy_size::label(14.)))
                                    .line_height(relative(1.4))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(self.url),
                            ),
                    )
                    .child(remove.render(window)),
            )
            .into_any_element()
    }
}
