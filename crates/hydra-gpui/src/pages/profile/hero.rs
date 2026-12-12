//! The profile hero: the banner or the avatar's color gradient, the avatar,
//! the name with the friend code button, the current game, the gift/banner
//! buttons and the frosted action panel.

use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, div, img, linear_color_stop, linear_gradient, millis, prelude::*, px, svg,
};
use hydra_core::profile::Relation;
use serde_json::Value;

use super::{ProfilePage, flag, num, relation_of, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::skeleton::skeleton;
use crate::theme::{self, black, ease, hex, white};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Outline,
    Danger,
    Cloud,
}

/// Outline, danger or the Hydra Cloud gradient, 40px tall.
pub(super) fn profile_button(
    id: impl Into<gpui::ElementId>,
    kind: Kind,
    glyph: Option<&str>,
    label: SharedString,
    enabled: bool,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .when(enabled, crate::components::focus::keyboard_button)
        .h(px(40.))
        .px(px(17.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded(px(8.))
        .border_1()
        .text_size(px(theme::BUTTON_SIZE))
        .text_color(hex(theme::MUTED))
        // `transition: all ease 0.2s`, so a request that disables the row
        // fades it to 0.5 and back; :active 0.9.
        // The enabled opacity is an explicit 1.0: GPUI transitions an unset
        // one as 0.0 (components/button.rs)
        .map(|d| {
            if enabled {
                d.opacity(1.0)
                    .cursor_pointer()
                    .active(|s| s.opacity(theme::ACTIVE_OPACITY))
            } else {
                d.opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            }
        })
        .transitions(|t| {
            t.bg(millis(200).with_easing(ease))
                .border_color(millis(200).with_easing(ease))
                .opacity(millis(200).with_easing(ease))
        });
    let styled = match kind {
        Kind::Outline => base
            .border_color(hex(theme::BODY))
            .bg(black(0.0))
            .when(enabled, |d| d.hover(|s| s.bg(white(0.1)))),
        Kind::Danger => base
            .border_color(white(0.0))
            .bg(hex(theme::DANGER))
            .when(enabled, |d| d.hover(|s| s.bg(hex(0xb3203f)))),
        Kind::Cloud => base
            .border_color(hex(0x3dd6e9))
            .text_color(hex(0xffffff))
            .bg(linear_gradient(
                133.,
                linear_color_stop(hex(0x14b9bb), 0.),
                linear_color_stop(hex(0x0a86d9), 1.),
            ))
            .shadow(vec![
                BoxShadow::new(px(0.), px(0.), theme::rgba8(0x1d, 0xeb, 0xe1, 0.17))
                    .blur_radius(px(14.))
                    .inset(),
            ])
            .when(enabled, |d| {
                d.hover(|s| {
                    s.bg(linear_gradient(
                        133.,
                        linear_color_stop(hex(0x16cfd1), 0.),
                        linear_color_stop(hex(0x0b96f3), 1.),
                    ))
                })
            }),
    };
    styled
        .children(glyph.map(|g| {
            svg()
                .path(icon(g))
                .size(px(16.))
                .flex_none()
                .text_color(if kind == Kind::Cloud {
                    hex(0xffffff)
                } else {
                    hex(theme::MUTED)
                })
        }))
        .child(label)
}

/// The lock (concealed) or closed eye (hidden from others).
pub(super) fn visibility_badge(concealed: bool) -> Div {
    div()
        .w(px(29.))
        .h(px(24.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(white(0.15))
        .bg(black(0.4))
        .shadow(vec![
            BoxShadow::new(px(0.), px(2.), black(0.2)).blur_radius(px(4.)),
        ])
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icon(if concealed {
                    "lock-11"
                } else {
                    "eye-closed-11"
                }))
                .size(px(11.))
                .text_color(white(0.8)),
        )
}

fn rgba_u8(c: [u8; 4]) -> gpui::Rgba {
    theme::rgba8(c[0], c[1], c[2], c[3] as f32 / 255.0)
}

impl ProfilePage {
    /// The current game: the running game on the own profile, else the API's.
    fn current_game(&self, cx: &gpui::App) -> Option<(SharedString, bool, String)> {
        let profile = self.profile.as_ref()?;
        let language = app::i18n().language().to_string();
        let distance = |seconds: f64| {
            let now = app::now_ms();
            hydra_i18n::date::format_distance(
                &language,
                now - (seconds * 1000.0) as i64,
                now,
                false,
            )
        };
        let playing_for = |seconds: f64| {
            app::i18n().t_with(
                "user_profile.playing_for",
                &[("amount", distance(seconds).into())],
            )
        };
        if self.is_me() {
            let (title, _) = app::session(cx).read(cx).running_game.clone()?;
            let session = crate::services::games::entity(cx)
                .map(|g| g.read(cx).session_ms)
                .unwrap_or(0);
            return Some((title, false, playing_for(session as f64 / 1000.0)));
        }
        let game = profile.get("currentGame").filter(|g| g.is_object())?;
        Some((
            text(game, "title").into(),
            flag(game, "isHiddenFromOthers"),
            playing_for(num(game, "sessionDurationInSeconds")),
        ))
    }

    pub(super) fn render_hero(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let loaded = self.profile.is_some();
        let me = self.is_me();
        let relation = relation_of(self);
        let (from, to) = self.hero_colors;
        let gradient = || {
            linear_gradient(
                135.,
                linear_color_stop(rgba_u8(from), 0.),
                linear_color_stop(rgba_u8(to), 1.),
            )
        };
        let has_banner = self.banner.is_some();
        let banner = self.banner.clone();
        let name: SharedString = self
            .profile
            .as_ref()
            .map(|p| crate::app::collapse_spaces(&text(p, "displayName")))
            .unwrap_or_default()
            .into();
        let user_id = self
            .profile
            .as_ref()
            .map(|p| text(p, "id"))
            .unwrap_or_default();
        let can_gift = !me
            && self
                .profile
                .as_ref()
                .is_some_and(|p| flag(p, "canReceiveCloudGift"));
        let viewer_subscriber = app::session(cx).read(cx).has_subscription;
        let has_banner_url = self.profile.as_ref().is_some_and(|p| {
            p.get("backgroundImageUrl")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
        });
        let current = self.current_game(cx);
        let pills = self.render_pills(now, window, cx);
        let banner_uploading = self.edit.banner_uploading;
        let banner_anchor = self.edit.banner_anchor.clone();
        let busy = self.busy;
        // the copy button: 28px, 105px while hovered or after a copy
        let expanded_target = if self.copy_hovered || self.copied {
            1.0
        } else {
            0.0
        };
        self.copy_tween.set(expanded_target, now);
        if self.copy_tween.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let expanded = self.copy_tween.value(now);
        let copy_label: SharedString = if self.copied {
            tr("user_profile.copied")
        } else {
            user_id.clone().into()
        };
        let avatar = self.avatar.clone();
        let has_avatar = self
            .profile
            .as_ref()
            .and_then(|p| p.get("profileImageUrl"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let copy_button = div()
            .id("profile-copy-code")
            .map(crate::components::focus::keyboard_button)
            .relative()
            .w(px(28. + 77. * expanded))
            .h(px(25.))
            .flex_none()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(black(0.3))
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .hover(|s| s.bg(black(0.4)))
            .cursor_pointer()
            // the hover: GPUI reports a press that moves as
            // leaving, which collapsed the button under the click and opened
            // it again on the copy; the hover holds through a press and
            // settles at the release
            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                if !*hovered && page.copy_pressed {
                    return;
                }
                page.copy_hovered = *hovered;
                cx.notify();
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|page, _, _, _| page.copy_pressed = true),
            )
            .on_mouse_up_all({
                let page = cx.entity().downgrade();
                move |ev, phase, hitbox, window, cx| {
                    if phase != gpui::DispatchPhase::Capture || ev.button != gpui::MouseButton::Left
                    {
                        return;
                    }
                    let outside = !hitbox.is_hovered(window);
                    let _ = page.update(cx, |page, cx| {
                        if std::mem::take(&mut page.copy_pressed) && outside {
                            page.copy_hovered = false;
                            cx.notify();
                        }
                    });
                }
            })
            .on_click(cx.listener(|page, _, _, cx| page.copy_friend_code(cx)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(4. + 16. + 8. * expanded))
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .font_family(theme::monospace())
                    .text_color(hex(theme::BODY))
                    .opacity(expanded)
                    .child(copy_label),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(4.))
                    .flex()
                    .items_center()
                    .child(
                        svg()
                            .path(icon("copy-16"))
                            .size(px(16.))
                            .text_color(hex(theme::BODY)),
                    ),
            );
        // title={t("copy_friend_code")}
        let copy_button =
            crate::components::title_tip::title(copy_button, tr("user_profile.copy_friend_code"));
        let identity = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(8.))
            .child(if loaded {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            // h2.profile-hero__display-name
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::CONTENT_H2,
                                )
                            })
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::PROFILE_DISPLAY_NAME,
                                )
                            })
                            .child(name),
                    )
                    .child(copy_button)
                    .into_any_element()
            } else {
                skeleton(Some(150.), 28., 4., self.started, hex(0x444444)).into_any_element()
            })
            .children(pills)
            .children(current.map(|(title, hidden, playing_for)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("profile-current-game")
                                    .text_color(hex(theme::MUTED))
                                    .cursor_pointer()
                                    .hover(|s| s.underline())
                                    .on_click(
                                        cx.listener(|page, _, _, cx| page.open_current_game(cx)),
                                    )
                                    .child(title),
                            )
                            // the hidden game badge's tooltip
                            .when(hidden, |d| {
                                d.child(crate::components::tooltip::attach(
                                    visibility_badge(false).id("profile-current-game-hidden"),
                                    "profile-current-game-hidden",
                                    tr("library.hidden_from_others_tooltip"),
                                    crate::components::tooltip::Place::Top,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.67))
                            .text_color(hex(theme::MUTED))
                            .child(playing_for),
                    )
            }));
        // the glow eases 5px -> 10px on hover over 0.3s (GPUI can't
        // transition shadows, so it is tweened here)
        if self.avatar_glow.running(now) {
            window.request_animation_frame();
        }
        let glow = 5.0 + 5.0 * self.avatar_glow.value(now);
        let equipped_frame = crate::services::gamification::enabled()
            .then(|| self.profile.as_ref().and_then(hydra_core::frames::equipped))
            .flatten();
        let framed = equipped_frame.is_some();
        let avatar_picture = super::rail::profile_avatar(avatar, has_avatar, 96.);
        let avatar_content = match &equipped_frame {
            Some(frame) => crate::components::gamification::frame::framed_avatar_asset(
                96.,
                Some(avatar_picture.into_any_element()),
                &frame.asset(),
                window,
            ),
            None => avatar_picture.into_any_element(),
        };
        let avatar_box = div()
            .id("profile-avatar")
            .map(crate::components::focus::keyboard_button)
            .relative()
            .size(px(96.))
            .flex_none()
            .rounded(px(4.))
            .when(!framed, |d| {
                d.bg(hex(theme::BACKGROUND)).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), black(0.7)).blur_radius(px(glow)),
                ])
            })
            .when(framed, |d| d.mr(px(18.)))
            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                page.avatar_glow
                    .set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                cx.notify();
            }))
            .cursor_pointer()
            // button.profile-hero__avatar-button (the theme's shadow replaces
            // the tweened glow)
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::PROFILE_AVATAR_BUTTON,
                    4.,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::with_hover(
                    d,
                    crate::custom_theme::slot::PROFILE_AVATAR_BUTTON,
                )
            })
            .map(|d| {
                crate::custom_theme::apply::transitions(
                    d,
                    crate::custom_theme::slot::PROFILE_AVATAR_BUTTON,
                )
            })
            .on_click(cx.listener(|page, _, window, cx| page.open_avatar(window, cx)))
            .child(avatar_content);
        let mut actions: Vec<AnyElement> = Vec::new();
        if loaded {
            match relation {
                Some(Relation::Me) => {
                    actions.extend(self.shop_button());
                    actions.push(
                        profile_button(
                            "profile-edit",
                            Kind::Outline,
                            Some("pencil"),
                            tr("user_profile.edit_profile"),
                            !busy,
                        )
                        .on_click(cx.listener(|page, _, _, cx| page.open_edit(cx)))
                        .into_any_element(),
                    );
                    actions.push(
                        profile_button(
                            "profile-sign-out",
                            Kind::Danger,
                            Some("sign-out"),
                            tr("user_profile.sign_out"),
                            !busy,
                        )
                        .on_click(|_, _, cx| crate::services::auth::confirm_sign_out(cx))
                        .into_any_element(),
                    );
                }
                Some(Relation::None) => {
                    actions.push(
                        profile_button(
                            "profile-add",
                            Kind::Outline,
                            Some("person-add"),
                            tr("user_profile.add_friend"),
                            !busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|page, _, _, cx| page.friend_action("SEND", cx)))
                        })
                        .into_any_element(),
                    );
                }
                Some(Relation::Friends) => {
                    actions.push(
                        profile_button(
                            "profile-undo",
                            Kind::Danger,
                            Some("x-circle"),
                            tr("user_profile.undo_friendship"),
                            !busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|page, _, _, cx| {
                                page.friend_action("UNDO_FRIENDSHIP", cx)
                            }))
                        })
                        .into_any_element(),
                    );
                }
                Some(Relation::Sent) => {
                    actions.push(
                        profile_button(
                            "profile-cancel",
                            Kind::Outline,
                            Some("x-circle-fill"),
                            tr("user_profile.cancel_request"),
                            !busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(
                                cx.listener(|page, _, _, cx| page.friend_action("CANCEL", cx)),
                            )
                        })
                        .into_any_element(),
                    );
                }
                Some(Relation::Received) => {
                    actions.push(
                        profile_button(
                            "profile-accept",
                            Kind::Outline,
                            Some("check-circle-fill"),
                            tr("user_profile.accept_request"),
                            !busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(
                                cx.listener(|page, _, _, cx| page.friend_action("ACCEPTED", cx)),
                            )
                        })
                        .into_any_element(),
                    );
                    actions.push(
                        profile_button(
                            "profile-ignore",
                            Kind::Danger,
                            Some("x-circle-fill"),
                            tr("user_profile.ignore_request"),
                            !busy,
                        )
                        .when(!busy, |d| {
                            d.on_click(
                                cx.listener(|page, _, _, cx| page.friend_action("REFUSED", cx)),
                            )
                        })
                        .into_any_element(),
                    );
                }
                None => {}
            }
            if matches!(relation, Some(Relation::None | Relation::Friends)) {
                actions.push(
                    profile_button(
                        "profile-block",
                        Kind::Danger,
                        Some("blocked"),
                        tr("user_profile.block_user"),
                        !busy,
                    )
                    .when(!busy, |d| {
                        d.on_click(cx.listener(|page, _, _, cx| page.friend_action("BLOCK", cx)))
                    })
                    .into_any_element(),
                );
            }
        }
        // the soft shadows above and below the panel
        let fade = |angle: f32| {
            linear_gradient(
                angle,
                linear_color_stop(black(0.011), 0.),
                linear_color_stop(black(0.25), 1.),
            )
        };
        // .profile-hero__gift-action comes first in the content box (before
        // the avatar) but paints over the banner: Tab reaches it here
        let gift_place = gpui::TabAnchor::default();
        let (panel_slot, actions_slot) = if has_banner {
            (
                crate::custom_theme::slot::PROFILE_HERO_PANEL,
                crate::custom_theme::slot::PROFILE_HERO_ACTIONS,
            )
        } else {
            (
                crate::custom_theme::slot::PROFILE_HERO_PANEL_TRANSPARENT,
                crate::custom_theme::slot::PROFILE_HERO_PLAIN_ACTIONS,
            )
        };
        // section.profile-hero__content-box (its banner image above the
        // theme's background)
        div()
            .tab_anchor(&gift_place)
            .relative()
            .h(px(208. + 72.))
            .w_full()
            .map(|d| {
                crate::custom_theme::apply::surface(d, crate::custom_theme::slot::PROFILE_HERO, 0.)
            })
            .map(|d| match banner {
                // img.profile-hero__background-image
                Some(image) => d.child(
                    img(image)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover)
                        .map(|i| {
                            crate::custom_theme::apply::base(
                                i,
                                crate::custom_theme::slot::PROFILE_HERO_BACKGROUND_IMAGE,
                            )
                        }),
                ),
                None => d.bg(gradient()),
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(208.))
                    // div.profile-hero__background-overlay--transparent (no
                    // banner); with one the overlay has no slot
                    .when(!has_banner, |d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::PROFILE_HERO_OVERLAY_TRANSPARENT,
                            0.,
                        )
                    })
                    .px(px(24.))
                    .py(px(56.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(avatar_box)
                    .child(identity),
            )
            .when(can_gift, |d| {
                d.child(
                    div().absolute().top(px(16.)).right(px(24.)).child(
                        profile_button(
                            "profile-gift",
                            Kind::Cloud,
                            Some("gift-16"),
                            tr("user_profile.gift_cloud"),
                            !busy,
                        )
                        .tab_before(&gift_place)
                        .when(!busy, |b| {
                            b.on_click(cx.listener(|page, _, _, cx| page.gift(cx)))
                        }),
                    ),
                )
            })
            .when(me, |d| {
                let label = if !viewer_subscriber {
                    tr("user_profile.upload_banner")
                } else if has_banner_url {
                    tr("user_profile.change_banner")
                } else {
                    tr("user_profile.upload_banner")
                };
                let after = viewer_subscriber && has_banner_url;
                let label = if viewer_subscriber && !has_banner_url && banner_uploading {
                    tr("user_profile.uploading_banner")
                } else {
                    label
                };
                d.child(
                    div().absolute().top(px(16.)).right(px(16.)).child(
                        div()
                            .id("profile-banner-button")
                            .map(crate::components::focus::keyboard_button)
                            .h(px(40.))
                            .px(px(17.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(hex(theme::BODY))
                            .bg(black(0.3))
                            .shadow(vec![
                                BoxShadow::new(px(0.), px(0.), black(0.8)).blur_radius(px(10.)),
                            ])
                            .hover(|s| s.bg(black(0.26)))
                            .cursor_pointer()
                            .text_size(px(theme::BUTTON_SIZE))
                            .text_color(hex(theme::MUTED))
                            .relative()
                            .when(!banner_uploading, |b| {
                                b.on_click(cx.listener(|page, _, _, cx| page.banner_clicked(cx)))
                            })
                            .when(banner_uploading, |b| b.opacity(theme::DISABLED_OPACITY))
                            .child({
                                let cell = banner_anchor.clone();
                                gpui::canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {})
                                    .absolute()
                                    .inset_0()
                            })
                            .when(!after, |b| {
                                b.child(
                                    svg()
                                        .path(icon("upload"))
                                        .size(px(16.))
                                        .text_color(hex(theme::MUTED)),
                                )
                            })
                            .child(label)
                            .when(after, |b| {
                                b.child(
                                    svg()
                                        .path(icon("more-vertical"))
                                        .size(px(16.))
                                        .text_color(hex(theme::MUTED)),
                                )
                            }),
                    ),
                )
            })
            .child(
                // the frosted panel
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(208.))
                    .h(px(72.))
                    // div.profile-hero__hero-panel (--transparent without a
                    // banner)
                    .map(|d| crate::custom_theme::apply::surface(d, panel_slot, 0.))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(-15.))
                            .h(px(15.))
                            .bg(fade(180.)),
                    )
                    // the panel's own tint, unless the theme gives it one
                    .when(
                        !crate::custom_theme::apply::has_background(panel_slot),
                        |d| {
                            d.child(div().absolute().inset_0().map(|d| {
                                if has_banner {
                                    d.backdrop_blur(px(15.)).bg(black(0.3))
                                } else {
                                    d.bg(gradient())
                                }
                            }))
                        },
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h(px(1.))
                            .bg(white(0.1)),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .px(px(24.))
                            .pt(px(17.))
                            .pb(px(16.))
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            // div.profile-hero__actions
                            .map(|d| {
                                crate::custom_theme::apply::boxed(
                                    crate::custom_theme::apply::base(d, actions_slot),
                                    actions_slot,
                                    crate::custom_theme::apply::BoxProps::INNER,
                                )
                            })
                            .children(actions),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(280.))
                    .h(px(15.))
                    .bg(fade(0.)),
            )
            .into_any_element()
    }
}
