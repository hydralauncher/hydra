//! Big Picture's focus and navigation system on GPUI.
//!
//! The logic is `hydra-bp-nav` (the navigation service, the action
//! services, the input-mode store, the history store and the auto-scroll
//! geometry). This module drives it from the window:
//!
//! - `mod.rs`: the singletons and the registrations. GPUI rebuilds its
//!   elements every frame, so a render *declares* its layers, regions and
//!   focus items (`elements.rs`); `commit` (run from the root's last
//!   element, once the whole tree is laid out) turns the difference from
//!   the previous frame into service calls, in a fixed order: removals
//!   parent first, layers before the rest, then registrations children
//!   first.
//! - `elements.rs`: the focus item, the three focus groups, the navigation
//!   layer, and the current layer and region as a scope stack.
//! - `input.rs`: the keyboard, the hold sessions, the back action, and the
//!   input interface the gamepad crate feeds.
//! - `gamepad.rs`: the controllers, wired to that input.
//! - `scroll.rs`: the focus auto-scroll's animated scrolling.
//! - `audio.rs`: the navigation sounds.

pub mod audio;
pub mod cursor;
pub mod elements;
pub mod gamepad;
pub mod input;
pub mod scroll;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{App, Bounds, Pixels, Window};
use hydra_analytics::Input;
use hydra_bp_nav::input_mode::{InputMode, InputModeStore};
use hydra_bp_nav::item_actions::{
    ClickableTargets, FocusItemActions, FocusItemActionsMeta, ItemActionTrigger,
    NavigationItemActionsService,
};
use hydra_bp_nav::screen_actions::{
    NavigationScreenActionsService, ScreenActionDefinition, ScreenActionTrigger, ScreenActions,
};
use hydra_bp_nav::{
    FocusAutoScrollMode, FocusDirection, FocusOrientation, FocusOverrides, Geometry,
    LayerRegistration, NavigationNodeState, NavigationService, NodeRegistration, NodeUpdates, Rect,
    RegionRegistration, RegionUpdates, ScrollContainer, ScrollSubject, SetFocusRegionOptions,
};

use crate::analytics_names::{self, Found};
use crate::services::analytics;

pub use hydra_bp_nav::helpers::get_item_focus_target;
pub use hydra_bp_nav::layout;
pub use hydra_bp_nav::{FocusOverrideTarget, ROOT_NAVIGATION_LAYER_ID};

/// An action handler. It runs after the navigation state is released, so
/// it may call back in.
#[derive(Clone)]
pub struct Handler(pub Rc<dyn Fn(&mut Window, &mut App)>);

impl Handler {
    pub fn new(f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Handler(Rc::new(f))
    }
}

pub type ItemActions = FocusItemActions<Handler>;
pub type ScreenActionSet = ScreenActions<Handler>;

/// A layer declared this frame.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LayerDecl {
    pub id: String,
    pub root_region_id: Option<String>,
    pub initial_focus_id: Option<String>,
    pub initial_focus_region_id: Option<String>,
    pub restore_focus_on_unmount: bool,
    /// The layer has an id of its own (not a generated one).
    pub persistent: bool,
}

/// A region declared this frame (a focus group).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RegionDecl {
    pub id: String,
    pub parent_region_id: Option<String>,
    pub layer_id: String,
    pub orientation: FocusOrientation,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub auto_scroll_mode: FocusAutoScrollMode,
    /// The region has an id of its own (not a generated one).
    pub persistent: bool,
    pub scroll: Option<String>,
}

/// A focus item declared this frame.
#[derive(Clone)]
pub(super) struct NodeDecl {
    pub id: String,
    pub region_id: String,
    pub layer_id: String,
    pub state: NavigationNodeState,
    pub navigation_order: Option<f64>,
    pub navigation_overrides: Option<FocusOverrides>,
    pub steal_focus_on_appear: bool,
    pub actions: ItemActions,
    /// The element's own click (the automatic primary action clicks it).
    pub click: Option<Handler>,
    /// Focusing the item doesn't auto-scroll.
    pub suppress_auto_scroll: bool,
    pub scroll: Option<String>,
    /// The item's visible text (the test script's `presstext` /
    /// `focustext`).
    pub label: Option<String>,
}

pub struct Block {
    id: String,
    nodes: Vec<NodeDecl>,
    index: HashMap<String, usize>,
}

impl Block {
    pub fn position(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    fn node(&self, id: &str) -> Option<&NodeDecl> {
        self.position(id).map(|index| &self.nodes[index])
    }
}

pub type BlockRects = Rc<dyn Fn(usize) -> Option<Bounds<Pixels>>>;

#[derive(Clone)]
pub(super) struct BlockDecl {
    pub block: Rc<Block>,
    pub rects: BlockRects,
}

impl BlockDecl {
    fn rect(&self, id: &str) -> Option<Bounds<Pixels>> {
        (self.rects)(*self.block.index.get(id)?)
    }
}

#[derive(Clone)]
pub(super) enum Decl {
    Layer(LayerDecl),
    Region(RegionDecl),
    Node(NodeDecl),
    Block(BlockDecl),
}

impl Decl {
    fn key(&self) -> (u8, &str) {
        match self {
            Decl::Layer(d) => (0, &d.id),
            Decl::Region(d) => (1, &d.id),
            Decl::Node(d) => (2, &d.id),
            Decl::Block(d) => (3, &d.block.id),
        }
    }
}

/// What the renders declared since the last commit.
#[derive(Default)]
pub(super) struct Frame {
    /// Parent first (the build order).
    pub enter: Vec<Decl>,
    /// Children first (the registration order): indexes of `enter`.
    pub exit: Vec<usize>,
    /// Screen action registrations, in declaration order.
    pub screens: Vec<(String, ScreenActionSet)>,
}

/// The layer, the region and the scroll container an element sits in.
#[derive(Clone, Default)]
pub(super) struct Scope {
    pub layer_id: Option<String>,
    pub region_id: Option<String>,
    pub scroll: Option<String>,
}

/// What `steal_focus_on_appear` remembers of an item.
#[derive(Default)]
struct NodeLife {
    was_active: bool,
    received_focus: bool,
}

/// A scroll container (a scroll area, a carousel track): where it is and the
/// handle that moves it.
pub(super) struct ScrollEntry {
    pub bounds: Bounds<Pixels>,
    pub handle: gpui::ScrollHandle,
    /// The container this one sits in.
    pub parent: Option<String>,
}

pub(super) struct NavState {
    pub service: NavigationService,
    pub item_actions: NavigationItemActionsService<Handler>,
    pub screen_actions: NavigationScreenActionsService<Handler>,
    pub keyboard_screen_actions: ScreenActionSet,
    pub input_mode: InputModeStore,
    pub history: hydra_bp_nav::history::NavigationHistoryStore,
    pub auto_scroll: hydra_bp_nav::auto_scroll::NavigationAutoScrollBridge,
    pub frame: Frame,
    pub scopes: Vec<Scope>,
    /// What is registered, as declared (in `enter` order).
    mounted: Vec<Decl>,
    blocks: Vec<BlockDecl>,
    life: HashMap<String, NodeLife>,
    /// Screen action registrations by their declared key.
    screen_ids: Vec<(String, u64)>,
    pub node_rects: HashMap<String, Bounds<Pixels>>,
    pub region_rects: HashMap<String, Bounds<Pixels>>,
    pub scrolls: HashMap<String, ScrollEntry>,
    /// The container each scroll container was declared in.
    pub scroll_parents: HashMap<String, Option<String>>,
    pub viewport: gpui::Size<Pixels>,
    /// The focus the auto-scroll effect last saw, and the lists' revision.
    scroll_seen: Option<(Option<String>, u64)>,
    pub started: Instant,
    pub pathname: String,
    pub input: input::InputState,
    /// Gamepad mode's style: the window's elements take no pointer events.
    pub gamepad_style: bool,
    /// The mode the last commit saw (to catch the switches).
    mode_seen: InputMode,
}

impl NavState {
    fn new() -> Self {
        NavState {
            service: NavigationService::new(),
            item_actions: NavigationItemActionsService::new(),
            screen_actions: NavigationScreenActionsService::new(),
            keyboard_screen_actions: ScreenActionSet::default(),
            input_mode: InputModeStore::new(),
            history: hydra_bp_nav::history::NavigationHistoryStore::new(),
            auto_scroll: hydra_bp_nav::auto_scroll::NavigationAutoScrollBridge::new(),
            frame: Frame::default(),
            scopes: Vec::new(),
            mounted: Vec::new(),
            blocks: Vec::new(),
            life: HashMap::new(),
            screen_ids: Vec::new(),
            node_rects: HashMap::new(),
            region_rects: HashMap::new(),
            scrolls: HashMap::new(),
            scroll_parents: HashMap::new(),
            viewport: gpui::Size::default(),
            scroll_seen: None,
            started: Instant::now(),
            pathname: "/".into(),
            input: input::InputState::default(),
            gamepad_style: true,
            mode_seen: InputMode::Gamepad,
        }
    }

    /// Turns the gamepad style on or off on a mode switch.
    pub fn sync_gamepad_style(&mut self) {
        let mode = self.input_mode.mode();
        if mode != self.mode_seen {
            self.mode_seen = mode;
            self.gamepad_style = mode == InputMode::Gamepad;
        }
    }

    pub fn node_rect(&self, id: &str) -> Option<Bounds<Pixels>> {
        node_rect(&self.node_rects, &self.blocks, id)
    }

    fn clickables(&self) -> Clickables<'_> {
        Clickables {
            mounted: &self.mounted,
            blocks: &self.blocks,
        }
    }

    fn mounted_node(&self, id: &str) -> Option<&NodeDecl> {
        mounted_node(&self.mounted, &self.blocks, id)
    }

    /// The snapshots' clock (milliseconds, monotonic).
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }
}

thread_local! {
    static NAV: RefCell<NavState> = RefCell::new(NavState::new());
}

/// Run `f` on the navigation state. Never call a handler inside.
pub(super) fn with<R>(f: impl FnOnce(&mut NavState) -> R) -> R {
    NAV.with(|nav| f(&mut nav.borrow_mut()))
}

/// A new Big Picture window: everything starts over.
pub fn reset() {
    NAV.with(|nav| *nav.borrow_mut() = NavState::new());
    scroll::reset();
}

pub(super) fn revision() -> u64 {
    with(|nav| nav.service.revision())
}

fn rect(bounds: &Bounds<Pixels>) -> Rect {
    Rect::new(
        f32::from(bounds.origin.x) as f64,
        f32::from(bounds.origin.y) as f64,
        f32::from(bounds.size.width) as f64,
        f32::from(bounds.size.height) as f64,
    )
}

fn node_rect(
    node_rects: &HashMap<String, Bounds<Pixels>>,
    blocks: &[BlockDecl],
    id: &str,
) -> Option<Bounds<Pixels>> {
    node_rects
        .get(id)
        .copied()
        .or_else(|| blocks.iter().find_map(|block| block.rect(id)))
}

fn mounted_node<'a>(
    mounted: &'a [Decl],
    blocks: &'a [BlockDecl],
    id: &str,
) -> Option<&'a NodeDecl> {
    mounted
        .iter()
        .find_map(|decl| match decl {
            Decl::Node(node) if node.id == id => Some(node),
            _ => None,
        })
        .or_else(|| blocks.iter().find_map(|block| block.block.node(id)))
}

/// The geometry the service reads, from what the last frame laid out.
struct FrameGeometry<'a> {
    mounted: &'a [Decl],
    blocks: &'a [BlockDecl],
    node_rects: &'a HashMap<String, Bounds<Pixels>>,
    region_rects: &'a HashMap<String, Bounds<Pixels>>,
    scrolls: &'a HashMap<String, ScrollEntry>,
    viewport: gpui::Size<Pixels>,
}

impl FrameGeometry<'_> {
    /// The container's metrics, or the window's.
    fn container(&self, id: Option<&str>) -> Option<ScrollContainer> {
        if let Some(id) = id
            && let Some(entry) = self.scrolls.get(id)
        {
            let offset = entry.handle.offset();
            let max = entry.handle.max_offset();
            let width = f32::from(entry.bounds.size.width) as f64;
            let height = f32::from(entry.bounds.size.height) as f64;
            return Some(ScrollContainer {
                id: id.to_string(),
                rect: rect(&entry.bounds),
                scroll_left: -(f32::from(offset.x) as f64),
                scroll_top: -(f32::from(offset.y) as f64),
                scroll_width: width + f32::from(max.x) as f64,
                scroll_height: height + f32::from(max.y) as f64,
                client_width: width,
                client_height: height,
            });
        }
        let width = f32::from(self.viewport.width) as f64;
        let height = f32::from(self.viewport.height) as f64;
        Some(ScrollContainer {
            id: scroll::WINDOW_CONTAINER.to_string(),
            rect: Rect::new(0.0, 0.0, width, height),
            scroll_left: 0.0,
            scroll_top: 0.0,
            scroll_width: width,
            scroll_height: height,
            client_width: width,
            client_height: height,
        })
    }
}

impl Geometry for FrameGeometry<'_> {
    fn node_rect(&self, node_id: &str) -> Option<Rect> {
        node_rect(self.node_rects, self.blocks, node_id)
            .as_ref()
            .map(rect)
    }

    fn region_rect(&self, region_id: &str) -> Option<Rect> {
        self.region_rects.get(region_id).map(rect)
    }

    fn scroll_container(&self, subject: ScrollSubject<'_>) -> Option<ScrollContainer> {
        let id = match subject {
            ScrollSubject::Node(id) => {
                mounted_node(self.mounted, self.blocks, id).and_then(|node| node.scroll.as_deref())
            }
            ScrollSubject::Region(id) | ScrollSubject::RegionScrollAnchor(id) => {
                self.mounted.iter().find_map(|decl| match decl {
                    Decl::Region(region) if region.id == id => region.scroll.as_deref(),
                    _ => None,
                })
            }
        };
        self.container(id)
    }

    fn suppresses_auto_scroll(&self, node_id: &str) -> bool {
        mounted_node(self.mounted, self.blocks, node_id)
            .is_some_and(|node| node.suppress_auto_scroll)
    }
}

impl NavState {
    fn unregister_node(&mut self, id: &str) {
        self.service.unregister_navigation_node(id);
        self.item_actions.unregister_item_actions(id);
        self.node_rects.remove(id);
        self.life.remove(id);
    }

    fn set_node(&mut self, old: Option<&NodeDecl>, node: &NodeDecl) {
        match old {
            None => {
                let mut registration =
                    NodeRegistration::new(node.id.clone(), node.region_id.clone());
                registration.layer_id = Some(node.layer_id.clone());
                registration.navigation_state = Some(node.state);
                registration.navigation_order = node.navigation_order;
                registration.navigation_overrides = node.navigation_overrides.clone();
                if let Err(error) = self.service.register_navigation_node(registration) {
                    log::error!("big picture navigation: {error}");
                }
            }
            Some(old) => {
                if old.state != node.state
                    || old.navigation_order != node.navigation_order
                    || old.navigation_overrides != node.navigation_overrides
                {
                    self.service.update_navigation_node(
                        &node.id,
                        NodeUpdates {
                            navigation_state: Some(node.state),
                            navigation_order: node.navigation_order,
                            navigation_overrides: node.navigation_overrides.clone(),
                        },
                    );
                }
            }
        }
        self.item_actions.unregister_item_actions(&node.id);
        let _ = self
            .item_actions
            .register_item_actions(&node.id, node.actions.clone());
    }

    /// Moves the focus in `direction` with this frame's geometry.
    pub fn move_focus(&mut self, direction: FocusDirection) -> Option<String> {
        let geometry = FrameGeometry {
            mounted: &self.mounted,
            blocks: &self.blocks,
            node_rects: &self.node_rects,
            region_rects: &self.region_rects,
            scrolls: &self.scrolls,
            viewport: self.viewport,
        };
        self.service.move_focus(direction, &geometry)
    }
}

/// A focus item's element is its own click target when it declared one
/// (`elements::FocusItem::on_click`).
struct Clickables<'a> {
    mounted: &'a [Decl],
    blocks: &'a [BlockDecl],
}

fn click_handler(id: &str) -> Option<Handler> {
    with(|nav| nav.mounted_node(id).and_then(|node| node.click.clone()))
}

/// The mounted focus items' ids, labels and rectangles, in mount order
/// (the test script resolves selectors and texts against them).
pub fn mounted_items() -> Vec<(String, Option<String>, Option<Bounds<Pixels>>)> {
    with(|nav| {
        let item = |node: &NodeDecl| (node.id.clone(), node.label.clone(), nav.node_rect(&node.id));
        let mut items = Vec::new();
        for decl in &nav.mounted {
            match decl {
                Decl::Node(node)
                    if !nav.blocks.iter().any(|b| b.block.node(&node.id).is_some()) =>
                {
                    items.push(item(node));
                }
                Decl::Block(block) => items.extend(
                    block
                        .block
                        .nodes
                        .iter()
                        .map(|node| item(nav.mounted_node(&node.id).unwrap_or(node))),
                ),
                _ => {}
            }
        }
        items
    })
}

/// Set a scroll container's offset at once (the test script's `scroll`).
pub fn set_scroll_top(id: &str, top: f32) -> Option<(f32, f32)> {
    with(|nav| {
        let entry = nav.scrolls.get(id)?;
        let max = f32::from(entry.handle.max_offset().y);
        let top = top.clamp(0., max.max(0.));
        let x = entry.handle.offset().x;
        entry.handle.set_offset(gpui::point(x, gpui::px(-top)));
        Some((top, max))
    })
}

/// Clicks a mounted focus item (the test script's `press`).
pub fn click_item(id: &str, window: &mut Window, cx: &mut App) -> bool {
    let Some(click) = click_handler(id) else {
        return false;
    };
    (click.0)(window, cx);
    window.refresh();
    true
}

impl ClickableTargets for Clickables<'_> {
    fn has_clickable_target(&self, item_id: &str) -> bool {
        mounted_node(self.mounted, self.blocks, item_id).is_some_and(|node| node.click.is_some())
    }
}

/// The registrations of one frame, from what was declared since the last
/// commit. Returns whether the focus or the registrations changed (the views
/// read them on the next frame).
pub(super) fn commit(navigation_revision: u64, window: &mut Window, cx: &mut App) {
    let (changed, scrolls) = with(|nav| {
        nav.viewport = window.viewport_size();
        let frame = std::mem::take(&mut nav.frame);
        // a declaration repeated in the frame (a late one carried over): the
        // first stands
        let mut declared = HashMap::with_capacity(frame.enter.len());
        let keep: Vec<bool> = frame
            .enter
            .iter()
            .map(|decl| {
                if let std::collections::hash_map::Entry::Vacant(entry) = declared.entry(decl.key())
                {
                    entry.insert(decl);
                    true
                } else {
                    false
                }
            })
            .collect();
        let mounted = std::mem::take(&mut nav.mounted);
        let old_blocks = std::mem::take(&mut nav.blocks);
        let blocks: Vec<BlockDecl> = frame
            .enter
            .iter()
            .zip(&keep)
            .filter_map(|(decl, keep)| match decl {
                Decl::Block(block) if *keep => Some(block.clone()),
                _ => None,
            })
            .collect();
        let previous: HashMap<_, _> = mounted.iter().map(|decl| (decl.key(), decl)).collect();
        fn node_in<'a>(
            decls: &HashMap<(u8, &str), &'a Decl>,
            blocks: &'a [BlockDecl],
            id: &str,
        ) -> Option<&'a NodeDecl> {
            match decls.get(&(2, id)) {
                Some(Decl::Node(node)) => Some(node),
                _ => blocks.iter().find_map(|block| block.block.node(id)),
            }
        }
        let in_block =
            |blocks: &[BlockDecl], id: &str| blocks.iter().any(|b| b.block.node(id).is_some());
        let same_block = |blocks: &[BlockDecl], block: &BlockDecl| {
            blocks.iter().any(|b| Rc::ptr_eq(&b.block, &block.block))
        };

        // a region or a node whose layer or parent changed re-registers
        let node_moved =
            |a: &NodeDecl, b: &NodeDecl| a.layer_id != b.layer_id || a.region_id != b.region_id;
        let moved = |old: &Decl, new: &Decl| match (old, new) {
            (Decl::Layer(a), Decl::Layer(b)) => a != b,
            (Decl::Region(a), Decl::Region(b)) => {
                a.layer_id != b.layer_id
                    || a.parent_region_id != b.parent_region_id
                    || a.auto_scroll_mode != b.auto_scroll_mode
                    || a.persistent != b.persistent
            }
            _ => true,
        };
        // ---- removals: layers first, then the rest, parent first
        let gone = |decl: &Decl| match declared.get(&decl.key()) {
            None => true,
            Some(new) => moved(decl, new),
        };
        let node_gone = |node: &NodeDecl| {
            node_in(&declared, &blocks, &node.id).is_none_or(|new| node_moved(node, new))
        };
        for decl in &mounted {
            if let Decl::Layer(layer) = decl
                && gone(decl)
            {
                nav.service.unregister_layer(&layer.id);
            }
        }
        for decl in &mounted {
            match decl {
                Decl::Layer(_) => {}
                Decl::Region(region) => {
                    if gone(decl) {
                        nav.service.unregister_region(&region.id);
                        nav.region_rects.remove(&region.id);
                    }
                }
                Decl::Node(node) => {
                    if !in_block(&old_blocks, &node.id) && node_gone(node) {
                        nav.unregister_node(&node.id);
                    }
                }
                Decl::Block(block) => {
                    if !same_block(&blocks, block) {
                        for node in block.block.nodes.iter().filter(|node| node_gone(node)) {
                            nav.unregister_node(&node.id);
                        }
                    }
                }
            }
        }

        // ---- registrations: the layers, children first
        for &index in &frame.exit {
            if !keep[index] {
                continue;
            }
            let decl = &frame.enter[index];
            if let Decl::Layer(layer) = decl
                && previous.get(&decl.key()).is_none_or(|old| moved(old, decl))
            {
                let mut registration = LayerRegistration::new(layer.id.clone());
                registration.root_region_id = layer.root_region_id.clone();
                registration.is_persistent = layer.persistent;
                registration.restore_focus_on_unmount = layer.restore_focus_on_unmount;
                if let Err(error) = nav.service.register_layer(registration) {
                    log::error!("big picture navigation: {error}");
                    continue;
                }
                nav.service.focus_initial_in_layer(
                    &layer.id,
                    layer.initial_focus_id.as_deref(),
                    layer.initial_focus_region_id.as_deref(),
                );
            }
        }

        // ---- then the regions and the nodes, children first, and their
        // updates
        for &index in &frame.exit {
            if !keep[index] {
                continue;
            }
            let decl = &frame.enter[index];
            match decl {
                Decl::Layer(_) => {}
                Decl::Region(region) => {
                    let old = previous.get(&decl.key()).copied();
                    if old.is_none_or(|old| moved(old, decl)) {
                        let mut registration =
                            RegionRegistration::new(region.id.clone(), region.orientation);
                        registration.parent_region_id = region.parent_region_id.clone();
                        registration.layer_id = Some(region.layer_id.clone());
                        registration.navigation_order = region.navigation_order;
                        registration.navigation_overrides = region.navigation_overrides.clone();
                        registration.auto_scroll_mode = Some(region.auto_scroll_mode);
                        registration.is_persistent = region.persistent;
                        if let Err(error) = nav.service.register_region(registration) {
                            log::error!("big picture navigation: {error}");
                        }
                    } else if matches!(old, Some(Decl::Region(old)) if old != region) {
                        nav.service.update_region(
                            &region.id,
                            RegionUpdates {
                                navigation_overrides: region.navigation_overrides.clone(),
                                navigation_order: region.navigation_order,
                                auto_scroll_mode: Some(region.auto_scroll_mode),
                            },
                        );
                    }
                }
                Decl::Node(node) => {
                    if !in_block(&blocks, &node.id) {
                        let old = node_in(&previous, &old_blocks, &node.id)
                            .filter(|old| !node_moved(old, node));
                        nav.set_node(old, node);
                    }
                }
                Decl::Block(block) if same_block(&old_blocks, block) => {
                    let own = |decl: &&Decl| match decl {
                        Decl::Node(node) => block.block.node(&node.id).is_some(),
                        _ => false,
                    };
                    for decl in frame.enter.iter().filter(own) {
                        let Some(Decl::Node(node)) = declared.get(&decl.key()) else {
                            continue;
                        };
                        nav.set_node(node_in(&previous, &old_blocks, &node.id), node);
                    }
                    for decl in mounted.iter().filter(own) {
                        if let Decl::Node(old) = decl
                            && !declared.contains_key(&decl.key())
                            && let Some(node) = block.block.node(&old.id)
                        {
                            nav.node_rects.remove(&old.id);
                            nav.set_node(Some(old), node);
                        }
                    }
                }
                Decl::Block(block) => {
                    nav.service.begin_updates();
                    for node in &block.block.nodes {
                        let old = node_in(&previous, &old_blocks, &node.id)
                            .filter(|old| !node_moved(old, node));
                        match declared.get(&(2, node.id.as_str())) {
                            Some(Decl::Node(own)) => nav.set_node(old, own),
                            _ => {
                                nav.node_rects.remove(&node.id);
                                nav.set_node(old, node);
                            }
                        }
                    }
                    nav.service.finish_updates();
                }
            }
        }

        // ---- steal_focus_on_appear
        for &index in &frame.exit {
            if !keep[index] {
                continue;
            }
            let Decl::Node(node) = &frame.enter[index] else {
                continue;
            };
            if !node.steal_focus_on_appear && !nav.life.contains_key(&node.id) {
                continue;
            }
            let life = nav.life.entry(node.id.clone()).or_default();
            if node.state != NavigationNodeState::Active {
                life.was_active = false;
                life.received_focus = false;
                continue;
            }
            let appeared = !life.was_active;
            life.was_active = true;
            if !node.steal_focus_on_appear {
                continue;
            }
            if nav.service.is_focused(&node.id) {
                life.received_focus = true;
                continue;
            }
            if !appeared && life.received_focus {
                continue;
            }
            nav.service.request_focus_when_available(&node.id);
        }

        // ---- screen actions, in declaration order
        let mut kept = Vec::new();
        let old_ids = std::mem::take(&mut nav.screen_ids);
        for (key, id) in &old_ids {
            if !frame.screens.iter().any(|(k, _)| k == key) {
                nav.screen_actions.unregister(*id);
            }
        }
        for (key, actions) in frame.screens {
            match old_ids.iter().find(|(k, _)| *k == key) {
                Some((_, id)) => {
                    nav.screen_actions.update_actions(*id, actions);
                    kept.push((key, *id));
                }
                None => {
                    let id = nav.screen_actions.create_registration(actions);
                    kept.push((key, id));
                }
            }
        }
        nav.screen_ids = kept;

        nav.blocks = blocks;
        nav.mounted = frame
            .enter
            .into_iter()
            .enumerate()
            .filter(|(index, _)| keep[*index])
            .map(|(_, decl)| decl)
            .collect();
        nav.scopes.clear();

        for warning in nav.service.take_warnings() {
            log::warn!("big picture navigation: {warning}");
        }
        let changed = nav.service.revision() != navigation_revision;

        // the input mode tracks the gamepad focus
        let now = nav.now();
        let NavState {
            input_mode,
            service,
            ..
        } = nav;
        input_mode.track_gamepad_focus(service, now);

        // the auto-scroll: when the focus or the lists change
        let seen = (
            nav.service.current_focus_id().map(str::to_string),
            nav.service.revision(),
        );
        let mut requests = Vec::new();
        if nav.scroll_seen.as_ref() != Some(&seen) {
            nav.scroll_seen = Some(seen);
            let nodes: Vec<&hydra_bp_nav::FocusNode> = nav.service.nodes().collect();
            let regions = nav.service.regions();
            let current = nav.service.current_focus_id().map(str::to_string);
            let geometry = FrameGeometry {
                mounted: &nav.mounted,
                blocks: &nav.blocks,
                node_rects: &nav.node_rects,
                region_rects: &nav.region_rects,
                scrolls: &nav.scrolls,
                viewport: nav.viewport,
            };
            requests = nav
                .auto_scroll
                .update(current.as_deref(), &nodes, &regions, &geometry);
        }
        (changed, requests)
    });
    input::commit_listeners();
    scroll::start(scrolls, window, cx);
    if changed {
        // the views show the new focus on the next frame
        window.request_animation_frame();
    }
}

// ---- what the views read -----------------------------------------------

/// `id` has the navigation's focus.
pub fn is_focused(id: &str) -> bool {
    with(|nav| nav.service.is_focused(id))
}

/// The item shows its focus: focused, in gamepad mode (or, in a test
/// script, given the plain focus by [`dom_focus`] where the navigation
/// didn't follow).
pub fn is_focus_visible(id: &str) -> bool {
    let gamepad = with(|nav| nav.input_mode.mode() == InputMode::Gamepad);
    gamepad
        && (with(|nav| nav.service.is_focused(id))
            || DOM_FOCUS.with(|d| {
                d.borrow()
                    .as_ref()
                    .is_some_and(|(dom, nav_focus)| dom == id && *nav_focus == current_focus_id())
            }))
}

thread_local! {
    /// The test script's plain focus and the navigation's focus when it was
    /// given (the navigation moving on ends it).
    static DOM_FOCUS: std::cell::RefCell<Option<(String, Option<String>)>> =
        const { std::cell::RefCell::new(None) };
}

/// A plain focus on a mounted focus item the navigation doesn't follow to
/// (another region than the active one; the test script's `focus` /
/// `focustext`): the item's nearest scroll container centres it at once if
/// it isn't fully visible, and the item shows its focus. Returns false when
/// the item has no box yet.
pub fn dom_focus(id: &str) -> bool {
    let Some((rect, container)) = with(|nav| {
        let rect = nav.node_rect(id)?;
        let scroll = nav.mounted_node(id)?.scroll.clone();
        Some((rect, scroll))
    }) else {
        return false;
    };
    if let Some(container) = container {
        with(|nav| {
            if let Some(entry) = nav.scrolls.get(&container) {
                let (top, bottom) = (
                    f32::from(entry.bounds.top()),
                    f32::from(entry.bounds.bottom()),
                );
                let (item_top, item_bottom) = (f32::from(rect.top()), f32::from(rect.bottom()));
                if item_top < top || item_bottom > bottom {
                    let current = -f32::from(entry.handle.offset().y);
                    let delta = (item_top + item_bottom) / 2. - (top + bottom) / 2.;
                    let max = f32::from(entry.handle.max_offset().y).max(0.);
                    let target = (current + delta).round().clamp(0., max);
                    let x = entry.handle.offset().x;
                    entry.handle.set_offset(gpui::point(x, gpui::px(-target)));
                }
            }
        });
    }
    let nav_focus = current_focus_id();
    DOM_FOCUS.with(|d| *d.borrow_mut() = Some((id.to_string(), nav_focus)));
    true
}

pub fn current_focus_id() -> Option<String> {
    with(|nav| nav.service.current_focus_id().map(str::to_string))
}

/// The item last focused in `region_id`.
pub fn last_focused_in_region(region_id: &str) -> Option<String> {
    with(|nav| {
        nav.service
            .last_focused_in_region(region_id)
            .map(str::to_string)
    })
}

/// The current input mode.
pub fn input_mode() -> InputMode {
    with(|nav| nav.input_mode.mode())
}

/// Hovers and clicks reach the elements (outside gamepad mode, whose style
/// turns them off).
pub fn pointer_events() -> bool {
    with(|nav| {
        nav.sync_gamepad_style();
        !nav.gamepad_style
    })
}

pub fn sync_os_cursor(window_active: bool, cx: &gpui::App) {
    let hidden = with(|nav| {
        nav.sync_gamepad_style();
        nav.gamepad_style
    });
    cursor::set_hidden(hidden && window_active, cx);
}

/// The title of the history's top entry.
pub fn history_top_title() -> Option<String> {
    with(|nav| nav.history.top().map(|entry| entry.title.clone()))
}

/// Sets the title of the history's top entry.
pub fn set_history_top_title(title: &str) {
    with(|nav| {
        nav.history.set_top_title(title);
    });
}

/// The focused node sits in `region_id` or below it.
pub fn focus_within_region(region_id: &str) -> bool {
    with(|nav| {
        nav.service
            .current_focus_id()
            .is_some_and(|id| nav.service.is_node_within_region(id, region_id))
    })
}

/// A region is registered.
pub fn has_region(region_id: &str) -> bool {
    with(|nav| nav.service.region(region_id).is_some())
}

/// The active layer.
pub fn active_layer_id() -> Option<String> {
    with(|nav| nav.service.active_layer_id().map(str::to_string))
}

/// The actions meta of a registered item.
pub fn item_actions_meta(id: &str) -> FocusItemActionsMeta {
    with(|nav| {
        hydra_bp_nav::item_actions::get_focus_item_actions_meta(nav.item_actions.item_actions(id))
    })
}

/// Where a focus item was laid out last frame.
pub fn item_bounds(id: &str) -> Option<Bounds<Pixels>> {
    with(|nav| nav.node_rect(id))
}

/// Where a scroll container was laid out last frame.
pub fn scroll_bounds(id: &str) -> Option<Bounds<Pixels>> {
    with(|nav| nav.scrolls.get(id).map(|entry| entry.bounds))
}

/// Keeps a focus item above the on-screen keyboard: its scroll container
/// (one that can scroll) moves it between `margin` under the container's
/// top and `margin` above `keyboard_top`, with the auto-scroll's tween.
pub fn scroll_item_above(id: &str, keyboard_top: f32, margin: f32, window: &mut Window) {
    let found = with(|nav| {
        let rect = nav.node_rect(id)?;
        let container = nav.mounted_node(id)?.scroll.clone()?;
        let entry = nav.scrolls.get(&container)?;
        let max = f32::from(entry.handle.max_offset().y);
        let top = -f32::from(entry.handle.offset().y);
        let left = -f32::from(entry.handle.offset().x);
        (max > 0.).then_some((rect, container, entry.bounds, top, left, max))
    });
    let Some((rect, container, bounds, top, left, max)) = found else {
        return;
    };
    let safe_top = f32::from(bounds.top()) + margin;
    let safe_bottom = f32::from(bounds.bottom()).min(keyboard_top) - margin;
    let delta = if f32::from(rect.bottom()) > safe_bottom {
        f32::from(rect.bottom()) - safe_bottom
    } else if f32::from(rect.top()) < safe_top {
        f32::from(rect.top()) - safe_top
    } else {
        0.
    };
    if delta == 0. {
        return;
    }
    let next = (top + delta).clamp(0., max);
    scroll::animate(
        &container,
        hydra_bp_nav::auto_scroll::ScrollOffsets {
            left: left as f64,
            top: next as f64,
        },
        window,
    );
}

// ---- navigation actions ------------------------------------------------

fn refresh(window: &mut Window) {
    window.refresh();
}

/// Focuses `id`.
pub fn set_focus(id: &str, window: &mut Window) -> Option<String> {
    let focused = with(|nav| nav.service.set_focus(id));
    refresh(window);
    focused
}

/// Focuses `id` now, or as soon as it is registered.
pub fn request_focus_when_available(id: &str, window: &mut Window) -> Option<String> {
    let focused = with(|nav| nav.service.request_focus_when_available(id));
    refresh(window);
    focused
}

/// Moves the focus into `region_id`, entering from `entry_direction`.
pub fn set_focus_region(
    region_id: &str,
    entry_direction: FocusDirection,
    prefer_remembered_focus: Option<bool>,
    window: &mut Window,
) -> Option<String> {
    let focused = with(|nav| {
        nav.service.set_focus_region(
            region_id,
            entry_direction,
            &SetFocusRegionOptions {
                initial_focus_id: None,
                prefer_remembered_focus,
            },
        )
    });
    refresh(window);
    focused
}

/// Moves the focus in `direction`: the "scroll" cue when the focus moved.
pub fn move_focus(direction: FocusDirection, window: &mut Window) -> Option<String> {
    let (previous, next) = with(|nav| {
        let previous = nav.service.current_focus_id().map(str::to_string);
        (previous, nav.move_focus(direction))
    });
    if next.is_some() && next != previous {
        audio::play(audio::Cue::Scroll);
    }
    refresh(window);
    next
}

/// What an item action asks for, taken out of the state so it can run.
enum Run {
    Handler(Handler),
    /// The automatic primary action: click the item's element.
    Click(String),
}

fn run(action: Option<Run>, window: &mut Window, cx: &mut App) -> bool {
    match action {
        Some(Run::Handler(handler)) => {
            (handler.0)(window, cx);
            window.refresh();
            true
        }
        Some(Run::Click(id)) => {
            let click = click_handler(&id);
            if let Some(click) = click {
                (click.0)(window, cx);
            }
            window.refresh();
            true
        }
        None => false,
    }
}

fn item_run(trigger: Option<ItemActionTrigger<'_, Handler>>) -> Option<Run> {
    match trigger? {
        ItemActionTrigger::Handler { handler, .. } => Some(Run::Handler(handler.clone())),
        ItemActionTrigger::AutoClick { context } => Some(Run::Click(context.item_id)),
    }
}

/// Analytics' name of the focused item.
fn focused_button(nav: &NavState) -> Found {
    if !hydra_analytics::sends_usage() {
        return Found::Skip;
    }
    nav.service
        .current_focus_id()
        .map_or(Found::Unknown, analytics_names::button)
}

/// Counts a press, before what it does (which may leave the screen).
fn count_press(button: Found, input: Input) {
    match button {
        Found::Button(name, detail) => analytics::used_one(name, detail, input),
        Found::Unknown => analytics::used(analytics_names::OTHER, input),
        Found::Skip => {}
    }
}

/// The focused item's primary action: the "select" cue when it was handled.
pub fn trigger_primary(input: Input, window: &mut Window, cx: &mut App) -> bool {
    let (action, button) = with(|nav| {
        let action = item_run(
            nav.item_actions
                .trigger_primary_for_focused_item(&nav.service, &nav.clickables()),
        );
        (action, focused_button(nav))
    });
    let handled = action.is_some();
    if handled {
        count_press(button, input);
        audio::play(audio::Cue::Select);
    }
    run(action, window, cx);
    handled
}

/// The focused item's press action for `button`.
pub fn trigger_item_press(
    button: hydra_bp_nav::item_actions::FocusItemPressButton,
    input: Input,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let action = with(|nav| {
        item_run(nav.item_actions.trigger_press_action_for_focused_item(
            button,
            &nav.service,
            &nav.clickables(),
        ))
    });
    if action.is_some() {
        use hydra_bp_nav::item_actions::FocusItemPressButton;
        // Y opens an item's menu everywhere
        let name = match button {
            FocusItemPressButton::X => "bp_item_x",
            FocusItemPressButton::Y => "bp_item_menu",
        };
        analytics::used(name, input);
    }
    run(action, window, cx)
}

/// The focused item's hold action for `button`.
pub fn trigger_item_hold(
    button: hydra_bp_nav::item_actions::FocusItemHoldButton,
    input: Input,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let action = with(|nav| {
        item_run(nav.item_actions.trigger_hold_action_for_focused_item(
            button,
            &nav.service,
            &nav.clickables(),
        ))
    });
    if action.is_some() {
        analytics::used("bp_item_hold", input);
    }
    run(action, window, cx)
}

fn screen_run(trigger: ScreenActionTrigger<'_, Handler>) -> (bool, Option<Handler>) {
    if let Some(warning) = trigger.warning() {
        log::warn!("big picture navigation: {warning}");
    }
    match trigger {
        ScreenActionTrigger::Handler { handler, .. } => (true, Some(handler.clone())),
        ScreenActionTrigger::TargetFocused { on_focused, .. } => (true, on_focused.cloned()),
        ScreenActionTrigger::NotHandled | ScreenActionTrigger::TargetUnresolved { .. } => {
            (false, None)
        }
    }
}

fn keyboard_shortcuts_active(nav: &NavState) -> bool {
    nav.service.active_layer_id() == Some(hydra_bp_nav::virtual_keyboard::VIRTUAL_KEYBOARD_LAYER_ID)
        && (nav.keyboard_screen_actions.press.b.is_some()
            || nav.keyboard_screen_actions.press.y.is_some())
}

/// Analytics' name of a button the screen itself handles.
fn screen_button(button: hydra_bp_nav::screen_actions::NavigationActionButton) -> &'static str {
    use hydra_bp_nav::screen_actions::NavigationActionButton;
    match button {
        NavigationActionButton::A => "bp_screen_a",
        NavigationActionButton::B => "bp_back",
        NavigationActionButton::X => "bp_screen_x",
        NavigationActionButton::Y => "bp_screen_y",
        NavigationActionButton::Start => "bp_start",
        NavigationActionButton::Select => "bp_select",
    }
}

/// The screen's press action for `button`: the "back" cue for a handled B.
pub fn trigger_screen_press(
    button: hydra_bp_nav::screen_actions::NavigationActionButton,
    input: Input,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    use hydra_bp_nav::screen_actions::{NavigationActionButton, NavigationActionMode};
    let (typing, (handled, handler)) = with(|nav| {
        if keyboard_shortcuts_active(nav) {
            let handler = match nav.keyboard_screen_actions.press.get(button) {
                Some(ScreenActionDefinition::Handler(handler)) => (true, Some(handler.clone())),
                _ => (false, None),
            };
            return (true, handler);
        }
        let NavState {
            screen_actions,
            service,
            ..
        } = nav;
        let run =
            screen_run(screen_actions.trigger_action(NavigationActionMode::Press, button, service));
        (false, run)
    });
    // the on-screen keyboard's own shortcuts are typing
    if handled && !typing {
        analytics::used(screen_button(button), input);
    }
    if handled && button == NavigationActionButton::B {
        audio::play(audio::Cue::Back);
    }
    if let Some(handler) = handler {
        (handler.0)(window, cx);
    }
    if handled {
        window.refresh();
    }
    handled
}

/// The screen's hold action for `button`.
pub fn trigger_screen_hold(
    button: hydra_bp_nav::screen_actions::NavigationActionButton,
    input: Input,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    use hydra_bp_nav::screen_actions::NavigationActionMode;
    let (handled, handler) = with(|nav| {
        if keyboard_shortcuts_active(nav) {
            return (false, None);
        }
        let NavState {
            screen_actions,
            service,
            ..
        } = nav;
        screen_run(screen_actions.trigger_action(NavigationActionMode::Hold, button, service))
    });
    if handled {
        analytics::used("bp_screen_hold", input);
    }
    if let Some(handler) = handler {
        (handler.0)(window, cx);
    }
    if handled {
        window.refresh();
    }
    handled
}

/// The screen's action for `direction`: the "scroll" cue when it moved the
/// focus.
pub fn trigger_screen_direction(
    direction: FocusDirection,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if with(|nav| keyboard_shortcuts_active(nav)) {
        return false;
    }
    let (previous, handled, handler, next) = with(|nav| {
        let previous = nav.service.current_focus_id().map(str::to_string);
        let NavState {
            screen_actions,
            service,
            ..
        } = nav;
        let (handled, handler) = screen_run(screen_actions.trigger_direction(direction, service));
        let next = service.current_focus_id().map(str::to_string);
        (previous, handled, handler, next)
    });
    if let Some(handler) = handler {
        (handler.0)(window, cx);
    }
    let next = if handled {
        current_focus_id().or(next)
    } else {
        next
    };
    if handled && next.is_some() && next != previous {
        audio::play(audio::Cue::Scroll);
    }
    if handled {
        window.refresh();
    }
    handled
}

pub fn screen_actions_keyboard(actions: ScreenActionSet) {
    with(|nav| nav.keyboard_screen_actions = actions);
}

/// A screen's actions: declared every frame the owner renders, under a key
/// of its own.
pub fn screen_actions(key: impl Into<String>, actions: ScreenActionSet) {
    with(|nav| {
        let key = key.into();
        if !nav.frame.screens.iter().any(|(k, _)| *k == key) {
            nav.frame.screens.push((key, actions));
        }
    });
}

/// What the diagnostics overlay reads of the navigation.
pub struct NavDebug {
    pub current_focus_id: Option<String>,
    pub node: Option<hydra_bp_nav::FocusNode>,
    pub region: Option<hydra_bp_nav::FocusRegion>,
    /// The focused node's region and its ancestors, root first.
    pub region_path: Vec<String>,
    pub actions: Option<FocusItemActionsMeta>,
    pub snapshot: hydra_bp_nav::NavigationDebugSnapshot,
}

pub fn debug() -> NavDebug {
    with(|nav| {
        let snapshot = nav.service.get_debug_snapshot();
        let current_focus_id = nav.service.current_focus_id().map(str::to_string);
        let node = current_focus_id
            .as_deref()
            .and_then(|id| nav.service.node(id))
            .cloned();
        let region = node
            .as_ref()
            .and_then(|node| nav.service.region(&node.region_id))
            .cloned();
        let mut region_path = Vec::new();
        let mut next = region.as_ref().map(|region| region.id.clone());
        while let Some(id) = next {
            let Some(region) = nav.service.region(&id) else {
                break;
            };
            region_path.insert(0, region.id.clone());
            next = region.parent_region_id.clone();
        }
        let actions = current_focus_id.as_deref().map(|id| {
            hydra_bp_nav::item_actions::get_focus_item_actions_meta(
                nav.item_actions.item_actions(id),
            )
        });
        NavDebug {
            current_focus_id,
            node,
            region,
            region_path,
            actions,
            snapshot,
        }
    })
}

/// The focus tree and every rectangle, for the test script's `dump`.
pub fn dump() -> String {
    with(|nav| {
        let snapshot = nav.service.get_debug_snapshot();
        let rect = |b: &Bounds<Pixels>| {
            serde_json::json!({
                "x": f32::from(b.origin.x), "y": f32::from(b.origin.y),
                "width": f32::from(b.size.width), "height": f32::from(b.size.height),
            })
        };
        let nodes: Vec<_> = nav
            .service
            .nodes()
            .map(|node| {
                serde_json::json!({
                    "id": node.id,
                    "regionId": node.region_id,
                    "layerId": node.layer_id,
                    "state": node.navigation_state.as_str(),
                    "rect": nav.node_rect(&node.id).as_ref().map(rect),
                })
            })
            .collect();
        let regions: Vec<_> = nav
            .service
            .regions()
            .iter()
            .map(|region| {
                serde_json::json!({
                    "id": region.id,
                    "parentRegionId": region.parent_region_id,
                    "layerId": region.layer_id,
                    "rect": nav.region_rects.get(&region.id).map(rect),
                })
            })
            .collect();
        serde_json::to_string_pretty(&serde_json::json!({
            "currentFocusId": snapshot.current_focus_id,
            "activeLayerId": snapshot.active_layer_id,
            "inputMode": match nav.input_mode.mode() {
                InputMode::Gamepad => "gamepad",
                InputMode::Mouse => "mouse",
            },
            "pathname": nav.pathname,
            "history": nav.history.stack().iter().map(|e| &e.pathname).collect::<Vec<_>>(),
            "sounds": audio::take_played().iter().map(|cue| format!("{cue:?}")).collect::<Vec<_>>(),
            "nodes": nodes,
            "regions": regions,
        }))
        .unwrap_or_default()
    })
}
