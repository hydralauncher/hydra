use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, GetExitCodeThread, PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_WRITE, QueueUserAPC, WaitForSingleObject,
};
use windows::core::{s, w};

use crate::error::InjectError;
use crate::probe::{ProcessHandle, ensure_same_architecture};

type LoadLibraryRoutine = unsafe extern "system" fn() -> isize;

fn load_library_address() -> Result<LoadLibraryRoutine, InjectError> {
    let kernel32 = unsafe { GetModuleHandleW(w!("kernel32.dll")) }
        .map_err(InjectError::windows("GetModuleHandleW"))?;
    unsafe { GetProcAddress(kernel32, s!("LoadLibraryW")) }
        .ok_or_else(|| InjectError::last_os_error("GetProcAddress"))
}

fn write_library_path(process: HANDLE, library: &Path) -> Result<*mut c_void, InjectError> {
    let path: Vec<u16> = library
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let size = path.len() * size_of::<u16>();
    let remote = unsafe {
        VirtualAllocEx(
            process,
            None,
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if remote.is_null() {
        return Err(InjectError::last_os_error("VirtualAllocEx"));
    }
    let written =
        unsafe { WriteProcessMemory(process, remote, path.as_ptr().cast::<c_void>(), size, None) }
            .map_err(InjectError::windows("WriteProcessMemory"));
    match written {
        Ok(()) => Ok(remote),
        Err(error) => {
            free_remote(process, remote);
            Err(error)
        }
    }
}

fn free_remote(process: HANDLE, remote: *mut c_void) {
    unsafe {
        let _ = VirtualFreeEx(process, remote, 0, MEM_RELEASE);
    }
}

pub fn queue_apc_load(process: HANDLE, thread: HANDLE, library: &Path) -> Result<(), InjectError> {
    ensure_same_architecture(process)?;
    let routine = unsafe {
        std::mem::transmute::<LoadLibraryRoutine, unsafe extern "system" fn(usize)>(
            load_library_address()?,
        )
    };
    let remote = write_library_path(process, library)?;
    match unsafe { QueueUserAPC(Some(routine), thread, remote as usize) } {
        0 => {
            free_remote(process, remote);
            Err(InjectError::last_os_error("QueueUserAPC"))
        }
        _ => Ok(()),
    }
}

pub struct PendingLoad {
    process: ProcessHandle,
    thread: ProcessHandle,
    remote: usize,
    finished: bool,
}

pub fn start_remote_load(pid: u32, library: &Path) -> Result<PendingLoad, InjectError> {
    if !library.is_file() {
        return Err(InjectError::LibraryMissing(library.to_path_buf()));
    }
    let process = open_for_load(pid)?;
    ensure_same_architecture(process.handle())?;
    let routine = unsafe {
        std::mem::transmute::<LoadLibraryRoutine, unsafe extern "system" fn(*mut c_void) -> u32>(
            load_library_address()?,
        )
    };
    remote_load(process, routine, library, usize::MAX)
}

pub fn start_remote_load_x86(pid: u32, library: &Path) -> Result<PendingLoad, InjectError> {
    if !library.is_file() {
        return Err(InjectError::LibraryMissing(library.to_path_buf()));
    }
    let process = open_for_load(pid)?;
    crate::wow64::ensure_x86(&process)?;
    let address = crate::wow64::load_library_address(pid)?;
    let routine = unsafe {
        std::mem::transmute::<usize, unsafe extern "system" fn(*mut c_void) -> u32>(address)
    };
    remote_load(process, routine, library, u32::MAX as usize)
}

fn open_for_load(pid: u32) -> Result<ProcessHandle, InjectError> {
    ProcessHandle::open(
        pid,
        PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION | PROCESS_VM_OPERATION | PROCESS_VM_WRITE,
    )
}

fn remote_load(
    process: ProcessHandle,
    routine: unsafe extern "system" fn(*mut c_void) -> u32,
    library: &Path,
    limit: usize,
) -> Result<PendingLoad, InjectError> {
    let remote = write_library_path(process.handle(), library)?;
    if remote as usize > limit {
        free_remote(process.handle(), remote);
        return Err(InjectError::Unsupported);
    }
    let thread = unsafe {
        CreateRemoteThread(
            process.handle(),
            None,
            0,
            Some(routine),
            Some(remote),
            0,
            None,
        )
    };
    match thread {
        Ok(thread) => Ok(PendingLoad {
            process,
            thread: ProcessHandle::from_raw(thread),
            remote: remote as usize,
            finished: false,
        }),
        Err(error) => {
            free_remote(process.handle(), remote);
            Err(InjectError::windows("CreateRemoteThread")(error))
        }
    }
}

impl PendingLoad {
    pub fn poll(&mut self) -> Option<u32> {
        if self.finished {
            return None;
        }
        if unsafe { WaitForSingleObject(self.thread.handle(), 0) } != WAIT_OBJECT_0 {
            return None;
        }
        self.finished = true;
        free_remote(self.process.handle(), self.remote as *mut c_void);
        let mut exit_code = 0;
        let read = unsafe { GetExitCodeThread(self.thread.handle(), &mut exit_code) };
        Some(if read.is_ok() { exit_code } else { 0 })
    }
}
