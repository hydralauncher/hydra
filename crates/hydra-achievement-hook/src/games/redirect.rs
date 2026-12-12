use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::System::Diagnostics::Debug::FlushInstructionCache;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_FREE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE,
    PAGE_PROTECTION_FLAGS, VirtualAlloc, VirtualProtect, VirtualQuery,
};
use windows::Win32::System::Threading::GetCurrentProcess;

use crate::memory::{executable_regions, main_module, read, read_bytes, rip};

const CALL: u8 = 0xE8;
const STUB_BYTES: usize = 16;
const PAGE_BYTES: usize = 0x1000;
const GRANULARITY: usize = 0x1_0000;
const REACH: usize = 0x7FF0_0000;
const CAVE_BYTE: u8 = 0xCC;
const CHUNK_BYTES: usize = 1024 * 1024;

struct Stubs {
    page: usize,
    used: usize,
}

static STUBS: Mutex<Vec<Stubs>> = Mutex::new(Vec::new());
static CAVES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static REDIRECTS: Mutex<Option<HashMap<usize, (usize, i32)>>> = Mutex::new(None);

pub(super) fn redirect(site: usize, detour: *mut c_void) -> Result<usize, String> {
    if read::<u8>(site) != Some(CALL) {
        return Err(format!("{site:#x} is not a call"));
    }
    let target = rip(site + 1).ok_or_else(|| format!("the call at {site:#x} is unreadable"))?;
    let previous: i32 =
        read(site + 1).ok_or_else(|| format!("the call at {site:#x} is unreadable"))?;
    let after = site + 5;
    let stub = stub_near(after).ok_or_else(|| format!("no room for a jump near {site:#x}"))?;
    write_jump(stub, detour as usize)?;
    let displacement = i32::try_from(stub as i64 - after as i64)
        .map_err(|_| format!("the jump at {stub:#x} is out of reach of {site:#x}"))?;
    patch(site + 1, &displacement.to_le_bytes())?;
    REDIRECTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(target, (site, previous));
    Ok(target)
}

pub(super) fn restore(target: usize) -> Option<Result<(), String>> {
    let (site, previous) = REDIRECTS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_mut()?
        .remove(&target)?;
    Some(patch(site + 1, &previous.to_le_bytes()))
}

fn reachable(from: usize, to: usize) -> bool {
    from.abs_diff(to) < REACH
}

fn stub_near(origin: usize) -> Option<usize> {
    let mut stubs = STUBS.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(stubs) = stubs
        .iter_mut()
        .find(|stubs| reachable(origin, stubs.page) && stubs.used + STUB_BYTES <= PAGE_BYTES)
    {
        let stub = stubs.page + stubs.used;
        stubs.used += STUB_BYTES;
        return Some(stub);
    }
    if let Some(page) = allocate_near(origin) {
        stubs.push(Stubs {
            page,
            used: STUB_BYTES,
        });
        return Some(page);
    }
    drop(stubs);
    cave_near(origin)
}

fn region(address: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let mut info = MEMORY_BASIC_INFORMATION::default();
    let written = unsafe {
        VirtualQuery(
            Some(address as *const c_void),
            &mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    (written != 0 && info.RegionSize != 0).then_some(info)
}

fn try_allocate(address: usize) -> Option<usize> {
    let page = unsafe {
        VirtualAlloc(
            Some(address as *const c_void),
            PAGE_BYTES,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    };
    (!page.is_null()).then_some(page as usize)
}

fn allocate_near(origin: usize) -> Option<usize> {
    let low = origin.saturating_sub(REACH).max(GRANULARITY);
    let high = origin.saturating_add(REACH);
    let mut cursor = origin.next_multiple_of(GRANULARITY);
    while cursor < high {
        let Some(info) = region(cursor) else {
            break;
        };
        if info.State == MEM_FREE
            && reachable(origin, cursor)
            && let Some(page) = try_allocate(cursor)
        {
            return Some(page);
        }
        let end = info.BaseAddress as usize + info.RegionSize;
        cursor = end.next_multiple_of(GRANULARITY).max(cursor + GRANULARITY);
    }
    let mut cursor = (origin - origin % GRANULARITY).checked_sub(GRANULARITY)?;
    while cursor > low {
        let info = region(cursor)?;
        if info.State == MEM_FREE
            && reachable(origin, cursor)
            && let Some(page) = try_allocate(cursor)
        {
            return Some(page);
        }
        let next = (info.BaseAddress as usize)
            .min(cursor)
            .checked_sub(GRANULARITY)?;
        cursor = next - next % GRANULARITY;
    }
    None
}

fn cave_near(origin: usize) -> Option<usize> {
    let module = main_module()?;
    let mut caves = CAVES.lock().unwrap_or_else(|error| error.into_inner());
    let mut buffer = vec![0u8; CHUNK_BYTES];
    for (start, stop) in executable_regions(&module) {
        let mut cursor = start;
        while cursor < stop {
            let length = (stop - cursor).min(CHUNK_BYTES);
            let chunk = &mut buffer[..length];
            if !read_bytes(cursor, chunk) {
                break;
            }
            let mut run = 0usize;
            for (offset, byte) in chunk.iter().enumerate() {
                run = if *byte == CAVE_BYTE { run + 1 } else { 0 };
                if run < STUB_BYTES + 2 {
                    continue;
                }
                let stub = (cursor + offset + 1 - STUB_BYTES).next_multiple_of(2);
                let end = cursor + offset + 1;
                if stub + STUB_BYTES <= end
                    && reachable(origin, stub)
                    && !caves
                        .iter()
                        .any(|used| used.abs_diff(stub) < STUB_BYTES * 2)
                {
                    caves.push(stub);
                    return Some(stub);
                }
            }
            if cursor + length >= stop {
                break;
            }
            cursor += length - STUB_BYTES * 2;
        }
    }
    None
}

fn write_jump(stub: usize, destination: usize) -> Result<(), String> {
    let mut bytes = [CAVE_BYTE; STUB_BYTES];
    bytes[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
    bytes[6..14].copy_from_slice(&(destination as u64).to_le_bytes());
    patch(stub, &bytes)
}

fn patch(address: usize, bytes: &[u8]) -> Result<(), String> {
    let mut previous = PAGE_PROTECTION_FLAGS::default();
    unsafe {
        VirtualProtect(
            address as *const c_void,
            bytes.len(),
            PAGE_EXECUTE_READWRITE,
            &mut previous,
        )
    }
    .map_err(|error| format!("could not unprotect {address:#x}: {error}"))?;
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len()) };
    let mut ignored = PAGE_PROTECTION_FLAGS::default();
    let _ = unsafe {
        VirtualProtect(
            address as *const c_void,
            bytes.len(),
            previous,
            &mut ignored,
        )
    };
    let _ = unsafe {
        FlushInstructionCache(
            GetCurrentProcess(),
            Some(address as *const c_void),
            bytes.len(),
        )
    };
    Ok(())
}
