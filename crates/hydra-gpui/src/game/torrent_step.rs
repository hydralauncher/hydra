//! The download settings' torrent step: the files of a magnet on TorBox or
//! Real-Debrid, or of a plain torrent from the engine's metadata, as a
//! folder tree to pick from, with search, the name/size sort, select all
//! and the selected size. The tree is torrent_tree.rs.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Transformation, Window, div,
    millis, prelude::*, px, radians, svg, uniform_list,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::repacks::{self, Downloader};
use hydra_downloads::manager::TorrentFiles;

use super::GamePage;
use super::torrent_tree::{File, Row, Sort, Tree, rows};
use crate::app::{tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame};
use crate::components::select::{Select, SelectOption};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button};
use crate::data::format_bytes;
use crate::services::downloads;
use crate::theme::{self, Tween, ease, hex, white};

const ROW: f32 = 36.0;
/// Plain torrents' manifests kept at most.
const MAX_CACHED_TORRENT_MANIFESTS: usize = 20;

pub struct TorrentStep {
    /// The `downloader:magnet` key of the files below.
    pub key: String,
    files: Vec<File>,
    tree: Tree,
    selected: HashSet<i64>,
    expanded: HashSet<usize>,
    search: Entity<EditableTextState>,
    search_text: String,
    sort: Sort,
    sort_select: Select,
    pub loading: bool,
    error: Option<String>,
    request: u64,
    /// The step's modal (None while closed).
    pub anim: Option<ModalAnim>,
    /// The visible rows (rebuilt each frame the modal shows).
    shown: Vec<Row>,
    /// Folder chevrons turning (150ms ease): 1 open, 0 closed.
    chevrons: HashMap<usize, Tween>,
    /// The file list's scroller and its animated wheel.
    files_scroll: gpui::UniformListScrollHandle,
    files_wheel: crate::components::smooth_wheel::SmoothWheel,
    /// Plain torrents' manifests by key, oldest first (kept across resets).
    cache: Vec<(String, TorrentFiles)>,
    _search_sub: gpui::Subscription,
}

impl TorrentStep {
    pub fn new(cx: &mut Context<GamePage>) -> Self {
        let search = text_state(cx);
        let sub = cx.subscribe(
            &search,
            |page: &mut GamePage, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if let Some(t) = page.download.torrent.as_mut() {
                    t.search_text = text;
                }
                cx.notify();
            },
        );
        TorrentStep {
            key: String::new(),
            files: Vec::new(),
            tree: Tree::default(),
            selected: HashSet::new(),
            expanded: HashSet::new(),
            search,
            search_text: String::new(),
            sort: Sort::Name,
            sort_select: Select::default(),
            loading: false,
            error: None,
            request: 0,
            anim: None,
            shown: Vec::new(),
            chevrons: HashMap::new(),
            files_scroll: gpui::UniformListScrollHandle::new(),
            files_wheel: Default::default(),
            cache: Vec::new(),
            _search_sub: sub,
        }
    }

    pub fn running(&self, now: Instant) -> bool {
        self.anim.as_ref().is_some_and(|a| a.running(now))
            || self.chevrons.values().any(|t| t.running(now))
    }

    /// The selection to download: the indices and their size.
    pub fn selection(&self) -> (Vec<i64>, u64) {
        let mut indices: Vec<i64> = self.selected.iter().copied().collect();
        indices.sort_unstable();
        let size = self
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.index))
            .map(|f| f.length)
            .sum();
        (indices, size)
    }
}

fn torrent(page: &mut GamePage) -> Option<&mut TorrentStep> {
    page.download.torrent.as_mut()
}

impl GamePage {
    /// The settings modal's option changed or closed: the step starts over.
    pub(crate) fn reset_torrent_step(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = self.download.torrent.as_mut() {
            t.request += 1;
            t.key.clear();
            t.files.clear();
            t.tree = Tree::default();
            t.selected.clear();
            t.expanded.clear();
            t.chevrons.clear();
            t.error = None;
            t.loading = false;
            t.search_text.clear();
            if let Some(anim) = t.anim.as_mut() {
                anim.close();
            }
            let search = t.search.clone();
            search.update(cx, |s, cx| s.emplace("", cx));
        }
    }

    /// Opens the step: the torrent's files (plain torrents, cached) or the
    /// debrid service's for the selected option's magnet. One archive
    /// (TorBox/Real-Debrid serve it whole) keeps the modal shut and shows
    /// the single-archive notice instead.
    pub(crate) fn fetch_torrent_files(
        &mut self,
        downloader: Downloader,
        magnet: String,
        cx: &mut Context<Self>,
    ) {
        if self.download.torrent.is_none() {
            self.download.torrent = Some(TorrentStep::new(cx));
        }
        let t = self.download.torrent.as_mut().expect("torrent step");
        t.request += 1;
        t.key = format!("{}:{magnet}", downloader as i64);
        let request = t.request;
        let key = t.key.clone();
        let cached = (downloader == Downloader::Torrent)
            .then(|| t.cache.iter().find(|(k, _)| *k == key))
            .flatten()
            .map(|(_, files)| files.clone());
        if let Some(files) = cached {
            self.apply_torrent_files(request, downloader, key, Ok(files), false, cx);
            return;
        }
        t.loading = true;
        t.error = None;
        let weak = cx.entity().downgrade();
        let done = move |result: Result<TorrentFiles, String>, cx: &mut gpui::App| {
            let _ = weak.update(cx, |page, cx| {
                page.apply_torrent_files(request, downloader, key, result, true, cx)
            });
        };
        if downloader == Downloader::Torrent {
            downloads::torrent_files(magnet, done);
        } else {
            downloads::debrid_files(magnet, downloader, done);
        }
        cx.notify();
    }

    /// The files arrived (the available and unavailable ones, remembered for
    /// plain torrents), then the single-archive check.
    fn apply_torrent_files(
        &mut self,
        request: u64,
        downloader: Downloader,
        key: String,
        result: Result<TorrentFiles, String>,
        fetched: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self
            .download
            .torrent
            .as_mut()
            .filter(|t| t.request == request)
        else {
            return;
        };
        t.loading = false;
        let mut single_archive = false;
        match &result {
            Ok(files) => {
                if fetched {
                    if t.cache.len() >= MAX_CACHED_TORRENT_MANIFESTS {
                        t.cache.remove(0);
                    }
                    if downloader == Downloader::Torrent {
                        t.cache.retain(|(k, _)| *k != key);
                        t.cache.push((key.clone(), files.clone()));
                    }
                }
                t.files = files
                    .files
                    .iter()
                    .map(|f| File {
                        index: f.index,
                        path: f.path.clone(),
                        length: f.size,
                    })
                    .collect();
                t.tree = Tree::build(&t.files);
                t.selected = t.files.iter().map(|f| f.index).collect();
                t.expanded = t.tree.root_folders().into_iter().collect();
                t.error = None;
                let lower = files.files.first().map(|f| f.path.to_lowercase());
                single_archive = downloader != Downloader::Torrent
                    && (files.archive_only
                        || (files.files.len() == 1
                            && lower.as_deref().is_some_and(|p| {
                                [".zip", ".rar", ".7z"].iter().any(|e| p.ends_with(e))
                            })));
            }
            Err(error) => {
                t.files.clear();
                t.tree = Tree::default();
                t.selected.clear();
                t.expanded.clear();
                t.error = Some(if error.starts_with("download_error_") {
                    error.clone()
                } else {
                    "download_error_torrent_files_unavailable".to_string()
                });
            }
        }
        let open = !single_archive || result.is_err();
        if open && t.anim.as_ref().is_none_or(|a| a.closing) {
            t.anim = Some(ModalAnim::opening());
        }
        if single_archive && let Some(s) = self.download.settings.as_mut() {
            s.single_archive_key = Some(key);
        }
        cx.notify();
    }

    pub(crate) fn close_torrent_step(&mut self, cx: &mut Context<Self>) {
        if let Some(anim) = self.download.torrent.as_mut().and_then(|t| t.anim.as_mut()) {
            anim.close();
        }
        cx.notify();
    }

    /// Escape on the step: true when it was open.
    pub(crate) fn close_torrent_step_on_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self
            .download
            .torrent
            .as_ref()
            .and_then(|t| t.anim.as_ref())
            .is_some_and(|a| !a.closing);
        if open {
            self.close_torrent_step(cx);
        }
        open
    }

    pub(crate) fn render_torrent_step(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let free = self.download.settings.as_ref().and_then(|s| s.free_space);
        let (starting, active) = self
            .download
            .settings
            .as_ref()
            .map_or((false, false), |s| (s.starting, s.has_active_download));
        let t = self.download.torrent.as_mut()?;
        if t.anim.as_ref().is_some_and(|a| a.done(now)) {
            t.anim = None;
        }
        t.anim.as_ref()?;
        t.shown = rows(&t.tree, &t.selected, &t.expanded, &t.search_text, t.sort);
        let count = t.shown.len();
        let selected_size: u64 = t
            .files
            .iter()
            .filter(|f| t.selected.contains(&f.index))
            .map(|f| f.length)
            .sum();
        let has_files = !t.files.is_empty();
        let all_selected = has_files && t.selected.len() == t.files.len();
        let summary = format!(
            "{}: {}/{}",
            tr("game_details.selected_files"),
            t.selected.len(),
            t.files.len()
        );
        let enough = free.is_none_or(|free| {
            selected_size == 0 || free >= repacks::required_free_space(selected_size)
        });
        let space_error = (!enough).then(|| {
            tr_with(
                "game_details.not_enough_space_on_disk",
                &[
                    (
                        "required",
                        format_bytes(repacks::required_free_space(selected_size) as f64)
                            .as_str()
                            .into(),
                    ),
                    (
                        "available",
                        format_bytes(free.unwrap_or(0) as f64).as_str().into(),
                    ),
                ],
            )
        });
        let can_download =
            !starting && !t.loading && t.error.is_none() && enough && !t.selected.is_empty();
        let error = t.error.as_ref().map(|e| tr(&format!("game_details.{e}")));
        let loading = t.loading;
        let search = t.search.clone();
        let sort_value = match t.sort {
            Sort::Size => "size_asc",
            Sort::Name => "name_asc",
        };
        let options = [
            SelectOption::new("name_asc", tr("game_details.torrent_name_column")),
            SelectOption::new("size_asc", tr("game_details.torrent_size_column")),
        ];
        let sort = t.sort_select.render_with(
            "torrent-sort",
            &options,
            sort_value,
            true,
            crate::components::select::SelectLook {
                fit_content: true,
                ..Default::default()
            },
            window,
            cx,
            |page: &mut GamePage| &mut page.download.torrent.as_mut().expect("torrent").sort_select,
            |page: &mut GamePage, value, _, cx| {
                if let Some(t) = torrent(page) {
                    t.sort = if value.as_ref() == "size_asc" {
                        Sort::Size
                    } else {
                        Sort::Name
                    };
                }
                cx.notify();
            },
        );

        let header_cell = |text: SharedString, right: bool| {
            div()
                .when(right, |d| d.w(px(120.)).flex().justify_end())
                .when(!right, |d| d.flex_1())
                .text_size(px(theme::TINY_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(text.to_uppercase())
        };
        let list: AnyElement = if loading || error.is_some() {
            div()
                .border_1()
                .border_color(white(0.12))
                .bg(hex(theme::DARK_BACKGROUND))
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(if loading {
                            tr("game_details.loading_torrent_files")
                        } else {
                            error.clone().unwrap_or_default()
                        }),
                )
                .when(!loading, |d| {
                    d.child(
                        button("torrent-retry", ButtonTheme::Outline)
                            .label(tr("game_details.retry_fetch_torrent_files"))
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                let Some(key) = torrent(page).map(|t| t.key.clone()) else {
                                    return;
                                };
                                if let Some((downloader, magnet)) = key.split_once(':')
                                    && let Some(downloader) =
                                        downloader.parse().ok().and_then(Downloader::from_i64)
                                {
                                    page.fetch_torrent_files(downloader, magnet.to_string(), cx);
                                }
                            })),
                    )
                })
                .into_any_element()
        } else {
            let height = (count as f32 * ROW).clamp(ROW, 460.0);
            let (files_scroll, files_wheel) = self
                .download
                .torrent
                .as_ref()
                .map(|t| (t.files_scroll.clone(), t.files_wheel.clone()))
                .unwrap_or_default();
            let base = files_scroll.0.borrow().base_handle.clone();
            div()
                .relative()
                .h(px(height + 2.))
                .bg(hex(theme::DARK_BACKGROUND))
                .border_t_1()
                .border_b_1()
                .border_color(white(0.05))
                .child(
                    uniform_list(
                        "torrent-files",
                        count,
                        cx.processor(
                            |page: &mut GamePage, range: std::ops::Range<usize>, _, cx| {
                                let Some(t) = page.download.torrent.as_ref() else {
                                    return Vec::new();
                                };
                                let now = Instant::now();
                                let items: Vec<(usize, Row, Option<f32>)> = range
                                    .filter_map(|i| {
                                        let row = t.shown.get(i).cloned()?;
                                        let chevron = match &row {
                                            Row::Folder { id, .. } => {
                                                t.chevrons.get(id).map(|tw| tw.value(now))
                                            }
                                            Row::File { .. } => None,
                                        };
                                        Some((i, row, chevron))
                                    })
                                    .collect();
                                items
                                    .into_iter()
                                    .map(|(i, row, chevron)| tree_row(i, row, chevron, cx))
                                    .collect::<Vec<_>>()
                            },
                        ),
                    )
                    .track_scroll(&files_scroll)
                    .w_full()
                    .h(px(height)),
                )
                .child(files_wheel.layer(base))
                .into_any_element()
        };

        let body = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(div().flex_1().child(text_field(
                        "torrent-search",
                        &search,
                        tr("game_details.search_torrent_files"),
                        FieldTheme::Primary,
                    )))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .pl(px(16.))
                            .child(
                                div()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr("library.sort_by")),
                            )
                            .child(div().w(px(150.)).child(sort)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(34.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(header_cell(tr("game_details.torrent_name_column"), false))
                            .child(header_cell(tr("game_details.torrent_size_column"), true)),
                    )
                    .child(
                        div()
                            .id("torrent-select-all")
                            .h(px(36.))
                            .mb(px(8.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .border_b_1()
                            .border_color(white(0.1))
                            .when(loading || !has_files, |d| {
                                d.opacity(theme::DISABLED_OPACITY)
                            })
                            .when(!loading && has_files, |d| {
                                d.hover(|s| s.bg(white(0.04))).cursor_pointer().on_click(
                                    cx.listener(|page: &mut GamePage, _, _, cx| {
                                        if let Some(t) = torrent(page) {
                                            if !t.files.is_empty()
                                                && t.selected.len() == t.files.len()
                                            {
                                                t.selected.clear();
                                            } else {
                                                t.selected =
                                                    t.files.iter().map(|f| f.index).collect();
                                            }
                                        }
                                        cx.notify();
                                    }),
                                )
                            })
                            .child(tree_checkbox("torrent-all-check", all_selected, false))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(theme::HINT_SIZE))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::BODY))
                                    .child(tr("game_details.select_all_files")),
                            )
                            .child(
                                div()
                                    .w(px(120.))
                                    .flex()
                                    .justify_end()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(format_bytes(selected_size as f64)),
                            ),
                    ),
            )
            .child(list)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .text_size(px(theme::SMALL_SIZE))
                            .child(div().text_color(hex(theme::BODY)).child(summary))
                            .children(
                                space_error.map(|e| div().text_color(hex(theme::ERROR)).child(e)),
                            ),
                    )
                    .child(super::download_flow::track_bounds(
                        download_button("torrent-download", starting, active, now)
                            .disabled(!can_download)
                            .on_click(cx.listener(|page: &mut GamePage, _, _, cx| {
                                let Some((indices, size)) = torrent(page).map(|t| t.selection())
                                else {
                                    return;
                                };
                                let from = page.download.torrent_button.get();
                                page.start_download_with(Some(indices), Some(size), from, cx);
                            }))
                            .min_w(px(180.)),
                        &self.download.torrent_button,
                    )),
            )
            .into_any_element();
        let anim = self.download.torrent.as_ref()?.anim.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(modal_frame(
            "torrent-step",
            ModalSpec {
                title: tr("game_details.torrent_files"),
                description: None,
                large: true,
                no_padding: true,
                count: None,
            },
            anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |page, cx| page.close_torrent_step(cx));
            },
        ))
    }
}

/// The step's 14px checkbox: filled when checked or partly checked; the
/// check fades (0.2s), a bar shows for a partly checked folder.
fn tree_checkbox(id: impl Into<gpui::ElementId>, checked: bool, partial: bool) -> impl IntoElement {
    let filled = checked || partial;
    div()
        .id(id)
        .size(px(14.))
        .flex_none()
        .rounded(px(4.))
        .border_1()
        .border_color(if filled {
            hex(0xffffff)
        } else {
            theme::border()
        })
        .bg(if filled {
            hex(0xffffff)
        } else {
            hex(theme::DARK_BACKGROUND)
        })
        .transitions(|t| {
            t.bg(millis(200).with_easing(ease))
                .border_color(millis(200).with_easing(ease))
        })
        .when(!filled, |d| d.hover(|s| s.border_color(white(0.5))))
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icon("check"))
                .id("check")
                .size(px(10.))
                .text_color(theme::with_alpha(
                    hex(theme::DARK_BACKGROUND),
                    if checked && !partial { 1.0 } else { 0.0 },
                ))
                .transitions(|t| t.text_color(millis(200).with_easing(ease))),
        )
        .when(partial, |d| {
            d.child(
                div()
                    .absolute()
                    .w(px(8.))
                    .h(px(2.))
                    .rounded(px(1.))
                    .bg(hex(theme::DARK_BACKGROUND)),
            )
        })
}

fn tree_row(i: usize, row: Row, chevron: Option<f32>, cx: &mut Context<GamePage>) -> AnyElement {
    let (folder, key, depth, name, size, checked, partial, expanded) = match row {
        Row::Folder {
            id,
            depth,
            name,
            total,
            selected,
            count,
            expanded,
        } => (
            true,
            id as i64,
            depth,
            name,
            total,
            count > 0 && selected == count,
            selected > 0 && selected < count,
            expanded,
        ),
        Row::File {
            index,
            depth,
            name,
            length,
            selected,
        } => (false, index, depth, name, length, selected, false, false),
    };
    let toggle = cx.listener(move |page: &mut GamePage, _, _, cx| {
        if let Some(t) = torrent(page) {
            if folder {
                let files = t.tree.folder_files(key as usize).to_vec();
                if !files.is_empty() {
                    let deselect = files.iter().all(|i| t.selected.contains(i));
                    for index in files {
                        if deselect {
                            t.selected.remove(&index);
                        } else {
                            t.selected.insert(index);
                        }
                    }
                }
            } else if !t.selected.remove(&key) {
                t.selected.insert(key);
            }
        }
        cx.stop_propagation();
        cx.notify();
    });
    let expand = move |page: &mut GamePage, cx: &mut Context<GamePage>| {
        if let Some(t) = torrent(page) {
            let id = key as usize;
            let open = !t.expanded.remove(&id);
            if open {
                t.expanded.insert(id);
            }
            let now = Instant::now();
            let tween = t
                .chevrons
                .entry(id)
                .or_insert_with(|| Tween::new(if open { 0.0 } else { 1.0 }, 150.0, ease));
            tween.set(if open { 1.0 } else { 0.0 }, now);
        }
        cx.notify();
    };
    // the chevron: 0deg open, -90deg closed (turning while its tween runs)
    let open_t = chevron.unwrap_or(if expanded { 1.0 } else { 0.0 });
    div()
        .id(("torrent-row", i))
        .w_full()
        .h(px(ROW))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_b_1()
        .border_color(white(0.08))
        .bg(if checked { white(0.07) } else { white(0.0) })
        .when(!checked, |d| d.hover(|s| s.bg(white(0.04))))
        .cursor_pointer()
        .on_click(cx.listener(move |page: &mut GamePage, _, _, cx| {
            if folder {
                expand(page, cx);
            } else if let Some(t) = torrent(page) {
                if !t.selected.remove(&key) {
                    t.selected.insert(key);
                }
                cx.notify();
            }
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pl(px(depth as f32 * 16.))
                .flex()
                .items_center()
                .gap(px(4.))
                .child(div().w(px(14.)).flex_none().when(folder, |d| {
                    // chevron-down, -90deg while collapsed (150ms ease)
                    d.child(
                        svg()
                            .path(icon("chevron-down"))
                            .size(px(14.))
                            .text_color(white(0.65))
                            .with_transformation(Transformation::rotate(radians(
                                -std::f32::consts::FRAC_PI_2 * (1.0 - open_t),
                            ))),
                    )
                }))
                .child(
                    div()
                        .id("toggle")
                        .on_click(toggle)
                        .child(tree_checkbox("box", checked, partial)),
                )
                .child(
                    svg()
                        .path(icon(if folder { "file-directory-14" } else { "file" }))
                        .size(px(14.))
                        .flex_none()
                        .text_color(white(0.7)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::SMALL_SIZE))
                        .when(folder, |d| d.font_weight(FontWeight::BOLD))
                        .text_color(hex(theme::BODY))
                        .child(name),
                ),
        )
        .child(
            div()
                .w(px(120.))
                .flex()
                .justify_end()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(format_bytes(size as f64)),
        )
        .into_any_element()
}

/// The modal's "Download now" / "Add to queue" (a spinning sync icon and
/// "Loading" while the download starts).
pub(crate) fn download_button(
    id: &'static str,
    starting: bool,
    active: bool,
    now: Instant,
) -> crate::components::Button {
    let _ = now;
    let b = button(id, ButtonTheme::Primary);
    let b = if starting {
        let turn = (crate::app::now_ms() % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
        b.glyph_rotated("sync", 16., turn)
    } else if active {
        b.glyph("plus", 16.)
    } else {
        b.glyph("download", 16.)
    };
    b.label(if starting {
        tr("game_details.loading")
    } else if active {
        tr("game_details.add_to_queue")
    } else {
        tr("game_details.download_now")
    })
}
