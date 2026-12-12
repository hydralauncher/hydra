//! Downloading RetroArch itself: the install options (the latest stable
//! build on the libretro buildbot), the download and the swap (the new build
//! replaces `<downloads>/RetroArch`, keeping the files only the old one had).

use std::fs;
use std::path::{Path, PathBuf};

use hydra_db::Db;

use crate::config::{self, RetroArchConfig};
use crate::install::{InstallOption, InstallProgress};
use crate::{detect, known};

const BUILDBOT_BASE: &str = "https://buildbot.libretro.com";

/// An [`InstallOption`] for "retroarch" (no channel and no release page).
fn archive_option(
    id: &str,
    kind: &'static str,
    version: Option<String>,
    url: String,
) -> InstallOption {
    InstallOption {
        id: id.into(),
        binary: "retroarch".into(),
        kind,
        channel: None,
        download_url: Some(url),
        file_name: Some("RetroArch.7z".into()),
        version,
        html_url: None,
        link_url: None,
        link_kind: None,
    }
}

/// The versions in the buildbot's stable index (`href="1.19.1/"` or
/// `href="/stable/1.19.1/"`), the newest last.
pub fn parse_stable_versions(html: &str) -> Vec<String> {
    let mut versions: Vec<String> = Vec::new();
    for (index, _) in html.match_indices("href=\"") {
        let rest = &html[index + 6..];
        let rest = rest.strip_prefix("/stable/").unwrap_or(rest);
        let Some(end) = rest.find('"') else {
            continue;
        };
        let Some(version) = rest[..end].strip_suffix('/') else {
            continue;
        };
        let parts: Vec<&str> = version.split('.').collect();
        if (2..=3).contains(&parts.len())
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        {
            versions.push(version.to_string());
        }
    }
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    versions.sort_by(|a, b| {
        let (pa, pb) = (parts(a), parts(b));
        (0..pa.len().max(pb.len()))
            .map(|i| pa.get(i).unwrap_or(&0).cmp(pb.get(i).unwrap_or(&0)))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    versions
}

fn latest_stable_version(client: &reqwest::blocking::Client) -> Option<String> {
    let html = client
        .get(format!("{BUILDBOT_BASE}/stable/"))
        .header("User-Agent", "HydraLauncher")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .ok()
        .filter(|r| r.status().is_success())?
        .text()
        .ok()?;
    parse_stable_versions(&html).pop()
}

/// The stable build's archive, else the nightly one.
fn archive_url(version: Option<&str>, platform: &str) -> String {
    match version {
        Some(v) => format!("{BUILDBOT_BASE}/stable/{v}/{platform}/x86_64/RetroArch.7z"),
        None => format!("{BUILDBOT_BASE}/nightly/{platform}/x86_64/RetroArch.7z"),
    }
}

/// The buildbot's archive on Windows and Linux (x64), Flathub and the AUR on
/// Linux; none elsewhere.
pub fn resolve_options(client: &reqwest::blocking::Client) -> Vec<InstallOption> {
    let arm = cfg!(target_arch = "aarch64");
    if cfg!(windows) {
        if arm {
            return Vec::new();
        }
        let version = latest_stable_version(client);
        let url = archive_url(version.as_deref(), "windows");
        return vec![archive_option(
            "retroarch-windows-archive",
            "windows-archive",
            version,
            url,
        )];
    }
    if cfg!(target_os = "linux") {
        let mut options = Vec::new();
        if !arm {
            let version = latest_stable_version(client);
            let url = archive_url(version.as_deref(), "linux");
            options.push(archive_option(
                "retroarch-linux-appimage",
                "linux-appimage",
                version,
                url,
            ));
        }
        options.push(InstallOption::link(
            "retroarch-flatpak",
            "retroarch",
            "flatpak",
            "https://flathub.org/apps/org.libretro.RetroArch",
        ));
        options.push(InstallOption::link(
            "retroarch-aur",
            "retroarch",
            "aur",
            "https://aur.archlinux.org/packages/retroarch-git",
        ));
        return options;
    }
    Vec::new()
}

/// Depth-first, the first file `matches` takes.
fn find_file(root: &Path, matches: impl Fn(&str) -> bool) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else if matches(&entry.file_name().to_string_lossy().to_lowercase()) {
                return Some(path);
            }
        }
    }
    None
}

/// Copies `from` into `to`: only what `to` lacks.
fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_missing(&entry.path(), &target)?;
        } else if !target.exists() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// `staging` becomes `target` (the old target's extra files copied back),
/// then `commit`; on a failure the old target comes back.
pub fn swap_directory<T>(
    staging: &Path,
    target: &Path,
    commit: impl FnOnce() -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|_| "install_failed")?;
    }
    let backup = PathBuf::from(format!("{}.backup", target.display()));
    let _ = fs::remove_dir_all(&backup);
    let had_previous = target.exists();
    if had_previous {
        fs::rename(target, &backup).map_err(|_| "install_failed")?;
    }
    let result = (|| {
        fs::rename(staging, target).map_err(|_| "install_failed")?;
        if had_previous {
            copy_missing(&backup, target).map_err(|_| "install_failed")?;
        }
        commit()
    })();
    match result {
        Ok(value) => {
            let _ = fs::remove_dir_all(&backup);
            Ok(value)
        }
        Err(reason) => {
            let _ = fs::remove_dir_all(target);
            if had_previous {
                let _ = fs::rename(&backup, target);
            }
            Err(reason)
        }
    }
}

/// The archive from the buildbot, extracted next to `<downloads>/RetroArch`
/// and swapped in; the executable is saved as RetroArch's. Ok(the executable)
/// or Err("option_not_installable", "executable_not_found" or
/// "install_failed").
pub fn install(
    db: &Db,
    client: &reqwest::blocking::Client,
    option: &InstallOption,
    downloads: &Path,
    temp: &Path,
    mut on_progress: impl FnMut(InstallProgress),
) -> Result<PathBuf, &'static str> {
    let (Some(url), true) = (option.download_url.as_deref(), option.kind != "link") else {
        return Err("option_not_installable");
    };
    let file_name = option
        .file_name
        .as_deref()
        .unwrap_or(url)
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .unwrap_or("RetroArch.7z")
        .to_string();
    let archive = temp.join(file_name);
    let extract_dir = downloads.join("RetroArch");
    let staging = PathBuf::from(format!("{}-staging", extract_dir.display()));
    let result = (|| -> Result<PathBuf, &'static str> {
        on_progress(InstallProgress {
            phase: "downloading",
            ..Default::default()
        });
        let mut emitted = 0u64;
        crate::retroarch::download_to_file(client, url, &archive, |loaded, total| {
            let done = total.is_some_and(|t| loaded >= t);
            if loaded - emitted >= 512 * 1024 || done {
                emitted = loaded;
                on_progress(InstallProgress {
                    phase: "downloading",
                    loaded,
                    total,
                });
            }
        })
        .map_err(|_| "install_failed")?;
        on_progress(InstallProgress {
            phase: "extracting",
            ..Default::default()
        });
        let _ = fs::remove_dir_all(&staging);
        fs::create_dir_all(&staging).map_err(|_| "install_failed")?;
        hydra_archive::seven_zip::extract(&archive, &staging, &[], &|_| {})
            .map_err(|_| "install_failed")?;
        let _ = fs::remove_file(&archive);
        let staged = if cfg!(windows) {
            find_file(&staging, |name| name == "retroarch.exe")
        } else {
            find_file(&staging, |name| name.ends_with(".appimage"))
        };
        let Some(staged) = staged else {
            let _ = fs::remove_dir_all(&staging);
            return Err("executable_not_found");
        };
        let relative = staged
            .strip_prefix(&staging)
            .map_err(|_| "install_failed")?
            .to_path_buf();
        let executable = extract_dir.join(relative);
        swap_directory(&staging, &extract_dir, || {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = fs::metadata(&executable)
                    .map_err(|_| "install_failed")?
                    .permissions();
                permissions.set_mode(permissions.mode() | 0o100);
                fs::set_permissions(&executable, permissions).map_err(|_| "install_failed")?;
            }
            let path = executable.to_string_lossy().into_owned();
            let version = detect::emulator_version(&path, &known::RETROARCH)
                .or_else(|| option.version.clone());
            config::update_retroarch_config(db, |current| RetroArchConfig {
                executable_path: Some(path.clone()),
                detected_version: version.clone(),
                detected_at: Some(config::now_ms()),
                ..current
            });
            Ok(())
        })?;
        Ok(executable)
    })();
    match &result {
        Ok(_) => on_progress(InstallProgress {
            phase: "done",
            ..Default::default()
        }),
        Err(reason) => {
            log::error!("Failed to install RetroArch: {reason}");
            let _ = fs::remove_file(&archive);
            let _ = fs::remove_dir_all(&staging);
            on_progress(InstallProgress {
                phase: "error",
                ..Default::default()
            });
        }
    }
    result
}
