//! The games whose files are being removed, by "shop:objectId" (marked
//! around the removal), shared by the game menu, the game options and the
//! Downloads page. An open game menu refreshes when it changes.

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::App;

thread_local! {
    static DELETING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// The game's files are being removed.
pub fn is_deleting(key: &str) -> bool {
    DELETING.with(|d| d.borrow().contains(key))
}

/// Marks the game's files as being removed. False when they were already
/// going.
pub fn begin(key: &str, cx: &mut App) -> bool {
    let added = DELETING.with(|d| d.borrow_mut().insert(key.to_string()));
    if added {
        super::game_menu::refresh_open(cx);
        // the Downloads page dims its row's buttons meanwhile
        cx.refresh_windows();
    }
    added
}

/// The game's files are gone (or the removal stopped).
pub fn end(key: &str, cx: &mut App) {
    if DELETING.with(|d| d.borrow_mut().remove(key)) {
        super::game_menu::refresh_open(cx);
        // the Downloads page dims its row's buttons meanwhile
        cx.refresh_windows();
    }
}
