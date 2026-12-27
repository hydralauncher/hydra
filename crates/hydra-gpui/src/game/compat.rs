//! The game options' Compatibility tab on Linux: the game's Wine prefix,
//! Winetricks, GameMode / MangoHud and the Proton version. The settings are
//! stored on the game record, where launches read them.
//!
//! On macOS the tab is for Windows games: where the prefix is, the Direct3D
//! renderers, the most frames in a second, Retina, Steam, Wine's log and the
//! fixes known for the game.
//!
//! `HYDRA_DEV_SHOW_COMPATIBILITY=1` shows the Linux tab on other systems so
//! its layout can be checked.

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
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// A Proton choice: its name, folder ("" is Auto) and where it comes from.
/// On macOS a renderer choice: its name, preset and Direct3D versions.
#[derive(Clone)]
struct ProtonOption {
    name: SharedString,
    path: String,
    description: SharedString,
}

#[derive(Default)]
struct State {
    shop: String,
    object_id: String,
    generation: u64,
    /// GameMode / MangoHud / Winetricks on PATH.
    gamemode: bool,
    mangohud: bool,
    winetricks: bool,
    proton: Vec<ProtonOption>,
    /// On macOS: the presets, and whether each can limit the frame rate.
    limits: Vec<(String, bool)>,
    /// On macOS: the bytes of the game's shader caches.
    shader_cache: Option<u64>,
    /// A managed Epic install's compatibility: the answer and the scope it
    /// was asked for, and the scope being asked.
    linux: Option<(String, Option<GameCompatibility>)>,
    linux_pending: Option<String>,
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

/// The tab shows on Linux, and on macOS for a Windows game or one without an
/// executable yet.
pub fn available(executable: Option<&str>) -> bool {
    let windows_game = || {
        executable
            .filter(|path| !path.is_empty())
            .is_none_or(hydra_launch::is_windows_executable)
    };
    cfg!(target_os = "linux")
        || std::env::var_os("HYDRA_DEV_SHOW_COMPATIBILITY").is_some()
        || (is_mac() && windows_game())
}

/// The macOS settings, not the Linux ones.
pub(crate) fn is_mac() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("HYDRA_DEV_SHOW_COMPATIBILITY").is_none()
}

/// The log option's label and why it's off limits, for Proton or Wine.
pub(crate) fn log_label() -> SharedString {
    t(if is_mac() {
        "game_details.save_wine_logs"
    } else {
        "game_details.save_proton_logs"
    })
}

fn log_set_globally() -> &'static str {
    if is_mac() {
        "game_details.wine_logs_disabled_due_to_global_setting_tooltip"
    } else {
        "game_details.proton_logs_disabled_due_to_global_setting_tooltip"
    }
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

/// The tab opened on a game: whether GameMode, MangoHud and Winetricks are
/// installed, and the installed Proton versions, off the UI thread.
fn opened(shop: &str, object_id: &str) {
    let generation = with(|s| {
        s.shop = shop.to_string();
        s.object_id = object_id.to_string();
        s.generation += 1;
        s.proton.clear();
        s.limits.clear();
        s.shader_cache = None;
        s.linux = None;
        s.linux_pending = None;
        s.generation
    });
    if is_mac() {
        load_graphics(generation);
        shader_cache::load();
        return;
    }
    ui_thread::spawn(
        "compat-tools",
        || {
            // the same checks a launch makes
            let gamemode = hydra_launch::tools::gamemode_available();
            let mangohud = hydra_launch::tools::mangohud_available();
            let winetricks = hydra_launch::tools::winetricks_available();
            // the installed Proton versions, Flatpak tools included
            let versions = dirs::home_dir()
                .map(|home| hydra_launch::umu::installed_proton_versions(&home))
                .unwrap_or_default();
            (gamemode, mangohud, winetricks, versions)
        },
        move |(gamemode, mangohud, winetricks, versions), cx| {
            if with(|s| s.generation) != generation {
                return;
            }
            let mut options = vec![ProtonOption {
                name: t("game_details.proton_version_auto"),
                path: String::new(),
                description: t("game_details.proton_source_umu_default"),
            }];
            options.extend(versions.into_iter().map(|v| ProtonOption {
                description: if v.source == "compatibility_tools"
                    || v.path.to_string_lossy().contains("compatibilitytools.d")
                {
                    t("game_details.proton_source_compatibility_tools")
                } else {
                    t("game_details.proton_source_steam")
                },
                name: v.name.into(),
                path: v.path.to_string_lossy().into_owned(),
            }));
            with(|s| {
                s.gamemode = gamemode;
                s.mangohud = mangohud;
                s.winetricks = winetricks;
                s.proton = options;
            });
            cx.refresh_windows();
        },
    );
}

/// The renderer presets, off the UI thread.
fn load_graphics(generation: u64) {
    ui_thread::spawn(
        "compat-graphics",
        hydra_launch::graphics,
        move |presets, cx| {
            if with(|s| s.generation) != generation {
                return;
            }
            let limits = presets.iter().map(|p| (p.id.clone(), p.limits_frame_rate));
            with(|s| s.limits = limits.collect());
            // nothing to choose from without two of them
            if presets.len() > 1 {
                let mut options = vec![ProtonOption {
                    name: t("game_details.wine_graphics_automatic"),
                    path: String::new(),
                    description: presets[0].name.clone().into(),
                }];
                options.extend(presets.into_iter().map(|preset| ProtonOption {
                    name: preset.name.into(),
                    path: preset.id,
                    description: format!("Direct3D {}", preset.direct3d).into(),
                }));
                with(|s| s.proton = options);
            }
            cx.refresh_windows();
        },
    );
}

/// The default prefix folder: the `defaultWinePrefixPath` preference, else
/// `<userData>/wine-prefixes`.
fn default_prefix_root() -> Option<PathBuf> {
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

/// The prefix the tab shows: the game's prefix, else Hydra's default for it
/// (Epic picks its own automatically).
pub(crate) fn displayed_prefix(
    shop: &str,
    object_id: &str,
    game: &Map<String, Value>,
) -> Option<String> {
    let custom = game
        .get("winePrefixPath")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    custom.or_else(|| {
        (shop != "epic")
            .then(|| {
                default_prefix_root().map(|root| root.join(object_id).to_string_lossy().to_string())
            })
            .flatten()
    })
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

/// GameMode / MangoHud on PATH and the Proton options (title, folder ("" is
/// Auto), description) once [`bp_opened`]'s load has answered.
pub(crate) fn bp_tools() -> (bool, bool, Vec<(SharedString, String, SharedString)>) {
    with(|s| {
        let options = s
            .proton
            .iter()
            .map(|o| (o.name.clone(), o.path.clone(), o.description.clone()))
            .collect();
        (s.gamemode, s.mangohud, options)
    })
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

/// Sets the game's Proton folder, or its renderers on macOS ("" is Auto).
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
    if is_mac() {
        let choice = if path.is_empty() {
            Value::Null
        } else {
            json!(path)
        };
        update(
            |g| {
                g.insert(hydra_launch::GRAPHICS_FIELD.into(), choice);
            },
            cx,
        );
        return;
    }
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

/// The macOS choices of the most frames in a second, as (label, rate); no
/// rate is no limit. Empty when the game's renderers can't limit them.
pub(crate) fn frame_rates(game: &Map<String, Value>) -> Vec<(SharedString, Option<u32>)> {
    let chosen = game
        .get(hydra_launch::GRAPHICS_FIELD)
        .and_then(Value::as_str);
    if !with(|s| can_limit(&s.limits, chosen)) {
        return Vec::new();
    }
    let rates = hydra_launch::FRAME_RATES
        .into_iter()
        .map(|rate| (format!("{rate} FPS").into(), Some(rate)));
    std::iter::once((t("game_details.frame_rate_unlimited"), None))
        .chain(rates)
        .collect()
}

/// A preset that is gone falls back to the first one, as a launch does.
fn can_limit(presets: &[(String, bool)], chosen: Option<&str>) -> bool {
    presets
        .iter()
        .find(|(id, _)| Some(id.as_str()) == chosen)
        .or(presets.first())
        .is_some_and(|(_, limits)| *limits)
}

/// The game's own choice; one that isn't offered is no limit.
pub(crate) fn frame_rate(game: &Map<String, Value>) -> Option<u32> {
    game.get(hydra_launch::FRAME_RATE_FIELD)
        .and_then(Value::as_u64)
        .and_then(|rate| u32::try_from(rate).ok())
        .filter(|rate| hydra_launch::FRAME_RATES.contains(rate))
}

pub(crate) fn select_frame_rate(rate: Option<u32>, cx: &mut App) {
    update(
        |g| {
            g.insert(hydra_launch::FRAME_RATE_FIELD.into(), json!(rate));
        },
        cx,
    );
}

/// The game can be set to run with Steam: one from Steam's catalog, whose id
/// is the App ID, where Hydra's Wine can run the client.
pub(crate) fn offers_steam(shop: &str, game: &Map<String, Value>) -> bool {
    let of_steam = || {
        let executable = game.get("executablePath").and_then(Value::as_str);
        shop == "steam" || executable.is_some_and(hydra_launch::is_installed_by_steam)
    };
    is_mac() && crate::services::mac_steam::status().is_some() && of_steam()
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
            checkbox("compat-protonLogEnabled", checked, log_label(), disabled).on_click(
                move |_, _, cx| {
                    if !disabled {
                        on_toggle(cx);
                    }
                },
            ),
            "compat-protonLogEnabled",
            tip,
            Place::Top,
        ))
        .into_any_element()
}

/// A macOS option: a box whose tooltip tells what it does.
fn mac_toggle(key: &'static str, label: &str, description: &str, checked: bool) -> AnyElement {
    let id = SharedString::from(format!("compat-{key}"));
    div()
        .flex()
        .child(tooltip::attach(
            checkbox(id.clone(), checked, t(label), false)
                .on_click(move |_, _, cx| bp_set_flag(key, !checked, cx)),
            id,
            t(description),
            Place::Top,
        ))
        .into_any_element()
}

/// The fixes known for the game: what each changes and where it comes from,
/// with its author's reason as a tooltip. Tested ones are on by themselves.
fn fixes_section(game: &Map<String, Value>) -> Option<AnyElement> {
    let fixes = hydra_launch::fixes(game);
    if fixes.is_empty() {
        return None;
    }
    let rows = fixes.into_iter().map(|fix| {
        let id = SharedString::from(format!("compat-fix-{}", fix.id));
        let harmful = fix.state == hydra_launch::FixState::Harmful;
        let state = t(match fix.state {
            hydra_launch::FixState::Tested => "game_details.wine_fix_tested",
            hydra_launch::FixState::Untested => "game_details.wine_fix_untested",
            hydra_launch::FixState::Harmful => "game_details.wine_fix_harmful",
        });
        let label = format!("{} ({state})", fix.changes);
        let reason = if fix.reason.is_empty() {
            fix.source
        } else {
            format!("{} — {}", fix.reason, fix.source)
        };
        let (name, on) = (fix.id, fix.on);
        div().flex().child(tooltip::attach(
            checkbox(id.clone(), on, label, harmful).when(!harmful, |d| {
                d.on_click(move |_, _, cx| set_fix(&name, !on, cx))
            }),
            id,
            reason,
            Place::Top,
        ))
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(header(
                t("game_details.wine_fixes"),
                Some(t("game_details.wine_fixes_description")),
            ))
            .children(rows)
            .into_any_element(),
    )
}

#[cfg(target_os = "macos")]
mod shader_cache {
    use hydra_launch::mac_wine;

    use super::*;

    /// Looks up the size, off the UI thread.
    pub fn load() {
        let (generation, key) =
            with(|s| (s.generation, keys::game(&s.shop, &s.object_id).to_string()));
        ui_thread::spawn(
            "compat-shader-cache",
            move || mac_wine::shader_cache_size(&key),
            move |bytes, cx| {
                if with(|s| s.generation) == generation {
                    with(|s| s.shader_cache = Some(bytes));
                    cx.refresh_windows();
                }
            },
        );
    }

    fn delete() {
        let game = record();
        let key = with(|s| keys::game(&s.shop, &s.object_id).to_string());
        let object_id = with(|s| s.object_id.clone());
        let preferences = app::preferences();
        let prefix = hydra_launch::game_prefix(preferences.as_object(), Some(&game), &object_id);
        let Some(prefix) = prefix else { return };
        ui_thread::spawn(
            "compat-shader-cache-delete",
            move || mac_wine::delete_shader_cache(&key, &prefix),
            |result, cx| {
                if let Err(error) = result {
                    log::warn!("The shader cache can't be deleted: {error}");
                    toast::error(t("game_details.shader_cache_not_deleted"), cx);
                }
                load();
            },
        );
    }

    /// The size of the caches, and a button that deletes them. Nothing for a
    /// game without any.
    pub fn section() -> Option<AnyElement> {
        let bytes = with(|s| s.shader_cache).filter(|bytes| *bytes > 0)?;
        let size = crate::data::format_bytes(bytes as f64);
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().text_color(hex(theme::BODY)).child(size))
            .child(
                button("compat-shader-cache-delete", ButtonTheme::Outline)
                    .label(t("game_details.shader_cache_delete"))
                    .on_click(|_, _, _| delete()),
            );
        let description = Some(t("game_details.shader_cache_description"));
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(t("game_details.shader_cache"), description))
                .child(row)
                .into_any_element(),
        )
    }
}

#[cfg(not(target_os = "macos"))]
mod shader_cache {
    pub fn load() {}

    pub fn section() -> Option<gpui::AnyElement> {
        None
    }
}

fn set_fix(id: &str, on: bool, cx: &mut App) {
    update(
        |game| {
            let field = game
                .entry(hydra_launch::FIXES_FIELD)
                .or_insert_with(|| json!({}));
            if !field.is_object() {
                *field = json!({});
            }
            field[id] = json!(on);
        },
        cx,
    );
}

/// A Proton option: the circle (its dot growing in, 150ms), the label
/// underlined with 1px dots; the source shows as a tooltip. Without a
/// description there is neither.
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
                .children((!description.is_empty()).then(|| {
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
                    .inset_0()
                })),
            owner,
            description,
            Place::Top,
        ))
        .into_any_element()
}

/// The chosen Proton folder, or the renderers on macOS; "" is Auto, also for
/// renderers that aren't installed any more.
pub(crate) fn selected_option(game: &Map<String, Value>) -> String {
    let field = if is_mac() {
        hydra_launch::GRAPHICS_FIELD
    } else {
        "protonPath"
    };
    let chosen = game
        .get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or_default();
    if is_mac() && !with(|s| s.proton.iter().any(|o| o.path == chosen)) {
        return String::new();
    }
    chosen.to_string()
}

/// The title and description of the Proton version, or the graphics on
/// macOS.
pub(crate) fn options_header() -> (&'static str, &'static str) {
    if is_mac() {
        (
            "game_details.wine_graphics",
            "game_details.wine_graphics_description",
        )
    } else {
        (
            "game_details.proton_version",
            "game_details.proton_version_description",
        )
    }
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
    let (gamemode, mangohud, winetricks, proton) =
        with(|s| (s.gamemode, s.mangohud, s.winetricks, s.proton.clone()));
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
    let mac = is_mac();
    let proton_path = selected_option(&game);
    let rates = if mac { frame_rates(&game) } else { Vec::new() };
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
                        .child(if mac {
                            // Hydra only uses prefixes it made
                            button("compat-prefix-open", ButtonTheme::Outline)
                                .glyph("file-directory", 16.)
                                .label(t("game_details.open_folder"))
                                .disabled(!std::path::Path::new(&prefix).is_dir())
                                .on_click({
                                    let prefix = PathBuf::from(&prefix);
                                    move |_, _, _| crate::services::installer::open_path(&prefix)
                                })
                        } else {
                            button("compat-prefix-select", ButtonTheme::Outline)
                                .glyph("file-directory", 16.)
                                .label(t("game_details.select_executable"))
                                .on_click({
                                    let prefix = prefix.clone();
                                    move |_, _, _| select_wine_prefix(prefix.clone())
                                })
                        })
                        .when(has_custom_prefix && !mac, |d| {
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
                .when(!mac, |d| {
                    d.child(div().flex().child(if winetricks {
                        winetricks_button.into_any_element()
                    } else {
                        tooltip::attach(
                            div().id("compat-winetricks-tip").child(winetricks_button),
                            "compat-winetricks-tip",
                            t("game_details.winetricks_not_available_tooltip"),
                            Place::Top,
                        )
                        .into_any_element()
                    }))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(header(t("game_details.additional_options"), None))
                .when(!mac, |d| {
                    d.child(tool_toggle(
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
                })
                .when(mac, |d| {
                    d.child(mac_toggle(
                        hydra_launch::RETINA_FIELD,
                        "game_details.wine_retina",
                        "game_details.wine_retina_description",
                        flag(hydra_launch::RETINA_FIELD),
                    ))
                })
                .when(offers_steam(shop, &game), |d| {
                    d.child(mac_toggle(
                        hydra_launch::STEAM_FIELD,
                        "game_details.run_with_steam",
                        "game_details.run_with_steam_description",
                        hydra_launch::runs_with_steam(&game),
                    ))
                })
                .when(!is_managed_epic(shop, &game), |d| {
                    d.child(proton_log_toggle(
                        flag("protonLogEnabled") || global_proton_log,
                        global_proton_log,
                        tip(true, global_proton_log, "", log_set_globally()),
                        |cx| toggle("protonLogEnabled", cx),
                    ))
                }),
        )
        .children(mac.then(|| fixes_section(&game)).flatten())
        .when(!proton.is_empty() || !mac, |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(header(t(options_header().0), Some(t(options_header().1))))
                    // .proton-path-picker: gap 4px
                    .child(div().flex().flex_col().gap(px(4.)).children(
                        proton.iter().enumerate().map(|(i, option)| {
                            let path = option.path.clone();
                            // Auto's source: the Proton Epic runs with, else umu's default
                            let description = match compatibility.as_ref() {
                                Some(c) if option.path.is_empty() => c.proton_name.clone().into(),
                                _ => option.description.clone(),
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
        })
        .when(!rates.is_empty(), |d| {
            let chosen = frame_rate(&game);
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(header(
                        t("game_details.frame_rate"),
                        Some(t("game_details.frame_rate_description")),
                    ))
                    .child(div().flex().flex_col().gap(px(4.)).children(
                        rates.into_iter().enumerate().map(|(i, (label, rate))| {
                            radio_row(
                                // after the renderers' rows
                                proton.len() + i,
                                label,
                                SharedString::default(),
                                rate == chosen,
                                move |cx| select_frame_rate(rate, cx),
                            )
                        }),
                    )),
            )
        })
        .children(mac.then(shader_cache::section).flatten())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_limit_goes_by_the_chosen_renderers() {
        let presets = [("metal".to_string(), true), ("new".to_string(), false)];
        assert!(can_limit(&presets, None));
        assert!(!can_limit(&presets, Some("new")));
        assert!(can_limit(&presets, Some("gone")), "the first one is used");
        assert!(!can_limit(&[], None), "no Wine yet");
    }

    #[test]
    fn only_offered_frame_rates_count() {
        let of = |value: Value| {
            let game = json!({ hydra_launch::FRAME_RATE_FIELD: value });
            frame_rate(game.as_object().unwrap())
        };
        assert_eq!(of(json!(60)), Some(60));
        assert_eq!(of(json!(59)), None);
        assert_eq!(of(Value::Null), None);
    }
}
