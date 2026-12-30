//! Following a game past its launcher. Many games start through a program
//! that opens the real one and quits (The Last of Us Part I: `launcher.exe`,
//! then `tlou-i.exe`), sometimes before the watcher ever sees it. When none of
//! the game's own executables run, the session goes on with, in this order:
//!
//! 1. a program in the game's folder with a name the API knows for the game;
//! 2. the program it already moved to;
//! 3. a program in the game's folder that started after the launcher did.
//!
//! The last one is a guess, so it only counts right after a launch, never once
//! the game's known executable ran or its session closed, and never for a
//! crash handler, an installer or another library game: a program left open
//! must not count as playtime.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hydra_core::executables;

use crate::overlay::model::Anchor;
use crate::processes::ProcessInfo;
use crate::same_path;

/// How long after Hydra launched a game its first program may show up.
const LAUNCH_WINDOW: Duration = Duration::from_secs(2 * 60);
/// How long after the session opened a launcher may still hand over.
const HANDOFF_WINDOW: Duration = Duration::from_secs(10 * 60);
/// How the names of crash reporters and uninstallers end.
const HELPER_ENDINGS: [&str; 7] = [
    "handler",
    "reporter",
    "crashreport",
    "crashsender",
    "unins",
    "uninstall",
    "uninstaller",
];

#[derive(Clone, Copy)]
struct Launch {
    at: Instant,
    started_at: u64,
}

static LAUNCHES: Mutex<Option<HashMap<String, Launch>>> = Mutex::new(None);

pub(crate) fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Hydra is about to start this game.
pub(crate) fn remember_launch(key: &str) {
    let launch = Launch {
        at: Instant::now(),
        started_at: now_seconds(),
    };
    LAUNCHES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(key.to_string(), launch);
}

/// The game's session closed: what is left in its folder isn't the game.
pub(crate) fn forget_launch(key: &str) {
    if let Some(launches) = LAUNCHES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        launches.remove(key);
    }
}

/// When Hydra launched the game, if it just did.
pub(crate) fn recent_launch(key: &str) -> Option<u64> {
    LAUNCHES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(key)
        .filter(|launch| launch.at.elapsed() < LAUNCH_WINDOW)
        .map(|launch| launch.started_at)
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// A crash reporter or an uninstaller, by its lowercase file name:
/// `crs-handler.exe`, `crashsender1403.exe`, `unins000.exe`. "crash" alone
/// doesn't tell, a game may have it in its name.
fn is_helper(name: &str) -> bool {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    // the version or the architecture: 1403, 64, _x64
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, 'x' | '_' | '-'));
    HELPER_ENDINGS.iter().any(|ending| name.ends_with(ending))
}

/// The running programs by their lowercase file name.
pub(crate) struct Programs<'a>(HashMap<String, Vec<(&'a str, &'a ProcessInfo)>>);

impl<'a> Programs<'a> {
    pub(crate) fn new(list: &'a [ProcessInfo]) -> Self {
        let mut programs: HashMap<String, Vec<_>> = HashMap::new();
        for process in list {
            if let Some(path) = process.program() {
                programs
                    .entry(file_name(path))
                    .or_default()
                    .push((path, process));
            }
        }
        Programs(programs)
    }

    fn at<'b>(&'b self, path: &'b str) -> impl Iterator<Item = &'a ProcessInfo> + 'b {
        self.0
            .get(&file_name(path))
            .into_iter()
            .flatten()
            .filter(move |(running, _)| same_path(running, path))
            .map(|(_, process)| *process)
    }

    /// When the program at `path` started.
    pub(crate) fn started_at(&self, path: &str) -> Option<u64> {
        self.at(path).map(|process| process.started_at).min()
    }
}

/// The game's session so far.
pub(crate) struct Session {
    pub(crate) opened: Instant,
    /// When its first program started.
    pub(crate) started_at: u64,
    /// The program it runs as.
    pub(crate) program: String,
}

pub(crate) struct Game<'a> {
    pub(crate) executable: &'a str,
    /// The lowercase file names the API knows for it.
    pub(crate) known: &'a [String],
    pub(crate) session: Option<Session>,
    /// When Hydra launched it, if it just did.
    pub(crate) launched_at: Option<u64>,
}

/// The program the game runs as now, when its own executables don't run.
/// `folder` is its install folder; `is_other_game` tells the executables of the
/// other library games.
pub(crate) fn follow(
    game: &Game<'_>,
    programs: &Programs<'_>,
    folder: impl FnOnce() -> Anchor,
    is_other_game: impl Fn(&str) -> bool,
) -> Option<String> {
    // a launcher the API lists is still only the launcher
    let names = || game.known.iter().filter(|name| !name.contains("launch"));
    let is_known = |path: &str| {
        let running = file_name(path);
        names().any(|name| *name == running)
    };
    let known: Vec<&str> = names()
        .filter_map(|name| programs.0.get(name))
        .flatten()
        .map(|(path, _)| *path)
        .collect();
    let current = game
        .session
        .as_ref()
        .map(|session| &session.program)
        .filter(|program| {
            !same_path(program, game.executable) && programs.at(program).next().is_some()
        });
    if let Some(program) = current
        && (known.is_empty() || is_known(program))
    {
        return Some(program.clone());
    }
    let last = game
        .session
        .as_ref()
        .map_or(game.executable, |session| &session.program);
    let since = match &game.session {
        Some(session) => (session.opened.elapsed() < HANDOFF_WINDOW).then_some(session.started_at),
        None => game.launched_at,
    }
    .filter(|_| !is_known(last));
    if known.is_empty() && since.is_none() {
        return None;
    }
    let folder = folder();
    let is_candidate = |path: &str| {
        folder.contains(path.as_ref())
            && !same_path(path, game.executable)
            && !executables::is_redistributable_path(path)
            && !is_other_game(path)
    };
    if let Some(path) = known.into_iter().find(|path| is_candidate(path)) {
        return Some(path.to_string());
    }
    if let Some(program) = current {
        return Some(program.clone());
    }
    let since = since?;
    let started: Vec<(&str, &ProcessInfo)> = programs
        .0
        .values()
        .flatten()
        .filter(|(path, process)| {
            process.started_at >= since && !is_helper(&file_name(path)) && is_candidate(path)
        })
        .copied()
        .collect();
    // what the game itself starts isn't the game
    started
        .iter()
        .filter(|(_, process)| {
            !started
                .iter()
                .any(|(_, parent)| process.parent_pid == Some(parent.pid))
        })
        .min_by_key(|(path, process)| (process.started_at, *path))
        .map(|(path, _)| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = if cfg!(windows) {
        r"C:\Games\The Last of Us Part I\"
    } else {
        "/games/The Last of Us Part I/"
    };

    fn path(name: &str) -> String {
        format!("{FOLDER}{name}")
    }

    fn process(pid: u32, parent: u32, name: &str, started_at: u64) -> ProcessInfo {
        ProcessInfo {
            pid,
            parent_pid: Some(parent),
            name: name.to_string(),
            exe: Some(path(name)),
            started_at,
            ..ProcessInfo::default()
        }
    }

    struct Case {
        known: Vec<String>,
        program: Option<&'static str>,
        launched_at: Option<u64>,
        other_game: Option<&'static str>,
    }

    impl Case {
        /// Hydra watched `launcher.exe` start at 100.
        fn after_launcher(known: &[&str]) -> Self {
            Case {
                known: known.iter().map(|name| name.to_string()).collect(),
                program: Some("launcher.exe"),
                launched_at: None,
                other_game: None,
            }
        }

        fn follow(&self, list: &[ProcessInfo]) -> Option<String> {
            let executable = path("launcher.exe");
            let game = Game {
                executable: &executable,
                known: &self.known,
                session: self.program.map(|program| Session {
                    opened: Instant::now(),
                    started_at: 100,
                    program: path(program),
                }),
                launched_at: self.launched_at,
            };
            follow(
                &game,
                &Programs::new(list),
                || Anchor::from_game(&executable, None, None, None, None, None),
                |running| {
                    self.other_game
                        .is_some_and(|other| same_path(running, &path(other)))
                },
            )
        }
    }

    #[test]
    fn a_known_executable_is_followed_without_a_launch() {
        let mut case = Case::after_launcher(&["launcher.exe", "tlou-i.exe"]);
        case.program = None;
        let game = process(2, 1, "tlou-i.exe", 50);
        assert_eq!(
            case.follow(std::slice::from_ref(&game)),
            Some(path("tlou-i.exe"))
        );
        let elsewhere = ProcessInfo {
            exe: Some(if cfg!(windows) {
                r"C:\Other\tlou-i.exe".into()
            } else {
                "/other/tlou-i.exe".into()
            }),
            ..game
        };
        assert_eq!(case.follow(&[elsewhere]), None);
    }

    #[test]
    fn a_launcher_hands_over_to_what_it_started() {
        let case = Case::after_launcher(&[]);
        let list = [
            process(2, 1, "game.exe", 101),
            process(3, 2, "helper.exe", 102),
            process(4, 1, "CrashHandler.exe", 100),
            process(5, 1, "ModManager.exe", 99),
        ];
        assert_eq!(case.follow(&list), Some(path("game.exe")));
        assert_eq!(case.follow(&list[2..]), None);
    }

    #[test]
    fn the_program_it_moved_to_keeps_the_session() {
        let mut case = Case::after_launcher(&[]);
        case.program = Some("game.exe");
        let list = [
            process(3, 1, "another.exe", 101),
            process(2, 1, "game.exe", 102),
        ];
        assert_eq!(case.follow(&list), Some(path("game.exe")));
    }

    #[test]
    fn the_known_executable_replaces_a_guess() {
        let mut case = Case::after_launcher(&["tlou-i.exe"]);
        case.program = Some("splash.exe");
        let list = [
            process(2, 1, "splash.exe", 101),
            process(3, 1, "tlou-i.exe", 104),
        ];
        assert_eq!(case.follow(&list[..1]), Some(path("splash.exe")));
        assert_eq!(case.follow(&list), Some(path("tlou-i.exe")));
    }

    #[test]
    fn helpers_are_never_guessed() {
        let case = Case::after_launcher(&[]);
        for name in [
            "crs-handler.exe",
            "CrashSender1403.exe",
            "GameCrashHandler_x64.exe",
            "setup.exe",
            "unins000.exe",
            "UnrealCEFSubProcess.exe",
        ] {
            assert_eq!(case.follow(&[process(2, 1, name, 101)]), None, "{name}");
        }
    }

    #[test]
    fn a_game_may_have_crash_in_its_name() {
        let list = [process(2, 1, "CrashDay.exe", 101)];
        for known in [&[][..], &["crashday.exe"]] {
            let case = Case::after_launcher(known);
            assert_eq!(case.follow(&list), Some(path("CrashDay.exe")));
        }
    }

    #[test]
    fn nothing_follows_the_known_executable() {
        let mut case = Case::after_launcher(&["tlou-i.exe"]);
        case.program = Some("tlou-i.exe");
        assert_eq!(case.follow(&[process(3, 2, "reporter.exe", 200)]), None);
    }

    #[test]
    fn a_launcher_nobody_saw_needs_a_launch_from_hydra() {
        let mut case = Case::after_launcher(&[]);
        case.program = None;
        let list = [process(2, 1, "game.exe", 101)];
        assert_eq!(case.follow(&list), None);
        case.launched_at = Some(100);
        assert_eq!(case.follow(&list), Some(path("game.exe")));
    }

    #[test]
    fn another_library_game_is_not_followed() {
        let mut case = Case::after_launcher(&[]);
        case.other_game = Some("sequel.exe");
        assert_eq!(case.follow(&[process(2, 1, "sequel.exe", 101)]), None);
    }
}
