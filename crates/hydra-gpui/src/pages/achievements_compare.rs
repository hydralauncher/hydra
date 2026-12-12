//! The achievements comparison: another user's achievements next to the
//! viewer's. The sticky controls (search, the comparison filter, the sort)
//! over the grid's header (the global badge, both pictures, the Hydra
//! points), then each achievement with the community stats and both users'
//! status in columns of minmax(96px, 140px) after a minmax(390px, 1fr) main
//! column. Below compare-layout-min-width (the @container rule for 1, 2 or
//! 3 stat columns) the grids go narrow: the main column takes a row of its
//! own and the stat cells share the row under it (12px apart).

use std::sync::Arc;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, div, millis,
    prelude::*, px, svg,
};
use hydra_core::achievement_compare::Filter;
use hydra_core::achievements::Achievement;

use super::AchievementsPage;
use crate::app::{tr, tr_with};
use crate::assets::icon;
use crate::components::dropdown::{self, Align, Item};
use crate::components::tooltip::{self, Place};
use crate::theme::{self, ease, hex, white};

/// The grid's sizes for a list `inner` px wide (the rows' content box).
pub(super) struct Grid {
    pub columns: usize,
    pub stat: f32,
    pub main: f32,
    pub community: bool,
    pub owner: bool,
    /// $compare-columns-narrow: the main column on its own row
    pub narrow: bool,
}

/// .achievements__compare-grid's row gap in the narrow layout.
const NARROW_ROW_GAP: f32 = 12.0;

impl Grid {
    pub fn new(inner: f32, community: bool, owner: bool) -> Self {
        let columns = 1 + usize::from(owner) + usize::from(community);
        let c = columns as f32;
        // compare-layout-min-width: 58 + 390 + (96 + 16) * columns, on the
        // list's width (inner plus the 58px of gutters)
        let narrow = inner + 58.0 < 58.0 + 390.0 + 112.0 * c;
        if narrow {
            // repeat(columns, minmax(0, 1fr)) with 16px column gaps
            return Grid {
                columns,
                stat: ((inner - 16.0 * (c - 1.0)) / c).max(0.0),
                main: inner,
                community,
                owner,
                narrow,
            };
        }
        let stat = (96.0 + ((inner - 16.0 * c - 390.0 - 96.0 * c) / c).max(0.0)).min(140.0);
        let main = inner - (stat + 16.0) * c;
        Grid {
            columns,
            stat,
            main,
            community,
            owner,
            narrow,
        }
    }

    /// A grid's children: the first one, then the stat cells, on one row,
    /// or (narrow) the first one over the cells.
    fn layout(&self, first: gpui::Div, cells: Vec<AnyElement>) -> gpui::Div {
        if self.narrow {
            div()
                .flex()
                .flex_col()
                .gap(px(NARROW_ROW_GAP))
                .child(first.w_full())
                .child(div().flex().items_center().gap(px(16.)).children(cells))
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(first)
                .children(cells)
        }
    }
}

/// The picture, or a person icon on the background.
fn avatar(image: Option<Arc<RenderImage>>, size: f32) -> AnyElement {
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .overflow_hidden()
        .map(|d| match image {
            Some(image) => d.child(crate::components::cover::cover_rounded(image, 4.0)),
            None => d
                .bg(hex(theme::BACKGROUND))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("person"))
                        .size(px((size * 0.6).round()))
                        .text_color(hex(theme::BODY)),
                ),
        })
        .into_any_element()
}

/// __compare-points: the Hydra icon and a sum, centered.
fn points(value: String, width: f32) -> AnyElement {
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .justify_center()
        .items_center()
        .gap(px(4.))
        .child(
            svg()
                .path(icon("hydra-source"))
                .size(px(18.))
                .text_color(hex(theme::BODY)),
        )
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(value),
        )
        .into_any_element()
}

/// __compare-status: the check and the date, or the lock at half opacity.
fn status(id: String, unlocked: bool, time: String, tip: SharedString, width: f32) -> AnyElement {
    tooltip::attach(
        div()
            .id(SharedString::from(id.clone()))
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .when(!unlocked, |d| d.opacity(0.5))
            .child(
                svg()
                    .path(icon(if unlocked {
                        "check-circle-fill-18"
                    } else {
                        "lock-18"
                    }))
                    .size(px(18.))
                    .text_color(hex(if unlocked { theme::MUTED } else { theme::BODY })),
            )
            .when(unlocked, |d| {
                d.child(
                    div()
                        .text_center()
                        .text_size(px(11.))
                        .text_color(hex(theme::BODY))
                        .child(time),
                )
            }),
        id,
        tip,
        Place::Top,
    )
    .into_any_element()
}

/// __item-stats in a compare cell: the percentage and the points (shown to everyone).
fn stats(key: &str, percentage: Option<String>, points: Option<i64>, width: f32) -> AnyElement {
    // each with its `title` (unlock_percentage_tooltip, achievement_earn_points)
    let line = |id: String,
                tip: SharedString,
                glyph: &'static str,
                size: f32,
                color: u32,
                value: String| {
        let el = div()
            .id(SharedString::from(id))
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .child(
                svg()
                    .path(icon(glyph))
                    .size(px(size))
                    .text_color(hex(color)),
            )
            .child(
                div()
                    .min_w(px(6. * 7.6))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(color))
                    .child(value),
            );
        crate::components::title_tip::title(el, tip)
    };
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(8.))
        .children(percentage.map(|p| {
            let tip = tr_with(
                "achievement.unlock_percentage_tooltip",
                &[("percentage", p.as_str().into())],
            );
            line(
                format!("cmp-percentage-{key}"),
                tip,
                "people",
                16.,
                theme::MUTED,
                p,
            )
        }))
        .children(points.map(|p| {
            let tip = tr_with(
                "achievement.achievement_earn_points",
                &[("points", (p as f64).into())],
            );
            line(
                format!("cmp-points-{key}"),
                tip,
                "hydra-source",
                18.,
                theme::BODY,
                p.to_string(),
            )
        }))
        .into_any_element()
}

impl AchievementsPage {
    /// Whether the viewer (the signed-in user) unlocked this row: their own
    /// list, or the comparison's owner stats on another user's page.
    pub(super) fn viewer_unlocked(&self, a: &Achievement) -> bool {
        match &self.compared {
            Some(compared) if self.user_id.is_some() => a
                .name
                .parse::<usize>()
                .is_ok_and(|index| compared.owner_unlocked(index)),
            _ => a.unlocked,
        }
    }

    /// The comparison is shown (the compared lists have loaded).
    pub(super) fn comparing(&self) -> bool {
        self.comparing && self.compared.is_some()
    }

    /// Turns the comparison on or off; non-subscribers get the Hydra Cloud
    /// modal instead.
    pub(super) fn toggle_compare(&mut self, subscriber: bool, cx: &mut Context<Self>) {
        if !self.comparing && !subscriber {
            crate::hydra_cloud::show("achievements");
            return;
        }
        self.comparing = !self.comparing;
        // the other list starts with its own state
        self.reset_list_state(cx);
        cx.notify();
    }

    pub(super) fn reset_list_state(&mut self, cx: &mut Context<Self>) {
        self.search_text.clear();
        self.search.update(cx, |t, cx| t.emplace("", cx));
        self.status = hydra_core::achievement_list::Status::All;
        self.sort = hydra_core::achievement_list::Sort::parse("most_common");
        self.filter = Filter::All;
        self.revealed.clear();
        self.revealed_rev += 1;
        self.last_revealed = None;
        self.collapsed.clear();
        self.collapsed_rev += 1;
    }

    /// The grid for the current list width.
    pub(super) fn grid(&self) -> Grid {
        let compared = self.compared.as_ref();
        let community = compared.is_some_and(|c| {
            c.rows
                .iter()
                .any(|r| r.points.is_some() || r.global_unlock_percentage.is_some())
        });
        let owner = compared.is_some_and(|c| c.has_owner_stats());
        Grid::new(self.list_width.get() - 58.0, community, owner)
    }

    /// A set's header: the chevron, the name, the owner's and the other
    /// user's counts.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compare_set_header(
        &self,
        grid: &Grid,
        key: String,
        name: SharedString,
        turn: f32,
        owner_count: String,
        target_count: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = |text: String| {
            div()
                .w(px(grid.stat))
                .flex_none()
                .text_center()
                .text_size(px(13.33))
                .text_color(hex(theme::BODY))
                .child(text)
        };
        let mut cells: Vec<AnyElement> = Vec::new();
        if grid.community {
            cells.push(div().w(px(grid.stat)).flex_none().into_any_element());
        }
        if grid.owner {
            cells.push(count(owner_count).into_any_element());
        }
        cells.push(count(target_count).into_any_element());
        let name_row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                svg()
                    .path(icon("chevron-down"))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::BODY))
                    .with_transformation(gpui::Transformation::rotate(gpui::radians(
                        -std::f32::consts::FRAC_PI_2 * (1.0 - turn),
                    ))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(name),
            );
        let body = grid.layout(name_row, cells);
        div()
            .id(SharedString::from(format!("compare-set-{key}")))
            // .achievements__set-header: min-height 40, 8px 13px
            .min_h(px(40.))
            .px(px(13.))
            .when(grid.narrow, |d| d.py(px(8.)))
            .rounded(px(8.))
            .flex()
            .flex_col()
            .justify_center()
            .hover(|s| s.bg(hex(theme::DARK_BACKGROUND)))
            .cursor_pointer()
            .on_click(cx.listener(move |page: &mut AchievementsPage, _, _, cx| {
                if !page.collapsed.remove(&key) {
                    page.collapsed.insert(key.clone());
                }
                page.collapsed_rev += 1;
                cx.notify();
            }))
            .child(body)
            .into_any_element()
    }

    /// .achievements__compare-row: the picture, the title and description,
    /// then the community stats and both users' status.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compare_row(
        &mut self,
        grid: &Grid,
        a: &Achievement,
        key: String,
        concealed: bool,
        fade: f32,
        owner_name: &str,
        language: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let owner = self.viewer_unlocked(a);
        let anyone = owner || a.unlocked;
        let icon_image = self.image(&super::icon_url(a, anyone), 64.0, cx);
        let format_time = |t: i64| hydra_i18n::date::format_achievement_unlock(language, t);
        let owner_time = self
            .compared
            .as_ref()
            .and_then(|c| c.rows.get(a.name.parse::<usize>().ok()?))
            .and_then(|r| r.owner.as_ref())
            .filter(|o| o.unlocked)
            .map(|o| format_time(o.unlock_time))
            .unwrap_or_default();
        let target_time = a.unlock_time.map(format_time).unwrap_or_default();
        let target_name = self
            .compared
            .as_ref()
            .map(|c| c.target_name.clone())
            .unwrap_or_default();
        let tip = |name: &str, unlocked: bool, time: &str| {
            if unlocked {
                tr_with(
                    "achievement.compare_unlocked_by",
                    &[("name", name.into()), ("date", time.into())],
                )
            } else {
                tr_with("achievement.compare_locked_for", &[("name", name.into())])
            }
        };
        let percentage = a
            .global_unlock_percentage
            .map(|p| hydra_core::achievement_list::format_percentage(p, language));
        let reveal_key = key.clone();
        let picture = if concealed {
            div()
                .size(px(64.))
                .flex_none()
                .rounded(px(6.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::BACKGROUND))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon("eye-closed-24"))
                        .size(px(24.))
                        .text_color(hex(theme::BODY)),
                )
                .into_any_element()
        } else {
            div()
                .size(px(64.))
                .flex_none()
                .rounded(px(6.))
                .overflow_hidden()
                .bg(if icon_image.is_some() {
                    white(0.0)
                } else {
                    hex(0x1c1c1c)
                })
                .children(icon_image.map(|image| {
                    crate::components::cover::cover_rounded(image, 6.0)
                        .when(!anyone, |i| i.opacity(0.6))
                }))
                .into_any_element()
        };
        div()
            .id(SharedString::from(format!("compare-{key}")))
            .group("compare-row")
            .min_h(px(64. + 26.))
            .p(px(13.))
            .rounded(px(8.))
            .border_1()
            .border_color(if concealed {
                theme::border()
            } else if anyone {
                white(0.06)
            } else {
                white(0.0)
            })
            // .achievements__item--concealed: border-style dashed
            .when(concealed, |d| d.border_dashed())
            .bg(hex(theme::DARK_BACKGROUND))
            .transitions(|t| t.bg(millis(100).with_easing(ease)))
            .hover(|s| s.bg(theme::border()))
            .when(concealed, |d| {
                d.cursor_pointer().on_click(cx.listener(
                    move |page: &mut AchievementsPage, _, _, cx| {
                        page.revealed.insert(reveal_key.clone());
                        page.revealed_rev += 1;
                        page.last_revealed = Some((reveal_key.clone(), std::time::Instant::now()));
                        cx.notify();
                    },
                ))
            })
            .child({
                let mut cells: Vec<AnyElement> = Vec::new();
                if grid.community {
                    cells.push(stats(&key, percentage, a.points, grid.stat));
                }
                if grid.owner {
                    cells.push(status(
                        format!("compare-owner-{key}"),
                        owner,
                        owner_time.clone(),
                        tip(owner_name, owner, &owner_time),
                        grid.stat,
                    ));
                }
                cells.push(status(
                    format!("compare-target-{key}"),
                    a.unlocked,
                    target_time.clone(),
                    tip(&target_name, a.unlocked, &target_time),
                    grid.stat,
                ));
                grid.layout(
                    // __compare-main
                    div()
                        .w(px(grid.main.max(0.0)))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(picture)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .when(a.hidden && !owner, |d| {
                                            d.child(crate::components::title_tip::title(
                                                div()
                                                    .id(SharedString::from(format!(
                                                        "cmp-hidden-{key}"
                                                    )))
                                                    .flex()
                                                    .child(
                                                        svg()
                                                            .path(icon("eye-closed"))
                                                            .size(px(12.))
                                                            .text_color(theme::with_alpha(
                                                                hex(theme::BODY),
                                                                0.8,
                                                            )),
                                                    ),
                                                tr("achievement.hidden_achievement_tooltip"),
                                            ))
                                        })
                                        .child(
                                            div()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(theme::MUTED))
                                                .child(if concealed {
                                                    tr("achievement.hidden_achievement")
                                                } else {
                                                    a.display_name.clone().into()
                                                }),
                                        ),
                                )
                                .when(concealed || !a.description.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_color(hex(theme::BODY))
                                            .when(concealed, |t| {
                                                t.group_hover("compare-row", |s| {
                                                    s.text_color(hex(theme::MUTED))
                                                })
                                            })
                                            .child(if concealed {
                                                tr("achievement.click_to_reveal")
                                            } else {
                                                a.description.clone().into()
                                            }),
                                    )
                                }),
                        ),
                    cells,
                )
                .when(fade < 0.999, |d| d.opacity(fade))
            })
            .into_any_element()
    }

    /// __compare-sticky: the controls row (search, filter, sort | the global
    /// badge and both pictures) and the Hydra points row. Its height too.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compare_toolbar(
        &self,
        grid: &Grid,
        own_avatar: Option<Arc<RenderImage>>,
        own_name: SharedString,
        counts: [usize; 5],
        sort_trigger: AnyElement,
        cx: &mut Context<Self>,
    ) -> (AnyElement, f32) {
        let sort_width = 210.0;
        // __compare-controls wrap: the selects under the search, then the sort under the filter
        let own_line = 360.0 + 16.0 + 210.0 + 16.0 + sort_width > grid.main;
        let split = 210.0 + 16.0 + sort_width > grid.main;
        let controls = 40.0 + if own_line { 52.0 } else { 0.0 } + if split { 52.0 } else { 0.0 };
        // narrow: the cells (40px pictures, 19px points) on rows of their own
        let gap = NARROW_ROW_GAP;
        let cells_top = if grid.narrow {
            16.0 + controls + gap
        } else {
            16.0
        };
        let cells_h = if grid.narrow { 40.0 } else { controls };
        let rule_top = cells_top + cells_h + 16.0;
        let label_top = rule_top + 1.0 + 12.0;
        let points_top = if grid.narrow {
            label_top + 19.0 + gap
        } else {
            label_top
        };
        let height = points_top + 19.0 + 12.0 + 1.0;
        let compared = self.compared.as_ref();
        let other_name: SharedString = compared
            .map(|c| c.target_name.clone())
            .unwrap_or_default()
            .into();
        let filter = self.filter;
        let (filter_glyph, filter_label): (&'static str, SharedString) = match filter {
            Filter::Both => ("unlock", tr("achievement.compare_filter_both")),
            Filter::Neither => ("lock", tr("achievement.compare_filter_neither")),
            Filter::Owner => ("person", own_name.clone()),
            Filter::Target => ("person", other_name.clone()),
            Filter::All => ("trophy", tr("achievement.all_achievements")),
        };
        let anchor = self.filter_anchor.clone();
        let filter_anchor = anchor.clone();
        let other_avatar = self.other_avatar.clone();
        let own_for_menu = own_avatar.clone();
        // the header cells' titles (the menu's closure takes the names)
        let (own_title, other_title) = (own_name.clone(), other_name.clone());
        let owner_stats = grid.owner;
        let filter_trigger = super::trigger(
            "achievements-compare-filter",
            filter_glyph,
            filter_label,
            anchor,
        )
        .w(px(210.))
        .on_click(cx.listener(move |_page: &mut AchievementsPage, _, _, cx| {
            let Some(anchor) = filter_anchor.get() else {
                return;
            };
            let mut items = vec![
                Item::new("all", tr("achievement.all_achievements"), "trophy")
                    .count(counts[0])
                    .checked(filter == Filter::All),
            ];
            if owner_stats {
                items.push(
                    Item::new("both", tr("achievement.compare_filter_both"), "unlock")
                        .count(counts[1])
                        .checked(filter == Filter::Both),
                );
            }
            items.push(
                Item::new("neither", tr("achievement.compare_filter_neither"), "lock")
                    .count(counts[2])
                    .checked(filter == Filter::Neither),
            );
            if owner_stats {
                items.push(
                    Item::new("owner", own_name.clone(), "person")
                        .image(own_for_menu.clone())
                        .count(counts[3])
                        .checked(filter == Filter::Owner),
                );
            }
            items.push(
                Item::new("target", other_name.clone(), "person")
                    .image(other_avatar.clone())
                    .count(counts[4])
                    .checked(filter == Filter::Target),
            );
            let weak = cx.entity().downgrade();
            dropdown::show(
                items,
                anchor,
                Align::Start,
                move |id, _, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.filter = Filter::parse(id);
                        cx.notify();
                    });
                },
                cx,
            );
        }));
        let filter_pos = if own_line { (0.0, 52.0) } else { (376.0, 0.0) };
        let sort_pos = if split {
            (filter_pos.0, filter_pos.1 + 52.0)
        } else {
            (filter_pos.0 + 210.0 + 16.0, filter_pos.1)
        };
        let search = crate::components::text_field::text_field(
            "achievements-search",
            &self.search,
            tr("achievement.search_achievements"),
            crate::components::text_field::FieldTheme::Primary,
        );
        let points_total = compared.map(|c| c.points_total).unwrap_or(0).to_string();
        let owner_points = compared
            .and_then(|c| c.owner.points)
            .unwrap_or(0)
            .to_string();
        let target_points = compared
            .and_then(|c| c.target.points)
            .unwrap_or(0)
            .to_string();
        // each cell with its `title` (global_stats, the owner's and the
        // target's display names)
        let column = |id: &'static str, tip: SharedString, child: AnyElement| {
            crate::components::title_tip::title(
                div()
                    .id(id)
                    .w(px(grid.stat))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(child),
                tip,
            )
        };
        let el = div()
            .relative()
            .w_full()
            .h(px(height))
            .bg(hex(theme::BACKGROUND))
            .border_b_1()
            .border_color(theme::border())
            // row 1: search and selects | the global badge | owner | target
            .child(
                div()
                    .absolute()
                    .left(px(29.))
                    .top(px(16.))
                    .w(px(grid.main))
                    .h(px(controls))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(360f32.min(grid.main)))
                            .child(search),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(filter_pos.0))
                            .top(px(filter_pos.1))
                            .child(filter_trigger),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(sort_pos.0))
                            .top(px(sort_pos.1))
                            .w(px(sort_width))
                            .child(sort_trigger),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(if grid.narrow {
                        29.
                    } else {
                        29. + grid.main + 16.
                    }))
                    .top(px(cells_top))
                    .h(px(cells_h))
                    .flex()
                    .gap(px(16.))
                    .when(grid.community, |d| {
                        // __compare-global-badge: 40x40, the duotone globe
                        d.child(column(
                            "cmp-global",
                            tr("achievement.global_stats"),
                            div()
                                .size(px(40.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(theme::border())
                                .bg(hex(theme::DARK_BACKGROUND))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("globe-hemisphere-west-26"))
                                        .size(px(26.))
                                        .text_color(hex(theme::MUTED)),
                                )
                                .into_any_element(),
                        ))
                    })
                    .when(grid.owner, |d| {
                        d.child(column(
                            "cmp-owner",
                            own_title.clone(),
                            avatar(own_avatar, 40.),
                        ))
                    })
                    .child(column(
                        "cmp-target",
                        other_title,
                        avatar(self.other_avatar.clone(), 40.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(rule_top))
                    .h(px(1.))
                    .bg(theme::border()),
            )
            // row 2: Hydra points (narrow: the label over the sums)
            .child(
                div()
                    .absolute()
                    .left(px(29.))
                    .top(px(label_top))
                    .h(px(19.))
                    .w(px(grid.main))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("hydra-source"))
                            .size(px(18.))
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("achievement.hydra_points")),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(if grid.narrow {
                        29.
                    } else {
                        29. + grid.main + 16.
                    }))
                    .top(px(points_top))
                    .h(px(19.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .when(grid.community, |d| {
                        // the community total's `title` (available_points)
                        d.child(crate::components::title_tip::title(
                            div()
                                .id("cmp-available-points")
                                .child(points(points_total, grid.stat)),
                            tr("achievement.available_points"),
                        ))
                    })
                    .when(grid.owner, |d| d.child(points(owner_points, grid.stat)))
                    .child(points(target_points, grid.stat)),
            )
            .into_any_element();
        (el, height)
    }
}

/// HYDRA_DEV_COMPARE_MOCK: six made-up achievements in two sets, unlocked
/// by one user, the other, both or neither.
pub(super) fn mock() -> hydra_core::achievement_compare::Compared {
    use hydra_core::achievement_compare::{Compared, ComparedRow, Stat, Totals};
    use hydra_core::achievements::AchievementSet;
    let at = 1_762_700_000_000i64;
    let stat = |unlocked: bool, days: i64| Stat {
        unlocked,
        unlock_time: at - days * 86_400_000,
        hardcore_unlock_time: None,
    };
    let base = Some(AchievementSet {
        id: 1,
        name: None,
        order: 0,
    });
    let dlc = Some(AchievementSet {
        id: 2,
        name: Some("Phantom Liberty".into()),
        order: 1,
    });
    let row = |name: &str,
               description: &str,
               points: i64,
               pct: f64,
               set: &Option<AchievementSet>,
               owner: bool,
               target: bool,
               hidden: bool| ComparedRow {
        hidden,
        icon: String::new(),
        display_name: name.into(),
        description: description.into(),
        points: Some(points),
        global_unlock_percentage: Some(pct),
        set: set.clone(),
        owner: Some(stat(owner, 3)),
        target: stat(target, 10),
    };
    let rows = vec![
        row(
            "The Fool",
            "Become a mercenary.",
            10,
            92.4,
            &base,
            true,
            true,
            false,
        ),
        row(
            "Breathtaking",
            "Collect all items once owned by Johnny.",
            50,
            12.1,
            &base,
            false,
            true,
            false,
        ),
        row(
            "It's Elementary",
            "Complete all Psycho Squad gigs.",
            30,
            23.8,
            &base,
            true,
            false,
            false,
        ),
        row(
            "I Am The Law",
            "Complete all crime reports.",
            40,
            8.7,
            &base,
            false,
            false,
            true,
        ),
        row(
            "Spider and the Fly",
            "Complete the main story of Phantom Liberty.",
            30,
            41.0,
            &dlc,
            true,
            true,
            false,
        ),
        row(
            "Run This Town",
            "Finish all Dogtown gigs.",
            40,
            6.3,
            &dlc,
            false,
            false,
            false,
        ),
    ];
    let total = rows.len() as i64;
    let count = |f: fn(&ComparedRow) -> bool| rows.iter().filter(|r| f(r)).count() as i64;
    let points = |f: fn(&ComparedRow) -> bool| {
        rows.iter()
            .filter(|r| f(r))
            .filter_map(|r| r.points)
            .sum::<i64>()
    };
    Compared {
        points_total: rows.iter().filter_map(|r| r.points).sum(),
        owner: Totals {
            total,
            unlocked: count(|r| r.owner.as_ref().is_some_and(|o| o.unlocked)),
            points: Some(points(|r| r.owner.as_ref().is_some_and(|o| o.unlocked))),
        },
        target: Totals {
            total,
            unlocked: count(|r| r.target.unlocked),
            points: Some(points(|r| r.target.unlocked)),
        },
        target_name: "Mock Player".into(),
        target_picture: None,
        rows,
    }
}
