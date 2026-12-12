//! The gallery viewer's layer (lightbox.rs) and the game page's modals
//! (options.rs, download_flow.rs, playtime.rs), each over the shared modal
//! backdrop (components/modal.rs).

use std::time::Instant;

use gpui::{AnyElement, Context, Window};

use super::GamePage;

impl GamePage {
    pub(super) fn render_overlays(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        // ---- the gallery viewer (lightbox.rs)
        if let Some(lightbox) = self.render_lightbox(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                lightbox,
            ));
        }

        if let Some(options) = self.render_options(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::MODAL,
                options,
            ));
        }
        out.extend(self.render_download_flow(now, window, cx));
        if let Some(playtime) = self.render_playtime(now, window, cx) {
            out.push(crate::overlay::window_layer(
                window,
                crate::overlay::priority::PLAYTIME,
                playtime,
            ));
        }
        out
    }
}
