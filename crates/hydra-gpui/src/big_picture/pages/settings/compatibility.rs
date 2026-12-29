//! The Compatibility settings tab, for a sofa. On Linux the defaults every
//! game starts with: the Proton version, the folder of the Wine prefixes,
//! GameMode, MangoHud and Proton's logs. On Windows the common
//! redistributables. macOS has nothing to set, so the tab isn't shown there.
//!
//! The values, the checks and the install are the main window's
//! (`game::compat`, `pages::settings::compat`). `game::compat::available()`
//! shows the Linux page on another system in a test.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_data::toast::ToastOptions;
use hydra_bp_nav::FocusDirection;
use serde_json::{Value, json};

use super::section::{header_return, update_preference};
use crate::app::{tr, tr_with};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::proton_choices::{Choice, choices, folder_name, is_gone};
use crate::big_picture::components::tv_dialog::{
    Rows, Sizes, TvButton, TvDialog, paragraph, scrolled, summary,
};
use crate::big_picture::components::tv_section::{column, folder_row, section};
use crate::big_picture::components::{exact, toast};
use crate::big_picture::modals::compat_tool::{Switch, row};
use crate::big_picture::modals::file_explorer::FileExplorerOptions;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::game::compat;

const COMMON_REDIST_BUTTON_ID: &str = "compatibility-common-redist";
const PROTON_ID: &str = "compatibility-proton";
const CHANGE_ID: &str = "compatibility-prefix-change";
const RESET_ID: &str = "compatibility-prefix-reset";
const REGION_ID: &str = "compatibility-section-region";
const PROTON_LIST: &str = "compatibility-proton-version";
const PROTON_SCROLL: &str = "compatibility-proton-versions";
/// The rows that stand in for the versions being looked for.
const SKELETONS: usize = 3;
const SHIMMER_MS: f32 = 1500.;
const TOAST_MS: u64 = 5000;

/// The section's state while the tab is mounted.
#[derive(Default)]
pub struct CompatibilityState {
    pub requested: bool,
    /// Windows: whether the redistributables can be installed (None until
    /// the check answers), and whether an install runs.
    can_install: Option<bool>,
    installing: bool,
    /// Linux: the chosen prefix folder isn't there (a card taken out).
    folder_missing: bool,
    proton: ModalMotion,
    proton_scroll: gpui::ScrollHandle,
}

/// The tab has something to set here.
pub fn available() -> bool {
    cfg!(windows) || compat::available()
}

/// The tab's first focus.
pub fn initial_focus() -> &'static str {
    if compat::available() {
        PROTON_ID
    } else {
        COMMON_REDIST_BUTTON_ID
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

/// The tab mounted: what it shows is read.
pub fn mounted(cx: &mut App) {
    if compat::available() {
        compat::load_tools();
        check_folder();
    } else {
        poll(true, cx);
    }
}

// ---- Windows: the common redistributables

/// Runs the main window's install (`compat::run_common_redist_install`,
/// refused in test mode) and shows the "Installation Complete" toast when
/// it completes.
fn install(cx: &mut App) {
    let started = crate::pages::settings::compat::run_common_redist_install(|complete, cx| {
        with_state(cx, |state| state.installing = false);
        if complete {
            toast::show_success(
                "Installation Complete",
                ToastOptions {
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

/// The mount's check, then one every 5s while the tab stays mounted.
fn poll(first: bool, _cx: &mut App) {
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
            with_state(cx, |state| state.can_install = Some(can_install));
            poll(false, cx);
        },
    );
}

fn redist(state: &CompatibilityState, sizes: &Sizes, window: &mut Window) -> AnyElement {
    let waiting = state.can_install == Some(false) && !state.installing;
    let button = TvButton::new(
        COMMON_REDIST_BUTTON_ID,
        exact(if state.installing {
            "Installing Common Redist..."
        } else {
            "Install Common Redist"
        }),
    )
    .row(waiting.then(|| exact("The installers are not downloaded yet. Try again in a moment.")))
    .icon("download-simple")
    .loading(state.installing)
    .on_click(Handler::new(|_, cx| install(cx)))
    .render(sizes, &page_rows([vec![COMMON_REDIST_BUTTON_ID]]), window);
    section(
        exact("Common Redist"),
        Some(exact(
            "Install the Microsoft redistributables required by some Windows games.",
        )),
        button,
        sizes,
    )
}

// ---- Linux: the defaults

fn preference(key: &str) -> Option<String> {
    crate::app::preferences()
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Looks whether the chosen prefix folder is there (Hydra's own one is made
/// when a game needs it).
fn check_folder() {
    let Some(folder) = preference("defaultWinePrefixPath") else {
        return;
    };
    crate::ui_thread::spawn(
        "bp-compat-folder",
        move || !Path::new(&folder).is_dir(),
        |missing, cx| with_state(cx, |state| state.folder_missing = missing),
    );
}

/// Whether two paths are the same folder.
fn same_folder(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(a) == real(b)
}

/// The default folder is `folder` from now on; None is Hydra's own.
fn save_folder(folder: Option<PathBuf>, cx: &mut App) {
    let (value, message) = match folder {
        Some(folder) => (
            json!(folder.to_string_lossy()),
            "Games you already have stay in their folder. New games use this one.",
        ),
        None => (
            Value::Null,
            "Games you already have stay in their folder. New games use Hydra's own.",
        ),
    };
    update_preference("defaultWinePrefixPath", value, cx);
    with_state(cx, |state| state.folder_missing = false);
    toast::show_success(
        exact("Default folder changed").to_string(),
        ToastOptions {
            message: Some(exact(message).to_string()),
            duration: Some(TOAST_MS),
            ..Default::default()
        },
        cx,
    );
}

/// Change: the folder list, on the places of this device or on the folder
/// chosen before.
fn choose_folder(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let initial_path = preference("defaultWinePrefixPath");
    let places = initial_path.is_none();
    root.update(cx, |root, cx| {
        root.pages.settings.file_picker.open_for_download(
            FileExplorerOptions {
                title: exact(&tr("settings.default_wine_prefix")),
                initial_path,
                select_directory: true,
                on_select: std::rc::Rc::new(folder_chosen),
                ..Default::default()
            },
            None,
            places,
        );
        cx.notify();
    });
}

/// A folder came back from the folder list: used once files and links can
/// be made in it, refused in the list otherwise.
fn folder_chosen(path: String, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let visit = root.read(cx).pages.settings.file_picker.visit();
    let folder = PathBuf::from(&path);
    let current = compat::default_prefix_root();
    let own = hydra_db::paths::native_user_data().map(|d| d.join("wine-prefixes"));
    crate::ui_thread::spawn(
        "bp-compat-check-folder",
        move || {
            let is = |other: Option<PathBuf>| other.is_some_and(|o| same_folder(&folder, &o));
            let (unchanged, own) = (is(current), is(own));
            let check = hydra_launch::wine::check_prefix_root(&folder);
            (check, unchanged, (!own).then_some(folder))
        },
        move |(check, unchanged, folder), cx| {
            let accepted = root.update(cx, |root, cx| {
                cx.notify();
                let picker = &mut root.pages.settings.file_picker;
                // closed or moved on while this ran
                if !picker.is_open() || picker.visit() != visit {
                    picker.refuse(&path, gpui::SharedString::default());
                    return false;
                }
                match check {
                    Ok(()) => {
                        picker.close();
                        true
                    }
                    Err(problem) => {
                        let why = crate::pages::settings::compat::prefix_root_problem(problem);
                        picker.refuse(&path, exact(&why));
                        false
                    }
                }
            });
            if accepted && !unchanged {
                save_folder(folder, cx);
            }
        },
    );
}

/// The rows of the page: up from the first one goes to the header, left to
/// the sidebar.
fn page_rows<const N: usize>(rows: [Vec<&str>; N]) -> Rows {
    Rows::new(rows)
        .columns()
        .edge(FocusDirection::Up, Some(header_return()))
        .edge(FocusDirection::Left, None)
}

fn auto() -> (gpui::SharedString, gpui::SharedString) {
    (
        exact("Auto"),
        exact("Uses the default UMU-managed Proton version."),
    )
}

/// The default's choices.
fn proton_choices() -> Vec<Choice> {
    choices(
        auto(),
        &preference("defaultProtonPath").unwrap_or_default(),
        "Not installed any more. Games use Auto.",
        compat::tools().as_ref(),
    )
}

fn defaults(state: &CompatibilityState, sizes: &Sizes, window: &mut Window) -> AnyElement {
    let custom = preference("defaultWinePrefixPath").is_some();
    let mut folder_buttons = vec![CHANGE_ID];
    if custom {
        folder_buttons.push(RESET_ID);
    }
    let [gamemode, mangohud, logs] = Switch::ALL.map(|switch| vec![switch.settings_id()]);
    let rows = page_rows([vec![PROTON_ID], folder_buttons, gamemode, mangohud, logs]);
    let tools = compat::tools();

    let chosen = preference("defaultProtonPath").unwrap_or_default();
    let (name, detail) = if chosen.is_empty() {
        auto()
    } else if is_gone(&chosen, tools.as_ref()) {
        (
            folder_name(&chosen),
            exact("Not installed any more. Games use Auto until you choose another."),
        )
    } else {
        proton_choices()
            .into_iter()
            .find(|choice| choice.chosen)
            .map(|choice| (choice.name, choice.detail))
            .unwrap_or_else(auto)
    };
    let mut proton = TvButton::new(PROTON_ID, name)
        .row(Some(detail))
        .trailing_icon("caret-right")
        .on_click(Handler::new(|_, cx| {
            with_state(cx, |state| {
                state.proton_scroll = Default::default();
                state.proton.set_visible(true, Instant::now());
            })
        }));
    if is_gone(&chosen, tools.as_ref()) {
        proton = proton.icon("warning-circle-fill");
    }
    let proton = section(
        exact("Default Proton Version"),
        Some(exact(
            "Choose which Proton version Hydra should use by default for compatible games.",
        )),
        proton.render(sizes, &rows, window),
        sizes,
    );

    let mut buttons = vec![
        TvButton::new(CHANGE_ID, exact("Change"))
            .on_click(Handler::new(|_, cx| choose_folder(cx)))
            .render(sizes, &rows, window),
    ];
    if custom {
        buttons.push(
            TvButton::new(RESET_ID, exact("Reset"))
                .on_click(Handler::new(|window, cx| {
                    // the button goes away
                    nav::set_focus(CHANGE_ID, window);
                    save_folder(None, cx);
                }))
                .render(sizes, &rows, window),
        );
    }
    let path = compat::default_prefix_root()
        .map(|root| root.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder = section(
        exact(&tr("settings.default_wine_prefix")),
        Some(exact(if state.folder_missing {
            "This folder is not available. Connect its drive, or choose another folder. Games in it may not start."
        } else {
            "Each game gets its own folder here. A change is only for new games."
        })),
        folder_row(path.into(), state.folder_missing, buttons, sizes),
        sizes,
    );

    let switches = Switch::ALL
        .map(|switch| {
            row(
                switch,
                switch.settings_id(),
                None,
                tools.as_ref(),
                move |on, cx| update_preference(switch.key(), Value::Bool(on), cx),
            )
            .render(sizes, &rows, window)
        })
        .into_iter()
        .collect();
    let behavior = section(
        exact(&tr("settings.behavior")),
        None,
        column(switches, sizes),
        sizes,
    );
    div()
        .flex()
        .flex_col()
        .gap(px((sizes.gap * 1.4).round()))
        .w_full()
        .child(proton)
        .child(folder)
        .child(behavior)
        .into_any_element()
}

/// The tab.
pub fn render(state: &CompatibilityState, window: &mut Window) -> AnyElement {
    let sizes = Sizes::of(window);
    Group::vertical(REGION_ID).scope(|| {
        let content = if compat::available() {
            defaults(state, &sizes, window)
        } else {
            redist(state, &sizes, window)
        };
        div()
            .relative()
            .w_full()
            .child(nav::elements::region_probe(REGION_ID))
            .child(content)
            .into_any_element()
    })
}

/// The Proton versions' dialog, while it is open.
pub fn render_dialog(state: &CompatibilityState, window: &mut Window) {
    if !state.proton.mounted(Instant::now()) {
        return;
    }
    let close = Handler::new(|_, cx| {
        with_state(cx, |state| state.proton.set_visible(false, Instant::now()))
    });
    let loading = compat::tools().is_none();
    let list = proton_choices();
    let ids: Vec<String> = list.iter().map(|choice| choice.id(PROTON_LIST)).collect();
    let initial = list.iter().position(|c| c.chosen && !c.gone).unwrap_or(0);
    let focus = nav::current_focus_id();
    let at = ids.iter().position(|id| Some(id) == focus.as_ref());
    let counter = (!loading && ids.len() > 1).then(|| {
        tr_with(
            "big_picture.compat_proton_position",
            &[
                ("position", (at.unwrap_or(initial) + 1).to_string().into()),
                ("total", ids.len().to_string().into()),
            ],
        )
    });
    TvDialog {
        layer_id: "compatibility-proton-dialog",
        title: exact("Default Proton Version"),
        initial_focus: ids[initial].clone(),
        back_label: "Close",
        on_close: close,
        busy: false,
        narrow: false,
        rows: Rows::new(ids.into_iter().map(|id| vec![id])),
        footer: Vec::new(),
    }
    .render_with_note(counter, &state.proton, window, |sizes, rows, window| {
        let mut content = vec![paragraph(
            exact(&tr("settings.default_proton_version_description")),
            sizes,
        )];
        if !loading && list.iter().all(|c| c.path.is_empty() || c.gone) {
            content.push(summary(
                "download-simple",
                exact("No Proton versions were found in Steam. Auto still works."),
                sizes,
            ));
        }
        let buttons = nav::elements::in_scroll(PROTON_SCROLL, || {
            Group::vertical(PROTON_LIST).generated().scope(|| {
                let mut buttons: Vec<AnyElement> = list
                    .iter()
                    .map(|choice| {
                        let gone = choice.gone;
                        choice
                            .button(PROTON_LIST, move |path, cx| {
                                if !gone {
                                    let value = (!path.is_empty()).then_some(path);
                                    update_preference("defaultProtonPath", json!(value), cx);
                                }
                                with_state(cx, |state| {
                                    state.proton.set_visible(false, Instant::now())
                                });
                            })
                            .render(sizes, rows, window)
                    })
                    .collect();
                if loading {
                    window.request_animation_frame();
                    buttons.extend((0..SKELETONS).map(|_| {
                        crate::big_picture::components::skeleton::skeleton(SHIMMER_MS, window)
                            .flex_none()
                            .h(px(sizes.button))
                            .rounded(px(6.))
                            .into_any_element()
                    }));
                }
                div()
                    .p(px(crate::big_picture::components::tv_dialog::OUTLINE))
                    .child(column(buttons, sizes))
                    .into_any_element()
            })
        });
        // what the title, the texts and the footer leave of the window: the
        // texts may take two lines each
        let texts = content.len() as f32;
        let others = sizes.title * 1.3
            + sizes.pad * 4.
            + (sizes.body * 2.9 + sizes.gap) * texts
            + sizes.gap
            + sizes.small * 1.6;
        let room = f32::from(window.viewport_size().height) - 64. - others;
        content.push(
            div()
                .flex()
                .flex_col()
                .max_h(px(room.max(sizes.button * 2.).round()))
                .child(scrolled(PROTON_SCROLL, &state.proton_scroll, 0., buttons))
                .into_any_element(),
        );
        content
    });
}
