use std::path::{Path, PathBuf};

use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, TH32CS_SNAPMODULE,
    TH32CS_SNAPMODULE32,
};
use windows::Win32::System::SystemInformation::{
    GetSystemWow64DirectoryW, IMAGE_FILE_MACHINE_I386,
};

use crate::error::InjectError;
use crate::probe::{ProcessHandle, machine_of};

const FORWARD_DEPTH: usize = 4;

pub(crate) fn ensure_x86(process: &ProcessHandle) -> Result<(), InjectError> {
    if machine_of(process.handle())? == IMAGE_FILE_MACHINE_I386 {
        Ok(())
    } else {
        Err(InjectError::Unsupported)
    }
}

struct RemoteModule {
    base: usize,
    path: PathBuf,
}

fn wide(text: &[u16]) -> String {
    let length = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..length])
}

fn modules(pid: u32) -> Result<Vec<RemoteModule>, InjectError> {
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) }
            .map(ProcessHandle::from_raw)
            .map_err(InjectError::windows("CreateToolhelp32Snapshot"))?;
    let mut entry = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    let mut more = unsafe { Module32FirstW(snapshot.handle(), &mut entry) };
    while more.is_ok() {
        found.push(RemoteModule {
            base: entry.modBaseAddr as usize,
            path: PathBuf::from(wide(&entry.szExePath)),
        });
        more = unsafe { Module32NextW(snapshot.handle(), &mut entry) };
    }
    Ok(found)
}

fn wow64_folder() -> Option<PathBuf> {
    let mut buffer = [0u16; 512];
    let length = unsafe { GetSystemWow64DirectoryW(Some(&mut buffer)) } as usize;
    (length > 0 && length < buffer.len()).then(|| PathBuf::from(wide(&buffer[..length])))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

fn find_module<'a>(
    modules: &'a [RemoteModule],
    folder: &Path,
    name: &str,
) -> Option<&'a RemoteModule> {
    modules.iter().find(|module| {
        module
            .path
            .file_name()
            .is_some_and(|file| file.to_string_lossy().eq_ignore_ascii_case(name))
            && module
                .path
                .parent()
                .is_some_and(|parent| same_folder(parent, folder))
    })
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn file_offset(bytes: &[u8], rva: u32) -> Option<usize> {
    let header = u32_at(bytes, 0x3C)? as usize;
    let sections = u16_at(bytes, header + 6)? as usize;
    let optional = u16_at(bytes, header + 20)? as usize;
    let table = header + 24 + optional;
    (0..sections).find_map(|index| {
        let section = table + index * 40;
        let virtual_size = u32_at(bytes, section + 8)?;
        let address = u32_at(bytes, section + 12)?;
        let raw_size = u32_at(bytes, section + 16)?;
        let raw = u32_at(bytes, section + 20)?;
        let span = virtual_size.max(raw_size);
        (rva >= address && rva < address + span).then(|| (raw + (rva - address)) as usize)
    })
}

fn text_at(bytes: &[u8], offset: usize) -> Option<&str> {
    let tail = bytes.get(offset..)?;
    let end = tail.iter().position(|byte| *byte == 0)?;
    std::str::from_utf8(&tail[..end]).ok()
}

enum Export {
    Address(u32),
    Forward(String),
}

fn export(bytes: &[u8], name: &str) -> Option<Export> {
    if u16_at(bytes, 0)? != 0x5A4D {
        return None;
    }
    let header = u32_at(bytes, 0x3C)? as usize;
    if u32_at(bytes, header)? != 0x0000_4550 || u16_at(bytes, header + 24)? != 0x010B {
        return None;
    }
    let directory = u32_at(bytes, header + 24 + 96)?;
    let directory_size = u32_at(bytes, header + 24 + 100)?;
    let exports = file_offset(bytes, directory)?;
    let count = u32_at(bytes, exports + 24)? as usize;
    let functions = file_offset(bytes, u32_at(bytes, exports + 28)?)?;
    let names = file_offset(bytes, u32_at(bytes, exports + 32)?)?;
    let ordinals = file_offset(bytes, u32_at(bytes, exports + 36)?)?;
    let index = (0..count).find(|index| {
        u32_at(bytes, names + index * 4)
            .and_then(|rva| file_offset(bytes, rva))
            .and_then(|offset| text_at(bytes, offset))
            == Some(name)
    })?;
    let ordinal = u16_at(bytes, ordinals + index * 2)? as usize;
    let rva = u32_at(bytes, functions + ordinal * 4)?;
    if rva >= directory && rva < directory + directory_size {
        let target = text_at(bytes, file_offset(bytes, rva)?)?;
        return Some(Export::Forward(target.to_string()));
    }
    Some(Export::Address(rva))
}

fn resolve(
    modules: &[RemoteModule],
    folder: &Path,
    module: &str,
    function: &str,
    depth: usize,
) -> Option<usize> {
    let remote = find_module(modules, folder, module)?;
    let bytes = std::fs::read(&remote.path).ok()?;
    match export(&bytes, function)? {
        Export::Address(rva) => Some(remote.base + rva as usize),
        Export::Forward(target) if depth > 0 => {
            let (library, name) = target.split_once('.')?;
            let library = if library.contains('.') {
                library.to_string()
            } else {
                format!("{library}.dll")
            };
            resolve(modules, folder, &library, name, depth - 1)
        }
        Export::Forward(_) => None,
    }
}

pub(crate) fn load_library_address(pid: u32) -> Result<usize, InjectError> {
    let folder = wow64_folder().ok_or(InjectError::Unsupported)?;
    let modules = modules(pid)?;
    if find_module(&modules, &folder, "kernel32.dll").is_none() {
        return Err(InjectError::NotReady);
    }
    resolve(
        &modules,
        &folder,
        "kernel32.dll",
        "LoadLibraryW",
        FORWARD_DEPTH,
    )
    .filter(|address| *address != 0 && *address <= u32::MAX as usize)
    .ok_or(InjectError::NotReady)
}
