//! The chat window, its own OS window: the conversations sidebar, the
//! header and the message list; opening it on a conversation and on
//! incoming messages.
//!
//! `HYDRA_CHAT_MOCK=1` (dev only) fills it with fake conversations covering
//! the message states, without the API (and without marking anything read).

mod attach;
mod composer;
mod dialogs;
mod emoji;
mod friend_picker;
mod images;
mod jump;
mod keyframes;
mod list_extras;
mod support;
pub use composer::key_bindings as composer_key_bindings;
pub use friend_picker::key_bindings as window_key_bindings;
pub use support::{
    on_message as support_message, on_message_updated as support_message_updated,
    on_state_changed as support_state_changed, resync as support_resync,
};
mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, Task, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use hydra_core::api::{ApiError, Options};
use hydra_core::chat::{
    self, ChatConversation, ChatConversationsPage, ChatLoadState, ChatMessage, ChatMessageDto,
    ChatMessageStatus, ChatMessagesPage, ChatReactionUpdate, ProfileFriends, UserFriend, parse,
};
use hydra_core::chat_unread::ChatUnreadState;
use hydra_core::social::{ChatWindowState, PendingChatFriend, SocialWindowKind};

use crate::components::ScrollArea;
use crate::components::selectable_text::SelectableText;
use crate::theme::Tween;
use crate::{app, ui_thread};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn mock() -> bool {
    std::env::var_os("HYDRA_CHAT_MOCK").is_some()
}

fn now_ms() -> i64 {
    app::now_ms() as i64
}

/// A message row's focus handles (see `ChatWindow::row_focus`).
#[derive(Clone)]
pub(super) struct RowFocus {
    pub row: gpui::FocusHandle,
    pub react: gpui::FocusHandle,
    pub reply: gpui::FocusHandle,
}

pub struct ChatWindow {
    conversations: Vec<ChatConversation>,
    active: Option<String>,
    friends: Vec<UserFriend>,
    focused: bool,
    shown: bool,
    list_request: u64,
    friends_request: u64,
    official_request: u64,
    official_revision: Option<u64>,
    typing_timers: HashMap<String, Task<()>>,
    last_marked_seq: HashMap<String, i64>,
    newer_loads: HashSet<String>,
    hidden_at: HashMap<String, i64>,
    mark_read_task: Option<Task<()>>,
    query: String,
    query_state: Entity<gpui_elements::editable_text::EditableTextState>,
    /// The composer's draft (the open conversation's, kept on it).
    draft_state: Entity<gpui_elements::editable_text::EditableTextState>,
    syncing_draft: bool,
    last_typing_ping: HashMap<String, i64>,
    cooldown: Option<chat::ChatSendCooldown>,
    cooldown_task: Option<Task<()>>,
    rate_window: Option<i64>,
    /// The emoji picker (the composer's or a reaction's) and the quick bar.
    picker: Option<emoji::Picker>,
    reaction_bar: Option<(String, Instant)>,
    /// The quick bar's buttons (the reactions, then more), and whether its
    /// opening still has to focus the selected one.
    bar_focus: Vec<gpui::FocusHandle>,
    bar_focus_pending: bool,
    /// Each message row's focus (focus within the row shows the actions)
    /// and its two actions', by item key; pruned to the drawn rows.
    row_focus: std::cell::RefCell<HashMap<String, RowFocus>>,
    selectable: HashMap<String, SelectableText>,
    /// The message whose link is under the pointer.
    link_hover: Option<String>,
    emoji_query: Entity<gpui_elements::editable_text::EditableTextState>,
    emoji_tab: chat::EmojiCategoryId,
    emoji_hover: Option<usize>,
    /// The picker's grid: a button per emoji (the arrows move between them,
    /// 8 to a row), its scroll, the focused one's box, and whether the
    /// keyboard just moved there (it scrolls into view).
    emoji_focus: Vec<gpui::FocusHandle>,
    emoji_scroll: gpui::ScrollHandle,
    emoji_cell: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    emoji_reveal: bool,
    /// Support's "+" button, where its attach menu opens from.
    attach_anchor: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
    /// The open image, the spoilers revealed, the sender's own image bytes
    /// (by attachment id, for "memory:" sources).
    lightbox: Option<images::Lightbox>,
    /// The lightbox's close button (a modal dialog focuses it) and what had
    /// the focus before (the dialog hands it back when it closes).
    lightbox_close: gpui::FocusHandle,
    lightbox_opener: crate::components::focus::Opener,
    /// The leaving and report dialogs: Go back and the reasons' radios, the
    /// focus each takes when it opens and what had it before (given back
    /// when it closes).
    leaving_back: gpui::FocusHandle,
    reason_focus: Vec<gpui::FocusHandle>,
    dialog_focus_pending: bool,
    dialog_opener: crate::components::focus::Opener,
    /// Images being prepared per conversation, when each preview popped in,
    /// the note under the box, the image messages on their way, the checks.
    preparing: HashMap<String, usize>,
    /// Away from the newest message: from which one, where the "new" divider
    /// goes, when the jump button and its badge and the sticky day showed.
    away_from: Option<String>,
    new_since: Option<String>,
    jump_shown: Option<Instant>,
    jump_leaving: Option<Instant>,
    badge_shown: Option<Instant>,
    sticky_shown: Option<Instant>,
    /// The overlay scrollbar: the last wheel, hover, the thumb's drag
    /// (pointer y, offset, track room).
    list_scrolled_at: Option<Instant>,
    list_hovered: bool,
    thumb_hovered: bool,
    thumb_drag: Option<(f32, f32, f32)>,
    /// The list's height while sticking to the bottom (held until it settles).
    stick_max: Option<f32>,
    /// The offset the list was pinned to its end at last frame.
    pinned_at: Option<f32>,
    popped: HashMap<String, Instant>,
    image_note: Option<chat::ChatDraftImageError>,
    image_note_task: Option<Task<()>>,
    /// Support: why a file wasn't added (its translation key), for a while.
    support_note: Option<&'static str>,
    support_note_task: Option<Task<()>>,
    /// Support: the logs being zipped for the composer.
    collecting_logs: bool,
    /// Support cards' text fields (forms, email asks), by message and field.
    support_fields: HashMap<String, Entity<gpui_elements::editable_text::EditableTextState>>,
    /// Support forms' choices in their select fields, by message and field.
    support_choices: HashMap<String, String>,
    /// Support cards whose answer is on its way (by message key).
    support_answering: std::collections::HashSet<String>,
    /// Support cards whose answer failed or was refused: why (its translation
    /// key), by message key.
    support_answer_failed: HashMap<String, &'static str>,
    outgoing: HashMap<String, attach::Outgoing>,
    pending_checks: attach::PendingChecks,
    drop_shown: Option<Instant>,
    /// The window's own focus: its keys (Escape, Ctrl+Tab) work with no field focused.
    root_focus: gpui::FocusHandle,
    revealed: HashSet<String>,
    draft_bytes: HashMap<String, std::sync::Arc<[u8]>>,
    /// Each message's last painted place (jumping to a quote).
    row_places: std::rc::Rc<std::cell::RefCell<HashMap<String, jump::RowPlace>>>,
    /// The message to reveal once painted (and the frames waited).
    reveal_pending: Option<(String, u32)>,
    flash: Option<(String, Instant)>,
    /// The ring leaving the message no longer replied to.
    reply_ring_out: Option<(i64, Instant)>,
    /// The message whose reaction bar or picker is open, ringed as the one
    /// replied to, since when; and the ring leaving it.
    react_ring: Option<(i64, Instant)>,
    react_ring_out: Option<(i64, Instant)>,
    /// The message menu, the report and leaving dialogs, the "sent" toast.
    menu: Option<dialogs::MessageMenu>,
    report: Option<dialogs::Report>,
    report_details: Entity<gpui_elements::editable_text::EditableTextState>,
    report_sent_at: Option<Instant>,
    report_sent_task: Option<Task<()>>,
    leaving: Option<dialogs::Leaving>,
    /// The new-conversation picker in place of the list.
    friend_picker: Option<friend_picker::FriendPicker>,
    picker_query: Entity<gpui_elements::editable_text::EditableTextState>,
    new_rotation_at: Option<Instant>,
    /// When the header banner appeared (it fades in 0.25s) and the last
    /// picture it drew, kept while the next friend's loads.
    banner_at: Option<Instant>,
    banner_shown: Option<crate::anim_image::Picture>,
    /// Each message's reaction pills and when a new one appeared (it pops
    /// in); the pills a message had when first drawn don't pop.
    pill_seen: HashMap<String, HashMap<String, Option<Instant>>>,
    /// The sidebar drag: (the pointer's x, the width) where it started.
    resizing: Option<(f32, f32)>,
    first_emoji: Option<String>,
    reaction_bar_below: bool,
    overlay_closed_at: Option<Instant>,
    overlay_closed_key: Option<String>,
    /// The reaction each message is being set to (one request at a time).
    reaction_targets: HashMap<String, Option<String>>,
    reaction_error: Option<(String, bool)>,
    reaction_error_task: Option<Task<()>>,
    /// A refused send shakes the box.
    shake: Option<Instant>,
    reply_enter: Option<Instant>,
    sidebar_width: f32,
    /// The sidebar rows slide to their new places (320ms).
    row_y: HashMap<String, Tween>,
    /// Messages already there when the conversation opened (no entrance).
    initial: HashSet<String>,
    /// The entrance of each new message (grow 200ms, pop 320ms).
    entering: HashMap<String, Instant>,
    /// Entering rows' natural heights (measured as they grow in).
    row_heights: std::rc::Rc<std::cell::RefCell<HashMap<String, f32>>>,
    /// The composer's height (the emoji picker sits on it).
    composer_h: std::rc::Rc<std::cell::Cell<f32>>,
    images: HashMap<String, Option<std::sync::Arc<gpui::RenderImage>>>,
    /// Profile banners by URL: whole (their own aspect) and playing when
    /// animated, drawn to cover their box.
    banners: HashMap<String, Option<crate::anim_image::Picture>>,
    list: ScrollArea,
    /// The list starts at (and follows) the bottom.
    stick_bottom: bool,
    /// Older history loaded above: the distance from the bottom to keep.
    anchor_from_bottom: Option<f32>,
    _subs: Vec<gpui::Subscription>,
}

thread_local! {
    static OPEN: RefCell<Option<(AnyWindowHandle, Entity<ChatWindow>)>> = const { RefCell::new(None) };
    /// Conversations asked for before the window drained them.
    static PENDING: RefCell<Vec<PendingChatFriend>> = const { RefCell::new(Vec::new()) };
}

/// The chat window is open.
pub fn is_open() -> bool {
    OPEN.with(|o| o.borrow().is_some())
}

fn entity() -> Option<Entity<ChatWindow>> {
    OPEN.with(|o| o.borrow().as_ref().map(|(_, e)| e.clone()))
}

fn with_window<R>(
    cx: &mut App,
    f: impl FnOnce(&mut ChatWindow, &mut Context<ChatWindow>) -> R,
) -> Option<R> {
    let entity = entity()?;
    Some(entity.update(cx, f))
}

thread_local! {
    /// Whether the window is focused and the active conversation, readable
    /// without the App.
    static FOCUS: RefCell<(bool, Option<String>, Vec<String>)> = const { RefCell::new((false, None, Vec::new())) };
}

impl ChatWindow {
    /// The focus snapshot the chat service reads.
    fn publish_focus(&self) {
        let open = self
            .conversations
            .iter()
            .map(|c| c.friend.id.clone())
            .collect();
        FOCUS.with(|f| *f.borrow_mut() = (self.shown && self.focused, self.active.clone(), open));
    }
}

// ---- focus ------------------------------------------------------------------

/// The chat window is focused.
pub fn is_focused() -> bool {
    FOCUS.with(|f| f.borrow().0)
}

/// The window is focused, on that conversation.
pub fn is_conversation_visible(friend_id: &str) -> bool {
    FOCUS.with(|f| {
        let f = f.borrow();
        f.0 && f.1.as_deref() == Some(friend_id)
    })
}

/// The conversation is open in the focused window.
pub fn is_conversation_open_in_focused_window(friend_id: &str) -> bool {
    FOCUS.with(|f| {
        let f = f.borrow();
        f.0 && f.2.iter().any(|id| id == friend_id)
    })
}

// ---- opening ----------------------------------------------------------------

/// The open window (the social windows' session reads its bounds).
pub fn handle() -> Option<AnyWindowHandle> {
    OPEN.with(|o| o.borrow().as_ref().map(|(h, _)| *h))
}

/// What the session restores.
pub fn window_state(cx: &App) -> Option<ChatWindowState> {
    let entity = entity()?;
    let w = entity.read(cx);
    Some(
        ChatWindowState {
            active_friend_id: w.active.clone(),
            open_friend_ids: w
                .conversations
                .iter()
                .map(|c| c.friend.id.clone())
                .collect(),
            open_friends: w.conversations.iter().map(|c| c.friend.clone()).collect(),
        }
        .sanitized(),
    )
}

/// Every conversation of the session, the active one shown.
pub fn restore(friends: Vec<UserFriend>, active: Option<String>, cx: &mut App) {
    let Some((first, pending)) =
        hydra_core::social::restore_chat_window_plan(&friends, active.as_deref())
    else {
        return;
    };
    PENDING.with(|p| p.borrow_mut().extend(pending));
    open(first, cx);
}

/// Focuses (or creates) the window on that friend's conversation.
pub fn open(friend: UserFriend, cx: &mut App) {
    open_with(friend, true, cx);
}

/// [`open`] with `activate`: false opens it in the background.
fn open_with(friend: UserFriend, activate: bool, cx: &mut App) {
    PENDING.with(|p| {
        p.borrow_mut().push(PendingChatFriend {
            friend,
            is_background: !activate,
        })
    });
    let open = OPEN.with(|o| o.borrow().clone());
    if let Some((handle, entity)) = open {
        let alive = handle
            .update(cx, |_, window, cx| {
                if activate {
                    crate::services::deeplink::bring_to_front(window, cx);
                }
            })
            .is_ok();
        if alive {
            entity.update(cx, |w, cx| w.open_pending(cx));
            return;
        }
        OPEN.with(|o| o.borrow_mut().take());
    }
    create(activate, cx);
}

/// Sign-out: the window goes (its bounds remembered), its tabs with it.
pub fn close(cx: &mut App) {
    let Some((handle, _)) = OPEN.with(|o| o.borrow_mut().take()) else {
        return;
    };
    let _ = handle.update(cx, |_, window, _| {
        crate::services::social::remember_bounds(window, SocialWindowKind::Chat);
        window.remove_window();
    });
}

/// An incoming message: a closed window opens in the background on the
/// sender; an open one gets a background tab for a new sender.
pub fn show_incoming_message(friend: UserFriend, cx: &mut App) {
    let Some(entity) = entity() else {
        open_with(friend, false, cx);
        return;
    };
    let has_tab = entity
        .read(cx)
        .conversations
        .iter()
        .any(|c| c.friend.id == friend.id);
    if !has_tab {
        PENDING.with(|p| {
            p.borrow_mut().push(PendingChatFriend {
                friend,
                is_background: true,
            })
        });
        entity.update(cx, |w, cx| w.open_pending(cx));
    }
}

/// A header that drags the window: Windows hit-tests it and Linux moves on
/// the press; macOS moves after 4px and double-clicks as System Settings
/// says (titlebar.rs).
pub(super) fn bar_drag(bar: gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div> {
    use gpui::{InteractiveElement, WindowControlArea};
    if cfg!(target_os = "macos") {
        crate::titlebar::drag_area(bar)
    } else {
        bar.window_control_area(WindowControlArea::Drag)
            .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                window.start_window_move()
            })
    }
}

fn create(activate: bool, cx: &mut App) {
    let bounds = crate::services::social::window_bounds(SocialWindowKind::Chat, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(app::tr("chat_window.title")),
            appears_transparent: true,
            // macOS: the lights centered on the 52px headers, the first dot
            // 20px in like a toolbar of that height (the origin is the
            // 16px-tall button frame's); view.rs keeps the row clear
            traffic_light_position: cfg!(target_os = "macos")
                .then(|| gpui::point(px(19.), px(18.))),
        }),
        window_min_size: Some(size(px(400.), px(420.))),
        window_decorations: crate::services::prefs::window_decorations(),
        app_id: Some(crate::services::taskbar_identity::APP_ID.into()),
        focus: activate,
        show: true,
        ..Default::default()
    };
    let result = crate::services::taskbar_identity::open_window(cx, options, |window, cx| {
        window.on_window_should_close(cx, |window, _| {
            crate::services::social::remember_bounds(window, SocialWindowKind::Chat);
            OPEN.with(|o| o.borrow_mut().take());
            FOCUS.with(|f| *f.borrow_mut() = (false, None, Vec::new()));
            true
        });
        crate::services::analytics::watch(window, "window.chat", cx);
        cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, _| {
                if window.is_window_active() {
                    crate::services::social::set_focused(SocialWindowKind::Chat);
                }
            })
            .detach();
            let mut w = ChatWindow::new(activate, window, cx);
            w.shown = true;
            w
        })
    });
    let handle = match result {
        Ok(handle) => handle,
        Err(error) => {
            log::error!("chat window: {error}");
            return;
        }
    };
    let Ok(entity) = handle.entity(cx) else {
        return;
    };
    OPEN.with(|o| *o.borrow_mut() = Some((handle.into(), entity.clone())));
    entity.update(cx, |w, cx| {
        w.open_pending(cx);
        if mock() {
            w.load_mock(cx);
        } else {
            w.load_conversations(cx, true);
        }
    });
}

impl ChatWindow {
    fn new(activate: bool, window: &mut gpui::Window, cx: &mut Context<Self>) -> Self {
        let query_state = crate::components::text_field::text_state(cx);
        let sub = cx.subscribe(
            &query_state,
            |w: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                w.query = state.read(cx).as_str().to_string();
                crate::services::analytics::searched("chat_list", &w.query);
                cx.notify();
            },
        );
        let draft_state = crate::components::text_field::text_state(cx);
        let draft_sub = cx.subscribe(
            &draft_state,
            |w: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                w.draft_edited(text, cx);
            },
        );
        let emoji_query = crate::components::text_field::text_state(cx);
        let emoji_sub = cx.subscribe(
            &emoji_query,
            |w: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                crate::services::analytics::searched("chat_emoji", state.read(cx).as_str());
                w.emoji_hover = None;
                cx.notify();
            },
        );
        let picker_query = crate::components::text_field::text_state(cx);
        let picker_sub = cx.subscribe(
            &picker_query,
            |w: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                crate::services::analytics::searched("chat_friends", state.read(cx).as_str());
                if let Some(p) = w.friend_picker.as_mut() {
                    p.active = 0;
                }
                cx.notify();
            },
        );
        let report_details = crate::components::text_field::text_state(cx);
        let report_sub = cx.subscribe(
            &report_details,
            |w: &mut Self, _, _: &gpui_elements::editable_text::TextChanged, cx| {
                w.report_details_edited(cx);
            },
        );
        let focus_sub = cx.observe_window_activation(window, |w: &mut Self, window, cx| {
            w.focused = window.is_window_active();
            w.publish_focus();
            w.schedule_mark_read(cx);
        });
        let width = app::storage_get(chat::CHAT_SIDEBAR_WIDTH_STORAGE_KEY)
            .and_then(|w| w.parse::<f64>().ok())
            .filter(|w| *w > 0.0)
            .map(|w| chat::clamp_chat_sidebar_width(w, f64::INFINITY) as f32)
            .unwrap_or(chat::CHAT_SIDEBAR_INITIAL_WIDTH as f32);
        ChatWindow {
            conversations: Vec::new(),
            active: None,
            friends: Vec::new(),
            focused: activate,
            shown: false,
            list_request: 0,
            friends_request: 0,
            official_request: 0,
            official_revision: None,
            typing_timers: HashMap::new(),
            last_marked_seq: HashMap::new(),
            newer_loads: HashSet::new(),
            hidden_at: HashMap::new(),
            mark_read_task: None,
            query: String::new(),
            query_state,
            draft_state,
            syncing_draft: false,
            last_typing_ping: HashMap::new(),
            cooldown: None,
            cooldown_task: None,
            rate_window: None,
            picker: None,
            reaction_bar: None,
            bar_focus: Vec::new(),
            bar_focus_pending: false,
            row_focus: Default::default(),
            selectable: HashMap::new(),
            link_hover: None,
            emoji_query,
            emoji_tab: chat::EmojiCategoryId::Recent,
            emoji_hover: None,
            emoji_focus: Vec::new(),
            emoji_scroll: gpui::ScrollHandle::new(),
            emoji_cell: Default::default(),
            emoji_reveal: false,
            attach_anchor: Default::default(),
            lightbox: None,
            lightbox_close: cx.focus_handle().tab_stop(true),
            lightbox_opener: Default::default(),
            leaving_back: cx.focus_handle().tab_stop(true),
            reason_focus: (0..dialogs::REASON_COUNT)
                .map(|_| cx.focus_handle())
                .collect(),
            dialog_focus_pending: false,
            dialog_opener: Default::default(),
            preparing: HashMap::new(),
            stick_max: None,
            pinned_at: None,
            away_from: None,
            new_since: None,
            jump_shown: None,
            jump_leaving: None,
            badge_shown: None,
            sticky_shown: None,
            list_scrolled_at: None,
            list_hovered: false,
            thumb_hovered: false,
            thumb_drag: None,
            popped: HashMap::new(),
            image_note: None,
            image_note_task: None,
            support_note: None,
            support_note_task: None,
            collecting_logs: false,
            support_fields: HashMap::new(),
            support_choices: HashMap::new(),
            support_answering: Default::default(),
            support_answer_failed: Default::default(),
            outgoing: HashMap::new(),
            pending_checks: HashMap::new(),
            drop_shown: None,
            root_focus: cx.focus_handle(),
            revealed: HashSet::new(),
            draft_bytes: HashMap::new(),
            row_places: Default::default(),
            reveal_pending: None,
            flash: None,
            reply_ring_out: None,
            react_ring: None,
            react_ring_out: None,
            menu: None,
            report: None,
            report_details,
            report_sent_at: None,
            report_sent_task: None,
            leaving: None,
            friend_picker: None,
            picker_query,
            new_rotation_at: None,
            banner_at: None,
            banner_shown: None,
            pill_seen: HashMap::new(),
            resizing: None,
            first_emoji: None,
            reaction_bar_below: false,
            overlay_closed_at: None,
            overlay_closed_key: None,
            reaction_targets: HashMap::new(),
            reaction_error: None,
            reaction_error_task: None,
            shake: None,
            reply_enter: None,
            sidebar_width: width,
            row_y: HashMap::new(),
            initial: HashSet::new(),
            entering: HashMap::new(),
            row_heights: Default::default(),
            composer_h: std::rc::Rc::new(std::cell::Cell::new(85.0)),
            images: HashMap::new(),
            banners: HashMap::new(),
            list: ScrollArea::overlay(),
            stick_bottom: true,
            anchor_from_bottom: None,
            _subs: vec![sub, draft_sub, emoji_sub, picker_sub, report_sub, focus_sub],
        }
    }

    /// Drains the queue into tabs.
    fn open_pending(&mut self, cx: &mut Context<Self>) {
        let pending = PENDING.with(|p| std::mem::take(&mut *p.borrow_mut()));
        let Some(last) = pending.last().cloned() else {
            return;
        };
        let unread = crate::services::chat::unread_state();
        for entry in &pending {
            let friend = &entry.friend;
            match self
                .conversations
                .iter_mut()
                .find(|c| c.friend.id == friend.id)
            {
                None => {
                    let mut conversation = ChatConversation::new(friend.clone());
                    if entry.is_background {
                        conversation.unread_count = unread
                            .by_friend
                            .get(&friend.id)
                            .copied()
                            .unwrap_or(0)
                            .max(1);
                    }
                    self.conversations.insert(0, conversation);
                }
                Some(existing) if !entry.is_background => {
                    merge_friend(&mut existing.friend, friend);
                    existing.unread_count = 0;
                }
                Some(_) => {}
            }
        }
        // a background open keeps the active conversation
        let before = self.active.clone();
        let foreground = pending.iter().rev().find(|p| !p.is_background);
        self.active = foreground
            .map(|p| p.friend.id.clone())
            .or_else(|| self.active.clone())
            .or_else(|| Some(last.friend.id.clone()));
        self.sync_active(&before, cx);
        if !mock() {
            self.refresh_friends(cx);
        }
    }

    fn update_conversation<R>(
        &mut self,
        friend_id: &str,
        f: impl FnOnce(&mut ChatConversation) -> R,
    ) -> Option<R> {
        let c = self
            .conversations
            .iter_mut()
            .find(|c| c.friend.id == friend_id)?;
        let result = f(c);
        // a checked image message that settled (stored, rejected, gone) stops its check
        if !self.pending_checks.is_empty() {
            let settled: Vec<String> = self
                .pending_checks
                .keys()
                .filter(|nonce| {
                    c.messages
                        .iter()
                        .find(|m| &m.client_nonce == *nonce)
                        .is_some_and(|m| m.status != chat::ChatMessageStatus::Checking)
                })
                .cloned()
                .collect();
            for nonce in settled {
                self.pending_checks.remove(&nonce);
            }
        }
        Some(result)
    }

    // ---- loading ---------------------------------------------------------------

    /// Every conversation with messages, most recent first.
    fn load_conversations(&mut self, cx: &mut Context<Self>, first: bool) {
        self.list_request += 1;
        let request = self.list_request;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-conversations",
            move || {
                let mut listed = Vec::new();
                let mut cursor: Option<String> = None;
                loop {
                    let mut query = vec![("take", chat::CHAT_CONVERSATIONS_PAGE_SIZE.to_string())];
                    if let Some(cursor) = &cursor {
                        query.push(("cursor", cursor.clone()));
                    }
                    let page = api
                        .get(chat::CHAT_CONVERSATIONS_PATH, &query, Options::default())
                        .ok()
                        .and_then(|v| parse::<ChatConversationsPage>(&v))?;
                    listed.extend(page.conversations);
                    cursor = page.next_cursor;
                    if cursor.is_none() || listed.len() >= chat::CHAT_CONVERSATIONS_LIMIT {
                        break;
                    }
                }
                Some(listed)
            },
            move |listed, cx| {
                let _ = weak.update(cx, |w, cx| {
                    if let Some(listed) = listed
                        && w.list_request == request
                    {
                        let open: HashSet<String> = w
                            .conversations
                            .iter()
                            .map(|c| c.friend.id.clone())
                            .collect();
                        for conversation in &mut w.conversations {
                            if let Some(dto) = listed
                                .iter()
                                .find(|d| d.friend_id == conversation.friend.id)
                            {
                                let friend = dto.friend.to_user_friend();
                                conversation.friend.display_name = friend.display_name;
                                if friend.profile_image_url.is_some() {
                                    conversation.friend.profile_image_url =
                                        friend.profile_image_url;
                                }
                                conversation.friend.is_official |= friend.is_official;
                                conversation.last_message =
                                    Some(chat::to_conversation_last_message(dto));
                                conversation.can_send = dto.can_send && !dto.friend.is_official;
                            }
                        }
                        for dto in listed.iter().filter(|d| !open.contains(&d.friend_id)) {
                            let mut friend = dto.friend.to_user_friend();
                            friend.is_online = Some(false);
                            let mut conversation = ChatConversation::new(friend);
                            conversation.last_message =
                                Some(chat::to_conversation_last_message(dto));
                            conversation.unread_count = dto.unread_count;
                            conversation.can_send = dto.can_send && !dto.friend.is_official;
                            w.conversations.push(conversation);
                        }
                        let before = w.active.clone();
                        if w.active.is_none() {
                            w.active = listed.first().map(|d| d.friend_id.clone());
                        }
                        w.sync_active(&before, cx);
                    }
                    w.add_support_conversation();
                    if first {
                        w.refresh_friends(cx);
                        let weak = cx.entity().downgrade();
                        crate::services::chat::official_refresh(cx, move |cx| {
                            let revision = crate::services::chat::unread_state().official_revision;
                            let _ = weak.update(cx, |w, cx| {
                                w.official_revision = Some(revision);
                                w.load_official_conversation(cx);
                            });
                        });
                    }
                });
            },
        );
    }

    /// The official messages page as a conversation.
    fn load_official_conversation(&mut self, cx: &mut Context<Self>) {
        self.official_request += 1;
        let request = self.official_request;
        let api = app::api();
        let language = app::i18n().language().to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-official",
            move || {
                api.get(
                    chat::OFFICIAL_MESSAGES_PATH,
                    &[("language", language)],
                    Options::default(),
                )
                .ok()
                .and_then(|v| chat::parse_official_messages_page(&v))
            },
            move |page, cx| {
                let Some(page) = page else { return };
                let _ = weak.update(cx, |w, cx| {
                    if w.official_request != request {
                        return;
                    }
                    chat::apply_official_page(&mut w.conversations, &page);
                    let before = w.active.clone();
                    if !page.messages.is_empty() {
                        if w.active.is_none() {
                            w.active = Some(page.sender.id.clone());
                        }
                    } else if w.active.as_deref() == Some(page.sender.id.as_str()) {
                        w.active = None;
                    }
                    w.sync_active(&before, cx);
                });
            },
        );
    }

    /// Presence and games of the open conversations.
    pub(super) fn refresh_friends(&mut self, cx: &mut Context<Self>) {
        if mock() {
            return;
        }
        self.friends_request += 1;
        let request = self.friends_request;
        let api = app::api();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-friends",
            move || {
                let mut friends: Vec<UserFriend> = Vec::new();
                let mut seen = HashSet::new();
                let mut skip = 0u32;
                loop {
                    let page = api
                        .get(
                            chat::PROFILE_FRIENDS_PATH,
                            &[
                                ("take", chat::PROFILE_FRIENDS_PAGE_SIZE.to_string()),
                                ("skip", skip.to_string()),
                            ],
                            Options::default(),
                        )
                        .ok()
                        .and_then(|v| parse::<ProfileFriends>(&v))?;
                    let total = page.total_friends.max(0) as u32;
                    for friend in page.friends {
                        if seen.insert(friend.id.clone()) {
                            friends.push(friend);
                        }
                    }
                    skip += chat::PROFILE_FRIENDS_PAGE_SIZE;
                    if skip >= total {
                        break;
                    }
                }
                Some(friends)
            },
            move |friends, cx| {
                let Some(friends) = friends else { return };
                let _ = weak.update(cx, |w, cx| {
                    if w.friends_request != request {
                        return;
                    }
                    for conversation in &mut w.conversations {
                        if let Some(friend) =
                            friends.iter().find(|f| f.id == conversation.friend.id)
                        {
                            merge_friend(&mut conversation.friend, friend);
                        }
                    }
                    w.friends = friends;
                    cx.notify();
                });
            },
        );
    }

    /// The newest page (replace: start over from it).
    pub(super) fn load_latest(&mut self, friend_id: &str, replace: bool, cx: &mut Context<Self>) {
        if mock() {
            self.update_conversation(friend_id, |c| c.load_state = ChatLoadState::Loaded);
            cx.notify();
            return;
        }
        self.update_conversation(friend_id, |c| {
            if c.load_state != ChatLoadState::Loaded {
                c.load_state = ChatLoadState::Loading;
            }
        });
        let id = friend_id.to_string();
        let started = now_ms();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-latest",
            {
                let (id, api, language) =
                    (id.clone(), app::api(), app::i18n().language().to_string());
                move || {
                    fetch_page(
                        &api,
                        &language,
                        &id,
                        None,
                        None,
                        chat::CHAT_MESSAGES_PAGE_SIZE,
                    )
                }
            },
            move |page, cx| {
                let _ = weak.update(cx, |w, cx| {
                    let mut page = match page {
                        Ok(page) => page,
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load chat messages: {error}");
                            w.update_conversation(&id, |c| {
                                if c.load_state != ChatLoadState::Loaded {
                                    c.load_state = ChatLoadState::Error;
                                }
                            });
                            cx.notify();
                            return;
                        }
                    };
                    w.apply_hidden(&id, started, &mut page);
                    let messages: Vec<ChatMessage> =
                        page.messages.iter().map(|m| chat::to_chat_message(m, &id, true)).collect();
                    let pending: Vec<ChatMessage> = page
                        .pending_messages
                        .iter()
                        .map(|dto| {
                            let mut message = chat::to_pending_chat_message(dto);
                            if let Some(target) = messages.iter().find(|m| m.seq == dto.reply_to_seq) {
                                message.reply_to = chat::create_reply(target);
                            }
                            message
                        })
                        .collect();
                    w.update_conversation(&id, |c| {
                        let first_load = c.load_state != ChatLoadState::Loaded;
                        if replace {
                            c.messages.retain(|m| m.seq.is_none());
                        }
                        chat::merge_chat_messages(&mut c.messages, messages);
                        chat::merge_pending_messages(&mut c.messages, pending);
                        c.can_send = page.can_send && !c.friend.is_official;
                        if first_load || replace {
                            c.has_more_before = page.has_more;
                        }
                        if replace {
                            c.gap_after_seq = None;
                        }
                        c.load_state = ChatLoadState::Loaded;
                    });
                    if w.active.as_deref() == Some(id.as_str()) {
                        w.initial = w.active_conversation().map(|c| c.messages.iter().map(|m| m.id.clone()).collect()).unwrap_or_default();
                        w.stick_bottom = true;
                    }
                    cx.notify();
                    w.schedule_mark_read(cx);
                });
            },
        );
    }

    /// What was missed after `after_seq` (or start over).
    fn load_newer_than(&mut self, friend_id: &str, after_seq: i64, cx: &mut Context<Self>) {
        if !self.newer_loads.insert(friend_id.to_string()) || mock() {
            return;
        }
        let id = friend_id.to_string();
        let started = now_ms();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-newer",
            {
                let (id, api, language) =
                    (id.clone(), app::api(), app::i18n().language().to_string());
                move || {
                    fetch_page(
                        &api,
                        &language,
                        &id,
                        None,
                        Some(after_seq),
                        chat::CHAT_MESSAGES_MAX_PAGE_SIZE,
                    )
                }
            },
            move |page, cx| {
                let _ = weak.update(cx, |w, cx| {
                    w.newer_loads.remove(&id);
                    let Ok(mut page) = page else { return };
                    if page.has_more {
                        w.load_latest(&id, true, cx);
                        return;
                    }
                    w.apply_hidden(&id, started, &mut page);
                    let messages: Vec<ChatMessage> = page
                        .messages
                        .iter()
                        .map(|m| chat::to_chat_message(m, &id, true))
                        .collect();
                    w.update_conversation(&id, |c| {
                        c.can_send = page.can_send && !c.friend.is_official;
                        if c.gap_after_seq.is_some_and(|gap| gap >= after_seq) {
                            c.gap_after_seq = None;
                        }
                        chat::merge_chat_messages(&mut c.messages, messages);
                    });
                    cx.notify();
                    w.schedule_mark_read(cx);
                });
            },
        );
    }

    /// The page before the oldest loaded message.
    fn load_older(&mut self, cx: &mut Context<Self>) {
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let Some(oldest) = self
            .update_conversation(&friend_id, |c| {
                if c.is_loading_older || !c.has_more_before || mock() {
                    return None;
                }
                let oldest = c.messages.iter().find_map(|m| m.seq)?;
                c.is_loading_older = true;
                Some(oldest)
            })
            .flatten()
        else {
            return;
        };
        let id = friend_id.clone();
        let started = now_ms();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-older",
            {
                let (id, api, language) =
                    (id.clone(), app::api(), app::i18n().language().to_string());
                move || {
                    fetch_page(
                        &api,
                        &language,
                        &id,
                        Some(oldest),
                        None,
                        chat::CHAT_MESSAGES_PAGE_SIZE,
                    )
                }
            },
            move |page, cx| {
                let _ = weak.update(cx, |w, cx| {
                    match page {
                        Ok(mut page) => {
                            w.apply_hidden(&id, started, &mut page);
                            w.update_conversation(&id, |c| {
                                c.is_loading_older = false;
                                // history replaced meanwhile: this page would leave a hole
                                if c.messages.iter().find_map(|m| m.seq) != Some(oldest) {
                                    return;
                                }
                                c.has_more_before = page.has_more;
                                let older = page
                                    .messages
                                    .iter()
                                    .map(|m| chat::to_chat_message(m, &id, true))
                                    .collect();
                                chat::merge_chat_messages(&mut c.messages, older);
                            });
                            // the older page goes above what's shown: keep the view put
                            w.anchor_from_bottom =
                                Some(w.list.max() - w.list.offset(Instant::now()));
                        }
                        Err(_) => {
                            w.update_conversation(&id, |c| c.is_loading_older = false);
                        }
                    }
                    cx.notify();
                });
            },
        );
    }

    /// Marks messages hidden after the fetch started as hidden.
    fn apply_hidden(&self, friend_id: &str, started: i64, page: &mut ChatMessagesPage) {
        for message in &mut page.messages {
            let key = format!("{friend_id}:{}", message.seq);
            if self.hidden_at.get(&key).copied().unwrap_or(0) > started {
                message.hidden = true;
            }
        }
    }

    /// Reloads a conversation after a chat resync (a reconnect).
    fn resync_conversation(&mut self, friend_id: &str, cx: &mut Context<Self>) {
        if friend_id == chat::OFFICIAL_CHAT_FRIEND_ID || chat::is_support_friend_id(friend_id) {
            self.load_latest(friend_id, true, cx);
            return;
        }
        let Some((loaded, latest, gap, checking)) = self.update_conversation(friend_id, |c| {
            (
                c.load_state == ChatLoadState::Loaded,
                chat::get_latest_seq(&c.messages),
                c.gap_after_seq,
                c.messages
                    .iter()
                    .any(|m| m.status == ChatMessageStatus::Checking),
            )
        }) else {
            return;
        };
        if !loaded || latest == 0 {
            self.load_latest(friend_id, false, cx);
            return;
        }
        self.load_newer_than(friend_id, gap.unwrap_or(latest), cx);
        if checking {
            self.load_latest(friend_id, false, cx);
        }
    }

    fn active_conversation(&self) -> Option<&ChatConversation> {
        let id = self.active.as_ref()?;
        self.conversations.iter().find(|c| &c.friend.id == id)
    }

    // ---- selection --------------------------------------------------------------

    /// Selects a conversation.
    pub(super) fn select(&mut self, friend_id: &str, cx: &mut Context<Self>) {
        self.active = Some(friend_id.to_string());
        chat::drop_abandoned_conversations(
            &mut self.conversations,
            Some(friend_id),
            &HashSet::new(),
        );
        if let Some(c) = self
            .conversations
            .iter_mut()
            .find(|c| c.friend.id == friend_id)
        {
            c.unread_count = 0;
        }
        self.on_active_changed(cx);
    }

    fn sync_active(&mut self, before: &Option<String>, cx: &mut Context<Self>) {
        if self.active != *before {
            self.on_active_changed(cx);
        } else {
            self.on_active_kept(cx);
        }
    }

    fn on_active_kept(&mut self, cx: &mut Context<Self>) {
        self.publish_focus();
        cx.notify();
        self.schedule_mark_read(cx);
    }

    /// A new conversation is shown: its history loads once, the list starts at
    /// the bottom and its messages render without the entrance.
    fn on_active_changed(&mut self, cx: &mut Context<Self>) {
        self.selectable.clear();
        let active = self.active.clone();
        let idle = self
            .active_conversation()
            .map(|c| c.load_state == ChatLoadState::Idle);
        self.initial = self
            .active_conversation()
            .map(|c| c.messages.iter().map(|m| m.id.clone()).collect())
            .unwrap_or_default();
        self.entering.clear();
        self.lightbox = None;
        self.away_from = None;
        self.new_since = None;
        self.jump_leaving = None;
        self.row_places.borrow_mut().clear();
        self.reveal_pending = None;
        self.flash = None;
        self.list.reset();
        self.load_draft(cx);
        self.picker = None;
        self.reaction_bar = None;
        self.stick_bottom = true;
        self.publish_focus();
        if let (Some(id), Some(true)) = (&active, idle) {
            self.load_latest(id, false, cx);
        }
        cx.notify();
        self.schedule_mark_read(cx);
    }

    // ---- mark read ---------------------------------------------------------------

    /// The active conversation is read once it is loaded and the window is
    /// focused (500ms debounce; only a saved read is remembered).
    fn schedule_mark_read(&mut self, cx: &mut Context<Self>) {
        if !self.focused || !self.shown || mock() {
            return;
        }
        let Some(id) = self.active.clone() else {
            return;
        };
        let Some(c) = self.conversations.iter_mut().find(|c| c.friend.id == id) else {
            return;
        };
        if c.load_state != ChatLoadState::Loaded {
            return;
        }
        c.unread_count = 0;
        let read_seq = c
            .gap_after_seq
            .unwrap_or_else(|| chat::get_latest_seq(&c.messages));
        if read_seq == 0 || self.last_marked_seq.get(&id).copied().unwrap_or(0) >= read_seq {
            return;
        }
        self.mark_read_task = Some(cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::MARK_READ_DEBOUNCE_MS))
                .await;
            let _ = cx.update(|cx| {
                let id2 = id.clone();
                let weak = w.clone();
                crate::services::chat::mark_read(&id, read_seq, cx, move |ok, cx| {
                    if ok {
                        let _ = weak.update(cx, |w, _| {
                            let marked = w.last_marked_seq.get(&id2).copied().unwrap_or(0);
                            w.last_marked_seq.insert(id2.clone(), marked.max(read_seq));
                        });
                    }
                });
            });
        }));
    }

    // ---- realtime ----------------------------------------------------------------

    fn on_message(&mut self, friend_id: &str, dto: ChatMessageDto, cx: &mut Context<Self>) {
        let Some((incoming, is_known, gap)) = self.update_conversation(friend_id, |c| {
            let incoming = chat::to_chat_message(&dto, friend_id, false);
            let is_known = c
                .messages
                .iter()
                .any(|m| m.client_nonce == incoming.client_nonce && m.seq.is_some());
            let gap = if c.load_state == ChatLoadState::Loaded {
                chat::find_gap_after(&c.messages, c.gap_after_seq, dto.seq)
            } else {
                None
            };
            (incoming, is_known, gap)
        }) else {
            return;
        };
        if let Some(gap) = gap {
            self.load_newer_than(friend_id, gap, cx);
        }
        let visible = is_conversation_visible(friend_id);
        let new_from_friend = !incoming.from_me && !is_known;
        if new_from_friend {
            self.stop_typing(friend_id, cx);
        }
        if !is_known && self.active.as_deref() == Some(friend_id) {
            self.entering.insert(incoming.id.clone(), Instant::now());
        }
        self.update_conversation(friend_id, |c| {
            if c.gap_after_seq.is_none() {
                c.gap_after_seq = gap;
            }
            chat::merge_chat_messages(&mut c.messages, vec![incoming]);
            if new_from_friend && !visible {
                c.unread_count += 1;
            }
        });
        cx.notify();
        self.schedule_mark_read(cx);
    }

    /// A friend is typing: the dots for 5s (TYPING_INDICATOR_TIMEOUT_MS).
    fn on_typing(&mut self, friend_id: &str, cx: &mut Context<Self>) {
        if self
            .update_conversation(friend_id, |c| c.is_typing = true)
            .is_none()
        {
            return;
        }
        let id = friend_id.to_string();
        let task = cx.spawn(async move |w, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(chat::TYPING_INDICATOR_TIMEOUT_MS))
                .await;
            let _ = w.update(cx, |w, cx| w.stop_typing(&id, cx));
        });
        self.typing_timers.insert(friend_id.to_string(), task);
        cx.notify();
    }

    fn stop_typing(&mut self, friend_id: &str, cx: &mut Context<Self>) {
        self.typing_timers.remove(friend_id);
        if self
            .update_conversation(friend_id, |c| std::mem::replace(&mut c.is_typing, false))
            .unwrap_or(false)
        {
            cx.notify();
        }
    }

    fn on_visibility(&mut self, friend_id: &str, seq: i64, hidden: bool, cx: &mut Context<Self>) {
        let key = format!("{friend_id}:{seq}");
        if hidden {
            self.hidden_at.insert(key, now_ms());
            self.update_conversation(friend_id, |c| {
                if c.reply_to_seq == Some(seq) {
                    c.reply_to_seq = None;
                }
                chat::set_message_visibility(&mut c.messages, seq, None);
                if let Some(last) = &mut c.last_message
                    && last.seq == seq
                {
                    last.text.clear();
                    last.is_hidden = true;
                }
            });
            cx.notify();
            return;
        }
        self.hidden_at.remove(&key);
        // the event carries no text: fetch it back
        let id = friend_id.to_string();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "chat-restored",
            {
                let (id, api, language) =
                    (id.clone(), app::api(), app::i18n().language().to_string());
                move || fetch_page(&api, &language, &id, None, Some(seq - 1), 1)
            },
            move |page, cx| {
                let Ok(page) = page else { return };
                let Some(restored) = page.messages.iter().find(|m| m.seq == seq).cloned() else {
                    return;
                };
                if restored.hidden {
                    return;
                }
                let _ = weak.update(cx, |w, cx| {
                    w.update_conversation(&id, |c| {
                        chat::set_message_visibility(&mut c.messages, seq, Some(&restored.body));
                        chat::merge_chat_messages(
                            &mut c.messages,
                            vec![chat::to_chat_message(&restored, &id, true)],
                        );
                    });
                    cx.notify();
                });
            },
        );
    }

    fn on_unread_changed(&mut self, state: &ChatUnreadState, cx: &mut Context<Self>) {
        let visible_id = (self.focused && self.shown)
            .then(|| self.active.clone())
            .flatten();
        for conversation in &mut self.conversations {
            if Some(&conversation.friend.id) == visible_id.as_ref() {
                continue;
            }
            conversation.unread_count = state
                .by_friend
                .get(&conversation.friend.id)
                .copied()
                .unwrap_or(0);
        }
        let reload_official = match self.official_revision {
            Some(revision) if revision != state.official_revision => {
                self.official_revision = Some(state.official_revision);
                true
            }
            _ => false,
        };
        if reload_official {
            self.load_official_conversation(cx);
        }
        cx.notify();
    }

    // ---- mock (dev only) -------------------------------------------------------

    /// Fake conversations covering every state (dev only, no API).
    fn load_mock(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let iso = |ms: i64| {
            chrono::DateTime::from_timestamp_millis(ms)
                .unwrap_or_default()
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        };
        let friend = |id: &str, name: &str, online: bool, game: Option<&str>| UserFriend {
            id: id.into(),
            display_name: name.into(),
            is_online: Some(online),
            current_game: game.map(|title| chat::FriendGame {
                object_id: "1091500".into(),
                shop: "steam".into(),
                title: title.into(),
                icon_url: None,
                ..Default::default()
            }),
            ..Default::default()
        };
        let dto = |friend_id: &str, seq: i64, mine: bool, body: &str, created_at: String| {
            ChatMessageDto {
                seq,
                sender_id: if mine { "me".into() } else { friend_id.into() },
                body: body.into(),
                hidden: false,
                client_nonce: format!("mock-{friend_id}-{seq}"),
                created_at,
                reply_to_seq: None,
                reply_to: None,
                reactions: None,
                attachments: None,
                ..Default::default()
            }
        };
        // Ana and Carla have profile banners (the header's picture and shade)
        let banner = |app: u32| {
            Some(format!(
                "https://shared.steamstatic.com/store_item_assets/steam/apps/{app}/library_hero.jpg"
            ))
        };
        // HYDRA_DEV_MOCK_BANNER=<url>: Ana's banner (an animated one plays)
        let ana = UserFriend {
            background_image_url: std::env::var("HYDRA_DEV_MOCK_BANNER")
                .ok()
                .or_else(|| banner(1091500)),
            ..friend("MOCKANA1", "Ana", true, Some("Cyberpunk 2077"))
        };
        let bruno = friend("MOCKBRU2", "Bruno", false, None);
        let carla = UserFriend {
            background_image_url: banner(292030),
            ..friend("MOCKCAR3", "Carla", true, None)
        };
        let mut messages = vec![
            dto(
                &ana.id,
                1,
                false,
                "Hey! Are you playing tonight?",
                iso(now - 2 * DAY_MS),
            ),
            dto(
                &ana.id,
                2,
                true,
                "Yes, after dinner 🎮",
                iso(now - 2 * DAY_MS + 60_000),
            ),
            dto(
                &ana.id,
                3,
                false,
                "Check this out: https://hydralauncher.gg/ (the new site)",
                iso(now - DAY_MS),
            ),
            dto(&ana.id, 4, false, "😂😂", iso(now - DAY_MS + 30_000)),
            dto(
                &ana.id,
                5,
                true,
                "That's great.\nSecond line, and a longer message that should wrap inside the bubble once it reaches the width limit of three quarters of the row.",
                iso(now - 3_600_000),
            ),
            dto(
                &ana.id,
                6,
                false,
                "This one was removed",
                iso(now - 3_000_000),
            ),
            dto(
                &ana.id,
                7,
                false,
                "Replying to your message",
                iso(now - 600_000),
            ),
        ];
        messages[5].hidden = true;
        messages[5].body.clear();
        let art = |file: &str, id: &str, w: u32, h: u32, spoiler: bool| chat::ChatAttachmentDto {
            id: id.into(),
            content_type: "image/jpeg".into(),
            width: Some(w),
            height: Some(h),
            spoiler,
            url: Some(format!(
                "https://shared.steamstatic.com/store_item_assets/steam/apps/1091500/{file}"
            )),
        };
        let mut one = dto(&ana.id, 8, false, "", iso(now - 500_000));
        one.attachments = Some(vec![art("header.jpg", "MOCKIMG1", 460, 215, false)]);
        let mut three = dto(&ana.id, 9, true, "Three of them", iso(now - 450_000));
        three.attachments = Some(vec![
            art("header.jpg", "MOCKIMG2", 460, 215, false),
            art("library_600x900_2x.jpg", "MOCKIMG3", 600, 900, true),
            art("capsule_616x353.jpg", "MOCKIMG4", 616, 353, false),
        ]);
        let mut removed = dto(&ana.id, 10, false, "", iso(now - 400_000));
        removed.hidden = true;
        removed.attachments = Some(vec![
            chat::ChatAttachmentDto {
                url: None,
                ..art("header.jpg", "MOCKIMG5", 460, 215, false)
            },
            chat::ChatAttachmentDto {
                url: None,
                ..art("header.jpg", "MOCKIMG6", 460, 215, false)
            },
        ]);
        messages.insert(6, one);
        messages.insert(7, three);
        messages.insert(8, removed);
        // the reply below keeps its index
        messages.swap(6, 9);
        messages.swap(7, 9);
        messages.swap(8, 9);
        messages[6].reply_to_seq = Some(5);
        messages[6].reply_to = Some(chat::ChatReplyDto {
            sender_id: "me".into(),
            body: "That's great. Second line…".into(),
            hidden: false,
            attachment_count: None,
        });
        messages[1].reactions = Some(vec![
            chat::ChatReactionDto {
                user_id: ana.id.clone(),
                emoji: "🔥".into(),
                updated_at: iso(now - DAY_MS),
            },
            chat::ChatReactionDto {
                user_id: "me".into(),
                emoji: "🔥".into(),
                updated_at: iso(now - DAY_MS),
            },
        ]);
        messages[4].reactions = Some(vec![chat::ChatReactionDto {
            user_id: ana.id.clone(),
            emoji: "❤️".into(),
            updated_at: iso(now - 3_000_000),
        }]);
        let mut ana_c = ChatConversation::new(ana.clone());
        ana_c.messages = messages
            .iter()
            .map(|m| chat::to_chat_message(m, &ana.id, true))
            .collect();
        let mut failed = chat::create_pending_message(
            "This failed to send",
            "mock-failed",
            Some(iso(now - 120_000)),
            None,
            Vec::new(),
        );
        failed.status = ChatMessageStatus::Failed;
        failed.from_history = true;
        ana_c.messages.push(failed);
        // an image message that failed (Retry / Remove under it)
        let mut failed_image = chat::create_pending_message(
            "",
            "mock-failed-image",
            Some(iso(now - 60_000)),
            None,
            vec![chat::ChatAttachment {
                id: "MOCKIMG7".into(),
                content_type: "image/jpeg".into(),
                width: Some(460),
                height: Some(215),
                spoiler: false,
                url: None,
                local_url: Some(
                    "https://shared.steamstatic.com/store_item_assets/steam/apps/1091500/header.jpg"
                        .into(),
                ),
            }],
        );
        failed_image.status = ChatMessageStatus::Failed;
        failed_image.from_history = true;
        ana_c.messages.push(failed_image);
        ana_c.load_state = ChatLoadState::Loaded;
        let mut bruno_c = ChatConversation::new(bruno.clone());
        bruno_c.last_message = Some(chat::ChatConversationLastMessage {
            seq: 10,
            from_me: true,
            text: "See you tomorrow".into(),
            created_at: iso(now - 5 * DAY_MS),
            is_hidden: false,
            attachment_count: 0,
        });
        bruno_c.can_send = false;
        // a short history (it sits at the bottom of the list)
        bruno_c.messages = [
            (8, false, "Good game today"),
            (9, false, "Same time tomorrow?"),
            (10, true, "See you tomorrow"),
        ]
        .into_iter()
        .map(|(seq, mine, body)| {
            let at = iso(now - 5 * DAY_MS - (10 - seq) * 60_000);
            chat::to_chat_message(&dto(&bruno.id, seq, mine, body, at), &bruno.id, true)
        })
        .collect();
        bruno_c.load_state = ChatLoadState::Loaded;
        let mut carla_c = ChatConversation::new(carla.clone());
        carla_c.last_message = Some(chat::ChatConversationLastMessage {
            seq: 3,
            from_me: false,
            text: "Did you see the update?".into(),
            created_at: iso(now - 300_000),
            is_hidden: false,
            attachment_count: 0,
        });
        carla_c.unread_count = 2;
        carla_c.is_typing = true;
        // the official account, with no messages yet (its seal, the empty
        // state)
        let hydra = UserFriend {
            id: "MOCKHYD0".into(),
            display_name: "Hydra".into(),
            is_official: true,
            ..Default::default()
        };
        let hydra_c = ChatConversation::new(hydra.clone());
        // support: the user, two of Ana's replies, and with
        // HYDRA_DEV_SUPPORT_SOLVED=1 the rating survey of a solved conversation
        let solved = std::env::var_os("HYDRA_DEV_SUPPORT_SOLVED").is_some();
        crate::services::support::mock(solved);
        let support = crate::services::support::friend();
        let team = |seq: i64, body: &str, at: i64| ChatMessageDto {
            sender_name: Some("Ana".into()),
            ..dto(&support.id, seq, false, body, iso(at))
        };
        let mut support_messages = vec![
            dto(
                &support.id,
                1,
                true,
                "Hi! My download stops at 99% and then says extraction failed.",
                iso(now - 900_000),
            ),
            team(
                2,
                "Hi! Sorry about that. Which file format was the download, and how much free space is on that drive?",
                now - 780_000,
            ),
            team(
                3,
                "If you can, send a screenshot of the error too.",
                now - 770_000,
            ),
            dto(
                &support.id,
                4,
                true,
                "It's a .rar, about 40 GB free.",
                iso(now - 600_000),
            ),
        ];
        // HYDRA_DEV_SUPPORT_RICH=1: the team's formatted text, files, a reply
        // and every card Chatwoot can send
        if std::env::var_os("HYDRA_DEV_SUPPORT_RICH").is_some() {
            let card =
                |seq: i64, kind: chat::ChatMessageKind, body: &str, at: i64| ChatMessageDto {
                    kind,
                    ..team(seq, body, at)
                };
            let option = |title: &str| chat::ChatOption {
                title: title.into(),
                value: title.to_lowercase(),
            };
            let (body, runs) = chat::render_markdown(
                "Thanks! Try this:\n\n1. **Pause** the download\n2. Free some space on `D:`\n\nMore in [the guide](https://hydralauncher.gg).",
            );
            support_messages.push(ChatMessageDto {
                rich: Some(runs),
                ..team(5, &body, now - 540_000)
            });
            support_messages.push(ChatMessageDto {
                reply_to_seq: Some(5),
                files: Some(vec![chat::ChatFile {
                    id: "MOCKFILE1".into(),
                    name: "hydra-logs.zip".into(),
                    content_type: "application/zip".into(),
                    size: Some(184_320),
                    url: Some("https://hydralauncher.gg".into()),
                }]),
                ..dto(
                    &support.id,
                    6,
                    true,
                    "Still failing, here are my logs.",
                    iso(now - 480_000),
                )
            });
            support_messages.push(ChatMessageDto {
                files: Some(vec![chat::ChatFile {
                    id: "MOCKFILE2".into(),
                    name: "extraction-fix.mp4".into(),
                    content_type: "video/mp4".into(),
                    size: Some(8_400_000),
                    url: Some("https://hydralauncher.gg".into()),
                }]),
                ..team(7, "", now - 420_000)
            });
            support_messages.push(card(
                8,
                chat::ChatMessageKind::Options(chat::ChatOptions {
                    items: vec![option("Yes, it works"), option("No, still failing")],
                    selected: None,
                }),
                "Did the video help?",
                now - 400_000,
            ));
            support_messages.push(card(
                9,
                chat::ChatMessageKind::Articles(vec![
                    chat::ChatArticle {
                        title: "Downloads stop at 99%".into(),
                        description: "What extraction errors mean and how to fix them.".into(),
                        link: "https://hydralauncher.gg".into(),
                    },
                    chat::ChatArticle {
                        title: "Free space Hydra needs".into(),
                        description: "Room for the download and the extracted game.".into(),
                        link: "https://hydralauncher.gg".into(),
                    },
                ]),
                "These might help:",
                now - 380_000,
            ));
            support_messages.push(card(
                10,
                chat::ChatMessageKind::Cards(vec![chat::ChatCard {
                    media_url: Some(
                        "https://shared.steamstatic.com/store_item_assets/steam/apps/1091500/header.jpg"
                            .into(),
                    ),
                    title: "Repair the download".into(),
                    description: "Checks every file and fetches only the broken ones.".into(),
                    actions: vec![
                        chat::ChatCardAction {
                            text: "Read how".into(),
                            link: Some("https://hydralauncher.gg".into()),
                        },
                        chat::ChatCardAction {
                            text: "Talk to someone".into(),
                            link: None,
                        },
                    ],
                }]),
                "",
                now - 360_000,
            ));
            support_messages.push(card(
                11,
                chat::ChatMessageKind::Form(chat::ChatForm {
                    fields: vec![
                        chat::ChatFormField {
                            name: "game".into(),
                            label: "Game".into(),
                            placeholder: "Which game?".into(),
                            required: true,
                            ..Default::default()
                        },
                        chat::ChatFormField {
                            name: "system".into(),
                            label: "System".into(),
                            kind: chat::ChatFormFieldKind::Select(vec![
                                option("Windows"),
                                option("Linux"),
                            ]),
                            required: true,
                            ..Default::default()
                        },
                        chat::ChatFormField {
                            name: "details".into(),
                            label: "Anything else?".into(),
                            kind: chat::ChatFormFieldKind::TextArea,
                            ..Default::default()
                        },
                    ],
                    button_label: None,
                    submitted: None,
                }),
                "Tell us a bit more:",
                now - 300_000,
            ));
            support_messages.push(card(
                12,
                chat::ChatMessageKind::EmailAsk(None),
                "Where can we reach you if you go offline?",
                now - 240_000,
            ));
        }
        if solved {
            support_messages.push(ChatMessageDto {
                kind: chat::ChatMessageKind::Rating(chat::ChatRating::default()),
                ..dto(
                    &support.id,
                    support_messages.len() as i64 + 1,
                    false,
                    "Rate the conversation",
                    iso(now - 60_000),
                )
            });
        }
        let mut support_c = ChatConversation::new(support.clone());
        support_c.messages = support_messages
            .iter()
            .map(|m| chat::to_chat_message(m, &support.id, true))
            .collect();
        support_c.load_state = ChatLoadState::Loaded;
        self.conversations = vec![ana_c, bruno_c, carla_c, hydra_c, support_c];
        self.friends = vec![ana.clone(), bruno, carla, hydra];
        // HYDRA_DEV_CHAT_WINDOW=support: the support conversation first
        self.active = Some(
            if std::env::var("HYDRA_DEV_CHAT_WINDOW").is_ok_and(|v| v == "support") {
                support.id.clone()
            } else {
                ana.id.clone()
            },
        );
        self.on_active_changed(cx);
    }
}

/// Merges a newer copy of the friend: the newer copy wins, but a copy
/// without presence or pictures doesn't erase them.
fn merge_friend(target: &mut UserFriend, update: &UserFriend) {
    let mut merged = update.clone();
    if merged.profile_image_url.is_none() {
        merged.profile_image_url = target.profile_image_url.clone();
    }
    if merged.background_image_url.is_none() {
        merged.background_image_url = target.background_image_url.clone();
    }
    if merged.is_online.is_none() {
        merged.is_online = target.is_online;
    }
    if merged.current_game.is_none() && update.is_online.is_none() {
        merged.current_game = target.current_game.clone();
    }
    merged.is_official = merged.is_official || target.is_official;
    *target = merged;
}

/// A chat page, or the official one in the same shape.
pub(super) fn fetch_page(
    api: &hydra_core::api::HydraApi,
    language: &str,
    friend_id: &str,
    before: Option<i64>,
    after: Option<i64>,
    take: u32,
) -> Result<ChatMessagesPage, ApiError> {
    if chat::is_support_friend_id(friend_id) {
        return crate::services::support::fetch_page(before, after, take);
    }
    if friend_id != chat::OFFICIAL_CHAT_FRIEND_ID {
        let mut query = vec![("take", take.to_string())];
        if let Some(before) = before {
            query.push(("before", before.to_string()));
        }
        if let Some(after) = after {
            query.push(("after", after.to_string()));
        }
        let value = api.get(
            &chat::chat_path(friend_id, "messages"),
            &query,
            Options::default(),
        )?;
        return parse(&value).ok_or(ApiError::Network("unexpected page".into()));
    }
    let mut query = vec![
        ("language", language.to_string()),
        (
            "limit",
            take.min(chat::OFFICIAL_MESSAGES_PAGE_MAXIMUM).to_string(),
        ),
    ];
    if let Some(before) = before {
        query.push(("beforeSeq", before.to_string()));
    }
    let value = api.get(chat::OFFICIAL_MESSAGES_PATH, &query, Options::default())?;
    let page = chat::parse_official_messages_page(&value)
        .ok_or(ApiError::Network("unexpected page".into()))?;
    Ok(chat::to_chat_messages_page(&page, after))
}

// ---- the chat service's hooks ------------------------------------------------

pub fn on_unread_changed(state: &ChatUnreadState, cx: &mut App) {
    let state = state.clone();
    with_window(cx, |w, cx| w.on_unread_changed(&state, cx));
}

pub fn on_message(friend_id: &str, message: ChatMessageDto, cx: &mut App) {
    with_window(cx, |w, cx| w.on_message(friend_id, message, cx));
}

pub fn on_typing(sender_id: &str, cx: &mut App) {
    with_window(cx, |w, cx| w.on_typing(sender_id, cx));
}

/// The sender stopped typing (support says so; friends just time out).
pub fn on_typing_stopped(sender_id: &str, cx: &mut App) {
    with_window(cx, |w, cx| w.stop_typing(sender_id, cx));
}

pub fn on_reaction(
    friend_id: &str,
    seq: i64,
    from_me: bool,
    emoji: Option<String>,
    updated_at: &str,
    cx: &mut App,
) {
    with_window(cx, |w, cx| {
        let changed = w
            .update_conversation(friend_id, |c| {
                chat::update_message_reactions(&mut c.messages, seq, |reactions| {
                    chat::apply_reaction(
                        reactions,
                        ChatReactionUpdate {
                            from_me,
                            emoji: emoji.clone(),
                            updated_at: updated_at.to_string(),
                            is_pending: false,
                        },
                    )
                })
            })
            .unwrap_or(false);
        if changed {
            cx.notify();
        }
    });
}

pub fn on_visibility(friend_id: &str, seq: i64, hidden: bool, cx: &mut App) {
    with_window(cx, |w, cx| w.on_visibility(friend_id, seq, hidden, cx));
}

/// The server rejected a message (the user's own message with images).
pub fn on_rejected(friend_id: &str, client_nonce: &str, blocked: bool, cx: &mut App) {
    with_window(cx, |w, cx| {
        let status = if blocked {
            ChatMessageStatus::Blocked
        } else {
            ChatMessageStatus::Failed
        };
        w.update_conversation(friend_id, |c| {
            chat::set_message_status(&mut c.messages, client_nonce, status)
        });
        cx.notify();
    });
}

/// A chat resync: reload what each open conversation missed, and the list.
pub fn on_resync(cx: &mut App) {
    with_window(cx, |w, cx| {
        let ids: Vec<String> = w
            .conversations
            .iter()
            .filter(|c| c.load_state != ChatLoadState::Idle)
            .map(|c| c.friend.id.clone())
            .collect();
        for id in ids {
            w.resync_conversation(&id, cx);
        }
        if !mock() {
            w.load_conversations(cx, false);
            w.last_marked_seq.clear();
            w.schedule_mark_read(cx);
        }
    });
}

/// A friend's presence changed.
pub fn on_presence(friend_id: &str, online: bool, cx: &mut App) {
    with_window(cx, |w, cx| {
        let in_conversation = w
            .update_conversation(friend_id, |c| c.friend.is_online = Some(online))
            .is_some();
        // the friend picker reads its own list
        let in_picker = match w.friends.iter_mut().find(|f| f.id == friend_id) {
            Some(friend) => {
                friend.is_online = Some(online);
                true
            }
            None => false,
        };
        if in_conversation || in_picker {
            cx.notify();
        }
    });
}

/// The friends list changed.
pub fn on_friends_updated(cx: &mut App) {
    with_window(cx, |w, cx| w.refresh_friends(cx));
}
