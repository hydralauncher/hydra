//! Keyboard focus: Tab and Shift+Tab walk the tab stops; a button is one,
//! Enter / Space press it, and focus that came from the keyboard draws the
//! focus ring (`focus_ring`). A press focuses a button (blurring a text
//! field), without the ring: the ring shows after keyboard input only. A
//! few buttons and the menu triggers keep the focus where it was
//! (`keep_focus`, `menu_trigger`).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{
    App, Div, EntityId, FocusHandle, InteractiveElement, KeyBinding, MouseButton, Stateful,
    WeakFocusHandle, Window,
};

use crate::theme::{self, hex};

gpui::actions!(hydra_focus, [FocusNext, FocusPrevious]);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
    ]
}

/// The window root's handlers: the bindings above, and a single-line field's
/// Tab, which it passes on to the surrounding view.
pub fn handle_tab<E: InteractiveElement>(el: E) -> E {
    el.on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
        .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
        .on_action(
            |_: &gpui_elements::editable_text::actions::Tab, window, cx| window.focus_next(cx),
        )
}

/// A button's keyboard side: a tab stop (Enter / Space click it, GPUI's own
/// keyboard click), the ring on keyboard focus; a press focuses it.
pub fn keyboard_button(el: Stateful<Div>) -> Stateful<Div> {
    el.tab_index(0).focus_visible(focus_ring)
}

/// A button without the ring: a tab stop that Enter / Space press.
pub fn keyboard_button_plain(el: Stateful<Div>) -> Stateful<Div> {
    el.tab_index(0)
}

/// A link: `keyboard_button`, but only Enter follows it; Space is left to
/// scroll the page.
pub fn keyboard_link(el: Stateful<Div>) -> Stateful<Div> {
    enter_only(keyboard_button(el))
}

/// `keyboard_link` without the ring.
pub fn keyboard_link_plain(el: Stateful<Div>) -> Stateful<Div> {
    enter_only(keyboard_button_plain(el))
}

/// GPUI's keyboard click takes Enter and Space; a Space press on the focused
/// element itself is kept from it (its key-down marks the default prevented,
/// which the click's key handlers check).
fn enter_only(el: Stateful<Div>) -> Stateful<Div> {
    el.capture_key_down(|ev, window, _| {
        if ev.keystroke.key == "space" {
            window.prevent_default();
        }
    })
}

/// A button that draws a solid `width`px outline in `color`, `offset`px out,
/// on keyboard focus in place of the ring.
pub fn keyboard_button_outline(
    el: Stateful<Div>,
    color: gpui::Rgba,
    width: f32,
    offset: f32,
) -> Stateful<Div> {
    let outline = gpui::Outline {
        color: theme::hsla(color),
        width: gpui::px(width),
        offset: gpui::px(offset),
    };
    el.tab_index(0).focus_visible(move |mut s| {
        s.outline = Some(outline);
        s
    })
}

/// `keyboard_button_outline` in the muted color, 2px: the usual one.
pub fn keyboard_button_muted(el: Stateful<Div>, offset: f32) -> Stateful<Div> {
    keyboard_button_outline(el, hex(theme::MUTED), 2.0, offset)
}

/// A press doesn't move the focus (the title bar search's clear button
/// keeps the field focused).
pub fn keep_focus(el: Stateful<Div>) -> Stateful<Div> {
    el.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// A menu trigger (`keyboard_button` that a press doesn't focus): the press
/// that opens the menu leaves the focus to the menu's content, which gives
/// it back to the trigger when the menu closes.
pub fn menu_trigger(el: Stateful<Div>) -> Stateful<Div> {
    keep_focus(keyboard_button(el))
}

/// The focus ring's color.
pub const FOCUS_RING: u32 = 0xe59700;

/// The keyboard focus style: a ring in [`FOCUS_RING`] with a white outer
/// ring, painted over the element.
pub fn focus_ring(mut s: gpui::StyleRefinement) -> gpui::StyleRefinement {
    s.focus_ring = Some(theme::hsla(hex(FOCUS_RING)));
    s
}

thread_local! {
    /// The window layers that hold the focus while open (modals, the context
    /// menu) and what had it before each (`Opener`).
    static LAYERS: RefCell<Vec<(WeakFocusHandle, WeakFocusHandle)>> = const { RefCell::new(Vec::new()) };
}

/// What had the focus before a window layer took it. The layers take the
/// keys while open; `take` remembers the focus before (through a layer that
/// opened this one, to what that one remembered) and `give_back` returns it
/// when the layer has closed, if that element is still drawn, so the menu
/// item or button that opened the layer has it again, ring included.
#[derive(Default)]
pub struct Opener(Option<WeakFocusHandle>);

impl Opener {
    /// Call before `layer` focuses itself, each frame it is open.
    pub fn take(&mut self, layer: &FocusHandle, window: &Window, cx: &App) {
        if self.0.is_some() || layer.contains_focused(window, cx) {
            return;
        }
        let Some(focused) = window.focused(cx) else {
            return;
        };
        let opener = LAYERS.with(|layers| {
            let mut layers = layers.borrow_mut();
            layers.retain(|(l, _)| l.upgrade().is_some());
            let through = layers
                .iter()
                .find(|(l, _)| {
                    l.upgrade()
                        .is_some_and(|l| l == focused || l.contains_focused(window, cx))
                })
                .map(|(_, opener)| opener.clone());
            let opener = through.unwrap_or_else(|| focused.downgrade());
            layers.retain(|(l, _)| l.upgrade().as_ref() != Some(layer));
            layers.push((layer.downgrade(), opener.clone()));
            opener
        });
        self.0 = Some(opener);
    }

    /// Call once the layer has closed; `own` are the handles it focuses (its
    /// own, a field of its).
    pub fn give_back(&mut self, own: &[&FocusHandle], window: &mut Window, cx: &mut App) {
        let Some(opener) = self.0.take() else {
            return;
        };
        LAYERS.with(|layers| {
            layers
                .borrow_mut()
                .retain(|(l, _)| l.upgrade().is_some_and(|l| !own.contains(&&l)))
        });
        let Some(opener) = opener.upgrade() else {
            return;
        };
        // only while the layer still has the keys: something else may have
        // taken them on purpose since (a page, another layer)
        let held = window.focused(cx).is_none_or(|f| own.contains(&&f));
        if held && window.is_focus_rendered(&opener) {
            window.focus(&opener, cx);
        }
    }
}

thread_local! {
    /// The text fields' focus handles, made tab stops (the editable text
    /// element doesn't join the tab order itself; its field does).
    static FIELDS: RefCell<HashMap<EntityId, WeakFocusHandle>> = RefCell::new(HashMap::new());
}

pub fn register_field(state: EntityId, handle: FocusHandle) {
    let handle = handle.tab_stop(true);
    FIELDS.with(|f| {
        let mut f = f.borrow_mut();
        f.retain(|_, h| h.upgrade().is_some());
        f.insert(state, handle.downgrade());
    });
}

/// A dialog or a menu has the focus.
pub fn layer_focused(window: &Window, cx: &App) -> bool {
    LAYERS.with(|layers| {
        layers.borrow().iter().any(|(layer, _)| {
            layer
                .upgrade()
                .is_some_and(|l| l.contains_focused(window, cx))
        })
    })
}

/// Something else has the keys: a dialog or a menu is open, or the user is
/// typing.
pub fn keys_taken(window: &Window, cx: &App) -> bool {
    layer_focused(window, cx)
        || FIELDS.with(|fields| {
            fields
                .borrow()
                .values()
                .any(|field| field.upgrade().is_some_and(|f| f.is_focused(window)))
        })
}

pub fn field_handle(state: EntityId) -> Option<FocusHandle> {
    FIELDS.with(|f| f.borrow().get(&state).and_then(|h| h.upgrade()))
}
