use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::achievement_formats::split_trailing_number;
use crate::achievement_game_files::collect_emulator_directories;

const LOG: &str = "achievements";
const SCHEMA_FILE_NAME: &str = "achievements_schema.json";
const LOADERS: [(&str, &[&str]); 8] = [
    ("upc_r2_loader.dll", &["upc_r2.ini"]),
    ("upc_r2_loader64.dll", &["upc_r2.ini"]),
    ("uplay_r2_loader.dll", &["uplay_r2.ini", "upc_r2.ini"]),
    ("uplay_r2_loader64.dll", &["uplay_r2.ini", "upc_r2.ini"]),
    ("upc_r1_loader.dll", &["upc_r1.ini"]),
    ("upc_r1_loader64.dll", &["upc_r1.ini"]),
    ("uplay_r1_loader.dll", &["uplay_r1.ini", "upc_r1.ini"]),
    ("uplay_r1_loader64.dll", &["uplay_r1.ini", "upc_r1.ini"]),
];

fn find_case_insensitive(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| {
            e.file_name().to_string_lossy().eq_ignore_ascii_case(name)
                && e.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
}

pub fn find_inis(executable: &Path) -> Vec<PathBuf> {
    let mut inis: Vec<PathBuf> = Vec::new();
    for dir in collect_emulator_directories(executable) {
        for (loader, names) in LOADERS {
            if find_case_insensitive(&dir, loader).is_none() {
                continue;
            }
            for name in names {
                if let Some(ini) = find_case_insensitive(&dir, name)
                    && !inis.contains(&ini)
                {
                    inis.push(ini);
                }
            }
        }
    }
    inis
}

pub struct Schema {
    pub prefix: String,
    pub entries: Map<String, Value>,
}

pub fn build_schema(definitions: &[Value]) -> Option<Schema> {
    let text = |d: &Value, key: &str| {
        d.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut by_prefix: BTreeMap<String, Vec<(u64, &Value)>> = BTreeMap::new();
    for definition in definitions {
        let name = text(definition, "name");
        if let Some((prefix, id)) = split_trailing_number(&name) {
            by_prefix
                .entry(prefix.to_string())
                .or_default()
                .push((id, definition));
        }
    }
    let (prefix, mut rows) = by_prefix.into_iter().max_by_key(|(_, rows)| rows.len())?;
    rows.sort_by_key(|(id, _)| *id);
    let mut entries = Map::new();
    for (id, definition) in rows {
        entries.insert(
            format!("{prefix}{id}"),
            json!({
                "earned": 0,
                "description": text(definition, "description"),
                "displayName": text(definition, "displayName"),
            }),
        );
    }
    Some(Schema { prefix, entries })
}

struct IniText {
    utf16: bool,
    bom: bool,
    newline: &'static str,
    lines: Vec<String>,
    trailing_newline: bool,
}

fn read_ini(path: &Path) -> std::io::Result<IniText> {
    let bytes = std::fs::read(path)?;
    let (utf16, bom, text) = if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        (true, true, String::from_utf16_lossy(&units))
    } else if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        (false, true, String::from_utf8_lossy(rest).into_owned())
    } else {
        (false, false, String::from_utf8_lossy(&bytes).into_owned())
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_newline = text.ends_with('\n');
    let lines = text
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    Ok(IniText {
        utf16,
        bom,
        newline,
        lines,
        trailing_newline,
    })
}

fn write_ini(path: &Path, ini: &IniText) -> std::io::Result<()> {
    let mut text = ini.lines.join(ini.newline);
    if ini.trailing_newline {
        text.push_str(ini.newline);
    }
    let bytes: Vec<u8> = if ini.utf16 {
        let mut out = vec![0xff, 0xfe];
        out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        out
    } else if ini.bom {
        let mut out = vec![0xef, 0xbb, 0xbf];
        out.extend(text.into_bytes());
        out
    } else {
        text.into_bytes()
    };
    let temporary = path.with_extension("ini.hydra-tmp");
    std::fs::write(&temporary, bytes)?;
    std::fs::rename(&temporary, path)
}

fn section_of(line: &str) -> Option<String> {
    let trimmed = line.trim();
    (trimmed.starts_with('[') && trimmed.ends_with(']'))
        .then(|| trimmed[1..trimmed.len() - 1].trim().to_ascii_lowercase())
}

fn key_of(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if trimmed.starts_with(';') || trimmed.starts_with('#') {
        return None;
    }
    let (key, _) = trimmed.split_once('=')?;
    Some(key.trim().to_ascii_lowercase())
}

fn set_settings(ini: &mut IniText, values: &[(&str, String)]) -> bool {
    let start = ini
        .lines
        .iter()
        .position(|l| section_of(l).as_deref() == Some("settings"));
    let start = match start {
        Some(index) => index,
        None => {
            ini.lines.insert(0, "[Settings]".to_string());
            0
        }
    };
    let mut changed = false;
    for (key, value) in values {
        let end = ini.lines[start + 1..]
            .iter()
            .position(|l| section_of(l).is_some())
            .map_or(ini.lines.len(), |i| start + 1 + i);
        let wanted = format!("{key} = {value}");
        let existing = (start + 1..end)
            .find(|&i| key_of(&ini.lines[i]).as_deref() == Some(&key.to_ascii_lowercase()));
        match existing {
            Some(index) => {
                let current = ini.lines[index]
                    .split_once('=')
                    .map(|(_, v)| v.trim().to_string())
                    .unwrap_or_default();
                if current != *value {
                    ini.lines[index] = wanted;
                    changed = true;
                }
            }
            None => {
                let mut insert_at = end;
                while insert_at > start + 1 && ini.lines[insert_at - 1].trim().is_empty() {
                    insert_at -= 1;
                }
                ini.lines.insert(insert_at, wanted);
                changed = true;
            }
        }
    }
    changed
}

fn backup(path: &Path) {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".hydra-backup");
    let backup = path.with_file_name(name);
    if !backup.exists()
        && let Err(error) = std::fs::copy(path, &backup)
    {
        log::warn!(target: LOG, "Could not back up {}: {error}", path.display());
    }
}

pub struct SavePath {
    pub ini_value: String,
    pub directory: PathBuf,
}

pub fn achievement_save_path(
    app_data: &Path,
    wine_user: Option<&str>,
    object_id: &str,
) -> SavePath {
    let directory = app_data.join("GSE Saves").join(object_id);
    let ini_value = match wine_user {
        Some(user) => format!("C:\\users\\{user}\\AppData\\Roaming\\GSE Saves\\{object_id}"),
        None => directory.to_string_lossy().into_owned(),
    };
    SavePath {
        ini_value,
        directory,
    }
}

pub fn configure(
    executable: &Path,
    save_path: &SavePath,
    fetch: impl FnOnce() -> Result<Vec<Value>, String>,
) -> usize {
    let inis = find_inis(executable);
    if inis.is_empty() {
        return 0;
    }
    let definitions = match fetch() {
        Ok(definitions) => definitions,
        Err(error) => {
            log::warn!(target: LOG, "Uplay setup: no achievement data: {error}");
            return 0;
        }
    };
    let Some(schema) = build_schema(&definitions) else {
        log::info!(target: LOG, "Uplay setup: achievement names carry no numeric ids, skipping");
        return 0;
    };
    let schema_text = serde_json::to_string_pretty(&Value::Object(schema.entries))
        .unwrap_or_else(|_| "{}".into());
    let mut configured = 0;
    for ini_path in inis {
        let Some(dir) = ini_path.parent() else {
            continue;
        };
        let result = (|| -> std::io::Result<()> {
            let schema_path = dir.join(SCHEMA_FILE_NAME);
            if std::fs::read_to_string(&schema_path).ok().as_deref() != Some(schema_text.as_str()) {
                if schema_path.exists() {
                    backup(&schema_path);
                }
                std::fs::write(&schema_path, &schema_text)?;
            }
            let mut ini = read_ini(&ini_path)?;
            let changed = set_settings(
                &mut ini,
                &[
                    ("Achievements", "1".to_string()),
                    ("AchKeyPrefix", schema.prefix.clone()),
                    ("AchSaveType", "1".to_string()),
                    ("AchSavePath", save_path.ini_value.clone()),
                ],
            );
            if changed {
                backup(&ini_path);
                write_ini(&ini_path, &ini)?;
            }
            std::fs::create_dir_all(&save_path.directory).ok();
            Ok(())
        })();
        match result {
            Ok(()) => {
                configured += 1;
                log::info!(target: LOG, "Uplay setup: configured {}", ini_path.display());
            }
            Err(error) => {
                log::error!(target: LOG, "Uplay setup failed for {}: {error}", ini_path.display())
            }
        }
    }
    configured
}
