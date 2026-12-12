//! A dialog with a sidebar of tabs (the title over an optional cover, a
//! divider, the tab list with its sliding highlight) beside the active
//! tab's content, over a backdrop, with its own navigation layer.
//!
//! Motion: the dialog's enter / exit as `Modal` (opacity, y 24 / 16, scale
//! 0.96 / 0.98, 220ms cubic-bezier(0.22, 1, 0.36, 1)), the backdrop's 200ms
//! ease-in-out; the highlight's `y` follows the active tab over 220ms with
//! the same curve (no animation the first time), its background 160ms ease
//! (0.08 to 0.16 white while the active tab is focused); the tab labels'
//! color 160ms ease.
//!
//! The opener keeps a [`SidebarModalState`] and builds the active tab's
//! content in the closure given to [`SidebarModal::render`] (inside the
//! content's focus region). The tabs are uncontrolled unless
//! `active_tab_id` is given; `on_active_tab_change` is called on the next
//! frame (never inside the render).
//!
//! The title's `text-shadow: 0 0 20px var(--background)` is drawn
//! (`SidebarModal::title_shadow`).

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, FontWeight, ImageSource, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides, NavigationNodeState};

use super::backdrop::backdrop;
use super::modal::{ModalMotion, out_quint};
use super::{css, fx};
use crate::big_picture::motion::Tween;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::pages::library::art::{self, Made};
use crate::big_picture::theme;
use crate::theme::white;

/// The sidebar's width (16rem).
const SIDEBAR_WIDTH: f32 = 256.;
/// The tab list's top padding.
const TABS_PADDING_TOP: f32 = 16.;

/// One tab (its content is the render's closure).
pub struct SidebarModalTab {
    pub id: String,
    /// The text label (a label with more than text: `label_element`).
    pub label: SharedString,
    pub label_element: Option<AnyElement>,
    pub disabled: bool,
}

impl SidebarModalTab {
    pub fn new(id: impl Into<String>, label: impl Into<SharedString>) -> Self {
        SidebarModalTab {
            id: id.into(),
            label: label.into(),
            label_element: None,
            disabled: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn label_element(mut self, el: AnyElement) -> Self {
        self.label_element = Some(el);
        self
    }
}

/// What the opener keeps: the dialog's motion, the uncontrolled active tab
/// and the highlight.
pub struct SidebarModalState {
    pub motion: ModalMotion,
    internal_active: Option<String>,
    /// The tab focused last frame.
    focused_seen: Option<String>,
    /// The active tab's top and height in the list.
    metrics: Option<(f32, f32)>,
    indicator_y: Option<Tween>,
}

impl Default for SidebarModalState {
    fn default() -> Self {
        SidebarModalState {
            motion: ModalMotion::new(),
            internal_active: None,
            focused_seen: None,
            metrics: None,
            indicator_y: None,
        }
    }
}

impl SidebarModalState {
    /// `visible` changed (a hidden modal opens on its first tab again unless
    /// `default_active_tab_id` says otherwise).
    pub fn set_visible(&mut self, visible: bool) {
        if visible && !self.motion.visible() {
            self.internal_active = None;
            self.focused_seen = None;
            self.metrics = None;
            self.indicator_y = None;
        }
        self.motion.set_visible(visible, Instant::now());
    }

    pub fn visible(&self) -> bool {
        self.motion.visible()
    }
}

pub type OnTabChange = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Finds the opener's state from the root.
pub type Access = fn(&mut crate::big_picture::app::BigPicture) -> &mut SidebarModalState;

pub struct SidebarModal {
    /// The dialog's id (`sidebar-modal-<key>`): also its layer's, and the
    /// tab ids start with it.
    pub id: String,
    pub title: SharedString,
    pub tabs: Vec<SidebarModalTab>,
    /// Controlled active tab.
    pub active_tab_id: Option<String>,
    pub default_active_tab_id: Option<String>,
    pub on_active_tab_change: Option<OnTabChange>,
    pub content_entry_focus_id: Option<String>,
    pub cover_image: Option<String>,
    pub close_on_backdrop: bool,
    pub close_on_b: bool,
    pub on_close: Handler,
    /// Used only while uncontrolled (`active_tab_id` is None).
    pub access: Option<Access>,
    /// A page's own height for the dialog (the game settings modal's
    /// `min(42rem, 100vh - 4rem)`), within the min / max heights.
    pub height: Option<f32>,
    /// The content clips instead of scrolling (the game settings modal: its
    /// tabs scroll their own boxes).
    pub content_overflow_hidden: bool,
    /// A page's own width (the catalogue filters' `min-width: min(92vw,
    /// 72rem)`), within its `max-width`.
    pub width: Option<f32>,
    /// The title's `text-shadow: 0 0 20px var(--background)` (the default;
    /// None leaves it out).
    pub title_shadow: Option<gpui::TextShadow>,
}

fn normalize_id_segment(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

impl SidebarModal {
    /// Another `text-shadow` on the title, or none.
    pub fn title_shadow(mut self, shadow: Option<gpui::TextShadow>) -> Self {
        self.title_shadow = shadow;
        self
    }

    pub fn new(
        id: impl Into<String>,
        title: impl Into<SharedString>,
        on_close: Handler,
        access: Access,
    ) -> Self {
        SidebarModal {
            id: id.into(),
            title: title.into(),
            tabs: Vec::new(),
            active_tab_id: None,
            default_active_tab_id: None,
            on_active_tab_change: None,
            content_entry_focus_id: None,
            cover_image: None,
            close_on_backdrop: true,
            close_on_b: true,
            on_close,
            access: Some(access),
            height: None,
            content_overflow_hidden: false,
            width: None,
            title_shadow: Some(super::modal::title_shadow()),
        }
    }

    /// A modal whose active tab the opener keeps (`active_tab_id` with
    /// `on_active_tab_change`): no [`Access`] needed.
    pub fn controlled(
        id: impl Into<String>,
        title: impl Into<SharedString>,
        active_tab_id: impl Into<String>,
        on_close: Handler,
    ) -> Self {
        SidebarModal {
            id: id.into(),
            title: title.into(),
            tabs: Vec::new(),
            active_tab_id: Some(active_tab_id.into()),
            default_active_tab_id: None,
            on_active_tab_change: None,
            content_entry_focus_id: None,
            cover_image: None,
            close_on_backdrop: true,
            close_on_b: true,
            on_close,
            access: None,
            height: None,
            content_overflow_hidden: false,
            width: None,
            title_shadow: Some(super::modal::title_shadow()),
        }
    }

    pub fn tab_focus_id(&self, tab_id: &str) -> String {
        let segment = if tab_id.is_empty() {
            "untitled"
        } else {
            tab_id
        };
        format!("{}-tab-{}", self.id, normalize_id_segment(segment))
    }

    pub fn tabs_region_id(&self) -> String {
        format!("{}-tabs", self.id)
    }

    pub fn content_region_id(&self) -> String {
        format!("{}-content", self.id)
    }

    /// The portal, while it is shown (built where the opener renders, drawn
    /// over the window: wrap it in [`super::window_portal`] from a page).
    /// `content(active_tab_id, window)` builds the active tab's content.
    pub fn render(
        self,
        state: &mut SidebarModalState,
        window: &mut Window,
        content: impl FnOnce(&str, &mut Window) -> AnyElement,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        let motion = &state.motion;
        if !motion.mounted(now) {
            return None;
        }
        if motion.running(now) {
            window.request_animation_frame();
        }
        // HYDRA_BP_TRACE=modal: the sidebar modal's presence on every frame,
        // as `Modal` traces its own (`bp trace modal <layer> <prop> t= v=`)
        if crate::big_picture::dev::trace_on("modal") {
            let id = &self.id;
            crate::big_picture::dev::trace("modal", &format!("{id} opacity"), motion.opacity(now));
            crate::big_picture::dev::trace("modal", &format!("{id} y"), motion.y(now));
            crate::big_picture::dev::trace("modal", &format!("{id} scale"), motion.scale(now));
            crate::big_picture::dev::trace(
                "modal",
                &format!("{id} backdrop"),
                motion.backdrop(now),
            );
        }
        let exiting = motion.exiting(now);
        let visible = motion.visible();
        let pointer = nav::pointer_events();

        // the active tab: the controlled one, the internal one, else the
        // first enabled tab
        let first_enabled = self
            .tabs
            .iter()
            .find(|t| !t.disabled)
            .or(self.tabs.first())
            .map(|t| t.id.clone());
        if state.internal_active.is_none() {
            state.internal_active = self
                .default_active_tab_id
                .clone()
                .or_else(|| self.active_tab_id.clone())
                .or_else(|| first_enabled.clone());
        }
        let resolved = self
            .active_tab_id
            .clone()
            .or_else(|| state.internal_active.clone());
        let active = self
            .tabs
            .iter()
            .find(|t| Some(&t.id) == resolved.as_ref() && !t.disabled)
            .map(|t| t.id.clone())
            .or_else(|| first_enabled.clone());
        let active_focus_id = active.as_deref().map(|id| self.tab_focus_id(id));

        // a tab that gains the focus becomes active
        let focused_tab = self
            .tabs
            .iter()
            .find(|t| nav::is_focused(&self.tab_focus_id(&t.id)))
            .map(|t| (t.id.clone(), t.disabled));
        let gained = match (&focused_tab, &state.focused_seen) {
            (Some((id, _)), Some(seen)) => id != seen,
            (Some(_), None) => true,
            _ => false,
        };
        state.focused_seen = focused_tab.as_ref().map(|(id, _)| id.clone());
        let mut change: Option<String> = None;
        if gained
            && let Some((id, disabled)) = &focused_tab
            && !disabled
            && Some(id) != active.as_ref()
        {
            change = Some(id.clone());
        }
        let active = match &change {
            Some(id) if self.active_tab_id.is_none() => {
                state.internal_active = Some(id.clone());
                Some(id.clone())
            }
            _ => active,
        };
        if let Some(id) = change
            && let Some(f) = self.on_active_tab_change.clone()
        {
            window.on_next_frame(move |window, cx| f(&id, window, cx));
        }
        let active_focus_id = active
            .as_deref()
            .map(|id| self.tab_focus_id(id))
            .or(active_focus_id);
        let active_focused = active_focus_id.as_deref().is_some_and(nav::is_focused);

        // the active tab's top and height in the list, measured after
        // layout (the frame before)
        let tabs_key = format!("{}-tabs-box", self.id);
        let metrics = active.as_deref().and_then(|id| {
            let tab = fx::bounds(&format!("{}-box", self.tab_focus_id(id)))?;
            let list = fx::bounds(&tabs_key)?;
            Some((
                (f32::from(tab.origin.y) - f32::from(list.origin.y)).round(),
                f32::from(tab.size.height).round(),
            ))
        });
        if metrics != state.metrics {
            state.metrics = metrics;
            if let Some((top, _)) = metrics {
                match &mut state.indicator_y {
                    // no animation the first time
                    None => state.indicator_y = Some(Tween::new(top, 220., out_quint)),
                    Some(y) => y.set(top, now),
                }
            }
        }
        let indicator = state.metrics.map(|(_, height)| {
            let y = state.indicator_y.as_ref().map_or(0., |t| t.value(now));
            if state.indicator_y.as_ref().is_some_and(|t| t.running(now)) {
                window.request_animation_frame();
            }
            div()
                .id(SharedString::from(format!("{}-indicator", self.id)))
                .absolute()
                .top(px(y))
                .left_0()
                .right_0()
                .h(px(height))
                .bg(white(0.08))
                .when(active_focused, |d| d.bg(white(0.16)))
                .transitions(|t| t.bg(css(160, crate::theme::ease)))
        });

        let id = self.id.clone();
        let layer_id = self.id.clone();
        let tabs_region = self.tabs_region_id();
        let content_region = self.content_region_id();
        let on_close = self.on_close.clone();
        let scale = window.scale_factor();
        let height = self.height;
        let content_overflow_hidden = self.content_overflow_hidden;
        let width_override = self.width;

        Some(nav::elements::without_region(|| {
            // B closes the top-most modal (swallowed while it leaves)
            let mut actions = ScreenActions::default();
            if exiting {
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, _| {})));
            } else if visible && self.close_on_b {
                let on_close = on_close.clone();
                let layer = layer_id.clone();
                actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                    move |window, cx| {
                        if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                            (on_close.0)(window, cx);
                        }
                    },
                )));
            }
            nav::screen_actions(format!("sidebar-modal-back-{layer_id}"), actions);

            // the dialog is the layer's root region
            let mut layer = Layer::new(layer_id.clone())
                .generated()
                .root_region(layer_id.clone());
            if let Some(initial) = &active_focus_id {
                layer = layer.initial_focus(initial.clone());
            }
            let (sidebar, body) = layer.scope(|| {
                // the tab list: right goes to the content
                let tabs_overrides = FocusOverrides::new().with(
                    FocusDirection::Right,
                    if active.is_some() {
                        FocusOverrideTarget::Region {
                            region_id: content_region.clone(),
                            entry_direction: Some(FocusDirection::Right),
                            initial_focus_id: self.content_entry_focus_id.clone(),
                            prefer_remembered_focus: Some(true),
                        }
                    } else {
                        FocusOverrideTarget::Block
                    },
                );
                let tab_list = Group::vertical(tabs_region.clone())
                    .navigation_overrides(tabs_overrides)
                    .scope(|| {
                        let buttons: Vec<AnyElement> = self
                            .tabs
                            .into_iter()
                            .map(|tab| {
                                let focus_id = format!("{id}-tab-{}", {
                                    let seg = if tab.id.is_empty() {
                                        "untitled"
                                    } else {
                                        &tab.id
                                    };
                                    normalize_id_segment(seg)
                                });
                                let is_active = Some(&tab.id) == active.as_ref();
                                // the internal tab (when uncontrolled),
                                // then `on_active_tab_change`
                                let activate = {
                                    let tab_id = tab.id.clone();
                                    let on_change = self.on_active_tab_change.clone();
                                    let access = self.access;
                                    let controlled = self.active_tab_id.is_some();
                                    Handler::new(move |window, cx| {
                                        if !controlled
                                            && let Some(access) = access
                                            && let Some(root) = crate::big_picture::root()
                                        {
                                            let tab_id = tab_id.clone();
                                            root.update(cx, |root, cx| {
                                                access(root).internal_active = Some(tab_id);
                                                cx.notify();
                                            });
                                        }
                                        if let Some(f) = &on_change {
                                            f(&tab_id, window, cx);
                                        }
                                    })
                                };
                                let button = div()
                                    .id(SharedString::from(focus_id.clone()))
                                    .relative()
                                    .w_full()
                                    .min_w_0()
                                    .min_h(px(48.))
                                    .py(px(16.))
                                    .px(px(24.))
                                    .overflow_hidden()
                                    .text_size(px(14.))
                                    .line_height(px(14. * 1.2))
                                    .text_color(if is_active {
                                        theme::text()
                                    } else {
                                        theme::text_secondary()
                                    })
                                    .transitions(|t| t.text_color(css(160, crate::theme::ease)))
                                    .when(tab.disabled, |d| d.opacity(0.45))
                                    .when(pointer && !tab.disabled, |d| {
                                        d.cursor_pointer().hover(|s| s.text_color(theme::text()))
                                    })
                                    .child(fx::probe(format!("{focus_id}-box")))
                                    .child(match tab.label_element {
                                        Some(el) => el,
                                        None => div().child(tab.label.clone()).into_any_element(),
                                    });
                                FocusItem::new(focus_id)
                                    .label(tab.label.to_string())
                                    .navigation_state(if tab.disabled {
                                        NavigationNodeState::Disabled
                                    } else {
                                        NavigationNodeState::Active
                                    })
                                    .primary(activate.clone())
                                    .on_click(activate)
                                    .wrap(button)
                                    .into_any_element()
                            })
                            .collect();
                        div()
                            .id(SharedString::from(format!("{id}-tabs")))
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .pt(px(TABS_PADDING_TOP))
                            .overflow_y_scroll()
                            .child(nav::elements::region_probe(&tabs_region))
                            .child(fx::probe(tabs_key.clone()))
                            .children(indicator)
                            .children(buttons)
                    });

                // the header (with the cover) and the title. The cover is
                // the column's width at its natural height, top aligned,
                // clipped to the header
                let cover = self
                    .cover_image
                    .as_deref()
                    .filter(|u| !u.is_empty())
                    .map(|url| {
                        let picture = natural_width_cover(url, SIDEBAR_WIDTH, scale);
                        div()
                            .absolute()
                            .inset_0()
                            .overflow_hidden()
                            .children(picture.image().map(|image| {
                                let size = image.size(0);
                                img(ImageSource::Render(image))
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .w(px(size.width.0 as f32 / scale))
                                    .h(px(size.height.0 as f32 / scale))
                                    // the dialog's rounded corner clips it
                                    .rounded_tl(px(theme::spacing(3.) - 1.))
                            }))
                            .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(
                                    crate::theme::with_alpha(theme::background(), 0.),
                                    0.,
                                ),
                                gpui::linear_color_stop(theme::background(), 1.),
                            )))
                    });
                let sidebar = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(SIDEBAR_WIDTH))
                    .min_w_0()
                    .min_h_0()
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .overflow_hidden()
                            .children(cover)
                            .child(
                                div()
                                    .relative()
                                    .min_w_0()
                                    .p(px(theme::spacing(6.)))
                                    .text_color(theme::text())
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .line_height(px(16. * 1.2))
                                    .when_some(self.title_shadow, |d, shadow| d.text_shadow(shadow))
                                    .child(self.title.clone()),
                            ),
                    )
                    .child(div().flex_none().h(px(1.)).mx(px(24.)).bg(white(0.14)))
                    .child(tab_list);

                // the content: left goes back to the active tab
                let content_overrides = FocusOverrides::new().with(
                    FocusDirection::Left,
                    match &active_focus_id {
                        Some(focus) => FocusOverrideTarget::Region {
                            region_id: tabs_region.clone(),
                            entry_direction: Some(FocusDirection::Left),
                            initial_focus_id: Some(focus.clone()),
                            prefer_remembered_focus: Some(true),
                        },
                        None => FocusOverrideTarget::Block,
                    },
                );
                let body = Group::vertical(content_region.clone())
                    .navigation_overrides(content_overrides)
                    .scope(|| {
                        let inner = active.as_deref().map(|tab| content(tab, window));
                        div()
                            .id(SharedString::from(format!("{id}-content")))
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .gap(px(16.))
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .grayscale_text()
                            .map(|d| {
                                if content_overflow_hidden {
                                    d.overflow_hidden()
                                } else {
                                    d.overflow_y_scroll()
                                }
                            })
                            .bg(theme::surface())
                            .child(nav::elements::region_probe(&content_region))
                            .children(inner)
                    });
                (sidebar, body)
            });

            let opacity = motion.opacity(now);
            let viewport = window.viewport_size();
            let (viewport_w, viewport_h) = (f32::from(viewport.width), f32::from(viewport.height));
            // width: min(92vw, 64rem); min-height: min(42rem, 100vh - 4rem);
            // max-height: min(100%, 100vh - 4rem) inside the 12px padding
            let width = width_override.unwrap_or((viewport_w * 0.92).min(1024.));
            let min_h = 672f32.min(viewport_h - 64.);
            let max_h = (viewport_h - 24.).min(viewport_h - 64.);
            // the dialog is a layer of its own (its motion): its text is
            // drawn grayscale
            let aside = div()
                .id(SharedString::from(id.clone()))
                .grayscale_text()
                .relative()
                .flex()
                .overflow_hidden()
                .w(px(width))
                .min_h(px(min_h))
                .max_h(px(max_h))
                .when_some(height, |d, h| d.h(px(h.max(min_h).min(max_h))))
                .rounded(px(theme::spacing(3.)))
                .bg(theme::background())
                .border_1()
                .border_color(theme::secondary())
                .text_color(theme::text())
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(24.), crate::big_picture::theme::black(0.55))
                        .blur_radius(px(80. / 2.)),
                ])
                .opacity(opacity)
                .when(opacity < 1., |d| d.opacity_group())
                .transform(
                    gpui::ElementTransform::translate(px(0.), px(motion.y(now)))
                        .then_scale(motion.scale(now)),
                )
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(sidebar)
                .child(body);

            let close_on_backdrop = self.close_on_backdrop && visible;
            backdrop(motion.backdrop(now), None)
                .id(SharedString::from(format!("backdrop-{layer_id}")))
                .when(close_on_backdrop, |d| {
                    let on_close = on_close.clone();
                    let layer = layer_id.clone();
                    d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                        if nav::active_layer_id().as_deref() == Some(layer.as_str()) {
                            (on_close.0)(window, cx);
                        }
                    })
                })
                .occlude()
                .child(aside)
                .into_any_element()
        }))
    }
}

/// The picture at `width` CSS px wide and its natural aspect, resampled
/// with `art`.
fn natural_width_cover(url: &str, width: f32, scale: f32) -> art::Art {
    let device_w = (width * scale).round() as u32;
    art::picture(
        &format!("bp-sidebar-modal-cover:{device_w}:{url}"),
        url,
        move |image| {
            let (iw, ih) = (image.width().max(1) as f64, image.height().max(1) as f64);
            let s = device_w as f64 / iw;
            let h = ((ih * s).round() as u32).max(1);
            Made::from(art::chromium_resample(
                &image.to_rgba8(),
                device_w,
                h,
                s,
                0.,
                0.,
            ))
        },
    )
}
