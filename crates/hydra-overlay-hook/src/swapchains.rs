use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use hydra_overlay_protocol::{Api, evidence, reason};
use windows::Win32::Graphics::Direct3D10::ID3D10Device;
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_PRESENT_TEST, DXGI_SWAP_CHAIN_DESC,
    IDXGISwapChain,
};
use windows::core::{HRESULT, IUnknown, Interface};

use crate::clock::now_ms;
use crate::dx10::Dx10Renderer;
use crate::dx11::Dx11Renderer;
use crate::dx12::Dx12Renderer;
use crate::format;
use crate::hooks;
use crate::link::{Link, link};
use crate::queue::{self, Resolved};
use hydra_overlay_client::backoff::Backoff;
use hydra_overlay_client::frame;

const IDLE_PRUNE_MS: u32 = 5000;
const RESIZE_WAIT_MS: u32 = 1000;
const FIRST_BACKOFF_MS: u32 = 1000;
const LONGEST_BACKOFF_MS: u32 = 60_000;

type Entries = Mutex<HashMap<usize, Arc<Mutex<Entry>>>>;

static ENTRIES: OnceLock<Entries> = OnceLock::new();

/// The colour space each swap chain was last given, by address. DXGI has no way to read it back.
static COLOR_SPACES: Mutex<Option<HashMap<usize, i32>>> = Mutex::new(None);

/// Records a swap chain's colour space, or forgets it when a new swap chain takes the address.
pub(crate) fn color_space(this: *mut c_void, color_space: Option<i32>) {
    let Ok(mut spaces) = COLOR_SPACES.lock() else {
        return;
    };
    let spaces = spaces.get_or_insert_with(HashMap::new);
    match color_space {
        Some(space) => spaces.insert(this as usize, space),
        None => spaces.remove(&(this as usize)),
    };
}

fn color_space_of(key: usize) -> Option<i32> {
    COLOR_SPACES.lock().ok()?.as_ref()?.get(&key).copied()
}

fn entries() -> &'static Entries {
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Snapshot {
    width: u32,
    height: u32,
    format: i32,
    buffers: u32,
    window: isize,
    device: usize,
    color_space: Option<i32>,
}

enum Renderer {
    Pending,
    Dx10(Dx10Renderer),
    Dx11(Dx11Renderer),
    Dx12(Dx12Renderer),
    Passthrough,
}

pub(crate) struct Entry {
    snapshot: Option<Snapshot>,
    kind: Kind,
    renderer: Renderer,
    queue: Option<Resolved>,
    source: Option<(u32, u32)>,
    last_present_ms: u32,
    backoff: Backoff,
}

impl Entry {
    fn new(now: u32) -> Self {
        Self {
            snapshot: None,
            kind: Kind::Unknown,
            renderer: Renderer::Pending,
            queue: None,
            source: None,
            last_present_ms: now,
            backoff: Backoff::new(FIRST_BACKOFF_MS, LONGEST_BACKOFF_MS),
        }
    }

    fn retire_renderer(&mut self) {
        if let Renderer::Dx12(renderer) = std::mem::replace(&mut self.renderer, Renderer::Pending) {
            renderer.retire();
        }
    }

    fn reset(&mut self) {
        self.retire_renderer();
        self.queue = None;
        self.source = None;
    }

    fn present(&mut self, swap_chain: &IDXGISwapChain, link: &Link, now: u32) {
        self.last_present_ms = now;
        let Ok(description) = (unsafe { swap_chain.GetDesc() }) else {
            return;
        };
        let Ok(device) = (unsafe { swap_chain.GetDevice::<IUnknown>() }) else {
            return;
        };
        let snapshot = snapshot_of(
            &description,
            device.as_raw() as usize,
            color_space_of(swap_chain.as_raw() as usize),
        );
        if self.snapshot != Some(snapshot) {
            // The game sets its source size once: new colours leave it be.
            let source = self.source.filter(|_| {
                self.snapshot.is_some_and(|old| {
                    Snapshot {
                        color_space: snapshot.color_space,
                        ..old
                    } == snapshot
                })
            });
            self.reset();
            self.source = source;
            self.snapshot = Some(snapshot);
            self.kind = Kind::detect(swap_chain);
            link.note_api(self.kind.api(), snapshot.width, snapshot.height);
            if let Some(code) = self.kind.passthrough_reason() {
                link.note_error(code);
            }
            if self.kind == Kind::Dx12
                && let Ok(device) = unsafe { swap_chain.GetDevice::<ID3D12Device>() }
            {
                hooks::ensure_queue_hook(&device);
            }
        }
        if !link.drawable(now)
            || link.yields_to_vulkan(now)
            || link.yields_to_gl(now)
            || !self.backoff.ready(now)
        {
            return;
        }
        if self.kind == Kind::Dx12 && !self.refresh_queue(swap_chain, link) {
            return;
        }
        if matches!(self.renderer, Renderer::Pending) {
            self.renderer = self.create_renderer(swap_chain, &snapshot, link);
        }
        let region = self.source.unwrap_or((snapshot.width, snapshot.height));
        let result = match &mut self.renderer {
            Renderer::Dx10(renderer) => frame::current(link.view()).map_or(Ok(None), |frame| {
                renderer
                    .draw(swap_chain, &frame, region)
                    .map(|size| Some((Api::Dx10, size, frame.seq)))
            }),
            Renderer::Dx11(renderer) => frame::current(link.view()).map_or(Ok(None), |frame| {
                renderer
                    .draw(swap_chain, &frame, region)
                    .map(|size| Some((Api::Dx11, size, frame.seq)))
            }),
            Renderer::Dx12(renderer) => match (&self.queue, frame::current(link.view())) {
                (Some(resolved), Some(frame)) => renderer
                    .draw(swap_chain, &resolved.queue, &frame, region)
                    .map(|drawn| drawn.map(|size| (Api::Dx12, size, frame.seq))),
                _ => Ok(None),
            },
            Renderer::Pending | Renderer::Passthrough => Ok(None),
        };
        match result {
            Ok(Some((api, (width, height), seq))) => {
                self.backoff.succeed();
                link.note_draw(now, api, width, height, seq);
            }
            Ok(None) => {}
            Err(_) => {
                self.retire_renderer();
                self.backoff.fail(now);
                link.note_error(reason::RENDERER_FAILED);
            }
        }
    }

    fn create_renderer(
        &mut self,
        swap_chain: &IDXGISwapChain,
        snapshot: &Snapshot,
        link: &Link,
    ) -> Renderer {
        let output = format::output(
            DXGI_FORMAT(snapshot.format),
            snapshot.color_space,
            format::hdr_display(swap_chain),
        );
        match self.kind {
            Kind::Dx10 => {
                match unsafe { swap_chain.GetDevice::<ID3D10Device>() }
                    .and_then(|device| Dx10Renderer::new(device, output))
                {
                    Ok(renderer) => Renderer::Dx10(renderer),
                    Err(_) => {
                        self.backoff.fail(now_ms());
                        link.note_error(reason::RENDERER_FAILED);
                        Renderer::Pending
                    }
                }
            }
            Kind::Dx11 => {
                match unsafe { swap_chain.GetDevice::<ID3D11Device>() }
                    .and_then(|device| Dx11Renderer::new(device, output))
                {
                    Ok(renderer) => Renderer::Dx11(renderer),
                    Err(_) => {
                        self.backoff.fail(now_ms());
                        link.note_error(reason::RENDERER_FAILED);
                        Renderer::Pending
                    }
                }
            }
            Kind::Dx12 => {
                match unsafe { swap_chain.GetDevice::<ID3D12Device>() }
                    .and_then(|device| Dx12Renderer::new(device, output, snapshot.buffers))
                {
                    Ok(renderer) => Renderer::Dx12(renderer),
                    Err(_) => {
                        self.backoff.fail(now_ms());
                        link.note_error(reason::RENDERER_FAILED);
                        Renderer::Pending
                    }
                }
            }
            Kind::Unknown => Renderer::Passthrough,
        }
    }

    fn refresh_queue(&mut self, swap_chain: &IDXGISwapChain, link: &Link) -> bool {
        let current = self.queue.as_ref().map(|resolved| resolved.rank);
        if current.is_some_and(|rank| rank < evidence::ONLY_QUEUE) {
            return true;
        }
        let Ok(device) = (unsafe { swap_chain.GetDevice::<ID3D12Device>() }) else {
            return false;
        };
        match queue::resolve(swap_chain, &device) {
            Some(found) => {
                if current != Some(found.rank) {
                    link.note_queue_evidence(found.rank);
                }
                if current.is_none_or(|rank| found.rank <= rank) {
                    if self
                        .queue
                        .as_ref()
                        .is_some_and(|old| old.queue != found.queue)
                    {
                        self.retire_renderer();
                    }
                    self.queue = Some(found);
                }
                true
            }
            None if self.queue.is_some() => true,
            None => {
                link.note_error(reason::QUEUE_PENDING);
                link.note_queue_evidence(evidence::PENDING);
                false
            }
        }
    }

    fn before_resize(&self) {
        if let Renderer::Dx12(renderer) = &self.renderer {
            renderer.wait_idle(RESIZE_WAIT_MS);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dx10,
    Dx11,
    Dx12,
    Unknown,
}

impl Kind {
    fn detect(swap_chain: &IDXGISwapChain) -> Self {
        if unsafe { swap_chain.GetDevice::<ID3D12Device>() }.is_ok() {
            Self::Dx12
        } else if unsafe { swap_chain.GetDevice::<ID3D10Device>() }.is_ok() {
            Self::Dx10
        } else if unsafe { swap_chain.GetDevice::<ID3D11Device>() }.is_ok() {
            Self::Dx11
        } else {
            Self::Unknown
        }
    }

    fn api(self) -> Api {
        match self {
            Self::Dx10 => Api::Dx10,
            Self::Dx11 => Api::Dx11,
            Self::Dx12 => Api::Dx12,
            Self::Unknown => Api::None,
        }
    }

    fn passthrough_reason(self) -> Option<u32> {
        match self {
            Self::Unknown => Some(reason::UNSUPPORTED_SWAP_CHAIN),
            Self::Dx10 | Self::Dx11 | Self::Dx12 => None,
        }
    }
}

fn snapshot_of(
    description: &DXGI_SWAP_CHAIN_DESC,
    device: usize,
    color_space: Option<i32>,
) -> Snapshot {
    Snapshot {
        width: description.BufferDesc.Width,
        height: description.BufferDesc.Height,
        format: description.BufferDesc.Format.0,
        buffers: description.BufferCount,
        window: description.OutputWindow.0 as isize,
        device,
        color_space,
    }
}

fn entry_for(key: usize, now: u32) -> Option<Arc<Mutex<Entry>>> {
    let mut map = entries().try_lock().ok()?;
    Some(
        map.entry(key)
            .or_insert_with(|| Arc::new(Mutex::new(Entry::new(now))))
            .clone(),
    )
}

fn existing(key: usize) -> Option<Arc<Mutex<Entry>>> {
    entries().try_lock().ok()?.get(&key).cloned()
}

fn borrowed(this: &*mut c_void) -> Option<&IDXGISwapChain> {
    unsafe { IDXGISwapChain::from_raw_borrowed(this) }
}

pub(crate) fn before_present(this: *mut c_void, flags: u32) {
    let Some(link) = link() else {
        return;
    };
    let now = now_ms();
    if flags & DXGI_PRESENT_TEST.0 != 0 {
        return;
    }
    link.note_present(now, this as usize);
    let Some(swap_chain) = borrowed(&this) else {
        return;
    };
    let Some(entry) = entry_for(this as usize, now) else {
        return;
    };
    if let Ok(mut entry) = entry.try_lock() {
        entry.present(swap_chain, link, now);
    }
}

pub(crate) fn after_present(this: *mut c_void, result: HRESULT) {
    if result != DXGI_ERROR_DEVICE_REMOVED && result != DXGI_ERROR_DEVICE_RESET {
        return;
    }
    if let Some(entry) = existing(this as usize)
        && let Ok(mut entry) = entry.try_lock()
    {
        entry.reset();
        entry.snapshot = None;
        if let Some(link) = link() {
            link.note_error(reason::DEVICE_REMOVED);
        }
    }
}

pub(crate) fn before_resize(this: *mut c_void) {
    if let Some(entry) = existing(this as usize)
        && let Ok(mut entry) = entry.try_lock()
    {
        entry.before_resize();
        entry.source = None;
    }
}

pub(crate) fn invalidate_queue(this: *mut c_void) {
    if let Some(entry) = existing(this as usize)
        && let Ok(mut entry) = entry.try_lock()
    {
        entry.queue = None;
        entry.retire_renderer();
    }
}

pub(crate) fn source_size(this: *mut c_void, width: u32, height: u32) {
    if let Some(entry) = existing(this as usize)
        && let Ok(mut entry) = entry.try_lock()
    {
        entry.source = Some((width, height));
    }
}

pub(crate) fn prune(now: u32) -> u32 {
    let Ok(mut map) = entries().lock() else {
        return 0;
    };
    let stale: Vec<Arc<Mutex<Entry>>> = {
        let keys: Vec<usize> = map
            .iter()
            .filter(|(_, entry)| {
                entry
                    .try_lock()
                    .is_ok_and(|entry| now.wrapping_sub(entry.last_present_ms) > IDLE_PRUNE_MS)
            })
            .map(|(key, _)| *key)
            .collect();
        for key in &keys {
            queue::forget(*key);
        }
        keys.iter().filter_map(|key| map.remove(key)).collect()
    };
    let remaining = map.len() as u32;
    drop(map);
    for entry in stale {
        if let Ok(mut entry) = entry.lock() {
            entry.retire_renderer();
        }
    }
    Dx12Renderer::reap();
    queue::prune(now);
    remaining
}
