//! The Emulation settings tab: the Console Cores grid, one card per system
//! plus RetroArch, over the saved emulator configs (read, then a detection
//! of every emulator when nothing was ever detected, then one for a
//! configured system without a version; RetroArch's config, then its
//! detection).
//!
//! Motion: a card's border color, box shadow and 1px lift ease over 150ms
//! (`ease`), between the rest, hover (mouse) and focus-visible looks.

mod cloud_modals;
mod cloud_saves;
mod detail;
mod memory_cards;

use std::collections::{BTreeMap, HashMap};

use gpui::{
    AnyElement, App, ElementTransform, FontWeight, ImageSource, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, Rgba, SharedString, Styled, StyledImage, Window, div, img,
    prelude::*, px, svg,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::config::{self, EmulatorConfig, RetroArchConfig};
use hydra_emulators::{detect, known};

use super::section::{header_return, settings_section, text};
use crate::app::{tr, tr_with};
use crate::big_picture::components::{css_shadow, fx};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::pages::library::art;
use crate::big_picture::theme;

/// The grid's focus region.
const REGION_ID: &str = "emulation-overview-region";

/// The systems, then RetroArch: the cards in order.
const SYSTEMS: [&str; 6] = hydra_emulators::known::SYSTEMS;

/// A system card's focus id.
pub fn card_focus_id(system: &str) -> String {
    format!("emulation-overview-{system}-card")
}

/// A system's label (RetroArch's too).
pub fn system_label(system: &str) -> &'static str {
    match system {
        "ps1" => "PlayStation 1",
        "ps2" => "PlayStation 2",
        "ps3" => "PlayStation 3",
        "ps4" => "PlayStation 4",
        "psp" => "PlayStation Portable",
        "dolphin" => "GameCube & Wii",
        _ => "RetroArch",
    }
}

/// A known emulator binary's label.
pub fn binary_label(binary: &str) -> &'static str {
    match binary {
        "duckstation" => "DuckStation",
        "pcsx2" => "PCSX2",
        "rpcs3" => "RPCS3",
        "shadps4" => "shadPS4",
        "ppsspp" => "PPSSPP",
        "dolphin" => "Dolphin",
        // RetroArch's detail
        "retroarch" => "RetroArch",
        _ => "",
    }
}

/// The narrowest a card gets, also with the larger text of a TV.
const CARD_MIN_WIDTH: f32 = 260.;
const CARD_MIN_WIDTH_LARGE: f32 = 330.;
/// Notes above this size count as larger text.
const LARGE_NOTE: f32 = 16.;
const CARD_GAP: f32 = 16.;

/// RetroArch's tagline: its first two cores and how many more.
const RETROARCH_CORES_TAGLINE: &str = "FCEUmm \u{b7} Snes9x +3";

/// A system's card art: the bundled file and its natural size (the
/// full-size files in `assets/emulation`; the main window's copies of
/// ps1-3 are downscaled).
fn system_art(system: &str) -> (&'static [u8], f32, f32) {
    const PS1: &[u8] = include_bytes!("../../../../../../../assets/emulation/ps1.png");
    const PS2: &[u8] = include_bytes!("../../../../../../../assets/emulation/ps2.png");
    const PS3: &[u8] = include_bytes!("../../../../../../../assets/emulation/ps3.png");
    const PS4: &[u8] = include_bytes!("../../../../../../../assets/emulation/ps4.png");
    let icon = |name: &str| crate::assets::bytes(&format!("images/emulators/{name}.png"));
    match system {
        "ps1" => (PS1, 834., 545.),
        "ps2" => (PS2, 953., 626.),
        "ps3" => (PS3, 932., 613.),
        "ps4" => (PS4, 1006., 548.),
        "psp" => (icon("ppsspp").unwrap_or_default(), 1280., 1280.),
        "dolphin" => (icon("dolphin").unwrap_or_default(), 256., 256.),
        _ => (icon("retroarch").unwrap_or_default(), 512., 512.),
    }
}

/// The save location effect's dependencies: the system (its location),
/// the executable path and the selected folder.
pub type SaveLocationKey = (String, Option<String>, Option<String>);

/// The emulation view: the grid, a system's detail, RetroArch's detail.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    Grid,
    Detail(String),
}

/// What the section holds while it is mounted; reset when the tab
/// unmounts.
#[derive(Default)]
pub struct EmulationState {
    /// The first load was started.
    pub requested: bool,
    pub configs: Option<BTreeMap<String, EmulatorConfig>>,
    pub retroarch: Option<RetroArchConfig>,
    /// Each card's executable check (true until answered).
    pub executables: HashMap<String, bool>,
    /// The card to focus once the grid shows.
    pub return_system: Option<String>,
    /// The view's focus effect is due.
    pub focus_due: bool,
    pub view: View,
    /// The detail view is busy.
    pub busy: bool,
    /// The detail's folder to remove and its confirmation's motion.
    pub folder_to_remove: Option<hydra_emulators::config::RomFolder>,
    pub remove_folder_motion: crate::big_picture::components::modal::ModalMotion,
    /// The Remove emulator confirmation.
    pub remove_emulator_motion: crate::big_picture::components::modal::ModalMotion,
    /// The save location section's status: `None` while checking,
    /// `Some(None)` after a failed read.
    pub save_location_status: Option<Option<hydra_emulators::save_location::SaveLocationStatus>>,
    /// The effect's dependencies the status was read for.
    pub save_location_key: Option<SaveLocationKey>,
    /// The save location section is busy (a selection being saved).
    pub save_location_busy: bool,
    /// The memory cards section's state (PS1 / PS2 details).
    pub memcards: memory_cards::State,
    /// The cloud saves section's state (PS1 / PS2 / PSP / Dolphin details).
    pub cloud: cloud_saves::State,
    /// The location's deep link system (a disc system, or "retroarch"): a
    /// detail view then focuses its executable button.
    pub deep_link: Option<String>,
}

/// The emulation deep link's system: `?tab=emulation` with a disc cloud
/// save system ("ps3", "ps4"), or "retroarch".
pub fn deep_link_system(search: &str) -> Option<String> {
    use crate::big_picture::router::search_param;
    if search_param(search, "tab").as_deref() != Some("emulation") {
        return None;
    }
    let system = search_param(search, "system")?;
    (system == "retroarch" || hydra_cloud_save::eligibility::disc_systems().any(|s| s == system))
        .then_some(system)
}

/// The section's effect on the deep link: the linked detail view (its
/// focus follows).
pub fn apply_deep_link(state: &mut EmulationState, link: Option<String>) {
    if let Some(system) = &link {
        state.view = View::Detail(system.clone());
        state.focus_due = true;
    }
    state.deep_link = link;
}

pub(super) fn with_state(cx: &mut App, f: impl FnOnce(&mut EmulationState)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.emulation);
            cx.notify();
        });
    }
}

/// Detects one emulator with its version (the emulator is run with its
/// version flag), keeping a still-valid path when nothing is found.
fn detect_one(
    db: &hydra_db::Db,
    system: &str,
    downloads: std::path::PathBuf,
    include_drive_roots: bool,
) -> EmulatorConfig {
    let Some(binary) = known::known_binary(system) else {
        return config::get_emulator_config(db, system);
    };
    let found = detect::detect(
        binary,
        &detect::DetectOptions {
            resolve_version: true,
            include_drive_roots,
            download_directories: detect::download_directories(Some(downloads)),
        },
    );
    config::update_emulator_config(db, system, |current| match &found {
        Some(found) => EmulatorConfig {
            executable_path: Some(found.executable_path.clone()),
            detected_version: found
                .detected_version
                .clone()
                .or(current.detected_version.clone()),
            detected_at: Some(config::now_ms()),
            ..current
        },
        None => {
            let valid = current
                .executable()
                .is_some_and(|p| detect::is_valid_for_binary(p, binary.binary));
            EmulatorConfig {
                executable_path: current.executable_path.clone().filter(|_| valid),
                detected_version: current.detected_version.clone().filter(|_| valid),
                detected_at: current.detected_at.filter(|_| valid),
                ..current
            }
        }
    })
}

/// Whether a configured executable is still on disk.
fn exists(path: Option<&str>) -> bool {
    path.is_some_and(|p| std::path::Path::new(p).exists())
}

/// The section mounted: the two loading effects, then the stale-version
/// refresh, then the cards' executable checks.
pub fn load(_cx: &mut App) {
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    crate::ui_thread::spawn(
        "bp-settings-emulation",
        move || {
            let initial = config::get_all_emulator_configs(&db);
            let detected = initial.values().any(|c| c.detected_at.is_some());
            let configs = if detected {
                initial
            } else {
                crate::pages::settings::emulation::detect_all(&db, downloads.clone());
                config::get_all_emulator_configs(&db)
            };
            let retroarch = hydra_emulators::retroarch::get_config(&db);
            (configs, retroarch, detected, downloads)
        },
        |(configs, retroarch, detected, downloads), cx| {
            // stale systems: configured without a version (only after a load
            // that found something detected)
            let stale: Vec<String> = if detected {
                SYSTEMS
                    .iter()
                    .filter(|s| {
                        configs.get(**s).is_some_and(|c| {
                            c.executable_path.is_some() && c.detected_version.is_none()
                        })
                    })
                    .map(|s| s.to_string())
                    .collect()
            } else {
                Vec::new()
            };
            with_state(cx, |state| {
                state.configs = Some(configs);
                state.retroarch = Some(retroarch);
                state.focus_due = true;
            });
            check_executables(cx);
            if !stale.is_empty() {
                let db = crate::app::db();
                crate::ui_thread::spawn(
                    "bp-settings-emulation-stale",
                    move || {
                        stale
                            .iter()
                            .map(|s| (s.clone(), detect_one(&db, s, downloads.clone(), false)))
                            .collect::<Vec<_>>()
                    },
                    |refreshed, cx| {
                        with_state(cx, |state| {
                            if let Some(configs) = state.configs.as_mut() {
                                configs.extend(refreshed);
                            }
                        });
                        check_executables(cx);
                    },
                );
            }
        },
    );
}

/// Each card's executable check (the saved path exists).
pub(super) fn check_executables(cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let state = &root.read(cx).pages.settings.emulation;
    let mut paths: Vec<(String, Option<String>)> = state
        .configs
        .iter()
        .flatten()
        .map(|(system, c)| (system.clone(), c.executable_path.clone()))
        .collect();
    if let Some(retroarch) = &state.retroarch {
        paths.push(("retroarch".into(), retroarch.executable_path.clone()));
    }
    crate::ui_thread::spawn(
        "bp-settings-emulation-exec",
        move || {
            paths
                .into_iter()
                .map(|(system, path)| (system, exists(path.as_deref())))
                .collect::<HashMap<_, _>>()
        },
        |found, cx| with_state(cx, |state| state.executables = found),
    );
}

/// What a card shows.
struct CardData {
    system: &'static str,
    title: &'static str,
    emulator: SharedString,
    version: Option<String>,
    executable: Option<String>,
    rom_folders: usize,
    total_files: f64,
    last_scan_at: Option<f64>,
}

/// A relative time, in English (not the locale's).
pub(super) fn format_relative(ts: Option<f64>) -> String {
    let Some(ts) = ts else {
        return "Never".into();
    };
    let minutes = ((config::now_ms() - ts) / 60_000.).floor() as i64;
    if minutes < 1 {
        return "Just now".into();
    }
    if minutes < 60 {
        return format!("{minutes}m ago");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h ago");
    }
    format!("{}d ago", hours / 24)
}

/// An octicon at `size` (its exported file), drawn pixel exact.
pub(super) fn octicon(name: &str, size: f32, color: Rgba) -> gpui::Svg {
    svg()
        .path(crate::assets::icon(name))
        .pixel_exact()
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// The card art: 140x94, contained at the bottom left, 40px above the
/// card and 12px in. Only the picture's own rectangle is drawn (downscaled
/// on the CPU).
fn render_art(system: &str, window: &Window) -> AnyElement {
    let (bytes, iw, ih) = system_art(system);
    let scale = window.scale_factor();
    let fit = (140. / iw).min(94. / ih);
    let (pw, ph) = (iw * fit, ih * fit);
    let ((w, h), snap) = art::Snap::of(0., 94. - ph, pw, ph, scale);
    let top = ((94. - ph) * scale + 0.5).floor() / scale;
    let key = format!("bp-emulation-art:{system}:{w}x{h}:{}", snap.key());
    let picture = art::art(&key, move |_| {
        let image = image::load_from_memory(bytes).ok()?;
        Some(art::cover_fill_box(&image, w, h, snap).into())
    });
    div()
        .absolute()
        .top(px(-40. + top))
        .left(px(12.))
        .w(px(w as f32 / scale))
        .h(px(h as f32 / scale))
        .children(picture.image().map(|image| {
            img(ImageSource::Render(image))
                .size_full()
                .object_fit(ObjectFit::Fill)
        }))
        .into_any_element()
}

/// One system card.
fn render_card(
    data: CardData,
    executable_exists: bool,
    // the track's width (the row shares it out now)
    _width: f32,
    overrides: FocusOverrides,
    window: &mut Window,
) -> AnyElement {
    let id = card_focus_id(data.system);
    let configured = data.executable.is_some();
    let exists = configured && executable_exists;
    let path_missing = configured && !executable_exists;
    let has_rom_folders = data.rom_folders > 0;
    let has_roms = has_rom_folders && data.total_files > 0.;
    let ready = exists && has_rom_folders;

    let muted = theme::rgba8(0x8e, 0x91, 0x9b, 1.);
    let soft = theme::rgba8(0xc0, 0xc1, 0xc7, 1.);
    let bright = theme::rgba8(0xfa, 0xfa, 0xfa, 1.);

    // the heading
    let heading = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(theme::normal_line_height(22.))
                .text_color(bright)
                .letter_spacing(px(-0.22))
                .child(data.title),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(theme::normal_line_height(
                            crate::big_picture::components::copy_size::note(13.),
                        ))
                        .text_color(soft)
                        .child(data.emulator.clone()),
                )
                .when_some(data.version.clone(), |d, version| {
                    d.child(div().flex_none().size(px(3.)).rounded_full().bg(muted))
                        .child(
                            div()
                                .max_w(px(120.))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                                .line_height(theme::normal_line_height(
                                    crate::big_picture::components::copy_size::note(13.),
                                ))
                                .text_color(muted)
                                .child(format!("v{version}")),
                        )
                }),
        );

    // the hint box
    let hint = |title: SharedString, body: SharedString| {
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(12.))
            .bg(theme::rgba8(0x15, 0x15, 0x15, 1.))
            .border_1()
            .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
            .rounded(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(theme::normal_line_height(
                        crate::big_picture::components::copy_size::note(13.),
                    ))
                    .text_color(soft)
                    .child(octicon("alert-14", 14., soft))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(crate::big_picture::components::copy_size::note(12.)))
                    .line_height(px(
                        crate::big_picture::components::copy_size::note(12.) * 1.5
                    ))
                    .text_color(muted)
                    .child(body),
            )
            .into_any_element()
    };
    let system_arg = || -> Vec<(&str, hydra_i18n::Arg)> { vec![("system", data.title.into())] };
    let name_arg =
        || -> Vec<(&str, hydra_i18n::Arg)> { vec![("name", data.emulator.to_string().into())] };
    let mut body: Vec<AnyElement> = Vec::new();
    if exists && has_roms {
        let count = format!("{}", data.total_files as i64);
        let label = tr_with(
            "settings.games_found_other",
            &[("count", data.total_files.into())],
        )
        .replacen(&count, "", 1)
        .trim()
        .to_string();
        body.push(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_none()
                                .self_center()
                                .size(px(6.))
                                .rounded_full()
                                .bg(soft),
                        )
                        .child(
                            div()
                                .text_size(px(36.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_height(px(36.))
                                .letter_spacing(px(-0.72))
                                .text_color(bright)
                                .child(count),
                        )
                        .child(
                            div()
                                .text_size(px(crate::big_picture::components::copy_size::note(14.)))
                                .line_height(theme::normal_line_height(
                                    crate::big_picture::components::copy_size::note(14.),
                                ))
                                .text_color(soft)
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_size(px(crate::big_picture::components::copy_size::note(12.)))
                        .line_height(theme::normal_line_height(
                            crate::big_picture::components::copy_size::note(12.),
                        ))
                        .text_color(muted)
                        .child(tr_with(
                            "settings.last_scan_relative",
                            &[("value", format_relative(data.last_scan_at).into())],
                        )),
                )
                .into_any_element(),
        );
    }
    if exists && !has_roms {
        body.push(hint(
            tr("settings.not_detected"),
            tr_with("settings.no_rom_folder_hint", &system_arg()),
        ));
    }
    if path_missing {
        body.push(hint(
            tr("settings.executable_missing"),
            tr_with("settings.executable_missing_hint", &name_arg()),
        ));
    }
    if !configured {
        body.push(hint(
            tr("settings.setup_required"),
            tr_with("settings.setup_required_hint", &system_arg()),
        ));
    }

    // the footer
    let cta_key = format!("{id}-cta");
    let cta_lit = nav::pointer_events() && fx::hovered(&cta_key);
    let cta_color = if cta_lit { bright } else { soft };
    let footer = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .pt(px(4.))
                .pb(px(4.))
                .pl(px(10.))
                .pr(px(12.))
                .rounded(px(8.))
                .bg(theme::rgba8(0xc0, 0xc1, 0xc7, 0.12))
                .text_size(px(crate::big_picture::components::copy_size::note(12.)))
                .line_height(theme::normal_line_height(
                    crate::big_picture::components::copy_size::note(12.),
                ))
                .text_color(soft)
                .child(div().flex_none().size(px(7.)).rounded_full().bg(if ready {
                    soft
                } else {
                    theme::rgba8(0xf2, 0xb2, 0x4b, 1.)
                }))
                .child(tr(if ready {
                    "settings.ready_to_play"
                } else {
                    "settings.setup_needed"
                })),
        )
        .child(
            fx::track_hover(div().id(SharedString::from(cta_key)), format!("{id}-cta"))
                .ml_auto()
                .flex_shrink_0()
                .whitespace_nowrap()
                .flex()
                .items_center()
                .gap(px(4.))
                .py(px(4.))
                .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                .font_weight(FontWeight::MEDIUM)
                .line_height(theme::normal_line_height(
                    crate::big_picture::components::copy_size::note(13.),
                ))
                .text_color(cta_color)
                .when(nav::pointer_events(), |d| d.cursor_pointer())
                .child(octicon("gear", 14., cta_color))
                .child(tr(if configured {
                    "settings.configure_emulator"
                } else {
                    "settings.start_setup"
                }))
                .child(octicon("chevron-right-12", 12., cta_color)),
        );

    // border color, box shadow, transform: 0.15s ease
    let hover_key = format!("{id}-hover");
    let hovered = nav::pointer_events() && fx::hovered(&hover_key);
    let focus_visible = nav::is_focus_visible(&id);
    let h = fx::level(&hover_key, hovered, 150., crate::theme::ease, window);
    let f = fx::level(
        &format!("{id}-focus"),
        focus_visible,
        150.,
        crate::theme::ease,
        window,
    );
    let mix = crate::theme::mix;
    let border = mix(
        mix(
            theme::rgba8(0x1c, 0x1c, 0x1c, 1.),
            theme::rgba8(0x42, 0x42, 0x44, 1.),
            h,
        ),
        theme::primary(),
        f,
    );
    let mut shadows = Vec::new();
    if f > 0. {
        shadows.push(
            css_shadow(0., 0., 0., theme::with_alpha(theme::primary(), 0.35 * f))
                .spread_radius(px(f)),
        );
        shadows.push(css_shadow(0., 18. * f, 36. * f, theme::black(0.24 * f)));
    }

    let system = data.system;
    let open = Handler::new(move |_, cx| open_card(system, cx));
    let card = fx::track_hover(div().id(SharedString::from(id.clone())), hover_key)
        .relative()
        .flex()
        .flex_col()
        .items_stretch()
        .gap(px(24.))
        // an equal track: the row shares its width out (fractional: the
        // PSP card at 1333.78, not 1334.44)
        .flex_1()
        .min_w_0()
        .min_h(px(280.))
        .pt(px(64.))
        .px(px(24.))
        .pb(px(24.))
        .bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
        .border_1()
        .border_color(border)
        .rounded(px(8.))
        .shadow(shadows)
        .when(f > 0., |d| {
            d.transform(ElementTransform::translate(px(0.), px(-f)))
        })
        .text_size(px(13.333))
        .text_color(theme::rgba8(131, 131, 131, 1.))
        .child(render_art(data.system, window))
        .child(heading)
        .child(div().flex_1().flex().flex_col().gap(px(8.)).children(body))
        .child(div().h(px(1.)).bg(theme::white(0.06)))
        .child(footer);
    FocusItem::new(id)
        .label(data.title)
        .navigation_overrides(overrides)
        .on_click(open)
        .client_rect_transformed()
        .wrap(card)
        .into_any_element()
}

/// Opens the system's detail view (RetroArch's for RetroArch).
fn open_card(system: &str, cx: &mut App) {
    let system = system.to_string();
    with_state(cx, |state| {
        state.view = View::Detail(system);
        state.focus_due = true;
    });
}

/// The cards' left / right chain, and up / down by row.
fn card_overrides(index: usize, order: &[&str], columns: usize) -> FocusOverrides {
    let left = match index {
        0 => FocusOverrideTarget::item(nav::layout::sidebar_item_ids::SETTINGS),
        _ => FocusOverrideTarget::item(card_focus_id(order[index - 1])),
    };
    let right = match order.get(index + 1) {
        Some(next) => FocusOverrideTarget::item(card_focus_id(next)),
        None => FocusOverrideTarget::Block,
    };
    let mut overrides = FocusOverrides::new()
        .with(FocusDirection::Left, left)
        .with(FocusDirection::Right, right);
    if let Some(above) = index.checked_sub(columns) {
        overrides.set(
            FocusDirection::Up,
            Some(FocusOverrideTarget::item(card_focus_id(order[above]))),
        );
    }
    let last = order.len() - 1;
    if index / columns < last / columns {
        let below = (index + columns).min(last);
        overrides.set(
            FocusDirection::Down,
            Some(FocusOverrideTarget::item(card_focus_id(order[below]))),
        );
    }
    overrides
}

/// The Emulation settings section.
pub fn render(state: &EmulationState, width: f32, window: &mut Window) -> AnyElement {
    let (Some(configs), Some(retroarch)) = (&state.configs, &state.retroarch) else {
        // loading
        return div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(crate::big_picture::components::copy_size::note(13.)))
                    .text_color(theme::rgba8(0x8e, 0x91, 0x9b, 1.))
                    .child("\u{2026}"),
            )
            .into_any_element();
    };
    if state.focus_due {
        // a deep link's view focuses the executable button
        let linked = |system: &str| match state.deep_link.as_deref() {
            Some("retroarch") => system == "retroarch",
            Some(_) => system != "retroarch",
            None => false,
        };
        let deep_link = matches!(&state.view, View::Detail(system) if linked(system));
        let target = match &state.view {
            View::Grid => card_focus_id(state.return_system.as_deref().unwrap_or("ps1")),
            View::Detail(_) if deep_link => detail::EXECUTABLE_BUTTON_ID.to_string(),
            View::Detail(_) => detail::BACK_BUTTON_ID.to_string(),
        };
        // on the next frame; a deep link's comes after the route's entry
        // focus, as the section waits for the configs
        window.on_next_frame(move |window, cx| {
            let route_pending =
                crate::big_picture::root().is_some_and(|root| root.read(cx).route_focus_pending());
            if deep_link && route_pending {
                window.refresh();
                return;
            }
            nav::set_focus(&target, window);
            with_state(cx, |state| state.focus_due = false);
        });
    }
    if let View::Detail(system) = &state.view {
        detail::render_modals(state, system, window);
        let detail = detail::render(state, system, width, window);
        // the memory card scan modal and the remove-card confirmation (built
        // after the section)
        memory_cards::render_modals(state, window);
        // the cloud save's delete confirmation
        cloud_saves::render_modals(state, window);
        return detail;
    }

    let mut cards: Vec<CardData> = SYSTEMS
        .iter()
        .map(|system| {
            let c = configs
                .get(*system)
                .cloned()
                .unwrap_or_else(|| EmulatorConfig::empty(system));
            CardData {
                system,
                title: system_label(system),
                emulator: binary_label(&c.binary).into(),
                version: c.detected_version.clone(),
                executable: c.executable_path.clone(),
                rom_folders: c.rom_folders.len(),
                total_files: c.total_files,
                last_scan_at: c.last_scan_at,
            }
        })
        .collect();
    cards.push(CardData {
        system: "retroarch",
        title: system_label("retroarch"),
        emulator: RETROARCH_CORES_TAGLINE.into(),
        version: retroarch.detected_version.clone(),
        executable: retroarch.executable_path.clone(),
        rom_folders: retroarch.rom_folders.len(),
        total_files: retroarch.total_files,
        last_scan_at: retroarch.last_scan_at,
    });

    // as many columns as fit; 44px row gap
    let least = if crate::big_picture::components::copy_size::note(12.) > LARGE_NOTE {
        CARD_MIN_WIDTH_LARGE
    } else {
        CARD_MIN_WIDTH
    };
    let columns = (((width + CARD_GAP) / (least + CARD_GAP)).floor() as usize).max(1);
    let card_w = (width - CARD_GAP * (columns - 1) as f32) / columns as f32;
    let order: Vec<&str> = cards.iter().map(|c| c.system).collect();
    let grid = Group::grid(REGION_ID)
        .navigation_overrides(FocusOverrides::new().with(FocusDirection::Up, header_return()))
        .scope(|| {
            let mut rows: Vec<AnyElement> = Vec::new();
            let mut row: Vec<AnyElement> = Vec::new();
            for (index, data) in cards.into_iter().enumerate() {
                let exists = data.executable.is_some()
                    && state.executables.get(data.system).copied().unwrap_or(true);
                row.push(render_card(
                    data,
                    exists,
                    card_w,
                    card_overrides(index, &order, columns),
                    window,
                ));
                if row.len() == columns {
                    rows.push(
                        div()
                            .flex()
                            .gap(px(CARD_GAP))
                            .children(std::mem::take(&mut row))
                            .into_any_element(),
                    );
                }
            }
            if !row.is_empty() {
                // the short last row keeps the tracks' width
                while row.len() < columns {
                    // the card's padding and border: the same flex base
                    // size, so every track gets the same share
                    row.push(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(24.))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .into_any_element(),
                    );
                }
                rows.push(
                    div()
                        .flex()
                        .gap(px(CARD_GAP))
                        .children(row)
                        .into_any_element(),
                );
            }
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(44.))
                .pt(px(40.))
                .child(nav::elements::region_probe(REGION_ID))
                .children(rows)
                .into_any_element()
        });
    div()
        .flex()
        .flex_col()
        .gap(px(40.))
        .w_full()
        .child(settings_section(
            &tr("settings.console_cores"),
            text(&tr("settings.console_cores_description")),
            Some(grid),
        ))
        .into_any_element()
}
