//! The focus tree and how the focus moves through it.
//!
//! [`NavigationService`] owns the focus tree: a stack of layers, regions
//! nested inside each layer, and focusable nodes inside regions. It is a
//! plain struct: no singleton, no listeners, no element getters.
//!
//! * **Notifications.** Every change the UI must see bumps
//!   [`NavigationService::revision`]. Methods with nothing else to return
//!   return `bool`: whether they notified during the call. Methods that
//!   return a focus id return `Option<String>`; compare `revision()`
//!   before/after, or call [`NavigationService::take_notified`], to learn
//!   whether they notified.
//! * **Unregistering** is an explicit `unregister_*` method.
//! * **Errors** are [`NavError`].
//! * **Warnings** (meant for dev builds) are queued as [`NavWarning`] and
//!   drained with [`NavigationService::take_warnings`]. The queue keeps the
//!   most recent [`MAX_QUEUED_WARNINGS`] entries.
//! * **Geometry.** The one public method that reads rects,
//!   [`NavigationService::move_focus`], takes a [`Geometry`] argument.
//! * **Ids** must be non-empty: the service does not treat `""` as "no
//!   id".

use std::collections::HashMap;
use std::fmt;

use crate::geometry::{Geometry, Rect};
use crate::js_sort::js_sort_by;
use crate::ordered_map::OrderedMap;

/// The id of the implicit root layer.
pub const ROOT_NAVIGATION_LAYER_ID: &str = "navigation-root-layer";

/// Upper bound of the warning queue (oldest entries are dropped first).
pub const MAX_QUEUED_WARNINGS: usize = 64;

/// A direction the focus moves in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusDirection {
    Up,
    Down,
    Left,
    Right,
}

impl FocusDirection {
    /// Every direction, in the order the service iterates them.
    pub const ALL: [FocusDirection; 4] = [
        FocusDirection::Up,
        FocusDirection::Down,
        FocusDirection::Left,
        FocusDirection::Right,
    ];

    /// The direction's lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            FocusDirection::Up => "up",
            FocusDirection::Down => "down",
            FocusDirection::Left => "left",
            FocusDirection::Right => "right",
        }
    }
}

/// How a region lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusOrientation {
    Vertical,
    Horizontal,
    Grid,
}

/// What auto-scroll brings into view for a region (see
/// [`crate::auto_scroll`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusAutoScrollMode {
    Item,
    Region,
    Row,
    Auto,
}

/// A node's navigation state; only active nodes take the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationNodeState {
    Active,
    Disabled,
    Hidden,
}

impl NavigationNodeState {
    /// The state's lowercase name.
    pub fn as_str(self) -> &'static str {
        match self {
            NavigationNodeState::Active => "active",
            NavigationNodeState::Disabled => "disabled",
            NavigationNodeState::Hidden => "hidden",
        }
    }
}

/// Where an override sends the focus: an item, a region, or nowhere
/// (`Block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusOverrideTarget {
    Item {
        item_id: String,
    },
    Region {
        region_id: String,
        entry_direction: Option<FocusDirection>,
        initial_focus_id: Option<String>,
        prefer_remembered_focus: Option<bool>,
    },
    Block,
}

impl FocusOverrideTarget {
    /// An item target.
    pub fn item(item_id: impl Into<String>) -> Self {
        FocusOverrideTarget::Item {
            item_id: item_id.into(),
        }
    }

    /// A region target with every optional field unset.
    pub fn region(region_id: impl Into<String>) -> Self {
        FocusOverrideTarget::Region {
            region_id: region_id.into(),
            entry_direction: None,
            initial_focus_id: None,
            prefer_remembered_focus: None,
        }
    }
}

/// The focus overrides of a node or region, per direction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FocusOverrides {
    pub up: Option<FocusOverrideTarget>,
    pub down: Option<FocusOverrideTarget>,
    pub left: Option<FocusOverrideTarget>,
    pub right: Option<FocusOverrideTarget>,
}

impl FocusOverrides {
    pub fn new() -> Self {
        Self::default()
    }

    /// The override for `direction`.
    pub fn get(&self, direction: FocusDirection) -> Option<&FocusOverrideTarget> {
        match direction {
            FocusDirection::Up => self.up.as_ref(),
            FocusDirection::Down => self.down.as_ref(),
            FocusDirection::Left => self.left.as_ref(),
            FocusDirection::Right => self.right.as_ref(),
        }
    }

    /// Sets or clears the override for `direction`.
    pub fn set(&mut self, direction: FocusDirection, target: Option<FocusOverrideTarget>) {
        match direction {
            FocusDirection::Up => self.up = target,
            FocusDirection::Down => self.down = target,
            FocusDirection::Left => self.left = target,
            FocusDirection::Right => self.right = target,
        }
    }

    /// Builder form of [`FocusOverrides::set`].
    pub fn with(mut self, direction: FocusDirection, target: FocusOverrideTarget) -> Self {
        self.set(direction, Some(target));
        self
    }

    /// No direction is overridden.
    pub fn is_empty(&self) -> bool {
        FocusDirection::ALL
            .iter()
            .all(|direction| self.get(*direction).is_none())
    }
}

/// Per-direction comparison where a missing object equals an object with no
/// directions set.
pub fn are_focus_overrides_equal(
    left: Option<&FocusOverrides>,
    right: Option<&FocusOverrides>,
) -> bool {
    FocusDirection::ALL.iter().all(|direction| {
        left.and_then(|overrides| overrides.get(*direction))
            == right.and_then(|overrides| overrides.get(*direction))
    })
}

/// A registered node. Its rect comes from [`Geometry::node_rect`].
#[derive(Debug, Clone, PartialEq)]
pub struct FocusNode {
    pub id: String,
    pub region_id: String,
    pub layer_id: String,
    pub navigation_state: NavigationNodeState,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
}

/// A registered region. Its rects come from [`Geometry::region_rect`] and
/// [`Geometry::region_scroll_anchor_rect`].
#[derive(Debug, Clone, PartialEq)]
pub struct FocusRegion {
    pub id: String,
    pub parent_region_id: Option<String>,
    pub orientation: FocusOrientation,
    pub layer_id: String,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub auto_scroll_mode: Option<FocusAutoScrollMode>,
}

/// A layer of the stack, and the focus that was current when it opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusLayer {
    pub id: String,
    pub root_region_id: Option<String>,
    pub opener_focus_id: Option<String>,
    pub opener_region_id: Option<String>,
}

/// Argument of [`NavigationService::register_layer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRegistration {
    pub id: String,
    pub root_region_id: Option<String>,
    pub is_persistent: bool,
    /// Whether unregistering the layer restores the focus to its opener
    /// (default `true`). To decide at unmount time, see
    /// [`NavigationService::set_layer_restore_focus_on_unmount`] and
    /// [`NavigationService::unregister_layer_with_restore`].
    pub restore_focus_on_unmount: bool,
}

impl LayerRegistration {
    /// A layer with the defaults (no explicit root, not persistent, restores
    /// focus on unmount).
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            root_region_id: None,
            is_persistent: false,
            restore_focus_on_unmount: true,
        }
    }
}

/// Argument of [`NavigationService::register_region`].
#[derive(Debug, Clone, PartialEq)]
pub struct RegionRegistration {
    pub id: String,
    pub parent_region_id: Option<String>,
    pub orientation: FocusOrientation,
    /// Defaults to [`ROOT_NAVIGATION_LAYER_ID`].
    pub layer_id: Option<String>,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub auto_scroll_mode: Option<FocusAutoScrollMode>,
    pub is_persistent: bool,
}

impl RegionRegistration {
    /// A top-level region in the root layer with every optional field unset.
    pub fn new(id: impl Into<String>, orientation: FocusOrientation) -> Self {
        Self {
            id: id.into(),
            parent_region_id: None,
            orientation,
            layer_id: None,
            navigation_order: None,
            navigation_overrides: None,
            auto_scroll_mode: None,
            is_persistent: false,
        }
    }
}

/// Argument of [`NavigationService::update_region`]. `None` keeps the current
/// value, so a value cannot be cleared.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RegionUpdates {
    pub navigation_overrides: Option<FocusOverrides>,
    pub navigation_order: Option<f64>,
    pub auto_scroll_mode: Option<FocusAutoScrollMode>,
}

/// Argument of [`NavigationService::register_navigation_node`].
#[derive(Debug, Clone, PartialEq)]
pub struct NodeRegistration {
    pub id: String,
    pub region_id: String,
    /// Defaults to the region's layer, then [`ROOT_NAVIGATION_LAYER_ID`].
    pub layer_id: Option<String>,
    /// Defaults to [`NavigationNodeState::Active`].
    pub navigation_state: Option<NavigationNodeState>,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
}

impl NodeRegistration {
    /// An active node with every optional field unset.
    pub fn new(id: impl Into<String>, region_id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            region_id: region_id.into(),
            layer_id: None,
            navigation_state: None,
            navigation_order: None,
            navigation_overrides: None,
        }
    }
}

/// Argument of [`NavigationService::update_navigation_node`]. `None` keeps
/// the current value.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NodeUpdates {
    pub navigation_state: Option<NavigationNodeState>,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
}

/// Options of [`NavigationService::set_focus_region`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetFocusRegionOptions {
    pub initial_focus_id: Option<String>,
    /// `Some(false)` skips both the "already inside" shortcut and the
    /// remembered focus; `None` and `Some(true)` behave the same.
    pub prefer_remembered_focus: Option<bool>,
}

/// The service state, for debugging. The record fields are in insertion
/// order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavigationDebugSnapshot {
    pub current_focus_id: Option<String>,
    pub active_layer_id: Option<String>,
    pub node_count: usize,
    pub node_ids: Vec<String>,
    pub region_count: usize,
    pub region_ids: Vec<String>,
    pub layer_count: usize,
    pub layer_ids: Vec<String>,
    pub last_focused_by_region_id: Vec<(String, String)>,
    pub opener_focus_by_layer_id: Vec<(String, Option<String>)>,
    pub opener_region_by_layer_id: Vec<(String, Option<String>)>,
}

impl NavigationDebugSnapshot {
    /// The node last focused inside the region.
    pub fn last_focused_in_region(&self, region_id: &str) -> Option<&str> {
        self.last_focused_by_region_id
            .iter()
            .find(|(id, _)| id == region_id)
            .map(|(_, node_id)| node_id.as_str())
    }
}

/// Errors the service returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavError {
    /// Registering a layer with [`ROOT_NAVIGATION_LAYER_ID`].
    ReservedLayerId,
    LayerAlreadyRegistered {
        layer_id: String,
    },
    RegionAlreadyRegistered {
        region_id: String,
    },
    RegionLayerMismatch {
        region_id: String,
        parent_region_id: String,
    },
    NodeAlreadyRegistered {
        node_id: String,
    },
    NodeLayerMismatch {
        node_id: String,
        region_id: String,
    },
    /// Registering item actions for an item that already has them.
    ItemActionsAlreadyRegistered {
        item_id: String,
    },
}

impl fmt::Display for NavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NavError::ReservedLayerId => write!(
                f,
                "Focus layer \"{ROOT_NAVIGATION_LAYER_ID}\" is reserved for the implicit root layer."
            ),
            NavError::LayerAlreadyRegistered { layer_id } => {
                write!(f, "Focus layer \"{layer_id}\" is already registered.")
            }
            NavError::RegionAlreadyRegistered { region_id } => {
                write!(f, "Focus region \"{region_id}\" is already registered.")
            }
            NavError::RegionLayerMismatch {
                region_id,
                parent_region_id,
            } => write!(
                f,
                "Focus region \"{region_id}\" must share the same layer as its parent region \"{parent_region_id}\"."
            ),
            NavError::NodeAlreadyRegistered { node_id } => {
                write!(f, "Focus node \"{node_id}\" is already registered.")
            }
            NavError::NodeLayerMismatch { node_id, region_id } => write!(
                f,
                "Focus node \"{node_id}\" must share the same layer as its region \"{region_id}\"."
            ),
            NavError::ItemActionsAlreadyRegistered { item_id } => write!(
                f,
                "Focus item actions for \"{item_id}\" are already registered."
            ),
        }
    }
}

impl std::error::Error for NavError {}

/// Where an unresolved override was declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideSourceType {
    Item,
    Region,
}

impl OverrideSourceType {
    fn as_str(self) -> &'static str {
        match self {
            OverrideSourceType::Item => "item",
            OverrideSourceType::Region => "region",
        }
    }
}

/// Warnings the service queues (meant for dev builds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavWarning {
    /// A layer without an explicit root got a second top-level region.
    MultipleRootRegions {
        layer_id: String,
        top_level_region_ids: Vec<String>,
        effective_root_region_id: Option<String>,
    },
    /// An override did not resolve and `move_focus` fell back to tree
    /// navigation.
    InvalidOverride {
        source_type: OverrideSourceType,
        source_id: String,
        direction: FocusDirection,
        target: FocusOverrideTarget,
        reason: String,
        active_layer_id: Option<String>,
        current_focus_id: Option<String>,
    },
}

impl fmt::Display for NavWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NavWarning::MultipleRootRegions {
                layer_id,
                top_level_region_ids,
                ..
            } => write!(
                f,
                "Navigation layer \"{layer_id}\" registered multiple root regions without an explicit rootRegionId. Using \"{}\" as the effective root region. Prefer a single root region or pass rootRegionId explicitly to avoid ambiguous layer structure.",
                top_level_region_ids
                    .first()
                    .map(String::as_str)
                    .unwrap_or("undefined")
            ),
            NavWarning::InvalidOverride {
                source_type,
                source_id,
                direction,
                reason,
                ..
            } => write!(
                f,
                "Navigation override could not resolve for {} \"{source_id}\" on \"{}\". Falling back to tree navigation because {reason}.",
                source_type.as_str(),
                direction.as_str()
            ),
        }
    }
}

#[derive(Debug, Clone)]
struct RegionRecord {
    region: FocusRegion,
    is_persistent: bool,
}

#[derive(Debug, Clone)]
struct LayerRecord {
    layer: FocusLayer,
    #[allow(dead_code)] // Stored but never read.
    is_persistent: bool,
    explicit_root_region_id: Option<String>,
    has_warned_about_multiple_roots: bool,
    restore_focus_on_unmount: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetType {
    Node,
    Region,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FocusTarget {
    kind: TargetType,
    id: String,
}

impl FocusTarget {
    fn node(id: &str) -> Self {
        Self {
            kind: TargetType::Node,
            id: id.to_string(),
        }
    }

    fn region(id: &str) -> Self {
        Self {
            kind: TargetType::Region,
            id: id.to_string(),
        }
    }

    /// `node:<id>` or `region:<id>`.
    fn key(&self) -> String {
        match self.kind {
            TargetType::Node => format!("node:{}", self.id),
            TargetType::Region => format!("region:{}", self.id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusBoundary {
    First,
    Last,
}

#[derive(Debug, Clone)]
struct PendingInitialFocusRequest {
    layer_id: String,
    initial_focus_id: Option<String>,
    initial_focus_region_id: Option<String>,
}

struct GridCandidateScore {
    overlap: f64,
    primary: f64,
    cross: f64,
}

/// The focus tree: layers, regions, nodes and the current focus.
#[derive(Debug, Clone)]
pub struct NavigationService {
    nodes: OrderedMap<FocusNode>,
    regions: OrderedMap<RegionRecord>,
    layers: OrderedMap<LayerRecord>,
    layer_stack: Vec<String>,
    region_children: HashMap<String, Vec<FocusTarget>>,
    region_child_order: HashMap<String, HashMap<String, u64>>,
    region_child_order_counter: HashMap<String, u64>,
    current_focus_id: Option<String>,
    last_focused_by_region_id: OrderedMap<String>,
    pending_initial_focus_by_layer_id: HashMap<String, PendingInitialFocusRequest>,
    pending_requested_focus_id: Option<String>,
    revision: u64,
    acknowledged_revision: u64,
    warnings: Vec<NavWarning>,
    deferred_sorts: Option<Vec<String>>,
}

impl Default for NavigationService {
    fn default() -> Self {
        Self::new()
    }
}

/// The explicit order of a region's child, and when it was added.
type ChildSortKey = (Option<f64>, u64);

/// Explicit orders first (ascending), then the order the children were added.
fn compare_children(left: ChildSortKey, right: ChildSortKey) -> f64 {
    match (left.0, right.0) {
        (Some(left_order), Some(right_order)) if left_order != right_order => {
            left_order - right_order
        }
        (Some(_), None) => -1.0,
        (None, Some(_)) => 1.0,
        _ => left.1 as f64 - right.1 as f64,
    }
}

impl NavigationService {
    /// An empty service holding only the implicit root layer.
    pub fn new() -> Self {
        let mut layers = OrderedMap::new();

        layers.set(
            ROOT_NAVIGATION_LAYER_ID,
            LayerRecord {
                layer: FocusLayer {
                    id: ROOT_NAVIGATION_LAYER_ID.to_string(),
                    root_region_id: None,
                    opener_focus_id: None,
                    opener_region_id: None,
                },
                is_persistent: true,
                explicit_root_region_id: None,
                has_warned_about_multiple_roots: false,
                restore_focus_on_unmount: true,
            },
        );

        Self {
            nodes: OrderedMap::new(),
            regions: OrderedMap::new(),
            layers,
            layer_stack: vec![ROOT_NAVIGATION_LAYER_ID.to_string()],
            region_children: HashMap::new(),
            region_child_order: HashMap::new(),
            region_child_order_counter: HashMap::new(),
            current_focus_id: None,
            last_focused_by_region_id: OrderedMap::new(),
            pending_initial_focus_by_layer_id: HashMap::new(),
            pending_requested_focus_id: None,
            revision: 0,
            acknowledged_revision: 0,
            warnings: Vec::new(),
            deferred_sorts: None,
        }
    }

    pub fn begin_updates(&mut self) {
        self.deferred_sorts.get_or_insert_default();
    }

    pub fn finish_updates(&mut self) {
        for region_id in self.deferred_sorts.take().unwrap_or_default() {
            self.sort_region_children(&region_id);
        }
    }

    fn settle_deferred_sorts(&mut self) {
        if self.deferred_sorts.as_ref().is_none_or(Vec::is_empty)
            || (self.pending_initial_focus_by_layer_id.is_empty() && self.has_valid_current_focus())
        {
            return;
        }

        self.finish_updates();
        self.begin_updates();
    }

    // ---------------------------------------------------------------------
    // Notifications and warnings.
    // ---------------------------------------------------------------------

    /// The number of notifications so far.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the service notified since the previous call to this method.
    /// Call it after a batch of service calls and refresh the UI when it is
    /// `true`.
    pub fn take_notified(&mut self) -> bool {
        let notified = self.revision != self.acknowledged_revision;
        self.acknowledged_revision = self.revision;
        notified
    }

    /// Drains the queued dev warnings.
    pub fn take_warnings(&mut self) -> Vec<NavWarning> {
        std::mem::take(&mut self.warnings)
    }

    /// Records a change the UI must see.
    fn notify(&mut self) {
        self.revision += 1;
    }

    fn push_warning(&mut self, warning: NavWarning) {
        if self.warnings.len() >= MAX_QUEUED_WARNINGS {
            self.warnings.remove(0);
        }

        self.warnings.push(warning);
    }

    // ---------------------------------------------------------------------
    // Layers.
    // ---------------------------------------------------------------------

    /// Pushes a layer on the stack, remembering the current focus as its
    /// opener, and clears the focus. Always notifies (`Ok(true)`).
    pub fn register_layer(&mut self, layer: LayerRegistration) -> Result<bool, NavError> {
        if layer.id == ROOT_NAVIGATION_LAYER_ID {
            return Err(NavError::ReservedLayerId);
        }

        if self.layers.contains_key(&layer.id) {
            return Err(NavError::LayerAlreadyRegistered { layer_id: layer.id });
        }

        let opener_focus_id = self
            .current_focus_id
            .clone()
            .filter(|focus_id| self.nodes.contains_key(focus_id));
        let opener_region_id = opener_focus_id
            .as_deref()
            .and_then(|focus_id| self.nodes.get(focus_id))
            .map(|node| node.region_id.clone());

        self.layers.set(
            &layer.id,
            LayerRecord {
                layer: FocusLayer {
                    id: layer.id.clone(),
                    root_region_id: layer.root_region_id.clone(),
                    opener_focus_id,
                    opener_region_id,
                },
                is_persistent: layer.is_persistent,
                explicit_root_region_id: layer.root_region_id.clone(),
                has_warned_about_multiple_roots: false,
                restore_focus_on_unmount: layer.restore_focus_on_unmount,
            },
        );

        self.layer_stack.push(layer.id.clone());
        self.reconcile_layer_root_region(&layer.id);
        self.current_focus_id = None;
        self.try_resolve_pending_requested_focus();
        self.notify();

        Ok(true)
    }

    /// Replaces the stored restore-on-unmount answer of a layer (call it
    /// before unregistering). Does not notify. Returns `false` when the layer
    /// is unknown.
    pub fn set_layer_restore_focus_on_unmount(&mut self, layer_id: &str, restore: bool) -> bool {
        let Some(mut record) = self.layers.get(layer_id).cloned() else {
            return false;
        };

        record.restore_focus_on_unmount = restore;
        self.layers.set(layer_id, record);
        true
    }

    /// Unregisters a layer, using its stored restore-on-unmount answer.
    /// Returns `false` (no notification) when the layer is not registered or
    /// is the root layer.
    pub fn unregister_layer(&mut self, layer_id: &str) -> bool {
        let restore = self
            .layers
            .get(layer_id)
            .is_none_or(|record| record.restore_focus_on_unmount);

        self.unregister_layer_with_restore(layer_id, restore)
    }

    /// Same as [`NavigationService::unregister_layer`] with the
    /// restore-on-unmount answer supplied at unmount time.
    pub fn unregister_layer_with_restore(&mut self, layer_id: &str, restore_focus: bool) -> bool {
        if layer_id == ROOT_NAVIGATION_LAYER_ID {
            return false;
        }

        let Some(registered_layer) = self.layers.get(layer_id).cloned() else {
            return false;
        };

        let was_active_layer = self.active_layer_id() == Some(layer_id);

        self.layer_stack
            .retain(|stack_layer_id| stack_layer_id != layer_id);
        self.pending_initial_focus_by_layer_id.remove(layer_id);
        self.layers.remove(layer_id);

        if was_active_layer {
            self.current_focus_id = if restore_focus {
                self.restore_focus_for_layer(&registered_layer.layer)
            } else {
                None
            };

            if let Some(focus_id) = self.current_focus_id.clone() {
                self.update_last_focused_for_node(&focus_id);
            }
        } else if let Some(focus_id) = self.current_focus_id.clone()
            && !self.is_node_in_active_layer(&focus_id)
        {
            self.current_focus_id = self.resolve_first_available_focus();

            if let Some(focus_id) = self.current_focus_id.clone() {
                self.update_last_focused_for_node(&focus_id);
            }
        }

        self.try_resolve_pending_requested_focus();
        self.notify();
        true
    }

    /// Focuses the layer's initial node, or leaves a pending request that
    /// resolves as regions/nodes register. Returns the resolved id, even if
    /// [`Self::set_focus`] then refused it because the layer is not the
    /// active one.
    pub fn focus_initial_in_layer(
        &mut self,
        layer_id: &str,
        initial_focus_id: Option<&str>,
        initial_focus_region_id: Option<&str>,
    ) -> Option<String> {
        if !self.layers.contains_key(layer_id) {
            return None;
        }

        let request = PendingInitialFocusRequest {
            layer_id: layer_id.to_string(),
            initial_focus_id: initial_focus_id.map(str::to_string),
            initial_focus_region_id: initial_focus_region_id.map(str::to_string),
        };

        let Some(resolved_focus_id) = self.resolve_pending_initial_focus_request(&request) else {
            self.pending_initial_focus_by_layer_id
                .insert(layer_id.to_string(), request);
            return None;
        };

        self.pending_initial_focus_by_layer_id.remove(layer_id);
        self.set_focus(&resolved_focus_id);
        Some(resolved_focus_id)
    }

    // ---------------------------------------------------------------------
    // Regions.
    // ---------------------------------------------------------------------

    /// Registers a region. Always notifies (`Ok(true)`).
    pub fn register_region(&mut self, region: RegionRegistration) -> Result<bool, NavError> {
        if self.regions.contains_key(&region.id) {
            return Err(NavError::RegionAlreadyRegistered {
                region_id: region.id,
            });
        }

        let layer_id = region
            .layer_id
            .clone()
            .unwrap_or_else(|| ROOT_NAVIGATION_LAYER_ID.to_string());

        if let Some(parent_region_id) = region.parent_region_id.as_deref()
            && let Some(parent_region) = self.regions.get(parent_region_id)
            && parent_region.region.layer_id != layer_id
        {
            return Err(NavError::RegionLayerMismatch {
                region_id: region.id,
                parent_region_id: parent_region_id.to_string(),
            });
        }

        let region_id = region.id.clone();
        let parent_region_id = region.parent_region_id.clone();

        self.regions.set(
            &region_id,
            RegionRecord {
                region: FocusRegion {
                    id: region.id,
                    parent_region_id: region.parent_region_id,
                    orientation: region.orientation,
                    layer_id: layer_id.clone(),
                    navigation_order: region.navigation_order,
                    navigation_overrides: region.navigation_overrides,
                    auto_scroll_mode: region.auto_scroll_mode,
                },
                is_persistent: region.is_persistent,
            },
        );
        self.ensure_region_children(&region_id);

        if let Some(parent_region_id) = parent_region_id.as_deref() {
            self.append_child_target(parent_region_id, FocusTarget::region(&region_id));
        }

        self.reconcile_layer_root_region(&layer_id);
        self.try_resolve_pending_initial_focus(&layer_id);
        self.try_resolve_pending_requested_focus();

        if let Some(focus_id) = self.current_focus_id.clone()
            && self.is_node_within_region(&focus_id, &region_id)
        {
            self.update_last_focused_for_node(&focus_id);
        }

        self.notify();
        Ok(true)
    }

    /// Unregisters a region. Returns `false` (no notification) when the
    /// region is not registered.
    pub fn unregister_region(&mut self, region_id: &str) -> bool {
        let Some(registered_region) = self.regions.get(region_id).cloned() else {
            return false;
        };

        let should_recover_focus = self
            .current_focus_id
            .as_deref()
            .is_some_and(|focus_id| self.is_node_within_region(focus_id, region_id));
        let parent_region_id = registered_region.region.parent_region_id.clone();
        let layer_id = registered_region.region.layer_id.clone();

        if let Some(parent_region_id) = parent_region_id.as_deref() {
            self.remove_child_target(parent_region_id, &FocusTarget::region(region_id));
        }

        self.regions.remove(region_id);
        self.region_children.remove(region_id);
        self.reconcile_layer_root_region(&layer_id);
        self.try_resolve_pending_initial_focus(&layer_id);
        self.try_resolve_pending_requested_focus();

        if !registered_region.is_persistent {
            self.region_child_order.remove(region_id);
            self.region_child_order_counter.remove(region_id);
        }

        self.last_focused_by_region_id.remove(region_id);

        if should_recover_focus {
            self.current_focus_id = parent_region_id
                .as_deref()
                .and_then(|parent_region_id| self.resolve_recovery_focus(parent_region_id))
                .or_else(|| self.resolve_first_available_focus());

            if let Some(focus_id) = self.current_focus_id.clone() {
                self.update_last_focused_for_node(&focus_id);
            }
        }

        self.notify();
        true
    }

    /// Returns whether it notified: `false` for an unknown region or when
    /// nothing changed. Geometry is looked up on demand, so a caller whose
    /// element or anchor changes only refreshes its own state.
    pub fn update_region(&mut self, region_id: &str, updates: RegionUpdates) -> bool {
        let Some(registered_region) = self.regions.get(region_id).cloned() else {
            return false;
        };

        let current = &registered_region.region;
        let next_navigation_overrides = updates
            .navigation_overrides
            .or_else(|| current.navigation_overrides.clone());
        let next_navigation_order = updates.navigation_order.or(current.navigation_order);
        let next_auto_scroll_mode = updates.auto_scroll_mode.or(current.auto_scroll_mode);
        let order_changed = next_navigation_order != current.navigation_order;

        if are_focus_overrides_equal(
            current.navigation_overrides.as_ref(),
            next_navigation_overrides.as_ref(),
        ) && !order_changed
            && next_auto_scroll_mode == current.auto_scroll_mode
        {
            return false;
        }

        let parent_region_id = current.parent_region_id.clone();
        let mut next_record = registered_region.clone();

        next_record.region.navigation_order = next_navigation_order;
        next_record.region.navigation_overrides = next_navigation_overrides;
        next_record.region.auto_scroll_mode = next_auto_scroll_mode;
        self.regions.set(region_id, next_record);

        if order_changed && let Some(parent_region_id) = parent_region_id.as_deref() {
            self.sort_region_children(parent_region_id);
        }

        self.try_resolve_pending_requested_focus();
        self.notify();
        true
    }

    // ---------------------------------------------------------------------
    // Nodes.
    // ---------------------------------------------------------------------

    /// Registers a node. Always notifies (`Ok(true)`). A node that registers
    /// while the active layer has no valid focus (and nothing is pending)
    /// takes the focus, through the recovery walk of its region.
    pub fn register_navigation_node(&mut self, node: NodeRegistration) -> Result<bool, NavError> {
        if self.nodes.contains_key(&node.id) {
            return Err(NavError::NodeAlreadyRegistered { node_id: node.id });
        }

        let region_layer_id = self
            .regions
            .get(&node.region_id)
            .map(|region| region.region.layer_id.clone());
        let layer_id = node
            .layer_id
            .clone()
            .or_else(|| region_layer_id.clone())
            .unwrap_or_else(|| ROOT_NAVIGATION_LAYER_ID.to_string());

        if let Some(region_layer_id) = region_layer_id
            && layer_id != region_layer_id
        {
            return Err(NavError::NodeLayerMismatch {
                node_id: node.id,
                region_id: node.region_id,
            });
        }

        let node_id = node.id.clone();
        let region_id = node.region_id.clone();

        self.nodes.set(
            &node_id,
            FocusNode {
                id: node.id,
                region_id: node.region_id,
                layer_id: layer_id.clone(),
                navigation_state: node.navigation_state.unwrap_or(NavigationNodeState::Active),
                navigation_order: node.navigation_order,
                navigation_overrides: node.navigation_overrides,
            },
        );
        self.ensure_region_children(&region_id);
        self.append_child_target(&region_id, FocusTarget::node(&node_id));
        self.settle_deferred_sorts();

        let resolved_pending_initial_focus = self.try_resolve_pending_initial_focus(&layer_id);
        let resolved_pending_requested_focus = self.try_resolve_pending_requested_focus();

        if !resolved_pending_initial_focus
            && !resolved_pending_requested_focus
            // An explicit focus request is still waiting for its node to appear;
            // a node registering meanwhile must not claim focus ahead of it.
            && self.pending_requested_focus_id.is_none()
            && Some(layer_id.as_str()) == self.active_layer_id()
            && self.is_node_active(&node_id)
            && !self.has_valid_current_focus()
            && !self.has_pending_initial_focus(&layer_id)
        {
            let next_focus_id = self
                .resolve_recovery_focus(&region_id)
                .unwrap_or_else(|| node_id.clone());

            self.current_focus_id = Some(next_focus_id.clone());
            self.update_last_focused_for_node(&next_focus_id);
        }

        self.notify();
        Ok(true)
    }

    /// Unregisters a node. Returns `false` (no notification) when the node is
    /// not registered. If it held the focus, focus recovers to the first node
    /// of its region, then of each ancestor region, then to the first
    /// available node of the active layer.
    pub fn unregister_navigation_node(&mut self, node_id: &str) -> bool {
        let Some(registered_node) = self.nodes.get(node_id).cloned() else {
            return false;
        };

        self.nodes.remove(node_id);
        self.settle_deferred_sorts();
        self.remove_child_target(&registered_node.region_id, &FocusTarget::node(node_id));

        if self.current_focus_id.as_deref() == Some(node_id) {
            self.current_focus_id = self
                .resolve_recovery_focus(&registered_node.region_id)
                .or_else(|| self.resolve_first_available_focus());

            if let Some(focus_id) = self.current_focus_id.clone() {
                self.update_last_focused_for_node(&focus_id);
            }
        }

        self.try_resolve_pending_requested_focus();
        self.notify();
        true
    }

    /// Returns whether it notified: `false` for an unknown node or when
    /// nothing changed.
    pub fn update_navigation_node(&mut self, node_id: &str, updates: NodeUpdates) -> bool {
        let Some(registered_node) = self.nodes.get(node_id).cloned() else {
            return false;
        };

        let next_navigation_state = updates
            .navigation_state
            .unwrap_or(registered_node.navigation_state);
        let next_navigation_order = updates
            .navigation_order
            .or(registered_node.navigation_order);
        let order_changed = next_navigation_order != registered_node.navigation_order;
        let next_navigation_overrides = updates
            .navigation_overrides
            .or_else(|| registered_node.navigation_overrides.clone());

        if next_navigation_state == registered_node.navigation_state
            && !order_changed
            && are_focus_overrides_equal(
                registered_node.navigation_overrides.as_ref(),
                next_navigation_overrides.as_ref(),
            )
        {
            return false;
        }

        let mut next_node = registered_node.clone();

        next_node.navigation_state = next_navigation_state;
        next_node.navigation_order = next_navigation_order;
        next_node.navigation_overrides = next_navigation_overrides;
        self.nodes.set(node_id, next_node);

        if order_changed {
            self.sort_region_children(&registered_node.region_id);
        }

        self.settle_deferred_sorts();

        let resolved_pending_initial_focus =
            self.try_resolve_pending_initial_focus(&registered_node.layer_id);
        let resolved_pending_requested_focus = self.try_resolve_pending_requested_focus();

        if self.current_focus_id.as_deref() == Some(node_id) && !self.is_node_active(node_id) {
            self.current_focus_id = self
                .resolve_recovery_focus(&registered_node.region_id)
                .or_else(|| self.resolve_first_available_focus());

            if let Some(focus_id) = self.current_focus_id.clone() {
                self.update_last_focused_for_node(&focus_id);
            }
        } else if !resolved_pending_initial_focus
            && !resolved_pending_requested_focus
            && self.pending_requested_focus_id.is_none()
            && self.is_node_active(node_id)
            && Some(registered_node.layer_id.as_str()) == self.active_layer_id()
            && !self.has_valid_current_focus()
            && !self.has_pending_initial_focus(&registered_node.layer_id)
        {
            let next_focus_id = self
                .resolve_recovery_focus(&registered_node.region_id)
                .unwrap_or_else(|| node_id.to_string());

            self.current_focus_id = Some(next_focus_id.clone());
            self.update_last_focused_for_node(&next_focus_id);
        }

        self.notify();
        true
    }

    // ---------------------------------------------------------------------
    // Getters.
    // ---------------------------------------------------------------------

    /// The focused node's id.
    pub fn current_focus_id(&self) -> Option<&str> {
        self.current_focus_id.as_deref()
    }

    /// The registered node with this id.
    pub fn node(&self, id: &str) -> Option<&FocusNode> {
        self.nodes.get(id)
    }

    /// The registered region with this id.
    pub fn region(&self, id: &str) -> Option<&FocusRegion> {
        self.regions.get(id).map(|record| &record.region)
    }

    /// Whether the node is registered and active.
    pub fn is_node_active(&self, node_id: &str) -> bool {
        self.nodes
            .get(node_id)
            .is_some_and(|node| node.navigation_state == NavigationNodeState::Active)
    }

    /// The top of the layer stack.
    pub fn active_layer_id(&self) -> Option<&str> {
        self.layer_stack.last().map(String::as_str)
    }

    /// The registered nodes, in registration order.
    pub fn nodes(&self) -> impl Iterator<Item = &FocusNode> {
        self.nodes.values()
    }

    /// The registered regions, in registration order.
    pub fn regions(&self) -> Vec<FocusRegion> {
        self.regions
            .values()
            .map(|record| record.region.clone())
            .collect()
    }

    /// The layers, bottom of the stack first.
    pub fn layers(&self) -> Vec<FocusLayer> {
        self.layer_stack
            .iter()
            .filter_map(|layer_id| self.layers.get(layer_id))
            .map(|record| record.layer.clone())
            .collect()
    }

    /// The node last focused inside the region (or any region nested in
    /// it).
    pub fn last_focused_in_region(&self, region_id: &str) -> Option<&str> {
        self.last_focused_by_region_id
            .get(region_id)
            .map(String::as_str)
    }

    /// The id waiting in [`Self::request_focus_when_available`], if any.
    pub fn pending_requested_focus_id(&self) -> Option<&str> {
        self.pending_requested_focus_id.as_deref()
    }

    /// Whether [`Self::focus_initial_in_layer`] left a pending request for the
    /// layer.
    pub fn has_pending_initial_focus(&self, layer_id: &str) -> bool {
        self.pending_initial_focus_by_layer_id
            .contains_key(layer_id)
    }

    /// Whether `id` holds the focus.
    pub fn is_focused(&self, id: &str) -> bool {
        self.current_focus_id.as_deref() == Some(id)
    }

    // ---------------------------------------------------------------------
    // Focus.
    // ---------------------------------------------------------------------

    /// Clears the focus. Always notifies, so it always returns `true`.
    pub fn clear_focus(&mut self) -> bool {
        self.current_focus_id = None;
        self.notify();
        true
    }

    /// Focuses an active node of the active layer. Returns the id when the
    /// node is (now or already) focused, `None` when refused. Notifies only
    /// when the focus actually moved.
    pub fn set_focus(&mut self, id: &str) -> Option<String> {
        if !self.nodes.contains_key(id) {
            return None;
        }

        if !self.is_node_active(id) {
            return None;
        }

        if !self.is_node_in_active_layer(id) {
            return None;
        }

        if self.current_focus_id.as_deref() == Some(id) {
            return Some(id.to_string());
        }

        self.current_focus_id = Some(id.to_string());
        self.update_last_focused_for_node(id);
        self.notify();
        Some(id.to_string())
    }

    /// [`Self::set_focus`], or remember the id and focus it as soon as it is
    /// registered, active and in the active layer.
    pub fn request_focus_when_available(&mut self, id: &str) -> Option<String> {
        if let Some(focused_id) = self.set_focus(id) {
            self.pending_requested_focus_id = None;
            return Some(focused_id);
        }

        self.pending_requested_focus_id = Some(id.to_string());
        None
    }

    /// Focuses the region's entry node for `entry_direction`, unless the focus
    /// is already inside the region. Callers without a preference pass
    /// [`FocusDirection::Right`] and default `options`.
    pub fn set_focus_region(
        &mut self,
        region_id: &str,
        entry_direction: FocusDirection,
        options: &SetFocusRegionOptions,
    ) -> Option<String> {
        if !self.regions.contains_key(region_id) {
            return None;
        }

        if !self.is_region_in_active_layer(region_id) {
            return None;
        }

        if options.prefer_remembered_focus != Some(false)
            && let Some(focus_id) = self.current_focus_id.clone()
            && self.is_node_within_region(&focus_id, region_id)
        {
            return Some(focus_id);
        }

        let next_node_id = self.get_entry_node_for_region(region_id, entry_direction, options)?;

        self.set_focus(&next_node_id)
    }

    /// Moves the focus in `direction`. Resolution order: the focused node's
    /// override for the direction, then the override of each enclosing
    /// region (innermost first), then tree navigation. A `Block` override
    /// returns the current id unchanged. Returns the newly focused id, or
    /// `None` when nothing could take the focus.
    pub fn move_focus(
        &mut self,
        direction: FocusDirection,
        geometry: &dyn Geometry,
    ) -> Option<String> {
        if !self.ensure_current_focus() {
            return None;
        }

        let current_node_id = self.current_focus_id.clone()?;
        let current_node = self.nodes.get(&current_node_id)?.clone();

        let node_override = current_node
            .navigation_overrides
            .as_ref()
            .and_then(|overrides| overrides.get(direction))
            .cloned();

        if let Some(node_override) = node_override {
            if node_override == FocusOverrideTarget::Block {
                return Some(current_node_id);
            }

            if let Some(override_node_id) =
                self.resolve_override_target_to_node(&node_override, direction)
            {
                return self.set_focus(&override_node_id);
            }

            self.warn_invalid_override(
                OverrideSourceType::Item,
                &current_node_id,
                direction,
                &node_override,
            );

            return self.move_focus_by_tree(&current_node_id, direction, geometry);
        }

        let mut current_region_id = Some(current_node.region_id.clone());

        while let Some(region_id) = current_region_id {
            let Some(current_region) = self.regions.get(&region_id).map(|r| r.region.clone())
            else {
                break;
            };

            if Some(current_region.layer_id.as_str()) != self.active_layer_id() {
                break;
            }

            let region_override = current_region
                .navigation_overrides
                .as_ref()
                .and_then(|overrides| overrides.get(direction))
                .cloned();

            if let Some(region_override) = region_override {
                if region_override == FocusOverrideTarget::Block {
                    return Some(current_node_id);
                }

                if let Some(override_node_id) =
                    self.resolve_override_target_to_node(&region_override, direction)
                {
                    return self.set_focus(&override_node_id);
                }

                self.warn_invalid_override(
                    OverrideSourceType::Region,
                    &region_id,
                    direction,
                    &region_override,
                );

                return self.move_focus_by_tree(&current_node_id, direction, geometry);
            }

            current_region_id = current_region.parent_region_id;
        }

        self.move_focus_by_tree(&current_node_id, direction, geometry)
    }

    /// A snapshot of the service state, for debugging.
    pub fn get_debug_snapshot(&self) -> NavigationDebugSnapshot {
        let layers = self.layers();

        NavigationDebugSnapshot {
            current_focus_id: self.current_focus_id.clone(),
            active_layer_id: self.active_layer_id().map(str::to_string),
            node_count: self.nodes.len(),
            node_ids: self.nodes.keys().map(str::to_string).collect(),
            region_count: self.regions.len(),
            region_ids: self.regions.keys().map(str::to_string).collect(),
            layer_count: layers.len(),
            layer_ids: layers.iter().map(|layer| layer.id.clone()).collect(),
            last_focused_by_region_id: self
                .last_focused_by_region_id
                .iter()
                .map(|(region_id, node_id)| (region_id.to_string(), node_id.clone()))
                .collect(),
            opener_focus_by_layer_id: layers
                .iter()
                .map(|layer| (layer.id.clone(), layer.opener_focus_id.clone()))
                .collect(),
            opener_region_by_layer_id: layers
                .iter()
                .map(|layer| (layer.id.clone(), layer.opener_region_id.clone()))
                .collect(),
        }
    }

    // ---------------------------------------------------------------------
    // Private helpers.
    // ---------------------------------------------------------------------

    /// The initial node of a layer: `initial_focus_id` when it can take the
    /// focus, else the entry node of `initial_focus_region_id`, else the
    /// first node of the root region.
    fn resolve_initial_focus_in_layer(
        &self,
        layer_id: &str,
        root_region_id: Option<&str>,
        initial_focus_id: Option<&str>,
        initial_focus_region_id: Option<&str>,
    ) -> Option<String> {
        if let Some(initial_focus_id) = initial_focus_id
            && self.nodes.contains_key(initial_focus_id)
            && self.is_node_active(initial_focus_id)
            && self.is_node_in_layer(initial_focus_id, layer_id)
        {
            return Some(initial_focus_id.to_string());
        }

        if let Some(initial_focus_region_id) = initial_focus_region_id
            && self.regions.contains_key(initial_focus_region_id)
            && self.is_region_in_layer(initial_focus_region_id, layer_id)
        {
            return self.get_entry_node_for_region(
                initial_focus_region_id,
                FocusDirection::Right,
                &SetFocusRegionOptions::default(),
            );
        }

        if let Some(root_region_id) = root_region_id
            && self.regions.contains_key(root_region_id)
            && self.is_region_in_layer(root_region_id, layer_id)
        {
            return self.get_boundary_node_in_region(root_region_id, FocusBoundary::First);
        }

        None
    }

    /// The initial node a pending request resolves to now, if any.
    fn resolve_pending_initial_focus_request(
        &self,
        request: &PendingInitialFocusRequest,
    ) -> Option<String> {
        let layer = self.layers.get(&request.layer_id)?;

        self.resolve_initial_focus_in_layer(
            &request.layer_id,
            layer.layer.root_region_id.as_deref(),
            request.initial_focus_id.as_deref(),
            request.initial_focus_region_id.as_deref(),
        )
    }

    /// The focus to restore when a layer closes: opener node, else entry of
    /// the opener's region, else the first available node.
    fn restore_focus_for_layer(&self, layer: &FocusLayer) -> Option<String> {
        let next_active_layer_id = self.active_layer_id();

        if let Some(opener_focus_id) = layer.opener_focus_id.as_deref()
            && self.nodes.contains_key(opener_focus_id)
            && self.is_node_active(opener_focus_id)
            && self.is_node_in_active_layer(opener_focus_id)
        {
            return Some(opener_focus_id.to_string());
        }

        if let Some(opener_region_id) = layer.opener_region_id.as_deref()
            && self.regions.contains_key(opener_region_id)
            && let Some(next_active_layer_id) = next_active_layer_id
            && self.is_region_in_layer(opener_region_id, next_active_layer_id)
        {
            return self.get_entry_node_for_region(
                opener_region_id,
                FocusDirection::Right,
                &SetFocusRegionOptions::default(),
            );
        }

        self.resolve_first_available_focus()
    }

    /// Creates the region's child list and child order if missing.
    fn ensure_region_children(&mut self, region_id: &str) {
        self.region_children
            .entry(region_id.to_string())
            .or_default();
        self.region_child_order
            .entry(region_id.to_string())
            .or_default();
        self.region_child_order_counter
            .entry(region_id.to_string())
            .or_insert(0);
    }

    /// Adds a child to the region (once), remembering when it was first
    /// added, at its place among the children, which stay sorted. Sorting
    /// them all again would make a list of hundreds of games slow to open.
    fn append_child_target(&mut self, region_id: &str, target: FocusTarget) {
        self.ensure_region_children(region_id);

        let target_key = target.key();
        let has_order = self
            .region_child_order
            .get(region_id)
            .is_some_and(|child_order| child_order.contains_key(&target_key));
        // every child has an order: a new one needs no look at the others
        let already_registered = has_order
            && self
                .region_children
                .get(region_id)
                .is_some_and(|children| children.contains(&target));

        if already_registered {
            return;
        }

        if !has_order {
            let next_order = self
                .region_child_order_counter
                .get(region_id)
                .copied()
                .unwrap_or(0);

            if let Some(child_order) = self.region_child_order.get_mut(region_id) {
                child_order.insert(target_key, next_order);
            }

            self.region_child_order_counter
                .insert(region_id.to_string(), next_order + 1);
        }

        let key = self.child_sort_key(region_id, &target);
        let is_before = |child: &FocusTarget| {
            compare_children(self.child_sort_key(region_id, child), key) <= 0.0
        };
        let place =
            self.region_children
                .get(region_id)
                .map_or(0, |children| match children.last() {
                    Some(last) if !is_before(last) => children.partition_point(is_before),
                    _ => children.len(),
                });

        if let Some(children) = self.region_children.get_mut(region_id) {
            children.insert(place, target);
        }
    }

    /// What a child is sorted by: its explicit order, then when it was added.
    fn child_sort_key(&self, region_id: &str, child: &FocusTarget) -> ChildSortKey {
        (
            self.get_navigation_order_for_target(child),
            self.get_historical_order_for_target(region_id, child),
        )
    }

    /// Removes a child from the region and forgets its order.
    fn remove_child_target(&mut self, region_id: &str, target: &FocusTarget) {
        let Some(children) = self.region_children.get_mut(region_id) else {
            return;
        };

        // a child is in there once, and a list goes from its first child on
        if let Some(place) = children.iter().position(|child| child == target) {
            children.remove(place);
        }

        if let Some(child_order) = self.region_child_order.get_mut(region_id) {
            child_order.remove(&target.key());
        }
    }

    /// The target's explicit `navigation_order`, if any.
    fn get_navigation_order_for_target(&self, target: &FocusTarget) -> Option<f64> {
        match target.kind {
            TargetType::Node => self.nodes.get(&target.id)?.navigation_order,
            TargetType::Region => self.regions.get(&target.id)?.region.navigation_order,
        }
    }

    /// When the target was added to the region (its registration order).
    fn get_historical_order_for_target(&self, region_id: &str, target: &FocusTarget) -> u64 {
        self.region_child_order
            .get(region_id)
            .and_then(|child_order| child_order.get(&target.key()))
            .copied()
            .unwrap_or(0)
    }

    /// Sorts the region's children: explicit `navigation_order` first
    /// (ascending), then registration order.
    fn sort_region_children(&mut self, region_id: &str) {
        if let Some(deferred) = &mut self.deferred_sorts {
            if !deferred.iter().any(|deferred_id| deferred_id == region_id) {
                deferred.push(region_id.to_string());
            }
            return;
        }

        let Some(children) = self.region_children.get(region_id) else {
            return;
        };

        let mut keyed: Vec<(FocusTarget, ChildSortKey)> = children
            .iter()
            .map(|child| (child.clone(), self.child_sort_key(region_id, child)))
            .collect();

        js_sort_by(&mut keyed, |left, right| compare_children(left.1, right.1));

        let sorted = keyed.into_iter().map(|(child, _)| child).collect();

        self.region_children.insert(region_id.to_string(), sorted);
    }

    /// Keeps the layer's `root_region_id` equal to the explicit root (when
    /// registered) or the first top-level region.
    fn reconcile_layer_root_region(&mut self, layer_id: &str) {
        if layer_id == ROOT_NAVIGATION_LAYER_ID {
            return;
        }

        let Some(layer) = self.layers.get(layer_id).cloned() else {
            return;
        };

        let next_root_region_id = self.get_effective_root_region_id_for_layer(&layer);
        let top_level_region_ids = self.get_top_level_region_ids_for_layer(layer_id);
        let should_warn_about_multiple_roots =
            layer.explicit_root_region_id.is_none() && top_level_region_ids.len() > 1;

        if should_warn_about_multiple_roots && !layer.has_warned_about_multiple_roots {
            self.push_warning(NavWarning::MultipleRootRegions {
                layer_id: layer_id.to_string(),
                effective_root_region_id: top_level_region_ids.first().cloned(),
                top_level_region_ids,
            });
        }

        if layer.layer.root_region_id == next_root_region_id
            && layer.has_warned_about_multiple_roots == should_warn_about_multiple_roots
        {
            return;
        }

        let mut next_layer = layer;

        next_layer.layer.root_region_id = next_root_region_id;
        next_layer.has_warned_about_multiple_roots = should_warn_about_multiple_roots;
        self.layers.set(layer_id, next_layer);
    }

    /// Focuses the pending initial node of the layer, when the layer is
    /// active and the node can be resolved. Returns whether it did.
    fn try_resolve_pending_initial_focus(&mut self, layer_id: &str) -> bool {
        if Some(layer_id) != self.active_layer_id() {
            return false;
        }

        let Some(request) = self
            .pending_initial_focus_by_layer_id
            .get(layer_id)
            .cloned()
        else {
            return false;
        };

        let Some(next_focus_id) = self.resolve_pending_initial_focus_request(&request) else {
            return false;
        };

        self.pending_initial_focus_by_layer_id.remove(layer_id);
        self.set_focus(&next_focus_id);
        true
    }

    /// Focuses the id waiting in [`Self::request_focus_when_available`] once
    /// it is active and in the active layer. Forgets it when the node is no
    /// longer registered.
    fn try_resolve_pending_requested_focus(&mut self) -> bool {
        let Some(pending_focus_id) = self.pending_requested_focus_id.clone() else {
            return false;
        };

        if !self.nodes.contains_key(&pending_focus_id) {
            self.pending_requested_focus_id = None;
            return false;
        }

        if !self.is_node_active(&pending_focus_id) {
            return false;
        }

        if !self.is_node_in_active_layer(&pending_focus_id) {
            return false;
        }

        self.pending_requested_focus_id = None;
        self.set_focus(&pending_focus_id).as_deref() == Some(pending_focus_id.as_str())
    }

    /// The layer's top-level regions, in registration order.
    fn get_top_level_region_ids_for_layer(&self, layer_id: &str) -> Vec<String> {
        self.regions
            .values()
            .filter(|record| {
                record.region.layer_id == layer_id && record.region.parent_region_id.is_none()
            })
            .map(|record| record.region.id.clone())
            .collect()
    }

    /// The explicit root region when it is registered, else the first
    /// top-level region of the layer.
    fn get_effective_root_region_id_for_layer(&self, layer: &LayerRecord) -> Option<String> {
        if let Some(explicit_root_region_id) = layer.explicit_root_region_id.as_deref() {
            return self
                .regions
                .contains_key(explicit_root_region_id)
                .then(|| explicit_root_region_id.to_string());
        }

        self.get_top_level_region_ids_for_layer(&layer.layer.id)
            .into_iter()
            .next()
    }

    /// Whether the focused node is registered, active and in the active
    /// layer.
    fn has_valid_current_focus(&self) -> bool {
        self.current_focus_id.as_deref().is_some_and(|focus_id| {
            self.nodes.contains_key(focus_id)
                && self.is_node_active(focus_id)
                && self.is_node_in_active_layer(focus_id)
        })
    }

    /// Keeps a valid focus, or focuses the first available node. Returns
    /// whether a node holds the focus.
    fn ensure_current_focus(&mut self) -> bool {
        if self.has_valid_current_focus() {
            return true;
        }

        self.current_focus_id = self.resolve_first_available_focus();

        if let Some(focus_id) = self.current_focus_id.clone() {
            self.update_last_focused_for_node(&focus_id);
            self.notify();
            return true;
        }

        false
    }

    /// Remembers the node on its region and on every ancestor region.
    fn update_last_focused_for_node(&mut self, node_id: &str) {
        let Some(node) = self.nodes.get(node_id) else {
            return;
        };

        let mut region_id = Some(node.region_id.clone());

        while let Some(current_region_id) = region_id {
            self.last_focused_by_region_id
                .set(&current_region_id, node_id.to_string());
            region_id = self
                .regions
                .get(&current_region_id)
                .and_then(|record| record.region.parent_region_id.clone());
        }
    }

    /// The first active node of the region, else of each ancestor in turn;
    /// stops at a region outside the active layer.
    fn resolve_recovery_focus(&self, region_id: &str) -> Option<String> {
        let mut current_region_id = Some(region_id.to_string());

        while let Some(region_id) = current_region_id {
            let region = self.regions.get(&region_id)?;

            if Some(region.region.layer_id.as_str()) != self.active_layer_id() {
                return None;
            }

            if let Some(recovery_node_id) =
                self.get_boundary_node_in_region(&region_id, FocusBoundary::First)
            {
                return Some(recovery_node_id);
            }

            current_region_id = region.region.parent_region_id.clone();
        }

        None
    }

    /// The first node of the active layer's root region, else of any
    /// top-level region of the layer (registration order), else the first
    /// active node of the layer.
    fn resolve_first_available_focus(&self) -> Option<String> {
        let active_layer_id = self.active_layer_id();
        let active_layer = active_layer_id.and_then(|layer_id| self.layers.get(layer_id));

        if let Some(root_region_id) =
            active_layer.and_then(|layer| layer.layer.root_region_id.as_deref())
            && self.regions.contains_key(root_region_id)
            && let Some(node_id) =
                self.get_boundary_node_in_region(root_region_id, FocusBoundary::First)
        {
            return Some(node_id);
        }

        for record in self.regions.values() {
            if Some(record.region.layer_id.as_str()) != active_layer_id
                || record.region.parent_region_id.is_some()
            {
                continue;
            }

            if let Some(node_id) =
                self.get_boundary_node_in_region(&record.region.id, FocusBoundary::First)
            {
                return Some(node_id);
            }
        }

        self.nodes
            .values()
            .find(|node| {
                Some(node.layer_id.as_str()) == active_layer_id && self.is_node_active(&node.id)
            })
            .map(|node| node.id.clone())
    }

    /// Asks the node's region, then each ancestor, for the next node in the
    /// direction.
    fn move_focus_by_tree(
        &mut self,
        current_node_id: &str,
        direction: FocusDirection,
        geometry: &dyn Geometry,
    ) -> Option<String> {
        let current_node = self.nodes.get(current_node_id)?;
        let mut current_region_id = Some(current_node.region_id.clone());

        while let Some(region_id) = current_region_id {
            let Some(current_region) = self.regions.get(&region_id) else {
                break;
            };

            if Some(current_region.region.layer_id.as_str()) != self.active_layer_id() {
                break;
            }

            let parent_region_id = current_region.region.parent_region_id.clone();

            if let Some(next_node_id) =
                self.get_next_node_in_region(&region_id, current_node_id, direction, geometry)
            {
                return self.set_focus(&next_node_id);
            }

            current_region_id = parent_region_id;
        }

        None
    }

    /// A linear step through the region's children (skipping children that
    /// resolve to no node), or grid scoring.
    fn get_next_node_in_region(
        &self,
        region_id: &str,
        current_node_id: &str,
        direction: FocusDirection,
        geometry: &dyn Geometry,
    ) -> Option<String> {
        let region = self.regions.get(region_id)?;

        if Some(region.region.layer_id.as_str()) != self.active_layer_id() {
            return None;
        }

        if region.region.orientation == FocusOrientation::Grid {
            return self.get_next_node_in_grid_region(
                region_id,
                current_node_id,
                direction,
                geometry,
            );
        }

        if !does_direction_match_orientation(direction, region.region.orientation) {
            return None;
        }

        let children = self.children_of(region_id);
        let current_target = self.get_direct_child_target_for_node(region_id, current_node_id)?;
        let current_index = children.iter().position(|child| *child == current_target)?;
        let step = get_direction_step(direction);
        let mut index = current_index as isize + step;

        while index >= 0 && (index as usize) < children.len() {
            if let Some(candidate_node_id) =
                self.resolve_target_to_node(&children[index as usize], direction)
            {
                return Some(candidate_node_id);
            }

            index += step;
        }

        None
    }

    /// Among the region's other children that lie fully past the current one
    /// in the direction, pick the largest cross-axis overlap, then the
    /// smallest gap, then the closest centre; remaining ties keep child
    /// order.
    fn get_next_node_in_grid_region(
        &self,
        region_id: &str,
        current_node_id: &str,
        direction: FocusDirection,
        geometry: &dyn Geometry,
    ) -> Option<String> {
        let children = self.children_of(region_id);
        let current_target = self.get_direct_child_target_for_node(region_id, current_node_id)?;
        let current_rect = self.get_target_rect(&current_target, geometry)?;

        let mut candidates: Vec<(String, GridCandidateScore)> = children
            .iter()
            .filter(|child| **child != current_target)
            .filter_map(|child| {
                let node_id = self.resolve_target_to_node(child, direction)?;
                let rect = self.get_target_rect(child, geometry)?;
                let score = get_grid_candidate_score(&current_rect, &rect, direction)?;

                Some((node_id, score))
            })
            .collect();

        js_sort_by(&mut candidates, |a, b| {
            if a.1.overlap != b.1.overlap {
                return b.1.overlap - a.1.overlap;
            }

            if a.1.primary != b.1.primary {
                return a.1.primary - b.1.primary;
            }

            a.1.cross - b.1.cross
        });

        candidates.into_iter().next().map(|(node_id, _)| node_id)
    }

    /// A node's rect; a region's own rect, falling back to the rect of its
    /// first focusable node.
    fn get_target_rect(&self, target: &FocusTarget, geometry: &dyn Geometry) -> Option<Rect> {
        if target.kind == TargetType::Node {
            self.nodes.get(&target.id)?;
            return geometry.node_rect(&target.id);
        }

        if self.regions.contains_key(&target.id)
            && let Some(region_rect) = geometry.region_rect(&target.id)
        {
            return Some(region_rect);
        }

        let fallback_node_id =
            self.get_boundary_node_in_region(&target.id, FocusBoundary::First)?;

        geometry.node_rect(&fallback_node_id)
    }

    /// The node a child target stands for: the node itself when it can take
    /// the focus, or a region's entry node.
    fn resolve_target_to_node(
        &self,
        target: &FocusTarget,
        direction: FocusDirection,
    ) -> Option<String> {
        if target.kind == TargetType::Node {
            return (self.is_node_in_active_layer(&target.id) && self.is_node_active(&target.id))
                .then(|| target.id.clone());
        }

        self.get_entry_node_for_region(&target.id, direction, &SetFocusRegionOptions::default())
    }

    /// The node an override target sends the focus to, if any.
    fn resolve_override_target_to_node(
        &self,
        target: &FocusOverrideTarget,
        direction: FocusDirection,
    ) -> Option<String> {
        match target {
            FocusOverrideTarget::Item { item_id } => self.resolve_item_override_target(item_id),
            FocusOverrideTarget::Block => None,
            FocusOverrideTarget::Region {
                region_id,
                entry_direction,
                initial_focus_id,
                prefer_remembered_focus,
            } => self.resolve_region_override_target(
                region_id,
                entry_direction.unwrap_or(direction),
                &SetFocusRegionOptions {
                    initial_focus_id: initial_focus_id.clone(),
                    prefer_remembered_focus: *prefer_remembered_focus,
                },
            ),
        }
    }

    /// The item, when it is registered, in the active layer and active.
    fn resolve_item_override_target(&self, item_id: &str) -> Option<String> {
        if !self.nodes.contains_key(item_id) {
            return None;
        }

        if !self.is_node_in_active_layer(item_id) {
            return None;
        }

        if !self.is_node_active(item_id) {
            return None;
        }

        Some(item_id.to_string())
    }

    /// The region's entry node, when the region is registered and in the
    /// active layer.
    fn resolve_region_override_target(
        &self,
        region_id: &str,
        direction: FocusDirection,
        options: &SetFocusRegionOptions,
    ) -> Option<String> {
        if !self.regions.contains_key(region_id) {
            return None;
        }

        if !self.is_region_in_active_layer(region_id) {
            return None;
        }

        self.get_entry_node_for_region(region_id, direction, options)
    }

    /// The remembered node (unless `prefer_remembered_focus` is
    /// `Some(false)`), else `initial_focus_id`, else the boundary node for the
    /// entry direction (`right`/`down` enter at the first node, `left`/`up` at
    /// the last).
    fn get_entry_node_for_region(
        &self,
        region_id: &str,
        direction: FocusDirection,
        options: &SetFocusRegionOptions,
    ) -> Option<String> {
        if !self.is_region_in_active_layer(region_id) {
            return None;
        }

        let remembered_node_id = if options.prefer_remembered_focus == Some(false) {
            None
        } else {
            self.last_focused_by_region_id.get(region_id)
        };

        if let Some(remembered_node_id) = remembered_node_id
            && self.nodes.contains_key(remembered_node_id)
            && self.is_node_active(remembered_node_id)
            && self.is_node_within_region(remembered_node_id, region_id)
            && self.is_node_in_active_layer(remembered_node_id)
        {
            return Some(remembered_node_id.clone());
        }

        if let Some(initial_focus_id) = options.initial_focus_id.as_deref()
            && self.nodes.contains_key(initial_focus_id)
            && self.is_node_active(initial_focus_id)
            && self.is_node_within_region(initial_focus_id, region_id)
            && self.is_node_in_active_layer(initial_focus_id)
        {
            return Some(initial_focus_id.to_string());
        }

        self.get_boundary_node_in_region(region_id, get_boundary_for_entry_direction(direction))
    }

    /// Depth-first search for the first (or last) active node of the
    /// region.
    fn get_boundary_node_in_region(
        &self,
        region_id: &str,
        boundary: FocusBoundary,
    ) -> Option<String> {
        let region = self.regions.get(region_id)?;

        if Some(region.region.layer_id.as_str()) != self.active_layer_id() {
            return None;
        }

        let children = self.children_of(region_id);
        let ordered_children: Box<dyn Iterator<Item = &FocusTarget> + '_> = match boundary {
            FocusBoundary::First => Box::new(children.iter()),
            FocusBoundary::Last => Box::new(children.iter().rev()),
        };

        for child in ordered_children {
            match child.kind {
                TargetType::Node => {
                    if self.is_node_in_active_layer(&child.id) && self.is_node_active(&child.id) {
                        return Some(child.id.clone());
                    }
                }
                TargetType::Region => {
                    if let Some(descendant_node_id) =
                        self.get_boundary_node_in_region(&child.id, boundary)
                    {
                        return Some(descendant_node_id);
                    }
                }
            }
        }

        None
    }

    /// The child of `region_id` that is, or contains, the node.
    fn get_direct_child_target_for_node(
        &self,
        region_id: &str,
        node_id: &str,
    ) -> Option<FocusTarget> {
        let node = self.nodes.get(node_id)?;

        if node.region_id == region_id {
            return Some(FocusTarget::node(node_id));
        }

        let mut current_region_id = Some(node.region_id.clone());

        while let Some(candidate_region_id) = current_region_id {
            let current_region = self.regions.get(&candidate_region_id)?;

            if current_region.region.parent_region_id.as_deref() == Some(region_id) {
                return Some(FocusTarget::region(&candidate_region_id));
            }

            current_region_id = current_region.region.parent_region_id.clone();
        }

        None
    }

    /// Whether the node's region is `region_id` or nested in it.
    pub fn is_node_within_region(&self, node_id: &str, region_id: &str) -> bool {
        let Some(node) = self.nodes.get(node_id) else {
            return false;
        };

        let mut current_region_id = Some(node.region_id.as_str());

        while let Some(candidate_region_id) = current_region_id {
            if candidate_region_id == region_id {
                return true;
            }

            current_region_id = self
                .regions
                .get(candidate_region_id)
                .and_then(|record| record.region.parent_region_id.as_deref());
        }

        false
    }

    /// Whether the node is in the layer.
    fn is_node_in_layer(&self, node_id: &str, layer_id: &str) -> bool {
        self.nodes
            .get(node_id)
            .is_some_and(|node| node.layer_id == layer_id)
    }

    /// Whether the node is in the active layer.
    fn is_node_in_active_layer(&self, node_id: &str) -> bool {
        self.active_layer_id()
            .is_some_and(|layer_id| self.is_node_in_layer(node_id, layer_id))
    }

    /// Whether the region is in the layer.
    fn is_region_in_layer(&self, region_id: &str, layer_id: &str) -> bool {
        self.regions
            .get(region_id)
            .is_some_and(|record| record.region.layer_id == layer_id)
    }

    /// Whether the region is in the active layer.
    fn is_region_in_active_layer(&self, region_id: &str) -> bool {
        self.active_layer_id()
            .is_some_and(|layer_id| self.is_region_in_layer(region_id, layer_id))
    }

    /// The region's children (empty when it has none).
    fn children_of(&self, region_id: &str) -> &[FocusTarget] {
        self.region_children
            .get(region_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The ordered direct children of a region as `(is_region, id)` pairs
    /// (a debug and inspection aid).
    pub fn region_child_ids(&self, region_id: &str) -> Vec<(bool, String)> {
        self.children_of(region_id)
            .iter()
            .map(|child| (child.kind == TargetType::Region, child.id.clone()))
            .collect()
    }

    /// Queues a [`NavWarning::InvalidOverride`].
    fn warn_invalid_override(
        &mut self,
        source_type: OverrideSourceType,
        source_id: &str,
        direction: FocusDirection,
        target: &FocusOverrideTarget,
    ) {
        let reason = self.get_override_failure_reason(target, direction);

        self.push_warning(NavWarning::InvalidOverride {
            source_type,
            source_id: source_id.to_string(),
            direction,
            target: target.clone(),
            reason,
            active_layer_id: self.active_layer_id().map(str::to_string),
            current_focus_id: self.current_focus_id.clone(),
        });
    }

    /// Why an override did not resolve, for the warning.
    fn get_override_failure_reason(
        &self,
        target: &FocusOverrideTarget,
        direction: FocusDirection,
    ) -> String {
        match target {
            FocusOverrideTarget::Block => "direction is explicitly blocked".to_string(),
            FocusOverrideTarget::Item { item_id } => {
                if !self.nodes.contains_key(item_id) {
                    return format!("item target \"{item_id}\" is not registered");
                }

                if !self.is_node_in_active_layer(item_id) {
                    return format!("item target \"{item_id}\" is outside the active layer");
                }

                if !self.is_node_active(item_id) {
                    return format!("item target \"{item_id}\" is not active");
                }

                format!("item target \"{item_id}\" could not be focused")
            }
            FocusOverrideTarget::Region {
                region_id,
                entry_direction,
                initial_focus_id,
                prefer_remembered_focus,
            } => {
                if !self.regions.contains_key(region_id) {
                    return format!("region target \"{region_id}\" is not registered");
                }

                if !self.is_region_in_active_layer(region_id) {
                    return format!("region target \"{region_id}\" is outside the active layer");
                }

                let resolved_node_id = self.get_entry_node_for_region(
                    region_id,
                    entry_direction.unwrap_or(direction),
                    &SetFocusRegionOptions {
                        initial_focus_id: initial_focus_id.clone(),
                        prefer_remembered_focus: *prefer_remembered_focus,
                    },
                );

                if resolved_node_id.is_none() {
                    return format!("region target \"{region_id}\" has no active entry node");
                }

                format!("region target \"{region_id}\" could not be focused")
            }
        }
    }
}

/// `None` when the candidate does not lie fully past the current rect in the
/// direction (`primary < 0`).
fn get_grid_candidate_score(
    current_rect: &Rect,
    candidate_rect: &Rect,
    direction: FocusDirection,
) -> Option<GridCandidateScore> {
    let (current_center_x, current_center_y) = current_rect.center();
    let (candidate_center_x, candidate_center_y) = candidate_rect.center();

    let (primary, overlap, cross) = match direction {
        FocusDirection::Left => (
            current_rect.left() - candidate_rect.right(),
            get_axis_overlap(
                current_rect.top(),
                current_rect.bottom(),
                candidate_rect.top(),
                candidate_rect.bottom(),
            ),
            (current_center_y - candidate_center_y).abs(),
        ),
        FocusDirection::Right => (
            candidate_rect.left() - current_rect.right(),
            get_axis_overlap(
                current_rect.top(),
                current_rect.bottom(),
                candidate_rect.top(),
                candidate_rect.bottom(),
            ),
            (current_center_y - candidate_center_y).abs(),
        ),
        FocusDirection::Up => (
            current_rect.top() - candidate_rect.bottom(),
            get_axis_overlap(
                current_rect.left(),
                current_rect.right(),
                candidate_rect.left(),
                candidate_rect.right(),
            ),
            (current_center_x - candidate_center_x).abs(),
        ),
        FocusDirection::Down => (
            candidate_rect.top() - current_rect.bottom(),
            get_axis_overlap(
                current_rect.left(),
                current_rect.right(),
                candidate_rect.left(),
                candidate_rect.right(),
            ),
            (current_center_x - candidate_center_x).abs(),
        ),
    };

    if primary < 0.0 {
        return None;
    }

    Some(GridCandidateScore {
        overlap,
        primary,
        cross,
    })
}

/// The length of the overlap of two ranges, `0` when they do not overlap.
fn get_axis_overlap(start_a: f64, end_a: f64, start_b: f64, end_b: f64) -> f64 {
    js_max(0.0, js_min(end_a, end_b) - js_max(start_a, start_b))
}

/// The smaller of two values, propagating `NaN` (unlike `f64::min`).
pub(crate) fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// The larger of two values, propagating `NaN` (unlike `f64::max`).
pub(crate) fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// Whether `direction` moves along the orientation: up/down in a vertical
/// region, left/right in a horizontal one.
fn does_direction_match_orientation(
    direction: FocusDirection,
    orientation: FocusOrientation,
) -> bool {
    let is_vertical_direction =
        direction == FocusDirection::Up || direction == FocusDirection::Down;

    if is_vertical_direction {
        orientation == FocusOrientation::Vertical
    } else {
        orientation == FocusOrientation::Horizontal
    }
}

/// `-1` for up and left, `1` for down and right.
fn get_direction_step(direction: FocusDirection) -> isize {
    if direction == FocusDirection::Up || direction == FocusDirection::Left {
        -1
    } else {
        1
    }
}

/// The boundary a region is entered at when moving in `direction`:
/// `right`/`down` enter at the first node, `left`/`up` at the last.
fn get_boundary_for_entry_direction(direction: FocusDirection) -> FocusBoundary {
    if direction == FocusDirection::Right || direction == FocusDirection::Down {
        FocusBoundary::First
    } else {
        FocusBoundary::Last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_keep_their_order_as_they_come_and_go() {
        let mut nav = NavigationService::new();
        let region = RegionRegistration::new("list", FocusOrientation::Vertical);
        nav.register_region(region).unwrap();
        let add = |nav: &mut NavigationService, id: &str, order: Option<f64>| {
            let mut node = NodeRegistration::new(id, "list");
            node.navigation_order = order;
            nav.register_navigation_node(node).unwrap();
        };
        let order = |nav: &NavigationService| {
            let children = &nav.region_children["list"];
            children.iter().map(|c| c.id.clone()).collect::<Vec<_>>()
        };
        for (id, at) in [("a", None), ("b", None), ("z", Some(2.)), ("c", None)] {
            add(&mut nav, id, at);
        }
        add(&mut nav, "y", Some(1.));
        assert_eq!(order(&nav), ["y", "z", "a", "b", "c"]);
        // one that comes back is the last one added
        nav.unregister_navigation_node("a");
        nav.unregister_navigation_node("z");
        add(&mut nav, "z", Some(2.));
        add(&mut nav, "a", None);
        assert_eq!(order(&nav), ["y", "z", "b", "c", "a"]);
    }
}
