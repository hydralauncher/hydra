//! The game options' Epic Games cloud save section, over hydra-epic's
//! `CloudSaves` (get_state, set_settings, sync, resolve_conflict; all block,
//! so workers). The state the service pushes wins over reads.
//!
//! `HYDRA_CLOUD_SAVE_DRY_RUN=1` keeps `legendary sync-saves` from running.
//! `HYDRA_DEV_EPIC_CLOUD=<status>` shows the section with a sample state
//! for any game page (idle, syncing, up-to-date, pending-upload, conflict,
//! unavailable, path, unsupported, error), nothing runs.

use std::cell::RefCell;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_epic::cloud_saves::{CloudSaveState, ConflictChoice};
use serde_json::{Map, Value};

use crate::app::{self, tr};
use crate::cloud_save::panel::{action_button, card, paragraph, pill, status_icon, switch_with};
use crate::components::{ButtonTheme, button};
use crate::services::epic_managed;
use crate::theme::{self, hex, white};
use crate::ui_thread;

/// The cloud save state and its controls for the open game.
#[derive(Default)]
struct Section {
    object_id: String,
    generation: u64,
    state: Option<CloudSaveState>,
    loading: bool,
    read_error: bool,
    busy: bool,
    settings_busy: bool,
    failure: bool,
    /// The Epic member the options modal shows (set when it opens).
    member: Option<Map<String, Value>>,
}

thread_local! {
    static SECTION: RefCell<Section> = RefCell::new(Section::default());
}

fn with<R>(f: impl FnOnce(&mut Section) -> R) -> R {
    SECTION.with(|s| f(&mut s.borrow_mut()))
}

/// The group's Epic member, when the options open.
pub(crate) fn set_member(member: Option<Map<String, Value>>) {
    with(|s| s.member = member);
}

fn dev() -> Option<String> {
    std::env::var("HYDRA_DEV_EPIC_CLOUD").ok()
}

/// The section for `member`, read again on its next draw (the conflict
/// modal opens on a fresh state).
pub(crate) fn open_fresh(member: Map<String, Value>) {
    with(|s| {
        s.member = Some(member);
        s.object_id.clear();
    });
}

/// The section shows: the Epic member's cloud settings are available.
pub(crate) fn available() -> bool {
    dev().is_some() || with(|s| epic_managed::cloud_settings_available(s.member.as_ref()))
}

pub(crate) fn dev_state(status: &str) -> CloudSaveState {
    let mut state = CloudSaveState {
        epic_object_id: "dev".into(),
        status: status.into(),
        supports_cloud_saves: true,
        automatic_sync: true,
        save_path: Some("C:\\Users\\Player\\Saved Games\\Fixture".into()),
        local_modified_at: Some("2026-11-10T18:42:00.000Z".into()),
        remote_modified_at: Some("2026-11-11T09:05:00.000Z".into()),
        ..Default::default()
    };
    match status {
        "path" => {
            state.status = "unavailable".into();
            state.save_path = None;
            state.error = Some("save-path-required".into());
        }
        "unsupported" => {
            state.status = "unavailable".into();
            state.supports_cloud_saves = false;
            state.save_path = None;
        }
        "error" => {
            state.status = "idle".into();
            state.error = Some("network".into());
        }
        _ => {}
    }
    state
}

/// Reads the cloud save state.
fn refresh(object_id: &str) {
    let generation = with(|s| {
        s.generation += 1;
        s.loading = true;
        s.read_error = false;
        s.failure = false;
        s.generation
    });
    if let Some(status) = dev() {
        with(|s| {
            s.state = Some(dev_state(&status));
            s.loading = false;
        });
        return;
    }
    let Some(managed) = epic_managed::managed() else {
        with(|s| {
            s.loading = false;
            s.read_error = true;
        });
        return;
    };
    let saves = managed.saves.clone();
    let id = object_id.to_string();
    ui_thread::spawn(
        "epic-cloud-state",
        move || saves.get_state(&id),
        move |state, cx| {
            with(|s| {
                if s.generation == generation {
                    s.state = Some(state);
                    s.loading = false;
                }
            });
            cx.refresh_windows();
        },
    );
}

/// Runs an operation that answers with the new state.
fn run(
    name: &'static str,
    work: impl FnOnce() -> hydra_epic::error::Result<CloudSaveState> + Send + 'static,
) {
    let generation = with(|s| {
        s.busy = true;
        s.failure = false;
        s.generation
    });
    ui_thread::spawn(name, work, move |result, cx| {
        with(|s| {
            if s.generation == generation {
                s.busy = false;
                match result {
                    Ok(state) => s.state = Some(state),
                    Err(_) => s.failure = true,
                }
            }
        });
        cx.refresh_windows();
    });
}

fn sync(object_id: &str) {
    let Some(managed) = epic_managed::managed().filter(|_| dev().is_none()) else {
        return;
    };
    let (saves, id) = (managed.saves.clone(), object_id.to_string());
    run("epic-cloud-sync", move || saves.sync(&id));
}

/// The answer ("local" or "remote") to the conflict `state` shows: Epic
/// refuses it when its saves changed since.
pub(crate) fn conflict_choice(state: &CloudSaveState, value: &str) -> ConflictChoice {
    ConflictChoice {
        remote_manifest: state.remote_manifest.clone(),
        remote_modified_at: state.remote_modified_at.clone(),
        value: value.to_string(),
    }
}

fn resolve(object_id: &str, choice: &str) {
    let Some(state) = with(|s| s.state.clone()).filter(|s| s.status == "conflict") else {
        return;
    };
    let Some(managed) = epic_managed::managed().filter(|_| dev().is_none()) else {
        return;
    };
    let (saves, id) = (managed.saves.clone(), object_id.to_string());
    let choice = conflict_choice(&state, choice);
    run("epic-cloud-resolve", move || {
        saves.resolve_conflict(&id, choice)
    });
}

/// Saves the settings (automatic sync and the save folder), then reads.
fn update_settings(object_id: &str, automatic: bool, save_path: Option<Option<String>>) {
    let busy = with(|s| s.state.is_none() || s.busy || s.settings_busy);
    if busy || dev().is_some() {
        return;
    }
    if epic_managed::managed().is_none() {
        return;
    }
    let generation = with(|s| {
        s.settings_busy = true;
        s.failure = false;
        s.generation
    });
    let id = object_id.to_string();
    let after = id.clone();
    ui_thread::spawn(
        "epic-cloud-settings",
        // turning Epic's on turns Hydra's off
        move || epic_managed::set_epic_cloud_save_settings(&id, automatic, save_path),
        move |result, cx| {
            let current = with(|s| {
                s.settings_busy = false;
                if s.generation == generation && result.is_err() {
                    s.failure = true;
                }
                s.generation == generation
            });
            if current {
                refresh(&after);
            }
            cx.refresh_windows();
        },
    );
}

fn choose_path(object_id: &str) {
    let current = with(|s| s.state.as_ref().and_then(|s| s.save_path.clone()));
    let automatic = with(|s| s.state.as_ref().is_none_or(|s| s.automatic_sync));
    let id = object_id.to_string();
    ui_thread::spawn(
        "epic-cloud-folder",
        move || {
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            if let Some(current) = current.as_deref() {
                dialog = dialog.set_directory(current);
            }
            dialog.pick_folder()
        },
        move |picked, _| {
            if let Some(folder) = picked {
                update_settings(
                    &id,
                    automatic,
                    Some(Some(folder.to_string_lossy().into_owned())),
                );
            }
        },
    );
}

/// The section's status icon and pill tone.
fn presentation(status: &str) -> (&'static str, &'static str) {
    match status {
        "idle" => ("cloud", "neutral"),
        "syncing" => ("spinner", "neutral"),
        "up-to-date" => ("synced", "synced"),
        "pending-upload" => ("upload", "outdated"),
        "conflict" => ("warning", "conflict"),
        _ => ("cloud-x", "neutral"),
    }
}

/// The save errors a retry can fix.
fn retryable(error: &str) -> bool {
    matches!(
        error,
        "network"
            | "timeout"
            | "save-sync-failed"
            | "save-verification-failed"
            | "save-operation-active"
            | "game-running"
    )
}

fn modified_at(value: Option<&str>) -> String {
    value
        .and_then(hydra_core::library::parse_iso_millis)
        .map(|ms| hydra_i18n::date::format_date_time(app::i18n().language(), ms))
        .unwrap_or_else(|| "—".into())
}

/// The section for the Epic member (`game_running`: its game runs).
pub(crate) fn panel(game_running: bool, window: &mut Window, _cx: &mut App) -> AnyElement {
    let dev = dev();
    let object_id = with(|s| {
        s.member
            .as_ref()
            .and_then(|m| m.get("objectId"))
            .and_then(Value::as_str)
            .map(str::to_string)
    })
    .or_else(|| dev.as_ref().map(|_| "dev".to_string()))
    .unwrap_or_default();
    if with(|s| s.object_id != object_id) {
        with(|s| {
            *s = Section {
                object_id: object_id.clone(),
                member: s.member.take(),
                ..Section::default()
            }
        });
        refresh(&object_id);
    }
    // the service's pushed state wins
    if let Some(pushed) = epic_managed::cloud_save_state(&object_id) {
        with(|s| {
            if s.state.as_ref() != Some(&pushed) {
                s.state = Some(pushed);
                s.loading = false;
                s.read_error = false;
            }
        });
    }
    let available = dev.is_some() || epic_managed::managed().is_some();
    let (state, loading, read_error, busy, failure) = with(|s| {
        (
            s.state.clone(),
            s.loading,
            s.read_error,
            s.busy || s.settings_busy || s.state.as_ref().is_some_and(|st| st.status == "syncing"),
            s.failure,
        )
    });
    let initial_loading = state.is_none() && available && !read_error;
    let status = if read_error || !available {
        "unavailable".to_string()
    } else {
        state
            .as_ref()
            .map(|s| s.status.clone())
            .unwrap_or_else(|| "unavailable".into())
    };
    let (status_glyph, tone) = presentation(&status);
    let unavailable = !available
        || read_error
        || state.is_none()
        || (status == "unavailable"
            && !matches!(
                state.as_ref().and_then(|s| s.error.as_deref()),
                Some("save-path-required" | "invalid-path")
            ));
    let disabled = unavailable || loading || busy || game_running;
    let settings_disabled = !available || state.is_none() || loading || busy || game_running;
    let error: Option<String> = if read_error || !available {
        Some("network".into())
    } else {
        state
            .as_ref()
            .and_then(|s| s.error.clone())
            .or_else(|| failure.then(|| "save-sync-failed".into()))
    };
    let can_retry_sync = !read_error
        && state
            .as_ref()
            .is_some_and(|s| s.supports_cloud_saves && s.save_path.is_some())
        && error.as_deref().is_some_and(retryable);
    let has_error = error.as_deref().is_some_and(|e| {
        !matches!(
            e,
            "save-conflict" | "save-path-required" | "saves-unsupported"
        )
    });

    // the panel's header
    let mut section = div().flex().flex_col().gap(px(16.)).child(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(21.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .child(tr("game_details.epic_cloud_saves")),
            )
            .child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(tr("game_details.epic_cloud_saves_description")),
            ),
    );
    if initial_loading {
        let started = std::time::Instant::now();
        return section
            .child(crate::components::skeleton::skeleton(
                None,
                66.,
                8.,
                started,
                hex(0x2a2a2a).into(),
            ))
            .child(crate::components::skeleton::skeleton(
                None,
                150.,
                8.,
                started,
                hex(0x2a2a2a).into(),
            ))
            .into_any_element();
    }
    let supports = state.as_ref().is_some_and(|s| s.supports_cloud_saves);
    if let Some(s) = state.as_ref().filter(|_| supports) {
        let (on, id) = (s.automatic_sync, object_id.clone());
        section = section.child(
            card().child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(tr("game_details.epic_save_automatic")),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .child(tr("game_details.epic_save_automatic_description")),
                            ),
                    )
                    .child(switch_with(
                        "epic-cloud-switch",
                        on,
                        !settings_disabled,
                        move |_, _| update_settings(&id, !on, None),
                    )),
            ),
        );
    }
    if game_running {
        section = section.child(paragraph(
            tr("game_details.cloud_save_v2_close_game_before_manual_sync").to_string(),
            hex(theme::WARNING),
        ));
    }

    // the snapshot card: the status, the error, the folder, the action
    let mut snapshot = card().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(theme::BODY))
                    .child(status_icon(status_glyph, hex(theme::BODY), window))
                    .child("Epic Games"),
            )
            .child(pill(
                tr(&format!("game_details.epic_save_status_{status}")).to_string(),
                tone,
            )),
    );
    if let Some(s) = state.as_ref()
        && !s.supports_cloud_saves
        && s.error.as_deref().is_none_or(|e| e == "saves-unsupported")
    {
        snapshot = snapshot.child(hint(tr("game_details.epic_save_unsupported")));
    }
    if has_error && let Some(error) = error.as_deref() {
        let key = super::epic_install::managed_error_key(error);
        let id = object_id.clone();
        snapshot = snapshot.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::ERROR))
                .child(tr(&key))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            button("epic-cloud-retry", ButtonTheme::Outline)
                                .disabled(loading || busy || game_running)
                                .glyph("ph-arrow-clockwise", 16.)
                                .label(tr("game_details.epic_retry"))
                                .on_click(move |_, _, _| {
                                    if can_retry_sync {
                                        sync(&id)
                                    } else {
                                        refresh(&id)
                                    }
                                }),
                        )
                        .child(
                            div()
                                .id("epic-cloud-integrations")
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(|_, _, cx| {
                                    crate::shell::navigate("/settings?tab=integrations", cx)
                                })
                                .child(tr("settings.integrations")),
                        ),
                ),
        );
    }
    if let Some(s) = state.as_ref().filter(|_| supports) {
        let path = s.save_path.clone();
        let id = object_id.clone();
        let field = div()
            .id("epic-cloud-folder")
            .flex_1()
            .min_w_0()
            .h(px(40.))
            .px(px(9.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .map(|d| match &path {
                Some(path) => d.text_color(hex(0xdadbe1)).child(path.clone()),
                None => d
                    .text_color(hex(theme::SUBTLE))
                    .child(tr("game_details.epic_save_path_required")),
            });
        let field = match &path {
            Some(path) => crate::components::title_tip::title(field, path.clone()),
            None => field,
        };
        snapshot = snapshot.child(
            div()
                .mt(px(8.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_color(hex(theme::BODY))
                        .child(tr("game_details.epic_save_folder")),
                )
                .child(
                    div().flex().gap(px(8.)).child(field).child(
                        button("epic-cloud-folder-pick", ButtonTheme::Outline)
                            .disabled(settings_disabled)
                            .glyph("ph-folder-open", 16.)
                            .label(tr("game_details.epic_save_select_path"))
                            .on_click(move |_, _, _| choose_path(&id)),
                    ),
                )
                .when(path.is_none(), |d| {
                    d.child(hint(tr("game_details.epic_save_path_required")))
                }),
        );
        if status == "conflict" {
            let (local, remote) = (object_id.clone(), object_id.clone());
            let copy = |title: SharedString, date: String, action: AnyElement| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .p(px(12.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(white(0.02))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(date),
                    )
                    .child(div().mt_auto().child(action))
            };
            snapshot = snapshot
                .child(hint(tr("game_details.epic_save_conflict_description")))
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .gap(px(8.))
                        .child(copy(
                            tr("game_details.cloud_save_v2_local"),
                            modified_at(s.local_modified_at.as_deref()),
                            button("epic-cloud-use-local", ButtonTheme::Primary)
                                .disabled(disabled)
                                .label(tr("game_details.epic_save_use_local"))
                                .on_click(move |_, _, _| resolve(&local, "local"))
                                .w_full()
                                .into_any_element(),
                        ))
                        .child(copy(
                            "Epic Games".into(),
                            modified_at(s.remote_modified_at.as_deref()),
                            button("epic-cloud-use-remote", ButtonTheme::Outline)
                                .disabled(disabled)
                                .label(tr("game_details.epic_save_use_remote"))
                                .on_click(move |_, _, _| resolve(&remote, "remote"))
                                .w_full()
                                .into_any_element(),
                        )),
                );
        } else {
            let id = object_id.clone();
            let enabled =
                !(disabled || s.save_path.is_none() || s.error.as_deref() == Some("invalid-path"));
            snapshot = snapshot.child(
                div().mt(px(16.)).flex().flex_col().gap(px(8.)).child(
                    action_button(
                        "epic-cloud-sync",
                        Some("ph-cloud"),
                        tr(if busy {
                            "game_details.epic_save_status_syncing"
                        } else {
                            "game_details.epic_save_sync_now"
                        }),
                        None,
                        enabled,
                        busy,
                        move |_, _| sync(&id),
                        window,
                    )
                    .w_full(),
                ),
            );
        }
    }
    section.child(snapshot).into_any_element()
}

/// The path hint and the conflict description: 12px muted, 1.5 lines.
fn hint(text: SharedString) -> AnyElement {
    div()
        .mt(px(8.))
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(18.))
        .text_color(hex(theme::MUTED))
        .child(text)
        .into_any_element()
}
