//! The cloud saves section's Restore and Rename modals: Restore is the
//! shared restore modal (`big_picture/modals/emulation_restore.rs`, which
//! the game settings' cloud tab uses too).
//!
//! Data through the main window's backend: the restore modal's (see its
//! file) and `update_label`.
//!
//! Test runs: the restore modal's guards (see its file); Rename (an account
//! write) only logs.

use std::time::Instant;

use gpui::{
    AnyElement, App, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div, px,
};
use gpui_elements::editable_text::EditableTextState;
use hydra_emulators::emulation_saves::CloudSave;

use super::detail::settings_toast;
use super::with_state;
use crate::app::tr;
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle, layer_portal};
use crate::big_picture::components::{exact, toast};
use crate::big_picture::modals::emulation_restore;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;

/// The modals' focus ids.
const RESTORE_REGION_ID: &str = "emulation-cloud-restore-modal-region";
const RESTORE_ACTIONS_REGION_ID: &str = "emulation-cloud-restore-modal-actions";
const RESTORE_PICK_ID: &str = "emulation-cloud-restore-pick-button";
const RESTORE_CONFIRM_ID: &str = "emulation-cloud-restore-confirm";
const RENAME_REGION_ID: &str = "emulation-cloud-rename-modal-region";
const RENAME_ACTIONS_REGION_ID: &str = "emulation-cloud-rename-modal-actions";
const RENAME_INPUT_ID: &str = "emulation-cloud-rename-input";
const RENAME_CONFIRM_ID: &str = "emulation-cloud-rename-confirm";
/// The Rename modal's Cancel.
const RENAME_CANCEL_ID: &str = "emulation-cloud-rename-cancel";

/// The restore modal's state while it is mounted.
pub type Restore = emulation_restore::RestoreModal;

/// The Rename modal's state; the field outlives a close.
#[derive(Default)]
pub struct Rename {
    pub motion: ModalMotion,
    save: Option<CloudSave>,
    input: Option<InputState>,
    /// The trimmed value is empty, kept current by an observer.
    empty: bool,
    busy: bool,
    focus_due: bool,
    _observer: Option<gpui::Subscription>,
}

fn with_rename<R: Default>(cx: &mut App, f: impl FnOnce(&mut Rename) -> R) -> R {
    let mut out = R::default();
    with_state(cx, |state| out = f(&mut state.cloud.rename));
    out
}

// ---- Restore ---------------------------------------------------------------

/// The restore modal's `Props`: the shared modal with the section's ids,
/// the emulation settings' modal look, the settings toasts, and the saves
/// loaded again once restored.
fn restore_props(system: Option<String>) -> emulation_restore::Props {
    emulation_restore::Props {
        access: emulation_restore::access(|root| &mut root.pages.settings.emulation.cloud.restore),
        layer_id: "emulation-cloud-restore-modal",
        region_id: RESTORE_REGION_ID,
        actions_region_id: RESTORE_ACTIONS_REGION_ID,
        pick_id: RESTORE_PICK_ID,
        confirm_id: RESTORE_CONFIRM_ID,
        settings_modal_class: true,
        toast_options: settings_toast,
        on_restored: std::sync::Arc::new(move |cx| {
            if let Some(system) = system.clone() {
                super::cloud_saves::reload(system, cx);
            }
        }),
    }
}

/// Opens the restore modal on a save, which loads the save's targets.
pub fn open_restore(save: CloudSave, platform: String, cx: &mut App) {
    // opening only loads the targets: `on_restored` comes from the render's
    // `Props`, which know the section's system
    emulation_restore::open(&restore_props(None), save, platform, cx);
}

/// Test runs: `HYDRA_DEV_OPEN_RESTORE=emulation-cloud-restore-modal` opens
/// the modal for the first save listed, with the menu item's platform (the
/// save's, else the system's first).
pub(super) fn dev_open_restore(save: CloudSave, system: &str, cx: &mut App) {
    if !emulation_restore::dev_open_due("emulation-cloud-restore-modal") {
        return;
    }
    let platform = if save.platform.is_empty() {
        crate::emulation_saves::cloud_platforms(system)
            .first()
            .map(|p| p.to_string())
            .unwrap_or_default()
    } else {
        save.platform.clone()
    };
    open_restore(save, platform, cx);
}

// ---- Rename ----------------------------------------------------------------

/// Opens Rename: the field takes the save's label, else its file name.
pub fn open_rename(save: CloudSave, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    root.update(cx, |root, cx| {
        if root.pages.settings.emulation.cloud.rename.input.is_none() {
            let input = InputState::new(cx);
            let observer = cx.observe(&input.text, |root, text: Entity<EditableTextState>, cx| {
                let empty = text.read(cx).as_str().trim().is_empty();
                root.pages.settings.emulation.cloud.rename.empty = empty;
                cx.notify();
            });
            let rename = &mut root.pages.settings.emulation.cloud.rename;
            rename.input = Some(input);
            rename._observer = Some(observer);
        }
        let value = save.name().to_string();
        if let Some(input) = &root.pages.settings.emulation.cloud.rename.input {
            input.set_value(&value, cx);
        }
        let rename = &mut root.pages.settings.emulation.cloud.rename;
        rename.empty = value.trim().is_empty();
        rename.save = Some(save);
        rename.busy = false;
        rename.focus_due = true;
        rename.motion.set_visible(true, Instant::now());
        cx.notify();
    });
}

fn close_rename(cx: &mut App) {
    with_rename(cx, |r| r.motion.set_visible(false, Instant::now()));
}

/// Rename: the trimmed value; the modal stays open on failure.
fn confirm_rename(system: String, cx: &mut App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let (save, value) = {
        let rename = &root.read(cx).pages.settings.emulation.cloud.rename;
        (
            rename.save.clone(),
            rename
                .input
                .as_ref()
                .map(|i| i.value(cx).trim().to_string())
                .unwrap_or_default(),
        )
    };
    let Some(save) = save else { return };
    if value.is_empty() {
        return;
    }
    if hydra_core::test_mode::account_writes_blocked() {
        log::info!(
            "test mode: blocked renaming the cloud save {} (an account write)",
            save.id
        );
        return;
    }
    with_rename(cx, |r| r.busy = true);
    let handles = crate::emulation_saves::handles();
    let id = save.id.clone();
    crate::ui_thread::spawn(
        "bp-cloud-rename",
        move || {
            hydra_emulators::emulation_saves::update_label(&handles.api, &handles.db, &id, &value)
        },
        move |result, cx| {
            with_rename(cx, |r| r.busy = false);
            match result {
                Ok(_) => {
                    toast::show_success("Cloud save renamed", settings_toast(), cx);
                    super::cloud_saves::reload(system, cx);
                    close_rename(cx);
                }
                Err(e) => {
                    log::error!("Failed to rename emulation save: {e}");
                    toast::show_error("Failed to rename cloud save", settings_toast(), cx);
                }
            }
        },
    );
}

/// The Rename modal.
fn render_rename(r: &Rename, system: &str, window: &mut Window) -> Option<AnyElement> {
    let input = r.input.as_ref()?;
    let viewport_w = f32::from(window.viewport_size().width);
    if r.focus_due && r.motion.visible() {
        window.on_next_frame(|window, cx| {
            nav::request_focus_when_available(RENAME_INPUT_ID, window);
            with_rename(cx, |r| r.focus_due = false);
        });
    }
    let busy = r.busy;
    let empty = r.empty;
    let system = system.to_string();
    Modal {
        layer_id: "emulation-cloud-rename-modal".into(),
        title: tr("settings.cloud_rename_title"),
        description: Some(tr("settings.cloud_rename_description")),
        initial_focus_id: None,
        on_close: Handler::new(|_, cx| close_rename(cx)),
        close_on_backdrop: true,
        close_on_b: true,
        busy: false,
        style: ModalStyle {
            // the emulation settings' modal: 820px, at most the window less 64px
            width: 820f32.min(viewport_w - 64.),
            ..ModalStyle::default()
        },
        cover_image: None,
    }
    .render(&r.motion, window, move |window| {
        Group::vertical(RENAME_REGION_ID).scope(|| {
            let field = InputField {
                input: Input {
                    state: input,
                    focus_id: RENAME_INPUT_ID,
                    placeholder: SharedString::default(),
                    icon_left: None,
                    navigation_overrides: None,
                    collapsed: false,
                },
                extras: InputExtras {
                    label: Some(tr("settings.cloud_rename_label")),
                    ..InputExtras::default()
                },
            }
            .render(window);
            let cancel = Button::new(RENAME_CANCEL_ID, exact("Cancel"))
                .variant(Variant::Secondary)
                .ring_color(theme::primary())
                .disabled(busy)
                .on_click(Handler::new(|_, cx| close_rename(cx)))
                .render(window);
            let confirm = Button::new(RENAME_CONFIRM_ID, tr("settings.cloud_rename_confirm"))
                .ring_color(theme::primary())
                .loading(busy)
                .disabled(empty)
                .on_click(Handler::new(move |_, cx| {
                    confirm_rename(system.clone(), cx)
                }))
                .render(window);
            let actions = Group::horizontal(RENAME_ACTIONS_REGION_ID).scope(|| {
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(16.))
                    .child(cancel)
                    .child(confirm)
                    .into_any_element()
            });
            // the rename body: a column, 16px apart; grayscale as the restore
            // modal's
            div()
                .grayscale_text()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(nav::elements::region_probe(RENAME_REGION_ID))
                .child(field)
                .child(actions)
                .into_any_element()
        })
    })
}

/// Both modals, in the modal layer (built after the section).
pub fn render_modals(restore: &Restore, rename: &Rename, system: &str, window: &mut Window) {
    if let Some(modal) = restore.render(&restore_props(Some(system.to_string())), window) {
        layer_portal(modal);
    }
    if let Some(modal) = render_rename(rename, system, window) {
        layer_portal(modal);
    }
}
