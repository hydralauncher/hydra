use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED, DETACHED_PROCESS, OpenThread, ResumeThread,
    THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};
use windows::core::{s, w};

use crate::error::InjectError;
use crate::load::queue_apc_load;

type NtResumeProcess = unsafe extern "system" fn(HANDLE) -> i32;

pub struct SuspendedChild {
    child: Child,
    main_thread: Option<OwnedHandle>,
}

impl SuspendedChild {
    pub fn spawn(mut command: Command) -> Result<Self, InjectError> {
        command.creation_flags((CREATE_SUSPENDED | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP).0);
        let child = command.spawn().map_err(InjectError::Spawn)?;
        let main_thread = open_main_thread(child.id());
        Ok(Self { child, main_thread })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn queue_load(&self, library: &Path) -> Result<(), InjectError> {
        let thread = self
            .main_thread
            .as_ref()
            .ok_or_else(|| InjectError::last_os_error("OpenThread"))?;
        queue_apc_load(
            HANDLE(self.child.as_raw_handle()),
            HANDLE(thread.as_raw_handle()),
            library,
        )
    }

    pub fn resume(self) -> Child {
        let resumed = self.main_thread.as_ref().is_some_and(
            |thread| unsafe { ResumeThread(HANDLE(thread.as_raw_handle())) } != u32::MAX,
        );
        if !resumed {
            resume_process(HANDLE(self.child.as_raw_handle()));
        }
        self.child
    }
}

fn resume_process(process: HANDLE) {
    let Ok(ntdll) = (unsafe { GetModuleHandleW(w!("ntdll.dll")) }) else {
        return;
    };
    let Some(routine) = (unsafe { GetProcAddress(ntdll, s!("NtResumeProcess")) }) else {
        return;
    };
    let routine = unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, NtResumeProcess>(routine)
    };
    unsafe {
        routine(process);
    }
}

fn open_main_thread(pid: u32) -> Option<OwnedHandle> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }.ok()?;
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let snapshot_handle = HANDLE(snapshot.as_raw_handle());
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut found = unsafe { Thread32First(snapshot_handle, &mut entry) };
    while found.is_ok() {
        if entry.th32OwnerProcessID == pid {
            let thread = unsafe {
                OpenThread(
                    THREAD_SET_CONTEXT | THREAD_SUSPEND_RESUME,
                    false,
                    entry.th32ThreadID,
                )
            }
            .ok()?;
            return Some(unsafe { OwnedHandle::from_raw_handle(thread.0) });
        }
        found = unsafe { Thread32Next(snapshot_handle, &mut entry) };
    }
    None
}
