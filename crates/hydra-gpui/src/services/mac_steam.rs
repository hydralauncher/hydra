//! The Windows Steam client on macOS as both windows show it: its state in the
//! settings, and why a game can't start with it. Signing in happens in Steam's
//! own window: Hydra asks for no password.

use gpui::{App, SharedString};
use hydra_launch::SteamProblem;

use crate::app::{tr, tr_with};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Retry,
    Cancel,
    SignIn,
    Open,
    Remove,
}

impl Action {
    pub fn label(self) -> SharedString {
        tr(match self {
            Action::Install => "mac_steam.install",
            Action::Retry => "mac_wine.retry",
            Action::Cancel => "mac_wine.cancel",
            Action::SignIn => "mac_steam.sign_in",
            Action::Open => "mac_steam.open",
            Action::Remove => "mac_steam.remove",
        })
    }

    /// Names the button in both windows.
    pub fn id(self) -> &'static str {
        match self {
            Action::Install => "mac-steam-install",
            Action::Retry => "mac-steam-retry",
            Action::Cancel => "mac-steam-cancel",
            Action::SignIn => "mac-steam-sign-in",
            Action::Open => "mac-steam-open",
            Action::Remove => "mac-steam-remove",
        }
    }

    #[cfg(target_os = "macos")]
    pub fn run(self, cx: &mut App) {
        use hydra_launch::mac_wine::steam;
        match self {
            Action::Install | Action::Retry => steam::install_now(),
            Action::Cancel => steam::cancel(),
            Action::SignIn | Action::Open => steam::open(),
            Action::Remove => ask(
                Question {
                    title: tr("mac_steam.remove_title"),
                    description: tr("mac_steam.remove_description"),
                    confirm: tr("mac_steam.remove"),
                    danger: true,
                    ..Question::default()
                },
                |_| steam::remove_now(),
                cx,
            ),
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn run(self, _cx: &mut App) {}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub text: SharedString,
    pub actions: Vec<Action>,
}

/// What a button does.
pub type OtherAction = Box<dyn FnOnce(&mut App)>;

/// A yes or no, in the window that the user looks at.
#[derive(Default)]
pub struct Question {
    pub title: SharedString,
    pub description: SharedString,
    pub confirm: SharedString,
    pub danger: bool,
    /// Something else to do instead.
    pub other: Option<(SharedString, OtherAction)>,
}

pub fn ask(question: Question, confirmed: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    use crate::components::modal::{Confirm, confirm};
    if crate::big_picture::is_open() {
        crate::big_picture::question::ask(question, confirmed, cx);
        return;
    }
    let mut dialog = Confirm::new(
        question.title,
        question.description,
        question.confirm,
        tr("mac_wine.cancel"),
        question.danger,
        move |_, cx| confirmed(cx),
    );
    dialog.other = question.other;
    confirm(dialog, cx);
}

/// None for a cancel, which the user asked for.
fn problem_key(problem: SteamProblem) -> Option<&'static str> {
    Some(match problem {
        SteamProblem::NotInstalled => "mac_steam.error_not_installed",
        SteamProblem::SignIn => "mac_steam.error_sign_in",
        SteamProblem::Busy => "mac_steam.error_busy",
        SteamProblem::TooSlow => "mac_steam.error_too_slow",
        SteamProblem::OwnCopy => "mac_steam.error_own_copy",
        SteamProblem::Network => "mac_steam.error_network",
        SteamProblem::Changed => "mac_steam.error_changed",
        SteamProblem::NoSpace(_) => "mac_steam.error_no_space",
        SteamProblem::Needs32Bit => "mac_steam.error_32_bit",
        SteamProblem::Failed => "mac_steam.error_failed",
        SteamProblem::NotStarted => "mac_steam.error_not_started",
        SteamProblem::Licence => "mac_steam.error_licence",
        SteamProblem::NotRemoved => "mac_steam.error_not_removed",
        SteamProblem::Cancelled => return None,
    })
}

/// What is wrong, and what to do about it. `game` is the one that uses Steam.
pub fn problem_text(problem: SteamProblem, game: Option<&str>) -> Option<SharedString> {
    let key = problem_key(problem)?;
    Some(match (problem, game) {
        (SteamProblem::NoSpace(bytes), _) => tr_with(
            key,
            &[("size", format!("{:.1} GB", bytes as f64 / 1e9).into())],
        ),
        (SteamProblem::Busy, Some(game)) => tr_with(
            "mac_steam.error_busy_with",
            &[("game", game.to_string().into())],
        ),
        _ => super::mac_wine::text(key, &[]),
    })
}

/// A game can't start with Steam: says why, and offers to play without it.
pub fn offer_to_play_without(
    problem: SteamProblem,
    game: Option<&str>,
    play: impl FnOnce(&mut App) + 'static,
    cx: &mut App,
) {
    let Some(description) = problem_text(problem, game) else {
        return;
    };
    // the launch may have come from the tray or a link
    super::deeplink::show_main_window(cx);
    let question = Question {
        title: tr("mac_steam.error_title"),
        description: format!("{description}\n\n{}", tr("mac_steam.play_without_hint")).into(),
        confirm: tr("mac_steam.play_without"),
        ..Question::default()
    };
    ask(question, play, cx);
}

#[cfg(target_os = "macos")]
mod imp {
    use std::sync::Mutex;

    use hydra_launch::mac_wine::steam::{self, State};

    use super::*;

    #[derive(Clone)]
    struct Known {
        state: State,
        /// The game that uses Steam.
        game: Option<String>,
        removable: bool,
    }

    /// Read off the UI thread: the state looks at files.
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

    pub fn refresh() {
        let look = || {
            let state = steam::state();
            let game = (state == State::InUse)
                .then(|| hydra_launch::game_with_steam(&crate::app::db()))
                .flatten();
            let removable = steam::is_removable();
            Known {
                state,
                game,
                removable,
            }
        };
        crate::ui_thread::spawn("mac-steam-status", look, |known, cx| {
            *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(known);
            cx.refresh_windows();
        });
    }

    pub fn start() {
        steam::on_change(refresh);
        refresh();
    }

    pub fn status() -> Option<Status> {
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
        let (key, actions) = describe(&known.state, known.removable)?;
        let text = match (known.state, known.game) {
            (State::Failed(problem), _) => problem_text(problem, None).unwrap_or_default(),
            (State::InUse, Some(game)) => tr_with("mac_steam.in_use_by", &[("game", game.into())]),
            _ => tr(key),
        };
        Some(Status { text, actions })
    }

    pub(super) fn describe(state: &State, removable: bool) -> Option<(&'static str, Vec<Action>)> {
        let (key, mut actions) = match state {
            State::Unavailable => return None,
            State::Missing => ("mac_steam.missing", vec![Action::Install]),
            State::Installing => ("mac_steam.installing", vec![Action::Cancel]),
            State::Removing => ("mac_steam.removing", vec![]),
            State::SignedOut => ("mac_steam.signed_out", vec![Action::SignIn, Action::Remove]),
            State::Open => ("mac_steam.opened", vec![]),
            State::InUse => ("mac_steam.in_use", vec![]),
            State::Ready => ("mac_steam.ready", vec![Action::Open, Action::Remove]),
            State::Failed(SteamProblem::NotRemoved) => {
                ("mac_steam.error_not_removed", vec![Action::Remove])
            }
            State::Failed(_) => ("mac_steam.error_failed", vec![Action::Retry]),
        };
        actions.retain(|action| *action != Action::Remove || removable);
        Some((key, actions))
    }
}

#[cfg(target_os = "macos")]
pub use imp::{refresh, start, status};

/// None where no game can run with it.
#[cfg(not(target_os = "macos"))]
pub fn status() -> Option<Status> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use hydra_launch::mac_wine::steam::State;

    use super::*;

    const PROBLEMS: [SteamProblem; 13] = [
        SteamProblem::NotInstalled,
        SteamProblem::SignIn,
        SteamProblem::Busy,
        SteamProblem::TooSlow,
        SteamProblem::OwnCopy,
        SteamProblem::Network,
        SteamProblem::Changed,
        SteamProblem::NoSpace(1),
        SteamProblem::Needs32Bit,
        SteamProblem::Failed,
        SteamProblem::NotStarted,
        SteamProblem::Licence,
        SteamProblem::NotRemoved,
    ];

    fn texts() -> Vec<serde_json::Value> {
        [
            include_str!("../../../../assets/locales/en/translation.json"),
            include_str!("../../../../assets/locales/es/translation.json"),
            include_str!("../../../../assets/locales/pt-BR/translation.json"),
            include_str!("../../../../assets/locales/ru/translation.json"),
        ]
        .map(|text| serde_json::from_str(text).unwrap())
        .into()
    }

    #[test]
    fn offers_what_the_state_needs() {
        let actions = |state| imp::describe(&state, true).unwrap().1;
        assert_eq!(imp::describe(&State::Unavailable, true), None);
        assert_eq!(actions(State::Missing), [Action::Install]);
        assert_eq!(actions(State::Installing), [Action::Cancel]);
        assert_eq!(actions(State::SignedOut), [Action::SignIn, Action::Remove]);
        assert_eq!(actions(State::Ready), [Action::Open, Action::Remove]);
        let failed = State::Failed(SteamProblem::Network);
        assert_eq!(actions(failed), [Action::Retry]);
        let left = State::Failed(SteamProblem::NotRemoved);
        assert_eq!(actions(left), [Action::Remove]);
    }

    #[test]
    fn removes_no_steam_that_runs_or_that_is_not_hydras() {
        for state in [State::Removing, State::Open, State::InUse] {
            assert_eq!(imp::describe(&state, true).unwrap().1, [], "{state:?}");
        }
        let chosen = imp::describe(&State::Ready, false).unwrap().1;
        assert_eq!(chosen, [Action::Open]);
    }

    #[test]
    fn says_what_went_wrong_unless_the_user_cancelled() {
        assert_eq!(problem_key(SteamProblem::Cancelled), None);
        for texts in texts() {
            for problem in PROBLEMS {
                let key = problem_key(problem).unwrap().replace('.', "/");
                assert!(texts.pointer(&format!("/{key}")).is_some(), "{key}");
            }
            for key in ["stop", "stop_hint", "stops"] {
                assert!(texts["mac_steam"][key].is_string(), "{key}");
            }
            for key in ["error_busy_with", "in_use_by"] {
                let text = texts["mac_steam"][key].as_str().unwrap();
                assert!(text.contains("{{game}}"), "{text}");
            }
        }
    }
}
