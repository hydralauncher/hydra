use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use hydra_overlay_protocol::evidence;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, ID3D12CommandQueue, ID3D12Device,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};
use windows::core::{IUnknown, Interface};

use crate::clock::now_ms;
use crate::guard;

const SCAN_WORDS: usize = 512;
const LIMIT: usize = 64;
const IDLE_MS: u32 = 10_000;

thread_local! {
    static LAST: Cell<usize> = const { Cell::new(0) };
}

struct Known {
    queue: ID3D12CommandQueue,
    device: usize,
    direct: bool,
    seen_ms: u32,
}

#[derive(Default)]
struct State {
    creations: HashMap<usize, (u32, ID3D12CommandQueue)>,
    presenting: HashMap<usize, ID3D12CommandQueue>,
    presented: HashMap<usize, ID3D12CommandQueue>,
    known: HashMap<usize, Known>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub(crate) struct Resolved {
    pub(crate) rank: u32,
    pub(crate) queue: ID3D12CommandQueue,
}

fn with_state<R>(work: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut guard = STATE.try_lock().ok()?;
    Some(work(guard.get_or_insert_with(State::default)))
}

fn queue_from(pointer: *mut c_void) -> Option<ID3D12CommandQueue> {
    unsafe { IUnknown::from_raw_borrowed(&pointer) }?
        .cast()
        .ok()
}

fn identity(unknown: &IUnknown) -> Option<usize> {
    unknown
        .cast::<IUnknown>()
        .ok()
        .map(|identity| identity.as_raw() as usize)
}

fn device_of(queue: &ID3D12CommandQueue) -> Option<usize> {
    let mut device: Option<ID3D12Device> = None;
    unsafe { queue.GetDevice(&mut device) }.ok()?;
    identity(&device?.cast().ok()?)
}

fn is_direct(queue: &ID3D12CommandQueue) -> bool {
    unsafe { queue.GetDesc() }.Type == D3D12_COMMAND_LIST_TYPE_DIRECT
}

fn usable(queue: &ID3D12CommandQueue, device: usize) -> bool {
    is_direct(queue) && device_of(queue) == Some(device)
}

pub(crate) fn record_creation(queue_pointer: *mut c_void, swap_chain: *mut c_void) {
    if queue_pointer.is_null() || swap_chain.is_null() {
        return;
    }
    let Some(queue) = queue_from(queue_pointer) else {
        return;
    };
    with_state(|state| {
        if state.creations.len() >= LIMIT {
            state.creations.clear();
        }
        state
            .creations
            .insert(swap_chain as usize, (evidence::CREATE_SWAP_CHAIN, queue));
    });
}

pub(crate) fn record_present_queue(swap_chain: *mut c_void, queues: *const *mut c_void) {
    if swap_chain.is_null() || queues.is_null() {
        return;
    }
    let first = unsafe { queues.read() };
    let Some(queue) = queue_from(first) else {
        return;
    };
    with_state(|state| {
        if state.creations.len() >= LIMIT {
            state.creations.clear();
        }
        state
            .creations
            .insert(swap_chain as usize, (evidence::RESIZE_BUFFERS1, queue));
    });
}

pub(crate) fn observe(pointer: *mut c_void) {
    let address = pointer as usize;
    if LAST.try_with(Cell::get).unwrap_or(0) == address
        && guard::presenting() == 0
        && !guard::has_presented()
    {
        return;
    }
    let _ = LAST.try_with(|last| last.set(address));
    let Some(queue) = queue_from(pointer) else {
        return;
    };
    let presenting = guard::presenting();
    let presented = guard::take_presented();
    with_state(|state| {
        if state.known.len() >= LIMIT {
            state.known.clear();
        }
        let known = state.known.entry(address).or_insert_with(|| Known {
            device: device_of(&queue).unwrap_or(0),
            direct: is_direct(&queue),
            queue: queue.clone(),
            seen_ms: 0,
        });
        known.seen_ms = now_ms();
        if !known.direct {
            return;
        }
        if presenting != 0 {
            state.presenting.insert(presenting, queue);
        } else if presented != 0 {
            state.presented.insert(presented, queue);
        }
        if state.presenting.len() >= LIMIT {
            state.presenting.clear();
        }
        if state.presented.len() >= LIMIT {
            state.presented.clear();
        }
    });
}

pub(crate) fn resolve(swap_chain: &IDXGISwapChain, device: &ID3D12Device) -> Option<Resolved> {
    let device_identity = identity(&device.cast().ok()?)?;
    let key = swap_chain.as_raw() as usize;
    if let Ok(queue) = unsafe { swap_chain.GetDevice::<ID3D12CommandQueue>() }
        && usable(&queue, device_identity)
    {
        return Some(Resolved {
            rank: evidence::SWAP_CHAIN_DEVICE,
            queue,
        });
    }
    with_state(|state| {
        if let Some((rank, queue)) = state.creations.get(&key)
            && usable(queue, device_identity)
        {
            return Some(Resolved {
                rank: *rank,
                queue: queue.clone(),
            });
        }
        if let Some(queue) = state.presenting.get(&key)
            && usable(queue, device_identity)
        {
            return Some(Resolved {
                rank: evidence::PRESENT_SUBMISSION,
                queue: queue.clone(),
            });
        }
        let candidates: Vec<&Known> = state
            .known
            .values()
            .filter(|known| known.direct && known.device == device_identity)
            .collect();
        match candidates.as_slice() {
            [only] => {
                return Some(Resolved {
                    rank: evidence::ONLY_QUEUE,
                    queue: only.queue.clone(),
                });
            }
            [_, _, ..] => {
                if let Some(found) = candidates
                    .iter()
                    .find(|known| contains_pointer(key, known.queue.as_raw() as usize))
                {
                    return Some(Resolved {
                        rank: evidence::POINTER_SCAN,
                        queue: found.queue.clone(),
                    });
                }
            }
            [] => {}
        }
        state
            .presented
            .get(&key)
            .filter(|queue| usable(queue, device_identity))
            .map(|queue| Resolved {
                rank: evidence::FIRST_SUBMISSION,
                queue: queue.clone(),
            })
    })
    .flatten()
}

pub(crate) fn forget(swap_chain: usize) {
    with_state(|state| {
        state.creations.remove(&swap_chain);
        state.presenting.remove(&swap_chain);
        state.presented.remove(&swap_chain);
    });
}

pub(crate) fn prune(now: u32) {
    with_state(|state| {
        state
            .known
            .retain(|_, known| now.wrapping_sub(known.seen_ms) <= IDLE_MS);
    });
}

fn contains_pointer(object: usize, target: usize) -> bool {
    let length = SCAN_WORDS * size_of::<usize>();
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let queried = unsafe {
        VirtualQuery(
            Some(object as *const c_void),
            &mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    let readable = queried != 0
        && info.State == MEM_COMMIT
        && info.Protect.0 & (PAGE_NOACCESS.0 | PAGE_GUARD.0) == 0
        && (info.BaseAddress as usize + info.RegionSize).saturating_sub(object) >= length;
    readable
        && (0..SCAN_WORDS)
            .any(|index| unsafe { (object as *const usize).add(index).read() } == target)
}
