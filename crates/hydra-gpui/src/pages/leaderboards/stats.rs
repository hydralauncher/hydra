//! The stats tab: the viewer's ranks in every category, friends' streaks,
//! the play activity heatmap with its tooltip, and the badges with their
//! rotating rank frames.

use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MouseMoveEvent, PaintQuad, ParentElement, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, linear_color_stop,
    linear_gradient, point, prelude::*, px, size, svg,
};
use hydra_core::leaderboards::{self as lb, Metric, ValueType};
use hydra_i18n::intl;

use super::board::avatar;
use super::{
    LeaderboardsPage, Pic, format_value, metric_icon, metric_label, number, or_default, ordinal,
    tr_count, tr_s,
};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::skeleton::skeleton;
use crate::components::{ButtonTheme, button};
use crate::theme::{self, hex, white};

const HEAT_GAP: f32 = 6.0;

fn heat_color(level: u8) -> gpui::Rgba {
    match level {
        1 => theme::rgba8(34, 199, 238, 0.28),
        2 => theme::rgba8(106, 140, 255, 0.62),
        3 => hex(0xc98dff),
        _ => white(0.06),
    }
}

fn heat_glow(level: u8) -> Vec<BoxShadow> {
    let (blur, color) = match level {
        2 => (4.0, theme::rgba8(106, 140, 255, 0.3)),
        3 => (6.0, theme::rgba8(176, 92, 255, 0.55)),
        _ => return Vec::new(),
    };
    vec![BoxShadow::new(px(0.), px(0.), color).blur_radius(px(blur))]
}

/// A heatmap cell's summary: "Today · 1 h 20 min" (days are UTC, so today
/// and yesterday are named instead of shown as dates).
fn cell_summary(cell: &lb::HeatCell, language: &str) -> String {
    let label = if cell.is_today {
        tr_s("leaderboards.today")
    } else if cell.is_yesterday {
        tr_s("leaderboards.yesterday")
    } else {
        intl::day_label(language, cell.date_ms)
    };
    let total_minutes = (cell.seconds / 60.0).round().max(1.0) as i64;
    let (hours, minutes) = (total_minutes / 60, total_minutes % 60);
    let i18n = app::i18n();
    let time = if cell.seconds <= 0.0 {
        tr_s("leaderboards.not_played")
    } else if hours > 0 {
        i18n.t_with(
            "leaderboards.duration_hours_minutes",
            &[
                ("hours", hours.to_string().into()),
                ("minutes", minutes.to_string().into()),
            ],
        )
    } else {
        i18n.t_with(
            "leaderboards.duration_minutes",
            &[("minutes", minutes.to_string().into())],
        )
    };
    let games: String = cell
        .games
        .iter()
        .enumerate()
        .map(|(i, g)| format!("{}{g}", if i == 0 { " · " } else { ", " }))
        .collect();
    format!("{label} · {time}{games}")
}

/// A badge's line: earned date, or what is left to the target.
fn badge_meta(badge: &lb::Badge, metric: Option<&Metric>, language: &str) -> String {
    let i18n = app::i18n();
    if let Some(earned) = &badge.earned_at {
        let date = lb::parse_date(earned)
            .map(|ms| hydra_i18n::date::format_date(language, ms))
            .unwrap_or_default();
        let key = if badge.kind == "weekly_leader" || badge.kind == "streak_record" {
            "leaderboards.badge_earned_on"
        } else {
            "leaderboards.badge_since"
        };
        return i18n.t_with(key, &[("date", date.into())]);
    }
    let Some((current, target)) = badge.progress else {
        return String::new();
    };
    let remaining = (target - current).max(0.0);
    let Some(metric) = metric.filter(|_| badge.metric.is_some()) else {
        return i18n.t_with(
            "leaderboards.badge_remaining",
            &[("amount", number(remaining.ceil()).into())],
        );
    };
    let count = remaining.ceil();
    let key = format!("leaderboards.badge_amount_{}", metric.id);
    let amount = or_default(
        &key,
        tr_count(&key, count, &[("amount", number(count).into())]),
        || format_value(metric, count),
    );
    if let Some(target) = &badge.target {
        let shown = if metric.value_type == ValueType::Duration {
            lb::duration_parts(count, lb::MAX_MINUTES_TO_SHOW_IN_PLAYTIME).1
        } else {
            count
        };
        return tr_count(
            &format!("leaderboards.badge_remaining_to_{}", target.kind),
            shown,
            &[
                ("amount", amount.into()),
                ("value", number(target.value).into()),
            ],
        );
    }
    i18n.t_with("leaderboards.badge_remaining", &[("amount", amount.into())])
}

/// A badge card's texts.
struct BadgeText {
    title: String,
    subtitle: String,
    chip: String,
    meta: String,
}

fn badge_text(badge: &lb::Badge, definitions: &[Metric], language: &str) -> BadgeText {
    let i18n = app::i18n();
    let metric = badge.metric.as_deref().map(|id| {
        definitions
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .unwrap_or(Metric {
                id: id.to_string(),
                value_type: ValueType::Count,
                label: id.to_string(),
            })
    });
    let metric_text = metric.as_ref().map(metric_label).unwrap_or_default();
    let game = badge.game_title.clone().unwrap_or_default();
    let title = match badge.kind.as_str() {
        "top_percent" => i18n.t_with(
            "leaderboards.badge_top_percent",
            &[
                ("percent", number(badge.value).into()),
                ("game", game.clone().into()),
            ],
        ),
        "weekly_leader" => i18n.t_with(
            "leaderboards.badge_weekly_leader",
            &[("game", game.clone().into())],
        ),
        "top_rank" => i18n.t_with(
            "leaderboards.badge_top_rank",
            &[
                ("rank", number(badge.value).into()),
                ("game", game.clone().into()),
            ],
        ),
        "friends_podium" => tr_s("leaderboards.badge_friends_podium"),
        _ => tr_count("leaderboards.badge_streak_record", badge.value, &[]),
    };
    let subtitle = match badge.kind.as_str() {
        "streak_record" => tr_s("leaderboards.badge_personal_record"),
        "friends_podium" => [game.clone(), metric_text.clone()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        "weekly_leader" if badge.earned_at.is_none() && badge.current_rank.is_some() => format!(
            "{metric_text} · {}",
            i18n.t_with(
                "leaderboards.you_are_at",
                &[("rank", badge.current_rank.unwrap_or(0).to_string().into())]
            )
        ),
        "weekly_leader" if badge.week.is_some() => format!(
            "{metric_text} · {}",
            i18n.t_with(
                "leaderboards.week_number",
                &[("number", badge.week.unwrap_or(0).to_string().into())]
            )
        ),
        _ => format!(
            "{metric_text} · {}",
            tr_s(&format!("leaderboards.scope_{}", badge.scope))
        ),
    };
    let chip = match badge.kind.as_str() {
        "top_percent" => i18n.t_with(
            "leaderboards.chip_top_percent",
            &[("percent", number(badge.value).into())],
        ),
        "top_rank" => match (badge.current_rank, &badge.earned_at) {
            (Some(rank), Some(_)) => format!("#{rank}"),
            _ => i18n.t_with(
                "leaderboards.chip_top_rank",
                &[("rank", number(badge.value).into())],
            ),
        },
        "streak_record" => tr_count("leaderboards.chip_days", badge.value, &[]),
        _ => ordinal(badge.value as u32),
    };
    BadgeText {
        title,
        subtitle,
        chip,
        meta: badge_meta(badge, metric.as_ref(), language),
    }
}

/// The rank frame's conic gradient at `angle` degrees (0 = up,
/// clockwise): transparent to 190deg, then the frame color, white at 315.
fn conic(angle: f32, frame: gpui::Rgba) -> gpui::Rgba {
    let a = angle.rem_euclid(360.0);
    let white = gpui::Rgba::new(1., 1., 1., 1.);
    let clear = theme::with_alpha(frame, 0.0);
    let stops = [
        (0.0, clear),
        (190.0, clear),
        (290.0, frame),
        (315.0, white),
        (335.0, frame),
        (360.0, clear),
    ];
    for pair in stops.windows(2) {
        let ((a0, c0), (a1, c1)) = (pair[0], pair[1]);
        if a <= a1 {
            let t = if a1 > a0 { (a - a0) / (a1 - a0) } else { 0.0 };
            return theme::mix(c0, c1, t);
        }
    }
    clear
}

/// The rank frame: the soft frame color under a light that runs around the
/// 1.5px border every 4.5s (a rotating conic gradient, painted as short
/// runs of the border colored by their angle).
fn rank_frame(tier: &str, elapsed: f32) -> impl IntoElement {
    let (frame, soft, offset) = match tier {
        "silver" => (hex(0xd0d1d7), 0.34, -2.0 / 3.0),
        "bronze" => (hex(0xd08a52), 0.42, -1.0 / 3.0),
        _ => (hex(0xf3c611), 0.4, 0.0),
    };
    let rotation = ((elapsed / 4.5 - offset).rem_euclid(1.0)) * 360.0;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (x0, y0) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let (cx, cy) = (x0 + w / 2.0, y0 + h / 2.0);
            let t = 1.5;
            window.paint_quad(
                PaintQuad::new(bounds)
                    .background(theme::with_alpha(frame, soft))
                    .corner_radii(gpui::Corners::all(px(4.))),
            );
            // the light, in 3px runs along the border
            let step: f32 = 3.0;
            let mut paint = |x: f32, y: f32, rw: f32, rh: f32| {
                let (mx, my) = (x + rw / 2.0, y + rh / 2.0);
                let angle = (mx - cx).atan2(-(my - cy)).to_degrees();
                let color = conic(angle - rotation, frame);
                if color.alpha > 0.01 {
                    window.paint_quad(
                        PaintQuad::new(gpui::Bounds {
                            origin: point(px(x), px(y)),
                            size: size(px(rw), px(rh)),
                        })
                        .background(color),
                    );
                }
            };
            let mut x = x0 + 3.0;
            while x < x0 + w - 3.0 {
                let rw = step.min(x0 + w - 3.0 - x);
                paint(x, y0, rw, t);
                paint(x, y0 + h - t, rw, t);
                x += step;
            }
            let mut y = y0 + 3.0;
            while y < y0 + h - 3.0 {
                let rh = step.min(y0 + h - 3.0 - y);
                paint(x0, y, t, rh);
                paint(x0 + w - t, y, t, rh);
                y += step;
            }
            // the corners, as small squares
            for (x, y) in [
                (x0 + 1.0, y0 + 1.0),
                (x0 + w - 3.0, y0 + 1.0),
                (x0 + 1.0, y0 + h - 3.0),
                (x0 + w - 3.0, y0 + h - 3.0),
            ] {
                paint(x, y, 2.0, 2.0);
            }
            // the card inside
            window.paint_quad(
                PaintQuad::new(gpui::Bounds {
                    origin: point(px(x0 + t), px(y0 + t)),
                    size: size(px(w - 2.0 * t), px(h - 2.0 * t)),
                })
                .background(hex(theme::BACKGROUND))
                .corner_radii(gpui::Corners::all(px(2.5))),
            );
        },
    )
    .absolute()
    .inset_0()
}

fn panel() -> Div {
    div()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
}

fn panel_title(text: SharedString) -> Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
}

impl LeaderboardsPage {
    fn block_error(
        &self,
        id: &'static str,
        retry: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .py(px(40.))
            .px(px(16.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::MUTED))
                    .child(tr("leaderboards.error_title")),
            )
            .child(
                div()
                    .max_w(px(360.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .text_center()
                    .child(tr("leaderboards.error_description")),
            )
            .child(
                div().pt(px(8.)).child(
                    button(id, ButtonTheme::Outline)
                        .small(true)
                        .label(tr("leaderboards.retry"))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            retry(page, cx);
                            page.ensure_loaded(cx);
                            cx.notify();
                        })),
                ),
            )
    }

    /// The viewer's value and rank in every category.
    fn mine_card(&mut self, viewer: Option<&lb::User>, cx: &mut Context<Self>) -> AnyElement {
        let banner = self.image(
            viewer.and_then(|v| v.background_image_url.as_deref()),
            Pic::Header,
            cx,
        );
        let avatar_img = self.image(
            viewer.and_then(|v| v.profile_image_url.as_deref()),
            Pic::Avatar,
            cx,
        );
        let has_banner = banner.is_some();
        let metrics = self.metrics.data.clone().unwrap_or_default();
        // the same places as the rail, where tied players share the better one
        let standings = self.standings();
        let pending = self.rival.loading && standings.is_none();
        let failed = !self.rival.loading && self.rival.error && standings.is_none();
        let base = hex(0x444444);
        let count = metrics.len();
        let mut rows = Vec::new();
        for (i, metric) in metrics.iter().enumerate() {
            let ranking = standings
                .as_ref()
                .and_then(|places| places.get(&metric.id).copied());
            let placeholder = if pending { "" } else { "–" };
            let value = if failed {
                tr_s("leaderboards.leader_error")
            } else {
                ranking
                    .map(|(_, value)| format_value(metric, value))
                    .unwrap_or_else(|| placeholder.into())
            };
            let rank = ranking
                .map(|(rank, _)| ordinal(rank))
                .unwrap_or_else(|| placeholder.into());
            let group: SharedString = format!("mine-{}", metric.id).into();
            let id = metric.id.clone();
            let last = i + 1 == count;
            let ink = |id: String, child: AnyElement| {
                div()
                    .id(SharedString::from(id))
                    .text_color(hex(theme::BODY))
                    .transitions(|t| {
                        t.text_color(gpui::MotionDurationExt::with_easing(
                            gpui::millis(200),
                            theme::ease,
                        ))
                    })
                    .group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
                    .child(child)
            };
            let cell = |text: String, failed: bool| -> AnyElement {
                if pending {
                    skeleton(Some(48.), 13., 4., self.started, base).into_any_element()
                } else {
                    div()
                        .text_size(px(if failed {
                            theme::SMALL_SIZE
                        } else {
                            theme::HINT_SIZE
                        }))
                        .when(failed, |d| d.text_color(hex(theme::MUTED)))
                        .child(text)
                        .into_any_element()
                }
            };
            rows.push(
                div()
                    .id(SharedString::from(format!("mine-row-{}", metric.id)))
                    .group(group.clone())
                    .flex_1()
                    .min_h(px(44.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(!last, |d| d.border_b_1().border_color(theme::border()))
                    .on_click(cx.listener(move |page, _, _, cx| page.open_metric(&id, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(metric_icon(&metric.id))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(theme::BODY))
                                    .group_hover(group.clone(), |s| {
                                        s.text_color(hex(theme::MUTED))
                                    }),
                            )
                            .child(ink(
                                format!("mine-label-{}", metric.id),
                                div()
                                    .text_size(px(theme::HINT_SIZE))
                                    .child(metric_label(metric))
                                    .into_any_element(),
                            )),
                    )
                    .child(div().px(px(16.)).flex().justify_end().child(ink(
                        format!("mine-value-{}", metric.id),
                        cell(value, failed),
                    )))
                    .child(
                        div()
                            .pl(px(48.))
                            .min_w(px(96.))
                            .flex()
                            .justify_end()
                            .child(ink(format!("mine-rank-{}", metric.id), cell(rank, false))),
                    ),
            );
        }
        let head = |text: String| {
            div()
                .text_size(px(theme::TINY_SIZE))
                .font_weight(FontWeight::BOLD)
                .letter_spacing(px(0.88))
                .text_color(hex(theme::BODY))
                .child(text.to_uppercase())
        };
        let header_shade = |a0: f32, a1: f32| {
            linear_gradient(
                180.,
                linear_color_stop(theme::with_alpha(hex(theme::BACKGROUND), a0), 0.),
                linear_color_stop(theme::with_alpha(hex(theme::BACKGROUND), a1), 1.),
            )
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(hex(theme::BACKGROUND))
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .pt(px(32.))
                    .pb(px(16.))
                    .px(px(16.))
                    .when(!has_banner, |d| {
                        d.border_b_1().border_color(theme::border())
                    })
                    .children(banner.map(|b| {
                        img(b)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded_t(px(4.))
                            .object_fit(gpui::ObjectFit::Cover)
                    }))
                    .when(has_banner, |d| {
                        // 180deg .15 / .85 (75%) / 1
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .w_full()
                                        .h(gpui::relative(0.75))
                                        .bg(header_shade(0.15, 0.85)),
                                )
                                .child(div().w_full().flex_1().bg(header_shade(0.85, 1.0))),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(avatar(avatar_img, 48., false))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(panel_title(tr("leaderboards.mine_week_title")))
                                    .child(
                                        div()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::BODY))
                                            .child(
                                                viewer
                                                    .map(|v| {
                                                        crate::app::collapse_spaces(&v.display_name)
                                                    })
                                                    .unwrap_or_default(),
                                            ),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .px(px(16.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(36.))
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(theme::border())
                            .child(
                                div()
                                    .flex_1()
                                    .child(head(tr_s("leaderboards.metric_label"))),
                            )
                            .child(
                                div()
                                    .px(px(16.))
                                    .child(head(tr_s("leaderboards.column_value"))),
                            )
                            .child(
                                div()
                                    .pl(px(48.))
                                    .flex()
                                    .justify_end()
                                    .child(head(tr_s("leaderboards.column_rank"))),
                            ),
                    )
                    .children(rows),
            )
            .when(failed, |d| {
                d.child(
                    div().p(px(8.)).flex().justify_center().child(
                        button("mine-retry", ButtonTheme::Outline)
                            .small(true)
                            .label(tr("leaderboards.retry"))
                            .on_click(cx.listener(|page, _, _, cx| page.retry_all(cx))),
                    ),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::border()),
            )
            .into_any_element()
    }

    /// The friends' streaks panel.
    fn friends_panel(
        &mut self,
        viewer_id: Option<&str>,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let friends = self.friends.data.clone();
        let state = if self.friends.loading && friends.is_none() {
            "loading"
        } else if self.friends.error || friends.is_none() {
            "error"
        } else if friends
            .as_ref()
            .is_some_and(|f| f.iter().all(|i| Some(i.user.id.as_str()) == viewer_id))
        {
            "empty"
        } else {
            "ready"
        };
        let mut column = div()
            .h_full()
            .pt(px(16.))
            .pb(px(16.))
            .pl(px(16.))
            .pr(px(7.))
            .flex()
            .flex_col()
            .gap(px(16.));
        if state != "empty" {
            column = column.child(
                div()
                    .pr(px(9.))
                    .child(panel_title(tr("leaderboards.friends_streak"))),
            );
        }
        let base = hex(0x444444);
        match state {
            "loading" => {
                column = column.child(
                    div()
                        .pr(px(9.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children((0..6).map(|_| skeleton(None, 72., 4., self.started, base))),
                );
            }
            "error" => {
                column = column.child(
                    div()
                        .flex_1()
                        .pr(px(25.))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(self.block_error(
                            "friends-retry",
                            |page, _| {
                                page.friends.key.clear();
                                page.friends.error = false;
                            },
                            cx,
                        )),
                );
            }
            "empty" => {
                column = column.child(
                    div()
                        .flex_1()
                        .pl(px(16.))
                        .pr(px(25.))
                        .py(px(40.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon("people-24"))
                                .size(px(32.))
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::MUTED))
                                .text_center()
                                .child(tr("leaderboards.empty_friend_streaks_title")),
                        )
                        .child(
                            div()
                                .max_w(px(360.))
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .text_center()
                                .child(tr("leaderboards.empty_friend_streaks_description")),
                        )
                        .child(
                            div().pt(px(8.)).child(
                                button("friends-find", ButtonTheme::Primary)
                                    .label(tr("leaderboards.find_friends"))
                                    .on_click(cx.listener(|page, _, _, cx| page.find_friends(cx))),
                            ),
                        ),
                );
            }
            _ => {
                let others: Vec<lb::FriendStreak> = friends
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|f| Some(f.user.id.as_str()) != viewer_id)
                    .collect();
                let total = others.len();
                let mut cards = Vec::new();
                for f in others.iter().take(self.friends_visible) {
                    let banner = self.image(f.user.background_image_url.as_deref(), Pic::Row, cx);
                    let avatar_img =
                        self.image(f.user.profile_image_url.as_deref(), Pic::Avatar, cx);
                    let has_banner = banner.is_some();
                    cards.push(
                        div()
                            .relative()
                            .h(px(72.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .children(banner.map(|b| {
                                img(b)
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .rounded(px(4.))
                                    .object_fit(gpui::ObjectFit::Cover)
                            }))
                            .when(has_banner, |d| {
                                d.child(div().absolute().inset_0().rounded(px(4.)).bg(
                                    linear_gradient(
                                        90.,
                                        linear_color_stop(theme::black(0.75), 0.),
                                        linear_color_stop(theme::black(0.3), 1.),
                                    ),
                                ))
                            })
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .px(px(16.))
                                    .py(px(8.))
                                    .flex()
                                    .items_center()
                                    .gap(px(16.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .relative()
                                                    .size(px(40.))
                                                    .child(avatar(avatar_img, 40., false))
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .left(px(28.))
                                                            .top(px(28.))
                                                            .size(px(12.))
                                                            .rounded_full()
                                                            .border_2()
                                                            .border_color(hex(theme::BACKGROUND))
                                                            .bg(if f.online {
                                                                hex(theme::SUCCESS)
                                                            } else {
                                                                hex(0x6d6d6d)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .child(
                                                        div()
                                                            .overflow_hidden()
                                                            .whitespace_nowrap()
                                                            .text_ellipsis()
                                                            .text_size(px(theme::HINT_SIZE))
                                                            .text_color(hex(theme::MUTED))
                                                            .child(crate::app::collapse_spaces(
                                                                &f.user.display_name,
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(theme::TINY_SIZE))
                                                            .text_color(theme::with_alpha(
                                                                hex(theme::BODY),
                                                                0.7,
                                                            ))
                                                            .child(tr(if f.online {
                                                                "leaderboards.online"
                                                            } else {
                                                                "leaderboards.offline"
                                                            })),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(tr_count(
                                                "leaderboards.days_count",
                                                f.days,
                                                &[],
                                            )),
                                    ),
                            ),
                    );
                }
                let list = div()
                    .pr(px(9.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(cards)
                    .when(total > self.friends_visible, |d| {
                        d.child(
                            button("friends-more", ButtonTheme::Outline)
                                .label(tr("leaderboards.show_more"))
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.friends_visible += lb::FRIEND_STREAK_PAGE_SIZE;
                                    // the list follows to the new rows
                                    let target =
                                        ((page.friends_visible as f32 - 6.0) * 80.0).max(0.0);
                                    page.friends_scroll.scroll_to(target);
                                    cx.notify();
                                })),
                        )
                    });
                let max = self.friends_scroll.max();
                let offset = self.friends_scroll.offset(now);
                let at_end = offset >= max - 1.0;
                let body = self.friends_scroll.render(now, window, list);
                column = column.child(
                    div()
                        .id("friends-list")
                        .relative()
                        .flex_1()
                        .min_h(px(520.))
                        .on_scroll_wheel(cx.listener(|page, ev: &ScrollWheelEvent, _, cx| {
                            if page.friends_scroll.wheel(ev) {
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                        .child(body)
                        // --more-below: mask-image: linear-gradient(to bottom,
                        // #000 calc(100% - 72px), transparent)
                        .when(max > 0.0 && !at_end, |d| {
                            d.mask(gpui::EdgeMask::new().bottom(px(0.), px(72.)))
                        }),
                );
            }
        }
        panel()
            .flex_1()
            .min_w_0()
            .min_h(px(520.))
            .child(column)
            .into_any_element()
    }

    /// The streaks and the play heatmap with its tooltip.
    fn activity_card(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let state = if self.activity.loading && self.activity.data.is_none() {
            "loading"
        } else if self.activity.error || self.activity.data.is_none() {
            "error"
        } else {
            "ready"
        };
        let mut column = div().p(px(16.)).flex().flex_col().gap(px(16.));
        let mut title_row = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(panel_title(tr("leaderboards.activity_title")))
            .child(div().flex_1());
        let activity = self.activity.data.clone();
        if let (Some(activity), "ready") = (&activity, state) {
            let streak = |label: SharedString, value: f64| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(label),
                    )
                    .child(
                        div()
                            .h(px(22.))
                            .flex()
                            .items_center()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(value.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(tr_count("leaderboards.days_unit", value, &[])),
                    )
            };
            title_row = title_row.child(
                div()
                    .pr(px(16.))
                    .flex()
                    .gap(px(16.))
                    .child(streak(
                        tr("leaderboards.streak_current"),
                        activity.current_streak,
                    ))
                    .child(streak(tr("leaderboards.streak_best"), activity.best_streak)),
            );
        }
        column = column.child(title_row);
        match (state, activity) {
            ("loading", _) => {
                column = column.child(skeleton(None, 150., 4., self.started, hex(0x444444)));
            }
            ("ready", Some(activity)) => {
                column = column.child(self.heatmap(&activity, width - 34.0, cx));
            }
            _ => {
                column = column.child(self.block_error(
                    "activity-retry",
                    |page, _| {
                        page.activity.key.clear();
                        page.activity.error = false;
                    },
                    cx,
                ));
            }
        }
        panel().child(column).into_any_element()
    }

    fn heatmap(
        &mut self,
        activity: &lb::PlayActivity,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let language = app::i18n().language().to_string();
        // today (UTC)
        let utc_day = app::now_ms().div_euclid(lb::DAY_MS) * lb::DAY_MS;
        let heatmap = lb::build_heatmap(&activity.days, utc_day, activity.weeks);
        let layout = lb::heatmap_layout(
            (width > 0.0).then_some(width as f64),
            heatmap.len() / lb::DAYS_PER_WEEK,
        );
        let cells = heatmap[heatmap.len() - layout.weeks * lb::DAYS_PER_WEEK..].to_vec();
        let cell = layout.cell_size as f32;
        let step = cell + HEAT_GAP;
        let weeks = layout.weeks;
        let body_w = layout.width as f32;
        let months = lb::heatmap_months(&cells);
        let grid_w = weeks as f32 * step - HEAT_GAP;
        let grid_h = 7.0 * step - HEAT_GAP;
        let hover = self.heat_hover.filter(|&i| i < cells.len());
        let (seconds, played) = lb::sum_heatmap(&cells);
        let i18n = app::i18n();
        let total = match lb::heatmap_total(seconds, played) {
            lb::HeatTotal::None => tr_s("leaderboards.activity_empty"),
            lb::HeatTotal::Minutes(minutes) => tr_count(
                "leaderboards.activity_total_minutes",
                played as f64,
                &[("minutes", (minutes as i64).to_string().into())],
            ),
            lb::HeatTotal::Hours(hours) => tr_count(
                "leaderboards.activity_total",
                played as f64,
                &[("hours", number(hours).into())],
            ),
        };
        let _ = &i18n;
        let tip = hover.filter(|&i| !cells[i].is_future).map(|i| {
            let summary = cell_summary(&cells[i], &language);
            let cx_ = 36.0 + (i / 7) as f32 * step + cell / 2.0;
            let cy = 18.0 + (i % 7) as f32 * step;
            let below = i % 7 < 2;
            (summary, cx_, cy, below)
        });
        // a tip not measured yet: draw again once it is
        if tip
            .as_ref()
            .is_some_and(|t| self.heat_tip_w.borrow().0 != t.0.to_string())
        {
            cx.notify();
        }
        let grid = div()
            .id("heat-grid")
            .absolute()
            .left(px(36.))
            .top(px(18.))
            .w(px(grid_w))
            .h(px(grid_h))
            .on_mouse_move(cx.listener(move |page, ev: &MouseMoveEvent, _, cx| {
                let Some(bounds) = page.heat_bounds.get() else {
                    return;
                };
                let x = f32::from(ev.position.x - bounds.origin.x);
                let y = f32::from(ev.position.y - bounds.origin.y);
                let column = (x / step).floor();
                let row = (y / step).floor();
                let in_gap = x - column * step > cell || y - row * step > cell;
                let index = column as i64 * 7 + row as i64;
                // in the gaps between cells the tip stays on its cell
                if in_gap && row <= 6.0 && x >= 0.0 && y >= 0.0 {
                    return;
                }
                let next = if row > 6.0
                    || x < 0.0
                    || y < 0.0
                    || index < 0
                    || index as usize >= weeks * 7
                {
                    None
                } else {
                    Some(index as usize)
                };
                if page.heat_hover != next {
                    page.heat_hover = next;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                if !hovered && page.heat_hover.is_some() {
                    page.heat_hover = None;
                    cx.notify();
                }
            }))
            .child({
                let cell_bounds = self.heat_bounds.clone();
                canvas(move |b, _, _| cell_bounds.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
            })
            .children(cells.iter().enumerate().map(|(i, c)| {
                let hovered = hover == Some(i) && !c.is_future;
                div()
                    .absolute()
                    .left(px((i / 7) as f32 * step))
                    .top(px((i % 7) as f32 * step))
                    .size(px(cell))
                    .rounded(px(2.))
                    .when(!c.is_future, |d| {
                        d.bg(heat_color(c.level)).shadow(heat_glow(c.level))
                    })
                    .when(c.is_today || hovered, |d| {
                        d.border_1().border_color(if c.is_today {
                            hex(theme::MUTED)
                        } else {
                            white(0.6)
                        })
                    })
            }));
        let legend = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(tr("leaderboards.legend_less")),
            )
            .children([0u8, 1, 2, 3].map(|level| {
                div()
                    .size(px(12.))
                    .rounded(px(2.))
                    .bg(heat_color(level))
                    .shadow(heat_glow(level))
            }))
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(tr("leaderboards.legend_more")),
            );
        let body_h = 14.0 + 4.0 + 7.0 * cell + 6.0 * HEAT_GAP + 12.0 + 17.0;
        let body = div()
            .relative()
            .w(px(body_w))
            .h(px(body_h))
            .children(months.iter().map(|(week, date)| {
                div()
                    .absolute()
                    .left(px(36.0 + *week as f32 * step))
                    .top_0()
                    .h(px(14.))
                    .text_size(px(theme::TINY_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(intl::capitalize(&intl::month_short(&language, *date)))
            }))
            .children((0..7).filter(|i| [0, 2, 4].contains(i)).map(|i| {
                div()
                    .absolute()
                    .left_0()
                    .top(px(18.0 + i as f32 * step))
                    .w(px(30.))
                    .h(px(cell))
                    .flex()
                    .items_center()
                    .text_size(px(theme::TINY_SIZE))
                    .text_color(hex(theme::BODY))
                    .child(intl::capitalize(&intl::weekday_short(&language, i)))
            }))
            .child(grid)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(17.))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(total),
                    )
                    .child(div().flex_1())
                    .child(legend),
            )
            .children(tip.map(|(label, cx_, cy, below)| {
                // the heatmap tooltip: kept inside the card near its edges,
                // placed by its measured width (unseen until measured)
                let measured = self.heat_tip_w.clone();
                let known = {
                    let m = measured.borrow();
                    (m.0 == label.to_string()).then_some(m.1)
                };
                let w = known.unwrap_or(0.0).min(280.0);
                let key = label.to_string();
                let left = if cx_ < 150.0 {
                    cx_ - 12.0
                } else if body_w - cx_ < 150.0 {
                    cx_ - w + 12.0
                } else {
                    cx_ - w / 2.0
                };
                div()
                    .absolute()
                    .left(px(left))
                    .when(below, |d| d.top(px(cy + cell + 6.0)))
                    .when(!below, |d| d.bottom(px(body_h - cy + 6.0)))
                    .max_w(px(280.))
                    .p(px(8.))
                    .rounded(px(6.))
                    .opacity(if known.is_some() { 1.0 } else { 0.0 })
                    .child(
                        canvas(
                            move |b, _, _| {
                                *measured.borrow_mut() = (key, f32::from(b.size.width));
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .border_1()
                    .border_color(white(0.15))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .shadow(vec![
                        BoxShadow::new(px(0.), px(8.), theme::black(0.5)).blur_radius(px(24.)),
                    ])
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::MUTED))
                    .child(label)
            }));
        div().flex().justify_center().child(body).into_any_element()
    }

    /// Earned and locked badges, 8 at first.
    fn badges_section(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let columns = (((width + 12.0) / 292.0).floor() as usize).max(1);
        // floored: a fraction over the row would wrap the last card
        let card_w = ((width - (columns as f32 - 1.0) * 12.0) / columns as f32).floor();
        let state = if self.badges.loading && self.badges.data.is_none() {
            "loading"
        } else if self.badges.error || self.badges.data.is_none() {
            "error"
        } else {
            "ready"
        };
        let badges = self.badges.data.clone();
        let count = badges.as_ref().map(|b| {
            app::i18n().t_with(
                "leaderboards.badges_count",
                &[
                    ("earned", number(b.earned).into()),
                    ("total", number(b.total).into()),
                ],
            )
        });
        let mut column = div().flex().flex_col().gap(px(12.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .child(panel_title(tr("leaderboards.badges_title"))),
                )
                .children(count.map(|c| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(c)
                })),
        );
        let grid = |cards: Vec<AnyElement>| {
            div().flex().flex_wrap().gap(px(12.)).children(
                cards
                    .into_iter()
                    .map(|c| div().w(px(card_w)).h(px(86.)).child(c)),
            )
        };
        match (state, badges) {
            ("loading", _) => {
                let base = hex(0x444444);
                column = column.child(grid(
                    (0..6)
                        .map(|_| skeleton(None, 86., 4., self.started, base).into_any_element())
                        .collect(),
                ));
            }
            ("ready", Some(badges)) => {
                let mut definitions = self.metrics.data.clone().unwrap_or_default();
                definitions.extend(self.game_metrics.data.clone().unwrap_or_default());
                let language = app::i18n().language().to_string();
                let elapsed = self.started.elapsed().as_secs_f32();
                let shown: Vec<lb::Badge> = badges
                    .badges
                    .iter()
                    .take(if self.badges_expanded {
                        usize::MAX
                    } else {
                        lb::BADGES_PAGE_SIZE
                    })
                    .cloned()
                    .collect();
                let mut animating = false;
                let mut cards = Vec::new();
                for badge in &shown {
                    let text = badge_text(badge, &definitions, &language);
                    let locked = badge.earned_at.is_none();
                    let ring = !locked && badge.tier != "streak";
                    let streak_lit = badge.tier == "streak" && !locked;
                    animating |= ring;
                    let cover = self.image(badge.cover_image_url.as_deref(), Pic::Icon, cx);
                    let chip_bg: Div = div().h(px(18.)).px(px(8.)).rounded(px(6.));
                    let chip_bg = if locked {
                        chip_bg.bg(hex(0x262626))
                    } else {
                        match badge.tier.as_str() {
                            "silver" => chip_bg.bg(hex(0xd0d1d7)),
                            "bronze" => chip_bg.bg(hex(0xd08a52)),
                            "streak" => chip_bg.bg(linear_gradient(
                                90.,
                                linear_color_stop(hex(0x22c7ee), 0.),
                                linear_color_stop(hex(0xb05cff), 1.),
                            )),
                            _ => chip_bg.bg(hex(0xf3c611)),
                        }
                    };
                    let progress = lb::badge_progress(badge) as f32;
                    cards.push(
                        div()
                            .relative()
                            .size_full()
                            .rounded(px(4.))
                            .bg(hex(theme::BACKGROUND))
                            .when(streak_lit, |d| {
                                d.shadow(vec![BoxShadow::new(px(0.), px(0.), theme::rgba8(106, 140, 255, 0.12)).blur_radius(px(24.))])
                            })
                            .when(ring, |d| d.child(rank_frame(&badge.tier, elapsed)))
                            .when(streak_lit, |d| {
                                // 90deg #22c7ee / #6a8cff / #b05cff, 1.5px
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(4.))
                                        .overflow_hidden()
                                        .flex()
                                        .child(div().h_full().w(gpui::relative(0.5)).bg(linear_gradient(
                                            90.,
                                            linear_color_stop(hex(0x22c7ee), 0.),
                                            linear_color_stop(hex(0x6a8cff), 1.),
                                        )))
                                        .child(div().h_full().flex_1().bg(linear_gradient(
                                            90.,
                                            linear_color_stop(hex(0x6a8cff), 0.),
                                            linear_color_stop(hex(0xb05cff), 1.),
                                        ))),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .inset(px(1.5))
                                        .rounded(px(2.5))
                                        .bg(hex(theme::BACKGROUND)),
                                )
                            })
                            .when(!ring && !streak_lit, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(if locked { white(0.15) } else { white(0.34) }),
                                )
                            })
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .p(px(13.))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .relative()
                                            .size(px(56.))
                                            .flex_none()
                                            .child(
                                                div()
                                                    .size_full()
                                                    .rounded(px(4.))
                                                    .overflow_hidden()
                                                    .bg(hex(0x1a1a1a))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .when(locked, |d| d.opacity(0.45))
                                                    .children(cover.map(|c| {
                                                        img(c).rounded(px(4.)).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover)
                                                    }))
                                                    .when(badge.kind == "streak_record", |d| {
                                                        if locked {
                                                            d.child(
                                                                svg()
                                                                    .path(icon("streak-flame-fill"))
                                                                    .size(px(24.))
                                                                    .text_color(hex(theme::WARNING)),
                                                            )
                                                        } else {
                                                            d.child(img("images/leaderboards/streak-flame.svg").size(px(24.)))
                                                        }
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .left_0()
                                                    .right_0()
                                                    .top(px(46.))
                                                    .flex()
                                                    .justify_center()
                                                    .child(
                                                        chip_bg
                                                            .flex()
                                                            .items_center()
                                                            .text_size(px(theme::TINY_SIZE))
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(if locked {
                                                                hex(theme::BODY)
                                                            } else {
                                                                hex(theme::DARK_BACKGROUND)
                                                            })
                                                            .child(text.chip),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .justify_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(if locked { hex(theme::BODY) } else { hex(theme::MUTED) })
                                                    .child(text.title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(theme::SMALL_SIZE))
                                                    .text_color(hex(theme::BODY))
                                                    .child(text.subtitle),
                                            )
                                            .map(|d| {
                                                if locked {
                                                    d.child(
                                                        div()
                                                            .pt(px(2.))
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(8.))
                                                            .child(
                                                                div()
                                                                    .flex_1()
                                                                    .h(px(4.))
                                                                    .rounded(px(2.))
                                                                    .bg(theme::border())
                                                                    .overflow_hidden()
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .w(gpui::relative((progress / 100.0).clamp(0.0, 1.0)))
                                                                            .rounded(px(2.))
                                                                            .bg(linear_gradient(
                                                                                90.,
                                                                                linear_color_stop(hex(0x22c7ee), 0.),
                                                                                linear_color_stop(hex(0xb05cff), 1.),
                                                                            )),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(theme::TINY_SIZE))
                                                                    .text_color(hex(theme::BODY))
                                                                    .child(text.meta),
                                                            ),
                                                    )
                                                } else {
                                                    d.child(
                                                        div()
                                                            .text_size(px(theme::SMALL_SIZE))
                                                            .text_color(hex(theme::BODY))
                                                            .child(text.meta),
                                                    )
                                                }
                                            }),
                                    ),
                            )
                            .into_any_element(),
                    );
                }
                if animating {
                    window.request_animation_frame();
                    crate::shell::animating();
                }
                let _ = now;
                column = column.child(grid(cards));
                if !self.badges_expanded && badges.badges.len() > lb::BADGES_PAGE_SIZE {
                    column = column.child(
                        div().flex().justify_center().child(
                            button("badges-more", ButtonTheme::Outline)
                                .label(tr("leaderboards.show_more"))
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.badges_expanded = true;
                                    cx.notify();
                                })),
                        ),
                    );
                }
            }
            _ => {
                column = column.child(self.block_error(
                    "badges-retry",
                    |page, _| {
                        page.badges.key.clear();
                        page.badges.error = false;
                    },
                    cx,
                ));
            }
        }
        column.into_any_element()
    }

    /// The viewer's card and friends' streaks side by side (one
    /// column when narrow), the activity card, then the badges.
    pub(super) fn render_stats(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewer = crate::services::leaderboards::viewer();
        let viewer_id = viewer.as_ref().map(|v| v.id.clone());
        // __stats-grid: repeat(auto-fit, minmax(320px, 1fr)) with two cards,
        // so the empty tracks collapse and the cards share the row
        let columns = (((width + 24.0) / 344.0).floor() as usize).clamp(1, 2);
        let column_w = ((width - (columns as f32 - 1.0) * 24.0) / columns as f32).floor();
        let mine = self.mine_card(viewer.as_ref(), cx);
        let friends = self.friends_panel(viewer_id.as_deref(), now, window, cx);
        let top = if columns > 1 {
            div()
                .flex()
                .gap(px(24.))
                .child(div().w(px(column_w)).flex().child(mine))
                .child(div().w(px(column_w)).flex().child(friends))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(div().w(px(column_w)).flex().child(mine))
                .child(div().w(px(column_w)).flex().child(friends))
        };
        let signed_in = Self::signed_in(cx);
        let show_badges = signed_in && crate::services::features::enabled(super::LEADER_BADGES);
        div()
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(top)
            .child(self.activity_card(width, cx))
            .when(show_badges, |d| {
                d.child(self.badges_section(width, now, window, cx))
            })
            .into_any_element()
    }
}
