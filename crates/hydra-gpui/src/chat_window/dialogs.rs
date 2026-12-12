//! The chat window's overlays: the message menu (React, Reply, Report), the
//! report modal and its "sent" toast, the leaving-link modal that asks
//! before an untrusted link opens.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, PathBuilder, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, millis, point, prelude::*, px, svg,
};
use hydra_core::api::Options;
use hydra_core::chat::{self, ChatMessageStatus};
use serde_json::json;

use super::{ChatWindow, mock};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::input_viewport::area_viewport;
use crate::components::modal::ModalAnim;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

pub(super) const REASON_COUNT: usize = 7;
const REASONS: [&str; REASON_COUNT] = [
    "harassment",
    "scam",
    "sexual_content",
    "hate",
    "self_harm",
    "personal_information",
    "other",
];
const REPORT_DETAILS_MAX: usize = 500;

#[derive(Clone)]
pub(super) struct MenuItem {
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    danger: bool,
    /// A danger item after other items: a line above it.
    danger_border: bool,
}

/// The key of support's attach menu (the "+" in the composer), which no
/// message has.
const ATTACH_MENU: &str = "attach";

/// The menu's height: its padding, its rows and the lines above danger rows.
fn menu_height(items: &[MenuItem]) -> f32 {
    10.0 + items.len() as f32 * 35.0
        + items.iter().filter(|i| i.danger_border).count() as f32 * 5.0
        + 2.0
}

/// The open message menu, at the press (window coordinates).
pub(super) struct MessageMenu {
    key: String,
    x: f32,
    y: f32,
    opened: Instant,
    items: Vec<MenuItem>,
}

pub(super) struct Report {
    seq: i64,
    reason: Option<&'static str>,
    /// "rate_limited" or "failed".
    error: Option<&'static str>,
    sending: bool,
    anim: ModalAnim,
    sent: bool,
}

pub(super) struct Leaving {
    url: String,
    host: String,
    insecure: bool,
    trust: bool,
    anim: ModalAnim,
}

/// The "<strong>" parts of a translation (odd indexes are bold).
pub(super) fn strong_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<strong>") {
        parts.push(rest[..start].to_string());
        let after = &rest[start + 8..];
        let end = after.find("</strong>").unwrap_or(after.len());
        parts.push(after[..end].to_string());
        rest = after.get(end + 9..).unwrap_or_default();
    }
    parts.push(rest.to_string());
    parts
}

/// The parts as one text, the odd ones bold (spaces kept at the seams).
fn bold_parts(parts: Vec<String>) -> gpui::StyledText {
    let mut text = String::new();
    let mut runs = Vec::new();
    for (i, part) in parts.into_iter().enumerate() {
        let start = text.len();
        text.push_str(&part);
        if i % 2 == 1 && !part.is_empty() {
            runs.push((
                start..text.len(),
                gpui::HighlightStyle {
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                },
            ));
        }
    }
    gpui::StyledText::new(text).with_highlights(runs)
}

fn trusted_hosts() -> Vec<String> {
    chat::parse_trusted_hosts(app::storage_get(chat::TRUSTED_LINK_HOSTS_STORAGE_KEY).as_deref())
}

impl ChatWindow {
    // ---- links ------------------------------------------------------------------

    /// Trusted https hosts open right away, others ask first.
    pub(super) fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        if chat::is_trusted_link(url, &trusted_hosts()) {
            crate::services::checkout::open_external(url);
            return;
        }
        let host = chat::parse_web_url(url)
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        self.leaving = Some(Leaving {
            url: url.to_string(),
            host,
            insecure: url.starts_with("http:"),
            trust: false,
            anim: ModalAnim::opening(),
        });
        self.dialog_focus_pending = true;
        cx.notify();
    }

    fn leaving_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(l) = self.leaving.as_ref() else {
            return;
        };
        if l.trust && !l.url.starts_with("http:") {
            let mut hosts = trusted_hosts();
            if chat::trust_link_host(&mut hosts, &l.host) {
                app::storage_set(
                    chat::TRUSTED_LINK_HOSTS_STORAGE_KEY,
                    &serde_json::to_string(&hosts).unwrap_or_default(),
                );
            }
        }
        crate::services::checkout::open_external(&l.url);
        self.close_leaving(cx);
    }

    /// The dialog animates out (200ms) before it goes.
    pub(super) fn close_leaving(&mut self, cx: &mut Context<Self>) {
        if let Some(l) = self.leaving.as_mut() {
            l.anim.close();
        }
        cx.notify();
    }

    // ---- the message menu ---------------------------------------------------------

    pub(super) fn show_message_menu(&mut self, key: &str, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(c) = self.active_conversation() else {
            return;
        };
        let Some(message) = c
            .messages
            .iter()
            .find(|m| super::composer::item_key(m) == key)
        else {
            return;
        };
        let can_reply = c.can_send
            && (!c.friend.is_hydra_account() || c.friend.is_support())
            && message.seq.is_some()
            && message.status == ChatMessageStatus::Sent
            && !message.is_hidden;
        // no reactions in the Hydra team's conversations
        let can_act = can_reply && !c.friend.is_hydra_account();
        let can_report = !c.friend.is_hydra_account()
            && !message.from_me
            && message.seq.is_some()
            && !message.is_hidden;
        let mut items = Vec::new();
        let item = |id, label: SharedString, icon, danger| MenuItem {
            id,
            label,
            icon,
            danger,
            danger_border: false,
        };
        if can_act {
            items.push(item(
                "react",
                tr("chat_window.add_reaction"),
                "smiley",
                false,
            ));
        }
        if can_reply {
            items.push(item("reply", tr("chat_window.reply"), "reply-16", false));
        }
        if !message.is_hidden && !message.text.is_empty() {
            items.push(item("copy", tr("chat_window.copy"), "copy-16", false));
        }
        if can_report {
            let mut report = item("report", tr("chat_window.report_message"), "report", true);
            // the menu draws a line above danger items, unless it is the only one
            report.danger_border = !items.is_empty();
            items.push(report);
        }
        if items.is_empty() {
            return;
        }
        self.reaction_bar = None;
        self.menu = Some(MessageMenu {
            key: key.to_string(),
            x,
            y,
            opened: Instant::now(),
            items,
        });
        cx.notify();
    }

    /// Support's attach menu is open (its "+" stays lit).
    pub(super) fn attach_menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| m.key == ATTACH_MENU)
    }

    /// Support's "+": the attach menu above it (attach files, attach
    /// Hydra's logs), its left edge on the button's; again, it closes.
    pub(super) fn toggle_attach_menu(&mut self, cx: &mut Context<Self>) {
        if self.attach_menu_open() {
            self.menu = None;
            cx.notify();
            return;
        }
        let Some(anchor) = self.attach_anchor.get() else {
            return;
        };
        let item = |id, label: SharedString, icon| MenuItem {
            id,
            label,
            icon,
            danger: false,
            danger_border: false,
        };
        let items = vec![
            item("attach_files", tr("support.attach_files"), "file"),
            item(
                "attach_logs",
                tr("support.attach_logs"),
                "bp-fe-terminal-window",
            ),
        ];
        self.reaction_bar = None;
        self.menu = Some(MessageMenu {
            key: ATTACH_MENU.to_string(),
            x: f32::from(anchor.left()),
            y: f32::from(anchor.top()) - menu_height(&items) - 6.0,
            opened: Instant::now(),
            items,
        });
        cx.notify();
    }

    fn menu_activated(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        let key = menu.key;
        match id {
            // the reaction bar over that message
            "react" => {
                self.reaction_bar_below = false;
                self.reaction_bar = Some((key, Instant::now()));
                self.picker = None;
            }
            "reply" => {
                let seq = self
                    .active_conversation()
                    .and_then(|c| {
                        c.messages
                            .iter()
                            .find(|m| super::composer::item_key(m) == key)
                    })
                    .and_then(|m| m.seq);
                self.set_reply(seq, window, cx);
            }
            "copy" => {
                let selected = self.selectable.get(&key).and_then(|b| b.selected(cx));
                let whole = || {
                    self.active_conversation().and_then(|c| {
                        c.messages
                            .iter()
                            .find(|m| super::composer::item_key(m) == key)
                            .map(|m| m.text.clone())
                    })
                };
                if let Some(text) = selected.or_else(whole) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }
            "attach_files" => self.add_images(cx),
            "attach_logs" => self.attach_logs(cx),
            "report" => {
                if let Some(seq) = key.strip_prefix("seq:").and_then(|s| s.parse().ok()) {
                    let details = self.report_details.clone();
                    details.update(cx, |t, cx| t.emplace("", cx));
                    self.report = Some(Report {
                        seq,
                        reason: None,
                        error: None,
                        sending: false,
                        anim: ModalAnim::opening(),
                        sent: false,
                    });
                    self.dialog_focus_pending = true;
                }
            }
            _ => {}
        }
        cx.notify();
    }

    // ---- reports ---------------------------------------------------------------------

    /// The details take 500 characters at most.
    pub(super) fn report_details_edited(&mut self, cx: &mut Context<Self>) {
        let text = self.report_details.read(cx).as_str().to_string();
        if text.chars().count() > REPORT_DETAILS_MAX {
            let cut: String = text.chars().take(REPORT_DETAILS_MAX).collect();
            let state = self.report_details.clone();
            state.update(cx, |t, cx| t.emplace(&cut, cx));
        }
        cx.notify();
    }

    fn submit_report(&mut self, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let details = chat::time::js_trim(self.report_details.read(cx).as_str()).to_string();
        let Some(report) = self.report.as_mut() else {
            return;
        };
        let Some(reason) = report.reason else { return };
        if report.sending {
            return;
        }
        report.sending = true;
        report.error = None;
        let seq = report.seq;
        let mut body = json!({ "reason": reason });
        if !details.is_empty() {
            body["description"] = json!(details);
        }
        let path = chat::chat_path(&friend_id, &format!("messages/{seq}/report"));
        let mocked = mock();
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-report",
            move || -> Result<(), String> {
                if mocked {
                    // a mock report: nothing leaves the app
                    std::thread::sleep(Duration::from_millis(600));
                    return Ok(());
                }
                api.post(&path, &body, Options::default())
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            },
            move |result, cx| {
                let _ = weak.update(cx, |w, cx| {
                    match result {
                        Ok(()) => w.close_report(true, cx),
                        Err(error) => {
                            if let Some(r) = w.report.as_mut() {
                                r.sending = false;
                                r.error = Some(match chat::get_report_error_kind(&error) {
                                    chat::ChatReportErrorKind::RateLimited => "rate_limited",
                                    _ => "failed",
                                });
                            }
                        }
                    }
                    cx.notify();
                });
            },
        );
        cx.notify();
    }

    /// The dialog animates out (200ms); a sent report shows the confirmation.
    pub(super) fn close_report(&mut self, sent: bool, cx: &mut Context<Self>) {
        let Some(report) = self.report.as_mut() else {
            return;
        };
        if report.sending && !sent {
            return;
        }
        report.sending = false;
        report.sent = sent;
        report.anim.close();
        cx.notify();
    }

    fn show_report_sent(&mut self, cx: &mut Context<Self>) {
        self.report_sent_at = Some(Instant::now());
        self.report_sent_task = Some(cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::REPORT_SENT_DURATION_MS))
                .await;
            let _ = w.update(cx, |w, cx| {
                w.report_sent_at = None;
                cx.notify();
            });
        }));
    }

    /// Escape: the dialogs first (window_key's order).
    pub(super) fn close_dialog_layer(&mut self, cx: &mut Context<Self>) -> bool {
        if self.report.as_ref().is_some_and(|r| !r.anim.closing) {
            self.close_report(false, cx);
            return true;
        }
        if self.leaving.as_ref().is_some_and(|l| !l.anim.closing) {
            self.close_leaving(cx);
            return true;
        }
        false
    }

    pub(super) fn close_menu_layer(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    // ---- rendering ---------------------------------------------------------------------

    /// The menu: #0d0d0d, radius 6, padding 4, rows of 35px; kept 10px
    /// inside the window; fades in from 4px above (0.15s ease-out).
    fn render_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.menu.as_ref()?;
        let t = (menu.opened.elapsed().as_secs_f32() / 0.15).min(1.0);
        if t < 1.0 {
            window.request_animation_frame();
        }
        let eased = theme::cubic_bezier(0.0, 0.0, 0.58, 1.0, t);
        let size = window.viewport_size();
        let (ww, wh) = (f32::from(size.width), f32::from(size.height));
        let width = 180.0;
        let height = menu_height(&menu.items);
        let x = if menu.x + width > ww {
            ww - width - 10.0
        } else {
            menu.x
        };
        let y = if menu.y + height > wh {
            wh - height - 10.0
        } else {
            menu.y
        };
        let items = menu.items.clone();
        Some(
            div()
                .id("chat-menu")
                .absolute()
                .left(px(x))
                .top(px(y - 4.0 * (1.0 - eased)))
                .opacity(eased)
                .min_w(px(width))
                .p(px(4.))
                .rounded(px(6.))
                .bg(hex(theme::DARK_BACKGROUND))
                .border_1()
                .border_color(theme::border())
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(4.), theme::black(0.4)).blur_radius(px(12.)),
                ])
                // a press inside reaches nothing under the menu
                .map(crate::overlay::block_presses)
                .on_mouse_down_out(cx.listener(|w, e: &gpui::MouseDownEvent, _, cx| {
                    // a press on the "+" is its click's: it closes its menu
                    let on_plus = w.attach_menu_open()
                        && w.attach_anchor
                            .get()
                            .is_some_and(|b| b.contains(&e.position));
                    if !on_plus {
                        w.menu = None;
                        cx.notify();
                    }
                }))
                .flex()
                .flex_col()
                .children(items.into_iter().map(|item| {
                    let id = item.id;
                    let group: SharedString = format!("chat-menu-{id}").into();
                    let fg = if item.danger {
                        hex(theme::ERROR)
                    } else {
                        hex(theme::MUTED)
                    };
                    let hover_fg = if item.danger {
                        hex(theme::ERROR)
                    } else {
                        hex(theme::BODY)
                    };
                    div()
                        .flex()
                        .flex_col()
                        .when(item.danger_border, |d| {
                            d.child(
                                div()
                                    .h(px(5.))
                                    .pt(px(4.))
                                    .child(div().h(px(1.)).bg(theme::border())),
                            )
                        })
                        .child(
                            div()
                                .id(group.clone())
                                .group(group.clone())
                                .h(px(35.))
                                .px(px(12.))
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .transitions(|t| t.bg(millis(100).with_easing(theme::ease_in_out)))
                                .map(|d| {
                                    if item.danger {
                                        d.hover(|s| s.bg(theme::rgba8(225, 29, 72, 0.18)))
                                            .active(|s| s.bg(theme::rgba8(225, 29, 72, 0.28)))
                                    } else {
                                        d.hover(|s| s.bg(white(0.15))).active(|s| s.bg(white(0.22)))
                                    }
                                })
                                .on_click(cx.listener(move |w, _, window, cx| {
                                    w.menu_activated(id, window, cx)
                                }))
                                .child(
                                    svg()
                                        .path(icon(item.icon))
                                        .size(px(16.))
                                        .text_color(fg)
                                        .group_hover(group.clone(), move |s| {
                                            s.text_color(hover_fg)
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(theme::BODY_SIZE))
                                        .text_color(fg)
                                        .group_hover(group, move |s| s.text_color(hover_fg))
                                        .child(item.label),
                                ),
                        )
                })),
        )
        .map(|e| e.into_any_element())
    }

    /// The modal frame: the backdrop (.5 to .7 over 0.4s, out in 0.2s) and
    /// the 400px dialog (opacity and scale 0.5 to 1 over 0.2s), with its
    /// close button.
    fn dialog_frame(
        &self,
        id: &'static str,
        anim: &ModalAnim,
        window: &mut Window,
        body: AnyElement,
        on_close: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Instant::now();
        if anim.running(now) {
            window.request_animation_frame();
        }
        let card_t = anim.card.value(now);
        let back_t = anim.backdrop.value(now);
        let alpha = if anim.closing {
            0.7 * back_t
        } else {
            0.5 + 0.2 * back_t
        };
        // the modal's scale and fade, in and out: scale .5 to 1 around the
        // card's center, with the opacity (components/modal.rs)
        let scale = 0.5 + 0.5 * card_t;
        let room = f32::from(window.viewport_size().width) - 48.0;
        div()
            .id(id)
            .absolute()
            .inset_0()
            .map(crate::overlay::block_presses)
            .bg(theme::black(alpha))
            .p(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .id(SharedString::from(format!("{id}-card")))
                    .map(crate::overlay::block_presses)
                    .relative()
                    .w(px(400f32.min(room)))
                    .max_h_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .opacity(card_t)
                    .when(card_t < 0.999, |d| {
                        d.transform(gpui::ElementTransform::scale(scale))
                    })
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::border())
                    .bg(hex(theme::BACKGROUND))
                    .overflow_hidden()
                    .child(div().flex_none().w(px(400f32.min(room) - 2.)).child(body))
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-close")))
                            // a button: the ring and the hover's look on
                            // keyboard focus
                            .tab_index(0)
                            .focus_visible(|s| {
                                crate::components::focus::focus_ring(s).bg(white(0.08))
                            })
                            .absolute()
                            .top(px(12.))
                            .right(px(12.))
                            .size(px(28.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .group(SharedString::from(format!("{id}-close")))
                            .hover(|s| s.bg(white(0.08)))
                            .cursor_pointer()
                            .on_click(cx.listener(move |w, _, _, cx| on_close(w, cx)))
                            .child(
                                svg()
                                    .path(icon("x-16"))
                                    .size(px(16.))
                                    .text_color(hex(theme::BODY))
                                    .group_hover(SharedString::from(format!("{id}-close")), |s| {
                                        s.text_color(hex(theme::MUTED))
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_report(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(report) = self.report.as_ref() else {
            if self.leaving.is_none() {
                let own: Vec<gpui::FocusHandle> = self.reason_focus.clone();
                let own: Vec<&gpui::FocusHandle> = own.iter().collect();
                self.dialog_opener.give_back(&own, window, cx);
            }
            return None;
        };
        if std::mem::take(&mut self.dialog_focus_pending) {
            // the first reason takes the focus
            let first = self.reason_focus[0].clone();
            self.dialog_opener.take(&first, window, cx);
            window.focus(&first, cx);
        }
        if report.anim.done(Instant::now()) {
            let sent = report.sent;
            self.report = None;
            if sent {
                self.show_report_sent(cx);
            }
            cx.notify();
            return None;
        }
        let selected = report.reason;
        let sending = report.sending;
        let error = report.error;
        let details = self.report_details.clone();
        let count = details.read(cx).as_str().chars().count();
        // the reasons are a radio group: Tab reaches the checked one (or the
        // first, the last going back) and leaves the group; the arrows move
        // and check; Space checks; Enter submits the form; keyboard focus
        // draws a 2px muted outline 2px out
        let handles = self.reason_focus.clone();
        let checked_at = selected.and_then(|s| REASONS.iter().position(|r| *r == s));
        let pill = |reason: &'static str, cx: &mut Context<Self>| {
            let on = selected == Some(reason);
            let group: SharedString = format!("reason-{reason}").into();
            let i = REASONS.iter().position(|r| *r == reason).unwrap_or(0);
            let n = REASONS.len();
            let focus = handles[i]
                .clone()
                .tab_stop(checked_at.is_none_or(|c| c == i));
            let (first, last) = (handles[0].clone(), handles[n - 1].clone());
            div()
                .id(group.clone())
                .track_focus(&focus)
                .map(|d| crate::components::focus::keyboard_button_muted(d, 2.))
                .when(checked_at.is_none(), |d| {
                    d.on_action(move |_: &crate::components::focus::FocusNext, window, cx| {
                        window.focus(&last, cx);
                        window.focus_next(cx);
                    })
                    .on_action(
                        move |_: &crate::components::focus::FocusPrevious, window, cx| {
                            window.focus(&first, cx);
                            window.focus_prev(cx);
                        },
                    )
                })
                .on_key_down(cx.listener(move |w, ev: &gpui::KeyDownEvent, window, cx| {
                    let to = match ev.keystroke.key.as_str() {
                        "up" | "left" => (i + n - 1) % n,
                        "down" | "right" => (i + 1) % n,
                        "enter" => {
                            // Enter submits (its release doesn't click too)
                            window.prevent_default();
                            cx.stop_propagation();
                            w.submit_report(cx);
                            return;
                        }
                        _ => return,
                    };
                    cx.stop_propagation();
                    let handle = w.reason_focus[to].clone();
                    window.focus(&handle, cx);
                    if let Some(r) = w.report.as_mut().filter(|r| !r.sending) {
                        r.reason = Some(REASONS[to]);
                        cx.notify();
                    }
                }))
                .group(group.clone())
                .h(px(30.))
                .px(px(13.))
                .rounded(px(15.))
                .flex()
                .items_center()
                .bg(if on { hex(theme::MUTED) } else { white(0.0) })
                .border_1()
                .border_color(if on { white(0.0) } else { white(0.12) })
                .transitions(|t| {
                    t.bg(millis(150).with_easing(ease))
                        .border_color(millis(150).with_easing(ease))
                })
                .when(!on, |d| d.hover(|s| s.border_color(white(0.3))))
                .cursor_pointer()
                .on_click(cx.listener(move |w, _, _, cx| {
                    if let Some(r) = w.report.as_mut().filter(|r| !r.sending) {
                        r.reason = Some(reason);
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(if on {
                            hex(theme::BACKGROUND)
                        } else {
                            hex(theme::BODY)
                        })
                        .when(!on, |d| {
                            d.group_hover(group, |s| s.text_color(hex(theme::MUTED)))
                        })
                        .child(tr(&format!("chat_window.report_reason_{reason}"))),
                )
        };
        let rows: Vec<AnyElement> = [&REASONS[0..3], &REASONS[3..6], &REASONS[6..7]]
            .into_iter()
            .map(|row| {
                div()
                    .flex()
                    .gap(px(8.))
                    .children(row.iter().map(|r| pill(r, cx)))
                    .into_any_element()
            })
            .collect();
        let can_send = selected.is_some() && error != Some("rate_limited");
        let body = div()
            .px(px(16.))
            .pt(px(20.))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tr("chat_window.report_message")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(tr("chat_window.report_reason_label")),
                    )
                    .child(div().flex().flex_col().gap(px(8.)).children(rows)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(theme::SMALL_SIZE))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(tr("chat_window.report_details")),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr("chat_window.report_details_optional")),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::TINY_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(format!("{count} / {REPORT_DETAILS_MAX}")),
                            ),
                    )
                    .child(
                        div()
                            .id("report-details")
                            .h(px(5. * 18. + 16. + 2.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(hex(theme::DARK_BACKGROUND))
                            .border_1()
                            .border_color(theme::border())
                            .transitions(|t| t.border_color(millis(200).with_easing(ease)))
                            .hover(|s| s.border_color(white(0.5)))
                            .focus(|s| s.border_color(hex(0xdadbe1)))
                            .when(sending, |d| d.opacity(theme::DISABLED_OPACITY))
                            .child(
                                area_viewport(
                                    gpui_elements::editable_text::text_area("report-details-input")
                                        .state(details.downgrade())
                                        .placeholder(tr("chat_window.report_details_placeholder"))
                                        .placeholder_color(theme::hsla(hex(theme::SUBTLE)))
                                        .caret_color(theme::hsla(hex(0xdadbe1)))
                                        .caret_w(px(1.))
                                        .size_full()
                                        .text_size(px(theme::HINT_SIZE))
                                        .line_height(px(18.))
                                        .text_color(hex(theme::MUTED)),
                                    &details,
                                )
                                .scrollbar_margin(px(12.), px(8.)),
                            ),
                    ),
            )
            .children(error.map(|e| {
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .bg(theme::rgba8(225, 29, 72, 0.12))
                    .border_1()
                    .border_color(theme::rgba8(225, 29, 72, 0.35))
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon("alert-14"))
                            .size(px(14.))
                            .mt(px(1.))
                            .flex_none()
                            .text_color(hex(0xfda4af)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(0xfda4af))
                            .child(tr(if e == "rate_limited" {
                                "chat_window.report_rate_limited"
                            } else {
                                "chat_window.report_failed"
                            })),
                    )
            }))
            .child(
                div()
                    .pt(px(4.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("report-cancel", ButtonTheme::Outline)
                            .label(tr("chat_window.cancel"))
                            .on_click(cx.listener(|w, _, _, cx| w.close_report(false, cx)))
                            .flex_1(),
                    )
                    .child(
                        button("report-send", ButtonTheme::Primary)
                            .label(tr("chat_window.report_send"))
                            .disabled(!can_send || sending)
                            .on_click(cx.listener(|w, _, _, cx| w.submit_report(cx)))
                            .flex_1(),
                    ),
            )
            .into_any_element();
        let anim = &self.report.as_ref()?.anim;
        Some(self.dialog_frame(
            "chat-report",
            anim,
            window,
            body,
            |w, cx| w.close_report(false, cx),
            cx,
        ))
    }

    fn render_leaving(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let Some(leaving) = self.leaving.as_ref() else {
            if self.report.is_none() {
                let own = self.leaving_back.clone();
                self.dialog_opener.give_back(&[&own], window, cx);
            }
            return None;
        };
        if std::mem::take(&mut self.dialog_focus_pending) {
            // Go back takes the focus
            let back = self.leaving_back.clone();
            self.dialog_opener.take(&back, window, cx);
            window.focus(&back, cx);
        }
        if leaving.anim.done(Instant::now()) {
            self.leaving = None;
            cx.notify();
            return None;
        }
        let insecure = leaving.insecure;
        let trust = leaving.trust;
        let host = leaving.host.clone();
        let url = leaving.url.clone();
        let warn = hex(theme::WARNING);
        // the leaving icon: the mark with an alert badge
        let k = 72.0 / 67.0;
        let badge = div()
            .relative()
            .w(px(72.))
            .h(px(59.))
            .child(
                svg()
                    .path(icon("hydra-logo"))
                    .absolute()
                    .left(px(4. * k))
                    .top_0()
                    .w(px(55. * k))
                    .h(px(49. * k))
                    .text_color(hex(theme::MUTED)),
            )
            .child(
                div()
                    .absolute()
                    .left(px((58. - 10.5) * k))
                    .top(px((46. - 10.5) * k))
                    .size(px(21. * k))
                    .rounded_full()
                    .bg(hex(theme::BACKGROUND)),
            )
            .child(
                div()
                    .absolute()
                    .left(px((58. - 8.) * k))
                    .top(px((46. - 8.) * k))
                    .size(px(16. * k))
                    .rounded_full()
                    .bg(if insecure { warn } else { hex(theme::MUTED) }),
            )
            .child(
                div()
                    .absolute()
                    .left(px((58. - 1.1) * k))
                    .top(px((41.6 - 1.1) * k))
                    .w(px(2.2 * k))
                    .h(px(7. * k))
                    .rounded_full()
                    .bg(hex(theme::BACKGROUND)),
            )
            .child(
                div()
                    .absolute()
                    .left(px((58. - 1.3) * k))
                    .top(px((50. - 1.3) * k))
                    .size(px(2.6 * k))
                    .rounded_full()
                    .bg(hex(theme::BACKGROUND)),
            );
        let trust_parts = strong_parts(&tr_with(
            "chat_window.leaving_trust_host",
            &[("host", host.clone().into())],
        ));
        let body = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(24.))
                    .pt(px(32.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(16.))
                    .child(badge)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .text_center()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(tr("chat_window.leaving_title")),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr("chat_window.leaving_description")),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(16.))
                    .pt(px(24.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(8.))
                            .bg(hex(theme::DARK_BACKGROUND))
                            .border_1()
                            .border_color(if insecure {
                                theme::rgba8(255, 193, 7, 0.35)
                            } else {
                                theme::border()
                            })
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        svg()
                                            .path(icon(if insecure {
                                                "unlock-14"
                                            } else {
                                                "lock-14"
                                            }))
                                            .size(px(14.))
                                            .flex_none()
                                            .text_color(if insecure {
                                                warn
                                            } else {
                                                hex(theme::SUBTLE)
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .text_size(px(theme::BODY_SIZE))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(theme::MUTED))
                                            .child(host),
                                    )
                                    .when(insecure, |d| {
                                        d.child(
                                            div()
                                                .flex_none()
                                                .px(px(8.))
                                                .py(px(2.))
                                                .rounded_full()
                                                .bg(theme::rgba8(255, 193, 7, 0.12))
                                                .text_size(px(theme::TINY_SIZE))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(warn)
                                                .child(tr("chat_window.leaving_not_secure")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .max_h(px(4. * 18.))
                                    .overflow_hidden()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::SUBTLE))
                                    .child(url),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(tr(if insecure {
                                "chat_window.leaving_insecure_warning"
                            } else {
                                "chat_window.leaving_warning"
                            })),
                    )
                    // only secure sites can skip the prompt
                    .when(!insecure, |d| {
                        d.child(
                            div()
                                .id("leaving-trust")
                                // the checkbox field: a tab stop without a ring
                                .map(crate::components::focus::keyboard_button_plain)
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .on_click(cx.listener(|w, _, _, cx| {
                                    if let Some(l) = w.leaving.as_mut() {
                                        l.trust = !l.trust;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .size(px(18.))
                                        .flex_none()
                                        .rounded(px(4.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(if trust {
                                            hex(theme::MUTED)
                                        } else {
                                            hex(theme::DARK_BACKGROUND)
                                        })
                                        .border_1()
                                        .border_color(if trust {
                                            hex(theme::MUTED)
                                        } else {
                                            theme::border()
                                        })
                                        .when(trust, |d| {
                                            d.child(
                                                svg()
                                                    .path(icon("check"))
                                                    .size(px(12.))
                                                    .text_color(hex(theme::BACKGROUND)),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(theme::BODY_SIZE))
                                        .text_color(hex(theme::BODY))
                                        .child(bold_parts(trust_parts)),
                                ),
                        )
                    })
                    .child(
                        div()
                            .pt(px(4.))
                            .flex()
                            .gap(px(8.))
                            .child(
                                button("leaving-back", ButtonTheme::Outline)
                                    .label(tr("chat_window.go_back"))
                                    .on_click(cx.listener(|w, _, _, cx| w.close_leaving(cx)))
                                    .track_focus(&self.leaving_back)
                                    .flex_1(),
                            )
                            .child(
                                button("leaving-open", ButtonTheme::Primary)
                                    .label(tr(if insecure {
                                        "chat_window.open_anyway"
                                    } else {
                                        "chat_window.open_link"
                                    }))
                                    .glyph("link-external-14", 14.)
                                    .on_click(cx.listener(|w, _, _, cx| w.leaving_confirm(cx)))
                                    .flex_1(),
                            ),
                    ),
            )
            .into_any_element();
        let anim = &self.leaving.as_ref()?.anim;
        Some(self.dialog_frame(
            "chat-leaving",
            anim,
            window,
            body,
            |w, cx| w.close_leaving(cx),
            cx,
        ))
    }

    /// The "sent" toast: rises in (~0.35s), the check draws in after 0.16s.
    pub(super) fn render_report_toast(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let started = self.report_sent_at?;
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let t = (ms / 350.0).clamp(0.0, 1.0);
        let draw = ((ms - 160.0) / 350.0).clamp(0.0, 1.0);
        if draw < 1.0 {
            window.request_animation_frame();
        }
        let eased = theme::cubic_bezier(0.16, 1.0, 0.3, 1.0, t);
        let p = theme::cubic_bezier(0.16, 1.0, 0.3, 1.0, draw);
        let room = self.list.viewport_width().max(200.0);
        let width = 360f32.min(room - 120.0) * (0.96 + 0.04 * eased);
        let check = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if p <= 0.0 {
                    return;
                }
                // M5 13 l4 4 L19 7 in a 24 box drawn at 14px: 5.66 then 14.14 long
                let k = 14.0 / 24.0;
                let at = |x: f32, y: f32| {
                    point(bounds.origin.x + px(x * k), bounds.origin.y + px(y * k))
                };
                let mut path = PathBuilder::stroke(px(3.0 * k));
                path.move_to(at(5., 13.));
                if p < 0.286 {
                    let s = p / 0.286;
                    path.line_to(at(5. + 4. * s, 13. + 4. * s));
                } else {
                    let s = (p - 0.286) / 0.714;
                    path.line_to(at(9., 17.));
                    path.line_to(at(9. + 10. * s, 17. - 10. * s));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, gpui::white());
                }
            },
        )
        .size(px(14.));
        Some(
            div()
                .absolute()
                .bottom(px(12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("chat-report-toast")
                        .relative()
                        .top(px(22. * (1. - eased)))
                        .opacity(eased)
                        .w(px(width))
                        .h(px(53.))
                        .pl(px(13.))
                        .pr(px(9.))
                        .rounded(px(8.))
                        .bg(hex(0x1c1c1c))
                        .border_1()
                        .border_color(theme::border())
                        .shadow(vec![
                            gpui::BoxShadow::new(px(0.), px(8.), theme::black(0.5))
                                .blur_radius(px(24.)),
                        ])
                        // a press on it doesn't reach the message under it
                        .map(crate::overlay::block_presses)
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .size(px(24.))
                                .flex_none()
                                .rounded_full()
                                .bg(hex(theme::SUCCESS))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(check),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(theme::HINT_SIZE))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(theme::MUTED))
                                        .child(tr("chat_window.report_sent")),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(theme::SMALL_SIZE))
                                        .text_color(hex(theme::SUBTLE))
                                        .child(tr("chat_window.report_sent_description")),
                                ),
                        )
                        .child(
                            div()
                                .id("chat-report-toast-close")
                                .size(px(28.))
                                .flex_none()
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(white(0.08)))
                                .cursor_pointer()
                                .on_click(cx.listener(|w, _, _, cx| {
                                    w.report_sent_at = None;
                                    w.report_sent_task = None;
                                    cx.notify();
                                }))
                                .child(
                                    svg()
                                        .path(icon("x-14"))
                                        .size(px(14.))
                                        .text_color(hex(theme::BODY)),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The menu and the modals over the whole window.
    pub(super) fn render_dialogs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut layers = Vec::new();
        layers.extend(self.render_menu(window, cx));
        layers.extend(self.render_report(window, cx));
        layers.extend(self.render_leaving(window, cx));
        layers
    }
}
