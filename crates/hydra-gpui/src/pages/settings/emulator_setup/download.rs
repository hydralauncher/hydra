//! The find step's download help. The official website, then the install
//! options for this platform: "Install with Hydra" cards (the channel,
//! Recommended, the install's status and bar, the release's version), the
//! AUR / Flatpak / release-page links, the PS3 firmware page for RPCS3 and
//! the install guide. "I've installed it" re-detects. RetroArch's wizard
//! shows its own variant (the buildbot's archive, Flathub, the AUR).

use std::collections::HashMap;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img, millis,
    prelude::*, px, svg,
};
use hydra_emulators::config;
use hydra_emulators::install::{self, InstallOption, InstallProgress};
use hydra_emulators::{known, retroarch, retroarch_install};

use super::super::emulator_detail::firmware_page_url;
use super::{SettingsPage, body_intro, mono, preview_executable, retroarch_preview, t, tw};
use crate::app;
use crate::assets::icon;
use crate::components::tooltip;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

fn official_website(binary: &str) -> &'static str {
    match binary {
        "duckstation" => "https://www.duckstation.org/",
        "pcsx2" => "https://pcsx2.net/",
        "rpcs3" => "https://rpcs3.net/",
        "shadps4" => "https://shadps4.net/",
        "ppsspp" => "https://www.ppsspp.org/",
        "retroarch" => "https://www.retroarch.com/",
        _ => "https://dolphin-emu.org/",
    }
}

/// The install guide's help-center article.
fn article_key(binary: &str) -> Option<&'static str> {
    match binary {
        "duckstation" => Some("install-duckstation"),
        "pcsx2" => Some("install-pcsx2"),
        "rpcs3" => Some("install-rpcs3"),
        "ppsspp" => Some("install-ppsspp"),
        "dolphin" => Some("install-dolphin"),
        "shadps4" => Some("install-shadps4"),
        "retroarch" => Some("install-retroarch"),
        _ => None,
    }
}

/// The first match of /v?\d{1,9}\.\d{1,9}(?:\.\d{1,9})?/.
fn extract_semver(value: Option<&str>) -> Option<String> {
    let value = value?;
    let bytes = value.as_bytes();
    let digits = |from: usize| {
        let n = bytes[from..]
            .iter()
            .take(9)
            .take_while(|b| b.is_ascii_digit())
            .count();
        (n > 0).then_some(from + n)
    };
    for start in 0..bytes.len() {
        let at = if bytes[start] == b'v' {
            start + 1
        } else {
            start
        };
        let Some(major) = (at < bytes.len()).then(|| digits(at)).flatten() else {
            continue;
        };
        if bytes.get(major) != Some(&b'.') {
            continue;
        }
        let Some(minor) = digits(major + 1) else {
            continue;
        };
        let end = match bytes.get(minor) {
            Some(b'.') => digits(minor + 1).unwrap_or(minor),
            _ => minor,
        };
        return Some(value[start..end].to_string());
    }
    None
}

/// The release link's label: the release's semver (from the tag, else the
/// file name), else the tag (cut at 13 characters), else "GitHub".
fn visit_label(option: &InstallOption) -> String {
    if let Some(semver) = extract_semver(option.version.as_deref())
        .or_else(|| extract_semver(option.file_name.as_deref()))
    {
        return if semver.starts_with('v') {
            semver
        } else {
            format!("v{semver}")
        };
    }
    match &option.version {
        None => "GitHub".into(),
        Some(version) if version.chars().count() > 14 => {
            format!("{}…", version.chars().take(13).collect::<String>())
        }
        Some(version) => version.clone(),
    }
}

fn status_text(name: &str, current: Option<&InstallProgress>) -> SharedString {
    let n = || [("name", hydra_i18n::Arg::from(name.to_string()))];
    match current.map(|c| c.phase) {
        Some("downloading") => {
            let c = current.unwrap();
            tw(
                "setup_install_downloading",
                &[(
                    "percent",
                    (install::percent(c.loaded, c.total) as f64).into(),
                )],
            )
        }
        Some("extracting") => t("setup_install_extracting"),
        Some("running") => t("setup_install_running"),
        Some("done") => t("setup_install_done"),
        Some("error") => t("setup_install_failed"),
        _ => tw("setup_install_with_hydra_desc", &n()),
    }
}

/// One option's install progress as shown.
struct Shown {
    progress: InstallProgress,
    /// The fill's width (transition: width 0.15s ease).
    bar: theme::Tween,
    /// When the indeterminate sweep started.
    since: Instant,
}

/// The download help's state.
#[derive(Default)]
pub(super) struct Download {
    /// The install options; None while they load.
    options: Option<Vec<InstallOption>>,
    /// The install progress per option id.
    progress: HashMap<String, Shown>,
    /// The option being installed.
    installing: Option<String>,
    /// The newest options request (an older answer is dropped).
    request: u64,
}

impl Download {
    /// The spinner, a bar's width or the indeterminate sweep move.
    pub(super) fn animating(&self, now: Instant) -> bool {
        self.options.is_none()
            || self.progress.values().any(|s| {
                matches!(s.progress.phase, "downloading" | "extracting" | "running")
                    || s.bar.running(now)
            })
    }
}

/// __download-card's frame: 12px corners, the 0.06 border, the hover
/// (border 0.18, #161616) eased 0.15s.
fn card(id: impl Into<gpui::ElementId>, hover: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .min_w_0()
        .rounded(px(12.))
        .border_1()
        .border_color(white(0.06))
        .bg(hex(theme::BACKGROUND))
        .flex()
        .flex_row()
        .items_center()
        .when(hover, |d| {
            d.cursor_pointer()
                .hover(|s| s.border_color(white(0.18)).bg(hex(0x161616)))
        })
        .transitions(|t| {
            t.border_color(millis(150).with_easing(ease))
                .bg(millis(150).with_easing(ease))
        })
}

/// __download-card-badge: 44px, 12px corners, the 20px glyph.
fn badge(glyph: AnyElement) -> AnyElement {
    div()
        .size(px(44.))
        .flex_none()
        .rounded(px(12.))
        .bg(white(0.06))
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
        .into_any_element()
}

fn glyph(name: &str) -> AnyElement {
    svg()
        .path(icon(name))
        .size(px(20.))
        .text_color(hex(theme::MUTED))
        .into_any_element()
}

/// __download-card-main: the title and the description.
fn main_text(title: AnyElement, description: Option<SharedString>) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(title)
        .children(description.map(|d| {
            div()
                .text_size(px(theme::HINT_SIZE))
                .line_height(px(19.))
                .text_color(hex(theme::SUBTLE))
                .child(d)
        }))
}

fn title(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(theme::MUTED))
        .child(text)
}

/// __download-card-url + __download-card-ext, muted (0.15s) while `group`
/// is hovered.
fn url_and_ext(url: SharedString, group: SharedString, grow: bool) -> [AnyElement; 2] {
    let label = div()
        .when(grow, |d| d.flex_1())
        .min_w_0()
        .font_family(mono())
        .text_size(px(theme::TINY_SIZE))
        .text_color(hex(theme::SUBTLE))
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
        .transitions(|t| t.text_color(millis(150).with_easing(ease)))
        .id(SharedString::from(format!("{group}-url")))
        .child(url);
    let ext = svg()
        .path(icon("link-external-14"))
        .size(px(14.))
        .flex_none()
        .text_color(hex(theme::SUBTLE))
        .group_hover(group.clone(), |s| s.text_color(hex(theme::MUTED)))
        .transitions(|t| t.text_color(millis(150).with_easing(ease)))
        .id(SharedString::from(format!("{group}-ext")));
    [label.into_any_element(), ext.into_any_element()]
}

/// The progress bar: none before an install or once it ends; the 6px bar
/// (10px under the text) eased to the percent, or the 1.1s sweep while
/// running, extracting or downloading without a size.
fn progress_bar(shown: Option<&Shown>, now: Instant) -> Option<AnyElement> {
    let shown = shown?;
    let p = &shown.progress;
    if p.phase == "done" || p.phase == "error" {
        return None;
    }
    let has_total = p.total.is_some_and(|t| t > 0);
    let indeterminate = p.phase != "downloading" || !has_total;
    let fill = if indeterminate {
        let elapsed = now.duration_since(shown.since).as_secs_f32();
        let eased = theme::ease_in_out((elapsed / 1.1).fract());
        // translateX(-110%) to translateX(330%) of its own 35% width
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(gpui::relative(0.35))
            .left(gpui::relative(0.35 * (-1.1 + 4.4 * eased)))
    } else {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(gpui::relative(shown.bar.value(now).clamp(0.0, 1.0)))
    };
    Some(
        div()
            .mt(px(10.))
            .relative()
            .w_full()
            .h(px(6.))
            .rounded(px(999.))
            .bg(hex(0x323237))
            .overflow_hidden()
            .child(fill.rounded(px(999.)).bg(hex(theme::MUTED)))
            .into_any_element(),
    )
}

impl SettingsPage {
    fn download_binary(&self) -> Option<&'static str> {
        let s = self.emulation.setup.as_ref()?;
        if s.system == "retroarch" {
            return Some("retroarch");
        }
        known::known_binary(&s.system).map(|b| b.binary)
    }

    /// The download help opens and asks for the options.
    pub(super) fn setup_show_download(&mut self, cx: &mut Context<Self>) {
        let Some(binary) = self.download_binary() else {
            return;
        };
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.download_help = true;
        let d = &mut s.download;
        d.options = None;
        d.progress.clear();
        d.request += 1;
        let (request, generation) = (d.request, s.generation);
        let weak = cx.entity().downgrade();
        cx.notify();
        ui_thread::spawn(
            "emulator-install-options",
            move || {
                let client = hydra_store::http_client();
                if binary == "retroarch" {
                    retroarch_install::resolve_options(&client)
                } else {
                    install::resolve_options(&client, binary)
                }
            },
            move |options, cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation || s.download.request != request {
                        return;
                    }
                    s.download.options = Some(options);
                    cx.notify();
                });
            },
        );
    }

    /// The install's progress for `id`.
    fn setup_install_progress(
        &mut self,
        generation: u64,
        id: &str,
        progress: InstallProgress,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        if s.generation != generation {
            return;
        }
        let now = Instant::now();
        let percent = install::percent(progress.loaded, progress.total).min(100) as f32 / 100.0;
        let shown = s
            .download
            .progress
            .entry(id.to_string())
            .or_insert_with(|| Shown {
                progress: progress.clone(),
                bar: theme::Tween::new(0.0, 150.0, ease),
                since: now,
            });
        if shown.progress.phase != progress.phase {
            shown.since = now;
        }
        shown.bar.set(percent, now);
        shown.progress = progress;
        cx.notify();
    }

    /// One install at a time; the folder opens when it lands, the install
    /// selected.
    fn setup_install(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        if s.download.installing.is_some() {
            return;
        }
        let Some(option) = s
            .download
            .options
            .as_ref()
            .and_then(|o| o.iter().find(|o| o.id == id))
            .cloned()
        else {
            return;
        };
        s.download.installing = Some(id.clone());
        let generation = s.generation;
        // read on this thread: the app core lives on the UI thread
        let downloads = crate::pages::recompilation::downloads_path();
        let temp = std::env::temp_dir();
        let db = app::db();
        let weak = cx.entity().downgrade();
        let progress_weak = weak.clone();
        let progress_id = id.clone();
        cx.notify();
        ui_thread::spawn(
            "emulator-install",
            move || {
                let client = hydra_store::http_client();
                let on_progress = move |progress| {
                    let (weak, id) = (progress_weak.clone(), progress_id.clone());
                    ui_thread::invoke(move |cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.setup_install_progress(generation, &id, progress, cx)
                        });
                    });
                };
                // the path the folder opens on
                if option.binary == "retroarch" {
                    retroarch_install::install(
                        &db,
                        &client,
                        &option,
                        &downloads,
                        &temp,
                        on_progress,
                    )
                    .map_err(|error| log::error!("Failed to install RetroArch: {error}"))
                    .ok()
                } else {
                    install::install(&client, &option, &downloads, &temp, on_progress)
                        .map_err(|error| {
                            log::error!("Failed to install emulator {}: {error}", option.binary)
                        })
                        .ok()
                        .and_then(|installed| installed.reveal)
                }
            },
            move |reveal, cx| {
                if let Some(path) = &reveal {
                    crate::game::options::reveal(path);
                }
                let _ = weak.update(cx, |page, cx| {
                    if let Some(s) = page.emulation.setup.as_mut()
                        && s.download.installing.as_deref() == Some(id.as_str())
                    {
                        s.download.installing = None;
                    }
                    cx.notify();
                });
            },
        );
    }

    /// "I've installed it": back to the find step with the saved config
    /// (an install may have set it), the executable previewed again.
    pub(super) fn setup_download_ready(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.emulation.setup.as_mut() else {
            return;
        };
        s.download_help = false;
        s.detecting = true;
        let (system, generation) = (s.system.clone(), s.generation);
        let db = app::db();
        let downloads = crate::pages::recompilation::downloads_path();
        let weak = cx.entity().downgrade();
        cx.notify();
        if system == "retroarch" {
            // RetroArch's: the saved executable (an install sets it), else a
            // detected one
            let user_data = hydra_db::paths::native_user_data().unwrap_or_default();
            ui_thread::spawn(
                "retroarch-setup-download-ready",
                move || {
                    let refreshed = retroarch::get_config(&db);
                    let found = refreshed
                        .executable()
                        .is_none()
                        .then(|| retroarch_preview(None, &downloads, &user_data))
                        .flatten();
                    (refreshed, found)
                },
                move |(refreshed, found), cx| {
                    let _ = weak.update(cx, |page, cx| {
                        let Some(s) = page.emulation.setup.as_mut() else {
                            return;
                        };
                        if s.generation != generation {
                            return;
                        }
                        s.detecting = false;
                        if refreshed.executable().is_some() {
                            s.persisted_executable = true;
                        }
                        s.config.executable_path = refreshed.executable_path.clone();
                        s.config.detected_version = refreshed.detected_version.clone();
                        if let Some((path, version)) = found {
                            s.config.executable_path = Some(path);
                            s.config.detected_version = version;
                        }
                        s.retroarch = Some(refreshed);
                        cx.notify();
                    });
                },
            );
            return;
        }
        ui_thread::spawn(
            "emulator-setup-download-ready",
            move || {
                let refreshed = config::get_emulator_config(&db, &system);
                let found =
                    preview_executable(&system, refreshed.executable_path.as_deref(), downloads);
                (refreshed, found)
            },
            move |(refreshed, found), cx| {
                let _ = weak.update(cx, |page, cx| {
                    let Some(s) = page.emulation.setup.as_mut() else {
                        return;
                    };
                    if s.generation != generation {
                        return;
                    }
                    if refreshed.executable_path.is_some() {
                        s.persisted_executable = true;
                    }
                    s.detecting = false;
                    s.config = refreshed;
                    s.config.executable_path = found.as_ref().map(|f| f.0.clone());
                    s.config.detected_version = found.and_then(|f| f.1);
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn setup_download_step(
        &self,
        name: &str,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(s), Some(binary)) = (self.emulation.setup.as_ref(), self.download_binary())
        else {
            return div().into_any_element();
        };
        let d = &s.download;
        if d.animating(now) {
            window.request_animation_frame();
        }
        let n = || [("name", hydra_i18n::Arg::from(name.to_string()))];
        let mut grid: Vec<AnyElement> = Vec::new();

        // loading: the turning sync glyph (setup-spin, 1s linear)
        if d.options.is_none() {
            let turn = (app::now_ms() % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
            grid.push(
                card("setup-install-loading", false)
                    .px(px(20.))
                    .py(px(16.))
                    .gap(px(16.))
                    .child(badge(
                        svg()
                            .path(icon("sync-16"))
                            .size(px(20.))
                            .text_color(hex(theme::MUTED))
                            .with_transformation(gpui::Transformation::rotate(gpui::radians(turn)))
                            .into_any_element(),
                    ))
                    .child(main_text(
                        title(t("setup_install_loading")).into_any_element(),
                        None,
                    ))
                    .into_any_element(),
            );
        }

        let options = d.options.as_deref().unwrap_or_default();
        // the install cards (--split): the action, then the release's version
        for option in options.iter().filter(|o| o.kind != "link") {
            let id = option.id.clone();
            let installing = d.installing.as_deref() == Some(id.as_str());
            let disabled = d.installing.is_some() && !installing;
            let channel: Option<SharedString> = if binary == "retroarch" {
                option.version.as_ref().map(|v| format!("v{v}").into())
            } else {
                match option.channel {
                    Some("release") => Some(t("setup_install_channel_stable")),
                    Some("prerelease") => Some(t("setup_install_channel_prerelease")),
                    _ => None,
                }
            };
            let heading = div()
                .flex()
                .flex_wrap()
                .items_center()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(match &channel {
                    Some(label) => format!("{} · {label}", t("setup_install_with_hydra")),
                    None => t("setup_install_with_hydra").to_string(),
                })
                .when(option.channel != Some("prerelease"), |h| {
                    // __recommended-pill
                    h.child(
                        div()
                            .ml(px(8.))
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(999.))
                            .bg(white(0.1))
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(t("setup_recommended")),
                    )
                });
            let shown = d.progress.get(&id);
            let action_id = id.clone();
            let action = div()
                .id(SharedString::from(format!("setup-install-{id}")))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.))
                .px(px(20.))
                .py(px(16.))
                .when(!disabled, |a| a.cursor_pointer())
                .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                    if !disabled {
                        page.setup_install(action_id.clone(), cx);
                    }
                }))
                .child(badge(glyph(match binary {
                    "dolphin" => "globe",
                    "retroarch" => "download",
                    _ => "brand-github",
                })))
                .child(
                    main_text(
                        heading.into_any_element(),
                        Some(status_text(name, shown.map(|s| &s.progress))),
                    )
                    .children(progress_bar(shown, now)),
                );
            let visit = option
                .html_url
                .clone()
                .filter(|_| binary != "retroarch")
                .map(|url| {
                    let group: SharedString = format!("setup-visit-{id}").into();
                    let [label, ext] =
                        url_and_ext(visit_label(option).into(), group.clone(), false);
                    let tip = if binary == "dolphin" {
                        t("setup_install_open_releases")
                    } else {
                        t("setup_view_on_github")
                    };
                    tooltip::attach(
                        div()
                            .id(group.clone())
                            .group(group.clone())
                            .flex_none()
                            .self_stretch()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(20.))
                            .py(px(16.))
                            .cursor_pointer()
                            .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                            .child(label)
                            .child(ext),
                        group,
                        tip,
                        tooltip::Place::Top,
                    )
                });
            grid.push(
                card(SharedString::from(format!("setup-install-card-{id}")), true)
                    .cursor_default()
                    .child(action)
                    .children(visit)
                    .into_any_element(),
            );
        }

        // the link cards: AUR, Flatpak, the releases page
        let link_card = |id: SharedString,
                         glyph_name: &str,
                         heading: SharedString,
                         description: SharedString,
                         url: Option<String>| {
            let group: SharedString = format!("{id}-group").into();
            let open = url.clone();
            let [label, ext] = url_and_ext(url.unwrap_or_default().into(), group.clone(), true);
            card(id, true)
                .group(group)
                .px(px(20.))
                .py(px(16.))
                .gap(px(16.))
                .on_click(move |_, _, _| {
                    if let Some(url) = &open {
                        crate::services::checkout::open_external(url);
                    }
                })
                .child(badge(glyph(glyph_name)))
                .child(main_text(
                    title(heading).into_any_element(),
                    Some(description),
                ))
                // __download-card-footer
                .child(
                    div()
                        .flex_none()
                        .max_w(gpui::relative(0.45))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(label)
                        .child(ext),
                )
                .into_any_element()
        };
        for option in options.iter().filter(|o| o.kind == "link") {
            let (glyph_name, heading, description) = match option.link_kind {
                Some("aur") => (
                    "brand-arch",
                    t("setup_install_aur_note"),
                    tw("setup_install_aur_desc", &n()),
                ),
                Some("flatpak") => (
                    "brand-flatpak",
                    "Flatpak".into(),
                    tw("setup_download_desc", &n()),
                ),
                _ => (
                    if binary == "retroarch" {
                        "globe"
                    } else {
                        "brand-github"
                    },
                    t("setup_install_open_releases"),
                    tw("setup_download_desc", &n()),
                ),
            };
            grid.push(link_card(
                format!("setup-link-{}", option.id).into(),
                glyph_name,
                heading,
                description,
                option.link_url.clone(),
            ));
        }

        // the PS3 firmware page for RPCS3
        if binary == "rpcs3" {
            grid.push(link_card(
                "setup-firmware-card".into(),
                "globe",
                t("setup_download_firmware_title"),
                t("setup_download_firmware_desc"),
                Some(firmware_page_url(app::i18n().language())),
            ));
        }

        // the divider and the install guide
        if let Some(article) = article_key(binary) {
            grid.push(
                div()
                    .my(px(4.))
                    .w_full()
                    .h(px(1.))
                    .bg(white(0.08))
                    .into_any_element(),
            );
            grid.push(
                card("setup-install-guide", true)
                    .mt(px(4.))
                    .px(px(20.))
                    .py(px(16.))
                    .gap(px(16.))
                    // the help center's article
                    .on_click(move |_, _, _| crate::services::help::open_article(article))
                    .child(badge(glyph("book")))
                    .child(main_text(
                        title(t("setup_install_guide_workwonders")).into_any_element(),
                        Some(tw("setup_install_guide_desc", &n())),
                    ))
                    .into_any_element(),
            );
        }

        let website = official_website(binary);
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(16.))
            // __download-heading: the title and the emulator's icon
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .letter_spacing(px(-0.21))
                    .text_color(hex(theme::MUTED))
                    .child(format!("{} {name}", t("setup_download_word")))
                    .child(
                        img(format!("images/emulators/{binary}.png"))
                            .size(px(28.))
                            .flex_none()
                            .rounded(px(6.))
                            .object_fit(gpui::ObjectFit::Contain),
                    ),
            )
            .child(body_intro(tw("setup_download_intro", &n())))
            // __website-link
            .child(
                div()
                    .id("setup-website")
                    .group("setup-website")
                    .mt(px(-4.))
                    .mb(px(4.))
                    .self_start()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .text_size(px(theme::HINT_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::SUBTLE))
                    .hover(|s| s.text_color(hex(theme::MUTED)))
                    .on_click(move |_, _, _| crate::services::checkout::open_external(website))
                    .child(
                        svg()
                            .path(icon("globe"))
                            .size(px(14.))
                            .text_color(hex(theme::SUBTLE))
                            .group_hover("setup-website", |s| s.text_color(hex(theme::MUTED))),
                    )
                    .child(t("setup_official_website"))
                    .child(
                        svg()
                            .path(icon("link-external-12"))
                            .size(px(12.))
                            .text_color(hex(theme::SUBTLE))
                            .group_hover("setup-website", |s| s.text_color(hex(theme::MUTED))),
                    ),
            )
            // __download-grid
            .child(div().flex_1().flex().flex_col().gap(px(12.)).children(grid))
            .into_any_element()
    }
}
