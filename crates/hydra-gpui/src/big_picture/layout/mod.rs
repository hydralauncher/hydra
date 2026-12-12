//! The sidebar and the header (their ids and the pathname helpers are
//! `hydra_bp_nav::layout`).
//!
//! Both are parts of the root view (`impl BigPicture`), built inside the
//! root's render so their focus items register in tree order.

pub mod header;
pub mod notifications_dropdown;
pub mod power_menu;
pub mod sidebar;

/// The sidebar's Component Lab entry, off (the route itself still exists).
pub const IS_DEV: bool = false;
