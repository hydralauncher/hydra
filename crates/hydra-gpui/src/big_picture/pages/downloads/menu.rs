//! The download menu ("Download options"): the options button (or Y on a
//! card) opens it under the button.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, WeakEntity, Window};
use hydra_core::library::LibraryGame;

use super::{DownloadsPage, Variant2, main_focus_id, options_focus_id};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::context_menu::{self, ContextMenu, ContextMenuItem};
use crate::big_picture::nav::{self, Handler};

/// The download menu while it is visible.
pub(super) struct DownloadMenu {
    pub game: LibraryGame,
    pub section: Variant2,
    pub at: (f32, f32),
    pub restore_focus_id: String,
}

/// A handler that runs on the downloads page (and repaints it).
pub(super) fn page_handler(
    this: &WeakEntity<BigPicture>,
    f: impl Fn(&mut DownloadsPage, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = this.clone();
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        let _ = this.update(cx, |root, cx| {
            f(&mut root.pages.downloads, window, cx);
            cx.notify();
        });
    })
}

/// Where the menu opens: under the options button's left edge.
fn menu_position(game_id: &str) -> (f32, f32) {
    nav::item_bounds(&options_focus_id(game_id))
        .map(|b| (f32::from(b.origin.x), f32::from(b.bottom()) + 4.))
        .unwrap_or((0., 0.))
}

impl DownloadsPage {
    /// Opens the menu for `game` under its options button (not in move mode);
    /// the focus goes back to that button when it closes.
    pub(super) fn open_menu(&mut self, game: &LibraryGame, section: Variant2) {
        if self.move_mode.is_some() {
            return;
        }
        context_menu::opened();
        self.menu = Some(DownloadMenu {
            game: game.clone(),
            section,
            at: menu_position(game.id()),
            restore_focus_id: options_focus_id(game.id()),
        });
    }

    /// The handler of the options button and of Y on a card.
    pub(super) fn open_menu_handler(&self, game: &LibraryGame, section: Variant2) -> Handler {
        let game = game.clone();
        page_handler(&self.this, move |page, _, _| page.open_menu(&game, section))
    }

    /// Closes the menu.
    fn close_menu(&mut self) {
        self.menu = None;
    }

    /// The menu, while it is visible and has items.
    pub(super) fn render_menu(&mut self, window: &mut Window) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let items = self.menu_items(menu);
        if items.is_empty() {
            return None;
        }
        Some(
            ContextMenu {
                key: "downloads".into(),
                items,
                position: menu.at,
                on_close: page_handler(&self.this, |page, _, _| page.close_menu()),
                restore_focus_id: Some(menu.restore_focus_id.clone()),
            }
            .render(window),
        )
    }

    /// The menu's items.
    fn menu_items(&self, menu: &DownloadMenu) -> Vec<ContextMenuItem> {
        use crate::app::tr;
        let game = menu.game.clone();
        let locked = self.move_mode.is_some();
        let this = self.this.clone();
        let with_game = |f: fn(&mut DownloadsPage, &LibraryGame, &mut Window, &mut App)| {
            let game = game.clone();
            let this = this.clone();
            Handler::new(move |window, cx| {
                let game = game.clone();
                let _ = this.update(cx, |root, cx| {
                    f(&mut root.pages.downloads, &game, window, cx);
                    cx.notify();
                });
            })
        };
        let download = game.download();
        let downloader = download
            .and_then(|d| d.get("downloader"))
            .and_then(|v| v.as_i64());
        let is_epic = downloader == Some(hydra_core::repacks::Downloader::Epic as i64);
        match menu.section {
            Variant2::Queued => vec![
                ContextMenuItem::new("move-to-paused", "Pause")
                    .disabled(locked)
                    .on_select(with_game(|page, game, _, cx| {
                        page.move_to_paused(game, None, cx)
                    })),
                ContextMenuItem::new("cancel", "Cancel")
                    .danger(true)
                    .disabled(locked)
                    .restore_focus_on_close(false)
                    .on_select(with_game(|page, game, _, cx| {
                        page.cancel_and_refocus(game, Variant2::Queued, cx)
                    })),
            ],
            Variant2::Paused => {
                let mut items = Vec::new();
                let status = download
                    .and_then(|d| d.get("status"))
                    .and_then(|v| v.as_str());
                if is_epic && status == Some("error") {
                    items.push(
                        ContextMenuItem::new("epic-integrations", tr("settings.integrations"))
                            .disabled(locked)
                            .on_select(Handler::new(|_, cx| {
                                crate::big_picture::navigate("/settings?tab=integrations", cx);
                            })),
                    );
                }
                items.push(
                    ContextMenuItem::new("cancel", "Cancel")
                        .danger(true)
                        .disabled(locked)
                        .restore_focus_on_close(false)
                        .on_select(with_game(|page, game, _, cx| {
                            page.cancel_and_refocus(game, Variant2::Paused, cx)
                        })),
                );
                items
            }
            Variant2::Completed => {
                use crate::game::finished_step::{Step, step};
                let has_installer = crate::game::finished_step::has_installer(&game);
                let completed_step = step(&game);
                let mut items = Vec::new();
                if has_installer
                    && !matches!(
                        completed_step,
                        Some(Step::Install | Step::Installing | Step::Extracting)
                    )
                {
                    items.push(
                        ContextMenuItem::new("run-installer", tr("downloads.run_installer"))
                            .disabled(locked)
                            .on_select(super::run_installer_handler(&game)),
                    );
                }
                if completed_step == Some(Step::Install) {
                    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
                    items.push(
                        ContextMenuItem::new(
                            "select-executable",
                            tr("downloads.select_executable"),
                        )
                        .disabled(locked)
                        .on_select(Handler::new(move |_, cx| {
                            crate::big_picture::modals::executable_picker::open(
                                super::picker_explorer_access,
                                &shop,
                                &object_id,
                                None,
                                cx,
                            )
                        })),
                    );
                }
                if !is_epic {
                    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
                    items.push(
                        ContextMenuItem::new("open-folder", tr("game_details.open_folder"))
                            .disabled(locked)
                            .on_select(Handler::new(move |_, _| {
                                crate::services::installer::open_installer_path(&shop, &object_id)
                            })),
                    );
                }
                if let Some(action) = super::seed_action(&game) {
                    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
                    let pause = action == super::SeedAction::Pause;
                    items.push(
                        ContextMenuItem::new(
                            "toggle-seeding",
                            if pause {
                                "Stop Seeding"
                            } else {
                                "Resume Seeding"
                            },
                        )
                        .disabled(locked)
                        .on_select(Handler::new(move |_, cx| {
                            if pause {
                                crate::services::downloads::pause_seed(&shop, &object_id);
                            } else {
                                crate::services::downloads::resume_seed(&shop, &object_id);
                            }
                            crate::big_picture::library::reload(cx);
                        })),
                    );
                }
                // Remove: always for a completed download
                items.push(
                    ContextMenuItem::new("remove", "Remove")
                        .danger(true)
                        .disabled(locked)
                        .restore_focus_on_close(false)
                        .on_select(with_game(|page, game, _, cx| {
                            page.remove_completed(game, cx)
                        })),
                );
                items
            }
        }
    }

    /// Where the focus goes after a game is removed from `section`.
    pub(super) fn removal_fallback_focus_id(
        &self,
        section: Option<Variant2>,
        removed: &str,
    ) -> Option<String> {
        let ids =
            |list: &[LibraryGame]| list.iter().map(|g| g.id().to_string()).collect::<Vec<_>>();
        let queue = ids(&self.shown.queued);
        let paused = ids(&self.shown.paused);
        let completed = ids(&self.shown.completed);
        let next_in = |list: &[String]| -> Option<String> {
            // the next item in the section
            let at = list.iter().position(|id| id == removed);
            let rest: Vec<&String> = list.iter().filter(|id| *id != removed).collect();
            let last = rest.len().checked_sub(1)?;
            let pick = rest.get(at.map_or(last, |at| at.min(last)))?;
            Some(main_focus_id(pick))
        };
        let first = |list: &[String]| list.first().map(|id| main_focus_id(id));
        let hero = || {
            self.shown
                .active
                .is_some()
                .then(super::hero_primary_focus_id)
        };
        match section {
            Some(Variant2::Queued) => next_in(&queue)
                .or_else(|| first(&paused))
                .or_else(|| first(&completed))
                .or_else(hero),
            Some(Variant2::Paused) => next_in(&paused)
                .or_else(|| first(&queue))
                .or_else(|| first(&completed))
                .or_else(hero),
            Some(Variant2::Completed) => next_in(&completed)
                .or_else(|| first(&paused))
                .or_else(|| first(&queue))
                .or_else(hero),
            // the hero
            None => first(&queue)
                .or_else(|| first(&paused))
                .or_else(|| first(&completed)),
        }
    }

    /// Cancels the download (and deletes its folder), then focuses the
    /// fallback once it shows.
    fn cancel_and_refocus(&mut self, game: &LibraryGame, section: Variant2, cx: &mut App) {
        let next = self.removal_fallback_focus_id(Some(section), game.id());
        crate::services::downloads::cancel_and_remove(game.shop(), game.object_id());
        crate::big_picture::library::reload(cx);
        self.pending_focus = next;
    }

    /// Removes a completed download: stops seeding, deletes the folder,
    /// updates the library.
    fn remove_completed(&mut self, game: &LibraryGame, _cx: &mut App) {
        let next = self.removal_fallback_focus_id(Some(Variant2::Completed), game.id());
        let seeding = game
            .download()
            .and_then(|d| d.get("status"))
            .and_then(|v| v.as_str())
            == Some("seeding");
        if seeding {
            crate::services::downloads::pause_seed(game.shop(), game.object_id());
        }
        let db = crate::app::db();
        let remove = crate::services::epic::removal(game.id(), false);
        crate::ui_thread::spawn(
            "bp-downloads-remove",
            move || remove(&db),
            |result, cx| {
                if let Err(error) = result {
                    log::error!("Failed to remove the download: {error}");
                }
                crate::big_picture::library::reload(cx);
            },
        );
        self.pending_focus = next;
    }
}
