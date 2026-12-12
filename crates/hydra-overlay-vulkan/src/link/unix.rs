use std::ffi::{CStr, c_char};
use std::fs;
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::ptr::{self, NonNull};

use hydra_overlay_protocol::{
    MAPPING_SIZE, ROOTS_EXTENSION, ROOTS_FOLDER, SessionId, SessionView, posix_session_name,
};

pub(super) fn ticket() -> Option<SessionId> {
    None
}

pub(super) fn open_session(id: SessionId) -> Option<super::Mapping> {
    let name = posix_session_name(unsafe { libc::getuid() }, id);
    let path = CStr::from_bytes_until_nul(&name).ok()?;
    let descriptor = unsafe { libc::shm_open(path.as_ptr().cast::<c_char>(), libc::O_RDWR, 0) };
    if descriptor < 0 {
        return None;
    }
    let base = map(descriptor);
    unsafe {
        libc::close(descriptor);
    }
    let base = base?;
    match unsafe { SessionView::attach(base) } {
        Ok(view) => Some(super::Mapping {
            view,
            address: base.as_ptr() as usize,
        }),
        Err(_) => {
            unsafe {
                libc::munmap(base.as_ptr().cast(), MAPPING_SIZE);
            }
            None
        }
    }
}

fn map(descriptor: libc::c_int) -> Option<NonNull<u8>> {
    let mut status = MaybeUninit::<libc::stat>::uninit();
    if unsafe { libc::fstat(descriptor, status.as_mut_ptr()) } != 0 {
        return None;
    }
    if (unsafe { status.assume_init() }.st_size as usize) < MAPPING_SIZE {
        return None;
    }
    let address = unsafe {
        libc::mmap(
            ptr::null_mut(),
            MAPPING_SIZE,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            descriptor,
            0,
        )
    };
    if address == libc::MAP_FAILED {
        return None;
    }
    NonNull::new(address.cast::<u8>())
}

fn host_path(argument: &str) -> PathBuf {
    match argument
        .strip_prefix("Z:")
        .or_else(|| argument.strip_prefix("z:"))
    {
        Some(rest) if rest.starts_with('\\') || rest.starts_with('/') => {
            PathBuf::from(rest.replace('\\', "/"))
        }
        _ => PathBuf::from(argument),
    }
}

fn evidence() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(cwd) = fs::read_link("/proc/self/cwd") {
        paths.push(cwd);
    }
    if let Ok(command) = fs::read("/proc/self/cmdline") {
        paths.extend(
            command
                .split(|byte| *byte == 0)
                .filter_map(|argument| std::str::from_utf8(argument).ok())
                .map(host_path)
                .filter(|path| path.is_absolute()),
        );
    }
    paths
}

pub(super) fn roots() -> Vec<SessionId> {
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return Vec::new();
    };
    let folder = Path::new(&runtime).join(ROOTS_FOLDER);
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let evidence = evidence();
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()?.to_str()? != ROOTS_EXTENSION {
                return None;
            }
            let id = SessionId::from_hex(path.file_stem()?.to_str()?)?;
            let contents = fs::read_to_string(&path).ok()?;
            contents
                .lines()
                .map(Path::new)
                .any(|root| evidence.iter().any(|path| path.starts_with(root)))
                .then_some(id)
        })
        .collect()
}

pub(super) fn unmap(address: usize) {
    unsafe {
        libc::munmap(address as *mut _, MAPPING_SIZE);
    }
}
