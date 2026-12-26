use std::path::Path;

#[cfg(any(windows, target_os = "linux"))]
mod platform {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    #[derive(Debug)]
    pub enum Note {
        Path(PathBuf),
        List(PathBuf),
        Tree { root: PathBuf, name: &'static str },
    }

    impl Note {
        pub fn is_tree(&self) -> bool {
            matches!(self, Note::Tree { .. })
        }
    }

    thread_local! {
        static NOTES: RefCell<Option<Vec<Note>>> = const { RefCell::new(None) };
    }

    pub fn record<R>(look: impl FnOnce() -> R) -> (R, Vec<Note>) {
        let outer = NOTES.replace(Some(Vec::new()));
        let result = look();
        (result, NOTES.replace(outer).unwrap_or_default())
    }

    pub fn is_recording() -> bool {
        NOTES.with_borrow(Option::is_some)
    }

    fn push(note: impl FnOnce() -> Note) {
        NOTES.with_borrow_mut(|notes| {
            if let Some(notes) = notes {
                notes.push(note());
            }
        });
    }

    pub fn path(path: &Path) {
        push(|| Note::Path(path.to_path_buf()));
    }

    pub fn list(path: &Path) {
        push(|| Note::List(path.to_path_buf()));
    }

    pub fn tree(root: &Path, name: &'static str) {
        push(|| Note::Tree {
            root: root.to_path_buf(),
            name,
        });
    }
}

#[cfg(any(windows, target_os = "linux"))]
pub use platform::*;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn path(_path: &Path) {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn list(_path: &Path) {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn tree(_root: &Path, _name: &'static str) {}

pub fn metadata(path: &Path) -> std::io::Result<std::fs::Metadata> {
    self::path(path);
    std::fs::metadata(path)
}

pub fn symlink_metadata(path: &Path) -> std::io::Result<std::fs::Metadata> {
    self::path(path);
    std::fs::symlink_metadata(path)
}

pub fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    self::path(path);
    std::fs::read(path)
}

pub fn read_dir(path: &Path) -> std::io::Result<std::fs::ReadDir> {
    self::list(path);
    std::fs::read_dir(path)
}
