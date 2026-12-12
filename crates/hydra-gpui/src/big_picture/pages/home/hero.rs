//! The home page's hero: the featured game over its animated hero art (the
//! shared animated hero layers and overlay of the library hero), its logo
//! (or title), description and two actions.

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Rgba, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::data::HomeGame;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::exact;
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::pages::library::hero::{HeroState, background_layers, overlay_gradient};
use crate::big_picture::theme;

/// The hero's height.
pub const HERO_HEIGHT: f32 = 750.;
/// The logo's width.
const LOGO_W: f32 = 520.;
const LOGO_H: f32 = 260.;

pub const ADD_TO_LIBRARY_ID: &str = "home-hero-add-to-library";
pub const OPEN_GAME_PAGE_ID: &str = "home-hero-open-game-page";
pub const DOWNLOAD_ID: &str = "home-hero-download";
pub const ACTIONS_REGION_ID: &str = "home-hero-actions";

pub fn is_action(id: &str) -> bool {
    matches!(id, ADD_TO_LIBRARY_ID | OPEN_GAME_PAGE_ID | DOWNLOAD_ID)
}

pub struct HeroProps<'a> {
    pub game: &'a HomeGame,
    /// The featured game's library entry, if any.
    pub library_game: Option<&'a LibraryGame>,
    /// Where down / up lead from the hero.
    pub down: Option<FocusOverrideTarget>,
    pub up: FocusOverrideTarget,
    pub adding: bool,
    pub on_open: Handler,
    /// Launch Game / Download Game
    pub on_download_or_play: Handler,
    pub on_add_to_library: Handler,
}

/// The home hero. Returns the section and the hero's dominant color.
pub fn render(
    state: &mut HeroState,
    props: HeroProps,
    width: f32,
    window: &mut Window,
) -> (AnyElement, Option<Rgba>) {
    let scale = window.scale_factor();
    let (device_w, device_h) = (
        (width * scale).round() as u32,
        (HERO_HEIGHT * scale).round() as u32,
    );
    // the library game's preferred assets over the featured game's
    let assets =
        resolve_preferred_game_assets(props.library_game.map(|g| &*g.0), Some(&props.game.obj));
    let (layers, dominant) = background_layers(state, &assets.hero_src, device_w, device_h, window);
    let overlay = overlay_gradient(device_h);
    let fill = |image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
    };

    let content = content(&props, &assets.logo_src, dominant, window);
    let section = div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .bg(theme::background())
        .text_color(theme::text())
        .children(layers)
        .children(overlay.image().map(fill))
        .child(content)
        .into_any_element();
    (section, dominant)
}

fn content(
    props: &HeroProps,
    logo_src: &str,
    dominant: Option<Rgba>,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let game = props.game;
    let logo = (!logo_src.is_empty()).then(|| {
        let (w, h) = (
            (LOGO_W * scale).round() as u32,
            (LOGO_H * scale).round() as u32,
        );
        art::picture(
            &format!("bp-hero-logo:{w}x{h}:{logo_src}"),
            logo_src,
            move |image| Made::from(art::contain_fit(&image, w, h)),
        )
    });
    // the logo, or its fallback once it failed
    let fallback = div()
        .max_w_full()
        .text_size(px(56.))
        .font_weight(FontWeight::BOLD)
        .line_height(px(56.))
        .text_color(theme::primary())
        .child(game.title.clone());
    let logo_box = div()
        .flex()
        .items_start()
        .justify_start()
        .w(px(LOGO_W))
        .max_w_full()
        .h(px(LOGO_H))
        .flex_none()
        .map(|d| match &logo {
            None => d.child(fallback),
            Some(art) if art.is_failed() => d.child(fallback),
            Some(art) => match art.ready() {
                // contained, at the left, centred vertically
                Some((image, (w, h))) => d.child(
                    div().flex().items_center().size_full().child(
                        img(ImageSource::Render(image))
                            .flex_none()
                            .w(px(w as f32 / scale))
                            .h(px(h as f32 / scale))
                            .object_fit(ObjectFit::Fill),
                    ),
                ),
                None => d,
            },
        });

    let up = props.up.clone();
    let down = props.down.clone().unwrap_or(FocusOverrideTarget::Block);
    let in_library = props.library_game.is_some();
    let has_executable = props
        .library_game
        .and_then(|g| g.str("executablePath"))
        .is_some_and(|p| !p.is_empty());
    let second_id = if in_library {
        DOWNLOAD_ID
    } else {
        ADD_TO_LIBRARY_ID
    };
    let second_overrides = FocusOverrides::new()
        .with(
            FocusDirection::Left,
            nav::get_item_focus_target(OPEN_GAME_PAGE_ID),
        )
        .with(FocusDirection::Right, FocusOverrideTarget::Block)
        .with(FocusDirection::Up, up.clone())
        .with(FocusDirection::Down, down.clone());
    let open_overrides = FocusOverrides::new()
        .with(
            FocusDirection::Left,
            nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME),
        )
        .with(FocusDirection::Right, nav::get_item_focus_target(second_id))
        .with(FocusDirection::Up, up)
        .with(FocusDirection::Down, down);

    let actions = Group::horizontal(ACTIONS_REGION_ID).scope(|| {
        let mut view = Button::new(OPEN_GAME_PAGE_ID, exact("View Details"))
            .size(Size::Large)
            .variant(Variant::Primary)
            .navigation_overrides(open_overrides)
            .on_click(props.on_open.clone());
        view.color = dominant;
        view.steal_focus_on_appear = true;
        view.suppress_auto_scroll = true;
        let mut second = if in_library {
            let (label, icon) = if has_executable {
                ("Launch Game", "play-fill")
            } else {
                ("Download Game", "download-simple")
            };
            Button::new(DOWNLOAD_ID, exact(label))
                .size(Size::Large)
                .variant(Variant::Primary)
                .icon(icon, 24.)
                .navigation_overrides(second_overrides)
                .on_click(props.on_download_or_play.clone())
        } else {
            Button::new(ADD_TO_LIBRARY_ID, exact("Add to Library"))
                .size(Size::Large)
                .variant(Variant::Secondary)
                .icon("plus-circle", 24.)
                .loading(props.adding)
                .navigation_overrides(second_overrides)
                .on_click(props.on_add_to_library.clone())
        };
        second.suppress_auto_scroll = true;
        div()
            .relative()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(theme::spacing(4.)))
            .child(nav::elements::region_probe(ACTIONS_REGION_ID))
            .child(view.render(window))
            .child(second.render(window))
            .into_any_element()
    });

    // the hero's content: its own layer (it overlaps the animated hero
    // picture), so only text on an opaque button is LCD there.
    div()
        .compositing_layer()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .flex()
        .flex_row()
        .items_end()
        .justify_between()
        .gap(px(theme::spacing(12.)))
        .px(px(theme::spacing(16.)))
        .pb(px(theme::spacing(16.)))
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(10.)))
                .max_w(px(560.))
                .min_w_0()
                .child(logo_box)
                .when_some(
                    game.description.clone().filter(|d| !d.is_empty()),
                    |d, description| {
                        d.child(
                            div()
                                .max_w(px(520.))
                                .text_color(theme::text())
                                .text_size(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .line_height(px(16. * 1.35))
                                .child(description),
                        )
                    },
                )
                .child(actions),
        )
        .into_any_element()
}
