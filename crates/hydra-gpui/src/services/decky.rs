//! The Decky plugin on Linux (`hydra_core::decky`): the startup update, the
//! sidebar's item (shown with a `~/homebrew` folder, "Install Decky
//! Plugin", "Update Decky Plugin" or "Decky Plugin (vX)"), its confirmation
//! modal and the toasts.
//!
//! The real host: `GET /decky/release` without auth, the zip through the
//! store's HTTP client, the bundled 7-Zip, and a privilege prompt for a
//! plugins folder that isn't writable (kdesudo, else pkexec, running
//! `/bin/bash -c`). Dev and test runs: `HYDRA_DECKY_HOME=<dir>` stands in for
//! the home folder; `HYDRA_DECKY_DRY_RUN=1` refuses the privileged command
//! without running it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Entity, Global, InteractiveElement, IntoElement, ParentElement,
    RenderImage, StatefulInteractiveElement, Styled, div, img, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use hydra_core::api::Options;
use hydra_core::decky::{DeckyPlugin, Host, PluginInfo, Release};

use crate::app::{self, tr, tr_with};
use crate::theme;
use crate::ui_thread;

const ICON: &[u8] = include_bytes!("../../assets/images/decky.png");

/// The API client is the UI thread's, handed over (app::api() is UI-only).
struct RealHost {
    api: Arc<hydra_core::api::HydraApi>,
}

impl Host for RealHost {
    fn release(&self) -> Result<Release, String> {
        let value = self
            .api
            .get(
                "/decky/release",
                &[],
                Options {
                    needs_auth: false,
                    ..Options::default()
                },
            )
            .map_err(|e| format!("{e:?}"))?;
        Release::from_value(&value).ok_or_else(|| "unexpected /decky/release answer".into())
    }

    fn download(&self, url: &str, to: &Path) -> Result<(), String> {
        let response = hydra_store::http_client()
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?;
        let bytes = response.bytes().map_err(|e| e.to_string())?;
        std::fs::write(to, &bytes).map_err(|e| e.to_string())
    }

    fn extract(&self, archive: &Path, output: &Path) -> Result<(), String> {
        match hydra_archive::seven_zip::extract(archive, output, &[], &|_| {})? {
            true => Ok(()),
            false => Err("7-Zip didn't finish".into()),
        }
    }

    fn run_privileged(&self, command: &str) -> Result<(), String> {
        if hydra_core::test_mode::block("privileged command (Decky)") {
            return Err("Big Picture test run".into());
        }
        if dry_run() {
            log::info!("[decky dry run] not running as root: {command}");
            return Err("dry run: the privileged install isn't run".into());
        }
        run_privileged(command)
    }

    fn temp_dir(&self) -> PathBuf {
        std::env::temp_dir()
    }

    fn username(&self) -> String {
        std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .unwrap_or_default()
    }
}

fn dry_run() -> bool {
    std::env::var("HYDRA_DECKY_DRY_RUN").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// The privilege prompt on Linux: kdesudo when installed, else pkexec.
#[cfg(target_os = "linux")]
fn run_privileged(command: &str) -> Result<(), String> {
    use std::process::Command;
    let output = if Path::new("/usr/bin/kdesudo").exists() {
        hydra_core::process::command("/usr/bin/kdesudo")
            .args(["-d", "--comment", "Hydra wants to make changes.", "--"])
            .args(["/bin/bash", "-c", command])
            .output()
    } else if Path::new("/usr/bin/pkexec").exists() {
        hydra_core::process::command("/usr/bin/pkexec")
            .args(["--disable-internal-agent", "/bin/bash", "-c", command])
            .output()
    } else {
        return Err("Unable to find pkexec or kdesudo.".into());
    };
    let output = output.map_err(|e| e.to_string())?;
    if output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            log::info!("Sudo stderr: {stderr}");
        }
        Ok(())
    } else if output.status.code() == Some(126) {
        Err("User did not grant permission.".into())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(not(target_os = "linux"))]
fn run_privileged(_command: &str) -> Result<(), String> {
    Err("Platform not yet supported.".into())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HYDRA_DECKY_HOME")
        .map(PathBuf::from)
        .or_else(dirs::home_dir)
}

/// Made on the UI thread, used on a worker.
fn plugin() -> Option<DeckyPlugin<RealHost>> {
    Some(DeckyPlugin::new(RealHost { api: app::api() }, &home()?))
}

/// The sidebar's view of it.
#[derive(Default)]
pub struct Decky {
    /// `~/homebrew` exists.
    homebrew: bool,
    info: Option<PluginInfo>,
    icon: Option<Arc<RenderImage>>,
}

struct DeckyGlobal(Entity<Decky>);

impl Global for DeckyGlobal {}

pub fn entity(cx: &App) -> Option<Entity<Decky>> {
    cx.try_global::<DeckyGlobal>().map(|g| g.0.clone())
}

/// Linux only (or with HYDRA_DECKY_HOME): the startup update, then the
/// sidebar's info.
pub fn install(cx: &mut App) {
    if !cfg!(target_os = "linux") && std::env::var_os("HYDRA_DECKY_HOME").is_none() {
        return;
    }
    let entity = cx.new(|_| Decky::default());
    cx.set_global(DeckyGlobal(entity));
    if let Some(plugin) = plugin() {
        std::thread::spawn(move || plugin.check_and_update_if_outdated());
    }
    load_info(cx);
}

/// The plugin's info and the `~/homebrew` check, read off the UI thread.
fn load_info(_cx: &mut App) {
    let plugin = plugin();
    ui_thread::spawn(
        "decky-info",
        move || plugin.map(|p| (p.plugin_info(), p.homebrew_exists())),
        |answer, cx| {
            let (Some((info, homebrew)), Some(entity)) = (answer, entity(cx)) else {
                return;
            };
            entity.update(cx, |d, cx| {
                d.info = Some(info);
                d.homebrew = homebrew;
                cx.notify();
            });
        },
    );
}

/// Installs or updates the plugin once the user confirmed.
fn run_install(cx: &mut App) {
    let plugin = plugin();
    ui_thread::spawn(
        "decky-install",
        move || plugin.map(|p| p.install()),
        |result, cx| {
            let Some(result) = result else {
                return;
            };
            if result.success {
                crate::components::toast::success(
                    tr_with(
                        "sidebar.decky_plugin_installed",
                        &[("version", result.current_version.unwrap_or_default().into())],
                    ),
                    cx,
                );
                load_info(cx);
            } else {
                crate::components::toast::error(
                    tr_with(
                        "sidebar.decky_plugin_installation_failed",
                        &[(
                            "error",
                            result
                                .error
                                .unwrap_or_else(|| "Unknown error".into())
                                .into(),
                        )],
                    ),
                    cx,
                );
            }
        },
    );
}

/// The item's click: nothing when the plugin is up to date, else the
/// confirmation.
fn on_click(cx: &mut App) {
    let Some(entity) = entity(cx) else {
        return;
    };
    let info = entity.read(cx).info.clone();
    let (installed, outdated) = info
        .as_ref()
        .map_or((false, false), |i| (i.installed, i.outdated));
    if installed && !outdated {
        return;
    }
    let update = installed && outdated;
    crate::components::modal::confirm(
        crate::components::modal::Confirm::new(
            tr(if update {
                "sidebar.update_decky_plugin_title"
            } else {
                "sidebar.install_decky_plugin_title"
            }),
            tr(if update {
                "sidebar.update_decky_plugin_message"
            } else {
                "sidebar.install_decky_plugin_message"
            }),
            tr("sidebar.confirm"),
            tr("sidebar.cancel"),
            false,
            |_, cx| run_install(cx),
        ),
        cx,
    );
}

/// The item's label (not installed until the info loads).
fn label(info: Option<&PluginInfo>) -> gpui::SharedString {
    match info {
        Some(i) if i.installed && !i.outdated => tr_with(
            "sidebar.decky_plugin_installed_version",
            &[("version", i.version.clone().unwrap_or_default().into())],
        ),
        Some(i) if i.installed && i.outdated => tr("sidebar.update_decky_plugin"),
        _ => tr("sidebar.install_decky_plugin"),
    }
}

/// The Decky item, after the routes, while `~/homebrew` exists: the 135deg
/// teal-to-blue wash (.2 / .1, .3 / .15 on hover, no transition: gradients
/// don't animate), the 16px Decky logo.
pub fn sidebar_item(cx: &mut App) -> Option<AnyElement> {
    let entity = entity(cx)?;
    if !entity.read(cx).homebrew {
        return None;
    }
    let icon = entity.update(cx, |d, _| {
        d.icon
            .get_or_insert_with(|| {
                let px = (16.0 * app::scale()).ceil() as u32;
                crate::images::embedded_png(ICON, px).expect("the bundled Decky icon")
            })
            .clone()
    });
    let label = label(entity.read(cx).info.as_ref());
    let wash = |a: f32, b: f32| {
        linear_gradient(
            135.,
            linear_color_stop(theme::rgba8(22, 177, 149, a), 0.),
            linear_color_stop(theme::rgba8(62, 98, 192, b), 1.),
        )
        .color_space(gpui::ColorSpace::Srgb)
    };
    Some(
        div()
            .id("decky")
            .h(px(36.))
            .rounded(px(4.))
            .bg(wash(0.2, 0.1))
            .hover(move |s| s.bg(wash(0.3, 0.15)))
            .cursor_pointer()
            .flex()
            .items_center()
            .px(px(8.))
            .gap(px(8.))
            .on_click(|_, _, cx| on_click(cx))
            .child(img(icon).size(px(16.)).flex_none())
            .child(
                div()
                    .text_size(px(theme::BUTTON_SIZE))
                    .text_color(theme::hex(theme::MUTED))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(label),
            )
            .into_any_element(),
    )
}
