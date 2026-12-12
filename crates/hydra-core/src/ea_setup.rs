use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::achievement_game_files::collect_emulator_directories;

const LOG: &str = "achievements";
const CONFIG_FILE_NAME: &str = "anadius.cfg";
const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const ACHIEVEMENTS_KEY: &str = "Achievements";
const SET_KEY: &str = "AchievementsSet";
const NAMES_KEY: &str = "AchievementNames";
const APP_ID_KEY: &str = "SteamAppId";
const PREFIX_KEY: &str = "SteamIdPrefix";
const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

#[derive(Clone, Debug, PartialEq)]
enum Vdf {
    Text(String),
    Block(Vec<(String, Vdf)>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Text(usize, usize),
    Open(usize),
    Close(usize),
}

fn tokens(text: &str) -> Option<Vec<Token>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            }
            b'"' => {
                let start = at;
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    if bytes[at] == b'\\' {
                        at += 1;
                    }
                    at += 1;
                }
                if at >= bytes.len() {
                    return None;
                }
                at += 1;
                out.push(Token::Text(start, at));
            }
            b'{' => {
                out.push(Token::Open(at));
                at += 1;
            }
            b'}' => {
                out.push(Token::Close(at));
                at += 1;
            }
            byte if byte.is_ascii_whitespace() => at += 1,
            _ => {
                let start = at;
                while at < bytes.len()
                    && !bytes[at].is_ascii_whitespace()
                    && !matches!(bytes[at], b'{' | b'}' | b'"')
                {
                    at += 1;
                }
                out.push(Token::Text(start, at));
            }
        }
    }
    Some(out)
}

fn unquote(text: &str, start: usize, end: usize) -> String {
    let raw = &text[start..end];
    let inner = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn quote(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t");
    format!("\"{escaped}\"")
}

fn parse_entries(text: &str, tokens: &[Token], at: &mut usize) -> Option<Vec<(String, Vdf)>> {
    let mut entries = Vec::new();
    while let Some(token) = tokens.get(*at) {
        match *token {
            Token::Close(_) => return Some(entries),
            Token::Open(_) => return None,
            Token::Text(start, end) => {
                let key = unquote(text, start, end);
                *at += 1;
                match *tokens.get(*at)? {
                    Token::Text(start, end) => {
                        entries.push((key, Vdf::Text(unquote(text, start, end))));
                        *at += 1;
                    }
                    Token::Open(_) => {
                        *at += 1;
                        let inner = parse_entries(text, tokens, at)?;
                        if !matches!(tokens.get(*at), Some(Token::Close(_))) {
                            return None;
                        }
                        *at += 1;
                        entries.push((key, Vdf::Block(inner)));
                    }
                    Token::Close(_) => return None,
                }
            }
        }
    }
    Some(entries)
}

struct Located {
    line_start: usize,
    end: usize,
    indent: String,
    entries: Vec<(String, Vdf)>,
}

fn locate_achievements(text: &str) -> Option<Located> {
    let tokens = tokens(text)?;
    let mut depth = 0usize;
    let mut index = 0;
    while index < tokens.len() {
        match tokens[index] {
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth = depth.checked_sub(1)?,
            Token::Text(start, end) => {
                if depth == 1
                    && unquote(text, start, end) == ACHIEVEMENTS_KEY
                    && matches!(tokens.get(index + 1), Some(Token::Open(_)))
                {
                    let mut at = index + 2;
                    let entries = parse_entries(text, &tokens, &mut at)?;
                    let Some(Token::Close(close)) = tokens.get(at) else {
                        return None;
                    };
                    let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
                    let indent = text[line_start..start].to_string();
                    if !indent.chars().all(|c| c == ' ' || c == '\t') {
                        return None;
                    }
                    return Some(Located {
                        line_start,
                        end: close + 1,
                        indent,
                        entries,
                    });
                }
                if matches!(tokens.get(index + 1), Some(Token::Text(..))) {
                    index += 1;
                }
            }
        }
        index += 1;
    }
    None
}

fn render(key: &str, value: &Vdf, indent: &str, unit: &str, newline: &str, out: &mut String) {
    match value {
        Vdf::Text(text) => {
            out.push_str(&format!(
                "{indent}{}\t\t{}{newline}",
                quote(key),
                quote(text)
            ));
        }
        Vdf::Block(entries) => {
            out.push_str(&format!(
                "{indent}{}{newline}{indent}{{{newline}",
                quote(key)
            ));
            let inner = format!("{indent}{unit}");
            for (k, v) in entries {
                render(k, v, &inner, unit, newline, out);
            }
            out.push_str(&format!("{indent}}}"));
            out.push_str(newline);
        }
    }
}

fn text_of<'a>(entries: &'a [(String, Vdf)], key: &str) -> Option<&'a str> {
    entries.iter().find_map(|(k, v)| match v {
        Vdf::Text(text) if k.eq_ignore_ascii_case(key) => Some(text.as_str()),
        _ => None,
    })
}

fn block_of<'a>(entries: &'a [(String, Vdf)], key: &str) -> Option<&'a [(String, Vdf)]> {
    entries.iter().find_map(|(k, v)| match v {
        Vdf::Block(inner) if k.eq_ignore_ascii_case(key) => Some(inner.as_slice()),
        _ => None,
    })
}

fn longest_common_prefix(names: &[&str]) -> String {
    let Some(first) = names.first() else {
        return String::new();
    };
    let mut length = first.len();
    for name in &names[1..] {
        length = first
            .char_indices()
            .zip(name.chars())
            .take_while(|((_, a), b)| a == b)
            .last()
            .map_or(0, |((i, a), _)| i + a.len_utf8())
            .min(length);
    }
    first[..length].to_string()
}

fn guessed_prefix(names: &[&str]) -> String {
    if names.len() < 2 {
        return String::new();
    }
    let mut prefix = longest_common_prefix(names);
    let shortest = names.iter().map(|n| n.len()).min().unwrap_or(0);
    if prefix.len() >= shortest {
        let mut cut = shortest.saturating_sub(1);
        while cut > 0 && !prefix.is_char_boundary(cut) {
            cut -= 1;
        }
        prefix.truncate(cut);
    }
    let suffixes: std::collections::HashSet<&str> =
        names.iter().map(|n| &n[prefix.len()..]).collect();
    if suffixes.len() != names.len() {
        return String::new();
    }
    prefix
}

fn prefix_for_ids(ids: &[&str], steam_names: &[&str]) -> Option<String> {
    let first = ids.first()?;
    steam_names
        .iter()
        .filter_map(|name| name.strip_suffix(first))
        .find(|prefix| {
            ids.iter()
                .all(|id| steam_names.contains(&format!("{prefix}{id}").as_str()))
        })
        .map(str::to_string)
}

fn achievements_block(
    existing: &[(String, Vdf)],
    object_id: &str,
    definitions: &[Value],
) -> Result<Vec<(String, Vdf)>, String> {
    if text_of(existing, SET_KEY).is_none_or(|set| set.trim().is_empty()) {
        return Err("no AchievementsSet in anadius.cfg".into());
    }
    let named: Vec<(&str, &str)> = definitions
        .iter()
        .filter_map(|d| {
            let name = d.get("name").and_then(Value::as_str)?;
            let display = d.get("displayName").and_then(Value::as_str).unwrap_or(name);
            (!name.is_empty()).then_some((name, display))
        })
        .collect();
    if named.is_empty() {
        return Err("no achievement names to map".into());
    }
    let steam_names: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
    let ea_ids: Vec<&str> = block_of(existing, NAMES_KEY)
        .map(|names| names.iter().map(|(k, _)| k.as_str()).collect())
        .unwrap_or_default();
    let (prefix, names) = if ea_ids.is_empty() {
        let prefix = guessed_prefix(&steam_names);
        let names = named
            .iter()
            .map(|(name, display)| {
                (
                    name[prefix.len()..].to_string(),
                    Vdf::Text((*display).to_string()),
                )
            })
            .collect();
        (prefix, Vdf::Block(names))
    } else {
        let prefix = prefix_for_ids(&ea_ids, &steam_names)
            .ok_or("the EA achievement ids don't match the Steam names with one prefix")?;
        let names = block_of(existing, NAMES_KEY).unwrap_or_default().to_vec();
        (prefix, Vdf::Block(names))
    };
    let mut entries: Vec<(String, Vdf)> = existing
        .iter()
        .filter(|(k, _)| {
            ![NAMES_KEY, APP_ID_KEY, PREFIX_KEY]
                .iter()
                .any(|key| k.eq_ignore_ascii_case(key))
        })
        .cloned()
        .collect();
    entries.push((NAMES_KEY.to_string(), names));
    entries.push((APP_ID_KEY.to_string(), Vdf::Text(object_id.to_string())));
    if !prefix.is_empty() {
        entries.push((PREFIX_KEY.to_string(), Vdf::Text(prefix)));
    }
    Ok(entries)
}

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

pub fn find_configs(executable: &Path) -> Vec<PathBuf> {
    let mut configs: Vec<PathBuf> = Vec::new();
    for dir in collect_emulator_directories(executable) {
        if let Some(config) = find_case_insensitive(&dir, CONFIG_FILE_NAME)
            && !configs.contains(&config)
        {
            configs.push(config);
        }
    }
    configs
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

pub fn patched_config(
    text: &str,
    object_id: &str,
    definitions: &[Value],
) -> Result<String, String> {
    let located = locate_achievements(text).ok_or("no Achievements block in anadius.cfg")?;
    let entries = achievements_block(&located.entries, object_id, definitions)?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let unit = if located.indent.starts_with('\t') || located.indent.is_empty() {
        "\t"
    } else {
        &located.indent
    };
    let mut block = String::new();
    render(
        ACHIEVEMENTS_KEY,
        &Vdf::Block(entries),
        &located.indent,
        unit,
        newline,
        &mut block,
    );
    let block = block.strip_suffix(newline).unwrap_or(&block);
    Ok(format!(
        "{}{}{}",
        &text[..located.line_start],
        block,
        &text[located.end..]
    ))
}

pub fn configure(
    executable: &Path,
    object_id: &str,
    fetch: impl FnOnce() -> Result<Vec<Value>, String>,
) -> usize {
    let configs = find_configs(executable);
    if configs.is_empty() {
        return 0;
    }
    let definitions = match fetch() {
        Ok(definitions) => definitions,
        Err(error) => {
            log::warn!(target: LOG, "EA setup: no achievement data: {error}");
            return 0;
        }
    };
    let mut configured = 0;
    for path in configs {
        let result = (|| -> Result<bool, String> {
            let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
            if size > MAX_CONFIG_BYTES {
                return Err("anadius.cfg is too large".into());
            }
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let (bom, body) = match bytes.strip_prefix(UTF8_BOM) {
                Some(rest) => (true, rest),
                None => (false, bytes.as_slice()),
            };
            let text = std::str::from_utf8(body).map_err(|e| e.to_string())?;
            let patched = patched_config(text, object_id, &definitions)?;
            if patched == text {
                return Ok(false);
            }
            backup(&path);
            let mut out = if bom { UTF8_BOM.to_vec() } else { Vec::new() };
            out.extend(patched.into_bytes());
            let temporary = path.with_extension("cfg.hydra-tmp");
            std::fs::write(&temporary, out).map_err(|e| e.to_string())?;
            std::fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
            Ok(true)
        })();
        match result {
            Ok(changed) => {
                configured += 1;
                if changed {
                    log::info!(target: LOG, "EA setup: configured {}", path.display());
                }
            }
            Err(error) => log::warn!(target: LOG, "EA setup skipped {}: {error}", path.display()),
        }
    }
    configured
}
