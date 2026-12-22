use std::ffi::c_void;
use std::mem::transmute_copy;

use hydra_overlay_protocol::{hooks as hook_bits, reason};
use windows::Win32::Foundation::{HMODULE, HWND, MAX_PATH};
use windows::Win32::Graphics::Direct3D9::{
    D3D_SDK_VERSION, D3DADAPTER_DEFAULT, D3DCREATE_NOWINDOWCHANGES,
    D3DCREATE_SOFTWARE_VERTEXPROCESSING, D3DDEVTYPE, D3DDEVTYPE_HAL, D3DDEVTYPE_NULLREF,
    D3DFMT_UNKNOWN, D3DPRESENT_PARAMETERS, D3DSWAPEFFECT_DISCARD, IDirect3D9Ex, IDirect3DDevice9Ex,
    IDirect3DSwapChain9,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
use windows::core::{HRESULT, Interface, PCWSTR, s};

use super::{after_release, before_present, before_reset};
use crate::guard::{Family, Reentry, guarded};
use crate::hooks::HookSlot;
use crate::link::link;
use hydra_overlay_client::backoff::Backoff;

const PROBE_SIZE: u32 = 2;
const RETRY_FIRST_MS: u32 = 2000;
const RETRY_LONGEST_MS: u32 = 60_000;

type CreateFn = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
type PresentFn = unsafe extern "system" fn(
    *mut c_void,
    *const c_void,
    *const c_void,
    HWND,
    *const c_void,
) -> HRESULT;
type PresentFlagsFn = unsafe extern "system" fn(
    *mut c_void,
    *const c_void,
    *const c_void,
    HWND,
    *const c_void,
    u32,
) -> HRESULT;
type ResetFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
type ResetExFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT;
type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;

static PRESENT: HookSlot = HookSlot::new();
static PRESENT_EX: HookSlot = HookSlot::new();
static SWAP_CHAIN_PRESENT: HookSlot = HookSlot::new();
static RESET: HookSlot = HookSlot::new();
static RESET_EX: HookSlot = HookSlot::new();
static RELEASE: HookSlot = HookSlot::new();

fn original<F: Copy>(slot: &HookSlot) -> Option<F> {
    let address = slot.trampoline();
    (address != 0).then(|| unsafe { transmute_copy::<usize, F>(&address) })
}

pub(super) unsafe fn release_original(device: *mut c_void) -> Option<u32> {
    original::<ReleaseFn>(&RELEASE).map(|release| unsafe { release(device) })
}

unsafe extern "system" fn present(
    this: *mut c_void,
    source: *const c_void,
    destination: *const c_void,
    window: HWND,
    dirty: *const c_void,
) -> HRESULT {
    let Some(original) = original::<PresentFn>(&PRESENT) else {
        return HRESULT(0);
    };
    let entry = Reentry::enter(Family::Present);
    if entry.is_some() {
        guarded(|| before_present(this, None));
    }
    unsafe { original(this, source, destination, window, dirty) }
}

unsafe extern "system" fn present_ex(
    this: *mut c_void,
    source: *const c_void,
    destination: *const c_void,
    window: HWND,
    dirty: *const c_void,
    flags: u32,
) -> HRESULT {
    let Some(original) = original::<PresentFlagsFn>(&PRESENT_EX) else {
        return HRESULT(0);
    };
    let entry = Reentry::enter(Family::Present);
    if entry.is_some() {
        guarded(|| before_present(this, None));
    }
    unsafe { original(this, source, destination, window, dirty, flags) }
}

unsafe extern "system" fn swap_chain_present(
    this: *mut c_void,
    source: *const c_void,
    destination: *const c_void,
    window: HWND,
    dirty: *const c_void,
    flags: u32,
) -> HRESULT {
    let Some(original) = original::<PresentFlagsFn>(&SWAP_CHAIN_PRESENT) else {
        return HRESULT(0);
    };
    let entry = Reentry::enter(Family::Present);
    if entry.is_some() {
        guarded(|| {
            if let Some(swap_chain) = unsafe { IDirect3DSwapChain9::from_raw_borrowed(&this) }
                && let Ok(device) = unsafe { swap_chain.GetDevice() }
            {
                before_present(device.as_raw(), Some(swap_chain));
            }
        });
    }
    unsafe { original(this, source, destination, window, dirty, flags) }
}

unsafe extern "system" fn reset(this: *mut c_void, parameters: *mut c_void) -> HRESULT {
    let Some(original) = original::<ResetFn>(&RESET) else {
        return HRESULT(0);
    };
    guarded(|| before_reset(this));
    unsafe { original(this, parameters) }
}

unsafe extern "system" fn reset_ex(
    this: *mut c_void,
    parameters: *mut c_void,
    mode: *mut c_void,
) -> HRESULT {
    let Some(original) = original::<ResetExFn>(&RESET_EX) else {
        return HRESULT(0);
    };
    guarded(|| before_reset(this));
    unsafe { original(this, parameters, mode) }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    let Some(original) = original::<ReleaseFn>(&RELEASE) else {
        return 0;
    };
    let entry = Reentry::enter(Family::Release);
    let mut remaining = unsafe { original(this) };
    if entry.is_some() {
        guarded(|| remaining = after_release(this, remaining));
    }
    remaining
}

fn system_module() -> Option<HMODULE> {
    let mut path = vec![0u16; MAX_PATH as usize];
    let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    if length == 0 || length >= path.len() {
        return None;
    }
    path.truncate(length);
    path.extend("\\d3d9.dll\0".encode_utf16());
    unsafe { GetModuleHandleW(PCWSTR(path.as_ptr())) }.ok()
}

fn create_direct3d(module: HMODULE) -> Option<IDirect3D9Ex> {
    let create = unsafe { GetProcAddress(module, s!("Direct3DCreate9Ex")) }?;
    let create =
        unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateFn>(create) };
    let mut raw = std::ptr::null_mut();
    unsafe { create(D3D_SDK_VERSION, &mut raw) }.ok().ok()?;
    (!raw.is_null()).then(|| unsafe { IDirect3D9Ex::from_raw(raw) })
}

fn create_device(direct3d: &IDirect3D9Ex, kind: D3DDEVTYPE) -> Option<IDirect3DDevice9Ex> {
    let window = unsafe { GetDesktopWindow() };
    let mut parameters = D3DPRESENT_PARAMETERS {
        BackBufferWidth: PROBE_SIZE,
        BackBufferHeight: PROBE_SIZE,
        BackBufferFormat: D3DFMT_UNKNOWN,
        BackBufferCount: 1,
        SwapEffect: D3DSWAPEFFECT_DISCARD,
        hDeviceWindow: window,
        Windowed: true.into(),
        ..Default::default()
    };
    let mut device = None;
    unsafe {
        direct3d.CreateDeviceEx(
            D3DADAPTER_DEFAULT,
            kind,
            window,
            (D3DCREATE_SOFTWARE_VERTEXPROCESSING | D3DCREATE_NOWINDOWCHANGES) as u32,
            &mut parameters,
            std::ptr::null_mut(),
            &mut device,
        )
    }
    .ok()?;
    device
}

fn install_device(direct3d: &IDirect3D9Ex) -> Option<bool> {
    let device = create_device(direct3d, D3DDEVTYPE_NULLREF)?;
    let table = device.vtable();
    let base = &table.base__;
    let targets = [
        (
            &RELEASE,
            base.base__.Release as usize,
            release as *const () as usize,
        ),
        (&RESET, base.Reset as usize, reset as *const () as usize),
        (
            &RESET_EX,
            table.ResetEx as usize,
            reset_ex as *const () as usize,
        ),
        (
            &PRESENT,
            base.Present as usize,
            present as *const () as usize,
        ),
        (
            &PRESENT_EX,
            table.PresentEx as usize,
            present_ex as *const () as usize,
        ),
    ];
    Some(
        targets
            .into_iter()
            .all(|(slot, address, detour)| slot.install(address, detour).is_ok()),
    )
}

fn install_swap_chain(direct3d: &IDirect3D9Ex) -> Option<bool> {
    let device = create_device(direct3d, D3DDEVTYPE_HAL)?;
    let swap_chain = unsafe { device.GetSwapChain(0) }.ok()?;
    let address = swap_chain.vtable().Present as usize;
    Some(
        SWAP_CHAIN_PRESENT
            .install(address, swap_chain_present as *const () as usize)
            .is_ok(),
    )
}

pub(crate) struct Installation {
    device: bool,
    swap_chain: bool,
    retry: Backoff,
}

impl Installation {
    pub(crate) fn new() -> Self {
        Self {
            device: false,
            swap_chain: false,
            retry: Backoff::new(RETRY_FIRST_MS, RETRY_LONGEST_MS),
        }
    }

    pub(crate) fn tick(&mut self, now: u32) {
        if !(self.device && self.swap_chain) && self.retry.ready(now) {
            let Some(module) = system_module() else {
                return;
            };
            if let Some(direct3d) = create_direct3d(module) {
                self.device = self.device || install_device(&direct3d) == Some(true);
                self.swap_chain = self.device && install_swap_chain(&direct3d) == Some(true);
            }
            if self.device && self.swap_chain {
                self.retry.succeed();
            } else {
                self.retry.fail(now);
            }
            if !self.device
                && let Some(link) = link()
            {
                link.note_error(reason::HOOKS_FAILED);
            }
        }
        if self.device
            && let Some(link) = link()
        {
            link.note_hooks(hook_bits::D3D9);
        }
    }
}
