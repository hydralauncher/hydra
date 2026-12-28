//! The game settings' Download and Danger Zone tabs: "Open download
//! options" (the download modal over the settings), and Remove from
//! Library, Reset achievements, Remove game files (the Hydra download's
//! folder, or Steam's uninstall) behind the shared confirmation.
//!
//! Every danger action is an account write or deletes files: wired to the
//! real services, confirmed by the user only; tests open the confirmations
//! and close them. Not here yet (TODO(core)): the published / local
//! screenshot deletions, the confirmation's source-archive checkbox.

use std::time::Instant;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use hydra_bp_data::toast::ToastOptions;
use hydra_core::library::LibraryGame;
use hydra_core::screenshots::my_game::{self as shots_logic, Deletion};
use serde_json::Value;

use super::{Access, Flow, settings_section, update};
use crate::app::{tr, tr_with};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::modal::ModalMotion;
use crate::big_picture::components::toast;
use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

pub const DOWNLOADS_PRIMARY_CONTROL_ID: &str = "game-downloads-settings-primary-control";
pub const DANGER_PRIMARY_CONTROL_ID: &str = "game-danger-zone-primary-control";

#[derive(Clone, Debug, PartialEq)]
enum Action {
    RemoveFromLibrary,
    ResetAchievements,
    /// The target picked when the button was pressed.
    RemoveFiles(Target),
}

/// What Remove game files removes.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    /// The member whose download folder goes (shop, object id, title).
    Hydra(String, String, String),
    /// Steam's uninstall (app id, title).
    Steam(String, String),
}

pub struct DangerState {
    pending: Option<Action>,
    loading: bool,
    motion: ModalMotion,
    /// The Hydra download kept its archive (read when Remove game files is
    /// pressed).
    has_archive: bool,
    /// Delete the source archive too; reset with each pending action.
    delete_archive: bool,
    /// The screenshot deletions: the one asked about, its confirmation's
    /// motion, and the button to leave once it is spent.
    shots_pending: Option<Deletion>,
    shots_motion: ModalMotion,
    shots_last: Option<Deletion>,
    shots_returning: Option<Deletion>,
}

impl Default for DangerState {
    fn default() -> Self {
        DangerState {
            pending: None,
            loading: false,
            motion: ModalMotion::new(),
            has_archive: false,
            delete_archive: false,
            shots_pending: None,
            shots_motion: ModalMotion::new(),
            shots_last: None,
            shots_returning: None,
        }
    }
}

/// A screenshot deletion button's focus id.
fn shots_focus_id(deletion: Deletion) -> String {
    let name = match deletion {
        Deletion::All => "all",
        Deletion::Published => "published",
        Deletion::Local => "local",
    };
    format!("game-danger-zone-my-screenshots-{name}")
}

fn redraw_root(cx: &mut gpui::App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// What Remove game files removes, over the game's library group: the
/// member with a download folder, else
/// (no member downloaded) the Steam import whose executable is in its Steam
/// install.
fn remove_files_target(game: &LibraryGame) -> Option<Target> {
    let library = crate::big_picture::library::with_store(|s| s.download_library().to_vec());
    let members = hydra_bp_data::library::find_library_game_presentation(
        &library,
        game.shop(),
        game.object_id(),
        &[],
    )
    .map(|p| p.members)
    .unwrap_or_else(|| vec![game.clone()]);
    if let Some(member) = members.iter().find(|m| {
        m.download()
            .and_then(|d| d.get("downloadPath"))
            .and_then(Value::as_str)
            .is_some_and(|p| !p.is_empty())
    }) {
        return Some(Target::Hydra(
            member.shop().to_string(),
            member.object_id().to_string(),
            member.title().to_string(),
        ));
    }
    if members.iter().any(|m| m.download().is_some()) {
        return None;
    }
    let steam = members
        .iter()
        .filter(|m| !m.flag("isDeleted"))
        .find(|m| m.shop() == "steam" && m.flag("hasActiveSteamImport"))?;
    if steam.executable_path().is_none_or(str::is_empty)
        || !hydra_core::steam_apps::is_valid_app_id(steam.object_id())
    {
        return None;
    }
    (crate::services::steam_executable_check::is_steam_library_executable(&steam.0) == Some(true))
        .then(|| Target::Steam(steam.object_id().to_string(), steam.title().to_string()))
}

/// Whether the game is downloading: active, or extracting; a paused or
/// waiting download doesn't hold the removal back.
fn is_downloading(shop: &str, object_id: &str) -> bool {
    crate::big_picture::library::with_store(|s| {
        s.download_library()
            .iter()
            .find(|g| g.shop() == shop && g.object_id() == object_id)
            .is_some_and(hydra_core::library::is_downloading)
    })
}

/// The Download tab.
pub(super) fn render_downloads(
    access: Access,
    width: f32,
    top: f32,
    window: &mut Window,
) -> AnyElement {
    let width = width - theme::spacing(12.);
    let mut flow = Flow::new(top + theme::spacing(6.));
    Group::vertical("game-downloads-settings-tab")
        .generated()
        .scope(|| {
            let button = Button::new(
                DOWNLOADS_PRIMARY_CONTROL_ID,
                crate::big_picture::components::exact(&tr("game_details.open_download_options")),
            )
            .variant(Variant::Primary)
            .on_click(Handler::new(move |_, cx| {
                update(access, cx, |m, cx| m.open_download_modal(cx))
            }))
            .render(window);
            let section = settings_section(
                tr("game_details.settings_category_downloads"),
                tr("game_details.settings_category_downloads_description"),
                width,
                &mut flow,
                44.,
                div().flex().flex_col().w_full().child(button),
                window,
            );
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .p(px(theme::spacing(6.)))
                .child(nav::elements::region_probe("game-downloads-settings-tab"))
                .child(section)
                .into_any_element()
        })
}

impl DangerState {
    /// The Danger Zone tab.
    pub(super) fn render(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        top: f32,
        window: &mut Window,
    ) -> AnyElement {
        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        let title = game.title().to_string();
        let custom = game.shop() == "custom";
        let target = (!custom).then(|| remove_files_target(game)).flatten();
        let downloading = matches!(&target, Some(Target::Hydra(s, o, _)) if is_downloading(s, o));
        let button =
            |id: Option<&str>, label: SharedString, disabled: bool, action: Option<Action>| {
                let focus_id = id.map(str::to_string).unwrap_or_else(|| {
                    format!(
                        "game-danger-zone-{}",
                        label.to_lowercase().replace(' ', "-")
                    )
                });
                Button::new(focus_id, crate::big_picture::components::exact(&label))
                    .variant(Variant::Danger)
                    .disabled(disabled)
                    .on_click(Handler::new(move |_, cx| {
                        let action = action.clone();
                        update(access, cx, move |m, _| {
                            if let Some(action) = action {
                                // whether the download kept its archive, the
                                // checkbox reset with the pending action
                                m.danger.has_archive = match &action {
                                    Action::RemoveFiles(Target::Hydra(shop, object_id, _)) => {
                                        hydra_downloads::removal::has_source_archive(
                                            &crate::app::db(),
                                            &hydra_db::keys::game(shop, object_id),
                                        )
                                    }
                                    _ => false,
                                };
                                m.danger.delete_archive = false;
                                m.danger.pending = Some(action);
                                m.danger.motion.set_visible(true, Instant::now());
                            }
                        })
                    }))
            };
        Group::vertical("game-danger-zone-settings-tab")
            .generated()
            .scope(|| {
                let mut sections: Vec<AnyElement> = Vec::new();
                let remove = button(
                    Some(DANGER_PRIMARY_CONTROL_ID),
                    tr("big_picture.remove_from_library"),
                    false,
                    Some(Action::RemoveFromLibrary),
                )
                .render(window);
                sections.push(
                    settings_section(
                        tr("big_picture.remove_from_library"),
                        tr_with(
                            "big_picture.remove_from_library_description",
                            &[("game", title.as_str().into())],
                        ),
                        width,
                        &mut flow,
                        44.,
                        div().flex().flex_col().w_full().child(remove),
                        window,
                    )
                    .into_any_element(),
                );
                if !custom {
                    flow.advance(16.);
                    let achievements = game.number("achievementCount").unwrap_or(0.) > 0.;
                    let reset = button(
                        None,
                        tr("big_picture.reset_achievements"),
                        !achievements,
                        Some(Action::ResetAchievements),
                    )
                    .render(window);
                    sections.push(
                        settings_section(
                            tr("big_picture.reset_achievements"),
                            tr_with(
                                if game.shop() == "steam" {
                                    "big_picture.reset_achievements_steam_description"
                                } else {
                                    "big_picture.reset_achievements_description"
                                },
                                &[("game", title.as_str().into())],
                            ),
                            width,
                            &mut flow,
                            44.,
                            div().flex().flex_col().w_full().child(reset),
                            window,
                        )
                        .into_any_element(),
                    );
                    flow.advance(16.);
                    let (section_title, description) = match &target {
                        Some(Target::Steam(_, steam_title)) => (
                            tr("big_picture.remove_game_files_steam_title"),
                            tr_with(
                                "big_picture.remove_game_files_steam_description",
                                &[("game", steam_title.as_str().into())],
                            ),
                        ),
                        Some(Target::Hydra(_, _, member_title)) => (
                            tr("big_picture.remove_game_files"),
                            tr_with(
                                "big_picture.remove_game_files_description",
                                &[("game", member_title.as_str().into())],
                            ),
                        ),
                        None => (
                            tr("big_picture.remove_game_files"),
                            tr_with(
                                "big_picture.remove_game_files_description",
                                &[("game", title.as_str().into())],
                            ),
                        ),
                    };
                    let files = button(
                        None,
                        tr("big_picture.remove_game_files"),
                        target.is_none() || downloading,
                        target.clone().map(Action::RemoveFiles),
                    )
                    .render(window);
                    sections.push(
                        settings_section(
                            section_title,
                            description,
                            width,
                            &mut flow,
                            44.,
                            div().flex().flex_col().w_full().child(files),
                            window,
                        )
                        .into_any_element(),
                    );
                }
                // the screenshot deletions (the SCREENSHOTS feature): three
                // buttons, each disabled while deleting or with nothing to
                // delete; the counts are the main game page's
                // (`game::my_screenshots`)
                if crate::services::features::enabled("SCREENSHOTS") {
                    flow.advance(16.);
                    crate::game::my_screenshots::mount_for(
                        game.shop(),
                        game.object_id(),
                        redraw_root,
                    );
                    let (local, published, deleting) = crate::game::my_screenshots::counts();
                    // once the pressed button has nothing left, the focus
                    // goes to the primary control
                    if let Some(returning) = self.shots_returning
                        && (deleting
                            || !shots_logic::has_something_to_delete(returning, local, published))
                    {
                        self.shots_returning = None;
                        let focused = nav::current_focus_id();
                        if focused.is_none() || focused == Some(shots_focus_id(returning)) {
                            nav::request_focus_when_available(DANGER_PRIMARY_CONTROL_ID, window);
                        }
                    }
                    let buttons = Group::vertical("game-danger-zone-my-screenshots")
                        .generated()
                        .scope(|| {
                            let list: Vec<AnyElement> = Deletion::ALL
                                .iter()
                                .map(|&deletion| {
                                    Button::new(
                                        shots_focus_id(deletion),
                                        crate::big_picture::components::exact(&tr(&format!(
                                            "screenshots.{}",
                                            deletion.label_key()
                                        ))),
                                    )
                                    .variant(Variant::Danger)
                                    .disabled(
                                        deleting
                                            || !shots_logic::has_something_to_delete(
                                                deletion, local, published,
                                            ),
                                    )
                                    .on_click(Handler::new(move |_, cx| {
                                        update(access, cx, move |m, _| {
                                            m.danger.shots_last = Some(deletion);
                                            m.danger.shots_returning = None;
                                            m.danger.shots_pending = Some(deletion);
                                            m.danger.shots_motion.set_visible(true, Instant::now());
                                        })
                                    }))
                                    .render(window)
                                })
                                .collect();
                            // the three buttons, 16px apart (44px tall)
                            div()
                                .relative()
                                .flex()
                                .flex_col()
                                .gap(px(theme::spacing(4.)))
                                .w_full()
                                .child(nav::elements::region_probe(
                                    "game-danger-zone-my-screenshots",
                                ))
                                .children(list)
                        });
                    sections.push(
                        settings_section(
                            tr("screenshots.my_screenshots"),
                            tr("big_picture.screenshots_danger_zone_description"),
                            width,
                            &mut flow,
                            44. * 3. + 24.,
                            buttons,
                            window,
                        )
                        .into_any_element(),
                    );
                }
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .w_full()
                    .min_w_0()
                    .p(px(theme::spacing(6.)))
                    .child(nav::elements::region_probe("game-danger-zone-settings-tab"))
                    .children(sections)
                    .into_any_element()
            })
    }

    /// The pending action's `ConfirmationModal` (a portal over the window).
    pub(super) fn render_confirmation(
        &mut self,
        access: Access,
        game: &LibraryGame,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let pending = self.pending.clone()?;
        let title = game.title().to_string();
        let with_game = |key: &str, name: &str| tr_with(key, &[("game", name.into())]);
        let (heading, description, confirm) = match &pending {
            Action::RemoveFromLibrary => (
                tr("big_picture.remove_from_library"),
                {
                    let question = with_game("big_picture.remove_from_library_description", &title);
                    if members(game).iter().any(unfinished) {
                        let download = tr("big_picture.remove_unfinished_download");
                        let question = question.trim_end_matches('.');
                        format!("{question}. {download}").into()
                    } else {
                        question
                    }
                },
                tr("big_picture.remove_from_library"),
            ),
            Action::ResetAchievements => (
                tr("big_picture.reset_achievements"),
                with_game(
                    if game.shop() == "steam" {
                        "big_picture.reset_achievements_steam_description"
                    } else {
                        "big_picture.reset_achievements_souvenirs_description"
                    },
                    &title,
                ),
                tr("big_picture.reset_achievements"),
            ),
            Action::RemoveFiles(Target::Steam(_, steam_title)) => (
                tr("big_picture.remove_game_files_steam_title"),
                with_game(
                    "big_picture.remove_game_files_steam_description",
                    steam_title,
                ),
                tr("big_picture.remove_game_files_steam_confirm"),
            ),
            Action::RemoveFiles(Target::Hydra(_, _, member_title)) => (
                tr("big_picture.remove_game_files"),
                with_game("big_picture.remove_game_files_description", member_title),
                tr("big_picture.remove_game_files"),
            ),
        };
        let exact = crate::big_picture::components::exact;
        let game_for_confirm = game.clone();
        // the source archive checkbox: Remove game files of a download
        // that kept its archive
        let archive = (matches!(pending, Action::RemoveFiles(Target::Hydra(..)))
            && self.has_archive)
            .then(|| confirmation::SourceArchiveOption {
                checked: self.delete_archive,
                on_change: std::rc::Rc::new(move |checked, _, cx| {
                    update(access, cx, move |m, _| m.danger.delete_archive = checked)
                }),
            });
        let element = ConfirmationModal {
            layer_id: "game-danger-zone-confirmation".into(),
            title: exact(&heading),
            description: exact(&description),
            confirm_label: exact(&confirm),
            cancel_label: tr("downloads.cancel"),
            on_close: Handler::new(move |_, cx| update(access, cx, |m, _| m.danger.clear())),
            on_confirm: Handler::new(move |_, cx| {
                let game = game_for_confirm.clone();
                update(access, cx, move |m, cx| m.confirm(access, &game, cx))
            }),
            loading: self.loading,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render_with_source_archive(&self.motion, archive, window)?;
        // the modal layer, over the settings modal
        crate::big_picture::components::modal::layer_portal(element);
        None
    }

    fn clear(&mut self) {
        self.motion.set_visible(false, Instant::now());
        self.pending = None;
        self.loading = false;
    }

    /// The screenshot deletion's `ConfirmationModal` (the screenshots
    /// namespace's `<label>_title` / `_description`, Delete / Cancel, danger,
    /// loading while it deletes). Its exit sets the button to leave (the
    /// focus leaves a spent button). Delete is never pressed in a test.
    pub(super) fn render_shots_confirmation(
        &mut self,
        access: Access,
        _game: &LibraryGame,
        window: &mut Window,
    ) {
        let now = Instant::now();
        if !self.shots_motion.mounted(now) {
            if self.shots_last.is_some() && self.shots_pending.is_none() {
                // the exit finished
                self.shots_returning = self.shots_last.take();
            }
            return;
        }
        let Some(deletion) = self.shots_pending.or(self.shots_last) else {
            return;
        };
        let deleting = crate::game::my_screenshots::counts().2;
        let label = deletion.label_key();
        let exact = crate::big_picture::components::exact;
        let t = |key: &str| exact(&tr(&format!("screenshots.{key}")));
        let element = ConfirmationModal {
            layer_id: "game-danger-zone-my-screenshots-confirmation".into(),
            title: t(&format!("{label}_title")),
            description: t(&format!("{label}_description")),
            confirm_label: t("delete"),
            cancel_label: tr("downloads.cancel"),
            on_close: Handler::new(move |_, cx| {
                if !crate::game::my_screenshots::counts().2 {
                    update(access, cx, |m, _| {
                        m.danger.shots_pending = None;
                        m.danger.shots_motion.set_visible(false, Instant::now());
                    })
                }
            }),
            on_confirm: Handler::new(move |_, cx| {
                // confirm: the screenshots deleted, the counts and lists
                // refreshed, the toast
                crate::game::my_screenshots::run_for(
                    deletion,
                    move |result, cx| {
                        if result.ok {
                            toast::show_success(
                                crate::app::tr_count(
                                    "screenshots.screenshots_deleted_count",
                                    result.deleted as f64,
                                    &[],
                                )
                                .to_string(),
                                ToastOptions::default(),
                                cx,
                            );
                        } else {
                            log::error!(
                                "Failed to delete screenshots for the game: {:?}",
                                result.error
                            );
                            toast::show_error(
                                tr(&format!(
                                    "screenshots.{}",
                                    shots_logic::error_key(
                                        deletion,
                                        result.error_code,
                                        result.deleted
                                    )
                                ))
                                .to_string(),
                                ToastOptions::default(),
                                cx,
                            );
                        }
                        update(access, cx, |m, _| {
                            m.danger.shots_pending = None;
                            m.danger.shots_motion.set_visible(false, Instant::now());
                        });
                    },
                    cx,
                );
                redraw_root(cx);
            }),
            loading: deleting,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.shots_motion, window);
        if let Some(element) = element {
            crate::big_picture::components::modal::layer_portal(element);
        }
    }
}

/// The games of `game`'s group in the library.
fn members(game: &LibraryGame) -> Vec<LibraryGame> {
    let library = crate::big_picture::library::with_store(|s| s.download_library().to_vec());
    hydra_bp_data::library::find_library_game_presentation(
        &library,
        game.shop(),
        game.object_id(),
        &[],
    )
    .map_or_else(|| vec![game.clone()], |p| p.members)
}

/// Whether `game` has a download that isn't on the disk yet.
fn unfinished(game: &LibraryGame) -> bool {
    game.download().is_some_and(|download| {
        !matches!(
            game.download_status(),
            Some("complete" | "removed" | "seeding" | "extracting")
        ) && download.get("progress").and_then(|p| p.as_f64()) != Some(1.)
    })
}

impl super::GameSettingsModal {
    /// The confirmed danger action. Account writes and file deletions:
    /// only ever run by the user's own confirmation.
    fn confirm(&mut self, access: Access, game: &LibraryGame, cx: &mut Context<BigPicture>) {
        let Some(action) = self.danger.pending.clone() else {
            return;
        };
        self.danger.loading = true;
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        match action {
            Action::RemoveFromLibrary => {
                // Remove from Library: every member of the group (an
                // unfinished download goes with its files first), then close.
                // A game whose files can't be deleted stays in the library
                let members: Vec<_> = members(game)
                    .iter()
                    .map(|m| {
                        let (shop, object_id) = (m.shop(), m.object_id());
                        let delete = unfinished(m).then(|| {
                            crate::services::downloads::cancel_and_remove_blocking(shop, object_id)
                        });
                        if delete.is_none() {
                            crate::services::downloads::cancel(shop, object_id);
                        }
                        (shop.to_string(), object_id.to_string(), delete)
                    })
                    .collect();
                let (db, api) = (crate::app::db(), crate::app::api());
                crate::ui_thread::spawn(
                    "bp-remove-from-library",
                    move || {
                        members
                            .into_iter()
                            .try_for_each(|(shop, object_id, delete)| {
                                delete.map_or(Ok(()), |delete| delete())?;
                                hydra_core::library_actions::remove_from_library(
                                    &db, &api, &shop, &object_id,
                                )
                                .map(|_| ())
                                .map_err(|e| format!("{e:?}"))
                            })
                    },
                    move |result, cx| {
                        if let Err(error) = &result {
                            log::error!("Failed to remove the game from the library: {error}");
                        }
                        let ok = result.is_ok();
                        if ok {
                            toast::show_success(
                                "Game removed from library",
                                ToastOptions::default(),
                                cx,
                            );
                        } else {
                            toast::show_error(
                                "Failed to remove from library",
                                ToastOptions::default(),
                                cx,
                            );
                        }
                        crate::big_picture::library::reload(cx);
                        crate::shell::reload_library(cx);
                        update(access, cx, |m, cx| {
                            m.danger.clear();
                            if ok {
                                m.close(cx);
                            }
                        });
                    },
                );
            }
            Action::ResetAchievements => {
                // Reset achievements: the main window's (local files, then
                // the account's unlocks); a write: never pressed in a test,
                // where it is refused before anything is removed
                self.danger.loading = true;
                let (db, api) = (crate::app::db(), crate::app::api());
                let (shop, object_id) = (shop.clone(), object_id.clone());
                crate::ui_thread::spawn(
                    "bp-reset-achievements",
                    move || {
                        crate::game::option_actions::reset_game_achievements(
                            &db, &api, &shop, &object_id,
                        )
                    },
                    move |result, cx| {
                        // RPCS3 running the game isn't a failure
                        if let Err(error) = &result
                            && !error.contains("reset_achievements_game_running")
                        {
                            log::error!("Failed to reset achievements: {error}");
                        }
                        let ok = result.is_ok();
                        if ok {
                            toast::show_success("Achievements reset", ToastOptions::default(), cx);
                        } else {
                            toast::show_error(
                                "Failed to reset achievements",
                                ToastOptions::default(),
                                cx,
                            );
                        }
                        update(access, cx, move |m, _| {
                            m.danger.loading = false;
                            if ok {
                                m.danger.clear();
                            }
                        });
                    },
                );
            }
            Action::RemoveFiles(target) => {
                // the live target must still be the one confirmed
                if remove_files_target(game).as_ref() != Some(&target) {
                    toast::show_error(
                        tr("big_picture.remove_game_files_target_changed"),
                        ToastOptions::default(),
                        cx,
                    );
                    self.danger.clear();
                    return;
                }
                match target {
                    Target::Steam(app_id, _) => cx.defer(move |cx| {
                        crate::game::option_actions::request_steam_uninstall(&app_id, cx);
                        toast::show_success(
                            tr("big_picture.steam_uninstall_requested"),
                            ToastOptions::default(),
                            cx,
                        );
                        update(access, cx, |m, _| m.danger.clear());
                    }),
                    Target::Hydra(shop, object_id, _) => {
                        if is_downloading(&shop, &object_id) {
                            toast::show_error(
                                tr("big_picture.remove_game_files_downloading"),
                                ToastOptions::default(),
                                cx,
                            );
                            self.danger.clear();
                            return;
                        }
                        // the game's folder (and Legendary's record for an
                        // Epic install), as the main window's Remove files
                        let key = hydra_db::keys::game(&shop, &object_id);
                        crate::services::deleting::begin(&key, cx);
                        let delete_archive = self.danger.has_archive && self.danger.delete_archive;
                        let remove = crate::services::epic::removal(&key, delete_archive);
                        crate::ui_thread::spawn(
                            "bp-remove-files",
                            move || remove(&crate::app::db()),
                            move |result, cx| {
                                crate::services::deleting::end(&key, cx);
                                if let Err(error) = &result {
                                    log::error!("Failed to remove game files: {error}");
                                }
                                if result.is_ok() {
                                    toast::show_success(
                                        "Game files removed",
                                        ToastOptions::default(),
                                        cx,
                                    );
                                } else {
                                    toast::show_error(
                                        tr("big_picture.remove_game_files_failed"),
                                        ToastOptions::default(),
                                        cx,
                                    );
                                }
                                crate::big_picture::library::reload(cx);
                                update(access, cx, |m, _| m.danger.clear());
                            },
                        );
                    }
                }
            }
        }
    }
}
