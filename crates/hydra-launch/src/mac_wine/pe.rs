//! What a Windows executable is built for, from its PE header.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MACHINE_I386: u16 = 0x014c;
const MACHINE_ARMNT: u16 = 0x01c4;
const MACHINE_AMD64: u16 = 0x8664;
const MACHINE_ARM64: u16 = 0xaa64;

const OPTIONAL_MAGIC_PE32: u16 = 0x010b;
/// Where the data directories start in a PE32 optional header, and the
/// entry that points at the .NET header.
const PE32_DIRECTORIES: usize = 96;
const PE32_PLUS_DIRECTORIES: usize = 112;
const IMPORT_DIRECTORY: usize = 1;
const DELAY_IMPORT_DIRECTORY: usize = 13;
/// More than any real program has.
const MAX_IMPORTS: u64 = 4096;
const CLR_DIRECTORY: usize = 14;
const SECTION_SIZE: usize = 40;
const CLR_FLAGS_OFFSET: usize = 16;
const CLR_IL_ONLY: u32 = 0x1;
const CLR_32BIT_REQUIRED: u32 = 0x2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86,
    X64,
    Arm64,
    /// .NET code that runs as a 64-bit process on a 64-bit Windows, though
    /// its header says i386.
    AnyCpu,
    Other(u16),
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

fn read_at(file: &mut File, offset: u64, length: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = vec![0; length];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// The architecture of the executable, or None for a file that isn't a PE
/// image (Wine then says what is wrong with it).
pub fn arch(path: &Path) -> Option<Arch> {
    let mut file = File::open(path).ok()?;
    let dos = read_at(&mut file, 0, 64)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe = u64::from(u32_at(&dos, 0x3c)?);
    // the signature and the COFF header
    let header = read_at(&mut file, pe, 24)?;
    if &header[..4] != b"PE\0\0" {
        return None;
    }
    Some(match u16_at(&header, 4)? {
        MACHINE_AMD64 => Arch::X64,
        MACHINE_ARM64 => Arch::Arm64,
        MACHINE_I386 if is_any_cpu(&mut file, pe, &header).unwrap_or(false) => Arch::AnyCpu,
        MACHINE_I386 | MACHINE_ARMNT => Arch::X86,
        other => Arch::Other(other),
    })
}

fn is_any_cpu(file: &mut File, pe: u64, header: &[u8]) -> Option<bool> {
    let sections = usize::from(u16_at(header, 6)?);
    let optional_size = usize::from(u16_at(header, 20)?);
    let optional = read_at(file, pe + 24, optional_size)?;
    if u16_at(&optional, 0)? != OPTIONAL_MAGIC_PE32 {
        return Some(false);
    }
    let clr_rva = u32_at(&optional, PE32_DIRECTORIES + CLR_DIRECTORY * 8)?;
    if clr_rva == 0 {
        return Some(false);
    }
    let table = read_at(
        file,
        pe + 24 + optional_size as u64,
        sections * SECTION_SIZE,
    )?;
    let clr = table.chunks_exact(SECTION_SIZE).find_map(|section| {
        let (address, raw_size) = (u32_at(section, 12)?, u32_at(section, 16)?);
        let offset = clr_rva.checked_sub(address)?;
        (offset < raw_size).then_some(u64::from(u32_at(section, 20)?) + u64::from(offset))
    })?;
    let flags = u32_at(&read_at(file, clr, 20)?, CLR_FLAGS_OFFSET)?;
    Some(flags & CLR_IL_ONLY != 0 && flags & CLR_32BIT_REQUIRED == 0)
}

/// The DLLs an image names, in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imports {
    /// Loaded with the program.
    pub now: Vec<String>,
    /// Loaded when first called, if ever.
    pub delayed: Vec<String>,
}

/// The DLLs the image imports; nothing for a file that isn't a PE image.
pub fn imports(path: &Path) -> Imports {
    read_imports(path).unwrap_or_default()
}

fn read_imports(path: &Path) -> Option<Imports> {
    let mut file = File::open(path).ok()?;
    let dos = read_at(&mut file, 0, 64)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe = u64::from(u32_at(&dos, 0x3c)?);
    let header = read_at(&mut file, pe, 24)?;
    if &header[..4] != b"PE\0\0" {
        return None;
    }
    let optional_size = usize::from(u16_at(&header, 20)?);
    let optional = read_at(&mut file, pe + 24, optional_size)?;
    let directories = if u16_at(&optional, 0)? == OPTIONAL_MAGIC_PE32 {
        PE32_DIRECTORIES
    } else {
        PE32_PLUS_DIRECTORIES
    };
    let sections = read_at(
        &mut file,
        pe + 24 + optional_size as u64,
        usize::from(u16_at(&header, 6)?) * SECTION_SIZE,
    )?;
    // where an address of the loaded image is in the file
    let offset = |rva: u32| {
        sections.chunks_exact(SECTION_SIZE).find_map(|section| {
            let inside = rva.checked_sub(u32_at(section, 12)?)?;
            (inside < u32_at(section, 16)?)
                .then_some(u64::from(u32_at(section, 20)?) + u64::from(inside))
        })
    };
    // both tables end with an empty entry; the name is a field of each
    let mut names = |directory: usize, entry_size: usize, name_field: usize| {
        let mut found = Vec::new();
        let table = u32_at(&optional, directories + directory * 8)
            .filter(|rva| *rva != 0)
            .and_then(offset);
        for index in 0..table.map_or(0, |_| MAX_IMPORTS) {
            let at = table.unwrap_or_default() + index * entry_size as u64;
            let name = read_at(&mut file, at, entry_size)
                .and_then(|entry| u32_at(&entry, name_field))
                .filter(|rva| *rva != 0)
                .and_then(offset)
                .and_then(|at| read_name(&mut file, at));
            match name {
                Some(name) => found.push(name),
                None => break,
            }
        }
        found
    };
    Some(Imports {
        now: names(IMPORT_DIRECTORY, 20, 12),
        delayed: names(DELAY_IMPORT_DIRECTORY, 32, 4),
    })
}

fn read_name(file: &mut File, offset: u64) -> Option<String> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(256).read_to_end(&mut bytes).ok()?;
    let end = bytes.iter().position(|byte| *byte == 0)?;
    Some(String::from_utf8_lossy(&bytes[..end]).to_lowercase())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PE file with only its headers: `clr` holds the .NET flags.
    pub(crate) fn image(machine: u16, clr: Option<u32>) -> Vec<u8> {
        let mut bytes = vec![0_u8; 0x400];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        bytes[0x86..0x88].copy_from_slice(&1_u16.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&224_u16.to_le_bytes());
        let optional = 0x98;
        bytes[optional..optional + 2].copy_from_slice(&OPTIONAL_MAGIC_PE32.to_le_bytes());
        let section = optional + 224;
        bytes[section + 12..section + 16].copy_from_slice(&0x2000_u32.to_le_bytes());
        bytes[section + 16..section + 20].copy_from_slice(&0x200_u32.to_le_bytes());
        bytes[section + 20..section + 24].copy_from_slice(&0x200_u32.to_le_bytes());
        if let Some(flags) = clr {
            let entry = optional + PE32_DIRECTORIES + CLR_DIRECTORY * 8;
            bytes[entry..entry + 4].copy_from_slice(&0x2008_u32.to_le_bytes());
            let header = 0x208 + CLR_FLAGS_OFFSET;
            bytes[header..header + 4].copy_from_slice(&flags.to_le_bytes());
        }
        bytes
    }

    /// A 64-bit image that imports these DLLs.
    pub(crate) fn importing(now: &[&str], delayed: &[&str]) -> Vec<u8> {
        let mut bytes = image(MACHINE_AMD64, None);
        bytes.resize(0x2200, 0);
        let mut put = |at: usize, value: u32| {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        };
        // the section holds 0x2000..0x4000 of the image at 0x200 of the file
        put(0x98, 0x020b);
        put(0x98 + 224 + 16, 0x2000);
        let mut texts = Vec::new();
        for (directory, entry_size, field, table, dlls) in [
            (IMPORT_DIRECTORY, 20, 12, 0x2000, now),
            (DELAY_IMPORT_DIRECTORY, 32, 4, 0x2800, delayed),
        ] {
            put(
                0x98 + PE32_PLUS_DIRECTORIES + directory * 8,
                if dlls.is_empty() { 0 } else { table as u32 },
            );
            for (index, dll) in dlls.iter().enumerate() {
                let name = table + 0x400 + index * 0x40;
                put(
                    table - 0x2000 + 0x200 + index * entry_size + field,
                    name as u32,
                );
                texts.push((name - 0x2000 + 0x200, dll.to_string()));
            }
        }
        for (at, text) in texts {
            bytes[at..at + text.len()].copy_from_slice(text.as_bytes());
        }
        bytes
    }

    #[test]
    fn reads_both_kinds_of_imports() {
        let path = std::env::temp_dir().join(format!("hydra-pe-{}", uuid::Uuid::new_v4()));
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            imports(&path)
        };
        let found = read(&importing(&["KERNEL32.dll", "D3D11.dll"], &["d3d12.dll"]));
        assert_eq!(found.now, ["kernel32.dll", "d3d11.dll"]);
        assert_eq!(found.delayed, ["d3d12.dll"]);
        assert_eq!(read(&importing(&[], &[])), Imports::default());
        assert_eq!(read(b"MZ, but not a program"), Imports::default());
        std::fs::remove_file(&path).unwrap();
    }

    fn arch_of(bytes: &[u8]) -> Option<Arch> {
        let path = std::env::temp_dir().join(format!("hydra-pe-{}", uuid::Uuid::new_v4()));
        std::fs::write(&path, bytes).unwrap();
        let found = arch(&path);
        std::fs::remove_file(&path).unwrap();
        found
    }

    #[test]
    fn reads_the_machine() {
        assert_eq!(arch_of(&image(MACHINE_I386, None)), Some(Arch::X86));
        assert_eq!(arch_of(&image(MACHINE_AMD64, None)), Some(Arch::X64));
        assert_eq!(arch_of(&image(MACHINE_ARM64, None)), Some(Arch::Arm64));
        assert_eq!(arch_of(&image(0x0200, None)), Some(Arch::Other(0x0200)));
    }

    #[test]
    fn tells_dotnet_any_cpu_from_32_bit() {
        assert_eq!(
            arch_of(&image(MACHINE_I386, Some(CLR_IL_ONLY))),
            Some(Arch::AnyCpu)
        );
        assert_eq!(
            arch_of(&image(MACHINE_I386, Some(CLR_IL_ONLY | CLR_32BIT_REQUIRED))),
            Some(Arch::X86)
        );
        assert_eq!(arch_of(&image(MACHINE_I386, Some(0))), Some(Arch::X86));
    }

    #[test]
    fn refuses_what_is_not_a_pe_file() {
        assert_eq!(arch_of(b""), None);
        assert_eq!(arch_of(b"#!/bin/sh\n"), None);
        let mut truncated = image(MACHINE_AMD64, None);
        truncated.truncate(0x82);
        assert_eq!(arch_of(&truncated), None);
        let mut far = image(MACHINE_AMD64, None);
        far[0x3c..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(arch_of(&far), None);
    }
}
