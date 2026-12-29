//! The hero widget and the cloud save panel (the status icon, the switch,
//! the action buttons, the stats link, the status pill, the snapshot's
//! versions and skeleton), drawn from the state in ui.rs.

use std::time::Instant;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, millis, prelude::*, px, svg,
};
use hydra_cloud_save::model::{CloudSaveState, ConflictResolution};
use hydra_cloud_save::presentation::{
    self, PanelAction, PanelMode, PresentationInput, SyncIcon, Tone,
};

use super::ui::{self, Confirm, MissingMedia, t, t_count, with};
use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

/// A status tone's color.
pub(super) fn tone_color(tone: &str) -> gpui::Rgba {
    match tone {
        "synced" => hex(theme::SUCCESS),
        "outdated" => hex(theme::WARNING),
        "conflict" => hex(theme::ERROR),
        _ => hex(theme::MUTED),
    }
}

/// A status tone's pill: the tone at 0.22.
fn pill_color(tone: &str) -> gpui::Rgba {
    match tone {
        "" | "neutral" => white(0.05),
        _ => theme::with_alpha(tone_color(tone), 0.22),
    }
}

/// The turning circle-notch.
pub(crate) fn spinner(size: f32, color: gpui::Rgba, window: &mut Window) -> AnyElement {
    window.request_animation_frame();
    let turn = (crate::app::now_ms() % 1000) as f32 / 1000.0 * std::f32::consts::TAU;
    svg()
        .path(icon("circle-notch"))
        .size(px(size))
        .flex_none()
        .text_color(color)
        .with_transformation(gpui::Transformation::rotate(gpui::radians(turn)))
        .into_any_element()
}

/// The status icon (22px).
pub(crate) fn status_icon(name: &str, color: gpui::Rgba, window: &mut Window) -> AnyElement {
    if name == "spinner" {
        return spinner(22., color, window);
    }
    let glyph = match name {
        "cloud-slash" => "cloud-slash-fill",
        "cloud-x" => "cloud-x-fill",
        "upload" => "cloud-arrow-up",
        "restore" => "cloud-arrow-down-fill",
        "synced" => "cloud-check",
        "warning" => "cloud-warning-fill",
        _ => "cloud-fill",
    };
    svg()
        .path(icon(glyph))
        .size(px(22.))
        .flex_none()
        .text_color(color)
        .into_any_element()
}

/// The hero's cloud save widget, or None when hidden.
///
/// The trigger is neutral: the status tones don't color it, the label
/// spells the status out, and the icon takes the button's muted color.
pub fn hero_widget(window: &mut Window) -> Option<(SharedString, AnyElement, Option<f32>)> {
    let state = with(|s| s.panel.clone())?;
    if !state.widget_visible {
        return None;
    }
    let o = state.overview.as_ref();
    let widget = presentation::presentation(PresentationInput {
        can_use_cloud_saves: state.can_use_cloud_saves,
        has_executable_path: state.has_executable,
        is_checking: state.has_executable && state.loading && o.is_none(),
        is_syncing: state.syncing,
        has_error: state.has_error,
        has_unconfigured_custom_paths: o.is_some_and(|o| o.unconfigured_custom_path_count > 0),
        state: o.map(|o| o.state),
        progress_stage: ui::progress_stage(&state),
    });
    let progress = (widget.label_key == presentation::SYNCING_LABEL_KEY && state.syncing)
        .then(|| ui::progress_fraction(state.progress.as_ref()));
    Some((
        t(widget.label_key).into(),
        // the hero's button.game-details__cloud-sync-button color
        status_icon(
            widget.icon.as_str(),
            crate::custom_theme::apply::icon_color(
                crate::custom_theme::slot::GAME_DETAILS_CLOUD_SYNC,
            )
            .unwrap_or(hex(theme::MUTED)),
            window,
        ),
        progress,
    ))
}

/// The open page is a custom game without a save location: Hydra has no save
/// rules for it, so the user picks the folder.
pub fn needs_save_folder() -> bool {
    with(|s| {
        s.game.as_ref().is_some_and(|(shop, _)| shop == "custom")
            && s.panel.can_use_cloud_saves
            && s.panel.has_executable
            && s.panel.overview.as_ref().is_some_and(|o| {
                o.custom_path_count == 0
                    && o.unconfigured_custom_path_count == 0
                    && o.active_remote_snapshot.is_none()
            })
    })
    .unwrap_or(false)
}

/// "Choose folder" of a custom game without a save location.
pub fn choose_save_folder_button(
    id: &'static str,
    label: String,
    window: &mut Window,
) -> AnyElement {
    let (adding, busy) =
        with(|s| (s.adding, s.panel.syncing || s.panel.game_running)).unwrap_or_default();
    action_button(
        id,
        Some("ph-folder-open"),
        label.into(),
        None,
        !adding && !busy,
        adding,
        |_, _| super::files::add_location(),
        window,
    )
    .into_any_element()
}

/// The hero widget was clicked.
pub fn widget_clicked() {
    if let Some(a) = ui::actions() {
        a.open_manager();
    }
}

/// The switch: 38x22, the knob sliding (180ms).
fn switch(on: bool, enabled: bool) -> AnyElement {
    switch_with("cloud-switch", on, enabled, move |_, _| {
        ui::toggle_automatic_sync(!on)
    })
}

/// The switch with its own id and click.
pub(crate) fn switch_with(
    id: &'static str,
    on: bool,
    enabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .relative()
        .w(px(38.))
        .h(px(22.))
        .flex_none()
        .rounded(px(11.))
        .border_1()
        .border_color(theme::border())
        .bg(white(0.1))
        .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .when(enabled, |d| {
            d.cursor_pointer()
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .child(
            div()
                .id("cloud-switch-knob")
                .absolute()
                .top(px(2.))
                .left(px(if on { 18. } else { 2. }))
                .size(px(16.))
                .rounded_full()
                .bg(if on { hex(theme::MUTED) } else { white(0.35) })
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(1.), theme::black(0.4)).blur_radius(px(4.)),
                ])
                .transitions(|t| {
                    t.left(
                        millis(180).with_easing(|x| theme::cubic_bezier(0.33, 1.0, 0.68, 1.0, x)),
                    )
                    .bg(millis(180).with_easing(ease))
                }),
        )
        .into_any_element()
}

/// An action button: 40px, the muted background (#dadbe1 on hover).
pub(crate) fn action_button(
    id: impl Into<SharedString>,
    glyph: Option<&'static str>,
    text: SharedString,
    count: Option<String>,
    enabled: bool,
    spinning: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
) -> gpui::Stateful<gpui::Div> {
    let fg = if enabled {
        hex(0x000000)
    } else {
        theme::rgba8(16, 16, 16, 0.3)
    };
    let icon_el = if spinning {
        Some(spinner(20., fg, window))
    } else {
        glyph.map(|g| {
            svg()
                .path(icon(g))
                .size(px(20.))
                .flex_none()
                .text_color(fg)
                .into_any_element()
        })
    };
    div()
        .id(id.into())
        .min_h(px(40.))
        .px(px(17.))
        .rounded(px(8.))
        .bg(hex(theme::MUTED))
        // background and the disabled / pressed opacity ease 0.2s
        .transitions(|t| {
            t.bg(millis(200).with_easing(ease))
                .opacity(millis(200).with_easing(ease))
        })
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(hex(0xdadbe1)))
                .active(|s| s.opacity(theme::ACTIVE_OPACITY))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .children(icon_el)
        .child(
            div()
                .text_size(px(theme::BUTTON_SIZE))
                .text_color(fg)
                .child(text),
        )
        .children(count.filter(|c| !c.is_empty()).map(|c| {
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(theme::black(0.55))
                .child(c)
        }))
}

/// The snapshot's stats link (underlined, the browser on click).
fn stats_link(text: String, count: String, size: String, enabled: bool) -> AnyElement {
    let label = if text.is_empty() {
        format!("{count} · {size}")
    } else {
        text
    };
    div()
        .id("cloud-stats-link")
        .group("cloud-stats-link")
        .flex_none()
        .flex()
        .flex_col()
        .when(!enabled, |d| d.opacity(theme::DISABLED_OPACITY))
        .when(enabled, |d| {
            d.cursor_pointer().on_click(|_, _, _| {
                if let Some(a) = ui::actions() {
                    a.open_file_browser();
                }
            })
        })
        // the text and its underline light up on hover (0.15s)
        .child(
            div()
                .id("cloud-stats-text")
                .text_size(px(theme::BUTTON_SIZE))
                .text_color(hex(theme::SUBTLE))
                .transitions(|t| t.text_color(gpui::millis(150).with_easing(theme::ease)))
                .when(enabled, |d| {
                    d.group_hover("cloud-stats-link", |s| s.text_color(hex(theme::BODY)))
                })
                .child(label),
        )
        .child(
            div()
                .id("cloud-stats-underline")
                .h(px(1.))
                .bg(white(0.35))
                .transitions(|t| t.bg(gpui::millis(150).with_easing(theme::ease)))
                .when(enabled, |d| {
                    d.group_hover("cloud-stats-link", |s| s.bg(hex(theme::BODY)))
                }),
        )
        .into_any_element()
}

/// The status pill: 21px, the tone's tint.
pub(crate) fn pill(text: String, tone: &str) -> AnyElement {
    div()
        .h(px(21.))
        .px(px(9.))
        .flex_none()
        .rounded(px(10.5))
        .border_1()
        .border_color(white(0.04))
        .bg(pill_color(tone))
        .flex()
        .items_center()
        .text_size(px(theme::TINY_SIZE))
        .text_color(hex(theme::MUTED))
        .child(text)
        .into_any_element()
}

/// A snapshot version: the monitor or cloud glyph, the date and the size.
fn version(glyph: &'static str, date: String, size: String) -> AnyElement {
    div()
        .h(px(17.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(
            svg()
                .path(icon(glyph))
                .size(px(14.))
                .text_color(hex(theme::SUBTLE)),
        )
        .when(!date.is_empty(), |d| d.child(date))
        .child("·")
        .child(size)
        .into_any_element()
}

/// The snapshot and switch cards: 12px inside the 1px border.
pub(crate) fn card() -> gpui::Div {
    div()
        .rounded(px(8.))
        .border_1()
        .border_color(white(0.03))
        .bg(white(0.03))
        .p(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
}

/// A setup card: the bordered card with the warning title and its
/// description (the button goes after).
fn setup_copy(title: String, description: String) -> gpui::Div {
    // the snapshot card's 8px gap, not the setup's 12px
    card().border_color(theme::border()).gap(px(8.)).child(
        div()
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
                            .path(icon("ph-warning-circle"))
                            .size(px(18.))
                            .text_color(hex(theme::BODY)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::BODY_SIZE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(theme::BODY))
                            .child(title),
                    ),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(gpui::relative(1.4))
                    .text_color(hex(theme::MUTED))
                    .child(description),
            ),
    )
}

/// The RetroArch / disc emulator setup cards: the copy and one full-width
/// button.
fn setup_card(
    id: &'static str,
    title: String,
    description: String,
    glyph: &'static str,
    label: String,
    on_click: impl Fn() + 'static,
    window: &mut Window,
) -> gpui::Div {
    setup_copy(title, description).child(action_button(
        id,
        Some(glyph),
        label.into(),
        None,
        true,
        false,
        move |_, _| on_click(),
        window,
    ))
}

pub(crate) fn paragraph(text: String, color: gpui::Rgba) -> AnyElement {
    div()
        .w_full()
        .text_center()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(color)
        .child(text)
        .into_any_element()
}

/// The panel: the automatic sync switch, the warnings, then the
/// missing-executable card, the skeleton or the snapshot with its action.
/// `section`: the game options' Hydra Cloud section (the switch shows on
/// until the value is known).
pub fn panel(section: bool, window: &mut Window) -> AnyElement {
    let Some((p, toggle_on, toggle_updating)) =
        with(|s| (s.panel.clone(), s.toggle_on, s.toggle_updating))
    else {
        return div().into_any_element();
    };
    let o = p.overview.as_ref();
    let has_unconfigured = o.is_some_and(|o| o.unconfigured_custom_path_count > 0);
    let state = o.map(|o| o.state);
    let panel_presentation = presentation::presentation(PresentationInput {
        can_use_cloud_saves: true,
        has_executable_path: p.has_executable,
        is_checking: p.loading && o.is_none(),
        is_syncing: p.syncing,
        has_error: p.has_error,
        has_unconfigured_custom_paths: has_unconfigured,
        state,
        progress_stage: ui::progress_stage(&p),
    });
    let snapshot_mode = presentation::snapshot_panel_mode(o, p.loading, p.syncing, p.has_error);
    let base_mode = presentation::panel_mode(
        p.has_executable,
        p.emulator_config_status,
        snapshot_mode,
        p.syncing,
        p.retroarch_status,
    );
    // the disc card replaces the rest once the disc emulator is set up
    let identity_blocked = presentation::should_show_disc_identity_card(
        p.disc_provider.is_some(),
        p.disc_status.as_ref().map(|d| d.status),
        p.disc_identity_error,
        p.syncing,
    ) && p.has_executable
        && p.emulator_config_status == Some("ready");
    let mode = if identity_blocked {
        PanelMode::DiscIdentity
    } else {
        base_mode
    };
    let retroarch_needs_config = p.retroarch_status.is_some_and(|s| s != "ready");
    let content = mode == PanelMode::Content;

    // the switch
    let switch_on = if section && p.automatic_sync.is_none() {
        true
    } else {
        toggle_on
    };
    let switch_enabled = !toggle_updating
        && p.has_executable
        && !(retroarch_needs_config && !switch_on)
        && (section || p.automatic_sync.is_some());
    let toggle_title = crate::app::tr_with(
        "game_details.cloud_save_v2_toggle_title",
        &[(
            "status",
            crate::app::tr(if switch_on {
                "game_details.cloud_save_v2_toggle_enabled"
            } else {
                "game_details.cloud_save_v2_toggle_disabled"
            })
            .to_string()
            .into(),
        )],
    );
    let mut column = div().flex().flex_col().gap(px(16.)).child(
        card().child(
            div()
                .flex()
                .items_center()
                .gap(px(24.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(theme::BODY_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(hex(theme::BODY))
                                .child(toggle_title),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::MUTED))
                                .child(t("cloud_save_v2_toggle_description")),
                        ),
                )
                .child(switch(switch_on, switch_enabled)),
        ),
    );
    // the warnings
    if p.launch_conflict_warning && state == Some(CloudSaveState::Conflict) {
        column = column.child(paragraph(
            t("cloud_save_v2_resolve_before_launch"),
            hex(theme::ERROR),
        ));
    }
    if p.game_running {
        column = column.child(paragraph(
            t("cloud_save_v2_close_game_before_manual_sync"),
            hex(theme::WARNING),
        ));
    }
    if let Some(key) = p.error_key.as_deref() {
        column = column.child(paragraph(t(key), hex(theme::ERROR)));
    }
    if content && has_unconfigured && !p.has_error {
        column = column.child(paragraph(
            t("cloud_save_v2_unconfigured_custom_path_description"),
            hex(theme::ERROR),
        ));
    }
    if let Some(key) = presentation::partial_description_key(o).filter(|_| content && !p.has_error)
    {
        column = column.child(paragraph(t(key), hex(theme::WARNING)));
    }
    if content && !p.has_error && presentation::save_files_missing(o) {
        column = column.child(paragraph(
            t("cloud_save_v2_save_files_missing_description"),
            hex(theme::MUTED),
        ));
    }
    match mode {
        PanelMode::MissingExecutable => {
            let (title, description, button) = match p.missing_media {
                MissingMedia::Disc => (
                    "disc_required_title",
                    "disc_required_description",
                    "select_disc",
                ),
                MissingMedia::Rom => (
                    "rom_required_title",
                    "rom_required_description",
                    "select_rom",
                ),
                MissingMedia::Executable => (
                    "executable_required_title",
                    "executable_required_description",
                    "select_executable",
                ),
            };
            column = column.child(
                card()
                    .border_color(theme::border())
                    .child(
                        div()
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
                                            .path(icon("ph-warning-circle"))
                                            .size(px(18.))
                                            .text_color(hex(theme::BODY)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(theme::BODY_SIZE))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::BODY))
                                            .child(t(&format!("cloud_save_v2_{title}"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .line_height(gpui::relative(1.4))
                                    .text_color(hex(theme::MUTED))
                                    .child(t(&format!("cloud_save_v2_{description}"))),
                            ),
                    )
                    .child(action_button(
                        "cloud-select-executable",
                        Some("ph-folder-open"),
                        t(&format!("cloud_save_v2_{button}")).into(),
                        None,
                        true,
                        false,
                        |_, _| {
                            if let Some(a) = ui::actions() {
                                a.select_executable();
                            }
                        },
                        window,
                    )),
            );
        }
        PanelMode::EmulatorConfig => {
            // a disc-based emulator whose save location needs a warning
            let status = p.emulator_config_status;
            let error = status == Some("error");
            if let (Some(provider), Some(warning_key)) = (
                p.disc_provider,
                presentation::emulator_config_warning_key(p.disc_provider, status),
            ) {
                column = column.child(setup_card(
                    "cloud-emulator-config",
                    t(&presentation::emulator_config_key(
                        provider,
                        "required_title",
                    )),
                    t(&warning_key),
                    if error {
                        "ph-arrow-clockwise"
                    } else {
                        "ph-folder-open"
                    },
                    if error {
                        t("cloud_save_v2_check_again")
                    } else {
                        t(&presentation::emulator_config_key(
                            provider,
                            "open_settings",
                        ))
                    },
                    move || {
                        if error {
                            super::emulator::retry(super::emulator::Retry::EmulatorConfig)
                        } else {
                            super::emulator::open_emulator_settings(provider)
                        }
                    },
                    window,
                ));
            }
        }
        PanelMode::RetroArchConfig => {
            let status = p.retroarch_status.unwrap_or_default();
            let error = status == "error";
            column = column.child(setup_card(
                "cloud-retroarch-config",
                t("cloud_save_v2_retroarch_config_required_title"),
                t(match status {
                    "invalid" => "cloud_save_v2_retroarch_config_invalid",
                    "error" => "cloud_save_v2_retroarch_config_error",
                    _ => "cloud_save_v2_retroarch_config_missing",
                }),
                if error {
                    "ph-arrow-clockwise"
                } else {
                    "ph-folder-open"
                },
                t(if error {
                    "cloud_save_v2_check_again"
                } else {
                    "cloud_save_v2_retroarch_config_open_settings"
                }),
                move || {
                    if error {
                        super::emulator::retry(super::emulator::Retry::RetroArch)
                    } else {
                        super::emulator::open_retroarch_settings()
                    }
                },
                window,
            ));
        }
        // a disc-based emulator's disc identity
        PanelMode::DiscIdentity if p.disc_provider.is_some() => {
            let provider = p.disc_provider.unwrap_or_default();
            let disc = p.disc_status.clone();
            let status = disc.as_ref().map(|d| d.status).unwrap_or("unverified");
            let description = if p.disc_identity_error {
                t(&presentation::disc_identity_key(provider, "remote"))
            } else {
                ui::t_with(
                    &presentation::disc_identity_key(provider, status),
                    &[
                        (
                            "path",
                            disc.as_ref()
                                .and_then(|d| d.path.clone())
                                .unwrap_or_default()
                                .into(),
                        ),
                        (
                            "titleId",
                            disc.as_ref()
                                .and_then(|d| d.title_id.clone())
                                .unwrap_or_default()
                                .into(),
                        ),
                    ],
                )
            };
            let catalogue = status == "catalogue-unavailable";
            let mut identity = setup_copy(
                t(&presentation::disc_identity_key(provider, "title")),
                description,
            );
            if !p.disc_identity_error {
                identity = identity.child(action_button(
                    "cloud-disc-identity",
                    Some("ph-folder-open"),
                    if catalogue {
                        t("cloud_save_v2_check_again")
                    } else {
                        t(&presentation::disc_identity_key(provider, "edit_discs"))
                    }
                    .into(),
                    None,
                    true,
                    false,
                    move |_, _| {
                        if catalogue {
                            super::emulator::retry(super::emulator::Retry::DiscIdentity)
                        } else if let Some(a) = ui::actions() {
                            a.select_executable();
                        }
                    },
                    window,
                ));
            }
            column = column.child(identity);
        }
        PanelMode::Skeleton => {
            let started = Instant::now();
            let sk = |w: Option<f32>, h: f32, r: f32| {
                // the skeleton's highlight #2a2a2a
                crate::components::skeleton::skeleton(w, h, r, started, hex(0x2a2a2a).into())
                    .into_any_element()
            };
            // the header row is 25px with the bar 6px and the pill 3px down, the
            // metadata row (2px under) 17px and the action area (16px under) 43px,
            // their bars 3px down
            column = column.child(
                card()
                    .child(
                        div()
                            .h(px(25.))
                            .flex()
                            .justify_between()
                            .child(div().pt(px(6.)).child(sk(Some(120.), 16., 4.)))
                            .child(div().pt(px(3.)).child(sk(Some(82.), 22., 11.))),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .h(px(17.))
                            .flex()
                            .justify_between()
                            .child(div().pt(px(3.)).child(sk(Some(112.), 14., 4.)))
                            .child(div().pt(px(3.)).child(sk(Some(128.), 14., 4.))),
                    )
                    .child(
                        div()
                            .mt(px(16.))
                            .h(px(43.))
                            .pt(px(3.))
                            .child(sk(None, 40., 4.)),
                    ),
            );
        }
        PanelMode::Content => {
            let active = o.and_then(|o| o.active_remote_snapshot.as_ref());
            let conflict = state == Some(CloudSaveState::Conflict);
            let mut snapshot_card = card();
            let mut has_snapshot = false;
            if let Some(snapshot) = active {
                has_snapshot = true;
                let tone = match panel_presentation.tone {
                    Tone::Neutral => "",
                    tone => tone.as_str(),
                };
                snapshot_card = snapshot_card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(t("cloud_save_v2_active_snapshot")),
                            )
                            .child(pill(t(panel_presentation.label_key), tone)),
                    )
                    .child(
                        div()
                            .pt(px(2.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .map(|d| {
                                if conflict {
                                    let local_date = o
                                        .and_then(|o| {
                                            o.local_snapshot_summary.updated_at.as_deref()
                                        })
                                        .map(ui::date_time)
                                        .unwrap_or_default();
                                    let local_size = o
                                        .map(|o| {
                                            ui::bytes(o.local_snapshot_summary.total_size_bytes)
                                        })
                                        .unwrap_or_default();
                                    d.child(
                                        div()
                                            .flex_1()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(version("ph-monitor", local_date, local_size))
                                            .child(version(
                                                "ph-cloud",
                                                ui::date_time(&snapshot.updated_at),
                                                ui::bytes(snapshot.total_size_bytes),
                                            )),
                                    )
                                } else {
                                    d.child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::SMALL_SIZE))
                                            .text_color(hex(theme::SUBTLE))
                                            .child(ui::date_time(&snapshot.updated_at)),
                                    )
                                }
                            })
                            .child(stats_link(
                                if conflict {
                                    t("cloud_save_v2_view_conflicts")
                                } else {
                                    String::new()
                                },
                                t_count("cloud_save_v2_file_count", snapshot.file_count, &[]),
                                ui::bytes(snapshot.total_size_bytes),
                                !(p.loading || p.syncing),
                            )),
                    );
            } else if needs_save_folder() {
                has_snapshot = true;
                snapshot_card = snapshot_card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(t("cloud_save_v2_cloud_saves")),
                            )
                            .child(pill(t("cloud_save_v2_not_created"), "")),
                    )
                    .child(
                        div()
                            .pt(px(2.))
                            .text_size(px(theme::SMALL_SIZE))
                            .line_height(gpui::relative(1.4))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("custom_game_cloud_folder_description")),
                    );
            } else if presentation::should_show_empty_snapshot(o) {
                has_snapshot = true;
                snapshot_card = snapshot_card
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(theme::BODY_SIZE))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(hex(theme::BODY))
                                    .child(t("cloud_save_v2_cloud_saves")),
                            )
                            .child(pill(t("cloud_save_v2_not_created"), "")),
                    )
                    .child(
                        div()
                            .pt(px(2.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(t("cloud_save_v2_no_cloud_saves_description")),
                            )
                            .child(stats_link(
                                t("cloud_save_v2_manage_save_locations"),
                                String::new(),
                                String::new(),
                                !(p.loading || p.syncing),
                            )),
                    );
            }
            // the action area
            let actions = if needs_save_folder() && !p.syncing {
                choose_save_folder_button(
                    "cloud-choose-save-folder",
                    t("custom_game_choose_save_folder"),
                    window,
                )
            } else if p.syncing {
                let operation = presentation::operation_presentation(
                    p.progress.as_ref(),
                    presentation::SYNCING_LABEL_KEY,
                );
                let count = ui::operation_count(&operation);
                action_button(
                    "cloud-action-syncing",
                    None,
                    t(&operation.label_key).into(),
                    (!count.is_empty()).then(|| format!("· {count}")),
                    false,
                    true,
                    |_, _| {},
                    window,
                )
                .into_any_element()
            } else {
                let action = ui::current_action(&p);
                let enabled = match action {
                    PanelAction::Details => !p.loading,
                    _ => !(p.loading || p.game_running),
                };
                match action {
                    PanelAction::Conflict => div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            action_button(
                                "cloud-keep-local",
                                Some("ph-cloud-arrow-up"),
                                t("cloud_save_v2_keep_local").into(),
                                None,
                                enabled,
                                false,
                                |_, _| resolve(ConflictResolution::KeepLocal),
                                window,
                            )
                            .flex_1(),
                        )
                        .child(
                            action_button(
                                "cloud-keep-remote",
                                Some("ph-cloud-arrow-down"),
                                t("cloud_save_v2_keep_remote").into(),
                                None,
                                enabled,
                                false,
                                |_, _| resolve(ConflictResolution::KeepRemote),
                                window,
                            )
                            .flex_1(),
                        )
                        .into_any_element(),
                    PanelAction::None => div().into_any_element(),
                    action => {
                        let glyph = match action {
                            PanelAction::Sync { icon, .. } => match icon {
                                SyncIcon::Upload => "ph-cloud-arrow-up",
                                SyncIcon::Restore => "ph-cloud-arrow-down",
                                SyncIcon::Cloud => "ph-cloud",
                            },
                            PanelAction::Details | PanelAction::ConfirmLocation => "ph-folder-open",
                            PanelAction::Verify => "ph-arrow-clockwise",
                            _ => "ph-cloud",
                        };
                        action_button(
                            "cloud-action",
                            Some(glyph),
                            action.label_key().map(t).unwrap_or_default().into(),
                            None,
                            enabled,
                            false,
                            |_, _| action_clicked(),
                            window,
                        )
                        .into_any_element()
                    }
                }
            };
            column = column.child(
                snapshot_card.child(
                    div()
                        .when(has_snapshot, |d| d.pt(px(16.)))
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(actions),
                ),
            );
        }
        _ => {}
    }
    column.into_any_element()
}

/// The panel's main button.
fn action_clicked() {
    let Some(a) = ui::actions() else { return };
    let action = with(|s| ui::current_action(&s.panel)).unwrap_or(PanelAction::None);
    match action {
        PanelAction::Details => a.open_file_browser(),
        PanelAction::Sync { .. } | PanelAction::ConfirmLocation | PanelAction::Verify => a.sync(),
        PanelAction::Conflict | PanelAction::None => {}
    }
}

/// Keep local / Use cloud: the confirmation first.
fn resolve(resolution: ConflictResolution) {
    ui::open_confirm(Confirm::Conflict(resolution));
    if let Some(a) = ui::actions() {
        a.request_conflict_resolution(resolution);
    }
}
