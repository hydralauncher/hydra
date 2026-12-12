//! The emulation settings' save location section, shared by the desktop
//! detail and Big Picture's: where a disc-based emulator keeps its saves,
//! RPCS3's configuration folder (PS3) or shadPS4's data folder (PS4). Each
//! has its status, its picker and its strings (`settings.<prefix>_<suffix>`).

use hydra_cloud_save::error::Result;
use hydra_db::Db;

pub use hydra_cloud_save::emulator_disc_identity::SaveLocationStatus;

use crate::config::{self, EmulatorConfig};
use crate::{cloud_save_rpcs3, cloud_save_shadps4};

/// The system's strings (`rpcs3_config_title`, `shadps4_data_dir_title`, …);
/// `None` for a system without the section.
pub fn key_prefix(system: &str) -> Option<&'static str> {
    match system {
        "ps3" => Some("rpcs3_config"),
        "ps4" => Some("shadps4_data_dir"),
        _ => None,
    }
}

/// The status of RPCS3's configuration folder or shadPS4's data folder.
pub fn status(db: &Db, system: &str) -> Option<SaveLocationStatus> {
    match system {
        "ps3" => Some(cloud_save_rpcs3::get_config_root_status(db)),
        "ps4" => Some(cloud_save_shadps4::get_data_dir_status(db)),
        _ => None,
    }
}

/// Sets the folder (RPCS3's configuration folder or shadPS4's data folder),
/// then the saved config; an invalid folder is an error.
pub fn select(db: &Db, system: &str, dir: &str) -> Result<EmulatorConfig> {
    match system {
        "ps3" => {
            cloud_save_rpcs3::set_config_root(db, Some(dir))?;
            Ok(config::get_emulator_config(db, "ps3"))
        }
        "ps4" => cloud_save_shadps4::set_data_dir(db, Some(dir)),
        _ => Err(hydra_cloud_save::Error::new(
            "cloud_save_emulator_provider_unavailable",
        )),
    }
}

/// The folder the user picked, if any.
pub fn selected_dir(config: &EmulatorConfig) -> Option<String> {
    match config.system.as_str() {
        "ps3" => config.rpcs3_config_root.clone().flatten(),
        "ps4" => config.shadps4_data_dir.clone().flatten(),
        _ => None,
    }
}

/// The folder shown as selected (the picked one, else the resolved one, else
/// none) and the choices (the candidates, plus the selected folder when it
/// isn't one).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub selected_root: String,
    pub roots: Vec<String>,
}

pub fn choices(status: Option<&SaveLocationStatus>) -> Choices {
    let selected_root = status
        .and_then(|s| s.selected_root.clone().or_else(|| s.resolved_root.clone()))
        .unwrap_or_default();
    let mut roots = status.map(|s| s.candidates.clone()).unwrap_or_default();
    if !selected_root.is_empty() && !roots.contains(&selected_root) {
        roots.push(selected_root.clone());
    }
    Choices {
        selected_root,
        roots,
    }
}
