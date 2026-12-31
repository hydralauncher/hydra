//! A custom game's details from IGDB: the game is the one the user picked, or
//! the only one with its title. Without either, the page asks which game it is.

use std::sync::Arc;

use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use hydra_core::api::HydraApi;
use hydra_core::custom_games_sync::SHOP;
use hydra_core::igdb::{self, Link};
use hydra_db::{Db, keys};
use hydra_store::steam;
use serde_json::{Map, Value, json};

use super::{GamePage, data};
use crate::app::tr;
use crate::components::{ButtonTheme, button, toast};
use crate::theme::{self, hex};
use crate::title_suggestions::{SuggestionEvent, TitleSuggestions};

/// What the page shows of the IGDB game.
pub struct Details {
    app: Option<steam::AppDetails>,
    hltb: Vec<data::Hltb>,
    similar: Vec<data::Similar>,
}

pub struct Answer {
    request: u64,
    link: Link,
    /// No game could be told by the title alone.
    asks: bool,
    details: Option<Details>,
}

pub struct State {
    request: u64,
    link: Link,
    is_asking: bool,
    field: Option<Entity<TitleSuggestions>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            request: 0,
            link: Link::Unknown,
            is_asking: false,
            field: None,
        }
    }
}

struct Units {
    hours: String,
    minutes: String,
}

fn parse(answer: &Value, units: &Units) -> Details {
    let list = |key: &str| {
        answer
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    Details {
        app: answer.get("details").and_then(|details| {
            steam::parse_app_details(&json!({ "0": { "success": true, "data": details } }), 0)
        }),
        hltb: data::parse_hltb(&list("howLongToBeat"), &units.hours, &units.minutes),
        similar: data::parse_similar(&list("similar"), "steam", ""),
    }
}

/// The game's link, and whether the user has to say which game it is.
fn find_link(db: &Db, api: &HydraApi, object_id: &str) -> (Link, bool) {
    let record: Map<String, Value> = db
        .get_in(keys::GAMES, &keys::game(SHOP, object_id))
        .unwrap_or_default();
    let link = igdb::link(&record);
    if link != Link::Unknown {
        return (link, false);
    }
    let title = record.get("title").and_then(Value::as_str);
    let games = match igdb::titles(api, title.unwrap_or_default()) {
        Ok(games) => games,
        Err(error) => {
            log::warn!("[igdb] titles: {error}");
            return (link, false);
        }
    };
    let Some(game) = igdb::only_match(&games, title.unwrap_or_default()) else {
        return (link, true);
    };
    let link = igdb::suggest_link(db, object_id, game.id).unwrap_or_else(|error| {
        log::warn!("[igdb] could not keep the game of {object_id}: {error}");
        Link::Game(game.id)
    });
    (link, false)
}

fn fetch(
    db: Arc<Db>,
    api: Arc<HydraApi>,
    object_id: String,
    request: u64,
    units: Units,
    tx: data::Tx,
) {
    std::thread::spawn(move || {
        let (link, asks) = find_link(&db, &api, &object_id);
        let send = |details: Option<Details>| {
            let _ = tx.unbounded_send(data::Msg::Custom(Answer {
                request,
                link,
                asks,
                details,
            }));
        };
        let Link::Game(id) = link else {
            return send(None);
        };
        let kept = igdb::kept_game(&db, id);
        if let Some(kept) = &kept {
            send(Some(parse(kept, &units)));
        }
        // a kept answer shows at once; its update is for the next visit
        let answer = igdb::fetch_game(&db, &api, id);
        if kept.is_none() {
            send(answer.map(|answer| parse(&answer, &units)));
        }
    });
}

impl GamePage {
    pub(super) fn fetch_custom_details(&mut self) {
        self.custom.request += 1;
        fetch(
            self.shared.db.clone(),
            self.api.clone(),
            self.route.object_id.clone(),
            self.custom.request,
            Units {
                hours: crate::app::i18n().t("game_details.hours"),
                minutes: crate::app::i18n().t("game_details.minutes"),
            },
            self.tx.clone(),
        );
    }

    pub(super) fn apply_custom_details(&mut self, answer: Answer, cx: &mut Context<Self>) {
        if answer.request != self.custom.request {
            return;
        }
        self.custom.link = answer.link;
        self.custom.is_asking = answer.asks;
        self.clear_details();
        let Some(details) = answer.details else {
            self.details_done = true;
            return;
        };
        self.hltb = Some(details.hltb);
        self.similar = Some(details.similar);
        match details.app {
            Some(app) => {
                self.show_details(Some(app), cx);
                self.update_media_window();
            }
            None => self.details_done = true,
        }
    }

    /// Empties the page's body before another game's details.
    fn clear_details(&mut self) {
        self.details = None;
        self.release_date = SharedString::default();
        self.publisher = SharedString::default();
        self.desc.clear();
        self.desc_expanded = false;
        self.media.clear();
        self.gallery.index = 0;
        self.gallery.track.jump(0.0);
        self.lightbox = None;
        self.hltb = None;
        self.similar = None;
        self.similar_page = 0;
        self.similar_track.jump(0.0);
        for prefix in ["thumb:", "full:", "desc:"] {
            for key in self.images.keys_with_prefix(prefix) {
                self.images.forget(&key);
            }
        }
    }

    /// Keeps the user's answer; `None` says that IGDB does not have the game.
    fn choose_custom_game(&mut self, id: Option<i64>, cx: &mut Context<Self>) {
        if let Err(error) = igdb::set_link(&self.shared.db, &self.route.object_id, id) {
            log::error!("[igdb] could not keep the game: {error}");
            toast::error(error.to_string(), cx);
            return;
        }
        self.custom.is_asking = false;
        self.custom.field = None;
        self.fetch_custom_details();
        cx.notify();
    }

    fn match_field(&mut self, cx: &mut Context<Self>) -> Entity<TitleSuggestions> {
        if let Some(field) = &self.custom.field {
            return field.clone();
        }
        let field = cx.new(|cx| TitleSuggestions::new("custom-game-match", cx).only_picks());
        cx.subscribe(&field, |page, _, event: &SuggestionEvent, cx| {
            if let SuggestionEvent::Picked(game) = event {
                page.choose_custom_game(Some(game.id), cx);
            }
        })
        .detach();
        self.custom.field = Some(field.clone());
        field
    }

    /// "Which game is this?": the title search and "It isn't a listed game".
    pub(super) fn render_custom_match(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.route.shop != SHOP || !self.loaded || !self.custom.is_asking {
            return None;
        }
        let field = self.match_field(cx);
        Some(
            div()
                .w_full()
                .p(px(16.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::white(0.05))
                .bg(hex(theme::BACKGROUND))
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(theme::BODY_SIZE))
                                .line_height(px(20.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.custom_game_match_title")),
                        )
                        .child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .line_height(px(18.))
                                .text_color(hex(theme::MUTED))
                                .child(tr("game_details.custom_game_match_description")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(theme::BODY_SIZE))
                                .text_color(hex(theme::BODY))
                                .child(tr("game_details.custom_game_match_search")),
                        )
                        .child(field),
                )
                .child(
                    div().flex().child(
                        button("custom-game-unlisted", ButtonTheme::Outline)
                            .label(tr("game_details.custom_game_match_unlisted"))
                            .on_click(
                                cx.listener(|page, _, _, cx| page.choose_custom_game(None, cx)),
                            ),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The way to another game.
    pub(super) fn render_custom_change(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.route.shop != SHOP || !self.loaded {
            return None;
        }
        let change = match self.custom.link {
            Link::Game(_) => tr("game_details.custom_game_match_change"),
            Link::Unlisted if !self.custom.is_asking => tr("game_details.custom_game_match_title"),
            _ => return None,
        };
        Some(
            div()
                .flex()
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
                .text_color(hex(theme::SUBTLE))
                .child(
                    div()
                        .id("custom-game-change")
                        .cursor_pointer()
                        .underline()
                        .hover(|s| s.text_color(hex(theme::MUTED)))
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.custom.is_asking = !page.custom.is_asking;
                            cx.notify();
                        }))
                        .child(change),
                )
                .into_any_element(),
        )
    }
}
