//! The game's screenshots modal, the box's "View all". A large modal
//! (min(960px, 100vw - 48px) by min(860px, 100%)) with the Mine and
//! Community tabs in its header.
//!
//! - Mine: my screenshots of the game grouped by capture day (Today,
//!   Yesterday, then the weekday and date), local ones as their tiles.
//! - Community: "Hide spoilers" and the Recent / Top toggle (kept in
//!   `game-screenshot-sort-by`), the cards with their author and upload
//!   date; hidden spoilers page on by themselves until five pages in a row
//!   bring nothing to show, then "Load more screenshots". With community
//!   screenshots hidden in Settings it asks first.
//!
//! Both lists page on near their end (90% scrolled) and while they don't
//! fill the view; only the rows near the view are built.

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement, IntoElement, KeyDownEvent, MotionDurationExt, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, millis,
    prelude::*, px, svg,
};
use hydra_core::screenshots::feed::{SpoilerPaging, capture_day_start, group_by_capture_day};
use hydra_core::screenshots::mine::Status;

use super::feed::{Feed, Source};
use super::mine::{Mine, MineEntry};
use super::viewer::{self, Entry, NavList};
use super::widgets::{self, CardVariant, OpenFn};
use super::{hub, t, viewer_id};
use crate::assets::icon;
use crate::components::modal::{ModalAnim, ModalScroll, modal_frame_custom};
use crate::components::{ButtonTheme, button};
use crate::theme::{self, ease, hex, white};

/// MODAL_PAGE_SIZE / MY_SCREENSHOTS_PAGE_SIZE
const PAGE: usize = 24;
const SKELETONS: usize = 6;
/// GAME_SCREENSHOT_SORT_STORAGE_KEY
const SORT_KEY: &str = "game-screenshot-sort-by";
/// A list pages on until it overflows the view by this much.
const FILL_MARGIN: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Mine,
    Community,
}

struct Open {
    anim: ModalAnim,
    library: (String, String),
    community: (String, String),
    tab: Tab,
    /// the user asked to see the community's screenshots (hidden in
    /// Settings)
    proceeded: bool,
    /// the Mine tab (made while it shows)
    mine: Option<Mine>,
    mine_entries: Vec<MineEntry>,
    /// the Community tab (made while it shows)
    feed: Option<Entity<Feed>>,
    sort: &'static str,
    hide_spoilers: bool,
    paging: SpoilerPaging,
    on_hold: bool,
    scroll: ModalScroll,
    started: Instant,
    subscriptions: Vec<Subscription>,
    /// take the keys (on open, and back from the viewer)
    want_focus: bool,
    viewer_was_open: bool,
}

pub struct ScreenshotsModal {
    open: Option<Open>,
    focus: FocusHandle,
}

struct ModalGlobal(Entity<ScreenshotsModal>);

impl Global for ModalGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| {
        cx.observe(&hub(cx), |_, _, cx| cx.notify()).detach();
        ScreenshotsModal {
            open: None,
            focus: cx.focus_handle(),
        }
    });
    cx.set_global(ModalGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<ScreenshotsModal>> {
    cx.try_global::<ModalGlobal>().map(|g| g.0.clone())
}

/// Open on the Mine or the Community tab.
pub fn open_modal(
    library: (String, String),
    community: (String, String),
    tab: &'static str,
    cx: &mut App,
) {
    let Some(modal) = entity(cx) else { return };
    modal.update(cx, |m, cx| {
        let sort = match crate::app::storage_get(SORT_KEY).as_deref() {
            Some("top") => "top",
            _ => "recent",
        };
        m.open = Some(Open {
            anim: ModalAnim::opening(),
            library,
            community,
            tab: if tab == "community" {
                Tab::Community
            } else {
                Tab::Mine
            },
            proceeded: false,
            mine: None,
            mine_entries: Vec::new(),
            feed: None,
            sort,
            hide_spoilers: false,
            paging: SpoilerPaging::default(),
            on_hold: false,
            scroll: ModalScroll::default(),
            started: Instant::now(),
            subscriptions: Vec::new(),
            want_focus: true,
            viewer_was_open: false,
        });
        cx.notify();
    });
}

/// Close the modal (a link inside navigates away).
pub fn close_modal(cx: &mut App) {
    if let Some(modal) = entity(cx) {
        modal.update(cx, |m, cx| m.close(cx));
    }
}

impl ScreenshotsModal {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some(open) = self.open.as_mut() {
            open.anim.close();
        }
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(open) = self.open.as_mut()
            && open.tab != tab
        {
            open.tab = tab;
            // the other panel unmounts: its lists and filters go
            open.mine = None;
            open.feed = None;
            open.hide_spoilers = false;
            open.paging = SpoilerPaging::default();
            open.on_hold = false;
            open.subscriptions.clear();
            open.scroll = ModalScroll::default();
            open.started = Instant::now();
        }
        cx.notify();
    }

    /// The panel's lists, made the first time its tab draws.
    fn ensure_lists(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        match open.tab {
            Tab::Mine if open.mine.is_none() => {
                let mine = Mine::new(&open.library.0, &open.library.1, "recent", PAGE, cx);
                open.subscriptions
                    .push(cx.observe(&mine.feed, |_, _, cx| cx.notify()));
                open.mine = Some(mine);
            }
            Tab::Community if open.feed.is_none() => {
                let feed = Feed::create(None, cx);
                open.subscriptions
                    .push(cx.observe(&feed, |_, _, cx| cx.notify()));
                open.feed = Some(feed);
            }
            _ => {}
        }
        // the community feed: the sort and the viewer are the key
        if let Some(feed) = open.feed.clone() {
            let source = Source::Game {
                shop: open.community.0.clone(),
                object_id: open.community.1.clone(),
                sort: open.sort.to_string(),
                take: PAGE,
                needs_auth: viewer_id().is_some(),
            };
            feed.update(cx, |f, cx| f.set_source(Some(source), cx));
        }
    }
}

/// The capture day's label: Today, Yesterday, else the weekday and the date
/// (the year only for another year), first letter capitalized.
pub(crate) fn day_label(day_start: i64) -> SharedString {
    use chrono::{Datelike, Local, TimeZone};
    let today = capture_day_start(crate::app::now_ms());
    if day_start == today {
        return t("date_group_today");
    }
    if day_start == capture_day_start(today - 12 * 60 * 60 * 1000) {
        return t("date_group_yesterday");
    }
    let Some(date) = Local.timestamp_millis_opt(day_start).single() else {
        return SharedString::default();
    };
    let this_year = Local
        .timestamp_millis_opt(today)
        .single()
        .is_some_and(|d| d.year() == date.year());
    let language = crate::app::i18n().language().to_lowercase();
    let base = language
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_string();
    let (weekday, month, day, year) = (
        date.weekday().num_days_from_monday() as usize,
        date.month0() as usize,
        date.day(),
        date.year(),
    );
    const EN_W: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    const EN_M: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const PT_W: [&str; 7] = [
        "segunda-feira",
        "terça-feira",
        "quarta-feira",
        "quinta-feira",
        "sexta-feira",
        "sábado",
        "domingo",
    ];
    const PT_M: [&str; 12] = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ];
    const ES_W: [&str; 7] = [
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
        "domingo",
    ];
    const ES_M: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const FR_W: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    const FR_M: [&str; 12] = [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ];
    const DE_W: [&str; 7] = [
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
        "Sonntag",
    ];
    const DE_M: [&str; 12] = [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ];
    const IT_W: [&str; 7] = [
        "lunedì",
        "martedì",
        "mercoledì",
        "giovedì",
        "venerdì",
        "sabato",
        "domenica",
    ];
    const IT_M: [&str; 12] = [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ];
    let text = match base.as_str() {
        "en" => {
            let s = format!("{}, {} {day}", EN_W[weekday], EN_M[month]);
            if this_year { s } else { format!("{s}, {year}") }
        }
        "pt" | "es" => {
            let (w, m) = if base == "pt" {
                (PT_W, PT_M)
            } else {
                (ES_W, ES_M)
            };
            let s = format!("{}, {day} de {}", w[weekday], m[month]);
            if this_year {
                s
            } else {
                format!("{s} de {year}")
            }
        }
        "fr" | "it" => {
            let (w, m) = if base == "fr" {
                (FR_W, FR_M)
            } else {
                (IT_W, IT_M)
            };
            let s = format!("{} {day} {}", w[weekday], m[month]);
            if this_year { s } else { format!("{s} {year}") }
        }
        "de" => {
            let s = format!("{}, {day}. {}", DE_W[weekday], DE_M[month]);
            if this_year { s } else { format!("{s} {year}") }
        }
        // Intl would name the day in the language; the date in its order
        _ => hydra_i18n::date::format_date(&language, day_start),
    };
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()).into(),
        None => SharedString::default(),
    }
}

/// .game-screenshots-modal__empty: an icon in a 48px circle, the text,
/// and the actions under it.
fn empty(glyph: Option<&'static str>, text: SharedString, extra: Vec<AnyElement>) -> AnyElement {
    div()
        .px(px(16.))
        .py(px(48.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_color(hex(theme::BODY))
        .text_center()
        .children(glyph.map(|g| {
            div()
                .size(px(48.))
                .rounded_full()
                .bg(hex(theme::DARK_BACKGROUND))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon(g))
                        .size(px(24.))
                        .text_color(hex(theme::BODY)),
                )
        }))
        .child(text)
        .children(extra)
        .into_any_element()
}

/// A page failed to load: the message and a retry button.
fn load_error(text: SharedString, on_retry: impl Fn(&mut App) + 'static) -> AnyElement {
    div()
        .p(px(16.))
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_color(hex(theme::BODY))
        .child(text)
        .child(
            button("shots-load-error-retry", ButtonTheme::Outline)
                .label(t("retry"))
                .on_click(move |_, _, cx| on_retry(cx)),
        )
        .into_any_element()
}

fn loading_line() -> AnyElement {
    div()
        .p(px(16.))
        .flex()
        .justify_center()
        .text_color(hex(theme::BODY))
        .child(t("loading_screenshots"))
        .into_any_element()
}

/// The skeleton grid (six 16:9 boxes, radius 8).
fn skeleton_grid(width: f32, started: Instant) -> AnyElement {
    let (cols, w) = widgets::grid_columns(width, 220.0);
    let rows = SKELETONS.div_ceil(cols);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children((0..rows).map(|r| {
            div()
                .flex()
                .gap(px(12.))
                .children((0..cols).filter(|c| r * cols + c < SKELETONS).map(|_| {
                    crate::components::skeleton::skeleton(
                        Some(w),
                        w * 9.0 / 16.0,
                        8.0,
                        started,
                        hex(0x2a2a2a),
                    )
                }))
        }))
        .into_any_element()
}

/// One positioned row of the virtual list.
struct Row {
    top: f32,
    height: f32,
    kind: RowKind,
}

enum RowKind {
    Title(SharedString),
    Cards(Vec<usize>),
}

impl Render for ScreenshotsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self.open.as_ref().is_some_and(|o| o.anim.done(now)) {
            self.open = None;
        }
        if self.open.is_none() {
            return div().into_any_element();
        }
        self.ensure_lists(cx);
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let card_w = 960.0_f32.min(vw - 48.0);
        let card_h = 860.0_f32.min(vh - 48.0);
        // the scroller's content width: the card's border and padding, 4px right
        let inner_w = card_w - 2.0 - 30.0 - 4.0;
        let open = self.open.as_mut().expect("open");
        if open.anim.running(now) {
            window.request_animation_frame();
        }
        // the keys on open and when the viewer over it closes (not every
        // frame: dialogs over it keep theirs)
        let viewer_open = viewer::entity(cx).is_some_and(|v| v.read(cx).is_open());
        if !open.anim.closing
            && !viewer_open
            && (std::mem::take(&mut open.want_focus) || open.viewer_was_open)
        {
            window.focus(&self.focus, cx);
        }
        open.viewer_was_open = viewer_open;
        let weak = cx.entity().downgrade();
        let tab = open.tab;
        // nobody else has screenshots of a custom game
        let has_community = open.community.0 != "custom";
        let tabs = div().flex().items_center().gap(px(8.)).children(
            [
                (Tab::Mine, t("my_screenshots")),
                (Tab::Community, t("community_screenshots_tab")),
            ]
            .into_iter()
            .filter(|(id, _)| has_community || *id == Tab::Mine)
            .map(|(id, label)| {
                let active = id == tab;
                let weak = weak.clone();
                div()
                    .id(ElementId::Name(
                        if id == Tab::Mine {
                            "shots-tab-mine"
                        } else {
                            "shots-tab-community"
                        }
                        .into(),
                    ))
                    .mb(px(-1.))
                    .px(px(12.))
                    .py(px(8.))
                    .border_b_2()
                    .border_color(if active {
                        hex(theme::MUTED)
                    } else {
                        white(0.0)
                    })
                    .text_size(px(theme::BODY_SIZE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if active {
                        hex(theme::MUTED)
                    } else {
                        hex(theme::BODY)
                    })
                    .cursor_pointer()
                    .transitions(|tr| {
                        tr.text_color(millis(150).with_easing(ease))
                            .border_color(millis(150).with_easing(ease))
                    })
                    .hover(|s| s.text_color(hex(theme::MUTED)))
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |m, cx| m.set_tab(id, cx));
                    })
                    .child(label)
            }),
        );
        let community_hidden = super::preferences().hide_community;
        let show_comments = super::comments_enabled();
        let mut animating = false;
        let mut load_more: Option<Entity<Feed>> = None;
        // ---- the panel
        let started = open.started;
        let mut toolbar: Option<AnyElement> = None;
        let mut before: Vec<AnyElement> = Vec::new();
        let mut rows: Vec<Row> = Vec::new();
        let mut after: Vec<AnyElement> = Vec::new();
        let mut cards: Vec<Entry> = Vec::new();
        let mut card_w_px = 0.0;
        let mut variant = CardVariant::Tile;
        let mut can_load_more = false;
        let mut nav: Option<NavList> = None;
        match tab {
            Tab::Community if community_hidden && !open.proceeded => {
                let weak_proceed = weak.clone();
                before.push(empty(
                    Some("eye-closed-24"),
                    t("community_screenshots_hidden"),
                    vec![
                        div()
                            .mt(px(8.))
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(8.))
                            .child(
                                button("shots-go-settings", ButtonTheme::Primary)
                                    .label(t("go_to_settings"))
                                    .on_click(|_, _, cx| {
                                        close_modal(cx);
                                        crate::shell::navigate(
                                            "/settings?tab=screenshots#hide-community-screenshots",
                                            cx,
                                        );
                                    }),
                            )
                            .child(
                                button("shots-proceed", ButtonTheme::Outline)
                                    .label(t("proceed_anyway"))
                                    .on_click(move |_, _, cx| {
                                        let _ = weak_proceed.update(cx, |m, cx| {
                                            if let Some(o) = m.open.as_mut() {
                                                o.proceeded = true;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            )
                            .into_any_element(),
                    ],
                ));
            }
            Tab::Community => {
                let feed_entity = open.feed.clone().expect("community feed");
                let feed = feed_entity.read(cx);
                let hide = open.hide_spoilers;
                let visible: Vec<_> = feed
                    .items
                    .iter()
                    .filter(|s| !(hide && s.is_spoiler))
                    .cloned()
                    .collect();
                let can_more = feed.has_more() && !feed.loading && !feed.load_more_failed;
                // the spoiler paging
                open.paging = open.paging.track(feed.items.len(), visible.len());
                open.on_hold = open.paging.is_paused(hide, can_more);
                if open.paging.should_auto_load(hide, can_more) {
                    load_more = Some(feed_entity.clone());
                }
                let initial = !feed.has_loaded || (feed.loading && feed.items.is_empty());
                // the toolbar: Hide spoilers and the sort
                let weak_hide = weak.clone();
                let weak_sort = weak.clone();
                toolbar = Some(
                    div()
                        .flex_none()
                        .mb(px(16.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            crate::components::checkbox::checkbox(
                                "shots-hide-spoilers",
                                hide,
                                t("hide_spoilers"),
                                false,
                            )
                            .on_click(move |_, _, cx| {
                                let _ = weak_hide.update(cx, |m, cx| {
                                    if let Some(o) = m.open.as_mut() {
                                        o.hide_spoilers = !o.hide_spoilers;
                                    }
                                    cx.notify();
                                });
                            }),
                        )
                        .child(widgets::segmented(
                            "shots-sort",
                            open.sort,
                            vec![
                                ("recent", t("sort_recent"), Some("history")),
                                ("top", t("sort_top"), Some("flame")),
                            ],
                            Rc::new(move |sort, _, cx| {
                                crate::app::storage_set(SORT_KEY, sort);
                                let _ = weak_sort.update(cx, |m, cx| {
                                    if let Some(o) = m.open.as_mut() {
                                        o.sort = sort;
                                        o.paging = SpoilerPaging::default();
                                        o.scroll = ModalScroll::default();
                                    }
                                    cx.notify();
                                });
                            }),
                        ))
                        .into_any_element(),
                );
                if initial {
                    before.push(skeleton_grid(inner_w, started));
                    animating = true;
                } else if feed.has_failed {
                    let f = feed_entity.clone();
                    before.push(load_error(t("load_more_failed"), move |cx| {
                        f.update(cx, |f, cx| f.reload(cx))
                    }));
                } else if visible.is_empty() && (!feed.has_more() || open.on_hold) {
                    before.push(empty(
                        Some("image-24"),
                        t(if feed.items.is_empty() {
                            "no_game_screenshots"
                        } else {
                            "all_screenshots_are_spoilers"
                        }),
                        Vec::new(),
                    ));
                } else {
                    let (cols, w) = widgets::grid_columns(inner_w, 290.0);
                    card_w_px = w;
                    variant = CardVariant::Game;
                    let h = widgets::card_height(variant, w);
                    let mut top = 0.0;
                    for chunk_start in (0..visible.len()).step_by(cols) {
                        let end = (chunk_start + cols).min(visible.len());
                        rows.push(Row {
                            top,
                            height: h,
                            kind: RowKind::Cards((chunk_start..end).collect()),
                        });
                        top += h + 12.0;
                    }
                    cards = visible.iter().cloned().map(Entry::Uploaded).collect();
                    if feed.loading {
                        after.push(loading_line());
                    }
                    can_load_more = feed.has_more() && !feed.load_more_failed && !open.on_hold;
                    let filter: Option<
                        Rc<dyn Fn(&hydra_core::screenshots::feed::Screenshot) -> bool>,
                    > = if hide {
                        Some(Rc::new(|s| !s.is_spoiler))
                    } else {
                        None
                    };
                    nav = Some(NavList::feed(feed_entity.clone(), filter));
                }
                if open.on_hold {
                    let weak_more = weak.clone();
                    after.push(
                        div()
                            .mt(px(16.))
                            .flex()
                            .justify_center()
                            .child(
                                button("shots-load-more", ButtonTheme::Outline)
                                    .label(t("load_more_screenshots"))
                                    .on_click(move |_, _, cx| {
                                        let feed = weak_more.update(cx, |m, _| {
                                            m.open.as_mut().and_then(|o| {
                                                o.paging = o.paging.resume();
                                                o.on_hold = false;
                                                o.feed.clone()
                                            })
                                        });
                                        if let Ok(Some(feed)) = feed {
                                            feed.update(cx, |f, cx| f.load_more(cx));
                                        }
                                    }),
                            )
                            .into_any_element(),
                    );
                }
                if feed.load_more_failed {
                    let f = feed_entity.clone();
                    after.push(load_error(t("load_more_failed"), move |cx| {
                        f.update(cx, |f, cx| f.load_more(cx))
                    }));
                }
            }
            Tab::Mine => {
                let mine = open.mine.as_mut().expect("mine");
                let state = mine.state(cx);
                let feed = mine.feed.read(cx);
                match state.status {
                    Status::Failed => {
                        let (shop, object_id, f) =
                            (mine.shop.clone(), mine.object_id.clone(), mine.feed.clone());
                        before.push(
                            div()
                                .px(px(16.))
                                .py(px(48.))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(8.))
                                .text_color(hex(theme::BODY))
                                .child(t("screenshots_load_failed"))
                                .child(
                                    button("shots-mine-retry", ButtonTheme::Outline)
                                        .label(t("retry"))
                                        .on_click(move |_, _, cx| {
                                            let (shop, object_id) =
                                                (shop.clone(), object_id.clone());
                                            hub(cx).update(cx, |h, cx| {
                                                h.retry_local(&shop, &object_id, cx)
                                            });
                                            f.update(cx, |f, cx| {
                                                if f.source().is_some() {
                                                    f.reload(cx);
                                                }
                                            });
                                        }),
                                )
                                .into_any_element(),
                        );
                    }
                    Status::Loading => {
                        before.push(skeleton_grid(inner_w, started));
                        animating = true;
                    }
                    _ => {
                        if state.status == Status::Partial {
                            before.push(super::game_box::partial_notice(
                                state.local_failed,
                                state.published_failed,
                                mine,
                            ));
                        }
                        if state.items.is_empty() {
                            if state.status != Status::Partial {
                                before.push(empty(
                                    Some("image-24"),
                                    t("no_game_screenshots_yet"),
                                    vec![
                                        widgets::hotkey_tip(theme::BODY_SIZE, true)
                                            .into_any_element(),
                                    ],
                                ));
                            }
                        } else {
                            let (cols, w) = widgets::grid_columns(inner_w, 220.0);
                            card_w_px = w;
                            variant = CardVariant::Tile;
                            let h = widgets::card_height(variant, w);
                            let times: Vec<i64> = state.items.iter().map(Entry::time).collect();
                            let mut top = 0.0;
                            for (gi, (day, indexes)) in
                                group_by_capture_day(&times).into_iter().enumerate()
                            {
                                if gi > 0 {
                                    top += 24.0;
                                }
                                rows.push(Row {
                                    top,
                                    height: 19.0,
                                    kind: RowKind::Title(day_label(day)),
                                });
                                top += 19.0 + 12.0;
                                for chunk in indexes.chunks(cols) {
                                    rows.push(Row {
                                        top,
                                        height: h,
                                        kind: RowKind::Cards(chunk.to_vec()),
                                    });
                                    top += h + 12.0;
                                }
                                top -= 12.0;
                            }
                            cards = state.items.clone();
                            if feed.loading && feed.has_loaded {
                                after.push(loading_line());
                            }
                            can_load_more = state.can_fetch_published
                                && feed.has_more()
                                && !feed.load_more_failed;
                            open.mine_entries = state.items.clone();
                            let weak_entries = weak.clone();
                            nav = Some(NavList::entries(
                                mine.feed.clone(),
                                Rc::new(move |cx| {
                                    weak_entries
                                        .upgrade()
                                        .and_then(|m| {
                                            m.read(cx).open.as_ref().map(|o| o.mine_entries.clone())
                                        })
                                        .unwrap_or_default()
                                }),
                                open.library.clone(),
                            ));
                        }
                    }
                }
                if state.can_fetch_published && feed.load_more_failed {
                    let f = mine.feed.clone();
                    after.push(load_error(t("load_more_failed"), move |cx| {
                        f.update(cx, |f, cx| f.load_more(cx))
                    }));
                }
            }
        }
        // ---- the scroller (only the rows near the view are built)
        let open = self.open.as_mut().expect("open");
        let scroll = open.scroll.clone();
        if let Some(to) = scroll.thumb.take_pending() {
            scroll.handle.set_offset(gpui::point(px(0.), px(-to)));
        }
        let max = f32::from(scroll.handle.max_offset().y).max(0.0);
        let track = f32::from(scroll.handle.bounds().size.height);
        let offset = (-f32::from(scroll.handle.offset().y)).clamp(0.0, max);
        let list_h = rows.last().map_or(0.0, |r| r.top + r.height);
        // the notices above the list are short: a view's height of margin
        // covers them
        let view_top = offset;
        let margin = track.max(400.0);
        let mut built: Vec<AnyElement> = Vec::new();
        if let Some(nav) = nav.clone() {
            let hub_entity = hub(cx);
            let visible_rows: Vec<&Row> = rows
                .iter()
                .filter(|r| {
                    r.top + r.height >= view_top - margin && r.top <= view_top + track + margin
                })
                .collect();
            let elements = hub_entity.update(cx, |h, hcx| {
                let mut out = Vec::new();
                for row in visible_rows {
                    match &row.kind {
                        RowKind::Title(label) => out.push((
                            div()
                                .absolute()
                                .top(px(row.top))
                                .left_0()
                                .right_0()
                                .h(px(19.))
                                .text_size(px(theme::BODY_SIZE))
                                .line_height(px(19.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(theme::MUTED))
                                .child(label.clone())
                                .into_any_element(),
                            false,
                        )),
                        RowKind::Cards(indexes) => {
                            for (col, &i) in indexes.iter().enumerate() {
                                let Some(entry) = cards.get(i) else { continue };
                                let x = col as f32 * (card_w_px + 12.0);
                                let (el, anim) = match entry {
                                    Entry::Uploaded(s) => {
                                        let nav = nav.clone();
                                        let open: OpenFn = Rc::new(move |s, window, cx| {
                                            viewer::open_viewer(
                                                nav.clone(),
                                                Entry::Uploaded(s.clone()),
                                                window,
                                                cx,
                                            )
                                        });
                                        widgets::card(
                                            h,
                                            hcx,
                                            s,
                                            variant,
                                            card_w_px,
                                            tab == Tab::Mine,
                                            show_comments,
                                            open,
                                            now,
                                        )
                                    }
                                    Entry::Local(s) => {
                                        let nav = nav.clone();
                                        let open: widgets::LocalFn =
                                            Rc::new(move |s, window, cx| {
                                                viewer::open_viewer(
                                                    nav.clone(),
                                                    Entry::Local(s.clone()),
                                                    window,
                                                    cx,
                                                )
                                            });
                                        (
                                            widgets::local_tile(
                                                h, hcx, s, card_w_px, true, open, now, window,
                                            ),
                                            false,
                                        )
                                    }
                                };
                                out.push((
                                    div()
                                        .absolute()
                                        .top(px(row.top))
                                        .left(px(x))
                                        .child(el)
                                        .into_any_element(),
                                    anim,
                                ));
                            }
                        }
                    }
                }
                let anim = h.animating(now);
                h.sweep(window, now);
                (out, anim)
            });
            animating |= elements.1 || elements.0.iter().any(|(_, a)| *a);
            built = elements.0.into_iter().map(|(el, _)| el).collect();
        }
        // near the end (90%), or not filling the view (48px)
        if can_load_more {
            let content = max + track;
            let near_end = track > 0.0 && offset + track >= 0.9 * content;
            let not_filling = track > 0.0 && content <= track + FILL_MARGIN;
            if near_end || not_filling {
                load_more = load_more.or_else(|| match tab {
                    Tab::Community => open.feed.clone(),
                    Tab::Mine => open.mine.as_ref().map(|m| m.feed.clone()),
                });
            }
        }
        if let Some(feed) = load_more {
            cx.defer(move |cx| feed.update(cx, |f, cx| f.load_more(cx)));
        }
        if animating {
            window.request_animation_frame();
        }
        let list = (!rows.is_empty()).then(|| {
            div()
                .relative()
                .flex_none()
                .w(px(inner_w))
                .h(px(list_h))
                .children(built)
                .into_any_element()
        });
        let scroller = div()
            .flex_1()
            .min_h_0()
            .relative()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("shots-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll.handle)
                    .pr(px(4.))
                    .pb(px(24.))
                    .flex()
                    .flex_col()
                    .children(before)
                    .children(list)
                    .children(after),
            )
            .child(scroll.wheel.layer(scroll.handle.clone()))
            .when(max > 0.5 && track > 0.0, |d| {
                d.child(div().absolute().top_0().right_0().child(
                    crate::components::scroll_area::scrollbar(
                        track,
                        track + max,
                        offset,
                        max,
                        scroll.thumb.clone(),
                    ),
                ))
            });
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(toolbar)
            .child(scroller)
            .into_any_element();
        let close_weak = weak.clone();
        let frame = modal_frame_custom(
            "screenshots-modal",
            tabs.into_any_element(),
            card_w,
            card_h,
            &open.anim,
            now,
            body,
            move |_, cx| {
                let _ = close_weak.update(cx, |m, cx| m.close(cx));
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|m: &mut ScreenshotsModal, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        m.close(cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(frame)
            .into_any_element()
    }
}
