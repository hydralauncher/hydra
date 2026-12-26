//! The navigation state the UI renders from.
//!
//! A plain copy of the service state: rebuild it with
//! [`NavigationStoreSnapshot::from_service`] whenever
//! `NavigationService::take_notified` returns `true`.

use crate::service::{
    FocusLayer, FocusNode, FocusRegion, NavigationDebugSnapshot, NavigationService,
};

/// A copy of the service's focus, nodes, regions and layers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NavigationStoreSnapshot {
    pub current_focus_id: Option<String>,
    pub nodes: Vec<FocusNode>,
    pub regions: Vec<FocusRegion>,
    pub layers: Vec<FocusLayer>,
    pub debug_snapshot: NavigationDebugSnapshot,
}

impl NavigationStoreSnapshot {
    /// Copies the current state of the service.
    pub fn from_service(source: &NavigationService) -> Self {
        Self {
            current_focus_id: source.current_focus_id().map(str::to_string),
            nodes: source.nodes().cloned().collect(),
            regions: source.regions(),
            layers: source.layers(),
            debug_snapshot: source.get_debug_snapshot(),
        }
    }

    /// Replaces this value with the current state of the service.
    pub fn sync_from_service(&mut self, source: &NavigationService) {
        *self = Self::from_service(source);
    }

    /// Whether `id` holds the focus.
    pub fn is_focused(&self, id: &str) -> bool {
        self.current_focus_id.as_deref() == Some(id)
    }
}
