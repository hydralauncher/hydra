//! The language picker modal: the search field over a 3-column grid of
//! languages, in their own names (sorted ignoring case and accents), the
//! current one checked. Picking one writes the local `language` preference
//! and closes.
//!
//! A search that hides the focused card moves the focus to its
//! replacement, or to the search field when no card is left. Not supported
//! yet: the grid scrolls with the modal's content, not on its own (the
//! shared Modal's content is the scroller).

use std::sync::OnceLock;
use std::time::Instant;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px, relative,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use crate::big_picture::components::input::{Input, InputExtras, InputField, InputState};
use crate::big_picture::components::modal::{Modal, ModalMotion, ModalStyle};
use crate::big_picture::components::{css, fx, icon};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;

const SEARCH_INPUT_ID: &str = "language-picker-search-input";
const GRID_REGION_ID: &str = "language-picker-grid-region";
const COLUMNS: usize = 3;

fn card_focus_id(key: &str) -> String {
    format!("language-picker-item-{}", key.to_lowercase())
}

/// The modal's state: its motion and the search field.
#[derive(Default)]
pub struct LanguageModalState {
    pub motion: ModalMotion,
    pub search: Option<InputState>,
}

/// One language.
struct Option_ {
    key: &'static str,
    native: String,
    english: String,
    flag: Option<&'static str>,
}

/// The languages, sorted once.
fn options() -> &'static Vec<Option_> {
    static OPTIONS: OnceLock<Vec<Option_>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut options: Vec<Option_> = hydra_i18n::languages()
            .map(|key| Option_ {
                key,
                native: hydra_i18n::language_name(key).unwrap_or_else(|| key.to_string()),
                english: hydra_i18n::names::language_display_name(Some(key), "en"),
                flag: super::general::language_flag(key),
            })
            .collect();
        // ignoring case and accents
        let collator = {
            let mut options = icu_collator::options::CollatorOptions::default();
            options.strength = Some(icu_collator::options::Strength::Primary);
            icu_collator::Collator::try_new(Default::default(), options)
                .expect("the root collation data")
        };
        options.sort_by(|a, b| collator.compare(&a.native, &b.native));
        options
    })
}

/// The search's form: accents off, lower case.
fn normalize(value: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    value
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// The current language: the preference, else one with its base, else
/// English.
fn current_language() -> String {
    let prefs = crate::app::preferences();
    let wanted = prefs
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("en");
    let keys: Vec<&str> = hydra_i18n::languages().collect();
    if keys.contains(&wanted) {
        return wanted.to_string();
    }
    let base = wanted.split('-').next().unwrap_or(wanted);
    keys.iter()
        .find(|k| k.split('-').next() == Some(base))
        .map_or_else(|| "en".to_string(), |k| k.to_string())
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut LanguageModalState)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.language);
            cx.notify();
        });
    }
}

/// Opens the modal (the Language button).
pub fn open(cx: &mut App) {
    with_state(cx, |state| state.motion.set_visible(true, Instant::now()));
}

/// Closes the modal: it leaves; the search clears.
fn close(cx: &mut App) {
    let search = crate::big_picture::root().and_then(|root| {
        root.read(cx)
            .pages
            .settings
            .language
            .search
            .as_ref()
            .map(|s| s.text.clone())
    });
    if let Some(text) = search {
        text.update(cx, |text, cx| text.emplace("", cx));
    }
    with_state(cx, |state| state.motion.set_visible(false, Instant::now()));
}

/// Picks a language: the local preference, then close.
fn select(key: &'static str, cx: &mut App) {
    super::section::update_preference("language", Value::String(key.into()), cx);
    close(cx);
}

thread_local! {
    /// Each card's (row, column) in the last frame's grid.
    static COORDINATES: std::cell::RefCell<std::collections::HashMap<String, (usize, usize)>> =
        std::cell::RefCell::default();
}

/// The focus for a card the search hid: the visible card in its column
/// nearest its row, else the first one.
fn replacement_focus_id(ids: &[String], previous: Option<(usize, usize)>) -> Option<String> {
    let first = ids.first()?.clone();
    let Some((row, column)) = previous else {
        return Some(first);
    };
    ids.iter()
        .enumerate()
        .filter(|(index, _)| index % COLUMNS == column)
        .min_by_key(|(index, _)| (index / COLUMNS).abs_diff(row))
        .map(|(_, id)| id.clone())
        .or(Some(first))
}

/// The effect on the filtered cards: no card left puts the focus on the
/// search field; a focused card the search hid gives it to its replacement
/// (on the next frame).
fn replace_hidden_focus(ids: &[String], window: &mut Window) {
    let current = nav::current_focus_id();
    if ids.is_empty() {
        if current.as_deref() != Some(SEARCH_INPUT_ID) {
            nav::request_focus_when_available(SEARCH_INPUT_ID, window);
        }
    } else if let Some(current) =
        current.filter(|c| c.starts_with("language-picker-item-") && !ids.contains(c))
    {
        let previous = COORDINATES.with(|c| c.borrow().get(&current).copied());
        if let Some(id) = replacement_focus_id(ids, previous) {
            nav::request_focus_when_available(&id, window);
        }
    }
    COORDINATES.with(|c| {
        let mut c = c.borrow_mut();
        c.clear();
        for (index, id) in ids.iter().enumerate() {
            c.insert(id.clone(), (index / COLUMNS, index % COLUMNS));
        }
    });
}

/// The portal, while the modal is mounted.
pub fn render(state: &LanguageModalState, window: &mut Window, cx: &App) -> Option<AnyElement> {
    let search = state.search.as_ref()?;
    let term = normalize(search.value(cx).trim());
    let current = current_language();
    let items: Vec<&Option_> = options()
        .iter()
        .filter(|o| {
            term.is_empty()
                || normalize(&o.native).contains(&term)
                || normalize(&o.english).contains(&term)
        })
        .collect();
    let ids: Vec<String> = items.iter().map(|o| card_focus_id(o.key)).collect();
    replace_hidden_focus(&ids, window);
    let style = ModalStyle {
        width: 920f32.min(f32::from(window.viewport_size().width) - theme::spacing(8.)),
        content_padding: (0., 0., 0., 0.),
        ..ModalStyle::default()
    };
    Modal {
        layer_id: "language-picker-modal".into(),
        title: "Language Selector".into(),
        description: Some("Choose your preferred system language.".into()),
        initial_focus_id: Some(SEARCH_INPUT_ID.into()),
        on_close: Handler::new(|_, cx| close(cx)),
        close_on_backdrop: true,
        close_on_b: true,
        busy: false,
        style: style.clone(),
        cover_image: None,
    }
    .render(&state.motion, window, |window| {
        let width = style.width - 2. - 2. * theme::spacing(6.);
        let card_w = (width - theme::spacing(4.) * (COLUMNS - 1) as f32) / COLUMNS as f32;
        Group::vertical("language-picker-content")
            .generated()
            .scope(|| {
                let field = InputField {
                    input: Input {
                        state: search,
                        focus_id: SEARCH_INPUT_ID,
                        placeholder: "Search language".into(),
                        icon_left: Some("magnifying-glass"),
                        navigation_overrides: Some(
                            FocusOverrides::new()
                                .with(
                                    FocusDirection::Down,
                                    ids.first()
                                        .map(|id| FocusOverrideTarget::item(id))
                                        .unwrap_or(FocusOverrideTarget::Block),
                                )
                                .with(FocusDirection::Up, FocusOverrideTarget::Block),
                        ),
                        collapsed: false,
                    },
                    extras: InputExtras {
                        icon_left_size: Some(20.),
                        ..Default::default()
                    },
                }
                .render(window);
                let grid = if items.is_empty() {
                    div()
                        .py(px(theme::spacing(6.)))
                        .text_size(px(14.))
                        .text_center()
                        .text_color(theme::text_secondary())
                        .child("No languages found.")
                        .into_any_element()
                } else {
                    Group::grid(GRID_REGION_ID).scope(|| {
                        let cards: Vec<AnyElement> = items
                            .iter()
                            .enumerate()
                            .map(|(index, option)| {
                                render_card(
                                    option,
                                    index,
                                    &ids,
                                    option.key == current,
                                    card_w,
                                    window,
                                )
                            })
                            .collect();
                        let mut rows: Vec<AnyElement> = Vec::new();
                        let mut cards = cards.into_iter().peekable();
                        while cards.peek().is_some() {
                            let mut row: Vec<AnyElement> = cards.by_ref().take(COLUMNS).collect();
                            // three equal tracks share the row's width
                            // (fractional: the third column at 1115.66, not
                            // 1115), and a short last row keeps them
                            while row.len() < COLUMNS {
                                // the card's padding and border: the same
                                // flex base size, the same share
                                row.push(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .px(px(theme::spacing(4.)))
                                        .border_1()
                                        .border_color(gpui::transparent_black())
                                        .into_any_element(),
                                );
                            }
                            rows.push(
                                div()
                                    .flex()
                                    .gap(px(theme::spacing(4.)))
                                    .children(row)
                                    .into_any_element(),
                            );
                        }
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(theme::spacing(4.)))
                            .child(nav::elements::region_probe(GRID_REGION_ID))
                            .children(rows)
                            .into_any_element()
                    })
                };
                // the content scrolls once the dialog is held to the window's
                // height less 64px (1280x720): its text is grayscale then; when
                // everything fits (1920, 2560) the text is LCD
                let rows = items.len().div_ceil(COLUMNS) as f32;
                let content_h = theme::spacing(6.) * 2.
                    + 44.
                    + theme::spacing(4.)
                    + rows * 52.
                    + (rows - 1.).max(0.) * theme::spacing(4.);
                let body_h = (f32::from(window.viewport_size().height) - 64.) - 2. - 95. - 1.;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(4.)))
                    .p(px(theme::spacing(6.)))
                    .when(content_h > body_h, |d| d.grayscale_text())
                    .child(field)
                    .child(grid)
                    .into_any_element()
            })
    })
}

/// One language card.
fn render_card(
    option: &Option_,
    index: usize,
    ids: &[String],
    selected: bool,
    // the track's width (the row shares it out now)
    _width: f32,
    _window: &mut Window,
) -> AnyElement {
    let id = ids[index].clone();
    let (row, column) = (index / COLUMNS, index % COLUMNS);
    let at = |r: usize, c: usize| ids.get(r * COLUMNS + c).filter(|_| c < COLUMNS);
    let target = |id: Option<&String>| {
        id.map(|id| FocusOverrideTarget::item(id))
            .unwrap_or(FocusOverrideTarget::Block)
    };
    // down: the same column below, else the next row's last card
    let down = (((row + 1) * COLUMNS) < ids.len())
        .then(|| at(row + 1, column).unwrap_or_else(|| &ids[ids.len() - 1]));
    let overrides = FocusOverrides::new()
        .with(
            FocusDirection::Left,
            target(column.checked_sub(1).and_then(|c| at(row, c))),
        )
        .with(FocusDirection::Right, target(at(row, column + 1)))
        .with(
            FocusDirection::Up,
            match row {
                0 => FocusOverrideTarget::item(SEARCH_INPUT_ID),
                _ => target(at(row - 1, column)),
            },
        )
        .with(FocusDirection::Down, target(down));

    let focus_visible = nav::is_focus_visible(&id);
    let hovered = nav::pointer_events() && fx::hovered(&id);
    let mix = crate::theme::mix;
    let border = if focus_visible {
        theme::white(0.7)
    } else if hovered {
        // the secondary border mixed 65% with white
        theme::color_mix(theme::secondary_border(), theme::white(1.), 0.35)
    } else {
        theme::secondary_border()
    };
    let background = if hovered {
        mix(theme::black(1.), theme::secondary(), 0.7)
    } else if selected {
        mix(theme::black(1.), theme::secondary(), 0.82)
    } else {
        theme::background()
    };
    let key = option.key;
    let label = option.native.clone();
    FocusItem::new(id.clone())
        .label(label.clone())
        .navigation_overrides(overrides)
        .on_click(Handler::new(move |_, cx| select(key, cx)))
        .wrap(
            fx::track_hover(div().id(SharedString::from(id.clone())), id)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(theme::spacing(4.)))
                // an equal track: no base width, grown to its share
                .flex_1()
                .min_w_0()
                .h(px(52.))
                .px(px(theme::spacing(4.)))
                .rounded(px(theme::spacing(2.)))
                .border_1()
                .border_color(border)
                .bg(background)
                .text_color(theme::text())
                .transitions(|t| {
                    t.border_color(css(200, crate::theme::ease_in_out))
                        .bg(css(200, crate::theme::ease_in_out))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::spacing(4.)))
                        .min_w_0()
                        .children(option.flag.map(|cc| {
                            gpui::img(SharedString::from(format!(
                                "images/language-flags/{cc}.svg"
                            )))
                            .w(px(24.))
                            .h(px(16.))
                            .flex_none()
                            .rounded(px(2.))
                        }))
                        .when(option.flag.is_none(), |d| {
                            d.child(icon("globe-hemisphere-west", 18., theme::text()))
                        })
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(14.))
                                .line_height(relative(1.2))
                                .child(label),
                        ),
                )
                .when(selected, |d| {
                    d.child(icon("check-circle-fill", 18., theme::text()))
                }),
        )
        .into_any_element()
}

/// The search field's state: made while the modal is mounted.
pub fn ensure_search(
    state: &mut LanguageModalState,
    cx: &mut gpui::Context<crate::big_picture::app::BigPicture>,
) {
    let mounted = state.motion.mounted(Instant::now());
    if mounted && state.search.is_none() {
        state.search = Some(InputState::new(cx));
    } else if !mounted && state.search.is_some() {
        state.search = None;
    }
}
