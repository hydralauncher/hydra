use std::ffi::{CStr, c_void};

use hydra_overlay_protocol::{hooks as hook_bits, reason};
use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::core::{PCSTR, PCWSTR, w};

use super::{before_swap, forget};
use crate::guard::{Family, Reentry, guarded};
use crate::hooks::HookSlot;
use crate::link::link;
use hydra_overlay_client::backoff::Backoff;

const VARIANTS: usize = 4;
const KINDS: usize = 3;
const RETRY_FIRST_MS: u32 = 2000;
const RETRY_LONGEST_MS: u32 = 60_000;

const WGL_SWAP: usize = 0;
const GDI_SWAP: usize = 1;
const WGL_DELETE: usize = 2;

type SwapFn = unsafe extern "system" fn(*mut c_void) -> i32;
type DeleteFn = unsafe extern "system" fn(*mut c_void) -> i32;

static TABLE: [[HookSlot; VARIANTS]; KINDS] =
    [const { [const { HookSlot::new() }; VARIANTS] }; KINDS];

fn original<F: Copy>(kind: usize, variant: usize) -> Option<F> {
    let address = TABLE.get(kind)?.get(variant)?.trampoline();
    (address != 0).then(|| unsafe { std::mem::transmute_copy::<usize, F>(&address) })
}

unsafe extern "system" fn swap<const K: usize, const V: usize>(device_context: *mut c_void) -> i32 {
    let Some(original) = original::<SwapFn>(K, V) else {
        return 0;
    };
    let Some(_entry) = Reentry::enter(Family::Gl) else {
        return unsafe { original(device_context) };
    };
    guarded(|| before_swap(device_context as usize));
    unsafe { original(device_context) }
}

unsafe extern "system" fn delete_context<const V: usize>(context: *mut c_void) -> i32 {
    let Some(original) = original::<DeleteFn>(WGL_DELETE, V) else {
        return 0;
    };
    guarded(|| forget(context as usize));
    unsafe { original(context) }
}

macro_rules! swap_variants {
    ($kind:expr) => {
        [
            swap::<{ $kind }, 0> as *const () as usize,
            swap::<{ $kind }, 1> as *const () as usize,
            swap::<{ $kind }, 2> as *const () as usize,
            swap::<{ $kind }, 3> as *const () as usize,
        ]
    };
}

fn detour(kind: usize, variant: usize) -> Option<usize> {
    let set = match kind {
        WGL_SWAP => swap_variants!(WGL_SWAP),
        GDI_SWAP => swap_variants!(GDI_SWAP),
        WGL_DELETE => [
            delete_context::<0> as *const () as usize,
            delete_context::<1> as *const () as usize,
            delete_context::<2> as *const () as usize,
            delete_context::<3> as *const () as usize,
        ],
        _ => return None,
    };
    set.get(variant).copied()
}

fn export(module: PCWSTR, name: &CStr) -> Option<usize> {
    let module = unsafe { GetModuleHandleW(module) }.ok()?;
    unsafe { GetProcAddress(module, PCSTR(name.as_ptr().cast())) }.map(|address| address as usize)
}

fn system_opengl() -> Vec<u16> {
    let mut path = vec![0u16; MAX_PATH as usize];
    let length = unsafe { GetSystemDirectoryW(Some(&mut path)) } as usize;
    if length == 0 || length >= path.len() {
        return Vec::new();
    }
    path.truncate(length);
    path.extend("\\opengl32.dll\0".encode_utf16());
    path
}

fn targets() -> Vec<(usize, usize)> {
    if unsafe { GetModuleHandleW(w!("opengl32.dll")) }.is_err() {
        return Vec::new();
    }
    let system = system_opengl();
    let system = (!system.is_empty()).then_some(PCWSTR(system.as_ptr()));
    let mut found = Vec::new();
    let mut add = |kind: usize, address: Option<usize>| {
        if let Some(address) = address {
            found.push((kind, address));
        }
    };
    add(WGL_SWAP, export(w!("opengl32.dll"), c"wglSwapBuffers"));
    add(WGL_DELETE, export(w!("opengl32.dll"), c"wglDeleteContext"));
    if let Some(system) = system {
        add(WGL_SWAP, export(system, c"wglSwapBuffers"));
        add(WGL_DELETE, export(system, c"wglDeleteContext"));
    }
    add(GDI_SWAP, export(w!("gdi32.dll"), c"SwapBuffers"));
    add(GDI_SWAP, export(w!("gdi32full.dll"), c"SwapBuffers"));
    found
}

fn install(kind: usize, address: usize) -> bool {
    let Some(slots) = TABLE.get(kind) else {
        return true;
    };
    let shared = TABLE
        .iter()
        .enumerate()
        .any(|(other, slots)| other != kind && slots.iter().any(|slot| slot.target() == address));
    if shared {
        return true;
    }
    let Some((variant, slot)) = slots
        .iter()
        .enumerate()
        .find(|(_, slot)| slot.target() == address || slot.target() == 0)
    else {
        return true;
    };
    let Some(detour) = detour(kind, variant) else {
        return true;
    };
    slot.install(address, detour).is_ok()
}

pub(crate) struct Installation {
    retry: Backoff,
}

impl Installation {
    pub(crate) fn new() -> Self {
        Self {
            retry: Backoff::new(RETRY_FIRST_MS, RETRY_LONGEST_MS),
        }
    }

    pub(crate) fn tick(&mut self, now: u32) {
        if !self.retry.ready(now) {
            return;
        }
        let mut failed = false;
        for (kind, address) in targets() {
            failed |= !install(kind, address);
        }
        if failed {
            self.retry.fail(now);
            if let Some(link) = link() {
                link.note_error(reason::HOOKS_FAILED);
            }
        } else {
            self.retry.succeed();
        }
        if installed()
            && let Some(link) = link()
        {
            link.note_hooks(hook_bits::GL);
        }
    }
}

fn installed() -> bool {
    TABLE
        .iter()
        .any(|slots| slots.iter().any(HookSlot::enabled))
}
