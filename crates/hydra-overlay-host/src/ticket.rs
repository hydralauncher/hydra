use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::NonNull;

use hydra_overlay_protocol::{ModuleStamp, SessionId, TICKET_SIZE, TicketView, ticket_name};
use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, UnmapViewOfFile,
};
use windows::core::PCWSTR;

use crate::error::TicketError;
use crate::offsets::OffsetTable;

pub struct Ticket {
    pid: u32,
    _mapping: OwnedHandle,
    address: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl Ticket {
    pub fn publish(pid: u32, session: SessionId, table: &OffsetTable) -> Result<Self, TicketError> {
        let name = ticket_name(pid);
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                TICKET_SIZE as u32,
                PCWSTR(name.as_ptr()),
            )
        }
        .map_err(|source| TicketError::Windows {
            operation: "CreateFileMappingW",
            source,
        })?;
        let mapping = unsafe { OwnedHandle::from_raw_handle(mapping.0) };
        let address = unsafe {
            MapViewOfFile(
                HANDLE(mapping.as_raw_handle()),
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                TICKET_SIZE,
            )
        };
        let base =
            NonNull::new(address.Value.cast::<u8>()).ok_or_else(|| TicketError::Windows {
                operation: "MapViewOfFile",
                source: windows::core::Error::from_thread(),
            })?;
        let ticket = Self {
            pid,
            _mapping: mapping,
            address,
        };
        let view = unsafe { TicketView::new(base) };
        let current = view.is_ready()
            && view.pid() == pid
            && view.session_id() == session
            && view.entry_count() == table.entries().len();
        if !current {
            let modules: Vec<(&[u16], ModuleStamp)> = table
                .modules()
                .iter()
                .map(|module| (module.path.as_slice(), module.stamp))
                .collect();
            view.publish(pid, session, &modules, table.entries());
        }
        Ok(ticket)
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.address);
        }
    }
}

unsafe impl Send for Ticket {}
unsafe impl Sync for Ticket {}
