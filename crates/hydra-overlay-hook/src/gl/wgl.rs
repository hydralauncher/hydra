use std::ffi::{CStr, c_void};
use std::mem::transmute_copy;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Gdi::{HDC, WindowFromDC};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic, IsWindowVisible};
use windows::core::{PCSTR, w};

type CurrentContext = unsafe extern "system" fn() -> *mut c_void;
type CurrentDc = unsafe extern "system" fn() -> *mut c_void;
type ProcAddress = unsafe extern "system" fn(PCSTR) -> *mut c_void;
type MakeCurrent = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
type CurrentReadDc = unsafe extern "system" fn() -> *mut c_void;
type MakeContextCurrent = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

pub(crate) struct Binding {
    draw: usize,
    read: usize,
    context: usize,
    make_context_current: Option<MakeContextCurrent>,
}

pub(crate) struct Wgl {
    module: usize,
    current_context: CurrentContext,
    current_dc: CurrentDc,
    proc_address: ProcAddress,
    make_current: MakeCurrent,
}

static WGL: OnceLock<Wgl> = OnceLock::new();

pub(crate) fn wgl() -> Option<&'static Wgl> {
    if let Some(wgl) = WGL.get() {
        return Some(wgl);
    }
    let found = Wgl::locate()?;
    let _ = WGL.set(found);
    WGL.get()
}

fn export(module: HMODULE, name: &CStr) -> Option<usize> {
    unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }.map(|address| address as usize)
}

impl Wgl {
    fn locate() -> Option<Self> {
        let module = unsafe { GetModuleHandleW(w!("opengl32.dll")) }.ok()?;
        let function = |name: &CStr| export(module, name);
        let current_context = function(c"wglGetCurrentContext")?;
        let current_dc = function(c"wglGetCurrentDC")?;
        let proc_address = function(c"wglGetProcAddress")?;
        let make_current = function(c"wglMakeCurrent")?;
        Some(Self {
            module: module.0 as usize,
            current_context: unsafe { transmute_copy::<usize, CurrentContext>(&current_context) },
            current_dc: unsafe { transmute_copy::<usize, CurrentDc>(&current_dc) },
            proc_address: unsafe { transmute_copy::<usize, ProcAddress>(&proc_address) },
            make_current: unsafe { transmute_copy::<usize, MakeCurrent>(&make_current) },
        })
    }

    pub(crate) fn context(&self) -> usize {
        unsafe { (self.current_context)() as usize }
    }

    pub(crate) fn make_current(&self, hdc: usize, context: usize) -> bool {
        unsafe { (self.make_current)(hdc as *mut c_void, context as *mut c_void) != 0 }
    }

    pub(crate) fn binding(&self) -> Option<Binding> {
        let context = self.context();
        let draw = self.device_context();
        if context == 0 {
            return Some(Binding {
                draw: 0,
                read: 0,
                context: 0,
                make_context_current: None,
            });
        }
        let read = self
            .resolve(c"wglGetCurrentReadDCARB")
            .map_or(draw, |address| unsafe {
                (transmute_copy::<usize, CurrentReadDc>(&address))() as usize
            });
        let make_context_current = self
            .resolve(c"wglMakeContextCurrentARB")
            .map(|address| unsafe { transmute_copy::<usize, MakeContextCurrent>(&address) });
        if read != draw && make_context_current.is_none() {
            return None;
        }
        Some(Binding {
            draw,
            read,
            context,
            make_context_current,
        })
    }

    pub(crate) fn restore(&self, binding: &Binding) {
        match binding.make_context_current {
            Some(make_context_current) if binding.read != binding.draw => unsafe {
                make_context_current(
                    binding.draw as *mut c_void,
                    binding.read as *mut c_void,
                    binding.context as *mut c_void,
                );
            },
            _ => {
                self.make_current(binding.draw, binding.context);
            }
        }
    }

    pub(crate) fn device_context(&self) -> usize {
        unsafe { (self.current_dc)() as usize }
    }

    pub(crate) fn resolve(&self, name: &CStr) -> Option<usize> {
        let address = unsafe { (self.proc_address)(PCSTR(name.as_ptr().cast())) } as usize;
        let usable = address > 3 && address != usize::MAX;
        usable
            .then_some(address)
            .or_else(|| export(HMODULE(self.module as *mut c_void), name))
    }
}

pub(crate) fn same_drawable(presented: usize, current: usize) -> bool {
    if presented == current {
        return true;
    }
    let window_of = |hdc: usize| unsafe { WindowFromDC(HDC(hdc as *mut c_void)) };
    let current_window = window_of(current);
    current_window.0.is_null() || current_window == window_of(presented)
}

pub(crate) enum Surface {
    Window(u32, u32),
    Hidden,
    Unknown,
}

pub(crate) fn surface(hdc: usize) -> Surface {
    let window: HWND = unsafe { WindowFromDC(HDC(hdc as *mut c_void)) };
    if window.0.is_null() {
        return Surface::Unknown;
    }
    if !unsafe { IsWindowVisible(window) }.as_bool() || unsafe { IsIconic(window) }.as_bool() {
        return Surface::Hidden;
    }
    let mut rect = RECT::default();
    if unsafe { GetClientRect(window, &mut rect) }.is_err() {
        return Surface::Hidden;
    }
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    if width > 0 && height > 0 {
        Surface::Window(width as u32, height as u32)
    } else {
        Surface::Hidden
    }
}
