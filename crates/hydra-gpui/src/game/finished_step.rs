//! The hero's finished-download step: a finished download without an
//! executable shows Extract / Install / Select executable (or their busy
//! states) where the hero would otherwise offer Download.
//!
//! The installer and folder checks run on a worker per download folder;
//! renders read the answers here and the windows refresh when they land.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{Context, IntoElement, StatefulInteractiveElement, Styled};
use hydra_core::library::LibraryGame;
use hydra_core::repacks::Downloader;
use serde_json::Value;

use super::GamePage;
use super::widgets::outline_button;
use crate::app::tr;
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Checking,
    Extracting,
    Extract,
    Installing,
    Install,
    SelectExecutable,
}

/// (has an installer, the download folder exists) for a folder key.
type Answer = (bool, bool);

thread_local! {
    /// game id → (the folder key, the answer; None while it runs)
    static CHECKS: RefCell<HashMap<String, (String, Option<Answer>)>> = RefCell::new(HashMap::new());
    /// The recheck's key per game: the recheck of a launched installer runs
    /// once per state
    static RECHECKS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

fn flag(map: &serde_json::Map<String, Value>, key: &str) -> bool {
    map.get(key).and_then(Value::as_bool) == Some(true)
}

/// The download is still an archive to extract.
fn is_unextracted_archive(download: &serde_json::Map<String, Value>) -> bool {
    let folder = download
        .get("folderName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    !folder.is_empty()
        && hydra_archive::FILE_EXTENSIONS_TO_EXTRACT
            .iter()
            .any(|ext| folder.ends_with(ext))
}

/// A PS4 game whose download is a PKG.
pub(crate) fn is_unextracted_ps4_pkg(
    member: &LibraryGame,
    download: &serde_json::Map<String, Value>,
) -> bool {
    hydra_emulators::known::platform_to_system(member.str("platform")) == Some("ps4")
        && download
            .get("folderName")
            .and_then(Value::as_str)
            .is_some_and(|f| f.to_lowercase().ends_with(".pkg"))
}

/// The download's folder and whether it is extracting: a new key checks
/// again.
fn folder_key(download: &serde_json::Map<String, Value>) -> String {
    format!(
        "{}:{}",
        download
            .get("folderName")
            .and_then(Value::as_str)
            .unwrap_or("undefined"),
        flag(download, "extracting")
    )
}

/// The answers for `member`'s download, starting the checks on a miss.
fn answer(member: &LibraryGame, download: &serde_json::Map<String, Value>) -> Option<Answer> {
    let id = member.id().to_string();
    let key = folder_key(download);
    let (shop, object_id) = (member.shop().to_string(), member.object_id().to_string());
    // a launched installer that lost track of its game is looked for again
    let has_executable = member.str("executablePath").is_some_and(|p| !p.is_empty());
    let recheck = flag(download, "installerLaunched")
        && !flag(download, "installerRunning")
        && !has_executable;
    let request = format!(
        "{key}:{}:{}:{has_executable}",
        flag(download, "installerLaunched"),
        flag(download, "installerRunning")
    );
    if recheck
        && RECHECKS.with(|r| r.borrow_mut().insert(id.clone(), request.clone())) != Some(request)
    {
        let handles = crate::services::installer::Handles::current();
        let (shop, object_id) = (shop.clone(), object_id.clone());
        crate::ui_thread::spawn(
            "recheck-installed-executable",
            move || {
                crate::services::installer::recheck_installed_executable(
                    &handles, &shop, &object_id,
                )
            },
            |_, _| {},
        );
    }
    if let Some((cached, answer)) = CHECKS.with(|c| c.borrow().get(&id).cloned())
        && cached == key
    {
        return answer;
    }
    CHECKS.with(|c| c.borrow_mut().insert(id.clone(), (key.clone(), None)));
    let handles = crate::services::installer::Handles::current();
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "finished-download-step",
        move || {
            let installer = crate::services::installer::has_installer(&handles, &shop, &object_id);
            // the download folder exists
            let folder = hydra_downloads::layout::get(&db, &id)
                .as_ref()
                .and_then(hydra_downloads::removal::folder_path)
                .is_some_and(|path| path.exists());
            (id, key, (installer, folder))
        },
        |(id, key, answer), cx| {
            CHECKS.with(|c| c.borrow_mut().insert(id, (key, Some(answer))));
            cx.refresh_windows();
        },
    );
    None
}

/// The download has an installer (Big Picture's download menu): false
/// while the check runs.
pub(crate) fn has_installer(member: &LibraryGame) -> bool {
    member
        .download()
        .and_then(|download| answer(member, download))
        .is_some_and(|(installer, _)| installer)
}

/// The step for the page's download member (None: no step, the hero shows
/// Play or Download).
pub(crate) fn step(member: &LibraryGame) -> Option<Step> {
    // a finished download, not an Epic install
    let download = member.download()?;
    if download.get("progress").and_then(Value::as_f64) != Some(1.0)
        || download.get("downloader").and_then(Value::as_i64) == Some(Downloader::Epic.number())
    {
        return None;
    }
    let answer = answer(member, download);
    // the download folder is gone
    if answer.is_some_and(|(_, folder)| !folder) {
        return None;
    }
    let has_installer = answer.is_some_and(|(installer, _)| installer);
    let step = if flag(download, "extracting") {
        Step::Extracting
    } else if member.str("executablePath").is_some_and(|p| !p.is_empty()) {
        // "play"
        return None;
    } else if member.shop() == "launchbox" {
        // "play" with discs; a PS4 game whose download is still its PKG
        // extracts; another classic without discs shows nothing
        let has_discs = member
            .get("discs")
            .and_then(Value::as_array)
            .is_some_and(|d| !d.is_empty());
        if has_discs || !is_unextracted_ps4_pkg(member, download) {
            return None;
        }
        Step::Extract
    } else if is_unextracted_archive(download) {
        Step::Extract
    } else if flag(download, "installerRunning") {
        Step::Installing
    } else if has_installer && !flag(download, "installerLaunched") {
        Step::Install
    } else {
        Step::SelectExecutable
    };
    // the select-executable slot waits while the checks run
    if step == Step::SelectExecutable && answer.is_none() {
        return Some(Step::Checking);
    }
    Some(step)
}

impl GamePage {
    /// The step's button.
    pub(crate) fn render_finished_step(
        &self,
        step: Step,
        member: &LibraryGame,
        border: gpui::Rgba,
        _cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let disabled = |b: gpui::Stateful<gpui::Div>| {
            b.opacity(theme::DISABLED_OPACITY)
                .cursor(gpui::CursorStyle::OperationNotAllowed)
                .into_any_element()
        };
        let (shop, object_id) = (member.shop().to_string(), member.object_id().to_string());
        match step {
            Step::Checking => disabled(outline_button(
                "hero-checking",
                None,
                Some(tr("downloads.checking_files")),
                border,
            )),
            Step::Extracting => disabled(outline_button(
                "hero-extracting",
                None,
                Some(tr("game_details.extracting")),
                border,
            )),
            Step::Installing => disabled(outline_button(
                "hero-installing",
                None,
                Some(tr("downloads.installing")),
                border,
            )),
            Step::Extract => outline_button(
                "hero-extract",
                Some("file-archive"),
                Some(tr("downloads.extract")),
                border,
            )
            .on_click(move |_, _, cx| {
                crate::services::downloads::extract(&format!("{shop}:{object_id}"));
                crate::shell::reload_library(cx);
            })
            .into_any_element(),
            // open the installer (a toast when it fails), then the library
            Step::Install => outline_button(
                "hero-install",
                Some("download"),
                Some(tr("game_details.install")),
                border,
            )
            .on_click(move |_, _, cx| crate::services::installer::open(&shop, &object_id, cx))
            .into_any_element(),
            Step::SelectExecutable => outline_button(
                "hero-select-executable",
                Some("file"),
                Some(tr("downloads.select_executable")),
                border,
            )
            .on_click(move |_, _, cx| {
                crate::services::installer::pick_executable(&shop, &object_id, cx)
            })
            .into_any_element(),
        }
    }
}
