//! rfd's FileDialog, one at a time. rfd's dialogs run on a worker and
//! aren't modal to the main window, so a second click on "Explore..." could
//! open a second picker; a pick while another dialog is up returns nothing.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static OPEN: AtomicBool = AtomicBool::new(false);

struct Open;

impl Open {
    fn acquire() -> Option<Self> {
        OPEN.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Open)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        OPEN.store(false, Ordering::SeqCst);
    }
}

pub struct FileDialog(rfd::FileDialog);

impl FileDialog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(rfd::FileDialog::new())
    }

    pub fn set_directory<P: AsRef<Path>>(self, path: P) -> Self {
        Self(self.0.set_directory(path))
    }

    pub fn add_filter(self, name: impl Into<String>, extensions: &[impl ToString]) -> Self {
        Self(self.0.add_filter(name, extensions))
    }

    pub fn set_title(self, title: impl Into<String>) -> Self {
        Self(self.0.set_title(title))
    }

    pub fn set_file_name(self, name: impl Into<String>) -> Self {
        Self(self.0.set_file_name(name))
    }

    pub fn pick_file(self) -> Option<PathBuf> {
        let _open = Open::acquire()?;
        self.0.pick_file()
    }

    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        let _open = Open::acquire()?;
        self.0.pick_files()
    }

    pub fn pick_folder(self) -> Option<PathBuf> {
        let _open = Open::acquire()?;
        self.0.pick_folder()
    }

    pub fn pick_folders(self) -> Option<Vec<PathBuf>> {
        let _open = Open::acquire()?;
        self.0.pick_folders()
    }

    pub fn save_file(self) -> Option<PathBuf> {
        let _open = Open::acquire()?;
        self.0.save_file()
    }
}
