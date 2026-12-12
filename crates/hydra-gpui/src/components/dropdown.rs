//! The dropdown menu: a list of items next to its trigger, drawn with the
//! shared menu surface (`components::menu_surface`: its box, rows and
//! motion). Modal: a press outside or Escape closes it. One menu at a time,
//! shown from anywhere with `show` (an action menu, at least 200px wide) or
//! `show_filter` (a choice menu, at least as wide as its trigger). Past
//! 360px (or 60% of the window) the rows scroll.
//!
//! The keyboard (`components::menu_keys`): opened from the keyboard, the
//! first item is highlighted; Up / Down move the highlight (looping), Home /
//! End / PageUp / PageDown jump to the ends, typing a label's first letters
//! moves to it, Enter / Space pick, Tab does nothing. The pointer
//! highlights the item under it. Closing hands the focus back to where it
//! was when the menu opened (the trigger).

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Global, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px,
};

use hydra_analytics::Input;

use crate::components::menu_keys::{MenuKey, MenuKeys};
pub use crate::components::menu_surface::Align;
use crate::components::menu_surface::{self, Lead, Motion, Row, Trail};

#[derive(Clone)]
pub struct Item {
    pub id: &'static str,
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub disabled: bool,
    /// The current choice: the check takes the icon's place.
    pub checked: bool,
    /// A count after the label (the achievements page's select).
    pub count: Option<SharedString>,
    /// A picture in place of the icon (a user's 16px avatar).
    pub image: Option<std::sync::Arc<gpui::RenderImage>>,
    /// The icon keeps its own colors (an img, not a one-color mask): the
    /// classics gamepad's gradient.
    pub color_icon: bool,
    /// `dropdown-menu__item--danger`: red, like the context menu's
    /// destructive items (the port page's Uninstall).
    pub danger: bool,
}

impl Item {
    pub fn new(id: &'static str, label: impl Into<SharedString>, icon: &'static str) -> Self {
        Item {
            id,
            label: label.into(),
            icon: Some(icon),
            disabled: false,
            checked: false,
            count: None,
            image: None,
            color_icon: false,
            danger: false,
        }
    }

    /// The item in red.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// The icon drawn in its own colors (the classics icon's gradient
    /// stroke).
    pub fn color_icon(mut self) -> Self {
        self.color_icon = true;
        self
    }

    /// A user's picture instead of the icon (the icon stays when there's none).
    pub fn image(mut self, image: Option<std::sync::Arc<gpui::RenderImage>>) -> Self {
        self.image = image;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn count(mut self, count: impl ToString) -> Self {
        self.count = Some(count.to_string().into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

type OnChoose = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

struct Open {
    items: Vec<Item>,
    anchor: Bounds<Pixels>,
    align: Align,
    on_choose: OnChoose,
    motion: Motion,
    /// A choice menu: at least as wide as its trigger.
    match_trigger: bool,
    /// The menu's measured size (placement needs it; first frame guesses).
    size: Rc<std::cell::Cell<Option<gpui::Size<Pixels>>>>,
    /// The highlight (the keyboard's or the pointer's) and the typeahead.
    keys: MenuKeys,
    /// Set on the first frame: the focus to give back.
    opened: Option<Option<FocusHandle>>,
}

pub struct Dropdowns {
    current: Option<Open>,
    focus: FocusHandle,
}

struct DropdownGlobal(Entity<Dropdowns>);

impl Global for DropdownGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| Dropdowns {
        current: None,
        focus: cx.focus_handle(),
    });
    cx.set_global(DropdownGlobal(entity));
}

/// The layer the shell draws at window level.
pub fn entity(cx: &App) -> Option<Entity<Dropdowns>> {
    cx.try_global::<DropdownGlobal>().map(|g| g.0.clone())
}

/// Open `items` next to `anchor` (window coordinates); `on_choose` gets the
/// item's id.
pub fn show(
    items: Vec<Item>,
    anchor: Bounds<Pixels>,
    align: Align,
    on_choose: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    open_menu(items, anchor, align, false, on_choose, cx);
}

/// A choice menu under `anchor` (its trigger), at least as wide as it.
pub fn show_filter(
    items: Vec<Item>,
    anchor: Bounds<Pixels>,
    on_choose: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    show_filter_aligned(items, anchor, Align::Start, on_choose, cx);
}

pub fn show_filter_aligned(
    items: Vec<Item>,
    anchor: Bounds<Pixels>,
    align: Align,
    on_choose: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    open_menu(items, anchor, align, true, on_choose, cx);
}

fn open_menu(
    items: Vec<Item>,
    anchor: Bounds<Pixels>,
    align: Align,
    match_trigger: bool,
    on_choose: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |d, cx| {
        d.current = Some(Open {
            items,
            anchor,
            align,
            on_choose: Rc::new(on_choose),
            motion: Motion::opening(Instant::now()),
            match_trigger,
            size: Rc::new(std::cell::Cell::new(None)),
            keys: MenuKeys::default(),
            opened: None,
        });
        cx.notify();
    });
}

/// The anchor of the open menu (a trigger shows its open state).
pub fn open_anchor(cx: &App) -> Option<Bounds<Pixels>> {
    entity(cx).and_then(|e| {
        e.read(cx)
            .current
            .as_ref()
            .filter(|o| !o.motion.closing())
            .map(|o| o.anchor)
    })
}

pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| {
        e.read(cx)
            .current
            .as_ref()
            .is_some_and(|o| !o.motion.closing())
    })
}

impl Dropdowns {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.current.as_mut().filter(|o| !o.motion.closing()) {
            // the focus goes back to the trigger
            if let Some(Some(handle)) = open.opened.take() {
                window.focus(&handle, cx);
            }
            // it fades out over the page, no longer taking input
            open.motion.close(Instant::now());
        }
        cx.notify();
    }

    /// Picks item `index` (a click, or Enter / Space on the highlight).
    fn choose(&mut self, index: usize, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.current.as_ref().filter(|o| !o.motion.closing()) else {
            return;
        };
        let Some(item) = open.items.get(index).filter(|item| !item.disabled) else {
            return;
        };
        let (id, on_choose) = (item.id, open.on_choose.clone());
        if hydra_analytics::sends_usage() {
            crate::services::analytics::used(crate::analytics_names::menu_item(id), input);
        }
        self.close(window, cx);
        on_choose(id, window, cx);
    }

    /// The menu keys (`menu_keys`, looping); true when handled.
    fn key(
        &mut self,
        key: &str,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(open) = self.current.as_mut().filter(|o| !o.motion.closing()) else {
            return false;
        };
        let items: Vec<(&str, bool)> = open
            .items
            .iter()
            .map(|item| (item.label.as_ref(), !item.disabled))
            .collect();
        match open.keys.key(key, text, &items, true) {
            MenuKey::Pick(index) => self.choose(index, Input::Keyboard, window, cx),
            MenuKey::Moved => cx.notify(),
            MenuKey::Handled => {}
            MenuKey::Unhandled => return false,
        }
        true
    }
}

impl Render for Dropdowns {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self
            .current
            .as_ref()
            .is_some_and(|o| o.motion.finished(now))
        {
            self.current = None;
        }
        let Some(open) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let closing = open.motion.closing();
        let t = open.motion.value(now);
        if open.motion.running(now) {
            window.request_animation_frame();
        }
        if !closing {
            // the first frame: the focus to hand back (taken before the menu
            // takes it), and the first item highlighted when the keyboard
            // opened it
            if let Some(open) = self.current.as_mut()
                && open.opened.is_none()
            {
                let before = window.focused(cx).filter(|handle| *handle != self.focus);
                open.opened = Some(before);
                let keyboard = window.last_input_was_keyboard();
                open.keys
                    .open(keyboard, open.items.iter().map(|item| !item.disabled));
            }
            if !self.focus.is_focused(window) {
                window.focus(&self.focus, cx);
            }
        }
        let Some(open) = self.current.as_ref() else {
            return div().into_any_element();
        };
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let size = open.size.get();
        let measured = size.is_some();
        let (mw, mh) = size.map_or((menu_surface::MIN_WIDTH, 0.0), |s| {
            (f32::from(s.width), f32::from(s.height))
        });
        let place = menu_surface::below_trigger(open.anchor, mw, mh, open.align, vw, vh);
        let size_cell = open.size.clone();
        let highlight = open.keys.highlight;
        // one leading slot for the whole menu: icons, pictures or the check
        // orb (a menu with a checked item marks a choice on every row)
        let choice = open.items.iter().any(|item| item.checked);
        let has_lead = choice
            || open
                .items
                .iter()
                .any(|item| item.icon.is_some() || item.image.is_some());
        let rows: Vec<gpui::AnyElement> = open
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let lead = if let Some(image) = item.image.clone() {
                    Lead::Image(image)
                } else if let Some(glyph) = item.icon {
                    if item.color_icon {
                        Lead::ColorIcon(glyph)
                    } else {
                        Lead::Icon(glyph)
                    }
                } else if has_lead {
                    Lead::Blank
                } else {
                    Lead::None
                };
                let mut r = Row::new(item.label.clone())
                    .lead(lead)
                    .highlighted(highlight == Some(i))
                    .danger(item.danger)
                    .disabled(item.disabled);
                if choice {
                    r = r.checked(item.checked);
                }
                if let Some(count) = item.count.clone() {
                    r = r.trail(Trail::Count(count));
                }
                let el = menu_surface::row(SharedString::from(format!("dropdown-item-{i}")), r);
                if closing || item.disabled {
                    return el.into_any_element();
                }
                el
                    // the item under the pointer takes the highlight
                    .on_hover(
                        cx.listener(move |d: &mut Dropdowns, hovered: &bool, _, cx| {
                            if let Some(open) = d.current.as_mut()
                                && open.keys.hover(i, *hovered)
                            {
                                cx.notify();
                            }
                        }),
                    )
                    .on_click(cx.listener(
                        move |d: &mut Dropdowns, ev: &gpui::ClickEvent, window, cx| {
                            let input = if ev.is_keyboard() {
                                Input::Keyboard
                            } else {
                                Input::Mouse
                            };
                            d.choose(i, input, window, cx);
                        },
                    ))
                    .into_any_element()
            })
            .collect();
        let min_w = if open.match_trigger {
            f32::from(open.anchor.size.width)
        } else {
            menu_surface::MIN_WIDTH
        };
        let menu = menu_surface::surface(
            "dropdown-menu",
            if measured { t } else { 0.0 },
            closing,
            place.origin,
        )
        .absolute()
        .left(px(place.x))
        .top(px(place.y))
        .min_w(px(min_w))
        .max_w(px(
            menu_surface::MAX_WIDTH.min(vw - 2.0 * menu_surface::MARGIN)
        ))
        .when(!closing, |d| {
            d.occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        })
        .child(
            div()
                .id("dropdown-rows")
                .flex()
                .flex_col()
                .max_h(px(menu_surface::MAX_HEIGHT.min(vh * 0.6)))
                .overflow_y_scroll()
                .children(rows),
        )
        .child(
            canvas(
                move |b, _, _| {
                    if size_cell.get() != Some(b.size) {
                        size_cell.set(Some(b.size));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        if !measured {
            // placed once its size is known (the next frame)
            window.request_animation_frame();
            cx.notify();
        }
        if closing {
            // fading out over the page: no input, no focus
            return div()
                .id("dropdown-layer")
                .absolute()
                .inset_0()
                .child(menu)
                .into_any_element();
        }
        div()
            .id("dropdown-layer")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            // Tab does nothing
            .on_action(|_: &crate::components::focus::FocusNext, _, _| {})
            .on_action(|_: &crate::components::focus::FocusPrevious, _, _| {})
            .on_key_down(
                cx.listener(|d: &mut Dropdowns, ev: &KeyDownEvent, window, cx| {
                    let key = ev.keystroke.key.as_str();
                    let plain = !ev.keystroke.modifiers.control
                        && !ev.keystroke.modifiers.alt
                        && !ev.keystroke.modifiers.platform;
                    if key == "escape" {
                        d.close(window, cx);
                        cx.stop_propagation();
                    } else if plain && d.key(key, ev.keystroke.key_char.as_deref(), window, cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|d: &mut Dropdowns, _, window, cx| d.close(window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|d: &mut Dropdowns, _, window, cx| d.close(window, cx)),
            )
            .child(menu)
            .into_any_element()
    }
}
