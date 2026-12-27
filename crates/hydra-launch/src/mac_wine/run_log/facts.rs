//! What is known before a game starts: the Mac, and what the game's files
//! say about it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{direct3d, pe};
use super::counters::{sysctl_number, sysctl_text};

pub fn mac() -> Value {
    json!({
        "model": sysctl_text("hw.model"),
        "chip": sysctl_text("machdep.cpu.brand_string"),
        "cores_performance": sysctl_number("hw.perflevel0.physicalcpu"),
        "cores_efficiency": sysctl_number("hw.perflevel1.physicalcpu"),
        "memory_gb": sysctl_number("hw.memsize").map(|bytes| bytes >> 30),
        "macos": sysctl_text("kern.osproductversion"),
        "macos_build": sysctl_text("kern.osversion"),
    })
}

/// How a program draws, as far as its files tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawing {
    /// 7 stands for DirectDraw and everything before Direct3D 8.
    pub direct3d: BTreeSet<u32>,
    pub vulkan: bool,
    pub opengl: bool,
    /// Only the DLLs beside the program say so.
    pub beside: bool,
}

impl Drawing {
    pub fn is_unknown(&self) -> bool {
        *self == Drawing::default()
    }

    fn of(dlls: &BTreeSet<String>) -> Drawing {
        let has = |name: &str| dlls.contains(name);
        let versions = [
            (7, has("ddraw.dll") || has("d3dim700.dll")),
            (8, has("d3d8.dll")),
            (9, has("d3d9.dll")),
            (
                10,
                has("d3d10.dll") || has("d3d10_1.dll") || has("d3d10core.dll"),
            ),
            (11, has("d3d11.dll")),
            (12, has("d3d12.dll")),
        ];
        Drawing {
            direct3d: versions
                .into_iter()
                .filter_map(|(version, used)| used.then_some(version))
                .collect(),
            vulkan: has("vulkan-1.dll"),
            opengl: has("opengl32.dll"),
            beside: false,
        }
    }

    /// What the program loads, or else what the DLLs beside it do.
    fn find(executable: &Path, dlls: &BTreeSet<String>) -> Drawing {
        let own = Drawing::of(dlls);
        if !own.is_unknown() {
            return own;
        }
        let beside = Drawing::of(&direct3d::loads_beside(executable));
        Drawing {
            beside: !beside.is_unknown(),
            ..beside
        }
    }

    pub fn describe(&self) -> String {
        let mut parts: Vec<String> = self
            .direct3d
            .iter()
            .map(|version| match version {
                7 => "DirectDraw".to_string(),
                version => format!("Direct3D {version}"),
            })
            .collect();
        parts.extend(self.vulkan.then(|| "Vulkan".to_string()));
        parts.extend(self.opengl.then(|| "OpenGL".to_string()));
        let found = parts.join(", ");
        match self.beside {
            true => format!("{found} (in the DLLs beside the program)"),
            false => found,
        }
    }
}

/// The game's program as its files show it.
#[derive(Clone, Debug)]
pub struct Game {
    pub arch: Option<pe::Arch>,
    pub drawing: Drawing,
    pub anti_cheat: Option<&'static str>,
    size: Option<u64>,
    dlls: BTreeSet<String>,
}

pub fn drawing(executable: &Path) -> Drawing {
    Drawing::find(executable, &direct3d::loads(executable))
}

pub fn game(executable: &Path) -> Game {
    let dlls = direct3d::loads(executable);
    Game {
        arch: pe::arch(executable),
        drawing: Drawing::find(executable, &dlls),
        anti_cheat: anti_cheat(executable),
        size: std::fs::metadata(executable).ok().map(|m| m.len()),
        dlls,
    }
}

/// An anti-cheat that came with the game.
pub fn anti_cheat(executable: &Path) -> Option<&'static str> {
    let roots: Vec<PathBuf> = Vec::new();
    crate::anticheat::detect(executable, &roots)
}

impl Game {
    pub fn json(&self) -> Value {
        let bits = match self.arch {
            Some(pe::Arch::X86) => Some("32-bit x86"),
            Some(pe::Arch::X64) => Some("64-bit x86"),
            Some(pe::Arch::Arm64) => Some("64-bit ARM"),
            Some(pe::Arch::AnyCpu) => Some("64-bit .NET"),
            Some(pe::Arch::Other(_)) | None => None,
        };
        // the names of a game's own DLLs are many, and say little
        let known: Vec<&String> = self
            .dlls
            .iter()
            .filter(|dll| {
                [
                    "d3d",
                    "dxgi",
                    "ddraw",
                    "dsound",
                    "dinput",
                    "xinput",
                    "xaudio",
                    "opengl",
                    "vulkan",
                    "mscoree",
                    "mfplat",
                    "mf.",
                    "msvc",
                    "vcruntime",
                    "steam_api",
                    "eossdk",
                    "galaxy",
                    "unityplayer",
                    "gameoverlay",
                    "nvapi",
                    "sl.",
                    "physx",
                ]
                .iter()
                .any(|start| dll.starts_with(start))
            })
            .collect();
        json!({
            "program": bits,
            "bytes": self.size,
            "draws_with": if self.drawing.is_unknown() {
                "not known".to_string()
            } else {
                self.drawing.describe()
            },
            "loads": known,
            "anti_cheat": self.anti_cheat,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::pe::tests::importing;
    use super::super::super::runtime::tests::Folder;
    use super::*;

    #[test]
    fn tells_how_a_program_draws() {
        let folder = Folder::new();
        let path = folder.0.join("game.exe");
        let found = |now: &[&str], delayed: &[&str]| {
            std::fs::write(&path, importing(now, delayed)).unwrap();
            game(&path).drawing
        };
        assert!(found(&["kernel32.dll"], &[]).is_unknown());
        // loaded by name while it runs
        let engine = folder.0.join("EngineWin64s.dll");
        std::fs::write(&engine, importing(&["d3d11.dll"], &[])).unwrap();
        assert_eq!(
            found(&["kernel32.dll"], &[]).describe(),
            "Direct3D 11 (in the DLLs beside the program)"
        );
        std::fs::remove_file(engine).unwrap();
        assert_eq!(
            found(&["D3D11.dll", "opengl32.dll"], &["d3d12.dll"]).describe(),
            "Direct3D 11, Direct3D 12, OpenGL"
        );
        assert_eq!(found(&["ddraw.dll"], &[]).describe(), "DirectDraw");
        assert!(found(&["vulkan-1.dll"], &[]).vulkan);
        // through a DLL of its own
        std::fs::write(folder.0.join("engine.dll"), importing(&["d3d9.dll"], &[])).unwrap();
        assert_eq!(found(&["engine.dll"], &[]).describe(), "Direct3D 9");
        let shown = game(&path).json();
        assert_eq!(shown["program"], "64-bit x86");
        assert_eq!(shown["loads"], json!(["d3d9.dll"]));
    }

    #[test]
    fn names_an_anti_cheat_beside_the_program() {
        let folder = Folder::new();
        let inside = folder.0.join("game/bin");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("game.exe"), importing(&[], &[])).unwrap();
        assert_eq!(anti_cheat(&inside.join("game.exe")), None);
        std::fs::create_dir(folder.0.join("game/EasyAntiCheat")).unwrap();
        assert_eq!(
            anti_cheat(&inside.join("game.exe")),
            Some("Easy Anti-Cheat")
        );
    }

    #[test]
    fn describes_the_mac_without_naming_it() {
        let mac = mac();
        assert!(mac["memory_gb"].as_u64().unwrap() > 0);
        assert!(mac["macos"].is_string() && mac["model"].is_string());
        assert_eq!(
            mac.as_object().unwrap().len(),
            7,
            "nothing that names one Mac"
        );
    }
}
