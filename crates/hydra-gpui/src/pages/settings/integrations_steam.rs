//! The Steam card (status, the profile, connect via OpenID, sync with its
//! progress, cancel, disconnect with the imported data). The sync itself is
//! services/steam_sync.rs.

use std::sync::Arc;

use gpui::{App, RenderImage, SharedString};
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::integrations::{self as logic, OpenIdReturn, SteamStatus, SteamSync, SteamView};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use super::{
    Action, Card, Integrations, Profile, ProgressView, Tone, action, entity, last_synced, t, update,
};
use crate::app;
use crate::components::button::ButtonTheme;
use crate::components::modal::{self, Confirm};
use crate::components::toast;
use crate::services::steam_sync::{self, Origin};
use crate::ui_thread;

/// The Steam integration's endpoint (GET); the OAuth routes live under
/// /profile/oauth/steam
const STEAM_ENDPOINT: &str = hydra_core::steam_sync_run::INTEGRATION_ENDPOINT;

#[derive(Default)]
pub(super) struct Steam {
    loading: bool,
    submitting: bool,
    disconnecting: bool,
    status: SteamStatus,
    avatar: Option<Arc<RenderImage>>,
    avatar_url: String,
    did_auto_start: bool,
    was_connected: bool,
    /// the determinate bar's `transition: width 0.2s ease`: from, to, since
    bar: (f32, f32, Option<std::time::Instant>),
}

#[derive(Clone, Copy, Default)]
struct Refresh {
    silent: bool,
    toast_on_connect: bool,
    from_mount: bool,
    from_focus: bool,
}

fn iso_ms(text: Option<&str>) -> Option<i64> {
    text.and_then(hydra_core::library::parse_iso_millis)
}

fn api_message(error: &ApiError) -> Option<String> {
    crate::retroachievements_window::api_message(error)
}

/// The tab opened.
pub(super) fn refresh_on_mount(cx: &mut App) {
    refresh(
        Refresh {
            from_mount: true,
            ..Default::default()
        },
        cx,
    );
}

/// The window regained focus on the tab: a silent refresh; a fresh link
/// starts the first sync.
pub(super) fn on_window_focus(cx: &mut App) {
    refresh(
        Refresh {
            silent: true,
            from_focus: true,
            ..Default::default()
        },
        cx,
    );
}

/// HYDRA_DEV_STEAM_STATUS: a status shown without a request (connected,
/// reconnect, preserved, disconnected); HYDRA_DEV_STEAM_SYNC=<found>:<done>
/// a running sync.
fn mock_status() -> Option<SteamStatus> {
    let mock = std::env::var("HYDRA_DEV_STEAM_STATUS").ok()?;
    let mut status = SteamStatus::parse(&json!({
        "connected": mock != "disconnected" && mock != "preserved",
        "username": "HydraTester",
        "lastSyncedAt": "2026-11-09T21:14:00.000Z",
        "snapshotPreserved": mock == "preserved",
    }));
    if mock == "preserved" {
        status.username = "HydraTester".into();
    }
    Some(status)
}

/// Reads the Steam status again.
fn refresh(options: Refresh, cx: &mut App) {
    if !app::session(cx).read(cx).signed_in {
        update(cx, |s, _| {
            s.steam.status = SteamStatus::default();
            s.steam.loading = false;
            s.steam.did_auto_start = false;
            s.steam.was_connected = false;
        });
        return;
    }
    if entity(cx).is_some_and(|e| e.read(cx).steam.disconnecting) {
        // a disconnect is pending: its own refresh follows
        update(cx, |s, _| s.steam.loading = false);
        return;
    }
    if let Some(status) = mock_status() {
        if let Ok(spec) = std::env::var("HYDRA_DEV_STEAM_SYNC")
            && let Some((found, done)) = spec.split_once(':')
        {
            steam_sync::simulate(SteamSync::Running {
                sync_run_id: "dev".into(),
                phase: hydra_core::integrations::SteamPhase::Achievements,
                games_found: found.parse().unwrap_or(0),
                games_processed: done.parse().unwrap_or(0),
            });
        }
        update(cx, |s, _| {
            s.steam.status = status;
            s.steam.loading = false;
        });
        return;
    }
    if !options.silent {
        update(cx, |s, _| s.steam.loading = true);
    }
    let api = app::api();
    ui_thread::spawn(
        "steam-status",
        move || api.get(STEAM_ENDPOINT, &[], Options::default()),
        move |result, cx| {
            match result {
                Ok(value) => {
                    let status = SteamStatus::parse(&value);
                    steam_sync::reconcile_persisted_run(status.latest_run_status());
                    let connected = status.connected;
                    log::info!(
                        target: "steam-sync",
                        "Steam status from Hydra: connected {connected}, latest run {}",
                        status.latest_run_status().unwrap_or("none"),
                    );
                    let mut became_connected = false;
                    update(cx, |s, _| {
                        became_connected = !s.steam.was_connected && connected;
                        s.steam.was_connected = connected;
                        if !connected {
                            s.steam.did_auto_start = false;
                        }
                        s.steam.status = status.clone();
                    });

                    if options.toast_on_connect && connected {
                        toast::success(t("steam_account_linked"), cx);
                    }
                    load_avatar(&status.avatar_url, cx);
                    if options.from_mount
                        || options.toast_on_connect
                        || (options.from_focus && became_connected)
                    {
                        try_auto_start(&status, cx);
                    }
                }
                Err(error) => {
                    log::error!("Steam integration status: {error}");
                    if !options.silent {
                        update(cx, |s, _| s.steam.status = SteamStatus::default());
                    }
                }
            }
            update(cx, |s, _| s.steam.loading = false);
        },
    );
}

/// The avatar (a new account clears the last one's error).
fn load_avatar(url: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let changed = entity.update(cx, |s, _| {
        if s.steam.avatar_url == url {
            return false;
        }
        s.steam.avatar_url = url.to_string();
        s.steam.avatar = None;
        true
    });
    if !changed || url.is_empty() {
        return;
    }
    let wanted = url.to_string();
    crate::images::load_max_width(
        url.to_string(),
        (38.0 * app::scale()).ceil() as u32,
        move |image, cx| {
            update(cx, |s, _| {
                if s.steam.avatar_url == wanted {
                    s.steam.avatar = Some(image);
                }
            });
        },
    );
}

/// A sync that starts on its own, once, when the status allows it.
fn try_auto_start(status: &SteamStatus, cx: &mut App) {
    if entity(cx).is_none_or(|e| e.read(cx).steam.did_auto_start) {
        return;
    }
    let local = steam_sync::state();
    let idle = !local.is_syncing();
    if !logic::should_auto_start_steam_sync(
        status.connected,
        if status.connected {
            status.last_synced_at.as_deref()
        } else {
            None
        },
        status.latest_run_status(),
        idle,
        idle && local.requires_reconnect(),
    ) {
        return;
    }
    update(cx, |s, _| s.steam.did_auto_start = true);
    steam_sync::start(Origin::Manual);
}

/// The determinate bar's width right now (0.2s ease toward the target).
fn bar_width(bar: (f32, f32, Option<std::time::Instant>)) -> f32 {
    let (from, to, since) = bar;
    let Some(since) = since else { return to };
    let t = (since.elapsed().as_secs_f32() / 0.2).min(1.0);
    from + (to - from) * crate::theme::cubic_bezier(0.25, 0.1, 0.25, 1.0, t)
}

/// The sync's progress: the card follows the running sync; a new
/// percentage starts the bar's width transition.
pub fn on_steam_sync_progress(cx: &mut App) {
    let percent = logic::steam_progress(&steam_sync::state()).and_then(|p| p.percentage);
    update(cx, |s, _| {
        let Some(target) = percent.map(|p| p as f32) else {
            s.steam.bar = (0.0, 0.0, None);
            return;
        };
        if s.steam.bar.2.is_none() {
            // the bar mounts at its width (no transition on mount)
            s.steam.bar = (
                target,
                target,
                Some(std::time::Instant::now() - std::time::Duration::from_secs(1)),
            );
        } else if target != s.steam.bar.1 {
            let now = bar_width(s.steam.bar);
            s.steam.bar = (now, target, Some(std::time::Instant::now()));
        }
    });
}

/// The sync finished: the status the run ended with, the success toast
/// for manual runs, or the error toast and a silent refresh.
pub fn on_steam_sync_finished(
    payload: &hydra_core::steam_sync_run::Finished,
    manual: bool,
    cx: &mut App,
) {
    use hydra_core::steam_sync_run::Finished;
    match payload {
        Finished::Ok { status } => {
            let status = SteamStatus::parse(status);
            load_avatar(&status.avatar_url, cx);
            update(cx, |s, _| {
                s.steam.was_connected = status.connected;
                s.steam.status = status;
            });
            if manual {
                toast::success(t("steam_sync_success"), cx);
            }
        }
        Finished::Failed { message } => {
            if manual && message != "steam-sync-aborted" {
                let key = logic::steam_sync_error_key(Some(message));
                // the other keys are states the user acts on (a private
                // profile, a sync in progress, a rate limit, a reconnect)
                if key == "steam_sync_failed" {
                    log::error!(target: "steam-sync", "Steam sync failed: {message}");
                }
                toast::error(t(key), cx);
            }
            refresh(
                Refresh {
                    silent: true,
                    ..Default::default()
                },
                cx,
            );
        }
    }
    on_steam_sync_progress(cx);
}

/// The Steam connection's result (the OpenID window or the
/// `hydralauncher://steam-connected` link), then the integrations tab.
pub fn on_steam_openid_return(result: OpenIdReturn, cx: &mut App) {
    match result {
        OpenIdReturn::Success => {
            // the OpenID connection completed
            steam_sync::clear_reconnect_required();
            update(cx, |s, _| s.steam.did_auto_start = false);
            refresh(
                Refresh {
                    silent: true,
                    toast_on_connect: true,
                    ..Default::default()
                },
                cx,
            );
        }
        OpenIdReturn::Error(code) => {
            toast::error(
                t(if code == "already-linked" {
                    "steam_account_already_linked"
                } else {
                    "steam_connect_error"
                }),
                cx,
            );
        }
    }
    crate::shell::focus_main_and_navigate("/settings?tab=integrations", cx);
}

pub(super) fn on_action(action: &str, cx: &mut App) {
    match action {
        "sign-in" => {
            crate::services::auth_window::open(crate::services::auth_window::Page::SignIn, cx)
        }
        "connect" => connect(cx),
        "sync" => {
            steam_sync::start(Origin::Manual);
            on_steam_sync_progress(cx);
        }
        "cancel" => steam_sync::cancel(),
        "disconnect" => confirm_disconnect(cx),
        _ => {}
    }
}

/// Connect: the Steam OAuth, in the UI language.
fn connect(cx: &mut App) {
    update(cx, |s, _| s.steam.submitting = true);
    let api = app::api();
    let lng = app::i18n().language().to_string();
    ui_thread::spawn(
        "steam-oauth",
        move || {
            api.get(
                "/profile/oauth/steam/start",
                &[
                    ("return_to", logic::STEAM_CONNECTED_DEEP_LINK.to_string()),
                    ("lng", lng),
                ],
                Options::default(),
            )
        },
        |result, cx| {
            update(cx, |s, _| s.steam.submitting = false);
            match result {
                Ok(value) => match value.get("authorizationUrl").and_then(Value::as_str) {
                    Some(url) => crate::services::steam_openid::open(url, cx),
                    None => {
                        log::error!("Failed to start Steam OAuth: no authorization URL");
                        toast::error(t("steam_connect_error"), cx)
                    }
                },
                Err(error) => {
                    log::error!("Failed to start Steam OAuth: {error}");
                    let message = api_message(&error);
                    toast::error(
                        t(logic::steam_error_key(
                            message.as_deref(),
                            "steam_connect_error",
                        )),
                        cx,
                    );
                }
            }
        },
    );
}

/// The delete-data modal (connected: "Disconnect Steam?"; a preserved
/// snapshot: "Remove imported data").
fn confirm_disconnect(cx: &mut App) {
    let connected = entity(cx).is_some_and(|e| e.read(cx).steam.status.connected);
    modal::confirm(
        Confirm::new(
            t(if connected {
                "steam_delete_confirm_title"
            } else {
                "steam_remove_imported_data"
            }),
            t("steam_delete_confirm_description"),
            t(if connected {
                "steam_delete_confirm_button"
            } else {
                "steam_remove_imported_data"
            }),
            t("cancel"),
            true,
            |_, cx| disconnect(cx),
        ),
        cx,
    );
}

/// Disconnect, deleting the imported data.
fn disconnect(cx: &mut App) {
    if mock_status().is_some() {
        log::info!("Steam disconnect (mock): not sent");
        return;
    }
    update(cx, |s, _| {
        s.steam.submitting = true;
        s.steam.disconnecting = true;
    });
    let (api, db) = (app::api(), app::db());
    let can_reconcile =
        api.is_logged_in() && crate::services::library_sync::has_active_subscription();
    ui_thread::spawn(
        "steam-disconnect",
        move || disconnect_steam(&api, &db, true, can_reconcile),
        |result, cx| {
            update(cx, |s, _| {
                s.steam.disconnecting = false;
                s.steam.submitting = false;
            });
            match result {
                Ok(()) => {
                    toast::success(t("steam_account_unlinked"), cx);
                    crate::shell::reload_library(cx);
                    refresh(
                        Refresh {
                            silent: true,
                            ..Default::default()
                        },
                        cx,
                    );
                }
                Err(message) => toast::error(
                    t(logic::steam_error_key(
                        message.as_deref(),
                        "steam_disconnect_error",
                    )),
                    cx,
                ),
            }
        },
    );
}

/// DELETE /profile/oauth/steam, then drop the imported Steam data from the
/// local library.
fn disconnect_steam(
    api: &HydraApi,
    db: &Db,
    delete_imported: bool,
    can_reconcile: bool,
) -> Result<(), Option<String>> {
    let mut steam_only: Vec<String> = Vec::new();
    if delete_imported {
        let games = hydra_core::library_sync::fetch_remote_profile_games(api).map_err(|error| {
            log::error!("Failed to disconnect Steam: {error}");
            api_message(&error).or_else(|| Some(error.to_string()))
        })?;
        steam_only = logic::collect_steam_only_object_ids(&games);
        log::info!(
            target: "steam-sync",
            "Disconnect collecting steam-only games {}",
            steam_only.len()
        );
    }
    api.delete(
        &format!("/profile/oauth/steam?deleteImportedData={delete_imported}"),
        Options::default(),
    )
    .map_err(|error| {
        log::error!("Failed to disconnect Steam: {error}");
        api_message(&error).or(Some("steam-disconnect-failed".into()))
    })?;
    let mut restore: Vec<(String, Value)> = Vec::new();
    for (key, game) in db.entries::<Value>(keys::GAMES).unwrap_or_default() {
        let Some(mut map) = game.as_object().cloned() else {
            continue;
        };
        if !delete_imported {
            if map.get("hasActiveSteamImport").and_then(Value::as_bool) == Some(true) {
                map.insert("hasActiveSteamImport".into(), json!(false));
                let _ = db.put_in(keys::GAMES, &key, &Value::Object(map));
            }
            continue;
        }
        if logic::has_imported_steam_data(&map, &steam_only) {
            let (cleanup, fallback) = logic::steam_imported_cleanup(&map);
            restore.push((key.clone(), fallback));
            if let (Some(shop), Some(object_id)) = (
                map.get("shop").and_then(Value::as_str),
                map.get("objectId").and_then(Value::as_str),
            ) {
                hydra_core::achievement_store::memory().delete(shop, object_id);
            }
            for (field, value) in cleanup {
                map.insert(field, value);
            }
            let _ = db.put_in(keys::GAMES, &key, &Value::Object(map));
        }
    }
    if !delete_imported {
        return Ok(());
    }
    // the imported Steam games
    let downloads: Vec<String> = db
        .entries::<Value>(keys::DOWNLOADS)
        .unwrap_or_default()
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    for (key, game) in db.entries::<Value>(keys::GAMES).unwrap_or_default() {
        let Some(mut map) = game.as_object().cloned() else {
            continue;
        };
        if !logic::should_remove_imported_steam_game(&map, &steam_only) || downloads.contains(&key)
        {
            continue;
        }
        // the executable path and the custom artwork go
        map.insert("executablePath".into(), Value::Null);
        map.insert("isDeleted".into(), json!(true));
        for field in [
            "customIconUrl",
            "customLogoImageUrl",
            "customHeroImageUrl",
            "customCoverImageUrl",
        ] {
            map.insert(field.into(), Value::Null);
        }
        let _ = db.put_in(keys::GAMES, &key, &Value::Object(map));
        let _ = db.delete_in(keys::ARTWORK_SELECTION, &key);
    }
    ui_thread::invoke(crate::shell::reload_library);
    let merged = crate::services::library_sync::merge_blocking(
        db,
        api,
        api.auth_generation(),
        can_reconcile,
        None,
    );
    if merged {
        log::info!(target: "steam-sync", "Steam disconnected and imported games cleared");
        return Ok(());
    }
    log::error!(
        target: "steam-sync",
        "Steam disconnect remote merge failed; restored local last-played values"
    );
    for (key, last_played) in restore {
        if let Some(Value::Object(mut map)) = db.get_in::<Value>(keys::GAMES, &key)
            && map.get("isDeleted").and_then(Value::as_bool) != Some(true)
        {
            map.insert("lastTimePlayed".into(), last_played);
            let _ = db.put_in(keys::GAMES, &key, &Value::Object(map));
        }
    }
    Ok(())
}

/// The indeterminate bar or the skeletons need frames.
pub(super) fn animating(s: &Integrations, signed_in: bool) -> bool {
    let sync = steam_sync::state();
    let bar_moving = s
        .steam
        .bar
        .2
        .is_some_and(|at| at.elapsed().as_secs_f32() < 0.2);
    signed_in
        && (s.steam.loading
            || bar_moving
            || s.steam.disconnecting
            || (s.steam.status.connected
                && logic::steam_progress(&sync).is_some_and(|p| p.percentage.is_none())))
}

/// The card's actions and body.
pub(super) fn card(s: &Integrations, signed_in: bool) -> Card {
    let steam = &s.steam;
    let sync = steam_sync::state();
    let (view, status_key, tone) = logic::steam_presentation(&steam.status, &sync);
    let tone = match tone {
        "success" => Tone::Success,
        "warning" => Tone::Warning,
        _ => Tone::Neutral,
    };
    let account = steam.status.has_account();
    let syncing = sync.is_syncing();
    let busy = steam.submitting || steam.disconnecting;
    let needs_reconnect = view == SteamView::ReconnectRequired;
    let loading = signed_in && steam.loading;
    let mut actions: Vec<Action> = Vec::new();
    if !signed_in {
        actions.push(action(
            "sign-in",
            t("steam_sign_in"),
            ButtonTheme::Primary,
            "",
            true,
        ));
    } else if !loading {
        if !account {
            actions.push(action(
                "connect",
                t("integration_connect"),
                ButtonTheme::Primary,
                "link",
                !busy,
            ));
        } else if view == SteamView::SnapshotPreserved {
            actions.push(action(
                "connect",
                t("integration_reconnect"),
                ButtonTheme::Primary,
                "link",
                !busy && !syncing,
            ));
            actions.push(action(
                "disconnect",
                t("steam_remove_imported_data"),
                ButtonTheme::Danger,
                "",
                !busy && !syncing,
            ));
        } else {
            if needs_reconnect {
                actions.push(action(
                    "connect",
                    t("integration_reconnect"),
                    ButtonTheme::Primary,
                    "link",
                    !busy,
                ));
            } else if syncing {
                actions.push(action(
                    "cancel",
                    t("cancel"),
                    ButtonTheme::Outline,
                    "",
                    !matches!(sync, SteamSync::Cancelling { .. }),
                ));
            } else {
                actions.push(action(
                    "sync",
                    t("integration_sync"),
                    ButtonTheme::Outline,
                    "sync",
                    !busy,
                ));
            }
            actions.push(action(
                "disconnect",
                t("integration_disconnect"),
                ButtonTheme::Danger,
                "",
                !busy && !syncing,
            ));
        }
    }
    let mut card = Card {
        id: "steam",
        title: t("steam"),
        status: t(status_key),
        tone,
        loading,
        actions,
        description: None,
        profile: None,
        messages: Vec::new(),
        hint: None,
        note: None,
        plain: None,
        progress: None,
    };
    if !signed_in {
        card.plain = Some(t("steam_sign_in_required"));
    } else if account {
        card.profile = Some(Profile {
            avatar: steam.avatar.clone(),
            username: steam.status.username.clone().into(),
            meta: if steam.status.connected {
                last_synced(iso_ms(steam.status.last_synced_at.as_deref()))
            } else {
                SharedString::default()
            },
        });
        if steam.disconnecting {
            card.progress = Some(ProgressView {
                label: t(if steam.status.connected {
                    "steam_disconnecting"
                } else {
                    "steam_removing_imported_data"
                }),
                count: None,
                percent: None,
            });
        } else if steam.status.connected && needs_reconnect {
            card.messages = vec![t("steam_error_session_required")];
        } else if steam.status.connected
            && syncing
            && let Some(progress) = logic::steam_progress(&sync)
        {
            let count = match (&sync, progress.show_count) {
                (
                    SteamSync::Running {
                        games_found,
                        games_processed,
                        ..
                    },
                    true,
                ) => Some(app::tr_with(
                    "settings.steam_sync_progress",
                    &[
                        ("processed", (*games_processed as f64).into()),
                        ("found", (*games_found as f64).into()),
                    ],
                )),
                _ => None,
            };
            card.progress = Some(ProgressView {
                label: t(progress.label_key),
                count,
                percent: progress.percentage.map(|_| bar_width(steam.bar)),
            });
        }
    } else {
        card.description = Some(t("steam_integration_description"));
    }
    card
}
