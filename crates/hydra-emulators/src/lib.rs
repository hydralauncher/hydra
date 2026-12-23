//! Classics: the emulators and RetroArch, launching classics games and the
//! ROM import.

// The `cloud_save_*` error codes written in this crate (build.rs), for the
// analytics (`hydra_analytics::set_known_codes`).
include!(concat!(env!("OUT_DIR"), "/error_codes.rs"));

/// The codes this crate builds at run time (`format!`), spelled out so that
/// build.rs collects them into [`ERROR_CODES`]. Add one here with its
/// `format!`.
#[allow(dead_code)]
const BUILT_ERROR_CODES: &[&str] = &[
    // cloud_save_rpcs3.rs `assert_disc_identity`
    "cloud_save_rpcs3_disc_unverified",
    "cloud_save_rpcs3_disc_mismatch",
    "cloud_save_rpcs3_disc_stale_sku",
    "cloud_save_rpcs3_disc_catalogue_unavailable",
    // discs.rs (a disc provider)
    "cloud_save_rpcs3_disc_change_during_sync",
    "cloud_save_shadps4_disc_change_during_sync",
];

pub mod achievement_log;
pub mod bios;
pub mod chd;
pub mod cloud_save_catalogue;
pub mod cloud_save_recompilation;
pub mod cloud_save_retroarch;
pub mod cloud_save_rpcs3;
pub mod cloud_save_shadps4;
pub mod config;
pub mod detect;
pub mod discs;
pub mod emulation_saves;
pub mod emulator_actions;
pub mod emulator_trophies;
pub mod file_saves;
pub mod import;
pub mod install;
pub mod known;
pub mod launch;
pub mod memcard;
pub mod param_sfo;
pub mod paths;
pub mod process_tree;
pub mod ps4_pkg;
pub mod ra_credentials;
pub mod ra_sync;
pub mod realtime_unlocks;
pub mod recompilation;
pub mod recompilation_folder_check;
pub mod recompilation_mods;
pub mod recompilation_port_settings;
pub mod recompilation_proton;
pub mod recompilation_settings;
pub mod recompilation_trophies;
pub mod recompilation_trophy_reset;
pub mod recompilation_trophy_watcher;
pub mod retroarch;
pub mod retroarch_import;
pub mod retroarch_install;
pub mod rom_paths;
pub mod rpcs3_session_config;
pub mod rpcs3_trophies;
pub mod rpcs3_trophy_watcher;
pub mod save_location;
mod save_scan_fs;
pub mod scan;
pub mod session;
pub mod shadps4;
pub mod shadps4_trophies;
pub mod sku;
pub mod souvenir_config;
pub mod souvenir_watcher;
pub mod trophy_file_watcher;
pub mod trophy_merge;

/// `HYDRA_CLASSICS_DRY_RUN=1`: profile writes (the import's batch sync,
/// emulator playtime and presence pings) are logged instead of sent, so test
/// runs against a real account leave it untouched.
pub fn dry_run() -> bool {
    std::env::var_os("HYDRA_CLASSICS_DRY_RUN").is_some_and(|v| v == "1")
}
