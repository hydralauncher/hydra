//! The change-playtime and reset-playtime modals, opened from the game
//! options' danger zone: hours and minutes (digits only, 10,000 hours at
//! most), the breakdown of Hydra + Steam + Epic = total with the old value
//! struck through, the manual-playtime warning.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::library_actions;
use hydra_db::keys;
use serde_json::{Map, Value};

use super::GamePage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex};
use crate::{shell, ui_thread};

const MAX_TOTAL_HOURS: u64 = 10_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Update,
    Reset,
}

pub struct PlaytimeModal {
    pub anim: ModalAnim,
    kind: Kind,
    shop: String,
    object_id: String,
    title: String,
    /// playTimeInMilliseconds when the modal opened, and the other sources
    hydra: u64,
    steam: u64,
    epic: u64,
    /// The library group's Hydra playtime, and the part of it the other
    /// members hold.
    group_hydra: u64,
    other_hydra: u64,
    show_warning: bool,
    no_playtime: bool,
    hours: Entity<EditableTextState>,
    minutes: Entity<EditableTextState>,
    hours_text: String,
    minutes_text: String,
    busy: bool,
    _subs: Vec<gpui::Subscription>,
}

fn millis(game: &Map<String, Value>, key: &str) -> u64 {
    game.get(key)
        .and_then(Value::as_f64)
        .map_or(0, |v| v.max(0.0) as u64)
}

fn parse(value: &str) -> u64 {
    value.trim().parse::<u64>().unwrap_or(0)
}

/// The `playtime_short` string for `ms` (hours and minutes).
fn short(ms: u64) -> String {
    let total = ms / 60_000;
    tr_with(
        "game_details.playtime_short",
        &[
            ("hours", (total / 60).to_string().as_str().into()),
            ("minutes", (total % 60).to_string().as_str().into()),
        ],
    )
    .to_string()
}

/// An hours or minutes field's new value: digits only, leading zeros
/// dropped, values over the allowed maximum refused.
fn sanitize(value: &str, previous: &str, other: &str, hours: bool) -> String {
    let mut value: String = value.chars().filter(char::is_ascii_digit).collect();
    if value.len() > 1 && value.starts_with('0') {
        value = value.trim_start_matches('0').to_string();
        if value.is_empty() {
            value = "0".into();
        }
    }
    let number = parse(&value);
    let max = if hours {
        let minutes = parse(other);
        MAX_TOTAL_HOURS.min((MAX_TOTAL_HOURS as f64 - minutes as f64 / 60.0).floor() as u64)
    } else {
        let hours = parse(other);
        if hours >= MAX_TOTAL_HOURS {
            0
        } else {
            59.min((MAX_TOTAL_HOURS - hours) * 60)
        }
    };
    if number <= max {
        value
    } else {
        previous.to_string()
    }
}

impl PlaytimeModal {
    fn entered_seconds(&self) -> u64 {
        parse(&self.hours_text) * 3600 + parse(&self.minutes_text) * 60
    }

    /// The breakdown columns for a new Hydra playtime, and whether to show
    /// them (another source has playtime).
    fn columns(
        &self,
        next_hydra: u64,
    ) -> (Vec<(&'static str, SharedString, String, String)>, bool) {
        let column = |key: &'static str, label: SharedString, current: u64, next: u64| {
            let (next, current) = (short(next), short(current));
            let previous = if next == current {
                String::new()
            } else {
                current
            };
            (key, label, next, previous)
        };
        // the group's Hydra playtime: the other members' part stays
        let next_group = self.other_hydra + next_hydra;
        let list = vec![
            column(
                "hydra",
                tr("library.library_hydra"),
                self.group_hydra,
                next_group,
            ),
            column("steam", tr("library.library_steam"), self.steam, self.steam),
            column("epic", tr("library.library_epic"), self.epic, self.epic),
            column(
                "total",
                tr("game_details.playtime_breakdown_total"),
                self.group_hydra + self.steam + self.epic,
                next_group + self.steam + self.epic,
            ),
        ];
        (
            list,
            self.steam > 0 || self.epic > 0 || self.other_hydra > 0,
        )
    }
}

impl GamePage {
    pub(crate) fn open_playtime(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(o) = self.options_game() else { return };
        let (shop, object_id) = o;
        let Some(game) =
            app::db().get_in::<Map<String, Value>>(keys::GAMES, &keys::game(&shop, &object_id))
        else {
            return;
        };
        let hydra = millis(&game, "playTimeInMilliseconds");
        let manual = game
            .get("hasManuallyUpdatedPlaytime")
            .and_then(Value::as_bool)
            == Some(true);
        let (hours_text, minutes_text) = if hydra > 0 {
            let total = hydra / 60_000;
            ((total / 60).to_string(), (total % 60).to_string())
        } else {
            (String::new(), String::new())
        };
        let hours = text_state(cx);
        hours.update(cx, |t, cx| t.emplace(&hours_text, cx));
        let minutes = text_state(cx);
        minutes.update(cx, |t, cx| t.emplace(&minutes_text, cx));
        let field_sub =
            |hours_field: bool, cx: &mut Context<Self>, state: &Entity<EditableTextState>| {
                cx.subscribe(
                    state,
                    move |page: &mut GamePage, state, _: &TextChanged, cx| {
                        let Some(m) = page.playtime.as_mut() else {
                            return;
                        };
                        let value = state.read(cx).as_str().to_string();
                        let (previous, other) = if hours_field {
                            (m.hours_text.clone(), m.minutes_text.clone())
                        } else {
                            (m.minutes_text.clone(), m.hours_text.clone())
                        };
                        let clean = sanitize(&value, &previous, &other, hours_field);
                        if hours_field {
                            m.hours_text = clean.clone();
                        } else {
                            m.minutes_text = clean.clone();
                        }
                        if clean != value {
                            state.update(cx, |t, cx| t.emplace(&clean, cx));
                        }
                        cx.notify();
                    },
                )
            };
        let subs = vec![field_sub(true, cx, &hours), field_sub(false, cx, &minutes)];
        let title = game
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        // the library group (its playtimes summed over the members), else
        // the game itself
        let preview = app::find_library_game(&shop, &object_id)
            .map(|group| group.game.0.to_object())
            .unwrap_or_else(|| game.clone());
        let group_hydra = millis(&preview, "playTimeInMilliseconds");
        self.playtime = Some(PlaytimeModal {
            anim: ModalAnim::opening(),
            kind,
            shop,
            object_id,
            title,
            hydra,
            steam: millis(&preview, "steamPlayTimeInMilliseconds"),
            epic: millis(&preview, "epicPlayTimeInMilliseconds"),
            group_hydra,
            other_hydra: group_hydra.saturating_sub(hydra),
            show_warning: !manual,
            no_playtime: hydra == 0 && !manual,
            hours,
            minutes,
            hours_text,
            minutes_text,
            busy: false,
            _subs: subs,
        });
        cx.notify();
    }

    pub(crate) fn close_playtime(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(m) = self.playtime.as_mut().filter(|m| !m.anim.closing) else {
            return false;
        };
        m.anim.close();
        cx.notify();
        true
    }

    fn submit_playtime(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.playtime.as_mut().filter(|m| !m.busy) else {
            return;
        };
        m.busy = true;
        let (kind, shop, object_id, seconds) = (
            m.kind,
            m.shop.clone(),
            m.object_id.clone(),
            m.entered_seconds(),
        );
        let (db, api) = (app::db(), app::api());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "playtime",
            move || {
                let result = match kind {
                    Kind::Update => {
                        library_actions::change_playtime(&db, &api, &shop, &object_id, seconds)
                    }
                    Kind::Reset => library_actions::reset_playtime(&db, &api, &shop, &object_id),
                };
                if result.is_ok() {
                    // a running session's time before the change isn't
                    // added again
                    crate::services::games::reset_hydra_playtime_ticks(&format!(
                        "{shop}:{object_id}"
                    ));
                }
                result.map_err(|e| format!("{e:?}"))
            },
            move |result, cx| {
                let (success, failure) = match kind {
                    Kind::Update => (
                        "game_details.update_playtime_success",
                        "game_details.update_playtime_error",
                    ),
                    Kind::Reset => (
                        "game_details.reset_playtime_success",
                        "game_details.reset_playtime_error",
                    ),
                };
                let ok = result.is_ok();
                match result {
                    Ok(()) => toast::success(tr(success), cx),
                    Err(error) => {
                        log::error!("{failure}: {error}");
                        toast::error(tr(failure), cx);
                    }
                }
                let _ = weak.update(cx, |page, cx| {
                    if let Some(m) = page.playtime.as_mut() {
                        m.busy = false;
                    }
                    // a failed update keeps its modal open; reset closes either way
                    if ok || kind == Kind::Reset {
                        page.close_playtime(cx);
                    }
                    cx.notify();
                });
                shell::reload_library(cx);
            },
        );
        cx.notify();
    }

    pub(crate) fn render_playtime(
        &mut self,
        now: Instant,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.playtime.as_ref().is_some_and(|m| m.anim.done(now)) {
            self.playtime = None;
        }
        let m = self.playtime.as_ref()?;
        if m.anim.running(now) {
            self.needs_frame = true;
        }
        let next_hydra = match m.kind {
            Kind::Update => m.entered_seconds() * 1000,
            Kind::Reset => 0,
        };
        let (columns, show_breakdown) = m.columns(next_hydra);
        let breakdown = show_breakdown.then(|| {
            let mut labels = Vec::new();
            let mut values = Vec::new();
            for (i, (key, label, next, previous)) in columns.iter().enumerate() {
                if i > 0 {
                    let glyph = if *key == "total" {
                        "equal-14"
                    } else {
                        "plus-lucide-14"
                    };
                    labels.push(div().w(px(14.)).flex_none().into_any_element());
                    values.push(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path(icon(glyph))
                                    .size(px(14.))
                                    .text_color(hex(theme::SUBTLE)),
                            )
                            .into_any_element(),
                    );
                }
                let (glyph, size) = match *key {
                    "hydra" => ("hydra-source", 16.),
                    "steam" => ("bi-steam", 14.),
                    "epic" => ("epic-integration-logo", 14.),
                    _ => ("clock-14", 14.),
                };
                labels.push(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(17.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon(glyph))
                                .size(px(size))
                                .flex_none()
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(label.clone()),
                        )
                        .into_any_element(),
                );
                values.push(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::DARK_BACKGROUND))
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(4.))
                        .child(div().text_color(hex(theme::MUTED)).child(next.clone()))
                        .when(!previous.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .line_through()
                                    .child(previous.clone()),
                            )
                        })
                        .into_any_element(),
                );
            }
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().gap(px(8.)).children(labels))
                .child(div().flex().gap(px(8.)).children(values))
        });
        let cancel = button("playtime-cancel", ButtonTheme::Outline)
            .label(tr("game_details.cancel"))
            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                page.close_playtime(cx);
            }));
        let (title, description, body) = match m.kind {
            Kind::Update => {
                let seconds = m.entered_seconds();
                let valid = !m.hours_text.is_empty() || !m.minutes_text.is_empty();
                let unchanged = seconds / 60 == m.hydra / 60_000;
                let can_update = valid && !unchanged && !m.busy;
                let number =
                    |id: &'static str, label: SharedString, state: &Entity<EditableTextState>| {
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(div().text_color(hex(theme::BODY)).child(label))
                            // a plain dark field
                            .child(text_field(id, state, "0", FieldTheme::Dark))
                    };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .when(m.show_warning, |d| {
                        d.child(
                            div()
                                .p(px(12.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(theme::rgba8(255, 193, 7, 0.3))
                                .bg(theme::rgba8(255, 193, 7, 0.1))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    svg()
                                        .path(icon("alert"))
                                        .size(px(16.))
                                        .flex_none()
                                        .text_color(hex(theme::WARNING)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_color(hex(theme::WARNING))
                                        .child(tr("game_details.manual_playtime_warning")),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(number("playtime-hours", tr("game_details.hours"), &m.hours))
                            .child(number(
                                "playtime-minutes",
                                tr("game_details.minutes"),
                                &m.minutes,
                            )),
                    )
                    .children(breakdown)
                    .child(
                        div().flex().justify_end().gap(px(8.)).child(cancel).child(
                            crate::components::tooltip::attach(
                                div().id("playtime-update-tip").child(
                                    button("playtime-update", ButtonTheme::Danger)
                                        .disabled(!can_update)
                                        .label(tr("game_details.update_playtime"))
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            page.submit_playtime(cx)
                                        })),
                                ),
                                "playtime-update",
                                if unchanged {
                                    tr("game_details.update_playtime_unchanged_tooltip")
                                } else {
                                    SharedString::default()
                                },
                                crate::components::tooltip::Place::Top,
                            ),
                        ),
                    )
                    .into_any_element();
                (
                    tr("game_details.update_playtime_title"),
                    tr_with(
                        "game_details.update_playtime_description",
                        &[("game", m.title.as_str().into())],
                    ),
                    body,
                )
            }
            Kind::Reset => {
                let can_reset = !m.no_playtime && !m.busy;
                // the tooltip explains a missing playtime, not a running reset
                let no_playtime = m.no_playtime;
                let body = div()
                    .flex()
                    .flex_col()
                    .children(breakdown.map(|b| b.pb(px(16.))))
                    .child(
                        div().flex().justify_end().gap(px(8.)).child(cancel).child(
                            crate::components::tooltip::attach(
                                div().id("playtime-reset-tip").child(
                                    button("playtime-reset", ButtonTheme::Danger)
                                        .disabled(!can_reset)
                                        .label(tr("game_details.reset_playtime"))
                                        .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                            page.submit_playtime(cx)
                                        })),
                                ),
                                "playtime-reset",
                                if no_playtime {
                                    tr("game_details.reset_playtime_disabled_tooltip")
                                } else {
                                    SharedString::default()
                                },
                                crate::components::tooltip::Place::Top,
                            ),
                        ),
                    )
                    .into_any_element();
                (
                    tr("game_details.reset_playtime_title"),
                    tr_with(
                        "game_details.reset_playtime_description",
                        &[("game", m.title.as_str().into())],
                    ),
                    body,
                )
            }
        };
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "playtime-modal",
            ModalSpec {
                title,
                description: Some(description),
                large: false,
                no_padding: false,
                count: None,
            },
            &m.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.close_playtime(cx);
                });
            },
        ))
    }
}
