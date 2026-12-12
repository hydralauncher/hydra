use std::path::PathBuf;
use std::time::{Duration, Instant};

use hydra_core::steam_link::SteamPaths;

use super::browser::default_browser;
use super::model::normalize;
use super::snapshot::Process;

const BROWSER_REFRESH: Duration = Duration::from_secs(60);

pub(crate) struct Policy {
    system_root: Option<PathBuf>,
    steam_client: Option<PathBuf>,
    steam_games: Option<PathBuf>,
    own_folder: Option<PathBuf>,
    browser: Option<PathBuf>,
    browser_read: Instant,
}

impl Policy {
    pub(crate) fn detect() -> Self {
        let steam = SteamPaths::detect().steam.map(|steam| normalize(&steam));
        Self {
            system_root: std::env::var_os("SystemRoot").map(|root| normalize(&PathBuf::from(root))),
            steam_games: steam.as_ref().map(|steam| steam.join("steamapps")),
            steam_client: steam,
            own_folder: std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(normalize)),
            browser: default_browser(),
            browser_read: Instant::now(),
        }
    }

    pub(crate) fn refresh(&mut self) {
        if self.browser_read.elapsed() >= BROWSER_REFRESH {
            self.browser = default_browser();
            self.browser_read = Instant::now();
        }
    }

    pub(crate) fn allows(&self, process: &Process) -> bool {
        let Some(exe) = process.exe.as_deref() else {
            return false;
        };
        if process.child_process || self.browser.as_deref() == Some(exe) {
            return false;
        }
        let under =
            |folder: &Option<PathBuf>| folder.as_deref().is_some_and(|f| exe.starts_with(f));
        let steam_client = under(&self.steam_client) && !under(&self.steam_games);
        !(under(&self.system_root) || steam_client || under(&self.own_folder))
    }
}
