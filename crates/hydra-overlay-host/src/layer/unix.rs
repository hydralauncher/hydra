use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{Entry, LayerError};
use crate::staging::data_home;

fn loader_folder() -> Result<PathBuf, LayerError> {
    Ok(data_home()?.join("vulkan").join("implicit_layer.d"))
}

pub(super) fn apply(_library_folder: &Path, entries: &[Entry]) -> Result<(), LayerError> {
    let folder = loader_folder()?;
    for entry in entries {
        let path = folder.join(entry.file_name);
        if entry.wanted {
            super::write_if_changed(&path, entry.contents.as_bytes())?;
        } else if let Err(error) = fs::remove_file(&path)
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(LayerError::io("remove the layer manifest")(error));
        }
    }
    Ok(())
}

pub(super) fn deactivate() -> Result<(), LayerError> {
    let path = loader_folder()?.join(super::manifest::FILE);
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(LayerError::io("remove the layer manifest")(error)),
    }
}
