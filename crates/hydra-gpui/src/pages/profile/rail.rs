//! The right rail: stats, badges, recent activity and friends, each in a
//! collapsible section (300ms open/close, 200ms chevron), and the report
//! link.

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Transformation, Window, canvas, div, img, millis, prelude::*, px, radians, svg,
};
use hydra_core::profile;
use serde_json::Value;

use super::hero::visibility_badge;
use super::{ProfilePage, flag, format_number, game_details_path, num, opt_text, play_time, text};
use crate::app::{self, tr};
use crate::assets::icon;
use crate::nav::NavEvent;
use crate::theme::{self, black, ease, hex, white};

/// A bordered square, the person glyph without a picture.
pub(super) fn profile_avatar(
    image: Option<impl Into<gpui::ImageSource>>,
    has_source: bool,
    size: f32,
) -> Div {
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::BACKGROUND))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| {
            if has_source {
                d.child(
                    div()
                        .absolute()
                        .inset(px(1.))
                        .rounded(px(4.))
                        .overflow_hidden()
                        // img.profile-avatar__image: the theme's radius
                        // clips the cover, its border and shadow frame it
                        .map(|d| {
                            crate::custom_theme::apply::base(
                                d,
                                crate::custom_theme::slot::PROFILE_AVATAR_IMAGE,
                            )
                        })
                        .children(image.map(|i| crate::components::cover::cover_rounded(i, 3.0))),
                )
            } else {
                d.child(
                    svg()
                        .path(icon("person"))
                        .size(px(size * 0.7))
                        .text_color(hex(theme::MUTED)),
                )
            }
        })
}

/// top_percentile with the API's number as JS prints it.
fn percentile(value: &Value) -> String {
    let p = num(value, "topPercentile");
    let shown = if p.fract() == 0.0 {
        format!("{}", p as i64)
    } else {
        format!("{p}")
    };
    app::i18n().t_with(
        "user_profile.top_percentile",
        &[("percentile", shown.into())],
    )
}

/// `a.link.<slot>`: a recent game or a friend row.
fn list_link(id: impl Into<gpui::ElementId>, slot: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .map(crate::components::focus::keyboard_link)
        .relative()
        .rounded(px(4.))
        .bg(white(0.0))
        .map(|d| crate::custom_theme::apply::surface(d, slot, 4.))
        .transitions(|t| {
            crate::custom_theme::apply::eased(t.bg(millis(100).with_easing(ease)), slot)
        })
        .hover(move |s| crate::custom_theme::apply::hover(s.bg(white(0.15)), slot))
        .cursor_pointer()
}

/// The rail's Level box's section state (after the Missions sidebar's).
pub(super) const LEVEL_SECTION: usize = 7;

impl ProfilePage {
    /// A section: a header that folds the body (300ms), its chevron
    /// turning (200ms), an optional count and action link.
    pub(super) fn section(
        &mut self,
        index: usize,
        title: SharedString,
        count: Option<i64>,
        action: Option<(SharedString, &'static str)>,
        body: AnyElement,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.section_open[index];
        let tween = &mut self.section_tweens[index];
        tween.set(if open { 1.0 } else { 0.0 }, now);
        if tween.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let openness = tween.value(now);
        let body_h = self.section_heights.get(&index).copied().unwrap_or(0.0);
        let cell = self.section_cells[index].clone();
        let header_h = if count.is_some() { 25.0 } else { 19.0 } + 40.0;
        // button.profile-section__button (the header row here)
        let button_slot = crate::custom_theme::slot::PROFILE_SECTION_BUTTON;
        let button_fg =
            crate::custom_theme::apply::text_color(button_slot).unwrap_or(hex(theme::MUTED));
        // the box inside .profile-section__body
        let box_slot = match index {
            0 => Some(crate::custom_theme::slot::USER_STATS),
            2 => Some(crate::custom_theme::slot::RECENT_GAMES),
            3 => Some(crate::custom_theme::slot::FRIENDS_BOX),
            _ => None,
        };
        div()
            .relative()
            .rounded(px(12.))
            .bg(hex(theme::BACKGROUND))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), black(0.1)).blur_radius(px(12.)),
            ])
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::PROFILE_SECTION,
                    12.,
                )
            })
            .p(px(1.))
            .flex()
            .flex_col()
            .child(
                div()
                    .id(("profile-section", index))
                    .map(crate::components::focus::keyboard_button)
                    .h(px(header_h))
                    .pl(px(16.))
                    .pr(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded_t(px(11.))
                    .when(openness <= 0.0, |d| d.rounded_b(px(11.)))
                    .map(|d| crate::custom_theme::apply::surface(d, button_slot, 11.))
                    .hover(move |s| {
                        crate::custom_theme::apply::hover(s.bg(white(0.1)), button_slot)
                    })
                    .cursor_pointer()
                    .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.section_open[index] = !page.section_open[index];
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path(icon("chevron-down"))
                            .size(px(16.))
                            .text_color(button_fg)
                            .with_transformation(Transformation::rotate(radians(
                                std::f32::consts::PI * openness,
                            ))),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(button_fg)
                            .map(|d| crate::custom_theme::apply::text(d, button_slot))
                            .child(title),
                    )
                    .children(count.map(|n| {
                        div()
                            .h(px(25.))
                            .min_w(px(24.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .bg(white(0.1))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(0.7))
                            .child(n.to_string())
                    }))
                    .child(div().flex_1())
                    .children(action.map(|(label, glyph)| {
                        div()
                            .id(("profile-section-action", index))
                            .map(crate::components::focus::keyboard_button)
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .hover(|s| s.text_color(hex(theme::MUTED)))
                            .underline()
                            .on_click(cx.listener(|page, _, _, cx| {
                                cx.stop_propagation();
                                page.open_add_friend(cx);
                            }))
                            .child(
                                svg()
                                    .path(icon(glyph))
                                    .size(px(16.))
                                    .text_color(hex(theme::BODY)),
                            )
                            .child(label)
                    })),
            )
            .child(
                div()
                    .relative()
                    .h(px(body_h * openness))
                    .overflow_hidden()
                    .rounded_b(px(11.))
                    .bg(hex(theme::DARK_BACKGROUND))
                    .when_some(box_slot, |d, slot| {
                        crate::custom_theme::apply::surface(d, slot, 11.)
                    })
                    .child(
                        div().relative().child(body).child(
                            canvas(
                                move |b, _, _| cell.set(Some(f32::from(b.size.height))),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        ),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(white(0.05)),
            )
            .into_any_element()
    }

    /// user-stats__list-item: 8px in, 4px corners, white 15% on hover (0.1s).
    fn stat_row(title: &SharedString) -> gpui::Stateful<Div> {
        div()
            .id(SharedString::from(format!("profile-stat-{title}")))
            .relative()
            .h(px(62.))
            .p(px(8.))
            .rounded(px(4.))
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::USER_STATS_ITEM,
                    4.,
                )
            })
            .transitions(|t| {
                crate::custom_theme::apply::eased(
                    t.bg(gpui::millis(100).with_easing(theme::ease)),
                    crate::custom_theme::slot::USER_STATS_ITEM,
                )
            })
            .hover(|s| {
                crate::custom_theme::apply::hover(
                    s.bg(theme::white(0.15)),
                    crate::custom_theme::slot::USER_STATS_ITEM,
                )
            })
    }

    fn stat_item(
        title: SharedString,
        glyph: &'static str,
        glyph_size: f32,
        value: String,
        percentile: String,
    ) -> gpui::Stateful<Div> {
        let percentile_id = SharedString::from(format!("stat-percentile-{title}"));
        Self::stat_row(&title)
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .h(px(18.))
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    // h3.user-stats__list-title
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H3)
                    })
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::USER_STATS_TITLE,
                        )
                    })
                    .child(title),
            )
            .child(
                div()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    // div.user-stats__stats-row
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::USER_STATS_ROW,
                            0.,
                        )
                    })
                    .child(
                        // p.user-stats__list-description
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .map(|d| {
                                crate::custom_theme::apply::surface(
                                    d,
                                    crate::custom_theme::slot::USER_STATS_DESCRIPTION,
                                    0.,
                                )
                            })
                            .child(
                                svg().path(icon(glyph)).size(px(glyph_size)).text_color(
                                    crate::custom_theme::apply::icon_color(
                                        crate::custom_theme::slot::USER_STATS_DESCRIPTION,
                                    )
                                    .unwrap_or(hex(theme::MUTED)),
                                ),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::USER_STATS_DESCRIPTION,
                                        )
                                    })
                                    .child(value),
                            ),
                    )
                    .when(!percentile.is_empty(), |d| {
                        // its `title` (ranking_updated_weekly)
                        d.child(crate::components::title_tip::title(
                            div()
                                .id(percentile_id)
                                .text_color(hex(theme::MUTED))
                                .child(percentile),
                            app::tr("user_profile.ranking_updated_weekly"),
                        ))
                    }),
            )
    }

    /// A stat the profile hides: the link opens the Hydra Cloud modal on `feature`.
    fn stat_link(
        title: SharedString,
        link: SharedString,
        feature: &'static str,
    ) -> gpui::Stateful<Div> {
        Self::stat_row(&title)
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .h(px(18.))
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    // h3.user-stats__list-title
                    .map(|d| {
                        crate::custom_theme::apply::text(d, crate::custom_theme::slot::CONTENT_H3)
                    })
                    .map(|d| {
                        crate::custom_theme::apply::text(
                            d,
                            crate::custom_theme::slot::USER_STATS_TITLE,
                        )
                    })
                    .child(title),
            )
            .child(
                // button.user-stats__link > small.user-stats__link--warning
                div()
                    .id(SharedString::from(format!("profile-stat-link-{feature}")))
                    .map(crate::components::focus::keyboard_button)
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .text_size(px(11.67))
                    .text_color(hex(theme::WARNING))
                    .cursor_pointer()
                    .map(|d| {
                        crate::custom_theme::apply::surface(
                            d,
                            crate::custom_theme::slot::USER_STATS_LINK,
                            0.,
                        )
                    })
                    .hover(|s| {
                        crate::custom_theme::apply::hover(
                            s.underline(),
                            crate::custom_theme::slot::USER_STATS_LINK,
                        )
                    })
                    .on_click(move |_, _, _| crate::hydra_cloud::show(feature))
                    .child(
                        div()
                            .map(|d| {
                                crate::custom_theme::apply::text(
                                    d,
                                    crate::custom_theme::slot::USER_STATS_LINK_LABEL,
                                )
                            })
                            .child(link),
                    ),
            )
    }

    pub(super) fn render_rail(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(profile) = self.profile.clone() else {
            return div().into_any_element();
        };
        let me = self.is_me();
        let language = app::i18n().language().to_string();
        let mut sections: Vec<AnyElement> = Vec::new();
        // ---- level-box (profiles with a level)
        if let Some(level) = self.profile_gamification() {
            let body = Self::level_box(level.level, level.xp, level.xp_to_next_level);
            sections.push(self.section(
                LEVEL_SECTION,
                tr("user_profile.level_title"),
                None,
                None,
                body,
                now,
                window,
                cx,
            ));
        }
        // ---- the stats box
        if let Some(stats) = self.stats.clone() {
            let mut body = div().p(px(16.)).flex().flex_col().gap(px(16.));
            let sum = stats.get("unlockedAchievementSum").filter(|v| !v.is_null());
            if me || sum.is_some() {
                body = body.child(match sum.and_then(Value::as_f64) {
                    Some(n) => Self::stat_item(
                        tr("user_profile.achievements_unlocked"),
                        "trophy",
                        16.,
                        format!("{} {}", n as i64, tr("user_profile.achievements")),
                        String::new(),
                    ),
                    None => Self::stat_link(
                        tr("user_profile.achievements_unlocked"),
                        tr("user_profile.show_achievements_on_profile"),
                        "achievements",
                    ),
                });
            }
            let points = stats
                .get("achievementsPointsEarnedSum")
                .filter(|v| !v.is_null());
            if me || points.is_some() {
                body = body.child(match points {
                    Some(p) => Self::stat_item(
                        tr("user_profile.earned_points"),
                        "hydra-source",
                        20.,
                        format_number(num(p, "value")),
                        percentile(p),
                    ),
                    None => Self::stat_link(
                        tr("user_profile.earned_points"),
                        tr("user_profile.show_points_on_profile"),
                        "achievements-points",
                    ),
                });
            }
            let playtime = stats
                .get("totalPlayTimeInSeconds")
                .cloned()
                .unwrap_or_default();
            body = body.child(Self::stat_item(
                tr("user_profile.total_play_time"),
                "clock",
                16.,
                play_time(num(&playtime, "value"), false),
                percentile(&playtime),
            ));
            let karma = if me {
                app::user_details().and_then(|u| u.get("karma").and_then(Value::as_f64))
            } else {
                profile.get("karma").and_then(Value::as_f64)
            };
            if let Some(k) = karma {
                body = body.child(Self::stat_item(
                    tr("user_profile.karma"),
                    "award-20",
                    20.,
                    format!("{} {}", format_number(k), tr("user_profile.karma_count")),
                    String::new(),
                ));
            }
            sections.push(self.section(
                0,
                tr("user_profile.stats"),
                None,
                None,
                body.into_any_element(),
                now,
                window,
                cx,
            ));
        }
        // ---- badges-box
        let names: Vec<String> = profile
            .get("badges")
            .and_then(Value::as_array)
            .map(|b| {
                b.iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !names.is_empty() {
            let unlock_dates: HashMap<String, String> = profile
                .get("badgesDetails")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .map(|b| (text(b, "badge"), text(b, "unlockedAt")))
                        .collect()
                })
                .unwrap_or_default();
            let catalog = self.badge_catalog.clone();
            let mut rows = Vec::new();
            for name in names.iter().take(profile::MAX_VISIBLE_BADGES) {
                let Some(badge) = catalog.iter().find(|b| text(b, "name") == *name) else {
                    continue;
                };
                let url = badge
                    .get("badge")
                    .and_then(|b| b.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let icon_img = self.small_image(&url, 32.0, cx);
                let unlocked_on = unlock_dates
                    .get(name)
                    .and_then(|d| hydra_core::library::parse_iso_millis(d))
                    .map(|ms| {
                        app::i18n().t_with(
                            "user_profile.badge_unlocked_on",
                            &[("date", hydra_i18n::date::format_date(&language, ms).into())],
                        )
                    })
                    .unwrap_or_default();
                rows.push(
                    div()
                        .id(SharedString::from(format!("profile-badge-{name}")))
                        .p(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .rounded(px(4.))
                        .bg(white(0.05))
                        // div.badges-box__item
                        .map(|d| {
                            crate::custom_theme::apply::boxed(
                                crate::custom_theme::apply::surface(
                                    d,
                                    crate::custom_theme::slot::BADGES_ITEM,
                                    4.,
                                ),
                                crate::custom_theme::slot::BADGES_ITEM,
                                crate::custom_theme::apply::BoxProps::INNER,
                            )
                        })
                        .transitions(|t| {
                            crate::custom_theme::apply::eased(
                                t.bg(millis(200).with_easing(ease)),
                                crate::custom_theme::slot::BADGES_ITEM,
                            )
                        })
                        .hover(|s| {
                            crate::custom_theme::apply::hover(
                                s.bg(white(0.1)),
                                crate::custom_theme::slot::BADGES_ITEM,
                            )
                        })
                        .child(crate::components::tooltip::attach(
                            div()
                                .id(SharedString::from(format!("profile-badge-icon-{name}")))
                                .size(px(34.))
                                .flex_none()
                                .rounded(px(8.))
                                .overflow_hidden()
                                .bg(hex(theme::BACKGROUND))
                                .flex()
                                .items_center()
                                .justify_center()
                                .children(icon_img.map(|i| {
                                    img(i).size(px(28.)).object_fit(gpui::ObjectFit::Contain)
                                })),
                            format!("profile-badge-{name}"),
                            unlocked_on,
                            crate::components::tooltip::Place::Top,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(theme::HINT_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::BODY))
                                        // h3.badges-box__item-title
                                        .map(|d| {
                                            crate::custom_theme::apply::text(
                                                d,
                                                crate::custom_theme::slot::CONTENT_H3,
                                            )
                                        })
                                        .map(|d| {
                                            crate::custom_theme::apply::text(
                                                d,
                                                crate::custom_theme::slot::BADGES_ITEM_TITLE,
                                            )
                                        })
                                        .child(text(badge, "title")),
                                )
                                .child(
                                    div()
                                        .min_h(px(20.))
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(white(0.6))
                                        .child(text(badge, "description")),
                                ),
                        ),
                );
            }
            let body = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(rows)
                .when(names.len() > profile::MAX_VISIBLE_BADGES, |d| {
                    d.child(
                        div().pt(px(16.)).child(
                            div()
                                .id("profile-badges-all")
                                .map(crate::components::focus::keyboard_button)
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .underline()
                                .cursor_pointer()
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.open_modal(super::modals::Kind::Badges, cx)
                                }))
                                .child(tr("user_profile.view_all")),
                        ),
                    )
                });
            sections.push(self.section(
                1,
                tr("user_profile.badges"),
                Some(names.len() as i64),
                None,
                body.into_any_element(),
                now,
                window,
                cx,
            ));
        }
        // ---- the recent games box
        let recent: Vec<Value> = profile
            .get("recentGames")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !recent.is_empty() {
            let mut rows = Vec::new();
            for (i, game) in recent.iter().enumerate() {
                let icon_img = self.small_image(&text(game, "iconUrl"), 32.0, cx);
                let concealed = flag(game, "isConcealed");
                let hidden = flag(game, "isHiddenFromOthers");
                let path = game_details_path(game);
                rows.push(
                    list_link(
                        ("profile-recent", i),
                        crate::custom_theme::slot::RECENT_GAMES_ITEM,
                    )
                    .h(px(54.))
                    .p(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Navigate(path.clone()))),
                    )
                    .child(
                        div()
                            .size(px(32.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            // img.recent-games__game-image
                            .map(|d| {
                                crate::custom_theme::apply::base(
                                    d,
                                    crate::custom_theme::slot::RECENT_GAMES_IMAGE,
                                )
                            })
                            .children(
                                icon_img.map(|i| crate::components::cover::cover_rounded(i, 4.0)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .h(px(18.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::HINT_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::RECENT_GAMES_TITLE,
                                        )
                                    })
                                    .child(text(game, "title")),
                            )
                            .child(
                                // div.recent-games__game-description
                                div()
                                    .h(px(16.))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .map(|d| {
                                        crate::custom_theme::apply::surface(
                                            d,
                                            crate::custom_theme::slot::RECENT_GAMES_DESCRIPTION,
                                            0.,
                                        )
                                    })
                                    .when(concealed || hidden, |d| {
                                        // the hidden game badge's tooltip
                                        let owner = format!("profile-recent-hidden-{i}");
                                        d.child(crate::components::tooltip::attach(
                                            div()
                                                .id(SharedString::from(owner.clone()))
                                                .flex()
                                                .child(
                                                    svg()
                                                        .path(icon(if concealed {
                                                            "lock-11"
                                                        } else {
                                                            "eye-closed-11"
                                                        }))
                                                        .size(px(16.))
                                                        .text_color(hex(theme::MUTED)),
                                                ),
                                            owner,
                                            app::tr(if concealed {
                                                "library.hidden_game_tooltip"
                                            } else {
                                                "library.hidden_from_others_tooltip"
                                            }),
                                            crate::components::tooltip::Place::Top,
                                        ))
                                    })
                                    .child(
                                        svg()
                                            .path(icon("clock"))
                                            .size(px(16.))
                                            .text_color(
                                                crate::custom_theme::apply::icon_color(
                                                    crate::custom_theme::slot::RECENT_GAMES_DESCRIPTION,
                                                )
                                                .unwrap_or(hex(theme::MUTED)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::MUTED))
                                            .map(|d| {
                                                crate::custom_theme::apply::text(
                                                    d,
                                                    crate::custom_theme::slot::RECENT_GAMES_DESCRIPTION,
                                                )
                                            })
                                            .child(play_time(
                                                num(game, "playTimeInSeconds"),
                                                false,
                                            )),
                                    ),
                            ),
                    ),
                );
            }
            let body = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(rows);
            sections.push(self.section(
                2,
                tr("user_profile.activity"),
                None,
                None,
                body.into_any_element(),
                now,
                window,
                cx,
            ));
        }
        // ---- friends-box
        let friends: Vec<Value> = profile
            .get("friends")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !friends.is_empty() || me {
            let count = self
                .stats
                .as_ref()
                .and_then(|s| s.get("friendsCount"))
                .and_then(Value::as_i64)
                .filter(|n| *n > 0)
                .unwrap_or(friends.len() as i64);
            let mut rows = Vec::new();
            for friend in friends.iter().take(profile::MAX_VISIBLE_FRIENDS) {
                let avatar = self.small_image(&text(friend, "profileImageUrl"), 32.0, cx);
                let has_avatar = opt_text(friend, "profileImageUrl").is_some();
                let game = friend.get("currentGame").filter(|g| g.is_object());
                let game_icon = game
                    .and_then(|g| opt_text(g, "iconUrl"))
                    .map(str::to_string);
                let game_img = game_icon
                    .as_deref()
                    .and_then(|u| self.small_image(u, 16.0, cx));
                let id = text(friend, "id");
                // the row's `title` while the friend plays ("Playing {game}")
                let playing_title = game
                    .map(|g| {
                        app::tr_with(
                            "user_profile.playing",
                            &[("game", text(g, "title").as_str().into())],
                        )
                    })
                    .unwrap_or_default();
                rows.push(
                    crate::components::title_tip::title(
                        list_link(
                            SharedString::from(format!("profile-friend-{id}")),
                            crate::custom_theme::slot::FRIENDS_BOX_ITEM,
                        ),
                        playing_title,
                    )
                    .p(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavEvent::Navigate(format!("/profile/{id}")))
                    }))
                    .child(profile_avatar(avatar, has_avatar, 32.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::HINT_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .map(|d| {
                                        crate::custom_theme::apply::text(
                                            d,
                                            crate::custom_theme::slot::FRIENDS_BOX_NAME,
                                        )
                                    })
                                    .child(crate::app::collapse_spaces(&text(
                                        friend,
                                        "displayName",
                                    ))),
                            )
                            .children(game.map(|g| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(match (&game_icon, game_img) {
                                        (Some(_), image) => div()
                                            .size(px(16.))
                                            .flex_none()
                                            .rounded(px(4.))
                                            .overflow_hidden()
                                            .children(
                                                image.map(|i| img(i).rounded(px(4.)).size_full()),
                                            )
                                            .into_any_element(),
                                        (None, _) => svg()
                                            .path(icon("steam-logo"))
                                            .size(px(16.))
                                            .text_color(hex(theme::MUTED))
                                            .into_any_element(),
                                    })
                                    .child(
                                        div()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(11.67))
                                            .text_color(hex(theme::MUTED))
                                            .child(text(g, "title")),
                                    )
                            })),
                    ),
                );
            }
            let body = div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.))
                .when(friends.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::MUTED))
                            .text_center()
                            .child(tr("user_profile.no_friends_yet")),
                    )
                })
                .children(rows)
                .when(friends.len() > profile::MAX_VISIBLE_FRIENDS, |d| {
                    d.child(
                        div().pt(px(16.)).child(
                            div()
                                .id("profile-friends-all")
                                .map(crate::components::focus::keyboard_button)
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .underline()
                                .cursor_pointer()
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.open_modal(super::modals::Kind::Friends, cx)
                                }))
                                .child(tr("user_profile.view_all")),
                        ),
                    )
                });
            let action = me.then(|| (tr("user_profile.add_friends"), "plus"));
            sections.push(self.section(
                3,
                tr("user_profile.friends"),
                Some(count),
                action,
                body.into_any_element(),
                now,
                window,
                cx,
            ));
        }
        let column = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(sections)
            .when(!me, |d| {
                d.child(
                    div().flex().justify_end().child(
                        div()
                            .id("profile-report")
                            .map(crate::components::focus::keyboard_button)
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .on_click(cx.listener(|page, _, _, cx| page.open_report(cx)))
                            .child(
                                svg()
                                    .path(icon("report-13"))
                                    .size(px(13.))
                                    .text_color(hex(theme::MUTED)),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .child(tr("user_profile.report_profile")),
                            ),
                    ),
                )
            });
        // the sections' natural heights, measured last frame
        for i in [0, 1, 2, 3, LEVEL_SECTION] {
            if let Some(h) = self.section_cells[i].get()
                && self.section_heights.get(&i) != Some(&h)
            {
                self.section_heights.insert(i, h);
                cx.notify();
            }
        }
        let _ = visibility_badge;
        column.into_any_element()
    }
}
