use std::ffi::c_void;

use hydra_overlay_protocol::{MODULE_PATH_UNITS, ModuleStamp};
use windows::Win32::Foundation::{HMODULE, MAX_PATH};
use windows::Win32::System::Diagnostics::Debug::IMAGE_NT_HEADERS64;
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW, GetModuleHandleW,
};
use windows::Win32::System::SystemServices::{IMAGE_DOS_HEADER, IMAGE_DOS_SIGNATURE};
use windows::core::PCWSTR;

const NT_SIGNATURE: u32 = 0x0000_4550;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleIdentity {
    pub path: Vec<u16>,
    pub stamp: ModuleStamp,
}

#[derive(Clone, Debug)]
pub struct Located {
    pub identity: ModuleIdentity,
    pub rva: u32,
}

pub fn stamp_of(module: HMODULE) -> Option<ModuleStamp> {
    let base = module.0.cast::<u8>();
    if base.is_null() {
        return None;
    }
    let dos = unsafe { base.cast::<IMAGE_DOS_HEADER>().read_unaligned() };
    if dos.e_magic != IMAGE_DOS_SIGNATURE || dos.e_lfanew <= 0 {
        return None;
    }
    let headers = unsafe {
        base.add(dos.e_lfanew as usize)
            .cast::<IMAGE_NT_HEADERS64>()
            .read_unaligned()
    };
    if headers.Signature != NT_SIGNATURE {
        return None;
    }
    Some(ModuleStamp {
        time_date_stamp: headers.FileHeader.TimeDateStamp,
        size_of_image: headers.OptionalHeader.SizeOfImage,
    })
}

pub fn path_of(module: HMODULE) -> Option<Vec<u16>> {
    let mut buffer = vec![0u16; (MAX_PATH as usize).max(MODULE_PATH_UNITS)];
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    (length > 0 && length < buffer.len()).then(|| {
        buffer.truncate(length);
        buffer
    })
}

pub fn locate(address: usize) -> Option<Located> {
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(address as *const u16),
            &mut module,
        )
    }
    .ok()?;
    let base = module.0 as usize;
    Some(Located {
        identity: ModuleIdentity {
            path: path_of(module)?,
            stamp: stamp_of(module)?,
        },
        rva: u32::try_from(address.checked_sub(base)?).ok()?,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Loaded(HMODULE),
    Absent,
    Mismatch,
}

pub fn resolve(identity: &ModuleIdentity) -> Resolution {
    let mut path = identity.path.clone();
    path.push(0);
    let Ok(module) = (unsafe { GetModuleHandleW(PCWSTR(path.as_ptr())) }) else {
        return Resolution::Absent;
    };
    if stamp_of(module) == Some(identity.stamp) {
        Resolution::Loaded(module)
    } else {
        Resolution::Mismatch
    }
}

pub fn address_of(module: HMODULE, rva: u32) -> *mut c_void {
    unsafe { module.0.cast::<u8>().add(rva as usize).cast() }
}
