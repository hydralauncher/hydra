//! An older version pinned managed Epic games to the wrong Wine prefix when
//! the default prefixes folder changed: `<root>/<objectId>` instead of the
//! `<root>/epic/<key>` the game had been using. While that older folder is
//! still there, Hydra offers to use it again: once before the game starts,
//! and in the game's Compatibility tab. Only the game's saved path changes;
//! no folder is moved, merged or deleted.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use gpui::{App, SharedString};
use hydra_core::{library_actions, linux_compat};
use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use super::prefs::managed_epic_install;
use crate::app::{self, tr, tr_with};
use crate::ui_thread;

/// The question before a launch was answered. On the game's record, which
/// stays on this device: what syncs is a list of named fields without it.
const ANSWERED: &str = "epicPrefixRepairAnswered";

/// A prefix folder, and when Windows' registry in it last changed (None: not
/// created yet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Folder {
    pub path: String,
    changed: Option<i64>,
}

impl Folder {
    fn read(path: &Path) -> Self {
        // every run writes the registry, whatever happens deeper in the folder
        let changed = ["system.reg", "user.reg", "userdef.reg"]
            .iter()
            .filter_map(|file| path.join(file).metadata().ok()?.modified().ok())
            .max()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|time| time.as_millis() as i64);
        Folder {
            path: path.to_string_lossy().into_owned(),
            changed,
        }
    }

    /// "Last changed …".
    pub(crate) fn changed_text(&self) -> SharedString {
        match self.changed {
            Some(ms) => {
                let language = app::i18n().language().to_string();
                let date = hydra_i18n::date::format_date_time(&language, ms);
                tr_with("game_details.epic_prefix_changed", &[("date", date.into())])
            }
            None => tr("game_details.epic_prefix_not_created"),
        }
    }
}

/// The folder a game uses now and the older one it can go back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Repair {
    pub current: Folder,
    pub older: Folder,
}

/// The game's saved prefix and the one it used before, when the saved one is
/// the wrong pin and `valid` finds a prefix in the other.
fn older_prefix(
    object_id: &str,
    game: &Map<String, Value>,
    valid: impl Fn(&Path) -> bool,
) -> Option<(PathBuf, PathBuf)> {
    let (owner, artifact) = managed_epic_install(game)?;
    let current = PathBuf::from(game.get("winePrefixPath")?.as_str()?);
    if current.file_name()?.to_str() != Some(object_id) {
        return None;
    }
    let root = current.parent().filter(|root| root.has_root())?;
    let older = hydra_epic::linux::default_prefix(root, &owner, artifact);
    valid(&older).then_some((current, older))
}

/// Reads the folders: never on the UI thread.
fn find(object_id: &str, game: &Map<String, Value>) -> Option<Repair> {
    let (current, older) = older_prefix(object_id, game, linux_compat::validate_prefix)?;
    // a link to the older folder: the game already uses it
    if let (Ok(a), Ok(b)) = (current.canonicalize(), older.canonicalize())
        && a == b
    {
        return None;
    }
    Some(Repair {
        current: Folder::read(&current),
        older: Folder::read(&older),
    })
}

/// Whether [`find`] could answer, from the record alone.
fn may_repair(object_id: &str, game: &Map<String, Value>) -> bool {
    crate::game::compat::available() && older_prefix(object_id, game, |_| true).is_some()
}

/// The game runs, or Hydra still works on its saves.
pub(crate) fn in_use(object_id: &str) -> bool {
    let key = keys::game("epic", object_id);
    super::games::is_running_now(&key) || super::epic_launch::has_session(&key)
}

/// The folder the game can go back to, read on a worker. False: there is
/// nothing to read and `done` never runs.
pub(crate) fn check(
    object_id: &str,
    game: &Map<String, Value>,
    done: impl FnOnce(Option<Repair>, &mut App) + Send + 'static,
) -> bool {
    if !may_repair(object_id, game) {
        return false;
    }
    let (object_id, game) = (object_id.to_string(), game.clone());
    ui_thread::spawn("epic-older-prefix", move || find(&object_id, &game), done);
    true
}

/// Writes the answer. The older folder is only used if the game still has
/// the one the question showed. Returns whether the folder changed.
fn write_answer(db: &Db, object_id: &str, repair: &Repair, use_older: bool) -> bool {
    let mut switched = false;
    let written = library_actions::update_game_record(db, &keys::game("epic", object_id), |g| {
        let current = g.get("winePrefixPath").and_then(Value::as_str);
        switched = use_older && current == Some(repair.current.path.as_str());
        if switched {
            g.insert("winePrefixPath".into(), json!(repair.older.path));
        }
        g.insert(ANSWERED.into(), json!(true));
    });
    match written {
        Ok(game) => switched && game.is_some(),
        Err(error) => {
            log::error!("[epic] the prefix answer wasn't saved: {error}");
            false
        }
    }
}

/// The player's answer, from either question. Returns whether the game's
/// folder changed.
pub(crate) fn answer(object_id: &str, repair: &Repair, use_older: bool, cx: &mut App) -> bool {
    let switched = write_answer(&app::db(), object_id, repair, use_older);
    crate::shell::reload_library(cx);
    if crate::big_picture::is_open() {
        crate::big_picture::library::reload(cx);
    }
    cx.refresh_windows();
    switched
}

// ---- before a launch --------------------------------------------------------

type Launch = Box<dyn FnOnce(&mut App) + Send + 'static>;

thread_local! {
    /// Games whose check or desktop question is open: pressing Play again
    /// must not answer it.
    static ASKING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Runs `launch`, after the question when the game can go back to an older
/// folder and nobody answered yet.
pub(crate) fn before_launch(
    object_id: &str,
    game: Option<&Map<String, Value>>,
    options: super::epic_launch::EpicLaunch,
    launch: Launch,
    cx: &mut App,
) {
    let Some(game) = game.filter(|game| {
        game.get(ANSWERED).and_then(Value::as_bool) != Some(true)
            && may_repair(object_id, game)
            && !in_use(object_id)
    }) else {
        launch(cx);
        return;
    };
    if !ASKING.with(|a| a.borrow_mut().insert(object_id.to_string())) {
        return;
    }
    let id = object_id.to_string();
    let title = game
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(object_id)
        .to_string();
    check(object_id, game, move |repair, cx| {
        let done = |id: &str| ASKING.with(|a| a.borrow_mut().remove(id));
        match repair {
            None => {
                done(&id);
                launch(cx);
            }
            Some(repair) if crate::big_picture::is_open() => {
                done(&id);
                crate::big_picture::epic_older_prefix(&id, &title, options, repair, cx);
            }
            Some(repair) => {
                // the game may start from the tray or a shortcut
                if !crate::big_picture::dev::main_test() {
                    crate::services::deeplink::show_main_window(cx);
                }
                ask(
                    repair,
                    move |repair, use_older, cx| {
                        done(&id);
                        answer(&id, repair, use_older, cx);
                        launch(cx);
                    },
                    cx,
                );
            }
        }
    });
}

/// The main window's question. `answered` gets whether to use the older
/// folder; closing the dialog keeps the current one.
pub(crate) fn ask(
    repair: Repair,
    answered: impl FnOnce(&Repair, bool, &mut App) + 'static,
    cx: &mut App,
) {
    use crate::components::modal;
    let folder = |name: &str, folder: &Folder| {
        format!("{}: {}\n{}", tr(name), folder.path, folder.changed_text())
    };
    let description = [
        tr("game_details.epic_prefix_question").to_string(),
        folder("game_details.epic_prefix_current", &repair.current),
        folder("game_details.epic_prefix_older", &repair.older),
        tr("game_details.epic_prefix_question_saves").to_string(),
    ]
    .join("\n\n");
    // either button, once
    let answered = Rc::new(RefCell::new(Some(answered)));
    let choose = move |use_older: bool, cx: &mut App| {
        let answered = answered.borrow_mut().take();
        if let Some(answered) = answered {
            answered(&repair, use_older, cx);
        }
    };
    let keep = choose.clone();
    let confirm = modal::Confirm::new(
        tr("game_details.epic_prefix_title"),
        description.into(),
        tr("game_details.epic_prefix_use_older"),
        tr("game_details.epic_prefix_keep"),
        false,
        move |_, cx| choose(true, cx),
    )
    .pinned_with_cancel(move |_, cx| keep(false, cx));
    modal::when_idle(move |cx| modal::confirm(confirm, cx), cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "fortnite";

    fn root() -> PathBuf {
        PathBuf::from("/prefixes")
    }

    fn owner() -> Value {
        json!({"environment": "production", "userId": "u", "epicAccountId": "e"})
    }

    fn older_in(root: &Path) -> PathBuf {
        let owner = hydra_epic::installation::parse_owner(Some(&owner())).unwrap();
        hydra_epic::linux::default_prefix(root, &owner, "Art")
    }

    fn game(prefix: Option<&Path>) -> Map<String, Value> {
        let game = json!({
            "shop": "epic", "objectId": ID,
            "winePrefixPath": prefix.map(|p| p.to_string_lossy()),
            "epicInstallation": {"owner": owner(), "artifactId": "Art", "platform": "Windows"},
        });
        game.as_object().unwrap().clone()
    }

    #[test]
    fn a_wrong_pin_finds_the_older_folder_beside_it() {
        let found = older_prefix(ID, &game(Some(&root().join(ID))), |p| {
            p == older_in(&root())
        });
        assert_eq!(found, Some((root().join(ID), older_in(&root()))));
    }

    #[test]
    fn a_missing_or_broken_older_folder_offers_nothing() {
        assert_eq!(
            older_prefix(ID, &game(Some(&root().join(ID))), |_| false),
            None
        );
    }

    #[test]
    fn a_folder_the_player_picked_is_left_alone() {
        for picked in ["/mine", "/prefixes/other", "/prefixes/fortnite/pfx", ID, ""] {
            let game = game(Some(Path::new(picked)));
            assert_eq!(older_prefix(ID, &game, |_| true), None, "{picked}");
        }
        assert_eq!(older_prefix(ID, &game(None), |_| true), None);
    }

    #[test]
    fn a_repaired_game_is_not_asked_again() {
        let game = game(Some(&older_in(&root())));
        assert_eq!(older_prefix(ID, &game, |_| true), None);
    }

    #[test]
    fn only_a_windows_install_managed_through_epic_counts() {
        let pinned = game(Some(&root().join(ID)));
        let with = |key: &str, value: Value| {
            let mut game = pinned.clone();
            game.insert(key.into(), value);
            older_prefix(ID, &game, |_| true)
        };
        assert_eq!(with("shop", json!("steam")), None);
        assert_eq!(with("epicInstallation", Value::Null), None);
        let mut mac = pinned["epicInstallation"].clone();
        mac["platform"] = json!("Mac");
        assert_eq!(with("epicInstallation", mac), None);
        let mut nobody = pinned["epicInstallation"].clone();
        nobody["owner"] = Value::Null;
        assert_eq!(with("epicInstallation", nobody), None);
    }

    /// The first change pins the game under the root it had then; later
    /// changes leave the pin. A folder under a newer root isn't its own.
    #[test]
    fn only_the_root_of_the_pin_is_searched() {
        let newer = PathBuf::from("/newer");
        let pinned = game(Some(&root().join(ID)));
        assert_eq!(older_prefix(ID, &pinned, |p| p == older_in(&newer)), None);
        assert!(older_prefix(ID, &pinned, |p| p == older_in(&root())).is_some());
    }

    /// A temporary folder, removed with it.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("hydra-epic-prefix-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Temp(folder)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn make_prefix(path: &Path) {
        for folder in ["dosdevices", "drive_c"] {
            std::fs::create_dir_all(path.join(folder)).unwrap();
        }
        for file in ["system.reg", "user.reg", "userdef.reg"] {
            std::fs::write(path.join(file), "").unwrap();
        }
    }

    #[test]
    fn the_folders_on_disk_decide() {
        let temp = Temp::new("disk");
        let game = game(Some(&temp.0.join(ID)));
        assert_eq!(find(ID, &game), None);
        let older = older_in(&temp.0);
        std::fs::create_dir_all(older.join("drive_c")).unwrap();
        assert_eq!(find(ID, &game), None);
        make_prefix(&older);
        // the game never ran in the new folder
        let repair = find(ID, &game).unwrap();
        assert_eq!(repair.current.changed, None);
        assert!(repair.older.changed.is_some());
        make_prefix(&temp.0.join(ID));
        assert!(find(ID, &game).unwrap().current.changed.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_older_folder_is_the_older_folder() {
        let temp = Temp::new("link");
        let older = older_in(&temp.0);
        make_prefix(&older);
        std::os::unix::fs::symlink(&older, temp.0.join(ID)).unwrap();
        assert_eq!(find(ID, &game(Some(&temp.0.join(ID)))), None);
    }

    #[test]
    fn an_answer_changes_only_the_saved_path() {
        let temp = Temp::new("answer");
        let db = Db::open(temp.0.join("db")).unwrap();
        let key = keys::game("epic", ID);
        let read = || -> Map<String, Value> { db.get_in(keys::GAMES, &key).unwrap() };
        let start = game(Some(&root().join(ID)));
        db.put_in(keys::GAMES, &key, &start).unwrap();
        let folder = |path: PathBuf| Folder {
            path: path.to_string_lossy().into_owned(),
            changed: None,
        };
        let repair = Repair {
            current: folder(root().join(ID)),
            older: folder(older_in(&root())),
        };

        assert!(!write_answer(&db, ID, &repair, false));
        let mut expected = start.clone();
        expected.insert(ANSWERED.into(), json!(true));
        assert_eq!(read(), expected);

        // the tab still offers it after a no
        assert!(write_answer(&db, ID, &repair, true));
        expected.insert("winePrefixPath".into(), json!(repair.older.path));
        assert_eq!(read(), expected);

        // the player picked another folder while the question was open
        expected.insert("winePrefixPath".into(), json!("/mine"));
        db.put_in(keys::GAMES, &key, &expected).unwrap();
        assert!(!write_answer(&db, ID, &repair, true));
        assert_eq!(read(), expected);
    }
}
