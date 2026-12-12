//! The screenshot settings as the service reads them, the hotkey / gamepad
//! rules the Settings → Screenshots tab validates with, the description
//! input rules and the upload error keys.

use serde_json::{Map, Value};

/// A keyboard binding. `key` is a KeyboardEvent.code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Hotkey {
    /// F10 with no modifiers.
    pub fn default_binding() -> Hotkey {
        Hotkey {
            key: "F10".into(),
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    /// The JSON stored in `userPreferences.screenshotHotkey`.
    pub fn to_json(&self) -> Value {
        serde_json::json!({ "key": self.key, "ctrl": self.ctrl, "alt": self.alt, "shift": self.shift })
    }
}

impl Default for Hotkey {
    fn default() -> Self {
        Hotkey::default_binding()
    }
}

/// The buttons a gamepad combo can use, in display order.
pub const GAMEPAD_BUTTONS: [&str; 16] = [
    "a",
    "b",
    "x",
    "y",
    "lb",
    "rb",
    "lt",
    "rt",
    "back",
    "start",
    "ls",
    "rs",
    "dpadUp",
    "dpadDown",
    "dpadLeft",
    "dpadRight",
];
/// Back + LS.
pub const DEFAULT_GAMEPAD_COMBO: [&str; 2] = ["back", "ls"];
pub const GAMEPAD_COMBO_MIN_BUTTONS: usize = 2;
pub const GAMEPAD_COMBO_MAX_BUTTONS: usize = 4;

pub const CUSTOM_GAME_TITLE_MAX_LENGTH: usize = 100;
/// In UTF-16 code units.
pub const DESCRIPTION_MAX_LENGTH: usize = 200;
pub const VISIBILITY_OPTIONS: [&str; 3] = ["PUBLIC", "FRIENDS", "PRIVATE"];

const PUNCTUATION_KEYS: [&str; 11] = [
    "Backquote",
    "Minus",
    "Equal",
    "BracketLeft",
    "BracketRight",
    "Backslash",
    "Semicolon",
    "Quote",
    "Comma",
    "Period",
    "Slash",
];
const TYPING_CONTROL_KEYS: [&str; 4] = ["Space", "Enter", "Tab", "Backspace"];
const ARROW_KEYS: [&str; 4] = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"];
const NAVIGATION_KEYS: [&str; 6] = ["Insert", "Delete", "Home", "End", "PageUp", "PageDown"];
const SYSTEM_KEYS: [&str; 4] = ["Escape", "PrintScreen", "ScrollLock", "Pause"];
const NUMPAD_KEYS: [&str; 6] = [
    "NumpadAdd",
    "NumpadSubtract",
    "NumpadMultiply",
    "NumpadDivide",
    "NumpadDecimal",
    "NumpadEnter",
];

fn is_letter_key(key: &str) -> bool {
    key.len() == 4 && key.starts_with("Key") && key.as_bytes()[3].is_ascii_uppercase()
}

fn is_digit_key(key: &str) -> bool {
    key.len() == 6 && key.starts_with("Digit") && key.as_bytes()[5].is_ascii_digit()
}

fn is_numpad_digit_key(key: &str) -> bool {
    key.len() == 7 && key.starts_with("Numpad") && key.as_bytes()[6].is_ascii_digit()
}

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok().filter(|_| !n.starts_with('0')))
        .is_some_and(|n| (1..=24).contains(&n))
}

/// Every key a hotkey can use.
pub fn hotkey_keys() -> Vec<String> {
    let mut keys: Vec<String> = (1..=24).map(|n| format!("F{n}")).collect();
    keys.extend(('A'..='Z').map(|c| format!("Key{c}")));
    keys.extend(('0'..='9').map(|c| format!("Digit{c}")));
    keys.extend(('0'..='9').map(|c| format!("Numpad{c}")));
    keys.extend(NUMPAD_KEYS.iter().map(|k| k.to_string()));
    for group in [
        &PUNCTUATION_KEYS[..],
        &TYPING_CONTROL_KEYS,
        &ARROW_KEYS,
        &NAVIGATION_KEYS,
        &SYSTEM_KEYS,
    ] {
        keys.extend(group.iter().map(|k| k.to_string()));
    }
    keys
}

fn is_supported_key(key: &str) -> bool {
    is_function_key(key)
        || is_letter_key(key)
        || is_digit_key(key)
        || is_numpad_digit_key(key)
        || [
            &NUMPAD_KEYS[..],
            &PUNCTUATION_KEYS,
            &TYPING_CONTROL_KEYS,
            &ARROW_KEYS,
            &NAVIGATION_KEYS,
            &SYSTEM_KEYS,
        ]
        .iter()
        .any(|group| group.contains(&key))
}

/// Keys that need Ctrl or Alt.
fn requires_modifier(key: &str) -> bool {
    is_letter_key(key)
        || is_digit_key(key)
        || is_numpad_digit_key(key)
        || PUNCTUATION_KEYS.contains(&key)
        || TYPING_CONTROL_KEYS.contains(&key)
        || ARROW_KEYS.contains(&key)
}

/// Why the Settings tab refuses a hotkey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    Reserved,
    ModifierRequired,
    UnsupportedKey,
}

impl HotkeyError {
    /// The `settings` translation key the tab shows.
    pub fn as_str(self) -> &'static str {
        match self {
            HotkeyError::Reserved => "hotkey_reserved",
            HotkeyError::ModifierRequired => "hotkey_modifier_required",
            HotkeyError::UnsupportedKey => "hotkey_unsupported_key",
        }
    }
}

/// Shortcuts the system keeps, such as Alt+F4 and anything with the
/// Windows/Command key.
fn is_reserved(key: &str, ctrl: bool, alt: bool, meta: bool) -> bool {
    if meta || key == "Escape" {
        return true;
    }
    if alt && (key == "F4" || key == "Tab") {
        return true;
    }
    if alt && !ctrl && key == "Space" {
        return true;
    }
    if ctrl && alt && (key == "Delete" || key == "Backspace") {
        return true;
    }
    ctrl && alt
        && key
            .strip_prefix('F')
            .and_then(|n| n.parse::<u8>().ok().filter(|_| !n.starts_with('0')))
            .is_some_and(|n| (1..=12).contains(&n))
}

/// Checks a hotkey (`meta` is the Windows/Command key).
pub fn validate_hotkey(hotkey: &Hotkey, meta: bool) -> Result<(), HotkeyError> {
    if !is_supported_key(&hotkey.key) {
        return Err(HotkeyError::UnsupportedKey);
    }
    if is_reserved(&hotkey.key, hotkey.ctrl, hotkey.alt, meta) {
        return Err(HotkeyError::Reserved);
    }
    if requires_modifier(&hotkey.key) && !hotkey.ctrl && !hotkey.alt {
        return Err(HotkeyError::ModifierRequired);
    }
    Ok(())
}

/// A valid stored binding, else F10.
pub fn normalize_hotkey(value: Option<&Value>) -> Hotkey {
    let parsed = value.and_then(Value::as_object).and_then(|binding| {
        Some(Hotkey {
            key: binding.get("key")?.as_str()?.to_string(),
            ctrl: binding.get("ctrl")?.as_bool()?,
            alt: binding.get("alt")?.as_bool()?,
            shift: binding.get("shift")?.as_bool()?,
        })
    });
    match parsed {
        Some(hotkey) if validate_hotkey(&hotkey, false).is_ok() => hotkey,
        _ => Hotkey::default_binding(),
    }
}

/// A key's label: KeyA → A, Digit1 → 1
pub fn format_hotkey_key(key: &str) -> String {
    for prefix in ["Key", "Digit"] {
        if let Some(rest) = key.strip_prefix(prefix) {
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    key.to_string()
}

/// A hotkey's label: "Ctrl + Alt + F10"
pub fn format_hotkey(hotkey: &Hotkey) -> String {
    let mut parts = Vec::new();
    if hotkey.ctrl {
        parts.push("Ctrl".to_string());
    }
    if hotkey.alt {
        parts.push("Alt".to_string());
    }
    if hotkey.shift {
        parts.push("Shift".to_string());
    }
    parts.push(format_hotkey_key(&hotkey.key));
    parts.join(" + ")
}

/// A key's accelerator name ("numadd", "Up", "A"), for the portal shortcut.
fn accelerator_key(key: &str) -> Option<String> {
    let named = match key {
        "NumpadAdd" => Some("numadd"),
        "NumpadSubtract" => Some("numsub"),
        "NumpadMultiply" => Some("nummult"),
        "NumpadDivide" => Some("numdiv"),
        "NumpadDecimal" => Some("numdec"),
        "Backquote" => Some("`"),
        "Minus" => Some("-"),
        "Equal" => Some("="),
        "BracketLeft" => Some("["),
        "BracketRight" => Some("]"),
        "Backslash" => Some("\\"),
        "Semicolon" => Some(";"),
        "Quote" => Some("'"),
        "Comma" => Some(","),
        "Period" => Some("."),
        "Slash" => Some("/"),
        "ArrowUp" => Some("Up"),
        "ArrowDown" => Some("Down"),
        "ArrowLeft" => Some("Left"),
        "ArrowRight" => Some("Right"),
        "ScrollLock" => Some("Scrolllock"),
        _ => None,
    };
    if let Some(named) = named {
        return Some(named.to_string());
    }
    if is_function_key(key)
        || TYPING_CONTROL_KEYS.contains(&key)
        || NAVIGATION_KEYS.contains(&key)
        || key == "Escape"
        || key == "PrintScreen"
    {
        return Some(key.to_string());
    }
    if is_letter_key(key) {
        return Some(key[3..].to_string());
    }
    if is_digit_key(key) {
        return Some(key[5..].to_string());
    }
    if is_numpad_digit_key(key) {
        return Some(format!("num{}", &key[6..]));
    }
    None
}

/// The accelerator ("Control+Alt+F10") for the portal shortcut: None for
/// keys an accelerator can't name (the "hotkey_portal_unsupported_key" hint).
pub fn to_accelerator(hotkey: &Hotkey) -> Option<String> {
    let key = accelerator_key(&hotkey.key)?;
    let mut parts = Vec::new();
    if hotkey.ctrl {
        parts.push("Control".to_string());
    }
    if hotkey.alt {
        parts.push("Alt".to_string());
    }
    if hotkey.shift {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Why the Settings tab refuses a gamepad combo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComboError {
    TooShort,
    TooLong,
    UnsupportedButton,
}

impl ComboError {
    pub fn as_str(self) -> &'static str {
        match self {
            ComboError::TooShort => "gamepad_combo_too_short",
            ComboError::TooLong => "gamepad_combo_too_long",
            ComboError::UnsupportedButton => "gamepad_combo_unsupported_button",
        }
    }
}

/// Checks a gamepad combo: known buttons, 2 to 4 different ones.
pub fn validate_gamepad_combo<S: AsRef<str>>(buttons: &[S]) -> Result<(), ComboError> {
    if buttons
        .iter()
        .any(|button| !GAMEPAD_BUTTONS.contains(&button.as_ref()))
    {
        return Err(ComboError::UnsupportedButton);
    }
    let unique: std::collections::HashSet<&str> = buttons.iter().map(AsRef::as_ref).collect();
    if unique.len() < GAMEPAD_COMBO_MIN_BUTTONS {
        return Err(ComboError::TooShort);
    }
    if unique.len() > GAMEPAD_COMBO_MAX_BUTTONS {
        return Err(ComboError::TooLong);
    }
    Ok(())
}

/// A valid stored combo in display order, else Back + LS.
pub fn normalize_gamepad_combo(value: Option<&Value>) -> Vec<String> {
    let buttons: Option<Vec<&str>> = value
        .and_then(Value::as_array)
        .and_then(|items| items.iter().map(Value::as_str).collect());
    match buttons {
        Some(buttons) if validate_gamepad_combo(&buttons).is_ok() => GAMEPAD_BUTTONS
            .iter()
            .filter(|button| buttons.contains(button))
            .map(|button| button.to_string())
            .collect(),
        _ => DEFAULT_GAMEPAD_COMBO
            .iter()
            .map(|b| b.to_string())
            .collect(),
    }
}

/// The Settings tab refuses a draft that lists a button twice.
pub fn has_duplicates(buttons: &[String]) -> bool {
    buttons
        .iter()
        .enumerate()
        .any(|(i, button)| buttons[..i].contains(button))
}

/// The same buttons, in any order.
pub fn same_gamepad_combo(left: &[String], right: &[String]) -> bool {
    left.len() == right.len() && left.iter().all(|button| right.contains(button))
}

/// The screenshot settings, with defaults for what isn't set.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenshotPreferences {
    pub enabled: bool,
    pub hotkey: Hotkey,
    pub gamepad_enabled: bool,
    pub gamepad_combo: Vec<String>,
    pub capture_sound_enabled: bool,
    pub toast_enabled: bool,
    /// "PUBLIC" | "FRIENDS" | "PRIVATE"
    pub default_visibility: String,
    pub show_sensitive: bool,
    pub hide_community: bool,
}

fn flag(preferences: &Map<String, Value>, key: &str, default: bool) -> bool {
    preferences
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// Reads the screenshot settings from `userPreferences`.
pub fn resolve(preferences: &Map<String, Value>) -> ScreenshotPreferences {
    ScreenshotPreferences {
        enabled: flag(preferences, "screenshotsEnabled", true),
        hotkey: normalize_hotkey(preferences.get("screenshotHotkey")),
        gamepad_enabled: flag(preferences, "screenshotGamepadEnabled", true),
        gamepad_combo: normalize_gamepad_combo(preferences.get("screenshotGamepadCombo")),
        capture_sound_enabled: flag(preferences, "screenshotCaptureSoundEnabled", true),
        toast_enabled: flag(preferences, "screenshotToastEnabled", true),
        default_visibility: preferences
            .get("screenshotDefaultVisibility")
            .and_then(Value::as_str)
            .unwrap_or("PUBLIC")
            .to_string(),
        show_sensitive: flag(preferences, "showSensitiveScreenshots", false),
        hide_community: flag(preferences, "hideCommunityScreenshots", false),
    }
}

/// The first `max` UTF-16 code units of `value`, never splitting a surrogate
/// pair.
pub fn truncate_utf16(value: &str, max: usize) -> &str {
    let mut units = 0;
    for (index, character) in value.char_indices() {
        units += character.len_utf16();
        if units > max {
            return &value[..index];
        }
    }
    value
}

/// A description as typed: line breaks to one space, control characters
/// out, at most 200 UTF-16 units.
pub fn sanitize_description_input(value: &str) -> String {
    let mut collapsed = String::with_capacity(value.len());
    let mut in_break = false;
    for character in value.chars() {
        if matches!(character, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
            if !in_break {
                collapsed.push(' ');
            }
            in_break = true;
            continue;
        }
        in_break = false;
        collapsed.push(character);
    }
    let stripped: String = collapsed
        .chars()
        .filter(|c| {
            let code = *c as u32;
            code >= 32 && !(127..=159).contains(&code)
        })
        .collect();
    truncate_utf16(&stripped, DESCRIPTION_MAX_LENGTH).to_string()
}

/// A description to save: sanitized and trimmed, None when empty.
pub fn normalize_description(value: Option<&str>) -> Option<String> {
    let value = value.filter(|v| !v.is_empty())?;
    let normalized = sanitize_description_input(value).trim().to_string();
    (!normalized.is_empty()).then_some(normalized)
}

/// The upload tier: CLOUD with a cloud subscription, else STANDARD.
pub fn upload_quality(has_cloud_subscription: bool) -> &'static str {
    if has_cloud_subscription {
        "CLOUD"
    } else {
        "STANDARD"
    }
}

/// The toast key for an upload error code (`screenshots_capture` namespace).
pub fn upload_error_key(code: Option<&str>) -> &'static str {
    match code {
        Some("screenshots/limit-reached") => "error_limit_reached",
        Some("screenshots/blocked-limit-reached") => "error_upload_blocked",
        Some("screenshot_missing") => "error_missing_file",
        Some("screenshot_too_large") => "error_too_large",
        Some("screenshot_unreadable") => "error_unreadable",
        Some("feature/feature-not-enabled") => "error_feature_disabled",
        _ => "error_generic",
    }
}

/// Whether a retry can help: not for the limits or a missing, too large or
/// unreadable file.
pub fn is_upload_retryable(code: Option<&str>) -> bool {
    !matches!(
        code,
        Some(
            "screenshots/limit-reached"
                | "screenshots/blocked-limit-reached"
                | "screenshot_missing"
                | "screenshot_too_large"
                | "screenshot_unreadable"
        )
    )
}

/// The translation key for a moderation reason (`screenshots_moderation`
/// namespace).
pub fn moderation_reason_key(reason: Option<&str>) -> &'static str {
    match reason {
        Some("explicit_imagery") => "explicit_imagery",
        Some("hate_symbols") => "hate_symbols",
        Some("invalid_image") => "invalid_image",
        Some("moderation_failed") => "moderation_failed",
        Some("personal_information") => "personal_information",
        Some("real_world_gore") => "real_world_gore",
        _ => "generic",
    }
}
