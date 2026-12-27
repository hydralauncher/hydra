//! Playing a classics game: the launch (emulators, RetroArch, executables,
//! recompilations), its errors and the disc selection modal (pick the disc,
//! "don't ask again").

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MotionDurationExt, ParentElement, Render, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, Window, div, img, millis, prelude::*, px, svg,
};
use hydra_db::keys;
use hydra_emulators::discs::{self, DiscPatch};
use hydra_emulators::launch::{LaunchError, Launched};
use serde_json::{Map, Value};

use crate::app::{self, tr};
use crate::assets::icon;
use crate::components::checkbox::checkbox;
use crate::components::modal::{self, Confirm, ModalAnim, ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, ease, hex, white};
use crate::{nav, shell, ui_thread};

fn t(key: &str) -> SharedString {
    tr(&format!("game_details.{key}"))
}

fn game_record(object_id: &str) -> Option<Map<String, Value>> {
    match app::db().get_in::<Value>(keys::GAMES, &keys::game("launchbox", object_id)) {
        Some(Value::Object(game)) => Some(game),
        _ => None,
    }
}

fn str_of<'a>(game: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn discs_of(game: &Map<String, Value>) -> Vec<Map<String, Value>> {
    game.get("discs")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
        .unwrap_or_default()
}

/// Play on a classics game. On its own game page this asks for the disc
/// when it has to; elsewhere the game page opens first when a disc has to
/// be picked.
pub fn play(object_id: &str, cx: &mut App) {
    let Some(game) = game_record(object_id) else {
        return;
    };
    let discs = discs_of(&game);
    let selected = str_of(&game, "selectedDiscPath").map(str::to_string);
    let selected_is_null = game.get("selectedDiscPath").is_some_and(Value::is_null);
    let dont_ask = game.get("dontAskDiscSelection").and_then(Value::as_bool) == Some(true);
    let on_page =
        shell::current_game(cx).is_some_and(|(shop, id)| shop == "launchbox" && id == object_id);
    if !on_page {
        let needs_selection = discs.len() > 1 && !(dont_ask && selected.is_some());
        if needs_selection {
            let title = str_of(&game, "title").unwrap_or_default().to_string();
            shell::navigate(
                format!("/game/launchbox/{object_id}?title={}", nav::encode(&title)),
                cx,
            );
            open_disc_selection(object_id, cx);
            return;
        }
        launch(object_id, selected, false);
        return;
    }
    if discs.is_empty() || (discs.len() == 1 && !selected_is_null) {
        launch(object_id, None, false);
        return;
    }
    if dont_ask && let Some(selected) = selected {
        launch(object_id, Some(selected), false);
        return;
    }
    open_disc_selection(object_id, cx);
}

/// Where a launch came from, so its errors show in the right window: the
/// main window's toasts and navigation, or Big Picture's own notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Desktop,
    /// Big Picture's game page (its Play and disc selection)
    BigPictureGame,
    /// Big Picture's other launches (library, sidebar, home, downloads)
    BigPictureLibrary,
}

/// The launch on a worker, then the main window's answer to its errors.
pub fn launch(object_id: &str, disc: Option<String>, force: bool) {
    launch_from(Origin::Desktop, object_id, disc, force);
}

/// [`launch`] from `origin`: a Big Picture launch shows Big Picture's
/// notices instead of the main window's toasts and navigation.
pub fn launch_from(origin: Origin, object_id: &str, disc: Option<String>, force: bool) {
    let (db, api) = (app::db(), app::api());
    let object_id = object_id.to_string();
    ui_thread::spawn(
        "classics-launch",
        {
            let object_id = object_id.clone();
            let disc = disc.clone();
            move || {
                let result = hydra_emulators::launch::open_classics_game(
                    &db,
                    Some(&api),
                    &object_id,
                    disc.as_deref(),
                    force,
                );
                match result {
                    Ok(Launched::Recompilation { slug }) => {
                        crate::pages::recompilation::launch_disc(db, api, &object_id, &slug)
                    }
                    other => other,
                }
            }
        },
        move |result, cx| {
            match &result {
                // held by the cloud save gate
                Ok(Launched::CloudSaveBlocked { .. }) => {}
                Ok(Launched::Executable(
                    hydra_launch::Launch::ExecutableNotFound | hydra_launch::Launch::Unsupported(_),
                ))
                | Err(_) => {
                    super::games::track_launch(hydra_analytics::Shop::Launchbox, false);
                }
                Ok(_) => super::games::track_launch(hydra_analytics::Shop::Launchbox, true),
            }
            match result {
                // the missing executable notice goes to every app window
                Ok(Launched::Executable(hydra_launch::Launch::ExecutableNotFound)) => {
                    toast::error_with(
                        t("executable_not_found_title"),
                        t("executable_not_found_description"),
                        toast::DEFAULT_MS,
                        cx,
                    );
                    crate::big_picture::executable_not_found(cx);
                }
                Ok(Launched::Executable(hydra_launch::Launch::Unsupported(reason))) => {
                    super::games::show_unsupported(reason, cx);
                }
                // the cloud save gate: the game page (Big Picture's while it is
                // open)
                Ok(Launched::CloudSaveBlocked { param }) => {
                    let title = game_record(&object_id)
                        .and_then(|g| g.get("title").and_then(Value::as_str).map(str::to_string))
                        .unwrap_or_else(|| object_id.clone());
                    let path = format!(
                        "/game/launchbox/{object_id}?title={}&{param}",
                        crate::nav::encode(&title)
                    );
                    if !crate::big_picture::navigate(&path, cx) {
                        shell::navigate(path, cx);
                    }
                }
                Ok(_) => {
                    super::games::refresh_running();
                    // Big Picture's library refreshes
                    if origin != Origin::Desktop {
                        crate::big_picture::library_changed(cx);
                    }
                }
                Err(error) => match origin {
                    Origin::Desktop => handle_error(&object_id, disc, error, cx),
                    Origin::BigPictureGame => crate::big_picture::classics_launch::game_page_error(
                        &object_id, disc, error, cx,
                    ),
                    Origin::BigPictureLibrary => {
                        crate::big_picture::classics_launch::library_error(&error, cx)
                    }
                },
            }
        },
    );
}

/// The main window's answer to a failed launch: a toast, the settings or
/// recompilation page, or a modal.
fn handle_error(object_id: &str, disc: Option<String>, error: LaunchError, cx: &mut App) {
    log::error!(
        "Failed to launch classics game {object_id}: {}",
        error.code()
    );
    let emulation_path = |system: Option<&str>| match system {
        Some(system) => format!("/settings?tab=emulation&system={system}&section=emulator"),
        None => "/settings?tab=emulation".to_string(),
    };
    match &error {
        LaunchError::EmulatorNotConfigured { system } => {
            toast::error(t("emulator_not_configured_toast"), cx);
            shell::navigate(emulation_path(Some(system)), cx);
        }
        LaunchError::BiosNotConfigured { system } => {
            toast::error(t("bios_not_configured_toast"), cx);
            shell::navigate(emulation_path(Some(system)), cx);
        }
        LaunchError::RetroArchNotConfigured | LaunchError::CoreNotInstalled => {
            toast::error(
                t(if error == LaunchError::CoreNotInstalled {
                    "core_not_installed_toast"
                } else {
                    "retroarch_not_configured_toast"
                }),
                cx,
            );
            shell::navigate(
                "/settings?tab=emulation&system=retroarch&section=emulator",
                cx,
            );
        }
        LaunchError::PlatformUnknown => toast::error(t("platform_unknown_toast"), cx),
        LaunchError::NoDisc => toast::error(t("no_disc_toast"), cx),
        LaunchError::DiscMissing => toast::error(t("disc_missing_toast"), cx),
        LaunchError::PkgInstalling => toast::success(t("pkg_installing_toast"), cx),
        LaunchError::PkgUnreadable => toast::error(t("pkg_unreadable_toast"), cx),
        LaunchError::EmulatorAlreadyRunning => {
            let object_id = object_id.to_string();
            modal::confirm(
                Confirm::new(
                    t("rpcs3_already_running_title"),
                    t("rpcs3_already_running_description"),
                    t("rpcs3_already_running_confirm"),
                    t("cancel"),
                    false,
                    move |_, _| launch(&object_id, disc.clone(), true),
                ),
                cx,
            );
        }
        LaunchError::RecompilationNeedsSetup { object_id, slug } => {
            shell::navigate(format!("/recompilation/{object_id}/{slug}?rom=1"), cx);
        }
        // the port's game needs an update: its install modal's update step
        LaunchError::RecompilationNeedsUpdate { object_id, slug } => {
            shell::navigate(format!("/recompilation/{object_id}/{slug}?rom=update"), cx);
        }
        LaunchError::RecompilationNeedsPortUpdate { object_id, slug } => {
            shell::navigate(format!("/recompilation/{object_id}/{slug}"), cx);
        }
        LaunchError::RecompilationAlreadyRunning => {
            toast::error(t("recompilation_already_running_toast"), cx)
        }
        LaunchError::RecompilationFolderMissing { .. } => {
            toast::error(t("recompilation_folder_missing_toast"), cx)
        }
        LaunchError::RecompilationProgramMissing { .. } => {
            toast::error(t("recompilation_program_missing_toast"), cx)
        }
        LaunchError::Ps4PkgJobRunning => toast::error(t("ps4_pkg_busy"), cx),
        // the job host asks, then extracts (Big Picture's launches have
        // their own notices: classics_launch.rs)
        LaunchError::Ps4PkgNeedsExtraction(object_id) => {
            super::ps4_pkg::request_extraction("launchbox", object_id, cx);
        }
        LaunchError::Failed(message) => {
            log::error!("Failed to start classics game: {message}");
            toast::error(t("launch_failed_toast"), cx);
        }
    }
}

// ---- disc selection modal --------------------------------------------------

struct Disc {
    path: String,
    label: SharedString,
    detail: SharedString,
    /// "recompilation" | "executable" | "disc"
    kind: &'static str,
    icon: Option<Arc<RenderImage>>,
    icon_url: Option<String>,
    region: Option<&'static str>,
}

struct Open {
    object_id: String,
    title: SharedString,
    subtitle: SharedString,
    discs: Vec<Disc>,
    selected: String,
    dont_ask: bool,
    anim: ModalAnim,
}

pub struct DiscPicker {
    current: Option<Open>,
    focus: FocusHandle,
}

struct PickerGlobal(Entity<DiscPicker>);

impl Global for PickerGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| DiscPicker {
        current: None,
        focus: cx.focus_handle(),
    });
    cx.set_global(PickerGlobal(entity));
    // HYDRA_DEV_CLASSICS_LAUNCH=<objectId>[|<disc>]: that game's launch a
    // few seconds after startup (a launch through a stand-in emulator)
    if let Ok(spec) = std::env::var("HYDRA_DEV_CLASSICS_LAUNCH") {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(5))
                .await;
            let (object_id, disc) = match spec.split_once('|') {
                Some((id, disc)) => (id.to_string(), Some(disc.to_string())),
                None => (spec.clone(), None),
            };
            let _ = cx.update(|_| launch(&object_id, disc, false));
        })
        .detach();
    }
    // HYDRA_DEV_DISC_SELECTION=<objectId>: that classics game's disc
    // selection modal a moment after startup (screenshots)
    if let Ok(object_id) = std::env::var("HYDRA_DEV_DISC_SELECTION") {
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(3))
                .await;
            let _ = cx.update(|cx| open_disc_selection(&object_id, cx));
        })
        .detach();
    }
    // the game screenshots for the emulator souvenir watcher
    hydra_emulators::souvenir_watcher::set_capturer(Box::new(|request| {
        crate::screenshots::capture_game_screenshot(
            &request.game_title,
            &request.achievement_title,
            &request.remote_game_id,
            &request.client_id,
            &crate::screenshots::CaptureTarget {
                process_id: Some(request.process_id),
                game_key: Some(request.game_key.clone()),
                crop_to_client_area: request.crop_to_client_area,
                ..Default::default()
            },
        )
    }));
    // the import's first achievement sync with the server, one game at a
    // time on its own thread (the import doesn't wait for it)
    hydra_emulators::import::set_on_game_persisted(Box::new(|shop, object_id| {
        static QUEUE: std::sync::OnceLock<std::sync::mpsc::Sender<(String, String)>> =
            std::sync::OnceLock::new();
        let queue = QUEUE.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<(String, String)>();
            std::thread::Builder::new()
                .name("classics-first-sync".into())
                .spawn(move || {
                    for (shop, object_id) in rx {
                        crate::services::achievements::first_sync(&shop, &object_id);
                    }
                })
                .ok();
            tx
        });
        let _ = queue.send((shop.to_string(), object_id.to_string()));
    }));
    // the achievement merge for the emulator trophy watchers (shadPS4)
    hydra_emulators::trophy_merge::set_merger(Box::new(
        |shop, object_id, unlocks, publish, options| {
            crate::services::achievements::merge_unlocks(shop, object_id, unlocks, publish, options)
        },
    ));
    // the helper windows, held before shadPS4 starts
    hydra_emulators::launch::set_game_helpers(hydra_emulators::launch::GameHelpers {
        hold: Box::new(crate::screenshots::hold_game_helpers_before_launch),
        release_if_idle: Box::new(crate::screenshots::release_game_helpers_if_idle),
    });
    // the achievement lists' refresh after an emulator session's
    // RetroAchievements sync, and the realtime unlocks' notifications
    hydra_emulators::session::set_listener(Box::new(|event| {
        if let hydra_emulators::session::Event::AchievementsUnlocked(notice) = event {
            crate::services::achievements::publish_unlock_notice(notice.clone());
        }
        if let hydra_emulators::session::Event::AchievementsUpdated {
            shop,
            object_id,
            achievements,
        } = event
        {
            let (shop, object_id, list) = (shop.clone(), object_id.clone(), achievements.clone());
            ui_thread::invoke(move |cx| {
                if let Some(updates) = crate::services::achievements::updates(cx) {
                    updates.update(cx, |u, cx| {
                        u.revision += 1;
                        u.last = Some((shop, object_id, list));
                        cx.notify();
                    });
                }
            });
        }
    }));
}

/// The layer the shell draws at window level.
pub fn entity(cx: &App) -> Option<Entity<DiscPicker>> {
    cx.try_global::<PickerGlobal>().map(|g| g.0.clone())
}

/// A disc region's name.
fn region_name(region: &str) -> SharedString {
    t(match region {
        "US" => "region_us",
        "EU" => "region_eu",
        "JP" => "region_jp",
        "KR" => "region_kr",
        _ => "region_asia",
    })
}

/// The disc selection modal for the game's discs.
pub fn open_disc_selection(object_id: &str, cx: &mut App) {
    let Some(game) = game_record(object_id) else {
        return;
    };
    let all = discs_of(&game);
    if all.len() <= 1 {
        return;
    }
    let sorted = discs::sort_discs(&all);
    let has_recompilation = all.iter().any(|d| str_of(d, "recompilationSlug").is_some());
    let rows: Vec<Disc> = sorted
        .iter()
        .map(|disc| {
            let recompilation = str_of(disc, "recompilationSlug").is_some();
            let executable = disc.get("isExecutable").and_then(Value::as_bool) == Some(true);
            Disc {
                path: str_of(disc, "path").unwrap_or_default().to_string(),
                label: discs::disc_label(disc).into(),
                detail: if recompilation {
                    t("pc_version")
                } else {
                    str_of(disc, "fileName")
                        .unwrap_or_default()
                        .to_string()
                        .into()
                },
                // the executables' icons are filled in below
                kind: if recompilation {
                    "recompilation"
                } else if executable {
                    "executable"
                } else {
                    "disc"
                },
                icon: None,
                icon_url: str_of(disc, "iconUrl")
                    .filter(|_| recompilation)
                    .map(str::to_string),
                region: discs::disc_region(disc),
            }
        })
        .collect();
    let selected = str_of(&game, "selectedDiscPath")
        .map(str::to_string)
        .or_else(|| {
            sorted
                .first()
                .and_then(|d| str_of(d, "path"))
                .map(str::to_string)
        })
        .unwrap_or_default();
    let Some(entity) = entity(cx) else { return };
    let urls: Vec<(usize, String)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.icon_url.clone().map(|u| (i, u)))
        .collect();
    // the executables' own icons
    let executables: Vec<(usize, String)> = rows
        .iter()
        .enumerate()
        .filter(|(_, d)| d.kind == "executable")
        .map(|(i, d)| (i, d.path.clone()))
        .collect();
    entity.update(cx, |p, cx| {
        p.current = Some(Open {
            object_id: object_id.to_string(),
            title: t(if has_recompilation {
                "select_play_title"
            } else {
                "select_disc_title"
            }),
            subtitle: t(if has_recompilation {
                "select_play_subtitle"
            } else {
                "select_disc_subtitle"
            }),
            discs: rows,
            selected,
            dont_ask: game.get("dontAskDiscSelection").and_then(Value::as_bool) == Some(true),
            anim: ModalAnim::opening(),
        });
        cx.notify();
    });
    for (index, path) in executables {
        let weak = entity.downgrade();
        let wanted = path.clone();
        crate::ui_thread::spawn(
            "disc-file-icon",
            move || super::file_icon::file_icon(std::path::Path::new(&path)),
            move |icon, cx| {
                let Some(icon) = icon else { return };
                let image = crate::images::render_image(icon);
                let _ = weak.update(cx, |p, cx| {
                    if let Some(d) = p
                        .current
                        .as_mut()
                        .and_then(|o| o.discs.get_mut(index))
                        .filter(|d| d.path == wanted)
                    {
                        d.icon = Some(image);
                        cx.notify();
                    }
                });
            },
        );
    }
    // recompilation icons (20px, cover)
    for (index, url) in urls {
        let weak = entity.downgrade();
        let path = url.clone();
        crate::images::load_square(url, 20, cx, move |image, cx| {
            let _ = weak.update(cx, |p, cx| {
                if let Some(d) = p
                    .current
                    .as_mut()
                    .and_then(|o| o.discs.get_mut(index))
                    .filter(|d| d.icon_url.as_deref() == Some(path.as_str()))
                {
                    d.icon = Some(image);
                    cx.notify();
                }
            });
        });
    }
}

impl DiscPicker {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self.current.as_mut() {
            o.anim.close();
        }
        cx.notify();
    }

    /// Remember the disc, then launch it.
    fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(o) = self.current.as_ref().filter(|o| !o.anim.closing) else {
            return;
        };
        let (object_id, path, dont_ask) = (o.object_id.clone(), o.selected.clone(), o.dont_ask);
        self.close(cx);
        let db = app::db();
        ui_thread::spawn(
            "classics-disc",
            {
                let (object_id, path) = (object_id.clone(), path.clone());
                move || {
                    // non-fatal; still try to launch
                    let _ = discs::update_classics_disc(
                        &db,
                        "launchbox",
                        &object_id,
                        DiscPatch {
                            selected_disc_path: Some(Some(path)),
                            dont_ask_disc_selection: Some(dont_ask),
                            ..Default::default()
                        },
                    );
                }
            },
            move |_, cx| {
                shell::reload_library(cx);
                launch(&object_id, Some(path), false);
            },
        );
    }
}

impl Render for DiscPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.current.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.current = None;
        }
        let Some(o) = self.current.as_ref() else {
            return div().into_any_element();
        };
        if o.anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.is_focused(window) && !o.anim.closing {
            window.focus(&self.focus, cx);
        }
        let rows = o.discs.iter().enumerate().map(|(i, d)| {
            let active = o.selected == d.path;
            let path = d.path.clone();
            let glyph = match d.kind {
                "recompilation" => "device-desktop-20",
                "executable" => "file-20",
                _ => "disc-3-20",
            };
            let picture = match &d.icon {
                // the corners on the image (a div's clip stays square)
                Some(image) => img(image.clone())
                    .size(px(20.))
                    .flex_none()
                    .rounded(px(4.))
                    .into_any_element(),
                None => svg()
                    .path(icon(glyph))
                    .size(px(20.))
                    .text_color(hex(theme::SUBTLE))
                    .into_any_element(),
            };
            // a 13px inset: the 1px border, then 12px of padding
            div()
                .id(("disc", i))
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(8.))
                .border_1()
                .border_color(if active { white(0.16) } else { theme::border() })
                .bg(if active {
                    white(0.04)
                } else {
                    hex(theme::DARK_BACKGROUND)
                })
                .transitions(|t| {
                    t.bg(millis(150).with_easing(ease))
                        .border_color(millis(150).with_easing(ease))
                })
                .when(!active, |d| {
                    d.hover(|s| s.bg(white(0.02)).border_color(white(0.12)))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |p: &mut DiscPicker, _, _, cx| {
                    if let Some(o) = p.current.as_mut() {
                        o.selected = path.clone();
                    }
                    cx.notify();
                }))
                .child(picture)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::BODY))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(d.label.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::SUBTLE))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(d.detail.clone()),
                        ),
                )
                .children(d.region.map(|region| {
                    crate::components::tooltip::attach(
                        div()
                            .id(SharedString::from(format!("disc-region-{i}")))
                            .child(
                                img(SharedString::from(format!(
                                    "images/flags/{}.png",
                                    region.to_lowercase()
                                )))
                                .w(px(24.))
                                .h(px(13.5))
                                .rounded(px(4.)),
                            ),
                        format!("disc-region-{i}"),
                        region_name(region),
                        crate::components::tooltip::Place::Top,
                    )
                }))
        });
        let dont_ask = o.dont_ask;
        let can_launch = !o.selected.is_empty();
        let body = div()
            .min_w(px(432.))
            .flex()
            .flex_col()
            .child(div().flex().flex_col().gap(px(12.)).children(rows))
            .child(div().mt(px(16.)).h(px(1.)).bg(white(0.06)))
            .child(
                div()
                    .pt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div().flex_1().child(
                            checkbox(
                                "disc-dont-ask",
                                dont_ask,
                                tr("game_details.dont_ask_disc_again"),
                                false,
                            )
                            .on_click(cx.listener(
                                |p: &mut DiscPicker, _, _, cx| {
                                    if let Some(o) = p.current.as_mut() {
                                        o.dont_ask = !o.dont_ask;
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    )
                    .child(
                        button("disc-launch", ButtonTheme::Primary)
                            .disabled(!can_launch)
                            .label(tr("game_details.launch_game"))
                            .on_click(cx.listener(|p: &mut DiscPicker, _, _, cx| p.confirm(cx))),
                    ),
            )
            .into_any_element();
        let weak = cx.entity().downgrade();
        let frame = modal_frame(
            "disc-selection",
            ModalSpec {
                title: o.title.clone(),
                description: Some(o.subtitle.clone()),
                large: false,
                no_padding: false,
                count: None,
            },
            &o.anim,
            now,
            body,
            move |_, cx| {
                let _ = weak.update(cx, |p, cx| p.close(cx));
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|p: &mut DiscPicker, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    p.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(frame)
            .into_any_element()
    }
}
