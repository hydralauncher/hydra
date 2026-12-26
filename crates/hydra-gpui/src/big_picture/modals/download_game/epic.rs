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

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::folders::For;
use super::{Access, DownloadGameModal, handler, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::{
    Rows, Tick, Tone, TvButton, TvDialog, game_row, notice, scrolled,
};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::theme;
use crate::game::epic_install::{self as shared, EpicAccess, EpicInstall};

pub(super) const OPTION_ID: &str = "download-game-modal-epic-option";
const QUEUE_ID: &str = "epic-install-add-to-queue";
const DOWNLOAD_ID: &str = "epic-install-download";
const RETRY_ID: &str = "epic-install-retry";
const INTEGRATIONS_ID: &str = "epic-install-integrations";
const EXTRAS_ALL_ID: &str = "epic-install-extras-all";
const CHOICES_ID: &str = "epic-install-choices";
/// The dialog's height without its two lists (title, game, space line,
/// footer and the gaps).
const FIXED_HEIGHT: f32 = 460.;
/// The least height the two lists share, in a window too low for them.
const MIN_LISTS_HEIGHT: f32 = 240.;
/// The most of the window's height the folders take.
const MAX_FOLDERS_SHARE: f32 = 0.36;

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
        let builds: Vec<String> = e
            .options()
            .iter()
            .map(|o| format!("{} ({})", o.artifact_id, o.platform))
            .collect();
        let selected = e.selected();
        let has_option = e.option_selected().is_some();
        let (download_size, disk_size) = e.choice_sizes();
        let extras = e.extras();
        let error = e.error().map(shared::managed_error_key);
        let title: SharedString = e.title().to_string().into();
        let verdict = self.verdict(For::Epic);
        let fits = verdict.is_some_and(|v| !v.blocks());
        let can_start =
            !loading && has_option && e.connection_id().is_some() && fits && !e.path().is_empty();
        // the options are asked again, or the integration is set up
        let error_action = error.as_ref().map(|key| {
            let settings = key.starts_with("settings.");
            (RETRY_ID, settings.then_some(INTEGRATIONS_ID))
        });

        let several_builds = builds.len() > 1;
        let mut rows: Vec<Vec<String>> = Vec::new();
        if several_builds {
            rows.extend((0..builds.len()).map(|i| vec![build_id(i)]));
        }
        if !extras.is_empty() {
            rows.push(vec![EXTRAS_ALL_ID.into()]);
            rows.extend(extras.iter().filter(|x| !x.4).map(|x| vec![extra_id(&x.1)]));
        }
        let ready = !loading && error.is_none();
        if ready {
            rows.extend(self.folder_rows(For::Epic));
        }
        if let Some((retry, integrations)) = error_action {
            rows.push(
                [Some(retry), integrations]
                    .into_iter()
                    .flatten()
                    .map(str::to_string)
                    .collect(),
            );
        }
        if loading {
            rows.push(vec![DOWNLOAD_ID.into()]);
        } else if can_start {
            rows.push(vec![QUEUE_ID.into(), DOWNLOAD_ID.into()]);
        }
        let focus = if several_builds && !has_option {
            build_id(0)
        } else if can_start {
            DOWNLOAD_ID.to_string()
        } else {
            self.folder_with_room(For::Epic)
        };
        let mut footer = Vec::new();
        if error.is_none() {
            if !loading {
                footer.push(
                    TvButton::new(QUEUE_ID, tr("game_details.add_to_queue"))
                        .disabled(!can_start || starting)
                        .on_click(Handler::new(move |_, cx| start(access, true, cx))),
                );
            }
            // Add to queue / Download: the Epic download (never pressed in a
            // test; blocked in test mode). The button keeps the focus while
            // the options load.
            footer.push(
                TvButton::new(DOWNLOAD_ID, tr("game_details.download"))
                    .icon("download-simple")
                    .loading(loading || starting)
                    .disabled(!loading && !can_start)
                    .on_click(Handler::new(move |_, cx| start(access, false, cx))),
            );
        }
        let picture = self
            .game
            .library_hero_image_url
            .clone()
            .filter(|url| !url.is_empty());
        let modal = &*self;
        TvDialog {
            layer_id: "epic-install-modal",
            title: tr("game_details.download_on_epic"),
            initial_focus: if loading {
                DOWNLOAD_ID.into()
            } else if error.is_some() {
                RETRY_ID.into()
            } else {
                focus.clone()
            },
            back_label: "Close",
            on_close: Handler::new(move |_, cx| update(access, cx, |m| m.close_epic())),
            busy: false,
            narrow: false,
            rows: Rows::new(rows).columns(),
            footer,
        }
        .render(&self.epic_motion, window, move |sizes, rows, window| {
            let detail = if has_option {
                tr_with(
                    "game_details.epic_install_sizes",
                    &[
                        ("download", bytes(download_size).into()),
                        ("disk", bytes(disk_size).into()),
                    ],
                )
            } else {
                tr("game_details.epic_select_build")
            };
            if loading {
                return vec![game_row(
                    picture,
                    title,
                    tr("game_details.epic_preparing_install"),
                    sizes,
                    window,
                )];
            }
            if let (Some(key), Some((retry_id, integrations))) = (&error, error_action) {
                let mut buttons = vec![
                    TvButton::new(retry_id, tr("game_details.epic_retry"))
                        .steal_focus()
                        .on_click(Handler::new(move |_, cx| retry(access, cx)))
                        .render(sizes, rows, window),
                ];
                if let Some(id) = integrations {
                    buttons.push(
                        TvButton::new(id, tr("settings.integrations"))
                            .on_click(Handler::new(move |_, cx| {
                                update(access, cx, |m| {
                                    m.close_epic();
                                    m.close();
                                });
                                crate::big_picture::navigate("/settings?tab=integrations", cx);
                            }))
                            .render(sizes, rows, window),
                    );
                }
                return vec![
                    notice(Tone::Error, tr(key), sizes),
                    div()
                        .flex()
                        .gap(px(sizes.gap * 2. / 3.))
                        .children(buttons)
                        .into_any_element(),
                ];
            }
            let label = |text: SharedString| {
                div()
                    .text_size(px(sizes.small))
                    .line_height(px(sizes.small * 1.4))
                    .text_color(theme::text_secondary())
                    .child(text)
            };
            // the builds and the extras scroll in a box of their own
            let choices = nav::elements::in_scroll(CHOICES_ID, || {
                let mut list: Vec<AnyElement> = Vec::new();
                if several_builds {
                    list.push(label(tr("game_details.epic_install_build")).into_any_element());
                    for (i, build) in builds.iter().enumerate() {
                        let mut button = TvButton::new(build_id(i), build.clone())
                            .checkbox(selected == Some(i))
                            .disabled(starting)
                            .on_click(handler(access, move |m, _| {
                                if let Some(e) = m.epic.as_mut() {
                                    e.select_option(Some(i));
                                }
                            }));
                        if focus == build_id(i) {
                            button = button.steal_focus();
                        }
                        list.push(button.render(sizes, rows, window));
                    }
                }
                if !extras.is_empty() {
                    let total = extras.iter().filter(|x| !x.4).count();
                    let chosen = extras.iter().filter(|x| !x.4 && x.5).count();
                    list.push(label(tr("game_details.epic_extras_title")).into_any_element());
                    list.push(
                        TvButton::new(
                            EXTRAS_ALL_ID,
                            format!("{} ({chosen}/{total})", tr("game_details.epic_select_all")),
                        )
                        .checkbox(Tick::of(chosen, total))
                        .disabled(starting)
                        .on_click(handler(access, move |m, _| {
                            if let Some(e) = m.epic.as_mut() {
                                e.set_all_extras(chosen != total);
                            }
                        }))
                        .render(sizes, rows, window),
                    );
                    for (dlc, id, name, size, installed, checked) in extras.iter().cloned() {
                        let detail = if installed {
                            tr("game_details.epic_dlc_installed")
                        } else {
                            tr_with(
                                "game_details.epic_selection_size",
                                &[("size", crate::data::format_bytes(size as f64).into())],
                            )
                        };
                        list.push(
                            TvButton::new(extra_id(&id), format!("{name}, {detail}"))
                                .checkbox(checked)
                                .disabled(installed || starting)
                                .on_click(handler(access, move |m, _| {
                                    if let Some(e) = m.epic.as_mut() {
                                        e.toggle_extra(dlc, &id, !checked);
                                    }
                                }))
                                .render(sizes, rows, window),
                        );
                    }
                }
                (!list.is_empty()).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(sizes.gap / 2.))
                        .w_full()
                        .p(px(8.))
                        .children(list)
                        .into_any_element()
                })
            });
            let viewport = f32::from(window.viewport_size().height);
            // the two lists share the height the rest leaves
            let room = (viewport - FIXED_HEIGHT).max(MIN_LISTS_HEIGHT);
            let share = if choices.is_some() { room / 2. } else { room };
            let boxed = |id: &str, handle, content| {
                div()
                    .flex()
                    .flex_col()
                    .max_h(px(share.round()))
                    .child(scrolled(id, handle, 0., content))
                    .into_any_element()
            };
            let folders = modal.render_folders(For::Epic, &focus, starting, sizes, rows, window);
            let mut content = vec![game_row(picture, title, detail, sizes, window)];
            content.extend(choices.map(|list| boxed(CHOICES_ID, &modal.epic_scroll, list)));
            content.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .max_h(px(share.min(viewport * MAX_FOLDERS_SHARE).round()))
                    .child(label(exact("Download directory")).flex_none())
                    .child(folders)
                    .into_any_element(),
            );
            content.extend(verdict.filter(|_| has_option).and_then(|v| v.line(sizes)));
            content
        });
    }

    /// The Epic install's folder.
    pub(super) fn set_epic_path(&mut self, path: String) {
        let Some(host) = host() else { return };
        let access = self.access;
        if let Some(e) = self.epic.as_mut() {
            shared::request_free_space(e, path, host, state(access));
        }
    }
}

fn build_id(index: usize) -> String {
    format!("epic-install-build-{index}")
}

fn extra_id(id: &str) -> String {
    format!("epic-install-extra-{id}")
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
