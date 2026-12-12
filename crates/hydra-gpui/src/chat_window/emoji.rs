//! The emoji picker (search, the category tabs, the grid, the footer naming
//! the hovered emoji) for the composer and for reactions, the quick reaction
//! bar, and reacting (optimistic, one request at a time per message, the
//! saved reaction restored when the last change fails).

use std::time::{Duration, Instant};

use gpui::Focusable;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, millis,
    prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::chat::{
    self, ChatMessageReactionsDto, ChatReaction, ChatReactionUpdate, EmojiCategoryId, parse,
};
use serde_json::json;

use super::{ChatWindow, mock};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::text_field::{FieldTheme, text_field};
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const POP: u32 = 0x1c1c1c;

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn recent_list(key: &str, defaults: &[&str]) -> Vec<String> {
    chat::parse_emoji_list(app::storage_get(key).as_deref(), defaults)
}

/// Remembers an emoji for the picker's Recent tab.
fn remember_emoji(emoji: &str) {
    let recent = recent_list(chat::RECENT_EMOJI_STORAGE_KEY, &chat::DEFAULT_RECENT_EMOJI);
    let next = chat::add_recent_emoji(&recent, emoji, chat::MAX_RECENT_EMOJI);
    app::storage_set(
        chat::RECENT_EMOJI_STORAGE_KEY,
        &serde_json::to_string(&next).unwrap_or_default(),
    );
}

/// Remembers a reaction for the quick reaction bar.
fn remember_reaction(emoji: &str) {
    let recent = recent_list(chat::RECENT_REACTIONS_STORAGE_KEY, &chat::QUICK_REACTIONS);
    let next = chat::add_recent_emoji(&recent, emoji, chat::QUICK_REACTIONS.len());
    app::storage_set(
        chat::RECENT_REACTIONS_STORAGE_KEY,
        &serde_json::to_string(&next).unwrap_or_default(),
    );
}

fn tab_icon(tab: EmojiCategoryId) -> &'static str {
    match tab.as_str() {
        "recent" => "clock-16",
        "people" => "smiley",
        "nature" => "squirrel",
        "activity" => "trophy-16",
        "travel" => "globe",
        "objects" => "light-bulb",
        _ => "heart-16",
    }
}

/// The open picker: for the composer, or for a message's reaction.
pub(super) struct Picker {
    pub(super) opened: Instant,
    /// Some(seq): picking a reaction for that message.
    pub(super) reaction: Option<i64>,
}

impl ChatWindow {
    /// The press that closed an overlay (outside it) is also the button's
    /// click: the button then must not reopen it.
    fn just_closed(&self) -> bool {
        self.overlay_closed_at
            .is_some_and(|at| at.elapsed() < Duration::from_millis(300))
    }

    pub(super) fn toggle_emoji(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picker.as_ref().is_some_and(|p| p.reaction.is_none()) {
            self.close_picker(window, cx);
            return;
        }
        if self.just_closed() {
            return;
        }
        self.open_picker(None, window, cx);
    }

    fn open_picker(&mut self, reaction: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        self.picker = Some(Picker {
            opened: Instant::now(),
            reaction,
        });
        self.reaction_bar = None;
        self.emoji_hover = None;
        let state = self.emoji_query.clone();
        state.update(cx, |t, cx| t.emplace("", cx));
        // the search takes the keyboard
        let focus = state.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Closing the composer's picker gives the keyboard back to the draft.
    pub(super) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        if picker.reaction.is_none() {
            let focus = self.draft_state.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// The picked emoji goes at the end of the draft, or is the reaction.
    fn emoji_picked(&mut self, emoji: &str, window: &mut Window, cx: &mut Context<Self>) {
        let reaction = self.picker.as_ref().and_then(|p| p.reaction);
        if let Some(seq) = reaction {
            self.react_to(&format!("seq:{seq}"), emoji, cx);
            self.close_picker(window, cx);
            return;
        }
        remember_emoji(emoji);
        if self.active.is_none() {
            return;
        }
        self.draft_state.clone().update(cx, |t, cx| {
            let (a, b) = t.selection_bytes();
            t.replace_bytes(a.min(b)..a.max(b), emoji, cx)
        });
        cx.notify();
    }

    /// The hover bar's smiley: the quick reactions over the message.
    /// It toggles; below the bubble when it is near the list's top.
    pub(super) fn open_reaction_bar(&mut self, key: String, click_y: f32, cx: &mut Context<Self>) {
        if self.reaction_bar.as_ref().is_some_and(|(k, _)| *k == key) {
            self.reaction_bar = None;
            cx.notify();
            return;
        }
        if self.just_closed() && self.overlay_closed_key.as_deref() == Some(key.as_str()) {
            return;
        }
        // the list starts under the 52px header and its line; the action sits mid-bubble
        self.reaction_bar_below = click_y - 53.0 - 16.0 < 56.0 + 14.0;
        self.reaction_bar = Some((key, Instant::now()));
        self.bar_focus_pending = true;
        self.picker = None;
        cx.notify();
    }

    /// Picking the reaction the user already has takes it back.
    pub(super) fn react_to(&mut self, key: &str, emoji: &str, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let Some((seq, mine)) = self.active_conversation().and_then(|c| {
            let message = c
                .messages
                .iter()
                .find(|m| super::composer::item_key(m) == key)?;
            Some((
                message.seq?,
                chat::get_my_reaction(message).map(str::to_string),
            ))
        }) else {
            return;
        };
        if mine.as_deref() != Some(emoji) {
            remember_emoji(emoji);
            remember_reaction(emoji);
        }
        self.reaction_bar = None;
        self.react(
            &friend_id,
            seq,
            (mine.as_deref() != Some(emoji)).then(|| emoji.to_string()),
            cx,
        );
    }

    /// Reacting: optimistic; one request at a time per message.
    fn react(&mut self, friend_id: &str, seq: i64, emoji: Option<String>, cx: &mut Context<Self>) {
        let Some(saved_mine) = self
            .update_conversation(friend_id, |c| {
                let message = c.messages.iter().find(|m| m.seq == Some(seq))?;
                let saved = message
                    .reactions
                    .iter()
                    .flatten()
                    .find(|r| r.from_me)
                    .cloned();
                chat::update_message_reactions(&mut c.messages, seq, |reactions| {
                    chat::apply_reaction(
                        reactions,
                        ChatReactionUpdate {
                            from_me: true,
                            emoji: emoji.clone(),
                            updated_at: now_iso(),
                            is_pending: true,
                        },
                    )
                });
                Some(saved)
            })
            .flatten()
        else {
            return;
        };
        self.reaction_error = None;
        cx.notify();
        let key = format!("{friend_id}:{seq}");
        if self.reaction_targets.insert(key.clone(), emoji).is_some() {
            return;
        }
        self.send_reaction_targets(friend_id.to_string(), seq, key, saved_mine, None, cx);
    }

    fn send_reaction_targets(
        &mut self,
        friend_id: String,
        seq: i64,
        key: String,
        saved_mine: Option<ChatReaction>,
        previous: Option<ChatMessageReactionsDto>,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.reaction_targets.get(&key).cloned() else {
            return;
        };
        let path = chat::chat_path(&friend_id, &format!("messages/{seq}/reaction"));
        let mocked = mock();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-reaction",
            {
                let target = target.clone();
                move || -> Result<ChatMessageReactionsDto, String> {
                    if mocked {
                        return Ok(ChatMessageReactionsDto {
                            seq,
                            reactions: target
                                .iter()
                                .map(|emoji| chat::ChatReactionDto {
                                    user_id: "me".into(),
                                    emoji: emoji.clone(),
                                    updated_at: now_iso(),
                                })
                                .collect(),
                        });
                    }
                    let value = match &target {
                        Some(emoji) => {
                            api.put(&path, &json!({ "emoji": emoji }), Options::default())
                        }
                        None => api.delete(&path, Options::default()),
                    }
                    .map_err(|e| e.to_string())?;
                    parse(&value).ok_or_else(|| "unexpected".to_string())
                }
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    let (settled, error) = match result {
                        Ok(settled) => (Some(settled), None),
                        Err(error) => (previous, Some(error)),
                    };
                    if w.reaction_targets.get(&key).cloned() != Some(target.clone()) {
                        // changed meanwhile: send the latest target
                        w.send_reaction_targets(friend_id, seq, key, saved_mine, settled, cx);
                        return;
                    }
                    w.reaction_targets.remove(&key);
                    w.update_conversation(&friend_id, |c| {
                        if error
                            .as_ref()
                            .is_some_and(|e| e.contains(chat::NOT_FRIENDS_ERROR))
                        {
                            c.can_send = false;
                        }
                        chat::update_message_reactions(&mut c.messages, seq, |reactions| {
                            match &settled {
                                Some(settled) => chat::merge_reactions(
                                    reactions,
                                    &chat::to_chat_reactions(&settled.reactions, &friend_id),
                                    true,
                                ),
                                None => {
                                    let mut next: Vec<ChatReaction> =
                                        reactions.iter().filter(|r| !r.from_me).cloned().collect();
                                    next.extend(saved_mine.clone());
                                    chat::sort_reactions(&mut next);
                                    next
                                }
                            }
                        });
                    });
                    if let Some(error) = error {
                        let rate = error.contains(chat::RATE_LIMITED_ERROR);
                        w.reaction_error = Some((friend_id.clone(), rate));
                        w.reaction_error_task = Some(cx.spawn(async move |w, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(chat::REACTION_ERROR_DURATION_MS))
                                .await;
                            let _ = w.update(cx, |w, cx| {
                                w.reaction_error = None;
                                cx.notify();
                            });
                        }));
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The quick reaction bar: the six quick reactions and "more" (the picker).
    pub(super) fn reaction_bar_view(
        &mut self,
        key: &str,
        seq: i64,
        selected: Option<String>,
        end: bool,
        // its place in the tab order (it paints last, deferred)
        place: &gpui::TabAnchor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let opened = self
            .reaction_bar
            .as_ref()
            .map(|(_, at)| *at)
            .unwrap_or_else(Instant::now);
        let t = (opened.elapsed().as_secs_f32() / 0.18).min(1.0);
        if t < 1.0 || opened.elapsed().as_millis() < 450 {
            window.request_animation_frame();
        }
        let eased = theme::cubic_bezier(0.2, 0.8, 0.2, 1.0, t);
        // the popover's entrance: translateY(4px) scale(.94) out of its
        // bottom corner on the message's side
        let quick = recent_list(chat::RECENT_REACTIONS_STORAGE_KEY, &chat::QUICK_REACTIONS);
        // a toolbar: its buttons are tab stops; opening focuses the
        // selected reaction (or the first), Left / Right move between them
        // (wrapping); Escape (CloseLayer) closes it and focuses the smiley
        let n = quick.len() + 1;
        while self.bar_focus.len() < n {
            self.bar_focus.push(cx.focus_handle().tab_stop(true));
        }
        let handles: Vec<gpui::FocusHandle> = self.bar_focus[..n].to_vec();
        if std::mem::take(&mut self.bar_focus_pending) {
            let at = selected
                .as_deref()
                .and_then(|s| quick.iter().position(|e| e == s))
                .unwrap_or(0);
            window.focus(&handles[at], cx);
        }
        let keyboard = window.last_input_was_keyboard();
        let focused_at = handles.iter().position(|h| h.is_focused(window));
        let key_handles = handles.clone();
        div()
            .id("reaction-bar")
            .on_key_down(move |ev: &gpui::KeyDownEvent, window, cx| {
                let len = key_handles.len() as i64;
                let step = match ev.keystroke.key.as_str() {
                    "right" => 1,
                    "left" => -1,
                    _ => return,
                };
                let index = key_handles
                    .iter()
                    .position(|h| h.is_focused(window))
                    .map_or(-1, |i| i as i64);
                let next = ((index + step + len) % len) as usize;
                cx.stop_propagation();
                window.focus(&key_handles[next], cx);
            })
            .absolute()
            .map(|d| {
                if self.reaction_bar_below {
                    d.top(gpui::relative(1.)).mt(px(6.))
                } else {
                    d.top(px(-52.))
                }
            })
            .map(|d| if end { d.right(px(0.)) } else { d.left(px(0.)) })
            // a press inside reaches nothing under the bar (one outside
            // closes it and still reaches its target)
            .map(crate::overlay::block_presses)
            .opacity(eased)
            .when(eased < 1.0, |d| {
                d.transform(super::keyframes::popover_in(eased, end))
            })
            .h(px(46.))
            .p(px(5.))
            .rounded(px(8.))
            .bg(hex(POP))
            .border_1()
            .border_color(white(0.1))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(12.), theme::black(0.55)).blur_radius(px(32.)),
            ])
            .flex()
            .items_center()
            .gap(px(2.))
            .on_mouse_down_out(cx.listener(|w, _, _, cx| {
                w.overlay_closed_at = Some(Instant::now());
                w.overlay_closed_key = w.reaction_bar.take().map(|(k, _)| k);
                cx.notify();
            }))
            .children(quick.into_iter().enumerate().map(|(index, emoji)| {
                // each option lands 25ms after the last (280ms),
                // overshooting
                let land = super::keyframes::overshoot(
                    ((opened.elapsed().as_secs_f32() * 1000.0 - index as f32 * 25.0) / 280.0)
                        .clamp(0.0, 1.0),
                );
                let is_selected = selected.as_deref() == Some(emoji.as_str());
                let key = key.to_string();
                let pick = emoji.clone();
                let group: SharedString = format!("quick-{index}").into();
                // keyboard focus grows the glyph as the hover does (and the ring)
                let grown = keyboard && focused_at == Some(index);
                div()
                    .id(group.clone())
                    .track_focus(&handles[index])
                    .focus_visible(crate::components::focus::focus_ring)
                    .tab_before(place)
                    .group(group.clone())
                    .size(px(36.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(land.clamp(0.0, 1.0))
                    .when(land != 1.0, |d| {
                        d.transform(super::keyframes::option_in(land))
                    })
                    .bg(if is_selected {
                        theme::rgba8(240, 241, 247, 0.14)
                    } else {
                        white(0.0)
                    })
                    .when(is_selected, |d| {
                        d.border_1().border_color(theme::rgba8(240, 241, 247, 0.4))
                    })
                    .transitions(|t| t.bg(millis(150).with_easing(ease)))
                    .when(!is_selected, |d| d.hover(|s| s.bg(white(0.08))))
                    .cursor_pointer()
                    .on_click(cx.listener(move |w, _, _, cx| w.react_to(&key, &pick, cx)))
                    // the emoji grows 1.2x under the pointer (0.15s,
                    // overshooting)
                    .child(
                        div()
                            .id(SharedString::from(format!("quick-emoji-{index}")))
                            .text_size(px(if grown { 24. } else { 20. }))
                            .group_hover(group, move |s| s.text_size(px(24.)))
                            .transitions(|t| {
                                t.text_size(
                                    millis(150).with_easing(|x| {
                                        theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, x)
                                    }),
                                )
                            })
                            .child(emoji),
                    )
            }))
            .child(
                div()
                    .w(px(9.))
                    .flex()
                    .justify_center()
                    .child(div().w(px(1.)).h(px(20.)).bg(white(0.1))),
            )
            .child(
                div()
                    .id("reaction-more")
                    .track_focus(&handles[n - 1])
                    .focus_visible(|s| crate::components::focus::focus_ring(s).bg(white(0.08)))
                    .tab_before(place)
                    .size(px(36.))
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|s| s.bg(white(0.08)))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |w, _, window, cx| w.open_picker(Some(seq), window, cx)),
                    )
                    .child(
                        svg()
                            .path(icon("plus-14"))
                            .size(px(16.))
                            .text_color(hex(theme::BODY)),
                    ),
            )
            .into_any_element()
    }

    /// The emoji picker, 328px: search, tabs, the 8-column grid, the footer.
    pub(super) fn render_picker(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let picker = self.picker.as_ref()?;
        let reaction = picker.reaction;
        let t = (picker.opened.elapsed().as_secs_f32() / 0.2).min(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        // the popover's entrance (0.2s): opacity and translateY(4px)
        // scale(.94) out of its bottom corner
        let opacity = theme::cubic_bezier(0.2, 0.8, 0.2, 1.0, t);
        let query = self.emoji_query.read(cx).as_str().to_string();
        let searching = !chat::time::js_trim(&query).is_empty();
        let tab = self.emoji_tab;
        let items: Vec<chat::EmojiItem> = if searching {
            chat::search_emoji(&query)
        } else if tab == EmojiCategoryId::Recent {
            recent_list(chat::RECENT_EMOJI_STORAGE_KEY, &chat::DEFAULT_RECENT_EMOJI)
                .iter()
                .map(|e| chat::find_emoji(e))
                .collect()
        } else {
            chat::category_items(tab).to_vec()
        };
        let selected = reaction.and_then(|seq| {
            self.active_conversation()?
                .messages
                .iter()
                .find(|m| m.seq == Some(seq))
                .and_then(chat::get_my_reaction)
                .map(str::to_string)
        });
        let section = if searching {
            tr("chat_window.emoji_search_results")
        } else {
            tr(&format!("chat_window.emoji_category_{}", tab.as_str()))
        };
        self.first_emoji = items.first().map(|i| i.emoji.clone());
        let footer = self
            .emoji_hover
            .and_then(|i| items.get(i))
            .or(items.first())
            .cloned();
        // the emoji buttons: tab stops with the ring, white .08 on keyboard
        // focus; the arrows move by one or by a row (Up from the first row
        // goes back to the search) and the focus shows the emoji in the
        // footer
        while self.emoji_focus.len() < items.len() {
            self.emoji_focus.push(cx.focus_handle().tab_stop(true));
        }
        let pool: Vec<gpui::FocusHandle> = self.emoji_focus[..items.len()].to_vec();
        let keyboard = window.last_input_was_keyboard();
        let focused_cell = pool.iter().position(|h| h.is_focused(window));
        if std::mem::take(&mut self.emoji_reveal)
            && focused_cell.is_some()
            && let Some(cell) = self.emoji_cell.get()
        {
            // a focused emoji scrolls into view
            let grid = self.emoji_scroll.bounds();
            let mut offset = self.emoji_scroll.offset();
            if cell.top() < grid.top() {
                offset.y += grid.top() - cell.top();
            } else if cell.bottom() > grid.bottom() {
                offset.y -= cell.bottom() - grid.bottom();
            }
            self.emoji_scroll.set_offset(offset);
        }
        let cell_box = self.emoji_cell.clone();
        let count = items.len();
        let cells: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let is_selected = selected.as_deref() == Some(item.emoji.as_str());
                let emoji = item.emoji.clone();
                let lit = keyboard && focused_cell == Some(i);
                let cell_box = cell_box.clone();
                div()
                    .id(("emoji-cell", i))
                    .track_focus(&pool[i])
                    .focus_visible(crate::components::focus::focus_ring)
                    .on_key_down(cx.listener(move |w, ev: &gpui::KeyDownEvent, window, cx| {
                        let step: i64 = match ev.keystroke.key.as_str() {
                            "left" => -1,
                            "right" => 1,
                            "up" => -8,
                            "down" => 8,
                            _ => return,
                        };
                        cx.stop_propagation();
                        if step == -8 && i < 8 {
                            let search = w.emoji_query.read(cx).focus_handle(cx);
                            window.focus(&search, cx);
                            return;
                        }
                        let to = (i as i64 + step).clamp(0, count as i64 - 1) as usize;
                        if let Some(handle) = w.emoji_focus.get(to).cloned() {
                            window.focus(&handle, cx);
                            w.emoji_hover = Some(to);
                            w.emoji_reveal = true;
                            cx.notify();
                        }
                    }))
                    .when(focused_cell == Some(i), |d| {
                        d.child(
                            gpui::canvas(move |b, _, _| cell_box.set(Some(b)), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        )
                    })
                    .w(gpui::relative(0.125))
                    .h(px(36.))
                    .p(px(1.))
                    .relative()
                    .child(
                        div()
                            .size_full()
                            .when(lit && !is_selected, |d| d.bg(white(0.08)))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(22.))
                            .bg(if is_selected {
                                theme::rgba8(240, 241, 247, 0.14)
                            } else {
                                white(0.0)
                            })
                            .when(is_selected, |d| {
                                d.border_1().border_color(theme::rgba8(240, 241, 247, 0.4))
                            })
                            .when(!is_selected, |d| d.hover(|s| s.bg(white(0.08))))
                            .child(item.emoji.clone()),
                    )
                    .cursor_pointer()
                    .on_hover(cx.listener(move |w, hovered: &bool, _, cx| {
                        if *hovered && w.emoji_hover != Some(i) {
                            w.emoji_hover = Some(i);
                            cx.notify();
                        }
                    }))
                    .on_click(
                        cx.listener(move |w, _, window, cx| w.emoji_picked(&emoji, window, cx)),
                    )
                    .into_any_element()
            })
            .collect();
        let search = self.emoji_query.clone();
        let empty = items.is_empty();
        // a reaction for the user's own message opens on the right
        let on_right = matches!(reaction, Some(seq) if self.active_conversation().is_some_and(|c| {
            c.messages.iter().any(|m| m.seq == Some(seq) && m.from_me)
        }));
        Some(
            div()
                .id("emoji-picker")
                .absolute()
                // its own: 4px into the composer's top, at most 376px and
                // the window less 160px; a reaction's: 8px above the
                // composer, within the list less 16px
                .bottom(px(if reaction.is_some() {
                    self.composer_h.get() + 8.
                } else {
                    self.composer_h.get() - 4.
                }))
                .map(|d| {
                    if on_right {
                        d.right(px(16.))
                    } else {
                        d.left(px(16.))
                    }
                })
                .w(px(328.))
                .h(px(if reaction.is_some() {
                    376f32.min(self.list.viewport_height() - 16.)
                } else {
                    376f32.min(f32::from(window.viewport_size().height) - 160.)
                }
                .max(120.)))
                .opacity(opacity)
                .when(opacity < 1.0, |d| {
                    d.transform(super::keyframes::popover_in(opacity, on_right))
                })
                .rounded(px(8.))
                .bg(hex(POP))
                .border_1()
                .border_color(white(0.1))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(12.), theme::black(0.55)).blur_radius(px(32.)),
                ])
                .overflow_hidden()
                .flex()
                .flex_col()
                // a press inside (its 4px over the composer's top included)
                // reaches nothing under the picker; one outside closes it and
                // still reaches its target
                .map(crate::overlay::block_presses)
                .on_mouse_down_out(cx.listener(|w, _, window, cx| {
                    w.overlay_closed_at = Some(Instant::now());
                    w.overlay_closed_key = None;
                    w.close_picker(window, cx);
                }))
                .child(
                    div()
                        .px(px(8.))
                        .pt(px(8.))
                        // Escape closes (CloseLayer); Enter picks the first
                        // result; Down goes to the first emoji
                        .key_context("EmojiSearch")
                        .capture_key_down(cx.listener(
                            move |w, ev: &gpui::KeyDownEvent, window, cx| {
                                if ev.keystroke.key != "down" || empty {
                                    return;
                                }
                                if let Some(first) = w.emoji_focus.first().cloned() {
                                    cx.stop_propagation();
                                    window.prevent_default();
                                    window.focus(&first, cx);
                                    w.emoji_hover = Some(0);
                                    w.emoji_reveal = true;
                                    cx.notify();
                                }
                            },
                        ))
                        .on_action(cx.listener(
                            move |w,
                                  _: &gpui_elements::editable_text::actions::Enter,
                                  window,
                                  cx| {
                                if let Some(first) = w.first_emoji.clone() {
                                    w.emoji_picked(&first, window, cx);
                                }
                            },
                        ))
                        .child(text_field(
                            "emoji-search",
                            &search,
                            tr("chat_window.emoji_search"),
                            FieldTheme::Primary,
                        )),
                )
                .child(
                    div()
                        .p(px(8.))
                        .flex()
                        .gap(px(2.))
                        .border_b_1()
                        .border_color(theme::border())
                        .children(chat::CATEGORY_IDS.iter().map(|&id| {
                            let active = !searching && tab == id;
                            div()
                                .id(SharedString::from(format!("emoji-tab-{}", id.as_str())))
                                // tabs: buttons with the ring
                                .map(crate::components::focus::keyboard_button)
                                .flex_1()
                                .h(px(28.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(if active { white(0.08) } else { white(0.0) })
                                .transitions(|t| t.bg(millis(150).with_easing(ease)))
                                .cursor_pointer()
                                .on_click(cx.listener(move |w, _, _, cx| {
                                    w.emoji_tab = id;
                                    w.emoji_hover = None;
                                    let state = w.emoji_query.clone();
                                    state.update(cx, |t, cx| t.emplace("", cx));
                                    cx.notify();
                                }))
                                .child(svg().path(icon(tab_icon(id))).size(px(16.)).text_color(
                                    if active {
                                        hex(theme::MUTED)
                                    } else {
                                        hex(theme::SUBTLE)
                                    },
                                ))
                        })),
                )
                .child(
                    div()
                        .id("emoji-grid")
                        .track_scroll(&self.emoji_scroll)
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .px(px(8.))
                        .pt(px(4.))
                        .pb(px(8.))
                        .child(
                            div()
                                .px(px(4.))
                                .py(px(8.))
                                .text_size(px(theme::SMALL_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::SUBTLE))
                                .child(section.to_uppercase()),
                        )
                        .map(|d| {
                            if empty {
                                d.child(
                                    div()
                                        .px(px(16.))
                                        .py(px(48.))
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(theme::HINT_SIZE))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(theme::MUTED))
                                                .child(tr("chat_window.emoji_no_results_title")),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(hex(theme::SUBTLE))
                                                .child(tr_with(
                                                    "chat_window.emoji_no_results_description",
                                                    &[("query", query.clone().into())],
                                                )),
                                        ),
                                )
                            } else {
                                d.child(div().flex().flex_wrap().children(cells))
                            }
                        }),
                )
                .child(
                    div()
                        .h(px(44.))
                        .flex_none()
                        .border_t_1()
                        .border_color(theme::border())
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(footer.map(|f| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(div().text_size(px(24.)).child(f.emoji))
                                .child(
                                    div()
                                        .text_size(px(theme::HINT_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                        .child(format!(":{}:", f.name)),
                                )
                        })),
                )
                .into_any_element(),
        )
    }
}
