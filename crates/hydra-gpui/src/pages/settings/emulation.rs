//! The Emulation tab: the console grid from the saved emulator and
//! RetroArch configs (the `emulators` and `retroarch` sublevels), the
//! first-open detection and the BIOS / firmware / cores checks behind each
//! card. The detail views are `emulator_detail`, the setup wizards
//! `emulator_setup`; the classics onboarding opens on entering the tab
//! (`components::classics_onboarding`).

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, canvas, div, img,
    millis, prelude::*, px, svg,
};
use hydra_emulators::config::{self, EmulatorConfig, RetroArchConfig};
use hydra_emulators::{bios, detect, known};

use super::SettingsPage;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::tooltip;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

/// RetroArch's cores (platforms - label)
const RETROARCH_CORES: [(&str, &str); 5] = [
    ("NES", "FCEUmm"),
    ("SNES", "Snes9x"),
    ("N64", "Mupen64Plus-Next"),
    ("GB / GBC", "Gambatte"),
    ("GBA", "mGBA"),
];

#[derive(Default)]
pub(super) struct State {
    loaded: bool,
    loading: bool,
    pub(super) configs: BTreeMap<String, EmulatorConfig>,
    pub(super) retroarch: Option<RetroArchConfig>,
    /// The open detail view (emulator-detail), over the grid.
    pub(super) detail: Option<super::emulator_detail::Detail>,
    /// The Start setup wizard.
    pub(super) setup: Option<super::emulator_setup::Setup>,
    pub(super) tabs: super::emulator_detail::Tabs,
    /// The BIOS / PS3 firmware check per system
    requirements: HashMap<String, bool>,
    /// The executable check per system
    executables: HashMap<String, bool>,
    grid: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The classics onboarding, shown when the tab opens
    onboarding: crate::components::classics_onboarding::Slot,
    /// The save location select (the PS3 and PS4 detail views)
    pub(super) save_location_select: crate::components::select::Select,
}

fn t(key: &str) -> SharedString {
    tr(&format!("settings.{key}"))
}

fn tw(key: &str, args: &[(&str, hydra_i18n::Arg)]) -> SharedString {
    tr_with(&format!("settings.{key}"), args)
}

/// A short relative time, as Intl.RelativeTimeFormat(language, { numeric:
/// "auto", style: "short" }) words it, for seconds (now), minutes, hours and
/// days.
pub fn relative_short(ts_ms: i64, now_ms: i64, language: &str) -> String {
    let minutes = (now_ms - ts_ms).div_euclid(60_000);
    let (value, unit) = if minutes < 1 {
        (0, "second")
    } else if minutes < 60 {
        (-minutes, "minute")
    } else if minutes < 60 * 24 {
        (-(minutes / 60), "hour")
    } else {
        (-(minutes / (60 * 24)), "day")
    };
    hydra_i18n::intl::relative_short(language, value, unit)
}

/// The requirement a system's card checks.
fn requirement_of(system: &str) -> Option<&'static str> {
    match system {
        "ps1" | "ps2" => Some("bios"),
        "ps3" => Some("firmware"),
        "retroarch" => Some("cores"),
        _ => None,
    }
}

/// Detects every system at once, keeping a still-valid path.
pub fn detect_all(db: &hydra_db::Db, downloads: std::path::PathBuf) {
    let downloads = detect::download_directories(Some(downloads));
    for binary in &known::KNOWN_BINARIES {
        let found = detect::detect(
            binary,
            &detect::DetectOptions {
                resolve_version: false,
                include_drive_roots: false,
                download_directories: downloads.clone(),
            },
        );
        config::update_emulator_config(db, binary.system, |current| match &found {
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
                let still_valid = current
                    .executable()
                    .is_some_and(|p| detect::is_valid_for_binary(p, binary.binary));
                if still_valid {
                    current
                } else {
                    EmulatorConfig {
                        executable_path: None,
                        detected_version: None,
                        detected_at: None,
                        ..current
                    }
                }
            }
        });
    }
}

/// One console card, derived from its config.
struct Card {
    id: String,
    title: SharedString,
    emulator: SharedString,
    emulator_tip: Option<SharedString>,
    version: Option<String>,
    configured: bool,
    ready: bool,
    offer_setup: bool,
    /// Some((count, label, last scan)) for the stats body, else the hint.
    stats: Option<(String, String, SharedString)>,
    hint: (SharedString, SharedString),
}

#[allow(clippy::too_many_arguments)]
fn card(
    id: &str,
    title: &str,
    emulator: SharedString,
    emulator_tip: Option<SharedString>,
    executable: Option<&str>,
    version: Option<&str>,
    rom_folders: usize,
    total_files: f64,
    last_scan_at: Option<f64>,
    executable_exists: bool,
    requirement: Option<&str>,
    requirement_met: bool,
    language: &str,
) -> Card {
    let configured = executable.is_some();
    let requirement_missing = requirement.is_some() && !requirement_met;
    let ready = configured && executable_exists && !requirement_missing;
    let total_label = tr_with(
        "settings.games_found_other",
        &[("count", total_files.into())],
    );
    let total_text = format!("{}", total_files as i64);
    let files_label = total_label.replacen(&total_text, "", 1).trim().to_string();
    let last_scan = match last_scan_at {
        Some(ts) if rom_folders > 0 => tw(
            "last_scan_relative",
            &[(
                "value",
                relative_short(ts as i64, config::now_ms() as i64, language).into(),
            )],
        ),
        _ => tw(
            "no_rom_folder_hint",
            &[("system", title.to_string().into())],
        ),
    };
    let hint = if ready {
        (SharedString::default(), SharedString::default())
    } else if configured && executable_exists {
        let requirement = requirement.unwrap_or("bios");
        (
            t(&format!("{requirement}_missing")),
            tw(
                &format!("{requirement}_missing_hint"),
                &[("name", emulator.to_string().into())],
            ),
        )
    } else if configured {
        (
            t("executable_missing"),
            tw(
                "executable_missing_hint",
                &[("name", emulator.to_string().into())],
            ),
        )
    } else {
        (
            t("setup_required"),
            tw(
                "setup_required_hint",
                &[("system", title.to_string().into())],
            ),
        )
    };
    Card {
        id: id.to_string(),
        title: title.to_string().into(),
        emulator,
        emulator_tip,
        version: version.map(str::to_string).filter(|v| !v.is_empty()),
        configured,
        ready,
        offer_setup: id == "retroarch" && configured && (requirement_missing || rom_folders == 0),
        stats: ready.then(|| (total_text, files_label, last_scan)),
        hint,
    }
}

impl SettingsPage {
    /// The tab opened: load (and on the first open, detect) off the UI
    /// thread, then check each card's requirement.
    /// A category was picked: entering Emulation triggers its onboarding,
    /// leaving it resets it. `fresh` is a new visit of the settings page.
    pub(super) fn emulation_category(&mut self, id: &str, fresh: bool) {
        if id != "emulation" || fresh {
            self.emulation.onboarding.reset();
        }
        if id == "emulation" {
            self.emulation.onboarding.trigger(true);
        }
    }

    /// The classics onboarding's window layer, on the Emulation tab.
    pub(super) fn render_emulation_onboarding(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.category != "emulation" {
            return None;
        }
        let mut slot = std::mem::take(&mut self.emulation.onboarding);
        let layer = slot.render("settings-classics-onboarding", window, cx, |page| {
            &mut page.emulation.onboarding
        });
        self.emulation.onboarding = slot;
        layer
    }

    /// The library changed: the cards read the configs again (a ROM linked
    /// from a download, a scan elsewhere); no detection.
    pub fn on_library_changed(&mut self, cx: &mut Context<Self>) {
        if !self.emulation.loaded || self.emulation.loading {
            return;
        }
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulation-configs-refresh",
            move || {
                (
                    config::get_all_emulator_configs(&db),
                    hydra_emulators::retroarch::get_config(&db),
                )
            },
            move |(configs, retroarch), cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.emulation.loading {
                        return;
                    }
                    page.emulation.configs = configs;
                    page.emulation.retroarch = Some(retroarch);
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn refresh_emulation(&mut self, cx: &mut Context<Self>) {
        if self.emulation.loading {
            return;
        }
        self.emulation.loading = true;
        let db = app::db();
        let downloads = crate::pages::recompilation::downloads_path();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulation-configs",
            move || {
                let configs = config::get_all_emulator_configs(&db);
                if !configs.values().any(|c| c.detected_at.is_some()) {
                    detect_all(&db, downloads);
                }
                (
                    config::get_all_emulator_configs(&db),
                    hydra_emulators::retroarch::get_config(&db),
                )
            },
            move |(configs, retroarch), cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.emulation.loading = false;
                    page.emulation.loaded = true;
                    page.emulation.configs = configs;
                    page.emulation.retroarch = Some(retroarch);
                    page.check_emulation_requirements(cx);
                    // a deep-linked detail opened before the configs were loaded
                    if page.emulation.detail.is_some() {
                        page.refresh_detail_pub(cx);
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The card checks: the executable exists, the BIOS / firmware is there.
    fn check_emulation_requirements(&mut self, cx: &mut Context<Self>) {
        let configs = self.emulation.configs.clone();
        let retroarch = self.emulation.retroarch.clone();
        let db = app::db();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "emulation-requirements",
            move || {
                let mut requirements = HashMap::new();
                let mut executables = HashMap::new();
                for (system, config) in &configs {
                    let exe = config.executable();
                    executables.insert(
                        system.clone(),
                        exe.is_some_and(|p| std::path::Path::new(p).exists()),
                    );
                    let Some(exe) = exe else { continue };
                    let met = match system.as_str() {
                        "ps3" => bios::is_ps3_firmware_installed(Some(exe)),
                        "ps1" | "ps2" => {
                            // the BIOS check also remembers the folder it found
                            let found = bios::installed_bios_dir(
                                system,
                                Some(exe),
                                config.bios_path.as_deref(),
                            );
                            if let Some(found) = &found
                                && config.bios_path.as_deref() != Some(found.as_str())
                            {
                                let found = found.clone();
                                config::update_emulator_config(&db, system, |mut c| {
                                    c.bios_path = Some(found);
                                    c
                                });
                            }
                            found.is_some()
                        }
                        _ => true,
                    };
                    requirements.insert(system.clone(), met);
                }
                if let Some(retroarch) = &retroarch {
                    executables.insert(
                        "retroarch".into(),
                        retroarch
                            .executable()
                            .is_some_and(|p| std::path::Path::new(p).exists()),
                    );
                }
                (requirements, executables)
            },
            move |(requirements, executables), cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.emulation.requirements = requirements;
                    page.emulation.executables = executables;
                    cx.notify();
                });
            },
        );
    }

    fn emulation_cards(&self) -> Vec<Card> {
        let language = app::i18n().language().to_string();
        let s = &self.emulation;
        let mut cards: Vec<Card> = known::SYSTEMS
            .iter()
            .filter_map(|system| s.configs.get(*system).map(|c| (system, c)))
            .map(|(system, config)| {
                let emulator = known::known_binary(system)
                    .map(|b| known::binary_label(b.binary))
                    .unwrap_or("RetroArch");
                card(
                    system,
                    known::system_label(system),
                    emulator.into(),
                    None,
                    config.executable(),
                    config.detected_version.as_deref(),
                    config.rom_folders.len(),
                    config.total_files,
                    config.last_scan_at,
                    s.executables.get(*system).copied().unwrap_or(true),
                    requirement_of(system),
                    // the card's state before the check resolves: met
                    s.requirements.get(*system).copied().unwrap_or(true),
                    &language,
                )
            })
            .collect();
        if let Some(retroarch) = &s.retroarch {
            cards.push(card(
                "retroarch",
                "RetroArch",
                tr_with(
                    "settings.retroarch_supported_cores_other",
                    &[("count", (RETROARCH_CORES.len() as f64).into())],
                ),
                Some(
                    RETROARCH_CORES
                        .iter()
                        .map(|(platforms, label)| format!("{platforms} - {label}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                        .into(),
                ),
                retroarch.executable(),
                retroarch.detected_version.as_deref(),
                retroarch.rom_folders.len(),
                retroarch.total_files,
                retroarch.last_scan_at,
                s.executables.get("retroarch").copied().unwrap_or(true),
                Some("cores"),
                retroarch.any_core_installed(),
                &language,
            ));
        }
        cards
    }

    /// The console art: the system's picture (GameCube and Wii side by side).
    fn console_art(id: &str) -> AnyElement {
        if id == "dolphin" {
            return div()
                .w(px(190.))
                .h(px(94.))
                .flex()
                .items_end()
                .gap(px(2.))
                .child(
                    img("images/emulation/gamecube.png")
                        .h(px(78.))
                        .w(px(110f32.min(78.0 * 206.0 / 144.0))),
                )
                .child(img("images/emulation/wii.png").size(px(78.)))
                .into_any_element();
        }
        if id == "ps4" {
            // object-fit: contain at object-position: bottom left (the art
            // is wider than the 140x94 box)
            return div()
                .w(px(140.))
                .h(px(94.))
                .flex()
                .items_end()
                .child(
                    img("images/emulation/ps4.png")
                        .w(px(140.))
                        .h(px(140.0 * 548.0 / 1006.0)),
                )
                .into_any_element();
        }
        let path = match id {
            "ps1" => "images/emulation/ps1.png",
            "ps2" => "images/emulation/ps2.png",
            "ps3" => "images/emulation/ps3.png",
            "psp" => "images/emulation/psp.png",
            _ => "images/emulation/retroarch.png",
        };
        img(path)
            .w(px(140.))
            .h(px(94.))
            .object_fit(gpui::ObjectFit::Contain)
            .into_any_element()
    }

    fn console_card(&self, card: Card, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let id: SharedString = format!("console-{}", card.id).into();
        let cta_group: SharedString = format!("console-cta-{}", card.id).into();
        let system = card.id.clone();
        let configured = card.configured;
        let mut emulator = div()
            .id(SharedString::from(format!("console-emulator-{}", card.id)))
            .text_size(px(theme::HINT_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .text_color(hex(theme::BODY))
            .child(card.emulator.clone());
        if let Some(tip) = card.emulator_tip.clone() {
            emulator = tooltip::attach(
                emulator,
                format!("console-tip-{}", card.id),
                tip,
                tooltip::Place::Top,
            );
        }
        let body = match card.stats {
            Some((count, label, last_scan)) => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    // __stat-row: align-items baseline in a 32px row (the
                    // number's line-height 1): the label's 19px line sits
                    // 13px down, where its baseline meets the number's
                    // (28.4px), and the dot is centered (align-self)
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            div()
                                .mt(px(13.))
                                .size(px(6.))
                                .rounded_full()
                                .bg(hex(theme::BODY)),
                        )
                        .child(
                            // line-height 1: the 43px line centers in the
                            // 32px box (a -6px half-leading); GPUI keeps a
                            // short line's glyphs at its top, so the normal
                            // line is pulled up by hand
                            div().flex_none().h(px(32.)).child(
                                div()
                                    .mt(px(-6.))
                                    .text_size(px(32.))
                                    .line_height(px(43.))
                                    .font_weight(FontWeight::BOLD)
                                    // __stat-number: letter-spacing -0.72px
                                    .letter_spacing(px(-0.72))
                                    .text_color(hex(theme::MUTED))
                                    .child(count),
                            ),
                        )
                        .child(
                            div()
                                .mt(px(13.))
                                .line_height(px(19.))
                                .text_color(hex(theme::BODY))
                                .child(label),
                        ),
                )
                .child(
                    // 20px lines
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::SUBTLE))
                        .child(last_scan),
                )
                .into_any_element(),
            None => div()
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(hex(0x151515))
                // __hint-box: padding 12px inside its border
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path(icon("alert-14"))
                                .size(px(14.))
                                .text_color(hex(theme::BODY)),
                        )
                        .child(
                            div()
                                .text_size(px(theme::HINT_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::BODY))
                                .child(card.hint.0),
                        ),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(18.))
                        .text_color(hex(theme::SUBTLE))
                        .child(card.hint.1),
                )
                .into_any_element(),
        };
        let cta_label = if !card.configured {
            t("start_setup")
        } else if card.ready {
            t("manage_emulator")
        } else {
            t("configure_emulator")
        };
        div()
            .id(id)
            .relative()
            .w(px(width))
            .min_h(px(280.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .transitions(|t| t.border_color(millis(150).with_easing(ease)))
            .hover(|s| s.border_color(white(0.2)))
            .flex()
            .flex_col()
            .pt(px(65.))
            .px(px(25.))
            .pb(px(25.))
            .gap(px(24.))
            .child(
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(-40.))
                    .child(Self::console_art(&card.id)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            // __title: letter-spacing -0.22px
                            .letter_spacing(px(-0.22))
                            .text_color(hex(theme::MUTED))
                            .child(card.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(emulator)
                            .children(card.version.clone().map(|v| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().size(px(3.)).rounded_full().bg(hex(theme::SUBTLE)))
                                    .child(
                                        div()
                                            .max_w(px(120.))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::HINT_SIZE))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(format!("v{v}")),
                                    )
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(body)
                    .when(card.offer_setup, |d| {
                        d.child(
                            div().flex().child(
                                button("retroarch-start-setup", ButtonTheme::Outline)
                                    .small(true)
                                    .label(t("start_guided_setup"))
                                    .on_click(cx.listener(|page, _, _, cx| {
                                        page.open_setup("retroarch", cx);
                                    })),
                            ),
                        )
                    }),
            )
            .child(div().h(px(1.)).bg(white(0.06)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .rounded(px(8.))
                            .bg(theme::rgba8(192, 193, 199, 0.12))
                            .pl(px(8.))
                            .pr(px(12.))
                            .py(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(div().size(px(7.)).rounded_full().bg(hex(theme::BODY)))
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(if card.ready {
                                        t("ready_to_play")
                                    } else {
                                        t("setup_needed")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id(cta_group.clone())
                            .group(cta_group.clone())
                            .ml_auto()
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .py(px(4.))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.open_emulator(&system, configured, cx);
                            }))
                            .child(
                                svg()
                                    .path(icon("gear"))
                                    .size(px(14.))
                                    .text_color(hex(theme::BODY))
                                    .group_hover(cta_group.clone(), |s| {
                                        s.text_color(hex(theme::MUTED))
                                    }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!(
                                        "console-cta-label-{}",
                                        card.id
                                    )))
                                    .text_size(px(theme::HINT_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    // tinted at once, like its icons
                                    .text_color(hex(theme::BODY))
                                    .group_hover(cta_group.clone(), |s| {
                                        s.text_color(hex(theme::MUTED))
                                    })
                                    .child(cta_label),
                            )
                            .child(
                                svg()
                                    .path(icon("chevron-right-12"))
                                    .size(px(12.))
                                    .text_color(hex(theme::BODY))
                                    .group_hover(cta_group, |s| s.text_color(hex(theme::MUTED))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Configure (configured): the detail view. Start setup: the setup
    /// wizard (RetroArch's own for its card).
    fn open_emulator(&mut self, system: &str, configured: bool, cx: &mut Context<Self>) {
        if configured {
            self.open_detail(system, cx);
        } else {
            self.open_setup(system, cx);
        }
    }

    /// The grid: the title, the description and the cards, auto-fill
    /// columns of at least 260px with a 16px gap.
    pub(super) fn emulation_panel(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.emulation.loaded {
            self.refresh_emulation(cx);
        }
        if self.emulation.loaded {
            self.dev_open_setup(cx);
            self.dev_open_detail(cx);
        }
        if self.emulation.loaded && self.emulation.detail.is_some() {
            return self.render_detail(window, cx);
        }
        let grid_bounds = self.emulation.grid.clone();
        let width = grid_bounds
            .get()
            .map(|b| f32::from(b.size.width))
            .unwrap_or(820.0);
        let columns = (((width + 16.0) / (260.0 + 16.0)).floor() as usize).max(1);
        let cell = (width - (columns as f32 - 1.0) * 16.0) / columns as f32;
        let cards = if self.emulation.loaded {
            self.emulation_cards()
        } else {
            Vec::new()
        };
        let mut rows = Vec::new();
        let mut iter = cards.into_iter().peekable();
        while iter.peek().is_some() {
            let row: Vec<AnyElement> = iter
                .by_ref()
                .take(columns)
                .map(|c| self.console_card(c, cell, cx))
                .collect();
            rows.push(div().flex().gap(px(16.)).children(row).into_any_element());
        }
        div()
            .flex()
            .flex_col()
            .gap(px(40.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(t("emulation")),
                    )
                    .child(
                        div()
                            .max_w(px(680.))
                            .line_height(px(22.))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("emulation_description")),
                    ),
            )
            .child(
                div()
                    .relative()
                    .child(
                        canvas(move |b, _, _| grid_bounds.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .map(|d| {
                        if self.emulation.loaded {
                            d.pt(px(32.)).flex().flex_col().gap(px(44.)).children(rows)
                        } else {
                            d.child(
                                div()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child("…"),
                            )
                        }
                    }),
            )
            .into_any_element()
    }
}
