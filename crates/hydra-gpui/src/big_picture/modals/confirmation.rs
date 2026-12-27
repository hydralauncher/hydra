//! A confirmation modal: a description and Cancel / confirm buttons
//! (Cancel focused first).

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, Window, div, px};

use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::nav::{self, Handler, elements::Group};

const CONTENT_REGION_ID: &str = "confirmation-modal-content";
const ACTIONS_REGION_ID: &str = "confirmation-modal-actions";
pub const CANCEL_BUTTON_ID: &str = "confirmation-modal-cancel-button";

pub struct ConfirmationModal {
    pub layer_id: String,
    pub title: SharedString,
    pub description: SharedString,
    pub confirm_label: SharedString,
    pub cancel_label: SharedString,
    pub on_close: Handler,
    pub on_confirm: Handler,
    pub loading: bool,
    pub danger: bool,
    pub close_on_backdrop: bool,
    /// The modal's look: [`style`], or a caller's own (the power menu blurs
    /// its backdrop).
    pub style: ModalStyle,
    /// `.power-menu-confirmation-backdrop .confirmation-modal__actions
    /// .button`: 36px tall, 8px corners, 16px text.
    pub power_buttons: bool,
}

/// `.confirmation-modal`: `width: min(640px, 100vw - 32px)`.
pub fn style(window: &Window) -> ModalStyle {
    let viewport_w = f32::from(window.viewport_size().width);
    ModalStyle {
        width: 640f32.min(viewport_w - 32.),
        ..ModalStyle::default()
    }
}

/// The "Also delete the original archive" checkbox above the actions (a
/// downloaded game's files with its archive kept).
#[derive(Clone)]
pub struct SourceArchiveOption {
    pub checked: bool,
    pub on_change: std::rc::Rc<dyn Fn(bool, &mut Window, &mut gpui::App)>,
}

const SOURCE_ARCHIVE_ID: &str = "confirmation-modal-source-archive";

impl ConfirmationModal {
    pub fn render(self, motion: &ModalMotion, window: &mut Window) -> Option<AnyElement> {
        self.render_with(motion, None, None, window)
    }

    /// [`ConfirmationModal::render`] with a [`SourceArchiveOption`].
    pub fn render_with_source_archive(
        self,
        motion: &ModalMotion,
        source_archive: Option<SourceArchiveOption>,
        window: &mut Window,
    ) -> Option<AnyElement> {
        self.render_with(motion, source_archive, None, window)
    }

    /// [`ConfirmationModal::render`] with a second action, between the other
    /// two buttons.
    pub fn render_with_other(
        self,
        motion: &ModalMotion,
        other: Option<(SharedString, Handler)>,
        window: &mut Window,
    ) -> Option<AnyElement> {
        self.render_with(motion, None, other, window)
    }

    fn render_with(
        self,
        motion: &ModalMotion,
        source_archive: Option<SourceArchiveOption>,
        other: Option<(SharedString, Handler)>,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let loading = self.loading;
        let danger = self.danger;
        let cancel_label = self.cancel_label.clone();
        let confirm_label = self.confirm_label.clone();
        let on_close = self.on_close.clone();
        let on_confirm = self.on_confirm.clone();
        let power_buttons = self.power_buttons;
        Modal {
            layer_id: self.layer_id,
            title: self.title,
            description: Some(self.description),
            initial_focus_id: Some(CANCEL_BUTTON_ID.into()),
            on_close: self.on_close,
            close_on_backdrop: self.close_on_backdrop && !loading,
            close_on_b: true,
            busy: loading,
            style: self.style,
            cover_image: None,
        }
        .render(motion, window, move |window| {
            Group::vertical(CONTENT_REGION_ID).scope(|| {
                let actions = Group::horizontal(ACTIONS_REGION_ID).scope(|| {
                    let mut cancel = Button::new(CANCEL_BUTTON_ID, cancel_label)
                        .variant(Variant::Secondary)
                        .disabled(loading)
                        .on_click(on_close);
                    let mut confirm =
                        Button::new("confirmation-modal-confirm-button", confirm_label)
                            .variant(if danger {
                                Variant::Danger
                            } else {
                                Variant::Primary
                            })
                            .loading(loading)
                            .on_click(on_confirm);
                    if power_buttons {
                        cancel = cancel.power_style();
                        confirm = confirm.power_style();
                    }
                    let other = other.clone().map(|(label, on_click)| {
                        Button::new("confirmation-modal-other-button", label)
                            .variant(Variant::Secondary)
                            .disabled(loading)
                            .on_click(on_click)
                    });
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(16.))
                        .w_full()
                        .child(nav::elements::region_probe(ACTIONS_REGION_ID))
                        .child(cancel.render(window))
                        .children(other.map(|other| other.render(window)))
                        .child(confirm.render(window))
                });
                // the `SourceArchiveOption`: a block checkbox, disabled while
                // the action runs
                let archive = source_archive.as_ref().map(|option| {
                    let on_change = option.on_change.clone();
                    crate::big_picture::components::checkbox::Checkbox::new(
                        SOURCE_ARCHIVE_ID,
                        option.checked,
                    )
                    .label(crate::app::tr("downloads.delete_source_archive"))
                    .block(true)
                    .disabled(loading)
                    .on_change(move |checked, window, cx| on_change(checked, window, cx))
                    .render()
                });
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .w_full()
                    .child(nav::elements::region_probe(CONTENT_REGION_ID))
                    .children(archive)
                    .child(actions)
                    .into_any_element()
            })
        })
    }
}
