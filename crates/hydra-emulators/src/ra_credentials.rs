//! RetroAchievements in the emulators' own settings: the connect token from
//! dorequest.php, stored under `retroachievements-emulator-account`, written
//! to each emulator's config (RetroArch's retroarch.cfg, PCSX2.ini /
//! secrets.ini, PPSSPP's ppsspp.ini and token file, Dolphin's
//! RetroAchievements.ini), plus the config value helpers.
//!
//! An emulator is signed in only when it has no account, or the same
//! account without a token; a running emulator is skipped.
//!
//! The token is kept with safeStorage (`hydra-safe-storage`) when the OS
//! can encrypt it, plain otherwise; records the Electron app encrypted are
//! read too when its key is found.
//!
//! `HYDRA_RA_EMULATOR_SYNC_DRY_RUN=1` logs each config it would write and
//! leaves the files alone.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{config, detect, known, paths};

const DOREQUEST_URL: &str = "https://retroachievements.org/dorequest.php";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq)]
pub struct Account {
    pub username: String,
    pub token: String,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("username", &self.username)
            .field("token", &"<redacted>")
            .finish()
    }
}

#[derive(Serialize, Deserialize)]
struct StoredAccount {
    username: String,
    token: String,
    encrypted: bool,
}

pub fn dry_run() -> bool {
    std::env::var_os("HYDRA_RA_EMULATOR_SYNC_DRY_RUN").is_some_and(|v| v == "1")
}

/// "Hydra/<version> (Windows|macOS|Linux)"
pub fn user_agent(app_version: &str) -> String {
    let platform = if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    };
    format!("Hydra/{app_version} ({platform})")
}

/// The login2 answer: `{ Success, User, Token }`.
fn parse_login(answer: &Value) -> Result<Account, String> {
    let ok = answer.get("Success").and_then(Value::as_bool) == Some(true);
    match (
        ok,
        answer.get("User").and_then(Value::as_str),
        answer.get("Token").and_then(Value::as_str),
    ) {
        (true, Some(user), Some(token)) => Ok(Account {
            username: user.to_string(),
            token: token.to_string(),
        }),
        _ => Err("RetroAchievements did not return a connect token".into()),
    }
}

/// Form encoding: `*-._` and alphanumerics kept, spaces as "+", every other
/// UTF-8 byte percent-encoded.
fn form_body(pairs: &[(&str, &str)]) -> String {
    let encode = |text: &str| {
        let mut out = String::new();
        for b in text.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                    out.push(b as char)
                }
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    };
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Signs in to RetroAchievements (r=login2) for the emulators' connect
/// token. The password goes only in this request's body.
pub fn request_connect_token(
    http: &reqwest::blocking::Client,
    username: &str,
    password: &str,
    app_version: &str,
) -> Result<Account, String> {
    let response = http
        .post(DOREQUEST_URL)
        .header("User-Agent", user_agent(app_version))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body(&[
            ("r", "login2"),
            ("u", username),
            ("p", password),
        ]))
        .timeout(LOGIN_TIMEOUT)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?;
    let answer: Value = response.json().map_err(|e| e.to_string())?;
    parse_login(&answer)
}

pub fn save_account(db: &Db, account: &Account) -> Result<(), String> {
    let (token, encrypted) = hydra_safe_storage::seal(&account.token).map_err(|e| e.to_string())?;
    db.put(
        keys::RETROACHIEVEMENTS_EMULATOR_ACCOUNT,
        &StoredAccount {
            username: account.username.clone(),
            token,
            encrypted,
        },
    )
    .map_err(|e| e.to_string())
}

/// The stored account, while the preferences still link the same
/// RetroAchievements user.
pub fn load_account(db: &Db) -> Option<Account> {
    let stored: StoredAccount = db.get(keys::RETROACHIEVEMENTS_EMULATOR_ACCOUNT)?;
    if stored.username.is_empty() || stored.token.is_empty() {
        return None;
    }
    let prefs: Value = db.get(keys::USER_PREFERENCES)?;
    let key_set = prefs
        .get("retroAchievementsWebApiKey")
        .and_then(Value::as_str)
        .is_some_and(|k| !k.is_empty());
    let same_user = prefs
        .get("retroAchievementsUsername")
        .and_then(Value::as_str)
        .is_some_and(|u| u.to_lowercase() == stored.username.to_lowercase());
    if !key_set || !same_user {
        return None;
    }
    let token = hydra_safe_storage::open(&stored.token, stored.encrypted)?;
    Some(Account {
        username: stored.username,
        token,
    })
}

pub fn delete_account(db: &Db) {
    let _ = db.delete(keys::RETROACHIEVEMENTS_EMULATOR_ACCOUNT);
}

/// A preference patch that clears the web API key forgets the emulator
/// account.
pub fn on_preferences_patched(db: &Db, patch: &serde_json::Map<String, Value>) {
    if let Some(key) = patch.get("retroAchievementsWebApiKey")
        && key.as_str().is_none_or(str::is_empty)
    {
        delete_account(db);
    }
}

// ---- config values -------------------------------------------------------

fn split_lines(content: &str) -> Vec<&str> {
    content
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

fn cfg_key_line(line: &str, key: &str) -> bool {
    line.find('=').is_some_and(|i| line[..i].trim() == key)
}

/// RetroArch's `key = "value"`.
pub fn get_cfg_value(content: &str, key: &str) -> Option<String> {
    let line = split_lines(content)
        .into_iter()
        .find(|l| cfg_key_line(l, key))?;
    let value = line[line.find('=')? + 1..].trim();
    let value = value.strip_prefix('"').unwrap_or(value);
    Some(value.strip_suffix('"').unwrap_or(value).to_string())
}

pub fn set_cfg_value(content: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = split_lines(content).into_iter().map(String::from).collect();
    if let Some(i) = lines.iter().position(|l| cfg_key_line(l, key)) {
        lines[i] = format!("{key} = \"{value}\"");
        return lines.join("\n");
    }
    format!("{}\n{key} = \"{value}\"\n", content.trim_end())
}

fn ini_section(lines: &[String], section: &str) -> Option<usize> {
    let wanted = format!("[{}]", section.to_lowercase());
    lines.iter().position(|l| l.trim().to_lowercase() == wanted)
}

fn ini_key(line: &str, key: &str) -> bool {
    line.find('=')
        .is_some_and(|i| line[..i].trim().to_lowercase() == key.to_lowercase())
}

pub fn set_ini_value(content: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = split_lines(content).into_iter().map(String::from).collect();
    let Some(start) = ini_section(&lines, section) else {
        return format!("{}\n\n[{section}]\n{key} = {value}\n", content.trim_end());
    };
    for i in start + 1..lines.len() {
        if lines[i].trim().starts_with('[') {
            lines.insert(i, format!("{key} = {value}"));
            return lines.join("\n");
        }
        if ini_key(&lines[i], key) {
            lines[i] = format!("{key} = {value}");
            return lines.join("\n");
        }
    }
    lines.push(format!("{key} = {value}"));
    lines.join("\n")
}

pub fn get_ini_line(content: &str, section: &str, key: &str) -> Option<String> {
    let lines: Vec<String> = split_lines(content).into_iter().map(String::from).collect();
    let start = ini_section(&lines, section)?;
    lines[start + 1..]
        .iter()
        .take_while(|l| !l.trim().starts_with('['))
        .find(|l| ini_key(l, key))
        .cloned()
}

/// The trimmed value, None when empty.
pub fn get_ini_value(content: &str, section: &str, key: &str) -> Option<String> {
    let line = get_ini_line(content, section, key)?;
    let value = line[line.find('=')? + 1..].trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn set_ini_values(content: &str, section: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(content.to_string(), |updated, (k, v)| {
        set_ini_value(&updated, section, k, v)
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountState {
    pub username: Option<String>,
    pub has_token: bool,
}

/// No account, or ours without a token.
pub fn should_write(state: &AccountState, username: &str) -> bool {
    match &state.username {
        None => true,
        Some(current) => current.to_lowercase() == username.to_lowercase() && !state.has_token,
    }
}

pub fn read_retroarch_account(content: &str) -> AccountState {
    AccountState {
        username: get_cfg_value(content, "cheevos_username").filter(|u| !u.is_empty()),
        has_token: get_cfg_value(content, "cheevos_token").is_some_and(|t| !t.is_empty()),
    }
}

pub fn write_retroarch_account(content: &str, username: &str, token: &str) -> String {
    let content = set_cfg_value(content, "cheevos_username", username);
    let content = set_cfg_value(&content, "cheevos_token", token);
    set_cfg_value(&content, "cheevos_password", "")
}

const ACHIEVEMENTS: &str = "Achievements";

pub fn read_pcsx2_account(content: &str, secrets: Option<&str>) -> AccountState {
    AccountState {
        username: get_ini_value(content, ACHIEVEMENTS, "Username"),
        has_token: get_ini_value(content, ACHIEVEMENTS, "Token").is_some()
            || secrets.is_some_and(|s| get_ini_value(s, ACHIEVEMENTS, "Token").is_some()),
    }
}

pub fn write_pcsx2_account(content: &str, username: &str, login_timestamp: i64) -> String {
    set_ini_values(
        content,
        ACHIEVEMENTS,
        &[
            ("Username", username),
            ("LoginTimestamp", &login_timestamp.to_string()),
        ],
    )
}

pub fn write_pcsx2_token(content: &str, token: &str) -> String {
    set_ini_value(content, ACHIEVEMENTS, "Token", token)
}

pub fn read_ppsspp_username(content: &str) -> Option<String> {
    get_ini_value(content, ACHIEVEMENTS, "AchievementsUserName")
}

pub fn write_ppsspp_username(content: &str, username: &str) -> String {
    set_ini_value(content, ACHIEVEMENTS, "AchievementsUserName", username)
}

pub fn read_dolphin_account(content: &str) -> AccountState {
    AccountState {
        username: get_ini_value(content, ACHIEVEMENTS, "Username"),
        has_token: get_ini_value(content, ACHIEVEMENTS, "ApiToken").is_some(),
    }
}

pub fn write_dolphin_account(content: &str, username: &str, token: &str) -> String {
    set_ini_values(
        content,
        ACHIEVEMENTS,
        &[("Username", username), ("ApiToken", token)],
    )
}

// ---- where the configs live ----------------------------------------------

fn home() -> PathBuf {
    paths::home()
}

fn exe_dir(executable: &str) -> PathBuf {
    Path::new(executable)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

pub fn ppsspp_config_candidates(executable: &str) -> Vec<PathBuf> {
    let dir = exe_dir(executable);
    let mut out = vec![
        dir.join("memstick")
            .join("PSP")
            .join("SYSTEM")
            .join("ppsspp.ini"),
        dir.join("PSP").join("SYSTEM").join("ppsspp.ini"),
    ];
    let home = home();
    if cfg!(windows) {
        out.extend(paths::windows_documents_dirs().into_iter().map(|d| {
            d.join("PPSSPP")
                .join("PSP")
                .join("SYSTEM")
                .join("ppsspp.ini")
        }));
        return out;
    }
    if cfg!(target_os = "macos") {
        out.push(home.join(".config/ppsspp/PSP/SYSTEM/ppsspp.ini"));
        out.push(home.join("Library/Application Support/PPSSPP/PSP/SYSTEM/ppsspp.ini"));
        return out;
    }
    let flatpak = home.join(".var/app/org.ppsspp.PPSSPP/config/ppsspp/PSP/SYSTEM/ppsspp.ini");
    let standard = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
        .join("ppsspp/PSP/SYSTEM/ppsspp.ini");
    if executable.contains("org.ppsspp.PPSSPP") {
        out.extend([flatpak, standard]);
    } else {
        out.extend([standard, flatpak]);
    }
    out
}

pub fn dolphin_user_directory_candidates(executable: &str) -> Vec<PathBuf> {
    let dir = exe_dir(executable);
    let home = home();
    let mut out = Vec::new();
    if dir.join("portable.txt").exists() {
        out.push(dir.join(if cfg!(target_os = "linux") {
            "user"
        } else {
            "User"
        }));
    }
    if cfg!(windows) {
        out.push(paths::app_data().join("Dolphin Emulator"));
    } else if cfg!(target_os = "macos") {
        out.push(home.join("Library/Application Support/Dolphin"));
    } else {
        if let Some(user) = std::env::var_os("DOLPHIN_EMU_USERPATH").filter(|v| !v.is_empty()) {
            out.push(PathBuf::from(user));
        }
        if executable.contains("org.DolphinEmu.dolphin-emu") {
            out.push(home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu"));
        }
        out.push(home.join(".dolphin-emu"));
        out.push(
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local").join("share"))
                .join("dolphin-emu"),
        );
    }
    let mut seen = Vec::new();
    out.retain(|p| {
        let new = !seen.contains(p);
        seen.push(p.clone());
        new
    });
    out
}

fn dolphin_config_directory_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    let user_config: Vec<PathBuf> = dolphin_user_directory_candidates(executable.unwrap_or(""))
        .into_iter()
        .filter(|p| p.is_absolute())
        .map(|d| d.join("Config"))
        .collect();
    if !cfg!(target_os = "linux") {
        return user_config;
    }
    let home = home();
    let flatpak = home.join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu");
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("dolphin-emu");
    if executable.is_some_and(|e| e.contains("org.DolphinEmu.dolphin-emu")) {
        std::iter::once(flatpak).chain(user_config).collect()
    } else {
        user_config.into_iter().chain([xdg, flatpak]).collect()
    }
}

/// RetroAchievements.ini beside the first Dolphin.ini.
fn resolve_dolphin_config(executable: Option<&str>) -> Option<PathBuf> {
    dolphin_config_directory_candidates(executable)
        .into_iter()
        .find(|d| d.join("Dolphin.ini").exists())
        .map(|d| d.join("RetroAchievements.ini"))
}

fn retroarch_config_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = paths::retroarch_config_candidates(executable.unwrap_or(""))
        .into_iter()
        .filter(|p| p.is_absolute())
        .collect();
    if executable.is_none() && cfg!(target_os = "linux") {
        out.push(home().join(".var/app/org.libretro.RetroArch/config/retroarch/retroarch.cfg"));
    }
    out
}

fn ppsspp_candidates(executable: Option<&str>) -> Vec<PathBuf> {
    ppsspp_config_candidates(executable.unwrap_or(""))
        .into_iter()
        .filter(|p| p.is_absolute())
        .collect()
}

// ---- the sign-in -----------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emulator {
    RetroArch,
    Pcsx2,
    Ppsspp,
    Dolphin,
}

const EMULATORS: [Emulator; 4] = [
    Emulator::RetroArch,
    Emulator::Pcsx2,
    Emulator::Ppsspp,
    Emulator::Dolphin,
];

impl Emulator {
    fn name(self) -> &'static str {
        match self {
            Emulator::RetroArch => "retroarch",
            Emulator::Pcsx2 => "pcsx2",
            Emulator::Ppsspp => "ppsspp",
            Emulator::Dolphin => "dolphin",
        }
    }

    fn from_binary(binary: &str) -> Option<Emulator> {
        match binary {
            "pcsx2" => Some(Emulator::Pcsx2),
            "ppsspp" => Some(Emulator::Ppsspp),
            "dolphin" => Some(Emulator::Dolphin),
            _ => None,
        }
    }

    /// ps1 / ps3 / ps4 none, RetroArch for the RetroArch platforms.
    pub fn for_system(system: &str) -> Option<Emulator> {
        match system {
            "ps1" | "ps3" | "ps4" => None,
            "ps2" => Some(Emulator::Pcsx2),
            "psp" => Some(Emulator::Ppsspp),
            "dolphin" => Some(Emulator::Dolphin),
            _ => Some(Emulator::RetroArch),
        }
    }

    fn process_names(self) -> Vec<String> {
        let system = match self {
            Emulator::RetroArch => {
                return vec!["retroarch.exe".into(), "retroarch".into()];
            }
            Emulator::Pcsx2 => "ps2",
            Emulator::Ppsspp => "psp",
            Emulator::Dolphin => "dolphin",
        };
        known::known_binary(system)
            .map(|b| {
                b.windows_names
                    .iter()
                    .chain(b.linux_names)
                    .map(|n| n.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn read_text_or_empty(path: &Path) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

fn write_file(path: &Path, text: &str, private: bool) -> std::io::Result<()> {
    if dry_run() {
        log::info!("[ra-emulators] dry run: skipped writing {}", path.display());
        return Ok(());
    }
    fs::write(path, text)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    let _ = private;
    Ok(())
}

fn write_if_changed(
    path: &Path,
    original: &str,
    updated: &str,
    private: bool,
) -> std::io::Result<()> {
    if updated == original {
        return Ok(());
    }
    write_file(path, updated, private)
}

fn unix_timestamp() -> i64 {
    (config::now_ms() / 1000.0).floor() as i64
}

/// The handlers: the config written, None when there was nothing to do.
fn apply(
    emulator: Emulator,
    executable: Option<&str>,
    account: &Account,
) -> std::io::Result<Option<PathBuf>> {
    match emulator {
        Emulator::RetroArch => {
            let Some(path) = paths::find_existing(&retroarch_config_candidates(executable)) else {
                return Ok(None);
            };
            let Some(content) = read_text(&path) else {
                return Ok(None);
            };
            if !should_write(&read_retroarch_account(&content), &account.username) {
                return Ok(None);
            }
            let updated = write_retroarch_account(&content, &account.username, &account.token);
            write_if_changed(&path, &content, &updated, false)?;
            Ok(Some(path))
        }
        Emulator::Pcsx2 => {
            let Some(path) = paths::find_existing(&paths::pcsx2_config_candidates(executable))
            else {
                return Ok(None);
            };
            let Some(content) = read_text(&path) else {
                return Ok(None);
            };
            let secrets_path = path.with_file_name("secrets.ini");
            let secrets = read_text(&secrets_path);
            if !should_write(
                &read_pcsx2_account(&content, secrets.as_deref()),
                &account.username,
            ) {
                return Ok(None);
            }
            match secrets {
                None => {
                    let updated = write_pcsx2_token(
                        &write_pcsx2_account(&content, &account.username, unix_timestamp()),
                        &account.token,
                    );
                    write_if_changed(&path, &content, &updated, false)?;
                }
                Some(secrets) => {
                    let updated_secrets = write_pcsx2_token(&secrets, &account.token);
                    write_if_changed(&secrets_path, &secrets, &updated_secrets, false)?;
                    let updated =
                        write_pcsx2_account(&content, &account.username, unix_timestamp());
                    if let Err(e) = write_if_changed(&path, &content, &updated, false) {
                        let _ = write_if_changed(&secrets_path, &updated_secrets, &secrets, false);
                        return Err(e);
                    }
                }
            }
            Ok(Some(path))
        }
        Emulator::Ppsspp => {
            let Some(path) = paths::find_existing(&ppsspp_candidates(executable)) else {
                return Ok(None);
            };
            let Some(content) = read_text(&path) else {
                return Ok(None);
            };
            let token_path = path.with_file_name("ppsspp_retroachievements.dat");
            let Some(existing) = read_text_or_empty(&token_path) else {
                return Ok(None);
            };
            let state = AccountState {
                username: read_ppsspp_username(&content),
                has_token: !existing.is_empty(),
            };
            if !should_write(&state, &account.username) {
                return Ok(None);
            }
            write_file(&token_path, &account.token, true)?;
            let updated = write_ppsspp_username(&content, &account.username);
            if let Err(e) = write_if_changed(&path, &content, &updated, false) {
                if !dry_run() {
                    let _ = fs::remove_file(&token_path);
                }
                return Err(e);
            }
            Ok(Some(path))
        }
        Emulator::Dolphin => {
            let Some(path) = resolve_dolphin_config(executable) else {
                return Ok(None);
            };
            let Some(content) = read_text_or_empty(&path) else {
                return Ok(None);
            };
            if !should_write(&read_dolphin_account(&content), &account.username) {
                return Ok(None);
            }
            let updated = write_dolphin_account(&content, &account.username, &account.token);
            write_if_changed(&path, &content, &updated, true)?;
            Ok(Some(path))
        }
    }
}

/// A macOS app bundle's executable.
fn resolve_target(executable: &str) -> String {
    let normalized = executable.to_string();
    match detect::find_mac_app_bundle_root(&normalized) {
        Some(bundle) => detect::resolve_mac_app_bundle_executable(&bundle).unwrap_or(normalized),
        None => normalized,
    }
}

/// The RetroAchievements user an emulator is signed in as (DuckStation's
/// `[Cheevos] Username` for PS1).
pub fn signed_in_username(system: &str, executable: Option<&str>) -> Option<String> {
    let resolved = executable.map(resolve_target);
    let executable = resolved.as_deref();
    if system == "ps1" {
        let portable = executable.map(|e| exe_dir(e).join("settings.ini"));
        let path = portable
            .filter(|p| p.exists())
            .or_else(|| paths::find_existing(&paths::duckstation_config_candidates()))?;
        return get_ini_value(&read_text(&path)?, "Cheevos", "Username");
    }
    match Emulator::for_system(system)? {
        Emulator::RetroArch => {
            let path = paths::find_existing(&retroarch_config_candidates(executable))?;
            read_retroarch_account(&read_text(&path)?).username
        }
        Emulator::Pcsx2 => {
            let path = paths::find_existing(&paths::pcsx2_config_candidates(executable))?;
            read_pcsx2_account(&read_text(&path)?, None).username
        }
        Emulator::Ppsspp => {
            let path = paths::find_existing(&ppsspp_candidates(executable))?;
            read_ppsspp_username(&read_text(&path)?)
        }
        Emulator::Dolphin => {
            read_dolphin_account(&read_text(&resolve_dolphin_config(executable)?)?).username
        }
    }
}

/// Each emulator with its executable (the first system with one;
/// RetroArch's own).
fn targets(db: &Db) -> Vec<(Emulator, Option<String>)> {
    let mut found: Vec<(Emulator, Option<String>)> = EMULATORS.iter().map(|e| (*e, None)).collect();
    for config in config::get_all_emulator_configs(db).into_values() {
        let (Some(emulator), Some(exe)) = (
            Emulator::from_binary(&config.binary),
            config.executable_path.filter(|p| !p.is_empty()),
        ) else {
            continue;
        };
        if let Some(slot) = found
            .iter_mut()
            .find(|(e, p)| *e == emulator && p.is_none())
        {
            slot.1 = Some(exe);
        }
    }
    if let Some(exe) = config::get_retroarch_config(db)
        .executable_path
        .filter(|p| !p.is_empty())
        && let Some(slot) = found.iter_mut().find(|(e, _)| *e == Emulator::RetroArch)
    {
        slot.1 = Some(exe);
    }
    found
        .into_iter()
        .map(|(e, exe)| (e, exe.map(|p| resolve_target(&p))))
        .collect()
}

fn normalize_process_path(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

/// The executable's path, or one of its process names.
fn is_running(
    processes: &[hydra_launch::processes::ProcessInfo],
    emulator: Emulator,
    executable: Option<&str>,
) -> bool {
    let exe = executable.map(normalize_process_path);
    let mut names: Vec<String> = emulator
        .process_names()
        .into_iter()
        .map(|n| n.to_lowercase())
        .collect();
    if let Some(name) = executable
        .and_then(|e| Path::new(e).file_name())
        .map(|n| n.to_string_lossy().to_lowercase())
    {
        names.push(name);
    }
    processes.iter().any(|p| {
        exe.as_deref()
            .is_some_and(|exe| p.exe.as_deref().map(normalize_process_path).as_deref() == Some(exe))
            || names.contains(&p.name.to_lowercase())
    })
}

static QUEUE: Mutex<()> = Mutex::new(());

/// What a sync covers: every emulator, one, or (`None`: a system with no
/// credential emulator) nothing.
#[derive(Clone, Copy, Debug)]
pub enum Only {
    All,
    One(Emulator),
    Nothing,
}

impl Only {
    /// [`Emulator::for_system`] as the sync's argument.
    pub fn for_system(system: &str) -> Only {
        Emulator::for_system(system).map_or(Only::Nothing, Only::One)
    }
}

/// Signs the emulators (all, or one) into the linked account, one sync at
/// a time. Blocking: run it on a worker.
pub fn sync(db: &Db, only: Only) {
    let _turn = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(only, Only::Nothing) {
        return;
    }
    let Some(account) = load_account(db) else {
        return;
    };
    let targets: Vec<_> = targets(db)
        .into_iter()
        .filter(|(e, _)| match only {
            Only::One(one) => *e == one,
            _ => true,
        })
        .collect();
    if targets.is_empty() {
        return;
    }
    let processes = hydra_launch::processes::list();
    for (emulator, executable) in targets {
        if is_running(&processes, emulator, executable.as_deref()) {
            log::info!(
                "Skipped RetroAchievements sign-in for a running emulator: {}",
                emulator.name()
            );
            continue;
        }
        match apply(emulator, executable.as_deref(), &account) {
            Ok(Some(path)) => log::info!(
                "Signed emulator into RetroAchievements: {} ({})",
                emulator.name(),
                path.display()
            ),
            Ok(None) => {}
            Err(e) => log::error!(
                "Failed to sign emulator into RetroAchievements: {}: {e}",
                emulator.name()
            ),
        }
    }
}

/// The connect token, stored, then every emulator signed in. Blocking: run
/// it on a worker.
pub fn link(
    db: &Db,
    http: &reqwest::blocking::Client,
    username: &str,
    password: &str,
    app_version: &str,
) -> bool {
    match request_connect_token(http, username, password, app_version) {
        Ok(account) => {
            if let Err(e) = save_account(db, &account) {
                log::error!("Failed to save the RetroAchievements emulator account: {e}");
                return false;
            }
            sync(db, Only::All);
            true
        }
        Err(e) => {
            log::error!("Failed to link RetroAchievements account to emulators: {e}");
            false
        }
    }
}
