//! The chat window's view: the sidebar, the header and the messages.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Render, RenderImage, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, div, img, linear_color_stop,
    linear_gradient, millis, prelude::*, px, svg,
};
use hydra_core::chat::{
    self, ChatConversation, ChatConversationPreview, ChatLoadState, ChatMessageKind,
    ChatMessageStatus, ChatTextPart,
};

use super::{ChatWindow, DAY_MS, OPEN};
use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::focus;
use crate::components::selectable_text::SelectableText;
use crate::components::text_field::{FieldTheme, text_field};

use crate::theme::{self, Tween, ease, hex, white};

/// The popovers' background.
const POP: u32 = 0x1c1c1c;
const ROW_STRIDE: f32 = 58.0;
const NAME_LINE_HEIGHT: f32 = 17.0;

fn language() -> String {
    app::i18n().language().to_string()
}

fn local(ms: i64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(chrono::Local::now)
}

/// The hour and minute, two digits each (with AM/PM in English).
pub(super) fn time_label(ms: i64) -> String {
    let english = language().starts_with("en");
    hydra_i18n::date::format_pattern(ms, if english { "hh:mm a" } else { "HH:mm" })
}

const WEEKDAYS_EN: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A short date: "Mar 5" in English, else day/month.
fn short_date(ms: i64) -> String {
    use chrono::Datelike;
    let d = local(ms);
    if language().starts_with("en") {
        format!("{} {}", MONTHS_EN[d.month0() as usize], d.day())
    } else {
        format!("{:02}/{:02}", d.day(), d.month())
    }
}

fn start_of_today() -> i64 {
    let now = chrono::Local::now();
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).single())
        .map_or(app::now_ms() as i64, |d| d.timestamp_millis())
}

/// A conversation's time: "14:32" today, "Yesterday", a weekday within
/// the week, else a short date.
fn preview_time(created_at: &str) -> String {
    use chrono::Datelike;
    let Some(ms) = chat::time::parse_ms(created_at) else {
        return String::new();
    };
    let today = start_of_today();
    if ms >= today {
        return time_label(ms);
    }
    let days_ago = (today - ms).div_euclid(DAY_MS) + 1;
    if days_ago == 1 {
        return tr("chat_window.yesterday").to_string();
    }
    if days_ago < chat::WEEKDAY_LABEL_DAYS && language().starts_with("en") {
        return WEEKDAYS_EN[local(ms).weekday().num_days_from_sunday() as usize].into();
    }
    short_date(ms)
}

/// A day divider's label: Today, Yesterday, else a short date.
pub(super) fn day_label(date: Option<chrono::NaiveDate>) -> String {
    let Some(date) = date else {
        return String::new();
    };
    let today = chrono::Local::now().date_naive();
    if date == today {
        return tr("chat_window.today").to_string();
    }
    if Some(date) == today.pred_opt() {
        return tr("chat_window.yesterday").to_string();
    }
    use chrono::Datelike;
    if language().starts_with("en") {
        format!("{} {}", MONTHS_EN[date.month0() as usize], date.day())
    } else {
        format!("{:02}/{:02}", date.day(), date.month())
    }
}

/// The animation clock shared by the looping glyphs: seconds since the
/// first use.
pub(super) fn tick() -> f32 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// The typing dots: 3px dots 2px apart in a 16px box
/// (6px / 4px large), each rising 2px and brightening from .3 to 1 at 30%
/// of a 1.2s cycle (ease-in-out), 150ms after the one before. The caller
/// keeps frames coming.
pub(super) fn typing_dots(small: bool, color: gpui::Rgba, _: Instant) -> AnyElement {
    let (dot, gap) = if small { (3.0, 2.0) } else { (6.0, 4.0) };
    let t = tick();
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(gap))
        .when(small, |d| d.size(px(16.)))
        .when(!small, |d| d.h(px(dot + 2.)))
        .children((0..3).map(|i| {
            let phase = ((t * 1000.0 - i as f32 * 150.0) / 1200.0).rem_euclid(1.0);
            let up = if phase < 0.3 {
                theme::ease_in_out(phase / 0.3)
            } else if phase < 0.6 {
                1.0 - theme::ease_in_out((phase - 0.3) / 0.3)
            } else {
                0.0
            };
            div()
                .size(px(dot))
                .flex_none()
                .rounded_full()
                .bg(color)
                .opacity(0.3 + 0.7 * up)
                .relative()
                .top(px(-2.0 * up))
        }))
        .into_any_element()
}

/// The Zzz: the three letters drifting up 1px and brightening
/// one after another (2.4s, 400ms apart), in `color`.
pub(super) fn zzz(color: gpui::Rgba) -> AnyElement {
    let t = tick();
    div()
        .relative()
        .size(px(16.))
        .flex_none()
        .children((0..3).map(|i| {
            let phase = ((t * 1000.0 - i as f32 * 400.0) / 2400.0).rem_euclid(1.0);
            let wave = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
            svg()
                .path(icon(&format!("zzz-{i}")))
                .absolute()
                .left_0()
                .top(px(-wave))
                .size(px(16.))
                .text_color(color)
                .opacity(0.5 + 0.5 * wave)
        }))
        .into_any_element()
}

impl ChatWindow {
    pub(super) fn picture(
        &mut self,
        url: Option<&str>,
        size_px: u32,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let url = url.filter(|u| u.starts_with("http"))?;
        let key = format!("{size_px}|{url}");
        if let Some(image) = self.images.get(&key) {
            return image.clone();
        }
        self.images.insert(key.clone(), None);
        let weak = cx.entity().downgrade();
        crate::images::load_square(url.to_string(), size_px, cx, move |image, cx| {
            let _ = weak.update(cx, |w, cx| {
                w.images.insert(key, Some(image));
                cx.notify();
            });
        });
        None
    }

    /// A friend's profile banner (`backgroundImageUrl`, processed by the API
    /// at 960x192): the whole picture, at most `max_px` device pixels wide,
    /// animated GIF / WebP / APNG playing. The caller draws it to cover its
    /// box (a square crop first showed a zoomed strip from its middle).
    pub(super) fn banner(
        &mut self,
        url: Option<&str>,
        max_px: u32,
        cx: &mut Context<Self>,
    ) -> Option<crate::anim_image::Picture> {
        let url = url.filter(|u| u.starts_with("http"))?;
        if let Some(picture) = self.banners.get(url) {
            return picture.clone();
        }
        self.banners.insert(url.to_string(), None);
        let weak = cx.entity().downgrade();
        let key = url.to_string();
        crate::images::load_processed_animated(
            url.to_string(),
            move |img| crate::anim_image::fit_width(img.into_rgba8(), max_px),
            move |picture, cx| {
                let _ = weak.update(cx, |w, cx| {
                    w.banners.insert(key, Some(picture));
                    cx.notify();
                });
            },
        );
        None
    }

    /// The avatar (official: the Hydra mark; else the picture and the orb).
    pub(super) fn avatar(
        &mut self,
        c: &ChatConversation,
        size: f32,
        ring: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picture = self.picture(c.friend.profile_image_url.as_deref(), size as u32, cx);
        // the Hydra team's accounts: the Hydra mark (support's inverted), no orb
        let official = c.friend.is_hydra_account();
        let mark = if c.friend.is_support() {
            "images/support-avatar.svg"
        } else {
            "images/official-avatar.svg"
        };
        let orb = (size * 0.3).round();
        div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(
                div()
                    .size_full()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .bg(hex(theme::BACKGROUND))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match (official, picture) {
                        (true, _) => d
                            .bg(hex(0x0d0d0d))
                            .child(img(mark).size_full().rounded(px(4.))),
                        // GPUI clips square: the picture rounds its own corners
                        (false, Some(p)) => d.child(crate::components::cover::cover_rounded(p, 4.)),
                        (false, None) => d.child(
                            svg()
                                .path(icon("person"))
                                .size(px(size * 0.55))
                                .text_color(hex(theme::MUTED)),
                        ),
                    }),
            )
            .when(!official, |d| {
                d.child(
                    div()
                        .absolute()
                        .right(px(-2.))
                        .bottom(px(-2.))
                        .size(px(orb))
                        .rounded_full()
                        .border_2()
                        .border_color(ring)
                        .bg(if c.friend.online() {
                            hex(theme::SUCCESS)
                        } else {
                            hex(0x6d6d6d)
                        }),
                )
            })
            .into_any_element()
    }

    /// The friend's status: typing, the game, or online/offline.
    pub(super) fn friend_status(
        &mut self,
        c: &ChatConversation,
        color: Option<gpui::Rgba>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let game = c
            .friend
            .current_game
            .clone()
            .filter(|_| !c.friend.is_official);
        let highlight = c.is_typing || game.is_some();
        let fg = color.unwrap_or(if highlight {
            hex(theme::BODY)
        } else {
            hex(theme::SUBTLE)
        });
        let mut row = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(4.))
            .text_size(px(theme::SMALL_SIZE))
            .text_color(fg);
        if c.is_typing {
            return row
                .child(typing_dots(true, hex(theme::BODY), now))
                .child(tr("chat_window.typing_short"))
                .into_any_element();
        }
        if let Some(g) = game {
            let icon_img = self.picture(g.icon_url.as_deref(), 14, cx);
            row = row
                .child(match icon_img {
                    Some(i) => div()
                        .size(px(14.))
                        .rounded(px(4.))
                        .overflow_hidden()
                        .child(img(i).size_full().rounded(px(4.)))
                        .into_any_element(),
                    None => svg()
                        .path(icon("steam-logo"))
                        .size(px(14.))
                        .text_color(fg)
                        .into_any_element(),
                })
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(g.title),
                );
            return row.into_any_element();
        }
        row.child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(if c.friend.online() {
                    tr("chat_window.online")
                } else {
                    tr("chat_window.offline")
                }),
        )
        .into_any_element()
    }

    // ---- the sidebar -------------------------------------------------------------

    fn clear_query(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.query_state.update(cx, |t, cx| t.emplace("", cx));
        cx.notify();
    }

    fn render_sidebar(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // the rows by activity, filtered by the search
        let order = chat::conversation_order_by_activity(&self.conversations);
        let mut ranked: Vec<(usize, usize)> = Vec::new();
        for index in order {
            let c = &self.conversations[index];
            if chat::matches_conversation_query(&c.friend.display_name, &self.query) {
                ranked.push((index, ranked.len()));
            }
        }
        let visible = ranked.len();
        let you = tr("chat_window.you");
        let conversations = self.conversations.clone();
        let mut animating = false;
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, rank) in ranked {
            let c = &conversations[index];
            let target = rank as f32 * ROW_STRIDE;
            let tween = self.row_y.entry(c.friend.id.clone()).or_insert_with(|| {
                Tween::new(target, 320.0, |t| {
                    theme::cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
                })
            });
            tween.set(target, now);
            let y = tween.value(now);
            animating |= tween.running(now);
            let active = self.active.as_deref() == Some(c.friend.id.as_str());
            let unread = !active && c.unread_count > 0;
            let surface = if active {
                hex(0x202020)
            } else {
                hex(theme::DARK_BACKGROUND)
            };
            let preview = chat::get_conversation_preview(c);
            let (kind, text): (&str, String) = match preview {
                None if c.friend.is_official => {
                    ("official", tr("chat_window.official_subtitle").to_string())
                }
                None if c.friend.is_support() => ("official", tr("support.subtitle").to_string()),
                None => ("", String::new()),
                Some(ChatConversationPreview::Removed) => {
                    ("removed", tr("chat_window.message_removed").to_string())
                }
                Some(ChatConversationPreview::Text { text, from_me }) => (
                    "text",
                    if from_me {
                        format!("{you}: {text}")
                    } else {
                        text
                    },
                ),
                Some(ChatConversationPreview::Images { count, from_me }) => {
                    let images = app::i18n().t_count(
                        "chat_window.quoted_images",
                        count as f64,
                        &[("count", count.to_string().into())],
                    );
                    (
                        "images",
                        if from_me {
                            format!("{you}: {images}")
                        } else {
                            images
                        },
                    )
                }
            };
            let time = chat::get_latest_message(c)
                .map(|m| preview_time(&m.created_at))
                .unwrap_or_default();
            let avatar = self.avatar(c, 40., surface, cx);
            let status = (c.is_typing || kind.is_empty())
                .then(|| self.friend_status(c, unread.then(|| hex(theme::MUTED)), now, cx));
            let id = c.friend.id.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("chat-row-{id}")))
                    // no outline, but the ring while the window is in keyboard
                    // navigation (a Tab press until the next pointer press)
                    .map(focus::keyboard_button)
                    .absolute()
                    .left(px(8.))
                    .right(px(8.))
                    .top(px(y))
                    .h(px(56.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .bg(surface)
                    .transitions(|t| t.bg(millis(150).with_easing(ease)))
                    .when(!active, |d| d.hover(|s| s.bg(hex(0x171717))))
                    .cursor_pointer()
                    .on_click(cx.listener(move |w, _, _, cx| w.select(&id, cx)))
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
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    // the name and, for the official account,
                                    // its 14px seal (4px apart)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(hex(theme::MUTED))
                                                    .child(crate::app::collapse_spaces(
                                                        &c.friend.display_name,
                                                    )),
                                            )
                                            .when(c.friend.is_hydra_account(), |d| {
                                                d.child(
                                                    img("images/official-badge.svg")
                                                        .size(px(14.))
                                                        .flex_none(),
                                                )
                                            }),
                                    )
                                    .when(!time.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .flex_none()
                                                .text_size(px(theme::TINY_SIZE))
                                                .text_color(if unread {
                                                    hex(theme::MUTED)
                                                } else {
                                                    hex(theme::SUBTLE)
                                                })
                                                .child(time),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .h(px(NAME_LINE_HEIGHT))
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().flex_1().min_w_0().overflow_hidden().map(|d| {
                                        match status {
                                            Some(status) => d.child(status),
                                            None => d
                                                .whitespace_nowrap()
                                                .text_ellipsis()
                                                .text_size(px(theme::SMALL_SIZE))
                                                .text_color(if unread {
                                                    hex(theme::MUTED)
                                                } else {
                                                    hex(theme::SUBTLE)
                                                })
                                                .when(kind == "removed", |d| d.italic())
                                                .child(text),
                                        }
                                    }))
                                    .when(unread, |d| {
                                        let n = c.unread_count.min(chat::MAX_UNREAD_BADGE_COUNT);
                                        let label = if c.unread_count > chat::MAX_UNREAD_BADGE_COUNT
                                        {
                                            format!("{n}+")
                                        } else {
                                            n.to_string()
                                        };
                                        d.child(
                                            div()
                                                .flex_none()
                                                .h(px(16.))
                                                .min_w(px(16.))
                                                .px(px(4.))
                                                .rounded(px(8.))
                                                .bg(hex(theme::ERROR))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .text_size(px(theme::TINY_SIZE))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(hex(0xffffff))
                                                .child(label),
                                        )
                                    }),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if animating {
            window.request_animation_frame();
        }
        let count = self.conversations.len();
        let query_state = self.query_state.clone();
        let no_match = (visible == 0 && count > 0).then(|| {
            tr_with(
                "chat_window.no_conversations_match",
                &[("query", self.query.clone().into())],
            )
        });
        let rotation = self.new_button_rotation(window);
        let picker_open = self.friend_picker.is_some();
        let sidebar = div()
            .id("chat-sidebar")
            .w(px(self.sidebar_width))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(hex(theme::DARK_BACKGROUND))
            .border_r_1()
            .border_color(theme::border())
            .opacity(if self.resizing.is_some() {
                theme::ACTIVE_OPACITY
            } else {
                1.0
            })
            .transitions(|t| t.opacity(millis(200).with_easing(ease)));
        // macOS: the traffic lights take the sidebar's top row, the new
        // conversation button at its end in both modes (it turns into the
        // picker's x); "Chats" and its count, or "New conversation", move to
        // a row of their own under it, since beside the lights they would hit
        // the button at the 200px minimum width, and no line closes the row:
        // the sidebar runs to the window's top edge
        let mac = cfg!(target_os = "macos");
        let new_button = div()
            .id("chat-new")
            .map(focus::keyboard_button)
            .group("chat-new")
            .size(px(28.))
            .flex_none()
            .rounded(px(6.))
            .bg(white(0.1))
            .transitions(|t| t.bg(millis(150).with_easing(ease)))
            .hover(|s| s.bg(white(0.16)))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|w, _, window, cx| w.toggle_friend_picker(window, cx)))
            .child(
                svg()
                    .path(icon("plus-14"))
                    .size(px(14.))
                    .with_transformation(gpui::Transformation::rotate(gpui::radians(rotation)))
                    .text_color(if picker_open {
                        hex(theme::MUTED)
                    } else {
                        hex(theme::SUBTLE)
                    })
                    .group_hover("chat-new", |s| s.text_color(hex(theme::MUTED))),
            );
        if let Some(picker) = self.render_friend_picker(window, cx) {
            return sidebar
                .when(mac, |s| {
                    s.child(
                        div()
                            .id("chat-picker-lights")
                            .h(px(52.))
                            .flex_none()
                            .pr(px(8.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .map(super::bar_drag)
                            .child(new_button),
                    )
                })
                .child(picker)
                .into_any_element();
        }
        let title = div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(tr("chat_window.chats")),
            )
            .child(
                div()
                    .h(px(18.))
                    .min_w(px(18.))
                    .px(px(4.))
                    .rounded(px(9.))
                    .bg(white(0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(theme::TINY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::BODY))
                    .child(count.to_string()),
            );
        let (header_title, title_row) = if mac {
            let row = div()
                .h(px(28.))
                .flex_none()
                .px(px(16.))
                .flex()
                .items_center()
                .child(title);
            (None, Some(row))
        } else {
            (Some(title), None)
        };
        sidebar
            .child(
                div()
                    .id("chat-sidebar-header")
                    .h(px(52.))
                    .flex_none()
                    .pl(px(16.))
                    .pr(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(mac, |d| d.justify_end())
                    .map(super::bar_drag)
                    .children(header_title)
                    .child(new_button),
            )
            .children(title_row)
            .when(!mac, |s| s.child(div().h(px(1.)).bg(theme::border())))
            // the search: Escape clears it while it has text, and so does
            // the 20px x shown then
            .child(
                div().p(px(8.)).child(
                    text_field(
                        "chat-search",
                        &query_state,
                        tr("chat_window.search_conversations"),
                        FieldTheme::Dark,
                    )
                    .capture_action(cx.listener(
                        |w, _: &gpui_elements::editable_text::actions::Escape, _, cx| {
                            if !w.query.is_empty() {
                                cx.stop_propagation();
                                w.clear_query(cx);
                            } else {
                                cx.propagate();
                            }
                        },
                    ))
                    .when(!self.query.is_empty(), |d| {
                        d.child(
                            div()
                                .id("chat-search-clear")
                                .map(focus::keyboard_button)
                                .group("chat-search-clear")
                                .ml(px(8.))
                                .size(px(20.))
                                .flex_none()
                                .rounded(px(4.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(white(0.08)))
                                .on_click(cx.listener(|w, _, window, cx| {
                                    w.clear_query(cx);
                                    let focus =
                                        gpui::Focusable::focus_handle(w.query_state.read(cx), cx);
                                    window.focus(&focus, cx);
                                }))
                                .child(
                                    svg()
                                        .path(icon("x-12"))
                                        .size(px(12.))
                                        .text_color(hex(theme::BODY))
                                        .group_hover("chat-search-clear", |s| {
                                            s.text_color(hex(theme::MUTED))
                                        }),
                                ),
                        )
                    }),
                ),
            )
            .child(
                // the list scrolls vertically; the rows sit at their
                // (animated) offsets inside a box as tall as the list
                div()
                    .id("chat-sidebar-list")
                    .flex_1()
                    .min_h(px(0.))
                    .relative()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(visible as f32 * ROW_STRIDE))
                            .children(rows),
                    )
                    .children(no_match.map(|text| {
                        div()
                            .absolute()
                            .left(px(16.))
                            .right(px(16.))
                            .top(px(24.))
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(text)
                    })),
            )
            .into_any_element()
    }

    // ---- the header -------------------------------------------------------------

    fn render_header(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.active_conversation().cloned();
        // macOS: the traffic lights minimize and close; the system's frame
        // (the useNativeWindowDecorations preference) has its own buttons
        let show_controls =
            !crate::services::prefs::native_decorations() && !cfg!(target_os = "macos");
        let control =
            |id: &'static str, glyph: &'static str, area: WindowControlArea, close: bool| {
                div()
                    .id(id)
                    .map(focus::keyboard_button)
                    // above the header's drag area, or Windows reads the
                    // press as a title bar drag
                    .occlude()
                    .size(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .window_control_area(area)
                    // a window control: white .08 on hover, the error color
                    // behind a white close icon (0.2s)
                    .group(id)
                    .bg(white(0.0))
                    .transitions(|t| t.bg(millis(200).with_easing(ease)))
                    .hover(move |s| {
                        s.bg(if close {
                            hex(theme::ERROR)
                        } else {
                            white(0.08)
                        })
                    })
                    .child(
                        svg()
                            .path(icon(glyph))
                            .size(px(16.))
                            .text_color(hex(theme::MUTED))
                            .id(SharedString::from(format!("{id}-icon")))
                            .transitions(|t| t.text_color(millis(200).with_easing(ease)))
                            .when(close, |d| {
                                d.group_hover(id, |s| s.text_color(hex(0xffffff)))
                            }),
                    )
            };
        // the window controls: they never shrink, at the header's right end;
        // support's Mark as solved takes the free room before them
        let solve_shown = active.as_ref().is_some_and(super::support::solve_shown);
        let controls = div()
            .when(!solve_shown, |d| d.ml_auto())
            .flex_none()
            .pl(px(8.))
            .pr(px(6.))
            .flex()
            .items_center()
            .child(
                control("chat-min", "dash", WindowControlArea::Min, false)
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                control("chat-close", "x-16", WindowControlArea::Close, true).on_click(
                    |_, window, _| {
                        OPEN.with(|o| o.borrow_mut().take());
                        window.remove_window();
                    },
                ),
            );
        let mut header = div()
            .id("chat-header")
            .relative()
            .h(px(52.))
            .flex_none()
            .bg(hex(theme::DARK_BACKGROUND))
            .overflow_hidden()
            .map(super::bar_drag);
        let Some(c) = active else {
            self.banner_at = None;
            self.banner_shown = None;
            return header
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_end()
                        .items_center()
                        .when(show_controls, |d| d.child(controls)),
                )
                .into_any_element();
        };
        let (bw, _) = chat::FRIEND_BACKGROUND_IMAGE_SIZE;
        let banner_url = c
            .friend
            .background_image_url
            .as_deref()
            .filter(|u| u.starts_with("http"));
        let has_banner = banner_url.is_some();
        // the header banner (the picture and its shade) mounts with the
        // first friend that has a banner and fades in (0.25s ease); from one
        // banner to the next only the picture changes, so nothing fades
        // again and the last picture stays until the next one loads.
        let banner = if has_banner {
            let loaded = self.banner(banner_url, bw, cx);
            if loaded.is_some() {
                self.banner_shown = loaded;
            }
            self.banner_shown.clone()
        } else {
            self.banner_shown = None;
            None
        };
        let banner_t = if has_banner {
            let at = *self.banner_at.get_or_insert(now);
            let t = (now.saturating_duration_since(at).as_secs_f32() / 0.25).min(1.0);
            if t < 1.0 {
                window.request_animation_frame();
            }
            theme::ease(t)
        } else {
            self.banner_at = None;
            1.0
        };
        if has_banner {
            header = header
                .children(banner.map(|b| {
                    crate::components::cover::cover(b)
                        .absolute()
                        .inset_0()
                        .opacity(banner_t)
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .opacity(banner_t)
                        .child(div().h_full().w(gpui::relative(0.36)).bg(linear_gradient(
                            90.,
                            linear_color_stop(theme::black(0.85), 0.),
                            linear_color_stop(theme::black(0.64), 1.),
                        )))
                        .child(div().h_full().w(gpui::relative(0.44)).bg(linear_gradient(
                            90.,
                            linear_color_stop(theme::black(0.64), 0.),
                            linear_color_stop(theme::black(0.0), 1.),
                        ))),
                );
        }
        let avatar = self.avatar(&c, 32., hex(theme::DARK_BACKGROUND), cx);
        let status = if c.friend.is_hydra_account() {
            // support: who of the team is typing, else what the account is
            let text = if !c.friend.is_support() {
                tr("chat_window.official_subtitle")
            } else if c.is_typing {
                let name = crate::services::support::typing_agent()
                    .unwrap_or_else(|| c.friend.display_name.clone());
                tr_with(
                    "chat_window.typing",
                    &[("name", crate::app::collapse_spaces(&name).into())],
                )
            } else {
                super::support::status_text()
            };
            div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(theme::SMALL_SIZE))
                .text_color(if has_banner {
                    hex(0xffffff)
                } else {
                    hex(theme::SUBTLE)
                })
                .child(text)
                .into_any_element()
        } else {
            let status = self.friend_status(&c, has_banner.then(|| hex(0xffffff)), now, cx);
            match c.friend.current_game.clone().filter(|_| !c.is_typing) {
                // the game link
                Some(game) => {
                    let path = format!(
                        "/game/{}/{}?title={}",
                        game.shop,
                        game.object_id,
                        reqwest::Url::parse_with_params("http://q/", &[("t", game.title.as_str())])
                            .ok()
                            .and_then(|u| u.query().map(|q| q.trim_start_matches("t=").to_string()))
                            .unwrap_or_default()
                    );
                    div()
                        .id("chat-game-link")
                        .map(focus::keyboard_button)
                        .occlude()
                        .group("chat-game-link")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .min_w_0()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            crate::shell::focus_main_and_navigate(path.clone(), cx);
                        })
                        .child(
                            div()
                                .min_w_0()
                                .group_hover("chat-game-link", |s| {
                                    s.text_color(hex(theme::MUTED)).underline()
                                })
                                .child(status),
                        )
                        .child(
                            svg()
                                .path(icon("link-external-12"))
                                .size(px(12.))
                                .flex_none()
                                .text_color(hex(theme::BODY))
                                .opacity(0.0)
                                .group_hover("chat-game-link", |s| s.opacity(1.0)),
                        )
                        .into_any_element()
                }
                None => status,
            }
        };
        let profile_id = c.friend.id.clone();
        let official = c.friend.is_hydra_account();
        header
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .pl(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("chat-header-profile")
                            // the name button: no focus outline
                            .map(focus::keyboard_button_plain)
                            .group("chat-header-profile")
                            // a button (not a drag area) as wide as its
                            // content: the rest of the header still drags the
                            // window
                            .occlude()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .flex_shrink(1.)
                            .min_w_0()
                            .when(!official, |d| {
                                d.cursor_pointer().on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    crate::shell::focus_main_and_navigate(
                                        format!("/profile/{profile_id}"),
                                        cx,
                                    );
                                })
                            })
                            // the avatar ring while the profile link is hovered
                            .child(div().relative().flex_none().child(avatar).when(
                                !official,
                                |d| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .top(px(-2.))
                                            .left(px(-2.))
                                            .size(px(36.))
                                            .rounded(px(6.))
                                            .border_2()
                                            .border_color(white(0.0))
                                            .group_hover("chat-header-profile", |s| {
                                                s.border_color(theme::rgba8(240, 241, 247, 0.35))
                                            }),
                                    )
                                },
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(NAME_LINE_HEIGHT))
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .max_w_full()
                                                    .overflow_hidden()
                                                    .whitespace_nowrap()
                                                    .text_ellipsis()
                                                    .text_size(px(theme::HINT_SIZE))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(if has_banner {
                                                        hex(0xffffff)
                                                    } else {
                                                        hex(theme::MUTED)
                                                    })
                                                    .when(!official, |d| {
                                                        d.group_hover("chat-header-profile", |s| {
                                                            s.underline()
                                                        })
                                                    })
                                                    .child(crate::app::collapse_spaces(
                                                        &c.friend.display_name,
                                                    )),
                                            )
                                            // the official seal (16px)
                                            .when(official, |d| {
                                                d.child(
                                                    img("images/official-badge.svg")
                                                        .size(px(16.))
                                                        .flex_none(),
                                                )
                                            }),
                                    )
                                    .child(status),
                            ),
                    )
                    // support: Mark as solved, before the window's buttons
                    .children(self.support_solve_button(&c, show_controls, cx))
                    .when(show_controls, |d| d.child(controls)),
            )
            .into_any_element()
    }

    // ---- the message list ----------------------------------------------------------

    fn empty_state(
        &self,
        failed: bool,
        official: bool,
        name: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .size_full()
            .px(px(64.))
            .py(px(24.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .when(!failed, |d| {
                d.child(
                    div()
                        .size(px(56.))
                        .rounded(px(12.))
                        .bg(hex(POP))
                        .border_1()
                        .border_color(theme::border())
                        .flex()
                        .items_center()
                        .justify_center()
                        // the empty state's icon (36px)
                        .child(img("images/chat-empty.svg").size(px(36.))),
                )
            })
            // the title and the description, 4px apart
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .when(!failed, |d| {
                        d.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(tr("chat_window.no_messages")),
                        )
                    })
                    // full width: GPUI centers a line in the width it was
                    // laid out for, so a shrink-to-fit box pushed the text
                    // right of the title
                    .child(
                        div()
                            .w_full()
                            .text_size(px(theme::HINT_SIZE))
                            .line_height(px(20.))
                            .text_color(hex(theme::SUBTLE))
                            .text_center()
                            .child(if failed {
                                tr("chat_window.load_failed")
                            } else if official {
                                tr("chat_window.official_empty_description")
                            } else {
                                tr_with("chat_window.empty_description", &[("name", name.into())])
                            }),
                    ),
            )
            .when(failed, |d| {
                d.child(
                    div()
                        .id("chat-retry")
                        .px(px(13.))
                        .py(px(5.))
                        .rounded(px(6.))
                        .bg(hex(POP))
                        .border_1()
                        .border_color(theme::border())
                        .hover(|s| s.border_color(white(0.1)))
                        .cursor_pointer()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::MUTED))
                        .on_click(cx.listener(|w, _, _, cx| {
                            if let Some(id) = w.active.clone() {
                                w.load_latest(&id, false, cx);
                            }
                        }))
                        .child(tr("chat_window.retry")),
                )
            })
            .into_any_element()
    }

    /// A message row's focus handles (made on first use).
    pub(super) fn row_focus_for(&self, key: &str, cx: &mut Context<Self>) -> super::RowFocus {
        self.row_focus
            .borrow_mut()
            .entry(key.to_string())
            .or_insert_with(|| super::RowFocus {
                row: cx.focus_handle(),
                react: cx.focus_handle().tab_stop(true),
                reply: cx.focus_handle().tab_stop(true),
            })
            .clone()
    }

    pub(super) fn selectable_body(
        &mut self,
        key: &str,
        text: &str,
        rich: Option<&[chat::ChatStyledRun]>,
        link: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let link_style = HighlightStyle {
            color: Some(theme::hsla(link)),
            underline: Some(gpui::UnderlineStyle {
                thickness: px(1.),
                color: Some(theme::hsla(link)),
                wavy: false,
            }),
            ..Default::default()
        };
        let mut plain = String::new();
        let mut runs = Vec::new();
        let mut ranges = Vec::new();
        let mut urls = Vec::new();
        match rich {
            // the team's markdown, already laid out as text and styles
            Some(styled) => {
                plain.push_str(text);
                for run in styled {
                    if run.range.end > plain.len() || run.style.is_plain() {
                        continue;
                    }
                    let mut style = match &run.style.link {
                        Some(url) => {
                            ranges.push(run.range.clone());
                            urls.push(url.clone());
                            link_style
                        }
                        None => HighlightStyle::default(),
                    };
                    if run.style.bold {
                        style.font_weight = Some(FontWeight::BOLD);
                    }
                    if run.style.italic {
                        style.font_style = Some(gpui::FontStyle::Italic);
                    }
                    if run.style.strike {
                        style.strikethrough = Some(gpui::StrikethroughStyle {
                            thickness: px(1.),
                            color: None,
                        });
                    }
                    if run.style.code {
                        style.background_color = Some(theme::hsla(white(0.1)));
                    }
                    runs.push((run.range.clone(), style));
                }
            }
            None => {
                for part in chat::split_message_links(text) {
                    match part {
                        ChatTextPart::Text(t) => plain.push_str(&t),
                        ChatTextPart::Link { text, url } => {
                            let start = plain.len();
                            plain.push_str(&text);
                            ranges.push(start..plain.len());
                            urls.push(url);
                            runs.push((start..plain.len(), link_style));
                        }
                    }
                }
            }
        }
        if !self.selectable.contains_key(key) {
            self.selectable
                .insert(key.to_string(), SelectableText::new(cx));
        }
        let body = &self.selectable[key];
        body.set_text(&plain, cx);
        let state = body.state().clone();
        let weak = cx.entity().downgrade();
        // the text field shows the text cursor everywhere: over a link, a
        // layer above it shows the pointer (it takes no clicks from the text)
        let over_link = self.link_hover.as_deref() == Some(key);
        let link_ranges = ranges.clone();
        div()
            .id(SharedString::from(format!("body-{key}")))
            .relative()
            .when(!link_ranges.is_empty(), |d| {
                let state = state.clone();
                let (move_key, leave_key) = (key.to_string(), key.to_string());
                d.on_mouse_move(
                    cx.listener(move |w, ev: &gpui::MouseMoveEvent, window, cx| {
                        let text = state.read(cx).as_str().to_string();
                        let byte = state
                            .update(cx, |s, cx| {
                                gpui::EntityInputHandler::character_index_for_point(
                                    s,
                                    ev.position,
                                    window,
                                    cx,
                                )
                            })
                            .and_then(|utf16| utf16_to_byte(&text, utf16));
                        let over = byte
                            .is_some_and(|b| link_ranges.iter().any(|r| r.start <= b && b < r.end));
                        w.set_link_hover(&move_key, over, cx);
                    }),
                )
                .on_hover(cx.listener(move |w, hovered: &bool, _, cx| {
                    if !hovered {
                        w.set_link_hover(&leave_key, false, cx);
                    }
                }))
            })
            .on_mouse_up(gpui::MouseButton::Left, {
                let state = state.clone();
                move |ev, _, cx| {
                    if ev.click_count != 1 {
                        return;
                    }
                    let (anchor, caret) = state.read(cx).selection_bytes();
                    if anchor != caret {
                        return;
                    }
                    let Some(index) = ranges
                        .iter()
                        .position(|r| r.start <= caret && caret < r.end)
                    else {
                        return;
                    };
                    if let Some(url) = urls.get(index).cloned() {
                        let _ = weak.update(cx, |w, cx| w.open_link(&url, cx));
                    }
                }
            })
            .child(body.element(SharedString::from(format!("text-{key}")), runs))
            .when(over_link, |d| {
                d.child(div().absolute().inset_0().cursor_pointer())
            })
            .into_any_element()
    }

    /// The link under the pointer, by message (its pointer cursor).
    fn set_link_hover(&mut self, key: &str, over: bool, cx: &mut Context<Self>) {
        let current = self.link_hover.as_deref() == Some(key);
        if over == current {
            return;
        }
        if over {
            self.link_hover = Some(key.to_string());
        } else {
            self.link_hover = None;
        }
        cx.notify();
    }

    fn render_messages(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(c) = self.active_conversation().cloned() else {
            return div().flex_1().into_any_element();
        };
        match c.load_state {
            ChatLoadState::Error if c.messages.is_empty() => {
                return self.empty_state(true, false, String::new(), cx);
            }
            ChatLoadState::Loaded if c.messages.is_empty() && c.friend.is_support() => {
                return self.support_empty_state();
            }
            ChatLoadState::Loaded if c.messages.is_empty() => {
                return self.empty_state(
                    false,
                    c.friend.is_official,
                    crate::app::collapse_spaces(&c.friend.display_name),
                    cx,
                );
            }
            _ if !c.messages.is_empty() => {}
            _ => return div().flex_1().into_any_element(),
        }
        let friend_name = crate::app::collapse_spaces(&c.friend.display_name);
        let you = tr("chat_window.you");
        let first_new = self.first_new(&c);
        let days = chat::group_chat_messages(&c.messages, first_new.as_deref());
        let mut column = div().px(px(16.)).pt(px(16.)).pb(px(12.)).flex().flex_col();
        let mut first_item = true;
        let mut animating = false;
        let row_width = self.list.viewport_width().max(200.0) - 32.0;
        let list_offset = self.list.offset(now);
        self.expire_flash();
        self.sync_react_ring();
        let mut drawn_rows = std::collections::HashSet::new();
        for day in &days {
            column = column.child(
                div()
                    .when(!first_item, |d| d.mt(px(12.)))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().h(px(1.)).bg(theme::border()))
                    .relative()
                    .child(super::jump::place_recorder(
                        self.row_places.clone(),
                        format!("day:{}", day.key),
                        list_offset,
                    ))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::SUBTLE))
                            .child(day_label(day.date).to_uppercase()),
                    )
                    .child(div().flex_1().h(px(1.)).bg(theme::border())),
            );
            first_item = false;
            for group in &day.groups {
                if first_new.as_deref() == Some(group.key.as_str()) {
                    column = column.child(self.new_divider());
                }
                let count = group.messages.len();
                for (position, &index) in group.messages.iter().enumerate() {
                    let m = &c.messages[index];
                    let mine = group.from_me;
                    let first = position == 0;
                    let last = position + 1 == count;
                    // support: activity lines and the rating survey
                    if m.kind != ChatMessageKind::Message {
                        // the team member's name over their cards too
                        let label = m.sender_name.clone().filter(|_| {
                            first && !mine && !matches!(m.kind, ChatMessageKind::Rating(_))
                        });
                        if let Some(name) = &label {
                            let avatar = m.sender_avatar_url.clone();
                            column = column.child(self.support_sender_label(
                                name,
                                avatar.as_deref(),
                                cx,
                            ));
                        }
                        column = column.child(self.support_row(m, label.is_some(), cx));
                        continue;
                    }
                    // support: the team member's name over their messages
                    let label = m.sender_name.clone().filter(|_| first && !mine);
                    if let Some(name) = &label {
                        let avatar = m.sender_avatar_url.clone();
                        column =
                            column.child(self.support_sender_label(name, avatar.as_deref(), cx));
                    }
                    let top_gap = match (first, label.is_some()) {
                        (true, false) => 12.,
                        (true, true) => 4.,
                        _ => 2.,
                    };
                    // the entrance: the row grows to its height (0.2s,
                    // 0.2 0.8 0.2 1) while the message pops in (0.32s,
                    // overshooting): rising 6px, opaque by 83%
                    let since = self
                        .entering
                        .get(&m.id)
                        .map(|at| at.elapsed().as_secs_f32() * 1000.0);
                    let grow_t = since.map(|ms| (ms / 200.0).min(1.0)).unwrap_or(1.0);
                    let pop_t = since.map(|ms| (ms / 320.0).min(1.0)).unwrap_or(1.0);
                    if pop_t < 1.0 {
                        animating = true;
                    }
                    let grow = theme::cubic_bezier(0.2, 0.8, 0.2, 1.0, grow_t);
                    let pop = theme::cubic_bezier(0.34, 1.4, 0.64, 1.0, pop_t);
                    let row_id = m.id.clone();
                    let emoji =
                        if m.reply_to.is_some() || m.attachment_count() > 0 || m.files.is_some() {
                            0
                        } else {
                            match chat::count_emoji_only(&m.text) {
                                0 => 0,
                                n if n <= chat::LARGE_EMOJI_MAX_COUNT => 1,
                                _ => 2,
                            }
                        };
                    // Corners
                    let r = |a: bool| if a { 12.0 } else { 4.0 };
                    let (tl, tr_, bl, br) = if mine {
                        (12.0, r(first), 12.0, r(last))
                    } else {
                        (r(first), 12.0, r(last), 12.0)
                    };
                    let faded = matches!(
                        m.status,
                        ChatMessageStatus::Pending | ChatMessageStatus::Checking
                    ) || (m.status == ChatMessageStatus::Failed
                        && m.attachment_count() == 0);
                    let key = super::composer::item_key(m);
                    // the row's focus (focus within it shows the actions)
                    // and two places in the tab order: the row's start (my
                    // actions come first) and the actions' (a friend's
                    // message has them after its reactions and the quick
                    // bar)
                    let rf = self.row_focus_for(&key, cx);
                    drawn_rows.insert(key.clone());
                    let focus_within = rf.row.contains_focused(window, cx);
                    let keyboard = window.last_input_was_keyboard();
                    let react_kb = keyboard && rf.react.is_focused(window);
                    let reply_kb = keyboard && rf.reply.is_focused(window);
                    let row_place = gpui::TabAnchor::default();
                    let pills_place = gpui::TabAnchor::default();
                    let images = self.render_images(m, &key, mine, first, last, window, cx);
                    let files = self.render_files(m, &key);
                    let has_images = images.is_some();
                    let has_files = files.is_some();
                    let (tl, tr_) = if has_images || has_files {
                        if mine { (12.0, 4.0) } else { (4.0, 12.0) }
                    } else {
                        (tl, tr_)
                    };
                    let has_bubble = (!has_images && !has_files)
                        || (!m.is_hidden && (!m.text.is_empty() || m.reply_to.is_some()));
                    let faded = faded || (has_images && m.status != ChatMessageStatus::Sent);
                    let body: AnyElement = if !has_bubble {
                        div().into_any_element()
                    } else if m.is_hidden {
                        div()
                            .px(px(13.))
                            .py(px(9.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(white(0.2))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                svg()
                                    .path(icon("circle-slash-14"))
                                    .size(px(14.))
                                    .flex_none()
                                    .text_color(hex(theme::SUBTLE)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(theme::HINT_SIZE))
                                    .italic()
                                    .text_color(hex(theme::SUBTLE))
                                    .child(tr("chat_window.message_removed")),
                            )
                            .into_any_element()
                    } else if emoji > 0 {
                        div()
                            .px(px(2.))
                            .text_size(px(if emoji == 1 { 40. } else { 28. }))
                            .line_height(px(if emoji == 1 { 50. } else { 36. }))
                            .child(m.text.clone())
                            .into_any_element()
                    } else {
                        let fg = if mine {
                            hex(theme::BACKGROUND)
                        } else {
                            hex(theme::MUTED)
                        };
                        let quote = m.reply_to.as_ref().map(|reply| {
                            // support: Chatwoot gives only the replied-to
                            // id; the quote comes from the loaded messages
                            // (and the team member who wrote it)
                            let original = reply
                                .quoted
                                .is_none()
                                .then(|| c.messages.iter().find(|x| x.seq == Some(reply.seq)))
                                .flatten();
                            let looked_up =
                                original.and_then(chat::create_reply).and_then(|r| r.quoted);
                            let quoted = reply.quoted.as_ref().or(looked_up.as_ref());
                            let (name, text, removed) = match quoted {
                                Some(q) => (
                                    if q.from_me {
                                        you.to_string()
                                    } else {
                                        original
                                            .and_then(|x| x.sender_name.clone())
                                            .unwrap_or_else(|| friend_name.clone())
                                    },
                                    if q.is_hidden {
                                        tr("chat_window.message_removed").to_string()
                                    } else if !q.text.is_empty() {
                                        app::collapse_spaces(&q.text)
                                    } else {
                                        app::i18n().t_count(
                                            "chat_window.quoted_images",
                                            q.attachment_count as f64,
                                            &[("count", q.attachment_count.to_string().into())],
                                        )
                                    },
                                    q.is_hidden,
                                ),
                                None => (
                                    String::new(),
                                    tr("chat_window.reply_unavailable").to_string(),
                                    false,
                                ),
                            };
                            let tint = if mine {
                                theme::rgba8(18, 18, 18, 0.8)
                            } else {
                                hex(theme::MUTED)
                            };
                            let jump_seq = reply.seq;
                            // only an available quote jumps (and lights up,
                            // 0.15s); past retention it is a plain note
                            let available = quoted.is_some();
                            div()
                                .id(SharedString::from(format!("quote-{}", m.id)))
                                .when(available, |d| {
                                    // a button: the ring, the hover's
                                    // background on keyboard focus
                                    d.tab_index(0)
                                        .focus_visible(move |s| {
                                            focus::focus_ring(s).bg(if mine {
                                                theme::rgba8(18, 18, 18, 0.14)
                                            } else {
                                                white(0.1)
                                            })
                                        })
                                        .cursor_pointer()
                                        .on_click(
                                            cx.listener(move |w, _, _, cx| w.jump_to(jump_seq, cx)),
                                        )
                                        .hover(move |s| {
                                            s.bg(if mine {
                                                theme::rgba8(18, 18, 18, 0.14)
                                            } else {
                                                white(0.1)
                                            })
                                        })
                                })
                                .mb(px(4.))
                                .mx(px(-8.))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .bg(if mine {
                                    theme::rgba8(18, 18, 18, 0.08)
                                } else {
                                    white(0.06)
                                })
                                .transitions(|t| t.bg(millis(150).with_easing(ease)))
                                .flex()
                                .flex_col()
                                .text_size(px(theme::SMALL_SIZE))
                                .when(!name.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(tint)
                                            .child(
                                                svg()
                                                    .path(icon("reply-12"))
                                                    .size(px(12.))
                                                    .text_color(tint),
                                            )
                                            .child(name),
                                    )
                                })
                                // the quote on one line; the unavailable note
                                // wraps, in italics
                                .child(
                                    div()
                                        .when(available, |d| {
                                            d.overflow_hidden().whitespace_nowrap().text_ellipsis()
                                        })
                                        .when(removed || !available, |d| d.italic())
                                        .text_color(if mine {
                                            theme::rgba8(18, 18, 18, 0.66)
                                        } else {
                                            hex(theme::SUBTLE)
                                        })
                                        .child(text),
                                )
                        });
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded_tl(px(tl))
                            .rounded_tr(px(tr_))
                            .rounded_bl(px(bl))
                            .rounded_br(px(br))
                            .bg(if mine { hex(theme::MUTED) } else { hex(POP) })
                            .border_1()
                            .border_color(if m.status == ChatMessageStatus::Failed {
                                hex(theme::ERROR)
                            } else if mine {
                                white(0.0)
                            } else {
                                theme::border()
                            })
                            .text_color(fg)
                            .flex()
                            .flex_col()
                            .children(quote)
                            .when(!m.text.is_empty() || m.reply_to.is_none(), |d| {
                                d.child(self.selectable_body(
                                    &key,
                                    &m.text,
                                    m.rich.as_deref(),
                                    if mine { hex(0x2350c8) } else { hex(0x7aa2ff) },
                                    cx,
                                ))
                            })
                            .into_any_element()
                    };
                    // reactions under the bubble
                    let pills = chat::to_reaction_pills(m.reactions.as_deref().unwrap_or_default());
                    let pill_key = super::composer::item_key(m);
                    // no reactions in the Hydra team's conversations
                    let can_react = c.can_send && !c.friend.is_hydra_account() && m.seq.is_some();
                    // which pills are new since this message was first drawn
                    let pop_at: Vec<Option<Instant>> = {
                        let first = !self.pill_seen.contains_key(&pill_key);
                        let seen = self.pill_seen.entry(pill_key.clone()).or_default();
                        seen.retain(|e, _| pills.iter().any(|p| p.emoji == *e));
                        pills
                            .iter()
                            .map(|p| {
                                *seen.entry(p.emoji.clone()).or_insert(if first {
                                    None
                                } else {
                                    Some(now)
                                })
                            })
                            .collect()
                    };
                    // the reactions: hanging 8px over the bubble's bottom
                    // edge, 12px in
                    let reactions = (!pills.is_empty() && !m.is_hidden).then(|| {
                        div()
                            .flex()
                            .gap(px(4.))
                            .mt(px(-10.))
                            .when(mine, |d| d.justify_end())
                            .px(px(10.))
                            .children(pills.iter().enumerate().map(|(pi, p)| {
                                let (react_key, emoji) = (pill_key.clone(), p.emoji.clone());
                                let live = can_react && !p.is_pending;
                                // the pill pops in (0.3s): an element
                                // transform, the pill keeps its room
                                let pop = pop_at[pi]
                                    .map(|at| now.saturating_duration_since(at).as_secs_f32() / 0.3)
                                    .filter(|t| *t < 1.0);
                                if pop.is_some() {
                                    window.request_animation_frame();
                                }
                                let id = format!("pill-{pill_key}-{pi}");
                                let pill = |interactive: bool| {
                                    // the pill: a 2px ring in the window color
                                    // around a 24px bubble with its 1px border
                                    div()
                                        .p(px(2.))
                                        .rounded(px(14.))
                                        .bg(hex(theme::BACKGROUND))
                                        .flex_none()
                                        .child(
                                            div()
                                                .id(SharedString::from(format!(
                                                    "{id}-{}",
                                                    if interactive { "pill" } else { "pop" }
                                                )))
                                                .h(px(24.))
                                                .px(px(9.))
                                                .rounded(px(12.))
                                                .bg(if p.from_me {
                                                    hex(0x2d2d2d)
                                                } else {
                                                    hex(POP)
                                                })
                                                .border_1()
                                                .border_color(if p.from_me {
                                                    theme::rgba8(240, 241, 247, 0.6)
                                                } else {
                                                    white(0.12)
                                                })
                                                .opacity(if p.is_pending { 0.6 } else { 1.0 })
                                                .transitions(|t| {
                                                    t.border_color(millis(150).with_easing(ease))
                                                        .opacity(millis(150).with_easing(ease))
                                                })
                                                .flex()
                                                .items_center()
                                                .gap(px(4.))
                                                .child(
                                                    div()
                                                        .text_size(px(theme::BODY_SIZE))
                                                        .child(p.emoji.clone()),
                                                )
                                                .when(p.from_me && p.from_friend, |d| {
                                                    d.child(
                                                        div()
                                                            .text_size(px(theme::TINY_SIZE))
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(hex(theme::MUTED))
                                                            .child("2"),
                                                    )
                                                })
                                                .when(interactive && live, |d| {
                                                    let mine_pill = p.from_me;
                                                    let (react_key, emoji) =
                                                        (react_key.clone(), emoji.clone());
                                                    // a button: the ring and the hover's
                                                    // border on keyboard focus
                                                    d.tab_index(0)
                                                        .focus_visible(move |s| {
                                                            focus::focus_ring(s).border_color(
                                                                if mine_pill {
                                                                    hex(theme::MUTED)
                                                                } else {
                                                                    white(0.32)
                                                                },
                                                            )
                                                        })
                                                        .when(!mine, |d| d.tab_before(&pills_place))
                                                        .cursor_pointer()
                                                        .hover(move |s| {
                                                            s.border_color(if mine_pill {
                                                                hex(theme::MUTED)
                                                            } else {
                                                                white(0.32)
                                                            })
                                                        })
                                                        .on_click(cx.listener(
                                                            move |w, _, _, cx| {
                                                                w.react_to(&react_key, &emoji, cx)
                                                            },
                                                        ))
                                                }),
                                        )
                                };
                                match pop {
                                    Some(t) => {
                                        let (fade, k) = super::keyframes::badge_in(t);
                                        pill(true)
                                            .opacity(fade)
                                            .transform(gpui::ElementTransform::scale(k))
                                            .into_any_element()
                                    }
                                    None => pill(true).into_any_element(),
                                }
                            }))
                    });
                    let status_line = self.status_line(m, &key, mine, window, cx);
                    // the hover actions: react and reply (support: reply
                    // only)
                    let can_reply = c.can_send
                        && (!c.friend.is_hydra_account() || c.friend.is_support())
                        && m.seq.is_some()
                        && m.status == ChatMessageStatus::Sent
                        && !m.is_hidden;
                    let can_act = can_reply && !c.friend.is_hydra_account();
                    let row_group: SharedString = format!("msg-{key}").into();
                    let reply_seq = m.seq;
                    let bar_key = key.clone();
                    let bar_open = self.reaction_bar.as_ref().is_some_and(|(k, _)| *k == key);
                    // an action: white .08 behind, the icon muted, under the
                    // pointer or while its bar is open (0.15s), its tooltip
                    // above; a button: the ring; keyboard focus looks like
                    // the hover and shows the tooltip
                    let message_action = |id: String,
                                          glyph: &'static str,
                                          active: bool,
                                          label: String,
                                          handle: &gpui::FocusHandle,
                                          focused: bool| {
                        let group: SharedString = id.clone().into();
                        let active = active || focused;
                        div()
                            .id(SharedString::from(format!("{id}-slot")))
                            // the slot is the hover group: its tip (drawn
                            // first, above) and the button both follow it
                            .group(group.clone())
                            // the focus is the slot's, which takes the
                            // click (the keyboard's too) and is the
                            // button's box (the tip is absolute)
                            .track_focus(handle)
                            .focus_visible(focus::focus_ring)
                            .when(mine, |d| d.tab_before(&row_place))
                            .rounded(px(6.))
                            .relative()
                            .flex_none()
                            .child(chat_tip(group.clone(), label, focused))
                            .child(
                                div()
                                    .id(group.clone())
                                    .size(px(28.))
                                    .flex_none()
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(white(if active { 0.08 } else { 0.0 }))
                                    .transitions(|t| t.bg(millis(150).with_easing(ease)))
                                    .hover(|s| s.bg(white(0.08)))
                                    .cursor_pointer()
                                    .child(
                                        svg()
                                            .path(icon(glyph))
                                            .size(px(16.))
                                            .text_color(hex(if active {
                                                theme::MUTED
                                            } else {
                                                theme::BODY
                                            }))
                                            .group_hover(group.clone(), |s| {
                                                s.text_color(hex(theme::MUTED))
                                            })
                                            .transitions(|t| {
                                                t.text_color(millis(150).with_easing(ease))
                                            }),
                                    ),
                            )
                    };
                    let react_action = can_act.then(|| {
                        message_action(
                            format!("react-{key}"),
                            "smiley",
                            bar_open,
                            tr("chat_window.add_reaction").to_string(),
                            &rf.react,
                            react_kb,
                        )
                        .on_click(cx.listener(
                            move |w, ev: &gpui::ClickEvent, _, cx| {
                                // the image under it (a narrow window lets
                                // the actions overlap it) must not open too
                                cx.stop_propagation();
                                w.open_reaction_bar(bar_key.clone(), f32::from(ev.position().y), cx)
                            },
                        ))
                    });
                    let quick_bar = (bar_open && can_act).then(|| {
                        let selected = chat::get_my_reaction(m).map(str::to_string);
                        // painted after the rest of the list: later rows
                        // drew over it
                        gpui::deferred(self.reaction_bar_view(
                            &key,
                            m.seq.unwrap_or(0),
                            selected,
                            mine,
                            &pills_place,
                            window,
                            cx,
                        ))
                        .priority(1)
                        // an absolute child of the message: it follows the
                        // message's transforms
                        .transformed(true)
                    });
                    let reply_action = can_reply.then(|| {
                        message_action(
                            format!("reply-{key}"),
                            "reply-16",
                            false,
                            tr("chat_window.reply").to_string(),
                            &rf.reply,
                            reply_kb,
                        )
                        .on_click(cx.listener(move |w, _, window, cx| {
                            cx.stop_propagation();
                            w.set_reply(reply_seq, window, cx)
                        }))
                    });
                    // the actions: react then reply on both sides, fading in
                    // with the row's hover (0.15s)
                    let actions = can_reply.then(|| {
                        div()
                            .id(SharedString::from(format!("actions-{key}")))
                            .tab_anchor(&pills_place)
                            .flex_none()
                            .flex()
                            .gap(px(2.))
                            // focus within the row shows them too
                            .opacity(if bar_open || focus_within { 1.0 } else { 0.0 })
                            .transitions(|t| t.opacity(millis(150).with_easing(ease)))
                            .group_hover(row_group.clone(), |s| s.opacity(1.0))
                            .children(react_action)
                            .children(reply_action)
                    });
                    let row_el = div()
                        .track_focus(&rf.row)
                        .tab_anchor(&row_place)
                        // the row isn't focusable: a press on it leaves the
                        // focus where it was
                        .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                            window.prevent_default()
                        })
                        .mt(px(top_gap))
                        .relative()
                        .flex()
                        .flex_col()
                        .when(mine, |d| d.items_end())
                        .when(!mine, |d| d.items_start())
                        .child(
                            div()
                                .id(row_group.clone())
                                .group(row_group.clone())
                                .on_mouse_down(gpui::MouseButton::Right, {
                                    let key = key.clone();
                                    cx.listener(move |w, ev: &gpui::MouseDownEvent, _, cx| {
                                        w.show_message_menu(
                                            &key,
                                            f32::from(ev.position.x),
                                            f32::from(ev.position.y),
                                            cx,
                                        );
                                    })
                                })
                                .relative()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .when(mine, |d| d.flex_row_reverse())
                                .child(
                                    div()
                                        .relative()
                                        .max_w(px(row_width * 0.75))
                                        .opacity(if faded { 0.6 } else { 1.0 })
                                        .rounded_tl(px(tl))
                                        .rounded_tr(px(tr_))
                                        .rounded_bl(px(bl))
                                        .rounded_br(px(br))
                                        .when(!has_images, |d| {
                                            d.shadow(self.bubble_rings(&key, m.seq, window))
                                        })
                                        .flex()
                                        .flex_col()
                                        .when(mine, |d| d.items_end())
                                        .child(super::jump::place_recorder(
                                            self.row_places.clone(),
                                            key.clone(),
                                            list_offset,
                                        ))
                                        .children(images)
                                        .when_some(files, |d, files| {
                                            d.child(
                                                div()
                                                    .when(has_images, |d| d.mt(px(2.)))
                                                    .child(files),
                                            )
                                        })
                                        .when(has_bubble, |d| {
                                            d.child(
                                                div()
                                                    .when(has_images || has_files, |d| d.mt(px(2.)))
                                                    // the bubble's pop:
                                                    // scale(.9), from the
                                                    // bubble's bottom corner
                                                    // (the row rises and fades)
                                                    .when(pop_t < 1.0, |d| {
                                                        d.transform(
                                                            gpui::ElementTransform::scale(
                                                                0.9 + 0.1 * pop,
                                                            )
                                                            .origin(
                                                                gpui::relative(if mine {
                                                                    1.
                                                                } else {
                                                                    0.
                                                                }),
                                                                gpui::relative(1.),
                                                            ),
                                                        )
                                                    })
                                                    .child(body),
                                            )
                                        }),
                                )
                                .children(actions)
                                .children(quick_bar),
                        )
                        .children(reactions)
                        .children(status_line);
                    column = column.child(if pop_t < 1.0 {
                        // the measured box plus its top margin
                        let gap = top_gap;
                        let heights = self.row_heights.clone();
                        let natural = heights.borrow().get(&row_id).copied().unwrap_or(0.0);
                        let measure = row_id.clone();
                        div()
                            .flex_none()
                            .h(px(natural * grow))
                            .overflow_hidden()
                            .child(
                                row_el
                                    .top(px(6. * (1. - pop)))
                                    .opacity((pop * 1.2).min(1.0))
                                    .child(
                                        gpui::canvas(
                                            move |b, _, _| {
                                                heights.borrow_mut().insert(
                                                    measure.clone(),
                                                    f32::from(b.size.height) + gap,
                                                );
                                            },
                                            |_, _, _, _| {},
                                        )
                                        .absolute()
                                        .inset_0(),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        self.row_heights.borrow_mut().remove(&row_id);
                        row_el.into_any_element()
                    });
                }
                if let Some(&last) = group.messages.last() {
                    let m = &c.messages[last];
                    let label = chat::time::parse_ms(&m.created_at)
                        .map(time_label)
                        .unwrap_or_default();
                    column = column.child(
                        div()
                            .mt(px(2.))
                            .flex()
                            .when(group.from_me, |d| d.justify_end())
                            .text_size(px(theme::TINY_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(label),
                    );
                }
            }
        }
        if animating {
            window.request_animation_frame();
        }
        // older history near the top
        if self.list.offset(now) < 200.0
            && c.has_more_before
            && !c.is_loading_older
            && !self.stick_bottom
        {
            let weak = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = weak.update(cx, |w, cx| w.load_older(cx));
            });
        }
        // the list starts at the bottom, and keeps its place when older pages land
        let max = self.list.max();
        // the list is anchored at the bottom: at its end the list stays
        // there as it grows (a new conversation, a message, an image that
        // loads, a removed message), drawn against the bottom with this
        // frame's layout; anywhere else it keeps its offset. A wheel, a thumb
        // drag or a glide moves the offset, which unpins it.
        let offset = self.list.offset(now);
        let settled = !self.list.animating(now);
        let pinned = self.stick_bottom
            || (settled
                && (max - offset < 0.5
                    || self.pinned_at.is_some_and(|at| (at - offset).abs() < 0.5)));
        let anchor = self.anchor_from_bottom.take();
        if pinned {
            self.list.scroll_to(max);
        }
        if self.stick_bottom {
            // the height is last frame's: hold the bottom until it stops growing
            if max > 0.0 {
                if self.stick_max == Some(max) {
                    self.stick_bottom = false;
                    self.stick_max = None;
                } else {
                    self.stick_max = Some(max);
                }
            }
            window.request_animation_frame();
        } else if let Some(from_bottom) = anchor.filter(|_| !pinned) {
            self.list.scroll_to((max - from_bottom).max(0.0));
            window.request_animation_frame();
        }
        self.list.set_pin_bottom(pinned);
        self.pinned_at = pinned.then(|| self.list.offset(now));
        self.settle_reveal(window);
        self.update_away(&c, now);
        self.row_focus
            .borrow_mut()
            .retain(|key, _| drawn_rows.contains(key));
        self.selectable.retain(|key, _| drawn_rows.contains(key));
        let list = self.list.render(now, window, column);
        let overlays = self.render_list_overlays(&c, now, window, cx);
        div()
            .id("chat-list")
            .relative()
            .flex_1()
            .min_h(px(0.))
            .on_hover(cx.listener(|w, hovered: &bool, _, cx| {
                w.list_hovered = *hovered;
                cx.notify();
            }))
            .on_scroll_wheel(cx.listener(|w, ev: &ScrollWheelEvent, _, cx| {
                if w.list.wheel(ev) {
                    w.stick_bottom = false;
                    w.list_scrolled_at = Some(Instant::now());
                    cx.notify();
                }
            }))
            .child(list)
            .children(overlays)
            .into_any_element()
    }
}

impl Render for ChatWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.conversations.iter().any(|c| c.is_typing) {
            window.request_animation_frame();
        }
        let sidebar = self.render_sidebar(now, window, cx);
        let header = self.render_header(now, window, cx);
        let messages = self.render_messages(now, window, cx);
        let composer = self.render_composer(now, window, cx);
        let picker = self.render_picker(window, cx);
        let handle = self
            .friend_picker
            .is_none()
            .then(|| self.render_resize_handle(cx));
        let toast = self.render_report_toast(window, cx);
        let messages = div()
            .flex_1()
            .min_h_0()
            .relative()
            .flex()
            .flex_col()
            .child(messages)
            .children(toast);
        let drop_target = self.render_drop_target(window, cx);
        let mut dialogs = self.render_dialogs(window, cx);
        dialogs.extend(self.render_lightbox(window, cx));
        // the window's root has the focus from the start: Tab works before
        // any click
        if window.focused(cx).is_none() {
            window.focus(&self.root_focus, cx);
        }
        let root = div().id("chat-window");
        self.window_keys(root, cx)
            .relative()
            .on_mouse_move(cx.listener(|w, ev: &gpui::MouseMoveEvent, window, cx| {
                if w.thumb_drag.is_some() {
                    if ev.pressed_button != Some(gpui::MouseButton::Left) {
                        w.thumb_drag = None;
                        cx.notify();
                    } else {
                        w.thumb_drag_to(f32::from(ev.position.y), cx);
                    }
                }
                if w.resizing.is_some() {
                    if ev.pressed_button != Some(gpui::MouseButton::Left) {
                        w.end_resize(cx);
                    } else {
                        w.resize_to(f32::from(ev.position.x), window, cx);
                    }
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|w, _, _, cx| {
                    w.thumb_drag = None;
                    w.end_resize(cx)
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|w, _, _, cx| {
                    w.thumb_drag = None;
                    w.end_resize(cx)
                }),
            )
            .size_full()
            .flex()
            .bg(hex(theme::BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .text_color(hex(theme::BODY))
            .map(theme::root_font)
            .map(crate::components::focus::handle_tab)
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(div().h(px(1.)).bg(theme::border()))
                    .relative()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .flex()
                            .flex_col()
                            .child(messages)
                            .child(composer)
                            .children(drop_target),
                    )
                    .children(picker),
            )
            .children(handle)
            .children(crate::shell::resize_handles(window))
            .children(dialogs)
    }
}

/// A tooltip drawn in this window: the popover background and border, 6px
/// above the button and centered on it, fading in 0.15s while `group` is
/// hovered.
fn chat_tip(group: SharedString, label: String, shown: bool) -> impl IntoElement {
    div()
        .absolute()
        .bottom(px(34.))
        .left(px(14. - 100.))
        .w(px(200.))
        .flex()
        .justify_center()
        .child(
            div()
                .id(SharedString::from(format!("{group}-tip")))
                .px(px(9.))
                .py(px(5.))
                .rounded(px(6.))
                .bg(hex(POP))
                .border_1()
                .border_color(white(0.1))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(4.), theme::black(0.4)).blur_radius(px(12.)),
                ])
                .text_size(px(theme::SMALL_SIZE))
                .text_color(hex(theme::MUTED))
                .whitespace_nowrap()
                .opacity(if shown { 1.0 } else { 0.0 })
                .transitions(|t| t.opacity(millis(150).with_easing(ease)))
                .group_hover(group, |s| s.opacity(1.0))
                .child(label),
        )
}

/// A UTF-16 offset in `text` as a byte offset (the input handler's units).
fn utf16_to_byte(text: &str, utf16: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= utf16 {
            return Some(byte);
        }
        units += ch.len_utf16();
    }
    (units >= utf16).then_some(text.len())
}
