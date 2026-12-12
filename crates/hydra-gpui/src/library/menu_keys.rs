//! The library toolbar's Filters and sort menus from the keyboard, and the
//! focus around them:
//!
//! - The trigger is a tab stop with the focus ring; Enter / Space toggle
//!   the menu, ArrowDown opens it.
//! - Open, the menu holds the focus; opened from the keyboard, its first
//!   item is highlighted. `components::menu_keys` moves the highlight (no
//!   looping), jumps to the ends, does typeahead and picks; Tab does
//!   nothing; the pointer highlights the item under it. The highlight is
//!   the item's background, with no focus ring.
//! - Picking a sort or a view, or "Clear filters", closes the menu; the
//!   other Filters items keep it open.
//! - Escape, a pick and the scroll that closes it give the focus back to
//!   the trigger, with the ring when the keyboard did it; a press outside
//!   doesn't (the focus goes where the press puts it, the shell's own
//!   handle when nothing takes it).

use std::ops::Range;
use std::time::Instant;

use gpui::{
    Context, FocusHandle, InteractiveElement, KeyDownEvent, ScrollHandle, SharedString, Window,
};
use hydra_core::library::SortBy;

use super::{LibraryPage, Menu};
use crate::components::menu_keys::{MenuKey, MenuKeys};
use crate::data::ViewMode;

/// What a menu item does (its click and its Enter / Space).
#[derive(Clone)]
pub(super) enum MenuAction {
    Sort(SortBy),
    View(ViewMode),
    Collection(Option<String>),
    CreateCollection,
    Source(String),
    Platform(String),
    InstalledOnly,
    ClearFilters,
    /// The custom sort's "Reset custom order" (its confirmation).
    ResetOrder,
}

pub(super) struct MenuNav {
    /// The open menu's own focus.
    pub focus: FocusHandle,
    /// The triggers' (the focus goes back to them).
    pub filters_trigger: FocusHandle,
    pub sort_trigger: FocusHandle,
    pub keys: MenuKeys,
    /// The open menu's items as last drawn, in order: their text (for the
    /// typeahead) and what they do.
    pub entries: Vec<(SharedString, MenuAction)>,
    /// The entries that are off (the keys and the typeahead skip them).
    pub disabled: Vec<usize>,
    /// The Filters menu's two scrolling lists (collections, consoles) and
    /// the items they hold, so the highlight scrolls into view.
    pub collections: ScrollHandle,
    pub collections_range: Range<usize>,
    pub platforms: ScrollHandle,
    pub platforms_range: Range<usize>,
}

impl MenuNav {
    pub fn new(cx: &mut Context<LibraryPage>) -> Self {
        MenuNav {
            focus: cx.focus_handle(),
            filters_trigger: cx.focus_handle().tab_stop(true),
            sort_trigger: cx.focus_handle().tab_stop(true),
            keys: MenuKeys::default(),
            entries: Vec::new(),
            disabled: Vec::new(),
            collections: ScrollHandle::new(),
            collections_range: 0..0,
            platforms: ScrollHandle::new(),
            platforms_range: 0..0,
        }
    }

    fn trigger(&self, menu: Menu) -> &FocusHandle {
        match menu {
            Menu::Filters => &self.filters_trigger,
            Menu::Display => &self.sort_trigger,
        }
    }

    fn scroll_into_view(&self) {
        let Some(h) = self.keys.highlight else { return };
        if self.collections_range.contains(&h) {
            self.collections
                .scroll_to_item(h - self.collections_range.start);
        } else if self.platforms_range.contains(&h) {
            self.platforms
                .scroll_to_item(h - self.platforms_range.start);
        }
    }
}

/// The menu's root: the keys, and Tab / Shift+Tab kept in the menu (they
/// do nothing there).
pub(super) fn menu_root(
    el: gpui::Stateful<gpui::Div>,
    focus: &FocusHandle,
    cx: &mut Context<LibraryPage>,
) -> gpui::Stateful<gpui::Div> {
    el.track_focus(focus)
        .on_action(|_: &crate::components::focus::FocusNext, _, _| {})
        .on_action(|_: &crate::components::focus::FocusPrevious, _, _| {})
        .on_key_down(
            cx.listener(|this: &mut LibraryPage, ev: &KeyDownEvent, window, cx| {
                this.menu_key_down(ev, window, cx)
            }),
        )
}

/// A trigger's focus and its ArrowDown (Enter / Space come through its
/// click).
pub(super) fn trigger_keys(
    el: gpui::Stateful<gpui::Div>,
    menu: Menu,
    focus: &FocusHandle,
    cx: &mut Context<LibraryPage>,
) -> gpui::Stateful<gpui::Div> {
    el.track_focus(focus).on_key_down(cx.listener(
        move |this: &mut LibraryPage, ev: &KeyDownEvent, window, cx| {
            if ev.keystroke.key == "down" && this.menu != Some(menu) {
                this.toggle_menu(menu, window, cx);
                cx.stop_propagation();
            }
        },
    ))
}

impl LibraryPage {
    /// Opens `menu` (closing the other one) or closes it when it is open.
    pub(super) fn toggle_menu(&mut self, menu: Menu, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu == Some(menu) {
            self.close_menu(true, window, cx);
            return;
        }
        let now = Instant::now();
        self.menu = Some(menu);
        self.menu_closing = None;
        self.menu_motion = crate::components::menu_surface::Motion::opening(now);
        self.chevron
            .set(if menu == Menu::Display { 1.0 } else { 0.0 }, now);
        if menu == Menu::Filters {
            crate::services::collections::load(cx);
        }
        // the content takes the focus; from the keyboard, the first item
        // is highlighted (every item here is enabled)
        let nav = &mut self.menu_nav;
        nav.entries.clear();
        nav.keys
            .open(window.last_input_was_keyboard(), std::iter::once(true));
        window.focus(&nav.focus.clone(), cx);
        cx.notify();
    }

    /// Closes the open menu; `focus_trigger`: the focus goes back to its
    /// trigger (not after a press outside).
    pub(super) fn close_menu(
        &mut self,
        focus_trigger: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        // it fades out (`menu_shown`)
        self.menu_closing = Some(menu);
        self.menu_motion.close(Instant::now());
        self.chevron.set(0.0, Instant::now());
        self.menu_nav.keys.highlight = None;
        if focus_trigger {
            window.focus(&self.menu_nav.trigger(menu).clone(), cx);
        } else {
            // a press outside: the focus goes where the press puts it, or to
            // the shell's own handle when nothing takes it
            let focus = self.menu_nav.focus.clone();
            window.defer(cx, move |window, cx| {
                if focus.is_focused(window) {
                    window.blur(cx);
                }
            });
        }
        cx.notify();
    }

    /// The pointer on or off item `index`.
    pub(super) fn menu_hover(&mut self, index: usize, hovered: bool, cx: &mut Context<Self>) {
        if self.menu_nav.keys.hover(index, hovered) {
            cx.notify();
        }
    }

    /// An item's click, or Enter / Space on the highlighted one.
    pub(super) fn run_menu_action(
        &mut self,
        action: MenuAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            MenuAction::Sort(sort) => {
                self.filters.sort_by = sort;
                // the sort is kept in localStorage "library-sort-by"
                crate::app::storage_set("library-sort-by", sort.as_str());
                self.close_menu(true, window, cx);
                self.filters_changed(true, false);
            }
            MenuAction::ResetOrder => {
                if !self.can_reset_order {
                    return;
                }
                // the item closes the menu, then the confirmation opens
                self.close_menu(true, window, cx);
                self.confirm_reset_order(cx);
            }
            MenuAction::View(mode) => {
                self.close_menu(true, window, cx);
                if self.view_choice() != mode {
                    // the grid takes it with the cards (`flush_filters`)
                    self.view_pending = Some(mode);
                    crate::app::storage_set("library-view-mode", mode.as_str());
                    self.filters_changed(false, false);
                }
            }
            MenuAction::Collection(id) => self.select_collection(id, cx),
            MenuAction::CreateCollection => {
                // the menu stays open under the modal (a press in a modal's box
                // doesn't close it)
                if !crate::app::session(cx).read(cx).signed_in {
                    crate::services::auth::sign_in(cx);
                    return;
                }
                crate::services::collection_modals::create_collection_modal(None, cx);
            }
            MenuAction::Source(source) => {
                let sources = &mut self.filters.sources;
                if sources.contains(&source) {
                    sources.retain(|s| *s != source);
                } else {
                    sources.push(source);
                }
                // keep the menu order
                let order = ["hydra", "steam", "epic"];
                sources.sort_by_key(|s| order.iter().position(|o| o == s).unwrap_or(9));
                self.filters_changed(true, true);
            }
            MenuAction::Platform(platform) => {
                let platforms = &mut self.filters.platforms;
                if platforms.contains(&platform) {
                    platforms.retain(|s| *s != platform);
                } else {
                    platforms.push(platform);
                }
                self.filters_changed(true, true);
            }
            MenuAction::InstalledOnly => {
                self.filters.installed_only = !self.filters.installed_only;
                self.filters_changed(true, true);
            }
            MenuAction::ClearFilters => {
                self.filters.collection = None;
                self.filters.sources.clear();
                self.filters.platforms.clear();
                self.filters.installed_only = false;
                self.close_menu(true, window, cx);
                self.filters_changed(true, true);
            }
        }
        cx.notify();
    }

    fn menu_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_none() {
            return;
        }
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            self.close_menu(true, window, cx);
            cx.stop_propagation();
            return;
        }
        let m = &ev.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let nav = &mut self.menu_nav;
        let items: Vec<(&str, bool)> = nav
            .entries
            .iter()
            .enumerate()
            .map(|(i, (t, _))| (t.as_ref(), !nav.disabled.contains(&i)))
            .collect();
        let result = nav
            .keys
            .key(key, ev.keystroke.key_char.as_deref(), &items, false);
        match result {
            MenuKey::Pick(index) => {
                if let Some((_, action)) = self.menu_nav.entries.get(index).cloned() {
                    self.run_menu_action(action, window, cx);
                }
            }
            MenuKey::Moved => {
                self.menu_nav.scroll_into_view();
                cx.notify();
            }
            MenuKey::Handled => {}
            MenuKey::Unhandled => return,
        }
        cx.stop_propagation();
    }
}

/// The Filters menu's collection text for the typeahead (the label, then
/// the count).
pub(super) fn with_count(label: &str, count: Option<usize>) -> SharedString {
    match count {
        Some(c) => format!("{label}{c}").into(),
        None => SharedString::from(label.to_string()),
    }
}
