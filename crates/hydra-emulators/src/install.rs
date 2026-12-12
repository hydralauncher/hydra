//! The install options for an emulator on this platform (GitHub release
//! assets, Dolphin's own downloads, AUR / Flatpak / release-page links) and
//! the install itself (download, then run the Windows installer, mark the
//! AppImage executable, copy the app out of the macOS disk image, or
//! extract the archive into `<downloads>/<emulator>`).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{detect, known};

const GITHUB_API: &str = "https://api.github.com";
const GITHUB_RELEASES_PAGE_SIZE: u32 = 20;
pub const DOLPHIN_DOWNLOADS_PAGE: &str = "https://dolphin-emu.org/download/";

#[derive(Clone, Debug, PartialEq)]
pub struct InstallOption {
    pub id: String,
    pub binary: String,
    /// "windows-installer", "windows-archive", "portable-archive",
    /// "linux-appimage", "macos-dmg" or "link"
    pub kind: &'static str,
    /// "release" or "prerelease" (the card's channel label)
    pub channel: Option<&'static str>,
    pub download_url: Option<String>,
    pub file_name: Option<String>,
    pub version: Option<String>,
    pub html_url: Option<String>,
    pub link_url: Option<String>,
    /// "aur", "flatpak" or "release_page"
    pub link_kind: Option<&'static str>,
}

impl InstallOption {
    pub(crate) fn link(
        id: &str,
        binary: &str,
        link_kind: &'static str,
        url: &str,
    ) -> InstallOption {
        InstallOption {
            id: id.into(),
            binary: binary.into(),
            kind: "link",
            channel: None,
            download_url: None,
            file_name: None,
            version: None,
            html_url: None,
            link_url: Some(url.into()),
            link_kind: Some(link_kind),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InstallProgress {
    /// "downloading", "running", "extracting", "done" or "error"
    pub phase: &'static str,
    pub loaded: u64,
    pub total: Option<u64>,
}

#[derive(Clone, Copy, PartialEq)]
enum Os {
    Windows,
    Linux,
    Mac,
}

fn current_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::Mac
    } else {
        Os::Linux
    }
}

fn arm64() -> bool {
    cfg!(target_arch = "aarch64")
}

/// A release asset name test (case-insensitive).
type AssetTest = fn(&str) -> bool;

struct GithubEntry {
    id: &'static str,
    binary: &'static str,
    repo: &'static str,
    /// "rolling", "latest", "release" or "prerelease"
    channel: &'static str,
    label: Option<&'static str>,
    asset: AssetTest,
    kind: &'static str,
}

enum Entry {
    Github(GithubEntry),
    Link(&'static str, &'static str, &'static str, &'static str),
}

fn lower(name: &str) -> String {
    name.to_ascii_lowercase()
}

fn entries(binary: &str, os: Os, arm: bool) -> Vec<Entry> {
    let gh = |id, binary, repo, channel, label, asset, kind| {
        Entry::Github(GithubEntry {
            id,
            binary,
            repo,
            channel,
            label,
            asset,
            kind,
        })
    };
    match binary {
        "duckstation" => {
            if os == Os::Windows {
                let asset: AssetTest = if arm {
                    |n| lower(n) == "duckstation-windows-arm64-installer.exe"
                } else {
                    |n| lower(n) == "duckstation-windows-x64-installer.exe"
                };
                return vec![gh(
                    "duckstation-install",
                    "duckstation",
                    "stenzek/duckstation",
                    "rolling",
                    None,
                    asset,
                    "windows-installer",
                )];
            }
            let asset: AssetTest = if arm {
                |n| lower(n) == "duckstation-arm64.appimage"
            } else {
                |n| lower(n) == "duckstation-x64.appimage"
            };
            vec![
                gh(
                    "duckstation-install",
                    "duckstation",
                    "stenzek/duckstation",
                    "rolling",
                    None,
                    asset,
                    "linux-appimage",
                ),
                Entry::Link(
                    "duckstation-aur",
                    "duckstation",
                    "aur",
                    "https://aur.archlinux.org/packages/duckstation-git",
                ),
            ]
        }
        "pcsx2" => {
            let windows = os == Os::Windows;
            let mut out = Vec::new();
            if windows || !arm {
                let (asset, kind): (AssetTest, &str) = if !windows {
                    (
                        |n| lower(n).ends_with("linux-appimage-x64-qt.appimage"),
                        "linux-appimage",
                    )
                } else if arm {
                    (
                        |n| lower(n).ends_with("windows-arm64-installer.exe"),
                        "windows-installer",
                    )
                } else {
                    (
                        |n| lower(n).ends_with("windows-x64-installer.exe"),
                        "windows-installer",
                    )
                };
                out.push(gh(
                    "pcsx2-release",
                    "pcsx2",
                    "PCSX2/pcsx2",
                    "release",
                    Some("release"),
                    asset,
                    kind,
                ));
                out.push(gh(
                    "pcsx2-prerelease",
                    "pcsx2",
                    "PCSX2/pcsx2",
                    "prerelease",
                    Some("prerelease"),
                    asset,
                    kind,
                ));
            }
            if !windows {
                out.push(Entry::Link(
                    "pcsx2-aur",
                    "pcsx2",
                    "aur",
                    "https://aur.archlinux.org/packages/pcsx2",
                ));
                out.push(Entry::Link(
                    "pcsx2-flatpak",
                    "pcsx2",
                    "flatpak",
                    "https://flathub.org/en/apps/net.pcsx2.PCSX2",
                ));
            }
            out
        }
        "rpcs3" => {
            if os == Os::Windows {
                return vec![gh(
                    "rpcs3-install",
                    "rpcs3",
                    "RPCS3/rpcs3-binaries-win",
                    "latest",
                    None,
                    |n| lower(n).ends_with("_win64.7z"),
                    "windows-archive",
                )];
            }
            let mut out = Vec::new();
            if !arm {
                out.push(gh(
                    "rpcs3-install",
                    "rpcs3",
                    "RPCS3/rpcs3-binaries-linux",
                    "latest",
                    None,
                    |n| lower(n).ends_with("_linux64.appimage"),
                    "linux-appimage",
                ));
            }
            out.push(Entry::Link(
                "rpcs3-aur",
                "rpcs3",
                "aur",
                "https://aur.archlinux.org/packages/rpcs3-git",
            ));
            out.push(Entry::Link(
                "rpcs3-flatpak",
                "rpcs3",
                "flatpak",
                "https://flathub.org/en/apps/net.rpcs3.RPCS3",
            ));
            out
        }
        "ppsspp" => match os {
            Os::Windows => {
                let asset: AssetTest = if arm {
                    |n| {
                        let n = lower(n);
                        n.starts_with("ppsspp-v") && n.ends_with("-windows-arm64.zip")
                    }
                } else {
                    |n| {
                        let n = lower(n);
                        n.starts_with("ppsspp-v") && n.ends_with("-windows-x64.zip")
                    }
                };
                vec![gh(
                    "ppsspp-install",
                    "ppsspp",
                    "hrydgard/PPSSPP",
                    "latest",
                    None,
                    asset,
                    "portable-archive",
                )]
            }
            Os::Mac => vec![gh(
                "ppsspp-install",
                "ppsspp",
                "hrydgard/PPSSPP",
                "latest",
                None,
                |n| {
                    let n = lower(n);
                    n.starts_with("ppssppsdl-macos-v") && n.ends_with(".zip")
                },
                "portable-archive",
            )],
            Os::Linux => {
                let asset: AssetTest = if arm {
                    |n| {
                        let n = lower(n);
                        n.starts_with("ppsspp-v") && n.ends_with("-anylinux-aarch64.appimage")
                    }
                } else {
                    |n| {
                        let n = lower(n);
                        n.starts_with("ppsspp-v") && n.ends_with("-anylinux-x86_64.appimage")
                    }
                };
                vec![
                    gh(
                        "ppsspp-install",
                        "ppsspp",
                        "hrydgard/PPSSPP",
                        "latest",
                        None,
                        asset,
                        "linux-appimage",
                    ),
                    Entry::Link(
                        "ppsspp-flatpak",
                        "ppsspp",
                        "flatpak",
                        "https://flathub.org/apps/org.ppsspp.PPSSPP",
                    ),
                ]
            }
        },
        // shadPS4's Qt launcher (its pre-releases), x64 Windows and Linux;
        // the SDL core comes after it (`shadps4_core_option`)
        "shadps4" => {
            if arm || os == Os::Mac {
                return Vec::new();
            }
            let asset: AssetTest = if os == Os::Windows {
                |n| {
                    let n = lower(n);
                    n.starts_with("shadps4qtlauncher-win64-qt-") && n.ends_with(".zip")
                }
            } else {
                |n| {
                    let n = lower(n);
                    n.starts_with("shadps4qtlauncher-linux-qt-") && n.ends_with(".zip")
                }
            };
            vec![gh(
                "shadps4-install",
                "shadps4",
                "shadps4-emu/shadps4-qtlauncher",
                "prerelease",
                None,
                asset,
                "portable-archive",
            )]
        }
        _ => Vec::new(),
    }
}

/// The SDL core's latest release.
fn shadps4_core_entry(os: Os) -> GithubEntry {
    GithubEntry {
        id: "shadps4-core",
        binary: "shadps4",
        repo: "shadps4-emu/shadps4",
        channel: "latest",
        label: None,
        asset: if os == Os::Windows {
            |n| {
                let n = lower(n);
                n.starts_with("shadps4-win64-sdl-") && n.ends_with(".zip")
            }
        } else {
            |n| {
                let n = lower(n);
                n.starts_with("shadps4-linux-sdl-") && n.ends_with(".zip")
            }
        },
        kind: "portable-archive",
    }
}

/// The core to install beside the launcher (x64 Windows and Linux), None
/// without a downloadable asset.
pub fn shadps4_core_option(client: &reqwest::blocking::Client) -> Option<InstallOption> {
    let os = current_os();
    if arm64() || os == Os::Mac {
        return None;
    }
    let option = resolve_github(client, &shadps4_core_entry(os));
    option.download_url.is_some().then_some(option)
}

/// Archives don't always keep the executable bit.
#[cfg(unix)]
fn add_owner_execute_bit(path: &Path) -> Result<(), &'static str> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)
        .map_err(|_| "install_failed")?
        .permissions();
    permissions.set_mode(permissions.mode() | 0o100);
    fs::set_permissions(path, permissions).map_err(|_| "install_failed")
}

#[cfg(not(unix))]
fn add_owner_execute_bit(_path: &Path) -> Result<(), &'static str> {
    Ok(())
}

/// The last part of the option's file name, else of the URL.
fn download_file_name(option: &InstallOption, url: &str, fallback: &str) -> String {
    option
        .file_name
        .as_deref()
        .unwrap_or(url)
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .map(str::to_string)
        .unwrap_or_else(|| fallback.to_string())
}

/// The SDL core downloaded and extracted into the launcher's `core`
/// folder, then the version record (the core release's version). The
/// launcher can't run games without a core.
fn install_shadps4_core(
    client: &reqwest::blocking::Client,
    launcher: &Path,
    install_dir: &Path,
    temp: &Path,
    on_progress: &mut impl FnMut(InstallProgress),
) -> Result<(), &'static str> {
    let option = shadps4_core_option(client).ok_or("install_failed")?;
    let url = option.download_url.clone().ok_or("install_failed")?;
    let archive = temp.join(download_file_name(&option, &url, "shadps4-core-download"));
    let extract_dir = install_dir.join(crate::shadps4::CORE_DIRECTORY);
    let result = (|| {
        on_progress(InstallProgress {
            phase: "downloading",
            ..Default::default()
        });
        let mut emitted = 0u64;
        crate::retroarch::download_to_file(client, &url, &archive, |loaded, total| {
            let done = total.is_some_and(|t| loaded >= t);
            if loaded - emitted >= PROGRESS_EMIT_BYTES || done {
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
        fs::create_dir_all(&extract_dir).map_err(|_| "install_failed")?;
        hydra_archive::seven_zip::extract(&archive, &extract_dir, &[], &|_| {})
            .map_err(|_| "install_failed")?;
        let core = detect::find_managed_executable(&extract_dir, &crate::shadps4::CORE_BINARY)
            .ok_or("install_failed")?;
        add_owner_execute_bit(Path::new(&core))?;
        if !detect::is_valid_executable(&core) {
            return Err("install_failed");
        }
        if let Err(error) = crate::shadps4::write_version_record(
            &launcher.to_string_lossy(),
            option.version.as_deref(),
        ) {
            log::error!("Failed to record shadPS4 version: {error}");
        }
        Ok(())
    })();
    let _ = fs::remove_file(&archive);
    result
}

fn github_get(client: &reqwest::blocking::Client, url: &str) -> Option<Value> {
    client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "HydraLauncher")
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .ok()
        .filter(|r| r.status().is_success())?
        .json()
        .ok()
}

fn fetch_release(client: &reqwest::blocking::Client, repo: &str, channel: &str) -> Option<Value> {
    match channel {
        "rolling" => github_get(
            client,
            &format!("{GITHUB_API}/repos/{repo}/releases/tags/latest"),
        ),
        "release" | "latest" => github_get(
            client,
            &format!("{GITHUB_API}/repos/{repo}/releases/latest"),
        ),
        _ => github_get(
            client,
            &format!("{GITHUB_API}/repos/{repo}/releases?per_page={GITHUB_RELEASES_PAGE_SIZE}"),
        )?
        .as_array()?
        .iter()
        .find(|r| {
            r.get("prerelease").and_then(Value::as_bool) == Some(true)
                && r.get("draft").and_then(Value::as_bool) != Some(true)
        })
        .cloned(),
    }
}

/// The matching asset, else the release (or the releases page) as a link.
fn resolve_github(client: &reqwest::blocking::Client, entry: &GithubEntry) -> InstallOption {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let Some(release) = fetch_release(client, entry.repo, entry.channel) else {
        let mut option = InstallOption::link(
            entry.id,
            entry.binary,
            "release_page",
            &format!("https://github.com/{}/releases", entry.repo),
        );
        option.channel = entry.label;
        return option;
    };
    let asset = release
        .get("assets")
        .and_then(Value::as_array)
        .and_then(|assets| {
            assets.iter().find(|a| {
                a.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| (entry.asset)(n))
            })
        });
    let tag = text(&release, "tag_name");
    let html = text(&release, "html_url");
    match asset {
        None => InstallOption {
            id: entry.id.into(),
            binary: entry.binary.into(),
            kind: "link",
            channel: entry.label,
            download_url: None,
            file_name: None,
            version: tag,
            html_url: html.clone(),
            link_url: html,
            link_kind: Some("release_page"),
        },
        Some(asset) => InstallOption {
            id: entry.id.into(),
            binary: entry.binary.into(),
            kind: entry.kind,
            channel: entry.label,
            download_url: text(asset, "browser_download_url"),
            file_name: text(asset, "name"),
            version: tag,
            html_url: html,
            link_url: None,
            link_kind: None,
        },
    }
}

/// `2412`, `2412a`, ... the newest release.
pub fn pick_latest_dolphin_tag(tags: &[String]) -> Option<String> {
    tags.iter()
        .filter_map(|tag| {
            let digits: String = tag.chars().take_while(char::is_ascii_digit).collect();
            let rest = &tag[digits.len()..];
            if digits.len() != 4 || rest.len() > 1 || !rest.chars().all(|c| c.is_ascii_alphabetic())
            {
                return None;
            }
            let release: u32 = digits.parse().ok()?;
            let hotfix = rest
                .chars()
                .next()
                .map_or(0, |c| c.to_ascii_lowercase() as u32);
            Some((release, hotfix, tag.clone()))
        })
        .max_by_key(|(release, hotfix, _)| (*release, *hotfix))
        .map(|(_, _, tag)| tag)
}

fn dolphin_option(version: &str, os: Os, arm: bool) -> Option<InstallOption> {
    let page = format!("{DOLPHIN_DOWNLOADS_PAGE}release/{version}/");
    let root = format!("https://dl.dolphin-emu.org/releases/{version}");
    let (kind, file_name) = match os {
        Os::Mac => ("macos-dmg", format!("dolphin-{version}-universal.dmg")),
        Os::Windows => (
            "portable-archive",
            format!("dolphin-{version}-{}.7z", if arm { "arm64" } else { "x64" }),
        ),
        Os::Linux => return None,
    };
    Some(InstallOption {
        id: "dolphin-install".into(),
        binary: "dolphin".into(),
        kind,
        channel: Some("release"),
        download_url: Some(format!("{root}/{file_name}")),
        file_name: Some(file_name),
        version: Some(version.into()),
        html_url: Some(page),
        link_url: None,
        link_kind: None,
    })
}

fn resolve_dolphin(client: &reqwest::blocking::Client, os: Os, arm: bool) -> Vec<InstallOption> {
    if os == Os::Linux {
        return vec![InstallOption::link(
            "dolphin-flatpak",
            "dolphin",
            "flatpak",
            "https://flatpak.dolphin-emu.org/releases.flatpakrepo",
        )];
    }
    let tags: Vec<String> = github_get(
        client,
        &format!("{GITHUB_API}/repos/dolphin-emu/dolphin/tags?per_page=30"),
    )
    .and_then(|v| v.as_array().cloned())
    .unwrap_or_default()
    .iter()
    .filter_map(|t| t.get("name").and_then(Value::as_str).map(str::to_string))
    .collect();
    if let Some(option) = pick_latest_dolphin_tag(&tags).and_then(|v| dolphin_option(&v, os, arm)) {
        return vec![option];
    }
    vec![InstallOption::link(
        "dolphin-releases",
        "dolphin",
        "release_page",
        DOLPHIN_DOWNLOADS_PAGE,
    )]
}

/// The options on this platform, the GitHub entries resolved in parallel.
pub fn resolve_options(client: &reqwest::blocking::Client, binary: &str) -> Vec<InstallOption> {
    let (os, arm) = (current_os(), arm64());
    if binary == "dolphin" {
        return resolve_dolphin(client, os, arm);
    }
    let entries = entries(binary, os, arm);
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .iter()
            .map(|entry| {
                scope.spawn(move || match entry {
                    Entry::Github(g) => resolve_github(client, g),
                    Entry::Link(id, binary, kind, url) => {
                        InstallOption::link(id, binary, kind, url)
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    })
}

fn system_of(binary: &str) -> Option<&'static str> {
    known::SYSTEMS
        .iter()
        .copied()
        .find(|s| known::known_binary(s).is_some_and(|b| b.binary == binary))
}

/// `<downloads>/<emulator display name>`.
pub fn install_directory(downloads: &Path, binary: &str) -> Option<PathBuf> {
    let system = system_of(binary)?;
    Some(downloads.join(known::known_binary(system)?.display_name))
}

/// Spawned detached (Hydra doesn't wait for it), else opened through the
/// shell, which also takes the installers that ask for elevation
/// (CreateProcess refuses those). Some(true) when it was opened through the
/// shell, so the download stays until the shell has started it.
fn run_installer(path: &Path) -> Option<bool> {
    if hydra_core::test_mode::block("emulator installer") {
        let _ = path;
        return None;
    }
    let mut command = hydra_core::process::command(path);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    match command.spawn() {
        Ok(mut child) => {
            // not waited for: reaped on a thread
            std::thread::spawn(move || child.wait());
            Some(false)
        }
        Err(error) => {
            log::warn!("Failed to launch emulator installer: {error}");
            hydra_launch::open_path(&path.to_string_lossy()).then_some(true)
        }
    }
}

/// Mount the image, copy the emulator's app bundle into the install
/// folder, unmount.
#[cfg(target_os = "macos")]
fn install_macos_dmg(
    dmg: &Path,
    binary: &known::KnownBinary,
    install_dir: &Path,
    temp: &Path,
) -> Result<PathBuf, &'static str> {
    use std::process::Command;
    let mount = temp.join(format!("hydra-emulator-dmg-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&mount).map_err(|_| "install_failed")?;
    let attached = hydra_core::process::command("/usr/bin/hdiutil")
        .arg("attach")
        .arg(dmg)
        .args(["-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .status()
        .is_ok_and(|s| s.success());
    let result = (|| {
        if !attached {
            return Err("install_failed");
        }
        let source = detect::find_managed_executable(&mount, binary)
            .filter(|p| p.to_lowercase().ends_with(".app"))
            .filter(|p| detect::is_valid_executable(p))
            .ok_or("install_failed")?;
        let name = Path::new(&source).file_name().ok_or("install_failed")?;
        let destination = install_dir.join(name);
        fs::create_dir_all(install_dir).map_err(|_| "install_failed")?;
        let _ = fs::remove_dir_all(&destination);
        // ditto keeps the bundle's symlinks, modes and timestamps
        let copied = hydra_core::process::command("/usr/bin/ditto")
            .arg(&source)
            .arg(&destination)
            .status()
            .is_ok_and(|s| s.success());
        if !copied || !detect::is_valid_executable(&destination.to_string_lossy()) {
            return Err("install_failed");
        }
        Ok(destination)
    })();
    if attached {
        let _ = hydra_core::process::command("/usr/bin/hdiutil")
            .arg("detach")
            .arg(&mount)
            .status();
    }
    let _ = fs::remove_dir_all(&mount);
    result
}

/// A finished install: the path it reports, and what "show in folder"
/// shows (None for a Windows installer).
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub path: PathBuf,
    pub reveal: Option<PathBuf>,
}

/// A progress event every 512 KiB (and the last one).
const PROGRESS_EMIT_BYTES: u64 = 512 * 1024;

/// Download the option, then run the Windows installer, mark the AppImage
/// executable, copy the app out of the disk image, or extract the archive
/// into `<downloads>/<emulator>`. Err(reason): "option_not_installable",
/// "invalid_binary", "launch_failed" or "install_failed".
pub fn install(
    client: &reqwest::blocking::Client,
    option: &InstallOption,
    downloads: &Path,
    temp: &Path,
    mut on_progress: impl FnMut(InstallProgress),
) -> Result<Installed, &'static str> {
    let Some(binary) = system_of(&option.binary).and_then(known::known_binary) else {
        return Err("invalid_binary");
    };
    let (Some(url), true) = (option.download_url.as_deref(), option.kind != "link") else {
        return Err("option_not_installable");
    };
    let install_dir = install_directory(downloads, &option.binary).ok_or("invalid_binary")?;
    let file_name = download_file_name(option, url, &format!("{}-download", option.binary));
    let app_image = option.kind == "linux-appimage";
    let dest = if app_image {
        install_dir.join(&file_name)
    } else {
        temp.join(&file_name)
    };
    // the Windows installer opened through the shell keeps its download
    let mut keep_download = false;
    let result = (|| -> Result<Installed, &'static str> {
        if app_image {
            fs::create_dir_all(&install_dir).map_err(|_| "install_failed")?;
        }
        on_progress(InstallProgress {
            phase: "downloading",
            ..Default::default()
        });
        let mut emitted = 0u64;
        crate::retroarch::download_to_file(client, url, &dest, |loaded, total| {
            let done = total.is_some_and(|t| loaded >= t);
            if loaded - emitted >= PROGRESS_EMIT_BYTES || done {
                emitted = loaded;
                on_progress(InstallProgress {
                    phase: "downloading",
                    loaded,
                    total,
                });
            }
        })
        .map_err(|_| "install_failed")?;
        match option.kind {
            "windows-installer" => {
                on_progress(InstallProgress {
                    phase: "running",
                    ..Default::default()
                });
                let via_shell = run_installer(&dest).ok_or("launch_failed")?;
                keep_download = via_shell;
                Ok(Installed {
                    path: dest.clone(),
                    reveal: None,
                })
            }
            "linux-appimage" => {
                add_owner_execute_bit(&dest)?;
                if !detect::is_valid_executable(&dest.to_string_lossy()) {
                    return Err("install_failed");
                }
                Ok(Installed {
                    path: dest.clone(),
                    reveal: Some(dest.clone()),
                })
            }
            #[cfg(target_os = "macos")]
            "macos-dmg" => {
                on_progress(InstallProgress {
                    phase: "extracting",
                    ..Default::default()
                });
                let bundle = install_macos_dmg(&dest, binary, &install_dir, temp)?;
                Ok(Installed {
                    path: bundle.clone(),
                    reveal: Some(bundle),
                })
            }
            _ => {
                on_progress(InstallProgress {
                    phase: "extracting",
                    ..Default::default()
                });
                fs::create_dir_all(&install_dir).map_err(|_| "install_failed")?;
                hydra_archive::seven_zip::extract(&dest, &install_dir, &[], &|_| {})
                    .map_err(|_| "install_failed")?;
                // the executable bit on the launcher's AppImage
                if option.binary == "shadps4"
                    && let Some(executable) = detect::find_managed_executable(&install_dir, binary)
                {
                    add_owner_execute_bit(Path::new(&executable))?;
                }
                // the emulator's executable must be in the install folder
                let executable = detect::find_managed_executable(&install_dir, binary)
                    .filter(|p| detect::is_valid_executable(p))
                    .ok_or("install_failed")?;
                if option.binary == "shadps4" {
                    // the download is removed, then the core installed
                    let _ = fs::remove_file(&dest);
                    install_shadps4_core(
                        client,
                        Path::new(&executable),
                        &install_dir,
                        temp,
                        &mut on_progress,
                    )?;
                }
                Ok(Installed {
                    path: install_dir.clone(),
                    reveal: Some(PathBuf::from(executable)),
                })
            }
        }
    })();
    match &result {
        Ok(_) => {
            if !app_image && !keep_download {
                let _ = fs::remove_file(&dest);
            }
            on_progress(InstallProgress {
                phase: "done",
                ..Default::default()
            });
        }
        Err(reason) => {
            log::error!("Failed to install emulator {}: {reason}", option.binary);
            let _ = fs::remove_file(&dest);
            on_progress(InstallProgress {
                phase: "error",
                ..Default::default()
            });
        }
    }
    result
}

pub fn percent(loaded: u64, total: Option<u64>) -> u32 {
    match total {
        Some(total) if total > 0 => ((loaded as f64 / total as f64) * 100.0).floor() as u32,
        _ => 0,
    }
}
