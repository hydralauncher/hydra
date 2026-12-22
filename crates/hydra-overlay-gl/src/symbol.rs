use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::dlsym;

type Dlsym = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;

#[cfg(target_arch = "x86")]
const VERSIONS: [&CStr; 2] = [c"GLIBC_2.0", c"GLIBC_2.34"];
#[cfg(not(target_arch = "x86"))]
const VERSIONS: [&CStr; 3] = [c"GLIBC_2.2.5", c"GLIBC_2.17", c"GLIBC_2.34"];

const GLX_LIBRARIES: [&CStr; 2] = [c"libGL.so.1", c"libGLX.so.0"];
const EGL_LIBRARIES: [&CStr; 1] = [c"libEGL.so.1"];

static SYSTEM_DLSYM: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn dlvsym(handle: *mut c_void, name: *const c_char, version: *const c_char) -> *mut c_void;
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
}

pub(crate) fn system_dlsym_address() -> usize {
    let known = SYSTEM_DLSYM.load(Ordering::Acquire);
    if known != 0 {
        return known;
    }
    let found = VERSIONS
        .iter()
        .map(|version| unsafe {
            dlvsym(libc::RTLD_NEXT, c"dlsym".as_ptr(), version.as_ptr()) as usize
        })
        .find(|address| *address != 0)
        .unwrap_or(0);
    SYSTEM_DLSYM.store(found, Ordering::Release);
    found
}

pub(crate) unsafe fn system_dlsym(handle: *mut c_void, name: *const c_char) -> usize {
    let address = system_dlsym_address();
    if address == 0 {
        return 0;
    }
    let routine = unsafe { std::mem::transmute::<usize, Dlsym>(address) };
    unsafe { routine(handle, name) as usize }
}

unsafe fn acquire(library: *const c_char) -> *mut c_void {
    let handle = unsafe { dlopen(library, libc::RTLD_LAZY | libc::RTLD_NOLOAD) };
    if handle.is_null() {
        unsafe { libc::dlerror() };
    }
    handle
}

fn keep_loaded(address: usize) {
    let mut info = std::mem::MaybeUninit::<libc::Dl_info>::zeroed();
    if unsafe { libc::dladdr(address as *const c_void, info.as_mut_ptr()) } == 0 {
        return;
    }
    let library = unsafe { info.assume_init() }.dli_fname;
    if !library.is_null() {
        unsafe { acquire(library) };
    }
}

pub(crate) struct Symbol {
    name: &'static CStr,
    egl: bool,
    next: AtomicUsize,
    seen: AtomicUsize,
}

impl Symbol {
    pub(crate) const fn glx(name: &'static CStr) -> Self {
        Self::new(name, false)
    }

    pub(crate) const fn egl(name: &'static CStr) -> Self {
        Self::new(name, true)
    }

    const fn new(name: &'static CStr, egl: bool) -> Self {
        Self {
            name,
            egl,
            next: AtomicUsize::new(0),
            seen: AtomicUsize::new(0),
        }
    }

    pub(crate) fn name(&self) -> &'static CStr {
        self.name
    }

    pub(crate) fn remember(&self, address: usize) {
        if address == 0
            || dlsym::is_wrapper(address)
            || self.seen.load(Ordering::Acquire) == address
        {
            return;
        }
        keep_loaded(address);
        self.seen.store(address, Ordering::Release);
    }

    fn find_in(&self, library: &CStr) {
        let handle = unsafe { acquire(library.as_ptr()) };
        if handle.is_null() {
            return;
        }
        self.remember(unsafe { system_dlsym(handle, self.name.as_ptr()) });
        unsafe { libc::dlclose(handle) };
    }

    pub(crate) fn address(&self) -> usize {
        let next = self.next.load(Ordering::Acquire);
        if next != 0 {
            return next;
        }
        let next = unsafe { system_dlsym(libc::RTLD_NEXT, self.name.as_ptr()) };
        if next != 0 && !dlsym::is_wrapper(next) {
            self.next.store(next, Ordering::Release);
            return next;
        }
        let seen = self.seen.load(Ordering::Acquire);
        if seen != 0 {
            return seen;
        }
        let libraries: &[&CStr] = if self.egl {
            &EGL_LIBRARIES
        } else {
            &GLX_LIBRARIES
        };
        for library in libraries {
            self.find_in(library);
        }
        self.seen.load(Ordering::Acquire)
    }

    pub(crate) unsafe fn get<F: Copy>(&self) -> Option<F> {
        let address = self.address();
        (address != 0).then(|| unsafe { std::mem::transmute_copy::<usize, F>(&address) })
    }
}
