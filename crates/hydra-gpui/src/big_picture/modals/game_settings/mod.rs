//! The game's settings in a sidebar modal (Launch, Customization, Hydra
//! Cloud: cloud saves v2 or a classics game's emulation saves,
//! Compatibility on Linux, Download, Danger Zone). There is no legacy cloud
//! saves tab.
//!
//! One modal per opener (the game page; the library, home and sidebar
//! menus). The opener keeps a [`GameSettingsModal`] and an [`Access`] that
//! finds it from the root, calls [`GameSettingsModal::open`] and draws
//! [`GameSettingsModal::render`] with the game's current record.
//!
//! Every write goes to the local game record (launch options, executable,
//! Hydra playtime, ...) and then reloads the library.
//! Shortcuts write outside the data folder (the desktop, the Start Menu,
//! Steam's shortcuts.vdf): wired, never pressed in tests.

pub(in crate::big_picture) mod cloud;
pub(in crate::big_picture) mod cloud_modals;
mod compatibility;
mod customization;
mod danger;
mod emulation_saves;
mod launch;

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::FluentBuilder, px,
};
use hydra_core::library::LibraryGame;

use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::sidebar_modal::{
    SidebarModal, SidebarModalState, SidebarModalTab,
};
use crate::big_picture::modals::download_game::DownloadGameModal;
use crate::big_picture::nav::Handler;
use crate::big_picture::theme;

/// Finds the opener's modal from the root.
pub type Access = fn(&mut BigPicture) -> &mut GameSettingsModal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabId {
    Launch,
    Customization,
    HydraCloud,
    /// A classics game's emulation saves (in the legacy saves tab's place).
    EmulationSaves,
    Compatibility,
    Downloads,
    DangerZone,
}

impl TabId {
    fn key(self) -> &'static str {
        match self {
            TabId::Launch => "launch",
            TabId::Customization => "customization",
            TabId::HydraCloud => "hydra_cloud",
            // the legacy saves tab's id
            TabId::EmulationSaves => "hydra_cloud_legacy",
            TabId::Compatibility => "compatibility",
            TabId::Downloads => "downloads",
            TabId::DangerZone => "danger_zone",
        }
    }

    fn from_key(key: &str) -> Option<TabId> {
        [
            TabId::Launch,
            TabId::Customization,
            TabId::HydraCloud,
            TabId::EmulationSaves,
            TabId::Compatibility,
            TabId::Downloads,
            TabId::DangerZone,
        ]
        .into_iter()
        .find(|t| t.key() == key)
    }

    /// The control a tab's content focuses first.
    fn entry_focus_id(self) -> &'static str {
        match self {
            TabId::Launch => launch::PRIMARY_CONTROL_ID,
            TabId::Customization => customization::PRIMARY_CONTROL_ID,
            TabId::HydraCloud => "game-cloud-v2-settings-primary-control",
            TabId::EmulationSaves => emulation_saves::PRIMARY_CONTROL_ID,
            TabId::Compatibility => compatibility::PRIMARY_CONTROL_ID,
            TabId::Downloads => danger::DOWNLOADS_PRIMARY_CONTROL_ID,
            TabId::DangerZone => danger::DANGER_PRIMARY_CONTROL_ID,
        }
    }
}

pub struct GameSettingsModal {
    access: Access,
    /// The sidebar modal's own id.
    modal_id: String,
    frame: SidebarModalState,
    shop: String,
    object_id: String,
    active: TabId,
    /// Closing unmounts at once, with no exit (the library's).
    unmount_on_close: bool,
    /// The opener's focus item (Home's card menu) that gets the focus back
    /// once it closes.
    restore_focus: Option<String>,
    pending_restore: Option<String>,
    launch: launch::LaunchState,
    customization: customization::CustomizationState,
    danger: danger::DangerState,
    cloud: cloud::CloudState,
    /// The Hydra Cloud tab took the cloud save state from another game: closing
    /// gives it back.
    cloud_game: Option<crate::cloud_save::page::OptionsGame>,
    emulation_saves: emulation_saves::EmulationSavesState,
    /// The emulation saves tab's restore modal.
    emulation_restore: crate::big_picture::modals::emulation_restore::RestoreModal,
    compatibility: compatibility::CompatibilityState,
    /// The Download tab's download modal (over the settings).
    pub(in crate::big_picture) download_modal: DownloadGameModal,
    /// The launch tab's file explorer pickers.
    pub(in crate::big_picture) explorer:
        crate::big_picture::modals::file_explorer::FileExplorerModal,
}

/// Runs `f` on the opener's modal, then redraws.
fn update(
    access: Access,
    cx: &mut App,
    f: impl FnOnce(&mut GameSettingsModal, &mut Context<BigPicture>),
) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(access(root), cx);
            cx.notify();
        });
    }
}

/// The emulation saves tab's restore modal: its `emu-saves-restore-*` ids,
/// the default modal width and toasts; a restore loads the saves again.
fn restore_props(access: Access) -> crate::big_picture::modals::emulation_restore::Props {
    use crate::big_picture::modals::emulation_restore::{Props, access as state};
    Props {
        access: state(move |root| &mut access(root).emulation_restore),
        layer_id: "emu-saves-restore-modal",
        region_id: "emu-saves-restore-modal-region",
        actions_region_id: "emu-saves-restore-modal-actions",
        pick_id: "emu-saves-restore-pick-button",
        confirm_id: "emu-saves-restore-confirm",
        settings_modal_class: false,
        toast_options: Default::default,
        on_restored: std::sync::Arc::new(crate::emulation_saves::game_load),
    }
}

/// A handler that runs `f` on the opener's modal.
fn handler(
    access: Access,
    f: impl Fn(&mut GameSettingsModal, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let f = f.clone();
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |root, cx| {
                f(access(root), window, cx);
                cx.notify();
            });
        }
    })
}

impl GameSettingsModal {
    pub fn new(
        access: Access,
        download_access: crate::big_picture::modals::download_game::Access,
        explorer_access: crate::big_picture::modals::file_explorer::Access,
        modal_id: impl Into<String>,
    ) -> Self {
        let modal_id = modal_id.into();
        GameSettingsModal {
            explorer: crate::big_picture::modals::file_explorer::FileExplorerModal::new(
                explorer_access,
                format!("{modal_id}-file-explorer"),
            ),
            danger: danger::DangerState::default(),
            cloud: cloud::CloudState::default(),
            cloud_game: None,
            emulation_saves: emulation_saves::EmulationSavesState::default(),
            emulation_restore: Default::default(),
            compatibility: compatibility::CompatibilityState::default(),
            download_modal: DownloadGameModal::new(download_access, format!("{modal_id}-download")),
            access,
            modal_id,
            frame: SidebarModalState::default(),
            shop: String::new(),
            object_id: String::new(),
            active: TabId::Launch,
            unmount_on_close: false,
            restore_focus: None,
            pending_restore: None,
            launch: launch::LaunchState::default(),
            customization: customization::CustomizationState::default(),
        }
    }

    /// The executable section's file explorer: the downloads folder first,
    /// the executables' filter; a pick goes to `launch::process_exec_path`.
    fn open_exec_picker(&mut self) {
        let access = self.access;
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let filters = crate::big_picture::modals::executable_picker::executable_filters();
        self.explorer.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: crate::big_picture::components::exact(&tr(
                    "game_details.executable_section_title",
                )),
                filters,
                show_filtered: "Show programs only",
                no_files: "No programs in this folder",
                on_select: std::rc::Rc::new(move |path, cx| {
                    let (shop, object_id) = (shop.clone(), object_id.clone());
                    update(access, cx, move |m, cx| {
                        if let Some(why) =
                            crate::big_picture::modals::executable_picker::path_in_use(
                                &shop, &object_id, &path,
                            )
                        {
                            m.explorer.refuse(&path, why);
                            return;
                        }
                        m.explorer.close();
                        launch::process_exec_path(&shop, &object_id, path, cx);
                    })
                }),
                ..Default::default()
            },
        );
    }

    /// The discs section's file explorers: a disc (the ROM filters) or an
    /// executable (the executables' filters); a pick adds it
    /// (`launch::added_disc_patch`) and selects it.
    fn open_disc_picker(&mut self, executable: bool) {
        let access = self.access;
        let (shop, object_id) = (self.shop.clone(), self.object_id.clone());
        let record = {
            let (shop, object_id) = (shop.clone(), object_id.clone());
            move || {
                crate::big_picture::library::with_store(|store| {
                    store
                        .download_library()
                        .iter()
                        .find(|g| g.shop() == shop && g.object_id() == object_id)
                        .cloned()
                })
            }
        };
        let platform = record().and_then(|g| g.str("platform").map(str::to_string));
        // a PS4 game is a folder dump: the picker takes folders
        let ps4 = !executable
            && hydra_emulators::known::platform_to_system(platform.as_deref()) == Some("ps4");
        let filters = if executable {
            crate::big_picture::modals::executable_picker::executable_filters()
        } else {
            launch::disc_picker_filters(platform.as_deref())
        };
        self.explorer.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: crate::big_picture::components::exact(&tr(if executable {
                    "game_details.add_executable_option"
                } else {
                    "game_details.add_disc"
                })),
                filters,
                select_directory: ps4,
                on_select: std::rc::Rc::new(move |path, cx| {
                    // a PS4 folder needs its eboot.bin
                    if ps4 && !hydra_emulators::shadps4::is_game_folder(&path) {
                        let why = tr("game_details.ps4_folder_missing_eboot");
                        update(access, cx, |m, _| m.explorer.refuse(&path, why));
                        return;
                    }
                    update(access, cx, |m, _| m.explorer.close());
                    if let Some(game) = record() {
                        let patch = launch::added_disc_patch(&game, path, executable);
                        launch::patch_discs(&shop, &object_id, patch, cx);
                    }
                }),
                ..Default::default()
            },
        );
    }

    /// The Download tab's button: the download modal for this game.
    fn open_download_modal(&mut self, cx: &mut Context<BigPicture>) {
        let Some(game) = crate::big_picture::library::with_store(|s| {
            s.download_library()
                .iter()
                .find(|g| g.shop() == self.shop && g.object_id() == self.object_id)
                .cloned()
        }) else {
            return;
        };
        let preferred = hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets(
            Some(&*game.0),
            None,
        );
        let title = if preferred.assets.title.is_empty() {
            game.title().to_string()
        } else {
            preferred.assets.title.clone()
        };
        self.download_modal.open(
            crate::big_picture::modals::download_game::DownloadGame {
                object_id: game.object_id().to_string(),
                shop: game.shop().to_string(),
                title,
                library_hero_image_url: Some(preferred.hero_src.clone()).filter(|s| !s.is_empty()),
                platform: game.str("platform").map(str::to_string),
            },
            cx,
        );
    }

    pub fn visible(&self) -> bool {
        self.frame.visible()
    }

    /// Whether `game` is the one it was opened for.
    pub fn is_for(&self, game: &LibraryGame) -> bool {
        game.shop() == self.shop && game.object_id() == self.object_id
    }

    /// Opens the modal for `game` (the operational copy).
    pub fn open(&mut self, game: &LibraryGame, cx: &mut Context<BigPicture>) {
        self.shop = game.shop().to_string();
        self.object_id = game.object_id().to_string();
        // every opening starts on Launch
        self.active = TabId::Launch;
        self.launch.open(self.access, game, cx);
        self.customization.open(self.access, game, cx);
        self.frame.set_visible(true);
        cx.notify();
    }

    /// Closing unmounts at once, with no exit (the library's).
    pub fn set_unmount_on_close(&mut self, unmount: bool) {
        self.unmount_on_close = unmount;
    }

    /// The focus item to give the focus back to, the frame after it closes
    /// (Home's card menu). Call after [Self::open].
    pub fn set_restore_focus(&mut self, restore_focus: Option<String>) {
        self.restore_focus = restore_focus;
    }

    /// Closes the modal.
    pub fn close(&mut self, cx: &mut Context<BigPicture>) {
        if !self.frame.visible() {
            return;
        }
        self.launch.close(self.access, cx);
        if let Some(cloud) = self.cloud_game.take() {
            cloud.restore();
        }
        if self.unmount_on_close {
            self.frame.motion.hide_now();
        } else {
            self.frame.set_visible(false);
        }
        self.pending_restore = self.restore_focus.take();
    }

    /// The tabs that show for `game`.
    fn tabs(&self, game: &LibraryGame) -> Vec<(TabId, SharedString)> {
        let shop = game.shop();
        let platform = game.str("platform");
        // the main window's cached user details and subscription check
        let signed_in = crate::app::user_details().is_some_and(|u| u.is_object());
        let subscribed = crate::services::library_sync::has_active_subscription();
        // Hydra Cloud: cloud saves v2, or a classics game's emulation
        // saves
        let cloud_v2 =
            hydra_cloud_save::eligibility::is_v2_eligible(shop, platform, game.object_id())
                && signed_in
                && subscribed;
        let emulation =
            emulation_saves::emulation_platform(game).is_some() && signed_in && subscribed;
        // the main window's own check (Linux, or
        // `HYDRA_DEV_SHOW_COMPATIBILITY` to see its layout)
        let compatibility = crate::game::compat::available();
        let downloads = shop != "custom";

        let mut tabs = vec![
            (TabId::Launch, tr("game_details.settings_category_launch")),
            (
                TabId::Customization,
                tr("game_details.settings_category_customization"),
            ),
        ];
        if cloud_v2 {
            tabs.push((
                TabId::HydraCloud,
                tr("game_details.settings_category_hydra_cloud"),
            ));
        }
        // (a game with emulation saves is never v2-eligible: "Hydra Cloud")
        if emulation {
            tabs.push((
                TabId::EmulationSaves,
                tr("game_details.settings_category_hydra_cloud"),
            ));
        }
        if compatibility {
            tabs.push((
                TabId::Compatibility,
                tr("game_details.settings_category_compatibility"),
            ));
        }
        if downloads {
            tabs.push((
                TabId::Downloads,
                tr("game_details.settings_category_downloads"),
            ));
        }
        tabs.push((
            TabId::DangerZone,
            tr("game_details.settings_category_danger_zone"),
        ));
        tabs
    }

    /// The modal while it is mounted (a portal), for `game`: the opener's
    /// current record of the game it was opened for.
    pub fn render(
        &mut self,
        game: Option<&LibraryGame>,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        // the next frame after the close: the opener's focus item
        if let Some(id) = self.pending_restore.take() {
            crate::big_picture::nav::set_focus(&id, window);
        }
        let game = game.filter(|g| g.shop() == self.shop && g.object_id() == self.object_id)?;
        let tabs = self.tabs(game);
        // an unavailable tab falls back to Launch
        if !tabs.iter().any(|(id, _)| *id == self.active) {
            self.active = TabId::Launch;
        }
        let access = self.access;
        let preferred = hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets(
            Some(&*game.0),
            None,
        );
        let active = self.active;
        let mut modal = SidebarModal::controlled(
            self.modal_id.clone(),
            crate::big_picture::components::exact(&tr("header.settings")),
            active.key(),
            handler(access, |m, _, cx| m.close(cx)),
        );
        modal.cover_image = Some(preferred.hero_src.clone()).filter(|s| !s.is_empty());
        modal.tabs = tabs
            .iter()
            .map(|(id, label)| {
                SidebarModalTab::new(id.key(), crate::big_picture::components::exact(label))
            })
            .collect();
        modal.content_entry_focus_id = Some(active.entry_focus_id().to_string());
        // height: min(672px, the window's less 64px)
        modal.height = Some(672f32.min(f32::from(window.viewport_size().height) - 64.));
        // the content is clipped
        modal.content_overflow_hidden = true;
        modal.on_active_tab_change = Some(Rc::new(move |key, _, cx| {
            if let Some(id) = TabId::from_key(key) {
                update(access, cx, |m, _| {
                    if id == TabId::HydraCloud && m.active != id {
                        crate::cloud_save::destinations::bp_panel_opened();
                    }
                    m.active = id;
                });
            }
        }));
        // the content column: the dialog less its border and the 256px
        // tabs; its top (the dialog is centred)
        let viewport = window.viewport_size();
        let content_w = (f32::from(viewport.width) * 0.92).min(1024.) - 2. - 256.;
        let modal_h = 672f32.min(f32::from(viewport.height) - 64.);
        let content_top = (f32::from(viewport.height) - modal_h) / 2. + 1.;
        // the cloud save state is one for the whole app, and still the last game
        // page's when the settings opened from Home, the library or the sidebar
        if active == TabId::HydraCloud
            && self.frame.visible()
            && !crate::cloud_save::page::shows_game(&self.shop, &self.object_id)
        {
            let taken = crate::cloud_save::page::OptionsGame::open(&self.shop, &self.object_id);
            self.cloud_game = self.cloud_game.take().or(taken);
        }
        let launch = &mut self.launch;
        let customization = &mut self.customization;
        let danger = &mut self.danger;
        let cloud = &mut self.cloud;
        let emulation_saves = &mut self.emulation_saves;
        let compatibility = &mut self.compatibility;
        // a tab's content unmounts when another one shows
        if active != TabId::EmulationSaves {
            emulation_saves.unmount();
        }
        if active != TabId::Compatibility {
            compatibility.unmount();
        }
        // each portal goes to the shell's modal layer in this order (the
        // settings, then the dialogs over it)
        let settings = modal.render(&mut self.frame, window, |_, window| match active {
            TabId::Launch => launch.render(access, game, content_w, content_top, window, cx),
            TabId::Customization => customization.render(
                access,
                game,
                content_w,
                content_top,
                modal_h - 2.,
                window,
                cx,
            ),
            TabId::Downloads => danger::render_downloads(access, content_w, content_top, window),
            TabId::DangerZone => danger.render(access, game, content_w, content_top, window),
            TabId::HydraCloud => cloud.render(access, content_w, content_top, window),
            TabId::EmulationSaves => {
                emulation_saves.render(access, game, content_w, content_top, window, cx)
            }
            TabId::Compatibility => compatibility.render(access, game, window),
        });
        if let Some(settings) = settings {
            crate::big_picture::components::modal::layer_portal(settings);
        }
        // the portals over it: the danger zone's confirmation, the Download
        // tab's download modal
        let confirmation = self.danger.render_confirmation(access, game, window);
        self.danger.render_shots_confirmation(access, game, window);
        self.cloud
            .render_conflict(cloud::Host::Settings(access), window);
        self.emulation_saves.render_confirmation(access, window);
        if let Some(modal) = self
            .emulation_restore
            .render(&restore_props(access), window)
        {
            crate::big_picture::components::modal::layer_portal(modal);
        }
        self.launch.render_port_confirmation(access, game, window);
        self.compatibility.render_question(access, game, window);
        let download = self.download_modal.render(window, cx);
        self.explorer.render(window);
        // (None from each: they are in the layer)
        let portals: Vec<AnyElement> = [confirmation, download].into_iter().flatten().collect();
        (!portals.is_empty()).then(|| div().children(portals).into_any_element())
    }
}

/// A line height truncated to 1/64 px, the fractional layout's unit; GPUI
/// rounds a line to whole pixels.
pub(super) fn chromium_line(line_height: f32) -> f32 {
    (line_height * 64.).floor() / 64.
}

/// The visual lines `text` takes at `size` in `width` (Space Grotesk 400).
pub(super) fn line_count(text: &str, size: f32, width: f32, window: &Window) -> usize {
    let run = gpui::TextRun {
        len: text.len(),
        font: gpui::font(theme::FONT),
        color: gpui::Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
        letter_spacing: None,
    };
    window
        .text_system()
        .shape_text(
            SharedString::from(text.to_string()),
            px(size),
            &[run],
            Some(px(width.max(1.))),
            None,
        )
        .map(|s| s.line_count())
        .unwrap_or(1)
        .max(1)
}

/// A section description's max width: 72 "0"s (Space Grotesk's "0" is
/// 0.641em at 14px).
pub(super) const DESCRIPTION_MAX_W: f32 = 72. * 14. * 0.641;

/// A painted edge snapped to a whole pixel (ties up).
fn snap(y: f32) -> f32 {
    (y + 0.5).floor()
}

/// A fractional layout down a tab's column. GPUI rounds every set length
/// (a 19.6px line is 20px), so a box with a fractional height takes its
/// painted one instead: the distance between its snapped edges at its
/// fractional position.
pub(super) struct Flow {
    /// The next box's top in the window, fractional.
    y: f32,
}

impl Flow {
    pub(super) fn new(top: f32) -> Self {
        Flow { y: top }
    }

    /// A box with a whole-pixel height (or a gap).
    pub(super) fn advance(&mut self, h: f32) {
        self.y += h;
    }

    /// A box of fractional height `h`: its painted height.
    pub(super) fn take(&mut self, h: f32) -> f32 {
        let start = snap(self.y);
        self.y += h;
        snap(self.y) - start
    }
}

/// A settings section: a title, a description and the content
/// (`content_h` tall), `width` wide. Texts go through the exact-text
/// translation tables (`exact`), as every Big Picture text does.
pub(super) fn settings_section(
    title: SharedString,
    description: SharedString,
    width: f32,
    flow: &mut Flow,
    content_h: f32,
    content: impl IntoElement,
    window: &Window,
) -> gpui::Div {
    settings_section_with(
        title,
        description,
        width,
        flow,
        content_h,
        content,
        false,
        window,
    )
}

/// [`settings_section`] whose content fills the rest of the section.
#[allow(clippy::too_many_arguments)]
pub(super) fn settings_section_with(
    title: SharedString,
    description: SharedString,
    width: f32,
    flow: &mut Flow,
    content_h: f32,
    content: impl IntoElement,
    fill: bool,
    window: &Window,
) -> gpui::Div {
    let title = crate::big_picture::components::exact(&title);
    let description = crate::big_picture::components::exact(&description);
    // the description in fractional lines (19.6 is 1254/64 px)
    let lines = line_count(&description, 14., width.min(DESCRIPTION_MAX_W), window);
    flow.advance(16. + theme::SPACING_UNIT);
    let description_h = flow.take(lines as f32 * chromium_line(19.6));
    flow.advance(theme::spacing(4.) + content_h);
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(theme::SPACING_UNIT))
                .w_full()
                .min_w_0()
                .child(
                    // font-size 16px, line-height 1
                    crate::big_picture::pages::library::hero::tight_line(16., 16.)
                        .min_h_0()
                        .text_color(theme::text())
                        .opacity(0.8)
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(
                    div()
                        .max_w(px(DESCRIPTION_MAX_W))
                        .h(px(description_h))
                        .min_h_0()
                        .text_color(theme::text())
                        .opacity(0.5)
                        .text_size(px(14.))
                        .line_height(px(19.6))
                        .child(description),
                ),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .when(fill, |d| d.flex().flex_col().flex_1().min_h_0())
                .child(content),
        )
}
