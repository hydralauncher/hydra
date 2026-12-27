//! The Compatibility tab: the Linux defaults (Wine prefix, Proton version,
//! GameMode / MangoHud, Proton logs), the macOS ones (Hydra's Wine, the Wine
//! prefix, Wine logs) and, on Windows, the common redistributables check and
//! installer.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use serde_json::{Map, Value, json};

use super::{SettingsPage, group_title};
use crate::app::{self, tr};
use crate::components::{ButtonTheme, button};
use crate::game::compat::{proton_log_toggle, radio_row, tool_toggle};
use crate::services::mac_wine::text as engine_text;
use crate::services::prefs;
use crate::theme::{self, hex};
use crate::ui_thread;

/// The common redistributables' installer files.
const REDISTRIBUTABLES: [&str; 6] = [
    "dotNetFx40_Full_setup.exe",
    "directx_Jun2010_redist.exe",
    "oalinst.exe",
    "install.bat",
    "xnafx40_redist.msi",
    "VisualCppRedist_AIO_x86_x64.exe",
];
/// The install's timeout (5 minutes)
const INSTALL_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const INSTALL_COMPLETE: &str = "Installation complete";

/// A Proton choice: its name, folder and where it comes from.
#[derive(Clone)]
struct Proton {
    name: SharedString,
    path: String,
    source: SharedString,
}

#[derive(Default)]
pub(super) struct State {
    loaded: bool,
    gamemode: bool,
    mangohud: bool,
    proton: Vec<Proton>,
    /// The last [`can_install_common_redist`] answer (survives leaving the
    /// tab)
    can_install: bool,
    installing: bool,
    /// [`can_install_common_redist`] every 5 seconds while the tab is open
    poll: Option<gpui::Task<()>>,
}

/// <userData>/CommonRedist
fn common_redist_dir() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|d| d.join("CommonRedist"))
}

/// Every installer file is present.
pub fn can_install_common_redist() -> bool {
    common_redist_dir().is_some_and(|dir| REDISTRIBUTABLES.iter().all(|f| dir.join(f).exists()))
}

/// The default Wine prefix: the preference, else <userData>/wine-prefixes
pub(crate) fn wine_prefix(p: &Map<String, Value>) -> String {
    if cfg!(windows) {
        return String::new();
    }
    p.get("defaultWinePrefixPath")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            hydra_db::paths::native_user_data()
                .map(|d| d.join("wine-prefixes").to_string_lossy().into_owned())
        })
        .unwrap_or_default()
}

/// Hydra's Wine on macOS: its state, and the button for it.
fn mac_wine_row() -> AnyElement {
    let status = crate::services::mac_wine::status();
    let button = status.action.map(|action| {
        button("settings-mac-wine", ButtonTheme::Outline)
            .label(action.label())
            .on_click(move |_, _, _| action.run())
            .into_any_element()
    });
    state_row(
        "mac_wine",
        Some("mac_wine.credits"),
        status.text,
        button.into_iter().collect(),
    )
}

/// The Windows Steam client on macOS, where Hydra's Wine can run it.
fn mac_steam_row() -> Option<AnyElement> {
    let status = crate::services::mac_steam::status()?;
    let buttons = status.actions.into_iter().map(|action| {
        button(action.id(), ButtonTheme::Outline)
            .label(action.label())
            .on_click(move |_, _, cx| action.run(cx))
            .into_any_element()
    });
    Some(state_row(
        "mac_steam",
        Some("mac_steam.privacy"),
        status.text,
        buttons.collect(),
    ))
}

/// The logs of Windows games on macOS: a file of all of them.
fn mac_runs_row() -> AnyElement {
    let export = button("settings-mac-runs-export", ButtonTheme::Outline)
        .label(tr("mac_runs.export"))
        .on_click(|_, _, cx| crate::services::mac_runs::export(cx))
        .into_any_element();
    let saved = crate::services::mac_runs::saved();
    state_row("mac_runs", None, saved, vec![export])
}

/// The title and description of a locale section, a note under them, a state
/// and its buttons.
fn state_row(
    section: &str,
    note: Option<&str>,
    state: gpui::SharedString,
    buttons: Vec<AnyElement>,
) -> AnyElement {
    let small = |text| {
        div()
            .text_size(px(theme::SMALL_SIZE))
            .text_color(hex(theme::MUTED))
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_color(hex(theme::BODY))
                .child(engine_text(&format!("{section}.title"), &[])),
        )
        .child(small(engine_text(&format!("{section}.description"), &[])))
        .children(note.map(|note| small(tr(note))))
        .child(
            div()
                .min_h(px(40.))
                .flex()
                .items_center()
                .gap(px(16.))
                .when(!state.is_empty(), |row| {
                    row.child(div().min_w_0().text_color(hex(theme::BODY)).child(state))
                })
                .children(buttons),
        )
        .into_any_element()
}

impl SettingsPage {
    /// The tab opened: tools on PATH and the installed Proton versions, off
    /// the UI thread; the redistributables poll on Windows.
    fn compat_opened(&mut self, cx: &mut Context<Self>) {
        self.compat.loaded = true;
        crate::services::mac_wine::refresh();
        if cfg!(target_os = "linux") {
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "compat-tools",
                || {
                    // GameMode, MangoHud and the installed Proton versions
                    // (Flatpak tools included), the checks a launch makes
                    let gamemode = hydra_launch::tools::gamemode_available();
                    let mangohud = hydra_launch::tools::mangohud_available();
                    let versions = dirs::home_dir()
                        .map(|home| hydra_launch::umu::installed_proton_versions(&home))
                        .unwrap_or_default();
                    (gamemode, mangohud, versions)
                },
                move |(gamemode, mangohud, versions), cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.compat.gamemode = gamemode;
                        page.compat.mangohud = mangohud;
                        page.compat.proton = versions
                            .into_iter()
                            .map(|v| Proton {
                                source: if v.source == "compatibility_tools"
                                    || v.path.to_string_lossy().contains("compatibilitytools.d")
                                {
                                    tr("game_details.proton_source_compatibility_tools")
                                } else {
                                    tr("game_details.proton_source_steam")
                                },
                                name: v.name.into(),
                                path: v.path.to_string_lossy().into_owned(),
                            })
                            .collect();
                        cx.notify();
                    });
                },
            );
        }
        if cfg!(windows) {
            self.compat.poll = Some(cx.spawn(async move |page, cx| {
                loop {
                    let can = cx
                        .background_executor()
                        .spawn(async { can_install_common_redist() })
                        .await;
                    let alive = page
                        .update(cx, |page, cx| {
                            if page.compat.can_install != can {
                                page.compat.can_install = can;
                                cx.notify();
                            }
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_secs(5)).await;
                }
            }));
        }
    }

    pub(super) fn compat_loaded(&self) -> bool {
        self.compat.loaded
    }

    /// Leaving the tab stops the polling (the tools are read again next time).
    pub(super) fn compat_left(&mut self) {
        self.compat.poll = None;
        self.compat.loaded = false;
    }

    /// Reset the preflight flag, run install.bat hidden
    /// and follow its log until "Installation complete" (or 5 minutes).
    fn install_common_redist(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        let started = run_common_redist_install(move |complete, cx| {
            // the install completed
            if complete {
                crate::components::toast::show(
                    crate::components::toast::Kind::Success,
                    tr("bottom_panel.installation_complete"),
                    Some(tr("bottom_panel.installation_complete_message")),
                    crate::components::toast::DEFAULT_MS,
                    cx,
                );
            }
            let _ = weak.update(cx, |page, cx| {
                page.compat.installing = false;
                cx.notify();
            });
        });
        if started {
            self.compat.installing = true;
            cx.notify();
        }
    }
}

/// The common redistributables' install (shared by the settings page and
/// Big Picture's Compatibility tab): reset the preflight flag, run
/// install.bat hidden and follow its log until "Installation complete" (or
/// 5 minutes), then `on_done(complete)` on the UI thread. False when it
/// can't start (test mode refuses it, the files are missing).
pub fn run_common_redist_install(on_done: impl FnOnce(bool, &mut App) + Send + 'static) -> bool {
    {
        if hydra_core::test_mode::block("common redistributables install") {
            return false;
        }
        if !can_install_common_redist() {
            return false;
        }
        let Some(dir) = common_redist_dir() else {
            return false;
        };
        let _ = app::db().delete(hydra_db::keys::COMMON_REDIST_PASSED);
        ui_thread::spawn(
            "common-redist",
            move || {
                let log = std::env::temp_dir().join("common_redist_install.log");
                if !log.exists() {
                    let _ = std::fs::write(&log, "");
                }
                let mut command = hydra_core::process::command("cmd");
                command.arg("/C").arg(dir.join("install.bat"));
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    command.creation_flags(CREATE_NO_WINDOW);
                }
                if let Err(error) = command.spawn() {
                    log::error!("Failed to run install.bat: {error}");
                }
                let started = Instant::now();
                let mut last = String::new();
                loop {
                    std::thread::sleep(Duration::from_millis(500));
                    let text = std::fs::read_to_string(&log).unwrap_or_default();
                    if text != last {
                        last = text.clone();
                        // data.split("\n").at(-2): the last complete line
                        let tail = text.split('\n').rev().nth(1).unwrap_or_default().trim();
                        if tail.contains(INSTALL_COMPLETE) {
                            return true;
                        }
                    }
                    if started.elapsed() > INSTALL_TIMEOUT {
                        log::error!("Installation timed out");
                        return false;
                    }
                }
            },
            on_done,
        );
        true
    }
}

impl SettingsPage {
    fn change_wine_prefix(&mut self, cx: &mut Context<Self>) {
        let current = wine_prefix(&prefs::get());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-default-prefix",
            move || {
                if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                    return Some(PathBuf::from(path));
                }
                let mut dialog = crate::services::file_dialog::FileDialog::new();
                if !current.is_empty() {
                    dialog = dialog.set_directory(&current);
                }
                dialog.pick_folder()
            },
            move |picked: Option<PathBuf>, cx| {
                let Some(picked) = picked else { return };
                let _ = weak.update(cx, |page, cx| {
                    page.set_pref("defaultWinePrefixPath", json!(picked.to_string_lossy()), cx)
                });
            },
        );
    }

    /// The Compatibility panel.
    pub(super) fn compat_panel(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.compat.loaded {
            self.compat_opened(cx);
        }
        let p = prefs::get();
        let mut out = div().flex().flex_col().gap(px(16.));
        if !cfg!(windows) {
            let mac = cfg!(target_os = "macos");
            let prefix = wine_prefix(&p);
            let custom = p.get("defaultWinePrefixPath").is_some_and(|v| !v.is_null());
            let proton_path = p
                .get("defaultProtonPath")
                .and_then(Value::as_str)
                .filter(|path| self.compat.proton.iter().any(|v| v.path == *path))
                .unwrap_or_default()
                .to_string();
            let (gamemode_on, mangohud_on) = (
                prefs::flag(&p, "autoRunGamemode"),
                prefs::flag(&p, "autoRunMangohud"),
            );
            let weak = cx.entity().downgrade();
            let toggle = move |key: &'static str| {
                let weak = weak.clone();
                move |cx: &mut gpui::App| {
                    let _ = weak.update(cx, |page, cx| {
                        let current = prefs::flag(&prefs::get(), key);
                        page.set_pref(key, json!(!current), cx);
                    });
                }
            };
            let weak = cx.entity().downgrade();
            let pick = move |path: String| {
                let weak = weak.clone();
                move |cx: &mut gpui::App| {
                    let value = if path.is_empty() {
                        Value::Null
                    } else {
                        json!(path)
                    };
                    let _ = weak.update(cx, |page, cx| {
                        page.set_pref("defaultProtonPath", value.clone(), cx)
                    });
                }
            };
            let mut radios = vec![radio_row(
                0,
                // t("proton_version_auto", { ns: ["settings", "game_details"] })
                tr("game_details.proton_version_auto"),
                tr("game_details.proton_source_umu_default"),
                proton_path.is_empty(),
                pick(String::new()),
            )];
            for (i, version) in self.compat.proton.iter().enumerate() {
                radios.push(radio_row(
                    i + 1,
                    version.name.clone(),
                    version.source.clone(),
                    proton_path == version.path,
                    pick(version.path.clone()),
                ));
            }
            out = out.child(
                // __stack: gap 16, padding-top 4
                div()
                    .pt(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .when(mac, |d| {
                        d.child(mac_wine_row())
                            .children(mac_steam_row())
                            .child(mac_runs_row())
                    })
                    // the default Wine prefix (read-only, Change / Clear)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .h(px(19.))
                                    .flex()
                                    .items_center()
                                    .text_color(hex(theme::BODY))
                                    .child(tr("settings.default_wine_prefix")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .h(px(40.))
                                            .px(px(8.))
                                            .rounded(px(8.))
                                            .border_1()
                                            .border_color(theme::border())
                                            .bg(hex(theme::DARK_BACKGROUND))
                                            .flex()
                                            .items_center()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::BUTTON_SIZE))
                                            .text_color(if prefix.is_empty() {
                                                hex(0x757575)
                                            } else {
                                                hex(0xdadbe1)
                                            })
                                            .child(if prefix.is_empty() {
                                                tr("settings.no_directory_selected")
                                            } else {
                                                prefix.into()
                                            }),
                                    )
                                    .child(
                                        button("settings-prefix-change", ButtonTheme::Outline)
                                            .label(tr("settings.change"))
                                            .on_click(cx.listener(|page, _, _, cx| {
                                                page.change_wine_prefix(cx)
                                            })),
                                    )
                                    .when(custom, |d| {
                                        d.child(
                                            button("settings-prefix-clear", ButtonTheme::Outline)
                                                .label(tr("settings.clear"))
                                                .on_click(cx.listener(|page, _, _, cx| {
                                                    page.set_pref(
                                                        "defaultWinePrefixPath",
                                                        Value::Null,
                                                        cx,
                                                    )
                                                })),
                                        )
                                    }),
                            ),
                    )
                    // __proton-section: description (12px muted), the picker
                    .when(!mac, |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::MUTED))
                                        .child(tr("settings.default_proton_version_description")),
                                )
                                .child(div().flex().flex_col().gap(px(4.)).children(radios)),
                        )
                    })
                    // __global-toggles: padding-top 4, gap 12
                    .child(
                        div()
                            .pt(px(4.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(
                                div()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(hex(theme::BODY))
                                    .child(tr("settings.behavior")),
                            )
                            .when(!mac, |d| {
                                d.child(tool_toggle(
                                    "GameMode",
                                    "https://github.com/FeralInteractive/gamemode",
                                    gamemode_on,
                                    !self.compat.gamemode,
                                    SharedString::default(),
                                    "settings-autoRunGamemode",
                                    toggle("autoRunGamemode"),
                                ))
                                .child(tool_toggle(
                                    "MangoHud",
                                    "https://github.com/flightlessmango/MangoHud",
                                    mangohud_on,
                                    !self.compat.mangohud,
                                    SharedString::default(),
                                    "settings-autoRunMangohud",
                                    toggle("autoRunMangohud"),
                                ))
                            })
                            .when(mac, |d| {
                                let on = crate::services::mac_runs::is_on(&p);
                                d.child(
                                    crate::components::checkbox::checkbox(
                                        "settings-macRunLogs",
                                        on,
                                        tr("mac_runs.switch"),
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |_, _, _, cx| {
                                            let key = hydra_launch::RUN_LOGS_PREFERENCE;
                                            let patch = [(key.to_string(), (!on).into())];
                                            prefs::update(patch.into_iter().collect(), cx);
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(proton_log_toggle(
                                prefs::flag(&p, "protonLogEnabled"),
                                false,
                                SharedString::default(),
                                toggle("protonLogEnabled"),
                            )),
                    ),
            );
        }
        // settings-context-panel__group: h3, the description, the button
        if cfg!(windows) {
            let installing = self.compat.installing;
            out = out.child(
                div()
                    .pt(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .map(super::group_box)
                    .child(group_title(tr("settings.common_redist")))
                    .child(
                        div()
                            .line_height(px(20.))
                            .text_color(hex(theme::BODY))
                            .child(tr("settings.common_redist_description")),
                    )
                    .child(
                        div().flex().child(
                            button("settings-common-redist", ButtonTheme::Primary)
                                .glyph("desktop-download", 16.)
                                .label(tr(if installing {
                                    "settings.installing_common_redist"
                                } else {
                                    "settings.install_common_redist"
                                }))
                                .disabled(!self.compat.can_install || installing)
                                .on_click(
                                    cx.listener(|page, _, _, cx| page.install_common_redist(cx)),
                                ),
                        ),
                    ),
            );
        }
        out.into_any_element()
    }
}
