use std::collections::HashSet;
use std::path::Path;

use super::candidates::{native_paths, normalize_candidate, steam_proton_paths, wine_paths};
use super::custom::{decode_custom_path, CUSTOM_PATH_PREFIX};
use super::tokens::{has_unresolved_placeholder, tokens_in_path, uses_windows_profile};
use super::types::{PathResolutionContext, ResolvedCloudSavePath};

pub struct ResolvedPath {
    pub paths: Vec<ResolvedCloudSavePath>,
    pub unresolved_tokens: Vec<String>,
}

fn collect_paths(
    paths: &mut Vec<ResolvedCloudSavePath>,
    seen: &mut HashSet<(String, bool)>,
    candidates: Vec<String>,
    case_sensitive: bool,
    dynamic: bool,
) {
    for path in candidates {
        if has_unresolved_placeholder(&path) {
            continue;
        }

        if seen.insert((path.clone(), case_sensitive)) {
            paths.push(ResolvedCloudSavePath {
                path,
                case_sensitive,
                dynamic,
                scan_root: None,
            });
        }
    }
}

fn collect_native_paths(
    paths: &mut Vec<ResolvedCloudSavePath>,
    seen: &mut HashSet<(String, bool)>,
    raw_path: &str,
    context: &PathResolutionContext,
    root: Option<&str>,
    dynamic: bool,
) {
    collect_paths(
        paths,
        seen,
        native_paths(raw_path, context, root),
        context.platform == "linux",
        dynamic,
    );
}

fn collect_wine_paths(
    paths: &mut Vec<ResolvedCloudSavePath>,
    seen: &mut HashSet<(String, bool)>,
    raw_path: &str,
    context: &PathResolutionContext,
    prefix: &str,
) {
    collect_paths(
        paths,
        seen,
        wine_paths(raw_path, context, prefix),
        false,
        true,
    );
}

fn collect_steam_root_paths(
    paths: &mut Vec<ResolvedCloudSavePath>,
    seen: &mut HashSet<(String, bool)>,
    raw_path: &str,
    context: &PathResolutionContext,
    root: &str,
    dynamic: bool,
) {
    if context.platform == "linux" && context.shop == "steam" {
        collect_paths(
            paths,
            seen,
            steam_proton_paths(raw_path, context, root),
            false,
            dynamic,
        );
    }

    collect_native_paths(paths, seen, raw_path, context, Some(root), dynamic);
}

fn is_glob_segment(segment: &str) -> bool {
    segment.contains(['*', '?', '[', '{'])
}

pub(crate) fn glob_base_path(raw_path: &str) -> Option<String> {
    let normalized = normalize_candidate(raw_path);
    let segments = normalized.split('/').collect::<Vec<_>>();
    let first_glob = segments
        .iter()
        .position(|segment| is_glob_segment(segment))?;

    Some(match first_glob {
        0 => ".".to_string(),
        index => segments[..index].join("/"),
    })
}

fn is_absolute_candidate(path: &str, platform: &str) -> bool {
    if Path::new(path).is_absolute() {
        return true;
    }
    if platform == "windows" {
        let bytes = path.as_bytes();
        return (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/')
            || path.starts_with("//");
    }

    path.starts_with('/')
}

fn assign_scan_roots(paths: &mut [ResolvedCloudSavePath], roots: &[ResolvedCloudSavePath]) {
    for candidate in paths {
        candidate.scan_root = roots
            .iter()
            .filter(|root| {
                candidate.path == root.path
                    || candidate
                        .path
                        .starts_with(&format!("{}/", root.path.trim_end_matches('/')))
            })
            .max_by_key(|root| root.path.len())
            .map(|root| root.path.clone());
    }
}

fn resolve_standard_path(raw_path: &str, context: &PathResolutionContext) -> ResolvedPath {
    let raw_path = normalize_candidate(raw_path)
        .replace("*<storeUserId>", "<storeUserId>")
        .replace("<storeUserId>*", "<storeUserId>");
    let store_user_dynamic = raw_path.contains("<storeUserId>");
    let mut paths = Vec::new();
    let mut seen = HashSet::new();

    if context.windows_compatibility {
        if let Some(prefix) = &context.wine_prefix_path {
            // This is the prefix Hydra passes to the launcher. Other Proton
            // prefixes are independent environments, not mirrors of it.
            collect_wine_paths(&mut paths, &mut seen, &raw_path, context, prefix);

            // Keep store-root expansion for rules that use <root>, but bind
            // Windows profile paths to the exact launcher prefix.
            if !uses_windows_profile(&raw_path) {
                if let Some(root) = &context.derived_steam_root {
                    collect_native_paths(
                        &mut paths,
                        &mut seen,
                        &raw_path,
                        context,
                        Some(root),
                        store_user_dynamic,
                    );
                }
                if let Some(root) = &context.configured_steam_root {
                    collect_native_paths(
                        &mut paths,
                        &mut seen,
                        &raw_path,
                        context,
                        Some(root),
                        store_user_dynamic,
                    );
                }
            }
        } else {
            // Compatibility callers without a known launcher prefix may still
            // derive Proton's active prefix from the executable's Steam root.
            if let Some(root) = &context.derived_steam_root {
                collect_steam_root_paths(
                    &mut paths,
                    &mut seen,
                    &raw_path,
                    context,
                    root,
                    store_user_dynamic,
                );
            }
            if let Some(root) = &context.configured_steam_root {
                collect_steam_root_paths(
                    &mut paths,
                    &mut seen,
                    &raw_path,
                    context,
                    root,
                    store_user_dynamic,
                );
            }
            collect_native_paths(
                &mut paths,
                &mut seen,
                &raw_path,
                context,
                None,
                store_user_dynamic,
            );
        }
    } else {
        collect_native_paths(
            &mut paths,
            &mut seen,
            &raw_path,
            context,
            None,
            store_user_dynamic,
        );
        if let Some(root) = &context.derived_steam_root {
            collect_native_paths(
                &mut paths,
                &mut seen,
                &raw_path,
                context,
                Some(root),
                store_user_dynamic,
            );
        }
        if let Some(root) = &context.configured_steam_root {
            collect_native_paths(
                &mut paths,
                &mut seen,
                &raw_path,
                context,
                Some(root),
                store_user_dynamic,
            );
        }
    }

    paths.retain(|candidate| is_absolute_candidate(&candidate.path, &context.platform));

    if let Some(raw_scan_root) = glob_base_path(&raw_path) {
        let roots = resolve_path(&raw_scan_root, context).paths;
        assign_scan_roots(&mut paths, &roots);
    }

    let unresolved_tokens = if paths.is_empty() {
        let tokens = tokens_in_path(&raw_path);
        if tokens.is_empty() {
            vec!["cloud_save_relative_path".to_string()]
        } else {
            tokens
        }
    } else {
        Vec::new()
    };

    ResolvedPath {
        paths,
        unresolved_tokens,
    }
}

fn unresolved_custom_path(error: &str) -> ResolvedPath {
    ResolvedPath {
        paths: vec![],
        unresolved_tokens: vec![error.to_string()],
    }
}

fn resolve_custom_path(raw_path: &str, context: &PathResolutionContext) -> ResolvedPath {
    let decoded = match decode_custom_path(raw_path) {
        Some(Ok(decoded)) => decoded,
        Some(Err(error)) => return unresolved_custom_path(&error),
        None => return unresolved_custom_path("cloud_save_custom_path_invalid"),
    };
    if decoded.platform == "windows" {
        if context.platform != "windows"
            && !(context.platform == "linux" && context.windows_compatibility)
        {
            return unresolved_custom_path("cloud_save_custom_path_foreign_platform");
        }
        if context.platform == "linux" && !decoded.path.starts_with('<') {
            return unresolved_custom_path("cloud_save_custom_path_non_portable");
        }
        if context.platform == "linux" && decoded.path.starts_with("<root>") {
            let mut paths = Vec::new();
            let mut seen = HashSet::new();
            if let Some(root) = &context.derived_steam_root {
                collect_native_paths(
                    &mut paths,
                    &mut seen,
                    &decoded.path,
                    context,
                    Some(root),
                    decoded.path.contains("<storeUserId>"),
                );
            }
            if let Some(root) = &context.configured_steam_root {
                collect_native_paths(
                    &mut paths,
                    &mut seen,
                    &decoded.path,
                    context,
                    Some(root),
                    decoded.path.contains("<storeUserId>"),
                );
            }
            return ResolvedPath {
                unresolved_tokens: paths
                    .is_empty()
                    .then(|| tokens_in_path(&decoded.path))
                    .unwrap_or_default(),
                paths,
            };
        }
        if decoded.path.starts_with('<') {
            return resolve_standard_path(&decoded.path, context);
        }
    }

    if decoded.platform != context.platform {
        return unresolved_custom_path("cloud_save_custom_path_foreign_platform");
    }

    if decoded.path.starts_with('<') {
        return resolve_standard_path(&decoded.path, context);
    }
    let candidates = vec![decoded.path.clone()];
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    collect_paths(
        &mut paths,
        &mut seen,
        candidates,
        context.platform == "linux",
        false,
    );
    let unresolved_tokens = paths
        .is_empty()
        .then(|| tokens_in_path(&decoded.path))
        .unwrap_or_default();
    ResolvedPath {
        paths,
        unresolved_tokens,
    }
}

pub fn resolve_path(raw_path: &str, context: &PathResolutionContext) -> ResolvedPath {
    if raw_path.starts_with(CUSTOM_PATH_PREFIX) {
        resolve_custom_path(raw_path, context)
    } else {
        resolve_standard_path(raw_path, context)
    }
}
