//! Hydra's Wine on macOS as the settings of both windows show it: what is
//! installed, how far a download is, and why one failed.

use gpui::SharedString;
use hydra_launch::DownloadProblem;

use crate::app::{tr, tr_with};

/// A text that may name the engine: `{{engine}}`, or `{{engine_full}}` where
/// the user meets it first.
pub fn text(key: &str, more: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    use hydra_core::config;
    let mut args = more.to_vec();
    args.push(("engine", config::MAC_ENGINE_NAME.into()));
    args.push(("engine_full", config::mac_engine_full_name().into()));
    args.push(("engine_version", config::mac_engine_label().into()));
    tr_with(key, &args)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Download,
    Retry,
    Cancel,
}

impl Action {
    pub fn label(self) -> SharedString {
        tr(match self {
            Action::Download => "mac_wine.download",
            Action::Retry => "mac_wine.retry",
            Action::Cancel => "mac_wine.cancel",
        })
    }

    #[cfg(target_os = "macos")]
    pub fn run(self) {
        use hydra_launch::mac_wine::managed;
        match self {
            Action::Download | Action::Retry => managed::download_now(),
            Action::Cancel => managed::cancel(),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn run(self) {}
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub text: SharedString,
    pub action: Option<Action>,
}

/// None for a cancel, which the user asked for.
fn problem_key(problem: DownloadProblem) -> Option<&'static str> {
    Some(match problem {
        DownloadProblem::Network => "mac_wine.error_network",
        DownloadProblem::Damaged => "mac_wine.error_damaged",
        DownloadProblem::NoSpace(_) => "mac_wine.error_no_space",
        DownloadProblem::NeedsMacos(..) => "mac_wine.error_macos",
        DownloadProblem::Failed => "mac_wine.error_failed",
        DownloadProblem::Cancelled => return None,
    })
}

/// Why Wine couldn't be downloaded.
pub fn problem_text(problem: DownloadProblem) -> Option<SharedString> {
    let key = problem_key(problem)?;
    Some(match problem {
        DownloadProblem::NoSpace(bytes) => text(
            key,
            &[("size", format!("{:.1} GB", bytes as f64 / 1e9).into())],
        ),
        DownloadProblem::NeedsMacos(major, minor) => {
            text(key, &[("version", format!("{major}.{minor}").into())])
        }
        _ => text(key, &[]),
    })
}

/// A step's text with its percentage, for the settings and the launcher
/// window.
pub fn progress_text(key: &str, percent: &str) -> SharedString {
    text(key, &[("percent", percent.to_string().into())])
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::Mutex;

    use hydra_launch::mac_wine::{
        managed::{self, State, Step},
        runtime::Runtime,
    };

    use super::*;

    /// Read off the UI thread: the state looks at files.
    static STATUS: Mutex<Option<(State, bool)>> = Mutex::new(None);

    fn read() -> (State, bool) {
        (managed::state(), Runtime::current().is_some())
    }

    pub fn refresh() {
        crate::ui_thread::spawn("mac-wine-status", read, |read, cx| {
            *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(read);
            cx.refresh_windows();
        });
    }

    pub fn start() {
        managed::on_change(|| {
            refresh();
            // it needs this Wine
            crate::services::mac_steam::refresh();
        });
        crate::services::mac_steam::start();
        crate::services::mac_runs::start();
        crate::services::mac_front::start();
        // known before a page shows it, and where its focus starts
        refresh();
        std::thread::spawn(managed::maintain);
    }

    pub fn status() -> Status {
        let current = STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        current.map_or_else(Status::default, |(state, runs)| describe(state, runs))
    }

    pub(super) fn action(state: &State) -> Option<Action> {
        match state {
            State::Installed { .. } | State::Unavailable => None,
            State::Missing => Some(Action::Download),
            State::Working { .. } => Some(Action::Cancel),
            State::Failed(_) => Some(Action::Retry),
        }
    }

    /// `runs`: some runtime is there, downloaded or not.
    fn describe(state: State, runs: bool) -> Status {
        let action = action(&state);
        let text = match state {
            State::Installed { version } => {
                tr_with("mac_wine.installed", &[("version", version.into())])
            }
            State::Unavailable if runs => super::text("mac_wine.ready", &[]),
            State::Unavailable => super::text("game_details.wine_not_installed_description", &[]),
            State::Missing => tr("mac_wine.missing"),
            State::Working { step, percent } => progress_text(
                match step {
                    Step::Download => "mac_wine.downloading",
                    Step::Unpack => "mac_wine.installing",
                },
                &percent.to_string(),
            ),
            State::Failed(failure) => {
                problem_text(hydra_launch::download_problem(&failure)).unwrap_or_default()
            }
        };
        Status { text, action }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{refresh, start, status};

#[cfg(not(target_os = "macos"))]
pub fn refresh() {}
#[cfg(not(target_os = "macos"))]
pub fn start() {}
#[cfg(not(target_os = "macos"))]
pub fn status() -> Status {
    Status::default()
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use hydra_launch::mac_wine::managed::{Failure, State, Step};

    use super::imp::action;
    use super::*;

    #[test]
    fn every_state_offers_what_can_be_done() {
        assert_eq!(action(&State::Unavailable), None);
        assert_eq!(action(&State::Missing), Some(Action::Download));
        let working = State::Working {
            step: Step::Download,
            percent: 40,
        };
        assert_eq!(action(&working), Some(Action::Cancel));
    }

    #[test]
    fn every_failure_says_why() {
        let texts: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/locales/en/translation.json"
        )))
        .unwrap();
        for failure in [
            Failure::Network(String::new()),
            Failure::Damaged(String::new()),
            Failure::NoSpace(2_000_000_000),
            Failure::NeedsMacos("26.4".into()),
            Failure::DoesNotStart(String::new()),
            Failure::Disk(String::new()),
        ] {
            let key = problem_key(hydra_launch::download_problem(&failure)).unwrap();
            assert!(texts["mac_wine"][key.split_once('.').unwrap().1].is_string());
            assert_eq!(action(&State::Failed(failure)), Some(Action::Retry));
        }
        assert_eq!(problem_key(DownloadProblem::Cancelled), None);
    }
}
