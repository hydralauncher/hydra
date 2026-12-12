use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::core::{s, w};

const REASON_LOADED: u32 = 1;

type RegisterNotification = unsafe extern "system" fn(
    u32,
    unsafe extern "system" fn(u32, *const c_void, *mut c_void),
    *mut c_void,
    *mut *mut c_void,
) -> i32;

static EVENT: AtomicIsize = AtomicIsize::new(0);

pub(crate) struct Wake {
    event: HANDLE,
}

impl Wake {
    pub(crate) fn new() -> Option<Self> {
        let event = unsafe { CreateEventW(None, false, false, None) }.ok()?;
        EVENT.store(event.0 as isize, Ordering::Release);
        register();
        Some(Self { event })
    }

    pub(crate) fn wait(&self, milliseconds: u32) {
        unsafe { WaitForSingleObject(self.event, milliseconds) };
    }
}

unsafe extern "system" fn on_notification(
    reason: u32,
    _data: *const c_void,
    _context: *mut c_void,
) {
    if reason == REASON_LOADED {
        let event = EVENT.load(Ordering::Acquire);
        if event != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(event as *mut c_void));
            }
        }
    }
}

fn register() {
    let Ok(ntdll) = (unsafe { GetModuleHandleW(w!("ntdll.dll")) }) else {
        return;
    };
    let Some(routine) = (unsafe { GetProcAddress(ntdll, s!("LdrRegisterDllNotification")) }) else {
        return;
    };
    let routine = unsafe {
        std::mem::transmute::<unsafe extern "system" fn() -> isize, RegisterNotification>(routine)
    };
    let mut cookie = std::ptr::null_mut();
    unsafe {
        routine(0, on_notification, std::ptr::null_mut(), &mut cookie);
    }
}
