//! A context menu: 240px wide with 50px rows, opened at a point and kept
//! 16px inside the window, in a navigation layer of its own (a portal,
//! z-index 1100). B, Escape or a press outside close it; picking an item
//! runs it, closes the menu and gives the focus back to `restore_focus_id`
//! on the next frame.
//!
//! The owner keeps whether it is open and calls [`opened`] when it opens
//! (the "select" cue).

use gpui::{
    AnyElement, BoxShadow, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point, prelude::*, px,
};
use hydra_bp_nav::NavigationNodeState;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};

use super::{css, icon};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme::{black, rgba8, white};

/// How far the menu stays inside the window.
const VIEWPORT_PADDING: f32 = 16.;
/// The menu's width.
pub const WIDTH: f32 = 240.;
/// A row's height.
pub const ROW_HEIGHT: f32 = 50.;

/// One row of the menu.
pub struct ContextMenuItem {
    pub id: String,
    pub label: SharedString,
    /// A phosphor icon and its size.
    pub icon: Option<(&'static str, f32)>,
    pub disabled: bool,
    pub danger: bool,
    /// Gives the focus back when the menu closes (default true).
    pub restore_focus_on_close: bool,
    pub on_select: Option<Handler>,
    /// An icon from `assets/icons` (an octicon, such as the download icon)
    /// in place of a phosphor `bp-` icon: name and size.
    pub icon_asset: Option<(&'static str, f32)>,
}

impl ContextMenuItem {
    pub fn new(id: impl Into<String>, label: impl Into<SharedString>) -> Self {
        ContextMenuItem {
            id: id.into(),
            label: label.into(),
            icon: None,
            disabled: false,
            danger: false,
            restore_focus_on_close: true,
            on_select: None,
            icon_asset: None,
        }
    }

    /// See [`ContextMenuItem::icon_asset`].
    pub fn icon_asset(mut self, name: &'static str, size: f32) -> Self {
        self.icon_asset = Some((name, size));
        self
    }

    pub fn icon(mut self, name: &'static str, size: f32) -> Self {
        self.icon = Some((name, size));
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

    pub fn restore_focus_on_close(mut self, restore: bool) -> Self {
        self.restore_focus_on_close = restore;
        self
    }

    pub fn on_select(mut self, handler: Handler) -> Self {
        self.on_select = Some(handler);
        self
    }
}

/// The menu's region id: `context-menu-region-<key>`, `key` being the
/// owner's stable id.
pub fn region_id(key: &str) -> String {
    format!("context-menu-region-{key}")
}

/// An item's focus id: `<region id>-<item id>`.
pub fn item_focus_id(key: &str, item_id: &str) -> String {
    format!("{}-{item_id}", region_id(key))
}

/// The menu just opened: plays the select cue.
pub fn opened() {
    nav::audio::play(nav::audio::Cue::Select);
}

/// An open context menu.
pub struct ContextMenu {
    /// The owner's stable id.
    pub key: String,
    pub items: Vec<ContextMenuItem>,
    /// Where it opens, before it is kept inside the window.
    pub position: (f32, f32),
    pub on_close: Handler,
    pub restore_focus_id: Option<String>,
}

/// Closes the menu (`on_close`), then, when `restore` is set, gives the
/// focus back once the menu is gone.
fn close_handler(on_close: Handler, restore_focus_id: Option<String>, restore: bool) -> Handler {
    Handler::new(move |window, cx| {
        (on_close.0)(window, cx);
        if restore && let Some(id) = restore_focus_id.clone() {
            // the frame that unmounts the menu, then the next
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |window, _| {
                    nav::set_focus(&id, window);
                });
            });
        }
    })
}

impl ContextMenu {
    /// The portal (build it where the owner has it in the tree).
    pub fn render(self, window: &mut Window) -> AnyElement {
        self.render_sized(WIDTH, ROW_HEIGHT, 14., window)
    }

    /// [`ContextMenu::render`] with text to read from a sofa.
    pub fn render_large(self, window: &mut Window) -> AnyElement {
        let sizes = super::tv_dialog::Sizes::of(window);
        self.render_sized(sizes.small * 14., sizes.button, sizes.small, window)
    }

    fn render_sized(
        self,
        width: f32,
        row_height: f32,
        text: f32,
        window: &mut Window,
    ) -> AnyElement {
        let region = region_id(&self.key);
        let close = close_handler(self.on_close.clone(), self.restore_focus_id.clone(), true);

        // the measured menu, kept inside the window
        let viewport = window.viewport_size();
        let height = self.items.len() as f32 * row_height + 2.;
        let max_x = f32::from(viewport.width) - width - VIEWPORT_PADDING;
        let max_y = f32::from(viewport.height) - height - VIEWPORT_PADDING;
        let x = VIEWPORT_PADDING.max(self.position.0.min(max_x));
        let y = VIEWPORT_PADDING.max(self.position.1.min(max_y));
        let initial = self
            .items
            .iter()
            .find(|item| !item.disabled)
            .map(|item| format!("{region}-{}", item.id));

        // B closes the menu and gives the focus back
        let mut actions = ScreenActions::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(close.clone()));
        nav::screen_actions(format!("{region}-back"), actions);

        let pointer = nav::pointer_events();
        let on_close = self.on_close.clone();
        let restore_focus_id = self.restore_focus_id.clone();
        let element = nav::elements::without_region(|| {
            let mut layer = Layer::new(format!("{region}-layer"))
                .generated()
                .root_region(region.clone());
            if let Some(initial) = &initial {
                layer = layer.initial_focus(initial.clone());
            }
            layer.scope(|| {
                Group::vertical(region.clone()).scope(|| {
                    let rows: Vec<AnyElement> = self
                        .items
                        .into_iter()
                        .map(|mut item| {
                            // the label goes through the exact-text
                            // translation
                            item.label = super::exact(&item.label);
                            let focus_id = format!("{region}-{}", item.id);
                            let focus_visible = nav::is_focus_visible(&focus_id);
                            let color = if item.danger {
                                rgba8(0xe1, 0x1d, 0x48, 1.)
                            } else {
                                rgba8(0xce, 0xce, 0xce, 1.)
                            };
                            // picking an item: run `on_select`, then close
                            let select = {
                                let run = item.on_select.clone();
                                let close = close_handler(
                                    on_close.clone(),
                                    restore_focus_id.clone(),
                                    item.restore_focus_on_close,
                                );
                                let disabled = item.disabled;
                                Handler::new(move |window, cx| {
                                    if disabled {
                                        return;
                                    }
                                    if let Some(run) = &run {
                                        (run.0)(window, cx);
                                    }
                                    (close.0)(window, cx);
                                })
                            };
                            let hover_id = focus_id.clone();
                            let row = div()
                                .id(SharedString::from(focus_id.clone()))
                                .relative()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .w_full()
                                .min_h(px(row_height))
                                .px(px(16.))
                                .text_color(color)
                                .text_size(px(text))
                                .font_weight(gpui::FontWeight::NORMAL)
                                .line_height(px(if text > 14. { text * 1.3 } else { text }))
                                // focus-visible
                                .when(focus_visible, |d| d.bg(white(0.08)))
                                .transitions(|t| {
                                    t.bg(css(180, crate::theme::ease))
                                        .text_color(css(180, crate::theme::ease))
                                        .opacity(css(180, crate::theme::ease))
                                })
                                .when(item.disabled, |d| d.opacity(0.45))
                                // the pointer over a row focuses it
                                .when(pointer && !item.disabled, |d| {
                                    d.cursor_pointer().on_hover(move |hovered, window, _| {
                                        if *hovered {
                                            nav::set_focus(&hover_id, window);
                                        }
                                    })
                                })
                                .child(
                                    // the icon and the label
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.))
                                        .w_full()
                                        .min_w_0()
                                        .children(item.icon.map(|(name, size)| {
                                            div()
                                                .flex()
                                                .flex_none()
                                                .items_center()
                                                .justify_center()
                                                .child(icon(name, size, color))
                                        }))
                                        .children(item.icon_asset.map(|(name, size)| {
                                            div()
                                                .flex()
                                                .flex_none()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    gpui::svg()
                                                        .path(crate::assets::icon(name))
                                                        .pixel_exact()
                                                        .size(px(size))
                                                        .flex_none()
                                                        .text_color(color),
                                                )
                                        }))
                                        .child(
                                            div()
                                                .min_w_0()
                                                .overflow_hidden()
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .child(item.label.clone()),
                                        ),
                                );
                            let mut focus = FocusItem::new(focus_id)
                                .label(item.label.to_string())
                                .primary(select.clone());
                            if item.disabled {
                                focus = focus.navigation_state(NavigationNodeState::Disabled);
                            } else {
                                focus = focus.on_click(select);
                            }
                            focus.wrap(row).into_any_element()
                        })
                        .collect();
                    // the menu's labels are drawn grayscale (a popup layer
                    // over the page)
                    div()
                        .id(SharedString::from(format!("{region}-menu")))
                        .grayscale_text()
                        .relative()
                        .w(px(width))
                        .overflow_hidden()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(white(0.05))
                        .bg(rgba8(0x0e, 0x0e, 0x0e, 1.))
                        .shadow(vec![
                            BoxShadow::new(px(4.), px(4.), black(0.6)).blur_radius(px(16. / 2.)),
                        ])
                        .child(nav::elements::region_probe(&region))
                        .child(div().flex().flex_col().w_full().children(rows))
                })
            })
        });
        // a press inside reaches nothing under the menu
        let menu = div()
            .w(px(width))
            .map(crate::overlay::block_presses)
            .on_mouse_move(|event, window, _| {
                nav::input::pointer_activity(event.position, window);
            })
            .capture_any_mouse_down(|event, window, _| {
                nav::input::pointer_activity(event.position, window);
            })
            // a press outside closes the menu and gives the focus back
            .on_mouse_down_out(move |_, window, cx| (close.0)(window, cx))
            .child(element);
        // the wheel doesn't scroll the page under an open menu
        let scroll_lock = div()
            .id(SharedString::from(format!("{region}-scroll-lock")))
            .absolute()
            .inset_0()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation());
        deferred(
            div()
                .absolute()
                .inset_0()
                .child(scroll_lock)
                .child(anchored().position(point(px(x), px(y))).child(menu)),
        )
        .priority(3)
        .into_any_element()
    }
}
