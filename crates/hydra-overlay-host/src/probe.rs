use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32,
};
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE;
use windows::Win32::System::Threading::{
    GetCurrentProcess, IsWow64Process2, OpenProcess, PROCESS_ACCESS_RIGHTS,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::error::InjectError;

const KERNEL_MODULE: &str = "kernel32.dll";

pub(crate) struct ProcessHandle(OwnedHandle);

impl ProcessHandle {
    pub(crate) fn from_raw(handle: HANDLE) -> Self {
        Self(unsafe { OwnedHandle::from_raw_handle(handle.0) })
    }

    pub(crate) fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Self, InjectError> {
        unsafe { OpenProcess(access, false, pid) }
            .map(Self::from_raw)
            .map_err(InjectError::windows("OpenProcess"))
    }

    pub(crate) fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessState {
    pub ready: bool,
    pub loaded: bool,
}

pub fn inspect(pid: u32, library_file: &str) -> Result<ProcessState, InjectError> {
    let process = ProcessHandle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    ensure_same_architecture(process.handle())?;
    loaded_modules(pid, library_file)
}

pub fn inspect_x86(pid: u32, library_file: &str) -> Result<ProcessState, InjectError> {
    let process = ProcessHandle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    crate::wow64::ensure_x86(&process)?;
    loaded_modules(pid, library_file)
}

pub fn is_x86(pid: u32) -> Result<bool, InjectError> {
    let process = ProcessHandle::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    Ok(machine_of(process.handle())?
        == windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_I386)
}

fn loaded_modules(pid: u32, library_file: &str) -> Result<ProcessState, InjectError> {
    let snapshot =
        match unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) } {
            Ok(snapshot) => ProcessHandle::from_raw(snapshot),
            Err(error) if error.code() == windows::Win32::Foundation::E_ACCESSDENIED => {
                return Err(InjectError::Denied);
            }
            Err(_) => {
                return Ok(ProcessState {
                    ready: false,
                    loaded: false,
                });
            }
        };
    let mut entry = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    let mut state = ProcessState {
        ready: false,
        loaded: false,
    };
    let mut found = unsafe { Module32FirstW(snapshot.handle(), &mut entry) };
    while found.is_ok() {
        let length = entry
            .szModule
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szModule.len());
        let name = String::from_utf16_lossy(&entry.szModule[..length]);
        state.ready |= name.eq_ignore_ascii_case(KERNEL_MODULE);
        state.loaded |= name.eq_ignore_ascii_case(library_file);
        found = unsafe { Module32NextW(snapshot.handle(), &mut entry) };
    }
    Ok(state)
}

pub(crate) fn ensure_same_architecture(process: HANDLE) -> Result<(), InjectError> {
    let target = machine_of(process)?;
    let own = machine_of(unsafe { GetCurrentProcess() })?;
    if target == own {
        Ok(())
    } else {
        Err(InjectError::Unsupported)
    }
}

pub(crate) fn machine_of(process: HANDLE) -> Result<IMAGE_FILE_MACHINE, InjectError> {
    let mut machine = IMAGE_FILE_MACHINE::default();
    let mut native = IMAGE_FILE_MACHINE::default();
    unsafe { IsWow64Process2(process, &mut machine, Some(&mut native)) }
        .map_err(InjectError::windows("IsWow64Process2"))?;
    Ok(if machine.0 == 0 { native } else { machine })
}
