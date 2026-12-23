mod manifest;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io;
use std::path::{Path, PathBuf};

use crate::staging::{StagingError, stage};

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

pub(crate) struct Registration {
    #[cfg(windows)]
    pub(crate) library_folder: PathBuf,
    pub(crate) contents: String,
}

pub(crate) struct Entry {
    pub(crate) file_name: &'static str,
    pub(crate) wanted: Option<Registration>,
}

fn entry(flavor: &manifest::Flavor, steam_ids: &[String]) -> Result<Entry, StagingError> {
    let library = stage(flavor.library)?;
    Ok(Entry {
        file_name: flavor.file,
        wanted: Some(Registration {
            contents: manifest::render(flavor, &library, steam_ids),
            #[cfg(windows)]
            library_folder: library.parent().map(Path::to_path_buf).unwrap_or_default(),
        }),
    })
}

pub fn sync(steam_ids: &[String]) -> Result<Option<StagingError>, LayerError> {
    let x64 = match entry(&manifest::X64, steam_ids) {
        Ok(entry) => entry,
        Err(error) => {
            platform::deactivate()?;
            return Err(error.into());
        }
    };
    let (x86, skipped) = match entry(&manifest::X86, steam_ids) {
        Ok(entry) => (entry, None),
        Err(error) => (
            Entry {
                file_name: manifest::X86.file,
                wanted: None,
            },
            Some(error),
        ),
    };
    platform::apply(&[x64, x86])?;
    Ok(skipped)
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
