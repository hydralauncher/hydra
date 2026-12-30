#![allow(non_snake_case)]

use std::ffi::{CStr, c_char, c_int, c_uint, c_ulong, c_void};

use crate::contexts::{Surface, Swapping, before_swap, forget};
use crate::dlsym::wrapped;
use crate::symbol::Symbol;

const GLX_WIDTH: c_int = 0x801D;
const GLX_HEIGHT: c_int = 0x801E;

type Swap = unsafe extern "C" fn(*mut c_void, c_ulong);
type SwapMsc = unsafe extern "C" fn(*mut c_void, c_ulong, i64, i64, i64) -> i64;
type Destroy = unsafe extern "C" fn(*mut c_void, *mut c_void);
type GetProc = unsafe extern "C" fn(*const u8) -> *mut c_void;
type CurrentContext = unsafe extern "C" fn() -> *mut c_void;
type CurrentDrawable = unsafe extern "C" fn() -> c_ulong;
type QueryDrawable = unsafe extern "C" fn(*mut c_void, c_ulong, c_int, *mut c_uint);

pub(crate) static SWAP: Symbol = Symbol::glx(c"glXSwapBuffers");
pub(crate) static SWAP_MSC: Symbol = Symbol::glx(c"glXSwapBuffersMscOML");
pub(crate) static DESTROY: Symbol = Symbol::glx(c"glXDestroyContext");
pub(crate) static PROC: Symbol = Symbol::glx(c"glXGetProcAddress");
pub(crate) static PROC_ARB: Symbol = Symbol::glx(c"glXGetProcAddressARB");
static CURRENT_CONTEXT: Symbol = Symbol::glx(c"glXGetCurrentContext");
static CURRENT_DRAWABLE: Symbol = Symbol::glx(c"glXGetCurrentDrawable");
static QUERY_DRAWABLE: Symbol = Symbol::glx(c"glXQueryDrawable");

fn current_context() -> usize {
    unsafe { CURRENT_CONTEXT.get::<CurrentContext>() }
        .map_or(0, |current| unsafe { current() } as usize)
}

fn resolve(name: &CStr) -> Option<usize> {
    let get = unsafe { PROC_ARB.get::<GetProc>().or_else(|| PROC.get::<GetProc>()) }?;
    let address = unsafe { get(name.as_ptr().cast()) } as usize;
    (address != 0).then_some(address)
}

fn size(display: *mut c_void, drawable: c_ulong) -> Option<(u32, u32)> {
    let query = unsafe { QUERY_DRAWABLE.get::<QueryDrawable>() }?;
    let (mut width, mut height) = (0, 0);
    unsafe {
        query(display, drawable, GLX_WIDTH, &mut width);
        query(display, drawable, GLX_HEIGHT, &mut height);
    }
    (width != 0 && height != 0).then_some((width, height))
}

fn surface(display: *mut c_void, drawable: c_ulong) -> Option<Surface> {
    let context = current_context();
    let current = unsafe { CURRENT_DRAWABLE.get::<CurrentDrawable>() }?;
    if context == 0 || unsafe { current() } != drawable {
        return None;
    }
    Some(Surface {
        context,
        size: size(display, drawable),
        resolve,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn glXSwapBuffers(display: *mut c_void, drawable: c_ulong) {
    let swapping = Swapping::enter();
    if swapping.is_some() {
        before_swap(drawable as usize, || surface(display, drawable));
    }
    if let Some(next) = unsafe { SWAP.get::<Swap>() } {
        unsafe { next(display, drawable) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn glXSwapBuffersMscOML(
    display: *mut c_void,
    drawable: c_ulong,
    target: i64,
    divisor: i64,
    remainder: i64,
) -> i64 {
    let swapping = Swapping::enter();
    if swapping.is_some() {
        before_swap(drawable as usize, || surface(display, drawable));
    }
    match unsafe { SWAP_MSC.get::<SwapMsc>() } {
        Some(next) => unsafe { next(display, drawable, target, divisor, remainder) },
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn glXDestroyContext(display: *mut c_void, context: *mut c_void) {
    forget(context as usize, current_context() == context as usize);
    if let Some(next) = unsafe { DESTROY.get::<Destroy>() } {
        unsafe { next(display, context) };
    }
}

unsafe fn proc_address(symbol: &Symbol, name: *const u8) -> *mut c_void {
    match unsafe { symbol.get::<GetProc>() } {
        Some(next) => unsafe { wrapped(name.cast::<c_char>(), next(name) as usize) as *mut c_void },
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn glXGetProcAddress(name: *const u8) -> *mut c_void {
    unsafe { proc_address(&PROC, name) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn glXGetProcAddressARB(name: *const u8) -> *mut c_void {
    unsafe { proc_address(&PROC_ARB, name) }
}
