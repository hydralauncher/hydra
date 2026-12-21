//! The right-click menu, drawn with the shared menu surface
//! (`components::menu_surface`: its box, rows and motion): at the pointer,
//! flipped left or up near the window's edge, growing from the pointer;
//! one level of hover submenus (open on hover, closing 120ms after the
//! pointer leaves unless it reaches the submenu, beside their row, flipping
//! left and moving up to stay in the window, growing from their row) and a
//! second menu over it (the collection menu, opened by right-clicking a
//! submenu row). A closed menu fades out over the page.
//!
//! Items close the menu after their handler unless `keep_open`; disabled
//! rows do nothing. A press outside, a right-click elsewhere or Escape
//! closes everything. Danger rows come after a line, unless the menu is
//! `plain_danger` (the submenus of a game that isn't installed).

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px,
};

use crate::components::menu_surface::{self, Lead, Motion, Origin, Row, Trail};

#[derive(Clone, Default)]
pub struct Item {
    pub id: String,
    pub label: SharedString,
    pub icon: &'static str,
    pub disabled: bool,
    pub danger: bool,
    /// A line above the row.
    pub separator: bool,
    pub keep_open: bool,
    pub children: Vec<Item>,
}

impl Item {
    pub fn new(id: impl Into<String>, label: impl Into<SharedString>, icon: &'static str) -> Self {
        Item {
            id: id.into(),
            label: label.into(),
            icon,
            ..Default::default()
        }
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn separator(mut self, separator: bool) -> Self {
        self.separator = separator;
        self
    }
    pub fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }
    pub fn submenu(mut self, children: Vec<Item>) -> Self {
        self.children = children;
        self
    }
}

/// The menu's icon names, mapped to their glyphs.
fn glyph(name: &str) -> &'static str {
    match name {
        "play" => "play",
        "download" => "download",
        "x" => "x-16",
        "heart" => "heart",
        "heart-fill" => "heart-fill",
        "folder" => "file-directory",
        "folder-fill" => "file-directory-fill",
        "plus" => "plus",
        "link" => "link",
        "steam" => "steam-logo",
        "gear" => "gear",
        "pin" => "pin",
        "pin-slash" => "pin-slash",
        "image" => "image",
        "eye-closed" => "eye-closed-16",
        "lock" => "lock-16",
        "trash" => "trash-16",
        "pencil" => "pencil",
        "smiley" => "smiley",
        "reply" => "reply-16",
        "report" => "report",
        "sync" => "sync-16",
        "package-plus" => "package-plus-lucide",
        _ => "",
    }
}

pub type OnActivate = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type OnSecondary = Rc<dyn Fn(&str, f32, f32, &mut Window, &mut App)>;
/// Where each main-menu row is (a submenu goes beside its row).
type RowBounds = Rc<std::cell::RefCell<HashMap<String, Bounds<Pixels>>>>;

struct Menu {
    x: f32,
    y: f32,
    items: Vec<Item>,
    /// No line above danger rows in submenus (a game that isn't installed).
    plain_danger: bool,
    on_activate: OnActivate,
    on_secondary: Option<OnSecondary>,
    motion: Motion,
    open_sub: Option<String>,
    /// The open submenu's own open (it grows from its row).
    sub_motion: Motion,
    force_sub: Option<String>,
    close_sub_at: Option<Instant>,
    size: Rc<Cell<Option<gpui::Size<Pixels>>>>,
    sub_size: Rc<Cell<Option<gpui::Size<Pixels>>>>,
    sub_scroll: menu_surface::MenuScroll,
    rows: RowBounds,
}

impl Menu {
    /// Opens submenu `id` (a new one grows in; the same one stays).
    fn open_submenu(&mut self, id: Option<String>) {
        if self.open_sub != id {
            self.sub_motion = Motion::opening(Instant::now());
            self.sub_size.set(None);
            self.sub_scroll = menu_surface::MenuScroll::default();
        }
        self.open_sub = id;
    }
}

struct Secondary {
    x: f32,
    y: f32,
    items: Vec<Item>,
    on_activate: OnActivate,
    on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    motion: Motion,
    size: Rc<Cell<Option<gpui::Size<Pixels>>>>,
}

/// A closed menu fading out over the page (no input).
enum Fading {
    Main(Menu),
    Secondary(Secondary),
}

pub struct ContextMenus {
    main: Option<Menu>,
    secondary: Option<Secondary>,
    fading: Vec<Fading>,
    focus: FocusHandle,
    /// what had the focus before the menu took it
    opener: crate::components::focus::Opener,
}

struct ContextMenuGlobal(Entity<ContextMenus>);

impl Global for ContextMenuGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| ContextMenus {
        main: None,
        secondary: None,
        fading: Vec::new(),
        focus: cx.focus_handle(),
        opener: Default::default(),
    });
    cx.set_global(ContextMenuGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<ContextMenus>> {
    cx.try_global::<ContextMenuGlobal>().map(|g| g.0.clone())
}

/// Open a menu at `(x, y)` (window coordinates).
pub fn show(
    x: f32,
    y: f32,
    items: Vec<Item>,
    plain_danger: bool,
    on_activate: impl Fn(&str, &mut Window, &mut App) + 'static,
    on_secondary: Option<OnSecondary>,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        m.secondary = None;
        let now = Instant::now();
        m.main = Some(Menu {
            x,
            y,
            items,
            plain_danger,
            on_activate: Rc::new(on_activate),
            on_secondary,
            motion: Motion::opening(now),
            open_sub: None,
            sub_motion: Motion::opening(now),
            force_sub: None,
            close_sub_at: None,
            size: Rc::new(Cell::new(None)),
            sub_size: Rc::new(Cell::new(None)),
            sub_scroll: Default::default(),
            rows: Default::default(),
        });
        cx.notify();
    });
}

/// A menu kept open while a modal it opened shows (Remove from library's
/// confirmation, Create collection) sits under the modal's backdrop (the
/// shell draws it below the modals), without its shadow.
pub fn under_modal(cx: &App) -> bool {
    crate::components::modal::is_open(cx) || crate::components::prompt::is_open(cx)
}

/// HYDRA_DEV_CONTEXT_MENU: a sample menu (submenus, danger rows) at
/// (300, 200) for scripted runs; its items only log.
pub fn dev_sample(cx: &mut App) {
    let collections = vec![
        Item::new("favorite", "Favorites", "heart").keep_open(),
        Item::new("collection-a", "Shooters", "folder-fill").keep_open(),
        Item::new("collection-b", "Backlog", "folder").keep_open(),
        Item::new("collection-create", "Create collection", "plus")
            .separator(true)
            .keep_open(),
    ];
    let manage = vec![
        Item::new("pin-game", "Pin", "pin"),
        Item::new("hide-game", "Hide from profile", "eye-closed").keep_open(),
        Item::new("remove-library", "Remove from library", "x")
            .danger()
            .keep_open(),
        Item::new("remove-files", "Remove files", "trash")
            .danger()
            .keep_open(),
    ];
    let items = vec![
        Item::new("play", "Play", "play"),
        Item::new("collection", "Collection", "folder").submenu(collections),
        Item::new("manage", "Options", "gear").submenu(manage),
        Item::new("properties", "Properties", "pencil").separator(true),
    ];
    show(
        300.0,
        200.0,
        items,
        false,
        |id, _, _| log::info!("context menu (dev): {id}"),
        None,
        cx,
    );
}

/// Rebuild the open menu's rows (labels, icons, disabled changed).
pub fn update(items: Vec<Item>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        if let Some(menu) = m.main.as_mut() {
            menu.items = items;
            cx.notify();
        }
    });
}

pub fn is_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).main.is_some())
}

/// Keep a submenu open while its modal is up ("" clears).
pub fn force_submenu(id: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        if let Some(menu) = m.main.as_mut() {
            if id.is_empty() {
                menu.force_sub = None;
            } else {
                menu.force_sub = Some(id.to_string());
                menu.open_submenu(Some(id.to_string()));
                menu.close_sub_at = None;
            }
            cx.notify();
        }
    });
}

pub fn close(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        m.fade_main();
        if let Some(mut s) = m.secondary.take() {
            s.motion.close(Instant::now());
            m.fading.push(Fading::Secondary(s));
        }
        cx.notify();
    });
}

/// A second menu over the first one (no submenus). An item closes it
/// unless disabled; `on_close` runs whenever it closes.
pub fn show_secondary(
    x: f32,
    y: f32,
    items: Vec<Item>,
    on_activate: impl Fn(&str, &mut Window, &mut App) + 'static,
    on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    cx: &mut App,
) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        m.secondary = Some(Secondary {
            x,
            y,
            items,
            on_activate: Rc::new(on_activate),
            on_close,
            motion: Motion::opening(Instant::now()),
            size: Rc::new(Cell::new(None)),
        });
        cx.notify();
    });
}

pub fn update_secondary(items: Vec<Item>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |m, cx| {
        if let Some(s) = m.secondary.as_mut() {
            s.items = items;
            cx.notify();
        }
    });
}

pub fn secondary_open(cx: &App) -> bool {
    entity(cx).is_some_and(|e| e.read(cx).secondary.is_some())
}

fn find<'a>(items: &'a [Item], id: &str) -> Option<&'a Item> {
    items.iter().find_map(|item| {
        if item.id == id {
            Some(item)
        } else {
            find(&item.children, id)
        }
    })
}

type RowClick = Box<dyn Fn(&mut ContextMenus, &mut Window, &mut Context<ContextMenus>)>;
type RowHover = Box<dyn Fn(&mut ContextMenus, bool, &mut Context<ContextMenus>)>;
type RowSecondary =
    Box<dyn Fn(&mut ContextMenus, f32, f32, &mut Window, &mut Context<ContextMenus>)>;

/// What a row does; `None` while its menu fades out.
struct RowHandlers {
    on_click: RowClick,
    on_hover: Option<RowHover>,
    on_secondary: Option<RowSecondary>,
}

/// One row: a line above it for `separator` (or the first of a run of
/// danger rows, `danger_line`), the parent of the open submenu highlighted.
fn row(
    item: &Item,
    danger_line: bool,
    active: bool,
    key: SharedString,
    handlers: Option<RowHandlers>,
    record: Option<RowBounds>,
    cx: &mut Context<ContextMenus>,
) -> AnyElement {
    let disabled = item.disabled;
    let glyph = glyph(item.icon);
    let r = Row::new(item.label.clone())
        .lead(if glyph.is_empty() {
            Lead::None
        } else {
            Lead::Icon(glyph)
        })
        .trail(if item.children.is_empty() {
            Trail::None
        } else {
            Trail::Chevron
        })
        .highlighted(active)
        .danger(item.danger)
        .disabled(disabled);
    let mut el = menu_surface::row_in(menu_surface::Slots::CONTEXT_MENU, key, r);
    if let Some(handlers) = handlers {
        // .context-menu__item: a tab stop without the ring (last in the
        // order; not when disabled)
        el = el.when(!disabled, crate::components::focus::keyboard_button_plain);
        let on_click = handlers.on_click;
        el = el.on_click(cx.listener(move |m, _, window, cx| {
            if !disabled {
                on_click(m, window, cx);
            }
        }));
        if let Some(on_hover) = handlers.on_hover {
            el =
                el.on_hover(cx.listener(move |m, hovered: &bool, _, cx| on_hover(m, *hovered, cx)));
        }
        if let Some(on_secondary) = handlers.on_secondary {
            el = el.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |m, ev: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    on_secondary(
                        m,
                        f32::from(ev.position.x),
                        f32::from(ev.position.y),
                        window,
                        cx,
                    );
                }),
            );
        }
    }
    if let Some(record) = record {
        let id = item.id.clone();
        el = el.child(
            canvas(
                move |b, _, _| {
                    record.borrow_mut().insert(id.clone(), b);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
    }
    let mut slot = div().flex().flex_col().flex_none();
    if item.separator || danger_line {
        slot = slot.child(menu_surface::separator_in(
            menu_surface::Slots::CONTEXT_MENU,
        ));
    }
    slot.child(el.relative()).into_any_element()
}

/// Lines before danger runs: true for a danger row after a plain one
/// (unless it already has its separator, or `plain`).
fn danger_lines(items: &[Item], plain: bool) -> Vec<bool> {
    let mut prev_danger = false;
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let line = !plain && item.danger && !prev_danger && !item.separator && i > 0;
            prev_danger = item.danger;
            line
        })
        .collect()
}

/// The menu box at `t`, growing from `origin`; no shadow under a modal.
fn menu_box(
    id: &'static str,
    t: f32,
    closing: bool,
    origin: Origin,
    shadow: bool,
    inert: bool,
) -> gpui::Stateful<gpui::Div> {
    menu_surface::surface_in(menu_surface::Slots::CONTEXT_MENU, id, t, closing, origin)
        .absolute()
        .when(!shadow, |d| d.shadow(vec![]))
        .when(!inert, |d| {
            d.occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        })
}

fn measure(cell: Rc<Cell<Option<gpui::Size<Pixels>>>>) -> impl IntoElement {
    canvas(
        move |b, _, _| {
            if cell.get() != Some(b.size) {
                cell.set(Some(b.size));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn size_of(cell: &Cell<Option<gpui::Size<Pixels>>>, fallback_w: f32) -> (f32, f32, bool) {
    match cell.get() {
        Some(s) => (f32::from(s.width), f32::from(s.height), true),
        None => (fallback_w, 0.0, false),
    }
}

impl ContextMenus {
    /// The main menu (and its submenu) starts fading out.
    fn fade_main(&mut self) {
        if let Some(mut menu) = self.main.take() {
            let now = Instant::now();
            menu.motion.close(now);
            menu.sub_motion.close(now);
            self.fading.push(Fading::Main(menu));
        }
    }

    fn close_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_secondary(window, cx);
        self.fade_main();
        cx.notify();
    }

    fn close_secondary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut s) = self.secondary.take() {
            if let Some(on_close) = s.on_close.take() {
                // after this update: the handler may open, read or update menus
                window.defer(cx, move |window, cx| on_close(window, cx));
            }
            s.motion.close(Instant::now());
            self.fading.push(Fading::Secondary(s));
            cx.notify();
        }
    }

    fn activate(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.main.as_mut() else {
            return;
        };
        let Some(item) = find(&menu.items, id).cloned() else {
            return;
        };
        if !item.children.is_empty() {
            let next = if menu.open_sub.as_deref() == Some(id) {
                None
            } else {
                Some(id.to_string())
            };
            menu.open_submenu(next);
            cx.notify();
            return;
        }
        let handler = menu.on_activate.clone();
        if !item.keep_open {
            self.fade_main();
        }
        cx.notify();
        // Handlers read and rebuild the menu (`update`, `is_open`): run them
        // once this entity is no longer being updated.
        let id = id.to_string();
        window.defer(cx, move |window, cx| handler(&id, window, cx));
    }

    /// The main menu's box and its open submenu's; `inert` while fading.
    #[allow(clippy::too_many_arguments)]
    fn main_layers(
        menu: &Menu,
        inert: bool,
        shadow: bool,
        vw: f32,
        vh: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut layers = Vec::new();
        let t = menu.motion.value(now);
        let closing = menu.motion.closing();
        if menu.motion.running(now) {
            window.request_animation_frame();
        }
        let (w, h, measured) = size_of(&menu.size, 180.0);
        if !measured {
            window.request_animation_frame();
        }
        let place = menu_surface::at_pointer(menu.x, menu.y, w, h, vw, vh);
        let open_sub = menu.open_sub.clone();
        let plain = menu.plain_danger;
        let has_secondary = menu.on_secondary.is_some();
        let lines = danger_lines(&menu.items, false);
        let rows: Vec<AnyElement> = menu
            .items
            .iter()
            .zip(lines)
            .map(|(item, line)| {
                let active = open_sub.as_deref() == Some(item.id.as_str());
                let handlers = (!inert).then(|| {
                    let id = item.id.clone();
                    let hover_id = item.id.clone();
                    let has_children = !item.children.is_empty();
                    RowHandlers {
                        on_click: Box::new(move |m: &mut ContextMenus, window, cx| {
                            m.activate(&id, window, cx)
                        }),
                        on_hover: Some(Box::new(move |m: &mut ContextMenus, hovered, cx| {
                            let Some(menu) = m.main.as_mut() else { return };
                            if menu.force_sub.is_some()
                                || (menu.sub_scroll.is_dragging()
                                    && menu.open_sub.as_deref() != Some(hover_id.as_str()))
                            {
                                return;
                            }
                            // a row with children opens its submenu; a plain row
                            // leaves the closing timer to the row it came from
                            if hovered && has_children {
                                menu.close_sub_at = None;
                                menu.open_submenu(Some(hover_id.clone()));
                                cx.notify();
                            } else if !hovered
                                && has_children
                                && menu.open_sub.as_deref() == Some(hover_id.as_str())
                            {
                                menu.close_sub_at =
                                    Some(Instant::now() + Duration::from_millis(120));
                                cx.notify();
                            }
                        })),
                        on_secondary: has_secondary.then(|| secondary_handler(item.id.clone())),
                    }
                });
                row(
                    item,
                    line,
                    active,
                    format!("cm-{}", item.id).into(),
                    handlers,
                    (!inert).then(|| menu.rows.clone()),
                    cx,
                )
            })
            .collect();
        layers.push(
            menu_box(
                "context-menu",
                if measured { t } else { 0.0 },
                closing,
                place.origin,
                shadow,
                inert,
            )
            .left(px(place.x))
            .top(px(place.y))
            .min_w(px(menu_surface::MIN_WIDTH))
            .children(rows)
            .child(measure(menu.size.clone()))
            .into_any_element(),
        );
        // the submenu: beside its row, flipping left / moving up to fit
        if let Some(sub_id) = open_sub
            && let Some(parent) = menu.items.iter().find(|i| i.id == sub_id)
            && let Some(anchor) = menu.rows.borrow().get(&sub_id).copied()
        {
            let (ax, ay, aw) = (
                f32::from(anchor.origin.x),
                f32::from(anchor.origin.y),
                f32::from(anchor.size.width),
            );
            let (sw, sh, sub_measured) = size_of(&menu.sub_size, 160.0);
            let max_height =
                menu_surface::MAX_HEIGHT.min((vh - 2.0 * menu_surface::MARGIN).max(1.0));
            let sh = sh.min(max_height);
            if !sub_measured {
                window.request_animation_frame();
            }
            if menu.sub_motion.running(now) {
                window.request_animation_frame();
            }
            // beside its row, its first row on the row (the box's inset and
            // border above it); flipped left or moved up to fit
            let inset = menu_surface::INSET + 1.0;
            let flip = ax + aw + inset + sw > vw - menu_surface::MARGIN;
            let sx = if flip {
                ax - inset - sw
            } else {
                ax + aw + inset
            };
            let top = ay - inset;
            let overflow = top + sh - (vh - menu_surface::MARGIN);
            let sy = if overflow > 0.0 {
                (top - overflow).max(menu_surface::MARGIN)
            } else {
                top
            };
            let origin = Origin::new(
                if flip { 1.0 } else { 0.0 },
                (ay + f32::from(anchor.size.height) / 2.0 - sy) / sh.max(1.0),
            );
            let sub_lines = danger_lines(&parent.children, plain);
            let sub_rows: Vec<AnyElement> = parent
                .children
                .iter()
                .zip(sub_lines)
                .map(|(leaf, line)| {
                    let handlers = (!inert).then(|| {
                        let id = leaf.id.clone();
                        RowHandlers {
                            on_click: Box::new(move |m: &mut ContextMenus, window, cx| {
                                m.activate(&id, window, cx)
                            }),
                            on_hover: None,
                            on_secondary: has_secondary.then(|| secondary_handler(leaf.id.clone())),
                        }
                    });
                    row(
                        leaf,
                        line,
                        false,
                        format!("cm-sub-{}", leaf.id).into(),
                        handlers,
                        None,
                        cx,
                    )
                })
                .collect();
            let sub_t = menu.sub_motion.value(now).min(t);
            layers.push(
                menu_box(
                    "context-submenu",
                    if sub_measured { sub_t } else { 0.0 },
                    closing,
                    origin,
                    shadow,
                    inert,
                )
                .left(px(sx))
                .top(px(sy))
                .min_w(px(160.))
                .when(!inert, |d| {
                    d.on_hover(cx.listener(|m, hovered: &bool, _, cx| {
                        let Some(menu) = m.main.as_mut() else { return };
                        if *hovered {
                            menu.close_sub_at = None;
                        } else if menu.force_sub.is_none() {
                            menu.close_sub_at = Some(Instant::now() + Duration::from_millis(120));
                        }
                        cx.notify();
                    }))
                })
                .max_h(px(max_height))
                .child(
                    menu.sub_scroll.render(
                        div()
                            .id("context-submenu-list")
                            .max_h(px((max_height - 2. * (menu_surface::INSET + 1.)).max(0.)))
                            .child(div().flex().flex_col().flex_none().children(sub_rows)),
                        !inert,
                        cx.entity_id(),
                    ),
                )
                .child(measure(menu.sub_size.clone()))
                .into_any_element(),
            );
        } else {
            menu.sub_size.set(None);
        }
        layers
    }

    /// The second menu's box; `inert` while fading.
    #[allow(clippy::too_many_arguments)]
    fn secondary_layer(
        s: &Secondary,
        inert: bool,
        shadow: bool,
        vw: f32,
        vh: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = s.motion.value(now);
        if s.motion.running(now) {
            window.request_animation_frame();
        }
        let (w, h, measured) = size_of(&s.size, 180.0);
        if !measured {
            window.request_animation_frame();
        }
        let place = menu_surface::at_pointer(s.x, s.y, w, h, vw, vh);
        let lines = danger_lines(&s.items, false);
        let rows: Vec<AnyElement> = s
            .items
            .iter()
            .zip(lines)
            .map(|(item, line)| {
                let handlers = (!inert).then(|| {
                    let id = item.id.clone();
                    RowHandlers {
                        on_click: Box::new(move |m: &mut ContextMenus, window, cx| {
                            let Some(handler) = m.secondary.as_ref().map(|s| s.on_activate.clone())
                            else {
                                return;
                            };
                            m.close_secondary(window, cx);
                            let id = id.clone();
                            window.defer(cx, move |window, cx| handler(&id, window, cx));
                        }),
                        on_hover: None,
                        on_secondary: None,
                    }
                });
                row(
                    item,
                    line,
                    false,
                    format!("cm-2-{}", item.id).into(),
                    handlers,
                    None,
                    cx,
                )
            })
            .collect();
        menu_box(
            "context-menu-secondary",
            if measured { t } else { 0.0 },
            s.motion.closing(),
            place.origin,
            shadow,
            inert,
        )
        .left(px(place.x))
        .top(px(place.y))
        .min_w(px(180.))
        .children(rows)
        .child(measure(s.size.clone()))
        .into_any_element()
    }
}

/// A row's right-click: the menu's `on_secondary` for item `id`.
fn secondary_handler(id: String) -> RowSecondary {
    Box::new(
        move |m: &mut ContextMenus, x, y, window: &mut Window, cx: &mut Context<ContextMenus>| {
            if let Some(f) = m.main.as_ref().and_then(|menu| menu.on_secondary.clone()) {
                let id = id.clone();
                window.defer(cx, move |window, cx| f(&id, x, y, window, cx));
            }
        },
    )
}

impl Render for ContextMenus {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.fading.retain(|f| match f {
            Fading::Main(menu) => !menu.motion.finished(now),
            Fading::Secondary(s) => !s.motion.finished(now),
        });
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let under_modal = under_modal(cx);
        let shadow = !under_modal;
        // what fades out draws under what is open, taking no input
        let mut faded: Vec<AnyElement> = Vec::new();
        for f in &self.fading {
            match f {
                Fading::Main(menu) => {
                    faded.extend(Self::main_layers(
                        menu, true, shadow, vw, vh, now, window, cx,
                    ));
                }
                Fading::Secondary(s) => {
                    faded.push(Self::secondary_layer(
                        s, true, shadow, vw, vh, now, window, cx,
                    ));
                }
            }
        }
        if self.main.is_none() && self.secondary.is_none() {
            let own = self.focus.clone();
            self.opener.give_back(&[&own], window, cx);
            return div()
                .id("context-menu-layer")
                .absolute()
                .inset_0()
                .children(faded)
                .into_any_element();
        }
        if !under_modal && !self.focus.is_focused(window) {
            self.opener.take(&self.focus, window, cx);
            window.focus(&self.focus, cx);
        }
        let mut layers = faded;
        if let Some(menu) = self.main.as_mut() {
            // the submenu closes 120ms after the pointer leaves (unless forced)
            if let Some(at) = menu.close_sub_at
                && !menu.sub_scroll.is_dragging()
            {
                if now >= at {
                    menu.close_sub_at = None;
                    if menu.force_sub.is_none() {
                        menu.open_submenu(None);
                    }
                } else {
                    window.request_animation_frame();
                }
            }
        }
        if let Some(menu) = self.main.as_ref() {
            layers.extend(Self::main_layers(
                menu, false, shadow, vw, vh, now, window, cx,
            ));
        }
        if let Some(s) = self.secondary.as_ref() {
            layers.push(Self::secondary_layer(
                s, false, shadow, vw, vh, now, window, cx,
            ));
        }
        div()
            .id("context-menu-layer")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|m, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    if m.secondary.is_some() {
                        m.close_secondary(window, cx);
                    } else {
                        m.close_all(window, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|m, _, window, cx| {
                    if m.secondary.is_some() {
                        m.close_secondary(window, cx);
                    } else {
                        m.close_all(window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|m, _, window, cx| m.close_all(window, cx)),
            )
            .on_scroll_wheel(cx.listener(|m, _, window, cx| m.close_all(window, cx)))
            .children(layers)
            .into_any_element()
    }
}
