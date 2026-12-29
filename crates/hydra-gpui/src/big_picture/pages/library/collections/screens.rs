//! What the open screen shows: where each picture belongs, the focus items
//! and the words.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, ElementTransform, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, point, prelude::*, px, size,
};
use hydra_bp_data::library_page::{self as data, CONCEALED_TAB};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::super::stage::{
    BACK, CREATE, DROP, FOCUS, GONE, Leave, OPEN, Pose, SCATTER, SLIDE, Target, quint,
};
use super::super::{LibraryPage, page_handler};
use super::draw::{Label, Panel, PanelKind, Picture};
use super::layout::{self, Area};
use super::{
    BROWSER_LAYER, COUNTED_FROM, Caption, Event, Pile, Screen, card_id, games_text,
    is_collection_tab,
};
use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::{Hint, Pad, Sizes, hints};
use crate::big_picture::motion::ease_in_out;
use crate::big_picture::nav::{
    self,
    elements::{FocusItem, Group, Layer},
};
use crate::theme::white;

/// Cards drawn on each side of the one in front.
const SIDE: i32 = layout::SIDE_CARDS as i32;
/// How far the art under the page travels when the focus moves on.
const BAND_TRAVEL: f32 = 90.;
const BAND_FADE_IN_MS: f32 = 260.;
const BAND_FADE_OUT_MS: f32 = 420.;
/// A card that takes the place in front fades out this far to its side.
const SIDE_TRAVEL: f32 = 330.;
const SIDE_FADE_MS: f32 = 150.;
/// The other cards leave this far, and this fast, when one opens.
const LEAVE_TRAVEL: f32 = 260.;
const LEAVE_FADE_MS: f32 = 220.;
/// The library's header art slides with the tabs.
const HEADER_TRAVEL: f32 = 160.;
/// A picture without another way in or out grows or shrinks a little.
const ENTER_SCALE: f32 = 0.86;
const LEAVE_SCALE: f32 = 0.9;
/// A new collection's covers start here, over the middle of the window.
const NEW_START_Y: f32 = 0.3;
const NEW_START_SCALE: f32 = 0.25;
/// The covers of a deleted collection fall apart.
const FALL: f32 = 620.;
const FALL_SPREAD: f32 = 90.;
const FALL_TURN: f32 = 38.;

/// The words: the old ones are gone before the new ones come in.
const CAPTION_MS: f32 = 320.;
const CAPTION_TRAVEL: f32 = 70.;
const CAPTION_OUT_MS: f32 = 90.;
const CAPTION_IN_DELAY_MS: f32 = 70.;
const CAPTION_IN_MS: f32 = 224.;
const CAPTION_TOP: f32 = 0.76;
const PICK_TITLE_TOP: f32 = 0.06;
/// Under the picked game's cover.
const PICK_GAME_GAP: f32 = 34.;
const HINTS_BOTTOM: f32 = 30.;

/// What is in front of what: the art of the page under the art of the card
/// in front; on a game's collections its cover, the tiles and their covers.
const HEADER_Z: i32 = 2;
const BAND_Z: i32 = 3;
const PICK_GAME_Z: i32 = 400;
/// The game's cover for a collection it isn't in waits behind the large one.
const PICK_WAITING_Z: i32 = PICK_GAME_Z - 1;
const PICK_TILE_Z: i32 = 410;
const PICK_FRAME_Z: i32 = 420;
const PICK_STACK_Z: i32 = 424;
const PICK_ADDED_Z: i32 = 440;
/// The middle frame of an empty card is over the ones beside it.
const EMPTY_FRONT_Z: i32 = 2;
/// Covers in a tile, the picked game's own among them.
const STACK_COVERS: usize = 3;
/// How much of the header art's bottom fades out.
const HEADER_FADE: f32 = 0.45;

/// The words' sizes on a TV and on a handheld.
struct Words {
    /// The name of the card in front, and the line under it.
    name: f32,
    text: f32,
    /// The title of a game's collections, and the game's name.
    title: f32,
    game: f32,
}

const WORDS_TV: Words = Words {
    name: 76.,
    text: 28.,
    title: 56.,
    game: 32.,
};
const WORDS_HANDHELD: Words = Words {
    name: 50.,
    text: 20.,
    title: 40.,
    game: 22.,
};
/// The words keep this much of the window free on each side.
const CAPTION_MARGIN: f32 = 0.08;
const CAPTION_GAP: f32 = 6.;
const CHOSEN_GAP: f32 = 14.;
const GAME_TEXT_GAP: f32 = 8.;
const GAME_LINE: f32 = 1.2;
const TEXT_LINE: f32 = 1.35;
const TITLE_LINE: f32 = 1.16;
/// Between the letters of a title, over its size.
const TITLE_SPACING: f32 = -0.015;
/// Under a title over art (drop, blur, level).
const TITLE_SHADOW: (f32, f32, f32) = (3., 24., 0.55);
const LIGHT_TEXT: f32 = 0.925;

fn words(tv: bool) -> Words {
    if tv { WORDS_TV } else { WORDS_HANDHELD }
}

impl LibraryPage {
    /// Gives every picture its place for this frame.
    pub(super) fn place_pictures(
        &mut self,
        area: &Area,
        screen: Option<&Screen>,
        now: Instant,
        window: &mut Window,
    ) {
        let mut over = Vec::new();
        let mut under = Vec::new();
        match screen {
            None => self.place_header(area, &mut under),
            Some(screen) => {
                let keys = self.card_keys(screen);
                let front = self.follow_focus(&keys, window);
                match screen {
                    Screen::Browse => {
                        self.place_cards(area, &keys, front, now, &mut over, &mut under)
                    }
                    Screen::Pick(game) => {
                        self.place_tiles(area, game, &keys, front, now, &mut over)
                    }
                    Screen::Consoles => {
                        self.place_consoles(area, &keys, front, &mut over);
                        self.place_header(area, &mut under);
                    }
                }
            }
        }
        let event = self.shelf.event.clone();
        let slide = self.slide;
        let leave = |key: &str, picture: &Picture, pose: Pose| {
            leave(key, picture, pose, event.as_ref(), slide)
        };
        self.shelf.over.place(over, leave, now);
        self.shelf.under.place(under, leave, now);
    }

    /// The art behind the header of an open collection.
    fn place_header(&mut self, area: &Area, under: &mut Vec<Target<Picture>>) {
        let tab = self.active_tab();
        if !is_collection_tab(&tab) {
            return;
        }
        let pile = self.pile(&Screen::Browse, &tab);
        let left = crate::big_picture::layout::sidebar::COLLAPSED_WIDTH
            + crate::big_picture::theme::spacing(4.);
        let pose =
            Pose::at(left, 0., area.w - left, self.head_height(&tab, area.tv)).fade(HEADER_FADE);
        let from = match self.slide {
            Some(side) => pose.moved(side * HEADER_TRAVEL, 0.).opacity(0.),
            None => pose.opacity(0.),
        };
        under.push(Target {
            key: format!("P:{tab}"),
            content: Picture::Panel(Panel::art(PanelKind::Header, pile.sources.clone())),
            pose,
            z: HEADER_Z,
            from,
            timing: match (&self.shelf.event, self.slide) {
                (Some(Event::Open), _) => OPEN,
                _ => SLIDE,
            },
        });
    }

    /// The page's cards leave as a screen opens, but for the ones that fly to
    /// it.
    fn clear_page(&mut self, taken: &[String], now: Instant) {
        let away = |pose: Pose| Leave::To(pose.scaled(LEAVE_SCALE).opacity(0.), GONE);
        let scroll = self.scroll_y();
        self.send_off(
            away,
            |id| taken.iter().any(|taken| taken == id),
            scroll,
            now,
        );
        self.flights.clear();
    }

    /// The browser's cards: one in front, three on each side.
    fn place_cards(
        &mut self,
        area: &Area,
        keys: &[String],
        front: usize,
        now: Instant,
        over: &mut Vec<Target<Picture>>,
        under: &mut Vec<Target<Picture>>,
    ) {
        let event = self.shelf.event.clone();
        let tab = self.active_tab();
        // the covers of the open collection come from their places in the grid
        let from_grid: Vec<(String, Pose)> = if event == Some(Event::Back) {
            self.drawn
                .iter()
                .map(|card| (format!("{tab}:{}", card.row.game.id()), card.cover()))
                .collect()
        } else {
            Vec::new()
        };
        if event == Some(Event::Back) {
            let flies = keys[front] == tab;
            let taken: Vec<String> = if flies {
                let pile = self.pile(&Screen::Browse, &tab);
                pile.covers
                    .iter()
                    .map(|r| r.game.id().to_string())
                    .collect()
            } else {
                Vec::new()
            };
            self.clear_page(&taken, now);
        }
        let moved = match event {
            Some(Event::Focus(side)) => Some(side),
            _ => None,
        };
        let timing = match event {
            Some(Event::Back) => BACK,
            Some(Event::Created(_)) => CREATE,
            _ => FOCUS,
        };
        for (index, key) in keys.iter().enumerate() {
            let offset = index as i32 - front as i32;
            if offset.abs() > SIDE {
                continue;
            }
            let pile = self.pile(&Screen::Browse, key);
            let side = offset.signum() as f32;
            let new = matches!(&event, Some(Event::Created(id)) if id == key);
            if offset == 0 {
                let pose = area.band();
                under.push(Target {
                    key: format!("P:{key}"),
                    content: Picture::Panel(Panel::art(PanelKind::Band, pile.sources.clone())),
                    pose,
                    z: BAND_Z,
                    from: pose
                        .moved(moved.unwrap_or(0.) * BAND_TRAVEL, 0.)
                        .opacity(0.),
                    timing: if moved.is_some() {
                        timing.fade(BAND_FADE_IN_MS)
                    } else {
                        timing
                    },
                });
            } else {
                let pose = area.side_card(offset);
                let from = match moved {
                    // the card that was in front
                    Some(direction) if offset == -(direction as i32) => {
                        pose.moved(-side * SIDE_TRAVEL, 0.)
                    }
                    _ => pose.moved(side * LEAVE_TRAVEL, 0.),
                };
                let special = matches!(key.as_str(), "create" | "sign-in" | "retry");
                over.push(Target {
                    key: format!("N:{key}"),
                    content: Picture::Panel(Panel {
                        kind: PanelKind::Side(offset),
                        sources: pile.sources.clone(),
                        label: Some(Label {
                            name: self.card_title(key),
                            count: (!special).then(|| games_text(pile.count)),
                            checked: None,
                        }),
                        focused: false,
                    }),
                    pose,
                    z: area.side_card_z(offset),
                    from: from.opacity(0.),
                    timing,
                });
            }
            let count = shown_covers(&pile);
            for cover in 0..count {
                let (pose, z) = area.card_cover(offset, cover, count);
                let picture = pile_picture(&pile, key, cover, count);
                let cover_key = format!("{key}:{}", cover_id(&pile, cover));
                let in_grid = from_grid.iter().find(|(k, _)| *k == cover_key);
                let from = if let Some((_, pose)) = in_grid {
                    *pose
                } else if new {
                    layout::cover(area.w / 2., area.h * NEW_START_Y, pose.w * NEW_START_SCALE)
                        .opacity(0.)
                } else {
                    pose.scaled(ENTER_SCALE).opacity(0.)
                };
                over.push(Target {
                    key: cover_key,
                    content: picture,
                    pose,
                    z: if offset != 0 && pile.count == 0 && cover == 1 {
                        z + EMPTY_FRONT_Z
                    } else {
                        z
                    },
                    from,
                    timing,
                });
            }
        }
    }

    /// The collections of a game: its cover, then a tile for each.
    fn place_tiles(
        &mut self,
        area: &Area,
        game: &str,
        keys: &[String],
        front: usize,
        now: Instant,
        over: &mut Vec<Target<Picture>>,
    ) {
        let pick = area.pick();
        let Some(row) = self.data.row(game).cloned() else {
            return;
        };
        let member_of = row.game.collection_ids();
        let event = self.shelf.event.clone();
        let from = if event == Some(Event::Back) {
            let found = self.drawn.iter().find(|card| card.row.game.id() == game);
            let place = found.map(|card| card.cover());
            self.clear_page(&[game.to_string()], now);
            place
        } else {
            None
        };
        over.push(Target {
            key: "big".into(),
            content: Picture::cover(row.clone()).large(pick.big.w),
            pose: pick.big,
            z: PICK_GAME_Z,
            from: from.unwrap_or_else(|| pick.big.scaled(ENTER_SCALE).opacity(0.)),
            timing: BACK,
        });
        let scroll = pick.scroll(front, keys.len());
        for (index, key) in keys.iter().enumerate() {
            let tile = pick.tile(index, scroll, index == front);
            if !tile.on_screen(area.w, area.h) {
                continue;
            }
            let pile = self.pile(&Screen::Browse, key);
            let collection = !matches!(key.as_str(), "create" | "sign-in" | "retry");
            let inside = member_of.iter().any(|id| id == key);
            over.push(Target {
                key: format!("Q:{key}"),
                content: Picture::Panel(Panel {
                    kind: PanelKind::Tile,
                    sources: pile.sources.clone(),
                    label: Some(Label {
                        name: self.card_title(key),
                        count: collection.then(|| games_text(pile.count)),
                        checked: collection.then_some(inside),
                    }),
                    focused: index == front && !self.shelf.is_covered(),
                }),
                pose: tile,
                z: PICK_TILE_Z,
                from: tile.opacity(0.),
                timing: FOCUS,
            });
            // the game's own cover is in the stack, or waits behind the large one
            let others: Vec<&Rc<_>> = pile
                .covers
                .iter()
                .filter(|other| other.game.id() != game)
                .take(STACK_COVERS - usize::from(inside))
                .collect();
            let count = (others.len() + usize::from(inside)).max(1);
            let focused = index == front;
            if pile.count == 0 {
                for cover in 0..EMPTY_FRAMES {
                    over.push(tile_cover(
                        format!("q{key}:~{cover}"),
                        pile_picture(&pile, key, cover, EMPTY_FRAMES),
                        pick.stacked(&tile, cover, EMPTY_FRAMES, focused),
                        PICK_FRAME_Z + i32::from(cover == 1),
                    ));
                }
            }
            for (position, other) in others.into_iter().enumerate() {
                let slot = position + usize::from(inside);
                over.push(tile_cover(
                    format!("q{key}:{}", other.game.id()),
                    Picture::cover(other.clone()),
                    pick.stacked(&tile, slot, count, focused),
                    PICK_STACK_Z - position as i32,
                ));
            }
            if collection {
                let mut target = tile_cover(
                    format!("q{key}:{game}"),
                    Picture::cover(row.clone()),
                    if inside {
                        pick.stacked(&tile, 0, count, focused)
                    } else {
                        pick.big
                    },
                    if inside { PICK_ADDED_Z } else { PICK_WAITING_Z },
                );
                target.from = pick.big;
                if event == Some(Event::Drop) {
                    target.timing = DROP;
                }
                over.push(target);
            }
        }
    }

    fn place_consoles(
        &mut self,
        area: &Area,
        keys: &[String],
        front: usize,
        over: &mut Vec<Target<Picture>>,
    ) {
        for (index, key) in keys.iter().enumerate() {
            let offset = index as i32 - front as i32;
            if offset.abs() > SIDE {
                continue;
            }
            let picture = super::art::console_picture(key);
            if let Some(name) = picture {
                let (pose, z) = area.console(offset);
                over.push(Target {
                    key: format!("K:{key}"),
                    content: Picture::Console(name),
                    pose,
                    z,
                    from: pose.scaled(ENTER_SCALE).opacity(0.),
                    timing: FOCUS,
                });
            }
            let pile = self.pile(&Screen::Consoles, key);
            let count = pile.covers.len();
            for (cover, row) in pile.covers.iter().enumerate() {
                let (pose, z) = area.console_cover(offset, cover, count, picture.is_none());
                over.push(Target {
                    key: format!("k{key}:{}", row.game.id()),
                    content: Picture::cover(row.clone()),
                    pose,
                    z,
                    from: pose.scaled(ENTER_SCALE).opacity(0.),
                    timing: FOCUS,
                });
            }
        }
    }

    /// The pictures over the page, the focus items and the words.
    pub(super) fn draw_screen(
        &mut self,
        area: &Area,
        screen: Option<&Screen>,
        now: Instant,
        window: &mut Window,
    ) {
        if screen.is_none() && self.shelf.over.is_empty() && self.shelf.dim.value(now) == 0. {
            return;
        }
        let dim = self.draw_dim(area, screen, now);
        let pictures = self.draw_pictures(area, now, window);
        let words = self.draw_words(area, screen, now, window);
        let items = screen.map(|screen| self.focus_items(area, screen));
        crate::big_picture::components::modal::layer_portal(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .children(dim)
                .children(pictures)
                .children(words)
                .children(items)
                .into_any_element(),
        );
    }

    /// Every card of the screen for the navigation, and for a click.
    fn focus_items(&mut self, area: &Area, screen: &Screen) -> AnyElement {
        let keys = self.card_keys(screen);
        let focus = self
            .shelf
            .open
            .as_ref()
            .map(|open| open.focus.clone())
            .unwrap_or_default();
        let front = keys.iter().position(|key| *key == focus).unwrap_or(0);
        let mut actions = ScreenActions::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(page_handler(
            &self.this,
            |page, window, _| page.back_from_screen(window),
        )));
        nav::screen_actions(format!("{BROWSER_LAYER}-back"), actions);

        let pick = area.pick();
        let columns = if matches!(screen, Screen::Pick(_)) {
            pick.columns
        } else {
            keys.len().max(1)
        };
        let scroll = pick.scroll(front, keys.len());
        let target = |index: Option<usize>| {
            index
                .and_then(|index| keys.get(index))
                .map_or(FocusOverrideTarget::Block, |key| {
                    FocusOverrideTarget::item(card_id(key))
                })
        };
        nav::elements::without_region(|| {
            Layer::new(BROWSER_LAYER)
                .generated()
                .root_region(BROWSER_LAYER)
                .initial_focus(card_id(&focus))
                .restore_focus_on_unmount(false)
                .scope(|| {
                    Group::horizontal(BROWSER_LAYER).scope(|| {
                        let mut boxes = Vec::new();
                        for (index, key) in keys.iter().enumerate() {
                            let row = index / columns;
                            let last_row = (keys.len() - 1) / columns;
                            let column = index % columns;
                            let overrides = FocusOverrides::new()
                                .with(
                                    FocusDirection::Left,
                                    target((column > 0).then(|| index - 1)),
                                )
                                .with(
                                    FocusDirection::Right,
                                    target((column + 1 < columns).then_some(index + 1)),
                                )
                                .with(
                                    FocusDirection::Up,
                                    target((row > 0).then(|| index - columns)),
                                )
                                .with(
                                    FocusDirection::Down,
                                    target(
                                        (row < last_row)
                                            .then(|| (index + columns).min(keys.len() - 1)),
                                    ),
                                );
                            let offset = index as i32 - front as i32;
                            let pose = match screen {
                                Screen::Pick(_) => pick.tile(index, scroll, false),
                                Screen::Browse if offset == 0 => {
                                    let (w, h) = area.side_card_size();
                                    Pose::new(area.w / 2., area.h / 2., w * 2., h)
                                }
                                Screen::Browse => area.side_card(offset),
                                Screen::Consoles => area.console(offset).0,
                            };
                            let item = self.focus_item(key, screen).navigation_overrides(overrides);
                            let (x, y) = (pose.x - pose.w / 2., pose.y - pose.h / 2.);
                            if pose.on_screen(area.w, area.h) {
                                boxes.push(
                                    item.wrap(
                                        div()
                                            .id(SharedString::from(card_id(key)))
                                            .absolute()
                                            .left(px(x))
                                            .top(px(y))
                                            .w(px(pose.w))
                                            .h(px(pose.h)),
                                    ),
                                );
                            } else {
                                item.declare(Some(gpui::Bounds::new(
                                    point(px(x), px(y)),
                                    size(px(pose.w), px(pose.h)),
                                )));
                            }
                        }
                        div()
                            .absolute()
                            .inset_0()
                            .child(nav::elements::region_probe(BROWSER_LAYER))
                            .children(boxes)
                            .into_any_element()
                    })
                })
        })
    }

    fn focus_item(&self, key: &str, screen: &Screen) -> FocusItem {
        let press = {
            let key = key.to_string();
            page_handler(&self.this, move |page, window, cx| {
                page.press_card(&key, window, cx)
            })
        };
        let mut actions = hydra_bp_nav::item_actions::FocusItemActions {
            primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(press.clone()),
            ..Default::default()
        };
        if *screen == Screen::Browse && self.is_collection(key) {
            let key = key.to_string();
            actions.press.y = Some(page_handler(&self.this, move |page, _, _| {
                page.open_collection_menu(&key)
            }));
        }
        let label = match screen {
            Screen::Consoles => console_title(key),
            _ => self.card_title(key),
        };
        FocusItem::new(card_id(key))
            .label(label.to_string())
            .suppress_auto_scroll(true)
            .actions(actions)
            .on_click(press)
    }

    /// One of the user's collections, not one of the other cards.
    fn is_collection(&self, key: &str) -> bool {
        key != CONCEALED_TAB && self.collection_name(key).is_some()
    }

    /// The name and the count of the card in front, and what the buttons do.
    fn draw_words(
        &mut self,
        area: &Area,
        screen: Option<&Screen>,
        now: Instant,
        window: &mut Window,
    ) -> Option<AnyElement> {
        let sizes = Sizes::of(window);
        let shelf = &self.shelf;
        let level = match screen {
            Some(Screen::Consoles) => shelf.dim.value(now),
            _ => shelf.level.value(now),
        };
        let focus = shelf.open.as_ref().map(|open| open.focus.clone())?;
        let screen = screen?;
        let mut list = Vec::new();
        let body = match screen {
            Screen::Pick(game) => {
                let row = self.data.row(game)?.clone();
                let inside = row.game.collection_ids().contains(&focus);
                list.push(Hint::new(
                    Pad::Confirm,
                    match focus.as_str() {
                        "create" => "Select",
                        "sign-in" => "Sign in",
                        "retry" => "Try again",
                        _ if inside => "Remove",
                        _ => "Add",
                    },
                ));
                self.draw_picked_game(area, &row, &sizes)
            }
            _ => {
                let caption = self.caption(screen, &focus);
                list.push(Hint::new(
                    Pad::Confirm,
                    match (screen, focus.as_str()) {
                        (Screen::Consoles, _) | (_, "create") => "Select",
                        (_, "sign-in") => "Sign in",
                        (_, "retry") => "Try again",
                        _ => "Open",
                    },
                ));
                if *screen == Screen::Browse && self.is_collection(&focus) {
                    list.push(Hint::new(Pad::More, "Options"));
                }
                self.shelf.caption.set(Some(caption), now);
                self.draw_caption(area, now, window)
            }
        };
        list.push(Hint::new(Pad::Back, "Close"));
        let covered = self.shelf.is_covered();
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(level)
                .grayscale_text()
                .child(body)
                .when(!covered, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(HINTS_BOTTOM))
                            .flex()
                            .justify_center()
                            .text_color(white(1.))
                            .child(hints(list, &sizes)),
                    )
                })
                .into_any_element(),
        )
    }

    fn caption(&mut self, screen: &Screen, focus: &str) -> Caption {
        let pile = self.pile(screen, focus);
        if *screen == Screen::Consoles {
            let active = data::active_console(&self.tab, &self.console, &self.data.consoles);
            return Caption {
                key: format!("console:{focus}"),
                title: console_title(focus),
                text: games_text(pile.count),
                chosen: active == focus,
            };
        }
        let text = match focus {
            "create" => exact("Create a new collection to organize your games"),
            "sign-in" => sign_in_text(),
            "retry" => SharedString::default(),
            _ => {
                let names = self.collections.sorted();
                let position = names.iter().position(|(id, _)| id == focus);
                match position {
                    Some(position) if names.len() >= COUNTED_FROM => format!(
                        "{} \u{b7} {}",
                        games_text(pile.count),
                        crate::app::tr_with(
                            "big_picture.library_collection_position",
                            &[
                                ("position", (position + 1).to_string().into()),
                                ("total", names.len().to_string().into()),
                            ],
                        )
                    )
                    .into(),
                    _ => games_text(pile.count),
                }
            }
        };
        Caption {
            key: focus.to_string(),
            title: self.card_title(focus),
            text,
            chosen: false,
        }
    }

    fn draw_caption(&self, area: &Area, now: Instant, window: &mut Window) -> AnyElement {
        let swap = &self.shelf.caption;
        let travel = if crate::theme::reduced_motion() {
            0.
        } else {
            CAPTION_TRAVEL * self.shelf.caption_from
        };
        let elapsed = swap.elapsed(now).unwrap_or(f32::MAX);
        let part = |ms: f32| (elapsed / ms).clamp(0., 1.);
        if elapsed < CAPTION_MS {
            window.request_animation_frame();
        }
        let moved = quint(part(CAPTION_MS));
        let Words {
            name: title, text, ..
        } = words(area.tv);
        let words = |caption: &Caption, x: f32, opacity: f32| {
            div()
                .absolute()
                .top(px((area.h * CAPTION_TOP).round()))
                .left(px(area.w * CAPTION_MARGIN))
                .w(px(area.w * (1. - 2. * CAPTION_MARGIN)))
                .flex()
                .flex_col()
                .items_center()
                .opacity(opacity)
                .transform(ElementTransform::translate(px(x), px(0.)))
                .child(title_text(caption.title.clone(), title))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(CHOSEN_GAP))
                        .mt(px(CAPTION_GAP))
                        .text_size(px(text))
                        .line_height(px(text * TEXT_LINE))
                        .text_color(light_text())
                        .child(caption.text.clone())
                        .when(caption.chosen, |d| {
                            d.child(crate::big_picture::components::icon(
                                "check-bold",
                                text,
                                light_text(),
                            ))
                        }),
                )
        };
        div()
            .absolute()
            .inset_0()
            .children(
                swap.previous
                    .as_ref()
                    .filter(|_| elapsed < CAPTION_OUT_MS)
                    .map(|old| words(old, -travel * moved, 1. - part(CAPTION_OUT_MS))),
            )
            .children(swap.current.as_ref().map(|new| {
                let shown = ((elapsed - CAPTION_IN_DELAY_MS) / CAPTION_IN_MS).clamp(0., 1.);
                words(new, travel * (1. - moved), ease_in_out(shown))
            }))
            .into_any_element()
    }

    /// The picked game's name under its cover, and the screen's title.
    fn draw_picked_game(
        &self,
        area: &Area,
        row: &hydra_core::library::Presentation,
        sizes: &Sizes,
    ) -> AnyElement {
        let pick = area.pick();
        let count = {
            let names = self.collections.sorted();
            let ids = row.game.collection_ids();
            names.iter().filter(|(id, _)| ids.contains(id)).count()
        };
        let access = self.access();
        let text = match access {
            hydra_bp_data::collections::Access::SignedOut => sign_in_text(),
            hydra_bp_data::collections::Access::Failed => SharedString::default(),
            _ if count == 0 => exact("In no collection"),
            _ => crate::app::tr_count("big_picture.library_in_collections", count as f64, &[]),
        };
        let Words {
            title, game: name, ..
        } = words(area.tv);
        let front = self.shelf.open.as_ref().map(|open| open.focus.clone());
        let keys = self.card_keys(&Screen::Pick(row.game.id().to_string()));
        let index = front.and_then(|front| keys.iter().position(|key| *key == front));
        let scrolled = pick.scroll(index.unwrap_or(0), keys.len()) > 0.;
        div()
            .absolute()
            .inset_0()
            .when(!scrolled, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(pick.list_x))
                        .top(px((area.h * PICK_TITLE_TOP).round()))
                        .child(title_text(exact("Collection"), title)),
                )
            })
            .child(
                div()
                    .absolute()
                    .left(px(pick.big.x - pick.big.w / 2.))
                    .top(px(pick.big.y + pick.big.h / 2. + PICK_GAME_GAP))
                    .w(px(pick.big.w))
                    .flex()
                    .flex_col()
                    .gap(px(GAME_TEXT_GAP))
                    .child(
                        div()
                            .text_size(px(name))
                            .line_height(px(name * GAME_LINE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white(1.))
                            .line_clamp(2)
                            .child(row.game.title().to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(sizes.small))
                            .line_height(px(sizes.small * TEXT_LINE))
                            .text_color(light_text())
                            .child(text),
                    ),
            )
            .into_any_element()
    }
}

/// Text over art.
pub(in super::super) fn light_text() -> gpui::Rgba {
    white(LIGHT_TEXT)
}

/// A card's name in large letters over art.
pub(in super::super) fn title_text(text: SharedString, size: f32) -> gpui::Div {
    div()
        .max_w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(px(size))
        .line_height(px((size * TITLE_LINE).round()))
        .font_weight(FontWeight::BOLD)
        .letter_spacing(px(TITLE_SPACING * size))
        .text_color(white(1.))
        .text_shadow(gpui::TextShadow::new(
            px(0.),
            px(TITLE_SHADOW.0),
            px(TITLE_SHADOW.1),
            crate::theme::black(TITLE_SHADOW.2),
        ))
        .child(text)
}

pub(in super::super) fn console_title(console: &str) -> SharedString {
    if console.is_empty() {
        exact("All Consoles")
    } else {
        console.to_string().into()
    }
}

fn sign_in_text() -> SharedString {
    exact("Collections are saved in your account. Sign in to make and open them.")
}

/// An empty card shows this many empty frames.
const EMPTY_FRAMES: usize = 3;

fn shown_covers(pile: &Pile) -> usize {
    if pile.covers.is_empty() {
        EMPTY_FRAMES
    } else {
        pile.covers.len()
    }
}

fn cover_id(pile: &Pile, index: usize) -> String {
    match pile.covers.get(index) {
        Some(row) => row.game.id().to_string(),
        None => format!("~{index}"),
    }
}

/// A card's cover, or one of its empty frames: the middle one says what the
/// card is.
fn pile_picture(pile: &Pile, key: &str, index: usize, count: usize) -> Picture {
    let middle = index == (count - 1) / 2;
    let icon = match key {
        "create" => Some("plus-bold"),
        "sign-in" => Some("user"),
        "retry" => Some("warning-circle-bold"),
        CONCEALED_TAB => Some("lock-simple"),
        _ => None,
    }
    .filter(|_| middle);
    match pile.covers.get(index) {
        Some(row) => Picture::Cover {
            row: row.clone(),
            veiled: key == CONCEALED_TAB,
            icon,
            large: None,
        },
        None => Picture::Frame(icon),
    }
}

fn tile_cover(key: String, content: Picture, pose: Pose, z: i32) -> Target<Picture> {
    Target {
        key,
        content,
        pose,
        z,
        from: pose.scaled(ENTER_SCALE).opacity(0.),
        timing: FOCUS,
    }
}

/// How a picture goes once its card is not on the screen any more.
fn leave(
    key: &str,
    picture: &Picture,
    pose: Pose,
    event: Option<&Event>,
    slide: Option<f32>,
) -> Leave {
    let away = |side: f32| {
        Leave::To(
            pose.moved(side * LEAVE_TRAVEL, 0.).opacity(0.),
            OPEN.fade(LEAVE_FADE_MS),
        )
    };
    let kind = match picture {
        Picture::Panel(panel) => Some(&panel.kind),
        _ => None,
    };
    match (event, kind) {
        (Some(Event::Focus(side)), Some(PanelKind::Band)) => Leave::To(
            pose.moved(-side * BAND_TRAVEL, 0.).opacity(0.),
            FOCUS.fade(BAND_FADE_OUT_MS),
        ),
        (Some(Event::Focus(_)), Some(PanelKind::Side(offset))) => Leave::To(
            pose.moved(-(offset.signum() as f32) * SIDE_TRAVEL, 0.)
                .opacity(0.),
            FOCUS.fade(SIDE_FADE_MS),
        ),
        (Some(Event::Open | Event::Back), Some(PanelKind::Side(offset))) => {
            away(offset.signum() as f32)
        }
        (Some(Event::Deleted(id)), None) if key.starts_with(&format!("{id}:")) => {
            // from where they fan out, each to its own side
            let side = (pose.turn / FALL_TURN_STEP).round();
            Leave::To(
                pose.moved(side * FALL_SPREAD, FALL)
                    .turn(side * FALL_TURN)
                    .opacity(0.),
                SCATTER,
            )
        }
        (_, Some(PanelKind::Header)) if slide.is_some() => Leave::To(
            pose.moved(-slide.unwrap_or(0.) * HEADER_TRAVEL, 0.)
                .opacity(0.),
            SLIDE,
        ),
        (Some(Event::Open), Some(PanelKind::Band)) => Leave::To(pose.opacity(0.), OPEN),
        _ => Leave::To(pose.scaled(LEAVE_SCALE).opacity(0.), GONE),
    }
}
/// The turn between two covers of a fan.
const FALL_TURN_STEP: f32 = 7.;
