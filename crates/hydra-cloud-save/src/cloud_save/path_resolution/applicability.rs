use crate::cloud_save::manifest::types::CloudSaveRuleCondition;

use super::types::PathResolutionContext;

pub const FOREIGN_ENVIRONMENT_TOKEN: &str = "cloud_save_foreign_environment";

const WINDOWS_ONLY_TOKENS: [&str; 9] = [
    "<winAppData>",
    "%APPDATA%",
    "<winLocalAppData>",
    "%LOCALAPPDATA%",
    "<winDocuments>",
    "<winPublic>",
    "<winProgramData>",
    "<winDir>",
    "<windows>",
];
const UNIX_ONLY_TOKENS: [&str; 2] = ["<xdgData>", "<xdgConfig>"];

fn normalized_os(value: &str) -> &'static str {
    match value.to_ascii_lowercase().as_str() {
        "mac" | "macos" | "osx" => "mac",
        "windows" | "win" => "windows",
        "linux" => "linux",
        _ => "unknown",
    }
}

fn effective_os(context: &PathResolutionContext) -> &'static str {
    if context.windows_compatibility {
        "windows"
    } else {
        normalized_os(&context.platform)
    }
}

pub fn rule_is_applicable(
    conditions: &[CloudSaveRuleCondition],
    context: &PathResolutionContext,
) -> bool {
    conditions.is_empty()
        || conditions.iter().any(|condition| {
            let os_matches = condition
                .os
                .as_deref()
                .map_or(true, |os| normalized_os(os) == effective_os(context));
            let store_matches = condition
                .store
                .as_deref()
                .map_or(true, |store| store.eq_ignore_ascii_case(&context.shop));
            os_matches && store_matches
        })
}

pub fn path_is_foreign_environment(raw_path: &str, context: &PathResolutionContext) -> bool {
    let effective_os = effective_os(context);
    if effective_os == "windows" {
        UNIX_ONLY_TOKENS
            .iter()
            .any(|token| raw_path.contains(token))
    } else {
        WINDOWS_ONLY_TOKENS
            .iter()
            .any(|token| raw_path.contains(token))
    }
}
