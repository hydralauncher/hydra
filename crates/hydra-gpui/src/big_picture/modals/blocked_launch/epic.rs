//! A managed Epic launch that failed, in Big Picture: an update to install
//! or finish, saves Epic couldn't sync, a save folder it doesn't know, an
//! Epic session that expired. A save conflict goes to [`super::conflict`]. Whatever offers no way on is a
//! toast. Before a launch it asks which Wine prefix to use
//! ([`older_prefix`]).
//!
//! The main window's page decides the same way (`game::epic_launch_ui`).
//!
//! `HYDRA_BP_DEV_OPEN=blocked-epic-<conflict|update|resume|local|offline|signin|folder>`
//! opens that dialog on any game page (test mode only).

use std::cell::RefCell;
use std::time::Instant;

use gpui::{App, SharedString, Window};
use hydra_epic::cloud_saves::CloudSaveState;

use super::{conflict, redraw};
use crate::app::{tr, tr_with};
use crate::big_picture::components::exact;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::prefix_question;
use crate::big_picture::components::toast;
use crate::big_picture::components::tv_dialog::{
    Rows, Tone, TvButton, TvDialog, notice, paragraph,
};
use crate::big_picture::nav::{self, Handler};
use crate::game::epic_launch_ui::{can_retry_with_local_saves, connection_id};
use crate::services::epic_launch::{EpicLaunch, launch_error, launch_error_key};
use crate::services::epic_prefix::{self, Repair};
use crate::services::{epic_managed, games};

const CLOSE: &str = "blocked-launch-epic-close";
const OFFLINE: &str = "blocked-launch-epic-offline";
const LOCAL: &str = "blocked-launch-epic-local";
const SKIP: &str = "blocked-launch-epic-skip";
const UPDATE: &str = "blocked-launch-epic-update";
const CHOOSE: &str = "blocked-launch-epic-folder";
const PLAY: &str = "blocked-launch-epic-play";
const KEEP_PREFIX: &str = "blocked-launch-epic-prefix-keep";
const OLDER_PREFIX: &str = "blocked-launch-epic-prefix-older";

/// What the dialog says and offers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Question {
    /// `update-required`: Update, or play as it is.
    Update,
    /// `update-required` on a build whose update stopped half way.
    Resume,
    /// The error, and the ways to play without Epic's cloud saves.
    Retry {
        error: String,
        local_saves: bool,
        offline: bool,
    },
    /// The Epic session expired.
    SignIn { offline: bool },
    /// Epic doesn't know the game's save folder.
    Folder {
        automatic: bool,
        /// The folder the user chose, once saved.
        path: Option<String>,
        offline: bool,
        failed: bool,
    },
    /// The game can go back to the Wine prefix it used before.
    Prefix(Repair),
}

#[derive(Default)]
struct State {
    /// The Epic game that didn't start.
    object_id: Option<String>,
    options: EpicLaunch,
    /// The Epic link of that launch: another one drops the question.
    connection: Option<String>,
    question: Option<Question>,
    /// The question waits for its page.
    waiting: bool,
    motion: ModalMotion,
    /// A newer launch drops older answers.
    generation: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The question for a failure that isn't an update or a conflict, from the
/// save state read after it. `None`: nothing to offer.
fn question(code: &str, state: &CloudSaveState) -> Option<Question> {
    let offline = state.can_run_offline == Some(true);
    if code == "session-expired" {
        return Some(Question::SignIn { offline });
    }
    if code == "save-path-required" {
        return Some(Question::Folder {
            automatic: state.automatic_sync,
            path: None,
            offline,
            failed: false,
        });
    }
    let local_saves = can_retry_with_local_saves(Some(state));
    (local_saves || offline).then(|| Question::Retry {
        error: launch_error_key(code),
        local_saves,
        offline,
    })
}

/// A new launch: what the last one asked goes.
fn begin(object_id: &str, options: EpicLaunch) -> u64 {
    with(|s| {
        s.generation += 1;
        s.object_id = Some(object_id.to_string());
        s.options = options;
        s.connection = connection_id();
        s.question = None;
        s.waiting = false;
        s.motion.hide_now();
        s.generation
    })
}

/// The launch waits for the player to choose a Wine prefix, on the game's
/// page. Either answer starts the game.
pub(crate) fn older_prefix(
    object_id: &str,
    title: &str,
    options: EpicLaunch,
    repair: Repair,
    cx: &mut App,
) {
    begin(object_id, options);
    ask(Question::Prefix(repair), object_id, title, cx);
}

/// The answer to [`older_prefix`], then the launch it held.
fn answer_prefix(repair: &Repair, use_older: bool, cx: &mut App) {
    // a second press while the dialog closes
    let Some((object_id, options)) = with(|s| {
        s.motion
            .visible()
            .then(|| s.object_id.clone().map(|id| (id, s.options)))
            .flatten()
    }) else {
        return;
    };
    close(cx);
    epic_prefix::answer(&object_id, repair, use_older, cx);
    nav::audio::play(nav::audio::Cue::Launch);
    games::start_managed_epic(&object_id, options, None, cx);
}

fn prefix_answer(repair: &Repair, use_older: bool) -> Handler {
    let repair = repair.clone();
    Handler::new(move |_, cx| answer_prefix(&repair, use_older, cx))
}

/// A managed Epic launch failed while Big Picture is open: the game's page
/// and the question, or a toast.
pub(crate) fn failed(object_id: &str, title: &str, options: EpicLaunch, code: &str, cx: &mut App) {
    let code = launch_error(code).unwrap_or_default();
    let generation = begin(object_id, options);
    if code == "save-conflict" {
        open_conflict(object_id, title, cx);
        return;
    }
    if code == "update-required" {
        // the page's update check answers which version it is
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, _| root.pages.game.recheck_epic_update());
        }
        let resume = game_download(object_id)
            .is_some_and(|d| crate::game::epic_update_interrupted(Some(&d)));
        ask(
            if resume {
                Question::Resume
            } else {
                Question::Update
            },
            object_id,
            title,
            cx,
        );
        return;
    }
    let Some(managed) = epic_managed::managed() else {
        error_toast(code, cx);
        return;
    };
    let saves = managed.saves.clone();
    let (id, title) = (object_id.to_string(), title.to_string());
    let object_id = id.clone();
    crate::ui_thread::spawn(
        "bp-epic-launch-save-state",
        move || saves.get_state(&id),
        move |state, cx| {
            if with(|s| s.generation != generation || s.connection != connection_id()) {
                return;
            }
            if state.status == "conflict" {
                open_conflict(&object_id, &title, cx);
            } else if let Some(question) = question(code, &state) {
                ask(question, &object_id, &title, cx);
            } else {
                error_toast(code, cx);
            }
        },
    );
}

fn game_download(object_id: &str) -> Option<serde_json::Map<String, serde_json::Value>> {
    hydra_downloads::layout::get(&crate::app::db(), &hydra_db::keys::game("epic", object_id))
}

fn error_toast(code: &str, cx: &mut App) {
    toast::show_error(tr(&launch_error_key(code)), Default::default(), cx);
}

fn show_page(object_id: &str, title: &str, cx: &mut App) {
    crate::big_picture::open_page(
        &format!("/game/epic/{object_id}?title={}", crate::nav::encode(title)),
        cx,
    );
}

fn open_conflict(object_id: &str, title: &str, cx: &mut App) {
    conflict::open_epic(object_id);
    show_page(object_id, title, cx);
}

fn ask(question: Question, object_id: &str, title: &str, cx: &mut App) {
    with(|s| {
        s.question = Some(question);
        s.waiting = true;
    });
    show_page(object_id, title, cx);
}

/// The page shows another game: its question goes.
pub(in crate::big_picture) fn reset(shop: &str, object_id: &str) {
    with(|s| {
        if shop != "epic" || s.object_id.as_deref() != Some(object_id) {
            let generation = s.generation + 1;
            *s = State {
                generation,
                ..State::default()
            };
        }
    });
}

fn close(cx: &mut App) {
    with(|s| s.motion.set_visible(false, Instant::now()));
    redraw(cx);
}

/// Big Picture's folder browser; the pick becomes Epic's save folder.
fn choose_folder(cx: &mut App) {
    use crate::big_picture::modals::file_explorer::FileExplorerOptions;
    let options = FileExplorerOptions {
        title: tr("game_details.epic_save_folder"),
        initial_path: None,
        filters: Vec::new(),
        select_directory: true,
        select_file_and_directory: false,
        on_select: std::rc::Rc::new(|path: String, cx: &mut App| {
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, _| root.pages.game.picker_explorer.close());
            }
            save_folder(path);
            redraw(cx);
        }),
    };
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.pages.game.picker_explorer.open_large(options, cx)
        });
    }
}

fn save_folder(folder: String) {
    let Some((object_id, automatic, generation)) = with(|s| match &s.question {
        Some(Question::Folder { automatic, .. }) => {
            Some((s.object_id.clone()?, *automatic, s.generation))
        }
        _ => None,
    }) else {
        return;
    };
    let chosen = folder.clone();
    crate::ui_thread::spawn(
        "bp-epic-save-folder",
        move || {
            epic_managed::set_epic_cloud_save_settings(&object_id, automatic, Some(Some(folder)))
        },
        move |result, cx| {
            with(|s| {
                if s.generation == generation
                    && let Some(Question::Folder { path, failed, .. }) = &mut s.question
                {
                    *failed = result.is_err();
                    *path = result.is_ok().then_some(chosen);
                }
            });
            redraw(cx);
        },
    );
}

fn play(options: EpicLaunch, cx: &mut App) {
    let object_id = with(|s| s.object_id.clone());
    close(cx);
    if let Some(object_id) = object_id {
        nav::audio::play(nav::audio::Cue::Launch);
        games::play_with("epic", &object_id, options, cx);
    }
}

/// The dialog. `ready`: the page is loaded and focused, so a waiting
/// question can open over it. `version`: the update's, once known;
/// `checking`: the page still looks for it. `on_update` starts or resumes it.
pub(in crate::big_picture) fn render(
    ready: bool,
    version: Option<&str>,
    checking: bool,
    on_update: Handler,
    window: &mut Window,
) {
    let now = Instant::now();
    let (question, options) = {
        let shown = with(|s| {
            if s.question.is_some() && s.connection != connection_id() {
                s.waiting = false;
                s.motion.set_visible(false, now);
            }
            if s.waiting && ready {
                s.waiting = false;
                s.motion.set_visible(true, now);
            }
            s.motion
                .mounted(now)
                .then(|| s.question.clone().map(|q| (q, s.options)))
                .flatten()
        });
        let Some(shown) = shown else { return };
        shown
    };
    let mut on_close = Handler::new(|_, cx| close(cx));
    let mut back_label = "Close";
    let mut folders = None;
    let update = Handler::new(move |window, cx| {
        close(cx);
        (on_update.0)(window, cx);
    });
    let launch = |options: EpicLaunch| Handler::new(move |_, cx| play(options, cx));
    let close_button = TvButton::new(CLOSE, exact("Close")).on_click(on_close.clone());
    let offline_button =
        TvButton::new(OFFLINE, tr("game_details.epic_play_offline")).on_click(launch(EpicLaunch {
            offline: true,
            ..Default::default()
        }));
    let mut footer = vec![close_button];
    let mut ids = vec![CLOSE];
    let mut error = None;
    let title: SharedString;
    let text: SharedString;
    match question {
        Question::Update => {
            title = match version {
                Some(version) => tr_with(
                    "game_details.epic_update_available",
                    &[("version", version.to_string().into())],
                ),
                None => tr("game_details.epic_update"),
            };
            text = tr("game_details.epic_update_required");
            footer.push(
                TvButton::new(SKIP, tr("game_details.epic_play_without_update"))
                    .icon("play-fill")
                    .on_click(launch(EpicLaunch {
                        skip_update_check: true,
                        ..Default::default()
                    })),
            );
            footer.push(
                TvButton::new(UPDATE, tr("game_details.epic_update"))
                    .icon("download-simple")
                    // nothing can start before the check has an answer
                    .loading(checking)
                    .on_click(update),
            );
            ids.extend([SKIP, UPDATE]);
        }
        Question::Resume => {
            title = tr("game_details.epic_update_resume");
            text = exact("The last update stopped before it finished. Resume it to play.");
            footer.push(
                TvButton::new(UPDATE, tr("game_details.epic_update_resume"))
                    .icon("download-simple")
                    .on_click(update),
            );
            ids.push(UPDATE);
        }
        Question::Retry {
            error: key,
            local_saves,
            offline,
        } => {
            error = Some(tr(&key));
            (title, text) = if local_saves {
                (
                    tr("game_details.epic_play_local_saves"),
                    tr("game_details.epic_play_local_saves_description"),
                )
            } else {
                (
                    tr("game_details.epic_play_offline_title"),
                    tr("game_details.epic_play_offline_description"),
                )
            };
            if offline {
                footer.push(offline_button);
                ids.push(OFFLINE);
            }
            if local_saves {
                footer.push(
                    TvButton::new(LOCAL, tr("game_details.epic_play_local_saves"))
                        .icon("play-fill")
                        .on_click(launch(EpicLaunch {
                            local_once: true,
                            offline: false,
                            skip_update_check: options.skip_update_check,
                        })),
                );
                ids.push(LOCAL);
            }
        }
        Question::SignIn { offline } => {
            title = tr("settings.epic_status_reconnect_required");
            let mut lines = vec![
                tr("settings.epic_reconnect_description").to_string(),
                exact("To sign in, leave Big Picture and open Settings > Integrations.")
                    .to_string(),
            ];
            if offline {
                lines.push(exact("Until then, you can play in Epic's offline mode.").to_string());
                footer.push(offline_button);
                ids.push(OFFLINE);
            }
            text = lines.join("\n").into();
        }
        Question::Folder {
            path,
            offline,
            failed,
            ..
        } => {
            title = tr("game_details.epic_save_folder");
            error = failed.then(|| tr("game_details.epic_managed_error_generic"));
            let intro = exact("Epic needs to know where this game keeps its saves.");
            text = match &path {
                Some(path) => format!("{intro}\n{path}").into(),
                None => intro,
            };
            if offline && path.is_none() {
                footer.push(offline_button);
                ids.push(OFFLINE);
            }
            footer.push(
                TvButton::new(CHOOSE, tr("game_details.epic_save_select_path"))
                    .icon("folder-open")
                    .on_click(Handler::new(|_, cx| choose_folder(cx))),
            );
            ids.push(CHOOSE);
            if path.is_some() {
                footer.push(
                    TvButton::new(PLAY, exact("Launch Game"))
                        .icon("play-fill")
                        .steal_focus()
                        .on_click(launch(EpicLaunch {
                            skip_update_check: options.skip_update_check,
                            ..Default::default()
                        })),
                );
                ids.push(PLAY);
            }
        }
        Question::Prefix(repair) => {
            title = tr("game_details.epic_prefix_title");
            text = SharedString::default();
            // B keeps the folder too
            on_close = prefix_answer(&repair, false);
            back_label = prefix_question::KEEP;
            footer = prefix_question::buttons((KEEP_PREFIX, OLDER_PREFIX), |use_older| {
                prefix_answer(&repair, use_older)
            });
            ids = vec![KEEP_PREFIX, OLDER_PREFIX];
            folders = Some(repair);
        }
    }
    // the way on is last; without one, Close. The prefix question starts on
    // the button that changes nothing.
    let focus = if folders.is_some() {
        ids[0]
    } else {
        ids[ids.len() - 1]
    };
    let motion = with(|s| std::mem::take(&mut s.motion));
    TvDialog {
        layer_id: "blocked-launch-epic",
        title,
        initial_focus: focus.into(),
        back_label,
        on_close,
        busy: false,
        narrow: false,
        rows: Rows::new([ids]),
        footer,
    }
    .render(&motion, window, |sizes, _, _| {
        let mut content = Vec::new();
        content.extend(error.map(|error| notice(Tone::Error, error, sizes)));
        match &folders {
            Some(repair) => content.extend(prefix_question::content(repair, sizes)),
            None => content.push(paragraph(text, sizes)),
        }
        content
    });
    with(|s| s.motion = motion);
}

/// `HYDRA_BP_DEV_OPEN=blocked-epic-<name>` on the page of `object_id`.
pub(in crate::big_picture) fn open_dev(shop: &str, object_id: &str) -> bool {
    let error = || launch_error_key("network");
    let names = [
        ("blocked-epic-update", Question::Update),
        ("blocked-epic-resume", Question::Resume),
        (
            "blocked-epic-local",
            Question::Retry {
                error: error(),
                local_saves: true,
                offline: true,
            },
        ),
        (
            "blocked-epic-offline",
            Question::Retry {
                error: error(),
                local_saves: false,
                offline: true,
            },
        ),
        ("blocked-epic-signin", Question::SignIn { offline: true }),
        (
            "blocked-epic-folder",
            Question::Folder {
                automatic: true,
                path: None,
                offline: true,
                failed: false,
            },
        ),
    ];
    let dev_open = crate::big_picture::pages::game_dev_open;
    if dev_open("blocked-conflict") {
        conflict::open(shop, object_id);
        return true;
    }
    if dev_open("blocked-epic-conflict") {
        conflict::open_epic_sample();
        return true;
    }
    let Some((_, question)) = names.into_iter().find(|(name, _)| dev_open(name)) else {
        return false;
    };
    with(|s| {
        s.object_id = Some(object_id.to_string());
        s.connection = connection_id();
        s.question = Some(question);
        s.waiting = true;
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saves(error: Option<&str>, offline: bool) -> CloudSaveState {
        CloudSaveState {
            status: "idle".into(),
            error: error.map(str::to_string),
            can_run_offline: Some(offline),
            ..Default::default()
        }
    }

    #[test]
    fn a_failed_sync_offers_local_saves_and_offline() {
        let q = question("network", &saves(Some("network"), true));
        assert!(matches!(
            q,
            Some(Question::Retry {
                local_saves: true,
                offline: true,
                ..
            })
        ));
        let q = question("network", &saves(None, true));
        assert!(matches!(
            q,
            Some(Question::Retry {
                local_saves: false,
                offline: true,
                ..
            })
        ));
    }

    #[test]
    fn without_a_way_on_there_is_no_question() {
        assert_eq!(question("game-running", &saves(None, false)), None);
    }

    #[test]
    fn an_unknown_save_folder_is_asked_for() {
        assert!(matches!(
            question("save-path-required", &saves(None, false)),
            Some(Question::Folder { path: None, .. })
        ));
    }

    #[test]
    fn an_expired_session_always_says_where_to_sign_in() {
        assert_eq!(
            question("session-expired", &saves(None, false)),
            Some(Question::SignIn { offline: false })
        );
    }
}
