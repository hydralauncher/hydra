//! The sidebar's "To play" section.
//!
//! The port (the download's sizes and percent with its bar, the installed
//! version and its location row, the asset's size, or no file for this
//! PC), the ROM for ports Hydra hands the ROM to (its percent or
//! extracting with its bar, the ROM's cover, name and details with its
//! folder's location row, or what it needs), and the "Needs" line for
//! ports that ask for the ROM themselves.

use std::path::Path;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px, svg,
};
use serde_json::Value;

use super::{RecompilationPage, install, short_path, status_dot, t, tw};
use crate::assets::icon;
use crate::theme::{self, hex, white};

fn file_name(full: &str) -> &str {
    full.rsplit(['\\', '/']).next().unwrap_or(full)
}

fn without_extension(name: &str) -> &str {
    name.rfind('.').map_or(name, |at| &name[..at])
}

/// Everything before the last separator.
fn folder_of(full: &str) -> &str {
    full.rfind(['\\', '/']).map_or("", |at| &full[..at])
}

/// `__sub`: 12px body text (`strong` in the muted color, 600), a paragraph
/// with 20px lines.
fn sub(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .line_height(px(20.))
        .text_color(hex(theme::BODY))
        .child(text.into())
}

impl RecompilationPage {
    /// The folder glyph and "Location", the short path (the
    /// full one as its title), and the open button.
    fn location_row(
        &self,
        id: &'static str,
        path: &str,
        open_label: SharedString,
        rom: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let full = path.to_string();
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::BODY))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .mr_auto()
                    .text_color(hex(theme::MUTED))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        svg()
                            .path(icon("file-directory-14"))
                            .size(px(14.))
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(t("row_location")),
            )
            .child(crate::components::title_tip::title(
                div()
                    .id(SharedString::from(format!("{id}-path")))
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(short_path(path)),
                full,
            ))
            .child(crate::components::title_tip::title(
                div()
                    .id(id)
                    .flex_none()
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(white(0.12))
                    .text_color(hex(theme::BODY))
                    .cursor_pointer()
                    .hover(|s| s.bg(white(0.06)).text_color(hex(theme::MUTED)))
                    .on_click(cx.listener(move |page: &mut Self, _, _, _| {
                        if !rom {
                            page.open_folder();
                        } else if let Some(file) = &page.rom.rom_path {
                            crate::game::reveal(Path::new(file));
                        }
                    }))
                    .child(
                        svg()
                            .path(icon("link-external-14"))
                            .size(px(14.))
                            .text_color(hex(theme::BODY)),
                    ),
                open_label,
            ))
            .into_any_element()
    }

    /// An `__item`: the status dot and the title, then the body lined up
    /// past the dot.
    fn play_item(ok: bool, title: SharedString, body: Vec<AnyElement>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(status_dot(ok))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(title),
                    ),
            )
            .when(!body.is_empty(), |d| {
                d.child(
                    div()
                        .pl(px(26.))
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .children(body),
                )
            })
            .into_any_element()
    }

    fn play_port(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let fmt = crate::data::format_bytes;
        let downloading = self.progress.as_ref().is_some_and(|p| p.0 == "downloading");
        let extracting = self.progress.as_ref().is_some_and(|p| p.0 == "extracting")
            || (self.state.is_installing && !downloading);
        if downloading || extracting {
            let (loaded, total) = self.progress.as_ref().map_or((None, None), |p| (p.1, p.2));
            let percent = match (downloading, loaded, total) {
                (true, Some(l), Some(t)) if t > 0 => {
                    Some(((l as f64 / t as f64) * 100.0).round().min(100.0))
                }
                _ => None,
            };
            let line = match percent {
                Some(percent) if !extracting => tw(
                    "downloading_value",
                    &[
                        ("loaded", fmt(loaded.unwrap_or(0) as f64).into()),
                        ("total", fmt(total.unwrap_or(0) as f64).into()),
                        ("percent", percent.into()),
                    ],
                ),
                _ => t("extracting"),
            };
            // the progress bar: the fill eased like the hero's, the sweep
            // while extracting or without a total
            let value = if downloading && total.is_some_and(|t| t > 0) {
                self.progress_shown.value(Instant::now())
            } else {
                -1.0
            };
            return vec![
                sub(line).into_any_element(),
                install::bar(value, value, self.started),
            ];
        }
        if self.state.installed {
            let version = self.detail("/version");
            let has_update = self.state.version.as_deref() != Some(version.as_str());
            let mut body = vec![
                // a `__sub` <p>: 20px lines
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(px(20.))
                    .text_color(hex(theme::BODY))
                    .flex()
                    .flex_wrap()
                    .child(
                        div()
                            .text_color(hex(theme::MUTED))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(super::format_version(self.state.version.as_deref())),
                    )
                    .child(" · ")
                    .child(if has_update {
                        tw(
                            "version_available",
                            &[(
                                "version",
                                super::format_version(Some(version.as_str())).into(),
                            )],
                        )
                    } else {
                        t("version_latest_long")
                    })
                    .into_any_element(),
            ];
            if let Some(path) = &self.state.install_path {
                body.push(self.location_row(
                    "recomp-port-location",
                    path,
                    t("open_folder"),
                    false,
                    cx,
                ));
            }
            return body;
        }
        let line: SharedString = match self.latest_asset() {
            Some(asset) => format!(
                "{} · {}",
                t("not_installed"),
                fmt(asset.get("size").and_then(Value::as_f64).unwrap_or(0.0))
            )
            .into(),
            None if !self.releases_loaded => t("not_installed"),
            None => t("no_file_for_this_pc"),
        };
        vec![sub(line).into_any_element()]
    }

    fn play_rom(
        &self,
        rom_name: Option<&str>,
        rom_details: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let download = self.rom_download;
        if let Some(phase) = download.phase {
            let extracting = phase == "extracting";
            let value = if extracting {
                -1.0
            } else {
                download.percent() as f32 / 100.0
            };
            return vec![
                sub(if extracting {
                    t("rom_extracting")
                } else {
                    format!("{}%", download.percent()).into()
                })
                .into_any_element(),
                install::bar(value, value, self.started),
            ];
        }
        if let Some(file) = &self.rom.rom_path {
            let name = file_name(file);
            let cover = match &self.rom_cover {
                Some(image) => img(image.clone())
                    .size(px(32.))
                    .flex_none()
                    .rounded(px(4.))
                    .into_any_element(),
                None => div()
                    .size(px(32.))
                    .flex_none()
                    .rounded(px(4.))
                    .bg(white(0.06))
                    .into_any_element(),
            };
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w_0()
                .child(cover)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .min_w_0()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(crate::components::title_tip::title(
                            div()
                                .id("recomp-rom-name")
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(hex(theme::MUTED))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(without_extension(name).to_string()),
                            name.to_string(),
                        ))
                        .children(rom_details.map(|d| div().child(d.to_string()))),
                );
            return vec![
                row.into_any_element(),
                self.location_row(
                    "recomp-rom-location",
                    folder_of(file),
                    t("open_rom_folder"),
                    true,
                    cx,
                ),
            ];
        }
        if self.rom.is_ready {
            return Vec::new();
        }
        let line = match rom_name {
            Some(name) => tw(
                "rom_needs_short",
                &[(
                    "rom",
                    rom_details
                        .map(|d| format!("{name} ({d})"))
                        .unwrap_or_else(|| name.to_string())
                        .into(),
                )],
            ),
            None => t("not_selected"),
        };
        vec![sub(line).into_any_element()]
    }

    /// The "To play" section's body.
    pub(super) fn render_play_section(&self, cx: &mut Context<Self>) -> gpui::Div {
        let requirement = self
            .details
            .as_ref()
            .and_then(|d| d.get("romRequirement"))
            .and_then(Value::as_str)
            .filter(|r| !r.is_empty());
        let (rom_name, rom_details) = super::split_rom_requirement(requirement);
        let mut play = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(Self::play_item(
                self.state.installed,
                t("install_step_port"),
                self.play_port(cx),
            ));
        if self.rom.handles_rom {
            let body = self.play_rom(rom_name.as_deref(), rom_details.as_deref(), cx);
            play = play
                .child(div().h(px(1.)).bg(white(0.06)))
                .child(Self::play_item(
                    self.rom.rom_path.is_some() || self.rom.is_ready,
                    t("install_step_rom"),
                    body,
                ));
        } else if let Some(requirement) = requirement {
            play = play.child(sub(format!("{} {requirement}", t("needs"))));
        }
        play
    }
}
