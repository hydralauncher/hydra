//! The sidebar's sort and filter dropdown (right of its trigger, top edges
//! aligned, 8px off, 16px inside the window; it slides in from 8px left over
//! 0.2s): the category, favorites first and the sort in the first column,
//! the libraries and the consoles in the second.
//!
//! The keyboard (modal, the highlight doesn't wrap): the trigger is a tab
//! stop, Enter / Space open the menu and its first item is highlighted;
//! `components::menu_keys` moves through both columns in order, Enter /
//! Space toggle the item and keep the menu open, Escape or a press outside
//! closes it. The focus goes back to the trigger only when the keyboard
//! opened the menu.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window,
    div, prelude::*, px,
};
use hydra_core::library::{self, Category, SortBy};

use super::Sidebar;
use crate::app::tr;
use crate::components::menu_keys::{MenuKey, MenuKeys};
use crate::components::menu_surface::{self, Lead, Row};
use crate::data;

type Action = Rc<dyn Fn(&mut Sidebar, &mut Context<Sidebar>)>;

/// The menu's keyboard and focus.
pub(super) struct FilterNav {
    /// The open menu's (the menu takes the focus when it opens).
    focus: FocusHandle,
    /// The trigger's (`.sidebar__add-button`, a tab stop with the ring).
    pub trigger: FocusHandle,
    keys: MenuKeys,
    /// The items as last drawn, in order: their text and what they do.
    entries: Vec<(SharedString, Action)>,
    /// The keyboard opened the menu (the focus goes back to the trigger).
    by_keyboard: bool,
}

impl FilterNav {
    pub fn new(cx: &mut Context<Sidebar>) -> Self {
        FilterNav {
            focus: cx.focus_handle(),
            trigger: cx.focus_handle().tab_stop(true),
            keys: MenuKeys::default(),
            entries: Vec::new(),
            by_keyboard: false,
        }
    }
}

/// One frame's items.
struct Nav {
    highlight: Option<usize>,
    entries: Vec<(SharedString, Action)>,
}

/// An item's icon: a recolored glyph, a colored image (classics), or none.
enum Glyph {
    None,
    Mono(&'static str),
    Color(&'static str),
    /// the Hydra mark bleeds 2px
    Hydra,
}

fn save(key: &str, value: &str) {
    crate::app::storage_set(key, value);
}

fn save_list(key: &str, list: &[String]) {
    save(
        key,
        &serde_json::to_string(list).unwrap_or_else(|_| "[]".into()),
    );
}

/// Toggle a value: add, or remove (the last one clears to "All").
fn toggle_in(list: &mut Vec<String>, value: &str) {
    if let Some(i) = list.iter().position(|v| v == value) {
        list.remove(i);
    } else {
        list.push(value.to_string());
    }
}

/// A group's heading, as every menu has it.
fn group_label(text: SharedString) -> AnyElement {
    menu_surface::section_label(text).into_any_element()
}

fn separator() -> AnyElement {
    menu_surface::separator().into_any_element()
}

/// A choice in the shared menu rows: its icon, or the check when chosen.
fn item(
    nav: &mut Nav,
    id: String,
    glyph: Glyph,
    label: SharedString,
    checked: bool,
    on_click: impl Fn(&mut Sidebar, &mut Context<Sidebar>) + 'static,
    cx: &mut Context<Sidebar>,
) -> AnyElement {
    let index = nav.entries.len();
    let action: Action = Rc::new(on_click);
    nav.entries.push((label.clone(), action.clone()));
    let highlighted = nav.highlight == Some(index);
    let lead = match glyph {
        Glyph::None => Lead::Blank,
        Glyph::Mono(name) => Lead::Icon(name),
        Glyph::Color(name) => Lead::ColorIcon(name),
        Glyph::Hydra => Lead::Icon("hydra-source"),
    };
    menu_surface::row(
        SharedString::from(id),
        Row::new(label)
            .lead(lead)
            .checked(checked)
            .highlighted(highlighted),
    )
    // the item under the pointer takes the focus
    .on_hover(
        cx.listener(move |this: &mut Sidebar, hovered: &bool, _, cx| {
            if this.filter_nav.keys.hover(index, *hovered) {
                cx.notify();
            }
        }),
    )
    .on_click(cx.listener(move |this: &mut Sidebar, _, _, cx| {
        action(this, cx);
        cx.notify();
    }))
    .into_any_element()
}

impl Sidebar {
    /// The trigger: the menu opens, or closes when it is open.
    pub(crate) fn toggle_filter_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_menu.is_some() {
            self.close_filter_menu(window, cx);
            return;
        }
        self.filter_menu = Some(Instant::now());
        self.filter_motion = menu_surface::Motion::opening(Instant::now());
        let keyboard = window.last_input_was_keyboard();
        let nav = &mut self.filter_nav;
        nav.by_keyboard = keyboard;
        nav.keys.open(keyboard, std::iter::once(true));
        window.focus(&nav.focus.clone(), cx);
        cx.notify();
    }

    /// Escape, a press outside or the trigger: the focus goes back to the
    /// trigger after a keyboard open.
    fn close_filter_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_menu.take().is_some() {
            // it fades out
            self.filter_motion.close(Instant::now());
        }
        self.filter_nav.keys.highlight = None;
        if self.filter_nav.by_keyboard {
            window.focus(&self.filter_nav.trigger.clone(), cx);
        } else if self.filter_nav.focus.is_focused(window) {
            window.blur(cx);
        }
        cx.notify();
    }

    fn filter_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            self.close_filter_menu(window, cx);
            cx.stop_propagation();
            return;
        }
        let m = &ev.keystroke.modifiers;
        if m.control || m.alt || m.platform {
            return;
        }
        let nav = &mut self.filter_nav;
        let items: Vec<(&str, bool)> = nav
            .entries
            .iter()
            .map(|(t, _)| (t.as_ref(), true))
            .collect();
        match nav
            .keys
            .key(key, ev.keystroke.key_char.as_deref(), &items, false)
        {
            MenuKey::Pick(index) => {
                if let Some((_, action)) = self.filter_nav.entries.get(index).cloned() {
                    action(self, cx);
                }
                cx.notify();
            }
            MenuKey::Moved => cx.notify(),
            MenuKey::Handled => {}
            MenuKey::Unhandled => return,
        }
        cx.stop_propagation();
    }

    fn set_category(&mut self, value: Category) {
        self.filters.category = value;
        save("sidebar-category", value.as_str());
        if !value.shows_platforms() {
            self.filters.platforms.clear();
            save_list("sidebar-platforms", &[]);
        }
        if !value.shows_sources() {
            self.filters.sources.clear();
            save_list("sidebar-sources", &[]);
        }
        self.after_filter_change();
    }

    fn set_sort(&mut self, value: SortBy) {
        self.filters.sort_by = value;
        save("sidebar-sort-by", value.as_str());
        self.reorder();
    }

    fn set_favorites_first(&mut self, value: bool) {
        self.filters.favorites_first = value;
        save(
            "sidebar-favorites-first",
            if value { "true" } else { "false" },
        );
        self.reorder();
    }

    fn reorder(&mut self) {
        let groups = std::mem::take(&mut self.groups);
        self.ordered = data::sidebar_order(&groups, &self.filters);
        self.groups = groups;
        self.keys = self
            .ordered
            .iter()
            .map(|g| library::search_key(g.game.title()))
            .collect();
        self.after_filter_change();
    }

    fn after_filter_change(&mut self) {
        self.refresh_rows();
        self.scroll.set(0.0);
    }

    /// The consoles the library has (classics' platforms), title order.
    fn platform_options(&self) -> Vec<String> {
        let mut set: Vec<String> = Vec::new();
        for group in &self.ordered {
            for member in &group.members {
                if member.shop() == "launchbox"
                    && let Some(platform) = member.str("platform").filter(|p| !p.is_empty())
                    && !set.iter().any(|s| s == platform)
                {
                    set.push(platform.to_string());
                }
            }
        }
        set.sort_by(|a, b| library::compare_titles(a, b));
        set
    }

    /// The menu, at window level next to its trigger, while open.
    pub(crate) fn render_filter_menu(
        &mut self,
        anchor: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let now = Instant::now();
        let closing = self.filter_menu.is_none();
        if closing && self.filter_motion.finished(now) {
            return None;
        }
        let anchor = anchor?;
        let t = self.filter_motion.value(now);
        if self.filter_motion.running(now) {
            window.request_animation_frame();
        }
        let (available, imported) = library::available_sources(&self.ordered);
        let platforms = self.platform_options();
        // drop selected consoles the library no longer has
        if !platforms.is_empty()
            && self
                .filters
                .platforms
                .iter()
                .any(|p| !platforms.contains(p))
        {
            self.filters.platforms.retain(|p| platforms.contains(p));
            save_list("sidebar-platforms", &self.filters.platforms);
        }
        let category = self.filters.category;
        let sort = self.filters.sort_by;
        let favorites = self.filters.favorites_first;
        let effective_sources: Vec<String> = if imported {
            self.filters
                .sources
                .iter()
                .filter(|s| available.contains(&s.as_str()))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let show_sources = category.shows_sources() && imported;
        let show_platforms = category.shows_platforms() && !platforms.is_empty();
        let mut nav = Nav {
            highlight: self.filter_nav.keys.highlight,
            entries: Vec::new(),
        };
        let mut first = div()
            .min_w(px(180.))
            .flex()
            .flex_col()
            // Platforms (category radio group)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(group_label(tr("sidebar.platforms_label")))
                    .child(item(
                        &mut nav,
                        "filter-category-all".into(),
                        Glyph::Mono("stack-14"),
                        tr("library.category_all"),
                        category == Category::All,
                        |s, _| s.set_category(Category::All),
                        cx,
                    ))
                    .child(item(
                        &mut nav,
                        "filter-category-pc".into(),
                        Glyph::Mono("device-desktop-14"),
                        tr("library.category_pc"),
                        category == Category::Pc,
                        |s, _| s.set_category(Category::Pc),
                        cx,
                    ))
                    .child(item(
                        &mut nav,
                        "filter-category-classics".into(),
                        Glyph::Color("classics"),
                        tr("library.category_classics"),
                        category == Category::Classics,
                        |s, _| s.set_category(Category::Classics),
                        cx,
                    )),
            )
            .child(separator());
        // Sort by: favorites first and the sort radio group
        let sorts = [
            (SortBy::TitleAsc, "sort-desc", "library.sort_title"),
            (
                SortBy::RecentlyPlayed,
                "clock-14",
                "library.recently_played",
            ),
            (SortBy::MostPlayed, "hourglass", "library.sort_most_played"),
            (
                SortBy::Achievements,
                "trophy-14",
                "library.sort_achievements",
            ),
        ];
        let mut sort_group = div()
            .flex()
            .flex_col()
            .child(group_label(tr("library.sort_by")))
            .child(item(
                &mut nav,
                "filter-favorites-first".into(),
                Glyph::Mono("heart"),
                tr("sidebar.show_favorites_first"),
                favorites,
                move |s, _| s.set_favorites_first(!favorites),
                cx,
            ));
        for (value, glyph, key) in sorts {
            sort_group = sort_group.child(item(
                &mut nav,
                format!("filter-sort-{}", value.as_str()),
                Glyph::Mono(glyph),
                tr(key),
                sort == value,
                move |s, _| s.set_sort(value),
                cx,
            ));
        }
        first = first.child(sort_group);
        let mut second = div().min_w(px(180.)).flex().flex_col();
        if show_sources {
            let mut group = div()
                .flex()
                .flex_col()
                .child(group_label(tr("sidebar.libraries_label")))
                .child(item(
                    &mut nav,
                    "filter-sources-all".into(),
                    Glyph::None,
                    tr("library.all_libraries"),
                    effective_sources.is_empty(),
                    |s, _| {
                        s.filters.sources.clear();
                        save_list("sidebar-sources", &[]);
                        s.after_filter_change();
                    },
                    cx,
                ));
            for id in available.iter().copied() {
                let glyph = match id {
                    "steam" => Glyph::Mono("bi-steam"),
                    "epic" => Glyph::Mono("epic-integration-logo"),
                    _ => Glyph::Hydra,
                };
                group = group.child(item(
                    &mut nav,
                    format!("filter-source-{id}"),
                    glyph,
                    tr(&format!("library.library_{id}")),
                    effective_sources.iter().any(|e| e == id),
                    move |s, _| {
                        // the available sources' order is kept
                        let (available, _) = library::available_sources(&s.ordered);
                        let mut effective: Vec<String> = s
                            .filters
                            .sources
                            .iter()
                            .filter(|x| available.contains(&x.as_str()))
                            .cloned()
                            .collect();
                        toggle_in(&mut effective, id);
                        s.filters.sources = available
                            .iter()
                            .filter(|a| effective.iter().any(|e| e == *a))
                            .map(|a| a.to_string())
                            .collect();
                        save_list("sidebar-sources", &s.filters.sources);
                        s.after_filter_change();
                    },
                    cx,
                ));
            }
            second = second.child(group);
        }
        if show_sources && show_platforms {
            second = second.child(separator());
        }
        if show_platforms {
            let mut group = div()
                .flex()
                .flex_col()
                .child(group_label(tr("sidebar.consoles_label")))
                .child(item(
                    &mut nav,
                    "filter-platforms-all".into(),
                    Glyph::None,
                    tr("library.all_consoles"),
                    self.filters.platforms.is_empty(),
                    |s, _| {
                        s.filters.platforms.clear();
                        save_list("sidebar-platforms", &[]);
                        s.after_filter_change();
                    },
                    cx,
                ));
            for platform in platforms {
                let checked = self.filters.platforms.contains(&platform);
                let id = platform.clone();
                group = group.child(item(
                    &mut nav,
                    format!("filter-platform-{platform}"),
                    Glyph::None,
                    platform.into(),
                    checked,
                    move |s, _| {
                        toggle_in(&mut s.filters.platforms, &id);
                        save_list("sidebar-platforms", &s.filters.platforms);
                        s.after_filter_change();
                    },
                    cx,
                ));
            }
            second = second.child(group);
        }
        let second_column = show_sources || show_platforms;
        self.filter_nav.entries = nav.entries;
        // right of the trigger, top edges aligned, 8px off, kept 16px inside
        // the window
        let viewport = window.viewport_size();
        let room = f32::from(viewport.height);
        let max_h = (menu_surface::ROW_HEIGHT * 12.0 + 8.0f32).min(room - 32.0);
        let x = f32::from(anchor.origin.x + anchor.size.width) + menu_surface::GAP;
        let y = f32::from(anchor.origin.y)
            .min(room - 16.0 - max_h)
            .max(16.0);
        // it grows from the trigger's side, at the trigger's middle
        let origin = menu_surface::Origin::new(
            0.0,
            (f32::from(anchor.origin.y) + f32::from(anchor.size.height) / 2.0 - y) / max_h,
        );
        let list_height = px((max_h - 2. * (menu_surface::INSET + 1.)).max(0.));
        let menu = menu_surface::surface("sidebar-filter-menu", t, closing, origin)
            .absolute()
            .left(px(x))
            .top(px(y))
            .max_h(px(max_h))
            .overflow_hidden()
            .flex_row()
            .when(!closing, |d| {
                d.occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
            .child(menu_surface::scroll_list(
                "sidebar-filter-first-scroll",
                div()
                    .id("sidebar-filter-first")
                    .max_h(list_height)
                    .child(first),
                None,
                window,
                cx,
            ))
            .when(second_column, |d| {
                d.child(
                    div()
                        .w(px(1.))
                        .mx(px(menu_surface::INSET))
                        .bg(menu_surface::separator_color()),
                )
                .child(menu_surface::scroll_list(
                    "sidebar-filter-second-scroll",
                    div()
                        .id("sidebar-filter-second")
                        .max_h(list_height)
                        .child(second),
                    None,
                    window,
                    cx,
                ))
            });
        // modal: a press outside only closes it
        let layer = div()
            .id("sidebar-filter-layer")
            .size_full()
            // fading out: no input, no focus
            .when(!closing, |d| {
                d.occlude()
                    .track_focus(&self.filter_nav.focus)
                    // the content prevents Tab
                    .on_action(|_: &crate::components::focus::FocusNext, _, _| {})
                    .on_action(|_: &crate::components::focus::FocusPrevious, _, _| {})
                    .on_key_down(cx.listener(Self::filter_key_down))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this: &mut Sidebar, _, window, cx| {
                            this.close_filter_menu(window, cx)
                        }),
                    )
            })
            .child(menu.when(closing, |d| d.child(menu_surface::fading_cover())));
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MENU,
            layer,
        ))
    }
}
