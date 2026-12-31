//! The title bar's search: recent searches (LevelDB `searchHistory`) and
//! suggestions (the library on the library page,
//! GET /catalogue/search/suggestions elsewhere, never on the catalogue page),
//! under the title bar's field.
//! Enter runs the search (the library's query, or the catalogue's title).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FontWeight, Global, InteractiveElement,
    IntoElement, MotionDurationExt, MouseButton, ParentElement, Pixels, Render, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div, img, millis,
    prelude::*, px, svg,
};
use gpui_elements::editable_text::EditableTextState;
use hydra_core::api::Options;
use hydra_media::images::{self as media, Op};
use serde_json::{Value, json};

use crate::app::{self, tr};
use crate::assets::icon;
use crate::theme::{self, ease, hex, white};
use crate::ui_thread;

gpui::actions!(
    title_search,
    [
        /// Up in the title bar's field: the previous row.
        SearchUp,
        /// Down: the next row (opening the dropdown).
        SearchDown,
        /// Escape: the dropdown closes, the field lets go.
        SearchEscape,
    ]
);

/// The field's keys, over its own Up / Down / Escape.
pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    let context = Some("TitleSearch > EditableText");
    vec![
        gpui::KeyBinding::new("up", SearchUp, context),
        gpui::KeyBinding::new("down", SearchDown, context),
        gpui::KeyBinding::new("escape", SearchEscape, context),
    ]
}

const HISTORY_KEY: &str = "searchHistory";
const MAX_HISTORY_ENTRIES: usize = 15;
const MAX_QUERY_LENGTH: usize = 255;

#[derive(Clone)]
struct HistoryEntry {
    query: String,
    timestamp: i64,
    context: String,
}

#[derive(Clone)]
struct Suggestion {
    title: String,
    object_id: String,
    shop: String,
    icon_url: Option<String>,
}

pub struct Search {
    history: Vec<HistoryEntry>,
    suggestions: Vec<Suggestion>,
    /// the query the suggestions are for (and highlight)
    suggestions_query: String,
    cache: HashMap<String, Vec<Suggestion>>,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    debounce: Option<Task<()>>,
    /// bumped per request: older responses are dropped
    generation: u64,
    loading: bool,
    /// The dropdown shows: set on focus, cleared on Escape, a pick or a
    /// press outside.
    open: bool,
    focused: bool,
    active_index: i32,
    shop: &'static str,
    /// "library" | "catalogue" | other routes
    route: &'static str,
    /// The title bar's field and where it is (window coordinates).
    field: Option<WeakEntity<EditableTextState>>,
    pub(crate) anchor: Option<Bounds<Pixels>>,
    blur_task: Option<Task<()>>,
    /// the search applied after typing stops: 180ms on the library, 250ms
    /// elsewhere
    apply_task: Option<Task<()>>,
}

struct SearchGlobal(Entity<Search>);

impl Global for SearchGlobal {}

pub fn install(cx: &mut App) {
    let history: Vec<HistoryEntry> = app::db()
        .get::<Vec<Value>>(HISTORY_KEY)
        .unwrap_or_default()
        .iter()
        .map(|e| HistoryEntry {
            query: e
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            timestamp: e
                .get("timestamp")
                .and_then(Value::as_i64)
                .unwrap_or_default(),
            context: e
                .get("context")
                .and_then(Value::as_str)
                .unwrap_or("catalogue")
                .to_string(),
        })
        .filter(|e| !e.query.is_empty())
        .collect();
    let entity = cx.new(|_| Search {
        history,
        suggestions: Vec::new(),
        suggestions_query: String::new(),
        cache: HashMap::new(),
        icons: HashMap::new(),
        debounce: None,
        generation: 0,
        loading: false,
        open: false,
        focused: false,
        active_index: -1,
        shop: "steam",
        route: "library",
        field: None,
        anchor: None,
        blur_task: None,
        apply_task: None,
    });
    cx.set_global(SearchGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<Search>> {
    cx.try_global::<SearchGlobal>().map(|g| g.0.clone())
}

fn with<R>(cx: &mut App, f: impl FnOnce(&mut Search, &mut Context<Search>) -> R) -> Option<R> {
    let entity = entity(cx)?;
    Some(entity.update(cx, f))
}

/// The title bar's field (its text follows the searches).
pub fn set_field(field: WeakEntity<EditableTextState>, cx: &mut App) {
    with(cx, |s, _| s.field = Some(field));
}

/// The route changed: the context (library / catalogue) and the field's
/// text (it follows the library query or the catalogue title).
pub fn set_route(route: &'static str, text: String, cx: &mut App) {
    with(cx, |s, cx| {
        s.route = route;
        s.set_field_text(&text, cx);
        s.refresh(cx);
    });
}

fn context(route: &str) -> &'static str {
    if route == "library" {
        "library"
    } else {
        "catalogue"
    }
}

/// Field focus: the dropdown opens.
pub fn on_focus(cx: &mut App) {
    with(cx, |s, cx| {
        s.blur_task = None;
        s.focused = true;
        s.active_index = -1;
        s.open = true;
        s.refresh(cx);
    });
}

/// The field lost focus: a click on the dropdown lands before it closes
/// (200ms).
pub fn on_blur(cx: &mut App) {
    with(cx, |s, cx| {
        s.blur_task = Some(cx.spawn(async move |s, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = s.update(cx, |s, cx| {
                s.focused = false;
                s.open = false;
                s.active_index = -1;
                s.refresh(cx);
            });
        }));
    });
}

/// The field's text changed: the suggestions, and after a pause the search
/// itself (the library's query, or the catalogue's title), so clearing the
/// field brings the full list back.
pub fn on_edited(cx: &mut App) {
    with(cx, |s, cx| {
        s.active_index = -1;
        s.refresh(cx);
        let query = s.field_text(cx);
        crate::services::analytics::searched("search", &query);
        let on_library = s.route == "library";
        let delay = if on_library { 180 } else { 250 };
        s.apply_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            let _ = cx.update(|cx| crate::shell::live_search(query, on_library, cx));
        }));
    });
}

/// Down: the next row (opening the dropdown when closed).
pub fn on_down(cx: &mut App) {
    with(cx, |s, cx| {
        if s.active_index < s.total() as i32 - 1 {
            s.active_index += 1;
        }
        if !s.open {
            s.open = true;
            s.refresh(cx);
        }
        cx.notify();
    });
}

pub fn on_up(cx: &mut App) {
    with(cx, |s, cx| {
        if s.active_index > -1 {
            s.active_index -= 1;
        }
        cx.notify();
    });
}

/// Escape: the dropdown closes and the field lets go.
pub fn on_escape(window: &mut Window, cx: &mut App) {
    with(cx, |s, cx| {
        s.open = false;
        s.active_index = -1;
        cx.notify();
    });
    window.blur(cx);
}

/// Enter: the active row, else the search itself.
pub fn on_enter(window: &mut Window, cx: &mut App) {
    let Some((index, history, suggestions, text)) = with(cx, |s, cx| {
        let text = s.field_text(cx);
        (
            s.active_index,
            s.visible_history(),
            s.suggestions.clone(),
            text,
        )
    }) else {
        return;
    };
    if index >= 0 && (index as usize) < history.len() + suggestions.len() {
        let index = index as usize;
        if index < history.len() {
            execute(&history[index], window, cx);
        } else {
            select_suggestion(&suggestions[index - history.len()], window, cx);
        }
    } else if !text.trim().is_empty() {
        execute(&text, window, cx);
    }
}

/// Run a search: a history pick or Enter.
pub fn execute(query: &str, window: &mut Window, cx: &mut App) {
    with(cx, |s, _| s.apply_task = None);
    let query: String = query.chars().take(MAX_QUERY_LENGTH).collect();
    let route = with(cx, |s, cx| {
        s.set_field_text(&query, cx);
        if !query.trim().is_empty() {
            s.add_to_history(&query, context(s.route));
        }
        s.open = false;
        s.active_index = -1;
        cx.notify();
        s.route
    })
    .unwrap_or("library");
    window.blur(cx);
    // the library applies it now; elsewhere the catalogue opens on it
    crate::shell::submit_search(query, route == "library", cx);
}

fn select_suggestion(item: &Suggestion, window: &mut Window, cx: &mut App) {
    with(cx, |s, cx| {
        s.open = false;
        s.active_index = -1;
        cx.notify();
    });
    window.blur(cx);
    crate::shell::navigate(
        crate::nav::GameRoute {
            shop: item.shop.clone(),
            object_id: item.object_id.clone(),
            title: item.title.clone(),
        }
        .path(),
        cx,
    );
}

/// Library suggestions: a substring match, or the query's letters in order.
fn library_suggestions(query: &str, limit: usize) -> Vec<Suggestion> {
    let normalized = query.trim().to_lowercase();
    if normalized.chars().count() < 2 {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for group in app::library().iter() {
        if matches.len() >= limit {
            break;
        }
        let title = group.game.title().to_string();
        let lower = title.to_lowercase();
        let found = lower.contains(&normalized) || {
            let mut wanted = normalized.chars().peekable();
            for c in lower.chars() {
                if wanted.peek() == Some(&c) {
                    wanted.next();
                }
            }
            wanted.peek().is_none()
        };
        if found {
            matches.push(Suggestion {
                icon_url: group
                    .game
                    .get("iconUrl")
                    .and_then(Value::as_str)
                    .filter(|u| !u.is_empty())
                    .map(str::to_string),
                title,
                object_id: group.catalogue_object_id.clone(),
                shop: group.catalogue_shop.clone(),
            });
        }
    }
    matches
}

/// The highlight: whole words of the query, merged, in order: (text,
/// highlighted).
fn highlight(text: &str, query: &str) -> Vec<(String, bool)> {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if words.is_empty() {
        return vec![(text.to_string(), false)];
    }
    let lower = text.to_lowercase();
    // byte offsets line up only while lowercasing keeps lengths; otherwise skip
    if lower.len() != text.len() {
        return vec![(text.to_string(), false)];
    }
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for word in &words {
        let mut from = 0;
        while let Some(found) = lower[from..].find(word.as_str()) {
            let start = from + found;
            let end = start + word.len();
            let before_ok = start == 0 || lower[..start].ends_with(char::is_whitespace);
            let after_ok = end == lower.len() || lower[end..].starts_with(char::is_whitespace);
            if before_ok && after_ok {
                ranges.push((start, end));
            }
            from = start + word.len().max(1);
            if from >= lower.len() {
                break;
            }
        }
    }
    if ranges.is_empty() {
        return vec![(text.to_string(), false)];
    }
    ranges.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    let mut parts = Vec::new();
    let mut last = 0;
    for (start, end) in merged {
        if start > last {
            parts.push((text[last..start].to_string(), false));
        }
        parts.push((text[start..end].to_string(), true));
        last = end;
    }
    if last < text.len() {
        parts.push((text[last..].to_string(), false));
    }
    parts
}

impl Search {
    fn field_text(&self, cx: &App) -> String {
        self.field
            .as_ref()
            .and_then(|f| f.upgrade())
            .map(|f| f.read(cx).as_str().to_string())
            .unwrap_or_default()
    }

    fn set_field_text(&self, text: &str, cx: &mut Context<Self>) {
        if let Some(field) = self.field.as_ref().and_then(|f| f.upgrade())
            && field.read(cx).as_str() != text
        {
            crate::services::analytics::filled(text);
            field.update(cx, |t, cx| t.emplace(text, cx));
        }
    }

    fn visible_history(&self) -> Vec<String> {
        let context = context(self.route);
        self.history
            .iter()
            .filter(|e| e.context == context)
            .take(3)
            .map(|e| e.query.clone())
            .collect()
    }

    fn total(&self) -> usize {
        self.visible_history().len() + self.suggestions.len()
    }

    fn save_history(&self) {
        let history: Vec<Value> = self
            .history
            .iter()
            .map(|e| json!({ "query": e.query, "timestamp": e.timestamp, "context": e.context }))
            .collect();
        let _ = app::db().put(HISTORY_KEY, &history);
    }

    fn add_to_history(&mut self, query: &str, context: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let lower = query.to_lowercase();
        self.history.retain(|e| e.query.to_lowercase() != lower);
        self.history.insert(
            0,
            HistoryEntry {
                query: query.to_string(),
                timestamp: app::now_ms(),
                context: context.to_string(),
            },
        );
        self.history.truncate(MAX_HISTORY_ENTRIES);
        self.save_history();
    }

    /// The suggestions: they run while the dropdown is open and focused,
    /// never on the catalogue page.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.field_text(cx);
        let enabled = self.open && self.focused && self.route != "catalogue";
        self.generation += 1;
        let generation = self.generation;
        self.debounce = None;
        if !enabled || query.chars().count() < 2 {
            self.suggestions.clear();
            self.loading = false;
            cx.notify();
            return;
        }
        if self.route == "library" {
            self.suggestions = library_suggestions(&query, 3);
            self.suggestions_query = query;
            self.loading = false;
            cx.notify();
            return;
        }
        let shop = self.shop;
        let key = format!("{}_3_{shop}", query.to_lowercase());
        if let Some(cached) = self.cache.get(&key).cloned() {
            self.suggestions = cached;
            self.suggestions_query = query;
            self.loading = false;
            cx.notify();
            return;
        }
        // catalogue suggestions, 300ms after typing stops
        self.debounce = Some(cx.spawn(async move |s, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = s.update(cx, |s, cx| {
                s.fetch_catalogue(query, shop, key, generation, cx)
            });
        }));
        cx.notify();
    }

    fn fetch_catalogue(
        &mut self,
        query: String,
        shop: &'static str,
        key: String,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        self.loading = true;
        cx.notify();
        let api = app::api();
        let weak = cx.entity().downgrade();
        let q = query.clone();
        ui_thread::spawn(
            "search-suggestions",
            move || {
                api.get(
                    "/catalogue/search/suggestions",
                    &[("query", q), ("limit", "3".into()), ("shop", shop.into())],
                    Options::public(),
                )
            },
            move |response, cx| {
                let _ = weak.update(cx, |s, cx| {
                    if s.generation != generation {
                        return;
                    }
                    let list: Vec<Suggestion> = match response {
                        Ok(Value::Array(items)) => items
                            .iter()
                            .map(|item| {
                                let text =
                                    |k: &str| item.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                                Suggestion {
                                    title: text("title"),
                                    object_id: text("objectId"),
                                    shop: text("shop"),
                                    icon_url: Some(text("iconUrl")).filter(|u| !u.is_empty()),
                                }
                            })
                            .collect(),
                        Ok(_) => Vec::new(),
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to fetch catalogue suggestions: {error}");
                            Vec::new()
                        }
                    };
                    s.cache.insert(key, list.clone());
                    s.suggestions = list;
                    s.suggestions_query = query;
                    s.loading = false;
                    cx.notify();
                });
            },
        );
    }

    fn icon(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.icons.get(url) {
            return image.clone();
        }
        self.icons.insert(url.to_string(), None);
        let key = url.to_string();
        let device = (16.0 * app::scale()).ceil() as u32;
        let weak = cx.entity().downgrade();
        app::loader().run(move |http| {
            let source: media::Source = key.clone().into();
            let Some(decoded) = media::fetch(http, &source).and_then(|b| media::open_bytes(&b))
            else {
                return;
            };
            let pixels = media::to_pixels(decoded, Op::MaxWidth(device));
            let image = Arc::new(RenderImage::new(vec![::image::Frame::new(
                pixels.into_bgra(),
            )]));
            ui_thread::invoke(move |cx| {
                let _ = weak.update(cx, |s, cx| {
                    s.icons.insert(key, Some(image));
                    cx.notify();
                });
            });
        });
        None
    }

    fn visible(&self, cx: &App) -> bool {
        self.open
            && self.focused
            && (!self.field_text(cx).is_empty()
                || !self.visible_history().is_empty()
                || !self.suggestions.is_empty()
                || self.loading)
    }
}

/// __item: 35px, 12px in, the window background on hover or when active.
fn row(id: SharedString, active: bool) -> gpui::Stateful<gpui::Div> {
    use crate::custom_theme::{apply, slot};
    // button.search-dropdown__item {--active}
    let item = if active {
        slot::SEARCH_DROPDOWN_ITEM_ACTIVE
    } else {
        slot::SEARCH_DROPDOWN_ITEM
    };
    div()
        .id(id.clone())
        .group(id)
        .relative()
        .h(px(35.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(if active {
            hex(theme::BACKGROUND)
        } else {
            white(0.0)
        })
        .map(|d| {
            apply::boxed(
                apply::text(apply::surface(d, item, 0.), item),
                item,
                apply::BoxProps::INNER_HEIGHT,
            )
        })
        .transitions(move |t| apply::eased(t.bg(millis(100).with_easing(ease)), item))
        .hover(move |s| apply::hover(s.bg(hex(theme::BACKGROUND)), item))
        .cursor_pointer()
}

fn section_header(title: SharedString) -> gpui::Div {
    div()
        .px(px(12.))
        .pt(px(8.))
        .pb(px(12.))
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .text_size(px(theme::SMALL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(theme::MUTED))
                // span.search-dropdown__section-title
                .map(|d| {
                    crate::custom_theme::apply::text(
                        d,
                        crate::custom_theme::slot::SEARCH_DROPDOWN_TITLE,
                    )
                })
                .child(title.to_uppercase()),
        )
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(anchor) = self.anchor.filter(|_| self.visible(cx)) else {
            return div().into_any_element();
        };
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let width = f32::from(anchor.size.width);
        let x = f32::from(anchor.origin.x).min(vw - width - 10.0).max(10.0);
        let y = (f32::from(anchor.origin.y) + f32::from(anchor.size.height) + 4.0)
            .min(vh - 60.0)
            .max(10.0);
        let history = self.visible_history();
        let suggestions = self.suggestions.clone();
        let query = self.suggestions_query.clone();
        let active = self.active_index;
        let mut body = div().flex().flex_col();
        if !history.is_empty() {
            let rows: Vec<AnyElement> = history
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let (pick, remove) = (q.clone(), q.clone());
                    let id: SharedString = format!("search-history-{i}").into();
                    let remove_group: SharedString = format!("search-history-remove-{i}").into();
                    row(id.clone(), active == i as i32)
                        .relative()
                        // not a listener: execute updates the Search this
                        // listener would hold (a double lease)
                        .on_click(move |_, window, cx| execute(&pick, window, cx))
                        .child(
                            svg()
                                .path(icon("clock-16"))
                                .size(px(16.))
                                .flex_none()
                                .text_color(hex(theme::MUTED)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(0xdadbe1))
                                .child(q.clone()),
                        )
                        // __item-remove: over the row's end, 8px in; fades in
                        // with the row's hover (0.15s), the error tint on its own
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .right(px(8.))
                                .flex()
                                .items_center()
                                .child(crate::components::title_tip::title(
                                    div()
                                        .id(remove_group.clone())
                                        .group(remove_group.clone())
                                        .size(px(20.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .opacity(0.0)
                                        .transitions(|t| {
                                            t.opacity(gpui::millis(150).with_easing(theme::ease))
                                        })
                                        .group_hover(id.clone(), |s| s.opacity(1.0))
                                        .hover(|s| s.bg(theme::rgba8(225, 29, 72, 0.18)))
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            cx.stop_propagation();
                                            s.history.retain(|e| e.query != remove);
                                            s.save_history();
                                            cx.notify();
                                        }))
                                        .child(
                                            svg()
                                                .path(icon("x-small"))
                                                .size(px(12.))
                                                .text_color(hex(theme::MUTED))
                                                .group_hover(remove_group, |s| {
                                                    s.text_color(hex(theme::ERROR))
                                                }),
                                        ),
                                    crate::app::tr("header.remove_from_history"),
                                )),
                        )
                        .into_any_element()
                })
                .collect();
            body = body.child(
                div()
                    .py(px(4.))
                    .flex()
                    .flex_col()
                    .child(
                        section_header(tr("header.recent_searches")).child(
                            div()
                                .id("search-clear-history")
                                .text_size(px(theme::TINY_SIZE))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .hover(|s| s.text_color(hex(theme::MUTED)))
                                .cursor_pointer()
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.history.clear();
                                    let _ = app::db().delete(HISTORY_KEY);
                                    cx.notify();
                                }))
                                .child(tr("header.clear_history").to_uppercase()),
                        ),
                    )
                    .children(rows),
            );
        }
        if !history.is_empty() && (!suggestions.is_empty() || self.loading) {
            body = body.child(div().h(px(1.)).bg(theme::border()));
        }
        if !suggestions.is_empty() || self.loading {
            let show_shop_switch = self.route != "library";
            let shop = self.shop;
            let shop_button = |id: &'static str,
                               glyph: &'static str,
                               size: f32,
                               keep: bool,
                               tip: &'static str,
                               which: &'static str,
                               cx: &mut Context<Self>| {
                let on = shop == which;
                let hover_group = SharedString::from(format!("{id}-hover"));
                let el = div()
                    .id(id)
                    .group(hover_group.clone())
                    .w(px(24.))
                    .h(px(20.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if on { theme::border() } else { white(0.0) })
                    .bg(if on { white(0.06) } else { white(0.0) })
                    .transitions(|t| {
                        t.bg(gpui::millis(150).with_easing(theme::ease))
                            .border_color(gpui::millis(150).with_easing(theme::ease))
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.shop = which;
                        s.refresh(cx);
                    }))
                    .child(if keep {
                        img(icon(glyph)).size(px(size)).into_any_element()
                    } else {
                        // muted when chosen or under the pointer (0.15s)
                        svg()
                            .path(icon(glyph))
                            .size(px(size))
                            .text_color(if on {
                                hex(theme::MUTED)
                            } else {
                                hex(theme::BODY)
                            })
                            .group_hover(hover_group, |s| s.text_color(hex(theme::MUTED)))
                            .transitions(|t| {
                                t.text_color(gpui::millis(150).with_easing(theme::ease))
                            })
                            .into_any_element()
                    });
                crate::components::tooltip::attach(
                    el,
                    id,
                    tip,
                    crate::components::tooltip::Place::Bottom,
                )
            };
            let header = section_header(tr("header.suggestions")).when(show_shop_switch, |d| {
                d.child(
                    div()
                        .w(px(56.))
                        .h(px(26.))
                        .p(px(2.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(theme::border())
                        .bg(hex(theme::BACKGROUND))
                        .flex()
                        .gap(px(2.))
                        .child(shop_button(
                            "search-shop-pc",
                            "device-desktop-14",
                            14.,
                            false,
                            "PC",
                            "steam",
                            cx,
                        ))
                        .child(shop_button(
                            "search-shop-classics",
                            "classics",
                            16.,
                            true,
                            "Classics",
                            "launchbox",
                            cx,
                        )),
                )
            });
            let history_len = history.len() as i32;
            let mut rows: Vec<AnyElement> = Vec::new();
            for (i, item) in suggestions.iter().enumerate() {
                let picture = item.icon_url.clone().and_then(|url| self.icon(&url, cx));
                let has_icon = item.icon_url.is_some();
                let pick = item.clone();
                let parts = highlight(&item.title, &query);
                rows.push(
                    row(
                        format!("search-suggestion-{i}").into(),
                        active == history_len + i as i32,
                    )
                    // not a listener: select_suggestion updates the Search
                    // ("cannot update Search while it is already being updated")
                    .on_click(move |_, window, cx| select_suggestion(&pick, window, cx))
                    .child(if has_icon {
                        div()
                            .size(px(16.))
                            .flex_none()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .children(
                                picture.map(|p| crate::components::cover::cover_rounded(p, 4.0)),
                            )
                            .into_any_element()
                    } else {
                        svg()
                            .path(icon("search"))
                            .size(px(16.))
                            .flex_none()
                            .text_color(hex(theme::MUTED))
                            .into_any_element()
                    })
                    // whole-word matches highlighted
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .flex()
                            .items_center()
                            .text_size(px(theme::BODY_SIZE))
                            .children(parts.into_iter().map(|(text, mark)| {
                                if mark {
                                    div()
                                        .px(px(2.))
                                        .h(px(18.))
                                        .rounded(px(4.))
                                        .bg(theme::rgba8(255, 193, 7, 0.4))
                                        .flex()
                                        .items_center()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(0xffa000))
                                        .child(text)
                                } else {
                                    div().text_color(hex(0xdadbe1)).child(text)
                                }
                            })),
                    )
                    .into_any_element(),
                );
            }
            body = body.child(
                div()
                    .py(px(4.))
                    .flex()
                    .flex_col()
                    .child(header)
                    .when(suggestions.is_empty(), |d| {
                        d.child(
                            div()
                                .h(px(51.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(theme::MUTED))
                                .child(tr("header.loading")),
                        )
                    })
                    .children(rows),
            );
        }
        div()
            .id("search-dropdown")
            .occlude()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .max_h(px(350.))
            .overflow_y_scroll()
            .rounded(px(8.))
            .bg(hex(theme::DARK_BACKGROUND))
            .border_1()
            .border_color(theme::border())
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(4.), theme::black(0.3)).blur_radius(px(12.)),
            ])
            // div.search-dropdown
            .map(|d| {
                crate::custom_theme::apply::surface(
                    d,
                    crate::custom_theme::slot::SEARCH_DROPDOWN,
                    8.,
                )
            })
            // a press here keeps the field's focus (the 200ms blur waits for the click)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(body)
            .into_any_element()
    }
}
