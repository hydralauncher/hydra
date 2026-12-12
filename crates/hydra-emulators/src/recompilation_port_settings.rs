//! The `key=value` INI files some PS4 ports keep their settings in (the game
//! folder for a `.ini` config, fixed values such as CTR's `cloud_sync=0`) and
//! the online name a port plays under.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use unicode_normalization::UnicodeNormalization;

use crate::recompilation::OnlineMeta;

/// A `key=value` line: the key, trimmed, and the raw value; comments (`#`,
/// `;`) and lines without `=` are none.
fn parse_ini_line(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let equals = line.find('=')?;
    let key = line[..equals].trim_end();
    let first = key.chars().next()?;
    if matches!(first, '#' | ';') {
        return None;
    }
    Some((key, &line[equals + 1..]))
}

/// The lines of an INI file, split at LF or CRLF.
fn lines(contents: &str) -> impl Iterator<Item = &str> {
    contents
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// The first line with this key, its value trimmed.
pub fn read_ini_value(contents: &str, key: &str) -> Option<String> {
    lines(contents)
        .filter_map(parse_ini_line)
        .find(|(k, _)| *k == key)
        .map(|(_, value)| value.trim().to_string())
}

/// Each key's first line set, missing keys appended; the file's own line
/// ending kept, one at the end.
pub fn set_ini_values(contents: &str, values: &BTreeMap<String, String>) -> String {
    let newline = if contents.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut pending: Vec<(&String, &String)> = values.iter().collect();
    let mut lines: Vec<&str> = if contents.is_empty() {
        Vec::new()
    } else {
        lines(contents).collect()
    };
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let mut updated: Vec<String> = lines
        .into_iter()
        .map(|line| {
            let Some((key, _)) = parse_ini_line(line) else {
                return line.to_string();
            };
            match pending.iter().position(|(k, _)| k.as_str() == key) {
                Some(at) => {
                    let (key, value) = pending.remove(at);
                    format!("{key}={value}")
                }
                None => line.to_string(),
            }
        })
        .collect();
    updated.extend(
        pending
            .into_iter()
            .map(|(key, value)| format!("{key}={value}")),
    );
    updated.join(newline) + newline
}

/// Bytes that aren't UTF-8 become U+FFFD, so every line is kept; an
/// unreadable file is none.
pub(crate) fn read_utf8(file: &Path) -> Option<String> {
    fs::read(file)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Written only when something changed.
pub fn write_ini_values(file: &Path, values: &BTreeMap<String, String>) -> std::io::Result<()> {
    let contents = read_utf8(file).unwrap_or_default();
    let updated = set_ini_values(&contents, values);
    if updated == contents {
        return Ok(());
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(file, updated)
}

const NAME_MIN_LENGTH: usize = 3;
const NAME_MAX_LENGTH: usize = 16;

fn is_name_character(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// 3 to 16 of `[A-Za-z0-9_-]`, not a name the port refuses.
pub fn is_valid_port_name(name: &str, reserved: &[String]) -> bool {
    (NAME_MIN_LENGTH..=NAME_MAX_LENGTH).contains(&name.len())
        && name.chars().all(is_name_character)
        && !reserved.contains(&name.to_lowercase())
}

/// The display name without accents (NFD, the marks dropped) or other
/// characters, cut to 16; None when that isn't a valid name.
pub fn to_port_name(display_name: &str, reserved: &[String]) -> Option<String> {
    let name: String = display_name
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .filter(|c| is_name_character(*c))
        .take(NAME_MAX_LENGTH)
        .collect();
    is_valid_port_name(&name, reserved).then_some(name)
}

/// Signed out, the port starts offline; signed in, it goes online under the
/// name the player set in the port, else the Hydra account's (offline when
/// that can't be a port name).
pub fn online_launch_env(
    online: &OnlineMeta,
    resolve_path: impl Fn(&str) -> std::path::PathBuf,
    display_name: Option<&str>,
) -> BTreeMap<String, String> {
    let offline = BTreeMap::from([(online.enabled_env.clone(), "0".to_string())]);
    let Some(display_name) = display_name else {
        return offline;
    };
    let contents = online
        .name_config
        .file
        .pick()
        .and_then(|template| read_utf8(&resolve_path(template)))
        .unwrap_or_default();
    let own_name = online
        .name_config
        .keys
        .iter()
        .filter_map(|key| read_ini_value(&contents, key))
        .find(|value| !value.is_empty());
    if own_name.is_some_and(|name| is_valid_port_name(&name, &online.reserved_names)) {
        return BTreeMap::from([(online.enabled_env.clone(), "1".to_string())]);
    }
    match to_port_name(display_name, &online.reserved_names) {
        Some(name) => BTreeMap::from([
            (online.enabled_env.clone(), "1".to_string()),
            (online.name_env.clone(), name),
        ]),
        None => offline,
    }
}
