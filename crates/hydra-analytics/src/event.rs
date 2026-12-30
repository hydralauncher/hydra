//! The events, as closed types: nothing in them can hold free text.

use serde_json::{Map, Value, json};

use crate::code::ErrorCode;
use crate::engine::COMMAND_FAILED;

const MAX_VERSION_LEN: usize = 32;
/// A screen's or a button's name.
const MAX_NAME_LEN: usize = 64;
const MAX_USER_ID_LEN: usize = 200;

/// How a button was used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Mouse,
    Keyboard,
    Controller,
}

impl Input {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Input::Mouse => "mouse",
            Input::Keyboard => "keyboard",
            Input::Controller => "controller",
        }
    }
}

/// A game's shop. `Shop::from(text)`; anything unknown is `Other`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shop {
    Steam,
    Epic,
    Launchbox,
    Custom,
    Other,
}

impl From<&str> for Shop {
    fn from(shop: &str) -> Self {
        match shop {
            "steam" => Shop::Steam,
            "epic" => Shop::Epic,
            "launchbox" => Shop::Launchbox,
            "custom" => Shop::Custom,
            _ => Shop::Other,
        }
    }
}

impl Shop {
    fn name(self) -> &'static str {
        match self {
            Shop::Steam => "steam",
            Shop::Epic => "epic",
            Shop::Launchbox => "launchbox",
            Shop::Custom => "custom",
            Shop::Other => "other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchResult {
    Started,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadStage {
    Started,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Torrent,
    Http,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudSaveAction {
    Upload,
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Failed,
    /// Stopped on purpose: the game started, the executable changed or went
    /// away during the sync.
    Cancelled,
}

/// What started a cloud save sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudSaveTrigger {
    Manual,
    EnvironmentChanged,
    GamePageOpen,
    CustomPathRebind,
    PreLaunch,
    PostExit,
}

impl CloudSaveTrigger {
    fn name(self) -> &'static str {
        match self {
            CloudSaveTrigger::Manual => "manual",
            CloudSaveTrigger::EnvironmentChanged => "environment_changed",
            CloudSaveTrigger::GamePageOpen => "game_page_open",
            CloudSaveTrigger::CustomPathRebind => "custom_path_rebind",
            CloudSaveTrigger::PreLaunch => "pre_launch",
            CloudSaveTrigger::PostExit => "post_exit",
        }
    }
}

/// What the player did with a save folder of their own choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveLocationChange {
    Added,
    Moved,
    Removed,
}

/// How adding a download source ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceAddResult {
    Ok,
    /// The text isn't a link.
    Invalid,
    AlreadyAdded,
    /// Why, when the error has a known code.
    Failed(Option<ErrorCode>),
}

/// What started an install of the WebView2 runtime (Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeInstallTrigger {
    /// The app found it missing at startup.
    Startup,
    /// The user opened a page that needs it.
    User,
}

/// Why an install of the WebView2 runtime failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeInstallFailure {
    Download,
    /// The bootstrapper wasn't signed by Microsoft.
    Signature,
    Launch,
    /// The bootstrapper's exit code.
    Exit(i32),
    Timeout,
    /// The bootstrapper ended well, but the runtime still isn't there.
    StillMissing,
}

impl RuntimeInstallFailure {
    fn name(self) -> &'static str {
        match self {
            RuntimeInstallFailure::Download => "download",
            RuntimeInstallFailure::Signature => "signature",
            RuntimeInstallFailure::Launch => "launch",
            RuntimeInstallFailure::Exit(_) => "exit",
            RuntimeInstallFailure::Timeout => "timeout",
            RuntimeInstallFailure::StillMissing => "still_missing",
        }
    }
}

/// An app version. Text that isn't one counts as `other`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version(String);

impl From<&str> for Version {
    fn from(text: &str) -> Self {
        let valid = text.len() <= MAX_VERSION_LEN
            && text.starts_with(|c: char| c.is_ascii_digit())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'));
        Version(if valid { text } else { "other" }.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// `start_ms`: from the process start to the first frame (or, hidden, to
    /// the tray).
    AppStart {
        start_ms: u32,
        hidden: bool,
    },
    SignIn,
    SignOut,
    GameLaunch {
        shop: Shop,
        result: LaunchResult,
    },
    Download {
        stage: DownloadStage,
        protocol: Protocol,
        downloader: Option<&'static str>,
        error: Option<ErrorCode>,
    },
    CloudSave {
        action: CloudSaveAction,
        result: Outcome,
        trigger: CloudSaveTrigger,
        /// Why it failed or was cancelled, when the error has a known code.
        error: Option<ErrorCode>,
    },
    CheckoutOpen,
    /// The player added a download source, or tried to. Never which one.
    SourceAdd {
        result: SourceAddResult,
    },
    UpdateInstalled {
        from: Version,
        to: Version,
    },
    /// A webview couldn't be built (Windows). `surface`: which page, a
    /// screen-shaped name; `hresult`: WebView2's error code, when it gave
    /// one; `missing`: the WebView2 runtime wasn't installed.
    WebviewFailed {
        surface: &'static str,
        hresult: Option<u32>,
        missing: bool,
    },
    /// An install of the WebView2 runtime ended (Windows); `failure` is
    /// `None` when it worked.
    WebviewRuntimeInstall {
        trigger: RuntimeInstallTrigger,
        failure: Option<RuntimeInstallFailure>,
        seconds: u32,
    },
    /// The Decky plugin was loaded on this day, and what its account has.
    PluginActive {
        signed_in: bool,
        /// Hydra Cloud.
        has_cloud: bool,
        steam_games: u32,
        custom_games: u32,
        /// Games whose saves the player keeps from syncing by themselves.
        manual_games: u32,
        /// Games whose save is in the cloud, as this device last saw it.
        saved_games: u32,
        /// Decky Loader's version.
        loader: Version,
    },
    /// A game played from Steam with the Decky plugin ended.
    GameSession {
        shop: Shop,
        /// A non-Steam game, added to Steam by hand.
        shortcut: bool,
        /// The session put the game in the library.
        added: bool,
        /// It added to Hydra's playtime.
        counted: bool,
        seconds: u32,
        /// The save's state when the game started and after it closed, or why
        /// it has none.
        cloud_before: &'static str,
        cloud_after: &'static str,
        /// What the sync after the game did.
        action: &'static str,
    },
    /// The Decky plugin put a game in the library.
    GameAdded {
        shop: Shop,
        via: &'static str,
        /// The player picked one of IGDB's titles.
        igdb: bool,
    },
    SaveLocation {
        change: SaveLocationChange,
        shop: Shop,
        /// A single file, or a folder. A removed one doesn't say.
        file: Option<bool>,
        /// Why it wasn't changed, or why its upload failed.
        error: Option<ErrorCode>,
    },
    /// A request to the Decky plugin's backend failed.
    CommandFailed {
        command: &'static str,
        error: ErrorCode,
    },
}

impl Event {
    pub(crate) fn into_parts(self) -> (&'static str, Map<String, Value>) {
        let (name, properties) = match self {
            Event::AppStart { start_ms, hidden } => (
                "app_start",
                json!({ "start_ms": start_ms, "hidden": hidden }),
            ),
            Event::SignIn => ("sign_in", json!({})),
            Event::SignOut => ("sign_out", json!({})),
            Event::GameLaunch { shop, result } => (
                "game_launch",
                json!({
                    "shop": shop.name(),
                    "result": match result {
                        LaunchResult::Started => "started",
                        LaunchResult::Failed => "failed",
                    },
                }),
            ),
            Event::Download {
                stage,
                protocol,
                downloader,
                error,
            } => {
                let mut properties = json!({
                    "stage": match stage {
                        DownloadStage::Started => "started",
                        DownloadStage::Completed => "completed",
                        DownloadStage::Failed => "failed",
                        DownloadStage::Cancelled => "cancelled",
                    },
                    "protocol": match protocol {
                        Protocol::Torrent => "torrent",
                        Protocol::Http => "http",
                    },
                });
                if let Some(object) = properties.as_object_mut() {
                    if let Some(downloader) = downloader {
                        object.insert("downloader".into(), json!(name(downloader)));
                    }
                    if let Some(error) = error {
                        object.insert("error_code".into(), json!(error.as_str()));
                    }
                }
                ("download", properties)
            }
            Event::CloudSave {
                action,
                result,
                trigger,
                error,
            } => {
                let mut properties = json!({
                    "action": match action {
                        CloudSaveAction::Upload => "upload",
                        CloudSaveAction::Restore => "restore",
                    },
                    "result": match result {
                        Outcome::Ok => "ok",
                        Outcome::Failed => "failed",
                        Outcome::Cancelled => "cancelled",
                    },
                    "trigger": trigger.name(),
                });
                if let (Some(error), Some(object)) = (error, properties.as_object_mut()) {
                    object.insert("error_code".into(), json!(error.as_str()));
                }
                ("cloud_save", properties)
            }
            Event::CheckoutOpen => ("checkout_open", json!({})),
            Event::SourceAdd { result } => {
                let (result, error) = match result {
                    SourceAddResult::Ok => ("ok", None),
                    SourceAddResult::Invalid => ("invalid", None),
                    SourceAddResult::AlreadyAdded => ("already_added", None),
                    SourceAddResult::Failed(error) => ("failed", error),
                };
                let mut properties = json!({ "result": result });
                if let (Some(error), Some(object)) = (error, properties.as_object_mut()) {
                    object.insert("error_code".into(), json!(error.as_str()));
                }
                ("source_add", properties)
            }
            Event::UpdateInstalled { from, to } => {
                ("update_installed", json!({ "from": from.0, "to": to.0 }))
            }
            Event::WebviewFailed {
                surface,
                hresult,
                missing,
            } => {
                let mut properties = json!({ "surface": name(surface), "missing": missing });
                if let (Some(code), Some(object)) = (hresult, properties.as_object_mut()) {
                    object.insert("hresult".into(), json!(format!("0x{code:08X}")));
                }
                ("webview_failed", properties)
            }
            Event::WebviewRuntimeInstall {
                trigger,
                failure,
                seconds,
            } => {
                let mut properties = json!({
                    "trigger": match trigger {
                        RuntimeInstallTrigger::Startup => "startup",
                        RuntimeInstallTrigger::User => "user",
                    },
                    "result": if failure.is_some() { "failed" } else { "installed" },
                    "seconds": seconds,
                });
                if let (Some(failure), Some(object)) = (failure, properties.as_object_mut()) {
                    object.insert("failure".into(), json!(failure.name()));
                    if let RuntimeInstallFailure::Exit(code) = failure {
                        object.insert("exit_code".into(), json!(code));
                    }
                }
                ("webview_runtime_install", properties)
            }
            Event::PluginActive {
                signed_in,
                has_cloud,
                steam_games,
                custom_games,
                manual_games,
                saved_games,
                loader,
            } => (
                "plugin_active",
                json!({
                    "signed_in": signed_in,
                    "has_cloud": has_cloud,
                    "steam_games": steam_games,
                    "custom_games": custom_games,
                    "manual_games": manual_games,
                    "saved_games": saved_games,
                    "loader_version": loader.0,
                }),
            ),
            Event::GameSession {
                shop,
                shortcut,
                added,
                counted,
                seconds,
                cloud_before,
                cloud_after,
                action,
            } => (
                "game_session",
                json!({
                    "shop": shop.name(),
                    "shortcut": shortcut,
                    "added": added,
                    "counted": counted,
                    "seconds": seconds,
                    "cloud_before": name(cloud_before),
                    "cloud_after": name(cloud_after),
                    "action": name(action),
                }),
            ),
            Event::GameAdded { shop, via, igdb } => (
                "game_added",
                json!({ "shop": shop.name(), "via": name(via), "igdb": igdb }),
            ),
            Event::SaveLocation {
                change,
                shop,
                file,
                error,
            } => {
                let mut properties = json!({
                    "change": match change {
                        SaveLocationChange::Added => "added",
                        SaveLocationChange::Moved => "moved",
                        SaveLocationChange::Removed => "removed",
                    },
                    "shop": shop.name(),
                    "result": if error.is_some() { "failed" } else { "ok" },
                });
                if let Some(object) = properties.as_object_mut() {
                    if let Some(file) = file {
                        let kind = if file { "file" } else { "folder" };
                        object.insert("kind".into(), json!(kind));
                    }
                    if let Some(error) = error {
                        object.insert("error_code".into(), json!(error.as_str()));
                    }
                }
                ("save_location", properties)
            }
            Event::CommandFailed { command, error } => (
                COMMAND_FAILED,
                json!({ "command": name(command), "error_code": error.as_str() }),
            ),
        };
        (name, properties.as_object().cloned().unwrap_or_default())
    }
}

/// A screen or button name, or `other` when it isn't shaped like one.
pub(crate) fn name(name: &'static str) -> &'static str {
    if is_name(name) { name } else { "other" }
}

pub(crate) fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))
}

/// The entry of `list` that is `text`, or `other`: how text known only at run
/// time becomes a name.
pub fn one_of(text: &str, list: &[&'static str]) -> &'static str {
    list.iter()
        .copied()
        .find(|entry| *entry == text)
        .unwrap_or("other")
}

/// `^[A-Za-z0-9_-]{1,200}$` (which leaves out anything with an `@`).
pub(crate) fn is_public_id(id: &str) -> bool {
    (1..=MAX_USER_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// `pt-BR` -> `pt`.
pub(crate) fn language(code: &str) -> String {
    let base = code
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if (2..=3).contains(&base.len()) && base.bytes().all(|b| b.is_ascii_lowercase()) {
        base
    } else {
        "en".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_failed_carries_the_hresult_as_hex() {
        let (name, properties) = Event::WebviewFailed {
            surface: "sign_in",
            hresult: Some(0x8007_0002),
            missing: false,
        }
        .into_parts();
        assert_eq!(name, "webview_failed");
        assert_eq!(properties["surface"], "sign_in");
        assert_eq!(properties["hresult"], "0x80070002");
        assert_eq!(properties["missing"], false);

        let (_, properties) = Event::WebviewFailed {
            surface: "Not A Name",
            hresult: None,
            missing: true,
        }
        .into_parts();
        assert_eq!(properties["surface"], "other");
        assert!(properties.get("hresult").is_none());
    }

    #[test]
    fn source_add_says_how_it_ended() {
        let parts = |result| Event::SourceAdd { result }.into_parts();
        let (name, properties) = parts(SourceAddResult::Ok);
        assert_eq!(name, "source_add");
        assert_eq!(properties["result"], "ok");
        assert!(properties.get("error_code").is_none());

        let (_, properties) = parts(SourceAddResult::Failed(Some(ErrorCode::named("timeout"))));
        assert_eq!(properties["result"], "failed");
        assert_eq!(properties["error_code"], "timeout");

        let (_, properties) = parts(SourceAddResult::Failed(None));
        assert_eq!(properties["result"], "failed");
        assert!(properties.get("error_code").is_none());
    }

    #[test]
    fn runtime_install_names_its_result() {
        let (name, properties) = Event::WebviewRuntimeInstall {
            trigger: RuntimeInstallTrigger::Startup,
            failure: None,
            seconds: 42,
        }
        .into_parts();
        assert_eq!(name, "webview_runtime_install");
        assert_eq!(properties["trigger"], "startup");
        assert_eq!(properties["result"], "installed");
        assert_eq!(properties["seconds"], 42);
        assert!(properties.get("failure").is_none());

        let (_, properties) = Event::WebviewRuntimeInstall {
            trigger: RuntimeInstallTrigger::User,
            failure: Some(RuntimeInstallFailure::Exit(-2147024894)),
            seconds: 3,
        }
        .into_parts();
        assert_eq!(properties["result"], "failed");
        assert_eq!(properties["failure"], "exit");
        assert_eq!(properties["exit_code"], -2147024894);
    }
}
