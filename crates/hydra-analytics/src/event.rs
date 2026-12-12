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
