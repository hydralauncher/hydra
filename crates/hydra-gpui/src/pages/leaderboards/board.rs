//! One board as a race: the hero with the viewer against the player right
//! ahead of them and what it takes to pass, then the ranking around the two
//! (strip rows). Also the segmented selector and the avatar the page shares.

use std::time::Instant;

use gpui::{
    AnyElement, BoxShadow, Context, Div, ElementTransform, FontWeight, InteractiveElement,
    IntoElement, MotionDurationExt, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, linear_color_stop,
    linear_gradient, millis, prelude::*, px, relative, svg,
};
use hydra_core::leaderboards::{self as lb, Metric, ValueType};
use hydra_core::rival::{self, Race, RaceKind};
use image::{DynamicImage, Rgba, RgbaImage};

use super::{
    LeaderboardsPage, Pic, View, duration, number, ordinal, place, race_line, rich_line,
    rival_amount, rival_unit, rival_value, tr_s,
};
use crate::anim_image::fill;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::skeleton::skeleton;
use crate::components::{ButtonTheme, button};
use crate::nav::NavEvent;
use crate::theme::{self, ease, hex, white};

/// $rival-enter: 0.45s cubic-bezier(0.2, 0.8, 0.2, 1), the gap 0.1s later.
const ENTER_SECONDS: f32 = 0.45;
const ENTER_GAP_DELAY: f32 = 0.1;
const ENTER_SHIFT: f32 = 32.0;
const ENTER_SCALE: f32 = 0.7;
/// @container rival-hero (max-width: 720px): too narrow for a face beside
/// its numbers.
const NARROW_HERO: f32 = 720.0;
/// @container rival-hero (max-width: 600px): the gap goes under the faces.
const COMPACT_HERO: f32 = 600.0;
const FACE_SIZE: f32 = 96.0;
/// The composed art's height; the hero covers itself with it.
const ART_HEIGHT: f32 = 420.0;
const ART_GAP: f32 = 3.0;
const ART_SURFACE: [u8; 3] = [0x1a, 0x1a, 0x1a];
const ROW_HEIGHT: f32 = 56.0;
const ROW_GAP: f32 = 4.0;
const GAP_MARK_HEIGHT: f32 = 20.0;
/// A list longer than this builds only the rows near the viewport.
const WINDOWED_ROWS: usize = 24;
const WINDOW_MARGIN: f32 = 600.0;
/// $rank-gold-color, $rank-silver-color, $rank-bronze-color and their ribbons.
const MEDALS: [(u32, u32); 3] = [
    (0xf3c611, 0xa8870c),
    (0xd0d1d7, 0x8a8b91),
    (0xd08a52, 0x8f5a2e),
];

/// A label over a segmented control; the chosen option's
/// fill and every label color ease in 200ms.
pub(super) fn selector(
    id: &'static str,
    label: SharedString,
    options: Vec<(SharedString, SharedString)>,
    value: &str,
    on_change: impl Fn(&mut LeaderboardsPage, &str, &mut Context<LeaderboardsPage>) + Clone + 'static,
    cx: &mut Context<LeaderboardsPage>,
) -> Div {
    let items = options.into_iter().enumerate().map(|(i, (option, text))| {
        let selected = option.as_ref() == value;
        let on_change = on_change.clone();
        div()
            .id((id, i))
            .h(px(28.))
            .px(px(12.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(if selected { hex(0x262626) } else { white(0.0) })
            // the background and the label's color ease (0.2s)
            .transitions(|t| {
                t.bg(millis(200).with_easing(ease))
                    .text_color(millis(200).with_easing(ease))
            })
            .text_size(px(theme::SMALL_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if selected {
                hex(theme::MUTED)
            } else {
                hex(theme::BODY)
            })
            .when(!selected, |d| d.hover(|s| s.text_color(hex(theme::MUTED))))
            .on_click(cx.listener(move |page, _, _, cx| {
                if !selected {
                    on_change(page, &option, cx);
                }
            }))
            .child(div().whitespace_nowrap().child(text))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .min_h(px(14.))
                .text_size(px(theme::TINY_SIZE))
                .text_color(hex(theme::BODY))
                .child(label),
        )
        .child(
            div()
                .h(px(34.))
                .p(px(2.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::DARK_BACKGROUND))
                .flex()
                .items_center()
                .gap(px(2.))
                .children(items),
        )
}

/// A bordered square, the person glyph without a picture.
pub(super) fn avatar(
    image: Option<crate::anim_image::Picture>,
    size: f32,
    inner_border: bool,
) -> Div {
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded(px(4.))
        .overflow_hidden()
        .bg(hex(theme::BACKGROUND))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(image) => d.child(
                div()
                    .absolute()
                    .inset(px(1.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    // GPUI clips square: the picture rounds itself
                    .child(crate::components::cover::cover_rounded(image, 4.))
                    .when(inner_border, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(px(4.))
                                .border_2()
                                .border_color(theme::with_alpha(hex(0x0d0d0d), 0.9)),
                        )
                    }),
            ),
            None => d.child(
                svg()
                    .path(icon(if size * 0.7 >= 24.0 {
                        "person-24"
                    } else {
                        "person"
                    }))
                    .size(px(size * 0.7))
                    .text_color(hex(theme::MUTED)),
            ),
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(4.))
                .border_1()
                .border_color(theme::border()),
        )
}

/// The strip row's "You" pill.
fn you_pill() -> Div {
    div()
        .h(px(18.))
        .px(px(8.))
        .flex_none()
        .rounded(px(9.))
        .bg(hex(0xffffff))
        .flex()
        .items_center()
        .text_size(px(theme::TINY_SIZE))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(0x000000))
        .child(tr("leaderboard.you"))
}

/// An icon, a title, a description and one action, centered.
pub(super) fn block_message(
    glyph: Option<&'static str>,
    title: SharedString,
    description: SharedString,
    action: impl IntoElement,
) -> Div {
    div()
        .py(px(40.))
        .px(px(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .children(glyph.map(|glyph| {
            svg()
                .path(icon(glyph))
                .size(px(32.))
                .text_color(hex(theme::BODY))
        }))
        .child(
            div()
                .min_h(px(20.))
                .text_size(px(theme::HINT_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(theme::MUTED))
                .text_center()
                .child(title),
        )
        .child(
            div()
                .max_w(px(360.))
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
                .text_color(hex(theme::BODY))
                .text_center()
                .child(description),
        )
        .child(div().pt(px(8.)).child(action))
}

/// The rank medal: the ribbons, the disc with its rim and the rank. It
/// holds still (no shine sweep: nothing here draws while nothing changes).
fn medal(rank: u32) -> Div {
    let (disc, ribbon) = MEDALS[(rank.clamp(1, 3) - 1) as usize];
    div()
        .relative()
        .w(px(24.))
        .h(px(26.))
        .flex_none()
        .child(
            svg()
                .path(icon("medal-ribbon"))
                .absolute()
                .top_0()
                .left_0()
                .w(px(24.))
                .h(px(26.))
                .text_color(hex(ribbon)),
        )
        .child(
            div()
                .absolute()
                .left(px(4.))
                .top(px(9.))
                .size(px(16.))
                .rounded_full()
                .bg(hex(disc))
                // drop-shadow(0 0 4px 45%): one more layer per pixel on a CPU
                .when(!theme::software_rendering(), |d| {
                    d.shadow(vec![
                        BoxShadow::new(px(0.), px(0.), theme::with_alpha(hex(disc), 0.45))
                            .blur_radius(px(4.)),
                    ])
                })
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .absolute()
                        .inset(px(1.5))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::black(0.22)),
                )
                .child(
                    div()
                        .text_size(px(theme::TINY_SIZE))
                        .line_height(px(16.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(hex(theme::DARK_BACKGROUND))
                        .child(rank.to_string()),
                ),
        )
}

/// .leaderboard-row__strip--plain: a medal on the top 3 of a board with
/// medals, else the number (the top 10, the viewer and a row over a banner
/// in full color).
fn rank_cell(rank: u32, medals: bool, viewer: bool, banner: bool) -> Div {
    let cell = div().w(px(44.)).flex_none().flex().justify_center();
    if medals && rank <= rival::PODIUM_SIZE {
        return cell.child(medal(rank));
    }
    let top = rank <= 10;
    cell.text_size(px(theme::HINT_SIZE))
        .font_weight(if top {
            FontWeight::EXTRA_BOLD
        } else {
            FontWeight::BOLD
        })
        .text_color(theme::with_alpha(
            hex(theme::MUTED),
            if top || viewer || banner { 1.0 } else { 0.55 },
        ))
        // the raw rank (no thousands separator)
        .child(rank.to_string())
}

/// .leaderboard-row__gap: three dots where ranks are skipped.
fn gap_mark() -> Div {
    div()
        .h(px(GAP_MARK_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .children((0..3).map(|_| {
            div()
                .size(px(3.))
                .rounded_full()
                .bg(theme::with_alpha(hex(theme::MUTED), 0.3))
        }))
}

/// What every row of one ranking shares.
struct RowLook {
    medals: bool,
    can_report: bool,
    metric: Metric,
    game: Option<(String, String)>,
}

/// .leaderboards__report: a 24px icon button (rgba(0,0,0,.45) -> .7), shown
/// while its row (`group`) is hovered.
fn report_button(
    entry: &lb::Entry,
    look: &RowLook,
    group: SharedString,
    cx: &mut Context<LeaderboardsPage>,
) -> Stateful<Div> {
    let id = format!("lb-row-report-{}", entry.user.id);
    let report_group = SharedString::from(format!("{id}-report"));
    // the report button's `title`
    let title = tr_with(
        "leaderboards.report_cheater",
        &[("name", entry.user.display_name.clone().into())],
    );
    let (entry, metric, game) = (entry.clone(), look.metric.clone(), look.game.clone());
    let el = div()
        .id(SharedString::from(id))
        .group(report_group.clone())
        .size(px(24.))
        .rounded(px(4.))
        .bg(theme::black(0.45))
        .opacity(0.)
        .transitions(|t| {
            t.bg(millis(200).with_easing(ease))
                .opacity(millis(200).with_easing(ease))
        })
        .group_hover(group, |s| s.opacity(1.))
        .hover(|s| s.opacity(1.).bg(theme::black(0.7)))
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(move |page, _, _, cx| {
            cx.stop_propagation();
            page.report(entry.clone(), metric.clone(), game.clone(), cx);
        }))
        .child(
            svg()
                .path(icon("report-12"))
                .size(px(12.))
                .text_color(hex(theme::BODY))
                .group_hover(report_group, |s| s.text_color(hex(theme::MUTED)))
                .transitions(|t| t.text_color(millis(200).with_easing(ease))),
        );
    crate::components::title_tip::title(el, title)
}

fn sample(image: &RgbaImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let (x, y) = (x - 0.5, y - 0.5);
    let (left, top) = (x.floor(), y.floor());
    let (fx, fy) = (x - left, y - top);
    let at = |dx: i32, dy: i32| {
        let pixel = image.get_pixel(
            (left as i32 + dx).clamp(0, w - 1) as u32,
            (top as i32 + dy).clamp(0, h - 1) as u32,
        );
        [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32]
    };
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    std::array::from_fn(|i| {
        (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy
    })
}

/// .leaderboards-rival__art--slices as one picture `width` wide: the week's
/// games side by side, cut on a 10 degree slant, each picture upright and a
/// third larger than its slice.
pub(super) fn compose_slices(images: Vec<DynamicImage>, width: f32) -> RgbaImage {
    let surface = Rgba([ART_SURFACE[0], ART_SURFACE[1], ART_SURFACE[2], 255]);
    // the header banner's size, like the web app's slices
    let (source_w, source_h) = (960.0_f32, 240.0_f32);
    let sources: Vec<RgbaImage> = images
        .into_iter()
        .map(|image| fill(image.into_rgba8(), source_w as u32, source_h as u32))
        .collect();
    if sources.is_empty() {
        return RgbaImage::from_pixel(1, 1, surface);
    }
    let (w, h) = (width.max(1.0), ART_HEIGHT);
    let slant = 10.0_f32.to_radians().tan();
    // the row of slices reaches 6% past each side, so the slant leaves no corner bare
    let slice = ((w * 1.12 - ART_GAP * (sources.len() - 1) as f32) / sources.len() as f32).max(1.0);
    // object-fit: cover; object-position: 50% 28%
    let cover = (slice / source_w).max(h / source_h);
    let (left, top) = (
        (slice - source_w * cover) / 2.0,
        (h - source_h * cover) * 0.28,
    );
    RgbaImage::from_fn(w as u32, h as u32, |px, py| {
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5 - h / 2.0);
        // the row's skewX(-10deg), undone
        let along = x + slant * y + w * 0.06;
        let index = (along / (slice + ART_GAP)).floor();
        let within = along - index * (slice + ART_GAP);
        let Some(source) = (index >= 0.0 && within <= slice)
            .then(|| sources.get(index as usize))
            .flatten()
        else {
            return surface;
        };
        // the picture's skewX(10deg) scale(1.3) about its center, undone
        let (u, v) = ((within - slice / 2.0 - slant * y) / 1.3, y / 1.3);
        let color = sample(
            source,
            (u + slice / 2.0 - left) / cover,
            (v + h / 2.0 - top) / cover,
        );
        Rgba([color[0] as u8, color[1] as u8, color[2] as u8, 255])
    })
}

/// The hero's entry motion at `elapsed` seconds: the faces' progress and the
/// gap's, which starts a moment later.
fn enter_progress(elapsed: f32) -> (f32, f32) {
    let curve = |t: f32| theme::cubic_bezier(0.2, 0.8, 0.2, 1.0, t.clamp(0.0, 1.0));
    (
        curve(elapsed / ENTER_SECONDS),
        curve((elapsed - ENTER_GAP_DELAY) / ENTER_SECONDS),
    )
}

impl LeaderboardsPage {
    pub(super) fn render_race(
        &mut self,
        view: &View,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = self.scope.clone();
        let metric = view.metric();
        let game = view.open_game.clone();
        let (board, has_error) = {
            let (board, error) = self.open_board(view);
            (board.cloned(), error)
        };
        let viewer = crate::services::leaderboards::viewer();
        // without the viewer there is no row or face to draw yet
        let race = self.open_race(view).filter(|_| viewer.is_some());
        let board_key = self.board_key(view).unwrap_or_default();
        let whole = self.whole_board(view).cloned();
        let rows = match (&board, &race, &viewer) {
            (Some(board), Some(race), Some(viewer)) if race.kind != RaceKind::Alone => rival::rows(
                whole.as_ref().unwrap_or(board),
                race,
                &scope,
                viewer,
                whole.is_some(),
            ),
            _ => Vec::new(),
        };
        let title = self.open_title(view);
        let subtitle = if game.is_some() {
            tr_with(
                "leaderboards.rival_this_week",
                &[("metric", tr_s("leaderboards.metric_playtime").into())],
            )
        } else if metric.id == rival::STREAK_METRIC {
            tr("leaderboards.rival_streak_now")
        } else {
            tr("leaderboards.rival_week_only")
        };

        let body = if has_error {
            self.enter = None;
            div()
                .child(block_message(
                    None,
                    tr("leaderboards.error_title"),
                    tr("leaderboards.error_description"),
                    button("lb-retry", ButtonTheme::Outline)
                        .small(true)
                        .label(tr("leaderboards.retry"))
                        .on_click(cx.listener(|page, _, _, cx| page.retry_board(cx))),
                ))
                .into_any_element()
        } else {
            match (&race, &viewer) {
                (Some(race), Some(viewer)) if race.is_race() => {
                    self.race_body(view, race, viewer, &board_key, width, now, window, cx)
                }
                (Some(race), Some(viewer)) => {
                    self.enter = None;
                    self.standing(view, race, viewer, &title, cx)
                }
                _ => {
                    self.enter = None;
                    div()
                        .p(px(24.))
                        .child(skeleton(None, 220., 4., self.started, hex(0x444444)))
                        .into_any_element()
                }
            }
        };

        let art = self.hero_art(view, width, window, cx);
        let shade = |from: f32, to: f32| {
            linear_gradient(
                180.,
                linear_color_stop(theme::with_alpha(hex(theme::BACKGROUND), from), 0.),
                linear_color_stop(theme::with_alpha(hex(theme::BACKGROUND), to), 1.),
            )
        };
        let hero = div()
            .relative()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(hex(0x1a1a1a))
            .flex()
            .flex_col()
            .children(art)
            // the shade that keeps the text readable over the art: one layer,
            // in three pieces because a gradient here has two stops. Square:
            // it has the page's color, so its corners don't show outside the
            // art's round ones, and a rounded gradient gets a dark edge on WARP
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .child(div().h(relative(0.26)).bg(shade(0.2, 0.55)))
                    .child(div().h(relative(0.26)).bg(shade(0.55, 0.9)))
                    .child(div().flex_1().bg(shade(0.9, 0.97))),
            )
            .child(
                div()
                    .relative()
                    .min_h(px(124.))
                    .pt(px(24.))
                    .px(px(24.))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(30.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(hex(0xffffff))
                            .child(title),
                    )
                    .child(
                        div()
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(subtitle),
                    ),
            )
            .child(div().relative().child(body));

        let mut column = div().flex().flex_col().gap(px(24.)).child(hero);
        if !has_error && (!rows.is_empty() || race.is_none()) {
            let look = RowLook {
                medals: race.as_ref().is_some_and(Race::has_medals),
                can_report: self.can_report(),
                metric,
                game,
            };
            // "View full ranking": while the board has more players than the
            // list shows, until the whole board is loaded
            let total = board.as_ref().and_then(|b| b.total).unwrap_or(0.0);
            let more = race
                .as_ref()
                .is_some_and(|race| whole.is_none() && race.total.max(total) > rows.len() as f64);
            let asked = self.expanded.as_deref() == Some(board_key.as_str());
            let busy = asked && self.full_board.loading;
            column = column.child(self.ranking(
                race.is_some().then_some(rows.as_slice()),
                &look,
                more.then_some(busy),
                board_key,
                cx,
            ));
        }
        column.into_any_element()
    }

    /// The hero's art: the open game's, else the art of the viewer's games
    /// of the week in slanted slices. One picture either way.
    fn hero_art(
        &mut self,
        view: &View,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Img> {
        let urls = self.art_urls(view);
        let layer = |art: gpui::Img| {
            art.absolute()
                .inset_0()
                .size_full()
                .rounded(px(4.))
                .object_fit(gpui::ObjectFit::Cover)
        };
        if view.open_game.is_some() {
            let art = self.image(urls.first().map(String::as_str), Pic::Header, cx)?;
            return Some(layer(img(art)));
        }
        self.slices_art(&urls, width, window, cx)
            .map(|art| layer(img(art)))
    }

    /// The entry motion's progress for the face-off of `board_key`, which
    /// plays once each time that face-off comes on screen. Reduced motion
    /// (and software rendering) draws the final state at once.
    fn enter_motion(&mut self, board_key: &str, now: Instant, window: &mut Window) -> (f32, f32) {
        let started = match &self.enter {
            Some((key, at)) if key == board_key => *at,
            _ => {
                self.enter = Some((board_key.to_string(), now));
                now
            }
        };
        if crate::components::gamification::reduced_motion() {
            return (1.0, 1.0);
        }
        let elapsed = now.saturating_duration_since(started).as_secs_f32();
        if elapsed < ENTER_SECONDS + ENTER_GAP_DELAY {
            window.request_animation_frame();
            crate::shell::animating();
        }
        enter_progress(elapsed)
    }

    /// The face-off, what it takes to pass, and who is behind.
    #[allow(clippy::too_many_arguments)]
    fn race_body(
        &mut self,
        view: &View,
        race: &Race,
        viewer: &lb::User,
        board_key: &str,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metric = view.metric();
        let timed = metric.value_type == ValueType::Duration;
        let cutoff = race.kind == RaceKind::Outside;
        let narrow = width <= NARROW_HERO;
        let compact = width <= COMPACT_HERO;
        let (side, pop) = self.enter_motion(board_key, now, window);

        let (gap_big, gap_small) = if race.kind == RaceKind::Tie {
            (
                tr_s("leaderboards.rival_tied"),
                tr_with(
                    "leaderboards.rival_tied_for",
                    &[("rank", number(race.rank as f64).into())],
                ),
            )
        } else {
            let side = if race.kind == RaceKind::Lead {
                "ahead"
            } else {
                "behind"
            };
            if timed {
                (
                    duration(race.gap),
                    tr(&format!("leaderboards.rival_{side}")),
                )
            } else {
                (
                    number(race.gap),
                    tr_with(
                        &format!("leaderboards.rival_{side}_unit"),
                        &[("unit", rival_unit(&metric, race.gap).into())],
                    ),
                )
            }
        };

        // .leaderboards-rival__who: a face and its numbers
        let who = |id: &'static str, face: Div, text: Div, mirrored: bool| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .flex()
                .text_color(hex(theme::BODY))
                .map(|d| match (narrow, mirrored) {
                    (true, false) => d.flex_col().items_start().gap(px(8.)),
                    (true, true) => d.flex_col().items_end().gap(px(8.)),
                    (false, false) => d.items_center().gap(px(16.)),
                    (false, true) => d.flex_row_reverse().items_center().gap(px(16.)),
                })
                .child(face)
                .child(
                    text.min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .when(mirrored, |d| d.items_end().text_right()),
                )
        };
        let name = |text: String| {
            div()
                .max_w_full()
                .text_size(px(18.))
                .line_height(px(24.))
                .font_weight(FontWeight::EXTRA_BOLD)
                .text_color(hex(0xffffff))
                .child(text)
        };
        let value = |amount: f64| {
            div()
                .text_size(px(16.))
                .line_height(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(theme::MUTED))
                .child(rival_value(&metric, amount))
        };
        let small = || {
            div()
                .max_w_full()
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
        };
        let moved = |el: Stateful<Div>, progress: f32, from: f32| {
            el.when(progress < 1.0, |d| {
                d.opacity(progress).transform(ElementTransform::translate(
                    px(from * (1.0 - progress)),
                    px(0.),
                ))
            })
        };

        let own_face = self.image(viewer.profile_image_url.as_deref(), Pic::Face, cx);
        let viewer_id = viewer.id.clone();
        let viewer_side = moved(
            who(
                "lb-row-face-viewer",
                avatar(own_face, FACE_SIZE, true),
                div()
                    .child(name(tr_s("leaderboard.you")))
                    .child(value(race.value))
                    .child(small().child(place(race, &self.scope))),
                false,
            )
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::Navigate(format!("/profile/{viewer_id}")))
            })),
            side,
            -ENTER_SHIFT,
        );

        let rival_side = race.rival.as_ref().map(|target| {
            let user = target.user.as_ref().filter(|_| !cutoff);
            let face = if cutoff {
                // the last place of the top 100, which has no face
                div()
                    .size(px(FACE_SIZE))
                    .flex_none()
                    .rounded(px(4.))
                    .border_2()
                    .border_color(theme::with_alpha(hex(0x0d0d0d), 0.9))
                    .bg(hex(0x262626))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(28.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(hex(0xffffff))
                    .child(rival::TOP_SIZE.to_string())
            } else {
                let picture = self.image(
                    user.and_then(|user| user.profile_image_url.as_deref()),
                    Pic::Face,
                    cx,
                );
                avatar(picture, FACE_SIZE, true)
            };
            let label = if cutoff {
                tr_s("leaderboards.rival_top_100")
            } else {
                user.map(|user| app::collapse_spaces(&user.display_name))
                    .unwrap_or_default()
            };
            let position = if !cutoff && target.rank <= rival::PODIUM_SIZE && race.has_medals() {
                small().child(medal(target.rank))
            } else {
                small().child(ordinal(target.rank))
            };
            let el = who(
                "lb-row-face-rival",
                face,
                div()
                    .child(name(label))
                    .child(value(target.value))
                    .child(position),
                true,
            );
            match user.map(|user| user.id.clone()) {
                Some(id) => el
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavEvent::Navigate(format!("/profile/{id}")))
                    })),
                None => el,
            }
        });

        let gap = div()
            .when(!compact, |d| d.flex_none())
            .when(!narrow, |d| d.min_w(px(150.)))
            .when(narrow && !compact, |d| {
                d.min_h(px(FACE_SIZE)).justify_center()
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .when(pop < 1.0, |d| {
                d.opacity(pop).transform(ElementTransform::scale(
                    ENTER_SCALE + (1.0 - ENTER_SCALE) * pop,
                ))
            })
            .child(
                div()
                    .text_size(px(44.))
                    .line_height(px(48.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(hex(0xffffff))
                    .text_center()
                    .when(!compact, |d| d.whitespace_nowrap())
                    .child(gap_big),
            )
            .child(
                div()
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .text_center()
                    .child(gap_small),
            );

        let rival_side = match rival_side {
            Some(rival_side) => moved(rival_side, side, ENTER_SHIFT).into_any_element(),
            None => div().flex_1().into_any_element(),
        };
        let faces = div().flex().gap(px(16.)).map(|d| {
            if narrow {
                d.items_start()
            } else {
                d.items_center()
            }
        });
        let face_off = div().pt(px(28.)).px(px(24.)).pb(px(24.)).map(|d| {
            if compact {
                // no room for the gap between the faces: it goes under them
                d.flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(faces.child(viewer_side).child(rival_side))
                    .child(gap)
            } else {
                d.child(faces.child(viewer_side).child(gap).child(rival_side))
            }
        });

        // what it takes to pass, when that is in reach
        let amount: hydra_i18n::Arg = rival_amount(&metric, race.need).into();
        let sentence = |text: gpui::StyledText| div().child(text).into_any_element();
        let action: Option<AnyElement> = if race.kind == RaceKind::Lead {
            Some(tr("leaderboards.rival_act_lead").into_any_element())
        } else if metric.id == rival::STREAK_METRIC {
            Some(tr("leaderboards.rival_act_streak").into_any_element())
        } else if !race.reachable {
            None
        } else {
            match (race.kind, &race.rival) {
                (RaceKind::Behind, Some(target)) => Some(sentence(rich_line(
                    "leaderboards.rival_act_behind",
                    &[
                        ("amount", amount),
                        ("rank", number(target.rank as f64).into()),
                    ],
                ))),
                (RaceKind::Tie, _) => Some(sentence(rich_line(
                    "leaderboards.rival_act_tie",
                    &[
                        ("amount", amount),
                        ("rank", number(race.rank as f64).into()),
                    ],
                ))),
                (RaceKind::Outside, _) => Some(sentence(rich_line(
                    "leaderboards.rival_act_outside",
                    &[("amount", amount)],
                ))),
                _ => None,
            }
        };
        // the board where the viewer is closest to moving up, when it is another
        let closest = view
            .closest
            .filter(|index| Some(*index) != view.open_item)
            .map(|index| &view.items[index]);
        let play = view
            .open_game
            .clone()
            .filter(|(shop, object_id)| self.can_play(shop, object_id, cx));
        let callout = (action.is_some() || closest.is_some() || play.is_some()).then(|| {
            let text = |child: AnyElement| {
                div()
                    .flex_grow(1.)
                    .flex_shrink(1.)
                    .flex_basis(px(260.))
                    .min_w_0()
                    .text_size(px(18.))
                    .line_height(px(26.))
                    .text_color(hex(theme::MUTED))
                    .child(child)
            };
            let row = div()
                .mx(px(24.))
                .py(px(12.))
                .px(px(16.))
                .rounded(px(4.))
                .bg(white(0.05))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(16.))
                .gap_y(px(12.));
            let row = match (action, closest) {
                (Some(action), _) => row.child(text(action)),
                (None, Some(item)) => {
                    let key = item.key.clone();
                    row.child(text(sentence(rich_line(
                        "leaderboards.rival_act_closer",
                        &[("board", item.title.clone().into())],
                    ))))
                    .child(
                        button("lb-go-closest", ButtonTheme::Outline)
                            .label(tr("leaderboards.rival_go"))
                            .on_click(cx.listener(move |page, _, _, cx| page.open_item(&key, cx))),
                    )
                }
                (None, None) => row,
            };
            row.children(play.map(play_button))
        });

        let chaser = race
            .below
            .as_ref()
            .filter(|below| race.kind != RaceKind::Lead && race.value > below.value)
            .map(|below| {
                rich_line(
                    "leaderboards.rival_chaser",
                    &[
                        (
                            "name",
                            app::collapse_spaces(&below.user.display_name).into(),
                        ),
                        (
                            "amount",
                            rival_amount(&metric, race.value - below.value).into(),
                        ),
                    ],
                )
            });

        div()
            .flex()
            .flex_col()
            .child(face_off)
            .children(callout)
            .child(
                div()
                    .min_h(px(18.))
                    .mt(px(12.))
                    .mx(px(24.))
                    .mb(px(20.))
                    .text_size(px(theme::HINT_SIZE))
                    .line_height(px(18.))
                    .text_color(hex(theme::BODY))
                    .children(chaser),
            )
            .into_any_element()
    }

    /// Standing: a board without a race (no friend on it, the viewer not on
    /// it, or nobody known ahead).
    fn standing(
        &mut self,
        view: &View,
        race: &Race,
        viewer: &lb::User,
        title: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metric = view.metric();
        let alone = race.kind == RaceKind::Alone;
        let line = match race.kind {
            RaceKind::Alone if view.open_game.is_some() => app::tr_with_string(
                "leaderboards.rival_empty_game",
                &[("board", title.to_string().into())],
            ),
            RaceKind::Alone => tr_s("leaderboards.empty_friends_title"),
            RaceKind::Solo => place(race, &self.scope),
            _ => race_line(race, &metric),
        };
        let global = self.global_standing(view).filter(|_| alone);
        let face = self.image(viewer.profile_image_url.as_deref(), Pic::Face, cx);
        let play = view
            .open_game
            .clone()
            .filter(|(shop, object_id)| !alone && self.can_play(shop, object_id, cx));
        let actions = div().px(px(24.)).pb(px(24.)).flex().flex_wrap().gap(px(8.));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .pt(px(28.))
                    .px(px(24.))
                    .pb(px(16.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(16.))
                    .child(avatar(face, FACE_SIZE, true))
                    .child(
                        div()
                            .flex_grow(1.)
                            .flex_shrink(1.)
                            .flex_basis(px(280.))
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .line_height(px(26.))
                                    .text_color(hex(theme::MUTED))
                                    .child(line),
                            )
                            .children(global.map(|(rank, total)| {
                                div()
                                    .line_height(px(20.))
                                    .text_color(hex(theme::BODY))
                                    .child(rich_line(
                                        "leaderboards.rival_empty_global",
                                        &[
                                            ("rank", number(rank as f64).into()),
                                            ("total", number(total).into()),
                                        ],
                                    ))
                            })),
                    ),
            )
            .when(alone, |d| {
                d.child(
                    actions
                        .child(
                            button("lb-see-global", ButtonTheme::Primary)
                                .label(tr("leaderboards.see_global_ranking"))
                                .on_click(
                                    cx.listener(|page, _, _, cx| page.set_scope("global", cx)),
                                ),
                        )
                        .child(
                            button("lb-find-friends", ButtonTheme::Outline)
                                .label(tr("leaderboards.rival_add_friends"))
                                .on_click(cx.listener(|page, _, _, cx| page.find_friends(cx))),
                        ),
                )
            })
            .children(play.map(|game| {
                div()
                    .px(px(24.))
                    .pb(px(24.))
                    .flex()
                    .child(play_button(game))
            }))
            .into_any_element()
    }

    /// A strip row: one player of the ranking.
    fn ranking_row(
        &mut self,
        row: &rival::Row,
        look: &RowLook,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entry = &row.entry;
        let banner = self.image(entry.user.background_image_url.as_deref(), Pic::Row, cx);
        let picture = self.image(entry.user.profile_image_url.as_deref(), Pic::Avatar, cx);
        let has_banner = banner.is_some();
        let user_id = entry.user.id.clone();
        let group: SharedString = format!("lb-row-{}", entry.user.id).into();
        let shade = |alpha: f32| theme::with_alpha(hex(0x0d0d0d), alpha);
        div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .h(px(ROW_HEIGHT))
            .rounded(px(4.))
            .overflow_hidden()
            .text_color(hex(theme::MUTED))
            .bg(white(match (has_banner, row.is_viewer) {
                (true, _) => 0.0,
                (false, true) => 0.1,
                (false, false) => 0.03,
            }))
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .when(!has_banner && !row.is_viewer, |d| {
                d.hover(|s| s.bg(white(0.05)))
            })
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::Navigate(format!("/profile/{user_id}")))
            }))
            .children(banner.map(|banner| {
                img(banner)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(4.))
                    .object_fit(gpui::ObjectFit::Cover)
            }))
            .when(has_banner, |d| {
                // 90deg #0d0d0d .8 / .55 (55%) / .25 while hovered; at rest
                // .9 / .65 / .35: a second layer adds the difference and
                // fades out (0.2s), so the shade never flashes lighter
                let layer = |from: f32, middle: f32, to: f32| {
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .child(div().h_full().w(relative(0.55)).bg(linear_gradient(
                            90.,
                            linear_color_stop(shade(from), 0.),
                            linear_color_stop(shade(middle), 1.),
                        )))
                        .child(div().h_full().flex_1().bg(linear_gradient(
                            90.,
                            linear_color_stop(shade(middle), 0.),
                            linear_color_stop(shade(to), 1.),
                        )))
                };
                d.child(layer(0.8, 0.55, 0.25)).child(
                    layer(0.5, 2. / 9., 2. / 15.)
                        .id("lb-row-shade")
                        .opacity(1.)
                        .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                        .group_hover(group.clone(), |s| s.opacity(0.)),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    // the same right padding with and without the report button
                    .pr(px(if look.can_report { 36. } else { 16. }))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(rank_cell(
                        entry.rank,
                        look.medals,
                        row.is_viewer,
                        has_banner,
                    ))
                    .child(avatar(picture, 40., false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_weight(FontWeight::BOLD)
                                    .child(app::collapse_spaces(&entry.user.display_name)),
                            )
                            .when(row.is_viewer, |d| d.child(you_pill())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .min_w(px(56.))
                            .flex()
                            .justify_end()
                            .font_weight(FontWeight::BOLD)
                            .whitespace_nowrap()
                            .child(rival_value(&look.metric, entry.value)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(white(0.06)),
            )
            // __action: the report button, quiet until the row is hovered
            .when(look.can_report && !row.is_viewer, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(8.))
                        .flex()
                        .items_center()
                        .child(report_button(entry, look, group.clone(), cx)),
                )
            })
            .into_any_element()
    }

    /// The ranking under the hero: its rows (placeholders while `rows` is
    /// None) and, with `more` (whether it is loading), "View full ranking".
    fn ranking(
        &mut self,
        rows: Option<&[rival::Row]>,
        look: &RowLook,
        more: Option<bool>,
        board_key: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = match rows {
            None => div().flex().flex_col().gap(px(ROW_GAP)).children(
                (0..5).map(|_| skeleton(None, ROW_HEIGHT, 4., self.started, hex(0x444444))),
            ),
            Some(rows) => self.ranking_rows(rows, look, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tr("leaderboards.rival_ranking")),
            )
            .child(list)
            .children(more.map(|busy| {
                div()
                    .mt(px(8.))
                    .pt(px(12.))
                    .px(px(16.))
                    .pb(px(8.))
                    .border_t_1()
                    .border_color(theme::border())
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id("lb-full-ranking")
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(hex(theme::BODY))
                            .child(
                                svg()
                                    .path(icon("trophy"))
                                    .size(px(12.))
                                    .flex_none()
                                    .text_color(hex(theme::BODY)),
                            )
                            .child(tr("leaderboard.see_full_ranking"))
                            .map(|link| {
                                if busy {
                                    // :disabled while the whole board loads
                                    return link.opacity(0.5);
                                }
                                link.cursor_pointer()
                                    .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                                    .hover(|s| s.text_color(hex(theme::MUTED)).underline())
                                    .on_click(cx.listener(move |page, _, _, cx| {
                                        page.expand(board_key.clone(), cx)
                                    }))
                            }),
                    )
            }))
            .into_any_element()
    }

    /// .leaderboards-rival__rows. A long list (the whole ranking) builds
    /// only the rows near the viewport, with spacers for the rest: a hundred
    /// rows cost layout, pictures and downloads only as they come into view.
    fn ranking_rows(&mut self, rows: &[rival::Row], look: &RowLook, cx: &mut Context<Self>) -> Div {
        // each row's block: the space above it, a gap mark, the row
        let block = |index: usize, row: &rival::Row| {
            let above = if index == 0 { 0.0 } else { ROW_GAP };
            let mark = if row.gap_before {
                GAP_MARK_HEIGHT + ROW_GAP
            } else {
                0.0
            };
            above + mark + ROW_HEIGHT
        };
        let windowed = rows.len() > WINDOWED_ROWS;
        // the viewport, measured from the list's top edge (last frame)
        let visible = self.list_top.get().map(|top| {
            let from = self.scroll.viewport_top() - top;
            (
                from - WINDOW_MARGIN,
                from + self.scroll.viewport_height() + WINDOW_MARGIN,
            )
        });
        let top = self.list_top.clone();
        let mut list = div().flex().flex_col().child(
            canvas(
                move |bounds, window, _| {
                    let measured = f32::from(bounds.origin.y);
                    let known = top.replace(Some(measured));
                    // the rows were picked for another place (a jump of the
                    // scrollbar, the first frame): pick them again
                    let moved =
                        known.is_none_or(|known| (known - measured).abs() > WINDOW_MARGIN / 2.0);
                    if windowed && moved {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .w_full()
            .h(px(0.)),
        );
        let (mut offset, mut skipped) = (0.0_f32, 0.0_f32);
        for (index, row) in rows.iter().enumerate() {
            let height = block(index, row);
            let near = !windowed
                || match visible {
                    Some((from, to)) => offset + height >= from && offset <= to,
                    None => index < WINDOWED_ROWS,
                };
            offset += height;
            if !near {
                skipped += height;
                continue;
            }
            if skipped > 0.0 {
                list = list.child(div().h(px(skipped)).flex_none());
                skipped = 0.0;
            }
            list = list.child(
                div()
                    .when(index > 0, |d| d.pt(px(ROW_GAP)))
                    .flex()
                    .flex_col()
                    .gap(px(ROW_GAP))
                    .when(row.gap_before, |d| d.child(gap_mark()))
                    .child(self.ranking_row(row, look, cx)),
            );
        }
        list.when(skipped > 0.0, |d| d.child(div().h(px(skipped)).flex_none()))
    }
}

/// The desktop's "Play" on a game's board: the browser cannot launch games.
fn play_button((shop, object_id): (String, String)) -> Stateful<Div> {
    button("lb-play", ButtonTheme::Primary)
        .glyph("play-fill", 12.)
        .label(tr("leaderboards.rival_play"))
        .on_click(move |_, _, cx| crate::services::games::play(&shop, &object_id, cx))
}
