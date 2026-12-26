//! The library's hero and the animated hero image: the last played game
//! over its hero art, the blend canvas that melts the art's bottom into the
//! page, the logo, the actions and the two stats.

use std::time::Instant;

use gpui::{
    AnyElement, ElementTransform, FontWeight, ImagePlacement, ImageSource, IntoElement, ObjectFit,
    ParentElement, Rgba, Styled, StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::art::{self, Canvas, Made, Premul, cover_fill};
use super::{ids_local as ids, string_color};
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::{exact, icon};
use crate::big_picture::drift::{drifting, moving};
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

/// The hero's height.
pub const HERO_HEIGHT: f32 = 600.;
/// The background layers' fade: 0.3s cubic-bezier(0.33, 1, 0.68, 1).
const LAYER_FADE_MS: f32 = 300.;
/// The art's drift: 20s ease-in-out, back and forth, forever.
const DRIFT_MS: f64 = 20_000.;

/// One background layer.
struct Layer {
    src: String,
    incoming: bool,
    /// When the incoming layer's picture arrived (its fade starts).
    shown_at: Option<Instant>,
}

/// The hero's background layers.
#[derive(Default)]
pub struct HeroState {
    layers: Vec<Layer>,
}

impl HeroState {
    fn sync(&mut self, src: &str) {
        if src.is_empty() {
            self.layers.clear();
            return;
        }
        if self.layers.iter().any(|layer| layer.src == src) {
            return;
        }
        match self.layers.iter().position(|layer| !layer.incoming) {
            None => {
                self.layers = vec![Layer {
                    src: src.to_string(),
                    incoming: false,
                    shown_at: None,
                }]
            }
            Some(base) => {
                let base = self.layers.remove(base);
                self.layers = vec![
                    base,
                    Layer {
                        src: src.to_string(),
                        incoming: true,
                        shown_at: None,
                    },
                ];
            }
        }
    }
}

/// What the hero shows for the featured game.
pub struct HeroProps<'a> {
    pub game: Option<&'a LibraryGame>,
    pub language: &'a str,
    pub now_ms: f64,
    pub favorite_loading: bool,
    pub on_primary: Handler,
    pub on_options: Handler,
    pub on_favorite: Handler,
}

pub fn render(state: &mut HeroState, props: HeroProps, window: &mut Window) -> AnyElement {
    let (art, dominant) = art_of(state, props.game, window);
    let assets = resolve_preferred_game_assets(props.game.map(|g| &*g.0), None);
    let content = content(&props, &assets.logo_src, dominant, window);
    art
        // the scroll anchor: the hero actions scroll the whole hero into view
        .child(nav::elements::region_probe(ids::HERO_ACTIONS_REGION_ID))
        .child(content)
        .into_any_element()
}

/// The hero without its words and buttons.
pub fn render_art(
    state: &mut HeroState,
    game: Option<&LibraryGame>,
    window: &mut Window,
) -> gpui::Stateful<gpui::Div> {
    art_of(state, game, window).0
}

fn art_of(
    state: &mut HeroState,
    game: Option<&LibraryGame>,
    window: &mut Window,
) -> (gpui::Stateful<gpui::Div>, Option<Rgba>) {
    let scale = window.scale_factor();
    let viewport = window.viewport_size();
    // the hero is the page's width: the window less the sidebar spacer
    let width = (f32::from(viewport.width) - 88.).max(1.);
    let (device_w, device_h) = (
        (width * scale).round() as u32,
        (HERO_HEIGHT * scale).round() as u32,
    );
    let assets = resolve_preferred_game_assets(game.map(|g| &*g.0), None);
    let (layers, dominant) = background_layers(state, &assets.hero_src, device_w, device_h, window);
    let overlay = overlay_gradient(device_h);
    let art = div()
        .id("library-hero")
        .relative()
        .flex_none()
        .w_full()
        .h(px(HERO_HEIGHT))
        .overflow_hidden()
        .bg(theme::background())
        .children(layers)
        .children(overlay.image().map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        }));
    (art, dominant)
}

/// The overlay over a hero `device_h` tall: transparent at the top to the
/// background at 97%, its midpoint at 44% (the library's hero, the game
/// page's).
pub fn overlay_gradient(device_h: u32) -> art::Art {
    art::art(&format!("bp-hero-overlay:{device_h}"), move |_| {
        let stops = [
            (Premul::rgba(0, 0, 0, 0.), 0.),
            (Premul::rgba(8, 8, 8, 1.), 0.97),
        ];
        Some(Made::from(art::linear_gradient_image(
            1,
            device_h,
            180.,
            &stops,
            &[Some(0.44)],
        )))
    })
}

/// The hero's background layers, each an animated hero image: the layers
/// (the incoming one fading in over 300ms) and the hero picture's dominant
/// colour.
pub fn background_layers(
    state: &mut HeroState,
    hero_src: &str,
    device_w: u32,
    device_h: u32,
    window: &mut Window,
) -> (Vec<AnyElement>, Option<Rgba>) {
    layers(state, hero_src, device_w, device_h, false, window)
}

/// `background_layers` with an animated hero picture (GIF, WebP, APNG) playing.
pub fn animated_background_layers(
    state: &mut HeroState,
    hero_src: &str,
    device_w: u32,
    device_h: u32,
    window: &mut Window,
) -> (Vec<AnyElement>, Option<Rgba>) {
    layers(state, hero_src, device_w, device_h, true, window)
}

fn layers(
    state: &mut HeroState,
    hero_src: &str,
    device_w: u32,
    device_h: u32,
    animate: bool,
    window: &mut Window,
) -> (Vec<AnyElement>, Option<Rgba>) {
    let now = Instant::now();
    state.sync(hero_src);
    let mut dominant: Option<Rgba> = None;
    let mut layers: Vec<AnyElement> = Vec::new();
    let mut promote = None;
    for (index, layer) in state.layers.iter_mut().enumerate() {
        let picture = hero_picture(&layer.src, device_w, device_h);
        let blend = hero_blend(&layer.src, device_w, device_h);
        if layer.src == hero_src {
            dominant = picture.color().and_then(string_color);
        }
        if picture.is_failed() && layer.incoming {
            // a failed picture: the incoming layer goes
            promote = Some((index, false));
            continue;
        }
        let image = picture.image();
        let playing = if animate && crate::images::is_animated_candidate(&layer.src) {
            match art::animated(
                &format!("bp-hero-anim:{device_w}x{device_h}:{}", layer.src),
                &layer.src,
                move |f| crate::anim_image::fill(f, device_w, device_h),
            ) {
                art::Animated::Playing(picture, _) => Some(picture),
                _ => None,
            }
        } else {
            None
        };
        let opacity = if layer.incoming {
            match (layer.shown_at, &image) {
                (None, Some(_)) => {
                    layer.shown_at = Some(now);
                    0.
                }
                (Some(at), _) => {
                    let t = (now.duration_since(at).as_secs_f32() * 1000. / LAYER_FADE_MS).min(1.);
                    if t >= 1. {
                        promote = Some((index, true));
                    }
                    crate::theme::cubic_bezier(0.33, 1., 0.68, 1., t)
                }
                (None, None) => 0.,
            }
        } else {
            1.
        };
        if layer.incoming && opacity < 1. {
            window.request_animation_frame();
        }
        layers.push(
            div()
                .absolute()
                .inset_0()
                .opacity(opacity)
                .children(match playing {
                    Some(picture) => Some(animated_drift(picture, window)),
                    None => image.map(|image| drifting(image, motion, window)),
                })
                .children(blend.image().map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                }))
                .into_any_element(),
        );
    }
    match promote {
        Some((index, true)) => {
            let mut layer = state.layers.remove(index);
            layer.incoming = false;
            state.layers = vec![layer];
        }
        Some((index, false)) => {
            state.layers.remove(index);
        }
        None => {}
    }
    (layers, dominant)
}

/// The animated hero image's main picture: the art covering the hero,
/// drifting.
fn animated_drift(picture: crate::anim_image::Picture, window: &Window) -> AnyElement {
    let image =
        move |bounds, window: &mut Window, cx: &mut gpui::App| picture.frame_in(bounds, window, cx);
    moving(image, false, motion, window)
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element()
}

fn motion() -> ImagePlacement {
    let v = if crate::big_picture::dev::frozen() {
        0.
    } else {
        let t = crate::big_picture::motion::clock_ms() / DRIFT_MS;
        let cycle = t.floor();
        let frac = (t - cycle) as f32;
        let progress = if cycle as i64 % 2 == 0 {
            frac
        } else {
            1. - frac
        };
        crate::big_picture::motion::ease_in_out(progress)
    };
    ImagePlacement {
        transform: ElementTransform::translate(px(-10. * v), px(-10. * v)).then_scale(1. + 0.1 * v),
        ..Default::default()
    }
}

fn hero_picture(src: &str, w: u32, h: u32) -> art::Art {
    art::picture(&format!("bp-hero:{w}x{h}:{src}"), src, move |image| Made {
        color: hydra_core::dominant_color::dominant_color(&image),
        image: cover_fill(&image, w, h),
    })
}

fn hero_blend(src: &str, w: u32, h: u32) -> art::Art {
    art::picture(&format!("bp-hero-blend:{w}x{h}:{src}"), src, move |image| {
        Made::from(blend_canvas(&image.to_rgba8(), w as f32, h as f32))
    })
}

/// The animated hero image's blend: two blurred copies of the art's
/// bottom, masked to the lower part, then a fade to the background. The
/// blurred layers are painted at a quarter of the size (their blur is 32px
/// or more), the fade at full size.
pub fn blend_canvas(image: &image::RgbaImage, width: f32, height: f32) -> image::RgbaImage {
    const Q: f32 = 4.;
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    // the cover crop
    let (sx, sy, sw, sh) = if iw / ih > width / height {
        let crop_w = ih * width / height;
        ((iw - crop_w) / 2., 0., crop_w, ih)
    } else {
        let crop_h = iw * height / width;
        (0., (ih - crop_h) / 2., iw, crop_h)
    };
    let blur1 = 32f32.max(height * 0.08) / Q;
    let blur2 = 64f32.max(height * 0.13) / Q;
    let pad = (blur2 * 3.).ceil() as usize + 2;
    let (cw, ch) = ((width / Q).ceil() as usize, (height / Q).ceil() as usize);
    // the source shrunk so the crop's width is the quarter canvas' width
    let k = (cw as f32 / sw).min(1.);
    let small = hydra_anim::resize::resize_rgba(
        image,
        ((iw * k).round() as u32).max(1),
        ((ih * k).round() as u32).max(1),
        image::imageops::FilterType::Triangle,
    );
    let (sx, sy, sw, sh) = (sx * k, sy * k, sw * k, sh * k);
    let (w, h) = (width / Q, height / Q);
    let padded = |layer: [f32; 4]| {
        [
            layer[0] + pad as f32,
            layer[1] + pad as f32,
            layer[2],
            layer[3],
        ]
    };
    let bottom_h = sh * 0.34;

    let mut first = Canvas::new(cw + 2 * pad, ch + 2 * pad);
    first.draw_scaled(
        &small,
        [sx, sy + sh - bottom_h, sw, bottom_h],
        padded([-w * 0.03, h * 0.28, w * 1.06, h * 0.9]),
    );
    first.blur(blur1);
    first.saturate(1.08);
    let mut second = Canvas::new(cw + 2 * pad, ch + 2 * pad);
    second.draw_scaled(
        &small,
        [sx, sy + sh - bottom_h * 0.8, sw, bottom_h * 0.8],
        padded([-w * 0.06, h * 0.36, w * 1.12, h * 0.84]),
    );
    second.blur(blur2);
    let mut layer = Canvas::new(cw + 2 * pad, ch + 2 * pad);
    layer.draw_over(&first, 0.56);
    layer.draw_over(&second, 0.28);
    let layer = layer.crop(pad, pad, cw, ch);

    // up to the full size, then the masks and the fade per row
    let (fw, fh) = (width.round() as usize, height.round() as usize);
    let mut out = Canvas::new(fw, fh);
    for y in 0..fh {
        let v = ((y as f32 + 0.5) / Q - 0.5).clamp(0., (ch - 1) as f32);
        let (y0, fy) = (v.floor() as usize, v.fract());
        let y1 = (y0 + 1).min(ch - 1);
        let fy_pos = (y as f32 + 0.5) / height;
        let mask = mask_alpha(fy_pos) * (1. - seam_alpha(y as f32 + 0.5, height));
        let fade = fade_alpha(y as f32 + 0.5, height);
        for x in 0..fw {
            let u = ((x as f32 + 0.5) / Q - 0.5).clamp(0., (cw - 1) as f32);
            let (x0, fx) = (u.floor() as usize, u.fract());
            let x1 = (x0 + 1).min(cw - 1);
            let at = |xx: usize, yy: usize| layer.px[yy * cw + xx];
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            let mut p = [0f32; 4];
            for i in 0..4 {
                let top = a[i] + (b[i] - a[i]) * fx;
                let bottom = c[i] + (d[i] - c[i]) * fx;
                p[i] = (top + (bottom - top) * fy) * mask;
            }
            // source-over the background at `fade`
            let bg = 8. / 255.;
            for (i, value) in p.iter_mut().enumerate() {
                let src = if i == 3 { fade } else { bg * fade };
                *value = src + *value * (1. - fade);
            }
            out.px[y * fw + x] = p;
        }
    }
    out.to_image()
}

/// The bottom mask (`destination-in`): its alpha at `t` of the height.
fn mask_alpha(t: f32) -> f32 {
    const STOPS: [(f32, f32); 7] = [
        (0., 0.),
        (0.22, 0.),
        (0.42, 0.03),
        (0.62, 0.16),
        (0.78, 0.42),
        (0.92, 0.72),
        (1., 1.),
    ];
    piecewise(&STOPS, t)
}

/// The seam softener (`destination-out`), painted from 0.2 to 0.58 of the height.
fn seam_alpha(y: f32, height: f32) -> f32 {
    let (from, to) = (height * 0.2, height * 0.58);
    if y < from || y >= to {
        return 0.;
    }
    piecewise(&[(0., 1.), (0.38, 0.4), (1., 0.)], (y - from) / (to - from))
}

/// The vertical fade to the background, painted from 0.32 of the height.
fn fade_alpha(y: f32, height: f32) -> f32 {
    let from = height * 0.32;
    if y < from {
        return 0.;
    }
    piecewise(
        &[
            (0., 0.),
            (0.14, 0.022),
            (0.32, 0.088),
            (0.54, 0.198),
            (0.72, 0.418),
            (0.86, 0.748),
            (0.94, 0.99),
            (1., 1.),
        ],
        (y - from) / (height - from),
    )
}

fn piecewise(stops: &[(f32, f32)], t: f32) -> f32 {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for pair in stops.windows(2) {
        let ((p0, v0), (p1, v1)) = (pair[0], pair[1]);
        if t <= p1 {
            return v0 + (v1 - v0) * ((t - p0) / (p1 - p0).max(1e-6));
        }
    }
    stops[stops.len() - 1].1
}

/// The hero's content.
fn content(
    props: &HeroProps,
    logo_src: &str,
    dominant: Option<Rgba>,
    window: &mut Window,
) -> AnyElement {
    let game = props.game;
    let scale = window.scale_factor();
    let logo = (!logo_src.is_empty()).then(|| {
        let (w, h) = ((337. * scale).round() as u32, (210. * scale).round() as u32);
        art::picture(
            &format!("bp-hero-logo:{w}x{h}:{logo_src}"),
            logo_src,
            move |image| Made::from(art::contain_fit(&image, w, h)),
        )
    });
    let title = game.map(|g| g.title().to_string()).unwrap_or_default();
    // contained, at the left, centred vertically
    let logo_box = div()
        .flex()
        .items_center()
        .justify_start()
        .w(px(337.))
        .h(px(210.))
        .flex_none()
        .map(|d| match logo.as_ref().and_then(|art| art.ready()) {
            Some((image, (w, h))) => d.child(
                img(ImageSource::Render(image))
                    .flex_none()
                    .w(px(w as f32 / scale))
                    .h(px(h as f32 / scale))
                    .object_fit(ObjectFit::Fill),
            ),
            None if logo.is_some() => d,
            None => d.child(
                div()
                    .max_w_full()
                    .text_size(px(48.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(48.))
                    .text_color(theme::primary())
                    .child(title.clone()),
            ),
        });

    let last_played = {
        use hydra_bp_data::helpers::date::{DateInput, format_relative_date};
        let fallback = crate::app::tr("big_picture.recently_played_fallback").to_string();
        let period = format_relative_date(
            game.and_then(|g| g.str("lastTimePlayed"))
                .map(DateInput::Text),
            Some(props.language),
            Some(&fallback),
            props.now_ms,
        );
        crate::app::tr_with(
            "game_details.last_time_played",
            &[("period", period.into())],
        )
    };
    let copy = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(theme::spacing(1.)))
        .text_color(theme::primary())
        .child(
            tight_line(20., 20.)
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(exact("Continue playing:")),
        )
        .child(
            tight_line(16., 16.)
                .mt(px(theme::spacing(1.)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_secondary())
                .child(last_played),
        );

    let playable = game.is_some_and(hydra_bp_data::library_page::is_playable);
    let favorite = game.is_some_and(|g| g.flag("favorite"));
    let sidebar_library = nav::get_item_focus_target(nav_ids::sidebar_item_ids::LIBRARY);
    let down = FocusOverrideTarget::item(ids::FILTERS_SEARCH_INPUT_ID);
    let actions = Group::horizontal(ids::HERO_ACTIONS_REGION_ID)
        .navigation_overrides(FocusOverrides::new().with(FocusDirection::Down, down.clone()))
        .scope(|| {
            let mut launch = Button::new(
                ids::HERO_LAUNCH_BUTTON_ID,
                exact(if playable {
                    "Launch Game"
                } else {
                    "Download Game"
                }),
            )
            .icon(
                if playable {
                    "play-fill"
                } else {
                    "download-simple"
                },
                24.,
            )
            .disabled(game.is_none())
            .on_click(props.on_primary.clone())
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Left, sidebar_library)
                    .with(
                        FocusDirection::Right,
                        FocusOverrideTarget::item(ids::HERO_OPEN_SETTINGS_BUTTON_ID),
                    )
                    .with(FocusDirection::Down, down.clone()),
            );
            launch.color = dominant;
            let options = Button::new(
                ids::HERO_OPEN_SETTINGS_BUTTON_ID,
                crate::app::tr("game_details.options"),
            )
            .variant(Variant::Secondary)
            .icon("gear", 24.)
            .disabled(game.is_none())
            .on_click(props.on_options.clone())
            .navigation_overrides(
                FocusOverrides::new()
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(ids::HERO_LAUNCH_BUTTON_ID),
                    )
                    .with(
                        FocusDirection::Right,
                        FocusOverrideTarget::item(ids::HERO_FAVORITE_BUTTON_ID),
                    )
                    .with(FocusDirection::Down, down.clone()),
            );
            let mut heart = Button::new(ids::HERO_FAVORITE_BUTTON_ID, "")
                .variant(Variant::Secondary)
                .size(Size::Icon)
                .icon(if favorite { "heart-fill" } else { "heart" }, 24.)
                .loading(props.favorite_loading)
                .disabled(game.is_none())
                .on_click(props.on_favorite.clone())
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(
                            FocusDirection::Left,
                            FocusOverrideTarget::item(ids::HERO_OPEN_SETTINGS_BUTTON_ID),
                        )
                        .with(FocusDirection::Right, FocusOverrideTarget::Block)
                        .with(FocusDirection::Down, down.clone()),
                );
            heart.label = None;
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(theme::spacing(4.)))
                .child(launch.render(window))
                .child(vertical_divider())
                .child(options.render(window))
                .child(heart.render(window))
        });

    let unlocked = game
        .and_then(|g| g.number("unlockedAchievementCount"))
        .unwrap_or(0.);
    let total = game
        .and_then(|g| g.number("achievementCount"))
        .unwrap_or(0.);
    let achievements = if total > 0. {
        format!("{} / {}", unlocked as i64, total as i64)
    } else {
        format!("{}", unlocked as i64)
    };
    let playtime =
        hydra_bp_data::library_page::hero_playtime_label(game.map(|g| g.displayed_play_time()));
    let stat = |icon_name: &'static str, value: String, label: &'static str, left: bool| {
        let r = px(theme::spacing(2.));
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(theme::spacing(1.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(theme::spacing(1.)))
                    .h(px(91.))
                    .bg(theme::surface())
                    .text_color(theme::text())
                    .text_size(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(px(28.))
                    .map(|d| {
                        if left {
                            d.rounded_tl(r)
                        } else {
                            d.rounded_tr(r)
                        }
                    })
                    .child(icon(icon_name, 28., theme::text()))
                    .child(value),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(px(37.))
                    .px(px(theme::spacing(4.)))
                    .py(px(theme::spacing(2.)))
                    .bg(theme::surface())
                    .text_color(theme::text_secondary())
                    .text_size(px(16.))
                    .line_height(px(16.))
                    .map(|d| {
                        if left {
                            d.rounded_bl(r)
                        } else {
                            d.rounded_br(r)
                        }
                    })
                    .child(exact(label)),
            )
    };
    let stats = div()
        .grid()
        .grid_cols(2)
        .gap(px(theme::spacing(1.)))
        .w(px(336.))
        .flex_none()
        .child(stat("trophy", achievements, "Achievements", true))
        .child(stat("clock", playtime, "Hours Played", false));

    // the content is its own layer (it overlaps the animated hero
    // picture), so all its text is drawn grayscale, the opaque buttons'
    // labels too
    div()
        .compositing_layer()
        .grayscale_text()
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
                .gap(px(theme::spacing(6.)))
                .max_w(px(337.))
                .min_w_0()
                .child(logo_box)
                .child(copy)
                .child(actions),
        )
        .child(stats)
        .into_any_element()
}

/// One line of text at `size` in a `line` tall box, where the line is
/// shorter than the font's own: the glyphs belong centred with a negative
/// half-leading, but GPUI CE keeps them at the top of the line box. The
/// box is `line` tall, the text pulled up by `floor((line - normal) / 2)`.
pub fn tight_line(size: f32, line: f32) -> gpui::Div {
    let normal = f32::from(theme::normal_line_height(size));
    let shift = ((line - normal) / 2.).floor().min(0.);
    div()
        .flex()
        .flex_col()
        .flex_none()
        .h(px(line))
        .text_size(px(size))
        .line_height(px(normal))
        // a spacer pulling the text that follows up
        .child(div().flex_none().h(px(0.)).mt(px(shift)))
}

/// The hero's action divider (and the filters toolbar's): a 1x28 divider
/// in the secondary text colour at 70%.
pub fn vertical_divider() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(1.))
        .h(px(28.))
        .child(
            div()
                .w(px(1.))
                .h(px(28.))
                .bg(theme::text_secondary())
                .opacity(0.7),
        )
}
