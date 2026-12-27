//! The logs of Windows games on macOS as both windows show them: what is said
//! about a game that failed, the warning before one with an anti-cheat, and
//! the file with every log that a tester can send. Hydra sends nothing itself.

use std::sync::Mutex;

use gpui::{App, SharedString};
use hydra_db::keys;
use serde_json::{Map, Value};

use super::mac_steam::{Question, ask};
use crate::app::{self, tr, tr_with};

/// In a game's record: the user read the warning and plays anyway.
const ANTI_CHEAT_FIELD: &str = "macAntiCheatAccepted";

/// The setting's switch, on or off as it is by default.
pub fn is_on(prefs: &Map<String, Value>) -> bool {
    hydra_launch::run_logs_enabled(Some(prefs))
}

/// Starts the game, after the user's yes when it has an anti-cheat.
pub fn check_anti_cheat(
    key: String,
    game: Option<&Value>,
    executable: &str,
    start: impl FnOnce(&mut App) + Send + 'static,
    cx: &mut App,
) {
    let accepted = game.is_some_and(|game| game[ANTI_CHEAT_FIELD] == true);
    if !cfg!(target_os = "macos") || accepted || !hydra_launch::is_windows_executable(executable) {
        start(cx);
        return;
    }
    let title = game
        .and_then(|game| game["title"].as_str())
        .unwrap_or_default()
        .to_string();
    let executable = std::path::PathBuf::from(executable);
    crate::ui_thread::spawn(
        "anti-cheat",
        move || hydra_launch::anticheat::detect(&executable, &[]),
        move |found, cx| {
            let Some(name) = found else {
                start(cx);
                return;
            };
            log::warn!("{key} has an anti-cheat: {name}");
            super::deeplink::show_main_window(cx);
            let question = Question {
                title: tr("mac_runs.anti_cheat_title"),
                description: super::mac_wine::text(
                    "mac_runs.anti_cheat_description",
                    &[("game", title.into()), ("name", name.into())],
                ),
                confirm: tr("mac_runs.play_anyway"),
                danger: true,
                ..Question::default()
            };
            let play = move |cx: &mut App| {
                update_game(&key, ANTI_CHEAT_FIELD, true.into(), cx);
                start(cx);
            };
            ask(question, play, cx);
        },
    );
}

/// On the first start of a test version: what it is, how to add a game, and
/// where the logs are.
pub fn welcome(cx: &mut App) {
    const SEEN_KEY: &str = "macTestWelcomeSeen";
    let version = hydra_core::config::mac_test_version();
    if version.is_none() || app::storage_get(SEEN_KEY).as_deref() == version {
        return;
    }
    app::storage_set(SEEN_KEY, version.unwrap_or_default());
    let add = tr("header.add_game");
    let question = Question {
        title: hydra_core::config::mac_engine_label().into(),
        description: super::mac_wine::text(
            "mac_runs.welcome",
            &[
                ("add", add.to_string().into()),
                ("export", tr("mac_runs.export").to_string().into()),
            ],
        ),
        confirm: add,
        ..Question::default()
    };
    ask(question, crate::library_modals::open_custom_game, cx);
}

fn update_game(key: &str, field: &str, value: Value, cx: &mut App) {
    let set = |game: &mut Map<String, Value>| {
        game.insert(field.into(), value);
    };
    if hydra_core::library_actions::update_game_record(&app::db(), key, set).is_err() {
        log::error!("{key}: {field} wasn't saved");
    }
    crate::shell::reload_library(cx);
}

/// The preset after the one that failed; none when there is no other.
fn other_renderer(presets: &[(String, String)], failed: &str) -> Option<(String, String)> {
    let index = presets.iter().position(|(id, _)| id == failed);
    let next = index.map_or(0, |index| (index + 1) % presets.len());
    presets.get(next).filter(|(id, _)| id != failed).cloned()
}

fn file_name(time: &str) -> String {
    let digits: String = time.chars().filter(char::is_ascii_digit).take(12).collect();
    format!("hydra-mac-logs-{digits}.zip")
}

/// The file of the last export since Hydra started.
static SAVED: Mutex<Option<String>> = Mutex::new(None);

/// That the logs were saved, for the pages with the button: a toast is gone
/// when the user comes back from the Finder.
pub fn saved() -> SharedString {
    let saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    saved.as_ref().map_or_else(SharedString::default, |file| {
        tr_with("mac_runs.saved", &[("file", file.clone().into())])
    })
}

/// Asks how the last run went, then exports. Both answers are optional.
pub fn export(cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        use hydra_launch::mac_wine::run_log;

        // a gamepad has no keys to write with
        if crate::big_picture::is_open() {
            write_logs(None, String::new(), cx);
            return;
        }
        let last = || {
            let key = run_log::last_game()?;
            let game: Option<Value> = app::db().get_in(keys::GAMES, &key);
            Some(game?["title"].as_str()?.to_string())
        };
        crate::ui_thread::spawn("mac-run-last", last, |title, cx| match title {
            Some(title) => ask_how_it_went(title, cx),
            None => write_logs(None, String::new(), cx),
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = cx;
}

#[cfg(target_os = "macos")]
fn ask_how_it_went(title: String, cx: &mut App) {
    use crate::components::prompt;
    use hydra_launch::mac_wine::run_log::Rating;

    const NOTE_MAX: usize = 500;
    let prompt = prompt::Prompt {
        title: tr("mac_runs.export"),
        description: None,
        body: Some(tr_with("mac_runs.how_did_it_go", &[("game", title.into())])),
        label: tr("mac_runs.note"),
        placeholder: tr("mac_runs.note_placeholder"),
        text: String::new(),
        confirm_label: tr("mac_runs.export"),
        confirm_icon: None,
        cancel_label: tr("mac_wine.cancel"),
        max_len: Some(NOTE_MAX),
        needs_text: false,
        submit_on_enter: true,
        on_submit: std::rc::Rc::new(|note, _, cx| {
            let rating = prompt::chosen(cx).and_then(|index| Rating::ALL.get(index).copied());
            prompt::close(cx);
            write_logs(rating, note, cx);
        }),
    };
    prompt::show(prompt, cx);
    let choices = Rating::ALL.map(|rating| {
        tr(match rating {
            Rating::RanWell => "mac_runs.ran_well",
            Rating::Problems => "mac_runs.had_problems",
            Rating::DidNotStart => "mac_runs.did_not_start",
        })
    });
    prompt::offer(choices.to_vec(), cx);
}

/// Asks where to, writes one file with all logs there, and shows it.
#[cfg(target_os = "macos")]
fn write_logs(rating: Option<hydra_launch::mac_wine::run_log::Rating>, note: String, cx: &mut App) {
    use hydra_launch::mac_wine::run_log;

    let db = app::db();
    let title = tr("mac_runs.export").to_string();
    let write = move || {
        if !run_log::has_runs() {
            return Some(Err(None));
        }
        let time = hydra_core::library_actions::now_iso();
        let mut target = super::file_dialog::FileDialog::new()
            .set_title(title)
            .set_file_name(file_name(&time))
            .add_filter("ZIP", &["zip"])
            .save_file()?;
        if target
            .extension()
            .is_none_or(|extension| extension != "zip")
        {
            target.set_extension("zip");
        }
        let names = hydra_launch::account_names(&db);
        if let Err(error) = run_log::rate(rating, &note, &names) {
            log::warn!("The tester's note isn't in the log: {error}");
        }
        Some(match run_log::export(&target, &names) {
            Ok(()) => Ok(target),
            Err(error) => Err(Some(error)),
        })
    };
    crate::ui_thread::spawn("mac-run-export", write, |written, cx| match written {
        None => {}
        Some(Ok(path)) => {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned());
            *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = file;
            cx.refresh_windows();
            say(true, "mac_runs.exported", cx);
            crate::game::options::reveal(&path);
        }
        Some(Err(None)) => say(false, "mac_runs.nothing_to_export", cx),
        Some(Err(Some(error))) => {
            log::error!("The logs weren't exported: {error}");
            say(false, "mac_runs.export_failed", cx);
        }
    });
}

/// A toast in the window that the user looks at.
#[cfg(target_os = "macos")]
fn say(good: bool, key: &str, cx: &mut App) {
    use crate::big_picture::components::toast::{show_error, show_success};
    use crate::components::toast;
    let text: SharedString = tr(key);
    match (crate::big_picture::is_open(), good) {
        (true, true) => show_success(text, Default::default(), cx),
        (true, false) => show_error(text, Default::default(), cx),
        (false, true) => toast::success(text, cx),
        (false, false) => toast::error(text, cx),
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use hydra_launch::mac_wine::run_log::{self, Failure, Reason};

    use super::*;

    pub fn start() {
        run_log::on_failure(|failure| {
            // it reads the engine's files
            let presets: Vec<(String, String)> = hydra_launch::graphics()
                .into_iter()
                .map(|preset| (preset.id, preset.name))
                .collect();
            crate::ui_thread::invoke(move |cx| show(failure, &presets, cx));
        });
    }

    /// What happened, for someone who doesn't know what a DLL is.
    pub(super) fn reason_key(reason: &Reason) -> &'static str {
        match reason {
            Reason::NotStarted(_) => "mac_runs.not_started",
            Reason::MissingFiles(_) => "mac_runs.missing_files",
            Reason::Crashed => "mac_runs.crashed",
            Reason::EndedEarly(_) => "mac_runs.ended_early",
        }
    }

    fn describe(failure: &Failure, other: Option<&str>) -> SharedString {
        let detail = match &failure.reason {
            Reason::NotStarted(error) => error.clone(),
            Reason::MissingFiles(files) => {
                files.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            }
            Reason::Crashed | Reason::EndedEarly(_) => String::new(),
        };
        let mut text = vec![tr_with(
            reason_key(&failure.reason),
            &[("detail", detail.into())],
        )];
        if let Some(name) = failure.anti_cheat {
            text.push(tr_with(
                "mac_runs.anti_cheat_hint",
                &[("name", name.into())],
            ));
        }
        if let Some(other) = other {
            text.push(tr_with(
                "mac_runs.other_renderer_hint",
                &[("renderer", other.to_string().into())],
            ));
        }
        text.push(tr("mac_runs.export_hint"));
        text.join("\n\n").into()
    }

    fn show(failure: Failure, presets: &[(String, String)], cx: &mut App) {
        crate::game_launcher::close(cx);
        super::super::deeplink::show_main_window(cx);
        let title = app::db()
            .get_in::<Value>(keys::GAMES, &failure.key)
            .and_then(|game| game["title"].as_str().map(str::to_string))
            .unwrap_or_default();
        // another renderer brings no missing file
        let useful = matches!(failure.reason, Reason::Crashed | Reason::EndedEarly(_));
        let other = other_renderer(presets, &failure.preset).filter(|_| useful);
        let description = describe(&failure, other.as_ref().map(|(_, name)| name.as_str()));
        let title = tr_with("mac_runs.failed_title", &[("game", title.into())]);
        let Some((renderer, _)) = other else {
            let question = Question {
                title,
                description,
                confirm: tr("mac_runs.export"),
                ..Question::default()
            };
            ask(question, export, cx);
            return;
        };
        let question = Question {
            title,
            description,
            confirm: tr("mac_runs.try_other_renderer"),
            other: Some((tr("mac_runs.export"), Box::new(export))),
            ..Question::default()
        };
        let play = move |cx: &mut App| {
            let field = hydra_launch::GRAPHICS_FIELD;
            update_game(&failure.key, field, renderer.into(), cx);
            if let Some((shop, object_id)) = failure.key.split_once(':') {
                super::super::games::play(shop, object_id, cx);
            }
        };
        ask(question, play, cx);
    }
}

#[cfg(target_os = "macos")]
pub use imp::start;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_the_next_renderer() {
        let presets = ["metal", "vulkan"].map(|id| (id.to_string(), id.to_uppercase()));
        let next = |failed| other_renderer(&presets, failed).map(|(id, _)| id);
        assert_eq!(next("metal").as_deref(), Some("vulkan"));
        assert_eq!(next("vulkan").as_deref(), Some("metal"));
        assert_eq!(next("").as_deref(), Some("metal"));
        assert_eq!(other_renderer(&presets[..1], "metal"), None);
        assert_eq!(other_renderer(&[], "metal"), None);
    }

    #[test]
    fn names_the_file_by_time_only() {
        assert_eq!(
            file_name("2026-12-27T10:20:30.123Z"),
            "hydra-mac-logs-202612271020.zip"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_language_has_the_texts() {
        use hydra_launch::mac_wine::run_log::Reason;
        let reasons = [
            Reason::NotStarted(String::new()),
            Reason::MissingFiles(vec![]),
            Reason::Crashed,
            Reason::EndedEarly(None),
        ]
        .map(|reason| imp::reason_key(&reason));
        let others = [
            "title",
            "description",
            "switch",
            "export",
            "exported",
            "saved",
            "nothing_to_export",
            "export_failed",
            "failed_title",
            "export_hint",
            "other_renderer_hint",
            "try_other_renderer",
            "anti_cheat_title",
            "anti_cheat_description",
            "anti_cheat_hint",
            "play_anyway",
            "how_did_it_go",
            "ran_well",
            "had_problems",
            "did_not_start",
            "note",
            "note_placeholder",
        ];
        for text in [
            include_str!("../../../../assets/locales/en/translation.json"),
            include_str!("../../../../assets/locales/es/translation.json"),
            include_str!("../../../../assets/locales/pt-BR/translation.json"),
            include_str!("../../../../assets/locales/ru/translation.json"),
        ] {
            let texts: Value = serde_json::from_str(text).unwrap();
            let get = |key: &str| {
                texts["mac_runs"][key]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            };
            for key in others {
                assert!(!get(key).is_empty(), "{key}");
            }
            for key in reasons {
                assert!(!get(key.split_once('.').unwrap().1).is_empty(), "{key}");
            }
            assert!(get("missing_files").contains("{{detail}}"));
            assert!(get("saved").contains("{{file}}"));
            assert!(get("failed_title").contains("{{game}}"));
            assert!(get("anti_cheat_description").contains("{{name}}"));
            assert!(get("other_renderer_hint").contains("{{renderer}}"));
            assert!(texts["game_details"]["not_windows_program_title"].is_string());
        }
    }
}
