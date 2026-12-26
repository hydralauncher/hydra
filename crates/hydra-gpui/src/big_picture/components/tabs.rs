//! A row of tabs in three looks. `Default` has the 3px indicator and the
//! divider, `Segmented` a sliding pill in a bordered track, `Settings` 16px
//! labels that grow when active. The indicators follow the active tab with
//! a spring (stiffness 420, damping 34, mass 0.8). LB / RB step through the
//! tabs (not in `Settings`), focusing a tab selects it.
//!
//! The selection is the caller's (`value` + `on_value_change`); the
//! springs and the focus memory live here, keyed by `key`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, BoxShadow, ElementTransform, FontWeight, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusAutoScrollMode, FocusOverrideTarget, FocusOverrides, NavigationNodeState};

use super::{css, fx};
use crate::big_picture::motion::{Spring, Tween};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
    input::{Listen, PadButton},
};
use crate::big_picture::theme;
use crate::theme::{black, white};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Default,
    Segmented,
    Settings,
}

/// What a rich label is drawn with (the tab's state and its text color).
#[derive(Clone, Copy, Debug)]
pub struct TabLabelState {
    pub active: bool,
    pub focus_visible: bool,
    pub disabled: bool,
    pub color: gpui::Rgba,
}

/// A label element: built on every render from the tab's state.
pub type LabelElement = Rc<dyn Fn(TabLabelState, &mut Window) -> AnyElement>;

#[derive(Clone)]
pub struct TabsItem {
    /// The tab's id (`tabs-item-<key>-<value>` when none is given).
    pub id: Option<String>,
    pub value: String,
    /// The text (the focus item's label; drawn unless `label_element` is set).
    pub label: SharedString,
    /// A label with more than text (an icon, a check mark).
    pub label_element: Option<LabelElement>,
    pub disabled: bool,
    pub navigation_overrides: Option<FocusOverrides>,
}

impl TabsItem {
    pub fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        TabsItem {
            id: None,
            value: value.into(),
            label: label.into(),
            label_element: None,
            disabled: false,
            navigation_overrides: None,
        }
    }

    /// A label element instead of the text.
    pub fn label_element(
        mut self,
        f: impl Fn(TabLabelState, &mut Window) -> AnyElement + 'static,
    ) -> Self {
        self.label_element = Some(Rc::new(f));
        self
    }

    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

pub type OnValueChange = Rc<dyn Fn(&str, &mut Window, &mut App)>;

pub struct Tabs {
    pub key: String,
    pub items: Vec<TabsItem>,
    pub value: String,
    pub on_value_change: OnValueChange,
    pub items_focusable: bool,
    pub select_on_focus: bool,
    pub ignore_initial_focus_selection: bool,
    pub animate_segmented_indicator: bool,
    pub variant: Variant,
    pub before_tabs: Option<AnyElement>,
    pub after_tabs: Option<AnyElement>,
    pub trailing_action: Option<AnyElement>,
    /// The id of the tab list's focus group (generated when none).
    pub region_id: Option<String>,
    pub navigation_overrides: Option<FocusOverrides>,
    /// The region the tabs belong to: with non-focusable items, LB / RB
    /// work while the focus is inside it.
    pub parent_region_id: Option<String>,
    /// The label box spans the tab (a page's look: the download modal's
    /// downloader tabs).
    pub label_fill: bool,
    /// A page's `max-width` for the row.
    pub max_width: Option<f32>,
    /// The tab list is its own focus group (the default); off, the tabs are
    /// items of the caller's group.
    pub manage_focus_region: bool,
    /// A segmented row sized to its tabs (`width: auto`, the tabs at `flex:
    /// 0 0 auto`: the catalogue's mode tabs).
    pub content_width: bool,
    /// The tabs share the row (`flex: 1 1 0`) with no gap or side padding
    /// (a page's look: the screenshots modal's header tabs). Default look
    /// only.
    pub fill: bool,
    /// The text of the default and the segmented look (14 by default).
    pub text_size: f32,
}

#[derive(Default)]
struct State {
    /// How far the row is moved so the open tab shows (the default look).
    follow: Option<Tween>,
    x: Option<Spring>,
    width: Option<Spring>,
    /// The tabs focused last frame.
    focused: Option<String>,
    handled_initial: bool,
}

thread_local! {
    static STATES: RefCell<HashMap<String, State>> = RefCell::new(HashMap::new());
}

/// The row follows the open tab this fast.
const FOLLOW_MS: f32 = 360.;

fn spring() -> Spring {
    Spring::new(420., 34., 0.8)
}

impl Tabs {
    pub fn new(
        key: impl Into<String>,
        items: Vec<TabsItem>,
        value: impl Into<String>,
        on_value_change: impl Fn(&str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Tabs {
            key: key.into(),
            items,
            value: value.into(),
            on_value_change: Rc::new(on_value_change),
            items_focusable: true,
            select_on_focus: true,
            ignore_initial_focus_selection: false,
            animate_segmented_indicator: true,
            variant: Variant::Default,
            before_tabs: None,
            after_tabs: None,
            trailing_action: None,
            region_id: None,
            navigation_overrides: None,
            parent_region_id: None,
            label_fill: false,
            max_width: None,
            manage_focus_region: true,
            content_width: false,
            fill: false,
            text_size: 14.,
        }
    }

    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }

    pub fn items_focusable(mut self, focusable: bool) -> Self {
        self.items_focusable = focusable;
        self
    }

    pub fn select_on_focus(mut self, select: bool) -> Self {
        self.select_on_focus = select;
        self
    }

    pub fn region_id(mut self, id: impl Into<String>) -> Self {
        self.region_id = Some(id.into());
        self
    }

    pub fn parent_region_id(mut self, id: impl Into<String>) -> Self {
        self.parent_region_id = Some(id.into());
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn trailing_action(mut self, el: AnyElement) -> Self {
        self.trailing_action = Some(el);
        self
    }

    pub fn before_tabs(mut self, el: AnyElement) -> Self {
        self.before_tabs = Some(el);
        self
    }

    /// See [`Tabs::manage_focus_region`].
    pub fn manage_focus_region(mut self, manage: bool) -> Self {
        self.manage_focus_region = manage;
        self
    }

    /// See [`Tabs::fill`].
    pub fn fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// See [`Tabs::content_width`].
    pub fn content_width(mut self, content: bool) -> Self {
        self.content_width = content;
        self
    }

    pub fn after_tabs(mut self, el: AnyElement) -> Self {
        self.after_tabs = Some(el);
        self
    }

    fn resolved_id(&self, item: &TabsItem) -> String {
        item.id
            .clone()
            .unwrap_or_else(|| format!("tabs-item-{}-{}", self.key, item.value))
    }

    pub fn render(self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if self.items.is_empty() {
            return None;
        }
        let now = Instant::now();
        let ids: Vec<String> = self.items.iter().map(|i| self.resolved_id(i)).collect();
        let selected = self.items.iter().position(|i| i.value == self.value);
        let pointer = nav::pointer_events();
        let focused_tab = ids.iter().position(|id| nav::is_focused(id));

        // a tab that just got the focus selects itself
        let focused_now = focused_tab.map(|i| ids[i].clone());
        let newly = STATES.with(|states| {
            let mut states = states.borrow_mut();
            let state = states.entry(self.key.clone()).or_default();
            let newly = focused_now.is_some() && focused_now != state.focused;
            let first = !state.handled_initial;
            state.focused = focused_now.clone();
            state.handled_initial = true;
            newly.then_some(first)
        });
        if self.items_focusable
            && self.select_on_focus
            && self.variant != Variant::Settings
            && let (Some(first), Some(index)) = (newly, focused_tab)
        {
            let item = &self.items[index];
            let ignore = self.ignore_initial_focus_selection && first;
            if !item.disabled && Some(index) != selected && !ignore {
                let value = item.value.clone();
                let on_change = self.on_value_change.clone();
                window.defer(cx, move |window, cx| on_change(&value, window, cx));
            }
        }

        // LB / RB, not in the settings look
        if self.variant != Variant::Settings {
            let can_handle = focused_tab.is_some()
                || (!self.items_focusable
                    && self
                        .parent_region_id
                        .as_deref()
                        .is_some_and(nav::focus_within_region));
            if can_handle {
                for (button, step) in [
                    (PadButton::LeftBumper, -1isize),
                    (PadButton::RightBumper, 1),
                ] {
                    let Some(current) = selected else { break };
                    let mut next = current as isize + step;
                    while next >= 0
                        && (next as usize) < self.items.len()
                        && self.items[next as usize].disabled
                    {
                        next += step;
                    }
                    if next < 0 || next as usize >= self.items.len() {
                        continue;
                    }
                    let value = self.items[next as usize].value.clone();
                    let target = ids[next as usize].clone();
                    let on_change = self.on_value_change.clone();
                    let refocus = self.items_focusable && focused_tab.is_some();
                    nav::input::listen(
                        format!("tabs-{}-{step}", self.key),
                        Listen::Button(button),
                        Handler::new(move |window, cx| {
                            on_change(&value, window, cx);
                            if refocus {
                                nav::set_focus(&target, window);
                            }
                            nav::audio::play(nav::audio::Cue::Scroll);
                        }),
                    );
                }
            }
        }

        // the indicator follows the active tab's left and width
        // (the probe's bounds from the last layout, relative to the list)
        let list_key = format!("tabs-{}-list", self.key);
        let geometry = selected.and_then(|index| {
            let list = fx::bounds(&list_key)?;
            let tab = fx::bounds(&format!("{}-probe", ids[index]))?;
            Some((
                f32::from(tab.origin.x - list.origin.x),
                f32::from(tab.size.width),
            ))
        });
        let indicator = geometry.map(|(x, w)| {
            STATES.with(|states| {
                let mut states = states.borrow_mut();
                let state = states.entry(self.key.clone()).or_default();
                let animate =
                    self.variant != Variant::Segmented || self.animate_segmented_indicator;
                let xs = state.x.get_or_insert_with(spring);
                let ws = state.width.get_or_insert_with(spring);
                if animate {
                    xs.set(x, now);
                    ws.set(w, now);
                } else {
                    *xs = spring();
                    *ws = spring();
                    xs.set(x, now);
                    ws.set(w, now);
                }
                let (x, mx) = xs.value(now);
                let (w, mw) = ws.value(now);
                if mx || mw {
                    window.request_animation_frame();
                }
                (x, w)
            })
        });

        // a row wider than its place keeps the open tab in the middle
        let view_key = format!("tabs-{}-view", self.key);
        let follow = if self.variant == Variant::Default && !self.fill {
            let place = || {
                let list = fx::bounds(&list_key)?.size.width;
                let view = fx::bounds(&view_key)?.size.width;
                let (x, w) = geometry?;
                let end = f32::from(list - view).max(0.);
                Some((x + w / 2. - f32::from(view) / 2.).clamp(0., end))
            };
            place().map_or(0., |to| {
                STATES.with(|states| {
                    let mut states = states.borrow_mut();
                    let state = states.entry(self.key.clone()).or_default();
                    let ms = if crate::theme::reduced_motion() {
                        0.
                    } else {
                        FOLLOW_MS
                    };
                    let follow = state
                        .follow
                        .get_or_insert_with(|| Tween::new(to, ms, super::modal::out_quint));
                    follow.set(to, now);
                    if follow.running(now) {
                        window.request_animation_frame();
                    }
                    follow.value(now)
                })
            })
        } else {
            0.
        };

        let tabs: Vec<AnyElement> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                self.render_tab(
                    item,
                    &ids[index],
                    index,
                    Some(index) == selected,
                    pointer,
                    window,
                )
            })
            .collect();

        let variant = self.variant;
        let content_width = self.content_width;
        let fill = self.fill;
        let tablist = div()
            .relative()
            .flex()
            .flex_none()
            .when(!content_width, |d| d.min_w_full())
            .when(follow != 0., |d| d.left(px(-follow)))
            .child(fx::probe(list_key))
            .map(|d| match variant {
                Variant::Default if fill => d.items_start(),
                Variant::Default => d.items_start().gap(px(theme::spacing(12.))),
                Variant::Settings => {
                    d.items_end()
                        .gap(px(super::copy_size::tab(16., theme::spacing(10.)).1))
                }
                Variant::Segmented => d
                    .when(!content_width, |d| d.w_full().justify_between())
                    .items_center()
                    .gap(px(theme::SPACING_UNIT))
                    .p(px(theme::spacing(1.5)))
                    .border_1()
                    .border_color(theme::secondary_border())
                    .rounded(px(theme::spacing(2.)))
                    .bg(theme::background()),
            })
            .children(indicator.map(|(x, w)| {
                match variant {
                    Variant::Default => div()
                        .absolute()
                        .bottom_0()
                        .left(px(x))
                        .w(px(w.max(0.)))
                        .h(px(3.))
                        .bg(theme::text())
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(0.), white(0.15)).blur_radius(px(8. / 2.)),
                        ])
                        .into_any_element(),
                    // the settings look draws no indicator
                    Variant::Settings => {
                        let _ = (x, w);
                        // an empty box out of the flow
                        div().absolute().into_any_element()
                    }
                    // `top / bottom: 4px`, moved to the tab's left:
                    // all from the padding box (inside the 1px border), as
                    // GPUI's insets and the list probe's box are
                    Variant::Segmented => div()
                        .absolute()
                        .top(px(theme::SPACING_UNIT))
                        .bottom(px(theme::SPACING_UNIT))
                        .left(px(x))
                        .w(px(w.max(0.)))
                        .border_1()
                        .border_color(theme::secondary_border())
                        .rounded(px(theme::SPACING_UNIT))
                        .bg(theme::surface())
                        .shadow(vec![
                            BoxShadow::new(px(0.), px(6.), black(0.16)).blur_radius(px(14. / 2.)),
                        ])
                        .into_any_element(),
                }
            }))
            .children(
                self.before_tabs
                    .map(|el| div().flex().flex_none().items_center().child(el)),
            )
            .children(tabs)
            .children(
                self.after_tabs
                    .map(|el| div().flex().flex_none().items_center().child(el)),
            );

        let list = move |content: gpui::Div| {
            div()
                .relative()
                .min_w_0()
                .overflow_hidden()
                .child(fx::probe(view_key))
                .map(|d| match variant {
                    Variant::Default => d.flex_1(),
                    Variant::Segmented if content_width => d.flex_none(),
                    Variant::Segmented => d.w_full().flex_1(),
                    Variant::Settings => d.flex_none().max_w_full(),
                })
                .flex()
                .items_start()
                .child(content)
        };
        let list =
            if variant == Variant::Settings || !self.items_focusable || !self.manage_focus_region {
                list(tablist).into_any_element()
            } else {
                let mut group = match &self.region_id {
                    Some(id) => Group::horizontal(id.clone()),
                    None => Group::horizontal(format!("tabs-region-{}", self.key)).generated(),
                }
                .auto_scroll_mode(FocusAutoScrollMode::Region);
                if let Some(overrides) = self.navigation_overrides.clone() {
                    group = group.navigation_overrides(overrides);
                }
                group.scope(|| list(tablist).into_any_element())
            };

        Some(
            div()
                .flex()
                .flex_col()
                .items_stretch()
                .map(|d| {
                    if content_width {
                        d.flex_none()
                    } else {
                        d.w_full()
                    }
                })
                .when_some(self.max_width, |d, w| d.max_w(px(w)))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(theme::spacing(12.)))
                        .when(variant == Variant::Default && !self.fill, |d| {
                            d.px(px(theme::spacing(4.)))
                        })
                        .when(variant == Variant::Settings, |d| d.justify_start())
                        .child(list)
                        .children(self.trailing_action.map(|el| {
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .when(variant == Variant::Segmented, |d| d.self_center())
                                .child(el)
                        })),
                )
                .when(variant == Variant::Default, |d| {
                    d.child(
                        div()
                            .w_full()
                            .h(px(1.))
                            .mt(px(-1.))
                            .bg(theme::secondary_border()),
                    )
                })
                .into_any_element(),
        )
    }

    fn render_tab(
        &self,
        item: &TabsItem,
        id: &str,
        index: usize,
        active: bool,
        pointer: bool,
        window: &mut Window,
    ) -> AnyElement {
        let focus_visible = self.items_focusable && nav::is_focus_visible(id);
        let select = {
            let value = item.value.clone();
            let on_change = self.on_value_change.clone();
            Handler::new(move |window, cx| on_change(&value, window, cx))
        };
        let probe = fx::probe(format!("{id}-probe"));
        // the label: the text, or the caller's element in the tab's color
        let label = |color: gpui::Rgba, window: &mut Window| -> AnyElement {
            match &item.label_element {
                Some(f) => f(
                    TabLabelState {
                        active,
                        focus_visible,
                        disabled: item.disabled,
                        color,
                    },
                    window,
                ),
                None => item.label.clone().into_any_element(),
            }
        };
        let el = match self.variant {
            Variant::Default => {
                let color = if focus_visible {
                    theme::primary()
                } else if active {
                    theme::text()
                } else {
                    theme::text_secondary()
                };
                div()
                    .id(SharedString::from(id.to_string()))
                    .relative()
                    .flex()
                    .flex_col()
                    .map(|d| {
                        if self.fill {
                            d.flex_1().flex_basis(px(0.))
                        } else {
                            d.flex_none()
                        }
                    })
                    .items_center()
                    .pb(px(theme::spacing(3.) + 3.))
                    .text_size(px(self.text_size))
                    .line_height(theme::normal_line_height(self.text_size))
                    .whitespace_nowrap()
                    .text_color(color)
                    .when(item.disabled, |d| d.opacity(0.3))
                    .transitions(|t| t.opacity(css(200, crate::theme::ease_in_out)))
                    .when(pointer && !item.disabled && !focus_visible, |d| {
                        d.hover(|s| s.text_color(theme::text()))
                    })
                    .child(probe)
                    .child(label(color, window))
            }
            Variant::Segmented => {
                let color = if focus_visible {
                    theme::primary()
                } else if active && !item.disabled {
                    theme::text()
                } else {
                    theme::text_secondary()
                };
                div()
                    .id(SharedString::from(id.to_string()))
                    .relative()
                    .flex()
                    .map(|d| {
                        if self.content_width {
                            d.flex_none()
                        } else {
                            d.flex_1().flex_basis(px(0.))
                        }
                    })
                    .items_center()
                    .justify_center()
                    .gap(px(theme::SPACING_UNIT))
                    .py(px(theme::spacing(2.)))
                    .px(px(theme::spacing(4.)))
                    .rounded(px(theme::SPACING_UNIT))
                    .text_size(px(self.text_size))
                    .line_height(theme::normal_line_height(self.text_size))
                    // the segmented tabs' 0.14px letter spacing
                    .letter_spacing(px(0.14))
                    .whitespace_nowrap()
                    .text_color(color)
                    .when(item.disabled, |d| d.opacity(0.4))
                    .when(focus_visible, |d| {
                        d.shadow(vec![
                            BoxShadow::new(px(0.), px(0.), theme::primary())
                                .spread_radius(px(1.))
                                .inset(),
                        ])
                    })
                    .transitions(|t| {
                        t.bg(css(200, crate::theme::ease_in_out))
                            .text_color(css(200, crate::theme::ease_in_out))
                    })
                    .when(pointer && !item.disabled && !focus_visible, |d| {
                        d.hover(|s| s.text_color(theme::text()).bg(white(0.03)))
                    })
                    .child(probe)
                    .child(
                        div()
                            .relative()
                            .when(self.label_fill, |d| d.w_full())
                            .child(label(color, window)),
                    )
            }
            Variant::Settings => {
                // the label scales to 1.125 from the bottom centre
                // while active, 200ms ease-in-out
                let grow = fx::level(
                    &format!("{id}-scale"),
                    active,
                    200.,
                    crate::big_picture::motion::css_ease_in_out,
                    window,
                );
                let scale = 1. + 0.125 * grow;
                let color = if active {
                    theme::text()
                } else {
                    theme::primary()
                };
                let size = super::copy_size::tab(16., 0.).0;
                div()
                    .id(SharedString::from(id.to_string()))
                    .relative()
                    .flex()
                    .flex_none()
                    .items_end()
                    .justify_center()
                    .pb(px(theme::spacing(2.)))
                    .text_size(px(size))
                    .line_height(px(size))
                    .whitespace_nowrap()
                    .font_weight(if active {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(color)
                    .opacity(if item.disabled {
                        0.2
                    } else if active {
                        1.
                    } else {
                        0.5
                    })
                    .transitions(|t| {
                        t.text_color(css(200, crate::theme::ease_in_out))
                            .opacity(css(200, crate::theme::ease_in_out))
                    })
                    .when(pointer && !item.disabled && !active, |d| {
                        d.hover(|s| s.text_color(theme::text()).opacity(0.78))
                    })
                    .child(probe)
                    .child(
                        div()
                            .transform(
                                ElementTransform::scale(scale)
                                    .origin(gpui::relative(0.5), gpui::relative(1.)),
                            )
                            .child(label(color, window)),
                    )
            }
        };
        let el = el.when(pointer && !item.disabled, |d| d.cursor_pointer());
        if !self.items_focusable || self.variant == Variant::Settings {
            crate::big_picture::dev::plain_button(&item.label, &select);
            // a plain button: a mouse press only
            return el
                .when(pointer && !item.disabled, |d| {
                    d.on_click(move |_, window, cx| {
                        (select.0)(window, cx);
                        window.refresh();
                    })
                })
                .into_any_element();
        }
        // the items' own left / right overrides, then the caller's
        let enabled: Vec<usize> = (0..self.items.len())
            .filter(|i| !self.items[*i].disabled)
            .collect();
        let mut overrides = FocusOverrides::new();
        if let Some(pos) = enabled.iter().position(|i| *i == index) {
            if pos > 0 {
                let prev = self.resolved_id(&self.items[enabled[pos - 1]]);
                overrides = overrides.with(
                    hydra_bp_nav::FocusDirection::Left,
                    FocusOverrideTarget::item(prev),
                );
            }
            if let Some(next) = enabled.get(pos + 1) {
                let next = self.resolved_id(&self.items[*next]);
                overrides = overrides.with(
                    hydra_bp_nav::FocusDirection::Right,
                    FocusOverrideTarget::item(next),
                );
            }
        }
        if let Some(extra) = item.navigation_overrides.clone() {
            for direction in [
                hydra_bp_nav::FocusDirection::Up,
                hydra_bp_nav::FocusDirection::Down,
                hydra_bp_nav::FocusDirection::Left,
                hydra_bp_nav::FocusDirection::Right,
            ] {
                if let Some(target) = extra.get(direction) {
                    overrides.set(direction, Some(target.clone()));
                }
            }
        }
        FocusItem::new(id.to_string())
            .label(item.label.to_string())
            .navigation_state(if item.disabled {
                NavigationNodeState::Disabled
            } else {
                NavigationNodeState::Active
            })
            .navigation_order(index as f64)
            .navigation_overrides(overrides)
            .on_click(select)
            .wrap(el)
            .into_any_element()
    }
}
