//! Steam itself starts a game: one that it installed, or one in a folder of
//! its own that steamcmd filled. This is `tools/wine/steam-play.sh` of the
//! runtime.
//!
//! Games in Valve's wrapper want this: started on their own they end with
//! "Application load error". Steam only starts what is in its library, so for
//! the time of the game the library gets a link to the folder and a copy of
//! Steam's file about the game, `steamapps/appmanifest_<app id>.acf`. A note
//! of it, `playing`, is there before the link and goes after it, so that the
//! next start can take out what a crash left behind.
//!
//! Before the game Steam may run installers, from the game's folder too, and
//! may ask its user something. Its log tells these from the game. What Steam
//! wrote is only compared here and never logged.

use std::collections::BTreeSet;

use super::*;
use crate::mac_wine::desktop;

/// Runs a command with Steam's lock until everything in the prefix has ended.
const RUN: &str = r#"printf '%s\n' "$WINEPREFIX" > "$1"; cd "$2" || exit 1; s=$0; shift 2; "$@"; c=$?; "$s" -w; exit $c"#;
/// Steam's own programs, which steamcmd adds to a game's folder.
const REDISTRIBUTABLES: &str = "228980";
/// Installed, with nothing left to do.
const COMPLETE: &str = "4";
const NOTES: [&str; 2] = ["playing", "ending"];

/// Seconds for Steam to start the game. Time doesn't count while Steam asks
/// its user something or updates the game.
const START_WAIT: u32 = 600;
/// Seconds for installers, shaders and the saves.
const PREPARE_WAIT: u32 = 1800;
/// Seconds to answer a licence, and the same when its window can't be found.
const LICENCE_WAIT: u32 = 1800;
const LICENCE_VARIABLE: &str = "HYDRA_STEAM_LICENCE";
const BLIND_WAIT: u32 = 300;
/// Seconds after an answered licence without a word from Steam.
const FORGOTTEN: u32 = 15;
/// Seconds for Steam to go on by itself once all licences are accepted.
const GOES_ON: u32 = 3;
/// Seconds without a word from Steam after it was asked once more.
const ASKED_WAIT: u32 = 120;
const SECOND: Duration = Duration::from_secs(1);
/// Looks without the game before it counts as ended: a launcher may end
/// before the game it starts.
const GONE_LOOKS: u32 = 5;
/// The game's process can show up later than the line in the log.
const SHOWS_UP: u32 = 10;

/// A game that Steam knows as installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub app: String,
    /// The game's folder in a library, by name.
    name: String,
    pub folder: PathBuf,
    manifest: PathBuf,
    /// In the library of Hydra's Steam already.
    in_library: bool,
}

/// A value of Steam's text format, wherever it is.
fn field(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut parts = line.split('"').skip(1);
        (parts.next() == Some(name)).then(|| parts.nth(1).map(str::to_string))?
    })
}

fn is_named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|found| found.eq_ignore_ascii_case(name))
}

/// The games that a `steamapps` folder has files about.
fn manifests(steamapps: &Path) -> Vec<(PathBuf, String)> {
    std::fs::read_dir(steamapps)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|entry| Some((entry.path(), std::fs::read_to_string(entry.path()).ok()?)))
        .filter(|(_, text)| field(text, "appid").as_deref() != Some(REDISTRIBUTABLES))
        .collect()
}

/// The game that Steam can start for this program, by the files that Steam or
/// steamcmd wrote. None for a game without them.
pub fn find(executable: &Path) -> Option<Installed> {
    let client = Client::current().map(|client| real(&client.steam_folder()));
    find_in(executable, client.as_deref())
}

fn find_in(executable: &Path, client: Option<&Path>) -> Option<Installed> {
    let program = executable.canonicalize().ok()?;
    let (folder, manifest, text, in_library) = program.ancestors().skip(1).find_map(|folder| {
        let common = folder.parent()?;
        let library = common
            .parent()
            .filter(|library| is_named(common, "common") && is_named(library, "steamapps"));
        let Some(library) = library else {
            // the folder of one game, which isn't a library
            let mut found = manifests(&folder.join("steamapps"));
            let one = found.len() == 1 && !folder.join("steam.exe").exists();
            let (manifest, text) = one.then(|| found.remove(0))?;
            return Some((folder, manifest, text, false));
        };
        let (manifest, text) = manifests(library).into_iter().find(|(_, text)| {
            field(text, "installdir").is_some_and(|dir| is_named(folder, &dir))
        })?;
        let ours = client.is_some_and(|client| library == real(&client.join("steamapps")));
        Some((folder, manifest, text, ours))
    })?;
    let (app, name) = (field(&text, "appid")?, field(&text, "installdir")?);
    let plain = !app.is_empty()
        && app.bytes().all(|byte| byte.is_ascii_digit())
        && !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\']);
    // Steam finishes what is in its own library
    let complete = in_library || field(&text, "StateFlags").as_deref() == Some(COMPLETE);
    (plain && complete).then(|| Installed {
        app,
        name,
        folder: folder.to_path_buf(),
        manifest,
        in_library,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    /// The game isn't there yet. What runs in its folder is an installer.
    Prepares,
    Plays,
    /// Steam quits, and the game leaves its library.
    Ends,
}

/// The game that Steam runs for Hydra. There is one client, so there is one.
#[derive(Clone, Debug)]
struct Session {
    prefix: PathBuf,
    folder: PathBuf,
    stage: Stage,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session_of(prefix: &Path) -> Option<Session> {
    let session = guard(&SESSION).clone()?;
    (session.prefix == real(prefix)).then_some(session)
}

pub(super) fn stage_of(prefix: &Path) -> Option<Stage> {
    session_of(prefix).map(|session| session.stage)
}

/// Steam starts, runs or ends a game in this prefix, and Hydra waits for it.
pub(in crate::mac_wine) fn is_busy(prefix: &Path) -> bool {
    session_of(prefix).is_some()
}

/// Steam still prepares the game: no program in the prefix is the game.
pub(in crate::mac_wine) fn is_preparing(prefix: &Path) -> bool {
    stage_of(prefix) == Some(Stage::Prepares)
}

/// The folder of the game that Steam runs in this prefix.
pub(in crate::mac_wine) fn folder_in(prefix: &Path) -> Option<PathBuf> {
    session_of(prefix).map(|session| session.folder)
}

fn set_stage(stage: Stage) {
    if let Some(session) = &mut *guard(&SESSION) {
        session.stage = stage;
    }
}

/// The game in Steam's library, until it is dropped.
struct Library {
    steamapps: PathBuf,
    notes: PathBuf,
    /// None for a game that belongs there.
    guest: Option<Installed>,
    /// Held while the game is there, as `steam-play.sh` does.
    _lock: File,
}

fn remove_link(link: &Path, folder: &Path) {
    match std::fs::read_link(link) {
        Ok(target) if target == folder => {
            if let Err(error) = std::fs::remove_file(link) {
                log::warn!("[mac_wine] {}: {error}", link.display());
            }
        }
        _ if link.symlink_metadata().is_ok() => {
            log::warn!("[mac_wine] {} isn't Hydra's link, it stays", link.display());
        }
        _ => {}
    }
}

/// Takes a game out of the library again. The note goes last.
fn leave(steamapps: &Path, notes: &Path, app: &str, name: &str, folder: &Path) {
    remove_link(&steamapps.join("common").join(name), folder);
    let _ = std::fs::remove_file(steamapps.join(format!("appmanifest_{app}.acf")));
    for note in NOTES {
        let _ = std::fs::remove_file(notes.join(note));
    }
}

/// Takes out what an earlier session left behind. The lock is held, and Steam
/// doesn't run.
fn tidy(steamapps: &Path, notes: &Path) {
    for note in NOTES {
        let Ok(text) = std::fs::read_to_string(notes.join(note)) else {
            continue;
        };
        // the prefix, the app, the name and the folder; half a note has no link
        let lines: Vec<&str> = text.lines().collect();
        if let [_, app, name, folder] = lines[..]
            && app.bytes().all(|byte| byte.is_ascii_digit())
            && !name.contains('/')
            && text.ends_with('\n')
        {
            log::info!("[mac_wine] {app} was left in Steam's library, it goes");
            leave(steamapps, notes, app, name, Path::new(folder));
        } else {
            let _ = std::fs::remove_file(notes.join(note));
        }
    }
}

impl Library {
    fn enter(client: &Client, game: &Installed, prefix: &Path) -> Result<Library, Failure> {
        let failed = broken("Steam's library");
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(client.folder.join("playing.lock"))
            .map_err(&failed)?;
        FileExt::try_lock_exclusive(&lock).map_err(|_| SteamProblem::Busy)?;
        let steamapps = client.steam_folder().join("steamapps");
        tidy(&steamapps, &client.folder);
        let mut library = Library {
            steamapps,
            notes: client.folder.clone(),
            guest: None,
            _lock: lock,
        };
        if game.in_library {
            return Ok(library);
        }
        let link = library.steamapps.join("common").join(&game.name);
        let manifest = library.manifest(&game.app);
        if link.symlink_metadata().is_ok() || manifest.exists() {
            let app = &game.app;
            return Err(Failure::Broken(format!(
                "Steam's library already has {app}, or its folder"
            )));
        }
        let place = [&prefix.to_string_lossy(), &*game.app, &*game.name];
        let folder = game.folder.to_string_lossy();
        if place.iter().any(|text| text.contains('\n')) || folder.contains('\n') {
            return Err(Failure::Broken("a folder's name has two lines".into()));
        }
        let note = format!("{}\n{folder}\n", place.join("\n"));
        let mut file = File::create(client.folder.join(NOTES[0])).map_err(&failed)?;
        file.write_all(note.as_bytes()).map_err(&failed)?;
        file.sync_all().map_err(&failed)?;
        library.guest = Some(game.clone());
        std::fs::create_dir_all(library.steamapps.join("common")).map_err(&failed)?;
        std::os::unix::fs::symlink(&game.folder, &link).map_err(&failed)?;
        std::fs::copy(&game.manifest, &manifest).map_err(&failed)?;
        Ok(library)
    }

    fn manifest(&self, app: &str) -> PathBuf {
        self.steamapps.join(format!("appmanifest_{app}.acf"))
    }

    /// Steam may have updated the game. Its folder has to say so, or Steam
    /// would do it again at the next start.
    fn keep_update(&self, game: &Installed) -> std::io::Result<()> {
        let new = std::fs::read_to_string(self.manifest(&game.app))?;
        let old = std::fs::read_to_string(&game.manifest)?;
        let build = |text: &str| field(text, "buildid");
        let complete = field(&new, "StateFlags").as_deref() == Some(COMPLETE);
        if complete && build(&new).is_some() && build(&new) != build(&old) {
            let next = game.manifest.with_extension("acf.new");
            std::fs::write(&next, new)?;
            std::fs::rename(next, &game.manifest)?;
        }
        Ok(())
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let Some(game) = self.guest.take() else {
            return;
        };
        if let Err(error) = self.keep_update(&game) {
            log::warn!("[mac_wine] {}: {error}", game.manifest.display());
        }
        let Installed {
            app, name, folder, ..
        } = &game;
        leave(&self.steamapps, &self.notes, app, name, folder);
    }
}

/// What Steam does before the game runs.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Starts,
    /// It wants an answer from its user, to this.
    Asks(String),
    Updates,
    Prepares,
    Runs,
}

impl Step {
    /// The status for the launcher window, and words for the log.
    fn describe(&self) -> (&'static str, String) {
        let (status, words) = match self {
            Step::Starts => ("starting_steam", "Steam starts"),
            Step::Asks(what) if what == "ShowEula" => (
                "steam_asks_licence",
                "Steam asks its user to accept a licence",
            ),
            Step::Asks(what) => {
                let what = crate::mac_wine::plain_name(what);
                return ("steam_asks", format!("Steam waits for its user: {what}"));
            }
            Step::Updates => ("steam_updates", "Steam updates the game"),
            Step::Prepares => ("steam_prepares", "Steam prepares the game"),
            Step::Runs => ("steam_game_runs", "The game runs"),
        };
        (status, words.to_string())
    }
}

/// Reads the step from what Steam logged since its start, and from the state
/// in its file about the game.
fn step(log: &str, app: &str, state: Option<&str>) -> Step {
    let action = format!("GameAction [AppID {app},");
    let added = |line: &str| {
        let after = line.split_once("Game process added")?.1.trim_start();
        let found = after
            .strip_prefix(':')?
            .trim_start()
            .strip_prefix("AppID ")?;
        let digits: String = found.chars().take_while(char::is_ascii_digit).collect();
        Some(digits == app)
    };
    let mut last = None;
    for line in log.lines() {
        if added(line) == Some(true) {
            return Step::Runs;
        }
        if let Some((_, action)) = line.split_once(&action) {
            if action.contains("LaunchApp changed task to Completed") {
                return Step::Runs;
            }
            last = action.split_once("] : ").map(|(_, action)| action);
        }
    }
    let word_after = |text: &str| -> Option<String> {
        let (_, rest) = last?.split_once(text)?;
        rest.split_whitespace().next().map(str::to_string)
    };
    if let Some(question) = word_after("waiting for user response to ") {
        return Step::Asks(question);
    }
    if state.is_some_and(|state| state != COMPLETE) {
        return Step::Updates;
    }
    match word_after("changed task to ").as_deref() {
        Some(
            "UpdatingAppTicket"
            | "CheckShaderDepotManifest"
            | "DownloadingDepots"
            | "ProcessingShaderCache"
            | "RunningInstallScript",
        ) => Step::Prepares,
        Some(task) if task.starts_with("Synchronizing") => Step::Prepares,
        _ => Step::Starts,
    }
}

/// A window of Steam's: its number, and whether it is on the screen.
type Window = (u32, bool);

/// What the log of Steam's own pages says about a game's licences: how often
/// it asked, and how often all were accepted. The file isn't made for others,
/// so it may say nothing one day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Eulas {
    asked: usize,
    accepted: usize,
}

impl Eulas {
    fn of(log: &str, app: &str) -> Eulas {
        let count = |words: &str| {
            let words = format!("{words} {app}_");
            log.lines().filter(|line| line.contains(&words)).count()
        };
        Eulas {
            asked: count("prompt for eula"),
            accepted: count("eulas complete"),
        }
    }
}

/// The question about a licence. After the answer Steam can forget the start,
/// and show its store instead. Steam's log tells an accepted licence. For the
/// rest there are its windows: it runs without the main one, so what it shows
/// while it asks is the licence, and when none of these windows exists any
/// more the user has answered. Hydra never answers.
#[derive(Default)]
struct Licence {
    lines: usize,
    /// Accepted ones that were dealt with.
    accepted: usize,
    /// Seconds since the licence was accepted.
    since: u32,
    /// Seconds since Steam was asked once more after that.
    waits: Option<u32>,
    seen: BTreeSet<u32>,
    gone: u32,
    blind: u32,
    asked_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Wait,
    /// Ask Steam for the game once more.
    AskAgain,
    Stop(SteamProblem),
}

impl Licence {
    fn look(&mut self, lines: usize, eulas: Eulas, windows: &[Window], most_blind: u32) -> Next {
        if lines != self.lines {
            // Steam goes on, so this is a new question
            let first = self.lines == 0;
            *self = Licence {
                lines,
                accepted: if first { 0 } else { eulas.accepted },
                asked_again: self.asked_again,
                ..Licence::default()
            };
        }
        if let Some(waits) = &mut self.waits {
            *waits += 1;
            return match *waits >= ASKED_WAIT {
                true => Next::Stop(SteamProblem::NotStarted),
                false => Next::Wait,
            };
        }
        if eulas.accepted > self.accepted {
            self.since += 1;
            return match (self.since >= GOES_ON, self.asked_again) {
                (false, _) => Next::Wait,
                (true, true) => Next::Stop(SteamProblem::Licence),
                (true, false) => {
                    (self.asked_again, self.waits) = (true, Some(0));
                    Next::AskAgain
                }
            };
        }
        let shown = windows.iter().filter(|(_, shown)| *shown);
        self.seen.extend(shown.map(|(number, _)| *number));
        if self.seen.is_empty() {
            self.blind += 1;
            return match self.blind > most_blind {
                true => Next::Stop(SteamProblem::Licence),
                false => Next::Wait,
            };
        }
        if windows.iter().any(|(number, _)| self.seen.contains(number)) {
            self.gone = 0;
            return Next::Wait;
        }
        self.gone += 1;
        match (self.gone >= FORGOTTEN, self.asked_again) {
            (false, _) => Next::Wait,
            // the log knows the question, and nobody accepted
            (true, _) if eulas.asked > 0 => Next::Stop(SteamProblem::Cancelled),
            (true, true) => Next::Stop(SteamProblem::Licence),
            (true, false) => {
                (self.asked_again, self.gone) = (true, 0);
                Next::AskAgain
            }
        }
    }
}

/// The seconds that the start took, by what they went to.
#[derive(Default)]
struct Patience {
    starting: u32,
    preparing: u32,
    asking: u32,
    licence: Licence,
}

impl Patience {
    /// Another second in this step.
    fn next(
        &mut self,
        step: &Step,
        lines: usize,
        eulas: &mut dyn FnMut() -> Eulas,
        windows: &dyn Fn() -> Vec<Window>,
    ) -> Next {
        let (spent, most, problem) = match step {
            Step::Runs | Step::Updates => return Next::Wait,
            Step::Starts => (&mut self.starting, START_WAIT, SteamProblem::NotStarted),
            Step::Prepares => (&mut self.preparing, PREPARE_WAIT, SteamProblem::NotStarted),
            Step::Asks(_) => (&mut self.asking, LICENCE_WAIT, SteamProblem::Licence),
        };
        *spent += 1;
        if *spent >= most {
            return Next::Stop(problem);
        }
        match step {
            Step::Asks(what) if what == "ShowEula" => {
                let blind = std::env::var(LICENCE_VARIABLE).ok();
                let blind = blind.and_then(|seconds| seconds.parse().ok());
                self.licence
                    .look(lines, eulas(), &windows(), blind.unwrap_or(BLIND_WAIT))
            }
            _ => Next::Wait,
        }
    }
}

/// What one of Steam's logs got since this was made.
struct Log {
    path: PathBuf,
    start: u64,
    /// The file's number, which a new one doesn't have.
    file: Option<u64>,
}

impl Log {
    fn new(client: &Client, name: &str) -> Log {
        use std::os::unix::fs::MetadataExt;
        let path = client.steam_folder().join("logs").join(name);
        let about = std::fs::metadata(&path).ok();
        Log {
            start: about.as_ref().map_or(0, |about| about.len()),
            file: about.map(|about| about.ino()),
            path,
        }
    }

    fn read(&mut self) -> String {
        use std::io::{Seek, SeekFrom};
        use std::os::unix::fs::MetadataExt;
        let Ok(mut file) = File::open(&self.path) else {
            return String::new();
        };
        if let Ok(about) = file.metadata()
            && (about.len() < self.start || self.file != Some(about.ino()))
        {
            // Steam began a new one
            (self.start, self.file) = (0, Some(about.ino()));
        }
        let mut bytes = Vec::new();
        let _ = file
            .seek(SeekFrom::Start(self.start))
            .and_then(|_| file.read_to_end(&mut bytes));
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Steam with the game in its library, ready to be started.
pub(in crate::mac_wine) struct Start {
    client: Client,
    wine: Wine,
    game: Installed,
    library: Library,
    log: Log,
    /// Of Steam's own pages. Only what it says about licences is looked at,
    /// and none of it gets into Hydra's logs.
    pages: Log,
    /// The game's, in Hydra.
    key: String,
}

/// Told about each step: the status for the launcher window, and words for
/// the log.
pub(in crate::mac_wine) type Tell<'a> = &'a dyn Fn(&str, &str);

impl Start {
    /// Links the client into the prefix and puts the game into its library.
    /// The caller holds the prefix, where nothing may run.
    pub(in crate::mac_wine) fn new(
        runtime: &Runtime,
        prefix: &Path,
        game: Installed,
        key: &str,
    ) -> Result<Start, Failure> {
        let client = Client::current().ok_or(SteamProblem::Failed)?;
        let _work = guard(&WORK);
        client.keep_private().map_err(broken("steam-client"))?;
        let wine = wine_for(runtime, prefix);
        if let Holder::Prefix(other) = client.holder() {
            free_from(&client, runtime, &other)?;
        }
        wait_for_the_last_game(key)?;
        save_registry(&client, &wine_for(runtime, &client.home()))?;
        if !client.remembers_a_user() {
            return Err(SteamProblem::SignIn.into());
        }
        link(&client, &wine)?;
        // what runs now has another environment than the game's
        end_session(&wine);
        let about = cloud::Game {
            app: &game.app,
            folder: &game.folder,
        };
        cloud::arrange(&client, prefix, Some(about))?;
        let library = Library::enter(&client, &game, &wine.prefix)?;
        Ok(Start {
            log: Log::new(&client, "console_log.txt"),
            pages: Log::new(&client, "webhelper_js.txt"),
            client,
            wine,
            game,
            library,
            key: key.to_string(),
        })
    }

    /// What Wine has to run: Steam with the game.
    pub(in crate::mac_wine) fn arguments(&self) -> Vec<String> {
        [PROGRAM, "-silent", "-applaunch", &self.game.app]
            .map(str::to_string)
            .to_vec()
    }

    pub(in crate::mac_wine) fn environment(
        &self,
        environment: Vec<(String, String)>,
    ) -> Vec<(String, String)> {
        for_the_game(&self.game.folder, environment)
    }

    /// The command that holds Steam's lock while `program` runs.
    pub(in crate::mac_wine) fn command(&self, program: &str) -> Command {
        let mut command = hydra_core::process::command("/usr/bin/lockf");
        command
            .args(["-k", "-t", "0"])
            .arg(self.client.folder.join("lock"))
            .args(["/bin/sh", "-c", RUN])
            .arg(self.wine.root.join("bin/wineserver"))
            .arg(self.client.folder.join("running"))
            .arg(self.wine.prefix.join(X86).join("Steam"))
            .arg(program);
        command
    }

    /// From here on Hydra knows that Steam works in this prefix.
    pub(in crate::mac_wine) fn began(self, steam: Child) -> Starting {
        *guard(&SESSION) = Some(Session {
            prefix: real(&self.wine.prefix),
            folder: self.game.folder.clone(),
            stage: Stage::Prepares,
        });
        changed();
        Starting { start: self, steam }
    }
}

/// The renderers are for the game, Steam keeps Wine's own.
fn for_the_game(folder: &Path, environment: Vec<(String, String)>) -> Vec<(String, String)> {
    let folder = folder.to_string_lossy();
    // Wine couldn't read such a folder's name, so Steam gets them too
    let readable = !folder.contains([';', '=']);
    let each = environment.into_iter().map(|(name, value)| {
        if name == "WINEDLLPATH_PREPEND" && !value.is_empty() && readable {
            let value = format!("{folder}={value}");
            return ("WINEDLLPATH_PREPEND_APPS".to_string(), value);
        }
        (name, value)
    });
    each.collect()
}

/// An earlier game's Steam quits, and the game leaves the library.
fn wait_for_the_last_game(key: &str) -> Result<(), Failure> {
    let deadline = Instant::now() + QUIT_WAIT + STOP_WAIT;
    while guard(&SESSION).is_some() {
        if is_stopped(key) {
            return Err(SteamProblem::Cancelled.into());
        }
        if Instant::now() > deadline {
            return Err(SteamProblem::Busy.into());
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

/// Steam runs, its game doesn't yet.
pub(in crate::mac_wine) struct Starting {
    start: Start,
    steam: Child,
}

impl Starting {
    /// Waits until the game runs. `arguments` are those that Wine got.
    pub(in crate::mac_wine) fn wait(
        mut self,
        arguments: &[String],
        tell: Tell<'_>,
    ) -> Result<Playing, Failure> {
        match self.wait_for_the_game(arguments, tell) {
            Ok(()) => {
                set_stage(Stage::Plays);
                Ok(Playing {
                    start: self.start,
                    steam: self.steam,
                })
            }
            Err(failure) => {
                tell("steam_stops", "Steam is closed again");
                finish(self.start, true);
                std::thread::spawn(move || self.steam.wait());
                Err(failure)
            }
        }
    }

    fn wait_for_the_game(&mut self, arguments: &[String], tell: Tell<'_>) -> Result<(), Failure> {
        let start = &mut self.start;
        let app = start.game.app.clone();
        let mut patience = Patience::default();
        let mut before = Step::Starts;
        // when Steam itself was last there, once it has been
        let mut seen: Option<Instant> = None;
        loop {
            if is_stopped(&start.key) {
                return Err(SteamProblem::Cancelled.into());
            }
            let log = start.log.read();
            let about = std::fs::read_to_string(start.library.manifest(&app)).ok();
            let state = about.and_then(|text| field(&text, "StateFlags"));
            let now = step(&log, &app, state.as_deref());
            if now != before {
                let (status, words) = now.describe();
                tell(status, &words);
                before = now.clone();
            }
            if now == Step::Runs {
                return Ok(());
            }
            if let Ok(Some(status)) = self.steam.try_wait() {
                return Err(match status.code() {
                    // another client took the lock
                    Some(75) => SteamProblem::Busy.into(),
                    _ => Failure::Broken(format!("Steam ended before the game: {status}")),
                });
            }
            // its service can keep the session after a crash
            let all = processes::in_prefix(&system_processes::list(), &start.wine.prefix);
            if all
                .iter()
                .any(|p| start.client.runs(p) && is_steam_itself(p))
            {
                seen = Some(Instant::now());
            } else if seen.is_some_and(|seen| seen.elapsed() > WINDOW_GONE) {
                return Err(Failure::Broken("Steam ended before the game".into()));
            }
            let action = format!("GameAction [AppID {app},");
            let lines = log.lines().filter(|line| line.contains(&action)).count();
            let (client, prefix) = (&start.client, &start.wine.prefix);
            let pages = &mut start.pages;
            let mut eulas = || Eulas::of(&pages.read(), &app);
            match patience.next(&now, lines, &mut eulas, &|| windows_of(client, prefix)) {
                Next::Wait => {}
                Next::Stop(problem) => {
                    let (_, last) = now.describe();
                    log::warn!("[mac_wine] Steam didn't start {app}. Last: {last}");
                    return Err(problem.into());
                }
                Next::AskAgain => {
                    let words = "Steam forgot the game after the licence, asking once more";
                    tell("steam_prepares", words);
                    ask_again(start, arguments);
                }
            }
            std::thread::sleep(SECOND);
        }
    }
}

/// The windows of the client's own programs.
fn windows_of(client: &Client, prefix: &Path) -> Vec<Window> {
    // the tests' Steam has no windows: a line for each, its number and 1 if shown
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("HYDRA_STEAM_WINDOWS") {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let window = |line: &str| {
            let (number, shown) = line.split_once(' ')?;
            Some((number.parse().ok()?, shown == "1"))
        };
        return text.lines().filter_map(window).collect();
    }
    let programs = processes::in_prefix(&system_processes::list(), prefix);
    let pids: Vec<u32> = programs
        .iter()
        .filter(|process| client.runs(process))
        .map(|process| process.pid)
        .collect();
    desktop::windows()
        .unwrap_or_default()
        .into_iter()
        .filter(|window| pids.contains(&window.pid))
        .map(|window| (window.number, window.on_screen))
        .collect()
}

/// Tells the Steam that runs to start the game.
fn ask_again(start: &Start, arguments: &[String]) {
    let wine = start.wine.clone();
    let all = arguments.to_vec();
    std::thread::spawn(move || {
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        if let Err(error) = run(&wine, &all, COMMAND_TIMEOUT) {
            log::warn!("[mac_wine] asking Steam again: {error}");
        }
    });
}

/// A program of the game's, or an installer that unpacked itself.
fn is_part_of_the_start(program: &Path, folder: &Path) -> bool {
    processes::starts_with_ignoring_case(program, &real(folder))
        || program
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case("Temp"))
}

/// Ends Steam, and takes the game out of its library.
/// When the start `failed`, what Steam ran for the game ends too.
fn finish(start: Start, failed: bool) {
    set_stage(Stage::Ends);
    let (client, wine) = (&start.client, &start.wine);
    quit(&wine.root, &wine.prefix);
    // another game of a shared prefix goes on
    if !processes::in_prefix(&system_processes::list(), &wine.prefix)
        .iter()
        .any(|process| {
            let own = failed && is_part_of_the_start(&process.program, &start.game.folder);
            !process.system && !client.runs(process) && !own
        })
    {
        end_session(wine);
    }
    drop(start);
    *guard(&SESSION) = None;
    changed();
}

/// Steam runs its game.
pub(in crate::mac_wine) struct Playing {
    start: Start,
    steam: Child,
}

impl Playing {
    pub(in crate::mac_wine) fn pid(&self) -> u32 {
        self.steam.id()
    }

    /// Whether the game goes on. A program that another one started may be
    /// one that isn't in the game's folder, so Steam is asked too.
    fn is_alive(&self) -> bool {
        let (client, wine) = (&self.start.client, &self.start.wine);
        if client.holder() != Holder::Prefix(real(&wine.prefix)) {
            return false;
        }
        let all = processes::in_prefix(&system_processes::list(), &wine.prefix);
        let folder = Some(self.start.game.folder.as_path());
        if !processes::of_game(&all, &[], folder, &[]).is_empty() {
            return true;
        }
        // Steam forgets the number when it begins to sync, and one that
        // crashed never does
        if ends_hard() || !all.iter().any(|p| client.runs(p) && is_steam_itself(p)) {
            return false;
        }
        let id = value(wine, STEAM_KEYS[1], "RunningAppID");
        let id = id.and_then(|id| u32::from_str_radix(id.strip_prefix("0x")?, 16).ok());
        id.is_some() && id == self.start.game.app.parse().ok()
    }

    /// Waits until the game has ended, tells, and ends Steam. Returns when
    /// both are gone.
    pub(in crate::mac_wine) fn wait(mut self, ended: impl FnOnce()) {
        for _ in 0..SHOWS_UP {
            if self.is_alive() {
                break;
            }
            std::thread::sleep(SECOND);
        }
        let (looks, pause) = match ends_hard() {
            true => (1, SECOND / 10),
            false => (GONE_LOOKS, SECOND),
        };
        let mut gone = 0;
        while gone < looks {
            gone = if self.is_alive() { 0 } else { gone + 1 };
            if gone < looks {
                std::thread::sleep(pause);
            }
        }
        if ends_hard() {
            kill(&self.start.client, &self.start.wine.prefix);
        }
        log::info!("[mac_wine] Steam's game {} has ended", self.start.game.app);
        ended();
        finish(self.start, false);
        let _ = self.steam.wait();
    }
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;
