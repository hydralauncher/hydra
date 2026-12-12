use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hydra_overlay_protocol::{ROOTS_EXTENSION, ROOTS_FOLDER, SessionId};

#[derive(Debug, thiserror::Error)]
pub enum RootsError {
    #[error("the runtime folder is unknown")]
    NoRuntimeFolder,
    #[error("{operation} failed: {source}")]
    Io {
        operation: &'static str,
        #[source]
        source: io::Error,
    },
}

impl RootsError {
    fn io(operation: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Io { operation, source }
    }
}

fn folder() -> Result<PathBuf, RootsError> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join(ROOTS_FOLDER))
        .ok_or(RootsError::NoRuntimeFolder)
}

fn file_name(id: SessionId) -> String {
    let hex = id.hex();
    format!("{}.{ROOTS_EXTENSION}", String::from_utf8_lossy(&hex))
}

pub fn publish_roots(id: SessionId, roots: &[PathBuf]) -> Result<(), RootsError> {
    let folder = folder()?;
    fs::create_dir_all(&folder).map_err(RootsError::io("create the roots folder"))?;
    let contents: String = roots
        .iter()
        .map(|root| format!("{}\n", root.to_string_lossy()))
        .collect();
    let path = folder.join(file_name(id));
    if fs::read_to_string(&path).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    let partial = folder.join(format!("{}.partial", file_name(id)));
    fs::write(&partial, contents).map_err(RootsError::io("write the session roots"))?;
    fs::rename(&partial, &path).map_err(RootsError::io("replace the session roots"))
}

pub fn withdraw_roots(id: SessionId) {
    if let Ok(folder) = folder() {
        let _ = fs::remove_file(folder.join(file_name(id)));
    }
}

pub fn sweep_roots(keep: &[SessionId]) {
    let Ok(folder) = folder() else {
        return;
    };
    let Ok(entries) = fs::read_dir(&folder) else {
        return;
    };
    let kept: Vec<String> = keep.iter().map(|id| file_name(*id)).collect();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !kept.contains(&name) && Path::new(&name).extension().is_some() {
            let _ = fs::remove_file(entry.path());
        }
    }
}
