//! The download modal's options: the chosen repack, the downloader (the
//! shell's segmented `Tabs` with rich labels), the download folders, the
//! extraction checkboxes and Start Download / Add to Queue.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_data::helpers::downloaders::downloader_availability_options;
use hydra_core::repacks::Downloader;
use serde_json::Value;

use super::{DownloadGameModal, handler, update};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::Button;
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant as TabsVariant};
use crate::big_picture::components::{css, exact, icon};
use crate::big_picture::modals::user_disk_item::UserDiskItem;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

const EXTRACT_ID: &str = "download-game-modal-automatic-extract";
const DELETE_ARCHIVE_ID: &str = "download-game-modal-delete-archive";
const START_ID: &str = "download-game-modal-start";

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

fn label(size: f32, weight: FontWeight, color: gpui::Rgba, text: SharedString) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
        .font_weight(weight)
        .text_color(color)
        .child(text)
}

/// A label over its secondary line (`gap: 4px`).
fn copy(title: &str, title_opacity: f32, description: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(theme::SPACING_UNIT))
        .w_full()
        .child(label(16., FontWeight::BOLD, theme::text(), exact(title)).opacity(title_opacity))
        .child(description)
}

impl DownloadGameModal {
    /// The downloaders the repack can use (`downloader_availability_options`,
    /// available ones only) and the one to show selected.
    fn downloaders(&mut self) -> Vec<(Downloader, Option<String>)> {
        let Some(option) = self.selected_option.as_ref().and_then(Value::as_object) else {
            return Vec::new();
        };
        let preferences = crate::app::preferences();
        let features: Vec<String> = [
            Downloader::RealDebrid,
            Downloader::TorBox,
            Downloader::Premiumize,
            Downloader::AllDebrid,
            Downloader::VikingFile,
            Downloader::Rootz,
            Downloader::ArchiveOrg,
        ]
        .iter()
        .filter_map(|d| hydra_bp_data::helpers::downloaders::feature_flag(*d))
        .filter(|flag| crate::services::features::enabled(flag))
        .map(str::to_string)
        .collect();
        let subscribed = crate::services::library_sync::has_active_subscription();
        let available: Vec<(Downloader, Option<String>)> = downloader_availability_options(
            option,
            preferences.as_object(),
            Some(&features),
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
        available
    }

    pub(super) fn render_options(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let access = self.access;
        let locked = self.submitting;
        let title = self
            .selected_option
            .as_ref()
            .and_then(|o| o.get("title"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let downloaders = self.downloaders();
        let selected = self.downloader;
        let selected_uri = downloaders
            .iter()
            .find(|(d, _)| Some(*d) == selected)
            .and_then(|(_, uri)| uri.clone());

        let chosen = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(theme::SPACING_UNIT))
            .w_full()
            .max_w(gpui::relative(0.8))
            .child(label(
                16.,
                FontWeight::BOLD,
                theme::text(),
                exact("Chosen Option"),
            ))
            .child(
                label(
                    14.,
                    FontWeight::NORMAL,
                    theme::text_secondary(),
                    title.into(),
                )
                .opacity(0.8),
            );

        let tabs = if downloaders.is_empty() {
            div()
                .w_full()
                .p(px(theme::spacing(3.)))
                .rounded(px(theme::spacing(2.)))
                // color-mix(secondary 80%, black 20%)
                .bg(theme::rgba8(16, 16, 16, 1.))
                .text_color(theme::text_secondary())
                .text_size(px(14.))
                .line_height(px(14. * 1.4))
                .child(exact(
                    "No download methods are available for your current setup.",
                ))
                .into_any_element()
        } else {
            self.render_downloader_tabs(&downloaders, locked, window, cx)
        };
        let downloader = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .max_w(px(720.))
            .child(copy(
                "Downloader",
                1.,
                label(
                    14.,
                    FontWeight::NORMAL,
                    theme::text_secondary(),
                    exact("Choose a download method"),
                )
                .opacity(0.8),
            ))
            .child(tabs);

        let count = self.directories.len();
        let disks = Group::grid("download-game-modal-directory-disks")
            .generated()
            .scope(|| {
                let mut rows: Vec<AnyElement> = Vec::new();
                let cards: Vec<AnyElement> = self
                    .directories
                    .iter()
                    .enumerate()
                    .map(|(index, directory)| {
                        let path = directory.path.clone();
                        let pick = handler(access, move |m, _| {
                            m.path_touched = true;
                            m.path = path.clone();
                        });
                        UserDiskItem {
                            focus_id: format!("download-game-modal-disk-{index}"),
                            title: exact(&directory.title),
                            path: directory.path.clone().into(),
                            free_bytes: directory.free,
                            total_bytes: directory.total,
                            selected: self.path == directory.path,
                            show_selected_indicator: true,
                            steal_focus_on_appear: index == 0,
                            disabled: locked,
                            on_click: Some(pick),
                            margin_top: theme::SPACING_UNIT,
                        }
                        .render()
                    })
                    .collect();
                // repeat(2, minmax(0, 1fr)); an odd last one spans both
                let mut cards = cards.into_iter();
                let mut index = 0;
                while index < count {
                    let full = count % 2 == 1 && index == count - 1;
                    if full {
                        rows.push(div().w_full().children(cards.next()).into_any_element());
                        index += 1;
                    } else {
                        let a = cards.next();
                        let b = cards.next();
                        rows.push(
                            div()
                                .flex()
                                .gap(px(theme::spacing(2.)))
                                .w_full()
                                .child(div().flex_1().min_w_0().children(a))
                                .child(div().flex_1().min_w_0().children(b))
                                .into_any_element(),
                        );
                        index += 2;
                    }
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .w_full()
                    .children(rows)
                    .into_any_element()
            });
        let directory = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .max_w(px(720.))
            .child(copy(
                "Download directory",
                0.8,
                div()
                    .flex()
                    .flex_wrap()
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .text_color(theme::text_secondary())
                    .child(exact(
                        "To create or change the default download folders, go to",
                    ))
                    .child(
                        div()
                            .pl(px(3.9))
                            .text_color(theme::text())
                            .child(exact("Settings")),
                    ),
            ))
            .child(disks);

        let checkbox = |id: &'static str, text: &str, checked: bool, extract: bool| {
            Checkbox::new(id, checked)
                .label(exact(text))
                .block(true)
                .disabled(locked)
                .on_change(move |value, _, cx| {
                    update(access, cx, |m| {
                        if extract {
                            m.extract_touched = true;
                            m.extract = value;
                        } else {
                            m.delete_touched = true;
                            m.delete_archives = value;
                        }
                    })
                })
                .render()
        };
        let checkboxes = div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .child(checkbox(
                EXTRACT_ID,
                "Automatically extract downloaded files",
                self.extract,
                true,
            ))
            .child(checkbox(
                DELETE_ARCHIVE_ID,
                "Always delete archive files after extraction",
                self.delete_archives,
                false,
            ));

        let disabled =
            self.submitting || self.path.is_empty() || selected.is_none() || selected_uri.is_none();
        let start = {
            let label = if self.has_active_download {
                "Add to Queue"
            } else {
                "Start Download"
            };
            let mut button = Button::new(START_ID, exact(label))
                .icon("download-simple", 20.)
                .loading(self.submitting)
                .disabled(disabled)
                .on_click(Handler::new(move |_, cx| start_download(access, cx)));
            button.focusable = true;
            div()
                .flex()
                .justify_end()
                .gap(px(theme::spacing(2.)))
                .w_full()
                .child(button.render(window))
        };

        {
            {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .w_full()
                    .min_w_0()
                    .child(chosen)
                    .child(downloader)
                    .child(directory)
                    .child(checkboxes)
                    .child(start)
                    .into_any_element()
            }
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
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> AnyElement {
        let access = self.access;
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
                                    .w(px(16.))
                                    .flex_none()
                                    .when(downloader == Downloader::Hydra, |d| {
                                        d.child(icon("star-fill", 14., theme::text()))
                                    }),
                            )
                            .child(div().flex_1().min_w_0().flex().justify_center().child(name))
                            .child(
                                div()
                                    .w(px(16.))
                                    .h(px(16.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    // the check's spring presence is instant
                                    .when(state.active, |d| {
                                        d.child(icon("check-circle-fill", 16., theme::text()))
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
        tabs.max_width = Some(720.);
        tabs.render(window, cx)
            .unwrap_or_else(|| div().into_any_element())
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
        let downloader = m.downloader?;
        let option = m.selected_option.clone()?;
        let map = option.as_object()?;
        if m.path.is_empty() || m.submitting {
            return None;
        }
        let uri = m
            .downloaders()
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
            file_indices: None,
            selected_files_size: None,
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
