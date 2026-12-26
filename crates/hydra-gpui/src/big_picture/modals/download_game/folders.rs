//! Where a download goes: the folders the download dialog and the Epic
//! install dialog offer, whether the download fits, and "Another folder",
//! which opens Big Picture's folder list for this one download.
//!
//! `HYDRA_BP_DEV_OPEN=download-<name>` (test mode only) opens the dialog on
//! sample folders, see [`dev_samples`].

use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_core::repacks::{parse_bytes, required_free_space};
use serde_json::{Value, json};

use super::{Access, DownloadGame, DownloadGameModal, Step, handler, next_session, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::{Rows, Sizes, Tone, TvButton, notice, summary};
use crate::big_picture::modals::file_explorer::{FileExplorerModal, FileExplorerOptions};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::data::format_bytes;

/// How often an open dialog reads the free space again.
const SPACE_RECHECK: Duration = Duration::from_secs(2);
/// The room the focus outline needs around the scrolled folders.
const OUTLINE: f32 = 8.;

/// A folder to download into and its disk's space.
#[derive(Clone, Debug)]
pub(super) struct Directory {
    pub path: String,
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// Files can be made in it.
    pub writable: bool,
    /// A ROM folder of the console's emulator.
    pub rom: bool,
}

impl Directory {
    /// Reads the folder's disk (on a worker), and tries to write into the
    /// folder when `check_write` is on. A folder that doesn't exist yet is
    /// made by the download: its nearest existing parent answers for it.
    pub(super) fn read(path: String, rom: bool, check_write: bool) -> Self {
        let folder = Path::new(&path);
        let usage = hydra_downloads::manager::disk_usage(folder);
        let writable = crate::game::existing_ancestor(folder)
            .is_some_and(|folder| !check_write || crate::game::can_write(&folder));
        Directory {
            free: usage.map(|u| u.free),
            total: usage.map(|u| u.total),
            writable,
            rom,
            path,
        }
    }

    fn verdict(&self, size: Option<u64>, extract: bool) -> Verdict {
        if !self.writable {
            return Verdict::Locked;
        }
        let Some(free) = self.free else {
            return Verdict::Unread;
        };
        let Some(size) = size else {
            return Verdict::UnknownSize { free };
        };
        let needed = required_free_space(size);
        // the archives and what comes out of them
        let extracted = required_free_space(size.saturating_mul(2));
        if free < needed {
            Verdict::Short { needed, free }
        } else if extract && free < extracted {
            Verdict::ExtractionTight {
                needed: extracted,
                free,
            }
        } else {
            Verdict::Fits { needed, free }
        }
    }
}

/// Whether a download fits in a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Files can't be saved there.
    Locked,
    /// The disk's space couldn't be read.
    Unread,
    UnknownSize {
        free: u64,
    },
    Short {
        needed: u64,
        free: u64,
    },
    /// The download fits; its extraction may not.
    ExtractionTight {
        needed: u64,
        free: u64,
    },
    Fits {
        needed: u64,
        free: u64,
    },
}

impl Verdict {
    /// The download can't start there.
    pub(super) fn blocks(self) -> bool {
        matches!(self, Verdict::Locked | Verdict::Short { .. })
    }

    /// The line under the folders.
    pub(super) fn line(self, sizes: &Sizes) -> Option<AnyElement> {
        let space = |key: &str, needed: u64, free: u64, name: &'static str| {
            tr_with(
                key,
                &[
                    (name, format_bytes(needed as f64).into()),
                    ("available", format_bytes(free as f64).into()),
                ],
            )
        };
        Some(match self {
            Verdict::Unread => return None,
            Verdict::Locked => notice(
                Tone::Error,
                exact("Hydra can't save files in this folder. Choose another folder."),
                sizes,
            ),
            Verdict::Short { needed, free } => notice(
                Tone::Error,
                space(
                    "game_details.not_enough_space_on_disk",
                    needed,
                    free,
                    "required",
                ),
                sizes,
            ),
            Verdict::ExtractionTight { needed, free } => notice(
                Tone::Warning,
                space("big_picture.space_extraction", needed, free, "needed"),
                sizes,
            ),
            Verdict::Fits { needed, free } => summary(
                "download-simple",
                space("big_picture.space_needed", needed, free, "needed"),
                sizes,
            ),
            Verdict::UnknownSize { free } => summary(
                "download-simple",
                tr_with(
                    "big_picture.space_unknown_size",
                    &[("free", format_bytes(free as f64).into())],
                ),
                sizes,
            ),
        })
    }
}

/// Which dialog a folder is picked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum For {
    Download,
    Epic,
}

impl For {
    fn prefix(self) -> &'static str {
        match self {
            For::Download => "download-game-modal-disk",
            For::Epic => "epic-install-disk",
        }
    }

    fn other_id(self) -> String {
        format!("{}-other", self.prefix())
    }
}

fn explorer(root: &mut BigPicture) -> &mut FileExplorerModal {
    &mut root.download_explorer
}

pub(in crate::big_picture) fn new_explorer() -> FileExplorerModal {
    FileExplorerModal::new(explorer, "download-folder-picker")
}

impl DownloadGameModal {
    /// The folders `kind` offers and their focus ids.
    fn folders(&self, kind: For) -> Vec<(String, &Directory)> {
        self.directories
            .iter()
            .enumerate()
            .filter(|(_, d)| kind == For::Download || !d.rom)
            .map(|(index, d)| (format!("{}-{index}", kind.prefix()), d))
            .chain(self.other.iter().map(|d| (kind.other_id(), d)))
            .collect()
    }

    /// The folder picked for `kind`.
    pub(super) fn folder(&self, kind: For) -> Option<&Directory> {
        let path = match kind {
            For::Download => self.path.as_str(),
            For::Epic => self.epic.as_ref()?.path(),
        };
        self.directories
            .iter()
            .chain(&self.other)
            .find(|d| d.path == path)
    }

    pub(super) fn verdict(&self, kind: For) -> Option<Verdict> {
        let (size, extract) = match kind {
            For::Download => (self.option_size(), self.extract),
            // an install writes its files in place
            For::Epic => (self.epic.as_ref()?.choice_sizes().1, false),
        };
        Some(self.folder(kind)?.verdict(size, extract))
    }

    /// The chosen option's size.
    pub(super) fn option_size(&self) -> Option<u64> {
        self.selected_option
            .as_ref()?
            .get("fileSize")?
            .as_str()
            .and_then(parse_bytes)
            .filter(|size| *size > 0)
    }

    /// The rows of [`DownloadGameModal::render_folders`].
    pub(super) fn folder_rows(&self, kind: For) -> Vec<Vec<String>> {
        let mut ids: Vec<String> = self.folders(kind).into_iter().map(|(id, _)| id).collect();
        if self.other.is_none() {
            ids.push(kind.other_id());
        }
        ids.chunks(2).map(<[String]>::to_vec).collect()
    }

    /// The folder to focus when the picked one can't take the download: the
    /// first one that can, else "Another folder".
    pub(super) fn folder_with_room(&self, kind: For) -> String {
        let size = match kind {
            For::Download => self.option_size(),
            For::Epic => self.epic.as_ref().and_then(|e| e.choice_sizes().1),
        };
        self.folders(kind)
            .into_iter()
            .find(|(_, d)| !d.verdict(size, false).blocks())
            .map_or_else(|| kind.other_id(), |(id, _)| id)
    }

    /// The folders, two in a row, then "Another folder". The list scrolls
    /// when the dialog has no room for all of them.
    pub(super) fn render_folders(
        &self,
        kind: For,
        focus: &str,
        locked: bool,
        sizes: &Sizes,
        rows: &Rows,
        window: &mut Window,
    ) -> AnyElement {
        let access = self.access;
        let picked = self.folder(kind).map(|d| d.path.clone());
        let size = match kind {
            For::Download => self.option_size(),
            For::Epic => self.epic.as_ref().and_then(|e| e.choice_sizes().1),
        };
        let other_id = kind.other_id();
        let browse = Handler::new(move |_, cx| choose_folder(access, kind, cx));
        let mut cards: Vec<TvButton> = self
            .folders(kind)
            .into_iter()
            .map(|(id, d)| {
                let verdict = d.verdict(size, false);
                let selected = picked.as_deref() == Some(d.path.as_str());
                let path = d.path.clone();
                let click = if id == other_id {
                    browse.clone()
                } else {
                    handler(access, move |m, _| m.pick_folder(kind, path.clone()))
                };
                let button = TvButton::new(id, d.path.clone())
                    .path()
                    .row(folder_detail(d, verdict))
                    .icon(if verdict.blocks() {
                        "warning-circle-fill"
                    } else if selected {
                        "folder-open-fill"
                    } else {
                        "folder-open-duotone"
                    })
                    .on_click(click);
                if selected {
                    button.trailing_icon("check-circle-fill")
                } else {
                    button
                }
            })
            .collect();
        if self.other.is_none() {
            cards.push(
                TvButton::new(other_id, exact("Another folder"))
                    .path()
                    .row(Some(exact("Browse this device")))
                    .icon("folder-open-duotone")
                    .on_click(browse),
            );
        }
        let scroll_id = format!("{}-folders", kind.prefix());
        let gap = sizes.gap * 2. / 3.;
        let grid = nav::elements::in_scroll(&scroll_id, || {
            Group::vertical(format!("{scroll_id}-group"))
                .generated()
                .scope(|| {
                    let mut cards = cards.into_iter().map(|card| {
                        let card = card.disabled(locked);
                        let card = if card.id() == focus {
                            card.steal_focus()
                        } else {
                            card
                        };
                        div()
                            .flex_1()
                            .flex_basis(px(0.))
                            .min_w_0()
                            .child(card.render(sizes, rows, window))
                            .into_any_element()
                    });
                    let mut lines = Vec::new();
                    while let Some(first) = cards.next() {
                        let second = cards.next().unwrap_or_else(|| {
                            div().flex_1().flex_basis(px(0.)).into_any_element()
                        });
                        lines.push(
                            div()
                                .flex()
                                .flex_none()
                                .gap(px(gap))
                                .w_full()
                                .child(first)
                                .child(second),
                        );
                    }
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(gap))
                        .w_full()
                        .p(px(OUTLINE))
                        .children(lines)
                        .into_any_element()
                })
        });
        let line = sizes.small * 1.3 + sizes.body * 1.3 + 24.;
        scrolled(&scroll_id, &self.folders_scroll, line + OUTLINE * 2., grid)
    }

    /// Picks a folder for this download only; Settings stay as they are.
    fn pick_folder(&mut self, kind: For, path: String) {
        match kind {
            For::Download => {
                self.path_touched = true;
                self.path = path;
            }
            For::Epic => self.set_epic_path(path),
        }
    }
}

/// `content` in a box that scrolls with the focus, at least `min_height`
/// tall. It keeps the outline of the first and last items visible.
pub(super) fn scrolled(
    id: &str,
    handle: &gpui::ScrollHandle,
    min_height: f32,
    content: AnyElement,
) -> AnyElement {
    use gpui::{InteractiveElement, StatefulInteractiveElement};
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_shrink(1.)
        .min_h(px(min_height))
        .m(px(-OUTLINE))
        .child(nav::elements::scroll_probe(id, handle))
        .child(
            div()
                .id(gpui::SharedString::from(id.to_string()))
                .flex_shrink(1.)
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(content),
        )
        .into_any_element()
}

/// The line under a folder's path.
fn folder_detail(d: &Directory, verdict: Verdict) -> Option<gpui::SharedString> {
    if verdict == Verdict::Locked {
        return Some(exact("Can't save files here"));
    }
    let free = d.free?;
    let bytes = |n: u64| format_bytes(n as f64).into();
    let key = match (verdict, d.rom) {
        (Verdict::Short { .. }, _) => "big_picture.space_free_short",
        (_, true) => "big_picture.space_free_rom",
        _ => "big_picture.space_free_of",
    };
    Some(tr_with(
        key,
        &[
            ("free", bytes(free)),
            ("total", bytes(d.total.unwrap_or_default())),
        ],
    ))
}

/// "Another folder": the folder list, on the picked folder, or on the drives
/// when that one can't take the download.
fn choose_folder(access: Access, kind: For, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    root.update(cx, |root, cx| {
        let m = access(root);
        let blocked = m.verdict(kind).is_some_and(Verdict::blocks);
        let initial_path = m.folder(kind).map(|d| d.path.clone());
        let needed = match kind {
            For::Download => m.option_size(),
            For::Epic => m.epic.as_ref().and_then(|e| e.choice_sizes().1),
        }
        .map(required_free_space);
        let session = m.session;
        root.download_explorer.open_for_download(
            FileExplorerOptions {
                title: exact("Select Download Directory"),
                initial_path,
                filters: Vec::new(),
                select_directory: true,
                select_file_and_directory: false,
                on_select: Rc::new(move |path, cx| chosen(access, kind, session, path, cx)),
            },
            needed,
            blocked,
            cx,
        );
        cx.notify();
    });
}

/// A folder came back from the folder list: the dialog shows it once its
/// disk is read.
fn chosen(access: Access, kind: For, session: u64, path: String, cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            root.download_explorer.close();
            cx.notify();
        });
    }
    let check_write = crate::services::features::enabled("CHECK_DOWNLOAD_WRITE_PERMISSION");
    crate::ui_thread::spawn(
        "bp-download-folder",
        move || Directory::read(path, false, check_write),
        move |directory, cx| {
            update(access, cx, |m| {
                if m.session != session {
                    return;
                }
                let path = directory.path.clone();
                match m.directories.iter_mut().find(|d| d.path == path) {
                    // picked again: its space may have changed
                    Some(known) => {
                        *known = Directory {
                            rom: known.rom,
                            ..directory
                        }
                    }
                    None => m.other = Some(directory),
                }
                m.pick_folder(kind, path);
            })
        },
    );
}

/// Reads the folders' free space again while the dialog is open: a download
/// that didn't fit can start as soon as the player made room for it.
pub(super) fn watch_space(access: Access, session: u64, cx: &mut App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SPACE_RECHECK).await;
        cx.update(|cx| recheck_space(access, session, cx));
    })
    .detach();
}

fn recheck_space(access: Access, session: u64, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let paths: Option<Vec<String>> = root.update(cx, |root, _| {
        let m = access(root);
        (m.session == session && m.motion.visible())
            .then(|| m.shown_folders().map(|d| d.path.clone()).collect())
    });
    let Some(paths) = paths else { return };
    crate::ui_thread::spawn(
        "bp-download-space",
        move || {
            paths
                .into_iter()
                .map(|path| {
                    let usage = hydra_downloads::manager::disk_usage(Path::new(&path));
                    (path, usage.map(|u| u.free), usage.map(|u| u.total))
                })
                .collect::<Vec<_>>()
        },
        move |read, cx| {
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, cx| {
                    let m = access(root);
                    if m.session == session && m.update_space(&read) {
                        cx.notify();
                    }
                });
            }
            watch_space(access, session, cx);
        },
    );
}

impl DownloadGameModal {
    fn shown_folders(&self) -> impl Iterator<Item = &Directory> {
        self.directories.iter().chain(&self.other)
    }

    /// Takes the new readings. Returns whether one changed.
    fn update_space(&mut self, read: &[(String, Option<u64>, Option<u64>)]) -> bool {
        let mut changed = false;
        for directory in self.directories.iter_mut().chain(&mut self.other) {
            let Some((_, free, total)) = read.iter().find(|(path, ..)| *path == directory.path)
            else {
                continue;
            };
            changed |= (directory.free, directory.total) != (*free, *total);
            (directory.free, directory.total) = (*free, *total);
        }
        changed
    }
}

/// The folders to offer: the console's ROM folders first, then the download
/// folders of the settings. The path picked at first comes with them.
pub(super) fn read_directories(
    preferences: &serde_json::Map<String, Value>,
    platform: Option<&str>,
    check_write: bool,
) -> (String, Vec<Directory>) {
    let fallback = crate::game::default_downloads_path();
    let resolved = hydra_core::download_directories::resolve(preferences, &fallback);
    let roms = crate::game::rom_folders(&crate::app::db(), platform);
    let picked = roms.first().cloned().unwrap_or(resolved.default_path);
    let mut directories: Vec<Directory> = Vec::new();
    let paths = roms
        .into_iter()
        .map(|path| (path, true))
        .chain(resolved.all_paths.into_iter().map(|path| (path, false)));
    for (path, rom) in paths {
        if !directories.iter().any(|d| d.path == path) {
            directories.push(Directory::read(path, rom, check_write));
        }
    }
    (picked, directories)
}

/// Whether `platform` is a console whose ROMs have a folder of their own.
pub(super) fn has_rom_folders(platform: Option<&str>) -> bool {
    hydra_core::emulation::platform_to_system(platform).is_some()
        || hydra_core::emulation::platform_to_retroarch_platform(platform).is_some()
}

/// `HYDRA_BP_DEV_OPEN=download-<list|full|all|ok|tight|unknown|locked|rom|norom|many|epic>`
/// on the Home page: the dialog over made-up folders. Nothing is read or
/// written, and Start Download is not pressed in a test.
pub(in crate::big_picture) fn dev_samples(root: &mut BigPicture, cx: &mut Context<BigPicture>) {
    let open = crate::big_picture::pages::game_dev_open;
    let states = [
        "list", "full", "all", "ok", "tight", "unknown", "locked", "rom", "norom", "many", "epic",
    ];
    let Some(state) = states.into_iter().find(|s| open(&format!("download-{s}"))) else {
        return;
    };
    let games = crate::big_picture::library::games();
    let Some(game) = games.first() else { return };
    let platform = matches!(state, "rom" | "norom").then(|| "Sony Playstation 2".to_string());
    let m = root.pages.home_download_modal();
    m.open(
        DownloadGame {
            platform,
            ..crate::big_picture::layout::sidebar::download_game_props(game)
        },
        cx,
    );
    if state == "list" {
        return;
    }
    // what the real folders answer is late
    m.session = next_session();
    const GB: u64 = 1024 * 1024 * 1024;
    let folder = |path: &str, free: u64, total: u64| Directory {
        path: path.into(),
        free: Some(free * GB / 10),
        total: Some(total * GB),
        writable: true,
        rom: false,
    };
    let rom = |path: &str, free: u64, total: u64| Directory {
        rom: true,
        ..folder(path, free, total)
    };
    let (c, d) = (
        folder("C:\\Downloads", 92, 476),
        folder("D:\\Games", 2120, 931),
    );
    m.directories = match state {
        "full" => vec![c, d],
        "epic" => vec![folder("C:\\Downloads", 20, 476), d],
        "all" => vec![c, folder("D:\\Games", 38, 931)],
        "tight" => vec![folder("C:\\Downloads", 224, 476), d],
        "locked" => vec![
            Directory {
                writable: false,
                ..folder("C:\\Program Files", 480, 476)
            },
            d,
        ],
        "rom" => vec![
            rom("D:\\ROMs\\PS2", 2120, 931),
            rom("E:\\PlayStation 2", 14336, 1863),
            c,
            d,
        ],
        "many" => (1..=9)
            .map(|n| {
                folder(
                    &format!("D:\\Games\\A long name for a folder of games\\Shelf {n}\\Downloads"),
                    2120,
                    931,
                )
            })
            .collect(),
        _ => vec![d, c],
    };
    m.path = m.directories[0].path.clone();
    m.preparing = false;
    if state == "epic" {
        let mut member = serde_json::Map::new();
        member.insert("objectId".into(), json!(game.object_id()));
        member.insert("title".into(), json!(game.title()));
        m.open_epic(hydra_core::library::LibraryGame(member.into()));
        m.set_epic_path(m.path.clone());
        return;
    }
    m.selected_option = Some(json!({
        "id": "sample",
        "title": game.title(),
        "fileSize": if state == "unknown" { "" } else { "15.1 GB" },
        "uris": ["magnet:?xt=urn:btih:0000000000000000000000000000000000000000", "https://gofile.io/d/sample"],
    }));
    m.step = Step::Options;
}

/// The label over the folders: a console without a ROM folder says why the
/// download folders are used.
pub(super) fn folders_label(m: &DownloadGameModal) -> gpui::SharedString {
    let label = exact("Download directory");
    let platform = m.game.platform.as_deref();
    if m.preparing || !has_rom_folders(platform) || m.directories.iter().any(|d| d.rom) {
        return label;
    }
    let reason = tr_with(
        "big_picture.no_rom_folder",
        &[("platform", platform.unwrap_or_default().to_string().into())],
    );
    format!("{label}. {reason}").into()
}

/// `tr` for the dialog's title over the options.
pub(super) fn options_title() -> gpui::SharedString {
    tr("game_details.download_settings")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;
    const HALF: u64 = GB / 2;

    fn folder(free: u64) -> Directory {
        Directory {
            path: "D:\\Games".into(),
            free: Some(free),
            total: Some(1000 * GB),
            writable: true,
            rom: false,
        }
    }

    #[test]
    fn a_download_starts_only_where_it_fits() {
        let size = Some(15 * GB);
        assert!(folder(15 * GB).verdict(size, false).blocks());
        assert_eq!(
            folder(15 * GB + HALF).verdict(size, false),
            Verdict::Fits {
                needed: 15 * GB + HALF,
                free: 15 * GB + HALF
            }
        );
        // a small one still needs what the engine asks for
        assert!(folder(GB - 1).verdict(Some(1), false).blocks());
    }

    #[test]
    fn a_tight_extraction_only_warns() {
        let verdict = folder(20 * GB).verdict(Some(15 * GB), true);
        assert_eq!(
            verdict,
            Verdict::ExtractionTight {
                needed: 30 * GB + HALF,
                free: 20 * GB
            }
        );
        assert!(!verdict.blocks());
    }

    #[test]
    fn an_unknown_size_never_blocks_and_a_protected_folder_does() {
        assert!(!folder(0).verdict(None, true).blocks());
        let locked = Directory {
            writable: false,
            ..folder(500 * GB)
        };
        assert_eq!(locked.verdict(Some(GB), true), Verdict::Locked);
        assert!(locked.verdict(None, false).blocks());
    }
}
