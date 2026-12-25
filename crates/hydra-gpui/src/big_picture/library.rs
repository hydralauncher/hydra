//! The Big Picture window's library: `hydra_bp_data`'s `LibraryStore`
//! (every game, concealed included: `download_library`) and the shown
//! library (concealed games left out), cached per load. It loads when the
//! window opens and again whenever the main window's library does.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::App;
use hydra_bp_data::library::{LibraryStore, read_library};
use hydra_core::library::LibraryGame;

#[derive(Default)]
struct State {
    store: LibraryStore,
    /// The shown library, made once per load (the sidebar reads it every
    /// frame).
    shown: Rc<Vec<LibraryGame>>,
    /// The loads started so far, and the last one that landed.
    started: u64,
    landed: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// The shown library: the games the last load returned, concealed ones left
/// out.
pub fn games() -> Rc<Vec<LibraryGame>> {
    STATE.with(|s| s.borrow().shown.clone())
}

/// The whole store (`download_library`, `generation`, `game_state`) for
/// the pages that need the concealed games too.
pub fn with_store<R>(f: impl FnOnce(&LibraryStore) -> R) -> R {
    STATE.with(|s| f(&s.borrow().store))
}

/// The number of the load that starts next.
pub fn next_load() -> u64 {
    STATE.with(|s| s.borrow().started + 1)
}

/// The load the library is from.
pub fn landed_load() -> u64 {
    STATE.with(|s| s.borrow().landed)
}

/// Reads the library on a worker, then redraws the window.
pub fn reload(_cx: &mut App) {
    let load = STATE.with(|s| {
        let mut state = s.borrow_mut();
        state.started += 1;
        state.started
    });
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "bp-library",
        move || read_library(&db, hydra_core::library_sync::auth_context(&db).as_ref()),
        move |games, cx| {
            let newest = STATE.with(|s| {
                let mut state = s.borrow_mut();
                // an older read that took longer
                if load < state.landed {
                    return false;
                }
                state.landed = load;
                state.store.set(games);
                state.shown = Rc::new(state.store.library());
                true
            });
            if !newest {
                return;
            }
            if let Some(root) = super::root() {
                root.update(cx, |root, cx| root.library_changed(cx));
            }
        },
    );
}
