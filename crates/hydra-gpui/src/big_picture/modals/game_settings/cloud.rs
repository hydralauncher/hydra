//! The game settings modal's Hydra Cloud tab and the panel it shows: the
//! automatic-sync toggle card, the notices, the snapshot card and its
//! primary action.
//!
//! Data: the main window's cloud save UI state
//! (`cloud_save::ui::panel_state`), which the game page's cloud save
//! controller fills (or `HYDRA_CLOUD_SAVE_MOCK`). The presentation helpers
//! are `hydra_cloud_save::presentation`'s, shared with the main window.
//!
//! Safety: the toggle (automatic sync), Sync / Check again (the cloud save
//! operation) and the conflict choices write to the user's account; tests
//! never press them.
//!
//! Animations: the spinner (0.9s linear turn), the shell Button's own.
//! Also here: the conflict confirmation, the emulator destinations list,
//! the RetroArch and disc emulator (RPCS3) settings openers, and the game
//! hero's cloud save modal ([`HeroModal`], the same panel through
//! [`Host::Hero`], whose primary action takes the focus when it appears).
//! The custom path approval and RetroArch battery modals are
//! `cloud_modals`'.

use gpui::{
    AnyElement, App, Context, ElementTransform, FontWeight, IntoElement, ParentElement, Rgba,
    SharedString, Styled, Window, div, prelude::*, px,
};

use crate::big_picture::app::BigPicture;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_cloud_save::model::CloudSaveState;
use hydra_cloud_save::presentation::{self as present, PanelAction, PanelMode, SyncIcon, Tone};

use super::{Access, Flow, settings_section_with, update};
use crate::app::{tr, tr_with};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

const GENERAL_REGION_ID: &str = "big-picture-cloud-save-general";
/// The toggle, the tab's primary control.
pub(super) const TOGGLE_BUTTON_ID: &str = "big-picture-cloud-save-toggle";
const PRIMARY_ACTION_ID: &str = "big-picture-cloud-save-primary-action";
const KEEP_LOCAL_ID: &str = "big-picture-cloud-save-keep-local";
const USE_CLOUD_ID: &str = "big-picture-cloud-save-use-cloud";

/// The panel's own state: the toggle's optimistic value while the request
/// runs, and whether it runs.
#[derive(Default)]
pub(in crate::big_picture) struct CloudState {
    toggle: Option<bool>,
    updating: bool,
    /// The choice the confirmation asks about.
    conflict: Option<hydra_cloud_save::model::ConflictResolution>,
    conflict_motion: crate::big_picture::components::modal::ModalMotion,
}

/// Where the panel is drawn: the game settings modal's Hydra Cloud tab or
/// the game hero's cloud save modal ([`HeroModal`], the game page's).
#[derive(Clone, Copy)]
pub(in crate::big_picture) enum Host {
    Settings(Access),
    Hero,
}

impl Host {
    /// Runs `f` on this host's panel state, then redraws.
    fn update(self, cx: &mut App, f: impl FnOnce(&mut CloudState)) {
        match self {
            Host::Settings(access) => update(access, cx, |m, _| f(&mut m.cloud)),
            Host::Hero => {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        f(&mut root.pages.game.cloud_modal.cloud);
                        cx.notify();
                    });
                }
            }
        }
    }

    /// The panel's host closes (the settings modal, or the hero's modal).
    fn close(self, cx: &mut App) {
        match self {
            Host::Settings(access) => update(access, cx, |m, cx| m.close(cx)),
            Host::Hero => HeroModal::update(cx, |m, _| m.close()),
        }
    }

    /// Select the executable: the settings modal's Launch tab; from the
    /// hero's modal, it closes and the game page opens its game settings
    /// modal.
    fn select_executable(self, cx: &mut App) {
        match self {
            Host::Settings(access) => update(access, cx, |m, _| m.active = super::TabId::Launch),
            Host::Hero => {
                HeroModal::update(cx, |m, _| m.close());
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        root.pages.game.open_settings_modal_for_cloud(cx);
                        cx.notify();
                    });
                }
            }
        }
    }
}

/// The cloud save modal on the game page (the hero's cloud button): the
/// panel in a 768px modal.
#[derive(Default)]
pub(in crate::big_picture) struct HeroModal {
    motion: crate::big_picture::components::modal::ModalMotion,
    pub(in crate::big_picture) cloud: CloudState,
}

const HERO_MODAL_LAYER_ID: &str = "big-picture-cloud-save-modal";

impl HeroModal {
    fn update(cx: &mut App, f: impl FnOnce(&mut HeroModal, &mut Context<BigPicture>)) {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                f(&mut root.pages.game.cloud_modal, cx);
                cx.notify();
            });
        }
    }

    /// Opens the modal; without Hydra Cloud (signed out, or no
    /// subscription) the error toast instead.
    pub(in crate::big_picture) fn open(&mut self, cx: &mut Context<BigPicture>) {
        let signed_in = crate::app::user_details().is_some_and(|u| u.is_object());
        let subscribed = crate::services::library_sync::has_active_subscription();
        if !(signed_in && subscribed) {
            let (title, message) = if signed_in {
                (
                    "cloud_save_v2_subscription_required_title",
                    "cloud_save_v2_subscription_required_description",
                )
            } else {
                (
                    "cloud_save_v2_sign_in_required_title",
                    "cloud_save_v2_sign_in_required_description",
                )
            };
            crate::big_picture::components::toast::show_error(
                t(title).to_string(),
                hydra_bp_data::toast::ToastOptions {
                    message: Some(t(message).to_string()),
                    ..Default::default()
                },
                cx,
            );
            return;
        }
        // not opened from a launch conflict
        crate::cloud_save::ui::set_launch_conflict_warning(false);
        self.motion.set_visible(true, std::time::Instant::now());
    }

    /// `?openCloudSaveConflict=1` (a launch blocked by a conflict sends the
    /// game page there): opens the modal with the launch conflict warning,
    /// with no subscription check.
    pub(in crate::big_picture) fn open_from_launch_conflict(&mut self) {
        crate::cloud_save::ui::set_launch_conflict_warning(true);
        self.motion.set_visible(true, std::time::Instant::now());
    }

    /// Closes the modal.
    fn close(&mut self) {
        crate::cloud_save::ui::set_launch_conflict_warning(false);
        self.motion.set_visible(false, std::time::Instant::now());
    }

    /// The modal and its conflict confirmation: portals into the modal
    /// layer.
    pub(in crate::big_picture) fn render(&mut self, window: &mut Window) {
        use crate::big_picture::components::modal::{Modal, ModalStyle};
        let p = crate::cloud_save::ui::panel_state();
        let (_, binding) = crate::cloud_save::destinations::bp_destinations();
        // the backdrop and B close it, not while syncing or binding
        let busy = p.syncing || binding;
        let viewport_w = f32::from(window.viewport_size().width);
        let modal = Modal {
            layer_id: HERO_MODAL_LAYER_ID.into(),
            title: t("cloud_save_v2_modal_title"),
            description: Some(t("cloud_save_v2_modal_description")),
            initial_focus_id: Some(TOGGLE_BUTTON_ID.into()),
            on_close: Handler::new(|_, cx| HeroModal::update(cx, |m, _| m.close())),
            close_on_backdrop: !busy,
            close_on_b: !busy,
            busy,
            // width: min(768px, the window's less 96px)
            style: ModalStyle {
                width: 768f32.min(viewport_w - 96.),
                ..ModalStyle::default()
            },
            cover_image: None,
        };
        let cloud = &mut self.cloud;
        if let Some(element) = modal.render(&self.motion, window, |window| {
            cloud.panel(Host::Hero, window)
        }) {
            crate::big_picture::components::modal::layer_portal(element);
        }
        self.cloud.render_conflict(Host::Hero, window);
    }
}

impl CloudState {
    /// The conflict confirmation: a `ConfirmationModal` over the settings
    /// (tests only open it: confirming writes the user's save).
    pub(in crate::big_picture) fn render_conflict(&mut self, host: Host, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        use hydra_cloud_save::model::ConflictResolution;
        if !self.conflict_motion.mounted(std::time::Instant::now()) {
            return;
        }
        // the copy follows the last choice while it plays its exit
        let keep_local = self.conflict != Some(ConflictResolution::KeepRemote);
        let resolving = crate::cloud_save::ui::panel_state().syncing;
        let modal = ConfirmationModal {
            layer_id: "big-picture-cloud-save-conflict".into(),
            title: t(if keep_local {
                "cloud_save_v2_confirm_local_title"
            } else {
                "cloud_save_v2_confirm_remote_title"
            }),
            description: t(if keep_local {
                "cloud_save_v2_confirm_local_description"
            } else {
                "cloud_save_v2_confirm_remote_description"
            }),
            confirm_label: t(if keep_local {
                "cloud_save_v2_keep_local"
            } else {
                "cloud_save_v2_keep_remote"
            }),
            cancel_label: "Cancel".into(),
            on_close: Handler::new(move |_, cx| {
                host.update(cx, |c| c.close_conflict());
            }),
            // confirm: the cloud save operation with the chosen resolution
            on_confirm: Handler::new(move |_, cx| {
                host.update(cx, |c| {
                    if let Some(resolution) = c.conflict {
                        crate::cloud_save::page::run_operation(Some(resolution));
                    }
                    c.close_conflict();
                });
            }),
            loading: resolving,
            danger: false,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.conflict_motion, window);
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }

    fn open_conflict(&mut self, resolution: hydra_cloud_save::model::ConflictResolution) {
        self.conflict = Some(resolution);
        self.conflict_motion
            .set_visible(true, std::time::Instant::now());
    }

    fn close_conflict(&mut self) {
        self.conflict_motion
            .set_visible(false, std::time::Instant::now());
    }
}

/// Big Picture's error key: the main window's, and also hidden for a disc
/// emulator's game whose disc isn't "ready" (a "missing" one too, which
/// the main window still shows the error under) or whose overview failed
/// on another game's save.
fn big_picture_error_key(p: &crate::cloud_save::ui::PanelState) -> Option<&str> {
    let disc_blocked = p.disc_provider.is_some()
        && (p.disc_identity_error || p.disc_status.as_ref().is_some_and(|d| d.status != "ready"));
    p.error_key.as_deref().filter(|_| !disc_blocked)
}

fn t(key: &str) -> SharedString {
    exact(&tr(&format!("game_details.{key}")))
}

/// An ISO date as a local date and time.
fn date_time(iso: &str) -> String {
    let language = crate::app::i18n().language().to_string();
    hydra_bp_data::helpers::date::parse_iso(iso)
        .map(|ms| hydra_bp_data::format::format_date_time(&language, ms as i64))
        .unwrap_or_default()
}

/// The spinner (26px, 0.9s linear turn).
fn spinner(size: f32, color: Rgba, window: &mut Window) -> AnyElement {
    window.request_animation_frame();
    let turn = ((crate::big_picture::motion::clock_ms() % 900.) / 900.) as f32;
    div()
        .flex_none()
        .size(px(size))
        .transform(ElementTransform::rotate_degrees(turn * 360.))
        .child(icon("spinner", size, color))
        .into_any_element()
}

/// The panel's text at `size`, `line-height: normal`.
fn text(size: f32, color: Rgba, weight: FontWeight, content: SharedString) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(theme::normal_line_height(size))
        .font_weight(weight)
        .text_color(color)
        .child(content)
}

/// The toggle card's and the snapshot card's box.
fn card() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(4.)))
        .p(px(theme::spacing(5.)))
        .border_1()
        .border_color(theme::white(0.12))
        .rounded(px(theme::spacing(3.)))
        .bg(theme::secondary())
}

/// A notice: a warning or an error.
fn notice(kind: &str, content: SharedString) -> AnyElement {
    let warning = kind == "warning";
    div()
        .flex()
        .items_center()
        .gap(px(theme::spacing(2.)))
        .p(px(theme::spacing(3.)))
        .rounded(px(theme::spacing(2.)))
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .map(|d| match kind {
            "warning" => d
                .text_color(gpui::rgb(0xffd43b))
                .border_1()
                .border_color(theme::rgba8(255, 212, 59, 0.45))
                .bg(theme::rgba8(255, 184, 0, 0.12)),
            "error" => d.text_color(gpui::rgb(0xff6b7a)).bg(theme::white(0.06)),
            _ => d.bg(theme::white(0.06)),
        })
        .when(warning, |d| {
            d.child(icon("warning-circle-fill", 20., gpui::rgb(0xffd43b)))
        })
        .child(content)
        .into_any_element()
}

impl CloudState {
    /// The Hydra Cloud tab: the panel in a settings section.
    pub(super) fn render(
        &mut self,
        access: Access,
        width: f32,
        top: f32,
        window: &mut Window,
    ) -> AnyElement {
        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        let panel = self.panel(Host::Settings(access), window);
        let section = settings_section_with(
            tr("game_details.cloud_save_v2_modal_title"),
            tr("game_details.cloud_save_v2_modal_description"),
            width,
            &mut flow,
            0.,
            panel,
            false,
            window,
        );
        // padding 24px, scrolls vertically
        div()
            .id("game-cloud-v2-settings-tab")
            .relative()
            .w_full()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(theme::spacing(6.)))
            .child(section)
            .into_any_element()
    }

    /// The panel, in either host.
    pub(in crate::big_picture) fn panel(&mut self, host: Host, window: &mut Window) -> AnyElement {
        let p = crate::cloud_save::ui::panel_state();
        // the toggle follows the overview once it isn't updating
        if !self.updating {
            self.toggle = None;
        }
        let overview = p.overview.as_ref();
        let automatic = self
            .toggle
            .unwrap_or_else(|| overview.is_some_and(|o| o.is_automatic_sync_enabled));
        let disc_provider = p.disc_provider;
        let requires_disc = disc_provider.is_some();
        let requires_rom = p.missing_media == crate::cloud_save::ui::MissingMedia::Rom;
        let is_loading = p.loading;
        let is_syncing = p.syncing;
        let has_error = p.has_error;
        let has_exec = p.has_executable;
        let panel_mode = present::panel_mode(
            has_exec,
            p.emulator_config_status,
            present::SnapshotPanelMode::Content,
            is_syncing,
            p.retroarch_status,
        );
        let emulator_config_warning_key =
            present::emulator_config_warning_key(disc_provider, p.emulator_config_status);
        let disc_status = p.disc_status.as_ref().map(|d| d.status);
        // the disc card's emulator, once it is set up
        let identity_provider = disc_provider.filter(|_| {
            present::should_show_disc_identity_card(
                requires_disc,
                disc_status,
                p.disc_identity_error,
                is_syncing,
            ) && has_exec
                && p.emulator_config_status == Some("ready")
        });
        let identity_blocked = identity_provider.is_some();
        let setup_blocked = panel_mode != PanelMode::Content;
        let unconfigured = overview.is_some_and(|o| o.unconfigured_custom_path_count > 0);
        let partial_key = present::partial_description_key(overview);
        let show_empty = present::should_show_empty_snapshot(overview);
        let state = overview.map(|o| o.state);
        let presentation = present::presentation(present::PresentationInput {
            can_use_cloud_saves: true,
            has_executable_path: has_exec,
            is_checking: is_loading && overview.is_none(),
            is_syncing,
            has_error,
            has_unconfigured_custom_paths: unconfigured,
            state,
            progress_stage: p.progress.as_ref().map(|p| p.stage),
        });
        let derived =
            present::panel_action(state, overview.map(|o| o.suggested_action), unconfigured);
        // the primary action, and the error's "Check again"
        let action: Option<(SharedString, &'static str)> = if has_error && !is_syncing {
            Some((t("cloud_save_v2_check_again"), "arrow-clockwise"))
        } else {
            match derived {
                PanelAction::Conflict | PanelAction::None => None,
                PanelAction::Details | PanelAction::Verify => {
                    Some((t("cloud_save_v2_check_again"), "arrow-clockwise"))
                }
                PanelAction::ConfirmLocation => {
                    Some((t("cloud_save_v2_confirm_location"), "folder-open"))
                }
                PanelAction::Sync { label_key, icon } => Some((
                    t(label_key),
                    match icon {
                        SyncIcon::Upload => "cloud-arrow-up",
                        SyncIcon::Restore => "cloud-arrow-down",
                        SyncIcon::Cloud => "cloud",
                    },
                )),
            }
        };
        let busy = is_loading || p.game_running;
        let secondary = theme::text_secondary();

        let toggle_title = exact(&tr_with(
            "game_details.cloud_save_v2_toggle_title",
            &[(
                "status",
                tr(if automatic {
                    "game_details.cloud_save_v2_toggle_enabled"
                } else {
                    "game_details.cloud_save_v2_toggle_disabled"
                })
                .to_string()
                .into(),
            )],
        ));
        let toggle_disabled = self.updating
            || is_syncing
            || !has_exec
            || (setup_blocked && !automatic)
            || p.automatic_sync.is_none() && overview.is_none();

        let panel = Group::vertical(GENERAL_REGION_ID).scope(|| {
            // the toggle card
            let mut toggle = Button::new(TOGGLE_BUTTON_ID, "")
                .variant(Variant::Secondary)
                .size(Size::Icon)
                .icon(
                    if automatic {
                        "toggle-right-fill"
                    } else {
                        "toggle-left"
                    },
                    30.,
                )
                .disabled(toggle_disabled)
                .on_click(Handler::new(move |_, cx| {
                    let next = !automatic;
                    host.update(cx, move |c| {
                        c.toggle = Some(next);
                        c.updating = true;
                    });
                    crate::cloud_save::page::set_automatic(
                        next,
                        Box::new(move |result| {
                            let failed = result.is_err();
                            crate::ui_thread::invoke(move |cx| {
                                host.update(cx, move |c| {
                                    c.updating = false;
                                    if failed {
                                        c.toggle = Some(!next);
                                    }
                                });
                            });
                        }),
                    );
                }));
            toggle.label = None;
            let toggle_card = card()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(2.)))
                        .child(text(14., theme::text(), FontWeight::BOLD, toggle_title))
                        .child(text(
                            14.4,
                            secondary,
                            FontWeight::NORMAL,
                            t("cloud_save_v2_toggle_description"),
                        )),
                )
                .child(toggle.render(window));

            let mut notices: Vec<AnyElement> = Vec::new();
            if p.launch_conflict_warning && state == Some(CloudSaveState::Conflict) {
                notices.push(notice("warning", t("cloud_save_v2_resolve_before_launch")));
            }
            if p.game_running {
                notices.push(notice("", t("cloud_save_v2_close_game_before_manual_sync")));
            }
            if let Some(key) = big_picture_error_key(&p) {
                notices.push(notice("error", t(key)));
            }
            if unconfigured && !has_error && !setup_blocked {
                notices.push(notice(
                    "error",
                    t("cloud_save_v2_unconfigured_custom_path_description"),
                ));
            }
            if let Some(key) = partial_key.filter(|_| !has_error && !setup_blocked) {
                notices.push(notice("warning", t(key)));
            }

            // the snapshot card: its copy, then its action
            // the label next to the turning spinner is drawn grayscale
            let placeholder = |window: &mut Window| {
                div()
                    .grayscale_text()
                    .flex()
                    .min_h(px(80.))
                    .items_center()
                    .justify_center()
                    .gap(px(theme::spacing(2.)))
                    .text_color(secondary)
                    .child(spinner(26., secondary, window))
                    .child(text(
                        14.,
                        secondary,
                        FontWeight::NORMAL,
                        t("cloud_save_v2_checking"),
                    ))
                    .into_any_element()
            };
            let warning_copy = |title: SharedString, body: SharedString| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(2.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(theme::spacing(2.)))
                            .text_size(px(14.))
                            .line_height(theme::normal_line_height(14.))
                            .font_weight(FontWeight::BOLD)
                            .child(icon("warning-circle", 20., theme::text()))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(secondary)
                            .text_size(px(14.4))
                            .line_height(px(14.4 * 1.4))
                            .child(body),
                    )
                    .into_any_element()
            };
            let copy: AnyElement = match panel_mode {
                PanelMode::Skeleton => placeholder(window),
                PanelMode::EmulatorConfig => warning_copy(
                    t(&present::emulator_config_key(
                        disc_provider.unwrap_or_default(),
                        "required_title",
                    )),
                    t(emulator_config_warning_key.as_deref().unwrap_or_default()),
                ),
                PanelMode::RetroArchConfig => warning_copy(
                    t("cloud_save_v2_retroarch_config_required_title"),
                    t(match p.retroarch_status {
                        Some("invalid") => "cloud_save_v2_retroarch_config_invalid",
                        Some("error") => "cloud_save_v2_retroarch_config_error",
                        _ => "cloud_save_v2_retroarch_config_missing",
                    }),
                ),
                PanelMode::MissingExecutable => warning_copy(
                    t(if requires_disc {
                        "cloud_save_v2_disc_required_title"
                    } else if requires_rom {
                        "cloud_save_v2_rom_required_title"
                    } else {
                        "cloud_save_v2_executable_required_title"
                    }),
                    t(if requires_disc {
                        "cloud_save_v2_disc_required_description"
                    } else if requires_rom {
                        "cloud_save_v2_rom_required_description"
                    } else {
                        "cloud_save_v2_executable_required_description"
                    }),
                ),
                _ if identity_blocked => {
                    let provider = identity_provider.unwrap_or_default();
                    let disc = p.disc_status.as_ref();
                    let field = |value: Option<&String>| value.cloned().unwrap_or_default().into();
                    warning_copy(
                        t(&present::disc_identity_key(provider, "title")),
                        exact(&tr_with(
                            &format!(
                                "game_details.{}",
                                if p.disc_identity_error {
                                    present::disc_identity_key(provider, "remote")
                                } else {
                                    present::disc_identity_key(
                                        provider,
                                        disc_status.unwrap_or("unverified"),
                                    )
                                }
                            ),
                            &[
                                ("path", field(disc.and_then(|d| d.path.as_ref()))),
                                ("titleId", field(disc.and_then(|d| d.title_id.as_ref()))),
                            ],
                        )),
                    )
                }
                _ => match overview.and_then(|o| o.active_remote_snapshot.as_ref()) {
                    Some(snapshot) => {
                        let o = overview.expect("snapshot");
                        let tone = match presentation.tone {
                            Tone::Synced => {
                                Some((theme::rgba8(67, 212, 141, 0.22), gpui::rgb(0x7aefb5)))
                            }
                            Tone::Outdated => {
                                Some((theme::rgba8(255, 212, 59, 0.18), gpui::rgb(0xffe066)))
                            }
                            Tone::Conflict => {
                                Some((theme::rgba8(255, 107, 122, 0.2), gpui::rgb(0xff8d99)))
                            }
                            _ => None,
                        };
                        let version = |glyph: &'static str, at: Option<&str>, size: u64| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(theme::spacing(1.5)))
                                .child(icon(glyph, 16., secondary))
                                .children(at.map(date_time))
                                .child("\u{00b7}")
                                .child(crate::data::format_bytes(size as f64))
                        };
                        let when: AnyElement = if o.state == CloudSaveState::Conflict {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(theme::spacing(1.5)))
                                .child(version(
                                    "monitor",
                                    o.local_snapshot_summary.updated_at.as_deref(),
                                    o.local_snapshot_summary.total_size_bytes,
                                ))
                                .child(version(
                                    "cloud",
                                    Some(&snapshot.updated_at),
                                    snapshot.total_size_bytes,
                                ))
                                .into_any_element()
                        } else {
                            div()
                                .child(date_time(&snapshot.updated_at))
                                .into_any_element()
                        };
                        // a plural key (`_one` / `_other`)
                        let count = exact(&crate::app::tr_count(
                            "game_details.cloud_save_v2_file_count",
                            snapshot.file_count as f64,
                            &[],
                        ));
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(4.)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(theme::spacing(4.)))
                                    .child(text(
                                        14.,
                                        theme::text(),
                                        FontWeight::BOLD,
                                        t("cloud_save_v2_active_snapshot"),
                                    ))
                                    .child(pill(t(presentation.label_key), tone)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(theme::spacing(4.)))
                                    .text_color(secondary)
                                    .text_size(px(14.4))
                                    .line_height(theme::normal_line_height(14.4))
                                    .child(when)
                                    .child(format!(
                                        "{count} \u{00b7} {}",
                                        crate::data::format_bytes(snapshot.total_size_bytes as f64)
                                    )),
                            )
                            .into_any_element()
                    }
                    None if show_empty => div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(4.)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(theme::spacing(4.)))
                                .child(text(
                                    14.,
                                    theme::text(),
                                    FontWeight::BOLD,
                                    t("cloud_save_v2_cloud_saves"),
                                ))
                                .child(pill(t("cloud_save_v2_not_created"), None)),
                        )
                        .child(text(
                            14.4,
                            secondary,
                            FontWeight::NORMAL,
                            t("cloud_save_v2_no_cloud_saves_description"),
                        ))
                        .into_any_element(),
                    None => placeholder(window),
                },
            };
            // in the hero's modal the primary action takes the focus when
            // it appears, not in the settings tab
            let steal = matches!(host, Host::Hero);
            // the icon sizes: inline status 22px, cloud action 24px
            let primary = |label: SharedString, glyph: &'static str| {
                Button::new(PRIMARY_ACTION_ID, label)
                    .variant(Variant::Primary)
                    .icon(glyph, 22.)
                    .full_width()
                    .steal_focus_on_appear(steal)
            };
            let sync = Handler::new(|_, _| crate::cloud_save::page::run_operation(None));
            // another game's save has no action: the card ends at its copy
            let mut no_action = false;
            let action_el: AnyElement = match panel_mode {
                PanelMode::Skeleton => Button::new(PRIMARY_ACTION_ID, t("cloud_save_v2_checking"))
                    .variant(Variant::Primary)
                    .loading(true)
                    .disabled(true)
                    .full_width()
                    .render(window),
                PanelMode::EmulatorConfig | PanelMode::RetroArchConfig => {
                    let emulator = panel_mode == PanelMode::EmulatorConfig;
                    let status = if emulator {
                        p.emulator_config_status
                    } else {
                        p.retroarch_status
                    };
                    let error = status == Some("error");
                    // on an error: check again (and refresh the overview);
                    // else close the modal, open the emulator's settings
                    // section
                    let run = Handler::new(move |_, cx| {
                        use crate::cloud_save::emulator::{Retry, retry};
                        if error {
                            retry(if emulator {
                                Retry::EmulatorConfig
                            } else {
                                Retry::RetroArch
                            });
                            if !emulator {
                                crate::cloud_save::page::refresh();
                            }
                        } else {
                            host.close(cx);
                            let url = if emulator {
                                disc_provider.and_then(present::emulator_config_settings_url)
                            } else {
                                Some(
                                    "/settings?tab=emulation&system=retroarch&section=emulator"
                                        .to_string(),
                                )
                            };
                            if let Some(url) = url {
                                crate::big_picture::navigate(&url, cx);
                            }
                        }
                    });
                    primary(
                        if error {
                            t("cloud_save_v2_check_again")
                        } else if emulator {
                            t(&present::emulator_config_key(
                                disc_provider.unwrap_or_default(),
                                "open_settings",
                            ))
                        } else {
                            t("cloud_save_v2_retroarch_config_open_settings")
                        },
                        if error {
                            "arrow-clockwise"
                        } else {
                            "folder-open"
                        },
                    )
                    .on_click(run)
                    .render(window)
                }
                PanelMode::MissingExecutable => primary(
                    t(if requires_disc {
                        "cloud_save_v2_select_disc"
                    } else if requires_rom {
                        "cloud_save_v2_select_rom"
                    } else {
                        "cloud_save_v2_select_executable"
                    }),
                    "folder-open",
                )
                // select the executable: the Launch tab's executable field
                // (from the hero's modal: the game settings modal)
                .on_click(Handler::new(move |_, cx| host.select_executable(cx)))
                .render(window),
                _ if identity_blocked => {
                    if p.disc_identity_error {
                        no_action = true;
                        div().into_any_element()
                    } else {
                        let catalogue = disc_status == Some("catalogue-unavailable");
                        primary(
                            if catalogue {
                                t("cloud_save_v2_check_again")
                            } else {
                                t(&present::disc_identity_key(
                                    identity_provider.unwrap_or_default(),
                                    "edit_discs",
                                ))
                            },
                            "folder-open",
                        )
                        // check the disc again (the disc status and the
                        // overview), else select the executable
                        .on_click(Handler::new(move |_, cx| {
                            if catalogue {
                                crate::cloud_save::emulator::retry(
                                    crate::cloud_save::emulator::Retry::DiscIdentity,
                                );
                            } else {
                                host.select_executable(cx);
                            }
                        }))
                        .render(window)
                    }
                }
                _ if is_syncing => {
                    let label = match &p.progress {
                        Some(progress) => t(&format!(
                            "cloud_save_v2_progress_{}",
                            progress.stage.as_str()
                        )),
                        None => t("cloud_save_v2_syncing"),
                    };
                    Button::new(PRIMARY_ACTION_ID, label)
                        .variant(Variant::Primary)
                        .loading(true)
                        .disabled(true)
                        .full_width()
                        .render(window)
                }
                _ => match action {
                    Some((label, glyph)) => Button::new(PRIMARY_ACTION_ID, label)
                        .variant(Variant::Primary)
                        .icon(glyph, 24.)
                        .full_width()
                        .steal_focus_on_appear(steal)
                        .disabled(busy)
                        .on_click(sync)
                        .render(window),
                    None if derived == PanelAction::Conflict => {
                        Group::horizontal("big-picture-cloud-save-actions")
                            .generated()
                            .scope(|| {
                                // a conflict choice opens the confirmation
                                use hydra_cloud_save::model::ConflictResolution;
                                let ask = |resolution: ConflictResolution| {
                                    Handler::new(move |_, cx| {
                                        host.update(cx, |c| c.open_conflict(resolution))
                                    })
                                };
                                let keep =
                                    Button::new(KEEP_LOCAL_ID, t("cloud_save_v2_keep_local"))
                                        .variant(Variant::Primary)
                                        .icon("cloud-arrow-up", 24.)
                                        .fill()
                                        .steal_focus_on_appear(steal)
                                        .disabled(busy)
                                        .on_click(ask(ConflictResolution::KeepLocal))
                                        .navigation_overrides(FocusOverrides::new().with(
                                            FocusDirection::Right,
                                            FocusOverrideTarget::item(USE_CLOUD_ID),
                                        ));
                                let remote =
                                    Button::new(USE_CLOUD_ID, t("cloud_save_v2_keep_remote"))
                                        .variant(Variant::Primary)
                                        .icon("cloud-arrow-down", 24.)
                                        .fill()
                                        .disabled(busy)
                                        .on_click(ask(ConflictResolution::KeepRemote))
                                        .navigation_overrides(FocusOverrides::new().with(
                                            FocusDirection::Left,
                                            FocusOverrideTarget::item(KEEP_LOCAL_ID),
                                        ));
                                div()
                                    .flex()
                                    .w_full()
                                    .gap(px(theme::spacing(3.)))
                                    .child(keep.render(window))
                                    .child(remote.render(window))
                                    .into_any_element()
                            })
                    }
                    None => div()
                        .flex()
                        .min_h(px(80.))
                        .items_center()
                        .justify_center()
                        .gap(px(theme::spacing(2.)))
                        .text_color(secondary)
                        .child(icon("cloud-check", 22., secondary))
                        .child(text(
                            14.,
                            secondary,
                            FontWeight::NORMAL,
                            t("cloud_save_v2_synced"),
                        ))
                        .into_any_element(),
                },
            };
            let snapshot = card().child(copy).when(!no_action, |c| c.child(action_el));
            // the emulator destinations (the file details'
            // `emulatorDestinations`): "Saves: <hint>", unavailable, Select
            // (the folder picker, then a sync) or Remove
            let (destinations, binding) = crate::cloud_save::destinations::bp_destinations();
            let destinations_card = (!setup_blocked && !destinations.is_empty()).then(|| {
                let rows = Group::vertical("big-picture-cloud-save-destinations").scope(|| {
                    let mut rows = div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(2.)))
                        .child(nav::elements::region_probe(
                            "big-picture-cloud-save-destinations",
                        ));
                    for (index, destination) in destinations.iter().enumerate() {
                        let unavailable = destination.status == "unavailable";
                        let selected = destination.selected_path.is_some();
                        let label = format!(
                            "{}: {}",
                            t(if destination.kind == "state" {
                                "cloud_save_v2_emulator_destination_states"
                            } else {
                                "cloud_save_v2_emulator_destination_saves"
                            }),
                            destination
                                .path_hint
                                .clone()
                                .unwrap_or_else(|| destination.raw_path.clone())
                        );
                        let picked = destination.clone();
                        let run = Handler::new(move |_, _| {
                            if picked.selected_path.is_some() {
                                crate::cloud_save::destinations::bp_remove(
                                    picked.raw_path.clone(),
                                    picked.kind.clone(),
                                );
                            } else {
                                crate::cloud_save::destinations::bp_select(picked.clone());
                            }
                        });
                        let button = Button::new(
                            format!("big-picture-cloud-save-destination-{index}"),
                            t(if selected {
                                "remove"
                            } else {
                                "cloud_save_v2_emulator_destination_select"
                            }),
                        )
                        .variant(Variant::Secondary)
                        .disabled(
                            binding || is_syncing || p.game_running || (unavailable && !selected),
                        )
                        .on_click(run);
                        rows = rows.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(theme::spacing(2.)))
                                .child(text(14.4, secondary, FontWeight::NORMAL, label.into()))
                                .when(unavailable, |d| {
                                    d.child(text(
                                        14.4,
                                        secondary,
                                        FontWeight::NORMAL,
                                        t("cloud_save_v2_emulator_destination_unavailable"),
                                    ))
                                })
                                .child(button.render(window)),
                        );
                    }
                    rows
                });
                card()
                    .child(text(
                        14.,
                        theme::text(),
                        FontWeight::BOLD,
                        t("cloud_save_v2_emulator_destinations_title"),
                    ))
                    .child(rows)
            });
            div()
                .relative()
                .flex()
                .flex_col()
                // 16px apart
                .gap(px(theme::spacing(4.)))
                .w_full()
                // the text is drawn grayscale in both hosts
                .grayscale_text()
                .child(nav::elements::region_probe(GENERAL_REGION_ID))
                .child(toggle_card)
                .children(notices)
                .children(destinations_card)
                .child(snapshot)
                .into_any_element()
        });
        panel
    }
}

/// A status pill (synced, outdated or conflict).
fn pill(label: SharedString, tone: Option<(Rgba, Rgba)>) -> AnyElement {
    let (bg, color) = match tone {
        Some((bg, color)) => (bg, color),
        None => (theme::white(0.12), theme::text()),
    };
    div()
        .px(px(theme::spacing(2.5)))
        .py(px(theme::spacing(1.25)))
        .rounded_full()
        .bg(bg)
        .text_color(color)
        .text_size(px(12.48))
        .line_height(theme::normal_line_height(12.48))
        .font_weight(FontWeight::BOLD)
        .child(label)
        .into_any_element()
}
