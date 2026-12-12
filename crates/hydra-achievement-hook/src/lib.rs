#![cfg(windows)]

mod games;
mod hash;
mod log;
mod memory;
#[cfg(target_arch = "x86_64")]
mod natives;
mod store;

use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
};
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows::core::{BOOL, PCWSTR};

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        pin();
        let _ = std::thread::Builder::new()
            .name("hydra-achievements".into())
            .spawn(run);
    }
    BOOL::from(true)
}

fn pin() {
    let mut module = Default::default();
    unsafe {
        let _ = GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            PCWSTR(DllMain as *const () as *const u16),
            &mut module,
        );
    }
}

fn is_first_instance() -> bool {
    let name: Vec<u16> = format!(r"Local\HydraAchievementHook-{}", unsafe {
        GetCurrentProcessId()
    })
    .encode_utf16()
    .chain(Some(0))
    .collect();
    let created = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) };
    created.is_ok() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

fn run() {
    if !is_first_instance() {
        return;
    }
    let _ = std::panic::catch_unwind(games::start);
}
