//! User-chosen save locations and their portable raw paths.
//!
//! A custom location is stored in snapshots as `<custom><platform><token>/rest`
//! (tokens like `<home>`, `<winAppData>`, `<base>` for the install folder) or
//! `<custom><platform><absolute>/full/path`, so another machine can map it to
//! its own folders. These functions must produce exactly the raw paths the
//! Electron app produces.

use std::path::Path;

use unicode_normalization::UnicodeNormalization;

use crate::context::PathContext;
use crate::error::{Error, Result};
use crate::model::CustomPath;

pub const PREFIX: &str = "<custom>";
pub const ABSOLUTE_MARKER: &str = "<absolute>";

const PLATFORM_MARKERS: [(&str, &str); 3] = [
    ("windows", "<windows>"),
    ("linux", "<linux>"),
    ("mac", "<mac>"),
];

fn marker_for(platform: &str) -> &'static str {
    PLATFORM_MARKERS
        .iter()
        .find(|(p, _)| *p == platform)
        .map(|(_, m)| *m)
        .unwrap_or("<linux>")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomPathContext {
    pub platform: String,
    pub home_dir: String,
    pub documents_dir: Option<String>,
    pub app_data_dir: Option<String>,
    pub local_app_data_dir: Option<String>,
    pub xdg_data_dir: Option<String>,
    pub xdg_config_dir: Option<String>,
    pub windows_compatibility: bool,
    pub wine_prefix_path: Option<String>,
    pub wine_user_profile_path: Option<String>,
    pub install_dir: Option<String>,
    pub store_root: Option<String>,
    pub store_user_ids: Vec<String>,
    pub preferred_store_user_id: Option<String>,
}

fn err(code: &str) -> Error {
    Error::new(code)
}

fn trim_trailing_forward(value: &str) -> &str {
    value.trim_end_matches('/')
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    haystack.to_lowercase().find(needle)
}

fn install_directory(executable_path: Option<&str>) -> Option<String> {
    let normalized = executable_path?.replace('\\', "/");
    let normalized = trim_trailing_forward(&normalized);
    let marker = "/steamapps/common/";
    if let Some(index) = find_ci(normalized, marker) {
        let start = index + marker.len();
        let next = normalized[start..].find('/').map(|i| i + start);
        return Some(normalized[..next.unwrap_or(normalized.len())].to_string());
    }
    let separator = normalized.rfind('/')?;
    (separator > 0).then(|| normalized[..separator].to_string())
}

fn derived_store_root(executable_path: Option<&str>) -> Option<String> {
    let normalized = executable_path?.replace('\\', "/");
    let index = find_ci(&normalized, "/steamapps/common/")?;
    Some(normalized[..index].to_string())
}

fn store_user_ids(context: &PathContext) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let accounts = context
        .store_user_context
        .active
        .iter()
        .chain(context.store_user_context.known.iter());
    for account in accounts {
        for id in [&account.steam_id64, &account.account_id32]
            .into_iter()
            .flatten()
        {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// The profile folder named by `USERPROFILE` in the prefix's `user.reg`.
pub fn wine_user_profile_path(prefix: &str) -> Option<String> {
    let user_reg = std::fs::read_to_string(Path::new(prefix).join("user.reg")).ok()?;
    let mut in_volatile = false;
    let mut raw = None;
    for line in user_reg.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_volatile = line.starts_with("[Volatile Environment]");
            continue;
        }
        if in_volatile {
            if let Some(rest) = line.strip_prefix("\"USERPROFILE\"=\"") {
                raw = Some(rest.trim_end_matches('"').replace("\\\\", "\\"));
            }
        }
    }
    let windows = raw?.replace('\\', "/");
    let windows = trim_trailing_forward(&windows).to_string();
    let lower = windows.to_lowercase();
    let name = lower.strip_prefix("c:/users/").map(|_| &windows[9..])?;
    if name.contains('/')
        || [
            "all users",
            "default",
            "default user",
            "defaultuser0",
            "public",
        ]
        .contains(&name.to_lowercase().as_str())
    {
        return None;
    }
    let users = crate::paths::realpath(
        &Path::new(prefix)
            .join("drive_c")
            .join("users")
            .to_string_lossy(),
    )?;
    let profile = crate::paths::realpath(&Path::new(&users).join(name).to_string_lossy())?;
    (profile.starts_with(&users) && profile.len() > users.len()).then_some(profile)
}

pub fn context_from_path_context(context: &PathContext) -> CustomPathContext {
    let windows_compatibility = context.uses_windows_compatibility();
    let wine_prefix_path = if windows_compatibility {
        context.wine_prefix_path.clone()
    } else {
        None
    };
    let wine_user_profile_path = wine_prefix_path.as_deref().and_then(wine_user_profile_path);
    let install_dir = install_directory(context.executable_path.as_deref());
    let store_root =
        derived_store_root(context.executable_path.as_deref()).or(context.steam_path.clone());
    let base = CustomPathContext {
        platform: context.platform.clone(),
        home_dir: context.home_dir.clone(),
        documents_dir: context.documents_dir.clone(),
        app_data_dir: context.app_data_dir.clone(),
        install_dir,
        store_root,
        store_user_ids: store_user_ids(context),
        ..Default::default()
    };
    match context.platform.as_str() {
        "windows" => CustomPathContext {
            local_app_data_dir: std::env::var("LOCALAPPDATA")
                .ok()
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    Some(match &context.app_data_dir {
                        Some(app_data) => win_join(&win_dirname(app_data), "Local"),
                        None => win_join(&win_join(&context.home_dir, "AppData"), "Local"),
                    })
                }),
            ..base
        },
        "mac" => CustomPathContext {
            xdg_data_dir: context
                .app_data_dir
                .clone()
                .filter(|v| !v.is_empty())
                .or_else(|| Some(posix_join(&context.home_dir, "Library/Application Support"))),
            xdg_config_dir: Some(posix_join(&context.home_dir, "Library/Preferences")),
            windows_compatibility,
            wine_prefix_path,
            wine_user_profile_path,
            ..base
        },
        _ => CustomPathContext {
            xdg_data_dir: Some(posix_join(&context.home_dir, ".local/share")),
            xdg_config_dir: context
                .app_data_dir
                .clone()
                .filter(|v| !v.is_empty())
                .or_else(|| Some(posix_join(&context.home_dir, ".config"))),
            windows_compatibility,
            wine_prefix_path,
            wine_user_profile_path,
            ..base
        },
    }
}

fn win_dirname(value: &str) -> String {
    let trimmed = value.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(i) if i > 2 => trimmed[..i].to_string(),
        Some(i) => trimmed[..=i].to_string(),
        None => trimmed.to_string(),
    }
}

fn win_join(base: &str, child: &str) -> String {
    format!("{}\\{}", base.trim_end_matches(['\\', '/']), child)
}

fn posix_join(base: &str, child: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), child)
}

pub fn storage_key(user_id: &str, shop: &str, object_id: &str) -> String {
    serde_json::to_string(&[user_id, shop, object_id]).unwrap_or_default()
}

fn is_drive_root(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'/'
}

fn trim_trailing_separators(value: &str, platform: &str) -> String {
    if platform == "windows" && is_drive_root(value) {
        return value.to_string();
    }
    if platform != "windows" && value == "/" {
        return value.to_string();
    }
    trim_trailing_forward(value).to_string()
}

pub fn normalize_absolute_path(value: &str, platform: &str) -> String {
    let normalized: String = value.nfc().collect::<String>().replace('\\', "/");
    let mut normalized = trim_trailing_separators(&normalized, platform);
    if platform == "windows" {
        let b = normalized.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_lowercase() && b[1] == b':' {
            normalized.replace_range(0..1, &normalized[0..1].to_uppercase());
        }
    }
    normalized
}

fn portable_token_roots(context: &CustomPathContext) -> Vec<(&'static str, String)> {
    let roots: Vec<(&'static str, Option<&String>)> = if context.platform == "windows" {
        vec![
            ("<winAppData>", context.app_data_dir.as_ref()),
            ("<winLocalAppData>", context.local_app_data_dir.as_ref()),
            ("<winDocuments>", context.documents_dir.as_ref()),
            ("<base>", context.install_dir.as_ref()),
            ("<root>", context.store_root.as_ref()),
            ("<home>", Some(&context.home_dir)),
        ]
    } else {
        vec![
            ("<xdgData>", context.xdg_data_dir.as_ref()),
            ("<xdgConfig>", context.xdg_config_dir.as_ref()),
            ("<base>", context.install_dir.as_ref()),
            ("<root>", context.store_root.as_ref()),
            ("<home>", Some(&context.home_dir)),
        ]
    };
    let mut roots: Vec<(&'static str, String)> = roots
        .into_iter()
        .filter_map(|(token, root)| {
            root.filter(|r| !r.is_empty())
                .map(|r| (token, normalize_absolute_path(r, &context.platform)))
        })
        .collect();
    // A stable sort, longest root first (Array.prototype.sort is stable).
    roots.sort_by(|a, b| b.1.encode_utf16().count().cmp(&a.1.encode_utf16().count()));
    roots
}

fn allowed_tokens(platform: &str) -> &'static [&'static str] {
    if platform == "windows" {
        &[
            "<winAppData>",
            "<winLocalAppData>",
            "<winDocuments>",
            "<base>",
            "<root>",
            "<home>",
        ]
    } else {
        &["<xdgData>", "<xdgConfig>", "<base>", "<root>", "<home>"]
    }
}

struct Portable<'a> {
    token: &'static str,
    suffix: &'a str,
}

fn split_portable_path<'a>(value: &'a str, platform: &str) -> Result<Option<Portable<'a>>> {
    let Some(token) = allowed_tokens(platform)
        .iter()
        .find(|t| value.starts_with(**t))
    else {
        return Ok(None);
    };
    let suffix = &value[token.len()..];
    if !suffix.is_empty() && !suffix.starts_with('/') {
        return Err(err("cloud_save_custom_path_invalid"));
    }
    Ok(Some(Portable { token, suffix }))
}

fn has_glob_chars(value: &str) -> bool {
    value.contains(['*', '?', '[', ']', '{', '}'])
}

fn has_control_chars(value: &str) -> bool {
    value.chars().any(|c| (c as u32) <= 31)
}

fn assert_safe_relative_segments(relative: &str, platform: &str) -> Result<()> {
    if relative.is_empty() {
        return Ok(());
    }
    let trimmed = relative.trim_start_matches('/');
    let bad = trimmed.split('/').any(|segment| {
        segment.is_empty()
            || segment == "."
            || segment == ".."
            || (segment.contains('<') && segment != "<storeUserId>")
            || (segment.contains('>') && segment != "<storeUserId>")
            || (platform == "windows" && segment.contains(':'))
    });
    if bad {
        Err(err("cloud_save_custom_path_invalid"))
    } else {
        Ok(())
    }
}

fn assert_portable_path<'a>(portable: &'a str, platform: &str) -> Result<Portable<'a>> {
    let parsed = split_portable_path(portable, platform)?
        .ok_or_else(|| err("cloud_save_custom_path_invalid"))?;
    if portable.contains('\\')
        || portable.contains('\0')
        || has_control_chars(portable)
        || has_glob_chars(portable)
    {
        return Err(err("cloud_save_custom_path_invalid"));
    }
    assert_safe_relative_segments(parsed.suffix, platform)?;
    Ok(parsed)
}

fn assert_safe_segments(absolute: &str, platform: &str) -> Result<()> {
    if absolute.contains('\0')
        || has_control_chars(absolute)
        || absolute.contains('<')
        || absolute.contains('>')
        || has_glob_chars(absolute)
    {
        return Err(err("cloud_save_custom_path_invalid"));
    }
    let without_root = if platform == "windows" {
        absolute.get(3..).unwrap_or("")
    } else {
        absolute.get(1..).unwrap_or("")
    };
    assert_safe_relative_segments(without_root, platform)
}

fn assert_absolute_path(absolute: &str, platform: &str) -> Result<()> {
    if platform == "windows" {
        let b = absolute.as_bytes();
        let ok = b.len() > 3 && b[0].is_ascii_uppercase() && b[1] == b':' && b[2] == b'/';
        if !ok
            || absolute.starts_with("//")
            || absolute.starts_with("\\\\")
            || absolute.starts_with("//?/")
        {
            return Err(err("cloud_save_custom_path_must_be_local_absolute"));
        }
    } else if !absolute.starts_with('/') || absolute.starts_with("//") {
        return Err(err("cloud_save_custom_path_must_be_local_absolute"));
    }
    assert_safe_segments(absolute, platform)
}

fn path_key(value: &str, platform: &str) -> String {
    let normalized = normalize_absolute_path(value, platform);
    if platform == "linux" {
        normalized
    } else {
        normalized.to_lowercase()
    }
}

pub fn is_same_or_child(candidate: &str, root: &str, platform: &str) -> bool {
    let candidate = path_key(candidate, platform);
    let root = path_key(root, platform);
    candidate == root || candidate.starts_with(&format!("{}/", trim_trailing_forward(&root)))
}

fn portable_path_from_absolute(absolute: &str, context: &CustomPathContext) -> String {
    for (token, root) in portable_token_roots(context) {
        if !is_same_or_child(absolute, &root, &context.platform) {
            continue;
        }
        let suffix = absolute.get(root.len()..).unwrap_or("");
        let portable = format!("{token}{suffix}");
        let mut segments: Vec<String> = portable.split('/').map(str::to_string).collect();
        if let Some(index) = segments
            .iter()
            .position(|s| context.store_user_ids.contains(s))
        {
            segments[index] = "<storeUserId>".into();
        }
        return segments.join("/");
    }
    absolute.to_string()
}

pub fn legacy_path_hint(raw_path: &str) -> Option<String> {
    let encoded = raw_path.strip_prefix(PREFIX)?;
    let (platform, marker) = PLATFORM_MARKERS
        .iter()
        .find(|(_, m)| encoded.starts_with(*m))?;
    let encoded_path = &encoded[marker.len()..];
    if encoded_path.is_empty() || encoded_path.starts_with('<') {
        return None;
    }
    let normalized = normalize_absolute_path(encoded_path, platform);
    assert_absolute_path(&normalized, platform).ok()?;
    (format!("{PREFIX}{marker}{normalized}") == raw_path).then_some(normalized)
}

pub fn is_legacy_raw_path(raw_path: &str) -> bool {
    legacy_path_hint(raw_path).is_some()
}

fn portable_windows_profile_path(profile_path: &str) -> String {
    let suffix = if profile_path.starts_with('/') {
        profile_path.to_string()
    } else {
        format!("/{profile_path}")
    };
    let lower = suffix.to_lowercase();
    let replace = |prefix_len: usize, token: &str| format!("{token}{}", &suffix[prefix_len..]);
    let is_prefix = |prefix: &str| lower == prefix || lower.starts_with(&format!("{prefix}/"));
    if is_prefix("/appdata/roaming") {
        return replace("/AppData/Roaming".len(), "<winAppData>");
    }
    if is_prefix("/application data") {
        return replace("/Application Data".len(), "<winAppData>");
    }
    if is_prefix("/appdata/local") {
        return replace("/AppData/Local".len(), "<winLocalAppData>");
    }
    if is_prefix("/local settings/application data") {
        return replace(
            "/Local Settings/Application Data".len(),
            "<winLocalAppData>",
        );
    }
    if is_prefix("/documents") {
        return replace("/Documents".len(), "<winDocuments>");
    }
    if is_prefix("/my documents") {
        return replace("/My Documents".len(), "<winDocuments>");
    }
    format!("<home>{}", if suffix == "/" { "" } else { &suffix })
}

fn portable_windows_path_from_wine_absolute(
    absolute: &str,
    context: &CustomPathContext,
) -> Option<String> {
    if !context.windows_compatibility {
        return None;
    }
    let platform = context.platform.as_str();
    let profile = normalize_absolute_path(context.wine_user_profile_path.as_deref()?, platform);
    if !is_same_or_child(absolute, &profile, platform) {
        return None;
    }
    let relative = absolute
        .get(profile.len()..)
        .unwrap_or("")
        .trim_start_matches('/');
    Some(portable_windows_profile_path(relative))
}

fn selected_store_user_id(absolute: &str, context: &CustomPathContext) -> Option<String> {
    let segments: std::collections::HashSet<&str> = absolute.split('/').collect();
    context
        .store_user_ids
        .iter()
        .find(|id| segments.contains(id.as_str()))
        .cloned()
}

fn store_user_for(context: &CustomPathContext) -> Option<&String> {
    context
        .preferred_store_user_id
        .as_ref()
        .or(context.store_user_ids.first())
}

fn resolve_native_portable_path(portable: &str, context: &CustomPathContext) -> Result<String> {
    let Some(parsed) = split_portable_path(portable, &context.platform)? else {
        return Ok(portable.to_string());
    };
    assert_portable_path(portable, &context.platform)?;
    let root = portable_token_roots(context)
        .into_iter()
        .find(|(token, _)| *token == parsed.token)
        .map(|(_, root)| root)
        .ok_or_else(|| err("cloud_save_custom_path_token_unavailable"))?;
    let store_user = store_user_for(context);
    if parsed.suffix.contains("<storeUserId>") && store_user.is_none() {
        return Err(err("cloud_save_custom_path_store_user_unavailable"));
    }
    let joined = format!("{root}{}", parsed.suffix).replace(
        "<storeUserId>",
        store_user.map(String::as_str).unwrap_or("<storeUserId>"),
    );
    Ok(normalize_absolute_path(&joined, &context.platform))
}

fn resolve_windows_portable_path_in_wine(
    portable: &str,
    context: &CustomPathContext,
) -> Result<String> {
    if !context.windows_compatibility {
        return Err(err("cloud_save_custom_path_foreign_platform"));
    }
    if context.wine_prefix_path.is_none() {
        return Err(err("cloud_save_custom_path_wine_prefix_unavailable"));
    }
    let Some(profile) = &context.wine_user_profile_path else {
        return Err(err("cloud_save_custom_path_wine_profile_unavailable"));
    };
    if split_portable_path(portable, "windows")?.is_none() {
        return Err(err("cloud_save_custom_path_non_portable"));
    }
    let parsed = assert_portable_path(portable, "windows")?;
    let home = normalize_absolute_path(profile, &context.platform);
    let root = match parsed.token {
        "<home>" => Some(home.clone()),
        "<base>" => context.install_dir.clone(),
        "<root>" => context.store_root.clone(),
        "<winAppData>" => Some(posix_join(&home, "AppData/Roaming")),
        "<winLocalAppData>" => Some(posix_join(&home, "AppData/Local")),
        "<winDocuments>" => Some(posix_join(&home, "Documents")),
        _ => None,
    }
    .ok_or_else(|| err("cloud_save_custom_path_token_unavailable"))?;
    let store_user = store_user_for(context);
    if parsed.suffix.contains("<storeUserId>") && store_user.is_none() {
        return Err(err("cloud_save_custom_path_store_user_unavailable"));
    }
    let joined = format!("{root}{}", parsed.suffix).replace(
        "<storeUserId>",
        store_user.map(String::as_str).unwrap_or("<storeUserId>"),
    );
    Ok(normalize_absolute_path(&joined, &context.platform))
}

fn protected_roots(platform: &str, absolute: &str) -> Vec<String> {
    if platform == "windows" {
        let drive = absolute.get(0..2).unwrap_or("C:");
        let mut roots: Vec<String> = vec![
            format!("{drive}/Windows"),
            format!("{drive}/Program Files"),
            format!("{drive}/Program Files (x86)"),
            format!("{drive}/ProgramData"),
        ];
        for var in [
            "SystemRoot",
            "WINDIR",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
        ] {
            if let Ok(value) = std::env::var(var) {
                if !value.is_empty() {
                    roots.push(value);
                }
            }
        }
        return roots
            .into_iter()
            .map(|r| normalize_absolute_path(&r, platform))
            .collect();
    }
    let mut roots: Vec<String> = [
        "/bin", "/boot", "/dev", "/etc", "/lib", "/lib64", "/proc", "/root", "/run", "/sbin",
        "/sys", "/usr",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if platform == "mac" {
        roots.extend(
            ["/Applications", "/Library", "/System", "/private"]
                .iter()
                .map(|s| s.to_string()),
        );
    }
    roots
}

fn assert_not_protected(
    absolute: &str,
    platform: &str,
    context: Option<&CustomPathContext>,
) -> Result<()> {
    let known_game_location = context.is_some_and(|c| {
        c.install_dir
            .as_deref()
            .is_some_and(|d| is_same_or_child(absolute, d, platform))
            || c.store_root.as_deref().is_some_and(|root| {
                path_key(absolute, platform) != path_key(root, platform)
                    && is_same_or_child(absolute, root, platform)
            })
    });
    if known_game_location {
        return Ok(());
    }
    let filesystem_root = if platform == "windows" {
        let b = absolute.as_bytes();
        b.len() == 3 && b[0].is_ascii_uppercase() && b[1] == b':' && b[2] == b'/'
    } else {
        absolute == "/"
    };
    if filesystem_root
        || protected_roots(platform, absolute)
            .iter()
            .any(|root| is_same_or_child(absolute, root, platform))
    {
        return Err(err("cloud_save_custom_path_protected"));
    }
    Ok(())
}

struct Encoded {
    normalized_encoded_path: String,
    normalized_path: Option<String>,
    portable: bool,
}

fn parse_encoded(raw_path: &str, encoded_path: &str, platform: &str) -> Result<Encoded> {
    let explicit_absolute = encoded_path.strip_prefix(ABSOLUTE_MARKER);
    let portable = if explicit_absolute.is_none() {
        split_portable_path(encoded_path, platform)?
    } else {
        None
    };
    if portable.is_none() && explicit_absolute.is_none() {
        return Err(err(if is_legacy_raw_path(raw_path) {
            "cloud_save_custom_path_legacy"
        } else {
            "cloud_save_custom_path_invalid"
        }));
    }
    if let Some(portable) = portable {
        let normalized = format!(
            "{}{}",
            portable.token,
            trim_trailing_separators(portable.suffix, platform)
        );
        assert_portable_path(&normalized, platform)?;
        return Ok(Encoded {
            normalized_encoded_path: normalized,
            normalized_path: None,
            portable: true,
        });
    }
    let normalized = normalize_absolute_path(explicit_absolute.unwrap_or_default(), platform);
    assert_absolute_path(&normalized, platform)?;
    Ok(Encoded {
        normalized_encoded_path: format!("{ABSOLUTE_MARKER}{normalized}"),
        normalized_path: Some(normalized),
        portable: false,
    })
}

pub fn decode(raw_path: &str, context: &CustomPathContext) -> Result<CustomPath> {
    let encoded = raw_path
        .strip_prefix(PREFIX)
        .ok_or_else(|| err("cloud_save_custom_path_invalid_prefix"))?;
    let (platform, marker) = PLATFORM_MARKERS
        .iter()
        .find(|(_, m)| encoded.starts_with(*m))
        .ok_or_else(|| err("cloud_save_custom_path_invalid_platform"))?;
    let encoded_path = &encoded[marker.len()..];
    let parsed = parse_encoded(raw_path, encoded_path, platform)?;
    let decoded = if *platform == context.platform {
        if parsed.portable {
            resolve_native_portable_path(&parsed.normalized_encoded_path, context)?
        } else {
            parsed.normalized_path.clone().unwrap_or_default()
        }
    } else {
        if *platform != "windows" || !context.windows_compatibility {
            return Err(err("cloud_save_custom_path_foreign_platform"));
        }
        if !parsed.portable {
            return Err(err("cloud_save_custom_path_non_portable"));
        }
        resolve_windows_portable_path_in_wine(&parsed.normalized_encoded_path, context)?
    };
    assert_absolute_path(&decoded, &context.platform)?;
    assert_not_protected(&decoded, &context.platform, Some(context))?;
    if format!("{PREFIX}{marker}{}", parsed.normalized_encoded_path) != raw_path {
        return Err(err("cloud_save_custom_path_not_canonical"));
    }
    let store_user_id = parsed
        .normalized_encoded_path
        .contains("<storeUserId>")
        .then(|| store_user_for(context).cloned())
        .flatten();
    Ok(CustomPath {
        raw_path: raw_path.to_string(),
        path: decoded,
        platform: platform.to_string(),
        store_user_id,
        kind: None,
    })
}

pub fn encode(absolute_path: &str, context: &CustomPathContext) -> Result<CustomPath> {
    let platform = context.platform.as_str();
    let normalized = normalize_absolute_path(absolute_path, platform);
    assert_absolute_path(&normalized, platform)?;
    assert_not_protected(&normalized, platform, Some(context))?;
    let portable_wine = portable_windows_path_from_wine_absolute(&normalized, context);
    let inside_prefix = context.windows_compatibility
        && context
            .wine_prefix_path
            .as_deref()
            .is_some_and(|p| is_same_or_child(&normalized, p, platform));
    let windows_host = (context.windows_compatibility
        && (context
            .install_dir
            .as_deref()
            .is_some_and(|d| is_same_or_child(&normalized, d, platform))
            || context
                .store_root
                .as_deref()
                .is_some_and(|r| is_same_or_child(&normalized, r, platform))))
    .then(|| portable_path_from_absolute(&normalized, context));
    let host_is_base_or_root = windows_host
        .as_deref()
        .is_some_and(|p| p.starts_with("<base>") || p.starts_with("<root>"));
    if inside_prefix && portable_wine.is_none() && !host_is_base_or_root {
        return Err(err(if context.wine_user_profile_path.is_some() {
            "cloud_save_custom_path_non_portable"
        } else {
            "cloud_save_custom_path_wine_profile_unavailable"
        }));
    }
    let store_user_id = selected_store_user_id(&normalized, context);
    let with_preferred = CustomPathContext {
        preferred_store_user_id: store_user_id.clone(),
        ..context.clone()
    };
    if portable_wine.is_some() || host_is_base_or_root {
        let portable = portable_wine.or(windows_host).unwrap_or_default();
        let raw_path = format!("{PREFIX}<windows>{portable}");
        let decoded = decode(&raw_path, &with_preferred)?;
        return Ok(CustomPath {
            path: normalized,
            store_user_id: store_user_id.or(decoded.store_user_id.clone()),
            ..decoded
        });
    }
    let portable = portable_path_from_absolute(&normalized, context);
    let encoded = if portable.starts_with('<') {
        portable
    } else {
        format!("{ABSOLUTE_MARKER}{portable}")
    };
    let decoded = decode(
        &format!("{PREFIX}{}{encoded}", marker_for(platform)),
        &with_preferred,
    )?;
    Ok(CustomPath {
        store_user_id: store_user_id.or(decoded.store_user_id.clone()),
        ..decoded
    })
}

pub fn bind_to_local_path(
    raw_path: &str,
    local_path: &str,
    context: &CustomPathContext,
) -> Result<CustomPath> {
    if !raw_path.starts_with(PREFIX) {
        return Err(err("cloud_save_custom_path_invalid_prefix"));
    }
    let normalized = normalize_absolute_path(local_path, &context.platform);
    let local = encode(&normalized, context)?;
    Ok(CustomPath {
        raw_path: raw_path.to_string(),
        path: normalized,
        platform: local.platform,
        store_user_id: local.store_user_id,
        kind: None,
    })
}

fn find_existing_ancestor(path: &str, platform: &str) -> Result<String> {
    let mut existing = path.to_string();
    loop {
        match std::fs::symlink_metadata(&existing) {
            Ok(_) => return Ok(existing),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let parent = if platform == "windows" {
                    let trimmed = existing.trim_end_matches(['/', '\\']);
                    match trimmed.rfind(['/', '\\']) {
                        Some(i) if i >= 2 => {
                            if i == 2 {
                                trimmed[..=i].to_string()
                            } else {
                                trimmed[..i].to_string()
                            }
                        }
                        _ => existing.clone(),
                    }
                } else {
                    crate::paths::dirname(&existing)
                };
                if parent == existing {
                    return Err(err("cloud_save_custom_path_parent_unavailable"));
                }
                existing = parent;
            }
            Err(error) => return Err(Error::new(error.to_string())),
        }
    }
}

/// The nearest existing ancestor must resolve to itself (no symlinks or
/// junctions on the way) and be writable.
fn assert_no_symlink_ancestor(custom: &CustomPath, context: &CustomPathContext) -> Result<()> {
    let platform = context.platform.as_str();
    let existing = find_existing_ancestor(&custom.path, platform)?;
    let canonical = crate::paths::realpath(&existing)
        .ok_or_else(|| err("cloud_save_custom_path_unreadable"))?;
    let canonical = normalize_absolute_path(&canonical, platform);
    // Steam's files, with the login, are never saves
    if hydra_db::paths::is_in_mac_steam_client(std::path::Path::new(&canonical)) {
        return Err(err("cloud_save_custom_path_symlink_ancestor"));
    }
    if path_key(&canonical, platform) != path_key(&existing, platform) {
        let allowed: Vec<String> = if custom.platform == "windows" && context.windows_compatibility
        {
            [Some(&context.home_dir), context.wine_prefix_path.as_ref()]
                .into_iter()
                .flatten()
                .map(|r| crate::paths::realpath(r).unwrap_or_else(|| r.clone()))
                .collect()
        } else {
            Vec::new()
        };
        if !allowed
            .iter()
            .any(|root| is_same_or_child(&canonical, root, platform))
        {
            return Err(err("cloud_save_custom_path_symlink_ancestor"));
        }
    }
    let metadata = std::fs::metadata(&existing).map_err(|e| Error::new(e.to_string()))?;
    if metadata.permissions().readonly() && !metadata.is_dir() {
        return Err(Error::new("EACCES: permission denied"));
    }
    Ok(())
}

pub fn validate_bound_for_restore(
    raw_path: &str,
    local_path: &str,
    context: &CustomPathContext,
) -> Result<CustomPath> {
    let custom = bind_to_local_path(raw_path, local_path, context)?;
    assert_no_symlink_ancestor(&custom, context)?;
    Ok(custom)
}

pub fn canonicalize_selected(
    selected: &str,
    context: &CustomPathContext,
    kind: &str,
) -> Result<CustomPath> {
    let metadata = std::fs::metadata(selected).map_err(|e| Error::new(e.to_string()))?;
    if kind == "dir" && !metadata.is_dir() {
        return Err(err("cloud_save_custom_path_not_directory"));
    }
    if kind == "file" && !metadata.is_file() {
        return Err(err("cloud_save_custom_path_not_file"));
    }
    let normalized = normalize_absolute_path(&crate::paths::resolve(selected), &context.platform);
    let source = if portable_windows_path_from_wine_absolute(&normalized, context).is_some() {
        normalized
    } else {
        crate::paths::realpath(selected).ok_or_else(|| err("cloud_save_custom_path_unreadable"))?
    };
    let custom = encode(&source, context)?;
    assert_no_symlink_ancestor(&custom, context)?;
    Ok(CustomPath {
        kind: Some(kind.to_string()),
        ..custom
    })
}

/// `None` for another platform's path.
pub fn validate_for_restore(
    raw_path: &str,
    context: &CustomPathContext,
) -> Result<Option<CustomPath>> {
    match decode(raw_path, context) {
        Ok(custom) => {
            assert_no_symlink_ancestor(&custom, context)?;
            Ok(Some(custom))
        }
        Err(error) if error.is("cloud_save_custom_path_foreign_platform") => Ok(None),
        Err(error) => Err(error),
    }
}

/// `\.(?:srm|rtc|sav|SAVESTAT(?:\.zst|\.gz)?|state(?:\d+|\.auto)?(?:\.png)?)$`
/// (case-insensitive).
fn is_known_save_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let known = |s: &str| {
        if matches!(
            s,
            "srm" | "rtc" | "sav" | "savestat" | "savestat.zst" | "savestat.gz"
        ) {
            return true;
        }
        let Some(rest) = s.strip_prefix("state") else {
            return false;
        };
        let rest = rest.strip_suffix(".png").unwrap_or(rest);
        rest == ".auto" || rest.bytes().all(|b| b.is_ascii_digit())
    };
    lower
        .match_indices('.')
        .any(|(i, _)| known(&lower[i + 1..]))
}

/// Old snapshots have no custom path kind; only an emulator game's single,
/// known save file is a file.
pub fn infer_kind(
    raw_path: &str,
    relative_paths: &[&str],
    shop: &str,
    platform: Option<&str>,
    stored: Option<&str>,
) -> String {
    if let Some(kind) = stored {
        return kind.to_string();
    }
    if crate::eligibility::emulator_provider(shop, platform).is_none() || relative_paths.len() != 1
    {
        return "dir".into();
    }
    let leaf = raw_path.rsplit('/').next().unwrap_or_default();
    if !leaf.is_empty() && is_known_save_file(leaf) && relative_paths[0] == leaf {
        "file".into()
    } else {
        "dir".into()
    }
}
