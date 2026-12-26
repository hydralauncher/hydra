//! The game options' Compatibility tab on Linux: the game's Wine prefix,
//! Winetricks, GameMode / MangoHud and the Proton version. The settings are
//! stored on the game record, where launches read them.
//!
//! `HYDRA_DEV_SHOW_COMPATIBILITY=1` shows the tab on other systems so its
//! layout can be checked. In test mode it can name a folder instead, which
//! then stands in for the home folder: the Proton versions are read from it,
//! a tool is there when `bin/<command>` is, and `slow` delays the answer.

use std::cell::RefCell;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MotionDurationExt, PaintQuad, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, millis, point,
    prelude::*, px, svg,
};
use hydra_core::{library_actions, linux_compat};
use hydra_db::keys;
use serde_json::{Map, Value, json};

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::selectable_text::SelectableText;
use crate::components::tooltip::{self, Place};
use crate::components::{ButtonTheme, button, toast};
use crate::services::epic_linux::{self, GameCompatibility};
use crate::services::epic_prefix::{self, Repair};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// An installed Proton version: its name, folder and where it comes from.
#[derive(Clone)]
pub(crate) struct Proton {
    pub name: SharedString,
    pub path: String,
    pub source: SharedString,
}

/// Where a Proton folder comes from.
pub(crate) fn proton_source(path: &str, compatibility_tool: bool) -> SharedString {
    if compatibility_tool || path.contains("compatibilitytools.d") {
        t("game_details.proton_source_compatibility_tools")
    } else {
        t("game_details.proton_source_steam")
    }
}

/// What launches can use on this device.
#[derive(Clone)]
pub(crate) struct Tools {
    pub gamemode: bool,
    pub mangohud: bool,
    winetricks: bool,
    pub proton: Vec<Proton>,
    /// The home folder's real path, as the versions' paths are.
    pub home: Option<PathBuf>,
}

/// The folder that stands in for the home folder in a test run.
fn dev_home() -> Option<PathBuf> {
    hydra_core::test_mode::account_writes_blocked()
        .then(|| std::env::var_os("HYDRA_DEV_SHOW_COMPATIBILITY"))
        .flatten()
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
}

/// How long the check takes with a "slow" sample home.
const SLOW_SAMPLE: std::time::Duration = std::time::Duration::from_secs(4);

/// Looks for GameMode, MangoHud and Winetricks (the checks a launch makes)
/// and the installed Proton versions, Flatpak tools included, on a worker.
pub(crate) fn read_tools(done: impl FnOnce(Tools, &mut App) + Send + 'static) {
    ui_thread::spawn(
        "compat-tools",
        || {
            let dev = dev_home();
            if dev.as_ref().is_some_and(|dev| dev.join("slow").exists()) {
                std::thread::sleep(SLOW_SAMPLE);
            }
            let found = |command: &str, real: fn() -> bool| match &dev {
                Some(dev) => dev.join("bin").join(command).exists(),
                None => real(),
            };
            let gamemode = found("gamemoderun", hydra_launch::tools::gamemode_available);
            let mangohud = found("mangohud", hydra_launch::tools::mangohud_available);
            let winetricks = found("winetricks", hydra_launch::tools::winetricks_available);
            let home = dev.or_else(dirs::home_dir);
            let versions = home
                .as_deref()
                .map(hydra_launch::umu::installed_proton_versions)
                .unwrap_or_default();
            let home = home.map(|home| home.canonicalize().unwrap_or(home));
            (gamemode, mangohud, winetricks, versions, home)
        },
        move |(gamemode, mangohud, winetricks, versions, home), cx| {
            let proton = versions
                .into_iter()
                .map(|v| {
                    let path = v.path.to_string_lossy().into_owned();
                    Proton {
                        source: proton_source(&path, v.source == "compatibility_tools"),
                        name: v.name.into(),
                        path,
                    }
                })
                .collect();
            let tools = Tools {
                gamemode,
                mangohud,
                winetricks,
                proton,
                home,
            };
            done(tools, cx);
        },
    );
}

#[derive(Default)]
struct State {
    shop: String,
    object_id: String,
    generation: u64,
    /// None until the first answer.
    tools: Option<Tools>,
    /// A managed Epic install's compatibility: the answer and the scope it
    /// was asked for, and the scope being asked.
    linux: Option<(String, Option<GameCompatibility>)>,
    linux_pending: Option<String>,
    /// The older prefix the game can go back to, for the scope it was asked
    /// for (the answer is None until the folders are read).
    older_prefix: Option<(String, Option<Repair>)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn t(key: &str) -> SharedString {
    tr(key)
}

/// The tab shows on Linux only.
pub fn available() -> bool {
    cfg!(target_os = "linux") || std::env::var_os("HYDRA_DEV_SHOW_COMPATIBILITY").is_some()
}

fn record() -> Map<String, Value> {
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    app::db()
        .get_in(keys::GAMES, &keys::game(&shop, &object_id))
        .unwrap_or_default()
}

fn update(f: impl FnOnce(&mut Map<String, Value>), cx: &mut App) {
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    let _ = library_actions::update_game_record(&app::db(), &keys::game(&shop, &object_id), f);
    crate::shell::reload_library(cx);
    cx.refresh_windows();
}

/// The tab opened on a game.
fn opened(shop: &str, object_id: &str) {
    with(|s| {
        s.shop = shop.to_string();
        s.object_id = object_id.to_string();
        s.linux = None;
        s.linux_pending = None;
        s.older_prefix = None;
    });
    load_tools();
}

/// Reads the tools and the Proton versions again; [`tools`] is None until
/// they answer.
pub(crate) fn load_tools() {
    with(|s| s.tools = None);
    check_tools(|_, _| ());
}

/// [`load_tools`] that keeps the last answer until the new one, which `done`
/// gets too.
pub(crate) fn check_tools(done: impl FnOnce(&Tools, &mut App) + Send + 'static) {
    let generation = with(|s| {
        s.generation += 1;
        s.generation
    });
    read_tools(move |tools, cx| {
        if with(|s| s.generation) != generation {
            return;
        }
        with(|s| s.tools = Some(tools.clone()));
        done(&tools, cx);
        cx.refresh_windows();
    });
}

/// What launches can use, once it was read.
pub(crate) fn tools() -> Option<Tools> {
    with(|s| s.tools.clone())
}

/// The default prefix folder: the `defaultWinePrefixPath` preference, else
/// `<userData>/wine-prefixes`.
pub(crate) fn default_prefix_root() -> Option<PathBuf> {
    let configured = app::preferences()
        .get("defaultWinePrefixPath")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    configured.or_else(|| hydra_db::paths::native_user_data().map(|d| d.join("wine-prefixes")))
}

/// The compatibility answer's scope: it is asked again when one of these
/// changes.
fn compatibility_scope(shop: &str, object_id: &str, game: &Map<String, Value>) -> String {
    json!([
        shop,
        object_id,
        game.get("epicInstallation").and_then(|i| i.get("owner")),
        game.get("epicImportScope"),
        game.get("winePrefixPath"),
        game.get("protonPath"),
    ])
    .to_string()
}

/// What a managed Epic install actually runs with (None while it is read,
/// and for other games), read on a worker without preparing anything.
fn linux_compatibility(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<GameCompatibility> {
    if !cfg!(target_os = "linux") || shop != "epic" {
        return None;
    }
    let scope = compatibility_scope(shop, object_id, game);
    let (answer, pending) = with(|s| (s.linux.clone(), s.linux_pending.clone()));
    if let Some((asked, value)) = answer
        && asked == scope
    {
        return value;
    }
    if pending.as_deref() != Some(scope.as_str()) {
        with(|s| s.linux_pending = Some(scope.clone()));
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        ui_thread::spawn(
            "epic-linux-compatibility",
            move || epic_linux::game_compatibility(&shop, &object_id),
            move |value, cx| {
                let current = with(|s| {
                    let current = s.linux_pending.as_deref() == Some(scope.as_str());
                    if current {
                        s.linux = Some((scope, value));
                        s.linux_pending = None;
                    }
                    current
                });
                if current {
                    cx.refresh_windows();
                }
            },
        );
    }
    None
}

/// The older prefix a managed Epic game can go back to, read on a worker.
/// Not while the game runs.
pub(crate) fn older_prefix(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<Repair> {
    if shop != "epic" || epic_prefix::in_use(object_id) {
        return None;
    }
    let scope = compatibility_scope(shop, object_id, game);
    if let Some((asked, repair)) = with(|s| s.older_prefix.clone())
        && asked == scope
    {
        return repair;
    }
    with(|s| s.older_prefix = Some((scope.clone(), None)));
    epic_prefix::check(object_id, game, move |repair, cx| {
        let current = with(|s| match &mut s.older_prefix {
            Some((asked, answer)) if *asked == scope => {
                *answer = repair;
                true
            }
            _ => false,
        });
        if current {
            cx.refresh_windows();
        }
    });
    None
}

/// The tab's question was answered.
pub(crate) fn answer_older_prefix(object_id: &str, repair: &Repair, use_older: bool, cx: &mut App) {
    // the game may have started while the question was open
    if epic_prefix::in_use(object_id) {
        return;
    }
    if epic_prefix::answer(object_id, repair, use_older, cx) {
        crate::services::cloud_saves::sync_environment_changed("epic", object_id);
    }
}

/// The prefix the tab shows: the game's prefix, else Hydra's default for it
/// (Epic picks its own automatically).
fn displayed_prefix(shop: &str, object_id: &str, game: &Map<String, Value>) -> Option<String> {
    let custom = game
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    custom.or_else(|| {
        (shop != "epic")
            .then(|| default_prefix(object_id, game))
            .flatten()
    })
}

/// The prefix the game runs in without one of its own.
pub(crate) fn default_prefix(object_id: &str, game: &Map<String, Value>) -> Option<String> {
    let preferences = app::preferences();
    hydra_launch::wine::Roots::current()
        .and_then(|roots| {
            let preferences = preferences.as_object()?;
            crate::services::prefs::default_wine_prefix(&roots, preferences, object_id, game)
        })
        // other systems have no built-in root: only to see the tab there
        .or_else(|| default_prefix_root().map(|root| root.join(object_id)))
        .map(|prefix| prefix.to_string_lossy().into_owned())
}

/// Picks the game's Wine prefix folder (the real path, which must be a
/// valid prefix).
fn select_wine_prefix(current: String) {
    let start = PathBuf::from(&current);
    let root = default_prefix_root();
    ui_thread::spawn(
        "pick-wine-prefix",
        move || {
            if let Some(path) = std::env::var_os("HYDRA_DEV_PICK_FOLDERS") {
                return Some(PathBuf::from(path));
            }
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            if start.is_dir() {
                dialog = dialog.set_directory(start);
            } else if let Some(root) = root.filter(|r| r.is_dir()) {
                dialog = dialog.set_directory(root);
            }
            dialog.pick_folder()
        },
        |picked: Option<PathBuf>, cx| {
            let Some(picked) = picked else { return };
            if let Err((title, description)) = apply_picked_prefix(picked, cx) {
                toast::error_with(t(title), t(description), toast::DEFAULT_MS, cx);
            }
        },
    );
}

/// A picked prefix folder: its real path, checked, stored on the game
/// record (and the cloud save follow-up). Err holds the toast's keys.
fn apply_picked_prefix(picked: PathBuf, cx: &mut App) -> Result<(), (&'static str, &'static str)> {
    let real = std::fs::canonicalize(&picked).unwrap_or(picked);
    if !linux_compat::validate_prefix(&real) {
        return Err((
            "game_details.invalid_wine_prefix_path",
            "game_details.invalid_wine_prefix_path_description",
        ));
    }
    let path = real.to_string_lossy().to_string();
    let previous = record()
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .map(str::to_string);
    update(
        |g| {
            g.insert("winePrefixPath".into(), json!(path));
        },
        cx,
    );
    prefix_changed(previous, Some(&path));
    Ok(())
}

// ---- Big Picture's Compatibility tab

/// The tab mounted on a game: the same availability and Proton loads.
pub(crate) fn bp_opened(shop: &str, object_id: &str) {
    opened(shop, object_id);
}

/// What a managed Epic install runs with (`linux_compatibility`).
pub(crate) fn bp_linux_compatibility(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<GameCompatibility> {
    linux_compatibility(shop, object_id, game)
}

/// Sets the game's Wine prefix: a folder from Big Picture's own explorer,
/// or None to clear. Err holds a toast's keys.
pub(crate) fn bp_set_wine_prefix(
    path: Option<String>,
    cx: &mut App,
) -> Result<(), (&'static str, &'static str)> {
    match path {
        Some(path) => apply_picked_prefix(PathBuf::from(path), cx),
        None => {
            let previous = record()
                .get("winePrefixPath")
                .and_then(Value::as_str)
                .map(str::to_string);
            update(
                |g| {
                    g.insert("winePrefixPath".into(), Value::Null);
                },
                cx,
            );
            prefix_changed(previous, None);
            Ok(())
        }
    }
}

/// Sets the game's Proton folder ("" is Auto).
pub(crate) fn bp_select_proton(path: String, cx: &mut App) {
    select_proton(path, cx);
}

/// Sets the game's GameMode, MangoHud or Proton log flag to `checked`.
pub(crate) fn bp_set_flag(key: &'static str, checked: bool, cx: &mut App) {
    update(
        |g| {
            g.insert(key.into(), json!(checked));
        },
        cx,
    );
}

/// The game's own GameMode, MangoHud or Proton log flag.
pub(crate) fn flag(key: &str) -> bool {
    record().get(key).and_then(Value::as_bool) == Some(true)
}

/// Flips the game's GameMode, MangoHud or Proton log flag.
fn toggle(key: &'static str, cx: &mut App) {
    let next = record().get(key).and_then(Value::as_bool) != Some(true);
    update(
        |g| {
            g.insert(key.into(), json!(next));
        },
        cx,
    );
}

/// Saves the Proton choice: "" is Auto (null), else a valid Proton folder.
fn select_proton(path: String, cx: &mut App) {
    if path.is_empty() {
        update(
            |g| {
                g.insert("protonPath".into(), Value::Null);
            },
            cx,
        );
        return;
    }
    let real = std::fs::canonicalize(&path).unwrap_or_else(|_| PathBuf::from(&path));
    if !linux_compat::is_valid_proton_dir(&real) {
        toast::error(t("game_details.proton_version_update_error"), cx);
        return;
    }
    let real = real.to_string_lossy().to_string();
    update(
        |g| {
            g.insert("protonPath".into(), json!(real));
        },
        cx,
    );
}

/// Opens winetricks on the game's prefix; a managed Epic install opens it
/// through umu in its prepared prefix (on a worker).
fn open_winetricks(_prefix: String, managed_epic: Option<String>, cx: &mut App) {
    let toast_result = |opened: bool, cx: &mut App| {
        if opened {
            toast::success(t("game_details.winetricks_opened"), cx);
        } else {
            toast::error(t("game_details.winetricks_open_error"), cx);
        }
    };
    if let Some(object_id) = managed_epic {
        ui_thread::spawn(
            "epic-winetricks",
            move || crate::services::epic_linux::open_winetricks(&object_id),
            move |opened, cx| toast_result(opened, cx),
        );
        return;
    }
    // the prefix launches use (a prefix the Electron app made included),
    // winetricks detached
    let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
    let db = app::db();
    ui_thread::spawn(
        "open-winetricks",
        move || hydra_launch::open_game_winetricks(&db, &shop, &object_id),
        move |opened, cx| toast_result(opened, cx),
    );
}

/// After a prefix change: a changed prefix is a new save location, so the
/// automatic cloud save sync runs ("environment-changed").
fn prefix_changed(previous: Option<String>, next: Option<&str>) {
    if previous.as_deref() != next {
        let (shop, object_id) = with(|s| (s.shop.clone(), s.object_id.clone()));
        crate::services::cloud_saves::sync_environment_changed(&shop, &object_id);
    }
}

/// The section header: the title (21px bold) and its description.
fn header(title: SharedString, description: Option<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .h(px(28.))
                .flex()
                .items_center()
                .text_size(px(21.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(hex(theme::BODY))
                .child(title),
        )
        .children(description.map(|d| div().text_color(hex(theme::BODY)).child(d)))
        .into_any_element()
}

/// A tool's row: the box, "Automatically run with" (its tooltip says why it
/// is disabled) and the tool's link.
pub(crate) fn tool_toggle(
    name: &'static str,
    url: &'static str,
    checked: bool,
    disabled: bool,
    tip: SharedString,
    key: &'static str,
    on_toggle: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let prefix = t(if name == "MangoHud" {
        "game_details.run_with_mangohud_prefix"
    } else {
        "game_details.run_with_gamemode_prefix"
    });
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .when(disabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .child(
            checkbox(
                SharedString::from(format!("compat-{key}")),
                checked,
                "",
                disabled,
            )
            .on_click(move |_, _, cx| {
                if !disabled {
                    on_toggle(cx);
                }
            }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(tooltip::attach(
                    div()
                        .id(SharedString::from(format!("compat-{key}-label")))
                        .text_color(hex(theme::BODY))
                        .child(prefix),
                    format!("compat-{key}-label"),
                    tip,
                    Place::Top,
                ))
                // the link (#c0c1c7) with the external link icon
                .child(
                    div()
                        .id(SharedString::from(format!("compat-{key}-link")))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_color(hex(0xc0c1c7))
                        .on_click(move |_, _, _| crate::services::checkout::open_external(url))
                        .child(name)
                        .child(
                            svg()
                                .path(icon("link-external"))
                                .size(px(16.))
                                .text_color(hex(0xc0c1c7)),
                        ),
                ),
        )
        .into_any_element()
}

/// A managed Epic install. Proton's log stays off for these: it would hold
/// the launch command, which carries Epic credentials.
pub(crate) fn is_managed_epic(shop: &str, game: &Map<String, Value>) -> bool {
    shop == "epic"
        && game
            .get("epicInstallation")
            .is_some_and(|i| !i.is_null() && i != &Value::Bool(false))
}

pub(crate) fn proton_log_toggle(
    checked: bool,
    disabled: bool,
    tip: SharedString,
    on_toggle: impl Fn(&mut App) + 'static,
) -> AnyElement {
    div()
        .flex()
        .child(tooltip::attach(
            checkbox(
                "compat-protonLogEnabled",
                checked,
                t("game_details.save_proton_logs"),
                disabled,
            )
            .on_click(move |_, _, cx| {
                if !disabled {
                    on_toggle(cx);
                }
            }),
            "compat-protonLogEnabled",
            tip,
            Place::Top,
        ))
        .into_any_element()
}

/// A Proton option: the circle (its dot growing in, 150ms), the label
/// underlined with 1px dots; the source shows as a tooltip.
pub(crate) fn radio_row(
    index: usize,
    name: SharedString,
    description: SharedString,
    selected: bool,
    on_pick: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let dot = if selected { 8.0 } else { 0.0 };
    let owner = format!("proton-option-{index}");
    div()
        .id(SharedString::from(format!("proton-row-{index}")))
        .py(px(4.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .on_click(move |_, _, cx| on_pick(cx))
        .child(
            div()
                .id(SharedString::from(format!("proton-radio-{index}")))
                .size(px(20.))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if selected {
                    hex(theme::BODY)
                } else {
                    theme::border()
                })
                .bg(hex(theme::DARK_BACKGROUND))
                .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id(SharedString::from(format!("proton-dot-{index}")))
                        .size(px(dot))
                        .rounded_full()
                        .bg(white(if selected { 1.0 } else { 0.0 }))
                        .transitions(|t| {
                            t.size(millis(150).with_easing(ease))
                                .bg(millis(150).with_easing(ease))
                        }),
                ),
        )
        .child(tooltip::attach(
            div()
                .id(SharedString::from(format!("proton-label-{index}")))
                .relative()
                .text_size(px(theme::BODY_SIZE))
                .text_color(hex(theme::BODY))
                .child(name)
                // a dotted underline (1px dots, 1px apart)
                .child(
                    canvas(
                        |_, _, _| (),
                        |bounds, _, window, _| {
                            let y = bounds.origin.y + bounds.size.height - px(2.);
                            let dots = (f32::from(bounds.size.width) / 2.0).floor() as i32;
                            for i in 0..dots {
                                let x = bounds.origin.x + px(i as f32 * 2.0);
                                window.paint_quad(
                                    PaintQuad::new(gpui::Bounds::new(
                                        point(x, y),
                                        gpui::size(px(1.), px(1.)),
                                    ))
                                    .background(hex(theme::BODY)),
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                ),
            owner,
            description,
            Place::Top,
        ))
        .into_any_element()
}

/// The tab's panel in the options modal.
pub(crate) fn panel(
    shop: &str,
    object_id: &str,
    prefix_text: &SelectableText,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if with(|s| s.shop != shop || s.object_id != object_id) {
        opened(shop, object_id);
    }
    let game = record();
    let flag = |k: &str| game.get(k).and_then(Value::as_bool) == Some(true);
    let text = |k: &str| {
        game.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let has_custom_prefix = text("winePrefixPath").is_some();
    // the managed Epic prefix, else the game's prefix, else the default
    let compatibility = linux_compatibility(shop, object_id, &game);
    let prefix = compatibility
        .as_ref()
        .map(|c| c.wine_prefix_path.clone())
        .or_else(|| displayed_prefix(shop, object_id, &game))
        .unwrap_or_default();
    let placeholder = if shop == "epic" {
        t("game_details.epic_compatibility_automatic")
    } else {
        t("game_details.no_directory_selected")
    };
    let tools = tools();
    let has = |tool: fn(&Tools) -> bool| tools.as_ref().is_some_and(tool);
    let (gamemode, mangohud, winetricks) = (
        has(|t| t.gamemode),
        has(|t| t.mangohud),
        has(|t| t.winetricks),
    );
    // Auto first; nothing until the versions are read
    let proton: Vec<Proton> = tools
        .into_iter()
        .flat_map(|tools| {
            let auto = Proton {
                name: t("game_details.proton_version_auto"),
                path: String::new(),
                source: t("game_details.proton_source_umu_default"),
            };
            std::iter::once(auto).chain(tools.proton)
        })
        .collect();
    let global_gamemode = app::preference("autoRunGamemode");
    let global_mangohud = app::preference("autoRunMangohud");
    let global_proton_log = app::preference("protonLogEnabled");
    let tip = |available: bool, global: bool, unavailable: &str, globally: &str| {
        if !available {
            t(unavailable)
        } else if global {
            t(globally)
        } else {
            SharedString::default()
        }
    };
    let proton_path = text("protonPath").unwrap_or_default();
    let field_text = if prefix.is_empty() {
        (placeholder.into_any_element(), hex(0x757575))
    } else {
        prefix_text.set_text(&prefix, cx);
        (
            prefix_text
                .element("compat-prefix-path", Vec::new())
                .w_full()
                .whitespace_nowrap()
                .overflow_x_scroll()
                .into_any_element(),
            hex(0xdadbe1),
        )
    };
    let winetricks_button = button("compat-winetricks", ButtonTheme::Outline)
        .label(t("game_details.open_winetricks"))
        .disabled(!winetricks)
        .on_click({
            let prefix = prefix.clone();
            let managed_epic = is_managed_epic(shop, &game).then(|| object_id.to_string());
            move |_, _, cx| open_winetricks(prefix.clone(), managed_epic.clone(), cx)
        });
    div()
        .flex()
        .flex_col()
        .gap(px(20.))
        // the Wine prefix rows: gap 16px
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(header(
                    t("game_details.wine_prefix"),
                    Some(t("game_details.wine_prefix_description")),
                ))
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
                                .when(prefix.is_empty(), |d| d.text_ellipsis())
                                .text_size(px(theme::BUTTON_SIZE))
                                .text_color(field_text.1)
                                .child(field_text.0),
                        )
                        .child(
                            button("compat-prefix-select", ButtonTheme::Outline)
                                .glyph("file-directory", 16.)
                                .label(t("game_details.select_executable"))
                                .on_click({
                                    let prefix = prefix.clone();
                                    move |_, _, _| select_wine_prefix(prefix.clone())
                                }),
                        )
                        .when(has_custom_prefix, |d| {
                            d.child(
                                button("compat-prefix-clear", ButtonTheme::Outline)
                                    .label(t("game_details.clear"))
                                    .on_click(|_, _, cx| {
                                        // whether the game had a prefix
                                        let previous = record()
                                            .get("winePrefixPath")
                                            .and_then(Value::as_str)
                                            .filter(|p| !p.is_empty())
                                            .map(str::to_string);
                                        let had_prefix = previous.is_some();
                                        update(
                                            |g| {
                                                g.insert("winePrefixPath".into(), Value::Null);
                                            },
                                            cx,
                                        );
                                        if had_prefix {
                                            prefix_changed(previous, None);
                                        }
                                    }),
                            )
                        }),
                )
                .children(older_prefix(shop, object_id, &game).map(|repair| {
                    let object_id = object_id.to_string();
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(t("game_details.epic_prefix_found")),
                        )
                        .child(
                            button("compat-prefix-older", ButtonTheme::Outline)
                                .label(t("game_details.epic_prefix_use_older"))
                                .on_click(move |_, _, cx| {
                                    let id = object_id.clone();
                                    epic_prefix::ask(
                                        repair.clone(),
                                        move |repair, use_older, cx| {
                                            answer_older_prefix(&id, repair, use_older, cx)
                                        },
                                        cx,
                                    )
                                }),
                        )
                }))
                .child(div().flex().child(if winetricks {
                    winetricks_button.into_any_element()
                } else {
                    tooltip::attach(
                        div().id("compat-winetricks-tip").child(winetricks_button),
                        "compat-winetricks-tip",
                        t("game_details.winetricks_not_available_tooltip"),
                        Place::Top,
                    )
                    .into_any_element()
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(t("game_details.additional_options"), None))
                .child(tool_toggle(
                    "GameMode",
                    "https://github.com/FeralInteractive/gamemode",
                    flag("autoRunGamemode") || global_gamemode,
                    !gamemode || global_gamemode,
                    tip(
                        gamemode,
                        global_gamemode,
                        "game_details.gamemode_not_available_tooltip",
                        "game_details.gamemode_disabled_due_to_global_setting_tooltip",
                    ),
                    "autoRunGamemode",
                    |cx| toggle("autoRunGamemode", cx),
                ))
                .child(tool_toggle(
                    "MangoHud",
                    "https://github.com/flightlessmango/MangoHud",
                    flag("autoRunMangohud") || global_mangohud,
                    !mangohud || global_mangohud,
                    tip(
                        mangohud,
                        global_mangohud,
                        "game_details.mangohud_not_available_tooltip",
                        "game_details.mangohud_disabled_due_to_global_setting_tooltip",
                    ),
                    "autoRunMangohud",
                    |cx| toggle("autoRunMangohud", cx),
                ))
                .when(!is_managed_epic(shop, &game), |d| {
                    d.child(proton_log_toggle(
                        flag("protonLogEnabled") || global_proton_log,
                        global_proton_log,
                        tip(
                            true,
                            global_proton_log,
                            "",
                            "game_details.proton_logs_disabled_due_to_global_setting_tooltip",
                        ),
                        |cx| toggle("protonLogEnabled", cx),
                    ))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(
                    t("game_details.proton_version"),
                    Some(t("game_details.proton_version_description")),
                ))
                // .proton-path-picker: gap 4px
                .child(div().flex().flex_col().gap(px(4.)).children(
                    proton.iter().enumerate().map(|(i, option)| {
                        let path = option.path.clone();
                        // Auto's source: the Proton Epic runs with, else umu's default
                        let description = match compatibility.as_ref() {
                            Some(c) if option.path.is_empty() => c.proton_name.clone().into(),
                            _ => option.source.clone(),
                        };
                        radio_row(
                            i,
                            option.name.clone(),
                            description,
                            option.path == proton_path,
                            move |cx| select_proton(path.clone(), cx),
                        )
                    }),
                )),
        )
        .into_any_element()
}
