use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hydra_db::{Db, keys};
use hydra_launch::overlay;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortPlatform {
    Windows,
    Linux,
    Macos,
}

impl PortPlatform {
    pub fn native() -> Self {
        if cfg!(windows) {
            PortPlatform::Windows
        } else if cfg!(target_os = "macos") {
            PortPlatform::Macos
        } else {
            PortPlatform::Linux
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PortPlatform::Windows => "win32",
            PortPlatform::Linux | PortPlatform::Macos => "linux",
        }
    }

    pub fn os(self) -> &'static str {
        match self {
            PortPlatform::Windows => "windows",
            PortPlatform::Linux => "linux",
            PortPlatform::Macos => "macos",
        }
    }

    pub fn from_os(os: &str) -> Self {
        match os {
            "windows" => PortPlatform::Windows,
            "macos" => PortPlatform::Macos,
            _ => PortPlatform::Linux,
        }
    }
}

static PROTON_PORTS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn runs_through_proton(executable: Option<&str>) -> bool {
    cfg!(target_os = "linux") && executable.is_some_and(|e| e.to_lowercase().ends_with(".exe"))
}

pub fn remember_port_runtime(slug: &str, executable: Option<&str>) {
    let mut ports = PROTON_PORTS.lock().unwrap_or_else(PoisonError::into_inner);
    let ports = ports.get_or_insert_with(HashSet::new);
    if runs_through_proton(executable) {
        ports.insert(slug.to_string());
    } else {
        ports.remove(slug);
    }
}

pub fn is_proton_port(slug: &str) -> bool {
    PROTON_PORTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|p| p.contains(slug))
}

pub fn port_platform(slug: &str) -> PortPlatform {
    if is_proton_port(slug) {
        PortPlatform::Windows
    } else {
        PortPlatform::native()
    }
}

fn prefix_game_id(slug: &str) -> String {
    format!("recompilation-{slug}")
}

fn compatibility(db: &Db, slug: &str) -> hydra_launch::Compatibility {
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    hydra_launch::compatibility_context(
        None,
        prefs.as_ref().and_then(Value::as_object),
        &prefix_game_id(slug),
    )
}

pub fn wine_prefix(db: &Db, slug: &str) -> Option<PathBuf> {
    compatibility(db, slug).wine_prefix
}

pub fn prepare_prefix(
    ctx: &hydra_cloud_save::Ctx,
    slug: &str,
) -> hydra_cloud_save::launch::PreparedPrefix {
    let context = compatibility(&ctx.db, slug);
    let prefix = context
        .wine_prefix
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    hydra_cloud_save::launch::prepare_prefix_for_cloud_save(
        ctx,
        prefix.as_deref(),
        |prefix| {
            hydra_launch::umu::prepare_prefix(
                Path::new(prefix),
                context.proton_path.as_deref(),
                Some(&prefix_game_id(slug)),
                None,
                context.proton_log,
            )
        },
        |prefix| {
            hydra_core::wine::resolve_prefix_path(prefix, &hydra_core::wine::home())
                .to_string_lossy()
                .into_owned()
        },
    )
}

pub fn port_wine_prefix(db: &Db, slug: &str) -> Option<PathBuf> {
    if is_proton_port(slug) {
        wine_prefix(db, slug)
    } else {
        None
    }
}

pub fn to_wine_path(host: &str) -> String {
    format!("Z:{}", host.replace('/', "\\"))
}

pub struct PrefixFolders {
    pub home: PathBuf,
    pub app_data: PathBuf,
    pub local_app_data: PathBuf,
}

pub fn prefix_folders(prefix: &Path) -> PrefixFolders {
    let users = prefix.join("drive_c").join("users");
    let profile = std::fs::read_dir(&users)
        .ok()
        .and_then(|entries| {
            let mut names: Vec<_> = entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.eq_ignore_ascii_case("public"))
                .collect();
            names.sort();
            names
                .iter()
                .find(|n| n.eq_ignore_ascii_case("steamuser"))
                .or(names.first())
                .cloned()
        })
        .unwrap_or_else(|| "steamuser".to_string());
    let home = users.join(profile);
    PrefixFolders {
        app_data: home.join("AppData").join("Roaming"),
        local_app_data: home.join("AppData").join("Local"),
        home,
    }
}

pub struct ProtonLaunch {
    pub pid: u32,
    pub exited: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(unix)]
pub fn launch(
    db: &Db,
    slug: &str,
    executable: &Path,
    args: &[String],
    env: &std::collections::BTreeMap<String, String>,
    overlay: Option<overlay::Prepared>,
) -> Result<ProtonLaunch, String> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let context = compatibility(db, slug);
    let launch_options = args
        .iter()
        .map(|a| {
            if a.contains('"') && a.contains('\'') {
                log::warn!("Proton launch argument has both quote kinds and may be split: {a}");
            }
            if a.contains('"') {
                format!("'{a}'")
            } else {
                format!("\"{a}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let options = hydra_launch::umu::LaunchOptions {
        wine_prefix: context.wine_prefix,
        proton_path: context.proton_path,
        game_id: Some(prefix_game_id(slug)),
        launch_options: (!launch_options.is_empty()).then_some(launch_options),
        proton_log: context.proton_log,
        preload: overlay.as_ref().and_then(overlay::Prepared::preload),
        extra_env: overlay::launch_environment(overlay.as_ref())
            .into_iter()
            .chain(env.iter().map(|(k, v)| (k.clone(), v.clone())))
            .collect(),
        ..Default::default()
    };
    let exited = Arc::new(AtomicBool::new(false));
    let flag = exited.clone();
    let pid = hydra_launch::umu::launch_executable_observed(
        &executable.to_string_lossy(),
        &options,
        Some(Box::new(move |_| flag.store(true, Ordering::SeqCst))),
    )
    .map_err(|e| e.message)?;
    if let Some(overlay) = overlay {
        overlay.started(Some(pid));
    }
    Ok(ProtonLaunch { pid, exited })
}

#[cfg(not(unix))]
pub fn launch(
    _db: &Db,
    _slug: &str,
    _executable: &Path,
    _args: &[String],
    _env: &std::collections::BTreeMap<String, String>,
    _overlay: Option<overlay::Prepared>,
) -> Result<ProtonLaunch, String> {
    Err("Proton runs on Linux only".into())
}
