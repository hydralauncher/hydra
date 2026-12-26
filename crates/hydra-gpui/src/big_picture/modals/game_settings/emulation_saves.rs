//! The game settings' emulation saves tab: a classics game's emulation
//! saves (its memory-card saves, or the PSP / GameCube / Wii save files,
//! and their cloud backups). Other games have no legacy cloud saves
//! (Ludusavi backups) here.
//!
//! Shown for a classics game whose platform keeps emulation saves, signed in
//! with Hydra Cloud; labelled "Hydra Cloud". The data and the actions are
//! the main window's `emulation_saves` service (its game state,
//! `upload_with`, `upload_wii_with`) plus
//! `hydra_emulators::emulation_saves::delete`.
//!
//! Safety: the memory card uploads, Browse files (a native dialog) and
//! Delete write to the account or the save folder; tests never press them.
//!
//! A save's Restore opens the restore modal
//! (`big_picture/modals/emulation_restore.rs`, shared with the Settings >
//! Emulation cloud saves section).

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, ScrollHandle, SharedString, Styled,
    Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;
use hydra_emulators::emulation_saves::CloudSave;
use hydra_emulators::memcard::records::SaveRecord;

use super::{Access, Flow, settings_section_with, update};
use crate::app::tr;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::context_menu::{self, ContextMenu, ContextMenuItem};
use crate::big_picture::components::empty_state::EmptyState;
use crate::big_picture::components::modal::{ModalMotion, layer_portal};
use crate::big_picture::components::{exact, toast};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

/// The tab's primary control.
pub(super) const PRIMARY_CONTROL_ID: &str = "game-cloud-settings-primary-control";
const LIST_SCROLL_ID: &str = "game-cloud-settings-tab-saves-list";
const WII_KEY: &str = crate::emulation_saves::WII_DATA_BIN_KEY;
/// A save card's height: 16 + 18.4 + 8 + 18.2 + 32 + 44 + 16 and its border.
const CARD_H: f32 = 154.6;

fn restore_id(save_id: &str) -> String {
    format!("game-cloud-settings-restore-{save_id}")
}

fn options_id(save_id: &str) -> String {
    format!("game-cloud-settings-options-{save_id}")
}

fn t(key: &str) -> SharedString {
    exact(&tr(&format!("big_picture.{key}")))
}

/// The tab's own state and its saves list's.
#[derive(Default)]
pub(super) struct EmulationSavesState {
    /// The game it is mounted for; None while another tab shows.
    mounted: Option<(String, String)>,
    deleting: Option<String>,
    /// The save whose menu is open, and where it opens.
    menu: Option<(String, (f32, f32))>,
    /// The save the delete confirmation asks about.
    delete_target: Option<String>,
    delete_motion: ModalMotion,
    list_scroll: ScrollHandle,
}

/// A classics game's emulation save platform.
pub(super) fn emulation_platform(game: &LibraryGame) -> Option<&'static str> {
    (game.shop() == "launchbox")
        .then(|| hydra_core::cloud_save_visibility::emulation_save_platform(game.str("platform")))
        .flatten()
}

/// A size in B, KB or MB.
fn format_bytes(bytes: f64) -> String {
    if bytes < 1024. {
        format!("{bytes} B")
    } else if bytes < 1024. * 1024. {
        format!("{:.1} KB", bytes / 1024.)
    } else {
        format!("{:.1} MB", bytes / (1024. * 1024.))
    }
}

/// What a save card shows.
struct Card {
    id: String,
    label: Option<String>,
    /// The save's file name.
    file_name: String,
    created_at: String,
    /// "\u{2014}" when the save has none.
    hostname: String,
}

fn card(save: &CloudSave) -> Card {
    Card {
        id: save.id.clone(),
        label: save.label.clone(),
        file_name: save.file_name.clone(),
        created_at: save.created_at.clone().unwrap_or_default(),
        hostname: save.hostname.clone().unwrap_or_else(|| "\u{2014}".into()),
    }
}

impl EmulationSavesState {
    /// Another tab shows: the next show mounts again.
    pub(super) fn unmount(&mut self) {
        self.mounted = None;
        self.menu = None;
    }

    /// On mount: the main window's emulation saves load for the game.
    fn mount(&mut self, game: &LibraryGame, platform: &'static str, cx: &mut App) {
        let key = (game.shop().to_string(), game.object_id().to_string());
        if self.mounted.as_ref() == Some(&key) {
            return;
        }
        self.mounted = Some(key);
        self.menu = None;
        let object_id = game.object_id().to_string();
        cx.defer(move |cx| crate::emulation_saves::game_shown(platform, &object_id, cx));
    }

    /// The emulation saves tab.
    pub(super) fn render(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        top: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(platform) = emulation_platform(game) else {
            return div().into_any_element();
        };
        self.mount(game, platform, cx);
        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        let object_id = game.object_id().to_string();

        let (saves, records, loading, uploading_key) = crate::emulation_saves::with(|s| {
            (
                s.game.cloud.clone(),
                s.game
                    .records
                    .iter()
                    .filter(|r| r.object_id.as_deref() == Some(object_id.as_str()))
                    .cloned()
                    .collect::<Vec<_>>(),
                s.game.loading,
                s.game.uploading_key.clone(),
            )
        });
        // test runs: HYDRA_DEV_OPEN_RESTORE (modals/emulation_restore.rs)
        if let Some(save) = saves.first()
            && crate::big_picture::modals::emulation_restore::dev_open_due(
                "emu-saves-restore-modal",
            )
        {
            let save = save.clone();
            cx.defer(move |cx| {
                crate::big_picture::modals::emulation_restore::open(
                    &super::restore_props(access),
                    save,
                    platform.to_string(),
                    cx,
                )
            });
        }

        Group::vertical("game-cloud-settings-tab")
            .generated()
            .scope(|| {
                let first = (!records.is_empty() || platform == "wii").then(|| {
                    let description = if platform == "ps1" || platform == "ps2" {
                        t("cloud_saves_section_description_memory")
                    } else {
                        exact(&tr("settings.cloud_saves_section_description"))
                    };
                    let rows = memory_rows(platform, &records, uploading_key.as_deref(), window);
                    // the Wii button (44) and the cards (154.6), 16 apart,
                    // up to the list's 320
                    let wii = if platform == "wii" { 44. } else { 0. };
                    let heights = wii + records.len() as f32 * CARD_H;
                    let content_h = (heights + rows.len().saturating_sub(1) as f32 * 16.).min(320.);
                    settings_section_with(
                        t("cloud_saves_section_title"),
                        description,
                        width,
                        &mut flow,
                        content_h,
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(4.)))
                            .w_full()
                            .min_w_0()
                            .max_h(px(320.))
                            .overflow_hidden()
                            .children(rows),
                        false,
                        window,
                    )
                    .w_full()
                    .into_any_element()
                });
                if first.is_some() {
                    flow.advance(theme::spacing(6.));
                }

                let list = self.render_list(access, platform, &saves, loading, window);
                let backups = settings_section_with(
                    t("backups"),
                    t("cloud_saves_list_description"),
                    width,
                    &mut flow,
                    0.,
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .w_full()
                        .child(list),
                    true,
                    window,
                )
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_hidden();

                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(theme::spacing(6.)))
                    .w_full()
                    .h_full()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .p(px(theme::spacing(6.)))
                    .child(nav::elements::region_probe("game-cloud-settings-tab"))
                    .children(first)
                    .child(backups)
                    .into_any_element()
            })
    }

    /// The saves list (no freeze: emulation saves can't be frozen).
    fn render_list(
        &mut self,
        access: Access,
        platform: &'static str,
        saves: &[CloudSave],
        loading: bool,
        window: &mut Window,
    ) -> AnyElement {
        if loading {
            let skeleton = |window: &mut Window| {
                crate::big_picture::components::skeleton::skeleton(2800., window)
                    .flex_none()
                    .w_full()
                    .max_w(px(718.))
                    .h(px(155.))
                    .rounded(px(theme::spacing(2.)))
            };
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(4.)))
                        .w_full()
                        .max_h(px(320.))
                        .overflow_hidden()
                        .child(skeleton(window))
                        .child(skeleton(window)),
                )
                .into_any_element();
        }
        if saves.is_empty() {
            return EmptyState::new(t("edit_game_no_backups"))
                .icon("cloud")
                .description(t("no_backups"))
                .render(window);
        }

        // newest first
        let mut sorted: Vec<Card> = saves.iter().map(card).collect();
        let created =
            |c: &Card| hydra_bp_data::helpers::date::parse_iso(&c.created_at).unwrap_or(0.);
        sorted.sort_by(|l, r| {
            created(r)
                .partial_cmp(&created(l))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let language = crate::app::i18n().language().to_string();
        let handle = self.list_scroll.clone();
        let cards: Vec<AnyElement> = Group::vertical("game-cloud-settings-tab-saves-viewport")
            .generated()
            .scope(|| {
                nav::elements::in_scroll(LIST_SCROLL_ID, || {
                    sorted
                        .iter()
                        .map(|card| {
                            self.render_card(access, platform, card, saves, &language, window)
                        })
                        .collect()
                })
            });

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(nav::elements::scroll_probe(LIST_SCROLL_ID, &handle))
                    .child(
                        div()
                            .id("game-cloud-settings-tab-saves-list")
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(4.)))
                            .w_full()
                            .min_w_0()
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .track_scroll(&handle)
                            .children(cards),
                    ),
            )
            .into_any_element()
    }

    /// One save card with its actions and menu.
    fn render_card(
        &self,
        access: Access,
        platform: &'static str,
        card: &Card,
        saves: &[CloudSave],
        language: &str,
        window: &mut Window,
    ) -> AnyElement {
        let id = card.id.clone();
        let title: SharedString = card
            .label
            .clone()
            .unwrap_or_else(|| card.file_name.clone())
            .into();
        let device = Some(card.hostname.clone())
            .filter(|h| !h.is_empty())
            .map(SharedString::from)
            .unwrap_or_else(|| t("backup_info_unknown_device"));
        let created_ms =
            hydra_bp_data::helpers::date::parse_iso(&card.created_at).unwrap_or(0.) as i64;
        let info: SharedString = format!(
            "{} \u{b7} {device}",
            hydra_bp_data::format::format_date_time(language, created_ms)
        )
        .into();
        let deleting = self.deleting.as_deref() == Some(id.as_str());
        let restore_focus = restore_id(&id);
        let options_focus = options_id(&id);

        let restore = {
            let save = saves.iter().find(|e| e.id == id).cloned();
            Button::new(restore_focus.clone(), t("restore_backup"))
                .variant(Variant::Secondary)
                .full_width()
                .icon("download-simple-bold", 20.)
                .disabled(deleting)
                .on_click(Handler::new(move |_, cx| {
                    // the restore modal, on the save's platform, else the
                    // game's
                    if let Some(save) = save.clone() {
                        let platform = if save.platform.is_empty() {
                            platform.to_string()
                        } else {
                            save.platform.clone()
                        };
                        crate::big_picture::modals::emulation_restore::open(
                            &super::restore_props(access),
                            save,
                            platform,
                            cx,
                        );
                    }
                }))
                .render(window)
        };
        let options = {
            let options_focus2 = options_focus.clone();
            let a = id.clone();
            let mut button = Button::new(options_focus.clone(), "")
                .variant(Variant::Secondary)
                .size(Size::Icon)
                .icon("dots-three-vertical-bold", 20.)
                .disabled(deleting)
                .navigation_overrides(FocusOverrides::new().with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(&restore_focus),
                ))
                .on_click(Handler::new(move |_, cx| {
                    let position = nav::item_bounds(&options_focus2)
                        .map(|b| (f32::from(b.right()) - 8., f32::from(b.bottom()) + 8.))
                        .unwrap_or((0., 0.));
                    context_menu::opened();
                    let a = a.clone();
                    update(access, cx, move |m, _| {
                        m.emulation_saves.menu = Some((a, position))
                    });
                }));
            button.label = None;
            button.render(window)
        };
        let menu = self
            .menu
            .as_ref()
            .filter(|(open, _)| *open == id)
            .map(|(_, position)| {
                let a = id.clone();
                let items = vec![
                    ContextMenuItem::new("delete", t("delete_backup"))
                        .danger(true)
                        .disabled(deleting)
                        .on_select(Handler::new(move |_, cx| {
                            let a = a.clone();
                            update(access, cx, move |m, _| m.emulation_saves.open_delete(a));
                        })),
                ];
                ContextMenu {
                    key: format!("game-cloud-settings-menu-{id}"),
                    items,
                    position: *position,
                    on_close: Handler::new(move |_, cx| {
                        update(access, cx, |m, _| m.emulation_saves.menu = None)
                    }),
                    restore_focus_id: Some(options_focus.clone()),
                }
                .render(window)
            });

        save_card(
            title,
            info,
            Group::horizontal(format!("game-cloud-settings-tab-save-actions-{id}"))
                .generated()
                .scope(|| {
                    div()
                        .flex()
                        .w_full()
                        .min_w_0()
                        .gap(px(theme::spacing(4.)))
                        .child(div().flex_1().min_w_0().flex().child(restore))
                        .child(div().flex_none().child(options))
                        .children(menu)
                        .into_any_element()
                }),
        )
    }

    fn open_delete(&mut self, save_id: String) {
        self.delete_target = Some(save_id);
        self.delete_motion
            .set_visible(true, std::time::Instant::now());
    }

    fn close_delete(&mut self) {
        self.delete_motion
            .set_visible(false, std::time::Instant::now());
    }

    /// The delete confirmation, a `ConfirmationModal` (over the settings).
    pub(super) fn render_confirmation(&mut self, access: Access, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        if !self.delete_motion.mounted(std::time::Instant::now()) {
            return;
        }
        let target = self.delete_target.clone().unwrap_or_default();
        let modal = ConfirmationModal {
            layer_id: "game-cloud-settings-delete-confirmation".into(),
            title: t("delete_backup"),
            description: t("cloud_delete_backup_description"),
            confirm_label: t("delete_backup"),
            // the confirmation's default cancel label
            cancel_label: "Cancel".into(),
            on_close: Handler::new(move |_, cx| {
                update(access, cx, |m, _| m.emulation_saves.close_delete())
            }),
            on_confirm: Handler::new(move |_, cx| delete_save(access, &target, cx)),
            loading: self.deleting.is_some() && self.deleting == self.delete_target,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.delete_motion, window);
        if let Some(modal) = modal {
            layer_portal(modal);
        }
    }
}

/// A save card: the copy, then the actions.
fn save_card(title: SharedString, info: SharedString, actions: AnyElement) -> AnyElement {
    let line = |size: f32, height: f32, color: gpui::Rgba, weight: FontWeight, text| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(size))
            .line_height(px(height))
            .font_weight(weight)
            .text_color(color)
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .min_w_0()
        .p(px(16.))
        .border_1()
        .border_color(theme::white(0.02))
        .rounded(px(theme::spacing(2.)))
        .bg(theme::secondary())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .child(line(
                    16.,
                    16. * 1.15,
                    theme::text(),
                    FontWeight::BOLD,
                    title,
                ))
                .child(line(
                    14.,
                    14. * 1.3,
                    theme::white(0.56),
                    FontWeight::NORMAL,
                    info,
                )),
        )
        .child(actions)
        .into_any_element()
}

/// Browse files: a data.bin from the Downloads folder on, then its upload.
fn pick_wii_save(cx: &mut App) {
    use crate::big_picture::modals::file_explorer::{self, FileExplorerOptions};
    let game = crate::emulation_saves::wii_game();
    file_explorer::pick(
        FileExplorerOptions {
            title: exact(&tr("settings.browse_files")),
            subtitle: Some(exact("Choose a data.bin file exported from Dolphin.")),
            initial_path: Some(crate::game::default_downloads_path()),
            filters: vec![hydra_core::file_explorer::FileFilter {
                name: "Dolphin Wii Save".into(),
                extensions: vec!["bin".into()],
            }],
            on_select: std::rc::Rc::new(move |path, cx| {
                file_explorer::close(&path, cx);
                crate::emulation_saves::upload_wii_file(path.into(), game.clone(), notify(), cx);
            }),
            ..Default::default()
        },
        cx,
    );
}

/// The local saves: Browse files for a Wii game, then a card per
/// memory-card save with its New Backup button.
fn memory_rows(
    platform: &'static str,
    records: &[SaveRecord],
    uploading_key: Option<&str>,
    window: &mut Window,
) -> Vec<AnyElement> {
    let mut rows = Vec::new();
    if platform == "wii" {
        let uploading = uploading_key == Some(WII_KEY);
        rows.push(
            Button::new(
                format!("{PRIMARY_CONTROL_ID}-wii"),
                exact(&tr("settings.browse_files")),
            )
            .variant(Variant::Secondary)
            .icon("upload-simple-bold", 20.)
            .loading(uploading)
            .disabled(uploading)
            .on_click(Handler::new(|_, cx| pick_wii_save(cx)))
            .render(window),
        );
    }
    for record in records {
        let key = record.key();
        let uploading = uploading_key == Some(key.as_str());
        let title: SharedString = record
            .title
            .clone()
            .unwrap_or_else(|| record.folder_name.clone())
            .into();
        let info: SharedString = format!(
            "{} \u{b7} {}",
            record.card_label,
            format_bytes(record.size_bytes)
        )
        .into();
        let record2 = record.clone();
        let button = Button::new(
            format!("{PRIMARY_CONTROL_ID}-{key}"),
            if uploading {
                SharedString::from("Uploading...")
            } else {
                t("create_backup")
            },
        )
        .variant(Variant::Secondary)
        .full_width()
        .icon(
            if uploading {
                "spinner"
            } else {
                "upload-simple-bold"
            },
            20.,
        )
        .loading(uploading)
        .disabled(uploading)
        .on_click(Handler::new(move |_, cx| {
            crate::emulation_saves::upload_with(
                crate::emulation_saves::Origin::Game,
                platform.to_string(),
                &record2,
                notify(),
                cx,
            )
        }))
        .render(window);
        rows.push(save_card(
            title,
            info,
            Group::horizontal(format!("game-cloud-settings-tab-memory-actions-{key}"))
                .generated()
                .scope(|| {
                    div()
                        .flex()
                        .w_full()
                        .min_w_0()
                        .child(button)
                        .into_any_element()
                }),
        ));
    }
    rows
}

/// The tab's toasts for an emulation save upload ("Cloud backup complete" /
/// the error).
fn notify() -> crate::emulation_saves::Notify {
    Box::new(|result, cx| match result {
        Ok(()) => toast::show_success("Cloud backup complete", Default::default(), cx),
        Err(_) => toast::show_error("Cloud backup failed", Default::default(), cx),
    })
}

/// The confirmation's confirm: DELETE the
/// emulation save, the toast, the saves again; the modal stays open on a
/// failure.
fn delete_save(access: Access, save_id: &str, cx: &mut App) {
    let mut started = false;
    let save = save_id.to_string();
    update(access, cx, |m, _| {
        if m.emulation_saves.deleting.is_none() {
            m.emulation_saves.deleting = Some(save);
            started = true;
        }
    });
    if !started {
        return;
    }
    let (api, db) = (crate::app::api(), crate::app::db());
    let save_id = save_id.to_string();
    crate::ui_thread::spawn(
        "bp-emulation-save-delete",
        move || {
            hydra_emulators::emulation_saves::delete(&api, &db, &save_id)
                .map_err(|error| log::error!("Failed to delete emulation save: {error}"))
                .is_ok()
        },
        move |ok, cx| {
            if ok {
                toast::show_success("Cloud save removed", Default::default(), cx);
                crate::emulation_saves::game_load(cx);
            } else {
                toast::show_error("Unable to sync cloud save", Default::default(), cx);
            }
            update(access, cx, move |m, _| {
                m.emulation_saves.deleting = None;
                if ok {
                    m.emulation_saves.close_delete();
                }
            });
        },
    );
}
