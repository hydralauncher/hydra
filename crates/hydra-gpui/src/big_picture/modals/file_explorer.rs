//! Browse the disk inside Big Picture and pick a file (or a folder): the
//! drives, the current folder's entries filtered by extension, "Select this
//! directory", the read-only path field.
//!
//! The logic is `hydra_core::file_explorer` (the folder's entries, the
//! drives, the path info, the filters, the parent path) and the icons
//! `hydra_bp_data::helpers::file_entry_icon`. Reads only.
//!
//! The shell's `Modal` has no back button, so the chrome is drawn here as
//! the download modal's (TODO(shell)). B goes to the parent folder
//! (then the drives, then closes); holding B closes; Escape doesn't.
//!
//! Animations: the dialog's presence (the shell's `ModalMotion`), the rows' background
//! (0.15s ease) and their size's fade (0.15s ease), the skeleton's shimmer.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_core::file_explorer::{self as fe, DirectoryEntry, FileFilter};

use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::empty_state::EmptyState;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tv_dialog::{Hint, Pad, Sizes, Tone, hints, notice};
use crate::big_picture::components::{css, exact, icon};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;

/// Finds the opener's explorer from the root.
pub type Access = fn(&mut BigPicture) -> &mut FileExplorerModal;
/// Called with the picked path.
pub type OnSelect = Rc<dyn Fn(String, &mut App)>;

const SKELETON_COUNT: usize = 6;
const SELECT_DIR_ID: &str = "file-explorer-select-dir";

fn drive_focus_id(drive: &str) -> String {
    format!("file-explorer-drive-{drive}")
}

fn entry_focus_id(path: &str) -> String {
    format!("file-explorer-entry-{path}")
}

/// What the explorer opens with.
pub struct FileExplorerOptions {
    pub title: SharedString,
    pub initial_path: Option<String>,
    pub filters: Vec<FileFilter>,
    pub select_directory: bool,
    pub select_file_and_directory: bool,
    pub on_select: OnSelect,
}

/// Picking a folder to download into.
#[derive(Clone, Copy, Debug)]
struct Space {
    /// The free space to look for, when the size is known.
    needed: Option<u64>,
    /// Open on the drives, on the first one with enough room.
    drives: bool,
}

pub struct FileExplorerModal {
    access: Access,
    layer_id: String,
    motion: ModalMotion,
    options: Option<FileExplorerOptions>,
    /// Opened from a sofa-sized dialog: its sizes, and a white row under
    /// the focus.
    large: bool,
    current_path: String,
    entries: Vec<DirectoryEntry>,
    drives: Vec<String>,
    /// The free space of the drives and of the current folder's one, for
    /// [`FileExplorerModal::open_for_download`].
    space: Option<Space>,
    drives_free: Vec<Option<u64>>,
    /// The free space where the current folder is.
    free: Option<u64>,
    loading: bool,
    error: Option<String>,
    /// Why the current folder was refused ([`FileExplorerModal::refuse`]).
    refused: Option<SharedString>,
    /// The folder B just left: it gets the focus.
    left: Option<String>,
    /// `left`'s row waits for the focus: "Select this directory" is in both
    /// lists, so the focus may stay on it.
    focus_left: bool,
    /// Bumped on every load: late answers are dropped.
    request: u64,
    scroll: gpui::ScrollHandle,
}

fn update(access: Access, cx: &mut App, f: impl FnOnce(&mut FileExplorerModal)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(access(root));
            cx.notify();
        });
    }
}

fn handler(access: Access, f: impl Fn(&mut FileExplorerModal) + 'static) -> Handler {
    let f = Rc::new(f);
    Handler::new(move |_, cx| {
        let f = f.clone();
        update(access, cx, move |m| f(m));
    })
}

/// Calls the opener with the picked path after the root's update (the
/// opener updates the root again).
fn select(access: Access, path: String) -> Handler {
    Handler::new(move |_, cx| {
        let Some(root) = crate::big_picture::root() else {
            return;
        };
        let on_select = root.update(cx, |root, _| {
            access(root).options.as_ref().map(|o| o.on_select.clone())
        });
        if let Some(on_select) = on_select {
            on_select(path.clone(), cx);
        }
    })
}

impl FileExplorerModal {
    pub fn new(access: Access, layer_id: impl Into<String>) -> Self {
        FileExplorerModal {
            access,
            layer_id: layer_id.into(),
            motion: ModalMotion::new(),
            options: None,
            large: false,
            current_path: String::new(),
            entries: Vec::new(),
            drives: Vec::new(),
            space: None,
            drives_free: Vec::new(),
            free: None,
            loading: false,
            error: None,
            refused: None,
            left: None,
            focus_left: false,
            request: 0,
            scroll: gpui::ScrollHandle::new(),
        }
    }

    /// [`FileExplorerModal::open`] over a [`TvDialog`](crate::big_picture::components::tv_dialog::TvDialog).
    pub fn open_large(&mut self, options: FileExplorerOptions, cx: &mut Context<BigPicture>) {
        self.open(options, cx);
        self.large = true;
    }

    /// [`FileExplorerModal::open_large`] for a folder that will hold games: it
    /// shows the free space. `drives` opens it on the list of drives, on the first
    /// one with `needed` bytes free.
    pub fn open_for_download(
        &mut self,
        options: FileExplorerOptions,
        needed: Option<u64>,
        drives: bool,
        cx: &mut Context<BigPicture>,
    ) {
        self.open_large(options, cx);
        self.space = Some(Space { needed, drives });
    }

    /// The drive that gets the focus first.
    fn first_drive(&self) -> Option<&String> {
        let needed = self.space.and_then(|s| s.needed);
        self.drives
            .iter()
            .zip(&self.drives_free)
            .find(|(_, free)| needed.is_some_and(|needed| free.is_some_and(|f| f >= needed)))
            .map(|(drive, _)| drive)
            .or(self.drives.first())
    }

    /// Opens the explorer: resolve the start folder, list the drives.
    pub fn open(&mut self, options: FileExplorerOptions, _cx: &mut Context<BigPicture>) {
        self.large = false;
        self.space = None;
        self.drives_free.clear();
        let initial = options.initial_path.clone();
        self.options = Some(options);
        self.current_path.clear();
        self.entries.clear();
        self.drives.clear();
        self.error = None;
        self.loading = true;
        self.request += 1;
        self.motion.set_visible(true, Instant::now());
        let (access, request) = (self.access, self.request);
        let preferences = crate::app::preferences();
        crate::ui_thread::spawn(
            "bp-file-explorer-start",
            move || {
                let downloads = preferences
                    .get("downloadsPath")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string);
                let fallback = crate::game::default_downloads_path();
                let start =
                    fe::resolve_start_path(initial.as_deref(), downloads.as_deref(), &fallback);
                let drives = fe::list_drives();
                let free: Vec<Option<u64>> = drives
                    .iter()
                    .map(|drive| hydra_downloads::manager::disk_usage(std::path::Path::new(drive)))
                    .map(|usage| usage.map(|usage| usage.free))
                    .collect();
                (start, drives, free)
            },
            move |(start, drives, free), cx| {
                update(access, cx, |m| {
                    if m.request != request {
                        return;
                    }
                    m.drives = drives;
                    m.drives_free = free;
                    let on_drives = m.space.is_some_and(|space| space.drives);
                    m.navigate(if on_drives { String::new() } else { start });
                })
            },
        );
    }

    /// The opener can't use `path`: the list stays open and says why, unless
    /// it shows another folder by now.
    pub fn refuse(&mut self, path: &str, why: SharedString) {
        if self.current_path == path {
            self.refused = Some(why);
        }
    }

    pub fn is_open(&self) -> bool {
        self.motion.visible()
    }

    /// Another value once the explorer shows another folder, closes or opens
    /// again: a slow answer about a choice only counts while it is the same.
    pub fn visit(&self) -> u64 {
        self.request
    }

    /// Closes the explorer.
    pub fn close(&mut self) {
        self.motion.set_visible(false, Instant::now());
        self.request += 1;
    }

    /// Go to `path` and load the folder.
    fn navigate(&mut self, path: String) {
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.current_path = path.clone();
        self.request += 1;
        self.error = None;
        self.free = None;
        self.refused = None;
        self.left = None;
        self.focus_left = false;
        if path.is_empty() {
            self.entries.clear();
            self.loading = false;
            return;
        }
        self.loading = true;
        let (access, request) = (self.access, self.request);
        let space = self.space.is_some();
        crate::ui_thread::spawn(
            "bp-file-explorer-read",
            move || {
                let entries = fe::read_directory(&path).map_err(|e| e.kind());
                // another drive can be mounted at any folder
                let usage = space
                    .then(|| hydra_downloads::manager::disk_usage(std::path::Path::new(&path)));
                (entries, usage.flatten().map(|usage| usage.free))
            },
            move |(result, free), cx| {
                update(access, cx, |m| {
                    if m.request != request {
                        return;
                    }
                    m.loading = false;
                    m.free = free;
                    match result {
                        Ok(entries) => m.entries = entries,
                        Err(kind) => {
                            m.entries.clear();
                            m.error = Some(
                                tr(match kind {
                                    std::io::ErrorKind::PermissionDenied => {
                                        "big_picture.file_explorer_error_eacces"
                                    }
                                    std::io::ErrorKind::NotFound => {
                                        "big_picture.file_explorer_error_enoent"
                                    }
                                    std::io::ErrorKind::NotADirectory => {
                                        "big_picture.file_explorer_error_enotdir"
                                    }
                                    _ => "big_picture.file_explorer_error_default",
                                })
                                .to_string(),
                            );
                        }
                    }
                })
            },
        );
    }

    /// The folder above, None on a drive or a place of the list of drives.
    fn parent(&self) -> Option<String> {
        if self.drives.contains(&self.current_path) {
            return None;
        }
        fe::parent_path(&self.current_path)
    }

    /// B: the parent, else the drives, else close.
    fn back(&mut self) {
        if self.has_parent() {
            self.go_to_parent();
        } else {
            self.close();
        }
    }

    fn has_parent(&self) -> bool {
        !self.current_path.is_empty() && (self.parent().is_some() || !self.drives.is_empty())
    }

    /// The header's back button: the parent, else the drives.
    fn go_to_parent(&mut self) {
        let left = self.current_path.clone();
        if let Some(parent) = self.parent() {
            self.navigate(parent);
        } else if !self.drives.is_empty() {
            self.navigate(String::new());
        }
        self.left = Some(left);
        self.focus_left = true;
    }

    /// The row of the folder B left, when the list shows it.
    fn left_focus_id(&self, entries: &[DirectoryEntry]) -> Option<String> {
        let left = self.left.as_ref()?;
        if self.current_path.is_empty() {
            return self.drives.contains(left).then(|| drive_focus_id(left));
        }
        entries
            .iter()
            .any(|e| e.path == *left)
            .then(|| entry_focus_id(left))
    }

    fn filtered(&self) -> Vec<DirectoryEntry> {
        let Some(options) = &self.options else {
            return Vec::new();
        };
        if !self.drives.is_empty() && self.current_path.is_empty() {
            return Vec::new();
        }
        let filters = fe::normalize_filters(&options.filters);
        self.entries
            .iter()
            .filter(|e| {
                fe::matches_filters(
                    e,
                    filters.as_ref(),
                    options.select_directory && !options.select_file_and_directory,
                )
            })
            .cloned()
            .collect()
    }

    /// The modal while it is mounted: a portal over the window.
    pub fn render(
        &mut self,
        window: &mut Window,
        _cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        if !self.motion.mounted(now) {
            return None;
        }
        if self.motion.running(now) || self.loading {
            window.request_animation_frame();
        }
        let access = self.access;
        let layer_id = self.layer_id.clone();
        let pointer = nav::pointer_events();
        let visible = self.motion.visible();
        let exiting = self.motion.exiting(now);
        let entries = self.filtered();
        let select_directory = self.options.as_ref().is_some_and(|o| o.select_directory);
        let show_select_dir = select_directory && !self.current_path.is_empty();
        let show_drives = self.current_path.is_empty() && !self.drives.is_empty();
        // the first focus
        let initial_focus = if let Some(left) = self.left_focus_id(&entries) {
            if std::mem::take(&mut self.focus_left) {
                let left = left.clone();
                window.on_next_frame(move |window, _| {
                    nav::set_focus(&left, window);
                });
            }
            Some(left)
        } else if show_select_dir {
            Some(SELECT_DIR_ID.to_string())
        } else if show_drives {
            self.first_drive().map(|d| drive_focus_id(d))
        } else {
            entries.first().map(|e| entry_focus_id(&e.path))
        };
        let large = self.large.then(|| Sizes::of(window));
        let pad = large.map_or(theme::spacing(6.), |s| s.pad);
        let title_size = large.map_or(16., |s| s.title);
        let title = self
            .options
            .as_ref()
            .map(|o| o.title.clone())
            .unwrap_or_default();
        let has_parent = self.has_parent();

        let element = nav::elements::without_region(|| {
            // press B → back, hold B → close
            let mut actions = ScreenActions::default();
            if exiting {
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, _| {})));
            } else if visible {
                let layer = layer_id.clone();
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                    move |_, cx| {
                        if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                            update(access, cx, |m| m.back());
                        }
                    },
                )));
                actions.hold.b = Some(ScreenActionDefinition::Handler(handler(access, |m| {
                    m.close()
                })));
            }
            nav::screen_actions(format!("file-explorer-back-{layer_id}"), actions);

            let mut layer = Layer::new(layer_id.clone()).generated();
            if let Some(initial) = &initial_focus {
                layer = layer.initial_focus(initial.clone());
            }
            let content =
                layer.scope(|| self.render_body(&entries, show_select_dir, show_drives, window));

            let close = div()
                .id("file-explorer-close")
                .absolute()
                .right(px(pad))
                .top(px(pad))
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.5)
                .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                .child(icon("x", 24., theme::text()))
                .when(pointer, |d| {
                    let on_close = handler(access, |m| m.close());
                    d.cursor_pointer()
                        .hover(|s| s.opacity(1.))
                        .on_click(move |_, window, cx| (on_close.0)(window, cx))
                });
            let back = has_parent.then(|| {
                let on_back = handler(access, |m| m.go_to_parent());
                div()
                    .id("file-explorer-back")
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(theme::SPACING_UNIT))
                    .rounded(px(theme::spacing(1.5)))
                    .opacity(0.8)
                    .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                    .child(icon("arrow-left", 20., theme::text()))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.opacity(1.))
                            .on_click(move |_, window, cx| (on_back.0)(window, cx))
                    })
            });
            let header = div()
                .relative()
                .flex()
                .flex_col()
                .flex_none()
                .p(px(pad))
                .gap(px(theme::spacing(2.)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::SPACING_UNIT))
                        .opacity(0.8)
                        .text_size(px(title_size))
                        .line_height(theme::normal_line_height(title_size))
                        .font_weight(FontWeight::BOLD)
                        .children(back)
                        .child(title.clone()),
                )
                .child(close);
            let viewport = window.viewport_size();
            let (viewport_w, viewport_h) = (f32::from(viewport.width), f32::from(viewport.height));
            // max height: the window's less 64px, at most 60% of it
            let max_h = (viewport_h - theme::spacing(6.))
                .min(viewport_h - 64.)
                .min(viewport_h * if large.is_some() { 0.8 } else { 0.6 });
            let width = large.map_or(672., |s| s.explorer);
            let opacity = self.motion.opacity(now);
            let aside = div()
                .id(SharedString::from(format!("modal-{layer_id}")))
                .relative()
                .flex()
                .flex_col()
                .overflow_hidden()
                .w(px(width.min(viewport_w - 24.)))
                .max_h(px(max_h))
                .rounded(px(theme::spacing(3.)))
                .bg(theme::background())
                .border_1()
                .border_color(theme::secondary())
                .text_color(theme::text())
                .shadow(vec![crate::big_picture::components::css_shadow(
                    0.,
                    24.,
                    80.,
                    theme::black(0.55),
                )])
                .opacity(opacity)
                .when(opacity < 1., |d| d.opacity_group())
                .transform(
                    gpui::ElementTransform::translate(px(0.), px(self.motion.y(now)))
                        .then_scale(self.motion.scale(now)),
                )
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(
                    // the body: the divider and the content. The dialog
                    // only has a max height, so the content's `flex: 1`
                    // basis falls back to its content's height and a dialog
                    // held to 60% of the window shrinks the divider with
                    // it, each by its share, as the shared modal does
                    // (`components::modal`)
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(
                            div()
                                .h(px(1.))
                                .flex_shrink(1.)
                                .min_h(px(0.))
                                .mx(px(pad))
                                .bg(theme::white(0.1)),
                        )
                        .child(
                            // the content: a flex column that fills the rest, clipped
                            div()
                                .flex()
                                .flex_col()
                                .flex_grow(1.)
                                .flex_shrink(1.)
                                .flex_basis(gpui::Length::Auto)
                                .min_h(px(0.))
                                .overflow_hidden()
                                .p(px(pad))
                                .gap(px(pad))
                                .child(content)
                                .children(large.map(|sizes| {
                                    let mut list = vec![Hint::new(Pad::Confirm, "Select")];
                                    if has_parent {
                                        list.push(Hint::new(Pad::Back, "Back"));
                                        list.push(Hint::new(Pad::Back, "Close").hold());
                                    } else {
                                        list.push(Hint::new(Pad::Back, "Close"));
                                    }
                                    div().flex_none().child(hints(list, &sizes))
                                })),
                        ),
                );
            let layer = layer_id.clone();
            let on_backdrop = handler(access, |m| m.close());
            // out of the flow: another dialog may open over this one
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(viewport_w))
                .h(px(viewport_h))
                .child(
                    crate::big_picture::components::backdrop::backdrop(
                        self.motion.backdrop(now),
                        None,
                    )
                    .id(SharedString::from(format!("backdrop-{layer_id}")))
                    .when(visible, |d| {
                        d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                                (on_backdrop.0)(window, cx);
                            }
                        })
                    })
                    .occlude()
                    .child(aside),
                )
                .into_any_element()
        });
        // the backdrop: the shell's modal layer, over the page and under the
        // header and the sidebar
        crate::big_picture::components::modal::layer_portal(element);
        None
    }

    /// The explorer's body: the skeletons, the error, or the path field
    /// and the list.
    fn render_body(
        &self,
        entries: &[DirectoryEntry],
        show_select_dir: bool,
        show_drives: bool,
        window: &mut Window,
    ) -> AnyElement {
        let access = self.access;
        let large = self.large.then(|| Sizes::of(window));
        let text = large.map_or(14., |s| s.body);
        let glyph_size = large.map_or(22., |s| s.icon);
        let body = div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .flex_1()
            .min_h_0();
        if self.loading {
            let skeletons = (0..SKELETON_COUNT).map(|_| {
                crate::big_picture::components::skeleton::skeleton(1500., window)
                    .h(px(large.map_or(36., |s| s.button)))
                    .rounded(px(theme::spacing(1.5)))
                    .into_any_element()
            });
            return body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(2.)))
                        .py(px(theme::spacing(2.)))
                        .children(skeletons),
                )
                .into_any_element();
        }
        if let Some(error) = &self.error {
            return body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .p(px(theme::spacing(8.)))
                        .text_size(px(text))
                        .text_color(theme::text_error())
                        .child(SharedString::from(error.clone())),
                )
                .into_any_element();
        }
        let path_field = div()
            .relative()
            .flex()
            .items_center()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .h(px(large.map_or(44., |s| s.button)))
                    .py(px(theme::spacing(2.)))
                    .pr(px(theme::spacing(4.)))
                    .pl(px(large.map_or(46., |s| s.icon + 26.)))
                    .rounded(px(theme::spacing(2.)))
                    .border_1()
                    .border_color(theme::secondary_border())
                    .bg(theme::background())
                    .text_size(px(text))
                    .line_height(px(large.map_or(16.59, |s| s.body * 1.35)))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .map(|d| {
                        if self.current_path.is_empty() {
                            d.text_color(theme::text_secondary())
                                .child(exact(&tr("big_picture.file_explorer_path_placeholder")))
                        } else {
                            d.text_color(theme::text()).child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis_start()
                                    .child(SharedString::from(self.current_path.clone())),
                            )
                        }
                    })
                    .children(self.free.map(|free| {
                        div()
                            .flex_none()
                            .pl(px(theme::spacing(4.)))
                            .text_size(px(large.map_or(12., |s| s.small)))
                            .text_color(theme::text_secondary())
                            .child(free_label(free))
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left(px(10.))
                    .flex()
                    .items_center()
                    .child(icon(
                        "folder-open-fill-24",
                        large.map_or(24., |s| s.icon),
                        theme::text_secondary(),
                    )),
            );
        let list_region = format!("file-explorer-region-{}", self.layer_id);
        // the list follows the focus
        let scroll_id = format!("{list_region}-scroll");
        let list = Group::vertical(list_region.clone()).scope(|| {
            nav::elements::in_scroll(&scroll_id, || {
                let row = |focus_id: String,
                           glyph: &str,
                           name: SharedString,
                           meta: Option<String>,
                           action: Handler| {
                    let focus_visible = nav::is_focus_visible(&focus_id);
                    // white under the focus, as the dialog's buttons
                    let white = large.is_some() && focus_visible;
                    let pointer = nav::pointer_events();
                    let group = SharedString::from(format!("{focus_id}-row"));
                    let glyph = icon(
                        glyph,
                        glyph_size,
                        if white {
                            theme::background()
                        } else {
                            theme::text()
                        },
                    );
                    FocusItem::new(focus_id.clone())
                        .label(name.to_string())
                        .primary(action.clone())
                        .on_click(action)
                        .wrap(
                            div()
                                .id(SharedString::from(focus_id))
                                .group(group.clone())
                                .flex()
                                .items_center()
                                .gap(px(theme::spacing(2.)))
                                .w_full()
                                .py(px(theme::spacing(2.)))
                                .px(px(theme::spacing(3.)))
                                .rounded(px(theme::spacing(1.5)))
                                .text_size(px(text))
                                .text_color(if white {
                                    theme::background()
                                } else {
                                    theme::text()
                                })
                                .when_some(large, |d, s| {
                                    d.flex_none()
                                        .min_h(px(s.button))
                                        .px(px(s.gap))
                                        .gap(px(s.gap))
                                        .bg(theme::secondary())
                                })
                                .when(focus_visible, |d| d.bg(theme::secondary_hover()))
                                .when(white, |d| d.bg(theme::white(1.)))
                                .transitions(|t| t.bg(css(150, crate::theme::ease)))
                                .when(pointer, |d| {
                                    let hover = if white {
                                        theme::white(1.)
                                    } else {
                                        theme::secondary_hover()
                                    };
                                    d.cursor_pointer().hover(move |s| s.bg(hover))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_none()
                                        .when(!white, |d| d.opacity(0.7))
                                        .child(glyph),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        // room for the descenders
                                        .when(large.is_some(), |d| d.line_height(px(text * 1.35)))
                                        .child(name),
                                )
                                .children(meta.map(|meta| {
                                    div()
                                        .id(SharedString::from(format!("{group}-meta")))
                                        .ml_auto()
                                        .flex_none()
                                        .whitespace_nowrap()
                                        .text_size(px(large.map_or(12., |s| s.small)))
                                        .text_color(if white {
                                            theme::background()
                                        } else {
                                            theme::text_secondary()
                                        })
                                        .opacity(if large.is_some() {
                                            1.
                                        } else if focus_visible {
                                            0.6
                                        } else {
                                            0.
                                        })
                                        .transitions(|t| t.opacity(css(150, crate::theme::ease)))
                                        .when(large.is_none(), |d| {
                                            d.group_hover(group.clone(), |s| s.opacity(0.6))
                                        })
                                        .child(SharedString::from(meta))
                                })),
                        )
                        .into_any_element()
                };
                let mut items: Vec<AnyElement> = Vec::new();
                if show_select_dir {
                    items.push(row(
                        SELECT_DIR_ID.to_string(),
                        "check-circle-fill-22",
                        exact(&tr("big_picture.file_explorer_select_this_directory")),
                        None,
                        select(access, self.current_path.clone()),
                    ));
                }
                if show_drives {
                    items.push(
                        div()
                            .py(px(theme::spacing(2.)))
                            .px(px(theme::spacing(3.)))
                            .text_size(px(large.map_or(12., |s| s.small)))
                            .text_color(theme::text_secondary())
                            .child(SharedString::from(
                                exact(&tr("big_picture.file_explorer_drives")).to_uppercase(),
                            ))
                            .into_any_element(),
                    );
                    for (at, drive) in self.drives.iter().enumerate() {
                        let target = drive.clone();
                        items.push(row(
                            drive_focus_id(drive),
                            "fe-folder",
                            SharedString::from(drive.clone()),
                            self.drives_free
                                .get(at)
                                .copied()
                                .flatten()
                                .map(|free| free_label(free).to_string()),
                            handler(access, move |m| m.navigate(target.clone())),
                        ));
                    }
                }
                if entries.is_empty() && !show_drives {
                    let title = if select_directory_title(self) {
                        tr("big_picture.file_explorer_empty_directory")
                    } else {
                        tr("big_picture.file_explorer_empty_folder")
                    };
                    items.push(
                        div()
                            .pt(px(theme::spacing(4.)))
                            .pb(px(theme::spacing(16.)))
                            .child(
                                EmptyState::new(exact(&title))
                                    .icon("folder-open-fill-32")
                                    .render(window),
                            )
                            .into_any_element(),
                    );
                }
                for entry in entries {
                    let glyph =
                        hydra_bp_data::helpers::file_entry_icon::directory_entry_icon(entry);
                    let meta = entry
                        .is_file
                        .then(|| crate::data::format_bytes(entry.size as f64));
                    let picked = entry.clone();
                    items.push(row(
                        entry_focus_id(&entry.path),
                        &format!("fe-{}", glyph.phosphor_name()),
                        SharedString::from(entry.name.clone()),
                        meta,
                        // a folder opens, a file is picked
                        if picked.is_directory {
                            handler(access, move |m| m.navigate(picked.path.clone()))
                        } else {
                            select(access, picked.path.clone())
                        },
                    ));
                }
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(nav::elements::scroll_probe(&scroll_id, &self.scroll))
                    .child(
                        div()
                            .id(SharedString::from(list_region.clone()))
                            .relative()
                            .flex()
                            .flex_col()
                            // the focus group's 16px gap
                            .gap(px(16.))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(nav::elements::region_probe(&list_region))
                            .children(items),
                    )
            })
        });
        body.child(path_field)
            .children(self.refused.clone().map(|why| {
                div().flex_none().py(px(theme::spacing(2.))).child(notice(
                    Tone::Error,
                    why,
                    &Sizes::of(window),
                ))
            }))
            .child(list)
            .into_any_element()
    }
}

fn free_label(free: u64) -> SharedString {
    crate::app::tr_with(
        "big_picture.space_free",
        &[("free", crate::data::format_bytes(free as f64).into())],
    )
}

fn select_directory_title(m: &FileExplorerModal) -> bool {
    m.options.as_ref().is_some_and(|o| o.select_directory)
}
