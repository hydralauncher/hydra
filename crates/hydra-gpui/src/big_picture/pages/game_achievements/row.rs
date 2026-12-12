//! An achievement row or a set header: one entry of the virtual list,
//! placed at its `top` in the list.

use gpui::{
    AnyElement, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Window, div, img, prelude::*, px,
};
use hydra_bp_data::achievement_list::{self as list};
use hydra_bp_nav::FocusOverrides;
use hydra_core::achievements::{Achievement, AchievementSet};

use super::super::library::art::{self, Made};
use super::super::library::hero::tight_line;
use crate::big_picture::components::tooltip::{Position, Tooltip};
use crate::big_picture::components::{css_shadow, exact, icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

/// An achievement row's id.
pub fn row_id(key: &str) -> String {
    format!("achievement-row-{key}")
}

/// A set header's id.
pub fn set_id(key: &str) -> String {
    format!("achievement-set-{key}")
}

pub struct Row<'a> {
    pub achievement: &'a Achievement,
    pub concealed: bool,
    /// `--revealed` while its keyframes run: how far they are (eased).
    pub reveal: Option<f32>,
    pub show_points: bool,
    pub order: usize,
    pub overrides: Option<FocusOverrides>,
    /// The entry's start from the list's top.
    pub top: f32,
    pub language: &'a str,
    pub on_reveal: Option<Handler>,
    pub on_souvenir: Option<Handler>,
}

/// `.game-achievements-row__icon` (56px, 8px corners, `0 4px 4px` shadow;
/// a locked one is grayscale at 0.55) or the concealed dashed box.
fn row_icon(achievement: &Achievement, concealed: bool, scale: f32) -> gpui::Div {
    let px56 = (56. * scale).round() as u32;
    let locked = !achievement.unlocked;
    // the concealed box keeps the picture, hidden: it loads meanwhile
    let picture = (!achievement.icon.is_empty()).then(|| {
        art::picture(
            &format!("bp-achievement-icon:{px56}:{locked}:{}", achievement.icon),
            &achievement.icon,
            move |image| {
                let mut image = art::cover_fill(&image, px56, px56);
                if locked {
                    // filter: grayscale(100%)
                    for p in image.pixels_mut() {
                        let l = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32)
                            .round() as u8;
                        p[0] = l;
                        p[1] = l;
                        p[2] = l;
                    }
                }
                Made::from(image)
            },
        )
    });
    if concealed {
        return div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(56.))
            .rounded(px(8.))
            .bg(white(0.04))
            .border_1()
            .border_dashed()
            .border_color(white(0.2))
            .child(icon("eye-closed", 28., theme::text_secondary()));
    }
    div()
        .flex_none()
        .size(px(56.))
        .rounded(px(8.))
        .shadow(vec![css_shadow(0., 4., 4., rgba8(0, 0, 0, 0.25))])
        .when(locked, |d| d.opacity(0.55))
        .children(picture.and_then(|p| p.image()).map(|image| {
            img(ImageSource::Render(image))
                .size_full()
                .rounded(px(8.))
                .object_fit(ObjectFit::Fill)
        }))
}

/// The title line: the hidden mark, the name, the hardcore badge.
fn title(achievement: &Achievement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(16.))
        .line_height(px(19.2))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text())
        .when(achievement.hidden && !achievement.unlocked, |d| {
            d.child(icon("eye-closed", 16., theme::text_secondary()))
        })
        .child(achievement.display_name.clone())
        .when(achievement.hardcore_unlock_time.is_some(), |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .px(px(6.))
                    .py(px(2.))
                    .rounded(px(4.))
                    .text_size(px(11.))
                    .line_height(theme::normal_line_height(11.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::alert())
                    .bg(theme::alert_background())
                    .child(
                        // letter-spacing: 0.5px; text-transform: uppercase
                        div()
                            .letter_spacing(px(0.5))
                            .child(crate::app::tr("achievement.hardcore").to_uppercase()),
                    ),
            )
        })
}

/// The text column: the title, the description and the unlock date (the
/// hidden title and the reveal hint while concealed).
fn info(achievement: &Achievement, concealed: bool, unlocked_at: Option<&str>) -> gpui::Div {
    let column = div().flex().flex_col().flex_1().gap(px(4.)).min_w_0();
    if concealed {
        return column
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(19.2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text_secondary())
                    .child(crate::app::tr("achievement.hidden_achievement")),
            )
            .child(
                div()
                    .line_height(px(17.5))
                    .text_color(theme::text_secondary())
                    .child(crate::app::tr("achievement.select_to_reveal")),
            );
    }
    column
        .child(title(achievement))
        .when(!achievement.description.is_empty(), |d| {
            d.child(
                div()
                    .line_height(px(17.5))
                    .text_color(theme::text_secondary())
                    .line_clamp(2)
                    .child(achievement.description.clone()),
            )
        })
        .when_some(unlocked_at, |d, date| {
            d.child(
                div()
                    .text_size(px(12.))
                    .line_height(px(15.))
                    .text_color(theme::text_secondary())
                    .child(crate::app::tr_with(
                        "achievement.unlocked_at",
                        &[("date", date.to_string().into())],
                    )),
            )
        })
}

/// The souvenir: the 128x72 picture, the magnifier overlay shown
/// on the focused row or on hover (0.2s ease), the click target.
fn souvenir(
    id: &str,
    url: &str,
    focused: bool,
    on_activate: Option<Handler>,
    scale: f32,
    window: &mut Window,
) -> AnyElement {
    let (w, h) = ((128. * scale).round() as u32, (72. * scale).round() as u32);
    let picture = art::picture(
        &format!("bp-ach-souvenir:{w}x{h}:{url}"),
        url,
        move |image| Made::from(art::cover_fill(&image, w, h)),
    );
    let hover_key = format!("{id}-souvenir");
    let hovered = crate::big_picture::components::fx::hovered(&hover_key);
    let shown = crate::big_picture::components::fx::level(
        &hover_key,
        focused || hovered,
        200.,
        crate::theme::ease,
        window,
    );
    let pointer = nav::pointer_events();
    let el = div()
        .id(SharedString::from(hover_key.clone()))
        .relative()
        .flex()
        .flex_none()
        .w(px(128.))
        .h(px(72.))
        .rounded(px(8.))
        .overflow_hidden()
        .shadow(vec![css_shadow(0., 4., 4., rgba8(0, 0, 0, 0.25))])
        .children(picture.image().map(|image| {
            img(ImageSource::Render(image))
                .size_full()
                .rounded(px(8.))
                .object_fit(ObjectFit::Fill)
        }))
        .when(on_activate.is_some(), |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(rgba8(0, 0, 0, 0.45))
                    .opacity(shown)
                    .child(icon("magnifying-glass", 20., white(1.))),
            )
        });
    let el = crate::big_picture::components::fx::track_hover(el, hover_key);
    match on_activate {
        Some(handler) if pointer => el
            .cursor_pointer()
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                (handler.0)(window, cx);
                window.refresh();
            })
            .into_any_element(),
        _ => el.into_any_element(),
    }
}

/// The stats: the global rate and (subscribers) the points.
fn stats(achievement: &Achievement, show_points: bool) -> Option<gpui::Div> {
    let percentage = achievement
        .global_unlock_percentage
        .map(list::format_unlock_percentage);
    let points = achievement.points.filter(|_| show_points);
    if percentage.is_none() && points.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .w(px(96.))
            .children(percentage.map(|p| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("users-fill", 16., theme::text()))
                    .child(
                        tight_line(16., 16.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(p),
                    )
            }))
            .children(points.map(|points| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(icon("medal-fill", 16., theme::text_secondary()))
                    .child(
                        tight_line(14., 14.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_secondary())
                            .child(points.to_string()),
                    )
            })),
    )
}

/// The status: the check (with the unlock date's tooltip, left)
/// or the lock.
fn status(id: &str, unlocked: bool, unlocked_at: Option<&str>, window: &mut Window) -> AnyElement {
    let frame = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.));
    if !unlocked {
        return frame
            .child(icon("lock", 24., theme::text_secondary()))
            .into_any_element();
    }
    let check = icon("check-circle-fill", 28., theme::primary()).into_any_element();
    let mut tooltip = Tooltip::new(
        SharedString::from(format!("{id}-unlocked-at")),
        unlocked_at.unwrap_or_default().to_string(),
    )
    .position(Position::Left);
    tooltip.active = unlocked_at.is_some();
    let check = tooltip.render(check, window);
    frame.child(check).into_any_element()
}

impl Row<'_> {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let a = self.achievement;
        let key = list::key(a).to_string();
        let id = row_id(&key);
        let scale = window.scale_factor();
        let unlocked_at = a
            .unlock_time
            .map(|ms| list::format_unlock_date_time(self.language, ms))
            .filter(|s| !s.is_empty());
        let has_souvenir = a.unlocked && a.image_url.as_deref().is_some_and(|u| !u.is_empty());
        let focused = nav::is_focused(&id);
        let focus_visible = nav::is_focus_visible(&id);
        // @keyframes game-achievement-reveal: from opacity 0, translateY(4px)
        let reveal = |el: gpui::Div, rest: f32| match self.reveal {
            Some(t) if t < 1. => el
                .opacity(rest * t)
                .transform(ElementTransform::translate(px(0.), px(4. * (1. - t)))),
            _ => el,
        };
        let locked_rest = if a.unlocked || self.concealed {
            1.
        } else {
            0.55
        };
        let icon_el = reveal(row_icon(a, self.concealed, scale), locked_rest);
        let info_el = reveal(info(a, self.concealed, unlocked_at.as_deref()), 1.);
        let souvenir_el = has_souvenir.then(|| {
            souvenir(
                &id,
                a.image_url.as_deref().unwrap_or_default(),
                focused,
                self.on_souvenir.clone(),
                scale,
                window,
            )
        });
        let meta = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(24.))
            .children(souvenir_el)
            .children(stats(a, self.show_points))
            .child(status(&id, a.unlocked, unlocked_at.as_deref(), window));
        let primary = self.on_reveal.clone().or(self.on_souvenir.clone());
        let mut item = FocusItem::new(id.clone()).navigation_order(self.order as f64);
        item = match primary {
            Some(handler) => item.primary(handler),
            None => item.actions(nav::ItemActions {
                primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Off,
                ..Default::default()
            }),
        };
        // the reveal button covers the row (cursor: pointer)
        if let Some(handler) = self.on_reveal {
            item = item.on_click(handler);
        }
        if let Some(overrides) = self.overrides {
            item = item.navigation_overrides(overrides);
        }
        item.wrap(
            div()
                .id(SharedString::from(id))
                .absolute()
                .top(px(self.top))
                .left_0()
                .right_0()
                .flex()
                .items_center()
                .gap(px(16.))
                .min_h(px(88.))
                .p(px(16.))
                .bg(theme::secondary())
                .child(icon_el)
                .child(info_el)
                .child(meta)
                .when(focus_visible, |d| d.child(outline(2., 4., 0., white(1.)))),
        )
        .into_any_element()
    }
}

pub struct SetHeader<'a> {
    pub key: &'a str,
    pub set: Option<&'a AchievementSet>,
    pub expanded: bool,
    pub unlocked: usize,
    pub total: usize,
    pub order: usize,
    pub overrides: Option<FocusOverrides>,
    pub spaced: bool,
    pub top: f32,
    /// The bar's width (a fraction), as its 0.4s transition has it now.
    pub bar: f32,
    pub on_toggle: Handler,
}

impl SetHeader<'_> {
    pub fn render(self, window: &mut Window) -> AnyElement {
        let id = set_id(self.key);
        let percentage = if self.total > 0 {
            self.unlocked as f64 / self.total as f64 * 100.
        } else {
            0.
        };
        let name = match self.set {
            None => crate::app::tr("achievement.achievement_set_other").to_string(),
            Some(set) => set.name.clone().unwrap_or_else(|| {
                crate::app::tr("achievement.achievement_set_base_game").to_string()
            }),
        };
        let focused = nav::is_focused(&id);
        // .game-achievements-set--collapsed .__caret: rotate(-90deg), 0.15s ease
        let turn = crate::big_picture::components::fx::level(
            &format!("{id}-caret"),
            !self.expanded,
            150.,
            crate::theme::ease,
            window,
        ) * -90.;
        let pointer = nav::pointer_events();
        let button = div()
            .id(SharedString::from(format!("{id}-button")))
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .w_full()
            .min_h(px(56.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(12.))
            .when(pointer, |d| d.cursor_pointer())
            .child(
                div()
                    .transform(ElementTransform::rotate_degrees(turn))
                    .child(icon("caret-down", 20., theme::text_secondary())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(20.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(name),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(12.))
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    .child(
                        div()
                            .text_color(theme::text_secondary())
                            .child(format!("{} / {}", self.unlocked, self.total)),
                    )
                    .child(super::bar(Some(200.), self.bar))
                    .child(
                        div()
                            .min_w(px(61.91))
                            .flex()
                            .justify_end()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text())
                            .child(list::format_progress_percentage(percentage)),
                    ),
            )
            // [data-focused] .__button: outline 2px #fff, offset 4px
            .when(focused && nav::is_focus_visible(&id), |d| {
                d.child(outline(2., 4., 12., white(1.)))
            });
        let mut item = FocusItem::new(id.clone())
            .navigation_order(self.order as f64)
            .primary(self.on_toggle.clone())
            .on_click(self.on_toggle);
        if let Some(overrides) = self.overrides {
            item = item.navigation_overrides(overrides);
        }
        item.wrap(
            div()
                .id(SharedString::from(id))
                .absolute()
                .top(px(self.top))
                .left_0()
                .right_0()
                .flex()
                .when(self.spaced, |d| d.pt(px(16.)))
                .child(button),
        )
        .into_any_element()
    }
}

/// `li.game-achievements-page__empty`
pub fn empty() -> AnyElement {
    div()
        .py(px(48.))
        .px(px(16.))
        .rounded(px(12.))
        .bg(theme::secondary())
        .text_size(px(16.))
        .line_height(theme::normal_line_height(16.))
        .text_color(theme::text_secondary())
        .flex()
        .justify_center()
        .child(exact(&crate::app::tr("achievement.no_achievements_found")))
        .into_any_element()
}
