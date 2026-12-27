use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::OnceLock;

use gpui::App;
use hydra_update::pr_builds::Source;

const RUNNING: &str = "HYDRA_PR_BUILD";
const INSTALLED_PROGRAM: &str = "HYDRA_INSTALLED_PROGRAM";
const UPDATE_FEEDS: [(&str, &str); 2] = [
    ("HYDRA_UPDATE_RELEASES_FEED", "off"),
    ("HYDRA_UPDATE_FEED_URL", ""),
];

struct Launch {
    program: PathBuf,
    variables: Vec<(&'static str, Option<OsString>)>,
}

static LAUNCH: Mutex<Option<Launch>> = Mutex::new(None);

pub fn running() -> Option<Source> {
    static SOURCE: OnceLock<Option<Source>> = OnceLock::new();
    *SOURCE.get_or_init(|| Source::from_id(&std::env::var(RUNNING).ok()?))
}

pub fn dir() -> PathBuf {
    crate::app::core().native_dir.join("pr-builds")
}

fn installed_program() -> Option<PathBuf> {
    match running() {
        Some(_) => std::env::var_os(INSTALLED_PROGRAM)
            .map(PathBuf::from)
            .filter(|program| program.is_file()),
        None => hydra_update::running_program(),
    }
}

pub fn can_return() -> bool {
    running().is_some() && installed_program().is_some()
}

fn restart_with(launch: Launch, cx: &mut App) {
    let started = super::main_window::quit_or(
        cx,
        Box::new(|_| {
            LAUNCH.lock().unwrap_or_else(|e| e.into_inner()).take();
        }),
    );
    if started {
        *LAUNCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(launch);
    }
}

pub fn open(source: Source, program: PathBuf, cx: &mut App) {
    if hydra_core::config::mac_test_version().is_some() {
        log::warn!("PR builds: this build tests the Mac engine and stays what it is");
        return;
    }
    let mut variables = vec![
        (RUNNING, Some(OsString::from(source.id()))),
        (
            INSTALLED_PROGRAM,
            installed_program().map(PathBuf::into_os_string),
        ),
    ];
    variables.extend(UPDATE_FEEDS.map(|(name, value)| (name, Some(OsString::from(value)))));
    restart_with(Launch { program, variables }, cx);
}

pub fn return_to_installed(cx: &mut App) {
    let Some(program) = installed_program() else {
        return;
    };
    let mut variables = vec![(RUNNING, None), (INSTALLED_PROGRAM, None)];
    variables.extend(UPDATE_FEEDS.map(|(name, _)| (name, None)));
    restart_with(Launch { program, variables }, cx);
}

pub fn launch_on_exit() -> bool {
    let Some(launch) = LAUNCH.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return false;
    };
    if hydra_core::test_mode::block("PR build launch") {
        return true;
    }
    if let Err(error) = hydra_update::apply::relaunch_in(
        &launch.program,
        std::process::id(),
        &[],
        &launch.variables,
    ) {
        log::error!("PR builds: {}: {error}", launch.program.display());
        super::app_update::relaunch_current();
    }
    true
}
