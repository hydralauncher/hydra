//! The events, as closed types: nothing in them can hold free text.

use serde_json::{Map, Value, json};

use crate::code::ErrorCode;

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
        };
        (name, properties.as_object().cloned().unwrap_or_default())
    }
}

/// A screen or button name, or `other` when it isn't shaped like one.
pub(crate) fn name(name: &'static str) -> &'static str {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'));
    if valid { name } else { "other" }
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
