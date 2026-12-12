//! The new-conversation picker: the friends in place of the conversation
//! list, searchable, online first, Up/Down/Enter; the window's keys
//! (Ctrl+Tab, Ctrl+T, Escape closing the top layer); the sidebar's resize
//! handle.

use std::collections::HashMap;
use std::time::Instant;

use gpui::Focusable;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, img,
    linear_color_stop, linear_gradient, millis, prelude::*, px, svg,
};
use hydra_core::chat::{self, ChatConversation, UserFriend};

use super::ChatWindow;
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::text_field::{FieldTheme, text_field};
use crate::theme::{self, ease, hex, white};

gpui::actions!(
    chat_window,
    [
        /// Ctrl+Tab: the next conversation in the list.
        NextConversation,
        /// Ctrl+Shift+Tab: the previous one.
        PreviousConversation,
        /// Ctrl+T: the new-conversation picker.
        ToggleFriendPicker,
        /// Escape: closes the top layer.
        CloseLayer,
        /// Up / Down in the picker's search.
        PickerUp,
        PickerDown,
    ]
);

/// The window's bindings (window_key, picker_key).
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    let window = Some("ChatWindow");
    let search = Some("ChatFriendPicker > EditableText");
    let emoji = Some("EmojiSearch > EditableText");
    vec![
        gpui::KeyBinding::new("ctrl-tab", NextConversation, window),
        gpui::KeyBinding::new("ctrl-shift-tab", PreviousConversation, window),
        gpui::KeyBinding::new("ctrl-t", ToggleFriendPicker, window),
        gpui::KeyBinding::new("escape", CloseLayer, window),
        gpui::KeyBinding::new("up", PickerUp, search),
        gpui::KeyBinding::new("down", PickerDown, search),
        gpui::KeyBinding::new("escape", CloseLayer, search),
        gpui::KeyBinding::new("escape", CloseLayer, emoji),
    ]
}

/// The open picker.
pub(super) struct FriendPicker {
    pub(super) opened: Instant,
    pub(super) active: usize,
    /// When each row first showed (they drop in one after another).
    pub(super) mounted: HashMap<String, Instant>,
}

/// The name around the query's match (bold, underlined).
fn split_match(name: &str, query: &str) -> (String, String, String) {
    if query.is_empty() {
        return (name.to_string(), String::new(), String::new());
    }
    let lower = name.to_lowercase();
    match lower.find(query) {
        Some(start) if lower.len() == name.len() => {
            let end = start + query.len();
            (
                name[..start].to_string(),
                name[start..end].to_string(),
                name[end..].to_string(),
            )
        }
        _ => (name.to_string(), String::new(), String::new()),
    }
}

impl ChatWindow {
    pub(super) fn picker_rows(&self, cx: &gpui::App) -> Vec<UserFriend> {
        let query = self.picker_query.read(cx).as_str().trim().to_lowercase();
        let mut matches: Vec<UserFriend> = self
            .friends
            .iter()
            .filter(|f| f.display_name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        // online first, each group in the API's order
        matches.sort_by_key(|f| !f.online());
        matches
    }

    pub(super) fn toggle_friend_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_rotation_at = Some(Instant::now());
        if self.friend_picker.take().is_some() {
            cx.notify();
            return;
        }
        self.friend_picker = Some(FriendPicker {
            opened: Instant::now(),
            active: 0,
            mounted: HashMap::new(),
        });
        let state = self.picker_query.clone();
        state.update(cx, |t, cx| t.emplace("", cx));
        let focus = state.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.refresh_friends(cx);
        cx.notify();
    }

    fn pick_friend(&mut self, friend: UserFriend, cx: &mut Context<Self>) {
        if !self.conversations.iter().any(|c| c.friend.id == friend.id) {
            self.conversations
                .insert(0, ChatConversation::new(friend.clone()));
        }
        self.friend_picker = None;
        self.new_rotation_at = Some(Instant::now());
        self.select(&friend.id, cx);
    }

    fn picker_move(&mut self, delta: i32, cx: &mut Context<Self>) {
        let count = self.picker_rows(cx).len() as i32;
        if let Some(p) = self.friend_picker.as_mut() {
            p.active = (p.active as i32 + delta).clamp(0, (count - 1).max(0)) as usize;
        }
        cx.notify();
    }

    fn picker_enter(&mut self, cx: &mut Context<Self>) {
        let active = self.friend_picker.as_ref().map(|p| p.active).unwrap_or(0);
        if let Some(friend) = self.picker_rows(cx).into_iter().nth(active) {
            self.pick_friend(friend, cx);
        }
    }

    /// Ctrl+Tab: the adjacent conversation by activity.
    fn adjacent_conversation(&mut self, direction: i32, cx: &mut Context<Self>) {
        let order = chat::conversation_order_by_activity(&self.conversations);
        let ids: Vec<String> = order
            .into_iter()
            .map(|i| self.conversations[i].friend.id.clone())
            .collect();
        if let Some(next) =
            chat::get_adjacent_conversation_id(&ids, self.active.as_deref(), direction)
        {
            self.select(&next, cx);
        }
    }

    /// window_key's Escape: the top layer closes.
    pub(super) fn close_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_lightbox(cx) {
            return;
        }
        if self.close_dialog_layer(cx) {
            return;
        }
        if self.reaction_bar.is_some() || self.picker.as_ref().is_some_and(|p| p.reaction.is_some())
        {
            // the bar's Escape: the smiley that opened it has the focus again
            if let Some((key, _)) = self.reaction_bar.take()
                && self.bar_focus.iter().any(|h| h.is_focused(window))
            {
                let react = self.row_focus.borrow().get(&key).map(|f| f.react.clone());
                if let Some(react) = react {
                    window.focus(&react, cx);
                }
            }
            if self.picker.as_ref().is_some_and(|p| p.reaction.is_some()) {
                self.picker = None;
            }
            cx.notify();
            return;
        }
        if self.friend_picker.is_some() {
            self.friend_picker = None;
            self.new_rotation_at = Some(Instant::now());
            cx.notify();
            return;
        }
        if self.picker.is_some() {
            self.close_picker(window, cx);
            return;
        }
        if self.close_menu_layer(cx) {
            return;
        }
        cx.propagate();
    }

    /// The window's key context and actions (on the root).
    pub(super) fn window_keys(
        &self,
        root: gpui::Stateful<gpui::Div>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        root.key_context("ChatWindow")
            .track_focus(&self.root_focus)
            // a press outside the fields keeps the window's keys working
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|w, _, window, cx| {
                    if window.focused(cx).is_none() {
                        window.focus(&w.root_focus, cx);
                    }
                }),
            )
            .on_action(cx.listener(|w, _: &NextConversation, _, cx| w.adjacent_conversation(1, cx)))
            .on_action(
                cx.listener(|w, _: &PreviousConversation, _, cx| w.adjacent_conversation(-1, cx)),
            )
            .on_action(cx.listener(|w, _: &ToggleFriendPicker, window, cx| {
                w.toggle_friend_picker(window, cx)
            }))
            .on_action(cx.listener(|w, _: &CloseLayer, window, cx| w.close_layer(window, cx)))
            .on_action(
                cx.listener(|w, _: &super::composer::CancelReply, window, cx| {
                    w.close_layer(window, cx)
                }),
            )
    }

    /// The "+" turns into an "x" (45deg, 360ms with an overshoot).
    pub(super) fn new_button_rotation(&self, window: &mut Window) -> f32 {
        let open = self.friend_picker.is_some();
        let t = self
            .new_rotation_at
            .map(|at| (at.elapsed().as_secs_f32() / 0.36).min(1.0))
            .unwrap_or(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let eased = theme::cubic_bezier(0.34, 1.56, 0.64, 1.0, t);
        let (from, to) = if open { (0.0, 45.0) } else { (45.0, 0.0) };
        (from + (to - from) * eased).to_radians()
    }

    /// The picker: the header with the back arrow, the search, FRIENDS, the
    /// options, the hint.
    pub(super) fn render_friend_picker(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let opened = self.friend_picker.as_ref()?.opened;
        let active = self.friend_picker.as_ref().map(|p| p.active).unwrap_or(0);
        let fade = (opened.elapsed().as_secs_f32() / 0.15).min(1.0);
        let query = self.picker_query.read(cx).as_str().trim().to_lowercase();
        let raw_query = self.picker_query.read(cx).as_str().to_string();
        let rows = self.picker_rows(cx);
        let now = Instant::now();
        let mut animating = fade < 1.0;
        let mut options: Vec<AnyElement> = Vec::new();
        for (index, friend) in rows.iter().enumerate() {
            let mounted = *self
                .friend_picker
                .as_mut()
                .map(|p| p.mounted.entry(friend.id.clone()).or_insert(now))
                .unwrap_or(&mut now.clone());
            // each row drops in: 80ms + 30ms a row (up to 8), 320ms
            let elapsed = mounted.elapsed().as_secs_f32() * 1000.0;
            let t = ((elapsed - 80.0 - index.min(8) as f32 * 30.0) / 320.0).clamp(0.0, 1.0);
            animating |= t < 1.0;
            let eased = theme::cubic_bezier(0.16, 1.0, 0.3, 1.0, t);
            let conversation = ChatConversation::new(friend.clone());
            let avatar = self.avatar(&conversation, 32., gpui::rgba(0x151515ff), cx);
            let status = self.friend_status(&conversation, None, now, cx);
            let (bw, _) = chat::FRIEND_BACKGROUND_IMAGE_SIZE;
            let banner = self.banner(friend.background_image_url.as_deref(), bw, cx);
            // the name around the match; the parts are separate elements, so
            // their edge spaces must hold their width
            let (before, matched, after) =
                split_match(&crate::app::collapse_spaces(&friend.display_name), &query);
            let (before, matched) = (
                crate::app::keep_edge_spaces(&before),
                crate::app::keep_edge_spaces(&matched),
            );
            let is_active = index == active;
            let pick = friend.clone();
            options.push(
                div()
                    .id(SharedString::from(format!("picker-{}", friend.id)))
                    .map(crate::components::focus::keyboard_button)
                    .relative()
                    .h(px(44.))
                    .flex_none()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .opacity(eased)
                    .bg(if is_active { white(0.06) } else { white(0.0) })
                    .transitions(|t| t.bg(millis(150).with_easing(ease)))
                    .hover(|s| s.bg(white(0.06)))
                    .cursor_pointer()
                    .on_mouse_move(cx.listener(move |w, _, _, cx| {
                        if let Some(p) = w.friend_picker.as_mut().filter(|p| p.active != index) {
                            p.active = index;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |w, _, _, cx| w.pick_friend(pick.clone(), cx)))
                    .when_some(banner, |d, b| {
                        d.child(
                            img(b)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(8.))
                                .object_fit(gpui::ObjectFit::Cover),
                        )
                        .child(
                            div().absolute().inset_0().flex().children([
                                div()
                                    .h_full()
                                    .w(gpui::relative(0.36))
                                    .rounded_l(px(8.))
                                    .bg(linear_gradient(
                                        90.,
                                        linear_color_stop(theme::black(0.85), 0.),
                                        linear_color_stop(theme::black(0.64), 1.),
                                    ))
                                    .into_any_element(),
                                div()
                                    .h_full()
                                    .w(gpui::relative(0.44))
                                    .bg(linear_gradient(
                                        90.,
                                        linear_color_stop(theme::black(0.64), 0.),
                                        linear_color_stop(theme::black(0.0), 1.),
                                    ))
                                    .into_any_element(),
                            ]),
                        )
                        .when(is_active, |d| {
                            d.child(div().absolute().inset_0().rounded(px(8.)).bg(white(0.08)))
                        })
                    })
                    .child(
                        div()
                            .relative()
                            .top(px(-4. * (1. - eased)))
                            .size_full()
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(avatar)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .flex()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(theme::HINT_SIZE))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(hex(theme::MUTED))
                                            .child(before)
                                            .when(!matched.is_empty(), |d| {
                                                d.child(
                                                    div()
                                                        .font_weight(FontWeight::BOLD)
                                                        .underline()
                                                        .child(matched),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .child(after),
                                            ),
                                    )
                                    .child(status),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if animating {
            window.request_animation_frame();
        }
        let search = self.picker_query.clone();
        let empty = rows.is_empty();
        let title = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(16.))
            .font_weight(FontWeight::BOLD)
            .text_color(hex(theme::MUTED))
            .child(tr("chat_window.new_conversation"));
        // macOS: the title takes the "Chats" row's place under the traffic
        // lights (view.rs), and the new conversation button there, turned
        // into an x, closes the picker as the back arrow does elsewhere
        let header = if cfg!(target_os = "macos") {
            div()
                .h(px(28.))
                .flex_none()
                .px(px(16.))
                .flex()
                .items_center()
                .child(title)
                .into_any_element()
        } else {
            div()
                .id("chat-picker-header")
                .h(px(52.))
                .flex_none()
                .pl(px(16.))
                .pr(px(8.))
                .flex()
                .items_center()
                .gap(px(4.))
                .border_b_1()
                .border_color(theme::border())
                .map(super::bar_drag)
                .child(
                    div()
                        .id("chat-picker-back")
                        .map(crate::components::focus::keyboard_button)
                        .size(px(28.))
                        .flex_none()
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(white(0.08)))
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(
                            cx.listener(|w, _, window, cx| w.toggle_friend_picker(window, cx)),
                        )
                        .child(
                            svg()
                                .path(icon("arrow-left"))
                                .size(px(16.))
                                .text_color(hex(theme::BODY)),
                        ),
                )
                .child(title)
                .into_any_element()
        };
        Some(
            div()
                .size_full()
                .flex()
                .flex_col()
                .opacity(fade)
                .child(header)
                .child(
                    div()
                        .p(px(8.))
                        .key_context("ChatFriendPicker")
                        .on_action(cx.listener(|w, _: &PickerUp, _, cx| w.picker_move(-1, cx)))
                        .on_action(cx.listener(|w, _: &PickerDown, _, cx| w.picker_move(1, cx)))
                        .on_action(cx.listener(
                            |w, _: &gpui_elements::editable_text::actions::Enter, _, cx| {
                                w.picker_enter(cx)
                            },
                        ))
                        .child(text_field(
                            "chat-picker-search",
                            &search,
                            tr("chat_window.search_friends"),
                            FieldTheme::Primary,
                        )),
                )
                .child(
                    div()
                        .px(px(8.))
                        .pt(px(8.))
                        .pb(px(4.))
                        .text_size(px(theme::SMALL_SIZE))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::SUBTLE))
                        .child(tr("chat_window.friends").to_uppercase()),
                )
                .child(if empty {
                    div()
                        .flex_1()
                        .px(px(16.))
                        .pt(px(24.))
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .text_center()
                        .child(if raw_query.is_empty() {
                            tr("chat_window.no_friends_to_message")
                        } else {
                            tr_with(
                                "chat_window.no_friends_match",
                                &[("query", raw_query.into())],
                            )
                        })
                        .into_any_element()
                } else {
                    div()
                        .id("chat-picker-list")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .px(px(8.))
                        .pb(px(8.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(options)
                        .into_any_element()
                })
                .child(
                    div()
                        .flex_none()
                        .border_t_1()
                        .border_color(theme::border())
                        .px(px(16.))
                        .pt(px(9.))
                        .pb(px(11.))
                        .text_size(px(theme::TINY_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(tr("chat_window.picker_hint")),
                )
                .into_any_element(),
        )
    }

    /// The sidebar's handle: 6px, 3px over the edge; dragging resizes.
    pub(super) fn render_resize_handle(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let resizing = self.resizing.is_some();
        div()
            .id("chat-sidebar-handle")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(self.sidebar_width - 3.))
            .w(px(6.))
            .cursor_col_resize()
            .bg(if resizing { white(0.18) } else { white(0.0) })
            .transitions(|t| t.bg(millis(150).with_easing(ease)))
            .hover(|s| s.bg(white(0.18)))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|w, ev: &gpui::MouseDownEvent, _, cx| {
                    w.resizing = Some((f32::from(ev.position.x), w.sidebar_width));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    /// The drag (on the root, so it follows the pointer past the handle).
    pub(super) fn resize_to(&mut self, x: f32, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start_x, start_width)) = self.resizing else {
            return;
        };
        let window_width = f32::from(window.viewport_size().width) as f64;
        let width =
            chat::clamp_chat_sidebar_width((start_width + x - start_x) as f64, window_width) as f32;
        if width != self.sidebar_width {
            self.sidebar_width = width;
            cx.notify();
        }
    }

    pub(super) fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.resizing.take().is_some() {
            app::storage_set(
                chat::CHAT_SIDEBAR_WIDTH_STORAGE_KEY,
                &self.sidebar_width.to_string(),
            );
            cx.notify();
        }
    }
}
