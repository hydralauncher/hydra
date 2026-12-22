use std::path::PathBuf;
use std::time::{Duration, Instant};

use hydra_core::steam_link::SteamPaths;

use super::browser::default_browser;
use super::model::{Anchor, normalize};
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

    pub(crate) fn allows(&self, process: &Process, anchor: &Anchor) -> bool {
        self.exclusion(process, anchor).is_none()
    }

    pub(crate) fn exclusion(&self, process: &Process, anchor: &Anchor) -> Option<&'static str> {
        let Some(exe) = process.exe.as_deref() else {
            return Some("its executable path is unknown");
        };
        if process.child_process {
            return Some("it is a helper process");
        }
        if self.browser.as_deref() == Some(exe) {
            return Some("it is the default browser");
        }
        let under =
            |folder: &Option<PathBuf>| folder.as_deref().is_some_and(|f| exe.starts_with(f));
        if under(&self.system_root) {
            return Some("it is in the Windows folder");
        }
        if under(&self.own_folder) {
            return Some("it is in the Hydra folder");
        }
        if under(&self.steam_client) && !under(&self.steam_games) && !anchor.contains(exe) {
            return Some("it is in the Steam client folder");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::model::ProcessId;

    const GAME: &str = r"C:\Games\Expedition 33\steamclient_loader_x64.exe";

    fn policy(steam: &str) -> Policy {
        let steam = normalize(&PathBuf::from(steam));
        Policy {
            system_root: Some(normalize(&PathBuf::from(r"C:\Windows"))),
            steam_games: Some(steam.join("steamapps")),
            steam_client: Some(steam),
            own_folder: None,
            browser: None,
            browser_read: Instant::now(),
        }
    }

    fn process(exe: &str) -> Process {
        Process {
            id: ProcessId {
                pid: 1,
                start_time: 1,
            },
            exe: Some(normalize(&PathBuf::from(exe))),
            name: String::new(),
            app_id: None,
            prefix: None,
            child_process: false,
        }
    }

    fn anchor(executable: &str) -> Anchor {
        Anchor::from_game(executable, None, None, None, None, None)
    }

    #[test]
    fn allows_the_game_when_the_steam_path_is_its_folder() {
        let policy = policy(r"C:\Games\Expedition 33");
        let anchor = anchor(GAME);
        let shipping =
            r"C:\Games\Expedition 33\Sandfall\Binaries\Win64\SandFall-Win64-Shipping.exe";
        assert!(policy.allows(&process(GAME), &anchor));
        assert!(policy.allows(&process(shipping), &anchor));
    }

    #[test]
    fn skips_the_steam_client_but_not_steam_games() {
        let policy = policy(r"C:\Program Files (x86)\Steam");
        let game = r"C:\Program Files (x86)\Steam\steamapps\common\Game\game.exe";
        let client = r"C:\Program Files (x86)\Steam\gameoverlayui.exe";
        assert!(policy.allows(&process(game), &anchor(game)));
        assert!(!policy.allows(&process(client), &anchor(game)));
        assert!(!policy.allows(&process(client), &anchor(GAME)));
    }
}
