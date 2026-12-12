use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Corners, FontWeight, IntoElement, ParentElement, Pixels,
    SharedString, Styled, Window, canvas, div, linear_color_stop, linear_gradient, point,
    prelude::*, px, size,
};
use hydra_core::frames::{AssetType, ShopFrame};
use hydra_core::gamification::Progress;
use serde_json::Value;

use super::data::{self, FrameState};
use super::{INK, ROW, SUBTLE, ShopPage, daily_expired, line_strong, ts, ts_with};
use crate::app;
use crate::components::gamification::frame::{avatar, framed_avatar_asset};
use crate::components::gamification::{coin_icon, number, xp_bar};
use crate::components::modal::{ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button};
use crate::services::gamification;
use crate::theme::{self, hex, rgba8};

fn paint_horizontal(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    stops: &[(gpui::Rgba, f32)],
    radius: f32,
) {
    let w = f32::from(bounds.size.width);
    let last = stops.len().saturating_sub(2);
    for (i, pair) in stops.windows(2).enumerate() {
        let ((a, ta), (b, tb)) = (pair[0], pair[1]);
        if tb <= ta || (a.alpha == 0.0 && b.alpha == 0.0) {
            continue;
        }
        let band = Bounds {
            origin: point(bounds.origin.x + px(w * ta), bounds.origin.y),
            size: size(px(w * (tb - ta)), bounds.size.height),
        };
        let left = if i == 0 && ta <= 0.0 { radius } else { 0.0 };
        let right = if i == last && tb >= 1.0 { radius } else { 0.0 };
        window.paint_quad(
            gpui::PaintQuad::new(band)
                .background(
                    gpui::linear_gradient(
                        90.0,
                        gpui::linear_color_stop(a, 0.0),
                        gpui::linear_color_stop(b, 1.0),
                    )
                    .color_space(gpui::ColorSpace::Srgb),
                )
                .corner_radii(Corners {
                    top_left: px(left),
                    bottom_left: px(left),
                    top_right: px(right),
                    bottom_right: px(right),
                }),
        );
    }
}

fn rgba_u8(c: [u8; 4]) -> gpui::Rgba {
    rgba8(c[0], c[1], c[2], c[3] as f32 / 255.0)
}

fn ticket_row(label: SharedString, value: i64, total: bool, short: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .py(px(8.))
        .text_size(px(theme::HINT_SIZE))
        .child(div().text_color(hex(SUBTLE)).child(label))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(if total && short { SUBTLE } else { INK }))
                .when(total, |d| d.text_size(px(24.)))
                .child(coin_icon(if total { 20. } else { 16. }))
                .child(number(value)),
        )
        .into_any_element()
}

fn ticket(frame: &ShopFrame, coins: i64, short: bool) -> AnyElement {
    div()
        .relative()
        .py(px(8.))
        .px(px(16.))
        .rounded(px(8.))
        .bg(hex(ROW))
        .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::SHOP_MODAL_TICKET))
        .child(ticket_row(ts("price"), frame.price, false, short))
        .child(ticket_row(ts("current_balance"), coins, false, short))
        .child(
            div()
                .relative()
                .my(px(8.))
                .mx(px(-16.))
                .h(px(1.))
                .child(
                    canvas(
                        |_, _, _| {},
                        |bounds, _, window, _| {
                            let w = f32::from(bounds.size.width);
                            let mut x = 0.0;
                            while x < w {
                                window.paint_quad(
                                    gpui::PaintQuad::new(Bounds::new(
                                        point(bounds.origin.x + px(x), bounds.origin.y),
                                        size(px(3.0f32.min(w - x)), px(1.)),
                                    ))
                                    .background(line_strong()),
                                );
                                x += 6.0;
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-7.))
                        .left(px(-7.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(hex(theme::BACKGROUND)),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(-7.))
                        .right(px(-7.))
                        .size(px(14.))
                        .rounded_full()
                        .bg(hex(theme::BACKGROUND)),
                ),
        )
        .child(ticket_row(
            ts(if short { "missing" } else { "balance_after" }),
            if short {
                frame.price - coins
            } else {
                coins - frame.price
            },
            true,
            short,
        ))
        .into_any_element()
}

fn actions(children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(px(8.))
        .children(children)
        .into_any_element()
}

impl ShopPage {
    pub(super) fn render_modal(
        &mut self,
        progress: &Progress,
        user: &Value,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.modal.as_ref().is_some_and(|m| m.anim.done(now)) {
            self.modal = None;
        }
        let (key, anim) = {
            let modal = self.modal.as_ref()?;
            (modal.key.clone(), modal.anim.clone())
        };
        let busy = self.pending_key().is_some();
        let pending = self.pending_key() == Some(key.as_str());
        let frame = self.find(&key).map(|(_, frame)| frame.clone())?;
        if anim.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let coins = progress.coins;
        let state = data::frame_state(&frame, coins);
        let user_id = user
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = user
            .get("displayName")
            .and_then(Value::as_str)
            .map(app::collapse_spaces)
            .unwrap_or_default();
        let coins_left_today: i64 = gamification::missions()
            .filter(|m| !daily_expired(&m.daily.resets_at))
            .map(|m| {
                m.daily
                    .missions
                    .iter()
                    .filter(|mission| !mission.is_claimed)
                    .map(|mission| mission.coins)
                    .sum()
            })
            .unwrap_or(0);
        let weak = cx.entity().downgrade();
        let close_button = |label: &str| {
            let weak = weak.clone();
            button("shop-modal-close", ButtonTheme::Outline)
                .label(ts(label))
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_modal(cx));
                })
                .into_any_element()
        };
        let body: Vec<AnyElement> = match state {
            FrameState::Buy => {
                let buy_key = key.clone();
                vec![
                    ticket(&frame, coins, false),
                    actions(vec![
                        close_button("cancel"),
                        button("shop-modal-buy", ButtonTheme::Primary)
                            .label(if pending {
                                ts("confirming")
                            } else {
                                ts_with("buy_for_coins", &[("price", number(frame.price).into())])
                            })
                            .disabled(busy)
                            .on_click(
                                cx.listener(move |page, _, _, cx| page.buy(buy_key.clone(), cx)),
                            )
                            .into_any_element(),
                    ]),
                ]
            }
            FrameState::Short => vec![
                ticket(&frame, coins, true),
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(SUBTLE))
                    .child(ts_with(
                        "short_hint",
                        &[("coins", number(coins_left_today).into())],
                    ))
                    .into_any_element(),
                actions(vec![
                    close_button("close"),
                    button("shop-modal-missions", ButtonTheme::Primary)
                        .label(ts("see_missions"))
                        .on_click(move |_, _, cx| {
                            crate::shell::navigate(format!("/profile/{user_id}?tab=missions"), cx)
                        })
                        .into_any_element(),
                ]),
            ],
            FrameState::Owned => {
                let equip_key = key.clone();
                let remove = frame.is_equipped;
                vec![actions(vec![
                    close_button("close"),
                    button(
                        "shop-modal-equip",
                        if remove {
                            ButtonTheme::Outline
                        } else {
                            ButtonTheme::Primary
                        },
                    )
                    .label(ts(if remove { "remove" } else { "equip" }))
                    .disabled(busy)
                    .on_click(
                        cx.listener(move |page, _, _, cx| {
                            page.equip(equip_key.clone(), remove, cx)
                        }),
                    )
                    .into_any_element(),
                ])]
            }
        };

        let banner = self.banner.clone();
        let has_banner = self.banner_url.is_some();
        let (from, to) = self.gradient.unwrap_or((
            hydra_core::profile::DEFAULT_BACKGROUND,
            hydra_core::profile::DEFAULT_BACKGROUND,
        ));
        let framed = framed_avatar_asset(
            super::AVATAR_SIZE,
            Some(avatar(super::AVATAR_SIZE, self.avatar.clone())),
            &frame.asset(),
            window,
        );
        let profile = div()
            .relative()
            .h(px(150.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .overflow_hidden()
            .map(|d| {
                crate::custom_theme::apply::base(d, crate::custom_theme::slot::SHOP_MODAL_PROFILE)
            })
            .when(!has_banner, |d| {
                d.bg(linear_gradient(
                    135.,
                    linear_color_stop(rgba_u8(from), 0.),
                    linear_color_stop(rgba_u8(to), 1.),
                ))
            })
            .when_some(banner, |d, banner| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(crate::components::cover::cover_rounded(banner, 7.)),
                )
            })
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| {
                        paint_horizontal(
                            window,
                            bounds,
                            &[(rgba8(0, 0, 0, 0.4), 0.0), (rgba8(0, 0, 0, 0.0), 0.6)],
                            7.0,
                        );
                        crate::gradients::paint_vertical(
                            window,
                            bounds,
                            &[(rgba8(0, 0, 0, 0.1), 0.0), (rgba8(0, 0, 0, 0.7), 1.0)],
                            Corners::all(px(7.)),
                        );
                    },
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(18.))
                    .left(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(framed)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(INK))
                                    .child(name),
                            )
                            .child(
                                div()
                                    .h(px(26.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(rgba8(13, 13, 13, 0.6))
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(INK))
                                    .child(div().font_weight(FontWeight::BOLD).child(ts_with(
                                        "level",
                                        &[("level", progress.level.into())],
                                    )))
                                    .child(
                                        div()
                                            .w(px(56.))
                                            .child(xp_bar(progress.xp, progress.xp_to_next_level)),
                                    ),
                            ),
                    ),
            );
        let content = div()
            .w(px(488.))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .map(|d| crate::custom_theme::apply::base(d, crate::custom_theme::slot::SHOP_MODAL))
            .child(profile)
            .children(body);
        let kind = ts(if frame.asset_type == AssetType::Video {
            "kind_animated"
        } else {
            "kind_simple"
        });
        let closer = cx.entity().downgrade();
        let modal = modal_frame(
            "shop-modal",
            ModalSpec {
                title: ts_with(
                    "modal_title",
                    &[
                        ("kind", kind.to_string().into()),
                        ("name", frame.name.clone().into()),
                    ],
                ),
                description: Some(ts("frame_hint")),
                large: false,
                no_padding: false,
                count: None,
            },
            &anim,
            now,
            content.into_any_element(),
            move |_, cx| {
                let _ = closer.update(cx, |page, cx| page.close_modal(cx));
            },
        );
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal,
        ))
    }
}
