#![allow(non_snake_case)]

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use crate::contexts::{Surface, Swapping, before_swap, forget};
use crate::dlsym::wrapped;
use crate::symbol::{Symbol, system_dlsym};

const EGL_HEIGHT: c_int = 0x3056;
const EGL_WIDTH: c_int = 0x3057;
const EGL_DRAW: c_int = 0x3059;

type Swap = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type SwapDamage = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_int, c_int) -> c_uint;
type Destroy = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
type GetProc = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type CurrentContext = unsafe extern "C" fn() -> *mut c_void;
type CurrentSurface = unsafe extern "C" fn(c_int) -> *mut c_void;
type QuerySurface = unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, *mut c_int) -> c_uint;

pub(crate) static SWAP: Symbol = Symbol::egl(c"eglSwapBuffers");
pub(crate) static SWAP_DAMAGE_KHR: Symbol = Symbol::egl(c"eglSwapBuffersWithDamageKHR");
pub(crate) static SWAP_DAMAGE_EXT: Symbol = Symbol::egl(c"eglSwapBuffersWithDamageEXT");
pub(crate) static DESTROY: Symbol = Symbol::egl(c"eglDestroyContext");
pub(crate) static PROC: Symbol = Symbol::egl(c"eglGetProcAddress");
static CURRENT_CONTEXT: Symbol = Symbol::egl(c"eglGetCurrentContext");
static CURRENT_SURFACE: Symbol = Symbol::egl(c"eglGetCurrentSurface");
static QUERY_SURFACE: Symbol = Symbol::egl(c"eglQuerySurface");

fn current_context() -> usize {
    unsafe { CURRENT_CONTEXT.get::<CurrentContext>() }
        .map_or(0, |current| unsafe { current() } as usize)
}

fn resolve(name: &CStr) -> Option<usize> {
    let get = unsafe { PROC.get::<GetProc>() }?;
    let address = unsafe { get(name.as_ptr()) } as usize;
    if address != 0 {
        return Some(address);
    }
    let address = unsafe { system_dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (address != 0).then_some(address)
}

fn size(display: *mut c_void, target: *mut c_void) -> Option<(u32, u32)> {
    let query = unsafe { QUERY_SURFACE.get::<QuerySurface>() }?;
    let (mut width, mut height) = (0, 0);
    let answered = unsafe {
        query(display, target, EGL_WIDTH, &mut width) != 0
            && query(display, target, EGL_HEIGHT, &mut height) != 0
    };
    (answered && width > 0 && height > 0).then_some((width as u32, height as u32))
}

fn surface(display: *mut c_void, target: *mut c_void) -> Option<Surface> {
    let context = current_context();
    let current = unsafe { CURRENT_SURFACE.get::<CurrentSurface>() }?;
    if context == 0 || unsafe { current(EGL_DRAW) } != target {
        return None;
    }
    Some(Surface {
        context,
        size: size(display, target),
        resolve,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn eglSwapBuffers(display: *mut c_void, target: *mut c_void) -> c_uint {
    let swapping = Swapping::enter();
    if swapping.is_some() {
        before_swap(target as usize, || surface(display, target));
    }
    match unsafe { SWAP.get::<Swap>() } {
        Some(next) => unsafe { next(display, target) },
        None => 0,
    }
}

unsafe fn swap_with_damage(
    symbol: &Symbol,
    display: *mut c_void,
    target: *mut c_void,
    rects: *const c_int,
    count: c_int,
) -> c_uint {
    let swapping = Swapping::enter();
    let watched = swapping.is_some() && before_swap(target as usize, || surface(display, target));
    match unsafe { symbol.get::<SwapDamage>() } {
        Some(next) if watched => unsafe { next(display, target, std::ptr::null(), 0) },
        Some(next) => unsafe { next(display, target, rects, count) },
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn eglSwapBuffersWithDamageKHR(
    display: *mut c_void,
    target: *mut c_void,
    rects: *const c_int,
    count: c_int,
) -> c_uint {
    unsafe { swap_with_damage(&SWAP_DAMAGE_KHR, display, target, rects, count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn eglSwapBuffersWithDamageEXT(
    display: *mut c_void,
    target: *mut c_void,
    rects: *const c_int,
    count: c_int,
) -> c_uint {
    unsafe { swap_with_damage(&SWAP_DAMAGE_EXT, display, target, rects, count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn eglDestroyContext(display: *mut c_void, context: *mut c_void) -> c_uint {
    forget(context as usize, current_context() == context as usize);
    match unsafe { DESTROY.get::<Destroy>() } {
        Some(next) => unsafe { next(display, context) },
        None => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn eglGetProcAddress(name: *const c_char) -> *mut c_void {
    match unsafe { PROC.get::<GetProc>() } {
        Some(next) => unsafe { wrapped(name, next(name) as usize) as *mut c_void },
        None => std::ptr::null_mut(),
    }
}
