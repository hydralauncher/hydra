//! The Epic Games card (status, the account, connect through the Epic
//! sign-in window, sync with its progress, cancel, check the connection,
//! disconnect). The integration itself is services/epic.rs.

use gpui::{App, SharedString};
use hydra_core::integrations::{self as logic, EpicState};
use hydra_epic::sync::{Finished, Phase, SyncState};
use serde_json::Value;

use super::{Card, ProgressView, Tone, action, entity, last_synced, t, update};
use crate::app;
use crate::components::button::ButtonTheme;
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::services::epic::{self as service, PublicState};
use crate::ui_thread;

#[derive(Default)]
pub(super) struct Epic {
    loading: bool,
    submitting: bool,
    disconnecting: bool,
    state: Option<EpicState>,
    request_error: Option<String>,
    /// The sync's state and progress
    sync: SyncState,
    /// The connection's latest sync run is pending (`latestSyncRun.status`)
    latest_run_pending: bool,
}

fn iso_ms(text: Option<&str>) -> Option<i64> {
    text.and_then(hydra_core::library::parse_iso_millis)
}

/// The integration's state as the card sees it.
fn view(state: &PublicState) -> EpicState {
    let connection = state.connected();
    EpicState {
        hydra_logged_in: state.hydra_logged_in,
        available: state.reason.is_none(),
        availability_reason: state.reason.clone(),
        connected: connection.is_some(),
        connection_id: connection
            .map(|c| c.connection_id.clone())
            .unwrap_or_default(),
        display_name: connection
            .map(|c| c.display_name.clone())
            .unwrap_or_default(),
        last_synced_at: connection.and_then(|c| c.last_synced_at.clone()),
        confirmed: state.confirmed,
        session_state: state.session_state.as_str().into(),
        operation: state.operation_status().unwrap_or_default().into(),
        error: state.error.clone(),
        sign_in_dry_run: state.sign_in_dry_run,
        legendary_dir: (state.reason.as_deref() == Some("legendary-missing"))
            .then(hydra_epic::legendary::expected_dir)
            .filter(|_| std::env::var_os("APPIMAGE").is_none())
            .flatten()
            .map(|path| path.display().to_string()),
    }
}

/// An Epic error code that reports a failure, not a state the user acts on
/// (cancelled, busy, signed out, another account, a rate limit, offline).
fn is_failure(code: &str) -> bool {
    !matches!(
        code,
        "operation-cancelled"
            | "invalid-operation"
            | "operation-in-progress"
            | "sync-active"
            | "hydra-auth-required"
            | "unsupported-platform"
            | "unsupported-architecture"
            | "epic-dry-run"
            | "account-in-use"
            | "different-account"
            | "stale-connection"
            | "session-expired"
            | "rate-limit"
            | "network"
    )
}

fn for_user(state: &PublicState) -> bool {
    let user = service::auth_context().map(|c| c.user_id);
    state.hydra_user_id == user || (!state.hydra_logged_in && state.hydra_user_id.is_none())
}

/// The connection changed (the service calls it on the UI thread, without
/// the App).
pub fn on_epic_state(previous: Option<&PublicState>, next: &PublicState) {
    let (previous, next) = (previous.cloned(), next.clone());
    ui_thread::invoke(move |cx| apply_state(previous.as_ref(), &next, cx));
}

/// The toasts and the card.
fn apply_state(previous: Option<&PublicState>, next: &PublicState, cx: &mut App) {
    if !for_user(next) {
        return;
    }
    if let Some(previous) = previous {
        if previous.hydra_user_id == next.hydra_user_id
            && previous.operation_status() == Some("connecting")
            && next.operation.is_none()
            && next.confirmed
            && next.connected().is_some()
            && next.session_state == hydra_epic::store::SessionState::Ready
            && next.error.is_none()
        {
            toast::success(t("epic_account_linked"), cx);
        }
        // a sign-in failure
        if let Some(error) = next.error.as_deref()
            && previous
                .operation_status()
                .is_some_and(|s| s != "disconnecting")
            && previous.hydra_user_id == next.hydra_user_id
            && next.hydra_logged_in
            && next.operation.is_none()
            && error != "operation-cancelled"
        {
            if is_failure(error) {
                log::error!("Epic connection failed: {error}");
            }
            toast::error(t(logic::epic_error_key(error)), cx);
        }
    }
    let state = view(next);
    let pending = next
        .connected()
        .and_then(|c| c.latest_sync_run.as_ref())
        .is_some_and(|r| r.status == "PENDING");
    update(cx, |s, _| {
        s.epic.state = Some(state);
        s.epic.latest_run_pending = pending;
        s.epic.request_error = None;
        s.epic.loading = false;
    });
}

/// The sync's progress.
pub fn on_epic_sync(state: &SyncState) {
    let state = state.clone();
    ui_thread::invoke(move |cx| {
        update(cx, |s, _| {
            let stale = s.epic.state.as_ref().is_some_and(|v| {
                v.connected
                    && state
                        .connection_id
                        .as_ref()
                        .is_some_and(|id| *id != v.connection_id)
            });
            if !stale {
                s.epic.sync = state;
            }
        });
    });
}

/// The sync finished: toasts for a manual sync, then a status refresh.
pub fn on_epic_sync_finished(finished: &Finished) {
    let finished = finished.clone();
    ui_thread::invoke(move |cx| {
        let same = entity(cx).is_some_and(|e| {
            e.read(cx)
                .epic
                .state
                .as_ref()
                .is_some_and(|v| v.connected && v.connection_id == finished.connection_id)
        });
        if !same {
            return;
        }
        if finished.origin == "manual" {
            if finished.ok {
                let summary = finished.achievement_summary.as_ref();
                let partial = summary
                    .and_then(|s| s.get("status"))
                    .and_then(Value::as_str)
                    == Some("partial");
                let pending = summary
                    .and_then(|s| s.get("gamesPending"))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                toast::success(
                    app::tr_with(
                        if partial {
                            "settings.epic_sync_partial"
                        } else {
                            "settings.epic_sync_success"
                        },
                        &[("count", pending.into())],
                    ),
                    cx,
                );
            } else if finished.error.as_deref() != Some("operation-cancelled") {
                let error = finished.error.as_deref().unwrap_or("network");
                if is_failure(error) {
                    log::error!("Epic sync failed: {error}");
                }
                toast::error(
                    t(if finished.requires_merge {
                        "epic_sync_merge_pending"
                    } else {
                        logic::epic_error_key(finished.error.as_deref().unwrap_or("network"))
                    }),
                    cx,
                );
            }
        }
        refresh(false, cx);
    });
}

/// Reads the Epic connection again.
pub(super) fn refresh(show_loading: bool, cx: &mut App) {
    if let Some(sync) = dev_sync() {
        update(cx, |s, _| s.epic.sync = sync);
    }
    let signed_in = app::session(cx).read(cx).signed_in;
    if show_loading {
        update(cx, |s, _| s.epic.loading = signed_in);
    }
    if !signed_in {
        update(cx, |s, _| {
            s.epic.loading = false;
            s.epic.state = None;
        });
        return;
    }
    if !service::ready() {
        // the service starts after the window (main.rs)
        update(cx, |s, _| s.epic.loading = false);
        return;
    }
    service::get_connection(Some(Box::new(|state| {
        ui_thread::invoke(move |cx| {
            update(cx, |s, _| {
                if for_user(&state) {
                    s.epic.state = Some(view(&state));
                }
                s.epic.loading = false;
                if state.error.as_deref() == Some("network") {
                    s.epic.request_error = Some("network".into());
                }
            });
        });
    })));
}

type Done = Box<dyn FnOnce(Result<(), String>)>;

/// An operation: the submit lock, the result toasts and a refresh.
fn run(start: impl FnOnce(Done), disconnected: bool, cx: &mut App) {
    if entity(cx).is_none_or(|e| e.read(cx).epic.submitting) {
        return;
    }
    update(cx, |s, _| {
        s.epic.submitting = true;
        s.epic.disconnecting = disconnected;
        s.epic.request_error = None;
    });
    start(Box::new(move |result| {
        ui_thread::invoke(move |cx| {
            update(cx, |s, _| {
                s.epic.submitting = false;
                s.epic.disconnecting = false;
            });
            match result {
                Err(error) => {
                    if error != "operation-cancelled" {
                        if is_failure(&error) {
                            log::error!("Epic operation failed: {error}");
                        }
                        let key = logic::epic_error_key(&error);
                        update(cx, |s, _| s.epic.request_error = Some(error));
                        toast::error(t(key), cx);
                    }
                }
                Ok(()) if disconnected => toast::success(t("epic_account_unlinked"), cx),
                Ok(()) => {}
            }
            refresh(false, cx);
        });
    }));
}

fn connection_id(cx: &App) -> Option<String> {
    entity(cx).and_then(|e| {
        e.read(cx)
            .epic
            .state
            .as_ref()
            .filter(|v| v.connected)
            .map(|v| v.connection_id.clone())
    })
}

pub(super) fn on_action(action: &str, cx: &mut App) {
    match action {
        "sign-in" => {
            crate::services::auth_window::open(crate::services::auth_window::Page::SignIn, cx)
        }
        // the Epic sign-in
        "connect" => run(service::start_auth, false, cx),
        "sync" => {
            if let Some(connection) = connection_id(cx) {
                // a sync that can't start is a network error
                service::start_sync(&connection, |_| {
                    ui_thread::invoke(|cx| {
                        update(cx, |s, _| s.epic.request_error = Some("network".into()))
                    });
                });
            }
        }
        // cancels the sign-in, else the sync
        "cancel" => {
            if let Some(id) = service::operation_id() {
                service::cancel_auth(&id, |result| {
                    ui_thread::invoke(move |cx| {
                        update(cx, |s, _| {
                            if let Err(error) = result
                                && error != "operation-cancelled"
                            {
                                s.epic.request_error = Some(error);
                            }
                            s.epic.submitting = false;
                        });
                        refresh(false, cx);
                    });
                });
            } else if let Some(connection) = connection_id(cx) {
                // the sync's cancel, as an operation
                run(
                    move |done| service::cancel_sync(&connection, done),
                    false,
                    cx,
                );
            }
        }
        "check" => refresh(true, cx),
        "disconnect" => confirm_disconnect(cx),
        _ => {}
    }
}

fn confirm_disconnect(cx: &mut App) {
    let Some(connection_id) = connection_id(cx) else {
        return;
    };
    modal::confirm(
        Confirm::new(
            t("epic_disconnect_title"),
            t("epic_disconnect_description"),
            t("integration_disconnect"),
            t("cancel"),
            true,
            move |_, cx| {
                run(
                    move |done| service::disconnect(connection_id, done),
                    true,
                    cx,
                )
            },
        ),
        cx,
    );
}

/// The indeterminate bar or the skeletons need frames.
pub(super) fn animating(s: &super::Integrations) -> bool {
    let epic = &s.epic;
    epic.loading
        || epic.disconnecting
        || epic.state.as_ref().is_some_and(|v| {
            v.operation == "disconnecting" || (v.connected && !epic.sync.is_idle())
        })
}

/// The card's actions and body.
pub(super) fn card(s: &super::Integrations, signed_in: bool) -> Card {
    let epic = &s.epic;
    let visible = epic.state.as_ref();
    let hydra_logged_in = signed_in && visible.is_none_or(|v| v.hydra_logged_in);
    let presentation = logic::epic_presentation(visible, hydra_logged_in);
    let connected = visible.is_some_and(|v| v.connected);
    let operation = visible.map(|v| v.operation.as_str()).unwrap_or_default();
    let disconnecting = epic.disconnecting || operation == "disconnecting";
    let sync = &epic.sync;
    let requires_reconnect = presentation.requires_reconnect || sync.requires_reconnect;
    let syncing = connected
        && (!sync.is_idle()
            || (sync.error.as_deref() == Some("sync-active") && epic.latest_run_pending));
    let (status_key, tone) = if disconnecting {
        ("epic_status_disconnecting", "neutral")
    } else if sync.requires_reconnect {
        ("epic_status_reconnect_required", "warning")
    } else {
        (presentation.status_key, presentation.tone)
    };
    let tone = match tone {
        "success" => Tone::Success,
        "warning" => Tone::Warning,
        _ => Tone::Neutral,
    };
    let mut actions = Vec::new();
    if !hydra_logged_in {
        actions.push(action(
            "sign-in",
            t("steam_sign_in"),
            ButtonTheme::Primary,
            "",
            true,
        ));
    } else if disconnecting {
    } else if !operation.is_empty() {
        actions.push(action(
            "cancel",
            t("cancel"),
            ButtonTheme::Outline,
            "",
            true,
        ));
    } else {
        if syncing {
            actions.push(action(
                "cancel",
                t("cancel"),
                ButtonTheme::Outline,
                "",
                sync.status != "cancelling" && !epic.submitting,
            ));
        } else if !connected || requires_reconnect {
            actions.push(action(
                "connect",
                t(if connected {
                    "integration_reconnect"
                } else {
                    "integration_connect"
                }),
                ButtonTheme::Primary,
                "link",
                presentation.can_authenticate && !epic.submitting,
            ));
        } else {
            actions.push(action(
                "sync",
                t("integration_sync"),
                ButtonTheme::Outline,
                "sync",
                !epic.submitting && visible.is_some_and(|v| v.confirmed),
            ));
        }
        if visible.is_some_and(|v| !v.confirmed)
            || visible
                .and_then(|v| v.availability_reason.as_deref())
                .is_some_and(|reason| {
                    reason == "api-unavailable" || reason.starts_with("legendary-")
                })
            || epic.request_error.as_deref() == Some("network")
        {
            actions.push(action(
                "check",
                t("epic_check_connection"),
                ButtonTheme::Outline,
                "",
                !epic.submitting,
            ));
        }
        if connected {
            actions.push(action(
                "disconnect",
                t("integration_disconnect"),
                ButtonTheme::Danger,
                "",
                presentation.can_disconnect && !epic.submitting,
            ));
        }
    }
    let mut card = Card {
        id: "epic",
        title: t("epic_games"),
        status: t(status_key),
        tone,
        loading: epic.loading,
        actions,
        description: None,
        profile: None,
        messages: Vec::new(),
        hint: None,
        note: None,
        plain: None,
        progress: None,
    };
    match visible.filter(|_| connected) {
        Some(v) => {
            card.profile = Some(super::Profile {
                avatar: None,
                username: v.display_name.clone().into(),
                meta: last_synced(iso_ms(v.last_synced_at.as_deref())),
            })
        }
        None => card.description = Some(t("epic_description")),
    }
    if disconnecting {
        card.progress = Some(ProgressView {
            label: t("epic_status_disconnecting"),
            count: None,
            percent: None,
        });
    } else if !sync.is_idle() {
        let phase = if sync.status == "cancelling" {
            "cancelling"
        } else {
            sync.phase.map_or("starting", |p| p.as_str())
        };
        let count = sync
            .total
            .filter(|total| {
                *total > 0
                    && matches!(
                        sync.phase,
                        Some(Phase::Publishing | Phase::Achievements | Phase::Merging)
                    )
            })
            .map(|total| format!("{} / {total}", sync.processed).into());
        card.progress = Some(ProgressView {
            label: t(&format!("epic_sync_{phase}")),
            count,
            percent: None,
        });
    }
    let show_reconnect = connected && requires_reconnect;
    if show_reconnect {
        card.messages.push(t("epic_reconnect_description"));
    }
    if operation == "awaiting-login" {
        card.messages.push(t("epic_login_in_window"));
    }
    let error = epic
        .request_error
        .clone()
        .or_else(|| sync.error.clone())
        .or_else(|| visible.and_then(|v| v.error.clone()))
        .or_else(|| visible.and_then(|v| v.availability_reason.clone()));
    let shown = error.filter(|e| e != "operation-cancelled" && e != "hydra-auth-required");
    if let Some(error) = shown.as_deref() {
        let key = logic::epic_error_key(error);
        if let (Some(v), "legendary-missing") = (visible, error) {
            card.messages.push(legendary_message(v, error));
        } else if !(show_reconnect && key == "epic_reconnect_description") {
            card.messages.push(t(key));
        }
    }
    if let Some(v) = visible
        && let Some(reason) = v
            .availability_reason
            .as_deref()
            .filter(|r| r.starts_with("legendary-") && shown.as_deref() != Some(*r))
    {
        card.messages.push(legendary_message(v, reason));
    }
    if visible.is_some_and(|v| v.sign_in_dry_run) {
        card.messages.push(t("epic_dry_run_sign_in"));
    }
    card
}

fn legendary_message(v: &EpicState, reason: &str) -> SharedString {
    match (reason, v.legendary_dir.as_ref()) {
        ("legendary-missing", Some(dir)) => app::tr_with(
            "settings.epic_error_legendary_missing",
            &[("path", dir.clone().into())],
        ),
        _ => t("epic_error_legendary"),
    }
}

/// Dev hook (HYDRA_DEV_EPIC_SYNC=<phase>:<processed>:<total>): the card's
/// progress row for a sync that isn't running.
fn dev_sync() -> Option<SyncState> {
    let spec = std::env::var("HYDRA_DEV_EPIC_SYNC").ok()?;
    let mut parts = spec.split(':');
    let phase = match parts.next().unwrap_or("publishing") {
        "starting" => Phase::Starting,
        "library" => Phase::Library,
        "playtime" => Phase::Playtime,
        "achievements" => Phase::Achievements,
        "merging" => Phase::Merging,
        "finishing" => Phase::Finishing,
        _ => Phase::Publishing,
    };
    Some(SyncState {
        status: "running",
        hydra_user_id: service::auth_context().map(|c| c.user_id),
        phase: Some(phase),
        processed: parts.next().and_then(|a| a.parse().ok()).unwrap_or(1),
        total: parts.next().and_then(|a| a.parse().ok()),
        ..Default::default()
    })
}
