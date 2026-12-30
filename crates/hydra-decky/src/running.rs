//! Whether a game runs now. The plugin's sessions say so once their start
//! went through, but a game can start while another command (a sweep) still
//! runs: the processes are checked too. Steam starts every game, shortcuts
//! included, under its `reaper` with `AppId=<id>` in its command line, and a
//! game's own process carries its executable.

use std::path::Path;

use hydra_cloud_save::model::GameId;
use hydra_db::Db;
use hydra_db::keys;

use crate::game_ref::GameRef;
use crate::library::{self, Obj};
use crate::state::State;

/// The arguments of every other process now.
fn command_lines() -> Vec<Vec<String>> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let own = std::process::id().to_string();
    entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name != own.as_str() && name.bytes().all(|b| b.is_ascii_digit())
        })
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| {
            bytes
                .split(|b| *b == 0)
                .filter(|arg| !arg.is_empty())
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .collect()
        })
        .collect()
}

pub fn is_running(db: &Db, state_dir: &Path, game: &GameId) -> bool {
    let reference = GameRef::of(game);
    if State::load(state_dir).running().contains(&reference.key()) {
        return true;
    }
    let lines = command_lines();
    if reference.is_steam() {
        let app_id = format!("AppId={}", reference.object_id);
        if lines.iter().any(|args| args.contains(&app_id)) {
            return true;
        }
    }
    let record = db.get_in::<Obj>(keys::GAMES, &reference.db_key());
    let Some(executable) = record
        .as_ref()
        .and_then(|record| library::text(record, "executablePath"))
    else {
        return false;
    };
    lines
        .iter()
        .any(|args| args.iter().any(|arg| arg.contains(executable)))
}
