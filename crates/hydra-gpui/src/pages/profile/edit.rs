//! The edit profile modal and the image crop modal: the avatar (picked,
//! then cropped) and the display name, saved with `update_profile`; the
//! banner (picked, cropped, uploaded) and its menu. The crop is
//! `components::image_crop`.

use std::path::PathBuf;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, MotionDurationExt, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, millis, prelude::*, px, svg,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::ApiError;
use hydra_core::profile::{self, ImageChange};
use hydra_core::profile_image::{self, CropError};
use serde_json::{Map, Value};

use super::ProfilePage;
use super::rail::profile_avatar;
use crate::anim_image::Picture;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::image_crop;
use crate::components::modal::{ModalAnim, ModalSpec, modal_frame_pinned_sized};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::toast;
use crate::nav::NavEvent;
use crate::theme::{self, black, ease, hex};

/// div.edit-profile-modal__avatar-overlay's theme slot.
const OVERLAY: &str = crate::custom_theme::slot::EDIT_AVATAR_OVERLAY;
use crate::ui_thread;
const AVATAR_PREVIEW_PX: f32 = 128.0;

/// The display name field's maximum length.
const DISPLAY_NAME_MAX_LENGTH: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Variant {
    Avatar,
    Banner,
}

impl Variant {
    /// The cropped output size and the largest frame on screen.
    fn sizes(self) -> ((u32, u32), f32) {
        match self {
            Variant::Avatar => ((512, 512), 420.0),
            Variant::Banner => ((1600, 400), 720.0),
        }
    }

    fn max_bytes(self) -> u64 {
        match self {
            Variant::Avatar => profile::MAX_PROFILE_IMAGE_BYTES,
            Variant::Banner => profile::MAX_BACKGROUND_IMAGE_BYTES,
        }
    }
}

fn upload_failure_message(error: &ApiError) -> SharedString {
    match error {
        ApiError::Network(_) => tr("user_profile.image_network_failure"),
        ApiError::Status { status, .. } => {
            if matches!(
                error.code(),
                Some(
                    "subscription/active-subscription-required"
                        | "subscription/higher-tier-required"
                )
            ) {
                tr("user_profile.image_subscription_required")
            } else {
                tr_with(
                    "user_profile.image_server_rejected",
                    &[("status", hydra_i18n::Arg::Number(f64::from(*status)))],
                )
            }
        }
        ApiError::NotLoggedIn => tr("user_profile.try_again"),
    }
}

#[derive(Default)]
pub(super) struct Edit {
    pub open: Option<ModalAnim>,
    name: Option<Entity<EditableTextState>>,
    name_text: String,
    name_error: SharedString,
    submitted: bool,
    saving: bool,
    image: Option<PathBuf>,
    avatar: Option<Picture>,
    has_avatar: bool,
    /// the banner button's bounds (its menu opens under it)
    pub banner_anchor: super::BoundsCell,
    pub banner_uploading: bool,
    _subs: Vec<gpui::Subscription>,
}

impl ProfilePage {
    pub(super) fn open_edit(&mut self, cx: &mut Context<Self>) {
        let user = app::user_details();
        let name = user
            .as_ref()
            .and_then(|u| u.get("displayName"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let state = self.edit.name.get_or_insert_with(|| text_state(cx)).clone();
        let initial = name.clone();
        state.update(cx, |t, cx| t.emplace(&initial, cx));
        self.edit.name_text = name;
        self.edit.name_error = SharedString::default();
        self.edit.submitted = false;
        self.edit.saving = false;
        self.edit.image = None;
        self.edit.avatar = None;
        let sub = cx.subscribe(&state, |page: &mut Self, state, _: &TextChanged, cx| {
            // at most 50 UTF-16 units: what goes past them is cut as typed
            let text = state.read(cx).as_str().to_string();
            if text.encode_utf16().count() > DISPLAY_NAME_MAX_LENGTH {
                let mut units = 0;
                let cut: String = text
                    .chars()
                    .take_while(|c| {
                        units += c.len_utf16();
                        units <= DISPLAY_NAME_MAX_LENGTH
                    })
                    .collect();
                state.update(cx, |t, cx| t.emplace(&cut, cx));
                return;
            }
            page.edit.name_text = text;
            if page.edit.submitted {
                page.validate_name();
            }
            cx.notify();
        });
        self.edit._subs.push(sub);
        let url = user
            .as_ref()
            .and_then(|u| u.get("profileImageUrl"))
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .map(str::to_string);
        self.edit.has_avatar = url.is_some();
        if let Some(url) = url {
            let weak = cx.entity().downgrade();
            let device = (AVATAR_PREVIEW_PX * app::scale()).ceil() as u32;
            crate::images::load_processed_animated(
                url,
                move |img| crate::anim_image::fill(img.into_rgba8(), device, device),
                move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        if page.edit.image.is_none() {
                            page.edit.avatar = Some(image);
                            cx.notify();
                        }
                    });
                },
            );
        }
        self.edit.open = Some(ModalAnim::opening());
        cx.notify();
    }

    fn close_edit(&mut self, cx: &mut Context<Self>) {
        if self.edit.saving {
            return;
        }
        if let Some(anim) = self.edit.open.as_mut() {
            anim.close();
        }
        cx.notify();
    }

    fn validate_name(&mut self) -> bool {
        let error: SharedString = profile::display_name_error(&self.edit.name_text)
            .map(|key| tr(&format!("user_profile.{key}")))
            .unwrap_or_default();
        let ok = error.is_empty();
        self.edit.name_error = error;
        ok
    }

    /// Picks the avatar: animated pictures keep their frames for subscribers
    /// and become a still otherwise; then the crop.
    fn pick_avatar(&mut self, cx: &mut Context<Self>) {
        let subscriber = app::session(cx).read(cx).has_subscription;
        // the dialog filter's name: "Image" (not translated)
        let label = "Image".to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-avatar",
            move || {
                // HYDRA_DEV_PICK_FILE answers the dialog in scripted runs
                let path = match std::env::var_os("HYDRA_DEV_PICK_FILE") {
                    Some(path) => PathBuf::from(path),
                    None => crate::services::file_dialog::FileDialog::new()
                        .add_filter(&label, &["jpg", "jpeg", "png", "apng", "gif", "webp"])
                        .pick_file()?,
                };
                let meta = profile_image::metadata(&path);
                Some(if meta.is_animated && !subscriber {
                    profile_image::process(&path)
                } else {
                    Ok(path)
                })
            },
            move |picked, cx| {
                let Some(source) = picked else { return };
                let _ = weak.update(cx, |page, cx| match source {
                    Ok(path) => page.open_crop(path, Variant::Avatar, cx),
                    Err(error) => {
                        log::error!(target: "renderer", "Failed to process image: {error}");
                        let message = match error {
                            CropError::FrameTooBig => image_crop::dimensions_message(),
                            CropError::Unsupported(_) => tr("user_profile.image_unsupported"),
                            _ => tr("user_profile.image_process_failure"),
                        };
                        toast::error(message, cx);
                    }
                });
            },
        );
    }

    /// The crop modal: the avatar's crop goes to the edit form's
    /// preview, the banner's uploads.
    fn open_crop(&mut self, path: PathBuf, variant: Variant, cx: &mut Context<Self>) {
        let ((out_w, out_h), max_frame) = variant.sizes();
        let weak = cx.entity().downgrade();
        image_crop::open(
            image_crop::Request {
                path,
                output: (out_w, out_h),
                preserve_source_aspect: false,
                max_frame_width: Some(max_frame),
                title: tr(match variant {
                    Variant::Banner => "user_profile.crop_profile_banner",
                    Variant::Avatar => "user_profile.crop_profile_picture",
                }),
                description: Some(tr("user_profile.crop_profile_image_description")),
                error_message: tr("user_profile.image_process_failure"),
                max_bytes: Some(variant.max_bytes()),
                dimensions_message: image_crop::dimensions_message(),
                unsupported_message: tr("user_profile.image_unsupported"),
                too_large_message: tr_with(
                    match variant {
                        Variant::Banner => "user_profile.image_too_large_banner",
                        Variant::Avatar => "user_profile.image_too_large_avatar",
                    },
                    &[(
                        "size",
                        hydra_i18n::Arg::Number((variant.max_bytes() / (1024 * 1024)) as f64),
                    )],
                ),
                labels: image_crop::Labels::profile(),
                on_apply: Box::new(move |path, cx| {
                    let _ = weak.update(cx, |page, cx| match variant {
                        Variant::Banner => page.upload_banner(path, cx),
                        Variant::Avatar => {
                            page.edit.image = Some(path.clone());
                            page.edit.has_avatar = true;
                            let weak = cx.entity().downgrade();
                            let device = (AVATAR_PREVIEW_PX * app::scale()).ceil() as u32;
                            crate::images::load_processed_animated(
                                path.to_string_lossy().to_string(),
                                move |img| {
                                    crate::anim_image::fill(img.into_rgba8(), device, device)
                                },
                                move |image, cx| {
                                    let _ = weak.update(cx, |page, cx| {
                                        page.edit.avatar = Some(image);
                                        cx.notify();
                                    });
                                },
                            );
                            cx.notify();
                        }
                    });
                }),
                on_close: Box::new(|_| {}),
            },
            cx,
        );
    }

    /// Saves `{ displayName, profileImageUrl? }`, then loads the user and the
    /// profile again, closes and toasts.
    fn save_profile(&mut self, cx: &mut Context<Self>) {
        self.edit.submitted = true;
        if !self.validate_name() {
            cx.notify();
            return;
        }
        let mut fields = Map::new();
        fields.insert(
            "displayName".into(),
            Value::String(self.edit.name_text.clone()),
        );
        let image = self
            .edit
            .image
            .clone()
            .map(ImageChange::Upload)
            .unwrap_or(ImageChange::Keep);
        self.edit.saving = true;
        cx.notify();
        let has_image = matches!(image, ImageChange::Upload(_));
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-save",
            move || {
                profile::update_profile(
                    &api,
                    &hydra_store::http_client(),
                    fields,
                    image,
                    ImageChange::Keep,
                )
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.edit.saving = false;
                    match result {
                        Ok(response) => {
                            let merged = profile::merge_user_details(
                                app::user_details().as_ref(),
                                &response,
                            );
                            if let Some(map) = merged.as_object() {
                                app::patch_user_details(map, cx);
                            }
                            app::reload_user(cx);
                            page.reload_pub(cx);
                            page.close_edit(cx);
                            toast::success(tr("user_profile.saved_successfully"), cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "update profile: {error}");
                            toast::error(
                                if has_image {
                                    upload_failure_message(&error)
                                } else {
                                    tr("user_profile.try_again")
                                },
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn edit_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let name = self.edit.name.clone().unwrap_or_else(|| text_state(cx));
        let saving = self.edit.saving;
        let spans = app::i18n().rich("user_profile.privacy_hint", None, &[]);
        // the content's whole width (a narrower form would leave the right
        // side of the 400px modal empty and look shifted)
        div()
            .w_full()
            .flex()
            .flex_col()
            // the <form>: Enter in the display name submits it (implicit
            // submission; not while the disabled Save is saving)
            .on_action(cx.listener(
                |page, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                    if !page.edit.saving {
                        page.save_profile(cx);
                    }
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(
                        div().flex().justify_center().child(
                            div()
                                .id("edit-avatar")
                                // a <button> (the ring)
                                .map(crate::components::focus::keyboard_button)
                                .group("edit-avatar")
                                .relative()
                                .size(px(128.))
                                .bg(hex(theme::BACKGROUND))
                                .cursor_pointer()
                                // button.edit-profile-modal__avatar-container
                                .map(|d| {
                                    crate::custom_theme::apply::with_hover(
                                        crate::custom_theme::apply::surface(
                                            d,
                                            crate::custom_theme::slot::EDIT_AVATAR_CONTAINER,
                                            4.,
                                        ),
                                        crate::custom_theme::slot::EDIT_AVATAR_CONTAINER,
                                    )
                                })
                                .on_click(cx.listener(|page, _, _, cx| page.pick_avatar(cx)))
                                .child(profile_avatar(
                                    self.edit.avatar.clone(),
                                    self.edit.has_avatar,
                                    128.,
                                ))
                                .child(
                                    div()
                                        .id("edit-avatar-shade")
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(4.))
                                        .bg(black(0.7))
                                        .opacity(0.)
                                        // div.edit-profile-modal__avatar-overlay
                                        .map(|d| {
                                            crate::custom_theme::apply::surface(d, OVERLAY, 4.)
                                        })
                                        .transitions(|t| {
                                            crate::custom_theme::apply::eased(
                                                t.opacity(millis(200).with_easing(ease)),
                                                OVERLAY,
                                            )
                                        })
                                        .group_hover("edit-avatar", |s| {
                                            crate::custom_theme::apply::hover(
                                                s.opacity(1.),
                                                OVERLAY,
                                            )
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg()
                                                .path(icon("device-camera-38"))
                                                .size(px(38.))
                                                .text_color(
                                                    crate::custom_theme::apply::icon_color(OVERLAY)
                                                        .unwrap_or(hex(theme::MUTED)),
                                                ),
                                        ),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_color(hex(theme::BODY))
                                    .child(tr("user_profile.display_name")),
                            )
                            .child(
                                text_field("edit-display-name", &name, "", FieldTheme::Primary)
                                    .when(!self.edit.name_error.is_empty(), |d| {
                                        d.border_color(hex(theme::DANGER))
                                    }),
                            )
                            .when(!self.edit.name_error.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.67))
                                        .text_color(hex(theme::ERROR))
                                        .child(self.edit.name_error.clone()),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .pt(px(16.))
                    .flex()
                    .flex_wrap()
                    .text_size(px(11.67))
                    .children(spans.into_iter().map(|span| {
                        if span.component == Some(0) {
                            div()
                                .id("edit-privacy-settings")
                                // a link to /settings
                                .map(crate::components::focus::keyboard_link)
                                .text_color(hex(0xc0c1c7))
                                .cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.close_edit(cx);
                                    cx.emit(NavEvent::Navigate("/settings".into()));
                                }))
                                .child(span.text)
                                .into_any_element()
                        } else {
                            // flex items drop edge spaces from their width
                            div()
                                .text_color(hex(theme::BODY))
                                .child(app::keep_edge_spaces(&span.text))
                                .into_any_element()
                        }
                    })),
            )
            .child(
                div().pt(px(24.)).child(
                    div()
                        .id("edit-save")
                        .when(!saving, crate::components::focus::keyboard_button)
                        .h(px(40.))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.))
                        .bg(hex(theme::MUTED))
                        .text_size(px(theme::BUTTON_SIZE))
                        .text_color(hex(0x000000))
                        .transitions(|t| t.bg(millis(200).with_easing(ease)))
                        .when(!saving, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.bg(hex(0xdadbe1)))
                                .on_click(cx.listener(|page, _, _, cx| page.save_profile(cx)))
                        })
                        .when(saving, |d| d.opacity(theme::DISABLED_OPACITY))
                        .child(if saving {
                            tr("user_profile.saving")
                        } else {
                            tr("user_profile.save")
                        }),
                ),
            )
            .into_any_element()
    }

    /// The banner button: Hydra Cloud first, then the picker, or the menu
    /// (replace / remove) when there is a banner.
    pub(super) fn banner_clicked(&mut self, cx: &mut Context<Self>) {
        if self.edit.banner_uploading {
            return;
        }
        if !app::session(cx).read(cx).has_subscription {
            crate::hydra_cloud::show("customization");
            return;
        }
        let has_banner = self
            .profile
            .as_ref()
            .and_then(|p| p.get("backgroundImageUrl"))
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if !has_banner {
            self.pick_banner(cx);
            return;
        }
        let Some(anchor) = self.edit.banner_anchor.get() else {
            return;
        };
        let items = vec![
            crate::components::dropdown::Item::new(
                "replace",
                tr("user_profile.replace_banner"),
                "upload",
            ),
            crate::components::dropdown::Item::new(
                "remove",
                tr("user_profile.remove_banner"),
                "trash-16",
            ),
        ];
        let weak = cx.entity().downgrade();
        crate::components::dropdown::show(
            items,
            anchor,
            crate::components::dropdown::Align::End,
            move |id, _, cx| {
                let _ = weak.update(cx, |page, cx| match id {
                    "replace" => page.pick_banner(cx),
                    _ => page.confirm_remove_banner(cx),
                });
            },
            cx,
        );
    }

    fn pick_banner(&mut self, cx: &mut Context<Self>) {
        // the dialog filter's name: "Image" (not translated)
        let label = "Image".to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-banner",
            move || match std::env::var_os("HYDRA_DEV_PICK_FILE") {
                Some(path) => Some(PathBuf::from(path)),
                None => crate::services::file_dialog::FileDialog::new()
                    .add_filter(&label, &["jpg", "jpeg", "png", "apng", "gif", "webp"])
                    .pick_file(),
            },
            move |picked, cx| {
                let Some(path) = picked else { return };
                let _ = weak.update(cx, |page, cx| page.open_crop(path, Variant::Banner, cx));
            },
        );
    }

    /// Shows the picked file, PATCHes it, toasts and refetches.
    fn upload_banner(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.show_local_banner(&path, cx);
        self.edit.banner_uploading = true;
        cx.notify();
        self.update_banner(ImageChange::Upload(path), cx);
    }

    /// The remove-banner confirmation, then backgroundImageUrl: null.
    fn confirm_remove_banner(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        crate::components::modal::confirm(
            crate::components::modal::Confirm::new(
                tr("user_profile.remove_banner_modal_title"),
                tr("user_profile.remove_banner_confirmation"),
                tr("user_profile.remove"),
                tr("user_profile.cancel"),
                false,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.edit.banner_uploading = true;
                        page.update_banner(ImageChange::Remove, cx);
                        cx.notify();
                    });
                },
            ),
            cx,
        );
    }

    fn update_banner(&mut self, change: ImageChange, cx: &mut Context<Self>) {
        let api = app::api();
        let local = match &change {
            ImageChange::Upload(path) => Some(path.clone()),
            _ => None,
        };
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "banner-update",
            move || {
                let response = profile::update_profile(
                    &api,
                    &hydra_store::http_client(),
                    Map::new(),
                    ImageChange::Keep,
                    change,
                )?;
                let seeded = local.as_deref().and_then(|path| {
                    let url = response
                        .get("backgroundImageUrl")
                        .and_then(Value::as_str)
                        .filter(|url| !url.is_empty())?;
                    hydra_media::images::store_cached(url, path).then(|| url.to_string())
                });
                Ok::<_, ApiError>((response, seeded))
            },
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.edit.banner_uploading = false;
                    match result {
                        Ok((response, seeded)) => {
                            page.local_banner = seeded;
                            let merged = profile::merge_user_details(
                                app::user_details().as_ref(),
                                &response,
                            );
                            if let Some(map) = merged.as_object() {
                                app::patch_user_details(map, cx);
                            }
                            toast::success(tr("user_profile.background_image_updated"), cx);
                            app::reload_user(cx);
                            page.reload_pub(cx);
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "update banner: {error}");
                            toast::error(upload_failure_message(&error), cx);
                            page.local_banner = None;
                            page.reload_pub(cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The edit modal (the crop draws over it from the shell).
    pub(super) fn render_edit(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if self.edit.open.as_ref().is_some_and(|a| a.done(now)) {
            self.edit.open = None;
        }
        if self.edit.open.is_some() {
            let body = self.edit_body(cx);
            let anim = self.edit.open.as_ref().unwrap();
            if anim.running(now) {
                window.request_animation_frame();
                crate::shell::animating();
            }
            let weak = cx.entity().downgrade();
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                // a click outside doesn't close it; the modal's 400px, which
                // the full-width form can't stretch
                modal_frame_pinned_sized(
                    "edit-profile",
                    ModalSpec {
                        title: tr("user_profile.edit_profile"),
                        description: None,
                        large: false,
                        no_padding: false,
                        count: None,
                    },
                    400.,
                    anim,
                    now,
                    body,
                    move |_, cx| {
                        let _ = weak.update(cx, |page, cx| page.close_edit(cx));
                    },
                ),
            ));
        }
        out
    }
}
