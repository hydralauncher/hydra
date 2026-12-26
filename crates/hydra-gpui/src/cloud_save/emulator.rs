//! The emulator pieces of the game page's cloud saves: RetroArch's
//! executable status, a disc-based emulator's (RPCS3's, shadPS4's) save
//! location and disc identity, through the game's provider (the panel's
//! setup cards), and the battery pickers a RetroArch battery conflict
//! opens (`openCloudSaveBatteryConflict` from the launch gate, or a sync
//! that hit one).

use std::cell::RefCell;
use std::time::Instant;

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_cloud_save::model::GameId;
use hydra_emulators::cloud_save_retroarch::bindings::BatteryCandidate;
use hydra_emulators::cloud_save_retroarch::{self as retroarch_saves, LegacyBatteryCandidate};
use serde_json::Value;

use super::page::{self, spawn, with};
use super::ui::{self as cloud_save_ui, Layer, t, t_with};
use crate::components::modal::{ModalSpec, modal_frame};
use crate::components::{ButtonTheme, button};

/// The settings page on RetroArch's emulator section.
const RETROARCH_CONFIG_SETTINGS_URL: &str =
    "/settings?tab=emulation&system=retroarch&section=emulator";

#[derive(Clone)]
enum Picker {
    Local(Vec<BatteryCandidate>),
    Legacy(Vec<LegacyBatteryCandidate>),
}

#[derive(Default)]
struct State {
    picker: Option<Picker>,
    /// Bumped per check so a late answer to an older one is dropped.
    retroarch_check: u64,
    emulator_config_check: u64,
    disc_check: u64,
    /// The discs the last disc check saw.
    discs: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The open game, its emulator, its disc-based emulator, and whether the
/// emulator and the cloud saves can be checked.
struct Current {
    game: GameId,
    provider: Option<&'static str>,
    disc_provider: Option<&'static str>,
    can_check_emulator: bool,
    can_check: bool,
}

fn current() -> Option<Current> {
    with(|c| {
        let s = &c.state;
        Some(Current {
            game: s.game.clone()?,
            provider: s.provider,
            disc_provider: s.disc_provider(),
            // eligible for cloud saves v2, with access to them
            can_check_emulator: s.eligible && s.access == "open",
            can_check: s.can_check(),
        })
    })
}

/// The game record changed (or the page opened): start the checks the
/// emulator needs, drop the ones it doesn't.
pub(super) fn on_game_state(record: Option<&Value>) {
    let Some(Current {
        provider,
        disc_provider,
        can_check_emulator,
        can_check,
        ..
    }) = current()
    else {
        state(|s| *s = State::default());
        return;
    };
    let (retroarch, emulator_config) = with(|c| {
        if provider != Some("retroarch") || !can_check_emulator {
            c.state.retroarch_status = None;
        }
        if disc_provider.is_none() || !can_check_emulator {
            c.state.emulator_config = None;
        }
        if disc_provider.is_none() || !can_check {
            c.state.disc_status = None;
        }
        (
            provider == Some("retroarch") && c.state.retroarch_status.is_none(),
            disc_provider.is_some() && c.state.emulator_config.is_none(),
        )
    });
    if can_check_emulator && retroarch {
        check_retroarch();
    }
    if can_check_emulator && emulator_config {
        check_emulator_config();
    }
    let discs = record
        .and_then(|r| r.get("discs"))
        .map(|d| d.to_string())
        .unwrap_or_default();
    let changed = state(|s| {
        let changed = s.discs.as_deref() != Some(discs.as_str());
        s.discs = Some(discs);
        changed
    });
    if disc_provider.is_some() && can_check && (changed || with(|c| c.state.disc_status.is_none()))
    {
        refresh_disc_status();
    }
}

/// The modal opened: every check runs again.
pub(super) fn recheck() {
    let Some(current) = current() else {
        return;
    };
    if !current.can_check_emulator {
        return;
    }
    if current.provider == Some("retroarch") {
        check_retroarch();
    } else if current.disc_provider.is_some() {
        check_emulator_config();
        refresh_disc_status();
    }
}

/// RetroArch's executable status.
pub(super) fn check_retroarch() {
    let Some(Current { game, .. }) = current() else {
        return;
    };
    let id = state(|s| {
        s.retroarch_check += 1;
        s.retroarch_check
    });
    with(|c| c.state.retroarch_status = Some("checking"));
    page::render();
    let db = crate::app::db();
    spawn(
        &game,
        move || {
            let config = hydra_emulators::retroarch::get_config(&db);
            match config.executable() {
                None => "missing",
                Some(path) if std::path::Path::new(path).exists() => "ready",
                Some(_) => "invalid",
            }
        },
        move |status: &'static str| {
            if state(|s| s.retroarch_check) != id {
                return;
            }
            with(|c| c.state.retroarch_status = Some(status));
            page::render();
            if status == "ready" {
                page::refresh();
            }
        },
    );
}

/// The disc-based emulator's save location (RPCS3's config root, shadPS4's
/// data folder; "error" when the check fails).
pub(super) fn check_emulator_config() {
    let Some(Current {
        game,
        disc_provider: Some(provider),
        ..
    }) = current()
    else {
        return;
    };
    let id = state(|s| {
        s.emulator_config_check += 1;
        s.emulator_config_check
    });
    with(|c| c.state.emulator_config = Some("checking"));
    page::render();
    spawn(
        &game,
        move || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::pages::settings::emulator_detail::dev_save_location(
                    hydra_cloud_save::emulator_disc_identity::save_location_status(provider),
                )
                .map(|status| status.status)
            }))
            .ok()
            .flatten()
            .unwrap_or("error")
        },
        move |status: &'static str| {
            if state(|s| s.emulator_config_check) != id {
                return;
            }
            with(|c| c.state.emulator_config = Some(status));
            page::render();
        },
    );
}

/// The disc identity status (`catalogue-unavailable` when it fails).
pub(super) fn refresh_disc_status() {
    let Some(Current {
        game,
        disc_provider,
        can_check,
        ..
    }) = current()
    else {
        return;
    };
    if disc_provider.is_none() || !can_check {
        return;
    }
    let Some(record) = page::game_record(&game) else {
        return;
    };
    let id = state(|s| {
        s.disc_check += 1;
        s.disc_check
    });
    spawn(
        &game,
        move || {
            hydra_cloud_save::emulator_disc_identity::disc_identity_status(&record).unwrap_or_else(
                || {
                    hydra_cloud_save::emulator_disc_identity::DiscIdentityStatus::new(
                        "catalogue-unavailable",
                    )
                },
            )
        },
        move |status| {
            if state(|s| s.disc_check) != id {
                return;
            }
            with(|c| c.state.disc_status = Some(status));
            page::render();
        },
    );
}

fn open_settings_url(url: String) {
    cloud_save_ui::close_all_modals_now();
    crate::ui_thread::invoke(move |cx| crate::shell::navigate(url, cx));
}

/// RetroArch's setup card button: the settings on RetroArch.
pub(super) fn open_retroarch_settings() {
    open_settings_url(RETROARCH_CONFIG_SETTINGS_URL.into());
}

/// The disc-based emulator's setup card button: the settings on that
/// emulator.
pub(super) fn open_emulator_settings(provider: &str) {
    if let Some(url) = hydra_cloud_save::presentation::emulator_config_settings_url(provider) {
        open_settings_url(url);
    }
}

/// What a setup card's "Check again" checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retry {
    /// RetroArch's executable.
    RetroArch,
    /// The disc-based emulator's save location.
    EmulatorConfig,
    /// The disc status and the overview.
    DiscIdentity,
}

/// The setup cards' "Check again".
pub(crate) fn retry(what: Retry) {
    match what {
        Retry::RetroArch => check_retroarch(),
        Retry::EmulatorConfig => check_emulator_config(),
        Retry::DiscIdentity => {
            refresh_disc_status();
            page::refresh();
        }
    }
}

/// The emulator part of the known sync errors: RetroArch's executable
/// errors check it again, a battery conflict opens its picker.
pub(super) fn show_known_error(message: &str) -> bool {
    let Some(Current { game, provider, .. }) = current() else {
        return false;
    };
    if provider != Some("retroarch") {
        return false;
    }
    if message.contains("cloud_save_retroarch_not_configured")
        || message.contains("cloud_save_retroarch_executable_missing")
    {
        check_retroarch();
        return true;
    }
    let local = message.contains("cloud_save_retroarch_battery_local_conflict");
    let legacy = message.contains("cloud_save_retroarch_legacy_battery_conflict");
    if !local && !legacy {
        return false;
    }
    let Some(ctx) = page::ctx() else { return true };
    let worker_game = game.clone();
    spawn(
        &game,
        move || {
            if local {
                retroarch_saves::local_battery_candidates_for(&ctx, &worker_game).map(Picker::Local)
            } else {
                retroarch_saves::legacy_battery_candidates(&ctx, &worker_game).map(Picker::Legacy)
            }
        },
        |result| {
            let picker = result.ok().filter(|p| match p {
                Picker::Local(c) => !c.is_empty(),
                Picker::Legacy(c) => !c.is_empty(),
            });
            match picker {
                Some(picker) => {
                    state(|s| s.picker = Some(picker));
                    cloud_save_ui::open_layer(Layer::Battery);
                }
                None => with(|c| c.state.sync_error = true),
            }
            page::render();
        },
    );
    true
}

/// `openCloudSaveBatteryConflict=local|legacy`: the modal opens on the
/// picker (Big Picture shows the picker alone).
pub fn open_battery_conflict(kind: Option<&str>) {
    let error = match kind {
        Some("local") => "cloud_save_retroarch_battery_local_conflict",
        Some("legacy") => "cloud_save_retroarch_legacy_battery_conflict",
        _ => return,
    };
    if with(|c| c.state.provider) != Some("retroarch") {
        return;
    }
    if !crate::big_picture::is_open() {
        cloud_save_ui::open_panel_modal(false);
    }
    recheck();
    show_known_error(error);
}

/// The picker's close.
pub(super) fn picker_closed() {
    cloud_save_ui::close_layer(Layer::Battery);
}

fn picked(
    select: impl FnOnce(&hydra_cloud_save::Ctx, &GameId) -> Result<(), hydra_cloud_save::Error>
    + Send
    + 'static,
) {
    let Some(game) = with(|c| c.state.game.clone()) else {
        return;
    };
    let Some(ctx) = page::ctx() else { return };
    let worker_game = game.clone();
    spawn(
        &game,
        move || select(&ctx, &worker_game),
        |result| match result {
            Ok(()) => {
                picker_closed();
                page::run_operation(None);
            }
            Err(error) => {
                log::error!("[Cloud Save] Battery selection failed: {error}");
                with(|c| c.state.sync_error = true);
                page::render();
            }
        },
    );
}

/// The picker's choices: an element id, the label and what picking it runs.
fn choices(picker: &Picker) -> Vec<(String, String, std::rc::Rc<dyn Fn()>)> {
    let mut out: Vec<(String, String, std::rc::Rc<dyn Fn()>)> = Vec::new();
    match picker {
        Picker::Local(candidates) => {
            for candidate in candidates {
                let (rom, signature) = (candidate.rom_path.clone(), candidate.signature.clone());
                out.push((
                    format!(
                        "cloud-battery-{}:{}",
                        candidate.rom_path, candidate.signature
                    ),
                    candidate.rom_path.clone(),
                    std::rc::Rc::new(move || {
                        let (rom, signature) = (rom.clone(), signature.clone());
                        picked(move |ctx, game| {
                            retroarch_saves::select_local_battery_for(ctx, game, &rom, &signature)
                        })
                    }),
                ));
            }
        }
        Picker::Legacy(candidates) => {
            for (index, candidate) in candidates.iter().enumerate() {
                let first = candidate.files.first().cloned();
                let shown = candidate
                    .files
                    .iter()
                    .find(|f| f.relative_path == "battery.srm")
                    .or(first.as_ref());
                let date = first
                    .as_ref()
                    .map(|f| crate::emulation_saves::format_date(Some(&f.last_modified_at)))
                    .unwrap_or_default();
                let hash: String = shown
                    .map(|f| f.hash.chars().take(8).collect())
                    .unwrap_or_default();
                let label = t_with(
                    "cloud_save_v2_legacy_battery_candidate",
                    &[
                        ("index", (index as i64 + 1).into()),
                        ("date", date.into()),
                        ("hash", hash.into()),
                    ],
                );
                let raw = candidate.raw_path.clone();
                out.push((
                    format!("cloud-legacy-battery-{}", candidate.raw_path),
                    label,
                    std::rc::Rc::new(move || {
                        let raw = raw.clone();
                        picked(move |ctx, game| {
                            retroarch_saves::select_legacy_battery(ctx, game, &raw)
                        })
                    }),
                ));
            }
        }
    }
    out
}

/// Big Picture's battery modal: while the picker is open, whether it is
/// the legacy one, the choices (label, pick) and whether the buttons wait.
pub(crate) fn bp_battery() -> Option<(bool, Vec<(String, std::rc::Rc<dyn Fn()>)>, bool)> {
    cloud_save_ui::layer_anim(Layer::Battery).filter(|anim| !anim.closing)?;
    let picker = state(|s| s.picker.clone())?;
    let busy = with(|c| c.state.is_game_running || c.state.syncing);
    let legacy = matches!(picker, Picker::Legacy(_));
    let list = choices(&picker)
        .into_iter()
        .map(|(_, label, pick)| (label, pick))
        .collect();
    Some((legacy, list, busy))
}

/// Big Picture's battery modal closed.
pub(crate) fn bp_battery_close() {
    picker_closed();
}

/// The local / legacy battery picker (a Modal over the cloud save modal).
pub(super) fn render_picker(now: Instant, window: &mut Window) -> Option<AnyElement> {
    let anim = cloud_save_ui::layer_anim(Layer::Battery)?;
    let picker = state(|s| s.picker.clone())?;
    let busy = with(|c| c.state.is_game_running || c.state.syncing);
    let (title, description) = match picker {
        Picker::Local(_) => (
            "cloud_save_v2_local_battery_conflict_title",
            "cloud_save_v2_local_battery_conflict_description",
        ),
        Picker::Legacy(_) => (
            "cloud_save_v2_legacy_battery_conflict_title",
            "cloud_save_v2_legacy_battery_conflict_description",
        ),
    };
    // two equal columns, 8px apart; a long ROM path wraps inside its button
    // (centered, the button grows past its 40px) and the row's buttons
    // stretch to the same height
    let choice = |id: String, label: String, on_pick: Box<dyn Fn()>| {
        div().flex_1().min_w_0().flex().flex_col().child(
            button(gpui::ElementId::Name(id.into()), ButtonTheme::Primary)
                .child(
                    div()
                        .min_w_0()
                        .text_center()
                        .text_size(px(crate::theme::BUTTON_SIZE))
                        .text_color(crate::components::Button::foreground(
                            ButtonTheme::Primary,
                            busy,
                        ))
                        .child(label),
                )
                .disabled(busy)
                .on_click(move |_, _, _| on_pick())
                .w_full()
                .min_w_0()
                .flex_1(),
        )
    };
    let cells: Vec<gpui::Div> = choices(&picker)
        .into_iter()
        .map(|(id, label, pick)| choice(id, label, Box::new(move || pick())))
        .collect();
    let mut grid = div().flex().flex_col().gap(px(8.));
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        let mut row = div().flex().gap(px(8.)).child(first);
        row = match cells.next() {
            Some(second) => row.child(second),
            None => row.child(div().flex_1()),
        };
        grid = grid.child(row);
    }
    let _ = window;
    Some(modal_frame(
        "cloud-battery-modal",
        ModalSpec {
            title: t(title).into(),
            description: Some(t(description).into()),
            large: false,
            no_padding: false,
            count: None,
        },
        &anim,
        now,
        grid.into_any_element(),
        |_, _| picker_closed(),
    ))
}

/// `HYDRA_CLOUD_SAVE_MOCK_OPEN=battery-local|battery-legacy`: made-up
/// candidates (picking one only logs: the mock has no game).
pub(super) fn open_mock_picker(legacy: bool) {
    use hydra_emulators::cloud_save_retroarch::LegacyBatteryFile;
    let picker = if legacy {
        let file = |hash: &str, at: &str| LegacyBatteryFile {
            relative_path: "battery.srm".into(),
            hash: hash.repeat(8),
            last_modified_at: at.into(),
        };
        Picker::Legacy(vec![
            LegacyBatteryCandidate {
                raw_path: "<emulator>/retroarch/gba/0123ABCD".into(),
                files: vec![file("3fa1", "2026-10-02T18:20:00.000Z")],
            },
            LegacyBatteryCandidate {
                raw_path: "<emulator>/retroarch/gba/89EF4567".into(),
                files: vec![file("b07c", "2026-11-09T09:05:00.000Z")],
            },
        ])
    } else {
        let candidate = |rom: &str, signature: &str| BatteryCandidate {
            rom_path: rom.into(),
            files: Vec::new(),
            signature: signature.into(),
        };
        Picker::Local(vec![
            candidate("D:/ROMs/GBA/Pokemon - Emerald Version (USA).gba", "a"),
            candidate(
                "D:/ROMs/Game Boy Advance/No-Intro/Pokemon - Emerald Version (USA, Europe) (Rev 1).gba",
                "b",
            ),
        ])
    };
    state(|s| s.picker = Some(picker));
    cloud_save_ui::open_layer(Layer::Battery);
}
