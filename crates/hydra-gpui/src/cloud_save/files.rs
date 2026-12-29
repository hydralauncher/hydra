//! The cloud save file browser: the local files with their locations
//! (open, confirm location, remove; add a new location; delete
//! everything), or in a conflict the local and cloud files side by side
//! with each file's status, the "only changed" filter and the difference
//! counts; the operation running, loading, errors.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, svg, uniform_list,
};
use hydra_cloud_save::errors;
use hydra_cloud_save::file_browser_policy::{OperationState, operation_policy};
use hydra_cloud_save::file_tree::{self, RowNode, VisibleRow};
use hydra_cloud_save::model::{CloudSaveState, ComparisonStatus, V2File};
use hydra_cloud_save::presentation;
use hydra_i18n::Arg;

use super::layers::clone_anim;
use super::panel::spinner;
use super::ui::{
    self, AddCustomPathResult, Confirm, CustomPathKind, Layer, bytes, t, t_count, with,
};
use crate::assets::icon;
use crate::components::modal::ModalSpec;
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex, white};

const ROW_HEIGHT: f32 = 48.0;

/// One visible row (both modes).
#[derive(Clone, Default)]
struct Row {
    kind: &'static str,
    id: String,
    depth: usize,
    expanded: bool,
    name: String,
    title: String,
    remote_name: String,
    has_local: bool,
    has_remote: bool,
    local_size: String,
    local_date: String,
    remote_size: String,
    remote_date: String,
    status: &'static str,
    status_label: String,
    open_path: String,
    rebind_raw_path: String,
    remove_raw_path: String,
    info: String,
    file_path: String,
}

fn file_meta(file: Option<&V2File>) -> (String, String) {
    file.map(|f| {
        (
            bytes(f.size_bytes),
            f.last_modified_at
                .as_deref()
                .map(ui::date_time)
                .unwrap_or_default(),
        )
    })
    .unwrap_or_default()
}

fn file_row(row: &VisibleRow, comparison: bool) -> Row {
    let mut out = Row {
        depth: row.depth,
        expanded: row.expanded,
        ..Default::default()
    };
    match row.node {
        RowNode::File(file) => {
            out.kind = "file";
            out.id = file.id.clone();
            out.has_local = file.local.is_some();
            out.has_remote = file.remote.is_some();
            out.file_path = file
                .local
                .as_ref()
                .and_then(|f| f.absolute_path.as_deref())
                .map(file_tree::format_local_path)
                .unwrap_or_default();
            if comparison {
                out.name = file.local_name.clone().unwrap_or_else(|| file.name.clone());
                out.remote_name = file
                    .remote_name
                    .clone()
                    .unwrap_or_else(|| file.name.clone());
                (out.local_size, out.local_date) = file_meta(file.local.as_ref());
                (out.remote_size, out.remote_date) = file_meta(file.remote.as_ref());
            } else {
                out.name = file
                    .local_name
                    .clone()
                    .or_else(|| file.remote_name.clone())
                    .unwrap_or_else(|| file.name.clone());
                (out.local_size, out.local_date) =
                    file_meta(file.local.as_ref().or(file.remote.as_ref()));
            }
            if let Some(status) = file.status {
                let (status, key) = match status {
                    ComparisonStatus::Unchanged => ("unchanged", "cloud_save_v2_file_unchanged"),
                    ComparisonStatus::Modified => ("modified", "cloud_save_v2_file_modified"),
                    ComparisonStatus::LocalOnly => ("local-only", "cloud_save_v2_file_local_only"),
                    ComparisonStatus::RemoteOnly => {
                        ("remote-only", "cloud_save_v2_file_remote_only")
                    }
                };
                out.status = status;
                out.status_label = t(key);
            }
        }
        RowNode::Root(root) => {
            let unresolved = root.unresolved_custom_path.as_ref();
            let local_name = root.local_directory_path.as_deref().unwrap_or(&root.name);
            let unresolved_name = unresolved
                .and_then(|u| u.path_hint.as_deref())
                .map(file_tree::format_local_path)
                .unwrap_or_else(|| t("cloud_save_v2_unresolved_custom_path_name"));
            let display = if unresolved.is_some() {
                unresolved_name.clone()
            } else {
                file_tree::format_local_path(local_name)
            };
            out.kind = "root";
            out.id = root.id.clone();
            out.name = display.clone();
            out.title = display;
            out.remote_name = if unresolved.is_some() {
                unresolved_name
            } else {
                root.raw_path.clone()
            };
            out.has_local = !comparison
                || root.has_local_files
                || root.custom_path.is_some()
                || unresolved.is_some();
            out.has_remote = root.has_remote_files;
            out.open_path = root.local_directory_path.clone().unwrap_or_default();
            out.rebind_raw_path = unresolved.map(|u| u.raw_path.clone()).unwrap_or_default();
            out.remove_raw_path = root.removable_custom_raw_path.clone().unwrap_or_default();
            out.info = unresolved
                .map(|u| t(&format!("cloud_save_v2_custom_path_reason_{}", u.reason)))
                .unwrap_or_default();
        }
        RowNode::Directory(directory) => {
            out.kind = "directory";
            out.id = directory.id.clone();
            out.name = directory.name.clone();
            out.title = directory
                .local_directory_path
                .as_deref()
                .map(file_tree::format_local_path)
                .unwrap_or_else(|| directory.name.clone());
            out.remote_name = directory.name.clone();
            out.has_local = !comparison || directory.has_local_files;
            out.has_remote = directory.has_remote_files;
            out.open_path = directory.local_directory_path.clone().unwrap_or_default();
        }
    }
    out
}

thread_local! {
    /// The browser can't close right now (a delete is running).
    static CLOSE_BLOCKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A close request: Escape, the X and the backdrop wait while it's blocked.
pub(super) fn files_close_requested() {
    if !CLOSE_BLOCKED.with(|b| b.get()) {
        files_close();
    }
}

/// The file browser closed (stop loading its details).
pub(super) fn files_close() {
    ui::close_layer(Layer::Files);
    ui::reset_file_browser_view();
    if let Some(a) = ui::actions() {
        a.file_browser_closed();
    }
}

fn toggle_row(id: &str) {
    with(|s| {
        let conflict = ui::browser_is_comparison(s);
        let expand = if conflict {
            &mut s.comparison_expand
        } else {
            &mut s.local_expand
        };
        if let Some(expand) = expand {
            expand.toggle(id);
        }
    });
    ui::render_all();
}

fn open_folder(path: String) {
    let Some(a) = ui::actions() else { return };
    a.open_folder(
        &path,
        Box::new(|result| {
            if !matches!(result, Ok(true)) {
                ui::toast_keys(toast::Kind::Error, errors::PATH_UNAVAILABLE);
            }
        }),
    );
}

fn rebind(raw_path: String) {
    let Some(a) = ui::actions() else { return };
    with(|s| s.rebinding = Some(raw_path.clone()));
    ui::render_all();
    a.rebind_custom_path(
        &raw_path,
        Box::new(|result| {
            with(|s| s.rebinding = None);
            if result.is_err() {
                ui::toast_keys(toast::Kind::Error, errors::REBIND_ERROR);
            }
            ui::render_all();
        }),
    );
}

pub(crate) fn add_location() {
    let Some(a) = ui::actions() else { return };
    with(|s| s.adding = true);
    ui::render_all();
    a.add_custom_path(
        CustomPathKind::Dir,
        Box::new(|result| {
            with(|s| s.adding = false);
            match result {
                AddCustomPathResult::Canceled => {}
                AddCustomPathResult::Added => ui::toast_later(
                    toast::Kind::Success,
                    t("cloud_save_v2_custom_path_added"),
                    None,
                ),
                AddCustomPathResult::SelectionFailed(message) => ui::toast_keys(
                    toast::Kind::Error,
                    errors::custom_path_error_keys(false, errors::selection_error(&message)),
                ),
                AddCustomPathResult::SyncFailed(_) => ui::toast_keys(
                    toast::Kind::Error,
                    errors::custom_path_error_keys(true, None),
                ),
            }
            ui::render_all();
        }),
    );
}

fn delete_all() {
    let can = with(|s| !s.deleting && presentation::has_data_to_delete(s.browser.details.as_ref()))
        .unwrap_or(false);
    if can {
        ui::open_confirm(Confirm::Delete);
    }
}

fn retry() {
    if let Some(a) = ui::actions() {
        a.retry();
    }
}

fn text_muted(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::MUTED))
        .child(text.into())
}

/// A file: the file glyph, the name, its size and date.
fn file_cell(id: String, name: String, size: String, date: String, path: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            svg()
                .path(icon("file"))
                .size(px(18.))
                .flex_none()
                .text_color(hex(theme::MUTED)),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child({
                    let label = div()
                        .id(SharedString::from(id.clone()))
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::BODY_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::BODY))
                        .child(name);
                    if path.is_empty() {
                        label
                    } else {
                        crate::components::tooltip::attach(
                            label,
                            id,
                            path,
                            crate::components::tooltip::Place::Top,
                        )
                    }
                })
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(px(4.))
                        .text_size(px(theme::TINY_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(size)
                        .when(!date.is_empty(), |d| d.child("·").child(date)),
                ),
        )
        .into_any_element()
}

thread_local! {
    /// Each folder's chevron turn (0 closed, 1 open) and whether one eases.
    static TURNS: std::cell::RefCell<std::collections::HashMap<String, theme::Tween>> =
        Default::default();
    static TURNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The chevron's turn for folder `id` now (0..1), easing 180ms toward
/// `expanded`.
fn turn(id: &str, expanded: bool) -> f32 {
    let now = Instant::now();
    let want = if expanded { 1.0 } else { 0.0 };
    TURNS.with(|turns| {
        let mut turns = turns.borrow_mut();
        let tween = turns
            .entry(id.to_string())
            .or_insert_with(|| theme::Tween::new(want, 180.0, theme::ease));
        if tween.target() != want {
            tween.set(want, now);
        }
        if tween.running(now) {
            TURNING.with(|t| t.set(true));
        }
        tween.value(now)
    })
}

/// A folder's chevron, turning a quarter (180ms ease).
fn toggle(id: String, expanded: bool) -> AnyElement {
    let angle = turn(&id, expanded) * std::f32::consts::FRAC_PI_2;
    div()
        .id(SharedString::from(format!("tree-toggle-{id}")))
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_click(move |_, _, _| toggle_row(&id))
        .child(
            svg()
                .path(icon("chevron-right-16"))
                .size(px(15.))
                .text_color(hex(theme::MUTED))
                .with_transformation(gpui::Transformation::rotate(gpui::radians(angle))),
        )
        .into_any_element()
}

/// A folder's name (its path on hover) and the unresolved location's note.
fn folder_name(row: &Row) -> AnyElement {
    let name = div()
        .id(SharedString::from(format!("folder-name-{}", row.id)))
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(theme::BODY))
        .child(row.name.clone());
    let name = if row.title.is_empty() {
        name
    } else {
        crate::components::tooltip::attach(
            name,
            format!("folder-name-{}", row.id),
            row.title.clone(),
            crate::components::tooltip::Place::Top,
        )
    };
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(name)
        .when(!row.info.is_empty(), |d| {
            d.child(crate::components::tooltip::attach(
                div()
                    .id(SharedString::from(format!("folder-info-{}", row.id)))
                    .flex_none()
                    .cursor(gpui::CursorStyle::Arrow)
                    .child(
                        svg()
                            .path(icon("info-14"))
                            .size(px(14.))
                            .text_color(hex(theme::WARNING)),
                    ),
                format!("folder-info-{}", row.id),
                row.info.clone(),
                crate::components::tooltip::Place::Top,
            ))
        })
        .into_any_element()
}

/// A folder's actions: Open, Confirm location, Remove, each with its tooltip.
fn folder_actions(row: &Row, actions_disabled: bool) -> AnyElement {
    use crate::components::tooltip::{Place, attach};
    let mut out = div().flex_none().flex().items_center().gap(px(4.));
    if !row.open_path.is_empty() {
        let path = row.open_path.clone();
        out = out.child(attach(
            button(
                SharedString::from(format!("folder-open-{}", row.id)),
                ButtonTheme::Outline,
            )
            .small(true)
            .glyph("link-external-14", 14.)
            .label(t("cloud_save_v2_open"))
            .on_click(move |_, _, _| open_folder(path.clone())),
            format!("folder-open-{}", row.id),
            t("cloud_save_v2_open_folder"),
            Place::Top,
        ));
    }
    if !row.rebind_raw_path.is_empty() {
        let raw = row.rebind_raw_path.clone();
        out = out.child(attach(
            button(
                SharedString::from(format!("folder-rebind-{}", row.id)),
                ButtonTheme::Outline,
            )
            .small(true)
            .glyph("file-directory", 14.)
            .label(t("cloud_save_v2_rebind_custom_path"))
            .disabled(actions_disabled)
            .on_click(move |_, _, _| rebind(raw.clone())),
            format!("folder-rebind-{}", row.id),
            t("cloud_save_v2_rebind_custom_path"),
            Place::Top,
        ));
    }
    if !row.remove_raw_path.is_empty() {
        let raw = row.remove_raw_path.clone();
        out = out.child(attach(
            button(
                SharedString::from(format!("folder-remove-{}", row.id)),
                ButtonTheme::Danger,
            )
            .small(true)
            .glyph("trash", 14.)
            .label(t("cloud_save_v2_remove"))
            .disabled(actions_disabled)
            .on_click(move |_, _, _| ui::open_confirm(Confirm::RemoveCustomPath(raw.clone()))),
            format!("folder-remove-{}", row.id),
            t("cloud_save_v2_remove_custom_path"),
            Place::Top,
        ));
    }
    out.into_any_element()
}

fn row_frame() -> gpui::Div {
    div()
        .h(px(ROW_HEIGHT))
        .w_full()
        .border_b_1()
        .border_color(white(0.035))
}

/// A local row: the tree indent, the toggle, the file or folder.
fn local_row(row: &Row, actions_disabled: bool) -> AnyElement {
    let file = row.kind == "file";
    row_frame()
        .when(!file, |d| d.bg(white(0.018)))
        .pl(px(8. + row.depth as f32 * 24.))
        .pr(px(8.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .map(|d| {
            if file {
                d.child(div().w(px(28.)).flex_none()).child(file_cell(
                    format!("local-file-{}", row.id),
                    row.name.clone(),
                    row.local_size.clone(),
                    row.local_date.clone(),
                    row.file_path.clone(),
                ))
            } else {
                d.child(toggle(row.id.clone(), row.expanded))
                    .child(
                        svg()
                            .path(icon("file-directory"))
                            .size(px(18.))
                            .flex_none()
                            .text_color(hex(theme::MUTED)),
                    )
                    .child(folder_name(row))
                    .child(folder_actions(row, actions_disabled))
            }
        })
        .into_any_element()
}

fn missing_side() -> AnyElement {
    div()
        .text_size(px(theme::BODY_SIZE))
        .text_color(white(0.25))
        .child("—")
        .into_any_element()
}

/// A comparison row: the local side, the status column (120px), the cloud side.
fn diff_row(row: &Row, actions_disabled: bool) -> AnyElement {
    let file = row.kind == "file";
    let pad = 8. + row.depth as f32 * 24.;
    let status_color = match row.status {
        "unchanged" | "local-only" => hex(theme::SUCCESS),
        "modified" => hex(theme::WARNING),
        "remote-only" => hex(0x72aefc),
        _ => hex(theme::MUTED),
    };
    let local = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .pl(px(pad))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .map(|d| match (file, row.has_local) {
            (true, true) => d.child(file_cell(
                format!("local-file-{}", row.id),
                row.name.clone(),
                row.local_size.clone(),
                row.local_date.clone(),
                row.file_path.clone(),
            )),
            (false, true) => d
                .child(
                    svg()
                        .path(icon("file-directory"))
                        .size(px(18.))
                        .flex_none()
                        .text_color(hex(theme::MUTED)),
                )
                .child(folder_name(row))
                .child(folder_actions(row, actions_disabled)),
            _ => d.child(missing_side()),
        });
    let remote = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .pl(px(pad))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .map(|d| match (file, row.has_remote) {
            (true, true) => d.child(file_cell(
                format!("remote-file-{}", row.id),
                row.remote_name.clone(),
                row.remote_size.clone(),
                row.remote_date.clone(),
                String::new(),
            )),
            (false, true) => d
                .child(
                    svg()
                        .path(icon("file-directory"))
                        .size(px(18.))
                        .flex_none()
                        .text_color(hex(theme::MUTED)),
                )
                // the full name in a tooltip
                .child({
                    let name = div()
                        .id(SharedString::from(format!("remote-name-{}", row.id)))
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::BODY))
                        .child(row.remote_name.clone());
                    crate::components::tooltip::attach(
                        name,
                        format!("remote-name-{}", row.id),
                        row.remote_name.clone(),
                        crate::components::tooltip::Place::Top,
                    )
                }),
            _ => d.child(missing_side()),
        });
    row_frame()
        .when(!file, |d| d.bg(white(0.018)))
        .flex()
        .items_center()
        .child(
            div()
                .w(px(28.))
                .flex_none()
                .pl(px(row.depth as f32 * 24.))
                .when(!file, |d| d.child(toggle(row.id.clone(), row.expanded))),
        )
        .child(local)
        .child(
            div()
                .w(px(120.))
                .h_full()
                .flex_none()
                .border_l_1()
                .border_r_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .justify_center()
                .when(file, |d| {
                    d.text_size(px(theme::TINY_SIZE))
                        .text_color(status_color)
                        .child(row.status_label.clone())
                }),
        )
        .child(remote)
        .into_any_element()
}

/// A side's header: the monitor or cloud glyph, the title and the summary.
fn source_header(glyph: &'static str, title: String, summary: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .p(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(20.))
                .flex_none()
                .text_color(hex(theme::MUTED)),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(theme::BODY))
                .child(title),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .child(summary),
        )
        .into_any_element()
}

/// The tree's scroller and its animated wheel, kept while the browser is
/// drawn.
type TreeScroll = (
    gpui::UniformListScrollHandle,
    crate::components::smooth_wheel::SmoothWheel,
);

/// The tree: the rows (only the visible ones are built), the comparison's
/// headers above them.
fn tree(
    rows: Rc<Vec<Row>>,
    comparison: bool,
    empty_message: bool,
    headers: Option<(String, String)>,
    actions_disabled: bool,
    (scroll, wheel): TreeScroll,
) -> AnyElement {
    let count = rows.len();
    let base = scroll.0.borrow().base_handle.clone();
    let list = uniform_list("cloud-save-rows", count, move |range, window, _| {
        TURNING.with(|t| t.set(false));
        let built = range
            .map(|i| {
                let row = &rows[i];
                if comparison {
                    diff_row(row, actions_disabled)
                } else {
                    local_row(row, actions_disabled)
                }
            })
            .collect::<Vec<_>>();
        if TURNING.with(|t| t.get()) {
            window.request_animation_frame();
        }
        built
    })
    .track_scroll(&scroll)
    .flex_1()
    .min_h(px(0.));
    // the scroll shadow: under the headers once the rows are scrolled (0.2s)
    let scrolled = f32::from(base.offset().y) < -0.5;
    let list = div()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(list)
        .child(
            div()
                .id("cloud-save-scroll-shadow")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(12.))
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(theme::black(0.28), 0.0),
                    gpui::linear_color_stop(theme::black(0.0), 1.0),
                ))
                .opacity(if scrolled { 1.0 } else { 0.0 })
                .transitions(|t| {
                    t.opacity(gpui::MotionDurationExt::with_easing(
                        gpui::millis(200),
                        theme::ease,
                    ))
                }),
        )
        .child(wheel.layer(base));
    div()
        .flex_1()
        .min_h(px(0.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.015))
        .overflow_hidden()
        .flex()
        .flex_col()
        .children(headers.map(|(local, remote)| {
            div()
                .h(px(38.))
                .flex_none()
                .bg(hex(theme::BACKGROUND))
                .border_b_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .child(div().w(px(28.)).flex_none())
                .child(source_header(
                    "ph-monitor",
                    t("cloud_save_v2_local_files"),
                    local,
                ))
                .child(
                    div()
                        .w(px(120.))
                        .h_full()
                        .flex_none()
                        .border_l_1()
                        .border_r_1()
                        .border_color(theme::border())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(theme::MUTED))
                        .child(t("cloud_save_v2_status")),
                )
                .child(source_header(
                    "ph-cloud",
                    t("cloud_save_v2_remote_files"),
                    remote,
                ))
        }))
        .map(|d| {
            if empty_message {
                d.child(
                    div()
                        .h(px(160.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_center()
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(theme::MUTED))
                        .child(t("cloud_save_v2_no_visible_differences")),
                )
            } else {
                d.child(list)
            }
        })
        .into_any_element()
}

/// Loading, or the error with Retry.
fn browser_state(error: bool, window: &mut Window) -> AnyElement {
    div()
        .flex_1()
        .min_h(px(240.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::border())
        .p(px(17.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(if error {
                    svg()
                        .path(icon("ph-warning-circle"))
                        .size(px(20.))
                        .text_color(hex(theme::ERROR))
                        .into_any_element()
                } else {
                    spinner(20., hex(theme::MUTED), window)
                })
                .child(
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(if error {
                            hex(theme::ERROR)
                        } else {
                            hex(theme::MUTED)
                        })
                        .child(t(if error {
                            "cloud_save_v2_files_error"
                        } else {
                            "cloud_save_v2_files_loading"
                        })),
                ),
        )
        .when(error, |d| {
            d.child(
                button("cloud-files-retry", ButtonTheme::Outline)
                    .label(t("cloud_save_v2_files_retry"))
                    .on_click(|_, _, _| retry()),
            )
        })
        .into_any_element()
}

fn add_button(adding: bool, disabled: bool, window: &mut Window) -> AnyElement {
    let b = button("cloud-files-add", ButtonTheme::Outline).disabled(disabled);
    let b = if adding {
        b.child(spinner(16., hex(theme::MUTED), window))
    } else {
        b.glyph("ph-plus", 16.)
    };
    b.label(t("cloud_save_v2_add_custom_path"))
        .on_click(|_, _, _| add_location())
        .into_any_element()
}

fn delete_button(disabled: bool) -> AnyElement {
    button("cloud-files-delete", ButtonTheme::Danger)
        .glyph("trash-16", 16.)
        .label(t("cloud_save_v2_delete"))
        .disabled(disabled)
        .on_click(|_, _, _| delete_all())
        .into_any_element()
}

/// The modal (800px, 1200px in a conflict; 760px tall). Deleting blocks closing.
pub(super) fn render(now: Instant, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let tree_scroll: TreeScroll = window
        .use_keyed_state("cloud-save-rows-scroll", cx, |_, _| {
            (gpui::UniformListScrollHandle::new(), Default::default())
        })
        .read(cx)
        .clone();
    let snapshot = with(|s| {
        ui::ensure_trees(s);
        let comparison_tree = ui::browser_is_comparison(s);
        let rows: Vec<Row> = s
            .trees
            .as_ref()
            .and_then(|trees| {
                let (roots, expand) = if comparison_tree {
                    (&trees.comparison, s.comparison_expand.as_ref())
                } else {
                    (&trees.local, s.local_expand.as_ref())
                };
                Some(
                    file_tree::visible_rows(roots, expand?)
                        .iter()
                        .map(|r| file_row(r, comparison_tree))
                        .collect(),
                )
            })
            .unwrap_or_default();
        let local_empty = s.trees.as_ref().is_none_or(|t| t.local.is_empty());
        let comparison_empty = s.trees.as_ref().is_none_or(|t| t.comparison.is_empty());
        (
            s.panel.clone(),
            s.browser.clone(),
            s.adding,
            s.rebinding.is_some(),
            s.removing.is_some(),
            s.deleting,
            s.show_only_changed,
            rows,
            local_empty,
            comparison_empty,
            s.layers[1].as_ref().map(clone_anim),
        )
    })?;
    let (
        p,
        b,
        adding,
        rebinding,
        removing,
        deleting,
        only_changed,
        rows,
        local_empty,
        comparison_empty,
        anim,
    ) = snapshot;
    let anim = anim?;
    let details = b.details.as_ref();
    let browser_loading = b.loading;
    let is_conflict = details.is_some_and(|d| d.state == CloudSaveState::Conflict);
    let title_conflict = is_conflict
        || p.overview
            .as_ref()
            .is_some_and(|o| o.state == CloudSaveState::Conflict);
    let policy = operation_policy(OperationState {
        is_adding_custom_path: adding,
        is_rebinding_custom_path: rebinding,
        is_removing_custom_path: removing,
        is_deleting_cloud_save: deleting,
        is_loading: b.loading,
        is_game_running: p.game_running,
        is_syncing: p.syncing,
    });
    let disabled = policy.actions_are_disabled;
    let has_save_data = presentation::has_data_to_delete(details);
    let operation = if deleting {
        Some(presentation::operation_presentation(
            None,
            "cloud_save_v2_deleting",
        ))
    } else if p.syncing {
        Some(presentation::operation_presentation(
            p.progress.as_ref(),
            presentation::SYNCING_LABEL_KEY,
        ))
    } else {
        None
    };
    let mut body = div()
        .size_full()
        .pt(px(24.))
        .pb(px(25.))
        .px(px(17.))
        .flex()
        .flex_col()
        .gap(px(12.));
    match details {
        None => body = body.child(browser_state(b.has_error, window)),
        Some(details) => {
            let source_summary = |count: u64, size: u64| {
                t_count(
                    "cloud_save_v2_source_summary",
                    count,
                    &[("size", Arg::from(bytes(size)))],
                )
            };
            let local_summary =
                source_summary(details.local.file_count, details.local.total_size_bytes);
            let remote_summary = details
                .active_snapshot
                .as_ref()
                .map(|a| source_summary(a.file_count, a.total_size_bytes))
                .unwrap_or_default();
            // the emulator save destinations to confirm, and the confirmed ones
            for section in super::destinations::sections(details, disabled) {
                body = body.child(section);
            }
            let toolbar = operation.is_some() || is_conflict || !local_empty || has_save_data;
            if toolbar {
                let mut bar = div()
                    .flex_none()
                    .pb(px(13.))
                    .border_b_1()
                    .border_color(theme::border())
                    .flex()
                    .items_center()
                    .gap(px(12.));
                if let Some(operation) = operation.as_ref() {
                    let count = ui::operation_count(operation);
                    bar = bar.child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(spinner(20., hex(theme::MUTED), window))
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(t(&operation.label_key)),
                            )
                            .when(!count.is_empty(), |d| {
                                d.child(text_muted("·")).child(text_muted(count))
                            }),
                    );
                } else if !is_conflict {
                    bar = bar.child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon("ph-monitor"))
                                    .size(px(20.))
                                    .text_color(hex(theme::MUTED)),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(t("cloud_save_v2_local_files")),
                            )
                            .child(text_muted(local_summary.clone())),
                    );
                }
                if !is_conflict {
                    bar = bar.child(
                        div()
                            .flex_none()
                            .flex()
                            .gap(px(8.))
                            .when(has_save_data, |d| d.child(delete_button(disabled)))
                            .child(add_button(adding, disabled, window)),
                    );
                } else {
                    if operation.is_none() {
                        // the counts over every comparison
                        let count = |status: ComparisonStatus| {
                            details
                                .comparisons
                                .iter()
                                .filter(|c| c.status == status)
                                .count() as u64
                        };
                        let mut chips = vec![
                            t_count(
                                "cloud_save_v2_diff_modified",
                                count(ComparisonStatus::Modified),
                                &[],
                            ),
                            t_count(
                                "cloud_save_v2_diff_local_only",
                                count(ComparisonStatus::LocalOnly),
                                &[],
                            ),
                            t_count(
                                "cloud_save_v2_diff_remote_only",
                                count(ComparisonStatus::RemoteOnly),
                                &[],
                            ),
                        ];
                        if !only_changed {
                            chips.push(t_count(
                                "cloud_save_v2_diff_unchanged",
                                count(ComparisonStatus::Unchanged),
                                &[],
                            ));
                        }
                        bar = bar.child(div().flex_1().flex().items_center().gap(px(8.)).children(
                            chips.into_iter().map(|chip| {
                                div()
                                    .h(px(27.))
                                    .px(px(9.))
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(theme::border())
                                    .bg(white(0.025))
                                    .flex()
                                    .items_center()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::MUTED))
                                    .child(chip)
                            }),
                        ));
                    }
                    bar = bar.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                // the filter's checkbox: muted
                                crate::components::checkbox::checkbox_colored(
                                    "cloud-only-changed",
                                    only_changed,
                                    t("cloud_save_v2_show_only_changed"),
                                    false,
                                    hex(theme::MUTED),
                                )
                                .on_click(|_, _, _| {
                                    with(|s| {
                                        s.show_only_changed = !s.show_only_changed;
                                        s.trees = None;
                                    });
                                    ui::render_all();
                                }),
                            )
                            .when(has_save_data, |d| d.child(delete_button(disabled))),
                    );
                }
                body = body.child(bar);
            }
            if b.has_error {
                body = body.child(
                    div()
                        .flex_none()
                        .p(px(8.))
                        .rounded(px(6.))
                        .bg(theme::rgba8(225, 29, 72, 0.08))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon("ph-warning-circle"))
                                .size(px(16.))
                                .text_color(hex(theme::ERROR)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::ERROR))
                                .child(t("cloud_save_v2_files_refresh_error")),
                        )
                        .child(
                            div()
                                .id("cloud-files-retry-link")
                                .text_size(px(theme::BUTTON_SIZE))
                                .text_color(hex(theme::ERROR))
                                .underline()
                                .cursor_pointer()
                                .on_click(|_, _, _| retry())
                                .child(t("cloud_save_v2_files_retry")),
                        ),
                );
            }
            let rows = Rc::new(rows);
            if is_conflict && details.active_snapshot.is_some() {
                body = body.child(tree(
                    rows,
                    true,
                    comparison_empty,
                    Some((local_summary, remote_summary)),
                    disabled,
                    tree_scroll,
                ));
            } else if !local_empty {
                body = body.child(tree(rows, false, false, None, disabled, tree_scroll));
            } else if is_conflict {
                body = body.child(
                    div()
                        .min_h(px(160.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme::BODY_SIZE))
                        .text_color(hex(theme::MUTED))
                        .child(t("cloud_save_v2_no_local_files")),
                );
            } else {
                body = body.child(
                    div()
                        .flex_1()
                        .min_h(px(240.))
                        .p(px(16.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(24.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.))
                                .text_center()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::BODY))
                                        .child(t("cloud_save_v2_no_local_files")),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme::BODY_SIZE))
                                        .text_color(hex(theme::MUTED))
                                        .child(t("cloud_save_v2_no_local_files_description")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child({
                                    let check = button("cloud-files-check", ButtonTheme::Primary)
                                        .disabled(disabled);
                                    let check = if browser_loading {
                                        check.child(spinner(16., hex(theme::BACKGROUND), window))
                                    } else {
                                        check.glyph("ph-arrow-clockwise", 16.)
                                    };
                                    check
                                        .label(t("cloud_save_v2_check_again"))
                                        .on_click(|_, _, _| retry())
                                })
                                .when(!has_save_data, |d| {
                                    d.child(add_button(adding, disabled, window))
                                }),
                        ),
                );
            }
        }
    }
    let width: f32 = if title_conflict { 1200. } else { 800. };
    let viewport = window.viewport_size();
    let width = width.min(f32::from(viewport.width) - 48.0);
    let height = 760f32.min(f32::from(viewport.height) - 48.0);
    let close_blocked = policy.close_is_blocked;
    CLOSE_BLOCKED.with(|b| b.set(close_blocked));
    // a fixed size, 760px tall (the window less 48), the content filling
    // what the header leaves
    Some(crate::components::modal::modal_frame_box(
        "cloud-files-modal",
        ModalSpec {
            title: t(if title_conflict {
                "cloud_save_v2_conflicts_modal_title"
            } else {
                "cloud_save_v2_files_modal_title"
            })
            .into(),
            description: Some(
                t(if title_conflict {
                    "cloud_save_v2_conflicts_modal_description"
                } else {
                    "cloud_save_v2_files_modal_description"
                })
                .into(),
            ),
            large: false,
            no_padding: true,
            count: None,
        },
        width,
        height,
        &anim,
        now,
        div().size_full().child(body).into_any_element(),
        move |_, _| {
            if !close_blocked {
                files_close();
            }
        },
    ))
}
