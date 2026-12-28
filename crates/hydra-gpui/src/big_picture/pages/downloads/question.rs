//! The questions before files go: "Cancel download?" (the big Cancel button
//! and the card menu) and "Are you sure?" (Remove files of a finished
//! download), in the main window's words.

use std::time::Instant;

use gpui::{App, Window};
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::menu::page_handler;
use super::{DownloadsPage, HERO_CANCEL_ID, HERO_PAUSE_RESUME_ID, Variant2, main_focus_id};
use crate::app::{tr, tr_with};
use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::{Rows, TvButton, TvDialog, game_row, paragraph};
use crate::data::format_bytes;

const KEEP_ID: &str = "downloads-question-keep";
const ACCEPT_ID: &str = "downloads-question-accept";
const ARCHIVE_ID: &str = "downloads-question-archive";

#[derive(Clone)]
enum Kind {
    /// Cancel the download of the hero (no section) or of a card.
    Cancel(Option<Variant2>),
    /// Remove a finished download's files. The archive they came from:
    /// whether it goes too, when it is still there.
    RemoveFiles { archive: Option<bool> },
}

#[derive(Clone)]
pub(super) struct Question {
    game: LibraryGame,
    kind: Kind,
}

fn number(game: &LibraryGame, key: &str) -> f64 {
    game.download()
        .and_then(|d| d.get(key))
        .and_then(Value::as_f64)
        .unwrap_or_default()
}

impl DownloadsPage {
    /// Cancel: a queued or paused card with nothing downloaded goes at once,
    /// anything else asks.
    pub(super) fn ask_cancel(
        &mut self,
        game: &LibraryGame,
        section: Option<Variant2>,
        cx: &mut App,
    ) {
        let started = number(game, "bytesDownloaded") > 0. || number(game, "progress") > 0.;
        if section.is_some() && !started {
            self.cancel_and_refocus(game, section, cx);
        } else {
            self.ask(game, Kind::Cancel(section));
        }
    }

    pub(super) fn ask_remove(&mut self, game: &LibraryGame) {
        let archive = hydra_downloads::removal::has_source_archive(&crate::app::db(), game.id());
        self.ask(
            game,
            Kind::RemoveFiles {
                archive: archive.then_some(false),
            },
        );
    }

    fn ask(&mut self, game: &LibraryGame, kind: Kind) {
        self.question = Some(Question {
            game: game.clone(),
            kind,
        });
        self.question_motion = Default::default();
        self.question_motion.set_visible(true, Instant::now());
    }

    /// Closes the question; its content stays for the exit.
    fn close_question(&mut self) {
        self.question_motion.set_visible(false, Instant::now());
    }

    /// The game as the page shows it now, while the question still makes
    /// sense: a download that finished is not cancelled any more.
    fn question_game(&self, question: &Question) -> Option<LibraryGame> {
        let page = &self.actual;
        let running = page.active.iter().chain(&page.queued).chain(&page.paused);
        let id = question.game.id();
        match question.kind {
            Kind::Cancel(_) => running.clone().find(|g| g.id() == id).cloned(),
            Kind::RemoveFiles { .. } => page.completed.iter().find(|g| g.id() == id).cloned(),
        }
    }

    pub(super) fn render_question(&mut self, window: &mut Window) {
        if !self.question_motion.mounted(Instant::now()) {
            self.question = None;
            return;
        }
        let Some(question) = self.question.clone() else {
            return;
        };
        let current = self.question_game(&question);
        if current.is_none() && self.question_motion.visible() {
            self.close_question();
            self.pending_focus = self.removal_focus(&question);
        }
        let game = current.unwrap_or_else(|| question.game.clone());
        let keep = page_handler(&self.this, |page, _, _| page.keep());
        let accept = page_handler(&self.this, |page, _, cx| page.accept(cx));
        let (title, text, detail, keep_label, accept_label, back) = match question.kind {
            Kind::Cancel(_) => (
                tr("downloads.cancel_download"),
                tr("downloads.cancel_download_description"),
                progress(&game),
                tr("downloads.keep_downloading"),
                tr("downloads.yes_cancel"),
                "Keep",
            ),
            Kind::RemoveFiles { .. } => (
                tr("downloads.delete_modal_title"),
                tr("downloads.delete_modal_description"),
                location(&game),
                tr("downloads.cancel"),
                tr("downloads.delete"),
                "Cancel",
            ),
        };
        let archive = match question.kind {
            Kind::RemoveFiles { archive } => archive,
            Kind::Cancel(_) => None,
        };
        let mut accept_button = TvButton::new(ACCEPT_ID, accept_label).on_click(accept);
        if matches!(question.kind, Kind::RemoveFiles { .. }) {
            accept_button = accept_button.icon("trash");
        }
        let toggle = page_handler(&self.this, |page, _, _| {
            if let Some(Question {
                kind: Kind::RemoveFiles { archive: Some(on) },
                ..
            }) = &mut page.question
            {
                *on = !*on;
            }
        });
        TvDialog {
            layer_id: "downloads-question",
            title,
            initial_focus: KEEP_ID.into(),
            back_label: back,
            on_close: keep.clone(),
            busy: false,
            narrow: true,
            rows: Rows::new([
                archive.map(|_| ARCHIVE_ID).into_iter().collect::<Vec<_>>(),
                vec![KEEP_ID, ACCEPT_ID],
            ]),
            footer: vec![
                TvButton::new(KEEP_ID, keep_label).on_click(keep),
                accept_button,
            ],
        }
        .render(&self.question_motion, window, |sizes, rows, window| {
            let picture = crate::big_picture::prompts::picture(&game);
            let name = game.title().to_string().into();
            let mut content = vec![
                game_row(picture, name, detail, sizes, window),
                paragraph(text, sizes),
            ];
            content.extend(archive.map(|checked| {
                TvButton::new(ARCHIVE_ID, tr("downloads.delete_source_archive"))
                    .checkbox(checked)
                    .on_click(toggle)
                    .render(sizes, rows, window)
            }));
            content
        });
    }

    /// No: the focus goes back to where the question came from.
    fn keep(&mut self) {
        let Some(question) = &self.question else {
            return;
        };
        self.pending_focus = Some(match question.kind {
            Kind::Cancel(None) => HERO_CANCEL_ID.to_string(),
            _ => main_focus_id(question.game.id()),
        });
        self.close_question();
    }

    fn accept(&mut self, cx: &mut App) {
        // a second press while the question closes
        if !self.question_motion.visible() {
            return;
        }
        let Some(question) = self.question.clone() else {
            return;
        };
        self.close_question();
        match question.kind {
            Kind::Cancel(section) => self.cancel_and_refocus(&question.game, section, cx),
            Kind::RemoveFiles { archive } => {
                self.remove_files(&question, archive == Some(true));
            }
        }
    }

    /// Where the focus goes once the question's game is gone.
    fn removal_focus(&self, question: &Question) -> Option<String> {
        let section = match question.kind {
            Kind::Cancel(section) => section,
            Kind::RemoveFiles { .. } => Some(Variant2::Completed),
        };
        self.focus_after(section, question.game.id())
    }

    fn focus_after(&self, section: Option<Variant2>, id: &str) -> Option<String> {
        // the next download moves up to the hero: its Pause button, not
        // Cancel again
        let next_hero = section.is_none()
            && self
                .shown
                .queued
                .iter()
                .chain(&self.shown.paused)
                .any(|g| g.id() != id);
        if next_hero {
            return Some(HERO_PAUSE_RESUME_ID.to_string());
        }
        self.removal_fallback_focus_id(section, id)
            .or_else(|| Some("big-picture-sidebar-downloads".to_string()))
    }

    /// Cancels the download and deletes its files, then focuses what comes
    /// next.
    fn cancel_and_refocus(&mut self, game: &LibraryGame, section: Option<Variant2>, cx: &mut App) {
        self.pending_focus = self.focus_after(section, game.id());
        crate::services::downloads::cancel_and_remove(game.shop(), game.object_id());
        crate::big_picture::library::reload(cx);
    }

    /// Removes a finished download: stops seeding, deletes its folder (and
    /// the archive it came from), updates the library.
    fn remove_files(&mut self, question: &Question, delete_archive: bool) {
        self.pending_focus = self.removal_focus(question);
        let game = &question.game;
        if game.download_status() == Some("seeding") {
            crate::services::downloads::pause_seed(game.shop(), game.object_id());
        }
        let remove = crate::services::epic::removal(game.id(), delete_archive);
        crate::ui_thread::spawn(
            "bp-downloads-remove",
            move || remove(&crate::app::db()),
            |result, cx| {
                if let Err(error) = result {
                    log::error!("Failed to remove the files of a download: {error}");
                    crate::big_picture::components::toast::show_error(
                        tr("game_details.remove_files_failed"),
                        Default::default(),
                        cx,
                    );
                }
                crate::big_picture::library::reload(cx);
            },
        );
    }
}

/// "9.8 GB of 15.1 GB downloaded".
fn progress(game: &LibraryGame) -> gpui::SharedString {
    let total = number(game, "fileSize");
    let done = match number(game, "bytesDownloaded") {
        done if done > 0. => done,
        _ => total * number(game, "progress"),
    };
    if total <= 0. {
        return exact("Size not known");
    }
    tr_with(
        "big_picture.downloaded_of",
        &[
            ("done", format_bytes(done).into()),
            ("total", format_bytes(total).into()),
        ],
    )
}

/// "8.9 GB in D:\\Games\\Hollow Knight".
fn location(game: &LibraryGame) -> gpui::SharedString {
    let text = |key: &str| {
        game.download()
            .and_then(|d| d.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let folder = std::path::Path::new(&text("downloadPath"))
        .join(text("folderName"))
        .to_string_lossy()
        .into_owned();
    let size = number(game, "fileSize");
    if size <= 0. {
        return folder.into();
    }
    tr_with(
        "big_picture.files_in",
        &[
            ("size", format_bytes(size).into()),
            ("folder", folder.into()),
        ],
    )
}
