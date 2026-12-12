//! The folder reads the emulator save scanners (shadPS4's and RPCS3's)
//! share: a folder's entries with their types, and every plain file below
//! a folder.
//!
//! A listing fails as a whole when the folder or one of its entries can't
//! be read, and the scanners then mark the location's coverage incomplete:
//! an entry or entry type that can't be read makes the whole listing
//! unreadable, never silently shorter, so a save that couldn't be seen is
//! never taken for a deleted one.

use std::fs;
use std::path::{Path, PathBuf};

/// The folder's entries with their types, sorted by name; None when the
/// folder, one of its entries or an entry's type can't be read.
pub(crate) fn read_dir_typed(dir: &Path) -> Option<Vec<(String, fs::FileType)>> {
    let mut list = Vec::new();
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let kind = entry.file_type().ok()?;
        list.push((entry.file_name().to_string_lossy().into_owned(), kind));
    }
    list.sort_by(|a, b| a.0.cmp(&b.0));
    Some(list)
}

/// Every plain file below `root`. A link, or a folder whose listing can't be
/// read in full, makes it incomplete.
pub(crate) fn list_safe_files(root: &Path) -> (Vec<PathBuf>, bool) {
    let mut files = Vec::new();
    let mut complete = true;
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        let listing: Option<Vec<(PathBuf, fs::FileType)>> =
            fs::read_dir(&current).ok().and_then(|entries| {
                entries
                    .map(|entry| {
                        let entry = entry.ok()?;
                        Some((entry.path(), entry.file_type().ok()?))
                    })
                    .collect()
            });
        let Some(listing) = listing else {
            complete = false;
            continue;
        };
        for (path, kind) in listing {
            if kind.is_symlink() {
                complete = false;
            } else if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                files.push(path);
            }
        }
    }
    (files, complete)
}
