//! A title field that suggests IGDB games as the user types, with the year
//! that tells two games with the same title apart. The typed title always
//! stays possible.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, deferred,
    div, prelude::*, px,
};
use gpui_elements::editable_text::actions::Enter;
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::igdb::{self, Title};

use crate::app::{self, tr, tr_with};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::theme::{self, black, hex, white};
use crate::{overlay, ui_thread};

const DEBOUNCE: Duration = Duration::from_millis(250);
const SHOWN: usize = 6;
const ROW_HEIGHT: f32 = 36.;
const FIELD_HEIGHT: f32 = 40.;
const LIST_GAP: f32 = 4.;

gpui::actions!(
    title_suggestions,
    [
        /// Up: the previous game.
        SuggestionUp,
        /// Down: the next game (opening the list).
        SuggestionDown,
        /// Escape: the list closes, and only then the modal.
        SuggestionEscape,
    ]
);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    let context = Some("TitleSuggestions > EditableText");
    vec![
        gpui::KeyBinding::new("up", SuggestionUp, context),
        gpui::KeyBinding::new("down", SuggestionDown, context),
        gpui::KeyBinding::new("escape", SuggestionEscape, context),
    ]
}

pub enum SuggestionEvent {
    /// The text changed, by hand or with a picked game.
    Changed,
    Picked(Title),
}

pub struct TitleSuggestions {
    id: SharedString,
    field: Entity<EditableTextState>,
    /// The title that `games` answers.
    searched: String,
    games: Vec<Title>,
    is_open: bool,
    pointed: Option<usize>,
    picked: Option<Title>,
    /// A title set by code does not open the list.
    quiet: Option<String>,
    enabled: bool,
    /// The typed title is an answer too.
    can_keep: bool,
    pending: Option<Task<()>>,
    _sub: gpui::Subscription,
}

impl EventEmitter<SuggestionEvent> for TitleSuggestions {}

impl TitleSuggestions {
    pub fn new(id: &'static str, cx: &mut Context<Self>) -> Self {
        let field = text_state(cx);
        let sub = cx.subscribe(&field, |list: &mut Self, _, _: &TextChanged, cx| {
            list.changed(cx)
        });
        Self {
            id: id.into(),
            field,
            searched: String::new(),
            games: Vec::new(),
            is_open: false,
            pointed: None,
            picked: None,
            quiet: None,
            enabled: true,
            can_keep: true,
            pending: None,
            _sub: sub,
        }
    }

    /// Only a game of the list is an answer.
    pub fn only_picks(mut self) -> Self {
        self.can_keep = false;
        self
    }

    pub fn field(&self) -> &Entity<EditableTextState> {
        &self.field
    }

    pub fn text(&self, cx: &gpui::App) -> String {
        self.field.read(cx).as_str().trim().to_string()
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.enabled != enabled {
            self.enabled = enabled;
            self.is_open &= enabled;
            cx.notify();
        }
    }

    /// Sets the title without opening the list.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.quiet = Some(text.trim().to_string());
        self.is_open = false;
        self.field.update(cx, |field, cx| field.emplace(text, cx));
        cx.notify();
    }

    /// The game behind the title: the picked one, or the only one with
    /// exactly this title.
    pub fn game(&self, cx: &gpui::App) -> Option<Title> {
        let text = self.text(cx);
        self.picked
            .clone()
            .filter(|game| game.title == text)
            .or_else(|| {
                (self.searched == text)
                    .then(|| igdb::only_match(&self.games, &text).cloned())
                    .flatten()
            })
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if self.picked.as_ref().is_some_and(|game| game.title != text) {
            self.picked = None;
        }
        self.pointed = None;
        self.pending = None;
        if text.chars().count() < igdb::TITLE_MIN_CHARS {
            self.is_open = false;
            self.games.clear();
            self.searched.clear();
        } else if self.picked.is_none() && text != self.searched {
            if let Some(games) = igdb::kept_titles(&text) {
                self.show(text, games, cx);
                cx.emit(SuggestionEvent::Changed);
                return;
            }
            self.pending = Some(cx.spawn(async move |list: WeakEntity<Self>, cx| {
                cx.background_executor().timer(DEBOUNCE).await;
                let _ = list.update(cx, |list, cx| list.search(text, cx));
            }));
        }
        cx.emit(SuggestionEvent::Changed);
        cx.notify();
    }

    fn search(&mut self, text: String, cx: &mut Context<Self>) {
        let api = app::api();
        let weak = cx.entity().downgrade();
        let wanted = text.clone();
        ui_thread::spawn(
            "title-suggestions",
            move || igdb::titles(&api, &wanted),
            move |answer, cx| {
                let _ = weak.update(cx, |list, cx| {
                    if list.text(cx) != text {
                        return;
                    }
                    let games = answer
                        .inspect_err(|error| log::warn!("[igdb] titles: {error}"))
                        .unwrap_or_default();
                    list.show(text, games, cx);
                });
            },
        );
    }

    /// Shows what was found for `text`.
    fn show(&mut self, text: String, games: Vec<Title>, cx: &mut Context<Self>) {
        self.games = games;
        let quiet = self.quiet.take().is_some_and(|quiet| quiet == text);
        self.is_open = self.enabled && !quiet && self.picked.is_none() && !self.games.is_empty();
        self.searched = text;
        self.pointed = None;
        cx.notify();
    }

    fn shown(&self) -> &[Title] {
        &self.games[..self.games.len().min(SHOWN)]
    }

    /// The games answer an older text, until the search for this one ends.
    fn is_stale(&self, cx: &gpui::App) -> bool {
        self.searched != self.text(cx)
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.is_open = false;
        self.pointed = None;
        cx.notify();
    }

    fn pick(&mut self, game: Title, cx: &mut Context<Self>) {
        self.picked = Some(game.clone());
        self.close(cx);
        self.field
            .update(cx, |field, cx| field.emplace(&game.title, cx));
        cx.emit(SuggestionEvent::Picked(game));
    }

    /// Up and Down go through the games and the "Keep" row, and around.
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.games.is_empty() || !self.enabled || self.is_stale(cx) {
            return;
        }
        if !self.is_open {
            self.is_open = true;
            self.pointed = Some(0);
            cx.notify();
            return;
        }
        let rows = self.shown().len() + usize::from(self.can_keep);
        self.pointed = Some(match (self.pointed, forward) {
            (None, true) => 0,
            (None, false) => rows - 1,
            (Some(row), true) => (row + 1) % rows,
            (Some(row), false) => (row + rows - 1) % rows,
        });
        cx.notify();
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        match self.pointed.and_then(|row| self.shown().get(row).cloned()) {
            Some(game) => self.pick(game, cx),
            None => self.close(cx),
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(format!("{}-row-{index}", self.id)))
            .h(px(ROW_HEIGHT))
            .px(px(10.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .cursor_pointer()
            .when(self.pointed == Some(index), |d| d.bg(white(0.08)))
            .on_hover(cx.listener(move |list, is_over: &bool, _, cx| {
                if *is_over {
                    list.pointed = Some(index);
                    cx.notify();
                }
            }))
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let games = self.shown().to_vec();
        let keep = games.len();
        let is_stale = self.is_stale(cx);
        let rows: Vec<AnyElement> = games
            .into_iter()
            .enumerate()
            .map(|(index, game)| {
                let picked = game.clone();
                let row = if is_stale {
                    div()
                        .id(SharedString::from(format!("{}-stale-{index}", self.id)))
                        .h(px(ROW_HEIGHT))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .opacity(theme::DISABLED_OPACITY)
                } else {
                    self.row(index, cx)
                        .on_click(cx.listener(move |list, _, _, cx| list.pick(picked.clone(), cx)))
                };
                row.gap(px(12.))
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::BODY_SIZE))
                            .text_color(hex(theme::MUTED))
                            .child(game.title),
                    )
                    .children(game.release_year.map(|year| {
                        div()
                            .flex_none()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(year.to_string())
                    }))
                    .into_any_element()
            })
            .collect();
        div()
            .occlude()
            .absolute()
            .top(px(FIELD_HEIGHT + LIST_GAP))
            .left_0()
            .right_0()
            .p(px(4.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::BACKGROUND))
            .shadow(vec![
                gpui::BoxShadow::new(px(0.), px(12.), black(0.6)).blur_radius(px(32.)),
            ])
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|list, _, _, cx| list.close(cx)))
            .children(rows)
            .children(self.can_keep.then(|| {
                div()
                    .mt(px(4.))
                    .pt(px(4.))
                    .border_t_1()
                    .border_color(white(0.1))
                    .child(
                        self.row(keep, cx)
                            .on_click(cx.listener(|list, _, _, cx| list.close(cx)))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(tr_with(
                                        "sidebar.custom_game_modal_keep_title",
                                        &[("title", self.text(cx).into())],
                                    )),
                            ),
                    )
            }))
            .into_any_element()
    }
}

impl Render for TitleSuggestions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self
            .is_open
            .then(|| deferred(self.render_list(cx)).priority(overlay::priority::MENU));
        div()
            .relative()
            .w_full()
            .key_context("TitleSuggestions")
            .on_action(cx.listener(|list, _: &SuggestionUp, _, cx| list.step(false, cx)))
            .on_action(cx.listener(|list, _: &SuggestionDown, _, cx| list.step(true, cx)))
            .on_action(cx.listener(|list, _: &SuggestionEscape, _, cx| {
                if list.is_open {
                    list.close(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|list, _: &Enter, _, cx| {
                if list.is_open {
                    list.enter(cx);
                } else {
                    cx.propagate();
                }
            }))
            .when(!self.enabled, |d| d.opacity(theme::DISABLED_OPACITY))
            .child(text_field(
                self.id.clone(),
                &self.field,
                tr("sidebar.custom_game_modal_enter_title"),
                FieldTheme::Primary,
            ))
            .children(list)
    }
}
