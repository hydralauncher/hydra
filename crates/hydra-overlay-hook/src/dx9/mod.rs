mod hooks;
mod renderer;

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hydra_overlay_protocol::{Api, reason};
use windows::Win32::Graphics::Direct3D9::{
    D3DBACKBUFFER_TYPE_MONO, IDirect3DDevice9, IDirect3DSwapChain9,
};
use windows::core::Interface;

use crate::clock::now_ms;
use crate::link::{Link, link};
use hydra_overlay_client::backoff::Backoff;
use hydra_overlay_client::frame;
use renderer::Renderer;

pub(crate) use hooks::Installation;

const DORMANT_AFTER_MS: u32 = 5000;
const FIRST_BACKOFF_MS: u32 = 1000;
const LONGEST_BACKOFF_MS: u32 = 60_000;

type Entries = Mutex<HashMap<usize, Arc<Mutex<Entry>>>>;

static ENTRIES: OnceLock<Entries> = OnceLock::new();
static HOLDING: AtomicUsize = AtomicUsize::new(0);

fn entries() -> &'static Entries {
    ENTRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

struct Entry {
    renderer: Option<Renderer>,
    held: u32,
    size: (u32, u32),
    last_present_ms: u32,
    backoff: Backoff,
}

fn references(device: &IDirect3DDevice9) -> u32 {
    let raw = device.as_raw();
    let table = device.vtable();
    unsafe {
        (table.base__.AddRef)(raw);
        hooks::release_original(raw).unwrap_or_else(|| (table.base__.Release)(raw))
    }
}

impl Entry {
    fn new(now: u32) -> Self {
        Self {
            renderer: None,
            held: 0,
            size: (0, 0),
            last_present_ms: now,
            backoff: Backoff::new(FIRST_BACKOFF_MS, LONGEST_BACKOFF_MS),
        }
    }

    fn discard(&mut self) {
        self.held = 0;
        if let Some(renderer) = self.renderer.take() {
            HOLDING.fetch_sub(1, Ordering::AcqRel);
            drop(renderer);
        }
    }

    fn present(
        &mut self,
        device: &IDirect3DDevice9,
        swap_chain: Option<&IDirect3DSwapChain9>,
        link: &Link,
        now: u32,
    ) {
        self.last_present_ms = now;
        let target = unsafe {
            match swap_chain {
                Some(swap_chain) => swap_chain.GetBackBuffer(0, D3DBACKBUFFER_TYPE_MONO),
                None => device.GetBackBuffer(0, 0, D3DBACKBUFFER_TYPE_MONO),
            }
        };
        let Ok(target) = target else {
            return;
        };
        let Some(size) = renderer::size_of_surface(&target) else {
            return;
        };
        if self.size != size {
            self.size = size;
            link.note_api(Api::Dx9, size.0, size.1);
        }
        if !link.drawable(now)
            || link.yields_to_vulkan(now)
            || link.yields_to_gl(now)
            || !self.backoff.ready(now)
            || unsafe { device.TestCooperativeLevel() }.is_err()
        {
            return;
        }
        let Some(frame) = frame::current(link.view()) else {
            return;
        };
        if !self
            .renderer
            .as_ref()
            .is_some_and(|renderer| renderer.fits(&frame))
        {
            self.discard();
            let before = references(device);
            match Renderer::new(device, &frame) {
                Ok(renderer) => {
                    self.held = references(device).saturating_sub(before);
                    self.renderer = Some(renderer);
                    HOLDING.fetch_add(1, Ordering::AcqRel);
                }
                Err(_) => {
                    self.backoff.fail(now);
                    link.note_error(reason::RENDERER_FAILED);
                    return;
                }
            }
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        match renderer.draw(device, &target, &frame, size) {
            Ok(()) => {
                self.backoff.succeed();
                link.note_draw(now, Api::Dx9, size.0, size.1, frame.seq);
            }
            Err(_) => {
                self.discard();
                self.backoff.fail(now);
                link.note_error(reason::RENDERER_FAILED);
            }
        }
    }
}

fn existing(device: usize) -> Option<Arc<Mutex<Entry>>> {
    entries().try_lock().ok()?.get(&device).cloned()
}

fn before_present(device: *mut c_void, swap_chain: Option<&IDirect3DSwapChain9>) {
    let Some(link) = link() else {
        return;
    };
    let now = now_ms();
    let target = swap_chain.map_or(device, Interface::as_raw);
    link.note_present(now, target as usize);
    let Some(borrowed) = (unsafe { IDirect3DDevice9::from_raw_borrowed(&device) }) else {
        return;
    };
    let entry = {
        let Ok(mut map) = entries().try_lock() else {
            return;
        };
        map.entry(device as usize)
            .or_insert_with(|| Arc::new(Mutex::new(Entry::new(now))))
            .clone()
    };
    if let Ok(mut entry) = entry.try_lock() {
        entry.present(borrowed, swap_chain, link, now);
    }
}

fn before_reset(device: *mut c_void) {
    if let Some(entry) = existing(device as usize)
        && let Ok(mut entry) = entry.lock()
    {
        entry.discard();
        entry.size = (0, 0);
    }
}

fn after_release(device: *mut c_void, remaining: u32) -> u32 {
    if remaining == 0 {
        if let Ok(mut map) = entries().try_lock() {
            map.remove(&(device as usize));
        }
        return 0;
    }
    if HOLDING.load(Ordering::Acquire) == 0 {
        return remaining;
    }
    let Some(entry) = existing(device as usize) else {
        return remaining;
    };
    let Ok(mut entry) = entry.try_lock() else {
        return remaining;
    };
    if entry.held == 0 || remaining != entry.held {
        return remaining;
    }
    entry.discard();
    drop(entry);
    if let Ok(mut map) = entries().try_lock() {
        map.remove(&(device as usize));
    }
    0
}

pub(crate) fn active(now: u32) -> u32 {
    let Ok(map) = entries().lock() else {
        return 0;
    };
    map.values()
        .filter(|entry| {
            entry.try_lock().map_or(true, |entry| {
                now.wrapping_sub(entry.last_present_ms) <= DORMANT_AFTER_MS
            })
        })
        .count() as u32
}
