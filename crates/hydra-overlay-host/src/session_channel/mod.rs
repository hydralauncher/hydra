#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io;

use hydra_overlay_protocol::{MAPPING_SIZE, SessionId, SessionView, ViewError};

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, thiserror::Error)]
pub enum ChannelError {
    #[error("{operation} failed: {source}")]
    Os {
        operation: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("the shared memory of the session was rejected: {0:?}")]
    View(ViewError),
}

impl ChannelError {
    pub(crate) fn os(operation: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| Self::Os { operation, source }
    }

    pub(crate) fn last_os(operation: &'static str) -> Self {
        Self::os(operation)(io::Error::last_os_error())
    }
}

pub struct SessionChannel {
    id: SessionId,
    mapping: platform::Mapping,
    view: SessionView,
    scratch: std::sync::Mutex<Vec<u8>>,
}

impl SessionChannel {
    pub fn open_or_create(id: SessionId) -> Result<Self, ChannelError> {
        let mapping = platform::Mapping::open_or_create(id, MAPPING_SIZE)?;
        let guard = mapping.lock()?;
        let base = mapping.base();
        let view = if SessionView::is_initialized(base) {
            unsafe { SessionView::attach(base) }.map_err(ChannelError::View)?
        } else {
            unsafe { SessionView::create(base) }
        };
        let host = std::process::id();
        if view.host_pid() != host {
            view.set_visible(false);
            view.set_host_pid(host);
        }
        view.beat();
        drop(guard);
        Ok(Self {
            id,
            mapping,
            view,
            scratch: std::sync::Mutex::new(Vec::new()),
        })
    }

    pub fn id(&self) -> SessionId {
        self.id
    }

    pub fn view(&self) -> &SessionView {
        &self.view
    }

    pub fn write_frame(
        &self,
        width: u32,
        height: u32,
        placement: crate::protocol::Placement,
        fill: impl FnOnce(&mut [u8]),
    ) -> Result<(), ChannelError> {
        let mut scratch = self.scratch.lock().unwrap_or_else(|e| e.into_inner());
        let length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .filter(|_| {
                width > 0
                    && height > 0
                    && width <= hydra_overlay_protocol::MAX_FRAME_WIDTH
                    && height <= hydra_overlay_protocol::MAX_FRAME_HEIGHT
            })
            .ok_or(ChannelError::View(ViewError::FrameSize { width, height }))?;
        scratch.resize(length, 0);
        fill(&mut scratch);
        let _guard = self.mapping.lock()?;
        unsafe { self.view.write_frame(width, height, placement, &scratch) }
            .map_err(ChannelError::View)
    }

    pub fn discard(&self) {
        self.mapping.discard();
    }
}
