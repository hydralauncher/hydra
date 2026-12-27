//! The Integrations tab: the integration cards above the debrid services.
//! The RetroAchievements card is here; the Steam and Epic Games cards are
//! `integrations_steam.rs` and `integrations_epic.rs`.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FontWeight, Global, InteractiveElement,
    IntoElement, ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, TextRun, Window, canvas, div, img, prelude::FluentBuilder, px, svg,
};
use hydra_core::api::Options;
use hydra_core::integrations::{RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT, RaStatus};
use serde_json::{Map, Value, json};

use super::SettingsPage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::modal::{self, Confirm};
use crate::components::skeleton::skeleton;
use crate::components::toast;
use crate::services::prefs;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const RA_USER_PIC_URL: &str = "https://media.retroachievements.org/UserPic";

#[path = "integrations_steam.rs"]
mod steam;
pub use steam::{on_steam_openid_return, on_steam_sync_finished, on_steam_sync_progress};

#[path = "integrations_epic.rs"]
mod epic;
pub use epic::{on_epic_state, on_epic_sync, on_epic_sync_finished};

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

#[derive(Default)]
struct Ra {
    loading: bool,
    refreshing: bool,
    submitting: bool,
    status: RaStatus,
    last_checked: Option<i64>,
    avatar: Option<Arc<RenderImage>>,
    avatar_for: String,
}

/// The cards' state, shared by the settings page and the connection window.
pub struct Integrations {
    ra: Ra,
    steam: steam::Steam,
    epic: epic::Epic,
    started: Instant,
    /// the emulator note's width (its question icon follows the text)
    note_width: Rc<Cell<f32>>,
    /// HYDRA_DEV_RA_STATUS: a status shown without a request
    mock: Option<String>,
}

struct IntegrationsGlobal(Entity<Integrations>);

impl Global for IntegrationsGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Integrations {
        ra: Ra::default(),
        steam: steam::Steam::default(),
        epic: epic::Epic::default(),
        started: Instant::now(),
        note_width: Rc::new(Cell::new(0.0)),
        mock: std::env::var("HYDRA_DEV_RA_STATUS")
            .ok()
            .filter(|v| !v.is_empty()),
    });
    cx.set_global(IntegrationsGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Integrations>> {
    cx.try_global::<IntegrationsGlobal>().map(|g| g.0.clone())
}

fn update(cx: &mut App, f: impl FnOnce(&mut Integrations, &mut Context<Integrations>)) {
    if let Some(entity) = entity(cx) {
        entity.update(cx, |s, cx| {
            f(s, cx);
            cx.notify();
        });
    }
}

/// The Integrations tab opened (the cards mount): fetch every status.
pub fn refresh(cx: &mut App) {
    update(cx, |s, _| s.started = Instant::now());
    steam::refresh_on_mount(cx);
    epic::refresh(true, cx);
    ra_refresh(false, false, cx);
}

/// on-retroachievements-connected (the connection window finished)
pub fn on_retroachievements_connected(cx: &mut App) {
    ra_refresh(true, true, cx);
}

// ---- RetroAchievements --------------------------------------------------

fn has_ra_key(mock: Option<&str>) -> bool {
    match mock {
        Some("missing") => false,
        Some(_) => true,
        None => prefs::get()
            .get("retroAchievementsWebApiKey")
            .and_then(Value::as_str)
            .is_some_and(|k| !k.is_empty()),
    }
}

/// The dev mock's status: "active" | "invalid" | "missing" | "disconnected".
fn mock_status(mock: &str) -> RaStatus {
    match mock {
        "disconnected" => RaStatus::default(),
        other => RaStatus {
            connected: true,
            username: "HydraTester".into(),
            account_status: if other == "invalid" {
                "invalid_credentials".into()
            } else {
                "active".into()
            },
        },
    }
}

fn ra_get(cx: &mut App, done: impl FnOnce(Result<RaStatus, String>, &mut App) + Send + 'static) {
    if let Some(mock) = entity(cx).and_then(|e| e.read(cx).mock.clone()) {
        done(Ok(mock_status(&mock)), cx);
        return;
    }
    let api = app::api();
    ui_thread::spawn(
        "ra-status",
        move || {
            api.get(
                RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT,
                &[],
                Options::default(),
            )
            .map(|v| RaStatus::parse(&v))
            .map_err(|e| e.to_string())
        },
        done,
    );
}

/// Reads the RetroAchievements status again (`silent`, `toast_on_connect`).
fn ra_refresh(silent: bool, toast_on_connect: bool, cx: &mut App) {
    if !app::session(cx).read(cx).signed_in {
        update(cx, |s, _| {
            s.ra.status = RaStatus::default();
            s.ra.last_checked = None;
            s.ra.loading = false;
        });
        return;
    }
    if !silent {
        update(cx, |s, _| s.ra.loading = true);
    }
    ra_get(cx, move |result, cx| {
        match result {
            Ok(status) => {
                if toast_on_connect && status.connected {
                    toast::success(t("retroachievements_account_linked"), cx);
                }
                update(cx, |s, _| {
                    s.ra.status = status;
                    s.ra.last_checked = Some(app::now_ms());
                });
                load_ra_avatar(cx);
            }
            Err(error) => {
                log::error!("RetroAchievements status: {error}");
                if !silent {
                    update(cx, |s, _| s.ra.status = RaStatus::default());
                }
            }
        }
        update(cx, |s, _| s.ra.loading = false);
    });
}

/// `RA_USER_PIC_URL/<username>.png`, the person icon on error
fn load_ra_avatar(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    // the dev mock's made-up user has no picture to fetch
    if entity.read(cx).mock.is_some() {
        return;
    }
    let username = entity.update(cx, |s, _| {
        let name = if s.ra.status.connected {
            s.ra.status.username.clone()
        } else {
            String::new()
        };
        if s.ra.avatar_for == name {
            return None;
        }
        s.ra.avatar_for = name.clone();
        s.ra.avatar = None;
        Some(name)
    });
    let Some(username) = username.filter(|u| !u.is_empty()) else {
        return;
    };
    let encoded: String = reqwest::Url::parse("http://q/")
        .ok()
        .and_then(|mut u| {
            u.path_segments_mut().ok()?.push(&username);
            Some(u.path().trim_start_matches('/').to_string())
        })
        .unwrap_or_else(|| username.clone());
    let url = format!("{RA_USER_PIC_URL}/{encoded}.png");
    crate::images::load_max_width(
        url,
        (38.0 * app::scale()).ceil() as u32,
        move |image, cx| {
            update(cx, |s, _| {
                if s.ra.avatar_for == username {
                    s.ra.avatar = Some(image);
                }
            });
        },
    );
}

fn ra_action(action: &str, cx: &mut App) {
    match action {
        "sign-in" => {
            crate::services::auth_window::open(crate::services::auth_window::Page::SignIn, cx)
        }
        "connect" => crate::retroachievements_window::open(cx),
        "sync" => ra_sync(cx),
        "disconnect" => ra_open_disconnect(cx),
        _ => {}
    }
}

/// settings-retroachievements__modal: the note, "Delete the achievements"
/// (checked), Cancel and Disconnect.
fn ra_open_disconnect(cx: &mut App) {
    modal::confirm_checked(
        Confirm {
            title: t("retroachievements_disconnect_title"),
            description: SharedString::default(),
            confirm_label: t("integration_disconnect"),
            cancel_label: t("cancel"),
            danger: true,
            delete_layout: true,
            note: Some(t("retroachievements_disconnect_description")),
            link: None,
            checkbox: Some(t("retroachievements_delete_on_disconnect")),
            checkbox_hint: None,
            require_checkbox: false,
            keep_open: false,
            pinned: false,
            on_cancel: None,
            on_confirm: Box::new(|delete, _, cx| {
                if delete {
                    // the second modal once this one is gone (deferred out of
                    // the dialogs' own update both times)
                    cx.defer(|cx| modal::on_closed(|_, cx| cx.defer(ra_confirm_delete), cx));
                } else {
                    ra_disconnect(false, cx);
                }
            }),
            other: None,
        },
        true,
        cx,
    );
}

/// The second modal: "Delete RetroAchievements achievements?"
fn ra_confirm_delete(cx: &mut App) {
    modal::confirm(
        Confirm::new(
            t("retroachievements_delete_confirm_title"),
            t("retroachievements_delete_confirm_description"),
            t("retroachievements_delete_confirm_button"),
            t("cancel"),
            true,
            |_, cx| ra_disconnect(true, cx),
        ),
        cx,
    );
}

/// Sync: re-read the status, toast, keep the username preference.
fn ra_sync(cx: &mut App) {
    update(cx, |s, _| s.ra.refreshing = true);
    ra_get(cx, |result, cx| {
        match result {
            Ok(status) => {
                prefs::update(
                    Map::from_iter([(
                        "retroAchievementsUsername".to_string(),
                        if status.connected {
                            json!(status.username)
                        } else {
                            Value::Null
                        },
                    )]),
                    cx,
                );
                update(cx, |s, _| {
                    s.ra.status = status;
                    s.ra.last_checked = Some(app::now_ms());
                });
                load_ra_avatar(cx);
                toast::success(t("retroachievements_status_updated"), cx);
            }
            Err(error) => {
                log::error!("RetroAchievements status: {error}");
                toast::error(t("retroachievements_connect_error"), cx);
            }
        }
        update(cx, |s, _| s.ra.refreshing = false);
    });
}

/// Disconnect, deleting the achievements when asked.
fn ra_disconnect(delete_achievements: bool, cx: &mut App) {
    if entity(cx).is_some_and(|e| e.read(cx).mock.is_some()) {
        log::info!("RetroAchievements disconnect (mock, delete {delete_achievements}): not sent");
        return;
    }
    update(cx, |s, _| s.ra.submitting = true);
    let api = app::api();
    ui_thread::spawn(
        "ra-disconnect",
        move || {
            // the local achievements reset before the request (with the
            // pending souvenirs) and after it
            if delete_achievements {
                hydra_emulators::ra_sync::reset_local_achievements(true);
            }
            api.delete(
                &format!(
                    "{RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT}?deleteAchievements={delete_achievements}"
                ),
                Options::default(),
            )
            .map(|_| {
                if delete_achievements {
                    hydra_emulators::ra_sync::reset_local_achievements(false);
                }
            })
            .map_err(|e| e.to_string())
        },
        |result, cx| {
            match result {
                Ok(()) => {
                    update(cx, |s, _| {
                        s.ra.status = RaStatus::default();
                        s.ra.last_checked = None;
                    });
                    load_ra_avatar(cx);
                    toast::success(t("retroachievements_account_unlinked"), cx);
                    prefs::update(
                        Map::from_iter([
                            ("retroAchievementsWebApiKey".to_string(), Value::Null),
                            ("retroAchievementsUsername".to_string(), Value::Null),
                        ]),
                        cx,
                    );
                }
                Err(error) => {
                    log::error!("RetroAchievements disconnect: {error}");
                    toast::error(t("retroachievements_connect_error"), cx);
                }
            }
            update(cx, |s, _| s.ra.submitting = false);
        },
    );
}

// ---- the card -----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Neutral,
    Success,
    Warning,
}

struct Action {
    id: &'static str,
    label: SharedString,
    theme: ButtonTheme,
    /// "" | "link" | "sync"
    icon: &'static str,
    enabled: bool,
}

fn action(
    id: &'static str,
    label: SharedString,
    theme: ButtonTheme,
    icon: &'static str,
    enabled: bool,
) -> Action {
    Action {
        id,
        label,
        theme,
        icon,
        enabled,
    }
}

struct Profile {
    avatar: Option<Arc<RenderImage>>,
    username: SharedString,
    /// The last sync's line
    meta: SharedString,
}

/// What an integration card shows.
struct Card {
    id: &'static str,
    title: SharedString,
    status: SharedString,
    tone: Tone,
    loading: bool,
    actions: Vec<Action>,
    description: Option<SharedString>,
    profile: Option<Profile>,
    messages: Vec<SharedString>,
    /// settings-retroachievements__reconnect-hint: text, enabled
    hint: Option<(SharedString, bool)>,
    /// the guide link note: text, article
    note: Option<(SharedString, &'static str)>,
    /// a bare <p> (14px): "Sign in to Hydra to connect your Steam account"
    plain: Option<SharedString>,
    /// __progress: the label, the count, the bar (None: indeterminate)
    progress: Option<ProgressView>,
}

/// settings-integration-card__progress
struct ProgressView {
    label: SharedString,
    count: Option<SharedString>,
    /// 0..100; None: the indeterminate bar
    percent: Option<f32>,
}

fn last_synced(at: Option<i64>) -> SharedString {
    match at {
        Some(ms) => tr_with(
            "settings.integration_last_synced",
            &[(
                "date",
                hydra_i18n::date::format_date_time(app::i18n().language(), ms)
                    .as_str()
                    .into(),
            )],
        ),
        None => t("integration_never_synced"),
    }
}

fn ra_card(s: &Integrations, signed_in: bool) -> Card {
    let ra = &s.ra;
    let has_key = has_ra_key(s.mock.as_deref());
    let invalid = ra.status.invalid();
    let missing_key = ra.status.connected && !invalid && !has_key;
    let (status, tone) = if invalid {
        (
            t("retroachievements_status_invalid_credentials"),
            Tone::Warning,
        )
    } else if missing_key {
        (t("retroachievements_status_missing_key"), Tone::Warning)
    } else if ra.status.connected {
        (t("retroachievements_status_active"), Tone::Success)
    } else {
        (t("integration_status_not_connected"), Tone::Neutral)
    };
    let mut actions = Vec::new();
    if !signed_in {
        actions.push(action(
            "sign-in",
            t("steam_sign_in"),
            ButtonTheme::Primary,
            "",
            true,
        ));
    } else if !ra.status.connected {
        actions.push(action(
            "connect",
            t("integration_connect"),
            ButtonTheme::Primary,
            "link",
            !ra.submitting,
        ));
    } else {
        if invalid || missing_key {
            actions.push(action(
                "connect",
                t("integration_reconnect"),
                ButtonTheme::Primary,
                "link",
                !ra.submitting,
            ));
        } else {
            actions.push(action(
                "sync",
                t("integration_sync"),
                ButtonTheme::Outline,
                "sync",
                !ra.refreshing && !ra.submitting,
            ));
        }
        actions.push(action(
            "disconnect",
            t("integration_disconnect"),
            ButtonTheme::Danger,
            "",
            !ra.submitting && !ra.refreshing,
        ));
    }
    let connected = ra.status.connected;
    Card {
        id: "retroachievements",
        title: t("retroachievements"),
        status,
        tone,
        loading: ra.loading,
        actions,
        description: (!connected).then(|| t("retroachievements_description")),
        profile: connected.then(|| Profile {
            avatar: ra.avatar.clone(),
            username: ra.status.username.clone().into(),
            meta: last_synced(ra.last_checked),
        }),
        messages: if connected && invalid {
            vec![t("retroachievements_invalid_credentials_description")]
        } else {
            Vec::new()
        },
        hint: (connected && missing_key).then(|| {
            (
                t("retroachievements_missing_key_description"),
                !ra.submitting,
            )
        }),
        note: Some((
            t("retroachievements_emulator_note"),
            "retroachievements-emulators",
        )),
        plain: None,
        progress: None,
    }
}

fn card_action(card: &'static str, action: &str, cx: &mut App) {
    match card {
        "retroachievements" => ra_action(action, cx),
        "steam" => steam::on_action(action, cx),
        "epic" => epic::on_action(action, cx),
        _ => {}
    }
}

fn card_hint(card: &'static str, cx: &mut App) {
    let submitting = entity(cx).is_some_and(|e| e.read(cx).ra.submitting);
    if card == "retroachievements" && !submitting {
        crate::retroachievements_window::open(cx);
    }
}

/// settings-integration-card__progress: the label and the count (12px,
/// the count in a monospace face),
/// then the 4px track; the determinate bar eases its width (0.2s, done by
/// the caller), the
/// indeterminate one slides across (35% wide, -110% to 300%, 1.2s
/// ease-in-out, repeating).
fn progress_view(p: ProgressView, started: Instant) -> AnyElement {
    let bar = match p.percent {
        Some(percent) => div()
            .absolute()
            .left_0()
            .top_0()
            .h_full()
            .w(gpui::relative(percent.clamp(0.0, 100.0) / 100.0))
            .rounded_full()
            .bg(hex(theme::MUTED))
            .into_any_element(),
        None => {
            let t = (started.elapsed().as_secs_f32() / 1.2).fract();
            let eased = theme::cubic_bezier(0.42, 0.0, 0.58, 1.0, t);
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(gpui::relative(0.35))
                .left(gpui::relative(0.35 * (-1.1 + 4.1 * eased)))
                .rounded_full()
                .bg(hex(theme::MUTED))
                .into_any_element()
        }
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .child(div().flex_1().min_w_0().child(p.label))
                .children(p.count.map(|count| {
                    div()
                        .flex_none()
                        .font_family(theme::monospace())
                        .child(count)
                })),
        )
        .child(
            div()
                .relative()
                .h(px(4.))
                .rounded_full()
                .bg(white(0.08))
                .overflow_hidden()
                .child(bar),
        )
        .into_any_element()
}

/// A paragraph at 12px, line-height 1.5 (`__description`, `__message`).
fn para(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(18.))
        .text_color(hex(theme::BODY))
        .child(text)
}

/// The guide link inside the emulator note: the text (underlined on hover) and
/// the 12px question icon inline after its last line.
fn guide_note(
    text: SharedString,
    article: &'static str,
    width: &Rc<Cell<f32>>,
    window: &mut Window,
) -> AnyElement {
    let w = width.get();
    // the end of the last line, from the text wrapped at the last width
    let end = (w > 0.0)
        .then(|| {
            let run = TextRun {
                len: text.len(),
                font: gpui::font(theme::FONT),
                color: theme::hsla(hex(theme::BODY)),
                background_color: None,
                underline: None,
                strikethrough: None,
                letter_spacing: None,
            };
            window
                .text_system()
                .shape_text(
                    text.clone(),
                    px(theme::SMALL_SIZE),
                    &[run],
                    Some(px(w)),
                    None,
                )
                .ok()
                .and_then(|shaped| {
                    let lines = shaped.line_count().max(1);
                    shaped
                        .visual_position_for_byte_index(text.len(), px(18.))
                        .map(|p| (f32::from(p.x), lines))
                })
        })
        .flatten();
    // " " (3.1px at 12px) + the icon, on the last line when it fits
    let (icon_x, icon_line, wraps) = match end {
        Some((x, lines)) => {
            let wraps = x + 3.1 + 12.0 > w;
            (
                if wraps { 0.0 } else { x + 3.1 },
                lines - 1 + usize::from(wraps),
                wraps,
            )
        }
        None => (0.0, 0, false),
    };
    let measured = width.clone();
    div()
        .id(SharedString::from(format!("guide-note-{article}")))
        .group("guide-note")
        .relative()
        .w_full()
        .cursor_pointer()
        .when(wraps, |d| d.pb(px(18.)))
        .on_click(move |_, _, _| crate::services::help::open_article(article))
        .child(
            para(text)
                .id("guide-note-text")
                .w_full()
                .group_hover("guide-note", |s| s.underline()),
        )
        .when(end.is_some(), |d| {
            d.child(
                svg()
                    .path(icon("question-12"))
                    .absolute()
                    .left(px(icon_x))
                    .top(px(icon_line as f32 * 18.0 + 3.8))
                    .size(px(12.))
                    .text_color(hex(theme::BODY)),
            )
        })
        .child(
            canvas(
                move |bounds, window, _| {
                    let width = f32::from(bounds.size.width);
                    if (measured.get() - width).abs() > 0.5 {
                        measured.set(width);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

fn status_row(card: &Card) -> AnyElement {
    let tint = match card.tone {
        Tone::Warning => hex(theme::WARNING),
        Tone::Success => hex(theme::MUTED),
        Tone::Neutral => hex(theme::BODY),
    };
    let mark = match card.tone {
        Tone::Success => svg()
            .path(icon("check-circle-fill-14"))
            .size(px(14.))
            .text_color(tint)
            .into_any_element(),
        Tone::Warning => svg()
            .path(icon("alert-14"))
            .size(px(14.))
            .text_color(tint)
            .into_any_element(),
        // __status-dot: a 12px ring in currentColor
        Tone::Neutral => div()
            .size(px(12.))
            .rounded_full()
            .border_1()
            .border_color(tint)
            .into_any_element(),
    };
    div()
        .h(px(17.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(tint)
        .child(mark)
        .child(card.status.clone())
        .into_any_element()
}

fn card_view(
    card: Card,
    narrow: bool,
    started: Instant,
    note_width: &Rc<Cell<f32>>,
    window: &mut Window,
) -> AnyElement {
    let light = hex(0x444444);
    let logo = if card.id == "retroachievements" {
        img(SharedString::from("icons/retroachievements.png"))
            .size(px(18.))
            .flex_none()
            .into_any_element()
    } else {
        svg()
            .path(icon(if card.id == "steam" {
                "steam-integration-logo"
            } else {
                "epic-integration-logo"
            }))
            .size(px(18.))
            .flex_none()
            .text_color(hex(theme::BODY))
            .into_any_element()
    };
    // __heading: logo, title, status (flex-wrap: the status drops under)
    let heading = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(
            div().flex().items_center().gap(px(8.)).child(logo).child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .child(card.title.clone()),
            ),
        )
        .child(if card.loading {
            skeleton(Some(96.), 14., 4., started, light).into_any_element()
        } else {
            status_row(&card)
        });
    let has_actions = card.loading || !card.actions.is_empty();
    let id = card.id;
    let actions = if card.loading {
        skeleton(Some(104.), 40., 8., started, light).into_any_element()
    } else {
        div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .children(card.actions.into_iter().map(|a| {
                let action_id = a.id;
                let mut b =
                    button(format!("integration-{id}-{action_id}"), a.theme).disabled(!a.enabled);
                b = match a.icon {
                    "link" => b.glyph("link-external-14", 14.),
                    "sync" => b.glyph("sync-14", 14.),
                    _ => b,
                };
                b.label(a.label)
                    .on_click(move |_, _, cx| card_action(id, action_id, cx))
            }))
            .into_any_element()
    };
    // __header: space-between, gap 16, min-height 40 (stacked when narrow)
    let header = div()
        .min_h(px(40.))
        .flex()
        .gap(px(16.))
        .map(|d| {
            if narrow && has_actions {
                d.flex_col().items_start()
            } else {
                d.items_center().justify_between()
            }
        })
        .child(heading)
        .when(has_actions, |d| d.child(actions));
    // __content: min-height 40, gap 12
    let content = if card.loading {
        div()
            .flex()
            .gap(px(12.))
            .child(skeleton(Some(40.), 40., 6., started, light))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(4.))
                    .child(skeleton(Some(156.), 14., 4., started, light))
                    .child(skeleton(Some(112.), 12., 4., started, light)),
            )
            .into_any_element()
    } else {
        let profile = card.profile.map(|p| {
            let picture = match p.avatar {
                // the box's 6px corner inside its 1px border
                Some(image) => img(image)
                    .size(px(38.))
                    .rounded(px(5.))
                    .object_fit(gpui::ObjectFit::Cover)
                    .into_any_element(),
                None => svg()
                    .path(icon("person"))
                    .size(px(28.))
                    .text_color(hex(theme::BODY))
                    .into_any_element(),
            };
            div()
                .flex()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(40.))
                        .flex_none()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(white(0.04))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(picture),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .gap(px(4.))
                        .child(
                            div()
                                .h(px(19.))
                                .flex()
                                .items_center()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(theme::MUTED))
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(p.username),
                        )
                        .when(!p.meta.is_empty(), |d| {
                            d.child(
                                div()
                                    .h(px(17.))
                                    .flex()
                                    .items_center()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .child(p.meta),
                            )
                        }),
                )
        });
        let hint = card.hint.map(|(text, enabled)| {
            div()
                .id(SharedString::from(format!("integration-{id}-hint")))
                .text_color(hex(theme::BODY))
                .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
                .when(enabled, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |_, _, cx| card_hint(id, cx))
                })
                .child(text)
        });
        let note = card
            .note
            .map(|(text, article)| guide_note(text, article, note_width, window));
        div()
            .min_h(px(40.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(card.plain.map(|text| {
                // a bare <p> (line-height 20px)
                div()
                    .line_height(px(20.))
                    .text_color(hex(theme::BODY))
                    .child(text)
            }))
            .children(card.description.map(para))
            .children(profile)
            .children(card.progress.map(|p| progress_view(p, started)))
            .children(card.messages.into_iter().map(para))
            .children(hint)
            .children(note)
            .into_any_element()
    };
    div()
        .p(px(17.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(gpui::rgba(0x0000001f))
        .child(header)
        .child(content)
        .into_any_element()
}

impl SettingsPage {
    /// The cards, the divider, then the debrid services.
    pub(super) fn integrations_panel(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let signed_in = app::session(cx).read(cx).signed_in;
        let (cards, started, note_width, loading) = match entity(cx) {
            Some(e) => {
                let s = e.read(cx);
                (
                    vec![
                        steam::card(s, signed_in),
                        epic::card(s, signed_in),
                        ra_card(s, signed_in),
                    ],
                    s.started,
                    s.note_width.clone(),
                    s.ra.loading || steam::animating(s, signed_in) || epic::animating(s),
                )
            }
            None => (Vec::new(), now, Rc::default(), false),
        };
        if loading {
            // the skeletons shimmer, the indeterminate bar moves
            window.request_animation_frame();
        }
        // page-max-width(760px): the app container, not the card
        let narrow = crate::shell::container_width() <= 760.0;
        // settings-context-panel__group
        let column = div()
            .pt(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .map(super::group_box)
            .children(
                cards
                    .into_iter()
                    .map(|card| card_view(card, narrow, started, &note_width, window)),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(column)
            // settings-context-panel__divider
            .when_some(self.debrid_panel(now, cx), |d, panel| {
                d.child(div().h(px(1.)).flex_none().bg(theme::border()))
                    .child(panel)
            })
            .into_any_element()
    }
}

/// The main window regained focus while the tab is open.
pub fn on_window_focus(cx: &mut App) {
    steam::on_window_focus(cx);
}
