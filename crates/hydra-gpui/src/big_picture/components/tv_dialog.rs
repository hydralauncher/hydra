//! A dialog read from a sofa: large text, a white button under the focus,
//! and the controller's buttons spelled out next to the actions. The page
//! says which button each direction reaches ([`Rows`]).

use gpui::{
    AnyElement, ElementTransform, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::modal::{Modal, ModalMotion, ModalStyle};
use super::{exact, icon, outline_around_border, toast};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, region_probe},
};
use crate::big_picture::theme::{self, rgba8, white};

/// The dialog's sizes: a TV's, or a handheld's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub title: f32,
    pub body: f32,
    pub small: f32,
    pub button: f32,
    pub pad: f32,
    pub gap: f32,
    pub icon: f32,
    pub width: f32,
    pub toast: f32,
    pub toast_title: f32,
}

const TV: Sizes = Sizes {
    title: 32.,
    body: 24.,
    small: 20.,
    button: 64.,
    pad: 36.,
    gap: 24.,
    icon: 30.,
    width: 1152.,
    toast: 768.,
    toast_title: 24.,
};
const HANDHELD: Sizes = Sizes {
    title: 24.,
    body: 18.,
    small: 16.,
    button: 52.,
    pad: 24.,
    gap: 16.,
    icon: 24.,
    width: 920.,
    toast: 560.,
    toast_title: 18.,
};
/// Windows from this width on get the TV's sizes.
const TV_FROM: f32 = 1600.;
/// The room left beside a dialog in a narrow window.
const WINDOW_MARGIN: f32 = 32.;
/// One turn of a loading button's spinner.
const SPIN_MS: f64 = 1000.;

impl Sizes {
    pub fn of(window: &Window) -> Self {
        Self::for_width(f32::from(window.viewport_size().width))
    }

    /// Whether this window gets the TV's sizes.
    pub fn is_tv(window: &Window) -> bool {
        f32::from(window.viewport_size().width) >= TV_FROM
    }

    /// These are a TV's sizes.
    pub fn is_large(&self) -> bool {
        self.button >= TV.button
    }

    /// A game's picture in a dialog or a toast.
    pub fn picture(&self) -> f32 {
        self.button * 1.25
    }

    fn for_width(viewport: f32) -> Self {
        let mut sizes = if viewport >= TV_FROM { TV } else { HANDHELD };
        sizes.width = sizes.width.min(viewport - WINDOW_MARGIN);
        sizes
    }
}

/// The dialog's buttons as the directions reach them. Left and right stay
/// in the row; up lands on the last button of the row above (the one right
/// over a footer's button), down on the first of the row below.
pub struct Rows {
    rows: Vec<Vec<String>>,
    /// Up and down stay in the column ([`Rows::columns`]).
    columns: bool,
    /// Where the outermost buttons lead ([`Rows::edge`]).
    edges: Vec<(FocusDirection, Option<FocusOverrideTarget>)>,
}

impl Rows {
    pub fn new<S: Into<String>>(rows: impl IntoIterator<Item = Vec<S>>) -> Self {
        Rows {
            rows: rows
                .into_iter()
                .map(|row| row.into_iter().map(Into::into).collect::<Vec<_>>())
                .filter(|row| !row.is_empty())
                .collect(),
            columns: false,
            edges: Vec::new(),
        }
    }

    /// Where `direction` leads from a button with none on that side: `target`,
    /// or (None) what the page around the buttons says. The focus stays
    /// without this.
    pub fn edge(mut self, direction: FocusDirection, target: Option<FocusOverrideTarget>) -> Self {
        self.edges.push((direction, target));
        self
    }

    /// Up and down keep the column, or take the last button of a shorter
    /// row: a grid of cards.
    pub fn columns(mut self) -> Self {
        self.columns = true;
        self
    }

    fn neighbour<'a>(&'a self, id: &str, direction: FocusDirection) -> Option<&'a str> {
        let (row, column) = self
            .rows
            .iter()
            .enumerate()
            .find_map(|(r, row)| Some((r, row.iter().position(|b| b == id)?)))?;
        let in_column = |row: &'a Vec<String>| row.get(column.min(row.len() - 1));
        let found = match direction {
            FocusDirection::Left => self.rows[row].get(column.checked_sub(1)?),
            FocusDirection::Right => self.rows[row].get(column + 1),
            FocusDirection::Up | FocusDirection::Down => {
                let up = direction == FocusDirection::Up;
                let next = if up { row.checked_sub(1)? } else { row + 1 };
                let next = self.rows.get(next)?;
                match (self.columns, up) {
                    (true, _) => in_column(next),
                    (false, true) => next.last(),
                    (false, false) => next.first(),
                }
            }
        };
        found.map(String::as_str)
    }

    pub fn overrides(&self, id: &str) -> FocusOverrides {
        [
            FocusDirection::Up,
            FocusDirection::Down,
            FocusDirection::Left,
            FocusDirection::Right,
        ]
        .into_iter()
        .fold(FocusOverrides::new(), |overrides, direction| {
            let edge = || self.edges.iter().find(|(at, _)| *at == direction);
            let target = match (self.neighbour(id, direction), edge()) {
                (Some(target), _) => FocusOverrideTarget::item(target),
                (None, Some((_, Some(target)))) => target.clone(),
                (None, Some((_, None))) => return overrides,
                (None, None) => FocusOverrideTarget::Block,
            };
            overrides.with(direction, target)
        })
    }
}

/// What a checkbox shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Off,
    /// Some of what it stands for is ticked.
    Part,
    On,
}

impl Tick {
    /// The tick of `total` things of which `ticked` are.
    pub fn of(ticked: usize, total: usize) -> Self {
        match ticked {
            0 => Tick::Off,
            _ if ticked >= total => Tick::On,
            _ => Tick::Part,
        }
    }
}

impl From<bool> for Tick {
    fn from(ticked: bool) -> Self {
        if ticked { Tick::On } else { Tick::Off }
    }
}

const TICK_BOX_RADIUS: f32 = 6.;
/// The mark's and the dash's share of the box.
const TICK_SIZE: f32 = 0.6;
const DASH_WIDTH: f32 = 0.5;
const DASH_HEIGHT: f32 = 3.;
/// A radio's dot, of its circle.
const RADIO_DOT: f32 = 0.5;
/// A mark that a press doesn't change.
const LOCKED_OPACITY: f32 = 0.5;

/// A checkbox of `size`: filled white with a dark mark, and the other way
/// round on the white row that has the focus.
pub fn tick_box(tick: Tick, size: f32, focused: bool) -> gpui::Div {
    let (fill, mark) = if focused {
        (theme::background(), white(1.))
    } else {
        (white(1.), theme::background())
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(TICK_BOX_RADIUS))
        .border_2()
        .border_color(if tick == Tick::Off && !focused {
            theme::text()
        } else {
            fill
        })
        .bg(if tick == Tick::Off {
            theme::with_alpha(fill, 0.)
        } else {
            fill
        })
        .children(match tick {
            Tick::Off => None,
            Tick::Part => Some(
                div()
                    .w(px((size * DASH_WIDTH).round()))
                    .h(px(DASH_HEIGHT))
                    .rounded_full()
                    .bg(mark)
                    .into_any_element(),
            ),
            Tick::On => {
                Some(icon("check-bold", (size * TICK_SIZE).round(), mark).into_any_element())
            }
        })
}

/// Between a row's icon and its text, of the gap, and the space above and
/// below its two lines (less when they are never wrapped).
const ROW_GAP: f32 = 2. / 3.;
const ROW_PAD: f32 = 14.;
const COMPACT_ROW_PAD: f32 = 9.;

/// One of the dialog's buttons.
pub struct TvButton {
    id: String,
    label: SharedString,
    /// A second line under the label: the button is then a row of a list.
    detail: Option<SharedString>,
    row: bool,
    icon: Option<&'static str>,
    /// An icon at the row's end.
    trailing: Option<&'static str>,
    checked: Option<Tick>,
    /// The mark is a radio's circle.
    radio: bool,
    /// The mark is dimmed: a press doesn't change it.
    locked: bool,
    /// The label is a path: one line, cut at its start.
    path: bool,
    /// The lines of a [`TvButton::row`] are cut at their end, not wrapped.
    cut: bool,
    disabled: bool,
    loading: bool,
    steal_focus: bool,
    full_width: bool,
    /// Where the directions lead, when not to the dialog's [`Rows`].
    overrides: Option<FocusOverrides>,
    on_click: Option<Handler>,
}

impl TvButton {
    pub fn new(id: impl Into<String>, label: impl Into<SharedString>) -> Self {
        TvButton {
            id: id.into(),
            label: label.into(),
            detail: None,
            row: false,
            icon: None,
            trailing: None,
            checked: None,
            radio: false,
            locked: false,
            path: false,
            cut: false,
            disabled: false,
            loading: false,
            steal_focus: false,
            full_width: false,
            overrides: None,
            on_click: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    /// A row of a list: its label left, bold over `detail`.
    pub fn row(mut self, detail: Option<SharedString>) -> Self {
        self.row = true;
        self.detail = detail;
        self
    }

    /// A row with a checkbox before its label.
    pub fn checkbox(mut self, checked: impl Into<Tick>) -> Self {
        self.row = true;
        self.checked = Some(checked.into());
        self
    }

    /// One of a list of choices, with a circle before its label.
    pub fn radio(mut self, checked: bool) -> Self {
        self.radio = true;
        self.checkbox(checked)
    }

    /// The second line of a [`TvButton::checkbox`] or [`TvButton::radio`].
    pub fn detail(mut self, detail: Option<SharedString>) -> Self {
        self.detail = detail;
        self
    }

    /// Dims the mark: a press explains why it can't change.
    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    /// A folder's row: its path, cut at the start when it is too long.
    pub fn path(mut self) -> Self {
        self.path = true;
        self
    }

    /// A row whose lines are cut at their end when they are too long.
    pub fn cut(mut self) -> Self {
        self.cut = true;
        self
    }

    pub fn trailing_icon(mut self, name: &'static str) -> Self {
        self.trailing = Some(name);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A spinner, and presses do nothing. The button keeps the focus.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Takes the focus when it appears in an open dialog.
    pub fn steal_focus(mut self) -> Self {
        self.steal_focus = true;
        self
    }

    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn overrides(mut self, overrides: FocusOverrides) -> Self {
        self.overrides = Some(overrides);
        self
    }

    pub fn on_click(mut self, handler: Handler) -> Self {
        self.on_click = Some(handler);
        self
    }

    pub fn render(self, sizes: &Sizes, rows: &Rows, window: &mut Window) -> AnyElement {
        const RADIUS: f32 = 6.;
        let focused = nav::is_focus_visible(&self.id);
        let (background, color, border) = if focused {
            (white(1.), theme::background(), white(1.))
        } else {
            (theme::secondary(), theme::text(), white(0.1))
        };
        let glyph = if self.loading {
            Some(spinner(sizes.icon, color, window))
        } else if let Some(checked) = self.checked {
            let mark = if self.radio {
                let dot = (sizes.icon * RADIO_DOT).round();
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(sizes.icon))
                    .border_2()
                    .border_color(color)
                    .rounded_full()
                    .when(checked == Tick::On, |d| {
                        d.child(div().size(px(dot)).rounded_full().bg(color))
                    })
            } else {
                tick_box(checked, sizes.icon, focused)
            };
            Some(mark.when(self.locked, |d| d.opacity(LOCKED_OPACITY)))
        } else {
            self.icon
                .map(|name| div().flex_none().child(icon(name, sizes.icon, color)))
        };
        // a list row with a second line under its label
        let lines = self.row && (self.checked.is_none() || self.detail.is_some());
        let compact = self.path || self.cut;
        let one_line = |d: gpui::Div| d.w_full().min_w_0().overflow_hidden().whitespace_nowrap();
        let label = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(self.trailing.is_some() || compact, |d| d.flex_1())
            .gap(px(4.))
            .child(
                div()
                    .line_height(px(sizes.body * 1.3))
                    .when(lines, |d| d.font_weight(FontWeight::BOLD))
                    .when(!self.row, |d| d.whitespace_nowrap())
                    .when(self.path, |d| one_line(d).text_ellipsis_start())
                    .when(self.cut, |d| one_line(d).text_ellipsis())
                    .child(self.label.clone()),
            )
            .children(self.detail.map(|detail| {
                div()
                    .text_size(px(sizes.small))
                    .line_height(px(sizes.small * 1.3))
                    .text_color(if focused {
                        rgba8(61, 61, 61, 1.)
                    } else {
                        theme::text_secondary()
                    })
                    .when(self.cut, |d| one_line(d).text_ellipsis())
                    .child(detail)
            }));
        let pressable = !self.disabled && !self.loading;
        let el = div()
            .id(SharedString::from(self.id.clone()))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .map(|d| {
                if self.row {
                    d.w_full()
                        .gap(px(sizes.gap * if lines && !compact { 1. } else { ROW_GAP }))
                        .when(lines, |d| {
                            d.py(px(if compact { COMPACT_ROW_PAD } else { ROW_PAD }))
                        })
                } else {
                    d.justify_center().gap(px(sizes.gap * 2. / 3.))
                }
            })
            .when(self.full_width, |d| d.w_full())
            .min_h(px(sizes.button))
            .px(px(sizes.gap))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(color)
            .text_size(px(sizes.body))
            .when(self.disabled, |d| d.opacity(0.5))
            .when(nav::pointer_events() && pressable, |d| {
                d.cursor_pointer()
                    .when(!focused, |d| d.hover(|s| s.bg(theme::secondary_hover())))
            })
            .children(glyph)
            .child(label)
            .children(
                self.trailing
                    .map(|name| div().flex_none().child(icon(name, sizes.icon, color))),
            )
            .when(focused, |d| {
                d.child(outline_around_border(3., 4., RADIUS, 1., white(1.)))
            });
        let mut item = FocusItem::new(self.id.clone())
            .label(self.label.to_string())
            .navigation_state(if self.disabled {
                hydra_bp_nav::NavigationNodeState::Disabled
            } else {
                hydra_bp_nav::NavigationNodeState::Active
            })
            .steal_focus_on_appear(self.steal_focus)
            .navigation_overrides(self.overrides.unwrap_or_else(|| rows.overrides(&self.id)));
        if let Some(click) = self.on_click.filter(|_| pressable) {
            item = item.on_click(click);
        }
        item.wrap(el).into_any_element()
    }
}

/// The mark of something that runs, turning.
pub fn spinner(size: f32, color: Rgba, window: &mut Window) -> gpui::Div {
    window.request_animation_frame();
    let turn = (crate::big_picture::motion::clock_ms() / SPIN_MS).fract() as f32;
    div()
        .flex_none()
        .size(px(size))
        .transform(ElementTransform::rotate_degrees(turn * 360.))
        .child(icon("spinner", size, color))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Warning,
    Error,
}

/// A boxed line: what stopped the game, or what went wrong.
pub fn notice(tone: Tone, text: impl Into<SharedString>, sizes: &Sizes) -> AnyElement {
    let (color, border, background) = match tone {
        Tone::Warning => (
            rgba8(255, 212, 59, 1.),
            rgba8(255, 212, 59, 0.45),
            rgba8(255, 184, 0, 0.12),
        ),
        Tone::Error => (
            rgba8(255, 141, 153, 1.),
            rgba8(255, 107, 122, 0.35),
            white(0.06),
        ),
    };
    boxed("warning-circle-fill", text.into(), color, sizes)
        .border_color(border)
        .bg(background)
        .into_any_element()
}

/// A boxed line that only informs.
pub fn summary(glyph: &'static str, text: impl Into<SharedString>, sizes: &Sizes) -> AnyElement {
    boxed(glyph, text.into(), theme::text(), sizes)
        .border_color(white(0.12))
        .bg(theme::secondary())
        .into_any_element()
}

fn boxed(glyph: &'static str, text: SharedString, color: Rgba, sizes: &Sizes) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(sizes.gap * 2. / 3.))
        .py(px(sizes.gap * 2. / 3.))
        .px(px(sizes.gap))
        .rounded(px(12.))
        .border_1()
        .text_color(color)
        .text_size(px(sizes.body))
        .line_height(px(sizes.body * 1.35))
        .child(icon(glyph, sizes.icon, color))
        .child(div().min_w_0().child(text))
}

/// The dialog's plain text.
pub fn paragraph(text: impl Into<SharedString>, sizes: &Sizes) -> AnyElement {
    div()
        .text_size(px(sizes.body))
        .line_height(px(sizes.body * 1.45))
        .child(text.into())
        .into_any_element()
}

/// The room the focus outline needs around a [`scrolled`] list.
pub const OUTLINE: f32 = 8.;

/// `content` in a box that scrolls with the focus, at least `min_height`
/// tall. It keeps the outline of the first and last items visible.
pub fn scrolled(
    id: &str,
    handle: &gpui::ScrollHandle,
    min_height: f32,
    content: AnyElement,
) -> AnyElement {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_shrink(1.)
        .min_h(px(min_height))
        .m(px(-OUTLINE))
        .child(nav::elements::scroll_probe(id, handle))
        .child(
            div()
                .id(gpui::SharedString::from(id.to_string()))
                .flex_shrink(1.)
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(content),
        )
        .into_any_element()
}

/// The game a dialog is about: its picture, its name and a line about it.
pub fn game_row(
    picture: Option<String>,
    name: SharedString,
    detail: SharedString,
    sizes: &Sizes,
    window: &Window,
) -> AnyElement {
    game_line(picture, name, detail, false, None, sizes, window)
}

/// What stands at the end of a game's row.
pub struct RowEnd {
    pub element: AnyElement,
    /// The room the detail line keeps next to it.
    pub detail_width: f32,
}

impl From<AnyElement> for RowEnd {
    fn from(element: AnyElement) -> Self {
        Self {
            element,
            detail_width: 0.,
        }
    }
}

/// [`game_row`] with something at its end. Its lines are cut: the name at its
/// end, the detail at its start (it may be a path).
pub fn game_row_with(
    picture: Option<String>,
    name: SharedString,
    detail: SharedString,
    end: RowEnd,
    sizes: &Sizes,
    window: &Window,
) -> AnyElement {
    game_line(picture, name, detail, false, Some(end), sizes, window)
}

/// [`game_row`] in a list of games: one without a picture (or not loaded
/// yet) keeps its place, so the rows line up and don't grow.
pub fn game_list_row(
    picture: Option<String>,
    name: SharedString,
    detail: SharedString,
    sizes: &Sizes,
    window: &Window,
) -> AnyElement {
    game_line(picture, name, detail, true, None, sizes, window)
}

fn game_line(
    picture: Option<String>,
    name: SharedString,
    detail: SharedString,
    keep_place: bool,
    end: Option<RowEnd>,
    sizes: &Sizes,
    window: &Window,
) -> AnyElement {
    let size = sizes.picture();
    let cut = end.is_some();
    let picture = picture.and_then(|url| toast::cover(&url, size, window).image());
    let place = (keep_place && picture.is_none()).then(|| {
        div()
            .flex_none()
            .size(px(size))
            .rounded(px(4.))
            .bg(theme::secondary())
    });
    div()
        .flex()
        .items_center()
        .gap(px(sizes.gap))
        .children(picture.map(|image| {
            gpui::img(gpui::ImageSource::Render(image))
                .flex_none()
                .size(px(size))
                .rounded(px(4.))
        }))
        .children(place)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(end.as_ref().map_or(0., |end| end.detail_width)))
                .when(cut, |d| d.flex_1())
                .child(
                    div()
                        .text_size(px(sizes.body))
                        .line_height(px(sizes.body * 1.3))
                        .font_weight(FontWeight::BOLD)
                        .text_color(white(1.))
                        .when(cut, |d| {
                            d.w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                        })
                        .child(name),
                )
                .child(
                    div()
                        .text_size(px(sizes.small))
                        .line_height(px(sizes.small * 1.45))
                        .text_color(theme::text_secondary())
                        .when(cut, |d| {
                            d.w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis_start()
                        })
                        .child(detail),
                ),
        )
        .children(end.map(|end| end.element))
        .into_any_element()
}

const BUMPERS_GAP: f32 = 10.;

/// The controller buttons the hints name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pad {
    /// The bottom button: A, or the cross.
    Confirm,
    /// The right button: B, or the circle.
    Back,
    /// The top button: Y, or the triangle.
    More,
    /// The small right button: Menu, or Options.
    Menu,
    /// Left and right on the D-pad or the stick.
    Left,
    Right,
}

/// What a button does, for the footer.
pub struct Hint {
    pub pad: Pad,
    pub label: SharedString,
    pub hold: bool,
}

impl Hint {
    pub fn new(pad: Pad, label: &str) -> Self {
        Hint {
            pad,
            label: exact(label),
            hold: false,
        }
    }

    pub fn hold(mut self) -> Self {
        self.hold = true;
        self
    }
}

/// What a button's glyph shows in it, of the small text.
const GLYPH_MARK: f32 = 0.85;
/// The corners of a direction's glyph: the other buttons are round.
const DIRECTION_RADIUS: f32 = 6.;

/// The button as the active controller draws it.
pub fn pad_glyph(pad: Pad, sizes: &Sizes) -> AnyElement {
    let dark = theme::background();
    let glyph = match (nav::gamepad::active_is_playstation(), pad) {
        (_, Pad::Left) => {
            icon("caret-left-bold", sizes.small * GLYPH_MARK, dark).into_any_element()
        }
        (_, Pad::Right) => {
            icon("caret-right-bold", sizes.small * GLYPH_MARK, dark).into_any_element()
        }
        (_, Pad::Menu) => icon("pad-menu", sizes.small * GLYPH_MARK, dark).into_any_element(),
        (true, Pad::Confirm) => icon("ps-cross", sizes.small, dark).into_any_element(),
        (true, Pad::Back) => icon("ps-circle", sizes.small, dark).into_any_element(),
        (true, Pad::More) => icon("ps-triangle", sizes.small, dark).into_any_element(),
        (false, Pad::Confirm) => "A".into_any_element(),
        (false, Pad::Back) => "B".into_any_element(),
        (false, Pad::More) => "Y".into_any_element(),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px((sizes.small * 1.6).round()))
        .map(|d| match pad {
            Pad::Left | Pad::Right => d.rounded(px(DIRECTION_RADIUS)),
            _ => d.rounded_full(),
        })
        .bg(white(1.))
        .text_color(dark)
        .text_size(px(sizes.small * GLYPH_MARK))
        .font_weight(FontWeight::BOLD)
        .child(glyph)
        .into_any_element()
}

/// LB or RB, as the active controller names it.
pub fn bumper_glyph(right: bool, sizes: &Sizes) -> AnyElement {
    let name = match (nav::gamepad::active_is_playstation(), right) {
        (true, false) => "L1",
        (true, true) => "R1",
        (false, false) => "LB",
        (false, true) => "RB",
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .px(px(sizes.small * 0.5))
        .h(px((sizes.small * 1.6).round()))
        .rounded(px(6.))
        .bg(white(1.))
        .text_color(theme::background())
        .text_size(px(sizes.small * 0.8))
        .font_weight(FontWeight::BOLD)
        .child(name)
        .into_any_element()
}

/// LB and RB with what both do, for the footer.
pub fn bumpers_hint(label: SharedString, sizes: &Sizes) -> AnyElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(BUMPERS_GAP))
        .child(bumper_glyph(false, sizes))
        .child(bumper_glyph(true, sizes))
        .child(label)
        .into_any_element()
}

pub fn hints(list: Vec<Hint>, sizes: &Sizes) -> AnyElement {
    let size = (sizes.small * 1.6).round();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sizes.gap))
        .text_size(px(sizes.small))
        .line_height(px(size))
        .text_color(theme::text_secondary())
        .children(list.into_iter().map(|hint| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .when(hint.hold, |d| d.child(exact("Hold")))
                .child(pad_glyph(hint.pad, sizes))
                .child(hint.label)
        }))
        .into_any_element()
}

/// The dialog around its content and its footer.
pub struct TvDialog {
    pub layer_id: &'static str,
    pub title: SharedString,
    pub initial_focus: String,
    /// What B does (the footer names it).
    pub back_label: &'static str,
    pub on_close: Handler,
    /// B and a press outside do nothing.
    pub busy: bool,
    /// A question over another dialog.
    pub narrow: bool,
    pub rows: Rows,
    pub footer: Vec<TvButton>,
}

impl TvDialog {
    /// Draws the dialog in the window's modal layer while it is mounted.
    pub fn render(
        self,
        motion: &ModalMotion,
        window: &mut Window,
        content: impl FnOnce(&Sizes, &Rows, &mut Window) -> Vec<AnyElement>,
    ) {
        self.render_with_note(None, motion, window, content);
    }

    /// [`TvDialog::render`] with a small text at the footer's end.
    pub fn render_with_note(
        self,
        note: Option<SharedString>,
        motion: &ModalMotion,
        window: &mut Window,
        content: impl FnOnce(&Sizes, &Rows, &mut Window) -> Vec<AnyElement>,
    ) {
        if let Some(element) = self.element_with_note(note, motion, window, content) {
            super::modal::layer_portal(element);
        }
    }

    /// The dialog while it is mounted, for a caller with a place of its own
    /// for it.
    pub fn element(
        self,
        motion: &ModalMotion,
        window: &mut Window,
        content: impl FnOnce(&Sizes, &Rows, &mut Window) -> Vec<AnyElement>,
    ) -> Option<AnyElement> {
        self.element_with_note(None, motion, window, content)
    }

    fn element_with_note(
        self,
        note: Option<SharedString>,
        motion: &ModalMotion,
        window: &mut Window,
        content: impl FnOnce(&Sizes, &Rows, &mut Window) -> Vec<AnyElement>,
    ) -> Option<AnyElement> {
        let sizes = Sizes::of(window);
        let TvDialog {
            rows,
            footer,
            busy,
            back_label,
            ..
        } = self;
        let pad = sizes.pad;
        let region = format!("{}-buttons", self.layer_id);
        Modal {
            layer_id: self.layer_id.into(),
            title: self.title,
            description: None,
            initial_focus_id: Some(self.initial_focus),
            on_close: self.on_close,
            close_on_backdrop: !busy,
            close_on_b: !busy,
            busy,
            style: ModalStyle {
                width: if self.narrow {
                    (sizes.width * 0.84).round()
                } else {
                    sizes.width
                },
                radius: 18.,
                inset: pad,
                header_padding: (pad, pad + 60., pad, pad),
                content_padding: (pad, pad, pad, pad),
                title_size: sizes.title,
                title_opacity: 1.,
                follow_focus: true,
                ..ModalStyle::default()
            },
            cover_image: None,
        }
        .render(motion, window, |window| {
            // the buttons only take the focus inside a group
            let (content, buttons) = Group::vertical(region.clone()).scope(|| {
                let content = content(&sizes, &rows, window);
                let buttons: Vec<AnyElement> = footer
                    .into_iter()
                    .map(|button| button.render(&sizes, &rows, window))
                    .collect();
                (content, buttons)
            });
            let hint_row = if busy {
                div().into_any_element()
            } else {
                hints(
                    vec![
                        Hint::new(Pad::Confirm, "Select"),
                        Hint::new(Pad::Back, back_label),
                    ],
                    &sizes,
                )
            };
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(sizes.gap))
                .child(region_probe(&region))
                .children(content)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(sizes.gap))
                        .child(hint_row)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .ml_auto()
                                .gap(px(sizes.gap * 2. / 3.))
                                .children(note.map(|note| {
                                    div()
                                        .text_size(px(sizes.small))
                                        .text_color(theme::text_secondary())
                                        .child(note)
                                }))
                                .children(buttons),
                        ),
                )
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conflict() -> Rows {
        Rows::new([vec!["local", "cloud"], vec!["close"]])
    }

    #[test]
    fn up_from_close_reaches_the_button_over_it() {
        let rows = conflict();
        assert_eq!(rows.neighbour("close", FocusDirection::Up), Some("cloud"));
        assert_eq!(rows.neighbour("local", FocusDirection::Down), Some("close"));
        assert_eq!(rows.neighbour("cloud", FocusDirection::Down), Some("close"));
    }

    #[test]
    fn a_grid_keeps_the_column() {
        let rows = Rows::new([vec!["a", "b"], vec!["c", "d"], vec!["e"], vec!["start"]]).columns();
        assert_eq!(rows.neighbour("b", FocusDirection::Down), Some("d"));
        assert_eq!(rows.neighbour("d", FocusDirection::Down), Some("e"));
        assert_eq!(rows.neighbour("c", FocusDirection::Up), Some("a"));
        assert_eq!(rows.neighbour("e", FocusDirection::Up), Some("c"));
        assert_eq!(rows.neighbour("start", FocusDirection::Down), None);
    }

    #[test]
    fn a_direction_without_a_button_keeps_the_focus() {
        let overrides = conflict().overrides("close");
        for direction in [
            FocusDirection::Down,
            FocusDirection::Left,
            FocusDirection::Right,
        ] {
            assert_eq!(overrides.get(direction), Some(&FocusOverrideTarget::Block));
        }
    }

    #[test]
    fn an_edge_leads_out_of_the_buttons() {
        let rows = conflict()
            .edge(
                FocusDirection::Up,
                Some(FocusOverrideTarget::item("search")),
            )
            .edge(FocusDirection::Left, None);
        let first = rows.overrides("local");
        assert_eq!(
            first.get(FocusDirection::Up),
            Some(&FocusOverrideTarget::item("search"))
        );
        assert_eq!(first.get(FocusDirection::Left), None);
        assert_eq!(
            rows.overrides("cloud").get(FocusDirection::Left),
            Some(&FocusOverrideTarget::item("local"))
        );
        assert_eq!(
            first.get(FocusDirection::Right),
            Some(&FocusOverrideTarget::item("cloud"))
        );
    }

    #[test]
    fn empty_rows_are_skipped() {
        let rows = Rows::new([vec!["select"], Vec::new(), vec!["confirm"]]);
        assert_eq!(
            rows.neighbour("select", FocusDirection::Down),
            Some("confirm")
        );
    }

    #[test]
    fn a_handheld_gets_the_smaller_dialog() {
        assert_eq!(Sizes::for_width(1920.).title, 32.);
        assert_eq!(Sizes::for_width(1280.).title, 24.);
        assert_eq!(Sizes::for_width(800.).width, 768.);
    }
}
