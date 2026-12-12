//! `Config/WindowsNoEditor/GameUserSettings.ini`: the Unreal settings file.
//! Only the gameplay options that change difficulty or speed are read;
//! graphics, audio and the account fields (`XBoxUserId`, monitor names) are
//! skipped on purpose.

use crate::SaveFile;

use super::doc::Settings;

/// The real file is a few KB.
const MAX_SETTINGS_BYTES: u64 = 256 * 1024;

pub fn read(file: &SaveFile) -> Option<Settings> {
    if file.size > MAX_SETTINGS_BYTES {
        return None;
    }
    let bytes = file.read_prefix(MAX_SETTINGS_BYTES).ok()?;
    let text = String::from_utf8_lossy(crate::bytes::strip_bom(&bytes)).into_owned();
    let mut gameplay = None;
    let mut language = None;
    for line in text.lines() {
        let line = line.trim();
        // Only the struct literals; a plain `Language=en` elsewhere is not it.
        if let Some(value) = line
            .strip_prefix("Gameplay=")
            .filter(|v| v.starts_with('('))
        {
            gameplay = Some(value.to_owned());
        } else if let Some(value) = line
            .strip_prefix("Language=")
            .filter(|v| v.starts_with('('))
        {
            language = Some(value.to_owned());
        }
    }
    if gameplay.is_none() && language.is_none() {
        return None;
    }
    let gameplay = gameplay.unwrap_or_default();
    let language = language.unwrap_or_default();
    let boolean = |tuple: &str, key: &str| {
        field(tuple, key).and_then(|value| match value.to_ascii_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
    };
    let number = |tuple: &str, key: &str| {
        field(tuple, key)
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|value| value.is_finite())
    };
    let index =
        |tuple: &str, key: &str| field(tuple, key).and_then(|value| value.parse::<u32>().ok());
    Some(Settings {
        file: file.relative_path.clone(),
        invincible_mode: boolean(&language, "InvincibleMode"),
        simulation_speed_percent: number(&gameplay, "SimulationSpeed"),
        aim_assist_sensitivity: number(&gameplay, "AimAssistSensitivity"),
        targeting: index(&gameplay, "Targeting"),
        traffic: index(&gameplay, "Traffic"),
        classic_radar: boolean(&gameplay, "ClassicRadar"),
        frame_limiter: boolean(&gameplay, "FrameLimiter"),
        disable_target_outline: boolean(&gameplay, "DisableTargetOutline"),
        reduced_fov: boolean(&language, "ReducedFOV"),
        color_blind_mode: index(&language, "ColorBlindMode"),
        subtitles: boolean(&language, "Subtitles"),
        language: index(&language, "Language"),
    })
}

/// `Key=Value` inside an Unreal struct literal such as `(A=1,B=True)`.
fn field<'a>(tuple: &'a str, key: &str) -> Option<&'a str> {
    let inner = tuple.trim().strip_prefix('(')?.strip_suffix(')')?;
    inner.split(',').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name.trim() == key).then(|| value.trim())
    })
}
