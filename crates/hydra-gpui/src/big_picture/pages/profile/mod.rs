//! The profile page. The frame, the hero (banner layers or the empty
//! gradient, the bottom fade, avatar, name, username, badges, the
//! actions), the stats (hours with the weekly bars, games, average,
//! favorite game, achievements, points), then the sections of
//! `sections.rs`: Souvenirs, Screenshots, Recent Activity, Library, Recent
//! Achievements and Friends, with the page's focus chain.
//!
//! The souvenir sync status and its cleanup modal run on the main app's
//! queue service (`sections::souvenir_sync_status`, `souvenir_cleanup_modal`).
//!
//! Sign out asks for a confirmation first (a test run never signs out).
//! The likes (souvenirs, screenshots) and another user's hero buttons (the
//! main window's friend actions and the gift checkout) are writes: never
//! pressed in tests, and test mode refuses them.
//!
//! Data (reads): the stored user details for the own profile,
//! `GET /users/{id}` (badges, another user's identity),
//! `GET /users/{id}/stats`, `GET /badges?locale=en` (no auth),
//! `GET /users/{id}/souvenirs`, the screenshots' games and first page,
//! `GET /profile/friends` (or `/users/{id}/friends`), the library ordered
//! by achievements and each game's unlocks, another user's library; the
//! favorite game, the recent activity and the library row from the local
//! library (own profile).
//!
//! The copy's text shadow is drawn (the vendored `Styled::text_shadow`).

mod sections;
mod souvenir_cards;
pub(in crate::big_picture) mod souvenir_lightbox;

thread_local! {
    /// The souvenirs' next page is loading (the request's generation).
    static SOUVENIRS_LOADING_MORE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// The next page (`skip` = the loaded count) of the shown profile's
/// souvenirs, appended (new ids only).
pub(in crate::big_picture) fn load_more_souvenirs(cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    if SOUVENIRS_LOADING_MORE.with(|l| l.get()).is_some() {
        return;
    }
    let request = root.read(cx).pages.profile.data.as_ref().and_then(|d| {
        let page = d.souvenirs.as_ref()?;
        let loaded = page.get("items").and_then(Value::as_array)?.len();
        let total = page.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
        (loaded < total).then(|| (d.target.clone(), d.generation, loaded))
    });
    let Some((user, generation, skip)) = request else {
        return;
    };
    SOUVENIRS_LOADING_MORE.with(|l| l.set(Some(generation)));
    let signed_in = crate::app::user_details().is_some();
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-profile-souvenirs-more",
        move || {
            if souvenir_cards::mocked() {
                return Ok(Value::Null);
            }
            hydra_core::profile::fetch_souvenirs(
                &api,
                &user,
                SOUVENIRS_PAGE_SIZE,
                skip,
                "recent",
                None,
                signed_in,
            )
        },
        move |result, cx| {
            SOUVENIRS_LOADING_MORE.with(|l| l.set(None));
            let Ok(next) = result else { return };
            let Some(root) = crate::big_picture::root() else {
                return;
            };
            root.update(cx, |root, cx| {
                if let Some(page) = root
                    .pages
                    .profile
                    .data
                    .as_mut()
                    .filter(|d| d.generation == generation)
                    .and_then(|d| d.souvenirs.as_mut())
                    && let Some(items) = page.get_mut("items").and_then(|v| v.as_array_mut())
                {
                    let known: std::collections::HashSet<String> = items
                        .iter()
                        .filter_map(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
                        .collect();
                    for item in next
                        .get("items")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                        if !known.contains(id) {
                            items.push(item.clone());
                        }
                    }
                    if let Some(total) = next.get("total") {
                        page["total"] = total.clone();
                    }
                }
                cx.notify();
            });
        },
    );
}

/// A souvenir was deleted from its lightbox: the profile's row drops it.
pub(in crate::big_picture) fn souvenir_removed(id: &str, cx: &mut gpui::App) {
    let Some(root) = crate::big_picture::root() else {
        return;
    };
    let id = id.to_string();
    cx.defer(move |cx| {
        root.update(cx, |root, cx| {
            if let Some(page) = root
                .pages
                .profile
                .data
                .as_mut()
                .and_then(|d| d.souvenirs.as_mut())
                && let Some(items) = page.get_mut("items").and_then(|v| v.as_array_mut())
            {
                let before = items.len();
                items.retain(|v| v.get("id").and_then(|i| i.as_str()) != Some(id.as_str()));
                if items.len() < before
                    && let Some(total) = page.get("total").and_then(|t| t.as_i64())
                {
                    page["total"] = serde_json::Value::from((total - 1).max(0));
                }
            }
            cx.notify();
        });
    });
}

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, Styled, StyledImage, WeakEntity, Window, div, img, prelude::*, px, svg,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::api::Options;
use hydra_core::library::{LibraryGame, Presentation};
use hydra_core::library_row::Cell;
use hydra_core::screenshots::feed::{GameFilterItem, Page, Screenshot};
use serde_json::Value;

use super::super::app::BigPicture;
use super::library::art::{self, Made, Premul};
use super::library::hero::HeroState;
use crate::app::{tr, tr_with};
use crate::big_picture::components::button::{Button, Variant};
use crate::big_picture::components::focus_carousel::FocusCarouselState;
use crate::big_picture::components::{exact, icon};
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

const PAGE_REGION_ID: &str = "profile-page";
/// The lightbox's paging source for the screenshots row's feed.
const SCREENSHOTS_PAGING: &str = "profile-screenshots";
const HERO_ACTIONS_REGION_ID: &str = "profile-hero-actions";
const SIGN_OUT_BUTTON_ID: &str = "profile-hero-sign-out";
const EXTERNAL_PRIMARY_ACTION_ID: &str = "profile-hero-external-primary";
const EXTERNAL_SECONDARY_ACTION_ID: &str = "profile-hero-external-secondary";
const EXTERNAL_TERTIARY_ACTION_ID: &str = "profile-hero-external-tertiary";

/// The gift button's action (the checkout at `/gift` for the recipient);
/// every other one is a friend action.
const GIFT_ACTION: &str = "GIFT";

/// One of another user's hero buttons.
struct ExternalAction {
    label: gpui::SharedString,
    variant: Variant,
    icon: &'static str,
    /// `GIFT_ACTION` or the friend action its press sends.
    action: &'static str,
}

/// Another user's hero buttons, with their English labels.
fn external_actions(profile: &Value) -> Vec<ExternalAction> {
    let entry = |text: &str, variant, icon, action| ExternalAction {
        label: exact(text),
        variant,
        icon,
        action,
    };
    let mut actions = Vec::new();
    if profile
        .get("canReceiveCloudGift")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        actions.push(entry(
            "Gift Hydra Cloud",
            Variant::Secondary,
            "gift",
            GIFT_ACTION,
        ));
    }
    let block = || entry("Block User", Variant::Danger, "prohibit", "BLOCK");
    let relation = profile.get("relation").filter(|r| !r.is_null());
    let Some(relation) = relation else {
        actions.push(entry("Add Friend", Variant::Secondary, "user-plus", "SEND"));
        actions.push(block());
        return actions;
    };
    let profile_id = text(profile, "id").unwrap_or_default();
    if text(relation, "status") == Some("ACCEPTED") {
        actions.push(entry(
            "Remove Friend",
            Variant::Secondary,
            "user-minus",
            "UNDO_FRIENDSHIP",
        ));
        actions.push(block());
    } else if text(relation, "BId") == Some(profile_id) {
        actions.push(entry(
            "Cancel Request",
            Variant::Secondary,
            "x-circle",
            "CANCEL",
        ));
    } else {
        actions.push(entry(
            "Accept Request",
            Variant::Secondary,
            "check-circle",
            "ACCEPTED",
        ));
        actions.push(entry(
            "Ignore Request",
            Variant::Danger,
            "x-circle",
            "REFUSED",
        ));
    }
    actions
}

/// An external hero button's press: the gift checkout, or the friend
/// action through the main window's friend actions
/// (`hydra_core::profile::friend_action`). Every one reaches the other
/// person; test mode refuses the API write
/// (`test_mode::social_write_blocked`) and the checkout's browser open.
fn press_external_action(action: &'static str, cx: &mut gpui::App) {
    let mut request = None;
    with_page(cx, |page| {
        let Some(data) = page.data.as_ref() else {
            return;
        };
        let Some(profile) = data.profile.as_ref() else {
            return;
        };
        let user_id = text(profile, "id").unwrap_or_default().to_string();
        if user_id.is_empty() || page.is_own(&data.target) {
            return;
        }
        if action == GIFT_ACTION {
            crate::services::checkout::open_checkout(
                crate::services::checkout::CheckoutOptions::gift_for(&user_id),
            );
            return;
        }
        if page.performing_action {
            return;
        }
        let relation = profile.get("relation").cloned().unwrap_or(Value::Null);
        let target = hydra_core::profile::friend_action_target(action, &user_id, &relation);
        page.performing_action = true;
        request = Some((data.generation, user_id, target));
    });
    let Some((generation, user_id, target)) = request else {
        return;
    };
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-profile-friend-action",
        move || {
            hydra_core::profile::friend_action(&api, action, &target)?;
            if action == "BLOCK" {
                return Ok(None);
            }
            // the other user's profile again
            api.get(&format!("/users/{user_id}"), &[], Options::default())
                .map(Some)
        },
        move |result, cx| {
            if result.is_ok() {
                crate::services::realtime::on_friend_action(action, cx);
            }
            with_page(cx, |page| {
                page.performing_action = false;
                if let Ok(Some(profile)) = &result
                    && let Some(data) = page.data.as_mut().filter(|d| d.generation == generation)
                    && profile.is_object()
                {
                    data.profile = Some(profile.clone());
                }
            });
            // BLOCK: back; a failure keeps the profile as it is
            if let Ok(None) = result
                && let Some(root) = crate::big_picture::root()
            {
                root.update(cx, |root, cx| root.go(-1, cx));
            }
        },
    );
}
const SCROLL_ID: &str = "page";
/// The hero's height.
const HERO_H: f32 = 540.;

/// The weekly bars' placeholder (the API has no weekly data yet) and
/// their opacities.
const WEEKLY: [(&str, f32, f32); 7] = [
    ("M", 0.62, 1.),
    ("T", 0.14, 0.5),
    ("W", 0.36, 0.72),
    ("T", 0.26, 0.5),
    ("F", 0.34, 0.5),
    ("S", 0.42, 0.72),
    ("S", 0.72, 1.),
];

/// The screenshot feed's next page: loading, and a failed page.
#[derive(Clone, Copy, Default)]
struct MoreState {
    loading: bool,
    failed: bool,
}

/// One route's loads.
#[derive(Default)]
struct Data {
    target: String,
    generation: u64,
    profile: Option<Value>,
    profile_done: bool,
    stats: Option<Value>,
    /// The souvenirs' first page (items, total, hidden reason), once answered
    /// (`Null` when it failed).
    souvenirs: Option<Value>,
    /// The screenshots: the game filter's games, and the first page for the
    /// current sort and filter (`Err` on a failed first page).
    screenshot_games: Option<Vec<GameFilterItem>>,
    screenshots: Option<Result<Page, ()>>,
    screenshots_generation: u64,
    /// The next page's state (loading, a failed page).
    screenshots_more: MoreState,
    /// The friends and their total.
    friends: Option<(Vec<Value>, i64)>,
    /// The recent achievements.
    achievement_groups: Option<Vec<sections::AchievementGroup>>,
    /// Another user's library (after the stats) and its recently played
    /// games.
    remote_library: Option<(Vec<Value>, i64)>,
    rows: std::cell::RefCell<Option<Rc<LibraryRows>>>,
    remote_recent: Option<Vec<Value>>,
    /// Another user's most played game.
    remote_favorite: Option<Value>,
}

pub struct ProfilePage {
    #[allow(dead_code)]
    this: WeakEntity<BigPicture>,
    scroll: ScrollHandle,
    last_focus: Option<String>,
    hero: HeroState,
    data: Option<Data>,
    generation: u64,
    /// The profile's badges.
    badges: Option<Vec<Value>>,
    /// The library row's carousel.
    pub(in crate::big_picture) carousel: FocusCarouselState,
    /// The screenshots' sort and game filter (kept for the session).
    screenshot_sort: String,
    screenshot_filter: String,
    /// The screenshot row's own horizontal scroller.
    screenshot_row_scroll: ScrollHandle,
    /// The souvenirs row's own scroller.
    souvenir_scroll: ScrollHandle,
    /// How many friends to ask for.
    friends_take: usize,
    /// A friend action runs: the external hero buttons show their loading
    /// state.
    performing_action: bool,
    /// The sign-out confirmation (its presence) and the sign-out running.
    sign_out_motion: crate::big_picture::components::modal::ModalMotion,
    signing_out: bool,
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn with_page(cx: &mut gpui::App, f: impl FnOnce(&mut ProfilePage)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.profile);
            cx.notify();
        });
    }
}

/// A compact English number with at most one fraction digit (1.2K, 3M).
pub fn compact_number(value: Option<f64>) -> String {
    let Some(value) = value.filter(|v| v.is_finite()) else {
        return "--".into();
    };
    let units = ["", "K", "M", "B", "T"];
    let sign = if value < 0. { "-" } else { "" };
    let mut v = value.abs();
    let mut unit = 0;
    while v >= 1000. && unit < units.len() - 1 {
        v /= 1000.;
        unit += 1;
    }
    // round half away from zero to one decimal; 999.95K is 1M
    let mut rounded = (v * 10.).round() / 10.;
    if rounded >= 1000. && unit < units.len() - 1 {
        rounded = (rounded / 1000. * 10.).round() / 10.;
        unit += 1;
    }
    let text = if rounded.fract() == 0. {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.1}")
    };
    format!("{sign}{text}{}", units[unit])
}

/// Whole hours, or minutes under an hour.
fn hours(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds else {
        return "--".into();
    };
    let h = (seconds / 3600.).floor();
    if seconds > 0. && h == 0. {
        let minutes = (seconds / 60.).floor().max(1.);
        return tr_with(
            "big_picture.compact_minutes",
            &[("count", (minutes as i64).to_string().into())],
        )
        .to_string();
    }
    tr_with(
        "big_picture.compact_hours",
        &[("count", (h as i64).to_string().into())],
    )
    .to_string()
}

impl ProfilePage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        ProfilePage {
            this,
            scroll: ScrollHandle::new(),
            last_focus: None,
            hero: HeroState::default(),
            data: None,
            generation: 0,
            badges: None,
            carousel: FocusCarouselState::default(),
            screenshot_sort: "recent".into(),
            screenshot_filter: hydra_core::screenshots::feed::ALL_GAMES_FILTER.into(),
            screenshot_row_scroll: ScrollHandle::new(),
            souvenir_scroll: ScrollHandle::new(),
            friends_take: FRIENDS_INITIAL_TAKE,
            performing_action: false,
            sign_out_motion: crate::big_picture::components::modal::ModalMotion::new(),
            signing_out: false,
        }
    }

    /// A screenshot write elsewhere (a like): the screenshots row's copy
    /// follows.
    pub(in crate::big_picture) fn apply_screenshot_edit(
        &mut self,
        id: &str,
        edit: &hydra_core::screenshots::feed::Edit,
    ) {
        if let Some(Ok(page)) = self.data.as_mut().and_then(|d| d.screenshots.as_mut()) {
            for s in page.items.iter_mut().filter(|s| s.id == id) {
                edit.apply(s);
            }
        }
    }

    /// A screenshot deleted: the screenshots row drops it.
    pub(in crate::big_picture) fn remove_screenshot(&mut self, id: &str) {
        if let Some(Ok(page)) = self.data.as_mut().and_then(|d| d.screenshots.as_mut()) {
            page.items.retain(|s| s.id != id);
        }
    }

    /// Opens the sign-out confirmation.
    fn open_sign_out(&mut self) {
        self.sign_out_motion
            .set_visible(true, std::time::Instant::now());
    }

    /// Closes the sign-out confirmation.
    fn close_sign_out(&mut self) {
        if self.signing_out {
            return;
        }
        self.sign_out_motion
            .set_visible(false, std::time::Instant::now());
    }

    /// Signs out through the main app (the session, the library and the
    /// downloads go), then goes to `/`. A test run never signs out: the data
    /// copy would lose its session, and only the account's password could
    /// bring it back.
    fn confirm_sign_out(&mut self, cx: &mut Context<BigPicture>) {
        if self.signing_out {
            return;
        }
        if hydra_core::test_mode::block("sign out") {
            self.sign_out_motion
                .set_visible(false, std::time::Instant::now());
            return;
        }
        self.signing_out = true;
        crate::services::auth::sign_out(cx);
        self.signing_out = false;
        self.sign_out_motion
            .set_visible(false, std::time::Instant::now());
        let this = self.this.clone();
        cx.defer(move |cx| {
            let _ = this.update(cx, |root, cx| root.navigate("/", false, cx));
        });
    }

    /// The sign-out confirmation modal (danger).
    fn render_sign_out(&self, window: &mut Window) {
        use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
        let exact = crate::big_picture::components::exact;
        let modal = ConfirmationModal {
            layer_id: "profile-sign-out-confirmation".into(),
            title: exact(&tr("user_profile.sign_out_modal_title")),
            description: exact(&tr("user_profile.sign_out_modal_text")),
            confirm_label: exact(&tr("user_profile.sign_out")),
            cancel_label: exact(&tr("user_profile.cancel")),
            on_close: Handler::new(|_, cx| with_page(cx, |page| page.close_sign_out())),
            on_confirm: Handler::new(|_, cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        root.pages.profile.confirm_sign_out(cx);
                        cx.notify();
                    });
                }
            }),
            loading: self.signing_out,
            danger: true,
            close_on_backdrop: true,
            style: confirmation::style(window),
            power_buttons: false,
        }
        .render(&self.sign_out_motion, window);
        if let Some(modal) = modal {
            crate::big_picture::components::modal::layer_portal(modal);
        }
    }

    /// Shows every friend: the friends again with `take` = the total.
    fn show_all_friends(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let total = data.friends.as_ref().map_or(0, |f| f.1).max(0) as usize;
        if total > self.friends_take {
            self.friends_take = total;
            let (target, generation) = (data.target.clone(), data.generation);
            self.load_friends(target, generation);
        }
    }

    fn load_friends(&mut self, target: String, generation: u64) {
        let own = self.is_own(&target);
        // `take` and `skip: 0`, no shops (Big Picture asks again with a
        // bigger `take`)
        let take = self.friends_take;
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-profile-friends",
            move || {
                hydra_core::profile::fetch_friends(
                    &api,
                    (!own).then_some(target.as_str()),
                    take,
                    0,
                    &[],
                )
            },
            move |result, cx| {
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                        data.friends = Some(match result {
                            Ok(v) => {
                                let list = v
                                    .get("friends")
                                    .and_then(Value::as_array)
                                    .cloned()
                                    .unwrap_or_default();
                                let total = v
                                    .get("totalFriends")
                                    .and_then(Value::as_f64)
                                    .map_or(list.len() as i64, |t| t as i64);
                                (list, total)
                            }
                            Err(_) => (Vec::new(), 0),
                        });
                    }
                })
            },
        );
    }

    fn is_own(&self, target: &str) -> bool {
        crate::app::user_details()
            .as_ref()
            .and_then(|u| text(u, "id"))
            .is_some_and(|id| id == target)
    }

    /// The screenshots: the game filter's games (once per user) and the first
    /// page for the sort and the filter.
    fn load_screenshots(&mut self, games_too: bool) {
        if !crate::screenshot_ui::enabled() {
            return;
        }
        let Some(data) = self.data.as_mut() else {
            return;
        };
        if data.target.is_empty() {
            return;
        }
        let signed_in = crate::app::user_details().is_some();
        let options = if signed_in {
            Options::default()
        } else {
            Options::public()
        };
        let (target, generation) = (data.target.clone(), data.generation);
        if games_too {
            let api = crate::app::api();
            let path = hydra_core::screenshots::feed::user_screenshot_games_path(&target);
            crate::ui_thread::spawn(
                "bp-profile-screenshot-games",
                move || api.get(&path, &[], options),
                move |result, cx| {
                    with_page(cx, |page| {
                        if let Some(data) =
                            page.data.as_mut().filter(|d| d.generation == generation)
                        {
                            data.screenshot_games = Some(
                                result
                                    .ok()
                                    .map(|v| GameFilterItem::list_from_value(&v))
                                    .unwrap_or_default(),
                            );
                        }
                    })
                },
            );
        }
        data.screenshots_generation += 1;
        let page_generation = data.screenshots_generation;
        data.screenshots = None;
        data.screenshots_more = MoreState::default();
        // the feed empties: the row mounts again at its start
        self.screenshot_row_scroll
            .set_offset(gpui::point(px(0.), px(0.)));
        let (path, query) = self.screenshots_request(&target, None);
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-profile-screenshots",
            move || {
                let query: Vec<(&str, String)> =
                    query.iter().map(|(k, v)| (*k, v.clone())).collect();
                api.get(&path, &query, options)
            },
            move |result, cx| {
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_mut().filter(|d| {
                        d.generation == generation && d.screenshots_generation == page_generation
                    }) {
                        data.screenshots =
                            Some(result.map(|v| Page::from_value(&v)).map_err(|_| ()));
                    }
                })
            },
        );
    }

    /// The user screenshots path for the sort and the game filter (the filter
    /// is `shop:objectId`; a game the list doesn't have reads every game).
    fn screenshots_request(
        &self,
        target: &str,
        cursor: Option<&str>,
    ) -> (String, Vec<(&'static str, String)>) {
        let (shop, object_id) = match self.screenshot_filter.split_once(':') {
            Some((shop, id)) => (Some(shop.to_string()), Some(id.to_string())),
            None => (None, None),
        };
        hydra_core::screenshots::feed::user_screenshots_path(
            target,
            cursor,
            hydra_core::screenshots::feed::PAGE_SIZE,
            &self.screenshot_sort,
            shop.as_deref(),
            object_id.as_deref().filter(|id| !id.is_empty()),
        )
    }

    /// The screenshot feed's next page after the cursor, merged by id;
    /// nothing while a page loads, before the first page, without a cursor or
    /// after a failed page (only the retry asks again).
    fn load_more_screenshots(&mut self, retry: bool) {
        let target_cursor = {
            let Some(data) = self.data.as_mut() else {
                return;
            };
            if data.screenshots_more.loading || (data.screenshots_more.failed && !retry) {
                return;
            }
            let Some(Ok(page)) = &data.screenshots else {
                return;
            };
            let Some(cursor) = page.next_cursor.clone() else {
                return;
            };
            data.screenshots_more = MoreState {
                loading: true,
                failed: false,
            };
            (
                data.target.clone(),
                cursor,
                data.generation,
                data.screenshots_generation,
            )
        };
        let (target, cursor, generation, page_generation) = target_cursor;
        let options = if crate::app::user_details().is_some() {
            Options::default()
        } else {
            Options::public()
        };
        let (path, query) = self.screenshots_request(&target, Some(&cursor));
        let api = crate::app::api();
        crate::ui_thread::spawn(
            "bp-profile-screenshots-more",
            move || {
                let query: Vec<(&str, String)> =
                    query.iter().map(|(k, v)| (*k, v.clone())).collect();
                api.get(&path, &query, options)
            },
            move |result, cx| {
                with_page(cx, |page| {
                    let Some(data) = page.data.as_mut().filter(|d| {
                        d.generation == generation && d.screenshots_generation == page_generation
                    }) else {
                        return;
                    };
                    data.screenshots_more.loading = false;
                    match result {
                        Ok(value) => {
                            if let Some(Ok(current)) = data.screenshots.as_mut() {
                                let next = Page::from_value(&value);
                                hydra_core::screenshots::feed::merge_pages(
                                    &mut current.items,
                                    &next.items,
                                    |s| s.id.as_str(),
                                );
                                if next.total.is_some() {
                                    current.total = next.total;
                                }
                                current.next_cursor = next.next_cursor;
                            }
                        }
                        Err(error) => {
                            log::error!(target: "renderer", "Failed to load more screenshots: {error}");
                            data.screenshots_more.failed = true;
                        }
                    }
                });
                // the open lightbox follows the feed
                let mut feed = None;
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_ref()
                        && let Some(Ok(current)) = data.screenshots.as_ref()
                    {
                        feed = Some((
                            current.items.clone(),
                            current.next_cursor.is_some(),
                            data.screenshots_more.failed,
                        ));
                    }
                });
                if let Some((items, has_more, failed)) = feed {
                    super::screenshots::lightbox::sync(
                        SCREENSHOTS_PAGING,
                        &items,
                        has_more,
                        failed,
                        cx,
                    );
                }
            },
        );
    }

    pub(in crate::big_picture) fn left(&mut self) {
        self.last_focus = None;
    }

    fn show_hero_for_its_actions(&mut self, window: &mut Window) {
        const HERO_ACTIONS: [&str; 4] = [
            SIGN_OUT_BUTTON_ID,
            EXTERNAL_PRIMARY_ACTION_ID,
            EXTERNAL_SECONDARY_ACTION_ID,
            EXTERNAL_TERTIARY_ACTION_ID,
        ];
        let focus = nav::current_focus_id().or_else(|| self.last_focus.clone());
        if focus == self.last_focus {
            return;
        }
        if let Some(id) = focus.as_deref().filter(|id| HERO_ACTIONS.contains(id)) {
            let top = nav::item_bounds(id)
                .zip(nav::scroll_bounds(SCROLL_ID))
                .map_or(0., |(item, view)| {
                    let below = item.bottom() + px(theme::spacing(8.)) - view.bottom();
                    f32::from(below - self.scroll.offset().y).max(0.)
                });
            nav::scroll::animate(
                SCROLL_ID,
                hydra_bp_nav::auto_scroll::ScrollOffsets {
                    left: 0.,
                    top: f64::from(top),
                },
                window,
            );
        }
        self.last_focus = focus;
    }

    fn load(&mut self, target: String, cx: &mut Context<BigPicture>) {
        self.generation += 1;
        let generation = self.generation;
        self.data = Some(Data {
            target: target.clone(),
            generation,
            ..Default::default()
        });
        self.friends_take = FRIENDS_INITIAL_TAKE;
        self.carousel = FocusCarouselState::default();
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        if self.badges.is_none() {
            self.badges = Some(Vec::new());
            let api = crate::app::api();
            crate::ui_thread::spawn(
                "bp-profile-badges",
                move || api.get("/badges?locale=en", &[], Options::public()),
                |result, cx| {
                    let list = result
                        .ok()
                        .and_then(|v| v.as_array().cloned())
                        .unwrap_or_default();
                    with_page(cx, |page| page.badges = Some(list));
                },
            );
        }
        if target.is_empty() {
            return;
        }
        let own = self.is_own(&target);
        // the souvenir sync status (the own profile only)
        crate::souvenir_sync::refresh(own);
        let api = crate::app::api();
        let id = target.clone();
        crate::ui_thread::spawn(
            "bp-profile-user",
            move || api.get(&format!("/users/{id}"), &[], Options::default()),
            move |result, cx| {
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                        data.profile = result.ok().filter(Value::is_object);
                        data.profile_done = true;
                        // another user's recent achievements: their profile's
                        // `hasActiveSubscription`
                        let subscribed = data.profile.as_ref().is_some_and(|p| {
                            p.get("hasActiveSubscription")
                                .and_then(Value::as_bool)
                                .unwrap_or(false)
                        });
                        if !own && subscribed {
                            load_recent_achievements(data.target.clone(), false, generation);
                        }
                    }
                })
            },
        );
        let api = crate::app::api();
        let stats_target = target.clone();
        crate::ui_thread::spawn(
            "bp-profile-stats",
            move || {
                api.get(
                    &format!("/users/{stats_target}/stats"),
                    &[],
                    Options::default(),
                )
            },
            move |result, cx| {
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                        data.stats = result.ok().filter(Value::is_object);
                        // another user's library waits for the stats' `libraryCount`
                        if !own {
                            let known = data
                                .stats
                                .as_ref()
                                .and_then(|s| s.get("libraryCount"))
                                .and_then(Value::as_f64)
                                .map(|c| c.max(0.) as usize);
                            load_remote_library(data.target.clone(), generation, known);
                        }
                    }
                })
            },
        );
        // the souvenirs
        let signed_in = crate::app::user_details().is_some();
        let api = crate::app::api();
        let user = target.clone();
        crate::ui_thread::spawn(
            "bp-profile-souvenirs",
            move || {
                // a test run's made-up souvenirs (the account has none)
                if souvenir_cards::mocked() {
                    return Ok(souvenir_cards::mock());
                }
                // the souvenirs path with its defaults: no language
                hydra_core::profile::fetch_souvenirs(
                    &api,
                    &user,
                    SOUVENIRS_PAGE_SIZE,
                    0,
                    "recent",
                    None,
                    signed_in,
                )
            },
            move |result, cx| {
                with_page(cx, |page| {
                    if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                        data.souvenirs = Some(result.unwrap_or(Value::Null));
                    }
                })
            },
        );
        self.load_screenshots(true);
        self.load_friends(target.clone(), generation);
        // the recent achievements (the target's subscription; the own profile
        // reads its own unlocks; another user's waits for their profile's
        // `hasActiveSubscription`, see `bp-profile-user` above)
        let subscribed = crate::services::library_sync::has_active_subscription();
        if own && subscribed {
            load_recent_achievements(target.clone(), true, generation);
        }
        // another user's most played game (the first of `sortBy=playtime`; a
        // failure leaves none) and recently played games
        if !own {
            let api = crate::app::api();
            let user = target.clone();
            crate::ui_thread::spawn(
                "bp-profile-favorite",
                move || LibraryQuery::Playtime.fetch(&api, &user),
                move |result, cx| {
                    with_page(cx, |page| {
                        if let Some(data) =
                            page.data.as_mut().filter(|d| d.generation == generation)
                        {
                            data.remote_favorite = result.ok().and_then(|v| {
                                v.get("library")
                                    .and_then(Value::as_array)
                                    .and_then(|l| l.first().cloned())
                            });
                        }
                    })
                },
            );
            let api = crate::app::api();
            let user = target.clone();
            crate::ui_thread::spawn(
                "bp-profile-recent",
                move || LibraryQuery::PlayedRecently.fetch(&api, &user),
                move |result, cx| {
                    with_page(cx, |page| {
                        if let Some(data) =
                            page.data.as_mut().filter(|d| d.generation == generation)
                        {
                            data.remote_recent = Some(
                                result
                                    .ok()
                                    .and_then(|v| {
                                        v.get("library").and_then(Value::as_array).cloned()
                                    })
                                    .unwrap_or_default(),
                            );
                        }
                    })
                },
            );
        }
    }

    pub fn render(
        &mut self,
        user_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let me = crate::app::user_details();
        let me_id = me.as_ref().and_then(|u| text(u, "id")).map(str::to_string);
        // the target user: the route's user, else the signed-in user
        let target = user_id
            .map(str::to_string)
            .or(me_id.clone())
            .unwrap_or_default();
        if self.data.as_ref().map(|d| &d.target) != Some(&target) {
            self.load(target.clone(), cx);
        }
        self.show_hero_for_its_actions(window);
        // the souvenir cards open the lightbox for this user's souvenirs
        souvenir_cards::set_owner(&target);
        // the souvenir row's paging (more to load, loading)
        let (souvenirs_more, _) = self
            .data
            .as_ref()
            .and_then(|d| d.souvenirs.as_ref())
            .map(|page| {
                let loaded = page
                    .get("items")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let total = page.get("total").and_then(Value::as_u64).unwrap_or(0) as usize;
                (loaded < total, total)
            })
            .unwrap_or((false, 0));
        souvenir_cards::set_paging(
            souvenirs_more,
            SOUVENIRS_LOADING_MORE.with(|l| l.get()).is_some(),
        );
        // a `?souvenir=` waiting for the souvenirs
        if let Some(items) = self
            .data
            .as_ref()
            .and_then(|d| d.souvenirs.as_ref())
            .and_then(|v| v.get("items"))
            .and_then(|v| v.as_array())
        {
            souvenir_lightbox::open_pending(
                items,
                &target,
                souvenirs_more,
                SOUVENIRS_LOADING_MORE.with(|l| l.get()).is_some(),
                cx,
            );
            // the lightbox walks the souvenirs loaded since it opened
            if souvenir_lightbox::is_open() {
                souvenir_lightbox::sync(items);
            }
        }
        art::begin_frame();
        let data = self.data.as_ref().expect("loaded above");
        let profile = data.profile.clone();
        let profile_done = data.profile_done;
        let stats = data.stats.clone();
        let own = user_id.is_none() || user_id.map(str::to_string) == me_id;
        // the hero's user
        let external = profile.as_ref();
        let hero_user: Option<&Value> = if own { me.as_ref() } else { external };
        let badge_names: Vec<String> = external
            .filter(|p| !own || text(p, "id") == me_id.as_deref())
            .and_then(|p| p.get("badges"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|b| b.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let badges: Vec<(String, String)> = badge_names
            .iter()
            .filter_map(|name| {
                self.badges.as_ref()?.iter().find_map(|b| {
                    (text(b, "name") == Some(name.as_str())).then(|| {
                        (
                            // the tooltip's content: the badge's title
                            text(b, "title").unwrap_or(name.as_str()).to_string(),
                            b.get("badge")
                                .and_then(|x| text(x, "url"))
                                .unwrap_or_default()
                                .to_string(),
                        )
                    })
                })
            })
            .collect();
        let loading = !own && !profile_done;
        let subscribed = if own {
            crate::services::library_sync::has_active_subscription()
        } else {
            external.is_some_and(|p| {
                p.get("hasActiveSubscription")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            })
        };

        // the profile's games: the own library grouped (not concealed), or
        // the other user's remote library
        let rows = library_rows(data, own, subscribed);
        // another user's remote favorite, else its fallback
        let favorite = if own {
            rows.favorite.clone()
        } else {
            data.remote_favorite
                .as_ref()
                .or_else(|| {
                    // the remote library's most played (`playTimeInSeconds`; the
                    // first of equals, a stable sort)
                    let seconds = |g: &Value| g["playTimeInSeconds"].as_f64().unwrap_or(0.);
                    let library = data.remote_library.as_ref().map(|(l, _)| l.as_slice());
                    library
                        .unwrap_or_default()
                        .iter()
                        .filter(|g| seconds(g) > 0.)
                        .fold(None::<&Value>, |best, g| match best {
                            Some(b) if seconds(b) >= seconds(g) => Some(b),
                            _ => Some(g),
                        })
                })
                .map(remote_favorite)
        };
        let library_rows = &rows.library;
        let total_library = if own {
            library_rows.len() as f64
        } else {
            stats
                .as_ref()
                .and_then(|s| s.get("libraryCount"))
                .and_then(Value::as_f64)
                .or(data.remote_library.as_ref().map(|(_, t)| *t as f64))
                .unwrap_or(0.)
        };
        let activity: Vec<sections::Activity> = if own {
            recent_games(&rows.recent, subscribed)
        } else {
            let remote = data.remote_recent.as_deref().unwrap_or_default();
            if remote.is_empty() {
                recent_games(&rows.recent, subscribed)
            } else {
                let remote: Vec<Presentation> =
                    remote.iter().filter_map(remote_presentation).collect();
                recent_games(&recent_rows(&remote), subscribed)
            }
        };
        let carousel_rows = &rows.carousel;

        // the souvenirs
        let souvenirs = sections::Souvenirs {
            total: data
                .souvenirs
                .as_ref()
                .and_then(|s| s.get("total"))
                .and_then(Value::as_f64)
                .unwrap_or(0.) as i64,
            loading: data.souvenirs.is_none(),
            hidden: data
                .souvenirs
                .as_ref()
                .and_then(|s| text(s, "hiddenReason"))
                .is_some(),
            own,
            subscribed,
            items: data
                .souvenirs
                .as_ref()
                .and_then(|s| s.get("items"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into(),
            card_up: None,
            scroll: self.souvenir_scroll.clone(),
        };
        // the screenshots
        let screenshots_enabled = crate::screenshot_ui::enabled() && !target.is_empty();
        let filtered = self.screenshot_filter != hydra_core::screenshots::feed::ALL_GAMES_FILTER;
        let empty_page = Page::default();
        let (shot_page, shot_failed) = match &data.screenshots {
            Some(Ok(page)) => (page, false),
            Some(Err(())) => (&empty_page, true),
            None => (&empty_page, false),
        };
        let shot_games: &[GameFilterItem] = data.screenshot_games.as_deref().unwrap_or(&[]);
        let base_total = external
            .filter(|p| text(p, "id") == Some(target.as_str()))
            .and_then(|p| p.get("screenshotCount"))
            .and_then(Value::as_f64)
            .map(|c| c as i64);
        let shot_total = if filtered {
            base_total.or(shot_page.total)
        } else {
            shot_page.total.or(base_total)
        };
        let show_controls = sections::show_screenshot_controls(
            shot_page.hidden_reason.as_deref(),
            shot_games.len(),
            filtered,
            shot_page.items.len(),
        );
        let first_shot = shot_page
            .items
            .first()
            .map(|s| sections::screenshot_item_id(&s.id));
        let shot_retry = shot_failed.then(|| "profile-screenshots-retry".to_string());
        let (shots_first, shots_from_below) = if screenshots_enabled {
            let controls = show_controls.then(|| sections::SCREENSHOTS_FILTER_ID.to_string());
            (
                controls
                    .clone()
                    .or(first_shot.clone())
                    .or(shot_retry.clone()),
                first_shot.clone().or(shot_retry).or(controls),
            )
        } else {
            (None, None)
        };
        let friends: Vec<Value> = data
            .friends
            .as_ref()
            .map(|f| f.0.clone())
            .unwrap_or_default();
        let total_friends = data.friends.as_ref().map_or(0, |f| f.1);
        let groups: Vec<sections::AchievementGroup> =
            data.achievement_groups.clone().unwrap_or_default();
        let can_view_achievements = subscribed;
        // owned copies: the page renders through `&mut self` below
        let shot_items: Vec<Screenshot> = shot_page.items.clone();
        let shot_hidden: Option<String> = shot_page.hidden_reason.clone();
        let shot_games: Vec<GameFilterItem> = shot_games.to_vec();
        let shots_loading = data.screenshots.is_none();
        // more to load (loaded, with a next cursor) and the next page's state
        let shot_has_more = shot_page.next_cursor.is_some();
        let shot_more = data.screenshots_more;
        let filter_value = self.screenshot_filter.clone();
        let sort_value = self.screenshot_sort.clone();
        let offsets = ChromiumOffsets::new(
            screenshots_enabled.then(|| {
                (
                    show_controls,
                    shot_items.len(),
                    super::screenshots::card_width(window),
                )
            }),
            activity.len(),
            souvenirs.total == 0,
        );

        // the page's navigation
        let first_activity = activity
            .first()
            .map(|g| sections::activity_item_id(&g.shop, &g.object_id));
        let last_activity = activity
            .last()
            .map(|g| sections::activity_item_id(&g.shop, &g.object_id));
        let first_library = carousel_rows
            .first()
            .map(|r| sections::library_item_id(r.game.shop(), r.game.object_id()));
        let first_achievement = (can_view_achievements && own)
            .then(|| groups.first())
            .flatten()
            .map(|g| sections::achievement_item_id(&g.shop, &g.object_id));
        let first_friend = friends
            .first()
            .and_then(|f| text(f, "id"))
            .map(sections::friend_item_id);
        let first_social = first_achievement.clone().or(first_friend.clone());
        let hero_actions = if own {
            Some(SIGN_OUT_BUTTON_ID.to_string())
        } else {
            hero_user
                .filter(|p| !external_actions(p).is_empty())
                .map(|_| EXTERNAL_PRIMARY_ACTION_ID.to_string())
        };
        // the first souvenir focus: the sync status's action when the own
        // queue has issues, else the first souvenir card
        let sync_action = (own && subscribed)
            .then(crate::souvenir_sync::bp_state)
            .filter(|s| s.status.total() > 0)
            .map(|s| sections::souvenir_sync_action_id(&s.status).to_string());
        let first_card = (!souvenirs.loading && !souvenirs.hidden)
            .then(|| souvenirs.items.first().map(souvenir_cards::item_id))
            .flatten();
        let first_souvenir: Option<String> = sync_action.clone().or(first_card);
        // the souvenir cards' up: the sync action, else the section's up
        let mut souvenirs = souvenirs;
        souvenirs.card_up = sync_action.clone().or(hero_actions.clone());
        let above_activity = shots_from_below
            .clone()
            .or(first_souvenir.clone())
            .or(hero_actions.clone());
        let below_screenshots = first_activity
            .clone()
            .or(first_library.clone())
            .or(first_social.clone());
        let first_content = first_souvenir
            .clone()
            .or(shots_first.clone())
            .or(first_activity.clone())
            .or(first_library.clone())
            .or(first_social.clone());
        let activity_down = first_library.clone().or(first_social.clone());
        let library_up = last_activity.clone().or(above_activity.clone());
        let screenshots_up = first_souvenir.clone().or(hero_actions.clone());
        let social_up = first_library
            .clone()
            .or(last_activity.clone())
            .or(above_activity.clone());

        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(PAGE_REGION_ID).scope(|| {
                // inside the page's region (the route focus enters it)
                let hero = self.render_hero(
                    hero_user,
                    own,
                    &badges,
                    loading,
                    first_content.as_deref(),
                    window,
                );
                let mut sections_el = div()
                    .flex()
                    .flex_col()
                    .gap(px(64.))
                    .pt(px(128.))
                    .child(stats_section(stats.as_ref(), favorite.as_ref(), window));
                if hero_user.is_some() {
                    // the sync status's up / down (the souvenirs' up, the first
                    // card or the souvenirs' down)
                    let souvenir_down = shots_first
                        .clone()
                        .or(first_activity.clone())
                        .or(first_library.clone())
                        .or(first_social.clone());
                    sections_el = sections_el.child(sections::souvenirs(
                        &souvenirs,
                        hero_actions.as_deref(),
                        souvenir_down.as_deref(),
                        window,
                    ));
                    if screenshots_enabled {
                        let this = self.this.clone();
                        let on_filter: Rc<dyn Fn(&str, &mut Window, &mut gpui::App)> = {
                            let this = this.clone();
                            Rc::new(move |value, _, cx| {
                                let value = value.to_string();
                                let _ = this.update(cx, |root, cx| {
                                    let page = &mut root.pages.profile;
                                    page.screenshot_filter = value;
                                    page.load_screenshots(false);
                                    cx.notify();
                                });
                            })
                        };
                        let on_sort: Rc<dyn Fn(&str, &mut Window, &mut gpui::App)> =
                            Rc::new(move |value, _, cx| {
                                let value = value.to_string();
                                let _ = this.update(cx, |root, cx| {
                                    let page = &mut root.pages.profile;
                                    page.screenshot_sort = value;
                                    page.load_screenshots(false);
                                    cx.notify();
                                });
                            });
                        // the screenshot lightbox on the section's feed: a step
                        // past its end loads the next page
                        let on_open: Rc<dyn Fn(&Screenshot) -> Handler> = {
                            let items = shot_items.clone();
                            let paging = super::screenshots::lightbox::Paging {
                                source: SCREENSHOTS_PAGING,
                                has_more: shot_has_more,
                                failed: shot_more.failed,
                                load_more: |cx| {
                                    with_page(cx, |page| page.load_more_screenshots(true))
                                },
                            };
                            Rc::new(move |s| {
                                let items = items.clone();
                                let index = items.iter().position(|i| i.id == s.id).unwrap_or(0);
                                Handler::new(move |_, cx| {
                                    super::screenshots::lightbox::open_paged(
                                        items.clone(),
                                        index,
                                        paging,
                                        cx,
                                    )
                                })
                            })
                        };
                        // load more / retry (the page's, or the first one's)
                        let on_load_more: Rc<dyn Fn(&mut gpui::App)> =
                            Rc::new(|cx| with_page(cx, |page| page.load_more_screenshots(false)));
                        let on_retry_more = Handler::new(|_, cx| {
                            with_page(cx, |page| page.load_more_screenshots(true))
                        });
                        let on_retry = Handler::new(|_, cx| {
                            with_page(cx, |page| page.load_screenshots(false))
                        });
                        sections_el = sections_el.child(sections::screenshots_section(
                            sections::ScreenshotsSection {
                                items: &shot_items,
                                games: &shot_games,
                                total: shot_total,
                                loading: shots_loading,
                                failed: shot_failed,
                                hidden_reason: shot_hidden.as_deref(),
                                filter: &filter_value,
                                sort: &sort_value,
                                own,
                                up: screenshots_up.clone(),
                                down: below_screenshots.clone(),
                                on_filter,
                                on_sort,
                                on_open,
                                has_more: shot_has_more,
                                loading_more: shot_more.loading,
                                load_more_failed: shot_more.failed,
                                row_scroll: self.screenshot_row_scroll.clone(),
                                on_load_more,
                                on_retry_more,
                                on_retry,
                            },
                            window,
                        ));
                    }
                    sections_el = sections_el.child(sections::activity(
                        &activity,
                        above_activity.as_deref(),
                        activity_down.as_deref(),
                        &offsets.activity_media,
                        window,
                    ));
                    sections_el = sections_el.child(sections::library_row(
                        &rows,
                        total_library as usize,
                        offsets.library_card,
                        library_up.as_deref(),
                        first_social.as_deref(),
                        &mut self.carousel,
                        window,
                    ));
                    sections_el = sections_el.child(sections::social(
                        sections::Social {
                            groups: &groups,
                            unlocked_count: stats
                                .as_ref()
                                .and_then(|s| s.get("unlockedAchievementSum"))
                                .and_then(Value::as_f64),
                            can_view: can_view_achievements,
                            own,
                            friends: &friends,
                            total_friends,
                            up: social_up.clone(),
                        },
                        window,
                    ));
                }
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .pb(px(96.))
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .child(hero)
                    .child(sections_el)
                    .into_any_element()
            })
        });
        art::end_frame(window);
        self.render_sign_out(window);
        let scroll = div()
            .id("scroll-area-page")
            .relative()
            .size_full()
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("profile-page-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(div().min_h_full().bg(theme::background()).child(content)),
            );
        div()
            .relative()
            .size_full()
            .child(
                // the page pulled up under the header
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .bg(theme::background())
                    .text_color(theme::text())
                    .child(scroll),
            )
            .children(super::screenshots::lightbox::render(window))
            // the lightbox's modals: manage and report over the viewer
            .children(super::screenshots::manage_modal::render(window, cx))
            .children(super::screenshots::lightbox::render_delete(window))
            // the souvenir lightbox and its delete confirmation; the
            // souvenir content warning is the page's confirmation modal
            // (the default backdrop, under the lightbox): a step inside
            // the lightbox raises it out of sight
            .children(souvenir_lightbox::render_warning(window))
            .children(souvenir_lightbox::render(window))
            .children(souvenir_lightbox::render_delete(window))
            // the report modal (a screenshot's or a souvenir's): its
            // backdrop is over both lightboxes; drawn before the souvenir
            // lightbox, a souvenir's Report opened it out of sight
            .children(super::screenshots::report_modal::render(window))
            .children(super::screenshots::sensitive_modal::render(window))
            .children(sections::souvenir_cleanup_modal(window))
            .into_any_element()
    }

    /// The profile hero.
    fn render_hero(
        &mut self,
        user: Option<&Value>,
        own: bool,
        badges: &[(String, String)],
        loading: bool,
        first_content: Option<&str>,
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        let width = (f32::from(window.viewport_size().width) - 88.).max(1.);
        let (device_w, device_h) = (
            (width * scale).round() as u32,
            (HERO_H * scale).round() as u32,
        );
        let banner = user.and_then(|u| text(u, "backgroundImageUrl"));
        let fill = |image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        };
        let media: Vec<AnyElement> = match banner {
            Some(url) => {
                super::library::hero::animated_background_layers(
                    &mut self.hero,
                    url,
                    device_w,
                    device_h,
                    window,
                )
                .0
            }
            None => empty_hero(device_w, device_h)
                .image()
                .map(|i| fill(i).into_any_element())
                .into_iter()
                .collect(),
        };
        let overlay = hero_overlay(device_h).image().map(fill);
        let name = user
            .and_then(|u| text(u, "displayName"))
            .map(str::to_string)
            .unwrap_or_else(|| {
                if loading {
                    "Loading profile...".into()
                } else {
                    "Profile".into()
                }
            });
        // the username, else the id: another user's hero user has no username
        let username = user
            .and_then(|u| {
                own.then(|| text(u, "username"))
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .or_else(|| text(u, "id"))
            })
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let avatar = avatar(user.and_then(|u| text(u, "profileImageUrl")), window);
        let copy = div()
            .flex()
            .flex_col()
            .gap(px(theme::SPACING_UNIT))
            .min_w_0()
            // text shadow: 0 2px 16px rgba(0, 0, 0, 0.8)
            .text_shadow(gpui::TextShadow::new(
                px(0.),
                px(2.),
                px(16.),
                crate::theme::black(0.8),
            ))
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(20.))
                    .line_height(theme::normal_line_height(20.))
                    .font_weight(FontWeight::BOLD)
                    .child(exact(&name)),
            )
            .children(username.map(|u| {
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(theme::text_secondary())
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(u)
            }))
            .when(!badges.is_empty(), |d| {
                d.child(div().flex().items_center().gap(px(4.)).mt(px(4.)).children(
                    badges.iter().enumerate().map(|(index, (title, url))| {
                        // the badge's tooltip below it: its title
                        let name = (index, title);
                        let w = (24. * scale).round() as u32;
                        let art = art::picture(
                            &format!("bp-profile-badge:{w}:{url}"),
                            url,
                            move |image| Made::from(art::contain_fit(&image, w, w)),
                        );
                        let trigger = div()
                            .id(gpui::SharedString::from(format!(
                                "profile-badge-{}",
                                name.0
                            )))
                            .size(px(24.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(art.ready().map(|(image, (iw, ih))| {
                                img(ImageSource::Render(image))
                                    .w(px(iw as f32 / scale))
                                    .h(px(ih as f32 / scale))
                            }))
                            .into_any_element();
                        crate::big_picture::components::tooltip::Tooltip::new(
                            format!("profile-badge-tooltip-{}", name.0),
                            exact(name.1),
                        )
                        .position(crate::big_picture::components::tooltip::Position::Bottom)
                        .render(trigger, window)
                    }),
                ))
            });
        // another user's hero actions (`press_external_action`: every one
        // reaches the other person or opens checkout; never pressed in tests,
        // and test mode refuses their writes)
        let external = if own {
            Vec::new()
        } else {
            user.map(external_actions).unwrap_or_default()
        };
        let performing = self.performing_action;
        let external_actions_el = (!external.is_empty()).then(|| {
            Group::horizontal(HERO_ACTIONS_REGION_ID).scope(|| {
                let count = external.len();
                let ids = [
                    EXTERNAL_PRIMARY_ACTION_ID,
                    EXTERNAL_SECONDARY_ACTION_ID,
                    EXTERNAL_TERTIARY_ACTION_ID,
                ];
                let buttons: Vec<AnyElement> = external
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| {
                        let id = ids[index.min(2)];
                        // primary: left to the sidebar, right to the
                        // secondary; secondary: left / right its
                        // neighbours; tertiary: left to the secondary
                        let left = if index == 0 {
                            FocusOverrideTarget::item(nav_ids::BIG_PICTURE_SIDEBAR_PROFILE_ID)
                        } else {
                            FocusOverrideTarget::item(ids[(index - 1).min(1)])
                        };
                        let right = if index + 1 < count && index < 2 {
                            FocusOverrideTarget::item(ids[index + 1])
                        } else {
                            FocusOverrideTarget::Block
                        };
                        let overrides = FocusOverrides::new()
                            .with(FocusDirection::Left, left)
                            .with(FocusDirection::Right, right)
                            .with(FocusDirection::Down, sections::target(first_content));
                        let action = entry.action;
                        let mut button = Button::new(id, entry.label.clone())
                            .variant(entry.variant)
                            .icon(entry.icon, 20.)
                            .navigation_overrides(overrides)
                            .loading(performing)
                            .on_click(Handler::new(move |_, cx| press_external_action(action, cx)));
                        button.suppress_auto_scroll = true;
                        button.render(window)
                    })
                    .collect();
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(4.)))
                    .child(nav::elements::region_probe(HERO_ACTIONS_REGION_ID))
                    .children(buttons)
            })
        });
        // the own profile's Sign out
        let actions = own.then(|| {
            Group::horizontal(HERO_ACTIONS_REGION_ID).scope(|| {
                let overrides = FocusOverrides::new()
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(nav_ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    )
                    .with(FocusDirection::Right, FocusOverrideTarget::Block)
                    // down to the first content
                    .with(FocusDirection::Down, sections::target(first_content));
                let mut sign_out = Button::new(SIGN_OUT_BUTTON_ID, tr("user_profile.sign_out"))
                    .variant(Variant::Danger)
                    .icon("sign-out", 20.)
                    .navigation_overrides(overrides)
                    // sign out: the confirmation first
                    .on_click(Handler::new(|_, cx| {
                        with_page(cx, |page| page.open_sign_out())
                    }));
                sign_out.suppress_auto_scroll = true;
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(theme::spacing(4.)))
                    .child(nav::elements::region_probe(HERO_ACTIONS_REGION_ID))
                    .child(sign_out.render(window))
            })
        });
        div()
            .id("profile-hero")
            .relative()
            .flex_none()
            .w_full()
            .h(px(HERO_H))
            .bg(theme::background())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .children(media)
                    .children(overlay),
            )
            .child(
                // the hero content: at the bottom, moved down by half its height
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(HERO_H - 64.))
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(theme::spacing(12.)))
                    .px(px(theme::spacing(16.)))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(theme::spacing(5.)))
                            .min_w_0()
                            .child(avatar)
                            .child(copy),
                    )
                    .children(actions)
                    .children(external_actions_el),
            )
            .into_any_element()
    }
}

/// The friends list's first `take` (it grows to the total).
const FRIENDS_INITIAL_TAKE: usize = 5;

const SOUVENIRS_PAGE_SIZE: usize = 24;

/// The profile's library queries, through the main window's
/// `GET /users/{id}/library` (authenticated; `sortBy` before the shops).
enum LibraryQuery {
    /// `take={known_count}&skip=0`: the whole library at once.
    All { known_count: usize },
    /// `take=12&skip={loaded}`: the next page.
    Page { skip: usize },
    /// `take=12&skip=0&sortBy=achievementCount&shop=steam&shop=launchbox`
    MostAchievements,
    /// `take=3&skip=0&sortBy=playedRecently`
    PlayedRecently,
    /// `take=1&skip=0&sortBy=playtime` (the favorite game)
    Playtime,
}

impl LibraryQuery {
    fn query(&self) -> Vec<(&'static str, String)> {
        let page =
            |take: usize, skip: usize| vec![("take", take.to_string()), ("skip", skip.to_string())];
        match self {
            Self::All { known_count } => page(*known_count, 0),
            Self::Page { skip } => page(12, *skip),
            Self::MostAchievements => {
                let mut q = page(12, 0);
                q.push(("sortBy", "achievementCount".into()));
                q.push(("shop", "steam".into()));
                q.push(("shop", "launchbox".into()));
                q
            }
            Self::PlayedRecently => {
                let mut q = page(3, 0);
                q.push(("sortBy", "playedRecently".into()));
                q
            }
            Self::Playtime => {
                let mut q = page(1, 0);
                q.push(("sortBy", "playtime".into()));
                q
            }
        }
    }

    /// Blocking: a worker.
    fn fetch(
        &self,
        api: &hydra_core::api::HydraApi,
        user_id: &str,
    ) -> Result<Value, hydra_core::api::ApiError> {
        hydra_core::profile::get_user_library(api, user_id, &self.query(), Options::default())
    }
}

/// Another user's library: the whole library at once when the stats gave
/// its size, else pages of 12 until the last one.
fn load_remote_library(target: String, generation: u64, known: Option<usize>) {
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "bp-profile-remote-library",
        move || -> (Vec<Value>, i64) {
            let list = |v: &Value| {
                v.get("library")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            let total_of = |v: &Value, fallback: usize| {
                v.get("totalCount")
                    .and_then(Value::as_f64)
                    .map_or(fallback as i64, |t| t as i64)
            };
            match known {
                Some(0) => (Vec::new(), 0),
                Some(count) => {
                    match (LibraryQuery::All { known_count: count }).fetch(&api, &target) {
                        Ok(v) => {
                            let games = list(&v);
                            let total = total_of(&v, games.len());
                            (games, total)
                        }
                        Err(_) => (Vec::new(), count as i64),
                    }
                }
                None => {
                    let mut games: Vec<Value> = Vec::new();
                    let mut total = 0;
                    loop {
                        let Ok(v) = (LibraryQuery::Page { skip: games.len() }).fetch(&api, &target)
                        else {
                            break;
                        };
                        let page = list(&v);
                        let count = page.len();
                        games.extend(page);
                        total = total_of(&v, games.len());
                        if count < 12 || games.len() as i64 >= total {
                            break;
                        }
                    }
                    let total = if total == 0 {
                        games.len() as i64
                    } else {
                        total
                    };
                    (games, total)
                }
            }
        },
        move |library, cx| {
            with_page(cx, |page| {
                if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                    data.remote_library = Some(library);
                    data.rows.take();
                }
            })
        },
    );
}

/// The recent achievements: the groups, on a worker, into the page's
/// data.
fn load_recent_achievements(user: String, own: bool, generation: u64) {
    let api = crate::app::api();
    let db = crate::app::db();
    let show_hidden = crate::services::prefs::flag(
        &crate::services::prefs::get(),
        "showHiddenAchievementsDescription",
    );
    crate::ui_thread::spawn(
        "bp-profile-achievements",
        move || recent_achievement_groups(&api, &db, &user, own, show_hidden),
        move |groups, cx| {
            with_page(cx, |page| {
                if let Some(data) = page.data.as_mut().filter(|d| d.generation == generation) {
                    data.achievement_groups = Some(groups);
                }
            })
        },
    );
}

/// One unlocked achievement of a group: (icon, name, description, unlock
/// time in ms).
type RecentAchievement = (String, String, String, i64);

/// A game's recent unlocks: the own profile's unlocks, another user's
/// through the comparison (the target's unlocks, newest first; a hidden
/// one the viewer hasn't unlocked has no description unless the
/// preference shows them). Reads only.
fn game_recent_achievements(
    api: &std::sync::Arc<hydra_core::api::HydraApi>,
    db: &std::sync::Arc<hydra_db::Db>,
    game: &Value,
    user: &str,
    own: bool,
    show_hidden: bool,
) -> Vec<RecentAchievement> {
    let shop = text(game, "shop").unwrap_or_default().to_string();
    let object_id = text(game, "objectId").unwrap_or_default().to_string();
    if own {
        return hydra_core::achievements::unlocked_achievements(api, db, &shop, &object_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.unlocked)
            .filter_map(|a| {
                let time = a.unlock_time?;
                Some((a.icon, a.display_name, a.description, time))
            })
            .collect();
    }
    // the first sync with the remote if needed, then the comparison (the
    // main window's achievements comparison does the same)
    crate::services::achievements::first_sync(&shop, &object_id);
    let Ok(compared) = hydra_core::achievement_compare::compared(
        api,
        db,
        hydra_core::achievement_store::memory(),
        &shop,
        &object_id,
        user,
    ) else {
        return Vec::new();
    };
    compared
        .rows
        .into_iter()
        // the target's unlocked ones with a numeric unlock time
        .filter(|row| row.target.unlocked && row.target.unlock_time != 0)
        .map(|row| {
            let owner_unlocked = row.owner.as_ref().is_some_and(|s| s.unlocked);
            let concealed = row.hidden && !owner_unlocked && !show_hidden;
            (
                row.icon,
                row.display_name,
                if concealed {
                    String::new()
                } else {
                    row.description
                },
                row.target.unlock_time,
            )
        })
        .collect()
}

/// The recent achievement groups: the 12 Steam / LaunchBox games with the
/// most achievements, each one's unlocks ([`game_recent_achievements`]),
/// the timeline newest first cut into runs of one game, the first run of
/// each game, two achievements each, two groups.
fn recent_achievement_groups(
    api: &std::sync::Arc<hydra_core::api::HydraApi>,
    db: &std::sync::Arc<hydra_db::Db>,
    user: &str,
    own: bool,
    show_hidden: bool,
) -> Vec<sections::AchievementGroup> {
    let Ok(response) = LibraryQuery::MostAchievements.fetch(api, user) else {
        return Vec::new();
    };
    let games: Vec<Value> = response
        .get("library")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|g| {
            g.get("unlockedAchievementCount")
                .and_then(Value::as_f64)
                .unwrap_or(0.)
                > 0.
        })
        .collect();
    // one worker per game, each settling on its own
    let per_game: Vec<(Value, Vec<RecentAchievement>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = games
            .iter()
            .map(|game| {
                scope.spawn(move || game_recent_achievements(api, db, game, user, own, show_hidden))
            })
            .collect();
        games
            .iter()
            .cloned()
            .zip(handles.into_iter().map(|h| h.join().unwrap_or_default()))
            .collect()
    });
    let key = |g: &Value| {
        format!(
            "{}:{}",
            text(g, "shop").unwrap_or_default(),
            text(g, "objectId").unwrap_or_default()
        )
    };
    // the timeline: (game index, achievement), newest first
    let mut timeline: Vec<(usize, &RecentAchievement, i64)> = per_game
        .iter()
        .enumerate()
        .flat_map(|(index, (_, list))| list.iter().map(move |a| (index, a, a.3)))
        .collect();
    timeline.sort_by(|a, b| b.2.cmp(&a.2));
    let mut blocks: Vec<(usize, Vec<(&RecentAchievement, i64)>)> = Vec::new();
    for (index, achievement, time) in timeline {
        match blocks.last_mut() {
            Some((last, items)) if key(&per_game[*last].0) == key(&per_game[index].0) => {
                items.push((achievement, time))
            }
            _ => blocks.push((index, vec![(achievement, time)])),
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut groups = Vec::new();
    for (index, items) in blocks {
        let game = &per_game[index].0;
        let game_key = key(game);
        if seen.contains(&game_key) {
            continue;
        }
        seen.push(game_key);
        let number = |k: &str| game.get(k).and_then(Value::as_f64).unwrap_or(0.) as i64;
        groups.push(sections::AchievementGroup {
            shop: text(game, "shop").unwrap_or_default().to_string(),
            object_id: text(game, "objectId").unwrap_or_default().to_string(),
            title: text(game, "title").unwrap_or_default().to_string(),
            // the game's icon
            icon: text(game, "customIconUrl")
                .or_else(|| text(game, "iconUrl"))
                .or_else(|| text(game, "coverImageUrl"))
                .map(str::to_string),
            unlocked: number("unlockedAchievementCount"),
            total: number("achievementCount"),
            new_count: items.len(),
            achievements: items
                .iter()
                .take(2)
                .map(|(a, time)| (a.0.clone(), a.1.clone(), a.2.clone(), *time))
                .collect(),
        });
        if groups.len() == 2 {
            break;
        }
    }
    groups
}

/// The empty hero background: a white radial glow (12% at 28% 22%, gone
/// at 30%) over a 135deg gradient from the secondary colour to the
/// background.
fn empty_hero(w: u32, h: u32) -> art::Art {
    art::art(&format!("bp-profile-hero-empty:{w}x{h}"), move |_| {
        // the secondary #141414, the background #080808
        let stops = [
            (Premul::rgba(20, 20, 20, 1.), 0.),
            (Premul::rgba(8, 8, 8, 1.), 1.),
        ];
        let mut out = art::linear_gradient_image(w, h, 135., &stops, &[None]);
        let (cx, cy) = (w as f32 * 0.28, h as f32 * 0.22);
        // the farthest corner's distance is the ray's length
        let far = [
            (0., 0.),
            (w as f32, 0.),
            (0., h as f32),
            (w as f32, h as f32),
        ]
        .iter()
        .map(|(x, y)| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt())
        .fold(0f32, f32::max);
        let stop = far * 0.3;
        for (x, y, px) in out.enumerate_pixels_mut() {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let a = 0.12 * (1. - d / stop).max(0.);
            if a <= 0. {
                continue;
            }
            for c in 0..3 {
                px.0[c] = (px.0[c] as f32 * (1. - a) + 255. * a).round() as u8;
            }
        }
        Some(Made::from(out))
    })
}

/// The hero's overlay: a 180deg gradient, transparent to 60%, its midpoint
/// at 78%, the background at 100%.
fn hero_overlay(device_h: u32) -> art::Art {
    art::art(&format!("bp-profile-hero-overlay:{device_h}"), move |_| {
        let stops = [
            (Premul::rgba(0, 0, 0, 0.), 0.),
            (Premul::rgba(0, 0, 0, 0.), 0.6),
            (Premul::rgba(8, 8, 8, 1.), 1.),
        ];
        Some(Made::from(art::linear_gradient_image(
            1,
            device_h,
            180.,
            &stops,
            &[None, Some(0.78)],
        )))
    })
}

/// The user's avatar at 128px: cover, 8px corners, a 2px light border and
/// a `0 16px 48px` shadow of the background at 80%.
fn avatar(url: Option<&str>, window: &mut Window) -> AnyElement {
    let scale = window.scale_factor();
    let inner = 124.;
    let w = (inner * scale).round() as u32;
    let playing = url
        .filter(|url| crate::images::is_animated_candidate(url))
        .and_then(|url| {
            match art::animated(
                &format!("bp-profile-avatar-anim:{w}:{url}"),
                url,
                move |f| crate::anim_image::fill(f, w, w),
            ) {
                art::Animated::Playing(picture, _) => Some(picture),
                _ => None,
            }
        });
    let picture = url.map(|url| {
        art::picture(&format!("bp-profile-avatar:{w}:{url}"), url, move |image| {
            Made::from(art::cover_fill(&image, w, w))
        })
    });
    let image = picture.as_ref().and_then(art::Art::image);
    let has_image = playing.is_some() || image.is_some();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(128.))
        .rounded(px(theme::spacing(2.)))
        .border_2()
        .border_color(theme::white(0.18))
        .overflow_hidden()
        .when(!has_image, |d| d.bg(theme::secondary()))
        .shadow(vec![crate::big_picture::components::css_shadow(
            0.,
            16.,
            48.,
            theme::with_alpha(theme::background(), 0.8),
        )])
        .child(match (playing, image) {
            (Some(picture), _) => img(picture)
                .size(px(inner))
                .rounded(px(theme::spacing(2.) - 2.))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
            (None, Some(image)) => img(ImageSource::Render(image))
                .size(px(inner))
                .rounded(px(theme::spacing(2.) - 2.))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
            (None, None) => icon("user", 88., theme::text_secondary()).into_any_element(),
        })
        .into_any_element()
}

/// The favorite game: the library game played the longest, with its
/// picture and playtime.
#[derive(Clone)]
struct Favorite {
    title: String,
    image: Option<String>,
    seconds: f64,
}

/// Another user's favorite (a game of their library): its picture and its
/// playtime (seconds, else milliseconds).
fn remote_favorite(game: &Value) -> Favorite {
    let text = |k: &str| game.get(k).and_then(Value::as_str);
    Favorite {
        title: text("title").unwrap_or_default().to_string(),
        image: [
            "customIconUrl",
            "iconUrl",
            "coverImageUrl",
            "libraryImageUrl",
            "customLogoImageUrl",
            "logoImageUrl",
        ]
        .iter()
        .find_map(|k| text(k).filter(|s| !s.is_empty()).map(str::to_string)),
        seconds: game["playTimeInSeconds"]
            .as_f64()
            .or_else(|| game["playTimeInMilliseconds"].as_f64().map(|ms| ms / 1000.))
            .unwrap_or(0.),
    }
}

fn favorite_game(games: &[LibraryGame]) -> Option<Favorite> {
    games
        .iter()
        .filter(|g| g.displayed_play_time() > 0.)
        .max_by(|a, b| a.displayed_play_time().total_cmp(&b.displayed_play_time()))
        .map(|g| Favorite {
            title: g.title().to_string(),
            image: [
                "customIconUrl",
                "iconUrl",
                "coverImageUrl",
                "libraryImageUrl",
                "customLogoImageUrl",
                "logoImageUrl",
            ]
            .iter()
            .find_map(|k| g.str(k).filter(|s| !s.is_empty()).map(str::to_string)),
            seconds: g.displayed_play_time() / 1000.,
        })
}

/// Layout keeps 1/64px and a picture is filtered at its fractional box;
/// the sections above the activity and the library rows end at fractions
/// (213.75px screenshot frames, 144.19px activity pictures, 26.39px
/// headings). The fractional page offsets of those pictures, so they are
/// sampled at their fractional place.
struct ChromiumOffsets {
    /// The fraction of each Recent Activity picture's top.
    activity_media: Vec<f32>,
    /// The fraction of the library row's cards' top.
    library_card: f32,
}

impl ChromiumOffsets {
    fn new(
        screenshots: Option<(bool, usize, f32)>,
        activity_rows: usize,
        souvenirs_empty: bool,
    ) -> Self {
        let lu = |v: f64| (v * 64.).floor() / 64.;
        let heading = lu(24. * 1.1);
        // the hero, the sections' padding, the stats, the souvenirs
        let mut y = 540. + 128. + 192. + 64.;
        if souvenirs_empty {
            y += 31. + 12. + 112. + 64.;
        }
        // (controls shown, cards, card width)
        if let Some((controls, cards, width)) = screenshots {
            let header = if controls { 44. } else { 31. };
            let body = if cards > 0 {
                16. + lu(width as f64 * 9. / 16.) + 6. + 18.
            } else {
                112.
            };
            y += header + 12. + body + 64.;
        }
        let row = lu(280. * 103. / 200.) + 2.;
        let activity_media = (0..activity_rows)
            .map(|i| (y + heading + 20. + i as f64 * (row + 16.) + 1.).fract() as f32)
            .collect();
        y += heading
            + 20.
            + if activity_rows == 0 {
                82.
            } else {
                activity_rows as f64 * row + (activity_rows - 1) as f64 * 16.
            }
            + 64.;
        let library_card = (y + heading + 12. + 5.).fract() as f32;
        ChromiumOffsets {
            activity_media,
            library_card,
        }
    }
}

struct LibraryRows {
    own: bool,
    subscribed: bool,
    generation: u64,
    library: Vec<Presentation>,
    carousel: Rc<Vec<Presentation>>,
    carousel_ids: Rc<Vec<String>>,
    recent: Vec<Presentation>,
    favorite: Option<Favorite>,
}

fn library_rows(data: &Data, own: bool, subscribed: bool) -> Rc<LibraryRows> {
    crate::big_picture::library::with_store(|store| {
        let generation = store.generation();
        let mut rows = data.rows.borrow_mut();
        if let Some(rows) = rows.as_ref()
            && (rows.own, rows.subscribed, rows.generation) == (own, subscribed, generation)
        {
            return rows.clone();
        }
        let library: Vec<Presentation> = if own {
            hydra_core::library::group_library_games(&store.library(), &[])
        } else {
            data.remote_library
                .as_ref()
                .map(|(games, _)| games.iter().filter_map(remote_presentation).collect())
                .unwrap_or_default()
        };
        let carousel: Vec<Presentation> = library
            .iter()
            .map(|row| carousel_presentation(row, subscribed))
            .collect();
        let carousel_ids = carousel
            .iter()
            .map(|row| sections::library_item_id(row.game.shop(), row.game.object_id()))
            .collect();
        let recent = recent_rows(&library);
        let favorite = own
            .then(|| favorite_game(store.download_library()))
            .flatten();
        rows.insert(Rc::new(LibraryRows {
            own,
            subscribed,
            generation,
            library,
            carousel: Rc::new(carousel),
            carousel_ids: Rc::new(carousel_ids),
            recent,
            favorite,
        }))
        .clone()
    })
}

/// A game of another user's library as a one-member row (its
/// `playTimeInSeconds` as the milliseconds the cards read).
fn remote_presentation(game: &Value) -> Option<Presentation> {
    let mut map = game.as_object()?.clone();
    if let Some(seconds) = map.get("playTimeInSeconds").and_then(Value::as_f64) {
        map.entry("playTimeInMilliseconds")
            .or_insert(Value::from(seconds * 1000.));
    }
    let game = LibraryGame(map.into());
    let (shop, object_id) = game.catalogue_identity();
    Some(Presentation {
        members: vec![game.clone()],
        game,
        operational: 0,
        catalogue_shop: shop,
        catalogue_object_id: object_id,
    })
}

const RECENT_GAMES: usize = 3;

fn recent_rows(rows: &[Presentation]) -> Vec<Presentation> {
    let mut played: Vec<(&Presentation, i64)> = rows
        .iter()
        .filter_map(|row| {
            let at = row.game.str("lastTimePlayed")?;
            let at = chrono::DateTime::parse_from_rfc3339(at).ok()?;
            Some((row, at.timestamp_millis()))
        })
        .collect();
    played.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    played
        .into_iter()
        .take(RECENT_GAMES)
        .map(|(row, _)| row.clone())
        .collect()
}

/// The three games played last as Recent Activity rows (a readable
/// `lastTimePlayed`), newest first, with the activity hero picture, the
/// last-played label and the playtime.
fn recent_games(rows: &[Presentation], prefer_custom: bool) -> Vec<sections::Activity> {
    use hydra_bp_data::helpers::date::{DateInput, format_relative_date};
    let language = crate::app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let fallback = tr("big_picture.recently_played_fallback").to_string();
    rows.iter()
        .map(|row| {
            let game = &row.game;
            let selected: Vec<&str> = if prefer_custom {
                Vec::new()
            } else {
                game.get("selectedArtworkTypes")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default()
            };
            let sources = [
                prefer_custom
                    .then(|| game.str("customLibraryHeroImageUrl"))
                    .flatten(),
                prefer_custom
                    .then(|| game.str("customHeroImageUrl"))
                    .flatten(),
                (!selected.contains(&"hero"))
                    .then(|| game.str("libraryHeroImageUrl"))
                    .flatten(),
                game.str("libraryImageUrl"),
                (!selected.contains(&"grid"))
                    .then(|| game.str("coverImageUrl"))
                    .flatten(),
                (!selected.contains(&"icon"))
                    .then(|| game.str("iconUrl"))
                    .flatten(),
            ];
            let image = sources
                .into_iter()
                .map(hydra_bp_data::helpers::image::resolve_image_source)
                .find(|s| !s.is_empty());
            let period = format_relative_date(
                game.str("lastTimePlayed").map(DateInput::Text),
                Some(&language),
                Some(&fallback),
                now,
            );
            // the activity's playtime in milliseconds
            let ms = game
                .number("playTimeInMilliseconds")
                .or_else(|| game.number("playTimeInSeconds").map(|s| s * 1000.))
                .unwrap_or(0.);
            sections::Activity {
                shop: game.shop().to_string(),
                object_id: game.object_id().to_string(),
                title: game.title().to_string(),
                image,
                last_played: tr_with(
                    "game_details.last_time_played",
                    &[("period", period.into())],
                )
                .to_string(),
                playtime: tr_with(
                    "game_details.play_time",
                    &[("amount", play_time_amount(&language, ms / 1000.).into())],
                )
                .to_string(),
            }
        })
        .collect()
}

/// A play time amount for `seconds`.
fn play_time_amount(language: &str, seconds: f64) -> String {
    let label = hydra_bp_data::format::play_time_label(language, seconds);
    let count: hydra_i18n::Arg = match label.formatted_count {
        Some(text) => text.into(),
        None => label.count.into(),
    };
    crate::app::tr_count(
        &format!("big_picture.{}", label.key),
        label.count,
        &[("count", count)],
    )
    .to_string()
}

/// A library row as a profile carousel game: with Hydra Cloud the custom
/// cover (library, then cover) leads; without it the selected artwork is
/// stripped, the custom pictures and the achievement counts are left out.
fn carousel_presentation(row: &Presentation, subscribed: bool) -> Presentation {
    let fields = &row.game.0;
    let text = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    let cell = |value: Value| Arc::new(Cell::from(value));
    let mut edit = fields.edit();
    if subscribed {
        let custom = text("customLibraryImageUrl").or_else(|| text("customCoverImageUrl"));
        if let Some(custom) = custom {
            edit.set("coverImageUrl", cell(custom.into()));
        }
        edit.set("customCoverImageUrl", cell(custom.into()));
    } else {
        let selected: Vec<&str> = fields
            .get("selectedArtworkTypes")
            .and_then(Value::as_array)
            .map(|types| types.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !selected.is_empty() {
            if selected.contains(&"grid") {
                // the default cover: Steam's own library capsule
                let (shop, object_id) = row.game.catalogue_identity();
                let cover = (shop == "steam").then(|| {
                    format!(
                        "https://shared.steamstatic.com/store_item_assets/steam/apps/{object_id}/library_600x900_2x.jpg"
                    )
                });
                edit.set("coverImageUrl", cell(cover.into()));
            }
            for (kind, key) in [
                ("hero", "libraryHeroImageUrl"),
                ("logo", "logoImageUrl"),
                ("icon", "iconUrl"),
            ] {
                if selected.contains(&kind) {
                    edit.set(key, cell(Value::Null));
                }
            }
            edit.set_opt("selectedArtworkTypes", None);
        }
        for key in [
            "customCoverImageUrl",
            "customIconUrl",
            "customHeroImageUrl",
            "customLogoImageUrl",
            "achievementCount",
            "unlockedAchievementCount",
        ] {
            edit.set(key, cell(Value::Null));
        }
    }
    Presentation {
        game: LibraryGame(edit.finish()),
        ..row.clone()
    }
}

/// A stat's label.
fn stat_label(label: &str) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w_0()
        .p(px(12.))
        .bg(theme::secondary())
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(exact(label))
}

/// A stat's value: the icon and the 32px value.
fn stat_value(icon_el: AnyElement, value: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .min_w_0()
        .text_size(px(32.))
        .line_height(theme::normal_line_height(32.))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .child(icon_el)
        .child(value)
}

fn stat_icon(name: &'static str) -> AnyElement {
    div()
        .flex_none()
        .opacity(0.9)
        .child(icon(name, 36., theme::text_secondary()))
        .into_any_element()
}

/// A stat card (rows: at least 136px, then auto; 192 tall) with its
/// corners: (top-left, top-right, bottom-right, bottom-left).
fn stat_card(
    main: gpui::Div,
    label: &str,
    width: f32,
    corners: (f32, f32, f32, f32),
) -> AnyElement {
    let (tl, tr_, br, bl) = corners;
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(4.))
        .w(px(width))
        .h(px(192.))
        .overflow_hidden()
        .rounded_tl(px(tl))
        .rounded_tr(px(tr_))
        .rounded_br(px(br))
        .rounded_bl(px(bl))
        .child(
            main.flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .p(px(24.))
                .bg(theme::secondary()),
        )
        .child(stat_label(label))
        .into_any_element()
}

/// The stats.
fn stats_section(
    stats: Option<&Value>,
    favorite: Option<&Favorite>,
    window: &mut Window,
) -> AnyElement {
    let number = |path: &[&str]| -> Option<f64> {
        let mut v = stats?;
        for key in path {
            v = v.get(*key)?;
        }
        v.as_f64()
    };
    let total = number(&["totalPlayTimeInSeconds", "value"]);
    let library_count = number(&["libraryCount"]);
    let average = match (total, library_count) {
        (Some(total), Some(count)) if count > 0. => hours(Some(total / count)),
        _ => "--".into(),
    };
    // the stats grid: columns 1.9 : 2 : 2 : 2, 16px gaps, 64px sides
    let viewport_w = f32::from(window.viewport_size().width);
    let page_w = (viewport_w - 88. - 128.).max(1.);
    // up to 1360px wide: three columns, the hours card, the pairs and the
    // favorite game each two columns wide (one per row)
    let narrow = viewport_w <= 1360.;
    let (first_w, col_w) = if narrow {
        let span = (page_w - 32.) / 3. * 2. + 16.;
        (span, span)
    } else {
        let unit = (page_w - 48.) / 7.9;
        (unit * 1.9, unit * 2.)
    };
    let half = (col_w - 4.) / 2.;

    // the hours card: the value and the weekly bars, space-between
    let bars = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .w(px(240.))
        .min_w_0()
        .flex_shrink(1.)
        .child(
            div()
                .flex()
                .gap(px(12.))
                .h(px(69.))
                .children(WEEKLY.iter().map(|(_, height, opacity)| {
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(12.))
                        .items_end()
                        .h_full()
                        .rounded(px(3.))
                        .bg(theme::secondary_hover())
                        .overflow_hidden()
                        .opacity(*opacity)
                        .child(
                            div()
                                .w_full()
                                .h(gpui::relative((height * 100.).round() / 100.))
                                .rounded(px(3.))
                                .bg(theme::text()),
                        )
                })),
        )
        .child(
            div()
                .flex()
                .gap(px(12.))
                .text_color(theme::text_secondary())
                .text_size(px(16.))
                .line_height(theme::normal_line_height(16.))
                .font_weight(FontWeight::BOLD)
                .children(WEEKLY.iter().map(|(label, _, _)| {
                    div()
                        .flex_1()
                        .min_w(px(12.))
                        .flex()
                        .justify_center()
                        .child(*label)
                })),
        );
    let hours_card = stat_card(
        div()
            .justify_between()
            .gap(px(32.))
            .child(stat_value(stat_icon("clock"), hours(total)))
            .child(bars),
        "Hours Played",
        first_w,
        (12., 12., 12., 12.),
    );
    let pair = |left: (AnyElement, String, &str), right: (AnyElement, String, &str)| {
        div()
            .flex()
            .flex_none()
            .gap(px(4.))
            .w(px(col_w))
            .child(stat_card(
                div().justify_center().child(stat_value(left.0, left.1)),
                left.2,
                half,
                (12., 0., 0., 12.),
            ))
            .child(stat_card(
                div().justify_center().child(stat_value(right.0, right.1)),
                right.2,
                half,
                (0., 12., 12., 0.),
            ))
            .into_any_element()
    };
    let games = pair(
        (
            stat_icon("game-controller"),
            compact_number(library_count),
            "Games Played",
        ),
        (stat_icon("clock"), average, "Avg. Playtime"),
    );
    let hydra_icon = div()
        .flex_none()
        .size(px(36.))
        .opacity(0.6)
        .child(
            svg()
                .path(crate::assets::icon("bp-hydra-icon"))
                .size(px(36.))
                .text_color(gpui::white()),
        )
        .into_any_element();
    let achievements = pair(
        (
            stat_icon("trophy"),
            compact_number(number(&["unlockedAchievementSum"])),
            "Achievements",
        ),
        (
            hydra_icon,
            compact_number(number(&["achievementsPointsEarnedSum", "value"])),
            "Earned Points",
        ),
    );

    // the favorite game: the picture (192px) and its panel
    let scale = window.scale_factor();
    let frame_w = ((192. - 16.) * scale).round() as u32;
    let picture = favorite.and_then(|f| f.image.clone()).map(|url| {
        art::picture(
            &format!("bp-profile-favorite:{frame_w}:{url}"),
            &url,
            move |image| Made::from(art::contain_fit(&image, frame_w, frame_w)),
        )
    });
    let media = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(192.))
        .p(px(8.))
        .overflow_hidden()
        .bg(theme::secondary())
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .overflow_hidden()
                .rounded_tl(px(12.))
                .rounded_bl(px(12.))
                .child(match picture.as_ref().and_then(art::Art::ready) {
                    Some((image, (w, h))) => img(ImageSource::Render(image))
                        .w(px(w as f32 / scale))
                        .h(px(h as f32 / scale))
                        // the frame's corners only reach a picture that fills it
                        .when(w == frame_w && h == frame_w, |d| {
                            d.rounded_tl(px(12.)).rounded_bl(px(12.))
                        })
                        .into_any_element(),
                    None if favorite.is_none() => {
                        icon("sparkle", 42., theme::text_secondary()).into_any_element()
                    }
                    None => div().into_any_element(),
                }),
        );
    let (title, played) = match favorite {
        Some(f) => (
            f.title.clone(),
            tr_with(
                "game_details.play_time",
                &[("amount", hours(Some(f.seconds)).into())],
            )
            .to_string(),
        ),
        None => ("--".into(), "--".into()),
    };
    let favorite_card = div()
        .flex()
        .flex_none()
        .gap(px(4.))
        .w(px(col_w))
        .h(px(192.))
        .rounded(px(12.))
        .overflow_hidden()
        .child(media)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .items_center()
                        .justify_center()
                        .gap(px(12.))
                        .p(px(16.))
                        .bg(theme::secondary())
                        .text_center()
                        .child(
                            div()
                                .max_w_full()
                                .line_clamp(2)
                                .text_size(px(16.))
                                .line_height(theme::normal_line_height(16.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .max_w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(theme::text_secondary())
                                .text_size(px(14.))
                                .line_height(theme::normal_line_height(14.))
                                .child(played),
                        ),
                )
                .child(stat_label("Favorite Game")),
        )
        .into_any_element();
    div()
        .px(px(64.))
        .child(
            div()
                .flex()
                .when(narrow, |d| d.flex_col())
                .gap(px(16.))
                .w_full()
                .min_w_0()
                .child(hours_card)
                .child(games)
                .child(favorite_card)
                .child(achievements),
        )
        .into_any_element()
}
