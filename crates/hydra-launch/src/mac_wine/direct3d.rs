//! Whether a game draws with Direct3D 12, told before it starts.
//!
//! DXMT (Direct3D 10 and 11) and vkd3d-proton (12) don't work in one process:
//! both need `dxgi.dll`, DXMT's refuses a Direct3D 12 swap chain and DXVK's,
//! which vkd3d-proton uses, isn't accepted by DXMT. So a preset may name other
//! renderers for games that use Direct3D 12, and this tells them apart.
//!
//! The renderers for 12 also draw 10 and 11, those for 11 stop at feature
//! level 11_1 of 12. A game that may use either one thus counts as using 12.
//! One that loads `d3d12.dll` by name while it runs counts too, unless it also
//! knows Direct3D 11: engines such as Unity can use 12 in every game and mostly
//! don't. The game's options are for the rest.

use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::bytes::Regex;

use super::pe;

const D3D12: &str = "d3d12.dll";
/// Direct3D 12 as games bring it along (the Agility SDK), beside the program
/// or in the folder that Microsoft's examples use.
const AGILITY: [&str; 2] = ["d3d12core.dll", "d3d12/d3d12core.dll"];
/// A game's own DLLs looked into.
const MAX_FILES: usize = 64;

/// What is read of a file for the names in it.
const MAX_READ: u64 = 1 << 30;
/// `d3d12.dll` or `D3D12CreateDevice`, and the same of 11, in one or two bytes
/// per character.
static NAMES: LazyLock<Regex> = LazyLock::new(|| {
    let wide = |text: &str| text.replace(' ', r"\x00?");
    let names = wide(r"(?i-u)d 3 d 1 ([12]) (?:\. d l l|c r e a t e d e v i c e)");
    Regex::new(&names).expect("a fixed expression")
});

/// Whether the file has the names of Direct3D 11 and of 12 in it, as one that
/// loads them while it runs does. Stops at the first of 11.
fn names_in(file: impl Read) -> (bool, bool) {
    /// Longer than any of the names.
    const OVERLAP: usize = 64;
    let mut file = file.take(MAX_READ);
    let mut buffer = vec![0; 1 << 20];
    let (mut kept, mut d3d12) = (0, false);
    loop {
        let read = match file.read(&mut buffer[kept..]) {
            Ok(0) | Err(_) => return (false, d3d12),
            Ok(read) => read,
        };
        let filled = kept + read;
        for found in NAMES.captures_iter(&buffer[..filled]) {
            match &found[1] {
                b"1" => return (true, d3d12),
                _ => d3d12 = true,
            }
        }
        kept = filled.min(OVERLAP);
        buffer.copy_within(filled - kept..filled, 0);
    }
}

/// Case doesn't matter in a Windows folder; it may on this disk.
fn inside(folder: &Path, relative: &str) -> Option<PathBuf> {
    relative
        .split('/')
        .try_fold(folder.to_path_buf(), |at, part| {
            std::fs::read_dir(at)
                .ok()?
                .flatten()
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(part)
                })
                .map(|entry| entry.path())
        })
}

/// The program, and the ones it starts in an Unreal game: the program in the
/// game's folder only runs `<Game>/Binaries/Win64/<Game>-Shipping.exe`.
fn programs(executable: &Path) -> Vec<PathBuf> {
    let mut found = vec![executable.to_path_buf()];
    let folders = executable.parent().and_then(|f| std::fs::read_dir(f).ok());
    for folder in folders.into_iter().flatten().flatten() {
        let Some(binaries) = inside(&folder.path(), "binaries/win64") else {
            continue;
        };
        found.extend(
            std::fs::read_dir(binaries)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    let name = path.to_string_lossy().to_lowercase();
                    name.ends_with("-shipping.exe")
                }),
        );
    }
    found
}

/// What the launch options ask for, the last one if there are more: Unreal's
/// `-dx12`, Unity's `-force-d3d12`, Godot's `--rendering-driver d3d12`, and
/// variables such as `WGPU_BACKEND=dx12` and `SDL_RENDER_DRIVER=direct3d12`.
fn asked_for(options: Option<&str>) -> Option<bool> {
    options?.split_whitespace().rev().find_map(|word| {
        let value = word.rsplit('=').next().unwrap_or(word).to_lowercase();
        let value = value.trim_matches('"').trim_start_matches(['-', '/']);
        match value.strip_prefix("force-").unwrap_or(value) {
            "dx12" | "d3d12" | "direct3d12" | "directx12" => Some(true),
            "dx11" | "d3d11" | "direct3d11" | "directx11" | "dx10" | "d3d10" => Some(false),
            _ => None,
        }
    })
}

/// The program or a DLL of its folder that it loads needs Direct3D 12, or
/// can load it and knows no Direct3D 11.
fn imports_it(program: &Path) -> bool {
    let Some(folder) = program.parent() else {
        return false;
    };
    let mut open = vec![program.to_path_buf()];
    let mut seen: HashSet<String> = HashSet::new();
    let mut files = Vec::new();
    let (mut delayed, mut d3d11) = (false, false);
    while let Some(file) = open.pop() {
        let imports = pe::imports(&file);
        if imports.now.iter().any(|dll| dll == D3D12) {
            return true;
        }
        delayed |= imports.delayed.iter().any(|dll| dll == D3D12);
        for dll in imports.now.iter().chain(&imports.delayed) {
            d3d11 |= dll == "d3d11.dll";
            if seen.len() < MAX_FILES
                && seen.insert(dll.clone())
                && let Some(own) = inside(folder, dll)
            {
                open.push(own);
            }
        }
        files.push(file);
    }
    if delayed || d3d11 {
        return !d3d11;
    }
    let mut d3d12 = false;
    for file in files.iter().filter_map(|path| File::open(path).ok()) {
        let names = names_in(file);
        if names.0 {
            return false;
        }
        d3d12 |= names.1;
    }
    d3d12
}

/// The DLLs that the program, or a DLL of its folder that it loads, names. For
/// Unreal's small starter program also those of the game behind it.
pub fn loads(executable: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for program in programs(executable) {
        let Some(folder) = program.parent().map(Path::to_path_buf) else {
            continue;
        };
        let mut open = vec![program];
        let mut opened = 0;
        while let Some(file) = open.pop() {
            let imports = pe::imports(&file);
            for dll in imports.now.into_iter().chain(imports.delayed) {
                if found.insert(dll.clone())
                    && opened < MAX_FILES
                    && let Some(own) = inside(&folder, &dll)
                {
                    opened += 1;
                    open.push(own);
                }
            }
        }
    }
    found
}

/// The DLLs named by those beside the program. For one that loads its engine
/// by name while it runs, which its own file doesn't tell.
pub fn loads_beside(executable: &Path) -> BTreeSet<String> {
    let folder = executable.parent().and_then(|f| std::fs::read_dir(f).ok());
    let mut own: Vec<(u64, PathBuf)> = folder
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".dll")
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.len(), entry.path())))
        .collect();
    // an engine is large
    own.sort_by(|a, b| b.cmp(a));
    own.iter()
        .take(MAX_FILES)
        .map(|(_, path)| pe::imports(path))
        .flat_map(|imports| imports.now.into_iter().chain(imports.delayed))
        .collect()
}

pub fn uses_12(executable: &Path, options: Option<&str>) -> bool {
    // the renderers for 12 are 64-bit
    if pe::arch(executable) == Some(pe::Arch::X86) {
        return false;
    }
    asked_for(options).unwrap_or_else(|| {
        programs(executable).iter().any(|program| {
            let folder = program.parent().unwrap_or(program);
            AGILITY.iter().any(|dll| inside(folder, dll).is_some()) || imports_it(program)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::pe::tests::{image, importing};
    use super::super::runtime::tests::Folder;
    use super::*;

    fn write(folder: &Folder, name: &str, bytes: Vec<u8>) -> PathBuf {
        let path = folder.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn goes_by_what_the_program_loads() {
        let uses = |now: &[&str], delayed: &[&str]| {
            let folder = Folder::new();
            uses_12(&write(&folder, "game.exe", importing(now, delayed)), None)
        };
        assert!(!uses(&["d3d11.dll", "dxgi.dll"], &[]));
        assert!(!uses(&["d3d9.dll"], &[]));
        assert!(uses(&["d3d12.dll", "dxgi.dll"], &[]));
        assert!(uses(&["d3d11.dll", "d3d12.dll"], &[]), "either is fine");
        assert!(uses(&["dxgi.dll"], &["d3d12.dll"]));
        // Unreal Engine 4: 11 unless told otherwise
        assert!(!uses(&["d3d11.dll"], &["d3d12.dll"]));
    }

    #[test]
    fn finds_the_names_of_what_is_loaded_later() {
        let wide =
            |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let uses = |names: &[Vec<u8>]| {
            let folder = Folder::new();
            let mut program = importing(&["kernel32.dll"], &[]);
            program.extend(names.iter().flatten());
            uses_12(&write(&folder, "game.exe", program), None)
        };
        assert!(uses(&[b"\0D3D12CreateDevice\0".to_vec()]));
        assert!(uses(&[wide("D3D12.dll")]));
        assert!(!uses(&[b"\0d3d12.dll\0".to_vec(), wide("d3d11.dll")]));
        assert!(!uses(&[b"\0d3d12.dll\0D3D11CreateDevice\0".to_vec()]));
        assert!(!uses(&[b"\0d3d12 is not supported\0".to_vec()]));

        // across two reads
        let mut long = vec![0; (1 << 20) - 5];
        long.extend(b"d3d12.dll");
        assert_eq!(names_in(&long[..]), (false, true));
    }

    #[test]
    fn follows_the_games_own_dlls() {
        let folder = Folder::new();
        let game = write(&folder, "game.exe", importing(&["Engine.dll"], &[]));
        assert!(!uses_12(&game, None));
        write(
            &folder,
            "engine.dll",
            importing(&["render.dll", "game.exe"], &[]),
        );
        write(&folder, "Render.dll", importing(&["d3d12.dll"], &[]));
        assert!(uses_12(&game, None));
    }

    #[test]
    fn knows_the_agility_sdk_and_unreals_folders() {
        let folder = Folder::new();
        let start = write(&folder, "Game.exe", importing(&["kernel32.dll"], &[]));
        let shipping = "Game/Binaries/Win64/Game-Win64-Shipping.exe";
        write(&folder, shipping, importing(&["d3d11.dll"], &["d3d12.dll"]));
        assert!(!uses_12(&start, None));
        write(&folder, "Game/Binaries/Win64/D3D12/D3D12Core.dll", vec![]);
        assert!(uses_12(&start, None));
        assert!(!uses_12(&start, Some("-dx11")), "the player decides");
    }

    #[test]
    fn the_command_line_decides() {
        let folder = Folder::new();
        let game = write(&folder, "game.exe", importing(&["d3d11.dll"], &[]));
        assert!(uses_12(&game, Some("-windowed -force-d3d12")));
        assert!(!uses_12(&game, Some("-dx12 -dx11")), "the last one wins");
        assert!(!uses_12(&game, Some("-dx12x --other")));
        for asks in [
            "--rendering-driver d3d12",
            "WGPU_BACKEND=dx12 %command% --fullscreen",
            "SDL_RENDER_DRIVER=direct3d12 %command%",
            "--renderer=\"D3D12\"",
        ] {
            assert!(uses_12(&game, Some(asks)), "{asks}");
        }
        let old = write(&folder, "old.exe", image(0x014c, None));
        assert!(!uses_12(&old, Some("-dx12")), "32-bit");
    }
}
