//! The download modal's options: the chosen repack, the downloader (the
//! shell's segmented `Tabs` with rich labels), the download folders, the
//! extraction checkboxes and Start Download / Add to Queue.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*,
    px,
};
use hydra_bp_data::helpers::downloaders::downloader_availability_options;
use hydra_core::repacks::Downloader;
use serde_json::Value;

use super::files::FILES_ID;
use super::folders::{For, Verdict, folders_label};
use super::{DownloadGameModal, handler, update};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant as TabsVariant};
use crate::big_picture::components::tv_dialog::{
    Hint, Pad, Rows, Sizes, Tone, TvButton, bumper_glyph, game_row, game_row_with, hints, notice,
};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::nav::{
    self, Handler,
    elements::{Group, region_probe},
};
use crate::big_picture::theme;
use crate::game::torrent_files::{self, Choice};

const EXTRACT_ID: &str = "download-game-modal-automatic-extract";
const DELETE_ARCHIVE_ID: &str = "download-game-modal-delete-archive";
const START_ID: &str = "download-game-modal-start";
const REGION_ID: &str = "download-game-modal-options-region";

/// A downloader's display name.
fn downloader_name(downloader: Downloader) -> &'static str {
    match downloader {
        Downloader::RealDebrid => "Real-Debrid",
        Downloader::Torrent => "Torrent",
        Downloader::Gofile => "Gofile",
        Downloader::PixelDrain => "PixelDrain",
        Downloader::Datanodes => "Datanodes",
        Downloader::Mediafire => "Mediafire",
        Downloader::TorBox => "TorBox",
        Downloader::Hydra => "Nimbus",
        Downloader::FuckingFast => "FuckingFast",
        Downloader::VikingFile => "VikingFile",
        Downloader::Rootz => "Rootz",
        Downloader::Premiumize => "Premiumize",
        Downloader::AllDebrid => "AllDebrid",
        Downloader::ArchiveOrg => "Archive.org",
        Downloader::Epic => "Epic Games",
        Downloader::FileKeeper => "FileKeeper",
    }
}

impl DownloadGameModal {
    /// The downloaders the repack can use (`downloader_availability_options`,
    /// available ones only) and the one to show selected.
    fn downloaders(&mut self) -> Vec<(Downloader, Option<String>)> {
        let Some(option) = self.selected_option.as_ref().and_then(Value::as_object) else {
            return Vec::new();
        };
        let preferences = crate::app::preferences();
        let subscribed = crate::services::library_sync::has_active_subscription();
        let available: Vec<(Downloader, Option<String>)> = downloader_availability_options(
            option,
            preferences.as_object(),
            &crate::services::features::enabled_downloaders(),
            subscribed,
        )
        .into_iter()
        .filter(|o| o.is_available)
        .map(|o| (o.downloader, o.available_uri))
        .collect();
        // the current pick while it is available, else the debrid services first,
        // else the first
        let keep = self
            .downloader
            .filter(|d| available.iter().any(|(a, _)| a == d));
        self.downloader = keep.or_else(|| {
            [
                Downloader::RealDebrid,
                Downloader::Premiumize,
                Downloader::AllDebrid,
                Downloader::TorBox,
            ]
            .into_iter()
            .find(|d| available.iter().any(|(a, _)| a == d))
            .or_else(|| available.first().map(|(d, _)| *d))
        });
        let source = available
            .iter()
            .find(|(d, _)| Some(*d) == self.downloader)
            .and_then(|(d, uri)| Some((*d, uri.clone()?)))
            .filter(|(d, uri)| torrent_files::can_choose(*d, uri, &preferences));
        self.files.set_source(source);
        available
    }

    pub(super) fn render_options(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let access = self.access;
        let sizes = Sizes::of(window);
        let locked = self.submitting;
        self.clear_files_search(window, cx);
        let downloaders = self.downloaders();
        let has_source = downloaders
            .iter()
            .any(|(d, uri)| Some(*d) == self.downloader && uri.is_some());
        let verdict = self.verdict(For::Download);
        let fits = verdict.is_some_and(|v| !v.blocks());
        let can_start = has_source && fits;

        let mut rows = self.folder_rows(For::Download);
        if self.files.can_open() {
            rows.insert(0, vec![FILES_ID.into()]);
        }
        rows.push(vec![EXTRACT_ID.into()]);
        rows.push(vec![DELETE_ARCHIVE_ID.into()]);
        if can_start {
            rows.push(vec![START_ID.into()]);
        }
        let rows = Rows::new(rows).columns();
        // Start, or what stops it (once: a folder picked later keeps the
        // focus)
        let first = if can_start {
            START_ID.to_string()
        } else if self.files.choice() == Choice::Nothing {
            FILES_ID.to_string()
        } else {
            self.folder_with_room(For::Download)
        };
        // the list came: there is nothing to choose, or it doesn't fit
        let current = nav::current_focus_id();
        if (current.as_deref() == Some(FILES_ID) && !self.files.can_open())
            || (current.as_deref() == Some(START_ID) && !can_start)
        {
            nav::request_focus_when_available(&first, window);
        }
        let focus = if std::mem::replace(&mut self.options_focused, true) {
            String::new()
        } else {
            first
        };

        let tabs = if downloaders.is_empty() {
            notice(
                Tone::Error,
                exact("No download methods are available for your current setup."),
                &sizes,
            )
        } else {
            self.render_downloader_tabs(&downloaders, locked, &sizes, window, cx)
        };
        let label = |text: SharedString| {
            div()
                .text_size(px(sizes.small))
                .line_height(px(sizes.small * 1.4))
                .text_color(theme::text_secondary())
                .child(text)
        };
        let folders_label = folders_label(self);
        Group::vertical(REGION_ID).scope(|| {
            let about = self.render_about(&focus, locked, &sizes, &rows, window);
            let folders = self.render_folders(For::Download, &focus, locked, &sizes, &rows, window);
            let checkbox = |id: &str, text: &str, checked: bool, extract: bool| {
                TvButton::new(id, exact(text))
                    .checkbox(checked)
                    .disabled(locked)
                    .on_click(handler(access, move |m, _| {
                        if extract {
                            m.extract_touched = true;
                            m.extract = !checked;
                        } else {
                            m.delete_touched = true;
                            m.delete_archives = !checked;
                        }
                    }))
            };
            let extract = checkbox(
                EXTRACT_ID,
                "Automatically extract downloaded files",
                self.extract,
                true,
            )
            .render(&sizes, &rows, window);
            let delete = checkbox(
                DELETE_ARCHIVE_ID,
                "Always delete archive files after extraction",
                self.delete_archives,
                false,
            )
            .render(&sizes, &rows, window);
            let mut start = TvButton::new(
                START_ID,
                exact(if self.has_active_download {
                    "Add to Queue"
                } else {
                    "Start Download"
                }),
            )
            .icon("download-simple")
            .loading(self.submitting)
            .disabled(!can_start)
            .on_click(Handler::new(move |_, cx| start_download(access, cx)));
            if focus == START_ID {
                start = start.steal_focus();
            }
            let start = start.render(&sizes, &rows, window);
            let gap = sizes.gap * super::PARTS_GAP;
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(gap))
                .w_full()
                .min_w_0()
                .min_h_0()
                .child(region_probe(REGION_ID))
                .child(div().flex_none().child(about))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .flex_col()
                        .gap(px(8.))
                        .child(label(exact("Downloader")))
                        .child(tabs),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_shrink(1.)
                        .min_h_0()
                        .gap(px(8.))
                        .child(label(folders_label).flex_none())
                        .child(folders),
                )
                .children(
                    verdict
                        .and_then(|v| v.line(&sizes))
                        .map(|line| div().flex_none().child(line)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .flex_col()
                        .gap(px(sizes.gap / 2.))
                        .child(extract)
                        .child(delete),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .gap(px(sizes.gap))
                        .child(hints(
                            vec![
                                Hint::new(Pad::Confirm, "Select"),
                                Hint::new(Pad::Back, "Back"),
                            ],
                            &sizes,
                        ))
                        .child(start),
                )
                .into_any_element()
        })
    }

    pub(super) fn game_picture(&self) -> Option<String> {
        let id = format!("{}:{}", self.game.shop, self.game.object_id);
        crate::big_picture::prompts::record(&id)
            .as_ref()
            .and_then(crate::big_picture::prompts::picture)
            .or_else(|| self.game.library_hero_image_url.clone())
    }

    /// The game's console and the chosen option with its size.
    pub(super) fn about_line(&self) -> SharedString {
        let option = self
            .selected_option
            .as_ref()
            .and_then(|o| o.get("title"))
            .and_then(Value::as_str)
            .filter(|title| *title != self.game.title)
            .map(str::to_string);
        // the size as its source writes it
        let size = self
            .option_size()
            .and_then(|_| self.selected_option.as_ref()?.get("fileSize")?.as_str())
            .map_or_else(|| exact("Size not known").to_string(), str::to_string);
        self.game
            .platform
            .clone()
            .into_iter()
            .chain(option)
            .chain([size])
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
            .into()
    }

    /// The game, and the button that chooses its files.
    fn render_about(
        &self,
        focus: &str,
        locked: bool,
        sizes: &Sizes,
        rows: &Rows,
        window: &mut Window,
    ) -> AnyElement {
        let (picture, title) = (self.game_picture(), self.game.title.clone().into());
        let detail = self.about_line();
        match self.files_button(focus, locked, sizes, rows, window) {
            Some(button) => game_row_with(picture, title, detail, button.into(), sizes, window),
            None => game_row(picture, title, detail, sizes, window),
        }
    }

    /// The downloader tabs (`.download-game-modal__downloader-tabs`): the
    /// shell's segmented `Tabs`, their items not focusable, the indicator
    /// animated once a downloader was picked. The labels carry the Nimbus star
    /// and the selected check.
    fn render_downloader_tabs(
        &mut self,
        downloaders: &[(Downloader, Option<String>)],
        locked: bool,
        sizes: &Sizes,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyElement {
        let access = self.access;
        let glyph = (sizes.small * 0.9).round();
        let items = downloaders
            .iter()
            .map(|(downloader, _)| {
                let downloader = *downloader;
                let name = downloader_name(downloader);
                TabsItem::new(format!("{}", downloader as i32), name)
                    .disabled(locked)
                    .label_element(move |state, _| {
                        // .download-game-modal__downloader-option-label:
                        // 16 | 1fr | 16
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::spacing(2.)))
                            .w_full()
                            .child(
                                div()
                                    .w(px(glyph))
                                    .flex_none()
                                    .when(downloader == Downloader::Hydra, |d| {
                                        d.child(icon("star-fill", glyph, theme::text()))
                                    }),
                            )
                            .child(div().flex_1().min_w_0().flex().justify_center().child(name))
                            .child(
                                div()
                                    .w(px(glyph))
                                    .h(px(glyph))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    // the check's spring presence is instant
                                    .when(state.active, |d| {
                                        d.child(icon("check-circle-fill", glyph, theme::text()))
                                    }),
                            )
                            .into_any_element()
                    })
            })
            .collect();
        let value = self
            .downloader
            .map(|d| format!("{}", d as i32))
            .unwrap_or_default();
        let list: Vec<Downloader> = downloaders.iter().map(|(d, _)| *d).collect();
        let mut tabs = Tabs::new(
            "download-game-modal-downloader",
            items,
            value,
            move |value, _, cx| {
                let Some(downloader) = list
                    .iter()
                    .copied()
                    .find(|d| format!("{}", *d as i32) == value)
                else {
                    return;
                };
                update(access, cx, move |m| {
                    if m.submitting {
                        return;
                    }
                    m.tabs_interacted = true;
                    m.downloader = Some(downloader);
                });
            },
        )
        .variant(TabsVariant::Segmented)
        .items_focusable(false);
        tabs.animate_segmented_indicator = self.tabs_interacted;
        tabs.label_fill = true;
        tabs.text_size = sizes.small;
        // LB and RB change the downloader from anywhere in the options
        tabs.parent_region_id = Some(REGION_ID.into());
        let tabs = tabs
            .render(window, cx)
            .unwrap_or_else(|| div().into_any_element());
        let several = downloaders.len() > 1;
        div()
            .flex()
            .items_center()
            .gap(px(sizes.gap / 2.))
            .w_full()
            .children(several.then(|| bumper_glyph(false, sizes)))
            .child(div().flex_1().min_w_0().child(tabs))
            .children(several.then(|| bumper_glyph(true, sizes)))
            .into_any_element()
    }
}
/// Starts the download (`services::downloads::start`), or queues it
/// (`services::downloads::add_to_queue`) while another one runs; closes on
/// success, an error toast otherwise.
/// A real download: never pressed in tests.
fn start_download(access: super::Access, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let request = root.update(cx, |root, cx| {
        let m = access(root);
        // also says whose files are chosen
        let downloaders = m.downloaders();
        let downloader = m.downloader?;
        let option = m.selected_option.clone()?;
        let map = option.as_object()?;
        if m.submitting || m.verdict(For::Download).is_none_or(Verdict::blocks) {
            return None;
        }
        let (file_indices, selected_files_size) = m.files.for_start()?;
        let uri = downloaders
            .into_iter()
            .find(|(d, _)| *d == downloader)
            .and_then(|(_, uri)| uri)?;
        let parts = map
            .get("uriGroups")
            .and_then(Value::as_array)
            .and_then(|groups| {
                groups
                    .iter()
                    .filter_map(Value::as_array)
                    .find(|g| g.first().and_then(Value::as_str) == Some(uri.as_str()))
                    .map(|g| {
                        g.iter()
                            .filter_map(|p| p.as_str().map(str::to_string))
                            .collect()
                    })
            });
        let payload = hydra_downloads::manager::StartPayload {
            object_id: m.game.object_id.clone(),
            title: m.game.title.clone(),
            shop: m.game.shop.clone(),
            download_path: m.path.clone(),
            downloader,
            uri,
            parts,
            automatically_extract: m.extract,
            automatically_delete_archive_files: m.delete_archives,
            file_size: map
                .get("fileSize")
                .and_then(Value::as_str)
                .map(str::to_string),
            file_indices,
            selected_files_size,
        };
        m.submitting = true;
        m.refresh_active_download(cx);
        let queue = m.has_active_download;
        cx.notify();
        Some((payload, queue, m.session))
    });
    let Some((payload, queue, session)) = request else {
        return;
    };
    let done = move |result: Result<(), String>, cx: &mut gpui::App| {
        update(access, cx, |m| {
            if m.session != session {
                return;
            }
            m.submitting = false;
            if result.is_ok() {
                m.close();
            }
        });
        if let Err(error) = result {
            let message = if error.starts_with("download_error_") {
                crate::app::tr(&format!("game_details.{error}")).to_string()
            } else {
                error
            };
            crate::big_picture::components::toast::show_error(
                "Download failed",
                hydra_bp_data::toast::ToastOptions {
                    message: Some(message),
                    color: Some("var(--error)".into()),
                    fallback_visual: Some(hydra_bp_data::toast::FallbackVisual::Downloads),
                    ..Default::default()
                },
                cx,
            );
        }
    };
    if queue {
        crate::services::downloads::add_to_queue(payload, done, cx);
    } else {
        crate::services::downloads::start(payload, done, cx);
    }
}
