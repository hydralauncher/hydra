//! The game settings' customization tab: the game's title, the asset tabs
//! (icon, logo, hero, cover) with the preview frame, and SteamGridDB's
//! artwork for the tab.
//!
//! Reads: the game's assets with the artwork selection, the selection
//! record, SteamGridDB pages (`GET /games/:shop/:objectId/artwork/:kind`).
//! Writes (wired, never exercised in tests: they sync to the account for
//! subscribers): the title, a picked tile (the artwork selection), a
//! cleared asset, a picked file.
//!
//! Animations: the preview image's fade in (0.2s ease-in-out), the frame's
//! border and ring and the overlay (0.2s ease-in-out, on hover / focus),
//! the spinner (0.9s linear), the tiles' focus border and dim (0.15s ease),
//! the skeleton shimmer (1.4s ease, infinite), the tile spinner (0.7s
//! linear), the shell's segmented indicator spring (after a pick). On
//! hover / focus only the overlay darkens the image (GPUI has no
//! brightness filter).

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, ElementTransform, FontWeight, ImageSource, InteractiveElement,
    IntoElement, ParentElement, Pixels, ScrollHandle, SharedString, Styled, Subscription, Window,
    canvas, div, img, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::toast::ToastOptions;
use hydra_bp_nav::{FocusOverrideTarget, FocusOverrides};
use hydra_core::artwork::ArtworkItem;
use hydra_core::library::LibraryGame;
use serde_json::Value;

use super::{Access, Flow, settings_section, update};
use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::bumper_badge::bumper_badge;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant as TabsVariant};
use crate::big_picture::components::{css, ease_in_out_200, icon, toast};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::pages::library::art::{self, Made, Snap};
use crate::big_picture::theme;

pub const PRIMARY_CONTROL_ID: &str = "game-customization-settings-primary-control";
const ASSET_PREVIEW_ID: &str = "game-customization-settings-asset-preview";
const REGION_ID: &str = "game-customization-settings-tab";
const ARTWORK_GRID_REGION_ID: &str = "game-artwork-grid";
const SCROLL_ID: &str = "game-customization-settings-assets";
/// How near the end the next page loads.
const SENTINEL_MARGIN: f32 = 320.;

const ASSET_TABS: [&str; 4] = ["icon", "logo", "hero", "grid"];

/// The preview frame's size for each asset tab.
fn frame_size(tab: &str) -> (f32, f32) {
    match tab {
        "logo" => (341.33, 192.),
        "hero" => (594.58, 192.),
        "grid" => (128., 192.),
        _ => (192., 192.),
    }
}

/// The skeleton tiles: a first page's for the tab, or 4 more.
fn skeletons(tab: &str, has_items: bool) -> usize {
    if has_items {
        return 4;
    }
    match tab {
        "icon" => 18,
        "grid" => 8,
        "hero" => 6,
        _ => 9,
    }
}

/// The grid for each tab: the columns' minimum width and the tiles'
/// height to width ratio.
fn grid_metrics(tab: &str) -> (f32, f32) {
    match tab {
        "hero" => (240., 0.3229),
        "logo" => (160., 0.5625),
        "icon" => (96., 1.),
        _ => (110., 1.5),
    }
}

#[derive(Default)]
struct Grid {
    tab: &'static str,
    items: Vec<ArtworkItem>,
    /// The next page to load.
    page: usize,
    has_more: bool,
    loading: bool,
    /// Bumped on every reset: late pages are dropped.
    request: u64,
    pending_id: Option<i64>,
}

#[derive(Default)]
pub struct CustomizationState {
    session: u64,
    title: Option<InputState>,
    _title_changed: Option<Subscription>,
    title_focused: bool,
    updating_title: bool,
    tab: &'static str,
    /// Whether the asset tabs were used.
    interacted: bool,
    /// The composed assets and the artwork selection.
    composed: Option<Obj>,
    selection: Option<Value>,
    pending_tab: Option<&'static str>,
    /// The preview image that showed, and when.
    settled: Option<(String, Instant)>,
    grid: Grid,
    pub(super) picker_open: bool,
    scroll: ScrollHandle,
    /// The artwork grid's first tile in the window (fractional, before
    /// scrolling).
    grid_x: f32,
    grid_y: f32,
}

impl CustomizationState {
    pub(super) fn open(
        &mut self,
        access: Access,
        game: &LibraryGame,
        cx: &mut Context<BigPicture>,
    ) {
        self.session += 1;
        let input = InputState::new(cx);
        input.set_value(game.title(), cx);
        self._title_changed = Some(cx.subscribe(
            &input.text,
            |_: &mut BigPicture, _, _: &gpui_elements::editable_text::TextChanged, cx| cx.notify(),
        ));
        self.title = Some(input);
        self.title_focused = false;
        self.updating_title = false;
        self.tab = "icon";
        self.interacted = false;
        self.composed = None;
        self.selection = None;
        self.pending_tab = None;
        self.settled = None;
        self.picker_open = false;
        self.scroll = ScrollHandle::new();
        self.refresh_artwork_state(access, game);
        self.load_grid(access, game, "icon");
    }

    /// Loads the composed assets and the selection.
    fn refresh_artwork_state(&mut self, access: Access, game: &LibraryGame) {
        if game.shop() == "custom" {
            return;
        }
        let session = self.session;
        let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
        let (catalogue_shop, catalogue_id) = game.catalogue_identity();
        let (db, api) = (crate::app::db(), crate::app::api());
        crate::ui_thread::spawn(
            "bp-settings-artwork",
            move || {
                let composed = crate::big_picture::pages::game_assets_record(
                    &db,
                    &api,
                    &catalogue_shop,
                    &catalogue_id,
                );
                let selection = hydra_core::artwork::selection(&db, &shop, &object_id);
                (composed, selection)
            },
            move |(composed, selection), cx| {
                update(access, cx, |m, _| {
                    if m.customization.session == session {
                        m.customization.composed = Some(composed);
                        m.customization.selection = selection;
                    }
                })
            },
        );
    }

    /// The artwork grid's reset and first page for `tab`.
    fn load_grid(&mut self, access: Access, game: &LibraryGame, tab: &'static str) {
        self.grid.request += 1;
        self.grid.tab = tab;
        self.grid.items.clear();
        self.grid.page = 0;
        self.grid.has_more = false;
        self.grid.loading = false;
        self.grid.pending_id = None;
        // signed in only
        if !crate::app::user_details().is_some_and(|u| u.is_object()) {
            return;
        }
        self.load_page(access, game.shop(), game.object_id());
    }

    fn load_page(&mut self, access: Access, shop: &str, object_id: &str) {
        if self.grid.loading {
            return;
        }
        self.grid.loading = true;
        let (request, page, tab) = (self.grid.request, self.grid.page, self.grid.tab);
        let (shop, object_id) = (shop.to_string(), object_id.to_string());
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-settings-artwork-page",
            move || hydra_core::artwork::fetch_page(&api, &shop, &object_id, tab, page),
            move |result, cx| {
                if let Err(error) = &result {
                    log::error!("Failed to load SteamGridDB artwork: {error}");
                }
                let failed = result.is_err();
                update(access, cx, |m, _| {
                    let grid = &mut m.customization.grid;
                    if grid.request != request {
                        return;
                    }
                    grid.loading = false;
                    if let Ok(page_result) = result {
                        let known: Vec<i64> = grid.items.iter().map(|i| i.id).collect();
                        grid.items.extend(
                            page_result
                                .items
                                .into_iter()
                                .filter(|i| !known.contains(&i.id)),
                        );
                        grid.has_more = page_result.has_more;
                        grid.page = page + 1;
                    } else {
                        grid.has_more = false;
                    }
                });
                if failed {
                    toast::show_error(
                        tr("big_picture.steamgriddb_fetch_failed"),
                        ToastOptions::default(),
                        cx,
                    );
                }
            },
        );
    }

    /// Another asset tab.
    fn select_tab(
        &mut self,
        access: Access,
        game: &LibraryGame,
        tab: &'static str,
        window: &mut Window,
    ) {
        if tab == self.tab {
            return;
        }
        self.tab = tab;
        self.interacted = true;
        self.settled = None;
        self.load_grid(access, game, tab);
        if nav::current_focus_id().as_deref() != Some(PRIMARY_CONTROL_ID) {
            nav::request_focus_when_available(ASSET_PREVIEW_ID, window);
        }
    }

    /// The current tab's preview.
    fn preview(&self, game: &LibraryGame) -> (String, bool, bool) {
        let preferred = hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets(
            Some(&*game.0),
            self.composed.as_ref(),
        );
        let custom = game.shop() == "custom";
        let selected = |tab: &str| {
            self.selection
                .as_ref()
                .and_then(|s| s.get("selected"))
                .and_then(|s| s.get(tab))
                .is_some_and(|v| !v.is_null())
        };
        let has = |key: &str| game.str(key).is_some_and(|v| !v.is_empty());
        let resolve = |url: Option<&str>| hydra_bp_data::helpers::image::resolve_image_source(url);
        match self.tab {
            "logo" => (
                preferred.logo_src.clone(),
                if custom {
                    has("logoImageUrl")
                } else {
                    has("customLogoImageUrl") || selected("logo")
                },
                selected("logo"),
            ),
            "hero" => (
                resolve(preferred.assets.library_hero_image_url.as_deref()),
                if custom {
                    has("libraryHeroImageUrl")
                } else {
                    has("customHeroImageUrl") || selected("hero")
                },
                selected("hero"),
            ),
            "grid" => (
                resolve(preferred.assets.cover_image_url.as_deref()),
                has("customCoverImageUrl") || selected("grid"),
                selected("grid"),
            ),
            _ => (
                preferred.icon_src.clone(),
                if custom {
                    has("iconUrl")
                } else {
                    has("customIconUrl") || selected("icon")
                },
                selected("icon"),
            ),
        }
    }

    pub(super) fn render(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        top: f32,
        height: f32,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let width = width - theme::spacing(12.);
        let mut flow = Flow::new(top + theme::spacing(6.));
        // the title saves when the field loses the focus
        let focused = self
            .title
            .as_ref()
            .is_some_and(|i| i.focus.is_focused(window));
        if self.title_focused && !focused {
            self.blur_title(access, game, cx);
        }
        self.title_focused = focused;

        Group::vertical(REGION_ID).generated().scope(|| {
            let title_section = {
                let input = self.title.as_ref().map(|state| {
                    Input {
                        state,
                        focus_id: PRIMARY_CONTROL_ID,
                        placeholder: tr("big_picture.edit_game_modal_enter_title"),
                        icon_left: None,
                        navigation_overrides: None,
                        collapsed: false,
                    }
                    .render(window)
                });
                settings_section(
                    tr("big_picture.edit_game_modal_section_title"),
                    tr("big_picture.edit_game_modal_section_title_description"),
                    width,
                    &mut flow,
                    44.,
                    div().flex().flex_col().w_full().children(input),
                    window,
                )
            };
            flow.advance(16.);
            let assets = self.assets_section(access, game, width, &mut flow, window, cx);
            // the assets section takes the rest of the tab's height
            let _ = height;
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(16.))
                .w_full()
                .h_full()
                .min_w_0()
                .min_h_0()
                .p(px(theme::spacing(6.)))
                .child(nav::elements::region_probe(REGION_ID))
                .child(title_section)
                .child(assets)
                .into_any_element()
        })
    }

    /// The title field lost the focus: an empty title reverts (or asks the
    /// shop's title), an unchanged one is left, a new one is saved.
    fn blur_title(&mut self, access: Access, game: &LibraryGame, cx: &mut Context<BigPicture>) {
        let Some(input) = &self.title else { return };
        if self.updating_title {
            return;
        }
        let value = input.value(cx);
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            input.set_value(game.title(), cx);
            toast::show_error(
                tr("game_details.edit_game_modal_fill_required"),
                ToastOptions::default(),
                cx,
            );
            return;
        }
        if trimmed == game.title().trim() {
            input.set_value(game.title(), cx);
            return;
        }
        self.updating_title = true;
        let (shop, object_id, session) = (
            game.shop().to_string(),
            game.object_id().to_string(),
            self.session,
        );
        crate::ui_thread::spawn(
            "bp-settings-title",
            {
                let trimmed = trimmed.clone();
                move || save_title(&shop, &object_id, &trimmed)
            },
            move |ok: bool, cx| {
                if !ok {
                    toast::show_error(
                        tr("game_details.edit_game_modal_failed"),
                        ToastOptions::default(),
                        cx,
                    );
                }
                update(access, cx, |m, cx| {
                    if m.customization.session == session {
                        m.customization.updating_title = false;
                    }
                    crate::big_picture::library::reload(cx);
                });
            },
        );
    }

    fn assets_section(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        flow: &mut Flow,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let custom = game.shop() == "custom";
        // where the grid's first tile lands: the content's top (the header
        // and its fractional description), the tabs row, the preview (its
        // 192px frame, 8px padding, 2px border, 24px padding, 1px border),
        // the picker's margin, title and gap, the grid's padding
        {
            let description = crate::big_picture::components::exact(&tr(
                "big_picture.edit_game_modal_section_assets_description",
            ));
            let lines = super::line_count(
                &description,
                14.,
                width.min(super::DESCRIPTION_MAX_W),
                window,
            );
            let content_top = flow.y + 20. + lines as f32 * super::chromium_line(19.6) + 16.;
            let preview_h = (192f32 + 20. + 50.).max(220.);
            let scrolled = -f32::from(self.scroll.offset().y);
            self.grid_y =
                content_top + 48. + 16. + preview_h + 16. + 16. + 21. + 12. + 4. - scrolled;
            let viewport_w = f32::from(window.viewport_size().width);
            let modal_w = (viewport_w * 0.92).min(1024.);
            self.grid_x = (viewport_w - modal_w) / 2. + 1. + 256. + 24. + 4.;
        }
        // the tabs row: LB, the segmented tabs, RB
        let items: Vec<TabsItem> = ASSET_TABS
            .iter()
            .map(|tab| {
                TabsItem::new(
                    *tab,
                    // `tr` misses edit_game_modal_grid; `exact`'s table maps the key
                    crate::big_picture::components::exact(&tr(&format!(
                        "big_picture.edit_game_modal_{tab}"
                    ))),
                )
            })
            .collect();
        let tabs_row_game = game.clone();
        let mut tabs = Tabs::new(
            "game-customization-settings-asset-tabs",
            items,
            self.tab,
            move |value, window, cx| {
                let Some(tab) = ASSET_TABS.iter().find(|t| **t == value).copied() else {
                    return;
                };
                let game = tabs_row_game.clone();
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        access(root)
                            .customization
                            .select_tab(access, &game, tab, window);
                        cx.notify();
                    });
                }
            },
        )
        .variant(TabsVariant::Segmented)
        .parent_region_id(REGION_ID)
        .items_focusable(false);
        tabs.animate_segmented_indicator = self.interacted;
        let tabs = tabs.render(window, cx);
        let tabs_row = div()
            .flex()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .w_full()
            .min_w_0()
            .child(bumper_badge("LB", false))
            .child(div().flex_1().min_w_0().children(tabs))
            .child(bumper_badge("RB", false));

        // the content scrolls: load the next page as the end nears (320px
        // before it)
        if !custom && self.grid.has_more && !self.grid.loading {
            let offset = -f32::from(self.scroll.offset().y);
            let max = f32::from(self.scroll.max_offset().y);
            if max - offset < SENTINEL_MARGIN && !self.grid.items.is_empty() {
                self.load_page(access, game.shop(), game.object_id());
            }
        }
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            let preview = self.preview_box(access, game, window);
            let picker = (!custom).then(|| self.artwork_picker(access, game, width, window));
            div()
                .id(SCROLL_ID)
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(4.)))
                .flex_1()
                .w_full()
                .min_w_0()
                .min_h_0()
                .when(!custom, |d| {
                    d.overflow_y_scroll().track_scroll(&self.scroll)
                })
                .child(tabs_row)
                .child(preview)
                .children(picker)
        });
        let scroll = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_h_0()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(content);
        super::settings_section_with(
            tr("big_picture.edit_game_modal_assets"),
            tr("big_picture.edit_game_modal_section_assets_description"),
            width,
            flow,
            0.,
            scroll,
            true,
            window,
        )
        // the assets section fills the rest
        .flex_1()
        .min_h_0()
        .into_any_element()
    }

    /// The asset preview and its frame.
    fn preview_box(
        &mut self,
        access: Access,
        game: &LibraryGame,
        window: &mut Window,
    ) -> AnyElement {
        let (src, has_custom, has_selection) = self.preview(game);
        let (fw, fh) = frame_size(self.tab);
        let key = format!("{}:{src}", self.tab);
        let focus_visible = nav::is_focus_visible(ASSET_PREVIEW_ID);
        let pointer = nav::pointer_events();
        let now = Instant::now();
        let scale = window.scale_factor();
        let (dw, dh) = (
            (fw * scale).round().max(1.) as u32,
            (fh * scale).round().max(1.) as u32,
        );
        let picture = (!src.is_empty())
            .then(|| {
                art::picture(
                    &format!("bp-settings-preview:{dw}x{dh}:{src}"),
                    &src,
                    move |image| Made::from(art::contain_fit(&image, dw, dh)),
                )
                .image()
            })
            .flatten();
        // whether the preview image loaded (and when, for the fade)
        let loaded_at = match (&self.settled, &picture) {
            (Some((k, at)), _) if *k == key => Some(*at),
            (_, Some(_)) => {
                self.settled = Some((key.clone(), now));
                Some(now)
            }
            _ if src.is_empty() => Some(now - Duration::from_secs(1)),
            _ => None,
        };
        let fade = loaded_at
            .map(|at| (now.duration_since(at).as_secs_f32() * 1000. / 200.).min(1.))
            .unwrap_or(0.);
        if fade < 1. || (loaded_at.is_none() && !src.is_empty()) {
            window.request_animation_frame();
        }
        let image = picture.map(|image| {
            let size = image.size(0);
            let (w, h) = (size.width.0 as f32 / scale, size.height.0 as f32 / scale);
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .opacity(crate::theme::ease_in_out(fade))
        });
        let spinner = (!src.is_empty() && loaded_at.is_none()).then(|| {
            let turn = ((crate::big_picture::motion::clock_ms() % 900.) / 900.) as f32;
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(28.))
                        .transform(ElementTransform::rotate_degrees(turn * 360.))
                        .child(icon("loader-2-lucide-28", 28., theme::primary())),
                )
        });
        let action = handler_preview(access, game.clone(), has_custom, has_selection);
        let overlay = div()
            .id("game-customization-preview-overlay")
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .bottom(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(theme::SPACING_UNIT))
            .bg(theme::black(0.22))
            .opacity(if focus_visible { 1. } else { 0. })
            .transitions(|t| t.opacity(ease_in_out_200()))
            .group_hover("game-customization-preview-frame", |s| s.opacity(1.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(40.))
                    .rounded_full()
                    .border_1()
                    .backdrop_blur(10.)
                    .map(|d| {
                        if has_custom {
                            d.bg(theme::rgba8(225, 29, 72, 0.32))
                                .border_color(theme::rgba8(225, 29, 72, 0.42))
                        } else {
                            d.bg(theme::black(0.28)).border_color(theme::white(0.16))
                        }
                    })
                    .child(if has_custom {
                        icon("trash-lucide-20", 20., theme::primary())
                    } else {
                        icon("pencil-octicon-22", 22., theme::primary())
                    }),
            );
        let frame = FocusItem::new(ASSET_PREVIEW_ID)
            .primary(action.clone())
            .on_click(action)
            .wrap(
                div()
                    .id(ASSET_PREVIEW_ID)
                    .group("game-customization-preview-frame")
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(fw + 20.))
                    .h(px(fh + 20.))
                    .p(px(8.))
                    .overflow_hidden()
                    .rounded(px(theme::spacing(2.)))
                    .border_2()
                    .border_dashed()
                    .border_dashed_length(3.)
                    .border_dashed_gap(2.)
                    .border_color(theme::white(if focus_visible { 0.9 } else { 0.5 }))
                    .when(focus_visible, |d| {
                        d.shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(0.), theme::white(0.18))
                                .spread_radius(px(2.)),
                        ])
                    })
                    .transitions(|t| t.border_color(ease_in_out_200()))
                    .when(pointer, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.border_color(theme::white(0.9)))
                    })
                    .children(image)
                    .children(spinner)
                    .child(overlay),
            );
        // the box: a 20px checkerboard of 10px squares at white .03
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w_full()
            .min_h(px(220.))
            .p(px(theme::spacing(6.)))
            .border_1()
            .border_color(theme::white(0.05))
            .rounded(px(theme::spacing(3.)))
            .overflow_hidden()
            .bg(theme::surface())
            .child(
                canvas(
                    |_, _, _| {},
                    |bounds, _, window, _| paint_checker(bounds, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(frame)
            .into_any_element()
    }

    /// SteamGridDB's artwork grid for the tab.
    fn artwork_picker(
        &mut self,
        access: Access,
        game: &LibraryGame,
        width: f32,
        window: &mut Window,
    ) -> AnyElement {
        let signed_in = crate::app::user_details().is_some_and(|u| u.is_object());
        let hint = |key: &str| {
            div()
                .text_size(px(14.))
                .text_color(theme::white(0.6))
                .child(crate::big_picture::components::exact(&tr(key)))
                .into_any_element()
        };
        if !signed_in {
            return div()
                .mt(px(16.))
                .child(hint("big_picture.steamgriddb_sign_in_required"))
                .into_any_element();
        }
        let tab = self.tab;
        let (min_col, ratio) = grid_metrics(tab);
        // as many columns of the minimum width as fit, inside the 4px padding
        let inner = width - 8.;
        let gap = 12.;
        let cols = (((inner + gap) / (min_col + gap)).floor() as usize).max(1);
        let col_w = (inner - gap * (cols as f32 - 1.)) / cols as f32;
        let tile_h = col_w * ratio + 4.;
        let selected = self
            .selection
            .as_ref()
            .and_then(|s| s.get("selected"))
            .and_then(|s| s.get(tab))
            .and_then(|s| s.get("artworkId"))
            .and_then(Value::as_i64);
        let scale = window.scale_factor();
        let now_ms = crate::big_picture::motion::clock_ms();
        let ids: Vec<String> = self.grid.items.iter().map(|i| tile_id(i.id)).collect();
        let count = ids.len();
        // the tracks sit at fractional positions with snapped painted
        // edges; GPUI would round every width (108.33 is 108) and drift:
        // each column / row takes its snapped box instead
        let snap = |v: f32| (v + 0.5).floor();
        let x0 = self.grid_x;
        let y0 = self.grid_y;
        let column = |c: usize| {
            let left = x0 + c as f32 * (col_w + gap);
            (
                snap(left),
                snap(left + col_w) - snap(left),
                left - snap(left),
            )
        };
        let row_box = |r: usize| {
            let top = y0 + r as f32 * (tile_h + gap);
            (snap(top), snap(top + tile_h) - snap(top), top - snap(top))
        };
        let grid = Group::grid(ARTWORK_GRID_REGION_ID).scope(|| {
            let mut tiles: Vec<AnyElement> = Vec::new();
            for (index, item) in self.grid.items.iter().enumerate() {
                let (row, col) = (index / cols, index % cols);
                let at = |r: usize, c: usize| {
                    let i = r * cols + c;
                    (i < count).then(|| FocusOverrideTarget::item(ids[i].clone()))
                };
                // the grid's navigation: rows, closest by centre (same
                // columns here), up from the first row to the preview
                let overrides = FocusOverrides {
                    left: Some(if col > 0 {
                        at(row, col - 1).unwrap_or(FocusOverrideTarget::Block)
                    } else {
                        FocusOverrideTarget::Block
                    }),
                    right: Some(
                        at(row, col + 1)
                            .filter(|_| col + 1 < cols)
                            .unwrap_or(FocusOverrideTarget::Block),
                    ),
                    up: Some(if row > 0 {
                        at(row - 1, col).unwrap_or(FocusOverrideTarget::Block)
                    } else {
                        FocusOverrideTarget::item(ASSET_PREVIEW_ID)
                    }),
                    down: Some(
                        at(row + 1, col)
                            .or_else(|| {
                                (row + 1 <= (count - 1) / cols)
                                    .then(|| at(row + 1, (count - 1) % cols))
                                    .flatten()
                            })
                            .unwrap_or(FocusOverrideTarget::Block),
                    ),
                };
                let (cx_, cw, fx) = column(col);
                let (ry, rh, fy) = row_box(row);
                let ml = if col == 0 {
                    0.
                } else {
                    let (px_, pw, _) = column(col - 1);
                    cx_ - (px_ + pw)
                };
                let mt = if row == 0 {
                    0.
                } else {
                    let (py, ph, _) = row_box(row - 1);
                    ry - (py + ph)
                };
                tiles.push(tile(
                    access,
                    game,
                    item,
                    tab,
                    TileBox {
                        w: cw,
                        h: rh,
                        ml,
                        mt,
                        fx,
                        fy,
                        fw: col_w,
                        fh: tile_h,
                    },
                    selected == Some(item.id),
                    self.grid.pending_id == Some(item.id),
                    overrides,
                    scale,
                    now_ms,
                ));
            }
            if self.grid.loading {
                for _ in 0..skeletons(tab, !self.grid.items.is_empty()) {
                    tiles.push(skeleton(tab, col_w, tile_h, now_ms));
                }
            }
            // rows of `cols` tiles; the snapped margins stand for the gaps
            let mut rows: Vec<AnyElement> = Vec::new();
            let mut tiles = tiles.into_iter().peekable();
            while tiles.peek().is_some() {
                let row: Vec<AnyElement> = tiles.by_ref().take(cols).collect();
                rows.push(div().flex().w_full().children(row).into_any_element());
            }
            div()
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .p(px(4.))
                .child(nav::elements::region_probe(ARTWORK_GRID_REGION_ID))
                .children(rows)
        });
        if self.grid.loading {
            window.request_animation_frame();
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .mt(px(16.))
            .child(
                div().flex().items_center().gap(px(12.)).child(
                    div()
                        .h(px(21.))
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::white())
                        .child(crate::big_picture::components::exact(&tr(
                            "big_picture.steamgriddb_section_title",
                        ))),
                ),
            )
            .child(grid)
            .when(!self.grid.loading && self.grid.items.is_empty(), |d| {
                d.child(hint("big_picture.steamgriddb_no_results"))
            })
            .into_any_element()
    }
}

/// A tile's snapped box: its whole-pixel size, its margins from the
/// previous column / row (the gap after snapping), where its fractional
/// box starts inside it, and that box's size.
struct TileBox {
    w: f32,
    h: f32,
    ml: f32,
    mt: f32,
    fx: f32,
    fy: f32,
    fw: f32,
    fh: f32,
}

fn tile_id(id: i64) -> String {
    format!("game-artwork-tile-{id}")
}

/// One artwork's tile.
#[allow(clippy::too_many_arguments)]
fn tile(
    access: Access,
    game: &LibraryGame,
    item: &ArtworkItem,
    tab: &'static str,
    b: TileBox,
    active: bool,
    pending: bool,
    overrides: FocusOverrides,
    scale: f32,
    now_ms: f64,
) -> AnyElement {
    let focus_id = tile_id(item.id);
    let focus_visible = nav::is_focus_visible(&focus_id);
    let pointer = nav::pointer_events();
    let logo = tab == "logo";
    // the image's box: the padding box (the tile less its 2px border); a
    // logo's has 8px of padding and is contained
    let (w, h) = (b.w, b.h);
    let (bw, bh) = (w - 4., h - 4.);
    let (iw, ih) = if logo { (bw - 16., bh - 16.) } else { (bw, bh) };
    let src = item.display_source().to_string();
    let picture = (!hydra_core::artwork::is_video(&src)).then(|| {
        // the image's box (the padding box) at its fractional place
        let ((dw, dh), snap) = if logo {
            Snap::of(0., 0., iw, ih, scale)
        } else {
            Snap::of(b.fx, b.fy, b.fw - 4., b.fh - 4., scale)
        };
        art::picture(
            &format!("bp-artwork-tile:{dw}x{dh}:{logo}:{src}"),
            &src,
            move |image| {
                if logo {
                    Made::from(art::contain_fit(&image, dw, dh))
                } else {
                    Made::from(art::cover_fill_box(&image, dw, dh, snap))
                }
            },
        )
        .image()
    });
    let image = picture.flatten().map(|image| {
        let size = image.size(0);
        let (pw, ph) = (size.width.0 as f32 / scale, size.height.0 as f32 / scale);
        div()
            .absolute()
            .top(px(if logo { 8. } else { 0. }))
            .left(px(if logo { 8. } else { 0. }))
            .w(px(iw))
            .h(px(ih))
            .flex()
            .items_center()
            .justify_center()
            .child(
                img(ImageSource::Render(image))
                    .w(px(pw))
                    .h(px(ph))
                    .rounded(px(if logo { 0. } else { 6. })),
            )
    });
    // hover / focus visible: the image dims to 85% (0.15s ease)
    let dim = div()
        .id(SharedString::from(format!("{focus_id}-dim")))
        .absolute()
        .inset_0()
        .bg(theme::black(if focus_visible { 0.15 } else { 0. }))
        .transitions(|t| t.bg(css(150, crate::theme::ease)))
        .when(pointer, |d| {
            d.group_hover(SharedString::from(focus_id.clone()), |s| {
                s.bg(theme::black(0.15))
            })
        });
    let pick = {
        let (game, item) = (game.clone(), item.clone());
        Handler::new(move |_, cx| pick(access, &game, &item, tab, cx))
    };
    FocusItem::new(focus_id.clone())
        .primary(pick.clone())
        .on_click(pick)
        .navigation_overrides(overrides)
        .wrap(
            div()
                .id(SharedString::from(focus_id.clone()))
                .group(SharedString::from(focus_id.clone()))
                .relative()
                .flex_none()
                .w(px(w))
                .ml(px(b.ml))
                .mt(px(b.mt))
                .h(px(h))
                .border_2()
                .border_color(if active {
                    theme::rgba8(0x8f, 0x8f, 0x8f, 1.)
                } else {
                    theme::white(0.)
                })
                .rounded(px(8.))
                .overflow_hidden()
                .when(logo, |d| d.bg(theme::white(0.04)))
                .children(image)
                .child(dim)
                // the ring: a 3px border, white .9 while focused (0.15s ease)
                .child(
                    div()
                        .id(SharedString::from(format!("{focus_id}-ring")))
                        .absolute()
                        .inset_0()
                        .rounded(px(6.))
                        .border(px(3.))
                        .border_color(theme::white(if focus_visible { 0.9 } else { 0. }))
                        .transitions(|t| t.border_color(css(150, crate::theme::ease))),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(6.))
                            .right(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .rounded_full()
                            .bg(theme::rgba8(0x60, 0x60, 0x60, 1.))
                            .shadow(vec![crate::big_picture::components::css_shadow(
                                0.,
                                1.,
                                4.,
                                theme::black(0.45),
                            )])
                            .child(icon("check-octicon-14", 14., theme::white(1.))),
                    )
                })
                .when(pending, |d| {
                    let turn = ((now_ms % 700.) / 700.) as f32;
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme::black(0.45))
                            .child(
                                div()
                                    .size(px(26.))
                                    .rounded_full()
                                    .border(px(3.))
                                    .border_color(theme::white(0.25))
                                    // TODO(core): the white top quarter (GPUI has no
                                    // per-side border colour); a notch icon turns instead
                                    .child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .transform(ElementTransform::rotate_degrees(
                                                turn * 360.,
                                            ))
                                            .child(icon("circle-notch", 26., theme::white(1.))),
                                    ),
                            ),
                    )
                }),
        )
        .into_any_element()
}

/// A skeleton tile: the shimmer, a 400% wide
/// gradient (white .05 / .12 / .05 at 25 / 37 / 63%) sliding from right
/// to left over 1.4s (ease, infinite).
fn skeleton(tab: &str, w: f32, h: f32, now_ms: f64) -> AnyElement {
    let _ = tab;
    let t = ((now_ms % 1400.) / 1400.) as f32;
    let p = crate::theme::ease(t);
    // background-position 100% → 0% of (400% - 100%) = 3w of travel
    let offset = -(1. - p) * 3. * w;
    div()
        .relative()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(px(8.))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(offset))
                .w(px(w * 4.))
                .bg(gpui::linear_gradient(
                    90.,
                    gpui::linear_color_stop(theme::white(0.05), 0.25),
                    gpui::linear_color_stop(theme::white(0.12), 0.37),
                ))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(w * 4. * 0.37))
                        .right_0()
                        .bg(gpui::linear_gradient(
                            90.,
                            gpui::linear_color_stop(theme::white(0.12), 0.),
                            gpui::linear_color_stop(theme::white(0.05), (0.63 - 0.37) / 0.63),
                        )),
                ),
        )
        .into_any_element()
}

/// The preview's 10px checkerboard (a 20px pattern): the odd
/// squares at white .03 over the surface, from the padding box's corner.
fn paint_checker(bounds: Bounds<Pixels>, window: &mut Window) {
    let (x0, y0) = (bounds.origin.x, bounds.origin.y);
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let color = theme::white(0.03);
    let mut row = 0;
    let mut y = 0.;
    while y < h {
        let mut col = 0;
        let mut x = 0.;
        while x < w {
            if (row + col) % 2 == 1 {
                window.paint_quad(gpui::fill(
                    Bounds::new(
                        gpui::point(x0 + px(x), y0 + px(y)),
                        gpui::size(px(10f32.min(w - x)), px(10f32.min(h - y))),
                    ),
                    color,
                ));
            }
            x += 10.;
            col += 1;
        }
        y += 10.;
        row += 1;
    }
}

/// The preview's action: clear the custom asset, or pick a file.
fn handler_preview(
    access: Access,
    game: LibraryGame,
    has_custom: bool,
    has_selection: bool,
) -> Handler {
    Handler::new(move |_, cx| {
        let game = game.clone();
        update(access, cx, move |m, cx| {
            if m.customization.pending_tab.is_some() {
                return;
            }
            if !has_custom {
                m.customization.picker_open = true;
                m.open_asset_picker(game, cx);
                return;
            }
            let state = &mut m.customization;
            let tab = state.tab;
            state.pending_tab = Some(tab);
            clear_asset(access, &game, tab, has_selection, cx);
        })
    })
}

/// The image files the asset picker shows.
const IMAGE_FILE_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "jfif", "png", "gif", "webp"];

impl super::GameSettingsModal {
    /// The asset file explorer: the image filter; a pick goes to the
    /// selected tab's asset.
    fn open_asset_picker(&mut self, game: LibraryGame, cx: &mut Context<BigPicture>) {
        let access = self.access;
        let tab = self.customization.tab;
        self.explorer.open(
            crate::big_picture::modals::file_explorer::FileExplorerOptions {
                title: crate::big_picture::components::exact(&tr(
                    "big_picture.edit_game_modal_assets",
                )),
                initial_path: None,
                filters: vec![hydra_core::file_explorer::FileFilter {
                    name: tr("sidebar.edit_game_modal_image_filter").to_string(),
                    extensions: IMAGE_FILE_EXTENSIONS.map(String::from).to_vec(),
                }],
                select_directory: false,
                select_file_and_directory: false,
                on_select: std::rc::Rc::new(move |path, cx| {
                    update(access, cx, |m, _| {
                        m.explorer.close();
                        m.customization.picker_open = false;
                        m.customization.pending_tab = Some(tab);
                    });
                    process_asset(access, &game, tab, path, cx);
                }),
            },
            cx,
        );
    }
}

/// A picked file: copied into `Assets\custom-games`, then the record (its
/// cloud copy for subscribers), the toast, the preview and the library. A
/// local write and, for a subscriber, an account write: tests never pick a
/// file.
fn process_asset(
    access: Access,
    game: &LibraryGame,
    tab: &'static str,
    path: String,
    cx: &mut gpui::App,
) {
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    let copied = hydra_db::paths::native_user_data()
        .map(|d| d.join("Assets"))
        .ok_or_else(|| std::io::Error::other("no user data"))
        .and_then(|dir| {
            hydra_core::artwork::copy_custom_asset(&dir, std::path::Path::new(&path), tab)
        });
    let game = game.clone();
    let url = match copied {
        Ok(copied) => format!("local:{}", copied.display()),
        Err(error) => {
            log::error!("Failed to copy the custom asset: {error}");
            toast::show_error(
                if error.to_string().is_empty() {
                    tr("game_details.edit_game_modal_failed")
                } else {
                    error.to_string().into()
                },
                ToastOptions::default(),
                cx,
            );
            update(access, cx, |m, _| m.customization.pending_tab = None);
            return;
        }
    };
    hydra_core::artwork::update_custom_asset(
        &crate::app::db(),
        &shop,
        &object_id,
        &hydra_core::artwork::AssetChange {
            asset_type: tab,
            url: Some(url.clone()),
            original: None,
            artwork_id: None,
        },
    );
    if crate::services::library_sync::has_active_subscription() {
        let api = crate::app::api();
        std::thread::spawn(move || {
            let http = hydra_store::http_client();
            if let Err(error) =
                hydra_core::artwork::upload_cloud(&api, &http, &shop, &object_id, tab, &url)
            {
                log::error!("Failed to sync custom artwork upload: {error}");
            }
        });
    }
    toast::show_success(
        tr("sidebar.steamgriddb_artwork_updated"),
        ToastOptions::default(),
        cx,
    );
    update(access, cx, move |m, cx| {
        m.customization.pending_tab = None;
        m.customization.refresh_artwork_state(access, &game);
        crate::big_picture::library::reload(cx);
    });
}

/// Clear: drop the artwork selection, or the custom asset field; then the
/// toast and a refresh.
fn clear_asset(
    access: Access,
    game: &LibraryGame,
    tab: &'static str,
    clear_selection: bool,
    _cx: &mut Context<BigPicture>,
) {
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    let db = crate::app::db();
    if clear_selection {
        hydra_core::artwork::set_selection(&db, &shop, &object_id, tab, None);
    } else {
        hydra_core::artwork::update_custom_asset(
            &db,
            &shop,
            &object_id,
            &hydra_core::artwork::AssetChange {
                asset_type: tab,
                url: None,
                original: None,
                artwork_id: None,
            },
        );
    }
    let game = game.clone();
    crate::ui_thread::invoke(move |cx| {
        toast::show_success(
            tr("big_picture.steamgriddb_artwork_reset"),
            ToastOptions::default(),
            cx,
        );
        update(access, cx, |m, cx| {
            m.customization.pending_tab = None;
            m.customization.refresh_artwork_state(access, &game);
            crate::big_picture::library::reload(cx);
        });
    });
}

/// A picked tile: the artwork selection (and its cloud copy for
/// subscribers), then the selection, the page, the toast.
fn pick(
    access: Access,
    game: &LibraryGame,
    item: &ArtworkItem,
    tab: &'static str,
    cx: &mut gpui::App,
) {
    let (shop, object_id) = (game.shop().to_string(), game.object_id().to_string());
    let url = item.renderable_url(tab).to_string();
    let id = item.id;
    update(access, cx, |m, _| {
        m.customization.grid.pending_id = Some(id)
    });
    let db = crate::app::db();
    hydra_core::artwork::set_selection(&db, &shop, &object_id, tab, Some((&url, id)));
    if crate::services::library_sync::has_active_subscription() {
        let api = crate::app::api();
        let (shop, object_id, url) = (shop.clone(), object_id.clone(), url.clone());
        std::thread::spawn(move || {
            hydra_core::artwork::sync_steamgriddb(&api, &shop, &object_id, tab, &url);
        });
    }
    toast::show_success(
        tr("big_picture.steamgriddb_artwork_updated"),
        ToastOptions::default(),
        cx,
    );
    let game = game.clone();
    update(access, cx, move |m, cx| {
        m.customization.grid.pending_id = None;
        m.customization.refresh_artwork_state(access, &game);
        crate::big_picture::library::reload(cx);
    });
}

/// Saves the title (custom games: the custom game record), on a worker.
fn save_title(shop: &str, object_id: &str, title: &str) -> bool {
    if shop == "custom" {
        // the title with the record's own art (`iconUrl`, `logoImageUrl`,
        // `libraryHeroImageUrl`; none when empty)
        let db = crate::app::db();
        let key = hydra_db::keys::game(shop, object_id);
        let record: serde_json::Map<String, serde_json::Value> =
            db.get_in(hydra_db::keys::GAMES, &key).unwrap_or_default();
        let art = |k: &str| {
            record
                .get(k)
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let update = hydra_core::scan::CustomGameUpdate {
            title: title.to_string(),
            icon_url: art("iconUrl"),
            logo_image_url: art("logoImageUrl"),
            library_hero_image_url: art("libraryHeroImageUrl"),
            ..Default::default()
        };
        return hydra_core::scan::update_custom_game(&db, &key, &update)
            .map_err(|error| log::error!("Failed to update the custom game's title: {error}"))
            .is_ok();
    }
    hydra_core::artwork::update_game_custom_assets(
        &crate::app::db(),
        &hydra_core::artwork::CustomAssetsUpdate {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
            title: title.to_string(),
            assets: Default::default(),
        },
    )
    .map_err(|error| log::error!("Failed to update the game's title: {error}"))
    .is_ok()
}
