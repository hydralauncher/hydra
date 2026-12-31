//! Choosing which files of a torrent to download, without the UI: which
//! downloads offer it, reading the list, what is ticked, and what a start
//! gets. The desktop's torrent step and Big Picture's both use it.
//!
//! `HYDRA_DEV_TORRENT_FILES=<name>` (test mode only) answers with a made-up
//! list, see [`sample`]. A test run never reads a real one.

use std::collections::HashSet;

use gpui::App;
use hydra_core::repacks::Downloader;
use hydra_downloads::manager::TorrentFiles;
use serde_json::Value;

use super::torrent_tree::{File, Row, RowId, Sort, Tree, rows, update_ticks};
use crate::services::downloads;

/// Plain torrents' lists kept at most.
const MAX_CACHED_TORRENT_MANIFESTS: usize = 20;
/// What a service serves whole, as one file.
const ARCHIVE_EXTENSIONS: [&str; 3] = [".zip", ".rar", ".7z"];
/// The error for a list that couldn't be read.
pub const UNAVAILABLE: &str = "download_error_torrent_files_unavailable";

/// Whether the files of `uri` can be chosen: a torrent, or a magnet through
/// TorBox or Real-Debrid with an account.
pub fn can_choose(downloader: Downloader, uri: &str, preferences: &Value) -> bool {
    let token = |key: &str| {
        preferences
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|token| !token.is_empty())
    };
    uri.starts_with("magnet:")
        && match downloader {
            Downloader::Torrent => true,
            Downloader::TorBox => token("torBoxApiToken"),
            Downloader::RealDebrid => token("realDebridApiToken"),
            _ => false,
        }
}

/// Names the list of `magnet` through `downloader`.
pub fn key(downloader: Downloader, magnet: &str) -> String {
    format!("{}:{magnet}", downloader.number())
}

/// Reads the files of `magnet`. `Err` is an error key.
pub fn fetch(
    downloader: Downloader,
    magnet: String,
    done: impl FnOnce(Result<TorrentFiles, String>, &mut App) + Send + 'static,
) {
    let done = move |result: Result<TorrentFiles, String>, cx: &mut App| {
        done(result.map_err(error_key), cx)
    };
    if hydra_core::test_mode::block("torrent files") {
        crate::ui_thread::spawn("torrent-files-sample", sample::answer, done);
    } else if downloader == Downloader::Torrent {
        downloads::torrent_files(magnet, done);
    } else {
        downloads::debrid_files(magnet, downloader, done);
    }
}

fn error_key(error: String) -> String {
    if error.starts_with("download_error_") {
        error
    } else {
        UNAVAILABLE.to_string()
    }
}

/// The service serves the torrent as one archive: there is nothing to choose.
pub fn is_single_archive(downloader: Downloader, files: &TorrentFiles) -> bool {
    let one_archive = || {
        let [file] = files.files.as_slice() else {
            return false;
        };
        let path = file.path.to_lowercase();
        ARCHIVE_EXTENSIONS.iter().any(|e| path.ends_with(e))
    };
    downloader != Downloader::Torrent && (files.archive_only || one_archive())
}

/// Plain torrents' lists by key, oldest first.
#[derive(Default)]
pub struct Manifests(Vec<(String, TorrentFiles)>);

impl Manifests {
    pub fn get(&self, key: &str) -> Option<&TorrentFiles> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, f)| f)
    }

    /// Keeps a plain torrent's list. A service's may change any time.
    pub fn keep(&mut self, downloader: Downloader, key: &str, files: &TorrentFiles) {
        if downloader != Downloader::Torrent {
            return;
        }
        self.0.retain(|(k, _)| k != key);
        if self.0.len() >= MAX_CACHED_TORRENT_MANIFESTS {
            self.0.remove(0);
        }
        self.0.push((key.to_string(), files.clone()));
    }
}

/// What the ticks ask for. Read on every frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Nothing is ticked: no download can start.
    Nothing,
    /// Every file: a download without a selection. A torrent with one never
    /// seeds.
    All,
    Files {
        size: u64,
    },
}

/// The file indices a start is given, and their size.
pub type Selection = (Option<Vec<i64>>, Option<u64>);

/// A torrent's files, what is ticked and which folders are open.
#[derive(Default)]
pub struct Picker {
    files: Vec<File>,
    tree: Tree,
    selected: HashSet<i64>,
    selected_size: u64,
    total_size: u64,
    expanded: HashSet<usize>,
}

impl Picker {
    /// Every file ticked, the first level of folders open.
    pub fn new(files: &TorrentFiles) -> Self {
        let files: Vec<File> = files
            .files
            .iter()
            .map(|f| File {
                index: f.index,
                path: f.path.clone(),
                length: f.size,
            })
            .collect();
        let tree = Tree::build(&files);
        let mut picker = Picker {
            expanded: tree.root_folders().into_iter().collect(),
            total_size: files.iter().map(|f| f.length).sum(),
            files,
            tree,
            ..Picker::default()
        };
        picker.toggle_all();
        picker
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub fn selected_size(&self) -> u64 {
        self.selected_size
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn all_selected(&self) -> bool {
        !self.files.is_empty() && self.selected.len() == self.files.len()
    }

    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    pub fn choice(&self) -> Choice {
        if self.selected.is_empty() {
            return Choice::Nothing;
        }
        if self.all_selected() {
            return Choice::All;
        }
        Choice::Files {
            size: self.selected_size,
        }
    }

    /// The selection for a start. None when it can't start.
    pub fn for_start(&self) -> Option<Selection> {
        match self.choice() {
            Choice::Nothing => None,
            Choice::All => Some((None, None)),
            Choice::Files { size } => {
                let mut indices: Vec<i64> = self.selected.iter().copied().collect();
                indices.sort_unstable();
                Some((Some(indices), Some(size)))
            }
        }
    }

    fn selection_changed(&mut self) {
        self.selected_size = self
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.index))
            .map(|f| f.length)
            .sum();
    }

    /// Ticks every file, or none when all are ticked.
    pub fn toggle_all(&mut self) {
        if self.all_selected() {
            self.selected.clear();
        } else {
            self.selected = self.files.iter().map(|f| f.index).collect();
        }
        self.selection_changed();
    }

    /// Ticks a file, or everything in a folder. Takes the tick away when it
    /// is all ticked.
    pub fn toggle(&mut self, row: RowId) {
        match row {
            RowId::File(index) => {
                if !self.selected.remove(&index) {
                    self.selected.insert(index);
                }
            }
            RowId::Folder(id) => {
                let files = self.tree.folder_files(id);
                let deselect = files.iter().all(|i| self.selected.contains(i));
                for index in files {
                    if deselect {
                        self.selected.remove(index);
                    } else {
                        self.selected.insert(*index);
                    }
                }
            }
        }
        self.selection_changed();
    }

    /// Opens or closes a folder. Returns whether it is open now.
    pub fn toggle_open(&mut self, folder: usize) -> bool {
        let open = !self.expanded.remove(&folder);
        if open {
            self.expanded.insert(folder);
        }
        open
    }

    /// The visible rows (a search opens every folder).
    pub fn rows(&self, search: &str, sort: Sort) -> Vec<Row> {
        rows(&self.tree, &self.selected, &self.expanded, search, sort)
    }

    /// Brings the ticks of [`Picker::rows`] up to date after a toggle.
    pub fn update_ticks(&self, rows: &mut [Row]) {
        update_ticks(rows, &self.tree, &self.selected);
    }
}

/// Made-up lists for the test runs.
mod sample {
    use std::time::Duration;

    use hydra_downloads::debrid::files::DebridFile;
    use hydra_downloads::manager::TorrentFiles;

    const MB: u64 = 1024 * 1024;
    /// How long "slow" and the failures take to answer.
    const SLOW_ANSWER: Duration = Duration::from_millis(6000);
    const FAILURE_ANSWER: Duration = Duration::from_millis(400);
    /// "huge" is every folder open at once; "limit" is as many files as the
    /// engine lists.
    const HUGE_FOLDERS: usize = 240;
    const LIMIT_FOLDERS: usize = 1000;
    const FILES_PER_FOLDER: usize = 100;
    /// Spreads the made-up sizes.
    const SIZE_STEP: usize = 37;
    const SIZE_RANGE: usize = 211;

    /// `HYDRA_DEV_TORRENT_FILES=<small|large|huge|limit|file|archive|empty|slow|fail|timeout|many>`
    pub fn answer() -> Result<TorrentFiles, String> {
        let name = std::env::var("HYDRA_DEV_TORRENT_FILES").unwrap_or_default();
        let files = match name.as_str() {
            "small" | "slow" => small(),
            "large" => large(),
            "huge" => folders(HUGE_FOLDERS),
            "limit" => folders(LIMIT_FOLDERS),
            "file" => vec![("game.iso".to_string(), 4300 * MB)],
            "archive" => vec![("game.zip".to_string(), 4300 * MB)],
            "empty" => Vec::new(),
            error => {
                std::thread::sleep(FAILURE_ANSWER);
                return Err(match error {
                    "timeout" => "download_error_torrent_metadata_timeout",
                    "many" => "download_error_torrent_too_many_files",
                    _ => super::UNAVAILABLE,
                }
                .to_string());
            }
        };
        if name == "slow" {
            std::thread::sleep(SLOW_ANSWER);
        }
        let files: Vec<DebridFile> = files
            .into_iter()
            .enumerate()
            .map(|(index, (path, size))| DebridFile {
                index: index as i64,
                path,
                size,
            })
            .collect();
        Ok(TorrentFiles {
            name: name.clone(),
            total_size: files.iter().map(|f| f.size).sum(),
            archive_only: name == "archive",
            files,
        })
    }

    fn small() -> Vec<(String, u64)> {
        [
            ("setup.exe", 6 * MB),
            ("setup-1.bin", 8100 * MB),
            ("setup-2.bin", 2300 * MB),
            ("setup-english.bin", 310 * MB),
            ("setup-french.bin", 322 * MB),
            ("setup-german.bin", 318 * MB),
            ("setup-optional-videos.bin", 1900 * MB),
            ("checksums.md5", 2048),
            ("Read me.txt", 4096),
            ("Extras/Soundtrack/01 No Escape.flac", 31 * MB),
            ("Extras/Soundtrack/02 The House of Hades.flac", 44 * MB),
            ("Extras/Soundtrack/03 Out of Tartarus.flac", 28 * MB),
            ("Extras/Artbook/Artbook.pdf", 210 * MB),
            ("Extras/Artbook/Wallpapers.zip", 96 * MB),
        ]
        .map(|(path, size)| (path.to_string(), size))
        .to_vec()
    }

    /// Hundreds of files, deep folders and long names.
    fn large() -> Vec<(String, u64)> {
        let mut files = vec![
            ("bin/game.exe".to_string(), 88 * MB),
            ("data/base.pak".to_string(), 9200 * MB),
            ("data/base-2.pak".to_string(), 4100 * MB),
        ];
        for language in ["English", "French", "German", "Italian", "Japanese"] {
            for part in 1..=20 {
                files.push((
                    format!("data/Voices/{language}/chapter-{part:02}.vo"),
                    (40 + part) * MB,
                ));
            }
        }
        for page in 1..=120 {
            files.push((
                format!("Extras/Artbook/Pages in full size/page-{page:03}.png"),
                (12 + page % 7) * MB,
            ));
        }
        for sheet in 1..=9 {
            files.push((
                format!(
                    "Extras/Artbook/Sources/Chapter 3/Characters/Drafts/Second round/Large sheets/The Judge, armour study with notes on every plate and strap, version {sheet:02} final.psd"
                ),
                (150 + sheet) * MB,
            ));
        }
        files
    }

    fn folders(count: usize) -> Vec<(String, u64)> {
        (0..count)
            .flat_map(|folder| {
                (0..FILES_PER_FOLDER).map(move |file| {
                    let size = (folder * FILES_PER_FOLDER + file) * SIZE_STEP % SIZE_RANGE + 1;
                    (
                        format!("Textures {folder:04}/texture-{file:03}.dds"),
                        size as u64 * MB / 100,
                    )
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use hydra_downloads::debrid::files::DebridFile;
    use serde_json::json;

    use super::*;

    fn torrent(files: &[(&str, u64)]) -> TorrentFiles {
        TorrentFiles {
            name: "game".into(),
            total_size: files.iter().map(|f| f.1).sum(),
            archive_only: false,
            files: files
                .iter()
                .enumerate()
                .map(|(index, (path, size))| DebridFile {
                    index: index as i64,
                    path: path.to_string(),
                    size: *size,
                })
                .collect(),
        }
    }

    fn game() -> Picker {
        Picker::new(&torrent(&[
            ("setup.exe", 5),
            ("Extras/Artbook/pages.pdf", 30),
            ("Extras/Artbook/cover.png", 10),
            ("Extras/music.flac", 20),
        ]))
    }

    #[test]
    fn every_file_ticked_is_a_download_without_a_selection() {
        let mut picker = game();
        assert_eq!(picker.choice(), Choice::All);
        assert_eq!(picker.for_start(), Some((None, None)));
        // unticked and ticked again, one by one
        for index in [2, 0] {
            picker.toggle(RowId::File(index));
        }
        assert_eq!(picker.for_start(), Some((Some(vec![1, 3]), Some(50))));
        for index in [0, 2] {
            picker.toggle(RowId::File(index));
        }
        assert_eq!(picker.choice(), Choice::All);
    }

    #[test]
    fn nothing_ticked_starts_nothing() {
        let mut picker = game();
        picker.toggle_all();
        assert_eq!(picker.choice(), Choice::Nothing);
        assert_eq!(picker.for_start(), None);
        assert_eq!(picker.selected_size(), 0);
        assert_eq!(Picker::default().choice(), Choice::Nothing);
    }

    #[test]
    fn a_folder_ticks_all_its_files() {
        let mut picker = game();
        let extras = picker.tree().root_folders()[0];
        picker.toggle(RowId::File(3));
        // partly ticked: the press ticks the rest
        picker.toggle(RowId::Folder(extras));
        assert_eq!(picker.choice(), Choice::All);
        picker.toggle(RowId::Folder(extras));
        assert_eq!(picker.choice(), Choice::Files { size: 5 });
        assert_eq!(picker.for_start(), Some((Some(vec![0]), Some(5))));
    }

    #[test]
    fn ticks_update_in_place_as_new_rows_would() {
        let mut picker = game();
        let mut rows = picker.rows("", Sort::LARGEST);
        picker.toggle(RowId::File(1));
        picker.update_ticks(&mut rows);
        assert_eq!(rows, picker.rows("", Sort::LARGEST));
    }

    #[test]
    fn only_torrents_and_services_with_an_account_offer_the_choice() {
        let none = json!({});
        let account = json!({ "torBoxApiToken": "x", "realDebridApiToken": "" });
        assert!(can_choose(Downloader::Torrent, "magnet:?x", &none));
        assert!(!can_choose(Downloader::TorBox, "magnet:?x", &none));
        assert!(can_choose(Downloader::TorBox, "magnet:?x", &account));
        assert!(!can_choose(Downloader::RealDebrid, "magnet:?x", &account));
        assert!(!can_choose(Downloader::TorBox, "https://x", &account));
        assert!(!can_choose(Downloader::Gofile, "magnet:?x", &account));
    }

    #[test]
    fn one_archive_of_a_service_has_nothing_to_choose() {
        let zip = torrent(&[("Game.ZIP", 1)]);
        assert!(is_single_archive(Downloader::RealDebrid, &zip));
        assert!(!is_single_archive(Downloader::Torrent, &zip));
        assert!(!is_single_archive(
            Downloader::TorBox,
            &torrent(&[("a.zip", 1), ("b.zip", 1)])
        ));
    }

    #[test]
    fn the_oldest_list_leaves_a_full_cache() {
        let mut manifests = Manifests::default();
        let files = torrent(&[("a", 1)]);
        for n in 0..=MAX_CACHED_TORRENT_MANIFESTS {
            manifests.keep(Downloader::Torrent, &n.to_string(), &files);
        }
        manifests.keep(Downloader::TorBox, "service", &files);
        assert!(manifests.get("0").is_none());
        assert!(manifests.get("1").is_some());
        assert!(manifests.get("service").is_none());
    }
}
