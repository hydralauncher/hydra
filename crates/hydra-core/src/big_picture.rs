//! Big Picture outside its UI: when it opens, on which page, and its
//! preferences.

use hydra_db::{Db, keys};
use serde_json::{Map, Value};

/// The command line switch that opens Big Picture at startup.
pub const BIG_PICTURE_ARGUMENT: &str = "--big-picture";

/// The window background.
pub const BACKGROUND_COLOR: u32 = 0x0a0a0a;

/// The preference keys Big Picture owns.
pub mod preference_keys {
    pub const LAUNCH_IN_BIG_PICTURE: &str = "launchInBigPicture";
    pub const LAUNCH_TO_LIBRARY_PAGE: &str = "bigPictureLaunchToLibraryPage";
    pub const SOUNDS_ENABLED: &str = "bigPictureSoundsEnabled";
    pub const VIRTUAL_KEYBOARD_ENABLED: &str = "bigPictureVirtualKeyboardEnabled";
    pub const DIAGNOSTICS_ENABLED: &str = "bigPictureDiagnosticsEnabled";
    pub const DIAGNOSTICS_POSITION: &str = "bigPictureDiagnosticsPosition";
    pub const GUIDE_BUTTON: &str = "bigPictureGuideButtonEnabled";
    pub const ON_CONTROLLER_CONNECT: &str = "bigPictureOnControllerConnect";
    /// The main window has its own "open on the library" preference: the
    /// fallback of [`LAUNCH_TO_LIBRARY_PAGE`].
    pub const MAIN_LAUNCH_TO_LIBRARY_PAGE: &str = "launchToLibraryPage";
}

/// Where the diagnostics overlay sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DiagnosticsPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    #[default]
    BottomCenter,
    BottomRight,
}

impl DiagnosticsPosition {
    pub const ALL: [DiagnosticsPosition; 6] = [
        DiagnosticsPosition::TopLeft,
        DiagnosticsPosition::TopCenter,
        DiagnosticsPosition::TopRight,
        DiagnosticsPosition::BottomLeft,
        DiagnosticsPosition::BottomCenter,
        DiagnosticsPosition::BottomRight,
    ];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            DiagnosticsPosition::TopLeft => "top-left",
            DiagnosticsPosition::TopCenter => "top-center",
            DiagnosticsPosition::TopRight => "top-right",
            DiagnosticsPosition::BottomLeft => "bottom-left",
            DiagnosticsPosition::BottomCenter => "bottom-center",
            DiagnosticsPosition::BottomRight => "bottom-right",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|position| position.as_str() == value)
    }
}

/// What a controller that connects does while Big Picture is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OnControllerConnect {
    /// Offers to open Big Picture.
    #[default]
    Ask,
    Open,
    Nothing,
}

impl OnControllerConnect {
    pub const ALL: [OnControllerConnect; 3] = [
        OnControllerConnect::Ask,
        OnControllerConnect::Open,
        OnControllerConnect::Nothing,
    ];

    /// The stored value.
    pub fn as_str(self) -> &'static str {
        match self {
            OnControllerConnect::Ask => "ask",
            OnControllerConnect::Open => "open",
            OnControllerConnect::Nothing => "nothing",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|choice| choice.as_str() == value)
    }
}

/// The Big Picture preferences, with the defaults for keys never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigPicturePreferences {
    /// `launchInBigPicture`, else false: open Big Picture when the app
    /// starts.
    pub launch_in_big_picture: bool,
    /// `bigPictureLaunchToLibraryPage`, else `launchToLibraryPage`, else
    /// false.
    pub launch_to_library_page: bool,
    /// `bigPictureSoundsEnabled`, else true.
    pub sounds_enabled: bool,
    /// `bigPictureVirtualKeyboardEnabled`, else true.
    pub virtual_keyboard_enabled: bool,
    /// `bigPictureDiagnosticsEnabled`, only when it is `true`.
    pub diagnostics_enabled: bool,
    /// `bigPictureDiagnosticsPosition`, else "bottom-center".
    pub diagnostics_position: DiagnosticsPosition,
    /// `bigPictureGuideButtonEnabled`, else true: the controller's Guide
    /// button opens Big Picture.
    pub guide_button_enabled: bool,
    /// `bigPictureOnControllerConnect`, else "ask".
    pub on_controller_connect: OnControllerConnect,
}

/// A boolean preference; only a missing or null key falls back to the
/// default.
fn flag(preferences: &Map<String, Value>, key: &str) -> Option<bool> {
    match preferences.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::Bool(value)) => Some(*value),
        // Anything else that ended up there: zero and "" are false.
        Some(Value::Number(number)) => Some(number.as_f64().is_some_and(|n| n != 0.0)),
        Some(Value::String(text)) => Some(!text.is_empty()),
        Some(_) => Some(true),
    }
}

impl BigPicturePreferences {
    /// From the `userPreferences` record (None: never saved).
    pub fn from_preferences(preferences: Option<&Map<String, Value>>) -> Self {
        use preference_keys::*;

        let empty = Map::new();
        let preferences = preferences.unwrap_or(&empty);
        Self {
            launch_in_big_picture: flag(preferences, LAUNCH_IN_BIG_PICTURE).unwrap_or(false),
            launch_to_library_page: flag(preferences, LAUNCH_TO_LIBRARY_PAGE)
                .or_else(|| flag(preferences, MAIN_LAUNCH_TO_LIBRARY_PAGE))
                .unwrap_or(false),
            sounds_enabled: flag(preferences, SOUNDS_ENABLED).unwrap_or(true),
            virtual_keyboard_enabled: flag(preferences, VIRTUAL_KEYBOARD_ENABLED).unwrap_or(true),
            diagnostics_enabled: preferences.get(DIAGNOSTICS_ENABLED) == Some(&Value::Bool(true)),
            diagnostics_position: preferences
                .get(DIAGNOSTICS_POSITION)
                .and_then(Value::as_str)
                .and_then(DiagnosticsPosition::parse)
                .unwrap_or_default(),
            guide_button_enabled: flag(preferences, GUIDE_BUTTON).unwrap_or(true),
            on_controller_connect: preferences
                .get(ON_CONTROLLER_CONNECT)
                .and_then(Value::as_str)
                .and_then(OnControllerConnect::parse)
                .unwrap_or_default(),
        }
    }

    /// From the database.
    pub fn load(db: &Db) -> Self {
        let preferences: Option<Map<String, Value>> = db.get(keys::USER_PREFERENCES);
        Self::from_preferences(preferences.as_ref())
    }

    /// Whether a change to the preferences concerns the controllers while Big
    /// Picture is closed.
    pub fn reads_controllers(changed: &Map<String, Value>) -> bool {
        use preference_keys::{GUIDE_BUTTON, ON_CONTROLLER_CONNECT};
        [GUIDE_BUTTON, ON_CONTROLLER_CONNECT]
            .iter()
            .any(|key| changed.contains_key(*key))
    }

    /// The route the window opens on.
    pub fn initial_route(&self) -> &'static str {
        if self.launch_to_library_page {
            "/library"
        } else {
            "/"
        }
    }

    /// The navigation sounds play when the preference is on and the
    /// controller (not the mouse) is driving.
    pub fn navigation_sounds_enabled(&self, gamepad_mode: bool) -> bool {
        self.sounds_enabled && gamepad_mode
    }
}

/// Whether the app starts in Big Picture: `--big-picture` on the command
/// line, or the `launchInBigPicture` preference. (A second instance started
/// with `--big-picture` opens it in the running one.)
pub fn should_launch_in_big_picture<S: AsRef<str>>(
    arguments: impl IntoIterator<Item = S>,
    preferences: &BigPicturePreferences,
) -> bool {
    has_big_picture_argument(arguments) || preferences.launch_in_big_picture
}

/// `--big-picture` is among the arguments.
pub fn has_big_picture_argument<S: AsRef<str>>(arguments: impl IntoIterator<Item = S>) -> bool {
    arguments
        .into_iter()
        .any(|argument| argument.as_ref() == BIG_PICTURE_ARGUMENT)
}

/// A portable build: `PORTABLE_EXECUTABLE_FILE` is set. Big Picture's
/// behaviour section hides "run at startup" for it.
pub fn is_portable_version() -> bool {
    is_portable_value(std::env::var_os("PORTABLE_EXECUTABLE_FILE"))
}

fn is_portable_value(value: Option<std::ffi::OsString>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

/// The volume of every navigation sound.
pub const NAVIGATION_AUDIO_VOLUME: f32 = 0.25;

/// A navigation sound, and the file it plays (`assets/big-picture/audio`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationAudioCue {
    Back,
    Launch,
    Scroll,
    Select,
}

impl NavigationAudioCue {
    pub const ALL: [NavigationAudioCue; 4] = [
        NavigationAudioCue::Back,
        NavigationAudioCue::Launch,
        NavigationAudioCue::Scroll,
        NavigationAudioCue::Select,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            NavigationAudioCue::Back => "back",
            NavigationAudioCue::Launch => "launch",
            NavigationAudioCue::Scroll => "scroll",
            NavigationAudioCue::Select => "select",
        }
    }

    /// The file under `assets/big-picture/audio/`.
    pub fn file_name(self) -> &'static str {
        match self {
            NavigationAudioCue::Back => "Back sound effect.wav",
            NavigationAudioCue::Launch => "Launch Sound.wav",
            NavigationAudioCue::Scroll => "Scroll Sound.wav",
            NavigationAudioCue::Select => "Select Sound.wav",
        }
    }
}

#[cfg(test)]
mod controller_tests {
    use super::*;
    use serde_json::json;

    fn from(value: Value) -> BigPicturePreferences {
        BigPicturePreferences::from_preferences(value.as_object())
    }

    #[test]
    fn the_guide_button_is_on_and_a_controller_asks_by_default() {
        for preferences in [
            BigPicturePreferences::from_preferences(None),
            from(json!({ "bigPictureOnControllerConnect": "later" })),
        ] {
            assert!(preferences.guide_button_enabled);
            assert_eq!(preferences.on_controller_connect, OnControllerConnect::Ask);
        }
    }

    #[test]
    fn the_stored_choices_come_back() {
        for choice in OnControllerConnect::ALL {
            let preferences = from(json!({
                "bigPictureGuideButtonEnabled": false,
                "bigPictureOnControllerConnect": choice.as_str(),
            }));
            assert!(!preferences.guide_button_enabled);
            assert_eq!(preferences.on_controller_connect, choice);
        }
    }
}
