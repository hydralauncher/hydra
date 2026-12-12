use std::path::{Path, PathBuf};

use crate::{achievement_hook, universelan};

pub const HELPER: &str = "hydra-wine-helper.exe";
pub const HELPER_X86: &str = "hydra-wine-helper32.exe";
const PACKAGED_FOLDER: &str = "wine";
const BUILD_FOLDERS: [[&str; 3]; 2] = [
    ["binaries", "wine-helpers", "x64"],
    ["binaries", "wine-helpers", "x86"],
];

pub struct Plan {
    pub helper: PathBuf,
    pub environment: Vec<(String, String)>,
}

pub fn locate(name: &str) -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [
        folder.join(PACKAGED_FOLDER).join(name),
        folder.join("resources").join(PACKAGED_FOLDER).join(name),
    ]
    .into_iter()
    .chain(folder.ancestors().flat_map(|ancestor| {
        BUILD_FOLDERS.iter().map(move |parts| {
            parts
                .iter()
                .fold(ancestor.to_path_buf(), |path, part| path.join(part))
                .join(name)
        })
    }))
    .find(|path| path.is_file())
}

fn is_x86(root: &Path) -> bool {
    achievement_hook::X86_TARGETS
        .iter()
        .any(|target| achievement_hook::has_file(root, target))
}

pub fn plan(key: &str, executable: &str, hook_root: Option<&Path>) -> Option<Plan> {
    let x86 = hook_root.is_some_and(is_x86);
    let (helper_name, library_name, targets) = if x86 {
        (
            HELPER_X86,
            achievement_hook::HOOK_LIBRARY_X86,
            achievement_hook::X86_TARGETS.as_slice(),
        )
    } else {
        (
            HELPER,
            achievement_hook::HOOK_LIBRARY,
            achievement_hook::X64_TARGETS.as_slice(),
        )
    };
    let hook = hook_root.and_then(|_| {
        let library = locate(library_name);
        if library.is_none() {
            log::warn!("Achievement hook for {key}: {library_name} is missing");
        }
        library
    });
    let server = universelan::deployed_server(Path::new(executable));
    if hook.is_none() && server.is_none() {
        return None;
    }
    let helper_name = if hook.is_some() { helper_name } else { HELPER };
    let Some(helper) = locate(helper_name) else {
        log::warn!(
            "{helper_name} is missing: {key} starts without the achievement hook or UniverseLAN"
        );
        return None;
    };
    let mut environment = vec![("HYDRA_HELPER_GAME".to_string(), executable.to_string())];
    if let Some(logs) = achievement_hook::logs_folder() {
        environment.push((
            achievement_hook::LOGS_VARIABLE.into(),
            logs.to_string_lossy().into_owned(),
        ));
    }
    if let Some(library) = &hook {
        environment.push((
            "HYDRA_HELPER_HOOK".into(),
            library.to_string_lossy().into_owned(),
        ));
        environment.push(("HYDRA_HELPER_TARGETS".into(), targets.join(",")));
        if let Some(root) = hook_root {
            environment.push((
                "HYDRA_HELPER_ROOT".into(),
                root.to_string_lossy().into_owned(),
            ));
        }
    }
    if let Some(server) = &server {
        environment.push((
            "HYDRA_HELPER_SERVER".into(),
            server.to_string_lossy().into_owned(),
        ));
    }
    log::info!(
        "Starting {key} through {helper_name} (achievement hook {}, UniverseLAN {})",
        hook.is_some(),
        server.is_some()
    );
    Some(Plan {
        helper,
        environment,
    })
}
