//! Where the Electron app keeps its data, and where Hydra keeps its own.

use std::path::{Path, PathBuf};

/// The version of the Mac engine that this build lets people test
/// (`HYDRA_MAC_TEST_VERSION` at build time), apart from Hydra's own. None in
/// every other build. Such a build has a data folder of its own, takes nothing
/// from another Hydra, and never updates itself.
pub fn mac_test_version() -> Option<&'static str> {
    option_env!("HYDRA_MAC_TEST_VERSION")
        .filter(|version| cfg!(target_os = "macos") && !version.is_empty())
}

/// The name of Hydra's data folder.
fn native_folder(test: bool) -> &'static str {
    if test {
        "hydralauncher-mac-test"
    } else {
        "hydralauncher-native"
    }
}

/// The Electron app's `userData` folder (`hydralauncher` in the platform's
/// config folder). `HYDRA_ELECTRON_USER_DATA` overrides it (the data folder
/// of an Electron development build, for example).
pub fn electron_user_data() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_ELECTRON_USER_DATA") {
        return Some(PathBuf::from(path));
    }
    if mac_test_version().is_some() {
        return None;
    }
    platform_config_dir().map(|dir| dir.join("hydralauncher"))
}

/// Hydra's data folder, next to the Electron app's so uninstalling one never
/// removes the other's files. `HYDRA_USER_DATA` overrides it.
pub fn native_user_data() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HYDRA_USER_DATA") {
        return Some(PathBuf::from(path));
    }
    platform_config_dir().map(|dir| dir.join(native_folder(mac_test_version().is_some())))
}

/// The folder of Valve's Windows Steam client on macOS that `HYDRA_STEAM`
/// names, such as the one the runtime's `steam.sh` made.
pub fn chosen_mac_steam_client() -> Option<PathBuf> {
    std::env::var_os("HYDRA_STEAM")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

/// The folder of Valve's Windows Steam client on macOS. The user's Steam login
/// is in it.
pub fn mac_steam_client() -> Option<PathBuf> {
    chosen_mac_steam_client()
        .or_else(|| native_user_data().map(|data| data.join("mac-wine/steam-client")))
}

/// Whether the path leads into Steam's folder on macOS, also through the links
/// in a game's Wine prefix. Nothing in there may be read, copied or uploaded.
pub fn is_in_mac_steam_client(path: &Path) -> bool {
    cfg!(target_os = "macos") && mac_steam_client().is_some_and(|client| leads_into(path, &client))
}

fn leads_into(path: &Path, folder: &Path) -> bool {
    // the part that exists tells where the rest would be
    let real = |path: &Path| {
        path.ancestors()
            .find_map(|part| Some((part, part.canonicalize().ok()?)))
            .map(|(part, real)| match path.strip_prefix(part) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            })
            .unwrap_or_else(|| path.to_path_buf())
    };
    real(path).starts_with(real(folder))
}

/// `hydra-db`, or `hydra-db-staging` when the API URL says staging.
pub fn database_name(api_url: &str) -> &'static str {
    if api_url.contains("staging") {
        "hydra-db-staging"
    } else {
        "hydra-db"
    }
}

fn platform_config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_test_build_has_a_folder_of_its_own() {
        assert_eq!(native_folder(false), "hydralauncher-native");
        assert_ne!(native_folder(true), native_folder(false));
        // tests run as any other build
        assert_eq!(mac_test_version(), None);
    }

    #[test]
    fn sees_steams_folder_through_a_link() {
        let folder = std::env::temp_dir().join(format!("hydra-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (client, game) = (folder.join("steam-client"), folder.join("game"));
        std::fs::create_dir_all(client.join("prefix/Steam/config")).unwrap();
        std::fs::create_dir_all(game.join("saves")).unwrap();
        std::os::unix::fs::symlink(client.join("prefix/Steam"), game.join("Steam")).unwrap();
        let inside = |path: &str| leads_into(&folder.join(path), &client);
        assert!(inside("steam-client"));
        assert!(inside("game/Steam"));
        assert!(inside("game/Steam/config/not-there-yet.vdf"));
        assert!(!inside("game/saves/1.sav"));
        assert!(!inside("steam-client-2/file"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
