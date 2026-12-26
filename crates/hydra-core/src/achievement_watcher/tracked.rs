use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Bound::{Excluded, Unbounded};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{FilesById, Game, Layout, Live, Scans, Watcher};
use crate::achievement_files::{
    self, AchievementFile, AchievementSource, Folders, alternative_object_ids,
};
use crate::file_notes::{self, Note};
#[cfg(windows)]
use crate::file_watch::Tracker;
#[cfg(target_os = "linux")]
use crate::folder_watch::Tracker;
use crate::{achievement_epic, achievement_game_files, achievement_wake, work_pace};

const FULL_LOOK_TICKS: usize = 300;
const GAMES_LOOK_TICKS: usize = 20;
const STEAM_LISTING_MIN_GAMES: usize = 32;
const JOURNAL_RETRY: Duration = Duration::from_secs(60);
const MAX_POLLED: usize = 32;
const POLLED_RETRY: Duration = Duration::from_secs(10 * 60);
const SHARED_FOLDER_GAMES: [&str; 1] = ["205100"];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Unit {
    Folder(usize),
    Shared(Arc<str>),
    Locations(Arc<str>),
    Game(Arc<str>),
}

struct Known {
    game: Arc<Game>,
    files: Vec<PathBuf>,
}

#[derive(Default, PartialEq, Eq)]
struct Preferences {
    is_steam_enabled: bool,
    prefixes: Option<String>,
}

impl Preferences {
    fn of(prefs: Option<&Value>) -> Preferences {
        let prefixes = prefs.and_then(|prefs| prefs.get("defaultWinePrefixPath"));
        Preferences {
            is_steam_enabled: Watcher::is_steam_enabled(prefs),
            prefixes: prefixes.and_then(Value::as_str).map(str::to_string),
        }
    }
}

struct Tracked {
    tracker: Tracker<Unit>,
    folders: Vec<PathBuf>,
    scans: Scans,
    shared: BTreeSet<Arc<str>>,
    games: BTreeMap<Arc<str>, Known>,
    generation: Option<u64>,
    preferences: Preferences,
    running: HashSet<String>,
    tick: usize,
    last_game: Option<Arc<str>>,
}

#[derive(Default)]
pub(super) struct Slot {
    tracked: Option<Tracked>,
    retry_at: Option<Instant>,
}

#[derive(Default)]
struct Due {
    folders: BTreeSet<usize>,
    shared: BTreeSet<Arc<str>>,
    locations: BTreeSet<Arc<str>>,
    games: BTreeSet<Arc<str>>,
}

impl Due {
    fn add(&mut self, unit: Unit) {
        match unit {
            Unit::Folder(index) => self.folders.insert(index),
            Unit::Shared(id) => self.shared.insert(id),
            Unit::Locations(key) => self.locations.insert(key),
            Unit::Game(key) => self.games.insert(key),
        };
    }
}

fn changed_ids(known: Option<&FilesById>, found: &FilesById) -> Vec<Arc<str>> {
    let Some(known) = known else {
        return Vec::new();
    };
    known
        .keys()
        .chain(found.keys())
        .filter(|id| known.get(*id) != found.get(*id))
        .map(|id| Arc::from(id.as_str()))
        .collect()
}

impl Tracked {
    fn new(folders: Option<&Folders>) -> Option<Tracked> {
        let mut tracker = Tracker::new();
        if !tracker.has_journal(folders.map_or(Path::new("/"), |folders| &folders.app_data)) {
            return None;
        }
        Some(Tracked {
            tracker,
            folders: folders.map_or_else(Vec::new, achievement_files::shared_folders),
            scans: Scans {
                static_files: folders.map(|_| Default::default()),
                nested_files: folders.map(|_| Default::default()),
                steam: None,
            },
            shared: BTreeSet::new(),
            games: BTreeMap::new(),
            generation: None,
            preferences: Preferences::default(),
            running: HashSet::new(),
            tick: 0,
            last_game: None,
        })
    }

    fn compare_shared_folders(&self, folders: &Folders) -> Vec<Arc<str>> {
        if self.tick == 0 {
            let found = achievement_files::find_all(folders);
            changed_ids(self.scans.static_files.as_ref(), &found)
        } else if self.tick == FULL_LOOK_TICKS / 2 {
            let found = achievement_game_files::find_nested(folders);
            changed_ids(self.scans.nested_files.as_ref(), &found)
        } else {
            Vec::new()
        }
    }

    fn next_games(&mut self) -> Vec<Arc<str>> {
        if self.tick % GAMES_LOOK_TICKS != GAMES_LOOK_TICKS / 2 {
            return Vec::new();
        }
        let count = self
            .games
            .len()
            .div_ceil(FULL_LOOK_TICKS / GAMES_LOOK_TICKS);
        let from = self.last_game.take().map_or(Unbounded, Excluded);
        let next: Vec<Arc<str>> = self
            .games
            .range((from, Unbounded))
            .map(|(key, _)| key.clone())
            .take(count)
            .collect();
        self.last_game = next.last().cloned();
        next
    }

    fn look_at_folder(&mut self, index: usize, due: &mut Due) {
        let (names, notes) = file_notes::record(|| {
            file_notes::read_dir(&self.folders[index])
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| Arc::from(entry.file_name().to_string_lossy()))
                        .collect::<Vec<Arc<str>>>()
                })
                .unwrap_or_default()
        });
        self.tracker.watch(&Unit::Folder(index), &notes);
        for name in names {
            if self.shared.insert(name.clone()) {
                due.shared.insert(name);
            }
        }
    }

    fn look_at_shared(&mut self, id: Arc<str>, folders: &Folders, due: &mut Due) {
        let ((static_files, nested_files), mut notes) = file_notes::record(|| {
            (
                achievement_files::find_for_id(&id, folders),
                achievement_game_files::nested_for_id(&id, folders),
            )
        });
        for (files, found) in [
            (&mut self.scans.static_files, static_files),
            (&mut self.scans.nested_files, nested_files),
        ] {
            notes.extend(found.iter().map(note_of));
            if let Some(files) = files {
                if found.is_empty() {
                    files.remove(&*id);
                } else {
                    files.insert(id.to_string(), found);
                }
            }
        }
        self.tracker.watch(&Unit::Shared(id.clone()), &notes);
        for owner in std::iter::once(&*id).chain(SHARED_FOLDER_GAMES) {
            if owner == &*id
                || alternative_object_ids(owner)
                    .iter()
                    .any(|other| **other == *id)
            {
                let key = hydra_db::keys::game("steam", owner);
                if let Some((key, _)) = self.games.get_key_value(key.as_str()) {
                    due.games.insert(key.clone());
                }
            }
        }
    }

    fn games_with<'a>(
        &'a self,
        is_match: impl Fn(&Known) -> bool + 'a,
    ) -> impl Iterator<Item = Arc<str>> + 'a {
        self.games
            .iter()
            .filter(move |(_, known)| is_match(known))
            .map(|(key, _)| key.clone())
    }
}

impl Watcher {
    pub(super) fn touch(&self, game_key: &str) {
        self.touched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(game_key.to_string());
    }

    fn shared_folders(&self) -> Option<&Folders> {
        match &self.config.layout {
            Layout::Windows(folders) => Some(folders),
            Layout::Wine { .. } => None,
        }
    }

    pub(super) fn tracked_start(&self) -> Option<Vec<Live>> {
        let folders = self.shared_folders();
        let mut slot = self.tracked.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(mut state) = self.state.lock() {
            state.locations.forget_all();
        }
        slot.tracked = Tracked::new(folders);
        let tracked = slot.tracked.as_mut()?;
        let mut due = Due::default();
        due.folders.extend(0..tracked.folders.len());
        if !self.sync_games(tracked, &mut due) {
            self.stop_tracking(&mut slot);
            return None;
        }
        let prefs = self.preferences();
        tracked.preferences = Preferences::of(prefs.as_ref());
        for index in std::mem::take(&mut due.folders) {
            tracked.look_at_folder(index, &mut due);
            work_pace::rest();
        }
        if let Some(folders) = folders {
            for id in std::mem::take(&mut due.shared) {
                tracked.look_at_shared(id, folders, &mut due);
                work_pace::rest();
            }
        }
        tracked.scans.steam = self.config.steam.listing();
        let found = due
            .games
            .iter()
            .filter_map(|key| {
                work_pace::rest();
                self.find_tracked(tracked, key, prefs.as_ref())
            })
            .collect();
        Some(found)
    }

    pub(super) fn tracked_pass(&self) -> Option<Vec<Live>> {
        let folders = self.shared_folders();
        let mut slot = self.tracked.lock().unwrap_or_else(|e| e.into_inner());
        let hits = match slot.tracked.as_mut().map(|t| t.tracker.changed()) {
            Some(Ok(hits)) => hits,
            lost => {
                if let Some(Err(error)) = lost {
                    log::warn!(target: "achievements", "change journal lost, polling every game: {error}");
                    self.stop_tracking(&mut slot);
                    slot.retry_at = Some(Instant::now() + JOURNAL_RETRY);
                }
                if slot.retry_at.is_some_and(|at| Instant::now() < at) {
                    return None;
                }
                slot.tracked = Tracked::new(folders);
                if slot.tracked.is_none() {
                    slot.retry_at = Some(Instant::now() + JOURNAL_RETRY);
                }
                HashSet::new()
            }
        };
        let tracked = slot.tracked.as_mut()?;
        let mut due = Due::default();
        let mut compared = BTreeSet::new();
        for unit in hits {
            due.add(unit);
        }
        for unit in tracked.tracker.polled() {
            match unit {
                Unit::Game(key) => drop(compared.insert(key.clone())),
                unit => due.add(unit.clone()),
            }
        }
        if tracked.generation.is_none() {
            due.folders.extend(0..tracked.folders.len());
        } else {
            tracked.tick = (tracked.tick + 1) % FULL_LOOK_TICKS;
            if let Some(folders) = folders {
                due.shared.extend(tracked.compare_shared_folders(folders));
            }
        }
        if !self.sync_games(tracked, &mut due) {
            self.stop_tracking(&mut slot);
            return Some(Vec::new());
        }
        let prefs = self.preferences();
        let preferences = Preferences::of(prefs.as_ref());
        if tracked.preferences != preferences {
            tracked.preferences = preferences;
            due.games.extend(tracked.games.keys().cloned());
        }
        self.add_timed(tracked, &mut due);
        for index in std::mem::take(&mut due.folders) {
            tracked.look_at_folder(index, &mut due);
        }
        if let Some(folders) = folders {
            for id in std::mem::take(&mut due.shared) {
                tracked.look_at_shared(id, folders, &mut due);
            }
        }
        for key in std::mem::take(&mut due.locations) {
            self.forget_tracked_locations(tracked, &key, &mut due);
        }
        compared.extend(tracked.next_games());
        tracked.scans.steam = (due.games.len() + compared.len() >= STEAM_LISTING_MIN_GAMES)
            .then(|| self.config.steam.listing())
            .flatten();
        for key in compared {
            if !due.games.contains(&key) && self.has_other_files(tracked, &key, prefs.as_ref()) {
                due.games.insert(key);
            }
        }
        let mut live = Vec::new();
        for key in due.games {
            live.extend(self.look_at_tracked(tracked, &key, prefs.as_ref()));
        }
        if tracked.tracker.polled().count() > MAX_POLLED {
            log::info!(target: "achievements", "too many places without a change journal, polling every game");
            self.stop_tracking(&mut slot);
            slot.retry_at = Some(Instant::now() + POLLED_RETRY);
        }
        Some(live)
    }

    fn stop_tracking(&self, slot: &mut Slot) {
        slot.tracked = None;
        if let Ok(mut state) = self.state.lock() {
            state.locations.stop_watching();
        }
    }

    fn sync_games(&self, tracked: &mut Tracked, due: &mut Due) -> bool {
        let Some(games) = self.refreshed_games() else {
            return false;
        };
        if tracked.generation == games.generation() {
            return true;
        }
        tracked.generation = games.generation();
        let removed: Vec<Arc<str>> = tracked
            .games
            .keys()
            .filter(|key| !games.entries().contains_key(&***key))
            .cloned()
            .collect();
        for key in removed {
            tracked.games.remove(&key);
            due.games.remove(&key);
            tracked.tracker.forget(&Unit::Locations(key.clone()));
            tracked.tracker.forget(&Unit::Game(key));
        }
        for (key, game) in games.entries() {
            if let Some(known) = tracked.games.get_mut(key.as_str()) {
                if Arc::ptr_eq(&known.game, game) {
                    continue;
                }
                let is_same = known.game.executable == game.executable
                    && known.game.wine_prefix == game.wine_prefix;
                known.game = game.clone();
                if is_same {
                    continue;
                }
            }
            let key: Arc<str> = Arc::from(key.as_str());
            tracked.games.entry(key.clone()).or_insert_with(|| Known {
                game: game.clone(),
                files: Vec::new(),
            });
            due.games.insert(key);
        }
        true
    }

    fn add_timed(&self, tracked: &mut Tracked, due: &mut Due) {
        let running = achievement_wake::running_keys();
        let mut keys = std::mem::take(&mut *self.touched.lock().unwrap_or_else(|e| e.into_inner()));
        keys.extend(achievement_epic::due_retries());
        keys.extend(tracked.running.difference(&running).cloned());
        for key in &running {
            if let Some(known) = tracked.games.get(key.as_str())
                && known.game.shop == "steam"
            {
                let ids = alternative_object_ids(&known.game.object_id);
                due.shared.extend(ids.into_iter().map(Arc::from));
            }
        }
        keys.extend(running.iter().cloned());
        tracked.running = running;
        for key in keys {
            if let Some((key, _)) = tracked.games.get_key_value(key.as_str()) {
                due.games.insert(key.clone());
            }
        }
        let Ok(state) = self.state.lock() else {
            return;
        };
        let retries = state.files.due_retries();
        let expired = state.locations.expired();
        if !retries.is_empty() || !expired.is_empty() {
            due.games.extend(tracked.games_with(|known| {
                known.files.iter().any(|path| retries.contains(path))
                    || (known.game.executable.as_ref())
                        .is_some_and(|path| expired.contains(Path::new(path)))
            }));
        }
    }

    fn forget_tracked_locations(&self, tracked: &mut Tracked, key: &Arc<str>, due: &mut Due) {
        let Some(executable) = tracked
            .games
            .get(key)
            .and_then(|known| known.game.executable.clone())
        else {
            return;
        };
        if let Ok(mut state) = self.state.lock() {
            state.locations.forget(Path::new(&executable));
        }
        due.games.extend(
            tracked.games_with(|known| known.game.executable.as_ref() == Some(&executable)),
        );
    }

    fn has_other_files(&self, tracked: &Tracked, key: &str, prefs: Option<&Value>) -> bool {
        let Some(known) = tracked.games.get(key) else {
            return false;
        };
        let files = self.files_of(&known.game, prefs, &tracked.scans);
        if paths_of(&files) != known.files {
            return true;
        }
        self.look(known.game.clone(), files);
        false
    }

    fn look_at_tracked(
        &self,
        tracked: &mut Tracked,
        key: &Arc<str>,
        prefs: Option<&Value>,
    ) -> Option<Live> {
        let (game, files) = self.find_tracked(tracked, key, prefs)?;
        self.look(game, files)
    }

    fn find_tracked(
        &self,
        tracked: &mut Tracked,
        key: &Arc<str>,
        prefs: Option<&Value>,
    ) -> Option<Live> {
        let game = tracked.games.get(key)?.game.clone();
        let (files, mut notes) = file_notes::record(|| self.files_of(&game, prefs, &tracked.scans));
        self.watch_locations(tracked, key);
        notes.extend(files.iter().map(note_of));
        tracked.tracker.watch(&Unit::Game(key.clone()), &notes);
        if let Some(known) = tracked.games.get_mut(key) {
            known.files = paths_of(&files);
        }
        Some((game, files))
    }

    fn watch_locations(&self, tracked: &mut Tracked, key: &Arc<str>) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let unit = Unit::Locations(key.clone());
        for (executable, notes) in state.locations.take_recorded() {
            if !tracked.tracker.watch(&unit, &notes) {
                tracked.tracker.forget(&unit);
            } else if Tracker::<Unit>::SEES_TREES || !notes.iter().any(Note::is_tree) {
                state.locations.keep_watched(&executable);
            }
        }
    }
}

fn note_of(file: &AchievementFile) -> Note {
    match file.source {
        AchievementSource::FilePerUnlock => Note::List(file.path.clone()),
        _ => Note::Path(file.path.clone()),
    }
}

fn paths_of(files: &[AchievementFile]) -> Vec<PathBuf> {
    files.iter().map(|file| file.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;

    use hydra_db::{Db, keys};
    use serde_json::json;

    use super::super::{Config, Events, UnlockNotice};
    use super::*;
    use crate::achievement_game_files::{
        GameFilesQuery, LocationsCache, SteamInstall, collect_game_files,
    };
    use crate::achievement_store::{Entry, Memory};
    use crate::achievements::Achievement;
    use crate::api::HydraApi;

    const GAMES: usize = 12;
    const ROUNDS: usize = 40;
    const EPIC_NAMESPACE: &str = "0123456789abcdef0123456789abcdef";

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Events for Heard {
        fn unlocked(&self, notice: UnlockNotice) {
            self.0.lock().unwrap().push(notice.game_title);
        }
        fn combined(&self, _: usize, _: usize) {}
        fn updated(&self, _: &str, _: &str, _: Vec<Achievement>) {}
        fn wants_updates(&self, _: &str, _: &str) -> bool {
            false
        }
    }

    struct World {
        root: PathBuf,
        folders: Folders,
        heard: Arc<Heard>,
        watcher: Arc<Watcher>,
    }

    impl World {
        fn new(name: &str) -> World {
            let root =
                std::env::temp_dir().join(format!("hydra-tracked-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let prefix = root.join("prefix");
            fs::create_dir_all(prefix.join("drive_c/users/user")).unwrap();
            let folders = Folders::wine(&prefix, "user");
            for folder in [
                &folders.app_data,
                &folders.local_app_data,
                &folders.documents,
                &folders.public_documents,
                &folders.program_data,
            ] {
                fs::create_dir_all(folder).unwrap();
            }
            let steam = root.join("Steam");
            fs::create_dir_all(steam.join("userdata").join("11")).unwrap();
            let db = Arc::new(Db::open(root.join("db")).unwrap());
            let memory: &'static Memory = Box::leak(Box::default());
            for index in 0..GAMES {
                let id = (400 + index).to_string();
                let game = root.join("Games").join(format!("g{index}"));
                let executable = game.join(if index % 2 == 0 { "bin" } else { "" });
                put_game(&db, "steam", &id, &executable.join("game.exe"));
                memory.set("steam", &id, definitions());
            }
            let epic = format!("{EPIC_NAMESPACE}:item");
            put_game(
                &db,
                "epic",
                &epic,
                &root.join("Games").join("e").join("game.exe"),
            );
            memory.set("epic", &epic, definitions());
            let _ = rustls::crypto::ring::default_provider().install_default();
            let api = Arc::new(HydraApi::new(db.clone(), reqwest::blocking::Client::new()));
            let heard = Arc::new(Heard::default());
            let config = Config {
                layout: if cfg!(windows) {
                    Layout::Windows(folders.clone())
                } else {
                    Layout::Wine {
                        roots: None,
                        user: "user".into(),
                    }
                },
                steam: SteamInstall::at(Some(steam)),
                sync_disabled: true,
            };
            let watcher = Watcher::with_memory(api, db, config, heard.clone(), memory);
            watcher
                .pre_searched
                .store(true, std::sync::atomic::Ordering::SeqCst);
            World {
                root,
                folders,
                heard,
                watcher,
            }
        }

        fn is_tracked(&self) -> bool {
            self.watcher.watch_pass();
            let is_tracked = self.watcher.tracked.lock().unwrap().tracked.is_some();
            if !is_tracked {
                eprintln!("skipped: no change journal here");
            }
            is_tracked
        }

        fn candidates(&self) -> Vec<PathBuf> {
            let f = &self.folders;
            let mut paths = vec![
                f.app_data
                    .join("NemirtingasEpicEmu/p1")
                    .join(EPIC_NAMESPACE)
                    .join("achievements.json"),
                f.app_data
                    .join("NemirtingasEpicEmu/p2")
                    .join(EPIC_NAMESPACE)
                    .join("achievements.json"),
                f.public_documents.join("Epic/RUNE/App/achievements.ini"),
                f.app_data
                    .join("NemirtingasGalaxyEmu/p/77/achievements.json"),
            ];
            for index in 0..GAMES {
                let id = (400 + index).to_string();
                let game = self.root.join("Games").join(format!("g{index}"));
                let steam = self.root.join("Steam");
                paths.extend([
                    f.app_data
                        .join("GSE Saves")
                        .join(&id)
                        .join("achievements.json"),
                    f.app_data
                        .join("GSE Saves")
                        .join(&id)
                        .join("s/achievements.json"),
                    f.public_documents
                        .join("Steam/CODEX")
                        .join(&id)
                        .join("achievements.ini"),
                    f.public_documents
                        .join("OnlineFix")
                        .join(&id)
                        .join("Stats/Achievements.ini"),
                    f.program_data
                        .join("RLD!")
                        .join(&id)
                        .join("achievements.ini"),
                    game.join("user_stats.ini"),
                    game.join("bin/SteamData/user_stats.ini"),
                    game.join("bin/steam_settings/9/achievements.json"),
                    game.join("a/b/steam_settings/9/achievements.json"),
                    game.join("3DMGAME/p/stats/achievements.ini"),
                    game.join("UniverseLANData/Achievements.ini"),
                    game.join("goggame-77.info"),
                    game.join("bin/steam_api64.dll"),
                    steam
                        .join("userdata/11/config/librarycache")
                        .join(format!("{id}.json")),
                    steam.join(format!("appcache/stats/UserGameStats_11_{id}.bin")),
                ]);
            }
            paths
        }

        fn assert_same_as_a_full_look(&self, what: &str) {
            let watcher = &self.watcher;
            let scans = watcher.shared_scans();
            let slot = watcher.tracked.lock().unwrap();
            let tracked = slot.tracked.as_ref().unwrap();
            assert_eq!(tracked.games.len(), GAMES + 1);
            for (key, known) in &tracked.games {
                let query = GameFilesQuery {
                    shop: &known.game.shop,
                    object_id: &known.game.object_id,
                    executable: known.game.executable.as_deref().map(Path::new),
                    folders: &self.folders,
                    steam: Some(&watcher.config.steam),
                    steam_listing: scans.steam.as_ref(),
                    steam_install: Some(&watcher.config.steam),
                    static_files: scans.static_files.as_ref(),
                    nested_files: scans.nested_files.as_ref(),
                    all_profiles: false,
                };
                let mut locations = LocationsCache::default();
                let expected = if cfg!(windows) {
                    collect_game_files(&query, &mut locations)
                } else {
                    let mut state = watcher.state.lock().unwrap();
                    collect_game_files(&query, &mut state.locations)
                };
                assert_eq!(known.files, paths_of(&expected), "{key} after {what}");
                let state = watcher.state.lock().unwrap();
                for path in &known.files {
                    let modified = fs::metadata(path).unwrap().modified().unwrap();
                    assert_eq!(
                        state.files.stats.get(path),
                        Some(&Some(modified)),
                        "{} after {what}",
                        path.display()
                    );
                }
            }
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn put_game(db: &Db, shop: &str, object_id: &str, executable: &Path) {
        let games = executable.ancestors().find(|path| path.ends_with("Games"));
        let prefix = games.unwrap().with_file_name("prefix");
        let record = json!({
            "shop": shop, "objectId": object_id, "title": format!("{shop} {object_id}"),
            "executablePath": executable, "isDeleted": false, "winePrefixPath": prefix,
        });
        db.put_in(keys::GAMES, &keys::game(shop, object_id), &record)
            .unwrap();
    }

    fn definitions() -> Entry {
        Entry {
            definitions: vec![json!({ "name": "A", "displayName": "A" })],
            language: Some("en".into()),
            ..Entry::default()
        }
    }

    fn write(path: &Path, contents: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn random_changes_are_seen_like_a_full_look() {
        let world = World::new("random");
        if !world.is_tracked() {
            return;
        }
        let candidates = world.candidates();
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for round in 0..ROUNDS {
            let mut what = format!("round {round}:");
            for _ in 0..=random(4) {
                let path = &candidates[random(candidates.len())];
                let (operation, _) = match random(8) {
                    0..=3 => ("write", write(path, &round.to_string())),
                    4 => ("delete", drop(fs::remove_file(path))),
                    5 => (
                        "delete folder",
                        drop(fs::remove_dir_all(path.parent().unwrap())),
                    ),
                    6 => {
                        let other = &candidates[random(candidates.len())];
                        ("move", drop(fs::rename(path, other)))
                    }
                    _ => {
                        let folder = path.ancestors().nth(1 + random(3)).unwrap();
                        let moved = folder.with_extension("moved");
                        let result = match moved.exists() {
                            true => fs::rename(&moved, folder),
                            false => fs::rename(folder, &moved),
                        };
                        ("move folder", drop(result))
                    }
                };
                what = format!("{what} {operation} {}", path.display());
            }
            world.watcher.watch_pass();
            world.assert_same_as_a_full_look(&what);
        }
    }

    #[test]
    fn an_unlock_is_announced_on_the_next_look() {
        let world = World::new("unlock");
        if !world.is_tracked() {
            return;
        }
        let id = "403";
        let saves = world.folders.app_data.join("Goldberg SteamEmu Saves");
        let file = saves.join(id).join("achievements.json");
        write(&file, r#"{"A":{"earned":false}}"#);
        world.watcher.watch_pass();
        assert!(world.heard.0.lock().unwrap().is_empty());
        write(&file, r#"{"A":{"earned":true,"earned_time":5}}"#);
        world.watcher.watch_pass();
        assert_eq!(*world.heard.0.lock().unwrap(), ["steam 403"]);
        world.watcher.watch_pass();
        assert_eq!(world.heard.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn library_and_preference_changes_are_followed() {
        let world = World::new("library");
        if !world.is_tracked() {
            return;
        }
        let other = world.root.join("Games").join("other");
        write(&other.join("user_stats.ini"), "a");
        let db = &world.watcher.db;
        put_game(db, "steam", "400", &other.join("game.exe"));
        let cache = world
            .root
            .join("Steam/userdata/11/config/librarycache/401.json");
        write(&cache, "[]");
        world.watcher.watch_pass();
        world.assert_same_as_a_full_look("the executable changed");
        let files = |key: &str| {
            let slot = world.watcher.tracked.lock().unwrap();
            let known = slot.tracked.as_ref().unwrap().games.get(key);
            known.map(|known| known.files.clone())
        };
        assert_eq!(files("steam:400").unwrap(), [other.join("user_stats.ini")]);
        assert_eq!(files("steam:401").unwrap(), std::slice::from_ref(&cache));
        db.put(
            keys::USER_PREFERENCES,
            &json!({ "enableSteamAchievements": false }),
        )
        .unwrap();
        db.delete_in(keys::GAMES, "steam:400").unwrap();
        world.watcher.watch_pass();
        assert_eq!(files("steam:400"), None);
        assert!(files("steam:401").unwrap().is_empty());
    }

    #[test]
    fn games_without_a_journal_are_polled() {
        let world = World::new("polled");
        if !world.is_tracked() {
            return;
        }
        let file = world.root.join("Games/g1/user_stats.ini");
        let lose = |count: usize| {
            let mut slot = world.watcher.tracked.lock().unwrap();
            let tracker = &mut slot.tracked.as_mut().unwrap().tracker;
            let nowhere = PathBuf::from(if cfg!(windows) {
                r"\\?\GLOBALROOT\Device\Null\a.ini"
            } else {
                "/proc/self/a.ini"
            });
            for index in 0..count {
                let key = match index {
                    0 => "steam:401".into(),
                    _ => format!("steam:x{index}"),
                };
                tracker.watch(&Unit::Game(Arc::from(key)), &[Note::Path(nowhere.clone())]);
            }
        };
        lose(1);
        write(&file, "a");
        world.watcher.watch_pass();
        world.assert_same_as_a_full_look("a polled game's file appeared");
        lose(MAX_POLLED + 2);
        world.watcher.watch_pass();
        assert!(world.watcher.tracked.lock().unwrap().tracked.is_none());
        fs::write(&file, "ab").unwrap();
        world.watcher.watch_pass();
        assert!(world.watcher.tracked.lock().unwrap().tracked.is_none());
        let modified = fs::metadata(&file).unwrap().modified().unwrap();
        let state = world.watcher.state.lock().unwrap();
        assert_eq!(state.files.stats.get(&file), Some(&Some(modified)));
    }

    #[test]
    fn a_running_game_is_looked_at_every_time() {
        let world = World::new("running");
        if !world.is_tracked() {
            return;
        }
        let file = world.root.join("Games/g11/user_stats.ini");
        write(&file, "a");
        world.watcher.watch_pass();
        achievement_wake::set_running(HashSet::from(["steam:411".to_string()]));
        for _ in 0..2 {
            world
                .watcher
                .state
                .lock()
                .unwrap()
                .files
                .stats
                .remove(&file);
            let live = world.watcher.watch_pass();
            assert_eq!(live.len(), 1);
            assert_eq!(paths_of(&live[0].1), std::slice::from_ref(&file));
            let state = world.watcher.state.lock().unwrap();
            assert!(state.files.stats.contains_key(&file));
        }
        achievement_wake::set_running(HashSet::new());
        assert!(world.watcher.watch_pass().is_empty());
    }
}
