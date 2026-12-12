use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px,
};

use super::BoundsCell;
use crate::theme::{self, Tween, hex};

pub(super) type TabClick<V> = Rc<dyn Fn(&mut V, usize, &mut Context<V>)>;

fn tab_curve(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.9, 0.3, 1.0, t)
}

#[derive(Clone, Copy)]
pub(super) struct TabSlots {
    pub id: &'static str,
    pub tab: &'static str,
    pub active: &'static str,
    pub underline: &'static str,
}

pub(super) const PAGE_TAB_SLOTS: TabSlots = TabSlots {
    id: "profile-tab",
    tab: crate::custom_theme::slot::PROFILE_TAB,
    active: crate::custom_theme::slot::PROFILE_TAB_ACTIVE,
    underline: crate::custom_theme::slot::PROFILE_TAB_UNDERLINE,
};

pub(super) const EDIT_TAB_SLOTS: TabSlots = TabSlots {
    id: "edit-profile-tab",
    tab: crate::custom_theme::slot::EDIT_PROFILE_TAB,
    active: crate::custom_theme::slot::EDIT_PROFILE_TAB_ACTIVE,
    underline: crate::custom_theme::slot::EDIT_PROFILE_TAB_UNDERLINE,
};

pub(super) struct TabItem {
    pub label: SharedString,
    pub count: i64,
    pub active: bool,
}

pub(super) struct TabStrip {
    x: Tween,
    w: Tween,
    bounds: Vec<BoundsCell>,
}

impl Default for TabStrip {
    fn default() -> Self {
        TabStrip {
            x: Tween::new(0.0, 350.0, tab_curve),
            w: Tween::new(0.0, 350.0, tab_curve),
            bounds: Vec::new(),
        }
    }
}

impl TabStrip {
    pub(super) fn render<V: 'static>(
        &mut self,
        slots: TabSlots,
        items: Vec<TabItem>,
        now: Instant,
        window: &mut Window,
        on_click: TabClick<V>,
        cx: &mut Context<V>,
    ) -> AnyElement {
        while self.bounds.len() < items.len() {
            self.bounds.push(BoundsCell::default());
        }
        let active = items.iter().position(|item| item.active).unwrap_or(0);
        if let Some(b) = self.bounds[active].get() {
            let parent = self.bounds[0]
                .get()
                .map(|b| f32::from(b.origin.x))
                .unwrap_or(0.0);
            let x = f32::from(b.origin.x) - parent;
            let w = f32::from(b.size.width);
            if self.w.target() == 0.0 {
                self.x.jump(x);
                self.w.jump(w);
            } else {
                self.x.set(x, now);
                self.w.set(w, now);
            }
        }
        if self.x.running(now) || self.w.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let (ix, iw) = (self.x.value(now), self.w.value(now));
        // the row stays inside its column (a narrow window used to push the
        // last tab under the rail)
        div()
            .relative()
            .h(px(36.))
            .overflow_hidden()
            .border_b_1()
            .border_color(theme::white(0.1))
            .child(
                div()
                    .h(px(35.))
                    .flex()
                    .gap(px(8.))
                    .children(items.into_iter().enumerate().map(
                        |(
                            i,
                            TabItem {
                                label,
                                count,
                                active,
                            },
                        )| {
                            let cell = self.bounds[i].clone();
                            let on_click = on_click.clone();
                            div()
                                .id((slots.id, i))
                                .map(crate::components::focus::keyboard_button)
                                .relative()
                                .h_full()
                                .px(px(16.))
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .cursor_pointer()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if active {
                                    hex(theme::MUTED)
                                } else {
                                    hex(theme::SUBTLE)
                                })
                                // button.profile-content__tab {--active}
                                .map(|d| {
                                    let slot = if active { slots.active } else { slots.tab };
                                    crate::custom_theme::apply::text(
                                        crate::custom_theme::apply::surface(d, slot, 0.),
                                        slot,
                                    )
                                })
                                .transitions(|t| {
                                    crate::custom_theme::apply::eased(
                                        t.text_color(gpui::MotionDurationExt::with_easing(
                                            gpui::millis(200),
                                            theme::ease,
                                        )),
                                        slots.tab,
                                    )
                                })
                                .when(!active, |d| {
                                    d.hover(|s| {
                                        crate::custom_theme::apply::hover(
                                            s.text_color(hex(theme::BODY)),
                                            slots.tab,
                                        )
                                    })
                                })
                                .on_click(cx.listener(move |view, _, _, cx| on_click(view, i, cx)))
                                .child(label)
                                .when(count > 0, |d| {
                                    // __tab-badge: weight 600, line-height 1
                                    d.child(
                                        div()
                                            .h(px(18.))
                                            .min_w(px(18.))
                                            .px(px(4.))
                                            .rounded_full()
                                            .bg(theme::white(0.15))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(theme::TINY_SIZE))
                                            .line_height(gpui::relative(1.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::white(0.9))
                                            .child(count.to_string()),
                                    )
                                })
                                .child(
                                    canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                                        .absolute()
                                        .inset_0(),
                                )
                        },
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(33.))
                    .left(px(ix))
                    .w(px(iw))
                    .h(px(2.))
                    .bg(hex(0xffffff))
                    // div.profile-content__tab-underline (its width follows
                    // the active tab)
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(d, slots.underline, 0.),
                            slots.underline,
                            crate::custom_theme::apply::BoxProps {
                                height: true,
                                ..Default::default()
                            },
                        )
                    }),
            )
            .into_any_element()
    }
}
