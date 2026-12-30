//! The files step: which files of a torrent to download, as a tree that
//! opens in place. What is ticked is `game::torrent_files`'s; the list only
//! draws the rows in sight and builds them when something changes.

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    ParentElement, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::repacks::Downloader;
use hydra_downloads::manager::TorrentFiles;

use super::folders::{For, Verdict};
use super::{DownloadGameModal, Phase, Step, handler, update};
use crate::app::{tr, tr_count, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::dropdown_select::{self, DropdownOption, DropdownSelect};
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::tv_dialog::{
    Hint, OUTLINE, Pad, RowEnd, Rows, Sizes, Tick, Tone, TvButton, bumpers_hint, game_row_with,
    hints, notice, spinner, summary, tick_box,
};
use crate::big_picture::components::{css, exact, icon, outline};
use crate::big_picture::modals::file_explorer::{
    FILE_SIZE_WIDTH, FOCUS_DISTANCE, FOCUS_WIDTH, FOCUSED_DETAIL, ICON_GAP, LINE_HEIGHT,
    ROW_RADIUS, ROWS_GAP, pane, rows_in_sight,
};
use crate::big_picture::nav::input::{self, Listen, PadButton};
use crate::big_picture::nav::{
    self,
    elements::{FocusItem, Group},
};
use crate::big_picture::pages::library::filters::text_width;
use crate::big_picture::theme;
use crate::data::format_bytes;
use crate::game::torrent_files::{self, Choice, Manifests, Picker, Selection};
use crate::game::torrent_tree::{Row, RowId, Sort, SortBy};

/// The button in the settings that opens the step.
pub(super) const FILES_ID: &str = "download-game-modal-files";
const LIST_ID: &str = "download-game-files-list";
const SEARCH_ID: &str = "download-game-files-search";
const SORT_ID: &str = "download-game-files-sort";
const ALL_ID: &str = "download-game-files-all";
const RETRY_ID: &str = "download-game-files-retry";
const DONE_ID: &str = "download-game-files-done";
const FOLDER_ID_PREFIX: &str = "download-game-files-folder-";
const FILE_ID_PREFIX: &str = "download-game-files-file-";

/// The rows a TV and a handheld show at most, and the room kept for few.
const ROWS_TV: usize = 8;
const ROWS_HANDHELD: usize = 7;
const ROWS_MIN: usize = 3;
/// How far a level goes in (of the gap), and the levels that do: names deep
/// in a tree keep their room.
const INDENT: f32 = 1.25;
const INDENTED_LEVELS: usize = 8;
/// Of the icon's size: the folder's arrow and the file's icon.
const CHEVRON_SIZE: f32 = 0.8;
const FILE_ICON_SIZE: f32 = 0.86;
/// In a row besides its name: the arrow, the box and the icon, and the gaps
/// around them.
const ROW_ICONS: f32 = 3.;
const ROW_GAPS: f32 = 4.;
/// A closed folder's arrow points right.
const CHEVRON_CLOSED_DEGREES: f32 = -90.;
/// The search field's share of the dialog, and what it shrinks to where a
/// language needs the room for the count of files.
const SEARCH_WIDTH: f32 = 0.25;
const SEARCH_MIN_WIDTH: f32 = 0.16;
/// The least width of "Select all" (of the text size): it doesn't move when
/// it becomes "Clear".
const SELECT_ALL_WIDTH: f32 = 7.4;
/// The sort select besides its text: borders, padding, the icon, the arrow
/// and the gaps between them.
const SORT_FRAME: f32 = 94.;
const SORT_ICON: f32 = 22.;
/// The text size `text_width` measures at.
const MEASURED_TEXT: f32 = 14.;
/// What a too long name keeps of its end: the parts of a set differ there.
const NAME_END: usize = 14;
/// The files button's share of the game's row in the settings.
const FILES_BUTTON_WIDTH: f32 = 0.52;
/// Between a message and what can be done, of the gap.
const MESSAGE_GAP: f32 = 0.5;
/// The loading message's room, in buttons.
const LOADING_HEIGHT: f32 = 3.;
/// A folder's rows appear, its arrow turns, a row's colors change.
const FOLD_MS: f32 = 150.;
const ROW_FADE_MS: u64 = 100;
/// Presses do nothing for this long after the list came: they were meant for
/// the button that was there.
const ARRIVAL_GRACE: Duration = Duration::from_millis(350);
/// LB and RB count as held while their presses come faster than this. After
/// some, a press goes through this part of a long list.
const HELD_PAGE_GAP: Duration = Duration::from_millis(160);
const PAGES_BEFORE_FASTER: usize = 6;
const FASTER_PAGE_SHARE: usize = 20;
/// The focus glides to a row this many screens away, and jumps to one
/// further.
const GLIDE_SCREENS: f32 = 1.5;

/// The sort control's choices.
const SORTS: [(&str, Sort, &str); 4] = [
    ("largest", Sort::LARGEST, "Largest"),
    ("smallest", Sort::SMALLEST, "Smallest"),
    ("name", Sort::NAME, "Name (A-Z)"),
    (
        "name-desc",
        Sort {
            by: SortBy::Name,
            descending: true,
        },
        "Name (Z-A)",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Single {
    File,
    Archive,
}

impl Single {
    fn message(self) -> &'static str {
        match self {
            Single::File => "This download is one file. There is nothing to choose.",
            Single::Archive => "This download is one archive. There is nothing to choose.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Status {
    /// Not asked for yet.
    Unknown,
    Loading,
    Ready,
    /// There is nothing to choose.
    Single(Single),
    /// The error's key.
    Failed(String),
}

/// The focus the step owes, given once its item is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    /// Where the player left the list, or what the state offers.
    Start,
    Row(RowId),
    FirstFile,
}

/// The folder that opened or closed last, while that shows.
struct Fold {
    folder: usize,
    opened: bool,
    /// The rows it brought.
    rows: Range<usize>,
    since: Instant,
}

/// The files of the chosen option and what is ticked.
pub(super) struct FilesStep {
    /// The magnet whose files can be chosen. None: this download has no
    /// choice.
    source: Option<(Downloader, String)>,
    status: Status,
    /// The answer waited for; an older one is dropped.
    request: u64,
    picker: Picker,
    manifests: Manifests,
    sort: Sort,
    search: Option<InputState>,
    query: String,
    rows: Vec<Row>,
    at: HashMap<RowId, usize>,
    /// Names cut to their room, by row, and the dialog's width they fit.
    names: HashMap<RowId, SharedString>,
    names_width: f32,
    scroll: ScrollHandle,
    last: Option<RowId>,
    focus: Option<Focus>,
    came: Option<Instant>,
    fold: Option<Fold>,
    paged: Option<Instant>,
    pages: usize,
}

impl Default for FilesStep {
    fn default() -> Self {
        FilesStep {
            source: None,
            status: Status::Unknown,
            request: 0,
            picker: Picker::default(),
            manifests: Manifests::default(),
            sort: Sort::LARGEST,
            search: None,
            query: String::new(),
            rows: Vec::new(),
            at: HashMap::new(),
            names: HashMap::new(),
            names_width: 0.,
            scroll: ScrollHandle::new(),
            last: None,
            focus: None,
            came: None,
            fold: None,
            paged: None,
            pages: 0,
        }
    }
}

fn row_focus_id(row: RowId) -> String {
    match row {
        RowId::Folder(id) => format!("{FOLDER_ID_PREFIX}{id}"),
        RowId::File(index) => format!("{FILE_ID_PREFIX}{index}"),
    }
}

/// The row whose focus id is `id`.
fn row_of(id: &str) -> Option<RowId> {
    if let Some(folder) = id.strip_prefix(FOLDER_ID_PREFIX) {
        return folder.parse().ok().map(RowId::Folder);
    }
    id.strip_prefix(FILE_ID_PREFIX)?
        .parse()
        .ok()
        .map(RowId::File)
}

fn focused_row() -> Option<RowId> {
    row_of(&nav::current_focus_id()?)
}

fn chosen_line(chosen: usize, count: usize) -> SharedString {
    tr_count(
        "big_picture.torrent_files_chosen",
        count as f64,
        &[("chosen", chosen.to_string().into())],
    )
}

/// "D:" of a Windows path. Other paths don't name their drive.
fn drive_of(path: &str) -> Option<String> {
    let drive = path.get(..2)?;
    (drive.ends_with(':') && drive.starts_with(|c: char| c.is_ascii_alphabetic()))
        .then(|| drive.to_string())
}

/// From one row's top to the next one's, in whole pixels: the last of a
/// hundred thousand rows stands where it should.
fn row_step(sizes: &Sizes) -> f32 {
    (sizes.button + sizes.gap * ROWS_GAP).round()
}

fn indent(depth: usize, sizes: &Sizes) -> f32 {
    depth.min(INDENTED_LEVELS) as f32 * sizes.gap * INDENT
}

/// The rows LB and RB go: a screen, more of a long list while held.
fn page_rows(screen: usize, count: usize, held: usize) -> usize {
    if held > PAGES_BEFORE_FASTER {
        screen.max(count.div_ceil(FASTER_PAGE_SHARE))
    } else {
        screen
    }
}

/// `name` cut in its middle so that `fits` holds, its last characters kept.
fn cut_middle(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(NAME_END)..]
        .iter()
        .collect();
    let cut = |keep: usize| {
        let head: String = chars[..keep].iter().collect();
        format!("{}\u{2026}{tail}", head.trim_end())
    };
    // the longest start that fits
    let (mut low, mut high) = (0, chars.len().saturating_sub(NAME_END));
    while low < high {
        let middle = (low + high).div_ceil(2);
        if fits(&cut(middle)) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    cut(low)
}

impl FilesStep {
    /// Starts over for another opening of the dialog. Lists already read
    /// stay.
    pub(super) fn reopened(&mut self) -> Self {
        FilesStep {
            manifests: std::mem::take(&mut self.manifests),
            ..FilesStep::default()
        }
    }

    pub(super) fn set_search(&mut self, search: InputState) {
        self.search = Some(search);
    }

    /// The chosen option's magnet. Another one starts over; an answer still
    /// on its way is dropped.
    pub(super) fn set_source(&mut self, source: Option<(Downloader, String)>) {
        if self.source == source {
            return;
        }
        *self = FilesStep {
            source,
            search: self.search.take(),
            query: std::mem::take(&mut self.query),
            ..self.reopened()
        };
    }

    pub(super) fn choice(&self) -> Choice {
        match self.status {
            Status::Ready => self.picker.choice(),
            _ => Choice::All,
        }
    }

    /// The selection for a start. None when nothing is ticked.
    pub(super) fn for_start(&self) -> Option<Selection> {
        match self.status {
            Status::Ready => self.picker.for_start(),
            _ => Some((None, None)),
        }
    }

    /// Every file's size, once the list is there.
    pub(super) fn total_size(&self) -> Option<u64> {
        matches!(self.status, Status::Ready | Status::Single(_)).then(|| self.picker.total_size())
    }

    /// Whether the settings' button leads to the step.
    pub(super) fn can_open(&self) -> bool {
        self.source.is_some() && !matches!(self.status, Status::Single(_))
    }

    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn build_rows(&mut self) {
        self.rows = self.picker.rows(&self.query, self.sort);
        self.at = self
            .rows
            .iter()
            .enumerate()
            .map(|(at, row)| (row.id(), at))
            .collect();
        self.fold = None;
    }

    fn answered(&mut self, result: Result<TorrentFiles, String>) {
        self.names.clear();
        self.focus = Some(Focus::Start);
        self.came = Some(Instant::now());
        let Some((downloader, magnet)) = &self.source else {
            return;
        };
        self.status = match result {
            Ok(files) if files.files.is_empty() => {
                Status::Failed(torrent_files::UNAVAILABLE.to_string())
            }
            Ok(files) => {
                self.manifests.keep(
                    *downloader,
                    &torrent_files::key(*downloader, magnet),
                    &files,
                );
                self.picker = Picker::new(&files);
                if torrent_files::is_single_archive(*downloader, &files) {
                    Status::Single(Single::Archive)
                } else if self.picker.count() == 1 {
                    Status::Single(Single::File)
                } else {
                    Status::Ready
                }
            }
            Err(error) => Status::Failed(error),
        };
        self.build_rows();
    }

    fn early(&self) -> bool {
        self.came.is_some_and(|came| came.elapsed() < ARRIVAL_GRACE)
    }

    fn toggle(&mut self, row: RowId) {
        if !self.early() {
            self.picker.toggle(row);
            self.picker.update_ticks(&mut self.rows);
        }
    }

    fn toggle_all(&mut self) {
        if !self.early() {
            self.picker.toggle_all();
            self.picker.update_ticks(&mut self.rows);
        }
    }

    /// Opens or closes a folder. A search keeps them all open.
    fn toggle_open(&mut self, folder: usize) {
        if self.searching() {
            return;
        }
        let before = self.rows.len();
        let opened = self.picker.toggle_open(folder);
        self.build_rows();
        let first = self
            .at
            .get(&RowId::Folder(folder))
            .map_or(before, |at| at + 1);
        self.fold = (!crate::theme::reduced_motion()).then(|| Fold {
            folder,
            opened,
            rows: if opened {
                first..first + self.rows.len().saturating_sub(before)
            } else {
                0..0
            },
            since: Instant::now(),
        });
    }

    fn set_sort(&mut self, sort: Sort) {
        self.sort = sort;
        self.build_rows();
        // still on the same file
        self.focus = self.last.map(Focus::Row);
    }

    /// The row itself, or the closest folder around it that shows.
    fn visible(&self, row: RowId) -> Option<RowId> {
        let mut at = Some(row);
        while let Some(row) = at.filter(|row| !self.at.contains_key(row)) {
            at = self.picker.tree().parent(row).map(RowId::Folder);
        }
        at
    }

    fn first_row(&self) -> Option<RowId> {
        self.rows.first().map(Row::id)
    }

    fn focus_id(&self, focus: Focus) -> String {
        let row = match (&self.status, focus) {
            (Status::Ready, Focus::Start) => self
                .last
                .and_then(|row| self.visible(row))
                .or_else(|| self.first_row()),
            (Status::Ready, Focus::Row(row)) => self.visible(row).or_else(|| self.first_row()),
            (Status::Ready, Focus::FirstFile) => {
                let mut rows = self.rows.iter().map(Row::id);
                rows.find(|row| matches!(row, RowId::File(_)))
            }
            (Status::Failed(_), _) => return RETRY_ID.into(),
            _ => return DONE_ID.into(),
        };
        row.map_or_else(|| SEARCH_ID.to_string(), row_focus_id)
    }

    /// Keeps the focus on something: the one owed, or a row when what had it
    /// is gone. Returns the id it waits for.
    fn settle_focus(&mut self, sizes: &Sizes, window: &mut Window) -> Option<String> {
        let row = focused_row();
        let row_there = row.filter(|row| self.at.contains_key(row));
        if row_there.is_some() {
            self.last = row_there;
        }
        let current = nav::current_focus_id();
        let known = match current.as_deref() {
            Some(DONE_ID) => true,
            Some(RETRY_ID) => matches!(self.status, Status::Failed(_)),
            Some(SEARCH_ID | SORT_ID | ALL_ID) => self.status == Status::Ready,
            _ => row_there.is_some(),
        };
        let wanted = match self.focus {
            Some(focus) => self.focus_id(focus),
            None if known => return None,
            None => self.focus_id(row.map_or(Focus::Start, Focus::Row)),
        };
        if current.as_deref() == Some(wanted.as_str()) {
            self.focus = None;
            return None;
        }
        self.reveal(&wanted, sizes);
        nav::request_focus_when_available(&wanted, window);
        window.request_animation_frame();
        Some(wanted)
    }

    /// Scrolls straight to a row far away: the focus only glides to a near
    /// one.
    fn reveal(&self, id: &str, sizes: &Sizes) {
        let Some(at) = row_of(id).and_then(|row| self.at.get(&row).copied()) else {
            return;
        };
        let (step, height) = (row_step(sizes), self.list_height(sizes));
        let top = OUTLINE + at as f32 * step;
        let shown = -f32::from(self.scroll.offset().y);
        let near = height * GLIDE_SCREENS;
        if top >= shown - near && top + step <= shown + height + near {
            return;
        }
        let last = (self.content_height(sizes) - height).max(0.);
        let middle = (top - (height - step) / 2.).clamp(0., last).round();
        self.scroll.set_offset(gpui::point(px(0.), px(-middle)));
    }

    /// The rows the list has room for: the same while folders open and close.
    fn screen_rows(&self, sizes: &Sizes) -> usize {
        let most = if sizes.is_large() {
            ROWS_TV
        } else {
            ROWS_HANDHELD
        };
        (self.picker.count() + self.picker.tree().folder_count()).clamp(ROWS_MIN, most)
    }

    /// Between the first row's top and the last one's bottom.
    fn rows_height(count: usize, sizes: &Sizes) -> f32 {
        (count as f32 * row_step(sizes) - sizes.gap * ROWS_GAP).max(0.)
    }

    fn content_height(&self, sizes: &Sizes) -> f32 {
        Self::rows_height(self.rows.len(), sizes) + OUTLINE * 2.
    }

    /// The list's visible height; the wanted one until it was drawn once.
    fn list_height(&self, sizes: &Sizes) -> f32 {
        match f32::from(self.scroll.bounds().size.height) {
            0. => Self::rows_height(self.screen_rows(sizes), sizes) + OUTLINE * 2.,
            height => height,
        }
    }

    /// LB and RB: a screen up or down, faster while held.
    fn page(&mut self, down: bool, sizes: &Sizes) {
        let Some(at) = focused_row().and_then(|row| self.at.get(&row).copied()) else {
            return;
        };
        let now = Instant::now();
        let held = self.paged.is_some_and(|at| now - at < HELD_PAGE_GAP);
        self.pages = if held { self.pages + 1 } else { 0 };
        self.paged = Some(now);
        let rows = page_rows(self.screen_rows(sizes), self.rows.len(), self.pages);
        let to = if down {
            (at + rows).min(self.rows.len() - 1)
        } else {
            at.saturating_sub(rows)
        };
        if to != at {
            nav::audio::play(nav::audio::Cue::Scroll);
            self.focus = Some(Focus::Row(self.rows[to].id()));
        }
    }

    /// Left and right on a row: close and open folders, or go to the parent
    /// and the first child. Returns whether the focus is on a row.
    fn sideways(&mut self, right: bool) -> bool {
        let Some(row) = focused_row() else {
            return false;
        };
        let Some(at) = self.at.get(&row).copied() else {
            return true;
        };
        // held, it would run through the tree
        if input::direction_repeats() {
            return true;
        }
        let folder = match &self.rows[at] {
            Row::Folder { id, expanded, .. } => Some((*id, *expanded)),
            Row::File { .. } => None,
        };
        let to = match (folder, right) {
            (Some((_, true)), true) => self.rows.get(at + 1).map(Row::id),
            (Some((id, false)), true) => {
                self.toggle_open(id);
                None
            }
            (Some((id, true)), false) if !self.searching() => {
                self.toggle_open(id);
                None
            }
            (_, false) => self.picker.tree().parent(row).map(RowId::Folder),
            (None, true) => None,
        };
        if let Some(to) = to {
            nav::audio::play(nav::audio::Cue::Scroll);
            self.focus = Some(Focus::Row(to));
        }
        true
    }

    /// The path of the focused row's folder, when that folder's own row has
    /// scrolled away.
    fn hidden_folder(&self, sizes: &Sizes) -> Option<SharedString> {
        let row = focused_row()?;
        self.at.get(&row)?;
        let folder = self.picker.tree().parent(row)?;
        let at = *self.at.get(&RowId::Folder(folder))?;
        let top = OUTLINE + at as f32 * row_step(sizes) + f32::from(self.scroll.offset().y);
        (top + sizes.button / 2. < 0.).then(|| {
            let path = self.picker.tree().folder_path(folder);
            path.join(" / ").into()
        })
    }

    /// `row`'s name, cut to the room it has.
    fn name(&mut self, row: &Row, sizes: &Sizes, window: &mut Window) -> SharedString {
        if self.names_width != sizes.width {
            self.names.clear();
            self.names_width = sizes.width;
        }
        if let Some(name) = self.names.get(&row.id()) {
            return name.clone();
        }
        let (name, folder) = match row {
            Row::Folder { name, .. } => (name, true),
            Row::File { name, .. } => (name, false),
        };
        // the row without its padding, the arrow, the box, the icon, the
        // size and the gaps between them
        let room = sizes.width
            - (super::dialog_pad(sizes) + OUTLINE) * 2.
            - indent(row.depth(), sizes)
            - sizes.icon * ROW_ICONS
            - sizes.gap * (1. + ICON_GAP * ROW_GAPS)
            - sizes.small * FILE_SIZE_WIDTH;
        let mut style = window.text_style();
        style.font_family = theme::FONT.into();
        style.font_weight = row_weight(folder);
        let fits = |text: &str| {
            let run = style.to_run(text.len());
            let line =
                window
                    .text_system()
                    .shape_line(text.to_string().into(), px(sizes.body), &[run]);
            f32::from(line.width) <= room
        };
        let shown: SharedString = cut_middle(name, fits).into();
        self.names.insert(row.id(), shown.clone());
        shown
    }
}

fn row_weight(folder: bool) -> FontWeight {
    if folder {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    }
}

impl DownloadGameModal {
    /// Opens the step, and reads the list the first time.
    fn open_files(&mut self) {
        if self.phase != Phase::Idle || !self.files.can_open() {
            return;
        }
        if matches!(self.files.status, Status::Unknown | Status::Failed(_)) {
            self.load_files();
        }
        self.files.focus = Some(Focus::Start);
        self.request_step(Step::Files);
    }

    /// Reads the list. Leaving the step doesn't stop it.
    fn load_files(&mut self) {
        let Some((downloader, magnet)) = self.files.source.clone() else {
            return;
        };
        let key = torrent_files::key(downloader, &magnet);
        if let Some(files) = self.files.manifests.get(&key).cloned() {
            self.files.answered(Ok(files));
            return;
        }
        let request = super::next_session();
        self.files.request = request;
        self.files.status = Status::Loading;
        let (access, session) = (self.access, self.session);
        torrent_files::fetch(downloader, magnet, move |result, cx| {
            update(access, cx, |m| {
                if m.session == session && m.files.request == request {
                    m.files.answered(result);
                }
            })
        });
    }

    /// The search's text changed.
    pub(super) fn files_search_changed(&mut self, cx: &App) {
        let Some(search) = &self.files.search else {
            return;
        };
        let text = search.value(cx);
        if text != self.files.query {
            self.files.query = text;
            self.files.build_rows();
        }
    }

    /// The keyboard gives the text back its focus when it closes: the field
    /// lets go of it once the player is elsewhere.
    fn leave_files_search(&self, window: &mut Window, cx: &mut App) {
        let search = self.files.search.as_ref();
        if search.is_some_and(|search| search.focus.is_focused(window)) {
            window.blur(cx);
        }
    }

    /// The search ends with the step.
    pub(super) fn clear_files_search(&mut self, window: &mut Window, cx: &mut App) {
        self.leave_files_search(window, cx);
        if self.files.query.is_empty() {
            return;
        }
        if let Some(search) = &self.files.search {
            search.set_value("", cx);
        }
        self.files.query.clear();
        self.files.build_rows();
    }

    /// The settings' button with what is ticked. None when the option has no
    /// choice of files.
    pub(super) fn files_button(
        &self,
        focus: &str,
        locked: bool,
        sizes: &Sizes,
        rows: &Rows,
        window: &mut Window,
    ) -> Option<AnyElement> {
        self.files.source.as_ref()?;
        let single = match self.files.status {
            Status::Single(single) => Some(single),
            _ => None,
        };
        let detail = match (&self.files.status, single) {
            (_, Some(Single::Archive)) => exact("One archive"),
            (_, Some(Single::File)) => tr_count("big_picture.torrent_files_count", 1., &[]),
            (Status::Loading, _) => exact("All files. Loading the list\u{2026}"),
            _ => match self.files.choice() {
                Choice::All => exact("All files"),
                Choice::Nothing => exact("No files chosen"),
                Choice::Files { size } => tr_count(
                    "big_picture.torrent_files_chosen_size",
                    self.files.picker.count() as f64,
                    &[
                        (
                            "chosen",
                            self.files.picker.selected_count().to_string().into(),
                        ),
                        ("size", format_bytes(size as f64).into()),
                    ],
                ),
            },
        };
        let mut button = TvButton::new(FILES_ID, tr("game_details.select_files_to_download"))
            .row(Some(detail))
            .cut()
            .icon(if single.is_some() {
                "file"
            } else {
                "list-dashes"
            })
            .disabled(locked || single.is_some())
            .on_click(handler(self.access, |m, _| m.open_files()));
        if focus == FILES_ID {
            button = button.steal_focus();
        }
        Some(
            div()
                .flex_none()
                .w(px(sizes.width * FILES_BUTTON_WIDTH))
                .child(button.render(sizes, rows, window))
                .into_any_element(),
        )
    }

    /// The step's controller input: left and right work on the rows, LB and
    /// RB go a screen.
    fn files_input(&self) {
        let access = self.access;
        let sideways = |right: bool| {
            ScreenActionDefinition::Handler(handler(access, move |m, window| {
                if !m.files.sideways(right) {
                    let direction = if right {
                        FocusDirection::Right
                    } else {
                        FocusDirection::Left
                    };
                    nav::move_focus(direction, window);
                }
            }))
        };
        let mut actions = ScreenActions::default();
        actions.direction.left = Some(sideways(false));
        actions.direction.right = Some(sideways(true));
        nav::screen_actions(format!("download-game-files-{}", self.layer_id), actions);
        for (button, down) in [
            (PadButton::LeftBumper, false),
            (PadButton::RightBumper, true),
        ] {
            input::listen(
                format!("download-game-files-page-{}-{down}", self.layer_id),
                Listen::Button(button),
                handler(access, move |m, window| {
                    m.files.page(down, &Sizes::of(window));
                }),
            );
        }
    }

    pub(super) fn render_files(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let sizes = Sizes::of(window);
        // under the on-screen keyboard or the sort menu the focus isn't ours
        let ours = nav::active_layer_id().as_deref() == Some(self.layer_id.as_str())
            && self.phase != Phase::Exiting
            && !dropdown_select::any_open();
        let wanted = if ours {
            self.files.settle_focus(&sizes, window)
        } else {
            None
        };
        if ours && focused_row().is_some() {
            self.leave_files_search(window, cx);
        }
        let ready = self.files.status == Status::Ready;
        if ours && ready {
            self.files_input();
        }
        let top = self.render_files_top(&sizes, window);
        let body = match self.files.status.clone() {
            Status::Ready => self.render_files_list(wanted.as_deref(), &sizes, window),
            Status::Single(single) => summary("file", exact(single.message()), &sizes),
            Status::Failed(error) => div()
                .flex()
                .flex_col()
                .gap(px(sizes.gap * MESSAGE_GAP))
                .child(notice(
                    Tone::Error,
                    tr(&format!("game_details.{error}")),
                    &sizes,
                ))
                .child(leave_hint(&sizes))
                .into_any_element(),
            Status::Unknown | Status::Loading => div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .h(px(sizes.button * LOADING_HEIGHT))
                .gap(px(sizes.gap * MESSAGE_GAP))
                .text_size(px(sizes.body))
                .line_height(px(sizes.body * LINE_HEIGHT))
                .child(spinner(sizes.icon, theme::text(), window))
                .child(tr("game_details.loading_torrent_files"))
                .child(leave_hint(&sizes))
                .into_any_element(),
        };
        let space = ready.then(|| self.files_space(&sizes)).flatten();
        let footer = self.render_files_footer(wanted.as_deref(), &sizes, window);
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(sizes.gap * super::PARTS_GAP))
            .w_full()
            .min_w_0()
            .min_h_0()
            .child(div().flex_none().child(top))
            .child(body)
            .children(space.map(|line| div().flex_none().child(line)))
            .child(footer)
            .into_any_element()
    }

    /// The game with how many files are ticked, the search, the order and
    /// "Select all".
    fn render_files_top(&mut self, sizes: &Sizes, window: &mut Window) -> AnyElement {
        let files = &self.files;
        if files.status != Status::Ready {
            return game_row_with(
                self.game_picture(),
                self.game.title.clone().into(),
                self.about_line(),
                div().into_any_element().into(),
                sizes,
                window,
            );
        }
        let count = files.picker.count();
        let chosen = files.picker.selected_count();
        let detail = if let Some(path) = files.hidden_folder(sizes) {
            path
        } else if files.searching() {
            let found = files
                .rows
                .iter()
                .filter(|row| matches!(row, Row::File { .. }))
                .count();
            tr_count("big_picture.torrent_files_found", found as f64, &[])
        } else if chosen == count {
            tr_count("big_picture.torrent_files_count", count as f64, &[])
        } else {
            chosen_line(chosen, count)
        };
        // the longest count of files keeps its room: nothing moves on a tick
        let detail_width = text_width(&chosen_line(count, count), window);
        let access = self.access;
        let below = files.first_row().map_or(DONE_ID.to_string(), row_focus_id);
        let overrides = |left: Option<&str>, right: Option<&str>| {
            overrides([
                None,
                Some(below.clone()),
                left.map(Into::into),
                right.map(Into::into),
            ])
        };
        let search = files.search.as_ref().map(|state| {
            state.info_mut().submit = Some(handler(access, |m, _| {
                if m.files.searching() {
                    m.files.focus = Some(Focus::FirstFile);
                }
            }));
            InputField {
                input: Input {
                    state,
                    focus_id: SEARCH_ID,
                    placeholder: tr("game_details.search_torrent_files"),
                    icon_left: Some("magnifying-glass"),
                    navigation_overrides: Some(overrides(None, Some(SORT_ID))),
                    collapsed: false,
                },
                extras: InputExtras {
                    size: Some((sizes.small, sizes.button)),
                    ..Default::default()
                },
            }
            .render(window)
        });
        // as wide as its longest choice
        let text = SORTS
            .iter()
            .map(|(_, _, label)| text_width(&exact(label), window))
            .fold(0., f32::max);
        let value = SORTS
            .iter()
            .find(|(_, sort, _)| *sort == files.sort)
            .map_or("", |(value, ..)| *value);
        let sort = DropdownSelect::new(
            SORT_ID,
            value,
            SORTS
                .iter()
                .map(|(value, _, label)| DropdownOption::new(*value, exact(label)))
                .collect(),
            move |value, _, cx| {
                if let Some((_, sort, _)) = SORTS.iter().find(|(v, ..)| *v == value) {
                    update(access, cx, |m| m.files.set_sort(*sort));
                }
            },
        )
        .leading_icon("sort-ascending", SORT_ICON)
        .text_size(sizes.small)
        .trigger_size(sizes.button, theme::spacing(4.))
        .width((SORT_FRAME + text * sizes.small / MEASURED_TEXT).ceil())
        .navigation_overrides(overrides(Some(SEARCH_ID), Some(ALL_ID)))
        .render(window);
        let all = TvButton::new(
            ALL_ID,
            tr(if chosen == count {
                "game_details.clear_file_selection"
            } else {
                "game_details.select_all_files"
            }),
        )
        .full_width()
        .overrides(overrides(Some(SORT_ID), None))
        .on_click(handler(access, |m, _| m.files.toggle_all()))
        .render(sizes, &Rows::new::<String>([]), window);
        let end = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(sizes.gap * ICON_GAP))
            .child(
                div()
                    .w(px(sizes.width * SEARCH_WIDTH))
                    .min_w(px(sizes.width * SEARCH_MIN_WIDTH))
                    .children(search),
            )
            .child(div().flex_none().child(sort))
            .child(
                div()
                    .flex_none()
                    .min_w(px(sizes.body * SELECT_ALL_WIDTH))
                    .child(all),
            )
            .into_any_element();
        let end = RowEnd {
            element: end,
            detail_width: (detail_width * sizes.small / MEASURED_TEXT).ceil(),
        };
        game_row_with(
            self.game_picture(),
            self.game.title.clone().into(),
            detail,
            end,
            sizes,
            window,
        )
    }

    fn render_files_list(
        &mut self,
        wanted: Option<&str>,
        sizes: &Sizes,
        window: &mut Window,
    ) -> AnyElement {
        let height = FilesStep::rows_height(self.files.screen_rows(sizes), sizes);
        let least = FilesStep::rows_height(ROWS_MIN, sizes);
        let frame = div()
            .flex()
            .flex_col()
            .flex_shrink(1.)
            .h(px(height))
            .min_h(px(least));
        let step = row_step(sizes);
        let count = self.files.rows.len();
        if count == 0 {
            return frame
                .items_center()
                .justify_center()
                .text_size(px(sizes.body))
                .text_color(theme::text_secondary())
                .child(exact("No files found"))
                .into_any_element();
        }
        let fold = self.files.fold.as_ref().and_then(|fold| {
            let progress = fold.since.elapsed().as_secs_f32() * 1000. / FOLD_MS;
            (progress < 1.).then(|| {
                let progress = crate::big_picture::motion::ease_out(progress);
                (fold.folder, fold.opened, fold.rows.clone(), progress)
            })
        });
        if fold.is_some() {
            window.request_animation_frame();
        } else {
            self.files.fold = None;
        }
        // the rows in sight, those next to the focus, and the ends: up from
        // Done and down from the search reach them
        let sight = rows_in_sight(
            -f32::from(self.files.scroll.offset().y),
            self.files.list_height(sizes),
            step,
            count,
        );
        let there = |row: RowId| self.files.at.get(&row).copied();
        let focused = focused_row().and_then(there);
        let next = wanted.and_then(row_of).and_then(there);
        let mut drawn: Vec<usize> = sight
            .chain(
                [focused, next]
                    .into_iter()
                    .flatten()
                    .flat_map(|at| [at.saturating_sub(1), at, at + 1]),
            )
            .chain([0, count - 1])
            .filter(|at| *at < count)
            .collect();
        drawn.sort_unstable();
        drawn.dedup();
        let rows: Vec<(usize, Row, SharedString)> = drawn
            .iter()
            .map(|&at| {
                let row = self.files.rows[at].clone();
                let name = self.files.name(&row, sizes, window);
                (at, row, name)
            })
            .collect();
        let content = self.files.content_height(sizes);
        let list = Group::vertical(LIST_ID).scope(|| {
            nav::elements::in_scroll(LIST_ID, || {
                // a row that isn't drawn can't take the focus yet: presses
                // faster than the frames wait there instead of jumping out
                let beside = |at: Option<usize>, end: &str| match at {
                    Some(at) if at < count => drawn
                        .binary_search(&at)
                        .is_ok()
                        .then(|| row_focus_id(self.files.rows[at].id())),
                    _ => Some(end.to_string()),
                };
                let rows: Vec<AnyElement> = rows
                    .into_iter()
                    .map(|(at, row, name)| {
                        let overrides = overrides([
                            beside(at.checked_sub(1), ALL_ID),
                            beside(Some(at + 1), DONE_ID),
                            None,
                            None,
                        ]);
                        let (mut opacity, mut turn) = (1., None);
                        if let Some((folder, opened, new, progress)) = &fold {
                            if new.contains(&at) {
                                opacity = *progress;
                            }
                            if row.id() == RowId::Folder(*folder) {
                                turn = Some(if *opened { 1. - progress } else { *progress });
                            }
                        }
                        div()
                            .absolute()
                            .top(px(OUTLINE + at as f32 * step))
                            .left(px(OUTLINE))
                            .right(px(OUTLINE))
                            .when(opacity < 1., |d| d.opacity(opacity))
                            .child(self.file_row(&row, name, turn, overrides, wanted, sizes))
                            .into_any_element()
                    })
                    .collect();
                div()
                    .relative()
                    .flex_none()
                    .h(px(content))
                    .children(rows)
                    .into_any_element()
            })
        });
        frame
            .child(pane(LIST_ID, &self.files.scroll, sizes, list))
            .into_any_element()
    }

    /// One row. `turn` is how far the arrow is from open while it moves.
    fn file_row(
        &self,
        row: &Row,
        name: SharedString,
        turn: Option<f32>,
        overrides: FocusOverrides,
        wanted: Option<&str>,
        sizes: &Sizes,
    ) -> AnyElement {
        let access = self.access;
        let row_id = row.id();
        let id = row_focus_id(row_id);
        let focused = nav::is_focus_visible(&id);
        let (color, quiet) = if focused {
            (
                theme::background(),
                theme::rgba8(FOCUSED_DETAIL, FOCUSED_DETAIL, FOCUSED_DETAIL, 1.),
            )
        } else {
            (theme::text(), theme::text_secondary())
        };
        let (folder, tick, size) = match row {
            Row::Folder {
                id,
                selected,
                count,
                expanded,
                total,
                ..
            } => (Some((*id, *expanded)), Tick::of(*selected, *count), *total),
            Row::File {
                selected, length, ..
            } => (None, Tick::from(*selected), *length),
        };
        let gap = sizes.gap * ICON_GAP;
        let pointer = nav::pointer_events();
        let chevron = div()
            .id("arrow")
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .h_full()
            .w(px(sizes.icon))
            .when_some(folder, |d, (folder, open)| {
                let turn = turn.unwrap_or(if open { 0. } else { 1. });
                d.child(
                    div()
                        .flex_none()
                        .when(turn > 0., |d| {
                            d.transform(ElementTransform::rotate_degrees(
                                CHEVRON_CLOSED_DEGREES * turn,
                            ))
                        })
                        .child(icon("caret-down", sizes.icon * CHEVRON_SIZE, color)),
                )
                .when(pointer, |d| {
                    let open = handler(access, move |m, _| {
                        m.files.toggle_open(folder);
                        m.files.focus = Some(Focus::Row(RowId::Folder(folder)));
                    });
                    d.on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        (open.0)(window, cx);
                    })
                })
            });
        let glyph = div()
            .flex()
            .flex_none()
            .justify_center()
            .w(px(sizes.icon))
            .child(if folder.is_some() {
                icon("folder", sizes.icon, color)
            } else {
                icon("file", (sizes.icon * FILE_ICON_SIZE).round(), color)
            });
        let tick_row = handler(access, move |m, _| m.files.toggle(row_id));
        let el = div()
            .id(SharedString::from(id.clone()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(gap))
            .w_full()
            .h(px(sizes.button))
            .pl(px(indent(row.depth(), sizes)))
            .pr(px(sizes.gap))
            .rounded(px(ROW_RADIUS))
            .bg(if focused {
                theme::white(1.)
            } else {
                theme::secondary()
            })
            .text_color(color)
            .transitions(|t| t.bg(css(ROW_FADE_MS, crate::theme::ease_in_out)))
            .when(pointer && !focused, |d| {
                d.cursor_pointer().hover(|s| s.bg(theme::secondary_hover()))
            })
            .child(chevron)
            .child(tick_box(tick, sizes.icon, focused))
            .child(glyph)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(sizes.body))
                    .line_height(px(sizes.body * LINE_HEIGHT))
                    .font_weight(row_weight(folder.is_some()))
                    .child(name.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .min_w(px(sizes.small * FILE_SIZE_WIDTH))
                    .text_size(px(sizes.small))
                    .text_color(quiet)
                    .child(format_bytes(size as f64)),
            )
            .when(focused, |d| {
                d.child(outline(
                    FOCUS_WIDTH,
                    FOCUS_DISTANCE,
                    ROW_RADIUS,
                    theme::white(1.),
                ))
            });
        FocusItem::new(id.clone())
            .steal_focus_on_appear(wanted == Some(id.as_str()))
            .label(name.to_string())
            .primary(tick_row.clone())
            .on_click(tick_row)
            .navigation_overrides(overrides)
            .wrap(el)
            .into_any_element()
    }

    /// What the ticked files take and the drive has, or what stops them.
    fn files_space(&self, sizes: &Sizes) -> Option<AnyElement> {
        let verdict = self.verdict(For::Download);
        if let Some(line) = verdict
            .filter(|v| v.blocks() || matches!(v, Verdict::ExtractionTight { .. }))
            .and_then(|v| v.line(sizes))
        {
            return Some(line);
        }
        let picker = &self.files.picker;
        let folder = self.folder(For::Download)?;
        let bytes = |n: u64| format_bytes(n as f64);
        let mut args = vec![
            ("size", bytes(picker.selected_size()).into()),
            ("total", bytes(picker.total_size()).into()),
        ];
        let mut key = "big_picture.torrent_files_size";
        if let Some(free) = folder.free {
            args.push(("free", bytes(free).into()));
            key = "big_picture.torrent_files_space";
            if let Some(drive) = drive_of(&folder.path) {
                args.push(("drive", drive.into()));
                key = "big_picture.torrent_files_space_drive";
            }
        }
        Some(summary("download-simple", tr_with(key, &args), sizes))
    }

    fn render_files_footer(
        &self,
        wanted: Option<&str>,
        sizes: &Sizes,
        window: &mut Window,
    ) -> AnyElement {
        let files = &self.files;
        let at = focused_row().and_then(|row| files.at.get(&row).copied());
        let long = files.rows.len() > files.screen_rows(sizes);
        let mut list = Vec::new();
        match at.map(|at| &files.rows[at]) {
            Some(row) => {
                let (ticked, open) = match row {
                    Row::Folder {
                        selected,
                        count,
                        expanded,
                        ..
                    } => (selected == count, Some(*expanded)),
                    Row::File { selected, .. } => (*selected, None),
                };
                list.push(Hint::new(
                    Pad::Confirm,
                    if ticked { "Untick" } else { "Tick" },
                ));
                match open.filter(|_| !files.searching()) {
                    Some(true) => list.push(Hint::new(Pad::Left, "Close")),
                    Some(false) => list.push(Hint::new(Pad::Right, "Open")),
                    None => {}
                }
            }
            None => list.push(Hint::new(Pad::Confirm, "Select")),
        }
        list.push(Hint::new(Pad::Back, "Back"));
        let at = at.filter(|_| long);
        let position = at.map(|at| {
            tr_with(
                "big_picture.file_explorer_position",
                &[
                    ("position", (at + 1).to_string().into()),
                    ("total", files.rows.len().to_string().into()),
                ],
            )
        });
        let failed = matches!(files.status, Status::Failed(_));
        let above = files
            .rows
            .last()
            .map(|row| row_focus_id(row.id()))
            .or_else(|| (files.status == Status::Ready).then(|| SEARCH_ID.to_string()));
        let button = |id: &str, label: SharedString, targets: [Option<String>; 4]| {
            let button = TvButton::new(id, label).overrides(overrides(targets));
            if wanted == Some(id) {
                button.steal_focus()
            } else {
                button
            }
        };
        let none = Rows::new::<String>([]);
        let retry = failed.then(|| {
            button(
                RETRY_ID,
                tr("game_details.retry_fetch_torrent_files"),
                [None, None, None, Some(DONE_ID.into())],
            )
            .on_click(handler(self.access, |m, _| {
                m.load_files();
                m.files.focus = Some(Focus::Start);
            }))
            .render(sizes, &none, window)
        });
        let left = failed.then(|| RETRY_ID.to_string());
        let done = button(
            DONE_ID,
            exact(match files.status {
                Status::Ready | Status::Single(_) => "Done",
                _ => "Back",
            }),
            [above.filter(|_| !failed), None, left, None],
        )
        .on_click(handler(self.access, |m, _| {
            if !m.files.early() {
                m.back();
            }
        }))
        .render(sizes, &none, window);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sizes.gap))
            .text_size(px(sizes.small))
            .text_color(theme::text_secondary())
            .child(hints(list, sizes))
            .children(at.map(|_| bumpers_hint(exact("Page"), sizes)))
            .child(div().flex_1())
            .children(position.map(|text| div().flex_none().child(text)))
            .children(retry)
            .child(done)
            .into_any_element()
    }
}

/// Where up, down, left and right lead; nowhere without a target.
fn overrides(targets: [Option<String>; 4]) -> FocusOverrides {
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
            target.map_or(FocusOverrideTarget::Block, FocusOverrideTarget::item),
        )
    })
}

/// The list isn't needed for a download of everything.
fn leave_hint(sizes: &Sizes) -> AnyElement {
    div()
        .text_size(px(sizes.small))
        .line_height(px(sizes.small * LINE_HEIGHT))
        .text_color(theme::text_secondary())
        .child(exact("You can go back and download all files."))
        .into_any_element()
}

/// The search field's text and what follows its changes.
pub(super) fn new_search(
    access: super::Access,
    cx: &mut Context<BigPicture>,
) -> (InputState, gpui::Subscription) {
    let search = InputState::new(cx);
    let changed = cx.subscribe(
        &search.text,
        move |root: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
            crate::services::analytics::searched("download_files", state.read(cx).as_str());
            access(root).files_search_changed(cx);
            cx.notify();
        },
    );
    (search, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_keeps_its_end() {
        let fits = |text: &str| text.chars().count() <= 30;
        assert_eq!(cut_middle("short name.bin", fits), "short name.bin");
        let cut = cut_middle(
            "A study of the armour with many notes, version 07.psd",
            fits,
        );
        assert_eq!(cut, "A study of the\u{2026}version 07.psd");
        assert!(fits(&cut));
        // no room at all still says something
        assert_eq!(
            cut_middle("0123456789abcdefghij", |_| false),
            "\u{2026}6789abcdefghij"
        );
    }

    #[test]
    fn only_a_windows_path_names_its_drive() {
        assert_eq!(drive_of("D:\\Games").as_deref(), Some("D:"));
        assert_eq!(drive_of("/home/games"), None);
        assert_eq!(drive_of("\u{e9}"), None);
    }

    #[test]
    fn held_bumpers_go_faster_through_a_long_list() {
        assert_eq!(page_rows(8, 24_000, 0), 8);
        assert_eq!(page_rows(8, 24_000, PAGES_BEFORE_FASTER), 8);
        assert_eq!(page_rows(8, 24_000, PAGES_BEFORE_FASTER + 1), 1200);
        assert_eq!(page_rows(8, 20, PAGES_BEFORE_FASTER + 1), 8);
    }

    fn step() -> FilesStep {
        let mut step = FilesStep::default();
        step.set_source(Some((Downloader::Torrent, "magnet:?x".into())));
        step.answered(Ok(torrent(&["Extras/Art/a.png", "Extras/b.txt", "c.bin"])));
        step
    }

    fn torrent(paths: &[&str]) -> TorrentFiles {
        TorrentFiles {
            name: String::new(),
            total_size: 0,
            archive_only: false,
            files: paths
                .iter()
                .enumerate()
                .map(|(index, path)| hydra_downloads::debrid::files::DebridFile {
                    index: index as i64,
                    path: path.to_string(),
                    size: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn a_closed_folder_stands_for_the_rows_in_it() {
        let mut step = step();
        let extras = step.picker.tree().root_folders()[0];
        let art = step.picker.tree().parent(RowId::File(0)).unwrap();
        assert_eq!(step.visible(RowId::File(0)), Some(RowId::Folder(art)));
        step.toggle_open(extras);
        assert_eq!(step.visible(RowId::File(0)), Some(RowId::Folder(extras)));
        assert_eq!(step.visible(RowId::File(2)), Some(RowId::File(2)));
    }

    #[test]
    fn another_download_option_starts_over() {
        let mut step = step();
        // too early: meant for what was there before the list
        step.toggle_all();
        assert_eq!(step.choice(), Choice::All);
        step.came = None;
        step.toggle_all();
        assert_eq!(step.choice(), Choice::Nothing);
        assert_eq!(step.for_start(), None);
        step.request = 7;
        step.set_source(None);
        assert_eq!(step.choice(), Choice::All);
        assert_ne!(step.request, 7);
    }

    #[test]
    fn one_file_has_nothing_to_choose() {
        let mut step = FilesStep::default();
        step.set_source(Some((Downloader::RealDebrid, "magnet:?x".into())));
        step.answered(Ok(torrent(&["a.zip"])));
        assert_eq!(step.status, Status::Single(Single::Archive));
        step.answered(Ok(torrent(&["a.iso"])));
        assert_eq!(step.status, Status::Single(Single::File));
        assert_eq!(step.choice(), Choice::All);
        step.answered(Ok(torrent(&[])));
        assert!(matches!(step.status, Status::Failed(_)));
    }
}
