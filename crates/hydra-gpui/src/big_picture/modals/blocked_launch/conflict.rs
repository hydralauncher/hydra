//! "Cloud save conflict" after a launch the conflict stopped: both saves
//! side by side, a second question before one replaces the other, the sync,
//! then the game's Play button.
//!
//! Hydra's saves come from the main cloud save controller
//! (`cloud_save::page`), Epic's from the managed install's
//! (`services::epic_managed`). Resolving writes the user's saves: tests only look
//! (`HYDRA_CLOUD_SAVE_MOCK=conflict` with
//! `HYDRA_BP_DEV_OPEN=blocked-conflict`).

use std::cell::RefCell;
use std::time::Instant;

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use hydra_cloud_save::model::{CloudSaveState, ConflictResolution, ProgressStage};

use hydra_epic::cloud_saves::CloudSaveState as EpicSaveState;

use super::{play, redraw, t};
use crate::app::tr;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tv_dialog::{
    Rows, Sizes, Tone, TvButton, TvDialog, notice, paragraph,
};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::modals::game_settings::cloud::date_time;
use crate::big_picture::nav::Handler;
use crate::big_picture::theme::{self, white};
use crate::cloud_save::ui::PanelState;
use crate::services::epic_managed;

const CLOSE: &str = "blocked-launch-conflict-close";
const LOCAL: &str = "blocked-launch-conflict-local";
const CLOUD: &str = "blocked-launch-conflict-cloud";
const BUSY: &str = "blocked-launch-conflict-busy";
const RETRY: &str = "blocked-launch-conflict-retry";
const LAUNCH: &str = "blocked-launch-conflict-launch";
const CANCEL: &str = "blocked-launch-confirm-cancel";
const CONFIRM: &str = "blocked-launch-confirm-ok";

/// Epic's own cloud saves of a managed install.
#[derive(Clone, Default)]
struct Epic {
    object_id: String,
    state: Option<EpicSaveState>,
    busy: bool,
    failed: bool,
    /// Made-up saves (`HYDRA_BP_DEV_OPEN`): nothing is read or written.
    sample: bool,
}

#[derive(Default)]
struct State {
    /// The game that didn't start.
    game: Option<(String, String)>,
    /// The conflict is between Epic's saves, not Hydra's.
    epic: Option<Epic>,
    /// Drops the answers of an older dialog.
    generation: u64,
    /// Waits for its page.
    waiting: bool,
    motion: ModalMotion,
    choice: Option<ConflictResolution>,
    confirm_motion: ModalMotion,
    /// A save was chosen, and its sync and the check after it still run.
    resolving: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// One of the two saves.
#[derive(Clone, Debug, Default, PartialEq)]
struct Save {
    date: Option<String>,
    bytes: Option<u64>,
}

/// Where the conflict stands.
#[derive(Clone, Debug, PartialEq)]
enum Status {
    Loading,
    Ask {
        local: Save,
        cloud: Save,
        /// Why the last try failed.
        error: Option<String>,
        /// The game runs: its saves can't change now.
        running: bool,
    },
    Syncing(Option<ProgressStage>),
    Failed(String),
    Done,
}

fn status(p: &PanelState, resolving: bool) -> Status {
    if p.syncing || (resolving && p.loading) {
        return Status::Syncing(p.progress.as_ref().map(|p| p.stage));
    }
    let conflict = p
        .overview
        .as_ref()
        .is_some_and(|o| o.state == CloudSaveState::Conflict);
    // a known conflict stays while it is read again
    if p.loading && !conflict {
        return Status::Loading;
    }
    let error = p.has_error.then(|| {
        p.error_key
            .clone()
            .unwrap_or_else(|| "cloud_save_v2_sync_error".into())
    });
    let error = error.map(|key| format!("game_details.{key}"));
    match (&p.overview, error) {
        (Some(o), error) if o.state == CloudSaveState::Conflict => Status::Ask {
            local: Save {
                date: o.local_snapshot_summary.updated_at.clone(),
                bytes: Some(o.local_snapshot_summary.total_size_bytes),
            },
            cloud: o
                .active_remote_snapshot
                .as_ref()
                .map(|s| Save {
                    date: Some(s.updated_at.clone()),
                    bytes: Some(s.total_size_bytes),
                })
                .unwrap_or_default(),
            error,
            running: p.game_running,
        },
        (_, Some(error)) => Status::Failed(error),
        (Some(_), None) => Status::Done,
        (None, None) => Status::Loading,
    }
}

fn epic_status(epic: &Epic) -> Status {
    let Some(state) = &epic.state else {
        return Status::Loading;
    };
    if epic.busy || state.status == "syncing" {
        return Status::Syncing(None);
    }
    let error = state
        .error
        .as_deref()
        .filter(|e| *e != "save-conflict")
        .or_else(|| epic.failed.then_some("save-sync-failed"))
        .map(crate::game::epic_install::managed_error_key);
    let save = |date: &Option<String>| Save {
        date: date.clone(),
        bytes: None,
    };
    match (state.status.as_str(), error) {
        ("conflict", error) => Status::Ask {
            local: save(&state.local_modified_at),
            cloud: save(&state.remote_modified_at),
            error,
            running: false,
        },
        (_, Some(error)) => Status::Failed(error),
        ("up-to-date", None) => Status::Done,
        _ => Status::Failed("game_details.epic_managed_error_generic".into()),
    }
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// Opens the dialog for the game that didn't start.
pub(in crate::big_picture) fn open(shop: &str, object_id: &str) {
    start(shop, object_id, None);
    show();
    // what the page read before the launch may miss the conflict
    if !crate::cloud_save::ui::panel_state().syncing {
        crate::cloud_save::page::refresh();
    }
}

/// [`open`] while a battery save's sync runs: the dialog follows it.
pub(in crate::big_picture) fn follow_sync(shop: &str, object_id: &str) {
    start(shop, object_id, None);
    with(|s| s.resolving = true);
    show();
}

/// The dialog for Epic's saves, once the game's page shows.
pub(in crate::big_picture) fn open_epic(object_id: &str) {
    start(
        "epic",
        object_id,
        Some(Epic {
            object_id: object_id.to_string(),
            ..Epic::default()
        }),
    );
    with(|s| s.waiting = true);
    read_epic();
}

/// [`open_epic`] with made-up saves.
pub(in crate::big_picture) fn open_epic_sample() {
    start(
        "epic",
        "dev",
        Some(Epic {
            object_id: "dev".into(),
            state: Some(crate::game::epic_cloud::dev_state("conflict")),
            sample: true,
            ..Epic::default()
        }),
    );
    show();
}

fn start(shop: &str, object_id: &str, epic: Option<Epic>) {
    with(|s| {
        *s = State {
            game: Some((shop.to_string(), object_id.to_string())),
            epic,
            generation: s.generation + 1,
            ..State::default()
        }
    });
}

fn show() {
    with(|s| {
        s.waiting = false;
        s.motion.set_visible(true, Instant::now());
    });
}

/// The page shows another game: the dialog goes with the one that asked.
pub(in crate::big_picture) fn reset(shop: &str, object_id: &str) {
    with(|s| {
        if s.game
            .as_ref()
            .is_none_or(|(s, o)| s != shop || o != object_id)
        {
            *s = State {
                generation: s.generation + 1,
                ..State::default()
            };
        }
    });
}

/// Epic's answer for the dialog that asked.
fn epic_answer(generation: u64, change: impl FnOnce(&mut Epic), cx: &mut App) {
    with(|s| {
        if s.generation == generation
            && let Some(epic) = &mut s.epic
        {
            change(epic);
        }
    });
    redraw(cx);
}

fn read_epic() {
    let Some((generation, object_id)) = with(|s| {
        let epic = s.epic.as_mut().filter(|e| !e.sample)?;
        epic.state = None;
        epic.failed = false;
        Some((s.generation, epic.object_id.clone()))
    }) else {
        return;
    };
    let Some(managed) = epic_managed::managed() else {
        return;
    };
    let saves = managed.saves.clone();
    crate::ui_thread::spawn(
        "bp-epic-conflict-state",
        move || saves.get_state(&object_id),
        move |state, cx| epic_answer(generation, |epic| epic.state = Some(state), cx),
    );
}

fn resolve_epic(epic: Epic, resolution: ConflictResolution) {
    let Some(state) = epic
        .state
        .filter(|s| s.status == "conflict" && !epic.sample)
    else {
        return;
    };
    let Some(managed) = epic_managed::managed() else {
        return;
    };
    let choice = crate::game::epic_cloud::conflict_choice(
        &state,
        match resolution {
            ConflictResolution::KeepLocal => "local",
            ConflictResolution::KeepRemote => "remote",
        },
    );
    let generation = with(|s| {
        if let Some(epic) = &mut s.epic {
            epic.busy = true;
            epic.failed = false;
        }
        s.generation
    });
    let saves = managed.saves.clone();
    crate::ui_thread::spawn(
        "bp-epic-conflict-resolve",
        move || saves.resolve_conflict(&epic.object_id, choice),
        move |result, cx| {
            epic_answer(
                generation,
                |epic| {
                    epic.busy = false;
                    match result {
                        Ok(state) => epic.state = Some(state),
                        Err(_) => epic.failed = true,
                    }
                },
                cx,
            )
        },
    );
}

/// The saves again: Epic's or Hydra's.
fn check_again() {
    if with(|s| s.epic.is_some()) {
        read_epic();
    } else {
        crate::cloud_save::page::refresh();
    }
}

fn close() {
    with(|s| {
        let now = Instant::now();
        s.confirm_motion.set_visible(false, now);
        s.motion.set_visible(false, now);
    });
}

/// The dialog and its question, into the modal layer. `ready`: the page is
/// loaded and focused, so a waiting dialog can open over it.
pub(in crate::big_picture) fn render(ready: bool, window: &mut Window) {
    if ready && with(|s| s.waiting) {
        show();
    }
    let now = Instant::now();
    if with(|s| s.motion.mounted(now)) {
        render_dialog(window);
    }
    if with(|s| s.confirm_motion.mounted(now)) {
        render_confirm(window);
    }
}

fn close_button() -> TvButton {
    TvButton::new(CLOSE, exact("Close")).on_click(Handler::new(|_, cx| {
        close();
        redraw(cx);
    }))
}

fn render_dialog(window: &mut Window) {
    let epic = with(|s| s.epic.clone());
    let from_epic = epic.is_some();
    let status = match &epic {
        Some(epic) => epic_status(epic),
        None => {
            let panel = crate::cloud_save::ui::panel_state();
            with(|s| {
                s.resolving &= panel.syncing || panel.loading;
                status(&panel, s.resolving)
            })
        }
    };
    let mut title = t("cloud_save_v2_auto_sync_conflict_title");
    let (rows, footer, focus) = match &status {
        Status::Loading => (Rows::new([vec![CLOSE]]), vec![close_button()], CLOSE),
        Status::Ask { running, .. } => {
            let choices = if *running {
                Vec::new()
            } else {
                vec![LOCAL, CLOUD]
            };
            (
                Rows::new([choices, vec![CLOSE]]),
                // back from a failed sync: never on a save
                vec![close_button().steal_focus()],
                CLOSE,
            )
        }
        Status::Syncing(stage) => {
            let label = match stage {
                Some(ProgressStage::Uploading) => t("cloud_save_v2_progress_uploading"),
                Some(ProgressStage::Restoring) => t("cloud_save_v2_progress_restoring"),
                _ => t("cloud_save_v2_syncing"),
            };
            (
                Rows::new([vec![BUSY]]),
                vec![TvButton::new(BUSY, label).loading(true).steal_focus()],
                BUSY,
            )
        }
        Status::Failed(_) => (
            Rows::new([vec![CLOSE, RETRY]]),
            vec![
                close_button().steal_focus(),
                TvButton::new(RETRY, t("cloud_save_v2_check_again"))
                    .icon("arrow-clockwise")
                    .on_click(Handler::new(|_, cx| {
                        check_again();
                        redraw(cx);
                    })),
            ],
            CLOSE,
        ),
        Status::Done => {
            title = t("cloud_save_v2_progress_completed");
            (
                Rows::new([vec![CLOSE, LAUNCH]]),
                vec![
                    close_button(),
                    TvButton::new(LAUNCH, exact("Launch Game"))
                        .icon("play-fill")
                        .steal_focus()
                        .on_click(Handler::new(|_, cx| {
                            let game = with(|s| s.game.clone());
                            close();
                            redraw(cx);
                            if let Some((shop, object_id)) = game {
                                play(&shop, &object_id, cx);
                            }
                        })),
                ],
                LAUNCH,
            )
        }
    };
    let motion = with(|s| std::mem::take(&mut s.motion));
    TvDialog {
        layer_id: "blocked-launch-conflict",
        title,
        initial_focus: focus.into(),
        back_label: "Close",
        on_close: Handler::new(|_, cx| {
            close();
            redraw(cx);
        }),
        busy: matches!(status, Status::Syncing(_)),
        narrow: false,
        rows,
        footer,
    }
    .render(&motion, window, |sizes, rows, window| match status {
        Status::Loading | Status::Syncing(_) => {
            vec![paragraph(t("cloud_save_v2_progress_analyzing"), sizes)]
        }
        Status::Failed(key) => vec![notice(Tone::Error, exact(&tr(&key)), sizes)],
        Status::Done => vec![
            div()
                .flex()
                .items_center()
                .gap(px(sizes.gap * 2. / 3.))
                .text_size(px(sizes.body))
                .child(icon("cloud-check-fill", sizes.icon + 10., theme::text()))
                .child(t("cloud_save_v2_synced"))
                .into_any_element(),
        ],
        Status::Ask {
            local,
            cloud,
            error,
            running,
        } => {
            let mut out = vec![notice(
                Tone::Warning,
                t(if running {
                    "cloud_save_v2_close_game_before_manual_sync"
                } else {
                    "cloud_save_v2_resolve_before_launch"
                }),
                sizes,
            )];
            out.extend(error.map(|key| notice(Tone::Error, exact(&tr(&key)), sizes)));
            let choose = |id: &'static str, resolution| {
                TvButton::new(
                    id,
                    t(match resolution {
                        ConflictResolution::KeepLocal => "cloud_save_v2_keep_local",
                        ConflictResolution::KeepRemote => "cloud_save_v2_keep_remote",
                    }),
                )
                .icon(match resolution {
                    ConflictResolution::KeepLocal => "cloud-arrow-up",
                    ConflictResolution::KeepRemote => "cloud-arrow-down",
                })
                .full_width()
                .disabled(running)
                .on_click(Handler::new(move |_, cx| {
                    with(|s| {
                        s.choice = Some(resolution);
                        s.confirm_motion.set_visible(true, Instant::now());
                    });
                    redraw(cx);
                }))
            };
            let keep_local =
                choose(LOCAL, ConflictResolution::KeepLocal).render(sizes, rows, window);
            let use_cloud =
                choose(CLOUD, ConflictResolution::KeepRemote).render(sizes, rows, window);
            out.push(
                div()
                    .flex()
                    .gap(px(sizes.gap))
                    .child(card(
                        "monitor",
                        t("cloud_save_v2_local"),
                        local,
                        keep_local,
                        sizes,
                    ))
                    .child(card(
                        "cloud-fill",
                        if from_epic {
                            "Epic Games".into()
                        } else {
                            t("cloud_save_v2_cloud_saves")
                        },
                        cloud,
                        use_cloud,
                        sizes,
                    ))
                    .into_any_element(),
            );
            out
        }
    });
    with(|s| s.motion = motion);
}

/// A save: where it is, its date and size, and the button that keeps it.
fn card(
    glyph: &'static str,
    title: SharedString,
    save: Save,
    button: AnyElement,
    sizes: &Sizes,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(sizes.gap / 2.))
        .p(px(sizes.gap))
        .border_1()
        .border_color(white(0.12))
        .rounded(px(16.))
        .bg(theme::rgba8(14, 14, 14, 1.))
        .text_size(px(sizes.body))
        .line_height(px(sizes.body * 1.35))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(sizes.gap / 2.))
                .font_weight(FontWeight::BOLD)
                .child(icon(glyph, sizes.icon, theme::text()))
                .child(title),
        )
        .children(save.date.map(|date| div().child(date_time(&date))))
        .children(save.bytes.map(|bytes| {
            div()
                .text_size(px(sizes.small))
                .line_height(px(sizes.small * 1.35))
                .text_color(theme::text_secondary())
                .child(crate::data::format_bytes(bytes as f64))
        }))
        .child(div().mt_auto().pt(px(sizes.gap / 3.)).child(button))
        .into_any_element()
}

fn render_confirm(window: &mut Window) {
    // the copy stays while the question leaves
    let keep_local = with(|s| s.choice) != Some(ConflictResolution::KeepRemote);
    let back = Handler::new(|_, cx| {
        with(|s| s.confirm_motion.set_visible(false, Instant::now()));
        redraw(cx);
    });
    let (title, description, confirm) = if keep_local {
        (
            "cloud_save_v2_confirm_local_title",
            "cloud_save_v2_confirm_local_description",
            "cloud_save_v2_keep_local",
        )
    } else {
        (
            "cloud_save_v2_confirm_remote_title",
            "cloud_save_v2_confirm_remote_description",
            "cloud_save_v2_keep_remote",
        )
    };
    let motion = with(|s| std::mem::take(&mut s.confirm_motion));
    TvDialog {
        layer_id: "blocked-launch-conflict-confirm",
        title: t(title),
        initial_focus: CANCEL.into(),
        back_label: "Cancel",
        on_close: back.clone(),
        busy: false,
        narrow: true,
        rows: Rows::new([vec![CANCEL, CONFIRM]]),
        footer: vec![
            TvButton::new(CANCEL, exact("Cancel")).on_click(back),
            TvButton::new(CONFIRM, t(confirm)).on_click(Handler::new(|_, cx| {
                let choice = with(|s| {
                    s.confirm_motion.set_visible(false, Instant::now());
                    s.resolving = s.epic.is_none();
                    s.choice.zip(Some(s.epic.clone()))
                });
                match choice {
                    Some((choice, Some(epic))) => resolve_epic(epic, choice),
                    Some((choice, None)) => {
                        crate::cloud_save::page::run_operation(Some(choice));
                    }
                    None => {}
                }
                redraw(cx);
            })),
        ],
    }
    .render(&motion, window, |sizes, _, _| {
        vec![paragraph(t(description), sizes)]
    });
    with(|s| s.confirm_motion = motion);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(state: &str) -> PanelState {
        crate::cloud_save::ui::mock::panel_for(state)
    }

    #[test]
    fn a_conflict_asks_and_a_failed_try_asks_again() {
        let mut p = panel("conflict");
        assert!(matches!(status(&p, false), Status::Ask { error: None, .. }));
        p.has_error = true;
        p.error_key = Some("cloud_save_v2_sync_error".into());
        assert!(matches!(
            status(&p, false),
            Status::Ask { error: Some(_), .. }
        ));
    }

    #[test]
    fn the_game_can_start_only_once_the_saves_are_read_and_agree() {
        assert_eq!(status(&panel("synced"), false), Status::Done);
        assert_eq!(status(&panel("checking"), false), Status::Loading);
        assert_eq!(status(&PanelState::default(), false), Status::Loading);
        assert!(matches!(
            status(&panel("syncing"), false),
            Status::Syncing(_)
        ));
        assert!(matches!(status(&panel("error"), false), Status::Failed(_)));
    }

    #[test]
    fn the_answered_conflict_does_not_flash_back_while_it_is_checked() {
        let mut p = panel("conflict");
        p.loading = true;
        assert!(matches!(status(&p, true), Status::Syncing(_)));
        assert!(matches!(status(&p, false), Status::Ask { .. }));
    }

    #[test]
    fn epics_saves_ask_the_same_question() {
        let epic = |status: &str| Epic {
            state: Some(crate::game::epic_cloud::dev_state(status)),
            ..Epic::default()
        };
        assert_eq!(epic_status(&Epic::default()), Status::Loading);
        assert!(matches!(
            epic_status(&epic("conflict")),
            Status::Ask { error: None, .. }
        ));
        assert_eq!(epic_status(&epic("up-to-date")), Status::Done);
        assert!(matches!(epic_status(&epic("error")), Status::Failed(_)));
        let mut refused = epic("conflict");
        refused.failed = true;
        assert!(matches!(
            epic_status(&refused),
            Status::Ask { error: Some(_), .. }
        ));
    }

    #[test]
    fn a_running_game_keeps_its_saves() {
        let mut p = panel("conflict");
        p.game_running = true;
        assert!(matches!(
            status(&p, false),
            Status::Ask { running: true, .. }
        ));
    }
}
