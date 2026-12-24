use std::ffi::{CStr, c_char, c_void};

use crate::symbol::{Symbol, system_dlsym, system_dlsym_address};
use crate::{egl, glx};

type Wrapper = (&'static Symbol, fn() -> usize);

const WRAPPERS: [Wrapper; 10] = [
    (&glx::SWAP, || glx::glXSwapBuffers as *const () as usize),
    (&glx::SWAP_MSC, || {
        glx::glXSwapBuffersMscOML as *const () as usize
    }),
    (&glx::DESTROY, || {
        glx::glXDestroyContext as *const () as usize
    }),
    (&glx::PROC, || glx::glXGetProcAddress as *const () as usize),
    (&glx::PROC_ARB, || {
        glx::glXGetProcAddressARB as *const () as usize
    }),
    (&egl::SWAP, || egl::eglSwapBuffers as *const () as usize),
    (&egl::SWAP_DAMAGE_KHR, || {
        egl::eglSwapBuffersWithDamageKHR as *const () as usize
    }),
    (&egl::SWAP_DAMAGE_EXT, || {
        egl::eglSwapBuffersWithDamageEXT as *const () as usize
    }),
    (&egl::DESTROY, || {
        egl::eglDestroyContext as *const () as usize
    }),
    (&egl::PROC, || egl::eglGetProcAddress as *const () as usize),
];

pub(crate) fn is_wrapper(address: usize) -> bool {
    WRAPPERS.iter().any(|(_, wrapper)| wrapper() == address)
}

pub(crate) unsafe fn wrapped(name: *const c_char, address: usize) -> usize {
    if address == 0 || name.is_null() {
        return address;
    }
    let name = unsafe { CStr::from_ptr(name) };
    match WRAPPERS.iter().find(|(symbol, _)| symbol.name() == name) {
        Some((symbol, wrapper)) => {
            symbol.remember(address);
            wrapper()
        }
        None => address,
    }
}

unsafe fn lookup(handle: *mut c_void, name: *const c_char) -> Option<usize> {
    if handle == libc::RTLD_DEFAULT || handle == libc::RTLD_NEXT || name.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(name) };
    if !WRAPPERS.iter().any(|(symbol, _)| symbol.name() == text) {
        return None;
    }
    Some(unsafe { wrapped(name, system_dlsym(handle, name)) })
}

#[cfg(target_arch = "x86_64")]
#[repr(C)]
struct Decision {
    address: usize,
    forward: usize,
}

#[cfg(target_arch = "x86_64")]
unsafe extern "C" fn decide(handle: *mut c_void, name: *const c_char) -> Decision {
    match unsafe { lookup(handle, name) } {
        Some(address) => Decision {
            address,
            forward: 0,
        },
        None => {
            let address = system_dlsym_address();
            Decision {
                address,
                forward: usize::from(address != 0),
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void {
    std::arch::naked_asm!(
        "push rdi",
        "push rsi",
        "sub rsp, 8",
        "call {decide}",
        "add rsp, 8",
        "pop rsi",
        "pop rdi",
        "test rdx, rdx",
        "jz 2f",
        "jmp rax",
        "2:",
        "ret",
        decide = sym decide,
    )
}

#[cfg(target_arch = "x86")]
unsafe extern "C" fn decide(handle: *mut c_void, name: *const c_char) -> u64 {
    match unsafe { lookup(handle, name) } {
        Some(address) => address as u64,
        None => {
            let address = system_dlsym_address();
            address as u64 | (u64::from(address != 0) << 32)
        }
    }
}

#[cfg(target_arch = "x86")]
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void {
    std::arch::naked_asm!(
        "sub esp, 4",
        "push dword ptr [esp + 12]",
        "push dword ptr [esp + 12]",
        "call {decide}",
        "add esp, 12",
        "test edx, edx",
        "jz 2f",
        "jmp eax",
        "2:",
        "ret",
        decide = sym decide,
    )
}
