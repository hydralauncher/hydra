//! The Missions tab: the daily and weekly missions, their reset countdowns
//! and the period rollover refetch, and the sidebar (level, streak and
//! passives boxes), behind the GAMIFICATION flag on the own profile, with
//! the missions' reads and the claim and swap actions (account writes,
//! answered locally by `HYDRA_GAMIFICATION_MOCK=1`). The trails board is
//! `trails.rs`; the reward effects are `components/gamification/effects.rs`.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, PathBuilder, PathStyle, Rgba, SharedString, StatefulInteractiveElement,
    StrokeOptions, Styled, Task, Window, canvas, div, linear_color_stop, linear_gradient, millis,
    point, prelude::*, px, svg,
};
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::gamification::{
    self as logic, Mission, MissionPeriod, Missions, Progress, STREAK_DAYS_SHOWN, STREAK_STAGES,
    Trail,
};
use hydra_i18n::Arg;
use lyon::tessellation::{LineCap, LineJoin};
use serde_json::Value;

use super::ProfilePage;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::gamification::{
    done_icon, effects, flame_icon, number, pixel_icon, progress_icon, reward_chips, xp_bar,
};
use crate::components::toast;
use crate::components::tooltip::{self, Place};
use crate::services::gamification;
use crate::theme::{self, hex, white};
use crate::ui_thread;

/// $dim
const DIM: u32 = 0x6b6c72;
/// $locked
const LOCKED: u32 = 0x2a2a2e;
/// $warning-color
const WARNING: u32 = theme::WARNING;
/// $easing: cubic-bezier(0.33, 1, 0.68, 1)
fn ease_out(t: f32) -> f32 {
    theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, t)
}
/// ROLLOVER_RETRY_MS
const ROLLOVER_RETRY_MS: i64 = 30_000;
const PROGRESS_CHANGE_REFRESH_DELAY: Duration = Duration::from_millis(1000);
const FOCUS_REFRESH_MIN_INTERVAL: Duration = Duration::from_secs(30);
const INSUFFICIENT_COINS_ERROR: &str = "gamification/insufficient-coins";
/// the section indices of the sidebar's three boxes (their open state)
pub(super) const SECTIONS: [usize; 3] = [4, 5, 6];

#[derive(Default)]
pub(super) struct MissionsTab {
    pub missions: Option<Missions>,
    pub trails: Option<Vec<Trail>>,
    /// the action in flight (`claim:daily:0`), one at a time
    pending_action: Option<String>,
    last_rollover: Option<String>,
    rollover_retry_at: i64,
    tick: Option<Task<()>>,
    pub board: super::trails::Board,
    /// the claim buttons' bounds (the confetti's origin), by element id
    claim_origins: std::cell::RefCell<std::collections::HashMap<String, super::BoundsCell>>,
    /// The scheduled refresh (a new trigger restarts it) and whether it also
    /// refreshes the progress
    refresh_task: Option<Task<()>>,
    refresh_progress: bool,
    /// The last focus refresh (when the tab opened, then each focus refresh)
    last_focus_refresh: Option<Instant>,
    /// the window's focus, watched once the tab first shows
    activation: Option<gpui::Subscription>,
}

impl MissionsTab {
    pub(super) fn pending_action(&self) -> Option<&str> {
        self.pending_action.as_deref()
    }

    /// A claim button's bounds cell (the button writes it as it paints).
    pub(super) fn claim_origin(&self, id: &str) -> super::BoundsCell {
        self.claim_origins
            .borrow_mut()
            .entry(id.to_string())
            .or_default()
            .clone()
    }
}

/// What a finished action toasts.
pub(super) enum Done {
    Claim(Mission),
    Swap { price: i64 },
    Trail { trail: String, level: i64 },
}

/// The GAMIFICATION flag (or the dev mock).
pub(super) fn enabled() -> bool {
    gamification::enabled()
}

pub(super) fn ts(key: &str) -> SharedString {
    tr(&format!("user_profile.{key}"))
}

pub(super) fn ts_with(key: &str, args: &[(&str, Arg)]) -> SharedString {
    app::tr_with(&format!("user_profile.{key}"), args)
}

pub(super) fn ts_count(key: &str, count: f64, args: &[(&str, Arg)]) -> SharedString {
    app::tr_count(&format!("user_profile.{key}"), count, args)
}

/// The API's GET / POST, or the dev mock's answer (never the API).
fn call(api: &HydraApi, method: &'static str, path: String) -> Result<Value, ApiError> {
    if logic::mocked() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        return logic::mock_answer(method, &path, now).ok_or(ApiError::Status {
            status: 404,
            body: None,
        });
    }
    match method {
        "post" => api.post(&path, &Value::Null, Options::default()),
        _ => api.get(&path, &[], Options::default()),
    }
}

fn format_progress(mission: &Mission) -> SharedString {
    let i18n = app::i18n();
    let decimal = |v: f64| i18n.format_number((v * 10.0).round() / 10.0);
    match mission.unit.as_str() {
        "seconds" if mission.target >= 7200.0 => ts_with(
            "mission_progress_hours",
            &[
                ("current", decimal(mission.current / 3600.0).into()),
                ("target", decimal(mission.target / 3600.0).into()),
            ],
        ),
        "seconds" => ts_with(
            "mission_progress_minutes",
            &[
                ("current", ((mission.current / 60.0).floor() as i64).into()),
                ("target", ((mission.target / 60.0).round() as i64).into()),
            ],
        ),
        "days" => ts_count(
            "mission_progress_days",
            mission.target,
            &[
                ("current", (mission.current as i64).into()),
                ("target", (mission.target as i64).into()),
            ],
        ),
        _ => ts_with(
            "mission_progress_count",
            &[
                ("current", number(mission.current as i64).into()),
                ("target", number(mission.target as i64).into()),
            ],
        ),
    }
}

fn countdown(remaining_ms: i64) -> String {
    let total = (remaining_ms / 1000).max(0);
    ts_with(
        "countdown",
        &[
            ("hours", (total / 3600).into()),
            ("minutes", format!("{:02}", (total % 3600) / 60).into()),
            ("seconds", format!("{:02}", total % 60).into()),
        ],
    )
    .to_string()
}

/// A countdown, or the weekday and time (local) when the weekly reset is
/// more than a day away.
fn reset_label(resets_at: &str, now_ms: i64, with_weekday: bool) -> SharedString {
    let reset = hydra_core::library::parse_iso_millis(resets_at).unwrap_or(now_ms);
    let remaining = reset - now_ms;
    if !with_weekday || remaining <= 24 * 60 * 60 * 1000 {
        return ts_with(
            "missions_resets_in",
            &[("time", countdown(remaining).into())],
        );
    }
    use chrono::{Datelike, TimeZone, Timelike};
    let language = app::i18n().language().to_string();
    let local = chrono::Local
        .timestamp_millis_opt(reset)
        .single()
        .unwrap_or_else(chrono::Local::now);
    let weekday = local.weekday().num_days_from_monday() as usize;
    ts_with(
        "missions_resets_on",
        &[
            (
                "day",
                hydra_i18n::intl::weekday_long(&language, weekday).into(),
            ),
            (
                "time",
                hydra_i18n::intl::hour_minute(&language, local.hour(), local.minute()).into(),
            ),
        ],
    )
}

fn period_reset_ms(period: &MissionPeriod) -> i64 {
    hydra_core::library::parse_iso_millis(&period.resets_at).unwrap_or(i64::MAX)
}

/// The ready outline (`--ready::after`): a 1px ring whose color fades from
/// $ink on one side (`to_left`: the right edge; else the bottom) to
/// transparent at `fade` of the way across.
fn ready_outline(radius: f32, to_left: bool, fade: f32) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let ink = hex(theme::MUTED);
            let clear = theme::with_alpha(ink, 0.0);
            let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let r = radius.min(w / 2.0).min(h / 2.0);
            let rect = |x0: f32, y0: f32, rw: f32, rh: f32| {
                gpui::Bounds::new(point(px(x0), px(y0)), gpui::size(px(rw), px(rh)))
            };
            // the strong side's corners: 1px arcs
            let corner = |window: &mut gpui::Window, cx_: f32, cy_: f32, start: f32| {
                let mut path = PathBuilder::stroke(px(1.)).with_style(PathStyle::Stroke(
                    StrokeOptions::default()
                        .with_line_width(1.0)
                        .with_line_cap(LineCap::Butt)
                        .with_line_join(LineJoin::Round),
                ));
                let rr = r - 0.5;
                let at = |a: f32| point(px(cx_ + rr * a.cos()), px(cy_ + rr * a.sin()));
                path.move_to(at(start));
                for step in 1..=8 {
                    path.line_to(at(start + std::f32::consts::FRAC_PI_2 * step as f32 / 8.0));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, ink);
                }
            };
            if to_left {
                // linear-gradient(to left, $ink 0%, transparent 100%)
                let gradient = linear_gradient(
                    270.,
                    linear_color_stop(ink, 0.),
                    linear_color_stop(clear, fade),
                );
                window.paint_quad(gpui::fill(rect(x, y, w - r, 1.0), gradient));
                window.paint_quad(gpui::fill(rect(x, y + h - 1.0, w - r, 1.0), gradient));
                window.paint_quad(gpui::fill(rect(x + w - 1.0, y + r, 1.0, h - 2.0 * r), ink));
                corner(window, x + w - r, y + r, -std::f32::consts::FRAC_PI_2);
                corner(window, x + w - r, y + h - r, 0.0);
            } else {
                // linear-gradient(to top, $ink 0%, transparent 80%)
                let gradient = linear_gradient(
                    0.,
                    linear_color_stop(ink, 0.),
                    linear_color_stop(clear, fade),
                );
                window.paint_quad(gpui::fill(rect(x, y, 1.0, h - r), gradient));
                window.paint_quad(gpui::fill(rect(x + w - 1.0, y, 1.0, h - r), gradient));
                window.paint_quad(gpui::fill(rect(x + r, y + h - 1.0, w - 2.0 * r, 1.0), ink));
                corner(window, x + r, y + h - r, std::f32::consts::FRAC_PI_2);
                corner(window, x + w - r, y + h - r, 0.0);
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The swap glyph: `M13 8a5 5 0 1 1-1.6-3.7` and `M13 2.5v3h-3`, 1.3px.
fn swap_glyph(color: Rgba) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let o = b.origin;
            let at = |x: f32, y: f32| point(o.x + px(x), o.y + px(y));
            let stroke = || {
                PathBuilder::stroke(px(1.3)).with_style(PathStyle::Stroke(
                    StrokeOptions::default()
                        .with_line_width(1.3)
                        .with_line_cap(LineCap::Round)
                        .with_line_join(LineJoin::Round),
                ))
            };
            let mut arc = stroke();
            arc.move_to(at(13.0, 8.0));
            arc.arc_to(point(px(5.), px(5.)), px(0.), true, true, at(11.4, 4.3));
            let mut tip = stroke();
            tip.move_to(at(13.0, 2.5));
            tip.line_to(at(13.0, 5.5));
            tip.line_to(at(10.0, 5.5));
            for path in [arc, tip] {
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .size(px(16.))
    .into_any_element()
}

impl ProfilePage {
    pub(super) fn can_show_missions(&self) -> bool {
        self.is_me() && enabled()
    }

    /// MissionsTab mounted: the missions, the trails and the progress.
    pub(super) fn open_missions(&mut self, cx: &mut Context<Self>) {
        // the trails board starts afresh (its selection, queue and intro)
        self.missions_tab.board = Default::default();
        self.missions_tab.refresh_task = None;
        self.missions_tab.refresh_progress = false;
        self.missions_tab.last_focus_refresh = Some(Instant::now());
        self.refresh_missions(cx, false);
        self.refresh_trails(cx);
        gamification::refresh(cx);
    }

    /// The Missions tab is showing (its effects are mounted).
    fn missions_mounted(&self) -> bool {
        !self.user_id.is_empty()
            && self.tab == hydra_core::profile::Tab::Missions
            && self.can_show_missions()
    }

    /// The missions and trails (and, from a window focus, the progress) load
    /// again 1s after the last trigger.
    fn schedule_missions_refresh(&mut self, with_progress: bool, cx: &mut Context<Self>) {
        self.missions_tab.refresh_progress |= with_progress;
        self.missions_tab.refresh_task = Some(cx.spawn(async move |page, cx| {
            cx.background_executor()
                .timer(PROGRESS_CHANGE_REFRESH_DELAY)
                .await;
            let _ = page.update(cx, |page, cx| {
                page.missions_tab.refresh_task = None;
                let with_progress = std::mem::take(&mut page.missions_tab.refresh_progress);
                if !page.missions_mounted() {
                    return;
                }
                log::info!("Missions tab: refreshing (with the progress: {with_progress})");
                page.refresh_missions(cx, false);
                page.refresh_trails(cx);
                if with_progress {
                    gamification::refresh(cx);
                }
            });
        }));
    }

    /// A game session or its playtime synced while the tab shows.
    pub(super) fn on_game_synced(&mut self, cx: &mut Context<Self>) {
        if self.missions_mounted() {
            self.schedule_missions_refresh(false, cx);
        }
    }

    /// The window's `focus` while the tab shows: at most every 30s, with
    /// the progress.
    fn on_window_focus(&mut self, cx: &mut Context<Self>) {
        if !self.missions_mounted() {
            return;
        }
        let now = Instant::now();
        if self
            .missions_tab
            .last_focus_refresh
            .is_some_and(|at| now.duration_since(at) < FOCUS_REFRESH_MIN_INTERVAL)
        {
            return;
        }
        self.missions_tab.last_focus_refresh = Some(now);
        self.schedule_missions_refresh(true, cx);
    }

    /// A failed `rollover` refetch waits 30s to try again.
    fn refresh_missions(&mut self, cx: &mut Context<Self>, rollover: bool) {
        let (weak, api) = (cx.entity().downgrade(), app::api());
        ui_thread::spawn(
            "profile-missions",
            move || call(&api, "get", "/profile/missions".into()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let loaded = match result.map(serde_json::from_value::<Missions>) {
                        Ok(Ok(missions)) => {
                            gamification::set_missions(missions.clone());
                            page.missions_tab.missions = Some(missions);
                            true
                        }
                        Ok(Err(error)) => {
                            log::error!("Failed to load missions: {error}");
                            false
                        }
                        Err(error) => {
                            log::error!("Failed to load missions: {error}");
                            false
                        }
                    };
                    if rollover && !loaded {
                        page.missions_tab.last_rollover = None;
                        page.missions_tab.rollover_retry_at = app::now_ms() + ROLLOVER_RETRY_MS;
                    }
                    cx.notify();
                });
            },
        );
    }

    fn refresh_trails(&mut self, cx: &mut Context<Self>) {
        let (weak, api) = (cx.entity().downgrade(), app::api());
        ui_thread::spawn(
            "profile-trails",
            move || call(&api, "get", "/profile/trails".into()),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    match result.map(serde_json::from_value::<Vec<Trail>>) {
                        Ok(Ok(trails)) => {
                            page.missions_tab.trails = Some(trails);
                            page.trails_loaded(cx);
                        }
                        _ => log::error!("Failed to load trails"),
                    }
                    cx.notify();
                });
            },
        );
    }

    fn swap_affordable(&self) -> bool {
        let Some(missions) = &self.missions_tab.missions else {
            return false;
        };
        missions.refresh.is_free_available
            || gamification::progress().map_or(0, |p| p.coins) >= missions.refresh.price
    }

    fn no_funds_toast(&self, cx: &mut Context<Self>) {
        let price = self
            .missions_tab
            .missions
            .as_ref()
            .map_or(0, |m| m.refresh.price);
        let balance = number(gamification::progress().map_or(0, |p| p.coins));
        toast::error_with(
            ts("swap_no_funds"),
            ts_with(
                "swap_no_funds_message",
                &[("price", price.into()), ("balance", balance.into())],
            ),
            toast::DEFAULT_MS,
            cx,
        );
    }

    /// One action at a time; the answer's progress applied, the missions
    /// refetched.
    pub(super) fn run_action(
        &mut self,
        id: String,
        path: String,
        done: Done,
        origin: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        if self.missions_tab.pending_action.is_some() {
            return;
        }
        self.missions_tab.pending_action = Some(id);
        cx.notify();
        let (weak, api) = (cx.entity().downgrade(), app::api());
        ui_thread::spawn(
            "profile-mission-action",
            move || call(&api, "post", path),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.missions_tab.pending_action = None;
                    match result {
                        Ok(response) => {
                            if let Some(reward) = response.get("progress") {
                                gamification::apply_reward(reward, cx);
                            }
                            let trail = matches!(done, Done::Trail { .. });
                            page.action_succeeded(done, &response, origin, cx);
                            if trail {
                                page.refresh_trails(cx);
                            } else {
                                page.refresh_missions(cx, false);
                            }
                        }
                        Err(error) => {
                            log::error!("Gamification action failed: {error}");
                            if error.to_string().contains(INSUFFICIENT_COINS_ERROR)
                                || hydra_core::api::response_code(match &error {
                                    hydra_core::api::ApiError::Status { body, .. } => body.as_ref(),
                                    _ => None,
                                })
                                .as_deref()
                                    == Some(INSUFFICIENT_COINS_ERROR)
                            {
                                page.no_funds_toast(cx);
                            } else {
                                toast::error(ts("gamification_action_failed"), cx);
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// claim (POST /profile/missions/:kind/:slot/claim). Never clicked in
    /// tests outside the mock: it writes the account.
    fn claim_mission(
        &mut self,
        mission: Mission,
        origin: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let id = format!("claim:{}:{}", mission.kind, mission.slot);
        let path = format!("/profile/missions/{}/{}/claim", mission.kind, mission.slot);
        self.run_action(id, path, Done::Claim(mission), origin, cx);
    }

    /// swap (POST /profile/missions/:kind/:slot/refresh). An account write.
    fn swap_mission(&mut self, mission: Mission, cx: &mut Context<Self>) {
        if !self.swap_affordable() {
            self.no_funds_toast(cx);
            return;
        }
        let price = self
            .missions_tab
            .missions
            .as_ref()
            .map_or(0, |m| m.refresh.price);
        let id = format!("swap:{}:{}", mission.kind, mission.slot);
        let path = format!(
            "/profile/missions/{}/{}/refresh",
            mission.kind, mission.slot
        );
        self.run_action(id, path, Done::Swap { price }, None, cx);
    }

    /// The claim's or swap's toast (title and message); a
    /// claimed mission celebrates (confetti from its button, the reward
    /// floating from the coins pill), a claimed trail level throws confetti.
    fn action_succeeded(
        &mut self,
        done: Done,
        response: &Value,
        origin: Option<gpui::Bounds<gpui::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let amount = |k: &str| number(response.get(k).and_then(Value::as_i64).unwrap_or(0));
        let was_claimed = response.get("wasClaimed").and_then(Value::as_bool) == Some(true);
        let (title, message) = match done {
            Done::Trail { trail, level } => {
                if was_claimed && let Some(origin) = origin {
                    effects::launch_confetti(origin, cx);
                }
                (
                    ts_with(
                        "reward_claimed_title",
                        &[
                            ("xp", amount("xp").into()),
                            ("coins", amount("coins").into()),
                        ],
                    ),
                    ts_with(
                        "reward_claimed_trail",
                        &[
                            ("trail", ts(&format!("trail_{trail}")).to_string().into()),
                            ("level", level.into()),
                        ],
                    ),
                )
            }
            Done::Claim(mission) => {
                if was_claimed {
                    let reward = |k: &str| response.get(k).and_then(Value::as_i64).unwrap_or(0);
                    effects::celebrate_reward(origin, reward("xp"), reward("coins"), cx);
                }
                let name = tr(&format!(
                    "user_profile.{}",
                    logic::mission_text_key(&mission, "title")
                ))
                .to_string();
                (
                    ts_with(
                        "reward_claimed_title",
                        &[
                            ("xp", amount("xp").into()),
                            ("coins", amount("coins").into()),
                        ],
                    ),
                    ts_with(
                        if mission.kind == "daily" {
                            "reward_claimed_daily"
                        } else {
                            "reward_claimed_weekly"
                        },
                        &[("title", name.into())],
                    ),
                )
            }
            Done::Swap { price } => {
                let swapped: Mission = response
                    .get("mission")
                    .cloned()
                    .and_then(|m| serde_json::from_value(m).ok())
                    .unwrap_or_default();
                let name = tr(&format!(
                    "user_profile.{}",
                    logic::mission_text_key(&swapped, "title")
                ))
                .to_string();
                let message = if response.get("wasFree").and_then(Value::as_bool) == Some(true) {
                    ts_with("mission_swapped_free", &[("title", name.into())])
                } else {
                    ts_with(
                        "mission_swapped_paid",
                        &[("price", price.into()), ("title", name.into())],
                    )
                };
                (ts("mission_swapped"), message)
            }
        };
        toast::show(
            toast::Kind::Success,
            title,
            Some(message),
            toast::DEFAULT_MS,
            cx,
        );
    }

    // ---- rendering ----------------------------------------------------------------

    /// The pending moderation badge: the warning clock with its count's
    /// tooltip.
    pub(super) fn pending_badge(&self, id: String, count: i64) -> Option<AnyElement> {
        if count <= 0 {
            return None;
        }
        let label = ts_count("mission_awaiting_review", count as f64, &[]);
        Some(
            tooltip::attach(
                div()
                    .id(SharedString::from(id.clone()))
                    .flex_none()
                    .flex()
                    .items_center()
                    .cursor(gpui::CursorStyle::Arrow)
                    .child(
                        svg()
                            .path(icon("clock-12"))
                            .size(px(12.))
                            .text_color(hex(WARNING)),
                    ),
                id,
                label,
                Place::Top,
            )
            .into_any_element(),
        )
    }

    /// missions-tab__claim (28px, 12px; the wheel's trail-wheel__cta is
    /// 30px, 13px). The caller adds the click.
    pub(super) fn claim_pill(
        &self,
        id: String,
        height: f32,
        font: f32,
        disabled: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            // .missions-tab__claim, a <button> (the ring; disabled ones aren't stops)
            .when(!disabled, crate::components::focus::keyboard_button)
            .relative()
            .h(px(height))
            .px(px(12.))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(hex(theme::MUTED))
            .bg(hex(theme::MUTED))
            .text_color(hex(theme::DARK_BACKGROUND))
            .text_size(px(font))
            .font_weight(FontWeight::SEMIBOLD)
            .child(ts("claim_reward"))
            .map(|d| {
                if disabled {
                    d.opacity(0.5).cursor_not_allowed()
                } else {
                    d.cursor_pointer()
                        .hover(|s| s.bg(hex(0xdadbe1)))
                        .active(|s| s.opacity(0.7))
                        .transitions(|t| t.bg(millis(200).with_easing(theme::ease)))
                }
            })
    }

    fn claim_button(&self, mission: &Mission, cx: &mut Context<Self>) -> AnyElement {
        let disabled = self.missions_tab.pending_action.is_some();
        let target = mission.clone();
        let id = format!("mission-claim-{}-{}", mission.kind, mission.slot);
        let origin = self.missions_tab.claim_origin(&id);
        self.claim_pill(id.clone(), 28.0, theme::SMALL_SIZE, disabled)
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |page, _, _, cx| {
                    let origin = page.missions_tab.claim_origin(&id).get();
                    page.claim_mission(target.clone(), origin, cx)
                }))
            })
            .child(
                canvas(move |b, _, _| origin.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .into_any_element()
    }

    fn swap_button(&self, mission: &Mission, cx: &mut Context<Self>) -> Option<AnyElement> {
        let missions = self.missions_tab.missions.as_ref()?;
        let affordable = self.swap_affordable();
        let price = missions.refresh.price;
        let hint: SharedString = if missions.refresh.is_free_available {
            ts("swap_free_hint")
        } else if !affordable {
            ts("swap_no_funds")
        } else {
            ts_with("swap_paid_hint", &[("price", price.into())])
        };
        let disabled = self.missions_tab.pending_action.is_some();
        let target = mission.clone();
        let id = SharedString::from(format!("mission-swap-{}-{}", mission.kind, mission.slot));
        let button = div()
            .id(id)
            // a <button> (aria-disabled without the coins: still a stop)
            .when(!disabled, crate::components::focus::keyboard_button)
            .size(px(28.))
            .flex_none()
            .ml_auto()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .border_1()
            .border_color(theme::border())
            .text_color(hex(if affordable { theme::BODY } else { DIM }))
            .map(|d| {
                if !affordable {
                    d.cursor_not_allowed()
                } else if disabled {
                    d
                } else {
                    d.cursor_pointer()
                        .hover(|s| s.border_color(white(0.24)).text_color(hex(theme::MUTED)))
                        .transitions(|t| {
                            t.border_color(millis(200).with_easing(theme::ease))
                                .text_color(millis(200).with_easing(theme::ease))
                        })
                }
            })
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |page, _, _, cx| page.swap_mission(target.clone(), cx)))
            })
            .child(swap_glyph(hex(if affordable { theme::BODY } else { DIM })));
        Some(crate::components::title_tip::title(button, hint).into_any_element())
    }

    fn boost(&self) -> Option<f64> {
        self.missions_tab
            .missions
            .as_ref()
            .and_then(|m| m.cloud_boost_percent)
    }

    fn mission_text(mission: &Mission, weekly: bool) -> AnyElement {
        let key = |field: &str| {
            tr(&format!(
                "user_profile.{}",
                logic::mission_text_key(mission, field)
            ))
        };
        let ready = mission.is_complete && !mission.is_claimed;
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_w_0()
            .child(
                div()
                    .text_color(hex(if weekly && mission.is_claimed {
                        theme::SUBTLE
                    } else {
                        theme::MUTED
                    }))
                    .font_weight(match (weekly, ready) {
                        (true, true) => FontWeight::BOLD,
                        (true, false) => FontWeight::MEDIUM,
                        _ => FontWeight::SEMIBOLD,
                    })
                    .child(key("title")),
            )
            .child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(key("description")),
            )
            .into_any_element()
    }

    /// A daily mission's card (a row in the wide layout).
    fn daily_card(&self, mission: &Mission, wide: bool, cx: &mut Context<Self>) -> AnyElement {
        let ready = mission.is_complete && !mission.is_claimed;
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(28.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::SUBTLE))
            .map(|d| {
                if mission.is_claimed {
                    d.child(done_icon(16., true)).child(ts("mission_claimed"))
                } else if mission.is_complete {
                    d.child(self.claim_button(mission, cx))
                } else {
                    d.child(progress_icon(16.))
                        .child(format_progress(mission))
                        .children(self.pending_badge(
                            format!("mission-pending-{}-{}", mission.kind, mission.slot),
                            mission.pending,
                        ))
                        .children(self.swap_button(mission, cx))
                }
            });
        let reward = reward_chips(
            format!("mission-boost-{}-{}", mission.kind, mission.slot).into(),
            mission.xp,
            mission.coins,
            self.boost(),
        );
        let card = div()
            .id(SharedString::from(format!(
                "daily-mission-{}",
                mission.slot
            )))
            .relative()
            .top(px(0.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(linear_gradient(
                180.,
                linear_color_stop(hex(0x161616), 0.),
                linear_color_stop(hex(0x111111), 1.),
            ))
            .when(mission.is_claimed, |d| d.opacity(0.45))
            .when(!mission.is_claimed, |d| {
                d.hover(move |s| {
                    let s = s.border_color(white(0.24));
                    if wide { s } else { s.top(px(-2.)) }
                })
            })
            .transitions(|t| {
                t.top(millis(200).with_easing(ease_out))
                    .border_color(millis(200).with_easing(theme::ease))
            });
        let card = if wide {
            // the wide layout: icon, text, reward, footer in a row
            card.flex_1()
                .flex()
                .items_center()
                .gap(px(16.))
                .pl(px(20.))
                .pr(px(16.))
                .py(px(16.))
                .child(div().flex_none().child(pixel_icon(
                    logic::mission_icon(mission),
                    28.,
                    false,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Self::mission_text(mission, false)),
                )
                .child(div().flex_none().child(reward))
                .child(footer.flex_none().min_w(px(96.)).justify_end())
        } else {
            card.flex_1()
                .min_w_0()
                .mt(px(18.))
                .min_h(px(236.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .pt(px(32.))
                .px(px(20.))
                .pb(px(16.))
                .child(
                    div()
                        .absolute()
                        .top(px(-18.))
                        .left(px(20.))
                        .child(pixel_icon(logic::mission_icon(mission), 36., false)),
                )
                .child(Self::mission_text(mission, false))
                .child(div().mt_auto().child(reward))
                .child(footer.mt(px(4.)))
        };
        card.when(ready, |d| {
            d.child(ready_outline(8., wide, if wide { 1.0 } else { 0.8 }))
        })
        .into_any_element()
    }

    fn weekly_row(
        &self,
        mission: &Mission,
        last: bool,
        next_ready: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ready = mission.is_complete && !mission.is_claimed;
        let reward = reward_chips(
            format!("mission-boost-{}-{}", mission.kind, mission.slot).into(),
            mission.xp,
            mission.coins,
            self.boost(),
        );
        let meta = || {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .min_w(px(64.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::SUBTLE))
        };
        let right = div()
            .flex()
            .items_center()
            .gap(px(16.))
            .flex_none()
            .map(|d| {
                if mission.is_claimed {
                    d.child(meta().child(ts("mission_claimed")))
                        .child(reward)
                        .child(
                            div()
                                .size(px(28.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(done_icon(16., true)),
                        )
                } else if ready {
                    d.child(reward).child(self.claim_button(mission, cx))
                } else {
                    d.child(
                        meta()
                            .child(progress_icon(16.))
                            .child(format_progress(mission))
                            .children(self.pending_badge(
                                format!("mission-pending-{}-{}", mission.kind, mission.slot),
                                mission.pending,
                            )),
                    )
                    .child(reward)
                    .children(self.swap_button(mission, cx))
                }
            });
        // claimed rows dim their content, not the divider
        let dim = if mission.is_claimed { 0.55 } else { 1.0 };
        div()
            .id(SharedString::from(format!(
                "weekly-mission-{}",
                mission.slot
            )))
            .relative()
            .mx(px(-12.))
            .px(px(12.))
            .py(px(24.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(16.))
            .hover(|s| s.bg(white(0.035)))
            .transitions(|t| t.bg(millis(150).with_easing(theme::ease)))
            .child(div().w(px(24.)).flex_none().opacity(dim).child(pixel_icon(
                logic::mission_icon(mission),
                24.,
                false,
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .opacity(dim)
                    .child(Self::mission_text(mission, true)),
            )
            .child(right.opacity(dim))
            // the divider, apart from the row's radius
            .when(!last && !ready && !next_ready, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(px(1.))
                        .bg(theme::border()),
                )
            })
            .when(ready, |d| d.child(ready_outline(6., true, 1.0)))
            .into_any_element()
    }

    /// missions-tab__section-header: the title, done / total, the reset.
    fn missions_header(
        &self,
        title: SharedString,
        period: &MissionPeriod,
        hint: SharedString,
    ) -> AnyElement {
        let done = period.missions.iter().filter(|m| m.is_complete).count();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(title),
            )
            .child(
                div()
                    .px(px(8.))
                    .rounded(px(4.))
                    .bg(white(0.08))
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(px(18.))
                    .text_color(hex(theme::MUTED))
                    .child(format!("{done} / {}", period.missions.len())),
            )
            .child(
                div()
                    .ml_auto()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(hint),
            )
            .into_any_element()
    }

    /// MissionsTab
    pub(super) fn render_missions(
        &mut self,
        main_w: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now_ms = app::now_ms();
        if self.missions_tab.activation.is_none() {
            self.missions_tab.activation =
                Some(cx.observe_window_activation(window, |page, window, cx| {
                    if window.is_window_active() {
                        page.on_window_focus(cx);
                    }
                }));
        }
        // the countdowns tick each second
        if self.missions_tab.tick.is_none() {
            self.missions_tab.tick = Some(cx.spawn(async move |page, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1000))
                    .await;
                let _ = page.update(cx, |page, cx| {
                    page.missions_tab.tick = None;
                    cx.notify();
                });
            }));
        }
        let Some(missions) = self.missions_tab.missions.clone() else {
            return div().pt(px(24.)).into_any_element();
        };
        // a period rolled over while the tab is open: fetch again (once per
        // period pair; a failure waits 30s)
        let next_reset = period_reset_ms(&missions.daily).min(period_reset_ms(&missions.weekly));
        let rollover = format!("{}:{}", missions.daily.period, missions.weekly.period);
        if now_ms >= next_reset
            && now_ms >= self.missions_tab.rollover_retry_at
            && self.missions_tab.last_rollover.as_deref() != Some(rollover.as_str())
        {
            self.missions_tab.last_rollover = Some(rollover);
            self.refresh_missions(cx, true);
        }
        // @container missions-tab (min-width: 960px)
        let wide = main_w >= 960.0;
        let narrow_page = f32::from(window.viewport_size().width) <= 900.0;
        let daily_cards: Vec<AnyElement> = missions
            .daily
            .missions
            .iter()
            .map(|m| self.daily_card(m, wide, cx))
            .collect();
        let daily_grid = if wide {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(daily_cards)
        } else if narrow_page {
            div().flex().flex_col().gap(px(12.)).children(daily_cards)
        } else {
            div().flex().gap(px(12.)).children(daily_cards)
        };
        let daily = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.missions_header(
                ts("daily_missions"),
                &missions.daily,
                reset_label(&missions.daily.resets_at, now_ms, false),
            ))
            .child(daily_grid);
        let count = missions.weekly.missions.len();
        let rows: Vec<AnyElement> = missions
            .weekly
            .missions
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let next_ready = missions
                    .weekly
                    .missions
                    .get(i + 1)
                    .is_some_and(|n| n.is_complete && !n.is_claimed);
                self.weekly_row(m, i + 1 == count, next_ready, cx)
            })
            .collect();
        let weekly = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.missions_header(
                ts("weekly_missions"),
                &missions.weekly,
                reset_label(&missions.weekly.resets_at, now_ms, true),
            ))
            .child(div().flex().flex_col().children(rows));
        let trails = self.render_trails(main_w, now, window, cx);
        // @container missions-tab (min-width: 1912px): missions on the left,
        // trails in a column of their own (1fr : 1.15fr, gap 48)
        if main_w >= 1912.0 {
            let left = (main_w - 48.0) / 2.15;
            return div()
                .pt(px(24.))
                .flex()
                .items_start()
                .gap(px(48.))
                .child(
                    div()
                        .w(px(left))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(36.))
                        .child(daily)
                        .child(weekly),
                )
                .child(div().flex_1().min_w_0().children(trails))
                .into_any_element();
        }
        let pair = if wide {
            // grid-template-columns: 1fr 1.2fr, gap 32, stretched
            let column = (main_w - 32.0) / 2.2;
            div()
                .flex()
                .gap(px(32.))
                .child(daily.w(px(column)).flex_none())
                .child(weekly.flex_1().min_w_0())
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(36.))
                .child(daily)
                .child(weekly)
        };
        div()
            .pt(px(24.))
            .flex()
            .flex_col()
            .gap(px(36.))
            .child(pair)
            .children(trails)
            .into_any_element()
    }

    /// The level box (the Missions sidebar's and the rail's)
    pub(super) fn level_box(level: i64, xp: i64, xp_to_next_level: Option<i64>) -> AnyElement {
        let max = xp_to_next_level.is_none();
        div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(px(8.))
                    .text_color(hex(theme::MUTED))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .child(ts_with("level_number", &[("level", level.into())])),
                    )
                    .when_some(xp_to_next_level, |d, total| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(ts_with(
                                    "xp_progress",
                                    &[("xp", number(xp).into()), ("total", number(total).into())],
                                )),
                        )
                    }),
            )
            .child(xp_bar(xp, xp_to_next_level))
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(if max {
                        ts("max_level")
                    } else {
                        let total = xp_to_next_level.unwrap_or(0);
                        ts_with(
                            "xp_to_next_level",
                            &[
                                ("xp", number(total - xp).into()),
                                ("level", (level + 1).into()),
                            ],
                        )
                    }),
            )
            .into_any_element()
    }

    fn streak_box(progress: &Progress) -> AnyElement {
        let streak = &progress.login_streak;
        let language = app::i18n().language().to_string();
        let index = logic::streak_stage_index(streak.current);
        let stage = |i: usize| ts(&format!("streak_stage_{}", STREAK_STAGES[i].0));
        let stage_label = if index == 0 {
            ts_with(
                "streak_stage_start",
                &[("stage", stage(1).to_string().into())],
            )
        } else if index + 1 >= STREAK_STAGES.len() {
            ts_with(
                "streak_stage_top",
                &[("stage", stage(index).to_string().into())],
            )
        } else {
            ts_with(
                "streak_stage_next",
                &[
                    ("stage", stage(index).to_string().into()),
                    ("next", stage(index + 1).to_string().into()),
                    ("days", STREAK_STAGES[index + 1].1.into()),
                ],
            )
        };
        let days = logic::streak_days(streak, app::now_ms());
        let shown = STREAK_DAYS_SHOWN as f32;
        div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(flame_icon(streak.current, 36.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(ts_count("streak_in_a_row", streak.current as f64, &[])),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(stage_label),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(ts_count(
                                        "streak_record_hint",
                                        streak.record as f64,
                                        &[],
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .children(days.iter().enumerate().map(|(i, day)| {
                        // the day's weekday (UTC), narrow
                        let weekday =
                            ((day.date.div_euclid(86_400_000) + 3).rem_euclid(7)) as usize;
                        let bar = div().w_full().h(px(8.)).rounded(px(4.));
                        let bar = if day.is_lit {
                            bar.bg(linear_gradient(
                                90.,
                                linear_color_stop(hex(logic::ramp_color(i as f32 / shown)), 0.),
                                linear_color_stop(
                                    hex(logic::ramp_color((i + 1) as f32 / shown)),
                                    1.,
                                ),
                            ))
                        } else {
                            bar.bg(hex(LOCKED))
                        };
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(theme::TINY_SIZE))
                            .text_color(hex(if day.is_today {
                                theme::MUTED
                            } else {
                                theme::SUBTLE
                            }))
                            .when(day.is_today, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(bar)
                            .child(hydra_i18n::intl::weekday_narrow(&language, weekday))
                    })),
            )
            .into_any_element()
    }

    fn passives_box(&self, progress: &Progress) -> AnyElement {
        let rows = progress.passives.iter().map(|passive| {
            let rule = match passive.kind.as_str() {
                "session" => Some("passive_session_rule"),
                "review" => Some("passive_review_rule"),
                "friend" => Some("passive_friend_rule"),
                _ => None,
            };
            let today = ts_with(
                "passive_today",
                &[
                    ("today", passive.today.into()),
                    ("limit", passive.daily_limit.into()),
                ],
            );
            let line = match rule {
                Some(rule) => format!("{} · {today}", ts(rule)),
                None => today.to_string(),
            };
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .py(px(12.))
                .border_b_1()
                .border_color(theme::border())
                .text_size(px(theme::HINT_SIZE))
                .text_color(hex(theme::MUTED))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(ts(&format!("passive_{}", passive.kind)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .child(line)
                                .children(self.pending_badge(
                                    format!("passive-pending-{}", passive.kind),
                                    passive.pending,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .h(px(20.))
                        .px(px(8.))
                        .rounded(px(4.))
                        .bg(theme::with_alpha(hex(0xa463ff), 0.2))
                        .text_color(hex(0xcda9ff))
                        .text_size(px(theme::TINY_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .line_height(px(20.))
                        .child(format!("+{} XP", passive.xp)),
                )
        });
        div()
            .px(px(16.))
            .pb(px(16.))
            .child(div().flex().flex_col().children(rows))
            .child(
                div()
                    .mt(px(12.))
                    .text_size(px(theme::SMALL_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(ts("passives_hint")),
            )
            .into_any_element()
    }

    /// The Missions sidebar: Level, Streak, How to earn XP (open by default).
    pub(super) fn render_missions_rail(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let progress = gamification::progress()?;
        let level = Self::level_box(progress.level, progress.xp, progress.xp_to_next_level);
        let streak = Self::streak_box(&progress);
        let passives = self.passives_box(&progress);
        let sections = [
            (SECTIONS[0], ts("level_title"), level),
            (SECTIONS[1], ts("streak_title"), streak),
            (SECTIONS[2], ts("how_to_earn_xp"), passives),
        ]
        .into_iter()
        .map(|(index, title, body)| self.section(index, title, None, None, body, now, window, cx))
        .collect::<Vec<_>>();
        // the sections' natural heights, measured last frame
        for i in SECTIONS {
            if let Some(h) = self.section_cells[i].get()
                && self.section_heights.get(&i) != Some(&h)
            {
                self.section_heights.insert(i, h);
                cx.notify();
            }
        }
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .children(sections)
                .into_any_element(),
        )
    }
}
