//! An accordion: a header button (label, optional hint, the caret) over a
//! body that opens and closes.
//!
//! Motion: the body's height (0 to auto) and `scaleY` (0 to 1, from its
//! top) ease in and out over 200ms; an accordion mounted open starts open.
//! The caret turns from 180deg (closed) to 0 and moves 1px down over 200ms,
//! ease-out. The header's corner radius changes at once.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    AnyElement, ElementTransform, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, relative,
};
use hydra_bp_nav::FocusOverrides;

use super::typography::{Variant, typography};
use super::{fx, icon};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;

thread_local! {
    /// Whether each accordion is open, by key.
    static OPEN: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
}

pub struct Accordion {
    /// Unique per accordion on screen (its state's key).
    pub key: String,
    pub title: SharedString,
    pub hint: Option<SharedString>,
    /// The initial state.
    pub open: bool,
    pub focus_id: Option<String>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub width: f32,
    pub content: AnyElement,
}

/// `text-transform: capitalize`
fn capitalize(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Accordion {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let key = self.key.clone();
        let is_open = OPEN.with(|o| *o.borrow_mut().entry(key.clone()).or_insert(self.open));
        let level = fx::level(
            &format!("{key}-open"),
            is_open,
            200.,
            crate::theme::ease_in_out,
            window,
        );
        let caret = fx::level(
            &format!("{key}-caret"),
            is_open,
            200.,
            crate::big_picture::motion::ease_out,
            window,
        );
        let label = capitalize(&self.title);
        let toggle_key = key.clone();
        let toggle = Handler::new(move |window, _| {
            OPEN.with(|o| {
                let mut o = o.borrow_mut();
                let open = o.entry(toggle_key.clone()).or_insert(false);
                *open = !*open;
            });
            window.refresh();
        });
        let focus_visible = self.focus_id.as_deref().is_some_and(nav::is_focus_visible);
        let header = div()
            .id(SharedString::from(format!("{key}-header")))
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .py(px(theme::spacing(2.)))
            .px(px(theme::spacing(4.)))
            .bg(theme::secondary())
            .text_color(theme::text())
            .rounded_tl(px(theme::spacing(2.)))
            .rounded_tr(px(theme::spacing(2.)))
            .rounded_bl(px(if is_open {
                theme::SPACING_UNIT
            } else {
                theme::spacing(2.)
            }))
            .rounded_br(px(if is_open {
                theme::SPACING_UNIT
            } else {
                theme::spacing(2.)
            }))
            .when(nav::pointer_events(), |d| d.cursor_pointer())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(2.)))
                    .child(typography(Variant::Label, label.clone())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(2.)))
                    .text_color(theme::text_secondary())
                    .children(self.hint.map(|hint| typography(Variant::Label, hint)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .transform(
                                ElementTransform::translate(px(0.), px(caret))
                                    .then_rotate_degrees(180. * (1. - caret)),
                            )
                            .child(icon("caret-up", 18., theme::text_secondary())),
                    ),
            )
            .when(focus_visible, |d| {
                d.child(super::outline(2., 2., theme::spacing(2.), theme::primary()))
            });
        // a FocusItem with `focus_id`; else a plain button (declared hidden so
        // the test script can press it by its text)
        let item = match &self.focus_id {
            Some(id) => {
                let mut item = FocusItem::new(id.clone()).label(label.clone());
                if let Some(overrides) = self.navigation_overrides {
                    item = item.navigation_overrides(overrides);
                }
                item
            }
            None => FocusItem::new(format!("accordion-{key}"))
                .label(label)
                .focusable(false),
        };
        let header = item.on_click(toggle).wrap(header);

        let body = (level > 0.).then(|| {
            let probe_key = format!("{key}-content");
            let natural = fx::bounds(&probe_key).map(|b| f32::from(b.size.height));
            let content = div()
                .relative()
                .flex()
                .flex_col()
                .items_start()
                .w_full()
                .p(px(theme::spacing(4.)))
                .bg(theme::secondary())
                .rounded_tl(px(theme::SPACING_UNIT))
                .rounded_tr(px(theme::SPACING_UNIT))
                .rounded_bl(px(theme::spacing(2.)))
                .rounded_br(px(theme::spacing(2.)))
                .child(fx::probe(probe_key))
                .child(self.content);
            div()
                .w_full()
                .overflow_hidden()
                .when_some(natural.filter(|_| level < 1.), |d, h| d.h(px(h * level)))
                .transform(ElementTransform::scale_xy(1., level).origin(relative(0.5), px(0.)))
                .child(content)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(theme::SPACING_UNIT))
            .w(px(self.width))
            .child(header)
            .children(body)
            .into_any_element()
    }
}
