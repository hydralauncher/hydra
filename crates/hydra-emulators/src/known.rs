//! The emulators Hydra knows: their binaries, systems and labels, the
//! platforms' systems and RetroArch platforms, and the RetroArch cores.

/// The emulator systems, in the settings grid's order.
pub const SYSTEMS: [&str; 6] = ["ps1", "ps2", "ps3", "ps4", "psp", "dolphin"];

#[derive(Debug)]
pub struct KnownBinary {
    pub system: &'static str,
    pub binary: &'static str,
    pub display_name: &'static str,
    pub linux_names: &'static [&'static str],
    pub windows_names: &'static [&'static str],
    pub macos_bundle_names: &'static [&'static str],
    pub flatpak_ids: &'static [&'static str],
    pub version_flags: &'static [&'static str],
    /// The platforms ("win32", "linux", "darwin") whose version probe is off.
    pub version_probe_disabled: &'static [&'static str],
    pub rom_extensions: &'static [&'static str],
    pub rom_directory_markers: &'static [&'static str],
}

pub static KNOWN_BINARIES: [KnownBinary; 6] = [
    KnownBinary {
        system: "ps1",
        binary: "duckstation",
        display_name: "DuckStation",
        linux_names: &[
            "duckstation-qt",
            "duckstation-nogui",
            "duckstation",
            "DuckStation",
        ],
        windows_names: &[
            "duckstation-qt-x64-ReleaseLTCG.exe",
            "duckstation-qt.exe",
            "duckstation-nogui.exe",
        ],
        macos_bundle_names: &["DuckStation.app"],
        flatpak_ids: &["org.duckstation.DuckStation"],
        version_flags: &["-version"],
        version_probe_disabled: &[],
        rom_extensions: &[
            ".cue", ".bin", ".iso", ".chd", ".pbp", ".img", ".sub", ".ccd", ".mds", ".mdf", ".ecm",
            ".m3u",
        ],
        rom_directory_markers: &[],
    },
    KnownBinary {
        system: "ps2",
        binary: "pcsx2",
        display_name: "PCSX2",
        linux_names: &["pcsx2-qt", "pcsx2", "PCSX2"],
        windows_names: &["pcsx2-qt.exe", "pcsx2-qtx64-avx2.exe", "pcsx2.exe"],
        macos_bundle_names: &["PCSX2.app"],
        flatpak_ids: &["net.pcsx2.PCSX2"],
        version_flags: &["-version"],
        version_probe_disabled: &[],
        rom_extensions: &[
            ".iso", ".chd", ".cso", ".zso", ".gz", ".nrg", ".cue", ".bin", ".mds", ".mdf", ".m3u",
        ],
        rom_directory_markers: &[],
    },
    KnownBinary {
        system: "ps3",
        binary: "rpcs3",
        display_name: "RPCS3",
        linux_names: &["rpcs3", "RPCS3"],
        windows_names: &["rpcs3.exe"],
        macos_bundle_names: &["RPCS3.app"],
        flatpak_ids: &["net.rpcs3.RPCS3"],
        version_flags: &["--version"],
        version_probe_disabled: &[],
        rom_extensions: &[".iso", ".pkg", ".elf", ".self"],
        rom_directory_markers: &["PS3_GAME", "ps3_game"],
    },
    // shadPS4's Qt launcher (the SDL core sits in its `core` folder, see
    // `crate::shadps4`). It has no version flag: the version comes from
    // the install's record or the emulator log (`detect::emulator_version`).
    // PS4 games are folder dumps, found by `scan` itself.
    KnownBinary {
        system: "ps4",
        binary: "shadps4",
        display_name: "shadPS4",
        linux_names: &["shadPS4QtLauncher-qt.AppImage"],
        windows_names: &["shadPS4QtLauncher.exe"],
        macos_bundle_names: &[],
        flatpak_ids: &[],
        version_flags: &[],
        version_probe_disabled: &[],
        rom_extensions: &[],
        rom_directory_markers: &[],
    },
    KnownBinary {
        system: "psp",
        binary: "ppsspp",
        display_name: "PPSSPP",
        linux_names: &["PPSSPPSDL", "ppsspp"],
        windows_names: &["PPSSPPWindows64.exe", "PPSSPPWindowsARM64.exe"],
        macos_bundle_names: &["PPSSPP.app", "PPSSPPSDL.app"],
        flatpak_ids: &["org.ppsspp.PPSSPP"],
        version_flags: &["--version"],
        version_probe_disabled: &["win32"],
        rom_extensions: &[".iso", ".cso", ".chd", ".pbp"],
        rom_directory_markers: &["PSP_GAME", "psp_game"],
    },
    KnownBinary {
        system: "dolphin",
        binary: "dolphin",
        display_name: "Dolphin",
        // `dolphin` is KDE's file manager on Linux.
        linux_names: &["dolphin-emu", "dolphin-emu-qt2"],
        windows_names: &["Dolphin.exe"],
        macos_bundle_names: &["Dolphin.app"],
        flatpak_ids: &["org.DolphinEmu.dolphin-emu"],
        version_flags: &["--version"],
        version_probe_disabled: &[],
        rom_extensions: &[
            ".iso", ".gcm", ".bin", ".rvz", ".wia", ".gcz", ".ciso", ".tgc", ".wbfs", ".wad",
        ],
        rom_directory_markers: &[],
    },
];

/// RetroArch, for detection.
pub static RETROARCH: KnownBinary = KnownBinary {
    system: "retroarch",
    binary: "retroarch",
    display_name: "RetroArch",
    linux_names: &["retroarch", "RetroArch"],
    windows_names: &["retroarch.exe"],
    macos_bundle_names: &["RetroArch.app"],
    flatpak_ids: &["org.libretro.RetroArch"],
    version_flags: &["--version"],
    version_probe_disabled: &[],
    rom_extensions: &[],
    rom_directory_markers: &[],
};

pub fn known_binary(system: &str) -> Option<&'static KnownBinary> {
    KNOWN_BINARIES.iter().find(|b| b.system == system)
}

pub fn systems_for_binary(binary: &str) -> Vec<&'static str> {
    KNOWN_BINARIES
        .iter()
        .filter(|b| b.binary == binary)
        .map(|b| b.system)
        .collect()
}

/// A binary's display name.
pub fn binary_label(binary: &str) -> &'static str {
    match binary {
        "duckstation" => "DuckStation",
        "pcsx2" => "PCSX2",
        "rpcs3" => "RPCS3",
        "shadps4" => "shadPS4",
        "ppsspp" => "PPSSPP",
        "dolphin" => "Dolphin",
        _ => "RetroArch",
    }
}

/// A system's display name.
pub fn system_label(system: &str) -> &'static str {
    match system {
        "ps1" => "PlayStation 1",
        "ps2" => "PlayStation 2",
        "ps3" => "PlayStation 3",
        "ps4" => "PlayStation 4",
        "psp" => "PlayStation Portable",
        "dolphin" => "GameCube & Wii",
        _ => "RetroArch",
    }
}

/// A platform's system and RetroArch platform: one copy, in hydra-core, for
/// the crates below this one too.
pub use hydra_core::emulation::{platform_to_retroarch_platform, platform_to_system};

/// The platforms RetroArch runs.
pub const RETROARCH_PLATFORMS: [&str; 6] = ["nes", "snes", "n64", "gb", "gbc", "gba"];

/// A RetroArch platform's display name.
pub fn retroarch_platform_label(platform: &str) -> &'static str {
    match platform {
        "nes" => "NES",
        "snes" => "SNES",
        "n64" => "N64",
        "gb" => "GB",
        "gbc" => "GBC",
        _ => "GBA",
    }
}

/// A platform's ROM extensions.
pub fn platform_rom_extensions(platform: &str) -> &'static [&'static str] {
    match platform {
        "nes" => &[".nes", ".fds"],
        "snes" => &[".sfc", ".smc"],
        "n64" => &[".n64", ".z64", ".v64"],
        "gb" => &[".gb"],
        "gbc" => &[".gbc"],
        "gba" => &[".gba"],
        _ => &[],
    }
}

pub const RETROARCH_ARCHIVE_EXTENSIONS: [&str; 2] = [".zip", ".7z"];

#[derive(Debug)]
pub struct RetroArchCore {
    pub name: &'static str,
    pub display_name: &'static str,
    pub buildbot_name: &'static str,
    pub platforms: &'static [&'static str],
}

/// The RetroArch cores Hydra manages.
pub static RETROARCH_CORES: [RetroArchCore; 5] = [
    RetroArchCore {
        name: "fceumm",
        display_name: "FCEUmm",
        buildbot_name: "fceumm",
        platforms: &["nes"],
    },
    RetroArchCore {
        name: "snes9x",
        display_name: "Snes9x",
        buildbot_name: "snes9x",
        platforms: &["snes"],
    },
    RetroArchCore {
        name: "mupen64plus_next",
        display_name: "Mupen64Plus-Next",
        buildbot_name: "mupen64plus_next",
        platforms: &["n64"],
    },
    RetroArchCore {
        name: "gambatte",
        display_name: "Gambatte",
        buildbot_name: "gambatte",
        platforms: &["gb", "gbc"],
    },
    RetroArchCore {
        name: "mgba",
        display_name: "mGBA",
        buildbot_name: "mgba",
        platforms: &["gba"],
    },
];

/// The core that runs a platform.
pub fn platform_to_core(platform: &str) -> Option<&'static str> {
    Some(match platform {
        "nes" => "fceumm",
        "snes" => "snes9x",
        "n64" => "mupen64plus_next",
        "gb" | "gbc" => "gambatte",
        "gba" => "mgba",
        _ => return None,
    })
}

/// A platform's LaunchBox name.
pub fn platform_to_launchbox_name(platform: &str) -> &'static str {
    match platform {
        "nes" => "Nintendo Entertainment System",
        "snes" => "Super Nintendo Entertainment System",
        "n64" => "Nintendo 64",
        "gb" => "Nintendo Game Boy",
        "gbc" => "Nintendo Game Boy Color",
        _ => "Nintendo Game Boy Advance",
    }
}

/// The RetroArch platform of a file, by its extension.
pub fn extension_to_platform(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_lowercase();
    RETROARCH_PLATFORMS.into_iter().find(|p| {
        platform_rom_extensions(p)
            .iter()
            .any(|ext| lower.ends_with(ext))
    })
}

/// Whether a game is `target`'s (a system, or "retroarch"): a LaunchBox
/// game of one of its platforms.
pub fn is_classics_game_for(platform: Option<&str>, shop: &str, target: &str) -> bool {
    if shop != "launchbox" {
        return false;
    }
    if target == "retroarch" {
        return platform_to_retroarch_platform(platform).is_some();
    }
    platform_to_system(platform) == Some(target)
}
