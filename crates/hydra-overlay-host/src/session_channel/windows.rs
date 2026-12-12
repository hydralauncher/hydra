use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::NonNull;

use hydra_overlay_protocol::{SessionId, session_name};
use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, UnmapViewOfFile,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::PCWSTR;

use super::ChannelError;

pub(super) struct Mapping {
    _handle: OwnedHandle,
    mutex: OwnedHandle,
    address: MEMORY_MAPPED_VIEW_ADDRESS,
    base: NonNull<u8>,
}

impl Mapping {
    pub(super) fn open_or_create(id: SessionId, size: usize) -> Result<Self, ChannelError> {
        let mutex_name: Vec<u16> = format!("Local\\HydraOverlayWriter-{:016x}\0", id.0)
            .encode_utf16()
            .collect();
        let mutex = unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }
            .map_err(|_| ChannelError::last_os("CreateMutexW"))?;
        let mutex = unsafe { OwnedHandle::from_raw_handle(mutex.0) };
        let name = session_name(id);
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                (size as u64 >> 32) as u32,
                size as u32,
                PCWSTR(name.as_ptr()),
            )
        }
        .map_err(|_| ChannelError::last_os("CreateFileMappingW"))?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        let address = unsafe {
            MapViewOfFile(
                HANDLE(handle.as_raw_handle()),
                FILE_MAP_ALL_ACCESS,
                0,
                0,
                size,
            )
        };
        let base = NonNull::new(address.Value.cast::<u8>())
            .ok_or_else(|| ChannelError::last_os("MapViewOfFile"))?;
        Ok(Self {
            _handle: handle,
            mutex,
            address,
            base,
        })
    }

    pub(super) fn lock(&self) -> Result<Guard<'_>, ChannelError> {
        let result = unsafe { WaitForSingleObject(HANDLE(self.mutex.as_raw_handle()), 100) };
        if result != WAIT_OBJECT_0 && result != WAIT_ABANDONED {
            return Err(ChannelError::last_os("WaitForSingleObject"));
        }
        Ok(Guard(self, std::marker::PhantomData))
    }

    pub(super) fn base(&self) -> NonNull<u8> {
        self.base
    }

    pub(super) fn discard(&self) {}
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.address);
        }
    }
}

unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

pub(super) struct Guard<'a>(&'a Mapping, std::marker::PhantomData<std::rc::Rc<()>>);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(HANDLE(self.0.mutex.as_raw_handle()));
        }
    }
}
