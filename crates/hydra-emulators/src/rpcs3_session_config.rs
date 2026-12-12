//! RPCS3's session config: while achievement notifications or souvenirs
//! need the game's window on screen, a PS3 game with trophies runs on a
//! copy of RPCS3's config (the global config.yml with the game's custom
//! config over it) that turns Vulkan's exclusive fullscreen off, passed
//! with `--config <file>`. Windows only (the only platform with exclusive
//! fullscreen).
//!
//! The configs are merged the way YAML's failsafe schema reads them:
//! every scalar stays the text RPCS3 wrote, quotes included (a quoted
//! `"Null"` must not become a null). RPCS3 writes plain block YAML; a
//! config that uses anything else (anchors, tags, block scalars, multi-line
//! values) or that doesn't parse runs the game without the session config.

use std::fs;
use std::path::{Path, PathBuf};

use hydra_core::api::HydraApi;
use hydra_db::{Db, keys};
use serde_json::{Map, Value};

use crate::souvenir_config::{self, SessionKind, SouvenirSession};
use crate::{cloud_save_rpcs3, config, paths, rpcs3_trophies, sku};

/// `["Video", "Vulkan", "Exclusive Fullscreen Mode"]`
const EXCLUSIVE_FULLSCREEN_PATH: [&str; 3] = ["Video", "Vulkan", "Exclusive Fullscreen Mode"];
const EXCLUSIVE_FULLSCREEN_DISABLED: &str = "Disable";

/// A config node: a block mapping, or anything else kept as written.
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Map(Vec<Entry>),
    /// The value on the key's line, as written (empty: none).
    Scalar(String),
    /// A block sequence under the key: its lines, relative to its indent.
    Block(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    /// The key as written (quotes included).
    raw_key: String,
    /// Its value (what the paths compare).
    key: String,
    node: Node,
}

struct Line<'a> {
    indent: usize,
    text: &'a str,
}

/// A quoted scalar's value (`"..."` with its escapes, `'...'` with `''`),
/// the text itself when plain. `None` when the quotes don't close at the end.
fn unquote(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if let Some(inner) = raw.strip_prefix('"') {
        let inner = inner.strip_suffix('"')?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '"' {
                return None;
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                other => out.push(other),
            }
        }
        return Some(out);
    }
    if let Some(inner) = raw.strip_prefix('\'') {
        let inner = inner.strip_suffix('\'')?;
        if inner.replace("''", "").contains('\'') {
            return None;
        }
        return Some(inner.replace("''", "'"));
    }
    Some(raw.to_string())
}

/// The key of a mapping line and the rest after its `:`.
fn split_key(text: &str) -> Option<(&str, String, &str)> {
    let first = text.chars().next()?;
    if first == '"' || first == '\'' {
        // the closing quote (a doubled one in single quotes, an escaped
        // one in double quotes, don't close it)
        let bytes = text.as_bytes();
        let mut i = 1;
        let end = loop {
            let b = *bytes.get(i)?;
            if first == '"' && b == b'\\' {
                i += 2;
                continue;
            }
            if b == first as u8 {
                if first == '\'' && bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                break i;
            }
            i += 1;
        };
        let raw_key = &text[..=end];
        let rest = text[end + 1..].strip_prefix(':')?;
        if !(rest.is_empty() || rest.starts_with(' ')) {
            return None;
        }
        return Some((raw_key, unquote(raw_key)?, rest.trim()));
    }
    if "[]{}&*!|>%@`?#-,".contains(first) {
        return None;
    }
    let bytes = text.as_bytes();
    let at = (0..bytes.len())
        .find(|&i| bytes[i] == b':' && (i + 1 == bytes.len() || bytes[i + 1] == b' '))?;
    let raw_key = text[..at].trim_end();
    if raw_key.is_empty() {
        return None;
    }
    Some((raw_key, raw_key.to_string(), text[at + 1..].trim()))
}

/// A value on a key's line RPCS3 could have written: a plain or one-line
/// quoted scalar, or a one-line flow collection.
fn is_simple_value(value: &str) -> bool {
    let Some(first) = value.chars().next() else {
        return true;
    };
    match first {
        '|' | '>' | '&' | '*' | '!' | '%' | '@' | '`' => false,
        '"' | '\'' => unquote(value).is_some(),
        '[' | '{' => {
            let (mut depth, mut quote) = (0i32, None::<char>);
            for c in value.chars() {
                match (quote, c) {
                    (Some(q), c) if c == q => quote = None,
                    (Some(_), _) => {}
                    (None, '"' | '\'') => quote = Some(c),
                    (None, '[' | '{') => depth += 1,
                    (None, ']' | '}') => depth -= 1,
                    _ => {}
                }
            }
            depth == 0 && quote.is_none()
        }
        _ => true,
    }
}

fn is_sequence_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

/// The lines of a block sequence under a key at `indent` (its items may
/// sit at the key's own indent), relative to the sequence's indent.
fn take_block(lines: &[Line], i: &mut usize, indent: usize) -> Option<Vec<String>> {
    let start = *i;
    while let Some(line) = lines.get(*i) {
        if line.indent > indent || (line.indent == indent && is_sequence_item(line.text)) {
            *i += 1;
        } else {
            break;
        }
    }
    let base = lines[start..*i].iter().map(|l| l.indent).min()?;
    Some(
        lines[start..*i]
            .iter()
            .map(|l| format!("{}{}", " ".repeat(l.indent - base), l.text))
            .collect(),
    )
}

fn parse_map(lines: &[Line], i: &mut usize, indent: usize) -> Option<Vec<Entry>> {
    let mut entries: Vec<Entry> = Vec::new();
    while let Some(line) = lines.get(*i) {
        if line.indent < indent {
            break;
        }
        if line.indent > indent || is_sequence_item(line.text) {
            return None;
        }
        let (raw_key, key, rest) = split_key(line.text)?;
        if entries.iter().any(|e| e.key == key) {
            return None;
        }
        *i += 1;
        let node = if rest.is_empty() {
            match lines.get(*i) {
                Some(next) if next.indent > indent && !is_sequence_item(next.text) => {
                    Node::Map(parse_map(lines, i, next.indent)?)
                }
                Some(next)
                    if next.indent > indent
                        || (next.indent == indent && is_sequence_item(next.text)) =>
                {
                    Node::Block(take_block(lines, i, indent)?)
                }
                _ => Node::Scalar(String::new()),
            }
        } else if rest.starts_with('#') || !is_simple_value(rest) {
            return None;
        } else {
            Node::Scalar(rest.to_string())
        };
        entries.push(Entry {
            raw_key: raw_key.to_string(),
            key,
            node,
        });
    }
    Some(entries)
}

/// The document's mapping (empty for an empty file); `None` when it doesn't
/// parse or isn't a mapping.
fn parse_config(contents: &str) -> Option<Vec<Entry>> {
    // only a parse error fails (any scalar is fine: the failsafe schema reads
    // `0x<128 bits>` as text, which serde_yaml_ng's Value can't hold)
    serde_yaml_ng::from_str::<serde::de::IgnoredAny>(contents).ok()?;
    let mut lines: Vec<Line> = Vec::new();
    for raw in contents.lines() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let text = raw.trim_start_matches(' ');
        if text.trim().is_empty() || text.starts_with('#') {
            continue;
        }
        if text.starts_with('\t') || text == "---" || text == "..." || text.starts_with("--- ") {
            return None;
        }
        lines.push(Line {
            indent: raw.len() - text.len(),
            text: text.trim_end(),
        });
    }
    let mut i = 0;
    let base = lines.first().map_or(0, |l| l.indent);
    let entries = parse_map(&lines, &mut i, base)?;
    (i == lines.len()).then_some(entries)
}

/// A mapping goes key by key into a mapping, anything else replaces (or adds)
/// the value.
fn apply(target: &mut Vec<Entry>, source: &[Entry]) {
    for entry in source {
        match target.iter_mut().find(|e| e.key == entry.key) {
            Some(existing) => match (&mut existing.node, &entry.node) {
                (Node::Map(children), Node::Map(source_children)) => {
                    apply(children, source_children)
                }
                (node, source_node) => *node = source_node.clone(),
            },
            None => target.push(entry.clone()),
        }
    }
}

/// The scalar's value at `path`.
fn get_in<'a>(entries: &'a [Entry], path: &[&str]) -> Option<&'a str> {
    let (first, rest) = path.split_first()?;
    let entry = entries.iter().find(|e| e.key == *first)?;
    match (&entry.node, rest.is_empty()) {
        (Node::Scalar(raw), true) => Some(raw.as_str()),
        (Node::Map(children), false) => get_in(children, rest),
        _ => None,
    }
}

/// Sets the value at `path`: missing mappings are added; `None` where the
/// path runs through something that isn't a mapping.
fn set_in(entries: &mut Vec<Entry>, path: &[&str], value: &str) -> Option<()> {
    let (first, rest) = path.split_first()?;
    let at = match entries.iter().position(|e| e.key == *first) {
        Some(at) => at,
        None => {
            entries.push(Entry {
                raw_key: first.to_string(),
                key: first.to_string(),
                node: if rest.is_empty() {
                    Node::Scalar(String::new())
                } else {
                    Node::Map(Vec::new())
                },
            });
            entries.len() - 1
        }
    };
    let entry = &mut entries[at];
    if rest.is_empty() {
        entry.node = Node::Scalar(value.to_string());
        return Some(());
    }
    match &mut entry.node {
        Node::Map(children) => set_in(children, rest, value),
        _ => None,
    }
}

fn emit(entries: &[Entry], indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    for entry in entries {
        match &entry.node {
            Node::Map(children) if children.is_empty() => {
                out.push_str(&format!("{pad}{}: {{}}\n", entry.raw_key));
            }
            Node::Map(children) => {
                out.push_str(&format!("{pad}{}:\n", entry.raw_key));
                emit(children, indent + 2, out);
            }
            Node::Scalar(raw) if raw.is_empty() => {
                out.push_str(&format!("{pad}{}:\n", entry.raw_key));
            }
            Node::Scalar(raw) => out.push_str(&format!("{pad}{}: {raw}\n", entry.raw_key)),
            Node::Block(lines) => {
                out.push_str(&format!("{pad}{}:\n", entry.raw_key));
                for line in lines {
                    out.push_str(&format!("{pad}  {line}\n"));
                }
            }
        }
    }
}

/// The per-game config over the global one, with exclusive fullscreen off.
/// `None` when a config doesn't parse or the merged config already has it off
/// (nothing to override).
pub fn build_session_config(global: Option<&str>, custom: Option<&str>) -> Option<String> {
    let sources = [global, custom]
        .into_iter()
        .map(|contents| contents.map(parse_config))
        .collect::<Vec<_>>();
    if sources.iter().any(|s| matches!(s, Some(None))) {
        return None;
    }
    let mut merged: Vec<Entry> = Vec::new();
    for source in sources.into_iter().flatten().flatten() {
        apply(&mut merged, &source);
    }
    if get_in(&merged, &EXCLUSIVE_FULLSCREEN_PATH)
        .and_then(unquote)
        .as_deref()
        == Some(EXCLUSIVE_FULLSCREEN_DISABLED)
    {
        return None;
    }
    set_in(
        &mut merged,
        &EXCLUSIVE_FULLSCREEN_PATH,
        EXCLUSIVE_FULLSCREEN_DISABLED,
    )?;
    let mut out = String::new();
    emit(&merged, 0, &mut out);
    Some(out)
}

fn read_optional(path: &Path) -> Option<String> {
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// Newer RPCS3 builds keep config.yml in `<config folder>/config`.
fn config_directory(config_root: &Path) -> PathBuf {
    let nested = config_root.join("config");
    if fs::metadata(nested.join("config.yml")).is_ok_and(|m| m.is_file()) {
        nested
    } else {
        config_root.to_path_buf()
    }
}

/// `custom_configs/config_<title id>.yml` of the first title id that has one.
fn read_custom_config(config_directory: &Path, title_ids: &[String]) -> Option<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in title_ids
        .iter()
        .filter_map(|id| hydra_cloud_save::rpcs3::normalize_title_id(id))
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids.iter().find_map(|id| {
        read_optional(
            &config_directory
                .join("custom_configs")
                .join(format!("config_{id}.yml")),
        )
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionConfig {
    pub launch_arguments: Vec<String>,
    pub session_directory: PathBuf,
}

/// A new folder `<temp>/hydra-rpcs3-session-<6 random characters>`.
fn make_temp_dir() -> std::io::Result<PathBuf> {
    let root = std::env::temp_dir();
    let mut last = None;
    for _ in 0..16 {
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..6].to_string();
        let dir = root.join(format!("hydra-rpcs3-session-{suffix}"));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("mkdtemp failed")))
}

/// The session's config.yml in its own temp folder (`None` off Windows,
/// without a config folder, or when there's nothing to override).
pub fn create_session_config(
    executable: Option<&str>,
    selected_root: Option<&str>,
    title_ids: &[String],
) -> std::io::Result<Option<SessionConfig>> {
    if !cfg!(windows) {
        return Ok(None);
    }
    let roots = paths::rpcs3_config_roots(executable);
    let (_, location) = cloud_save_rpcs3::config_root_status(executable, selected_root, &roots);
    let Some(location) = location else {
        return Ok(None);
    };
    let directory = config_directory(&location.config_root);
    let global = read_optional(&directory.join("config.yml"));
    let custom = read_custom_config(&directory, title_ids);
    let Some(config) = build_session_config(global.as_deref(), custom.as_deref()) else {
        return Ok(None);
    };
    let session_directory = make_temp_dir()?;
    let config_path = session_directory.join("config.yml");
    if let Err(error) = fs::write(&config_path, config) {
        let _ = fs::remove_dir_all(&session_directory);
        return Err(error);
    }
    Ok(Some(SessionConfig {
        launch_arguments: vec![
            "--config".into(),
            config_path.to_string_lossy().into_owned(),
        ],
        session_directory,
    }))
}

/// Achievement notifications or souvenirs need the game's window.
fn should_keep_borderless(db: &Db) -> bool {
    let prefs = match db.get::<Value>(keys::USER_PREFERENCES) {
        Some(Value::Object(prefs)) => prefs,
        _ => Map::new(),
    };
    let tracking = souvenir_config::resolve_tracking(
        &prefs,
        hydra_core::subscription::has_active_subscription(db),
        souvenir_config::platform(),
    );
    souvenir_config::needs_overlay_visibility(&prefs, tracking)
}

/// The boot target's own title id, then the discs'.
fn title_ids(game: &Value, boot_target: Option<&str>) -> Vec<String> {
    boot_target
        .and_then(|target| sku::verified_ps3_title_id(Path::new(target)))
        .into_iter()
        .chain(hydra_cloud_save::rpcs3::title_ids_for_game(game))
        .collect()
}

/// The session config a PS3 game with trophies runs on (cleaned up with the
/// session like the other souvenir sessions). Blocking: run it on a worker.
pub fn create_session(
    db: &Db,
    api: Option<&HydraApi>,
    game: Option<&Map<String, Value>>,
    boot_target: Option<&str>,
) -> Option<SouvenirSession> {
    let game = Value::Object(game?.clone());
    if !should_keep_borderless(db) {
        return None;
    }
    rpcs3_trophies::resolve_sources(db, api, &game, boot_target)?;
    let config = config::get_emulator_config(db, "ps3");
    let selected = config.rpcs3_config_root.clone().flatten();
    match create_session_config(
        config.executable(),
        selected.as_deref(),
        &title_ids(&game, boot_target),
    ) {
        Ok(Some(session)) => {
            log::info!(
                "Prepared RPCS3 session config: {}",
                session.session_directory.display()
            );
            Some(SouvenirSession {
                kind: SessionKind::Rpcs3,
                launch_arguments: session.launch_arguments,
                log_path: None,
                log_offset: None,
                session_directory: Some(session.session_directory),
                cleanup_file_paths: Vec::new(),
            })
        }
        Ok(None) => None,
        Err(error) => {
            log::error!("Failed to prepare RPCS3 session config: {error}");
            None
        }
    }
}
