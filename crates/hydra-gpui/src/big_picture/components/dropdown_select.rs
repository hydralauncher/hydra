//! A dropdown select: a 44px trigger (the focus item) and a listbox menu
//! portaled over the window in its own navigation layer, placed under the
//! trigger (flipped above when it doesn't fit, kept 16px inside the window,
//! at least 220px wide, at most 360px tall).
//!
//! One menu is open at a time (a press outside closes it), so the open
//! state lives here, keyed by the trigger's focus id: the caller only gives
//! the value and gets `on_value_change`. B and Select close it and give the
//! trigger its focus back; picking an option does the same.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, prelude::*, px,
};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::{css, exact, icon, outline_around_border};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

const MENU_OFFSET: f32 = 8.;
const MIN_WIDTH: f32 = 220.;
const VIEWPORT_MARGIN: f32 = 16.;
const MAX_HEIGHT: f32 = 360.;
/// An option with a second line.
const RICH_ROW_HEIGHT: f32 = 60.;

thread_local! {
    /// The trigger whose menu is open.
    static OPEN: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn is_open(focus_id: &str) -> bool {
    OPEN.with(|o| o.borrow().as_deref() == Some(focus_id))
}

/// Any dropdown-select menu is open.
pub fn any_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

fn redraw(window: &mut Window, cx: &mut App) {
    window.refresh();
    cx.defer(|cx| {
        if let Some(root) = crate::big_picture::root() {
            root.update(cx, |_, cx| cx.notify());
        }
    });
}

/// Closes the open menu; `restore_focus` gives its trigger the focus back.
pub fn close(restore_focus: bool, window: &mut Window, cx: &mut App) {
    let Some(id) = OPEN.with(|o| o.borrow_mut().take()) else {
        return;
    };
    if restore_focus {
        nav::set_focus(&id, window);
    }
    redraw(window, cx);
}

/// One option of the menu.
#[derive(Clone)]
pub struct DropdownOption {
    pub value: String,
    pub label: SharedString,
    /// A phosphor icon name (`bp-<name>`).
    pub icon: Option<&'static str>,
    pub description: Option<SharedString>,
    /// Any other icon (a picture, a lucide svg), drawn in the 24px
    /// `.dropdown-select__option-icon` box of a rich option.
    pub icon_element: Option<Rc<dyn Fn() -> gpui::AnyElement>>,
}

impl DropdownOption {
    pub fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        DropdownOption {
            value: value.into(),
            label: label.into(),
            icon: None,
            description: None,
            icon_element: None,
        }
    }

    /// See [`DropdownOption::icon_element`].
    pub fn icon_element(mut self, f: impl Fn() -> gpui::AnyElement + 'static) -> Self {
        self.icon_element = Some(Rc::new(f));
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    fn rich(&self) -> bool {
        self.icon.is_some() || self.description.is_some() || self.icon_element.is_some()
    }
}

pub type OnValueChange = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub struct DropdownSelect {
    /// The trigger's focus item; options are `<id>-option-<value>`.
    pub focus_id: String,
    pub label: Option<SharedString>,
    pub hide_label: bool,
    /// The leading icon (a phosphor icon name and size).
    pub leading_icon: Option<(&'static str, f32)>,
    pub disabled: bool,
    pub value: String,
    pub options: Vec<DropdownOption>,
    pub on_value_change: OnValueChange,
    pub navigation_overrides: Option<FocusOverrides>,
    pub menu_region_id: Option<String>,
    /// The trigger's width when the parent gives one (`width: 100%` of it).
    pub width: Option<f32>,
    /// A page's own trigger height and side padding (44px / 16px).
    pub trigger_size: Option<(f32, f32)>,
    /// A stylesheet's own `min-width` for a content-sized select.
    pub min_width: Option<f32>,
    /// A stylesheet that sizes the select to its value (`width:
    /// fit-content`, the trigger `max-content`: the library toolbar's).
    pub content_width: bool,
    /// The text's size (14 by default); the menu's rows grow with it.
    pub text_size: f32,
}

impl DropdownSelect {
    pub fn new(
        focus_id: impl Into<String>,
        value: impl Into<String>,
        options: Vec<DropdownOption>,
        on_value_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        DropdownSelect {
            focus_id: focus_id.into(),
            label: None,
            hide_label: false,
            leading_icon: None,
            disabled: false,
            value: value.into(),
            options,
            on_value_change: Rc::new(on_value_change),
            navigation_overrides: None,
            menu_region_id: None,
            width: None,
            trigger_size: None,
            min_width: None,
            content_width: false,
            text_size: super::copy_size::label(14.),
        }
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    /// A stylesheet's own `.dropdown-select__trigger { height; padding-inline }`.
    pub fn trigger_size(mut self, height: f32, padding_x: f32) -> Self {
        self.trigger_size = Some((height, padding_x));
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn hide_label(mut self, hide: bool) -> Self {
        self.hide_label = hide;
        self
    }

    pub fn leading_icon(mut self, name: &'static str, size: f32) -> Self {
        self.leading_icon = Some((name, size));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// A stylesheet's own `min-width` (a content-sized select).
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = Some(width);
        self
    }

    /// See [`DropdownSelect::content_width`].
    pub fn content_width(mut self, content: bool) -> Self {
        self.content_width = content;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    fn option_id(&self, value: &str) -> String {
        let suffix: String = value
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        format!("{}-option-{suffix}", self.focus_id)
    }

    fn row_height(&self) -> f32 {
        super::copy_size::field(44.).max((44. * self.text_size / 14.).round())
    }

    /// A label over its description.
    fn rich_height(&self) -> f32 {
        let note = super::copy_size::note(12.);
        (self.text_size * 1.185 + 2. + note * 1.35 + 16.)
            .ceil()
            .max(RICH_ROW_HEIGHT)
    }

    /// The trigger's height and side padding.
    fn trigger(&self) -> (f32, f32) {
        let (height, padding) = self.trigger_size.unwrap_or((44., theme::spacing(4.)));
        (super::copy_size::field(height), padding)
    }

    pub fn render(self, window: &mut Window) -> AnyElement {
        let base = self.focus_id.clone();
        if self.disabled && is_open(&base) {
            OPEN.with(|o| *o.borrow_mut() = None);
        }
        let open = is_open(&base);
        let focus_visible = nav::is_focus_visible(&base);
        let pointer = nav::pointer_events() && !self.disabled;
        let selected = self.options.iter().find(|o| o.value == self.value).cloned();
        let rich = selected.as_ref().is_some_and(DropdownOption::rich);
        // .dropdown-select__chevron: rotate(180deg) while open, 200ms
        let turn = super::fx::level(
            &format!("{base}-chevron"),
            open,
            200.,
            crate::big_picture::motion::css_ease_in_out,
            window,
        ) * 180.;

        let (border, ring) = if self.disabled {
            // color-mix(secondary-border 75%, transparent)
            (white(0.075), None)
        } else if open {
            // color-mix(primary 55%, secondary-border), 0 0 0 1px primary 25%
            (white(0.595), Some(white(0.25)))
        } else if focus_visible {
            (white(0.505), Some(white(0.35)))
        } else {
            (theme::secondary_border(), None)
        };
        let text_color = if self.disabled {
            theme::text_secondary()
        } else {
            theme::text()
        };
        let content_width = self.content_width;
        let main = option_content(
            selected.as_ref(),
            exact(&self.value),
            self.leading_icon,
            text_color,
        )
        .when(content_width, |d| d.flex_none());
        let toggle = {
            let base = base.clone();
            Handler::new(move |window, cx| {
                let was_open = is_open(&base);
                if !was_open {
                    nav::set_focus(&base, window);
                }
                OPEN.with(|o| {
                    *o.borrow_mut() = (!was_open).then(|| base.clone());
                });
                redraw(window, cx);
            })
        };
        let trigger = div()
            .id(SharedString::from(format!("{base}-trigger")))
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(theme::spacing(3.)))
            .map(|d| {
                if content_width {
                    d.flex_none()
                } else {
                    d.w_full()
                }
            })
            .map(|d| {
                if rich {
                    d.min_h(px(self.rich_height())).py(px(theme::spacing(2.)))
                } else {
                    d.h(px(self.trigger().0))
                }
            })
            .px(px(self.trigger().1))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(border)
            .bg(if self.disabled {
                // color-mix(surface 80%, background)
                rgba8(13, 13, 13, 1.)
            } else {
                theme::background()
            })
            .text_color(text_color)
            .text_size(px(self.text_size))
            .line_height(px(self.text_size * 1.185))
            .when(self.disabled, |d| d.opacity(0.72))
            .transitions(|t| {
                t.border_color(css(200, crate::theme::ease_in_out))
                    .bg(css(200, crate::theme::ease_in_out))
            })
            .when(pointer && !open && !focus_visible, |d| {
                d.hover(|s| {
                    // color-mix(primary 2%, background)
                    s.border_color(theme::secondary_hover())
                        .bg(rgba8(13, 13, 13, 1.))
                })
            })
            .child(main)
            .child(
                div()
                    .flex_none()
                    .size(px(18.))
                    .when(turn > 0., |d| {
                        d.transform(gpui::ElementTransform::rotate_degrees(turn))
                    })
                    .child(icon("caret-down", 18., theme::text_secondary())),
            )
            // box-shadow: 0 0 0 1px, outside the 1px border (Chromium's rows:
            // the ring at 207 and 248 around the border's 208 and 247)
            .children(ring.map(|ring| outline_around_border(1., 0., theme::spacing(2.), 1., ring)));
        let trigger = if self.disabled {
            trigger.into_any_element()
        } else {
            let mut item = FocusItem::new(base.clone()).on_click(toggle);
            if let Some(overrides) = self.navigation_overrides.clone() {
                item = item.navigation_overrides(overrides);
            }
            item.wrap(trigger).into_any_element()
        };

        let menu = open.then(|| self.render_menu(window)).flatten();
        let show_label = !self.hide_label && self.label.is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(if self.hide_label {
                0.
            } else {
                theme::spacing(2.)
            }))
            .map(|d| match self.width {
                Some(w) => d.w(px(w)),
                None if content_width => d.flex_none().max_w_full(),
                None if self.hide_label => d.when_some(self.min_width, |d, w| d.min_w(px(w))),
                None => d.min_w(px(MIN_WIDTH)),
            })
            .text_color(theme::text())
            .when(show_label, |d| {
                d.child(
                    div()
                        .text_color(theme::text_secondary())
                        .text_size(px(super::copy_size::note(12.)))
                        .line_height(theme::normal_line_height(super::copy_size::note(12.)))
                        .children(self.label.clone()),
                )
            })
            .child(
                div()
                    .map(|d| {
                        if content_width {
                            d.flex_none()
                        } else {
                            d.w_full()
                        }
                    })
                    .child(trigger),
            )
            .children(menu)
            .into_any_element()
    }

    fn render_menu(&self, window: &mut Window) -> Option<AnyElement> {
        let base = self.focus_id.clone();
        let anchor = nav::item_bounds(&base)?;
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let region = self
            .menu_region_id
            .clone()
            .unwrap_or_else(|| format!("{base}-menu"));
        let initial = self
            .options
            .iter()
            .find(|o| o.value == self.value)
            .or(self.options.first())
            .map(|o| self.option_id(&o.value));

        // floating-ui: offset 8, flip to the top, shift 16px in, size
        let available_w = vw - 2. * VIEWPORT_MARGIN;
        let ref_w = f32::from(anchor.size.width);
        let width = ref_w.min(available_w).max(MIN_WIDTH.min(available_w));
        let content_h: f32 = self
            .options
            .iter()
            .map(|o| {
                if o.rich() {
                    self.rich_height()
                } else {
                    self.row_height()
                }
            })
            .sum::<f32>()
            + 2.;
        let below = vh - (f32::from(anchor.bottom()) + MENU_OFFSET);
        let above = f32::from(anchor.top()) - MENU_OFFSET;
        let flip = content_h.min(MAX_HEIGHT) > below && above > below;
        let available_h = if flip { above } else { below };
        let height = content_h.min(MAX_HEIGHT).min(available_h.max(0.));
        let left = (f32::from(anchor.center().x) - width / 2.)
            .max(VIEWPORT_MARGIN)
            .min(vw - VIEWPORT_MARGIN - width);
        let top = if flip {
            f32::from(anchor.top()) - MENU_OFFSET - height
        } else {
            f32::from(anchor.bottom()) + MENU_OFFSET
        };
        let pointer = nav::pointer_events();

        // B and Select close the menu and give the trigger its focus back
        let close_restore = Handler::new(|window, cx| close(true, window, cx));
        let mut actions = nav::ScreenActionSet::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(close_restore.clone()));
        actions.press.select = Some(ScreenActionDefinition::Handler(close_restore));
        nav::screen_actions(format!("{region}-back"), actions);

        let menu = nav::elements::without_region(|| {
            let mut layer = Layer::new(format!("{region}-layer"))
                .generated()
                .root_region(region.clone());
            if let Some(initial) = &initial {
                layer = layer.initial_focus(initial.clone());
            }
            layer.scope(|| {
                Group::vertical(region.clone()).scope(|| {
                    let rows: Vec<AnyElement> = self
                        .options
                        .iter()
                        .map(|option| {
                            let focus_id = self.option_id(&option.value);
                            let is_selected = option.value == self.value;
                            let focus_visible = nav::is_focus_visible(&focus_id);
                            let choose = {
                                let value = option.value.clone();
                                let on_change = self.on_value_change.clone();
                                Handler::new(move |window, cx| {
                                    on_change(&value, window, cx);
                                    close(true, window, cx);
                                })
                            };
                            // 6% selected, 10% focused / hovered, 12% both
                            let bg = match (is_selected, focus_visible) {
                                (true, true) => Some(white(0.12)),
                                (false, true) => Some(white(0.10)),
                                (true, false) => Some(white(0.06)),
                                (false, false) => None,
                            };
                            let hover_bg = if is_selected {
                                white(0.12)
                            } else {
                                white(0.10)
                            };
                            let rich = option.rich();
                            FocusItem::new(focus_id.clone())
                                .label(option.label.to_string())
                                .navigation_overrides(
                                    FocusOverrides::new()
                                        .with(FocusDirection::Left, FocusOverrideTarget::Block)
                                        .with(FocusDirection::Right, FocusOverrideTarget::Block),
                                )
                                .on_click(choose)
                                .wrap(
                                    div()
                                        .id(SharedString::from(focus_id))
                                        .relative()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(if rich { 0. } else { theme::spacing(3.) }))
                                        .w_full()
                                        .min_h(px(if rich {
                                            self.rich_height()
                                        } else {
                                            self.row_height()
                                        }))
                                        .px(px(theme::spacing(4.)))
                                        .py(px(theme::spacing(2.)))
                                        .text_color(theme::text())
                                        .text_size(px(self.text_size))
                                        .line_height(px(self.text_size * 1.185))
                                        .when_some(bg, |d, bg| d.bg(bg))
                                        .transitions(|t| t.bg(css(180, crate::theme::ease)))
                                        .when(pointer, |d| d.hover(move |s| s.bg(hover_bg)))
                                        .child(option_content(
                                            Some(option),
                                            option.label.clone(),
                                            None,
                                            theme::text(),
                                        ))
                                        .when(is_selected, |d| {
                                            d.child(div().flex_none().ml(px(12.)).child(icon(
                                                "check-circle-fill",
                                                20.,
                                                theme::primary(),
                                            )))
                                        }),
                                )
                                .into_any_element()
                        })
                        .collect();
                    let close_outside = {
                        let base = base.clone();
                        move |event: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
                            // a press on the trigger toggles it instead
                            if nav::item_bounds(&base).is_some_and(|b| b.contains(&event.position))
                            {
                                return;
                            }
                            close(false, window, cx);
                        }
                    };
                    // .dropdown-select__menu (its options are grayscale in
                    // Chromium: a popup layer over the page)
                    div()
                        .id(SharedString::from(region.clone()))
                        .grayscale_text()
                        .relative()
                        .flex()
                        .flex_col()
                        .w(px(width))
                        .h(px(height))
                        .overflow_y_scroll()
                        .rounded(px(theme::spacing(2.)))
                        .border_1()
                        .border_color(theme::secondary_border())
                        // color-mix(surface 92%, background)
                        .bg(crate::theme::mix(
                            theme::background(),
                            theme::surface(),
                            0.92,
                        ))
                        // its two box-shadows are clipped away: the menu fills
                        // `.dropdown-select__popover-wrapper` (`overflow: hidden`), so
                        // nothing of them shows
                        .child(nav::elements::region_probe(&region))
                        .children(rows)
                        // a press inside (an option's too) ends here: nothing
                        // under the menu gets it
                        .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                        .on_mouse_down_out(close_outside)
                })
            })
        });
        Some(
            deferred(anchored().position(point(px(left), px(top))).child(menu))
                .priority(2)
                .into_any_element(),
        )
    }
}

/// An option's content: a plain label (with the lead icon), or the rich
/// icon / label / description column.
fn option_content(
    option: Option<&DropdownOption>,
    fallback: SharedString,
    fallback_icon: Option<(&'static str, f32)>,
    color: gpui::Rgba,
) -> gpui::Div {
    let row = div().flex().flex_1().min_w_0().items_center();
    let Some(option) = option else {
        return row.child(ellipsis(fallback));
    };
    if !option.rich() {
        let lead = option.icon.map(|name| (name, 18.)).or(fallback_icon);
        return row
            .gap(px(theme::spacing(2.)))
            .when_some(lead, |d, (name, size)| {
                d.child(
                    div()
                        .flex_none()
                        .child(icon(name, size, theme::text_secondary())),
                )
            })
            .child(ellipsis(exact(&option.label)));
    }
    row.when_some(option.icon, |d, name| {
        d.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .mr(px(16.))
                .child(icon(name, 24., theme::text_secondary())),
        )
    })
    .when_some(option.icon_element.clone(), |d, el| {
        d.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(24.))
                .mr(px(16.))
                .text_color(theme::text_secondary())
                .child(el()),
        )
    })
    .child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_color(color)
                    .child(exact(&option.label)),
            )
            .when_some(option.description.clone(), |d, text| {
                d.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text_secondary())
                        .text_size(px(super::copy_size::note(12.)))
                        .line_height(gpui::relative(1.35))
                        .child(text),
                )
            }),
    )
}

fn ellipsis(text: SharedString) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text)
}
