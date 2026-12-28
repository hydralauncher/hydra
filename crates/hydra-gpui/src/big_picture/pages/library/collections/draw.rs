//! Draws the pictures of the collection screens: covers, empty frames, the
//! art panels and the consoles, and the light of the room behind them.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, EdgeMask, ElementTransform, FontWeight, ImageSource, IntoElement, ObjectFit,
    ParentElement, RenderImage, SharedString, Styled, StyledImage, Window, div, img, prelude::*,
    px, relative,
};
use hydra_core::library::Presentation;

use super::super::art::{Art, in_list};
use super::super::cards::{CardGeom, CoverParts, library_cover};
use super::super::stage::{Pose, Swap};
use super::super::{LibraryPage, fade, string_color};
use super::art::{self, Sources};
use super::layout::{self, Area};
use super::screens::light_text;
use super::{Screen, is_collection_tab};
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::{css_shadow, icon};
use crate::big_picture::motion::ease_in_out;
use crate::big_picture::theme;
use crate::theme::{black, white};

const COVER_RADIUS: f32 = 4.;
const CARD_RADIUS: f32 = 8.;
/// The icon on a cover or a frame, over its width.
const ICON_SCALE: f32 = 0.23;
const LIGHT_FADE_MS: f32 = 520.;
const DIM_LIGHT_FADE_MS: f32 = 420.;
/// Art that arrives fades in over the light that stood in for it.
const ART_FADE_MS: f32 = 240.;
/// The large art of a card waits until the focus rests this long.
const ART_REST_MS: f32 = 120.;
/// The focused art drifts: one way takes this long, between two scales.
const DRIFT_MS: f64 = 18_000.;
const DRIFT_FROM: f32 = 1.02;
const DRIFT_TO: f32 = 1.1;
const DRIFT_X: f32 = 0.016;
const DRIFT_Y: f32 = -0.014;
/// It rests after this long without a press.
const DRIFT_REST_SECS: f32 = 20.;
/// The empty frames where a collection has no games.
const EMPTY_SCALE: f32 = 0.52;
const EMPTY_SPACING: f32 = 0.8;
const EMPTY_DROP: f32 = 10.;
const EMPTY_TURN: f32 = 9.;
/// The shadow under the pictures, in the colour of their art.
const GLOW_BLUR: f32 = 44.;
const GLOW_DROP: f32 = 14.;
const GLOW_LEVEL: f32 = 0.6;
/// The same under the picked game's large cover (drop, blur).
const LARGE_GLOW: (f32, f32) = (24., 110.);
/// The dark shadow under every other cover (drop, blur, level).
const COVER_SHADOW: (f32, f32, f32) = (10., 34., 0.45);
/// An empty frame: its gradient's angle and greys, and its border.
const FRAME_ANGLE: f32 = 150.;
const FRAME_LIGHT: u32 = 0x3a3a42;
const FRAME_DARK: u32 = 0x1d1d22;
const FRAME_BORDER: f32 = 0.3;
/// The room the three empty frames take, in their widths and heights.
const EMPTY_ROOM: (f32, f32) = (3., 1.2);
/// How dark the page's black is over art: (place, level) from the start of
/// the gradient to its end.
type Shade<const N: usize> = [(f32, f32); N];
const HEADER_SHADE: Shade<2> = [(0., 0.72), (0.6, 0.12)];
const CARD_SHADE: Shade<2> = [(0.3, 0.), (1., 0.82)];
const DIM_SHADE: Shade<2> = [(0., 0.25), (1., 0.62)];
/// Behind the grid, and lighter behind the cards.
const GRID_SHADE: Shade<3> = [(0., 0.62), (0.5, 0.71), (1., 0.8)];
const CARDS_SHADE: Shade<3> = [(0., 0.12), (0.6, 0.34), (1., 0.8)];
const DOWN: f32 = 180.;
const RIGHT: f32 = 90.;
/// The outline of the focused tile (width, distance).
const FOCUS_OUTLINE: (f32, f32) = (3., 5.);

/// The words on a card: how far from its sides and its bottom, and the name
/// (None: the size of body text).
struct LabelSizes {
    inset: f32,
    bottom: f32,
    name_tv: Option<f32>,
    name_handheld: Option<f32>,
}

const TILE_LABEL: LabelSizes = LabelSizes {
    inset: 24.,
    bottom: 20.,
    name_tv: Some(26.),
    name_handheld: Some(19.),
};
const CARD_LABEL: LabelSizes = LabelSizes {
    inset: 18.,
    bottom: 14.,
    name_tv: None,
    name_handheld: None,
};
const LABEL_GAP: f32 = 4.;
const NAME_LINE: f32 = 1.2;
const COUNT_LINE: f32 = 1.3;
const TICK_BOX: f32 = 28.;
const TICK_BOX_RADIUS: f32 = 6.;
const TICK_BOX_GAP: f32 = 12.;
const TICK: f32 = 18.;
/// How wide the soft edge of moving art is, for each pixel it is away.
const TRAVEL_EDGE: f32 = 4.;

/// The words on a card.
#[derive(Clone, PartialEq)]
pub struct Label {
    pub name: SharedString,
    pub count: Option<SharedString>,
    /// A tick box before the name.
    pub checked: Option<bool>,
}

#[derive(Clone, PartialEq)]
pub enum PanelKind {
    /// The art behind the card in front.
    Band,
    /// The art behind an open collection's header.
    Header,
    /// A card this many places beside the one in front.
    Side(i32),
    /// A collection on a game's screen.
    Tile,
}

#[derive(Clone, PartialEq)]
pub struct Panel {
    pub kind: PanelKind,
    pub sources: Sources,
    pub label: Option<Label>,
    pub focused: bool,
}

impl Panel {
    pub fn art(kind: PanelKind, sources: Sources) -> Self {
        Panel {
            kind,
            sources,
            label: None,
            focused: false,
        }
    }
}

#[derive(Clone)]
pub enum Picture {
    Cover {
        row: Rc<Presentation>,
        /// Blurred: a concealed game.
        veiled: bool,
        icon: Option<&'static str>,
        /// Drawn this wide: a sharper picture than the grid's.
        large: Option<f32>,
    },
    /// The outline of a cover that isn't there.
    Frame(Option<&'static str>),
    Panel(Panel),
    Console(&'static str),
}

impl Picture {
    pub fn cover(row: Rc<Presentation>) -> Self {
        Picture::Cover {
            row,
            veiled: false,
            icon: None,
            large: None,
        }
    }

    pub fn large(mut self, width: f32) -> Self {
        if let Picture::Cover { large, .. } = &mut self {
            *large = Some(width);
        }
        self
    }
}

/// The clock of the drift: it stops with the last press.
#[derive(Default)]
pub struct Drift {
    ms: f64,
    last: Option<Instant>,
}

impl Drift {
    /// Moves on; returns how far (0..=1) the art is.
    fn tick(&mut self, now: Instant, window: &mut Window) -> f32 {
        let rests = crate::theme::reduced_motion()
            || crate::big_picture::dev::frozen()
            || crate::big_picture::nav::input::idle_for()
                .is_some_and(|idle| idle.as_secs_f32() > DRIFT_REST_SECS);
        if rests {
            self.last = None;
        } else {
            if let Some(last) = self.last {
                self.ms += now.duration_since(last).as_secs_f64() * 1000.;
            }
            self.last = Some(now);
            window.request_animation_frame();
        }
        let t = (self.ms / DRIFT_MS) % 2.;
        ease_in_out(if t < 1. { t } else { 2. - t } as f32)
    }
}

impl LibraryPage {
    pub(super) fn draw_pictures(
        &mut self,
        area: &Area,
        now: Instant,
        window: &mut Window,
    ) -> Vec<AnyElement> {
        let geom = self.cover_geom(window);
        let over = std::mem::take(&mut self.shelf.over);
        let pictures = over
            .drawn(now)
            .filter(|drawn| drawn.pose.opacity > 0.)
            .filter(|drawn| drawn.pose.on_screen(area.w, area.h))
            .map(|drawn| {
                self.draw_picture(drawn.key, drawn.content, &drawn.pose, geom, now, window)
            })
            .collect();
        self.shelf.over = over;
        pictures
    }

    pub(super) fn draw_picture(
        &mut self,
        key: &str,
        picture: &Picture,
        pose: &Pose,
        geom: CardGeom,
        now: Instant,
        window: &mut Window,
    ) -> AnyElement {
        match picture {
            Picture::Cover {
                row,
                veiled,
                icon,
                large,
            } => {
                let (media, tint) = if *veiled {
                    (art::veil(row).image().map(cover_image), None)
                } else {
                    let CoverParts {
                        media, dominant, ..
                    } = library_cover(row, geom, window);
                    (media, dominant)
                };
                let sharp = large.and_then(|width| {
                    let large = CardGeom::new(width.round() + 2.);
                    let zoom = geom.cover_w / large.cover_w;
                    let cover = library_cover(row, large, window);
                    let media = cover.media.filter(|_| !cover.is_preview)?;
                    Some(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(px(large.cover_w))
                            .h(px(large.cover_h))
                            .transform(ElementTransform::scale(zoom).origin(px(0.), px(0.)))
                            .child(media)
                            .into_any_element(),
                    )
                });
                let glow = match (large, tint) {
                    (Some(_), Some(tint)) => css_shadow(0., LARGE_GLOW.0, LARGE_GLOW.1, tint),
                    _ => cover_shadow(),
                };
                placed(
                    pose,
                    geom,
                    div()
                        .bg(theme::surface())
                        .shadow(vec![glow])
                        .children(media)
                        .children(sharp),
                    *icon,
                )
            }
            Picture::Frame(icon) => placed(
                pose,
                geom,
                div()
                    .bg(gpui::linear_gradient(
                        FRAME_ANGLE,
                        gpui::linear_color_stop(gpui::rgb(FRAME_LIGHT), 0.),
                        gpui::linear_color_stop(gpui::rgb(FRAME_DARK), 1.),
                    ))
                    .border_3()
                    .border_color(white(FRAME_BORDER))
                    .shadow(vec![cover_shadow()]),
                *icon,
            ),
            Picture::Panel(panel) => self.draw_panel(key, panel, pose, now, window),
            Picture::Console(name) => {
                let scale = window.scale_factor();
                let size = (
                    (pose.w * scale).round() as u32,
                    (pose.h * scale).round() as u32,
                );
                let image = art::console(name, size).ready();
                boxed(pose)
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(image.map(|(image, (w, h))| {
                        img(ImageSource::Render(image))
                            .w(px(w as f32 / scale))
                            .h(px(h as f32 / scale))
                    }))
                    .into_any_element()
            }
        }
    }

    /// The three empty frames of a collection without games.
    pub(in super::super) fn empty_frames(
        &mut self,
        tab: &str,
        now: Instant,
        window: &mut Window,
    ) -> AnyElement {
        let geom = self.cover_geom(window);
        let width = geom.cover_w * EMPTY_SCALE;
        let (w, h) = (
            width * EMPTY_ROOM.0,
            width * layout::COVER_RATIO * EMPTY_ROOM.1,
        );
        let concealed = tab == super::CONCEALED_TAB;
        // the middle one in front
        let frames: Vec<_> = [0, 2, 1]
            .into_iter()
            .map(|index| {
                let q = index as f32 - 1.;
                let pose = layout::cover(
                    w / 2. + q * width * EMPTY_SPACING,
                    h / 2. + q.abs() * EMPTY_DROP,
                    width,
                )
                .turn(q * EMPTY_TURN);
                let icon = (concealed && index == 1).then_some("lock-simple");
                self.draw_picture("", &Picture::Frame(icon), &pose, geom, now, window)
            })
            .collect();
        div()
            .relative()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .children(frames)
            .into_any_element()
    }

    /// How far a picture that arrived has faded in.
    fn shown(&mut self, key: &str, now: Instant, window: &mut Window) -> f32 {
        let since = *self.shelf.seen.entry(key.to_string()).or_insert(now);
        let t = now.duration_since(since).as_secs_f32() * 1000. / ART_FADE_MS;
        if t < 1. {
            window.request_animation_frame();
        }
        t.min(1.)
    }

    fn draw_panel(
        &mut self,
        key: &str,
        panel: &Panel,
        pose: &Pose,
        now: Instant,
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        let large = matches!(panel.kind, PanelKind::Band | PanelKind::Header);
        let viewport = window.viewport_size();
        let area = Area {
            w: f32::from(viewport.width),
            h: f32::from(viewport.height),
            tv: false,
        };
        let device = |w: f32, h: f32| ((w * scale).round() as u32, (h * scale).round() as u32);
        let rested = now.duration_since(self.shelf.focused_at).as_secs_f32() * 1000.;
        let hero = if large {
            let band = area.band();
            let waits = panel.kind == PanelKind::Band && rested < ART_REST_MS;
            if waits && panel.sources.has_hero() {
                window.request_animation_frame();
            }
            if waits {
                art::band_ready(&panel.sources, device(band.w, band.h))
            } else {
                art::band(&panel.sources, device(band.w, band.h))
            }
        } else {
            let (w, h) = match panel.kind {
                PanelKind::Tile => {
                    let tile = Area {
                        tv: Sizes::is_tv(window),
                        ..area
                    }
                    .pick()
                    .tile(0, 0., true);
                    (tile.w, tile.h)
                }
                _ => area.side_card_size(),
            };
            art::card(&panel.sources, device(w, h))
        };
        let drift = if large {
            Some(self.shelf.drift.tick(now, window))
        } else {
            None
        };
        let light = art::light(&panel.sources).image();
        let hero = hero.as_ref().and_then(Art::ready);
        let empty = panel.sources == Sources::default();
        let hero = hero.map(|(image, size)| {
            let shown = self.shown(&format!("{large}:{key}"), now, window);
            div()
                .absolute()
                .inset_0()
                .opacity(shown)
                .child(cover_box(image, size, pose, drift))
        });
        let light = light.filter(|_| !(large && empty)).map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        });
        let picture = div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .when(!large, |d| d.rounded(px(CARD_RADIUS)))
            .children(light)
            .children(hero)
            .when(panel.kind == PanelKind::Header, |d| {
                d.child(div().absolute().inset_0().bg(shade(RIGHT, HEADER_SHADE)))
            })
            .when(pose.fade > 0., |d| {
                let mask = EdgeMask::new().bottom(px(0.), relative(pose.fade));
                // large art ends at the window's right edge: on its way there
                // the edge it uncovers is soft
                let away = pose.x - (area.w - pose.w / 2.);
                let soft = px((away.abs() * TRAVEL_EDGE).min(pose.w / 2.));
                let mask = if !large || away == 0. {
                    mask
                } else if away > 0. {
                    mask.left(px(0.), soft)
                } else {
                    mask.right(px(0.), soft)
                };
                d.mask_group().mask(mask)
            });
        let glow = art::light(&panel.sources).color().and_then(string_color);
        let label = panel
            .label
            .as_ref()
            .map(|label| self.draw_label(panel, label, window));
        boxed(pose)
            .when(!large, |d| {
                d.rounded(px(CARD_RADIUS))
                    .bg(theme::surface())
                    .when_some(glow, |d, glow| {
                        d.shadow(vec![css_shadow(
                            0.,
                            GLOW_DROP,
                            GLOW_BLUR,
                            fade(glow, GLOW_LEVEL),
                        )])
                    })
            })
            .child(picture)
            .when(!large, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(CARD_RADIUS))
                        .bg(shade(DOWN, CARD_SHADE)),
                )
            })
            .children(label)
            .when(panel.focused, |d| {
                d.child(crate::big_picture::components::outline_around_border(
                    FOCUS_OUTLINE.0,
                    FOCUS_OUTLINE.1,
                    CARD_RADIUS,
                    0.,
                    white(1.),
                ))
            })
            .into_any_element()
    }

    fn draw_label(&self, panel: &Panel, label: &Label, window: &Window) -> AnyElement {
        let sizes = Sizes::of(window);
        let tile = panel.kind == PanelKind::Tile;
        let label_sizes = if tile { TILE_LABEL } else { CARD_LABEL };
        let name = if Sizes::is_tv(window) {
            label_sizes.name_tv
        } else {
            label_sizes.name_handheld
        };
        let name = name.unwrap_or(sizes.body);
        div()
            .absolute()
            .left(px(label_sizes.inset))
            .right(px(label_sizes.inset))
            .bottom(px(label_sizes.bottom))
            .flex()
            .flex_col()
            .gap(px(LABEL_GAP))
            .grayscale_text()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(TICK_BOX_GAP))
                    .text_size(px(name))
                    .line_height(px(name * NAME_LINE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(white(1.))
                    .children(label.checked.map(|checked| {
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(TICK_BOX))
                            .rounded(px(TICK_BOX_RADIUS))
                            .border_2()
                            .border_color(white(1.))
                            .when(checked, |d| d.child(icon("check-bold", TICK, white(1.))))
                    }))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(label.name.clone()),
                    ),
            )
            .children(label.count.clone().map(|count| {
                div()
                    .text_size(px(sizes.small))
                    .line_height(px(sizes.small * COUNT_LINE))
                    .text_color(light_text())
                    .child(count)
            }))
            .into_any_element()
    }

    /// Makes the pictures of the cards beside the one in front, once the
    /// focus rests: they are there when it moves on.
    pub(super) fn prepare_neighbours(&mut self, area: &Area, now: Instant, window: &mut Window) {
        let rested = now.duration_since(self.shelf.focused_at).as_secs_f32() * 1000.;
        let Some(open) = &self.shelf.open else { return };
        if open.screen != Screen::Browse || rested < ART_REST_MS {
            return;
        }
        let keys = self.card_keys(&Screen::Browse);
        let Some(front) = keys.iter().position(|key| *key == open.focus) else {
            return;
        };
        let scale = window.scale_factor();
        let band = area.band();
        let size = (
            (band.w * scale).round() as u32,
            (band.h * scale).round() as u32,
        );
        let geom = self.cover_geom(window);
        for index in [front.checked_sub(1), Some(front + 1)] {
            let Some(key) = index.and_then(|index| keys.get(index)) else {
                continue;
            };
            let pile = self.pile(&Screen::Browse, key);
            in_list(true, || {
                let _ = art::band(&pile.sources, size);
                if key != super::CONCEALED_TAB {
                    for row in &pile.covers {
                        let _ = library_cover(row, geom, window);
                    }
                }
            });
        }
    }

    /// The room's light and the large art, under the page.
    pub(super) fn draw_backdrop(&mut self, area: &Area, now: Instant, window: &mut Window) {
        let open = self.shelf.open.as_ref();
        let screen = open.map(|open| open.screen.clone());
        let focus = open.map(|open| open.focus.clone());
        let tab = self.active_tab();
        let level = self.shelf.level.value(now);
        let glow = self.glow.value(now);
        if level == 0. && glow == 0. && self.shelf.under.is_empty() {
            self.shelf.light = Swap::default();
            return;
        }
        // whose light: the card in front, the picked game, or the open tab
        let sources = match (&screen, &focus) {
            (Some(Screen::Browse), Some(focus)) => {
                self.pile(&Screen::Browse, focus).sources.clone()
            }
            (Some(Screen::Pick(game)), _) => {
                Sources::of(self.data.row(game).map(|row| &**row).into_iter())
            }
            _ if is_collection_tab(&tab) => self.pile(&Screen::Browse, &tab).sources.clone(),
            _ => self.shelf.light.current.clone().unwrap_or_default(),
        };
        set_light(&mut self.shelf.light, sources, now);
        let light = draw_light(&self.shelf.light, LIGHT_FADE_MS, now, window);
        let page_scroll = if screen.is_none() || screen == Some(Screen::Consoles) {
            self.scroll_y()
        } else {
            0.
        };
        let under = std::mem::take(&mut self.shelf.under);
        let mut panels = Vec::new();
        for drawn in under.drawn(now) {
            let pose = drawn.pose.moved(0., -page_scroll);
            if pose.opacity > 0.
                && pose.on_screen(area.w, area.h)
                && let Picture::Panel(panel) = drawn.content
            {
                panels.push(self.draw_panel(drawn.key, panel, &pose, now, window));
            }
        }
        self.shelf.under = under;
        // a gradient has two stops: three take two of them
        let shades = |stops: Shade<3>, opacity: f32| {
            let part = |from: (f32, f32), to: (f32, f32)| {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px((area.h * from.0).round()))
                    .h(px((area.h * to.0).round() - (area.h * from.0).round()))
                    .bg(shade(DOWN, [(0., from.1), (1., to.1)]))
            };
            div()
                .absolute()
                .inset_0()
                .opacity(opacity)
                .child(part(stops[0], stops[1]))
                .child(part(stops[1], stops[2]))
        };
        self.shelf.backdrop = Some(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .bg(theme::background())
                .child(light)
                // darker behind the grid than behind the cards
                .child(shades(GRID_SHADE, 1. - level))
                .child(shades(CARDS_SHADE, level))
                .children(panels)
                .into_any_element(),
        );
    }

    /// What the consoles stand on: the page is dark behind them.
    pub(super) fn draw_dim(
        &mut self,
        area: &Area,
        screen: Option<&Screen>,
        now: Instant,
    ) -> Option<AnyElement> {
        let level = self.shelf.dim.value(now);
        if level == 0. {
            return None;
        }
        if screen == Some(&Screen::Consoles) {
            let focus = self.shelf.open.as_ref()?.focus.clone();
            let sources = self.pile(&Screen::Consoles, &focus).sources.clone();
            set_light(&mut self.shelf.dim_light, sources, now);
        }
        let shelf = &self.shelf;
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px(area.w))
                .h(px(area.h))
                .opacity(level)
                .bg(theme::background())
                .child(light_layers(&shelf.dim_light, DIM_LIGHT_FADE_MS, now))
                .child(div().absolute().inset_0().bg(shade(DOWN, DIM_SHADE)))
                .into_any_element(),
        )
    }
}

/// The page's black over art, from one level to the other.
fn shade(angle: f32, [from, to]: Shade<2>) -> gpui::Background {
    let stop = |(place, level)| gpui::linear_color_stop(fade(theme::background(), level), place);
    gpui::linear_gradient(angle, stop(from), stop(to))
}

fn cover_shadow() -> gpui::BoxShadow {
    let (drop, blur, level) = COVER_SHADOW;
    css_shadow(0., drop, blur, black(level))
}

/// The old light stays until the new one is made.
fn set_light(swap: &mut Swap<Sources>, sources: Sources, now: Instant) {
    let light = art::light(&sources);
    if swap.current.is_none() || light.ready().is_some() || light.is_failed() {
        swap.set(Some(sources), now);
    }
}

fn draw_light(swap: &Swap<Sources>, ms: f32, now: Instant, window: &mut Window) -> AnyElement {
    if swap.elapsed(now).is_some_and(|elapsed| elapsed < ms) {
        window.request_animation_frame();
    }
    light_layers(swap, ms, now)
}

/// The new light fades in over the old one.
fn light_layers(swap: &Swap<Sources>, ms: f32, now: Instant) -> AnyElement {
    let t = swap.elapsed(now).map_or(1., |e| (e / ms).clamp(0., 1.));
    let layer = |sources: &Sources, opacity: f32| {
        art::light(sources).image().map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .opacity(opacity)
                .object_fit(ObjectFit::Fill)
        })
    };
    div()
        .absolute()
        .inset_0()
        .children(
            swap.previous
                .as_ref()
                .filter(|_| t < 1.)
                .and_then(|old| layer(old, 1.)),
        )
        .children(
            swap.current
                .as_ref()
                .and_then(|new| layer(new, ease_in_out(t))),
        )
        .into_any_element()
}

fn cover_image(image: std::sync::Arc<RenderImage>) -> AnyElement {
    img(ImageSource::Render(image))
        .absolute()
        .inset_0()
        .size_full()
        .rounded(px(COVER_RADIUS))
        .object_fit(ObjectFit::Fill)
        .into_any_element()
}

/// An upright box at `pose`. The part of a pixel is in the transform, so a
/// slow end doesn't step from one pixel to the next.
fn boxed(pose: &Pose) -> gpui::Div {
    let (x, y) = (pose.x - pose.w / 2., pose.y - pose.h / 2.);
    let (left, top) = (x.round(), y.round());
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(pose.w))
        .h(px(pose.h))
        .opacity(pose.opacity)
        .when(left != x || top != y, |d| {
            d.transform(ElementTransform::translate(px(x - left), px(y - top)))
        })
}

/// A cover at `pose`: laid out at the grid's size, turned and scaled.
fn placed(
    pose: &Pose,
    geom: CardGeom,
    cover: gpui::Div,
    glyph: Option<&'static str>,
) -> AnyElement {
    let left = (pose.x - geom.cover_w / 2.).round();
    let top = (pose.y - geom.cover_h / 2.).round();
    let slot = Pose::at(left, top, geom.cover_w, geom.cover_h);
    cover
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(geom.cover_w))
        .h(px(geom.cover_h))
        .rounded(px(COVER_RADIUS))
        .opacity(pose.opacity)
        .transform(pose.transform_from(&slot))
        .children(glyph.map(|name| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon(name, (geom.cover_w * ICON_SCALE).round(), white(1.)))
        }))
        .into_any_element()
}

/// A picture covering `pose`'s box, its upper part kept, drifting.
fn cover_box(
    image: std::sync::Arc<RenderImage>,
    (w, h): (u32, u32),
    pose: &Pose,
    drift: Option<f32>,
) -> impl IntoElement {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    let scale = (pose.w / w).max(pose.h / h);
    let (w, h) = (w * scale, h * scale);
    img(ImageSource::Render(image))
        .absolute()
        .left(px((pose.w - w) / 2.))
        .top(px((pose.h - h) * art::HERO_CROP_Y))
        .w(px(w))
        .h(px(h))
        .object_fit(ObjectFit::Fill)
        .when_some(drift, |el, t| {
            el.transform(
                ElementTransform::translate(px(DRIFT_X * w * t), px(DRIFT_Y * h * t))
                    .then_scale(DRIFT_FROM + (DRIFT_TO - DRIFT_FROM) * t),
            )
        })
}
