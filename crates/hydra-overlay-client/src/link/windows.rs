use std::ptr::NonNull;

use hydra_overlay_protocol::{
    MAPPING_SIZE, SessionId, SessionView, TICKET_SIZE, TicketView, session_name, ticket_name,
};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Memory::{
    FILE_MAP_ALL_ACCESS, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    OpenFileMappingW, UnmapViewOfFile,
};

pub(super) fn roots() -> Vec<SessionId> {
    Vec::new()
}

pub(super) fn ticket() -> Option<SessionId> {
    let pid = std::process::id();
    let name = ticket_name(pid);
    let handle = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let address = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, TICKET_SIZE) };
    unsafe {
        CloseHandle(handle);
    }
    let base = NonNull::new(address.Value.cast::<u8>())?;
    let view = unsafe { TicketView::new(base) };
    let session = (view.is_ready() && view.pid() == pid).then(|| view.session_id());
    unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
            Value: base.as_ptr().cast(),
        });
    }
    session
}

pub(super) fn open_session(id: SessionId) -> Option<super::Mapping> {
    let name = session_name(id);
    let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let address = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, MAPPING_SIZE) };
    unsafe {
        CloseHandle(handle);
    }
    let base = NonNull::new(address.Value.cast::<u8>())?;
    match unsafe { SessionView::attach(base) } {
        Ok(view) => Some(super::Mapping {
            view,
            address: base.as_ptr() as usize,
        }),
        Err(_) => {
            unsafe {
                UnmapViewOfFile(address);
            }
            None
        }
    }
}

pub(super) fn unmap(address: usize) {
    unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
            Value: address as *mut _,
        });
    }
}
