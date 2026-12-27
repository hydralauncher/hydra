//! The Compatibility settings tab. macOS: Hydra's Wine, the default folder of
//! the games' prefixes and Wine logs, as in the main window. Elsewhere the
//! Common Redist section (Proton, GameMode and MangoHud are Linux's): the
//! button is disabled
//! until `compat::can_install_common_redist` answers true (checked when
//! the tab mounts and every 5s). Install runs the main window's installer
//! (`compat::run_common_redist_install`, refused in test mode).

use std::time::Duration;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::section::{
    CheckItem, checkbox_list, header_return, settings_section, text, update_preference,
};
use crate::app::tr;
use crate::big_picture::components::button::Button;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::services::{mac_runs, mac_steam, mac_wine};

/// The install button's focus id.
pub const COMMON_REDIST_BUTTON_ID: &str = "compatibility-common-redist";
const REGION_ID: &str = "compatibility-section-region";
const WINE_BUTTON_ID: &str = "compatibility-wine";
const PREFIX_CHANGE_ID: &str = "compatibility-prefix-change";
const PREFIX_CLEAR_ID: &str = "compatibility-prefix-clear";
const WINE_LOGS_ID: &str = "compatibility-wine-logs";
const RUN_LOGS_ID: &str = "compatibility-run-logs";
const EXPORT_ID: &str = "compatibility-run-logs-export";
const PREFIX_PREFERENCE: &str = "defaultWinePrefixPath";

/// Where the focus starts on this system.
pub fn first_item() -> &'static str {
    if !cfg!(target_os = "macos") {
        COMMON_REDIST_BUTTON_ID
    } else if mac_wine::status().action.is_some() {
        WINE_BUTTON_ID
    } else {
        after_wine()
    }
}

/// The control below Wine's section: Steam's first button, when it has one.
fn after_wine() -> &'static str {
    mac_steam::status()
        .and_then(|status| status.actions.first().copied())
        .map_or(PREFIX_CHANGE_ID, mac_steam::Action::id)
}

/// The section's state while the tab is mounted.
#[derive(Default)]
pub struct CompatibilityState {
    /// The poll was started for this mount.
    pub requested: bool,
    /// Whether the redistributables can be installed (false until the check
    /// answers).
    pub can_install: bool,
    /// An install is running.
    pub installing: bool,
}

/// Runs the main window's install (`compat::run_common_redist_install`,
/// refused in test mode) and shows the "Installation Complete" toast when
/// it completes.
fn install(cx: &mut App) {
    let started = crate::pages::settings::compat::run_common_redist_install(|complete, cx| {
        with_state(cx, |state| state.installing = false);
        if complete {
            crate::big_picture::components::toast::show_success(
                "Installation Complete",
                hydra_bp_data::toast::ToastOptions {
                    message: Some(
                        "Common redistributables have been installed successfully.".into(),
                    ),
                    ..Default::default()
                },
                cx,
            );
        }
    });
    if started {
        with_state(cx, |state| state.installing = true);
    }
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut CompatibilityState)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.compatibility);
            cx.notify();
        });
    }
}

/// The mount's check, then one every 5s while the tab stays mounted.
pub fn poll(first: bool, _cx: &mut App) {
    if cfg!(target_os = "macos") {
        mac_wine::refresh();
        return;
    }
    crate::ui_thread::spawn(
        "bp-settings-common-redist",
        move || {
            if !first {
                std::thread::sleep(Duration::from_secs(5));
            }
            crate::pages::settings::compat::can_install_common_redist()
        },
        |can_install, cx| {
            let mounted = crate::big_picture::root().is_some_and(|root| {
                let page = &root.read(cx).pages.settings;
                page.compatibility.requested
            });
            if !mounted {
                return;
            }
            with_state(cx, |state| state.can_install = can_install);
            poll(false, cx);
        },
    );
}

/// Change: the folder explorer on the prefixes' folder.
fn pick_prefix_folder(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let current = crate::pages::settings::compat::wine_prefix(&crate::services::prefs::get());
    root.update(cx, |root, cx| {
        root.pages.settings.file_picker.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: tr("settings.default_wine_prefix"),
                initial_path: Some(current).filter(|path| !path.is_empty()),
                filters: Vec::new(),
                select_directory: true,
                select_file_and_directory: false,
                on_select: std::rc::Rc::new(|path, cx| {
                    if let Some(root) = crate::big_picture::root() {
                        root.update(cx, |root, _| root.pages.settings.file_picker.close());
                    }
                    update_preference(PREFIX_PREFERENCE, path.into(), cx);
                }),
            },
            cx,
        );
        cx.notify();
    });
}

/// A row of buttons under a section's text; Left and Right are the group's.
fn buttons(
    region: &'static str,
    items: Vec<(&'static str, gpui::SharedString, Handler)>,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    window: &mut Window,
) -> AnyElement {
    Group::horizontal(region).scope(|| {
        div()
            .relative()
            .flex()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(region))
            .children(items.into_iter().map(|(id, label, handler)| {
                Button::new(id, label)
                    .navigation_overrides(
                        FocusOverrides::new()
                            .with(FocusDirection::Up, up.clone())
                            .with(FocusDirection::Down, down.clone()),
                    )
                    .on_click(handler)
                    .render(window)
            }))
            .into_any_element()
    })
}

/// The Compatibility tab on macOS.
fn render_mac(window: &mut Window) -> AnyElement {
    let preferences = crate::services::prefs::get();
    let status = mac_wine::status();
    let wine = status.action.map(|action| {
        buttons(
            "compatibility-wine-region",
            vec![(
                WINE_BUTTON_ID,
                action.label(),
                Handler::new(move |_, _| action.run()),
            )],
            header_return(),
            FocusOverrideTarget::item(after_wine()),
            window,
        )
    });
    let above_steam = match status.action {
        Some(_) => FocusOverrideTarget::item(WINE_BUTTON_ID),
        None => header_return(),
    };
    let steam = mac_steam::status();
    let steam_actions: Vec<_> = steam
        .iter()
        .flat_map(|steam| steam.actions.iter().copied())
        .collect();
    let above_prefix = match steam_actions.first() {
        Some(action) => FocusOverrideTarget::item(action.id()),
        None => above_steam.clone(),
    };
    let steam_buttons = (!steam_actions.is_empty()).then(|| {
        buttons(
            "compatibility-steam-region",
            steam_actions
                .into_iter()
                .map(|action| {
                    let run = Handler::new(move |_, cx| action.run(cx));
                    (action.id(), action.label(), run)
                })
                .collect(),
            above_steam,
            FocusOverrideTarget::item(PREFIX_CHANGE_ID),
            window,
        )
    });
    let mut prefix_buttons = vec![(
        PREFIX_CHANGE_ID,
        tr("settings.change"),
        Handler::new(|_, cx| pick_prefix_folder(cx)),
    )];
    if preferences
        .get(PREFIX_PREFERENCE)
        .is_some_and(|value| !value.is_null())
    {
        prefix_buttons.push((
            PREFIX_CLEAR_ID,
            tr("settings.clear"),
            Handler::new(|window, cx| {
                update_preference(PREFIX_PREFERENCE, serde_json::Value::Null, cx);
                nav::set_focus(PREFIX_CHANGE_ID, window);
            }),
        ));
    }
    let prefix = buttons(
        "compatibility-prefix-region",
        prefix_buttons,
        above_prefix,
        FocusOverrideTarget::item(WINE_LOGS_ID),
        window,
    );
    let logs = checkbox_list(
        "compatibility-behavior-region",
        vec![
            CheckItem {
                id: WINE_LOGS_ID,
                label: tr("game_details.save_wine_logs"),
                checked: crate::services::prefs::flag(&preferences, "protonLogEnabled"),
                disabled: false,
                key: "protonLogEnabled",
                after: None,
            },
            CheckItem {
                id: RUN_LOGS_ID,
                label: tr("mac_runs.switch"),
                checked: mac_runs::is_on(&preferences),
                disabled: false,
                key: hydra_launch::RUN_LOGS_PREFERENCE,
                after: None,
            },
        ],
        FocusOverrideTarget::item(PREFIX_CHANGE_ID),
        FocusOverrideTarget::item(EXPORT_ID),
    );
    let export = buttons(
        "compatibility-export-region",
        vec![(
            EXPORT_ID,
            tr("mac_runs.export"),
            Handler::new(|_, cx| mac_runs::export(cx)),
        )],
        FocusOverrideTarget::item(RUN_LOGS_ID),
        FocusOverrideTarget::Block,
        window,
    );
    let description = [
        mac_wine::text("mac_wine.description", &[]),
        tr("mac_wine.credits"),
        status.text,
    ]
    .join(" ");
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(settings_section(
            &mac_wine::text("mac_wine.title", &[]),
            text(description.trim_end()),
            wine,
        ))
        .children(steam.map(|steam| {
            let about = [
                tr("mac_steam.description"),
                tr("mac_steam.privacy"),
                steam.text,
            ];
            settings_section(
                &tr("mac_steam.title"),
                text(&about.join(" ")),
                steam_buttons,
            )
        }))
        .child(settings_section(
            &tr("settings.default_wine_prefix"),
            text(&crate::pages::settings::compat::wine_prefix(&preferences)),
            Some(prefix),
        ))
        .child(settings_section(
            &tr("settings.behavior"),
            div().into_any_element(),
            Some(logs),
        ))
        .child(settings_section(
            &tr("mac_runs.title"),
            text(format!("{} {}", tr("mac_runs.description"), mac_runs::saved()).trim_end()),
            Some(export),
        ))
        .into_any_element()
}

/// The Compatibility tab.
pub fn render(state: &CompatibilityState, window: &mut Window) -> AnyElement {
    if cfg!(target_os = "macos") {
        return render_mac(window);
    }
    let button = Group::vertical(REGION_ID).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .child(nav::elements::region_probe(REGION_ID))
            .child(
                Button::new(
                    COMMON_REDIST_BUTTON_ID,
                    if state.installing {
                        "Installing Common Redist..."
                    } else {
                        "Install Common Redist"
                    },
                )
                .full_width()
                .disabled(!state.can_install)
                .loading(state.installing)
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(FocusDirection::Up, header_return())
                        .with(FocusDirection::Down, FocusOverrideTarget::Block),
                )
                // the main window's install (refused in test mode), then
                // the success toast
                .on_click(Handler::new(|_, cx| install(cx)))
                .render(window),
            )
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(settings_section(
            "Common Redist",
            text("Install the Microsoft redistributables required by some Windows games."),
            Some(button),
        ))
        .into_any_element()
}
