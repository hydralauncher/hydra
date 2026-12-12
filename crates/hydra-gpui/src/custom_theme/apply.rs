//! The active theme's slot styles applied to GPUI elements.
//!
//! Each helper leaves an element as it is when no theme is active or the
//! theme leaves the slot alone, and otherwise overrides only what the theme
//! sets (the native look stands in for the stylesheet store themes were
//! written against).
//!
//! Call order matters: apply a slot after the element's native styles (a
//! later style wins) and, for [`surface`], before its children (the
//! background layer must be the first child). GPUI allows one `.hover()`
//! per element: an element with its own hover style merges the theme's in
//! its closure with [`hover`]; one without uses [`with_hover`].

use gpui::{
    AnyElement, BoxShadow, Corners, IntoElement, ParentElement, Pixels, Rgba, StyleRefinement,
    Styled, px,
};
use hydra_theme::values::{Color, Length};
use hydra_theme::{BoxStyle, State};

use super::{current, paint};

pub fn rgba(c: Color) -> Rgba {
    Rgba::new(c.r, c.g, c.b, c.a)
}

/// A radius in pixels: a percentage of 50 or more is a pill.
fn radius_px(l: Length) -> Pixels {
    match l {
        Length::Px(v) => px(v.max(0.0)),
        Length::Percent(p) if p >= 50.0 => px(9999.0),
        // without the box's size, a 40px box
        Length::Percent(p) => px(40.0 * p / 100.0),
    }
}

/// The corners the theme sets, over `native` ones.
pub fn corners(style: &BoxStyle, native: f32) -> Corners<Pixels> {
    let pick = |i: usize| style.radius[i].map(radius_px).unwrap_or(px(native));
    Corners {
        top_left: pick(0),
        top_right: pick(1),
        bottom_right: pick(2),
        bottom_left: pick(3),
    }
}

/// `slot`'s corners for something painted by hand (an image in a canvas):
/// the theme's over `native` ones.
pub fn radii(slot: &str, native: f32) -> Corners<Pixels> {
    current()
        .and_then(|a| {
            a.styles
                .get(slot, State::Normal)
                .map(|s| corners(s, native))
        })
        .unwrap_or_else(|| Corners::all(px(native)))
}

/// A theme's `box-shadow` list as GPUI shadows.
pub fn box_shadows(list: &[hydra_theme::values::Shadow]) -> Vec<BoxShadow> {
    shadows(list)
}

fn shadows(list: &[hydra_theme::values::Shadow]) -> Vec<BoxShadow> {
    list.iter()
        .filter_map(|s| {
            let color = s.color?;
            let mut shadow = BoxShadow::new(px(s.x), px(s.y), rgba(color));
            shadow.blur_radius = px(s.blur);
            shadow.spread_radius = px(s.spread);
            shadow.inset = s.inset;
            Some(shadow)
        })
        .collect()
}

/// Blur radii beyond this cost more than they show.
const MAX_BLUR: f32 = 40.0;

/// Everything of `style` a style refinement carries: the background (a
/// color; images and gradients are [`layer`]'s), borders, radii, shadows,
/// opacity, text color and backdrop blur.
pub fn refine<E: Styled>(mut el: E, style: &BoxStyle) -> E {
    // outline: a ring outside the box (GPUI has no outline-offset)
    if let Some((width, color)) = style.outline {
        let ring = &mut el.style().ring;
        ring.width = Some(px(width));
        ring.color = Some(match color {
            Some(c) => gpui::RingColor::Color(rgba(c).into()),
            None => gpui::RingColor::CurrentColor,
        });
    }
    if let Some(blur) = style.filter_blur.filter(|b| *b > 0.0) {
        el = el.blur(px(blur.min(40.0)));
    }
    // the flex direction (Hydra's elements keep the children they have in the
    // Electron app's DOM, so the order follows); a block element ignores it,
    // as in CSS, and one that turns flex after this call keeps it
    let layout = !native_layout();
    if let Some(v) = style
        .flex_direction
        .as_deref()
        .and_then(flex_direction)
        .filter(|_| layout)
    {
        el.style().flex_direction = Some(v);
    }
    // flex alignment, on an element that is flex already (a block one
    // ignores it, as in CSS)
    if let Some(v) = style
        .align_items
        .as_deref()
        .and_then(align_items)
        .filter(|_| layout)
    {
        el.style().align_items = Some(v);
    }
    if let Some(v) = style
        .align_self
        .as_deref()
        .and_then(align_items)
        .filter(|_| layout)
    {
        el.style().align_self = Some(v);
    }
    if let Some(v) = style
        .justify_content
        .as_deref()
        .and_then(justify_content)
        .filter(|_| layout)
    {
        el.style().justify_content = Some(v);
    }
    // `overflow: hidden` clips the children, `visible` lets them out
    // (`auto` / `scroll` keep the native scroll areas)
    for (axis, clip) in style.overflow_clip.iter().enumerate() {
        if let Some(clip) = clip {
            let value = if *clip {
                gpui::Overflow::Hidden
            } else {
                gpui::Overflow::Visible
            };
            let overflow = &mut el.style().overflow;
            if axis == 0 {
                overflow.x = Some(value);
            } else {
                overflow.y = Some(value);
            }
        }
    }
    // gradient text (`background-clip: text`) paints the glyphs, not the box
    if let Some(bg) = style.background.as_ref().filter(|_| !style.clip_text) {
        let flat = if bg.layers.is_empty() {
            bg.color
        } else {
            // the layer paints the images; the element's own color is the
            // CSS background-color under them
            bg.color.or(Some(Color::TRANSPARENT))
        };
        if let Some(c) = flat {
            el = el.bg(rgba(c));
        }
    }
    {
        let s = el.style();
        for (i, w) in style.border_width.iter().enumerate() {
            if let Some(w) = w {
                let w = px(*w);
                match i {
                    0 => s.border_widths.top = Some(w.into()),
                    1 => s.border_widths.right = Some(w.into()),
                    2 => s.border_widths.bottom = Some(w.into()),
                    _ => s.border_widths.left = Some(w.into()),
                }
            }
        }
    }
    // GPUI has one border color: the first side the theme colors
    if let Some(c) = style.border_color.iter().flatten().next() {
        el = el.border_color(rgba(*c));
    }
    {
        let s = el.style();
        for (i, r) in style.radius.iter().enumerate() {
            if let Some(r) = r {
                let r = radius_px(*r);
                match i {
                    0 => s.corner_radii.top_left = Some(r.into()),
                    1 => s.corner_radii.top_right = Some(r.into()),
                    2 => s.corner_radii.bottom_right = Some(r.into()),
                    _ => s.corner_radii.bottom_left = Some(r.into()),
                }
            }
        }
    }
    if let Some(list) = &style.shadows {
        el = el.shadow(shadows(list));
    }
    // an animation that fades the element (`opacity: 0` plus a fade-in
    // `forwards`) runs on a wrapper: the static opacity would hide the
    // element under it for good
    let animates_opacity = style
        .animation
        .as_ref()
        .is_some_and(|a| a.frames.iter().any(|f| f.opacity.is_some()));
    if let Some(o) = style.opacity.filter(|_| !animates_opacity) {
        el = el.opacity(o);
    }
    if let Some(c) = style.clip_text_color().or(style.color) {
        el = el.text_color(rgba(c));
    }
    if let Some(blur) = style.backdrop_blur.filter(|b| *b > 0.0) {
        el = el.backdrop_blur(px(blur.min(MAX_BLUR)));
    }
    if let Some(ops) = &style.transform {
        el = el.transform(element_transform(ops));
    }
    el = hide(el, style);
    text_props(el, style)
}

/// CSS `transform` functions around the box's center (the default
/// `transform-origin`). GPUI scales uniformly: a scaleX / scaleY pair is
/// drawn at their mean, and a zero on either axis hides the box.
fn element_transform(ops: &[hydra_theme::values::TransformOp]) -> gpui::ElementTransform {
    use hydra_theme::values::TransformOp;
    let mut t = gpui::ElementTransform::scale(1.0);
    for op in ops {
        t = match *op {
            TransformOp::Translate(x, y) => t.then_translate(px(x), px(y)),
            // a zero axis collapses the box (scaleY(0): a bar drawn in on hover)
            TransformOp::Scale(x, y) if x.abs() < 1e-3 || y.abs() < 1e-3 => t.then_scale(0.0),
            TransformOp::Scale(x, y) => t.then_scale((x + y) / 2.0),
            TransformOp::Rotate(deg) => t.then_rotate(gpui::radians(deg.to_radians())),
        };
    }
    t.origin(gpui::relative(0.5), gpui::relative(0.5))
}

/// `display: none` takes the element out of the layout; `visibility:
/// hidden` keeps its space.
fn hide<E: Styled>(mut el: E, style: &BoxStyle) -> E {
    // a part keeping Hydra's layout keeps its parts too
    if native_layout() {
        return el;
    }
    if style.display_none {
        el = el.hidden();
    } else if style.hidden {
        el.style().visibility = Some(gpui::Visibility::Hidden);
    }
    el
}

/// The text properties of `style` (inherited text style: an element's
/// children take them unless they set their own).
fn text_props<E: Styled>(mut el: E, style: &BoxStyle) -> E {
    if let Some(lines) = style.line_clamp {
        // a clamped box's last line ends with an ellipsis
        el = el.line_clamp(lines).text_ellipsis();
    }
    use hydra_theme::style::{Decoration, LineHeight, TextAlign, TextTransform};
    if let Some(families) = &style.font_family
        && let Some(family) = super::font_family_cached(families)
    {
        el = el.font_family(family);
    }
    if let Some(w) = style.font_weight {
        el = el.font_weight(gpui::FontWeight(w));
    }
    if let Some(size) = style.font_size.filter(|s| *s > 0.0) {
        el = el.text_size(px(size));
    }
    if let Some(spacing) = style.letter_spacing {
        el = el.letter_spacing(px(spacing));
    }
    if let Some(t) = style.text_transform {
        el = el.text_transform(match t {
            TextTransform::Uppercase => gpui::TextTransform::Uppercase,
            TextTransform::Lowercase => gpui::TextTransform::Lowercase,
            TextTransform::Capitalize => gpui::TextTransform::Capitalize,
            TextTransform::None => gpui::TextTransform::None,
        });
    }
    if let Some(shadows) = &style.text_shadows {
        // GPUI draws one text shadow: the first, which CSS paints on top
        if let Some(s) = shadows.first().filter(|s| s.color.is_some()) {
            el = el.text_shadow(gpui::TextShadow::new(
                px(s.x),
                px(s.y),
                px(s.blur),
                crate::theme::hsla(rgba(s.color.unwrap_or(Color::TRANSPARENT))),
            ));
        }
    }
    if let Some(lh) = style.line_height {
        el = match lh {
            LineHeight::Relative(r) => el.line_height(gpui::relative(r)),
            LineHeight::Px(v) => el.line_height(px(v)),
        };
    }
    if let Some(align) = style.text_align {
        el = match align {
            TextAlign::Left => el.text_left(),
            TextAlign::Center => el.text_center(),
            TextAlign::Right => el.text_right(),
        };
    }
    // the set and the reset forms (a theme takes a native style off too)
    match style.italic {
        Some(true) => el = el.italic(),
        Some(false) => el = el.not_italic(),
        None => {}
    }
    match style.decoration {
        Some(Decoration::Underline) => el = el.underline(),
        Some(Decoration::LineThrough) => el = el.line_through(),
        // GPUI's refinement can't unset a line: a zero-thickness one
        Some(Decoration::None) => {
            let text = el.text_style();
            text.underline = Some(gpui::UnderlineStyle {
                thickness: px(0.),
                ..Default::default()
            });
            text.strikethrough = Some(gpui::StrikethroughStyle {
                thickness: px(0.),
                ..Default::default()
            });
        }
        None => {}
    }
    match style.nowrap {
        Some(true) => el = el.whitespace_nowrap(),
        Some(false) => el = el.whitespace_normal(),
        None => {}
    }
    if style.ellipsis == Some(true) {
        el = el.text_ellipsis();
    }
    el
}

/// What `state` changes against `base` (the theme's own `:hover` and
/// `:active` rules): the state rules of the stylesheet store themes were
/// written against are usually more specific than a theme's plain ones, so
/// the native state style stays for the rest.
fn state_diff(state: &BoxStyle, base: &BoxStyle) -> BoxStyle {
    let mut d = BoxStyle::default();
    if state.outline != base.outline {
        d.outline = state.outline;
    }
    if state.background != base.background {
        d.background = state.background.clone();
    }
    if state.color != base.color {
        d.color = state.color;
    }
    for i in 0..4 {
        if state.border_width[i] != base.border_width[i] {
            d.border_width[i] = state.border_width[i];
        }
        if state.border_color[i] != base.border_color[i] {
            d.border_color[i] = state.border_color[i];
        }
        if state.radius[i] != base.radius[i] {
            d.radius[i] = state.radius[i];
        }
    }
    if state.shadows != base.shadows {
        d.shadows = state.shadows.clone();
    }
    if state.opacity != base.opacity {
        d.opacity = state.opacity;
    }
    if state.backdrop_blur != base.backdrop_blur {
        d.backdrop_blur = state.backdrop_blur;
    }
    if state.transform != base.transform {
        d.transform = state.transform.clone();
    }
    // text: a state's weight, size, spacing, case, shadow, line height,
    // style, decoration and wrapping (text_props applies the set and the
    // reset forms)
    if state.font_weight != base.font_weight {
        d.font_weight = state.font_weight;
    }
    if state.font_size != base.font_size {
        d.font_size = state.font_size;
    }
    if state.letter_spacing != base.letter_spacing {
        d.letter_spacing = state.letter_spacing;
    }
    if state.text_transform != base.text_transform {
        d.text_transform = state.text_transform;
    }
    if state.text_shadows != base.text_shadows {
        d.text_shadows = state.text_shadows.clone();
    }
    if state.line_height != base.line_height {
        d.line_height = state.line_height;
    }
    if state.italic != base.italic {
        d.italic = state.italic.or(Some(false));
    }
    if state.decoration != base.decoration {
        d.decoration = state
            .decoration
            .or(Some(hydra_theme::style::Decoration::None));
    }
    if state.nowrap != base.nowrap {
        d.nowrap = state.nowrap.or(Some(false));
    }
    // hiding in a state (revealing is the caller's: BoxStyle has no
    // explicit `visible`)
    if state.hidden && !base.hidden {
        d.hidden = true;
    }
    if state.display_none && !base.display_none {
        d.display_none = true;
    }
    d
}

/// The theme's changes for `slot` in `state` merged into a state
/// refinement: [`state_diff`], plus `visibility: visible` where the normal
/// style hid the element (`:hover { visibility: visible }`).
fn state_refine(mut s: StyleRefinement, slot: &str, state: State) -> StyleRefinement {
    let Some(active) = current() else { return s };
    let Some(target) = active.styles.get(slot, state) else {
        return s;
    };
    let base = active
        .styles
        .get(slot, State::Normal)
        .cloned()
        .unwrap_or_default();
    let d = state_diff(target, &base);
    if d != BoxStyle::default() {
        s = refine(s, &d);
    }
    if base.hidden && !target.hidden && !target.display_none {
        s.visibility = Some(gpui::Visibility::Visible);
    }
    s
}

fn diff_for(slot: &str, state: State) -> Option<BoxStyle> {
    let active = current()?;
    let base = active
        .styles
        .get(slot, State::Normal)
        .cloned()
        .unwrap_or_default();
    let target = active.styles.get(slot, state)?;
    let d = state_diff(target, &base);
    (d != BoxStyle::default()).then_some(d)
}

/// The slot's normal style on `el` (no background layer, no states).
pub fn base<E: Styled>(el: E, slot: &str) -> E {
    match current().and_then(|a| a.styles.get(slot, State::Normal).cloned()) {
        Some(style) => refine(el, &style),
        None => el,
    }
}

/// The slot's normal style and, when it has images or gradients, its
/// background layer as the first child (call before adding children).
/// `native_radius` rounds the layer where the theme sets no radius.
pub fn surface<E: Styled + ParentElement>(mut el: E, slot: &str, native_radius: f32) -> E {
    let Some(active) = current() else { return el };
    if let Some(style) = active.styles.get(slot, State::Normal) {
        // a `:hover` that changes the images or gradients: a layer that
        // follows the pointer (refine's state styles carry colors only)
        let hover_bg = active
            .styles
            .get(slot, State::Hover)
            .map(|h| h.background.clone())
            .filter(|bg| *bg != style.background);
        let layered = |bg: &Option<hydra_theme::values::Background>| {
            bg.as_ref().is_some_and(|b| !b.layers.is_empty())
        };
        let layer = match hover_bg {
            Some(hover) if layered(&hover) || layered(&style.background) => {
                let layers = |bg: Option<hydra_theme::values::Background>| {
                    bg.filter(|b| !b.layers.is_empty())
                };
                Some(
                    paint::hover_layer(
                        layers(style.background.clone()),
                        layers(hover),
                        corners(style, native_radius),
                    )
                    .into_any_element(),
                )
            }
            _ => layer_for(style, native_radius),
        };
        el = refine(el, style);
        if let Some(cursor) = style.cursor.as_deref().and_then(cursor_style) {
            el.style().mouse_cursor = Some(cursor);
        }
        if let Some(layer) = layer {
            el = el.child(layer);
        }
    }
    // ::before / ::after under the content (z-index below 0)
    el.children(decorations(slot, true, native_radius))
}

thread_local! {
    /// Set while a part draws whose theme layout Hydra can't follow (a sidebar
    /// a theme turns into a top bar): its slots take colors and decoration,
    /// not direction, alignment or size.
    static NATIVE_LAYOUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with the theme's layout properties (flex direction and
/// alignment, sizes and margins) left out of every slot it applies.
pub fn with_native_layout<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let before = NATIVE_LAYOUT.with(|n| n.replace(on));
    let out = f();
    NATIVE_LAYOUT.with(|n| n.set(before));
    out
}

fn native_layout() -> bool {
    NATIVE_LAYOUT.with(|n| n.get())
}

/// Whether the theme turns `slot` (the sidebar) into a bar across the
/// window (`width: 100%` / `100vw`, or out of the flow), a layout Hydra
/// doesn't build.
pub fn spans_window(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| {
        s.positioned
            || match s.width.or(s.min_width) {
                Some(Length::Percent(p)) => p >= 100.0,
                Some(Length::Px(v)) => v > MAX_THEMED_WIDTH,
                None => false,
            }
    })
    .unwrap_or(false)
}

/// The left plus right padding (pixels) the shell gives the page from a
/// theme's `.container__content` (none under a top-bar sidebar). A page's
/// `@container` queries measure the app container, outside that padding:
/// add this back to the page's scroll width.
pub fn content_padding_x() -> f32 {
    if spans_window(super::slots::SIDEBAR) {
        return 0.;
    }
    padding_x(super::slots::CONTENT)
}

/// The theme's left and right padding for `slot` (pixels; 0 unset).
pub fn padding_x(slot: &str) -> f32 {
    super::with_style(slot, State::Normal, |s| {
        [s.padding[1], s.padding[3]]
            .into_iter()
            .map(|l| match l {
                Some(Length::Px(v)) => v,
                _ => 0.,
            })
            .sum()
    })
    .unwrap_or(0.)
}

/// The widest column width a theme sets for one Hydra keeps (wider ones are
/// a different layout, like a sidebar turned into a full-width bar).
const MAX_THEMED_WIDTH: f32 = 600.0;

/// A width the UI keeps itself (the resizable sidebar's), under the theme's
/// `width` / `min-width` / `max-width` for `slot` when they are pixels.
pub fn themed_width(slot: &str, native: f32) -> f32 {
    let Some(active) = current() else {
        return native;
    };
    let Some(style) = active.styles.get(slot, State::Normal) else {
        return native;
    };
    // a column the theme takes out of the flow (`position: fixed` top bars,
    // `width: 100vw`) isn't a column width Hydra can lay out: native
    if style.positioned {
        return native;
    }
    let px_of = |l: Option<Length>| match l {
        Some(Length::Px(v)) if v <= MAX_THEMED_WIDTH => Some(v),
        _ => None,
    };
    let mut w = px_of(style.width).unwrap_or(native);
    if let Some(max) = px_of(style.max_width) {
        w = w.min(max);
    }
    if let Some(min) = px_of(style.min_width) {
        w = w.max(min);
    }
    w
}

/// `flex-direction` keywords as GPUI's.
fn flex_direction(v: &str) -> Option<gpui::FlexDirection> {
    use gpui::FlexDirection as F;
    Some(match v {
        "row" => F::Row,
        "row-reverse" => F::RowReverse,
        "column" => F::Column,
        "column-reverse" => F::ColumnReverse,
        _ => return None,
    })
}

/// `align-items` / `align-self` keywords as GPUI's.
fn align_items(v: &str) -> Option<gpui::AlignItems> {
    use gpui::AlignItems as A;
    Some(match v {
        "flex-start" | "start" | "self-start" => A::FlexStart,
        "flex-end" | "end" | "self-end" => A::FlexEnd,
        "center" => A::Center,
        "baseline" | "first baseline" | "last baseline" => A::Baseline,
        "stretch" | "normal" => A::Stretch,
        _ => return None,
    })
}

/// `justify-content` keywords as GPUI's.
fn justify_content(v: &str) -> Option<gpui::JustifyContent> {
    use gpui::JustifyContent as J;
    Some(match v {
        "flex-start" | "start" | "left" | "normal" => J::FlexStart,
        "flex-end" | "end" | "right" => J::FlexEnd,
        "center" => J::Center,
        "space-between" => J::SpaceBetween,
        "space-around" => J::SpaceAround,
        "space-evenly" => J::SpaceEvenly,
        "stretch" => J::Stretch,
        _ => return None,
    })
}
/// A CSS `cursor` keyword as a GPUI cursor (`auto` and unknown ones: none,
/// the native cursor stays).
fn cursor_style(keyword: &str) -> Option<gpui::CursorStyle> {
    use gpui::CursorStyle as C;
    Some(match keyword {
        "default" | "context-menu" | "help" | "wait" | "progress" | "cell" | "alias" | "copy"
        | "no-drop" => C::Arrow,
        "pointer" => C::PointingHand,
        "text" => C::IBeam,
        "vertical-text" => C::IBeamCursorForVerticalLayout,
        "crosshair" => C::Crosshair,
        "grab" | "move" | "all-scroll" => C::OpenHand,
        "grabbing" => C::ClosedHand,
        "not-allowed" => C::OperationNotAllowed,
        "ew-resize" | "e-resize" | "w-resize" => C::ResizeLeftRight,
        "ns-resize" | "n-resize" | "s-resize" => C::ResizeUpDown,
        "col-resize" => C::ResizeColumn,
        "row-resize" => C::ResizeRow,
        "nwse-resize" | "nw-resize" | "se-resize" => C::ResizeUpLeftDownRight,
        "nesw-resize" | "ne-resize" | "sw-resize" => C::ResizeUpRightDownLeft,
        _ => return None,
    })
}

/// `slot`'s `::before` / `::after` over its content: call after the
/// element's children.
pub fn over<E: ParentElement>(el: E, slot: &str, native_radius: f32) -> E {
    el.children(decorations(slot, false, native_radius))
}

/// A background layer (images, gradients) for `style`, absolute over its parent.
pub fn layer_for(style: &BoxStyle, native_radius: f32) -> Option<AnyElement> {
    if style.clip_text {
        return None;
    }
    let bg = style.background.as_ref()?;
    if bg.layers.is_empty() {
        return None;
    }
    Some(paint::layer(bg.clone(), corners(style, native_radius)).into_any_element())
}

/// A `mask-image` icon: `style` without its background (the mask draws
/// it), and the background's color through the mask's shape.
fn masked(style: &BoxStyle) -> Option<(BoxStyle, AnyElement)> {
    let url = style.mask_image.clone()?;
    let bg = style.background.as_ref()?;
    let color = if bg.layers.is_empty() {
        bg.color
    } else {
        bg.flat_color()
    }
    .filter(|c| c.a > 0.0)?;
    let mut bare = style.clone();
    bare.background = None;
    Some((bare, paint::mask_layer(url, color).into_any_element()))
}

/// A `::before` / `::after` decoration: an absolutely positioned box with
/// a background, border or shadow and no text (`content: ""`), drawn in
/// its element (`fixed` ones too: their element is the window's root).
fn decoration(style: &BoxStyle, native_radius: f32, id: gpui::ElementId) -> Option<AnyElement> {
    if !style.positioned || style.display_none || style.hidden {
        return None;
    }
    if style.content.as_ref().is_some_and(|c| !c.trim().is_empty()) {
        return None;
    }
    let paints = style.background.as_ref().is_some_and(|b| !b.is_empty())
        || style.border_width.iter().flatten().any(|w| *w > 0.0)
        || style.shadows.as_ref().is_some_and(|s| !s.is_empty());
    if !paints {
        return None;
    }
    let (style, mask) = match masked(style) {
        Some((bare, mask)) => (std::borrow::Cow::Owned(bare), Some(mask)),
        None => (std::borrow::Cow::Borrowed(style), None),
    };
    let style = style.as_ref();
    let mut el = gpui::div().absolute().children(mask);
    {
        let s = el.style();
        let set = |l: Option<Length>| l.map(|l| gpui::Length::Definite(definite(l)));
        s.inset.top = set(style.inset[0]);
        s.inset.right = set(style.inset[1]);
        s.inset.bottom = set(style.inset[2]);
        s.inset.left = set(style.inset[3]);
        if let Some(w) = style.width {
            s.size.width = Some(gpui::Length::Definite(definite(w)));
        }
        if let Some(h) = style.height {
            s.size.height = Some(gpui::Length::Definite(definite(h)));
        }
    }
    let el = refine(el, style);
    let Some(anim) = style.animation.clone() else {
        return Some(
            el.children(layer_for(style, native_radius))
                .into_any_element(),
        );
    };
    // keyframes that pan the background repaint its layer on every frame
    let pans = anim.frames.iter().any(|f| f.background_position.is_some());
    let images = style
        .background
        .as_ref()
        .filter(|b| pans && !b.layers.is_empty())
        .map(|b| (b.clone(), corners(style, native_radius)));
    let own = super::animate::Own::of(style);
    Some(match images {
        Some(layer) => super::animate::animated(el, anim, own, id, Some(layer)),
        None => super::animate::animated(
            el.children(layer_for(style, native_radius)),
            anim,
            own,
            id,
            None,
        ),
    })
}

/// Whether the theme gives `slot` a see-through background
/// (`background: transparent`, no images).
pub fn clear_background(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| {
        s.background
            .as_ref()
            .is_some_and(|b| b.layers.is_empty() && b.color.is_none_or(|c| c.a <= 0.0))
    })
    .unwrap_or(false)
}

/// Whether the theme runs an `animation` on `slot`.
pub fn animated(slot: &str) -> bool {
    current().is_some_and(|active| {
        active
            .styles
            .get(slot, State::Normal)
            .is_some_and(|s| s.animation.is_some())
    })
}

/// `el` running the theme's `animation` for `slot` (entrances, glows,
/// pulses), or `el` as it is. `id` keeps the animation's clock across
/// frames: unique among its siblings, stable while the element shows.
pub fn animate<E>(el: E, slot: &str, id: impl Into<gpui::ElementId>) -> AnyElement
where
    E: IntoElement + Styled + ParentElement + 'static,
{
    let found = current().and_then(|active| {
        let style = active.styles.get(slot, State::Normal)?;
        Some((style.animation.clone()?, super::animate::Own::of(style)))
    });
    match found {
        Some((anim, own)) => super::animate::animated(el, anim, own, id, None),
        None => el.into_any_element(),
    }
}

/// `slot`'s `::before` / `::after` decorations that paint under its
/// content (`z-index` below 0) or over it.
pub fn decorations(slot: &str, under: bool, native_radius: f32) -> Vec<AnyElement> {
    decorations_where(slot, native_radius, |_, z| {
        z.is_some_and(|z| z < 0) == under
    })
}

/// `slot`'s `::before` / `::after` decorations that `keep` accepts, given
/// the pseudo-element and its `z-index`.
pub fn decorations_where(
    slot: &str,
    native_radius: f32,
    keep: impl Fn(hydra_theme::PseudoElement, Option<i32>) -> bool,
) -> Vec<AnyElement> {
    let Some(active) = current() else {
        return Vec::new();
    };
    [
        hydra_theme::PseudoElement::Before,
        hydra_theme::PseudoElement::After,
    ]
    .into_iter()
    .filter_map(|p| Some((p, active.styles.pseudo(slot, State::Normal, p)?)))
    .filter(|(p, s)| keep(*p, s.z_index))
    .filter_map(|(p, s)| {
        let id = gpui::ElementId::Name(format!("theme-{slot}-{p:?}").into());
        decoration(s, native_radius, id)
    })
    .collect()
}

/// `slot`'s background as a layer over its parent's content (absolute,
/// inset 0): an element Hydra paints in a canvas (a card's overlay over its
/// cover).
pub fn overlay(slot: &str, native_radius: f32) -> Option<AnyElement> {
    let active = current()?;
    let style = active.styles.get(slot, State::Normal)?;
    let bg = style.background.as_ref()?;
    let radii = corners(style, native_radius);
    let mut el = gpui::div().absolute().inset_0();
    if let Some(c) = bg.color {
        el = el.bg(rgba(c));
    }
    el.style().corner_radii = gpui::CornersRefinement {
        top_left: Some(radii.top_left.into()),
        top_right: Some(radii.top_right.into()),
        bottom_right: Some(radii.bottom_right.into()),
        bottom_left: Some(radii.bottom_left.into()),
    };
    Some(
        el.children((!bg.layers.is_empty()).then(|| paint::layer(bg.clone(), radii)))
            .into_any_element(),
    )
}

/// A theme `transition` entry as a GPUI motion (duration, easing, delay).
fn motion(tr: &hydra_theme::values::Transition) -> gpui::Motion {
    use gpui::MotionDurationExt;
    let easing = tr.easing;
    // a time the parser let through (finite, at most a day) as a Duration;
    // anything else rests
    let secs =
        |ms: f32| std::time::Duration::try_from_secs_f32(ms.max(0.0) / 1000.0).unwrap_or_default();
    secs(tr.duration_ms)
        .with_easing(move |x| super::animate::ease(easing, x))
        .with_delay(secs(tr.delay_ms))
}

fn theme_transitions(slot: &str) -> Option<Vec<hydra_theme::values::Transition>> {
    let active = current()?;
    active.styles.get(slot, State::Normal)?.transitions.clone()
}

/// The theme's `transition` timings for `slot` over the native ones in a
/// `.transitions` builder: `all`, background, border color, `color` and
/// `opacity` (GPUI doesn't ease transforms or shadows). `none` makes the
/// changes instant.
pub fn eased(mut t: gpui::StyleTransitions, slot: &str) -> gpui::StyleTransitions {
    let Some(list) = theme_transitions(slot) else {
        return t;
    };
    for tr in &list {
        match tr.property.as_str() {
            "all" | "none" => {
                t = t
                    .bg(motion(tr))
                    .border_color(motion(tr))
                    .text_color(motion(tr))
                    .opacity(motion(tr));
            }
            "background" | "background-color" => t = t.bg(motion(tr)),
            p if p == "border" || (p.starts_with("border") && p.ends_with("color")) => {
                t = t.border_color(motion(tr))
            }
            "color" => t = t.text_color(motion(tr)),
            "opacity" => t = t.opacity(motion(tr)),
            _ => {}
        }
    }
    t
}

/// [`eased`] for an element without native transitions: only when the
/// theme sets one for `slot` (the element needs an id).
pub fn transitions<E: gpui::InteractiveElement>(el: E, slot: &'static str) -> E {
    if theme_transitions(slot).is_some() {
        el.transitions(move |t| eased(t, slot))
    } else {
        el
    }
}

/// The theme's `:hover` changes for `slot`, merged into a hover refinement.
pub fn hover(s: StyleRefinement, slot: &str) -> StyleRefinement {
    state_refine(s, slot, State::Hover)
}

/// The theme's `:active` changes for `slot`, merged into an active refinement.
pub fn active(s: StyleRefinement, slot: &str) -> StyleRefinement {
    state_refine(s, slot, State::Active)
}

/// The theme's `:focus` changes for `slot`.
pub fn focus(s: StyleRefinement, slot: &str) -> StyleRefinement {
    state_refine(s, slot, State::Focus)
}

/// The theme's `:focus` changes for `slot` on an element drawn focused.
pub fn focused<E: Styled>(el: E, slot: &str) -> E {
    match diff_for(slot, State::Focus) {
        Some(d) => refine(el, &d),
        None => el,
    }
}

/// The theme's `:hover` changes for `slot` on an element drawn hovered (a
/// menu row the keys highlight).
pub fn hovered<E: Styled>(el: E, slot: &str) -> E {
    match diff_for(slot, State::Hover) {
        Some(d) => refine(el, &d),
        None => el,
    }
}
/// `.hover()` with the theme's hover style, for an element without a hover
/// style of its own.
pub fn with_hover<E: gpui::InteractiveElement + Styled>(el: E, slot: &str) -> E {
    match diff_for(slot, State::Hover) {
        Some(d) => el.hover(move |s| refine(s, &d)),
        None => el,
    }
}

/// The text the theme sets on `slot`: color, font family and weight, and
/// `visibility: hidden` / `display: none` (the text is hidden).
pub fn text<E: Styled>(mut el: E, slot: &str) -> E {
    let Some(active) = current() else { return el };
    let Some(style) = active.styles.get(slot, State::Normal) else {
        return el;
    };
    if let Some(c) = style.clip_text_color().or(style.color) {
        el = el.text_color(rgba(c));
    }
    el = text_props(el, style);
    hide(el, style)
}

/// Which box properties a call site takes from the theme: they change the
/// native layout, so each slot opts in to what its element can follow.
#[derive(Clone, Copy, Default)]
pub struct BoxProps {
    pub padding: bool,
    pub gap: bool,
    pub margin: bool,
    pub width: bool,
    pub height: bool,
}

impl BoxProps {
    /// Padding and gap: what a control can take without moving its
    /// neighbors (buttons, fields, rows).
    pub const INNER: BoxProps = BoxProps {
        padding: true,
        gap: true,
        margin: false,
        width: false,
        height: false,
    };
    /// Padding, gap and height (`height`, `min-height`, `max-height`).
    pub const INNER_HEIGHT: BoxProps = BoxProps {
        padding: true,
        gap: true,
        margin: false,
        width: false,
        height: true,
    };
    /// Width and height only (a checkbox, an avatar).
    pub const SIZE: BoxProps = BoxProps {
        padding: false,
        gap: false,
        margin: false,
        width: true,
        height: true,
    };
    /// Padding, gap, height and margins: a row in a column (menu items).
    pub const ROW: BoxProps = BoxProps {
        padding: true,
        gap: true,
        margin: true,
        width: false,
        height: true,
    };
}

pub fn definite(l: Length) -> gpui::DefiniteLength {
    match l {
        Length::Px(v) => px(v).into(),
        Length::Percent(p) => gpui::relative(p / 100.0).into(),
    }
}

/// The theme's box properties for `slot` that `props` allows, over the
/// element's native ones.
pub fn boxed<E: Styled>(mut el: E, slot: &str, props: BoxProps) -> E {
    if native_layout() {
        return el;
    }
    let Some(active) = current() else { return el };
    let Some(style) = active.styles.get(slot, State::Normal) else {
        return el;
    };
    let s = el.style();
    if props.padding {
        for (i, p) in style.padding.iter().enumerate() {
            if let Some(p) = p {
                let v = Some(definite(*p));
                match i {
                    0 => s.padding.top = v,
                    1 => s.padding.right = v,
                    2 => s.padding.bottom = v,
                    _ => s.padding.left = v,
                }
            }
        }
    }
    if props.margin {
        for (i, m) in style.margin.iter().enumerate() {
            if let Some(m) = m {
                let v = Some(match m {
                    Some(l) => gpui::Length::Definite(definite(*l)),
                    None => gpui::Length::Auto,
                });
                match i {
                    0 => s.margin.top = v,
                    1 => s.margin.right = v,
                    2 => s.margin.bottom = v,
                    _ => s.margin.left = v,
                }
            }
        }
    }
    if props.gap {
        if let Some(row) = style.gap.0 {
            s.gap.height = Some(definite(row));
        }
        if let Some(column) = style.gap.1 {
            s.gap.width = Some(definite(column));
        }
    }
    if props.width {
        if let Some(w) = style.width {
            s.size.width = Some(gpui::Length::Definite(definite(w)));
        }
        if let Some(w) = style.min_width {
            s.min_size.width = Some(gpui::Length::Definite(definite(w)));
        }
        if let Some(w) = style.max_width {
            s.max_size.width = Some(gpui::Length::Definite(definite(w)));
        }
    }
    if props.height {
        if let Some(h) = style.height {
            s.size.height = Some(gpui::Length::Definite(definite(h)));
        }
        if let Some(h) = style.min_height {
            s.min_size.height = Some(gpui::Length::Definite(definite(h)));
        }
        if let Some(h) = style.max_height {
            s.max_size.height = Some(gpui::Length::Definite(definite(h)));
        }
        // `aspect-ratio` sizes the height from the width (the native
        // fixed height gives way unless the theme sets one too)
        if let Some(r) = style.aspect_ratio {
            s.aspect_ratio = Some(r);
            if style.height.is_none() {
                s.size.height = Some(gpui::Length::Auto);
            }
        }
    }
    el
}

/// Only the slot's flex direction and alignment, for an element whose look
/// another slot already draws (a settings row's checkbox field: the row box
/// is the field's padding and divider).
pub fn flex_layout<E: Styled>(mut el: E, slot: &str) -> E {
    if native_layout() {
        return el;
    }
    let Some(active) = current() else { return el };
    let Some(style) = active.styles.get(slot, State::Normal) else {
        return el;
    };
    let s = el.style();
    if let Some(v) = style.flex_direction.as_deref().and_then(flex_direction) {
        s.flex_direction = Some(v);
    }
    if let Some(v) = style.align_items.as_deref().and_then(align_items) {
        s.align_items = Some(v);
    }
    if let Some(v) = style.justify_content.as_deref().and_then(justify_content) {
        s.justify_content = Some(v);
    }
    el
}

/// Whether the theme lays `slot` out in a row (`flex-direction: row` or
/// `row-reverse`).
pub fn is_row(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| {
        s.flex_direction
            .as_deref()
            .is_some_and(|d| d.starts_with("row"))
    })
    .unwrap_or(false)
}

/// A grid's columns and its (row, column) gaps in px, from the theme's
/// `grid-template-columns` and `gap` on `slot` (each `None` where unset).
pub fn grid(slot: &str) -> (Option<hydra_theme::GridColumns>, Option<f32>, Option<f32>) {
    let px_of = |l: Option<Length>| match l {
        Some(Length::Px(v)) => Some(v),
        _ => None,
    };
    super::with_style(slot, State::Normal, |s| {
        (s.grid_columns, px_of(s.gap.0), px_of(s.gap.1))
    })
    .unwrap_or((None, None, None))
}

/// The slot's `order`, if the theme sets one (Hydra places the few elements
/// themes reorder, like the sidebar's profile, itself).
pub fn order(slot: &str) -> Option<i32> {
    super::with_style(slot, State::Normal, |s| s.order).flatten()
}

/// Whether the theme sets `position: absolute | fixed` on `slot`.
pub fn is_positioned(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| s.positioned).unwrap_or(false)
}

/// The slot's opacity at hover progress `t` (0 normal, 1 hovered), between
/// its normal and hover values, when the theme sets either (a parent's
/// `:hover` that reveals a child).
pub fn hover_opacity(slot: &str, t: f32) -> Option<f32> {
    let normal = opacity(slot);
    let hover = self::hover(gpui::StyleRefinement::default(), slot).opacity;
    if normal.is_none() && hover.is_none() {
        return None;
    }
    let normal = normal.unwrap_or(1.);
    let hover = hover.unwrap_or(normal);
    Some(normal + (hover - normal) * t)
}

/// The slot's `opacity`, if the theme sets one.
pub fn opacity(slot: &str) -> Option<f32> {
    super::with_style(slot, State::Normal, |s| s.opacity).flatten()
}

/// How much of `slot` shows: 0 when the theme hides it (`display: none`,
/// `visibility: hidden`), else its `opacity` (1 without one). For an image
/// Hydra paints itself.
pub fn shown(slot: &str) -> f32 {
    super::with_style(slot, State::Normal, |s| {
        if s.display_none || s.hidden {
            0.
        } else {
            s.opacity.unwrap_or(1.)
        }
    })
    .unwrap_or(1.)
}

/// `position: absolute` with its `top` / `right` / `bottom` / `left` for an
/// element Hydra draws in its parent's flow: the theme takes it out of the
/// flow, in the nearest positioned ancestor (the caller makes that the
/// element's positioned ancestor in the Electron app's DOM). Returns whether
/// it did.
pub fn positioned<E: Styled>(el: &mut E, slot: &str) -> bool {
    let Some(active) = current() else {
        return false;
    };
    let Some(style) = active.styles.get(slot, State::Normal) else {
        return false;
    };
    if !style.positioned {
        return false;
    }
    let s = el.style();
    s.position = Some(gpui::Position::Absolute);
    for (i, v) in style.inset.iter().enumerate() {
        let Some(v) = v else { continue };
        let v = Some(gpui::Length::Definite(definite(*v)));
        match i {
            0 => s.inset.top = v,
            1 => s.inset.right = v,
            2 => s.inset.bottom = v,
            _ => s.inset.left = v,
        }
    }
    true
}

/// The slot's `font-size`, for a child that sets its own size (a button's
/// label).
pub fn font_size(slot: &str) -> Option<f32> {
    super::with_style(slot, State::Normal, |s| s.font_size).flatten()
}

/// The slot's flat background color, if the theme sets one (an arrow or a
/// part painted in the element's color).
pub fn background_color(slot: &str) -> Option<Rgba> {
    super::with_style(slot, State::Normal, |s| {
        s.background.as_ref().and_then(|b| b.flat_color()).map(rgba)
    })
    .flatten()
}
/// The color of the glyph Hydra draws in `slot` (the Electron app's DOM has
/// an `<svg class="octicon" fill="currentColor">` there): the theme's
/// `fill`, then `color`, on the glyph itself (`<slot>::icon`: `svg`,
/// `.octicon` and descendant rules), else the slot's own `fill` or text
/// color.
pub fn icon_color(slot: &str) -> Option<Rgba> {
    let icon = format!("{slot}{}", hydra_theme::dom::ICON_SUFFIX);
    // a slot that is the svg itself (an explicit `svg.octicon` node) has
    // its `fill` on the slot
    let own = |s: &str| {
        super::with_style(s, State::Normal, |st| st.fill.or(st.color).map(rgba)).flatten()
    };
    own(&icon).or_else(|| own(slot))
}
/// The slot's own text color, if the theme sets one.
pub fn text_color(slot: &str) -> Option<Rgba> {
    super::with_style(slot, State::Normal, |s| s.color.map(rgba)).flatten()
}

/// Whether the theme sets any border on `slot` (the native separator lines
/// then give way to it).
pub fn has_border(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| s.has_border()).unwrap_or(false)
}

/// A page's root, which stands for `section.container__content` (its
/// page background): transparent when the theme gives the content a
/// background of its own (the shell paints it under the page).
pub fn page_root<E: Styled>(el: E) -> E {
    if has_background(super::slot::CONTENT) {
        el.bg(gpui::transparent_black())
    } else {
        el
    }
}

/// Whether the theme sets a background on `slot`.
pub fn has_background(slot: &str) -> bool {
    super::with_style(slot, State::Normal, |s| s.background.is_some()).unwrap_or(false)
}

/// The theme's color for `slot`'s `pseudo` (a scrollbar thumb, a placeholder).
pub fn pseudo_background(
    slot: &str,
    state: State,
    pseudo: hydra_theme::PseudoElement,
) -> Option<Rgba> {
    let active = current()?;
    let style = active.styles.pseudo(slot, state, pseudo)?;
    style
        .background
        .as_ref()
        .and_then(|b| b.flat_color())
        .map(rgba)
}

/// Whether the theme takes `slot` out of the layout (`display: none`), for
/// a part Hydra builds without the slot's own box.
pub fn removed(slot: &str) -> bool {
    !native_layout() && super::with_style(slot, State::Normal, |s| s.display_none).unwrap_or(false)
}

/// Whether the theme hides `slot`'s `pseudo` (`display: none`,
/// `visibility: hidden`).
pub fn pseudo_hidden(slot: &str, pseudo: hydra_theme::PseudoElement) -> bool {
    current()
        .and_then(|a| {
            a.styles
                .pseudo(slot, State::Normal, pseudo)
                .map(|s| s.display_none || s.hidden)
        })
        .unwrap_or(false)
}

/// Whether the theme stops `slot`'s animation (`animation: none` or a
/// zero duration), so a native one (a shimmer) rests too.
pub fn animation_off(slot: &str) -> bool {
    current()
        .and_then(|a| a.styles.get(slot, State::Normal).map(|s| s.animation_none))
        .unwrap_or(false)
}
/// `::before` / `::after` text (`content: "ALL BLACK"`): the string with
/// the pseudo-element's own look (text properties, background, border,
/// padding), for the slot to place at its start or end.
pub fn generated(slot: &str, pseudo: hydra_theme::PseudoElement) -> Option<AnyElement> {
    let active = current()?;
    let style = active.styles.pseudo(slot, State::Normal, pseudo)?;
    let content = style.content.clone()?;
    if style.display_none || style.hidden {
        return None;
    }
    if content.trim().is_empty() {
        // `content: ''` in the flow with a size and a background: an icon
        // drawn by CSS (a positioned one is a decoration's)
        if style.positioned {
            return None;
        }
        let (Some(w), Some(h)) = (style.width, style.height) else {
            return None;
        };
        let (style, mask) = match masked(style) {
            Some((bare, mask)) => (std::borrow::Cow::Owned(bare), Some(mask)),
            None => (std::borrow::Cow::Borrowed(style), None),
        };
        let style = style.as_ref();
        let mut el = gpui::div().relative().flex_none().children(mask);
        {
            let s = el.style();
            s.size.width = Some(gpui::Length::Definite(definite(w)));
            s.size.height = Some(gpui::Length::Definite(definite(h)));
            // `margin-right: 8px` spaces the icon from the text it sits by
            pad(s, style);
            margin(s, style);
        }
        let el = refine(el, style);
        let id = gpui::ElementId::Name(format!("theme-gen-{slot}-{pseudo:?}").into());
        let Some(anim) = style.animation.clone() else {
            return Some(el.children(layer_for(style, 0.)).into_any_element());
        };
        // keyframes that pan the background repaint its layer on every
        // frame, as a decoration's do
        let pans = anim.frames.iter().any(|f| f.background_position.is_some());
        let images = style
            .background
            .as_ref()
            .filter(|b| pans && !b.layers.is_empty() && !style.clip_text)
            .map(|b| (b.clone(), corners(style, 0.)));
        let own = super::animate::Own::of(style);
        return Some(match images {
            Some(layer) => super::animate::animated(el, anim, own, id, Some(layer)),
            None => {
                super::animate::animated(el.children(layer_for(style, 0.)), anim, own, id, None)
            }
        });
    }
    let el = gpui::div()
        .flex_none()
        .whitespace_nowrap()
        .overflow_hidden();
    let mut el = refine(el, style);
    pad(el.style(), style);
    // `\A` line breaks at its ends: the box already starts or ends a line
    Some(
        el.child(content.trim_matches('\n').to_string())
            .into_any_element(),
    )
}

/// `style`'s padding on a generated box.
fn pad(s: &mut gpui::StyleRefinement, style: &BoxStyle) {
    for (i, p) in style.padding.iter().enumerate() {
        if let Some(p) = p {
            let v = Some(definite(*p));
            match i {
                0 => s.padding.top = v,
                1 => s.padding.right = v,
                2 => s.padding.bottom = v,
                _ => s.padding.left = v,
            }
        }
    }
}

/// `style`'s margins (`auto` ones too) on a generated box.
fn margin(s: &mut gpui::StyleRefinement, style: &BoxStyle) {
    for (i, m) in style.margin.iter().enumerate() {
        if let Some(m) = m {
            let v = Some(match m {
                Some(l) => gpui::Length::Definite(definite(*l)),
                None => gpui::Length::Auto,
            });
            match i {
                0 => s.margin.top = v,
                1 => s.margin.right = v,
                2 => s.margin.bottom = v,
                _ => s.margin.left = v,
            }
        }
    }
}

/// The theme's `::-webkit-scrollbar` width and thumb radius (px), when set.
pub fn scrollbar_metrics() -> (Option<f32>, Option<f32>) {
    let Some(active) = current() else {
        return (None, None);
    };
    let slot = super::slot::CONTENT;
    let width = active
        .styles
        .pseudo(slot, State::Normal, hydra_theme::PseudoElement::Scrollbar)
        .and_then(|s| {
            if s.display_none {
                return Some(0.0);
            }
            match s.width? {
                Length::Px(w) => Some(w.max(0.0)),
                Length::Percent(_) => None,
            }
        });
    let radius = active
        .styles
        .pseudo(
            slot,
            State::Normal,
            hydra_theme::PseudoElement::ScrollbarThumb,
        )
        .and_then(|s| s.radius[0])
        .map(|r| f32::from(radius_px(r)));
    (width, radius)
}

/// `slot`'s `::selection` background (an input's selected text).
pub fn selection(slot: &str) -> Option<gpui::Hsla> {
    pseudo_background(slot, State::Normal, hydra_theme::PseudoElement::Selection)
        .map(crate::theme::hsla)
}

/// `slot`'s `::placeholder` color, falling back to `native`.
pub fn placeholder(slot: &str, native: Rgba) -> Rgba {
    pseudo_color(slot, hydra_theme::PseudoElement::Placeholder).unwrap_or(native)
}

pub fn pseudo_color(slot: &str, pseudo: hydra_theme::PseudoElement) -> Option<Rgba> {
    let active = current()?;
    let style = active.styles.pseudo(slot, State::Normal, pseudo)?;
    style.color.map(rgba)
}
