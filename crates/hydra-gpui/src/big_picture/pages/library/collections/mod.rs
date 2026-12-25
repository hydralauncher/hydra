//! The collections, one in front at a time over its games' art. A
//! collection's covers fly to their places in the library's grid when it
//! opens, and back to its card. The same stage shows the collections a game
//! is in, and the consoles.

mod actions;
pub(super) mod art;
mod draw;
mod layout;
mod name;
pub(super) mod saves;
mod screens;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, Window, point, px};
use hydra_bp_data::collections::{Access, Card, after_removal, browser_cards, first_card};
use hydra_bp_data::library_page::{self as data, CONCEALED_TAB, PageData};
use hydra_core::library::Presentation;

use super::grid::GridMotion;
use super::stage::{CHROME, FADE, Pose, Stage, Swap};
use super::{LibraryPage, ids_local as ids};
use crate::big_picture::components::exact;
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::motion::Tween;
use crate::big_picture::nav;
use layout::Area;
pub(super) use layout::COVER_RATIO;
pub(super) use screens::{console_title, light_text, title_text};

const BROWSER_LAYER: &str = "library-collections";
const CARD_PREFIX: &str = "library-collection-card-";
/// Collections past this many show which one is in front.
const COUNTED_FROM: usize = 8;

/// A screen over the library.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Screen {
    /// Every collection.
    Browse,
    /// The collections of a game.
    Pick(String),
    Consoles,
}

/// The open screen.
struct Open {
    screen: Screen,
    /// The card in front, by key.
    focus: String,
    /// The focus was moved here by the page, and the navigation hasn't
    /// followed yet.
    moving: bool,
    /// What the focus goes back to in the library.
    back_to: String,
    /// Opened before the collections were there.
    waiting: bool,
}

/// What just happened: how the pictures move this time.
#[derive(Clone, Debug, PartialEq)]
enum Event {
    /// The focus moved to the right (1) or to the left (-1).
    Focus(f32),
    /// The library opened from here.
    Open,
    /// The library went back to its card.
    Back,
    Created(String),
    Deleted(String),
    /// A game went into a collection, or came out.
    Drop,
}

/// What a card is made of: its games, the one played last first.
struct Pile {
    covers: Vec<Rc<Presentation>>,
    count: usize,
    sources: art::Sources,
}

/// The words under the card in front. Another card's words take their
/// place; a new count doesn't.
#[derive(Clone)]
struct Caption {
    key: String,
    title: gpui::SharedString,
    text: gpui::SharedString,
    chosen: bool,
}

impl PartialEq for Caption {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.title == other.title
    }
}

pub(super) struct Collections {
    open: Option<Open>,
    event: Option<Event>,
    /// A game went into a collection, or out: the library is read again.
    dropping: bool,
    /// The cards and covers over the page.
    over: Stage<draw::Picture>,
    /// The large art under it.
    under: Stage<draw::Picture>,
    /// How far (0..=1) the browser has taken over from the page.
    level: Tween,
    /// The same for the consoles, which leave the page in place.
    dim: Tween,
    light: Swap<art::Sources>,
    dim_light: Swap<art::Sources>,
    caption: Swap<Caption>,
    caption_from: f32,
    /// The tab the browser opened: B goes back to its card.
    opened: Option<String>,
    piles: HashMap<String, Rc<Pile>>,
    piles_of: Option<Rc<PageData>>,
    drift: draw::Drift,
    /// When the card in front last changed: its large art waits until the
    /// focus rests.
    focused_at: Instant,
    /// When each art first showed.
    seen: HashMap<String, Instant>,
    menu: Option<String>,
    name: name::NameScreen,
    delete: actions::DeleteDialog,
    /// What takes the focus once it is there, and for how many more frames
    /// it may come.
    wanted: Option<(String, u8)>,
    /// A change on its way to the account.
    busy: bool,
    backdrop: Option<AnyElement>,
}

impl Collections {
    pub fn new(cx: &mut gpui::App) -> Self {
        Collections {
            open: None,
            event: None,
            dropping: false,
            over: Stage::default(),
            under: Stage::default(),
            level: Tween::new(0., CHROME.ms, CHROME.ease),
            dim: Tween::new(0., CHROME.ms, CHROME.ease),
            light: Swap::default(),
            dim_light: Swap::default(),
            caption: Swap::default(),
            caption_from: 0.,
            opened: None,
            piles: HashMap::new(),
            piles_of: None,
            drift: draw::Drift::default(),
            focused_at: Instant::now(),
            seen: HashMap::new(),
            menu: None,
            name: name::NameScreen::new(cx),
            delete: actions::DeleteDialog::default(),
            wanted: None,
            busy: false,
            backdrop: None,
        }
    }

    pub fn take_backdrop(&mut self) -> Option<AnyElement> {
        self.backdrop.take()
    }

    /// How far (0..=1) the sidebar and the header are out of the way.
    pub fn chrome_level(&self, now: Instant) -> f32 {
        self.level.value(now).max(self.dim.value(now))
    }

    /// How visible (0..=1) the page's own content is.
    pub fn page_level(&self, now: Instant) -> f32 {
        1. - self.level.value(now)
    }

    /// A screen covers the page, and nothing of the page shows any more.
    pub fn covers_page(&self, now: Instant) -> bool {
        self.is_full() && !self.level.running(now)
    }

    /// The open screen replaces the page (the consoles only cover it).
    pub fn is_full(&self) -> bool {
        matches!(&self.open, Some(open) if open.screen != Screen::Consoles)
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The library's focus moved on while a screen covers it.
    pub fn set_back_to(&mut self, id: String) {
        if let Some(open) = &mut self.open {
            open.back_to = id;
        }
    }

    pub fn forget_opened(&mut self, tab: &str) {
        if self.opened.as_deref() != Some(tab) {
            self.opened = None;
        }
    }

    /// The page is left: it comes back without a screen.
    pub fn leave(&mut self) {
        self.open = None;
        self.event = None;
        self.over.clear();
        self.under.clear();
        self.level.jump(0.);
        self.dim.jump(0.);
        self.light = Swap::default();
        self.dim_light = Swap::default();
        self.caption = Swap::default();
        self.opened = None;
        self.wanted = None;
        self.menu = None;
        self.name.close();
        self.delete.close();
    }

    fn focus_card(&mut self, key: &str, window: &mut Window) {
        let Some(open) = &mut self.open else { return };
        open.focus = key.to_string();
        open.moving = true;
        self.focused_at = Instant::now();
        self.focus_soon(card_id(key), window);
    }

    /// Focuses `id` as soon as it is on the screen. The page isn't built
    /// under a screen, and the navigation forgets a request for an item that
    /// isn't there when a layer closes.
    pub fn focus_soon(&mut self, id: String, window: &mut Window) {
        nav::request_focus_when_available(&id, window);
        self.wanted = Some((id, WANTED_FRAMES));
    }

    /// The item that gets the focus once it is on the screen.
    pub fn wanted_focus(&self) -> Option<&str> {
        self.wanted.as_ref().map(|(id, _)| id.as_str())
    }

    /// Runs at the start of a frame.
    pub fn follow_wanted_focus(&mut self, window: &mut Window) {
        let Some((id, frames)) = self.wanted.take() else {
            return;
        };
        if nav::set_focus(&id, window).is_none() && frames > 0 {
            self.wanted = Some((id, frames - 1));
        }
    }

    /// A dialog or a menu is over the cards.
    fn is_covered(&self) -> bool {
        self.menu.is_some() || self.name.is_open() || self.delete.is_open()
    }
}

/// An item is on the screen the frame after the one it is asked in.
const WANTED_FRAMES: u8 = 3;

fn card_id(key: &str) -> String {
    format!("{CARD_PREFIX}{key}")
}

/// "1 game", "12 games".
pub(super) fn games_text(count: usize) -> gpui::SharedString {
    crate::app::tr_count("big_picture.library_games", count as f64, &[])
}

pub(super) fn is_collection_tab(tab: &str) -> bool {
    !data::is_builtin_tab(tab)
}

impl Area {
    fn of(window: &Window) -> Self {
        let viewport = window.viewport_size();
        Area {
            w: f32::from(viewport.width),
            h: f32::from(viewport.height),
            tv: Sizes::is_tv(window),
        }
    }
}

impl LibraryPage {
    fn access(&self) -> Access {
        if !crate::app::api().is_logged_in() {
            Access::SignedOut
        } else if self.collections.has_failed_to_load_collections {
            Access::Failed
        } else {
            Access::Ready
        }
    }

    /// The open screen's cards, in order.
    fn cards(&self, screen: &Screen) -> Vec<Card> {
        let names = self.collections.sorted();
        let cards = browser_cards(
            self.access(),
            !self.data.concealed.is_empty() || self.tab == CONCEALED_TAB,
            &names,
        );
        match screen {
            Screen::Browse => cards,
            Screen::Pick(_) => cards
                .into_iter()
                .filter(|card| !matches!(card, Card::All | Card::Concealed))
                .collect(),
            Screen::Consoles => Vec::new(),
        }
    }

    /// The keys of the open screen's cards: the consoles are their names,
    /// after an empty one for all of them.
    fn card_keys(&self, screen: &Screen) -> Vec<String> {
        match screen {
            Screen::Consoles => std::iter::once(String::new())
                .chain(self.data.consoles.iter().cloned())
                .collect(),
            screen => {
                let cards = self.cards(screen);
                cards.iter().map(|card| card.key().to_string()).collect()
            }
        }
    }

    pub(super) fn collection_name(&self, id: &str) -> Option<String> {
        if id == CONCEALED_TAB {
            return Some(exact("Concealed games").to_string());
        }
        let names = self.collections.sorted();
        names.into_iter().find(|(c, _)| c == id).map(|(_, n)| n)
    }

    fn card_title(&self, key: &str) -> gpui::SharedString {
        match key {
            "create" => exact("Create collection"),
            "sign-in" => exact("Collections"),
            "retry" => exact("Collections didn't load"),
            "all" => exact("All games"),
            id => self.collection_name(id).unwrap_or_default().into(),
        }
    }

    fn pile(&mut self, screen: &Screen, key: &str) -> Rc<Pile> {
        let consoles = *screen == Screen::Consoles;
        let cached = format!("{}{key}", if consoles { "console:" } else { "" });
        if let Some(pile) = self.shelf.piles.get(&cached) {
            return pile.clone();
        }
        let rows: Vec<&Rc<Presentation>> = if consoles {
            let classics = self.data.tab_rows("classics");
            classics
                .into_iter()
                .filter(|row| key.is_empty() || data::console_of(&row.game) == Some(key))
                .collect()
        } else if matches!(key, "create" | "sign-in" | "retry") {
            Vec::new()
        } else {
            self.data.tab_rows(key)
        };
        let sources = art::Sources::of(rows.iter().map(|row| &***row));
        let pile = Rc::new(Pile {
            count: rows.len(),
            sources: if key == CONCEALED_TAB {
                sources.veiled()
            } else {
                sources
            },
            covers: rows
                .into_iter()
                .take(layout::FOCUS_COVERS)
                .cloned()
                .collect(),
        });
        self.shelf.piles.insert(cached, pile.clone());
        pile
    }

    fn open_screen(&mut self, screen: Screen, focus: String, back_to: String, window: &mut Window) {
        let now = Instant::now();
        let shelf = &mut self.shelf;
        let target = if screen == Screen::Consoles {
            &mut shelf.dim
        } else {
            &mut shelf.level
        };
        *target = timed(target, now);
        target.set(1., now);
        shelf.focused_at = now;
        shelf.open = Some(Open {
            screen,
            focus: focus.clone(),
            moving: true,
            back_to,
            waiting: !self.collections.has_loaded_collections,
        });
        self.shelf.focus_soon(card_id(&focus), window);
    }

    /// The collections, on the open one.
    pub(super) fn open_browser(&mut self, window: &mut Window, cx: &mut gpui::App) {
        crate::services::collections::load(cx);
        let tab = self.active_tab();
        let from_browser = self.shelf.opened.as_deref() == Some(&tab);
        let cards = self.cards(&Screen::Browse);
        let index = first_card(&cards, &tab, from_browser);
        let key = cards.get(index).map_or("create", Card::key).to_string();
        let back_to = self
            .shelf
            .wanted_focus()
            .map(str::to_string)
            .or_else(nav::current_focus_id)
            .unwrap_or_else(|| ids::FILTERS_COLLECTIONS_BUTTON_ID.to_string());
        // the library's art is under the page: it stops scrolling with it
        self.shelf.under.shift(-self.scroll_y());
        self.shelf.event = Some(Event::Back);
        self.open_screen(Screen::Browse, key, back_to, window);
    }

    /// The collections `game_id` is in.
    pub(super) fn open_picker(&mut self, game_id: &str, window: &mut Window, cx: &mut gpui::App) {
        crate::services::collections::load(cx);
        let screen = Screen::Pick(game_id.to_string());
        let keys = self.card_keys(&screen);
        // the first collection, not Create
        let Some(focus) = keys.get(1).or(keys.first()).cloned() else {
            return;
        };
        let back_to = self
            .grid_focus
            .as_ref()
            .map_or(ids::FILTERS_COLLECTIONS_BUTTON_ID.to_string(), |(id, _)| {
                self.item_id(id)
            });
        self.shelf.under.shift(-self.scroll_y());
        self.shelf.event = Some(Event::Back);
        self.open_screen(screen, focus, back_to, window);
    }

    pub(super) fn open_consoles(&mut self, window: &mut Window) {
        let console =
            data::active_console(&self.tab, &self.console, &self.data.consoles).to_string();
        let back_to = ids::FILTERS_CONSOLE_SELECT_ID.to_string();
        self.shelf.event = None;
        self.open_screen(Screen::Consoles, console, back_to, window);
    }

    /// Leaves the open screen for the library. The covers on it that are in
    /// the grid fly there.
    fn close_screen(&mut self, focus: Option<String>, window: &mut Window) {
        let now = Instant::now();
        let Some(open) = self.shelf.open.take() else {
            return;
        };
        self.shelf.menu = None;
        self.shelf.event = Some(Event::Open);
        if open.screen == Screen::Consoles {
            self.shelf.dim = timed(&self.shelf.dim, now);
            self.shelf.dim.set(0., now);
        } else {
            self.shelf.level = timed(&self.shelf.level, now);
            self.shelf.level.set(0., now);
            let from = self.fly_to_grid(&open, now);
            self.shelf.under.shift(self.scroll_y());
            self.grid_motion = Some(from);
        }
        self.shelf.focus_soon(focus.unwrap_or(open.back_to), window);
    }

    /// The covers of the card that opens, taken off the stage: the grid's
    /// own cards go on from there.
    fn fly_to_grid(&mut self, open: &Open, now: Instant) -> GridMotion {
        let mut covers = HashMap::new();
        let mut pile = None;
        if let Screen::Pick(game) = &open.screen {
            if self.shown.iter().any(|row| row.game.id() == game)
                && let Some(pose) = self.shelf.over.take("big", now)
            {
                covers.insert(game.clone(), pose);
            }
        } else {
            let tab = self.active_tab();
            for row in self.shown.iter() {
                let id = row.game.id();
                if covers.len() == layout::FOCUS_COVERS {
                    break;
                }
                if let Some(pose) = self.shelf.over.take(&format!("{tab}:{id}"), now) {
                    covers.insert(id.to_string(), pose);
                }
            }
            if open.focus == tab {
                pile = self.shelf.under.pose(&format!("P:{tab}"), now);
            }
        }
        GridMotion::Open { covers, pile }
    }

    /// Opens a card's games in the library.
    fn open_card(&mut self, tab: &str, window: &mut Window, cx: &gpui::App) {
        self.set_tab(tab);
        self.shelf.opened = Some(tab.to_string());
        self.refresh_data(cx);
        self.refresh_shown(window);
        let top = if is_collection_tab(tab) && !self.shown.is_empty() {
            self.first_row_scroll(tab, window)
        } else {
            0.
        };
        self.scroll.set_offset(point(px(0.), px(-top)));
        self.head_side = 0.;
        let first = self.shown.first().map(|row| self.item_id(row.game.id()));
        let focus = first.unwrap_or_else(|| ids::FILTERS_COLLECTIONS_BUTTON_ID.to_string());
        self.close_screen(Some(focus), window);
    }

    /// B on a screen.
    fn back_from_screen(&mut self, window: &mut Window) {
        self.close_screen(None, window);
    }

    /// B in the library goes back to the card of the collection it shows.
    pub(super) fn goes_back_to_card(&self) -> bool {
        let tab = self.active_tab();
        is_collection_tab(&tab) || self.shelf.opened.as_deref() == Some(&tab)
    }

    /// A on a card.
    fn press_card(&mut self, key: &str, window: &mut Window, cx: &mut gpui::App) {
        let Some(screen) = self.shelf.open.as_ref().map(|open| open.screen.clone()) else {
            return;
        };
        let card = self
            .cards(&screen)
            .into_iter()
            .find(|card| card.key() == key);
        match (screen, card) {
            (Screen::Consoles, _) => {
                self.choose_console(key);
                self.back_from_screen(window);
            }
            (_, None) => {}
            (Screen::Pick(game), Some(Card::Create)) => {
                self.open_name(None, Some(game), window, cx)
            }
            (_, Some(Card::Create)) => self.open_name(None, None, window, cx),
            (_, Some(Card::SignIn)) => crate::services::auth::sign_in(cx),
            (_, Some(Card::Retry)) => self.retry_collections(cx),
            (Screen::Pick(game), Some(Card::Collection(id))) => self.toggle_member(&game, &id),
            (_, Some(card)) => {
                if let Some(tab) = card.tab() {
                    self.open_card(tab, window, cx);
                }
            }
        }
    }

    /// The card the focus is on, and which way it went since the last frame.
    fn follow_focus(&mut self, keys: &[String], window: &mut Window) -> usize {
        let index_of = |key: &str| keys.iter().position(|k| k == key);
        let loaded = self.collections.has_loaded_collections;
        let failed = self.collections.has_failed_to_load_collections;
        let covered = self.shelf.is_covered();
        let Some(open) = self.shelf.open.as_mut() else {
            return 0;
        };
        let focused = nav::current_focus_id()
            .and_then(|id| id.strip_prefix(CARD_PREFIX).map(str::to_string))
            .filter(|key| index_of(key).is_some());
        let mut moved_to = None;
        match focused {
            Some(key) if open.moving => open.moving = key != open.focus,
            Some(key) if key != open.focus && !covered => {
                let side = if index_of(&key) > index_of(&open.focus) {
                    1.
                } else {
                    -1.
                };
                open.focus = key;
                open.waiting = false;
                self.shelf.focused_at = Instant::now();
                self.shelf.event = Some(Event::Focus(side));
                self.shelf.caption_from = side;
            }
            _ => {}
        }
        // the cards changed: the collections came, or the one in front went
        if open.screen != Screen::Consoles && open.waiting && (loaded || failed) {
            open.waiting = false;
            moved_to = Some(());
        }
        if index_of(&open.focus).is_none() || moved_to.is_some() {
            let next = keys
                .iter()
                .find(|key| !matches!(key.as_str(), "create" | "all" | CONCEALED_TAB))
                .or(keys.first());
            if let Some(next) = next.cloned() {
                self.shelf.focus_card(&next, window);
            }
        }
        let focus = self.shelf.open.as_ref().map(|open| open.focus.as_str());
        focus.and_then(index_of).unwrap_or(0)
    }

    /// The focus after `id` is deleted.
    fn focus_after_delete(&mut self, id: &str, window: &mut Window) {
        let next = after_removal(&self.collections.sorted(), id);
        self.shelf
            .focus_card(next.as_deref().unwrap_or("create"), window);
    }

    /// The covers of the first collection with games.
    pub(super) fn first_covers(&mut self, count: usize) -> Vec<Rc<Presentation>> {
        for (id, _) in self.collections.sorted() {
            let pile = self.pile(&Screen::Browse, &id);
            if pile.count > 0 {
                return pile.covers.iter().take(count).cloned().collect();
            }
        }
        Vec::new()
    }

    /// Gives the screens' pictures their places for this frame, before the
    /// page is built: a card that flies to a screen isn't drawn by both.
    pub(super) fn place_shelf(&mut self, now: Instant, window: &mut Window) {
        let shelf = &mut self.shelf;
        let fresh = shelf
            .piles_of
            .as_ref()
            .is_none_or(|data| !Rc::ptr_eq(data, &self.data));
        if fresh {
            shelf.piles.clear();
            shelf.piles_of = Some(self.data.clone());
            if std::mem::take(&mut shelf.dropping) {
                shelf.event = Some(Event::Drop);
            }
        }
        let screen = shelf.open.as_ref().map(|open| open.screen.clone());
        self.place_pictures(&Area::of(window), screen.as_ref(), now, window);
        self.shelf.event = None;
    }

    /// The screens and the art under the page.
    pub(super) fn draw_shelf(&mut self, now: Instant, window: &mut Window) {
        let area = Area::of(window);
        let screen = self.shelf.open.as_ref().map(|open| open.screen.clone());
        self.draw_backdrop(&area, now, window);
        self.draw_screen(&area, screen.as_ref(), now, window);
        self.prepare_neighbours(&area, now, window);
        self.render_collection_menu(&area, window);
        self.render_delete_dialog(window);
        self.render_name_screen(&area, window);
        let shelf = &mut self.shelf;
        shelf.over.sweep(now);
        shelf.under.sweep(now);
        if shelf.over.running(now)
            || shelf.under.running(now)
            || shelf.level.running(now)
            || shelf.dim.running(now)
        {
            window.request_animation_frame();
        }
        art::release_bands();
    }
}

/// A level's motion: with reduced motion only a short fade.
fn timed(level: &Tween, now: Instant) -> Tween {
    let motion = if crate::theme::reduced_motion() {
        FADE
    } else {
        CHROME
    };
    Tween::new(level.value(now), motion.ms, motion.ease)
}

/// The place of a cover on the way between the browser and the grid.
pub(super) fn pile_start(pile: Pose, slot: Pose) -> Pose {
    const PILE_SCALE: f32 = 0.5;
    const PILE_DEPTH: f32 = 0.2;
    Pose::new(pile.x, pile.y + pile.h * PILE_DEPTH, slot.w, slot.h)
        .scaled(PILE_SCALE)
        .opacity(0.)
}
