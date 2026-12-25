//! The window-level layer: modals, lightboxes, menus and toasts draw over
//! the whole window (title bar and sidebar included), wherever the view that
//! owns them sits.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, Styled, Window, anchored, deferred,
    div, point, px,
};

/// Draw order of the window-level layers (higher on top).
pub mod priority {
    /// The update callout under the title bar's update indicator, and the
    /// controller's offer under the Big Picture button: under every modal.
    pub const UPDATE_CALLOUT: usize = 8;
    /// The cloud gift notification: under the other modals.
    pub const GIFT: usize = 9;
    pub const MODAL: usize = 10;
    /// The game page's hosts, bottom to top:
    /// options (MODAL), the emulation saves' modals, playtime, the
    /// confirmations (reset achievements and the rest), repacks, download
    /// settings, Real-Debrid, the torrent step, cloud save.
    pub const EMULATION_SAVES: usize = MODAL + 1;
    pub const PLAYTIME: usize = MODAL + 2;
    pub const CONFIRM: usize = MODAL + 3;
    pub const REPACKS: usize = MODAL + 4;
    pub const DOWNLOAD_SETTINGS: usize = MODAL + 5;
    pub const REAL_DEBRID: usize = MODAL + 6;
    pub const TORRENT_STEP: usize = MODAL + 7;
    pub const CLOUD_SAVE: usize = MODAL + 8;
    /// The Hydra Cloud modal, over the modals that open it.
    pub const TOP_MODAL: usize = 19;
    pub const MENU: usize = 20;
    /// The download flying into the sidebar.
    pub const FLIGHT: usize = 25;
    /// The level-up overlay: under the toasts.
    pub const LEVEL_UP: usize = 29;
    pub const TOAST: usize = 30;
    /// The confetti and the floating reward chips: over the toasts.
    pub const CONFETTI: usize = 31;
    /// The leaderboard toasts and slam: over the app's toasts and confetti.
    pub const LEADERBOARD_TOASTS: usize = 32;
    pub const LEADERBOARD_SLAM: usize = 33;
    /// The achievement notification overlay.
    pub const NOTIFICATION: usize = 40;
}

/// `child` laid out over the whole window at window coordinates (0, 0),
/// drawn after the rest of the tree.
pub fn window_layer(window: &Window, priority: usize, child: impl IntoElement) -> AnyElement {
    let size = window.viewport_size();
    deferred(
        anchored()
            .position(point(px(0.), px(0.)))
            .child(div().w(size.width).h(size.height).child(child)),
    )
    .priority(priority)
    .into_any_element()
}

/// What sits under a modal's backdrop (or a lightbox, or any layer that
/// covers the window) gets none of its presses. `.occlude()` alone hides the
/// window under the layer from hover and from the listeners that check their
/// hitbox, but not from those that test their bounds: gpui_elements' text
/// fields do (editable_text/element.rs), so a press on the backdrop over the
/// title bar's search box focused it. Stopping every press here ends the
/// bubble phase, which runs front to back; the capture phase
/// (`on_mouse_down_out`) is untouched.
///
/// Chain it before the element's own press handlers: of one element's
/// listeners, the last added runs first, and a stopped press reaches none
/// after it. Its children's handlers run before it.
pub fn block_presses<E: InteractiveElement>(element: E) -> E {
    element
        .occlude()
        .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
}
