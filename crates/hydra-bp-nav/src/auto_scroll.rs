//! Auto-scroll: the scrolls that bring the focused node into view.
//!
//! [`scroll_navigation_into_view`] reads rects and scroll metrics through
//! [`Geometry`] and returns the scroll(s) to perform as [`ScrollRequest`]
//! data; the caller owns the animation loop and can use
//! [`ScrollRequest::position_at`] for the easing.
//!
//! Scroll target per region mode ([`resolve_region_auto_scroll_mode`]):
//!
//! * `Item`: the focused node's rect.
//! * `Region`: the region's scroll anchor (explicit anchor, else the region
//!   element); falls back to the item when the region has no element.
//! * `Row`: the union rect of the visual row the node sits in, among the
//!   active nodes registered directly in the region.
//! * `Auto` / unset: `Row` for grids, `Region` for a horizontal region whose
//!   parent is vertical, otherwise `Item`.
//!
//! The target is centred when it differs from the previous focus's target
//! (other container or other key) and merely kept inside the safe margin
//! otherwise. When the region's anchor scrolls in a different container than
//! the target, that outer container gets a second request.

use crate::geometry::{Geometry, Rect, ScrollContainer, ScrollSubject};
use crate::helpers::group_items_into_rows;
use crate::service::{
    FocusAutoScrollMode, FocusNode, FocusOrientation, FocusRegion, NavigationNodeState, js_max,
    js_min,
};

/// The margin kept between the target and the container's edges (shrunk in
/// small containers, see [`get_safe_margin`]).
pub const SAFE_SCROLL_MARGIN: f64 = 96.0;

/// Items whose tops are at most this many pixels apart share a row (same
/// value as `helpers::ROW_TOLERANCE_PX`).
pub const ROW_TOLERANCE_PX: f64 = 24.0;

/// How long a scroll animation runs (milliseconds).
pub const SCROLL_ANIMATION_DURATION: f64 = 180.0;

/// How a target is brought into view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollBehaviorMode {
    /// Scroll the minimum needed to bring the rect inside the safe margin.
    KeepVisible,
    /// Centre the rect vertically (horizontally it is only kept visible).
    PreferCenter,
}

/// The easing of the scroll animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollEasing {
    /// See [`ease_out_cubic`].
    EaseOutCubic,
}

/// A `{ left, top }` pair of scroll offsets.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollOffsets {
    pub left: f64,
    pub top: f64,
}

/// What to scroll into view, and the container it scrolls in.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedScrollTarget {
    pub container: ScrollContainer,
    pub rect: Rect,
    /// `item:<node id>`, `region:<region id>`, `row:<region id>:<row index>`
    /// or `region-ancestor:<region id>`.
    pub key: String,
}

/// One scroll animation of a container.
///
/// To apply it: cancel any animation running on the container; if
/// [`ScrollRequest::is_noop`] stop there; otherwise animate from `from` to
/// `target` over `duration_ms` with `easing`, restarting from the offsets
/// the container has at that moment.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollRequest {
    pub container_id: String,
    pub key: String,
    pub behavior_mode: ScrollBehaviorMode,
    /// The container's offsets when the request was computed.
    pub from: ScrollOffsets,
    pub target: ScrollOffsets,
    pub duration_ms: f64,
    pub easing: ScrollEasing,
}

impl ScrollRequest {
    /// No distance to cover: cancelling the running animation is all there
    /// is to do.
    pub fn is_noop(&self) -> bool {
        self.target.left - self.from.left == 0.0 && self.target.top - self.from.top == 0.0
    }

    /// The offsets `elapsed_ms` after the animation started, and whether it
    /// is finished (the final frame lands exactly on `target`).
    pub fn position_at(&self, elapsed_ms: f64) -> (ScrollOffsets, bool) {
        animated_scroll_position(self.from, self.target, elapsed_ms)
    }
}

/// `1 - (1 - progress)^3`: fast start, slow end.
pub fn ease_out_cubic(progress: f64) -> f64 {
    1.0 - (1.0 - progress).powi(3)
}

/// `min(max(value, min), max)`.
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    js_min(js_max(value, min), max)
}

/// [`ScrollRequest::position_at`] for arbitrary endpoints.
pub fn animated_scroll_position(
    start: ScrollOffsets,
    target: ScrollOffsets,
    elapsed_ms: f64,
) -> (ScrollOffsets, bool) {
    let progress = clamp(elapsed_ms / SCROLL_ANIMATION_DURATION, 0.0, 1.0);

    if progress < 1.0 {
        let eased_progress = ease_out_cubic(progress);

        return (
            ScrollOffsets {
                left: start.left + (target.left - start.left) * eased_progress,
                top: start.top + (target.top - start.top) * eased_progress,
            },
            false,
        );
    }

    (target, true)
}

/// [`SAFE_SCROLL_MARGIN`], shrunk so that the two margins never meet in a
/// small container. Returns `(x, y)`.
pub fn get_safe_margin(container_rect: &Rect) -> (f64, f64) {
    (
        js_min(
            SAFE_SCROLL_MARGIN,
            js_max(0.0, container_rect.width / 2.0 - 1.0),
        ),
        js_min(
            SAFE_SCROLL_MARGIN,
            js_max(0.0, container_rect.height / 2.0 - 1.0),
        ),
    )
}

/// The union of the rects.
fn to_row_rect(rects: &[Rect]) -> Rect {
    let top = rects.iter().map(Rect::top).fold(f64::INFINITY, js_min);
    let right = rects
        .iter()
        .map(Rect::right)
        .fold(f64::NEG_INFINITY, js_max);
    let bottom = rects
        .iter()
        .map(Rect::bottom)
        .fold(f64::NEG_INFINITY, js_max);
    let left = rects.iter().map(Rect::left).fold(f64::INFINITY, js_min);

    Rect::new(left, top, right - left, bottom - top)
}

/// The offsets that bring the rect inside the safe margin with the least
/// scrolling.
pub fn get_keep_visible_target(rect: &Rect, container: &ScrollContainer) -> ScrollOffsets {
    let container_rect = &container.rect;
    let (safe_margin_x, safe_margin_y) = get_safe_margin(container_rect);

    let safe_top = container_rect.top() + safe_margin_y;
    let safe_bottom = container_rect.bottom() - safe_margin_y;
    let safe_left = container_rect.left() + safe_margin_x;
    let safe_right = container_rect.right() - safe_margin_x;

    let mut delta_y = 0.0;
    let mut delta_x = 0.0;

    if rect.top() < safe_top {
        delta_y = rect.top() - safe_top;
    } else if rect.bottom() > safe_bottom {
        delta_y = rect.bottom() - safe_bottom;
    }

    if rect.left() < safe_left {
        delta_x = rect.left() - safe_left;
    } else if rect.right() > safe_right {
        delta_x = rect.right() - safe_right;
    }

    let max_top = js_max(0.0, container.scroll_height - container.client_height);
    let max_left = js_max(0.0, container.scroll_width - container.client_width);

    ScrollOffsets {
        left: clamp(container.scroll_left + delta_x, 0.0, max_left),
        top: clamp(container.scroll_top + delta_y, 0.0, max_top),
    }
}

/// Vertically centres the rect in the container (or aligns its top to the
/// safe margin when it is taller than the space between the margins);
/// horizontally behaves like keep-visible.
pub fn get_prefer_center_target(rect: &Rect, container: &ScrollContainer) -> ScrollOffsets {
    let container_rect = &container.rect;
    let (_, safe_margin_y) = get_safe_margin(container_rect);
    let max_top = js_max(0.0, container.scroll_height - container.client_height);
    let max_left = js_max(0.0, container.scroll_width - container.client_width);

    let current_rect_height = rect.height;
    let available_height = js_max(0.0, container_rect.height - safe_margin_y * 2.0);
    let (_, current_center_y) = rect.center();
    let (_, container_center_y) = container_rect.center();

    let top = if current_rect_height >= available_height {
        container.scroll_top + (rect.top() - container_rect.top()) - safe_margin_y
    } else {
        container.scroll_top + (current_center_y - container_center_y)
    };

    let horizontal_target = get_keep_visible_target(rect, container);

    ScrollOffsets {
        left: clamp(horizontal_target.left, 0.0, max_left),
        top: clamp(top, 0.0, max_top),
    }
}

/// The auto-scroll mode of a region. Never returns `Auto`.
pub fn resolve_region_auto_scroll_mode(
    region: &FocusRegion,
    parent_region: Option<&FocusRegion>,
) -> FocusAutoScrollMode {
    if let Some(mode) = region.auto_scroll_mode
        && mode != FocusAutoScrollMode::Auto
    {
        return mode;
    }

    if region.orientation == FocusOrientation::Grid {
        return FocusAutoScrollMode::Row;
    }

    if region.orientation == FocusOrientation::Horizontal
        && parent_region.is_some_and(|parent| parent.orientation == FocusOrientation::Vertical)
    {
        return FocusAutoScrollMode::Region;
    }

    FocusAutoScrollMode::Item
}

/// The region's anchor with its rect and scroll container: the explicit
/// scroll anchor when there is one, else the region element.
fn resolve_region_anchor(
    region: &FocusRegion,
    geometry: &dyn Geometry,
) -> Option<(Rect, ScrollContainer)> {
    if let Some(rect) = geometry.region_scroll_anchor_rect(&region.id) {
        let container = geometry.scroll_container(ScrollSubject::RegionScrollAnchor(&region.id))?;
        return Some((rect, container));
    }

    let rect = geometry.region_rect(&region.id)?;
    let container = geometry.scroll_container(ScrollSubject::Region(&region.id))?;

    Some((rect, container))
}

/// The union rect of the visual row the node sits in.
fn resolve_row_target(
    node: &FocusNode,
    region: &FocusRegion,
    nodes: &[&FocusNode],
    geometry: &dyn Geometry,
) -> Option<ResolvedScrollTarget> {
    geometry.node_rect(&node.id)?;

    let container = geometry.scroll_container(ScrollSubject::Node(&node.id))?;
    let row_items: Vec<(&str, Rect)> = nodes
        .iter()
        .filter(|candidate| {
            candidate.region_id == region.id
                && candidate.navigation_state == NavigationNodeState::Active
        })
        .filter_map(|candidate| {
            geometry
                .node_rect(&candidate.id)
                .map(|rect| (candidate.id.as_str(), rect))
        })
        .collect();

    if row_items.is_empty() {
        return None;
    }

    let rows = group_items_into_rows(row_items, |item| item.1.top(), |item| item.1.left());
    let current_row_index = rows
        .iter()
        .position(|row| row.iter().any(|item| item.0 == node.id))?;
    let row_rects: Vec<Rect> = rows[current_row_index].iter().map(|item| item.1).collect();

    Some(ResolvedScrollTarget {
        container,
        rect: to_row_rect(&row_rects),
        key: format!("row:{}:{}", region.id, current_row_index),
    })
}

/// What should be scrolled into view for a node.
pub fn resolve_scroll_target(
    node: &FocusNode,
    nodes: &[&FocusNode],
    regions: &[FocusRegion],
    geometry: &dyn Geometry,
) -> Option<ResolvedScrollTarget> {
    let current_region = find_region(regions, &node.region_id)?;
    let parent_region = current_region
        .parent_region_id
        .as_deref()
        .and_then(|parent_region_id| find_region(regions, parent_region_id));
    let auto_scroll_mode = resolve_region_auto_scroll_mode(current_region, parent_region);

    if auto_scroll_mode == FocusAutoScrollMode::Row
        && let Some(row_target) = resolve_row_target(node, current_region, nodes, geometry)
    {
        return Some(row_target);
    }

    if auto_scroll_mode == FocusAutoScrollMode::Region
        && let Some((rect, container)) = resolve_region_anchor(current_region, geometry)
    {
        return Some(ResolvedScrollTarget {
            container,
            rect,
            key: format!("region:{}", current_region.id),
        });
    }

    let rect = geometry.node_rect(&node.id)?;
    let container = geometry.scroll_container(ScrollSubject::Node(&node.id))?;

    Some(ResolvedScrollTarget {
        container,
        rect,
        key: format!("item:{}", node.id),
    })
}

/// The node's region anchor, when it scrolls in a different container than
/// `target`.
pub fn resolve_ancestor_scroll_target(
    target: &ResolvedScrollTarget,
    node: &FocusNode,
    regions: &[FocusRegion],
    geometry: &dyn Geometry,
) -> Option<ResolvedScrollTarget> {
    let region = find_region(regions, &node.region_id)?;
    let (rect, container) = resolve_region_anchor(region, geometry)?;

    if container.id == target.container.id {
        return None;
    }

    Some(ResolvedScrollTarget {
        container,
        rect,
        key: format!("region-ancestor:{}", region.id),
    })
}

/// Centre the target when it differs from the previous focus's target
/// (other container or other key); otherwise only keep it visible.
pub fn get_scroll_behavior_mode(
    current_target: &ResolvedScrollTarget,
    previous_target: Option<&ResolvedScrollTarget>,
) -> ScrollBehaviorMode {
    let Some(previous_target) = previous_target else {
        return ScrollBehaviorMode::PreferCenter;
    };

    if current_target.container.id != previous_target.container.id {
        return ScrollBehaviorMode::PreferCenter;
    }

    if current_target.key != previous_target.key {
        return ScrollBehaviorMode::PreferCenter;
    }

    ScrollBehaviorMode::KeepVisible
}

/// The last region with the id.
fn find_region<'a>(regions: &'a [FocusRegion], region_id: &str) -> Option<&'a FocusRegion> {
    regions.iter().rev().find(|region| region.id == region_id)
}

fn to_request(target: &ResolvedScrollTarget, behavior_mode: ScrollBehaviorMode) -> ScrollRequest {
    let offsets = match behavior_mode {
        ScrollBehaviorMode::PreferCenter => {
            get_prefer_center_target(&target.rect, &target.container)
        }
        ScrollBehaviorMode::KeepVisible => get_keep_visible_target(&target.rect, &target.container),
    };

    ScrollRequest {
        container_id: target.container.id.clone(),
        key: target.key.clone(),
        behavior_mode,
        from: ScrollOffsets {
            left: target.container.scroll_left,
            top: target.container.scroll_top,
        },
        target: offsets,
        duration_ms: SCROLL_ANIMATION_DURATION,
        easing: ScrollEasing::EaseOutCubic,
    }
}

/// The scrolls to run after the focus moved from `previous_focus_id` to
/// `current_focus_id`. Returns zero, one (the target's container) or two
/// (plus the region anchor's outer container) requests, in the order to
/// start them. Both are computed from the same geometry.
pub fn scroll_navigation_into_view(
    current_focus_id: Option<&str>,
    previous_focus_id: Option<&str>,
    nodes: &[&FocusNode],
    regions: &[FocusRegion],
    geometry: &dyn Geometry,
) -> Vec<ScrollRequest> {
    let mut requests = Vec::new();

    let Some(current_focus_id) = current_focus_id else {
        return requests;
    };

    let find_node = |id: &str| nodes.iter().rev().find(|node| node.id == id);

    let Some(current_node) = find_node(current_focus_id) else {
        return requests;
    };

    if geometry.node_rect(&current_node.id).is_none() {
        return requests;
    }

    if geometry.suppresses_auto_scroll(&current_node.id) {
        return requests;
    }

    let Some(current_target) = resolve_scroll_target(current_node, nodes, regions, geometry) else {
        return requests;
    };

    let previous_node = previous_focus_id.and_then(find_node);
    let previous_target =
        previous_node.and_then(|node| resolve_scroll_target(node, nodes, regions, geometry));

    let behavior_mode = get_scroll_behavior_mode(&current_target, previous_target.as_ref());

    requests.push(to_request(&current_target, behavior_mode));

    let Some(current_ancestor_target) =
        resolve_ancestor_scroll_target(&current_target, current_node, regions, geometry)
    else {
        return requests;
    };

    let previous_ancestor_target = match (previous_node, previous_target.as_ref()) {
        (Some(previous_node), Some(previous_target)) => {
            resolve_ancestor_scroll_target(previous_target, previous_node, regions, geometry)
        }
        _ => None,
    };

    let ancestor_behavior_mode =
        get_scroll_behavior_mode(&current_ancestor_target, previous_ancestor_target.as_ref());

    requests.push(to_request(&current_ancestor_target, ancestor_behavior_mode));
    requests
}

/// Remembers the previously scrolled focus id between calls.
///
/// Call [`NavigationAutoScrollBridge::update`] after every change of the
/// focus, the nodes or the regions, once layout for the new focus is
/// available.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavigationAutoScrollBridge {
    previous_focus_id: Option<String>,
}

impl NavigationAutoScrollBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn previous_focus_id(&self) -> Option<&str> {
        self.previous_focus_id.as_deref()
    }

    /// With no focus it forgets the previous id; otherwise it computes the
    /// scrolls and records the current id as the previous one.
    pub fn update(
        &mut self,
        current_focus_id: Option<&str>,
        nodes: &[&FocusNode],
        regions: &[FocusRegion],
        geometry: &dyn Geometry,
    ) -> Vec<ScrollRequest> {
        let Some(current_focus_id) = current_focus_id else {
            self.previous_focus_id = None;
            return Vec::new();
        };

        let requests = scroll_navigation_into_view(
            Some(current_focus_id),
            self.previous_focus_id.as_deref(),
            nodes,
            regions,
            geometry,
        );

        self.previous_focus_id = Some(current_focus_id.to_string());
        requests
    }
}
