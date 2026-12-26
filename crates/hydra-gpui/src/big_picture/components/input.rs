//! A 44px text field with an optional icon, inside a focus item whose
//! primary action gives it the keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, StringStorage, text_input};
use hydra_bp_nav::FocusOverrides;

use super::{ease_in_out_200, icon};
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::big_picture::theme::{rgba8, white};
use crate::theme::{hex, hsla};

/// What the virtual keyboard reads from a field.
#[derive(Clone, Default)]
pub struct FieldInfo {
    /// The focus item holding the field: its rectangle is the field's.
    pub focus_item: Option<String>,
    /// The sidebar's library search field.
    pub sidebar_library_search: bool,
    /// Submits the form the field sits in.
    pub submit: Option<Handler>,
    /// The longest text the field takes.
    pub max_length: Option<usize>,
    /// An anchor around the field: its left edge, as a focus item's id and
    /// how far the anchor reaches left of it (the keyboard sits left of an
    /// anchor it would cover).
    pub side_anchor: Option<(String, f32)>,
    /// The rich text editor, not a plain text field: Enter in a form that
    /// submits on Enter only submits it (the form closes the keyboard
    /// itself).
    pub rich: bool,
}

/// A registered field, as the virtual keyboard gets it.
#[derive(Clone)]
pub struct Field {
    pub focus: FocusHandle,
    pub text: gpui::WeakEntity<EditableTextState>,
    pub info: FieldInfo,
}

struct Registered {
    focus: gpui::WeakFocusHandle,
    text: gpui::WeakEntity<EditableTextState>,
    info: Rc<RefCell<FieldInfo>>,
}

impl Registered {
    fn field(&self) -> Option<Field> {
        Some(Field {
            focus: self.focus.upgrade()?,
            text: self.text.clone(),
            info: self.info.borrow().clone(),
        })
    }
}

thread_local! {
    /// Every text field.
    static FIELDS: RefCell<Vec<Registered>> = const { RefCell::new(Vec::new()) };
}

/// A text field of the Big Picture window has the keyboard.
pub fn any_focused(window: &Window) -> bool {
    focused_field(window).is_some()
}

/// The text field holding the keyboard.
pub fn focused_field(window: &Window) -> Option<Field> {
    FIELDS.with(|fields| {
        let mut fields = fields.borrow_mut();
        fields.retain(|field| field.focus.upgrade().is_some());
        fields
            .iter()
            .filter_map(Registered::field)
            .find(|field| field.focus.is_focused(window))
    })
}

/// The field with that focus handle, while it exists.
pub fn field(key: &gpui::WeakFocusHandle) -> Option<Field> {
    FIELDS.with(|fields| {
        fields
            .borrow()
            .iter()
            .filter_map(Registered::field)
            .find(|field| field.focus == *key)
    })
}

/// The text field itself: its text and its focus.
pub struct InputState {
    pub text: Entity<EditableTextState>,
    pub focus: FocusHandle,
    info: Rc<RefCell<FieldInfo>>,
}

/// Registers an editable text the virtual keyboard can type into (a text
/// field, or the rich text editor): what it reads from the field goes in
/// the returned info.
pub fn register(text: &Entity<EditableTextState>, focus: &FocusHandle) -> Rc<RefCell<FieldInfo>> {
    let info = Rc::new(RefCell::new(FieldInfo::default()));
    FIELDS.with(|fields| {
        fields.borrow_mut().push(Registered {
            focus: focus.downgrade(),
            text: text.downgrade(),
            info: info.clone(),
        })
    });
    info
}

impl InputState {
    pub fn new<T: 'static>(cx: &mut Context<T>) -> Self {
        Self::new_in(cx)
    }

    /// [`InputState::new`] from anywhere (a view's thread-local state).
    pub fn new_in(cx: &mut App) -> Self {
        let text = cx.new(|cx| EditableTextState::new(StringStorage::default(), cx));
        let focus = text.read(cx).focus_handle(cx);
        let info = register(&text, &focus);
        InputState { text, focus, info }
    }

    /// The attributes the virtual keyboard reads.
    pub fn info_mut(&self) -> std::cell::RefMut<'_, FieldInfo> {
        self.info.borrow_mut()
    }

    pub fn value(&self, cx: &App) -> String {
        self.text.read(cx).as_str().to_string()
    }

    pub fn set_value(&self, value: &str, cx: &mut App) {
        self.text.update(cx, |text, cx| text.emplace(value, cx));
    }
}

pub struct Input<'a> {
    pub state: &'a InputState,
    pub focus_id: &'static str,
    pub placeholder: SharedString,
    pub icon_left: Option<&'static str>,
    pub navigation_overrides: Option<FocusOverrides>,
    /// The collapsed sidebar's look: a 44px square with the icon alone.
    pub collapsed: bool,
}

/// What an input takes besides [`Input`]'s fields: the label above it, the
/// disabled look, an element on the right and a masked password.
#[derive(Default)]
pub struct InputExtras {
    pub label: Option<SharedString>,
    /// The field at opacity 0.5, a disabled focus item.
    pub disabled: bool,
    pub icon_right: Option<AnyElement>,
    /// A password: the text (this many chars, `InputState::value`)
    /// is drawn as bullets.
    pub masked: Option<usize>,
    /// The left icon's own size (24 by default).
    pub icon_left_size: Option<f32>,
    /// The 10px line under the field.
    pub hint: Option<SharedString>,
    /// The border (and the hint) in `--error`.
    pub error: bool,
    /// The text's size and the field's height (14 and 44 by default).
    pub size: Option<(f32, f32)>,
}

/// An [`Input`] with [`InputExtras`].
pub struct InputField<'a> {
    pub input: Input<'a>,
    pub extras: InputExtras,
}

impl InputField<'_> {
    pub fn render(self, window: &Window) -> AnyElement {
        let InputField { input, extras } = self;
        let label = extras.label.clone();
        let hint = extras.hint.clone();
        let error = extras.error;
        let field = input.render_with(extras, window);
        if label.is_none() && hint.is_none() {
            return field;
        }
        // the label, 8px, the wrapper, 8px, the hint
        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .w_full()
            .children(label.map(|label| {
                div()
                    .text_size(px(super::copy_size::note(12.)))
                    .line_height(theme::normal_line_height(super::copy_size::note(12.)))
                    .text_color(theme::text_secondary())
                    .child(label)
            }))
            .child(field)
            .children(hint.map(|hint| {
                div()
                    .text_size(px(10.))
                    .line_height(theme::normal_line_height(10.))
                    .text_color(if error {
                        theme::error()
                    } else {
                        theme::text_secondary()
                    })
                    .child(hint)
            }))
            .into_any_element()
    }
}

/// The text's line height, of its size.
const LINE_HEIGHT: f32 = 1.185;
const CARET_WIDTH: f32 = 1.;

impl Input<'_> {
    pub fn render(self, window: &Window) -> AnyElement {
        self.render_with(InputExtras::default(), window)
    }

    fn render_with(self, extras: InputExtras, window: &Window) -> AnyElement {
        let disabled = extras.disabled;
        let (text_size, height) = extras
            .size
            .unwrap_or_else(|| (super::copy_size::label(14.), super::copy_size::field(44.)));
        let masked_len = extras.masked;
        let icon_left_size = extras.icon_left_size.unwrap_or(24.);
        let focus_visible = nav::is_focus_visible(self.focus_id);
        let field_focused = self.state.focus.is_focused(window);
        let pointer = nav::pointer_events();
        let collapsed = self.collapsed;
        let error = extras.error;
        let border = if collapsed {
            white(0.0)
        } else if error {
            theme::error()
        } else if focus_visible || field_focused {
            white(0.6)
        } else {
            theme::secondary_border()
        };
        self.state.info_mut().focus_item = Some(self.focus_id.to_string());
        let focus = self.state.focus.clone();
        // primary: the input takes the focus and the keyboard opens on it
        let open = Handler::new(move |window, cx| {
            focus.focus(window, cx);
            super::virtual_keyboard::request_open(focus.downgrade(), window);
        });
        let mut item = FocusItem::new(self.focus_id)
            .primary(open.clone())
            .on_click(open);
        if disabled {
            item = item.navigation_state(hydra_bp_nav::NavigationNodeState::Disabled);
        }
        let icon_right = extras.icon_right.is_some();
        if let Some(overrides) = self.navigation_overrides {
            item = item.navigation_overrides(overrides);
        }
        let field = div()
            .id("input")
            .relative()
            .flex()
            .items_center()
            .h(px(height))
            .map(|d| if collapsed { d.w(px(44.)) } else { d.w_full() })
            .py(px(theme::spacing(2.)))
            .when(!collapsed, |d| {
                d.pr(px(theme::spacing(4.)))
                    .pl(px(if self.icon_left.is_some() {
                        46.
                    } else {
                        theme::spacing(4.)
                    }))
            })
            .when(icon_right && !collapsed, |d| d.pr(px(46.)))
            .when(disabled, |d| d.opacity(0.5))
            .rounded(px(theme::spacing(2.)))
            .border_1()
            .border_color(border)
            .bg(if collapsed {
                theme::secondary()
            } else {
                theme::background()
            })
            .transitions(|t| t.border_color(ease_in_out_200()))
            .when(pointer && !collapsed && !field_focused && !error, |d| {
                d.hover(|s| s.border_color(theme::secondary_hover()))
            })
            .when(!collapsed, |d| {
                d.child(
                    // a placeholder longer than the field ends at its edge
                    div().flex_1().min_w_0().overflow_x_hidden().child(
                        text_input(SharedString::from(format!("{}-text", self.focus_id)))
                            // the input's text is drawn grayscale
                            .grayscale_text()
                            .state(self.state.text.downgrade())
                            .placeholder(self.placeholder.clone())
                            .placeholder_color(theme::text_secondary())
                            .selection_color(hsla(rgba8(0x3e, 0x62, 0xc0, 1.0)))
                            .caret_color(hsla(theme::text()))
                            .caret_w(px(CARET_WIDTH))
                            .w_full()
                            .text_size(px(text_size))
                            .line_height(px(text_size * LINE_HEIGHT))
                            .text_color(if masked_len.is_some() {
                                theme::white(0.)
                            } else {
                                theme::text()
                            })
                            .whitespace_nowrap(),
                    ),
                )
            })
            // a password: the bullets over the (transparent) text
            .children(masked_len.filter(|n| *n > 0).map(|n| {
                div()
                    .absolute()
                    .left(px(theme::spacing(4.)))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .text_size(px(text_size))
                    .text_color(theme::text())
                    .grayscale_text()
                    .child("\u{2022}".repeat(n))
            }));
        div()
            .id(SharedString::from(format!("{}-wrapper", self.focus_id)))
            .group("input-wrapper")
            .relative()
            .flex()
            .items_center()
            .w_full()
            // the FocusItem's own wrapper, full width
            .child(
                item.wrap(
                    div()
                        .id(SharedString::from(format!(
                            "{}-focus-wrapper",
                            self.focus_id
                        )))
                        .relative()
                        .w_full()
                        .child(field),
                ),
            )
            .children(self.icon_left.map(|name| {
                div()
                    .absolute()
                    .left(px(10.))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        icon(name, icon_left_size, theme::text_secondary())
                            .id("input-icon")
                            .transitions(|t| t.text_color(ease_in_out_200()))
                            .when(pointer, |s| {
                                // on hover, the icon takes the body text
                                // color
                                s.group_hover("input-wrapper", |s| {
                                    s.text_color(hex(crate::theme::BODY))
                                })
                            }),
                    )
            }))
            .children(extras.icon_right.map(|icon| {
                // the right icon
                div()
                    .absolute()
                    .right(px(10.))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::text_secondary())
                    .child(icon)
            }))
            .into_any_element()
    }
}
