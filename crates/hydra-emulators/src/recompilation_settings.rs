use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hydra_db::Db;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::recompilation::{Launch, PortPath, Runtime, base_directory};
use crate::recompilation_port_settings::read_utf8;
use crate::recompilation_proton::port_platform;

const STORE_FILE: &str = ".hydra-recompilation-settings.json";
const INTEGER_SNAP_TOLERANCE: f64 = 0.5;
const DECIMAL_SNAP_TOLERANCE: f64 = 1e-6;
const FLOAT_EPSILON: f64 = 1e-9;
const DISPLAY_PRECISION: f64 = 1000.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Format {
    Json,
    Ini,
    Toml,
    Godot,
    Kv,
    KvSpace,
    LuaTable,
}

#[derive(Clone, Debug, Deserialize)]
struct FileSpec {
    format: Format,
    path: PortPath,
    #[serde(default)]
    seed: Map<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Target {
    File { file: String, key: Vec<String> },
    Env { env: String },
    Args { args: Vec<String> },
}

#[derive(Clone, Debug, Deserialize)]
struct OptionSpec {
    value: Value,
    label: String,
    #[serde(default)]
    os: Option<Vec<String>>,
    #[serde(default)]
    args: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
struct SliderSpec {
    min: f64,
    max: f64,
    step: f64,
    #[serde(default = "unit_factor")]
    factor: f64,
    #[serde(default)]
    integer: bool,
    #[serde(default)]
    unit: String,
}

fn unit_factor() -> f64 {
    1.0
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingSpec {
    id: String,
    group: String,
    label: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    os: Option<Vec<String>>,
    target: Target,
    default: Value,
    #[serde(default)]
    options: Vec<OptionSpec>,
    #[serde(default)]
    on: Option<Value>,
    #[serde(default)]
    off: Option<Value>,
    #[serde(default)]
    on_args: Option<Vec<String>>,
    #[serde(default)]
    off_args: Option<Vec<String>>,
    #[serde(default)]
    slider: Option<SliderSpec>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct PortSpec {
    #[serde(default)]
    files: BTreeMap<String, FileSpec>,
    #[serde(default)]
    settings: Vec<SettingSpec>,
}

fn specs() -> &'static BTreeMap<String, PortSpec> {
    static SPECS: OnceLock<BTreeMap<String, PortSpec>> = OnceLock::new();
    SPECS.get_or_init(|| {
        let raw: Map<String, Value> =
            serde_json::from_str(include_str!("../data/recompilation-settings.json"))
                .unwrap_or_default();
        raw.into_iter()
            .filter(|(slug, _)| !slug.starts_with('_'))
            .filter_map(|(slug, value)| match serde_json::from_value(value) {
                Ok(spec) => Some((slug, spec)),
                Err(error) => {
                    log::error!("Invalid recompilation settings for {slug}: {error}");
                    None
                }
            })
            .collect()
    })
}

fn runs_on(os: &Option<Vec<String>>, platform: &str) -> bool {
    os.as_ref()
        .is_none_or(|list| list.iter().any(|o| o == platform))
}

fn default_value(setting: &SettingSpec, platform: &str) -> Value {
    match &setting.default {
        Value::Object(per_os) => per_os.get(platform).cloned().unwrap_or(Value::Null),
        other => other.clone(),
    }
}

fn port(slug: &str) -> Option<&'static PortSpec> {
    specs().get(slug)
}

fn visible<'a>(
    spec: &'a PortSpec,
    platform: &'static str,
) -> impl Iterator<Item = &'a SettingSpec> {
    spec.settings.iter().filter(move |s| {
        runs_on(&s.os, platform)
            && match &s.target {
                Target::File { file, .. } => spec
                    .files
                    .get(file)
                    .is_some_and(|f| f.path.pick_for(platform).is_some()),
                _ => true,
            }
    })
}

pub fn has_settings(slug: &str) -> bool {
    port(slug).is_some_and(|spec| visible(spec, port_platform(slug).key()).next().is_some())
}

pub fn value_key(value: &Value) -> String {
    match value {
        Value::String(s) => s.trim().to_lowercase(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            Some(f) => format!("{f}"),
            None => n.to_string(),
        },
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn plain_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn same(a: &Value, b: &Value) -> bool {
    value_key(a) == value_key(b)
}

#[derive(Clone, Debug)]
pub struct ChoiceOption {
    pub key: String,
    pub label: String,
    pub custom: bool,
}

#[derive(Clone, Debug)]
pub enum Control {
    Choice(Vec<ChoiceOption>),
    Toggle,
    Slider {
        min: f64,
        max: f64,
        step: f64,
        unit: String,
    },
}

fn slider_display(slider: &SliderSpec, stored: &Value) -> Option<f64> {
    let number = match stored {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }?;
    let display = number / slider.factor;
    if !display.is_finite() {
        return None;
    }
    if slider.step > 0.0 {
        let snapped = slider.min + ((display - slider.min) / slider.step).round() * slider.step;
        let tolerance = if slider.integer {
            INTEGER_SNAP_TOLERANCE
        } else {
            DECIMAL_SNAP_TOLERANCE
        };
        if (snapped * slider.factor - number).abs() <= tolerance + FLOAT_EPSILON {
            return Some(snapped);
        }
    }
    Some((display * DISPLAY_PRECISION).round() / DISPLAY_PRECISION)
}

fn slider_key(display: f64) -> String {
    value_key(&json!(display))
}

fn slider_stored(slider: &SliderSpec, key: &str) -> Option<Value> {
    let display = key
        .trim()
        .parse::<f64>()
        .ok()?
        .clamp(slider.min, slider.max);
    let stored = display * slider.factor;
    if slider.integer {
        Some(json!(stored.round() as i64))
    } else {
        Some(json!((stored * 1_000_000.0).round() / 1_000_000.0))
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub group: String,
    pub label: String,
    pub control: Control,
    pub value: String,
    pub default: String,
}

pub const TOGGLE_ON: &str = "on";
pub const TOGGLE_OFF: &str = "off";

fn store_path(install: &Path) -> PathBuf {
    install.join(STORE_FILE)
}

fn read_store(install: &Path) -> Map<String, Value> {
    read_utf8(&store_path(install))
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn file_path(
    spec: &PortSpec,
    file: &str,
    install: &Path,
    runtime: &Runtime,
) -> Option<(PathBuf, Format)> {
    let file = spec.files.get(file)?;
    let template = file.path.pick_for(runtime.key)?;
    Some((
        runtime.resolve(template, &base_directory(install), ""),
        file.format,
    ))
}

fn file_seed<'a>(spec: &'a PortSpec, file: &str) -> Option<&'a Map<String, Value>> {
    spec.files.get(file).map(|f| &f.seed)
}

fn strip_bom(text: String) -> String {
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

fn read_json(path: &Path) -> Option<Value> {
    read_utf8(path).and_then(|s| serde_json::from_str(&strip_bom(s)).ok())
}

fn json_get<'a>(root: &'a Value, key: &[String]) -> Option<&'a Value> {
    key.iter().try_fold(root, |node, segment| node.get(segment))
}

fn parse_text_value(raw: &str) -> Value {
    let raw = raw.trim();
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        return Value::String(raw[1..raw.len() - 1].to_string());
    }
    match raw.to_lowercase().as_str() {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    if let Ok(i) = raw.parse::<i64>() {
        return json!(i);
    }
    if let Ok(f) = raw.parse::<f64>()
        && f.is_finite()
    {
        return json!(f);
    }
    Value::String(raw.to_string())
}

fn split_lines(contents: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = contents
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

fn section_name(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    (trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2)
        .then(|| trimmed[1..trimmed.len() - 1].trim())
}

fn has_sections(format: Format) -> bool {
    matches!(format, Format::Ini | Format::Toml | Format::Godot)
}

fn line_key(line: &str, format: Format) -> Option<(&str, usize)> {
    let trimmed_start = line.len() - line.trim_start().len();
    let body = &line[trimmed_start..];
    if body.is_empty()
        || body.starts_with('#')
        || body.starts_with(';')
        || body.starts_with('[')
        || body.starts_with("--")
    {
        return None;
    }
    let split = if format == Format::KvSpace {
        body.find(char::is_whitespace)?
    } else {
        body.find('=')?
    };
    let key = body[..split].trim_end();
    if key.is_empty() {
        return None;
    }
    let after_sep = if format == Format::KvSpace {
        split
    } else {
        split + 1
    };
    let rest = &body[after_sep..];
    let value_start = trimmed_start + after_sep + (rest.len() - rest.trim_start().len());
    Some((key, value_start))
}

fn split_key(key: &[String], format: Format) -> (Option<&str>, &str) {
    match key {
        [section, name] if has_sections(format) => (Some(section.as_str()), name.as_str()),
        _ => (None, key.last().map(String::as_str).unwrap_or_default()),
    }
}

fn lua_depths(lines: &[&str]) -> Vec<i32> {
    let mut depth = 0;
    let mut depths = Vec::with_capacity(lines.len());
    for line in lines {
        depths.push(depth);
        let mut quoted = false;
        let mut escaped = false;
        for c in line.chars() {
            match c {
                _ if escaped => escaped = false,
                '\\' if quoted => escaped = true,
                '"' => quoted = !quoted,
                '{' if !quoted => depth += 1,
                '}' if !quoted => depth -= 1,
                _ => {}
            }
        }
    }
    depths
}

fn find_line(lines: &[&str], format: Format, key: &[String]) -> Option<(usize, usize)> {
    let (section, name) = split_key(key, format);
    let mut current: Option<&str> = None;
    let depths = (format == Format::LuaTable).then(|| lua_depths(lines));
    for (index, line) in lines.iter().enumerate() {
        if depths.as_ref().is_some_and(|d| d[index] != 1) {
            continue;
        }
        if has_sections(format)
            && let Some(header) = section_name(line)
        {
            current = Some(header);
            continue;
        }
        let in_place = !has_sections(format) || current == section;
        if in_place
            && let Some((found, value_start)) = line_key(line, format)
            && found == name
        {
            return Some((index, value_start));
        }
    }
    None
}

fn strip_inline_comment(raw: &str, format: Format) -> &str {
    if format != Format::Toml || raw.trim_start().starts_with('"') {
        return raw;
    }
    raw.split('#').next().unwrap_or(raw)
}

fn read_text_value(contents: &str, format: Format, key: &[String]) -> Option<Value> {
    let lines = split_lines(contents);
    let (index, value_start) = find_line(&lines, format, key)?;
    let raw = &lines[index][value_start..];
    let raw = if format == Format::LuaTable {
        let code = lua_code(raw);
        code.strip_suffix([',', ';']).unwrap_or(code)
    } else {
        raw
    };
    Some(parse_text_value(strip_inline_comment(raw, format)))
}

fn text_for(value: &Value, format: Format) -> String {
    let quoted = matches!(
        format,
        Format::Toml | Format::Godot | Format::Kv | Format::KvSpace | Format::LuaTable
    );
    match value {
        Value::String(s) if quoted => {
            format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
        }
        other => plain_text(other),
    }
}

fn separator(format: Format) -> &'static str {
    match format {
        Format::Toml | Format::LuaTable => " = ",
        Format::KvSpace => " ",
        _ => "=",
    }
}

fn lua_code(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '-' if !quoted && line[index..].starts_with("--") => return line[..index].trim_end(),
            _ => {}
        }
    }
    line.trim_end()
}

fn close_lua_entry(lines: &mut [String]) {
    let Some(line) = lines
        .iter_mut()
        .rev()
        .find(|line| !lua_code(line).trim().is_empty())
    else {
        return;
    };
    let code = lua_code(line);
    if !code.ends_with([',', ';', '{']) {
        let at = code.len();
        line.insert(at, ',');
    }
}

fn lua_table_end(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn lua_entries(inner: &str) -> Vec<String> {
    let mut entries = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    let mut quoted = false;
    let mut escaped = false;
    for c in inner.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                entries.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    entries.push(current);
    entries
        .into_iter()
        .map(|entry| entry.trim().to_string())
        .filter(|entry| !entry.is_empty())
        .collect()
}

fn open_lua_table(lines: Vec<String>) -> Result<Vec<String>, String> {
    if lines.iter().all(|l| l.trim().is_empty()) {
        return Ok(vec!["return {".to_string(), "}".to_string()]);
    }
    let unsupported = || "the Lua config isn't a returned table".to_string();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with("return"))
        .ok_or_else(unsupported)?;
    let line = &lines[at];
    let after = line.trim_start()["return".len()..].trim_start();
    if !after.starts_with('{') {
        return Err(unsupported());
    }
    let open = line.len() - after.len();
    let Some(end) = lua_table_end(&line[open..]) else {
        return Ok(lines);
    };
    let tail = line[open + end + 1..].trim();
    if !tail.is_empty() && tail != ";" {
        return Err(unsupported());
    }
    let mut expanded: Vec<String> = lines[..at].to_vec();
    expanded.push("return {".to_string());
    expanded.extend(
        lua_entries(&line[open + 1..open + end])
            .into_iter()
            .map(|entry| format!("  {entry},")),
    );
    expanded.push("}".to_string());
    expanded.extend(lines[at + 1..].iter().cloned());
    Ok(expanded)
}

fn set_text_value(
    contents: &str,
    format: Format,
    key: &[String],
    value: &Value,
) -> Result<String, String> {
    let newline = if contents.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<String> = split_lines(contents)
        .into_iter()
        .map(str::to_string)
        .collect();
    let text = text_for(value, format);
    let lua = format == Format::LuaTable;
    if lua {
        lines = open_lua_table(lines)?;
    }
    let borrowed: Vec<&str> = lines.iter().map(String::as_str).collect();
    if let Some((index, value_start)) = find_line(&borrowed, format, key) {
        let prefix = &lines[index][..value_start];
        let suffix = if lua { "," } else { "" };
        lines[index] = format!("{prefix}{text}{suffix}");
        return Ok(lines.join(newline) + newline);
    }
    let (section, name) = split_key(key, format);
    if lua {
        let close = lines
            .iter()
            .rposition(|l| l.trim() == "}")
            .ok_or_else(|| "the Lua config's table doesn't end on its own line".to_string())?;
        close_lua_entry(&mut lines[..close]);
        lines.insert(close, format!("  {name} = {text},"));
        return Ok(lines.join(newline) + newline);
    }
    let new_line = format!("{name}{}{text}", separator(format));
    match section {
        None => {
            let first_section = has_sections(format)
                .then(|| lines.iter().position(|l| section_name(l).is_some()))
                .flatten();
            match first_section {
                Some(at) => {
                    let mut at = at;
                    while at > 0 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, new_line);
                }
                None => lines.push(new_line),
            }
        }
        Some(section) => {
            let header = lines
                .iter()
                .position(|l| section_name(l).is_some_and(|s| s == section));
            match header {
                Some(header) => {
                    let end = lines
                        .iter()
                        .enumerate()
                        .skip(header + 1)
                        .find(|(_, l)| section_name(l).is_some())
                        .map(|(i, _)| i)
                        .unwrap_or(lines.len());
                    let mut at = end;
                    while at > header + 1 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, new_line);
                }
                None => {
                    if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                        lines.push(String::new());
                    }
                    lines.push(format!("[{section}]"));
                    lines.push(new_line);
                }
            }
        }
    }
    Ok(lines.join(newline) + newline)
}

fn json_set(root: &mut Value, key: &[String], value: Value) {
    let Some((last, parents)) = key.split_last() else {
        return;
    };
    let mut node = root;
    for segment in parents {
        let Some(map) = node.as_object_mut() else {
            return;
        };
        let entry = map.entry(segment.clone()).or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        node = entry;
    }
    if let Some(map) = node.as_object_mut() {
        map.insert(last.clone(), value);
    }
}

fn file_value(
    spec: &PortSpec,
    file: &str,
    key: &[String],
    install: &Path,
    runtime: &Runtime,
) -> Option<Value> {
    let (path, format) = file_path(spec, file, install, runtime)?;
    if format == Format::Json {
        return read_json(&path).and_then(|root| json_get(&root, key).cloned());
    }
    saved_text_value(read_utf8(&path)?, format, key)
}

fn saved_text_value(contents: String, format: Format, key: &[String]) -> Option<Value> {
    let contents = strip_bom(contents);
    if format != Format::LuaTable {
        return read_text_value(&contents, format, key);
    }
    let lines = split_lines(&contents)
        .into_iter()
        .map(str::to_string)
        .collect();
    let contents = open_lua_table(lines).ok()?.join("\n");
    read_text_value(&contents, format, key)
}

fn toggle_key(setting: &SettingSpec, value: &Value) -> Option<&'static str> {
    if setting.on.as_ref().is_some_and(|on| same(on, value)) {
        Some(TOGGLE_ON)
    } else if setting.off.as_ref().is_some_and(|off| same(off, value)) {
        Some(TOGGLE_OFF)
    } else {
        None
    }
}

fn entry_for(
    spec: &PortSpec,
    setting: &SettingSpec,
    install: &Path,
    runtime: &Runtime,
    store: &Map<String, Value>,
) -> Entry {
    let current = match &setting.target {
        Target::File { file, key } => file_value(spec, file, key, install, runtime),
        _ => store.get(&setting.id).cloned(),
    };
    let is_toggle = setting.kind == "toggle";
    let (control, value, default) = if let Some(slider) = &setting.slider {
        let default = slider_display(slider, &default_value(setting, runtime.key))
            .map(slider_key)
            .unwrap_or_default();
        let value = current
            .as_ref()
            .and_then(|v| slider_display(slider, v))
            .map(slider_key)
            .unwrap_or_else(|| default.clone());
        (
            Control::Slider {
                min: slider.min,
                max: slider.max,
                step: slider.step,
                unit: slider.unit.clone(),
            },
            value,
            default,
        )
    } else if is_toggle {
        let default =
            toggle_key(setting, &default_value(setting, runtime.key)).unwrap_or(TOGGLE_OFF);
        let value = current
            .as_ref()
            .and_then(|v| toggle_key(setting, v))
            .unwrap_or(default);
        (Control::Toggle, value.to_string(), default.to_string())
    } else {
        let mut options: Vec<ChoiceOption> = setting
            .options
            .iter()
            .filter(|o| runs_on(&o.os, runtime.key))
            .map(|o| ChoiceOption {
                key: value_key(&o.value),
                label: o.label.clone(),
                custom: false,
            })
            .collect();
        let default = value_key(&default_value(setting, runtime.key));
        let value = match current {
            Some(current) => {
                let key = value_key(&current);
                if !options.iter().any(|o| o.key == key) && !key.is_empty() {
                    options.push(ChoiceOption {
                        key: key.clone(),
                        label: plain_text(&current),
                        custom: true,
                    });
                }
                key
            }
            None => default.clone(),
        };
        (Control::Choice(options), value, default)
    };
    Entry {
        id: setting.id.clone(),
        group: setting.group.clone(),
        label: setting.label.clone(),
        control,
        value,
        default,
    }
}

pub fn load(db: &Db, slug: &str, install: &Path) -> Vec<Entry> {
    let Some(spec) = port(slug) else {
        return Vec::new();
    };
    let runtime = Runtime::of(db, slug);
    let store = read_store(install);
    visible(spec, runtime.key)
        .map(|setting| entry_for(spec, setting, install, &runtime, &store))
        .collect()
}

fn chosen_value(setting: &SettingSpec, key: &str) -> Option<Value> {
    if let Some(slider) = &setting.slider {
        return slider_stored(slider, key);
    }
    if setting.kind == "toggle" {
        return match key {
            TOGGLE_ON => setting.on.clone(),
            TOGGLE_OFF => setting.off.clone(),
            _ => None,
        };
    }
    setting
        .options
        .iter()
        .find(|o| value_key(&o.value) == key)
        .map(|o| o.value.clone())
}

pub fn save(
    db: &Db,
    slug: &str,
    install: &Path,
    changes: &BTreeMap<String, String>,
) -> Result<(), String> {
    let Some(spec) = port(slug) else {
        return Ok(());
    };
    let runtime = Runtime::of(db, slug);
    let mut store = read_store(install);
    let mut store_changed = false;
    let mut by_file: BTreeMap<String, Vec<(Vec<String>, Value)>> = BTreeMap::new();
    for setting in visible(spec, runtime.key) {
        let Some(key) = changes.get(&setting.id) else {
            continue;
        };
        let Some(value) = chosen_value(setting, key) else {
            continue;
        };
        match &setting.target {
            Target::File { file, key } => by_file
                .entry(file.clone())
                .or_default()
                .push((key.clone(), value)),
            _ => {
                store.insert(setting.id.clone(), value);
                store_changed = true;
            }
        }
    }
    let mut writes = Vec::new();
    for (file, values) in by_file {
        let Some((path, format)) = file_path(spec, &file, install, &runtime) else {
            continue;
        };
        let seed = file_seed(spec, &file).cloned().unwrap_or_default();
        let original = fs::read(&path).ok();
        match render_file(&path, format, &seed, &values) {
            Ok(Some(updated)) => writes.push(PendingWrite {
                path,
                original,
                updated,
            }),
            Ok(None) => {}
            Err(error) => {
                log::error!("Failed to prepare {}: {error}", path.display());
                return Err("settings_write_failed".to_string());
            }
        }
    }
    if store_changed {
        let path = store_path(install);
        writes.push(PendingWrite {
            original: fs::read(&path).ok(),
            path,
            updated: serde_json::to_string_pretty(&Value::Object(store)).unwrap_or_default(),
        });
    }
    commit_writes(&writes).map_err(|error| {
        log::error!("Failed to write the recompilation settings: {error}");
        "settings_write_failed".to_string()
    })
}

struct PendingWrite {
    path: PathBuf,
    original: Option<Vec<u8>>,
    updated: String,
}

pub(crate) fn write_atomically(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.{}.hydra-tmp", std::process::id()));
    if let Err(error) = fs::write(&temp, content) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

fn commit_writes(writes: &[PendingWrite]) -> std::io::Result<()> {
    for (index, write) in writes.iter().enumerate() {
        if let Err(error) = write_atomically(&write.path, write.updated.as_bytes()) {
            for done in &writes[..index] {
                match &done.original {
                    Some(bytes) => {
                        let _ = write_atomically(&done.path, bytes);
                    }
                    None => {
                        let _ = fs::remove_file(&done.path);
                    }
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

fn render_file(
    path: &Path,
    format: Format,
    seed: &Map<String, Value>,
    values: &[(Vec<String>, Value)],
) -> std::io::Result<Option<String>> {
    let existing = read_utf8(path);
    let updated = if format == Format::Json {
        let mut root = match existing.as_deref() {
            None => Value::Object(seed.clone()),
            Some(text) if text.trim().is_empty() => Value::Object(seed.clone()),
            Some(text) => serde_json::from_str::<Value>(&strip_bom(text.to_string()))
                .ok()
                .filter(Value::is_object)
                .ok_or_else(|| std::io::Error::other("the config file isn't a JSON object"))?,
        };
        for (key, value) in values {
            json_set(&mut root, key, value.clone());
        }
        serde_json::to_string_pretty(&root).unwrap_or_default()
    } else {
        let contents = strip_bom(existing.clone().unwrap_or_default());
        let contents = if contents.trim().is_empty() {
            seed.iter()
                .try_fold(contents, |contents, (key, value)| {
                    set_text_value(&contents, format, std::slice::from_ref(key), value)
                })
                .map_err(std::io::Error::other)?
        } else {
            contents
        };
        values
            .iter()
            .try_fold(contents, |contents, (key, value)| {
                set_text_value(&contents, format, key, value)
            })
            .map_err(std::io::Error::other)?
    };
    let updated = if existing
        .as_deref()
        .is_some_and(|text| text.starts_with('\u{feff}'))
    {
        format!("\u{feff}{updated}")
    } else {
        updated
    };
    if existing.as_deref() == Some(updated.as_str()) {
        return Ok(None);
    }
    Ok(Some(updated))
}

fn fill_args(template: &[String], value: &Value) -> Vec<String> {
    let text = plain_text(value);
    template
        .iter()
        .map(|a| a.replace("{value}", &text))
        .collect()
}

pub fn apply_launch(db: &Db, slug: &str, install: &Path, launch: &mut Launch) {
    let Some(spec) = port(slug) else {
        return;
    };
    let runtime = Runtime::of(db, slug);
    let store = read_store(install);
    for setting in visible(spec, runtime.key) {
        let Some(value) = store.get(&setting.id) else {
            continue;
        };
        match &setting.target {
            Target::Env { env } => {
                launch.env.insert(env.clone(), plain_text(value));
            }
            Target::Args { args } => {
                let explicit = if setting.slider.is_some() {
                    None
                } else if setting.kind == "toggle" {
                    match toggle_key(setting, value) {
                        Some(TOGGLE_ON) => setting.on_args.clone(),
                        Some(_) => setting.off_args.clone(),
                        None => continue,
                    }
                } else {
                    let Some(option) = setting.options.iter().find(|o| same(&o.value, value))
                    else {
                        continue;
                    };
                    option.args.clone()
                };
                launch
                    .args
                    .extend(explicit.unwrap_or_else(|| fill_args(args, value)));
            }
            Target::File { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests;
