#![cfg(windows)]

mod backoff;
mod bootstrap;
mod clock;
mod dx11;
mod dx12;
mod format;
mod frame;
mod gl;
mod guard;
mod hooks;
mod link;
mod queue;
mod swapchains;
mod wake;

use std::ffi::c_void;

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW,
};
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows::core::{BOOL, PCWSTR};

#[unsafe(no_mangle)]
pub extern "system" fn DllMain(_module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        pin();
        bootstrap::start();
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
