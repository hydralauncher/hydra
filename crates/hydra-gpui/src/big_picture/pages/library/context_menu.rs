//! The library game's context menu, over the shell's context menu and
//! `game_context_menu_items`, and the page's pending action confirmation
//! (remove the files, remove from the library).

use std::time::Instant;

use gpui::{AnyElement, Context, Window};
use hydra_core::library::LibraryGame;

use super::{LibraryPage, page_handler};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::context_menu::ContextMenu as SharedContextMenu;
use crate::big_picture::components::game_context_menu_items::{
    ConcealItem, LibraryMenuHandlers, library_game_items,
};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::nav::{self, Handler};

/// The open menu: its game, where it opened and what gets the focus back.
pub struct ContextMenu {
    pub game_id: String,
    pub at: (f32, f32),
    pub restore_focus_id: String,
}

/// An action waiting for its confirmation.
#[derive(Clone)]
pub struct Pending {
    remove_files: bool,
    game: LibraryGame,
    restore_focus_id: Option<String>,
    /// The archive the files came from is still there, and whether it goes
    /// too.
    archive: Option<bool>,
}

/// The pending action's state on the page.
#[derive(Default)]
pub struct PendingState {
    pending: Option<Pending>,
    motion: ModalMotion,
    submitting: bool,
}

impl LibraryPage {
    /// The library game's context menu, over the window.
    pub(super) fn render_context_menu(&mut self, window: &mut Window) -> Option<AnyElement> {
        let menu = self.context_menu.as_ref()?;
        let game: LibraryGame = self.data.row(&menu.game_id)?.game.clone();
        let this = self.this.clone();
        // the menu gives the focus back itself (restore_focus_id)
        let close = page_handler(&this, |page, window, _| {
            page.close_context_menu(false, window)
        });
        let with_game =
            |f: fn(&mut LibraryPage, &LibraryGame, &mut Window, &mut Context<BigPicture>)| {
                let game = game.clone();
                page_handler(&this, move |page, window, cx| f(page, &game, window, cx))
            };
        let view_achievements = (game.number("achievementCount").unwrap_or(0.) > 0.).then(|| {
            let path =
                hydra_bp_data::helpers::game::game_achievements_path(game.shop(), game.object_id());
            Handler::new(move |_, cx| {
                crate::big_picture::navigate(&path, cx);
            })
        });
        let items = library_game_items(
            &game,
            LibraryMenuHandlers {
                launch_or_download: super::launch_or_download(&game, Some(&menu.restore_focus_id)),
                toggle_favorite: super::favorite_handler(&game),
                view_achievements,
                share: None,
                // Options: the game settings modal
                options: Some(with_game(|page, game, _, cx| {
                    page.settings_modal.open(game, cx);
                    page.settings_modal.set_unmount_on_close(true);
                })),
                collection: Some(with_game(|page, game, window, cx| {
                    page.open_picker(game.id(), window, cx)
                })),
                conceal: Some(ConcealItem {
                    concealed: self.is_concealed(game.id()),
                    disabled: !crate::app::api().is_logged_in(),
                    toggle: with_game(|page, game, _, _| page.toggle_concealed(game)),
                }),
                uninstall: Some(with_game(|page, game, _, _| {
                    page.request_pending(game, true)
                })),
                remove_from_library: Some(with_game(|page, game, _, _| {
                    page.request_pending(game, false)
                })),
            },
            self.favorite_loading.as_deref() == Some(game.id()),
        );
        Some(
            SharedContextMenu {
                key: "library".into(),
                items,
                position: menu.at,
                on_close: close,
                restore_focus_id: Some(menu.restore_focus_id.clone()),
            }
            .render(window),
        )
    }

    /// Asks to remove the game's files, or the game from the library.
    fn request_pending(&mut self, game: &LibraryGame, remove_files: bool) {
        self.pending.pending = Some(Pending {
            remove_files,
            game: game.clone(),
            restore_focus_id: self
                .context_menu
                .as_ref()
                .map(|m| m.restore_focus_id.clone()),
            archive: (remove_files
                && crate::big_picture::layout::sidebar::keeps_source_archive(game))
            .then_some(false),
        });
        self.pending.submitting = false;
        self.pending.motion = ModalMotion::new();
        self.pending.motion.set_visible(true, Instant::now());
    }

    /// Closes the pending action's confirmation, unmounted at once.
    fn close_pending(&mut self, window: &mut Window) {
        let Some(action) = self.pending.pending.take() else {
            return;
        };
        self.pending.submitting = false;
        self.pending.motion.hide_now();
        if let Some(id) = action.restore_focus_id {
            nav::request_focus_when_available(&id, window);
        }
    }

    /// Runs the pending action: the real removal (never pressed in tests).
    fn confirm_pending(&mut self) {
        let Some(action) = self.pending.pending.clone() else {
            return;
        };
        if self.pending.submitting {
            return;
        }
        self.pending.submitting = true;
        let this = self.this.clone();
        let remove_files = action.remove_files;
        let removed = action.game.clone();
        let title = action.game.title().to_string();
        crate::big_picture::layout::sidebar::execute_pending_action(
            &action.game,
            remove_files,
            action.archive == Some(true),
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    match result {
                        Ok(()) => {
                            if !remove_files {
                                let (toast_title, options) =
                                    crate::big_picture::layout::sidebar::removed_toast(&removed);
                                root.toast_show(
                                    hydra_bp_data::toast::ToastType::Success,
                                    toast_title,
                                    options,
                                    cx,
                                );
                            }
                            let state = &mut root.pages.library.pending;
                            let restore = state.pending.take().and_then(|a| {
                                a.remove_files.then_some(a.restore_focus_id).flatten()
                            });
                            state.submitting = false;
                            state.motion.hide_now();
                            if let Some(id) = restore {
                                cx.defer(move |cx| {
                                    if let Some(window) = crate::big_picture::window() {
                                        let _ = window.update(cx, |_, window, _| {
                                            nav::request_focus_when_available(&id, window);
                                        });
                                    }
                                });
                            }
                        }
                        Err(error) => {
                            log::error!("Failed to execute library action: {error}");
                            root.toast_show(
                                hydra_bp_data::toast::ToastType::Error,
                                "Failed to update library".into(),
                                hydra_bp_data::toast::ToastOptions {
                                    message: Some(title.clone()),
                                    ..Default::default()
                                },
                                cx,
                            );
                            root.pages.library.pending.submitting = false;
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The pending action's confirmation modal (in the modal layer).
    pub(super) fn render_pending(&mut self, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        let Some(action) = self.pending.pending.clone() else {
            return;
        };
        let this = self.this.clone();
        let title = action.game.title().to_string();
        let modal = ConfirmationModal {
            layer_id: "library-pending-action-confirmation".into(),
            title: if action.remove_files {
                "Remove downloaded files?".into()
            } else {
                "Remove from library?".into()
            },
            description: if action.remove_files {
                "This deletes the downloaded game files from disk.".into()
            } else {
                format!("Remove {title} from your library. Downloaded files will not be deleted.")
                    .into()
            },
            confirm_label: if action.remove_files {
                "Remove files".into()
            } else {
                "Remove".into()
            },
            cancel_label: "Cancel".into(),
            on_close: page_handler(&this, |page, window, _| page.close_pending(window)),
            on_confirm: page_handler(&this, |page, _, _| page.confirm_pending()),
            loading: self.pending.submitting,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render_with_source_archive(
            &self.pending.motion,
            action.archive.map(|checked| {
                let this = this.clone();
                confirmation::SourceArchiveOption {
                    checked,
                    on_change: std::rc::Rc::new(move |checked, _, cx| {
                        let _ = this.update(cx, |root, cx| {
                            if let Some(action) = &mut root.pages.library.pending.pending {
                                action.archive = Some(checked);
                            }
                            cx.notify();
                        });
                    }),
                }
            }),
            window,
        );
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }
}
/// Plays an installed game.
pub(in crate::big_picture::pages) fn launch_handler(game: &LibraryGame) -> Handler {
    let game = game.clone();
    Handler::new(move |_, cx| {
        if !hydra_bp_data::library_page::is_playable(&game) {
            // callers with a game that may not be installed use
            // `launch_or_download` (the download modal); this one only
            // launches (the downloads page's completed row)
            return;
        }
        // the downloads page's launch, with nothing to fall back to
        crate::big_picture::layout::sidebar::launch_library_game(&game, cx);
    })
}
