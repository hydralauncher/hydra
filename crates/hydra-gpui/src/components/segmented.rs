use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, millis, prelude::*, px,
};

const SELECTION_MS: u64 = 200;

use crate::theme::{self, ease, hex, white};

pub fn segmented<T: 'static>(
    id: &'static str,
    options: Vec<(SharedString, AnyElement)>,
    value: &str,
    on_change: impl Fn(&mut T, &str, &mut Context<T>) + Clone + 'static,
    cx: &mut Context<T>,
) -> Div {
    let items = options
        .into_iter()
        .enumerate()
        .map(|(i, (option, content))| {
            let selected = option.as_ref() == value;
            let on_change = on_change.clone();
            div()
                .id((id, i))
                .h(px(28.))
                .px(px(12.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .cursor_pointer()
                .bg(if selected { hex(0x262626) } else { white(0.0) })
                .transitions(|t| {
                    t.bg(millis(SELECTION_MS).with_easing(ease))
                        .text_color(millis(SELECTION_MS).with_easing(ease))
                })
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .text_color(if selected {
                    hex(theme::MUTED)
                } else {
                    hex(theme::BODY)
                })
                .when(!selected, |d| d.hover(|s| s.text_color(hex(theme::MUTED))))
                .on_click(cx.listener(move |page, _, _, cx| {
                    if !selected {
                        on_change(page, &option, cx);
                    }
                }))
                .child(content)
        });
    div()
        .h(px(34.))
        .p(px(2.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .flex()
        .items_center()
        .gap(px(2.))
        .children(items)
}
