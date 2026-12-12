use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};

use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::PCWSTR;

const CHUNK_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn read<T: Copy>(address: usize) -> Option<T> {
    if address == 0 {
        return None;
    }
    let mut value = MaybeUninit::<T>::uninit();
    let mut done = 0usize;
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            value.as_mut_ptr() as *mut c_void,
            size_of::<T>(),
            Some(&mut done),
        )
    }
    .ok()?;
    (done == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

pub(crate) fn read_bytes(address: usize, buffer: &mut [u8]) -> bool {
    let mut done = 0usize;
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len(),
            Some(&mut done),
        )
    }
    .is_ok()
        && done == buffer.len()
}

#[cfg(target_arch = "x86_64")]
pub(crate) fn read_text(address: usize, limit: usize) -> Option<String> {
    if address == 0 {
        return None;
    }
    let mut bytes = Vec::new();
    for offset in 0..limit {
        let byte: u8 = read(address + offset)?;
        if byte == 0 {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        bytes.push(byte);
    }
    None
}

#[cfg(target_arch = "x86_64")]
pub(crate) fn rip(address: usize) -> Option<usize> {
    let displacement: i32 = read(address)?;
    Some(
        address
            .wrapping_add(4)
            .wrapping_add_signed(displacement as isize),
    )
}

pub(crate) struct Module {
    pub(crate) base: usize,
    pub(crate) size: usize,
}

pub(crate) fn main_module() -> Option<Module> {
    let base = unsafe { GetModuleHandleW(PCWSTR::null()) }.ok()?.0 as usize;
    let pe_offset: u32 = read(base + 0x3C)?;
    let signature: u32 = read(base + pe_offset as usize)?;
    if signature != 0x0000_4550 {
        return None;
    }
    let size: u32 = read(base + pe_offset as usize + 0x50)?;
    Some(Module {
        base,
        size: size as usize,
    })
}

pub(crate) fn executable_regions(module: &Module) -> Vec<(usize, usize)> {
    let end = module.base + module.size;
    let mut regions = Vec::new();
    let mut cursor = module.base;
    while cursor < end {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let written = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if written == 0 || info.RegionSize == 0 {
            break;
        }
        let start = info.BaseAddress as usize;
        let stop = (start + info.RegionSize).min(end);
        let protect = info.Protect.0;
        let executable = protect
            & (PAGE_EXECUTE_READ.0 | PAGE_EXECUTE_READWRITE.0 | PAGE_EXECUTE_WRITECOPY.0)
            != 0;
        let blocked = protect & (PAGE_GUARD.0 | PAGE_NOACCESS.0) != 0;
        if info.State == MEM_COMMIT && executable && !blocked && stop > start.max(cursor) {
            regions.push((start.max(cursor), stop));
        }
        cursor = stop.max(cursor + 1);
    }
    regions
}

pub(crate) struct Pattern {
    bytes: Vec<Option<u8>>,
    anchor: usize,
}

impl Pattern {
    pub(crate) fn parse(text: &str) -> Pattern {
        let bytes: Vec<Option<u8>> = text
            .split_whitespace()
            .map(|token| u8::from_str_radix(token, 16).ok())
            .collect();
        let anchor = bytes.iter().position(Option::is_some).unwrap_or(0);
        Pattern { bytes, anchor }
    }

    fn matches(&self, window: &[u8]) -> bool {
        self.bytes
            .iter()
            .zip(window)
            .all(|(expected, actual)| expected.is_none_or(|byte| byte == *actual))
    }

    fn find_in(&self, chunk: &[u8]) -> Option<usize> {
        let length = self.bytes.len();
        if chunk.len() < length {
            return None;
        }
        let first = self.bytes.get(self.anchor).copied().flatten()?;
        let last_start = chunk.len() - length;
        let mut offset = 0usize;
        while offset <= last_start {
            let search = &chunk[offset + self.anchor..=last_start + self.anchor];
            let found = search.iter().position(|byte| *byte == first)?;
            let start = offset + found;
            if self.matches(&chunk[start..start + length]) {
                return Some(start);
            }
            offset = start + 1;
        }
        None
    }
}

pub(crate) struct Scanner {
    regions: Vec<(usize, usize)>,
}

impl Scanner {
    pub(crate) fn new(module: &Module) -> Scanner {
        Scanner {
            regions: executable_regions(module),
        }
    }

    pub(crate) fn code_bytes(&self) -> usize {
        self.regions.iter().map(|(start, stop)| stop - start).sum()
    }

    pub(crate) fn find(&self, pattern: &str) -> Option<usize> {
        let pattern = Pattern::parse(pattern);
        let overlap = pattern.bytes.len().saturating_sub(1);
        let mut buffer = vec![0u8; CHUNK_BYTES + overlap];
        for &(start, stop) in &self.regions {
            let mut cursor = start;
            while cursor < stop {
                let length = (stop - cursor).min(CHUNK_BYTES + overlap);
                let chunk = &mut buffer[..length];
                if read_bytes(cursor, chunk)
                    && let Some(offset) = pattern.find_in(chunk)
                {
                    return Some(cursor + offset);
                }
                if cursor + length >= stop {
                    break;
                }
                cursor += CHUNK_BYTES;
            }
        }
        None
    }
}
