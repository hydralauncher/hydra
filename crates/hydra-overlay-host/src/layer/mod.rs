mod manifest;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io;
use std::path::{Path, PathBuf};

use crate::staging::{StagingError, VULKAN_LIBRARY, stage};

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, thiserror::Error)]
pub enum LayerError {
    #[error("{0}")]
    Staging(#[from] StagingError),
    #[error("{operation} failed: {source}")]
    Io {
        operation: &'static str,
        #[source]
        source: io::Error,
    },
}

impl LayerError {
    pub(crate) fn io(operation: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Io { operation, source }
    }
}

pub(crate) struct Entry {
    pub(crate) file_name: &'static str,
    pub(crate) contents: String,
    pub(crate) wanted: bool,
}

pub fn sync(steam_ids: &[String]) -> Result<(), LayerError> {
    let library = match stage(VULKAN_LIBRARY) {
        Ok(library) => library,
        Err(error) => {
            platform::deactivate()?;
            return Err(error.into());
        }
    };
    let entries = [Entry {
        file_name: manifest::FILE,
        contents: manifest::render(&library, steam_ids),
        wanted: true,
    }];
    let folder = library.parent().map(Path::to_path_buf).unwrap_or_default();
    platform::apply(&folder, &entries)
}

pub(crate) fn write_if_changed(path: &Path, contents: &[u8]) -> Result<(), LayerError> {
    if std::fs::read(path).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(LayerError::io("create the layer folder"))?;
    }
    let mut partial: PathBuf = path.into();
    partial.as_mut_os_string().push(".partial");
    std::fs::write(&partial, contents).map_err(LayerError::io("write the layer manifest"))?;
    std::fs::rename(&partial, path).map_err(LayerError::io("replace the layer manifest"))
}
