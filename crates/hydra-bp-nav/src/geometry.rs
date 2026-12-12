//! Geometry the navigation logic reads from the UI.
//!
//! The service and helpers ask a [`Geometry`] implementation, written by the
//! UI, for element rects and scroll containers. Every coordinate is in
//! window coordinates (`f64`).

use std::collections::HashMap;

/// A rectangle as `x`/`y`/`width`/`height`, plus the derived edges.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Builds a rect from its edges.
    pub fn from_edges(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self::new(left, top, right - left, bottom - top)
    }

    /// The left edge: `min(x, x + width)`.
    pub fn left(&self) -> f64 {
        self.x.min(self.x + self.width)
    }

    /// The right edge: `max(x, x + width)`.
    pub fn right(&self) -> f64 {
        self.x.max(self.x + self.width)
    }

    /// The top edge: `min(y, y + height)`.
    pub fn top(&self) -> f64 {
        self.y.min(self.y + self.height)
    }

    /// The bottom edge: `max(y, y + height)`.
    pub fn bottom(&self) -> f64 {
        self.y.max(self.y + self.height)
    }

    /// The centre, `(left + width / 2, top + height / 2)` as `(x, y)`.
    pub fn center(&self) -> (f64, f64) {
        (
            self.left() + self.width / 2.0,
            self.top() + self.height / 2.0,
        )
    }
}

/// Which element a scroll container is being resolved for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollSubject<'a> {
    /// The node's element.
    Node(&'a str),
    /// The region's own element.
    Region(&'a str),
    /// The region's explicit scroll anchor.
    RegionScrollAnchor(&'a str),
}

/// What auto-scroll reads from a scroll container.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollContainer {
    /// Identity of the container; two subjects share a container when the ids
    /// are equal.
    pub id: String,
    /// The container's bounding rect; `(0, 0, width, height)` of the window
    /// when the subject scrolls with the window.
    pub rect: Rect,
    pub scroll_left: f64,
    pub scroll_top: f64,
    pub scroll_width: f64,
    pub scroll_height: f64,
    pub client_width: f64,
    pub client_height: f64,
}

/// Geometry lookups, implemented by the UI.
///
/// `None` from a rect method means the element is not mounted. An element
/// that is mounted but not laid out should return the zero rect.
pub trait Geometry {
    /// The bounds of the node's element.
    fn node_rect(&self, node_id: &str) -> Option<Rect>;

    /// The bounds of the region's own element.
    fn region_rect(&self, region_id: &str) -> Option<Rect>;

    /// The bounds of the region's explicit scroll anchor; `None` when the
    /// region has no explicit anchor (the region element is used instead).
    fn region_scroll_anchor_rect(&self, region_id: &str) -> Option<Rect> {
        let _ = region_id;
        None
    }

    /// The nearest scrollable ancestor of the subject's element (one whose
    /// content is larger than its client box), excluding the element itself,
    /// falling back to the window. Only used by `auto_scroll`. `None` means
    /// the subject has no element; auto-scroll then skips it.
    fn scroll_container(&self, subject: ScrollSubject<'_>) -> Option<ScrollContainer> {
        let _ = subject;
        None
    }

    /// Whether auto-scroll skips the node: its element, or an element around
    /// it, turns auto-scroll off.
    fn suppresses_auto_scroll(&self, node_id: &str) -> bool {
        let _ = node_id;
        false
    }
}

/// A table-backed [`Geometry`], for tests and for callers that snapshot their
/// layout once per frame.
#[derive(Debug, Clone, Default)]
pub struct MapGeometry {
    pub node_rects: HashMap<String, Rect>,
    pub region_rects: HashMap<String, Rect>,
    pub region_scroll_anchor_rects: HashMap<String, Rect>,
    pub node_scroll_containers: HashMap<String, ScrollContainer>,
    pub region_scroll_containers: HashMap<String, ScrollContainer>,
    pub region_scroll_anchor_containers: HashMap<String, ScrollContainer>,
    pub suppressed_nodes: Vec<String>,
}

impl MapGeometry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_node(mut self, node_id: &str, rect: Rect) -> Self {
        self.node_rects.insert(node_id.to_string(), rect);
        self
    }

    pub fn with_region(mut self, region_id: &str, rect: Rect) -> Self {
        self.region_rects.insert(region_id.to_string(), rect);
        self
    }
}

impl Geometry for MapGeometry {
    fn node_rect(&self, node_id: &str) -> Option<Rect> {
        self.node_rects.get(node_id).copied()
    }

    fn region_rect(&self, region_id: &str) -> Option<Rect> {
        self.region_rects.get(region_id).copied()
    }

    fn region_scroll_anchor_rect(&self, region_id: &str) -> Option<Rect> {
        self.region_scroll_anchor_rects.get(region_id).copied()
    }

    fn scroll_container(&self, subject: ScrollSubject<'_>) -> Option<ScrollContainer> {
        match subject {
            ScrollSubject::Node(id) => self.node_scroll_containers.get(id).cloned(),
            ScrollSubject::Region(id) => self.region_scroll_containers.get(id).cloned(),
            ScrollSubject::RegionScrollAnchor(id) => {
                self.region_scroll_anchor_containers.get(id).cloned()
            }
        }
    }

    fn suppresses_auto_scroll(&self, node_id: &str) -> bool {
        self.suppressed_nodes.iter().any(|id| id == node_id)
    }
}

/// A [`Geometry`] with no elements at all (every lookup is `None`). Enough
/// for layouts without grid regions.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGeometry;

impl Geometry for NoGeometry {
    fn node_rect(&self, _node_id: &str) -> Option<Rect> {
        None
    }

    fn region_rect(&self, _region_id: &str) -> Option<Rect> {
        None
    }
}
