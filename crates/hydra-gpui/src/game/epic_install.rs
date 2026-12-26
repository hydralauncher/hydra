//! The repacks modal's "Download on Epic Games" row, the Epic install modal
//! and the messages of the managed Epic errors.
//!
//! The options and the download go through hydra-epic's
//! `InstallationService::get_options` and `DownloadService::start` (the
//! managed services `epic_managed` builds); both block, so they run on
//! workers. `HYDRA_EPIC_DRY_RUN=1` stops the download before Legendary runs.
//! `HYDRA_DEV_EPIC_INSTALL=<state>` opens the modal on any game page with
//! sample options, no Epic link needed (`loading`, `options`, `extras`,
//! `error`, `space`), to look at it.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, div,
    millis, prelude::*, px, svg,
};
use hydra_core::library::LibraryGame;
use hydra_epic::Cancel;
use hydra_epic::service::{
    InstallOption, InstallOptions, OptionComponent, OptionDlc, StartPayload,
};
use serde_json::Value;

use super::GamePage;
use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::checkbox::{check_box, check_box_indeterminate};
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::select::{Select, SelectOption};
use crate::components::{ButtonTheme, button};
use crate::services::{downloads, epic, epic_managed};
use crate::theme::{self, Tween, ease, hex, white};
use crate::ui_thread;

/// The modal's state.
pub struct EpicInstall {
    pub object_id: String,
    /// epicImportScope: (connectionId, userId)
    scope: (Option<String>, Option<String>),
    title: String,
    /// The cover: the first of the game's images that loads.
    cover: Option<Arc<RenderImage>>,
    generation: u64,
    cancel: Option<Cancel>,
    loading: bool,
    starting: bool,
    error: Option<String>,
    result: Option<InstallOptions>,
    selected: Option<usize>,
    pub select: Select,
    path: String,
    path_generation: u64,
    free: Option<u64>,
    excluded_components: HashSet<String>,
    excluded_dlcs: HashSet<String>,
    selection_key: String,
    extras_open: bool,
    /// The chevron's turn (transform 0.15s ease).
    chevron: Tween,
    extras_scroll: gpui::ScrollHandle,
    started: Instant,
    pub anim: ModalAnim,
    /// HYDRA_DEV_EPIC_INSTALL: sample data, nothing starts.
    dev: bool,
}

impl EpicInstall {
    pub fn running(&self, now: Instant) -> bool {
        self.anim.running(now) || self.chevron.running(now) || self.loading || self.starting
    }

    /// The modal's state for the group's Epic member, `title` the shown
    /// game's; nothing asked yet.
    pub(crate) fn new(member: &LibraryGame, title: String, dev: bool) -> EpicInstall {
        let scope = member.get("epicImportScope").and_then(Value::as_object);
        let scoped = |k: &str| {
            scope
                .and_then(|s| s.get(k))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        EpicInstall {
            object_id: member.object_id().to_string(),
            scope: (scoped("connectionId"), scoped("userId")),
            title,
            cover: None,
            generation: 0,
            cancel: None,
            loading: false,
            starting: false,
            error: None,
            result: None,
            selected: None,
            select: Select::default(),
            path: String::new(),
            path_generation: 0,
            free: None,
            excluded_components: HashSet::new(),
            excluded_dlcs: HashSet::new(),
            selection_key: String::new(),
            extras_open: false,
            chevron: Tween::new(0.0, 150.0, ease),
            extras_scroll: gpui::ScrollHandle::new(),
            started: Instant::now(),
            anim: ModalAnim::opening(),
            dev,
        }
    }

    // ---- read access for another window's modal (Big Picture's) ----

    pub(crate) fn title(&self) -> &str {
        &self.title
    }
    pub(crate) fn loading(&self) -> bool {
        self.loading
    }
    pub(crate) fn starting(&self) -> bool {
        self.starting
    }
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub(crate) fn options(&self) -> &[InstallOption] {
        self.result.as_ref().map_or(&[], |r| &r.options)
    }
    pub(crate) fn connection_id(&self) -> Option<&str> {
        self.result
            .as_ref()
            .and_then(|r| r.connection_id.as_deref())
    }
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }
    pub(crate) fn path(&self) -> &str {
        &self.path
    }
    pub(crate) fn free(&self) -> Option<u64> {
        self.free
    }

    /// Selects a build (an index into the options, or none).
    pub(crate) fn select_option(&mut self, index: Option<usize>) {
        self.selected = index;
        self.sync_selection();
    }

    /// The selected build, without its components when it's installed.
    pub(crate) fn option_selected(&self) -> Option<InstallOption> {
        let option = self.result.as_ref()?.options.get(self.selected?)?.clone();
        Some(if option.installed {
            InstallOption {
                components: None,
                ..option
            }
        } else {
            option
        })
    }

    /// A new build resets the choice: every component off, every DLC on.
    pub(crate) fn sync_selection(&mut self) {
        let option = self.option_selected();
        let key = option
            .as_ref()
            .map(|o| format!("{}:{}", o.artifact_id, o.platform))
            .unwrap_or_default();
        if key != self.selection_key {
            self.selection_key = key;
            self.excluded_components = option
                .and_then(|o| o.components)
                .map(|c| c.into_iter().map(|c| c.id).collect())
                .unwrap_or_default();
            self.excluded_dlcs.clear();
        }
    }

    /// The extras of the selected build: (dlc, id, name, download size,
    /// installed, checked).
    pub(crate) fn extras(&self) -> Vec<(bool, String, String, u64, bool, bool)> {
        GamePage::epic_extras(self, self.option_selected().as_ref())
            .into_iter()
            .map(|x| (x.dlc, x.id, x.name, x.download_size, x.installed, x.checked))
            .collect()
    }

    /// `install.choice`: the selected build's download and disk sizes with
    /// the extras chosen.
    pub(crate) fn choice_sizes(&self) -> (Option<u64>, Option<u64>) {
        let option = self.option_selected();
        let choice = hydra_epic::service::install_choice(
            option.as_ref(),
            &self.excluded_components,
            &self.excluded_dlcs,
        );
        (choice.download_size, choice.disk_size)
    }

    pub(crate) fn toggle_extra(&mut self, dlc: bool, id: &str, checked: bool) {
        let set = if dlc {
            &mut self.excluded_dlcs
        } else {
            &mut self.excluded_components
        };
        if checked {
            set.remove(id);
        } else {
            set.insert(id.to_string());
        }
    }

    pub(crate) fn set_all_extras(&mut self, checked: bool) {
        let option = self.option_selected();
        if checked {
            self.excluded_dlcs.clear();
            self.excluded_components.clear();
        } else if let Some(option) = option {
            self.excluded_dlcs = option
                .dlcs
                .iter()
                .flatten()
                .map(|d| d.artifact_id.clone())
                .collect();
            self.excluded_components = option
                .components
                .iter()
                .flatten()
                .map(|c| c.id.clone())
                .collect();
        }
    }

    /// The modal closes: a running request is cancelled and its answer
    /// dropped.
    pub(crate) fn cancel(&mut self) {
        self.generation += 1;
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
    }
}

/// Finds a window's [`EpicInstall`] from its host entity.
pub(crate) type EpicAccess<T> =
    Arc<dyn for<'a> Fn(&'a mut T) -> Option<&'a mut EpicInstall> + Send + Sync + 'static>;

/// An [`EpicAccess`] from a closure.
pub(crate) fn epic_access<T: 'static>(
    f: impl for<'a> Fn(&'a mut T) -> Option<&'a mut EpicInstall> + Send + Sync + 'static,
) -> EpicAccess<T> {
    Arc::new(f)
}

/// Asks for the install options (again on a retry), on a worker; the
/// answer lands through `access` on `host`. A test run never asks
/// (Legendary and the Epic API): "api-unavailable", unless the dev sample.
pub(crate) fn request_options<T: 'static>(
    e: &mut EpicInstall,
    host: gpui::WeakEntity<T>,
    access: EpicAccess<T>,
) {
    e.generation += 1;
    if let Some(cancel) = e.cancel.take() {
        cancel.cancel();
    }
    e.result = None;
    e.selected = None;
    e.error = None;
    e.starting = false;
    let generation = e.generation;
    let object_id = e.object_id.clone();
    if e.dev {
        let state = std::env::var("HYDRA_DEV_EPIC_INSTALL").unwrap_or_default();
        if state == "loading" {
            e.loading = true;
            return;
        }
        if state == "error" {
            e.error = Some("network".into());
            return;
        }
        let options = dev_options(&state).unwrap_or_default();
        if options.options.len() == 1 {
            e.selected = Some(0);
        }
        e.result = Some(options);
        return;
    }
    if hydra_core::test_mode::block("Epic install options (Legendary, the Epic API)") {
        e.loading = false;
        e.error = Some("api-unavailable".into());
        return;
    }
    let Some(managed) = epic_managed::managed() else {
        e.loading = false;
        e.error = Some("api-unavailable".into());
        return;
    };
    e.loading = true;
    let cancel = Cancel::new();
    e.cancel = Some(cancel.clone());
    let installation = managed.installation.clone();
    ui_thread::spawn(
        "epic-install-options",
        move || installation.get_options(&object_id, &cancel),
        move |options, cx| {
            let _ = host.update(cx, |host, cx| {
                let Some(e) = access(host) else { return };
                if e.generation != generation {
                    return;
                }
                e.loading = false;
                e.cancel = None;
                if options.options.len() == 1 {
                    e.selected = Some(0);
                }
                e.error = options.error.clone();
                e.result = Some(options);
                cx.notify();
            });
        },
    );
}

/// The folder and its free space, on a worker.
pub(crate) fn request_free_space<T: 'static>(
    e: &mut EpicInstall,
    path: String,
    host: gpui::WeakEntity<T>,
    access: EpicAccess<T>,
) {
    e.path_generation += 1;
    e.path = path.clone();
    e.free = None;
    if path.is_empty() {
        return;
    }
    if e.dev && std::env::var("HYDRA_DEV_EPIC_INSTALL").as_deref() == Ok("space") {
        e.free = Some(3_000_000_000);
        return;
    }
    let generation = e.path_generation;
    ui_thread::spawn(
        "epic-disk-space",
        move || {
            let mut folder = std::path::PathBuf::from(&path);
            while !folder.exists() {
                if !folder.pop() {
                    return None;
                }
            }
            fs2::available_space(&folder).ok()
        },
        move |free, cx| {
            let _ = host.update(cx, |host, cx| {
                if let Some(e) = access(host)
                    && e.path_generation == generation
                {
                    e.free = free;
                    cx.notify();
                }
            });
        },
    );
}

/// Starts the Epic download (Add to queue while a download runs), on a
/// worker; `on_started` runs on the host when it worked. A test run never
/// starts it.
pub(crate) fn start_download<T: 'static>(
    e: &mut EpicInstall,
    add_to_queue_only: bool,
    host: gpui::WeakEntity<T>,
    access: EpicAccess<T>,
    on_started: impl FnOnce(&mut T, &mut Context<T>) + Send + 'static,
    on_failed: impl FnOnce(&mut T, &mut Context<T>) + Send + 'static,
) {
    let Some(option) = e.option_selected() else {
        return;
    };
    let Some(connection_id) = e.result.as_ref().and_then(|r| r.connection_id.clone()) else {
        return;
    };
    if e.path.trim().is_empty() || e.starting {
        return;
    }
    let choice = hydra_epic::service::install_choice(
        Some(&option),
        &e.excluded_components,
        &e.excluded_dlcs,
    );
    let payload = StartPayload {
        preparation_id: option.preparation_id.clone(),
        epic_object_id: e.object_id.clone(),
        connection_id,
        artifact_id: option.artifact_id.clone(),
        platform: option.platform.clone(),
        download_path: e.path.trim().to_string(),
        add_to_queue_only,
        components: choice.components,
        dlcs: (!choice.dlcs.is_empty()).then_some(choice.dlcs),
    };
    e.starting = true;
    e.error = None;
    let generation = e.generation;
    if e.dev {
        log::info!("[epic] dev install modal: would start {payload:?}");
        e.starting = false;
        return;
    }
    if hydra_core::test_mode::block("Epic game download start") {
        e.starting = false;
        return;
    }
    let Some(managed) = epic_managed::managed() else {
        e.starting = false;
        e.error = Some("api-unavailable".into());
        return;
    };
    let downloads = managed.downloads.clone();
    ui_thread::spawn(
        "epic-install-start",
        move || downloads.start(&payload),
        move |result, cx| {
            let _ = host.update(cx, |host, cx| {
                let started = {
                    let Some(e) = access(host) else { return };
                    if e.generation != generation {
                        return;
                    }
                    e.starting = false;
                    match result {
                        Ok(()) => true,
                        Err(error) => {
                            e.error = Some(error);
                            false
                        }
                    }
                };
                if started {
                    on_started(host, cx);
                } else {
                    on_failed(host, cx);
                }
                cx.notify();
            });
        },
    );
}

/// One DLC or component row.
#[derive(Clone)]
struct Extra {
    dlc: bool,
    id: String,
    name: String,
    download_size: u64,
    installed: bool,
    checked: bool,
}

/// The group's active Epic import.
pub(crate) fn epic_member(members: &[LibraryGame]) -> Option<&LibraryGame> {
    members
        .iter()
        .filter(|g| !g.flag("isDeleted"))
        .find(|g| g.shop() == "epic" && g.get("hasActiveEpicImport") == Some(&Value::Bool(true)))
}

/// Installs are available: the managed services run and this platform can
/// install.
pub(crate) fn installation_available() -> bool {
    epic_managed::managed().is_some()
        && hydra_epic::legendary::managed_installation_support().is_none()
        && epic::state().is_some_and(|s| s.reason.is_none())
}

/// The member was imported through the current Epic link (the same Hydra
/// user and connection).
pub(crate) fn in_current_scope(game: &LibraryGame) -> bool {
    let Some(state) = epic::state() else {
        return false;
    };
    let scope = game.get("epicImportScope").and_then(Value::as_object);
    let field = |key: &str| scope.and_then(|s| s.get(key)).and_then(Value::as_str);
    scope.is_some()
        && state.confirmed
        && state.reason.is_none()
        && state.connected().is_some_and(|c| {
            field("userId") == state.hydra_user_id.as_deref()
                && field("connectionId") == Some(c.connection_id.as_str())
        })
}

/// A managed Epic error's message key (with its namespace).
pub(crate) fn managed_error_key(error: &str) -> String {
    let game = |key: &str| format!("game_details.{key}");
    match error {
        "compatibility-runtime-unavailable" => game("epic_compatibility_runtime_unavailable"),
        "compatibility-runtime-download-failed" => {
            game("epic_compatibility_runtime_download_failed")
        }
        "compatibility-prefix-invalid" => game("epic_compatibility_prefix_invalid"),
        "compatibility-prefix-busy" => game("epic_compatibility_prefix_busy"),
        "compatibility-launch-failed" => game("epic_compatibility_launch_failed"),
        "unsupported-platform" | "unsupported-architecture" => {
            game("epic_install_platform_unsupported")
        }
        _ if is_connection_error(error) => format!(
            "settings.{}",
            hydra_core::integrations::epic_error_key(error)
        ),
        "save-path-required" => game("epic_save_path_required"),
        "save-conflict" => game("epic_save_status_conflict"),
        "prerequisites-required" => game("epic_prerequisites_required"),
        "update-required" => game("epic_update_required"),
        "invalid-selection" => game("epic_selection_invalid"),
        "insufficient-space" => game("epic_not_enough_space"),
        "external-launcher-required" => game("epic_external_launcher_required"),
        "saves-unsupported" | "not-installable" => game("epic_save_status_unavailable"),
        _ => game("epic_managed_error_generic"),
    }
}

/// Errors of the Epic connection (their messages are the settings').
fn is_connection_error(error: &str) -> bool {
    matches!(
        error,
        "hydra-auth-required"
            | "unsupported-platform"
            | "unsupported-architecture"
            | "legendary-missing"
            | "legendary-unavailable"
            | "api-unavailable"
            | "network"
            | "different-account"
            | "stale-connection"
            | "invalid-response"
            | "auth-failed"
            | "timeout"
            | "session-expired"
            | "oauth-client-mismatch"
    )
}

/// The sample options of `HYDRA_DEV_EPIC_INSTALL`.
fn dev_options(state: &str) -> Option<InstallOptions> {
    let dlc = |id: &str, name: &str, size: u64, installed: bool| OptionDlc {
        artifact_id: id.into(),
        name: name.into(),
        download_size_in_bytes: size,
        disk_size_in_bytes: size * 2,
        installed,
    };
    let component = |id: &str, name: &str, size: u64| OptionComponent {
        id: id.into(),
        name: name.into(),
        download_size_in_bytes: size,
        disk_size_in_bytes: size * 2,
    };
    let option = |artifact: &str, platform: &str| InstallOption {
        preparation_id: None,
        artifact_id: artifact.into(),
        platform: platform.into(),
        download_size_in_bytes: Some(24_700_000_000),
        disk_size_in_bytes: Some(41_200_000_000),
        supports_cloud_saves: true,
        installed: false,
        published_version: Some("1.0.4".into()),
        installed_version: None,
        components: None,
        required_download_size_in_bytes: None,
        required_disk_size_in_bytes: None,
        dlcs: None,
    };
    let mut options = vec![option("Fixture", "Windows")];
    match state {
        "extras" => {
            options[0].components = Some(vec![
                component("hd", "High resolution textures", 8_400_000_000),
                component("voice-ja", "Japanese voice pack", 2_100_000_000),
            ]);
            options[0].required_download_size_in_bytes = Some(14_200_000_000);
            options[0].required_disk_size_in_bytes = Some(30_800_000_000);
            options[0].dlcs = Some(vec![
                dlc(
                    "dlc1",
                    "Season Pass: The Very Long Expansion Name That Doesn't Fit",
                    5_300_000_000,
                    false,
                ),
                dlc("dlc2", "Soundtrack", 600_000_000, true),
                dlc("dlc3", "Artbook", 120_000_000, false),
                dlc("dlc4", "Bonus Mission Pack", 900_000_000, false),
                dlc("dlc5", "Costume Bundle", 50_000_000, false),
            ]);
        }
        "options" => options.push(option("FixtureBeta", "Windows")),
        "space" => {}
        _ => return None,
    }
    Some(InstallOptions {
        connection_id: Some("dev".into()),
        options,
        error: None,
    })
}

impl GamePage {
    /// The repacks modal's Epic row shows: the group's Epic import in the
    /// current link, while installs are available, no source filter is set
    /// and `term` matches "epic games" or the title. Gives the title to show.
    pub(crate) fn epic_option(&self, term: &str, no_source_filter: bool) -> Option<SharedString> {
        if !no_source_filter {
            return None;
        }
        let dev = std::env::var_os("HYDRA_DEV_EPIC_INSTALL").is_some();
        let title = if dev {
            self.title.to_string()
        } else {
            let entry = self.entry.as_ref()?;
            let member = epic_member(&entry.members)?;
            if !installation_available() || !in_current_scope(member) {
                return None;
            }
            // the group's title, else the Epic member's
            entry
                .game
                .str("title")
                .unwrap_or(member.title())
                .to_string()
        };
        let matches =
            term.is_empty() || "epic games".contains(term) || title.to_lowercase().contains(term);
        matches.then(|| title.into())
    }

    /// The Epic row's click: the install modal for the group's Epic member.
    pub(crate) fn open_epic_install(&mut self, cx: &mut Context<Self>) {
        let dev = std::env::var("HYDRA_DEV_EPIC_INSTALL").ok();
        let (member, presentation) = match &self.entry {
            Some(entry) => (
                epic_member(&entry.members).cloned(),
                Some(entry.game.clone()),
            ),
            None => (None, None),
        };
        let member = match (member, &dev) {
            (Some(member), _) => member,
            (None, Some(_)) => {
                let mut game = serde_json::Map::new();
                game.insert("objectId".into(), Value::from(self.route.object_id.clone()));
                game.insert("title".into(), Value::from(self.title.to_string()));
                LibraryGame(game.into())
            }
            (None, None) => return,
        };
        // the group's shown game, else the member: the title and the cover
        let shown = presentation.as_ref().unwrap_or(&member);
        let path = app::preferences()
            .get("downloadsPath")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .unwrap_or_else(super::default_downloads_path);
        self.download.epic = Some(EpicInstall::new(
            &member,
            shown.title().to_string(),
            dev.is_some(),
        ));
        self.load_epic_cover(shown, cx);
        self.set_epic_path(path, cx);
        self.retry_epic_options(cx);
    }

    /// The cover: custom cover, cover, library, custom icon, icon, the first
    /// one that loads.
    fn load_epic_cover(&mut self, game: &LibraryGame, cx: &mut Context<Self>) {
        let mut sources: Vec<String> = Vec::new();
        for key in [
            "customCoverImageUrl",
            "coverImageUrl",
            "libraryImageUrl",
            "customIconUrl",
            "iconUrl",
        ] {
            if let Some(source) = game.str(key).map(str::trim).filter(|s| !s.is_empty())
                && !sources.iter().any(|s| s == source)
            {
                sources.push(source.to_string());
            }
        }
        if sources.is_empty() {
            return;
        }
        let weak = cx.entity().downgrade();
        let object_id = self.download.epic.as_ref().map(|e| e.object_id.clone());
        app::loader().run(move |http| {
            let image = sources.iter().find_map(|url| {
                let source: hydra_media::images::Source = if url.starts_with("http") {
                    url.clone().into()
                } else {
                    std::path::PathBuf::from(url.strip_prefix("local:").unwrap_or(url)).into()
                };
                let img = hydra_media::images::fetch(http, &source)
                    .and_then(|bytes| hydra_media::images::open_bytes(&bytes))?;
                // 56px wide, 2x for HiDPI
                let img = if img.width() > 112 {
                    hydra_anim::resize::resize(
                        &img,
                        112,
                        u32::MAX,
                        image::imageops::FilterType::CatmullRom,
                    )
                } else {
                    img
                };
                Some(crate::images::render_image(img.to_rgba8()))
            });
            let Some(image) = image else { return };
            ui_thread::invoke(move |cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(e) = page.download.epic.as_mut()
                        && Some(&e.object_id) == object_id.as_ref()
                    {
                        e.cover = Some(image);
                        cx.notify();
                    }
                });
            });
        });
    }

    pub(crate) fn epic_connection_changed(&mut self, cx: &mut Context<Self>) {
        if self.download.epic.is_some() {
            self.retry_epic_options(cx);
        }
    }

    /// Retry: the install options again.
    fn retry_epic_options(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.download.epic.as_mut() else {
            return;
        };
        request_options(e, cx.entity().downgrade(), Self::epic_state());
        cx.notify();
    }

    /// The main window's [`EpicAccess`].
    fn epic_state() -> EpicAccess<GamePage> {
        epic_access(|page: &mut GamePage| page.download.epic.as_mut())
    }

    /// The folder and its free space.
    fn set_epic_path(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(e) = self.download.epic.as_mut() else {
            return;
        };
        request_free_space(e, path, cx.entity().downgrade(), Self::epic_state());
    }

    pub(crate) fn close_epic_install(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.download.epic.as_mut() {
            if e.starting {
                crate::services::download_indicator::cancel(cx);
            }
            e.cancel();
            e.select.close();
            e.anim.close();
        }
        cx.notify();
    }

    /// The selected build, without its components when it's installed.
    fn epic_option_selected(e: &EpicInstall) -> Option<InstallOption> {
        e.option_selected()
    }

    /// A new build resets the choice: every component off, every DLC on.
    fn sync_epic_selection(e: &mut EpicInstall) {
        e.sync_selection();
    }

    fn epic_extras(e: &EpicInstall, option: Option<&InstallOption>) -> Vec<Extra> {
        let Some(option) = option else {
            return Vec::new();
        };
        let dlcs = option.dlcs.iter().flatten().map(|dlc| Extra {
            dlc: true,
            id: dlc.artifact_id.clone(),
            name: dlc.name.clone(),
            download_size: dlc.download_size_in_bytes,
            installed: dlc.installed,
            checked: dlc.installed || !e.excluded_dlcs.contains(&dlc.artifact_id),
        });
        let components = option.components.iter().flatten().map(|c| Extra {
            dlc: false,
            id: c.id.clone(),
            name: c.name.clone(),
            download_size: c.download_size_in_bytes,
            installed: false,
            checked: !e.excluded_components.contains(&c.id),
        });
        dlcs.chain(components).collect()
    }

    /// Starts the Epic download (Add to queue while a download runs).
    fn start_epic_install(&mut self, add_to_queue_only: bool, cx: &mut Context<Self>) {
        let from = self.download.epic_button.get();
        let icon_url = self.flight_icon_url();
        let Some(e) = self.download.epic.as_mut() else {
            return;
        };
        let was_starting = e.starting;
        start_download(
            e,
            add_to_queue_only,
            cx.entity().downgrade(),
            Self::epic_state(),
            // once started: fly to Downloads, close both modals
            move |page, cx| {
                crate::services::download_indicator::launch(from, icon_url, false, cx);
                page.close_epic_install(cx);
                page.close_repacks(cx);
            },
            |_, cx| crate::services::download_indicator::cancel(cx),
        );
        if !was_starting && e.starting {
            crate::services::download_indicator::begin(cx);
        }
        cx.notify();
    }

    /// The Epic install modal.
    pub(crate) fn render_epic_install(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self
            .download
            .epic
            .as_ref()
            .is_some_and(|e| e.anim.done(now))
        {
            self.download.epic = None;
        }
        let active = downloads::has_active_download(cx);
        // the group's Epic member left the current link: the modal goes
        if let Some(e) = self.download.epic.as_ref()
            && !e.dev
            && !e.anim.closing
        {
            let still = self
                .entry
                .as_ref()
                .and_then(|entry| epic_member(&entry.members))
                .is_some_and(|m| {
                    let scope = m.get("epicImportScope").and_then(Value::as_object);
                    let f = |k: &str| {
                        scope
                            .and_then(|s| s.get(k))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    };
                    m.object_id() == e.object_id && (f("connectionId"), f("userId")) == e.scope
                });
            if !still {
                self.close_epic_install(cx);
            }
        }
        let e = self.download.epic.as_mut()?;
        Self::sync_epic_selection(e);
        let option = Self::epic_option_selected(e);
        let choice = hydra_epic::service::install_choice(
            option.as_ref(),
            &e.excluded_components,
            &e.excluded_dlcs,
        );
        let extras = Self::epic_extras(e, option.as_ref());
        let pending: Vec<&Extra> = extras.iter().filter(|x| !x.installed).collect();
        let (selected_count, total) = (pending.iter().filter(|x| x.checked).count(), pending.len());
        let selected_bytes: u64 = pending
            .iter()
            .filter(|x| x.checked)
            .map(|x| x.download_size)
            .sum();
        let external = e.error.as_deref() == Some("external-launcher-required");
        let insufficient = e
            .free
            .zip(choice.disk_size)
            .is_some_and(|(free, need)| free < need);
        let disabled = external
            || e.loading
            || e.starting
            || option.is_none()
            || e.result
                .as_ref()
                .and_then(|r| r.connection_id.as_ref())
                .is_none()
            || e.path.is_empty();
        let bytes = |n: u64| crate::data::format_bytes(n as f64);
        let (loading, starting, started, extras_open) =
            (e.loading, e.starting, e.started, e.extras_open);
        let chevron_t = e.chevron.value(now);
        let path = e.path.clone();

        // the summary: the cover, the title, the sizes
        let strong = |key: &str, size: Option<u64>| {
            let text = tr(key)
                .replace("<strong>", "<0>")
                .replace("</strong>", "</0>");
            let size = size.map(bytes).unwrap_or_else(|| "—".into());
            let text = text.replace("{{size}}", &size);
            div()
                .flex()
                .justify_end()
                .child(app::trans_part(&text, 0))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(app::trans_part(&text, 1)),
                )
                .child(app::trans_part(&text, 2))
        };
        let sizes = (!external).then(|| {
            div()
                .ml_auto()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(4.))
                .text_size(px(theme::SMALL_SIZE))
                .map(|d| {
                    if loading {
                        d.child(crate::components::skeleton::skeleton(
                            Some(100.),
                            14.,
                            4.,
                            started,
                            hex(0x2a2a2a).into(),
                        ))
                        .child(crate::components::skeleton::skeleton(
                            Some(150.),
                            14.,
                            4.,
                            started,
                            hex(0x2a2a2a).into(),
                        ))
                    } else {
                        d.child(strong("game_details.download_size", choice.download_size))
                            .child(strong(
                                "game_details.required_storage_space",
                                choice.disk_size,
                            ))
                    }
                })
        });
        let summary = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .py(px(8.))
            .px(px(12.))
            .rounded(px(8.))
            .bg(white(0.04))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(56.))
                    .h(px(56. * 4. / 3.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(hex(theme::DARK_BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match e.cover.clone() {
                        Some(image) => d.child(crate::components::cover::cover_rounded(image, 4.0)),
                        None => d.child(
                            svg()
                                .path(icon("image-24"))
                                .size(px(24.))
                                .text_color(hex(theme::BODY)),
                        ),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .child(e.title.clone()),
            )
            .children(sizes);

        let mut body = div()
            .w(px(568.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(summary);

        // the build select (more than one build)
        if !external
            && let Some(result) = e.result.as_ref()
            && result.options.len() > 1
        {
            let mut options = vec![SelectOption::new("", tr("game_details.epic_select_build"))];
            options.extend(result.options.iter().enumerate().map(|(i, o)| {
                SelectOption::new(i.to_string(), format!("{} ({})", o.artifact_id, o.platform))
            }));
            let value = e.selected.map(|i| i.to_string()).unwrap_or_default();
            let field = e.select.render_with(
                "epic-install-build",
                &options,
                &value,
                false,
                crate::components::select::SelectLook {
                    fit_content: true,
                    disabled: e.starting,
                },
                window,
                cx,
                |page: &mut GamePage| &mut page.download.epic.as_mut().expect("epic modal").select,
                |page, value, _, cx| {
                    if let Some(e) = page.download.epic.as_mut()
                        && !e.starting
                    {
                        e.selected = value.parse().ok();
                    }
                    cx.notify();
                },
            );
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("game_details.epic_install_build")),
                    )
                    .child(field),
            );
        }

        // the extras: the DLCs and components
        let e = self.download.epic.as_ref()?;
        if !external && !extras.is_empty() {
            let header = div()
                .id("epic-extras-header")
                .flex()
                .items_center()
                .gap(px(12.))
                .w_full()
                .min_h(px(56.))
                .py(px(12.))
                .px(px(16.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|s| s.bg(white(0.04)))
                .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                    if let Some(e) = page.download.epic.as_mut() {
                        e.extras_open = !e.extras_open;
                        e.chevron
                            .set(if e.extras_open { 1.0 } else { 0.0 }, Instant::now());
                    }
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .flex_col()
                        .gap(px(2.))
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.epic_extras_title")),
                        )
                        .child(summary_text(app::tr_with(
                            "game_details.epic_extras_selected",
                            &[
                                ("selected", selected_count.to_string().into()),
                                ("total", total.to_string().into()),
                            ],
                        ))),
                )
                .when(selected_count > 0, |d| {
                    d.child(summary_text(format!("+{}", bytes(selected_bytes)).into()))
                })
                .child(
                    svg()
                        .path(icon("chevron-down"))
                        .size(px(16.))
                        .flex_none()
                        .text_color(hex(theme::BODY))
                        .with_transformation(gpui::Transformation::rotate(gpui::radians(
                            std::f32::consts::PI * chevron_t,
                        ))),
                );
            let mut extras_box = div()
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .child(header);
            if extras_open {
                let all = (total > 0).then(|| {
                    let all_checked = selected_count == total;
                    let indeterminate = selected_count > 0 && selected_count < total;
                    let group = SharedString::from("epic-extras-all");
                    extra_row("epic-extras-all", !starting)
                        .gap(px(8.))
                        .group(group.clone())
                        .when(!starting, |d| {
                            d.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                page.set_all_epic_extras(!all_checked);
                                cx.notify();
                            }))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(8.))
                                .when(starting, |d| d.opacity(theme::DISABLED_OPACITY))
                                .child(if indeterminate {
                                    check_box_indeterminate()
                                } else {
                                    check_box(all_checked, starting, group)
                                })
                                .child(
                                    div()
                                        .text_color(hex(theme::BODY))
                                        .child(tr("game_details.epic_select_all")),
                                ),
                        )
                        .child(summary_text(format!("{selected_count}/{total}").into()))
                });
                let badge_w = text_width(&tr("game_details.epic_dlc_installed"), 11., window) + 16.;
                // the label's room: 568 - the borders, the panel's and row's
                // padding, the box and its gap
                let label_w = 568. - 2. - 16. - 16. - 20. - 8.;
                let rows = extras.iter().enumerate().map(|(i, extra)| {
                    let size = if extra.installed {
                        "—".to_string()
                    } else {
                        bytes(extra.download_size)
                    };
                    let room = label_w
                        - 8.
                        - text_width(&size, theme::HINT_SIZE, window)
                        - if extra.installed { badge_w + 8. } else { 0. };
                    let truncated = text_width(&extra.name, theme::BODY_SIZE, window) > room;
                    let disabled = extra.installed || starting;
                    let group = SharedString::from(format!("epic-extra-{i}"));
                    let tip = format!(
                        "{} · {}",
                        extra.name,
                        app::tr_with(
                            "game_details.epic_selection_size",
                            &[("size", bytes(extra.download_size).into())]
                        )
                    );
                    let name = div()
                        .id(("epic-extra-name", i))
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(hex(theme::BODY))
                        .child(extra.name.clone());
                    let name = if truncated {
                        crate::components::tooltip::attach(
                            name,
                            format!("epic-extra-{i}"),
                            tip,
                            crate::components::tooltip::Place::Top,
                        )
                    } else {
                        name
                    };
                    let (dlc, id, checked) = (extra.dlc, extra.id.clone(), extra.checked);
                    extra_row(("epic-extra", i), !disabled)
                        .group(group.clone())
                        .when(!disabled, |d| {
                            d.on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                                page.toggle_epic_extra(dlc, &id, !checked);
                                cx.notify();
                            }))
                        })
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(8.))
                                .when(disabled, |d| d.opacity(theme::DISABLED_OPACITY))
                                .child(check_box(extra.checked, disabled, group))
                                .child(name)
                                .when(extra.installed, |d| {
                                    d.child(
                                        div()
                                            .flex_none()
                                            .py(px(2.))
                                            .px(px(8.))
                                            .rounded_full()
                                            .bg(white(0.08))
                                            .text_size(px(theme::TINY_SIZE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(hex(theme::BODY))
                                            .child(tr("game_details.epic_dlc_installed")),
                                    )
                                })
                                .child(
                                    div()
                                        .ml_auto()
                                        .flex_none()
                                        .text_size(px(theme::HINT_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(size),
                                ),
                        )
                        .into_any_element()
                });
                let rows: Vec<AnyElement> = rows.collect();
                // a fade while rows hide below
                let handle = &e.extras_scroll;
                let more = f32::from(handle.max_offset().y) - (-f32::from(handle.offset().y)) > 1.0;
                let list = div()
                    .relative()
                    .child(
                        div()
                            .id("epic-extras-list")
                            .max_h(px(236.))
                            .overflow_y_scroll()
                            .track_scroll(handle)
                            .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
                            .children(rows),
                    )
                    .child(
                        div()
                            .id("epic-extras-fade")
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(32.))
                            .bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(
                                    theme::with_alpha(hex(theme::BACKGROUND), 0.0),
                                    0.,
                                ),
                                gpui::linear_color_stop(hex(theme::BACKGROUND), 1.),
                            ))
                            .opacity(if more { 1.0 } else { 0.0 })
                            .transitions(|t| t.opacity(millis(150).with_easing(ease))),
                    );
                extras_box = extras_box.child(
                    div()
                        .pt(px(4.))
                        .px(px(8.))
                        .pb(px(8.))
                        .border_t_1()
                        .border_color(theme::border())
                        .children(all)
                        .child(list),
                );
            }
            body = body.child(extras_box);
        }
        if !external && insufficient {
            body = body.child(
                div()
                    .text_color(hex(theme::WARNING))
                    .child(tr("game_details.epic_not_enough_space")),
            );
        }
        if !external {
            let hint = tr("game_details.select_folder_hint").to_string();
            let (before, link, after) = (
                app::trans_part(&hint, 0),
                app::trans_part(&hint, 1),
                app::trans_part(&hint, 2),
            );
            let current = path.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_color(hex(theme::BODY))
                            .child(tr("game_details.download_path")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(40.))
                                    .px(px(9.))
                                    .rounded(px(8.))
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(hex(theme::DARK_BACKGROUND))
                                    .opacity(theme::DISABLED_OPACITY)
                                    .flex()
                                    .items_center()
                                    .text_size(px(theme::BUTTON_SIZE))
                                    .text_color(hex(0xdadbe1))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(path),
                            )
                            .child(
                                button("epic-install-path", ButtonTheme::Outline)
                                    .disabled(starting)
                                    .label(tr("game_details.change"))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        let current = current.clone();
                                        let weak = cx.entity().downgrade();
                                        ui_thread::spawn(
                                            "pick-folder",
                                            move || {
                                                crate::services::file_dialog::FileDialog::new()
                                                    .set_directory(&current)
                                                    .pick_folder()
                                            },
                                            move |picked, cx| {
                                                if let Some(folder) = picked {
                                                    let _ = weak.update(cx, |page, cx| {
                                                        page.set_epic_path(
                                                            folder.to_string_lossy().into_owned(),
                                                            cx,
                                                        );
                                                        cx.notify();
                                                    });
                                                }
                                            },
                                        );
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(before)
                            .child(
                                div()
                                    .id("epic-install-settings-link")
                                    .text_color(hex(0xc0c1c7))
                                    .hover(|s| s.underline())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                        page.close_epic_install(cx);
                                        page.close_repacks(cx);
                                        crate::shell::navigate("/settings", cx);
                                    }))
                                    .child(link),
                            )
                            .child(after),
                    ),
            );
        }
        if let Some(error) = e.error.clone() {
            let key = managed_error_key(&error);
            body = body.child(div().text_color(hex(theme::BODY)).child(tr(&key)));
            if !external {
                body =
                    body.child(
                        button("epic-install-retry", ButtonTheme::Outline)
                            .disabled(loading || starting)
                            .label(tr("game_details.epic_retry"))
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                page.retry_epic_options(cx)
                            }))
                            .w_full(),
                    );
                if key.starts_with("settings.") {
                    body = body.child(
                        button("epic-install-integrations", ButtonTheme::Outline)
                            .label(tr("settings.integrations"))
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                page.close_epic_install(cx);
                                page.close_repacks(cx);
                                crate::shell::navigate("/settings?tab=integrations", cx);
                            }))
                            .w_full(),
                    );
                }
            }
        }
        body =
            body.child(super::download_flow::track_bounds(
                super::torrent_step::download_button(
                    "epic-install-submit",
                    starting && !external,
                    active && !external,
                    now,
                )
                .disabled(disabled)
                .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
                    page.start_epic_install(active, cx)
                }))
                .w_full(),
                &self.download.epic_button,
            ));
        let free = (!external).then_some(e.free).flatten().map(|free| {
            app::tr_with(
                "game_details.space_left_on_disk",
                &[("space", bytes(free).into())],
            )
        });
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "epic-install-modal",
            ModalSpec {
                title: tr("game_details.download_settings"),
                description: free,
                large: false,
                no_padding: false,
                count: None,
            },
            &e.anim,
            now,
            body.into_any_element(),
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_epic_install(cx));
            },
        ))
    }

    fn toggle_epic_extra(&mut self, dlc: bool, id: &str, checked: bool) {
        if let Some(e) = self.download.epic.as_mut() {
            e.toggle_extra(dlc, id, checked);
        }
    }

    fn set_all_epic_extras(&mut self, checked: bool) {
        if let Some(e) = self.download.epic.as_mut() {
            e.set_all_extras(checked);
        }
    }
}

/// An extra's row and the "all" row: 44px, 8px sides, radius 4, a
/// white .04 hover unless disabled.
fn extra_row(id: impl Into<gpui::ElementId>, enabled: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .min_h(px(44.))
        .px(px(8.))
        .rounded(px(4.))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(white(0.04))))
}

/// The extras' summary: 13px, subtle, one line.
fn summary_text(text: SharedString) -> gpui::Div {
    div()
        .flex_none()
        .text_size(px(theme::HINT_SIZE))
        .text_color(hex(theme::SUBTLE))
        .whitespace_nowrap()
        .child(text)
}

fn text_width(text: &str, size: f32, window: &mut Window) -> f32 {
    let run = window.text_style().to_run(text.len());
    let shaped =
        window
            .text_system()
            .shape_line(SharedString::from(text.to_string()), px(size), &[run]);
    f32::from(shaped.width)
}
