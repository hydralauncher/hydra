//! The hero's Epic update buttons: Updating, Resume update, and Update +
//! Play without updating.
//!
//! The update check reads the install options (Legendary's `info` in the
//! preview workspace, read-only); starting the update goes through
//! `DownloadService::start_update` (`HYDRA_EPIC_DRY_RUN=1` stops it before
//! Legendary). `HYDRA_DEV_EPIC_UPDATE=<version>` pretends an update to that
//! version is available for any managed Epic install, to look at the buttons.

use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled};
use hydra_core::library::LibraryGame;
use hydra_epic::Cancel;
use hydra_epic::service::{InstallOption, StartPayload};
use serde_json::Value;

use super::GamePage;
use super::epic_install::{in_current_scope, installation_available, managed_error_key};
use super::widgets::outline_button;
use crate::app::tr;
use crate::services::{downloads, epic_managed};
use crate::theme;
use crate::ui_thread;

/// The update check's state.
#[derive(Default)]
pub struct EpicUpdate {
    /// (objectId, artifactId, platform) the check ran for.
    key: Option<(String, String, String)>,
    generation: u64,
    cancel: Option<Cancel>,
    update: Option<InstallOption>,
    connection_id: Option<String>,
    starting: bool,
    /// The download's last status (a finished download checks again).
    last_status: Option<String>,
}

/// What the hero shows for an Epic member with an executable.
pub enum EpicHero {
    /// The update downloads or waits in the queue: a disabled "Updating…".
    Updating,
    /// An interrupted update: "Resume update".
    Resume,
    /// "Update" (titled with the version) and "Play without updating".
    Available(Option<String>),
}

/// The installed build's option when its published version differs from
/// the installed one.
pub fn game_update(
    options: &[InstallOption],
    artifact_id: &str,
    platform: &str,
) -> Option<InstallOption> {
    options
        .iter()
        .find(|o| {
            o.artifact_id == artifact_id
                && o.platform == platform
                && o.installed
                && o.published_version
                    .as_deref()
                    .is_some_and(|v| !v.is_empty())
                && o.installed_version
                    .as_deref()
                    .is_some_and(|v| !v.is_empty())
                && o.published_version != o.installed_version
        })
        .cloned()
}

pub fn update_interrupted(download: Option<&serde_json::Map<String, Value>>) -> bool {
    let Some(d) = download else { return false };
    let files_changed = d
        .get("epic")
        .and_then(|e| e.get("update"))
        .and_then(|u| u.get("filesChanged"))
        .and_then(Value::as_bool)
        == Some(true);
    files_changed
        && d.get("queued").and_then(Value::as_bool) != Some(true)
        && d.get("extracting").and_then(Value::as_bool) != Some(true)
        && matches!(
            d.get("status").and_then(Value::as_str),
            Some("paused" | "error" | "removed")
        )
}

fn installation(member: &LibraryGame) -> Option<(String, String)> {
    let i = member.get("epicInstallation")?.as_object()?;
    Some((
        i.get("artifactId")?.as_str()?.to_string(),
        i.get("platform")?.as_str()?.to_string(),
    ))
}

impl GamePage {
    /// The update check for the operational member: check again when the
    /// member, its build or the link changes, and after its download
    /// completes. Then what the hero should show instead of Play.
    pub(crate) fn epic_hero(
        &mut self,
        member: &LibraryGame,
        cx: &mut Context<Self>,
    ) -> Option<EpicHero> {
        let dev = std::env::var("HYDRA_DEV_EPIC_UPDATE").ok();
        // the dev hook shows the buttons on any library game
        if member.shop() != "epic" && dev.is_none() {
            return None;
        }
        let enabled = dev.is_some() || (installation_available() && in_current_scope(member));
        let key = (enabled
            && !member.flag("isDeleted")
            && (member.executable_path().is_some() || dev.is_some()))
        .then(|| {
            installation(member).or_else(|| dev.as_ref().map(|_| ("Dev".into(), "Windows".into())))
        })
        .flatten()
        .map(|(artifact, platform)| (member.object_id().to_string(), artifact, platform));
        let download = member.download();
        let status = download
            .and_then(|d| d.get("status"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let state = &mut self.download.epic_update;
        let finished = status.as_deref() == Some("complete")
            && state
                .last_status
                .as_deref()
                .is_some_and(|s| s != "complete");
        state.last_status = status;
        if state.key != key || finished {
            state.key = key.clone();
            self.refresh_epic_update(false, cx);
        }
        let state = &self.download.epic_update;
        // the download's `epic.update`: an update download exists
        let updating = download
            .and_then(|d| d.get("epic"))
            .and_then(|e| e.get("update"))
            .is_some_and(|u| !u.is_null());
        if updating {
            let queued = download
                .and_then(|d| d.get("queued"))
                .and_then(Value::as_bool)
                == Some(true);
            if hydra_core::library::is_downloading(member) || queued {
                return Some(EpicHero::Updating);
            }
            if update_interrupted(download) {
                return Some(EpicHero::Resume);
            }
        }
        if let Some(version) = dev.filter(|_| key.is_some()) {
            return Some(EpicHero::Available(Some(version)));
        }
        state
            .update
            .as_ref()
            .filter(|_| !hydra_core::library::is_downloading(member))
            .map(|u| EpicHero::Available(u.published_version.clone()))
    }

    /// Checks again (`discard`: without the cached preview).
    pub(crate) fn refresh_epic_update(&mut self, discard: bool, cx: &mut Context<Self>) {
        let state = &mut self.download.epic_update;
        state.generation += 1;
        if let Some(cancel) = state.cancel.take() {
            cancel.cancel();
        }
        let generation = state.generation;
        let (Some((object_id, artifact, platform)), Some(managed)) =
            (state.key.clone(), epic_managed::managed())
        else {
            state.update = None;
            return;
        };
        if std::env::var_os("HYDRA_DEV_EPIC_UPDATE").is_some() {
            state.connection_id = Some("dev".into());
            return;
        }
        let cancel = Cancel::new();
        state.cancel = Some(cancel.clone());
        let installation = managed.installation.clone();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "epic-update-check",
            move || {
                if discard {
                    installation.invalidate_options(&object_id);
                }
                installation.get_options(&object_id, &cancel)
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let state = &mut page.download.epic_update;
                    if state.generation != generation {
                        return;
                    }
                    state.cancel = None;
                    state.connection_id = result.connection_id.clone();
                    state.update = if result.error.is_none() {
                        game_update(&result.options, &artifact, &platform)
                    } else {
                        None
                    };
                    cx.notify();
                });
            },
        );
    }

    /// Starts the update (`resume`: the installed build when no update is
    /// known).
    fn start_epic_update(&mut self, resume: bool, cx: &mut Context<Self>) {
        let add_to_queue_only = downloads::has_active_download(cx);
        let state = &mut self.download.epic_update;
        let Some((object_id, artifact, platform)) = state.key.clone() else {
            return;
        };
        let target = match (&state.update, resume) {
            (Some(update), _) => Some((update.artifact_id.clone(), update.platform.clone())),
            (None, true) => Some((artifact, platform)),
            (None, false) => None,
        };
        let fail = |error: &str, cx: &mut Context<Self>| {
            crate::components::toast::error_with(
                tr("game_details.epic_update_failed"),
                tr(&managed_error_key(error)),
                crate::components::toast::DEFAULT_MS,
                cx,
            );
        };
        let (Some((artifact_id, platform)), Some(connection_id)) =
            (target, state.connection_id.clone())
        else {
            fail("stale-connection", cx);
            return;
        };
        if state.starting {
            fail("operation-in-progress", cx);
            return;
        }
        let Some(managed) = epic_managed::managed() else {
            fail("api-unavailable", cx);
            return;
        };
        state.starting = true;
        let payload = StartPayload {
            preparation_id: state.update.as_ref().and_then(|u| u.preparation_id.clone()),
            epic_object_id: object_id,
            connection_id,
            artifact_id,
            platform,
            add_to_queue_only,
            ..Default::default()
        };
        let downloads = managed.downloads.clone();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "epic-update-start",
            move || downloads.start_update(&payload),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.download.epic_update.starting = false;
                    match result {
                        Ok(()) => crate::shell::reload_library(cx),
                        Err(error) => {
                            if !matches!(
                                error.as_str(),
                                "game-running"
                                    | "operation-in-progress"
                                    | "insufficient-space"
                                    | "prerequisites-required"
                            ) {
                                log::error!(target: "renderer", "Failed to start the Epic update: {error}");
                            }
                            crate::components::toast::error_with(
                                tr("game_details.epic_update_failed"),
                                tr(&managed_error_key(&error)),
                                crate::components::toast::DEFAULT_MS,
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// Resume update: a paused or failed update resumes in the queue,
    /// anything else starts it again.
    fn resume_epic_update(&mut self, member: &LibraryGame, cx: &mut Context<Self>) {
        let status = member.download_status().map(str::to_string);
        if !matches!(status.as_deref(), Some("paused" | "error")) {
            self.start_epic_update(true, cx);
            return;
        }
        downloads::resume_then(
            member.shop(),
            member.object_id(),
            "queueIfActive",
            |resumed, cx| {
                if !resumed {
                    crate::components::toast::error(tr("game_details.epic_update_failed"), cx);
                }
                crate::shell::reload_library(cx);
            },
        );
    }

    /// The hero buttons for `state` (`deleting` disables them).
    pub(crate) fn render_epic_hero(
        &mut self,
        state: EpicHero,
        member: &LibraryGame,
        border: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let starting = self.download.epic_update.starting;
        let disabled = |b: gpui::Stateful<gpui::Div>, off: bool| {
            if off {
                b.opacity(theme::DISABLED_OPACITY)
                    .cursor(gpui::CursorStyle::OperationNotAllowed)
            } else {
                b
            }
        };
        match state {
            EpicHero::Updating => disabled(
                outline_button(
                    "hero-epic-updating",
                    Some("download"),
                    Some(tr("game_details.epic_updating")),
                    border,
                ),
                true,
            )
            .into_any_element(),
            EpicHero::Resume => {
                let member = member.clone();
                let b = outline_button(
                    "hero-epic-resume",
                    Some("download"),
                    Some(tr("game_details.epic_update_resume")),
                    border,
                );
                if starting {
                    disabled(b, true).into_any_element()
                } else {
                    b.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                        page.resume_epic_update(&member, cx)
                    }))
                    .into_any_element()
                }
            }
            EpicHero::Available(version) => {
                let member = member.clone();
                let update = outline_button(
                    "hero-epic-update",
                    Some("download"),
                    Some(tr("game_details.epic_update")),
                    border,
                );
                let update = crate::components::title_tip::title(
                    update,
                    crate::app::tr_with(
                        "game_details.epic_update_available",
                        &[("version", version.unwrap_or_default().into())],
                    ),
                );
                let play = outline_button(
                    "hero-epic-play-anyway",
                    Some("play"),
                    Some(tr("game_details.epic_play_without_update")),
                    border,
                );
                let (update, play) = if starting {
                    (disabled(update, true), disabled(play, true))
                } else {
                    (
                        update.on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                            page.start_epic_update(false, cx)
                        })),
                        // launch without the update check
                        play.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                            page.launch_member(
                                &member,
                                crate::services::games::EpicLaunch {
                                    skip_update_check: true,
                                    ..Default::default()
                                },
                                cx,
                            )
                        })),
                    )
                };
                gpui::div()
                    .flex()
                    .items_center()
                    .gap(gpui::px(16.))
                    .child(update)
                    .child(play)
                    .into_any_element()
            }
        }
    }
}
