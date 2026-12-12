//! The support conversation's parts of the chat window: Hydra Support on
//! Chatwoot (services/support.rs) shown as one more conversation. Its sends,
//! the team member's name over their messages, the activity lines, the
//! rating survey, the empty state and Mark as solved.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, img, millis, prelude::*,
    px, svg,
};
use hydra_core::chat::{
    self, ChatConversation, ChatMessage, ChatMessageDto, ChatMessageKind, ChatMessageStatus,
};

use super::ChatWindow;
use crate::app::tr;
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::focus;
use crate::components::text_field::{FieldTheme, text_field};
use crate::services::support;
use crate::theme::{self, ease, hex, white};

const POP: u32 = 0x1c1c1c;

/// Mark as solved shows for an open support conversation with messages.
pub(super) fn solve_shown(c: &ChatConversation) -> bool {
    c.friend.is_support() && !c.messages.is_empty() && support::is_open() && support::can_resolve()
}

/// A choice in a card (a rating, an option, a form's select): the small
/// outline button, the primary one once chosen. `locked`: answered, so none
/// can be picked any more; the others dim like disabled buttons, the answer
/// keeps its full contrast (a disabled primary fades its label).
fn choice(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    chosen: bool,
    locked: bool,
    on_pick: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let theme = if chosen {
        ButtonTheme::Primary
    } else {
        ButtonTheme::Outline
    };
    let choice = button(id, theme).small(true).label(label);
    match (locked, chosen) {
        (false, _) => choice.on_click(on_pick),
        // disabled (no hover or press), at full opacity; its label was
        // made before, in the enabled color
        (true, true) => choice.disabled(true).build().opacity(1.).cursor_default(),
        (true, false) => choice.disabled(true).build(),
    }
}

/// The survey's comment field, among a message's card fields.
const RATING_COMMENT: &str = "rating-comment";

/// The picture beside a team member's name.
const SENDER_AVATAR: f32 = 20.;
/// A card's picture.
const CARD_PICTURE: f32 = 64.;
/// A file's tile in a message.
const FILE_TILE: f32 = 240.;

/// The header's line under Hydra Support: when the team usually replies,
/// or that it's away and when it's back.
pub(super) fn status_text() -> SharedString {
    use hydra_core::support::{Back, ReplyTime};
    let count = |key: &str, n: u32| -> SharedString {
        crate::app::i18n()
            .t_count(key, n as f64, &[("count", n.to_string().into())])
            .into()
    };
    match support::availability() {
        None => tr("support.subtitle"),
        Some(support::Availability::Online(ReplyTime::Minutes)) => tr("support.reply_minutes"),
        Some(support::Availability::Online(ReplyTime::Hours)) => tr("support.reply_hours"),
        Some(support::Availability::Online(ReplyTime::Day)) => tr("support.reply_day"),
        Some(support::Availability::Away(Back::InMinutes(n))) => count("support.away_minutes", n),
        Some(support::Availability::Away(Back::InHours(n))) => count("support.away_hours", n),
        Some(support::Availability::Away(Back::Tomorrow)) => tr("support.away_tomorrow"),
        Some(support::Availability::Away(Back::Soon)) => tr("support.away_soon"),
    }
}

/// Something@somewhere.tld: what Chatwoot's widget accepts as an email.
fn looks_like_email(text: &str) -> bool {
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };
    !name.is_empty()
        && !text.chars().any(char::is_whitespace)
        && !domain.contains('@')
        && domain
            .rsplit_once('.')
            .is_some_and(|(host, tld)| !host.is_empty() && tld.len() >= 2)
}

impl ChatWindow {
    /// The team member's picture (their initial until it loads, or without
    /// one) and name over their run of messages.
    pub(super) fn support_sender_label(
        &mut self,
        name: &str,
        avatar_url: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = crate::app::collapse_spaces(name);
        let picture = self.picture(avatar_url, (SENDER_AVATAR * 2.) as u32, cx);
        let initial: String = name
            .chars()
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect();
        div()
            .mt(px(12.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .size(px(SENDER_AVATAR))
                    .flex_none()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(white(0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match picture {
                        // GPUI clips square: the picture rounds its own corners
                        Some(p) => d.child(crate::components::cover::cover_rounded(p, 4.)),
                        None => d
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(initial),
                    }),
            )
            .child(
                div()
                    .text_size(px(theme::SMALL_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .child(name),
            )
            .into_any_element()
    }

    /// The support conversation joins the list while there is one.
    pub(super) fn add_support_conversation(&mut self) {
        if !support::has_conversation() || self.conversations.iter().any(|c| c.friend.is_support())
        {
            return;
        }
        let mut conversation = ChatConversation::new(support::friend());
        conversation.last_message = support::last_message();
        conversation.unread_count = crate::services::chat::unread_state()
            .by_friend
            .get(chat::SUPPORT_CHAT_FRIEND_ID)
            .copied()
            .unwrap_or(0);
        self.conversations.push(conversation);
    }

    /// A sent support message settles: the pending row takes the stored one
    /// (Chatwoot's id for the nonce, the row's own id kept).
    fn settle_support_send(&mut self, nonce: &str, stored: ChatMessageDto, cx: &mut Context<Self>) {
        let id = chat::SUPPORT_CHAT_FRIEND_ID;
        self.update_conversation(id, |c| {
            let pending = c.messages.iter().find(|m| m.client_nonce == nonce);
            let row_id = pending.map(|m| m.id.clone());
            let local = pending.and_then(|m| m.attachments.clone());
            chat::remove_unsent_message(&mut c.messages, nonce);
            let mut message = chat::to_chat_message(&stored, id, false);
            // the sent images keep their local copies: Chatwoot's message has
            // its own nonce, so the merge below can't match them
            if let (Some(local), Some(attachments)) = (&local, &mut message.attachments) {
                chat::keep_local_copies(attachments, local);
            }
            if let Some(row_id) = row_id
                && !c
                    .messages
                    .iter()
                    .any(|m| m.client_nonce == message.client_nonce)
            {
                message.id = row_id;
            }
            chat::merge_chat_messages(&mut c.messages, vec![message]);
        });
        cx.notify();
    }

    /// A support message's text goes to Chatwoot.
    pub(super) fn deliver_support(
        &mut self,
        friend_id: &str,
        text: &str,
        nonce: &str,
        reply_to: Option<i64>,
        window_start: i64,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let (id, nonce) = (friend_id.to_string(), nonce.to_string());
        support::send(
            text.to_string(),
            Vec::new(),
            reply_to,
            cx,
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| match result {
                    Ok(stored) => w.settle_support_send(&nonce, stored, cx),
                    Err(error) => w.fail_send(&id, &nonce, &error, window_start, cx),
                });
            },
        );
    }

    /// Sending with files (support): the pending message shows the images
    /// and the files, then everything goes to Chatwoot in one message.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_support_files(
        &mut self,
        friend_id: &str,
        text: String,
        reply: Option<chat::ChatMessageReply>,
        images: Vec<chat::ChatDraftImage>,
        files: Vec<chat::ChatDraftFile>,
        client_nonce: String,
        cx: &mut Context<Self>,
    ) {
        let attachments: Vec<chat::ChatAttachment> = images
            .iter()
            .map(|image| chat::ChatAttachment {
                id: image.id.clone(),
                content_type: image.content_type.clone(),
                width: Some(image.width),
                height: Some(image.height),
                spoiler: image.spoiler,
                url: None,
                local_url: Some(image.url.clone()),
            })
            .collect();
        let reply_seq = reply.as_ref().map(|r| r.seq);
        let mut pending = chat::create_pending_message(
            &text,
            &client_nonce,
            Some(super::composer::now_iso()),
            reply,
            attachments,
        );
        pending.files = Some(
            files
                .iter()
                .map(|f| chat::ChatFile {
                    id: f.id.clone(),
                    name: f.name.clone(),
                    content_type: f.content_type.clone(),
                    size: Some(f.bytes.len() as u64),
                    url: None,
                })
                .collect(),
        );
        self.entering.insert(pending.id.clone(), Instant::now());
        self.update_conversation(friend_id, |c| c.messages.push(pending));
        let mut held: Vec<(Arc<[u8]>, String)> = images
            .iter()
            .map(|i| (i.bytes.clone(), i.content_type.clone()))
            .collect();
        let mut names: Vec<String> = images.iter().map(super::attach::image_name).collect();
        for file in &files {
            held.push((file.bytes.clone(), file.content_type.clone()));
            names.push(file.name.clone());
        }
        self.outgoing.insert(
            client_nonce.clone(),
            super::attach::Outgoing::for_support(friend_id, text, reply_seq, held, names),
        );
        self.deliver_images(&client_nonce, cx);
    }

    /// A support message's files go to Chatwoot with its text.
    pub(super) fn deliver_support_files(
        &mut self,
        nonce: &str,
        text: String,
        files: Vec<support::SupportFile>,
        reply_to: Option<i64>,
        window_start: i64,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let nonce = nonce.to_string();
        support::send(text, files, reply_to, cx, move |result, cx| {
            let _ = weak.update(cx, |w, cx| match result {
                Ok(stored) => {
                    w.outgoing.remove(&nonce);
                    w.settle_support_send(&nonce, stored, cx);
                }
                Err(error) => w.fail_send(
                    chat::SUPPORT_CHAT_FRIEND_ID,
                    &nonce,
                    &error,
                    window_start,
                    cx,
                ),
            });
        });
    }

    /// A support message from Chatwoot's socket: the user's own (sent from
    /// here or elsewhere) settles a pending row with the same text.
    pub(super) fn on_support_message(&mut self, dto: ChatMessageDto, cx: &mut Context<Self>) {
        let id = chat::SUPPORT_CHAT_FRIEND_ID;
        if dto.sender_id != id {
            let pending = self
                .conversations
                .iter()
                .find(|c| c.friend.id == id)
                .and_then(|c| {
                    c.messages.iter().find(|m| {
                        m.seq.is_none()
                            && m.status == ChatMessageStatus::Pending
                            && m.attachment_count() == 0
                            && m.files.is_none()
                            && m.text == dto.body
                    })
                })
                .map(|m| m.client_nonce.clone());
            if let Some(nonce) = pending {
                self.settle_support_send(&nonce, dto, cx);
                return;
            }
        }
        self.on_message(id, dto, cx);
    }

    fn solve_support(&mut self, cx: &mut Context<Self>) {
        support::resolve(cx);
        cx.notify();
    }

    /// A rating (1 to 5) for the survey message, then its optional comment.
    /// Shown at once; when Chatwoot doesn't save it, the survey goes back
    /// to what it was, so the user can try again.
    fn rate_support(&mut self, key: &str, rating: u8, send_comment: bool, cx: &mut Context<Self>) {
        let feedback = if send_comment {
            let state = self.support_field(key, RATING_COMMENT, "", true, cx);
            chat::time::js_trim(state.read(cx).as_str()).to_string()
        } else {
            String::new()
        };
        let mut target = None;
        self.update_conversation(chat::SUPPORT_CHAT_FRIEND_ID, |c| {
            if let Some(m) = c.messages.iter_mut().find(|m| m.id == key)
                && let ChatMessageKind::Rating(r) = &mut m.kind
            {
                let before = r.clone();
                r.rating = Some(rating);
                if send_comment {
                    r.feedback = feedback.clone();
                }
                target = m.seq.map(|seq| (seq, before, r.clone()));
            }
        });
        if let Some((seq, before, shown)) = target {
            let weak = cx.entity().downgrade();
            let key = key.to_string();
            support::rate(seq, rating, feedback, cx, move |saved, cx| {
                if saved {
                    return;
                }
                let _ = weak.update(cx, |w, cx| {
                    w.update_conversation(chat::SUPPORT_CHAT_FRIEND_ID, |c| {
                        if let Some(m) = c.messages.iter_mut().find(|m| m.id == key)
                            && let ChatMessageKind::Rating(r) = &mut m.kind
                            // unless Chatwoot's own answer arrived meanwhile
                            && *r == shown
                        {
                            *r = before;
                        }
                    });
                    cx.notify();
                });
            });
        }
        cx.notify();
    }

    /// The rating survey and the team's other cards (options, cards,
    /// articles, forms, email asks).
    /// `labeled`: the team member's name is right above it.
    pub(super) fn support_row(
        &mut self,
        m: &ChatMessage,
        labeled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let top = if labeled { 4. } else { 12. };
        match &m.kind {
            ChatMessageKind::Rating(rating) => self.rating_card(m, rating.clone(), cx),
            ChatMessageKind::Options(options) => self.options_card(m, options.clone(), top, cx),
            ChatMessageKind::Cards(cards) => self.cards_card(m, cards.clone(), top, cx),
            ChatMessageKind::Articles(articles) => self.articles_card(m, articles.clone(), top, cx),
            ChatMessageKind::Form(form) => self.form_card(m, form.clone(), top, cx),
            ChatMessageKind::EmailAsk(sent) => self.email_card(m, sent.clone(), top, cx),
            ChatMessageKind::Message => div()
                .mt(px(12.))
                .w_full()
                .text_center()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::SUBTLE))
                .child(m.text.clone())
                .into_any_element(),
        }
    }

    /// A card's frame, as the rating survey's: the team's text on top (with
    /// its links), then the card's parts.
    fn card_frame(&mut self, m: &ChatMessage, top: f32, cx: &mut Context<Self>) -> gpui::Div {
        let key = super::composer::item_key(m);
        let text = (!m.text.is_empty()).then(|| {
            div()
                .text_color(hex(theme::MUTED))
                .child(self.selectable_body(&key, &m.text, m.rich.as_deref(), hex(0x7aa2ff), cx))
        });
        div()
            .mt(px(top))
            .w_full()
            .max_w(px(420.))
            .p(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(text)
    }

    /// What went wrong with a card's answer, under it.
    fn answer_note(&self, m: &ChatMessage) -> Option<AnyElement> {
        let key = super::composer::item_key(m);
        self.support_answer_failed.get(&key).map(|hint| {
            div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::ERROR))
                .child(tr(hint))
                .into_any_element()
        })
    }

    /// Sends a card's answer; the card shows it at once (`apply`) and goes
    /// back (`undo`) when Chatwoot doesn't save it.
    fn send_answer(
        &mut self,
        m: &ChatMessage,
        email: Option<String>,
        values: serde_json::Value,
        apply: impl Fn(&mut ChatMessageKind) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(seq) = m.seq else { return };
        let key = super::composer::item_key(m);
        if self.support_answering.contains(&key) {
            return;
        }
        let before = m.kind.clone();
        let id = m.id.clone();
        self.update_conversation(chat::SUPPORT_CHAT_FRIEND_ID, |c| {
            if let Some(m) = c.messages.iter_mut().find(|x| x.id == id) {
                apply(&mut m.kind);
            }
        });
        self.support_answering.insert(key.clone());
        self.support_answer_failed.remove(&key);
        let weak = cx.entity().downgrade();
        support::answer(seq, email, values, cx, move |saved, cx| {
            let _ = weak.update(cx, |w, cx| {
                w.support_answering.remove(&key);
                if !saved {
                    w.support_answer_failed
                        .insert(key.clone(), "support.answer_failed");
                    w.update_conversation(chat::SUPPORT_CHAT_FRIEND_ID, |c| {
                        if let Some(m) = c.messages.iter_mut().find(|x| x.id == id) {
                            m.kind = before;
                        }
                    });
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Choices from the team: one tap answers; the pick stays lit.
    fn options_card(
        &mut self,
        m: &ChatMessage,
        options: chat::ChatOptions,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = super::composer::item_key(m);
        let answered = options.selected.is_some();
        let buttons = options
            .items
            .iter()
            .enumerate()
            .map(|(index, option)| {
                let selected = options
                    .selected
                    .as_ref()
                    .is_some_and(|s| *s == option.title || *s == option.value);
                let label = if option.title.is_empty() {
                    option.value.clone()
                } else {
                    option.title.clone()
                };
                let message = m.clone();
                let option = option.clone();
                choice(
                    SharedString::from(format!("option-{key}-{index}")),
                    label.into(),
                    selected,
                    answered,
                    cx.listener(move |w, _, _, cx| {
                        let picked = if option.title.is_empty() {
                            option.value.clone()
                        } else {
                            option.title.clone()
                        };
                        w.send_answer(
                            &message,
                            None,
                            serde_json::json!([{ "title": option.title, "value": option.value }]),
                            move |kind| {
                                if let ChatMessageKind::Options(o) = kind {
                                    o.selected = Some(picked.clone());
                                }
                            },
                            cx,
                        )
                    }),
                )
            })
            .collect::<Vec<_>>();
        let note = self.answer_note(m);
        self.card_frame(m, top, cx)
            .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
            .children(note)
            .into_any_element()
    }

    /// Cards: a picture, a title, a description and buttons (a link opens;
    /// a plain button sends its text).
    fn cards_card(
        &mut self,
        m: &ChatMessage,
        cards: Vec<chat::ChatCard>,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = super::composer::item_key(m);
        let mut frame = self.card_frame(m, top, cx);
        for (index, card) in cards.iter().enumerate() {
            let picture = self.picture(card.media_url.as_deref(), (CARD_PICTURE * 2.) as u32, cx);
            let actions = card.actions.iter().enumerate().map(|(a, action)| {
                let action = action.clone();
                button(
                    SharedString::from(format!("card-{key}-{index}-{a}")),
                    ButtonTheme::Outline,
                )
                .small(true)
                .label(action.text.clone())
                .on_click(cx.listener(move |w, _, _, cx| match &action.link {
                    Some(url) => w.open_link(url, cx),
                    None => w.send_support_text(action.text.clone(), cx),
                }))
            });
            frame = frame.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .children(picture.map(|p| {
                                div()
                                    .size(px(CARD_PICTURE))
                                    .flex_none()
                                    .rounded(px(6.))
                                    .overflow_hidden()
                                    .child(crate::components::cover::cover_rounded(p, 6.))
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(card.title.clone()),
                                    )
                                    .when(!card.description.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(hex(theme::SUBTLE))
                                                .child(card.description.clone()),
                                        )
                                    }),
                            ),
                    )
                    .when(!card.actions.is_empty(), |d| {
                        d.child(div().flex().flex_wrap().gap(px(8.)).children(actions))
                    }),
            );
        }
        frame.into_any_element()
    }

    /// Help center articles: each a row that opens it.
    fn articles_card(
        &mut self,
        m: &ChatMessage,
        articles: Vec<chat::ChatArticle>,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = super::composer::item_key(m);
        let rows = articles
            .iter()
            .enumerate()
            .map(|(index, article)| {
                let link = article.link.clone();
                div()
                    .id(SharedString::from(format!("article-{key}-{index}")))
                    .map(focus::keyboard_button)
                    .mx(px(-8.))
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(6.))
                    .transitions(|t| t.bg(millis(150).with_easing(ease)))
                    .hover(|s| s.bg(white(0.06)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |w, _, _, cx| w.open_link(&link, cx)))
                    .flex()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("link-external-14"))
                            .size(px(14.))
                            .mt(px(3.))
                            .flex_none()
                            .text_color(hex(theme::BODY)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(article.title.clone()),
                            )
                            .when(!article.description.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .line_clamp(2)
                                        .child(article.description.clone()),
                                )
                            }),
                    )
            })
            .collect::<Vec<_>>();
        self.card_frame(m, top, cx)
            .child(div().flex().flex_col().gap(px(2.)).children(rows))
            .into_any_element()
    }

    /// A card's text field (made on first use, holding `default`), by
    /// message and field. `live`: the window redraws as it is typed in (a
    /// Send that follows it).
    fn support_field(
        &mut self,
        key: &str,
        name: &str,
        default: &str,
        live: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Entity<gpui_elements::editable_text::EditableTextState> {
        let id = format!("{key}|{name}");
        if let Some(state) = self.support_fields.get(&id) {
            return state.clone();
        }
        let state = crate::components::text_field::text_state(cx);
        if !default.is_empty() {
            state.update(cx, |t, cx| t.emplace(default, cx));
        }
        if live {
            self._subs.push(cx.subscribe(
                &state,
                |_: &mut Self, _, _: &gpui_elements::editable_text::TextChanged, cx| cx.notify(),
            ));
        }
        self.support_fields.insert(id, state.clone());
        state
    }

    /// A form from the team: its fields, then Send; once sent, what was sent.
    fn form_card(
        &mut self,
        m: &ChatMessage,
        form: chat::ChatForm,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = super::composer::item_key(m);
        if let Some(sent) = &form.submitted {
            let rows = sent.iter().map(|(name, value)| {
                let label = form
                    .fields
                    .iter()
                    .find(|f| f.name == *name)
                    .map_or(name.clone(), |f| f.label.clone());
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(label),
                    )
                    .child(div().text_color(hex(theme::MUTED)).child(value.clone()))
            });
            return self
                .card_frame(m, top, cx)
                .child(div().flex().flex_col().gap(px(8.)).children(rows))
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(tr("support.form_sent")),
                )
                .into_any_element();
        }
        let mut fields = Vec::new();
        for field in &form.fields {
            let label = div()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .child(if field.required {
                    format!("{} *", field.label)
                } else {
                    field.label.clone()
                });
            let input = match &field.kind {
                chat::ChatFormFieldKind::Select(choices) => {
                    let choice_key = format!("{key}|{}", field.name);
                    // the form's default shows as picked until another is
                    let picked = self
                        .support_choices
                        .get(&choice_key)
                        .cloned()
                        .or_else(|| (!field.default.is_empty()).then(|| field.default.clone()));
                    let chips = choices.iter().enumerate().map(|(index, item)| {
                        let selected = picked.as_deref() == Some(item.value.as_str());
                        let (choice_key, value) = (choice_key.clone(), item.value.clone());
                        choice(
                            SharedString::from(format!("choice-{choice_key}-{index}")),
                            item.title.clone().into(),
                            selected,
                            false,
                            cx.listener(move |w, _, _, cx| {
                                w.support_choices.insert(choice_key.clone(), value.clone());
                                cx.notify();
                            }),
                        )
                    });
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .children(chips)
                        .into_any_element()
                }
                _ => {
                    let state = self.support_field(&key, &field.name, &field.default, false, cx);
                    text_field(
                        SharedString::from(format!("form-{key}-{}", field.name)),
                        &state,
                        field.placeholder.clone(),
                        FieldTheme::Dark,
                    )
                    .into_any_element()
                }
            };
            fields.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label)
                    .child(input),
            );
        }
        let message = m.clone();
        let fields_spec = form.fields.clone();
        let send = button(
            SharedString::from(format!("form-send-{key}")),
            ButtonTheme::Primary,
        )
        .label(
            form.button_label
                .clone()
                .map(SharedString::from)
                .unwrap_or_else(|| tr("support.form_send")),
        )
        .on_click(cx.listener(move |w, _, _, cx| w.submit_form(&message, &fields_spec, cx)))
        .self_start();
        let note = self.answer_note(m);
        self.card_frame(m, top, cx)
            .children(fields)
            .child(send)
            .children(note)
            .into_any_element()
    }

    /// The form's values go when the required ones are there and the emails
    /// look like emails; else the card says what's missing.
    fn submit_form(
        &mut self,
        m: &ChatMessage,
        fields: &[chat::ChatFormField],
        cx: &mut Context<Self>,
    ) {
        let key = super::composer::item_key(m);
        let mut values = Vec::new();
        for field in fields {
            let value = match &field.kind {
                chat::ChatFormFieldKind::Select(_) => self
                    .support_choices
                    .get(&format!("{key}|{}", field.name))
                    .cloned()
                    .unwrap_or_else(|| field.default.clone()),
                // what the field shows (its default, unless changed)
                _ => {
                    let state = self.support_field(&key, &field.name, &field.default, false, cx);
                    chat::time::js_trim(state.read(cx).as_str()).to_string()
                }
            };
            let invalid = (field.required && value.is_empty())
                || (field.kind == chat::ChatFormFieldKind::Email
                    && !value.is_empty()
                    && !looks_like_email(&value));
            if invalid {
                self.support_answer_failed
                    .insert(key, "support.form_incomplete");
                cx.notify();
                return;
            }
            values.push((field.name.clone(), value));
        }
        let json = serde_json::Value::Array(
            values
                .iter()
                .map(|(name, value)| serde_json::json!({ "name": name, "value": value }))
                .collect(),
        );
        self.send_answer(
            m,
            None,
            json,
            move |kind| {
                if let ChatMessageKind::Form(form) = kind {
                    form.submitted = Some(values.clone());
                }
            },
            cx,
        );
    }

    /// The team asks for an email: a field and Send; once sent, the email.
    fn email_card(
        &mut self,
        m: &ChatMessage,
        sent: Option<String>,
        top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = super::composer::item_key(m);
        if let Some(email) = sent {
            return self
                .card_frame(m, top, cx)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            svg()
                                .path(icon("check-circle-14"))
                                .size(px(14.))
                                .flex_none()
                                .text_color(hex(theme::BODY)),
                        )
                        .child(div().text_color(hex(theme::MUTED)).child(email)),
                )
                .into_any_element();
        }
        let state = self.support_field(&key, "email", "", false, cx);
        let message = m.clone();
        let field_state = state.clone();
        let note = self.answer_note(m);
        self.card_frame(m, top, cx)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(text_field(
                        SharedString::from(format!("email-{key}")),
                        &state,
                        tr("support.email_placeholder"),
                        FieldTheme::Dark,
                    )))
                    .child(
                        button(
                            SharedString::from(format!("email-send-{key}")),
                            ButtonTheme::Primary,
                        )
                        .label(tr("support.form_send"))
                        .on_click(cx.listener(move |w, _, _, cx| {
                            let email =
                                chat::time::js_trim(field_state.read(cx).as_str()).to_string();
                            if !looks_like_email(&email) {
                                let key = super::composer::item_key(&message);
                                w.support_answer_failed.insert(key, "support.email_invalid");
                                cx.notify();
                                return;
                            }
                            let shown = email.clone();
                            w.send_answer(
                                &message,
                                Some(email),
                                serde_json::Value::Null,
                                move |kind| *kind = ChatMessageKind::EmailAsk(Some(shown.clone())),
                                cx,
                            );
                        })),
                    ),
            )
            .children(note)
            .into_any_element()
    }

    /// A message's files (support), each a tile that opens it once sent.
    pub(super) fn render_files(&self, m: &ChatMessage, key: &str) -> Option<AnyElement> {
        let files = m.files.clone().filter(|f| !f.is_empty() && !m.is_hidden)?;
        let tiles = files.into_iter().enumerate().map(|(index, file)| {
            let url = file.url.clone();
            div()
                .id(SharedString::from(format!("file-{key}-{index}")))
                .w(px(FILE_TILE))
                .max_w_full()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(12.))
                .bg(hex(POP))
                .border_1()
                .border_color(theme::border())
                .flex()
                .items_center()
                .gap(px(10.))
                .when_some(url, |d, url| {
                    d.map(focus::keyboard_button)
                        .cursor_pointer()
                        .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                        .hover(|s| s.border_color(white(0.3)))
                        // the support team's own server: no leaving prompt
                        .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                })
                .child(super::attach::file_glyph(&file, 20.))
                .child(super::attach::file_label(&file))
        });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(tiles)
                .into_any_element(),
        )
    }

    /// A card's button without a link: its text goes as the user's message.
    pub(super) fn send_support_text(&mut self, text: String, cx: &mut Context<Self>) {
        let id = chat::SUPPORT_CHAT_FRIEND_ID;
        let nonce = uuid::Uuid::new_v4().to_string();
        let pending = chat::create_pending_message(
            &text,
            &nonce,
            Some(super::composer::now_iso()),
            None,
            Vec::new(),
        );
        self.entering.insert(pending.id.clone(), Instant::now());
        self.update_conversation(id, |c| c.messages.push(pending));
        self.stick_bottom = true;
        let window_start = self.start_rate_window();
        self.deliver_support(id, &text, &nonce, None, window_start, cx);
        cx.notify();
    }

    /// The satisfaction survey: five ratings, then an optional comment.
    fn rating_card(
        &mut self,
        m: &ChatMessage,
        rating: chat::ChatRating,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = m.id.clone();
        let commented = !rating.feedback.is_empty();
        // a rating is sent when picked: the buttons lock then (the comment
        // can still follow)
        let rated = rating.rating.is_some();
        // each survey keeps its own comment
        let comment_state = self.support_field(&key, RATING_COMMENT, "", true, cx);
        let empty = chat::time::js_trim(comment_state.read(cx).as_str()).is_empty();
        let buttons = (1..=5u8).map(|value| {
            let selected = rating.rating == Some(value);
            let key = key.clone();
            choice(
                SharedString::from(format!("rating-{key}-{value}")),
                tr(&format!("support.rating_{value}")),
                selected,
                rated,
                cx.listener(move |w, _, _, cx| w.rate_support(&key, value, false, cx)),
            )
            .flex_1()
        });
        let comment = rating.rating.filter(|_| !commented).map(|value| {
            let key = key.clone();
            div()
                .flex()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(text_field(
                    SharedString::from(format!("rating-comment-{key}")),
                    &comment_state,
                    tr("support.rating_comment"),
                    FieldTheme::Dark,
                )))
                .child(
                    button(
                        SharedString::from(format!("rating-send-{key}")),
                        ButtonTheme::Primary,
                    )
                    .label(tr("support.rating_send"))
                    .disabled(empty)
                    .on_click(
                        cx.listener(move |w, _, _, cx| w.rate_support(&key, value, true, cx)),
                    ),
                )
        });
        div()
            .mt(px(12.))
            .w_full()
            .max_w(px(420.))
            .p(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("support.rating_title")),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(if commented {
                                tr("support.rating_thanks")
                            } else {
                                tr("support.rating_description")
                            }),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
            .children(comment)
            .into_any_element()
    }

    /// No messages yet: how to start.
    pub(super) fn support_empty_state(&self) -> AnyElement {
        div()
            .size_full()
            .px(px(64.))
            .py(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(56.))
                    .rounded(px(12.))
                    .bg(hex(POP))
                    .border_1()
                    .border_color(theme::border())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        img("images/support-avatar.svg")
                            .size(px(36.))
                            .rounded(px(6.)),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("support.empty_title")),
                    )
                    // full width: GPUI centers a line in the width it was laid
                    // out for
                    .child(
                        div()
                            .w_full()
                            .max_w(px(380.))
                            .text_size(px(theme::HINT_SIZE))
                            .line_height(px(20.))
                            .text_color(hex(theme::SUBTLE))
                            .text_center()
                            .child(tr("support.empty_description")),
                    ),
            )
            .into_any_element()
    }

    /// Mark as solved, in the header of an open support conversation.
    pub(super) fn support_solve_button(
        &self,
        c: &ChatConversation,
        show_controls: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !solve_shown(c) {
            return None;
        }
        Some(
            div()
                .id("support-solve")
                .map(focus::keyboard_button)
                // no-drag: above the header's drag area
                .occlude()
                .ml_auto()
                .when(!show_controls, |d| d.mr(px(8.)))
                .flex_none()
                .h(px(28.))
                .px(px(10.))
                .rounded(px(6.))
                .bg(white(0.0))
                .transitions(|t| t.bg(millis(200).with_easing(ease)))
                .hover(|s| s.bg(white(0.08)))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::BODY))
                .on_click(cx.listener(|w, _, _, cx| {
                    cx.stop_propagation();
                    w.solve_support(cx);
                }))
                .child(
                    svg()
                        .path(icon("check-circle-14"))
                        .size(px(14.))
                        .flex_none()
                        .text_color(hex(theme::BODY)),
                )
                .child(tr("support.mark_solved"))
                .into_any_element(),
        )
    }
}

// ---- the support service's hooks ----------------------------------------------

/// A message on Chatwoot's socket (an agent's, an activity, the survey, or
/// the user's own from another device).
pub fn on_message(message: ChatMessageDto, cx: &mut gpui::App) {
    super::with_window(cx, |w, cx| w.on_support_message(message, cx));
}

/// The conversation was solved, reopened or started: the header, the hint
/// and the list redraw (a new conversation joins the list).
pub fn on_state_changed(cx: &mut gpui::App) {
    super::with_window(cx, |w, cx| {
        w.add_support_conversation();
        if let Some(c) = w.conversations.iter_mut().find(|c| c.friend.is_support())
            && c.messages.is_empty()
        {
            c.last_message = support::last_message();
        }
        cx.notify();
    });
}

/// The socket came back: the history starts over from the latest page, so
/// replies missed while away (even more than a page) load by scrolling up.
pub fn resync(cx: &mut gpui::App) {
    super::with_window(cx, |w, cx| {
        let loaded = w
            .conversations
            .iter()
            .any(|c| c.friend.is_support() && c.load_state == chat::ChatLoadState::Loaded);
        if loaded {
            w.load_latest(chat::SUPPORT_CHAT_FRIEND_ID, true, cx);
        }
    });
}

/// A survey answer saved elsewhere (or refused): the message as Chatwoot has it.
pub fn on_message_updated(message: ChatMessageDto, cx: &mut gpui::App) {
    super::with_window(cx, |w, cx| {
        let id = chat::SUPPORT_CHAT_FRIEND_ID;
        w.update_conversation(id, |c| {
            chat::merge_chat_messages(
                &mut c.messages,
                vec![chat::to_chat_message(&message, id, true)],
            )
        });
        cx.notify();
    });
}
