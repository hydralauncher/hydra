//! The rival rail: the viewer's boards, each with their position and the
//! race they are in, and the stats item.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, div, img, millis,
    prelude::*, px, svg,
};
use hydra_core::gamification::{BAYER_4X4, streak_stage_index};
use hydra_core::rival::{self, Race, RaceKind};
use image::{Rgba, RgbaImage};

use super::board::avatar;
use super::{
    LeaderboardsPage, Pic, RAIL_WIDTH, RailItem, View, number, ordinal, race_line, rival_value,
};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::gamification::{art, flame_stage_art};
use crate::components::skeleton::skeleton;
use crate::theme::{self, ease, hex, white};

/// The tile is a 22-cell grid drawn at two pixels a cell.
const TILE_CELLS: usize = 22;
const TILE_SIZE: f32 = 44.0;
const INK_COLOR: u32 = 0xf0f1f7;
const SHADOW_COLOR: u32 = 0x0d0d0d;
const DEFAULT_GLOW: u32 = 0x6a8cff;
const GLOW_OPACITY: f32 = 0.6;
/// The glow rises from the bottom: no cells above this row, most of them at
/// the last one.
const GLOW_FIRST_ROW: usize = 7;
const GLOW_DENSITY: f32 = 0.9;
const BAYER_LEVELS: f32 = 16.0;
/// .leaderboards-rival__tile's gradient, top and bottom.
const TILE_SURFACE: (u8, u8) = (0x16, 0x11);
const RANK_COLORS: [u32; 3] = [0xf3c611, 0xd0d1d7, 0xd08a52];

thread_local! {
    /// One picture per tile art and scale: a tile is a single image, not a
    /// few hundred cells, on every frame that draws the rail.
    static TILES: RefCell<HashMap<(String, u32), Arc<RenderImage>>> = RefCell::default();
}

fn channels(color: gpui::Rgba) -> [f32; 3] {
    [color.red * 255.0, color.green * 255.0, color.blue * 255.0]
}

/// A Hydra pixel icon over a dithered glow, with a one-cell
/// shadow down and to the right, for the boards without a cover.
fn tile_image(metric: &str, days: i64) -> Arc<RenderImage> {
    let (name, rows, colors, glow) = if metric == rival::STREAK_METRIC {
        let stage = streak_stage_index(days);
        let (rows, colors) = flame_stage_art(stage);
        let glow = colors
            .iter()
            .find(|(cell, _)| *cell == '#')
            .map(|(_, color)| *color)
            .unwrap_or(hex(DEFAULT_GLOW));
        (format!("flame-{stage}"), rows, colors, glow)
    } else {
        let (name, glow) = match metric {
            "playtime" => ("clock", 0x16b2d6),
            "games" => ("pad", DEFAULT_GLOW),
            "achievements" => ("cup", 0xb05cff),
            _ => ("cup", DEFAULT_GLOW),
        };
        (
            format!("{name}-{glow:06x}"),
            art::icon(name),
            vec![('#', hex(INK_COLOR))],
            hex(glow),
        )
    };
    let cell = (TILE_SIZE / TILE_CELLS as f32 * app::scale())
        .round()
        .max(1.0) as u32;
    TILES.with(|tiles| {
        tiles
            .borrow_mut()
            .entry((name, cell))
            .or_insert_with(|| {
                let width = rows.first().map_or(0, |row| row.chars().count());
                let left = (TILE_CELLS.saturating_sub(width)) / 2;
                let top = (TILE_CELLS.saturating_sub(rows.len())) / 2;
                let ink_at = |x: usize, y: usize| {
                    let cell = rows
                        .get(y.checked_sub(top)?)?
                        .chars()
                        .nth(x.checked_sub(left)?)?;
                    (cell != '.').then_some(cell)
                };
                let side = TILE_CELLS as u32 * cell;
                let glow = channels(glow);
                let image = RgbaImage::from_fn(side, side, |px, py| {
                    let (x, y) = ((px / cell) as usize, (py / cell) as usize);
                    let (from, to) = TILE_SURFACE;
                    let shade = py as f32 / (side - 1).max(1) as f32;
                    let surface = from as f32 + (to as f32 - from as f32) * shade;
                    let solid = |color: [f32; 3]| {
                        Rgba([color[0] as u8, color[1] as u8, color[2] as u8, 255])
                    };
                    if let Some(ink) = ink_at(x, y) {
                        return match colors.iter().find(|(cell, _)| *cell == ink) {
                            Some((_, color)) => solid(channels(*color)),
                            None => solid([surface; 3]),
                        };
                    }
                    if x > 0 && y > 0 && ink_at(x - 1, y - 1).is_some() {
                        return solid(channels(hex(SHADOW_COLOR)));
                    }
                    let rise =
                        (y as f32 - GLOW_FIRST_ROW as f32) / (TILE_CELLS - GLOW_FIRST_ROW) as f32;
                    let lit = (BAYER_4X4[y % 4][x % 4] as f32)
                        < rise.clamp(0.0, 1.0) * GLOW_DENSITY * BAYER_LEVELS;
                    if !lit {
                        return solid([surface; 3]);
                    }
                    solid(glow.map(|channel| surface + (channel - surface) * GLOW_OPACITY))
                });
                crate::images::render_image(image)
            })
            .clone()
    })
}

fn tile(metric: &str, days: i64) -> Div {
    div().size(px(TILE_SIZE)).flex_none().child(
        img(tile_image(metric, days))
            .size_full()
            .rounded(px(4.))
            .object_fit(gpui::ObjectFit::Fill),
    )
}

/// The viewer's position on the board, over the board's size.
fn rail_rank(race: Option<&Race>) -> Div {
    let column = div().flex_none().flex().flex_col().items_end();
    let strong = |text: String, color: gpui::Rgba| {
        div()
            .text_size(px(18.))
            .line_height(px(24.))
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_color(color)
            .whitespace_nowrap()
            .child(text)
    };
    let Some(race) = race.filter(|r| !matches!(r.kind, RaceKind::Alone | RaceKind::Unranked))
    else {
        return column.child(strong("–".into(), hex(theme::MUTED)));
    };
    let medal = (race.rank <= rival::PODIUM_SIZE && race.has_medals())
        .then(|| RANK_COLORS[race.rank.saturating_sub(1) as usize]);
    let position = match race.top_percent {
        Some(percent) => app::tr_with_string(
            "leaderboards.rival_top_short",
            &[("percent", number(percent).into())],
        ),
        None => ordinal(race.rank),
    };
    column
        .child(strong(position, hex(medal.unwrap_or(theme::MUTED))))
        .child(
            div()
                .text_size(px(theme::TINY_SIZE))
                .line_height(px(14.))
                .text_color(hex(theme::SUBTLE))
                .whitespace_nowrap()
                .child(tr_with(
                    "leaderboards.rival_of_total",
                    &[("total", number(race.total).into())],
                )),
        )
}

impl LeaderboardsPage {
    /// RailItem
    fn rail_item(
        &mut self,
        item: &RailItem,
        selected: bool,
        closest: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewer = crate::services::leaderboards::viewer();
        let race = item.race.as_ref();
        let rival = race
            .filter(|race| race.kind != RaceKind::Outside)
            .and_then(|race| race.rival.as_ref())
            .and_then(|rival| rival.user.as_ref());
        let line = race
            .map(|race| race_line(race, &item.metric))
            .unwrap_or_default();
        let art = match &item.game {
            Some(game) => {
                let cover = self.image(game.cover_image_url.as_deref(), Pic::Cover, cx);
                div()
                    .w(px(44.))
                    .h(px(66.))
                    .flex_none()
                    .rounded(px(4.))
                    .bg(hex(0x1a1a1a))
                    .children(cover.map(|cover| crate::components::cover::cover_rounded(cover, 4.)))
            }
            None => tile(&item.metric.id, item.value.unwrap_or(0.0) as i64),
        };
        let faces = rival.map(|rival| {
            let own = self.image(
                viewer.as_ref().and_then(|v| v.profile_image_url.as_deref()),
                Pic::Avatar,
                cx,
            );
            let other = self.image(rival.profile_image_url.as_deref(), Pic::Avatar, cx);
            div()
                .flex_none()
                .flex()
                .gap(px(2.))
                .child(avatar(own, 20., false))
                .child(avatar(other, 20., false))
        });
        let key = item.key.clone();
        div()
            .id(SharedString::from(format!("side-{}", item.key)))
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(8.))
            .px(px(12.))
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(hex(theme::BODY))
            .bg(white(if selected { 0.1 } else { 0.0 }))
            .transitions(|t| t.bg(millis(150).with_easing(ease)))
            .when(!selected, |d| d.hover(|s| s.bg(white(0.05))))
            .on_click(cx.listener(move |page, _, _, cx| page.open_item(&key, cx)))
            .child(art)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(item.title.clone()),
                    )
                    .children(item.value.map(|value| {
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .line_height(px(16.))
                            .child(rival_value(&item.metric, value))
                    }))
                    .when(!line.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(theme::SMALL_SIZE))
                                .line_height(px(16.))
                                .text_color(hex(theme::SUBTLE))
                                .when(closest, |d| {
                                    d.font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                })
                                .children(faces)
                                .child(div().flex_1().min_w_0().child(line)),
                        )
                    }),
            )
            .child(rail_rank(race))
            .into_any_element()
    }

    /// Nothing when the list loaded empty, placeholders while it
    /// loads.
    fn rail_group(
        &mut self,
        title: SharedString,
        view: &View,
        games: bool,
        loading: bool,
        selected: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let items: Vec<(usize, &RailItem)> = view
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.game.is_some() == games)
            .collect();
        if !loading && items.is_empty() {
            return None;
        }
        let group = div().flex().flex_col().gap(px(2.)).child(
            div()
                .pb(px(6.))
                .px(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(theme::BODY))
                .child(title),
        );
        let group = if items.is_empty() {
            group.children((0..4).map(|_| skeleton(None, 60., 4., self.started, hex(0x444444))))
        } else {
            group.children(items.into_iter().map(|(index, item)| {
                self.rail_item(
                    item,
                    selected == Some(item.key.as_str()),
                    view.closest == Some(index),
                    cx,
                )
            }))
        };
        Some(group.into_any_element())
    }

    pub(super) fn render_rail(
        &mut self,
        view: &View,
        tab: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stats = tab == "stats";
        let selected = view.open_key.as_deref().filter(|_| !stats);
        let (metrics_loading, games_loading) = (self.rival.loading, self.games.loading);
        let overall = self.rail_group(
            tr("leaderboards.rival_overall"),
            view,
            false,
            metrics_loading,
            selected,
            cx,
        );
        let by_game = self.rail_group(
            tr("leaderboards.rival_by_game"),
            view,
            true,
            games_loading,
            selected,
            cx,
        );
        let ink = if stats { theme::MUTED } else { theme::BODY };
        div()
            .w(px(RAIL_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(16.))
            .pt(px(20.))
            .px(px(16.))
            .pb(px(32.))
            .border_r_1()
            .border_color(theme::border())
            .children(overall)
            .children(by_game)
            .child(
                div()
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .id("side-stats")
                            .group("side-stats")
                            .h(px(40.))
                            .px(px(12.))
                            .rounded(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(ink))
                            .bg(white(if stats { 0.1 } else { 0.0 }))
                            .transitions(|t| {
                                t.bg(millis(150).with_easing(ease))
                                    .text_color(millis(150).with_easing(ease))
                            })
                            .when(!stats, |d| {
                                d.hover(|s| s.bg(white(0.05)).text_color(hex(theme::MUTED)))
                            })
                            .on_click(cx.listener(|page, _, _, cx| page.change_view("stats", cx)))
                            .child(
                                svg()
                                    .path(icon("graph"))
                                    .size(px(16.))
                                    .flex_none()
                                    .text_color(hex(ink))
                                    .when(!stats, |s| {
                                        s.group_hover("side-stats", |st| {
                                            st.text_color(hex(theme::MUTED))
                                        })
                                    }),
                            )
                            .child(tr("leaderboards.tab_stats")),
                    ),
            )
            .into_any_element()
    }
}
