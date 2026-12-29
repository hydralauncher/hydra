use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use hydra_overlay_protocol::TargetKind;
use minhook::{MH_STATUS, MinHook};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, ID3D12CommandQueue, ID3D12Device,
};
use windows::core::{HRESULT, Interface};

use crate::guard::{self, Family, Presenting, Reentry, guarded};
use crate::queue;
use crate::swapchains;

pub(crate) const VARIANTS: usize = 2;
const KINDS: usize = TargetKind::ALL.len();

type PresentFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
type Present1Fn = unsafe extern "system" fn(*mut c_void, u32, u32, *const c_void) -> HRESULT;
type ResizeBuffersFn = unsafe extern "system" fn(*mut c_void, u32, u32, u32, u32, u32) -> HRESULT;
type ResizeBuffers1Fn = unsafe extern "system" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    u32,
    u32,
    *const u32,
    *const *mut c_void,
) -> HRESULT;
type SetSourceSizeFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT;
type SetColorSpace1Fn = unsafe extern "system" fn(*mut c_void, i32) -> HRESULT;
type CreateSwapChainFn =
    unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;
type CreateForHwndFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *const c_void,
    *const c_void,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;
type CreateForCoreWindowFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *const c_void,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;
type CreateForCompositionFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    *const c_void,
    *mut c_void,
    *mut *mut c_void,
) -> HRESULT;
type ExecuteCommandListsFn = unsafe extern "system" fn(*mut c_void, u32, *const *mut c_void);

pub(crate) struct HookSlot {
    target: AtomicUsize,
    trampoline: AtomicUsize,
    enabled: AtomicBool,
}

impl HookSlot {
    pub(crate) const fn new() -> Self {
        Self {
            target: AtomicUsize::new(0),
            trampoline: AtomicUsize::new(0),
            enabled: AtomicBool::new(false),
        }
    }

    pub(crate) fn target(&self) -> usize {
        self.target.load(Ordering::Acquire)
    }

    pub(crate) fn trampoline(&self) -> usize {
        self.trampoline.load(Ordering::Acquire)
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub(crate) fn install(&self, address: usize, detour: usize) -> Result<(), InstallError> {
        match self
            .target
            .compare_exchange(0, address, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => {
                let trampoline = match unsafe {
                    MinHook::create_hook(address as *mut c_void, detour as *mut c_void)
                } {
                    Ok(trampoline) => trampoline,
                    Err(_) => {
                        self.target.store(0, Ordering::Release);
                        return Err(InstallError::Hook);
                    }
                };
                self.trampoline
                    .store(trampoline as usize, Ordering::Release);
            }
            Err(current) if current != address => return Err(InstallError::Occupied),
            Err(_) if self.trampoline() == 0 => return Err(InstallError::Hook),
            Err(_) => {}
        }
        if self.enabled() {
            return Ok(());
        }
        match unsafe { MinHook::enable_hook(address as *mut c_void) } {
            Ok(()) | Err(MH_STATUS::MH_ERROR_ENABLED) => {
                self.enabled.store(true, Ordering::Release);
                Ok(())
            }
            Err(_) => Err(InstallError::Hook),
        }
    }
}

static TABLE: [[HookSlot; VARIANTS]; KINDS] =
    [const { [const { HookSlot::new() }; VARIANTS] }; KINDS];

fn index_of(kind: TargetKind) -> usize {
    kind as usize - 1
}

fn slot(kind: TargetKind, variant: usize) -> Option<&'static HookSlot> {
    TABLE.get(index_of(kind))?.get(variant)
}

#[derive(Debug)]
pub(crate) enum InstallError {
    Unsupported,
    Occupied,
    Hook,
}

pub(crate) fn installed(kind: TargetKind) -> bool {
    (0..VARIANTS)
        .any(|variant| slot(kind, variant).is_some_and(|slot| slot.enabled.load(Ordering::Acquire)))
}

pub(crate) fn install(kind: TargetKind, address: usize) -> Result<(), InstallError> {
    if let Some(variant) = (0..VARIANTS)
        .find(|variant| slot(kind, *variant).is_some_and(|slot| slot.target() == address))
    {
        return install_variant(kind, variant, address);
    }
    for variant in 0..VARIANTS {
        match install_variant(kind, variant, address) {
            Err(InstallError::Occupied) => continue,
            result => return result,
        }
    }
    Err(InstallError::Occupied)
}

fn install_variant(kind: TargetKind, variant: usize, address: usize) -> Result<(), InstallError> {
    let slot = slot(kind, variant).ok_or(InstallError::Unsupported)?;
    let detour = detour(kind, variant).ok_or(InstallError::Unsupported)?;
    slot.install(address, detour)
}

macro_rules! variants {
    ($function:ident) => {
        [
            $function::<0> as *const () as usize,
            $function::<1> as *const () as usize,
        ]
    };
}

fn detour(kind: TargetKind, variant: usize) -> Option<usize> {
    let pair = match kind {
        TargetKind::Present => variants!(present),
        TargetKind::Present1 => variants!(present1),
        TargetKind::ResizeBuffers => variants!(resize_buffers),
        TargetKind::ResizeBuffers1 => variants!(resize_buffers1),
        TargetKind::SetSourceSize => variants!(set_source_size),
        TargetKind::CreateSwapChain => variants!(create_swap_chain),
        TargetKind::CreateSwapChainForHwnd => variants!(create_for_hwnd),
        TargetKind::CreateSwapChainForCoreWindow => variants!(create_for_core_window),
        TargetKind::CreateSwapChainForComposition => variants!(create_for_composition),
        TargetKind::ExecuteCommandLists => variants!(execute_command_lists),
        TargetKind::SetColorSpace1 => variants!(set_color_space1),
    };
    pair.get(variant).copied()
}

fn original<F: Copy>(kind: TargetKind, variant: usize) -> Option<F> {
    let address = slot(kind, variant)?.trampoline.load(Ordering::Acquire);
    (address != 0).then(|| unsafe { std::mem::transmute_copy::<usize, F>(&address) })
}

unsafe extern "system" fn present<const V: usize>(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
) -> HRESULT {
    let Some(original) = original::<PresentFn>(TargetKind::Present, V) else {
        return HRESULT(0);
    };
    let Some(_entry) = Reentry::enter(Family::Present) else {
        return unsafe { original(this, sync_interval, flags) };
    };
    guarded(|| swapchains::before_present(this, flags));
    let result = {
        let _presenting = Presenting::begin(this as usize);
        unsafe { original(this, sync_interval, flags) }
    };
    guarded(|| swapchains::after_present(this, result));
    result
}

unsafe extern "system" fn present1<const V: usize>(
    this: *mut c_void,
    sync_interval: u32,
    flags: u32,
    parameters: *const c_void,
) -> HRESULT {
    let Some(original) = original::<Present1Fn>(TargetKind::Present1, V) else {
        return HRESULT(0);
    };
    let Some(_entry) = Reentry::enter(Family::Present) else {
        return unsafe { original(this, sync_interval, flags, parameters) };
    };
    guarded(|| swapchains::before_present(this, flags));
    let result = {
        let _presenting = Presenting::begin(this as usize);
        unsafe { original(this, sync_interval, flags, parameters) }
    };
    guarded(|| swapchains::after_present(this, result));
    result
}

unsafe extern "system" fn resize_buffers<const V: usize>(
    this: *mut c_void,
    buffer_count: u32,
    width: u32,
    height: u32,
    format: u32,
    flags: u32,
) -> HRESULT {
    let Some(original) = original::<ResizeBuffersFn>(TargetKind::ResizeBuffers, V) else {
        return HRESULT(0);
    };
    let Some(_entry) = Reentry::enter(Family::Present) else {
        return unsafe { original(this, buffer_count, width, height, format, flags) };
    };
    guarded(|| swapchains::before_resize(this));
    unsafe { original(this, buffer_count, width, height, format, flags) }
}

unsafe extern "system" fn resize_buffers1<const V: usize>(
    this: *mut c_void,
    buffer_count: u32,
    width: u32,
    height: u32,
    format: u32,
    flags: u32,
    node_masks: *const u32,
    queues: *const *mut c_void,
) -> HRESULT {
    let Some(original) = original::<ResizeBuffers1Fn>(TargetKind::ResizeBuffers1, V) else {
        return HRESULT(0);
    };
    let Some(_entry) = Reentry::enter(Family::Present) else {
        return unsafe {
            original(
                this,
                buffer_count,
                width,
                height,
                format,
                flags,
                node_masks,
                queues,
            )
        };
    };
    guarded(|| swapchains::before_resize(this));
    let result = unsafe {
        original(
            this,
            buffer_count,
            width,
            height,
            format,
            flags,
            node_masks,
            queues,
        )
    };
    if result.is_ok() {
        guarded(|| {
            queue::record_present_queue(this, queues);
            swapchains::invalidate_queue(this);
        });
    }
    result
}

unsafe extern "system" fn set_source_size<const V: usize>(
    this: *mut c_void,
    width: u32,
    height: u32,
) -> HRESULT {
    let Some(original) = original::<SetSourceSizeFn>(TargetKind::SetSourceSize, V) else {
        return HRESULT(0);
    };
    let result = unsafe { original(this, width, height) };
    if result.is_ok() {
        guarded(|| swapchains::source_size(this, width, height));
    }
    result
}

unsafe extern "system" fn set_color_space1<const V: usize>(
    this: *mut c_void,
    color_space: i32,
) -> HRESULT {
    let Some(original) = original::<SetColorSpace1Fn>(TargetKind::SetColorSpace1, V) else {
        return HRESULT(0);
    };
    let result = unsafe { original(this, color_space) };
    if result.is_ok() {
        guarded(|| swapchains::color_space(this, Some(color_space)));
    }
    result
}

fn note_creation(device: *mut c_void, result: HRESULT, created: *mut *mut c_void) {
    if result.is_ok() && !created.is_null() {
        let swap_chain = unsafe { created.read() };
        guarded(|| {
            swapchains::color_space(swap_chain, None);
            queue::record_creation(device, swap_chain);
        });
    }
}

unsafe extern "system" fn create_swap_chain<const V: usize>(
    this: *mut c_void,
    device: *mut c_void,
    description: *mut c_void,
    created: *mut *mut c_void,
) -> HRESULT {
    let Some(original) = original::<CreateSwapChainFn>(TargetKind::CreateSwapChain, V) else {
        return HRESULT(0);
    };
    let result = unsafe { original(this, device, description, created) };
    note_creation(device, result, created);
    result
}

unsafe extern "system" fn create_for_hwnd<const V: usize>(
    this: *mut c_void,
    device: *mut c_void,
    window: *mut c_void,
    description: *const c_void,
    fullscreen: *const c_void,
    restrict: *mut c_void,
    created: *mut *mut c_void,
) -> HRESULT {
    let Some(original) = original::<CreateForHwndFn>(TargetKind::CreateSwapChainForHwnd, V) else {
        return HRESULT(0);
    };
    let result = unsafe {
        original(
            this,
            device,
            window,
            description,
            fullscreen,
            restrict,
            created,
        )
    };
    note_creation(device, result, created);
    result
}

unsafe extern "system" fn create_for_core_window<const V: usize>(
    this: *mut c_void,
    device: *mut c_void,
    window: *mut c_void,
    description: *const c_void,
    restrict: *mut c_void,
    created: *mut *mut c_void,
) -> HRESULT {
    let Some(original) =
        original::<CreateForCoreWindowFn>(TargetKind::CreateSwapChainForCoreWindow, V)
    else {
        return HRESULT(0);
    };
    let result = unsafe { original(this, device, window, description, restrict, created) };
    note_creation(device, result, created);
    result
}

unsafe extern "system" fn create_for_composition<const V: usize>(
    this: *mut c_void,
    device: *mut c_void,
    description: *const c_void,
    restrict: *mut c_void,
    created: *mut *mut c_void,
) -> HRESULT {
    let Some(original) =
        original::<CreateForCompositionFn>(TargetKind::CreateSwapChainForComposition, V)
    else {
        return HRESULT(0);
    };
    let result = unsafe { original(this, device, description, restrict, created) };
    note_creation(device, result, created);
    result
}

unsafe extern "system" fn execute_command_lists<const V: usize>(
    this: *mut c_void,
    count: u32,
    lists: *const *mut c_void,
) {
    let Some(original) = original::<ExecuteCommandListsFn>(TargetKind::ExecuteCommandLists, V)
    else {
        return;
    };
    if !guard::submitting()
        && let Some(_entry) = Reentry::enter(Family::Queue)
    {
        guarded(|| queue::observe(this));
    }
    unsafe { original(this, count, lists) }
}

pub(crate) fn ensure_queue_hook(device: &ID3D12Device) {
    let queue: Result<ID3D12CommandQueue, _> = unsafe {
        device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        })
    };
    if let Ok(queue) = queue {
        let address = queue.vtable().ExecuteCommandLists as usize;
        let _ = install(TargetKind::ExecuteCommandLists, address);
    }
}
