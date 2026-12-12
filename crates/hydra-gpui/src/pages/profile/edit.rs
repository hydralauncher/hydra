//! The edit profile modal and the image crop modal: the avatar (picked,
//! then cropped) and the display name, saved with `update_profile`; the
//! banner (picked, cropped, uploaded). The crop is `components::image_crop`.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{Context, Entity, RenderImage, SharedString, Window};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::api::{ApiError, Options};
use hydra_core::frames::{self, FrameError, OwnedFrame};
use hydra_core::profile::{self, ImageChange};
use hydra_core::profile_banners;
use hydra_core::profile_image::{self, CropError};
use serde_json::{Map, Value};

use super::ProfilePage;
use super::edit_banners;
use super::tabs::TabStrip;
use crate::anim_image::Picture;
use crate::app::{self, tr, tr_count, tr_with};
use crate::components::image_crop;
use crate::components::modal::{ModalAnim, ModalScroll};
use crate::components::text_field::text_state;
use crate::components::toast;
use crate::services::gamification;
use crate::ui_thread;

const AVATAR_PREVIEW_PX: f32 = 96.0;
const BANNER_PREVIEW_PX: f32 = 760.0;
const PIXEL_AVATAR_PX: u32 = 512;

const DISPLAY_NAME_MAX_LENGTH: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Variant {
    Avatar,
    Banner,
}

impl Variant {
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

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum EditTab {
    #[default]
    Photo,
    Banner,
    Frames,
}

impl EditTab {
    pub(super) fn available() -> Vec<EditTab> {
        let mut tabs = vec![EditTab::Photo, EditTab::Banner];
        if gamification::enabled() {
            tabs.push(EditTab::Frames);
        }
        tabs
    }

    pub(super) fn label(self, owned: usize) -> SharedString {
        match self {
            EditTab::Photo => tr("user_profile.edit_profile_tab_photo"),
            EditTab::Banner => tr("user_profile.edit_profile_tab_banner"),
            EditTab::Frames if owned > 0 => tr_count(
                "user_profile.edit_profile_tab_frames_count",
                owned as f64,
                &[],
            ),
            EditTab::Frames => tr("user_profile.edit_profile_tab_frames"),
        }
    }
}

#[derive(Default)]
pub(super) struct OwnedState {
    pub frames: Arc<[OwnedFrame]>,
    pub equipped: Option<String>,
    pub loading: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum PhotoDraft {
    #[default]
    Current,
    New,
    None,
    Pixel,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum BannerDraft {
    #[default]
    Current,
    New,
    None,
}

#[derive(Clone)]
pub(super) struct NewImage {
    pub path: PathBuf,
    pub picture: Option<Picture>,
}

#[derive(Clone)]
pub(super) struct Pixel {
    pub svg: Arc<str>,
    pub tile: Arc<RenderImage>,
    pub preview: Arc<RenderImage>,
}

enum PhotoPlan {
    Keep,
    Remove,
    Upload(PathBuf),
    Pixel(Arc<str>),
}

#[derive(Default)]
pub(super) struct Edit {
    pub open: Option<ModalAnim>,
    pub name: Option<Entity<EditableTextState>>,
    pub name_text: String,
    pub tab: EditTab,
    pub tabs: TabStrip,
    pub photo: PhotoDraft,
    pub banner: BannerDraft,
    pub new_photo: Option<NewImage>,
    pub new_banner: Option<NewImage>,
    pub frame: Option<Option<String>>,
    pub owned: OwnedState,
    pub owned_locale: String,
    pub pixel: Option<(String, Pixel)>,
    pub pixel_loading: bool,
    pub saving: bool,
    pub downloading: Option<String>,
    pub session: u64,
    pub pills: super::pills::Pills,
    pub pane_scroll: ModalScroll,
    _subs: Vec<gpui::Subscription>,
}

pub(super) fn string_field(value: Option<&Value>, key: &str) -> Option<String> {
    value
        .and_then(|u| u.get(key))
        .and_then(Value::as_str)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
}

impl ProfilePage {
    pub(super) fn saved_name() -> String {
        string_field(app::user_details().as_ref(), "displayName").unwrap_or_default()
    }

    pub(super) fn open_edit(&mut self, cx: &mut Context<Self>) {
        self.open_edit_at(EditTab::Photo, cx);
    }

    pub(super) fn open_edit_at(&mut self, tab: EditTab, cx: &mut Context<Self>) {
        if self.edit.open.as_ref().is_some_and(|anim| !anim.closing) {
            return;
        }
        self.edit.session += 1;
        let name = Self::saved_name();
        let created = self.edit.name.is_none();
        let state = self.edit.name.get_or_insert_with(|| text_state(cx)).clone();
        let initial = name.clone();
        state.update(cx, |t, cx| t.emplace(&initial, cx));
        self.edit.name_text = name;
        if created {
            let sub = cx.subscribe(&state, |page: &mut Self, state, _: &TextChanged, cx| {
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
                cx.notify();
            });
            self.edit._subs.push(sub);
        }
        self.edit.tab = if EditTab::available().contains(&tab) {
            tab
        } else {
            EditTab::Photo
        };
        self.edit.tabs = TabStrip::default();
        self.edit.photo = PhotoDraft::Current;
        self.edit.banner = BannerDraft::Current;
        self.edit.new_photo = None;
        self.edit.new_banner = None;
        self.edit.frame = None;
        self.edit.owned = OwnedState {
            equipped: self.profile_frame().map(|frame| frame.key),
            ..OwnedState::default()
        };
        self.edit.saving = false;
        self.edit.downloading = None;
        self.edit.pane_scroll = ModalScroll::default();
        if let Some(user_id) = Self::signed_in_user_id() {
            edit_banners::preload(&user_id, cx.entity().downgrade());
        }
        self.load_pixel(cx);
        crate::components::gamification::frame::forget_failed_assets();
        self.load_owned_frames(cx);
        self.edit.open = Some(ModalAnim::opening());
        cx.notify();
    }

    pub(super) fn close_edit(&mut self, cx: &mut Context<Self>) {
        if self.edit.saving {
            return;
        }
        if let Some(anim) = self.edit.open.as_mut() {
            anim.close();
            self.edit.session += 1;
        }
        cx.notify();
    }

    fn load_owned_frames(&mut self, cx: &mut Context<Self>) {
        if !gamification::enabled() {
            return;
        }
        self.edit.owned.loading = true;
        let session = self.edit.session;
        let (api, locale) = (app::api(), app::i18n().language().to_string());
        self.edit.owned_locale = locale.clone();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-owned-frames",
            move || frames::fetch_owned(&api, &locale),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.edit.session != session {
                        return;
                    }
                    page.edit.owned = match result {
                        Ok(owned) => OwnedState {
                            frames: owned.frames.into(),
                            equipped: owned.equipped_frame_key,
                            loading: false,
                        },
                        Err(error) => {
                            log::error!(target: "renderer", "owned frames: {error}");
                            OwnedState {
                                equipped: page.profile_frame().map(|frame| frame.key),
                                ..OwnedState::default()
                            }
                        }
                    };
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn profile_frame(&self) -> Option<frames::EquippedFrame> {
        if !gamification::enabled() {
            return None;
        }
        self.profile.as_ref().and_then(frames::equipped)
    }

    pub(super) fn selected_frame(&self) -> Option<String> {
        match &self.edit.frame {
            Some(draft) => draft.clone(),
            None => self.edit.owned.equipped.clone(),
        }
    }

    fn frame_change(&self) -> Option<Option<String>> {
        self.edit
            .frame
            .clone()
            .filter(|draft| *draft != self.edit.owned.equipped)
    }

    fn load_pixel(&mut self, cx: &mut Context<Self>) {
        let Some(user_id) = Self::signed_in_user_id() else {
            return;
        };
        if self.edit.pixel_loading
            || self
                .edit
                .pixel
                .as_ref()
                .is_some_and(|(seed, _)| *seed == user_id)
        {
            return;
        }
        self.edit.pixel_loading = true;
        let (api, scale) = (app::api(), app::scale());
        let weak = cx.entity().downgrade();
        let seed = user_id.clone();
        ui_thread::spawn(
            "profile-pixel-avatar",
            move || {
                let query = [("seed", user_id), ("size", PIXEL_AVATAR_PX.to_string())];
                let svg = api.get_text("/avatars", &query, Options::public()).ok()?;
                let render = |size: f32| {
                    crate::images::rasterize_svg(svg.as_bytes(), (size * scale).ceil() as u32)
                        .map(crate::images::render_image)
                };
                Some(Pixel {
                    tile: render(64.)?,
                    preview: render(AVATAR_PREVIEW_PX)?,
                    svg: svg.into(),
                })
            },
            move |pixel, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.edit.pixel_loading = false;
                    if let Some(pixel) = pixel {
                        page.edit.pixel = Some((seed, pixel));
                    }
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn pixel(&self) -> Option<&Pixel> {
        let user_id = Self::signed_in_user_id()?;
        self.edit
            .pixel
            .as_ref()
            .filter(|(seed, _)| *seed == user_id)
            .map(|(_, pixel)| pixel)
    }

    pub(super) fn name_error(&self) -> Option<SharedString> {
        profile::display_name_error(self.edit.name_text.trim())
            .map(|key| tr(&format!("user_profile.{key}")))
    }

    pub(super) fn is_edit_dirty(&self) -> bool {
        let user = app::user_details();
        let has_photo = string_field(user.as_ref(), "profileImageUrl").is_some();
        let has_banner = string_field(user.as_ref(), "backgroundImageUrl").is_some();
        self.edit.name_text.trim() != Self::saved_name()
            || self.frame_change().is_some()
            || match self.edit.photo {
                PhotoDraft::None => has_photo,
                PhotoDraft::Current => false,
                PhotoDraft::New | PhotoDraft::Pixel => true,
            }
            || match self.edit.banner {
                BannerDraft::None => has_banner,
                BannerDraft::New => true,
                BannerDraft::Current => false,
            }
    }

    fn pick_image_file() -> Option<PathBuf> {
        match std::env::var_os("HYDRA_DEV_PICK_FILE") {
            Some(path) => Some(PathBuf::from(path)),
            None => crate::services::file_dialog::FileDialog::new()
                .add_filter("Image", &["jpg", "jpeg", "png", "apng", "gif", "webp"])
                .pick_file(),
        }
    }

    pub(super) fn pick_photo(&mut self, cx: &mut Context<Self>) {
        let subscriber = app::session(cx).read(cx).has_subscription;
        let session = self.edit.session;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "pick-avatar",
            move || {
                let path = Self::pick_image_file()?;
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
                    _ if page.edit.session != session => {}
                    Ok(path) => page.open_crop(path, Variant::Avatar, None, cx),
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

    pub(super) fn upload_banner_clicked(&mut self, cx: &mut Context<Self>) {
        if !app::session(cx).read(cx).has_subscription {
            crate::hydra_cloud::show("customization");
            return;
        }
        let session = self.edit.session;
        let weak = cx.entity().downgrade();
        ui_thread::spawn("pick-banner", Self::pick_image_file, move |picked, cx| {
            let Some(path) = picked else { return };
            let _ = weak.update(cx, |page, cx| {
                if page.edit.session == session {
                    page.open_crop(path, Variant::Banner, None, cx);
                }
            });
        });
    }

    pub(super) fn game_banner_clicked(&mut self, key: String, url: String, cx: &mut Context<Self>) {
        if self.edit.downloading.is_some() {
            return;
        }
        if !app::session(cx).read(cx).has_subscription {
            crate::hydra_cloud::show("customization");
            return;
        }
        self.edit.downloading = Some(key);
        cx.notify();
        let session = self.edit.session;
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-banner-download",
            move || profile_banners::download_hero(&url),
            move |downloaded, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if page.edit.session != session {
                        if let Ok(Some(path)) = downloaded {
                            let _ = std::fs::remove_file(path);
                        }
                        return;
                    }
                    page.edit.downloading = None;
                    match downloaded {
                        Ok(Some(path)) => {
                            page.open_crop(path.clone(), Variant::Banner, Some(path), cx)
                        }
                        Ok(None) => toast::error(tr("user_profile.try_again"), cx),
                        Err(error) => {
                            log::error!(target: "renderer", "download hero: {error}");
                            toast::error(tr("user_profile.try_again"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    fn open_crop(
        &mut self,
        path: PathBuf,
        variant: Variant,
        cleanup: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let ((out_w, out_h), max_frame) = variant.sizes();
        let session = self.edit.session;
        let weak = cx.entity().downgrade();
        let cleanup = Rc::new(cleanup);
        let cleanup_on_close = cleanup.clone();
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
                on_apply: Box::new(move |cropped, cx| {
                    if let Some(source) = cleanup.as_ref() {
                        let _ = std::fs::remove_file(source);
                    }
                    let _ = weak.update(cx, |page, cx| {
                        if page.edit.session == session {
                            page.cropped(variant, cropped, cx);
                        } else {
                            let _ = std::fs::remove_file(&cropped);
                        }
                    });
                }),
                on_close: Box::new(move |_| {
                    if let Some(source) = cleanup_on_close.as_ref() {
                        let _ = std::fs::remove_file(source);
                    }
                }),
            },
            cx,
        );
    }

    fn cropped(&mut self, variant: Variant, path: PathBuf, cx: &mut Context<Self>) {
        let scale = app::scale();
        let weak = cx.entity().downgrade();
        match variant {
            Variant::Avatar => {
                self.edit.new_photo = Some(NewImage {
                    path: path.clone(),
                    picture: None,
                });
                self.edit.photo = PhotoDraft::New;
                let device = (AVATAR_PREVIEW_PX * scale).ceil() as u32;
                crate::images::load_processed_animated(
                    path.to_string_lossy().to_string(),
                    move |img| crate::anim_image::fill(img.into_rgba8(), device, device),
                    move |image, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(new) = page.edit.new_photo.as_mut()
                                && new.path == path
                            {
                                new.picture = Some(image);
                                cx.notify();
                            }
                        });
                    },
                );
            }
            Variant::Banner => {
                self.edit.new_banner = Some(NewImage {
                    path: path.clone(),
                    picture: None,
                });
                self.edit.banner = BannerDraft::New;
                let width = (BANNER_PREVIEW_PX * scale).ceil() as u32;
                crate::images::load_processed_animated(
                    path.to_string_lossy().to_string(),
                    move |img| crate::anim_image::fit_width(img.into_rgba8(), width),
                    move |image, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            if let Some(new) = page.edit.new_banner.as_mut()
                                && new.path == path
                            {
                                new.picture = Some(image);
                                cx.notify();
                            }
                        });
                    },
                );
            }
        }
        cx.notify();
    }

    pub(super) fn save_profile(&mut self, cx: &mut Context<Self>) {
        if self.edit.saving || self.name_error().is_some() || !self.is_edit_dirty() {
            return;
        }
        let user = app::user_details();
        let has_photo = string_field(user.as_ref(), "profileImageUrl").is_some();
        let has_banner = string_field(user.as_ref(), "backgroundImageUrl").is_some();
        let trimmed = self.edit.name_text.trim().to_string();
        let mut fields = Map::new();
        if trimmed != Self::saved_name() {
            fields.insert("displayName".into(), Value::String(trimmed));
        }
        let photo = match (self.edit.photo, &self.edit.new_photo, self.pixel()) {
            (PhotoDraft::New, Some(new), _) => PhotoPlan::Upload(new.path.clone()),
            (PhotoDraft::Pixel, _, Some(pixel)) => PhotoPlan::Pixel(pixel.svg.clone()),
            (PhotoDraft::Pixel, _, None) => {
                toast::error(tr("user_profile.try_again"), cx);
                return;
            }
            (PhotoDraft::None, _, _) if has_photo => PhotoPlan::Remove,
            _ => PhotoPlan::Keep,
        };
        let banner = match (self.edit.banner, &self.edit.new_banner) {
            (BannerDraft::New, Some(new)) => ImageChange::Upload(new.path.clone()),
            (BannerDraft::None, _) if has_banner => ImageChange::Remove,
            _ => ImageChange::Keep,
        };
        let frame_change = self.frame_change();
        let patch = !fields.is_empty()
            || !matches!(photo, PhotoPlan::Keep)
            || !matches!(banner, ImageChange::Keep);
        self.edit.saving = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "profile-save",
            move || {
                let mut equipped = None;
                let outcome = (|| {
                    if let Some(frame) = &frame_change {
                        frames::equip(&api, frame.as_deref()).map_err(|error| match error {
                            FrameError::Api(error) => error,
                            other => ApiError::Network(other.to_string()),
                        })?;
                        equipped = Some(frame.clone());
                    }
                    if !patch {
                        return Ok((Value::Null, None, None));
                    }
                    let http = hydra_store::http_client();
                    let mut pixel_file = None;
                    let photo = match photo {
                        PhotoPlan::Keep => ImageChange::Keep,
                        PhotoPlan::Remove => ImageChange::Remove,
                        PhotoPlan::Upload(path) => ImageChange::Upload(path),
                        PhotoPlan::Pixel(svg) => {
                            let image =
                                crate::images::rasterize_svg(svg.as_bytes(), PIXEL_AVATAR_PX)
                                    .ok_or_else(|| ApiError::Network("pixel avatar".into()))?;
                            let path = std::env::temp_dir()
                                .join(format!("hydra-pixel-avatar-{}.png", std::process::id()));
                            image
                                .save(&path)
                                .map_err(|e| ApiError::Network(e.to_string()))?;
                            pixel_file = Some(path.clone());
                            ImageChange::Upload(path)
                        }
                    };
                    let photo_source = match &photo {
                        ImageChange::Upload(path) => Some(path.clone()),
                        _ => None,
                    };
                    let banner_source = match &banner {
                        ImageChange::Upload(path) => Some(path.clone()),
                        _ => None,
                    };
                    let outcome = profile::update_profile(&api, &http, fields, photo, banner).map(
                        |response| {
                            let seed = |field: &str, source: Option<PathBuf>| {
                                let path = source?;
                                let url = response
                                    .get(field)
                                    .and_then(Value::as_str)
                                    .filter(|url| !url.is_empty())?;
                                hydra_media::images::store_cached(url, &path)
                                    .then(|| url.to_string())
                            };
                            let seeded_banner = seed("backgroundImageUrl", banner_source.clone());
                            let _ = seed("profileImageUrl", photo_source);
                            (response, seeded_banner, banner_source)
                        },
                    );
                    if let Some(path) = pixel_file {
                        let _ = std::fs::remove_file(path);
                    }
                    outcome
                })();
                (equipped, outcome)
            },
            move |(equipped, result), cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.edit.saving = false;
                    let put = equipped.is_some();
                    if let Some(key) = equipped {
                        page.edit.owned.equipped = key;
                    }
                    match result {
                        Ok((response, seeded_banner, banner_source)) => {
                            let merged = profile::merge_user_details(
                                app::user_details().as_ref(),
                                &response,
                            );
                            if let Some(map) = merged.as_object() {
                                app::patch_user_details(map, cx);
                            }
                            if let (Some(url), Some(path)) = (seeded_banner, banner_source) {
                                page.show_local_banner(&path, cx);
                                page.local_banner = Some(url);
                            }
                            app::reload_user(cx);
                            page.reload_pub(cx);
                            page.close_edit(cx);
                            toast::show(
                                toast::Kind::Success,
                                tr("user_profile.profile_updated"),
                                Some(tr("user_profile.profile_updated_hint")),
                                toast::DEFAULT_MS,
                                cx,
                            );
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "update profile: {error}");
                            if put {
                                app::reload_user(cx);
                                page.reload_pub(cx);
                            }
                            toast::error(tr("user_profile.try_again"), cx);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    pub(super) fn render_edit(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let mut out = Vec::new();
        if self.edit.open.as_ref().is_some_and(|a| a.done(now)) {
            self.edit.open = None;
        }
        if self.edit.open.as_ref().is_some_and(|anim| !anim.closing)
            && gamification::enabled()
            && !self.edit.owned.loading
            && self.edit.owned_locale != app::i18n().language()
        {
            self.load_owned_frames(cx);
        }
        if self.edit.open.is_some() {
            out.push(self.edit_layer(now, window, cx));
        }
        out
    }
}
