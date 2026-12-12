//! The user profile: the avatar with the name and the friend code, and the
//! notifications bell (with the sidebar's collapsed look: the avatar alone,
//! the unread count under it).

use std::sync::Arc;

use gpui::{
    AnyElement, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderImage, Rgba,
    SharedString, Stateful, Styled, div, img, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;

use super::{ease_in_out_200, icon};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::big_picture::theme::rgba8;
use crate::theme::hex;

pub struct UserProfile {
    pub image: Option<Arc<RenderImage>>,
    /// The user has a profile image (it may still be loading).
    pub has_image: bool,
    pub name: SharedString,
    pub friend_code: SharedString,
    pub profile_focus_id: &'static str,
    pub notifications_focus_id: &'static str,
    pub notifications_focusable: bool,
    pub profile_overrides: FocusOverrides,
    pub notifications_overrides: FocusOverrides,
    pub notification_count: u32,
    pub on_profile_click: Handler,
    pub on_notifications_click: Handler,
    /// The friend code's click (copy).
    pub on_copy: Handler,
    /// Copied in the last 2s: the check icon instead of the copy icon.
    pub copied: bool,
    /// The sidebar is collapsed.
    pub collapsed: bool,
}

/// `outline: 1px solid <color>; outline-offset: 2px` around a box with
/// `border-radius: 4px`, easing its color over 0.2s.
fn outline(id: &'static str, color: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .top(px(-3.))
        .left(px(-3.))
        .right(px(-3.))
        .bottom(px(-3.))
        .rounded(px(7.))
        .border_1()
        .border_color(color)
        .transitions(|t| t.border_color(ease_in_out_200()))
}

/// `.user-profile-content__notification-badge` / `.user-profile__notification-badge`
fn badge(count: u32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(px(16.))
        .h(px(16.))
        .px(px(4.))
        .rounded(px(999.))
        .bg(hex(0xe11d48))
        .text_color(hex(0xffffff))
        .text_size(px(10.))
        .font_weight(FontWeight::BOLD)
        .line_height(px(10.))
        .child(if count > 99 {
            "99+".to_string()
        } else {
            count.to_string()
        })
}

impl UserProfile {
    pub fn render(self) -> AnyElement {
        let collapsed = self.collapsed;
        let pointer = nav::pointer_events();
        let profile_visible = nav::is_focus_visible(self.profile_focus_id);
        let bell_visible = nav::is_focus_visible(self.notifications_focus_id);
        let clear = rgba8(131, 131, 131, 0.0);

        let avatar = match (&self.image, self.has_image) {
            (Some(image), _) => img(image.clone())
                .size(px(48.))
                .rounded(px(6.))
                .into_any_element(),
            // the picture paints nothing before it loads
            (None, true) => div().size(px(48.)).into_any_element(),
            // .user-profile-content__image--fallback
            (None, false) => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(48.))
                .rounded(px(6.))
                .bg(theme::secondary())
                .child(
                    gpui::svg()
                        .path(crate::assets::icon("bp-user-fill-30"))
                        .pixel_exact()
                        .size(px(30.))
                        .text_color(theme::text_secondary()),
                )
                .into_any_element(),
        };
        let image_container = div()
            .relative()
            .flex_none()
            .size(px(48.))
            .child(avatar)
            .when(collapsed && self.notification_count > 0, |d| {
                // left: 50%; bottom: -6px; translateX(-50%);
                // box-shadow: 0 0 0 2px var(--background)
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-6.))
                        .flex()
                        .justify_center()
                        .child(badge(self.notification_count).shadow(vec![
                            gpui::BoxShadow::new(
                                px(0.),
                                px(0.),
                                gpui::rgb_to_hsla(theme::background()),
                            )
                            .spread_radius(px(2.)),
                        ])),
                )
            });

        let on_copy = self.on_copy.clone();
        let content = div()
            .id("user-profile-content")
            .relative()
            .flex()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .rounded(px(theme::SPACING_UNIT))
            .map(|d| {
                if collapsed {
                    d.flex_none()
                } else {
                    d.flex_1().min_w_0()
                }
            })
            .child(outline(
                "user-profile-outline",
                if profile_visible {
                    theme::text_secondary()
                } else {
                    clear
                },
            ))
            .child(image_container)
            .when(!collapsed, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .items_start()
                        .gap(px(theme::SPACING_UNIT))
                        .min_w_0()
                        .child(
                            div()
                                .max_w_full()
                                .text_color(hex(0xcecece))
                                .text_size(px(16.))
                                .line_height(theme::normal_line_height(16.))
                                .font_weight(FontWeight::BOLD)
                                .truncate()
                                .child(self.name.clone()),
                        )
                        .child(
                            div()
                                .id("user-profile-friend-code")
                                .group("friend-code")
                                .flex()
                                .items_center()
                                .gap(px(theme::SPACING_UNIT))
                                .max_w_full()
                                .text_color(hex(0x838383))
                                .text_size(px(13.))
                                .line_height(theme::normal_line_height(13.))
                                .whitespace_nowrap()
                                .child(self.friend_code.clone())
                                .child(
                                    gpui::svg()
                                        .path(crate::assets::icon(if self.copied {
                                            "bp-check-14"
                                        } else {
                                            "bp-copy-14"
                                        }))
                                        .pixel_exact()
                                        .id("user-profile-friend-code-icon")
                                        .size(px(14.))
                                        .flex_none()
                                        .text_color(hex(0x838383))
                                        .opacity(0.)
                                        .transitions(|t| t.opacity(ease_in_out_200()))
                                        .when(pointer, |s| {
                                            s.group_hover("friend-code", |s| s.opacity(1.))
                                        }),
                                )
                                .when(pointer, |d| {
                                    d.cursor_pointer().on_click(move |_, window, cx| {
                                        cx.stop_propagation();
                                        (on_copy.0)(window, cx);
                                    })
                                }),
                        ),
                )
            });
        let content = FocusItem::new(self.profile_focus_id)
            .primary(self.on_profile_click.clone())
            .on_click(self.on_profile_click.clone())
            .navigation_overrides(self.profile_overrides)
            .wrap(content);

        let bell = div()
            .id("user-profile-notification")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.))
            .p(px(theme::SPACING_UNIT))
            .rounded(px(theme::SPACING_UNIT))
            .opacity(if bell_visible { 1. } else { 0.5 })
            .transitions(|t| t.opacity(ease_in_out_200()))
            .when(pointer, |d| d.hover(|s| s.opacity(1.)))
            .child(outline(
                "user-profile-notification-outline",
                if bell_visible {
                    theme::text_secondary()
                } else {
                    clear
                },
            ))
            .group("user-profile-notification")
            // the 20px bell: regular, filled while hovered
            .child(
                div()
                    .id("user-profile-bell")
                    .size(px(20.))
                    .when(pointer, |d| {
                        d.group_hover("user-profile-notification", |s| s.opacity(0.))
                    })
                    .child(icon("bell-20", 20., hex(crate::theme::BODY))),
            )
            .when(pointer, |d| {
                d.child(
                    div()
                        .id("user-profile-bell-fill")
                        .absolute()
                        .top(px(theme::SPACING_UNIT + 2.))
                        .left(px(theme::SPACING_UNIT + 2.))
                        .size(px(20.))
                        .opacity(0.)
                        .group_hover("user-profile-notification", |s| s.opacity(1.))
                        .child(icon("bell-fill-20", 20., hex(crate::theme::BODY))),
                )
            })
            // the badge (absolute) paints over the icon
            .when(self.notification_count > 0, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-5.))
                        .right(px(-5.))
                        .child(badge(self.notification_count)),
                )
            });
        // collapsed: `display: none`, but the focus item stays mounted
        let bell = if collapsed {
            div()
                .id("user-profile-notification")
                .absolute()
                .w(px(0.))
                .h(px(0.))
        } else {
            bell
        };
        let bell = FocusItem::new(self.notifications_focus_id)
            .focusable(self.notifications_focusable)
            .navigation_overrides(self.notifications_overrides)
            .on_click(self.on_notifications_click.clone())
            .wrap(bell);

        // .user-profile-container
        div()
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .pt(px(theme::spacing(4.)))
            .map(|d| {
                if collapsed {
                    d.items_center()
                } else {
                    d.items_start().px(px(theme::spacing(3.)))
                }
            })
            .child(
                // .user-profile-header
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap(px(theme::spacing(2.)))
                    .when(collapsed, |d| d.justify_center())
                    .child(content)
                    .child(bell),
            )
            .into_any_element()
    }
}
