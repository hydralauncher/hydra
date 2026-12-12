use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Corners, FontWeight, ImageSource,
    InteractiveElement, IntoElement, MotionDurationExt, PaintQuad, ParentElement, Pixels,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, img,
    linear_color_stop, linear_gradient, millis, point, prelude::*, px, size, svg,
};
use hydra_core::frames::{FrameAsset, OwnedFrame};
use hydra_core::profile;

use super::edit::{BannerDraft, EditTab, PhotoDraft, string_field};
use super::edit_banners::{self, Banner};
use super::pills::Pills;
use super::rail::profile_avatar;
use super::tabs::{EDIT_TAB_SLOTS, TabItem};
use super::{ProfilePage, hero};
use crate::anim_image::Picture;
use crate::app::{self, tr, tr_count};
use crate::assets::icon;
use crate::components::cover::cover;
use crate::components::modal::{ModalSpec, modal_frame_pinned_box};
use crate::components::skeleton::skeleton;
use crate::components::text_field::{FieldTheme, field};
use crate::components::{ButtonTheme, button};
use crate::services::gamification;
use crate::theme::{self, black, ease, hex, white};

const CARD_MAX: f32 = 760.0;
const CARD_MARGIN: f32 = 48.0;
const PANE_PADDING: f32 = 16.0;
const SCROLLBAR_GUTTER: f32 = 9.0;
const GRID_GAP: f32 = 10.0;
const TILE_MIN: f32 = 118.0;
const TILE_WIDE_MIN: f32 = 200.0;
const TILE_ART_HEIGHT: f32 = 92.0;
const TILE_LABEL_MIN: f32 = 49.0;
const PREVIEW_HEIGHT: f32 = 200.0;
const SIZE_EPSILON: f32 = 0.5;
const PREVIEW_AVATAR_PX: f32 = 96.0;
const FRAME_TILE_AVATAR_PX: f32 = 56.0;
const COIN_ICON_PX: f32 = 24.0;
const TILE_BORDER: f32 = 2.0;
const WIDE_TILE_ASPECT: f32 = 4.0;

const INK: u32 = theme::MUTED;
const CHROME: u32 = theme::DARK_BACKGROUND;
const MUTED: u32 = 0xa6a7ad;

fn line() -> gpui::Rgba {
    white(0.08)
}

fn line_strong() -> gpui::Rgba {
    white(0.24)
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct Tile {
    id: SharedString,
    art: AnyElement,
    label: SharedString,
    hint: Option<SharedString>,
    icon: Option<Arc<RenderImage>>,
    selected: bool,
    upload: bool,
    wide: bool,
    disabled: bool,
    on_click: Option<Click>,
}

impl Tile {
    fn new(id: impl Into<SharedString>, art: AnyElement, label: SharedString, wide: bool) -> Self {
        Tile {
            id: id.into(),
            art,
            label,
            hint: None,
            icon: None,
            selected: false,
            upload: false,
            wide,
            disabled: false,
            on_click: None,
        }
    }

    fn upload(
        id: impl Into<SharedString>,
        label: SharedString,
        hint: SharedString,
        wide: bool,
    ) -> Self {
        let art = svg()
            .path(icon("upload"))
            .size(px(20.))
            .text_color(hex(INK))
            .into_any_element();
        Tile {
            upload: true,
            hint: Some(hint),
            ..Tile::new(id, art, label, wide)
        }
    }

    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn hint(mut self, hint: Option<SharedString>) -> Self {
        self.hint = hint;
        self
    }

    fn icon(mut self, icon: Option<Arc<RenderImage>>) -> Self {
        self.icon = icon;
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    fn on_click(mut self, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(on_click));
        self
    }

    fn art_height(&self, width: f32) -> f32 {
        if self.wide {
            ((width - 2.0) / 4.0).max(0.0)
        } else {
            TILE_ART_HEIGHT
        }
    }

    fn render(self, width: f32) -> AnyElement {
        let art_height = self.art_height(width);
        let label_box = tile_label(self.label, self.hint, self.icon);
        let art = div()
            .relative()
            .w_full()
            .h(px(art_height))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .border_b_1()
            .border_color(if self.upload { line_strong() } else { line() })
            .when(self.upload, |d| d.border_dashed())
            .child(dots())
            .child(self.art);
        let selected = self.selected;
        let disabled = self.disabled;
        let outline_id = SharedString::from(format!("{}-outline", self.id));
        let tile = div()
            .id(self.id)
            .map(crate::components::focus::keyboard_button)
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(line())
            .rounded(px(6.))
            .bg(hex(CHROME))
            .cursor_pointer()
            .transitions(|t| {
                t.border_color(millis(150).with_easing(ease))
                    .opacity(millis(150).with_easing(ease))
            })
            .hover(|s| s.border_color(line_strong()))
            .opacity(if disabled {
                theme::DISABLED_OPACITY
            } else {
                1.0
            })
            .when(disabled, |d| d.cursor_default())
            .when_some(self.on_click.filter(|_| !disabled), |d, on_click| {
                d.on_click(move |event, window, cx| on_click(event, window, cx))
            })
            .child(art)
            .child(label_box);
        let slot = if selected {
            crate::custom_theme::slot::EDIT_PROFILE_TILE_SELECTED
        } else {
            crate::custom_theme::slot::EDIT_PROFILE_TILE
        };
        let tile = crate::custom_theme::apply::with_hover(
            crate::custom_theme::apply::surface(tile, slot, 6.),
            slot,
        );
        div()
            .relative()
            .w(px(width))
            .flex_none()
            .child(
                div()
                    .id(outline_id)
                    .absolute()
                    .top(px(-4.))
                    .left(px(-4.))
                    .right(px(-4.))
                    .bottom(px(-4.))
                    .rounded(px(10.))
                    .border_2()
                    .border_color(if selected { white(0.6) } else { white(0.0) })
                    .transitions(|t| t.border_color(millis(150).with_easing(ease))),
            )
            .child(tile)
            .into_any_element()
    }
}

fn tile_label(
    label: SharedString,
    hint: Option<SharedString>,
    icon: Option<Arc<RenderImage>>,
) -> AnyElement {
    div()
        .min_h(px(TILE_LABEL_MIN))
        .px(px(10.))
        .pt(px(8.))
        .pb(px(10.))
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(icon.map(|icon| {
                    img(icon)
                        .size(px(16.))
                        .flex_none()
                        .rounded(px(2.))
                        .object_fit(gpui::ObjectFit::Cover)
                }))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(INK))
                        .child(label),
                ),
        )
        .children(hint.map(|hint| {
            div()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(hex(MUTED))
                .child(hint)
        }))
        .into_any_element()
}

fn dots() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds: Bounds<Pixels>, _, window, _| {
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let dot = 1.5;
            let mut y = 4.0;
            while y < height {
                let mut x = 4.0;
                while x < width {
                    window.paint_quad(
                        PaintQuad::new(Bounds::new(
                            bounds.origin + point(px(x - dot / 2.0), px(y - dot / 2.0)),
                            size(px(dot), px(dot)),
                        ))
                        .corner_radii(Corners::all(px(dot / 2.0)))
                        .background(white(0.04)),
                    );
                    x += 8.0;
                }
                y += 8.0;
            }
        },
    )
    .absolute()
    .inset_0()
}

fn skeleton_tile(width: f32, art_height: f32, started: Instant) -> AnyElement {
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .border_1()
        .border_color(line())
        .rounded(px(6.))
        .bg(hex(CHROME))
        .child(skeleton(None, art_height, 0., started, hex(0x444444)))
        .child(div().min_h(px(TILE_LABEL_MIN)))
        .into_any_element()
}

fn columns(content_w: f32, min: f32) -> (usize, f32) {
    let count = (((content_w + GRID_GAP) / (min + GRID_GAP)).floor() as usize).max(1);
    let width = (content_w - GRID_GAP * (count as f32 - 1.0)) / count as f32;
    (count, width)
}

fn grid(tiles: Vec<Tile>, content_w: f32, wide: bool, locked: bool) -> AnyElement {
    let (_, width) = columns(content_w, if wide { TILE_WIDE_MIN } else { TILE_MIN });
    div()
        .flex()
        .flex_wrap()
        .gap(px(GRID_GAP))
        .children(tiles.into_iter().map(|tile| {
            let disabled = locked || tile.disabled;
            tile.disabled(disabled).render(width)
        }))
        .into_any_element()
}

fn tile_grid(tiles: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(GRID_GAP))
        .children(tiles)
        .into_any_element()
}

fn section_header(label: Option<SharedString>, hint: SharedString, spaced: bool) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .mb(px(16.))
        .when(spaced, |d| d.mt(px(24.)))
        .children(label.map(|label| div().text_color(hex(theme::BODY)).child(label)))
        .child(
            div()
                .text_size(px(11.67))
                .text_color(hex(theme::BODY))
                .child(hint),
        )
        .into_any_element()
}

fn played_hint(seconds: f64) -> SharedString {
    let minutes = seconds / 60.0;
    if !profile::shows_hours(seconds) {
        tr_count(
            "user_profile.minutes_played",
            minutes.round(),
            &[("amount", profile::to_fixed(minutes, 0).into())],
        )
    } else {
        let hours = minutes / 60.0;
        tr_count(
            "user_profile.hours_played",
            hours.round(),
            &[("amount", app::i18n().format_number(hours.round()).into())],
        )
    }
}

fn photo_art(image: Option<ImageSource>, has_source: bool, size: f32) -> AnyElement {
    profile_avatar(image, has_source, size).into_any_element()
}

fn banner_art(picture: Option<&Picture>, gradient: Option<gpui::Background>) -> AnyElement {
    let mut art = div().relative().size_full().overflow_hidden();
    if let Some(gradient) = gradient {
        art = art.bg(gradient);
    }
    art.children(picture.map(cover)).into_any_element()
}

fn pills_of(page: &mut ProfilePage) -> &mut Pills {
    &mut page.edit.pills
}

impl ProfilePage {
    fn hero_background(&self) -> gpui::Background {
        let (from, to) = self.hero_colors;
        linear_gradient(
            135.,
            linear_color_stop(hero::rgba_u8(from), 0.),
            linear_color_stop(hero::rgba_u8(to), 1.),
        )
    }

    pub(super) fn edit_layer(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport = window.viewport_size();
        let card_w = (f32::from(viewport.width) - CARD_MARGIN).clamp(0.0, CARD_MAX);
        let card_h = (f32::from(viewport.height) - CARD_MARGIN).clamp(0.0, CARD_MAX);
        let scroll = self.edit.pane_scroll.clone();
        let overflows = f32::from(scroll.handle.max_offset().y) > SIZE_EPSILON;
        let content_w =
            (card_w - 2.0 - 2.0 * PANE_PADDING - if overflows { SCROLLBAR_GUTTER } else { 0.0 })
                .max(0.0);
        let body = self.edit_body(content_w, now, window, cx);
        let anim = self.edit.open.as_ref().unwrap();
        if anim.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let weak = cx.entity().downgrade();
        crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal_frame_pinned_box(
                "edit-profile",
                ModalSpec {
                    title: tr("user_profile.edit_profile"),
                    description: Some(tr("user_profile.edit_profile_description")),
                    large: false,
                    no_padding: true,
                    count: None,
                },
                card_w,
                card_h,
                anim,
                now,
                body,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_edit(cx));
                },
            ),
        )
    }

    fn edit_body(
        &mut self,
        content_w: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let preview = self.edit_preview(now, window, cx);
        let order = EditTab::available();
        let owned = self.edit.owned.frames.len();
        if !order.contains(&self.edit.tab) {
            self.edit.tab = EditTab::Photo;
        }
        let items = order
            .iter()
            .map(|tab| TabItem {
                label: tab.label(owned),
                count: 0,
                active: *tab == self.edit.tab,
            })
            .collect();
        let mut strip = std::mem::take(&mut self.edit.tabs);
        let tab_row = strip.render(
            EDIT_TAB_SLOTS,
            items,
            now,
            window,
            Rc::new(move |page: &mut ProfilePage, index, cx| {
                page.edit.tab = order[index];
                page.edit
                    .pane_scroll
                    .handle
                    .set_offset(point(px(0.), px(0.)));
                cx.notify();
            }),
            cx,
        );
        self.edit.tabs = strip;
        let pane = match self.edit.tab {
            EditTab::Photo => self.photo_pane(content_w, cx),
            EditTab::Banner => self.banner_pane(content_w, window, cx),
            EditTab::Frames => self.frames_pane(content_w, window, cx),
        };
        let pane = self.pane_scroller(pane, content_w);
        let footer = self.edit_footer(cx);
        div()
            .size_full()
            .on_action(cx.listener(
                |page, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                    if !page.edit.saving {
                        page.save_profile(cx);
                    }
                },
            ))
            .flex()
            .flex_col()
            .child(div().px(px(16.)).pt(px(16.)).child(preview))
            .child(div().mt(px(12.)).px(px(16.)).child(tab_row))
            .child(pane)
            .child(footer)
            .into_any_element()
    }

    fn pane_scroller(&mut self, pane: AnyElement, content_w: f32) -> AnyElement {
        let scroll = self.edit.pane_scroll.clone();
        if let Some(to) = scroll.thumb.take_pending() {
            scroll.handle.set_offset(point(px(0.), px(-to)));
        }
        let max = f32::from(scroll.handle.max_offset().y).max(0.0);
        let track = f32::from(scroll.handle.bounds().size.height);
        let offset = (-f32::from(scroll.handle.offset().y)).clamp(0.0, max);
        let overflows = max > SIZE_EPSILON && track > 0.0;
        let measured = scroll.handle.clone();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("edit-profile-pane")
                    .absolute()
                    .inset_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll.handle)
                    .p(px(PANE_PADDING))
                    .child(div().w(px(content_w)).child(pane)),
            )
            .child(scroll.wheel.layer(scroll.handle.clone()))
            .child(
                canvas(
                    move |_, window, _| {
                        let now_max = f32::from(measured.max_offset().y).max(0.0);
                        let now_track = f32::from(measured.bounds().size.height);
                        if (now_max - max).abs() > SIZE_EPSILON
                            || (now_track - track).abs() > SIZE_EPSILON
                        {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(overflows, |d| {
                d.child(div().absolute().top_0().right_0().child(
                    crate::components::scroll_area::scrollbar(
                        track,
                        track + max,
                        offset,
                        max,
                        scroll.thumb.clone(),
                    ),
                ))
            })
            .into_any_element()
    }

    fn edit_preview(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = app::user_details();
        let has_banner = string_field(user.as_ref(), "backgroundImageUrl").is_some();
        let (photo, photo_loaded) = self.draft_photo();
        let (banner_picture, banner_shown) = match self.edit.banner {
            BannerDraft::Current => (self.banner.clone(), has_banner),
            BannerDraft::New => (
                self.edit
                    .new_banner
                    .as_ref()
                    .and_then(|new| new.picture.clone()),
                true,
            ),
            BannerDraft::None => (None, false),
        };
        let name: SharedString = if self.name_error().is_none() {
            self.edit.name_text.trim().to_string()
        } else {
            Self::saved_name()
        }
        .into();
        let level = self.profile_gamification().map(|shown| {
            let reduced = crate::components::gamification::reduced_motion();
            self.edit.pills.step_halo(now, reduced);
            if self.edit.pills.halo_moving() {
                window.request_animation_frame();
                crate::shell::animating();
            }
            super::pills::level_pill(
                &self.edit.pills,
                pills_of,
                shown.level,
                shown.xp,
                shown.xp_to_next_level,
                None,
                cx,
            )
        });
        let draft_frame = self.draft_frame();
        let preview = div()
            .relative()
            .h(px(PREVIEW_HEIGHT))
            .overflow_hidden()
            .border_1()
            .border_color(line())
            .rounded(px(6.))
            .when(!banner_shown, |d| d.bg(self.hero_background()))
            .when(banner_shown, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .children(banner_picture.as_ref().map(cover)),
                )
                .child(div().absolute().inset_0().bg(linear_gradient(
                    90.,
                    linear_color_stop(black(0.4), 0.),
                    linear_color_stop(black(0.0), 0.6),
                )))
                .child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(black(0.1), 0.),
                    linear_color_stop(black(0.7), 1.),
                )))
            })
            .child(
                div()
                    .absolute()
                    .bottom(px(24.))
                    .left(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(22.))
                    .child(match draft_frame {
                        Some(frame) => crate::components::gamification::frame::framed_avatar_asset(
                            PREVIEW_AVATAR_PX,
                            Some(photo_art(photo, photo_loaded, PREVIEW_AVATAR_PX)),
                            &frame,
                            window,
                        ),
                        None => photo_art(photo, photo_loaded, PREVIEW_AVATAR_PX),
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(INK))
                                    .child(name),
                            )
                            .children(level),
                    ),
            );
        crate::custom_theme::apply::surface(
            preview,
            crate::custom_theme::slot::EDIT_PROFILE_PREVIEW,
            6.,
        )
        .into_any_element()
    }

    fn draft_photo(&self) -> (Option<ImageSource>, bool) {
        let user = app::user_details();
        let has_photo = string_field(user.as_ref(), "profileImageUrl").is_some();
        match self.edit.photo {
            PhotoDraft::Current => (self.avatar.clone().map(ImageSource::from), has_photo),
            PhotoDraft::New => (
                self.edit
                    .new_photo
                    .as_ref()
                    .and_then(|new| new.picture.clone())
                    .map(ImageSource::from),
                true,
            ),
            PhotoDraft::Pixel => (
                self.pixel()
                    .map(|pixel| ImageSource::from(pixel.preview.clone())),
                true,
            ),
            PhotoDraft::None => (None, false),
        }
    }

    fn draft_frame(&self) -> Option<FrameAsset> {
        if !gamification::enabled() {
            return None;
        }
        let key = self.selected_frame()?;
        self.edit
            .owned
            .frames
            .iter()
            .find(|frame| frame.key == key)
            .map(OwnedFrame::asset)
            .or_else(|| {
                self.profile_frame()
                    .filter(|frame| frame.key == key)
                    .map(|frame| frame.asset())
            })
    }

    fn frames_pane(
        &mut self,
        content_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (_, width) = columns(content_w, TILE_MIN);
        let (photo, loaded) = self.draft_photo();
        let selected = self.selected_frame();
        let loading = self.edit.owned.loading && self.edit.owned.frames.is_empty();
        let locked = self.edit.saving;
        if loading && !crate::components::gamification::reduced_motion() {
            window.request_animation_frame();
        }
        let mut tiles = vec![
            Tile::new(
                "edit-frame-none",
                photo_art(photo.clone(), loaded, FRAME_TILE_AVATAR_PX),
                tr("user_profile.no_frame"),
                false,
            )
            .selected(selected.is_none())
            .disabled(locked)
            .on_click(cx.listener(|page, _, _, cx| {
                page.edit.frame = Some(None);
                cx.notify();
            }))
            .render(width),
        ];
        if loading {
            tiles.push(skeleton_tile(width, TILE_ART_HEIGHT, self.started));
        }
        let frames = self.edit.owned.frames.clone();
        for frame in frames.iter() {
            let key = frame.key.clone();
            tiles.push(
                Tile::new(
                    SharedString::from(format!("edit-frame-{}", frame.key)),
                    crate::components::gamification::frame::framed_avatar_asset(
                        FRAME_TILE_AVATAR_PX,
                        Some(photo_art(photo.clone(), loaded, FRAME_TILE_AVATAR_PX)),
                        &frame.asset(),
                        window,
                    ),
                    SharedString::from(frame.name.clone()),
                    false,
                )
                .selected(selected.as_deref() == Some(frame.key.as_str()))
                .disabled(locked)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.edit.frame = Some(Some(key.clone()));
                    cx.notify();
                }))
                .render(width),
            );
        }
        if gamification::shop_enabled() {
            tiles.push(
                Tile::new(
                    "edit-frame-shop",
                    crate::components::gamification::coin_icon(COIN_ICON_PX),
                    tr("user_profile.see_in_shop"),
                    false,
                )
                .hint(Some(tr("user_profile.see_in_shop_hint")))
                .disabled(locked)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.close_edit(cx);
                    crate::shell::navigate("/shop", cx);
                }))
                .render(width),
            );
        }
        tile_grid(tiles)
    }

    fn photo_pane(&mut self, content_w: f32, cx: &mut Context<Self>) -> AnyElement {
        let user = app::user_details();
        let has_photo = string_field(user.as_ref(), "profileImageUrl").is_some();
        let name_state = self.edit.name.clone();
        let error = self.name_error();
        let draft = self.edit.photo;
        let mut tiles = vec![
            Tile::upload(
                "edit-photo-upload",
                tr("user_profile.upload_photo"),
                tr("user_profile.from_your_computer"),
                false,
            )
            .on_click(cx.listener(|page, _, _, cx| page.pick_photo(cx))),
        ];
        if let Some(new) = &self.edit.new_photo {
            tiles.push(
                Tile::new(
                    "edit-photo-new",
                    photo_art(new.picture.clone().map(ImageSource::from), true, 64.),
                    tr("user_profile.new_photo"),
                    false,
                )
                .selected(draft == PhotoDraft::New)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.edit.photo = PhotoDraft::New;
                    cx.notify();
                })),
            );
        }
        if has_photo {
            tiles.push(
                Tile::new(
                    "edit-photo-current",
                    photo_art(self.avatar.clone().map(ImageSource::from), true, 64.),
                    tr("user_profile.current_photo"),
                    false,
                )
                .selected(draft == PhotoDraft::Current)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.edit.photo = PhotoDraft::Current;
                    cx.notify();
                })),
            );
        }
        if let Some(pixel) = self.pixel() {
            tiles.push(
                Tile::new(
                    "edit-photo-pixel",
                    photo_art(Some(ImageSource::from(pixel.tile.clone())), true, 64.),
                    tr("user_profile.pixel_avatar"),
                    false,
                )
                .selected(draft == PhotoDraft::Pixel)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.edit.photo = PhotoDraft::Pixel;
                    cx.notify();
                })),
            );
        }
        tiles.push(
            Tile::new(
                "edit-photo-none",
                photo_art(None, false, 64.),
                tr("user_profile.no_photo"),
                false,
            )
            .selected(draft == PhotoDraft::None || (draft == PhotoDraft::Current && !has_photo))
            .on_click(cx.listener(|page, _, _, cx| {
                page.edit.photo = PhotoDraft::None;
                cx.notify();
            })),
        );
        let name_field = name_state.map(|state| {
            div()
                .mb(px(24.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_color(hex(theme::BODY))
                        .child(tr("user_profile.display_name")),
                )
                .child(field(
                    "edit-display-name",
                    &state,
                    "",
                    FieldTheme::Primary,
                    None,
                    !self.edit.saving,
                    error.is_some(),
                ))
                .child(match error {
                    Some(error) => div()
                        .text_size(px(11.67))
                        .text_color(hex(theme::ERROR))
                        .child(error),
                    None => div()
                        .text_size(px(11.67))
                        .text_color(hex(theme::BODY))
                        .child(tr("user_profile.display_name_hint")),
                })
        });
        div()
            .children(name_field)
            .child(section_header(
                Some(tr("user_profile.profile_photo")),
                tr("user_profile.photo_tab_hint"),
                false,
            ))
            .child(grid(tiles, content_w, false, self.edit.saving))
            .into_any_element()
    }

    fn banner_pane(
        &mut self,
        content_w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let user = app::user_details();
        let has_banner = string_field(user.as_ref(), "backgroundImageUrl").is_some();
        let draft = self.edit.banner;
        let downloading = self.edit.downloading.is_some() || self.edit.saving;
        let mut tiles = vec![
            Tile::upload(
                "edit-banner-upload",
                tr("user_profile.upload_banner"),
                tr("user_profile.from_your_computer"),
                true,
            )
            .on_click(cx.listener(|page, _, _, cx| page.upload_banner_clicked(cx))),
            Tile::new(
                "edit-banner-none",
                banner_art(None, Some(self.hero_background())),
                tr("user_profile.no_banner"),
                true,
            )
            .selected(draft == BannerDraft::None || (draft == BannerDraft::Current && !has_banner))
            .on_click(cx.listener(|page, _, _, cx| {
                page.edit.banner = BannerDraft::None;
                cx.notify();
            })),
        ];
        if let Some(new) = &self.edit.new_banner {
            tiles.push(
                Tile::new(
                    "edit-banner-new",
                    banner_art(new.picture.as_ref(), None),
                    tr("user_profile.new_banner"),
                    true,
                )
                .selected(draft == BannerDraft::New)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.edit.banner = BannerDraft::New;
                    cx.notify();
                })),
            );
        }
        if has_banner {
            tiles.push(
                Tile::new(
                    "edit-banner-current",
                    banner_art(self.banner.as_ref(), None),
                    tr("user_profile.current_banner"),
                    true,
                )
                .selected(draft == BannerDraft::Current)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.edit.banner = BannerDraft::Current;
                    cx.notify();
                })),
            );
        }
        let shown = Self::signed_in_user_id()
            .map(|user_id| edit_banners::shown(&user_id))
            .unwrap_or(edit_banners::Shown {
                loading: false,
                banners: Vec::new(),
            });
        let games = (shown.loading || !shown.banners.is_empty())
            .then(|| self.game_banners(shown, content_w, downloading, window, cx));
        div()
            .child(section_header(
                None,
                tr("user_profile.banner_tab_hint"),
                false,
            ))
            .child(grid(tiles, content_w, true, self.edit.saving))
            .children(games)
            .into_any_element()
    }

    fn game_banners(
        &mut self,
        shown: edit_banners::Shown,
        content_w: f32,
        downloading: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (_, width) = columns(content_w, TILE_WIDE_MIN);
        let started = self.started;
        if shown.loading && !crate::components::gamification::reduced_motion() {
            window.request_animation_frame();
        }
        let tiles: Vec<AnyElement> = if shown.loading {
            (0..hydra_core::profile_banners::TOP_GAMES_COUNT)
                .map(|_| {
                    skeleton_tile(
                        width,
                        ((width - TILE_BORDER) / WIDE_TILE_ASPECT).max(0.0),
                        started,
                    )
                })
                .collect()
        } else {
            shown
                .banners
                .into_iter()
                .map(|banner: Banner| {
                    let key = banner.key.clone();
                    let url = banner.hero_url.clone();
                    Tile::new(
                        SharedString::from(format!("edit-banner-game-{}", banner.key)),
                        banner_art(banner.art.as_ref(), None),
                        banner.title.clone(),
                        true,
                    )
                    .hint(Some(played_hint(banner.play_time_in_seconds)))
                    .icon(banner.icon.clone())
                    .disabled(downloading)
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.game_banner_clicked(key.clone(), url.clone(), cx)
                    }))
                    .render(width)
                })
                .collect()
        };
        div()
            .child(section_header(
                Some(tr("user_profile.from_your_games")),
                tr("user_profile.from_your_games_hint"),
                true,
            ))
            .child(div().flex().flex_wrap().gap(px(GRID_GAP)).children(tiles))
            .into_any_element()
    }

    fn edit_footer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let saving = self.edit.saving;
        let dirty = self.is_edit_dirty();
        let valid = self.name_error().is_none();
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .px(px(16.))
            .py(px(12.))
            .border_t_1()
            .border_color(line())
            .child(
                div()
                    .flex_1()
                    .text_size(px(12.))
                    .text_color(hex(MUTED))
                    .child(if dirty {
                        tr("user_profile.unsaved_changes")
                    } else {
                        SharedString::default()
                    }),
            )
            .child(
                button("edit-cancel", ButtonTheme::Outline)
                    .disabled(saving)
                    .label(tr("user_profile.cancel"))
                    .on_click(cx.listener(|page, _, _, cx| page.close_edit(cx))),
            )
            .child(
                button("edit-save", ButtonTheme::Primary)
                    .disabled(!dirty || !valid || saving)
                    .label(if saving {
                        tr("user_profile.saving")
                    } else {
                        tr("user_profile.save_changes")
                    })
                    .on_click(cx.listener(|page, _, _, cx| page.save_profile(cx))),
            );
        crate::custom_theme::apply::surface(
            footer,
            crate::custom_theme::slot::EDIT_PROFILE_FOOTER,
            0.,
        )
        .into_any_element()
    }
}
