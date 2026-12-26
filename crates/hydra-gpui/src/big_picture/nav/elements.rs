//! The navigation's building blocks: the focus item, the vertical,
//! horizontal and grid focus groups, and the navigation layer.
//!
//! A render declares the items, groups and layers it shows. The current
//! layer and region are a scope stack: a group or a layer wraps the closure
//! that builds its children; a view of its own opens the scope it lives in
//! with [`in_scope`] at the top of its render.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement, ScrollHandle, Stateful,
    StatefulInteractiveElement, Styled, canvas, px,
};
use hydra_bp_nav::{
    FocusAutoScrollMode, FocusOrientation, FocusOverrides, NavigationNodeState,
    ROOT_NAVIGATION_LAYER_ID,
};

use super::{
    Block, BlockDecl, BlockRects, Decl, Handler, ItemActions, LayerDecl, NodeDecl, RegionDecl,
    Scope, with,
};

fn current_scope() -> Scope {
    with(|nav| nav.scopes.last().cloned().unwrap_or_default())
}

fn scoped<R>(scope: Scope, f: impl FnOnce() -> R) -> R {
    with(|nav| nav.scopes.push(scope));
    let result = f();
    with(|nav| {
        nav.scopes.pop();
    });
    result
}

/// The layer and region a separately rendered view lives in (what its
/// place in the tree would give it).
pub fn in_scope<R>(layer_id: Option<&str>, region_id: Option<&str>, f: impl FnOnce() -> R) -> R {
    let mut scope = current_scope();
    scope.layer_id = layer_id.map(str::to_string).or(scope.layer_id);
    scope.region_id = region_id.map(str::to_string);
    scoped(scope, f)
}

/// Builds `f` outside any region (a modal starts a tree of its own inside
/// its layer).
pub fn without_region<R>(f: impl FnOnce() -> R) -> R {
    let mut scope = current_scope();
    scope.region_id = None;
    scoped(scope, f)
}

/// The elements built in `f` scroll inside the container `id` (see
/// [`scroll_probe`]).
pub fn in_scroll<R>(id: &str, f: impl FnOnce() -> R) -> R {
    let mut scope = current_scope();
    let parent = scope.scroll.replace(id.to_string());
    with(|nav| {
        nav.scroll_parents.insert(id.to_string(), parent);
    });
    scoped(scope, f)
}

/// [`in_scroll`] for a dialog's own scroll: it never moves the page under it.
pub fn in_dialog_scroll<R>(id: &str, f: impl FnOnce() -> R) -> R {
    let mut scope = current_scope();
    scope.scroll = Some(id.to_string());
    with(|nav| {
        nav.scroll_parents.insert(id.to_string(), None);
    });
    scoped(scope, f)
}

/// Records where the scroll container `id` is and the handle that moves it.
/// Put it in the scrolling element's parent (it covers the viewport).
pub fn scroll_probe(id: &str, handle: &ScrollHandle) -> AnyElement {
    let id = id.to_string();
    let handle = handle.clone();
    canvas(
        move |bounds, _, _| {
            with(|nav| {
                let parent = nav.scroll_parents.get(&id).cloned().flatten();
                nav.scrolls.insert(
                    id,
                    super::ScrollEntry {
                        bounds,
                        handle,
                        parent,
                    },
                );
            })
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// [`scroll_probe`] next to the scrolling element, which tracks `handle`:
/// put it after that element in their parent.
pub fn tracked_scroll_probe(id: &str, handle: &ScrollHandle) -> AnyElement {
    let id = id.to_string();
    let handle = handle.clone();
    canvas(
        move |_, _, _| {
            with(|nav| {
                let parent = nav.scroll_parents.get(&id).cloned().flatten();
                let bounds = handle.bounds();
                nav.scrolls.insert(
                    id,
                    super::ScrollEntry {
                        bounds,
                        handle,
                        parent,
                    },
                );
            })
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size(px(0.))
    .into_any_element()
}

/// A navigation layer.
pub struct Layer {
    decl: LayerDecl,
}

impl Layer {
    pub fn new(id: impl Into<String>) -> Self {
        Layer {
            decl: LayerDecl {
                id: id.into(),
                root_region_id: None,
                initial_focus_id: None,
                initial_focus_region_id: None,
                restore_focus_on_unmount: true,
                persistent: true,
            },
        }
    }

    /// A layer with a generated id: not persistent. The id given here must
    /// still be stable.
    pub fn generated(mut self) -> Self {
        self.decl.persistent = false;
        self
    }

    pub fn root_region(mut self, id: impl Into<String>) -> Self {
        self.decl.root_region_id = Some(id.into());
        self
    }

    pub fn initial_focus(mut self, id: impl Into<String>) -> Self {
        self.decl.initial_focus_id = Some(id.into());
        self
    }

    pub fn initial_focus_region(mut self, id: impl Into<String>) -> Self {
        self.decl.initial_focus_region_id = Some(id.into());
        self
    }

    pub fn restore_focus_on_unmount(mut self, restore: bool) -> Self {
        self.decl.restore_focus_on_unmount = restore;
        self
    }

    /// Build the layer's children in `f`.
    pub fn scope<R>(self, f: impl FnOnce() -> R) -> R {
        let mut scope = current_scope();
        scope.layer_id = Some(self.decl.id.clone());
        let index = with(|nav| {
            nav.frame.enter.push(Decl::Layer(self.decl));
            nav.frame.enter.len() - 1
        });
        let result = scoped(scope, f);
        with(|nav| nav.frame.exit.push(index));
        result
    }
}

/// A vertical, horizontal or grid focus group.
pub struct Group {
    id: String,
    orientation: FocusOrientation,
    navigation_order: Option<f64>,
    navigation_overrides: Option<FocusOverrides>,
    auto_scroll_mode: FocusAutoScrollMode,
    persistent: bool,
}

impl Group {
    fn new(
        id: impl Into<String>,
        orientation: FocusOrientation,
        auto_scroll_mode: FocusAutoScrollMode,
    ) -> Self {
        Group {
            id: id.into(),
            orientation,
            navigation_order: None,
            navigation_overrides: None,
            auto_scroll_mode,
            persistent: true,
        }
    }

    /// A vertical group (auto-scroll mode `Auto`).
    pub fn vertical(id: impl Into<String>) -> Self {
        Self::new(id, FocusOrientation::Vertical, FocusAutoScrollMode::Auto)
    }

    /// A horizontal group (auto-scroll mode `Region`).
    pub fn horizontal(id: impl Into<String>) -> Self {
        Self::new(
            id,
            FocusOrientation::Horizontal,
            FocusAutoScrollMode::Region,
        )
    }

    /// A grid group (auto-scroll mode `Row`).
    pub fn grid(id: impl Into<String>) -> Self {
        Self::new(id, FocusOrientation::Grid, FocusAutoScrollMode::Row)
    }

    /// A group with a generated id: it is not persistent. The id given here
    /// must still be stable.
    pub fn generated(mut self) -> Self {
        self.persistent = false;
        self
    }

    pub fn navigation_order(mut self, order: f64) -> Self {
        self.navigation_order = Some(order);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn auto_scroll_mode(mut self, mode: FocusAutoScrollMode) -> Self {
        self.auto_scroll_mode = mode;
        self
    }

    /// Build the group's children in `f`. The group's own element takes
    /// [`region_probe`] so the service knows its rectangle.
    pub fn scope<R>(self, f: impl FnOnce() -> R) -> R {
        let outer = current_scope();
        let decl = RegionDecl {
            id: self.id.clone(),
            parent_region_id: outer.region_id.clone(),
            layer_id: outer
                .layer_id
                .clone()
                .unwrap_or_else(|| ROOT_NAVIGATION_LAYER_ID.to_string()),
            orientation: self.orientation,
            navigation_order: self.navigation_order,
            navigation_overrides: self.navigation_overrides,
            auto_scroll_mode: self.auto_scroll_mode,
            persistent: self.persistent,
            scroll: outer.scroll.clone(),
        };
        let index = with(|nav| {
            nav.frame.enter.push(Decl::Region(decl));
            nav.frame.enter.len() - 1
        });
        let mut scope = outer;
        scope.region_id = Some(self.id);
        let result = scoped(scope, f);
        with(|nav| nav.frame.exit.push(index));
        result
    }
}

pub fn block(id: impl Into<String>, f: impl FnOnce()) -> Rc<Block> {
    let outer = with(|nav| std::mem::take(&mut nav.frame));
    f();
    let taken = with(|nav| std::mem::replace(&mut nav.frame, outer));
    let mut nodes: Vec<NodeDecl> = Vec::with_capacity(taken.enter.len());
    let mut index = HashMap::with_capacity(taken.enter.len());
    for decl in taken.enter {
        if let Decl::Node(node) = decl
            && !index.contains_key(&node.id)
        {
            index.insert(node.id.clone(), nodes.len());
            nodes.push(node);
        }
    }
    Rc::new(Block {
        id: id.into(),
        nodes,
        index,
    })
}

pub fn declare_block(block: &Rc<Block>, rects: BlockRects) {
    with(|nav| {
        nav.frame.enter.push(Decl::Block(BlockDecl {
            block: block.clone(),
            rects,
        }));
        let index = nav.frame.enter.len() - 1;
        nav.frame.exit.push(index);
    });
}

/// Records a region's rectangle: a child of the group's element.
pub fn region_probe(id: &str) -> AnyElement {
    let id = id.to_string();
    canvas(
        move |bounds, _, _| {
            with(|nav| {
                nav.region_rects.insert(id, bounds);
            })
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// A focus item.
pub struct FocusItem {
    id: String,
    focusable: bool,
    state: NavigationNodeState,
    navigation_order: Option<f64>,
    navigation_overrides: Option<FocusOverrides>,
    steal_focus_on_appear: bool,
    actions: Option<ItemActions>,
    click: Option<Handler>,
    accept_mouse_in_gamepad_mode: bool,
    suppress_auto_scroll: bool,
    label: Option<String>,
    /// The fractional border-box size, when the caller authored a length
    /// the Big Picture window rounds before layout.
    exact_size: Option<(f32, f32)>,
    /// The rectangle goes through the element transforms around the item
    /// (its own included).
    client_rect_transformed: bool,
}

impl FocusItem {
    pub fn new(id: impl Into<String>) -> Self {
        FocusItem {
            id: id.into(),
            focusable: true,
            state: NavigationNodeState::Active,
            navigation_order: None,
            navigation_overrides: None,
            steal_focus_on_appear: false,
            actions: None,
            click: None,
            accept_mouse_in_gamepad_mode: false,
            suppress_auto_scroll: false,
            label: None,
            exact_size: None,
            client_rect_transformed: false,
        }
    }

    /// The item's rectangle through the element transforms around it (its
    /// own included): their bounding box (the emulation console card's 1px
    /// lift while focused: 246.59, not 247.59). Opt-in: the other items
    /// (under a carousel's track, a modal's slide) keep their layout box.
    pub fn client_rect_transformed(mut self) -> Self {
        self.client_rect_transformed = true;
        self
    }

    /// The item's fractional border box, for a box whose authored size the
    /// window rounds: the focus auto-scroll centres on it (a card 346.56
    /// tall centres 0.28 above the rounded one's .5 and rounds the other
    /// way).
    pub fn exact_size(mut self, width: f32, height: f32) -> Self {
        self.exact_size = Some((width, height));
        self
    }

    /// The item's visible text (for the test script's `presstext`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    pub fn navigation_state(mut self, state: NavigationNodeState) -> Self {
        self.state = state;
        self
    }

    pub fn navigation_order(mut self, order: f64) -> Self {
        self.navigation_order = Some(order);
        self
    }

    pub fn navigation_overrides(mut self, overrides: FocusOverrides) -> Self {
        self.navigation_overrides = Some(overrides);
        self
    }

    pub fn steal_focus_on_appear(mut self, steal: bool) -> Self {
        self.steal_focus_on_appear = steal;
        self
    }

    pub fn actions(mut self, actions: ItemActions) -> Self {
        self.actions = Some(actions);
        self
    }

    /// The primary action runs `handler`.
    pub fn primary(mut self, handler: Handler) -> Self {
        let mut actions = self.actions.take().unwrap_or_default();
        actions.primary = hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(handler);
        self.actions = Some(actions);
        self
    }

    /// The element's own click (a button, a link): what a mouse click runs,
    /// and what the automatic primary action clicks.
    pub fn on_click(mut self, handler: Handler) -> Self {
        self.click = Some(handler);
        self
    }

    pub fn accept_mouse_in_gamepad_mode(mut self) -> Self {
        self.accept_mouse_in_gamepad_mode = true;
        self
    }

    /// Focusing the item doesn't auto-scroll.
    pub fn suppress_auto_scroll(mut self, suppress: bool) -> Self {
        self.suppress_auto_scroll = suppress;
        self
    }

    /// Declare an item that is mounted but not drawn this frame (a row of a
    /// virtualized list off screen): `bounds` is where it would be laid out.
    pub fn declare(self, bounds: Option<gpui::Bounds<gpui::Pixels>>) {
        let id = self.id.clone();
        if self.push_decl().is_some() {
            with(|nav| match bounds {
                Some(bounds) => {
                    nav.node_rects.insert(id, bounds);
                }
                None => {
                    nav.node_rects.remove(&id);
                }
            });
        }
    }

    pub fn mount(self) {
        self.push_decl();
    }

    /// The declaration; None outside a focus group.
    fn push_decl(self) -> Option<Option<Handler>> {
        let scope = current_scope();
        let Some(region_id) = scope.region_id else {
            // a focus item must be inside a focus group
            log::error!(
                "big picture navigation: focus item {:?} outside a focus group",
                self.id
            );
            return None;
        };
        // focusable=false with an active state is "hidden"
        let state = if !self.focusable && self.state == NavigationNodeState::Active {
            NavigationNodeState::Hidden
        } else {
            self.state
        };
        let actions = hydra_bp_nav::item_actions::resolve_focus_item_actions(self.actions);
        let click = self.click.clone();
        let decl = NodeDecl {
            id: self.id,
            region_id,
            layer_id: scope
                .layer_id
                .unwrap_or_else(|| ROOT_NAVIGATION_LAYER_ID.to_string()),
            state,
            navigation_order: self.navigation_order,
            navigation_overrides: self.navigation_overrides,
            steal_focus_on_appear: self.steal_focus_on_appear,
            actions,
            click: self.click,
            suppress_auto_scroll: self.suppress_auto_scroll,
            scroll: scope.scroll,
            label: self.label,
        };
        with(|nav| {
            nav.frame.enter.push(Decl::Node(decl));
            let index = nav.frame.enter.len() - 1;
            nav.frame.exit.push(index);
        });
        Some(click)
    }

    /// Declare the item and give `el` its rectangle for the service and, in
    /// mouse mode, the click.
    pub fn wrap(self, el: Stateful<Div>) -> Stateful<Div> {
        let id = self.id.clone();
        let exact_size = self.exact_size;
        let transformed = self.client_rect_transformed;
        let accept_mouse = self.accept_mouse_in_gamepad_mode;
        let Some(click) = self.push_decl() else {
            return el;
        };
        // the item's rectangle is the border box; an absolute child covers
        // the padding box, so it reaches out over the borders
        let mut el = el;
        let border = |edge: Option<gpui::AbsoluteLength>| match edge {
            Some(gpui::AbsoluteLength::Pixels(px)) => f32::from(px),
            Some(gpui::AbsoluteLength::Rems(rems)) => f32::from(rems.to_pixels(px(16.))),
            None => 0.,
        };
        let widths = el.style().border_widths.clone();
        let (top, right, bottom, left) = (
            border(widths.top),
            border(widths.right),
            border(widths.bottom),
            border(widths.left),
        );
        let el = el.child(
            canvas(
                move |bounds, window, _| {
                    // the fractional box (the auto-scroll centres on it),
                    // not the snapped one
                    let mut bounds = window.unsnapped_prepaint_bounds().unwrap_or(bounds);
                    if let Some((w, h)) = exact_size {
                        bounds.size = gpui::size(px(w), px(h));
                    }
                    if transformed {
                        let m = window.element_transform();
                        let corners = [
                            bounds.origin,
                            bounds.top_right(),
                            bounds.bottom_left(),
                            bounds.bottom_right(),
                        ]
                        .map(|p| m.apply(p));
                        let (mut lo, mut hi) = (corners[0], corners[0]);
                        for p in &corners[1..] {
                            lo = gpui::point(lo.x.min(p.x), lo.y.min(p.y));
                            hi = gpui::point(hi.x.max(p.x), hi.y.max(p.y));
                        }
                        bounds = gpui::Bounds::from_corners(lo, hi);
                    }
                    with(|nav| {
                        nav.node_rects.insert(id, bounds);
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top(px(-top))
            .left(px(-left))
            .right(px(-right))
            .bottom(px(-bottom)),
        );
        // no pointer clicks in gamepad mode
        match click {
            Some(click) if accept_mouse || super::pointer_events() => {
                el.cursor_pointer().on_click(move |_, window, cx| {
                    (click.0)(window, cx);
                    window.refresh();
                })
            }
            _ => el,
        }
    }
}

/// The root's last element: runs the frame's effects once everything else
/// has been laid out (`nav::commit`).
pub fn commit_probe(navigation_revision: u64) -> AnyElement {
    canvas(
        move |_, window, cx| super::commit(navigation_revision, window, cx),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .w(px(0.))
    .h(px(0.))
    .into_any_element()
}
