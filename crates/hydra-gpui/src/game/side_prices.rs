//! The sidebar's sponsored Instant Gaming prices, below the stats: one card
//! per store, a link to the API's redirect (`/instant-gaming/products/:id`),
//! which counts the click. Steam games only, behind the `INSTANT_GAMING` flag
//! and the `showInstantGamingPrices` preference. The section is a skeleton
//! while the request runs and is left out without offers. The download options
//! show the Steam key too.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, img, millis, prelude::*,
    px, svg,
};
use reqwest::Url;
use serde_json::{Map, Value};

use super::download_flow::{repack_row, repack_text};
use super::side::HeaderExtras;
use super::widgets::skeleton;
use super::{GamePage, data};
use crate::app::tr;
use crate::assets::icon;
use crate::theme::{self, ease, hex, white};

pub(crate) const FEATURE: &str = "INSTANT_GAMING";
/// On unless false.
pub(crate) const PREF: &str = "showInstantGamingPrices";
/// Below this sidebar width the cards leave out their chevron and sit closer,
/// so words and amounts don't break in the middle.
const COMPACT_BELOW: f32 = 340.0;
const HOVER_MS: u64 = 100;
/// The API's production host.
const API_HOST: &str = "api.hydralauncher.gg";

thread_local! {
    /// The preference, read once and then kept by `on_preferences_updated`:
    /// open pages ask every frame.
    static PREF_ON: Cell<Option<bool>> = const { Cell::new(None) };
}

fn stored_pref(prefs: &Map<String, Value>) -> bool {
    prefs.get(PREF).and_then(Value::as_bool).unwrap_or(true)
}

/// After every preferences write; the windows redraw then, so an open page
/// shows or drops its prices.
pub(crate) fn on_preferences_updated(prefs: &Map<String, Value>) {
    PREF_ON.set(Some(stored_pref(prefs)));
}

fn enabled() -> bool {
    crate::services::features::enabled(FEATURE)
        && PREF_ON.get().unwrap_or_else(|| {
            let on = stored_pref(&crate::services::prefs::get());
            PREF_ON.set(Some(on));
            on
        })
}

struct Store {
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    /// The icon's height at 20px wide.
    height: f32,
}

/// `None`: a store this version doesn't know.
fn store(id: &str) -> Option<Store> {
    let (id, name, icon, height) = match id {
        "steam" => ("steam", "Steam", "bi-steam", 20.),
        "xbox" => ("xbox", "Xbox", "xbox", 20.),
        "playstation" => ("playstation", "PlayStation", "playstation", 16.4),
        "nintendo" => ("nintendo", "Nintendo Switch", "nintendo-switch", 20.),
        "epic" => ("epic", "Epic Games", "epic-integration-logo", 20.),
        "gog" => ("gog", "GOG", "gog", 20.),
        "ubisoft" => ("ubisoft", "Ubisoft", "ubisoft", 20.),
        "ea" => ("ea", "EA", "ea", 20.),
        "rockstar" => ("rockstar", "Rockstar", "rockstar-games", 20.),
        "battlenet" => ("battlenet", "Battle.net", "battle-net", 20.),
        _ => return None,
    };
    Some(Store {
        id,
        name,
        icon,
        height,
    })
}

struct Offer {
    store: Store,
    /// Minor units: cents.
    price: i64,
    list_price: Option<i64>,
    /// The key's own name when it is for another edition than the page's.
    edition: Option<String>,
    url: String,
}

/// The stores with PC keys.
const PC_STORES: [&str; 7] = [
    "steam",
    "epic",
    "gog",
    "ubisoft",
    "ea",
    "rockstar",
    "battlenet",
];

/// The offers to show; never empty.
pub(crate) struct Answer {
    currency: String,
    offers: Vec<Offer>,
}

impl Answer {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        let currency = value.get("currency")?.as_str()?.to_string();
        let base = Url::parse(&hydra_core::config::api_url()).ok();
        let offers: Vec<Offer> = value
            .get("offers")?
            .as_array()?
            .iter()
            .filter_map(|offer| {
                let price = minor(offer.get("price")?)?;
                Some(Offer {
                    store: store(offer.get("store")?.as_str()?)?,
                    price,
                    list_price: offer
                        .get("listPrice")
                        .and_then(minor)
                        .filter(|list| *list > price),
                    edition: offer
                        .get("edition")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    url: offer_url(offer.get("url")?.as_str()?, base.as_ref())?,
                })
            })
            .collect();
        (!offers.is_empty()).then_some(Answer { currency, offers })
    }
}

/// Major units as whole cents.
fn minor(price: &Value) -> Option<i64> {
    price
        .as_f64()
        .filter(|p| p.is_finite() && *p > 0.0)
        .map(|p| (p * 100.0).round() as i64)
}

/// An offer's link when it is the API's: https on its production host, or the
/// origin of the API this build talks to (staging, a local one).
fn offer_url(url: &str, base: Option<&Url>) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let production = url.scheme() == "https"
        && url.host_str() == Some(API_HOST)
        && url.port_or_known_default() == Some(443);
    let configured = matches!(url.scheme(), "https" | "http")
        && base.is_some_and(|base| base.origin() == url.origin());
    let plain = url.username().is_empty() && url.password().is_none();
    (plain && (production || configured)).then(|| url.into())
}

#[derive(Default)]
enum State {
    /// Not asked: another shop, or the flag or the preference is off.
    #[default]
    Off,
    Loading(Instant),
    /// `None`: an error or no offers.
    Done(Option<Rc<Answer>>),
}

#[derive(Default)]
pub(super) struct Prices {
    state: State,
    /// The last request; an answer to an older one is dropped.
    request: u64,
}

impl Prices {
    pub(super) fn answered(&mut self, request: u64, answer: Option<Answer>) {
        if request == self.request && matches!(self.state, State::Loading(_)) {
            self.state = State::Done(answer.map(Rc::new));
        }
    }
}

/// A box in the header's font: "Sponsored".
fn sponsored_chip() -> AnyElement {
    div()
        .flex_none()
        .px(px(8.))
        .py(px(3.))
        .rounded(px(6.))
        .border_1()
        .border_color(white(0.2))
        .bg(white(0.1))
        .text_size(px(theme::TINY_SIZE))
        .line_height(px(15.))
        .whitespace_nowrap()
        .text_color(hex(theme::MUTED))
        .child(tr("game_details.instant_gaming_sponsored"))
        .into_any_element()
}

fn card() -> gpui::Div {
    div()
        .p(px(12.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .flex()
        .items_center()
        .gap(px(12.))
}

fn skeleton_card(started: Instant) -> AnyElement {
    card()
        .child(skeleton(Some(40.), 40., 4., started))
        .child(skeleton(Some(96.), 14., 4., started))
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.))
                .child(skeleton(Some(64.), 14., 4., started))
                .child(skeleton(Some(88.), 12., 4., started)),
        )
        .into_any_element()
}

fn amount(currency: &str, minor: i64) -> String {
    hydra_i18n::intl::currency(crate::app::i18n().language(), currency, minor).unwrap_or_else(
        // a currency newer than this version
        || format!("{currency} {}.{:02}", minor / 100, minor % 100),
    )
}

/// The price, over the store's own one struck through.
fn price_column(offer: &Offer, currency: &str) -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .whitespace_nowrap()
        .child(
            div()
                .text_size(px(16.))
                .line_height(px(20.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(theme::MUTED))
                .child(amount(currency, offer.price)),
        )
        .children(offer.list_price.map(|list| {
            div()
                .text_size(px(theme::SMALL_SIZE))
                .line_height(px(16.))
                .text_color(hex(theme::SUBTLE))
                .line_through()
                .child(amount(currency, list))
        }))
}

fn mark() -> gpui::Img {
    img(SharedString::from("images/instant-gaming.png"))
        .size(px(16.))
        .flex_none()
}

fn offer_card(index: usize, offer: &Offer, currency: &str, compact: bool) -> AnyElement {
    let i18n = crate::app::i18n();
    let url = offer.url.clone();
    let name = i18n.t_with(
        "game_details.instant_gaming_key",
        &[("store", offer.store.name.into())],
    );
    let saving = offer.list_price.map(|list| {
        i18n.t_with(
            "game_details.instant_gaming_save",
            &[("amount", amount(currency, list - offer.price).into())],
        )
    });
    card()
        .when(compact, |d| d.gap(px(8.)))
        .id(("price-offer", index))
        .bg(white(0.0))
        .transitions(|t| t.bg(millis(HOVER_MS).with_easing(ease)))
        .hover(|s| s.bg(white(0.1)))
        .cursor_pointer()
        .map(crate::components::focus::keyboard_link)
        .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
        .child(
            div()
                .size(px(40.))
                .flex_none()
                .rounded(px(8.))
                .bg(white(0.06))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icon(offer.store.icon))
                        .w(px(20.))
                        .h(px(offer.store.height))
                        .text_color(hex(theme::BODY)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme::BODY_SIZE))
                        .line_height(px(20.))
                        .text_color(hex(theme::BODY))
                        .child(name),
                )
                .children(offer.edition.clone().map(|edition| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(16.))
                        .text_color(hex(theme::BODY))
                        .child(edition)
                }))
                .children(saving.map(|saving| {
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .line_height(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(theme::SUCCESS))
                        .child(saving)
                })),
        )
        .child(price_column(offer, currency))
        .when(!compact, |d| {
            d.child(
                svg()
                    .path(icon("chevron-right-16"))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::BODY)),
            )
        })
        .into_any_element()
}

impl GamePage {
    /// Asks for the prices once they may show and forgets them once they may
    /// not: the flag can arrive and the preference change while the page is
    /// open.
    pub(super) fn sync_prices(&mut self) {
        let wanted = self.route.shop == "steam" && enabled();
        if wanted != matches!(self.prices.state, State::Off) {
            return;
        }
        self.lazy.invalidate();
        self.prices.request += 1;
        if !wanted {
            self.prices.state = State::Off;
            return;
        }
        self.prices.state = State::Loading(Instant::now());
        data::fetch_prices(
            self.api.clone(),
            self.route.shop.clone(),
            self.route.object_id.clone(),
            crate::app::i18n().language().to_string(),
            self.prices.request,
            self.tx.clone(),
        );
    }

    pub(super) fn render_prices(
        &mut self,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let compact = self.widths().0 < COMPACT_BELOW;
        let cards: Vec<AnyElement> = match &self.prices.state {
            State::Off | State::Done(None) => return None,
            State::Loading(started) => {
                // the skeleton's sweep
                self.decorative_frame = true;
                (0..2).map(|_| skeleton_card(*started)).collect()
            }
            State::Done(Some(answer)) => answer
                .offers
                .iter()
                .enumerate()
                .map(|(index, offer)| offer_card(index, offer, &answer.currency, compact))
                .collect(),
        };
        let content = div()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(div().flex().flex_col().gap(px(8.)).children(cards))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .text_size(px(theme::SMALL_SIZE))
                    .line_height(px(18.))
                    .text_color(hex(theme::SUBTLE))
                    .child(
                        svg()
                            .path(icon("heart"))
                            .size(px(14.))
                            .flex_none()
                            .mt(px(2.))
                            .text_color(hex(theme::SUBTLE)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().child(tr("game_details.instant_gaming_partner")))
                            .child(div().child(tr("game_details.instant_gaming_support"))),
                    ),
            )
            .into_any_element();
        let extras = HeaderExtras {
            logo: Some(mark().into_any_element()),
            chip: Some(sponsored_chip()),
        };
        Some(self.section_with("prices", "Instant Gaming".into(), extras, now, content, cx))
    }

    /// A PC key in the download options, for a game that isn't in the user's
    /// Steam library: the Steam key, else the cheapest. `term` filters it like
    /// the Steam option.
    pub(super) fn render_key_option(&self, term: &str) -> Option<AnyElement> {
        let State::Done(Some(answer)) = &self.prices.state else {
            return None;
        };
        let offer = answer
            .offers
            .iter()
            .filter(|o| PC_STORES.contains(&o.store.id))
            .min_by_key(|o| (o.store.id != "steam", o.price))?;
        let owned = self.entry.as_ref().is_some_and(|entry| {
            entry.members.iter().any(|g| {
                g.shop() == "steam" && !g.flag("isDeleted") && g.flag("hasActiveSteamImport")
            })
        });
        let title = offer
            .edition
            .clone()
            .or_else(|| self.details.as_ref().map(|d| d.name.clone()))
            .unwrap_or_else(|| self.route.title.clone());
        let matches = [offer.store.name, "Instant Gaming", title.as_str()]
            .iter()
            .any(|text| text.to_lowercase().contains(term));
        if owned || !matches {
            return None;
        }
        let url = offer.url.clone();
        Some(
            div()
                .id("repack-instant-gaming")
                .map(repack_row)
                .flex_row()
                .items_center()
                .gap(px(16.))
                .pr(px(16.))
                .map(crate::components::focus::keyboard_link)
                .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(mark())
                                .child(
                                    div()
                                        .min_w_0()
                                        .min_h(px(20.))
                                        .text_size(px(theme::BUTTON_SIZE))
                                        .text_color(hex(theme::BODY))
                                        .map(|d| repack_text(d, false))
                                        .child(title),
                                )
                                .child(sponsored_chip()),
                        )
                        .child(
                            div()
                                .min_h(px(20.))
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .map(|d| repack_text(d, true))
                                .child(crate::app::i18n().t_with(
                                    "game_details.instant_gaming_buy_key",
                                    &[("store", offer.store.name.into())],
                                )),
                        ),
                )
                .child(price_column(offer, &answer.currency))
                .into_any_element(),
        )
    }
}
