//! Big Picture focus and navigation logic. No UI, std only.
//!
//! # Module map
//!
//! | Module | What it holds |
//! |---|---|
//! | [`service`] | layers, regions, nodes, tree + grid movement, overrides, remembered focus, pending initial focus, recovery |
//! | [`store`] | the snapshot the UI renders from |
//! | [`history`] | the navigation history stack and the default page titles |
//! | [`helpers`] | item focus targets, row grouping, physical-keyboard focus, gamepad repeat, key mapping and input constants |
//! | [`auto_scroll`] | the scrolls that bring the focused node into view |
//! | [`layout`] | shell ids, pathname -> sidebar item / entry region / game route |
//! | [`item_actions`] | the button actions of focus items |
//! | [`screen_actions`] | the button and direction actions of screens |
//! | [`input_mode`] | gamepad and mouse mode, focus snapshots, focus recovery on input |
//! | [`modal_focus`] | the Tab order inside a modal |
//! | [`geometry`] | rects and scroll metrics, as a trait the UI implements |
//!
//! # Conventions
//!
//! * [`NavigationService`] is a plain struct. Every notification increases
//!   [`NavigationService::revision`]; methods with nothing else to return
//!   return `bool` (whether they notified), focus methods return the focus
//!   id. After a batch of calls, `take_notified()` tells whether to refresh
//!   the UI.
//! * Unregistering is an `unregister_*` method; errors are [`NavError`];
//!   dev warnings queue up in `take_warnings()`.
//! * Geometry is asked from a [`Geometry`] implementation: only
//!   `move_focus` (grid regions) and [`auto_scroll`] need it.
//! * Action handlers are a generic `H`; the action services return which
//!   handler to run and the caller runs it.
//! * Ids are non-empty strings.
//!
//! # Usage sketch
//!
//! ```
//! use hydra_bp_nav::*;
//!
//! let mut nav = NavigationService::new();
//!
//! // Regions and nodes, as the focus groups / focus items mount.
//! nav.register_region(RegionRegistration::new("shell", FocusOrientation::Horizontal))?;
//! let mut sidebar = RegionRegistration::new("sidebar", FocusOrientation::Vertical);
//! sidebar.parent_region_id = Some("shell".into());
//! nav.register_region(sidebar)?;
//! let mut grid = RegionRegistration::new("grid", FocusOrientation::Grid);
//! grid.parent_region_id = Some("shell".into());
//! nav.register_region(grid)?;
//!
//! nav.register_navigation_node(NodeRegistration::new("home", "sidebar"))?;
//! nav.register_navigation_node(NodeRegistration::new("card-1", "grid"))?;
//! nav.register_navigation_node(NodeRegistration::new("card-2", "grid"))?;
//! assert_eq!(nav.current_focus_id(), Some("home")); // first node takes focus
//!
//! // Rects come from the UI (here a table; normally your element bounds).
//! let geometry = MapGeometry::new()
//!     .with_node("card-1", Rect::new(300.0, 0.0, 200.0, 300.0))
//!     .with_node("card-2", Rect::new(520.0, 0.0, 200.0, 300.0));
//!
//! assert_eq!(nav.move_focus(FocusDirection::Right, &geometry).as_deref(), Some("card-1"));
//! assert_eq!(nav.move_focus(FocusDirection::Right, &geometry).as_deref(), Some("card-2"));
//!
//! // A modal: push a layer, focus its initial node, pop it again.
//! nav.register_layer(LayerRegistration::new("modal"))?;
//! nav.focus_initial_in_layer("modal", None, None);
//! let mut body = RegionRegistration::new("modal-body", FocusOrientation::Vertical);
//! body.layer_id = Some("modal".into());
//! nav.register_region(body)?;
//! let mut ok = NodeRegistration::new("ok", "modal-body");
//! ok.layer_id = Some("modal".into());
//! nav.register_navigation_node(ok)?;
//! assert_eq!(nav.current_focus_id(), Some("ok"));
//!
//! nav.unregister_navigation_node("ok");
//! nav.unregister_region("modal-body");
//! nav.unregister_layer("modal");
//! assert_eq!(nav.current_focus_id(), Some("card-2")); // opener restored
//!
//! // One refresh for the whole batch.
//! if nav.take_notified() {
//!     let snapshot = NavigationStoreSnapshot::from_service(&nav);
//!     assert!(snapshot.is_focused("card-2"));
//! }
//! # Ok::<(), NavError>(())
//! ```

pub mod auto_scroll;
pub mod geometry;
pub mod helpers;
pub mod history;
pub mod input_mode;
pub mod item_actions;
mod js_sort;
pub mod layout;
pub mod modal_focus;
mod ordered_map;
pub mod screen_actions;
pub mod service;
pub mod store;
pub mod virtual_keyboard;

pub use geometry::{Geometry, MapGeometry, NoGeometry, Rect, ScrollContainer, ScrollSubject};
pub use service::{
    FocusAutoScrollMode, FocusDirection, FocusLayer, FocusNode, FocusOrientation,
    FocusOverrideTarget, FocusOverrides, FocusRegion, LayerRegistration, NavError, NavWarning,
    NavigationDebugSnapshot, NavigationNodeState, NavigationService, NodeRegistration, NodeUpdates,
    OverrideSourceType, ROOT_NAVIGATION_LAYER_ID, RegionRegistration, RegionUpdates,
    SetFocusRegionOptions, are_focus_overrides_equal,
};
pub use store::NavigationStoreSnapshot;
