//! The download modal's Epic option and the Epic install modal, on the
//! main window's install state (`game::epic_install::EpicInstall` and its
//! `request_options`, `request_free_space`, `start_download`).
//!
//! Safety: opening the modal asks for the install options, which waits for
//! the managed Epic services and prepares each build through Legendary (a
//! process, the Epic API with the account's tokens). A test run never asks
//! (`request_options` answers "api-unavailable" in test mode, or the dev
//! sample of `HYDRA_DEV_EPIC_INSTALL`), and Add to queue / Download are
//! never pressed (`start_download` is blocked in test mode too).

use std::time::Instant;

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::{Access, DownloadGameModal, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::modal::{Modal, ModalStyle, layer_portal};
use crate::big_picture::nav::{Handler, elements::Group};
use crate::big_picture::theme;
use crate::game::epic_install::{self as shared, EpicAccess, EpicInstall};

pub(super) const OPTION_ID: &str = "download-game-modal-epic-option";

fn state(access: Access) -> EpicAccess<BigPicture> {
    shared::epic_access(move |root: &mut BigPicture| access(root).epic.as_mut())
}

fn bytes(value: Option<u64>) -> String {
    value.map_or_else(
        || "\u{2014}".into(),
        |b| crate::data::format_bytes(b as f64),
    )
}

impl DownloadGameModal {
    /// The Epic option's game: the library group's Epic import in the
    /// current link while managed installs are available;
    /// `HYDRA_DEV_EPIC_INSTALL` shows it on any game (the main window's
    /// dev sample). The member to install.
    pub(super) fn epic_member(&self) -> Option<LibraryGame> {
        let dev = std::env::var_os("HYDRA_DEV_EPIC_INSTALL").is_some();
        let (shop, object_id) = (self.game.shop.clone(), self.game.object_id.clone());
        let member = crate::big_picture::library::with_store(|store| {
            hydra_bp_data::library::find_library_game_presentation(
                &store.download_library(),
                &shop,
                &object_id,
                &[],
            )
        })
        .and_then(|p| shared::epic_member(&p.members).cloned());
        match member {
            Some(member)
                if shared::installation_available() && shared::in_current_scope(&member) =>
            {
                Some(member)
            }
            None if dev => {
                let mut game = serde_json::Map::new();
                game.insert("objectId".into(), Value::from(object_id));
                game.insert("title".into(), Value::from(self.game.title.clone()));
                Some(LibraryGame(game.into()))
            }
            _ => None,
        }
    }

    /// The Epic option picked: the install modal opens and asks for the
    /// options.
    pub(super) fn open_epic(&mut self, member: LibraryGame) {
        let dev = std::env::var_os("HYDRA_DEV_EPIC_INSTALL").is_some();
        let mut install = EpicInstall::new(&member, self.game.title.clone(), dev);
        let access = self.access;
        let host = crate::big_picture::root().map(|r| r.downgrade());
        let Some(host) = host else { return };
        shared::request_options(&mut install, host.clone(), state(access));
        // the install path: the downloads path preference, else the
        // default folder
        let path = crate::app::preferences()
            .get("downloadsPath")
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .unwrap_or_else(crate::services::prefs::default_downloads_path);
        shared::request_free_space(&mut install, path, host, state(access));
        self.epic = Some(install);
        self.epic_motion.set_visible(true, Instant::now());
    }

    fn close_epic(&mut self) {
        if let Some(e) = self.epic.as_mut() {
            e.cancel();
        }
        self.epic_motion.set_visible(false, Instant::now());
    }

    /// The Epic install modal.
    pub(super) fn render_epic(&mut self, window: &mut Window) {
        let now = Instant::now();
        if !self.epic_motion.mounted(now) {
            if !self.epic_motion.visible() {
                self.epic = None;
            }
            return;
        }
        let Some(e) = self.epic.as_ref() else { return };
        let access = self.access;
        let loading = e.loading();
        let starting = e.starting();
        let options: Vec<(String, String)> = e
            .options()
            .iter()
            .map(|o| (o.artifact_id.clone(), o.platform.clone()))
            .collect();
        let selected = e.selected();
        let has_option = e.option_selected().is_some();
        let (download_size, disk_size) = e.choice_sizes();
        let extras = e.extras();
        let error = e.error().map(str::to_string);
        let path = e.path().to_string();
        let free = e.free();
        let insufficient = free.zip(download_size).is_some_and(|(f, d)| f < d);
        let disabled =
            loading || starting || !has_option || e.connection_id().is_none() || path.is_empty();
        let title = e.title().to_string();
        let modal = Modal {
            layer_id: "epic-install-modal".into(),
            title: tr("game_details.download_on_epic"),
            description: Some(title.into()),
            initial_focus_id: None,
            on_close: Handler::new(move |_, cx| update(access, cx, |m| m.close_epic())),
            close_on_backdrop: true,
            close_on_b: true,
            busy: false,
            style: ModalStyle::default(),
            cover_image: None,
        }
        .render(&self.epic_motion, window, move |window| {
            Group::vertical("epic-install-modal-region").scope(|| {
                let mut col = div().flex().flex_col().gap(px(20.));
                let text = |s: gpui::SharedString| {
                    div()
                        .text_size(px(16.))
                        .line_height(theme::normal_line_height(16.))
                        .text_color(theme::text())
                        .child(s)
                };
                if loading {
                    col = col.child(text(tr("game_details.epic_preparing_install")));
                }
                if !options.is_empty() {
                    let mut list = vec![DropdownOption::new(
                        "",
                        tr("game_details.epic_select_build"),
                    )];
                    for (i, (artifact, platform)) in options.iter().enumerate() {
                        list.push(DropdownOption::new(
                            i.to_string(),
                            format!("{artifact} ({platform})"),
                        ));
                    }
                    col = col.child(
                        DropdownSelect::new(
                            "epic-install-build",
                            selected.map(|i| i.to_string()).unwrap_or_default(),
                            list,
                            move |value, _, cx| {
                                let index = value.parse::<usize>().ok();
                                update(access, cx, |m| {
                                    if let Some(e) = m.epic.as_mut() {
                                        e.select_option(index);
                                    }
                                })
                            },
                        )
                        .label(tr("game_details.epic_install_build"))
                        .disabled(starting)
                        .render(window),
                    );
                }
                if has_option {
                    col = col.child(text(tr_with(
                        "game_details.epic_install_sizes",
                        &[
                            ("download", bytes(download_size).into()),
                            ("disk", bytes(disk_size).into()),
                        ],
                    )));
                }
                if !extras.is_empty() {
                    // the extras, shown open (no accordion header or
                    // collapse here)
                    let total = extras.iter().filter(|x| !x.4).count();
                    let chosen = extras.iter().filter(|x| !x.4 && x.5).count();
                    col = col.child(text(tr("game_details.epic_extras_title")));
                    col = col.child(
                        Checkbox::new("epic-install-extras-all", chosen == total)
                            .block(true)
                            .label(tr("game_details.epic_select_all"))
                            .secondary_text(format!("{chosen}/{total}"))
                            .disabled(starting)
                            .on_change(move |checked, _, cx| {
                                update(access, cx, |m| {
                                    if let Some(e) = m.epic.as_mut() {
                                        e.set_all_extras(checked);
                                    }
                                })
                            })
                            .render(),
                    );
                    for (dlc, id, name, size, installed, checked) in extras.iter().cloned() {
                        let secondary = if installed {
                            tr("game_details.epic_dlc_installed")
                        } else {
                            tr_with(
                                "game_details.epic_selection_size",
                                &[("size", crate::data::format_bytes(size as f64).into())],
                            )
                        };
                        let toggle_id = id.clone();
                        col = col.child(
                            Checkbox::new(format!("epic-install-extra-{id}"), checked)
                                .block(true)
                                .label(name)
                                .secondary_text(secondary)
                                .disabled(installed || starting)
                                .on_change(move |checked, _, cx| {
                                    let id = toggle_id.clone();
                                    update(access, cx, |m| {
                                        if let Some(e) = m.epic.as_mut() {
                                            e.toggle_extra(dlc, &id, checked);
                                        }
                                    })
                                })
                                .render(),
                        );
                    }
                }
                if insufficient {
                    col = col.child(text(tr("game_details.epic_not_enough_space")));
                }
                // the download path, read-only
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(text(tr("game_details.download_path")))
                        .child(
                            div()
                                .px(px(16.))
                                .py(px(12.))
                                .rounded(px(8.))
                                .bg(theme::secondary())
                                .border_1()
                                .border_color(theme::secondary_border())
                                .text_color(theme::text_secondary())
                                .child(path.clone()),
                        ),
                );
                col = col.child(
                    Button::new(
                        "epic-install-select-folder",
                        tr("game_details.select_folder"),
                    )
                    .variant(Variant::Secondary)
                    .disabled(starting)
                    .on_click(Handler::new(move |_, cx| choose_directory(access, cx)))
                    .render(window),
                );
                if let Some(error) = error.clone() {
                    let key = shared::managed_error_key(&error);
                    col = col.child(text(tr(&key))).child(
                        Button::new("epic-install-retry", tr("game_details.epic_retry"))
                            .variant(Variant::Secondary)
                            .disabled(loading || starting)
                            .on_click(Handler::new(move |_, cx| retry(access, cx)))
                            .render(window),
                    );
                    if key.starts_with("settings.") {
                        col = col.child(
                            Button::new("epic-install-integrations", tr("settings.integrations"))
                                .variant(Variant::Secondary)
                                .on_click(Handler::new(move |_, cx| {
                                    update(access, cx, |m| {
                                        m.close_epic();
                                        m.close();
                                    });
                                    crate::big_picture::navigate("/settings?tab=integrations", cx);
                                }))
                                .render(window),
                        );
                    }
                }
                // Add to queue / Download: the Epic download (never
                // pressed in a test; blocked in test mode)
                let actions = Group::horizontal("epic-install-actions").scope(|| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            Button::new(
                                "epic-install-add-to-queue",
                                tr("game_details.add_to_queue"),
                            )
                            .variant(Variant::Secondary)
                            .disabled(disabled)
                            .loading(starting)
                            .on_click(Handler::new(move |_, cx| start(access, true, cx)))
                            .render(window),
                        )
                        .child(
                            Button::new("epic-install-download", tr("game_details.download"))
                                .disabled(disabled)
                                .loading(starting)
                                .on_click(Handler::new(move |_, cx| start(access, false, cx)))
                                .render(window),
                        )
                        .into_any_element()
                });
                col.child(actions).into_any_element()
            })
        });
        if let Some(modal) = modal {
            layer_portal(modal);
        }
    }
}

fn host() -> Option<gpui::WeakEntity<BigPicture>> {
    crate::big_picture::root().map(|r| r.downgrade())
}

/// Asks for the install options again.
fn retry(access: Access, cx: &mut gpui::App) {
    let Some(host) = host() else { return };
    update(access, cx, |m| {
        if let Some(e) = m.epic.as_mut() {
            shared::request_options(e, host, state(access));
        }
    });
}

/// Starts (or queues) the Epic download; once it starts, both modals close
/// and the library reloads.
fn start(access: Access, add_to_queue_only: bool, cx: &mut gpui::App) {
    let Some(host) = host() else { return };
    update(access, cx, |m| {
        if let Some(e) = m.epic.as_mut() {
            shared::start_download(
                e,
                add_to_queue_only,
                host,
                state(access),
                started_for(access),
                |_, _| {},
            );
        }
    });
}

/// Once started: the install modal and the download modal close, the
/// library reloads.
fn started_for(
    access: Access,
) -> impl FnOnce(&mut BigPicture, &mut gpui::Context<BigPicture>) + Send + 'static {
    move |root, cx| {
        let modal = access(root);
        modal.close_epic();
        modal.close();
        crate::shell::reload_library(cx);
    }
}

/// A folder dialog for the install path (a test run never opens one).
fn choose_directory(access: Access, cx: &mut gpui::App) {
    if hydra_core::test_mode::block("the Epic install folder picker") {
        return;
    }
    let current = {
        let mut out = String::new();
        update(access, cx, |m| {
            out = m
                .epic
                .as_ref()
                .map(|e| e.path().to_string())
                .unwrap_or_default()
        });
        out
    };
    crate::ui_thread::spawn(
        "bp-epic-install-folder",
        move || {
            crate::services::file_dialog::FileDialog::new()
                .set_directory(&current)
                .pick_folder()
        },
        move |picked, cx| {
            let (Some(picked), Some(host)) = (picked, host()) else {
                return;
            };
            let path = picked.to_string_lossy().into_owned();
            update(access, cx, |m| {
                if let Some(e) = m.epic.as_mut() {
                    shared::request_free_space(e, path, host, state(access));
                }
            });
        },
    );
}
