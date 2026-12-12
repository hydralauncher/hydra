//! The collection order saves still out: a module store that outlives the
//! page, so the order a drop asked for shows until every queued save has
//! settled and the library has been read back, through library refreshes
//! and visits to other pages.
//!
//! Once nothing is pending, the library reloads (`shell::reload_library`);
//! the orders clear when the page has that load and the hidden games read
//! after it (`read_back`), unless another save began meanwhile.

use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Saves {
    orders: HashMap<String, Vec<String>>,
    pending: usize,
    /// Bumped by every save that begins.
    generation: u64,
    /// The reload asked for once the saves settled: its ticket and the
    /// generation it read back.
    refresh: Option<(u64, u64)>,
}

thread_local! {
    static SAVES: RefCell<Saves> = RefCell::new(Saves::default());
}

/// The order a save is writing for the collection, if one is out (or
/// settled but not read back yet).
pub fn pending_order(collection_id: &str) -> Option<Vec<String>> {
    SAVES.with(|s| s.borrow().orders.get(collection_id).cloned())
}

/// A save of the collection's order begins.
pub fn begin(collection_id: &str, order: Vec<String>) {
    SAVES.with(|s| {
        let mut s = s.borrow_mut();
        s.orders.insert(collection_id.to_string(), order);
        s.pending += 1;
        s.generation += 1;
        s.refresh = None;
    });
}

/// A save settled; the last one settling reloads the library and the
/// hidden games.
pub fn finish(cx: &mut gpui::App) {
    let settled = SAVES.with(|s| {
        let mut s = s.borrow_mut();
        s.pending = s.pending.saturating_sub(1);
        s.pending == 0 && !s.orders.is_empty()
    });
    if settled {
        let ticket = crate::shell::reload_library_ticket(cx);
        SAVES.with(|s| {
            let mut s = s.borrow_mut();
            s.refresh = Some((ticket, s.generation));
        });
    }
}

/// Clears the settled orders once the page shows the library load `shown`
/// (and the hidden games read after it): true when the orders cleared.
pub fn read_back(shown: u64) -> bool {
    SAVES.with(|s| {
        let mut s = s.borrow_mut();
        let Some((ticket, generation)) = s.refresh else {
            return false;
        };
        if shown < ticket || s.pending > 0 || generation != s.generation {
            return false;
        }
        s.refresh = None;
        let had = !s.orders.is_empty();
        s.orders.clear();
        had
    })
}
