//! Browse the disk inside Big Picture and pick a file, several files or a
//! folder: the places (the player's folders, the drives) on the left, the
//! current folder on the right, one steady size.
//!
//! The logic is `hydra_core::file_explorer` and the icons
//! `hydra_bp_data::helpers::file_entry_icon`. Reads only. Every read runs on
//! a worker, each place on one of its own: a network drive that doesn't
//! answer holds up nothing but itself. Late answers are dropped.
//!
//! B goes up a folder, as far as the place it was reached through, then to
//! the places, then closes; holding B closes. LB and RB jump between first
//! letters. A folder that can't be opened keeps the old one on screen and
//! says why, and so does a pick the opener refuses.
//!
//! `HYDRA_BP_DEV_OPEN=files-<name>` (test mode only) opens it on sample
//! folders, see [`dev_samples`].

use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::file_explorer::{self as fe, DirectoryEntry, FileFilter, Place, PlaceKind};

use crate::app::{tr, tr_count, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::tv_dialog::{
    Hint, OUTLINE, Pad, Rows, Sizes, Tone, TvButton, bumper_glyph, hints, notice, spinner,
};
use crate::big_picture::components::{css, exact, icon, outline};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
    input::{Listen, PadButton},
};
use crate::big_picture::theme;

/// Finds the opener's explorer from the root.
pub type Access = fn(&mut BigPicture) -> &mut FileExplorerModal;
/// Called with the picked path.
pub type OnSelect = Rc<dyn Fn(String, &mut App)>;
/// Called with the ticked paths.
pub type OnSelectMany = Rc<dyn Fn(Vec<String>, &mut App)>;
type After = Box<dyn FnOnce(&mut App)>;

/// The dialog's height, of the window's: the same whatever it shows.
const HEIGHT: f32 = 0.86;
/// The width of the places, on a TV and on a handheld.
const PLACES_WIDTH_TV: f32 = 296.;
const PLACES_WIDTH_HANDHELD: f32 = 236.;
/// The dialog's corners.
const DIALOG_RADIUS: f32 = 18.;
/// The corners of a row.
const ROW_RADIUS: f32 = 6.;
/// The corners of a tick box.
const TICK_BOX_RADIUS: f32 = 6.;
/// The dialog's shadow.
const SHADOW_DROP: f32 = 24.;
const SHADOW_BLUR: f32 = 80.;
const SHADOW_OPACITY: f32 = 0.55;
/// Spaces, of the dialog's gap: between its parts from top to bottom,
/// between its two columns, between two rows, between an icon and its text
/// (and beside the path), and between things that belong together.
const PARTS_GAP: f32 = 0.75;
const COLUMNS_GAP: f32 = 1.5;
const ROWS_GAP: f32 = 1. / 3.;
const ICON_GAP: f32 = 2. / 3.;
const CLOSE_GAP: f32 = 0.5;
/// Between the glyphs of LB and RB and their hint.
const LETTERS_GAP: f32 = 10.;
/// Line heights, of the text size: a single line, the subtitle, and the
/// two lines a long place's name may take.
const LINE_HEIGHT: f32 = 1.35;
const SUBTITLE_LINE_HEIGHT: f32 = 1.45;
const PLACE_LINE_HEIGHT: f32 = 1.2;
const PLACE_LINES: usize = 2;
/// The mouse's back and close buttons, brighter under the pointer.
const HEADER_BUTTON_OPACITY: f32 = 0.5;
const HEADER_BUTTON_FADE_MS: u64 = 200;
/// The icon of an empty folder and the tick in its box, of the icon size.
const EMPTY_ICON: f32 = 1.3;
const TICK_SIZE: f32 = 0.6;
/// The background of the place on screen: white this strong.
const CURRENT_PLACE_OPACITY: f32 = 0.1;
/// The smaller text of a focused row, on its white (a grey level).
const FOCUSED_DETAIL: u8 = 61;
/// The room for a file's size, of the small text: "1023.9 MB" fits, so the
/// dates line up.
const FILE_SIZE_WIDTH: f32 = 5.;
/// The focus outline's width and its distance from the row.
const FOCUS_WIDTH: f32 = 3.;
const FOCUS_DISTANCE: f32 = 4.;
/// The fade at a list's edge, of a row's height.
const FADE_HEIGHT: f32 = 0.5;
/// Rows drawn beyond the visible ones, so a fast scroll shows no gap.
const OVERSCAN: usize = 4;
/// Longer lists show the position in them and the hint for LB and RB.
const LONG_LIST: usize = 10;
/// How see-through the old list is while the next folder loads.
const LOADING_OPACITY: f32 = 0.45;
/// A folder that opens faster than this shows no sign of loading.
const LOADING_SHOWN_AFTER: Duration = Duration::from_millis(150);
/// How long the first folder may take before the places show without it.
const START_GRACE: Duration = Duration::from_millis(600);
/// How often an open explorer looks whether a drive came or went.
const PLACES_RECHECK: Duration = Duration::from_secs(3);
/// How long a folder named "slow" takes to open in a test.
const DEV_SLOW: Duration = Duration::from_millis(2500);

const ALL_ID: &str = "file-explorer-show-all";
const SELECT_DIR_ID: &str = "file-explorer-select-dir";
const UP_ID: &str = "file-explorer-up";
const DONE_ID: &str = "file-explorer-done";

fn place_focus_id(path: &str) -> String {
    format!("file-explorer-place-{path}")
}

fn entry_focus_id(path: &str) -> String {
    format!("file-explorer-entry-{path}")
}

/// Picking several files: a press ticks one, a button takes them all.
pub struct Many {
    /// The button's text for a number of files.
    pub label: fn(usize) -> SharedString,
    pub on_select: OnSelectMany,
}

/// What the explorer opens with.
pub struct FileExplorerOptions {
    pub title: SharedString,
    /// What is picked and why, under the title.
    pub subtitle: Option<SharedString>,
    /// The folder to start in, or the file to start on. A folder that is
    /// gone starts at the nearest one above it.
    pub initial_path: Option<String>,
    /// Without an initial path: start on the places, not in the folder of
    /// the downloads.
    pub start_on_places: bool,
    /// The opener's own folder, listed over the places: its name and path.
    pub own_place: Option<(SharedString, String)>,
    pub filters: Vec<FileFilter>,
    /// Hides the files again after "Show all files" (`*` in the filters).
    pub show_filtered: &'static str,
    /// What a folder without a wanted file says.
    pub no_files: &'static str,
    pub select_directory: bool,
    pub select_file_and_directory: bool,
    pub on_select: OnSelect,
    /// Set for a pick of several files; `on_select` is not used then.
    pub many: Option<Many>,
}

impl Default for FileExplorerOptions {
    fn default() -> Self {
        FileExplorerOptions {
            title: SharedString::default(),
            subtitle: None,
            initial_path: None,
            start_on_places: false,
            own_place: None,
            filters: Vec::new(),
            show_filtered: "Show matching files only",
            no_files: "No matching files in this folder",
            select_directory: false,
            select_file_and_directory: false,
            on_select: Rc::new(|_, _| {}),
            many: None,
        }
    }
}

impl FileExplorerOptions {
    fn folders_only(&self) -> bool {
        self.select_directory && !self.select_file_and_directory
    }
}

/// Picking a folder to download into.
#[derive(Clone, Copy, Debug)]
struct Space {
    /// The free space to look for, when the size is known.
    needed: Option<u64>,
    /// Open on the drives, on the first one with enough room.
    drives: bool,
}

/// What the explorer waits for before it shows a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// The start folder is being read.
    Folder,
    /// The first place, once it answers.
    Places,
    /// The first drive with enough room, once all of them answered.
    Drives,
    Done,
}

struct Listed {
    place: Place,
    /// None until its first answer.
    there: Option<bool>,
    probing: bool,
}

/// Where the focus goes once the list has it.
#[derive(Clone, Debug, PartialEq)]
enum Focus {
    /// The list's first row.
    First,
    /// The row of a file or a folder.
    Entry(String),
    Place(String),
    Id(String),
}

/// One row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// "Show all files", or back to the wanted ones.
    All,
    /// "Select this directory".
    Here,
    /// "Back", where there is nothing else to focus.
    Up,
    /// An index of `entries`.
    Entry(usize),
}

pub struct FileExplorerModal {
    access: Access,
    layer_id: String,
    motion: ModalMotion,
    options: Option<FileExplorerOptions>,
    start: Start,
    /// The start folder is late: the places show and take the focus.
    late: bool,
    /// The folder on screen; empty while there is none.
    current_path: String,
    entries: Vec<DirectoryEntry>,
    rows: Vec<Row>,
    /// The files the filter hides here.
    hidden: usize,
    show_all: bool,
    places: Vec<Listed>,
    /// The place the player opened: B goes up as far as it.
    entered: Option<String>,
    space: Option<Space>,
    /// The free space where the current folder is, for [`Space`].
    free: Option<u64>,
    /// The folder being read, and since when.
    loading: Option<(String, Instant)>,
    /// The opener checks the pick since then.
    checking: Option<Instant>,
    /// What the opener got last (of several files the first): a late answer
    /// about another pick changes nothing.
    picked: Option<String>,
    /// `picked` has no answer yet. Moving on ends `checking`, but the opener may
    /// still save that pick, so another one waits for the answer.
    unanswered: bool,
    /// Why a folder didn't open, a pick was refused or a drive left.
    message: Option<SharedString>,
    /// The drive `message` is about: it goes when the drive is back.
    gone: Option<String>,
    ticked: Vec<String>,
    /// The row that had the focus last: right from the places goes there.
    last_row: Option<String>,
    /// The focus still to give.
    focus: Option<Focus>,
    /// Runs once the closed explorer is gone.
    after: Option<After>,
    /// Bumped on every opening and closing, and on every read of a folder:
    /// late answers are dropped.
    session: u64,
    request: u64,
    scroll: ScrollHandle,
    places_scroll: ScrollHandle,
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

/// Hands the pick to the opener, after the root's update (the opener updates
/// the root again). It closes the explorer or refuses the pick.
fn choose(access: Access, paths: Vec<String>) -> Handler {
    Handler::new(move |_, cx| {
        let Some(root) = crate::big_picture::root() else {
            return;
        };
        let callbacks = root.update(cx, |root, cx| {
            let m = access(root);
            if m.busy() || m.unanswered {
                return None;
            }
            m.unanswered = true;
            m.checking = Some(Instant::now());
            m.picked = paths.first().cloned();
            m.message = None;
            cx.notify();
            let options = m.options.as_ref()?;
            Some((
                options.on_select.clone(),
                options.many.as_ref().map(|many| many.on_select.clone()),
            ))
        });
        match (callbacks, paths.first()) {
            (Some((_, Some(on_select))), _) => on_select(paths.clone(), cx),
            (Some((on_select, None)), Some(path)) => on_select(path.clone(), cx),
            _ => {}
        }
    })
}

/// The free space where `path` is.
fn free_space(path: &str) -> Option<u64> {
    hydra_downloads::manager::disk_usage(Path::new(path)).map(|usage| usage.free)
}

/// A folder as it was read, and its disk's free space when that is shown.
type Read = (Result<Vec<DirectoryEntry>, std::io::ErrorKind>, Option<u64>);

fn read_folder(path: &str, space: bool) -> Read {
    if dev_root().is_some() && Path::new(path).ends_with("slow") {
        std::thread::sleep(DEV_SLOW);
    }
    let entries = fe::read_directory(path).map_err(|error| error.kind());
    // another drive can be mounted at any folder
    (entries, space.then(|| free_space(path)).flatten())
}

/// The places of this device (on a worker).
fn list_places(own: Option<(String, String)>) -> Vec<Place> {
    if let Some(root) = dev_root() {
        return dev_places(&root, own);
    }
    let home = dirs::home_dir().map(|home| home.to_string_lossy().into_owned());
    let downloads = crate::game::default_downloads_path();
    fe::places(own, home, Some(downloads), fe::drives())
}

impl FileExplorerModal {
    pub fn new(access: Access, layer_id: impl Into<String>) -> Self {
        FileExplorerModal {
            access,
            layer_id: layer_id.into(),
            motion: ModalMotion::new(),
            options: None,
            start: Start::Done,
            late: false,
            current_path: String::new(),
            entries: Vec::new(),
            rows: Vec::new(),
            hidden: 0,
            show_all: false,
            places: Vec::new(),
            entered: None,
            space: None,
            free: None,
            loading: None,
            checking: None,
            picked: None,
            unanswered: false,
            message: None,
            gone: None,
            ticked: Vec::new(),
            last_row: None,
            focus: None,
            after: None,
            session: 0,
            request: 0,
            scroll: ScrollHandle::new(),
            places_scroll: ScrollHandle::new(),
        }
    }

    pub fn open(&mut self, options: FileExplorerOptions) {
        self.open_with(options, None);
    }

    /// [`FileExplorerModal::open`] for a folder that will hold games: it
    /// shows the free space there. `drives` opens it on the first drive with
    /// `needed` bytes free.
    pub fn open_for_download(
        &mut self,
        options: FileExplorerOptions,
        needed: Option<u64>,
        drives: bool,
    ) {
        self.open_with(options, Some(Space { needed, drives }));
    }

    fn open_with(&mut self, options: FileExplorerOptions, space: Option<Space>) {
        let (access, layer_id) = (self.access, std::mem::take(&mut self.layer_id));
        let motion = std::mem::take(&mut self.motion);
        let (session, request) = (self.session + 1, self.request + 1);
        let initial = options.initial_path.clone();
        *self = FileExplorerModal {
            motion,
            space,
            session,
            request,
            start: if space.is_some_and(|space| space.drives) {
                Start::Drives
            } else if initial.is_none() && options.start_on_places {
                Start::Places
            } else {
                Start::Folder
            },
            options: Some(options),
            ..FileExplorerModal::new(access, layer_id)
        };
        self.motion.set_visible(true, Instant::now());
        self.refresh_places(Duration::ZERO);
        crate::ui_thread::spawn(
            "bp-file-explorer-grace",
            || std::thread::sleep(START_GRACE),
            move |_, cx| {
                update(access, cx, |m| {
                    if m.session == session {
                        m.late = true;
                        m.settle_start();
                    }
                })
            },
        );
        if self.start != Start::Folder {
            return;
        }
        self.loading = Some((initial.clone().unwrap_or_default(), Instant::now()));
        let preferences = crate::app::preferences();
        crate::ui_thread::spawn(
            "bp-file-explorer-start",
            move || {
                let downloads = preferences
                    .get("downloadsPath")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string);
                let fallback = crate::game::default_downloads_path();
                let folder =
                    fe::resolve_start_path(initial.as_deref(), downloads.as_deref(), &fallback);
                let read = read_folder(&folder, space.is_some());
                (folder, initial, read)
            },
            move |(folder, initial, read), cx| {
                update(access, cx, |m| {
                    if m.request != request {
                        return;
                    }
                    // the places show by now: the focus only leaves the
                    // first one, where it waits
                    let moved = m.late
                        && nav::current_focus_id()
                            .is_some_and(|id| m.first_place().is_some_and(|first| id != first));
                    m.start = Start::Done;
                    m.loaded(folder, read, Focus::First);
                    if m.current_path.is_empty() {
                        return;
                    }
                    m.focus_start(initial.as_deref());
                    if moved {
                        m.focus = None;
                    }
                })
            },
        );
    }

    /// The first focus in the start folder: the file it opened with, else
    /// the first file, else the first row.
    fn focus_start(&mut self, initial: Option<&str>) {
        if self.options.as_ref().is_some_and(|o| o.select_directory) {
            return;
        }
        let file = initial.and_then(|path| {
            self.entries
                .iter()
                .find(|entry| entry.is_file && fe::same_path(&entry.path, path))
                .map(|entry| entry.path.clone())
        });
        if let Some(file) = &file
            && !self.shows(file)
        {
            // the file in use isn't one of the wanted kinds
            self.show_all = true;
            self.build_rows();
        }
        let first = || {
            self.rows.iter().find_map(|row| match row {
                Row::Entry(at) if self.entries[*at].is_file => Some(self.entries[*at].path.clone()),
                _ => None,
            })
        };
        if let Some(path) = file.or_else(first) {
            self.focus = Some(Focus::Entry(path));
        }
    }

    fn shows(&self, path: &str) -> bool {
        self.rows
            .iter()
            .any(|row| matches!(row, Row::Entry(at) if self.entries[*at].path == path))
    }

    /// The opener can't use `path`: the list stays open and says why, unless
    /// the player went on since.
    pub fn refuse(&mut self, path: &str, why: SharedString) {
        if self.picked.as_deref() != Some(path) {
            return;
        }
        self.unanswered = false;
        if self.checking.is_some() {
            self.checking = None;
            self.message = Some(why);
            self.gone = None;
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
        self.session += 1;
        self.request += 1;
    }

    /// A folder is read or a pick is checked: presses wait.
    fn busy(&self) -> bool {
        self.loading.is_some() || self.checking.is_some()
    }

    // ---- the places

    /// Lists the places after `delay`, asks each one whether it is there,
    /// and does it again later while the explorer is open.
    fn refresh_places(&self, delay: Duration) {
        let (access, session) = (self.access, self.session);
        let own = self
            .options
            .as_ref()
            .and_then(|o| o.own_place.clone())
            .map(|(name, path)| (name.to_string(), path));
        crate::ui_thread::spawn(
            "bp-file-explorer-places",
            move || {
                std::thread::sleep(delay);
                list_places(own)
            },
            move |places, cx| {
                update(access, cx, |m| {
                    if m.session == session {
                        m.places_listed(places);
                        m.refresh_places(PLACES_RECHECK);
                    }
                })
            },
        );
    }

    fn places_listed(&mut self, places: Vec<Place>) {
        let mut old = std::mem::take(&mut self.places);
        self.places = places
            .into_iter()
            .map(|place| {
                let known = old
                    .iter()
                    .position(|listed| listed.place.path == place.path);
                match known {
                    Some(at) => old.swap_remove(at),
                    None => Listed {
                        place,
                        there: None,
                        probing: false,
                    },
                }
            })
            .collect();
        for listed in old {
            if listed.there == Some(true) {
                self.place_lost(&listed.place);
            }
        }
        self.probe_places();
    }

    /// Asks every place that doesn't owe an answer yet.
    fn probe_places(&mut self) {
        let (access, session) = (self.access, self.session);
        for listed in self.places.iter_mut().filter(|listed| !listed.probing) {
            listed.probing = true;
            let path = listed.place.path.clone();
            let drive = listed.place.kind == PlaceKind::Drive;
            crate::ui_thread::spawn(
                "bp-file-explorer-place",
                move || {
                    let there = fe::path_info(&path).is_directory;
                    let free = (there && drive).then(|| free_space(&path)).flatten();
                    (path, there, free)
                },
                move |(path, there, free), cx| {
                    update(access, cx, |m| {
                        if m.session == session {
                            m.place_answered(&path, there, free);
                        }
                    })
                },
            );
        }
    }

    fn place_answered(&mut self, path: &str, there: bool, free: Option<u64>) {
        let Some(listed) = self.places.iter_mut().find(|l| l.place.path == path) else {
            return;
        };
        listed.probing = false;
        listed.place.free = free;
        let before = listed.there.replace(there);
        if before == Some(true) && !there {
            let place = listed.place.clone();
            self.place_lost(&place);
        } else if there && self.gone.as_deref() == Some(path) {
            self.gone = None;
            self.message = None;
        }
        self.settle_start();
    }

    /// A drive was taken out: what was shown of it goes. The focus only
    /// moves when it was there.
    fn place_lost(&mut self, place: &Place) {
        let inside = |path: &str| !path.is_empty() && fe::is_inside(path, &place.path);
        let ticked = self.ticked.len();
        self.ticked.retain(|path| !inside(path));
        let unticked = self.ticked.len() < ticked;
        let here = inside(&self.current_path);
        if self.loading.as_ref().is_some_and(|(path, _)| inside(path)) {
            self.cancel_loading();
        }
        if here {
            self.current_path.clear();
            self.entries.clear();
            self.rows.clear();
            self.hidden = 0;
            self.free = None;
            self.checking = None;
            self.last_row = None;
            self.request += 1;
        }
        if self
            .entered
            .as_deref()
            .is_some_and(|entered| fe::same_path(entered, &place.path))
        {
            self.entered = None;
        }
        if place.kind != PlaceKind::Drive && !here && !unticked {
            return;
        }
        let key = if self.current_path.is_empty() {
            "big_picture.file_explorer_disconnected_here"
        } else {
            "big_picture.file_explorer_disconnected"
        };
        let name = place_name(place);
        let mut message = tr_with(key, &[("place", name.as_ref().into())]).to_string();
        if unticked {
            message.push(' ');
            message.push_str(&exact("Its files are no longer ticked."));
        }
        self.message = Some(message.into());
        self.gone = Some(place.path.clone());
    }

    fn visible_places(&self) -> impl Iterator<Item = &Place> {
        // while the start folder is read, the places alone would flash
        let shown = self.start == Start::Done || self.late;
        self.places
            .iter()
            .filter(move |listed| shown && listed.there == Some(true))
            .map(|listed| &listed.place)
    }

    /// The place the folder was reached through.
    fn current_place(&self) -> Option<&Place> {
        if self.current_path.is_empty() {
            return None;
        }
        let entered = self.entered.as_deref().and_then(|entered| {
            self.visible_places().find(|p| {
                fe::same_path(&p.path, entered) && fe::is_inside(&self.current_path, entered)
            })
        });
        entered.or_else(|| {
            let places: Vec<Place> = self.visible_places().cloned().collect();
            let path = fe::place_of(&places, &self.current_path)?.path.clone();
            self.visible_places().find(|place| place.path == path)
        })
    }

    /// Opens the place the explorer starts on, once it is known.
    fn settle_start(&mut self) {
        let wanted = match self.start {
            Start::Done | Start::Folder => return,
            Start::Places => first_answered(&self.places, self.late),
            Start::Drives => {
                let answered = |l: &Listed| l.there.is_some();
                let settled = !self.places.is_empty() && self.places.iter().all(answered);
                (settled || self.late)
                    .then(|| {
                        let needed = self.space.and_then(|space| space.needed);
                        roomiest(&self.places, needed)
                    })
                    .flatten()
            }
        };
        let Some(path) = wanted.map(|place| place.path.clone()) else {
            return;
        };
        self.start = Start::Done;
        self.enter(path.clone(), Focus::Place(path));
    }

    // ---- folders

    /// Opens a place.
    fn enter(&mut self, path: String, focus: Focus) {
        self.load(path.clone(), focus, Some(path));
    }

    /// Reads a folder. The old list stays until the new one is there.
    /// `entered` is the place it opens.
    fn load(&mut self, path: String, focus: Focus, entered: Option<String>) {
        self.request += 1;
        self.checking = None;
        self.loading = Some((path.clone(), Instant::now()));
        let (access, request) = (self.access, self.request);
        let space = self.space.is_some();
        crate::ui_thread::spawn(
            "bp-file-explorer-read",
            move || {
                let read = read_folder(&path, space);
                (path, read)
            },
            move |(path, read), cx| {
                update(access, cx, |m| {
                    if m.request != request {
                        return;
                    }
                    if read.0.is_ok() && entered.is_some() {
                        m.entered = entered;
                    }
                    m.loaded(path, read, focus);
                })
            },
        );
    }

    fn loaded(&mut self, path: String, (entries, free): Read, focus: Focus) {
        self.loading = None;
        self.gone = None;
        match entries {
            Ok(entries) => {
                self.message = None;
                self.current_path = path;
                self.entries = entries;
                self.free = free;
                self.last_row = None;
                self.focus = Some(focus);
                self.scroll.set_offset(gpui::point(px(0.), px(0.)));
                self.build_rows();
            }
            Err(kind) => {
                self.message = Some(exact(&tr(match kind {
                    std::io::ErrorKind::PermissionDenied => {
                        "big_picture.file_explorer_error_eacces"
                    }
                    std::io::ErrorKind::NotFound => "big_picture.file_explorer_error_enoent",
                    std::io::ErrorKind::NotADirectory => "big_picture.file_explorer_error_enotdir",
                    _ => "big_picture.file_explorer_error_default",
                })));
                // the drive may be gone
                self.probe_places();
            }
        }
    }

    /// B while a folder opens: the old one stays.
    fn cancel_loading(&mut self) {
        self.loading = None;
        self.request += 1;
        self.start = Start::Done;
    }

    fn build_rows(&mut self) {
        self.rows.clear();
        self.hidden = 0;
        let Some(options) = &self.options else {
            return;
        };
        let filters = fe::normalize_filters(&options.filters);
        let mut entries = Vec::new();
        for (at, entry) in self.entries.iter().enumerate() {
            let wanted = fe::matches_filters(entry, filters.as_ref(), options.folders_only());
            if !wanted && entry.is_file {
                self.hidden += 1;
            }
            if wanted || (self.show_all && entry.is_file) {
                entries.push(Row::Entry(at));
            }
        }
        let offers_all = filters.is_some_and(|filters| filters.offers_all);
        if offers_all && self.hidden > 0 && !options.folders_only() {
            self.rows.push(Row::All);
        }
        if options.select_directory {
            self.rows.push(Row::Here);
        }
        self.rows.append(&mut entries);
        if self.rows.is_empty() {
            self.rows.push(Row::Up);
        }
    }

    /// B: cancels what loads, goes up a folder, then to the places, then
    /// closes.
    fn back(&mut self) {
        let on_places = nav::current_focus_id()
            .is_some_and(|id| self.visible_places().any(|p| place_focus_id(&p.path) == id));
        if self.loading.is_some() && (!self.current_path.is_empty() || self.late) {
            self.cancel_loading();
        } else if self.current_path.is_empty() || on_places {
            self.close();
        } else {
            self.go_up();
        }
    }

    /// Up a folder, or to the places from the one it was reached through.
    fn go_up(&mut self) {
        let from = self.current_path.clone();
        let place = self.current_place().map(|place| place.path.clone());
        let at_place = place.as_deref().is_some_and(|p| fe::same_path(p, &from));
        match fe::parent_path(&from).filter(|_| !at_place) {
            Some(parent) => self.load(parent, Focus::Entry(from), None),
            None => match place.or_else(|| self.visible_places().next().map(|p| p.path.clone())) {
                Some(place) => self.focus = Some(Focus::Place(place)),
                None => self.close(),
            },
        }
    }

    /// LB and RB: another first letter.
    fn jump(&mut self, forward: bool) {
        let Some(at) = nav::current_focus_id().and_then(|id| self.row_at(&id)) else {
            return;
        };
        if self.busy() {
            return;
        }
        let entries: Vec<&DirectoryEntry> = self.listed_entries().collect();
        let fixed = self.rows.len() - entries.len();
        let mut starts = Vec::new();
        if fixed > 0 {
            starts.push(0);
        }
        starts.extend(fe::letter_starts(&entries).into_iter().map(|at| at + fixed));
        let to = fe::letter_jump(&starts, self.rows.len(), at, forward);
        if to != at {
            nav::audio::play(nav::audio::Cue::Scroll);
            self.focus = Some(Focus::Id(self.row_id(self.rows[to])));
        }
    }

    fn toggle_all(&mut self) {
        self.show_all = !self.show_all;
        self.build_rows();
    }

    fn toggle_tick(&mut self, path: &str) {
        self.message = None;
        self.gone = None;
        match self.ticked.iter().position(|ticked| ticked == path) {
            Some(at) => {
                self.ticked.remove(at);
            }
            None => self.ticked.push(path.to_string()),
        }
    }

    // ---- rows and focus

    fn listed_entries(&self) -> impl Iterator<Item = &DirectoryEntry> {
        self.rows.iter().filter_map(|row| match row {
            Row::Entry(at) => self.entries.get(*at),
            _ => None,
        })
    }

    fn row_id(&self, row: Row) -> String {
        match row {
            Row::All => ALL_ID.into(),
            Row::Here => SELECT_DIR_ID.into(),
            Row::Up => UP_ID.into(),
            Row::Entry(at) => entry_focus_id(&self.entries[at].path),
        }
    }

    fn row_at(&self, id: &str) -> Option<usize> {
        self.rows.iter().position(|row| match row {
            Row::All => id == ALL_ID,
            Row::Here => id == SELECT_DIR_ID,
            Row::Up => id == UP_ID,
            Row::Entry(at) => id
                .strip_prefix("file-explorer-entry-")
                .is_some_and(|path| path == self.entries[*at].path),
        })
    }

    /// The row "Show all files" doesn't get the first focus.
    fn first_row(&self) -> Option<String> {
        let row = self.rows.iter().find(|row| **row != Row::All);
        row.or(self.rows.first()).map(|row| self.row_id(*row))
    }

    fn first_place(&self) -> Option<String> {
        self.visible_places()
            .next()
            .map(|place| place_focus_id(&place.path))
    }

    fn focus_id(&self, focus: &Focus) -> Option<String> {
        match focus {
            Focus::First => self.first_row(),
            Focus::Entry(path) => self
                .listed_entries()
                .find(|entry| fe::same_path(&entry.path, path))
                .map(|entry| entry_focus_id(&entry.path))
                .or_else(|| self.first_row()),
            Focus::Place(path) => {
                let place = self
                    .visible_places()
                    .find(|place| fe::same_path(&place.path, path));
                match place {
                    Some(place) => Some(place_focus_id(&place.path)),
                    None => self.first_row().or_else(|| self.first_place()),
                }
            }
            Focus::Id(id) => Some(id.clone()),
        }
    }

    /// Keeps the focus on something: the one owed, or a row when what had it
    /// is gone. Returns the id it waits for.
    fn settle_focus(&mut self, window: &mut Window) -> Option<String> {
        let current = nav::current_focus_id();
        let current_row = current.as_deref().and_then(|id| self.row_at(id));
        if current_row.is_some() {
            self.last_row = current.clone();
        }
        let known = |id: &str| {
            current_row.is_some()
                || (id == DONE_ID && !self.ticked.is_empty())
                || self.visible_places().any(|p| place_focus_id(&p.path) == id)
        };
        let wanted = match &self.focus {
            Some(focus) => self.focus_id(focus),
            None if current.as_deref().is_some_and(known) => return None,
            None => {
                let last = self.last_row.clone().filter(|id| self.row_at(id).is_some());
                last.or_else(|| self.first_row())
                    .or_else(|| self.first_place())
            }
        }?;
        if current.as_deref() == Some(&wanted) {
            self.focus = None;
            return None;
        }
        self.reveal(&wanted, window);
        nav::request_focus_when_available(&wanted, window);
        window.request_animation_frame();
        Some(wanted)
    }

    /// Scrolls straight to a row out of sight: following the focus there
    /// would run through everything between.
    fn reveal(&self, id: &str, window: &Window) {
        let Some(at) = self.row_at(id) else {
            return;
        };
        let sizes = Sizes::of(window);
        let (step, height) = (row_step(&sizes), self.list_height(window));
        let top = OUTLINE + at as f32 * step;
        let shown = -f32::from(self.scroll.offset().y);
        if top >= shown && top + step <= shown + height {
            return;
        }
        let last = (OUTLINE * 2. + self.rows.len() as f32 * step - height).max(0.);
        let middle = (top - (height - step) / 2.).clamp(0., last);
        self.scroll.set_offset(gpui::point(px(0.), px(-middle)));
    }

    /// The list's visible height; the window's until it was drawn once.
    fn list_height(&self, window: &Window) -> f32 {
        match f32::from(self.scroll.bounds().size.height) {
            0. => f32::from(window.viewport_size().height),
            height => height,
        }
    }

    // ---- drawing

    /// The modal while it is mounted, in the window's modal layer.
    pub fn render(&mut self, window: &mut Window) {
        let now = Instant::now();
        if !self.motion.mounted(now) {
            if let Some(after) = self.after.take() {
                window.on_next_frame(|_, cx| after(cx));
            }
            return;
        }
        let shows_loading = |since: Instant| now - since >= LOADING_SHOWN_AFTER;
        let loading_shown = self
            .loading
            .as_ref()
            .map(|(_, since)| *since)
            .or(self.checking)
            .is_some_and(shows_loading);
        if self.motion.running(now) || self.busy() {
            window.request_animation_frame();
        }
        let access = self.access;
        let layer_id = self.layer_id.clone();
        let visible = self.motion.visible();
        let exiting = self.motion.exiting(now);
        let sizes = Sizes::of(window);
        // over another layer (the on-screen keyboard) the focus isn't ours
        let ours = visible
            && (self.motion.running(now)
                || nav::active_layer_id().as_deref() == Some(layer_id.as_str()));
        let wanted = if ours {
            self.settle_focus(window)
        } else {
            None
        };

        let element = nav::elements::without_region(|| {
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
                for (button, forward) in [
                    (PadButton::LeftBumper, false),
                    (PadButton::RightBumper, true),
                ] {
                    let layer = layer_id.clone();
                    nav::input::listen(
                        format!("file-explorer-letter-{layer_id}-{forward}"),
                        Listen::Button(button),
                        Handler::new(move |_, cx| {
                            if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                                update(access, cx, |m| m.jump(forward));
                            }
                        }),
                    );
                }
            }
            nav::screen_actions(format!("file-explorer-back-{layer_id}"), actions);

            let root = format!("file-explorer-root-{layer_id}");
            let layer = Layer::new(layer_id.clone())
                .generated()
                .root_region(root.clone());
            let content = layer.scope(|| {
                Group::horizontal(root)
                    .scope(|| self.render_content(&sizes, wanted.as_deref(), loading_shown, window))
            });
            self.render_dialog(content, &sizes, window)
        });
        crate::big_picture::components::modal::layer_portal(element);
    }

    /// The backdrop and the dialog's box around `content`.
    fn render_dialog(&self, content: AnyElement, sizes: &Sizes, window: &Window) -> AnyElement {
        let now = Instant::now();
        let viewport = window.viewport_size();
        let opacity = self.motion.opacity(now);
        let access = self.access;
        let layer = self.layer_id.clone();
        let visible = self.motion.visible();
        let aside = div()
            .id(SharedString::from(format!("modal-{layer}")))
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .w(px(sizes.width))
            .h(px((f32::from(viewport.height) * HEIGHT).round()))
            .p(px(sizes.pad))
            .rounded(px(DIALOG_RADIUS))
            .bg(theme::background())
            .border_1()
            .border_color(theme::secondary())
            .text_color(theme::text())
            .shadow(vec![crate::big_picture::components::css_shadow(
                0.,
                SHADOW_DROP,
                SHADOW_BLUR,
                theme::black(SHADOW_OPACITY),
            )])
            .opacity(opacity)
            .when(opacity < 1., |d| d.opacity_group())
            .transform(
                gpui::ElementTransform::translate(px(0.), px(self.motion.y(now)))
                    .then_scale(self.motion.scale(now)),
            )
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(content);
        let on_backdrop = handler(access, |m| m.close());
        // out of the flow: another dialog may open over this one
        div()
            .absolute()
            .top_0()
            .left_0()
            .w(viewport.width)
            .h(viewport.height)
            .child(
                crate::big_picture::components::backdrop::backdrop(self.motion.backdrop(now), None)
                    .id(SharedString::from(format!("backdrop-{layer}")))
                    .when(visible, |d| {
                        d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                            if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                                (on_backdrop.0)(window, cx);
                            }
                        })
                    })
                    .occlude()
                    // the root under it doesn't see the mouse
                    .on_mouse_move(|event, window, _| {
                        nav::input::pointer_activity(event.position, window)
                    })
                    .child(aside),
            )
            .into_any_element()
    }

    fn render_content(
        &self,
        sizes: &Sizes,
        wanted: Option<&str>,
        loading_shown: bool,
        window: &mut Window,
    ) -> AnyElement {
        let places_width = if Sizes::is_tv(window) {
            PLACES_WIDTH_TV
        } else {
            PLACES_WIDTH_HANDHELD
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(sizes.gap * PARTS_GAP))
            .child(self.render_header(sizes))
            .child(self.render_path(sizes, loading_shown, window))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(sizes.gap * COLUMNS_GAP))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(px(places_width))
                            .min_h_0()
                            .child(self.render_places(sizes, wanted)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .gap(px(sizes.gap * CLOSE_GAP))
                            .children(self.message.clone().map(|message| {
                                div().flex_none().child(notice(Tone::Error, message, sizes))
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_h_0()
                                    .when(loading_shown, |d| {
                                        d.opacity(LOADING_OPACITY).opacity_group()
                                    })
                                    .child(self.render_list(sizes, wanted, window)),
                            ),
                    ),
            )
            .child(self.render_footer(sizes, window))
            .into_any_element()
    }

    /// The title, what is picked and, for a mouse, the ways up and out.
    fn render_header(&self, sizes: &Sizes) -> AnyElement {
        let pointer = nav::pointer_events();
        let press = |id: &'static str, name: &'static str, size: f32, action: Handler| {
            div()
                .id(id)
                .flex_none()
                .opacity(HEADER_BUTTON_OPACITY)
                .transitions(|t| t.opacity(css(HEADER_BUTTON_FADE_MS, crate::theme::ease_in_out)))
                .child(icon(name, size, theme::text()))
                .when(pointer, |d| {
                    d.cursor_pointer()
                        .hover(|s| s.opacity(1.))
                        .on_click(move |_, window, cx| (action.0)(window, cx))
                })
        };
        let access = self.access;
        let (title, subtitle) = self
            .options
            .as_ref()
            .map(|options| (options.title.clone(), options.subtitle.clone()))
            .unwrap_or_default();
        let up = (pointer && !self.current_path.is_empty()).then(|| {
            press(
                "file-explorer-back",
                "arrow-left",
                sizes.title,
                handler(access, |m| {
                    if !m.busy() {
                        m.go_up();
                    }
                }),
            )
        });
        div()
            .flex()
            .flex_none()
            .items_start()
            .gap(px(sizes.gap))
            .children(up)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(sizes.title))
                            .line_height(theme::normal_line_height(sizes.title))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .children(subtitle.map(|subtitle| {
                        div()
                            .text_size(px(sizes.small))
                            .line_height(px(sizes.small * SUBTITLE_LINE_HEIGHT))
                            .text_color(theme::text_secondary())
                            .child(subtitle)
                    })),
            )
            .child(press(
                "file-explorer-close",
                "x",
                sizes.title,
                handler(access, |m| m.close()),
            ))
            .into_any_element()
    }

    /// The folder on screen, or the one that opens.
    fn render_path(&self, sizes: &Sizes, loading_shown: bool, window: &mut Window) -> AnyElement {
        let path = match &self.loading {
            Some((path, _)) if loading_shown && !path.is_empty() => path.clone(),
            _ => self.current_path.clone(),
        };
        let free = self
            .free
            .filter(|_| self.space.is_some() && !self.current_path.is_empty());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sizes.gap * CLOSE_GAP))
            .w_full()
            .h(px(sizes.button))
            .px(px(sizes.gap * ICON_GAP))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(theme::secondary_border())
            .text_size(px(sizes.body))
            .line_height(px(sizes.body * LINE_HEIGHT))
            .whitespace_nowrap()
            .overflow_hidden()
            .child(icon(
                "folder-open-fill-24",
                sizes.icon,
                theme::text_secondary(),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis_start()
                    .map(|d| {
                        if path.is_empty() {
                            d.text_color(theme::text_secondary())
                                .child(exact(&tr("big_picture.file_explorer_path_placeholder")))
                        } else {
                            d.child(SharedString::from(path))
                        }
                    }),
            )
            .children(free.map(|free| {
                div()
                    .flex_none()
                    .text_size(px(sizes.small))
                    .text_color(theme::text_secondary())
                    .child(free_label(free))
            }))
            .children(loading_shown.then(|| spinner(sizes.icon, theme::text(), window)))
            .into_any_element()
    }

    fn render_places(&self, sizes: &Sizes, wanted: Option<&str>) -> AnyElement {
        let region = format!("file-explorer-places-{}", self.layer_id);
        let places: Vec<&Place> = self.visible_places().collect();
        let current = self.current_place().map(|place| place.path.clone());
        let access = self.access;
        let to_list = self
            .last_row
            .clone()
            .filter(|id| self.row_at(id).is_some())
            .or_else(|| self.first_row());
        let gap = sizes.gap * ROWS_GAP;
        let list = Group::vertical(region.clone()).scope(|| {
            nav::elements::in_scroll(&region, || {
                let beside = |at: Option<usize>| {
                    at.and_then(|at| places.get(at))
                        .map(|place| place_focus_id(&place.path))
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(gap))
                    .p(px(OUTLINE))
                    .children(places.iter().enumerate().map(|(at, place)| {
                        let path = place.path.clone();
                        let id = place_focus_id(&place.path);
                        RowView {
                            wanted: wanted == Some(id.as_str()),
                            id,
                            mark: Mark::Icon(match place.kind {
                                PlaceKind::Own => "fe-folder",
                                PlaceKind::Home => "house",
                                PlaceKind::Downloads => "download-simple",
                                PlaceKind::Drive => "hard-drive",
                            }),
                            label: place_name(place),
                            detail: place.free.map(free_label),
                            meta: None,
                            background: if current.as_deref() == Some(place.path.as_str()) {
                                Background::Current
                            } else {
                                Background::None
                            },
                            overrides: self.overrides([
                                beside(at.checked_sub(1)),
                                beside(Some(at + 1)),
                                None,
                                to_list.clone(),
                            ]),
                            action: handler(access, move |m| {
                                if !m.busy() {
                                    m.enter(path.clone(), Focus::First);
                                }
                            }),
                        }
                        .render(sizes)
                    }))
                    .into_any_element()
            })
        });
        pane(&region, &self.places_scroll, sizes, list)
    }

    /// The four ways out of a row: up, down, left, right. None while a
    /// folder loads: the focus stays.
    fn overrides(&self, targets: [Option<String>; 4]) -> FocusOverrides {
        let stays = self.loading.is_some();
        [
            FocusDirection::Up,
            FocusDirection::Down,
            FocusDirection::Left,
            FocusDirection::Right,
        ]
        .into_iter()
        .zip(targets)
        .fold(FocusOverrides::new(), |overrides, (direction, target)| {
            overrides.with(
                direction,
                match target.filter(|_| !stays) {
                    Some(id) => FocusOverrideTarget::item(id),
                    None => FocusOverrideTarget::Block,
                },
            )
        })
    }

    fn render_list(&self, sizes: &Sizes, wanted: Option<&str>, window: &mut Window) -> AnyElement {
        let region = format!("file-explorer-region-{}", self.layer_id);
        let place = self
            .current_place()
            .map(|place| place_focus_id(&place.path))
            .or_else(|| self.first_place());
        let done = (!self.ticked.is_empty()).then(|| DONE_ID.to_string());
        // a folder can hold thousands of files: only the rows in sight, and
        // those the focus is on or goes to, are drawn
        let step = row_step(sizes);
        let count = self.rows.len();
        let height = self.list_height(window);
        let sight = rows_in_sight(-f32::from(self.scroll.offset().y), height, step, count);
        let kept: Vec<usize> = [nav::current_focus_id().as_deref(), wanted]
            .into_iter()
            .flatten()
            .filter_map(|id| self.row_at(id))
            .flat_map(|at| [at.saturating_sub(1), at, at + 1])
            .filter(|at| *at < count && !sight.contains(at))
            .collect();
        let mut drawn: Vec<usize> = sight.chain(kept).collect();
        drawn.sort_unstable();
        drawn.dedup();
        let list = Group::vertical(region.clone()).scope(|| {
            nav::elements::in_scroll(&region, || {
                let id = |at: Option<usize>| {
                    at.and_then(|at| self.rows.get(at))
                        .map(|row| self.row_id(*row))
                };
                let rows = drawn.iter().map(|&at| {
                    let overrides = self.overrides([
                        id(at.checked_sub(1)),
                        id(Some(at + 1)).or(done.clone()),
                        place.clone(),
                        done.clone(),
                    ]);
                    div()
                        .absolute()
                        .top(px(OUTLINE + at as f32 * step))
                        .left(px(OUTLINE))
                        .right(px(OUTLINE))
                        .child(
                            self.row_view(self.rows[at], overrides, wanted)
                                .render(sizes),
                        )
                });
                let height = OUTLINE * 2. + count as f32 * step - sizes.gap * ROWS_GAP;
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .h(px(height.max(0.)))
                            .children(rows),
                    )
                    .children(self.render_empty(sizes))
                    .into_any_element()
            })
        });
        pane(&region, &self.scroll, sizes, list)
    }

    fn row_view(&self, row: Row, overrides: FocusOverrides, wanted: Option<&str>) -> RowView {
        let access = self.access;
        let many = self.options.as_ref().is_some_and(|o| o.many.is_some());
        let plain = |mark: Mark, label: SharedString, action: Handler| RowView {
            id: self.row_id(row),
            wanted: wanted == Some(self.row_id(row).as_str()),
            mark,
            label,
            detail: None,
            meta: None,
            background: Background::Row,
            overrides: overrides.clone(),
            action,
        };
        match row {
            Row::All => plain(
                Mark::Icon("file"),
                if self.show_all {
                    exact(self.options.as_ref().map_or("", |o| o.show_filtered))
                } else {
                    tr_count(
                        "big_picture.file_explorer_show_all",
                        self.hidden as f64,
                        &[],
                    )
                },
                handler(access, |m| {
                    if !m.busy() {
                        m.toggle_all();
                    }
                }),
            ),
            Row::Here => plain(
                Mark::Icon("check-circle-fill-22"),
                exact(&tr("big_picture.file_explorer_select_this_directory")),
                choose(access, vec![self.current_path.clone()]),
            ),
            Row::Up => plain(
                Mark::Icon("arrow-left"),
                exact("Back"),
                handler(access, |m| {
                    if !m.busy() {
                        m.go_up();
                    }
                }),
            ),
            Row::Entry(at) => {
                let entry = &self.entries[at];
                let path = entry.path.clone();
                let ticks = many && !entry.is_directory;
                let mark = if ticks {
                    Mark::Box(self.ticked.contains(&entry.path))
                } else {
                    let glyph =
                        hydra_bp_data::helpers::file_entry_icon::directory_entry_icon(entry);
                    Mark::Named(format!("fe-{}", glyph.phosphor_name()))
                };
                let action = if entry.is_directory {
                    handler(access, move |m| {
                        if !m.busy() {
                            m.load(path.clone(), Focus::First, None);
                        }
                    })
                } else if ticks {
                    handler(access, move |m| {
                        if !m.busy() {
                            m.toggle_tick(&path);
                        }
                    })
                } else {
                    choose(access, vec![path])
                };
                RowView {
                    meta: entry.is_file.then(|| {
                        (
                            changed_label(entry),
                            crate::data::format_bytes(entry.size as f64).into(),
                        )
                    }),
                    ..plain(mark, SharedString::from(entry.name.clone()), action)
                }
            }
        }
    }

    /// What a folder without a row of its own says.
    fn render_empty(&self, sizes: &Sizes) -> Option<AnyElement> {
        let options = self.options.as_ref()?;
        if self.current_path.is_empty() || self.listed_entries().next().is_some() {
            return None;
        }
        let title = if options.folders_only() {
            exact(&tr("big_picture.file_explorer_empty_directory"))
        } else if self.entries.is_empty() {
            exact(&tr("big_picture.file_explorer_empty_folder"))
        } else {
            exact(options.no_files)
        };
        // a short list of kinds is worth naming; "all files" has its own row
        const NAMED_KINDS: usize = 6;
        let kinds = fe::normalize_filters(&options.filters)
            .filter(|f| !f.allow_all && !f.offers_all && f.extensions.len() <= NAMED_KINDS)
            .map(|filters| {
                let list: Vec<String> =
                    filters.extensions.iter().map(|e| format!(".{e}")).collect();
                tr_with(
                    "big_picture.file_explorer_only_files",
                    &[("extensions", list.join(", ").into())],
                )
            });
        Some(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(sizes.gap * CLOSE_GAP))
                .p(px(sizes.gap))
                .text_size(px(sizes.body))
                .child(icon(
                    "folder-open-fill-32",
                    (sizes.icon * EMPTY_ICON).round(),
                    theme::text_secondary(),
                ))
                .child(title)
                .children(kinds.map(|kinds| {
                    div()
                        .text_size(px(sizes.small))
                        .text_color(theme::text_secondary())
                        .child(kinds)
                }))
                .into_any_element(),
        )
    }

    fn render_footer(&self, sizes: &Sizes, window: &mut Window) -> AnyElement {
        let focus = nav::current_focus_id();
        let row = focus.as_deref().and_then(|id| self.row_at(id));
        let on_place = focus
            .as_deref()
            .is_some_and(|id| self.visible_places().any(|p| place_focus_id(&p.path) == id));
        let entry = row.and_then(|at| match self.rows[at] {
            Row::Entry(entry) => Some(&self.entries[entry]),
            _ => None,
        });
        let many = self.options.as_ref().and_then(|o| o.many.as_ref());
        let press = match entry {
            _ if on_place => "Open",
            Some(entry) if entry.is_directory => "Open",
            Some(entry) if many.is_some() => {
                if self.ticked.contains(&entry.path) {
                    "Untick"
                } else {
                    "Tick"
                }
            }
            _ => "Select",
        };
        let list = if self.loading.is_some() {
            vec![Hint::new(Pad::Back, "Cancel")]
        } else if on_place || self.current_path.is_empty() {
            vec![
                Hint::new(Pad::Confirm, press),
                Hint::new(Pad::Back, "Close"),
            ]
        } else {
            vec![
                Hint::new(Pad::Confirm, press),
                Hint::new(Pad::Back, "Back"),
                Hint::new(Pad::Back, "Close").hold(),
            ]
        };
        let count = self.listed_entries().count();
        let long = count > LONG_LIST && self.loading.is_none() && !on_place;
        let letters = long.then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(LETTERS_GAP))
                .child(bumper_glyph(false, sizes))
                .child(bumper_glyph(true, sizes))
                .child(exact("Letter"))
        });
        let fixed = self.rows.len() - count;
        let position = entry.and(row).filter(|_| long && many.is_none()).map(|at| {
            tr_with(
                "big_picture.file_explorer_position",
                &[
                    ("position", (at + 1 - fixed).to_string().into()),
                    ("total", count.to_string().into()),
                ],
            )
        });
        let elsewhere = self
            .ticked
            .iter()
            .filter(|path| {
                !fe::parent_path(path).is_some_and(|f| fe::same_path(&f, &self.current_path))
            })
            .count();
        let elsewhere = (elsewhere > 0).then(|| {
            tr_with(
                "big_picture.file_explorer_elsewhere",
                &[("count", elsewhere.to_string().into())],
            )
        });
        let last = self
            .last_row
            .clone()
            .or_else(|| self.first_row())
            .or_else(|| self.first_place());
        let done = many.filter(|_| !self.ticked.is_empty()).map(|many| {
            Group::horizontal(format!("file-explorer-footer-{}", self.layer_id)).scope(|| {
                TvButton::new(DONE_ID, (many.label)(self.ticked.len()))
                    .overrides(self.overrides([last.clone(), None, last, None]))
                    .on_click(choose(self.access, self.ticked.clone()))
                    .render(sizes, &Rows::new::<String>([]), window)
            })
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sizes.gap))
            .min_h(px(sizes.button))
            .text_size(px(sizes.small))
            .text_color(theme::text_secondary())
            .child(hints(list, sizes))
            .children(letters)
            .child(div().flex_1())
            .children(elsewhere.or(position))
            .children(done)
            .into_any_element()
    }
}

/// The first place that is there, once those before it answered. `late`
/// takes the first known one.
fn first_answered(places: &[Listed], late: bool) -> Option<&Place> {
    for listed in places {
        match listed.there {
            Some(true) => return Some(&listed.place),
            None if !late => return None,
            _ => {}
        }
    }
    None
}

/// The first drive with `needed` bytes free, else the first drive.
fn roomiest(places: &[Listed], needed: Option<u64>) -> Option<&Place> {
    let drives = || {
        places
            .iter()
            .filter(|l| l.there == Some(true) && l.place.kind == PlaceKind::Drive)
            .map(|l| &l.place)
    };
    needed
        .and_then(|needed| drives().find(|drive| drive.free.is_some_and(|free| free >= needed)))
        .or_else(|| drives().next())
}

/// From one row's top to the next one's.
fn row_step(sizes: &Sizes) -> f32 {
    sizes.button + sizes.gap * ROWS_GAP
}

/// The rows a list scrolled by `top` shows in `height`, and a few more.
fn rows_in_sight(top: f32, height: f32, step: f32, count: usize) -> Range<usize> {
    let first = ((top - OUTLINE) / step).floor().max(0.) as usize;
    let last = ((top + height - OUTLINE) / step).ceil().max(0.) as usize;
    first.saturating_sub(OVERSCAN).min(count)..(last + OVERSCAN).min(count)
}

/// A place as the list names it.
fn place_name(place: &Place) -> SharedString {
    match place.kind {
        PlaceKind::Home => exact("Home"),
        PlaceKind::Downloads => tr("sidebar.downloads"),
        PlaceKind::Own | PlaceKind::Drive => place.name.clone().into(),
    }
}

fn free_label(free: u64) -> SharedString {
    tr_with(
        "big_picture.space_free",
        &[("free", crate::data::format_bytes(free as f64).into())],
    )
}

/// The day a file last changed.
fn changed_label(entry: &DirectoryEntry) -> SharedString {
    let time = entry
        .modified
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
    time.map_or_else(SharedString::default, |time| {
        let language = crate::app::i18n().language().to_string();
        hydra_bp_data::format::format_date(&language, time.as_millis() as i64).into()
    })
}

/// A list that scrolls with the focus and fades where there is more of it.
fn pane(id: &str, handle: &ScrollHandle, sizes: &Sizes, content: AnyElement) -> AnyElement {
    /// Less than this hidden doesn't fade.
    const HIDDEN: f32 = 2.;
    let top = -f32::from(handle.offset().y);
    let left = f32::from(handle.max_offset().y) - top;
    let fade = |down: bool| {
        let (from, to) = (
            theme::background(),
            theme::with_alpha(theme::background(), 0.),
        );
        div()
            .absolute()
            .left_0()
            .right_0()
            .h(px(sizes.button * FADE_HEIGHT))
            .map(|d| if down { d.bottom_0() } else { d.top_0() })
            .bg(linear_gradient(
                if down { 0. } else { 180. },
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            ))
    };
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        // the room of the focus outline
        .m(px(-OUTLINE))
        .child(nav::elements::scroll_probe(id, handle))
        .child(
            div()
                .id(SharedString::from(id.to_string()))
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(nav::elements::region_probe(id))
                .child(content),
        )
        .children((top > HIDDEN).then(|| fade(false)))
        .children((left > HIDDEN).then(|| fade(true)))
        .into_any_element()
}

/// What stands before a row's label.
enum Mark {
    Icon(&'static str),
    Named(String),
    Box(bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Background {
    None,
    /// The place on screen.
    Current,
    Row,
}

/// A row of either list; all are equally high.
struct RowView {
    id: String,
    mark: Mark,
    label: SharedString,
    /// Under the label.
    detail: Option<SharedString>,
    /// A file's date and size.
    meta: Option<(SharedString, SharedString)>,
    background: Background,
    overrides: FocusOverrides,
    /// It takes the focus as soon as it is there.
    wanted: bool,
    action: Handler,
}

impl RowView {
    fn render(self, sizes: &Sizes) -> AnyElement {
        let focused = nav::is_focus_visible(&self.id);
        let (color, quiet) = if focused {
            (
                theme::background(),
                theme::rgba8(FOCUSED_DETAIL, FOCUSED_DETAIL, FOCUSED_DETAIL, 1.),
            )
        } else {
            (theme::text(), theme::text_secondary())
        };
        let mark = match self.mark {
            Mark::Icon(name) => icon(name, sizes.icon, color).into_any_element(),
            Mark::Named(name) => icon(&name, sizes.icon, color).into_any_element(),
            Mark::Box(ticked) => div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(sizes.icon))
                .rounded(px(TICK_BOX_RADIUS))
                .border_2()
                .border_color(color)
                .when(ticked, |d| {
                    d.child(icon("check-bold", (sizes.icon * TICK_SIZE).round(), color))
                })
                .into_any_element(),
        };
        let one_line = |size: f32| {
            div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(size))
                .line_height(px(size * LINE_HEIGHT))
        };
        let el = div()
            .id(SharedString::from(self.id.clone()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sizes.gap * ICON_GAP))
            .w_full()
            .h(px(sizes.button))
            .px(px(sizes.gap))
            .rounded(px(ROW_RADIUS))
            .text_color(color)
            .map(|d| match (focused, self.background) {
                (true, _) => d.bg(theme::white(1.)),
                (_, Background::Row) => d.bg(theme::secondary()),
                (_, Background::Current) => d.bg(theme::white(CURRENT_PLACE_OPACITY)),
                _ => d,
            })
            .when(nav::pointer_events() && !focused, |d| {
                d.cursor_pointer().hover(|s| s.bg(theme::secondary_hover()))
            })
            .child(div().flex_none().child(mark))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        if self.background != Background::Row && self.detail.is_none() {
                            // the column of the places is narrow
                            div()
                                .w_full()
                                .text_size(px(sizes.body))
                                .line_height(px(sizes.body * PLACE_LINE_HEIGHT))
                                .line_clamp(PLACE_LINES)
                                .text_ellipsis()
                                .child(self.label.clone())
                        } else {
                            one_line(sizes.body).child(self.label.clone())
                        },
                    )
                    .children(
                        self.detail
                            .map(|detail| one_line(sizes.small).text_color(quiet).child(detail)),
                    ),
            )
            .children(self.meta.map(|(date, size)| {
                div()
                    .flex()
                    .flex_none()
                    .gap(px(sizes.gap * CLOSE_GAP))
                    .text_size(px(sizes.small))
                    .text_color(quiet)
                    .child(date)
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .w(px(sizes.small * FILE_SIZE_WIDTH))
                            .child(size),
                    )
            }))
            .when(focused, |d| {
                d.child(outline(
                    FOCUS_WIDTH,
                    FOCUS_DISTANCE,
                    ROW_RADIUS,
                    theme::white(1.),
                ))
            });
        FocusItem::new(self.id)
            .steal_focus_on_appear(self.wanted)
            .label(self.label.to_string())
            .primary(self.action.clone())
            .on_click(self.action)
            .navigation_overrides(self.overrides)
            .wrap(el)
            .into_any_element()
    }
}

// ---- the explorer of the whole window

fn window_explorer(root: &mut BigPicture) -> &mut FileExplorerModal {
    &mut root.explorer
}

pub(in crate::big_picture) fn new_window_explorer() -> FileExplorerModal {
    FileExplorerModal::new(window_explorer, "file-explorer")
}

/// What asked for the explorer, for a pick that first looks something up: a
/// slow drive may answer after the player left.
pub struct Opener {
    region: String,
    layer: Option<String>,
}

impl Opener {
    /// The opener in `region`, asked now.
    pub fn new(region: impl Into<String>) -> Self {
        Opener {
            region: region.into(),
            layer: nav::active_layer_id(),
        }
    }

    /// It is still on screen, with nothing opened over it since.
    pub fn is_there(&self) -> bool {
        nav::has_region(&self.region) && nav::active_layer_id() == self.layer
    }
}

/// Opens the window's explorer, over any dialog of the page. The opener's
/// callback ends it with [`close`] or [`refuse`].
///
/// A test run only hands on a path inside a `hydra-bp-fixtures` folder (an
/// executable there must be empty: what Hydra is given may get run).
pub fn pick(mut options: FileExplorerOptions, cx: &mut App) {
    if hydra_core::test_mode::account_writes_blocked() {
        let on_select = options.on_select.clone();
        options.on_select = Rc::new(move |path, cx| {
            if test_path(Path::new(&path)) {
                on_select(path, cx);
            } else {
                refuse(&path, "Test mode: not a fixture".into(), cx);
            }
        });
        if let Some(many) = &mut options.many {
            let on_select = many.on_select.clone();
            many.on_select = Rc::new(move |paths, cx| {
                if paths.iter().all(|path| test_path(Path::new(path))) {
                    on_select(paths, cx);
                } else {
                    refuse(&paths[0], "Test mode: not a fixture".into(), cx);
                }
            });
        }
    }
    update(window_explorer, cx, |m| m.open(options));
}

/// The opener took `path`: closes the window's explorer, unless another one
/// opened since.
pub fn close(path: &str, cx: &mut App) {
    update(window_explorer, cx, |m| {
        if m.picked.as_deref() == Some(path) {
            m.close();
        }
    });
}

/// [`close`], then `after` once it is gone: for what opens a dialog of its
/// own, which gives the focus back to what had it when it opened.
pub fn close_then(path: &str, after: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    update(window_explorer, cx, |m| {
        if m.picked.as_deref() == Some(path) {
            m.close();
            m.after = Some(Box::new(after));
        }
    });
}

/// [`FileExplorerModal::refuse`] of the window's explorer.
pub fn refuse(path: &str, why: SharedString, cx: &mut App) {
    update(window_explorer, cx, |m| m.refuse(path, why));
}

/// Whether a test run may hand `path` to Hydra.
fn test_path(path: &Path) -> bool {
    let in_fixtures = path
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("hydra-bp-fixtures"));
    let executable = path.extension().is_some_and(|extension| {
        ["exe", "bat", "cmd", "lnk", "sh", "appimage"]
            .iter()
            .any(|program| extension.eq_ignore_ascii_case(program))
    });
    in_fixtures && (!executable || std::fs::metadata(path).map_or(0, |file| file.len()) == 0)
}

// ---- test samples

/// `HYDRA_BP_DEV_FILES` (test mode only): a folder whose `home` stands for
/// the player's folder and whose other folders stand for the drives.
fn dev_root() -> Option<String> {
    hydra_core::test_mode::account_writes_blocked()
        .then(|| std::env::var("HYDRA_BP_DEV_FILES").ok())
        .flatten()
        .filter(|root| !root.is_empty())
}

fn dev_places(root: &str, own: Option<(String, String)>) -> Vec<Place> {
    let home = Path::new(root).join("home");
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let drives = fe::read_directory(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.is_directory && entry.name != "home")
        .map(|entry| entry.path)
        .collect();
    fe::places(
        own,
        Some(text(&home)),
        Some(text(&home.join("Downloads"))),
        drives,
    )
}

/// `HYDRA_BP_DEV_OPEN=files-<folder|places|drives|program|cards>` opens the
/// explorer in `HYDRA_BP_DEV_FILES`, at `HYDRA_BP_DEV_FILES_AT` in it. A
/// folder named "taken" and a program named "wrong" are refused.
pub(in crate::big_picture) fn dev_samples(root: &mut BigPicture) {
    let open = crate::big_picture::pages::game_dev_open;
    let states = ["folder", "places", "drives", "program", "cards"];
    let (Some(state), Some(files)) = (
        states.into_iter().find(|s| open(&format!("files-{s}"))),
        dev_root(),
    ) else {
        return;
    };
    let at = std::env::var("HYDRA_BP_DEV_FILES_AT").ok();
    let at = at.map(|at| Path::new(&files).join(at).to_string_lossy().into_owned());
    let filter = |extensions: &[&str]| FileFilter {
        name: String::new(),
        extensions: extensions.iter().map(|e| e.to_string()).collect(),
    };
    let folders = matches!(state, "folder" | "places" | "drives");
    let options = FileExplorerOptions {
        title: "Sample".into(),
        subtitle: Some("A sample of what is picked.".into()),
        initial_path: at,
        start_on_places: true,
        select_directory: folders,
        filters: match state {
            "program" => vec![filter(&["exe", "appimage", "sh"]), filter(&["*"])],
            "cards" => vec![filter(&["ps2", "mcd", "mc2"])],
            _ => Vec::new(),
        },
        show_filtered: "Show programs only",
        no_files: "No memory cards in this folder",
        many: (state == "cards").then(|| Many {
            label: |count| tr_count("big_picture.file_explorer_use_cards", count as f64, &[]),
            on_select: Rc::new(|paths, cx| close(&paths[0], cx)),
        }),
        on_select: Rc::new(|path, cx| match fe::file_name(&path) {
            "taken" => refuse(&path, exact("Folder already added"), cx),
            "wrong.sh" => refuse(
                &path,
                exact(&tr("settings.emulator_invalid_executable")),
                cx,
            ),
            _ => close(&path, cx),
        }),
        ..Default::default()
    };
    if state == "drives" {
        root.explorer.open_for_download(options, Some(1), true);
    } else {
        root.explorer.open(options);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(kind: PlaceKind, path: &str, there: Option<bool>, free: Option<u64>) -> Listed {
        Listed {
            place: Place {
                kind,
                name: path.into(),
                path: path.into(),
                free,
            },
            there,
            probing: there.is_none(),
        }
    }

    #[test]
    fn a_pick_waits_for_its_answer_after_the_player_moves_on() {
        let mut m = FileExplorerModal::new(|_| unreachable!(), "test");
        m.picked = Some("/a".into());
        m.unanswered = true;

        // another pick's answer changes nothing
        m.refuse("/b", "no".into());
        assert!(m.unanswered);

        // its own ends the wait, and no longer shows: the player left
        m.refuse("/a", "no".into());
        assert!(!m.unanswered && m.message.is_none());
    }

    #[test]
    fn a_download_starts_on_the_first_drive_with_room() {
        let places = [
            listed(PlaceKind::Home, "/home/deck", Some(true), None),
            listed(PlaceKind::Drive, "/mnt/gone", Some(false), None),
            listed(PlaceKind::Drive, "/mnt/small", Some(true), Some(10)),
            listed(PlaceKind::Drive, "/mnt/large", Some(true), Some(100)),
        ];
        let start = |needed| roomiest(&places, needed).map(|place| place.path.as_str());
        assert_eq!(start(Some(50)), Some("/mnt/large"));
        assert_eq!(start(Some(500)), Some("/mnt/small"));
        assert_eq!(start(None), Some("/mnt/small"));
        assert_eq!(roomiest(&places[..2], None), None);
    }

    #[test]
    fn a_silent_place_only_holds_the_start_up_for_a_moment() {
        let places = [
            listed(PlaceKind::Own, "cards", Some(false), None),
            listed(PlaceKind::Home, "home", None, None),
            listed(PlaceKind::Drive, "drive", Some(true), None),
        ];
        assert_eq!(first_answered(&places, false), None);
        let late = first_answered(&places, true).map(|place| place.path.as_str());
        assert_eq!(late, Some("drive"));
    }

    #[test]
    fn a_long_list_draws_what_is_in_sight() {
        assert_eq!(rows_in_sight(0., 600., 72., 5000), 0..13);
        let middle = rows_in_sight(72. * 1000., 600., 72., 5000);
        assert!(middle.contains(&1000) && middle.contains(&1008) && middle.len() < 20);
        assert_eq!(rows_in_sight(72. * 4990., 600., 72., 4995).end, 4995);
        assert_eq!(rows_in_sight(0., 600., 72., 0), 0..0);
    }
}
