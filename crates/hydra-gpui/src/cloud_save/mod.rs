//! Cloud saves v2 on the game page: the backend (page.rs), the screens'
//! state and actions (ui.rs) and their GPUI views (panel.rs: the hero
//! widget and the panel; files.rs: the file browser; modals.rs: the
//! approval; layers.rs: the modals over the window).

pub(crate) mod destinations;
pub(crate) mod emulator;
mod files;
mod layers;
mod modals;
pub mod page;
pub(crate) mod panel;
pub mod ui;

pub use layers::entity;
pub use panel::{hero_widget, panel, widget_clicked};

pub fn install(cx: &mut gpui::App) {
    ui::init();
    page::init();
    layers::install(cx);
}
