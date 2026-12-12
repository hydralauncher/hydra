//! Jumping to a quoted message: loading back to it when it is older than
//! the history, gliding it to the middle (0.4s) and flashing its ring; the
//! ring around the message being replied to (fading over 0.35s).

use std::time::Instant;

use gpui::{BoxShadow, Context, px};
use hydra_core::chat;

use super::{ChatWindow, fetch_page, mock};
use crate::app;
use crate::theme;
use crate::ui_thread;

/// A message's last painted place: its bounds and the list's offset then.
#[derive(Clone, Copy)]
pub(super) struct RowPlace {
    pub top: f32,
    pub height: f32,
    pub offset: f32,
}

impl ChatWindow {
    /// Jumps to a message: reveals it, loading older pages first when needed.
    pub(super) fn jump_to(&mut self, seq: i64, cx: &mut Context<Self>) {
        let Some(id) = self.active.clone() else {
            return;
        };
        let loaded = self
            .active_conversation()
            .is_some_and(|c| c.messages.iter().any(|m| m.seq == Some(seq)));
        if loaded {
            self.reveal(format!("seq:{seq}"), cx);
        } else {
            self.load_through(&id, seq, cx);
        }
    }

    /// Once laid out, the message scrolls to the middle and flashes.
    fn reveal(&mut self, key: String, cx: &mut Context<Self>) {
        self.stick_bottom = false;
        self.reveal_pending = Some((key, 0));
        cx.notify();
    }

    /// Called while rendering the list: the pending reveal glides when its
    /// row has been painted (a few frames at most).
    pub(super) fn settle_reveal(&mut self, window: &mut gpui::Window) {
        let Some((key, frames)) = self.reveal_pending.take() else {
            return;
        };
        let place = self.row_places.borrow().get(&key).copied();
        match place {
            Some(place) => {
                let content_y = place.top - self.list.viewport_top() + place.offset;
                let target = content_y + place.height / 2.0 - self.list.viewport_height() / 2.0;
                self.list.glide_to(target, 400.0);
                self.flash = Some((key, Instant::now()));
                window.request_animation_frame();
            }
            None if frames < 30 => {
                self.reveal_pending = Some((key, frames + 1));
                window.request_animation_frame();
            }
            None => {}
        }
    }

    /// Older pages until `seq` is in, then reveal it.
    fn load_through(&mut self, friend_id: &str, seq: i64, cx: &mut Context<Self>) {
        if mock() {
            return;
        }
        let Some(oldest) = self
            .update_conversation(friend_id, |c| {
                let oldest = c.messages.iter().find_map(|m| m.seq)?;
                if oldest <= seq || c.is_loading_older || !c.has_more_before {
                    return None;
                }
                c.is_loading_older = true;
                Some(oldest)
            })
            .flatten()
        else {
            return;
        };
        let id = friend_id.to_string();
        let (api, language) = (app::api(), app::i18n().language().to_string());
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-load-through",
            {
                let id = id.clone();
                move || {
                    let mut loaded = Vec::new();
                    let mut oldest = oldest;
                    let mut has_more = true;
                    while has_more && oldest > seq {
                        let Ok(page) = fetch_page(
                            &api,
                            &language,
                            &id,
                            Some(oldest),
                            None,
                            chat::CHAT_MESSAGES_MAX_PAGE_SIZE,
                        ) else {
                            break;
                        };
                        let Some(first) = page.messages.first().map(|m| m.seq) else {
                            has_more = false;
                            break;
                        };
                        oldest = first;
                        has_more = page.has_more;
                        loaded.extend(page.messages);
                    }
                    (loaded, has_more)
                }
            },
            move |(loaded, has_more), cx| {
                let _ = weak.update(cx, |w, cx| {
                    let found = loaded.iter().any(|m| m.seq == seq);
                    w.update_conversation(&id, |c| {
                        c.is_loading_older = false;
                        c.has_more_before = has_more;
                        let older = loaded
                            .iter()
                            .map(|m| chat::to_chat_message(m, &id, true))
                            .collect();
                        chat::merge_chat_messages(&mut c.messages, older);
                    });
                    if found {
                        w.reveal(format!("seq:{seq}"), cx);
                    }
                    cx.notify();
                });
            },
        );
    }

    /// The rings: 2px of the window color off the bubble, then the muted ring
    /// (3px at .5 while replying to it, 4px at .9 while it flashes), fading
    /// in and out over 0.35s.
    pub(super) fn bubble_rings(
        &self,
        key: &str,
        seq: Option<i64>,
        window: &mut gpui::Window,
    ) -> Vec<BoxShadow> {
        let ms = |at: Instant| at.elapsed().as_secs_f32() * 1000.0;
        let flash = self
            .flash
            .as_ref()
            .filter(|(k, _)| k == key)
            .map(|(_, at)| {
                let t = ms(*at);
                let hold = chat::FLASH_DURATION_MS as f32;
                if t < hold {
                    (t / 350.0).min(1.0)
                } else {
                    1.0 - ((t - hold) / 350.0).min(1.0)
                }
            });
        let replying_seq = self.active_conversation().and_then(|c| c.reply_to_seq);
        let replying = (seq.is_some() && seq == replying_seq).then(|| {
            self.reply_enter
                .map(|at| (ms(at) / 350.0).min(1.0))
                .unwrap_or(1.0)
        });
        // highlighted: replied to, or its reaction bar / picker is open
        let reacting = self
            .react_ring
            .filter(|(s, _)| seq == Some(*s))
            .map(|(_, at)| (ms(at) / 350.0).min(1.0));
        let replying = match (replying, reacting) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        let leaving = [self.reply_ring_out, self.react_ring_out]
            .into_iter()
            .flatten()
            .filter(|(s, _)| seq == Some(*s) && replying.is_none())
            .map(|(_, at)| 1.0 - (ms(at) / 350.0).min(1.0))
            .reduce(f32::max);
        let (alpha, ring, strength) = match (flash, replying.or(leaving)) {
            (Some(f), _) if f > 0.0 => (f, 4.0, 0.9),
            (_, Some(r)) => (r, 3.0, 0.5),
            _ => return Vec::new(),
        };
        if alpha <= 0.0 {
            return Vec::new();
        }
        if alpha < 1.0 || flash.is_some() {
            window.request_animation_frame();
        }
        let ring_color = theme::rgba8(240, 241, 247, strength * alpha);
        let b = theme::BACKGROUND;
        let gap = theme::rgba8((b >> 16) as u8, (b >> 8) as u8, b as u8, alpha);
        vec![
            BoxShadow::new(px(0.), px(0.), ring_color).spread_radius(px(ring)),
            BoxShadow::new(px(0.), px(0.), gap).spread_radius(px(2.)),
        ]
    }

    /// Follows the open reaction bar or reaction picker: the ring comes on
    /// the message it reacts to and fades off the last one (0.35s).
    pub(super) fn sync_react_ring(&mut self) {
        let reacting = self.picker.as_ref().and_then(|p| p.reaction).or_else(|| {
            self.reaction_bar
                .as_ref()
                .and_then(|(key, _)| key.strip_prefix("seq:")?.parse().ok())
        });
        if reacting == self.react_ring.map(|(s, _)| s) {
            return;
        }
        let now = Instant::now();
        if let Some((previous, _)) = self.react_ring.take() {
            self.react_ring_out = Some((previous, now));
        }
        self.react_ring = reacting.map(|s| (s, now));
    }

    /// The flash is over (1.6s + its fade).
    pub(super) fn expire_flash(&mut self) {
        if self
            .flash
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed().as_millis() as u64 > chat::FLASH_DURATION_MS + 400)
        {
            self.flash = None;
        }
    }
}

/// Records a row's painted bounds (and the offset it was painted at).
pub(super) fn place_recorder(
    places: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<String, RowPlace>>>,
    key: String,
    offset: f32,
) -> impl gpui::IntoElement {
    use gpui::Styled;
    gpui::canvas(
        move |bounds, _, _| {
            places.borrow_mut().insert(
                key.clone(),
                RowPlace {
                    top: f32::from(bounds.origin.y),
                    height: f32::from(bounds.size.height),
                    offset,
                },
            );
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}
