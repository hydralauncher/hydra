//! The hero's Epic update buttons: Updating, Resume update, and Update +
//! Play without updating.
//!
//! The update check reads the install options (Legendary's `info` in the
//! preview workspace, read-only); starting the update goes through
//! `DownloadService::start_update` (`HYDRA_EPIC_DRY_RUN=1` stops it before
//! Legendary). `HYDRA_DEV_EPIC_UPDATE=<version>` pretends an update to that
//! version is available for any managed Epic install, to look at the buttons.

use std::sync::Arc;

use gpui::{App, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled};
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

/// Changes a page's [`EpicUpdate`] from outside its render, if the page is
/// still there.
type Access = dyn Fn(&mut App, Box<dyn FnOnce(&mut EpicUpdate)>) + Send + Sync;

/// The page an [`EpicUpdate`] belongs to: the main window's game page or
/// Big Picture's.
#[derive(Clone)]
pub struct Host {
    pub access: Arc<Access>,
    /// Shows a failure: its title and its message.
    pub error: fn(String, Option<String>, &mut App),
    pub reload_library: fn(&mut App),
}

/// What the hero shows for an Epic member with an executable.
#[derive(Clone, Debug, PartialEq, Eq)]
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

impl EpicUpdate {
    /// An update is being started.
    pub fn starting(&self) -> bool {
        self.starting
    }

    /// The update check has not answered yet.
    pub fn checking(&self) -> bool {
        self.cancel.is_some()
    }

    /// The update check for the operational member: check again when the
    /// member, its build or the link changes, and after its download
    /// completes. Then what the hero should show instead of Play.
    pub(crate) fn hero(&mut self, member: &LibraryGame, host: &Host) -> Option<EpicHero> {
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
        let finished = status.as_deref() == Some("complete")
            && self.last_status.as_deref().is_some_and(|s| s != "complete");
        self.last_status = status;
        if self.key != key || finished {
            self.key = key.clone();
            self.refresh(false, host);
        }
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
        match dev.as_deref() {
            Some("updating") => return Some(EpicHero::Updating),
            Some("resume") => return Some(EpicHero::Resume),
            _ => {}
        }
        if let Some(version) = dev.filter(|_| key.is_some()) {
            return Some(EpicHero::Available(Some(version)));
        }
        self.update
            .as_ref()
            .filter(|_| !hydra_core::library::is_downloading(member))
            .map(|u| EpicHero::Available(u.published_version.clone()))
    }

    /// Checks again (`discard`: without the cached preview).
    pub(crate) fn refresh(&mut self, discard: bool, host: &Host) {
        self.generation += 1;
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        let generation = self.generation;
        let (Some((object_id, artifact, platform)), Some(managed)) =
            (self.key.clone(), epic_managed::managed())
        else {
            self.update = None;
            return;
        };
        if std::env::var_os("HYDRA_DEV_EPIC_UPDATE").is_some() {
            self.connection_id = Some("dev".into());
            return;
        }
        let cancel = Cancel::new();
        self.cancel = Some(cancel.clone());
        let installation = managed.installation.clone();
        let access = host.access.clone();
        ui_thread::spawn(
            "epic-update-check",
            move || {
                if discard {
                    installation.invalidate_options(&object_id);
                }
                installation.get_options(&object_id, &cancel)
            },
            move |result, cx| {
                access(
                    cx,
                    Box::new(move |state| {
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
                    }),
                );
            },
        );
    }

    /// Starts the update (`resume`: the installed build when no update is
    /// known). `Err`: why it can't start.
    pub(crate) fn start(
        &mut self,
        resume: bool,
        host: &Host,
        cx: &App,
    ) -> Result<(), &'static str> {
        let add_to_queue_only = downloads::has_active_download(cx);
        let Some((object_id, artifact, platform)) = self.key.clone() else {
            return Ok(());
        };
        let target = match (&self.update, resume) {
            (Some(update), _) => Some((update.artifact_id.clone(), update.platform.clone())),
            (None, true) => Some((artifact, platform)),
            (None, false) => None,
        };
        let (Some((artifact_id, platform)), Some(connection_id)) =
            (target, self.connection_id.clone())
        else {
            return Err("stale-connection");
        };
        if self.starting {
            return Err("operation-in-progress");
        }
        let managed = epic_managed::managed().ok_or("api-unavailable")?;
        self.starting = true;
        let payload = StartPayload {
            preparation_id: self.update.as_ref().and_then(|u| u.preparation_id.clone()),
            epic_object_id: object_id,
            connection_id,
            artifact_id,
            platform,
            add_to_queue_only,
            ..Default::default()
        };
        let downloads = managed.downloads.clone();
        let host = host.clone();
        ui_thread::spawn(
            "epic-update-start",
            move || downloads.start_update(&payload),
            move |result, cx| {
                (host.access)(cx, Box::new(|state| state.starting = false));
                match result {
                    Ok(()) => (host.reload_library)(cx),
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
                        host.update_failed(&error, cx);
                    }
                }
            },
        );
        Ok(())
    }
}

impl Host {
    pub(crate) fn update_failed(&self, error: &str, cx: &mut App) {
        (self.error)(
            tr("game_details.epic_update_failed").to_string(),
            Some(tr(&managed_error_key(error)).to_string()),
            cx,
        );
    }
}

/// Resume update: a paused or failed update resumes in the queue (true),
/// anything else is started again by the caller (false).
pub(crate) fn resume_queued(member: &LibraryGame, host: &Host) -> bool {
    if !matches!(member.download_status(), Some("paused" | "error")) {
        return false;
    }
    let host = host.clone();
    downloads::resume_then(
        member.shop(),
        member.object_id(),
        "queueIfActive",
        move |resumed, cx| {
            if !resumed {
                (host.error)(tr("game_details.epic_update_failed").to_string(), None, cx);
            }
            (host.reload_library)(cx);
        },
    );
    true
}

/// The main window's game page as a [`Host`].
fn page_host(cx: &Context<GamePage>) -> Host {
    let weak = cx.entity().downgrade();
    Host {
        access: Arc::new(move |cx, change| {
            let _ = weak.update(cx, |page, cx| {
                change(&mut page.download.epic_update);
                cx.notify();
            });
        }),
        error: |title, message, cx| match message {
            Some(message) => crate::components::toast::error_with(
                title,
                message,
                crate::components::toast::DEFAULT_MS,
                cx,
            ),
            None => crate::components::toast::error(title, cx),
        },
        reload_library: crate::shell::reload_library,
    }
}

impl GamePage {
    pub(crate) fn epic_hero(
        &mut self,
        member: &LibraryGame,
        cx: &mut Context<Self>,
    ) -> Option<EpicHero> {
        let host = page_host(cx);
        self.download.epic_update.hero(member, &host)
    }

    /// Checks for the update again, without the cached preview.
    pub(crate) fn recheck_epic_update(&mut self, cx: &mut Context<Self>) {
        let host = page_host(cx);
        self.download.epic_update.refresh(true, &host);
    }

    fn start_epic_update(&mut self, resume: bool, cx: &mut Context<Self>) {
        let host = page_host(cx);
        if let Err(error) = self.download.epic_update.start(resume, &host, cx) {
            host.update_failed(error, cx);
        }
        cx.notify();
    }

    fn resume_epic_update(&mut self, member: &LibraryGame, cx: &mut Context<Self>) {
        if !resume_queued(member, &page_host(cx)) {
            self.start_epic_update(true, cx);
        }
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
