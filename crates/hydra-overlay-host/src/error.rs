use std::io;
use std::path::PathBuf;

use crate::staging::StagingError;

#[derive(Debug, thiserror::Error)]
pub enum InjectError {
    #[error("the process denied access, it runs with higher privileges")]
    Denied,
    #[error("the process has a different architecture than Hydra")]
    Unsupported,
    #[error("the process has not finished starting")]
    NotReady,
    #[error("the process refused to load the overlay library")]
    LoadRefused,
    #[error("the overlay library is missing: {0}")]
    LibraryMissing(PathBuf),
    #[error("{0}")]
    Staging(#[from] StagingError),
    #[error("could not start the process: {0}")]
    Spawn(#[source] io::Error),
    #[error("{operation} failed: {source}")]
    Windows {
        operation: &'static str,
        #[source]
        source: windows::core::Error,
    },
}

impl InjectError {
    pub(crate) fn windows(operation: &'static str) -> impl FnOnce(windows::core::Error) -> Self {
        move |source| {
            if source.code() == windows::Win32::Foundation::E_ACCESSDENIED {
                Self::Denied
            } else {
                Self::Windows { operation, source }
            }
        }
    }

    pub(crate) fn last_os_error(operation: &'static str) -> Self {
        Self::windows(operation)(windows::core::Error::from_thread())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TicketError {
    #[error("{operation} failed: {source}")]
    Windows {
        operation: &'static str,
        #[source]
        source: windows::core::Error,
    },
}
