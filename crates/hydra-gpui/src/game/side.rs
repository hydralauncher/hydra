//! The sidebar sections: achievements, stats, HowLongToBeat, controller
//! support, requirements and languages, collapsible with the 400ms
//! cubic-bezier(0, 1, 0, 1) height animation and the 200ms chevron turn.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Transformation, canvas, div,
    millis, prelude::*, px, radians, svg,
};

use super::widgets::skeleton;
use super::{GamePage, rich};
use crate::assets::icon;
use crate::nav::NavEvent;
use crate::theme::{self, Tween, black, ease, hex, white};

thread_local! {
    static HEIGHTS: std::cell::RefCell<std::collections::HashMap<&'static str, Rc<Cell<f32>>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn measured(key: &'static str) -> Rc<Cell<f32>> {
    HEIGHTS.with(|h| {
        h.borrow_mut()
            .entry(key)
            .or_insert_with(|| Rc::new(Cell::new(0.0)))
            .clone()
    })
}

/// What a section's header shows beside its title.
#[derive(Default)]
pub(super) struct HeaderExtras {
    /// Before the title.
    pub logo: Option<AnyElement>,
    /// After the title.
    pub chip: Option<AnyElement>,
}

impl GamePage {
    pub(super) fn section(
        &mut self,
        key: &'static str,
        title: SharedString,
        now: Instant,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.section_with(key, title, HeaderExtras::default(), now, content, cx)
    }

    /// [`Self::section`] with a logo or a chip in its header.
    pub(super) fn section_with(
        &mut self,
        key: &'static str,
        title: SharedString,
        extras: HeaderExtras,
        now: Instant,
        content: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (open, t) = self
            .sections
            .iter()
            .find(|s| s.0 == key)
            .map(|s| (s.1, s.2.value(now)))
            .unwrap_or((true, 1.0));
        let running = self.sections.iter().any(|s| s.0 == key && s.2.running(now));
        // the chevron turns 0.2s ease with the open state
        let chevron = self
            .section_chevrons
            .entry(key)
            .or_insert_with(|| Tween::new(if open { 1.0 } else { 0.0 }, 200.0, ease));
        let want = if open { 1.0 } else { 0.0 };
        if chevron.target() != want {
            chevron.set(want, now);
        }
        let turn = chevron.value(now);
        let height = measured(key);
        let full = height.get();
        let group: SharedString = format!("section-{key}").into();
        // aside.content-sidebar > div.sidebar-section
        div()
            .relative()
            .rounded(px(12.))
            .border_1()
            .border_color(white(0.05))
            .bg(hex(theme::BACKGROUND))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(12.)),
            ])
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::SIDEBAR_SECTION,
                    12.,
                )
            })
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .id(SharedString::from(format!("section-header-{key}")))
                    .group(group.clone())
                    .h(px(60.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    // GPUI clips overflow to a plain rectangle, so fills inside
                    // the rounded box carry the box's inner radius themselves
                    // (12px minus the 1px border).
                    .rounded_t(px(11.))
                    .when(!open && !running, |d| d.rounded_b(px(11.)))
                    .bg(white(0.0))
                    // div.sidebar-section__header
                    .relative()
                    .map(|d| {
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                                11.,
                            ),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                            crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                        )
                    })
                    .transitions(|t| {
                        crate::custom_theme::apply::eased(
                            t.bg(millis(200).with_easing(ease)),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                        )
                    })
                    .hover(|s| {
                        crate::custom_theme::apply::hover(
                            s.bg(white(0.1)),
                            crate::custom_theme::slot::SIDEBAR_SECTION_HEADER,
                        )
                    })
                    .cursor_pointer()
                    // the section's toggle, a button over the header
                    .map(crate::components::focus::keyboard_button)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(s) = this.sections.iter_mut().find(|s| s.0 == key) {
                            s.1 = !s.1;
                            s.2.set(if s.1 { 1.0 } else { 0.0 }, Instant::now());
                        }
                        cx.notify();
                    }))
                    // the press dims the chevron and the title only, not
                    // the header's hover fill
                    .child(
                        div()
                            .id(SharedString::from(format!("section-title-{key}")))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            // span.sidebar-section__button: its direction,
                            // alignment, width and padding
                            .map(|d| {
                                let slot = crate::custom_theme::slot::SIDEBAR_SECTION_BUTTON;
                                crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::surface(d, slot, 0.),
                                    slot,
                                    crate::custom_theme::apply::BoxProps {
                                        width: true,
                                        ..crate::custom_theme::apply::BoxProps::INNER
                                    },
                                )
                            })
                            .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                            .group_active(group.clone(), |s| s.opacity(theme::ACTIVE_OPACITY))
                            .child(
                                svg()
                                    .path(icon("chevron-down"))
                                    .size(px(16.))
                                    .text_color(hex(theme::MUTED))
                                    .with_transformation(Transformation::rotate(radians(
                                        std::f32::consts::PI * turn,
                                    ))),
                            )
                            .children(extras.logo)
                            .child(
                                div()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| {
                                        // the button's font, inherited
                                        let d = crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::SIDEBAR_SECTION_BUTTON,
                                        );
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::SIDEBAR_SECTION_TITLE,
                                        )
                                    })
                                    .child(title),
                            )
                            .children(extras.chip),
                    ),
            )
            .child(
                div()
                    .relative()
                    .rounded_b(px(11.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::SIDEBAR_SECTION_CONTENT,
                            11.,
                        )
                    })
                    .overflow_hidden()
                    .when(running || !open, |d| d.h(px(full * t)))
                    .child(
                        div().relative().child(content).child(
                            canvas(
                                move |b, _, _| height.set(f32::from(b.size.height)),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_sidebar(
        &mut self,
        now: Instant,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (sidebar_w, _, _) = self.widths();
        let started = self.skeleton_started;
        let mut sections: Vec<AnyElement> = Vec::new();
        if !self.loaded {
            let skeleton_section = |rows: AnyElement| {
                div()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(white(0.05))
                    .bg(hex(theme::BACKGROUND))
                    .overflow_hidden()
                    .child(
                        div()
                            .h(px(60.))
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(skeleton(Some(18.0), 18.0, 4.0, started))
                            .child(skeleton(Some(88.0), 18.0, 4.0, started)),
                    )
                    .child(div().bg(hex(theme::DARK_BACKGROUND)).child(rows))
                    .into_any_element()
            };
            sections.push(skeleton_section(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children([(80.0, 40.0), (70.0, 35.0), (60.0, 30.0)].map(|(a, b)| {
                        div()
                            .flex()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(skeleton(Some(14.0), 14.0, 4.0, started))
                                    .child(skeleton(Some(a), 14.0, 4.0, started)),
                            )
                            .child(skeleton(Some(b), 14.0, 4.0, started))
                    }))
                    .into_any_element(),
            ));
            sections.push(skeleton_section(
                div()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .children((0..4).map(|_| {
                        div()
                            .p(px(8.))
                            .flex()
                            .gap(px(16.))
                            .child(skeleton(Some(54.0), 54.0, 4.0, started))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .gap(px(4.))
                                    .child(skeleton(Some(120.0), 14.0, 4.0, started))
                                    .child(skeleton(Some(80.0), 12.0, 4.0, started)),
                            )
                    }))
                    .into_any_element(),
            ));
            return div()
                .w(px(sidebar_w))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(sections);
        }

        let _shared = self.shared.clone();
        let i18n = crate::app::i18n();
        let is_custom = self.route.shop == "custom";
        // ---- PC versions
        if let Some(section) = self.lazy_part("ports", |p| p.render_ports(now, cx)) {
            sections.push(section);
        }
        // ---- ProtonDB (Linux only)
        if !is_custom
            && crate::pages::catalogue::show_proton()
            && let Some(section) = self.lazy_part("protondb", |p| p.render_protondb(now, cx))
        {
            sections.push(section);
        }
        // ---- achievements (side_achievements.rs)
        if is_custom {
            // no shop to earn them in
        } else if !self.lazy.near("achievements") {
            sections.push(self.lazy.placeholder("achievements"));
        } else if let Some(section) = self.render_achievements(now, cx) {
            sections.push(self.lazy.track("achievements", section));
        }

        // ---- ranking
        if let Some(section) = self.lazy_part("ranking", |p| p.render_leaderboard(now, window, cx))
        {
            sections.push(section);
        }

        // ---- stats
        if !self.lazy.near("stats") {
            sections.push(self.lazy.placeholder("stats"));
        } else if let Some(stats) = &self.stats {
            let format = |v: f64| i18n.format_number(v.round());
            let rating = stats
                .rating
                .map(|r| format!("{r:.1}"))
                .unwrap_or_else(|| "…".into());
            let rows = [
                (
                    "download",
                    self.tr("game_details.download_count"),
                    format(stats.downloads),
                    false,
                ),
                (
                    "people",
                    self.tr("game_details.player_count"),
                    format(stats.players),
                    false,
                ),
                ("star", self.tr("game_details.rating_count"), rating, true),
            ];
            use crate::custom_theme::{apply, slot};
            // div.stats__section
            let content = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .map(|d| {
                    apply::boxed(
                        apply::surface(d, slot::STATS_SECTION, 0.),
                        slot::STATS_SECTION,
                        apply::BoxProps::INNER,
                    )
                })
                .children(rows.into_iter().map(|(glyph, label, value, star)| {
                    // div.stats__category
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .map(|d| {
                            apply::boxed(
                                apply::surface(d, slot::STATS_CATEGORY, 0.),
                                slot::STATS_CATEGORY,
                                apply::BoxProps::INNER,
                            )
                        })
                        .child(
                            // p.stats__category-title
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    svg().path(icon(glyph)).size(px(18.)).text_color(
                                        apply::icon_color(slot::STATS_CATEGORY_TITLE)
                                            .unwrap_or(hex(theme::MUTED)),
                                    ),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::BODY))
                                        .map(|d| apply::text(d, slot::STATS_CATEGORY_TITLE))
                                        .child(label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .when(star, |d| {
                                    d.child(
                                        svg()
                                            .path(icon("star-fill"))
                                            .size(px(16.))
                                            .text_color(hex(0xffffff)),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(px(if star {
                                            theme::SMALL_SIZE
                                        } else {
                                            theme::BODY_SIZE
                                        }))
                                        .when(star, |d| d.font_weight(FontWeight::MEDIUM))
                                        .text_color(if star {
                                            hex(theme::MUTED)
                                        } else {
                                            hex(theme::BODY)
                                        })
                                        .map(|d| apply::text(d, slot::STATS_CATEGORY_VALUE))
                                        .child(value),
                                ),
                        )
                }))
                .into_any_element();
            let section = self.section("stats", self.tr("game_details.stats"), now, content, cx);
            sections.push(self.lazy.track("stats", section));
        }

        // ---- Instant Gaming prices (side_prices.rs)
        if let Some(section) = self.lazy_part("prices", |p| p.render_prices(now, cx)) {
            sections.push(section);
        }

        // ---- screenshots
        if let Some(section) =
            self.lazy_part("screenshots", |p| p.render_screenshots(sidebar_w, now, cx))
        {
            sections.push(section);
        }

        // ---- LaunchBox details (classics; launchbox_details.rs)
        if let Some(section) = self.lazy_part("launchbox", |p| p.render_launchbox_details(now, cx))
        {
            sections.push(section);
        }

        // ---- HowLongToBeat
        if !self.lazy.near("hltb") {
            sections.push(self.lazy.placeholder("hltb"));
        } else {
            match &self.hltb {
                None if is_custom => {}
                None => {
                    let content = div()
                        .p(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .children((0..3).map(|_| skeleton(None, 80.0, 4.0, started)))
                        .into_any_element();
                    let section = self.section("hltb", "HowLongToBeat".into(), now, content, cx);
                    sections.push(self.lazy.track("hltb", section));
                }
                Some(list) if !list.is_empty() => {
                    let rows: Vec<_> = list
                        .iter()
                        .map(|c| {
                            // li.how-long-to-beat__category
                            div()
                                .relative()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(theme::border())
                                .bg(gpui::linear_gradient(
                                    90.0,
                                    gpui::linear_color_stop(white(0.0), 0.2),
                                    gpui::linear_color_stop(white(0.02), 1.0),
                                ))
                                .px(px(17.))
                                .py(px(9.))
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .map(|d| {
                                    crate::custom_theme::apply::surface(
                                        d,
                                        crate::custom_theme::slot::HLTB_CATEGORY,
                                        4.,
                                    )
                                })
                                .map(|d| {
                                    crate::custom_theme::apply::boxed(
                                        d,
                                        crate::custom_theme::slot::HLTB_CATEGORY,
                                        crate::custom_theme::apply::BoxProps::INNER,
                                    )
                                })
                                // p.how-long-to-beat__category-label--bold
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                        .map(|d| {
                                            crate::custom_theme::apply::text(
                                                d,
                                                crate::custom_theme::slot::HLTB_CATEGORY_LABEL_BOLD,
                                            )
                                        })
                                        .child(c.title.clone()),
                                )
                                // p.how-long-to-beat__category-label
                                .child(
                                    div()
                                        .text_color(hex(theme::MUTED))
                                        .map(|d| {
                                            crate::custom_theme::apply::text(
                                                d,
                                                crate::custom_theme::slot::HLTB_CATEGORY_LABEL,
                                            )
                                        })
                                        .child(c.duration.clone()),
                                )
                                .when(!c.accuracy.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::BODY))
                                            // small
                                            .map(|d| {
                                                crate::custom_theme::apply::text(
                                                    d,
                                                    crate::custom_theme::slot::CONTENT_SMALL,
                                                )
                                            })
                                            .child(i18n.t_with(
                                                "game_details.accuracy",
                                                &[("accuracy", c.accuracy.clone().into())],
                                            )),
                                    )
                                })
                        })
                        .collect();
                    let content = div()
                        .p(px(16.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .children(rows)
                        .into_any_element();
                    let section = self.section("hltb", "HowLongToBeat".into(), now, content, cx);
                    sections.push(self.lazy.track("hltb", section));
                }
                _ => {}
            }
        }

        // ---- controller support
        if !self.lazy.near("controller") {
            sections.push(self.lazy.placeholder("controller"));
        } else if self.controller != "none" {
            let full = self.controller == "full";
            let content = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .pb(px(4.))
                        .child(
                            svg()
                                .path(icon("xbox"))
                                .size(px(36.))
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            svg()
                                .path(icon("playstation"))
                                .w(px(47.))
                                .h(px(36.))
                                .text_color(hex(theme::BODY)),
                        ),
                )
                // the badge: 4px 16px, uppercase, the success / warning color
                // on 15% of it
                .child({
                    let color = if full { theme::SUCCESS } else { theme::WARNING };
                    let (r, g, b) = ((color >> 16) as u8, (color >> 8) as u8, color as u8);
                    div()
                        .px(px(16.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(theme::rgba8(r, g, b, 0.15))
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(gpui::relative(1.2))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(color))
                        .child(
                            self.tr(if full {
                                "game_details.controller_support_full_label"
                            } else {
                                "game_details.controller_support_partial_label"
                            })
                            .to_uppercase(),
                        )
                })
                // the description: 4px more, at most 280px, centered, 1.45
                .child(
                    div()
                        .mt(px(4.))
                        .max_w(px(280.))
                        .text_center()
                        .line_height(gpui::relative(1.45))
                        .text_color(hex(theme::BODY))
                        .child(self.tr(if full {
                            "game_details.controller_support_full_description"
                        } else {
                            "game_details.controller_support_partial_description"
                        })),
                )
                .into_any_element();
            let section = self.section(
                "controller",
                self.tr("game_details.controller_support"),
                now,
                content,
                cx,
            );
            sections.push(self.lazy.track("controller", section));
        }

        // ---- requirements
        if !self.lazy.near("requirements") {
            sections.push(self.lazy.placeholder("requirements"));
        } else if self.details.is_some() && self.route.shop != "launchbox" && !is_custom {
            let recommended = self.requirements_recommended;
            let which = if recommended { 1 } else { 0 };
            let lines: Vec<AnyElement> = self.requirements[which]
                .iter()
                .map(|line| match line {
                    rich::Line::Paragraph(r) => {
                        div().pb(px(8.)).child(r.element()).into_any_element()
                    }
                    rich::Line::Bullet(r) => div()
                        .flex()
                        .gap(px(8.))
                        .child("•")
                        .child(div().flex_1().min_w_0().child(r.element()))
                        .into_any_element(),
                })
                .collect();
            let tab = |id: &'static str,
                       label: SharedString,
                       active: bool,
                       value: bool,
                       cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .flex_1()
                    .h(px(40.))
                    .border_1()
                    .border_color(if active { white(0.0) } else { theme::border() })
                    .bg(if active {
                        hex(theme::MUTED)
                    } else {
                        white(0.0)
                    })
                    .map(|d| {
                        let slot = if active {
                            crate::custom_theme::slot::REQUIREMENT_BUTTON_ACTIVE
                        } else {
                            crate::custom_theme::slot::REQUIREMENT_BUTTON
                        };
                        crate::custom_theme::apply::boxed(
                            crate::custom_theme::apply::text(
                                crate::custom_theme::apply::surface(d, slot, 0.),
                                slot,
                            ),
                            slot,
                            crate::custom_theme::apply::BoxProps::INNER_HEIGHT,
                        )
                    })
                    .transitions(|t| {
                        crate::custom_theme::apply::eased(
                            t.bg(millis(200).with_easing(ease)),
                            if active {
                                crate::custom_theme::slot::REQUIREMENT_BUTTON_ACTIVE
                            } else {
                                crate::custom_theme::slot::REQUIREMENT_BUTTON
                            },
                        )
                    })
                    .map(|d| {
                        if active {
                            crate::custom_theme::apply::with_hover(
                                d,
                                crate::custom_theme::slot::REQUIREMENT_BUTTON_ACTIVE,
                            )
                        } else {
                            d.hover(|s| {
                                crate::custom_theme::apply::hover(
                                    s.bg(white(0.1)),
                                    crate::custom_theme::slot::REQUIREMENT_BUTTON,
                                )
                            })
                        }
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(if active {
                        hex(0x000000)
                    } else {
                        hex(theme::MUTED)
                    })
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            if active {
                                crate::custom_theme::slot::REQUIREMENT_BUTTON_ACTIVE
                            } else {
                                crate::custom_theme::slot::REQUIREMENT_BUTTON
                            },
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.requirements_recommended = value;
                        cx.notify();
                    }))
                    .child(label)
            };
            let content = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .child(tab(
                            "req-min",
                            self.tr("game_details.minimum"),
                            !recommended,
                            false,
                            cx,
                        ))
                        .child(tab(
                            "req-rec",
                            self.tr("game_details.recommended"),
                            recommended,
                            true,
                            cx,
                        )),
                )
                // div.requirement__details
                .child(
                    div()
                        .relative()
                        .p(px(16.))
                        .text_size(px(theme::BODY_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::BODY))
                        .map(|d| {
                            crate::custom_theme::apply::surface(
                                d,
                                crate::custom_theme::slot::REQUIREMENT_DETAILS,
                                0.,
                            )
                        })
                        .map(|d| {
                            crate::custom_theme::apply::boxed(
                                d,
                                crate::custom_theme::slot::REQUIREMENT_DETAILS,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .children(lines),
                )
                .into_any_element();
            let section = self.section(
                "requirements",
                self.tr("game_details.requirements"),
                now,
                content,
                cx,
            );
            sections.push(self.lazy.track("requirements", section));
        }

        // ---- languages
        if !self.lazy.near("language") {
            sections.push(self.lazy.placeholder("language"));
        } else if !self.languages.is_empty() {
            let header = |label: SharedString, flex: bool| {
                div()
                    .h(px(40.))
                    .when(flex, |d| d.flex_1())
                    .when(!flex, |d| d.w(px(60.)).flex_none())
                    .flex()
                    .items_center()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(label)
            };
            let count = self.languages.len();
            let rows: Vec<_> = self
                .languages
                .iter()
                .enumerate()
                .map(|(i, (name, audio))| {
                    div()
                        .id(("language", i))
                        .h(px(44.))
                        .pl(px(20.))
                        .flex()
                        .items_center()
                        .bg(white(0.0))
                        .transitions(|t| t.bg(millis(200).with_easing(ease)))
                        .hover(|s| s.bg(white(0.03)))
                        .when(i + 1 < count, |d| d.border_b_1().border_color(white(0.05)))
                        .when(i + 1 == count, |d| d.rounded_b(px(11.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::BODY))
                                .child(name.clone()),
                        )
                        .child(
                            div().w(px(60.)).pl(px(20.)).child(
                                svg()
                                    .path(icon("check"))
                                    .size(px(14.))
                                    .text_color(hex(theme::BODY)),
                            ),
                        )
                        .child(
                            div().w(px(60.)).pl(px(20.)).child(
                                svg()
                                    .path(icon(if *audio { "check" } else { "x" }))
                                    .size(px(14.))
                                    .text_color(hex(theme::BODY)),
                            ),
                        )
                })
                .collect();
            let content = div()
                .bg(white(0.02))
                .flex()
                .flex_col()
                .child(
                    div()
                        .pl(px(20.))
                        .bg(white(0.05))
                        .border_b_1()
                        .border_color(theme::border())
                        .flex()
                        .child(header(self.tr("game_details.language"), true))
                        .child(header(self.tr("game_details.caption"), false))
                        .child(header(self.tr("game_details.audio"), false)),
                )
                .children(rows)
                .into_any_element();
            let section = self.section(
                "language",
                self.tr("game_details.language"),
                now,
                content,
                cx,
            );
            sections.push(self.lazy.track("language", section));
        }

        // aside.content-sidebar
        div()
            .relative()
            .w(px(sidebar_w))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::CONTENT_SIDEBAR,
                    0.,
                )
            })
            .children(sections)
    }
}

impl GamePage {
    /// The screenshots box, created (its feeds asked) on first use: None
    /// while the SCREENSHOTS flag is off.
    pub(super) fn screenshots_entity(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Entity<crate::screenshot_ui::GameBox>> {
        if !crate::screenshot_ui::enabled() || self.route.object_id.is_empty() {
            return None;
        }
        if let Some(entity) = &self.screenshots_box {
            return Some(entity.clone());
        }
        let game = (self.route.shop.clone(), self.route.object_id.clone());
        let entity = cx.new(|cx| crate::screenshot_ui::GameBox::new(game.clone(), game, cx));
        cx.observe(&entity, |_, _, cx| cx.notify()).detach();
        self.screenshots_box = Some(entity.clone());
        Some(entity)
    }

    /// The screenshots section: the SCREENSHOTS flag (read when drawn: the
    /// flags may land later), the library game for my screenshots and the
    /// catalogue game for the community's (the same game here).
    fn render_screenshots(
        &mut self,
        sidebar_w: f32,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entity = self.screenshots_entity(cx)?;
        let title = entity.update(cx, |b, cx| b.prepare(sidebar_w, cx));
        let content = div().child(entity).into_any_element();
        Some(self.section("screenshots", title, now, content, cx))
    }

    /// The ProtonDB section: the tier badge, the Deck verdict and the score,
    /// with a link to protondb.com; skeleton rows while loading; nothing when
    /// the API has no data for the game.
    fn render_protondb(&mut self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        let started = self.skeleton_started;
        let title = |glyph: &'static str, text: SharedString| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(
                    svg()
                        .path(icon(glyph))
                        .size(px(18.))
                        .flex_none()
                        .text_color(hex(0xffffff)),
                )
                .child(text)
                .into_any_element()
        };
        let row = |left: AnyElement, right: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.))
                .child(left)
                .child(right)
                .into_any_element()
        };
        let content = match self.protondb.clone() {
            Some(None) => return None,
            None => div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children((0..3).map(|_| {
                    row(
                        skeleton(Some(88.0), 14.0, 4.0, started).into_any_element(),
                        skeleton(Some(64.0), 24.0, 4.0, started).into_any_element(),
                    )
                }))
                .child(
                    div()
                        .mt(px(8.))
                        .child(skeleton(Some(142.0), 14.0, 4.0, started)),
                )
                .into_any_element(),
            Some(Some(data)) => {
                let tier = data.tier.as_deref().map(|t| t.trim().to_lowercase());
                let known = matches!(
                    tier.as_deref(),
                    Some("borked" | "bronze" | "silver" | "gold" | "platinum")
                );
                let tier_label: SharedString = match tier.as_deref() {
                    Some(t) if known => self.tr(&format!("game_details.protondb_tier_{t}")),
                    _ => "-".into(),
                };
                // the tier badge's colors
                let (badge_bg, badge_fg) = match tier.as_deref() {
                    Some("gold") => (0xcfb53b, 0x0a0a0a),
                    Some("silver") => (0xa6a6a6, 0x0a0a0a),
                    Some("bronze") => (0xcd7f32, 0xffffff),
                    Some("borked") => (0xd72626, 0xffffff),
                    _ => (0xb4c7dc, 0x0a0a0a),
                };
                let deck_key = match data.deck.as_deref() {
                    Some("verified") => "game_details.deck_verified",
                    Some("playable") => "game_details.deck_playable",
                    Some("unsupported") => "game_details.deck_unsupported",
                    _ => "game_details.deck_unknown",
                };
                let score: SharedString = data
                    .score
                    .map(|s| format!("{}%", (s * 100.0).round() as i64))
                    .unwrap_or_else(|| "-".into())
                    .into();
                let value = |text: SharedString| {
                    div()
                        .text_color(hex(theme::MUTED))
                        .child(text)
                        .into_any_element()
                };
                let url = format!("https://www.protondb.com/app/{}", self.route.object_id);
                div()
                    .p(px(16.))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(row(
                                title("protondb-logo", self.tr("game_details.protondb_tier")),
                                div()
                                    .px(px(8.))
                                    .py(px(4.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(black(0.25))
                                    .bg(hex(badge_bg))
                                    .shadow(vec![
                                        BoxShadow::new(px(0.), px(2.), black(0.28))
                                            .blur_radius(px(4.)),
                                    ])
                                    .text_size(px(theme::SMALL_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .line_height(gpui::relative(1.25))
                                    .whitespace_nowrap()
                                    .text_color(hex(badge_fg))
                                    .child(tier_label)
                                    .into_any_element(),
                            ))
                            .child(row(
                                title(
                                    "steam-deck-logo",
                                    self.tr("game_details.deck_compatibility"),
                                ),
                                value(self.tr(deck_key)),
                            ))
                            .child(row(
                                title("star", self.tr("game_details.protondb_score")),
                                value(score),
                            )),
                    )
                    .child(
                        div()
                            .id("protondb-link")
                            .mt(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .cursor_pointer()
                            .text_color(hex(theme::BODY))
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CONTENT_LINK,
                                )
                            })
                            .hover(|s| {
                                crate::custom_theme::apply::hover(
                                    s.underline(),
                                    crate::custom_theme::slot::CONTENT_LINK,
                                )
                            })
                            .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                            .child(self.tr("game_details.view_on_protondb"))
                            .child(
                                svg()
                                    .path(icon("link-external-12"))
                                    .size(px(12.))
                                    .text_color(
                                        crate::custom_theme::apply::icon_color(
                                            crate::custom_theme::slot::CONTENT_LINK,
                                        )
                                        .unwrap_or(hex(theme::BODY)),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
        };
        Some(self.section("protondb", self.tr("catalogue.protondb"), now, content, cx))
    }

    /// GET /games/launchbox/:id/recompilations (classics only).
    pub(super) fn fetch_ports(&mut self, cx: &mut Context<Self>) {
        if self.route.shop != "launchbox" {
            return;
        }
        let api = crate::app::api();
        let object_id = self.route.object_id.clone();
        let weak = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "game-ports",
            move || match api.get(
                &format!("/games/launchbox/{object_id}/recompilations"),
                &[],
                hydra_core::api::Options::public(),
            ) {
                Ok(serde_json::Value::Array(items)) => items,
                _ => Vec::new(),
            },
            move |list, cx| {
                let _ = weak.update(cx, |page, cx| {
                    crate::pages::recompilation::preload_ports(&page.route.object_id, &list, cx);
                    page.ports = list;
                    page.check_port_tip(cx);
                    cx.notify();
                });
            },
        );
    }

    /// The PC versions section: a row per port (icon, name, tested medal and
    /// author) opening its project page.
    fn render_ports(&mut self, now: Instant, cx: &mut Context<Self>) -> Option<AnyElement> {
        // the RECOMPILATIONS flag, read when drawn (the flags may land later)
        if self.ports.is_empty() || !crate::services::features::enabled("RECOMPILATIONS") {
            return None;
        }
        let text = |v: &serde_json::Value, k: &str| {
            v.get(k)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let object_id = self.route.object_id.clone();
        let ports = self.ports.clone();
        let rows: Vec<AnyElement> = ports
            .iter()
            .map(|port| {
                let slug = text(port, "slug");
                let level = port
                    .pointer("/tested/level")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("untested")
                    .to_string();
                let key = format!("port:{slug}");
                let icon_url = text(port, "iconUrl");
                let has_icon = !icon_url.is_empty();
                if has_icon {
                    // drawn inside the 1px border
                    self.images
                        .request(&key, &icon_url, super::Recipe::Fill(52, 52));
                }
                let picture = self.images.get(&key).map(|i| i.image.clone());
                let meta = format!(
                    "{} · {}",
                    crate::app::tr(&format!("recompilation.tested_level_short_{level}")),
                    text(port, "author")
                );
                let path = format!(
                    "/recompilation/{}/{}",
                    crate::nav::encode(&object_id),
                    crate::nav::encode(&slug)
                );
                div()
                    .id(SharedString::from(key))
                    .p(px(8.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .cursor_pointer()
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(100).with_easing(ease)))
                    .hover(|s| s.bg(white(0.15)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavEvent::Navigate(path.clone().into()))
                    }))
                    // list__item-image: the icon on a light backdrop (0.14)
                    // with a 1px border (0.08), so dark transparent icons
                    // stand out; a plain box without one
                    .child(
                        div()
                            .size(px(54.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .map(|d| {
                                if has_icon {
                                    d.bg(white(0.14))
                                        .border_1()
                                        .border_color(white(0.08))
                                        .children(picture.map(|image| {
                                            gpui::img(image).rounded(px(3.)).size_full()
                                        }))
                                } else {
                                    d.bg(white(0.06))
                                }
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::BODY_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .child(text(port, "name")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(crate::pages::recompilation::tested_medal(&level, 12.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::MUTED))
                                            .child(meta),
                                    ),
                            ),
                    )
                    .child(
                        svg()
                            .path(icon("chevron-right"))
                            .size(px(16.))
                            .flex_none()
                            .text_color(hex(theme::MUTED))
                            .opacity(0.6),
                    )
                    .into_any_element()
            })
            .collect();
        let content = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(rows)
            .into_any_element();
        let title = crate::app::tr("recompilation.pc_versions");
        let section = self.section("pcversions", title, now, content, cx);
        // the first-visit tip around the section
        Some(match self.port_tip_layer(now, cx) {
            Some(layer) => div()
                .relative()
                .child(section)
                .child(layer)
                .into_any_element(),
            None => section,
        })
    }
}
