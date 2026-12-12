use std::fs;
use std::path::Path;

const MARKERS: &[(&str, &str)] = &[
    ("easyanticheat", "Easy Anti-Cheat"),
    ("easyanticheat_eos", "Easy Anti-Cheat"),
    ("easyanticheat_setup.exe", "Easy Anti-Cheat"),
    ("easyanticheat_eos_setup.exe", "Easy Anti-Cheat"),
    ("easyanticheat.dll", "Easy Anti-Cheat"),
    ("easyanticheat_x64.dll", "Easy Anti-Cheat"),
    ("start_protected_game.exe", "Easy Anti-Cheat"),
    ("battleye", "BattlEye"),
    ("beservice.exe", "BattlEye"),
    ("beservice_x64.exe", "BattlEye"),
    ("beclient.dll", "BattlEye"),
    ("beclient_x64.dll", "BattlEye"),
    ("bedaisy.sys", "BattlEye"),
    ("vgk.sys", "Riot Vanguard"),
    ("vgc.exe", "Riot Vanguard"),
    ("riot vanguard", "Riot Vanguard"),
    ("ricochet", "Ricochet"),
    ("atvi-randgrid_msstore.sys", "Ricochet"),
    ("randgrid.sys", "Ricochet"),
    ("eaanticheat.gameservicelauncher.exe", "EA Javelin"),
    ("eaanticheat.gameservicelauncher.dll", "EA Javelin"),
    ("eaanticheat.installer.exe", "EA Javelin"),
    ("gameguard", "nProtect GameGuard"),
    ("gamemon.des", "nProtect GameGuard"),
    ("npggnt.des", "nProtect GameGuard"),
    ("xigncode", "XIGNCODE3"),
    ("xhunter1.sys", "XIGNCODE3"),
    ("x3.xem", "XIGNCODE3"),
    ("anticheatexpert", "Anti-Cheat Expert"),
    ("aceantibotclient", "Anti-Cheat Expert"),
    ("ace-base.sys", "Anti-Cheat Expert"),
    ("punkbuster", "PunkBuster"),
    ("pnkbstra.exe", "PunkBuster"),
    ("pbsvc.exe", "PunkBuster"),
    ("pbsv.dll", "PunkBuster"),
    ("equ8_conf.json", "EQU8"),
    ("neacsafe64.sys", "NetEase AntiCheatExperts"),
    ("neacsafe64_ex.sys", "NetEase AntiCheatExperts"),
    ("blackcall.aes", "Nexon BlackCipher"),
    ("blackcall64.aes", "Nexon BlackCipher"),
    ("blackcat64.sys", "Nexon BlackCipher"),
    ("mhyprot2.sys", "miHoYo Anti-Cheat"),
];

const SCAN_DEPTH: usize = 3;
const ANCESTORS: usize = 5;

pub fn detect(executable: &Path, roots: &[std::path::PathBuf]) -> Option<&'static str> {
    detect_except(executable, roots, None)
}

pub fn detect_except(
    executable: &Path,
    roots: &[std::path::PathBuf],
    ignored: Option<&str>,
) -> Option<&'static str> {
    if steam_vac(executable) {
        return Some("Steam VAC");
    }
    let directory = executable.parent()?;
    let root = roots
        .iter()
        .filter(|root| executable.starts_with(root))
        .min_by_key(|root| root.components().count());
    scan(directory, SCAN_DEPTH, ignored)
        .or_else(|| {
            directory
                .ancestors()
                .skip(1)
                .take(ANCESTORS)
                .take_while(|ancestor| {
                    root.map_or_else(|| !boundary(ancestor), |root| ancestor.starts_with(root))
                })
                .find_map(|ancestor| scan(ancestor, 1, ignored))
        })
        .or_else(|| root.and_then(|root| scan(root, 1, ignored)))
}

fn steam_vac(executable: &Path) -> bool {
    let Ok(executable) = fs::canonicalize(executable) else {
        return false;
    };
    let Some(steam) = hydra_core::steam_apps::steam_location() else {
        return false;
    };
    hydra_core::steam_apps::library_folders(&steam)
        .into_iter()
        .filter_map(|library| {
            fs::canonicalize(library.join("steamapps").join("common"))
                .ok()
                .filter(|common| hydra_core::steam_apps::is_inside(&executable, common))
                .map(|common| (library, common))
        })
        .any(|(library, common)| {
            hydra_core::steam_apps::installed_apps(&[library])
                .into_iter()
                .any(|app| {
                    fs::canonicalize(&app.install_directory).is_ok_and(|directory| {
                        hydra_core::steam_apps::is_inside(&directory, &common)
                            && hydra_core::steam_apps::is_inside(&executable, &directory)
                            && hydra_core::steam_apps::vac_enabled(&app.app_id)
                    })
                })
        })
}

fn scan(directory: &Path, depth: usize, ignored: Option<&str>) -> Option<&'static str> {
    let entries = fs::read_dir(directory).ok()?;
    let mut subdirectories = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some((_, product)) = MARKERS
            .iter()
            .find(|(marker, product)| *marker == name && Some(*product) != ignored)
        {
            return Some(product);
        }
        if depth > 1 && entry.file_type().is_ok_and(|kind| kind.is_dir()) && !is_link(&entry.path())
        {
            subdirectories.push(entry.path());
        }
    }
    subdirectories
        .into_iter()
        .find_map(|subdirectory| scan(&subdirectory, depth - 1, ignored))
}

fn boundary(path: &Path) -> bool {
    if path.parent().is_none_or(|parent| parent.parent().is_none()) {
        return true;
    }
    if std::env::var_os("HOME").is_some_and(|home| Path::new(&home) == path)
        || std::env::var_os("USERPROFILE").is_some_and(|home| Path::new(&home) == path)
    {
        return true;
    }
    path.file_name().is_some_and(|name| {
        ["common", "steamapps", "downloads", "desktop", "documents"]
            .iter()
            .any(|boundary| name.eq_ignore_ascii_case(boundary))
    })
}

fn is_link(path: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return true;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
