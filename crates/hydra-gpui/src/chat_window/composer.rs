//! The composer: the draft box with the reply banner, Enter to send
//! (Shift+Enter for a new line), the typing pings, the rate limit's
//! countdown and the shake when a send is refused, the hints under the box,
//! the length counter, the official conversation's read-only notice;
//! sending, retrying and removing.

use std::time::{Duration, Instant};

use gpui::Focusable;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, millis,
    prelude::*, px, svg,
};
use gpui_elements::editable_text::text_area;
use hydra_core::api::{ApiError, Options};
use hydra_core::chat::{self, ChatMessage, ChatMessageDto, ChatMessageStatus, parse};
use serde_json::{Value, json};

use super::{ChatWindow, mock, now_ms};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::input_viewport::area_viewport;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

const OFFICIAL_NOTICE_WRAP_WIDTH: f32 = 160.;
const DRAFT_LINE_HEIGHT: f32 = 20.;
const DRAFT_MAX_LINES: f32 = 5.;
const DRAFT_PADDING_Y: f32 = 6.;
const DRAFT_MAX_TEXT_HEIGHT: f32 = DRAFT_LINE_HEIGHT * DRAFT_MAX_LINES;
const DRAFT_MAX_HEIGHT: f32 = DRAFT_MAX_TEXT_HEIGHT + 2. * DRAFT_PADDING_Y;

gpui::actions!(
    chat_composer,
    [
        /// Enter in the draft: send.
        Send,
        /// Escape in the draft: drop the reply (else the field's own Escape).
        CancelReply,
    ]
);

/// The composer's bindings, over the field's own (`ChatComposer > EditableText`).
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    let context = Some("ChatComposer > EditableText");
    vec![
        gpui::KeyBinding::new("enter", Send, context),
        gpui::KeyBinding::new(
            "shift-enter",
            gpui_elements::editable_text::actions::Enter,
            context,
        ),
        gpui::KeyBinding::new("escape", CancelReply, context),
    ]
}

pub(super) fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub(super) fn item_key(message: &ChatMessage) -> String {
    match message.seq {
        Some(seq) => format!("seq:{seq}"),
        None => format!("nonce:{}", message.client_nonce),
    }
}

pub(super) fn error_text(error: &ApiError) -> String {
    match error {
        ApiError::Status { .. } => {
            error.code().map(str::to_string).unwrap_or_default() + " " + &error.to_string()
        }
        other => other.to_string(),
    }
}

impl ChatWindow {
    fn is_cooling_down(&self) -> bool {
        self.cooldown.is_some_and(|c| c.until > now_ms())
    }

    /// A refused send: the box shakes (400ms).
    fn reject_send(&mut self, cx: &mut Context<Self>) {
        self.shake = Some(Instant::now());
        cx.notify();
    }

    /// The draft follows the open conversation.
    pub(super) fn load_draft(&mut self, cx: &mut Context<Self>) {
        let draft = self
            .active_conversation()
            .map(|c| c.draft.clone())
            .unwrap_or_default();
        let state = self.draft_state.clone();
        if state.read(cx).as_str() == draft {
            return;
        }
        self.syncing_draft = true;
        state.update(cx, |t, cx| t.emplace(&draft, cx));
        self.syncing_draft = false;
    }

    /// The draft was edited: keep it on the conversation, ping typing.
    pub(super) fn draft_edited(&mut self, text: String, cx: &mut Context<Self>) {
        if self.syncing_draft {
            return;
        }
        let Some(id) = self.active.clone() else {
            return;
        };
        self.update_conversation(&id, |c| c.draft = text.clone());
        self.notify_typing(&id, &text);
        cx.notify();
    }

    /// The typing ping: at most one per 3s, only with text to send.
    pub(super) fn notify_typing(&mut self, friend_id: &str, draft: &str) {
        let can_send = self
            .conversations
            .iter()
            .find(|c| c.friend.id == friend_id)
            .is_some_and(|c| c.can_send);
        if chat::time::js_trim(draft).is_empty() || !can_send {
            return;
        }
        let now = now_ms();
        let last = self.last_typing_ping.get(friend_id).copied().unwrap_or(0);
        if now - last < chat::TYPING_PING_INTERVAL_MS as i64 {
            return;
        }
        self.last_typing_ping.insert(friend_id.to_string(), now);
        if mock() {
            return;
        }
        if chat::is_support_friend_id(friend_id) {
            crate::services::support::send_typing();
            return;
        }
        let path = chat::chat_path(friend_id, "typing");
        let api = app::api();
        std::thread::spawn(move || {
            let _ = api.post(&path, &Value::Null, Options::default());
        });
    }

    pub(super) fn start_rate_window(&mut self) -> i64 {
        let start = chat::get_rate_limit_window_start(self.rate_window, now_ms());
        self.rate_window = Some(start);
        start
    }

    fn start_cooldown(&mut self, cooldown: chat::ChatSendCooldown, cx: &mut Context<Self>) {
        self.cooldown = Some(cooldown);
        self.cooldown_task = Some(cx.spawn(async move |w, cx| {
            // the seconds left tick (every 250ms)
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let done = w
                    .update(cx, |w, cx| {
                        let done = w.cooldown.is_none_or(|c| c.until <= now_ms());
                        if done {
                            w.cooldown = None;
                        }
                        cx.notify();
                        done
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// A failed send: the rate limit's countdown, the not-friends lock, the
    /// failure.
    pub(super) fn fail_send(
        &mut self,
        friend_id: &str,
        client_nonce: &str,
        error: &str,
        window_start: i64,
        cx: &mut Context<Self>,
    ) {
        if error.contains(chat::RATE_LIMITED_ERROR) {
            if !self.is_cooling_down() {
                let cooldown = chat::create_send_cooldown(window_start, now_ms());
                self.start_cooldown(cooldown, cx);
            }
            self.reject_send(cx);
        }
        let daily = error.contains(chat::ATTACHMENTS_DAILY_LIMIT_ERROR);
        self.update_conversation(friend_id, |c| {
            if error.contains(chat::NOT_FRIENDS_ERROR) {
                c.can_send = false;
            }
            chat::set_message_failed(
                &mut c.messages,
                client_nonce,
                daily.then_some(chat::ChatFailure::DailyLimit),
            );
        });
        cx.notify();
    }

    /// Over the limit shakes; otherwise sends when there is something.
    pub(super) fn try_send(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.active_conversation() else {
            return;
        };
        let text = chat::time::js_trim(&c.draft).to_string();
        let too_long = chat::get_overflow_range(&c.draft).is_some();
        let has_images = !c.draft_images.is_empty() || !c.draft_files.is_empty();
        let can = c.can_send && (!text.is_empty() || has_images) && self.preparing_count_pub() == 0;
        if too_long {
            self.reject_send(cx);
            return;
        }
        if can {
            self.send(cx);
        }
    }

    /// Sends the draft's text.
    fn send(&mut self, cx: &mut Context<Self>) {
        if self.is_cooling_down() {
            self.reject_send(cx);
            return;
        }
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let Some((text, reply, images, files)) = self.update_conversation(&friend_id, |c| {
            let text = chat::time::js_trim(&c.draft).to_string();
            let reply = c
                .reply_to_seq
                .and_then(|seq| c.messages.iter().find(|m| m.seq == Some(seq)))
                .and_then(chat::create_reply);
            let images = std::mem::take(&mut c.draft_images);
            let files = std::mem::take(&mut c.draft_files);
            c.draft.clear();
            c.reply_to_seq = None;
            (text, reply, images, files)
        }) else {
            return;
        };
        self.load_draft(cx);
        self.new_since = None;
        let client_nonce = uuid::Uuid::new_v4().to_string();
        if !files.is_empty() {
            // support: images and other files go to Chatwoot together
            self.last_typing_ping.remove(&friend_id);
            self.stick_bottom = true;
            self.picker = None;
            self.send_support_files(&friend_id, text, reply, images, files, client_nonce, cx);
            cx.notify();
            return;
        }
        if !images.is_empty() {
            self.last_typing_ping.remove(&friend_id);
            self.stick_bottom = true;
            self.picker = None;
            self.send_with_images(&friend_id, text, reply, images, client_nonce, cx);
            cx.notify();
            return;
        }
        let reply_seq = reply.as_ref().map(|r| r.seq);
        let pending =
            chat::create_pending_message(&text, &client_nonce, Some(now_iso()), reply, Vec::new());
        self.entering.insert(pending.id.clone(), Instant::now());
        self.update_conversation(&friend_id, |c| c.messages.push(pending));
        self.last_typing_ping.remove(&friend_id);
        self.stick_bottom = true;
        cx.notify();
        self.deliver(&friend_id, &text, &client_nonce, reply_seq, cx);
    }

    /// POSTs the text message.
    fn deliver(
        &mut self,
        friend_id: &str,
        text: &str,
        client_nonce: &str,
        reply_to_seq: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let window_start = self.start_rate_window();
        let id = friend_id.to_string();
        let nonce = client_nonce.to_string();
        let mut body = json!({ "body": text, "clientNonce": client_nonce });
        if let Some(seq) = reply_to_seq {
            body["replyToSeq"] = json!(seq);
        }
        let weak = cx.entity().downgrade();
        if mock() {
            // a mock send: stored after 600ms, failed when it says "fail",
            // rate limited when it says "slow"
            let fail = text.contains("fail");
            let slow = text.contains("slow");
            let text = text.to_string();
            cx.spawn(async move |_, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(600))
                    .await;
                let _ = weak.update(cx, |w, cx| {
                    if fail {
                        w.fail_send(&id, &nonce, "mock failure", window_start, cx);
                        return;
                    }
                    if slow {
                        w.fail_send(&id, &nonce, chat::RATE_LIMITED_ERROR, window_start, cx);
                        return;
                    }
                    let seq = w
                        .update_conversation(&id, |c| chat::get_latest_seq(&c.messages) + 1)
                        .unwrap_or(1);
                    let stored = ChatMessageDto {
                        seq,
                        sender_id: "me".into(),
                        body: text,
                        hidden: false,
                        client_nonce: nonce.clone(),
                        created_at: now_iso(),
                        reply_to_seq,
                        reply_to: None,
                        reactions: None,
                        attachments: None,
                        ..Default::default()
                    };
                    w.update_conversation(&id, |c| {
                        chat::merge_chat_messages(
                            &mut c.messages,
                            vec![chat::to_chat_message(&stored, &id, false)],
                        )
                    });
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        if chat::is_support_friend_id(friend_id) {
            self.deliver_support(&id, text, &nonce, reply_to_seq, window_start, cx);
            return;
        }
        let path = chat::chat_path(friend_id, "messages");
        let api = app::api();
        ui_thread::spawn(
            "chat-send",
            move || api.post(&path, &body, Options::default()),
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| match result {
                    Ok(value) => {
                        if let Some(stored) = parse::<ChatMessageDto>(&value) {
                            w.update_conversation(&id, |c| {
                                chat::merge_chat_messages(
                                    &mut c.messages,
                                    vec![chat::to_chat_message(&stored, &id, false)],
                                )
                            });
                        }
                        cx.notify();
                    }
                    Err(error) => w.fail_send(&id, &nonce, &error_text(&error), window_start, cx),
                });
            },
        );
    }

    /// A failed text message goes again.
    pub(super) fn retry(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let Some(message) = self
            .active_conversation()
            .and_then(|c| c.messages.iter().find(|m| item_key(m) == key).cloned())
        else {
            return;
        };
        if message.status != ChatMessageStatus::Failed {
            return;
        }
        if self.is_cooling_down() {
            self.reject_send(cx);
            return;
        }
        // a message with files (support's too) goes again with them
        if message.attachment_count() > 0 || self.outgoing.contains_key(&message.client_nonce) {
            self.retry_images(&friend_id, &message, cx);
            return;
        }
        let nonce = message.client_nonce.clone();
        self.update_conversation(&friend_id, |c| {
            chat::set_message_status(&mut c.messages, &nonce, ChatMessageStatus::Pending)
        });
        cx.notify();
        self.deliver(
            &friend_id,
            &message.text,
            &nonce,
            message.reply_to.as_ref().map(|r| r.seq),
            cx,
        );
    }

    /// Drops a message that wasn't sent.
    pub(super) fn remove_unsent(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let Some(message) = self.active_conversation().and_then(|c| {
            c.messages
                .iter()
                .find(|m| item_key(m) == key && m.seq.is_none())
                .cloned()
        }) else {
            return;
        };
        if !matches!(
            message.status,
            ChatMessageStatus::Failed | ChatMessageStatus::Blocked
        ) {
            return;
        }
        let nonce = message.client_nonce.clone();
        self.stop_pending_check(&nonce);
        self.outgoing.remove(&nonce);
        self.update_conversation(&friend_id, |c| {
            chat::remove_unsent_message(&mut c.messages, &nonce)
        });
        cx.notify();
        // Hydra holds a pending image message (support's are Chatwoot's)
        if message.attachment_count() > 0 && !mock() && !chat::is_support_friend_id(&friend_id) {
            let path = chat::chat_path(&friend_id, &format!("pending/{nonce}"));
            let api = app::api();
            std::thread::spawn(move || {
                let _ = api.delete(&path, Options::default());
            });
        }
    }

    pub(super) fn set_reply(
        &mut self,
        seq: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // the ring fades off the message no longer replied to
        if let Some(previous) = self
            .active_conversation()
            .and_then(|c| c.reply_to_seq)
            .filter(|p| Some(*p) != seq)
        {
            self.reply_ring_out = Some((previous, Instant::now()));
        }
        if let Some(id) = self.active.clone() {
            self.update_conversation(&id, |c| c.reply_to_seq = seq);
        }
        self.reply_enter = Some(Instant::now());
        let focus = self.draft_state.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The hint under the box.
    fn hint(
        &self,
        c: &hydra_core::chat::ChatConversation,
        too_long: bool,
        length: usize,
    ) -> (&'static str, SharedString) {
        let name = crate::app::collapse_spaces(&c.friend.display_name);
        if !c.can_send {
            (
                "info",
                tr_with("chat_window.cannot_send_hint", &[("name", name.into())]),
            )
        } else if self.cooldown.is_some() {
            ("error", tr("chat_window.rate_limited_hint"))
        } else if let Some((_, rate)) = self
            .reaction_error
            .as_ref()
            .filter(|(id, _)| *id == c.friend.id)
        {
            (
                "error",
                tr(if *rate {
                    "chat_window.reaction_rate_limited_hint"
                } else {
                    "chat_window.reaction_failed_hint"
                }),
            )
        } else if let Some(note) = self.image_note_hint() {
            ("error", note)
        } else if too_long {
            let over = length.saturating_sub(chat::CHAT_MESSAGE_MAX_LENGTH);
            (
                "error",
                app::i18n()
                    .t_count(
                        "chat_window.message_too_long",
                        over as f64,
                        &[("count", over.to_string().into())],
                    )
                    .into(),
            )
        } else if c.friend.is_support() {
            // what support sees; once solved, that writing reopens it
            if crate::services::support::is_resolved() {
                if crate::services::support::reopens() {
                    ("info", tr("support.reopen_hint"))
                } else {
                    ("info", tr("support.new_conversation_hint"))
                }
            } else {
                ("info", tr("support.shared_hint"))
            }
        } else if c.is_typing {
            (
                "typing",
                tr_with("chat_window.typing", &[("name", name.into())]),
            )
        } else if !c.friend.online() {
            (
                "offline",
                tr_with("chat_window.offline_hint", &[("name", name.into())]),
            )
        } else if c.messages.is_empty() && c.load_state == chat::ChatLoadState::Loaded {
            ("info", tr("chat_window.enter_hint"))
        } else {
            ("", SharedString::default())
        }
    }

    pub(super) fn render_composer(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(c) = self.active_conversation().cloned() else {
            return div().into_any_element();
        };
        if c.friend.is_official {
            // the official conversation is read-only
            return div()
                .px(px(16.))
                .pt(px(12.))
                .pb(px(8.))
                .child(
                    div()
                        .min_h(px(44.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::DARK_BACKGROUND))
                        .pl(px(13.))
                        .pr(px(7.))
                        .py(px(7.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .flex_basis(px(OFFICIAL_NOTICE_WRAP_WIDTH))
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    svg()
                                        .path(icon("lock-14"))
                                        .size(px(14.))
                                        .flex_none()
                                        .text_color(hex(theme::SUBTLE)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(theme::HINT_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(tr("chat_window.official_read_only")),
                                ),
                        )
                        .child(
                            div()
                                .id("chat-notification-settings")
                                .group("chat-notification-settings")
                                .max_w_full()
                                .min_w_0()
                                .overflow_hidden()
                                .h(px(28.))
                                .px(px(11.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(white(0.12))
                                .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                                .hover(|s| s.border_color(white(0.5)))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .on_click(|_, _, cx| {
                                    crate::shell::focus_main_and_navigate(
                                        "/settings?tab=notifications",
                                        cx,
                                    )
                                })
                                .child(
                                    svg()
                                        .path(icon("bell"))
                                        .size(px(12.))
                                        .flex_none()
                                        .text_color(hex(theme::BODY)),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::BODY))
                                        .group_hover("chat-notification-settings", |s| {
                                            s.text_color(hex(theme::MUTED))
                                        })
                                        .child(tr("chat_window.notification_settings")),
                                ),
                        ),
                )
                .into_any_element();
        }
        let length = chat::get_message_length(&c.draft);
        let too_long = chat::get_overflow_range(&c.draft).is_some();
        let text = chat::time::js_trim(&c.draft).to_string();
        let has_images = !c.draft_images.is_empty() || !c.draft_files.is_empty();
        let can_send = c.can_send
            && (!text.is_empty() || has_images)
            && !too_long
            && self.preparing_count_pub() == 0;
        let draft_images = self.render_draft_images(window, cx);
        let image_button = self.render_image_button(cx);
        let attach_button = self.render_attach_button(cx);
        let (hint_kind, hint) = self.hint(&c, too_long, length);
        // the shake: -6px, 6px, -4px, 4px, 0 over 400ms
        let shake_x = self
            .shake
            .map(|at| at.elapsed().as_secs_f32() / 0.4)
            .filter(|t| *t < 1.0)
            .map(|t| {
                let k = [
                    (0.0, 0.0),
                    (0.2, -6.0),
                    (0.4, 6.0),
                    (0.6, -4.0),
                    (0.8, 4.0),
                    (1.0, 0.0),
                ];
                let i = k.iter().position(|(s, _)| *s >= t).unwrap_or(5).max(1);
                let (t0, x0) = k[i - 1];
                let (t1, x1) = k[i];
                x0 + (x1 - x0) * ((t - t0) / (t1 - t0))
            });
        if shake_x.is_some() {
            window.request_animation_frame();
        }
        let red = shake_x.is_some() || too_long;
        // the reply banner
        let reply = c
            .reply_to_seq
            .and_then(|seq| c.messages.iter().find(|m| m.seq == Some(seq)))
            .cloned();
        let reply_banner = reply.map(|m| {
            let t = self
                .reply_enter
                .map(|at| (at.elapsed().as_secs_f32() / 0.15).min(1.0))
                .unwrap_or(1.0);
            if t < 1.0 {
                window.request_animation_frame();
            }
            let label = if m.from_me {
                tr("chat_window.replying_to_self")
            } else {
                tr_with(
                    "chat_window.replying_to",
                    &[(
                        "name",
                        crate::app::collapse_spaces(&c.friend.display_name).into(),
                    )],
                )
            };
            let quoted = if m.is_hidden {
                tr("chat_window.message_removed").to_string()
            } else if !m.text.is_empty() {
                m.text.replace('\n', " ")
            } else {
                app::i18n().t_count(
                    "chat_window.quoted_images",
                    m.attachment_count() as f64,
                    &[("count", m.attachment_count().to_string().into())],
                )
            };
            let jump_seq = m.seq;
            // the label's bold parts bold and muted (one text run)
            let label_parts = {
                let mut text = String::new();
                let mut runs = Vec::new();
                for (i, part) in super::dialogs::strong_parts(&label).into_iter().enumerate() {
                    let start = text.len();
                    text.push_str(&part);
                    if i % 2 == 1 && !part.is_empty() {
                        runs.push((
                            start..text.len(),
                            gpui::HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                color: Some(theme::hsla(hex(theme::MUTED))),
                                ..Default::default()
                            },
                        ));
                    }
                }
                gpui::StyledText::new(text).with_highlights(runs)
            };
            div()
                .opacity(t)
                .bg(hex(0x171717))
                .border_b_1()
                .border_color(theme::border())
                .pl(px(12.))
                .pr(px(6.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(4.))
                // the strip shows the quoted message (its quote muted under
                // the pointer)
                .child(
                    div()
                        .id("chat-reply-banner")
                        .group("chat-reply-banner")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .when_some(jump_seq, |d, seq| {
                            d.on_click(cx.listener(move |w, _, _, cx| w.jump_to(seq, cx)))
                        })
                        .child(
                            svg()
                                .path(icon("reply-16"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(theme::SUBTLE)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .h(px(16.))
                                        .flex()
                                        .items_center()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .line_height(px(16.))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(label_parts),
                                )
                                .child(
                                    // line-height 18px: the window's default line
                                    // (1.618) is 21px here and the box cut the
                                    // descenders
                                    div()
                                        .h(px(18.))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(theme::HINT_SIZE))
                                        .line_height(px(18.))
                                        .text_color(hex(theme::BODY))
                                        .group_hover("chat-reply-banner", |s| {
                                            s.text_color(hex(theme::MUTED))
                                        })
                                        .child(quoted),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("chat-cancel-reply")
                        .map(crate::components::focus::keyboard_button)
                        .size(px(28.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(white(0.08)))
                        .cursor_pointer()
                        .on_click(cx.listener(|w, _, window, cx| w.set_reply(None, window, cx)))
                        .child(
                            svg()
                                .path(icon("x-16"))
                                .size(px(16.))
                                .text_color(hex(theme::BODY)),
                        ),
                )
        });
        let placeholder = if has_images {
            tr("chat_window.add_message_placeholder")
        } else {
            tr_with(
                "chat_window.message_placeholder",
                &[("name", c.friend.display_name.clone().into())],
            )
        };
        let draft = self.draft_state.clone();
        let cooldown = self.cooldown.filter(|c| c.until > now_ms());
        let send_button = div()
            .id("chat-send")
            .when(
                can_send && cooldown.is_none(),
                crate::components::focus::keyboard_button,
            )
            .size(px(32.))
            .flex_none()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            // disabled: white .06 behind a .4 icon (no whole-button fade)
            .bg(if can_send && cooldown.is_none() {
                hex(theme::MUTED)
            } else {
                white(0.06)
            })
            .transitions(|t| t.bg(millis(200).with_easing(ease)))
            .when(can_send && cooldown.is_none(), |d| {
                d.cursor_pointer().hover(|s| s.bg(hex(0xdadbe1)))
            })
            .on_click(cx.listener(|w, _, _, cx| w.try_send(cx)))
            .map(|d| match cooldown {
                // the cooldown: the draining ring and the seconds
                Some(cd) => {
                    window.request_animation_frame();
                    d.relative().child(cooldown_ring(cd)).child(
                        div()
                            .text_size(px(theme::TINY_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::ERROR))
                            .child(chat::cooldown_seconds_left(cd.until, now_ms()).to_string()),
                    )
                }
                None => d.child(
                    svg()
                        .path(icon("paper-airplane"))
                        .size(px(16.))
                        .text_color(if can_send {
                            hex(theme::BACKGROUND)
                        } else {
                            theme::rgba8(208, 209, 215, 0.4)
                        })
                        .transitions(|t| t.text_color(millis(200).with_easing(ease))),
                ),
            });
        let counter = chat::should_show_length_counter(length).then(|| {
            format!(
                "{} / {}",
                group_number(length),
                group_number(chat::CHAT_MESSAGE_MAX_LENGTH)
            )
        });
        let _ = now;
        let composer_h = self.composer_h.clone();
        div()
            .relative()
            .px(px(16.))
            .pt(px(12.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .child(
                gpui::canvas(
                    move |b, _, _| composer_h.set(f32::from(b.size.height)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .id("chat-composer-box")
                    .relative()
                    .left(px(shake_x.unwrap_or(0.0)))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if red {
                        hex(theme::ERROR)
                    } else {
                        theme::border()
                    })
                    .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                    .when(!red, |d| {
                        d.hover(|s| s.border_color(white(0.5)))
                            .focus(|s| s.border_color(hex(0xdadbe1)))
                    })
                    .bg(hex(theme::DARK_BACKGROUND))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(reply_banner)
                    .children(draft_images)
                    .child(
                        div()
                            .p(px(6.))
                            .flex()
                            .items_end()
                            .gap(px(8.))
                            .children(image_button)
                            .children(attach_button)
                            // the emoji button: lit (white .08, the icon
                            // muted) under the pointer or while its picker
                            // is open; greyed and inert when the friend
                            // can't receive
                            .child({
                                let enabled = c.can_send;
                                let open =
                                    self.picker.as_ref().is_some_and(|p| p.reaction.is_none());
                                let lit_open = enabled && open;
                                div()
                                    .id("chat-emoji")
                                    .when(enabled, crate::components::focus::keyboard_button)
                                    .group("chat-emoji")
                                    .size(px(32.))
                                    .flex_none()
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(white(if lit_open { 0.08 } else { 0.0 }))
                                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                                    .when(enabled, |d| {
                                        d.cursor_pointer().hover(|s| s.bg(white(0.08))).on_click(
                                            cx.listener(|w, _, window, cx| {
                                                w.toggle_emoji(window, cx)
                                            }),
                                        )
                                    })
                                    .when(!enabled, |d| {
                                        d.cursor(gpui::CursorStyle::OperationNotAllowed)
                                    })
                                    .child(
                                        svg()
                                            .path(icon("smiley"))
                                            .size(px(16.))
                                            .text_color(if !enabled {
                                                theme::rgba8(208, 209, 215, 0.4)
                                            } else if lit_open {
                                                hex(theme::MUTED)
                                            } else {
                                                hex(theme::BODY)
                                            })
                                            .when(enabled, |s| {
                                                s.group_hover("chat-emoji", |s| {
                                                    s.text_color(hex(theme::MUTED))
                                                })
                                            })
                                            .transitions(|t| {
                                                t.text_color(millis(200).with_easing(ease))
                                            }),
                                    )
                            })
                            .child(
                                div()
                                    .id("chat-draft")
                                    .flex_1()
                                    .min_w_0()
                                    // grows to five lines (30..110px), then scrolls
                                    .min_h(px(30.))
                                    .max_h(px(DRAFT_MAX_HEIGHT))
                                    .overflow_hidden()
                                    .py(px(DRAFT_PADDING_Y))
                                    .key_context("ChatComposer")
                                    .on_action(cx.listener(|w, _: &Send, _, cx| w.try_send(cx)))
                                    // a paste: images on the clipboard are attached
                                    .capture_action(cx.listener(
                                        |w,
                                         _: &gpui_elements::editable_text::actions::Paste,
                                         _,
                                         cx| {
                                            if w.paste_images(cx) {
                                                cx.stop_propagation();
                                            } else {
                                                cx.propagate();
                                            }
                                        },
                                    ))
                                    .on_action(cx.listener(|w, _: &CancelReply, window, cx| {
                                        if w.active_conversation()
                                            .is_some_and(|c| c.reply_to_seq.is_some())
                                        {
                                            w.set_reply(None, window, cx);
                                        } else {
                                            cx.propagate();
                                        }
                                    }))
                                    .when(!c.can_send, |d| d.opacity(theme::DISABLED_OPACITY))
                                    .child(
                                        area_viewport(
                                            text_area("chat-draft-input")
                                                .state(draft.downgrade())
                                                .placeholder(placeholder)
                                                .placeholder_color(theme::with_alpha(
                                                    hex(theme::BODY),
                                                    0.6,
                                                ))
                                                .caret_color(theme::hsla(hex(0xdadbe1)))
                                                .caret_w(px(1.))
                                                .w_full()
                                                .max_h(px(DRAFT_MAX_TEXT_HEIGHT))
                                                .text_size(px(theme::BODY_SIZE))
                                                .line_height(px(DRAFT_LINE_HEIGHT))
                                                .text_color(hex(theme::MUTED)),
                                            &draft,
                                        )
                                        .scrollbar_margin(px(0.), px(DRAFT_PADDING_Y)),
                                    ),
                            )
                            .child(send_button),
                    ),
            )
            // the line under the box: 8px down, at least 24px, the hint
            // (typing dots, the drifting Zzz or the alert before it; it
            // wraps) and the counter 12px apart
            .child(
                div()
                    .pt(px(8.))
                    .min_h(px(24.))
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .text_size(px(theme::SMALL_SIZE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_start()
                            .gap(px(4.))
                            .map(|d| match hint_kind {
                                "typing" => {
                                    window.request_animation_frame();
                                    d.child(super::view::typing_dots(true, hex(theme::BODY), now))
                                }
                                "offline" => {
                                    window.request_animation_frame();
                                    d.child(super::view::zzz(hex(theme::SUBTLE)))
                                }
                                "error" => d.child(
                                    div()
                                        .size(px(16.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg()
                                                .path(icon("alert-fill-12"))
                                                .size(px(12.))
                                                .text_color(hex(theme::ERROR)),
                                        ),
                                ),
                                _ => d,
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .line_height(px(16.))
                                    .text_color(if hint_kind == "error" {
                                        hex(theme::ERROR)
                                    } else {
                                        hex(theme::SUBTLE)
                                    })
                                    .child(hint),
                            ),
                    )
                    .children(counter.map(|counter| {
                        div()
                            .flex_none()
                            .text_color(if too_long {
                                hex(theme::ERROR)
                            } else {
                                hex(theme::SUBTLE)
                            })
                            .child(counter)
                    })),
            )
            .into_any_element()
    }
}

/// 1,234 (the language's digit grouping)
fn group_number(n: usize) -> String {
    app::i18n().format_number(n as f64)
}

/// The cooldown gauge: in a 32px box, a r=11 track (white .12) and the
/// error ring left of it, from 12 o'clock clockwise, shrinking as the
/// cooldown runs out (2px, round caps).
fn cooldown_ring(cd: chat::ChatSendCooldown) -> impl IntoElement {
    use gpui::{PathBuilder, PathStyle, StrokeOptions, canvas, point};
    use lyon::tessellation::{LineCap, LineJoin};
    let total = (cd.until - cd.started_at).max(1) as f32;
    let progress = ((now_ms() - cd.started_at) as f32 / total).clamp(0.0, 1.0);
    let left = 1.0 - progress;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let o = bounds.origin;
            let at = |a: f32| {
                point(
                    o.x + px(16.0 + 11.0 * a.cos()),
                    o.y + px(16.0 + 11.0 * a.sin()),
                )
            };
            let stroke = |round: bool| {
                PathBuilder::stroke(px(2.)).with_style(PathStyle::Stroke(
                    StrokeOptions::default()
                        .with_line_width(2.0)
                        .with_line_cap(if round { LineCap::Round } else { LineCap::Butt })
                        .with_line_join(LineJoin::Round),
                ))
            };
            let arc = |mut path: PathBuilder, sweep: f32| {
                let start = -std::f32::consts::FRAC_PI_2;
                let steps = ((sweep / std::f32::consts::TAU) * 96.0).ceil().max(2.0) as usize;
                path.move_to(at(start));
                for i in 1..=steps {
                    path.line_to(at(start + sweep * i as f32 / steps as f32));
                }
                path
            };
            if let Ok(track) = arc(stroke(false), std::f32::consts::TAU).build() {
                window.paint_path(track, theme::white(0.12));
            }
            if left > 0.001
                && let Ok(ring) = arc(stroke(true), left * std::f32::consts::TAU).build()
            {
                window.paint_path(ring, hex(theme::ERROR));
            }
        },
    )
    .absolute()
    .inset_0()
}
