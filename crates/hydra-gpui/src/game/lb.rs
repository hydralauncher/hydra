//! The game page's ranking card: the top five of the game's board with the
//! viewer pinned under them and their nudge; the scope, period and metric
//! selectors (shared with the Rankings page through the same localStorage
//! keys) with their sliding indicators; every state (loading, error with
//! retry, the empty week / all time / friends boards, solo, the sign-in
//! hint); the metal rank strips (14-stop gradients and the 7s shine sweep),
//! profile banners and avatars; and "View full ranking", which opens the
//! game's board on the Rankings page.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, Corners, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, PaintQuad, ParentElement, Pixels, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, img, millis, point, prelude::*, px,
    size, svg,
};
use hydra_core::leaderboards::{self as lb, Board, CardState, Nudge};

use super::GamePage;
use super::widgets::skeleton;
use crate::app;
use crate::assets::icon;
use crate::components::tooltip;
use crate::components::{ButtonTheme, button};
use crate::gradients::render_linear;
use crate::images::render_image;
use crate::services::leaderboards::{self as api, FetchError};
use crate::theme::{self, Tween, ease, hex, white};

const PERIOD_STORAGE_KEY: &str = "leaderboard-period";
const SCOPE_STORAGE_KEY: &str = "leaderboard-scope";
const EXTENDED: &str = "GAME_LEADERBOARDS_EXTENDED";
const SHINE_CYCLE: f32 = 7.0;
const SHINE_SWEEP: f32 = 3.85;

/// The selectors' sliding indicator: 0.46s with an overshoot.
fn indicator_tween(at: f32) -> Tween {
    Tween::new(at, 460.0, |t| theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, t))
}

/// The loaded board and the filters it was asked with.
struct Loaded {
    board_key: String,
    board: Board,
    period: String,
    scope: String,
    metric: String,
}

pub struct Leaderboard {
    pub period: String,
    scope: String,
    selected_metric: String,
    /// The metrics the API serves for games (None until they answer).
    served: Option<Vec<String>>,
    loaded: Option<Loaded>,
    failed_key: Option<String>,
    attempt: u32,
    request_id: u64,
    /// The selectors' indicators, as option indexes.
    period_t: Tween,
    scope_t: Tween,
    metric_t: Tween,
    /// The banner shade on hover (0.2s), by user id.
    shades: HashMap<String, Tween>,
    /// The card's width at the last frame (narrow at 360px and below).
    width: Rc<Cell<f32>>,
    /// The game page opened: load on the next frame.
    pub open_pending: bool,
    pub textures: HashMap<(&'static str, u32), Arc<RenderImage>>,
    pub started: Instant,
    shine_waits: Rc<Cell<bool>>,
}

fn request_shine_frame(
    bounds: Bounds<Pixels>,
    cycle: f32,
    waits: &Rc<Cell<bool>>,
    window: &mut Window,
    cx: &mut App,
) {
    if crate::anim_image::paused(window, cx) || !window.content_mask().bounds.intersects(&bounds) {
        return;
    }
    if cycle < SHINE_SWEEP {
        crate::pace::request_frame(window, crate::pace::DECORATIVE);
        return;
    }
    if waits.replace(true) {
        return;
    }
    let waits = waits.clone();
    let view = window.current_view();
    let delay = Duration::from_secs_f32(SHINE_CYCLE - cycle);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| {
            waits.set(false);
            cx.notify(view);
        });
    })
    .detach();
}

fn stored(key: &str, allowed: &[&str], fallback: &str) -> String {
    app::storage_get(key)
        .map(|v| v.trim_matches('"').to_string())
        .filter(|v| allowed.contains(&v.as_str()))
        .unwrap_or_else(|| fallback.to_string())
}

fn extended() -> bool {
    crate::services::features::enabled(EXTENDED)
}

fn viewer() -> Option<lb::User> {
    app::user_details().and_then(|u| lb::normalize_user(&u))
}

/// A board value as text, by its metric.
fn format_value(metric: &str, value: f64) -> String {
    let i18n = app::i18n();
    match metric {
        "playtime" => {
            let (unit, amount) = lb::duration_parts(value, lb::MAX_MINUTES_TO_SHOW_IN_PLAYTIME);
            i18n.t_with(
                &format!("leaderboard.value_{unit}"),
                &[("amount", i18n.format_number(amount).into())],
            )
        }
        "streak" => i18n.t_count("leaderboard.value_days", value, &[]),
        _ => i18n.format_number(value),
    }
}

impl Leaderboard {
    pub fn new(_period: String) -> Self {
        let period = stored(PERIOD_STORAGE_KEY, &lb::PERIODS, "week");
        let scope = stored(SCOPE_STORAGE_KEY, &lb::SCOPES, "global");
        Leaderboard {
            period_t: indicator_tween(if period == "all" { 1.0 } else { 0.0 }),
            scope_t: indicator_tween(if scope == "friends" { 1.0 } else { 0.0 }),
            metric_t: indicator_tween(0.0),
            period,
            scope,
            selected_metric: "playtime".into(),
            served: None,
            loaded: None,
            failed_key: None,
            attempt: 0,
            request_id: 0,
            shades: HashMap::new(),
            width: Rc::new(Cell::new(0.0)),
            open_pending: false,
            textures: HashMap::new(),
            started: Instant::now(),
            shine_waits: Rc::new(Cell::new(false)),
        }
    }

    /// The filters the request uses: global when signed out, playtime
    /// without the extended boards, else a metric the API serves.
    fn effective(&self) -> (String, String) {
        let ext = extended();
        let scope = if ext && app::api().is_logged_in() {
            self.scope.clone()
        } else {
            "global".to_string()
        };
        let served = lb::served_metrics(self.served.as_deref());
        let metric = if !ext {
            "playtime".to_string()
        } else if served.contains(&self.selected_metric.as_str()) {
            self.selected_metric.clone()
        } else {
            served[0].to_string()
        };
        (scope, metric)
    }

    fn metric_index(&self) -> f32 {
        let (_, metric) = self.effective();
        lb::served_metrics(self.served.as_deref())
            .iter()
            .position(|m| *m == metric)
            .unwrap_or(0) as f32
    }
    /// The metal strip's 14-stop background, as a texture (GPUI CE quads take
    /// two stops).
    fn metal(&mut self, tier: &'static str, scale: f32) -> Arc<RenderImage> {
        let key = (tier, (scale * 100.0) as u32);
        self.textures
            .entry(key)
            .or_insert_with(|| {
                let stops: &[(u8, u8, u8, f32)] = match tier {
                    "gold" => &[
                        (232, 173, 21, 0.6),
                        (213, 144, 15, 11.31),
                        (232, 173, 21, 16.44),
                        (228, 170, 21, 29.24),
                        (202, 137, 14, 34.32),
                        (202, 136, 14, 40.3),
                        (236, 190, 26, 45.31),
                        (236, 189, 26, 50.2),
                        (179, 121, 13, 55.81),
                        (102, 71, 10, 82.04),
                        (163, 122, 19, 85.71),
                        (152, 113, 18, 87.27),
                        (80, 56, 8, 93.47),
                        (62, 45, 8, 96.6),
                    ],
                    "silver" => &[
                        (227, 227, 227, 0.6),
                        (205, 205, 205, 11.31),
                        (232, 232, 232, 16.44),
                        (226, 226, 226, 29.24),
                        (190, 190, 190, 34.32),
                        (189, 189, 189, 40.3),
                        (238, 238, 238, 45.31),
                        (226, 226, 226, 50.2),
                        (167, 167, 167, 55.81),
                        (98, 98, 98, 82.04),
                        (175, 175, 175, 85.71),
                        (151, 151, 151, 87.27),
                        (70, 70, 70, 93.47),
                        (54, 54, 54, 96.6),
                    ],
                    _ => &[
                        (232, 102, 21, 0.6),
                        (213, 121, 15, 11.31),
                        (232, 127, 21, 16.44),
                        (228, 125, 21, 29.24),
                        (202, 93, 14, 34.32),
                        (202, 80, 14, 40.3),
                        (236, 131, 26, 45.31),
                        (178, 111, 44, 50.2),
                        (179, 63, 13, 55.81),
                        (102, 42, 10, 82.04),
                        (163, 62, 19, 85.71),
                        (152, 74, 18, 87.27),
                        (80, 27, 8, 93.47),
                        (62, 20, 8, 96.6),
                    ],
                };
                let stops = stops
                    .iter()
                    .map(|&(r, g, b, at)| (theme::rgba8(r, g, b, 1.0), at / 100.0))
                    .collect();
                let (w, h) = ((40.0 * scale) as u32, (56.0 * scale) as u32);
                render_image(render_linear(w, h, &[(189.58, stops)], 1.0))
            })
            .clone()
    }

    /// The shine band (3x the strip's height), its opacity baked in.
    fn shine(&mut self, tier: &'static str, scale: f32) -> Arc<RenderImage> {
        let key = (
            match tier {
                "gold" => "shine-gold",
                "silver" => "shine-silver",
                _ => "shine-bronze",
            },
            (scale * 100.0) as u32,
        );
        self.textures
            .entry(key)
            .or_insert_with(|| {
                let (edge, alpha) = match tier {
                    "gold" => ((255, 244, 200), 1.0),
                    "silver" => ((255, 255, 255), 0.6),
                    _ => ((255, 244, 200), 0.35),
                };
                let e = |a: f32| theme::rgba8(edge.0, edge.1, edge.2, a);
                let stops = vec![
                    (e(0.0), 0.40),
                    (e(0.35), 0.46),
                    (theme::rgba8(255, 255, 255, 0.7), 0.50),
                    (e(0.35), 0.54),
                    (e(0.0), 0.60),
                ];
                let (w, h) = ((40.0 * scale) as u32, (168.0 * scale) as u32);
                render_image(render_linear(w, h, &[(195.0, stops)], alpha))
            })
            .clone()
    }
}

// ---- loading ------------------------------------------------------------------

impl GamePage {
    fn lb_board_key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.route.shop,
            self.route.object_id,
            viewer().map(|v| v.id).unwrap_or_else(|| "anonymous".into())
        )
    }

    fn lb_request_key(&self) -> String {
        let (scope, metric) = self.leaderboard.effective();
        format!(
            "{}|{}|{scope}|{metric}|{}",
            self.lb_board_key(),
            self.leaderboard.period,
            self.leaderboard.attempt
        )
    }

    /// The game page opened: the stored filters, the served metrics, the board.
    pub(super) fn lb_open(&mut self, cx: &mut Context<Self>) {
        if !self.leaderboards_enabled || !lb::is_leaderboard_shop(&self.route.shop) {
            return;
        }
        self.lb_load_metrics(cx);
        self.lb_load_board(cx);
    }

    /// Loads the board with the session, retried without it when signed out.
    fn lb_load_board(&mut self, cx: &mut Context<Self>) {
        if self.route.object_id.is_empty() || !lb::is_leaderboard_shop(&self.route.shop) {
            return;
        }
        let (scope, metric) = self.leaderboard.effective();
        let state = &mut self.leaderboard;
        state.request_id += 1;
        state.failed_key = None;
        let id = state.request_id;
        let request = lb::card_request(
            &self.route.shop,
            &self.route.object_id,
            &metric,
            &self.leaderboard.period,
            &scope,
            app::api().is_logged_in(),
        );
        let key = self.lb_request_key();
        let board_key = self.lb_board_key();
        let period = self.leaderboard.period.clone();
        let weak = cx.entity().downgrade();
        let settle = move |result: Result<serde_json::Value, FetchError>, cx: &mut gpui::App| {
            let board = result.ok().and_then(|v| lb::normalize_board(&v));
            let _ = weak.update(cx, |page, cx| {
                let state = &mut page.leaderboard;
                if state.request_id != id {
                    return;
                }
                match board {
                    Some(board) => {
                        state.loaded = Some(Loaded {
                            board_key,
                            board,
                            period,
                            scope,
                            metric,
                        })
                    }
                    None => {
                        state.loaded = None;
                        state.failed_key = Some(key);
                    }
                }
                cx.notify();
            });
        };
        let anonymous = lb::Request {
            needs_auth: false,
            ..request.clone()
        };
        let needs_auth = request.needs_auth;
        api::fetch(
            &request,
            move |result, cx| match result {
                Err(FetchError::SignedOut) if needs_auth => api::fetch(&anonymous, settle, cx),
                other => settle(other, cx),
            },
            cx,
        );
        cx.notify();
    }

    /// The metrics the API serves for games (with the
    /// GAME_LEADERBOARDS_EXTENDED flag on).
    fn lb_load_metrics(&mut self, cx: &mut Context<Self>) {
        if !extended() {
            return;
        }
        let weak = cx.entity().downgrade();
        api::fetch(
            &lb::metrics_request("game"),
            move |result, cx| {
                let ids = result
                    .ok()
                    .and_then(|v| lb::normalize_metrics(&v))
                    .map(|metrics| metrics.into_iter().map(|m| m.id).collect::<Vec<_>>());
                let _ = weak.update(cx, |page, cx| {
                    let before = page.leaderboard.effective().1;
                    page.leaderboard.served = ids;
                    let at = page.leaderboard.metric_index();
                    page.leaderboard.metric_t = indicator_tween(at);
                    if page.leaderboard.effective().1 != before {
                        page.lb_load_board(cx);
                    } else {
                        cx.notify();
                    }
                });
            },
            cx,
        );
    }

    fn lb_set(&mut self, kind: &'static str, value: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        let state = &mut self.leaderboard;
        match kind {
            "scope" => {
                app::storage_set(SCOPE_STORAGE_KEY, value);
                state.scope = value.to_string();
                state
                    .scope_t
                    .set(if value == "friends" { 1.0 } else { 0.0 }, now);
            }
            "period" => {
                app::storage_set(PERIOD_STORAGE_KEY, value);
                state.period = value.to_string();
                state
                    .period_t
                    .set(if value == "all" { 1.0 } else { 0.0 }, now);
            }
            _ => {
                state.selected_metric = value.to_string();
                let at = state.metric_index();
                state.metric_t.set(at, now);
            }
        }
        self.lb_load_board(cx);
    }
}

// ---- rendering ------------------------------------------------------------------

/// The empty card: icon (20px), title, description, action.
fn card_empty(
    glyph: Option<&'static str>,
    title: SharedString,
    description: Option<SharedString>,
    action: Option<(SharedString, AnyElementAction)>,
) -> AnyElement {
    div()
        .p(px(16.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .children(glyph.map(|g| {
            svg()
                .path(icon(g))
                .size(px(20.))
                .text_color(hex(theme::BODY))
        }))
        .child(
            div()
                .text_center()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(title),
        )
        .children(description.map(|d| {
            div()
                .text_center()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .child(d)
        }))
        .children(action.map(|(label, on_click)| {
            button("lb-empty-action", ButtonTheme::Outline)
                .small(true)
                .label(label)
                .on_click(move |_, window, cx| on_click(window, cx))
        }))
        .into_any_element()
}

type AnyElementAction = Box<dyn Fn(&mut gpui::Window, &mut gpui::App)>;

/// The footer: a top border, padding 12 16 8, its content centered.
fn card_footer(content: impl IntoElement) -> AnyElement {
    div()
        .pt(px(8.))
        .child(div().h(px(1.)).bg(theme::border()))
        .child(
            div()
                .pt(px(12.))
                .pb(px(8.))
                .px(px(16.))
                .flex()
                .justify_center()
                .child(content),
        )
        .into_any_element()
}

/// The gap before the pinned viewer row: three 3px dots.
fn gap_dots() -> AnyElement {
    div()
        .h(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .children((0..3).map(|_| {
            div()
                .size(px(3.))
                .rounded(px(1.5))
                .bg(theme::with_alpha(hex(theme::MUTED), 0.3))
        }))
        .into_any_element()
}

impl GamePage {
    pub(super) fn render_leaderboard(
        &mut self,
        now: Instant,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.leaderboards_enabled || !lb::is_leaderboard_shop(&self.route.shop) {
            return None;
        }
        if std::mem::take(&mut self.leaderboard.open_pending) {
            self.lb_open(cx);
        }
        let i18n = app::i18n();
        let scale = window.scale_factor();
        let viewer = viewer();
        let signed_in = viewer.is_some();
        let ext = extended();
        let (scope, metric) = self.leaderboard.effective();
        let period = self.leaderboard.period.clone();
        let served: Vec<&'static str> = lb::served_metrics(self.leaderboard.served.as_deref());
        let show_scope = ext && signed_in;
        let show_metrics = ext && served.len() > 1;

        // another game's board never shows here
        let board_key = self.lb_board_key();
        let has_error =
            self.leaderboard.failed_key.as_deref() == Some(self.lb_request_key().as_str());
        let current = self
            .leaderboard
            .loaded
            .as_ref()
            .filter(|l| l.board_key == board_key);
        let (board, data_period, data_scope, data_metric) = match current {
            Some(l) => (
                Some(l.board.clone()),
                l.period.clone(),
                l.scope.clone(),
                l.metric.clone(),
            ),
            None => (None, period.clone(), scope.clone(), metric.clone()),
        };
        let state = lb::card_state(
            true,
            has_error,
            board.as_ref(),
            &data_period,
            &data_scope,
            viewer.as_ref().map(|v| v.id.as_str()),
        );
        // a filter change shows the skeleton, not the old board
        let showing_old = data_period != period || data_scope != scope || data_metric != metric;
        let state = match state {
            CardState::Hidden => return None,
            CardState::Error => CardState::Error,
            _ if showing_old => CardState::Loading,
            other => other,
        };

        let title: SharedString = if ext {
            format!(
                "{} · {}",
                i18n.t("leaderboard.title"),
                i18n.t(&format!("leaderboard.metric_{metric}"))
            )
        } else {
            i18n.t("leaderboard.title")
        }
        .into();

        let narrow = self.leaderboard.width.get() <= 360.0;
        for tween in [
            &self.leaderboard.period_t,
            &self.leaderboard.scope_t,
            &self.leaderboard.metric_t,
        ] {
            if tween.running(now) {
                self.needs_frame = true;
            }
        }
        // the selectors: equal columns, a sliding #262626 indicator (0.46s
        // with an overshoot), the names as tooltips on icon options (and on
        // all of them when the card is too narrow for the names)
        let selector = |kind: &'static str,
                        options: Vec<(String, SharedString, SharedString)>,
                        value: &str,
                        at: f32,
                        cx: &mut Context<Self>| {
            let count = options.len().max(1);
            let fixed = kind != "period" && !narrow;
            let mut el = div()
                .id(SharedString::from(format!("lb-{kind}")))
                .h(px(34.))
                .p(px(2.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(theme::DARK_BACKGROUND))
                .relative()
                .flex()
                .gap(px(2.))
                .map(|d| {
                    if fixed {
                        d.flex_none()
                            .w(px(count as f32 * 32.0 + (count as f32 - 1.0) * 2.0 + 6.0))
                    } else {
                        d.flex_1()
                    }
                })
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let n = count as f32;
                            let w = (f32::from(bounds.size.width) - (n - 1.0) * 2.0) / n;
                            window.paint_quad(
                                PaintQuad::new(Bounds {
                                    origin: point(
                                        bounds.origin.x + px(at * (w + 2.0)),
                                        bounds.origin.y,
                                    ),
                                    size: size(px(w), bounds.size.height),
                                })
                                .background(hex(0x262626))
                                .corner_radii(Corners::all(px(6.))),
                            );
                        },
                    )
                    .absolute()
                    .top(px(2.))
                    .left(px(2.))
                    .right(px(2.))
                    .bottom(px(2.)),
                );
            for (i, (id, label, glyph)) in options.into_iter().enumerate() {
                let selected = id == value;
                let text_label = kind == "period" && !narrow;
                let option =
                    div()
                        .id(SharedString::from(format!("lb-{kind}-{id}")))
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(if selected { theme::MUTED } else { theme::BODY }))
                        .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                        .hover(|s| s.text_color(hex(theme::MUTED)))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.lb_set(kind, &id, cx);
                        }))
                        .map(|d| {
                            if text_label {
                                d.child(label.clone())
                            } else {
                                d.child(svg().path(glyph).size(px(14.)).text_color(hex(
                                    if selected { theme::MUTED } else { theme::BODY },
                                )))
                            }
                        });
                let option = if text_label {
                    option
                } else {
                    tooltip::attach_selector(option, format!("lb-{kind}-{i}"), label)
                };
                el = el.child(option);
            }
            el
        };
        let t = |key: &str| -> SharedString { i18n.t(key).into() };
        let mut controls = div().pt(px(16.)).px(px(16.)).pb(px(12.)).flex().gap(px(8.));
        if show_scope {
            let at = self.leaderboard.scope_t.value(now);
            controls = controls.child(selector(
                "scope",
                vec![
                    (
                        "global".into(),
                        t("leaderboard.scope_global"),
                        icon("globe"),
                    ),
                    (
                        "friends".into(),
                        t("leaderboard.scope_friends"),
                        icon("people"),
                    ),
                ],
                &scope,
                at,
                cx,
            ));
        }
        let at = self.leaderboard.period_t.value(now);
        controls = controls.child(selector(
            "period",
            vec![
                (
                    "week".into(),
                    t("leaderboard.period_week"),
                    icon("calendar"),
                ),
                ("all".into(), t("leaderboard.period_all"), icon("infinity")),
            ],
            &period,
            at,
            cx,
        ));
        if show_metrics {
            let at = self.leaderboard.metric_t.value(now);
            let options = served
                .iter()
                .map(|id| {
                    (
                        id.to_string(),
                        t(&format!("leaderboard.metric_{id}")),
                        crate::pages::leaderboards::metric_icon(id),
                    )
                })
                .collect();
            controls = controls.child(selector("metric", options, &metric, at, cx));
        }

        let see_all = || {
            div()
                .id("lb-see-all")
                .group("lb-see-all")
                .flex()
                .items_center()
                .gap(px(4.))
                .cursor_pointer()
                .text_color(hex(theme::BODY))
                .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                .hover(|s| s.text_color(hex(theme::MUTED)).underline())
                .child(
                    svg()
                        .path(icon("trophy"))
                        .size(px(12.))
                        .text_color(hex(theme::BODY)),
                )
                .child(i18n.t("leaderboard.see_full_ranking"))
        };

        let mut body = div().flex().flex_col();
        match state {
            CardState::Loading => {
                body = body.child(
                    div()
                        .px(px(16.))
                        .pb(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children((0..5).map(|_| skeleton(None, 56.0, 4.0, self.skeleton_started))),
                );
                // the footer's space, so the card doesn't grow when the board lands
                if signed_in {
                    body = body.child(div().opacity(0.0).child(card_footer(see_all())));
                }
            }
            CardState::Error => {
                let weak = cx.entity().downgrade();
                body = body.child(card_empty(
                    None,
                    t("leaderboard.error_title"),
                    None,
                    Some((
                        t("leaderboard.retry"),
                        Box::new(move |_, cx| {
                            let _ = weak.update(cx, |page, cx| {
                                page.leaderboard.attempt += 1;
                                page.lb_load_board(cx);
                            });
                        }),
                    )),
                ));
            }
            CardState::EmptyWeek => {
                let weak = cx.entity().downgrade();
                body = body.child(card_empty(
                    Some("clock"),
                    t("leaderboard.empty_week_title"),
                    Some(t("leaderboard.empty_week_description")),
                    Some((
                        t("leaderboard.see_all_time"),
                        Box::new(move |_, cx| {
                            let _ = weak.update(cx, |page, cx| page.lb_set("period", "all", cx));
                        }),
                    )),
                ));
            }
            CardState::EmptyAll => {
                body = body.child(card_empty(
                    Some("trophy"),
                    t("leaderboard.empty_all_title"),
                    Some(t("leaderboard.empty_all_description")),
                    None,
                ));
            }
            _ => {}
        }
        if matches!(
            state,
            CardState::Ready | CardState::Solo | CardState::EmptyFriends
        ) {
            if state == CardState::EmptyFriends {
                body = body.child(card_empty(
                    Some("people"),
                    t("leaderboard.empty_friends_title"),
                    Some(t("leaderboard.empty_friends_description")),
                    None,
                ));
            }
            let board = board.clone().unwrap_or_default();
            let nudge = if state == CardState::Ready {
                lb::nudge(&board, viewer.as_ref(), &data_scope).map(|n| match n {
                    Nudge::Leading => i18n.t("leaderboard.nudge_leading"),
                    Nudge::ToTop { gap, rank } => i18n.t_with(
                        "leaderboard.nudge_to_top",
                        &[
                            ("amount", format_value(&data_metric, gap).into()),
                            ("rank", rank.to_string().into()),
                        ],
                    ),
                    Nudge::Behind {
                        gap, target_rank, ..
                    } => i18n.t_with(
                        "leaderboard.nudge_behind",
                        &[
                            ("amount", format_value(&data_metric, gap).into()),
                            ("rank", target_rank.to_string().into()),
                        ],
                    ),
                })
            } else {
                None
            };
            let rows = lb::build_rows(&board, viewer.as_ref(), lb::CARD_SIZE);
            let mut list = div().px(px(16.)).flex().flex_col().gap(px(8.));
            for row in rows {
                if row.gap_before {
                    list = list.child(gap_dots());
                }
                list = list.child(self.lb_row(
                    row.entry,
                    row.is_viewer,
                    nudge.clone(),
                    &data_metric,
                    now,
                    scale,
                    cx,
                ));
            }
            body = body.child(list);
            if state == CardState::EmptyFriends {
                body = body.child(card_footer(
                    button("lb-find-friends", ButtonTheme::Outline)
                        .small(true)
                        .label(t("leaderboard.find_friends"))
                        .on_click(|_, _, cx| crate::friends_window::open(false, cx)),
                ));
            }
            if state == CardState::Solo {
                body = body.child(card_empty(
                    Some("people"),
                    t("leaderboard.solo_title"),
                    Some(t("leaderboard.solo_description")),
                    Some((
                        t("leaderboard.find_friends"),
                        Box::new(|_, cx| crate::friends_window::open(false, cx)),
                    )),
                ));
            }
            if state == CardState::Ready && signed_in {
                // the game's board on the Rankings page, with the scope on screen
                let link = lb::game_page_link(&self.route.shop, &self.route.object_id, &data_scope);
                body = body.child(card_footer(see_all().on_click(cx.listener(
                    move |_, _, _, cx| cx.emit(crate::nav::NavEvent::Navigate(link.clone())),
                ))));
            }
        }
        // the sign-in hint and "Sign in"
        if !signed_in {
            body = body.child(
                div().pt(px(8.)).px(px(16.)).child(
                    div()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(white(0.15))
                        .p(px(13.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(if show_scope || show_metrics {
                                    t("leaderboard.sign_in_hint")
                                } else {
                                    t("leaderboard.sign_in_hint_position")
                                }),
                        )
                        .child(
                            div()
                                .id("lb-sign-in")
                                .h(px(28.))
                                .px(px(12.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .rounded(px(6.))
                                .bg(hex(theme::MUTED))
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::DARK_BACKGROUND))
                                .cursor_pointer()
                                .transitions(|t| t.opacity(millis(200).with_easing(ease)))
                                .hover(|s| s.opacity(0.85))
                                .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                                .on_click(|_, _, cx| {
                                    crate::services::auth_window::open(
                                        crate::services::auth_window::Page::SignIn,
                                        cx,
                                    )
                                })
                                .child(t("leaderboard.sign_in")),
                        ),
                ),
            );
        }
        let width = self.leaderboard.width.clone();
        let content = div()
            .relative()
            .pb(px(8.))
            .child(
                canvas(
                    move |bounds, _, _| width.set(f32::from(bounds.size.width)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(controls)
            .child(body)
            .into_any_element();
        Some(self.section("leaderboard", title, now, content, cx))
    }

    /// A board row with `strip`: the metal (or plain) rank strip, the 40px
    /// avatar, the name and "You", the nudge under the viewer's name and the
    /// value; a banner with its shade when the player has one.
    #[allow(clippy::too_many_arguments)]
    fn lb_row(
        &mut self,
        entry: lb::Entry,
        is_viewer: bool,
        nudge: Option<String>,
        metric: &str,
        now: Instant,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tier = lb::rank_tier(entry.rank);
        // the sweep runs for 3.85s of every 7s, and only the metal strips
        // show it; slow enough for 60 fps (pace.rs)
        let cycle = self.leaderboard.started.elapsed().as_secs_f32() % SHINE_CYCLE;
        let sweep = theme::ease_in_out((cycle / SHINE_SWEEP).min(1.0));
        let shine_waits = self.leaderboard.shine_waits.clone();
        let metal = matches!(tier, "gold" | "silver" | "bronze").then(|| {
            (
                self.leaderboard.metal(tier, scale),
                self.leaderboard.shine(tier, scale),
            )
        });
        let avatar_key = entry
            .user
            .profile_image_url
            .as_ref()
            .filter(|u| !u.is_empty())
            .map(|u| (format!("avatar40:{u}"), u.clone()));
        if let Some((key, url)) = &avatar_key {
            self.images.request(key, url, super::Recipe::Fill(40, 40));
        }
        let banner_key = entry
            .user
            .background_image_url
            .as_ref()
            .filter(|u| !u.is_empty())
            .map(|u| (format!("banner-lb:{u}"), u.clone()));
        if let Some((key, url)) = &banner_key {
            // no wider than the sidebar (380px at most) in device pixels:
            // animated banners keep every frame, a 720px decode held tens
            // of MB per player
            self.images.request(
                key,
                url,
                super::Recipe::MaxWidth((380.0 * scale).ceil() as u32),
            );
        }
        let avatar = avatar_key.and_then(|(k, _)| self.images.get(&k).map(|i| i.image.clone()));
        let banner = banner_key.and_then(|(k, _)| self.images.get(&k).cloned());
        let has_banner = banner.is_some();
        // the banner's shade lifts by 0.1 on hover (0.2s ease)
        let user_id = entry.user.id.clone();
        let avatar_id = SharedString::from(format!("lb-avatar-{user_id}"));
        let shade_t = self
            .leaderboard
            .shades
            .entry(user_id.clone())
            .or_insert_with(|| Tween::new(0.0, 200.0, ease));
        if shade_t.running(now) {
            self.needs_frame = true;
        }
        let shade = shade_t.value(now);
        let rank = entry.rank;
        let (rest, hover) = if has_banner {
            (white(0.0), white(0.0))
        } else if is_viewer {
            (white(0.05), white(0.08))
        } else {
            (white(0.03), white(0.05))
        };
        let strip = match metal {
            Some((metal, shine)) => div()
                .relative()
                .w(px(40.))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            request_shine_frame(bounds, cycle, &shine_waits, window, cx);
                            let _ = window.paint_image(
                                bounds,
                                bounds,
                                Corners::default(),
                                0.0,
                                metal,
                                0,
                                false,
                            );
                            let h = f32::from(bounds.size.height);
                            let y = -3.2 * h + 4.6 * h * sweep;
                            let band = Bounds {
                                origin: point(bounds.origin.x, bounds.origin.y + px(y)),
                                size: size(bounds.size.width, px(h * 3.0)),
                            };
                            let _ = window.paint_image(
                                bounds,
                                band,
                                Corners::default(),
                                0.0,
                                shine,
                                0,
                                false,
                            );
                            // the rim
                            window.paint_quad(
                                PaintQuad::new(Bounds {
                                    origin: bounds.origin,
                                    size: size(bounds.size.width, px(1.)),
                                })
                                .background(white(0.48)),
                            );
                            window.paint_quad(
                                PaintQuad::new(Bounds {
                                    origin: bounds.origin,
                                    size: size(px(1.), px(h * 0.82)),
                                })
                                .background(
                                    gpui::linear_gradient(
                                        180.0,
                                        gpui::linear_color_stop(white(0.48), 0.6),
                                        gpui::linear_color_stop(white(0.0), 1.0),
                                    ),
                                ),
                            );
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(
                    div()
                        .relative()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::black(0.9))
                        .child(rank.to_string()),
                ),
            None => div()
                .w(px(40.))
                .h_full()
                .flex_none()
                .bg(hex(0x1a1a1a))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(theme::HINT_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(theme::BODY))
                .child(rank.to_string()),
        };
        let name_line = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(
                div()
                    .min_w_0()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(crate::app::collapse_spaces(&entry.user.display_name)),
            )
            .when(is_viewer, |d| {
                d.child(
                    div()
                        .flex_none()
                        .h(px(18.))
                        .px(px(8.))
                        .rounded(px(9.))
                        .bg(hex(0xffffff))
                        .flex()
                        .items_center()
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(0x000000))
                        .child(app::tr("leaderboard.you")),
                )
            });
        // the subtitle: the nudge, with the graph icon (12px/16)
        let subtitle = nudge.filter(|_| is_viewer).map(|nudge| {
            div()
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(4.))
                .min_w_0()
                .child(
                    svg()
                        .path(icon("graph"))
                        .size(px(12.))
                        .flex_none()
                        .text_color(hex(theme::BODY)),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(nudge),
                )
        });
        div()
            .id(SharedString::from(format!("lb-row-{user_id}")))
            .relative()
            .h(px(56.))
            .rounded(px(4.))
            .overflow_hidden()
            .flex()
            .items_center()
            .gap(px(12.))
            .pr(px(16.))
            .bg(rest)
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .hover(move |s| s.bg(hover))
            .cursor_pointer()
            .on_hover(cx.listener({
                let user_id = user_id.clone();
                move |page, hovered: &bool, _, cx| {
                    if let Some(t) = page.leaderboard.shades.get_mut(&user_id) {
                        t.set(if *hovered { 1.0 } else { 0.0 }, Instant::now());
                    }
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(crate::nav::NavEvent::Navigate(format!(
                    "/profile/{user_id}"
                )))
            }))
            .children(banner.map(|b| {
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let bw = f32::from(bounds.size.width);
                        let bh = f32::from(bounds.size.height);
                        let a = b.aspect();
                        let (w, h) = if a > bw / bh {
                            (bh * a, bh)
                        } else {
                            (bw, bw / a)
                        };
                        let rect = Bounds {
                            origin: point(
                                bounds.origin.x + px((bw - w) / 2.0),
                                bounds.origin.y + px((bh - h) / 2.0),
                            ),
                            size: size(px(w), px(h)),
                        };
                        // the banner covers its box, centered; an animated one plays
                        let shown = b.image.frame_in(bounds, window, cx);
                        let _ = window.paint_image(
                            bounds,
                            rect,
                            Corners::all(px(4.)),
                            0.0,
                            shown,
                            0,
                            false,
                        );
                        // 90deg: #0d0d0d at .9 / .65 (55%) / .35, each 0.1
                        // lighter on hover, as two 2-stop quads
                        let dark = |a: f32| theme::with_alpha(hex(0x0d0d0d), a - 0.1 * shade);
                        let split = bw * 0.55;
                        for (x0, x1, c0, c1) in [
                            (0.0, split, dark(0.9), dark(0.65)),
                            (split, bw, dark(0.65), dark(0.35)),
                        ] {
                            window.paint_quad(
                                PaintQuad::new(Bounds {
                                    origin: point(bounds.origin.x + px(x0), bounds.origin.y),
                                    size: size(px(x1 - x0), bounds.size.height),
                                })
                                .background(
                                    gpui::linear_gradient(
                                        90.0,
                                        gpui::linear_color_stop(c0, 0.0),
                                        gpui::linear_color_stop(c1, 1.0),
                                    )
                                    .color_space(gpui::ColorSpace::Srgb),
                                ),
                            );
                        }
                    },
                )
                .absolute()
                .inset_0()
            }))
            .child(strip)
            // the 40px avatar: a 1px border, 4px corners; GPUI clips square, so
            // the picture rounds itself, and it needs an id to play (an
            // animated avatar's frames advance in the img's element state)
            .child(
                div()
                    .relative()
                    .w(px(40.))
                    .h(px(40.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::border())
                    .overflow_hidden()
                    .flex_none()
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match avatar {
                        Some(a) => d.child(
                            img(a)
                                .size_full()
                                .rounded(px(4.))
                                .object_fit(gpui::ObjectFit::Cover)
                                .id(avatar_id),
                        ),
                        None => d.child(
                            svg()
                                .path(icon("person"))
                                .size(px(28.))
                                .text_color(hex(theme::MUTED)),
                        ),
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(name_line)
                    .children(subtitle),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .min_w(px(56.))
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(format_value(metric, entry.value)),
            )
            // the 1px inner border
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(white(0.06)),
            )
            .into_any_element()
    }
}
