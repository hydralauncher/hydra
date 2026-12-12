//! The menu surface (the "Crisp" design): the selects, `dropdown`,
//! `context_menu` and the pages' own menus draw the same box, rows and
//! motion from here, so every list menu in the app looks and moves alike.
//!
//! - The box: radius 10, a 4px inset, #121214 at 86% over a 10px backdrop
//!   blur, a 1px white 10% border and a `0 8px 24px` black 45% shadow.
//! - Rows: 32px, 10px sides, radius 6 (the box's radius minus its inset, so
//!   the corners nest), a 16px leading slot, 13px text. The highlight (the
//!   pointer's or the keys') is white 7%, with the text and icon going
//!   #f0f1f7; it jumps, without a transition.
//! - The leading slot holds the row's icon, or the check orb (a #f0f1f7
//!   circle with the check cut out) on a chosen row. Rows without icons keep
//!   the slot empty in a menu that marks a choice, so the labels stay in
//!   line. The trailing side only holds data (a count, a submenu chevron),
//!   so a choice never moves it.
//! - Checking swaps them with a scale: the orb grows from half size as it
//!   fades in (140ms) while the icon shrinks out (100ms); unchecking shrinks
//!   the orb out (90ms) and brings the icon back 40ms later. Every row keeps
//!   one weight; a chosen label only brightens to #f0f1f7 with the orb's
//!   timing.
//! - Danger rows: #f2667f text (5.6:1 on the box), #e11d48 at 16% behind a
//!   highlighted one. Disabled rows are at half opacity.
//! - Muted rows (a secondary action under a group, the library's "Reset
//!   custom order"): white 60% text and icon, at rest and highlighted (the
//!   highlight still shows behind them), and 40% opacity when disabled.
//! - Separators: 1px white 7%, 4px above and below, 10px in from the sides.
//! - Motion: opens over 140ms (cubic-bezier(.2, 0, 0, 1)) from 4px above,
//!   scale .98 and transparent, growing from its anchor (the trigger, the
//!   pointer, the parent row); closes over 90ms (cubic-bezier(.4, 0, 1, 1))
//!   to scale .98 and transparent.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    BoxShadow, Div, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Pixels, RenderImage, Rgba, SharedString, Stateful, Styled,
    div, millis, prelude::*, px, relative, svg,
};

use crate::assets::icon;
use crate::theme::{self, Tween, hex, rgba8, white};

pub const RADIUS: f32 = 10.0;
pub const INSET: f32 = 4.0;

const SCROLL_OVERFLOW_EPSILON: f32 = 0.5;

#[derive(Clone, Default)]
pub struct MenuScroll {
    scroll: gpui::ScrollHandle,
    thumb: crate::components::scroll_area::Thumb,
}

pub fn scroll_list<V: 'static>(
    id: impl Into<gpui::ElementId>,
    list: Stateful<Div>,
    handle: Option<&gpui::ScrollHandle>,
    window: &mut gpui::Window,
    cx: &mut gpui::Context<V>,
) -> Div {
    let mut state = window
        .use_keyed_state(id, cx, |_, _| MenuScroll::default())
        .read(cx)
        .clone();
    if let Some(handle) = handle {
        state.scroll = handle.clone();
    }
    state.render(list, true, cx.entity_id())
}

impl MenuScroll {
    pub fn is_dragging(&self) -> bool {
        self.thumb.is_dragging()
    }

    pub fn render(&self, list: Stateful<Div>, interactive: bool, view: gpui::EntityId) -> Div {
        use crate::components::scroll_area::{GUTTER, scrollbar_track};

        let scroll = self.scroll.clone();
        let thumb = self.thumb.clone();
        thumb.set_view(view);
        if let Some(offset) = thumb.take_pending() {
            scroll.set_offset(gpui::point(px(0.), px(-offset)));
        }
        let geometry = |scroll: &gpui::ScrollHandle| {
            let max = f32::from(scroll.max_offset().y).max(0.);
            let height = f32::from(scroll.bounds().size.height);
            let offset = (-f32::from(scroll.offset().y)).clamp(0., max);
            (height, offset, max)
        };
        let (height, offset, max) = geometry(&scroll);
        let overflow = height > 0. && max > SCROLL_OVERFLOW_EPSILON;
        div()
            .relative()
            .child(
                list.when(interactive, |list| list.overflow_y_scroll())
                    .when(!interactive, |list| list.overflow_hidden())
                    .track_scroll(&scroll)
                    .when(overflow, |list| list.pr(px(GUTTER))),
            )
            .child(
                gpui::canvas(
                    move |_, window, _| {
                        if geometry(&scroll) != (height, offset, max) {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(overflow && interactive, |wrapper| {
                wrapper.child(div().absolute().right_0().top_0().child(scrollbar_track(
                    height,
                    height + max,
                    offset,
                    max,
                    thumb,
                    ROW_RADIUS,
                )))
            })
    }
}
pub const ROW_HEIGHT: f32 = 32.0;
pub const ROW_RADIUS: f32 = RADIUS - INSET;
pub const ROW_PADDING: f32 = 10.0;
pub const ROW_GAP: f32 = 10.0;
pub const TEXT_SIZE: f32 = 13.0;
pub const ICON_SIZE: f32 = 16.0;
/// A separator's height (4px, the line, 4px).
pub const SEPARATOR_HEIGHT: f32 = 9.0;
/// Between a menu and its trigger.
pub const GAP: f32 = 6.0;
/// How far a menu stays inside the window.
pub const MARGIN: f32 = 10.0;
pub const MIN_WIDTH: f32 = 200.0;
pub const MAX_WIDTH: f32 = 360.0;
/// Past this the rows scroll.
pub const MAX_HEIGHT: f32 = 360.0;

pub const OPEN_MS: f32 = 140.0;
pub const CLOSE_MS: f32 = 90.0;
/// The check orb swap: the row's icon leaves a little faster than the orb
/// arrives, and comes back this long after the orb starts leaving.
const ICON_OUT_MS: u64 = 100;
const ICON_RETURN_DELAY_MS: u64 = 40;
/// The size the orb and the icon grow from and shrink to (a scale of .5).
const SWAP_SIZE: f32 = ICON_SIZE / 2.0;
const RISE: f32 = 4.0;
const SCALE: f32 = 0.98;
const BLUR: f32 = 10.0;

pub fn fill() -> Rgba {
    rgba8(18, 18, 20, 0.86)
}

pub fn highlight() -> Rgba {
    white(0.07)
}

pub fn separator_color() -> Rgba {
    white(0.07)
}

pub fn danger() -> Rgba {
    hex(0xf2667f)
}

fn danger_highlight() -> Rgba {
    rgba8(225, 29, 72, 0.16)
}

fn danger_lit() -> Rgba {
    hex(0xff8a9e)
}

/// A muted row's text and icon, at rest and highlighted.
fn muted_fg() -> Rgba {
    white(0.6)
}

/// A disabled muted row's opacity.
const MUTED_DISABLED_OPACITY: f32 = 0.4;

pub fn ease_open(t: f32) -> f32 {
    theme::cubic_bezier(0.2, 0.0, 0.0, 1.0, t)
}

pub fn ease_close(t: f32) -> f32 {
    theme::cubic_bezier(0.4, 0.0, 1.0, 1.0, t)
}

/// A menu's progress: 0 to 1 while it opens, back to 0 while it closes.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    shown: Tween,
    closing: bool,
}

impl Motion {
    /// A menu opening now.
    pub fn opening(now: Instant) -> Self {
        let mut shown = Tween::new(0.0, OPEN_MS, ease_open);
        shown.set(1.0, now);
        Self {
            shown,
            closing: false,
        }
    }

    /// A menu already open, without the motion (reduced motion).
    pub fn shown() -> Self {
        Self {
            shown: Tween::new(1.0, OPEN_MS, ease_open),
            closing: false,
        }
    }

    /// A menu that isn't showing.
    pub fn closed() -> Self {
        Self {
            shown: Tween::new(0.0, CLOSE_MS, ease_close),
            closing: true,
        }
    }

    /// Starts the close from wherever the open got to (once).
    pub fn close(&mut self, now: Instant) {
        if self.closing {
            return;
        }
        let from = self.shown.value(now);
        self.shown = Tween::new(from, CLOSE_MS, ease_close);
        self.shown.set(0.0, now);
        self.closing = true;
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.shown.value(now)
    }

    /// Still moving: draw another frame.
    pub fn running(&self, now: Instant) -> bool {
        self.shown.running(now)
    }

    pub fn closing(&self) -> bool {
        self.closing
    }

    /// Closed and faded out: drop the menu.
    pub fn finished(&self, now: Instant) -> bool {
        self.closing && !self.shown.running(now)
    }
}

/// Where a menu grows from, as fractions of its own box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub x: f32,
    pub y: f32,
}

impl Origin {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        }
    }
}

/// How a menu lines up with its trigger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Start,
    End,
}

/// A menu's place in the window and the point it grows from.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub origin: Origin,
}

/// A menu of `w` × `h` under its trigger `anchor` (above it when it only
/// fits there), `GAP` away, lined up per `align` and kept `MARGIN` inside a
/// `vw` × `vh` window. It grows from the trigger's side, at the trigger's
/// middle.
pub fn below_trigger(
    anchor: gpui::Bounds<Pixels>,
    w: f32,
    h: f32,
    align: Align,
    vw: f32,
    vh: f32,
) -> Placement {
    let (ax, ay, aw, ah) = (
        f32::from(anchor.origin.x),
        f32::from(anchor.origin.y),
        f32::from(anchor.size.width),
        f32::from(anchor.size.height),
    );
    let x = match align {
        Align::Start => ax,
        Align::End => ax + aw - w,
    }
    .clamp(MARGIN, (vw - w - MARGIN).max(MARGIN));
    let fits_below = ay + ah + GAP + h <= vh - MARGIN;
    let fits_above = ay - GAP - h >= MARGIN;
    let below = fits_below || !fits_above;
    let y = if below { ay + ah + GAP } else { ay - GAP - h };
    Placement {
        x,
        y,
        origin: Origin::new(
            (ax + aw / 2.0 - x) / w.max(1.0),
            if below { 0.0 } else { 1.0 },
        ),
    }
}

/// A menu of `w` × `h` with its corner at the pointer `(px, py)`, flipped
/// left or up when it would leave the `vw` × `vh` window. It grows from the
/// pointer.
pub fn at_pointer(px: f32, py: f32, w: f32, h: f32, vw: f32, vh: f32) -> Placement {
    let x = if px + w > vw - MARGIN {
        (px - w).max(MARGIN)
    } else {
        px
    };
    let y = if py + h > vh - MARGIN {
        (py - h).max(MARGIN)
    } else {
        py
    };
    Placement {
        x,
        y,
        origin: Origin::new((px - x) / w.max(1.0), (py - y) / h.max(1.0)),
    }
}

/// A menu's theme slots: store themes style the same box as the dropdown
/// (`dropdown-menu__*`), the context menu (`context-menu__*`) or the
/// sidebar profile's menu (`sidebar-profile__dropdown*`).
#[derive(Clone, Copy)]
pub struct Slots {
    pub menu: &'static str,
    pub item: &'static str,
    pub item_danger: &'static str,
    /// The row's leading icon (`None`: tinted with the row's text).
    pub icon: Option<&'static str>,
    pub separator: &'static str,
}

impl Slots {
    pub const DROPDOWN: Slots = Slots {
        menu: crate::custom_theme::slot::DROPDOWN,
        item: crate::custom_theme::slot::DROPDOWN_ITEM,
        item_danger: crate::custom_theme::slot::DROPDOWN_ITEM_DANGER,
        icon: Some(crate::custom_theme::slot::DROPDOWN_ITEM_ICON),
        separator: crate::custom_theme::slot::DROPDOWN_SEPARATOR,
    };
    pub const CONTEXT_MENU: Slots = Slots {
        menu: crate::custom_theme::slot::CONTEXT_MENU,
        item: crate::custom_theme::slot::CONTEXT_MENU_ITEM,
        item_danger: crate::custom_theme::slot::CONTEXT_MENU_ITEM_DANGER,
        icon: Some(crate::custom_theme::slot::CONTEXT_MENU_ITEM_ICON),
        separator: crate::custom_theme::slot::CONTEXT_MENU_SEPARATOR,
    };
    pub const PROFILE_MENU: Slots = Slots {
        menu: crate::custom_theme::slot::PROFILE_MENU,
        item: crate::custom_theme::slot::PROFILE_MENU_ITEM,
        item_danger: crate::custom_theme::slot::PROFILE_MENU_ITEM_DANGER,
        icon: None,
        separator: crate::custom_theme::slot::PROFILE_MENU_SEPARATOR,
    };
}

/// The menu box at progress `t` (0 to 1; pass 0 until the menu is measured
/// so its first frame stays hidden). Position it, size it and add the rows.
pub fn surface(
    id: impl Into<gpui::ElementId>,
    t: f32,
    closing: bool,
    origin: Origin,
) -> Stateful<Div> {
    surface_in(Slots::DROPDOWN, id, t, closing, origin)
}

/// `surface` with `slots`' menu style.
pub fn surface_in(
    slots: Slots,
    id: impl Into<gpui::ElementId>,
    t: f32,
    closing: bool,
    origin: Origin,
) -> Stateful<Div> {
    let scale = SCALE + (1.0 - SCALE) * t;
    // it drops in while opening and only shrinks while closing
    let rise = if closing { 0.0 } else { -RISE * (1.0 - t) };
    div()
        .id(id)
        .flex()
        .flex_col()
        .p(px(INSET))
        .rounded(px(RADIUS))
        .bg(fill())
        .backdrop_blur(px(BLUR))
        .border_1()
        .border_color(white(0.10))
        .shadow(vec![
            BoxShadow::new(px(0.), px(8.), theme::black(0.45)).blur_radius(px(24.)),
        ])
        // div.dropdown-menu__content (or the menu's own)
        .relative()
        .map(|d| crate::custom_theme::apply::surface(d, slots.menu, RADIUS))
        .text_size(px(TEXT_SIZE))
        .when(t < 0.999, |d| {
            d.opacity(t.max(0.0)).transform(
                ElementTransform::translate(px(0.), px(rise))
                    .then_scale(scale)
                    .origin(relative(origin.x), relative(origin.y)),
            )
        })
}

/// What a row shows before its label.
#[derive(Clone, Default)]
pub enum Lead {
    /// Nothing: a menu without icons or choices.
    #[default]
    None,
    /// An empty slot, in line with the check of a chosen row.
    Blank,
    /// An icon tinted with the row's text.
    Icon(&'static str),
    /// An icon in its own colors.
    ColorIcon(&'static str),
    /// A picture (a user's avatar).
    Image(Arc<RenderImage>),
}

/// What a row shows after its label.
#[derive(Clone, Default)]
pub enum Trail {
    #[default]
    None,
    /// A count (games in a collection, achievements in a filter).
    Count(SharedString),
    /// The row opens a submenu.
    Chevron,
}

/// One row of a menu.
#[derive(Clone, Default)]
pub struct Row {
    pub label: SharedString,
    pub lead: Lead,
    pub trail: Trail,
    /// The pointer's or the keys' highlight, or the parent of the open
    /// submenu.
    pub highlighted: bool,
    /// A row of a menu that marks a choice: its leading slot holds the
    /// check orb too (`checked` shows it).
    pub choice: bool,
    pub checked: bool,
    pub danger: bool,
    pub disabled: bool,
    /// A secondary row: dimmer text that the highlight doesn't brighten.
    pub muted: bool,
}

impl Row {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            ..Default::default()
        }
    }

    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = lead;
        self
    }

    pub fn icon(self, name: &'static str) -> Self {
        self.lead(Lead::Icon(name))
    }

    pub fn trail(mut self, trail: Trail) -> Self {
        self.trail = trail;
        self
    }

    /// A row of a menu that marks a choice: the check orb takes the
    /// leading slot when chosen, over its icon (or an empty slot).
    pub fn checked(mut self, checked: bool) -> Self {
        self.choice = true;
        self.checked = checked;
        if matches!(self.lead, Lead::None) {
            self.lead = Lead::Blank;
        }
        self
    }

    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A secondary row (`--muted`): white 60% at rest and highlighted, 40%
    /// opacity when disabled.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }
}

/// A row; `key` is its element id and hover group (unique in the window).
/// Add its handlers (skip them while the menu fades out). The pointer
/// highlights it at once through `hover`; menus that track a highlight for
/// the keys set `highlighted` too.
pub fn row(key: impl Into<SharedString>, r: Row) -> Stateful<Div> {
    row_in(Slots::DROPDOWN, key, r)
}

/// `row` with `slots`' item style (`--danger` for a danger row).
pub fn row_in(slots: Slots, key: impl Into<SharedString>, r: Row) -> Stateful<Div> {
    let key: SharedString = key.into();
    let item_slot = if r.danger {
        slots.item_danger
    } else {
        slots.item
    };
    let enabled = !r.disabled;
    let (rest_fg, rest_icon, lit_fg, lit_bg) = if r.danger {
        (danger(), danger(), danger_lit(), danger_highlight())
    } else if r.muted {
        (muted_fg(), muted_fg(), muted_fg(), highlight())
    } else {
        (
            hex(if r.checked { theme::MUTED } else { theme::BODY }),
            hex(theme::SUBTLE),
            hex(theme::MUTED),
            highlight(),
        )
    };
    let lit = r.highlighted && enabled;
    let (fg, icon_fg) = if lit {
        (lit_fg, lit_fg)
    } else {
        (rest_fg, rest_icon)
    };
    // the theme's item color for the label, its icon color for the glyph
    let fg = crate::custom_theme::apply::text_color(item_slot)
        .filter(|_| !lit)
        .unwrap_or(fg);
    let icon_fg = slots
        .icon
        .and_then(crate::custom_theme::apply::icon_color)
        .or_else(|| crate::custom_theme::apply::icon_color(item_slot))
        .filter(|_| !lit)
        .unwrap_or(icon_fg);
    let group = key.clone();
    let lead = if r.choice {
        Some(choice_slot(
            &key, r.checked, r.lead, icon_fg, lit_fg, enabled,
        ))
    } else if matches!(r.lead, Lead::None) {
        None
    } else {
        // an icon, or an empty slot keeping the label in line
        Some(
            div()
                .size(px(ICON_SIZE))
                .flex_none()
                .children(lead_icon(&key, r.lead, icon_fg, lit_fg, enabled))
                .into_any_element(),
        )
    };
    let trail: Option<gpui::AnyElement> = match r.trail {
        Trail::None => None,
        Trail::Count(count) => Some(
            div()
                .id(SharedString::from(format!("{key}-count")))
                .flex_none()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(if lit { lit_fg } else { hex(theme::SUBTLE) })
                .when(enabled, |s| {
                    s.group_hover(group.clone(), move |s| s.text_color(lit_fg))
                })
                .child(count)
                .into_any_element(),
        ),
        Trail::Chevron => Some(
            svg()
                .path(icon("chevron-right-12"))
                .id(SharedString::from(format!("{key}-chevron")))
                .size(px(12.))
                .flex_none()
                .text_color(icon_fg)
                .when(enabled, |s| {
                    s.group_hover(group.clone(), move |s| s.text_color(lit_fg))
                })
                .into_any_element(),
        ),
    };
    div()
        .id(key.clone())
        .group(group)
        .flex_none()
        .h(px(ROW_HEIGHT))
        .px(px(ROW_PADDING))
        .rounded(px(ROW_RADIUS))
        .flex()
        .items_center()
        .gap(px(ROW_GAP))
        .whitespace_nowrap()
        .text_size(px(TEXT_SIZE))
        // div.dropdown-menu__item (or the menu's own)
        .relative()
        .map(|d| {
            crate::custom_theme::apply::boxed(
                crate::custom_theme::apply::surface(d, item_slot, ROW_RADIUS),
                item_slot,
                crate::custom_theme::apply::BoxProps::ROW,
            )
        })
        .map(|d| crate::custom_theme::apply::transitions(d, item_slot))
        // the keys' highlight looks like the pointer's
        .when(lit, |d| {
            crate::custom_theme::apply::hovered(d.bg(lit_bg), item_slot)
        })
        .when(r.disabled, |d| {
            d.opacity(if r.muted {
                MUTED_DISABLED_OPACITY
            } else {
                theme::DISABLED_OPACITY
            })
        })
        .when(enabled, |d| {
            d.cursor_pointer()
                .hover(move |s| crate::custom_theme::apply::hover(s.bg(lit_bg), item_slot))
        })
        .children(lead)
        .child(
            // one weight for every row: a chosen label only brightens, with
            // the orb's timing
            div()
                .id(SharedString::from(format!("{key}-label")))
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(fg)
                .when(enabled, |s| {
                    s.group_hover(key.clone(), move |s| s.text_color(lit_fg))
                })
                .when(r.choice, |s| {
                    let motion = swap_motion(r.checked, false);
                    s.transitions(move |t| t.text_color(motion))
                })
                .child(r.label),
        )
        .children(trail)
}

/// The leading slot's picture: an icon tinted like the row's text, an icon
/// in its own colors or a picture, filling the slot.
fn lead_icon(
    key: &SharedString,
    lead: Lead,
    icon_fg: Rgba,
    lit_fg: Rgba,
    enabled: bool,
) -> Option<gpui::AnyElement> {
    let group = key.clone();
    match lead {
        Lead::None | Lead::Blank => None,
        Lead::Icon(name) => Some(
            svg()
                .path(icon(name))
                .id(SharedString::from(format!("{key}-icon")))
                .size_full()
                .text_color(icon_fg)
                .when(enabled, |s| {
                    s.group_hover(group, move |s| s.text_color(lit_fg))
                })
                .into_any_element(),
        ),
        Lead::ColorIcon(name) => Some(gpui::img(icon(name)).size_full().into_any_element()),
        Lead::Image(image) => Some(
            gpui::img(image)
                .size_full()
                .rounded(px(4.))
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element(),
        ),
    }
}

/// The scale + swap's timing: in over `OPEN_MS` with the open easing, out
/// over `CLOSE_MS` with the close one. The row's own icon (`icon`) leaves a
/// little faster and comes back 40ms after the orb starts leaving.
fn swap_motion(checked: bool, icon: bool) -> gpui::Motion {
    match (checked, icon) {
        (true, false) => millis(OPEN_MS as u64).with_easing(ease_open),
        (false, false) => millis(CLOSE_MS as u64).with_easing(ease_close),
        (true, true) => millis(ICON_OUT_MS).with_easing(ease_close),
        (false, true) => millis(OPEN_MS as u64)
            .with_easing(ease_open)
            .with_delay(millis(ICON_RETURN_DELAY_MS)),
    }
}

/// A choice row's leading slot: its icon (or nothing) with the check orb
/// over it. Checking swaps them with a scale from the slot's middle: the
/// orb grows from half size as it fades in while the icon shrinks out, and
/// back when unchecked. Both stay drawn, so their transitions carry the
/// motion (a menu that opens shows them at rest).
fn choice_slot(
    key: &SharedString,
    checked: bool,
    lead: Lead,
    icon_fg: Rgba,
    lit_fg: Rgba,
    enabled: bool,
) -> gpui::AnyElement {
    let layer = || {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
    };
    let icon = lead_icon(key, lead, icon_fg, lit_fg, enabled).map(|inner| {
        let motion = swap_motion(checked, true);
        layer().child(
            div()
                .id(SharedString::from(format!("{key}-lead")))
                .size(px(if checked { SWAP_SIZE } else { ICON_SIZE }))
                .opacity(if checked { 0.0 } else { 1.0 })
                .transitions(move |t| t.size(motion.clone()).opacity(motion))
                .child(inner),
        )
    });
    let motion = swap_motion(checked, false);
    let orb = layer().child(
        svg()
            .path(crate::assets::icon("check-circle-fill"))
            .id(SharedString::from(format!("{key}-orb")))
            .size(px(if checked { ICON_SIZE } else { SWAP_SIZE }))
            .opacity(if checked { 1.0 } else { 0.0 })
            .text_color(hex(theme::MUTED))
            .transitions(move |t| t.size(motion.clone()).opacity(motion)),
    );
    div()
        .relative()
        .size(px(ICON_SIZE))
        .flex_none()
        .children(icon)
        .child(orb)
        .into_any_element()
}

/// A line between groups of rows.
pub fn separator() -> Div {
    separator_in(Slots::DROPDOWN)
}

/// `separator` with `slots`' separator style.
pub fn separator_in(slots: Slots) -> Div {
    div()
        .flex_none()
        .h(px(SEPARATOR_HEIGHT))
        .py(px(4.))
        .px(px(ROW_PADDING))
        .child(
            div()
                .h(px(1.))
                .bg(separator_color())
                // div.dropdown-menu__separator (or the menu's own)
                .map(|d| crate::custom_theme::apply::base(d, slots.separator)),
        )
}

/// A group's heading (Sort by, Collections): 12px semibold #8e919b, in line
/// with the rows' text when they have no leading slot.
pub fn section_label(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .px(px(ROW_PADDING))
        .pt(px(8.))
        .pb(px(4.))
        .text_size(px(theme::SMALL_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(px(16.))
        .text_color(hex(theme::SUBTLE))
        // div.dropdown-menu__title-bar
        .map(|d| crate::custom_theme::apply::text(d, crate::custom_theme::slot::DROPDOWN_TITLE_BAR))
        .child(text.into())
}

/// Laid over a menu that fades out: its rows take no more hovers or clicks.
pub fn fading_cover() -> Div {
    div().absolute().inset_0().occlude()
}
