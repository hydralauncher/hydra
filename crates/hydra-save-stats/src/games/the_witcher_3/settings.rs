//! `user.settings` / `dx12user.settings` and `mods.settings`: INI text.
//!
//! Only gameplay keys are read. The `[Galaxy]` section holds sign-in tokens
//! and `profile.settings` telemetry ids; neither is ever read.

use super::doc::{Settings, SettingsMod};

const MAX_TEXT: usize = 4 * 1024 * 1024;
const MAX_MODS: usize = 512;

fn sections(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let mut section = "";
    text.lines().filter_map(move |line| {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            return None;
        }
        let (key, value) = line.split_once('=')?;
        Some((section, key.trim(), value.trim()))
    })
}

pub fn user_settings(file: &str, bytes: &[u8]) -> Settings {
    let bytes = bytes.get(..bytes.len().min(MAX_TEXT)).unwrap_or(&[]);
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(bytes));
    let mut out = Settings {
        file: file.chars().take(64).collect(),
        ..Settings::default()
    };
    let language = |value: &str| {
        let value = value.trim();
        (!value.is_empty()
            && value.len() <= 16
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        .then(|| value.to_owned())
    };
    for (section, key, value) in sections(&text) {
        match (section, key) {
            ("Gameplay", "Difficulty") => out.difficulty = value.parse().ok().filter(|v| *v <= 4),
            ("Localization", "TextLanguage") => out.text_language = language(value),
            ("Localization", "SpeechLanguage") => out.speech_language = language(value),
            ("ContentManager/Mods", "Enabled") => out.mods_enabled = parse_bool(value),
            ("DLC", _) => {
                if let Some(id) = key.strip_prefix("DlcEnabled_")
                    && parse_bool(value) == Some(true)
                    && out.dlc_enabled.len() < 64
                    && !id.is_empty()
                {
                    out.dlc_enabled.push(id.chars().take(64).collect());
                }
            }
            _ => {}
        }
    }
    out
}

pub fn mods(bytes: &[u8]) -> Vec<SettingsMod> {
    let bytes = bytes.get(..bytes.len().min(MAX_TEXT)).unwrap_or(&[]);
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(bytes));
    let mut out: Vec<SettingsMod> = Vec::new();
    let mut current = "";
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name;
            if !name.is_empty() && out.len() < MAX_MODS {
                out.push(SettingsMod {
                    name: name.chars().take(256).collect(),
                    enabled: None,
                    priority: None,
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(last) = out.last_mut().filter(|m| m.name == current) else {
            continue;
        };
        match key.trim() {
            "Enabled" => last.enabled = parse_bool(value.trim()),
            "Priority" => {
                last.priority = value
                    .trim()
                    .parse()
                    .ok()
                    .filter(|p: &i64| p.abs() <= 1_000_000)
            }
            _ => {}
        }
    }
    out
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "1" | "true" | "True" => Some(true),
        "0" | "false" | "False" => Some(false),
        _ => None,
    }
}
