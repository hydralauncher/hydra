use std::ffi::CStr;
use std::io;
use std::os::fd::{FromRawFd, OwnedFd};
use std::ptr::NonNull;

use hydra_overlay_protocol::{POSIX_NAME_CAPACITY, SessionId, posix_session_name};

use super::ChannelError;

pub(super) struct Mapping {
    descriptor: OwnedFd,
    mutex: std::sync::Mutex<()>,
    base: NonNull<u8>,
    size: usize,
    name: [u8; POSIX_NAME_CAPACITY],
}

impl Mapping {
    pub(super) fn open_or_create(id: SessionId, size: usize) -> Result<Self, ChannelError> {
        let name = posix_session_name(unsafe { libc::getuid() }, id);
        let path = CStr::from_bytes_until_nul(&name)
            .map_err(|_| ChannelError::os("shm_open")(io::ErrorKind::InvalidInput.into()))?;
        let descriptor = unsafe {
            libc::shm_open(
                path.as_ptr(),
                libc::O_CREAT | libc::O_RDWR | libc::O_CLOEXEC,
                0o600,
            )
        };
        if descriptor < 0 {
            return Err(ChannelError::last_os("shm_open"));
        }
        let descriptor = unsafe { OwnedFd::from_raw_fd(descriptor) };
        let raw = std::os::fd::AsRawFd::as_raw_fd(&descriptor);
        if unsafe { libc::ftruncate(raw, size as libc::off_t) } != 0 {
            return Err(ChannelError::last_os("ftruncate"));
        }
        let address = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                raw,
                0,
            )
        };
        if address == libc::MAP_FAILED {
            return Err(ChannelError::last_os("mmap"));
        }
        let base =
            NonNull::new(address.cast::<u8>()).ok_or_else(|| ChannelError::last_os("mmap"))?;
        Ok(Self {
            descriptor,
            mutex: std::sync::Mutex::new(()),
            base,
            size,
            name,
        })
    }

    pub(super) fn lock(&self) -> Result<Guard<'_>, ChannelError> {
        use std::os::fd::AsRawFd;
        let local = self.mutex.lock().unwrap_or_else(|e| e.into_inner());
        if unsafe { libc::flock(self.descriptor.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(ChannelError::last_os("flock"));
        }
        Ok(Guard {
            mapping: self,
            _local: local,
        })
    }

    pub(super) fn base(&self) -> NonNull<u8> {
        self.base
    }

    pub(super) fn discard(&self) {
        if let Ok(path) = CStr::from_bytes_until_nul(&self.name) {
            unsafe {
                libc::shm_unlink(path.as_ptr());
            }
        }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.base.as_ptr().cast(), self.size);
        }
    }
}

unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

pub(super) struct Guard<'a> {
    mapping: &'a Mapping,
    _local: std::sync::MutexGuard<'a, ()>,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        use std::os::fd::AsRawFd;
        unsafe {
            libc::flock(self.mapping.descriptor.as_raw_fd(), libc::LOCK_UN);
        }
    }
}
