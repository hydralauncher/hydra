//! The profile's sections under the stats: the souvenirs (the header, the
//! empty state), the screenshots (header, count, the game filter and sort
//! selects, the shared row), recent activity, the library (the shell's
//! focus carousel in the library card mode), the achievements and the
//! friends.

use std::rc::Rc;

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, Styled, Window, div, img, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::Presentation;
use hydra_core::screenshots::feed::{GameFilterItem, Screenshot};
use serde_json::Value;

use super::super::library::art::{self, Made};
use super::super::library::cards::{self, CardGeom};
use super::super::screenshots;
use crate::app::{tr, tr_with};
use crate::big_picture::components::button::{Button, Size as ButtonSize, Variant};
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::components::focus_carousel::{
    CardVariant, CarouselItem, CarouselItems, CarouselOptions, FocusCarousel, ManyItems,
};
use crate::big_picture::components::vertical_game_card::{Cover, VerticalGameCard};
use crate::big_picture::components::{exact, icon, outline};
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;

pub const SCREENSHOTS_REGION_ID: &str = "profile-screenshots";
pub const SCREENSHOTS_CONTROLS_REGION_ID: &str = "profile-screenshots-controls";
pub const SCREENSHOTS_FILTER_ID: &str = "profile-screenshots-filter";
pub const SCREENSHOTS_SORT_ID: &str = "profile-screenshots-sort";
pub const RECENT_ACTIVITY_REGION_ID: &str = "profile-recent-activity";
pub const LIBRARY_CAROUSEL_REGION_ID: &str = "profile-library-carousel";
pub const SOCIAL_REGION_ID: &str = "profile-social";
pub const ACHIEVEMENTS_REGION_ID: &str = "profile-achievements";
pub const FRIENDS_REGION_ID: &str = "profile-friends";
pub const FRIENDS_VIEW_ALL_ID: &str = "profile-friends-view-all";

/// The focus id of a screenshot card.
pub fn screenshot_item_id(id: &str) -> String {
    format!("profile-screenshot-{id}")
}

/// The focus id of a game in Recent Activity.
pub fn activity_item_id(shop: &str, object_id: &str) -> String {
    format!("profile-activity-{shop}-{object_id}")
}

/// The focus id of a game in Recent Achievements.
pub fn achievement_item_id(shop: &str, object_id: &str) -> String {
    format!("profile-achievement-{shop}-{object_id}")
}

/// The focus id of a friend row.
pub fn friend_item_id(id: &str) -> String {
    format!("profile-friend-{id}")
}

/// The focus id of a game in the library row.
pub fn library_item_id(shop: &str, object_id: &str) -> String {
    format!("profile-library-game-{shop}-{object_id}")
}

/// The item with this id, or a block when there is none.
pub fn target(id: Option<&str>) -> FocusOverrideTarget {
    match id {
        Some(id) => FocusOverrideTarget::item(id.to_string()),
        None => FocusOverrideTarget::Block,
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A section's heading: 24px bold, line height 1.1.
fn heading(label: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_color(theme::text())
        .text_size(px(24.))
        .line_height(px(26.4))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .child(label.into())
}

/// The souvenirs and screenshots titles: 24px, 600.
fn title_600(label: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_color(theme::text())
        .text_size(px(24.))
        .line_height(theme::normal_line_height(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(label.into())
}

/// The souvenirs and screenshots count.
fn count_pill(count: i64) -> gpui::Div {
    div()
        .flex_none()
        .px(px(theme::spacing(1.5)))
        .py(px(theme::spacing(0.5)))
        .rounded(px(6.))
        .bg(theme::secondary())
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(count.to_string())
}

/// The souvenirs and screenshots empty state.
fn empty_box(glyph: &str, title: SharedString, description: Option<SharedString>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(theme::spacing(3.)))
        .min_h(px(112.))
        .p(px(theme::spacing(4.)))
        .border_1()
        .border_color(theme::secondary_border())
        .rounded(px(theme::spacing(2.)))
        .bg(theme::surface())
        .text_color(theme::text_secondary())
        .child(icon(glyph, 36., theme::text_secondary()))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_color(theme::text())
                        .text_size(px(18.))
                        .line_height(theme::normal_line_height(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .children(description.map(|d| {
                    div()
                        .mt(px(theme::SPACING_UNIT))
                        .text_color(theme::text_secondary())
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .child(d)
                })),
        )
        .into_any_element()
}

/// What the souvenirs section shows.
pub struct Souvenirs {
    pub total: i64,
    pub loading: bool,
    pub hidden: bool,
    pub own: bool,
    pub subscribed: bool,
    /// The loaded souvenirs (`souvenir_cards::row` when there are any).
    pub items: Rc<Vec<Value>>,
    /// The cards' up target (the sync action, else the section's up).
    pub card_up: Option<String>,
    pub scroll: gpui::ScrollHandle,
}

/// The focus ids of the souvenir sync's Retry and Clean up.
pub const SOUVENIR_SYNC_RETRY_ID: &str = "profile-souvenir-sync-retry";
pub const SOUVENIR_SYNC_CLEANUP_ID: &str = "profile-souvenir-sync-cleanup";

/// The souvenir sync action to focus: Retry while something is pending,
/// else Clean up.
pub fn souvenir_sync_action_id(status: &hydra_core::souvenir_sync::SyncStatus) -> &'static str {
    if status.pending > 0 {
        SOUVENIR_SYNC_RETRY_ID
    } else {
        SOUVENIR_SYNC_CLEANUP_ID
    }
}

/// The souvenir sync status (the own profile with Hydra Cloud and
/// something pending or failed in the upload queue): the warning, the
/// title and message, Retry (while something is pending; loading while it
/// runs) and Clean up, through the main app's queue service
/// (`souvenir_sync`). Never pressed in tests (Retry runs the uploads, which
/// test mode skips; Clean up's confirm deletes records).
fn souvenir_sync_status(
    up: Option<&str>,
    down: Option<&str>,
    window: &mut Window,
) -> Option<AnyElement> {
    let state = crate::souvenir_sync::bp_state();
    if state.status.total() == 0 {
        return None;
    }
    let message = hydra_core::souvenir_sync::message(&state.status);
    let text: SharedString = match message.count {
        Some(count) => crate::app::i18n()
            .t_count(&format!("settings.{}", message.key), count as f64, &[])
            .into(),
        None => tr(&format!("settings.{}", message.key)),
    };
    let mut overrides = FocusOverrides::new();
    if let Some(up) = up {
        overrides = overrides.with(FocusDirection::Up, FocusOverrideTarget::item(up));
    }
    if let Some(down) = down {
        overrides = overrides.with(FocusDirection::Down, FocusOverrideTarget::item(down));
    }
    let actions = Group::horizontal("profile-souvenir-sync-actions")
        .generated()
        .scope(|| {
            let retry = (state.status.pending > 0).then(|| {
                Button::new(SOUVENIR_SYNC_RETRY_ID, tr("settings.retry_souvenir_sync"))
                    .variant(Variant::Secondary)
                    .icon("arrows-clockwise", 18.)
                    .loading(state.retrying)
                    .disabled(state.loading_details)
                    .navigation_overrides(overrides.clone())
                    .on_click(Handler::new(|_, cx| crate::souvenir_sync::bp_retry(cx)))
                    .render(window)
            });
            let cleanup = Button::new(
                SOUVENIR_SYNC_CLEANUP_ID,
                tr("settings.clean_up_souvenir_sync"),
            )
            .variant(Variant::Secondary)
            .icon("trash", 18.)
            .disabled(state.retrying || state.loading_details)
            .navigation_overrides(overrides.clone())
            .on_click(Handler::new(|_, cx| {
                crate::souvenir_sync::bp_open_cleanup(cx)
            }))
            .render(window);
            div()
                .relative()
                .flex()
                .flex_none()
                .gap(px(theme::spacing(2.)))
                .child(nav::elements::region_probe("profile-souvenir-sync-actions"))
                .children(retry)
                .child(cleanup)
        });
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .p(px(theme::spacing(3.)))
            .border_1()
            .border_color(theme::secondary_border())
            .rounded(px(theme::spacing(2.)))
            .bg(theme::surface())
            .child(icon("warning-circle", 24., theme::text_secondary()))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(px(theme::SPACING_UNIT))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(tr(&format!("settings.{}", message.title_key))),
                    )
                    .child(
                        div()
                            .text_color(theme::text_secondary())
                            .text_size(px(14.))
                            .child(text),
                    ),
            )
            .child(actions)
            .into_any_element(),
    )
}

thread_local! {
    /// The cleanup modal's motion (it follows the service's open state).
    static CLEANUP_MOTION: std::cell::RefCell<crate::big_picture::components::modal::ModalMotion> =
        std::cell::RefCell::new(Default::default());
}

/// The souvenir sync cleanup modal (760px, at most the window less 64px):
/// the warning, the records' previews (the main app's rows,
/// `souvenir_sync::bp_rows`) in a list of 400px / 45% of the window height
/// at most, Cancel (focused first) and the danger Delete (loading while it
/// runs; B and the backdrop do nothing then).
pub fn souvenir_cleanup_modal(window: &mut Window) -> Option<AnyElement> {
    use crate::big_picture::components::modal::{Modal, ModalStyle};
    let state = crate::souvenir_sync::bp_state();
    let now = std::time::Instant::now();
    CLEANUP_MOTION.with(|m| {
        let mut m = m.borrow_mut();
        if m.visible() != state.cleanup_open {
            m.set_visible(state.cleanup_open, now);
        }
    });
    let viewport_w = f32::from(window.viewport_size().width);
    let viewport_h = f32::from(window.viewport_size().height);
    let cleaning = state.cleaning;
    let count = state.items;
    let keys = crate::souvenir_sync::bp_row_keys();
    let modal = Modal {
        layer_id: "souvenir-sync-cleanup-modal-layer".into(),
        title: tr("settings.souvenir_sync_cleanup_title"),
        description: None,
        initial_focus_id: Some("souvenir-sync-cleanup-cancel".into()),
        on_close: Handler::new(|_, _| crate::souvenir_sync::bp_close_cleanup()),
        close_on_backdrop: !cleaning,
        close_on_b: !cleaning,
        busy: cleaning,
        style: ModalStyle {
            width: 760f32.min(viewport_w - theme::spacing(16.)),
            ..ModalStyle::default()
        },
        cover_image: None,
    };
    let body = move |window: &mut Window| {
        Group::vertical("souvenir-sync-cleanup-modal").scope(|| {
            let rows: Vec<AnyElement> = Group::vertical("souvenir-sync-cleanup-list")
                .auto_scroll_mode(hydra_bp_nav::FocusAutoScrollMode::Item)
                .scope(|| {
                    crate::souvenir_sync::bp_rows()
                        .into_iter()
                        .zip(keys)
                        .map(|(row, key)| {
                            let id = format!("souvenir-sync-cleanup-item-{key}");
                            let lit = nav::is_focus_visible(&id);
                            // the main window's row brings its own box
                            // (border, surface, padding): not drawn twice
                            let body = div()
                                .id(SharedString::from(id.clone()))
                                .relative()
                                .flex()
                                .flex_none()
                                .flex_col()
                                .child(row)
                                // focused: a 2px primary outline, 2px inside
                                .when(lit, |d| {
                                    d.child(outline(2., -2., theme::spacing(1.5), theme::primary()))
                                });
                            FocusItem::new(id).wrap(body).into_any_element()
                        })
                        .collect()
                });
            let actions = Group::horizontal("souvenir-sync-cleanup-actions").scope(|| {
                div()
                    .relative()
                    .flex()
                    .self_end()
                    .gap(px(theme::spacing(2.)))
                    .child(nav::elements::region_probe("souvenir-sync-cleanup-actions"))
                    .child(
                        Button::new(
                            "souvenir-sync-cleanup-cancel",
                            tr("settings.souvenir_sync_cleanup_cancel"),
                        )
                        .variant(Variant::Secondary)
                        .disabled(cleaning)
                        .on_click(Handler::new(|_, _| {
                            crate::souvenir_sync::bp_close_cleanup()
                        }))
                        .render(window),
                    )
                    .child(
                        Button::new(
                            "souvenir-sync-cleanup-confirm",
                            tr("settings.souvenir_sync_cleanup_confirm"),
                        )
                        .variant(Variant::Danger)
                        .icon("trash", 18.)
                        .loading(cleaning)
                        .on_click(Handler::new(|_, cx| {
                            crate::souvenir_sync::bp_confirm_cleanup(cx)
                        }))
                        .render(window),
                    )
            });
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(3.)))
                .child(nav::elements::region_probe("souvenir-sync-cleanup-modal"))
                .child(
                    div()
                        .text_color(theme::text_secondary())
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(crate::app::i18n().t_count(
                            "settings.souvenir_sync_cleanup_warning",
                            count as f64,
                            &[],
                        )),
                )
                .child(
                    div()
                        .id("souvenir-sync-cleanup-list")
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(2.)))
                        .max_h(px(400f32.min(viewport_h * 0.45)))
                        .overflow_y_scroll()
                        .child(nav::elements::region_probe("souvenir-sync-cleanup-list"))
                        .children(rows),
                )
                .child(actions)
                .into_any_element()
        })
    };
    CLEANUP_MOTION.with(|m| modal.render(&m.borrow(), window, body))
}

/// The souvenirs section: the header, the sync status
/// (`souvenir_sync_status`), then the cards row (`souvenir_cards::row`) or
/// the empty state.
pub fn souvenirs(
    s: &Souvenirs,
    up: Option<&str>,
    down: Option<&str>,
    window: &mut Window,
) -> AnyElement {
    let sync = (s.own && s.subscribed)
        .then(|| souvenir_sync_status(up, down, window))
        .flatten();
    let (title, description) = if s.loading {
        (tr("user_profile.loading_souvenirs"), None)
    } else if s.hidden {
        (tr("user_profile.locked_souvenirs"), None)
    } else if s.own && !s.subscribed {
        (
            tr("user_profile.souvenirs_cloud_title"),
            Some(tr("user_profile.souvenirs_cloud_description")),
        )
    } else if s.own {
        (
            tr("user_profile.no_souvenirs"),
            Some(tr("user_profile.no_souvenirs_description")),
        )
    } else {
        (
            tr("user_profile.no_user_souvenirs"),
            Some(tr("user_profile.no_user_souvenirs_description")),
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(3.)))
        .min_w_0()
        .px(px(theme::spacing(16.)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .child(title_600(tr("user_profile.souvenirs")))
                .when(s.total > 0, |d| d.child(count_pill(s.total))),
        )
        .children(sync)
        .child(if s.items.is_empty() || s.loading || s.hidden {
            empty_box("prohibit", title, description)
        } else {
            super::souvenir_cards::row(&s.items, s.card_up.as_deref(), down, &s.scroll, window)
        })
        .into_any_element()
}

/// The Screenshots section's state.
pub struct ScreenshotsSection<'a> {
    pub items: &'a [Screenshot],
    pub games: &'a [GameFilterItem],
    pub total: Option<i64>,
    pub loading: bool,
    pub failed: bool,
    pub hidden_reason: Option<&'a str>,
    pub filter: &'a str,
    pub sort: &'a str,
    pub own: bool,
    pub up: Option<String>,
    pub down: Option<String>,
    pub on_filter: Rc<dyn Fn(&str, &mut Window, &mut gpui::App)>,
    pub on_sort: Rc<dyn Fn(&str, &mut Window, &mut gpui::App)>,
    pub on_open: Rc<dyn Fn(&Screenshot) -> Handler>,
    /// More pages to load, one loading, the last one failed.
    pub has_more: bool,
    pub loading_more: bool,
    pub load_more_failed: bool,
    /// The row's own scroller (kept by the page).
    pub row_scroll: gpui::ScrollHandle,
    /// Loads the next page; retries a failed page; retries a failed first
    /// page.
    pub on_load_more: Rc<dyn Fn(&mut gpui::App)>,
    pub on_retry_more: Handler,
    pub on_retry: Handler,
}

/// Retry after a failed first page.
pub const SCREENSHOTS_RETRY_ID: &str = "profile-screenshots-retry";
/// Retry after a failed page.
pub const SCREENSHOTS_LOAD_MORE_RETRY_ID: &str = "profile-screenshots-load-more-retry";

/// The game filter and sort selects show unless the screenshots are
/// hidden, once there are games, a filter or screenshots.
pub fn show_screenshot_controls(
    hidden: Option<&str>,
    games: usize,
    filtered: bool,
    items: usize,
) -> bool {
    hidden.is_none() && (games > 0 || filtered || items > 0)
}

/// The Screenshots section.
pub fn screenshots_section(s: ScreenshotsSection, window: &mut Window) -> AnyElement {
    let filtered = s.filter != hydra_core::screenshots::feed::ALL_GAMES_FILTER;
    let show_controls =
        show_screenshot_controls(s.hidden_reason, s.games.len(), filtered, s.items.len());
    let first_item = s.items.first().map(|i| screenshot_item_id(&i.id));
    let controls = show_controls.then(|| {
        Group::horizontal(SCREENSHOTS_CONTROLS_REGION_ID).scope(|| {
            // the first card, the retry after a failed first page, or below
            let retry = (s.items.is_empty() && s.failed).then_some(SCREENSHOTS_RETRY_ID);
            let down = target(first_item.as_deref().or(retry).or(s.down.as_deref()));
            let up = target(s.up.as_deref());
            let mut filter_options = vec![DropdownOption::new(
                "all",
                tr("big_picture.screenshots_filter_all_games"),
            )];
            for game in s.games {
                let title = game
                    .title
                    .clone()
                    .unwrap_or_else(|| tr("big_picture.screenshots_custom_game").to_string());
                filter_options.push(DropdownOption::new(
                    format!("{}:{}", game.shop, game.object_id.as_deref().unwrap_or("")),
                    tr_with(
                        "big_picture.screenshots_filter_game",
                        &[
                            ("title", title.into()),
                            ("count", game.count.to_string().into()),
                        ],
                    ),
                ));
            }
            let on_filter = s.on_filter.clone();
            let filter = DropdownSelect::new(
                SCREENSHOTS_FILTER_ID,
                s.filter,
                filter_options,
                move |value, window, cx| on_filter(value, window, cx),
            )
            .label(tr("big_picture.screenshots_filter_label"))
            .hide_label(true)
            .min_width(200.)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, up.clone())
                    .with(FocusDirection::Down, down.clone())
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(nav_ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    )
                    .with(
                        FocusDirection::Right,
                        FocusOverrideTarget::item(SCREENSHOTS_SORT_ID),
                    ),
            )
            .render(window);
            let on_sort = s.on_sort.clone();
            let sort = DropdownSelect::new(
                SCREENSHOTS_SORT_ID,
                s.sort,
                vec![
                    DropdownOption::new("recent", tr("big_picture.screenshots_sort_recent")),
                    DropdownOption::new("top", tr("big_picture.screenshots_sort_top")),
                ],
                move |value, window, cx| on_sort(value, window, cx),
            )
            .label(tr("big_picture.screenshots_sort_label"))
            .hide_label(true)
            .leading_icon("sort-ascending", 20.)
            .min_width(200.)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, up)
                    .with(FocusDirection::Down, down)
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(SCREENSHOTS_FILTER_ID),
                    )
                    .with(FocusDirection::Right, FocusOverrideTarget::Block),
            )
            .render(window);
            // the selects sit 16px apart (the focus group's gap)
            div()
                .relative()
                .flex()
                .flex_wrap()
                .gap(px(theme::spacing(4.)))
                .child(nav::elements::region_probe(SCREENSHOTS_CONTROLS_REGION_ID))
                .child(div().max_w(px(320.)).child(filter))
                .child(div().max_w(px(320.)).child(sort))
        })
    });
    let header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(2.)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .child(title_600(tr("big_picture.screenshots_title")))
                .children(s.total.filter(|t| *t > 0).map(count_pill)),
        )
        .children(controls);
    let body: AnyElement = if !s.items.is_empty() {
        let up = target(if show_controls {
            Some(SCREENSHOTS_FILTER_ID)
        } else {
            s.up.as_deref()
        });
        let on_open = s.on_open.clone();
        screenshots::Row {
            region_id: SCREENSHOTS_REGION_ID.into(),
            items: s.items,
            item_id: &|i: &Screenshot| screenshot_item_id(&i.id),
            show_owner_details: s.own,
            show_author: false,
            up,
            down: target(s.down.as_deref()),
            left: FocusOverrideTarget::item(nav_ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
            on_activate: &move |i: &Screenshot| on_open(i),
            scroll: s.row_scroll.clone(),
            more: screenshots::RowMore {
                has_more: s.has_more,
                loading: s.loading_more,
                failed: s.load_more_failed,
                retry_id: SCREENSHOTS_LOAD_MORE_RETRY_ID,
                on_retry: s.on_retry_more.clone(),
                on_load_more: s.on_load_more.clone(),
            },
            // the cards toggle their like
            likeable: true,
        }
        .render(window)
    } else if s.failed {
        // the failed first page: the warning, the title and Retry (a column,
        // 8px apart)
        let up = target(if show_controls {
            Some(SCREENSHOTS_FILTER_ID)
        } else {
            s.up.as_deref()
        });
        let retry = Button::new(SCREENSHOTS_RETRY_ID, tr("big_picture.screenshots_retry"))
            .variant(Variant::Secondary)
            .size(ButtonSize::Small)
            .icon("arrow-clockwise", 18.)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, up)
                    .with(FocusDirection::Down, target(s.down.as_deref()))
                    .with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(nav_ids::BIG_PICTURE_SIDEBAR_PROFILE_ID),
                    )
                    .with(FocusDirection::Right, FocusOverrideTarget::Block),
            )
            .on_click(s.on_retry.clone())
            .render(window);
        div()
            .flex()
            .items_center()
            .gap(px(theme::spacing(3.)))
            .min_h(px(112.))
            .p(px(theme::spacing(4.)))
            .border_1()
            .border_color(theme::secondary_border())
            .rounded(px(theme::spacing(2.)))
            .bg(theme::surface())
            .text_color(theme::text_secondary())
            .child(icon("warning-circle", 36., theme::text_secondary()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(theme::spacing(2.)))
                    .child(
                        div()
                            .text_color(theme::text())
                            .text_size(px(18.))
                            .line_height(theme::normal_line_height(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("big_picture.screenshots_load_failed")),
                    )
                    .child(retry),
            )
            .into_any_element()
    } else {
        let (title, description) = if s.loading {
            (tr("big_picture.screenshots_loading"), None)
        } else if s.hidden_reason == Some("FRIENDS_ONLY") {
            (tr("big_picture.screenshots_hidden_friends"), None)
        } else if s.hidden_reason == Some("PRIVATE") {
            (tr("big_picture.screenshots_hidden_private"), None)
        } else if filtered {
            (tr("big_picture.screenshots_empty_filtered"), None)
        } else if s.own {
            // the screenshot hotkey, formatted
            let prefs = crate::app::preferences();
            let hotkey = hydra_core::screenshots::preferences::format_hotkey(
                &hydra_core::screenshots::preferences::normalize_hotkey(
                    prefs.get("screenshotHotkey"),
                ),
            );
            (
                tr("big_picture.screenshots_empty_own"),
                Some(tr_with(
                    "big_picture.screenshots_empty_own_hint",
                    &[("hotkey", hotkey.into())],
                )),
            )
        } else {
            (tr("big_picture.screenshots_empty_other"), None)
        };
        empty_box("images", title, description)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(3.)))
        .min_w_0()
        .px(px(theme::spacing(16.)))
        .child(header)
        .child(body)
        .into_any_element()
}

/// One row of Recent Activity.
pub struct Activity {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub image: Option<String>,
    pub last_played: String,
    pub playtime: String,
}

/// Recent Activity: the items, or "No recent activity".
pub fn activity(
    games: &[Activity],
    up: Option<&str>,
    down: Option<&str>,
    media_fractions: &[f32],
    window: &mut Window,
) -> AnyElement {
    let ids: Vec<String> = games
        .iter()
        .map(|g| activity_item_id(&g.shop, &g.object_id))
        .collect();
    let body: AnyElement = if games.is_empty() {
        empty_line("No recent activity")
    } else {
        Group::vertical(RECENT_ACTIVITY_REGION_ID).scope(|| {
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(4.)))
                .min_w_0()
                .child(nav::elements::region_probe(RECENT_ACTIVITY_REGION_ID))
                .children(games.iter().enumerate().map(|(index, game)| {
                    let up = index.checked_sub(1).map(|i| ids[i].as_str()).or(up);
                    let down = ids.get(index + 1).map(String::as_str).or(down);
                    let fraction = media_fractions.get(index).copied().unwrap_or(0.);
                    activity_item(game, &ids[index], up, down, fraction, window)
                }))
                .into_any_element()
        })
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(5.)))
        .min_w_0()
        .px(px(theme::spacing(16.)))
        .child(heading("Recent Activity"))
        .child(body)
        .into_any_element()
}

/// The line Recent Activity shows when it is empty.
fn empty_line(label: &str) -> AnyElement {
    div()
        .py(px(32.))
        .text_color(theme::text_secondary())
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .child(exact(label))
        .into_any_element()
}

/// One Recent Activity item.
fn activity_item(
    game: &Activity,
    id: &str,
    up: Option<&str>,
    down: Option<&str>,
    fraction: f32,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let lit = nav::is_focused(id);
    let hover_key = format!("{id}-hover");
    let hovered = nav::pointer_events() && crate::big_picture::components::fx::hovered(&hover_key);
    // background, border and the playtime's padding: 0.2s ease-in-out
    let level = crate::big_picture::components::fx::level(
        &format!("{id}-lit"),
        lit || hovered,
        200.,
        crate::big_picture::motion::css_ease_in_out,
        window,
    );
    let (mw, mh) = (280., 280. * 103. / 200.);
    let picture = game.image.as_deref().map(|url| {
        // sampled on whole pixels, not at the fractional phase
        let _ = fraction;
        let ((w, h), snap) = art::Snap::of(0., 0., mw, mh, scale);
        art::picture(
            &format!("bp-profile-activity:{w}x{h}:{url}"),
            url,
            move |image| Made::from(art::cover_fill_box(&image, w, h, snap)),
        )
    });
    let overrides = FocusOverrides::new()
        .with(FocusDirection::Up, target(up))
        .with(FocusDirection::Down, target(down));
    let details = hydra_bp_data::helpers::game::game_details_path(
        &game.shop,
        &game.object_id,
        Some(&game.title),
    );
    let open = Handler::new(move |_, cx| {
        crate::big_picture::navigate(&details, cx);
    });
    // the content clips to the rounded box; the outline sits outside it
    let content = div()
        .flex()
        .items_stretch()
        .gap(px(theme::spacing(4.)))
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .rounded(px(theme::spacing(2.) - 1.))
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(mw))
                // the exact 200 / 103 ratio (144.19px), not the 144 a rounded
                // height gives: with 144 each row was 0.19px short and the library
                // row 0.75px high at 1280x720
                .aspect_ratio(crate::big_picture::pages::screenshots::exact_ratio(mw, mh))
                .overflow_hidden()
                .rounded(px(theme::SPACING_UNIT))
                .bg(theme::surface())
                .children(picture.as_ref().and_then(art::Art::image).map(|image| {
                    // the row's own corners clip the left side
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(theme::SPACING_UNIT))
                        .rounded_tl(px(theme::spacing(2.) - 1.))
                        .rounded_bl(px(theme::spacing(2.) - 1.))
                        .object_fit(ObjectFit::Fill)
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(theme::SPACING_UNIT))
                .min_w_0()
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text())
                        .text_size(px(16.))
                        .line_height(theme::normal_line_height(16.))
                        .font_weight(FontWeight::BOLD)
                        .child(game.title.clone()),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text_secondary())
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .child(game.last_played.clone()),
                ),
        )
        .child(
            div()
                .flex_none()
                .ml_auto()
                .self_center()
                .pr(px(theme::spacing(4.) * level))
                .whitespace_nowrap()
                .text_color(theme::text_secondary())
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .child(game.playtime.clone()),
        );
    let body = div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .w_full()
        .min_w_0()
        .border_1()
        .border_color(super::super::library::fade(
            theme::secondary_border(),
            level,
        ))
        .rounded(px(theme::spacing(2.)))
        .bg(super::super::library::fade(theme::surface(), level))
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(content)
        .when(nav::is_focus_visible(id), |d| {
            d.child(crate::big_picture::components::outline_around_border(
                2.,
                3.,
                theme::spacing(2.),
                1.,
                theme::primary(),
            ))
        });
    let body = crate::big_picture::components::fx::track_hover(body, hover_key);
    FocusItem::new(id.to_string())
        .navigation_overrides(overrides)
        .primary(open.clone())
        .on_click(open)
        .wrap(body)
        .into_any_element()
}

/// The library row (`FocusCarousel` in the library card mode, the count as
/// the header's meta, the 240px mask).
pub fn library_row(
    library: &super::LibraryRows,
    total: usize,
    card_fraction: f32,
    up: Option<&str>,
    down: Option<&str>,
    state: &mut crate::big_picture::components::focus_carousel::FocusCarouselState,
    window: &mut Window,
) -> AnyElement {
    let rows = &library.carousel;
    if rows.is_empty() {
        return div().into_any_element();
    }
    let width = (f32::from(window.viewport_size().width) - 88. - 2. * theme::spacing(16.)).max(1.);
    let ids = library.carousel_ids.clone();
    let overrides = FocusOverrides::new()
        .with(FocusDirection::Up, target(up))
        .with(FocusDirection::Down, target(down));
    let item = {
        let (rows, ids, overrides) = (rows.clone(), ids.clone(), overrides.clone());
        Rc::new(move |index: usize| {
            let row = &rows[index];
            let details = hydra_bp_data::helpers::game::game_details_path(
                &row.catalogue_shop,
                &row.catalogue_object_id,
                Some(row.game.title()),
            );
            CarouselItem {
                item_id: ids[index].clone(),
                title: row.game.title().to_string().into(),
                image_url: None,
                download_source_count: 0,
                overrides: overrides.clone(),
                on_activate: Handler::new(move |_, cx| {
                    crate::big_picture::navigate(&details, cx);
                }),
                on_context_menu: None,
            }
        }) as Rc<dyn Fn(usize) -> CarouselItem>
    };
    // the cards' fractional top (their covers are sampled there)
    let geom = CardGeom {
        origin: Some((0., card_fraction)),
        ..CardGeom::new(CardVariant::Vertical.card_width())
    };
    let language = crate::app::i18n().language().to_string();
    let card = {
        let (rows, ids) = (rows.clone(), ids.clone());
        Rc::new(
            move |index: usize, lit: bool, focus_visible: bool, window: &mut Window| {
                library_card(
                    &rows[index],
                    &ids[index],
                    geom,
                    lit,
                    focus_visible,
                    &language,
                    window,
                )
            },
        ) as Rc<dyn Fn(usize, bool, bool, &mut Window) -> AnyElement>
    };
    let carousel = FocusCarousel {
        title: Some("Library".into()),
        region_id: LIBRARY_CAROUSEL_REGION_ID.into(),
        variant: CardVariant::Vertical,
        card_width: CardVariant::Vertical.card_width(),
        width,
        show_right_fade: true,
        items: CarouselItems::Many(Box::new(ManyItems {
            ids,
            overrides,
            item,
            card_height: geom.height + 1.,
        })),
        access: |root| &mut root.pages.profile.carousel,
    };
    div()
        .relative()
        .min_w_0()
        .px(px(theme::spacing(16.)))
        .child(carousel.render_with(
            CarouselOptions {
                header_meta: Some(super::compact_number(Some(total as f64)).into()),
                card: Some(card),
                mask_fade: true,
                // the card's own box, without the line box under it
                item_size: Some((
                    geom.width,
                    geom.height - geom.cover_h
                        + crate::big_picture::pages::screenshots::layout_unit(geom.cover_h),
                )),
            },
            state,
            window,
        ))
        .into_any_element()
}

/// A `FocusCarousel` card in the library mode: `VerticalGameCard` with the
/// library's cover media and badges, no menu button.
fn library_card(
    row: &Presentation,
    id: &str,
    geom: CardGeom,
    lit: bool,
    focus_visible: bool,
    language: &str,
    window: &mut Window,
) -> AnyElement {
    let game = &row.game;
    let parts = cards::playing_cover(row, geom, lit, window);
    let subtitle = cards::playtime_label(game, language);
    let progress = hydra_bp_data::helpers::game::achievement_progress(
        game.number("achievementCount"),
        game.number("unlockedAchievementCount"),
    );
    let mut card = VerticalGameCard::new(
        format!("{id}-card"),
        geom.width,
        game.title().to_string(),
        subtitle,
    )
    .cover(match parts.media {
        Some(el) => Cover::Media(el),
        None => Cover::Loading,
    })
    .progress_color(parts.dominant.unwrap_or_else(theme::alert))
    .lit(lit)
    .focus_visible(focus_visible)
    .fractional_cover(true);
    if !parts.badges.is_empty() {
        card = card.cover_overlay(
            div()
                .relative()
                .size_full()
                .children(parts.badges)
                .into_any_element(),
        );
    }
    if let (Some(label), Some(value)) = (progress.label.clone(), progress.value) {
        card = card.progress(label, value as f32);
    }
    // the slide is 1px taller than its card: the line box under the card
    div()
        .pb(px(1.))
        .child(card.render(window))
        .into_any_element()
}

/// One recent achievement group.
#[derive(Clone, Debug)]
pub struct AchievementGroup {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub icon: Option<String>,
    pub unlocked: i64,
    pub total: i64,
    pub new_count: usize,
    /// (icon, name, description, unlock time in ms)
    pub achievements: Vec<(String, String, String, i64)>,
}

/// The social section's inputs.
pub struct Social<'a> {
    pub groups: &'a [AchievementGroup],
    pub unlocked_count: Option<f64>,
    pub can_view: bool,
    pub own: bool,
    pub friends: &'a [Value],
    pub total_friends: i64,
    pub up: Option<String>,
}

/// The social section: Recent Achievements and Friends side by side (two
/// equal columns, 56px apart).
pub fn social(s: Social, window: &mut Window) -> AnyElement {
    let focusable_groups = if s.can_view && s.own { s.groups } else { &[] };
    let first_achievement = focusable_groups
        .first()
        .map(|g| achievement_item_id(&g.shop, &g.object_id));
    let last_achievement = focusable_groups
        .last()
        .map(|g| achievement_item_id(&g.shop, &g.object_id));
    let first_friend = s
        .friends
        .first()
        .and_then(|f| text(f, "id"))
        .map(friend_item_id);
    let last_friend = s
        .friends
        .last()
        .and_then(|f| text(f, "id"))
        .map(friend_item_id);
    let show_view_all = s.total_friends > s.friends.len() as i64;
    let language = crate::app::i18n().language().to_string();
    let now = chrono::Utc::now().timestamp_millis() as f64;
    let content_w =
        (f32::from(window.viewport_size().width) - 88. - 2. * theme::spacing(16.)).max(1.);
    // 1360px wide or less: one column
    let narrow = f32::from(window.viewport_size().width) <= 1360.;
    let column_w = if narrow {
        content_w
    } else {
        ((content_w - theme::spacing(14.)) / 2.).max(1.)
    };
    let scale = window.scale_factor();

    Group::horizontal(SOCIAL_REGION_ID).scope(|| {
        let achievements = Group::vertical(ACHIEVEMENTS_REGION_ID).scope(|| {
            let body: AnyElement = if !s.can_view {
                locked_achievements(s.own, column_w, scale)
            } else if s.groups.is_empty() {
                empty_line("No recent achievements")
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::spacing(5.)))
                    .min_w_0()
                    .children(s.groups.iter().map(|group| {
                        let id = achievement_item_id(&group.shop, &group.object_id);
                        let content = achievement_group_content(group, &language, now, scale);
                        if !s.own {
                            return div()
                                .rounded(px(theme::spacing(2.)))
                                .overflow_hidden()
                                .child(content)
                                .into_any_element();
                        }
                        let mut overrides = FocusOverrides::new();
                        if let Some(friend) = first_friend.as_deref() {
                            overrides.set(
                                FocusDirection::Right,
                                Some(FocusOverrideTarget::item(friend.to_string())),
                            );
                        }
                        if first_achievement.as_deref() == Some(id.as_str()) {
                            overrides.set(FocusDirection::Up, Some(target(s.up.as_deref())));
                        }
                        if last_achievement.as_deref() == Some(id.as_str()) {
                            overrides.set(FocusDirection::Down, Some(FocusOverrideTarget::Block));
                        }
                        let details =
                            format!("/game/{}/{}/achievements", group.shop, group.object_id);
                        let open = Handler::new(move |_, cx| {
                            crate::big_picture::navigate(&details, cx);
                        });
                        let body = div()
                            .id(SharedString::from(id.clone()))
                            .relative()
                            .rounded(px(theme::spacing(2.)))
                            .when(nav::pointer_events(), |d| d.cursor_pointer())
                            .child(
                                div()
                                    .rounded(px(theme::spacing(2.)))
                                    .overflow_hidden()
                                    .child(content),
                            )
                            .when(nav::is_focus_visible(&id), |d| {
                                d.child(outline(2., 3., theme::spacing(2.), theme::primary()))
                            });
                        FocusItem::new(id)
                            .navigation_overrides(overrides)
                            .primary(open.clone())
                            .on_click(open)
                            .wrap(body)
                            .into_any_element()
                    }))
                    .into_any_element()
            };
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(5.)))
                .w(px(column_w))
                .min_w_0()
                .child(nav::elements::region_probe(ACHIEVEMENTS_REGION_ID))
                .child(section_header(
                    "Recent Achievements",
                    super::compact_number(s.unlocked_count),
                ))
                .child(body)
        });
        let friends = Group::vertical(FRIENDS_REGION_ID).scope(|| {
            let body: AnyElement = if s.friends.is_empty() {
                empty_line("No friends")
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .min_w_0()
                    .children(s.friends.iter().filter_map(|friend| {
                        let friend_id = text(friend, "id")?.to_string();
                        let id = friend_item_id(&friend_id);
                        let mut overrides = FocusOverrides::new();
                        if let Some(first) = first_achievement.as_deref() {
                            overrides.set(
                                FocusDirection::Left,
                                Some(FocusOverrideTarget::item(first.to_string())),
                            );
                        }
                        if first_friend.as_deref() == Some(id.as_str()) {
                            overrides.set(FocusDirection::Up, Some(target(s.up.as_deref())));
                        }
                        if last_friend.as_deref() == Some(id.as_str()) {
                            overrides.set(
                                FocusDirection::Down,
                                Some(if show_view_all {
                                    FocusOverrideTarget::item(FRIENDS_VIEW_ALL_ID)
                                } else {
                                    FocusOverrideTarget::Block
                                }),
                            );
                        }
                        Some(friend_row(friend, &friend_id, &id, overrides, scale))
                    }))
                    .when(show_view_all, |d| {
                        d.child(view_all(
                            last_friend.as_deref(),
                            first_achievement.as_deref(),
                        ))
                    })
                    .into_any_element()
            };
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(5.)))
                .w(px(column_w))
                .min_w_0()
                .child(nav::elements::region_probe(FRIENDS_REGION_ID))
                .child(section_header(
                    "Friends",
                    super::compact_number(Some(s.total_friends as f64)),
                ))
                .child(body)
        });
        div()
            .relative()
            .flex()
            .when(narrow, |d| d.flex_col())
            .items_start()
            .gap(px(theme::spacing(14.)))
            .px(px(theme::spacing(16.)))
            .child(nav::elements::region_probe(SOCIAL_REGION_ID))
            .child(achievements)
            .child(friends)
            .into_any_element()
    })
}

/// A section header: the title and the count.
fn section_header(title: &str, count: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(4.)))
        .min_w_0()
        .child(heading(exact(title)))
        .child(
            div()
                .flex_none()
                .text_color(theme::text_secondary())
                .text_size(px(14.))
                .line_height(theme::normal_line_height(14.))
                .child(count),
        )
}

/// A small square picture (cropped to cover), `d` logical px.
fn square(url: &str, d: f32, radius: f32, scale: f32) -> Option<AnyElement> {
    let dev = (d * scale).round() as u32;
    let image = art::picture(&format!("bp-square:{dev}:{url}"), url, move |image| {
        Made::from(art::cover_fill(&image, dev, dev))
    })
    .image()?;
    Some(
        img(ImageSource::Render(image))
            .flex_none()
            .size(px(d))
            .rounded(px(radius))
            .object_fit(ObjectFit::Fill)
            .into_any_element(),
    )
}

/// A made-up achievement group behind the lock.
const LOCKED_GAME_ICON: &str =
    "https://cdn.cloudflare.steamstatic.com/steam/apps/2050650/capsule_184x69.jpg";
const LOCKED_ROWS: [(&str, &str, &str, i64, &str); 2] = [
    (
        "Nice One, Stranger!",
        "Complete a request for the Merchant.",
        "https://cdn.cloudflare.steamstatic.com/steam/apps/2050650/header.jpg",
        760,
        "Earned recently",
    ),
    (
        "A Masterpiece",
        "Get the exclusive upgrade for a weapon.",
        "https://cdn.cloudflare.steamstatic.com/steam/apps/2050650/capsule_231x87.jpg",
        1280,
        "Earned 2 days ago",
    ),
];
/// The preview group's height: the 48px header, 4, two 80px rows 4 apart.
const LOCKED_PREVIEW_H: f32 = 48. + 4. + 80. + 4. + 80.;

/// The locked preview's icons: the 135deg white sheen over the secondary
/// hover color, the picture (cropped to cover) scaled and blurred inside
/// it (a picture that fails to load leaves the sheen).
fn locked_icon(
    url: &str,
    d: f32,
    radius: f32,
    zoom: f32,
    blur: f32,
    dim: bool,
    scale: f32,
) -> AnyElement {
    let dev = (d * scale).round() as u32;
    let key = format!("bp-locked-icon:{dev}:{dim}:{url}");
    let picture = art::picture(&key, url, move |image| {
        let mut out = art::cover_fill(&image, dev, dev);
        if dim {
            // saturation 0.9, brightness 0.9 (the element does the blur)
            let m = [
                [
                    0.213 + 0.787 * 0.9,
                    0.715 - 0.715 * 0.9,
                    0.072 - 0.072 * 0.9,
                ],
                [
                    0.213 - 0.213 * 0.9,
                    0.715 + 0.285 * 0.9,
                    0.072 - 0.072 * 0.9,
                ],
                [
                    0.213 - 0.213 * 0.9,
                    0.715 - 0.715 * 0.9,
                    0.072 + 0.928 * 0.9,
                ],
            ];
            for pixel in out.pixels_mut() {
                let [r, g, b, _] = pixel.0.map(|c| c as f32);
                for (i, row) in m.iter().enumerate() {
                    pixel.0[i] = ((row[0] * r + row[1] * g + row[2] * b) * 0.9)
                        .round()
                        .clamp(0., 255.) as u8;
                }
            }
        }
        Made::from(out)
    })
    .image();
    div()
        .relative()
        .flex_none()
        .size(px(d))
        .rounded(px(radius))
        .overflow_hidden()
        .bg(theme::secondary_hover())
        .child(div().absolute().inset_0().bg(gpui::linear_gradient(
            135.,
            gpui::linear_color_stop(crate::theme::white(0.16), 0.),
            gpui::linear_color_stop(crate::theme::white(0.), 0.42),
        )))
        .children(picture.map(|image| {
            crate::components::grow::scaled(
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(ObjectFit::Fill)
                    .when(dim, |i| i.opacity(0.78))
                    .blur(px(blur)),
                zoom,
            )
        }))
        .into_any_element()
}

/// A radial gradient from the center (black at 0.48 alpha, 0.34 at 42%,
/// 0.62 at 100%) over a flat 0.28 black: black whose alpha follows the
/// farthest-corner circle, the flat layer under it composited in.
fn lock_overlay_image(w: u32, h: u32) -> image::RgbaImage {
    let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
    let radius = (cx * cx + cy * cy).sqrt().max(1.);
    image::RgbaImage::from_fn(w.max(1), h.max(1), |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let t = ((dx * dx + dy * dy).sqrt() / radius).min(1.);
        let g = if t <= 0.42 {
            0.48 + (0.34 - 0.48) * (t / 0.42)
        } else {
            0.34 + (0.62 - 0.34) * ((t - 0.42) / 0.58)
        };
        let alpha = 1. - (1. - g) * (1. - 0.28);
        image::Rgba([0, 0, 0, (alpha * 255.).round() as u8])
    })
}

/// The locked achievements: a blurred, dimmed made-up group behind the
/// Hydra Cloud message (the viewed profile has no subscription).
fn locked_achievements(own: bool, width: f32, scale: f32) -> AnyElement {
    let small = |t: String| {
        div()
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .child(t)
    };
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(4.)))
        .min_h(px(48.))
        .min_w_0()
        .px(px(theme::spacing(3.)))
        .bg(theme::secondary())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .child(locked_icon(
                    LOCKED_GAME_ICON,
                    28.,
                    6.,
                    1.25,
                    3.,
                    false,
                    scale,
                ))
                .child(
                    small("Achievement preview".to_string())
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text())
                        .font_weight(FontWeight::BOLD)
                        .blur(px(3.)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .text_color(theme::text_secondary())
                .child(small("(3 new)".to_string()))
                .child(
                    small("14/35".to_string())
                        .text_color(theme::text())
                        .font_weight(FontWeight::BOLD),
                ),
        );
    let rows = LOCKED_ROWS
        .iter()
        .map(|(name, description, url, points, earned)| {
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(3.)))
                .min_w_0()
                .p(px(theme::spacing(3.)))
                .bg(theme::secondary())
                .child(locked_icon(
                    url,
                    56.,
                    theme::SPACING_UNIT,
                    1.35,
                    5.,
                    true,
                    scale,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::SPACING_UNIT))
                        .min_w_0()
                        .child(
                            small(name.to_string())
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(theme::text())
                                .font_weight(FontWeight::BOLD)
                                .blur(px(3.)),
                        )
                        .child(
                            small(description.to_string())
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(theme::text_secondary())
                                .blur(px(3.)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .items_end()
                        .gap(px(theme::SPACING_UNIT))
                        .ml_auto()
                        .whitespace_nowrap()
                        .text_color(theme::text_secondary())
                        .child(
                            small(format!("+{points} pts."))
                                .text_color(theme::text())
                                .font_weight(FontWeight::BOLD),
                        )
                        .child(small(earned.to_string())),
                )
        });
    // the locked groups: a 1.25px blur, 0.72 opacity
    let preview = div()
        .flex()
        .flex_col()
        .min_w_0()
        .opacity(0.72)
        .opacity_group()
        .blur(px(1.25))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .min_w_0()
                .rounded(px(theme::spacing(2.)))
                .overflow_hidden()
                .child(header)
                .child(div().flex().flex_col().gap(px(4.)).children(rows)),
        );
    let (w, h) = (
        (width * scale).round() as u32,
        (LOCKED_PREVIEW_H * scale).round() as u32,
    );
    let veil = art::art(&format!("bp-lock-veil:{w}x{h}"), move |_| {
        Some(Made::from(lock_overlay_image(w, h)))
    })
    .image();
    let message = if own {
        "You need Hydra Cloud in order to display achievements in your own profile."
    } else {
        "This user is required to have Hydra Cloud in order to display achievements in his profile."
    };
    div()
        .relative()
        .min_w_0()
        .child(preview)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(theme::spacing(2.)))
                .overflow_hidden()
                .children(veil.map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(theme::spacing(2.)))
                        .object_fit(ObjectFit::Fill)
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(theme::spacing(3.)))
                        .p(px(theme::spacing(5.)))
                        .text_color(theme::text())
                        .child(icon("sparkle-fill", 24., theme::text()))
                        .child(
                            div()
                                .max_w(px(420.))
                                .text_center()
                                .text_size(px(16.))
                                .line_height(px(16. * 1.35))
                                .font_weight(FontWeight::BOLD)
                                .child(exact(message)),
                        ),
                ),
        )
        .into_any_element()
}

/// One achievement group's content.
fn achievement_group_content(
    group: &AchievementGroup,
    language: &str,
    now: f64,
    scale: f32,
) -> AnyElement {
    let small = |t: String| {
        div()
            .text_size(px(14.))
            .line_height(theme::normal_line_height(14.))
            .child(t)
    };
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(4.)))
        .min_h(px(48.))
        .min_w_0()
        .px(px(theme::spacing(3.)))
        .bg(theme::secondary())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .min_w_0()
                .child(
                    group
                        .icon
                        .as_deref()
                        .and_then(|url| square(url, 24., 4., scale))
                        .unwrap_or_else(|| {
                            icon("trophy", 24., theme::text_secondary()).into_any_element()
                        }),
                )
                .child(
                    small(group.title.clone())
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text())
                        .font_weight(FontWeight::BOLD),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(theme::spacing(2.)))
                .text_color(theme::text_secondary())
                .child(small(format!("({} new)", group.new_count)))
                .child(
                    small(format!("{}/{}", group.unlocked, group.total))
                        .text_color(theme::text())
                        .font_weight(FontWeight::BOLD),
                ),
        );
    let fallback = tr("big_picture.recently_played_fallback").to_string();
    let rows = group
        .achievements
        .iter()
        .map(|(icon_url, name, description, unlock)| {
            let when = hydra_bp_data::helpers::date::format_relative_date(
                Some(hydra_bp_data::helpers::date::DateInput::Millis(
                    *unlock as f64,
                )),
                Some(language),
                Some(&fallback),
                now,
            );
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(3.)))
                .min_w_0()
                .p(px(theme::spacing(3.)))
                .bg(theme::secondary())
                .child(
                    square(icon_url, 56., theme::SPACING_UNIT, scale)
                        .unwrap_or_else(|| div().size(px(56.)).flex_none().into_any_element()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(theme::SPACING_UNIT))
                        .min_w_0()
                        .child(
                            small(name.clone())
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(theme::text())
                                .font_weight(FontWeight::BOLD),
                        )
                        .when(!description.is_empty(), |d| {
                            d.child(
                                small(description.clone())
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_color(theme::text_secondary()),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .items_end()
                        .ml_auto()
                        .whitespace_nowrap()
                        .text_color(theme::text_secondary())
                        .child(small(format!("Earned {when}"))),
                )
        });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w_0()
        .child(header)
        .child(div().flex().flex_col().gap(px(4.)).children(rows))
        .into_any_element()
}

/// How long a session lasted, in words.
fn session_duration(seconds: Option<f64>) -> String {
    let safe = seconds.unwrap_or(0.).max(0.);
    if safe < 60. {
        let s = (safe.floor() as i64).max(1);
        return format!(
            "{s} {} in session",
            if s == 1 { "second" } else { "seconds" }
        );
    }
    let minutes = (safe / 60.).floor() as i64;
    if minutes < 60 {
        return format!(
            "{minutes} {} in session",
            if minutes == 1 { "minute" } else { "minutes" }
        );
    }
    let hours = minutes / 60;
    format!(
        "{hours} {} in session",
        if hours == 1 { "hour" } else { "hours" }
    )
}

/// One friend row.
fn friend_row(
    friend: &Value,
    friend_id: &str,
    id: &str,
    overrides: FocusOverrides,
    scale: f32,
) -> AnyElement {
    let name = text(friend, "displayName").unwrap_or_default().to_string();
    let avatar = text(friend, "profileImageUrl")
        .and_then(|url| square(url, 56., theme::SPACING_UNIT, scale))
        .unwrap_or_else(|| icon("user-circle", 56., theme::text_secondary()).into_any_element());
    let game = friend.get("currentGame").filter(|g| g.is_object());
    let game_el = game.map(|game| {
        let icon_url = text(game, "iconUrl")
            .or_else(|| text(game, "coverImageUrl"))
            .or_else(|| text(game, "libraryImageUrl"));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(theme::SPACING_UNIT))
            .max_w(gpui::relative(0.42))
            .text_color(theme::text_secondary())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(theme::SPACING_UNIT))
                    .max_w_full()
                    .min_w_0()
                    .children(icon_url.and_then(|url| square(url, 24., 4., scale)))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_color(theme::text())
                            .text_size(px(14.))
                            .line_height(theme::normal_line_height(14.))
                            .child(text(game, "title").unwrap_or_default().to_string()),
                    ),
            )
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .child(session_duration(
                        game.get("sessionDurationInSeconds").and_then(Value::as_f64),
                    )),
            )
    });
    let path = format!("/profile/{friend_id}");
    let open = Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    });
    let body = div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(theme::spacing(4.)))
        .min_h(px(76.))
        .min_w_0()
        .p(px(theme::spacing(2.)))
        .rounded(px(theme::spacing(2.)))
        .bg(theme::secondary())
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme::spacing(3.)))
                .min_w_0()
                .child(avatar)
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(theme::text())
                        .text_size(px(14.))
                        .line_height(theme::normal_line_height(14.))
                        .child(name),
                ),
        )
        .children(game_el)
        .when(nav::is_focus_visible(id), |d| {
            d.child(outline(2., 3., theme::spacing(2.), theme::primary()))
        });
    FocusItem::new(id.to_string())
        .navigation_overrides(overrides)
        .primary(open.clone())
        .on_click(open)
        .wrap(body)
        .into_any_element()
}

/// View all friends (it asks for every friend: a read).
fn view_all(last_friend: Option<&str>, first_achievement: Option<&str>) -> AnyElement {
    let mut overrides =
        FocusOverrides::new().with(FocusDirection::Down, FocusOverrideTarget::Block);
    if let Some(last) = last_friend {
        overrides.set(
            FocusDirection::Up,
            Some(FocusOverrideTarget::item(last.to_string())),
        );
    }
    if let Some(first) = first_achievement {
        overrides.set(
            FocusDirection::Left,
            Some(FocusOverrideTarget::item(first.to_string())),
        );
    }
    let show_all = Handler::new(|_, cx| {
        super::with_page(cx, |page| page.show_all_friends());
    });
    let focus_visible = nav::is_focus_visible(FRIENDS_VIEW_ALL_ID);
    let lit = focus_visible;
    let body = div()
        .id(FRIENDS_VIEW_ALL_ID)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .min_h(px(48.))
        .rounded_bl(px(theme::spacing(2.)))
        .rounded_br(px(theme::spacing(2.)))
        .bg(if lit {
            theme::secondary_hover()
        } else {
            theme::secondary()
        })
        .text_color(if lit {
            theme::text()
        } else {
            theme::text_secondary()
        })
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .transitions(|t| {
            t.bg(crate::big_picture::components::ease_in_out_200())
                .text_color(crate::big_picture::components::ease_in_out_200())
        })
        .when(nav::pointer_events(), |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme::secondary_hover()).text_color(theme::text()))
        })
        .child(exact("View All"))
        .when(focus_visible, |d| {
            d.child(outline(2., 3., theme::spacing(2.), theme::primary()))
        });
    FocusItem::new(FRIENDS_VIEW_ALL_ID)
        .navigation_overrides(overrides)
        .primary(show_all.clone())
        .on_click(show_all)
        .wrap(body)
        .into_any_element()
}
